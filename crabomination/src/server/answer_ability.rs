//! Pods: what a permanent already in play can do about removal on top of the stack aimed at one of ours: counter it
//! (Siren Stormtamer), turn it on itself (Spellskite), take its target out of the way (Aetherling), or be paid for with the creature that is lost anyway (High Market,
//! Sakura-Tribe Elder). A `--card-census` of 60 four-seat groups never saw one of them.
//!
//! Commander games only, so two-player play is unchanged.

use crate::card::{CardId, CardInstance};
use crate::effect::{ActivatedAbility, Effect, Selector, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameAction, StackItem, Target};

use super::bot::{EvalWeights, evaluate_action_outcome, pass_baseline};

/// What losing `c` costs its seat, near enough to choose between two.
fn worth(state: &GameState, c: &CardInstance) -> u32 {
    let base = if c.is_token { 0 } else { c.definition.cost.cmc() + 1 };
    base + u32::from(state.is_commander(c.id)) * 3
}

fn counters(e: &Effect) -> bool {
    matches!(
        e,
        Effect::CounterSpell { .. }
            | Effect::CounterAbility { .. }
            | Effect::CounterSpellOrAbility { .. }
            | Effect::CounterUnlessPaid { .. }
    )
}

/// Takes its source, or its target, out of the way and back (Aetherling, Abuelo) or home to its owner (Blinking Spirit);
/// whether it is a target.
fn escapes(e: &Effect) -> Option<bool> {
    let what = match e {
        Effect::ExileReturnToOwnerNextEndStep { what, .. }
        | Effect::ExileAndReturnToOwner { what }
        | Effect::ExileAndReturnUnderYourControl { what }
        | Effect::PhaseOut { what, .. }
        | Effect::Move { what, to: ZoneDest::Hand(_) } => what,
        Effect::Seq(v) => return v.first().and_then(escapes),
        _ => return None,
    };
    match what {
        Selector::This => Some(false),
        Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } => Some(true),
        _ => None,
    }
}

/// Paid for by giving up one creature or permanent: another's, or its own.
fn eats_one(ab: &ActivatedAbility) -> bool {
    ab.sac_cost != matches!(&ab.sac_other_filter, Some((_, 1)))
        && !crate::game::actions::is_mana_ability(&ab.effect)
        && ab.life_cost == 0
        && ab.discard_cost.is_none()
}

