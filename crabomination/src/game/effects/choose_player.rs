//! "Choose a player" / "choose an opponent" as the controller's own pick
//! (CR 614.12 for the as-enters form; not a target, CR 115.10). The seats are
//! offered as a `ChooseOption` ballot whose first entry is the headless
//! answer, so a bot or `AutoDecider` seat picks exactly what the engine used
//! to pick for it, and a prompting or scripted seat picks any seat.

use super::EffectContext;
use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer};
use crate::effect::{Effect, PlayerRef};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent, PendingEffectState, StackItem, Target};

impl GameState {
    /// The player `source`'s enters trigger targets while that trigger is still
    /// on the stack: "that player" of its leaves trigger (Laquatus's Champion).
    pub(super) fn player_awaiting_remembrance(&self, source: CardId) -> Option<usize> {
        self.stack.iter().find_map(|si| match si {
            StackItem::Trigger { source: s, target: Some(Target::Player(p)), effect, .. }
                if *s == source
                    && matches!(&**effect, Effect::Seq(steps)
                        if matches!(steps.first(), Some(Effect::RememberPlayerOnSource { who: PlayerRef::Target(0) }))) =>
            {
                Some(*p)
            }
            _ => None,
        })
    }

    /// The seats `chooser` may name, headless pick first: the most hostile
    /// opponent, then the other opponents in turn order, then (unless
    /// `opponent`) the chooser and its teammates.
    pub(crate) fn player_ballot(&self, chooser: usize, opponent: bool) -> Vec<usize> {
        let order = self.seats_in_turn_order_from(chooser);
        let hostile = self.default_hostile_opponent(chooser);
        let mut seats: Vec<usize> = hostile.into_iter().collect();
        let foe = |q: usize| q != chooser && !self.same_team(q, chooser);
        for &q in &order {
            if foe(q) && self.players[q].is_alive() && Some(q) != hostile {
                seats.push(q);
            }
        }
        if !opponent {
            seats.extend(order.iter().copied().filter(|&q| !foe(q) && self.players[q].is_alive()));
        }
        seats
    }

