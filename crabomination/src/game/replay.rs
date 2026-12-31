//! CR 601.2 / 602.2 — a cast or activation whose costs ask a person several
//! questions. Each answer replays the action from the top and the replay uses it
//! up, so the answers so far ride along until the last one ([`Replay`]); without
//! that "spend your floating mana?" and "sacrifice which?" asked in turns forever.
//!
//! A cast that pays more after its inner cast (replicate, squad, …) is undone when
//! that one stops to ask, and replays whole: it used to charge for the rest at
//! once and come back as the plain cast.

use serde::{Deserialize, Serialize};

use super::types::{GameAction, GameError, GameEvent, PendingDecision, Target};
use super::GameState;
use crate::card::CardId;

/// What the question now open belongs to.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Replay {
    /// The question, so an abandoned one's answers reach no other.
    posed: String,
    /// The cast around the one the question replays.
    whole: Option<GameAction>,
    picks: Picks,
}

macro_rules! picks {
    ($($group:ident . $field:ident : $t:ty),* $(,)?) => {
        /// The cost answers a replay reads, once each.
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        struct Picks { $($field: Option<$t>),* }

        impl Picks {
            fn of(g: &GameState) -> Self {
                Self { $($field: picks!(@ g, $group, $field).clone()),* }
            }

            fn restore(self, g: &mut GameState) {
                $(if self.$field.is_some() { picks!(@ g, $group, $field) = self.$field; })*
            }

            fn clear(g: &mut GameState) {
                $(if picks!(@ g, $group, $field).is_some() { picks!(@ g, $group, $field) = None; })*
            }
        }
    };
    (@ $g:ident, game, $f:ident) => { $g.$f };
    (@ $g:ident, scratch, $f:ident) => { $g.scratch.$f };
}

picks! {
    game.pending_cast_spend_float: bool,
    game.pending_ability_sac_other: CardId,
    game.pending_ability_tap_other: CardId,
    scratch.pending_cast_sacrifices: Vec<CardId>,
    scratch.pending_cast_discards: Vec<CardId>,
    scratch.pending_escape_cards: Vec<CardId>,
    scratch.pending_ability_exile_other: Vec<CardId>,
    scratch.pending_ability_sac_any: Vec<CardId>,
    scratch.pending_ability_exile_permanent: CardId,
    scratch.pending_ability_unattach: CardId,
    scratch.pending_ability_blight: CardId,
    scratch.pending_ability_bounce_other: CardId,
    scratch.pending_ability_exiled_with: CardId,
    scratch.pending_ability_discard: Vec<CardId>,
}

type Announced<'a> = (&'a mut Option<Target>, &'a mut Vec<Target>, Option<&'a mut Option<usize>>, &'a mut Option<u32>);

/// What was announced for a cast that wraps another.
fn wrapper(action: &mut GameAction) -> Option<Announced<'_>> {
    use GameAction as A;
    match action {
        A::CastSpellKickers { target, additional_targets, mode, x_value, .. }
        | A::CastSpellCasualty { target, additional_targets, mode, x_value, .. }
        | A::CastSpellBargain { target, additional_targets, mode, x_value, .. }
        | A::CastSpellSpliced { target, additional_targets, mode, x_value, .. }
        | A::CastSpellSacrificeReduce { target, additional_targets, mode, x_value, .. }
        | A::CastSpellSquad { target, additional_targets, mode, x_value, .. }
        | A::CastSpellMultikicked { target, additional_targets, mode, x_value, .. }
        | A::CastSpellReplicate { target, additional_targets, mode, x_value, .. }
        | A::CastSpellConspire { target, additional_targets, mode, x_value, .. } => {
            Some((target, additional_targets, Some(mode), x_value))
        }
        A::CastSpellSpree { target, additional_targets, x_value, .. } => Some((target, additional_targets, None, x_value)),
        _ => None,
    }
}

