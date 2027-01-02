//! "Each player chooses a [filter] permanent they control, then sacrifices
//! (or: destroy) the rest" — Single Combat, Divine Reckoning, Deadly Vanity —
//! and its one-per-card-type sibling (Cataclysmic Gearhulk, Cataclysm, Tragic
//! Arrogance) — and Unstable Glyphbridge's "for each player, [you] choose a
//! creature with power 2 or less that player controls; destroy the rest".

use crate::card::{CardId, SelectionRequirement};
use crate::decision::PickValue;
use crate::effect::{Effect, Selector};
use crate::game::effects::{EffectContext, EntityRef};
use crate::game::types::GameEvent;
use crate::game::{GameError, GameState};

impl GameState {
    /// "Each player chooses a land they control of each basic land type" (Global
    /// Ruin, Planar Overlay), in APNAP order; one land may answer for several
    /// types. A headless seat spreads its picks when the chosen lands stay, and
    /// doubles them up when they go (`few`). `None` = suspended.
    fn a_land_of_each_basic_type(&mut self, few: bool, ctx: &EffectContext, effect: &Effect) -> Option<Vec<CardId>> {
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut all: Vec<CardId> = Vec::new();
        for seat in self.apnap_sort(self.living_seats().collect()) {
            let mut picked: Vec<CardId> = Vec::new();
            for land_type in crate::card::LandType::BASICS {
                let mut lands: Vec<(CardId, String)> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller == seat && self.permanent_has_land_type(c, land_type))
                    .map(|c| (c.id, c.definition.name.to_string()))
                    .collect();
                lands.sort_by_key(|(id, _)| picked.contains(id) != few);
                let Some(&(auto, _)) = lands.first() else { continue };
                let land = if lands.len() == 1 {
                    auto
                } else {
                    let prompt = format!("Choose a land for {land_type:?}");
                    let value = if few { PickValue::Cost } else { PickValue::Gain };
                    self.ask_seat_cards_logged(&mut cursor, seat, prompt, source, lands, 1, 1, value, effect, vec![auto])?
                        .first()
                        .copied()
                        .unwrap_or(auto)
                };
                if !picked.contains(&land) {
                    picked.push(land);
                }
            }
            all.append(&mut picked);
        }
        self.clear_answer_log();
        Some(all)
    }

    /// `Effect::EachPlayerReturnsALandOfEachBasicType`.
    pub(super) fn return_a_land_of_each_basic_type(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) {
        let Some(lands) = self.a_land_of_each_basic_type(true, ctx, effect) else { return };
        for id in lands {
            self.move_card_to(id, &crate::effect::ZoneDest::Hand(crate::effect::PlayerRef::OwnerOfMoved), ctx, events);
        }
    }

    /// `Effect::EachPlayerKeepsOneOfEachBasicTypeSacrificesRest`.
    pub(super) fn keep_a_land_of_each_basic_type(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) {
        let Some(kept) = self.a_land_of_each_basic_type(false, ctx, effect) else { return };
        let doomed: Vec<(CardId, usize)> = self
            .battlefield
            .iter()
            .filter(|c| !kept.contains(&c.id) && self.computed_has_card_type(c, crate::card::CardType::Land))
            .map(|c| (c.id, c.controller))
            .collect();
        self.sacrifice_together(doomed, ctx, events);
    }

    /// `Effect::EachPlayerKeepsOneSacrificeRest` — every resolved player
    /// picks their keeper in APNAP order (CR 101.4; a bot keeps its highest
    /// mana value), then the rest go at once (CR 608.2c).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn each_player_keeps_one(
        &mut self,
        who: &Selector,
        filter: &SelectionRequirement,
        (destroy, bounce, you_choose): (bool, bool, bool),
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let seats: Vec<usize> = self
            .resolve_selector(who, ctx)
            .into_iter()
            .filter_map(|e| match e {
                EntityRef::Player(p) => Some(p),
                _ => None,
            })
            .collect();
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut doomed: Vec<(usize, CardId)> = Vec::new();
        for p in seats {
            let mine: Vec<&crate::card::CardInstance> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p && self.evaluate_requirement_on_card(filter, c, p))
                .collect();
            if mine.is_empty() {
                continue;
            }
            // "For each player, you choose": the resolver keeps an
            // opponent's cheapest, its own (and a teammate's) priciest.
            let chooser = if you_choose { ctx.controller } else { p };
            let auto = if chooser != p && !self.same_team(chooser, p) {
                mine.iter().min_by_key(|c| c.definition.cost.cmc()).map(|c| c.id)
            } else {
                mine.iter().max_by_key(|c| c.definition.cost.cmc()).map(|c| c.id)
            };
            let ids: Vec<CardId> = mine.iter().map(|c| c.id).collect();
            // Past the board gate the keep is the biggest death minter (the
            // simulator's bound, not a rules choice: no human board nears it).
            let forced = if bounce { None } else { self.board_bound_keep(p, &ids) };
            let auto = forced.or(auto);
            let candidates: Vec<(CardId, String)> = mine
                .iter()
                .filter(|c| forced.is_none_or(|f| f == c.id))
                .map(|c| (c.id, c.definition.name.to_string()))
                .collect();
            let Some(picked) = self.ask_seat_cards_logged(
                &mut cursor,
                chooser,
                if chooser == p { "Choose the permanent you keep".into() } else { format!("Choose the permanent player {p} keeps") },
                source,
                candidates,
                1,
                1,
                PickValue::Gain,
                effect,
                auto.into_iter().collect(),
            ) else {
                return Ok(());
            };
            // The choice is mandatory: an empty answer keeps the bot's pick.
            let keep = picked.first().copied().or(auto);
            doomed.extend(ids.into_iter().filter(|id| Some(*id) != keep).map(|id| (p, id)));
        }
        self.clear_answer_log();
        if bounce {
            for (p, id) in doomed {
                let owner = self.battlefield_find(id).map_or(p, |c| c.owner);
                self.move_card_to(id, &crate::effect::ZoneDest::Hand(crate::effect::PlayerRef::Seat(owner)), ctx, events);
            }
        } else if destroy {
            self.destroy_together(doomed.into_iter().map(|(_, id)| id).collect(), false, events);
        } else {
            self.sacrifice_together(doomed.into_iter().map(|(p, id)| (id, p)).collect(), ctx, events);
        }
        Ok(())
    }

    /// `Effect::EachPlayerKeepsCreaturesTotalPower` (Destined Confrontation):
    /// each living seat, APNAP (CR 101.4), keeps any creatures whose total
    /// power is at most `max_power`; the rest are sacrificed at once. A
    /// headless seat keeps greedily by mana value; a pick over the cap is cut
    /// back in the order given.
    pub(super) fn each_player_keeps_creatures_total_power(
        &mut self,
        max_power: i32,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let source = ctx.source.unwrap_or(CardId(0));
        let seats = self.apnap_sort(self.living_seats().collect());
        let mut cursor = 0;
        let mut doomed: Vec<(usize, CardId)> = Vec::new();
        for p in seats {
            let mut mine: Vec<(u32, i32, CardId, String)> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p && self.computed_is_creature(c))
                .map(|c| (c.definition.cost.cmc(), self.effective_power(c), c.id, c.definition.name.to_string()))
                .collect();
            if mine.is_empty() {
                continue;
            }
            mine.sort_by_key(|(mv, _, id, _)| (std::cmp::Reverse(*mv), *id));
            let fit = |order: &mut dyn Iterator<Item = CardId>| -> Vec<CardId> {
                let mut total = 0;
                let mut kept = Vec::new();
                for id in order {
                    let Some(&(_, pw, _, _)) = mine.iter().find(|m| m.2 == id) else { continue };
                    if total + pw <= max_power && !kept.contains(&id) {
                        total += pw;
                        kept.push(id);
                    }
                }
                kept
            };
            let auto = fit(&mut mine.iter().map(|m| m.2));
            let n = mine.len() as u32;
            let Some(picked) = self.ask_seat_cards_logged(
                &mut cursor,
                p,
                format!("Choose creatures with total power {max_power} or less to keep"),
                source,
                mine.iter().map(|m| (m.2, m.3.clone())).collect(),
                0,
                n,
                PickValue::Gain,
                effect,
                auto,
            ) else {
                return Ok(());
            };
            // The whole pick's total, whatever the order: a negative power makes room (Destined Confrontation).
            let sum: i64 = mine.iter().filter(|m| picked.contains(&m.2)).map(|m| i64::from(m.1)).sum();
            let kept = if sum <= i64::from(max_power) { picked } else { fit(&mut picked.into_iter()) };
            doomed.extend(mine.iter().map(|m| m.2).filter(|id| !kept.contains(id)).map(|id| (p, id)));
        }
        self.clear_answer_log();
        self.sacrifice_together(doomed.into_iter().map(|(p, id)| (id, p)).collect(), ctx, events);
        Ok(())
    }

    /// `Effect::GainChosenBasicLandType` — the controller picks a basic land
    /// type (the mana it wants, as Terraformer picks), and each land `what`
    /// names gains it in addition to its other types (CR 305.7 doesn't apply:
    /// nothing is replaced).
    pub(super) fn gain_chosen_basic_land_type(
        &mut self,
        what: &Selector,
        duration: crate::effect::Duration,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Result<(), GameError> {
        use crate::game::layers::{AffectedPermanents, ContinuousEffect, Layer, Modification};
        let source = ctx.source.unwrap_or(CardId(0));
        let lands: Vec<CardId> = self.resolve_selector(what, ctx).into_iter().filter_map(|e| e.as_permanent_id()).collect();
        if lands.is_empty() {
            return Ok(());
        }
        // A type the controller's lands lack first: it is new mana and new
        // domain; with all five already there, any.
        let lacked: Vec<crate::mana::Color> = crate::mana::Color::ALL
            .into_iter()
            .filter(|&c| {
                let lt = super::basic_land_type_for(c);
                !self.battlefield.iter().any(|p| {
                    p.controller == ctx.controller
                        && self.computed_permanent(p.id).is_some_and(|cp| cp.subtypes().land_types.contains(&lt))
                })
            })
            .collect();
        let options: &[crate::mana::Color] = if lacked.is_empty() { &crate::mana::Color::ALL } else { &lacked };
        let want = self.best_color_for_hand_among(ctx.controller, options);
        let Some(color) = self.pose_color(ctx, &crate::mana::Color::ALL, want, effect) else { return Ok(()) };
        let land_type = super::basic_land_type_for(color);
        let duration_kind = self.effect_duration_for(duration, ctx.controller);
        for cid in lands {
            let ts = self.next_timestamp();
            self.add_continuous_effect(ContinuousEffect {
                timestamp: ts,
                source,
                affected: AffectedPermanents::just(cid),
                layer: Layer::L4Type,
                sublayer: None,
                duration: duration_kind.clone(),
                modification: Modification::AddLandType(land_type),
            });
        }
        Ok(())
    }

    /// `Effect::EachPlayerChoosesOpponentPermanentExile` (The Legend of
    /// Yangchen): starting with the controller, each living seat chooses up
    /// to one `filter` permanent an opponent of the controller controls; the
    /// chosen ones are exiled together. A headless seat names the highest
    /// mana value among those it doesn't control itself.
    pub(super) fn each_player_chooses_opponent_permanent_exile(
        &mut self,
        filter: &SelectionRequirement,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut chosen: Vec<CardId> = Vec::new();
        for p in self.seats_in_turn_order_from(me) {
            let pool: Vec<&crate::card::CardInstance> = self
                .battlefield
                .iter()
                .filter(|c| c.controller != me && self.evaluate_requirement_on_card(filter, c, me))
                .collect();
            if pool.is_empty() {
                break;
            }
            let auto = pool
                .iter()
                .filter(|c| c.controller != p)
                .max_by_key(|c| c.definition.cost.cmc())
                .map(|c| c.id);
            let candidates: Vec<(CardId, String)> =
                pool.iter().map(|c| (c.id, c.definition.name.to_string())).collect();
            let Some(picked) = self.ask_seat_cards_logged(
                &mut cursor,
                p,
                "Choose up to one permanent to exile".into(),
                source,
                candidates,
                0,
                1,
                PickValue::Cost,
                effect,
                auto.into_iter().collect(),
            ) else {
                return Ok(());
            };
            if let Some(id) = picked.first().copied()
                && !chosen.contains(&id)
            {
                chosen.push(id);
            }
        }
        self.clear_answer_log();
        for id in chosen {
            if self.battlefield_find(id).is_some() {
                self.move_card_to(id, &crate::effect::ZoneDest::Exile, ctx, events);
            }
        }
        Ok(())
    }

    /// `Effect::SacrificeAllButOnePerType{,YouChoose}` — for each resolved
    /// player in turn, one permanent of each listed card type is chosen to
    /// keep: by that player, or (Tragic Arrogance, `you_choose`) by the
    /// resolving controller. A permanent of two types may be chosen as both
    /// (the 2015/2016 rulings); lands are never chosen nor sacrificed unless
    /// `types` lists Land ([`keep_types`]). Every other permanent of theirs
    /// goes at once (CR 608.2c). Headless: a chooser keeps its own highest mana value
    /// of each type, a fresh permanent where it can; it spares an opponent's
    /// lowest, reusing one already spared where it can.
    /// The kept types of `SacrificeAllButOnePerType`: Ajani's four nonland
    /// ones, Cataclysm's (a land instead of a planeswalker), or every
    /// permanent type (CR 110.4, Liliana, Dreadhorde General).
    pub(super) fn keep_types(include_land: bool, every_type: bool) -> &'static [crate::card::CardType] {
        use crate::card::CardType::*;
        if every_type {
            &[Artifact, Battle, Creature, Enchantment, Land, Planeswalker]
        } else if include_land {
            &[Artifact, Creature, Enchantment, Land]
        } else {
            &[Artifact, Creature, Enchantment, Planeswalker]
        }
    }

    pub(super) fn each_player_keeps_one_per_type(
        &mut self,
        who: &Selector,
        types: &[crate::card::CardType],
        you_choose: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        use crate::card::CardType;
        // Lands are in scope only when a land is one of the kept types.
        let include_land = types.contains(&CardType::Land);
        let seats: Vec<usize> = self
            .resolve_selector(who, ctx)
            .into_iter()
            .filter_map(|e| match e {
                EntityRef::Player(p) => Some(p),
                _ => None,
            })
            .collect();
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut doomed: Vec<(usize, CardId)> = Vec::new();
        for p in seats {
            let chooser = if you_choose { ctx.controller } else { p };
            let friendly = self.same_team(chooser, p);
            let in_scope = |g: &GameState, c: &crate::card::CardInstance| {
                c.controller == p && (include_land || !g.computed_has_card_type(c, CardType::Land))
            };
            let mut keep: Vec<CardId> = Vec::new();
            for ty in types {
                let of_type: Vec<(CardId, String, u32)> = self
                    .battlefield
                    .iter()
                    .filter(|c| in_scope(self, c) && self.computed_has_card_type(c, ty.clone()))
                    .map(|c| (c.id, c.definition.name.to_string(), c.definition.cost.cmc()))
                    .collect();
                if of_type.is_empty() {
                    continue;
                }
                let auto = if friendly {
                    of_type.iter().filter(|(id, ..)| !keep.contains(id)).max_by_key(|(.., mv)| *mv)
                } else {
                    of_type.iter().filter(|(id, ..)| keep.contains(id)).max_by_key(|(.., mv)| *mv)
                }
                .or_else(|| {
                    if friendly {
                        of_type.iter().max_by_key(|(.., mv)| *mv)
                    } else {
                        of_type.iter().min_by_key(|(.., mv)| *mv)
                    }
                })
                .map(|(id, ..)| *id);
                let Some(picked) = self.ask_seat_cards_logged(
                    &mut cursor,
                    chooser,
                    format!("Choose the {} to keep", format!("{ty:?}").to_lowercase()),
                    source,
                    of_type.iter().map(|(id, name, _)| (*id, name.clone())).collect(),
                    1,
                    1,
                    if friendly { PickValue::Gain } else { PickValue::Cost },
                    effect,
                    auto.into_iter().collect(),
                ) else {
                    return Ok(());
                };
                // The choice is mandatory: an empty answer keeps the default.
                if let Some(id) = picked.first().copied().or(auto)
                    && !keep.contains(&id)
                {
                    keep.push(id);
                }
            }
            doomed.extend(
                self.battlefield
                    .iter()
                    .filter(|c| in_scope(self, c) && !keep.contains(&c.id))
                    .map(|c| (p, c.id)),
            );
        }
        self.clear_answer_log();
        self.sacrifice_together(doomed.into_iter().map(|(p, id)| (id, p)).collect(), ctx, events);
        Ok(())
    }

    /// `Effect::ChooseOnePerPlayerDestroyRest` — the controller picks, for
    /// each living player in APNAP order (CR 101.4), one `keep` permanent that
    /// player controls; then every `of` permanent not picked is destroyed at
    /// once (CR 608.2c). Headless: its own priciest, an opponent's cheapest.
    pub(super) fn choose_one_per_player_destroy_rest(
        &mut self,
        keep: &SelectionRequirement,
        of: &SelectionRequirement,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let seats = self.apnap_sort(self.living_seats().collect());
        let mut cursor = 0;
        let mut kept: Vec<CardId> = Vec::new();
        for p in seats {
            let mine: Vec<(u32, CardId, String)> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p)
                .filter(|c| self.evaluate_requirement_static(keep, &crate::game::Target::Permanent(c.id), me, ctx.source))
                .map(|c| (c.definition.cost.cmc(), c.id, c.definition.name.to_string()))
                .collect();
            let auto = if p == me {
                mine.iter().max_by_key(|(mv, id, _)| (*mv, std::cmp::Reverse(*id)))
            } else {
                mine.iter().min_by_key(|(mv, id, _)| (*mv, *id))
            }
            .map(|(_, id, _)| *id);
            let Some(auto) = auto else { continue };
            // Past the board gate the keep is the biggest death minter.
            let ids: Vec<CardId> = mine.iter().map(|(_, id, _)| *id).collect();
            let forced = self.board_bound_keep(p, &ids);
            let auto = forced.unwrap_or(auto);
            let Some(picked) = self.ask_seat_cards_logged(
                &mut cursor,
                me,
                format!("Choose the creature seat {p} keeps"),
                source,
                mine.iter().filter(|(_, id, _)| forced.is_none_or(|f| f == *id)).map(|(_, id, name)| (*id, name.clone())).collect(),
                1,
                1,
                PickValue::Gain,
                effect,
                vec![auto],
            ) else {
                return Ok(());
            };
            kept.push(picked.first().copied().unwrap_or(auto));
        }
        self.clear_answer_log();
        let doomed: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| !kept.contains(&c.id))
            .filter(|c| self.evaluate_requirement_static(of, &crate::game::Target::Permanent(c.id), me, ctx.source))
            .map(|c| c.id)
            .collect();
        self.destroy_together(doomed, false, events);
        Ok(())
    }
}
