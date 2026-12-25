//! `Effect::NameCardThenExileFromZones` — "Choose a card name. Search target
//! opponent's graveyard, hand, and library for any number of cards with that
//! name and exile them."

use super::{EffectContext, rank_names_by_frequency};
use crate::card::{CardId, SelectionRequirement};
use crate::decision::{Decision, DecisionAnswer, PickValue};
use crate::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent, PendingEffectState};

impl GameState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn name_then_exile_from_zones(
        &mut self,
        who: &PlayerRef,
        count: u32,
        filter: &SelectionRequirement,
        per_hand_card: &Effect,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(victim) = self.resolve_player(who, ctx) else { return Ok(()) };
        let me = ctx.controller;
        let name = match self.scratch.names_this_resolution.get(&me).cloned() {
            Some(name) => {
                self.scratch.names_this_resolution.remove(&me);
                name
            }
            None => {
                // Feed the namer what they can already see plus the densest
                // library stack — a bot naming blind still strips the deck's
                // best four-of.
                let pl = &self.players[victim];
                let suggestions = rank_names_by_frequency(
                    pl.graveyard
                        .iter()
                        .chain(pl.library.iter())
                        .filter(|c| !c.definition.is_land() && self.evaluate_requirement_on_card(filter, c, me))
                        .map(|c| c.definition.name),
                );
                let decision = Decision::NameCard {
                    source: ctx.source.unwrap_or(CardId(0)),
                    source_name: ctx.source_name.unwrap_or_default().to_string(),
                    suggestions,
                    restriction: filter.target_noun(),
                };
                if self.poses_choices(me) {
                    let pending = PendingEffectState::StashNamePending { player: me };
                    self.suspend_signal = Some(Box::new((decision, pending, effect.clone())));
                    return Ok(());
                }
                let DecisionAnswer::NamedCard(name) = self.decider.decide(&decision) else { return Ok(()) };
                name
            }
        };
        self.run_effect(
            &Effect::ExileNamesakes {
                owner: PlayerRef::Seat(victim),
                names: vec![name],
                max: count,
                all: count == u32::MAX && !matches!(per_hand_card, Effect::Noop),
                library_only: false,
                filter: filter.clone(),
                per_hand_card: Box::new(per_hand_card.clone()),
            },
            ctx,
            events,
        )
    }

    /// The strip of `owner`'s cards named `name`; with `redraw` they draw a card
    /// for each that left their hand.
    pub(super) fn namesake_strip(owner: usize, name: &str, all: bool, redraw: bool) -> Effect {
        Effect::ExileNamesakes {
            owner: PlayerRef::Seat(owner),
            names: vec![name.to_string()],
            max: u32::MAX,
            all,
            library_only: false,
            filter: SelectionRequirement::Any,
            per_hand_card: Box::new(if redraw {
                Effect::Draw { who: Selector::You, amount: Value::XFromCost }
            } else {
                Effect::Noop
            }),
        }
    }

    /// `Effect::ExileNamesakes`, the one door of every "search [a player]'s
    /// graveyard, hand, and library for ... cards with that name and exile
    /// them": a barred search (Mindlock Orb, Stranglehold) leaves the library
    /// alone but not the other zones, Aven Mindcensor's reaches four cards, a
    /// person picks which to find, and the library is shuffled either way.
    pub(super) fn exile_namesakes(
        &mut self,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Effect::ExileNamesakes { owner, names, max, all, library_only, filter, per_hand_card } = effect else {
            return Ok(());
        };
        let (max, per_hand_card) = (*max, &**per_hand_card);
        let Some(victim) = self.resolve_player(owner, ctx) else { return Ok(()) };
        let me = ctx.controller;
        let depth = if self.library_search_allowed_by(me, victim) { self.library_search_window(me) } else { 0 };
        let pl = &self.players[victim];
        let found: Vec<(CardId, String)> = pl
            .graveyard
            .iter()
            .chain(pl.hand.iter())
            .take(if *library_only { 0 } else { usize::MAX })
            .chain(pl.library.iter().take(depth))
            .filter(|c| {
                names.iter().any(|n| *n == c.definition.name) && self.evaluate_requirement_on_card(filter, c, me)
            })
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect();
        let ids: Vec<CardId> = if !*all && !found.is_empty() && self.poses_to_person(me) {
            let cap = max.min(found.len() as u32);
            let source = ctx.source.unwrap_or(CardId(0));
            let prompt = "Exile which of these cards?".to_string();
            match self.ask_seat_cards(me, prompt, source, found, 0, cap, PickValue::Gain, effect) {
                Some(ids) => ids,
                None => return Ok(()),
            }
        } else {
            found.into_iter().map(|(id, _)| id).take(max as usize).collect()
        };
        let pl = &self.players[victim];
        let from_hand = ids.iter().filter(|id| pl.hand.iter().any(|c| c.id == **id)).count();
        let batch = self.open_exile_batch(ids.iter().copied());
        for cid in ids {
            self.move_card_to(cid, &ZoneDest::Exile, ctx, events);
            // Chainable: Kotose's "you may play one of the exiled cards".
            if !self.scratch.last_moved_cards.contains(&cid) {
                self.scratch.last_moved_cards.push(cid);
            }
        }
        self.close_exile_batch(batch);
        self.shuffle_library(victim, events);
        if matches!(per_hand_card, Effect::Noop) {
            return Ok(());
        }
        let theirs = Effect::EachPlayerDoes {
            who: PlayerRef::Seat(victim),
            body: Box::new(Effect::WithX {
                x: Value::Const(from_hand as i32),
                body: Box::new(per_hand_card.clone()),
            }),
        };
        self.run_effect(&theirs, ctx, events)
    }
}
