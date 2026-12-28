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
use crate::card::{CardId, CardInstance};
use crate::effect::{EventKind, EventScope};
use crate::game::effects::{EffectContext, events};
use smallvec::SmallVec;

/// The resolution step (CR 608.2c) of `events` in which `id` died.
fn death_step(events: &[GameEvent], id: CardId) -> Option<usize> {
    let mut step = 0usize;
    for ev in events {
        match ev {
            GameEvent::DeathStepEnded => step += 1,
            GameEvent::CreatureDied { card_id } if *card_id == id => return Some(step),
            _ => {}
        }
    }
    None
}

/// CR 603.2d — `ev` is a creature dying, however the ability words it ("a creature or planeswalker dies", "a Food is put into a
/// graveyard"): Teysa Karlov doubles what it sets off. A sacrifice causes the death, and isn't it (ruling 2019-01-25).
pub(super) fn is_a_creatures_death(ev: &GameEvent, events: &[GameEvent]) -> bool {
    match ev {
        GameEvent::CreatureDied { .. } | GameEvent::PermanentDied { is_creature: true, .. } => true,
        GameEvent::CardPutIntoGraveyard { card_id, .. } => {
            events.iter().any(|e| matches!(e, GameEvent::CreatureDied { card_id: dead } if dead == card_id))
        }
        _ => false,
    }
}

/// Can `e` make a trigger that a permanent leaving caused trigger again?
fn doubles_departures(e: &crate::effect::StaticEffect) -> bool {
    use crate::effect::StaticEffect as SE;
    matches!(
        e,
        SE::DoubleControllerDeathTriggers
            | SE::DoubleControllerLeaveTriggers { .. }
            | SE::DoubleControllerPermanentTriggers
            | SE::DoubleControllerAllyTriggers
            | SE::DoubleControllerTriggersOfType { .. }
            | SE::DoubleControllerTriggersMatching { .. }
            | SE::DoubleControllerLegendaryCreatureTriggers
    )
}

