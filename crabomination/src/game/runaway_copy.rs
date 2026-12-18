//! CR 614.13 — token copies that compound: an end-step copier (Ocelot Pride),
//! beside the static doublers `token_copy_is_runaway_doubler` already weighs.

use super::GameState;
use crate::card::CardInstance;
use crate::effect::{Effect, Selector};

impl GameState {
    /// A trigger that copies each token its controller's that entered this
    /// turn (Ocelot Pride with the city's blessing): one doubling a copy.
    pub fn copies_entered_tokens(c: &CardInstance) -> bool {
        use crate::card::SelectionRequirement as R;
        fn entered(r: &R) -> bool {
            match r {
                R::EnteredThisTurn => true,
                R::And(a, b) => entered(a) || entered(b),
                _ => false,
            }
        }
        c.definition.triggered_abilities.iter().any(|t| {
            t.effect.any_nested(&|e| {
                matches!(e, Effect::ForEach { selector: Selector::EachPermanent(r), body }
                    if entered(r) && matches!(**body, Effect::CreateTokenCopyOf { source: Selector::TriggerSource, .. }))
            })
        })
    }

    /// A token copy of end-step copier `c` for `seat`: each of the `k` copies
    /// this turn's new copies with the rest, so the next turn holds
    /// `k + made * 2^k` — Extravagant Replication on Ocelot Pride made 423
    /// (7 seats 32063 game 385).
    pub(super) fn entered_copier_copy_runs_away(&self, seat: usize, c: &CardInstance) -> bool {
        if !Self::copies_entered_tokens(c) {
            return false;
        }
        let k = self.battlefield.iter().filter(|o| o.controller == seat && Self::copies_entered_tokens(o)).count() as u32;
        let made = self.scaled_token_count(seat, 1, false);
        let after = k.saturating_add(made.saturating_mul(1u32.checked_shl(k).unwrap_or(u32::MAX)));
        self.token_doubling_equivalents(seat).saturating_add(after) >= crate::recommend::TOKEN_DOUBLER_CEILING
    }
}
