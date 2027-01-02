//! The keywords that say "at the beginning of your upkeep / end step": fading (CR
//! 702.32a), vanishing (702.63a), cumulative upkeep (702.24a), echo (702.30a),
//! impending (702.176a), a Case's "to solve" (720.3a), rad counters (729.1), epic's
//! copy (702.50a) — and a Siege's defeat (310.12b), a trigger on its last defense
//! counter.
//! All are triggered abilities — the upkeep step has no turn-based actions (CR
//! 503.1) — so a Commander game puts each on the stack, where it can be answered
//! or countered. A duel keeps the older in-place sweep (`process_*`) until the
//! frozen 2-player pools' next net retrain.

use super::GameState;
use super::types::{GameEvent, PendingTriggerPush};
use crate::card::{CardId, CounterType, CumulativeUpkeepCost, Keyword};
use crate::effect::{Effect, KeywordTick};
use crate::game::effects::EffectContext;

impl GameState {
    /// The upkeep half, for the active player.
    pub(crate) fn upkeep_keywords(&mut self, events: &mut Vec<GameEvent>) {
        if !self.commander_game() {
            events.extend(self.process_cumulative_upkeep());
            events.extend(self.process_echo());
            return;
        }
        for (id, cost) in self.cumulative_upkeeps_due() {
            self.push_keyword_tick(id, KeywordTick::CumulativeUpkeep(cost));
        }
        for (id, cost) in self.echoes_due() {
            // One trigger per arrival, answered or not: the next upkeep is no
            // longer "since the beginning of your last upkeep".
            if let Some(c) = self.battlefield_find_mut(id) {
                c.echo_paid = true;
            }
            self.push_keyword_tick(id, KeywordTick::Echo(cost));
        }
    }

    /// Fading and vanishing, for the active player.
    pub(crate) fn upkeep_countdowns(&mut self, events: &mut Vec<GameEvent>) {
        if !self.commander_game() {
            events.extend(self.process_fading_vanishing());
            return;
        }
        for (id, fading) in self.countdowns_due() {
            // CR 702.63a — vanishing's is an intervening "if".
            if fading || self.counters_on(id, CounterType::Time) > 0 {
                self.push_keyword_tick(id, if fading { KeywordTick::Fading } else { KeywordTick::Vanishing });
            }
        }
    }

    /// Impending and Cases, for the active player's end step.
    pub(crate) fn end_step_keywords(&mut self, events: &mut Vec<GameEvent>) {
        if !self.commander_game() {
            events.extend(self.process_impending());
            // Before the end-step triggers, so a Case File Auditor sees "whenever you solve a Case".
            self.process_case_solves(events);
            return;
        }
        for id in self.impending_due() {
            self.push_keyword_tick(id, KeywordTick::Impending);
        }
        for id in self.cases_ready_to_solve() {
            self.push_keyword_tick(id, KeywordTick::SolveCase);
        }
    }

    /// CR 729.1 — the radiation trigger, which has no source.
    pub(crate) fn radiation_begins(&mut self, events: &mut Vec<GameEvent>) {
        if !self.commander_game() {
            events.extend(self.do_rad_counters());
        } else if self.players[self.active_player_idx].rad_counters > 0 {
            let seat = self.active_player_idx;
            let effect = Effect::KeywordTick(KeywordTick::Radiation);
            self.push_stack(crate::game::types::TriggerPush::new(CardId(0), seat, effect).build());
        }
    }

    /// CR 702.50a — epic's "at the beginning of each of your upkeeps for the rest
    /// of the game, copy this spell": a delayed trigger per epic spell.
    pub(crate) fn epic_begins(&mut self, events: &mut Vec<GameEvent>) {
        let seat = self.active_player_idx;
        if !self.commander_game() {
            events.extend(self.process_epic());
            return;
        }
        for at in 0..self.players[seat].epic_spells.len() {
            let effect = Effect::KeywordTick(KeywordTick::Epic(at as u32));
            self.push_stack(super::types::TriggerPush::new(CardId(0), seat, effect).build());
        }
    }

    /// `tick` on the stack under the active player, for the object `id` is now
    /// (CR 400.7: blinked in response, it is a new one).
    fn push_keyword_tick(&mut self, id: CardId, tick: KeywordTick) {
        let effect = self.only_while_same_object(id, Effect::KeywordTick(tick));
        // CR 603.2d — a permanent's keyword trigger is doubled like a printed one.
        let fires = self.trigger_fires(self.active_player_idx, id);
        for effect in std::iter::repeat_n(effect, fires) {
            self.push_tick_effect(id, effect);
        }
    }

