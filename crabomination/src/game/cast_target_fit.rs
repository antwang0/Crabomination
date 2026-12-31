//! CR 601.2c — a chosen target must fit the spell's own words. The hand
//! pipeline and the alternative-cost cast check each slot's filter themselves;
//! the other cast paths (flashback, foretold, plotted, retrace, escape,
//! harmonize, a split card's right half, aftermath, the command zone, a may-play
//! permission) asked only for shroud, hexproof and protection, so Return
//! ("exile target card from a graveyard") took a permanent. One gate for them
//! all, before the action pays or moves anything.

use super::cast_cost::Aims;
use super::{GameError, GameState};
use crate::effect::Effect;
use super::required_target::has_mode_choice;
use crate::game::types::{GameAction, Target};

/// CR 115.3 / 601.2c — whether one instance of "target" in `effect` names the
/// same object twice. `chosen` is a multi-mode cast's modes (Blessed
/// Alliance's "untap up to two target creatures"), empty for any other spell.
pub(crate) fn names_a_target_twice(
    effect: &crate::effect::Effect,
    target: Option<&Target>,
    additional: &[Target],
    mode: Option<usize>,
    chosen: &[u8],
) -> bool {
    if additional.is_empty() {
        return false;
    }
    let repeats = |from: usize, n: usize| {
        let named = |skip: usize| target.into_iter().chain(additional).take(from + n).skip(skip);
        named(from).enumerate().any(|(i, t)| {
            !crate::game::target_hole::is_hole(t) && named(from + i + 1).any(|u| u == t)
        })
    };
    if super::spree_targets::is_cast_modal(effect) {
        return super::spree_targets::distinct_slot_ranges(effect, chosen).any(|(from, n)| repeats(from, n));
    }
    effect.distinct_target_range(mode).is_some_and(|(first, n)| repeats(first.into(), n.into()))
}

impl GameState {
    /// CR 601.2c — is `aims` as many targets as `effect` asks for, one a player where it says so?
    pub(crate) fn miscounted_targets(
        &self,
        effect: &Effect,
        aims: Aims<'_>,
        mode: Option<usize>,
        x_value: Option<u32>,
        kicked: bool,
        chosen: &[u8],
    ) -> Option<GameError> {
        let named = aims.iter().count();
        let x = x_value.unwrap_or(0);
        // "N target …" (Aether Gale's six), and every required slot of a multi-slot spell (Prey Upon's second creature): a
        // cast that stops short of a declared slot can be missing one. A lone required slot 0 is checked where it binds.
        if effect.min_targets_in_mode(mode).is_some_and(|m| m >= 2 && named < usize::from(m))
            || u8::try_from(named).is_ok_and(|n| {
                n >= 1
                    && effect.target_filter_for_slot_in_mode_kicked(n, mode, kicked).is_some()
                    && effect.required_target_slots(mode, x, kicked).is_some_and(|r| n < r)
            })
        {
            return Some(GameError::InvalidTarget);
        }
        // "X target …" (`TargetsExactlyX`: Curse of the Swine) and "destroy X target …" (By Force; Heliod's Intervention's
        // first mode), whose every slot carries the filter.
        let destroy_x = |e: &Effect| matches!(e, Effect::DestroyTargets { .. } | Effect::DestroyTargetsPolymorph { .. });
        let exactly_x = match effect {
            Effect::TargetsExactlyX { .. } => true,
            // The one targeting step beside an untargeted rider (Glimpse the Sun God, Dregs of Sorrow).
            Effect::Seq(v) => {
                let mut aimed = v.iter().filter(|e| e.requires_target());
                matches!((aimed.next(), aimed.next()), (Some(Effect::TargetsExactlyX { .. }), None))
            }
            Effect::ChooseMode(modes) => mode
                .and_then(|m| modes.get(m))
                .is_some_and(|e| destroy_x(e) || matches!(e, Effect::TargetsExactlyX { .. })),
            e => destroy_x(e),
        };
        if exactly_x && named != x as usize {
            return Some(GameError::InvalidTarget);
        }
        // "For each opponent, … target X that player controls" (Tempted by the Oriq): one of each controller's. A
        // multi-mode cast checks each chosen mode's own slots; any other spell, every slot.
        let groups = super::spree_targets::per_controller_slot_ranges(effect, chosen).unwrap_or_else(|| {
            let all: std::ops::Range<usize> = 0..usize::MAX;
            if effect.per_opponent_targets(mode) { Vec::from([all]) } else { Vec::new() }
        });
        for range in groups {
            let mut seen: Vec<usize> = Vec::new();
            for t in aims.iter().skip(range.start).take(range.end.saturating_sub(range.start)) {
                let Some(k) = self.target_controller_key(t) else { continue };
                if seen.contains(&k) {
                    return Some(GameError::DuplicateTarget);
                }
                seen.push(k);
            }
        }
        None
    }

    /// CR 702.33c — "one target, then another for each time it was kicked": a cast from outside the hand pipeline is
    /// unkicked, and names one. CR 119.4 — "pay X life" names no more than there is.
    pub(crate) fn trim_zone_cast(&self, action: &mut GameAction) -> Result<(), GameError> {
        use super::lent_cast::lent_kind;
        if !action.is_cast() || lent_kind(action).is_some() || matches!(action, GameAction::CastSpell { .. }) {
            return Ok(());
        }
        let Some(card) = action.cast_card_id().and_then(|id| self.find_card_anywhere(id)) else { return Ok(()) };
        if card.definition.additional_cost_pay_x_life
            && !self.cost_life_payable(self.priority.player_with_priority, action.x_announced().unwrap_or(0))
        {
            return Err(GameError::InsufficientLife);
        }
        if !action.targets().1.is_empty() && card.definition.effect.targets_one_plus_kicks() {
            let first = action.targets().0.cloned();
            action.clear_targets();
            if let Some(slot) = action.target_slot() {
                *slot = first;
            }
        }
        Ok(())
    }

    /// [`Self::miscounted_targets`] for a cast from outside the hand pipeline: its own prompts are over, and a mode not
    /// named yet has no count.
    pub(crate) fn targets_counted(&self, effect: &Effect, aims: Aims<'_>, mode: Option<usize>, x: Option<u32>) -> Result<(), GameError> {
        if mode.is_none() && has_mode_choice(effect) || super::spree_targets::is_cast_modal(effect) || aims.iter().next().is_none() {
            return Ok(());
        }
        self.miscounted_targets(effect, aims, mode, x, false, &[]).map_or(Ok(()), Err)
    }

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
        let right_half = matches!(action, A::CastSplitRight { .. } | A::CastAftermath { .. });
        // CR 115.1 — a spell that names no target has none, as from the hand.
        if !right_half && self.find_card_anywhere(id).is_some_and(super::required_target::spell_has_no_target_slot) {
            return true;
        }
        let Some(def) = self.find_card_anywhere(id).map(|c| c.definition.arc()) else { return false };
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
