//! Hosts and augment (Unstable): a card with augment and a host become one
//! creature of two cards, kept as a merged pile (`CardInstance::combine`), so
//! both go wherever it does.

use super::GameState;
use super::types::{GameError, GameEvent};
use crate::card::CardId;
use crate::decision::PickValue;
use crate::effect::{Effect, Selector};
use crate::game::effects::{EffectContext, EntityRef};

impl GameState {
    /// `Effect::CombineWithHost`. A card that isn't an augment, or a host that
    /// left or already carries one, leaves the card where it is.
    pub(crate) fn combine_with_host(&mut self, card: &Selector, host: &Selector, ctx: &EffectContext) {
        let of = |e: EntityRef| match e {
            EntityRef::Card(c) | EntityRef::Permanent(c) => Some(c),
            EntityRef::Player(_) => None,
        };
        let Some(id) = self.resolve_selector(card, ctx).into_iter().find_map(of).or(ctx.source) else { return };
        let Some(host) = self.resolve_selector(host, ctx).into_iter().find_map(|e| e.as_permanent_id()) else { return };
        let fits = |c: &crate::card::CardInstance| c.definition.supertypes.contains(&crate::card::Supertype::Host);
        if !self.battlefield_find(host).is_some_and(fits) {
            return;
        }
        for seat in 0..self.players.len() {
            let p = &self.players[seat];
            let is = |c: &crate::card::CardInstance| c.id == id && c.definition.is_augment_card();
            let taken = if p.hand.iter().any(is) {
                Self::take_card(&mut self.players[seat].hand, id)
            } else if p.graveyard.iter().any(is) {
                Self::take_card(&mut self.players[seat].graveyard, id)
            } else if p.library.iter().any(is) {
                Self::take_card(&mut self.players[seat].library, id)
            } else {
                continue;
            };
            if let (Some(part), Some(onto)) = (taken, self.battlefield_find_mut(host)) {
                onto.combine(part);
            }
            return;
        }
    }

    /// `Effect::MashTogether`: the second card goes under the first, and they enter as one. One gone, the other enters alone.
    pub(crate) fn mash_together(&mut self, a: &Selector, b: &Selector, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let mut cards: Vec<CardId> = Vec::new();
        for slot in [a, b] {
            let id = self.resolve_selector(slot, ctx).into_iter().find_map(|e| match e {
                EntityRef::Card(c) | EntityRef::Permanent(c) => Some(c),
                EntityRef::Player(_) => None,
            });
            cards.extend(id.filter(|id| {
                !cards.contains(id) && self.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == *id && !c.is_token))
            }));
        }
        let Some(&first) = cards.first() else { return };
        let locked = self.find_card_anywhere(first).map(|c| c.definition.arc()).is_none_or(|def| {
            self.battlefield_entry_from_zone_blocked(&def, crate::card::Zone::Graveyard)
        });
        if locked {
            return;
        }
        if let Some(&second) = cards.get(1)
            && let Some(home) = self.players.iter().position(|p| p.graveyard.iter().any(|c| c.id == second))
            && let Some(part) = Self::take_card(&mut self.players[home].graveyard, second)
        {
            events.push(GameEvent::CardLeftGraveyard { player: home, card_id: second });
            for p in &mut self.players {
                if let Some(at) = p.graveyard.iter().position(|c| c.id == first) {
                    p.graveyard[at].mash(part);
                    break;
                }
            }
        }
        let onto = crate::effect::ZoneDest::Battlefield { controller: crate::effect::PlayerRef::You, tapped: false };
        self.move_card_to(first, &onto, ctx, events);
    }

    /// `Effect::SearchCombine`: the card with augment is picked out of `ctx`'s
    /// controller's library, and graveyard when that is searched too.
    pub(crate) fn search_combine(
        &mut self,
        host: &Selector,
        graveyard: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        let Some(onto) = self.resolve_selector(host, ctx).into_iter().find_map(|e| e.as_permanent_id()) else { return Ok(()) };
        // A resumed ask has begun its search already.
        let searches = self.scratch.stashed_resolution_answer.is_some() || self.begin_library_search(p, ctx, events);
        if !searches && !graveyard {
            return Ok(());
        }
        let deep = if searches { self.library_search_window(p) } else { 0 };
        let buried = if graveyard { &self.players[p].graveyard[..] } else { &[] };
        let found: Vec<(CardId, String)> = self.players[p]
            .library
            .iter()
            .take(deep)
            .chain(buried)
            .filter(|c| c.definition.is_augment_card())
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect();
        let auto: Vec<CardId> = found.first().map(|c| c.0).into_iter().collect();
        let source = ctx.source.unwrap_or(CardId(0));
        let prompt = "Choose a card with augment".to_string();
        let Some(picked) = self.choose_up_to_cards(p, prompt, source, found, 1, PickValue::Gain, effect, auto) else { return Ok(()) };
        if let Some(&card) = picked.first() {
            self.combine_with_host(&Selector::ExactObjects(vec![card]), &Selector::ExactObjects(vec![onto]), ctx);
        }
        if searches {
            self.shuffle_library(p, events);
        }
        Ok(())
    }
}
