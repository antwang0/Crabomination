//! Census: the instants / sorceries (`ABIL=1`: the activated abilities) that resolve on five
//! rich boards and change nothing. Each cast is compared with the same cast whose effect is
//! blanked. Not built with the workspace: copy it to `crabomination_tests/examples/inert.rs`,
//! `scripts/fast.sh build -p crabomination_tests --example inert`, run it (~10 min for all,
//! seconds for one name given as the argument, which prints every diff), delete the copy.
//! Read the output against the oracle text: most rows are the board's fault (no Goblin on it).
//! `TRIG=1` runs every triggered ability through a battery of events (cast it, attack, block, die,
//! three turns, spells of every kind from every seat ..) beside a twin whose trigger does nothing:
//! `silent` never went on the stack, `inert` did and changed nothing.
//! `KILL=1`: triggers that do something for their controller when the player across the table
//! survives the event and nothing when it puts them out (CR 608.2b, 800.4a; Toski, 2026-12-24).
//! `AIM=1`: triggers that treat two like opponents differently: what an event of seat 1's does to
//! seats 0, 1, 2 against what the same event of seat 2's does to 0, 2, 1. A free choice of target
//! differs rightly; "that player" and "defending player" may not.
//! `SUM=1`: triggers that hear one event befall two opponents at once as other than each of them
//! apart. "One or more" and "once each turn" differ rightly (CR 603.2c / 603.2h).
//! `PAIR=1`: triggers of which a second copy of the card adds nothing.
//! `TWICE=1`: a trigger a doubler repeats against the same trigger printed twice (CR 603.2d);
//! `!` marks an event the doubler did nothing for.
//! `STAT=1`: static abilities of which a second copy adds nothing.
//! `ORDER=1`: permanents that do something else when they came before the rest of the board.
//! `REV=1`: instants and sorceries that do something else on a board laid out the other way round.
//! `MASS=1`: permanents that enter with others from a graveyard and depend on who was buried first.
//! `MANA=1`: anything that charges as it resolves (ward, "unless", "you may pay"), off a full pool
//! and off untapped sources, in a Commander game: the two should end alike.
//! 2026-12-23: 8,105 spells -> 198 rows, 8,357 cards with abilities -> 324; six were bugs.
use crabomination::card::*;
use crabomination::catalog;
use crabomination::decision::*;
use crabomination::effect::{Effect, StaticAbility, StaticEffect, EventKind, EventScope, PlayerRef, Selector, Value, ZoneDest};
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
            Decision::Discard { hand, count, .. } => DecisionAnswer::Discard(hand.iter().map(|c| c.0).take(*count as usize).collect()),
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
    board_after(kind, None).0
}

/// [`board`], with `first` on seat 0's battlefield before everything else.
fn board_after(kind: usize, first: Option<&CardDefinition>) -> (GameState, Option<CardId>) {
    laid_out(kind, first, false)
}

fn laid_out(kind: usize, first: Option<&CardDefinition>, reversed: bool) -> (GameState, Option<CardId>) {
    let mut g = multi_player_game(3);
    let first = first.map(|d| g.add_card_to_battlefield(0, d.clone()));
    g.active_player_idx = if kind == 3 { 1 } else { 0 };
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.turn_number = 7;
    let mut bodies: Vec<fn() -> CardDefinition> = vec![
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
        if reversed && seat == 0 { bodies.reverse(); }
        for f in &bodies {
            let id = g.add_card_to_battlefield(seat, f());
            g.clear_sickness(id);
            ids.push(id);
        }
        if reversed { ids.reverse(); }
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
            g.priority.player_with_priority = d; let r = g.perform_action(GameAction::DeclareBlockers(bl)); if let Err(e) = r { eprintln!("block: {e:?} at {:?}", g.step); }
            drain_stack(&mut g);
        }
        _ => {}
    }
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    if first.is_none() { eprintln!("board {kind}: stack {} attacking {}", g.stack.len(), g.attacking().len()); }
    (g, first)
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
            if m.get("id").is_some_and(|d| d.to_string() == name) {
                m.remove("live_def");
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
    if std::env::var("LOUD").is_err() { std::panic::set_hook(Box::new(|_| {})); }
    let boards: Vec<GameState> = (0..5).map(board).collect();
    let kill = ["KILL", "AIM", "SUM", "PAIR", "TWICE"].iter().any(|k| std::env::var(k).is_ok());
    let trig = kill || std::env::var("TRIG").is_ok();
    let mana = std::env::var("MANA").is_ok();
    let stat = std::env::var("STAT").is_ok();
    let order = std::env::var("ORDER").is_ok();
    let rev = std::env::var("REV").is_ok();
    let mass = std::env::var("MASS").is_ok();
    let boards = Arc::new(if trig || mana || stat || order || mass { vec![trigger_board(&boards[0])] } else { boards });
    let mut defs: Vec<CardDefinition> = crabomination_catalog::sets::all_factories::all_catalog_card_factories().map(|f| f()).collect();
    let shard: usize = std::env::var("SHARD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let abil = std::env::var("ABIL").is_ok();
    defs.retain(|d| (if mana { true } else if mass { !d.is_instant() && !d.is_sorcery() && !d.is_land() } else if order { !d.is_instant() && !d.is_sorcery() && (!d.triggered_abilities.is_empty() || !d.static_abilities.is_empty()) } else if stat { !d.static_abilities.is_empty() } else if trig { !d.triggered_abilities.is_empty() } else if abil { !d.activated_abilities.is_empty() } else { d.is_instant() || d.is_sorcery() }) && only.as_ref().is_none_or(|n| d.name == n));
    if std::env::var("NOOP").is_ok() { defs.iter_mut().for_each(|d| d.effect = Effect::MayDo { description: "x".into(), body: Box::new(Effect::Noop) }); }
    defs.sort_by_key(|d| d.name);
    defs.dedup_by_key(|d| d.name);
    // `PART=k/n`: every n-th card from the k-th.
    if let Some((k, n)) = std::env::var("PART").ok().and_then(|p| p.split_once('/').and_then(|(k, n)| Some((k.parse::<usize>().ok()?, n.parse::<usize>().ok()?)))) {
        defs = defs.into_iter().enumerate().filter(|(i, _)| i % n == k).map(|(_, d)| d).collect();
    }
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
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| if mass { probe_mass(d, &boards[0], verbose) } else if rev { probe_reversed(d, verbose) } else if order { probe_order(d, &boards[0], verbose) } else if stat { probe_static(d, &boards[0], verbose) } else if mana { probe_mana(d, &boards[0], verbose) } else if std::env::var("TWICE").is_ok() { probe_twice(d, &boards[0], verbose) } else if std::env::var("PAIR").is_ok() { probe_pair(d, &boards[0], verbose) } else if std::env::var("SUM").is_ok() { probe_sum(d, &boards[0], verbose) } else if std::env::var("AIM").is_ok() { probe_aim(d, &boards[0], verbose) } else if kill { probe_kill(d, &boards[0], verbose) } else if trig { probe_triggers(d, &boards[0], verbose) } else if abil { probe_abilities(d, &boards, verbose) } else { probe(d, &boards, verbose) }));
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

// ── Triggered abilities ──────────────────────────────────────────────────────

fn by_name(n: &str) -> CardDefinition {
    dex().get(n).unwrap_or_else(|| panic!("no {n}"))()
}

fn has(n: &str) -> bool {
    dex().contains_key(n)
}

fn dex() -> &'static std::collections::HashMap<&'static str, crabomination_catalog::CardFactory> {
    static DEX: std::sync::OnceLock<std::collections::HashMap<&'static str, crabomination_catalog::CardFactory>> = std::sync::OnceLock::new();
    DEX.get_or_init(|| crabomination_catalog::sets::all_factories::all_catalog_card_factories().map(|f| (f().name, f)).collect())
}

fn flood(g: &mut GameState, s: usize) {
    for c in Color::ALL {
        g.players[s].mana_pool.add(c, 8);
    }
    g.players[s].mana_pool.add_colorless(12);
}

fn named(g: &GameState, s: usize, n: &str) -> Option<CardId> {
    g.battlefield.iter().find(|c| c.controller == s && c.definition.name == n).map(|c| c.id)
}

/// Settles the stack by passing, noting whether `src`'s blanked trigger was on it.
fn run_down(g: &mut GameState, src: CardId, fired: &mut bool) {
    // Nobody across the table can pay a tax.
    if MINE.get() == 0 {
        for s in 1..g.players.len() {
            g.players[s].mana_pool.empty();
        }
    }
    let theirs: Vec<CardId> = g.battlefield.iter().filter(|c| c.controller != 0 && !c.definition.is_creature()).map(|c| c.id).collect();
    if MINE.get() == 0 { theirs.into_iter().for_each(|x| g.battlefield_find_mut(x).unwrap().tapped = true); }
    for _ in 0..240 {
        purse(g);
        *fired |= g.stack.iter().any(|s| matches!(s, StackItem::Trigger { source, effect, activated: false, .. } if *source == src && is_mark(effect)));
        if g.stack.is_empty() || g.pending_decision.is_some() || g.perform_action(GameAction::PassPriority).is_err() {
            return;
        }
    }
}

/// The twin's trigger: a no-op no card prints.
fn mark() -> Effect {
    Effect::Seq(vec![Effect::Noop, Effect::Noop, Effect::Noop])
}

fn is_mark(e: &Effect) -> bool {
    format!("{e:?}").contains("Seq([Noop, Noop, Noop])")
}

fn act(g: &mut GameState, seat: usize, a: GameAction) -> bool {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let r = g.perform_action(a);
    if let Err(e) = &r && std::env::var("DUMP").is_ok() { println!("  refused: {e:?}"); }
    r.is_ok()
}

fn cast(g: &mut GameState, seat: usize, n: &str, t: Option<Target>, src: CardId, f: &mut bool) {
    let def = by_name(n);
    if g.active_player_idx != seat && !def.is_instant() {
        turn_of(g, seat);
    }
    let id = g.add_card_to_hand(seat, def);
    act(g, seat, GameAction::CastSpell { card_id: id, target: t, additional_targets: vec![], mode: None, x_value: Some(2) });
    run_down(g, src, f);
}

