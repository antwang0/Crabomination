//! CR 603.10a — "leaves-the-battlefield abilities" look back in time. When
//! creatures die at the same time (a Wrath, one state-based sweep), each
//! dying creature's "whenever another creature [you control] dies" trigger
//! sees every other creature that died with it — Midnight Reaper and a Bear
//! under Wrath of God draw two; a noncreature listener destroyed with them
//! looks back too (Bastion of Remembrance). The dispatch walk can't see these
//! (they're in the graveyard), so this pass fires them from the death
//! snapshots. Deaths from a later resolution step (after a
//! `GameEvent::DeathStepEnded`) happened after the listener left. Exiles of
//! several permanents by one effect get the same look-back for leaves
//! listeners (`co_exiled_listener_candidates`).

use super::GameState;
use super::types::{GameEvent, TriggerCandidate};
use crate::card::CardId;
use crate::effect::{EventKind, EventScope};
use crate::game::effects::{EffectContext, events};

impl GameState {
    /// One candidate per (dying observer, other permanent that died in the
    /// same batch) its printed death trigger matches. Empty unless two or
    /// more permanents died in `events`.
    pub(crate) fn simultaneous_death_observer_candidates(
        &self,
        events: &[GameEvent],
        dies_suppressed: bool,
        once_spent: &mut Vec<(CardId, usize)>,
    ) -> Vec<TriggerCandidate> {
        let mut out: Vec<TriggerCandidate> = Vec::new();
        if dies_suppressed {
            return out;
        }
        // `PermanentDied` is synthesized for every death (a noncreature emits
        // no `CreatureDied`), so it names the noncreature observers.
        let mut died: Vec<CardId> = Vec::new();
        for ev in events {
            if let GameEvent::CreatureDied { card_id } | GameEvent::PermanentDied { card_id, .. } = ev
                && !died.contains(card_id)
                && !self.death_was_replaced(*card_id)
            {
                died.push(*card_id);
            }
        }
        if died.len() < 2 {
            return out;
        }
        // CR 608.2c — the resolution step each creature died in; a death in a
        // later step than the observer's happened after it left.
        let step_of = |id: CardId| -> Option<usize> {
            let mut step = 0usize;
            for ev in events {
                match ev {
                    GameEvent::DeathStepEnded => step += 1,
                    GameEvent::CreatureDied { card_id } if *card_id == id => return Some(step),
                    _ => {}
                }
            }
            None
        };
        let stepped = events.iter().any(|e| matches!(e, GameEvent::DeathStepEnded));
        for &observer in &died {
            // Only a creature that is gone: one still on the battlefield
            // (returned by a replacement) is found by the battlefield walk.
            if self.battlefield_find(observer).is_some() {
                continue;
            }
            let Some(snap) = self.died_card_snapshots.get(&observer) else { continue };
            let observer_step = if stepped { step_of(observer) } else { None };
            // An attachment whose host died went to the graveyard after it,
            // by a later sweep (CR 704.5m/n): it didn't die with the host.
            if snap.attached_to.is_some_and(|h| h != observer && died.contains(&h)) {
                continue;
            }
            for (idx, ta) in snap.definition.triggered_abilities.iter().enumerate() {
                // Battlefield abilities only: a graveyard-functioning trigger
                // (Nether Traitor) wasn't in the graveyard when the others
                // died, and a command-zone one isn't a permanent's.
                if !matches!(
                    ta.event.kind,
                    EventKind::CreatureDied | EventKind::CreatureOrArtifactDied | EventKind::PermanentDied
                ) || ta.event.zone.command_zone_only()
                    || matches!(
                        ta.event.scope,
                        EventScope::SelfSource
                            | EventScope::EnchantedBySource
                            | EventScope::FromYourGraveyard
                            | EventScope::FromYourGraveyardAnyPlayer
                    )
                {
                    continue;
                }
                // CR 603.3d — a once-each-turn fire already spent this turn.
                let once_key = (observer, idx);
                if ta.event.once_per_turn && self.triggered_once_per_turn_used.contains(&once_key) {
                    continue;
                }
                let fanout = events::event_kind_fans_out(&ta.event.kind)
                    && !ta.event.once_per_turn
                    && !ta.event.once_per_batch;
                for ev in events {
                    let (GameEvent::CreatureDied { card_id } | GameEvent::PermanentDied { card_id, .. }) = ev else {
                        continue;
                    };
                    // Its own death is the self-death funnel's.
                    if *card_id == observer || !died.contains(card_id) {
                        continue;
                    }
                    if let (Some(o), Some(d)) = (observer_step, step_of(*card_id))
                        && d > o
                    {
                        continue;
                    }
                    if !events::event_matches_spec(self, ev, &ta.event, snap) {
                        continue;
                    }
                    let subject = events::event_subject(ev, &ta.event.kind);
                    let event_amount = self.event_amount_for(ev);
                    if let Some(filter) = &ta.event.filter {
                        let ctx = EffectContext::for_intervening_filter(snap.controller, observer, subject, event_amount);
                        if !self.evaluate_predicate(filter, &ctx) {
                            continue;
                        }
                    }
                    out.push(TriggerCandidate {
                        source: observer,
                        effect: ta.effect.clone(),
                        controller: snap.controller,
                        filter: ta.event.filter.clone(),
                        subject,
                        event_amount,
                        triggered_by_leave: crate::game::leave_subject(ev),
                        triggered_by_etb: false,
                        triggered_by_death: true,
                        triggered_by_attack: false,
                        triggered_by_land_entry: false,
                        triggered_by_face_up: false,
                        triggered_by_draw: false,
                        lifegain_player: None,
                        damaged_creature_controller: None,
                        from_mana_ability: false,
                        actor: events::event_actor(self, ev),
                    });
                    if ta.event.once_per_turn {
                        once_spent.push(once_key);
                    }
                    if !fanout {
                        break;
                    }
                }
            }
        }
        out
    }
}

