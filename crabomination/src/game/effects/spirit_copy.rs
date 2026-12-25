//! CR 707.9b — a spell copy "except it's a 1/1 Spirit / Fish in addition to
//! its other types" (Donal, Herald of Wings; Salinae), or "except it isn't legendary"
//! (Double Major), or "except it's an artifact in addition" (Tawnos, the
//! Toymaker). The exception is a copiable value,
//! so it is written into the copy's own definition and the token the copy
//! resolves into (CR 111.1) keeps it.

use crate::card::{CardId, CreatureType, Supertype};
use crate::game::types::{GameEvent, StackItem};
use crate::game::GameState;

impl GameState {
    /// Copy the spell `cid` once and make the copy a 1/1 `kind` creature in
    /// addition to its other types.
    pub(crate) fn copy_spell_as_one_one(&mut self, cid: CardId, kind: CreatureType, events: &mut Vec<GameEvent>) {
        let before = self.stack.len();
        self.copy_stack_spell_controlled(cid, 1, true, None, None, events);
        for item in self.stack.iter_mut().skip(before) {
            if let StackItem::Spell { card, .. } = item {
                let def = card.definition_make_mut();
                def.power = 1;
                def.toughness = 1;
                if !def.card_types.contains(&crate::card::CardType::Creature) {
                    def.card_types.push(crate::card::CardType::Creature);
                }
                if !def.subtypes.creature_types.contains(&kind) {
                    def.subtypes.creature_types.push(kind);
                }
            }
        }
    }

    /// Copy the spell `cid` once for `controller`, the copy not legendary, aimed
    /// anew when `may_choose_targets`.
    pub(crate) fn copy_spell_not_legendary(
        &mut self,
        cid: CardId,
        controller: usize,
        may_choose_targets: bool,
        events: &mut Vec<GameEvent>,
    ) {
        let before = self.stack.len();
        self.copy_stack_spell_controlled(cid, 1, may_choose_targets, Some(controller), None, events);
        for item in self.stack.iter_mut().skip(before) {
            if let StackItem::Spell { card, .. } = item
                && card.definition.supertypes.contains(&Supertype::Legendary)
            {
                card.definition_make_mut().supertypes.retain(|s| *s != Supertype::Legendary);
            }
        }
    }

    /// Copy the spell `cid` once for `controller`, the copy also `types`.
    pub(crate) fn copy_spell_adding_types(
        &mut self,
        cid: CardId,
        controller: usize,
        types: &[crate::card::CardType],
        events: &mut Vec<GameEvent>,
    ) {
        let before = self.stack.len();
        self.copy_stack_spell_controlled(cid, 1, false, Some(controller), None, events);
        for item in self.stack.iter_mut().skip(before) {
            if let StackItem::Spell { card, .. } = item {
                let def = card.definition_make_mut();
                for t in types {
                    if !def.card_types.contains(t) {
                        def.card_types.push(t.clone());
                    }
                }
            }
        }
    }
}