    /// `Effect::ChoosePlayerForSource` — stamp the controller's pick on the
    /// source's `chosen_player`. A prompting seat suspends; the answer is
    /// applied by `ChosenPlayerPending`.
    pub(super) fn choose_player_for_source(&mut self, opponent: bool, ctx: &EffectContext) -> Result<(), GameError> {
        let Some(source) = ctx.source else { return Ok(()) };
        let seats = self.player_ballot(ctx.controller, opponent);
        if seats.is_empty() {
            return Ok(());
        }
        let decision = ballot_decision(source, &seats, if opponent { "Choose an opponent" } else { "Choose a player" });
        let pending = PendingEffectState::ChosenPlayerPending { target_id: source, seats: seats.clone() };
        let answer = if seats.len() == 1 {
            DecisionAnswer::Amount(0)
        } else if self.seat_prompts(ctx.controller) {
            self.suspend_signal = Some(Box::new((decision, pending, Effect::Noop)));
            return Ok(());
        } else if matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
            DecisionAnswer::Amount(0)
        } else {
            self.decider.decide(&decision)
        };
        self.apply_chosen_player_answer(source, &seats, &answer)
    }

    /// `ChosenPlayerPending`'s apply: the `Amount(i)` answer indexes `seats`.
    pub(crate) fn apply_chosen_player_answer(
        &mut self,
        source: CardId,
        seats: &[usize],
        answer: &DecisionAnswer,
    ) -> Result<(), GameError> {
        let DecisionAnswer::Amount(i) = answer else { return Err(GameError::DecisionAnswerMismatch) };
        let Some(&pick) = seats.get(*i as usize).or(seats.first()) else { return Ok(()) };
        if let Some(c) = self.source_choices_mut(source) {
            c.chosen_player = Some(pick);
        }
        Ok(())
    }

    /// The living opponents of `me`, headless pick first: the one with the
    /// fewest creatures (a gift goes where it helps least), turn order
    /// breaking ties.
    fn gift_ballot(&self, me: usize) -> Vec<usize> {
        let mut opps: Vec<usize> = self
            .seats_in_turn_order_from(me)
            .into_iter()
            .filter(|&p| p != me && !self.same_team(p, me) && self.players[p].is_alive())
            .collect();
        // Stable: turn order breaks ties.
        opps.sort_by_key(|&p| self.battlefield.iter().filter(|c| c.controller == p && self.computed_is_creature(c)).count());
        opps
    }

    /// "Choose an opponent" made where no resolution can suspend — a cast's
    /// additional cost (Gift, CR 702.174a / 601.2b), a replacement as a
    /// permanent enters (a Siege's protector, CR 310.12a), a state-based action
    /// (CR 704.5x-y) or a cast trigger's copy (Demonstrate, CR 702.144a) — with
    /// nobody asked: a scripted decider answers the
    /// [`gift_ballot`](Self::gift_ballot), any other seat takes its headless
    /// pick. [`name_opponent`](Self::name_opponent) asks a person.
    pub(crate) fn choose_opponent_at_once(&mut self, chooser: usize, source: CardId, prompt: &str) -> Option<usize> {
        let opps = self.gift_ballot(chooser);
        self.choose_seat_at_once(source, &opps, prompt)
    }

    /// [`choose_opponent_at_once`](Self::choose_opponent_at_once) over a ballot the caller
    /// ranked (its headless pick first): "an opponent" a cost or upkeep payment names.
    pub(crate) fn choose_seat_at_once(&mut self, source: CardId, seats: &[usize], prompt: &str) -> Option<usize> {
        let i = if seats.len() <= 1 || matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
            0
        } else {
            match self.decider.decide(&ballot_decision(source, seats, prompt)) {
                DecisionAnswer::Amount(n) => n as usize,
                _ => 0,
            }
        };
        seats.get(i).or(seats.first()).copied()
    }

    /// CR 608.2d — "an opponent" an effect gives something to or takes something
    /// from is its controller's choice: a person makes it once a resolution, a
    /// headless seat takes the most hostile.
    pub(crate) fn name_the_opponent(&mut self, effect: &Effect, ctx: &EffectContext) {
        use crate::effect::PlayerRef::HostileOpponent as H;
        use crate::effect::Selector;
        let p = ctx.controller;
        let asks = matches!(
            effect,
            Effect::GainControl { to: Some(H), .. }
                | Effect::Fateseal { who: H, .. }
                | Effect::PlayerReturnsPermanentsToHand { who: H, .. }
                | Effect::SkipTurns { who: H, .. }
                | Effect::NameCreatureTypeBy { who: H, .. }
                | Effect::SecretNumbersMatch { opponent: H, .. }
                | Effect::LookAtHand { who: Selector::Player(H) }
        );
        if !asks || self.scratch.named_opponent.is_some_and(|(by, _)| by == p) {
            return;
        }
        let seats = self.player_ballot(p, true);
        if seats.len() > 1
            && let Some(seat) = self.person_picks_seat(p, &seats)
        {
            self.scratch.named_opponent = Some((p, seat));
        }
    }

    /// CR 608.2d — "a creature card from your graveyard" (`Selector::Take`, or its
    /// priciest-first twin) is the controller's choice where nothing orders the
    /// cards: the same effect on what a person picked. `None` for any other seat,
    /// for another player's cards (that player's choice as often as not) and for a
    /// library's top.
    pub(crate) fn person_takes(&mut self, effect: &Effect, ctx: &EffectContext) -> Option<Effect> {
        use crate::card::Zone;
        use crate::decision::PickValue;
        use crate::effect::{PlayerRef, Selector as S, ZoneDest};
        let p = ctx.controller;
        let (what, gain) = match effect {
            Effect::Move { what, to } => (what, matches!(to, ZoneDest::Hand(_) | ZoneDest::Battlefield { .. })),
            Effect::Untap { what, .. } => (what, true),
            Effect::Destroy { what } => (what, false),
            _ => return None,
        };
        let (S::Take { inner, count } | S::TakeGreatestManaValue { inner, count }) = what else { return None };
        let theirs = match &**inner {
            S::CardsInZone { who: PlayerRef::You, zone, .. } => !matches!(zone, Zone::Library),
            S::EachPermanent(_) | S::CardExiledWithSource => true,
            _ => false,
        };
        if !theirs || !self.poses_to_person(p) {
            return None;
        }
        let n = self.evaluate_value(count, ctx).max(0) as usize;
        let ids: Vec<CardId> = self.resolve_selector(inner, ctx).iter().filter_map(|e| e.as_card_id()).collect();
        if n == 0 || ids.len() <= n {
            return None;
        }
        // "Up to two" may stop short; one card, or a loss, may not.
        let min = if gain && n > 1 { 0 } else { n };
        let value = if gain { PickValue::Gain } else { PickValue::Cost };
        let prompt = if n == 1 { "Choose a card".to_string() } else { format!("Choose {n} cards") };
        let picked = S::ExactObjects(self.person_picks(p, ctx.source, prompt, &ids, (min, n), value)?);
        let mut chosen = effect.clone();
        match &mut chosen {
            Effect::Move { what, .. } | Effect::Untap { what, .. } | Effect::Destroy { what } => *what = picked,
            _ => {}
        }
        Some(chosen)
    }

    /// One of `seats`, picked by the person `p`; `None` when nobody is asked.
    pub(crate) fn person_picks_seat(&mut self, p: usize, seats: &[usize]) -> Option<usize> {
        match self.rehearsed_answer(p, &ballot_decision(CardId(0), seats, "Choose an opponent"))? {
            DecisionAnswer::Amount(n) => seats.get(n as usize).copied(),
            _ => None,
        }
    }

    /// [`choose_opponent_at_once`](Self::choose_opponent_at_once), a person asked for theirs
    /// (`game/rehearsal.rs`): for an arm with no logged ask after it.
    pub(crate) fn name_opponent(&mut self, chooser: usize, source: CardId, prompt: &str) -> Option<usize> {
        let opps = self.gift_ballot(chooser);
        self.name_seat(chooser, source, &opps, prompt)
    }

    /// [`choose_seat_at_once`](Self::choose_seat_at_once) by `chooser`, a person asked.
    pub(crate) fn name_seat(&mut self, chooser: usize, source: CardId, seats: &[usize], prompt: &str) -> Option<usize> {
        if seats.len() > 1
            && let Some(answer) = self.rehearsed_answer(chooser, &ballot_decision(source, seats, prompt))
        {
            let DecisionAnswer::Amount(i) = answer else { return seats.first().copied() };
            return seats.get(i as usize).or(seats.first()).copied();
        }
        self.choose_seat_at_once(source, seats, prompt)
    }

    /// [`name_opponent`](Self::name_opponent) as an arm's logged ask, for one that asks
    /// again after it. Outer `None` is a suspend.
    pub(crate) fn ask_opponent(
        &mut self,
        cursor: &mut usize,
        chooser: usize,
        source: CardId,
        prompt: &str,
        effect: &crate::effect::Effect,
    ) -> Option<Option<usize>> {
        let opps = self.gift_ballot(chooser);
        if opps.len() < 2 || !self.poses_to_person(chooser) {
            return Some(self.choose_seat_at_once(source, &opps, prompt));
        }
        let names = opps.iter().map(|&p| self.players[p].name.clone()).collect();
        let i = self.ask_seat_option(cursor, chooser, prompt.to_string(), source, names, effect)?;
        Some(opps.get(i).copied())
    }

    /// CR 704.5x / 704.5y — a battle with no protector in the game (its
    /// protector left) and nothing attacking it, or a Siege its own controller
    /// protects (a control change), gets a new protector from its
    /// controller's opponents; with none to choose, it goes to its owner's
    /// graveyard.
    pub(crate) fn reseat_battle_protectors(&mut self, events: &mut Vec<GameEvent>) {
        use crate::game::types::AttackTarget;
        let stale: Vec<(CardId, usize)> = self
            .battlefield
            .iter()
            // One at defense 0 is on its way out (CR 704.5v), not looking for a protector.
            .filter(|c| c.definition.is_battle() && c.counter_count(crate::card::CounterType::Defense) > 0)
            .filter(|c| match c.protected_by {
                own if c.definition.is_control_point() => own != Some(c.controller),
                Some(pr) if pr == c.controller => true,
                Some(pr) if self.players.get(pr).is_some_and(|pl| pl.is_alive()) => false,
                _ => !self.attacking.iter().any(|a| a.target == AttackTarget::Battle(c.id)),
            })
            .map(|c| (c.id, c.controller))
            .collect();
        for (id, ctrl) in stale {
            if let Some(c) = self.battlefield_find_mut(id).filter(|c| c.definition.is_control_point()) {
                c.protected_by = Some(ctrl);
                continue;
            }
            match self.choose_opponent_at_once(ctrl, id, "Choose the Siege's protector") {
                Some(q) => {
                    if let Some(c) = self.battlefield_find_mut(id) {
                        c.protected_by = Some(q);
                    }
                }
                None => events.extend(self.remove_to_graveyard_with_triggers(id)),
            }
        }
    }

    /// `Effect::ChooseOpponentThen` — the controller names an opponent for
    /// `then`. The headless pick is the opponent with the fewest creatures
    /// (the gift goes where it helps least), turn order breaking ties — or
    /// `lead`'s opponent first (`Effect::ChooseOpponentLedBy`).
    pub(super) fn choose_opponent_then(
        &mut self,
        then: &Effect,
        lead: Option<&crate::effect::PlayerRef>,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let mut opps = self.gift_ballot(me);
        if let Some(first) = lead.and_then(|l| self.resolve_player(l, ctx))
            && let Some(at) = opps.iter().position(|&p| p == first)
        {
            let p = opps.remove(at);
            opps.insert(0, p);
        }
        self.run_opponent_ballot(opps, then, effect, ctx, events)
    }

    /// `Effect::ChooseOpponentWithMostLifeThen` — the ballot is the opponents
    /// tied for the most life among them, in `opponents_of` order, so the
    /// headless pick is `PlayerRef::HighestLifeOpponent`'s.
    pub(super) fn choose_opponent_with_most_life_then(
        &mut self,
        then: &Effect,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let opps = self.opponents_of(ctx.controller);
        let Some(most) = opps.iter().map(|&p| self.effective_life(p)).max() else { return Ok(()) };
        let tied = opps.into_iter().filter(|&p| self.effective_life(p) == most).collect();
        self.run_opponent_ballot(tied, then, effect, ctx, events)
    }

    /// `Effect::ChoosePlayerWithLowestLifeThen` — the ballot is every living
    /// player tied for the lowest life total.
    pub(super) fn choose_player_with_lowest_life_then(
        &mut self,
        then: &Effect,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(least) = self.living_seats().map(|p| self.effective_life(p)).min() else { return Ok(()) };
        let tied = self.living_seats().filter(|&p| self.effective_life(p) == least).collect();
        self.run_opponent_ballot(tied, then, effect, ctx, events)
    }

    /// Ask the controller to pick one of `opps` (headless: the first), then
    /// run `then` with the pick bound as `ChosenPlayerOfSource`.
    fn run_opponent_ballot(
        &mut self,
        opps: Vec<usize>,
        then: &Effect,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let i = match take_opt_scratch!(self.stashed_resolution_answer) {
            Some(DecisionAnswer::Amount(n)) => n as usize,
            _ if opps.len() <= 1 => 0,
            _ => {
                let decision = ballot_decision(ctx.source.unwrap_or(CardId(0)), &opps, if opps.contains(&me) { "Choose a player" } else { "Choose an opponent" });
                if self.seat_suspends(me) {
                    let max = opps.len() as u32 - 1;
                    self.suspend_signal =
                        Some(Box::new((decision, PendingEffectState::seated(me, PendingEffectState::AmountAnswerPending { max }), effect.clone())));
                    return Ok(());
                }
                match self.decider.kind() {
                    crate::decision::DeciderKind::Auto => 0,
                    _ => match self.decider.decide(&decision) {
                        DecisionAnswer::Amount(n) => n as usize,
                        _ => 0,
                    },
                }
            }
        };
        let Some(&pick) = opps.get(i).or(opps.first()) else { return Ok(()) };
        // Bound, not just set: a body that asks parks a continuation that
        // resumes after this arm restored the scratch.
        let bound = Effect::BindScratch {
            scratch: crate::effect::ScratchBinding::ChosenOpponent(pick),
            body: Box::new(then.clone()),
        };
        self.run_effect(&bound, ctx, events)
    }
}

