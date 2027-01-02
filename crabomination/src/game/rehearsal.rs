//! CR 608.2d / 614.12a — a person's choices that come up where nothing can park:
//! once an effect has already changed something (new targets for a copy, a free
//! cast from the cards just exiled, "flip again?"), as a permanent enters, and
//! where the rules offer one with no effect under way — dredge (CR 702.52a),
//! "you may … instead" of a draw (CR 614.1a), what a Winter Orb lets up (CR 502.3),
//! which creatures are tapped for a cost.
//!
//! At a table with a person every action notes the first such question it can't
//! answer ([`GameState::rehearsed_answer`]). If there is one the action is
//! undone, the question posed while nothing has happened yet, and the action run
//! again on the answers so far. `GameState::rng` is part of what is undone, so
//! each run sees the same cards, coins and dice. A bot keeps the engine's pick.
//!
//! ⚠ An arm that asks here and then parks on a logged ask (`ask_seat_*`) re-runs
//! from its top and would ask again: such an arm logs every ask
//! (`ask_opponent`).

use super::GameState;
use super::effects::cast_aim::CastAim;
use super::types::{GameAction, GameError, GameEvent, PendingDecision, ResumeContext, StackItem};
use crate::card::CardId;
use crate::decision::{AmountKind, Decision, DecisionAnswer, DeciderKind, OptionalKind, PickValue};

/// An action being run on its answers so far.
#[derive(Clone, Default)]
pub(crate) struct Rehearsal {
    answers: Vec<DecisionAnswer>,
    read: usize,
    open: Option<(usize, Decision)>,
    /// `ask_seat_*` answer here too instead of parking (`aim_free_cast`).
    inline: bool,
}

impl Rehearsal {
    /// Has a question come up that has no answer yet?
    pub(crate) fn waits(&self) -> bool {
        self.open.is_some()
    }
}

impl GameState {
    /// Is a person at the table?
    pub(crate) fn poses_to_anyone(&self) -> bool {
        self.players.iter().any(|p| p.wants_ui && p.manual_mana && p.is_alive())
    }

    /// Does the action about to run go through [`Self::rehearse`]?
    pub(crate) fn rehearses(&self) -> bool {
        self.poses_to_anyone()
            && self.scratch.rehearsal.is_none()
            && matches!(self.decider.kind(), DeciderKind::Auto)
    }

    /// `perform_action` at a table with a person, on the answers so far.
    pub(crate) fn rehearse(
        &mut self,
        action: GameAction,
        answers: Vec<DecisionAnswer>,
    ) -> Result<Vec<GameEvent>, GameError> {
        let mut before = self.clone();
        self.scratch.rehearsal = Some(Box::new(Rehearsal { answers: answers.clone(), ..Default::default() }));
        let out = self.perform_action_now(action.clone());
        if self.scratch.or_pay.is_some() {
            self.scratch.or_pay = None;
        }
        if self.scratch.granted_alt.is_some() {
            self.scratch.granted_alt = None;
        }
        let open = self.scratch.rehearsal.take().and_then(|r| r.open);
        let Some((player, decision)) = open else {
            if out.is_ok() {
                self.hold_wrapped_cast(before, action)?;
            }
            return out;
        };
        std::mem::swap(&mut before.decider, &mut self.decider);
        *self = before;
        let under = self.pending_decision.take();
        let resume = ResumeContext::Rehearsed { player, action: Box::new(action), answers, under };
        self.pending_decision = Some(Box::new(PendingDecision { decision, resume }));
        Ok(Vec::new())
    }

    /// Is the question waiting one of [`Self::rehearse`]'s?
    pub(crate) fn rehearsed_pending(&self) -> bool {
        self.pending_decision.as_ref().is_some_and(|p| matches!(p.resume, ResumeContext::Rehearsed { .. }))
    }

    /// The answer to [`Self::rehearse`]'s question: run the action again. One of the
    /// wrong shape is refused and the question stands.
    pub(crate) fn answer_rehearsed(&mut self, answer: DecisionAnswer) -> Result<Vec<GameEvent>, GameError> {
        let cancel = matches!(answer, DecisionAnswer::CancelAction);
        let taken = self.pending_decision.take_if(|p| {
            if cancel { p.resume.is_action_replay() } else { fits(&p.decision, &answer) }
        });
        let Some(ResumeContext::Rehearsed { action, mut answers, under, .. }) = taken.map(|p| p.resume) else {
            return Err(GameError::DecisionAnswerMismatch);
        };
        if cancel {
            return Ok(Vec::new());
        }
        self.pending_decision = under;
        answers.push(answer);
        self.rehearse(*action, answers)
    }

