//! Census: the instants / sorceries (`ABIL=1`: the activated abilities) that resolve on five
//! rich boards and change nothing. Each cast is compared with the same cast whose effect is
//! blanked. Not built with the workspace: copy it to `crabomination_tests/examples/inert.rs`,
//! `scripts/fast.sh build -p crabomination_tests --example inert`, run it (~10 min for all,
//! seconds for one name given as the argument, which prints every diff), delete the copy.
//! Read the output against the oracle text: most rows are the board's fault (no Goblin on it).
//! 2026-12-23: 8,105 spells -> 198 rows, 8,357 cards with abilities -> 324; six were bugs.
use crabomination::card::*;
use crabomination::catalog;
use crabomination::decision::*;
use crabomination::effect::Effect;
use crabomination::game::types::*;
use crabomination::game::*;
use crabomination::mana::Color;
use std::sync::Arc;

struct YesMan;
impl Decider for YesMan {
    fn decide(&mut self, d: &Decision) -> DecisionAnswer {
        match d {
            Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
            Decision::ChooseCards { candidates, max, eligible, .. } => DecisionAnswer::Cards(
                candidates.iter().map(|c| c.0).filter(|id| eligible.as_ref().is_none_or(|e| e.contains(id))).take(*max as usize).collect(),
            ),
            Decision::ChooseAmount { max, .. } => DecisionAnswer::Amount((*max).min(3)),
            Decision::NameCard { .. } => DecisionAnswer::NamedCard("Grizzly Bears".into()),
            Decision::SearchLibrary { candidates, .. } => DecisionAnswer::Search(candidates.first().map(|c| c.0)),
            _ => AutoDecider.decide(d),
        }
    }
    fn kind(&self) -> DeciderKind {
        DeciderKind::Scripted { answers: vec![], asked: vec![] }
    }
}

fn board(kind: usize) -> GameState {
    let mut g = multi_player_game(3);
    g.active_player_idx = if kind == 3 { 1 } else { 0 };
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.turn_number = 7;
    let bodies: Vec<fn() -> CardDefinition> = vec![
        catalog::grizzly_bears, catalog::hill_giant, catalog::serra_angel, catalog::llanowar_elves,
        catalog::ornithopter, catalog::isamaru_hound_of_konda, catalog::air_elemental,
        catalog::sol_ring, catalog::pacifism, catalog::glorious_anthem, catalog::bonesplitter,
        catalog::plains, catalog::island, catalog::swamp, catalog::mountain, catalog::forest, catalog::strip_mine,
    ];
    for seat in 0..3 {
        for f in [catalog::forest as fn() -> CardDefinition, catalog::grizzly_bears, catalog::lightning_bolt, catalog::ornithopter, catalog::island, catalog::serra_angel, catalog::plains, catalog::swamp, catalog::mountain, catalog::hill_giant, catalog::divination, catalog::glorious_anthem] {
            g.add_card_to_library(seat, f());
            g.add_card_to_library(seat, f());
        }
        let mut ids = vec![];
        for f in &bodies {
            let id = g.add_card_to_battlefield(seat, f());
            g.clear_sickness(id);
            ids.push(id);
        }
        let aura_host = ids[1];
        g.battlefield_find_mut(ids[8]).unwrap().attached_to = Some(aura_host);
        g.battlefield_find_mut(ids[10]).unwrap().attached_to = Some(ids[0]);
        g.battlefield_find_mut(ids[2]).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
        for i in [3usize, 13, 14] {
            g.battlefield_find_mut(ids[i]).unwrap().tapped = true;
        }
        for f in [catalog::grizzly_bears as fn() -> CardDefinition, catalog::lightning_bolt, catalog::divination, catalog::forest, catalog::sol_ring, catalog::pacifism, catalog::serra_angel] {
            g.add_card_to_graveyard(seat, f());
        }
        for f in [catalog::grizzly_bears as fn() -> CardDefinition, catalog::lightning_bolt, catalog::forest, catalog::serra_angel] {
            g.add_card_to_hand(seat, f());
        }
        g.players[seat].life = 15;
    }
    let flood = |g: &mut GameState, s: usize| {
        for c in Color::ALL {
            g.players[s].mana_pool.add(c, 8);
        }
        g.players[s].mana_pool.add_colorless(12);
    };
    let find = |g: &GameState, s: usize, n: &str| g.battlefield.iter().find(|c| c.controller == s && c.definition.name == n).unwrap().id;
    match kind {
        1 | 3 => {
            // An opponent's bolt, a creature spell of theirs beneath it.
            g.active_player_idx = 1;
            g.priority.player_with_priority = 1;
            flood(&mut g, 1);
            let bear = g.add_card_to_hand(1, catalog::craw_wurm());
            let _ = g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None });
            g.priority.player_with_priority = 1;
            eprintln!("stack {}", g.stack.len()); let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
            let mine = find(&g, 0, "Serra Angel");
            let _ = g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(if kind == 1 { Target::Permanent(mine) } else { Target::Player(0) }), additional_targets: vec![], mode: None, x_value: None });
        }
        2 | 4 => {
            let (a, d) = if kind == 2 { (0, 1) } else { (1, 0) };
            g.active_player_idx = a;
            g.priority.player_with_priority = a;
            g.step = TurnStep::DeclareAttackers;
            let atk: Vec<Attack> = ["Grizzly Bears", "Serra Angel", "Air Elemental"].iter().map(|n| Attack { attacker: find(&g, a, n), target: AttackTarget::Player(d) }).collect();
            let r = g.perform_action(GameAction::DeclareAttackers(atk)); if let Err(e) = r { eprintln!("attack: {e:?}"); }
            drain_stack(&mut g);
            g.step = TurnStep::DeclareBlockers;
            let bl = vec![(find(&g, d, "Grizzly Bears"), find(&g, a, "Grizzly Bears"))];
            g.priority.player_with_priority = d; let r = g.perform_action(GameAction::DeclareBlockers(bl)); if let Err(e) = r { eprintln!("block: {e:?}"); }
            drain_stack(&mut g);
        }
        _ => {}
    }
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    eprintln!("board {kind}: stack {} attacking {}", g.stack.len(), g.attacking().len());
    g
}

