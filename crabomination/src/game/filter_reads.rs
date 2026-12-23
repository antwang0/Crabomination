//! Board reads behind a few `SelectionRequirement` leaves, and the "prevent
//! damage to the attached permanent" statics.

use super::GameState;
use super::effects::EffectContext;
use super::types::{GameEvent, Target};
use crate::card::{CardId, CardInstance, Keyword};
use crate::effect::StaticEffect;

impl GameState {
    /// Each target slot's object and controller (last known for one that
    /// left), for `SelectionRequirement::resolve_target_slots`.
    pub(crate) fn target_slot_seats(&self, ctx: &EffectContext) -> Vec<(Option<CardId>, u8)> {
        ctx.targets
            .iter()
            .map(|t| match t {
                Target::Permanent(id) => {
                    let c = self.battlefield_find(*id).or_else(|| self.lki_snapshot(*id));
                    (Some(*id), c.map_or(u8::MAX, |c| c.controller as u8))
                }
                Target::Player(p) => (None, *p as u8),
            })
            .collect()
    }

    /// `R::SharesLandTypeWithLandYouControl` — a printed or granted land type
    /// of `card` that a land `seat` controls has too.
    pub(crate) fn shares_land_type_with_yours(&self, card: &CardInstance, seat: usize) -> bool {
        let types = &card.definition.subtypes.land_types;
        !types.is_empty()
            && self.battlefield.iter().any(|c| {
                c.controller == seat
                    && c.id != card.id
                    && self
                        .computed_permanent(c.id)
                        .is_some_and(|cp| cp.subtypes().land_types.iter().any(|t| types.contains(t)))
            })
    }

    /// `R::SameNameAsSpellCastThisTurn` — any player's cast counts.
    pub(crate) fn name_cast_this_turn(&self, card: &CardInstance) -> bool {
        self.players.iter().any(|p| p.spell_names_cast_this_turn.contains(&card.definition.name))
    }

    /// CR 615 — how much of `source`'s damage to `host` the
    /// `PreventDamageToAttached` statics attached to it prevent.
    pub(crate) fn attached_damage_soak(&self, host: CardId, source: Option<CardId>) -> u32 {
        let mut soak = 0u32;
        for c in self.battlefield.iter().filter(|c| c.attached_to == Some(host)) {
            for sa in self.live_statics(c) {
                let StaticEffect::PreventDamageToAttached { amount, chosen_color } = &sa.effect else { continue };
                let caught = !chosen_color
                    || source.zip(c.chosen_color).is_some_and(|(s, k)| self.source_colors(s).contains(&k));
                if caught {
                    soak = soak.saturating_add(amount.unwrap_or(u32::MAX));
                }
            }
        }
        soak
    }

    /// `StaticEffect::SacrificedToSaveAttached` — one such Aura on `host` is
    /// sacrificed and `host` gains indestructible for the turn. True when the
    /// destruction was replaced.
    pub(crate) fn sacrifice_aura_to_save_host(&mut self, host: CardId, events: &mut Vec<GameEvent>) -> bool {
        let Some((aura, seat)) = self.battlefield.iter().filter(|c| c.attached_to == Some(host)).find_map(|c| {
            self.live_statics(c)
                .iter()
                .any(|sa| matches!(sa.effect, StaticEffect::SacrificedToSaveAttached))
                .then_some((c.id, c.controller))
        }) else {
            return false;
        };
        self.sacrifice_one(aura, seat, events);
        self.grant_keyword_eot(host, Keyword::Indestructible);
        true
    }
}
