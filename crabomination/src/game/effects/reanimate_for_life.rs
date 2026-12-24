//! `Effect::ReanimateTargetsForLife` (Command the Dreadhorde): its resolution, and
//! the cards a bot names for it.

use super::{EffectContext, EntityRef};
use crate::card::{CardId, CardInstance};
use crate::effect::{Effect, PlayerRef, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameEvent, Target};

impl GameState {
    /// CR 608.2c — the damage first, then the cards: life that hits 0 loses only
    /// at the next check, with what came back already there.
    pub(crate) fn reanimate_targets_for_life(&mut self, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let cards: Vec<(CardId, u32)> = ctx
            .targets
            .iter()
            .filter_map(|t| match t {
                Target::Permanent(id) => self
                    .players
                    .iter()
                    .flat_map(|p| p.graveyard.iter())
                    .find(|c| c.id == *id)
                    .map(|c| (c.id, c.definition.cost.cmc())),
                Target::Player(_) => None,
            })
            .collect();
        let total: u32 = cards.iter().map(|(_, mv)| mv).sum();
        if total > 0 {
            self.deal_damage_to_from(EntityRef::Player(ctx.controller), total, ctx.source, events);
        }
        let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
        for (id, _) in cards {
            self.move_card_to(id, &to, ctx, events);
        }
    }

    /// The cards a bot names, priciest first, while the damage leaves it five
    /// life. `None` for any other effect.
    pub(crate) fn reanimate_for_life_pick(
        &self,
        eff: &Effect,
        me: usize,
        source: Option<CardId>,
    ) -> Option<(Option<Target>, Vec<Target>)> {
        let Effect::ReanimateTargetsForLife { max_targets, filter } = eff else { return None };
        let mut cards: Vec<&CardInstance> = self
            .players
            .iter()
            .flat_map(|p| p.graveyard.iter())
            .filter(|c| {
                self.requirement_on_graveyard_card(filter, c, me, source)
                    && self.check_target_legality(&Target::Permanent(c.id), me).is_ok()
            })
            .collect();
        cards.sort_by_key(|c| std::cmp::Reverse(c.definition.cost.cmc()));
        let mut budget = (self.players[me].life - 5).max(0) as u32;
        let mut picks = cards
            .into_iter()
            .filter(|c| {
                let mv = c.definition.cost.cmc();
                let fits = mv <= budget;
                budget -= if fits { mv } else { 0 };
                fits
            })
            .take(usize::from(*max_targets))
            .map(|c| Target::Permanent(c.id));
        Some((picks.next(), picks.collect()))
    }
}