fn turn_of(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = seat;
}

/// Passes until the turn number has moved `turns` times.
fn pass_turns(g: &mut GameState, turns: u32, src: CardId, f: &mut bool) {
    let end = g.turn_number as u64 + turns as u64;
    for _ in 0..400 {
        *f |= g.stack.iter().any(|s| matches!(s, StackItem::Trigger { source, effect, activated: false, .. } if *source == src && is_mark(effect)));
        if g.turn_number as u64 >= end || g.pending_decision.is_some() || g.is_game_over() || g.perform_action(GameAction::PassPriority).is_err() {
            return;
        }
    }
}

/// `atk` (all `a`'s) attack `d`; `blk` pairs block; the whole combat is played.
fn combat(g: &mut GameState, a: usize, d: usize, atk: &[CardId], blk: &[(CardId, CardId)], src: CardId, f: &mut bool) {
    turn_of(g, a);
    for x in atk {
        g.clear_sickness(*x);
        if let Some(c) = g.battlefield_find_mut(*x) { c.tapped = false; }
    }
    g.step = TurnStep::BeginCombat;
    for _ in 0..12 {
        if g.step == TurnStep::DeclareAttackers || g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
    }
    g.step = TurnStep::DeclareAttackers;
    let v: Vec<Attack> = atk.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(d) }).collect();
    if let Err(e) = g.perform_action(GameAction::DeclareAttackers(v)) {
        if std::env::var("DUMP").is_ok() { println!("attack {atk:?}: {e:?}"); }
        return;
    }
    run_down(g, src, f);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = d;
    if let Err(e) = g.perform_action(GameAction::DeclareBlockers(blk.to_vec())) && std::env::var("DUMP").is_ok() {
        println!("block: {e:?} at {:?}", g.step);
    }
    run_down(g, src, f);
    for _ in 0..40 {
        *f |= g.stack.iter().any(|s| matches!(s, StackItem::Trigger { source, effect, activated: false, .. } if *source == src && is_mark(effect)));
        if g.step == TurnStep::PostCombatMain || g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
    }
}

/// `seat`'s creatures that could attack.
fn able(g: &GameState, seat: usize) -> Vec<CardId> {
    let hosts: Vec<CardId> = g.battlefield.iter().filter(|c| c.definition.name == "Pacifism").filter_map(|c| c.attached_to).collect();
    g.battlefield
        .iter()
        .filter(|c| c.controller == seat && !c.tapped && !hosts.contains(&c.id))
        .filter(|c| g.computed_permanent(c.id).is_some_and(|p| p.card_types().contains(&CardType::Creature) && !p.keywords().contains(&Keyword::Defender)))
        .map(|c| c.id)
        .collect()
}

