//! Opt-in FRA instant timing experiment. The same legal choices, hold policy
//! and paired simulation routine serve offline replay and live search.
use super::{Pilot, stop_reason};
use crate::card::{CardId, CardInstance};
use crate::effect::Effect;
use crate::game::{GameAction as A, GameState as G, Target, TurnStep, types::StackItem};
use crate::server::{
    bot::{self, BotStep, EvalWeights},
    decision_menu,
    mcts::PinnedStreams,
    net_eval, posterior,
};
use crate::table_selfplay::Mode;
use std::{
    io::Write,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

const KINDS: [&str; 5] = ["cast", "reserve", "response", "combat", "end"];
const WIDTH: usize = 36;
type Features = [f64; WIDTH];
#[derive(serde::Deserialize)]
struct Model {
    version: u8,
    weights: Vec<f64>,
    names: Vec<String>,
    margin: f64,
    search_margin: f64,
}
enum ModeRun {
    Collect(Mutex<std::fs::File>),
    Search(Model),
}
struct Config {
    run: ModeRun,
    samples: usize,
}
static CONFIG: OnceLock<Config> = OnceLock::new();
static STATS: [[AtomicU64; 4]; 5] = [const { [const { AtomicU64::new(0) }; 4] }; 5];

pub fn install(output: Option<String>, model: Option<String>, samples: usize) {
    if CONFIG.get().is_some() {
        return;
    }
    assert!(samples > 0);
    let run = match (output, model) {
        (Some(p), None) => ModeRun::Collect(Mutex::new(
            std::fs::File::create_new(p).expect("new instant dataset"),
        )),
        (None, Some(p)) => {
            let m: Model = serde_json::from_slice(&std::fs::read(p).expect("read instant model"))
                .expect("parse instant model");
            assert!(
                m.version == 1
                    && m.weights.len() == WIDTH + m.names.len()
                    && m.weights.iter().all(|v| v.is_finite())
                    && m.margin >= 0.
                    && m.search_margin >= 0.
            );
            ModeRun::Search(m)
        }
        _ => panic!("instant needs either --instant-data or --instant-model"),
    };
    assert!(CONFIG.set(Config { run, samples }).is_ok());
}
pub fn report() {
    if CONFIG.get().is_none() {
        return;
    }
    for (k, row) in KINDS.iter().zip(&STATS) {
        eprintln!(
            "instant {k} windows searched changed invalid {:?}",
            row.each_ref().map(|v| v.load(Relaxed))
        );
    }
    eprintln!("posterior {:?}", posterior::stats());
}

fn spell(a: &A) -> Option<CardId> {
    if let A::CastSpell { card_id, .. } = a {
        Some(*card_id)
    } else {
        None
    }
}
pub(super) fn affordable(g: &G, s: usize, id: CardId, w: &EvalWeights) -> bool {
    g.players[s]
        .hand
        .iter()
        .any(|c| c.id == id && bot::can_afford_in_state(g, s, c, w))
}
fn own_main(g: &G, s: usize) -> bool {
    g.active_player_idx == s && g.step.is_main_phase() && g.stack.is_empty()
}
// A pass alone would often spend the same mana in second main. Keep the
// selected card affordable across subsequent ordinary main-phase casts.
// Do not interfere with combat actions, land drops, or responses.
pub(super) fn protect(
    g: &G,
    s: usize,
    w: &EvalWeights,
    held: Option<(u32, CardId)>,
    step: BotStep,
) -> BotStep {
    if let Some((turn, id)) = held
        && g.turn_number == turn
        && own_main(g, s)
        && g.pending_decision.is_none()
        && let Some(cast) = spell(&step.action)
        && affordable(g, s, id, w)
        && (cast == id
            || g.accept(step.action.clone())
                .is_some_and(|h| !affordable(&h, s, id, w)))
        && g.would_accept(A::PassPriority)
    {
        return BotStep::plain(A::PassPriority);
    }
    step
}

struct Choice {
    action: A,
    hold: bool,
}
struct Window {
    kind: usize,
    id: CardId,
    arms: Vec<Choice>,
}
fn choices(g: &G, s: usize, w: &EvalWeights, a: &A) -> Option<Window> {
    if g.pending_decision.is_some()
        || g.player_with_priority() != s
        || !matches!(a, A::PassPriority | A::CastSpell { .. })
    {
        return None;
    }
    let main = own_main(g, s);
    let top = match g.stack.last() {
        Some(StackItem::Spell { card, caster, .. }) if *caster != s => Some(card.id),
        _ => None,
    };
    let mut ready = g.players[s]
        .hand
        .iter()
        .filter(|c| c.definition.is_instant() && bot::can_afford_in_state(g, s, c, w));
    let playing = spell(a).filter(|id| {
        g.players[s]
            .hand
            .iter()
            .any(|c| c.id == *id && c.definition.is_instant())
    });
    let mut arms = vec![Choice {
        action: a.clone(),
        hold: false,
    }];
    if main && spell(a).is_some() && playing.is_none() {
        let first = ready.next()?;
        let after = g.accept(a.clone())?;
        let id = std::iter::once(first)
            .chain(ready)
            .find(|c| !affordable(&after, s, c.id, w))?
            .id;
        if g.would_accept(A::PassPriority) {
            arms.push(Choice {
                action: A::PassPriority,
                hold: true,
            });
        }
        // Include a cheaper development line that still leaves interaction up.
        for alt in decision_menu::menu(g, s, w)?.moves {
            if let Some(other) = spell(&alt)
                && other != id
                && alt != *a
                && g.accept(alt.clone())
                    .is_some_and(|h| affordable(&h, s, id, w))
            {
                arms.push(Choice {
                    action: alt,
                    hold: true,
                });
                break;
            }
        }
        return (arms.len() > 1).then_some(Window { kind: 1, id, arms });
    }
    let kind = if top.is_some() {
        2
    } else if matches!(
        g.step,
        TurnStep::DeclareAttackers | TurnStep::DeclareBlockers
    ) && !g.attacking().is_empty()
        && (g.step != TurnStep::DeclareBlockers || g.blockers_declared())
    {
        3
    } else if g.step == TurnStep::End && g.active_player_idx != s {
        4
    } else if playing.is_some() && main {
        0
    } else {
        return None;
    };
    if playing.is_some() && g.would_accept(A::PassPriority) {
        arms.push(Choice {
            action: A::PassPriority,
            hold: main,
        });
    }
    if playing.is_none() && (!matches!(a, A::PassPriority) || ready.next().is_none()) {
        return None;
    }
    if g.stack.last().is_some() && top.is_none() {
        return None;
    }
    let mut moves = decision_menu::menu(g, s, w)?.moves;
    if let Some(id) = top {
        // A low-threat spell may never reach the heuristic counter picker.
        for c in g.players[s]
            .hand
            .iter()
            .filter(|c| c.definition.is_instant())
        {
            let counter = A::CastSpell {
                card_id: c.id,
                target: Some(Target::Permanent(id)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            };
            if c.definition.effect.any_nested(&|e| {
                matches!(
                    e,
                    Effect::CounterSpell { .. }
                        | Effect::CounterSpellToZone { .. }
                        | Effect::CounterSpellExileSameNamed { .. }
                )
            }) && g.would_accept(counter.clone())
            {
                moves.insert(0, counter);
            }
        }
    }
    let mut focus = playing;
    for alt in moves {
        let Some(id) = spell(&alt) else { continue };
        if focus.is_some_and(|f| f != id)
            || arms.iter().any(|x| x.action == alt)
            || !g.players[s]
                .hand
                .iter()
                .any(|c| c.id == id && c.definition.is_instant())
        {
            continue;
        }
        if !g.would_accept(alt.clone()) {
            continue;
        }
        focus = Some(id);
        arms.push(Choice {
            action: alt,
            hold: false,
        });
        if arms.len() >= 4 {
            break;
        }
    }
    let id = focus?;
    (arms.len() > 1).then_some(Window { kind, id, arms })
}

fn features(g: &G, s: usize, win: &Window, c: &CardInstance, arm: &Choice) -> Features {
    let mut x = [0.; WIDTH];
    x[win.kind] = 1.;
    let flag = |v: bool| if v { 1. } else { 0. };
    x[5] = flag(spell(&arm.action) == Some(c.id));
    x[6] = flag(arm.hold);
    x[7] = flag(matches!(arm.action, A::PassPriority));
    x[8] = flag(g.active_player_idx == s);
    x[9] = flag(g.step == TurnStep::PreCombatMain);
    x[10] = g.turn_number.min(20) as f64 / 20.;
    x[11] = c.definition.cost.cmc() as f64 / 6.;
    for (p, i) in [(s, 12), (1 - s, 17)] {
        x[i] = g.players[p].life as f64 / 20.;
        x[i + 1] = g.players[p].hand.len() as f64 / 7.;
        for b in g
            .battlefield
            .iter()
            .filter(|b| b.controller == p && !b.face_down)
        {
            if b.definition.is_land() && !b.tapped {
                x[i + 2] += 0.2;
            }
            if b.definition.is_creature() {
                x[i + 3] += 0.2;
                x[i + 4] += b.definition.power as f64 / 12.;
            }
        }
    }
    if let Some(StackItem::Spell { card, target, .. }) = g.stack.last() {
        x[22] = card.definition.cost.cmc() as f64 / 6.;
        x[23] = flag(target.is_some());
    }
    if let A::CastSpell {
        card_id, target, ..
    } = &arm.action
    {
        if let Some(other) = g.players[s].hand.iter().find(|v| v.id == *card_id) {
            x[24] = other.definition.cost.cmc() as f64 / 6.;
        }
        if let Some(Target::Permanent(t)) = target
            && let Some(v) = g.battlefield_find(*t)
            && !v.face_down
        {
            x[25] = flag(v.controller == s);
            x[26] = v.definition.cost.cmc() as f64 / 6.;
            x[27] = v.definition.power as f64 / 6.;
            x[28] = flag(g.attacking().iter().any(|a| a.attacker == *t));
            x[29] = flag(v.tapped);
        }
    }
    let e = &c.definition.effect;
    x[30] = flag(e.any_nested(&|e| {
        matches!(
            e,
            Effect::CounterSpell { .. }
                | Effect::CounterSpellToZone { .. }
                | Effect::CounterSpellExileSameNamed { .. }
        )
    }));
    x[31] = flag(e.any_nested(&|e| {
        matches!(
            e,
            Effect::Exile { .. }
                | Effect::Destroy { .. }
                | Effect::DestroyNoRegen { .. }
                | Effect::Sacrifice { .. }
                | Effect::DealDamage { .. }
        )
    }));
    x[32] = flag(e.any_nested(&|e| matches!(e, Effect::Move { .. } | Effect::Tap { .. })));
    x[33] = flag(e.any_nested(&|e| {
        matches!(
            e,
            Effect::PumpPT { .. } | Effect::SetBasePT { .. } | Effect::GrantKeyword { .. }
        )
    }));
    x[34] = g.attacking().len() as f64 / 5.;
    x[35] = flag(g.blockers_declared());
    x
}

// Compare candidate to the pilot, preserving context on the difference.
fn contrast(base: &Features, alt: &Features) -> Features {
    let mut x = *alt;
    for i in [5, 6, 7, 24, 25, 26, 27, 28, 29] {
        x[i] -= base[i];
    }
    x
}
struct Score {
    v: f64,
    used: bool,
}
fn rollout(
    mut g: G,
    s: usize,
    w: &EvalWeights,
    id: CardId,
    arm: &Choice,
    full: bool,
) -> Option<Score> {
    let turn = g.turn_number;
    let held = arm.hold.then_some((turn, id));
    let mut used = spell(&arm.action) == Some(id);
    g.perform_action(arm.action.clone()).ok()?;
    let mut bots = [Pilot::Scored(*w); 2].map(Pilot::build);
    let (mut n, mut stale) = (1, 0);
    while stop_reason(&g, n, 4000, stale).is_none() {
        if !full && (g.turn_number > turn + 1 || n >= 120) {
            return Some(Score {
                v: net_eval::win_prob(&g, s, net_eval::SLOT_BEST)? as f64,
                used,
            });
        }
        let before = n;
        for (p, b) in bots.iter_mut().enumerate() {
            let Some(step) = b.next_action_settled(&g, p) else {
                continue;
            };
            let step = if p == s {
                protect(&g, p, w, held, step)
            } else {
                step
            };
            let cast = p == s && spell(&step.action) == Some(id);
            if let Some(h) = step.settled {
                g = *h;
            } else if g.perform_action(step.action).is_err() {
                continue;
            }
            used |= cast;
            n += 1;
            if g.is_game_over() {
                break;
            }
        }
        stale = if before == n { stale + 1 } else { 0 };
    }
    Some(Score {
        v: g.game_over?.map_or(0.5, |p| if p == s { 1. } else { 0. }),
        used,
    })
}
#[allow(clippy::too_many_arguments)]
fn compare(
    g: &G,
    s: usize,
    w: &EvalWeights,
    win: &Window,
    indices: &[usize],
    seed: u64,
    n: usize,
    full: bool,
) -> Option<Vec<Vec<Score>>> {
    let mut results: Vec<Vec<_>> = indices.iter().map(|_| Vec::new()).collect();
    for k in 0..n {
        let salt = seed ^ (k as u64).wrapping_mul(0x9e3779b97f4a7c15);
        let mut d = g.clone();
        posterior::Sampler::Evidence.redeal(&mut d, s, salt, posterior::universe(Mode::SealedFra));
        d.rng.reseed(salt ^ 0x552ac);
        for (i, row) in indices.iter().zip(&mut results) {
            let _guard = PinnedStreams::install(salt);
            row.push(rollout(d.clone(), s, w, win.id, &win.arms[*i], full)?);
        }
    }
    Some(results)
}

#[derive(Default)]
pub(super) struct Tracker {
    held: Option<(u32, CardId)>,
    seen: [u32; 6],
}
impl Tracker {
    pub(super) fn choose(
        &mut self,
        g: &G,
        s: usize,
        seed: u64,
        pilot: Pilot,
        step: BotStep,
    ) -> BotStep {
        let Some(cfg) = CONFIG.get() else { return step };
        let Pilot::Scored(w) = pilot else { return step };
        if w.net_slot != net_eval::SLOT_CANDIDATE {
            return step;
        }
        if self.held.is_some_and(|(t, _)| t == g.turn_number) && own_main(g, s) {
            return protect(g, s, &w, self.held, step);
        }
        // Probing the move menu must not advance the pilot jitter stream.
        let _guard = PinnedStreams::install(0x4e05_1100 ^ g.turn_number as u64);
        let Some(win) = choices(g, s, &w, &step.action) else {
            return step;
        };
        let k = win.kind;
        let full = matches!(cfg.run, ModeRun::Collect(_));
        // Do not let the first attack consume the post-block opportunity.
        let slot = if k == 3 && g.step == TurnStep::DeclareBlockers {
            5
        } else {
            k
        };
        if self.seen[slot] != 0 && (full || self.seen[slot] == g.turn_number) {
            return step;
        }
        self.seen[slot] = g.turn_number;
        let stats = &STATS[k];
        stats[0].fetch_add(1, Relaxed);
        let c = g.players[s].hand.iter().find(|c| c.id == win.id).unwrap();
        let name = c.definition.name;
        let feats: Vec<_> = win
            .arms
            .iter()
            .map(|a| features(g, s, &win, c, a))
            .collect();
        let game = seed;
        // Live choices never rely on the hidden game shuffle seed.
        let salt = if full { game } else { 0x7C30_8455 };
        let seed = salt ^ ((k as u64) << 40) ^ ((s as u64) << 32) ^ g.turn_number as u64;
        let invalid = || {
            stats[3].fetch_add(1, Relaxed);
        };
        match &cfg.run {
            ModeRun::Collect(data) => {
                let ids: Vec<_> = (0..win.arms.len()).collect();
                let Some(scores) = compare(g, s, &w, &win, &ids, seed, cfg.samples, true) else {
                    invalid();
                    return step;
                };
                let rows: Vec<_> = win
                    .arms
                    .iter()
                    .enumerate()
                    .map(|(i, arm)| {
                        serde_json::json!({
                            "action": super::named_ids(g,&format!("{:?}",arm.action)),
                            "hold": arm.hold,
                            "x": contrast(&feats[0],&feats[i]).as_slice(),
                            "results": scores[i].iter().map(|r|r.v).collect::<Vec<_>>(),
                            "used": scores[i].iter().filter(|r|r.used).count()
                        })
                    })
                    .collect();
                let record = serde_json::json!({
                    "kind": KINDS[k], "name": name, "turn": g.turn_number,
                    "step": format!("{:?}",g.step), "game":game, "seed":seed,
                    "seat":s, "arms":rows
                });
                writeln!(data.lock().unwrap(), "{}", record).unwrap();
            }
            ModeRun::Search(m) => {
                let bonus = m
                    .names
                    .iter()
                    .position(|n| n == name)
                    .map_or(0., |j| m.weights[WIDTH + j]);
                let mut best = 0;
                let mut max = m.margin;
                for i in 1..feats.len() {
                    let x = contrast(&feats[0], &feats[i]);
                    let score = bonus + x.iter().zip(&m.weights).map(|(x, b)| x * b).sum::<f64>();
                    if score > max {
                        best = i;
                        max = score;
                    }
                }
                if best == 0 {
                    return step;
                }
                stats[1].fetch_add(1, Relaxed);
                let Some(scores) = compare(g, s, &w, &win, &[0, best], seed, cfg.samples, false)
                else {
                    invalid();
                    return step;
                };
                let gain = scores[1]
                    .iter()
                    .zip(&scores[0])
                    .map(|(a, b)| a.v - b.v)
                    .sum::<f64>()
                    / cfg.samples as f64;
                if gain > m.search_margin
                    && let Some(next) = g.accept(win.arms[best].action.clone())
                {
                    stats[2].fetch_add(1, Relaxed);
                    if win.arms[best].hold {
                        self.held = Some((g.turn_number, win.id));
                    }
                    return BotStep {
                        action: win.arms[best].action.clone(),
                        settled: Some(Box::new(next)),
                    };
                }
            }
        }
        step
    }
}
