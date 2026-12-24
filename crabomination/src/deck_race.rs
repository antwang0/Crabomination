//! A sealed deck chosen by play (`docs/AI_IMPROVEMENTS.md` E44).
//!
//! The learned builder's deck value picks one of ~59 candidate builds on
//! paper. Here its best few race a fixed field with the fast scored bot, by
//! successive halving, every build against the same opponents and dice, and
//! the winner is the deck. Nothing in the app calls it yet: `fra_card_eval
//! --ab --trial raced-vs-adopted` is its gate (ML_NOTES x71b).

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::cube::CardFactory;
use crate::deck_policy::{main_colors, nonland, polish};
use crate::deck_value::DeckValue;
use crate::fra_mode::SealedSet;
use crate::mana::{Color, ColorSet};
use crate::recommend::{Pilot, simulate_match_pairs_piloted};
use crate::selfplay as sp;
use crate::server::bot::EvalWeights;

/// Two-colour decks per pair in FRA Sealed on 17lands (`color_ratings/data`,
/// `.ladder/l17/color_Sealed.json`, fetched 2026-11-16).
pub const FRA_SEALED_PAIR_GAMES: [(&str, f64); 10] = [
    ("WU", 6476.0),
    ("WB", 2728.0),
    ("WR", 2652.0),
    ("WG", 5323.0),
    ("UB", 6815.0),
    ("UR", 4329.0),
    ("UG", 2753.0),
    ("BR", 4295.0),
    ("BG", 4127.0),
    ("RG", 6042.0),
];

/// How [`raced_sealed_build`] spends its games.
#[derive(Debug, Clone, Copy)]
pub struct RaceOpts {
    /// Builds that start the race, the adopted builder's pick first.
    pub finalists: usize,
    /// The most of them with the same two main colours.
    pub per_pair: usize,
    /// Opponents each surviving build meets a stage, twice (seats swapped);
    /// half the builds go after each stage but the last.
    pub stages: [usize; 3],
    /// Games the deck value's own forecast counts for in a build's score.
    pub prior: f64,
    pub pilot: EvalWeights,
}

impl Default for RaceOpts {
    /// 768 games, about 40 CPU-seconds.
    fn default() -> Self {
        Self { finalists: 8, per_pair: 3, stages: [16, 32, 64], prior: 40.0, pilot: EvalWeights::fra_fixes_on() }
    }
}

/// A build and its value.
type Build = (Vec<CardFactory>, f64);

fn key(d: &[CardFactory]) -> Vec<usize> {
    let mut v: Vec<usize> = d.iter().map(|f| *f as usize).collect();
    v.sort_unstable();
    v
}

fn value_of(set: SealedSet) -> &'static DeckValue {
    if set == SealedSet::Sos { sp::sos_deck_value() } else { sp::fra_deck_value() }
}

/// The builds that race: the learned builder's candidates by value, each
/// with the value-guided swaps `selfplay::sealed_opponent_build` gives its
/// one pick — so that pick is the first — and different from every one
/// before it. `pool` is one the learned builder covers.
pub fn finalists(pool: &[CardFactory], set: SealedSet, seed: u64, opts: &RaceOpts) -> Vec<Build> {
    let value = value_of(set);
    let levers = sp::sealed_valued_opts();
    let mut cands = sp::sealed_deck_policy().valued_candidates(pool, value, 16, &mut StdRng::seed_from_u64(seed ^ 3), &levers);
    cands.sort_by(|a, b| b.1.total_cmp(&a.1));
    let colours = |d: &[CardFactory]| main_colors(&nonland(d)).1;
    let (mut out, mut seen, mut pairs) = (Vec::<Build>::new(), Vec::new(), Vec::new());
    for (d, v) in cands {
        if out.len() >= opts.finalists {
            break;
        }
        if pairs.iter().filter(|p| **p == colours(&d)).count() >= opts.per_pair {
            continue;
        }
        let d = polish(pool, d, v, value, levers.polish);
        let k = key(&d);
        if d.len() != crate::deck_policy::DECK_SIZE || seen.contains(&k) {
            continue;
        }
        seen.push(k);
        pairs.push(colours(&d));
        let v = value.value(&d);
        out.push((d, v));
    }
    out
}

