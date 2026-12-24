//! A Commander deck plays its cards' printed text, not the duel pools' frozen
//! definitions (`catalog::commander_text`).

use super::GameState;
use std::sync::Arc;

impl GameState {
    /// Correct what `seat` brought to the game, wherever it waits. Runs as its
    /// commanders are seated, before anything is drawn or cast.
    pub(crate) fn seat_commander_texts(&mut self, seat: usize) {
        let pl = &mut *self.players[seat];
        for c in pl.library.iter_mut().chain(pl.hand.iter_mut()).chain(pl.sideboard.iter_mut()) {
            if let Some(def) = crate::catalog::commander_text(&c.definition) {
                c.set_definition(Arc::new(def));
            }
        }
    }
}
