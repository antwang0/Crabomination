//! CR 107.3f / 118.3 — the most mana a seat could spend on one cost asked for as
//! something resolves ("you may pay {X}", join forces, assist): what it can
//! really pay, found by paying it on a clone.
//!
//! The asks counted a source as one mana, so a Sol Ring or a Gaea's Cradle was
//! worth one to "you may pay {X}", and "{X} of a colour" was offered off lands
//! that don't make it: a bot answered with the offer and the payment failed
//! (2026-12-24). Where [`GameState::weighs_mana_sources`]; a duel's bots keep the
//! count their nets were trained on.

use super::GameState;
use crate::mana::ManaCost;

impl GameState {
    /// The largest `n` up to `cap` for which `seat` could pay `cost(n)`, which
    /// must not get cheaper as `n` grows. 0 when not even one is.
    pub(crate) fn most_payable(&self, seat: usize, cap: u32, cost: impl Fn(u32) -> ManaCost) -> u32 {
        let pays = |n: u32| self.could_pay_cost(seat, &cost(n));
        let (mut lo, mut step) = (0, 1);
        while lo < cap && pays((lo + step).min(cap)) {
            lo = (lo + step).min(cap);
            step = step.saturating_mul(2);
        }
        if lo == cap {
            return cap;
        }
        // `lo` can be paid (or is 0), `hi` can't.
        let mut hi = (lo + step).min(cap);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if pays(mid) { lo = mid } else { hi = mid }
        }
        lo
    }

    /// The most generic mana `seat` could pay, up to `cap`.
    pub(crate) fn most_payable_generic(&self, seat: usize, cap: u32) -> u32 {
        self.most_payable(seat, cap, |n| crate::mana::cost(&[crate::mana::generic(n)]))
    }
}

/// Past anything a table makes; a loop's unbounded mana is offered this much.
pub(crate) const MOST_ASKED: u32 = 1 << 12;