/// `whole` with what the questions so far added to the cast inside it.
fn graft(mut whole: GameAction, mut inner: GameAction) -> GameAction {
    // Asked of the whole cast (`next_target.rs`), which carries the answer.
    if std::mem::discriminant(&whole) == std::mem::discriminant(&inner) && wrapper(&mut inner).is_some() {
        return inner;
    }
    if let GameAction::CastSpell { target, additional_targets, mode, x_value, .. }
    | GameAction::CastSpellKicked { target, additional_targets, mode, x_value, .. } = inner
        && let Some((t, more, m, x)) = wrapper(&mut whole)
    {
        (*t, *more, *x) = (target, additional_targets, x_value);
        if let Some(m) = m {
            *m = mode;
        }
    }
    whole
}

impl GameState {
    fn replay_asked(&self) -> bool {
        self.pending_decision.as_ref().is_some_and(|p| p.resume.is_action_replay()) && !self.rehearsed_pending()
    }

    /// Back to `before`, but for the question.
    fn undo_but_ask(&mut self, mut before: GameState) {
        let ask = self.pending_decision.take();
        std::mem::swap(&mut before.decider, &mut self.decider);
        *self = before;
        self.pending_decision = ask;
    }

    fn note_replay(&mut self, whole: Option<GameAction>, picks: Picks) {
        let posed = self.pending_decision.as_ref().map(|p| format!("{:?}", p.decision)).unwrap_or_default();
        self.scratch.replay = Some(Box::new(Replay { posed, whole, picks }));
    }

    /// `action` just ran from `before`: a wrapped cast that stopped to ask is undone.
    /// Refused if it asks for a target of a cast that can't be paid for (CR 601.2f).
    pub(crate) fn hold_wrapped_cast(&mut self, before: GameState, mut action: GameAction) -> Result<(), GameError> {
        if !self.replay_asked() || wrapper(&mut action).is_none() {
            return Ok(());
        }
        self.undo_but_ask(before);
        let per_kick = matches!(action, GameAction::CastSpellMultikicked { card_id, .. }
            if self.find_card_anywhere(card_id).is_some_and(|c| c.definition.effect.targets_one_plus_kicks()));
        self.note_replay(Some(action), Picks::default());
        let mut probe = self.clone();
        for p in probe.players.iter_mut().filter(|p| p.manual_mana) {
            p.let_the_engine_pay();
        }
        // One answer: its replay is held here in turn, and settles the next.
        // Nor of one with fewer targets than its kicks want (Comet Storm).
        let refused = match probe.settle_target_ask() {
            Err(e @ GameError::Mana(_)) => Some(e),
            Err(e @ GameError::InvalidTarget) if per_kick => Some(e),
            _ => None,
        };
        if let Some(e) = refused {
            self.pending_decision = None;
            self.scratch.replay = None;
            return Err(e);
        }
        Ok(())
    }

    /// `asked` is being answered: the answers before it are back in place, or gone
    /// if the player backs out.
    pub(super) fn resume_replay(&mut self, asked: &PendingDecision, cancelled: bool) {
        let Some(r) = self.scratch.replay.take() else { return };
        if !cancelled && asked.resume.is_action_replay() && r.posed == format!("{:?}", asked.decision) {
            r.picks.clone().restore(self);
            self.scratch.replay = Some(r);
        }
    }

    /// The question just answered was about the whole action, not the cast inside it: its own replay
    /// carries the answer, and the one kept here from before it was asked would undo it.
    pub(super) fn replay_is_whole(&mut self) {
        if let Some(r) = self.scratch.replay.as_mut() {
            r.whole = None;
        }
    }

    /// Run the action a question replays, on every answer so far. A refused one
    /// leaves none behind.
    pub(super) fn replay_action(&mut self, action: GameAction) -> Result<Vec<GameEvent>, GameError> {
        let whole = if self.scratch.replay.is_some() { self.scratch.replay.take().and_then(|r| r.whole) } else { None };
        let picks = Picks::of(self);
        let (action, before) = match whole {
            Some(w) => (graft(w, action), Some(self.clone())),
            None => (action, None),
        };
        let again = before.is_some().then(|| action.clone());
        let r = self.perform_action(action);
        if r.is_ok() && self.replay_asked() {
            if let Some(before) = before {
                self.undo_but_ask(before);
            }
            self.note_replay(again, picks);
        }
        Picks::clear(self);
        r
    }
}
