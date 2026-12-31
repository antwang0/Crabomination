//! "You may cast [a spell] from your hand without paying its mana cost. If
//! you don't, …" — the shared body behind Kellan, the Kid and Baral and Kari
//! Zev — and its siblings from other zones: one card from exile (Goliath
//! Daydreamer) and up to N from hand and graveyard under a total mana value
//! (Invoke Calamity).

use super::{EffectContext, PickValue};
use crate::card::{CardId, CardInstance};
use crate::effect::{Effect, Selector};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent, StackItem, Target};

impl GameState {
    /// Offer the controller one hand card castable as `fits` says (a headless seat
    /// takes the highest mana value), cast it free, else run `else_`.
    pub(super) fn may_cast_from_hand_free(
        &mut self,
        fits: crate::card::SelectionRequirement,
        prompt: &str,
        else_: &Effect,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let hand = &self.players[me].hand;
        let candidates = self.castable_among(hand.iter(), &fits, me);
        let auto = hand
            .iter()
            .filter(|c| candidates.iter().any(|(id, _)| *id == c.id))
            .max_by_key(|c| c.definition.cost.cmc())
            .map(|c| vec![c.id])
            .unwrap_or_default();
        let picked = if candidates.is_empty() {
            Vec::new()
        } else {
            let Some(p) = self.choose_up_to_cards(
                me,
                prompt.into(),
                ctx.source.unwrap_or(CardId(0)),
                candidates,
                1,
                PickValue::Gain,
                effect,
                auto,
            ) else {
                return Ok(());
            };
            p
        };
        let Some(pick) = picked.first().copied() else { return self.run_effect(else_, ctx, events) };
        self.cast_picked_free(pick, crate::card::Zone::Hand, false, Some(fits), ctx, events)?;
        // "If you don't": a pick that couldn't be cast is not cast. Asked again
        // once a parked cast has settled.
        let cast = crate::effect::Predicate::EntityMatches {
            what: Selector::ExactObjects(vec![pick]),
            filter: crate::card::SelectionRequirement::IsSpellOnStack,
        };
        let rider = Effect::If { cond: cast, then: Box::new(Effect::Noop), else_: Box::new(else_.clone()) };
        if super::splice_after_suspend(&mut self.suspend_signal, || rider.clone()) {
            return Ok(());
        }
        self.run_effect(&rider, ctx, events)
    }
}

impl GameState {
    /// Cmdr. Troi — `who` may cast a nonland card from their own hand for
    /// free (CR 608.2g: timing is ignored); then `if_cast` runs as the
    /// controller with `Target(0)` on that spell, else `else_`.
    pub(super) fn player_may_cast_from_hand_free(
        &mut self,
        who: &crate::effect::PlayerRef,
        if_cast: &Effect,
        else_: &Effect,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(seat) = self.resolve_player(who, ctx) else { return Ok(()) };
        if !self.players.get(seat).is_some_and(|p| p.is_alive()) {
            return Ok(());
        }
        let hand = &self.players[seat].hand;
        let eligible = |c: &&CardInstance| !c.definition.is_land();
        let candidates: Vec<(CardId, String)> =
            hand.iter().filter(eligible).map(|c| (c.id, c.definition.name.to_string())).collect();
        let auto: Vec<CardId> =
            hand.iter().filter(eligible).max_by_key(|c| c.definition.cost.cmc()).map(|c| c.id).into_iter().collect();
        let picked = if candidates.is_empty() {
            Vec::new()
        } else {
            let Some(p) = self.choose_up_to_cards(
                seat,
                "Cast a spell from your hand for free?".into(),
                ctx.source.unwrap_or(CardId(0)),
                candidates,
                1,
                PickValue::Gain,
                effect,
                auto,
            ) else {
                return Ok(());
            };
            p
        };
        let Some(pick) = picked.first().copied() else { return self.run_effect(else_, ctx, events) };
        let cast_ctx = EffectContext { controller: seat, targets: vec![Target::Permanent(pick)], ..ctx.clone() };
        self.cast_picked_free(pick, crate::card::Zone::Hand, false, Some(crate::card::SelectionRequirement::Any), &cast_ctx, events)?;
        // A UI caster's target pick parks the cast; the rider waits for it.
        let rider = || Effect::If {
            cond: crate::effect::Predicate::EntityMatches {
                what: Selector::ExactObjects(vec![pick]),
                filter: crate::card::SelectionRequirement::IsSpellOnStack,
            },
            then: Box::new(Effect::BindTargetObjects { ids: vec![pick], body: Box::new(if_cast.clone()) }),
            else_: Box::new(else_.clone()),
        };
        if super::splice_after_suspend(&mut self.suspend_signal, rider) {
            return Ok(());
        }
        let cast = self.stack.iter().any(|si| matches!(si, StackItem::Spell { card, .. } if card.id == pick));
        if !cast {
            return self.run_effect(else_, ctx, events);
        }
        self.run_effect(if_cast, &EffectContext { targets: vec![Target::Permanent(pick)], ..ctx.clone() }, events)
    }

