//! `meta_sweep`'s relations for spells cast midway, objects that lost some of their targets, and one source used twice.

use super::*;
use crabomination::card::{Keyword, Zone};

/// The optional costs `midcast` pays: what the question calls it, and the cast out of the hand.
fn extras(def: &CardDefinition, card_id: CardId) -> Vec<(&'static str, GameAction)> {
    use GameAction as A;
    let (mode, x_value) = (None, None);
    let mut out = vec![];
    if def.has_offspring().is_some() {
        out.push(("Offspring", A::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode, x_value }));
    } else if def.has_kicker().is_some() || def.kicker_action_cost.is_some() {
        out.push(("Kicked", A::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode, x_value }));
    }
    if def.has_multikicker().is_some() {
        out.push(("× 2", A::CastSpellMultikicked { card_id, times: 2, target: None, additional_targets: vec![], mode, x_value }));
    }
    if def.has_buyback().is_some() {
        out.push(("Buyback", A::CastSpellBuyback { card_id, target: None, additional_targets: vec![], mode, x_value }));
    }
    if def.has_entwine().is_some() {
        out.push(("Entwine", A::CastSpellEntwine { card_id, target: None, additional_targets: vec![], mode, x_value }));
    }
    if def.keywords.iter().any(|k| matches!(k, Keyword::Squad(_))) {
        out.push(("× 2", A::CastSpellSquad { card_id, times: 2, target: None, additional_targets: vec![], mode, x_value }));
    }
    if def.replicate_cost().is_some() {
        out.push(("× 2", A::CastSpellReplicate { card_id, times: 2, target: None, additional_targets: vec![], mode, x_value }));
    }
    out
}

/// Kicked (bought back, entwined ..) as an effect resolves, out of the hand and for its cost, a spell does what it does kicked by
/// its owner (CR 118.8). Each question is answered as `answer` does, the optional cost by its name.
pub fn midcast(def: &CardDefinition) -> Option<Vec<String>> {
    let count = extras(def, CardId(0)).len();
    for i in 0..count {
        let run = |midway: bool| {
            let mut b = with(def, "etb");
            let p = &mut b.g.players[b.me];
            (p.wants_ui, p.manual_mana) = (true, true);
            for c in crabomination::mana::Color::ALL { p.mana_pool.add(c, 8); }
            let (says, mut action) = extras(def, b.src).swap_remove(i);
            if !midway {
                // The very targets the other was given; `None` where it stopped.
                let mut aims = AIMS.take().into_iter();
                if let Some(slot) = action.target_slot() { *slot = aims.next(); }
                for t in aims { action.add_target(t); }
                if let Err(e) = b.g.perform_action(action) { return Some(vec![format!("refused {e:?}")]); }
                if !drain(&mut b.g) { return None; }
            } else {
                let cast = Effect::CastWithoutPayingImmediate {
                    what: Selector::ExactObjects(vec![b.src]),
                    source_zone: Zone::Hand,
                    exile_after: false,
                    copy: false,
                    reduce_generic: 0,
                    pay_own_cost: true,
                };
                let rock = b.g.battlefield.iter().find(|c| c.controller == b.me && c.definition.name == "Sol Ring")?.id;
                b.g.push_stack(TriggerPush::new(rock, b.me, cast).build());
                let offered = false;
                let (mut offered, mut noted) = (offered, false);
                for _ in 0..200 {
                    // What it is aimed at midway, it is aimed at from the hand.
                    if let Some(StackItem::Spell { target, additional_targets, .. }) = b.g.stack.last().filter(|_| !noted) {
                        noted = true;
                        AIMS.set(target.iter().chain(additional_targets).cloned().collect());
                    }
                    if let Some(Decision::ChooseOption { options, .. }) = b.g.pending_decision.as_ref().map(|p| &p.decision)
                        && !offered
                        && options.iter().any(|o| o == "No additional cost")
                    {
                        offered = true;
                        let at = options.iter().position(|o| o.contains(says))?;
                        b.g.submit_decision(DecisionAnswer::Amount(at as u32)).ok()?;
                        continue;
                    }
                    if let Some(d) = &b.g.pending_decision {
                        // One answer at a time: the next question may be that one.
                        let _ = d;
                        one_answer(&mut b.g)?;
                        continue;
                    }
                    if b.g.stack.is_empty() { break; }
                    b.g.perform_action(GameAction::PassPriority).ok()?;
                }
                if !offered { return Some(vec!["not offered".into()]); }
            }
            Some(digest(&b.g, &b.seat, &[]))
        };
        REFUSED.set(None);
        AIMS.with_borrow_mut(Vec::clear);
        let midway = run(true);
        let cast = run(false);
        AIMS.with_borrow_mut(Vec::clear);
        match (cast, midway) {
            (Some(a), Some(b)) => {
                // The other way of choosing a target names another of the like: the totals are held to.
                if totals(&a) != totals(&b) { return diff(a, b); }
            }
            (None, None) => {}
            (a, _) => return Some(vec![format!("only {}: {:?}", if a.is_some() { "cast" } else { "midway" }, REFUSED.take())]),
        }
    }
    None
}

/// The targets of the one object of the source's on the stack, if they are two or more permanents.
fn named(b: &Board) -> Option<Vec<CardId>> {
    let mut out = None;
    for it in b.g.stack.iter() {
        let (src, target, more) = match it {
            StackItem::Trigger { source, target, additional_targets, .. } => (*source, target, additional_targets),
            StackItem::Spell { card, target, additional_targets, .. } => (card.id, target, additional_targets),
        };
        if src != b.src { continue; }
        let ids: Vec<CardId> = target.iter().chain(more).filter_map(|t| match t { Target::Permanent(id) if *id != b.src && b.g.battlefield_find(*id).is_some() => Some(*id), _ => None }).collect();
        if out.is_some() { return None; }
        out = Some(ids);
    }
    out.filter(|ids| ids.len() > 1 && (1..ids.len()).all(|i| !ids[..i].contains(&ids[i])))
}

/// An object with one of its targets gone does to the others what it would have (CR 608.2b).
pub fn halved(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    let ids = named(&b)?;
    let mut whole = b.g.clone();
    whole.decider = Box::new(Yes);
    if !drain(&mut whole) { return None; }
    for gone in &ids {
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        bounce(&mut g, *gone);
        if !drain(&mut g) { return Some(vec!["stuck".into()]); }
        for left in ids.iter().filter(|i| *i != gone) {
            let (a, c) = (portrait(&whole, *left), portrait(&g, *left));
            if a != c { return Some(vec![format!("-{a}"), format!("+{c}")]); }
        }
    }
    None
}

/// One source's ability activated twice in a row at the same targets, before either resolves, does what it does once and then again.
pub fn stacked(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let index: usize = ev.strip_prefix("act")?.parse().ok()?;
    let run = |held: bool| {
        let mut b = with(def, ev);
        let effect = b.g.battlefield_find(b.src)?.definition.activated_abilities.get(index)?.effect.clone();
        let (target, additional_targets) = b.g.auto_targets_for_effect_all_slots(&effect, b.me, None);
        for _ in 0..2 {
            for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
            let act = GameAction::ActivateAbility { card_id: b.src, ability_index: index, target: target.clone(), additional_targets: additional_targets.clone(), x_value: Some(2), mode: None };
            b.g.perform_action(act).ok()?;
            if !held && !drain(&mut b.g) { return None; }
        }
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[]);
        out.push(portrait(&b.g, b.src));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}
