//! The planar die outside the special action (CR 901.9): Fractured
//! Powerstone's "{T}: Roll the planar die", and Ichor Elixir's extra die,
//! which also reaches the special action.

use rand::seq::SliceRandom;

use super::EffectContext;
use crate::card::{CardId, CardInstance, CounterType, Keyword, MayPlayDuration, SelectionRequirement};
use crate::effect::{Effect, EventKind, PlanarAct, PlayerRef, Selector, StaticEffect, Value};
use crate::mana::Color;
use crate::game::layers::{
    AffectedPermanents, ContinuousEffect, EffectDuration, Layer, Modification, PtSublayer,
};
use crate::game::types::{GameError, GameEvent, PendingTriggerPush, PlanarFace, Target};
use crate::game::{GameState, selector_to_affected};

/// What lasts "until a player planeswalks" (`GameState::planar_holds_end`),
/// and two holds that outlast that.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct PlanarHolds {
    /// Agyrem: seats creatures can't attack.
    pub(crate) no_attacks_on: Vec<usize>,
    /// Eloren Wilds: seats that can't cast spells.
    pub(crate) silenced: Vec<usize>,
    /// Celestine Reef: seats that can't lose the game.
    pub(crate) cant_lose: Vec<usize>,
    /// Chaotic Aether.
    pub(crate) blanks_are_chaos: bool,
    /// CR 901.15 — one planar deck, the planar controller's while they are it.
    #[serde(default)]
    pub(crate) communal: bool,
    /// Fixed Point in Time: until this seat's next turn, planeswalking off the
    /// die is chaos.
    pub(crate) walks_are_chaos_until_turn_of: Option<usize>,
    /// Mount Keralia: (seat, plane name), for the rest of the game.
    pub(crate) shields: Vec<(usize, String)>,
}

impl GameState {
    /// One planar-die result for `seat`. With an Ichor Elixir under `seat`'s
    /// control, one extra die is rolled per Elixir and all but one ignored:
    /// the roller keeps chaos over planeswalking over a blank.
    pub(crate) fn planar_die_face(&mut self, seat: usize) -> PlanarFace {
        let extra = self
            .battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .flat_map(|c| self.live_statics(c).iter())
            .filter(|sa| matches!(sa.effect, StaticEffect::ExtraPlanarDie))
            .count();
        let rank = |f: &PlanarFace| match f {
            PlanarFace::Chaos => 2,
            PlanarFace::Planeswalker => 1,
            PlanarFace::Blank => 0,
        };
        (0..=extra)
            .map(|_| self.roll_one_planar_die(seat))
            .max_by_key(rank)
            .unwrap_or(PlanarFace::Blank)
    }

