//! `meta_sweep`'s relation between a card that enters and one that enters as a copy of it (CR 707.5).

use super::*;
use crabomination::card::{EntersAsCopy, SelectionRequirement as R};

/// Nothing itself, and castable for what `def` is: it enters as a copy of the permanent of that name.
fn mimic(def: &CardDefinition) -> CardDefinition {
    CardDefinition {
        name: "Mimic",
        cost: def.cost.clone(),
        card_types: def.card_types.clone(),
        enters_as_copy: Some(EntersAsCopy { filter: R::HasName(def.name.into()), ..Default::default() }),
        ..Default::default()
    }
}

/// `ev` is how it enters: `self`, cast or played; `etb`, put onto the battlefield.
pub fn mimicked(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if def.enters_as_copy.is_some() || def.is_aura() || !def.is_permanent() { return None; }
    let run = |copy: bool| {
        let b = base();
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        let model = g.add_card_to_battlefield(b.me, def.clone());
        let src = g.add_card_to_hand(b.me, if copy { mimic(def) } else { def.clone() });
        if ev == "etb" { put(&mut g, b.me, src)?; }
        else if def.is_land() { g.perform_action(GameAction::PlayLand(src)).ok()?; }
        else {
            for c in crabomination::mana::Color::ALL { g.players[b.me].mana_pool.add(c, 8); }
            g.perform_action(GameAction::CastSpell { card_id: src, target: None, additional_targets: vec![], mode: None, x_value: Some(2) }).ok()?;
            for _ in 0..40 {
                if g.battlefield_find(src).is_some() || !g.stack.iter().any(|i| matches!(i, StackItem::Spell { card, .. } if card.id == src)) { break; }
                pass(&mut g)?;
            }
            for p in &mut g.players { p.mana_pool = Default::default(); }
        }
        g.remove_from_battlefield_to_exile(model);
        g.exile.retain(|c| c.id != model);
        g.check_state_based_actions();
        while let Some(i) = g.stack.iter().position(|i| matches!(i, StackItem::Trigger { source, .. } if *source == model)) { g.stack.remove(i); }
        let mut b = Board { g, me: b.me, src, seat: b.seat };
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[src]);
        out.push(portrait(&b.g, src));
        Some(out)
    };
    match (run(false), run(true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "card" } else { "copy" })]),
    }
}

/// A card returned transformed is one printed as its back that enters (CR 712.14).
pub fn homecoming(def: &CardDefinition) -> Option<Vec<String>> {
    if !def.is_transforming_dfc() { return None; }
    let mut back = def.back_face.as_deref()?.clone();
    if !back.is_permanent() || back.is_aura() { return None; }
    back.back_face = None;
    let run = |real: bool| {
        let b = base();
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        let src = if real { g.add_card_to_battlefield(b.me, def.clone()) } else { g.add_card_to_hand(b.me, back.clone()) };
        if real {
            let ctx = EffectContext { source: Some(src), ..EffectContext::for_spell(b.me, None, 0, 0) };
            let ev = g.resolve_effect(&Effect::ExileSelfReturnTransformed, &ctx).ok()?;
            g.dispatch_triggers_for_events(&ev);
        } else {
            put(&mut g, b.me, src)?;
        }
        g.check_state_based_actions();
        // What the front hears of its own leaving is its own.
        if real { g.stack.retain(|i| !matches!(i, StackItem::Trigger { effect, .. } if def.triggered_abilities.iter().any(|t| t.effect == **effect))); }
        if !drain(&mut g) { return None; }
        let mut out = digest(&g, &b.seat, &[src]);
        out.push(portrait(&g, src));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// A back, an Adventure, an Omen or a right half, cast as itself, does what a card printed as it alone does (CR 712.8b, 715.3b).
pub fn faced(def: &CardDefinition) -> Option<Vec<String>> {
    type Play = fn(CardId, Option<Target>, Vec<Target>) -> GameAction;
    let half = |name: &'static str, cost: &crabomination::mana::ManaCost, types: &[crabomination::card::CardType], effect: &Effect| CardDefinition {
        name,
        cost: cost.clone(),
        card_types: types.to_vec(),
        effect: effect.clone(),
        ..Default::default()
    };
    let mut faces: Vec<(CardDefinition, Play)> = vec![];
    if let Some(back) = def.back_face.as_deref().filter(|b| !def.is_transforming_dfc() && !b.is_aura()) {
        faces.push(if back.is_land() {
            (back.clone(), |c, _, _| GameAction::PlayLandBack(c))
        } else {
            (back.clone(), |card_id, target, additional_targets| GameAction::CastSpellBack { card_id, target, additional_targets, mode: None, x_value: Some(2) })
        });
    }
    if let Some(a) = &def.adventure {
        faces.push((half(a.name, &a.cost, &a.card_types, &a.effect), |card_id, target, additional_targets| GameAction::CastAdventure { card_id, target, additional_targets, mode: None, x_value: Some(2) }));
    }
    if let Some(a) = &def.omen {
        faces.push((half(a.name, &a.cost, &a.card_types, &a.effect), |card_id, target, additional_targets| GameAction::CastOmen { card_id, target, additional_targets, mode: None, x_value: Some(2) }));
    }
    if let Some(s) = def.split.as_ref().filter(|s| !s.aftermath) {
        faces.push((half(def.name, &s.right.cost, &s.right.card_types, &s.right.effect), |card_id, target, additional_targets| GameAction::CastSplitRight { card_id, target, additional_targets, mode: None, x_value: Some(2) }));
    }
    let mut rows = vec![];
    for (face, play) in faces {
        let run = |whole: bool| {
            let b = base();
            let mut g = b.g.clone();
            g.decider = Box::new(Yes);
            let src = g.add_card_to_hand(b.me, if whole { def.clone() } else { face.clone() });
            for c in crabomination::mana::Color::ALL { g.players[b.me].mana_pool.add(c, 8); }
            let (first, rest) = g.auto_targets_for_effect_all_slots(&face.effect, b.me, None);
            let own: Play = if face.is_land() {
                |c, _, _| GameAction::PlayLand(c)
            } else {
                |card_id, target, additional_targets| GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: Some(2) }
            };
            let play = if whole { play } else { own };
            let mut probe = g.clone();
            let aimed = first.is_none() || probe.perform_action(play(src, first.clone(), rest.clone())).is_ok();
            g.perform_action(if aimed { play(src, first, rest) } else { play(src, None, vec![]) }).ok()?;
            if !drain(&mut g) { return None; }
            let mut out = digest(&g, &b.seat, &[src]);
            if face.is_permanent() { out.push(portrait(&g, src)); }
            Some(out)
        };
        match (run(false), run(true)) {
            (Some(a), Some(b)) => rows.extend(diff(a, b).into_iter().flatten()),
            (None, None) => {}
            (a, _) => rows.push(format!("{}: only {}", face.name, if a.is_some() { "alone" } else { "on the card" })),
        }
    }
    (!rows.is_empty()).then_some(rows)
}