    /// [`Effect::KeywordTick`] resolving. `ctx.source` is on the battlefield
    /// ([`Self::push_keyword_tick`]'s wrapper) except for radiation, epic and an
    /// exiled card's counter.
    pub(crate) fn resolve_keyword_tick(
        &mut self,
        tick: &KeywordTick,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), crate::game::GameError> {
        let seat = ctx.controller;
        match tick {
            KeywordTick::Radiation => {
                events.extend(self.radiate(seat));
                return Ok(());
            }
            KeywordTick::Epic(at) => {
                self.epic_copy(seat, *at as usize, events);
                return Ok(());
            }
            KeywordTick::CastCopies { times, loyalty } => {
                self.put_cast_copies(*times, *loyalty, ctx, events);
                return Ok(());
            }
            _ => {}
        }
        let Some(id) = ctx.source else { return Ok(()) };
        match tick {
            KeywordTick::Fading | KeywordTick::Vanishing => {
                self.countdown_tick(id, seat, matches!(tick, KeywordTick::Fading), events);
            }
            KeywordTick::Impending => self.take_time_counter(id, events),
            KeywordTick::SolveCase => self.solve_case_now(id, seat, events),
            KeywordTick::CumulativeUpkeep(cost) => {
                self.add_age_counter(id, events);
                if self.seat_prompts(seat) {
                    return self.run_effect(
                        &Effect::CumulativeUpkeepPayOrSacrifice { cost: cost.clone() },
                        ctx,
                        events,
                    );
                }
                let n = self.counters_on(id, CounterType::Age);
                let (mark, pool) = (events.len(), self.black_and_red_in_pool(seat));
                let paid = self.pay_cumulative_upkeep(id, seat, cost, n, &[], events);
                if paid {
                    let black_or_red = self.black_and_red_spent(seat, pool, &events[mark..]);
                    events.push(GameEvent::CumulativeUpkeepPaid { card_id: id, controller: seat, black_or_red });
                } else {
                    self.cumulative_upkeep_unpaid(id, seat, events, true);
                }
            }
            KeywordTick::Echo(cost) => {
                let cost = &self.echo_cost_now(id, seat, cost);
                if self.seat_prompts(seat) {
                    return self.run_effect(&Effect::EchoPayOrSacrifice { mana_cost: cost.clone() }, ctx, events);
                }
                self.echo_or_sacrifice(id, seat, cost, events);
            }
            KeywordTick::SiegeDefeated => self.cast_defeated_siege(id, seat, ctx, effect, events),
            KeywordTick::ExiledCounter(kind) => return self.exiled_counter_tick(id, *kind, ctx, events),
            KeywordTick::Radiation | KeywordTick::Epic(_) | KeywordTick::CastCopies { .. } => {}
        }
        Ok(())
    }

    fn counters_on(&self, id: CardId, kind: CounterType) -> u32 {
        self.battlefield_find(id).map_or(0, |c| c.counter_count(kind))
    }

    fn impending_due(&self) -> Vec<CardId> {
        self.battlefield
            .iter()
            .filter(|c| {
                c.controller == self.active_player_idx
                    && c.counter_count(CounterType::Time) > 0
                    && c.definition.keywords.iter().any(|k| matches!(k, Keyword::Impending(_)))
                    // CR 113.10b — a stripped permanent has no such ability.
                    && !self.lost_all_abilities(c.id)
            })
            .map(|c| c.id)
            .collect()
    }

    fn take_time_counter(&mut self, id: CardId, events: &mut Vec<GameEvent>) {
        if self.counters_on(id, CounterType::Time) > 0
            && let Some(c) = self.battlefield_find_mut(id)
        {
            c.remove_counters(CounterType::Time, 1);
            events.push(GameEvent::CounterRemoved { card_id: id, counter_type: CounterType::Time, count: 1 });
        }
    }

    /// CR 702.176a — the active player's end step takes a time counter off each
    /// impending permanent they control. No sacrifice, unlike vanishing: with
    /// the last one gone it is a creature (the layer effect reads the count).
    pub fn process_impending(&mut self) -> Vec<GameEvent> {
        let mut events = Vec::new();
        for id in self.impending_due() {
            self.take_time_counter(id, &mut events);
        }
        events
    }