    /// CR 800.4a — a player left while a rehearsed question waited. The answers so
    /// far may be moot and nothing has happened: the action is still to be taken,
    /// or the question it answers still to be answered.
    pub(crate) fn drop_rehearsal_on_departure(&mut self) {
        if self.rehearsed_pending()
            && let Some(asked) = self.pending_decision.take()
            && let ResumeContext::Rehearsed { under, .. } = asked.resume
        {
            self.pending_decision = under;
        }
    }

    /// The answer `seat` gave to this question; with none left it is noted, and the
    /// policy's stands in for the rest of a run that will be undone. `None` for a
    /// seat nobody asks: the engine's pick.
    pub(crate) fn rehearsed_answer(&mut self, seat: usize, decision: &Decision) -> Option<DecisionAnswer> {
        // Read first: a store unshares the scratch group (CLAUDE.md, CoW groups).
        self.scratch.rehearsal.as_ref()?;
        if !self.poses_to_person(seat) || !self.seat_suspends(seat) {
            return None;
        }
        let r = self.scratch.rehearsal.as_mut()?;
        if r.open.is_none() {
            if let Some(a) = r.answers.get(r.read).filter(|a| fits(decision, a)) {
                let a = a.clone();
                r.read += 1;
                return Some(a);
            }
            r.open = Some((seat, decision.clone()));
        }
        Some(self.decider.decide(decision))
    }

    /// [`Self::rehearsed_answer`], else the decider's.
    pub(crate) fn decide_for(&mut self, seat: usize, decision: &Decision) -> DecisionAnswer {
        self.rehearsed_answer(seat, decision).unwrap_or_else(|| self.decider.decide(decision))
    }

    /// Is an `ask_seat_*` answered at once instead of parking ([`Self::aim_free_cast`])?
    pub(crate) fn asks_inline(&self) -> bool {
        self.scratch.rehearsal.as_ref().is_some_and(|r| r.inline)
    }

    /// An `ask_seat_*` that isn't parking: [`Self::decide_for`] in an inline ask.
    pub(crate) fn decide_inline(&mut self, seat: usize, decision: &Decision) -> DecisionAnswer {
        if self.asks_inline() { self.decide_for(seat, decision) } else { self.decider.decide(decision) }
    }

    /// [`Self::decide_for`] where the engine's own pick beats `AutoDecider`'s:
    /// `None` is that pick.
    pub(crate) fn decide_or_policy(&mut self, seat: usize, decision: &Decision) -> Option<DecisionAnswer> {
        let answer = self.rehearsed_answer(seat, decision);
        if answer.is_some() || matches!(self.decider.kind(), DeciderKind::Auto) {
            return answer;
        }
        Some(self.decider.decide(decision))
    }

    /// "You may cast [`card`] without paying its mana cost", asked of `seat`
    /// mid-resolution; the policy is [`Self::auto_free_cast_ok`].
    pub(crate) fn takes_free_cast(&mut self, seat: usize, card: CardId, source: CardId, description: String) -> bool {
        let decision = Decision::OptionalTrigger { source, description, kind: OptionalKind::CastFree };
        match self.decide_or_policy(seat, &decision) {
            Some(answer) => matches!(answer, DecisionAnswer::Bool(true)),
            None => self.auto_free_cast_ok(seat, card),
        }
    }