/// What `open_exile_batch` hands `close_exile_batch`: `Some(outer)` when it opened one.
pub(crate) type ExileBatchToken = Option<Option<Vec<crate::card::CardInstance>>>;

impl GameState {
    /// CR 603.10a — permanents one effect exiles leave together: opens
    /// `ResolutionScratch::exile_batch` when two or more of `ids` are on the
    /// battlefield. Every per-object exile loop brackets itself with this and
    /// [`close_exile_batch`](Self::close_exile_batch).
    pub(crate) fn open_exile_batch(&mut self, ids: impl IntoIterator<Item = CardId>) -> ExileBatchToken {
        let n = ids.into_iter().filter(|id| self.battlefield_find(*id).is_some()).take(2).count();
        (n > 1).then(|| self.scratch.exile_batch.replace(Vec::new()))
    }

    pub(crate) fn close_exile_batch(&mut self, token: ExileBatchToken) {
        if let Some(outer) = token {
            self.scratch.exile_batch = outer;
        }
    }
}

impl GameState {
    /// CR 603.10a — a leaves-the-battlefield listener an `Effect::Exile` of
    /// several permanents already exiled (`ResolutionScratch::exile_batch`) sees the later ones in
    /// the same exile leave: one candidate per (listener, departure in `events`).
    pub(crate) fn co_exiled_listener_candidates(
        &self,
        events: &[GameEvent],
        once_spent: &mut Vec<(CardId, usize)>,
    ) -> Vec<TriggerCandidate> {
        let mut out: Vec<TriggerCandidate> = Vec::new();
        let Some(batch) = self.scratch.exile_batch.as_ref() else { return out };
        for snap in batch {
            let listener = snap.id;
            if self.battlefield_find(listener).is_some() {
                continue;
            }
            for (idx, ta) in snap.definition.triggered_abilities.iter().enumerate() {
                if !matches!(
                    ta.event.kind,
                    EventKind::PermanentLeavesBattlefield | EventKind::CreatureLeavesBattlefieldNotDying
                ) || ta.event.zone.command_zone_only()
                    || matches!(ta.event.scope, EventScope::SelfSource | EventScope::EnchantedBySource)
                {
                    continue;
                }
                let once_key = (listener, idx);
                if ta.event.once_per_turn
                    && (self.triggered_once_per_turn_used.contains(&once_key) || once_spent.contains(&once_key))
                {
                    continue;
                }
                for ev in events {
                    let (GameEvent::PermanentLeftBattlefield { card_id, .. }
                    | GameEvent::CreatureLeftWithoutDying { card_id, .. }) = ev
                    else {
                        continue;
                    };
                    if *card_id == listener || !events::event_matches_spec(self, ev, &ta.event, snap) {
                        continue;
                    }
                    let subject = events::event_subject(ev, &ta.event.kind);
                    let event_amount = self.event_amount_for(ev);
                    if let Some(filter) = &ta.event.filter {
                        let ctx = EffectContext::for_intervening_filter(snap.controller, listener, subject, event_amount);
                        if !self.evaluate_predicate(filter, &ctx) {
                            continue;
                        }
                    }
                    out.push(TriggerCandidate {
                        source: listener,
                        effect: ta.effect.clone(),
                        controller: snap.controller,
                        filter: ta.event.filter.clone(),
                        subject,
                        event_amount,
                        triggered_by_leave: crate::game::leave_subject(ev),
                        triggered_by_etb: false,
                        triggered_by_death: false,
                        triggered_by_attack: false,
                        triggered_by_land_entry: false,
                        triggered_by_face_up: false,
                        triggered_by_draw: false,
                        lifegain_player: None,
                        damaged_creature_controller: None,
                        from_mana_ability: false,
                        actor: events::event_actor(self, ev),
                    });
                    if ta.event.once_per_turn {
                        once_spent.push(once_key);
                    }
                    break;
                }
            }
        }
        out
    }
}

