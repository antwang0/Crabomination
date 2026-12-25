//! `meta_sweep`'s relations for a cost (CR 601.2f-h) and a duration (CR 514.2).

use super::*;
use crabomination::mana::{Color, ManaPool, ManaSymbol};

/// The pool that pays `symbols` and no more; `None` for a symbol with no one answer.
fn exactly(symbols: &[ManaSymbol]) -> Option<ManaPool> {
    let mut pool = ManaPool::default();
    for s in symbols {
        match s {
            ManaSymbol::Colored(c) | ManaSymbol::Hybrid(c, _) | ManaSymbol::MonoHybrid(_, c) | ManaSymbol::ColorlessHybrid(c) => pool.add(*c, 1),
            ManaSymbol::Phyrexian(c) | ManaSymbol::PhyrexianHybrid(c, _) => pool.add(*c, 1),
            ManaSymbol::Generic(n) | ManaSymbol::Colorless(n) => pool.add_colorless(*n),
            ManaSymbol::X => {}
            _ => return None,
        }
    }
    Some(pool)
}

/// Every way to be one mana short of `symbols`, with what is missing. (A Phyrexian symbol is payable in life.)
fn one_short(symbols: &[ManaSymbol]) -> Vec<(String, Vec<ManaSymbol>)> {
    let mut out = vec![];
    for (i, s) in symbols.iter().enumerate() {
        let mut less = symbols.to_vec();
        match s {
            ManaSymbol::X | ManaSymbol::Phyrexian(_) | ManaSymbol::PhyrexianHybrid(..) => continue,
            ManaSymbol::Generic(0) => continue,
            ManaSymbol::Generic(n) => less[i] = ManaSymbol::Generic(n - 1),
            ManaSymbol::Colorless(n) if *n > 1 => less[i] = ManaSymbol::Colorless(n - 1),
            _ => { less.remove(i); }
        }
        if !out.iter().any(|(_, l)| *l == less) { out.push((format!("{s:?}"), less)); }
    }
    out
}

/// The printed cost, to the pip, casts the card or activates the ability; one mana less doesn't.
pub fn priced(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let act = match ev { "self" => None, "act0" => Some(0), "act1" => Some(1), "act2" => Some(2), _ => return None };
    if act.is_none() && (def.is_land() || def.no_mana_cost) { return None; }
    let mut b = with(def, if act.is_none() { "etb" } else { ev });
    let me = b.me;
    // Nothing of mine makes mana but the pool.
    let makers: Vec<CardId> = b.g.battlefield.iter()
        .filter(|c| c.controller == me && c.id != b.src && (c.definition.is_land() || c.definition.name == "Sol Ring"))
        .map(|c| c.id).collect();
    for id in makers { bounce(&mut b.g, id); }
    let (symbols, effect) = match act {
        None => (def.cost.symbols.to_vec(), def.effect.clone()),
        Some(i) => {
            let a = b.g.battlefield_find(b.src)?.definition.activated_abilities.get(i)?.clone();
            (a.mana_cost.symbols.to_vec(), a.effect.clone())
        }
    };
    let (target, additional_targets) = b.g.auto_targets_for_effect_all_slots_sourced(&effect, me, None, Some(b.src));
    let action = match act {
        Some(i) => GameAction::ActivateAbility { card_id: b.src, ability_index: i, target, additional_targets, x_value: Some(0), mode: None },
        None => GameAction::CastSpell { card_id: b.src, target, additional_targets, mode: None, x_value: Some(0) },
    };
    let with_pool = |pool: ManaPool| {
        let mut g = b.g.clone();
        g.players[me].mana_pool = pool;
        g.perform_action(action.clone()).map(|_| g.players[me].mana_pool.total())
    };
    let mut plenty = ManaPool::default();
    for c in Color::ALL { plenty.add(c, 9); }
    plenty.add_colorless(20);
    with_pool(plenty).ok()?;
    let mut out = vec![];
    match with_pool(exactly(&symbols)?) {
        Err(e) => out.push(format!("exact cost refused: {e:?}")),
        // An ability may add mana of its own.
        Ok(left) if left > 0 && act.is_none() => out.push(format!("{left} left of the exact cost")),
        Ok(_) => {}
    }
    for (missing, less) in one_short(&symbols) {
        if with_pool(exactly(&less)?).is_ok() { out.push(format!("cast without {missing}")); }
    }
    (!out.is_empty()).then_some(out)
}

/// What each permanent is, its counters aside.
fn faces(g: &GameState, skip: CardId) -> Vec<(CardId, String, String)> {
    g.battlefield.iter().filter(|c| c.id != skip).filter_map(|c| {
        let cp = g.computed_permanent(c.id)?;
        let mut kw: Vec<String> = cp.keywords().iter().map(|k| format!("{k:?}")).collect();
        kw.sort();
        let counters = format!("{:?} {:?}", c.counters, c.attached_to);
        Some((c.id, counters, format!("{} p{} {}/{} {:?} {:?} {:?} {kw:?}", c.definition.name, c.controller, cp.power, cp.toughness, cp.card_types(), cp.subtypes().creature_types, cp.colors)))
    }).collect()
}

/// A spell or ability, a turn later: whatever is still in play, with no new counter or attachment, is what it was
/// (read the rows whose text speaks of a turn; CR 514.2).
pub fn lapsed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if !(ev == "self" || ev.starts_with("act")) { return None; }
    if ev == "self" && def.is_permanent() { return None; }
    let next_turn = |g: &mut GameState| {
        let now = g.active_player_idx;
        for _ in 0..60 {
            if g.active_player_idx != now && g.step == TurnStep::Upkeep { return drain(g).then_some(()); }
            if g.is_game_over() { return None; }
            pass(g)?;
        }
        None
    };
    let run = |act: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if act {
            if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
            if !drain(&mut b.g) { return None; }
        }
        for p in &mut b.g.players { p.mana_pool = Default::default(); }
        next_turn(&mut b.g)?;
        Some(faces(&b.g, b.src))
    };
    let (before, after) = (run(false)?, run(true)?);
    let out: Vec<String> = after.iter()
        .filter_map(|(id, extra, face)| before.iter().find(|(i, e, f)| i == id && e == extra && f != face).map(|(_, _, f)| format!("{f} => {face}")))
        .collect();
    (!out.is_empty()).then_some(out)
}
