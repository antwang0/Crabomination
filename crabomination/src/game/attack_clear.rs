//! Pods: what a seat taps or keeps from blocking as it attacks ("whenever this
//! attacks, tap target creature", "target creature can't block this turn") is
//! a creature of the player it attacks, one that could have blocked. Ranked as
//! any hostile pick, Goblin Heelcutter held back a third player's biggest body
//! while the attacked one's blocked it. The headless pick only; duels keep
//! theirs.

use super::GameState;
use super::types::TurnStep;
use crate::card::{CardId, Keyword};
use crate::effect::Effect;

/// Does `eff` clear a blocker for the turn?
fn clears_a_blocker(eff: &Effect) -> bool {
    eff.any_nested(&|e| matches!(e, Effect::Tap { .. } | Effect::GrantKeyword { keyword: Keyword::CantBlock, .. }))
}

impl GameState {
    /// The opponent `controller` attacks with the most creatures, blocks not
    /// yet declared, when `eff` clears one of theirs out of the way.
    pub(crate) fn attacked_seat_to_clear(&self, controller: usize, eff: &Effect) -> Option<usize> {
        if self.players.len() <= 2 || self.step != TurnStep::DeclareAttackers || self.attacking.is_empty() || !clears_a_blocker(eff) {
            return None;
        }
        let mut counts = vec![0usize; self.players.len()];
        for a in self.attacking.iter() {
            if self.battlefield_find(a.attacker).is_some_and(|c| c.controller == controller)
                && let Some(d) = self.defender_for(a.target)
                && self.players[d].is_alive()
            {
                counts[d] += 1;
            }
        }
        (0..counts.len()).filter(|&d| counts[d] > 0).max_by_key(|&d| (counts[d], std::cmp::Reverse(d)))
    }

    /// Whether `id` couldn't block anyway: tapped, or no creature.
    pub(crate) fn no_blocker(&self, id: CardId) -> bool {
        self.battlefield_find(id).is_none_or(|c| c.tapped || !self.computed_is_creature(c))
    }
}
