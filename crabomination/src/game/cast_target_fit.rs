//! CR 601.2c — a chosen target must fit the spell's own words. The hand
//! pipeline and the alternative-cost cast check each slot's filter themselves;
//! the other cast paths (flashback, foretold, plotted, retrace, escape,
//! harmonize, a split card's right half, aftermath, the command zone, a may-play
//! permission) asked only for shroud, hexproof and protection, so Return
//! ("exile target card from a graveyard") took a permanent. One gate for them
//! all, before the action pays or moves anything.

use super::GameState;
use super::required_target::has_mode_choice;
use crate::game::types::{GameAction, Target};

/// CR 115.3 / 601.2c — whether one instance of "target" in `effect` names the
/// same object twice.
pub(crate) fn names_a_target_twice(
    effect: &crate::effect::Effect,
    target: Option<&Target>,
    additional: &[Target],
    mode: Option<usize>,
) -> bool {
    if additional.is_empty() {
        return false;
    }
    let Some((first, n)) = effect.distinct_target_range(mode) else { return false };
    let named = |from: usize| target.into_iter().chain(additional).take(usize::from(first) + usize::from(n)).skip(from);
    named(usize::from(first)).enumerate().any(|(i, t)| {
        !crate::game::target_hole::is_hole(t) && named(usize::from(first) + i + 1).any(|u| u == t)
    })
}

impl GameState {
    /// Whether `action`, a cast from outside the hand pipeline, names a target
    /// its spell can't have. A mode chosen later is judged on resolution.
    pub(crate) fn zone_cast_target_misfit(&mut self, action: &GameAction) -> bool {
        use GameAction as A;
        let (id, target, extra, mode, x) = match action {
            A::CastForetold { card_id, target, additional_targets, mode, x_value }
            | A::CastPlotted { card_id, target, additional_targets, mode, x_value }
            | A::CastFlashback { card_id, target, additional_targets, mode, x_value }
            | A::CastFlashbackTap { card_id, target, additional_targets, mode, x_value, .. }
            | A::CastHarmonize { card_id, target, additional_targets, mode, x_value, .. }
            | A::CastRetrace { card_id, target, additional_targets, mode, x_value, .. }
            | A::CastEscape { card_id, target, additional_targets, mode, x_value, .. }
            | A::CastSplitRight { card_id, target, additional_targets, mode, x_value }
            | A::CastAftermath { card_id, target, additional_targets, mode, x_value }
            | A::CastFromZoneWithoutPaying { card_id, target, additional_targets, mode, x_value }
            | A::CastFromCommandZone { card_id, target, additional_targets, mode, x_value, .. } => {
                (*card_id, target, additional_targets, *mode, *x_value)
            }
            _ => return false,
        };
        if target.is_none() && extra.is_empty() {
            return false;
        }
        let Some(def) = self.find_card_anywhere(id).map(|c| c.definition.arc()) else { return false };
        let right_half = matches!(action, A::CastSplitRight { .. } | A::CastAftermath { .. });
        let effect = match def.has_split() {
            Some(s) if right_half => &s.right.effect,
            _ => &def.effect,
        };
        if mode.is_none() && has_mode_choice(effect) || super::spree_targets::is_cast_modal(effect) {
            return false;
        }
        let p = self.priority.player_with_priority;
        self.half_targets_violate(effect, target.as_ref(), extra, mode, x, p, id)
    }
}