    /// CR 310.12b / 704.5v — `id` has no defense counter left: its "exile it, then
    /// you may cast it transformed" goes on the stack once (the protector is
    /// cleared as the mark), and a Siege whose trigger is gone from the stack is
    /// put into its owner's graveyard. One with no back face is, too.
    pub(crate) fn siege_defeated(&mut self, id: CardId, events: &mut Vec<GameEvent>) {
        use super::types::StackItem;
        if self.stack.iter().any(|it| matches!(it, StackItem::Trigger { source, .. } if *source == id)) {
            return;
        }
        let Some(c) = self.battlefield_find(id) else { return };
        if c.protected_by.is_none() || c.definition.back_face.is_none() {
            events.extend(self.remove_to_graveyard_with_triggers(id));
            return;
        }
        let seat = c.controller;
        let effect = self.only_while_same_object(id, Effect::KeywordTick(KeywordTick::SiegeDefeated));
        if let Some(c) = self.battlefield_find_mut(id) {
            c.protected_by = None;
        }
        self.push_stack(super::types::TriggerPush::new(id, seat, effect).build());
    }

    /// The defeat trigger resolving.
    fn cast_defeated_siege(
        &mut self,
        id: CardId,
        seat: usize,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) {
        // A re-run after an answered ask finds it exiled already.
        if self.battlefield_find(id).is_some() {
            self.move_card_to(id, &crate::effect::ZoneDest::Exile, ctx, events);
        }
        let Some(card) = self.exile.iter().find(|c| c.id == id).cloned() else { return };
        let Some(back) = card.definition.back_face.clone() else { return };
        let label = format!("Cast {} without paying its mana cost?", back.name);
        let mut spell = card;
        spell.set_definition(std::sync::Arc::new(*back));
        if !self.seat_prompts(seat) {
            if let Some(aim) = self.auto_cast_aim(&spell, seat, 0) {
                self.cast_transformed_from_exile(id, seat, aim, events);
            }
            return;
        }
        let mut cursor = 0;
        let kind = crate::decision::OptionalKind::CastFree;
        let Some(yes) = self.ask_seat_bool(&mut cursor, seat, label, id, effect, kind) else { return };
        if yes {
            let Some(aim) = self.ask_cast_aim(&mut cursor, &spell, seat, 0, effect) else { return };
            self.clear_answer_log();
            if let Some(aim) = aim {
                self.cast_transformed_from_exile(id, seat, aim, events);
            }
        } else {
            self.clear_answer_log();
        }
    }

    /// The active player's fading (`true`) and vanishing permanents.
    fn countdowns_due(&self) -> Vec<(CardId, bool)> {
        self.battlefield
            .iter()
            .filter(|c| c.controller == self.active_player_idx)
            // CR 702.63c — one tick an instance.
            .flat_map(|c| {
                c.definition.keywords.iter().filter_map(|k| match k {
                    Keyword::Fading(_) => Some((c.id, true)),
                    Keyword::Vanishing(_) => Some((c.id, false)),
                    _ => None,
                })
            })
            // CR 113.10b — a stripped permanent has no such ability.
            .filter(|(id, _)| !self.lost_all_abilities(*id))
            .collect()
    }

    /// CR 702.32a — fading takes a fade counter off, or sacrifices the permanent
    /// if it can't. CR 702.63a — vanishing takes a time counter off; its
    /// sacrifice is the last-counter trigger in `vanishing.rs`.
    fn countdown_tick(&mut self, id: CardId, seat: usize, fading: bool, events: &mut Vec<GameEvent>) {
        if !fading {
            self.take_time_counter(id, events);
        } else if self.counters_on(id, CounterType::Fade) > 0 {
            if let Some(c) = self.battlefield_find_mut(id) {
                c.remove_counters(CounterType::Fade, 1);
            }
            events.push(GameEvent::CounterRemoved { card_id: id, counter_type: CounterType::Fade, count: 1 });
        } else {
            // CR 700.4 — the shared sacrifice helper emits the full event set
            // (CreatureDied included) and the die snapshot.
            self.sacrifice_if_still(id, seat, events);
        }
    }

    /// CR 702.32 / 702.63 — [`Self::countdown_tick`] on each of the active
    /// player's fading and vanishing permanents, in place.
    pub fn process_fading_vanishing(&mut self) -> Vec<GameEvent> {
        let active = self.active_player_idx;
        let mut events = Vec::new();
        for (id, fading) in self.countdowns_due() {
            self.countdown_tick(id, active, fading, &mut events);
        }
        events
    }

    /// CR 701.21a — only its controller sacrifices it: a permanent that changed
    /// hands while its keyword's trigger waited stays.
    fn sacrifice_if_still(&mut self, id: CardId, seat: usize, events: &mut Vec<GameEvent>) {
        if self.battlefield_find(id).is_some_and(|c| c.controller == seat) {
            self.sacrifice_one(id, seat, events);
        }
    }

