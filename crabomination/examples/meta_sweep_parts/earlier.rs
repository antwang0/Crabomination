//! `meta_sweep`'s relations between a card and what is no matter to it: what already happened, its own name, how rich everyone is.

use super::*;
use crabomination::card::TokenDefinition;
use crabomination::effect::{Duration, PlayerRef, Value};

/// Every kind of thing that a turn keeps count of, done for both of the first two seats, by and to cards that are gone or plain afterwards.
fn commotion(b: &mut Board) -> Option<()> {
    let it = || Selector::Target(0);
    for (seat, foe) in [(b.seat[0], b.seat[1]), (b.seat[1], b.seat[0])] {
        let g = &mut b.g;
        let act = |g: &mut GameState, effect: Effect, target: Option<Target>| {
            let source = g.battlefield.iter().find(|c| c.controller == seat && c.definition.name == "Glorious Anthem").map(|c| c.id);
            if let Ok(ev) = g.resolve_effect(&effect, &EffectContext { source, ..EffectContext::for_spell(seat, target, 0, 0) }) { g.dispatch_triggers_for_events(&ev); }
            g.check_state_based_actions();
        };
        g.priority.player_with_priority = b.me;
        for (card, target) in [(catalog::lightning_bolt(), Some(Target::Player(foe))), (catalog::ornithopter(), None)] {
            // (A creature only on one's own turn.)
            if seat != b.me && card.is_creature() { continue; }
            let id = g.add_card_to_hand(seat, card);
            g.players[seat].mana_pool.add(crabomination::mana::Color::Red, 1);
            g.priority.player_with_priority = seat;
            g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }).ok()?;
            g.priority.player_with_priority = b.me;
            if !drain(g) { return None; }
        }
        let token = std::sync::Arc::new(TokenDefinition { name: "Nothing".into(), power: 1, toughness: 1, card_types: vec![crabomination::card::CardType::Creature], ..Default::default() });
        act(g, Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: token }, None);
        act(g, Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: crabomination::card::SelectionRequirement::HasName("Nothing".into()) }, None);
        for card in [catalog::craw_wurm(), catalog::sol_ring(), catalog::plains()] {
            let id = g.add_card_to_hand(seat, card);
            arrive(g, seat, id)?;
            act(g, Effect::AddCounter { what: it(), kind: CounterType::PlusOnePlusOne, amount: Value::ONE }, Some(Target::Permanent(id)));
            act(g, Effect::DealDamage { to: it(), amount: Value::ONE }, Some(Target::Permanent(id)));
            act(g, Effect::Destroy { what: it() }, Some(Target::Permanent(id)));
            if !drain(g) { return None; }
        }
        act(g, Effect::Draw { who: Selector::You, amount: Value::ONE }, None);
        act(g, Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }, None);
        act(g, Effect::Mill { who: Selector::You, amount: Value::ONE }, None);
        act(g, Effect::Scry { who: PlayerRef::You, amount: Value::ONE }, None);
        act(g, Effect::GainLife { who: Selector::You, amount: Value::Const(3) }, None);
        act(g, Effect::LoseLife { who: Selector::You, amount: Value::Const(2) }, None);
        let roll = Effect::RollDie { sides: 6, count: Value::ONE, modifier: Value::ZERO, reroll_at_most: 0, ignore_lowest: 0, results: vec![], on_doubles: None };
        act(g, roll, None);
        let bird = g.add_card_to_hand(seat, catalog::ornithopter());
        arrive(g, seat, bird)?;
        act(g, Effect::Exile { what: it() }, Some(Target::Permanent(bird)));
        if !drain(g) { return None; }
    }
    for p in &mut b.g.players { p.mana_pool = Default::default(); }
    Some(())
}

/// Seat 0's next turn, its main phase.
fn a_round_later(b: &mut Board) -> Option<()> {
    let was = b.g.turn_number;
    for _ in 0..400 {
        if b.g.turn_number > was && b.g.active_player_idx == b.me && b.g.step == TurnStep::PreCombatMain && b.g.stack.is_empty() { return Some(()); }
        pass(&mut b.g)?;
    }
    None
}

/// The two boards of `yesterday`: the commotion a round ago, or this turn.
fn day(today: bool) -> &'static Board {
    static B: [std::sync::OnceLock<Board>; 2] = [const { std::sync::OnceLock::new() }; 2];
    B[today as usize].get_or_init(|| {
        let b = base();
        let mut b = Board { g: b.g.clone(), me: b.me, src: b.src, seat: b.seat };
        // Whichever card was drawn is no matter.
        for &s in &b.seat {
            b.g.players[s].library.clear();
            b.g.players[s].hand.clear();
            for _ in 0..60 { b.g.add_card_to_library(s, catalog::forest()); }
        }
        b.g.decider = Box::new(Yes);
        if today { a_round_later(&mut b).expect("a round"); }
        commotion(&mut b).expect("the commotion");
        if !today { a_round_later(&mut b).expect("a round"); }
        for c in b.g.battlefield.iter().map(|c| c.id).collect::<Vec<_>>() { b.g.clear_sickness(c); }
        b.g.priority.player_with_priority = b.me;
        b
    })
}

