//! CR 601.2c / 603.3d — the further targets of an "up to N target" triggered
//! ability (Katsumasa's "each of up to three target noncreature artifacts",
//! Depthshaker Titan's "any number of target noncreature artifacts you
//! control") are the controller's to name, slot by slot, not only the first.
//!
//! Distinct per-slot filters past an `OptionalTargets` minimum (Capricious
//! Efreet's "and up to two target nonland permanents you don't control") are
//! asked slot by slot under each slot's own filter.
//!
//! Each ask leads with the engine's own fill (`auto_extra_targets_for`) and
//! stops where it does, so a seat answering with the first candidate (bots,
//! `AutoDecider`) names exactly the engine's fill.

use super::GameState;
use crate::decision::Decision;
use crate::effect::Effect;
use crate::game::types::{PendingTriggerPush, Target};

/// Is `eff` a same-filter "up to N target" fan-out under its transparent
/// wrappers (a per-opponent / per-player one included, [`per_seat_fan_out`])?
fn same_filter_fan_out(eff: &Effect) -> bool {
    match eff {
        Effect::ApplyToTargets { .. } | Effect::SupportCounters { .. } => true,
        Effect::MayDo { body, .. }
        | Effect::OptionalTargets { body, .. }
        | Effect::TargetsExactlyX { body }
        | Effect::OneSearch { body, .. }
        | Effect::CapTargetsAt { body, .. }
        | Effect::ForEachOpponentTarget { body }
        | Effect::ForEachPlayerTarget { body }
        // A reflexive trigger's body arrives wrapped in its carried scratch
        // (`carry_into_reflexive`); unpeeled, Seasoned Cryomancer named one
        // target (2026-11-23 FRA audit). `auto_extra_targets_for` peels too.
        | Effect::BindScratch { body, .. } => same_filter_fan_out(body),
        Effect::Seq(parts) => {
            let mut targeting = parts.iter().filter(|e| e.requires_target());
            match (targeting.next(), targeting.next()) {
                (Some(only), None) => same_filter_fan_out(only),
                _ => false,
            }
        }
        _ => false,
    }
}

/// How many targets a body "divided among any number of targets" may name at most, by its text
/// (Jugan, Inferno Titan); `None` for any other effect.
fn divided_fan_out(eff: &Effect) -> Option<usize> {
    match eff {
        Effect::DealDamageDivided { max_targets, .. }
        | Effect::DistributeCounters { max_targets, .. }
        | Effect::PreventNextDamageDivided { max_targets, .. } => Some(*max_targets as usize),
        Effect::MayDo { body, .. } | Effect::OptionalTargets { body, .. } | Effect::BindScratch { body, .. } => {
            divided_fan_out(body)
        }
        Effect::Seq(parts) => {
            let mut targeting = parts.iter().filter(|e| e.requires_target());
            match (targeting.next(), targeting.next()) {
                (Some(only), None) => divided_fan_out(only),
                _ => None,
            }
        }
        _ => None,
    }
}

/// CR 601.2c — "for each opponent [player], … target X that player controls":
/// one slot a seat. `Some(true)` when each seat's is mandatory (Vaevictis
/// Asmadi: the fan-out's `min_targets` isn't 0), `None` for any other effect.
fn per_seat_fan_out(eff: &Effect) -> Option<bool> {
    match eff {
        Effect::ForEachOpponentTarget { body } | Effect::ForEachPlayerTarget { body } => {
            Some(body.min_targets_in_mode(None).is_some_and(|m| m > 0))
        }
        Effect::MayDo { body, .. }
        | Effect::OptionalTargets { body, .. }
        | Effect::OneSearch { body, .. }
        | Effect::CapTargetsAt { body, .. }
        | Effect::BindScratch { body, .. } => per_seat_fan_out(body),
        Effect::Seq(parts) => parts.iter().find(|e| e.requires_target()).and_then(per_seat_fan_out),
        _ => None,
    }
}

/// Is slot `n` of `eff` an optional slot past an `OptionalTargets` minimum,
/// each slot carrying its own filter?
fn optional_distinct_slot(eff: &Effect, n: usize) -> bool {
    match eff {
        Effect::OptionalTargets { min, .. } => n >= *min as usize,
        _ => false,
    }
}

