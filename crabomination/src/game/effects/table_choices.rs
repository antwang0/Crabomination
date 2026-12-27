//! Multiplayer table effects where each player makes their own choice:
//! Archfiend of Depravity, Dredge the Mire, Explosion of Riches, Scythe
//! Specter. Each asks every seat first (log-replayed, so a prompting seat can
//! suspend), clears the answer log, then acts.

use crate::card::{CardId, SelectionRequirement};
use crate::decision::{OptionalKind, PickValue};
use crate::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crate::game::effects::{EffectContext, EntityRef};
use crate::game::types::GameEvent;
use crate::game::{GameError, GameState};

impl GameState {
    /// `Effect::SacrificeAllButN` — each player names the matching permanents
    /// they keep, up to `keep` (the engine's default keeps the best), then all
    /// the others are sacrificed at once.
    pub(super) fn sacrifice_all_but_n(
        &mut self,
        who: &Selector,
        keep: &Value,
        filter: &SelectionRequirement,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let keep = self.evaluate_value(keep, ctx).max(0) as usize;
        let seats: Vec<usize> = self
            .resolve_selector(who, ctx)
            .into_iter()
            .filter_map(|e| if let EntityRef::Player(p) = e { Some(p) } else { None })
            .collect();
        let source = ctx.source.unwrap_or(CardId(0));
        let (mut cursor, mut doomed) = (0usize, Vec::new());
        for p in seats {
            if self.sacrifice_shielded(ctx, p) {
                continue;
            }
            let have = self.sacrifice_candidates(p, filter, ctx.source);
            let worst = self.auto_pick_sacrifices(&have, have.len().saturating_sub(keep), ctx.source, false, false);
            let best: Vec<CardId> = have.iter().copied().filter(|id| !worst.contains(id)).collect();
            let kept = if self.seat_prompts(p) && have.len() > keep {
                let named = self.card_id_names(&have);
                let prompt = format!("Choose up to {keep} to keep");
                match self.ask_seat_cards_logged(
                    &mut cursor, p, prompt, source, named, 0, keep as u32, PickValue::Gain, effect, best,
                ) {
                    Some(kept) => kept,
                    None => return Ok(()),
                }
            } else {
                best
            };
            doomed.extend(have.into_iter().filter(|id| !kept.contains(id)).map(|id| (id, p)));
        }
        self.clear_answer_log();
        self.sacrifice_together(doomed, ctx, events);
        Ok(())
    }

    /// CR 101.4 — each of `seats` in turn chooses `n` permanents for every
    /// `(n, filter)` of `wants`, no permanent twice, then everything chosen is
    /// sacrificed at once. As many wants are met as can be: with one artifact
    /// land and a plain land, "an artifact and a land" takes both.
    pub(super) fn seats_sacrifice(
        &mut self,
        seats: Vec<usize>,
        wants: &[(usize, &SelectionRequirement)],
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let source = ctx.source.unwrap_or(CardId(0));
        let (mut cursor, mut doomed) = (0usize, Vec::<(CardId, usize)>::new());
        for p in seats {
            if self.sacrifice_shielded(ctx, p) {
                continue;
            }
            let fits: Vec<Vec<CardId>> =
                wants.iter().map(|(_, f)| self.sacrifice_candidates(p, f, ctx.source)).collect();
            let mut taken: Vec<CardId> = Vec::new();
            for (i, (n, _)) in wants.iter().enumerate() {
                let mut open: Vec<CardId> = fits[i].iter().copied().filter(|id| !taken.contains(id)).collect();
                // Not one a later want can't do without.
                let reach = most_matched(&fits[i + 1..], &taken);
                if reach > 0 {
                    let free: Vec<CardId> = open
                        .iter()
                        .copied()
                        .filter(|id| {
                            taken.push(*id);
                            let kept = most_matched(&fits[i + 1..], &taken) == reach;
                            taken.pop();
                            kept
                        })
                        .collect();
                    if free.is_empty() {
                        continue;
                    }
                    open = free;
                }
                let n = (*n).min(open.len());
                if n == 0 {
                    continue;
                }
                let auto = self.auto_pick_sacrifices(&open, n, ctx.source, false, false);
                let mut picks = if open.len() > n && self.seat_prompts(p) {
                    let named = self.card_id_names(&open);
                    let prompt = if n == 1 { "Choose a permanent to sacrifice".into() } else { format!("Choose {n} permanents to sacrifice") };
                    match self.ask_seat_cards_logged(
                        &mut cursor, p, prompt, source, named, n as u32, n as u32, PickValue::Cost, effect, auto.clone(),
                    ) {
                        Some(picks) => picks,
                        None => return Ok(()),
                    }
                } else {
                    auto.clone()
                };
                for id in auto {
                    if picks.len() < n && !picks.contains(&id) {
                        picks.push(id);
                    }
                }
                taken.extend(picks);
            }
            doomed.extend(taken.into_iter().map(|id| (id, p)));
        }
        self.clear_answer_log();
        self.sacrifice_together(doomed, ctx, events);
        Ok(())
    }