type Step = (&'static str, fn(&mut GameState, CardId, &mut bool));

/// Events played at a card on seat 0's battlefield, the likely ones first.
const BATTERY: &[Step] = &[
    ("spells", |g, s, f| {
        for n in ["Grizzly Bears", "Sol Ring", "Glorious Anthem", "Divination", "Isamaru, Hound of Konda", "Craw Wurm", "Universal Automaton", "Baleful Strix", "Gravecrawler", "Monastery Swiftspear", "Jace Beleren", "Healing Salve"] {
            cast(g, 0, n, (n == "Healing Salve").then_some(Target::Player(0)), s, f);
        }
    }),
    ("bolts", |g, s, f| {
        cast(g, 0, "Lightning Bolt", Some(Target::Player(1)), s, f);
        cast(g, 0, "Giant Growth", Some(Target::Permanent(s)), s, f);
        let t = named(g, 1, "Hill Giant").map(Target::Permanent);
        cast(g, 0, "Murder", t, s, f);
        cast(g, 1, "Lightning Bolt", Some(Target::Player(0)), s, f);
    }),
    ("attack", |g, s, f| {
        if let Some(e) = named(g, 0, "Woodland Changeling") {
            act(g, 0, GameAction::Saddle { mount: s, creatures: vec![e] });
            act(g, 0, GameAction::Crew { vehicle: s, crew_creatures: vec![e] });
            run_down(g, s, f);
        }
        let host = g.battlefield_find(s).and_then(|c| c.attached_to).filter(|h| g.battlefield_find(*h).is_some());
        let mut v = vec![];
        v.extend(g.computed_permanent(s).filter(|c| c.card_types().contains(&CardType::Creature)).map(|_| s));
        v.extend(host.or_else(|| named(g, 0, "Serra Angel")));
        v.extend(named(g, 0, "Grizzly Bears"));
        combat(g, 0, 1, &v, &[], s, f);
    }),
    ("attack-alone", |g, s, f| combat(g, 0, 1, &[s], &[], s, f)),
    ("attack-all", |g, s, f| {
        let all = able(g, 0);
        let blk = match (named(g, 1, "Universal Automaton"), named(g, 1, "Air Elemental"), named(g, 0, "Grizzly Bears"), named(g, 0, "Woodland Changeling")) {
            (Some(x), Some(y), Some(a), Some(b)) => vec![(x, b), (y, a)],
            _ => vec![],
        };
        combat(g, 0, 1, &all, &blk, s, f);
    }),
    ("attacked-all", |g, s, f| {
        let all = able(g, 1);
        combat(g, 1, 0, &all, &[], s, f);
    }),
    ("attack-walker", |g, s, f| {
        let host = g.battlefield_find(s).and_then(|c| c.attached_to).unwrap_or(s);
        turn_of(g, 0);
        g.step = TurnStep::DeclareAttackers;
        if let Some(j) = named(g, 1, "Jace Beleren") {
            let mut v = vec![Attack { attacker: host, target: AttackTarget::Planeswalker(j) }];
            v.extend(named(g, 0, "Serra Angel").filter(|a| *a != host).map(|attacker| Attack { attacker, target: AttackTarget::Planeswalker(j) }));
            if g.perform_action(GameAction::DeclareAttackers(v.clone())).is_err() {
                v.remove(0);
                let _ = g.perform_action(GameAction::DeclareAttackers(v));
            }
            run_down(g, s, f);
            for _ in 0..40 {
                *f |= g.stack.iter().any(|x| matches!(x, StackItem::Trigger { source, effect, activated: false, .. } if *source == s && is_mark(effect)));
                if g.step == TurnStep::PostCombatMain || g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        }
    }),
    ("block-flyer", |g, s, f| {
        let me = g.battlefield_find(s).and_then(|c| c.attached_to).unwrap_or(s);
        if let Some(a) = named(g, 1, "Air Elemental") {
            combat(g, 1, 0, &[a], &[(me, a)], s, f);
        }
    }),
    ("attack-blocked", |g, s, f| {
        let me = g.battlefield_find(s).and_then(|c| c.attached_to).unwrap_or(s);
        if let (Some(x), Some(y)) = (named(g, 1, "Serra Angel"), named(g, 1, "Air Elemental")) {
            combat(g, 0, 1, &[me], &[(x, me), (y, me)], s, f);
        }
        if let (Some(me), Some(x)) = (g.battlefield_find(me).map(|c| c.id), named(g, 1, "Universal Automaton")) {
            g.battlefield_find_mut(me).unwrap().tapped = false;
            combat(g, 0, 1, &[me], &[(x, me)], s, f);
        }
    }),
    ("block", |g, s, f| {
        let me = g.battlefield_find(s).and_then(|c| c.attached_to).unwrap_or(s);
        if let (Some(a), Some(b)) = (named(g, 1, "Grizzly Bears"), named(g, 1, "Isamaru, Hound of Konda")) {
            combat(g, 1, 0, &[a, b], &[(me, a)], s, f);
        }
    }),
    ("attacked", |g, s, f| {
        if let (Some(a), Some(b), Some(c), Some(x), Some(y)) = (named(g, 1, "Serra Angel"), named(g, 1, "Universal Automaton"), named(g, 1, "Air Elemental"), named(g, 0, "Woodland Changeling"), named(g, 0, "Universal Automaton")) {
            combat(g, 1, 0, &[a, b, c], &[(x, b), (y, b)], s, f);
        }
    }),
    ("others-fight", |g, s, f| {
        if let (Some(a), Some(b)) = (named(g, 1, "Serra Angel"), named(g, 1, "Air Elemental")) {
            combat(g, 1, 2, &[a, b], &[], s, f);
        }
    }),
    ("turns", |g, s, f| pass_turns(g, 4, s, f)),
    ("dies", |g, s, f| {
        let k = if g.battlefield_find(s).is_some_and(|c| c.definition.is_creature()) { "Murder" } else { "Vindicate" };
        cast(g, 1, k, Some(Target::Permanent(s)), s, f);
        pass_turns(g, 2, s, f);
    }),
    ("others-die", |g, s, f| {
        for (seat, n) in [(0, "Grizzly Bears"), (1, "Grizzly Bears"), (0, "Ornithopter"), (0, "Sol Ring"), (1, "Sol Ring"), (0, "Forest"), (0, "Pacifism"), (0, "Bonesplitter")] {
            let t = named(g, seat, n).map(Target::Permanent);
            cast(g, 0, "Vindicate", t, s, f);
        }
    }),
    ("host-dies", |g, s, f| {
        let t = g.battlefield_find(s).and_then(|c| c.attached_to).map(Target::Permanent);
        cast(g, 1, "Murder", t, s, f);
    }),
    ("wrath", |g, s, f| cast(g, 1, "Wrath of God", None, s, f)),
    ("lands", |g, s, f| {
        for seat in [0, 1] {
            turn_of(g, seat);
            g.players[seat].lands_played_this_turn = 0;
            for n in ["Forest", "Strip Mine", "Urborg, Tomb of Yawgmoth", "Evolving Wilds"] {
                let id = g.add_card_to_hand(seat, by_name(n));
                g.players[seat].lands_played_this_turn = 0;
                act(g, seat, GameAction::PlayLand(id));
                run_down(g, s, f);
            }
        }
    }),
    ("theirs", |g, s, f| {
        cast(g, 1, "Opt", None, s, f);
        turn_of(g, 1);
        for n in ["Grizzly Bears", "Sol Ring", "Glorious Anthem", "Divination", "Isamaru, Hound of Konda", "Craw Wurm", "Universal Automaton", "Gravecrawler", "Jace Beleren"] {
            cast(g, 1, n, None, s, f);
        }
    }),
    ("cards", |g, s, f| {
        for (seat, n, t) in [(0, "Mind Rot", 0), (0, "Mind Rot", 1), (1, "Mind Rot", 0), (0, "Opt", 9), (0, "Notion Rain", 9), (0, "Tome Scour", 0), (0, "Tome Scour", 1), (0, "Wheel of Fortune", 9), (0, "Rampant Growth", 9)] {
            cast(g, seat, n, (t < 9).then_some(Target::Player(t)), s, f);
        }
    }),
    ("life", |g, s, f| {
        for (seat, n, t) in [(0, "Healing Salve", 0), (0, "Night's Whisper", 9), (1, "Healing Salve", 1), (1, "Night's Whisper", 9), (0, "Lava Spike", 1), (0, "Earthquake", 9)] {
            cast(g, seat, n, (t < 9).then_some(Target::Player(t)), s, f);
        }
    }),
    ("tokens", |g, s, f| {
        for n in ["Raise the Alarm", "Thraben Inspector", "Big Score", "Hordeling Outburst", "Battlegrowth", "Steady Progress", "Tezzeret's Gambit"] {
            let t = (n == "Battlegrowth").then_some(Target::Permanent(s));
            cast(g, 0, n, t, s, f);
        }
        cast(g, 1, "Raise the Alarm", None, s, f);
        for n in ["Clue", "Treasure", "Food", "Blood"] {
            for i in 0..2 {
                if let Some(id) = named(g, 0, n) {
                    act(g, 0, GameAction::ActivateAbility { card_id: id, ability_index: i, target: None, additional_targets: vec![], mode: None, x_value: None });
                    run_down(g, s, f);
                }
            }
        }
    }),
    ("bounce", |g, s, f| {
        for (seat, n, v) in [(0, "Grizzly Bears", "Unsummon"), (1, "Grizzly Bears", "Unsummon"), (0, "Hill Giant", "Swords to Plowshares"), (1, "Hill Giant", "Swords to Plowshares"), (0, "Sol Ring", "Anguished Unmaking"), (0, "Ornithopter", "Anguished Unmaking"), (0, "Serra Angel", "Cloudshift")] {
            let t = named(g, seat, n).map(Target::Permanent);
            cast(g, 0, v, t, s, f);
        }
        cast(g, 0, "Regrowth", g.players[0].graveyard.last().map(|c| Target::Permanent(c.id)), s, f);
        cast(g, 0, "Zombify", g.players[0].graveyard.iter().find(|c| c.definition.is_creature()).map(|c| Target::Permanent(c.id)), s, f);
        cast(g, 0, "Tormod's Crypt", None, s, f);
    }),
    ("self-leaves", |g, s, f| {
        cast(g, 0, "Boomerang", Some(Target::Permanent(s)), s, f);
    }),
    ("self-exiled", |g, s, f| {
        cast(g, 0, "Anguished Unmaking", Some(Target::Permanent(s)), s, f);
        pass_turns(g, 1, s, f);
    }),
    ("self-damaged", |g, s, f| {
        cast(g, 1, "Shock", Some(Target::Permanent(s)), s, f);
        cast(g, 0, "Shock", Some(Target::Permanent(s)), s, f);
    }),
    ("tap", |g, s, f| {
        for n in ["Plains", "Forest", "Swamp", "Mountain", "Island", "Strip Mine", "Sol Ring", "Llanowar Elves"] {
            for seat in [0, 1] {
                if let Some(id) = named(g, seat, n) {
                    if let Some(c) = g.battlefield_find_mut(id) { c.tapped = false; }
                    act(g, seat, GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], mode: None, x_value: None });
                    run_down(g, s, f);
                }
            }
        }
        for i in 0..4 {
            act(g, 0, GameAction::ActivateAbility { card_id: s, ability_index: i, target: None, additional_targets: vec![], mode: None, x_value: Some(2) });
            run_down(g, s, f);
        }
        cast(g, 1, "Icy Manipulator", None, s, f);
        if let Some(id) = named(g, 1, "Icy Manipulator") {
            act(g, 1, GameAction::ActivateAbility { card_id: id, ability_index: 0, target: Some(Target::Permanent(s)), additional_targets: vec![], mode: None, x_value: None });
            run_down(g, s, f);
        }
        pass_turns(g, 4, s, f);
    }),
    ("sacrifices", |g, s, f| {
        for (seat, n, t) in [(0, "Diabolic Edict", 1), (1, "Diabolic Edict", 0), (0, "Innocent Blood", 9), (0, "Smallpox", 9)] {
            cast(g, seat, n, (t < 9).then_some(Target::Player(t)), s, f);
        }
        let t = named(g, 0, "Serra Angel").map(Target::Permanent);
        cast(g, 0, "Scar", t, s, f);
    }),
    ("on-theirs", |g, s, f| {
        turn_of(g, 1);
        cast(g, 0, "Opt", None, s, f);
        cast(g, 0, "Raise the Alarm", None, s, f);
        cast(g, 0, "Lightning Bolt", Some(Target::Player(1)), s, f);
        pass_turns(g, 2, s, f);
    }),
    ("token-deaths", |g, s, f| {
        cast(g, 0, "Raise the Alarm", None, s, f);
        cast(g, 1, "Raise the Alarm", None, s, f);
        for seat in [0, 1] {
            let t = named(g, seat, "Soldier").map(Target::Permanent);
            cast(g, 0, "Vindicate", t, s, f);
        }
    }),
    ("busy-turn", |g, s, f| {
        turn_of(g, 0);
        for n in ["Forest", "Desert"] {
            let id = g.add_card_to_hand(0, by_name(n));
            g.players[0].lands_played_this_turn = 0;
            act(g, 0, GameAction::PlayLand(id));
            run_down(g, s, f);
        }
        for (n, t) in [
            ("Woodland Changeling", 9), ("Sol Ring", 9), ("Glorious Anthem", 9), ("Raise the Alarm", 9), ("Mind Rot", 1), ("Wheel of Fortune", 9), ("Healing Salve", 0), ("Lava Spike", 1),
            ("Steady Progress", 9), ("Diabolic Edict", 0), ("Smallpox", 9), ("Night's Whisper", 9), ("Isamaru, Hound of Konda", 9), ("Ornithopter", 9), ("Jace Beleren", 9),
        ] {
            cast(g, 0, n, (t < 9).then_some(Target::Player(t)), s, f);
        }
        let v = g.battlefield_find(s).filter(|c| c.definition.is_creature()).map(|c| c.id).or_else(|| named(g, 0, "Serra Angel")).map(Target::Permanent);
        cast(g, 0, "Battlegrowth", v, s, f);
        for (n, z) in [("Regrowth", false), ("Zombify", true)] {
            let t = g.players[0].graveyard.iter().rfind(|c| !z || c.definition.is_creature()).map(|c| Target::Permanent(c.id));
            cast(g, 0, n, t, s, f);
        }
        let t = named(g, 0, "Universal Automaton").map(Target::Permanent);
        cast(g, 0, "Vindicate", t, s, f);
        let id = g.add_card_to_graveyard(0, by_name("Think Twice"));
        act(g, 0, GameAction::CastFlashback { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None });
        run_down(g, s, f);
        for _ in 0..12 {
            *f |= g.stack.iter().any(|x| matches!(x, StackItem::Trigger { source, effect, activated: false, .. } if *source == s && is_mark(effect)));
            if g.step == TurnStep::DeclareAttackers || g.perform_action(GameAction::PassPriority).is_err() {
                break;
            }
        }
        g.step = TurnStep::DeclareAttackers;
        let all = able(g, 0);
        for x in &all { g.clear_sickness(*x); }
        let _ = g.perform_action(GameAction::DeclareAttackers(all.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect()));
        pass_turns(g, 2, s, f);
    }),
    ("mechanics", |g, s, f| {
        if let Some(v) = named(g, 0, "Smuggler's Copter") {
            act(g, 0, GameAction::Crew { vehicle: v, crew_creatures: vec![s] });
            run_down(g, s, f);
        }
        let own = |g: &GameState| named(g, 0, "Serra Angel").map(Target::Permanent);
        for (seat, n, aim) in [
            (0, "Jadelight Ranger", 0), (0, "Raffine's Informant", 0), (0, "Birthday Escape", 0), (0, "Council's Judgment", 0), (0, "Lash Out", 1), (0, "Stitch in Time", 0), (0, "Krark's Thumb", 0),
            (0, "Geological Appraiser", 0), (0, "Acererak the Archlich", 0), (0, "Slip Out the Back", 2), (1, "Palace Jailer", 0), (0, "The Celestus", 0), (0, "Brazen Dwarf", 0), (0, "Valor's Flagship", 0),
            (0, "Prosperous Innkeeper", 0), (0, "Fact or Fiction", 0), (1, "Rampant Growth", 0), (0, "Bala Ged Recovery", 0), (0, "Regeneration", 3), (0, "Case of the Gateway Express", 0),
            (0, "Threaten", 1), (1, "Threaten", 2), (0, "The Eldest Reborn", 0), (0, "Eerie Interlude", 2), (0, "Delver of Secrets", 0), (0, "Experimental Synthesizer", 0),
        ] {
            let t = match aim {
                1 => named(g, 1, "Serra Angel").map(Target::Permanent),
                2 => own(g),
                3 => Some(Target::Permanent(s)),
                _ => None,
            };
            if has(n) { cast(g, seat, n, t, s, f); }
        }
        let id = g.add_card_to_hand(0, by_name("Willbender"));
        act(g, 0, GameAction::CastFaceDown { card_id: id });
        run_down(g, s, f);
        act(g, 0, GameAction::TurnFaceUp { card_id: id });
        run_down(g, s, f);
        pass_turns(g, 6, s, f);
    }),
    ("their-removal", |g, s, f| {
        for n in ["Serra Angel", "Grizzly Bears", "Sol Ring", "Forest"] {
            let t = named(g, 0, n).map(Target::Permanent);
            cast(g, 1, "Boomerang", t, s, f);
        }
        let t = named(g, 1, "Grizzly Bears").map(Target::Permanent);
        cast(g, 1, "Battlegrowth", t, s, f);
        cast(g, 1, "Tome Scour", Some(Target::Player(0)), s, f);
        cast(g, 1, "Island", None, s, f);
    }),
    ("counterspells", |g, s, f| {
        let id = g.add_card_to_hand(1, by_name("Divination"));
        turn_of(g, 1);
        act(g, 1, GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None });
        cast(g, 0, "Counterspell", Some(Target::Permanent(id)), s, f);
        turn_of(g, 0);
        let id = g.add_card_to_hand(0, by_name("Divination"));
        act(g, 0, GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None });
        cast(g, 1, "Counterspell", Some(Target::Permanent(id)), s, f);
    }),
    ("fx-tap-them", |g, s, f| {
        // Tap, goad and shrink across the table; an Aura and a counter on the card itself.
        cast(g, 0, "Sleep", Some(Target::Player(1)), s, f);
        cast(g, 0, "Holy Strength", Some(Target::Permanent(s)), s, f);
        cast(g, 0, "Scar", Some(Target::Permanent(s)), s, f);
        cast(g, 0, "Izzet Charm", Some(Target::Permanent(s)), s, f);
        for n in ["Fireball", "Jace Beleren"] { cast(g, 0, n, Some(Target::Player(1)), s, f); }
    }),
    ("cycling", |g, s, f| {
        for n in ["Tranquil Thicket", "Windcaller Aven"] {
            let id = g.add_card_to_hand(0, by_name(n));
            act(g, 0, GameAction::Cycle { card_id: id, x_value: None });
            run_down(g, s, f);
        }
    }),
    ("vehicle", |g, s, f| {
        if let (Some(v), Some(e)) = (named(g, 0, "Smuggler's Copter"), named(g, 0, "Air Elemental")) {
            act(g, 0, GameAction::Crew { vehicle: v, crew_creatures: vec![e] });
            run_down(g, s, f);
            combat(g, 0, 1, &[v], &[], s, f);
        }
    }),
    ("odd-casts", |g, s, f| {
        // From the graveyard, X, mana value 6+, noncombat damage equal to toughness.
        let id = g.add_card_to_graveyard(0, by_name("Think Twice"));
        act(g, 0, GameAction::CastFlashback { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None });
        run_down(g, s, f);
        let t = named(g, 1, "Hill Giant").map(Target::Permanent);
        cast(g, 0, "Lightning Bolt", t, s, f);
        cast(g, 0, "Trial of Ambition", Some(Target::Player(1)), s, f);
        cast(g, 0, "Cartouche of Strength", named(g, 0, "Serra Angel").map(Target::Permanent), s, f);
        cast(g, 0, "Bogardan Hellkite", None, s, f);
    }),
    ("loyalty", |g, s, f| {
        if let Some(id) = named(g, 0, "Jace Beleren") {
            act(g, 0, GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: 0, target: None, x_value: None });
            run_down(g, s, f);
        }
    }),
    ("deaths-then-end", |g, s, f| {
        cast(g, 0, "Red Sun's Zenith", Some(Target::Player(1)), s, f);
        cast(g, 0, "Healing Salve", Some(Target::Player(0)), s, f);
        cast(g, 0, "Divination", None, s, f);
        cast(g, 0, "Diabolic Edict", Some(Target::Player(0)), s, f);
        pass_turns(g, 1, s, f);
    }),
    ("counters", |g, s, f| {
        for _ in 0..8 {
            cast(g, 0, "Steady Progress", None, s, f);
        }
    }),
];

