//! `Effect::CastWithoutPayingImmediate` and `Effect::CastCopyForCost`: cast a
//! card (or a copy of it) as an effect resolves — free, at its own cost, or at
//! a printed alternative cost ("you may cast the copy by paying {3} rather than
//! paying its mana cost" — Blue Mage's Cane).

use super::cast_aim::CastAim;
use crate::game::midway::Midway;
use super::{EffectContext, EntityRef};
use crate::card::{CardId, SelectionRequirement, Zone};
use crate::decision::OptionalKind;
use crate::effect::{Effect, PlayerRef, Selector, UncastDest};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};
use crate::mana::ManaCost;

/// What an immediate cast pays, whichever face is cast; taxes and discounts still apply.
#[derive(Clone, Copy)]
pub(super) enum Owes<'a> {
    Nothing,
    /// The spell's own cost.
    Own,
    /// ... with mana of any type (CR 609.4b): the pips as generic, {X} still {X}.
    AnyType,
    /// ... and this besides.
    Extra(&'a ManaCost),
    /// This instead (CR 118.9).
    Instead(&'a ManaCost),
    /// Life equal to its mana value (CR 119.4).
    Life,
}

impl Owes<'_> {
    /// The mana, `None` for a cast that owes none of its own.
    fn mana(self, spell: &ManaCost) -> Option<ManaCost> {
        Some(match self {
            Owes::Nothing | Owes::Life => return None,
            Owes::Own => spell.clone(),
            Owes::AnyType => spell.payable_with_any_type(),
            Owes::Extra(more) => {
                let mut cost = spell.clone();
                cost.symbols.extend(more.symbols.iter().cloned());
                cost
            }
            Owes::Instead(cost) => cost.clone(),
        })
    }
}