    /// Anrakyr the Traveller — offer one `filter` card from the controller's
    /// hand or graveyard whose mana value their life can cover (CR 119.4),
    /// cast it without paying its mana cost and bill that much life instead.
    /// A headless seat takes the costliest card that leaves it above 5 life.
    pub(super) fn may_cast_for_life(
        &mut self,
        filter: &crate::card::SelectionRequirement,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::card::Zone;
        let me = ctx.controller;
        let life = self.life_to_pay(me);
        let pl = &self.players[me];
        let eligible: Vec<(CardId, u32, Zone)> = pl
            .hand
            .iter()
            .map(|c| (c, Zone::Hand))
            .chain(pl.graveyard.iter().map(|c| (c, Zone::Graveyard)))
            .filter(|(c, _)| !c.definition.is_land() && self.evaluate_requirement_on_card(filter, c, me))
            .map(|(c, z)| (c.id, c.definition.cost.cmc(), z))
            .filter(|(_, mv, _)| i64::from(*mv) <= i64::from(life))
            .collect();
        if eligible.is_empty() {
            return Ok(());
        }
        let candidates: Vec<(CardId, String)> = eligible
            .iter()
            .filter_map(|(id, _, _)| self.find_card_anywhere(*id).map(|c| (*id, c.definition.name.to_string())))
            .collect();
        let auto = eligible
            .iter()
            .filter(|(_, mv, _)| i64::from(life) - i64::from(*mv) > 5)
            .max_by_key(|(_, mv, _)| *mv)
            .map(|(id, _, _)| vec![*id])
            .unwrap_or_default();
        let Some(picked) = self.choose_up_to_cards(
            me,
            "Cast which spell by paying life equal to its mana value?".into(),
            ctx.source.unwrap_or(CardId(0)),
            candidates,
            1,
            PickValue::Gain,
            effect,
            auto,
        ) else {
            return Ok(());
        };
        let Some(&(id, mv, zone)) = picked.first().and_then(|p| eligible.iter().find(|(id, _, _)| id == p)) else {
            return Ok(());
        };
        let Some(def) = self.find_card_anywhere(id).map(|c| c.definition.arc()) else { return Ok(()) };
        let auto_target = self.auto_target_for_effect_avoiding(&def.effect, me, Some(id));
        let cast = self.cast_card_for_free(me, id, zone, auto_target, vec![], None, None, false)?;
        events.extend(cast);
        // A cast a lock or an unreachable target forbade costs nothing.
        if self.find_card_zone(id) != Some(zone) {
            self.pay_life_cost(me, mv);
        }
        Ok(())
    }
}