impl GameState {
    /// `AddMana { who: PlayerOfYourChoice }` (Victory Chimes): a ballot of the
    /// living seats led by the controller, the headless pick. A mana ability
    /// suspends like any other resolution; the resume re-runs `effect`.
    pub(super) fn choose_mana_recipient(&mut self, effect: &Effect, ctx: &EffectContext) -> Option<usize> {
        let me = ctx.controller;
        let mut seats = vec![me];
        seats.extend(
            self.seats_in_turn_order_from(me).into_iter().filter(|&q| q != me && self.players[q].is_alive()),
        );
        let i = match take_opt_scratch!(self.stashed_resolution_answer) {
            Some(DecisionAnswer::Amount(n)) => n as usize,
            _ if seats.len() <= 1 => 0,
            _ => {
                let decision = ballot_decision(ctx.source.unwrap_or(CardId(0)), &seats, "Choose who adds the mana");
                if self.seat_suspends(me) {
                    let max = seats.len() as u32 - 1;
                    self.suspend_signal =
                        Some(Box::new((decision, PendingEffectState::seated(me, PendingEffectState::AmountAnswerPending { max }), effect.clone())));
                    return None;
                }
                match self.decider.kind() {
                    crate::decision::DeciderKind::Auto => 0,
                    _ => match self.decider.decide(&decision) {
                        DecisionAnswer::Amount(n) => n as usize,
                        _ => 0,
                    },
                }
            }
        };
        seats.get(i).or(seats.first()).copied()
    }

