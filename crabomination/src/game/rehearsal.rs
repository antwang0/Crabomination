//! CR 608.2d / 614.12a — a person's choices that come up where nothing can park:
//! as a permanent enters, or once an effect has already changed something (new
//! targets for a copy, a free cast from the cards just exiled). The resolution
//! is run on a copy first; the first question the copy can't answer is posed
//! while nothing has happened yet, and once a copy runs through on the answers
//! the real one follows. `GameState::rng` travels with the copy, so both see the
//! same cards, coins and dice. A bot, and a choice made outside a resolution (a
//! cost, a state-based action), keep the engine's pick.
//!
//! ⚠ An arm that asks here and then parks on a logged ask (`ask_seat_*`) re-runs
//! from its top and would ask again: such an arm logs every ask
//! (`ask_opponent`).

use super::GameState;
use super::effects::cast_aim::CastAim;
use super::types::{GameError, GameEvent, PendingDecision, ResumeContext, StackItem};
use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer, DeciderKind, OptionalKind};

impl GameState {
    fn rehearses(&self) -> bool {
        !self.rehearsing
            && self.players.iter().any(|p| p.wants_ui && p.manual_mana && p.is_alive())
            && matches!(self.decider.kind(), DeciderKind::Auto)
    }

    /// Pose the next question the item about to resolve can't park on, if there
    /// is one left. The caller leaves the stack alone while it waits.
    pub(crate) fn pose_before_resolving(&mut self) -> bool {
        if self.stack.is_empty() || !self.rehearses() {
            return false;
        }
        let mut copy = self.clone();
        copy.rehearsing = true;
        let _ = copy.resolve_top_of_stack_inner();
        self.pose_rehearsed(copy, None)
    }

    /// The same for the rest of a resolution that `answer` lets go on.
    fn pose_before_resuming(&mut self, answer: &DecisionAnswer) -> bool {
        let Some(asked) = self.pending_decision.as_ref() else { return false };
        // A cast or activation being announced has its own asks, and the
        // rehearsed answer's own resume rehearses again.
        if asked.resume.is_action_replay()
            || matches!(asked.resume, ResumeContext::Rehearsed { .. } | ResumeContext::Mulligan { .. })
            || !self.rehearses()
        {
            return false;
        }
        let mut copy = self.clone();
        copy.rehearsing = true;
        let _ = copy.submit_decision_inner(answer.clone());
        self.pose_rehearsed(copy, Some(answer))
    }

    fn pose_rehearsed(&mut self, mut copy: GameState, resuming: Option<&DecisionAnswer>) -> bool {
        let Some((player, decision)) = copy.rehearsed_question.take() else { return false };
        let paused = resuming.and_then(|a| Some(Box::new((*self.pending_decision.take()?, a.clone()))));
        self.pending_decision =
            Some(Box::new(PendingDecision { decision, resume: ResumeContext::Rehearsed { player, paused } }));
        true
    }

    /// `submit_decision`, a person's next question first.
    pub(super) fn submit_rehearsed(&mut self, answer: DecisionAnswer) -> Result<Vec<GameEvent>, GameError> {
        let mut answer = answer;
        // As a paused resolution refuses a wrong-shaped answer: the question stands.
        if let Some(asked) = self.pending_decision.as_ref()
            && matches!(asked.resume, ResumeContext::Rehearsed { .. })
            && !fits(&asked.decision, &answer)
        {
            return Err(GameError::DecisionAnswerMismatch);
        }
        if let Some(ResumeContext::Rehearsed { paused, .. }) = self.pending_decision.as_mut().map(|p| &mut p.resume)
            && let Some(held) = paused.take()
        {
            let (asked, first) = *held;
            self.rehearsed_answers.push(std::mem::replace(&mut answer, first));
            self.pending_decision = Some(Box::new(asked));
        }
        if self.pose_before_resuming(&answer) {
            return Ok(vec![]);
        }
        let out = self.submit_decision_inner(answer);
        self.forget_rehearsal();
        out
    }