impl GameState {
    /// `Effect::CastExiledFreeAsking` — the logged yes of a suspended exiled
    /// free-cast offer, then the cast with slot 0's target named by `player`
    /// (CR 601.2c), the engine's pick leading the ballot. A logged no (the
    /// decline already ran) or a card no longer in exile does nothing.
    pub(super) fn cast_exiled_free_asking(
        &mut self,
        card: CardId,
        player: usize,
        to_hand: bool,
        fits: Option<&crate::card::SelectionRequirement>,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::decision::DecisionAnswer;
        let yes = matches!(self.scratch.resolution_answer_log.first(), Some(DecisionAnswer::Bool(true)));
        if !yes || !self.exile.iter().any(|c| c.id == card) {
            self.clear_answer_log();
            return Ok(());
        }
        let Some(spell) = self.find_card_anywhere(card).cloned() else {
            self.clear_answer_log();
            return Ok(());
        };
        let mut cursor = 1;
        let zone = crate::card::Zone::Exile;
        let Some(face) = self.ask_free_face(&mut cursor, &spell, player, zone, fits, effect) else { return Ok(()) };
        let shown = face.as_ref().map_or(&spell, |f| &f.shown);
        let kicked = if face.is_none() {
            let midway = crate::game::midway::Midway::free(player, zone, false);
            let Some(done) = self.offer_extra(&mut cursor, shown, &midway, effect, events) else { return Ok(()) };
            done
        } else {
            false
        };
        let aim = if kicked {
            None
        } else {
            let Some(aim) = self.ask_cast_aim(&mut cursor, shown, player, 0, effect) else { return Ok(()) };
            aim
        };
        self.clear_answer_log();
        if let Some(aim) = aim {
            events.extend(self.wearing(card, face, |g| g.cast_card_aimed(player, card, zone, aim, None, false))?);
        }
        // CR 702.85a / 701.57a — a yes the cast couldn't honour is a card not cast.
        if self.exile.iter().any(|c| c.id == card) {
            use crate::game::types::MayCastDecline::{ToBottom, ToHand};
            self.decline_exiled_cast(card, if to_hand { ToHand } else { ToBottom });
        }
        Ok(())
    }

    /// CR 601.2c — slot 0's target for `spell`, cast by `player` as an effect
    /// resolves: their pick, the engine's leading the ballot. Outer `None` is a
    /// suspend.
    pub(crate) fn ask_free_cast_target(
        &mut self,
        cursor: &mut usize,
        spell: &crate::card::CardInstance,
        player: usize,
        effect: &Effect,
    ) -> Option<Option<Target>> {
        let def = spell.definition.arc();
        let auto = self.auto_target_for_spell(spell, player);
        let target = if def.effect.requires_target() {
            let mut legal = self.enumerate_legal_targets_with_source(&def.effect, player, Some(spell.id));
            legal.retain(|t| *t != Target::Permanent(spell.id) && self.spell_target_legal(spell, player, t).is_ok());
            if let Some(a) = auto.clone() {
                legal.retain(|t| *t != a);
                legal.insert(0, a);
            }
            if legal.is_empty() {
                auto
            } else {
                let name = def.name.to_string();
                let prompt = format!("Choose a target for {name}");
                Some(self.ask_seat_target_logged(cursor, player, prompt, spell.id, legal, effect)?)
            }
        } else {
            None
        };
        Some(target)
    }

