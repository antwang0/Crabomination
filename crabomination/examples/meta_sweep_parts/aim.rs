//! `meta_sweep`'s relations for targets (CR 601.2c).

use super::*;
use crabomination::effect::Effect;

/// Everything a slot could name: each player, permanent, graveyard and exiled card.
fn everything(g: &GameState) -> Vec<(Target, String)> {
    let mut all: Vec<(Target, String)> = (0..g.players.len()).map(|p| (Target::Player(p), format!("p{p}"))).collect();
    let mut add = |c: &crabomination::card::CardInstance, at: &str| all.push((Target::Permanent(c.id), format!("{} p{} {at}", c.definition.name, c.controller)));
    for c in g.battlefield.iter() { add(c, "bf"); }
    for p in &g.players { for c in p.graveyard.iter() { add(c, "gy"); } }
    for c in g.exile.iter() { add(c, "ex"); }
    all
}

/// The targets offered for slot 0 are the targets a cast or activation takes.
pub fn agree(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let act = match ev { "self" => None, "act0" => Some(0), "act1" => Some(1), "act2" => Some(2), _ => return None };
    if act.is_none() && !(def.is_instant() || def.is_sorcery() || def.is_aura()) { return None; }
    let mut b = with(def, if act.is_none() { "etb" } else { ev });
    let me = b.me;
    b.g.add_card_to_exile(me, catalog::hill_giant());
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 8); }
    let effect = match act {
        Some(i) => b.g.battlefield_find(b.src)?.definition.activated_abilities.get(i)?.effect.clone(),
        None => def.effect.clone(),
    };
    if let Effect::ChooseMode(modes) = &effect {
        let out: Vec<String> = modes.iter().enumerate()
            .filter_map(|(m, one)| agree_on(&b, act, one, Some(m)).map(|rows| format!("mode {m}: {}", rows.join(", "))))
            .collect();
        return (!out.is_empty()).then_some(out);
    }
    if matches!(effect, Effect::ChooseN { .. } | Effect::ChooseModesCast { .. } | Effect::Spree { .. } | Effect::Tiered { .. }) { return None; }
    agree_on(&b, act, &effect, None)
}

/// One mode's, or the whole effect's, slot 0.
fn agree_on(b: &Board, act: Option<usize>, effect: &Effect, mode: Option<usize>) -> Option<Vec<String>> {
    let me = b.me;
    effect.target_filter_for_slot_in_mode(0, Some(0))?;
    let offered = b.g.enumerate_legal_targets_with_source(effect, me, Some(b.src));
    // The later slots as the engine would fill them.
    let mut out = vec![];
    let (mut took, mut why) = (0, String::new());
    let mut rows = vec![];
    for (t, name) in everything(&b.g) {
        let rest = b.g.auto_targets_for_effect_all_slots(effect, me, None).1;
        let mut ok = false;
        // A later slot that holds this very object takes another.
        let swaps = offered.iter().filter(|o| **o != t && !rest.contains(o)).map(|o| {
            rest.iter().map(|r| if *r == t { o.clone() } else { r.clone() }).collect()
        });
        let tries: Vec<Vec<Target>> = if rest.contains(&t) { swaps.chain([vec![]]).collect() } else { vec![rest.clone(), vec![]] };
        for more in tries {
            for x in [None, Some(0)] {
                let mut g = b.g.clone();
                g.decider = Box::new(Yes);
                let action = match act {
                    Some(i) => GameAction::ActivateAbility { card_id: b.src, ability_index: i, target: Some(t.clone()), additional_targets: more.clone(), x_value: x, mode },
                    None => GameAction::CastSpell { card_id: b.src, target: Some(t.clone()), additional_targets: more.clone(), mode, x_value: x },
                };
                match g.perform_action(action) { Ok(_) => { ok = true; break; } Err(e) => why = format!("{e:?}") }
            }
            if ok { break; }
        }
        took += ok as usize;
        rows.push((offered.contains(&t), ok, name));
    }
    // One nothing is taken for can't be paid here.
    if took == 0 { return None; }
    for (off, ok, name) in rows {
        if off && !ok { out.push(format!("offered, refused: {name}")); }
        if ok && !off { out.push(format!("taken, not offered: {name}")); }
    }
    if !out.is_empty() && !why.is_empty() { out.push(why); }
    (!out.is_empty()).then_some(out)
}