    /// `Effect::DealDamageToPlayerOrPlaneswalker`: the controller's ballot of
    /// that player and each planeswalker they control, headless answer first
    /// (the highest-loyalty planeswalker the damage kills, else the player).
    pub(super) fn deal_damage_to_player_or_planeswalker(
        &mut self,
        who: &crate::effect::PlayerRef,
        amount: &crate::effect::Value,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::card::{CardType, CounterType};
        use crate::effect::{PlayerRef, Selector, Value};
        let Some(p) = self.resolve_player(who, ctx) else { return Ok(()) };
        let n = self.evaluate_value(amount, ctx).max(0);
        let walkers: Vec<(CardId, u32, String)> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && self.computed_has_card_type(c, CardType::Planeswalker))
            .map(|c| (c.id, c.counter_count(CounterType::Loyalty), c.definition.name.to_string()))
            .collect();
        let mut options: Vec<Option<CardId>> = vec![None];
        let mut labels = vec![format!("Player {}", p + 1)];
        if let Some(kill) = walkers.iter().filter(|w| w.1 as i32 <= n).max_by_key(|w| w.1) {
            options.insert(0, Some(kill.0));
            labels.insert(0, kill.2.clone());
        }
        for (id, _, name) in &walkers {
            if !options.contains(&Some(*id)) {
                options.push(Some(*id));
                labels.push(name.clone());
            }
        }
        let i = match take_opt_scratch!(self.stashed_resolution_answer) {
            Some(DecisionAnswer::Amount(k)) => k as usize,
            _ if options.len() <= 1 => 0,
            _ => {
                let decision = Decision::ChooseOption {
                    source: ctx.source.unwrap_or(CardId(0)),
                    prompt: "Deal the damage to".to_string(),
                    options: labels,
                };
                if self.seat_suspends(ctx.controller) {
                    let max = options.len() as u32 - 1;
                    self.suspend_signal =
                        Some(Box::new((decision, PendingEffectState::seated(ctx.controller, PendingEffectState::AmountAnswerPending { max }), effect.clone())));
                    return Ok(());
                }
                match self.decider.kind() {
                    crate::decision::DeciderKind::Auto => 0,
                    _ => match self.decider.decide(&decision) {
                        DecisionAnswer::Amount(k) => k as usize,
                        _ => 0,
                    },
                }
            }
        };
        let to = match options.get(i).copied().flatten() {
            Some(w) => Selector::ExactObjects(vec![w]),
            None => Selector::Player(PlayerRef::Seat(p)),
        };
        self.run_effect(&Effect::DealDamage { to, amount: Value::Const(n) }, ctx, events)
    }
}

