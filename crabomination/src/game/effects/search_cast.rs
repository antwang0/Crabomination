//! Panglacial Wurm — "While you're searching your library, you may cast this
//! card from your library." Offered by every library search
//! ([`GameState::note_library_searched`]) once the search is under way and,
//! where the resolver allows, before anything is found (2006-07-15 rulings: the cast Wurm
//! can't be found, and several can be cast in one search). The spell is cast
//! as the search resolves, paying its own cost.

use super::EffectContext;
use crate::card::{CardId, Zone};
use crate::effect::{Effect, Selector, StaticEffect, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameEvent, Target};

impl GameState {
    /// CR 101.2 / 701.23 — `p` may search their own library: no turn lock
    /// (`PreventSearchesThisTurn`) and no opponent's Stranglehold / Ashiok,
    /// Dream Render. Every library-search resolver asks before it looks.
    pub(crate) fn library_search_allowed(&self, p: usize) -> bool {
        !self.no_search_this_turn && !self.player_search_locked_by_opponent(p)
    }

    /// CR 701.23 — `searcher` may search `owner`'s library (Bribery, Praetor's
    /// Grasp when they differ): the turn lock, and Stranglehold — Ashiok only
    /// binds a search of the searcher's own library.
    pub(crate) fn library_search_allowed_by(&self, searcher: usize, owner: usize) -> bool {
        if searcher == owner {
            return self.library_search_allowed(owner);
        }
        !self.no_search_this_turn && !self.search_lock_against(searcher, true)
    }

    /// Two cards of `seat`'s library share a mana value, power, toughness or card type (The Karst, Enchanted).
    pub(crate) fn library_cards_alike(&self, seat: usize, a: CardId, b: CardId) -> bool {
        let of = |id| self.players[seat].library.iter().find(|c| c.id == id).map(|c| &c.definition);
        let (Some(a), Some(b)) = (of(a), of(b)) else { return false };
        let sized = |d: &crate::card::CardDefinition| d.is_creature() || d.subtypes.artifact_subtypes.contains(&crate::card::ArtifactSubtype::Vehicle);
        a.cost.cmc() == b.cost.cmc()
            || a.card_types.iter().any(|t| b.card_types.contains(t))
            || sized(a) && sized(b) && (a.power == b.power || a.toughness == b.toughness)
    }

    /// How deep `p`'s search reaches: Aven Mindcensor's "the top four cards
    /// instead" (`usize::MAX`: the whole library).
    pub(crate) fn library_search_window(&self, p: usize) -> usize {
        self.search_top_limit_for(p).unwrap_or(usize::MAX)
    }

    /// The whole start of a search of `p`'s own library: the locks, Leonin
    /// Arbiter's tax (`false`: no search happens) and
    /// [`note_library_searched`](Self::note_library_searched).
    pub(crate) fn begin_library_search(&mut self, p: usize, ctx: &EffectContext, events: &mut Vec<GameEvent>) -> bool {
        if !self.library_search_allowed(p) || !self.pay_search_tax(p) {
            // "Search …, then shuffle": the shuffle still happens (Leonin Arbiter, Stranglehold rulings).
            self.shuffle_library(p, events);
            return false;
        }
        self.note_library_searched(p, ctx, events);
        true
    }

    /// Opposition Agent — `id`, found in `p`'s library, goes to `dest`; while
    /// `hijacked_by` controls the search it is exiled for that seat instead.
    /// `true` when the card went to `dest`.
    pub(crate) fn move_found_card(
        &mut self,
        id: CardId,
        p: usize,
        hijacked_by: Option<usize>,
        dest: &ZoneDest,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        let Some(h) = hijacked_by else {
            self.move_card_to(id, dest, ctx, events);
            return true;
        };
        if let Some(card) = Self::take_card(&mut self.players[p].library, id) {
            self.exile_found_for_hijacker(card, h, events);
        }
        false
    }

    /// CR 701.23 — `p` is searching their library: the turn flag (Archive
    /// Trap), the search event (Ob Nixilis) and Panglacial Wurm's offer, the
    /// same at every search resolver.
    pub(crate) fn note_library_searched(&mut self, p: usize, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        self.players[p].searched_library_this_turn = true;
        events.push(GameEvent::PlayerSearchedLibrary { player: p });
        self.offer_casts_while_searching(p, ctx, events);
    }

    /// Offer `p` each castable-while-searching card in their library, once: a
    /// search run again on its answer has offered them.
    pub(super) fn offer_casts_while_searching(&mut self, p: usize, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let castable = |c: &crate::card::CardInstance| {
            self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::CastFromLibraryWhileSearching))
        };
        if !self.players[p].library.iter().any(castable) {
            return;
        }
        let asks = self.seat_prompts(p);
        if asks && (!self.commander_game() || self.scratch.stashed_resolution_answer.is_some()) {
            return;
        }
        let ids: Vec<CardId> = self.players[p].library.iter().filter(|c| castable(c)).map(|c| c.id).collect();
        for id in ids {
            let Some(cost) = self.players[p].library.iter().find(|c| c.id == id).map(|c| c.definition.cost.clone()) else {
                continue;
            };
            if !self.could_pay_cost(p, &cost) {
                continue;
            }
            if asks {
                let name = self.find_card_anywhere(id).map_or("it", |c| c.definition.name);
                let prompt = format!("You are searching your library: cast {name} from it for {}?", cost.summary());
                if !self.takes_free_cast(p, id, id, prompt) {
                    continue;
                }
            }
            // A headless seat's immediate cast asks "cast it?" itself; each pays the card's cost.
            let free_cast = Effect::CastWithoutPayingImmediate {
                what: Selector::Target(0),
                source_zone: Zone::Library,
                exile_after: false,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: true,
            };
            let cast_ctx = EffectContext { targets: vec![Target::Permanent(id)], ..ctx.clone() };
            let _ = if asks {
                self.run_cast_unasked(&free_cast, &cast_ctx, events)
            } else {
                self.run_effect(&free_cast, &cast_ctx, events)
            };
        }
    }
}