    /// CR 601.2b-c — the modes and targets of `card`, cast for free by `seat`
    /// mid-resolution: a person names them, a pod's bot gets the engine's.
    /// `None` when the cast can't be made.
    pub(crate) fn aim_free_cast(&mut self, seat: usize, card: CardId) -> Option<CastAim> {
        let spell = self.find_card_anywhere(card)?.clone();
        if !self.poses_choices(seat) {
            return Some(CastAim::at(self.auto_target_for_effect_avoiding(&spell.definition.effect, seat, Some(card))));
        }
        if !self.poses_to_person(seat) || self.scratch.rehearsal.is_none() {
            return self.auto_cast_aim(&spell, seat, 0);
        }
        // `ask_cast_aim` logs its asks for a re-run; these never park.
        let log = std::mem::take(&mut self.scratch.resolution_answer_log);
        let seats = std::mem::take(&mut self.scratch.resolution_answer_seats);
        let inline = |g: &mut Self, on: bool| {
            if let Some(r) = &mut g.scratch.rehearsal {
                r.inline = on;
            }
        };
        inline(self, true);
        let aim = self.ask_cast_aim(&mut 0, &spell, seat, 0, &crate::effect::Effect::Noop);
        inline(self, false);
        self.scratch.resolution_answer_log = log;
        self.scratch.resolution_answer_seats = seats;
        aim.flatten()
    }

    /// `min..=max` of `ids` a person picks; `None` for any other seat, and with
    /// nothing to choose. A short answer is made up from the front of `ids`.
    pub(crate) fn person_picks(
        &mut self,
        seat: usize,
        source: Option<CardId>,
        prompt: impl Into<String>,
        ids: &[CardId],
        (min, max): (usize, usize),
        value: PickValue,
    ) -> Option<Vec<CardId>> {
        if !self.poses_to_person(seat) || max == 0 || ids.len() <= min {
            return None;
        }
        let name = |id: CardId| self.find_card_anywhere(id).map_or(String::new(), |c| c.definition.name.to_string());
        let decision = Decision::ChooseCards {
            source: source.unwrap_or(CardId(0)),
            prompt: prompt.into(),
            candidates: ids.iter().map(|&id| (id, name(id))).collect(),
            min: min as u32,
            max: max.min(ids.len()) as u32,
            eligible: None,
            value,
        };
        let DecisionAnswer::Cards(answer) = self.rehearsed_answer(seat, &decision)? else { return None };
        let mut picked: Vec<CardId> = Vec::new();
        for id in answer {
            if ids.contains(&id) && !picked.contains(&id) && picked.len() < max {
                picked.push(id);
            }
        }
        for &id in ids {
            if picked.len() < min && !picked.contains(&id) {
                picked.push(id);
            }
        }
        Some(picked)
    }

    /// `ids` in the order a person says, one at a time; as they came for any other seat.
    pub(crate) fn person_orders(&mut self, seat: usize, source: Option<CardId>, prompt: &str, mut ids: Vec<CardId>) -> Vec<CardId> {
        let mut ordered = Vec::with_capacity(ids.len());
        while ids.len() > 1 {
            let next = self.person_picks(seat, source, prompt, &ids, (1, 1), PickValue::Gain).and_then(|p| p.first().copied());
            let Some(next) = next else { break };
            ids.retain(|id| *id != next);
            ordered.push(next);
        }
        ordered.extend(ids);
        ordered
    }

    /// A person's yes or no; `None` for any other seat.
    pub(crate) fn person_says(
        &mut self,
        seat: usize,
        source: Option<CardId>,
        description: impl Into<String>,
        kind: OptionalKind,
    ) -> Option<bool> {
        if !self.poses_to_person(seat) {
            return None;
        }
        let decision = Decision::OptionalTrigger { source: source.unwrap_or(CardId(0)), description: description.into(), kind };
        self.rehearsed_answer(seat, &decision).map(|a| matches!(a, DecisionAnswer::Bool(true)))
    }

    /// One of `n` options a person picks; `None` for any other seat, and with
    /// nothing to choose.
    pub(crate) fn person_picks_option(
        &mut self,
        seat: usize,
        source: Option<CardId>,
        prompt: impl Into<String>,
        n: usize,
        options: impl FnOnce() -> Vec<String>,
    ) -> Option<usize> {
        if !self.poses_to_person(seat) || n < 2 {
            return None;
        }
        let decision =
            Decision::ChooseOption { source: source.unwrap_or(CardId(0)), prompt: prompt.into(), options: options() };
        match self.rehearsed_answer(seat, &decision)? {
            DecisionAnswer::Amount(i) => Some((i as usize).min(n - 1)),
            _ => None,
        }
    }