    /// Each cumulative upkeep on the active player's permanents.
    fn cumulative_upkeeps_due(&self) -> Vec<(CardId, CumulativeUpkeepCost)> {
        let active = self.active_player_idx;
        // Computed keywords so a granted cumulative upkeep (Mana Chains' Aura)
        // ticks too. Gated, since almost no board carries it — and the gate runs
        // *outside* the scope, as in `do_untap`: inside one,
        // `board_keyword_matching` reads `frozen_effects()`, which pays the very
        // gather the gate exists to avoid. Outside, it answers off the
        // printed/instance legs and `keyword_grant_in_scope`.
        let upkeep_keyword_possible =
            self.board_keyword_matching(|k| matches!(k, Keyword::CumulativeUpkeep(_)));
        if !upkeep_keyword_possible {
            Vec::new()
        } else {
            self.with_frozen_layers(|g| {
                g.compute_battlefield()
                    .iter()
                    .filter(|c| c.controller == active)
                    // CR 702.24b — multiple instances each trigger separately,
                    // and each counts every age counter on the permanent.
                    .flat_map(|c| {
                        c.keywords().iter().filter_map(move |k| match k {
                            Keyword::CumulativeUpkeep(cost) => Some((c.id, cost.clone())),
                            _ => None,
                        })
                    })
                    .collect()
            })
        }
    }

    /// CR 702.24a / 614.16 — the age counter is a placement: doubled under
    /// Doubling Season, never put on under Solemnity (CR 122.1).
    fn add_age_counter(&mut self, id: CardId, events: &mut Vec<GameEvent>) {
        let put = self.place_counters(id, CounterType::Age, 1);
        if put > 0 {
            events.push(GameEvent::CounterAdded {
                card_id: id,
                counter_type: CounterType::Age,
                count: put,
                placer: self.resolution_causer,
            });
        }
    }

    /// CR 702.24 — cumulative upkeep in place: each permanent gets an age
    /// counter, then its controller pays the cost once per age counter on it or
    /// sacrifices it. A prompting controller decides on the stack.
    pub fn process_cumulative_upkeep(&mut self) -> Vec<GameEvent> {
        let active = self.active_player_idx;
        let mut events = Vec::new();
        for (id, cost) in self.cumulative_upkeeps_due() {
            self.add_age_counter(id, &mut events);
            if self.seat_prompts(active) {
                self.push_tick_effect(id, Effect::CumulativeUpkeepPayOrSacrifice { cost });
                continue;
            }
            let n = self.battlefield_find(id).map_or(1, |c| c.counter_count(CounterType::Age));
            let (mark, pool) = (events.len(), self.black_and_red_in_pool(active));
            if self.pay_cumulative_upkeep(id, active, &cost, n, &[], &mut events) {
                let black_or_red = self.black_and_red_spent(active, pool, &events[mark..]);
                events.push(GameEvent::CumulativeUpkeepPaid { card_id: id, controller: active, black_or_red });
            } else {
                self.cumulative_upkeep_unpaid(id, active, &mut events, false);
            }
        }
        events
    }

    pub(super) fn push_tick_effect(&mut self, id: CardId, effect: Effect) {
        self.push_pending_trigger(
            PendingTriggerPush {
                from_mana_ability: false,
                x_value: 0,
                converged_value: 0,
                mana_spent: 0,
                actor: None,
                source: id,
                controller: self.active_player_idx,
                effect,
                subject: None,
                event_amount: 0,
                mode: None,
                intervening_if: None,
            },
            None,
        );
    }

    /// CR 702.24a — an unpaid upkeep: the "doesn't pay" event fires before the
    /// sacrifice, while the permanent and its age counters are there to be read.
    /// `resolving`: `events` will be dispatched again, so it isn't added there.
    pub(crate) fn cumulative_upkeep_unpaid(
        &mut self,
        id: CardId,
        seat: usize,
        events: &mut Vec<GameEvent>,
        resolving: bool,
    ) {
        let unpaid = GameEvent::CumulativeUpkeepUnpaid { card_id: id, player: seat };
        self.dispatch_triggers_for_events(std::slice::from_ref(&unpaid));
        if !resolving {
            events.push(unpaid);
        }
        self.sacrifice_if_still(id, seat, events);
    }

