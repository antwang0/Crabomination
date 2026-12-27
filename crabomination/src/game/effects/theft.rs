//! The Grand Larceny effects: playing the cards other players own.
//!
//! - Smirking Spelljacker's "exile target spell an opponent controls", linked
//!   to the source so its attack trigger can cast it.
//! - Thief of Sanity / Siphon Insight: look at the top N of a player's
//!   library, exile one face down (castable by you with mana of any type),
//!   the rest to their graveyard or the bottom.
//! - Extract Brain: the opponent chooses X cards from their hand; you may
//!   cast one of them free (both picks asked).
//! - Mind's Dilation: a player exiles their top card; if it's nonland, you
//!   may cast it free.
//! - Nashi, Moon Sage's Scion: every player exiles their top card; you may
//!   play them this turn, paying life rather than mana for a spell.
//! - Thieving Amalgam / Orochi Soul-Reaver: manifest the top card of another
//!   player's library under your control (CR 701.34).

use crate::card::{CardId, MayPlayDuration, MayPlayPermission, Zone};
use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crate::game::effects::EffectContext;
use crate::game::types::{GameEvent, StackItem, Target};
use crate::game::{GameError, GameState};

impl GameState {
    /// `Effect::ExileSpellLinked` — each resolved spell leaves the stack for
    /// exile (not countered: an uncounterable spell goes too), stamped
    /// `exiled_with` the source.
    pub(super) fn exile_spell_linked(
        &mut self,
        what: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let ids: Vec<CardId> = self.resolve_selector(what, ctx).into_iter().filter_map(|e| e.as_card_id()).collect();
        for cid in ids {
            let Some(pos) =
                self.stack.iter().position(|si| matches!(si, StackItem::Spell { card, .. } if card.id == cid))
            else {
                continue;
            };
            if let StackItem::Spell { mut card, .. } = self.lift_stack_item(pos) {
                // CR 707.10a — a copy (minted as a token) ceases to exist off
                // the stack.
                if card.is_token {
                    continue;
                }
                card.exiled_with = ctx.source;
                self.exile_off_stack(*card);
                events.push(GameEvent::PermanentExiled { card_id: cid });
            }
        }
        Ok(())
    }

    /// Stamp "you may play it while it stays exiled, with mana of any type"
    /// (CR 609.4b: the mana value as generic) on an exiled card.
    fn grant_any_type_play(&mut self, id: CardId, to: usize) {
        let turn = self.turn_number;
        if let Some(card) = self.exile.iter_mut().find(|c| c.id == id) {
            card.may_play_until = Some(MayPlayPermission { cast_only: false, locks_further_casts: false, one_cast_group: None,
                player: to,
                granted_turn: turn,
                duration: MayPlayDuration::WhileExiled,
                exile_after: false,
                miracle: false,
                pay_life: false,
                bottom_after: false,
                undaunted: false,
                affinity_for_artifacts: false,
                enters_tapped: false,
            });
            card.granted_alt_cast_cost_eot =
                Some(card.definition.cost.payable_with_any_type());
        }
    }

