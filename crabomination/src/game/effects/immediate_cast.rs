//! `Effect::CastWithoutPayingImmediate` and `Effect::CastCopyForCost`: cast a
//! card (or a copy of it) as an effect resolves — free, at its own cost, or at
//! a printed alternative cost ("you may cast the copy by paying {3} rather than
//! paying its mana cost" — Blue Mage's Cane).

use super::cast_aim::CastAim;
use super::{EffectContext, EntityRef};
use crate::card::{CardId, SelectionRequirement, Zone};
use crate::decision::OptionalKind;
use crate::effect::{Effect, PlayerRef, Selector, UncastDest};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};
use crate::mana::ManaCost;

impl GameState {
    /// The shared body. `cost_override` replaces the card's mana cost (an
    /// alternative cost, CR 118.9); taxes and discounts still apply.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cast_immediate(
        &mut self,
        what: &Selector,
        source_zone: &Zone,
        exile_after: &bool,
        pay_own_cost: &bool,
        copy: &bool,
        reduce_generic: &u32,
        cost_override: Option<&ManaCost>,
        pay_life: bool,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        // Resolve `what` to a single card in `source_zone`, ask
        // the controller via OptionalTrigger, and on yes hand
        // off to the free-cast helper. The helper auto-targets /
        // auto-modes the card; ScriptedDecider can override.
        let entities = self.resolve_selector(what, ctx);
        // A targeted graveyard/exile card resolves to `Permanent` (the
        // only `Target` card variant); a `LastMoved`/zone selector may
        // yield `Card`. Accept either.
        let card_id = entities.into_iter().find_map(|e| match e {
            EntityRef::Card(id) | EntityRef::Permanent(id) => Some(id),
            _ => None,
        });
        let Some(card_id) = card_id else { return Ok(()); };
        // Confirm the card is actually in the named zone — the
        // selector may have read a stale target.
        let zone = self.find_card_zone(card_id);
        // A copy is made of the card wherever it went (God-Eternal Kefnet).
        let source_zone = match zone {
            Some(z) if *copy || z == *source_zone => &z.clone(),
            _ => return Ok(()),
        };
        // A Cage / Magistrate / graveyard lock makes this cast a no-op, not
        // an `Err` (see `cast_card_for_free`'s doc). This arm charges real
        // mana via `cast_card_from_zone_spending`, so it needs its own
        // check — asked here so the controller isn't even offered a cast
        // that can't happen (the prompt is a few lines down).
        if matches!(
            source_zone,
            crate::card::Zone::Graveyard | crate::card::Zone::Library | crate::card::Zone::Exile
        ) {
            let def = self.find_card_anywhere(card_id).map(|c| c.definition.arc());
            if let Some(def) = def
                && self.cast_from_zone_blocked(ctx.controller, &def, *source_zone)
            {
                return Ok(());
            }
        }
        // The CR 101.2 player, name, turn and board locks, read the same way (CR 608.2: a
        // cast that can't happen does nothing) — `cast_card_for_free` asks them
        // too. A Windbrisk Heights hideaway cast under a lock came back `Err`
        // with the ability already popped (pod seat test, 2026-10-18).
        if let Some(card) = self.find_card_anywhere(card_id)
            && self.resolution_cast_locked(ctx.controller, card)
        {
            return Ok(());
        }
        // Lands are played, not cast — skip them silently. This
        // makes `ForEach LastMoved → CastWithoutPayingImmediate`
        // safe to use over a mixed top-of-library exile (e.g.
        // Improvisation Capstone exiles whatever's on top).
        let is_land = self
            .find_card_anywhere(card_id)
            .map(|c| c.definition.card_types.contains(&crate::card::CardType::Land))
            .unwrap_or(false);
        if is_land { return Ok(()); }
        // A free cast is optional; it is declined when it would carry
        // the battlefield past the engine's bound — `CopyCardAndCastFree`
        // has the Surge to Victory / Leitmotif Composer story.
        if self.battlefield.len() as i64 + self.spell_token_estimate(card_id, ctx.controller)
            > crate::recommend::BOARD_GATE as i64
            || self.free_cast_overflows_stack(card_id, ctx.controller)
        {
            return Ok(());
        }
        use crate::decision::{Decision, DecisionAnswer};
        let source_for_ask = ctx.source.unwrap_or(CardId(0));
        // "Paying life equal to the spell's mana value" (CR 119.4: only with
        // at least that much life). A headless seat keeps five life back.
        let life_cost = if pay_life {
            let mv = self.find_card_anywhere(card_id).map_or(0, |c| c.definition.cost.cmc());
            let life = self.life_to_pay(ctx.controller);
            if !self.can_pay_life(ctx.controller, mv) {
                return Ok(());
            }
            if matches!(self.decider.kind(), crate::decision::DeciderKind::Auto)
                && !self.asks_immediate_cast(ctx.controller)
                && life - (mv as i32) < 5 && mv > 0 {
                return Ok(());
            }
            mv
        } else {
            0
        };
        // Free cast = pure upside, so every non-scripted seat
        // accepts (the blanket "no" killed every ForEach→
        // CastWithoutPayingImmediate card). A prompting seat is asked, and
        // names the target; the parked re-run names the card and the caster,
        // which the resumed context wouldn't.
        let asking = self.asks_immediate_cast(ctx.controller).then(|| Effect::EachPlayerDoes {
            who: PlayerRef::Seat(ctx.controller),
            body: Box::new(pinned_to(effect, card_id)),
        });
        let mut cursor = 0;
        let yes = match (&asking, self.decider.kind()) {
            (Some(rerun), _) => {
                let name = self.find_card_anywhere(card_id).map_or("it", |c| c.definition.name);
                let prompt = if pay_life {
                    format!("Cast {name} by paying {life_cost} life?")
                } else if let Some(cost) = cost_override {
                    format!("Cast {name} by paying {}?", cost.summary())
                } else if *pay_own_cost {
                    format!("Cast {name} for its cost?")
                } else if *reduce_generic > 0 {
                    format!("Cast {name} for {{{reduce_generic}}} less?")
                } else {
                    format!("Cast {name} without paying its mana cost?")
                };
                let Some(b) =
                    self.ask_seat_bool(&mut cursor, ctx.controller, prompt, card_id, rerun, OptionalKind::CastFree)
                else {
                    return Ok(());
                };
                b
            }
            (None, kind) => match kind {
            crate::decision::DeciderKind::Auto => true,
            _ => matches!(
                self.decider.decide(&Decision::OptionalTrigger {
                    source: source_for_ask,
                    description: if pay_life {
                        format!("Cast it by paying {life_cost} life?")
                    } else if *pay_own_cost {
                        "Cast the copy for its cost?".to_string()
                    } else if *reduce_generic > 0 {
                        format!("Cast for {{{reduce_generic}}} less?")
                    } else {
                        "Cast without paying?".to_string()
                    },
                    kind: OptionalKind::CastFree,
                }),
                DecisionAnswer::Bool(true)
            ),
            },
        };
        if !yes {
            if asking.is_some() {
                self.clear_answer_log();
            }
            return Ok(());
        }
        let Some(spell) = self.find_card_anywhere(card_id).cloned() else { return Ok(()) };
        let card_def = spell.definition.arc();
        let billed = (*reduce_generic > 0 || *pay_own_cost || cost_override.is_some())
            .then(|| cost_override.cloned().unwrap_or_else(|| card_def.cost.clone()));
        let cast_zone = if *copy { crate::card::Zone::Hand } else { *source_zone };
        // CR 107.3a — a cast that pays for {X} chooses it; one that doesn't pay
        // has X = 0 (CR 107.3b).
        let mut x_value = None;
        if let Some(cost) = billed.as_ref().filter(|c| c.has_x())
            && (asking.is_some() || self.commander_game())
        {
            let max = (1..=20u32)
                .take_while(|&x| {
                    let bill = self.immediate_cast_bill(&spell, ctx.controller, cast_zone, cost, *reduce_generic, (None, &[]), x);
                    self.could_pay_cost(ctx.controller, &bill)
                })
                .last()
                .unwrap_or(0);
            let x = match &asking {
                Some(rerun) if max > 0 => {
                    let prompt = format!("Choose X for {}", card_def.name);
                    let kind = crate::decision::AmountKind::Upside;
                    let Some(x) = self.ask_seat_amount(&mut cursor, ctx.controller, prompt, card_id, max, kind, rerun) else {
                        return Ok(());
                    };
                    x
                }
                _ => max,
            };
            x_value = Some(x);
        }
        // CR 601.2b-c — the spell's modes and targets, picked from its caster's
        // side. An untargeted spell names none: the auto-picker guesses one for a
        // mass effect too, and a stale `target` on the stack item made
        // Devastation Tide a "spell with a single target" for Radiant Performer
        // (an 8-seat pod copied it 431 times).
        let aim = if let Some(rerun) = &asking {
            let Some(aim) = self.ask_cast_aim(&mut cursor, &spell, ctx.controller, x_value.unwrap_or(0), rerun) else {
                return Ok(());
            };
            aim
        } else if self.commander_game() && super::cast_aim::has_later_choices(&card_def.effect) {
            self.auto_cast_aim(&spell, ctx.controller, x_value.unwrap_or(0))
        } else if card_def.effect.requires_target() {
            let bossed = self.commanded_target(ctx.controller, card_id, &card_def.effect);
            Some(CastAim::at(bossed.or_else(|| {
                self.auto_target_for_effect_avoiding(&card_def.effect, ctx.controller, Some(card_id))
            })))
        } else {
            Some(CastAim::default())
        };
        if asking.is_some() {
            self.clear_answer_log();
        }
        // CR 601.2c — a target the spell can't reach is a cast that can't
        // happen: decline before the copy is minted or the cost paid.
        let Some(aim) = aim else { return Ok(()) };
        if self.cast_target_unreachable(card_id, ctx.controller, aim.target.as_ref(), &aim.more) {
            return Ok(());
        }
        // CR 707.12 — `copy` casts a materialized copy (the original
        // stays put); the copy ceases to exist off the stack.
        let cast_id = if *copy {
            let copy_id = self.next_id();
            let inst = crate::card::CardInstance::new(
                copy_id,
                (*card_def).clone(),
                ctx.controller,
            );
            self.players[ctx.controller].hand.push(inst);
            copy_id
        } else {
            card_id
        };
        // CR 118.9d — nothing stands in for an additional cost: a spell whose
        // "sacrifice a creature" can't be paid isn't cast.
        let named = aim.target.iter().count() + aim.more.len();
        if !self.printed_costs_payable(ctx.controller, cast_id, x_value, named) {
            if *copy {
                self.players[ctx.controller].hand.retain(|c| c.id != cast_id);
            }
            return Ok(());
        }
        // "That copy costs {N} less to cast" — pay the discounted
        // cost up front; an unaffordable discount declines the cast.
        // The mana actually charged goes to `finalize_cast` so
        // Increment, the Opus "five or more mana" shapes and expend
        // see it (see `cast_card_from_zone_spending`).
        let mut mana_spent = 0u32;
        // CR 118.8d — a Spree spell's modes are paid for whatever the cast costs.
        let modes = super::cast_aim::mode_costs(&card_def.effect, &aim.picks);
        let owes_its_own = billed.is_some();
        let mut cost = billed.unwrap_or_default();
        cost.symbols.extend(modes.symbols);
        // A free or paid cast is a cast: the caster's taxes and discounts apply (CR 118.9d;
        // Sproutback Trudge's life-gained discount, a Thalia on the table).
        let Some(card) = self.find_card_anywhere(cast_id) else { return Ok(()) };
        let x = x_value.unwrap_or(0);
        let discounted =
            self.immediate_cast_bill(card, ctx.controller, cast_zone, &cost, *reduce_generic, (aim.target.as_ref(), &aim.more), x);
        let kind = self.spell_kind_for(ctx.controller, card);
        if !discounted.symbols.is_empty() {
            // Nobody can tap a land mid-resolution, so a pod seat's payment is
            // tapped for; a duel's keeps the forced-only rule its nets saw.
            let forced_only = owes_its_own && self.seat_prompts(ctx.controller) && !self.commander_game();
            match self.try_pay_with_auto_tap_kind(ctx.controller, &discounted, forced_only, &kind) {
                Ok(receipt) => {
                    mana_spent = receipt
                        .pool_before
                        .floating()
                        .saturating_sub(self.players[ctx.controller].mana_pool.floating());
                    self.stamp_spent_colors(ctx.controller, cast_id, &receipt);
                    self.pay_life_cost(ctx.controller, receipt.side_effects.life_lost);
                }
                Err(_) => {
                    if *copy {
                        self.players[ctx.controller].hand.retain(|c| c.id != cast_id);
                    }
                    return Ok(());
                }
            }
        }
        self.pay_life_cost(ctx.controller, life_cost);
        // Paying can take the card with it — a life payment that
        // drops the controller out of a pod removes every card they
        // own (CR 800.4a; pod seed 25048, Emet-Selch recasting Rite
        // of Replication). The cast then has nothing to cast.
        if self.find_card_zone(cast_id) != Some(cast_zone) {
            return Ok(());
        }
        self.stamp_cast_modes(cast_id, &aim.picks);
        let cast_events = self.cast_card_from_zone_spending(
            ctx.controller,
            cast_id,
            cast_zone,
            aim.target,
            aim.more,
            aim.mode,
            x_value,
            *exile_after,
            mana_spent,
        );
        let cast_events = match cast_events {
            Ok(evs) => evs,
            Err(e) => {
                if *copy {
                    // Unmaterialize the rejected copy.
                    self.players[ctx.controller].hand.retain(|c| c.id != cast_id);
                    return Ok(());
                }
                return Err(e);
            }
        };
        if *copy {
            for item in self.stack.iter_mut().rev() {
                if let crate::game::types::StackItem::Spell { card, .. } = item
                    && card.id == cast_id
                {
                    card.is_token = true;
                    break;
                }
            }
        }
        events.extend(cast_events);
        self.scratch.cast_immediately_this_resolution = true;
        Ok(())
    }

    /// CR 601.2f — what `spell` costs as an immediate cast off `cost`: X filled
    /// in, `less` off, the caster's taxes and discounts applied.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn immediate_cast_bill(
        &self,
        spell: &crate::card::CardInstance,
        caster: usize,
        zone: Zone,
        cost: &ManaCost,
        less: u32,
        (target, more): (Option<&crate::game::types::Target>, &[crate::game::types::Target]),
        x: u32,
    ) -> ManaCost {
        let mut bill = if cost.has_x() { cost.with_x_value(x) } else { cost.clone() };
        self.add_spell_taxes(caster, spell, target, more, &mut bill);
        let discount = crate::game::actions::cost_reduction_for_spell_full(
            self,
            caster,
            spell,
            target,
            zone == Zone::Graveyard,
            zone == Zone::Exile,
        );
        bill.reduce_generic(discount);
        crate::game::actions::apply_colored_cost_statics(self, caster, spell, target, &mut bill);
        bill.reduce_generic(less);
        crate::game::actions::apply_spell_cost_floor(self, &mut bill);
        bill
    }

    /// CR 707.12 — copy card `id` wherever it now is and offer the copy as a
    /// free cast (Reenact the Crime, Baron Helmut Zemo). True when the copy
    /// was cast; an uncast copy ceases to exist.
    pub(super) fn copy_card_and_cast_free(
        &mut self,
        id: CardId,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        // A face-down permanent copies the card it hides (Magar's
        // "the card with the noted name").
        let Some(def) = self
            .find_card_anywhere(id)
            .map(|c| c.face_up_def.clone().unwrap_or_else(|| c.definition.arc()))
        else {
            return false;
        };
        // A copy of the face-down body notes no name (Magar's ruling).
        if def.is_land() || def.name.is_empty() {
            return false;
        }
        // CR 707.12 — the copy is created in the card's zone: a copy of an
        // exiled card is cast from exile (so "cast from your hand" triggers —
        // Baron Helmut Zemo's own connive — don't see it); any other copy is
        // staged in hand.
        let in_exile = self.exile.iter().any(|c| c.id == id);
        self.cast_copy_of_free(def, in_exile, None, ctx, events)
    }

    /// Stage a copy of `def` in exile (`in_exile`) or in hand, and cast it for free.
    pub(super) fn cast_copy_of_free(
        &mut self,
        def: std::sync::Arc<crate::card::CardDefinition>,
        in_exile: bool,
        x: Option<u32>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        let zone = if in_exile { Zone::Exile } else { Zone::Hand };
        let copy = self.next_id();
        let mut inst = crate::card::CardInstance::new(copy, def, ctx.controller);
        inst.is_token = true;
        let effect = inst.definition.effect.clone();
        if in_exile {
            self.exile.push(inst);
        } else {
            self.players[ctx.controller].hand.push(inst);
        }
        let drop_copy = |g: &mut GameState| {
            if in_exile {
                g.exile.retain(|c| c.id != copy);
            } else {
                g.players[ctx.controller].hand.retain(|c| c.id != copy);
            }
        };
        // "You may cast the copy" is declined when the cast would carry
        // the battlefield past the engine's bound (`MAX_BATTLEFIELD`,
        // the same one a token batch is capped at): Surge to Victory
        // copying a big spell over a board of Leitmotif Composers
        // doubled an 8-seat pod to 1,000.
        if self.battlefield.len() as i64 + self.spell_token_estimate(copy, ctx.controller)
            > crate::recommend::BOARD_GATE as i64
        {
            drop_copy(self);
            return false;
        }
        let auto = self.auto_target_for_effect_avoiding(&effect, ctx.controller, Some(copy));
        let cast = self.cast_card_for_free(ctx.controller, copy, zone, auto, vec![], None, x, false);
        match cast {
            // Still staged: a lock or the target gate forbade the cast.
            Ok(_) if self.find_card_zone(copy) == Some(zone) => {
                drop_copy(self);
                false
            }
            Ok(mut evs) => {
                events.append(&mut evs);
                true
            }
            Err(_) => {
                drop_copy(self);
                false
            }
        }
    }

    /// CR 707.12 — a copy of the card `id` (wherever it is), staged in exile
    /// as a token and offered as a cast that pays its own costs (Garth One-Eye's
    /// shape over a real card: Q, Stacking the Deck). Uncast, it ceases to
    /// exist; a land copy can't be cast, so it never is.
    pub(super) fn copy_card_and_cast_paying(
        &mut self,
        id: CardId,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(def) = self.find_card_anywhere(id).map(|c| c.definition.arc()) else { return Ok(()) };
        if def.is_land() || def.name.is_empty() {
            return Ok(());
        }
        let copy = self.next_id();
        let mut inst = crate::card::CardInstance::new(copy, def, ctx.controller);
        inst.is_token = true;
        self.exile.push(inst);
        if self.battlefield.len() as i64 + self.spell_token_estimate(copy, ctx.controller)
            > crate::recommend::BOARD_GATE as i64
        {
            self.exile.retain(|c| c.id != copy);
            return Ok(());
        }
        let cast = crate::effect::Effect::CastWithoutPayingImmediate {
            what: crate::effect::Selector::ExactObjects(vec![copy]),
            source_zone: Zone::Exile,
            exile_after: false,
            copy: false,
            reduce_generic: 0,
            pay_own_cost: true,
        };
        let out = self.run_effect(&cast, ctx, events);
        if self.settle_after_park(vec![copy], ctx.controller, Zone::Exile, UncastDest::Cease) {
            return out;
        }
        if self.exile.iter().any(|c| c.id == copy) {
            self.exile.retain(|c| c.id != copy);
        }
        out
    }
}