/// What was done earlier this turn is no matter to a card that doesn't speak of the turn, no more than what was done on the last one.
pub fn yesterday(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |today: bool| {
        let mut b = place(day(today), def, if ev == "self" { "etb" } else { ev });
        let done = if ev == "self" { cast_me(&mut b).is_some() } else { fire(&mut b, ev).is_some() };
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// A card says its own name for "this" (CR 201.5): by another name it does the same, but for one that speaks of cards of that name.
pub fn renamed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |other: bool| {
        let mut d = def.clone();
        if other { d.name = "Nobody"; }
        let mut b = with(&d, if ev == "self" { "etb" } else { ev });
        let done = if ev == "self" { cast_me(&mut b).is_some() } else { after(&mut b, ev).is_some() };
        if !drain(&mut b.g) { return None; }
        let mut out: Vec<String> = digest(&b.g, &b.seat, &[b.src]).into_iter().map(|l| l.replace(def.name, "Nobody")).collect();
        out.sort();
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// Everyone 13 life richer: a card that doesn't speak of life totals does what it did.
pub fn richer(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |more: i32| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        for p in &mut b.g.players { p.life += more; }
        let done = if ev == "self" { cast_me(&mut b).is_some() } else { after(&mut b, ev).is_some() };
        if !drain(&mut b.g) { return None; }
        for p in &mut b.g.players { p.life -= more; }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(0)?, run(13)?)
}

/// A tapped permanent hears and does what an untapped one does.
pub fn spent(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if matches!(ev, "etb" | "self" | "attack" | "damage" | "blocked" | "o-blocks" | "tapped") || ev.starts_with("act") { return None; }
    let run = |tapped: bool| {
        let mut b = with(def, ev);
        b.g.battlefield_find_mut(b.src)?.tapped = tapped;
        let done = after(&mut b, ev).is_some();
        if !drain(&mut b.g) { return None; }
        if let Some(c) = b.g.battlefield_find_mut(b.src) { c.tapped = false; }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// An attack in the turn's second combat phase is an attack as in its first (CR 506.1); so for whatever `ev` is, after a combat nobody fought.
pub fn second_combat(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if matches!(ev, "etb" | "self" | "combat" | "end") || ev.starts_with("o-") || ev.ends_with("upkeep") { return None; }
    let run = |second: bool| {
        let mut b = with(def, ev);
        let combat = if second { Effect::AdditionalCombatPhaseAfterMain { count: Value::ONE } } else { Effect::Noop };
        // The first combat of the turn is passed by, the extra one is next.
        upon(&mut b.g, b.me, b.src, combat);
        if second {
            let mut combats = 0;
            for _ in 0..80 {
                if combats == 1 && b.g.step == TurnStep::PostCombatMain { break; }
                let was = b.g.step;
                pass(&mut b.g)?;
                if b.g.step == TurnStep::EndCombat && was != TurnStep::EndCombat { combats += 1; }
            }
            if !drain(&mut b.g) { return None; }
        }
        b.g.battlefield_find(b.src)?;
        let done = after(&mut b, ev).is_some();
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// Everything in play carries a counter no card names: only what counts counters cares.
pub fn pinned(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |pins: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if pins {
            for id in b.g.battlefield.iter().map(|c| c.id).collect::<Vec<_>>() {
                upon(&mut b.g, b.me, id, Effect::AddCounter { what: Selector::Target(0), kind: CounterType::Wreck, amount: Value::ONE });
            }
            b.g.stack.clear();
        }
        let done = if ev == "self" { cast_me(&mut b).is_some() } else { after(&mut b, ev).is_some() };
        if !drain(&mut b.g) { return None; }
        if let Some(c) = b.g.battlefield_find_mut(b.src) { let n = c.counter_count(CounterType::Wreck); c.remove_counters(CounterType::Wreck, n); }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// `ev` under effects that did nothing: "until end of turn" pumps of 0 and a keyword everything has already. Layers that hold no change change nothing.
pub fn unmoved(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |layers: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if layers {
            for id in b.g.battlefield.iter().map(|c| c.id).collect::<Vec<_>>() {
                upon(&mut b.g, b.me, id, Effect::PumpPT { what: Selector::Target(0), power: Value::ZERO, toughness: Value::ZERO, duration: Duration::EndOfTurn });
            }
            b.g.stack.clear();
        }
        let done = if ev == "self" { cast_me(&mut b).is_some() } else { after(&mut b, ev).is_some() };
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}
