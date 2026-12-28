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

/// `ev` is how it enters: `self`, cast or played; `etb`, put onto the battlefield. Any other comes after that.
pub fn mimicked(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if def.enters_as_copy.is_some() || def.is_aura() || !def.is_permanent() { return None; }
    let run = |copy: bool| {
        let b = base();
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        let model = g.add_card_to_battlefield(b.me, def.clone());
        let src = g.add_card_to_hand(b.me, if copy { mimic(def) } else { def.clone() });
        if ev != "self" { put(&mut g, b.me, src)?; }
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
        if !matches!(ev, "etb" | "self") {
            b.g.battlefield_find(src)?;
            b.g.clear_sickness(src);
            let _ = after(&mut b, ev);
            if !drain(&mut b.g) { return None; }
        }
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

/// What the permanent does about an arrival it does whichever way the thing came: cast, put there, or made as a token that copies it.
/// "Cast", "token" and "nontoken" differ rightly.
pub fn doorway(def: &CardDefinition) -> Option<Vec<String>> {
    let entrants: [(&str, Card); 5] = [
        ("creature", catalog::craw_wurm),
        ("artifact", catalog::triskelion),
        ("land", catalog::plains),
        ("walker", catalog::ajani_goldmane),
        ("enchantment", catalog::parallax_wave),
    ];
    let mut rows = vec![];
    for seat in 0..2 {
        for (what, entrant) in entrants {
            let run = |path: &str| {
                let mut b = with(def, "upkeep");
                let who = b.seat[seat];
                b.g.check_state_based_actions();
                if !drain(&mut b.g) { return None; }
                b.g.battlefield_find(b.src)?;
                let g = &mut b.g;
                (g.active_player_idx, g.priority.player_with_priority) = (who, who);
                let id = match path {
                    "token" => {
                        let model = g.add_card_to_battlefield(who, entrant());
                        let known: Vec<CardId> = g.battlefield.iter().map(|c| c.id).collect();
                        let mint = crabomination::effect::shortcut::token_copy_of(crabomination::effect::PlayerRef::You, crabomination::effect::Value::ONE, Selector::ExactObjects(vec![model]));
                        let e = g.resolve_effect(&mint, &EffectContext::for_spell(who, None, 0, 0)).ok()?;
                        g.dispatch_triggers_for_events(&e);
                        // No event: what hears a permanent leave hears nothing.
                        g.battlefield.retain(|c| c.id != model);
                        g.check_state_based_actions();
                        g.battlefield.iter().find(|c| !known.contains(&c.id) && c.is_token && c.definition.name == entrant().name)?.id
                    }
                    "put" => {
                        let c = g.add_card_to_hand(who, entrant());
                        arrive(g, who, c)?;
                        c
                    }
                    _ => {
                        let c = g.add_card_to_hand(who, entrant());
                        if what == "land" { g.perform_action(GameAction::PlayLand(c)).ok()?; }
                        else {
                            for m in crabomination::mana::Color::ALL { g.players[who].mana_pool.add(m, 8); }
                            g.perform_action(GameAction::CastSpell { card_id: c, target: None, additional_targets: vec![], mode: None, x_value: None }).ok()?;
                        }
                        c
                    }
                };
                if !drain(g) { return None; }
                for p in &mut g.players { p.mana_pool = Default::default(); }
                let mut out = digest(g, &b.seat, &[id]);
                out.push(portrait(g, id));
                Some(out)
            };
            let put = run("put");
            for path in ["cast", "token"] {
                let d = match (put.clone(), run(path)) {
                    (Some(a), Some(b)) => diff(a, b),
                    (None, None) => None,
                    (a, _) => Some(vec![format!("only {}", if a.is_some() { "put" } else { path })]),
                };
                if let Some(d) = d { rows.push(format!("p{seat} {what} put/{path}: {}", d.join(" "))); }
            }
        }
    }
    (!rows.is_empty()).then_some(rows)
}

/// Damage a creature deals is heard and replaced alike in combat and out of it, unless "combat" is said (CR 120.2). The creature is
/// the card itself (`attack`), or a Bears beside it (`damage`); either way it attacked, and the second time it dealt its damage by an effect.
pub fn struck(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |combat: bool| {
        let mut b = with(def, "upkeep");
        let foe = b.seat[1];
        b.g.battlefield.retain(|c| c.definition.name != "Bonesplitter");
        let g = &mut b.g;
        let who = if ev == "attack" { b.src } else { g.battlefield.iter().find(|c| c.controller == b.me && c.definition.name == "Grizzly Bears")?.id };
        if def.is_creature() || ev == "damage" { g.battlefield_find(who)?; }
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: who, target: AttackTarget::Player(foe) }])).ok()?;
        if !drain(g) { return None; }
        if !combat {
            let amount = g.computed_permanent(who)?.power.max(0);
            upon(g, b.me, who, Effect::RemoveFromCombat { what: Selector::Target(0) });
            let hit = Effect::DealDamage { to: Selector::Target(0), amount: crabomination::effect::Value::Const(amount) };
            let ctx = EffectContext { source: Some(who), ..EffectContext::for_spell(b.me, Some(Target::Player(foe)), 0, 0) };
            let evs = g.resolve_effect(&hit, &ctx).ok()?;
            g.dispatch_triggers_for_events(&evs);
            if !drain(g) { return None; }
        }
        for _ in 0..40 { if g.step == TurnStep::PostCombatMain { break; } pass(g)?; }
        if !drain(g) { return None; }
        let mut out = digest(g, &b.seat, &[b.src]);
        out.push(portrait(g, b.src));
        Some(out)
    };
    diff(run(true)?, run(false)?)
}

