//! CR 601.2c / 700.2 — the target slots of a multi-mode cast
//! (`GameAction::CastSpellSpree` on a Spree / Tiered / `ChooseModesCast` /
//! `ChooseModesByPoints` spell). Each chosen target-bearing mode takes the
//! next slots in printed order, as resolution binds them. A mode-agnostic
//! lookup collapsed every mode's slot 0 onto mode 0's filter (Dromoka's
//! Command's player target was checked as "instant or sorcery spell").

use crate::card::SelectionRequirement;
use crate::effect::Effect;

/// Mode `i`'s effect of a cast-time multi-mode spell; `None` for any other
/// effect (or an out-of-range index).
pub(crate) fn cast_mode(effect: &Effect, i: u8) -> Option<&Effect> {
    match effect {
        Effect::Spree { modes } | Effect::Tiered { modes } => modes.get(i as usize).map(|m| &m.effect),
        Effect::ChooseModesCast { modes, .. } | Effect::ChooseModesByPoints { modes, .. } => modes.get(i as usize),
        _ => None,
    }
}

/// CR 702.42a — an entwined spell: every mode in order, each on targets of its own.
pub(crate) fn entwined(effect: &Effect) -> Effect {
    match effect {
        Effect::ChooseMode(modes) | Effect::ChooseModesCast { modes, .. } => Effect::SlotGroups(modes.clone()),
        other => other.clone(),
    }
}

pub(crate) fn is_cast_modal(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Spree { .. } | Effect::Tiered { .. } | Effect::ChooseModesCast { .. } | Effect::ChooseModesByPoints { .. }
    )
}

/// The cast-time filter for `slot` of a multi-mode cast choosing `chosen`
/// (sorted, repeats kept), or `None` when `effect` isn't a cast-time modal
/// spell or no modes were chosen — the caller then keeps its ordinary lookup.
/// `Some(None)` is a slot no chosen mode targets through.
pub(crate) fn chosen_mode_slot_filter<'a>(
    effect: &'a Effect,
    chosen: &[u8],
    slot: u8,
    kicked: bool,
) -> Option<Option<&'a SelectionRequirement>> {
    if !is_cast_modal(effect) {
        return None;
    }
    if chosen.is_empty() {
        return None;
    }
    // A mode owns as many consecutive slots as it declares (a fight mode's
    // two creatures); find the one covering `slot` and its own slot index.
    let mut first = 0usize;
    for m in chosen.iter().filter_map(|&i| cast_mode(effect, i)).filter(|m| m.requires_target()) {
        let k = crate::game::effects::mode_slot_count(m);
        if (slot as usize) < first + k {
            return Some(m.target_filter_for_slot_in_mode_kicked((slot as usize - first) as u8, None, kicked));
        }
        first += k;
    }
    Some(None)
}

/// The first absolute slot of the chosen mode owning `slot` (0 when `effect`
/// isn't a cast-time modal or no mode owns it): a mode's cross-slot atoms
/// ("cards from **target player's** graveyard") count from its own slot 0.
pub(crate) fn chosen_mode_first_slot(effect: &Effect, chosen: &[u8], slot: u8) -> usize {
    if !is_cast_modal(effect) {
        return 0;
    }
    let mut first = 0usize;
    for m in chosen.iter().filter_map(|&i| cast_mode(effect, i)).filter(|m| m.requires_target()) {
        let k = crate::game::effects::mode_slot_count(m);
        if (slot as usize) < first + k {
            return first;
        }
        first += k;
    }
    0
}

/// Is `slot` of a multi-mode cast choosing `chosen` an optional one ("any
/// number of target opponents")? `None` when `effect` isn't a cast-time modal
/// spell or no chosen mode owns the slot.
pub(crate) fn chosen_mode_slot_optional(effect: &Effect, chosen: &[u8], slot: u8) -> Option<bool> {
    if !is_cast_modal(effect) {
        return None;
    }
    let mut first = 0usize;
    for m in chosen.iter().filter_map(|&i| cast_mode(effect, i)).filter(|m| m.requires_target()) {
        let k = crate::game::effects::mode_slot_count(m);
        if (slot as usize) < first + k {
            return Some(m.target_slot_optional((slot as usize - first) as u8, None));
        }
        first += k;
    }
    None
}

/// CR 601.2c — the absolute slot ranges of the chosen modes that take one
/// target per opponent / player (`ForEachOpponentTarget` — Cloud's Limit
/// Break's Blade Beam); `None` when `effect` isn't a cast-time modal spell or
/// no modes were chosen.
pub(crate) fn per_controller_slot_ranges(effect: &Effect, chosen: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    if !is_cast_modal(effect) || chosen.is_empty() {
        return None;
    }
    let mut first = 0usize;
    let mut out = Vec::new();
    for m in chosen.iter().filter_map(|&i| cast_mode(effect, i)).filter(|m| m.requires_target()) {
        let k = crate::game::effects::mode_slot_count(m);
        if m.per_opponent_targets(None) {
            out.push(first..first + k);
        }
        first += k;
    }
    Some(out)
}

/// CR 115.3 — the absolute `(first, len)` slots of each chosen mode's
/// multi-target instance, which name distinct objects. Two modes may share one.
pub(crate) fn distinct_slot_ranges<'a>(effect: &'a Effect, chosen: &'a [u8]) -> impl Iterator<Item = (usize, usize)> + 'a {
    let mut next = 0usize;
    chosen.iter().filter_map(|&i| cast_mode(effect, i)).filter(|m| m.requires_target()).filter_map(move |m| {
        let (first, k) = (next, crate::game::effects::mode_slot_count(m));
        next += k;
        let (from, n) = m.distinct_target_range(None)?;
        let from = usize::from(from);
        Some((first + from, usize::from(n).min(k.saturating_sub(from))))
    })
}
