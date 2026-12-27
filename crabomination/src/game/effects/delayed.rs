//! Adapter between effect-tree delayed triggers and game-state delayed kinds.

use crate::effect::DelayedTriggerKind;
use crate::game::DelayedKind;

/// Translate an `Effect`-side `DelayedTriggerKind` to its game-state mirror
/// `DelayedKind`. Centralized so adding a new delayed-trigger kind requires
/// only this one pattern match update. `target_player` / `turn` feed the
/// player-scoped kinds and `target_card` the permanent-scoped one; a
/// `TargetsNextEndStep` with no resolved player falls back to the next end
/// step on any turn.
pub(crate) fn delayed_kind_from_effect(
    k: DelayedTriggerKind,
    target_player: Option<usize>,
    target_card: Option<crate::card::CardId>,
    source: crate::card::CardId,
    controller: usize,
    turn: u32,
) -> DelayedKind {
    match k {
        DelayedTriggerKind::WhenSourceLeavesOrUntaps => DelayedKind::WhenCardLeavesOrUntaps(source),
        DelayedTriggerKind::WhenYouLoseSource => DelayedKind::WhenPlayerLosesSource { card: source, player: controller },
        // No permanent to watch: nothing can be lost, so it never fires.
        DelayedTriggerKind::WhenYouLoseControlOfTarget => {
            DelayedKind::WhenPlayerLosesControlOf { card: target_card.unwrap_or(crate::card::CardId(0)), player: controller }
        }
        DelayedTriggerKind::WhenYouCastTargetThisTurn => {
            DelayedKind::WhenPlayerCastsCard { card: target_card.unwrap_or(crate::card::CardId(0)), player: controller }
        }
        // One watcher per opponent; the registrar names each in `target_player`.
        DelayedTriggerKind::EachOpponentsFirstSpell => {
            DelayedKind::PlayersNextSpell { player: target_player.unwrap_or(controller) }
        }
        // `after_turn` one back lets this turn's end step count when it is
        // the controller's and hasn't begun yet.
        DelayedTriggerKind::YourNextEndStep => {
            DelayedKind::PlayersNextEndStep { player: controller, after_turn: turn.saturating_sub(1) }
        }
        DelayedTriggerKind::YourNextTurnsEndStep => DelayedKind::PlayersNextEndStep { player: controller, after_turn: turn },
        DelayedTriggerKind::YourNextUpkeep => DelayedKind::YourNextUpkeep,
        DelayedTriggerKind::NextUpkeep => DelayedKind::NextUpkeep { after_turn: turn },
        DelayedTriggerKind::NextEndStep => DelayedKind::NextEndStep,
        DelayedTriggerKind::OpponentPermanentDamagesYouThisTurn => DelayedKind::OpponentPermanentDamagesYouThisTurn(Vec::new()),
        DelayedTriggerKind::OfferedThisTurn => DelayedKind::OfferedThisTurn,
        DelayedTriggerKind::NextCleanupStep => DelayedKind::NextCleanupStep,
        // The one-shot attack watcher, kept past its firing (`delayed_fires_once`).
        DelayedTriggerKind::EachAttackThisTurn => DelayedKind::YourNextAttackThisTurn,
        DelayedTriggerKind::YourNextMainPhase => DelayedKind::YourNextMainPhase,
        DelayedTriggerKind::YourNextMainPhaseAny | DelayedTriggerKind::NextMainPhaseThisTurn => {
            DelayedKind::YourNextMainPhaseAny
        }
        DelayedTriggerKind::EndOfCombat => DelayedKind::EndOfCombat,
        DelayedTriggerKind::NextCombat | DelayedTriggerKind::NextCombatThisTurn => DelayedKind::NextCombat,
        DelayedTriggerKind::YourNextDeclareAttackersStep => {
            DelayedKind::PlayersNextDeclareAttackers { player: controller, after_turn: turn.saturating_sub(1) }
        }
        DelayedTriggerKind::YourNextTurnsDeclareAttackersStep => {
            DelayedKind::PlayersNextDeclareAttackers { player: controller, after_turn: turn }
        }
        DelayedTriggerKind::CreatureAttacksYouUntilYourNextTurn => {
            DelayedKind::CreatureAttacksYouUntilYourNextTurn(Default::default())
        }
        DelayedTriggerKind::OpponentCreatureAttacksUntilYourNextTurn => {
            DelayedKind::OpponentCreatureAttacksUntilYourNextTurn
        }
        DelayedTriggerKind::TargetsNextEndStep => match target_player {
            Some(player) => DelayedKind::PlayersNextEndStep { player, after_turn: turn },
            None => DelayedKind::NextEndStep,
        },
        DelayedTriggerKind::TargetsNextUpkeep => match target_player {
            Some(player) => DelayedKind::PlayersNextUpkeep { player, after_turn: turn },
            None => DelayedKind::NextUpkeep { after_turn: turn },
        },
        DelayedTriggerKind::TargetsNextDrawStep => match target_player {
            Some(player) => DelayedKind::PlayersNextDrawStep { player, after_turn: turn - 1 },
            None => DelayedKind::NextEndStep,
        },
    }
}