fn settle(g: &mut GameState) {
    g.decider = Box::new(YesMan);
    for _ in 0..60 {
        if g.stack.is_empty() || g.pending_decision.is_some() {
            return;
        }
        if g.resolve_top_of_stack().is_err() {
            return;
        }
    }
}

fn strip(v: &mut serde_json::Value, name: &str) {
    // The spell's own card reads differently in the control (its text is blank).
    match v {
        serde_json::Value::Object(m) => {
            if m.contains_key("definition") && m.get("id").is_some_and(|d| d.to_string() == name) {
                m.retain(|k, _| k == "id" || k == "controller");
            }
            for z in ["graveyard", "exile"] {
                if let Some(serde_json::Value::Array(a)) = m.get_mut(z) {
                    a.iter_mut().for_each(|c| *c = c.get("id").cloned().unwrap_or_default());
                }
            }
            m.values_mut().for_each(|x| strip(x, name));
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| strip(x, name)),
        _ => {}
    }
}

/// Top-level keys that differ (players' own keys one level down).
fn diff(a: &GameState, b: &GameState, name: &str) -> Vec<String> {
    let (mut a, mut b) = (serde_json::to_value(a).unwrap(), serde_json::to_value(b).unwrap());
    strip(&mut a, name);
    strip(&mut b, name);
    let mut out = vec![];
    fn walk(a: &serde_json::Value, b: &serde_json::Value, path: String, depth: usize, out: &mut Vec<String>) {
        if a == b {
            return;
        }
        if depth < 3 {
            if let (Some(x), Some(y)) = (a.as_object(), b.as_object()) {
                for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                    walk(x.get(k).unwrap_or(&serde_json::Value::Null), y.get(k).unwrap_or(&serde_json::Value::Null), format!("{path}.{k}"), depth + 1, out);
                }
                return;
            }
            if path.ends_with("players") && let (Some(x), Some(y)) = (a.as_array(), b.as_array()) {
                for (x, y) in x.iter().zip(y) {
                    walk(x, y, path.clone(), depth + 1, out);
                }
                return;
            }
        }
        out.push(path);
    }
    walk(&a, &b, String::new(), 0, &mut out);
    out.sort();
    out.dedup();
    out
}