    /// The objects a prompting payer picks among for `n` payments of `cost`, how
    /// many, and the prompt; `None` for a cost with nothing to pick.
    pub(crate) fn cumulative_upkeep_picks(
        &self,
        id: CardId,
        seat: usize,
        cost: &CumulativeUpkeepCost,
        n: u32,
    ) -> Option<(Vec<CardId>, u32, &'static str)> {
        let theirs = |keep: &dyn Fn(&Self, &crate::card::CardInstance) -> bool| -> Vec<CardId> {
            self.battlefield
                .iter()
                .filter(|c| !self.same_team(seat, c.controller) && keep(self, c))
                .map(|c| c.id)
                .collect()
        };
        // "A land you don't control": a teammate's will do.
        let not_mine = || -> Vec<CardId> {
            self.battlefield.iter().filter(|c| c.controller != seat && self.is_land_now(c)).map(|c| c.id).collect()
        };
        match cost {
            CumulativeUpkeepCost::Sacrifice(filter) => Some((
                self.sacrifice_candidates(seat, filter, Some(id)).into_iter().filter(|&c| c != id).collect(),
                n,
                "Choose what to sacrifice",
            )),
            CumulativeUpkeepCost::Discard(per) => {
                Some((self.players[seat].hand.iter().map(|c| c.id).collect(), per * n, "Choose what to discard"))
            }
            CumulativeUpkeepCost::GainControlOfLand => {
                Some((not_mine(), n, "Choose the lands to take"))
            }
            CumulativeUpkeepCost::PutCounterOnOpponentCreature(_) => {
                Some((theirs(&|g, c| g.computed_is_creature(c)), 1, "Choose the creature to put the first counter on"))
            }
            _ => None,
        }
    }

    pub(crate) fn black_and_red_in_pool(&self, seat: usize) -> u32 {
        let pool = &self.players[seat].mana_pool;
        pool.amount(crate::mana::Color::Black) + pool.amount(crate::mana::Color::Red)
    }

    /// The {B} and {R} a payment used: what was floating, plus what it tapped for, less what is left.
    pub(crate) fn black_and_red_spent(&self, seat: usize, before: u32, paid: &[GameEvent]) -> u32 {
        use crate::mana::Color::{Black, Red};
        let made = paid
            .iter()
            .filter(|e| matches!(e, GameEvent::ManaAdded { player, color: Black | Red, .. } if *player == seat))
            .count() as u32;
        (before + made).saturating_sub(self.black_and_red_in_pool(seat))
    }

