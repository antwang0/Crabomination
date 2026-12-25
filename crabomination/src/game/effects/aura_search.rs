//! "Search your library for an Aura card that could enchant [this], put it onto
//! the battlefield attached to [this], then shuffle" (Auratouched Mage), of a
//! capped mana value and a new name (Light-Paws, Emperor's Voice), or from the
//! graveyard and hand too (Boonweaver Giant).

use super::{EffectContext, PickValue};
use crate::card::{CardId, EnchantmentSubtype, SelectionRequirement};
use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};

impl GameState {
    /// `Effect::SearchAuraAttachToSource` — the candidates can legally enchant
    /// the source. Headless: the costliest. Searching shuffles even on a miss.
    pub(super) fn search_aura_attach_to_source(
        &mut self,
        cap: Option<&Selector>,
        everywhere: bool,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        let Some(host) = ctx.source.filter(|&s| self.battlefield_find(s).is_some()) else {
            if cap.is_some() || everywhere {
                return Ok(());
            }
            // "Otherwise, reveal the Aura card and put it into your hand."
            let find = Effect::Search {
                who: PlayerRef::You,
                filter: SelectionRequirement::HasEnchantmentSubtype(EnchantmentSubtype::Aura),
                to: ZoneDest::Hand(PlayerRef::You),
            };
            return self.run_effect(&find, ctx, events);
        };
        let max = match cap {
            Some(cap) => {
                let capped = self.resolve_selector(cap, ctx).into_iter().find_map(|e| e.as_card_id());
                let Some(card) = capped.and_then(|id| self.find_card_anywhere(id)) else { return Ok(()) };
                card.definition.cost.cmc()
            }
            None => u32::MAX,
        };
        let is_aura = |c: &crate::card::CardInstance| {
            c.definition.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura)
        };
        let names: Vec<&str> = self
            .battlefield
            .iter()
            .filter(|c| cap.is_some() && c.controller == p && is_aura(c))
            .map(|c| c.definition.name)
            .collect();
        let library = self.library_search_allowed(p) && self.pay_search_tax(p);
        if !library && !everywhere {
            return Ok(());
        }
        let window = if library { self.library_search_window(p) } else { 0 };
        let seat = &self.players[p];
        let others = seat.graveyard.iter().chain(&seat.hand).take(if everywhere { usize::MAX } else { 0 });
        let mut candidates: Vec<(CardId, String, u32)> = others
            .chain(seat.library.iter().take(window))
            .filter(|c| is_aura(c) && c.definition.cost.cmc() <= max && !names.contains(&c.definition.name))
            .filter(|c| !self.attach_hosts_for(c.id, Some(host), false, p).is_empty())
            .map(|c| (c.id, c.definition.name.to_string(), c.definition.cost.cmc()))
            .collect();
        // Stable: library order breaks ties.
        candidates.sort_by_key(|&(_, _, mv)| std::cmp::Reverse(mv));
        let auto: Vec<CardId> = candidates.first().map(|&(id, _, _)| id).into_iter().collect();
        let offer: Vec<(CardId, String)> = candidates.into_iter().map(|(id, name, _)| (id, name)).collect();
        // Opposition Agent — the hijacker picks, and exiles the find.
        let hijacked_by = self.search_hijacker(p).filter(|_| library);
        let pick = if offer.is_empty() {
            Vec::new()
        } else {
            let Some(pick) = self.choose_up_to_cards(
                hijacked_by.unwrap_or(p),
                "Put an Aura onto the battlefield attached to this?".into(),
                host,
                offer,
                1,
                PickValue::Gain,
                effect,
                auto,
            ) else {
                return Ok(());
            };
            pick
        };
        let dest = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
        if let Some(&aura) = pick.first()
            && self.move_found_card(
                aura,
                p,
                hijacked_by.filter(|_| self.players[p].library.iter().any(|c| c.id == aura)),
                &dest,
                ctx,
                events,
            )
            && let Some(c) = self.battlefield_find_mut(aura)
        {
            c.attached_to = Some(host);
        }
        if library {
            self.note_library_searched(p, ctx, events);
            self.shuffle_library(p, events);
        }
        Ok(())
    }
}
