//! Experimental FRA hand allocation. Fit the conditional odds of a card being
//! held versus still in the library. At inference the candidates come only
//! from the sampled deck, never from the actual unknown zones.
use super::*;
use crate::effect::Effect;
use crate::server::{bot, known};

const N: usize = 18;
#[derive(serde::Deserialize)]
struct Model {
    version: u32,
    weights: [f64; N],
}

pub(super) fn enabled() -> bool {
    model().is_some()
}

fn model() -> Option<&'static Model> {
    static MODEL: OnceLock<Option<Model>> = OnceLock::new();
    MODEL
        .get_or_init(|| {
            let path = std::env::var_os("CRAB_FRA_HAND_MODEL")?;
            let m: Model =
                serde_json::from_slice(&std::fs::read(path).expect("read FRA hand model"))
                    .expect("parse FRA hand model");
            assert!(m.version == 1 && m.weights.iter().all(|v| v.is_finite()));
            Some(m)
        })
        .as_ref()
}

fn features(d: &CardDefinition, ev: u8, lands: usize, turn: u32) -> [f64; N] {
    let land = d.is_land();
    let flash = !land && d.is_instant_speed();
    let slow = !land && !flash;
    let mv = d.cost.cmc();
    let open = (ev & HELD_MANA_MASK) as u32;
    let missed = ev & HELD_NO_LAND != 0;
    let fits = mv <= lands as u32;
    let held = open > 0 || missed;
    let paid = open > 0 && mv <= open;
    let b = |v: bool| if v { 1. } else { 0. };
    [
        b(land),
        b(flash),
        b(d.is_creature()),
        b(!land && mv <= 2),
        b(!land && mv >= 5),
        b(land && missed),
        b(slow && paid),
        b(flash && paid),
        b(slow && held && fits),
        b(land && open > 0),
        b(land && lands >= 5),
        b(flash && missed),
        b(slow && fits),
        b(d.is_creature() && fits),
        b(land && turn >= 10),
        b(flash && fits),
        b(slow && missed),
        b(slow && mv > lands as u32 + 1),
    ]
}

pub(super) fn land_count(g: &GameState, p: usize) -> usize {
    g.battlefield
        .iter()
        .filter(|c| c.controller == p && !c.face_down && c.definition.is_land())
        .count()
}

pub(super) fn weight(d: &CardDefinition, ev: u8, lands: usize, turn: u32) -> f64 {
    let m = model().unwrap();
    features(d, ev, lands, turn)
        .iter()
        .zip(m.weights)
        .map(|(x, w)| x * w)
        .sum::<f64>()
        .clamp(-6., 6.)
        .exp()
}

/// One conditional-choice row per unknown hand slot. The training label is
/// first, followed by the remaining unknown cards in the same order used
/// for sequential allocation. Known cards never enter the comparison.
pub fn training(g: &GameState, seat: usize) -> Vec<Vec<u32>> {
    let p = 1 - seat;
    let mut h = g.clone();
    let _ = known::pin(&mut h, seat);
    let mut hand: Vec<_> = h.players[p].hand.iter().collect();
    hand.sort_unstable_by_key(|c| c.id.0);
    let lands = land_count(g, p);
    (0..hand.len())
        .map(|i| {
            let encode = |c: &CardInstance| {
                features(&c.definition, hand[i].hand_evidence, lands, g.turn_number)
                    .iter()
                    .enumerate()
                    .fold(0, |v, (j, &x)| v | ((x as u32) << j))
            };
            hand[i..]
                .iter()
                .copied()
                .chain(h.players[p].library.iter())
                .map(encode)
                .collect()
        })
        .collect()
}

/// Unknown hand names and mana-affordable interaction proxies. A legal
/// target or a spell on the stack is not required for these labels.
pub fn labels(g: &GameState, seat: usize) -> (Vec<&'static str>, [bool; 5]) {
    let p = 1 - seat;
    let mut h = g.clone();
    let _ = known::pin(&mut h, seat);
    let mut names = Vec::new();
    let mut y = [false; 5];
    let w = bot::EvalWeights::default();
    for c in h.players[p].hand.iter() {
        let d = &c.definition;
        names.push(printed(c));
        y[0] |= d.is_land();
        if d.is_land() || !d.is_instant_speed() || !bot::can_afford_in_state(g, p, c, &w) {
            continue;
        }
        y[1] = true;
        y[2] |= d.effect.any_nested(&|e| {
            matches!(
                e,
                Effect::CounterSpell { .. }
                    | Effect::CounterSpellExileSameNamed { .. }
                    | Effect::CounterSpellToZone { .. }
                    | Effect::CounterUnlessPaid { .. }
                    | Effect::CounterUnless { .. }
            )
        });
        y[3] |= d.effect.any_nested(&|e| {
            matches!(
                e,
                Effect::Destroy { .. } | Effect::DestroyNoRegen { .. } | Effect::DealDamage { .. }
            )
        });
    }
    y[4] = bot::holds_affordable_trick(&h, p, &w);
    names.sort_unstable();
    (names, y)
}

pub fn effective_decks(g: &GameState, seat: usize) -> f64 {
    let u = universe(Mode::SealedFra);
    let obs = observe_in(g, seat, u);
    let post = posterior(u, obs.per[1 - seat].as_ref().unwrap(), Weighting::Evidence);
    let mut last = 0.;
    let mut sq = 0.;
    for &v in &post.cum {
        sq += (v - last).powi(2);
        last = v;
    }
    last * last / sq
}

/// Same game driver as the census. One snapshot per turn, after mulligans.
pub fn visit(seed: u64, decks: CensusDecks, mut observe: impl FnMut(&GameState)) {
    let template = census_template(Mode::SealedFra, seed, decks);
    let pilots = [crate::recommend::Pilot::default(); 2];
    let mut last = None;
    let mut hook = |g: &GameState| {
        if g.turn_number == 0
            || g.is_game_over()
            || g.pending_decision.is_some()
            || !g.stack.is_empty()
            || !matches!(g.step, crate::game::TurnStep::PreCombatMain)
            || last == Some(g.turn_number)
        {
            return;
        }
        last = Some(g.turn_number);
        observe(g);
    };
    crate::pod::play_pod_game_observed(&template, &pilots, 4000, seed, None, None, Some(&mut hook));
}

/// Optional shrinkage toward the prior only on concentrated FRA posteriors.
/// Apply before caching, leaving the default likelihood and all other formats intact.
pub(super) fn temper(logs: &mut [f64], max: f64) {
    static FLOOR: OnceLock<f64> = OnceLock::new();
    let floor = *FLOOR.get_or_init(|| {
        let x = std::env::var("CRAB_FRA_MIN_DECKS").map_or(0., |v| {
            v.parse::<f64>().expect("invalid effective deck floor")
        });
        assert!(x.is_finite() && x >= 0.);
        x
    });
    if floor <= 1. || !max.is_finite() {
        return;
    }
    let ess = |beta: f64| {
        let (mut a, mut b) = (0., 0.);
        for &l in logs.iter() {
            let w = ((l - max) * beta).exp();
            a += w;
            b += w * w;
        }
        a * a / b
    };
    if ess(1.) >= floor {
        return;
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..12 {
        let mid = (lo + hi) * 0.5;
        if ess(mid) < floor {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    for l in logs {
        *l = if lo == 0. { 0. } else { (*l - max) * lo };
    }
}
