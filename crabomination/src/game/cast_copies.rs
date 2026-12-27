//! "When you cast this spell, copy it …. You may choose new targets for any of
//! the copies" — storm (CR 702.40a), replicate (702.56a), gravestorm (702.69a),
//! conspire (702.78a), casualty (702.153a), Plumb the Forbidden. Each is a
//! triggered ability: it can be answered or countered, and the copies' targets
//! are chosen as it resolves. A duel keeps the copies made with the cast until
//! the frozen 2-player pools' next net retrain.

use super::GameState;
use super::effects::{EffectContext, EntityRef};
use super::types::{GameEvent, StackItem, TriggerPush};
use crate::card::CardId;
use crate::effect::{Effect, KeywordTick};

impl GameState {
    /// `spell`, just cast by `seat`, is to be copied `times`.
    pub(crate) fn cast_copies(
        &mut self,
        seat: usize,
        spell: CardId,
        times: u32,
        loyalty: Option<u32>,
        events: &mut Vec<GameEvent>,
    ) {
        if !self.commander_game() {
            self.copy_stack_spell(spell, times as usize, true, events);
            if let Some(power) = loyalty {
                self.rewrite_casualty_copy(spell, power);
            }
            return;
        }
        if times == 0 {
            return;
        }
        // CR 603.2d — Echoes of Eternity doubles a colorless spell's own triggers.
        for _ in 0..1 + super::actions::ally_trigger_extra_fires(self, seat, spell) {
            let effect = Effect::KeywordTick(KeywordTick::CastCopies { times, loyalty });
            self.push_stack(TriggerPush::new(spell, seat, effect).trigger_source(Some(EntityRef::Card(spell))).build());
        }
    }

    /// [`KeywordTick::CastCopies`] resolving.
    pub(crate) fn put_cast_copies(
        &mut self,
        times: u32,
        loyalty: Option<u32>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(spell) = ctx.source else { return };
        self.copy_stack_spell_controlled(spell, times as usize, true, Some(ctx.controller), None, events);
        if let Some(power) = loyalty {
            self.rewrite_casualty_copy(spell, power);
        }
    }

    /// Take the item at `pos` off the stack without resolving it. A spell is kept as
    /// it last was: one a trigger is to copy, or "the spell countered this way", is
    /// copied all the same (CR 608.2h; Double Vision, 2020-06-23).
    pub(crate) fn lift_stack_item(&mut self, pos: usize) -> StackItem {
        let item = self.stack.remove(pos);
        if matches!(item, StackItem::Spell { .. }) && (self.commander_game() || self.poses_to_anyone()) {
            self.countered_activations_this_turn.push(item.clone());
        }
        item
    }

    /// Who controlled the spell or ability `id`, countered this turn (CR 608.2h): a
    /// stolen or borrowed card's owner is somebody else.
    pub(crate) fn countered_controller(&self, id: CardId) -> Option<usize> {
        if let Some((_, seat)) = self.scratch.countered_ability.filter(|(c, _)| *c == id) {
            return Some(seat);
        }
        self.countered_activations_this_turn.iter().rev().find_map(|si| match si {
            StackItem::Spell { card, caster, .. } if card.id == id => Some(*caster),
            _ => None,
        })
    }

    /// The spell `id` as it was countered this turn, and hasn't been cast again since.
    pub(crate) fn spell_countered_since(&self, id: CardId) -> Option<&StackItem> {
        if self.countered_activations_this_turn.is_empty() {
            return None;
        }
        self.spell_to_copy(id).filter(|_| !self.stack.iter().any(|si| matches!(si, StackItem::Spell { card, .. } if card.id == id)))
    }

    /// The spell `id` to copy: on the stack, or as it last was there.
    pub(crate) fn spell_to_copy(&self, id: CardId) -> Option<&StackItem> {
        let is_it = |si: &&StackItem| matches!(si, StackItem::Spell { card, .. } if card.id == id);
        self.stack.iter().rev().find(is_it).or_else(|| self.countered_activations_this_turn.iter().rev().find(is_it))
    }
}
