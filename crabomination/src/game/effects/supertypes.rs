//! CR 205.4 — effects that add or remove a supertype for a duration (layer 4).

use crate::card::{CardId, CardInstance, Supertype};
use crate::effect::Duration;
use crate::game::GameState;
use crate::game::layers::{AffectedPermanents, ContinuousEffect, Layer, Modification};

impl GameState {
    /// CR 205.4 — has `c` the supertype as it is now, not as printed?
    pub(crate) fn has_supertype_now(&self, c: &CardInstance, st: Supertype) -> bool {
        self.computed_permanent(c.id)
            .map_or_else(|| c.definition.supertypes.contains(&st), |cp| cp.supertypes().contains(&st))
    }

    /// CR 205.4g — the same for snow (Glittering Frost's land).
    pub(crate) fn is_snow_here(&self, c: &CardInstance) -> bool {
        self.has_supertype_now(c, Supertype::Snow)
    }

    /// Whether anything in play gives or takes a supertype.
    pub(crate) fn supertype_change_in_scope(&self) -> bool {
        use crate::effect::StaticEffect as SE;
        self.players.iter().any(|p| p.ring_temptations >= 1)
            || self
                .continuous_effects
                .iter()
                .any(|e| matches!(e.modification, Modification::AddSupertype(_) | Modification::RemoveSupertype(_)))
            || self.battlefield.iter().any(|c| {
                self.live_statics(c).iter().any(|sa| {
                    matches!(
                        sa.effect,
                        SE::AllNonlandPermanentsAreLegendary
                            | SE::AttachedHasSupertype(_)
                            | SE::PermanentsWithCounterHaveSupertype { .. }
                    )
                })
            })
    }

    /// CR 205.4 — is `c` legendary as it is now (Leyline of Singularity, the
    /// Ring-bearer), not as printed.
    pub(crate) fn is_legendary_here(&self, c: &CardInstance) -> bool {
        self.has_supertype_now(c, Supertype::Legendary)
    }

    /// `Effect::BecomeLegendary` — each of `ids` is legendary for `duration`
    /// (Cacophony Unleashed's "becomes a legendary 6/6 … until end of turn").
    pub(super) fn become_legendary(&mut self, ids: &[CardId], source: CardId, duration: Duration, controller: usize) {
        self.change_supertype(ids, source, Supertype::Legendary, true, duration, controller);
    }

    /// `Effect::ChangeSupertype` — each of `ids` gains or loses `supertype`
    /// for `duration` (Thermal Flux's snow toggle).
    pub(super) fn change_supertype(
        &mut self,
        ids: &[CardId],
        source: CardId,
        supertype: Supertype,
        gain: bool,
        duration: Duration,
        controller: usize,
    ) {
        let duration = self.effect_duration_for(duration, controller);
        let modification =
            if gain { Modification::AddSupertype(supertype) } else { Modification::RemoveSupertype(supertype) };
        for &cid in ids {
            let timestamp = self.next_timestamp();
            self.add_continuous_effect(ContinuousEffect {
                timestamp,
                source,
                affected: AffectedPermanents::just(cid),
                layer: Layer::L4Type,
                sublayer: None,
                duration: duration.clone(),
                modification: modification.clone(),
            });
        }
    }
}
