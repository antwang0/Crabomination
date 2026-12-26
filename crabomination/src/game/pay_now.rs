//! "[It happens] unless they pay {2} before that step", "you may pay {1} any time you could cast an
//! instant": a payment that waits on a delayed trigger (`Effect::PayAnyTime` at its body's root).

use super::effects::EffectContext;
use super::types::{DelayedTrigger, GameAction, GameError, GameEvent};
use super::GameState;
use crate::card::CardId;
use crate::effect::Effect;
use crate::mana::ManaCost;

/// The offer in a delayed body, under the bindings a capture wraps it in.
fn offered(e: &Effect) -> Option<&Effect> {
    match e {
        Effect::PayAnyTime { .. } => Some(e),
        Effect::If { then: body, .. } | Effect::BindScratch { body, .. } | Effect::WithX { body, .. } => offered(body),
        _ => None,
    }
}

impl GameState {
    fn offer_ctx(dt: &DelayedTrigger) -> EffectContext {
        EffectContext::for_trigger(dt.source, dt.controller, dt.target.clone(), 0)
    }

    /// What `seat` may pay for right now: the delayed trigger's index, its source and the price.
    pub(crate) fn pay_now_offers(&self, seat: usize) -> Vec<(usize, CardId, &ManaCost)> {
        let mut out = Vec::new();
        for (i, dt) in self.delayed_triggers.iter().enumerate() {
            if let Some(Effect::PayAnyTime { who, cost, .. }) = offered(&dt.effect)
                && self.resolve_players(who, &Self::offer_ctx(dt)).first() == Some(&seat)
            {
                out.push((i, dt.source, cost));
            }
        }
        out
    }

    /// `GameAction::PayNow`: no stack (CR 116.2, as any payment an effect allows).
    pub(crate) fn pay_now(&mut self, source: CardId, index: usize) -> Result<Vec<GameEvent>, GameError> {
        let seat = self.player_with_priority();
        if !self.pay_now_offers(seat).iter().any(|&(i, src, _)| (i, src) == (index, source)) {
            return Err(GameError::InvalidTarget);
        }
        let dt = self.delayed_triggers[index].clone();
        let Some(Effect::PayAnyTime { cost, paid, again, .. }) = offered(&dt.effect) else {
            return Err(GameError::InvalidTarget);
        };
        let mut events = self.pay_action_mana(seat, source, cost)?;
        if !again {
            self.delayed_triggers.remove(index);
        }
        self.run_effect(paid, &Self::offer_ctx(&dt), &mut events)?;
        Ok(events)
    }

    /// The offers as actions, each accepted on `template`.
    pub(crate) fn pay_now_actions(&self, template: &GameState, seat: usize) -> Vec<(GameAction, CardId, String)> {
        let offers = self.pay_now_offers(seat).into_iter();
        offers
            .map(|(i, source, cost)| (GameAction::PayNow { source, index: i as u32 }, source, cost.summary()))
            .filter(|(a, ..)| Self::would_accept_on(template, a.clone()))
            .collect()
    }
}