pub(super) fn pick_answer_ability(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players[seat].commanders.is_empty() {
        return None;
    }
    let victim = state.stack_victim(seat)?;
    let answered = match state.stack.last()? {
        StackItem::Spell { card, .. } => card.id,
        StackItem::Trigger { ability_id, source, .. } if *ability_id == 0 => *source,
        StackItem::Trigger { ability_id, .. } => CardId(*ability_id),
    };
    let at_stake = worth(state, state.battlefield_find(victim)?);
    let mine = || state.battlefield.iter().filter(|c| c.controller == seat);
    let abilities = || mine().flat_map(|c| c.definition.activated_abilities.iter().enumerate().map(move |(i, ab)| (c, i, ab)));
    let action = |c: &CardInstance, ability_index: usize, target: Option<Target>| GameAction::ActivateAbility {
        card_id: c.id,
        ability_index,
        target,
        additional_targets: Vec::new(),
        x_value: None,
        mode: None,
    };
    for (c, i, ab) in abilities() {
        let gives_up_itself = ab.sac_cost || matches!(ab.effect, Effect::RedirectSpellTargetToSelf { .. });
        let answers = counters(&ab.effect) || matches!(ab.effect, Effect::RedirectSpellTargetToSelf { .. });
        if !answers || c.id == victim || gives_up_itself && worth(state, c) >= at_stake {
            continue;
        }
        let act = action(c, i, Some(Target::Permanent(answered)));
        if state.would_accept(act.clone()) {
            return Some(act);
        }
    }
    // Out of its way. A token bounced is a token lost.
    let token = state.battlefield_find(victim).is_some_and(|c| c.is_token);
    for (c, i, ab) in abilities() {
        let Some(aimed) = escapes(&ab.effect) else { continue };
        if token && !matches!(ab.effect, Effect::PhaseOut { .. })
            || !aimed && c.id != victim
            || ab.sac_cost
            || ab.sac_other_filter.is_some()
            || ab.life_cost > 0
        {
            continue;
        }
        let act = action(c, i, aimed.then_some(Target::Permanent(victim)));
        if state.would_accept(act.clone()) {
            return Some(act);
        }
    }
    // Lost either way: it pays for something first, unless that something hurts.
    let mut base: Option<Option<i32>> = None;
    abilities().find_map(|(c, i, ab)| {
        if !eats_one(ab) || ab.sac_cost && c.id != victim {
            return None;
        }
        let target = if ab.effect.requires_target() {
            Some(state.auto_target_for_effect(&ab.effect, seat)?)
        } else {
            None
        };
        let act = action(c, i, target);
        let paid = state.accept(act.clone())?;
        if paid.battlefield_find(victim).is_some() {
            return None;
        }
        let base = (*base.get_or_insert_with(|| pass_baseline(state, seat, w)))?;
        evaluate_action_outcome(state, seat, &act, Some(&paid), w).filter(|&ev| ev >= base).map(|_| act)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDefinition;
    use crate::game::types::TurnStep;
    use crate::mana::Color;

    /// Seat 1 aims a Murder at seat 0's Craw Wurm; what seat 0 does with `helper` in play, and what it does it to.
    fn answer(helper: CardDefinition) -> (Option<GameAction>, CardId, GameState) {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        let id = g.add_card_to_battlefield(0, helper);
        g.clear_sickness(id);
        g.add_card_to_battlefield(0, crate::catalog::memnite());
        let wurm = g.add_card_to_battlefield(0, crate::catalog::craw_wurm());
        g.add_card_to_library(0, crate::catalog::forest());
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.players[0].mana_pool.add(Color::White, 5);
        let murder = g.add_card_to_hand(1, crate::catalog::murder());
        g.players[1].mana_pool.add(Color::Black, 3);
        g.priority.player_with_priority = 1;
        let cast = GameAction::CastSpell {
            card_id: murder, target: Some(Target::Permanent(wurm)), additional_targets: vec![], mode: None, x_value: None,
        };
        g.perform_action(cast).expect("Murder");
        g.priority.player_with_priority = 0;
        let act = super::super::bot::Bot::next_action(&mut super::super::bot::HeuristicBot::new(), &g, 0);
        if let Some(a) = &act {
            g.perform_action(a.clone()).expect("legal");
            crate::game::drain_stack(&mut g);
        }
        (act, wurm, g)
    }

    #[test]
    fn removal_is_countered_or_turned_aside() {
        for helper in [crate::catalog::siren_stormtamer(), crate::catalog::spellskite()] {
            let name = helper.name;
            let (act, wurm, g) = answer(helper);
            assert!(matches!(act, Some(GameAction::ActivateAbility { .. })), "{name}: {act:?}");
            assert!(g.battlefield_find(wurm).is_some(), "{name}");
        }
    }

    /// CR 608.2b: with its target gone, Murder does nothing.
    #[test]
    fn a_target_steps_out_of_the_way() {
        let (act, wurm, g) = answer(crate::catalog::aegis_automaton());
        assert!(matches!(act, Some(GameAction::ActivateAbility { .. })), "{act:?}");
        assert!(g.players[0].hand.iter().any(|c| c.id == wurm));
    }

    /// CR 701.21a: the creature Murder is about to take is the one fed to High Market, not the Memnite.
    #[test]
    fn a_doomed_creature_pays_for_a_sacrifice_outlet() {
        let (act, wurm, g) = answer(crate::catalog::high_market());
        assert!(matches!(act, Some(GameAction::ActivateAbility { .. })), "{act:?}");
        assert!(g.battlefield_find(wurm).is_none());
        assert_eq!((g.players[0].life, g.battlefield.iter().filter(|c| c.controller == 0).count()), (21, 2));
    }
}
