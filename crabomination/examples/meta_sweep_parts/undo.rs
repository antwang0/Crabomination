//! `meta_sweep`'s relations where something is done and undone, or never done at all.

use super::*;
use crabomination::effect::{Duration, Value};
use crabomination::mana::{Color, ManaPool};

fn seen(b: &Board, skip: &[CardId]) -> Vec<String> {
    let mut out = digest(&b.g, &b.seat, skip);
    if !skip.contains(&b.src) { out.push(portrait(&b.g, b.src)); }
    out
}

/// `ev` in the board `prepare` leaves, against the board nothing was done to; the sources aside.
fn still(def: &CardDefinition, ev: &str, prepare: impl Fn(&mut Board) -> Option<()>) -> Option<Vec<String>> {
    let run = |changed: bool| {
        let mut b = with(def, ev);
        upon(&mut b.g, b.me, b.src, Effect::Noop);
        b.g.check_state_based_actions();
        if !drain(&mut b.g) { return None; }
        if changed { prepare(&mut b)?; }
        b.g.battlefield_find(b.src)?;
        b.g.clear_sickness(b.src);
        let done = fire(&mut b, ev).is_some();
        if !drain(&mut b.g) { return Some(vec!["stuck".into()]); }
        let mut out = seen(&b, &[]);
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// Taken by the next seat and given back, a permanent is what it was (CR 613.7).
pub fn lent(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    still(def, ev, |b| {
        for to in [b.seat[1], b.me] {
            upon(&mut b.g, to, b.src, Effect::GainControl { what: Selector::Target(0), to: None, duration: Duration::Permanent });
            b.g.check_state_based_actions();
            if !drain(&mut b.g) { return None; }
        }
        (b.g.battlefield_find(b.src)?.controller == b.me).then_some(())
    })
}

/// Phased out and in again it is what it was (CR 702.26d).
pub fn rephased(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    still(def, ev, |b| {
        upon(&mut b.g, b.me, b.src, Effect::PhaseOut { what: Selector::Target(0), until_source_leaves: false });
        b.g.check_state_based_actions();
        if !drain(&mut b.g) { return None; }
        if b.g.battlefield_find(b.src).is_some() { return None; }
        b.g.do_untap();
        b.g.check_state_based_actions();
        drain(&mut b.g).then_some(())
    })
}

/// Two of it, one of them gone, are one of it.
pub fn oneless(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if def.supertypes.contains(&crabomination::card::Supertype::Legendary) || def.is_aura() { return None; }
    let run = |second: bool| {
        let mut b = with(def, ev);
        if second {
            let more = b.g.add_card_to_battlefield(b.me, def.clone());
            b.g.check_state_based_actions();
            upon(&mut b.g, b.me, more, Effect::Noop);
            if !drain(&mut b.g) { return None; }
            b.g.remove_from_battlefield_to_exile(more);
            b.g.exile.retain(|c| c.id != more);
        }
        b.g.check_state_based_actions();
        b.g.stack.clear();
        b.g.battlefield_find(b.src)?;
        let done = fire(&mut b, ev).is_some();
        if !drain(&mut b.g) { return Some(vec!["stuck".into()]); }
        let mut out = seen(&b, &[]);
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// A creature there before the source or after it is the same creature (CR 611.3a).
pub fn ordered(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |before: bool| {
        let mut b = with(def, ev);
        let bodies = [catalog::craw_wurm as Card, catalog::ornithopter, catalog::llanowar_elves];
        let mut mine = vec![];
        if before {
            let mut g = base().g.clone();
            g.decider = Box::new(Yes);
            for d in bodies { let id = g.add_card_to_battlefield(b.me, d()); g.clear_sickness(id); mine.push(id); }
            b.src = g.add_card_to_battlefield(b.me, def.clone());
            g.clear_sickness(b.src);
            b.g = g;
        } else {
            let mut g = base().g.clone();
            g.decider = Box::new(Yes);
            b.src = g.add_card_to_battlefield(b.me, def.clone());
            g.clear_sickness(b.src);
            g.check_state_based_actions();
            for d in bodies { let id = g.add_card_to_battlefield(b.me, d()); g.clear_sickness(id); mine.push(id); }
            b.g = g;
        }
        b.g.check_state_based_actions();
        let done = fire(&mut b, ev).is_some();
        if !drain(&mut b.g) { return None; }
        let mut out = seen(&b, &[]);
        out.extend(mine.iter().map(|&i| portrait(&b.g, i)));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(true)?, run(false)?)
}

/// A copy of its ability on the stack is the ability once more (CR 707.10).
pub fn echoed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, ev);
    fire(&mut b, ev)?;
    let mine: Vec<usize> = b.g.stack.iter().enumerate()
        .filter(|(_, it)| matches!(it, StackItem::Trigger { source, .. } if *source == b.src)).map(|(i, _)| i).collect();
    let [at] = mine[..] else { return None };
    if at + 1 != b.g.stack.len() { return None; }
    let run = |copy: bool| {
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        if copy {
            let e = Effect::CopyAbility { what: Selector::Target(0), times: Value::ONE };
            g.resolve_effect(&e, &EffectContext::for_spell(b.me, Some(Target::Permanent(b.src)), 0, 0)).ok()?;
        } else {
            let again = g.stack.last()?.clone();
            g.stack.push(again);
        }
        if g.stack.len() != b.g.stack.len() + 1 { return Some(vec!["no copy".into()]); }
        // Its copier may aim it anew: here it doesn't.
        if copy {
            let (first, more) = match &g.stack[at] {
                StackItem::Trigger { target, additional_targets, .. } => (target.clone(), additional_targets.clone()),
                _ => return None,
            };
            if let Some(StackItem::Trigger { target, additional_targets, .. }) = g.stack.last_mut() {
                *target = first;
                *additional_targets = more;
            }
        }
        if !drain(&mut g) { return None; }
        Some(digest(&g, &b.seat, &[]))
    };
    diff(run(false)?, run(true)?)
}

/// A spell countered did nothing: a turn later all is as if it had been binned (CR 701.6a).
pub fn annulled(def: &CardDefinition) -> Option<Vec<String>> {
    let run = |cast: bool| {
        let mut b = with(def, "etb");
        let me = b.me;
        if cast {
            cast_me(&mut b)?;
            let i = b.g.stack.iter().position(|it| matches!(it, StackItem::Spell { card, .. } if card.id == b.src))?;
            let top = b.g.stack.len() - 1;
            if i != top { return None; }
            upon(&mut b.g, b.seat[1], b.src, Effect::CounterSpell { what: Selector::Target(0) });
            if !b.g.stack.is_empty() { return None; }
        } else {
            let i = b.g.players[me].hand.iter().position(|c| c.id == b.src)?;
            let c = b.g.players[me].hand.remove(i);
            b.g.players[me].graveyard.push(c);
        }
        for p in &mut b.g.players { p.mana_pool = Default::default(); }
        let turn = b.g.turn_number;
        for _ in 0..120 {
            if b.g.is_game_over() || b.g.turn_number > turn + 1 { break; }
            pass(&mut b.g)?;
        }
        Some(digest(&b.g, &b.seat, &[]))
    };
    diff(run(false)?, run(true)?)
}

/// An action the engine refuses leaves the game as it was, to the last field (CR 733.1).
pub fn refused(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if !matches!(ev, "self" | "upkeep") { return None; }
    let mut b = with(def, if ev == "self" { "etb" } else { "upkeep" });
    let me = b.me;
    let foe = b.seat[1];
    let lands: Vec<CardId> = b.g.battlefield.iter().filter(|c| c.controller == me && (c.definition.is_land() || c.definition.name == "Sol Ring") && c.id != b.src).map(|c| c.id).collect();
    for id in lands { bounce(&mut b.g, id); }
    let forest = b.g.battlefield.iter().find(|c| c.controller == foe && c.definition.name == "Forest").map(|c| c.id);
    let aims = [
        (None, vec![]),
        (Some(Target::Player(foe)), vec![Target::Player(foe), Target::Player(me)]),
        (Some(Target::Permanent(forest?)), vec![Target::Permanent(forest?)]),
        (Some(Target::Permanent(CardId(999_999))), vec![]),
    ];
    let auto = |g: &GameState, e: &Effect| g.auto_targets_for_effect_all_slots_sourced(e, me, None, Some(b.src));
    let mut tries: Vec<(String, GameAction)> = vec![];
    if ev == "self" {
        if def.is_land() { return None; }
        let mut aims = aims.to_vec();
        aims.push(auto(&b.g, &def.effect));
        for (i, (target, additional_targets)) in aims.into_iter().enumerate() {
            for (x, mode) in [(Some(0), None), (Some(60), None), (None, Some(9))] {
                tries.push((format!("cast aim {i} x {x:?}"), GameAction::CastSpell { card_id: b.src, target: target.clone(), additional_targets: additional_targets.clone(), mode, x_value: x }));
            }
        }
    } else {
        for (ability_index, a) in def.activated_abilities.iter().enumerate() {
            let mut aims = aims.to_vec();
            aims.push(auto(&b.g, &a.effect));
            for (i, (target, additional_targets)) in aims.into_iter().enumerate() {
                for x_value in [Some(0), Some(60)] {
                    tries.push((format!("act{ability_index} aim {i} x {x_value:?}"), GameAction::ActivateAbility { card_id: b.src, ability_index, target: target.clone(), additional_targets: additional_targets.clone(), x_value, mode: None }));
                }
            }
        }
        for (i, _) in def.loyalty_abilities.iter().enumerate() {
            for (target, _) in aims.clone() {
                tries.push((format!("loyalty{i}"), GameAction::ActivateLoyaltyAbility { card_id: b.src, ability_index: i, target, x_value: None }));
            }
        }
        tries.push(("attack twice".into(), GameAction::DeclareAttackers(vec![Attack { attacker: b.src, target: AttackTarget::Player(foe) }; 2])));
        tries.push(("block".into(), GameAction::DeclareBlockers(vec![(b.src, b.src)])));
    }
    let mut out = vec![];
    let whole = |g: &GameState| serde_json::to_string(g).ok();
    let before = whole(&b.g)?;
    let mut pool = ManaPool::default();
    for c in Color::ALL { pool.add(c, 9); }
    pool.add_colorless(20);
    for rich in [false, true] {
        for (what, action) in &tries {
            let mut g = b.g.clone();
            if rich { g.players[me].mana_pool = pool.clone(); }
            let Err(e) = g.perform_action(action.clone()) else { continue };
            if rich { g.players[me].mana_pool = b.g.players[me].mana_pool.clone(); }
            let now = whole(&g)?;
            if now != before {
                let mut at = vec![];
                changed_at("", &serde_json::from_str(&before).ok()?, &serde_json::from_str(&now).ok()?, &mut at);
                out.push(format!("{what} rich {rich} {e:?}: {}", at.join(", ")));
                if out.len() > 3 { return Some(out); }
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The paths at which two values differ.
fn changed_at(path: &str, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
    use serde_json::Value as J;
    if a == b || out.len() > 5 { return; }
    match (a, b) {
        (J::Object(x), J::Object(y)) => {
            for (k, v) in x { changed_at(&format!("{path}.{k}"), v, y.get(k).unwrap_or(&J::Null), out); }
            for k in y.keys().filter(|k| !x.contains_key(*k)) { out.push(format!("{path}.{k} new")); }
        }
        (J::Array(x), J::Array(y)) if x.len() == y.len() => {
            for (i, (v, w)) in x.iter().zip(y).enumerate() { changed_at(&format!("{path}[{i}]"), v, w, out); }
        }
        _ => {
            let short = |v: &J| v.to_string().chars().take(60).collect::<String>();
            out.push(format!("{path} {} -> {}", short(a), short(b)));
        }
    }
}

/// Numbers past any table's: nothing overflows (CR 107.1). Panics alone are rows.
pub fn huge(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    for p in &mut b.g.players { p.life = 2_000_000_000; }
    let bodies: Vec<CardId> = b.g.battlefield.iter().filter(|c| c.definition.is_creature()).map(|c| c.id).collect();
    for id in bodies { b.g.battlefield_find_mut(id)?.add_counters(CounterType::PlusOnePlusOne, 1_500_000_000); }
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    drain(&mut b.g);
    None
}

/// What the engine takes, the client offers: a card or an ability a seat could use now is in its affordances.
pub fn lit(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = match ev {
        "self" => with(def, "etb"),
        "upkeep" => with(def, "upkeep"),
        "die" => {
            let mut b = with(def, "etb");
            let i = b.g.players[b.me].hand.iter().position(|c| c.id == b.src)?;
            let c = b.g.players[b.me].hand.remove(i);
            b.g.players[b.me].graveyard.push(c);
            b
        }
        _ => return None,
    };
    let me = b.me;
    for c in Color::ALL { b.g.players[me].mana_pool.add(c, 9); }
    b.g.players[me].mana_pool.add_colorless(20);
    b.g.players[me].wants_ui = true;
    let takes = |action: GameAction| b.g.clone().perform_action(action).is_ok();
    let offered = b.g.compute_hand_affordances(me);
    let aim = |e: &Effect| b.g.auto_targets_for_effect_all_slots_sourced(e, me, None, Some(b.src));
    let mut out = vec![];
    match ev {
        "self" => {
            let (target, additional_targets) = aim(&def.effect);
            let cast = |x_value| GameAction::CastSpell { card_id: b.src, target: target.clone(), additional_targets: additional_targets.clone(), mode: None, x_value };
            let ok = if def.is_land() { takes(GameAction::PlayLand(b.src)) } else { takes(cast(Some(1))) || takes(cast(None)) };
            if ok && !def.is_land() && !offered.castable.contains(&b.src) { out.push("a cast the client does not offer".into()); }
        }
        "upkeep" => {
            for (i, a) in def.activated_abilities.iter().enumerate() {
                if format!("{:?}", a.effect).contains("AddMana") { continue; }
                let (target, additional_targets) = aim(&a.effect);
                let ok = takes(GameAction::ActivateAbility { card_id: b.src, ability_index: i, target, additional_targets, x_value: Some(1), mode: None });
                let there = offered.activatable_abilities.contains(&(b.src, i));
                if ok != there { out.push(format!("ability {i}: engine {ok}, offered {there}")); }
            }
        }
        _ => {
            for (i, a) in def.activated_abilities.iter().enumerate() {
                if format!("{:?}", a.effect).contains("AddMana") { continue; }
                let (target, additional_targets) = aim(&a.effect);
                let ok = takes(GameAction::ActivateAbility { card_id: b.src, ability_index: i, target, additional_targets, x_value: Some(1), mode: None });
                let there = offered.activatable_graveyard.contains(&(b.src, i));
                if ok != there { out.push(format!("graveyard ability {i}: engine {ok}, offered {there}")); }
            }
            let (target, additional_targets) = aim(&def.effect);
            let cast = GameAction::CastFlashback { card_id: b.src, target, additional_targets, mode: None, x_value: Some(1) };
            let (ok, there) = (takes(cast), offered.castable_graveyard.contains(&b.src));
            if ok != there { out.push(format!("graveyard cast: engine {ok}, offered {there}")); }
        }
    }
    (!out.is_empty()).then_some(out)
}

thread_local! {
    /// Is each question read (`worded`), and what is wrong with those read so far.
    pub static READING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static AMISS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn amiss(what: String) {
    AMISS.with_borrow_mut(|a| if !a.contains(&what) { a.push(what) });
}

/// A line a person reads: said, and in words.
fn read_line(at: &str, line: &str) {
    let odd = |why: &str| amiss(format!("{at}: {why}: {line:?}"));
    if line.trim().is_empty() { return odd("empty"); }
    if line != line.trim() || line.contains("  ") || line.contains(" ,") || line.contains(" .") && !line.contains(" ...") { odd("spaces"); }
    for code in ["Some(", "CardId", "Const(", "::", "Effect", "Selector", " { ", "()", "None", "Requirement", "XFrom", "Seat("] {
        if line.contains(code) { odd("code"); }
    }
    let snake = |w: &str| w.contains('_') && !w.contains("__") && w.chars().all(|c| c == '_' || c.is_ascii_lowercase());
    if line.split_whitespace().any(snake) { odd("a name of ours"); }
    let words: Vec<String> = line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    for w in words.windows(2) {
        let vowel = w[1].starts_with(['a', 'e', 'i', 'o']) && !w[1].starts_with("one") && !w[1].starts_with("eu");
        if w[0] == "a" && vowel && w[1].len() > 1 || w[0] == "an" && w[1].starts_with(|c: char| "bcdfgjklmnpqrstvwyz".contains(c)) && w[1].len() > 1 { odd("a / an"); }
        if w[0] == "1" && ["cards", "counters", "creatures", "lands", "permanents", "tokens", "times", "targets"].contains(&w[1].as_str()) { odd("one of many"); }
        if w[0] == w[1] && !["that", "had", "blah"].contains(&w[0].as_str()) && w[0].len() > 2 { odd("said twice"); }
    }
}

fn no_twins(at: &str, lines: &[String]) {
    for (i, l) in lines.iter().enumerate() {
        read_line(at, l);
        if lines[..i].contains(l) { amiss(format!("{at}: two are {l:?}")); }
    }
}

pub fn read(d: &Decision) {
    match d {
        Decision::ChooseTarget { legal, source_name, description, .. } => {
            read_line("target", description);
            read_line("target source", source_name);
            if legal.is_empty() { amiss("target: none legal".into()); }
            if legal.iter().enumerate().any(|(i, t)| legal[..i].contains(t)) { amiss("target: one offered twice".into()); }
        }
        Decision::ChooseMode { num_modes, mode_texts, .. } | Decision::ChooseModes { num_modes, mode_texts, .. } => {
            if mode_texts.len() != *num_modes { amiss(format!("modes: {num_modes} with {} texts", mode_texts.len())); }
            no_twins("mode", mode_texts);
        }
        Decision::OptionalTrigger { description, .. } => read_line("may", description),
        Decision::ChooseAmount { prompt, max, .. } => {
            read_line("amount", prompt);
            if *max == 0 { amiss(format!("amount: 0 at most: {prompt:?}")); }
        }
        Decision::ChooseOption { prompt, options, .. } => {
            read_line("option", prompt);
            no_twins("option", options);
            if options.len() < 2 { amiss(format!("option: {} to choose from: {prompt:?}", options.len())); }
        }
        Decision::ChooseCards { prompt, candidates, min, max, eligible, .. } => {
            read_line("cards", prompt);
            let able = eligible.as_ref().map_or(candidates.len(), Vec::len) as u32;
            if min > max || *min > able { amiss(format!("cards: {min} to {max} of {able}: {prompt:?}")); }
            if able == 0 { amiss(format!("cards: none to pick: {prompt:?}")); }
            if *min == able && *max == able { amiss(format!("cards: no choice, {able} of {able}: {prompt:?}")); }
            if candidates.iter().enumerate().any(|(i, c)| candidates[..i].iter().any(|k| k.0 == c.0)) { amiss(format!("cards: one listed twice: {prompt:?}")); }
        }
        Decision::DivideDamage { noun, targets, total, .. } => {
            read_line("divide", noun);
            if targets.len() < 2 || *total == 0 { amiss(format!("divide: {total} among {}", targets.len())); }
        }
        Decision::OrderTriggers { triggers, .. } => if triggers.len() < 2 { amiss("order: one trigger".into()); },
        Decision::ChooseColor { legal, .. } => if legal.len() == 1 { amiss("color: one to choose from".into()); },
        _ => {}
    }
}

/// Every question a person is asked reads as a question: words, not code, and something to choose.
pub fn worded(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    for p in &mut b.g.players {
        p.wants_ui = true;
        p.manual_mana = true;
    }
    AMISS.take();
    READING.set(true);
    let done = if ev == "self" { cast_me(&mut b) } else { fire(&mut b, ev).map(|_| ()) };
    if done.is_some() { drain(&mut b.g); }
    READING.set(false);
    let out = AMISS.take();
    (!out.is_empty()).then_some(out)
}