/// A trigger or ability of the source, resolving with a slot-0 target it was
/// never offered, does what one whose target is gone does (CR 608.2b).
pub fn heard(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, ev);
    b.g.add_card_to_exile(b.me, catalog::hill_giant());
    b.g.add_card_to_exile(b.seat[1], catalog::hill_giant());
    fire(&mut b, ev)?;
    let src = b.src;
    let mine = |i: &StackItem| matches!(i, StackItem::Trigger { source, target: Some(_), additional_targets, .. } if *source == src && additional_targets.is_empty());
    let at = b.g.stack.iter().position(mine)?;
    let item = b.g.stack.iter().nth(at)?.clone();
    while !b.g.stack.is_empty() { b.g.stack.remove(0); }
    b.g.stack.push(item);
    let StackItem::Trigger { effect, controller, .. } = b.g.stack.iter().next()? else { return None };
    let (effect, controller) = (effect.as_ref().clone(), *controller);
    effect.target_filter_for_slot_in_mode(0, Some(0))?;
    let offered = b.g.enumerate_legal_targets_with_source(&effect, controller, Some(src));
    let run = |t: Target| {
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        for i in g.stack.iter_mut() { if let StackItem::Trigger { target, .. } = i { *target = Some(t.clone()); } }
        drain(&mut g).then(|| digest(&g, &b.seat, &[]))
    };
    let idle = run(Target::Permanent(CardId(9_999_999)))?;
    let out: Vec<String> = everything(&b.g).into_iter()
        .filter(|(t, _)| !offered.contains(t))
        .filter(|(t, _)| run(t.clone()).is_some_and(|d| d != idle))
        .map(|(_, name)| format!("acts on {name}")).collect();
    (!out.is_empty()).then_some(out)
}

/// A person names slot 0 and is asked for the rest: whatever the next prompt offers is taken, and
/// what it doesn't offer is refused (CR 601.2c).
pub fn next_slot(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let act = match ev { "self" => None, "act0" => Some(0), "act1" => Some(1), "act2" => Some(2), _ => return None };
    if act.is_none() && !(def.is_instant() || def.is_sorcery() || def.is_aura()) { return None; }
    let mut b = with(def, if act.is_none() { "etb" } else { ev });
    let me = b.me;
    b.g.add_card_to_exile(me, catalog::hill_giant());
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 8); }
    let effect = match act {
        Some(i) => b.g.battlefield_find(b.src)?.definition.activated_abilities.get(i)?.effect.clone(),
        None => def.effect.clone(),
    };
    let modes = match &effect { Effect::ChooseMode(m) => m.len(), _ => 0 };
    b.g.players[me].wants_ui = true;
    let mut out = vec![];
    for mode in (0..modes.max(1)).map(|m| (modes > 0).then_some(m)) {
        let one = match (&effect, mode) { (Effect::ChooseMode(all), Some(m)) => &all[m], _ => &effect };
        let first = b.g.auto_targets_for_effect_all_slots(one, me, None).0;
        for x in [None, Some(2)] {
            let mut g = b.g.clone();
            let action = match act {
                Some(i) => GameAction::ActivateAbility { card_id: b.src, ability_index: i, target: first.clone(), additional_targets: vec![], x_value: x, mode },
                None => GameAction::CastSpell { card_id: b.src, target: first.clone(), additional_targets: vec![], mode, x_value: x },
            };
            if g.perform_action(action).is_err() { continue; }
            // Down the prompts, first offer each time, every other tried on a copy.
            for depth in 1..5 {
                let Some(Decision::ChooseTarget { legal, .. }) = g.pending_decision.as_ref().map(|d| d.decision.clone()) else { break };
                for (t, name) in everything(&g) {
                    let mut h = g.clone();
                    let mut r = h.submit_decision(DecisionAnswer::Target(t.clone())).map(|_| ());
                    for _ in 0..4 {
                        let Some(Decision::ChooseTarget { legal, optional, .. }) = h.pending_decision.as_ref().map(|d| d.decision.clone()) else { break };
                        if r.is_err() { break; }
                        let a = match legal.first() { Some(t) if !optional => DecisionAnswer::Target(t.clone()), _ => DecisionAnswer::DeclineTarget };
                        r = h.submit_decision(a).map(|_| ());
                    }
                    let offered = legal.contains(&t);
                    if offered && let Err(e) = &r { out.push(format!("mode {mode:?} x {x:?} slot {depth} offered, refused: {name} {e:?}")); }
                    if !offered && r.is_ok() { out.push(format!("mode {mode:?} x {x:?} slot {depth} taken, not offered: {name}")); }
                }
                let Some(t) = legal.first() else { break };
                if g.submit_decision(DecisionAnswer::Target(t.clone())).is_err() { break; }
            }
        }
    }
    out.dedup();
    (!out.is_empty()).then_some(out)
}
