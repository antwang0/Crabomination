//! "Create tokens that are copies of X, except they have 'When this token
//! enters, [body]'" (Aggressive Biomancy). The copy's added ability has
//! already missed its own enters event by the time a grant could reach it,
//! so the resolving spell puts one trigger per new token on the stack with
//! that token as its source — each waits for priority and picks its own
//! targets as it triggers (CR 603.3d, 603.6a).

use super::EffectContext;
use crate::effect::{Effect, Selector};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};
use crate::game::effects::EntityRef;

impl GameState {
    /// `Effect::EachPushesTrigger { what, body }` — one `body` trigger per
    /// permanent `what` resolves to, sourced from that permanent.
    pub(super) fn each_pushes_trigger(
        &mut self,
        what: &Selector,
        body: &Effect,
        ctx: &EffectContext,
        _events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let ids: Vec<_> = self
            .resolve_selector(what, ctx)
            .into_iter()
            .filter_map(|e| e.as_permanent_id())
            .collect();
        for id in ids {
            // The exception is copiable (CR 707.9a): what copies this token enters with it.
            if let Some(c) = self.battlefield_find_mut(id) {
                c.definition_make_mut().triggered_abilities.push(crate::card::TriggeredAbility {
                    event: crate::card::EventSpec::new(crate::card::EventKind::EntersBattlefield, crate::card::EventScope::SelfSource),
                    effect: body.clone(),
                });
            }
            let Some(controller) = self.battlefield_find(id).map(|c| c.controller) else { continue };
            // An enters trigger: doubled and stopped as any is (CR 603.2d).
            let fires = match crate::game::actions::etb_trigger_multiplier(self, controller, Some(id)) {
                0 => 0,
                n => n + self.trigger_fires(controller, id) - 1,
            };
            for _ in 0..fires {
                // CR 603.3d — a prompting controller names the targets.
                if self.trigger_asks_targets(controller, body) {
                    self.queue_trigger_asking(crate::game::types::PendingTriggerPush {
                        source: id,
                        controller,
                        effect: body.clone(),
                        subject: Some(EntityRef::Permanent(id)),
                        event_amount: 0,
                        mode: None,
                        intervening_if: None,
                        actor: None,
                        from_mana_ability: false,
                        x_value: 0,
                        converged_value: 0,
                        mana_spent: 0,
                    });
                    continue;
                }
                let (slot0, additional) = self.auto_targets_for_effect_all_slots(body, controller, None);
                self.push_trigger_announced(
                    crate::game::TriggerPush::new(id, controller, body.clone())
                        .target(slot0)
                        .additional_targets(additional)
                        .trigger_source(Some(EntityRef::Permanent(id)))
                        .build(),
                );
            }
        }
        Ok(())
    }
}
