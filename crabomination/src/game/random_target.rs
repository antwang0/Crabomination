//! "Target creature an opponent controls chosen at random" (CR 115.1): the
//! target is drawn as the ability goes on the stack, each legal one as likely
//! as the next, and nobody chooses it (Scab-Clan Giant's rulings).

use super::GameState;
use super::types::Target;
use crate::card::{CardId, SelectionRequirement as R};
use crate::effect::Effect;

fn drawn(filter: &R) -> bool {
    match filter {
        R::TargetChosenAtRandom => true,
        R::And(a, b) => drawn(a) || drawn(b),
        _ => false,
    }
}

impl GameState {
    /// Does `effect`'s first target slot say "chosen at random"?
    pub(crate) fn targets_at_random(effect: &Effect) -> bool {
        effect.primary_target_filter().is_some_and(drawn)
    }

    /// The draw itself; `None` with nothing legal to draw from.
    pub(crate) fn draw_random_target(&self, effect: &Effect, controller: usize, source: CardId) -> Option<Target> {
        use rand::seq::IndexedRandom;
        self.enumerate_legal_targets_with_source(effect, controller, Some(source))
            .into_iter()
            .filter(|t| !self.ability_target_has_protection(t, source))
            .collect::<Vec<_>>()
            .choose(&mut self.rng.draw())
            .cloned()
    }
}
