//! What is chosen at random as an effect resolves: abilities a permanent gains, cards copied for you to play one of
//! (Magic Online's vanguard avatars).

use std::sync::Arc;

use rand::seq::IndexedRandom;
use rand::seq::SliceRandom;

use crate::card::{CardDefinition, CardId, Keyword};
use crate::effect::{Duration, Effect, RandomOffer, Selector};
use crate::game::effects::EffectContext;
use crate::game::types::GameEvent;
use crate::game::{GameError, GameState};

impl GameState {
    /// `Effect::GainRandomKeywords`: each of `what` draws its own.
    pub(crate) fn gain_random_keywords(
        &mut self,
        (what, among, count, missing, duration): (&Selector, &[Keyword], u32, bool, Duration),
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        for id in self.selected_cards(what, ctx) {
            let mut pool = among.to_vec();
            if missing && let Some(cp) = self.computed_permanent(id) {
                pool.retain(|k| !cp.keywords().contains(k));
            }
            pool.shuffle(&mut self.rng.draw());
            pool.truncate(count as usize);
            for keyword in pool {
                self.run_effect(&Effect::GrantKeyword { what: Selector::ExactObjects(vec![id]), keyword, duration }, ctx, events)?;
            }
        }
        Ok(())
    }

    /// `Effect::OfferRandomCopies`: the draw is made first and rides the effect, so a parked ask is over the same cards.
    pub(crate) fn offer_random_copies(
        &mut self,
        offer: &RandomOffer,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        if offer.drawn.is_empty() {
            let drawn: Vec<String> = match &offer.same_cost_as {
                Some(like) => self
                    .selected_cards(like, ctx)
                    .into_iter()
                    .filter_map(|id| Some(self.find_card_anywhere(id)?.definition.cost.clone()))
                    .filter_map(|cost| self.random_card_where(&offer.filter, me, |d| d.cost == cost))
                    .map(|d| d.name.to_string())
                    .collect(),
                None => {
                    let filter = offer.filter.resolve_x(ctx.x_value);
                    (0..offer.count).filter_map(|_| self.random_card(&filter, me)).map(|d| d.name.to_string()).collect()
                }
            };
            if drawn.is_empty() {
                return Ok(());
            }
            return self.run_effect(&Effect::OfferRandomCopies(Box::new(RandomOffer { drawn, ..offer.clone() })), ctx, events);
        }
        if offer.settled {
            let def = offer.drawn.first().and_then(|n| crate::card_registry::lookup_arc_by_name(n));
            return self.play_random_copy(def, ctx, events);
        }
        // The dearest first: a first-option decider takes it.
        let mut defs: Vec<Arc<CardDefinition>> =
            offer.drawn.iter().filter_map(|n| crate::card_registry::lookup_arc_by_name(n)).collect();
        defs.sort_by_key(|d| std::cmp::Reverse(d.cost.cmc()));
        let ballot = defs.iter().map(|d| d.name.to_string()).chain(["None".to_string()]).collect();
        let mut cursor = 0;
        let source = ctx.source.unwrap_or(CardId(0));
        let Some(pick) = self.ask_seat_option(&mut cursor, me, "Choose one of the copies".into(), source, ballot, effect) else {
            return Ok(());
        };
        self.clear_answer_log();
        let Some(def) = defs.into_iter().nth(pick) else { return Ok(()) };
        let Some(price) = &offer.price else { return self.play_random_copy(Some(def), ctx, events) };
        let taken = RandomOffer { drawn: vec![def.name.to_string()], settled: true, price: None, ..offer.clone() };
        let pay = Effect::MayPay {
            description: format!("Pay for the copy of {}?", def.name),
            mana_cost: price.clone(),
            body: Box::new(Effect::OfferRandomCopies(Box::new(taken))),
            else_: None,
        };
        self.run_effect(&pay, ctx, events)
    }

    fn play_random_copy(
        &mut self,
        def: Option<Arc<CardDefinition>>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let Some(def) = def else { return Ok(()) };
        if def.is_permanent() {
            let made = self.mint_tokens_scaled(def, me, 1, false, events);
            self.scratch.last_created_tokens = made;
        } else if !self.cast_from_zone_blocked(me, &def, crate::card::Zone::Command) {
            self.cast_copy_of_free(def, crate::card::Zone::Hand, None, ctx, events);
        }
        Ok(())
    }

    /// CR 103.6 — "At the beginning of the game, …" on a card in the command zone (a Vanguard avatar), in turn order.
    pub(crate) fn begin_the_game_from_command_zones(&mut self) {
        let (n, first) = (self.players.len(), self.starting_player);
        for p in (0..n).map(|i| (first + i) % n) {
            let begun: Vec<(CardId, Effect)> = self.players[p]
                .command
                .iter()
                .filter_map(|c| match &c.definition.opening_hand {
                    Some(crate::effect::OpeningHandEffect::BeginGame(body)) => Some((c.id, body.clone())),
                    _ => None,
                })
                .collect();
            for (id, body) in begun {
                let ctx = EffectContext::for_ability(id, p, None);
                if let Ok(events) = self.resolve_effect_driven(&body, &ctx) {
                    self.scratch.pending_cost_events.extend(events);
                }
            }
        }
    }

    /// Dakkon Blackblade Avatar — the basic land `card` is played as, drawn anew each time; `None` if it can't be.
    pub(crate) fn random_basic_for(&self, seat: usize, card: &crate::card::CardInstance) -> Option<Arc<CardDefinition>> {
        use crate::effect::StaticEffect as S;
        let lent = || {
            self.seat_static_sources(seat)
                .any(|c| c.definition.static_abilities.iter().any(|sa| matches!(sa.effect, S::ColoredHandCardsPlayAsRandomBasics)))
        };
        if card.definition.is_land() || !lent() {
            return None;
        }
        let basics = [
            (crate::mana::Color::White, "Plains"),
            (crate::mana::Color::Blue, "Island"),
            (crate::mana::Color::Black, "Swamp"),
            (crate::mana::Color::Red, "Mountain"),
            (crate::mana::Color::Green, "Forest"),
        ];
        let colors = self.colors_here(card);
        let fits: Vec<&str> = basics.iter().filter(|(c, _)| colors.contains(c)).map(|b| b.1).collect();
        crate::card_registry::lookup_arc_by_name(fits.choose(&mut self.rng.draw())?)
    }

    /// CR 702.84 — `card` was unearthed, or was when it left the battlefield.
    pub(crate) fn was_unearthed(&self, card: &crate::card::CardInstance) -> bool {
        card.unearthed || self.battlefield_find(card.id).is_none() && self.leaves_bf_lki.get(&card.id).is_some_and(|c| c.unearthed)
    }

    /// Ral's Vanguard — how many of them `seat` has while an instant or sorcery spell they cast resolves (`source`: that
    /// spell and nothing else).
    pub(crate) fn one_more_from_spells(&self, seat: usize, source: Option<CardId>) -> u32 {
        use crate::card::CardType as T;
        use crate::effect::StaticEffect as S;
        let Some((id, caster, _, types)) = &self.scratch.resolving_source else { return 0 };
        if *caster != seat || source.is_some_and(|s| s != *id) || !(types.contains(&T::Instant) || types.contains(&T::Sorcery)) {
            return 0;
        }
        self.command_static_sources(seat)
            .flat_map(|c| c.definition.static_abilities.iter())
            .filter(|sa| matches!(sa.effect, S::YourInstantsAndSorceriesDrawAndDealOneMore))
            .count() as u32
    }
}