/// The `expires_after_turn` a delayed kind carries: a stated "this turn"
/// duration (CR 603.7b) lapses at this turn's cleanup, fired or not. Every
/// other kind runs on its own clock.
pub(crate) fn delayed_expiry(k: DelayedTriggerKind, turn: u32) -> Option<u32> {
    matches!(
        k,
        // "At [this turn's next] end of combat" (Gaze of the Gorgon).
        DelayedTriggerKind::EndOfCombat
            | DelayedTriggerKind::NextMainPhaseThisTurn
            | DelayedTriggerKind::NextCombatThisTurn
            | DelayedTriggerKind::WhenYouCastTargetThisTurn
    )
        .then_some(turn)
}

/// Whether a delayed kind is consumed by its first firing; "whenever … this
/// turn" kinds repeat until cleanup sweeps them.
pub(crate) fn delayed_fires_once(k: DelayedTriggerKind) -> bool {
    !matches!(k, DelayedTriggerKind::EachAttackThisTurn)
}

impl crate::game::GameState {
    /// CR 400.7 — `body`, a delayed trigger sourced at the permanent `id`, runs
    /// only on the object on the battlefield now: one that died, or left and
    /// came back (a blink, persist), is a new object. Bound to its entry stamp;
    /// the entry dispatch carries a push-time stamp to the dispatched one.
    pub(crate) fn only_while_same_object(&self, id: crate::card::CardId, body: crate::effect::Effect) -> crate::effect::Effect {
        use crate::effect::{Effect, Predicate, UNBOUND_OBJECT_STAMP};
        let battlefield_timestamp = match self.battlefield_find(id).map(|c| c.battlefield_timestamp) {
            Some(0) => UNBOUND_OBJECT_STAMP,
            Some(ts) => ts,
            // Gone already: nothing on the battlefield is this object.
            None => return Effect::Noop,
        };
        Effect::If {
            cond: Predicate::SourceIsSameObjectOnBattlefield { battlefield_timestamp },
            then: Box::new(body),
            else_: Box::new(Effect::Noop),
        }
    }
}

impl crate::game::GameState {
    /// [`Self::only_while_same_object`] for a delayed body naming the permanent
    /// `id` through its `target` slot rather than as its source.
    pub(crate) fn only_while_captured_object(&self, id: crate::card::CardId, body: crate::effect::Effect) -> crate::effect::Effect {
        use crate::effect::{Effect, Predicate, UNBOUND_OBJECT_STAMP};
        let battlefield_timestamp = match self.battlefield_find(id).map(|c| c.battlefield_timestamp) {
            Some(0) => UNBOUND_OBJECT_STAMP,
            Some(ts) => ts,
            None => return Effect::Noop,
        };
        Effect::If {
            cond: Predicate::TargetIsCapturedObject { battlefield_timestamp },
            then: Box::new(taken_from_battlefield(body)),
            else_: Box::new(Effect::Noop),
        }
    }
}

/// CR 400.7 — "return / exile that creature" said of one on the battlefield leaves alone the card it is in a graveyard
/// (Alora brought back a creature that had died); the entry stamp a card keeps there doesn't tell the two apart.
fn taken_from_battlefield(body: crate::effect::Effect) -> crate::effect::Effect {
    use crate::effect::{Effect, Predicate, Selector};
    match body {
        Effect::Seq(steps) => Effect::Seq(steps.into_iter().map(taken_from_battlefield).collect()),
        Effect::WithX { x, body } => Effect::WithX { x, body: Box::new(taken_from_battlefield(*body)) },
        Effect::BindScratch { scratch, body } => {
            Effect::BindScratch { scratch, body: Box::new(taken_from_battlefield(*body)) }
        }
        Effect::Move { .. } | Effect::Exile { .. } if object_bound_body(&body) == Some(false) => Effect::If {
            cond: Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: crate::card::SelectionRequirement::OnBattlefield,
            },
            then: Box::new(body),
            else_: Box::new(Effect::Noop),
        },
        other => other,
    }
}

