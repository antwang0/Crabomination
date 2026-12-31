//! Subjective Reality's effects: manifest-and-attach, Jeskai Infiltrator's
//! re-manifest, Sower of Discord's chosen pair, Aminatou's permanent
//! rotation, Aminatou's Augury's one-per-type casts, Yennett and Djinn of
//! Wishes' top-card casts.

use crate::card::{CardId, CardType, Zone};
use crate::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crate::game::effects::EffectContext;
use crate::game::types::{GameEvent, PendingEffectState};
use crate::game::{GameError, GameState};

/// The nonland card types Aminatou's Augury counts, one bit each.
const TYPE_BITS: [(CardType, u8); 6] = [
    (CardType::Creature, 1),
    (CardType::Artifact, 2),
    (CardType::Enchantment, 4),
    (CardType::Planeswalker, 8),
    (CardType::Instant, 16),
    (CardType::Sorcery, 32),
];
const ALL_TYPE_BITS: u8 = 63;

fn type_bits(types: &[CardType]) -> u8 {
    TYPE_BITS.iter().filter(|(t, _)| types.contains(t)).map(|(_, b)| *b).fold(0, |a, b| a | b)
}

impl GameState {
    pub(crate) fn manifest_top_attach_source(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        // "It becomes an Aura with enchant creature" — even when there is
        // nothing to manifest, in which case CR 704.5m sweeps it. Swapped in
        // through `temporary_copies` so leaving the battlefield restores the
        // printed plain enchantment.
        if let Some(src) = ctx.source {
            self.become_aura(src);
        }
        let Some(top) = self.players[p].library.first().map(|c| c.id) else { return Ok(()) };
        self.manifest_card(top, p, ctx, events);
        if self.battlefield_find(top).is_none() {
            return Ok(());
        }
        self.run_effect(&Effect::Attach { what: Selector::This, to: Selector::ExactObjects(vec![top]) }, ctx, events)
    }

    pub(crate) fn become_aura(&mut self, src: CardId) {
        use crate::card::EnchantmentSubtype;
        let Some(orig) = self.battlefield_find(src).map(|c| c.definition.arc()) else { return };
        if orig.is_aura() {
            return;
        }
        let mut aura = (*orig).clone();
        aura.subtypes.enchantment_subtypes.push(EnchantmentSubtype::Aura);
        self.temporary_copies.push(crate::game::TempCopy { in_pile: false,
            until_turn_of: None,
            card: src,
            original: Some(orig.clone()),
            original_name: orig.name.to_string(),
            duration: crate::effect::Duration::Permanent,
            source: None,
            shapeshifter: false,
        });
        if let Some(c) = self.battlefield_find_mut(src) {
            c.set_definition(std::sync::Arc::new(aura));
        }
    }