impl GameState {
    /// The shared body. A seat that is asked may cast any face of the card (CR 709.3a, 712.11b, 715.3a: the effect names the
    /// card) and add its optional costs (`midway.rs`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cast_immediate(
        &mut self,
        what: &Selector,
        source_zone: &Zone,
        exile_after: &bool,
        owes: Owes,
        copy: &bool,
        reduce_generic: &u32,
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
        let mut front_barred = false;
        if matches!(
            source_zone,
            crate::card::Zone::Graveyard | crate::card::Zone::Library | crate::card::Zone::Exile
        ) {
            let def = self.find_card_anywhere(card_id).map(|c| c.definition.arc());
            front_barred = def.is_some_and(|def| self.cast_from_zone_blocked(ctx.controller, &def, *source_zone));
        }
        // The CR 101.2 player, name, turn and board locks, read the same way (CR 608.2: a
        // cast that can't happen does nothing) — `cast_card_for_free` asks them
        // too. A Windbrisk Heights hideaway cast under a lock came back `Err`
        // with the ability already popped (pod seat test, 2026-10-18).
        front_barred |= self.find_card_anywhere(card_id).is_some_and(|c| self.resolution_cast_locked(ctx.controller, c));
        // Lands are played, not cast — skip them silently. This
        // makes `ForEach LastMoved → CastWithoutPayingImmediate`
        // safe to use over a mixed top-of-library exile (e.g.
        // Improvisation Capstone exiles whatever's on top).
        let is_land = self
            .find_card_anywhere(card_id)
            .map(|c| c.definition.card_types.contains(&crate::card::CardType::Land))
            .unwrap_or(false);
        front_barred |= is_land;
        let less = owes.mana(&ManaCost::default()).is_some().then_some(*reduce_generic);
        // "If it's a [spell]": the faces it allows (`SelectionRequirement::CastAs`).
        let fits = allowed_faces(what).map(|f| f.resolve_x(ctx.x_value));
        front_barred |= fits.as_ref().is_some_and(|f| {
            !self.evaluate_requirement_static(f, &crate::game::types::Target::Permanent(card_id), ctx.controller, ctx.source)
        });
        let any = fits.clone().unwrap_or(SelectionRequirement::Any);
        if front_barred && !self.has_free_face(card_id, ctx.controller, *source_zone, &any) {
            return Ok(());
        }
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
        let pay_life = matches!(owes, Owes::Life);
        let mut life_cost = if pay_life {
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
            body: Box::new(pinned_to(effect, card_id, fits.clone())),
        });
        let mut cursor = 0;
        let yes = match (&asking, self.decider.kind()) {
            (Some(rerun), _) => {
                let name = self.find_card_anywhere(card_id).map_or("it", |c| c.definition.name);
                let prompt = if pay_life {
                    format!("Cast {name} by paying {life_cost} life?")
                } else if matches!(owes, Owes::Own) && *reduce_generic > 0 {
                    format!("Cast {name} for {{{reduce_generic}}} less?")
                } else if matches!(owes, Owes::Own) {
                    format!("Cast {name} for its cost?")
                } else if let Some(cost) = owes.mana(&self.find_card_anywhere(card_id).map(|c| c.definition.cost.clone()).unwrap_or_default()) {
                    format!("Cast {name} by paying {}?", cost.summary())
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
                    } else if matches!(owes, Owes::Own | Owes::AnyType | Owes::Extra(_)) && *reduce_generic == 0 {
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
        let Some(whole) = self.find_card_anywhere(card_id).cloned() else { return Ok(()) };
        let face = match &asking {
            Some(rerun) => {
                let Some(face) = self.ask_free_face_paying(&mut cursor, &whole, ctx.controller, *source_zone, Some(&any), less, rerun) else {
                    return Ok(());
                };
                face
            }
            None => None,
        };
        let spell = face.as_ref().map_or(&whole, |f| &f.shown).clone();
        let card_def = spell.definition.arc();
        if pay_life && face.is_some() {
            life_cost = card_def.cost.cmc();
            if !self.can_pay_life(ctx.controller, life_cost) {
                self.clear_answer_log();
                return Ok(());
            }
        }
        let billed = owes.mana(&card_def.cost);
        let cast_zone = if *copy { copy_zone(*source_zone) } else { *source_zone };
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
        if let Some(rerun) = asking.as_ref().filter(|_| face.is_none()) {
            let midway = Midway {
                player: ctx.controller,
                zone: *source_zone,
                copy: *copy,
                cost: {
                    let mut cost = billed.clone().unwrap_or_default();
                    cost.reduce_generic(*reduce_generic);
                    cost
                },
                x: x_value,
                life: life_cost,
                exile_after: *exile_after,
            };
            match self.offer_extra(&mut cursor, &spell, &midway, rerun, events) {
                None | Some(true) => return Ok(()),
                Some(false) => {}
            }
        }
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
        let Some(aim) = aim else { return Ok(()) };
        // CR 707.12 — `copy` casts a materialized copy, made where the card is
        // (the original stays put); it ceases to exist off the stack.
        let cast_id = if *copy {
            self.stage_copy(whole.definition.arc(), ctx.controller, cast_zone)
        } else {
            card_id
        };
        let bill = Bill {
            cost: billed,
            less: *reduce_generic,
            life: life_cost,
            x: x_value,
            zone: cast_zone,
            exile_after: *exile_after,
            copy: *copy,
        };
        let done = self.wearing(cast_id, face, |g| g.pay_and_cast(ctx.controller, cast_id, aim, bill, events));
        if *copy {
            self.drop_copy(cast_id, ctx.controller, cast_zone);
        }
        done
    }

    /// Pay `bill` and cast `cast_id`, which wears the face it is cast by. A cast that can't happen (CR 608.2) does nothing.
    fn pay_and_cast(
        &mut self,
        caster: usize,
        cast_id: CardId,
        mut aim: CastAim,
        bill: Bill,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Bill { cost: billed, less, life, x: x_value, zone: cast_zone, exile_after, copy } = bill;
        let Some(card_def) = self.find_card_anywhere(cast_id).map(|c| c.definition.arc()) else { return Ok(()) };
        // CR 601.2c — a target the spell can't reach is a cast that can't
        // happen: decline before the cost is paid.
        if self.cast_target_unreachable(cast_id, caster, aim.target.as_ref(), &aim.more) {
            return Ok(());
        }
        // CR 118.9d — nothing stands in for an additional cost: a spell whose
        // "sacrifice a creature" can't be paid isn't cast.
        let named = aim.target.iter().count() + aim.more.len();
        if !self.printed_costs_payable(caster, cast_id, x_value, named) {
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
        if !owes_its_own && self.alternative_costs_barred() {
            return Ok(());
        }
        let mut cost = billed.unwrap_or_default();
        cost.symbols.extend(modes.symbols);
        // A free or paid cast is a cast: the caster's taxes and discounts apply (CR 118.9d;
        // Sproutback Trudge's life-gained discount, a Thalia on the table).
        let Some(card) = self.find_card_anywhere(cast_id) else { return Ok(()) };
        let x = x_value.unwrap_or(0);
        let bill = |more: &[_]| self.immediate_cast_bill(card, caster, cast_zone, &cost, less, (aim.target.as_ref(), more), x);
        // CR 601.2f — strive bills each target past the first; as many are named as can be paid for.
        let mut named = aim.more.len();
        while card.definition.cost_per_extra_target.is_some()
            && named > 0
            && !self.could_pay_cost(caster, &bill(&aim.more[..named]))
        {
            named -= 1;
        }
        let discounted = bill(&aim.more[..named]);
        let aim_life =
            crate::game::actions::life_tax_for_spell(self, caster, aim.target.as_ref(), &aim.more[..named]);
        if !self.cost_life_payable(caster, life + aim_life) {
            return Ok(());
        }
        let kind = self.spell_kind_for(caster, card);
        if !discounted.symbols.is_empty() {
            // Nobody can tap a land mid-resolution, so a pod seat's payment is
            // tapped for; a duel's keeps the forced-only rule its nets saw.
            let forced_only = owes_its_own && self.seat_prompts(caster) && !self.commander_game();
            match self.try_pay_with_auto_tap_kind(caster, &discounted, forced_only, &kind) {
                Ok(receipt) => {
                    mana_spent = receipt
                        .pool_before
                        .floating()
                        .saturating_sub(self.players[caster].mana_pool.floating());
                    self.stamp_spent_colors(caster, cast_id, &receipt);
                    self.pay_life_cost(caster, receipt.side_effects.life_lost);
                }
                Err(_) => return Ok(()),
            }
        }
        self.pay_life_cost(caster, life);
        aim.more.truncate(named);
        // Paying can take the card with it — a life payment that
        // drops the controller out of a pod removes every card they
        // own (CR 800.4a; pod seed 25048, Emet-Selch recasting Rite
        // of Replication). The cast then has nothing to cast.
        if self.find_card_zone(cast_id) != Some(cast_zone) {
            return Ok(());
        }
        self.stamp_cast_modes(cast_id, &aim.picks);
        let cast_events = self.cast_card_from_zone_spending(
            caster,
            cast_id,
            cast_zone,
            aim.target,
            aim.more,
            aim.mode,
            x_value,
            exile_after,
            mana_spent,
        );
        let cast_events = match cast_events {
            Ok(evs) => evs,
            Err(_) if copy => return Ok(()),
            Err(e) => return Err(e),
        };
        if copy {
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
            (target, more),
            zone == Zone::Graveyard,
            zone == Zone::Exile,
        );
        bill.reduce_generic(discount);
        crate::game::actions::apply_colored_cost_statics(self, caster, spell, (target, more), &mut bill);
        bill.reduce_generic(less);
        crate::game::actions::apply_spell_cost_floor(self, &mut bill);
        bill
    }

    /// CR 601.2f — what a way to cast `spell` for `cost` is offered at: taxes, discounts and floors in it, X left standing. Nothing is
    /// aimed yet, so a target's own share isn't there.
    pub(crate) fn cast_price(&self, seat: usize, spell: &crate::card::CardInstance, zone: Zone, cost: &ManaCost) -> ManaCost {
        use crate::mana::ManaSymbol;
        let (xs, rest): (Vec<_>, Vec<_>) = cost.symbols.iter().copied().partition(|s| *s == ManaSymbol::X);
        let mut price = self.immediate_cast_bill(spell, seat, zone, &ManaCost { symbols: rest }, 0, (None, &[]), 0);
        price.gather_generic();
        price.symbols.splice(0..0, xs);
        price
    }

    /// [`Self::cast_price`] of a card in its owner's hand or command zone, unless it is what is printed.
    pub(crate) fn price_where_it_is(&self, card: &crate::card::CardInstance) -> Option<ManaCost> {
        let def = &card.definition;
        if def.is_land() || def.no_mana_cost {
            return None;
        }
        let owner = &self.players[card.owner];
        let mut cost = def.cost.clone();
        let zone = if owner.hand.iter().any(|c| c.id == card.id) {
            Zone::Hand
        } else if owner.commanders.contains(&card.id) && owner.command.iter().any(|c| c.id == card.id) {
            cost.add_generic(self.commander_tax_for(card).0);
            Zone::Command
        } else {
            return None;
        };
        let mut printed = def.cost.clone();
        printed.gather_generic();
        Some(self.cast_price(card.owner, card, zone, &cost)).filter(|price| *price != printed)
    }

    /// [`Self::cast_price`] of the bestowed, prototyped and Adventure casts `card` has out of its owner's hand, and what putting it by costs.
    pub(crate) fn way_prices(&self, card: &crate::card::CardInstance) -> crate::net::WayPrices {
        let def = &card.definition;
        let price = |spell: &crate::card::CardInstance, cost: &ManaCost| self.cast_price(card.owner, spell, Zone::Hand, cost);
        crate::net::WayPrices {
            bestow: def.has_bestow().map(|cost| {
                let mut aura = card.clone();
                aura.bestowed = true;
                price(&aura, cost)
            }),
            prototype: def.has_prototype().map(|small| price(card, &small.cost)),
            foretell: def.foretell_cost.as_ref().map(|_| self.foretell_action_cost(card.owner)),
            plot: self.plot_total(card.owner, card.id),
            adventure: def.has_adventure().map(|a| {
                price(&crate::game::cast_cost::half_spell_probe(card, Some(a.name), &a.cost, &a.card_types), &a.cost)
            }),
        }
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
        let zone = self.find_card_zone(id).map_or(Zone::Hand, copy_zone);
        self.cast_copy_of_free(def, zone, None, ctx, events)
    }

    /// CR 707.12 — a copy of `def` by `player` in `zone` (`copy_zone`).
    pub(crate) fn stage_copy(&mut self, def: std::sync::Arc<crate::card::CardDefinition>, player: usize, zone: Zone) -> CardId {
        let id = self.next_id();
        let mut copy = crate::card::CardInstance::new(id, def, player);
        copy.is_token = true;
        match zone {
            Zone::Exile => self.exile.push(copy),
            Zone::Graveyard => self.players[player].graveyard.push(copy),
            _ => self.players[player].hand.push(copy),
        }
        id
    }

    /// Copies of `cards`, each cast for free by a seat that names its targets; one not cast ceases to exist.
    pub(super) fn copies_named(&mut self, cards: &[CardId], player: usize) -> Vec<Effect> {
        let mut out = Vec::new();
        for &id in cards {
            let Some(def) = self.find_card_anywhere(id).map(|c| c.definition.arc()).filter(|d| !d.name.is_empty()) else { continue };
            let zone = self.find_card_zone(id).map_or(Zone::Hand, copy_zone);
            let card = self.stage_copy(def, player, zone);
            out.push(Effect::CastFreeNaming { card, player, zone, exile_after: false, fits: Some(Box::new(SelectionRequirement::Any)) });
            out.push(Effect::SettleUncast { cards: vec![card], player, zone, to: UncastDest::Cease });
        }
        out
    }

    /// An uncast copy ceases to exist.
    fn drop_copy(&mut self, id: CardId, player: usize, zone: Zone) {
        match zone {
            Zone::Exile => {
                if self.exile.iter().any(|c| c.id == id) {
                    self.exile.retain(|c| c.id != id);
                }
            }
            Zone::Graveyard => _ = Self::take_card(&mut self.players[player].graveyard, id),
            _ => _ = Self::take_card(&mut self.players[player].hand, id),
        }
    }

    /// Stage a copy of `def` in `zone` and cast it for free.
    pub(super) fn cast_copy_of_free(
        &mut self,
        def: std::sync::Arc<crate::card::CardDefinition>,
        zone: Zone,
        x: Option<u32>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        let effect = def.effect.clone();
        let copy = self.stage_copy(def, ctx.controller, zone);
        let drop_copy = |g: &mut GameState| g.drop_copy(copy, ctx.controller, zone);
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

/// Where a copy of a card in `zone` is made and cast from (CR 707.12). One made in a library would be its top card: it is
/// staged in the hand.
pub(crate) fn copy_zone(zone: Zone) -> Zone {
    if matches!(zone, Zone::Exile | Zone::Graveyard) { zone } else { Zone::Hand }
}

/// What an immediate cast pays, and where from.
struct Bill {
    cost: Option<ManaCost>,
    less: u32,
    life: u32,
    x: Option<u32>,
    zone: Zone,
    exile_after: bool,
    copy: bool,
}

/// The spells an immediate cast of `what` allows, where it says.
fn allowed_faces(what: &Selector) -> Option<&SelectionRequirement> {
    match what {
        Selector::MatchingAmong { filter: SelectionRequirement::CastAs(f), .. }
        | Selector::ExiledThisResolution { filter: SelectionRequirement::CastAs(f) } => Some(f),
        _ => None,
    }
}

/// `cast` (an immediate-cast arm) over `card` alone, by the faces `fits` it.
fn pinned_to(cast: &Effect, card: CardId, fits: Option<SelectionRequirement>) -> Effect {
    let mut pinned = cast.clone();
    if let Effect::CastWithoutPayingImmediate { what, .. }
    | Effect::CastImmediateAnyManaType { what, .. }
    | Effect::CastImmediateForLife { what, .. }
    | Effect::CastCopyForCost { what, .. }
    | Effect::CastImmediatePayingExtra { what, .. } = &mut pinned
    {
        *what = Selector::ExactObjects(vec![card]);
        if let Some(fits) = fits {
            *what = Selector::MatchingAmong { inner: std::sync::Arc::new(what.clone()), filter: SelectionRequirement::CastAs(std::sync::Arc::new(fits)) };
        }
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
        if face.is_none() {
            let midway = Midway::free(player, zone, exile_after);
            match self.offer_extra(&mut cursor, shown, &midway, effect, events) {
                None | Some(true) => return Ok(()),
                Some(false) => {}
            }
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
                UncastDest::Cease => self.drop_copy(id, player, zone),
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
        let within = SelectionRequirement::ManaValueAtMost(mv_budget);
        let allowed = fits.clone().map_or(within.clone(), |f| within.and(f));
        let castable: Vec<(CardId, u32, String)> = offers
            .iter()
            .filter_map(|id| self.find_card_anywhere(*id))
            .filter(|c| {
                let front = !c.definition.is_land()
                    && c.definition.cost.cmc() <= mv_budget
                    && fits.as_ref().is_none_or(|f| {
                        self.evaluate_requirement_static(f, &crate::game::types::Target::Permanent(c.id), me, ctx.source)
                    })
                    && !self.cast_target_unreachable(c.id, me, None, &[]);
                front || self.has_free_face(c.id, me, zone, &allowed)
            })
            .map(|c| (c.id, c.definition.cost.cmc().min(mv_budget), c.definition.name.to_string()))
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
