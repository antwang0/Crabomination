//! Juxtapose: "if two or more permanents a player controls are tied for greatest, their controller
//! chooses one of them" (CR 608.2d).

use super::{EffectContext, EntityRef};
use crate::card::CardId;
use crate::decision::PickValue;
use crate::effect::{Effect, Selector};
use crate::game::GameState;

impl GameState {
    /// One side of an exchange; the outer `None` is a suspend. A bot's pick is the engine's.
    pub(super) fn ask_exchanged(
        &mut self,
        cursor: &mut usize,
        side: &Selector,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Option<Option<CardId>> {
        let own = self.resolve_selector(side, ctx).into_iter().find_map(|e: EntityRef| e.as_permanent_id());
        let (Selector::GreatestManaValueControlledMatching { who, filter }, Some(first)) = (side, own) else { return Some(own) };
        let Some(seat) = self.resolve_player(who, ctx) else { return Some(own) };
        let value = |g: &Self, id: CardId| g.battlefield_find(id).map_or(0, |c| g.zone_mana_value(c));
        let most = value(self, first);
        let tied: Vec<(CardId, String)> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == seat && self.zone_mana_value(c) == most)
            .filter(|c| self.evaluate_requirement_static_on(filter, c, seat, ctx.source))
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect();
        if tied.len() < 2 {
            return Some(own);
        }
        let source = ctx.source.unwrap_or(CardId(0));
        let prompt = "Tied for greatest mana value: which one is exchanged?".to_string();
        let picked = self.ask_seat_cards_logged(cursor, seat, prompt, source, tied, 1, 1, PickValue::Cost, effect, vec![first])?;
        Some(picked.first().copied().or(own))
    }
}
