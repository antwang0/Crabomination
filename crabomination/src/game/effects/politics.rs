//! Multiplayer offers each player may take: Orzhov Advokist's "each player
//! may put two +1/+1 counters on a creature they control; if a player does,
//! creatures that player controls can't attack you or planeswalkers you
//! control until your next turn", Agitator Ant's goading sibling, Kwain's
//! "each player may draw a card, then each player who drew a card this way
//! gains 1 life", and the two secret choices of Blame Game (Mob Verdict's
//! vote for a player, Prisoner's Dilemma's silence or snitch).

use crate::card::{CardId, CounterType, Keyword, SelectionRequirement};
use crate::decision::OptionalKind;
use crate::effect::{Duration, Effect, PlayerRef, Selector, Value};
use crate::game::effects::EffectContext;
use crate::game::types::GameEvent;
use crate::game::{GameError, GameState};

impl GameState {
    /// CR 726 — "The monarch controls enchanted creature" (Fealty to the
    /// Realm): hand each such Aura's host to the current monarch. The steal
    /// is keyed to the Aura staying attached (CR 611.2c), so the first record
    /// keeps the controller it reverts to.
    pub(crate) fn sync_monarch_control(&mut self) {
        let Some(monarch) = self.monarch else { return };
        let hosts: Vec<(CardId, CardId)> = self
            .battlefield
            .iter()
            .filter(|c| {
                self.live_statics(c)
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::MonarchControlsEnchanted))
            })
            .filter_map(|c| c.attached_to.map(|host| (c.id, host)))
            .collect();
        for (aura, host) in hosts {
            self.layer_control(host, monarch, Some(crate::game::TempControl {
                source: Some(aura),
                while_source_attached: true,
                ..crate::game::TempControl::permanent(host)
            }));
        }
    }

    /// `Effect::EachPlayerMayCounterForPeace` — APNAP, each player with a
    /// creature is asked (log-replayed, so a prompting seat can suspend);
    /// each taker then chooses a creature it controls (CR 608.2d; headless:
    /// its greatest-power one), which gets `counters`, and every
    /// creature a taker other than the offerer controls can't attack the
    /// offerer until the offerer's next turn (CR 508.1a).
    /// With `goad` (Agitator Ant, `Effect::EachPlayerMayCounterThenGoad`) the
    /// rider is instead "goad each creature that had counters put on it this
    /// way" (CR 701.15), the offerer's own taker included.
    pub(super) fn each_player_may_counter_for_peace(
        &mut self,
        counters: u32,
        goad: bool,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        // Every seat, in APNAP order, with each seat's "has a creature" gate
        // LOGGED (`logged_gate`): a seat that leaves the game between asks
        // (CR 800.4a — its creatures go with it) must not shift the replay's
        // cursor, or the takers' picks read the wrong answers and the arm
        // re-asks forever (a strict pod sweep's action-cap game).
        let seats = self.apnap_sort((0..self.players.len()).collect());
        let best = |g: &GameState, q: usize| -> Option<CardId> {
            g.battlefield
                .iter()
                .filter(|c| c.controller == q)
                .filter_map(|c| g.computed_permanent(c.id).filter(|cp| cp.card_types().contains(&crate::card::CardType::Creature)).map(|cp| (cp.power, c.id)))
                .max_by_key(|&(p, id)| (p, std::cmp::Reverse(id.0)))
                .map(|(_, id)| id)
        };
        let mut cursor = 0usize;
        let mut takers: Vec<usize> = Vec::new();
        for q in seats {
            if !self.logged_gate(&mut cursor, |g| g.players[q].is_alive() && best(g, q).is_some()) {
                continue;
            }
            let rider = if goad {
                "It is then goaded."
            } else {
                "Its controller's creatures then can't attack the offerer until their next turn."
            };
            let Some(yes) = self.ask_seat_bool(
                &mut cursor,
                q,
                format!("Put {counters} +1/+1 counters on a creature? {rider}"),
                source,
                effect,
                if goad { OptionalKind::MayBody } else { OptionalKind::PeaceOffer { offerer: me } },
            ) else {
                return Ok(());
            };
            if yes {
                takers.push(q);
            }
        }
        let mut picks: Vec<(usize, CardId)> = Vec::with_capacity(takers.len());
        for q in takers {
            let default = best(self, q);
            if !self.logged_gate(&mut cursor, |g| g.players[q].is_alive() && default.is_some()) {
                continue;
            }
            let Some(default) = default else {
                // Asked while it had a creature, gone since (CR 800.4a): its
                // logged pick, if any, is skipped in place.
                if self.scratch.resolution_answer_log.get(cursor).is_some() {
                    cursor += 1;
                }
                continue;
            };
            let candidates: Vec<(CardId, String)> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == q && self.computed_is_creature(c))
                .map(|c| (c.id, c.definition.name.to_string()))
                .collect();
            let Some(picked) = self.ask_seat_cards_logged(
                &mut cursor,
                q,
                format!("Put {counters} +1/+1 counters on a creature you control."),
                source,
                candidates,
                1,
                1,
                crate::decision::PickValue::Gain,
                effect,
                vec![default],
            ) else {
                return Ok(());
            };
            picks.push((q, picked.first().copied().unwrap_or(default)));
        }
        self.clear_answer_log();
        for (q, id) in picks {
            self.run_effect(
                &Effect::AddCounter {
                    what: Selector::ExactObjects(vec![id]),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::Const(counters as i32),
                },
                ctx,
                events,
            )?;
            if goad {
                self.run_effect(&Effect::Goad { what: Selector::ExactObjects(vec![id]) }, ctx, events)?;
            } else if q != me {
                self.run_effect(
                    &Effect::GrantKeyword {
                        what: Selector::ControlledBy { who: PlayerRef::Seat(q), filter: SelectionRequirement::Creature },
                        keyword: Keyword::CantAttackPlayer(me),
                        duration: Duration::UntilNextTurn,
                    },
                    ctx,
                    events,
                )?;
            }
        }
        Ok(())
    }

    /// A seat-eligibility gate inside a log-replayed multi-seat arm: the
    /// first pass computes `f` and logs it as a `Bool`; a replay reads the
    /// logged value instead, so a gate whose inputs changed since (a seat left
    /// the game, CR 800.4a) can't shift the cursor under the asks after it.
    pub(super) fn logged_gate(&mut self, cursor: &mut usize, f: impl FnOnce(&GameState) -> bool) -> bool {
        use crate::decision::DecisionAnswer;
        if let Some(a) = self.scratch.resolution_answer_log.get(*cursor) {
            *cursor += 1;
            return matches!(a, DecisionAnswer::Bool(true));
        }
        let b = f(self);
        self.log_answer(DecisionAnswer::Bool(b), None);
        *cursor += 1;
        b
    }

    /// `Effect::EachPlayerMayDrawThenTakersGainLife` — APNAP, each living
    /// player is asked (log-replayed); the takers each draw a card, then each
    /// gains `life`.
    pub(super) fn each_player_may_draw_then_gain(
        &mut self,
        life: u32,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let source = ctx.source.unwrap_or(CardId(0));
        // Every seat with a logged "alive" gate, as `each_player_may_counter_
        // for_peace`: a seat leaving between asks can't shift the replay.
        let seats = self.apnap_sort((0..self.players.len()).collect());
        let mut cursor = 0usize;
        let mut takers: Vec<usize> = Vec::new();
        for q in seats {
            if !self.logged_gate(&mut cursor, |g| g.players[q].is_alive() && g.may_choose_to_draw(q, 1)) {
                continue;
            }
            let Some(yes) = self.ask_seat_bool(
                &mut cursor,
                q,
                format!("Draw a card? Each player who does gains {life} life."),
                source,
                effect,
                OptionalKind::MayBody,
            ) else {
                return Ok(());
            };
            if yes {
                takers.push(q);
            }
        }
        self.clear_answer_log();
        for &q in &takers {
            self.run_effect(&Effect::Draw { who: Selector::Player(PlayerRef::Seat(q)), amount: Value::ONE }, ctx, events)?;
        }
        for &q in &takers {
            self.run_effect(
                &Effect::GainLife { who: Selector::Player(PlayerRef::Seat(q)), amount: Value::Const(life as i32) },
                ctx,
                events,
            )?;
        }
        Ok(())
    }

    /// `Effect::EachPlayerMayShuffleHandAndGraveyardThenDraw` — APNAP, each
    /// living player may shuffle their hand and graveyard into their library;
    /// then every player who did draws `draw` (Turtles in Time). The asks are
    /// logged like `each_player_may_draw_then_gain`'s.
    pub(super) fn each_player_may_shuffle_then_draw(
        &mut self,
        draw: u32,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let source = ctx.source.unwrap_or(CardId(0));
        let seats = self.apnap_sort((0..self.players.len()).collect());
        let mut cursor = 0usize;
        let mut takers: Vec<usize> = Vec::new();
        for q in seats {
            if !self.logged_gate(&mut cursor, |g| g.players[q].is_alive()) {
                continue;
            }
            let Some(yes) = self.ask_seat_bool(
                &mut cursor,
                q,
                format!("Shuffle your hand and graveyard into your library, then draw {draw}?"),
                source,
                effect,
                OptionalKind::MayBody,
            ) else {
                return Ok(());
            };
            if yes {
                takers.push(q);
            }
        }
        self.clear_answer_log();
        for &q in &takers {
            self.run_effect(&Effect::ShuffleHandAndGraveyardIntoLibrary { who: PlayerRef::Seat(q) }, ctx, events)?;
        }
        for &q in &takers {
            self.run_effect(
                &Effect::Draw { who: Selector::Player(PlayerRef::Seat(q)), amount: Value::Const(draw as i32) },
                ctx,
                events,
            )?;
        }
        Ok(())
    }

    /// `Effect::EachPlayerVotesForAPlayer` — CR 701.38: starting with the
    /// controller, in turn order, each living player votes for another living
    /// player (secret council: nobody's vote is shown until all are cast, so
    /// the `Voted` events go out together). Each vote then runs its body: a
    /// vote for an opponent binds that opponent as `PlayerRef::Triggerer`.
    ///
    /// The ballot lists the controller's opponents first, most life first, so
    /// a headless voter's first option is the table's leader, never itself.
    pub(super) fn each_player_votes_for_a_player(
        &mut self,
        on_opponent: &Effect,
        on_you: &Effect,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let voters = self.seats_in_turn_order_from(me);
        let mut cursor = 0usize;
        let mut cast: Vec<(usize, usize)> = Vec::new();
        for &v in &voters {
            let mut ballot: Vec<usize> = voters.iter().copied().filter(|&q| q != v).collect();
            ballot.sort_by_key(|&q| (q == me, std::cmp::Reverse(self.players[q].life), q));
            if ballot.is_empty() {
                continue;
            }
            let labels: Vec<String> = ballot.iter().map(|q| format!("Player {}", q + 1)).collect();
            let asked = self.vote_controller_this_turn.unwrap_or(v);
            for _ in 0..1 + self.additional_votes_for(v) {
                let prompt = "Vote for a player".to_string();
                let Some(pick) = self.ask_seat_option(&mut cursor, asked, prompt, source, labels.clone(), effect) else {
                    return Ok(());
                };
                cast.push((v, ballot[pick.min(ballot.len() - 1)]));
            }
        }
        self.clear_answer_log();
        for &(v, q) in &cast {
            events.push(GameEvent::Voted { player: v, choice: format!("Player {}", q + 1) });
        }
        events.push(GameEvent::VotingFinished);
        let body = Effect::seq(
            cast.iter()
                .map(|&(_, q)| {
                    if q == me {
                        on_you.clone()
                    } else {
                        Effect::ForEach { selector: Selector::Player(PlayerRef::Seat(q)), body: Box::new(on_opponent.clone()) }
                    }
                })
                .collect(),
        );
        self.run_effect(&body, ctx, events)
    }

    /// `Effect::FriendOrFoe` — the controller calls each living player, itself
    /// included, friend or foe in turn order; then every friend's body runs,
    /// then every foe's, each as that player.
    ///
    /// Each ballot lists the headless answer first — friend for the
    /// controller and its team, foe for an opponent — so a bot judging every
    /// ballot of the source alike weighs exactly that split against its
    /// reverse, and an `AutoDecider` seat answers it.
    pub(super) fn friend_or_foe(
        &mut self,
        friend: &Effect,
        foe: &Effect,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0usize;
        let mut sides: Vec<(usize, bool)> = Vec::new();
        for q in self.seats_in_turn_order_from(me) {
            let ally = q == me || self.same_team(me, q);
            let labels: Vec<String> =
                if ally { vec!["Friend".into(), "Foe".into()] } else { vec!["Foe".into(), "Friend".into()] };
            let prompt =
                if q == me { "You: friend or foe?".to_string() } else { format!("Player {}: friend or foe?", q + 1) };
            let Some(pick) = self.ask_seat_option(&mut cursor, me, prompt, source, labels, effect) else {
                return Ok(());
            };
            sides.push((q, (pick == 0) == ally));
        }
        self.clear_answer_log();
        let side = |is_friend: bool, body: &Effect| {
            let seats = sides.iter().filter(move |&&(_, f)| f == is_friend).map(|&(q, _)| q);
            // All of them choose, then the chosen are sacrificed at the same time (Virtus's Maneuver, ruling 2018-06-08).
            if let Effect::Sacrifice { who: Selector::You, count: Value::Const(n), filter } = body {
                let each = |q| Selector::Player(PlayerRef::Seat(q));
                let who = seats.map(each).reduce(|a, b| Selector::Both(std::sync::Arc::new(a), std::sync::Arc::new(b)));
                return who
                    .map(|who| Effect::Sacrifice { who, count: Value::Const(*n), filter: filter.clone() })
                    .into_iter()
                    .collect::<Vec<_>>();
            }
            seats.map(|q| Effect::EachPlayerDoes { who: PlayerRef::Seat(q), body: Box::new(body.clone()) }).collect()
        };
        let mut runs = side(true, friend);
        runs.extend(side(false, foe));
        self.run_effect(&Effect::seq(runs), ctx, events)
    }

    /// `Effect::EachOpponentChooses` — each living opponent, in turn order,
    /// picks one of `options`; then each pick's body runs in that order with
    /// `PlayerRef::CurrentVoter` bound to its chooser (the same binding a
    /// per-vote ballot uses, so a body that asks resumes correctly).
    pub(super) fn each_opponent_chooses(
        &mut self,
        prompt: &str,
        options: &[crate::effect::VoteOption],
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let opps: Vec<usize> = self
            .seats_in_turn_order_from(me)
            .into_iter()
            .filter(|&q| q != me && !self.same_team(me, q) && self.players[q].is_alive())
            .collect();
        let labels: Vec<String> = options.iter().map(|o| o.label.clone()).collect();
        let mut cursor = 0usize;
        let mut picks: Vec<(usize, usize)> = Vec::with_capacity(opps.len());
        for &q in &opps {
            let Some(pick) =
                self.ask_seat_option(&mut cursor, q, prompt.to_string(), source, labels.clone(), effect)
            else {
                return Ok(());
            };
            picks.push((q, pick.min(options.len().saturating_sub(1))));
        }
        self.clear_answer_log();
        let n = picks.len();
        let body = Effect::Seq(
            picks
                .into_iter()
                .map(|(q, i)| Effect::BindScratch {
                    scratch: crate::effect::ScratchBinding::CurrentVoter(q),
                    body: Box::new(options[i].effect.clone()),
                })
                .collect(),
        );
        // One event across the choosers (CR 614.13): a Mirrormind-Crowned
        // Mondrak's copies from the first Treasure doubled the next ones,
        // 933 Mondraks (8 seats 31971 game 2).
        let freeze = self.freeze_token_doublers_for(&body, n);
        let r = self.run_effect(&body, ctx, events);
        if freeze {
            self.scratch.token_doubler_freeze = None;
        }
        r
    }

    /// `Effect::OpponentsChooseSilenceOrSnitch` — Prisoner's Dilemma. Each
    /// living opponent, in turn order, secretly picks; the damage is dealt
    /// once every choice is in. A headless opponent snitches: it never takes
    /// more damage for it, whatever the others chose.
    pub(super) fn opponents_choose_silence_or_snitch(
        &mut self,
        (all_silence, all_snitch, mixed): (u32, u32, u32),
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let opps: Vec<usize> =
            self.seats_in_turn_order_from(me).into_iter().filter(|&q| q != me && !self.same_team(me, q)).collect();
        let mut cursor = 0usize;
        let mut silent: Vec<bool> = Vec::with_capacity(opps.len());
        for &q in &opps {
            let Some(pick) = self.ask_seat_option(
                &mut cursor,
                q,
                "Secretly choose".into(),
                source,
                vec!["Snitch".into(), "Silence".into()],
                effect,
            ) else {
                return Ok(());
            };
            silent.push(pick == 1);
        }
        self.clear_answer_log();
        let hits: Vec<(usize, u32)> = if silent.iter().all(|&s| s) {
            opps.iter().map(|&q| (q, all_silence)).collect()
        } else if silent.iter().all(|&s| !s) {
            opps.iter().map(|&q| (q, all_snitch)).collect()
        } else {
            opps.iter().zip(&silent).filter(|(_, s)| **s).map(|(&q, _)| (q, mixed)).collect()
        };
        for (q, n) in hits {
            self.run_effect(
                &Effect::DealDamage {
                    to: Selector::Player(PlayerRef::Seat(q)),
                    amount: Value::Const(n as i32),
                },
                ctx,
                events,
            )?;
        }
        Ok(())
    }
}