impl GameState {
    /// A person's trigger whose optional first slot has a filter of its own, so an
    /// empty one says nothing of the next (Don & Leo).
    pub(crate) fn first_slot_stands_alone(&self, pending: &PendingTriggerPush) -> bool {
        let slot = |n| pending.effect.target_filter_for_slot(n);
        optional_distinct_slot(&pending.effect, 0)
            && self.poses_to_person(pending.controller)
            && slot(1).is_some_and(|f| slot(0).is_some_and(|z| z != f))
    }

    /// What naming a graveyard or exile card for `eff`'s first slot buys: a
    /// return is the picker's gain, an exile the card's loss. The duel pools
    /// keep `Cost` for both, as their nets were trained.
    pub(crate) fn offboard_pick_value(&self, eff: &Effect, mode: Option<usize>) -> crate::decision::PickValue {
        if self.commander_game() && !eff.graveyard_slot_is_hostile(0, mode) {
            crate::decision::PickValue::Gain
        } else {
            crate::decision::PickValue::Cost
        }
    }

    /// The ask for the next target of `pending` after `picked` (slot 0 first),
    /// or `None` when the fill is done: no prompting seat, not a same-filter
    /// fan-out, or as many named as the engine's fill would name.
    pub(crate) fn next_trigger_extra_slot(
        &self,
        pending: &PendingTriggerPush,
        picked: &[Target],
        seat: usize,
    ) -> Option<Decision> {
        if matches!(pending.effect, Effect::ChooseN { .. }) {
            return self.next_modal_slot(pending, picked, seat);
        }
        let first = picked.first()?;
        let divided = divided_fan_out(&pending.effect).filter(|_| self.poses_to_person(seat));
        if !self.seat_prompts(seat) || divided.is_none() && !matches!(first, Target::Permanent(_)) {
            return None;
        }
        // CR 601.2d — each target gets at least one of what is divided.
        if let Some(max) = divided {
            let body = match &pending.effect {
                Effect::MayDo { body, .. } | Effect::OptionalTargets { body, .. } | Effect::BindScratch { body, .. } => body,
                e => e,
            };
            let mut ctx = crate::game::effects::EffectContext::for_trigger(pending.source, pending.controller, None, 0);
            (ctx.x_value, ctx.event_amount) = (pending.x_value, pending.event_amount);
            ctx.trigger_source = pending.subject.or(ctx.trigger_source);
            let total = body.divided_total().map_or(0, |v| self.evaluate_value(v, &ctx)).max(0) as usize;
            if picked.len() >= max.min(total) {
                return None;
            }
        }
        // As `push_pending_trigger` binds it: an event-sized cap is fixed.
        let effect = match &pending.effect {
            Effect::CapTargetsAt { amount: crate::effect::Value::TriggerEventAmount, body } => Effect::CapTargetsAt {
                amount: crate::effect::Value::Const(pending.event_amount as i32),
                body: body.clone(),
            },
            other => other.clone(),
        };
        let same = divided.is_some() || same_filter_fan_out(&effect);
        if !same && !optional_distinct_slot(&effect, picked.len()) {
            return None;
        }
        let fill = self.auto_extra_targets_for(&effect, pending.source, pending.controller, Some(first.clone()));
        let per_seat = per_seat_fan_out(&effect);
        // A person may name a seat the engine's fill leaves out.
        let beyond_fill = divided.is_some() || per_seat.is_some() && self.poses_to_person(seat);
        if picked.len() > fill.len() && !beyond_fill {
            return None;
        }
        let claimed: Vec<usize> = match per_seat {
            Some(_) => picked.iter().filter_map(|t| self.target_controller_key(t)).collect(),
            None => Vec::new(),
        };
        let slot = if same { 1 } else { picked.len() };
        let filter = effect.target_filter_for_slot_in_mode(u8::try_from(slot).ok()?, pending.mode)?.clone();
        // A same-filter fill is a pool; a per-slot one is positional.
        let lead = if same {
            fill.iter()
                .find(|t| !picked.contains(t) && self.target_controller_key(t).is_none_or(|k| !claimed.contains(&k)))
                .cloned()
        } else {
            fill.get(slot - 1).filter(|t| !picked.contains(t)).cloned()
        };
        let mut legal: Vec<Target> = self.with_frozen_layers(|s| {
            s.battlefield
                .iter()
                .map(|c| Target::Permanent(c.id))
                .chain((0..s.players.len()).map(Target::Player))
                .filter(|t| {
                    // CR 601.2c — one "target" word names distinct objects.
                    !picked.contains(t)
                        && (claimed.is_empty() || s.target_controller_key(t).is_none_or(|k| !claimed.contains(&k)))
                        && s.evaluate_requirement_static(&filter, t, pending.controller, Some(pending.source))
                        && s.check_target_legality(t, pending.controller).is_ok()
                        // CR 702.16b — protection from the trigger's source, as slot 0.
                        && !s.ability_target_has_protection(t, pending.source)
                })
                .collect()
        });
        let lead = lead.or_else(|| beyond_fill.then(|| legal.first().cloned()).flatten())?;
        legal.retain(|t| *t != lead);
        legal.insert(0, lead);
        let source_name = self.find_card_anywhere(pending.source).map(|c| c.definition.name.to_string()).unwrap_or_default();
        Some(Decision::ChooseTarget {
            source: pending.source,
            legal,
            source_name,
            description: match per_seat {
                Some(_) => format!("Choose a target another player controls ({} chosen)", picked.len()),
                None => format!("Choose another target ({} chosen)", picked.len()),
            },
            optional: per_seat != Some(true),
            extra_cast_slot: false,
        })
    }
}

