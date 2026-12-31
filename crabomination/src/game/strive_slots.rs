//! CR 601.2f / 734.1 — a spell that costs more for each target beyond the
//! first (strive, CR 207.2c; Fireball). The "choose an additional target"
//! prompt must not offer a slot the caster can't pay for: picking one rewound
//! the whole cast (a `--a uniform` seat re-cast Launch the Fleet 643 times).

use super::GameState;
use super::types::{GameAction, Target};

impl GameState {
    /// Whether `cast` with `extra` appended to its targets is still payable. Only asked for a per-extra-target-cost spell; the
    /// probe declines any further slot, the same reading `accept_on` gives a bot.
    pub(crate) fn surcharged_slot_affordable(&self, cast: &GameAction, extra: Target) -> bool {
        let mut with = cast.clone();
        with.add_target(extra);
        Self::would_accept_on(self, with)
    }
}
