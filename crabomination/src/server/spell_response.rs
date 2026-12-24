//! Responses to a spell on the stack that neither counter nor buff it, and so
//! no other picker reaches: copying the bot's own spell from the graveyard
//! (Increasing Vengeance's flashback, Cooperate's aftermath), and punishing an
//! opponent's big spell with damage to its controller (Refuse, Parallectric
//! Feedback). Mystic Intellect's census left all three uncast in 1,000 pods.
//! Also the idle-main fallback for a card-neutral retrieval (Runic
//! Repetition): `eval_material` prices it at zero, so it only goes when
//! nothing else would.

use crate::card::{CardId, CardInstance, CardType};
use crate::effect::{Effect, PlayerRef, Selector};
use crate::game::GameState;
use crate::game::types::{GameAction, StackItem, Target};

/// Pods: a spree instant (CR 702.172) cast with the one mode `wants` names, aimed at
/// `spell_id` (Return the Favor copies or redirects; no picker read a spree's modes
/// as an answer, and 120 decks held it).
pub(super) fn spree_answer(
    state: &GameState,
    c: &CardInstance,
    spell_id: CardId,
    wants: fn(&Effect) -> bool,
) -> Option<GameAction> {
    let Effect::Spree { modes } = &c.definition.effect else { return None };
    let i = modes.iter().position(|m| wants(&m.effect)).filter(|_| state.commander_game())?;
    Some(GameAction::CastSpellSpree {
        card_id: c.id,
        spree_modes: vec![i as u8],
        target: Some(Target::Permanent(spell_id)),
        additional_targets: vec![],
        x_value: None,
    })
}

/// A copy effect once its target is a spell: "copy target instant spell, sorcery
/// spell, activated ability, or triggered ability".
pub(super) fn copies_if_a_spell(e: &Effect) -> bool {
    e.copies_target_spell() || matches!(e, Effect::If { then, .. } if then.copies_target_spell())
}

/// Graveyard casts that copy `spell_id`: flashback instants and aftermath
/// instant halves whose effect copies a target spell. `copies` is the bot's
/// shape test, so a new copy shape needs teaching in one place.
pub(super) fn graveyard_copy_casts(
    state: &GameState,
    seat: usize,
    spell_id: crate::card::CardId,
    copies: fn(&Effect) -> bool,
) -> Option<GameAction> {
    let target = Some(Target::Permanent(spell_id));
    state.players[seat].graveyard.iter().find_map(|c| {
        let def = &c.definition;
        let action = if def.has_flashback_ability() && def.is_instant() && copies(&def.effect) {
            GameAction::CastFlashback { card_id: c.id, target: target.clone(), additional_targets: vec![], mode: None, x_value: None }
        } else if let Some(split) = def.split.as_deref()
            && split.aftermath
            && split.right.card_types.contains(&CardType::Instant)
            && copies(&split.right.effect)
        {
            GameAction::CastAftermath { card_id: c.id, target: target.clone(), additional_targets: vec![], mode: None, x_value: None }
        } else {
            return None;
        };
        state.would_accept(action.clone()).then_some(action)
    })
}

/// Activated abilities on `seat`'s permanents that copy `spell_id` — Stella
/// Lee's "{T}: copy target instant or sorcery spell you control" once three
/// spells are cast, which a 183-deck census never saw activated. No
/// sacrifice of the source and no discard: a copy isn't worth a card.
pub(super) fn ability_copy_activations(
    state: &GameState,
    seat: usize,
    spell_id: crate::card::CardId,
    copies: fn(&Effect) -> bool,
) -> Option<GameAction> {
    state.battlefield.iter().filter(|c| c.controller == seat).find_map(|c| {
        c.definition.activated_abilities.iter().enumerate().find_map(|(i, ab)| {
            if ab.sac_cost || ab.sac_other_filter.is_some() || ab.discard_cost.is_some() || !copies(&ab.effect) {
                return None;
            }
            let action = GameAction::ActivateAbility {
                card_id: c.id,
                ability_index: i,
                target: Some(Target::Permanent(spell_id)),
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            state.would_accept(action.clone()).then_some(action)
        })
    })
}

/// True when the effect deals damage to its target spell's controller.
fn punishes_target_spell(eff: &Effect) -> bool {
    matches!(eff, Effect::DealDamage { to: Selector::Player(PlayerRef::ControllerOf(inner)), .. }
        if matches!(**inner, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. }))
}

