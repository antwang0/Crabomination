//! Choices an opponent makes on your spell's behalf ("of an opponent's
//! choice", Extrapolate the Impossible's pick of two), and Scrap Mastery's
//! table-wide artifact recycle.

use super::EffectContext;
use crate::card::{CardId, CardInstance, SelectionRequirement};
use crate::decision::PickValue;
use crate::effect::{Effect, PlayerRef, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};

impl GameState {
    /// The opponent is the caster's most hostile one; a bot opponent hands
    /// over the costliest match it doesn't control itself, else its own
    /// cheapest. A prompting opponent picks (CR 800.4g routes a departed
    /// seat's pick).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn opponent_chooses_permanent_then(
        &mut self,
        filter: &SelectionRequirement,
        body: &Effect,
        chooser: Option<&crate::effect::PlayerRef>,
        theirs: bool,
        untargeted: bool,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::game::types::Target;
        let me = ctx.controller;
        let asks = |g: &GameState, seat: usize| {
            g.seat_prompts(seat) || !matches!(g.decider.kind(), crate::decision::DeciderKind::Auto)
        };
        let source = ctx.source.unwrap_or(CardId(0));
        // Announced with the spell or ability (`announced_pick.rs`).
        if !untargeted && let Some((pick, own)) = self.read_opponent_pick(filter, theirs, false, ctx) {
            let Some(Target::Permanent(pick)) = pick else { return Ok(()) };
            return self.run_on_opponents_pick(pick, &ctx.targets[..own], body, ctx, events);
        }
        let mut cursor = 0;
        let chooser = match chooser {
            Some(who) => match self.resolve_player(who, ctx) {
                Some(p) => p,
                None => return Ok(()),
            },
            None => {
                let Some(hostile) = self.default_hostile_opponent(me) else { return Ok(()) };
                let opps: Vec<Target> = std::iter::once(hostile)
                    .chain(self.opponents_of(me).into_iter().filter(|&q| q != hostile))
                    .map(Target::Player)
                    .collect();
                if opps.len() > 1 && asks(self, me) {
                    match self.ask_seat_target_logged(&mut cursor, me, "Choose an opponent to choose".into(), source, opps, effect) {
                        None => return Ok(()),
                        Some(Target::Player(q)) => q,
                        Some(_) => hostile,
                    }
                } else {
                    hostile
                }
            }
        };
        let candidates: Vec<&CardInstance> = self
            .battlefield
            .iter()
            .filter(|c| (!theirs || c.controller == chooser) && self.evaluate_requirement_on_card(filter, c, me))
            .filter(|c| {
                let t = Target::Permanent(c.id);
                untargeted
                    || self.check_target_legality(&t, me).is_ok() && !self.ability_target_has_protection(&t, source)
            })
            .collect();
        if candidates.is_empty() {
            self.clear_answer_log();
            return Ok(());
        }
        // Headless: the chooser gives up someone else's priciest, else its
        // own cheapest; a +1/+1 counter (Erithizon) goes to its own priciest.
        let gift = matches!(
            body,
            Effect::AddCounter { kind: crate::card::CounterType::PlusOnePlusOne, .. }
        );
        let auto = candidates
            .iter()
            .max_by_key(|c| {
                let mv = c.definition.cost.cmc() as i64;
                match (c.controller != chooser, gift) {
                    (true, false) | (false, true) => (1, mv, c.id.0),
                    _ => (0, -mv, c.id.0),
                }
            })
            .map(|c| c.id);
        let named: Vec<(CardId, String)> = candidates.iter().map(|c| (c.id, c.definition.name.to_string())).collect();
        let Some(ids) = self.ask_seat_cards_logged(
            &mut cursor,
            chooser,
            if chooser == ctx.controller { "Choose a permanent" } else { "Choose a permanent for your opponent's spell" }.into(),
            source,
            named,
            1,
            1,
            PickValue::Cost,
            effect,
            auto.into_iter().collect(),
        ) else {
            return Ok(());
        };
        self.clear_answer_log();
        let Some(pick) = ids.first().copied().or(auto) else { return Ok(()) };
        self.run_on_opponents_pick(pick, &ctx.targets, body, ctx, events)
    }

    /// `body` with `pick` as `Target(0)` and the controller's `own` targets after it.
    fn run_on_opponents_pick(
        &mut self,
        pick: CardId,
        own: &[crate::game::types::Target],
        body: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let ids = std::iter::once(pick)
            .chain(own.iter().filter_map(|t| match t {
                crate::game::types::Target::Permanent(id) => Some(*id),
                crate::game::types::Target::Player(_) => None,
            }))
            .collect();
        self.run_effect(&Effect::BindTargetObjects { ids, body: Box::new(body.clone()) }, ctx, events)
    }

    /// Malik, Grim Manipulator — you and `who` each pick one of `who`'s
    /// permanents matching `filter` (read with you as the controller), each
    /// blind to the other's pick; `who` sacrifices the picks (CR 701.21a), a
    /// shared pick once.
    pub(super) fn you_and_player_choose_their_permanents_to_sacrifice(
        &mut self,
        who: &crate::effect::PlayerRef,
        filter: &SelectionRequirement,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let Some(p) = self.resolve_player(who, ctx) else { return Ok(()) };
        let source = ctx.source.unwrap_or(CardId(0));
        let candidates: Vec<(CardId, String, u32)> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && self.evaluate_requirement_on_card(filter, c, me))
            .map(|c| (c.id, c.definition.name.to_string(), c.definition.cost.cmc()))
            .collect();
        if candidates.is_empty() {
            self.clear_answer_log();
            return Ok(());
        }
        let priciest = candidates.iter().max_by_key(|c| (c.2, c.0.0)).map(|c| c.0);
        let cheapest = candidates.iter().min_by_key(|c| (c.2, c.0.0)).map(|c| c.0);
        let named: Vec<(CardId, String)> = candidates.iter().map(|c| (c.0, c.1.clone())).collect();
        let mut cursor = 0;
        let mut picks = Vec::new();
        for (seat, value, auto, prompt) in [
            (me, PickValue::Gain, priciest, "Secretly choose a creature that player will sacrifice"),
            (p, PickValue::Cost, cheapest, "Secretly choose a creature of yours to sacrifice"),
        ] {
            let Some(ids) = self.ask_seat_cards_logged(
                &mut cursor,
                seat,
                prompt.into(),
                source,
                named.clone(),
                1,
                1,
                value,
                effect,
                auto.into_iter().collect(),
            ) else {
                return Ok(());
            };
            if let Some(pick) = ids.first().copied().or(auto)
                && !picks.contains(&pick)
            {
                picks.push(pick);
            }
        }
        self.clear_answer_log();
        self.sacrifice_together(picks.into_iter().map(|id| (id, p)).collect(), ctx, events);
        Ok(())
    }

    /// Three passes over the table (CR 101.4, APNAP): exile each player's
    /// artifact cards, sacrifice each player's artifacts, return what each
    /// exiled. A sacrificed artifact that a replacement sends to exile is
    /// not "exiled this way" and stays there.
    pub(super) fn each_player_recycles_artifacts(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let seats = self.apnap_sort(self.living_seats().collect());
        let mut exiled: Vec<(usize, Vec<CardId>)> = Vec::new();
        for &s in &seats {
            let ids: Vec<CardId> = self.players[s]
                .graveyard
                .iter()
                .filter(|c| self.computed_has_card_type(c, crate::card::CardType::Artifact))
                .map(|c| c.id)
                .collect();
            for &id in &ids {
                if let Some(card) = Self::take_card(&mut self.players[s].graveyard, id) {
                    self.exile.push(card);
                    self.note_exiled_from_graveyard(s, id, events);
                }
            }
            exiled.push((s, ids));
        }
        let mut doomed: Vec<(CardId, usize)> = Vec::new();
        for &s in &seats {
            doomed.extend(
                self.battlefield
                    .iter()
                    .filter(|c| c.controller == s && self.computed_has_card_type(c, crate::card::CardType::Artifact))
                    .map(|c| (c.id, s)),
            );
        }
        self.sacrifice_together(doomed, ctx, events);
        for (s, ids) in exiled {
            for id in ids {
                if let Some(card) = self.take_from_exile(id) {
                    let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(s), tapped: false };
                    self.place_card_in_dest(card, s, &dest, events);
                }
            }
        }
        self.check_state_based_actions_mid_resolution(events);
        Ok(())
    }

    /// `Effect::WishPairOpponentChooses` (Extrapolate the Impossible) — the
    /// controller may reveal exactly two differently named cards from their
    /// sideboard ("outside the game"); an opponent chooses one and it goes to
    /// the controller's hand, the other staying outside the game. Headless,
    /// the controller shows its two costliest names and the opponent hands
    /// over the cheaper.
    pub(super) fn wish_pair_opponent_chooses(&mut self, effect: &Effect, ctx: &EffectContext) -> Result<(), GameError> {
        use crate::game::types::Target;
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        // One copy per name: the two must have different names, and copies
        // of one card are interchangeable.
        let mut offer: Vec<(CardId, String, u32)> = Vec::new();
        for c in self.players[me].sideboard.iter() {
            if !offer.iter().any(|(_, n, _)| n.as_str() == &*c.definition.name) {
                offer.push((c.id, c.definition.name.to_string(), c.definition.cost.cmc()));
            }
        }
        if offer.len() < 2 {
            self.clear_answer_log();
            return Ok(());
        }
        let mut cursor = 0;
        let mut costliest = offer.clone();
        costliest.sort_by_key(|(id, _, mv)| (std::cmp::Reverse(*mv), id.0));
        let auto: Vec<CardId> = costliest.iter().take(2).map(|c| c.0).collect();
        let named: Vec<(CardId, String)> = offer.iter().map(|(id, n, _)| (*id, n.clone())).collect();
        let Some(shown) = self.ask_seat_cards_logged(
            &mut cursor,
            me,
            "Reveal two cards with different names from outside the game".into(),
            source,
            named,
            0,
            2,
            PickValue::Gain,
            effect,
            auto,
        ) else {
            return Ok(());
        };
        // "Exactly two" — anything else is declining the reveal.
        if shown.len() != 2 || shown[0] == shown[1] {
            self.clear_answer_log();
            return Ok(());
        }
        let Some(hostile) = self.default_hostile_opponent(me) else {
            self.clear_answer_log();
            return Ok(());
        };
        let opps: Vec<Target> = std::iter::once(hostile)
            .chain(self.opponents_of(me).into_iter().filter(|&q| q != hostile))
            .map(Target::Player)
            .collect();
        let asks = self.seat_prompts(me) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto);
        let chooser = if opps.len() > 1 && asks {
            match self.ask_seat_target_logged(&mut cursor, me, "Choose an opponent to choose".into(), source, opps, effect) {
                None => return Ok(()),
                Some(Target::Player(q)) => q,
                Some(_) => hostile,
            }
        } else {
            hostile
        };
        let pair: Vec<(CardId, String, u32)> = offer.into_iter().filter(|c| shown.contains(&c.0)).collect();
        let cheaper = pair.iter().min_by_key(|c| (c.2, c.0.0)).map(|c| c.0);
        let Some(picked) = self.ask_seat_cards_logged(
            &mut cursor,
            chooser,
            "Choose the card your opponent puts into their hand".into(),
            source,
            pair.iter().map(|c| (c.0, c.1.clone())).collect(),
            1,
            1,
            PickValue::Cost,
            effect,
            cheaper.into_iter().collect(),
        ) else {
            return Ok(());
        };
        self.clear_answer_log();
        let Some(pick) = picked.first().copied().or(cheaper) else { return Ok(()) };
        // Into the hand, not a draw (CR 121.1); a new object (CR 400.7).
        if let Some(mut card) = Self::take_card(&mut self.players[me].sideboard, pick) {
            card.may_play_until = None;
            self.players[me].hand.push(card);
        }
        Ok(())
    }
}
