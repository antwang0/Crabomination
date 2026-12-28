//! CR 603.2 — an ability triggers the moment its event happens. Triggers are
//! collected after a resolution from permanents still on the battlefield, so
//! a listener the resolution removed missed events from while it was there
//! (Soul Warden under Martial Coup). This pass fires those from the departed
//! listener's snapshot, for events between its entry and departure.
//!
//! Scope: the kinds [`looks_back`] names (fired only by the dispatch walk, so
//! no double fire) and departures with an in-order event (the synthesized
//! `PermanentDied` comes after the batch). A once-each-turn / "one or more"
//! listener fires at most once, the former only if
//! `triggered_once_per_turn_used` is unspent; the caller records the spend.

use super::GameState;
use super::types::{GameEvent, TriggerCandidate};
use crate::card::CardId;
use crate::effect::{EventKind, EventScope, exile_from};
use crate::game::effects::{EffectContext, events};

/// The listener kinds this pass serves: "whenever [a permanent] enters",
/// "whenever a creature dies" (one bounced or exiled; one that died looks back
/// in `simultaneous_deaths`), "whenever you gain / an opponent loses life",
/// "whenever a player draws / discards a card", "whenever a counter is put
/// on" and "whenever a permanent is returned to your hand" (a leaves trigger
/// that sees its own return — CR 603.10a, Stormfront Riders), and damage to a
/// player, tokens made, cards milled, scried, surveilled, discarded or taken
/// out of a graveyard (Darien hears the Pyroclasm that kills it), or exiled "from
/// the battlefield" or a graveyard (CR 603.6c, 603.10a: Ketramose, its own exile
/// too). "Put into a graveyard" or "into exile from anywhere" sees what an
/// earlier step did, not what leaves beside it (Sefris ruling 2021-09-24;
/// [`looks_no_further`]). Printed listeners fire only from the walk (`fire_life_gained_watchers` serves
/// delayed ones).
fn looks_back(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::EntersBattlefield
            | EventKind::CreatureDied
            | EventKind::LifeGained
            | EventKind::LifeLost
            | EventKind::CardDrawn
            | EventKind::CardDiscarded
            | EventKind::CounterAdded(_)
            | EventKind::AnyCounterAdded
            | EventKind::PermanentReturnedToHand
            | EventKind::PlayerDamaged
            | EventKind::PlayerDealtNoncombatDamage
            | EventKind::YourInstantOrSorceryDealtDamage
            | EventKind::YourInstantOrSorceryDealtDamageToPlayer
            | EventKind::TokenCreated
            | EventKind::Milled
            | EventKind::CardMilled
            | EventKind::Scried
            | EventKind::Surveilled
            | EventKind::ScriedOrSurveiled
            | EventKind::DiscardedOneOrMore
            | EventKind::OpponentCausedYouToDiscard
            | EventKind::CardLeftGraveyard
    ) || matches!(kind, EventKind::CardExiledFrom(_)) || looks_no_further(kind)
}

/// No leaves-the-battlefield ability, however it reads: it hears nothing of the step it left in.
fn looks_no_further(kind: &EventKind) -> bool {
    match kind {
        EventKind::CardExiled | EventKind::PutIntoGraveyard | EventKind::LandPutIntoGraveyard => true,
        EventKind::CardExiledFrom(from) => from & LEFT_FOR_EXILE == 0,
        _ => false,
    }
}

/// Where what is exiled leaves from in the players' sight.
const LEFT_FOR_EXILE: u8 = exile_from::BATTLEFIELD | exile_from::GRAVEYARD;

/// Whether `ev` is an event a [`looks_back`] listener can see.
fn looked_back_on(ev: &GameEvent) -> bool {
    matches!(
        ev,
        GameEvent::PermanentEntered { .. }
            | GameEvent::CreatureDied { .. }
            | GameEvent::LifeGained { .. }
            | GameEvent::LifeLost { .. }
            | GameEvent::CardDrawn { .. }
            | GameEvent::CardDiscarded { .. }
            | GameEvent::CounterAdded { .. }
            | GameEvent::KeywordCounterAdded { .. }
            | GameEvent::PermanentReturnedToHand { .. }
            | GameEvent::DamageDealt { .. }
            | GameEvent::TokenCreated { .. }
            | GameEvent::CardMilled { .. }
            | GameEvent::CardMilledAway { .. }
            | GameEvent::ScryPerformed { .. }
            | GameEvent::SurveilPerformed { .. }
            | GameEvent::DiscardedBatch { .. }
            | GameEvent::CardLeftGraveyard { .. }
            | GameEvent::CardExiledFrom { .. }
            | GameEvent::PermanentExiled { .. }
            | GameEvent::CardPutIntoGraveyard { .. }
    )
}

/// The card an in-order departure event moves off the battlefield. A
/// noncreature put into a graveyard reports only `CardPutIntoGraveyard`,
/// which a discard or a resolving spell reports too: it is a departure only
/// for a card with a death snapshot this dispatch.
fn departure_of(g: &GameState, ev: &GameEvent) -> Option<CardId> {
    match *ev {
        GameEvent::CreatureDied { card_id }
        | GameEvent::PermanentLeftBattlefield { card_id, .. }
        | GameEvent::PermanentExiled { card_id }
        | GameEvent::PermanentReturnedToHand { card_id, .. } => Some(card_id),
        GameEvent::CardPutIntoGraveyard { card_id, .. } if g.died_card_snapshots.get(&card_id).is_some() => {
            Some(card_id)
        }
        _ => None,
    }
}