    /// A number up to `max` a person picks; `None` for any other seat.
    pub(crate) fn person_picks_amount(
        &mut self,
        seat: usize,
        source: Option<CardId>,
        prompt: impl Into<String>,
        max: u32,
        kind: AmountKind,
    ) -> Option<u32> {
        if !self.poses_to_person(seat) || max == 0 {
            return None;
        }
        let decision = Decision::ChooseAmount { source: source.unwrap_or(CardId(0)), prompt: prompt.into(), max, kind };
        match self.rehearsed_answer(seat, &decision)? {
            DecisionAnswer::Amount(n) => Some(n.min(max)),
            _ => None,
        }
    }

    /// "You may pay {E}", "unless you pay {E}": a person may refuse; any other seat pays.
    pub(crate) fn person_pays_energy(&mut self, seat: usize, ctx: &super::effects::EffectContext, amount: u32) -> bool {
        self.person_says(seat, ctx.source, format!("Pay {{E}}×{amount}?"), OptionalKind::Neutral).unwrap_or(true)
    }

    /// CR 122.6 — "remove up to `budget` counters from" `card`, a person's: how many
    /// of each kind on it.
    pub(crate) fn remove_counters_asking(
        &mut self,
        card: CardId,
        budget: u32,
        ctx: &super::effects::EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        use crate::card::CounterType;
        let keep_stun = self.stun_locked_on(card);
        let Some(c) = self.battlefield_find(card) else { return };
        let mut kinds: Vec<(CounterType, u32)> = c.counters.iter().map(|(k, n)| (*k, *n)).collect();
        kinds.retain(|(k, n)| *n > 0 && !k.is_designation() && !(keep_stun && *k == CounterType::Stun));
        let mut left = budget;
        for (kind, has) in kinds {
            let prompt = format!("Remove how many {} counters?", kind.label().to_lowercase());
            let n = self
                .person_picks_amount(ctx.controller, ctx.source, prompt, has.min(left), AmountKind::Upside)
                .unwrap_or(0);
            let removed = self.battlefield_find_mut(card).filter(|_| n > 0).map_or(0, |c| c.remove_counters(kind, n));
            if removed > 0 {
                left -= removed;
                self.counters_removed_this_effect += removed;
                events.push(GameEvent::CounterRemoved { card_id: card, counter_type: kind, count: removed });
            }
        }
    }
}

/// Is `answer` the kind `decision` calls for? The arm still checks what it names.
fn fits(decision: &Decision, answer: &DecisionAnswer) -> bool {
    use DecisionAnswer as A;
    match decision {
        Decision::ChooseTarget { .. } => matches!(answer, A::Target(_) | A::DeclineTarget),
        Decision::OptionalTrigger { .. } => matches!(answer, A::Bool(_)),
        Decision::ChooseOption { .. } | Decision::ChooseAmount { .. } => matches!(answer, A::Amount(_)),
        Decision::ChooseColor { .. } => matches!(answer, A::Color(_)),
        Decision::ChooseCards { .. } => matches!(answer, A::Cards(_)),
        Decision::ChooseCreatureType { .. } => matches!(answer, A::CreatureType(_)),
        Decision::ChooseMode { .. } => matches!(answer, A::Mode(_)),
        Decision::SearchLibrary { .. } => matches!(answer, A::Search(_)),
        _ => !matches!(answer, A::CancelAction),
    }
}

impl PendingDecision {
    /// CR 608.2n — the spell card a paused resolution holds: it is still on the
    /// stack by the rules, but only here.
    pub fn held_spell(&self) -> Option<&crate::card::CardInstance> {
        match &self.resume {
            ResumeContext::Spell { card, .. } => Some(card),
            ResumeContext::Rehearsed { under: Some(held), .. } => held.held_spell(),
            _ => None,
        }
    }

    /// The name shown over a rehearsed question.
    pub(crate) fn rehearsed_source_name(&self, state: &GameState) -> Option<String> {
        let ResumeContext::Rehearsed { under, .. } = &self.resume else { return None };
        if let Some(held) = under {
            return held.source_card_name(state);
        }
        let card = match state.stack.last()? {
            StackItem::Spell { card, .. } => card,
            StackItem::Trigger { source, .. } => state.find_card_anywhere(*source)?,
        };
        (!card.face_down).then(|| card.definition.name.to_string())
    }
}