/// Opponent `j` of `set`'s field: a fresh pool's best build — on FRA in a
/// colour pair drawn by real Sealed shares ([`FRA_SEALED_PAIR_GAMES`]; the
/// builder's own picks are white three times in four), on SOS the adopted
/// builder's.
fn opponent(set: SealedSet, j: usize) -> Build {
    let seed = 0xDEC4_0000_0000 ^ (j as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let pool = sp::sealed_pool_of(set, seed, sp::SEALED_PACKS);
    let deck = if set == SealedSet::Sos {
        sp::sealed_opponent_build(&pool, 16, seed, ColorSet::empty())
    } else {
        let mut at = StdRng::seed_from_u64(seed ^ 1).random_range(0.0..FRA_SEALED_PAIR_GAMES.iter().map(|p| p.1).sum::<f64>());
        let name = FRA_SEALED_PAIR_GAMES
            .iter()
            .find(|p| {
                at -= p.1;
                at < 0.0
            })
            .unwrap_or(&FRA_SEALED_PAIR_GAMES[9])
            .0;
        let mut colours = ColorSet::empty();
        for c in Color::ALL.into_iter().filter(|c| name.contains(c.short_name())) {
            colours.insert(c);
        }
        let d = sp::rated_sealed_build_in_colors(&pool, 16, seed ^ 2, colours);
        if d.len() < crate::deck_policy::DECK_SIZE { sp::rated_sealed_build(&pool, 16, seed ^ 2) } else { d }
    };
    let v = value_of(set).value(&deck);
    (deck, v)
}

/// Opponents in the field; a race meets a stretch of it that starts at a
/// place its seed picks.
const FIELD: usize = 256;

fn field(set: SealedSet, j: usize) -> &'static Build {
    type Field = [std::sync::OnceLock<Build>; FIELD];
    static FRA: Field = [const { std::sync::OnceLock::new() }; FIELD];
    static SOS: Field = [const { std::sync::OnceLock::new() }; FIELD];
    let f = if set == SealedSet::Sos { &SOS } else { &FRA };
    f[j % FIELD].get_or_init(|| opponent(set, j % FIELD))
}

/// Race `builds`: the winner's index, and per build its games won, games
/// played and mean forecast from the deck values. Equal scores keep the
/// earlier build.
pub fn race(builds: &[Build], set: SealedSet, seed: u64, opts: &RaceOpts) -> (usize, Vec<(f64, f64, f64)>) {
    let mut tally = vec![(0.0f64, 0.0f64, 0.0f64); builds.len()];
    let mut alive: Vec<usize> = (0..builds.len()).collect();
    let pilot = Pilot::Scored(opts.pilot);
    let start = StdRng::seed_from_u64(seed ^ 0x7ACE).random_range(0..FIELD);
    let score = |t: &(f64, f64, f64)| (t.0 + opts.prior * t.2) / (t.1 + opts.prior).max(1.0);
    let mut met = 0;
    for (stage, &n) in opts.stages.iter().enumerate() {
        if alive.len() < 2 {
            break;
        }
        for j in met..met + n {
            let (opp, vo) = field(set, start + j);
            for &d in &alive {
                let dice = seed ^ (j as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93);
                let t = simulate_match_pairs_piloted(&builds[d].0, opp, 1, [pilot, pilot], 50_000, dice);
                let (won, played, forecast) = &mut tally[d];
                *won += f64::from(t.wins_a);
                *played += f64::from(t.wins_a + t.wins_b);
                *forecast += (1.0 / (1.0 + (vo - builds[d].1).exp()) - *forecast) / (j + 1) as f64;
            }
        }
        met += n;
        alive.sort_by(|&a, &b| score(&tally[b]).total_cmp(&score(&tally[a])).then(a.cmp(&b)));
        let keep = if stage + 1 == opts.stages.len() { 1 } else { alive.len().div_ceil(2) };
        alive.truncate(keep);
    }
    (alive[0], tally)
}

/// The build of `pool` that wins the race.
pub fn raced_sealed_build(pool: &[CardFactory], set: SealedSet, seed: u64, opts: &RaceOpts) -> Vec<CardFactory> {
    let mut builds = finalists(pool, set, seed, opts);
    let (best, _) = race(&builds, set, seed, opts);
    builds.swap_remove(best).0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The race starts from different legal builds, the app's own pick first,
    /// and is reproducible.
    #[test]
    fn a_race_picks_one_of_the_builders_own_decks() {
        let pool = sp::sealed_pool_of(SealedSet::Fra, 5, sp::SEALED_PACKS);
        let opts = RaceOpts { finalists: 4, per_pair: 2, stages: [1, 1, 1], ..RaceOpts::default() };
        let builds = finalists(&pool, SealedSet::Fra, 7, &opts);
        assert_eq!(builds.len(), 4);
        assert_eq!(key(&builds[0].0), key(&sp::sealed_opponent_build(&pool, 16, 7, ColorSet::empty())));
        for (i, (d, _)) in builds.iter().enumerate() {
            assert_eq!(d.len(), crate::deck_policy::DECK_SIZE);
            assert!(builds[..i].iter().all(|b| key(&b.0) != key(d)), "build {i} is a repeat");
            for f in nonland(d) {
                let n = |x: &[CardFactory]| x.iter().filter(|g| **g as usize == f as usize).count();
                assert!(n(d) <= n(&pool));
            }
        }
        let (best, tally) = race(&builds, SealedSet::Fra, 7, &opts);
        assert!(best < builds.len());
        // Four builds, then two, then the winner without a third stage.
        let games: f64 = tally.iter().map(|t| t.1).sum();
        assert!(games > 0.0 && games <= 12.0, "{tally:?}");
        assert_eq!((best, tally), race(&builds, SealedSet::Fra, 7, &opts));
    }
}