    /// Pay `cost` `n` times for `id`, all or nothing (CR 702.24a); false if
    /// `seat` can't. `picks` are a prompting payer's choices, else the headless
    /// ones below.
    pub(crate) fn pay_cumulative_upkeep(
        &mut self,
        id: CardId,
        seat: usize,
        cost: &CumulativeUpkeepCost,
        n: u32,
        picks: &[CardId],
        events: &mut Vec<GameEvent>,
    ) -> bool {
        match cost {
            CumulativeUpkeepCost::Mana(mc) => {
                // Total = cost × age counters (repeat the pip list N times).
                let mut symbols = Vec::new();
                for _ in 0..n {
                    symbols.extend(mc.symbols.iter().cloned());
                }
                // Auto-tap: an upkeep step starts with an empty pool, so a
                // pool-only payment would sacrifice everything.
                let kind = crate::mana::SpellKind { cumulative_upkeep: true, ..Default::default() };
                match self.try_pay_with_auto_tap_kind(seat, &crate::mana::ManaCost::new(symbols), false, &kind) {
                    Ok(receipt) => {
                        events.extend(receipt.auto_events);
                        true
                    }
                    Err(_) => false,
                }
            }
            CumulativeUpkeepCost::ManaAndLife(mc, per) => {
                self.pay_cumulative_mana_and_life(seat, mc, *per, n, events)
            }
            CumulativeUpkeepCost::Life(per) => {
                let total = per * n;
                // Auto-pay life only while it leaves the player alive.
                if self.life_to_pay(seat) > total as i32 {
                    self.pay_life(seat, total, events);
                    true
                } else {
                    false
                }
            }
            CumulativeUpkeepCost::FlipCoin => {
                // Always payable — one flip per age counter; each fires
                // the controller's win/lose-a-flip triggers (CR 705.1).
                // Events are returned for the caller's single dispatch.
                for _ in 0..n {
                    if self.flip_one_coin(seat) {
                        events.push(GameEvent::CoinFlipWon { player: seat });
                    } else {
                        events.push(GameEvent::CoinFlipLost { player: seat });
                    }
                }
                true
            }
            CumulativeUpkeepCost::PutCounterOnSelf(kind) => {
                // Always payable — the permanent pays with its own body.
                let put = self.place_counters(id, *kind, n);
                events.push(GameEvent::CounterAdded {
                    card_id: id,
                    counter_type: *kind,
                    count: put, placer: self.resolution_causer,
                });
                true
            }
            // CR 121.3 — a player who can't draw can't choose to pay it.
            CumulativeUpkeepCost::Draw(_) if self.players_cant_draw(seat) => false,
            CumulativeUpkeepCost::Draw(per) => {
                self.draw_n(seat, (per * n) as usize, events);
                true
            }
            CumulativeUpkeepCost::Discard(per) => {
                let total = (per * n) as usize;
                let mut hand: Vec<(u32, CardId)> =
                    self.players[seat].hand.iter().map(|c| (c.definition.cost.cmc(), c.id)).collect();
                if hand.len() < total {
                    return false;
                }
                hand.sort_by_key(|&(mv, cid)| (!picks.contains(&cid), mv, cid));
                for (_, cid) in hand.into_iter().take(total) {
                    self.discard_card_not_effect(seat, cid, events);
                }
                true
            }
            CumulativeUpkeepCost::ExileTop(per) => {
                let total = (per * n) as usize;
                if self.players[seat].library.len() < total {
                    false
                } else {
                    let ctx = crate::game::effects::EffectContext::for_ability(id, seat, None);
                    let exile = crate::effect::Effect::ExileTopOfLibrary {
                        who: crate::effect::Selector::You,
                        amount: crate::effect::Value::Const(total as i32),
                        link_to_source: false,
                        face_down: false,
                    };
                    let _ = self.run_effect(&exile, &ctx, events);
                    true
                }
            }
            CumulativeUpkeepCost::AddMana(color) => {
                self.players[seat].mana_pool.add(*color, n);
                for _ in 0..n {
                    events.push(GameEvent::ManaAdded { player: seat, color: *color, source: Some(id) });
                }
                true
            }
            CumulativeUpkeepCost::OpponentCreatesSurvivor => {
                // The payer's ballot, headless pick the living opponent with the fewest
                // creatures (lowest seat breaks ties) takes the tokens.
                let mut ballot: Vec<usize> =
                    (0..self.players.len()).filter(|&s| self.players[s].is_alive() && !self.same_team(seat, s)).collect();
                ballot.sort_by_key(|&s| {
                    self.battlefield.iter().filter(|c| c.controller == s && self.computed_is_creature(c)).count()
                });
                // CR 702.24a — a choice for each age counter.
                let picks = self.name_seats_for_each(seat, id, &ballot, n, "Choose the opponent who creates a Survivor");
                match picks {
                    picks if !picks.is_empty() => {
                        let survivor = crate::card::TokenDefinition {
                            name: "Survivor".into(),
                            power: 1,
                            toughness: 1,
                            card_types: vec![crate::card::CardType::Creature],
                            colors: vec![crate::mana::Color::Red],
                            subtypes: crate::card::Subtypes {
                                creature_types: vec![crate::card::CreatureType::Survivor],
                                ..Default::default()
                            },
                            ..Default::default()
                        };
                        let definition = std::sync::Arc::new(survivor);
                        for (opp, n) in picks {
                            let make = crate::effect::Effect::CreateToken {
                                who: crate::effect::PlayerRef::You,
                                count: crate::effect::Value::Const(n as i32),
                                definition: definition.clone(),
                            };
                            let ctx = crate::game::effects::EffectContext::for_ability(id, opp, None);
                            let _ = self.run_effect(&make, &ctx, events);
                        }
                        true
                    }
                    _ => false,
                }
            }
            CumulativeUpkeepCost::OpponentGainsLife(per) => {
                // The payer's ballot, headless pick the living opponent with the most life
                // (lowest seat breaks ties) gains it all.
                let mut ballot: Vec<usize> =
                    (0..self.players.len()).filter(|&s| self.players[s].is_alive() && !self.same_team(seat, s)).collect();
                ballot.sort_by_key(|&s| std::cmp::Reverse(self.players[s].life));
                let picks = self.name_seats_for_each(seat, id, &ballot, n, "Choose the opponent who gains the life");
                match picks {
                    picks if !picks.is_empty() => {
                        for (opp, n) in picks {
                            let gain = crate::effect::Effect::GainLife {
                                who: crate::effect::Selector::You,
                                amount: crate::effect::Value::Const((per * n) as i32),
                            };
                            let ctx = crate::game::effects::EffectContext::for_ability(id, opp, None);
                            let _ = self.run_effect(&gain, &ctx, events);
                        }
                        true
                    }
                    _ => false,
                }
            }
            CumulativeUpkeepCost::PutCounterOnOpponentCreature(kind) => {
                // "Put a +1/+1 counter on a creature an opponent controls", once
                // for each age counter: a person picks each time, anyone else puts
                // all on one (the opponents' smallest, lowest id on a tie).
                let mut theirs: Vec<(i32, CardId)> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller != seat && !self.same_team(seat, c.controller))
                    .filter(|c| self.computed_is_creature(c))
                    .map(|c| (self.effective_power_on(c), c.id))
                    .collect();
                theirs.sort_unstable();
                let theirs: Vec<CardId> = theirs.into_iter().map(|(_, id)| id).collect();
                let Some(first) = picks.first().or(theirs.first()).copied() else { return false };
                let mut puts = vec![(first, 1)];
                for _ in 1..n {
                    let prompt = "Choose the creature to put the next counter on";
                    let next = self.person_picks(seat, Some(id), prompt, &theirs, (1, 1), crate::decision::PickValue::Cost);
                    let next = next.and_then(|v| v.first().copied()).unwrap_or(first);
                    match puts.iter_mut().find(|(c, _)| *c == next) {
                        Some((_, count)) => *count += 1,
                        None => puts.push((next, 1)),
                    }
                }
                for (card_id, count) in puts {
                    let count = self.place_counters(card_id, *kind, count);
                    events.push(GameEvent::CounterAdded { card_id, counter_type: *kind, count, placer: Some(seat) });
                }
                true
            }
            CumulativeUpkeepCost::GraveyardCardsToBottom(per) => {
                self.pay_graveyard_cards_to_bottom(seat, *per as usize, n as usize, events)
            }
            CumulativeUpkeepCost::GainControlOfLand => {
                // The payer's pick: untapped lands first, from the
                // opponent with the most lands (lowest id breaks ties).
                let land_count = |s: usize| self.lands_controlled_by(s);
                let mut cands: Vec<(std::cmp::Reverse<usize>, bool, CardId)> = self
                    .battlefield
                    .iter()
                    .filter(|c| c.controller != seat)
                    .filter(|c| self.is_land_now(c))
                    // An opponent's before a teammate's.
                    .map(|c| {
                        let theirs = if self.same_team(seat, c.controller) { 0 } else { 1 + land_count(c.controller) };
                        (std::cmp::Reverse(theirs), c.tapped, c.id)
                    })
                    .collect();
                if cands.len() >= n as usize {
                    cands.sort_by_key(|&(lands, tapped, cid)| (!picks.contains(&cid), lands, tapped, cid));
                    for (_, _, cid) in cands.into_iter().take(n as usize) {
                        self.layer_control(cid, seat, None);
                    }
                    true
                } else {
                    false
                }
            }
            CumulativeUpkeepCost::Sacrifice(filter) => {
                // Need N matching permanents (other than the source) to pay.
                let cands = self.sacrifice_candidates(seat, filter, Some(id));
                let cands: Vec<CardId> = cands.into_iter().filter(|&c| c != id).collect();
                if cands.len() >= n as usize {
                    let pick = if picks.len() == n as usize {
                        picks.to_vec()
                    } else {
                        self.auto_pick_sacrifices(&cands, n as usize, Some(id), false, false)
                    };
                    self.sacrifice_group(pick, seat, events);
                    true
                } else {
                    false
                }
            }
        }
    }

    /// `n` times one of `seats`, by `seat`'s choice, each with how often; nobody asked: all on the first.
    fn name_seats_for_each(&mut self, seat: usize, source: CardId, seats: &[usize], n: u32, prompt: &str) -> Vec<(usize, u32)> {
        if seats.is_empty() {
            return Vec::new();
        }
        if seats.len() == 1 || !self.poses_to_person(seat) {
            return self.name_seat(seat, source, seats, prompt).map(|s| (s, n)).into_iter().collect();
        }
        let mut out: Vec<(usize, u32)> = Vec::new();
        for _ in 0..n {
            let s = self.name_seat(seat, source, seats, prompt).unwrap_or(seats[0]);
            match out.iter_mut().find(|o| o.0 == s) {
                Some(o) => o.1 += 1,
                None => out.push((s, 1)),
            }
        }
        out
    }

    /// What `id`'s echo costs as it resolves (CR 608.2): a waiver gone since is none, a life total is today's.
    fn echo_cost_now(&self, id: CardId, seat: usize, was: &Option<crate::mana::ManaCost>) -> Option<crate::mana::ManaCost> {
        if !matches!(was, Some(c) if c.symbols.is_empty())
            && !self.battlefield_find(id).is_some_and(|c| c.definition.keywords.contains(&Keyword::EchoLifeTotal))
        {
            return was.clone();
        }
        let waived = self.battlefield.iter().any(|c| {
            c.controller == seat
                && self.live_statics(c).iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::EchoCostsZero))
        });
        let Some(c) = self.battlefield_find(id).filter(|_| !waived) else { return was.clone() };
        c.definition
            .keywords
            .iter()
            .find_map(|k| match k {
                Keyword::Echo(cost) => Some(Some(cost.clone())),
                Keyword::EchoLifeTotal => {
                    let life = self.effective_life(seat).max(0) as u32;
                    Some(Some(crate::mana::cost(&[crate::mana::generic(life)])))
                }
                Keyword::EchoDiscard | Keyword::EchoSacrifice { .. } => Some(None),
                _ => None,
            })
            .unwrap_or_else(|| was.clone())
    }

    /// The active player's unpaid echoes: permanents that came under their
    /// control since their last upkeep. `None` is echo—discard a card.
    fn echoes_due(&self) -> Vec<(CardId, Option<crate::mana::ManaCost>)> {
        let active = self.active_player_idx;
        let waived = || {
            self.battlefield.iter().any(|c| {
                c.controller == active
                    && self.live_statics(c).iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::EchoCostsZero))
            })
        };
        self.battlefield
            .iter()
            .filter(|c| c.controller == active && !c.echo_paid)
            .filter_map(|c| {
                c.definition.keywords.iter().find_map(|k| match k {
                    Keyword::Echo(_)
                    | Keyword::EchoLifeTotal
                    | Keyword::EchoDiscard
                    | Keyword::EchoSacrifice { .. }
                        if waived() =>
                    {
                        Some((c.id, Some(crate::mana::ManaCost::default())))
                    }
                    Keyword::Echo(cost) => Some((c.id, Some(cost.clone()))),
                    Keyword::EchoLifeTotal => Some((
                        c.id,
                        Some(crate::mana::cost(&[crate::mana::generic(self.effective_life(active).max(0) as u32)])),
                    )),
                    Keyword::EchoDiscard | Keyword::EchoSacrifice { .. } => Some((c.id, None)),
                    _ => None,
                })
            })
            .filter(|(id, _)| !self.lost_all_abilities(*id))
            .collect()
    }

    /// What a permanent's echo has its controller sacrifice (Skizzik Surger).
    pub(crate) fn echo_sacrifice_cost(
        &self,
        id: CardId,
    ) -> Option<(std::sync::Arc<crate::card::SelectionRequirement>, u32)> {
        self.battlefield_find(id)?.definition.keywords.iter().find_map(|k| match k {
            Keyword::EchoSacrifice { filter, count } => Some((filter.clone(), *count)),
            _ => None,
        })
    }

    /// CR 702.30a — echo in place: each permanent whose echo is due is sacrificed
    /// unless its cost is paid. A prompting controller decides on the stack.
    pub fn process_echo(&mut self) -> Vec<GameEvent> {
        let active = self.active_player_idx;
        let mut events = Vec::new();
        for (id, cost) in self.echoes_due() {
            if self.seat_prompts(active) {
                self.push_tick_effect(id, Effect::EchoPayOrSacrifice { mana_cost: cost });
                continue;
            }
            self.echo_or_sacrifice(id, active, &cost, &mut events);
        }
        events
    }

    fn echo_or_sacrifice(
        &mut self,
        id: CardId,
        seat: usize,
        cost: &Option<crate::mana::ManaCost>,
        events: &mut Vec<GameEvent>,
    ) {
        let paid = match cost {
            // Auto-tap lands like a real payment — at upkeep the pool is
            // empty, so pool-only payment would always sacrifice.
            Some(mc) => match self.try_pay_with_auto_tap(seat, mc) {
                Ok(receipt) => {
                    events.extend(receipt.auto_events);
                    true
                }
                Err(_) => false,
            },
            None if let Some((filter, count)) = self.echo_sacrifice_cost(id) => {
                let cands = self.sacrifice_candidates(seat, &filter, Some(id));
                let picks = self.auto_pick_sacrifices(&cands, count as usize, Some(id), false, false);
                let enough = picks.len() == count as usize;
                if enough {
                    self.sacrifice_group(picks, seat, events);
                }
                enough
            }
            None => {
                // Echo—Discard a card: auto-discard the lowest-MV hand
                // card if the hand isn't empty.
                let pick = self.players[seat]
                    .hand
                    .iter()
                    .min_by_key(|c| c.definition.cost.cmc())
                    .map(|c| c.id);
                match pick {
                    Some(cid) => self.discard_card_not_effect(seat, cid, events),
                    None => false,
                }
            }
        };
        if paid {
            if let Some(c) = self.battlefield_find_mut(id) {
                c.echo_paid = true;
            }
            events.push(GameEvent::EchoPaid { card_id: id, controller: seat });
        } else {
            self.sacrifice_if_still(id, seat, events);
        }
    }
}