/// The object a plain delayed body takes off the battlefield — `Some(true)`
/// the source, `Some(false)` slot 0 — when it names one (sacrifice, destroy,
/// exile or move it elsewhere; "if it's still on the battlefield" included).
pub(crate) fn object_bound_body(body: &crate::effect::Effect) -> Option<bool> {
    use crate::card::SelectionRequirement as R;
    use crate::effect::{Effect, Selector, ZoneDest};
    let what = match body {
        Effect::Move { to: ZoneDest::Battlefield { .. }, .. } => return None,
        Effect::Move { what, .. }
        | Effect::Exile { what }
        | Effect::Destroy { what }
        | Effect::SacrificePermanent { what }
        | Effect::SacrificeSelected { what } => what,
        _ => return None,
    };
    let what = match what {
        Selector::MatchingAmong { inner, filter: R::OnBattlefield } => &**inner,
        other => other,
    };
    match what {
        Selector::This => Some(true),
        Selector::Target(0) => Some(false),
        _ => None,
    }
}

impl crate::game::GameState {
    /// CR 400.7 — a delayed `body` whose steps take the source or slot 0 (`slot0`,
    /// the target as captured) off the battlefield does so to that object alone: a
    /// blinked one is new (Thawing Glaciers, Junkyo Bell, Goblin Sappers).
    pub(crate) fn bind_delayed_objects(
        &self,
        body: &crate::effect::Effect,
        source: crate::card::CardId,
        slot0: Option<&crate::game::types::Target>,
    ) -> crate::effect::Effect {
        use crate::effect::Effect;
        use crate::game::types::Target;
        if let Effect::Seq(steps) = body {
            return Effect::Seq(steps.iter().map(|s| self.bind_delayed_objects(s, source, slot0)).collect());
        }
        if let Effect::If { cond, then, else_ } = body {
            let bind = |e: &Effect| Box::new(self.bind_delayed_objects(e, source, slot0));
            return Effect::If { cond: cond.clone(), then: bind(then), else_: bind(else_) };
        }
        if let Effect::ExileAndReturnSelfWithSaddler { .. } = body {
            let riders = self.battlefield_find(source).map(|c| c.saddled_by.clone()).unwrap_or_default();
            return Effect::ExileAndReturnSelfWithSaddler { riders };
        }
        match (object_bound_body(body), slot0) {
            (Some(true), _) if self.battlefield_find(source).is_some() => self.only_while_same_object(source, body.clone()),
            (Some(false), Some(Target::Permanent(id))) if self.battlefield_find(*id).is_some() => {
                self.only_while_captured_object(*id, body.clone())
            }
            _ => body.clone(),
        }
    }
}

/// A plain delayed body that takes "it" (the token just made) off the
/// battlefield — sacrifice, exile or move `LastCreatedToken` (Kiki-Jiki).
pub(crate) fn names_last_created_token(body: &crate::effect::Effect) -> bool {
    use crate::effect::{Effect, Selector};
    matches!(
        body,
        Effect::Move { what: Selector::LastCreatedToken, .. }
            | Effect::Exile { what: Selector::LastCreatedToken }
            | Effect::SacrificeSelected { what: Selector::LastCreatedToken }
            | Effect::SacrificePermanent { what: Selector::LastCreatedToken }
    )
}

impl crate::game::GameState {
    /// CR 400.7 — a "when this / that creature dies this turn" watch on the
    /// permanent `id` as the object it is now (a blinked one is new), lapsing at
    /// this turn's cleanup. `None` when `id` isn't on the battlefield.
    pub(crate) fn dies_this_turn_watch(&self, id: crate::card::CardId) -> Option<crate::game::types::DelayedKind> {
        let ts = match self.battlefield_find(id)?.battlefield_timestamp {
            0 => crate::effect::UNBOUND_OBJECT_STAMP,
            ts => ts,
        };
        Some(crate::game::types::DelayedKind::WhenObjectDies(id, ts, None))
    }
}
