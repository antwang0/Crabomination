//! `meta_sweep`'s relations for a card that comes another way, or whose controller does.

use super::*;
use crabomination::card::{CardInstance, CardType};
use crabomination::effect::Value;

/// Its controller's turn is another player's to play: every choice made alike, they are still "you" (CR 724.3, 724.6).
pub fn enslaved(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |slave: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if slave {
            b.g.controlled_by = vec![None; N];
            b.g.controlled_by[b.me] = Some(b.seat[1]);
        }
        let done = if ev == "self" { cast_me(&mut b) } else { fire(&mut b, ev).map(|_| ()) };
        if done.is_none() || !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[]))
    };
    match (run(false), run(true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "free" } else { "controlled" })]),
    }
}

/// A blank creature merged under it ("merged") or over it ("beneath"): the pile has its abilities, and does with them what it
/// does alone (CR 730.2a, 702.140e).
pub fn merged(def: &CardDefinition, ev: &str, over: bool) -> Option<Vec<String>> {
    if !def.is_creature() || matches!(ev, "self" | "etb") { return None; }
    let run = |pile: bool| {
        let mut b = with(def, ev);
        let blank = CardDefinition {
            name: def.name,
            cost: def.cost.clone(),
            card_types: vec![CardType::Creature],
            supertypes: def.supertypes.clone(),
            subtypes: def.subtypes.clone(),
            power: def.power,
            toughness: def.toughness,
            ..Default::default()
        };
        let id = b.g.add_card_to_hand(b.me, blank);
        let i = b.g.players[b.me].hand.iter().position(|c| c.id == id)?;
        let card: CardInstance = b.g.players[b.me].hand.remove(i);
        if pile { b.g.battlefield_find_mut(b.src)?.apply_mutate(card, over); }
        fire(&mut b, ev)?;
        if !drain(&mut b.g) { return None; }
        // Of a pile that left, the other card is the only difference.
        Some(digest(&b.g, &b.seat, &[id]))
    };
    match (run(false), run(true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "alone" } else { "merged" })]),
    }
}

/// A permanent spell and a copy of it, against two cast: the copy enters as a token, and "if you cast it" isn't true of it
/// (CR 608.3f, 707.10f).
pub fn coined(def: &CardDefinition) -> Option<Vec<String>> {
    if !def.is_permanent() || def.is_land() || def.supertypes.contains(&crabomination::card::Supertype::Legendary) { return None; }
    let mut a = with(def, "etb");
    cast_me(&mut a)?;
    let copy = Effect::CopySpell { what: Selector::Target(0), count: Value::ONE };
    a.g.resolve_effect(&copy, &EffectContext::for_spell(a.me, Some(Target::Permanent(a.src)), 0, 0)).ok()?;
    let spells = a.g.stack.iter().filter(|i| matches!(i, StackItem::Spell { .. })).count();
    if spells != 2 || !drain(&mut a.g) { return None; }
    let mut b = with(def, "etb");
    let again = b.g.add_card_to_hand(b.me, def.clone());
    let i = b.g.players[b.me].hand.iter().position(|c| c.id == again)?;
    let spare = b.g.players[b.me].hand.remove(i);
    cast_me(&mut b)?;
    if !drain(&mut b.g) { return None; }
    b.g.players[b.me].hand.push(spare);
    b.src = again;
    cast_me(&mut b)?;
    if !drain(&mut b.g) { return None; }
    let strip = |g: &GameState, seat: &[usize]| -> Vec<String> { digest(g, seat, &[]).into_iter().map(|l| l.split(" mana ").next().unwrap().to_string()).collect() };
    diff(strip(&b.g, &b.seat), strip(&a.g, &a.seat))
}

/// Under a Vedalken Orrery, cast on the next seat's turn as on its controller's: only what speaks of a turn differs.
pub fn flashed(def: &CardDefinition) -> Option<Vec<String>> {
    if def.is_land() || def.is_instant() { return None; }
    let run = |theirs: bool| {
        let mut b = with(def, "etb");
        b.g.add_card_to_battlefield(b.me, catalog::vedalken_orrery());
        if theirs { b.g.active_player_idx = b.seat[1]; }
        cast_me(&mut b)?;
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[]))
    };
    match (run(false), run(true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "own turn" } else { "theirs" })]),
    }
}