/// A creature another permanent gives the card's abilities ("creatures you control have ..") does with them what one printed with
/// them does (CR 604.3a, 113.1a); `baked`: given them by an effect that has resolved; `armed`: by an Aura or Equipment on it.
pub fn conferred(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    use crabomination::card::{CardType, StaticAbility, StaticEffect};
    use crabomination::effect::Duration;
    if !def.is_creature() || def.triggered_abilities.is_empty() && def.activated_abilities.is_empty() { return None; }
    let bearer = |printed: bool| CardDefinition {
        name: "Bearer",
        card_types: vec![CardType::Creature],
        cost: def.cost.clone(),
        subtypes: def.subtypes.clone(),
        color_indicator: def.printed_colors(),
        power: 2,
        toughness: 2,
        triggered_abilities: if printed { def.triggered_abilities.clone() } else { vec![] },
        activated_abilities: if printed { def.activated_abilities.clone() } else { vec![] },
        ..Default::default()
    };
    let run = |printed: bool| {
        let mut b = with(&bearer(printed), ev);
        let what = || Selector::EachPermanent(R::HasName("Bearer".into()));
        let give = |effect| StaticAbility { description: "", effect };
        let mut lender = CardDefinition { name: "Lender", card_types: vec![CardType::Enchantment], ..Default::default() };
        if !printed && how == "conferred" {
            lender.static_abilities = def.triggered_abilities.iter()
                .map(|t| give(StaticEffect::GrantTriggeredAbility { filter: R::HasName("Bearer".into()), ability: Box::new(t.clone()) }))
                .chain(def.activated_abilities.iter().map(|a| give(StaticEffect::GrantActivatedAbility { applies_to: what(), ability: a.clone(), condition: None })))
                .collect();
        }
        if how == "armed" {
            lender.card_types = vec![CardType::Artifact];
            lender.subtypes.artifact_subtypes = vec![crabomination::card::ArtifactSubtype::Equipment];
            if !printed {
                lender.equipped_bonus = Some(crabomination::card::EquipBonus {
                    triggered_abilities: def.triggered_abilities.clone(),
                    activated_abilities: def.activated_abilities.clone(),
                    ..Default::default()
                });
            }
        }
        let lender = b.g.add_card_to_battlefield(b.me, lender);
        if how == "armed" { b.g.battlefield_find_mut(lender)?.attached_to = Some(b.src); }
        if !printed && how == "baked" {
            let ctx = EffectContext::for_spell(b.me, Some(Target::Permanent(b.src)), 0, 0);
            for t in &def.triggered_abilities {
                b.g.resolve_effect(&Effect::GrantTriggeredAbility { what: Selector::Target(0), trigger: Box::new(t.clone()), duration: Duration::Permanent }, &ctx).ok()?;
            }
            for a in &def.activated_abilities {
                b.g.resolve_effect(&Effect::GainActivatedAbility { what: Selector::Target(0), ability: Box::new(a.clone()), duration: Duration::Permanent }, &ctx).ok()?;
            }
        }
        let done = if ev.starts_with("act") {
            let i = ev.as_bytes()[3] as usize - b'0' as usize;
            for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 8); }
            let eff = def.activated_abilities.get(i)?.effect.clone();
            let (target, additional_targets) = b.g.auto_targets_for_effect_all_slots(&eff, b.me, None);
            b.g.perform_action(GameAction::ActivateAbility { card_id: b.src, ability_index: i, target, additional_targets, x_value: Some(2), mode: None }).is_ok()
        } else {
            after(&mut b, ev).is_some()
        };
        if !drain(&mut b.g) { return Some(vec!["stuck".into()]); }
        let mut out = digest(&b.g, &b.seat, &[]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(true)?, run(false)?)
}

/// An emblem's triggered ability does what an enchantment's does (CR 114.4); `spelled`: so does one a spell sets up for the turn
/// (CR 603.7a). Those that speak of themselves can't be asked.
pub fn emblemed(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    use crabomination::card::{CardType, EventScope};
    use crabomination::effect::PlayerRef;
    let ts: Vec<_> = def.triggered_abilities.iter()
        .filter(|t| !matches!(t.event.scope, EventScope::SelfSource | EventScope::EnchantedBySource | EventScope::AnotherOfYours | EventScope::FromYourGraveyard | EventScope::FromYourGraveyardAnyPlayer))
        // (Variants are capitalized; `per_damage_source` is a field.)
        .filter(|t| !format!("{t:?}").split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "This" || w.contains("Source") && w != "TriggerSource"))
        .cloned().collect();
    if ts.is_empty() { return None; }
    if std::env::var_os("DBG").is_some() { eprintln!("{}: {} asked", def.name, ts.len()); }
    let run = |printed: bool| {
        let blank = CardDefinition { name: "Watcher", card_types: vec![CardType::Enchantment], ..Default::default() };
        let mut b = with(&if printed { CardDefinition { triggered_abilities: ts.clone(), ..blank.clone() } } else { blank }, "upkeep");
        if !printed {
            let e = if how == "emblemed" {
                Effect::CreateEmblem { who: PlayerRef::You, name: "Watcher".into(), triggered: ts.clone(), statics: vec![] }
            } else {
                Effect::TriggersThisTurn { triggered: ts.clone() }
            };
            b.g.resolve_effect(&e, &EffectContext { source: Some(b.src), ..EffectContext::for_spell(b.me, None, 0, 0) }).ok()?;
        }
        let _ = fire(&mut b, ev)?;
        if !drain(&mut b.g) { return Some(vec!["stuck".into()]); }
        Some(digest(&b.g, &b.seat, &[]))
    };
    match (run(true), run(false)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "printed" } else { "the emblem" })]),
    }
}