/// Events for a card that starts in seat 0's hand or graveyard.
const OFF_BOARD: &[Step] = &[
    ("cast", |g, s, f| {
        for t in std::iter::once(None).chain([Some(Target::Player(1)), named(g, 0, "Serra Angel").map(Target::Permanent), named(g, 1, "Serra Angel").map(Target::Permanent), named(g, 0, "Forest").map(Target::Permanent), named(g, 1, "Sol Ring").map(Target::Permanent), g.players[0].graveyard.iter().find(|c| c.definition.is_creature()).map(|c| Target::Permanent(c.id))]) {
            if act(g, 0, GameAction::CastSpell { card_id: s, target: t, additional_targets: vec![], mode: None, x_value: Some(2) }) {
                run_down(g, s, f);
                return;
            }
        }
        act(g, 0, GameAction::PlayLand(s));
        run_down(g, s, f);
    }),
    ("kicked", |g, s, f| {
        for t in [None, Some(Target::Player(1)), named(g, 0, "Serra Angel").map(Target::Permanent), named(g, 1, "Serra Angel").map(Target::Permanent)] {
            if act(g, 0, GameAction::CastSpellKicked { card_id: s, target: t, additional_targets: vec![], mode: None, x_value: Some(2) }) {
                run_down(g, s, f);
                return;
            }
        }
    }),
    ("raid", |g, s, f| {
        let v: Vec<CardId> = named(g, 0, "Serra Angel").into_iter().chain(named(g, 0, "Grizzly Bears")).collect();
        combat(g, 0, 1, &v, &[], s, f);
        cast(g, 0, "Diabolic Edict", Some(Target::Player(0)), s, f);
        act(g, 0, GameAction::CastSpell { card_id: s, target: None, additional_targets: vec![], mode: None, x_value: Some(2) });
        run_down(g, s, f);
    }),
    ("face-down", |g, s, f| {
        act(g, 0, GameAction::CastFaceDown { card_id: s });
        run_down(g, s, f);
        act(g, 0, GameAction::TurnFaceUp { card_id: s });
        run_down(g, s, f);
    }),
    ("flashed", |g, s, f| {
        turn_of(g, 1);
        g.step = TurnStep::DeclareAttackers;
        for x in ["Serra Angel", "Universal Automaton"] {
            if let Some(a) = named(g, 1, x) { g.battlefield_find_mut(a).unwrap().tapped = false; }
        }
        let v: Vec<Attack> = named(g, 1, "Serra Angel").into_iter().chain(named(g, 1, "Universal Automaton")).map(|attacker| Attack { attacker, target: AttackTarget::Player(0) }).collect();
        let _ = g.perform_action(GameAction::DeclareAttackers(v));
        let t = named(g, 0, "Grizzly Bears").map(Target::Permanent);
        for (seat, n, t) in [(0, "Healing Salve", Some(Target::Player(0))), (1, "Giant Growth", t)] {
            let id = g.add_card_to_hand(seat, by_name(n));
            act(g, seat, GameAction::CastSpell { card_id: id, target: t, additional_targets: vec![], mode: None, x_value: None });
        }
        act(g, 0, GameAction::CastSpell { card_id: s, target: None, additional_targets: vec![], mode: None, x_value: Some(2) });
        run_down(g, s, f);
    }),
    ("cycle", |g, s, f| {
        act(g, 0, GameAction::Cycle { card_id: s, x_value: None });
        run_down(g, s, f);
    }),
    ("discarded", |g, s, f| {
        cast(g, 1, "Mind Twist", Some(Target::Player(0)), s, f);
        cast(g, 0, "Wheel of Fortune", None, s, f);
    }),
];

const IN_LIBRARY: &[Step] = &[
    ("milled", |g, s, f| cast(g, 0, "Tome Scour", Some(Target::Player(0)), s, f)),
    ("drawn", |g, s, f| cast(g, 0, "Divination", None, s, f)),
    ("drawn-on-theirs", |g, s, f| {
        turn_of(g, 1);
        cast(g, 0, "Opt", None, s, f);
    }),
    ("drawn-for-turn", |g, s, f| pass_turns(g, 3, s, f)),
];

const IN_YARD: &[Step] = &[
    ("yard-turns", |g, s, f| pass_turns(g, 4, s, f)),
    ("yard-spells", |g, s, f| BATTERY[0].1(g, s, f)),
    ("yard-lands", |g, s, f| { let l = BATTERY.iter().find(|b| b.0 == "lands").unwrap(); l.1(g, s, f) }),
    ("yard-dies", |g, s, f| { let l = BATTERY.iter().find(|b| b.0 == "others-die").unwrap(); l.1(g, s, f) }),
    ("yard-attack", |g, s, f| {
        let v: Vec<CardId> = named(g, 0, "Serra Angel").into_iter().chain(named(g, 0, "Grizzly Bears")).collect();
        combat(g, 0, 1, &v, &[], s, f)
    }),
    ("yard-attacked", |g, s, f| { let l = BATTERY.iter().find(|b| b.0 == "attacked").unwrap(); l.1(g, s, f) }),
    ("yard-tokens", |g, s, f| { let l = BATTERY.iter().find(|b| b.0 == "tokens").unwrap(); l.1(g, s, f) }),
    ("yard-odd", |g, s, f| { let l = BATTERY.iter().find(|b| b.0 == "odd-casts").unwrap(); l.1(g, s, f) }),
    ("yard-all", |g, s, f| { let all = able(g, 0); combat(g, 0, 1, &all, &[], s, f) }),
    ("yard-theirs", |g, s, f| { let l = BATTERY.iter().find(|b| b.0 == "theirs").unwrap(); l.1(g, s, f) }),
    ("yard-life", |g, s, f| { let l = BATTERY.iter().find(|b| b.0 == "life").unwrap(); l.1(g, s, f) }),
    ("yard-cards", |g, s, f| { let l = BATTERY.iter().find(|b| b.0 == "cards").unwrap(); l.1(g, s, f) }),
];

