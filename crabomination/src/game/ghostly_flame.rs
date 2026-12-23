//! Ghostly Flame: "Black and/or red permanents and spells are colorless sources of damage." The
//! object keeps its colors; only what asks the color of a damage *source* sees none.

use super::GameState;
use crate::card::{CardId, SelectionRequirement as R};
use crate::effect::StaticEffect;
use crate::mana::Color;
use std::borrow::Cow;

impl GameState {
    /// Is `source` a colorless source of damage because of a Ghostly Flame?
    pub(crate) fn ghostly_source(&self, source: CardId) -> bool {
        self.battlefield.iter().any(|c| {
            c.definition
                .static_abilities
                .iter()
                .any(|sa| self.static_active_is(&sa.effect, c, |e| matches!(e, StaticEffect::BlackAndRedDamageIsColorless)))
        }) && (self.source_has_color(source, Color::Black) || self.source_has_color(source, Color::Red))
    }

    /// `filter`, to be asked of `source` as a source of damage.
    pub(crate) fn as_damage_source<'a>(&self, filter: &'a R, source: CardId) -> Cow<'a, R> {
        if filter.reads_own_color() && self.ghostly_source(source) {
            Cow::Owned(filter.as_if_colorless())
        } else {
            Cow::Borrowed(filter)
        }
    }
}