    pub(crate) fn forget_rehearsal(&mut self) {
        if !self.rehearsed_answers.is_empty() && !matches!(self.pending_resume(), Some(ResumeContext::Rehearsed { .. })) {
            self.rehearsed_answers.clear();
        }
    }

    fn pending_resume(&self) -> Option<&ResumeContext> {
        self.pending_decision.as_ref().map(|p| &p.resume)
    }

    /// CR 800.4a — a player left while a rehearsed question waited. The answers
    /// so far may be moot: put back the question the resolution was paused on,
    /// or leave the item on the stack to resolve afresh.
    pub(crate) fn drop_rehearsal_on_departure(&mut self) {
        if !matches!(self.pending_resume(), Some(ResumeContext::Rehearsed { .. })) {
            return;
        }
        if let Some(asked) = self.pending_decision.take()
            && let ResumeContext::Rehearsed { paused: Some(held), .. } = asked.resume
        {
            self.pending_decision = Some(Box::new(held.0));
        }
        self.rehearsed_answers.clear();
    }

    /// The answer `seat` gave to this question; a copy with none left notes the
    /// question instead. `None` is the engine's pick.
    pub(crate) fn rehearsed_answer(&mut self, seat: usize, decision: &Decision) -> Option<DecisionAnswer> {
        if !self.poses_to_person(seat) {
            return None;
        }
        if !self.rehearsed_answers.is_empty() {
            return Some(self.rehearsed_answers.remove(0));
        }
        if self.rehearsing && self.rehearsed_question.is_none() {
            self.rehearsed_question = Some((seat, decision.clone()));
        }
        None
    }

    /// [`Self::rehearsed_answer`], else the decider's.
    pub(crate) fn decide_for(&mut self, seat: usize, decision: &Decision) -> DecisionAnswer {
        self.rehearsed_answer(seat, decision).unwrap_or_else(|| self.decider.decide(decision))
    }

    /// An `ask_seat_*` that isn't parking: [`Self::decide_for`] in an inline ask.
    pub(crate) fn decide_inline(&mut self, seat: usize, decision: &Decision) -> DecisionAnswer {
        if self.asks_inline { self.decide_for(seat, decision) } else { self.decider.decide(decision) }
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
        if !self.poses_to_person(seat) || (!self.rehearsing && self.rehearsed_answers.is_empty()) {
            return self.auto_cast_aim(&spell, seat, 0);
        }
        // `ask_cast_aim` logs its asks for a re-run; these never park.
        let log = std::mem::take(&mut self.scratch.resolution_answer_log);
        let seats = std::mem::take(&mut self.scratch.resolution_answer_seats);
        self.asks_inline = true;
        let aim = self.ask_cast_aim(&mut 0, &spell, seat, 0, &crate::effect::Effect::Noop);
        self.asks_inline = false;
        self.scratch.resolution_answer_log = log;
        self.scratch.resolution_answer_seats = seats;
        aim.flatten()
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
        _ => !matches!(answer, A::CancelAction),
    }
}

impl PendingDecision {
    /// CR 608.2n — the spell card a paused resolution holds: it is still on the
    /// stack by the rules, but only here.
    pub fn held_spell(&self) -> Option<&crate::card::CardInstance> {
        match &self.resume {
            ResumeContext::Spell { card, .. } => Some(card),
            ResumeContext::Rehearsed { paused: Some(held), .. } => held.0.held_spell(),
            _ => None,
        }
    }

    /// The name shown over a rehearsed question.
    pub(crate) fn rehearsed_source_name(&self, state: &GameState) -> Option<String> {
        let ResumeContext::Rehearsed { paused, .. } = &self.resume else { return None };
        if let Some(held) = paused {
            return held.0.source_card_name(state);
        }
        let card = match state.stack.last()? {
            StackItem::Spell { card, .. } => card,
            StackItem::Trigger { source, .. } => state.find_card_anywhere(*source)?,
        };
        (!card.face_down).then(|| card.definition.name.to_string())
    }
}