/// The first board with a changeling, a planeswalker, a Vehicle and an Attraction deck on every side.
fn trigger_board(base: &GameState) -> GameState {
    let mut g = base.clone();
    for s in 0..3 {
        for n in ["Universal Automaton", "Woodland Changeling", "Smuggler's Copter", "Jace Beleren"] {
            let id = g.add_card_to_battlefield(s, by_name(n));
            g.clear_sickness(id);
            if n == "Jace Beleren" && s == 0 {
                // A creature token to populate (made, not cast: "your first spell" stays open).
                let t = g.add_card_to_battlefield(0, by_name("Hill Giant"));
                g.battlefield_find_mut(t).unwrap().is_token = true;
            }
            if n == "Jace Beleren" { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 5); }
        }
        for n in ["Universal Automaton", "Bonesplitter", "Glorious Anthem", "Jace Beleren"] {
            g.add_card_to_graveyard(s, by_name(n));
        }
        for n in ["Woodland Changeling", "Universal Automaton", "Isamaru, Hound of Konda", "Pacifism", "Gravecrawler", "Glorious Anthem"] {
            g.add_card_to_hand(s, by_name(n));
        }
        for n in ["Baleful Strix", "Think Twice", "Isamaru, Hound of Konda"] {
            g.add_card_to_graveyard(s, by_name(n));
        }
        g.players[s].energy = 6;
        for n in ["Universal Automaton", "Bonesplitter"] {
            g.add_card_to_library(s, by_name(n));
        }
    }
    g
}

/// The triggered abilities no step of the battery got a change out of.
fn probe_triggers(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let mut bad = vec![];
    'tr: for i in 0..d.triggered_abilities.len() {
        let twin = {
            let mut t = d.clone();
            t.triggered_abilities[i].effect = mark();
            t
        };
        let mut fired = vec![];
        for (zone, steps) in [(0, OFF_BOARD), (1, BATTERY), (2, IN_YARD), (3, BATTERY), (4, OFF_BOARD), (5, BATTERY), (6, IN_LIBRARY)] {
            let put = |def: &CardDefinition| {
                let mut def = def.clone();
                def.keywords.push(Keyword::Flash);
                let def = &def;
                let mut g = base.clone();
                g.decider = Box::new(YesMan);
                g.battlefield.iter().map(|c| c.id).collect::<Vec<_>>().into_iter().for_each(|x| g.battlefield_find_mut(x).unwrap().tapped = false);
                let id = match zone {
                    0 | 4 => g.add_card_to_hand(0, def.clone()),
                    6 => {
                        let id = g.add_card_to_library(0, def.clone());
                        let p = g.players[0].library.iter().position(|c| c.id == id).unwrap();
                        let c = g.players[0].library.remove(p);
                        g.players[0].library.insert(0, c);
                        id
                    }
                    1 | 3 | 5 => g.add_card_to_battlefield(0, def.clone()),
                    _ => g.add_card_to_graveyard(0, def.clone()),
                };
                if matches!(zone, 1 | 3 | 5) {
                    g.clear_sickness(id);
                    if def.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
                    if !def.is_creature() && (def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || def.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment)) {
                        let host = named(&g, 0, "Air Elemental");
                        let curse = def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Curse) || ["Archnemesis", "Maddening Hex", "Grievous Wound", "Psychic Possession"].contains(&def.name);
                        let c = g.battlefield_find_mut(id).unwrap();
                        if curse { c.attached_to_player = Some(1); } else { c.attached_to = host; }
                    }
                }
                if zone == 5 {
                    // Hellbent, nearly dead, poisoned foes, ten lands, the card enchanted and equipped.
                    g.players[0].hand.clear();
                    g.players[0].life = 3;
                    g.monarch = Some(0);
                    for s in [1, 2] { g.players[s].poison_counters = 3; }
                    for n in ["Forest", "Mountain", "Swamp", "Plains", "Island", "Desert", "Bonesplitter", "Holy Strength"] {
                        let x = g.add_card_to_battlefield(0, by_name(n));
                        if ["Bonesplitter", "Holy Strength"].contains(&n) && def.is_creature() { g.battlefield_find_mut(x).unwrap().attached_to = Some(id); }
                    }
                }
                if zone == 4 {
                    // Behind on lands and life, wounded and tapped creatures about.
                    let cmd = by_name("Isamaru, Hound of Konda");
                    g.seat_commanders(0, vec![cmd]);
                    for s in [1, 2] {
                        g.players[s].life = 30;
                        for n in ["Forest", "Island", "Craw Wurm", "Craw Wurm", "Craw Wurm"] { g.add_card_to_battlefield(s, by_name(n)); }
                    }
                    let mut f = false;
                    for (seat, n) in [(0, "Craw Wurm"), (1, "Craw Wurm"), (1, "Serra Angel")] {
                        let t = named(&g, seat, n).map(Target::Permanent);
                        cast(&mut g, 0, "Shock", t, CardId(u32::MAX), &mut f);
                    }
                    g.battlefield.iter().map(|c| c.id).collect::<Vec<_>>().into_iter().for_each(|x| g.battlefield_find_mut(x).unwrap().tapped = true);
                }
                if zone == 3 || zone == 4 {
                    // A busy turn: life moved, creatures died, cards were drawn, the graveyard is
                    // full, a commander is in play and the card has counters on it.
                    let (mut f, angel) = (false, named(&g, 0, "Serra Angel").unwrap());
                    g.players[0].commanders.push(angel);
                    for (n, t) in [("Healing Salve", 0), ("Lava Spike", 1), ("Divination", 9), ("Diabolic Edict", 0), ("Tome Scour", 0), ("Night's Whisper", 9), ("Diabolic Edict", 2)] {
                        cast(&mut g, 0, n, (t < 9).then_some(Target::Player(t)), CardId(u32::MAX), &mut f);
                    }
                    if let Some(c) = g.battlefield_find_mut(id) { for k in [CounterType::PlusOnePlusOne, CounterType::Charge, CounterType::Time] { c.add_counters(k, 3); } }
                }
                (g, id)
            };
            let (real0, id) = put(d);
            let (ctl0, _) = put(&twin);
            for (name, step) in steps {
                let (mut real, mut ctl) = (real0.clone(), ctl0.clone());
                // A clone's decider is the default one.
                real.decider = Box::new(YesMan);
                ctl.decider = Box::new(YesMan);
                let (mut f, mut ignore) = (false, false);
                if verbose && std::env::var("DUMP").is_ok() { println!("== {name}"); }
                step(&mut ctl, id, &mut f);
                step(&mut real, id, &mut ignore);
                let sizes = |g: &GameState| -> Vec<i64> {
                    let mut v = vec![g.battlefield.len() as i64, g.exile.len() as i64, g.stack.len() as i64];
                    for p in &g.players { v.extend([p.life as i64, p.hand.len() as i64, p.library.len() as i64, p.graveyard.len() as i64]); }
                    v
                };
                let dd = if !verbose && sizes(&real) != sizes(&ctl) {
                    vec!["sizes".to_string()]
                } else if f || verbose {
                    diff(&real, &ctl, &id.0.to_string()).into_iter().filter(|k| !BORING.iter().any(|b| k.starts_with(&format!(".{b}")))).collect()
                } else {
                    vec![]
                };
                if verbose && (f || !dd.is_empty()) { println!("trigger {i} {name}: fired {f} {dd:?}"); }
                if verbose && std::env::var("DUMP").is_ok() {
                    let (mut a, mut b) = (serde_json::to_value(&real).unwrap(), serde_json::to_value(&ctl).unwrap());
                    strip(&mut a, &id.0.to_string());
                    strip(&mut b, &id.0.to_string());
                    std::fs::write(format!("dump-{name}-real.json"), serde_json::to_string_pretty(&a).unwrap()).unwrap();
                    std::fs::write(format!("dump-{name}-twin.json"), serde_json::to_string_pretty(&b).unwrap()).unwrap();
                }
                if !dd.is_empty() {
                    continue 'tr;
                }
                if f { fired.push(*name); }
            }
        }
        let ev = &d.triggered_abilities[i].event;
        bad.push(format!("{i}:{:?}/{:?}:{}", ev.kind, ev.scope, if fired.is_empty() { "silent".into() } else { format!("inert {fired:?}") }));
    }
    (!bad.is_empty()).then(|| bad.join(" ; "))
}

// ── A trigger whose event puts a player out ──────────────────────────────────

/// What seat 0 has: life, cards, board, counters on it, the monarchy.
fn mine(g: &GameState) -> Vec<i64> {
    let p = &g.players[0];
    let board = || g.battlefield.iter().filter(|c| c.controller == 0);
    vec![
        p.life as i64,
        p.hand.len() as i64,
        p.library.len() as i64,
        p.graveyard.len() as i64,
        g.exile.len() as i64,
        board().count() as i64,
        board().filter(|c| c.tapped).count() as i64,
        board().map(|c| c.counters.iter().map(|(_, n)| *n as i64).sum::<i64>()).sum(),
        i64::from(g.monarch == Some(0)),
        p.mana_pool.total() as i64,
        g.players[2].life as i64,
        g.players[2].hand.len() as i64,
        p.poison_counters as i64 + p.energy as i64,
    ]
}

const KILLERS: &[Step] = &[
    ("hit", |g, s, f| {
        let v: Vec<CardId> = g.battlefield_find(s).filter(|c| c.definition.is_creature()).map(|c| c.id).into_iter().chain(named(g, 0, "Serra Angel")).collect();
        combat(g, 0, 1, &v, &[], s, f)
    }),
    ("host-hit", |g, s, f| {
        let v: Vec<CardId> = g.battlefield_find(s).and_then(|c| c.attached_to).into_iter().collect();
        combat(g, 0, 1, &v, &[], s, f)
    }),
    ("bolt", |g, s, f| cast(g, 0, "Lightning Bolt", Some(Target::Player(1)), s, f)),
    ("drain", |g, s, f| cast(g, 0, "Sign in Blood", Some(Target::Player(1)), s, f)),
    ("earthquake", |g, s, f| cast(g, 0, "Earthquake", None, s, f)),
    ("own-pain", |g, s, f| cast(g, 1, "Night's Whisper", None, s, f)),
    ("upkeep-pain", |g, s, f| pass_turns(g, 3, s, f)),
    ("mill", |g, s, f| {
        cast(g, 0, "Tome Scour", Some(Target::Player(1)), s, f);
        cast(g, 0, "Sign in Blood", Some(Target::Player(1)), s, f)
    }),
];