const BORING: &[&str] = &["decider", "scratch", "log", "resolving_"];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let only = args.get(1).cloned();
    std::panic::set_hook(Box::new(|_| {}));
    let boards: Vec<GameState> = (0..5).map(board).collect();
    let boards = Arc::new(boards);
    let mut defs: Vec<CardDefinition> = crabomination_catalog::sets::all_factories::all_catalog_card_factories().map(|f| f()).collect();
    let shard: usize = std::env::var("SHARD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let abil = std::env::var("ABIL").is_ok();
    defs.retain(|d| (if abil { !d.activated_abilities.is_empty() } else { d.is_instant() || d.is_sorcery() }) && only.as_ref().is_none_or(|n| d.name == n));
    if std::env::var("NOOP").is_ok() { defs.iter_mut().for_each(|d| d.effect = Effect::MayDo { description: "x".into(), body: Box::new(Effect::Noop) }); }
    defs.sort_by_key(|d| d.name);
    defs.dedup_by_key(|d| d.name);
    eprintln!("{} spells", defs.len());
    let defs = Arc::new(defs);
    let next = Arc::new(std::sync::atomic::AtomicUsize::new(shard));
    let verbose = only.is_some();
    let hs: Vec<_> = (0..std::thread::available_parallelism().map_or(4, |n| n.get()))
        .map(|_| {
            let (defs, next, boards) = (defs.clone(), next.clone(), boards.clone());
            std::thread::Builder::new().stack_size(256 << 20).spawn(move || loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(d) = defs.get(i) else { return };
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| if abil { probe_abilities(d, &boards, verbose) } else { probe(d, &boards, verbose) }));
                match r {
                    Ok(None) => {}
                    Ok(Some(why)) => println!("{} | {}", d.name, why),
                    Err(_) => println!("{} | PANIC", d.name),
                }
            }).unwrap()
        })
        .collect();
    hs.into_iter().for_each(|h| h.join().unwrap());
}