    /// `Effect::EachCreatureSacrificedUnlessLife` (Killing Wave) — APNAP, each
    /// player names the creatures they pay X life to keep (CR 119.4: no more
    /// than their life covers; a bot keeps its costliest while that leaves it
    /// above X), then the life is paid and the rest are sacrificed together.
    pub(super) fn each_creature_pay_life_or_sacrifice(
        &mut self,
        amount: &Value,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let x = self.evaluate_value(amount, ctx).max(0);
        let source = ctx.source.unwrap_or(CardId(0));
        let seats = self.apnap_sort(self.living_seats().collect());
        let mut cursor = 0usize;
        let mut plans: Vec<(usize, Vec<CardId>, Vec<CardId>)> = Vec::new();
        for q in seats {
            let mut creatures: Vec<(CardId, String, u32)> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == q && self.computed_is_creature(c))
                .map(|c| (c.id, c.definition.name.to_string(), c.definition.cost.cmc()))
                .collect();
            if creatures.is_empty() {
                continue;
            }
            let all: Vec<CardId> = creatures.iter().map(|c| c.0).collect();
            if x == 0 {
                plans.push((q, all.clone(), all));
                continue;
            }
            let life = self.effective_life(q);
            let affordable = (life.max(0) / x) as usize;
            if affordable == 0 {
                plans.push((q, Vec::new(), all));
                continue;
            }
            creatures.sort_by_key(|c| (std::cmp::Reverse(c.2), c.0.0));
            let auto: Vec<CardId> =
                creatures.iter().take(((life - 1).max(0) / x) as usize).map(|c| c.0).collect();
            let named = creatures.iter().map(|(id, n, _)| (*id, n.clone())).collect();
            let Some(keep) = self.ask_seat_cards_logged(
                &mut cursor,
                q,
                format!("Pay {x} life for each creature to keep"),
                source,
                named,
                0,
                affordable.min(all.len()) as u32,
                PickValue::Gain,
                effect,
                auto,
            ) else {
                return Ok(());
            };
            plans.push((q, keep, all));
        }
        self.clear_answer_log();
        for (q, keep, _) in &plans {
            self.pay_life_cost(*q, (x as u32).saturating_mul(keep.len() as u32));
        }
        let doomed = plans
            .into_iter()
            .flat_map(|(q, keep, all)| all.into_iter().filter(move |id| !keep.contains(id)).map(move |id| (id, q)))
            .collect();
        self.sacrifice_together(doomed, ctx, events);
        Ok(())
    }

    /// `Effect::EachOpponentChoosesFromGraveyard` — APNAP, each opponent
    /// names one matching card in their own graveyard (a bot gives up its
    /// least valuable), then all the picks move to `to` together.
    pub(super) fn each_opponent_chooses_from_graveyard(
        &mut self,
        filter: &SelectionRequirement,
        to: &ZoneDest,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let seats = self.apnap_sort(self.opponents_of(ctx.controller));
        self.seats_choose_from_graveyard(seats, filter, to, effect, ctx, events)
    }

    /// The walk behind `EachOpponentChoosesFromGraveyard` and
    /// `PlayerChoosesFromGraveyard`: each of `seats` (APNAP) gives up its
    /// least valuable `filter` match, then the picks move to `to` together.
    pub(super) fn seats_choose_from_graveyard(
        &mut self,
        seats: Vec<usize>,
        filter: &SelectionRequirement,
        to: &ZoneDest,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0usize;
        let mut picks: Vec<CardId> = Vec::new();
        for q in seats {
            let mut cands: Vec<(CardId, String, u32, i32)> = self.players[q]
                .graveyard
                .iter()
                .filter(|c| self.evaluate_requirement_on_card(filter, c, me))
                .map(|c| (c.id, c.definition.name.to_string(), c.definition.cost.cmc(), c.definition.power))
                .collect();
            if cands.is_empty() {
                continue;
            }
            cands.sort_by_key(|&(id, _, mv, pw)| (mv, pw, id.0));
            let auto = vec![cands[0].0];
            let named = cands.iter().map(|(id, n, _, _)| (*id, n.clone())).collect();
            let Some(ids) = self.ask_seat_cards_logged(
                &mut cursor,
                q,
                "Choose a card in your graveyard for your opponent's spell".into(),
                source,
                named,
                1,
                1,
                PickValue::Cost,
                effect,
                auto,
            ) else {
                return Ok(());
            };
            picks.extend(ids.first().copied());
        }
        self.clear_answer_log();
        if picks.is_empty() {
            return Ok(());
        }
        self.run_effect(&Effect::Move { what: Selector::ExactObjects(picks), to: to.clone() }, ctx, events)
    }

    /// `Effect::EachOtherPlayerMayDraw` — every other player, APNAP, may draw
    /// a card; `per_draw` runs under the resolving controller for each draw.
    pub(super) fn each_other_player_may_draw(
        &mut self,
        per_draw: &Effect,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let seats: Vec<usize> =
            self.apnap_sort(self.living_seats().filter(|&q| q != me && self.may_choose_to_draw(q, 1)).collect());
        let mut cursor = 0usize;
        let mut drawers = Vec::new();
        for q in seats {
            let Some(yes) = self.ask_seat_bool(
                &mut cursor,
                q,
                "Draw a card?".into(),
                source,
                effect,
                OptionalKind::MayBody,
            ) else {
                return Ok(());
            };
            if yes {
                drawers.push(q);
            }
        }
        self.clear_answer_log();
        for q in drawers {
            // "For each player who does": a skipped or replaced draw is none.
            let drawn = self.players[q].cards_drawn_this_turn;
            self.draw_n(q, 1, events);
            if self.players[q].cards_drawn_this_turn > drawn {
                self.run_effect(per_draw, ctx, events)?;
            }
        }
        Ok(())
    }

    /// `Effect::GreatestDiscardersLoseLife` — of this resolution's discards,
    /// each owner of one with the greatest mana value loses that much.
    pub(super) fn greatest_discarders_lose_life(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let discards: Vec<(usize, u32)> = self
            .scratch
            .discarded_card_ids_this_resolution
            .iter()
            .filter_map(|&id| {
                let owner = self.find_card_owner(id)?;
                Some((owner, self.find_card_anywhere(id)?.definition.cost.cmc()))
            })
            .collect();
        let Some(top) = discards.iter().map(|&(_, mv)| mv).max() else { return Ok(()) };
        if top == 0 {
            return Ok(());
        }
        let mut losers: Vec<usize> = discards.iter().filter(|&&(_, mv)| mv == top).map(|&(p, _)| p).collect();
        losers.sort_unstable();
        losers.dedup();
        for p in losers {
            self.run_effect(
                &Effect::LoseLife { who: Selector::Player(PlayerRef::Seat(p)), amount: Value::Const(top as i32) },
                ctx,
                events,
            )?;
        }
        Ok(())
    }

    /// `Effect::EachPlayerChoosesWarOrPeace` — APNAP, each seat picks; a
    /// prompting seat is asked "War?", a bot takes war for the source's
    /// controller and peace otherwise. Stamped by seat on the source.
    pub(super) fn each_player_chooses_war_or_peace(
        &mut self,
        effect: &Effect,
        ctx: &EffectContext,
    ) -> Result<(), GameError> {
        let Some(src) = ctx.source else { return Ok(()) };
        let seats = self.apnap_sort(self.living_seats().collect());
        let mut cursor = 0usize;
        let mut picks: Vec<(usize, u8)> = Vec::new();
        for q in seats {
            let war = if self.seat_prompts(q) {
                let Some(b) = self.ask_seat_bool(
                    &mut cursor,
                    q,
                    "Choose war (+3/+0 to your creatures)? No chooses peace (+0/+3).".into(),
                    src,
                    effect,
                    OptionalKind::MayBody,
                ) else {
                    return Ok(());
                };
                b
            } else {
                q == ctx.controller
            };
            picks.push((q, u8::from(!war)));
        }
        self.clear_answer_log();
        let n = self.players.len();
        if let Some(c) = self.battlefield_find_mut(src) {
            let mut stamp = vec![2u8; n];
            for (q, v) in picks {
                stamp[q] = v;
            }
            c.modes_chosen = stamp;
        }
        Ok(())
    }

    /// `Effect::EachOpponentSacrificesSharingTypeWith` — the card types of
    /// `what` (its last-known characteristics) become the sacrifice filter.
    pub(super) fn each_opponent_sacrifices_sharing_type_with(
        &mut self,
        what: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(id) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_card_id()) else {
            return Ok(());
        };
        let types: Vec<crate::card::CardType> = self
            .lki_snapshot(id)
            .map(|c| c.definition.card_types.clone())
            .or_else(|| self.find_card_anywhere(id).map(|c| c.definition.card_types.clone()))
            .unwrap_or_default();
        let Some(filter) = types
            .into_iter()
            .map(SelectionRequirement::HasCardType)
            .reduce(|a, b| a.or(b))
        else {
            return Ok(());
        };
        self.run_effect(
            &Effect::Sacrifice { who: Selector::Player(PlayerRef::EachOpponent), count: Value::ONE, filter },
            ctx,
            events,
        )
    }

    /// Cumulative upkeep's "put `per` cards from a single graveyard on the
    /// bottom of their owner's library", `times` over (Jötun Grunt). Paid only
    /// when every installment can be; each takes an opponent's graveyard
    /// first (the fullest), your own last, and its highest-mana-value cards.
    pub(crate) fn pay_graveyard_cards_to_bottom(
        &mut self,
        payer: usize,
        per: usize,
        times: usize,
        events: &mut Vec<crate::game::GameEvent>,
    ) -> bool {
        let per = per.max(1);
        let capacity: usize = self.living_seats().map(|s| self.players[s].graveyard.len() / per).sum();
        if capacity < times {
            return false;
        }
        for _ in 0..times {
            let Some(seat) = self
                .living_seats()
                .filter(|&s| self.players[s].graveyard.len() >= per)
                .max_by_key(|&s| (s != payer, self.players[s].graveyard.len(), std::cmp::Reverse(s)))
            else {
                return false;
            };
            let mut ids: Vec<(CardId, u32)> =
                self.players[seat].graveyard.iter().map(|c| (c.id, c.definition.cost.cmc())).collect();
            ids.sort_by_key(|&(id, mv)| (std::cmp::Reverse(mv), id.0));
            for (id, _) in ids.into_iter().take(per) {
                if let Some(card) = Self::take_card(&mut self.players[seat].graveyard, id) {
                    self.players[seat].library.push(card);
                    self.note_left_graveyard(seat, id, events);
                }
            }
        }
        true
    }

    /// "A player chosen at random" among the living seats (`PlayerRef::RandomPlayer`).
    pub(crate) fn random_living_seat(&self) -> Option<usize> {
        use rand::RngExt;
        let seats: smallvec::SmallVec<[usize; 8]> = self.living_seats().collect();
        (!seats.is_empty()).then(|| seats[self.rng.draw().random_range(0..seats.len())])
    }
}

/// How many of `sets` can each be given a permanent of its own, none of them
/// one of `taken`.
fn most_matched(sets: &[Vec<CardId>], taken: &[CardId]) -> usize {
    fn seat(i: usize, sets: &[Vec<CardId>], seen: &mut Vec<CardId>, held: &mut Vec<(CardId, usize)>) -> bool {
        for &id in &sets[i] {
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let at = held.iter().position(|(h, _)| *h == id);
            if at.is_none_or(|k| seat(held[k].1, sets, seen, held)) {
                match at {
                    Some(k) => held[k].1 = i,
                    None => held.push((id, i)),
                }
                return true;
            }
        }
        false
    }
    let mut held = Vec::new();
    (0..sets.len()).filter(|&i| seat(i, sets, &mut taken.to_vec(), &mut held)).count()
}