impl GameState {
    /// The last-known information of the creatures that died in `events` and
    /// are gone, with their death steps. A static of theirs still governed what
    /// died with them or before them.
    fn gone_with_step<'a>(&'a self, events: &'a [GameEvent]) -> impl Iterator<Item = (usize, &'a CardInstance)> + 'a {
        let mut step = 0usize;
        events.iter().filter_map(move |ev| match ev {
            GameEvent::DeathStepEnded => {
                step += 1;
                None
            }
            GameEvent::CreatureDied { card_id } if self.battlefield_find(*card_id).is_none() => {
                self.died_card_snapshots.get(card_id).map(|c| (step, c))
            }
            _ => None,
        })
    }

    /// "A creature dying at the same time as Hushbringer won't cause abilities
    /// to trigger" (ruling 2019-10-04): the last death step a suppressor that
    /// died in this batch was still there for.
    pub(crate) fn last_step_hushed(&self, events: &[GameEvent]) -> Option<usize> {
        if self.died_card_snapshots.is_empty() {
            return None;
        }
        self.gone_with_step(events)
            .filter(|(_, c)| c.dispatch_scan_bits() & crate::card::dispatch_bits::DIES_SUPPRESS != 0)
            .map(|(step, _)| step)
            .max()
    }

    /// Was `victim`'s death hushed by a suppressor that died with or after it?
    pub(crate) fn death_was_hushed(&self, events: &[GameEvent], hushed: Option<usize>, victim: CardId) -> bool {
        hushed.is_some_and(|last| death_step(events, victim).is_some_and(|step| step <= last))
    }

    /// CR 608.2c / 603.10a — after a resolution step that killed or otherwise
    /// removed something, with another step still to come, mark the boundary so
    /// the look-backs read departures on either side as sequential.
    pub(crate) fn end_death_step(&mut self, events: &mut Vec<GameEvent>, before: usize) {
        mark_death_step(events, before);
        clear_scratch!(self.departed_doublers);
    }

    /// Remember a "triggers an additional time" permanent as it dies, for the
    /// dies triggers of what dies with it.
    pub(crate) fn note_departing_doubler(&mut self, id: CardId) {
        let Some(c) = self.battlefield_find(id) else { return };
        if self.live_statics(c).iter().any(|sa| doubles_departures(&sa.effect)) {
            let snap = self.lki_clone(c);
            self.scratch.departed_doublers.push(snap);
        }
    }

    /// CR 603.2d / 603.10a — how many more times a trigger of `source`'s, caused by
    /// `left` leaving the battlefield (dying as a creature when `died`), fires for
    /// `doubler`, which is itself gone ("a creature dying at the same time as Teysa
    /// (including Teysa itself dying)", ruling 2019-01-25). `source` is a permanent,
    /// or the last known information of one.
    fn departed_doubler_fires(&self, doubler: &CardInstance, source: &CardInstance, left: &CardInstance, died: bool) -> usize {
        use crate::effect::StaticEffect as SE;
        let you = doubler.controller;
        if source.controller != you {
            return 0;
        }
        self.live_statics(doubler)
            .iter()
            .filter(|sa| match &sa.effect {
                SE::DoubleControllerDeathTriggers => died,
                SE::DoubleControllerLeaveTriggers { leaving } => self.evaluate_requirement_on_card(leaving, left, you),
                e => self.doubles_triggers_of_card(e, doubler.id, source, you),
            })
            .count()
    }

    /// Does the source-keyed doubler `e`, printed on `doubler`, count a trigger of
    /// `source`, a permanent known by its last information (CR 603.10a)?
    pub(crate) fn doubles_triggers_of_card(
        &self,
        e: &crate::effect::StaticEffect,
        doubler: CardId,
        source: &CardInstance,
        you: usize,
    ) -> bool {
        use crate::card::{CreatureType, SelectionRequirement as R, Supertype};
        use crate::effect::StaticEffect as SE;
        let was = |r: &R| self.evaluate_requirement_on_card(r, source, you);
        let was_type = |t: CreatureType| was(&R::HasCreatureType(t));
        match e {
            SE::DoubleControllerPermanentTriggers => true,
            SE::DoubleControllerAllyTriggers => was_type(CreatureType::Ally),
            SE::DoubleControllerTriggersOfType { types, exclude_source } => {
                (!*exclude_source || doubler != source.id) && types.iter().any(|t| was_type(*t))
            }
            SE::DoubleControllerTriggersMatching { filter, .. } => was(filter),
            SE::DoubleControllerLegendaryCreatureTriggers => {
                was(&R::Creature) && was(&R::HasSupertype(Supertype::Legendary))
            }
            _ => false,
        }
    }

    /// [`Self::departed_doubler_fires`] over the doublers that died in this step,
    /// for a trigger of `source`'s that the death of `left` caused.
    pub(crate) fn departed_doubler_extra_fires(&self, source: CardId, left: CardId, died: bool) -> usize {
        if self.scratch.departed_doublers.is_empty() {
            return 0;
        }
        let gone = |id: CardId| self.died_card_snapshots.get(&id).or_else(|| self.leaves_bf_lki.get(&id));
        let (Some(source), Some(left)) = (self.battlefield_find(source).or_else(|| gone(source)), gone(left)) else {
            return 0;
        };
        self.scratch.departed_doublers.iter().map(|d| self.departed_doubler_fires(d, source, left, died)).sum()
    }

    /// The same for the dispatcher's candidates: the queue counts the doublers on
    /// the battlefield; one more fire here for each that died with the creature or
    /// after it.
    pub(crate) fn repeat_for_dead_doublers(&self, events: &[GameEvent], candidates: &mut Vec<TriggerCandidate>) {
        if !candidates.iter().any(|c| c.triggered_by_death) {
            return;
        }
        let doublers: Vec<(usize, &CardInstance)> = self
            .gone_with_step(events)
            .filter(|(_, c)| self.live_statics(c).iter().any(|sa| doubles_departures(&sa.effect)))
            .collect();
        if doublers.is_empty() {
            return;
        }
        let mut repeated = Vec::with_capacity(candidates.len());
        for c in candidates.drain(..) {
            let extra = match c.subject {
                Some(crate::game::effects::EntityRef::Permanent(id) | crate::game::effects::EntityRef::Card(id))
                    if c.triggered_by_death =>
                {
                    let source = self.battlefield_find(c.source).or_else(|| self.died_card_snapshots.get(&c.source));
                    match (death_step(events, id), source, self.died_card_snapshots.get(&id)) {
                        (Some(step), Some(source), Some(left)) => doublers
                            .iter()
                            .filter(|(last, _)| step <= *last)
                            .map(|(_, d)| self.departed_doubler_fires(d, source, left, true))
                            .sum(),
                        _ => 0,
                    }
                }
                _ => 0,
            };
            // An extra fire is one ability, not a base the live doublers multiply.
            let again = TriggerCandidate { triggered_by_death: false, triggered_by_leave: None, ..c.clone() };
            repeated.push(c);
            repeated.extend(std::iter::repeat_n(again, extra));
        }
        *candidates = repeated;
    }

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
        let step_of = |id: CardId| death_step(events, id);
        let hushed = self.last_step_hushed(events);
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
            // An attachment's own ability kept in its bonus (Tarrian's Soulcleaver) looks back as its printed ones do.
            let bonus = snap.attached_to.and(snap.definition.equipped_bonus.as_ref()).filter(|b| b.triggers_on_equipment);
            let of_bonus = bonus.iter().flat_map(|b| &b.triggered_abilities).enumerate().map(|(k, t)| (usize::MAX / 4 - k, t));
            let lent = self.statics_granted_dying_triggers(snap);
            for (idx, ta) in self.departed_listeners(snap, &lent).chain(of_bonus) {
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
                    if *card_id == observer || !died.contains(card_id) || self.death_was_hushed(events, hushed, *card_id) {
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
                    let event_amount = self.event_amount_in(ev, events);
                    if let Some(filter) = &ta.event.filter {
                        let ctx = EffectContext::for_intervening_filter(snap.controller, observer, subject, event_amount);
                        if !self.evaluate_predicate(filter, &ctx) {
                            continue;
                        }
                    }
                    out.push(TriggerCandidate {
                        source: observer,
                        effect: self.trigger_effect_for(&ta.effect, &ta.event, snap, ev, events),
                        controller: snap.controller,
                        filter: ta.event.filter.clone(),
                        subject,
                        event_amount,
                        triggered_by_leave: crate::game::leave_subject(ev),
                        triggered_by_etb: false,
                        triggered_by_death: is_a_creatures_death(ev, events),
                        triggered_by_attack: false,
                        triggered_by_land_entry: false,
                        triggered_by_face_up: false,
                        triggered_by_draw: false,
                        lifegain_player: None,
                        damaged_creature_controller: None,
                        from_mana_ability: false,
                        actor: events::trigger_that_player(self, ev),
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
        let ids: SmallVec<[CardId; 8]> = ids.into_iter().filter(|id| self.battlefield_find(*id).is_some()).collect();
        (ids.len() > 1).then(|| {
            self.open_leave_group(&ids);
            self.scratch.exile_batch.replace(Vec::new())
        })
    }

    pub(crate) fn close_exile_batch(&mut self, token: ExileBatchToken) {
        if let Some(outer) = token {
            let outermost = outer.is_none();
            self.scratch.exile_batch = outer;
            if outermost && !self.scratch.exile_events.is_empty() {
                let left = std::mem::take(&mut self.scratch.exile_events);
                self.dispatch_triggers_for_events(&left);
            }
            self.close_leave_group();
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
            let lent = self.statics_granted_dying_triggers(snap);
            for (idx, ta) in self.departed_listeners(snap, &lent) {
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
                        effect: self.trigger_effect_for(&ta.effect, &ta.event, snap, ev, events),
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
                        actor: events::trigger_that_player(self, ev),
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
    /// per object are `co_exiled_listener_candidates`'. "Whenever you sacrifice"
    /// looks back the same way (Juri sacrificed with a Bear).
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
            let there_since = events[..dep]
                .iter()
                .rposition(|e| matches!(e, GameEvent::PermanentEntered { card_id } if *card_id == listener))
                .map_or(0, |i| i + 1);
            let lent = self.statics_granted_dying_triggers(snap);
            for (idx, ta) in self.departed_listeners(snap, &lent) {
                if !matches!(
                    ta.event.kind,
                    EventKind::PermanentLeavesBattlefield
                        | EventKind::CreatureLeavesBattlefieldNotDying
                        | EventKind::PermanentSacrificed
                        | EventKind::CreatureSacrificed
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
                    // What left in an earlier step, it saw go too, if it was there by then.
                    if steps[i] > my_step || i < there_since || left_or_sacrificed(other).is_none_or(|d| d == listener) {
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
                        effect: self.trigger_effect_for(&ta.effect, &ta.event, snap, other, events),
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
                        actor: events::trigger_that_player(self, other),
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

/// [`leave_departure`], or a sacrifice.
fn left_or_sacrificed(ev: &GameEvent) -> Option<CardId> {
    match *ev {
        GameEvent::PermanentSacrificed { card_id, .. } | GameEvent::CreatureSacrificed { card_id, .. } => Some(card_id),
        _ => leave_departure(ev),
    }
}

/// See [`GameState::end_death_step`]; a card put into a graveyard or exile from elsewhere is a step of its own too.
fn mark_death_step(events: &mut Vec<GameEvent>, before: usize) {
    let moved = |e: &GameEvent| {
        leave_departure(e).is_some()
            || matches!(
                e,
                GameEvent::PermanentExiled { .. } | GameEvent::CardExiledFrom { .. } | GameEvent::CardPutIntoGraveyard { .. } | GameEvent::CardMilled { .. }
            )
    };
    if events[before.min(events.len())..].iter().any(moved) {
        events.push(GameEvent::DeathStepEnded);
    }
}