fn probe_kill(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let mut bad = vec![];
    for i in 0..d.triggered_abilities.len() {
        let mut twin = d.clone();
        twin.triggered_abilities[i].effect = mark();
        for (name, step) in KILLERS {
            // Did the trigger do anything for seat 0, seat 1 at `life`?
            let gain = |life: i32| -> (Vec<i64>, bool) {
                let run = |def: &CardDefinition| {
                    let mut g = base.clone();
                    let id = g.add_card_to_battlefield(0, def.clone());
                    g.clear_sickness(id);
                    if def.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
                    if !def.is_creature() && (def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || def.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment)) {
                        let host = named(&g, 0, "Air Elemental");
                        g.battlefield_find_mut(id).unwrap().attached_to = host;
                    }
                    g.players[1].life = life;
                    for s in [0, 2] { g.players[s].life = 40; }
                    g.decider = Box::new(YesMan);
                    let mut f = false;
                    step(&mut g, id, &mut f);
                    (mine(&g), g.players[1].is_alive())
                };
                let ((a, alive), (b, _)) = (run(d), run(&twin));
                (a.iter().zip(&b).map(|(x, y)| x - y).collect(), alive)
            };
            let (lives, _) = gain(60);
            if lives.iter().all(|x| *x == 0) { continue; }
            let (dies, alive) = gain(1);
            if verbose { println!("trigger {i} {name}: survives {lives:?} dies {dies:?} alive {alive}"); }
            if !alive && dies.iter().all(|x| *x == 0) {
                bad.push(format!("{i}:{:?}/{:?} {name} {lives:?}", d.triggered_abilities[i].event.kind, d.triggered_abilities[i].event.scope));
            }
        }
    }
    (!bad.is_empty()).then(|| bad.join(" ; "))
}

// ── The same event, another opponent ─────────────────────────────────────────

/// What seat `p` has.
fn holds(g: &GameState, p: usize) -> [i64; 11] {
    let pl = &g.players[p];
    let board = || g.battlefield.iter().filter(|c| c.controller == p);
    [
        pl.life as i64,
        pl.hand.len() as i64,
        pl.library.len() as i64,
        pl.graveyard.len() as i64,
        g.exile.iter().filter(|c| c.owner == p).count() as i64,
        board().count() as i64,
        board().filter(|c| c.tapped).count() as i64,
        board().map(|c| c.counters.iter().map(|(_, n)| *n as i64).sum::<i64>()).sum(),
        i64::from(g.monarch == Some(p)),
        pl.poison_counters as i64 + pl.energy as i64,
        board().filter(|c| g.is_goaded(c)).count() as i64,
    ]
}

type SeatStep = (&'static str, fn(&mut GameState, usize, CardId, &mut bool));

const EVENTS_OF: &[SeatStep] = &[
    ("hit", |g, t, s, f| {
        let v: Vec<CardId> = g.battlefield_find(s).filter(|c| c.definition.is_creature()).map(|c| c.id).into_iter().chain(named(g, 0, "Serra Angel")).collect();
        combat(g, 0, t, &v, &[], s, f)
    }),
    ("host-hit", |g, t, s, f| {
        let v: Vec<CardId> = g.battlefield_find(s).and_then(|c| c.attached_to).into_iter().collect();
        combat(g, 0, t, &v, &[], s, f)
    }),
    ("hit-by", |g, t, s, f| {
        let v: Vec<CardId> = named(g, t, "Serra Angel").into_iter().chain(named(g, t, "Universal Automaton")).collect();
        combat(g, t, 0, &v, &[], s, f)
    }),
    ("blocked-by", |g, t, s, f| {
        if let (Some(b), Some(me)) = (named(g, t, "Serra Angel"), g.battlefield_find(s).filter(|c| c.definition.is_creature()).map(|c| c.id)) {
            combat(g, 0, t, &[me], &[(b, me)], s, f)
        }
    }),
    ("casts", |g, t, s, f| {
        for n in ["Grizzly Bears", "Sol Ring", "Divination", "Lava Spike"] {
            cast(g, t, n, (n == "Lava Spike").then_some(Target::Player(0)), s, f);
        }
    }),
    ("bolted", |g, t, s, f| cast(g, 0, "Lightning Bolt", Some(Target::Player(t)), s, f)),
    ("loses-creature", |g, t, s, f| {
        let c = named(g, t, "Hill Giant").map(Target::Permanent);
        cast(g, 0, "Murder", c, s, f)
    }),
    ("discards", |g, t, s, f| cast(g, 0, "Mind Rot", Some(Target::Player(t)), s, f)),
    ("plays-land", |g, t, s, f| {
        turn_of(g, t);
        let id = g.add_card_to_hand(t, by_name("Forest"));
        act(g, t, GameAction::PlayLand(id));
        run_down(g, s, f);
    }),
    ("upkeep", |g, t, s, f| {
        g.active_player_idx = t;
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        run_down(g, s, f);
    }),
    ("end-step", |g, t, s, f| {
        g.active_player_idx = t;
        g.step = TurnStep::End;
        g.fire_step_triggers(TurnStep::End);
        run_down(g, s, f);
    }),
    ("aims-at-us", |g, t, s, f| cast(g, t, "Giant Growth", Some(Target::Permanent(s)), s, f)),
];

fn probe_aim(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let mut bad = vec![];
    for i in 0..d.triggered_abilities.len() {
        let mut twin = d.clone();
        twin.triggered_abilities[i].effect = mark();
        for (name, step) in EVENTS_OF {
            let of = |t: usize| -> [Vec<i64>; 3] {
                let run = |def: &CardDefinition| {
                    let mut g = base.clone();
                    let id = g.add_card_to_battlefield(0, def.clone());
                    g.clear_sickness(id);
                    if def.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
                    if !def.is_creature() && (def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || def.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment)) {
                        let host = named(&g, 0, "Air Elemental");
                        g.battlefield_find_mut(id).unwrap().attached_to = host;
                    }
                    for s in 0..3 { g.players[s].life = 40; }
                    g.decider = Box::new(YesMan);
                    let mut f = false;
                    step(&mut g, t, id, &mut f);
                    [holds(&g, 0), holds(&g, 1), holds(&g, 2)]
                };
                let (a, b) = (run(d), run(&twin));
                std::array::from_fn(|p| a[p].iter().zip(&b[p]).map(|(x, y)| x - y).collect())
            };
            let ([me1, a1, b1], [me2, b2, a2]) = (of(1), of(2));
            let same = me1 == me2 && a1 == a2 && b1 == b2;
            if verbose { println!("trigger {i} {name}: of 1 {me1:?} {a1:?} {b1:?} | of 2 {me2:?} {a2:?} {b2:?}"); }
            if !same {
                bad.push(format!("{i}:{:?}/{:?} {name} me {me1:?}/{me2:?} them {a1:?}/{a2:?} other {b1:?}/{b2:?}", d.triggered_abilities[i].event.kind, d.triggered_abilities[i].event.scope));
            }
        }
    }
    (!bad.is_empty()).then(|| bad.join(" ; "))
}

// ── Two opponents at once ────────────────────────────────────────────────────

/// A sorcery that does `k` to the players `who` names.
fn befall(k: &str, who: PlayerRef, filter: SelectionRequirement) -> CardDefinition {
    let to = Selector::Player(who.clone());
    let two = || Value::Const(2);
    let effect = match k {
        "discard" => Effect::Discard { who: to, amount: Value::ONE, random: false },
        "lose-life" => Effect::LoseLife { who: to, amount: two() },
        "gain-life" => Effect::GainLife { who: to, amount: two() },
        "damage" => Effect::DealDamage { to, amount: two() },
        "draw" => Effect::Draw { who: to, amount: Value::ONE },
        "sacrifice" => Effect::Sacrifice { who: to, count: Value::ONE, filter: SelectionRequirement::Creature },
        "mill" => Effect::Mill { who: to, amount: two() },
        "die" => Effect::Destroy { what: Selector::EachPermanent(SelectionRequirement::HasName("Hill Giant".into()).and(filter)) },
        "bounce" => Effect::Move { what: Selector::EachPermanent(SelectionRequirement::HasName("Hill Giant".into()).and(filter)), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        "tap" => Effect::Tap { what: Selector::EachPermanent(SelectionRequirement::HasName("Hill Giant".into()).and(filter)) },
        _ => Effect::DealDamage { to: Selector::EachPermanent(SelectionRequirement::HasName("Craw Wurm".into()).and(filter)), amount: Value::ONE },
    };
    CardDefinition { name: "Befall", card_types: vec![CardType::Sorcery], effect, ..Default::default() }
}

fn probe_sum(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let mut bad = vec![];
    for i in 0..d.triggered_abilities.len() {
        let mut twin = d.clone();
        // The sorcery itself is cast once either way.
        if d.triggered_abilities[i].event.kind == EventKind::SpellCast { continue; }
        twin.triggered_abilities[i].effect = mark();
        for k in ["discard", "lose-life", "gain-life", "damage", "draw", "sacrifice", "mill", "die", "bounce", "tap", "hurt"] {
            let of = |who: PlayerRef, filter: SelectionRequirement| -> Vec<i64> {
                let run = |def: &CardDefinition| {
                    let mut g = base.clone();
                    for s in [1, 2] { g.add_card_to_battlefield(s, by_name("Craw Wurm")); }
                    let id = g.add_card_to_battlefield(0, def.clone());
                    g.clear_sickness(id);
                    if def.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
                    if !def.is_creature() && (def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || def.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment)) {
                        let host = named(&g, 0, "Air Elemental");
                        g.battlefield_find_mut(id).unwrap().attached_to = host;
                    }
                    for s in 0..3 { g.players[s].life = 60; }
                    g.decider = Box::new(YesMan);
                    turn_of(&mut g, 0);
                    let mut f = false;
                    let sp = g.add_card_to_hand(0, befall(k, who.clone(), filter.clone()));
                    act(&mut g, 0, GameAction::CastSpell { card_id: sp, target: None, additional_targets: vec![], mode: None, x_value: None });
                    run_down(&mut g, id, &mut f);
                    // The two across the table together: a free target may name either.
                    let mut v = holds(&g, 0).to_vec();
                    v.extend(holds(&g, 1).iter().zip(holds(&g, 2)).map(|(a, b)| a + b));
                    v
                };
                run(d).iter().zip(run(&twin)).map(|(x, y)| x - y).collect()
            };
            use SelectionRequirement as R;
            let one = of(PlayerRef::Seat(1), R::ControlledBySeat(1));
            let two = of(PlayerRef::Seat(2), R::ControlledBySeat(2));
            let both = of(PlayerRef::EachOpponent, R::ControlledByOpponent);
            let sum: Vec<i64> = one.iter().zip(&two).map(|(a, b)| a + b).collect();
            if verbose { println!("trigger {i} {k}: 1 {one:?} 2 {two:?} both {both:?}"); }
            if sum != both {
                bad.push(format!("{i}:{:?}/{:?} {k} apart {sum:?} at once {both:?}", d.triggered_abilities[i].event.kind, d.triggered_abilities[i].event.scope));
            }
        }
    }
    (!bad.is_empty()).then(|| bad.join(" ; "))
}

