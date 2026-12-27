//! Pods: an ability that gives a card in the seat's graveyard a way back for the turn (Araumi's encore, Cursecloth
//! Wrappings' embalm, Confession Dial's escape). The grant alone changes no board, so no score took one. It is taken
//! when the bot's own next play, with the grant in place, is that card.
//!
//! Commander games only, so two-player play is unchanged.

use crate::card::CardId;
use crate::effect::Effect;
use crate::game::GameState;
use crate::game::types::{GameAction, Target, TurnStep};

use super::bot::{EvalWeights, main_phase_action_with, mana_upper_bound, settle_to_quiescence};

/// The cards asked about, dearest first.
const ASKED: usize = 3;

fn grants_a_way_back(e: &Effect) -> bool {
    matches!(
        e,
        Effect::GrantFlashbackThisTurn { .. }
            | Effect::GrantFlashbackWithCostThisTurn { .. }
            | Effect::GrantJumpStartThisTurn { .. }
            | Effect::GrantEscapeThisTurn { .. }
            | Effect::GrantEscapeWithCostThisTurn { .. }
            | Effect::GrantEmbalmThisTurn { .. }
            | Effect::GrantEncoreThisTurn { .. }
            | Effect::GrantHarmonizeThisTurn { .. }
    )
}

fn plays(action: &GameAction, id: CardId) -> bool {
    matches!(
        action,
        GameAction::ActivateAbility { card_id, .. }
        | GameAction::CastFlashback { card_id, .. }
        | GameAction::CastEscape { card_id, .. } if *card_id == id
    )
}

pub(super) fn pick_graveyard_grant(state: &GameState, seat: usize, scored: bool, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players[seat].commanders.is_empty()
        || !state.stack.is_empty()
        || !state.on_active_team(seat)
        || !matches!(state.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
    {
        return None;
    }
    let mut cards: Option<Vec<(u32, CardId)>> = None;
    for c in state.battlefield.iter().filter(|c| c.controller == seat) {
        for (i, ab) in c.definition.activated_abilities.iter().enumerate() {
            if !ab.effect.any_nested(&grants_a_way_back) || ab.tap_cost && c.tapped {
                continue;
            }
            let cards = cards.get_or_insert_with(|| {
                let have = mana_upper_bound(state, seat);
                let mut v: Vec<_> = state.players[seat]
                    .graveyard
                    .iter()
                    .filter(|c| !c.definition.is_land() && c.definition.cost.cmc() <= have)
                    .map(|c| (c.definition.cost.cmc(), c.id))
                    .collect();
                v.sort_by_key(|&(mv, id)| (std::cmp::Reverse(mv), id));
                v
            });
            let taken = cards.iter().map(|&(_, id)| (id, GameAction::ActivateAbility {
                card_id: c.id,
                ability_index: i,
                target: Some(Target::Permanent(id)),
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            })).filter_map(|(id, a)| Some((id, state.accept(a.clone())?, a))).take(ASKED).find(|(id, settled, a)| {
                settle_to_quiescence(state, a, Some(settled), w)
                    .is_some_and(|g| plays(&main_phase_action_with(&g, seat, scored, w).action, *id))
            });
            if let Some((_, _, action)) = taken {
                return Some(action);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    #[test]
    fn a_way_back_is_opened_for_a_card_worth_it() {
        for def in [catalog::araumi_of_the_dead_tide(), catalog::cursecloth_wrappings(), catalog::confession_dial()] {
            let name = def.name;
            let mut g = crate::game::multi_player_game(3);
            for s in 0..3 {
                g.seat_commanders(s, vec![catalog::kozilek_the_great_distortion()]);
                g.add_card_to_library(s, catalog::forest());
            }
            for _ in 0..8 {
                g.add_card_to_battlefield(0, catalog::plains());
            }
            let id = g.add_card_to_battlefield(0, def);
            g.clear_sickness(id);
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            let next = |g: &GameState| super::super::bot::Bot::next_action(&mut super::super::bot::HeuristicBot::new(), g, 0);
            for _ in 0..4 {
                g.add_card_to_graveyard(0, catalog::plains());
            }
            assert!(!matches!(next(&g), Some(GameAction::ActivateAbility { .. })), "{name} with nothing to bring back");
            let angel = g.add_card_to_graveyard(0, catalog::akroma_angel_of_wrath());
            let act = next(&g);
            let on_her = matches!(act, Some(GameAction::ActivateAbility { target: Some(Target::Permanent(t)), .. }) if t == angel);
            assert!(on_her, "{name}: {act:?}");
        }
    }
}