impl GameState {
    /// One candidate per (departed listener, event it saw before it left).
    /// Empty unless the batch holds both a looked-back event and a departure.
    /// Pushes the once-each-turn keys it fires onto `once_spent`.
    pub(crate) fn departed_listener_candidates(
        &self,
        events: &[GameEvent],
        once_spent: &mut Vec<(CardId, usize)>,
    ) -> Vec<TriggerCandidate> {
        let mut out: Vec<TriggerCandidate> = Vec::new();
        if !events.iter().any(looked_back_on)
            || !events.iter().any(|e| departure_of(self, e).is_some())
        {
            return out;
        }
        let mut seen: Vec<CardId> = Vec::new();
        for (dep, ev) in events.iter().enumerate() {
            let Some(listener) = departure_of(self, ev) else { continue };
            // First departure only; one still (or back) on the battlefield is
            // the walk's.
            if seen.contains(&listener) || self.battlefield_find(listener).is_some() {
                continue;
            }
            seen.push(listener);
            let Some(snap) = self.died_card_snapshots.get(&listener).or_else(|| self.leaves_bf_lki.get(&listener))
            else {
                continue;
            };
            let died = !matches!(
                ev,
                GameEvent::PermanentLeftBattlefield { .. }
                    | GameEvent::PermanentExiled { .. }
                    | GameEvent::PermanentReturnedToHand { .. }
            );
            let listens = |ta: &&crate::card::TriggeredAbility| {
                looks_back(&ta.event.kind)
                    && (!died || ta.event.kind != EventKind::CreatureDied)
                    && !ta.event.zone.command_zone_only()
                    && !matches!(
                        ta.event.scope,
                        EventScope::SelfSource | EventScope::FromYourGraveyard | EventScope::FromYourGraveyardAnyPlayer
                    )
            };
            let lent = self.statics_granted_dying_triggers(snap);
            let own = self.departed_listeners(snap, &lent);
            if !own.clone().any(|(_, ta)| listens(&ta)) {
                continue;
            }
            // Entries before the listener's own (re-)entry in this batch
            // happened before it was there.
            let start = events[..dep]
                .iter()
                .rposition(|e| matches!(e, GameEvent::PermanentEntered { card_id } if *card_id == listener))
                .map_or(0, |i| i + 1);
            for (idx, ta) in own {
                if !listens(&ta) {
                    continue;
                }
                // CR 603.3d — "only once each turn": not if the turn's one fire
                // is spent; "one or more" / once each turn: one fire here.
                let once_key = (listener, idx);
                if ta.event.once_per_turn && self.triggered_once_per_turn_used.contains(&once_key) {
                    continue;
                }
                // As the battlefield walk has it: a kind that doesn't fan out
                // fires once a batch.
                let single = ta.event.once_per_turn
                    || ta.event.once_per_batch
                    || !(ta.event.per_damage_source || events::event_kind_fans_out(&ta.event.kind));
                // CR 603.10a — a returned-to-hand (or exiled) listener sees its own return
                // (recorded after the departure itself) and every return of its
                // resolution step: Evacuation bouncing it ahead of a Bear.
                let end = if looks_no_further(&ta.event.kind) {
                    events[..dep].iter().rposition(|e| matches!(e, GameEvent::DeathStepEnded)).unwrap_or(start)
                } else if matches!(ta.event.kind, EventKind::PermanentReturnedToHand | EventKind::CardExiledFrom(_)) {
                    events[dep..]
                        .iter()
                        .position(|e| matches!(e, GameEvent::DeathStepEnded))
                        .map_or(events.len(), |i| dep + i)
                } else {
                    dep
                };
                let mut fired: Vec<CardId> = Vec::new();
                for ev in events.get(start..end).unwrap_or_default() {
                    if !looked_back_on(ev)
                        || matches!(ev, GameEvent::PermanentEntered { card_id } if *card_id == listener)
                        || !events::event_matches_spec(self, ev, &ta.event, snap)
                    {
                        continue;
                    }
                    if let Some(n) = ta.event.batch_life_lost_exactly
                        && let GameEvent::LifeLost { player, .. } = ev
                        && super::life_events::batch_life_lost(events, *player) != n
                    {
                        continue;
                    }
                    let subject = self.trigger_subject(ev, &ta.event);
                    let Some(event_amount) = self.damage_taken_amount_in(&ta.event, ev, events) else { continue };
                    if let Some(filter) = &ta.event.filter {
                        let ctx = EffectContext::for_intervening_filter(snap.controller, listener, subject, event_amount)
                            .with_event_player(subject, events::trigger_that_player(self, ev));
                        if !self.evaluate_predicate(filter, &ctx) {
                            continue;
                        }
                    }
                    if events::subject_already_fired(&mut fired, &ta.event.kind, subject) {
                        continue;
                    }
                    out.push(TriggerCandidate {
                        source: listener,
                        effect: self.trigger_effect_for(&ta.effect, &ta.event, snap, ev, events),
                        controller: snap.controller,
                        filter: ta.event.filter.clone(),
                        subject,
                        event_amount,
                        triggered_by_leave: crate::game::leave_subject(ev),
                        triggered_by_etb: matches!(ev, GameEvent::PermanentEntered { .. }),
                        triggered_by_death: super::simultaneous_deaths::is_a_creatures_death(ev, events),
                        triggered_by_attack: false,
                        triggered_by_land_entry: false,
                        triggered_by_face_up: false,
                        triggered_by_draw: matches!(ev, GameEvent::CardDrawn { .. }),
                        lifegain_player: match ev {
                            GameEvent::LifeGained { player, .. } => Some(*player),
                            _ => None,
                        },
                        damaged_creature_controller: None,
                        from_mana_ability: false,
                        actor: events::trigger_that_player(self, ev),
                    });
                    if single {
                        if ta.event.once_per_turn {
                            once_spent.push(once_key);
                        }
                        break;
                    }
                }
            }
        }
        out
    }
}
