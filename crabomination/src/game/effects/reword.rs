//! Color and text changes that reach a spell on the stack, and the permanent it
//! becomes (CR 105.3 / 612).

use crabomination_base::textrewrite;

use crate::card::{CardId, LandType};
use crate::effect::Duration;
use crate::game::layers::Modification;
use crate::game::{GameState, StackItem};
use crate::mana::Color;

/// One word for another (CR 612.2).
#[derive(Clone, Copy)]
pub(super) enum Reword {
    Color(Color, Color),
    Land(LandType, LandType),
}

impl Reword {
    pub(super) fn modification(self) -> Modification {
        match self {
            Self::Color(from, to) => Modification::ReplaceColorWord(from, to),
            Self::Land(from, to) => Modification::ReplaceBasicLandType(from, to),
        }
    }
}

impl GameState {
    pub(crate) fn is_on_stack(&self, id: CardId) -> bool {
        self.stack.iter().any(|si| matches!(si, StackItem::Spell { card, .. } if card.id == id))
    }

    /// Spell `id` becomes `colors` (or gains them), and so does the permanent it
    /// becomes until that leaves. False if `id` is no spell on the stack.
    pub(super) fn recolor_spell(&mut self, id: CardId, colors: &[Color], additive: bool, duration: Duration) -> bool {
        if !self.is_on_stack(id) {
            return false;
        }
        let Some(card) = self.find_card_anywhere_mut(id) else { return false };
        let mut now = if additive { card.definition.printed_colors() } else { Vec::new() };
        for c in colors {
            if !now.contains(c) {
                now.push(*c);
            }
        }
        card.bake_grant().color_override = Some(now);
        if duration == Duration::EndOfTurn {
            self.turn.recolored_spells.push(id);
        }
        true
    }

    /// CR 612 — the words change in the text of `id`. On a permanent the type
    /// line and keywords are the layer-3 effect's; true if one is still wanted.
    pub(super) fn reword_text(&mut self, id: CardId, words: Reword, duration: Duration) -> bool {
        let spell = self.is_on_stack(id);
        if !spell && duration != Duration::Permanent {
            return true;
        }
        let Some(card) = self.find_card_anywhere_mut(id) else { return !spell };
        let def = match words {
            Reword::Color(from, to) => textrewrite::rewrite_color_word(card.definition.as_ref(), from, to),
            Reword::Land(from, to) => textrewrite::rewrite_basic_land_type(card.definition.as_ref(), from, to),
        };
        if let Some(mut def) = def {
            if !spell {
                def.subtypes.land_types.clone_from(&card.definition.subtypes.land_types);
            }
            *card.bake_grant() = def;
        }
        if spell && duration == Duration::EndOfTurn {
            self.turn.reworded_spells.push(id);
        }
        !spell
    }

    /// CR 514.2 — "until end of turn" ends for what those spells became.
    pub(crate) fn end_spell_changes(&mut self) {
        for id in std::mem::take(&mut self.turn.recolored_spells) {
            if let Some(card) = self.battlefield.find_by_id_mut(id)
                && let Some(printed) = card.pre_grant_definition.as_ref().map(|d| d.color_override.clone())
            {
                card.definition_make_mut().color_override = printed;
            }
        }
        for id in std::mem::take(&mut self.turn.reworded_spells) {
            if let Some(card) = self.battlefield.find_by_id_mut(id) {
                card.revert_baked_grants();
            }
        }
    }
}
