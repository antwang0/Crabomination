//! When to roll the planar die (CR 901.9).

use crate::card::Keyword;
use crate::game::types::TurnStep;
use crate::game::{GameAction, GameState};

/// Rolls bought a turn, at most: the third costs {3}.
const PAID_ROLLS: u32 = 3;

fn can_roll(state: &GameState, seat: usize) -> bool {
    state.stack.is_empty() && !state.players[seat].planar_deck.is_empty() && !state.face_up_planes().is_empty()
}

/// The turn's free roll, before any mana is spent.
pub(super) fn pick_free_roll(state: &GameState, seat: usize) -> Option<GameAction> {
    (state.players[seat].planar_die_rolls_this_turn == 0 && can_roll(state, seat)).then_some(GameAction::RollPlanarDie)
}

/// With nothing left to cast after combat, idle mana buys more: chaos is the
/// roller's, and the next plane is as good as this one. What an instant in
/// hand wants on their turn is kept.
pub(super) fn pick_paid_roll(state: &GameState, seat: usize) -> Option<GameAction> {
    let me = &state.players[seat];
    let cost = me.planar_die_rolls_this_turn;
    if state.step != TurnStep::PostCombatMain || !(1..=PAID_ROLLS).contains(&cost) || !can_roll(state, seat) {
        return None;
    }
    let held = me
        .hand
        .iter()
        .filter(|c| c.definition.is_instant() || c.definition.keywords.contains(&Keyword::Flash))
        .map(|c| c.definition.cost.cmc())
        .min()
        .unwrap_or(0);
    let action = GameAction::RollPlanarDie;
    (super::bot::mana_upper_bound(state, seat) >= cost + held && state.would_accept(action.clone())).then_some(action)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(lands: usize) -> GameState {
        let mut g = crate::game::multi_player_game(2);
        g.seat_planar_deck(0, vec![crate::catalog::krosa(), crate::catalog::naya()]);
        g.set_starting_plane(0);
        for _ in 0..lands {
            let id = g.add_card_to_battlefield(0, crate::catalog::island());
            g.clear_sickness(id);
        }
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        g
    }

    /// CR 901.9: free, then {1}, {2}, {3} out of idle mana.
    #[test]
    fn idle_mana_buys_rolls() {
        let mut g = game(3);
        assert!(pick_free_roll(&g, 0).is_some() && pick_paid_roll(&g, 0).is_none());
        g.players[0].planar_die_rolls_this_turn = 1;
        assert!(pick_free_roll(&g, 0).is_none() && pick_paid_roll(&g, 0).is_some());
        g.players[0].planar_die_rolls_this_turn = 4;
        assert!(pick_paid_roll(&g, 0).is_none());
        // A Counterspell keeps its two.
        g.add_card_to_hand(0, crate::catalog::counterspell());
        g.players[0].planar_die_rolls_this_turn = 1;
        assert!(pick_paid_roll(&g, 0).is_some());
        g.players[0].planar_die_rolls_this_turn = 2;
        assert!(pick_paid_roll(&g, 0).is_none());
    }
}
