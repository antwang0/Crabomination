//! One search for cards named like some permanents (Doubling Chant, Verdant Succession).

use super::{EffectContext, GameError, GameEvent, GameState};
use crate::card::CardId;
use crate::decision::PickValue;
use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};

impl GameState {
    /// `Effect::SearchSameNameToBattlefield`: for each object of `what` (it may have left the battlefield), up to one
    /// library card of its name, all in one search and onto the battlefield together (CR 701.23, 603.6a).
    pub(super) fn search_same_name_to_battlefield(
        &mut self,
        who: &PlayerRef,
        what: &Selector,
        creature: bool,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let ids = self.resolve_selector(what, ctx).into_iter().filter_map(|e| e.as_card_id());
        let names: Vec<&'static str> =
            ids.filter_map(|id| self.find_card_anywhere(id).map(|c| c.definition.name)).filter(|n| !n.is_empty()).collect();
        let Some(p) = self.resolve_player(who, ctx) else { return Ok(()) };
        if !self.library_search_allowed(p) || (names.is_empty() && !creature) {
            return Ok(());
        }
        let window = self.library_search_window(p);
        let mut found: Vec<(CardId, String)> = Vec::new();
        let mut left = names.clone();
        for c in self.players[p].library.iter().take(window) {
            if let Some(at) = left.iter().position(|n| *n == c.definition.name)
                && (!creature || self.computed_is_creature(c))
            {
                left.swap_remove(at);
                found.push((c.id, c.definition.name.to_string()));
            }
        }
        let all: Vec<CardId> = found.iter().map(|(id, _)| *id).collect();
        let source = ctx.source.unwrap_or(CardId(0));
        let picked = if all.is_empty() {
            Vec::new()
        } else {
            let searcher = self.search_hijacker(p).unwrap_or(p);
            let max = all.len() as u32;
            let prompt = "Search: put which cards onto the battlefield?".into();
            let Some(picked) =
                self.choose_up_to_cards(searcher, prompt, source, found, max, PickValue::Gain, effect, all)
            else {
                return Ok(());
            };
            picked
        };
        // Announced after the ask: a prompting seat's re-run would search twice.
        if !self.begin_library_search(p, ctx, events) {
            return Ok(());
        }
        let hijacked_by = self.search_hijacker(p);
        let to = ZoneDest::Battlefield { controller: PlayerRef::Seat(p), tapped: false };
        for id in picked {
            self.move_found_card(id, p, hijacked_by, &to, ctx, events);
        }
        self.shuffle_library(p, events);
        Ok(())
    }
}