/// `cast` (an immediate-cast arm) over `card` alone.
fn pinned_to(cast: &Effect, card: CardId) -> Effect {
    let mut pinned = cast.clone();
    if let Effect::CastWithoutPayingImmediate { what, .. }
    | Effect::CastImmediateAnyManaType { what, .. }
    | Effect::CastImmediateForLife { what, .. }
    | Effect::CastCopyForCost { what, .. }
    | Effect::CastImmediatePayingExtra { what, .. } = &mut pinned
    {
        *what = Selector::ExactObjects(vec![card]);
    }
    pinned
}

impl GameState {
    /// Whether an immediate cast by `seat` is theirs to accept and aim. A
    /// duel's bots prompt too, but were trained on the engine's pick, so there
    /// only a player tapping their own mana is asked.
    pub(crate) fn asks_immediate_cast(&self, seat: usize) -> bool {
        self.poses_choices(seat) && !self.scratch.immediate_cast_unasked
    }

    /// Run `cast` without asking its caster: for an arm whose own remainder a
    /// parked cast would strand.
    pub(crate) fn run_cast_unasked(
        &mut self,
        cast: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        if !self.asks_immediate_cast(ctx.controller) {
            return self.run_effect(cast, ctx, events);
        }
        self.scratch.immediate_cast_unasked = true;
        let out = self.run_effect(cast, ctx, events);
        self.scratch.immediate_cast_unasked = false;
        out
    }