/// The card a leaves-the-battlefield event (death, bounce, exile, …) moves.
fn leave_departure(ev: &GameEvent) -> Option<CardId> {
    match *ev {
        GameEvent::CreatureDied { card_id }
        | GameEvent::PermanentDied { card_id, .. }
        | GameEvent::PermanentLeftBattlefield { card_id, .. }
        | GameEvent::CreatureLeftWithoutDying { card_id, .. } => Some(card_id),
        _ => None,
    }
}

impl GameState {
    /// CR 603.10a — a "whenever [another] permanent leaves the battlefield"
    /// listener that left in the same resolution step as others (Evacuation,
    /// Wrath of God) looks back and sees them leave: one candidate per
    /// (departed listener, other departure of its step). The walk can't (it's
    /// gone); the listener's own leave is the self funnel's. Exiles dispatched
    /// per object are `co_exiled_listener_candidates`'.
    pub(crate) fn co_departed_listener_candidates(
        &self,
        events: &[GameEvent],
        once_spent: &mut Vec<(CardId, usize)>,
    ) -> Vec<TriggerCandidate> {
        let mut out: Vec<TriggerCandidate> = Vec::new();
        let mut departures = events.iter().filter_map(leave_departure);
        let Some(first) = departures.next() else { return out };
        if departures.all(|d| d == first) {
            return out;
        }
        // Resolution step of each event (CR 608.2c, `mark_death_step`).
        let mut step = 0usize;
        let steps: Vec<usize> = events
            .iter()
            .map(|e| {
                let s = step;
                if matches!(e, GameEvent::DeathStepEnded) {
                    step += 1;
                }
                s
            })
            .collect();
        let mut seen: Vec<CardId> = Vec::new();
        for (dep, ev) in events.iter().enumerate() {
            let Some(listener) = leave_departure(ev) else { continue };
            if seen.contains(&listener) || self.battlefield_find(listener).is_some() {
                continue;
            }
            seen.push(listener);
            let Some(snap) = self.died_card_snapshots.get(&listener) else { continue };
            let my_step = steps[dep];
            for (idx, ta) in snap.definition.triggered_abilities.iter().enumerate() {
                if !matches!(
                    ta.event.kind,
                    EventKind::PermanentLeavesBattlefield | EventKind::CreatureLeavesBattlefieldNotDying
                ) || ta.event.zone.command_zone_only()
                    || matches!(ta.event.scope, EventScope::SelfSource | EventScope::EnchantedBySource)
                {
                    continue;
                }
                let once_key = (listener, idx);
                if ta.event.once_per_turn
                    && (self.triggered_once_per_turn_used.contains(&once_key) || once_spent.contains(&once_key))
                {
                    continue;
                }
                let fanout = events::event_kind_fans_out(&ta.event.kind)
                    && !ta.event.once_per_turn
                    && !ta.event.once_per_batch;
                for (i, other) in events.iter().enumerate() {
                    if steps[i] != my_step || leave_departure(other).is_none_or(|d| d == listener) {
                        continue;
                    }
                    if !events::event_matches_spec(self, other, &ta.event, snap) {
                        continue;
                    }
                    let subject = events::event_subject(other, &ta.event.kind);
                    let event_amount = self.event_amount_for(other);
                    if let Some(filter) = &ta.event.filter {
                        let ctx = EffectContext::for_intervening_filter(snap.controller, listener, subject, event_amount);
                        if !self.evaluate_predicate(filter, &ctx) {
                            continue;
                        }
                    }
                    out.push(TriggerCandidate {
                        source: listener,
                        effect: ta.effect.clone(),
                        controller: snap.controller,
                        filter: ta.event.filter.clone(),
                        subject,
                        event_amount,
                        triggered_by_leave: crate::game::leave_subject(other),
                        triggered_by_etb: false,
                        triggered_by_death: false,
                        triggered_by_attack: false,
                        triggered_by_land_entry: false,
                        triggered_by_face_up: false,
                        triggered_by_draw: false,
                        lifegain_player: None,
                        damaged_creature_controller: None,
                        from_mana_ability: false,
                        actor: events::event_actor(self, other),
                    });
                    if ta.event.once_per_turn {
                        once_spent.push(once_key);
                    }
                    if !fanout {
                        break;
                    }
                }
            }
        }
        out
    }
}

/// CR 608.2c / 603.10a — after a resolution step that killed or otherwise
/// removed something, with another step still to come, mark the boundary so
/// the look-backs read departures on either side as sequential.
pub(crate) fn mark_death_step(events: &mut Vec<GameEvent>, before: usize) {
    if events[before.min(events.len())..].iter().any(|e| leave_departure(e).is_some()) {
        events.push(GameEvent::DeathStepEnded);
    }
}