/// `None` when some cast of it changed something.
fn probe(d: &CardDefinition, boards: &[GameState], verbose: bool) -> Option<String> {
    let mut casts = 0;
    for (bi, b) in boards.iter().enumerate() {
        if !d.is_instant() && bi != 0 {
            continue;
        }
        let mut g = b.clone();
        let id = g.add_card_to_hand(0, d.clone());
        let mut ents: Vec<Target> = (0..3).map(Target::Player).collect();
        // Opponents' first: a benefit for them is still a change.
        ents.extend(g.stack.iter().filter_map(|s| match s { StackItem::Spell { card, .. } => Some(Target::Permanent(card.id)), _ => None }));
        for s in [1usize, 0, 2] {
            ents.extend(g.battlefield.iter().filter(|c| c.controller == s).map(|c| Target::Permanent(c.id)));
        }
        for s in [0usize, 1] {
            ents.extend(g.players[s].graveyard.iter().map(|c| Target::Permanent(c.id)));
        }
        let x = Some(2);
        let text = format!("{:?}", d.effect);
        let modal = ["ChooseMode", "ChooseN", "Modes", "Escalate", "Spree", "Entwine"].iter().any(|k| text.contains(k));
        let modes: &[Option<usize>] = if modal { &[None, Some(0), Some(1), Some(2), Some(3)] } else { &[None] };
        let mut tried_here = 0;
        for &mode in modes {
            let cast = |ts: &[Target], x: Option<u32>| {
                let mut h = g.clone();
                h.decider = Box::new(YesMan);
                h.perform_action(GameAction::CastSpell { card_id: id, target: ts.first().cloned(), additional_targets: ts.iter().skip(1).cloned().collect(), mode, x_value: x }).ok().map(|_| h)
            };
            // `Some(true)`: cast and it did something; `Some(false)`: inert.
            let mut attempt = |ts: &[Target]| -> Option<bool> {
                let h = cast(ts, x)?;
                casts += 1;
                tried_here += 1;
                let at = h.stack.iter().rposition(|s| matches!(s, StackItem::Spell { card, .. } if card.id == id))?;
                let mut real = h.clone();
                let mut ctl = h;
                if let StackItem::Spell { card, .. } = &mut ctl.stack[at] {
                    let mut blank: CardDefinition = (**card.definition).clone();
                    blank.effect = Effect::Noop;
                    **card = CardInstance::new(id, Arc::new(blank), 0);
                }
                settle(&mut real);
                settle(&mut ctl);
                let sizes = |g: &GameState| -> Vec<i64> {
                    let mut v = vec![g.battlefield.len() as i64, g.exile.len() as i64, g.stack.len() as i64];
                    for p in &g.players { v.extend([p.life as i64, p.hand.len() as i64, p.library.len() as i64, p.graveyard.len() as i64]); }
                    v
                };
                if !verbose && sizes(&real) != sizes(&ctl) { return Some(true); }
                let dd: Vec<String> = diff(&real, &ctl, &id.0.to_string()).into_iter().filter(|k| !BORING.iter().any(|b| k.starts_with(&format!(".{b}")))).collect();
                if verbose { println!("board {bi} mode {mode:?} {ts:?}: {dd:?}"); return Some(false); }
                Some(!dd.is_empty())
            };
            if attempt(&[]) == Some(true) { return None; }
            let mut ones = vec![];
            for t in &ents {
                match attempt(std::slice::from_ref(t)) {
                    Some(true) => return None,
                    Some(false) => ones.push(t),
                    None => {}
                }
                if ones.len() > 12 { break; }
            }
            let pool: Vec<&Target> = if ones.is_empty() { ents.iter().step_by(2).take(30).collect() } else { ones.into_iter().take(5).collect() };
            let mut pairs = 0;
            'p: for a in &pool {
                for t in ents.iter() {
                    if t != *a {
                        match attempt(&[(*a).clone(), t.clone()]) {
                            Some(true) => return None,
                            Some(false) => { pairs += 1; if pairs > 12 { break 'p; } }
                            None => {}
                        }
                    }
                }
            }
            let _ = tried_here;
        }
    }
    if casts == 0 { Some("uncastable".into()) } else { Some(format!("inert after {casts} casts")) }
}

/// The activated abilities no activation of which changed anything.
fn probe_abilities(d: &CardDefinition, boards: &[GameState], verbose: bool) -> Option<String> {
    let mut bad = vec![];
    'ab: for index in 0..d.activated_abilities.len() {
        let mut acts = 0;
        for (bi, b) in boards.iter().enumerate() {
            let mut g = b.clone();
            let id = g.add_card_to_battlefield(0, d.clone());
            g.clear_sickness(id);
            for (k, n) in [(CounterType::PlusOnePlusOne, 3), (CounterType::Charge, 6)] {
                g.battlefield_find_mut(id).unwrap().add_counters(k, n);
            }
            if d.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
            let host = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name == "Serra Angel").map(|c| c.id);
            if d.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || d.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment) {
                g.battlefield_find_mut(id).unwrap().attached_to = host;
            }
            let mut ents: Vec<Target> = (0..3).map(Target::Player).collect();
            ents.extend(g.stack.iter().filter_map(|s| match s { StackItem::Spell { card, .. } => Some(Target::Permanent(card.id)), _ => None }));
            for s in [1usize, 0, 2] { ents.extend(g.battlefield.iter().filter(|c| c.controller == s).map(|c| Target::Permanent(c.id))); }
            for s in [0usize, 1] { ents.extend(g.players[s].graveyard.iter().map(|c| Target::Permanent(c.id))); }
            let depth = g.stack.len();
            for mode in [None, Some(0), Some(1)] {
                let mut attempt = |ts: &[Target]| -> Option<bool> {
                    let mut h = g.clone();
                    h.decider = Box::new(YesMan);
                    h.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: index, target: ts.first().cloned(), additional_targets: ts.iter().skip(1).cloned().collect(), mode, x_value: Some(2) }).ok()?;
                    acts += 1;
                    if h.stack.len() <= depth { return Some(true); }
                    let mut real = h.clone();
                    let mut ctl = h;
                    if let Some(StackItem::Trigger { effect, .. }) = ctl.stack.last_mut() { **effect = Effect::Noop; }
                    settle(&mut real);
                    settle(&mut ctl);
                    let dd: Vec<String> = diff(&real, &ctl, "-1").into_iter().filter(|k| !BORING.iter().any(|b| k.starts_with(&format!(".{b}")))).collect();
                    if verbose { println!("ability {index} board {bi} {ts:?}: {dd:?}"); }
                    Some(!dd.is_empty())
                };
                if attempt(&[]) == Some(true) { continue 'ab; }
                let mut ones = vec![];
                for t in &ents {
                    match attempt(std::slice::from_ref(t)) {
                        Some(true) => continue 'ab,
                        Some(false) => ones.push(t),
                        None => {}
                    }
                    if ones.len() > 10 { break; }
                }
                let pool: Vec<&Target> = if ones.is_empty() { ents.iter().step_by(3).take(16).collect() } else { ones.into_iter().take(4).collect() };
                let mut pairs = 0;
                'p: for a in &pool {
                    for t in ents.iter() {
                        if t != *a {
                            match attempt(&[(*a).clone(), t.clone()]) {
                                Some(true) => continue 'ab,
                                Some(false) => { pairs += 1; if pairs > 10 { break 'p; } }
                                None => {}
                            }
                        }
                    }
                }
            }
        }
        bad.push(format!("{index}:{}", if acts == 0 { "refused" } else { "inert" }));
    }
    (!bad.is_empty()).then(|| bad.join(" "))
}