    /// Cast `card`, which `ctx.controller` just picked, from `zone` for free.
    /// A prompting seat names its target; nobody is asked "cast it?" again.
    /// `fits`: the spells the effect allows (`Effect::CastFreeNaming`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cast_picked_free(
        &mut self,
        card: CardId,
        zone: Zone,
        exile_after: bool,
        fits: Option<SelectionRequirement>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        if self.asks_immediate_cast(ctx.controller) {
            let naming = Effect::CastFreeNaming { card, player: ctx.controller, zone, exile_after, fits: fits.map(Box::new) };
            return self.run_effect(&naming, ctx, events);
        }
        self.run_effect(
            &Effect::CastWithoutPayingImmediate {
                what: Selector::Target(0),
                source_zone: zone,
                exile_after,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: false,
            },
            &EffectContext { targets: vec![crate::game::types::Target::Permanent(card)], ..ctx.clone() },
            events,
        )
    }

    /// `Effect::CastFreeNaming`. A card no longer in `zone`, or one that can't
    /// be cast (CR 608.2: do as much as possible), is left where it is.
    pub(super) fn cast_free_naming(
        &mut self,
        card: CardId,
        player: usize,
        zone: Zone,
        exile_after: bool,
        fits: Option<&SelectionRequirement>,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        if self.find_card_zone(card) != Some(zone) {
            self.clear_answer_log();
            return Ok(());
        }
        let Some(spell) = self.find_card_anywhere(card).cloned() else { return Ok(()) };
        let mut cursor = 0;
        let Some(face) = self.ask_free_face(&mut cursor, &spell, player, zone, fits, effect) else { return Ok(()) };
        let shown = face.as_ref().map_or(&spell, |f| &f.shown);
        let blocked = zone != Zone::Hand && self.cast_from_zone_blocked(player, &shown.definition, zone);
        if blocked
            || shown.definition.is_land()
            || self.resolution_cast_locked(player, shown)
            || self.free_cast_overflows_stack(card, player)
        {
            self.clear_answer_log();
            return Ok(());
        }
        let Some(aim) = self.ask_cast_aim(&mut cursor, shown, player, 0, effect) else { return Ok(()) };
        self.clear_answer_log();
        let Some(aim) = aim else { return Ok(()) };
        events.extend(self.wearing(card, face, |g| g.cast_card_aimed(player, card, zone, aim, None, exile_after))?);
        if self.find_card_zone(card) != Some(zone) {
            self.scratch.cast_immediately_this_resolution = true;
        }
        Ok(())
    }

    /// Queue `Effect::SettleUncast` behind a parked cast; false when nothing
    /// is parked, and the caller settles now.
    pub(crate) fn settle_after_park(&mut self, cards: Vec<CardId>, player: usize, zone: Zone, to: UncastDest) -> bool {
        super::splice_after_suspend(&mut self.suspend_signal, || Effect::SettleUncast { cards, player, zone, to })
    }

    /// `Effect::SettleUncast`.
    pub(super) fn settle_uncast(
        &mut self,
        cards: &[CardId],
        player: usize,
        zone: Zone,
        to: UncastDest,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::effect::{LibraryPosition, ZoneDest};
        // CR 401.4 — several go to the bottom in a random order.
        if (zone, to) == (Zone::Library, UncastDest::Bottom) {
            self.bottom_in_random_order(player, cards);
            return Ok(());
        }
        for &id in cards {
            if self.find_card_zone(id) != Some(zone) {
                continue;
            }
            let owner = PlayerRef::Seat(self.find_card_anywhere(id).map_or(player, |c| c.owner));
            match to {
                UncastDest::Bottom => {
                    self.move_card_to(id, &ZoneDest::Library { who: owner, pos: LibraryPosition::Bottom }, ctx, events);
                }
                UncastDest::Hand => self.move_card_to(id, &ZoneDest::Hand(owner), ctx, events),
                UncastDest::Exile => self.move_card_to(id, &ZoneDest::Exile, ctx, events),
                UncastDest::Cease => self.exile.retain(|c| c.id != id),
                UncastDest::StayAndDraw => {
                    let draw = Effect::Draw { who: Selector::Player(PlayerRef::Seat(player)), amount: crate::effect::Value::ONE };
                    self.run_effect(&draw, ctx, events)?;
                }
            }
        }
        Ok(())
    }

    /// "Cast any number of [`offers`] free, in any order", a prompting seat's
    /// half of `Effect::CastAnyOrderWithoutPaying`: they pick one, name its
    /// target, and are offered the rest within `budget` spells and `mv_budget`
    /// total mana value; `fits` is what each has to be.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cast_any_order_asking(
        &mut self,
        offers: Vec<CardId>,
        zone: Zone,
        budget: usize,
        mv_budget: u32,
        exile_after: bool,
        fits: Option<SelectionRequirement>,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        // CR 601.2c — a spell with no target to name can't be cast.
        let castable: Vec<(CardId, u32, String)> = offers
            .iter()
            .filter(|id| !self.cast_target_unreachable(**id, me, None, &[]))
            .filter_map(|id| self.find_card_anywhere(*id))
            .filter(|c| !c.definition.is_land() && c.definition.cost.cmc() <= mv_budget)
            .map(|c| (c.id, c.definition.cost.cmc(), c.definition.name.to_string()))
            .collect();
        if castable.is_empty() || budget == 0 {
            return Ok(());
        }
        let Some(picked) = self.choose_up_to_cards(
            me,
            "Cast which spell next without paying its mana cost?".into(),
            ctx.source.unwrap_or(CardId(0)),
            castable.iter().map(|(id, _, name)| (*id, name.clone())).collect(),
            1,
            crate::decision::PickValue::Gain,
            effect,
            vec![castable[0].0],
        ) else {
            return Ok(());
        };
        let Some(&(card, mv, _)) = picked.first().and_then(|p| castable.iter().find(|(id, ..)| id == p)) else {
            return Ok(());
        };
        // The front's mana value is what the budget loses: no dearer face.
        let within = SelectionRequirement::ManaValueAtMost(if mv_budget == u32::MAX { u32::MAX } else { mv });
        let rest = Effect::CastAnyOrderWithoutPaying {
            what: Selector::ExactObjects(castable.iter().map(|(id, ..)| *id).filter(|id| *id != card).collect()),
            source_zone: zone,
            filter: fits.clone(),
            cap: (budget != usize::MAX).then(|| crate::effect::Value::Const(budget as i32 - 1)),
            total_mana_value: (mv_budget != u32::MAX).then(|| crate::effect::Value::Const((mv_budget - mv) as i32)),
            exile_after,
        };
        let fits = fits.map_or(within.clone(), |f| within.and(f));
        self.run_effect(
            &Effect::seq(vec![Effect::CastFreeNaming { card, player: me, zone, exile_after, fits: Some(Box::new(fits)) }, rest]),
            ctx,
            events,
        )
    }
}