    /// Susan Foreman's replacement (`StaticEffect::PlaneswalkSeesTopTwo`):
    /// before `seat` planeswalks, it keeps one of its planar deck's top two
    /// on top and puts the other on the bottom. Asked like an as-enters
    /// choice: a prompting seat's policy answers (option 0 keeps the top).
    pub(crate) fn order_top_two_planes(&mut self, seat: usize) {
        let has = self.battlefield.iter().any(|c| {
            c.controller == seat
                && self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::PlaneswalkSeesTopTwo))
        });
        let deck = &self.players[seat].planar_deck;
        if !has || deck.len() < 2 {
            return;
        }
        let source = self
            .battlefield
            .iter()
            .find(|c| {
                c.controller == seat
                    && self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::PlaneswalkSeesTopTwo))
            })
            .map_or(deck[0].id, |c| c.id);
        let decision = crate::decision::Decision::ChooseOption {
            source,
            prompt: "Which plane stays on top?".into(),
            options: vec![deck[0].definition.name.to_string(), deck[1].definition.name.to_string()],
        };
        let answer = if let Some(answer) = self.rehearsed_answer(seat, &decision) {
            answer
        } else if self.seat_prompts(seat) {
            crate::server::bot::decide_pending_policy(
                self,
                seat,
                &crate::server::bot::EvalWeights::default(),
                &decision,
                false,
            )
        } else {
            self.decider.decide(&decision)
        };
        let keep_second = matches!(answer, crate::decision::DecisionAnswer::Amount(1));
        let deck = &mut self.players[seat].planar_deck;
        let bottom = deck.remove(usize::from(!keep_second));
        deck.push(bottom);
    }

    fn roll_one_planar_die(&mut self, seat: usize) -> PlanarFace {
        match self.roll_one_die(seat, 6) {
            1 => PlanarFace::Planeswalker,
            2 => PlanarFace::Chaos,
            _ => PlanarFace::Blank,
        }
    }

    /// `Effect::RollPlanarDie` — CR 901.9d: the roll reports no numeric
    /// result, then chaos ensues or `seat` planeswalks.
    pub(super) fn roll_planar_die_for_effect(&mut self, seat: usize, events: &mut Vec<GameEvent>) {
        let face = self.planar_die_face(seat);
        events.push(GameEvent::DiceRolled { player: seat, count: 1, high: 0 });
        self.planar_die_came_up(seat, face, events);
    }

    /// CR 901.9a-c: what the face `player` rolled does.
    pub(in crate::game) fn planar_die_came_up(&mut self, player: usize, face: PlanarFace, events: &mut Vec<GameEvent>) {
        events.push(GameEvent::PlanarDieRolled { player, face });
        let holds = &self.cold.planar;
        let face = match face {
            PlanarFace::Blank if holds.blanks_are_chaos => PlanarFace::Chaos,
            PlanarFace::Planeswalker if holds.walks_are_chaos_until_turn_of.is_some() => PlanarFace::Chaos,
            face => face,
        };
        match face {
            PlanarFace::Blank => {}
            PlanarFace::Chaos => self.chaos_ensues(player),
            PlanarFace::Planeswalker => {
                let plane = self.planeswalk(player);
                events.extend(plane.map(|card_id| GameEvent::Planeswalked { player, card_id }));
            }
        }
    }

    /// CR 311.5 — the face-up planes are the planar controller's.
    pub(crate) fn sync_planar_controller(&mut self) {
        if self.command_zone_sources().next().is_none() {
            return;
        }
        let seat = self.planar_controller();
        if self.cold.planar.communal {
            self.pass_planar_deck(seat);
        }
        for id in self.face_up_planes() {
            if let Some(c) = self.command_card_mut(id) {
                c.controller = seat;
            }
        }
        self.renew_matrix_permission(seat);
    }

    /// CR 901.15b — the communal planar deck, and what is face up off it, is `to`'s now.
    pub(crate) fn pass_planar_deck(&mut self, to: usize) {
        for q in (0..self.players.len()).filter(|&q| q != to) {
            let of_the_planes = |c: &CardInstance| c.definition.is_plane() || c.definition.is_phenomenon();
            if self.players[q].planar_deck.is_empty() && !self.players[q].command.iter().any(of_the_planes) {
                continue;
            }
            let p = &mut self.players[q];
            let mut deck: Vec<CardInstance> = p.planar_deck.drain(..).collect();
            let (mut up, rest): (Vec<CardInstance>, Vec<_>) = p.command.drain(..).partition(of_the_planes);
            p.command.extend(rest);
            for c in deck.iter_mut().chain(&mut up) {
                (c.owner, c.controller) = (to, to);
            }
            self.players[to].planar_deck.extend(deck);
            self.players[to].command.extend(up);
        }
    }

    /// A player planeswalks: what was to last until then ends, and what a plane
    /// phased out comes back.
    pub(crate) fn planar_holds_end(&mut self) {
        let holds = &self.cold.planar;
        if !holds.no_attacks_on.is_empty() || !holds.silenced.is_empty() || !holds.cant_lose.is_empty() {
            let holds = &mut self.cold.planar;
            holds.cant_lose.clear();
            let (open, heard) = (std::mem::take(&mut holds.no_attacks_on), std::mem::take(&mut holds.silenced));
            for p in open {
                self.players[p].attackable_only_by_until_next_turn = None;
            }
            for p in heard {
                self.players[p].silenced_this_turn = self.players[p].silenced_until_their_turn;
            }
        }
        if !self.phased_out.is_empty() {
            let mut events = Vec::new();
            for id in self.face_up_planes() {
                self.phase_in_held_by(id, &mut events);
            }
            self.dispatch_triggers_for_events(&events);
        }
    }

    /// The top of `seat`'s planar deck down to its `n`th plane card (all of it
    /// when there are fewer), taken off the deck.
    fn reveal_planes(&mut self, seat: usize, n: usize) -> Vec<CardInstance> {
        let deck = &mut self.players[seat].planar_deck;
        let mut planes = 0;
        let end = deck
            .iter()
            .position(|c| {
                planes += usize::from(c.definition.is_plane());
                planes == n
            })
            .map_or(deck.len(), |i| i + 1);
        deck.drain(..end).collect()
    }

    /// `Effect::Planar`.
    pub(super) fn run_planar_act(
        &mut self,
        act: &PlanarAct,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let you = ctx.controller;
        let mut queue: Vec<PendingTriggerPush> = Vec::new();
        match act {
            PlanarAct::AddPlane | PlanarAct::MergeTwo => {
                let n = if matches!(act, PlanarAct::AddPlane) { 1 } else { 2 };
                let revealed = self.reveal_planes(you, n);
                if !revealed.iter().any(|c| c.definition.is_plane()) {
                    self.players[you].planar_deck.extend(revealed);
                    return Ok(());
                }
                if n == 2 {
                    self.leave_planes(you, &mut queue);
                } else {
                    self.planar_holds_end();
                }
                for card in revealed {
                    if card.definition.is_plane() {
                        let card_id = self.turn_up_plane(you, card, &mut queue);
                        events.push(GameEvent::Planeswalked { player: you, card_id });
                    } else {
                        self.players[you].planar_deck.push(card);
                    }
                }
            }
            PlanarAct::KeepOneOfFive => {
                let mut planes = 0;
                let shown: Vec<(usize, String)> = self.players[you]
                    .planar_deck
                    .iter()
                    .enumerate()
                    .take_while(|(_, c)| {
                        let more = planes < 5;
                        planes += usize::from(c.definition.is_plane());
                        more
                    })
                    .filter(|(_, c)| c.definition.is_plane())
                    .map(|(i, c)| (i, c.definition.name.to_string()))
                    .collect();
                if shown.is_empty() {
                    return Ok(());
                }
                let mut cursor = 0;
                let names = shown.iter().map(|(_, n)| n.clone()).collect();
                let source = ctx.source.unwrap_or(CardId(0));
                let Some(pick) = self.ask_seat_option(&mut cursor, you, "Which plane goes on top?".into(), source, names, effect)
                else {
                    return Ok(());
                };
                self.clear_answer_log();
                let keep = shown[pick].0;
                let mut revealed = self.reveal_planes(you, 5);
                let kept = revealed.remove(keep);
                revealed.shuffle(&mut self.rng.draw());
                let deck = &mut self.players[you].planar_deck;
                deck.insert(0, kept);
                deck.extend(revealed);
            }
            PlanarAct::ChaosOnNextPlane | PlanarAct::ChaosOnTop(_) => {
                let revealed = match act {
                    PlanarAct::ChaosOnTop(n) => {
                        let deck = &mut self.players[you].planar_deck;
                        let n = usize::from(*n).min(deck.len());
                        deck.drain(..n).collect()
                    }
                    _ => self.reveal_planes(you, 1),
                };
                for card in &revealed {
                    queue.extend(self.planar_trigger_pushes(card, EventKind::ChaosEnsues, you));
                }
                self.players[you].planar_deck.extend(revealed);
            }
            PlanarAct::PeekMayBottom => {
                let Some(top) = self.players[you].planar_deck.first().map(|c| c.definition.name) else { return Ok(()) };
                let mut cursor = 0;
                let source = ctx.source.unwrap_or(CardId(0));
                let options = vec!["Keep it on top".into(), "Put it on the bottom".into()];
                let Some(pick) = self.ask_seat_option(&mut cursor, you, format!("{top} is on top of your planar deck"), source, options, effect)
                else {
                    return Ok(());
                };
                self.clear_answer_log();
                if pick == 1 {
                    self.players[you].planar_deck.rotate_left(1);
                }
            }
            PlanarAct::NoAttacksOnYou => {
                let none = crate::card::SelectionRequirement::Any.negate();
                self.players[you].attackable_only_by_until_next_turn = Some(std::sync::Arc::new(none));
                self.cold.planar.no_attacks_on.push(you);
            }
            PlanarAct::Silence { who } => {
                for p in self.resolve_players(who, ctx) {
                    self.players[p].silenced_this_turn = true;
                    self.cold.planar.silenced.push(p);
                }
            }
            PlanarAct::CantLose => self.cold.planar.cant_lose.push(you),
            PlanarAct::BlanksAreChaos => self.cold.planar.blanks_are_chaos = true,
            PlanarAct::WalksAreChaos => self.cold.planar.walks_are_chaos_until_turn_of = Some(you),
            PlanarAct::TickYourSuspended(n) => {
                let yours = |c: &&CardInstance| c.owner == you && c.is_suspended();
                for id in self.exile.iter().filter(yours).map(|c| c.id).collect::<Vec<_>>() {
                    for _ in 0..*n {
                        events.append(&mut self.remove_suspend_time_counter(id));
                    }
                }
            }
            PlanarAct::NothingEntersFromExileThisTurn => self.turn.nothing_enters_from_exile = true,
            PlanarAct::PraiseHim { .. } => return self.praise_him(effect, ctx, events),
            PlanarAct::CastAForetoldFree => {
                let cards = self.exile.iter().filter(|c| c.owner == you && self.is_foretold(c)).map(|c| c.id).collect();
                let what = Selector::ExactObjects(cards);
                let grant = Effect::GrantMayPlay {
                    what: what.clone(),
                    duration: MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: false,
                    any_color: false,
                };
                self.run_effect(&grant, ctx, events)?;
                return self.run_effect(&Effect::OneCastAmongGranted { what }, ctx, events);
            }
            PlanarAct::ChooseStreams { swap } => return self.choose_streams(*swap, effect, ctx),
            PlanarAct::Flux => {
                let nonland = SelectionRequirement::Permanent.and(SelectionRequirement::Nonland);
                // Nothing left to lose: the flips no longer matter.
                if !self.battlefield.iter().any(|c| !self.is_land_now(c)) {
                    return Ok(());
                }
                let round = Effect::Seq(vec![
                    Effect::Sacrifice { who: Selector::Player(PlayerRef::EachPlayer), count: Value::ONE, filter: nonland },
                    Effect::FlipCoin {
                        count: Value::ONE,
                        on_heads: Box::new(Effect::Noop),
                        on_tails: Box::new(effect.clone()),
                    },
                ]);
                return self.run_effect(&round, ctx, events);
            }
            PlanarAct::ShieldYoursFromNamesakes => {
                if let Some(name) = ctx.source.and_then(|s| self.plane_name(s)) {
                    self.cold.planar.shields.push((you, name.to_string()));
                }
            }
        }
        if !queue.is_empty() {
            self.drain_trigger_queue(queue);
        }
        Ok(())
    }

    /// Hotel of Fears' chaos ability.
    fn praise_him(&mut self, effect: &Effect, ctx: &EffectContext, events: &mut Vec<GameEvent>) -> Result<(), GameError> {
        let you = ctx.controller;
        let Some(Target::Permanent(creature)) = ctx.targets.first().cloned() else { return Ok(()) };
        // Best first: a headless seat takes the option it leads with.
        let mut colors: Vec<(i32, Color)> = Color::ALL
            .iter()
            .map(|&c| (self.evaluate_value(&Value::DevotionTo(vec![c]), ctx), c))
            .collect();
        colors.sort_by_key(|&(n, _)| std::cmp::Reverse(n));
        let options = colors.iter().map(|(n, c)| format!("{c:?} (devotion {n})")).collect();
        let mut cursor = 0;
        let source = ctx.source.unwrap_or(CardId(0));
        let Some(pick) = self.ask_seat_option(&mut cursor, you, "Choose a color".into(), source, options, effect) else {
            return Ok(());
        };
        self.clear_answer_log();
        let amount = Value::Const(colors[pick].0);
        let what = Selector::Target(0);
        self.run_effect(&Effect::AddCounter { what, kind: CounterType::PlusOnePlusOne, amount }, ctx, events)?;
        let others = self
            .battlefield
            .iter()
            .filter(|c| c.controller == you && c.id != creature && self.computed_is_creature(c))
            .map(|c| c.id)
            .collect();
        let another = Effect::ChooseOneAmong {
            what: Selector::ExactObjects(others),
            chooser: PlayerRef::You,
            chosen: Box::new(Effect::SacrificeSelected { what: Selector::SeparatedPile { chosen: true } }),
            other: Box::new(Effect::Noop),
        };
        self.run_effect(&another, ctx, events)
    }

    /// Two Streams Facility: 0 green anchor, 1 red waterfall, by seat, on the plane.
    fn choose_streams(&mut self, swap: bool, effect: &Effect, ctx: &EffectContext) -> Result<(), GameError> {
        let Some(src) = ctx.source else { return Ok(()) };
        let mut stamp = self.command_card(src).map_or_else(Vec::new, |c| c.modes_chosen.clone());
        stamp.resize(self.players.len(), 2);
        if swap {
            stamp.iter_mut().filter(|m| **m < 2).for_each(|m| *m = 1 - *m);
        } else {
            let mut cursor = 0;
            for q in self.apnap_sort(self.living_seats().collect()) {
                let options = vec!["Green anchor: an additional land each turn".into(), "Red waterfall: +2/+0 and haste".into()];
                let Some(pick) = self.ask_seat_option(&mut cursor, q, "Choose a stream".into(), src, options, effect) else {
                    return Ok(());
                };
                stamp[q] = pick as u8;
            }
            self.clear_answer_log();
        }
        if let Some(c) = self.command_card_mut(src) {
            c.modes_chosen = stamp;
        }
        Ok(())
    }

    /// CR 110.5: "can't become tapped unless it's being declared as an attacker".
    pub(in crate::game) fn taps_only_to_attack(&self, id: CardId) -> bool {
        let kw = Keyword::TapsOnlyToAttack;
        self.battlefield_find(id).is_some_and(|c| self.card_keyword_possible_on(c, |k| *k == kw))
            && self.permanent_has_keyword(id, &kw)
    }

    /// Glen Elendra: slot 0's creature `dealer` dealt combat damage to `target`'s controller.
    pub(super) fn slot_combat_damaged_controller(&self, dealer: &Target, target: &Target) -> bool {
        let (Target::Permanent(d), Target::Permanent(t)) = (dealer, target) else { return false };
        self.battlefield_find(*t)
            .is_some_and(|c| self.players[c.controller].creatures_that_combat_damaged_me_this_turn.contains(d))
    }

    /// The statics of the face-up planes, each with its plane.
    pub(in crate::game) fn plane_statics(&self) -> impl Iterator<Item = (&CardInstance, &StaticEffect)> {
        self.command_zone_sources().flat_map(|c| self.live_statics(c).iter().map(move |sa| (c, &sa.effect)))
    }

    /// The Caldaia's blitz cost for the creature card `card` in `p`'s hand.
    pub(in crate::game) fn plane_blitz(&self, p: usize, card: &CardInstance) -> Option<crate::mana::ManaCost> {
        if !self.computed_is_creature(card) {
            return None;
        }
        self.plane_statics().find_map(|(c, e)| match e {
            StaticEffect::CreatureSpellsFromHandHaveBlitz { cost } if c.controller == p => Some(cost.clone()),
            _ => None,
        })
    }

    /// The Matrix of Time: this turn's permission on the cards exiled with it.
    fn renew_matrix_permission(&mut self, seat: usize) {
        let plays = self.plane_statics().find(|(_, e)| matches!(e, StaticEffect::PlayExiledWithThisOnYourTurn));
        let Some(plane) = plays.map(|(c, _)| c.id) else {
            return;
        };
        let cards = self.exile.iter().filter(|c| c.exiled_with == Some(plane)).map(|c| c.id).collect();
        let grant = Effect::GrantMayPlay {
            what: Selector::ExactObjects(cards),
            duration: MayPlayDuration::EndOfThisTurn,
            to_owner: false,
            exile_after: false,
            pay_own_cost: true,
            any_color: false,
        };
        let ctx = EffectContext::for_ability(plane, seat, None);
        let _ = self.run_effect(&grant, &ctx, &mut Vec::new());
    }

    /// `id`'s name, face up or back in a planar deck.
    fn plane_name(&self, id: CardId) -> Option<&'static str> {
        self.players
            .iter()
            .flat_map(|p| p.command.iter().chain(p.planar_deck.iter()))
            .find(|c| c.id == id && c.definition.is_plane())
            .map(|c| c.definition.name)
    }

    /// Mount Keralia's chaos ability shields `tgt` from the plane `src`.
    pub(in crate::game) fn shielded_from_namesakes(&self, src: CardId, tgt: CardId) -> bool {
        !self.cold.planar.shields.is_empty()
            && !self.prevention_off()
            && self.battlefield_find(tgt).is_some_and(|t| {
                let name = self.plane_name(src);
                self.cold.planar.shields.iter().any(|(p, n)| *p == t.controller && Some(n.as_str()) == name)
            })
    }

    /// The Western Cloud: a plane prevents all damage to `target`.
    pub(in crate::game) fn plane_shields(&self, target: CardId) -> bool {
        self.plane_statics().any(|(c, e)| {
            matches!(e, StaticEffect::PreventAllDamageToYours { filter }
                if !self.prevention_off()
                    && self.battlefield_find(target).is_some_and(|t| t.controller == c.controller)
                    && self.evaluate_requirement_static(filter, &Target::Permanent(target), c.controller, Some(c.id)))
        })
    }

    /// Skybreen and Prahv.
    pub(in crate::game) fn plane_locks_cast(&self, p: usize, card: &CardInstance) -> bool {
        self.plane_statics().any(|(c, e)| match e {
            StaticEffect::NoSpellSharingATypeWithALibraryTop => self.living_seats().any(|q| {
                self.players[q].library.first().is_some_and(|top| {
                    top.id != card.id && top.definition.card_types.iter().any(|t| card.definition.card_types.contains(t))
                })
            }),
            StaticEffect::ControllerCantCastAfterAttacking => c.controller == p && self.players[p].attacked_this_turn,
            _ => false,
        })
    }

    /// Windriddle Palaces.
    pub(crate) fn may_play_any_library_top(&self, p: usize) -> bool {
        self.plane_statics().any(|(c, e)| c.controller == p && matches!(e, StaticEffect::PlayFromAnyLibraryTop))
    }

    /// The Doctor's Tomb: the life loss that is part of the replacement.
    pub(in crate::game) fn lose_life_as_replacement(&mut self, seat: usize, n: i32) {
        let before = self.effective_life(seat);
        let lost = before - self.adjust_life(seat, -n);
        if lost > 0 {
            self.scratch.pending_cost_events.push(GameEvent::LifeLost { player: seat, amount: lost as u32 });
        }
    }

    /// Edge of Malacol: how many counters, and `p`'s tapped creatures that get them.
    pub(in crate::game) fn counters_instead_of_untapping(&self, p: usize) -> (u32, Vec<CardId>) {
        let n = self.plane_statics().find_map(|(c, e)| match e {
            StaticEffect::CountersInsteadOfUntapping { n } if c.controller == p => Some(*n),
            _ => None,
        });
        let Some(n) = n else { return (0, Vec::new()) };
        let creatures = self.battlefield.iter().filter(|c| c.controller == p && c.tapped && self.computed_is_creature(c));
        (n, creatures.map(|c| c.id).collect())
    }

    /// CR 614.1a — the counters `untap`s were replaced with.
    pub(in crate::game) fn put_untap_counters(&mut self, n: u32, ids: Vec<CardId>, events: &mut Vec<GameEvent>) {
        // The untap step has no sweep of its own: the upkeep's cancels them against -1/-1 (CR 704.3, 704.5q).
        if !ids.is_empty() && !self.scratch.phased_since_sweep {
            self.scratch.phased_since_sweep = true;
        }
        for card_id in ids {
            let count = self.place_counters(card_id, CounterType::PlusOnePlusOne, n);
            events.push(GameEvent::CounterAdded { card_id, counter_type: CounterType::PlusOnePlusOne, count, placer: None });
        }
    }

    /// `ExtraManaOnLandTap` granted off the battlefield: a face-up plane's, and
    /// the emblems' that last a while (Selesnya Loft Gardens, A Display of My
    /// Dark Power), each with the seat its filter calls "you".
    pub(in crate::game) fn extra_mana_off_board(&self) -> Vec<(CardId, &StaticEffect, usize)> {
        let planes = self.plane_statics().map(|(c, e)| (c.id, e, c.controller));
        let emblems = self.all_emblem_statics().map(|(q, sa)| (CardId(0), &sa.effect, q));
        planes.chain(emblems).filter(|(_, e, _)| matches!(e, StaticEffect::ExtraManaOnLandTap { .. })).collect()
    }

    /// What a plane or a scheme does that the state-blind gather drops: gated and live-filtered keyword
    /// grants, and Two Streams Facility's waterfall (+2/+0 and haste).
    pub(in crate::game) fn push_plane_effects(&self, plane: &CardInstance, out: &mut Vec<ContinuousEffect>) {
        if !plane.command_zone_abilities_active() || plane.definition.is_conspiracy() {
            return;
        }
        for sa in self.live_statics(plane) {
            // "Attacking creatures you control get +1/+0" (Goblin Warchief Avatar): who that is, as it stands.
            if let Some(StaticEffect::PumpPT { applies_to, power, toughness }) =
                self.active_static_where(&sa.effect, plane, |e| matches!(e, StaticEffect::PumpPT { .. }))
                && selector_to_affected(applies_to, plane).is_none()
                && let Some(ids) = self.eager_static_targets(plane, applies_to)
            {
                out.push(ContinuousEffect {
                    timestamp: plane.object_timestamp(),
                    source: plane.id,
                    affected: AffectedPermanents::Specific(ids),
                    layer: Layer::L7PowerTough,
                    sublayer: Some(PtSublayer::Modify),
                    duration: EffectDuration::Indefinite,
                    modification: Modification::ModifyPowerToughness(*power, *toughness),
                });
                continue;
            }
            if let StaticEffect::NoncreatureArtifactsAreCreatures { yours } = sa.effect {
                wake_noncreature_artifacts(plane, yours, EffectDuration::Indefinite, out);
                continue;
            }
            // "Creatures you control get +X/+0, where X is the number of cards in your hand" (Multani).
            if let StaticEffect::PumpPTByValue { applies_to, power, toughness } = &sa.effect {
                let Some(affected) = selector_to_affected(applies_to, plane) else { continue };
                let ctx = EffectContext::for_ability(plane.id, plane.controller, None);
                out.push(ContinuousEffect {
                    timestamp: plane.object_timestamp(),
                    source: plane.id,
                    affected,
                    layer: Layer::L7PowerTough,
                    sublayer: Some(PtSublayer::Modify),
                    duration: EffectDuration::Indefinite,
                    modification: Modification::ModifyPowerToughness(
                        self.evaluate_value(power, &ctx),
                        self.evaluate_value(toughness, &ctx),
                    ),
                });
                continue;
            }
            // "Each creature you control gets +1/+1 for each of its colors" (Reaper King Avatar).
            let StaticEffect::PumpTeamByControlledPermanents { applies_to, per_power, per_toughness, per_own_color: true, .. } = &sa.effect
            else {
                continue;
            };
            let ids = self.battlefield.iter().filter(|c| c.controller == plane.controller);
            let ids = ids.filter(|c| self.evaluate_requirement_static_on(applies_to, c, plane.controller, Some(plane.id)));
            out.push(ContinuousEffect {
                timestamp: plane.object_timestamp(),
                source: plane.id,
                affected: AffectedPermanents::Specific(ids.map(|c| c.id).collect()),
                layer: Layer::L7PowerTough,
                sublayer: Some(PtSublayer::Modify),
                duration: EffectDuration::Indefinite,
                modification: Modification::ModifyPtPerOwnColor {
                    power: *per_power,
                    toughness: *per_toughness,
                    multicolored_only: false,
                },
            });
        }
        // The grants the state-blind path drops: gated ones (Prahv) and those
        // over live board state (Towashi's modified creatures).
        for sa in self.live_statics(plane) {
            let gated = matches!(sa.effect, StaticEffect::WhileCondition { .. });
            let Some(StaticEffect::GrantKeyword { applies_to, keyword }) = self.active_static(&sa.effect, plane) else { continue };
            let ids = match (self.eager_static_targets(plane, applies_to), applies_to) {
                (Some(ids), _) => ids,
                (None, Selector::EachPermanent(filter)) if gated => self
                    .battlefield
                    .iter()
                    .filter(|c| self.evaluate_requirement_static_on(filter, c, plane.controller, Some(plane.id)))
                    .map(|c| c.id)
                    .collect(),
                _ => continue,
            };
            if !ids.is_empty() {
                out.push(ContinuousEffect {
                    timestamp: plane.object_timestamp(),
                    source: plane.id,
                    affected: AffectedPermanents::Specific(ids),
                    layer: Layer::L6Ability,
                    sublayer: None,
                    duration: EffectDuration::Indefinite,
                    modification: Modification::AddKeyword(keyword.clone()),
                });
            }
        }
        if !self.live_statics(plane).iter().any(|sa| matches!(sa.effect, StaticEffect::AnchorOrWaterfall)) {
            return;
        }
        for c in self.battlefield.iter().filter(|c| plane.modes_chosen.get(c.controller) == Some(&1)) {
            if !self.computed_is_creature(c) {
                continue;
            }
            let effect = |layer, sublayer, modification| ContinuousEffect {
                timestamp: plane.object_timestamp(),
                source: plane.id,
                affected: AffectedPermanents::just(c.id),
                layer,
                sublayer,
                duration: EffectDuration::Indefinite,
                modification,
            };
            out.push(effect(Layer::L6Ability, None, Modification::AddKeyword(Keyword::Haste)));
            out.push(effect(Layer::L7PowerTough, Some(PtSublayer::Modify), Modification::ModifyPowerToughness(2, 0)));
        }
    }
}

/// March of the Machines, and Karn's avatar for its owner's alone (`yours`): each noncreature artifact is an artifact
/// creature with power and toughness each equal to its mana value.
pub(in crate::game) fn wake_noncreature_artifacts(
    source: &CardInstance,
    yours: bool,
    duration: EffectDuration,
    out: &mut Vec<ContinuousEffect>,
) {
    use crate::card::SelectionRequirement as R;
    let whose = if yours { R::Artifact.and(R::ControlledByYou) } else { R::Artifact };
    let affected = AffectedPermanents::CardMatch {
        source_controller: source.controller,
        requirement: std::sync::Arc::new(whose.and(R::Not(std::sync::Arc::new(R::Creature)))),
    };
    let mut push = |layer, sublayer, modification| {
        out.push(ContinuousEffect {
            timestamp: source.object_timestamp(),
            source: source.id,
            affected: affected.clone(),
            layer,
            sublayer,
            duration: duration.clone(),
            modification,
        })
    };
    push(Layer::L4Type, None, Modification::AddCardType(crate::card::CardType::Creature));
    push(Layer::L7PowerTough, Some(PtSublayer::SetValue), Modification::SetPowerToughnessToManaValue);
}