    /// A bot's pick among cards to take: the highest mana value nonland,
    /// else a land.
    fn best_card_to_take<'a>(cards: impl Iterator<Item = &'a crate::card::CardInstance>) -> Option<CardId> {
        cards.max_by_key(|c| (!c.definition.is_land(), c.definition.cost.cmc())).map(|c| c.id)
    }

    /// `Effect::LookTopExileOneFaceDownMayPlay`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn look_top_exile_one_face_down_may_play(
        &mut self,
        who: &PlayerRef,
        count: &crate::effect::Value,
        rest_to_graveyard: bool,
        any_color: bool,
        take: u32,
        cast_only: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let Some(seat) = self.resolve_player(who, ctx) else { return Ok(()) };
        let n = self.evaluate_value(count, ctx).max(0) as usize;
        let take = (take.max(1) as usize).min(n);
        let looked: Vec<CardId> = self.players[seat].library.iter().take(n).map(|c| c.id).collect();
        if looked.is_empty() {
            return Ok(());
        }
        // CR 608.2d — "exile one of them" is the controller's pick; a bot
        // takes the highest mana value nonlands.
        let mut ranked: Vec<&crate::card::CardInstance> = self.players[seat].library.iter().take(n).collect();
        ranked.sort_by_key(|c| std::cmp::Reverse((!c.definition.is_land(), c.definition.cost.cmc())));
        let defaults: Vec<CardId> = ranked.iter().take(take).map(|c| c.id).collect();
        let picks: Vec<CardId> = if looked.len() > take {
            let candidates: Vec<(CardId, String)> = self.players[seat]
                .library
                .iter()
                .take(n)
                .map(|c| (c.id, c.definition.name.to_string()))
                .collect();
            let prompt = if take == 1 {
                "Exile one face down (you may play it)".to_string()
            } else {
                format!("Exile {take} face down (you may play them)")
            };
            let Some(picked) = self.choose_up_to_cards(
                ctx.controller,
                prompt,
                ctx.source.unwrap_or(CardId(0)),
                candidates,
                take as u32,
                crate::decision::PickValue::Gain,
                effect,
                defaults.clone(),
            ) else {
                return Ok(());
            };
            if picked.is_empty() { defaults } else { picked.into_iter().take(take).collect() }
        } else {
            looked.clone()
        };
        for &pick in &picks {
            if let Some(mut card) = Self::take_card(&mut self.players[seat].library, pick) {
                card.exiled_with = ctx.source;
                card.face_down = true;
                self.exile.push(card);
                events.push(GameEvent::PermanentExiled { card_id: pick });
                self.note_exiled_from_library(seat, pick, events);
                self.grant_any_type_play(pick, ctx.controller);
                if let Some(c) = self.exile.iter_mut().find(|c| c.id == pick) {
                    if any_color {
                        c.granted_alt_cast_cost_eot = Some(c.definition.cost.colored_as_generic());
                    }
                    if cast_only && let Some(m) = c.may_play_until.as_mut() {
                        m.cast_only = true;
                    }
                }
            }
        }
        let dest = if rest_to_graveyard {
            crate::effect::ZoneDest::Graveyard
        } else {
            crate::effect::ZoneDest::Library {
                who: PlayerRef::Seat(seat),
                pos: crate::effect::LibraryPosition::Bottom,
            }
        };
        let mut rest: Vec<CardId> = looked.into_iter().filter(|id| !picks.contains(id)).collect();
        // "the rest on the bottom … in a random order" (Black Cat); a single
        // card draws no randomness.
        if !rest_to_graveyard && rest.len() > 1 {
            use rand::seq::SliceRandom;
            rest.shuffle(&mut self.rng.draw());
        }
        for id in rest {
            self.move_card_to(id, &dest, ctx, events);
        }
        Ok(())
    }

    /// Cast `id` (in `zone`) without paying its mana cost — "you may": the
    /// free-cast handler asks the controller itself.
    fn may_cast_free(
        &mut self,
        id: CardId,
        zone: Zone,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let c = EffectContext { targets: vec![Target::Permanent(id)], ..ctx.clone() };
        self.run_effect(
            &Effect::CastWithoutPayingImmediate {
                what: Selector::Target(0),
                source_zone: zone,
                exile_after: false,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: false,
            },
            &c,
            events,
        )
    }

    /// `Effect::OpponentChoosesXFromHandCastOneFree` — the opponent chooses X
    /// cards from their hand (headless: lands, then the cheapest); you look and
    /// may cast a nonland one among them free (headless: the best). Both are
    /// the named players' picks (CR 608.2d).
    pub(super) fn opponent_chooses_x_from_hand_cast_one_free(
        &mut self,
        who: &PlayerRef,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let Some(seat) = self.resolve_player(who, ctx) else { return Ok(()) };
        let x = (ctx.x_value as usize).min(self.players[seat].hand.len());
        if x == 0 {
            return Ok(());
        }
        let source = ctx.source.unwrap_or(CardId(0));
        let mut hand: Vec<&crate::card::CardInstance> = self.players[seat].hand.iter().collect();
        hand.sort_by_key(|c| (!c.definition.is_land(), c.definition.cost.cmc()));
        let auto: Vec<CardId> = hand.iter().take(x).map(|c| c.id).collect();
        let candidates: Vec<(CardId, String)> = hand.iter().map(|c| (c.id, c.definition.name.to_string())).collect();
        let mut cursor = 0;
        let Some(mut chosen) = self.ask_seat_cards_logged(
            &mut cursor,
            seat,
            format!("Choose {x} cards from your hand"),
            source,
            candidates,
            x as u32,
            x as u32,
            crate::decision::PickValue::Cost,
            effect,
            auto.clone(),
        ) else {
            return Ok(());
        };
        // Exactly X: a short answer is topped up from the headless order.
        for id in auto {
            if chosen.len() >= x {
                break;
            }
            if !chosen.contains(&id) {
                chosen.push(id);
            }
        }
        let spells: Vec<&crate::card::CardInstance> = self.players[seat]
            .hand
            .iter()
            .filter(|c| chosen.contains(&c.id) && !c.definition.is_land())
            .collect();
        if spells.is_empty() {
            self.clear_answer_log();
            return Ok(());
        }
        let best = Self::best_card_to_take(spells.iter().copied());
        let candidates: Vec<(CardId, String)> = spells.iter().map(|c| (c.id, c.definition.name.to_string())).collect();
        let Some(pick) = self.ask_seat_cards_logged(
            &mut cursor,
            ctx.controller,
            "You may cast one of them without paying its mana cost".into(),
            source,
            candidates,
            0,
            1,
            crate::decision::PickValue::Gain,
            effect,
            best.into_iter().collect(),
        ) else {
            return Ok(());
        };
        self.clear_answer_log();
        let Some(id) = pick.first().copied() else { return Ok(()) };
        let r = self.may_cast_free(id, Zone::Hand, ctx, events);
        // A parked cast resumes under the spell's own targets: pin the card.
        super::rewrap_parked(&mut self.suspend_signal, |carried| Effect::BindTargetObjects {
            ids: vec![id],
            body: Box::new(carried),
        });
        r
    }

    /// `Effect::ExileTopMayCastFreeIfNonland`.
    pub(super) fn exile_top_may_cast_free_if_nonland(
        &mut self,
        who: &PlayerRef,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(seat) = self.resolve_player(who, ctx) else { return Ok(()) };
        let Some((id, land)) = self.players[seat].library.first().map(|c| (c.id, c.definition.is_land())) else {
            return Ok(());
        };
        self.move_card_to(id, &crate::effect::ZoneDest::Exile, ctx, events);
        if land || !self.exile.iter().any(|c| c.id == id) {
            return Ok(());
        }
        self.may_cast_free(id, Zone::Exile, ctx, events)
    }

    /// `Effect::ExileTopOfEachLibraryMayPlayForLife`.
    pub(super) fn exile_top_of_each_library_may_play_for_life(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let mut exiled = Vec::new();
        for seat in 0..self.players.len() {
            if !self.players[seat].is_alive() {
                continue;
            }
            if let Some(id) = self.players[seat].library.first().map(|c| c.id) {
                self.move_card_to(id, &crate::effect::ZoneDest::Exile, ctx, events);
                exiled.push(Target::Permanent(id));
            }
        }
        if exiled.is_empty() {
            return Ok(());
        }
        let n = exiled.len() as u8;
        let c = EffectContext { targets: exiled, ..ctx.clone() };
        for slot in 0..n {
            self.run_effect(
                &Effect::GrantMayPlayForLife { what: Selector::Target(slot), duration: MayPlayDuration::EndOfThisTurn },
                &c,
                events,
            )?;
            // "You may play one of those cards."
            self.run_effect(&Effect::OneCastAmongGranted { what: Selector::Target(slot) }, &c, events)?;
        }
        Ok(())
    }

    /// `Effect::ManifestTopOfLibraryUnderYou` — CR 701.34 with the card's
    /// owner and the manifesting player apart.
    pub(super) fn manifest_top_of_library_under_you(
        &mut self,
        who: &PlayerRef,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(seat) = self.resolve_player(who, ctx) else { return Ok(()) };
        let Some(id) = self.players[seat].library.first().map(|c| c.id) else { return Ok(()) };
        // Through `manifest_card`: a card that stays in the library (the board
        // bound, a replacement) is face up again (audit pod seed 2814860).
        self.manifest_card(id, ctx.controller, ctx, events);
        Ok(())
    }

    /// `Effect::RedealLandsAtRandom` (Gerrymandering): a token land is no card, and goes for good.
    pub(super) fn redeal_lands_at_random(&mut self, ctx: &EffectContext, events: &mut Vec<GameEvent>) -> Result<(), GameError> {
        use rand::seq::SliceRandom;
        let lands: Vec<(CardId, usize, bool)> = self
            .battlefield
            .iter()
            .filter(|c| self.is_land_now(c))
            .map(|c| (c.id, c.controller, c.is_token))
            .collect();
        let all = lands.iter().map(|l| l.0).collect();
        self.run_effect(&Effect::Exile { what: Selector::ExactObjects(all) }, ctx, events)?;
        let mut cards: Vec<CardId> = lands.iter().filter(|l| !l.2).map(|l| l.0).collect();
        cards.retain(|id| self.exile.iter().any(|c| c.id == *id));
        cards.shuffle(&mut self.rng.draw());
        for seat in self.apnap_sort(self.living_seats().collect()) {
            let share = lands.iter().filter(|l| l.1 == seat && !l.2).count().min(cards.len());
            let dealt = cards.drain(..share).collect();
            let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(seat), tapped: false };
            self.run_effect(&Effect::Move { what: Selector::ExactObjects(dealt), to: dest }, ctx, events)?;
        }
        Ok(())
    }

    /// `Effect::ExileUntilLesserMayCastFree` (Codie, Vociferous Codex).
    pub(super) fn exile_until_lesser_may_cast_free(
        &mut self,
        filter: &crate::card::SelectionRequirement,
        below: &crate::effect::Value,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use rand::seq::SliceRandom;
        let me = ctx.controller;
        let below = self.evaluate_value(below, ctx);
        let (mut found, mut rest) = (None, Vec::new());
        while found.is_none() {
            let Some(top) = self.players[me].library.first().map(|c| c.id) else { break };
            self.move_card_to(top, &ZoneDest::Exile, ctx, events);
            crate::game::exile_triggers::exiled_alone(events);
            let Some(card) = self.exile.iter().find(|c| c.id == top) else { break };
            if self.zone_mana_value(card) as i32 >= below || !self.evaluate_requirement_on_card(filter, card, me) {
                rest.push(top);
            } else {
                found = Some(top);
            }
        }
        if let Some(id) = found {
            let may = Effect::GrantMayPlay {
                what: Selector::ExactObjects(vec![id]),
                duration: MayPlayDuration::EndOfThisTurn,
                to_owner: false,
                exile_after: false,
                pay_own_cost: false,
                any_color: false,
            };
            self.run_effect(&may, ctx, events)?;
        }
        rest.shuffle(&mut self.rng.draw());
        let under = ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: crate::effect::LibraryPosition::Bottom };
        self.run_effect(&Effect::Move { what: Selector::ExactObjects(rest), to: under }, ctx, events)
    }
}
