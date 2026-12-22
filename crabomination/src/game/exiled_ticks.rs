//! Exiled cards that count down at their player's upkeep: All Hallow's Eve
//! (scream), Ertai's Meddling (delay) and Uvilda (hone). Each is a printed or
//! granted triggered ability with an intervening "if this card is exiled" (CR
//! 603.4), so it uses the stack. Suspend (CR 702.62a) has its own path.

use super::GameState;
use super::types::{GameEvent, StackItem};
use crate::card::{CardId, CounterType, Zone};
use crate::effect::{Effect, KeywordTick, Selector};
use crate::game::effects::EffectContext;

impl GameState {
    /// The active player's countdown triggers.
    pub(crate) fn exiled_counter_ticks(&mut self) {
        if self.exile.is_empty() {
            return;
        }
        let active = self.active_player_idx;
        let mut due: Vec<(CardId, CounterType)> = Vec::new();
        for c in self.exile.iter().filter(|c| !c.counters.is_empty()) {
            // "That player's upkeeps" are the delayed spell's controller's.
            let delayed = self
                .delayed_spells
                .iter()
                .any(|s| matches!(s, StackItem::Spell { card, caster, .. } if card.id == c.id && *caster == active));
            if delayed && c.counter_count(CounterType::Delay) > 0 {
                due.push((c.id, CounterType::Delay));
            }
            if c.owner != active {
                continue;
            }
            if c.counter_count(CounterType::Hone) > 0 {
                due.push((c.id, CounterType::Hone));
            }
            if let Some(fuse) = &c.definition.exile_countdown
                && c.counter_count(fuse.counter) > 0
            {
                due.push((c.id, fuse.counter));
            }
        }
        for (id, kind) in due {
            self.push_tick_effect(id, Effect::KeywordTick(KeywordTick::ExiledCounter(kind)));
        }
    }

    /// [`KeywordTick::ExiledCounter`] resolving. A card no longer exiled with the
    /// counter does nothing (CR 603.4).
    pub(crate) fn exiled_counter_tick(
        &mut self,
        id: CardId,
        kind: CounterType,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), crate::game::GameError> {
        let Some(card) = self.exile.iter_mut().find(|c| c.id == id) else { return Ok(()) };
        if card.counter_count(kind) == 0 {
            return Ok(());
        }
        card.remove_counters(kind, 1);
        events.push(GameEvent::CounterRemoved { card_id: id, counter_type: kind, count: 1 });
        if card.counter_count(kind) > 0 {
            return Ok(());
        }
        match kind {
            CounterType::Delay => {
                self.return_delayed_spell(id);
                Ok(())
            }
            // "When the last hone counter is removed from this card, if it's
            // exiled, you may cast it. It costs {4} less to cast this way."
            CounterType::Hone => {
                let cast = Effect::CastWithoutPayingImmediate {
                    what: Selector::ExactObjects(vec![id]),
                    source_zone: Zone::Exile,
                    exile_after: false,
                    copy: false,
                    reduce_generic: 4,
                    pay_own_cost: true,
                };
                self.push_stack(super::types::TriggerPush::new(id, ctx.controller, cast).build());
                Ok(())
            }
            _ => {
                let Some(card) = self.take_from_exile(id) else { return Ok(()) };
                let fuse = card.definition.exile_countdown.clone();
                // CR 614.6 — a graveyard-hate static keeps it in exile.
                self.route_to_graveyard(card, events);
                match fuse {
                    Some(fuse) => self.run_effect(&fuse.effect, ctx, events),
                    None => Ok(()),
                }
            }
        }
    }

    /// Ertai's Meddling: spell `id` leaves the stack for exile with `n` delay
    /// counters. A copy ceases to exist instead (CR 707.10a).
    pub(crate) fn delay_spell(&mut self, id: CardId, n: u32, events: &mut Vec<GameEvent>) {
        let Some(at) = self.stack.iter().position(|s| matches!(s, StackItem::Spell { card, .. } if card.id == id)) else {
            return;
        };
        let spell = self.stack.remove(at);
        let StackItem::Spell { card, .. } = &spell else { return };
        if card.is_token {
            return;
        }
        let mut exiled = (**card).clone();
        exiled.add_counters(CounterType::Delay, n);
        self.exile_off_stack(exiled);
        events.push(GameEvent::PermanentExiled { card_id: id });
        self.delayed_spells.retain(|s| !matches!(s, StackItem::Spell { card, .. } if card.id == id));
        self.delayed_spells.push(spell);
    }

    /// The last delay counter is gone: the card is put onto the stack, not cast,
    /// as the original spell — its targets, modes, X and payments (rulings
    /// 2004-10-04, 2011-01-22, 2013-04-15).
    fn return_delayed_spell(&mut self, id: CardId) {
        let Some(at) =
            self.delayed_spells.iter().position(|s| matches!(s, StackItem::Spell { card, .. } if card.id == id))
        else {
            return;
        };
        let spell = self.delayed_spells.remove(at);
        if self.take_from_exile(id).is_some() {
            self.push_stack(spell);
        }
    }
}
