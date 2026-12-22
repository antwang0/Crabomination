//! "Each player gains control of all [permanents] they own" — Brooding
//! Saurian (nontoken permanents), Alicia Masters (creatures).

use crate::card::SelectionRequirement;
use crate::game::GameState;

impl GameState {
    /// `Effect::OwnersGainControlOfNontokens`.
    pub(super) fn owners_gain_control_of_nontokens(&mut self) {
        self.owners_gain_control_of(&SelectionRequirement::IsToken.negate(), None);
    }

    /// `Effect::OwnersGainControlOf`: every stolen permanent matching `filter`
    /// goes home, layered over the steals below it (CR 613.7), so one ending
    /// can't hand the permanent back and a Control Magic stays outranked. `perspective` is the seat
    /// "you" names in `filter` (Herald of Leshrac's "each land they own that
    /// you control"); `None` reads it from each owner's.
    pub(super) fn owners_gain_control_of(&mut self, filter: &SelectionRequirement, perspective: Option<usize>) {
        let stolen: Vec<(crate::card::CardId, usize)> = self
            .battlefield
            .iter()
            .filter(|c| c.controller != c.owner && self.evaluate_requirement_on_card(filter, c, perspective.unwrap_or(c.owner)))
            .map(|c| (c.id, c.owner))
            .collect();
        for (id, owner) in stolen {
            self.layer_control(id, owner, None);
        }
    }
}