    /// Offer the controller one of `candidates` (a headless seat takes the
    /// first) and cast it from `zone` without paying its mana cost, during
    /// this resolution.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn may_cast_one_free(
        &mut self,
        candidates: Vec<(CardId, String)>,
        zone: crate::card::Zone,
        exile_after: bool,
        source: CardId,
        fits: crate::card::SelectionRequirement,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(first) = candidates.first().map(|(id, _)| *id) else { return Ok(()) };
        let Some(picked) = self.choose_up_to_cards(
            ctx.controller,
            "Cast which card without paying its mana cost?".to_string(),
            source,
            candidates,
            1,
            PickValue::Gain,
            effect,
            vec![first],
        ) else {
            return Ok(());
        };
        let Some(pick) = picked.first().copied() else { return Ok(()) };
        self.cast_picked_free(pick, zone, exile_after, Some(fits), ctx, events)
    }

    /// `Effect::CastUpToFreeFromHandAndGraveyard` (Invoke Calamity): one pick
    /// of up to `count` matching hand and graveyard cards, kept in pick order
    /// while their total mana value stays within `cap` (a headless seat takes
    /// the costliest that fit), then each is cast free and exiled instead of
    /// going to the graveyard. `kaya`: face-up exiled cards the caster owns
    /// join the pool and nothing is exiled after (Kaya the Inexorable's
    /// emblem).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cast_up_to_free_from_hand_and_graveyard(
        &mut self,
        count: u32,
        filter: &crate::card::SelectionRequirement,
        cap: u32,
        kaya: bool,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let pool: Vec<(CardId, u32, crate::card::Zone)> = self.players[me]
            .hand
            .iter()
            .map(|c| (c, crate::card::Zone::Hand))
            .chain(self.players[me].graveyard.iter().map(|c| (c, crate::card::Zone::Graveyard)))
            .chain(
                self.exile
                    .iter()
                    .filter(|c| kaya && c.owner == me && !c.face_down)
                    .map(|c| (c, crate::card::Zone::Exile)),
            )
            .filter(|(c, _)| Some(c.id) != ctx.source)
            .filter(|(c, zone)| {
                let front = c.definition.cost.cmc() <= cap
                    && self.evaluate_requirement_on_card(filter, c, me)
                    && !self.resolution_cast_locked(me, c);
                let within = filter.clone().and(crate::card::SelectionRequirement::ManaValueAtMost(cap));
                front || (count == 1 && self.has_free_face(c.id, me, *zone, &within))
            })
            .map(|(c, z)| (c.id, c.definition.cost.cmc().min(cap), z))
            .collect();
        if pool.is_empty() {
            return Ok(());
        }
        // Kept in order while the running total fits; a pick that would
        // overshoot is skipped.
        let fit = |ids: &[CardId]| {
            let mut total = 0u32;
            let mut kept = Vec::new();
            for id in ids {
                let Some(mv) = pool.iter().find(|p| p.0 == *id).map(|p| p.1) else { continue };
                if kept.len() < count as usize && total + mv <= cap {
                    total += mv;
                    kept.push(*id);
                }
            }
            kept
        };
        let mut by_mv: Vec<CardId> = pool.iter().map(|p| p.0).collect();
        by_mv.sort_by_key(|id| std::cmp::Reverse(pool.iter().find(|p| p.0 == *id).map_or(0, |p| p.1)));
        let auto = fit(&by_mv);
        // Hand, graveyard and exile cards: `card_id_names` names only
        // permanents, which left a scripted or UI seat no candidates.
        let candidates: Vec<(CardId, String)> = pool
            .iter()
            .filter_map(|p| self.find_card_anywhere(p.0).map(|c| (p.0, c.definition.name.to_string())))
            .collect();
        let Some(picked) = self.choose_up_to_cards(
            me,
            if kaya {
                "Cast a spell from your hand, graveyard or exile free?".to_string()
            } else {
                format!("Cast up to {count} spells with total mana value {cap} or less free")
            },
            source,
            candidates,
            count,
            PickValue::Gain,
            effect,
            auto,
        ) else {
            return Ok(());
        };
        let casts: Vec<(CardId, crate::card::Zone)> =
            fit(&picked).into_iter().filter_map(|id| pool.iter().find(|p| p.0 == id).map(|p| (id, p.2))).collect();
        // The total was reckoned by the fronts: no other face for a card with a cheaper one.
        let fits = || (count == 1).then(|| filter.clone().and(crate::card::SelectionRequirement::ManaValueAtMost(cap)));
        for (i, &(card, zone)) in casts.iter().enumerate() {
            self.cast_picked_free(card, zone, !kaya, fits(), ctx, events)?;
            if super::splice_after_suspend(&mut self.suspend_signal, || {
                Effect::seq(
                    casts[i + 1..]
                        .iter()
                        .map(|&(card, zone)| Effect::CastFreeNaming {
                            card,
                            player: me,
                            zone,
                            exile_after: !kaya,
                            fits: fits().map(Box::new),
                        })
                        .collect(),
                )
            }) {
                return Ok(());
            }
        }
        Ok(())
    }
}
