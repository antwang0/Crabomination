//! CR 608.2c — "destroy / exile / return any number of target …" is one
//! instruction: what it names goes at once, so each hears the others go and
//! "one or more" hears them together. An `Effect::ApplyToTargets` whose body
//! only moves its target runs as one move of them all.

use super::EffectContext;
use crate::card::{CardId, SelectionRequirement};
use crate::effect::{Effect, PlayerRef, Predicate, Selector, UNBOUND_OBJECT_STAMP, Value, ZoneDest};
use crate::game::types::{DelayedKind, DelayedTrigger, GameEvent, Target};
use crate::game::{GameError, GameState};

/// Does `effect` set up a delayed trigger for each of several objects?
pub(super) fn delays_for_each(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::SacrificeAtNextEndStep { .. }
            | Effect::DestroyAtNextEndStep { .. }
            | Effect::ExileAtNextEndStep { .. }
            | Effect::ReturnToOwnersHandAtNextEndStep { .. }
            | Effect::ExileLastCreatedTokensAtNextEndStep
            | Effect::ExileLastCreatedTokensAtNextCleanup
            | Effect::SacrificeLastCreatedTokensAtNextEndStep
            | Effect::SacrificeAtNextUpkeep { .. }
            | Effect::ExileAtYourNextUpkeep { .. }
            | Effect::CreateTokenAttacking { .. }
            | Effect::CreateTokenCopiesHasteSac { .. }
            | Effect::PutFromHandOntoBattlefield { .. }
            | Effect::EncoreTokens
    )
}

fn is_slot_0(s: &Selector) -> bool {
    matches!(s, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. })
}

/// `who`, as asked of each of several cards.
fn of_each(who: &PlayerRef) -> Option<PlayerRef> {
    match who {
        PlayerRef::You | PlayerRef::OwnerOfMoved => Some(who.clone()),
        PlayerRef::OwnerOf(s) if is_slot_0(s) || matches!(**s, Selector::LastMoved) => Some(PlayerRef::OwnerOfMoved),
        _ => None,
    }
}

/// `body`, written for target 0, done to all of `targets` at once; `None` if it does more than move it, or somewhere that has an order.
pub(super) fn over_all<'a>(body: &Effect, targets: impl Iterator<Item = &'a Target>) -> Option<Effect> {
    let (Effect::Destroy { what }
    | Effect::DestroyNoRegen { what }
    | Effect::Exile { what }
    | Effect::SacrificePermanent { what }
    | Effect::ExileReturnToOwnerNextEndStep { what, .. }
    | Effect::ExileReturnAtYourNextUpkeep { what }
    | Effect::ExileUntilSourceLeaves { what, .. }
    | Effect::ExileWithSource { what }
    | Effect::ExileLinked { what }
    | Effect::Airbend { what }
    | Effect::PhaseOut { what, .. }
    | Effect::Move { what, .. }) = body
    else {
        return None;
    };
    if !is_slot_0(what) {
        return None;
    }
    let to = match body {
        Effect::Move { to, .. } => Some(match to {
            ZoneDest::Hand(who) => ZoneDest::Hand(of_each(who)?),
            ZoneDest::Battlefield { controller, tapped } => ZoneDest::Battlefield { controller: of_each(controller)?, tapped: *tapped },
            ZoneDest::Exile | ZoneDest::ExileWithSourceStamp | ZoneDest::Graveyard => to.clone(),
            _ => return None,
        }),
        _ => None,
    };
    let ids = targets.map(|t| if let Target::Permanent(id) = t { Some(*id) } else { None }).collect::<Option<Vec<_>>>()?;
    let what = Selector::ExactObjects(ids);
    Some(match body {
        Effect::Destroy { .. } => Effect::Destroy { what },
        Effect::DestroyNoRegen { .. } => Effect::DestroyNoRegen { what },
        Effect::Exile { .. } => Effect::Exile { what },
        Effect::SacrificePermanent { .. } => Effect::SacrificePermanent { what },
        Effect::ExileReturnToOwnerNextEndStep { tapped, .. } => Effect::ExileReturnToOwnerNextEndStep { what, tapped: *tapped },
        Effect::ExileReturnAtYourNextUpkeep { .. } => Effect::ExileReturnAtYourNextUpkeep { what },
        Effect::ExileUntilSourceLeaves { return_to, .. } => Effect::ExileUntilSourceLeaves { what, return_to: *return_to },
        Effect::ExileWithSource { .. } => Effect::ExileWithSource { what },
        Effect::ExileLinked { .. } => Effect::ExileLinked { what },
        Effect::Airbend { .. } => Effect::Airbend { what },
        Effect::PhaseOut { until_source_leaves, .. } => Effect::PhaseOut { what, until_source_leaves: *until_source_leaves },
        _ => Effect::Move { what, to: to? },
    })
}

