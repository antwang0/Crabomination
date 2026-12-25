//! Values a triggered ability's target filter reads as it is put on the stack
//! (CR 603.3d — targets are chosen then), re-read the same way as it resolves
//! (CR 608.2b): the X a `WithX` body names, and the object it fired on.

use super::GameState;
use super::effects::{EffectContext, EntityRef};
use super::types::PendingTriggerPush;
use crate::card::{CardId, SelectionRequirement};
use crate::effect::{Effect, Value};

impl GameState {
    /// Stamp `ResolutionScratch::trigger_subject` for a filter that reads it
    /// (`OtherThanTriggerSubject`); a guarded write, so every other trigger
    /// leaves the CoW group shared.
    pub(crate) fn stamp_trigger_subject(&mut self, filter: Option<&SelectionRequirement>, subject: Option<EntityRef>) {
        if !filter.is_some_and(SelectionRequirement::mentions_trigger_subject) {
            return;
        }
        let id: Option<CardId> = match subject {
            Some(EntityRef::Card(c) | EntityRef::Permanent(c)) => Some(c),
            _ => None,
        };
        if self.scratch.trigger_subject != id {
            self.scratch.trigger_subject = id;
        }
    }

    /// A trigger whose body is `WithX { x, .. }` (Puca's Covenant's "mana value
    /// less than or equal to the number of counters on that creature") reads
    /// its X as it triggers, so an X-relative target filter is concretized at
    /// the X the body will use. Stored as the pending trigger's `x_value`.
    pub(crate) fn settle_trigger_time_x(&self, pending: &mut PendingTriggerPush) {
        let Effect::WithX { x, .. } = &pending.effect else { return };
        if pending.x_value != 0 {
            return;
        }
        let mut ctx = EffectContext::for_trigger(pending.source, pending.controller, None, 0);
        ctx.trigger_source = pending.subject;
        ctx.event_amount = pending.event_amount;
        pending.x_value = self.evaluate_value(x, &ctx).max(0) as u32;
    }

    /// `WithX { x: Value::AsTriggered(v), .. }` on a cast trigger: `v` as the
    /// spell `cast` set it off, before anything cast in response ("for each
    /// other instant and sorcery spell you've cast before it").
    pub(crate) fn settle_as_triggered(&self, effect: Effect, controller: usize, cast: CardId) -> Effect {
        match effect {
            Effect::WithX { x: Value::AsTriggered(v), body } => {
                let mut ctx = EffectContext::for_ability(cast, controller, None);
                ctx.trigger_source = Some(EntityRef::Card(cast));
                Effect::WithX { x: Value::Const(self.evaluate_value(&v, &ctx)), body }
            }
            other => other,
        }
    }

    /// CR 603.3c — "choose one at random" on a triggered ability is chosen as
    /// the trigger is put on the stack, before its targets (Umaro, Raging
    /// Yeti's 5 damage to any target). The pending trigger becomes the rolled
    /// mode; a random mode nested in a branch still rolls as it resolves.
    pub(crate) fn settle_random_mode(&mut self, pending: &mut PendingTriggerPush) {
        use rand::RngExt;
        let Effect::ChooseModeAtRandom(modes) = &pending.effect else { return };
        if modes.is_empty() {
            return;
        }
        let idx = self.rng.draw().random_range(0..modes.len());
        pending.effect = modes[idx].clone();
    }
}