impl GameState {
    /// CR 700.2c / 603.3c — a modal trigger's per-mode slots ("each mode must
    /// target a different player": Vindictive Lich), asked positionally after
    /// slot 0, the engine's fill leading. A decline leaves that mode's slot a
    /// hole (`target_hole.rs`), so the mode does nothing; no slot reuses a
    /// target an earlier one named, as the fill never does for `ChooseN`.
    fn next_modal_slot(&self, pending: &PendingTriggerPush, picked: &[Target], seat: usize) -> Option<Decision> {
        if !self.seat_prompts(seat) || picked.is_empty() {
            return None;
        }
        // One slot per target-bearing mode, as the `ChooseN` arm binds them.
        let Effect::ChooseN { picks, modes, .. } = &pending.effect else { return None };
        let mut owners: Vec<u8> = picks
            .iter()
            .copied()
            .filter(|&i| modes.get(i as usize).is_some_and(|m| m.requires_target()))
            .collect();
        owners.dedup();
        let slot = picked.len();
        if slot >= owners.len() {
            return None;
        }
        let filter = pending.effect.target_filter_for_slot_in_mode(u8::try_from(slot).ok()?, pending.mode)?.clone();
        let fill = self.auto_extra_targets_for(&pending.effect, pending.source, pending.controller, picked.first().cloned());
        let again = self.source_repeats_modes(pending.source);
        let mut legal: Vec<Target> = self.with_frozen_layers(|s| {
            s.battlefield
                .iter()
                .map(|c| Target::Permanent(c.id))
                .chain((0..s.players.len()).map(Target::Player))
                .filter(|t| {
                    (again || !picked.contains(t))
                        && s.evaluate_requirement_static(&filter, t, pending.controller, Some(pending.source))
                        && s.check_target_legality(t, pending.controller).is_ok()
                        // CR 702.16b — protection from the trigger's source, as slot 0.
                        && !s.ability_target_has_protection(t, pending.source)
                })
                .collect()
        });
        if legal.is_empty() {
            return None;
        }
        if let Some(lead) = fill.get(slot - 1).filter(|t| legal.contains(t)).cloned() {
            legal.retain(|t| *t != lead);
            legal.insert(0, lead);
        }
        let source_name = self.find_card_anywhere(pending.source).map(|c| c.definition.name.to_string()).unwrap_or_default();
        Some(Decision::ChooseTarget {
            source: pending.source,
            legal,
            source_name,
            description: format!("Choose the target for mode slot {}", slot + 1),
            optional: true,
            extra_cast_slot: false,
        })
    }
}

impl GameState {
    /// CR 603.3d — does a trigger pushed straight to the stack have to go
    /// through the asking queue instead? Only a prompting controller's
    /// targeted trigger: every other seat keeps the engine's fill.
    pub(crate) fn trigger_asks_targets(&self, controller: usize, effect: &Effect) -> bool {
        self.seat_prompts(controller) && effect.requires_target()
    }

    /// Hand `push` to the asking queue, or — mid-resolution, or while another
    /// decision is open — hold it until the resolution ends
    /// (`prompt_trigger_backlog`, drained by `resolve_top_of_stack` and the
    /// next state-based sweep outside one).
    pub(crate) fn queue_trigger_asking(&mut self, push: PendingTriggerPush) {
        if self.resolution_depth > 0 || self.pending_decision.is_some() {
            self.scratch.prompt_trigger_backlog.push(push);
        } else {
            self.drain_trigger_queue(vec![push]);
        }
    }
}