/// CR 101.4 — "each player sacrifices a creature of their choice" asked seat by
/// seat, and "each player who can't discards a card" (Plaguecrafter), as the one
/// sacrifice of them all. `seat` is how `body` names the player it is at.
pub(super) fn each_sacrifices(who: &PlayerRef, body: &Effect, seat: &Selector) -> Option<Effect> {
    // A filter or a count that reads its own player is asked seat by seat.
    let plain = |f: &SelectionRequirement| {
        let f = format!("{f:?}");
        !["ControlledBy", "OwnedBy", "Triggerer", "Source"].iter().any(|own| f.contains(own))
    };
    let all = |e: &Effect| match e {
        Effect::Sacrifice { who: w, count: count @ Value::Const(_), filter } if w == seat && plain(filter) => {
            Some(Effect::Sacrifice { who: Selector::Player(who.clone()), count: count.clone(), filter: filter.clone() })
        }
        _ => None,
    };
    if !matches!(who, PlayerRef::EachPlayer | PlayerRef::EachOpponent | PlayerRef::EachOtherPlayer) {
        return None;
    }
    match body {
        Effect::If { cond: Predicate::CanSacrifice { who: w, .. }, then, else_ } => {
            let missed = Effect::If {
                cond: Predicate::PlayerSacrificedThisResolution(w.clone()),
                then: Box::new(Effect::Noop),
                else_: else_.clone(),
            };
            let rest = match seat {
                Selector::You => Effect::EachPlayerDoes { who: who.clone(), body: Box::new(missed) },
                _ => Effect::ForEach { selector: Selector::Player(who.clone()), body: Box::new(missed) },
            };
            Some(Effect::Seq(vec![all(then)?, rest]))
        }
        e => all(e),
    }
}

/// "Return up to three target creature cards to the battlefield. Put a +1/+1
/// counter on each of them": the move of them all, then the rest, of them all or
/// of each target.
pub(super) fn move_then<'a>(body: &Effect, targets: impl Iterator<Item = &'a Target>) -> Option<(Effect, Effect)> {
    let Effect::Seq(steps) = body else { return None };
    let (first @ (Effect::Destroy { .. } | Effect::DestroyNoRegen { .. } | Effect::Exile { .. } | Effect::ExileWithSource { .. }
    | Effect::ExileLinked { .. } | Effect::ExileUntilSourceLeaves { .. } | Effect::Move { .. }), rest) = steps.split_first()? else {
        return None;
    };
    let first = over_all(first, targets)?;
    let whole = Effect::seq(rest.to_vec());
    let then = if rest.iter().all(of_them_all) {
        whole
    } else if format!("{whole:?}").contains("LastMoved") {
        return None;
    } else {
        Effect::ApplyToTargets { min_targets: 0, max_targets: u8::MAX, filter: SelectionRequirement::Any, effect: Box::new(whole) }
    };
    Some((first, then))
}

/// A step that names what the one before it moved: as good said once of them all.
fn of_them_all(step: &Effect) -> bool {
    match step {
        Effect::SacrificeAtNextEndStep { what }
        | Effect::ExileAtNextEndStep { what }
        | Effect::GrantMayPlay { what, .. }
        | Effect::GrantKeyword { what, .. }
        | Effect::BecomeCreature { what, .. } => matches!(what, Selector::LastMoved),
        Effect::If { cond: Predicate::ValueAtLeast(..), then, else_ } => of_them_all(then) && matches!(**else_, Effect::Noop),
        _ => false,
    }
}