// ── Two copies ───────────────────────────────────────────────────────────────

fn probe_pair(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let mut d = d.clone();
    // Two legends would be one.
    d.supertypes.clear();
    let d = &d;
    let mut bad = vec![];
    for i in 0..d.triggered_abilities.len() {
        let mut twin = d.clone();
        twin.triggered_abilities[i].effect = mark();
        for (name, step) in EVENTS_OF {
            let of = |n: usize| -> Vec<i64> {
                let run = |def: &CardDefinition| {
                    let mut g = base.clone();
                    let mut first = None;
                    for _ in 0..n {
                        let id = g.add_card_to_battlefield(0, def.clone());
                        g.clear_sickness(id);
                        if def.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
                        if !def.is_creature() && (def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || def.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment)) {
                            let host = named(&g, 0, "Air Elemental");
                            g.battlefield_find_mut(id).unwrap().attached_to = host;
                        }
                        first.get_or_insert(id);
                    }
                    for s in 0..3 { g.players[s].life = 60; }
                    g.decider = Box::new(YesMan);
                    let mut f = false;
                    step(&mut g, 1, first.unwrap(), &mut f);
                    (0..3).flat_map(|p| holds(&g, p)).collect::<Vec<i64>>()
                };
                run(d).iter().zip(run(&twin)).map(|(x, y)| x - y).collect()
            };
            // The card's own doings (it attacks, it blocks) are one copy's.
            if d.triggered_abilities[i].event.scope == EventScope::SelfSource { continue; }
            let (one, two) = (of(1), of(2));
            if verbose { println!("trigger {i} {name}: one {one:?} two {two:?}"); }
            if one == two && one.iter().any(|x| *x != 0) {
                bad.push(format!("{i}:{:?}/{:?} {name} {one:?}", d.triggered_abilities[i].event.kind, d.triggered_abilities[i].event.scope));
            }
        }
    }
    (!bad.is_empty()).then(|| bad.join(" ; "))
}

// ── What a resolution charges, off a pool and off lands ─────────────────────

// How `run_down` leaves every seat's mana before each step: 0 as it is, 1 a full pool, 2 none.
thread_local!(static MINE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) });

fn purse(g: &mut GameState) {
    match MINE.get() {
        1 => (0..g.players.len()).for_each(|s| { g.players[s].mana_pool.empty(); flood(g, s) }),
        2 => (0..g.players.len()).for_each(|s| g.players[s].mana_pool.empty()),
        _ => {}
    }
}

/// `MANA=1`: triggers (each blanked in turn is not needed: the two boards differ in nothing else) and
/// spells that charge as they resolve, once off a full pool with every source tapped and once off the
/// sources with an empty pool.
fn probe_mana(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let text = format!("{d:?}");
    if !["Pay", "Unless", "JoinForces", "Tax", "WardCost", "Echo", "Cumulative", "Recover"].iter().any(|k| text.contains(k)) { return None; }
    let mut bad = vec![];
    let rich = |tapped: bool| {
        let mut g = base.clone();
        let c = g.add_card_to_exile(0, catalog::isamaru_hound_of_konda());
        g.players[0].commanders.push(c);
        for s in 0..3 {
            for n in ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes", "Sol Ring", "Bloom Tender"] {
                for _ in 0..3 {
                    let x = g.add_card_to_battlefield(s, by_name(n));
                    g.clear_sickness(x);
                    if tapped { g.battlefield_find_mut(x).unwrap().tapped = true; }
                }
            }
            g.players[s].life = 40;
        }
        g
    };
    let put = |tapped: bool| {
        let mut g = rich(tapped);
        let id = g.add_card_to_battlefield(0, d.clone());
        g.clear_sickness(id);
        if d.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
        if !d.is_creature() && (d.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || d.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment)) {
            let host = named(&g, 0, "Air Elemental");
            g.battlefield_find_mut(id).unwrap().attached_to = host;
        }
        (g, id)
    };
    // Tapped is what the payment is: left out.
    let seen = |g: &GameState| -> Vec<i64> { (0..3).flat_map(|p| { let mut h = holds(g, p); h[6] = 0; h }).collect() };
    let permanent = !d.is_instant() && !d.is_sorcery();
    let mut check = |name: &str, run: &dyn Fn(bool) -> Vec<i64>| {
        let (pool, lands) = (run(false), run(true));
        if verbose { println!("{name}: pool {pool:?}\n{} lands {lands:?}", " ".repeat(name.len())); }
        if pool != lands { bad.push(format!("{name} {:?}", pool.iter().zip(&lands).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| format!("p{}.{}:{a}/{b}", i / 11, i % 11)).collect::<Vec<_>>())); }
    };
    if permanent {
        for (name, step) in EVENTS_OF {
            check(name, &|lands| {
                let (mut g, id) = put(!lands);
                g.decider = Box::new(YesMan);
                MINE.set(if lands { 2 } else { 1 });
                step(&mut g, if *name == "upkeep" || *name == "end-step" { 0 } else { 1 }, id, &mut false);
                MINE.set(0);
                seen(&g)
            });
        }
    }
    // Cast it, by us and by the seat across the table.
    for seat in [0usize, 1] {
        check(&format!("cast-by-{seat}"), &|lands| {
            let mut g = rich(!lands);
            g.decider = Box::new(YesMan);
            g.stack.clear();
            turn_of(&mut g, seat);
            if d.is_instant() || d.is_sorcery() {
                // Something of the other seat's to answer.
                let foe = 1 - seat;
                let w = g.add_card_to_hand(foe, by_name("Lightning Bolt"));
                act(&mut g, foe, GameAction::CastSpell { card_id: w, target: Some(Target::Player(seat)), additional_targets: vec![], mode: None, x_value: None });
            }
            let id = g.add_card_to_hand(seat, d.clone());
            let slots = g.auto_targets_for_effect_all_slots_kicked(&d.effect, seat, None, false, Some(id));
            act(&mut g, seat, GameAction::CastSpell { card_id: id, target: slots.0, additional_targets: slots.1, mode: None, x_value: d.cost.has_x().then_some(2) });
            MINE.set(if lands { 2 } else { 1 });
            run_down(&mut g, id, &mut false);
            MINE.set(0);
            seen(&g)
        });
    }
    (!bad.is_empty()).then(|| bad.join(" ; "))
}

// ── A trigger doubled, and the card twice ────────────────────────────────────

/// `holds` of every seat, with power, toughness, mana left, extra turns.
fn tally(g: &GameState) -> Vec<i64> {
        let mut v: Vec<i64> = (0..3).flat_map(|p| holds(g, p)).collect();
        for p in 0..3 {
            let (mut a, mut b) = (0, 0);
            for c in g.battlefield.iter().filter(|c| c.controller == p) {
                if let Some(cp) = g.computed_permanent(c.id) { a += cp.power as i64; b += cp.toughness as i64 - c.damage as i64; }
            }
            v.extend([a, b, g.players[p].mana_pool.total() as i64, g.players[p].extra_turns as i64]);
        }
        v
}

