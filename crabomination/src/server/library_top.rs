//! CR 401.6 — "you may cast [spells] from the top of your library" (Melek,
//! Izzet Paragon; Thundermane Dragon; Mystic Forge; Courser of Kruphix's
//! lands). The bot's cast and land enumerators read the hand, so no seat
//! ever played off the top: a 183-deck `--card-census --a dflt` never saw
//! Melek's or Thundermane Dragon's "cast from your library" trigger fire.
//! A pod bot now plays the top card when its permission covers it and the
//! turn is otherwise idle. Commander games only.

use crate::game::GameState;
use crate::game::types::GameAction;

/// A land drop or cast of `seat`'s playable library top, if one is accepted.
pub(super) fn pick_library_top(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.players[seat].commanders.is_empty() || !state.stack.is_empty() {
        return None;
    }
    // Sen Triplets — a land, then a spell, out of an opponent's hand.
    for &q in &state.players[seat].may_play_hand_of {
        let Some(owner) = state.players.get(q) else { continue };
        let mut cards: Vec<_> = owner.hand.iter().collect();
        cards.sort_by_key(|c| !c.definition.is_land());
        for c in cards {
            let action = if c.definition.is_land() {
                if !super::bot::land_drop_fits_board(state, seat) {
                    continue;
                }
                GameAction::PlayLand(c.id)
            } else {
                let (target, additional_targets) =
                    state.auto_targets_for_effect_all_slots(&c.definition.effect, seat, None);
                GameAction::CastSpell { card_id: c.id, target, additional_targets, mode: None, x_value: None }
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    // Xanathar — an opponent's top card this turn comes first; the seat's
    // own permission is checked after.
    let foreign = state.players[seat]
        .may_play_library_top_of
        .iter()
        .filter_map(|&q| state.players.get(q)?.library.first())
        .find(|c| state.foreign_library_top_seat(seat, c.id).is_some());
    let top = match foreign {
        Some(c) => c,
        None => {
            let top = state.players[seat].library.first()?;
            if !state.library_top_playable(seat, top.id) {
                return None;
            }
            top
        }
    };
    let action = if top.definition.is_land() {
        if !super::bot::land_drop_fits_board(state, seat) {
            return None;
        }
        GameAction::PlayLand(top.id)
    } else {
        let (target, additional_targets) = state.auto_targets_for_effect_all_slots(&top.definition.effect, seat, None);
        GameAction::CastSpell { card_id: top.id, target, additional_targets, mode: None, x_value: None }
    };
    state.would_accept(action.clone()).then_some(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::TurnStep;
    use crate::mana::Color;

    /// Thundermane Dragon: a big creature on top is cast in a pod, a small
    /// one (outside the permission) is not, nor anything without commanders.
    #[test]
    fn thundermane_dragon_casts_the_top_creature_in_a_pod() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, crate::catalog::thundermane_dragon());
        let bear = g.add_card_to_library(0, crate::catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Green, 8);
        let cmd = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmd);
        assert_eq!(pick_library_top(&g, 0), None, "power 2: not covered");
        g.players[0].library.retain(|c| c.id != bear);
        let wurm = g.add_card_to_library(0, crate::catalog::craw_wurm());
        assert!(matches!(pick_library_top(&g, 0), Some(GameAction::CastSpell { card_id, .. }) if card_id == wurm));
        g.players[0].commanders.clear();
        assert_eq!(pick_library_top(&g, 0), None, "no commander: not a pod");
    }

    /// Sen Triplets: a pod bot plays the opponent's land, then casts from
    /// that hand, while the permission lasts.
    #[test]
    fn sen_triplets_bot_plays_from_the_opponents_hand() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let cmd = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmd);
        let bear = g.add_card_to_hand(1, crate::catalog::grizzly_bears());
        let land = g.add_card_to_hand(1, crate::catalog::forest());
        g.players[0].mana_pool.add(Color::Green, 2);
        assert!(!matches!(pick_library_top(&g, 0), Some(GameAction::PlayLand(_))), "no permission yet");
        g.players[0].may_play_hand_of.push(1);
        assert_eq!(pick_library_top(&g, 0), Some(GameAction::PlayLand(land)));
        g.players[0].lands_played_this_turn = 1;
        assert!(matches!(pick_library_top(&g, 0), Some(GameAction::CastSpell { card_id, .. }) if card_id == bear));
    }
}