fn ballot_decision(source: CardId, seats: &[usize], prompt: &str) -> Decision {
    Decision::ChooseOption {
        source,
        prompt: prompt.to_string(),
        options: seats.iter().map(|q| format!("Player {}", q + 1)).collect(),
    }
}

impl GameState {
    /// `Effect::GainProtectionFromPlayer` (CR 702.16). `UntilNextTurn` lasts
    /// until the protected player's next turn; every other duration is read
    /// as end of turn for a player.
    pub(super) fn gain_protection_from_player(
        &mut self,
        what: &crate::effect::Selector,
        from: &crate::effect::PlayerRef,
        duration: crate::effect::Duration,
        ctx: &EffectContext,
    ) {
        use crate::card::SelectionRequirement as R;
        use crate::game::effects::EntityRef;
        // One seat, or a set locked as it resolves ("protection from each of
        // your opponents" — Cliffside Rescuer, CR 702.16j).
        let seats = self.resolve_players(from, ctx);
        let bit = seats.iter().fold(0u64, |b, &q| b | 1u64.checked_shl(q as u32).unwrap_or(0));
        let Some(filter) =
            seats.iter().map(|&q| R::ControlledBySeat(q as u8)).reduce(|a, b| R::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
        else {
            return;
        };
        let kw = crate::card::Keyword::ProtectionFromMatching(std::sync::Arc::new(filter));
        for ent in self.resolve_selector(what, ctx) {
            match ent {
                EntityRef::Player(p) if duration == crate::effect::Duration::UntilNextTurn => {
                    self.players[p].protected_from_seats_until_next_turn |= bit;
                }
                EntityRef::Player(p) => self.players[p].protected_from_seats_eot |= bit,
                EntityRef::Permanent(cid) => self.grant_keyword_for(cid, kw.clone(), duration, ctx),
                _ => {}
            }
        }
    }

    /// `Effect::ChooseDistinctPlayers` — the controller names a different
    /// living player for each body, in order, then each body runs as its
    /// player (`EachPlayerDoes`). A body left without a player to name does
    /// nothing. Headless: the first body is the controller's own, the rest
    /// go where a gift helps least (`gift_ballot`).
    pub(super) fn choose_distinct_players(
        &mut self,
        bodies: &[Effect],
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::effect::PlayerRef;
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let gifts = self.gift_ballot(me);
        let mut left: Vec<usize> = std::iter::once(me)
            .chain(gifts)
            .chain(self.seats_in_turn_order_from(me))
            .filter(|&q| self.players[q].is_alive())
            .fold(Vec::new(), |mut v, q| {
                if !v.contains(&q) {
                    v.push(q);
                }
                v
            });
        let mut cursor = 0usize;
        let mut runs = Vec::with_capacity(bodies.len());
        for (k, body) in bodies.iter().enumerate() {
            if left.is_empty() {
                break;
            }
            if k > 0 && left[0] == me && left.len() > 1 {
                left.rotate_left(1);
            }
            let labels: Vec<String> =
                left.iter().map(|&q| if q == me { "You".to_string() } else { format!("Player {}", q + 1) }).collect();
            let prompt = format!("Choose a player ({} of {})", k + 1, bodies.len());
            let Some(i) = self.ask_seat_option(&mut cursor, me, prompt, source, labels, effect) else {
                return Ok(());
            };
            let q = left.remove(i.min(left.len() - 1));
            runs.push(Effect::EachPlayerDoes { who: PlayerRef::Seat(q), body: Box::new(body.clone()) });
        }
        self.clear_answer_log();
        self.run_effect(&Effect::seq(runs), ctx, events)
    }

    /// `Effect::CantBeBlockedByPlayer` (CR 509.1b): the picked permanents
    /// can't be blocked by creatures those players control — one seat, or a
    /// set ("creatures your opponents control": `EachOpponent`, so a
    /// teammate's creatures still block).
    pub(super) fn cant_be_blocked_by_player(
        &mut self,
        what: &crate::effect::Selector,
        by: &crate::effect::PlayerRef,
        duration: crate::effect::Duration,
        ctx: &EffectContext,
    ) {
        use crate::card::SelectionRequirement as R;
        use crate::game::effects::EntityRef;
        let Some(filter) = self
            .resolve_players(by, ctx)
            .into_iter()
            .map(|q| R::ControlledBySeat(q as u8))
            .reduce(|a, b| R::Or(std::sync::Arc::new(a), std::sync::Arc::new(b)))
        else {
            return;
        };
        let kw = crate::card::Keyword::CantBeBlockedBy(std::sync::Arc::new(filter));
        for ent in self.resolve_selector(what, ctx) {
            if let EntityRef::Permanent(cid) = ent {
                self.grant_keyword_for(cid, kw.clone(), duration, ctx);
            }
        }
    }
}

impl GameState {
    /// `Effect::DealDamageToChosenCreatureOrPlayer` — not a target (Comet,
    /// Stellar Pup). The ballot is every creature then every living player,
    /// headless answer first: the greatest-power opposing creature the damage
    /// kills, else the opponent with the least life.
    pub(super) fn deal_damage_to_chosen_creature_or_player(
        &mut self,
        amount: &crate::effect::Value,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::effect::{PlayerRef, Selector, Value};
        let n = self.evaluate_value(amount, ctx).max(0);
        let me = ctx.controller;
        let mut creatures: Vec<(CardId, i32, bool, String)> = Vec::new();
        for c in self.battlefield.iter() {
            let Some(cp) = self.computed_permanent(c.id) else { continue };
            if !cp.card_types().contains(&crate::card::CardType::Creature) {
                continue;
            }
            let kills = cp.toughness - c.damage as i32 <= n;
            let foe = !self.same_team(c.controller, me);
            creatures.push((c.id, if foe && kills { cp.power } else { i32::MIN }, foe && kills, c.definition.name.to_string()));
        }
        let mut players: Vec<usize> = (0..self.players.len()).filter(|&q| self.players[q].is_alive()).collect();
        // Opponents first, least life first; the seat order breaks ties.
        players.sort_by_key(|&q| (self.same_team(q, me), self.players[q].life, q));
        let kill = creatures.iter().filter(|c| c.2).max_by_key(|c| (c.1, std::cmp::Reverse(c.0))).map(|c| c.0);
        let mut options: Vec<Result<CardId, usize>> = Vec::new();
        match kill {
            Some(id) => options.push(Ok(id)),
            None => options.extend(players.first().map(|&q| Err(q))),
        }
        for c in &creatures {
            if !options.contains(&Ok(c.0)) {
                options.push(Ok(c.0));
            }
        }
        for &q in &players {
            if !options.contains(&Err(q)) {
                options.push(Err(q));
            }
        }
        if options.is_empty() {
            return Ok(());
        }
        let labels: Vec<String> = options
            .iter()
            .map(|o| match o {
                Ok(id) => creatures.iter().find(|c| c.0 == *id).map_or_else(String::new, |c| c.3.clone()),
                Err(q) => format!("Player {}", q + 1),
            })
            .collect();
        let i = match take_opt_scratch!(self.stashed_resolution_answer) {
            Some(DecisionAnswer::Amount(k)) => k as usize,
            _ if options.len() <= 1 => 0,
            _ => {
                let decision = Decision::ChooseOption {
                    source: ctx.source.unwrap_or(CardId(0)),
                    prompt: "Deal the damage to".to_string(),
                    options: labels,
                };
                if self.seat_suspends(me) {
                    let max = options.len() as u32 - 1;
                    self.suspend_signal =
                        Some(Box::new((decision, PendingEffectState::seated(me, PendingEffectState::AmountAnswerPending { max }), effect.clone())));
                    return Ok(());
                }
                match self.decider.kind() {
                    crate::decision::DeciderKind::Auto => 0,
                    _ => match self.decider.decide(&decision) {
                        DecisionAnswer::Amount(k) => k as usize,
                        _ => 0,
                    },
                }
            }
        };
        let to = match options.get(i).or(options.first()).copied() {
            Some(Ok(id)) => Selector::ExactObjects(vec![id]),
            Some(Err(q)) => Selector::Player(PlayerRef::Seat(q)),
            None => return Ok(()),
        };
        self.run_effect(&Effect::DealDamage { to, amount: Value::Const(n) }, ctx, events)
    }
}
