//! `meta_sweep`'s relations for what a trigger is about (CR 608.2h): the card has gone elsewhere since, or never got to the graveyard.

use super::*;
use crabomination::effect::{PlayerRef, StaticEffect, ZoneDest};

/// The ways seat 1 sets off a trigger that names a card of theirs.
pub const DOINGS: [&str; 7] = ["entered", "landed", "died", "discarded", "drew", "sacrificed", "borrowed"];

/// `card` goes to seat 0's side of the board, or to `to`, with nothing else happening.
fn spirit_away(g: &mut GameState, me: usize, card: CardId) {
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    if g.battlefield_find(card).is_some() {
        upon(g, me, card, Effect::GainControl { what: Selector::Target(0), to: None, duration: crabomination::effect::Duration::Permanent });
    } else {
        let _ = g.resolve_effect(&Effect::Move { what: Selector::This, to }, &EffectContext::for_ability(card, me, None));
    }
}

/// Seat 1 does `doing` under seat 0's `def`; the card it was about.
fn done_by(b: &mut Board, doing: &str, owner: usize) -> Option<CardId> {
    let (me, foe) = (b.me, b.seat[1]);
    let g = &mut b.g;
    g.active_player_idx = foe;
    g.priority.player_with_priority = foe;
    let said = |g: &mut GameState, e: &Effect, c: CardId, by: usize| {
        let ev = g.resolve_effect(e, &EffectContext::for_ability(c, by, None)).ok()?;
        g.dispatch_triggers_for_events(&ev);
        g.check_state_based_actions();
        Some(())
    };
    let c = match doing {
        "entered" => { let c = g.add_card_to_hand(foe, catalog::craw_wurm()); arrive(g, foe, c)?; c }
        "landed" => { let c = g.add_card_to_hand(foe, catalog::mountain()); g.perform_action(GameAction::PlayLand(c)).ok()?; c }
        "died" => { let c = g.add_card_to_battlefield(foe, catalog::craw_wurm()); said(g, &Effect::Destroy { what: Selector::This }, c, me)?; c }
        "sacrificed" => { let c = g.add_card_to_battlefield(foe, catalog::ornithopter()); said(g, &Effect::SacrificePermanent { what: Selector::This }, c, foe)?; c }
        "discarded" => {
            g.players[foe].hand.clear();
            let c = g.add_card_to_hand(foe, catalog::craw_wurm());
            said(g, &Effect::Discard { who: Selector::You, amount: crabomination::effect::Value::ONE, random: true }, c, foe)?;
            c
        }
        "drew" => {
            let c = g.add_card_to_library(foe, catalog::craw_wurm());
            let i = g.players[foe].library.iter().position(|x| x.id == c)?;
            let top = g.players[foe].library.remove(i);
            g.players[foe].library.insert(0, top);
            said(g, &Effect::Draw { who: Selector::You, amount: crabomination::effect::Value::ONE }, c, foe)?;
            c
        }
        // Seat 1's cast of `owner`'s card, countered before anything it set off resolves.
        "borrowed" => {
            let c = g.add_card_to_hand(foe, catalog::craw_wurm());
            let i = g.players[foe].hand.iter().position(|x| x.id == c)?;
            g.players[foe].hand[i].owner = owner;
            for k in crabomination::mana::Color::ALL { g.players[foe].mana_pool.add(k, 8); }
            g.perform_action(GameAction::CastSpell { card_id: c, target: None, additional_targets: vec![], mode: None, x_value: None }).ok()?;
            c
        }
        _ => return None,
    };
    g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == b.src)).then_some(c)
}