    pub(crate) fn exile_source_and_top_then_manifest(&mut self, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        use rand::seq::SliceRandom;
        let p = ctx.controller;
        let mut pile: Vec<CardId> = Vec::new();
        if let Some(src) = ctx.source.filter(|s| self.battlefield_find(*s).is_some()) {
            self.move_card_to(src, &ZoneDest::Exile, ctx, events);
            pile.push(src);
        }
        if let Some(top) = self.players[p].library.first().map(|c| c.id) {
            self.move_card_to(top, &ZoneDest::Exile, ctx, events);
            pile.push(top);
        }
        pile.shuffle(&mut self.rng.draw());
        for cid in pile {
            if !self.exile.iter().any(|c| c.id == cid) {
                continue;
            }
            let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(p), tapped: false };
            self.face_down_onto_battlefield(cid, crate::card::CardInstance::turn_face_down, &dest, ctx, events);
        }
    }

    /// "As this enters, choose two players": one ballot of every pair of
    /// living players, led by the headless pick — you and the most hostile
    /// opponent (`with_you`, Bitter Feud), else the two opponents with the
    /// least life, or the only opponent and you (Sower of Discord).
    pub(crate) fn choose_two_players_for_source(&mut self, with_you: bool, ctx: &EffectContext) {
        use crate::decision::{Decision, DecisionAnswer};
        let Some(src) = ctx.source else { return };
        let me = ctx.controller;
        let mut opps = self.opponents_of(me);
        opps.sort_by_key(|&o| (self.players[o].life, o));
        let default = match (with_you, self.default_hostile_opponent(me), opps.as_slice()) {
            (true, Some(q), _) => (me, q),
            (_, _, [a, b, ..]) => (*a, *b),
            (_, _, [a]) => (*a, me),
            _ => return,
        };
        let seats = self.player_ballot(me, false);
        let mut pairs = vec![default];
        for (i, &a) in seats.iter().enumerate() {
            for &b in &seats[i + 1..] {
                if !pairs.iter().any(|&(x, y)| (x, y) == (a, b) || (x, y) == (b, a)) {
                    pairs.push((a, b));
                }
            }
        }
        let decision = Decision::ChooseOption {
            source: src,
            prompt: "Choose two players".to_string(),
            options: pairs.iter().map(|(a, b)| format!("Player {} and Player {}", a + 1, b + 1)).collect(),
        };
        let answer = if pairs.len() == 1 {
            DecisionAnswer::Amount(0)
        } else if self.seat_prompts(me) {
            let pending = PendingEffectState::ChosenPlayerPairPending { target_id: src, pairs };
            self.suspend_signal = Some(Box::new((decision, pending, Effect::Noop)));
            return;
        } else if matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
            DecisionAnswer::Amount(0)
        } else {
            self.decider.decide(&decision)
        };
        self.apply_chosen_pair_answer(src, &pairs, &answer);
    }

    /// The two players `c` chose as it entered — its recorded pair, else its
    /// controller and its `chosen_player`.
    pub(crate) fn chosen_pair_of(&self, c: &crate::card::CardInstance) -> Option<(usize, usize)> {
        self.chosen_player_pairs
            .iter()
            .find(|(s, ..)| *s == c.id)
            .map(|&(_, a, b)| (a, b))
            .or_else(|| c.chosen_player.map(|q| (c.controller, q)))
    }

    /// `ChosenPlayerPairPending`'s apply: the `Amount(i)` answer indexes `pairs`.
    pub(crate) fn apply_chosen_pair_answer(
        &mut self,
        src: CardId,
        pairs: &[(usize, usize)],
        answer: &crate::decision::DecisionAnswer,
    ) {
        let i = match answer {
            crate::decision::DecisionAnswer::Amount(i) => *i as usize,
            _ => 0,
        };
        let Some(&(a, b)) = pairs.get(i).or(pairs.first()) else { return };
        self.chosen_player_pairs.retain(|(s, ..)| *s != src);
        self.chosen_player_pairs.push((src, a, b));
    }

    pub(crate) fn other_chosen_player_loses_life(
        &mut self,
        ctx: &EffectContext,
        n: i32,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let (Some(src), Some(hit)) = (ctx.source, self.resolve_player(&PlayerRef::TriggerEventPlayer, ctx)) else {
            return Ok(());
        };
        let Some(&(_, a, b)) = self.chosen_player_pairs.iter().find(|(s, ..)| *s == src) else { return Ok(()) };
        let other = if hit == a {
            b
        } else if hit == b {
            a
        } else {
            return Ok(());
        };
        self.run_effect(
            &Effect::LoseLife { who: Selector::Player(PlayerRef::Seat(other)), amount: Value::Const(n) },
            ctx,
            events,
        )
    }

    pub(crate) fn rotate_nonland_permanents(
        &mut self,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::decision::{Decision, DecisionAnswer};
        let n = self.players.len();
        if n < 2 {
            return Ok(());
        }
        let alive: Vec<bool> = self.players.iter().map(|p| p.is_alive()).collect();
        let next_by = |s: usize, step: isize| -> Option<usize> {
            (1..n as isize)
                .map(|k| (s as isize + step * k).rem_euclid(n as isize) as usize)
                .find(|&t| alive[t])
        };
        // A bot takes the way whose next seat (whose permanents it receives)
        // holds more mana value; left on a tie.
        let right = if self.poses_to_person(ctx.controller) {
            let ways = vec!["Left".into(), "Right".into()];
            let source = ctx.source.unwrap_or(CardId(0));
            let Some(way) = self.ask_seat_option(&mut 0, ctx.controller, "Choose left or right".into(), source, ways, effect)
            else {
                return Ok(());
            };
            self.clear_answer_log();
            way == 1
        } else if self.seat_prompts(ctx.controller) {
            let haul = |step: isize| -> u32 {
                let Some(from) = next_by(ctx.controller, step) else { return 0 };
                self.battlefield
                    .iter()
                    .filter(|c| c.controller == from && Some(c.id) != ctx.source && !self.is_land_now(c))
                    .map(|c| c.printed_cmc())
                    .sum()
            };
            haul(-1) > haul(1)
        } else {
            matches!(
                self.decider.decide(&Decision::ChooseMode {
                    source: ctx.source.unwrap_or(CardId(0)),
                    num_modes: 2,
                    mode_texts: vec!["Left".into(), "Right".into()],
                }),
                DecisionAnswer::Mode(1)
            )
        };
        let step: isize = if right { -1 } else { 1 };
        // Each seat receives the permanents of the next live seat that way.
        let next = |s: usize| next_by(s, step);
        let moves: Vec<(CardId, usize)> = self
            .battlefield
            .iter()
            .filter(|c| Some(c.id) != ctx.source && !self.is_land_now(c))
            .filter_map(|c| {
                let giver = c.controller;
                // The receiver is the seat whose "next player" is `giver`.
                (0..n)
                    .find(|&r| r != giver && self.players[r].is_alive() && next(r) == Some(giver))
                    .map(|r| (c.id, r))
            })
            .collect();
        for (id, to) in moves {
            self.run_effect(
                &Effect::GainControl {
                    what: Selector::ExactObjects(vec![id]),
                    to: Some(PlayerRef::Seat(to)),
                    duration: crate::effect::Duration::Permanent,
                },
                ctx,
                events,
            )?;
        }
        Ok(())
    }

    /// Aminatou's Augury — "until end of turn, for each nonland card type,
    /// you may cast a spell of that type from among the exiled cards without
    /// paying its mana cost." Every nonland card among `ids` gets the free
    /// cast, stamped `exiled_with` the resolving source; the controller holds
    /// the group's type budget, which each cast spends one type of
    /// (`spend_free_type_cast`), and a card none of whose types is left loses
    /// its permission.
    pub(crate) fn grant_free_cast_one_per_card_type(&mut self, ids: &[CardId], ctx: &EffectContext) {
        // The group key is the resolving source, else the first card.
        let Some(group) = ctx.source.or_else(|| ids.first().copied()) else { return };
        let turn = self.turn_number;
        let mut any = false;
        for id in ids {
            let Some(c) = self.exile.iter_mut().find(|c| c.id == *id) else { continue };
            if c.definition.is_land() || type_bits(&c.definition.card_types) == 0 {
                continue;
            }
            c.exiled_with = Some(group);
            c.may_play_until = Some(crate::card::MayPlayPermission { cast_only: true, locks_further_casts: false, one_cast_group: None,
                player: ctx.controller,
                granted_turn: turn,
                duration: crate::card::MayPlayDuration::EndOfThisTurn,
                exile_after: false,
                miracle: false,
                pay_life: false,
                bottom_after: false,
                undaunted: false,
                affinity_for_artifacts: false,
                enters_tapped: false,
            });
            c.granted_alt_cast_cost_eot = Some(crate::mana::ManaCost::new(vec![]));
            any = true;
        }
        if any {
            let budgets = &mut self.players[ctx.controller].free_type_cast_budgets;
            budgets.retain(|(g, _)| *g != group);
            budgets.push((group, ALL_TYPE_BITS));
        }
    }

    /// A card cast off an Augury grant spends one of its types from the
    /// group's budget — the type fewest other offered cards need — and the
    /// cards left with no unspent type lose their free cast.
    pub(crate) fn spend_free_type_cast(&mut self, p: usize, card: &crate::card::CardInstance) {
        let Some(group) = card.exiled_with else { return };
        let Some(pos) = self.players[p].free_type_cast_budgets.iter().position(|(g, _)| *g == group) else { return };
        let remaining = self.players[p].free_type_cast_budgets[pos].1;
        let offered: Vec<u8> = self
            .exile
            .iter()
            .filter(|c| c.exiled_with == Some(group) && c.may_play_until.is_some_and(|m| m.player == p))
            .map(|c| type_bits(&c.definition.card_types))
            .collect();
        let mine = type_bits(&card.definition.card_types) & remaining;
        let Some(spent) = (0..8u8)
            .map(|i| 1u8 << i)
            .filter(|b| mine & b != 0)
            .min_by_key(|b| offered.iter().filter(|o| *o & b != 0).count())
        else {
            return;
        };
        let left = remaining & !spent;
        if left == 0 {
            self.players[p].free_type_cast_budgets.remove(pos);
        } else {
            self.players[p].free_type_cast_budgets[pos].1 = left;
        }
        for c in self.exile.iter_mut() {
            if c.exiled_with == Some(group)
                && c.may_play_until.is_some_and(|m| m.player == p)
                && type_bits(&c.definition.card_types) & left == 0
            {
                c.may_play_until = None;
                c.granted_alt_cast_cost_eot = None;
            }
        }
    }

    pub(crate) fn cast_top_free_if_else_draw(
        &mut self,
        filter: &crate::card::SelectionRequirement,
        land_or_hand: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        let Some((top, land)) = self.players[p].library.first().map(|c| (c.id, c.definition.is_land())) else {
            return Ok(());
        };
        // CR 305.2 — playing the land uses a land play: own turn, one left.
        // "You may": a person is asked, and "if you don't" it goes to hand.
        let playable = land_or_hand && land && self.on_active_team(p) && self.can_player_play_land(p);
        let keep = || vec!["Play it".to_string(), "Put it into your hand".to_string()];
        if playable && self.person_picks_option(p, Some(top), "Play the land on top of your library?", 2, keep) != Some(1) {
            self.players[p].lands_played_this_turn += 1;
            let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(p), tapped: false };
            self.move_card_to(top, &dest, ctx, events);
            events.push(GameEvent::LandPlayed { player: p, card_id: top, played: true, from_hand: false });
            return Ok(());
        }
        let castable = self.players[p].library.first().is_some_and(|c| {
            !c.definition.is_land() && self.evaluate_requirement_on_card(filter, c, p)
        });
        if castable {
            self.run_effect(
                &Effect::CastWithoutPayingImmediate {
                    what: Selector::ExactObjects(vec![top]),
                    source_zone: Zone::Library,
                    exile_after: false,
                    copy: false,
                    reduce_generic: 0,
                    pay_own_cost: false,
                },
                ctx,
                events,
            )?;
        }
        let uncast = if land_or_hand { crate::effect::UncastDest::Hand } else { crate::effect::UncastDest::StayAndDraw };
        if self.settle_after_park(vec![top], p, Zone::Library, uncast) {
            return Ok(());
        }
        if self.players[p].library.first().map(|c| c.id) == Some(top) {
            if land_or_hand {
                self.move_card_to(top, &ZoneDest::Hand(PlayerRef::Seat(p)), ctx, events);
            } else {
                self.run_effect(&Effect::Draw { who: Selector::You, amount: Value::ONE }, ctx, events)?;
            }
        }
        Ok(())
    }

    /// `Effect::PlayLandAmongNow` — "you may play lands from among [what]" as
    /// the effect resolves (Gix's ruling): on the controller's own turn with
    /// a land play left, they may play one of those lands (exiled, or in their
    /// graveyard) now. Headless, the first. Counts the land play and reports
    /// it as played.
    pub(crate) fn play_land_among_now(
        &mut self,
        what: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        if !self.on_active_team(p) || !self.can_player_play_land(p) {
            return Ok(());
        }
        let lands: Vec<(CardId, String)> = self
            .resolve_selector(what, ctx)
            .into_iter()
            .filter_map(|e| e.as_card_id())
            // Exile (Gix's ruling) or the player's own graveyard (Horde of
            // Notions' "play target Elemental card from your graveyard").
            .filter_map(|id| {
                self.exile.iter().find(|c| c.id == id).or_else(|| self.players[p].graveyard.iter().find(|c| c.id == id))
            })
            .filter(|c| c.definition.is_land() && self.land_play_barred(p, c.id).is_none())
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect();
        let Some(first) = lands.first().map(|l| l.0) else { return Ok(()) };
        let Some(picked) = self.choose_up_to_cards(
            p,
            "Play a land from among them?".into(),
            ctx.source.unwrap_or(CardId(0)),
            lands,
            1,
            crate::decision::PickValue::Gain,
            effect,
            vec![first],
        ) else {
            return Ok(());
        };
        if let Some(&id) = picked.first() {
            self.players[p].lands_played_this_turn += 1;
            let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(p), tapped: false };
            self.move_card_to(id, &dest, ctx, events);
            events.push(GameEvent::LandPlayed { player: p, card_id: id, played: true, from_hand: false });
        }
        Ok(())
    }

    /// Djinn of Wishes: "You may play that card without paying its mana cost.
    /// If you don't, exile it." A land is a may (2018-07-13 ruling: only on your
    /// turn with a land play left), played as a land play.
    pub(crate) fn play_top_free_else_exile(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        let Some((top, land, name)) = self.players[p]
            .library
            .first()
            .map(|c| (c.id, c.definition.is_land(), c.definition.name.to_string()))
        else {
            return Ok(());
        };
        if land {
            if self.on_active_team(p)
                && self.can_player_play_land(p)
                && self
                    .choose_up_to_cards(
                        p,
                        "Play the revealed land?".into(),
                        ctx.source.unwrap_or(CardId(0)),
                        vec![(top, name)],
                        1,
                        crate::decision::PickValue::Gain,
                        effect,
                        vec![top],
                    )
                    .is_some_and(|v| v.contains(&top))
            {
                self.players[p].lands_played_this_turn += 1;
                let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(p), tapped: false };
                self.move_card_to(top, &dest, ctx, events);
                events.push(GameEvent::LandPlayed { player: p, card_id: top, played: true, from_hand: false });
            }
        } else {
            self.run_effect(
                &Effect::CastWithoutPayingImmediate {
                    what: Selector::ExactObjects(vec![top]),
                    source_zone: Zone::Library,
                    exile_after: false,
                    copy: false,
                    reduce_generic: 0,
                    pay_own_cost: false,
                },
                ctx,
                events,
            )?;
        }
        if self.settle_after_park(vec![top], p, Zone::Library, crate::effect::UncastDest::Exile) {
            return Ok(());
        }
        if self.players[p].library.first().map(|c| c.id) == Some(top) {
            self.move_card_to(top, &ZoneDest::Exile, ctx, events);
        }
        Ok(())
    }
}
