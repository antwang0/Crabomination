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
    /// Offer the controller one hand card `eligible` accepts (a headless seat
    /// takes the highest mana value), cast it free, else run `else_`.
    pub(super) fn may_cast_from_hand_free(
        &mut self,
        eligible: impl Fn(&CardInstance) -> bool,
        prompt: &str,
        else_: &Effect,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let hand = &self.players[me].hand;
        let candidates: Vec<(CardId, String)> =
            hand.iter().filter(|c| eligible(c)).map(|c| (c.id, c.definition.name.to_string())).collect();
        let auto = hand
            .iter()
            .filter(|c| eligible(c))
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
        if let Some(pick) = picked.first().copied() {
            return self.run_effect(
                &Effect::CastWithoutPayingImmediate {
                    what: Selector::Target(0),
                    source_zone: crate::card::Zone::Hand,
                    exile_after: false,
                    copy: false,
                    reduce_generic: 0,
                    pay_own_cost: false,
                },
                &EffectContext { targets: vec![Target::Permanent(pick)], ..ctx.clone() },
                events,
            );
        }
        self.run_effect(else_, ctx, events)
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
        self.run_effect(
            &Effect::CastWithoutPayingImmediate {
                what: Selector::Target(0),
                source_zone: crate::card::Zone::Hand,
                exile_after: false,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: false,
            },
            &EffectContext { controller: seat, targets: vec![Target::Permanent(pick)], ..ctx.clone() },
            events,
        )?;
        // A UI caster's target pick parked the cast; the copy rider is lost.
        if self.suspend_signal.is_some() {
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
        let life = self.players[me].life;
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
        let def = spell.definition.arc();
        let auto = self.auto_target_for_spell(&spell, player);
        let target = if def.effect.requires_target() {
            let filter = def.effect.target_filter_for_slot_in_mode(0, None).cloned();
            let mut legal: Vec<Target> = match &filter {
                Some(f) => self.with_frozen_layers(|s| {
                    s.battlefield
                        .iter()
                        .map(|c| Target::Permanent(c.id))
                        .chain((0..s.players.len()).map(Target::Player))
                        .filter(|t| {
                            s.evaluate_requirement_static(f, t, player, Some(card))
                                && s.spell_target_legal(&spell, player, t).is_ok()
                        })
                        .collect()
                }),
                None => Vec::new(),
            };
            if let Some(a) = auto.clone() {
                legal.retain(|t| *t != a);
                legal.insert(0, a);
            }
            if legal.is_empty() {
                auto
            } else {
                let mut cursor = 1;
                let name = def.name.to_string();
                match self.ask_seat_target_logged(&mut cursor, player, format!("Choose a target for {name}"), card, legal, effect) {
                    Some(t) => Some(t),
                    None => return Ok(()),
                }
            }
        } else {
            None
        };
        self.clear_answer_log();
        let cast = self.cast_card_for_free(player, card, crate::card::Zone::Exile, target, vec![], None, None, false)?;
        events.extend(cast);
        // CR 702.85a / 701.57a — a yes the cast couldn't honour is a card not cast.
        if self.exile.iter().any(|c| c.id == card) {
            use crate::game::types::MayCastDecline::{ToBottom, ToHand};
            self.decline_exiled_cast(card, if to_hand { ToHand } else { ToBottom });
        }
        Ok(())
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
        self.run_effect(
            &Effect::CastWithoutPayingImmediate {
                what: Selector::Target(0),
                source_zone: zone,
                exile_after,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: false,
            },
            &EffectContext { targets: vec![Target::Permanent(pick)], ..ctx.clone() },
            events,
        )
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
            .filter(|(c, _)| Some(c.id) != ctx.source && c.definition.cost.cmc() <= cap)
            .filter(|(c, _)| self.evaluate_requirement_on_card(filter, c, me))
            .map(|(c, z)| (c.id, c.definition.cost.cmc(), z))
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
        for id in fit(&picked) {
            let Some(zone) = pool.iter().find(|p| p.0 == id).map(|p| p.2) else { continue };
            self.run_effect(
                &Effect::CastWithoutPayingImmediate {
                    what: Selector::Target(0),
                    source_zone: zone,
                    exile_after: !kaya,
                    copy: false,
                    reduce_generic: 0,
                    pay_own_cost: false,
                },
                &EffectContext { targets: vec![Target::Permanent(id)], ..ctx.clone() },
                events,
            )?;
        }
        Ok(())
    }
}
