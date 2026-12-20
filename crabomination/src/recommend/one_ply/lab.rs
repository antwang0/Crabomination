//! Experimental search controls. All options are opt-in and scoped to the candidate.
use super::*;
use crate::game::Target;
use std::{fs::File, io::Write, sync::Mutex};
type Row = Vec<f32>;
#[derive(serde::Deserialize)]
struct Layer {
    w: Vec<Row>,
    b: Row,
}
impl Layer {
    fn add(&self, y: &mut [f32], x: &[f32], offset: usize) {
        for (&a, w) in x.iter().zip(&self.w[offset..]) {
            assert_eq!(w.len(), y.len());
            for (z, v) in y.iter_mut().zip(w) {
                *z += a * v;
            }
        }
    }
    fn forward(&self, x: &[f32], hidden: bool) -> Row {
        assert_eq!(x.len(), self.w.len());
        let mut y = self.b.clone();
        self.add(&mut y, x, 0);
        Self::activate(y, hidden)
    }
    // All moves share the same state projection. Accumulate it once per menu.
    fn batch(&self, state: &[f32], arms: impl Iterator<Item = Row>) -> Vec<Row> {
        let mut common = self.b.clone();
        self.add(&mut common, state, 0);
        arms.map(|features| {
            assert_eq!(self.w.len(), state.len() + features.len());
            let mut y = common.clone();
            self.add(&mut y, &features, state.len());
            Self::activate(y, true)
        })
        .collect()
    }
    fn activate(mut y: Row, hidden: bool) -> Row {
        for v in &mut y {
            *v = if hidden {
                v.tanh()
            } else {
                1. / (1. + (-*v).exp())
            };
        }
        y
    }
}
#[derive(serde::Deserialize)]
struct Model {
    state: Layer,
    head: Layer,
    arm: Layer,
    out: Layer,
}
struct Options {
    adaptive: bool,
    tactical: bool,
    reserve: bool,
    teacher: Option<Mutex<File>>,
    model: Option<Model>,
    student: bool,
    rival: Option<usize>,
}
static OPT: OnceLock<Options> = OnceLock::new();
fn options() -> &'static Options {
    OPT.get_or_init(|| {
        let args: Vec<_> = std::env::args().collect();
        let flag = |x: &str| args.iter().any(|a| a == x);
        let path = |x: &str| args.windows(2).find(|p| p[0] == x).map(|p| p[1].clone());
        assert!(!(flag("--student") && flag("--belief")));
        Options {
            adaptive: flag("--adaptive"),
            tactical: flag("--tactical"),
            reserve: flag("--reserve-main"),
            teacher: path("--teacher").map(|p| Mutex::new(File::create(p).unwrap())),
            student: flag("--student"),
            model: path("--student")
                .or_else(|| path("--belief"))
                .map(|p| serde_json::from_reader(File::open(p).unwrap()).unwrap()),
            rival: path("--field-samples").map(|n| n.parse::<usize>().unwrap().max(1)),
        }
    })
}
pub fn rival() -> Option<usize> {
    options().rival
}
static LOG: [[AtomicU64; 9]; 5] = [const { [const { AtomicU64::new(0) }; 9] }; 5];
pub(super) fn report() {
    if options().reserve {
        eprintln!(
            "reserve compared switched_to_hold switched_to_spend incomplete {:?}",
            RESERVE.each_ref().map(|n| n.load(Relaxed))
        );
    }
    for (k, row) in KINDS.iter().zip(&LOG) {
        eprintln!("search {k} {:?}", row.each_ref().map(|v| v.load(Relaxed)));
    }
}
#[derive(Default)]
pub(super) struct Cache {
    rows: Vec<(crabomination_nn::EncodedState, f64)>,
    hits: u64,
    replies: u64,
}
impl Cache {
    pub(super) fn eval(&mut self, g: &GameState, s: usize) -> Option<f64> {
        let net = net_eval::net_for_state(g, net_eval::SLOT_BEST)?;
        let x = crate::server::encode::encode_state(g, s, net_eval::vocab());
        if let Some((_, p)) = self.rows.iter().rev().find(|(a, _)| a == &x) {
            self.hits += 1;
            return Some(*p);
        }
        let p = net.eval(x.clone()) as f64;
        if !p.is_finite() {
            return None;
        }
        if self.rows.len() < 128 {
            self.rows.push((x, p));
        }
        Some(p)
    }
}
fn state(g: &GameState, s: usize, k: usize) -> Row {
    let mut x = posterior::value::input(
        g,
        s,
        net_eval::win_prob(g, s, net_eval::SLOT_BEST).unwrap_or(0.5),
        false,
    )[..18]
        .to_vec();
    x.extend((0..5).map(|i| (k == i) as u8 as f32));
    let h = &g.players[1 - s].hand;
    use crate::card::{HELD_MANA_MASK, HELD_NO_LAND};
    x.push(
        h.iter()
            .filter(|c| c.hand_evidence & HELD_NO_LAND != 0)
            .count() as f32
            / 7.,
    );
    x.push(
        h.iter()
            .map(|c| (c.hand_evidence & HELD_MANA_MASK) as f32)
            .sum::<f32>()
            / 35.,
    );
    x.push(
        g.players[1 - s]
            .graveyard
            .iter()
            .filter(|c| c.definition.is_instant())
            .count() as f32
            / 5.,
    );
    x.push((posterior::fra::effective_decks(g, s).max(1.).ln() / 10.) as f32);
    x
}
fn arm(g: &GameState, s: usize, i: usize, a: &GameAction) -> Row {
    let mut x = vec![0.; 15];
    x[0] = (i == 0) as u8 as f32;
    match a {
        GameAction::PassPriority => x[1] = 1.,
        GameAction::PlayLand(_) | GameAction::PlayLandBack(_) => x[2] = 1.,
        GameAction::DeclareAttackers(v) => x[3] = v.len() as f32 / 5.,
        GameAction::DeclareBlockers(v) => x[4] = v.len() as f32 / 5.,
        GameAction::CastSpell {
            card_id,
            target,
            x_value,
            mode,
            additional_targets,
        } => {
            x[5] = 1.;
            if let Some(c) = g.players[s].hand.iter().find(|c| c.id == *card_id) {
                x[6] = c.definition.cost.cmc() as f32 / 8.;
                x[7] = c.definition.is_instant_speed() as u8 as f32;
                x[8] = c.definition.is_creature() as u8 as f32;
            }
            match target {
                Some(Target::Player(p)) => x[9] = if *p == s { 1. } else { -1. },
                Some(Target::Permanent(id)) => {
                    if let Some(c) = g.battlefield.iter().find(|c| c.id == *id) {
                        x[10] = if c.controller == s { 1. } else { -1. };
                        if !c.face_down {
                            x[11] = c.definition.cost.cmc() as f32 / 8.;
                        }
                    } else {
                        x[10] = 0.5;
                    }
                }
                None => {}
            }
            x[12] = x_value.unwrap_or(0) as f32 / 8.;
            x[13] = mode.map_or(0., |m| (m + 1) as f32 / 4.);
            x[14] = additional_targets.len() as f32 / 4.;
        }
        _ => {}
    }
    x
}
// Only called on sampled states or when writing supervised labels.
fn labels(g: &GameState, s: usize) -> Row {
    let mut y: Row = posterior::fra::labels(g, s)
        .1
        .map(|b| b as u8 as f32)
        .to_vec();
    let p = &g.players[1 - s];
    let cards = p.library.iter().chain(p.hand.iter());
    let n = cards.clone().count().max(1);
    y.push(
        (cards
            .clone()
            .filter(|c| c.definition.is_instant_speed())
            .count()
            * 10
            >= n) as u8 as f32,
    );
    y.push((cards.filter(|c| c.definition.is_creature()).count() * 3 >= n) as u8 as f32);
    y
}
pub(super) fn reply(
    g: &GameState,
    s: usize,
    base: &GameAction,
    w: EvalWeights,
    salt: u64,
    cache: &mut Cache,
) -> Option<GameAction> {
    let _pin = PinnedStreams::install(salt);
    let mut h = g.clone();
    posterior::Sampler::Evidence.redeal(&mut h, s, salt, posterior::universe(Mode::SealedFra));
    h.rng.reseed(salt ^ 0x8ae63);
    let mut m = decision_menu::concrete(&h, s, &w)?;
    honor_declaration(&mut m, base);
    m.moves.retain(|a| a != base);
    if m.moves.is_empty() {
        return None;
    }
    m.moves.insert(0, base.clone());
    let scores: Vec<_> = m
        .moves
        .iter()
        .take(8)
        .map(|a| score(h.clone(), s, a, w, salt, Horizon::Turn, cache))
        .collect();
    cache.replies += 1;
    Some(m.moves[winner(&scores)?].clone())
}
fn world(g: &GameState, s: usize, seed: u64, j: usize) -> (GameState, u64) {
    let salt = seed ^ (j as u64).wrapping_mul(0x9e3779b97f4a7c15);
    let mut h = g.clone();
    posterior::Sampler::Evidence.redeal(&mut h, s, salt, posterior::universe(Mode::SealedFra));
    h.rng.reseed(salt ^ 0x552ac);
    (h, salt)
}
fn mean(v: &[f64], weights: &[f64]) -> f64 {
    v.iter().zip(weights).map(|(a, b)| a * b).sum::<f64>() / weights[..v.len()].iter().sum::<f64>()
}
fn prune(scores: &[Vec<f64>], active: &mut Vec<usize>, best: usize) {
    let n = scores[best].len() as f64;
    active.retain(|&i| {
        let diff = scores[best].iter().zip(&scores[i]).map(|(a, b)| a - b);
        let d = diff.clone().sum::<f64>() / n;
        let se = (diff.map(|v| (v - d).powi(2)).sum::<f64>() / (n * (n - 1.))).sqrt();
        i == best || d <= 0.015 + 2. * se
    });
}
// Only extend actual tradeoffs. The two actions must differ in whether
// at least one currently payable instant is still available after the move.
#[allow(clippy::too_many_arguments)]
fn reservation(
    g: &GameState,
    s: usize,
    w: &EvalWeights,
    moves: &[GameAction],
    best: usize,
    active: &[usize],
    scores: &[Vec<f64>],
    weights: &[f64],
) -> Option<(usize, crate::card::CardId, bool)> {
    use super::super::instant::affordable;
    if g.active_player_idx != s
        || !g.step.is_main_phase()
        || !g.stack.is_empty()
        || g.pending_decision.is_some()
    {
        return None;
    }
    let eligible =
        |a: &GameAction| matches!(a, GameAction::PassPriority | GameAction::CastSpell { .. });
    if !eligible(&moves[best]) {
        return None;
    }
    let ids: Vec<_> = g.players[s]
        .hand
        .iter()
        .filter(|c| c.definition.is_instant() && affordable(g, s, c.id, w))
        .map(|c| c.id)
        .collect();
    if ids.is_empty() {
        return None;
    }
    let keeps = |i: usize| -> Option<Vec<bool>> {
        if matches!(moves[i], GameAction::PassPriority) {
            return Some(vec![true; ids.len()]);
        }
        let h = g.accept(moves[i].clone())?;
        // A payment awaiting a prompt hasn't spent the mana yet.
        if h.pending_decision.is_some() {
            return None;
        }
        Some(ids.iter().map(|&id| affordable(&h, s, id, w)).collect())
    };
    let initial = keeps(best)?;
    let leader = mean(&scores[best], weights);
    let mut candidates: Vec<_> = active
        .iter()
        .copied()
        .filter(|&i| i != best && eligible(&moves[i]) && leader - mean(&scores[i], weights) <= 0.05)
        .collect();
    candidates.sort_by(|&i, &j| mean(&scores[j], weights).total_cmp(&mean(&scores[i], weights)));
    for i in candidates {
        if let Some(after) = keeps(i)
            && let Some(j) = initial.iter().zip(after).position(|(a, b)| *a != b)
        {
            return Some((i, ids[j], initial[j]));
        }
    }
    None
}