/// `TWICE=1`: a trigger that "triggers an additional time" (Delney's static, CR 603.2d) against the
/// same card with that ability printed twice: the two should end alike. The card has no other
/// trigger here, so nothing else is doubled. A spell's own cast trigger isn't a permanent's: skipped.
fn probe_twice(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let mut bad = vec![];
    for i in 0..d.triggered_abilities.len() {
        let t = d.triggered_abilities[i].clone();
        if t.event.kind == EventKind::SpellCast && t.event.scope == EventScope::SelfSource { continue; }
        let mut only = d.clone();
        only.triggered_abilities.clear();
        only.triggered_abilities.push(t.clone());
        let mut two = only.clone();
        two.triggered_abilities.push(t.clone());
        let mut differ = vec![];
        for (zone, steps) in [(0, OFF_BOARD), (1, BATTERY), (2, IN_YARD)] {
            // Off the battlefield the ability isn't a permanent's.
            if zone == 2 { continue; }
            for (name, step) in steps {
                let run = |def: &CardDefinition, realm: bool| {
                    let mut g = base.clone();
                    let mut realm_def = CardDefinition { static_abilities: vec![], ..by_name("Glorious Anthem") };
                    // Only this card's, not every arrival's.
                    if realm { realm_def.static_abilities = vec![StaticAbility { description: "", effect: StaticEffect::DoubleControllerTriggersMatching { filter: SelectionRequirement::HasName(def.name.into()), include_spells: false } }]; }
                    g.add_card_to_battlefield(0, realm_def);
                    let id = if zone == 0 { g.add_card_to_hand(0, def.clone()) } else { g.add_card_to_battlefield(0, def.clone()) };
                    if zone == 1 {
                        g.clear_sickness(id);
                        if def.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
                        if !def.is_creature() && (def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || def.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment)) {
                            let host = named(&g, 0, "Air Elemental");
                            g.battlefield_find_mut(id).unwrap().attached_to = host;
                        }
                    }
                    for s in 0..3 { g.players[s].life = 60; }
                    g.decider = Box::new(YesMan);
                    step(&mut g, id, &mut false);
                    tally(&g)
                };
                let (realm, twice) = (run(&only, true), run(&two, false));
                if realm != twice {
                    if verbose { println!("trigger {i} {zone}/{name}: once {:?}\n realm {realm:?}\n twice {twice:?}", run(&only, false)); }
                    let once = run(&only, false);
                    differ.push(format!("{name}{}", if realm == once { "!" } else { "" }));
                }
            }
        }
        if !differ.is_empty() {
            bad.push(format!("{i}:{:?}/{:?} {differ:?}", t.event.kind, t.event.scope));
        }
    }
    (!bad.is_empty()).then(|| bad.join(" ; "))
}

/// `STAT=1`: static abilities of which a second copy adds nothing, though the first did something
/// (CR 613.7, 614.5): anthems, taxes, discounts, doublers and extra draws add up; a keyword, a type
/// or "can't" does not.
fn probe_static(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let mut d = d.clone();
    d.supertypes.clear();
    d.triggered_abilities.clear();
    let (mut same, mut more) = (vec![], false);
    let aura = !d.is_creature() && (d.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || d.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment));
    let run = |n: usize, step: &dyn Fn(&mut GameState, CardId)| -> Vec<i64> {
        let mut g = base.clone();
        let c = g.add_card_to_exile(0, catalog::isamaru_hound_of_konda());
        g.players[0].commanders.push(c);
        let mut first = CardId(u32::MAX);
        for k in 0..2 {
            // The same number of permanents every time.
            let mut def = d.clone();
            if k >= n { def.static_abilities.clear(); }
            let id = g.add_card_to_battlefield(0, def);
            g.clear_sickness(id);
            if d.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
            if aura { let host = named(&g, 0, "Air Elemental"); g.battlefield_find_mut(id).unwrap().attached_to = host; }
            if k == 0 { first = id; }
        }
        for s in 0..3 { g.players[s].life = 60; }
        g.decider = Box::new(YesMan);
        step(&mut g, first);
        tally(&g)
    };
    let mut check = |name: String, step: &dyn Fn(&mut GameState, CardId)| {
        let (z, one, two) = (run(0, step), run(1, step), run(2, step));
        let (a, b): (Vec<i64>, Vec<i64>) = (one.iter().zip(&z).map(|(x, y)| x - y).collect(), two.iter().zip(&one).map(|(x, y)| x - y).collect());
        if verbose { println!("{name}: first {a:?}\n{} second {b:?}", " ".repeat(name.len())); }
        if a.iter().all(|x| *x == 0) { return; }
        if b.iter().all(|x| *x == 0) { same.push(name); } else { more = true; }
    };
    for (name, step) in EVENTS_OF {
        for t in [0, 1] {
            if t == 0 && matches!(*name, "hit" | "host-hit" | "hit-by" | "blocked-by") { continue; }
            check(format!("{name}-{t}"), &|g, id| step(g, t, id, &mut false));
        }
    }
    check("turns".into(), &|g, id| pass_turns(g, 3, id, &mut false));
    (!same.is_empty() && !more).then(|| format!("{:?} {same:?}", d.static_abilities.iter().map(|s| s.description).collect::<Vec<_>>()))
}

/// `ORDER=1`: does a permanent do the same whether it came before everything else on the board or
/// after it? A free pick among equals differs rightly; a doubler, a tax or a "whenever" may not.
fn probe_order(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let aura = !d.is_creature() && (d.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) || d.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Equipment));
    let mut boards = vec![];
    for early in [true, false] {
        let (mut g, id) = if early {
            let (g, id) = board_after(0, Some(d));
            (trigger_board(&g), id.unwrap())
        } else {
            let mut g = base.clone();
            let id = g.add_card_to_battlefield(0, d.clone());
            (g, id)
        };
        g.clear_sickness(id);
        if d.is_planeswalker() { g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9); }
        if aura { let host = named(&g, 0, "Air Elemental"); g.battlefield_find_mut(id).unwrap().attached_to = host; }
        for s in 0..3 { g.players[s].life = 60; }
        let c = g.add_card_to_exile(0, catalog::isamaru_hound_of_konda());
        g.players[0].commanders.push(c);
        boards.push((g, id));
    }
    let mut bad = vec![];
    let mut check = |name: String, step: &dyn Fn(&mut GameState, CardId)| {
        let v: Vec<Vec<i64>> = boards.iter().map(|(g, id)| { let mut g = g.clone(); g.decider = Box::new(YesMan); step(&mut g, *id); tally(&g) }).collect();
        if verbose { println!("{name}: first {:?}\n{}   last {:?}", v[0], " ".repeat(name.len()), v[1]); }
        if v[0] != v[1] { bad.push(name); }
    };
    for (name, step) in EVENTS_OF {
        for t in [0, 1] {
            if t == 0 && matches!(*name, "hit" | "host-hit" | "hit-by" | "blocked-by") { continue; }
            check(format!("{name}-{t}"), &|g, id| step(g, t, id, &mut false));
        }
    }
    for n in ["Day of Judgment", "Living Death", "Earthquake", "Upheaval"] {
        if has(n) { check(n.into(), &|g, id| cast(g, 0, n, None, id, &mut false)); }
    }
    check("turns".into(), &|g, id| pass_turns(g, 3, id, &mut false));
    (!bad.is_empty()).then(|| format!("{bad:?}"))
}

/// `REV=1`: does an instant or sorcery do the same on a board laid out the other way round? What
/// it does to each of many may not depend on who came first; a free pick among equals may.
fn probe_reversed(d: &CardDefinition, verbose: bool) -> Option<String> {
    thread_local!(static TWO: [GameState; 2] = [false, true].map(|r| {
        let mut g = laid_out(0, None, r).0;
        let c = g.add_card_to_exile(0, catalog::isamaru_hound_of_konda());
        g.players[0].commanders.push(c);
        for s in 0..3 { g.players[s].life = 60; }
        g
    }));
    let run = |r: usize, seat: usize| -> Vec<i64> {
        TWO.with(|two| {
            let mut g = two[r].clone();
            g.decider = Box::new(YesMan);
            turn_of(&mut g, seat);
            let id = g.add_card_to_hand(seat, d.clone());
            let slots = g.auto_targets_for_effect_all_slots_kicked(&d.effect, seat, None, false, Some(id));
            act(&mut g, seat, GameAction::CastSpell { card_id: id, target: slots.0, additional_targets: slots.1, mode: None, x_value: d.cost.has_x().then_some(2) });
            MINE.set(1);
            run_down(&mut g, id, &mut false);
            MINE.set(0);
            tally(&g)
        })
    };
    let mut bad = vec![];
    for seat in [0, 1] {
        let (a, b) = (run(0, seat), run(1, seat));
        if verbose { println!("seat {seat}: {a:?}\n     rev {b:?}"); }
        if a != b { bad.push(format!("by {seat}: {}", a.iter().zip(&b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, (x, y))| format!("{i}:{x}/{y}")).collect::<Vec<_>>().join(" "))); }
    }
    (!bad.is_empty()).then(|| bad.join(" ; "))
}

/// `MASS=1`: a permanent put onto the battlefield from a graveyard with others, buried before them
/// and after them: they enter as one event (CR 603.6a, 614.12), so it should come to the same.
fn probe_mass(d: &CardDefinition, base: &GameState, verbose: bool) -> Option<String> {
    let creature = d.is_creature();
    let kind = |t: CardType| d.card_types.contains(&t);
    if !creature && !kind(CardType::Artifact) && !kind(CardType::Enchantment) { return None; }
    if d.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) { return None; }
    let (spell, others): (&str, [&str; 4]) = if creature {
        ("Living Death", ["Elvish Visionary", "Soul Warden", "Goblin King", "Merfolk of the Pearl Trident"])
    } else {
        ("Open the Vaults", ["Ichor Wellspring", "Glorious Anthem", "Sol Ring", "Bonesplitter"])
    };
    let run = |first: bool| {
        let mut g = base.clone();
        let c = g.add_card_to_exile(0, catalog::isamaru_hound_of_konda());
        g.players[0].commanders.push(c);
        for s in 0..3 { g.players[s].life = 60; g.players[s].graveyard.clear(); }
        let all: Vec<CardId> = g.battlefield.iter().filter(|c| !c.definition.is_land()).map(|c| c.id).collect();
        for x in all { let _ = g.remove_from_battlefield_to_graveyard_raw(x); }
        for s in 0..3 { g.players[s].graveyard.clear(); }
        g.decider = Box::new(YesMan);
        let mut id = None;
        if first { id = Some(g.add_card_to_graveyard(0, d.clone())); }
        for n in others { g.add_card_to_graveyard(0, by_name(n)); }
        let id = id.unwrap_or_else(|| g.add_card_to_graveyard(0, d.clone()));
        MINE.set(1);
        cast(&mut g, 0, spell, None, id, &mut false);
        MINE.set(0);
        tally(&g)
    };
    let (a, b) = (run(true), run(false));
    if verbose { println!("first {a:?}\n last {b:?}"); }
    (a != b).then(|| a.iter().zip(&b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, (x, y))| format!("{i}:{x}/{y}")).collect::<Vec<_>>().join(" "))
}
