//! Raiding Party: every player saves Plains, two for each white creature
//! tapped, and what nobody named is destroyed.

use super::{EffectContext, EntityRef};
use crate::card::{CardId, LandType, SelectionRequirement as R};
use crate::decision::PickValue;
use crate::effect::{Effect, Selector};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};
use crate::mana::Color;

impl GameState {
    /// `Effect::RaidingParty`. Every question first, in turn order (CR 101.4).
    pub(super) fn raiding_party(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let source = ctx.source.unwrap_or(CardId(0));
        let matching = |g: &Self, filter: R| -> Vec<CardId> {
            g.resolve_selector(&Selector::EachPermanent(filter), ctx).iter().filter_map(EntityRef::as_permanent_id).collect()
        };
        let plains = matching(self, R::HasLandType(LandType::Plains));
        let white = matching(self, R::Creature.and(R::HasColor(Color::White)).and(R::Untapped));
        let named = |g: &Self, ids: &[CardId]| -> Vec<(CardId, String)> {
            ids.iter().filter_map(|id| g.battlefield_find(*id)).map(|c| (c.id, c.definition.name.to_string())).collect()
        };
        let mine = |g: &Self, ids: &[CardId], seat: usize| -> Vec<CardId> {
            ids.iter().copied().filter(|id| g.battlefield_find(*id).is_some_and(|c| c.controller == seat)).collect()
        };
        let (mut cursor, mut saved, mut tapping) = (0, Vec::new(), Vec::new());
        for seat in self.seats_in_turn_order_from(self.active_player_idx) {
            let creatures = mine(self, &white, seat);
            if creatures.is_empty() || plains.is_empty() {
                continue;
            }
            let own: Vec<CardId> = mine(self, &plains, seat).into_iter().filter(|p| !saved.contains(p)).collect();
            // Unasked: as many taps as its own Plains need.
            let needed = own.len().div_ceil(2).min(creatures.len());
            let Some(tapped) = self.ask_seat_cards_logged(
                &mut cursor,
                seat,
                "Tap any number of white creatures; each saves up to two Plains".into(),
                source,
                named(self, &creatures),
                0,
                creatures.len() as u32,
                PickValue::Cost,
                effect,
                creatures[..needed].to_vec(),
            ) else {
                return Ok(());
            };
            let most = (2 * tapped.len()).min(plains.len());
            tapping.extend(tapped);
            if most == 0 {
                continue;
            }
            let Some(kept) = self.ask_seat_cards_logged(
                &mut cursor,
                seat,
                "Choose the Plains to save".into(),
                source,
                named(self, &plains),
                0,
                most as u32,
                PickValue::Gain,
                effect,
                own.into_iter().take(most).collect(),
            ) else {
                return Ok(());
            };
            saved.extend(kept);
        }
        self.clear_answer_log();
        let lost: Vec<CardId> = plains.into_iter().filter(|p| !saved.contains(p)).collect();
        let steps = vec![
            Effect::Tap { what: Selector::ExactObjects(tapping) },
            Effect::Destroy { what: Selector::ExactObjects(lost) },
        ];
        self.run_effect(&Effect::Seq(steps), ctx, events)
    }
}