static RESERVE: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

#[allow(clippy::too_many_arguments)]
pub(super) fn choose(
    g: &GameState,
    s: usize,
    k: usize,
    moves: &[GameAction],
    w: EvalWeights,
    seed: u64,
    cfg: &Config,
    rival: bool,
) -> Option<usize> {
    let opt = options();
    let adaptive = opt.adaptive && !rival;
    let forced = moves.len() == 1;
    if forced && (adaptive || opt.student && !rival) {
        return Some(0);
    }
    let n = if rival {
        opt.rival.unwrap()
    } else {
        cfg.samples
    };
    let w = EvalWeights {
        net_slot: net_eval::SLOT_BEST,
        ..w
    };
    let export = opt.teacher.is_some() && !rival && !forced;
    let mut belief = None;
    if !rival
        && !forced
        && let Some(model) = &opt.model
    {
        let z = model.state.forward(&state(g, s, k), true);
        if opt.student {
            let batch = model
                .arm
                .batch(&z, moves.iter().enumerate().map(|(i, a)| arm(g, s, i, a)));
            let scores: Vec<_> = batch
                .iter()
                .map(|v| {
                    let y = model.out.forward(v, false);
                    Some((y[0] + 0.1 * y[1]) as f64)
                })
                .collect();
            return winner(&scores);
        }
        belief = Some(model.head.forward(&z, false));
    }
    let mut active: Vec<_> = (0..moves.len()).collect();
    let mut scores = vec![vec![]; moves.len()];
    let mut cache = Cache::default();
    let mut weights = vec![];
    let mut events = vec![];
    let mut first = 0;
    let mut third = 0;
    let mut best = 0;
    let mut calls = 0;
    for j in 0..n {
        let (h, salt) = world(g, s, seed, j);
        if export || belief.is_some() {
            events.push(labels(&h, s));
        }
        weights.push(1.);
        if let Some(p) = &belief {
            // Self-normalized, tempered marginal ratios. Never discard a world.
            for (row, v) in events.iter().zip(&mut weights) {
                let mut log = 0.;
                for (i, &a) in row.iter().enumerate() {
                    let q = (events.iter().map(|e| e[i]).sum::<f32>() + 0.5)
                        / (events.len() as f32 + 1.);
                    let r = p[i + 1].clamp(0.02, 0.98);
                    log += if a > 0. {
                        (r / q).ln()
                    } else {
                        ((1. - r) / (1. - q)).ln()
                    };
                }
                *v = (0.25 * log as f64).exp().clamp(0.5, 2.);
            }
        }
        for &i in &active {
            scores[i].push(score(
                h.clone(),
                s,
                &moves[i],
                w,
                salt,
                if forced {
                    Horizon::Forced
                } else {
                    Horizon::Turn
                },
                &mut cache,
            )?);
            calls += 1;
        }
        best = active[0];
        for &i in &active[1..] {
            if mean(&scores[i], &weights) > mean(&scores[best], &weights) {
                best = i;
            }
        }
        if j == 0 {
            first = best;
        }
        if j == 2 {
            third = best;
        }
        if adaptive && !export && matches!(j, 2 | 4 | 8) && j + 1 < n {
            prune(&scores, &mut active, best);
            if active.len() == 1 {
                break;
            }
        }
    }
    let mut deep = false;
    if opt.tactical
        && !rival
        && active.len() > 1
        && (matches!(k, 1..=3) || moves.iter().any(|a| group(k, g, s, &moves[0], a) == 5))
    {
        active.sort_by(|&a, &b| mean(&scores[b], &weights).total_cmp(&mean(&scores[a], &weights)));
        let second = active[1];
        if mean(&scores[best], &weights) - mean(&scores[second], &weights) < 0.08 {
            deep = true;
            let mut diff = 0.;
            for (j, &wt) in weights.iter().take(3).enumerate() {
                let (h, salt) = world(g, s, seed, j);
                let mut val =
                    |i: usize| score(h.clone(), s, &moves[i], w, salt, Horizon::Reply, &mut cache);
                diff += wt * (val(second)? - val(best)?);
            }
            if diff > 0. {
                best = second;
            }
        }
    }
    if opt.reserve
        && !rival
        && k == 0
        && active.len() > 1
        && !deep
        && let Some((other, id, holding)) =
            reservation(g, s, &w, moves, best, &active, &scores, &weights)
    {
        RESERVE[0].fetch_add(1, Relaxed);
        // Match every sampled world. On a failed continuation retain the
        // original first-ply winner. Real future decisions replan as usual.
        let diff = weights.iter().enumerate().try_fold(0., |d, (j, &wt)| {
            let (h, salt) = world(g, s, seed, j);
            let mut val = |i: usize, keep: bool| {
                score(
                    h.clone(),
                    s,
                    &moves[i],
                    w,
                    salt,
                    Horizon::NextMain(keep.then_some(id)),
                    &mut cache,
                )
            };
            Some(d + wt * (val(other, !holding)? - val(best, holding)?))
        });
        match diff {
            None => {
                RESERVE[3].fetch_add(1, Relaxed);
            }
            Some(d) if d > 0. => {
                RESERVE[if holding { 2 } else { 1 }].fetch_add(1, Relaxed);
                best = other;
            }
            _ => {}
        }
    }
    if !forced && !rival {
        for (counter, v) in LOG[k].iter().zip([
            1,
            weights.len() as u64,
            calls,
            cache.hits,
            (first != best) as u64,
            (weights.len() >= 3 && third != best) as u64,
            deep as u64,
            cache.replies,
            (best != 0) as u64,
        ]) {
            counter.fetch_add(v, Relaxed);
        }
    }
    if export {
        let data = serde_json::json!({
            "x":state(g,s,k),
            "a":moves.iter().enumerate().map(|(i,a)|arm(g,s,i,a)).collect::<Vec<_>>(),
            "y":labels(g,s),
            "prior":events,
            "v":scores.iter().map(|v|mean(v,&weights)).collect::<Vec<_>>(),
            "best":best
        });
        writeln!(opt.teacher.as_ref().unwrap().lock().unwrap(), "{data}").unwrap();
    }
    Some(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive_retains_close_and_high_variance_alternatives() {
        let scores = vec![
            vec![0.6; 3],
            vec![0.59; 3],
            vec![0.4; 3],
            vec![0.9, 0.1, 0.2],
        ];
        let mut active = vec![0, 1, 2, 3];
        prune(&scores, &mut active, 0);
        assert_eq!(active, [0, 1, 3]);
        assert_eq!(mean(&[0., 1.], &[1., 3.]), 0.75);
    }
    #[test]
    fn batch_matches_scalar() {
        let layer = Layer {
            w: vec![vec![1., 2.], vec![3., 4.]],
            b: vec![0.1, 0.2],
        };
        let rows = layer.batch(&[0.7], [vec![0.1], vec![0.5]].into_iter());
        for (i, x) in [0.1, 0.5].into_iter().enumerate() {
            assert_eq!(rows[i], layer.forward(&[0.7, x], true));
        }
    }
    #[test]
    fn unseen_identity_is_label_only() {
        let mut a = crate::game::two_player_game();
        let mut b = a.clone();
        a.add_card_to_hand(1, crate::catalog::island());
        b.add_card_to_hand(1, crate::catalog::counterspell());
        assert_ne!(labels(&a, 0), labels(&b, 0));
        assert_eq!(state(&a, 0, 0), state(&b, 0, 0));
    }
}

#[cfg(test)]
mod reserve_tests {
    use super::*;
    use crate::{catalog, mana::Color};
    #[test]
    fn extends_only_through_next_opposing_first_main() {
        let mut g = crate::game::two_player_game();
        let t = g.turn_number;
        g.step = TurnStep::End;
        g.active_player_idx = 0;
        let h = Horizon::NextMain(None);
        assert!(h.ongoing(&g, t, 0));
        g.turn_number += 1;
        g.step = TurnStep::PreCombatMain;
        assert!(!h.ongoing(&g, t, 0)); // extra turn
        g.active_player_idx = 1;
        assert!(h.ongoing(&g, t, 0));
        assert!(!Horizon::Turn.ongoing(&g, t, 0));
        g.step = TurnStep::BeginCombat;
        assert!(!h.ongoing(&g, t, 0));
        g.turn_number += 1;
        g.step = TurnStep::Draw;
        assert!(!h.ongoing(&g, t, 0));
    }

    #[test]
    fn reservation_requires_a_close_mana_tradeoff() {
        let mut g = crate::game::two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        let card_id = g.add_card_to_hand(0, catalog::grizzly_bears());
        let counter = g.add_card_to_hand(0, catalog::counterspell());
        g.players[0].mana_pool.add(Color::Green, 1);
        g.players[0].mana_pool.add(Color::Blue, 2);
        let moves = [
            GameAction::PassPriority,
            GameAction::CastSpell {
                card_id,
                mode: None,
                target: None,
                additional_targets: vec![],
                x_value: None,
            },
        ];
        let check = |g: &GameState, v: f64| {
            reservation(
                g,
                0,
                &EvalWeights::default(),
                &moves,
                0,
                &[0, 1],
                &[vec![0.6], vec![v]],
                &[1.],
            )
        };
        assert_eq!(check(&g, 0.58), Some((1, counter, true)));
        assert_eq!(check(&g, 0.4), None);
        g.players[0].mana_pool.add_colorless(2);
        assert_eq!(check(&g, 0.58), None);
    }
}