/// An opponent's spell of mana value 4 or more on top of the stack: hit its
/// controller for that much with a punishing instant from hand.
pub(super) fn pick_punish_response(state: &GameState, seat: usize) -> Option<GameAction> {
    let Some(StackItem::Spell { card, caster, .. }) = state.stack.last() else { return None };
    if *caster == seat || card.definition.cost.cmc() < 4 || state.same_team(seat, *caster) {
        return None;
    }
    let spell_id = card.id;
    state.players[seat]
        .hand
        .iter()
        .filter(|c| c.definition.is_instant() && punishes_target_spell(&c.definition.effect))
        .map(|c| GameAction::CastSpell {
            card_id: c.id,
            target: Some(Target::Permanent(spell_id)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .find(|a| state.would_accept(a.clone()))
}

/// An opponent's noncreature spell of mana value 4 or more on top of the
/// stack: take it with an exchange instant (Sudden Substitution, CR 701.12a),
/// giving up our least valuable creature — never a commander — for it. The
/// census left the card uncast in 1,500 pods: no picker built the two slots.
pub(super) fn pick_substitution_response(state: &GameState, seat: usize, w: &super::bot::EvalWeights) -> Option<GameAction> {
    let Some(StackItem::Spell { card, caster, .. }) = state.stack.last() else { return None };
    if *caster == seat
        || card.definition.is_creature()
        || card.definition.cost.cmc() < 4
        || state.same_team(seat, *caster)
    {
        return None;
    }
    let spell_id = card.id;
    let swaps = |c: &&crate::card::CardInstance| {
        c.definition.is_instant() && matches!(c.definition.effect, Effect::ExchangeSpellAndCreatureControl { .. })
    };
    if !state.players[seat].hand.iter().any(|c| swaps(&c)) {
        return None;
    }
    let fodder = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && c.definition.is_creature() && !state.is_commander_instance(c))
        .min_by_key(|c| {
            let cp = state.computed_permanent(c.id);
            (cp.as_ref().map_or(0, |p| p.power.saturating_add(p.toughness)), c.definition.cost.cmc(), c.id)
        })?
        .id;
    state.players[seat]
        .hand
        .iter()
        .filter(swaps)
        .map(|c| GameAction::CastSpell {
            card_id: c.id,
            target: Some(Target::Permanent(spell_id)),
            additional_targets: vec![Target::Permanent(fodder)],
            mode: None,
            x_value: None,
        })
        .find_map(|a| {
            // Only when owning the resolved spell beats letting it resolve (a
            // stolen Wrath still sweeps our side).
            let mut left = state.clone();
            left.resolve_top_of_stack().ok()?;
            let mut taken = state.accept(a.clone())?;
            taken.resolve_top_of_stack().ok()?;
            taken.resolve_top_of_stack().ok()?;
            (super::bot::eval_material(&taken, seat, w) > super::bot::eval_material(&left, seat, w)).then_some(a)
        })
}

/// With nothing better to do in its own main phase, cast a spell whose whole
/// effect returns a card from a graveyard or exile to hand, at the
/// auto-picked target. One card for one card reads as no gain to the
/// evaluator, so no scored path cast Runic Repetition.
pub(super) fn pick_idle_retrieval(state: &GameState, seat: usize) -> Option<GameAction> {
    use crate::effect::ZoneDest;
    let retrieves = |eff: &Effect| {
        matches!(eff, Effect::Move { what: Selector::TargetFiltered { filter, .. }, to: ZoneDest::Hand(_) }
            if filter.mentions_offboard_zone())
    };
    state.players[seat].hand.iter().filter(|c| retrieves(&c.definition.effect)).find_map(|c| {
        let target = state.auto_target_for_effect(&c.definition.effect, seat)?;
        let a = GameAction::CastSpell {
            card_id: c.id,
            target: Some(target),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        state.would_accept(a.clone()).then_some(a)
    })
}
