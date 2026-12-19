//! CR 614.13 — token copies that compound: a token copier (Ocelot Pride, Chief
//! Magistrate of Mercadia) and populate's pick, beside the static doublers `token_copy_is_runaway_doubler`
//! already weighs. The engine default and the bot's pick share these.

use super::GameState;
use crate::card::{CardId, CardInstance};
use crate::effect::{Effect, Selector};

impl GameState {
    /// A trigger that copies each token its controller controls — Ocelot
    /// Pride's "that entered this turn", Chief Magistrate of Mercadia's every
    /// creature token: a doubler in trigger form, one doubling a copy.
    pub fn copies_own_tokens(c: &CardInstance) -> bool {
        use crate::card::SelectionRequirement as R;
        fn tokens(r: &R) -> bool {
            match r {
                R::IsToken => true,
                R::And(a, b) => tokens(a) || tokens(b),
                _ => false,
            }
        }
        c.definition.triggered_abilities.iter().any(|t| {
            t.effect.any_nested(&|e| {
                matches!(e, Effect::ForEach { selector: Selector::EachPermanent(r), body }
                    if tokens(r) && matches!(**body, Effect::CreateTokenCopyOf { source: Selector::TriggerSource, .. }))
            })
        })
    }

    /// `c` multiplies its controller's tokens: a static doubler or a token
    /// copier. A host copier (Helm of the Host, Endless Evil) skips such a
    /// host — Helm on Chief Magistrate made 263 of them (4 seats 32064 game 689).
    pub fn multiplies_tokens(c: &CardInstance) -> bool {
        Self::token_multiplier_weight(c) > 0 || Self::copies_own_tokens(c)
    }

    /// A token copy of token copier `c` for `seat`: each of the `k` copies the
    /// new copies with the rest, so the next turn holds at least
    /// `k + made * 2^k` — Extravagant Replication on Ocelot Pride made 423
    /// (7 seats 32063 game 385).
    pub(super) fn token_copier_copy_runs_away(&self, seat: usize, c: &CardInstance) -> bool {
        if !Self::copies_own_tokens(c) {
            return false;
        }
        let k = self.battlefield.iter().filter(|o| o.controller == seat && Self::copies_own_tokens(o)).count() as u32;
        let made = self.scaled_token_count(seat, 1, false);
        let after = k.saturating_add(made.saturating_mul(1u32.checked_shl(k).unwrap_or(u32::MAX)));
        self.token_doubling_equivalents(seat).saturating_add(after) >= crate::recommend::TOKEN_DOUBLER_CEILING
    }

    /// Populate (CR 701.36) copying token `id` for `p` runs away: a doubler
    /// past the ceiling (Elda's Exalted Sunborn under Growing Ranks: 766, seed
    /// 99300254), a populating token with a ceiling's worth out (Nesting
    /// Dovehawk: seed 922560), or a token copier.
    pub(crate) fn populate_copy_runs_away(&self, p: usize, id: CardId) -> bool {
        let Some(c) = self.battlefield_find(id) else { return false };
        let w = Self::token_multiplier_weight(c);
        if w > 0 {
            let made = self.scaled_token_count(p, 1, true);
            return self.token_doubling_equivalents(p).saturating_add(made.saturating_mul(w))
                >= crate::recommend::TOKEN_DOUBLER_CEILING;
        }
        let populates = c.definition.triggered_abilities.iter().any(|t| t.effect.any_nested(&|e| matches!(e, Effect::Populate { .. })));
        (populates
            && self.battlefield.iter().filter(|o| o.controller == p && o.definition.name == c.definition.name).count()
                >= crate::recommend::TOKEN_DOUBLER_CEILING as usize)
            || self.token_copier_copy_runs_away(p, c)
    }
}