impl GameState {
    /// CR 603.7 — "[verb] them at the beginning of the next end step" is one
    /// delayed trigger: the ones an instruction set up since `before`, one an
    /// object, joined. In Commander games: a duel's nets saw one each.
    pub(super) fn join_delayed(&mut self, before: usize, ctx: &EffectContext) {
        if self.delayed_triggers.len() < before + 2 || !self.commander_game() {
            return;
        }
        let parts: Option<Vec<_>> = self.delayed_triggers[before..].iter().map(|d| self.of_one_object(d)).collect();
        let Some(parts) = parts else { return };
        let first = &self.delayed_triggers[before];
        let alike = |d: &DelayedTrigger| d.kind == first.kind && d.controller == first.controller && d.fires_once;
        if !self.delayed_triggers[before..].iter().all(alike) || parts.iter().any(|p| p.2 != parts[0].2) {
            return;
        }
        let one = DelayedTrigger {
            source: ctx.source.unwrap_or(first.source),
            effect: Effect::ToThoseStillThere {
                objects: parts.iter().map(|p| (p.0, p.1)).collect(),
                body: Box::new(parts[0].2.clone()),
            },
            target: None,
            bound_token: None,
            bound_subject: None,
            ..first.clone()
        };
        self.delayed_triggers.truncate(before);
        self.delayed_triggers.push(one);
    }

    /// A delayed trigger that only moves its source: that object, its entry
    /// stamp, and the move, written for target 0.
    fn of_one_object(&self, d: &DelayedTrigger) -> Option<(CardId, u64, Effect)> {
        let (stamp, body) = match &d.effect {
            Effect::If { cond: Predicate::SourceIsSameObjectOnBattlefield { battlefield_timestamp }, then, .. } => {
                (Some(*battlefield_timestamp), &**then)
            }
            e => (None, e),
        };
        let what = Selector::Target(0);
        let body = match body {
            Effect::SacrificeSource | Effect::SacrificePermanent { what: Selector::This } => Effect::SacrificePermanent { what },
            Effect::ExileSource | Effect::Exile { what: Selector::This } => Effect::Exile { what },
            Effect::Destroy { what: Selector::This } => Effect::Destroy { what },
            Effect::Move { what: Selector::This, to } => Effect::Move { what, to: to.clone() },
            _ => return None,
        };
        let stamp = match stamp {
            Some(ts) => ts,
            None => self.battlefield_find(d.source)?.battlefield_timestamp,
        };
        Some((d.source, if stamp == 0 { UNBOUND_OBJECT_STAMP } else { stamp }, body))
    }

    /// "Return those cards to the battlefield under their owners' control at
    /// `kind`": one delayed trigger, for each still in exile then.
    pub(super) fn delay_return_from_exile(&mut self, ids: Vec<CardId>, tapped: bool, kind: DelayedKind, ctx: &EffectContext) {
        let what = Selector::MatchingAmong {
            inner: std::sync::Arc::new(Selector::ExactObjects(ids)),
            filter: SelectionRequirement::InExile,
        };
        self.delayed_triggers.push(DelayedTrigger {
            controller: ctx.controller,
            source: ctx.source.unwrap_or(CardId(0)),
            kind,
            effect: Effect::Move { what, to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped } },
            target: None,
            bound_token: None,
            bound_subject: None,
            fires_once: true,
            expires_after_turn: None,
        });
    }

    pub(super) fn to_those_still_there(
        &mut self,
        objects: &[(CardId, u64)],
        body: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let there: Vec<Target> = objects
            .iter()
            .filter(|(id, ts)| self.battlefield_find(*id).is_some_and(|c| c.battlefield_timestamp == *ts))
            .map(|(id, _)| Target::Permanent(*id))
            .collect();
        match over_all(body, there.iter()) {
            Some(all) if !there.is_empty() => self.run_effect(&all, ctx, events),
            _ => Ok(()),
        }
    }
}