/// `traded`: the card seat 1's doing was about is seat 0's before the trigger resolves, or after it.
/// Only "its controller" and what counts seat 0's board may tell the two apart. `vanished`: it is exiled.
pub fn traded(def: &CardDefinition, doing: &str, how: &str) -> Option<Vec<String>> {
    let spirit_away = |g: &mut GameState, me: usize, c: CardId| match how {
        "vanished" => { let _ = g.resolve_effect(&Effect::Move { what: Selector::This, to: ZoneDest::Exile }, &EffectContext::for_ability(c, me, None)); }
        _ => spirit_away(g, me, c),
    };
    let run = |first: bool| {
        let mut b = with(def, doing);
        let owner = if doing == "borrowed" && first { b.me } else { b.seat[1] };
        let c = done_by(&mut b, doing, owner)?;
        if doing == "borrowed" {
            upon(&mut b.g, owner, c, Effect::CounterSpell { what: Selector::Target(0) });
            if b.g.stack.iter().any(|i| matches!(i, StackItem::Spell { card, .. } if card.id == c)) { return None; }
        } else if first { spirit_away(&mut b.g, b.me, c); }
        if !drain(&mut b.g) { return None; }
        if doing != "borrowed" && !first { spirit_away(&mut b.g, b.me, c); }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[c]))
    };
    diff(run(false)?, run(true)?)
}

/// `buried`: with every card exiled instead of put into a graveyard, a card does the rest of what it does:
/// "destroyed", "milled" and "discarded this way" count all the same (CR 614.6, 701.9c).
pub fn buried(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |peace: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        let mut calm = CardDefinition { name: "Calm", card_types: vec![crabomination::card::CardType::Artifact], keywords: vec![crabomination::card::Keyword::Indestructible], ..Default::default() };
        if peace {
            calm.static_abilities = catalog::rest_in_peace().static_abilities.into_iter().filter(|s| !matches!(s.effect, StaticEffect::PumpPT { .. })).collect();
        }
        let calm = b.g.add_card_to_battlefield(b.seat[1], calm);
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !drain(&mut b.g) { return None; }
        let skip = [b.src, calm];
        let mut out: Vec<String> = digest(&b.g, &b.seat, &skip).into_iter().filter(|l| !l.starts_with("ex p") && !l.contains(" gy ")).collect();
        for (l, &s) in b.seat.iter().enumerate() {
            let mut away: Vec<&str> = b.g.players[s].graveyard.iter().chain(b.g.exile.iter().filter(|c| c.owner == s)).filter(|c| !skip.contains(&c.id)).map(|c| c.definition.name).collect();
            away.sort_unstable();
            out.push(format!("p{l} away {}", away.join(",")));
        }
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// `cremated`, `risen`: seat 0's `def` dies with counters on it, and its card is exiled, or put onto seat 1's battlefield, before what
/// its death set off resolves in one copy, after in the other. Only what speaks of the card in the graveyard may differ (CR 113.7a).
pub fn after_death(def: &CardDefinition, how: &str) -> Option<Vec<String>> {
    let run = |first: bool| {
        let mut b = with(def, "die");
        let (me, foe, src) = (b.me, b.seat[1], b.src);
        b.g.battlefield_find_mut(src)?.add_counters(CounterType::PlusOnePlusOne, 3);
        let ev = b.g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(src, foe, None)).ok()?;
        b.g.dispatch_triggers_for_events(&ev);
        b.g.check_state_based_actions();
        let buried = |g: &GameState| g.players[me].graveyard.iter().any(|c| c.id == src);
        if !buried(&b.g) || !b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == src)) { return None; }
        let go = |g: &mut GameState| {
            if !buried(g) { return; }
            match how {
                "risen" => spirit_away(g, foe, src),
                _ => { let _ = g.resolve_effect(&Effect::Move { what: Selector::This, to: ZoneDest::Exile }, &EffectContext::for_ability(src, me, None)); }
            }
            // An arrival's own triggers wait for the check after it.
            g.check_state_based_actions();
        };
        if first { go(&mut b.g); }
        if !drain(&mut b.g) { return None; }
        if !first { go(&mut b.g); }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[src]))
    };
    diff(run(false)?, run(true)?)
}

