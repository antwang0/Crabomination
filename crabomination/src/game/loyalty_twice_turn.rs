//! Urza Assembles the Titans III — "You may activate the loyalty abilities of
//! planeswalkers you control twice this turn rather than only once" (CR 606.3
//! override). A player-level grant, stored as the turn it was made
//! (`Player::loyalty_twice_turn`), so a planeswalker that enters later in the
//! turn is covered too; read by `loyalty_twice_each_turn_for`.

use super::GameState;

impl GameState {
    /// CR 606.3 — how many loyalty abilities `card`'s controller may activate of it this turn.
    pub fn loyalty_uses_allowed(&self, card: &crate::card::CardInstance) -> u32 {
        let p = card.controller;
        let twice = card.definition.loyalty_twice_each_turn
            || card.loyalty_twice_this_turn
            || self.loyalty_twice_each_turn_for(p);
        let more: u32 = self.turn.more_loyalty_uses.iter().filter(|m| m.0 == card.id).map(|m| u32::from(m.1)).sum();
        // The Chain Veil's extra uses are each planeswalker's, on top of the cap.
        1 + u32::from(twice) + more + self.players[p].extra_loyalty_activations
    }

    pub(crate) fn grant_loyalty_twice_this_turn(&mut self, seat: usize) {
        let turn = self.turn_number;
        if let Some(p) = self.players.get_mut(seat) {
            p.loyalty_twice_turn = Some(turn);
        }
    }

    pub(crate) fn loyalty_twice_granted_this_turn(&self, seat: usize) -> bool {
        self.players.get(seat).is_some_and(|p| p.loyalty_twice_turn == Some(self.turn_number))
    }
}