/// `unspelled`: seat 0's X spell, kept off the table by a counter before what its casting set off resolves, or after it: "that
/// spell's mana value", its X, color and the mana spent on it are what they were (CR 608.2h).
pub fn unspelled(def: &CardDefinition, what: &str) -> Option<Vec<String>> {
    let run = |first: bool| {
        let mut b = with(def, what);
        let (me, foe) = (b.me, b.seat[1]);
        let g = &mut b.g;
        for k in crabomination::mana::Color::ALL { g.players[me].mana_pool.add(k, 3); }
        let (card, target, x_value) = match what {
            "x spell" => (catalog::blaze(), Some(Target::Player(foe)), Some(4)),
            "creature" => (catalog::craw_wurm(), None, None),
            _ => (catalog::sol_ring(), None, None),
        };
        let c = g.add_card_to_hand(me, card);
        g.perform_action(GameAction::CastSpell { card_id: c, target, additional_targets: vec![], mode: None, x_value }).ok()?;
        if !g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == b.src)) { return None; }
        let counter = |g: &mut GameState| upon(g, foe, c, Effect::CounterSpell { what: Selector::Target(0) });
        if first { counter(g); }
        // The triggers above the spell, and no further.
        for _ in 0..60 {
            if g.stack.is_empty() || matches!(g.stack.last(), Some(StackItem::Spell { card, .. }) if card.id == c) { break; }
            pass(g)?;
        }
        if !first { counter(g); }
        if !drain(g) { return None; }
        Some(digest(&b.g, &b.seat, &[c]))
    };
    diff(run(false)?, run(true)?)
}

/// `strangers`: cards lie in exile with another permanent's name on them, or the same cards have
/// no such tie: "exiled with this" and "the exiled card" are seat 0's `def`'s own (CR 607.2a).
pub fn strangers(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |tied: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        let g = &mut b.g;
        let holders = [b.me, b.seat[1]].map(|s| g.add_card_to_battlefield(s, CardDefinition { name: "Holder", card_types: vec![crabomination::card::CardType::Artifact], keywords: vec![crabomination::card::Keyword::Indestructible], ..Default::default() }));
        for &s in &b.seat {
            for (holder, d) in holders.into_iter().zip([catalog::craw_wurm as Card, catalog::lightning_bolt]) {
                let c = g.add_card_to_exile(s, d());
                if tied { g.exile.iter_mut().find(|x| x.id == c)?.exiled_with = Some(holder); }
            }
        }
        match ev {
            "self" => cast_me(&mut b)?,
            "dying" => {
                let e = b.g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(b.src, b.me, None)).ok()?;
                b.g.dispatch_triggers_for_events(&e);
                b.g.check_state_based_actions();
            }
            _ => { fire(&mut b, ev)?; }
        }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[]))
    };
    diff(run(false)?, run(true)?)
}

/// `onloan`: seat 0 casts `def`, which seat 1 owns: only where the card itself goes, and what asks who owns it, may differ (CR 109.5).
pub fn onloan(def: &CardDefinition) -> Option<Vec<String>> {
    let run = |lent: bool| {
        let mut b = with(def, "etb");
        if lent {
            let i = b.g.players[b.me].hand.iter().position(|c| c.id == b.src)?;
            b.g.players[b.me].hand[i].owner = b.seat[1];
        }
        cast_me(&mut b)?;
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[b.src]))
    };
    diff(run(false)?, run(true)?)
}

/// `siege`: the attack is on seat 1's planeswalker rather than on seat 1; what says "attacks" and no more hears both (CR 508.1).
pub fn siege(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |walker: bool| {
        let mut b = with(def, ev);
        let (me, foe) = if ev == "o-attack" { (b.seat[1], b.me) } else { (b.me, b.seat[1]) };
        let g = &mut b.g;
        g.active_player_idx = me;
        g.priority.player_with_priority = me;
        let jace = g.add_card_to_battlefield(foe, catalog::jace_beleren());
        g.battlefield_find_mut(jace)?.add_counters(CounterType::Loyalty, 20);
        let body = if ev == "o-attack" {
            g.battlefield.iter().find(|c| c.controller == me && c.definition.name == "Serra Angel")?.id
        } else if g.battlefield_find(b.src)?.definition.is_creature() { b.src } else { g.battlefield_find(b.src)?.attached_to? };
        g.step = TurnStep::DeclareAttackers;
        let target = if walker { AttackTarget::Planeswalker(jace) } else { AttackTarget::Player(foe) };
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: body, target }])).ok()?;
        if !drain(g) { return None; }
        Some(digest(g, &b.seat, &[jace]))
    };
    match (run(false), run(true)) {
        (Some(a), Some(b)) => diff(a, b),
        (Some(_), None) => Some(vec!["not at a planeswalker".into()]),
        _ => None,
    }
}
