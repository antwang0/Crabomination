//! CR 400.7 — an object that changes zones is a new object with no relation to
//! its previous self. A card keeps its `CardId` through every zone, so an id on
//! the stack also named what had left and come back: Cloudshift saved nothing
//! from a Murder, and a blinked creature got the counters meant for the old one.
//!
//! As a card enters the battlefield, whatever on the stack still names what it
//! was (a target, a source, a trigger's subject or batch) is handed an id
//! nothing else has. Every read of it then finds no object, as if it had never
//! come back, and its last known information moves along.

use super::GameState;
use super::effects::EntityRef;
use super::types::{DelayedKind, StackItem, Target};
use crate::card::{CardId, CardInstance};
use crate::effect::{Effect, EventKind, EventScope};

/// `StackItem::Trigger::gone`: the subject was in a graveyard at push (one no
/// longer there as the trigger resolves has left it).
pub(crate) const SUBJECT_IN_GY: u8 = 1;
/// ... the source left the battlefield since the push.
pub(crate) const SOURCE_GONE: u8 = 2;
/// ... the subject did.
pub(crate) const SUBJECT_GONE: u8 = 4;
/// Not stored: the resolving ability was activated.
pub(crate) const ACTIVATED: u8 = 8;
/// Slot 0 is the event's object or player ("that player"), not a target.
pub(crate) const BOUND: u8 = 16;

/// Which references `item` holds to `id`: as a target, and as an object whose
/// last known information it may read.
fn names(item: &StackItem, id: CardId) -> (bool, bool) {
    let aimed = |target: &Option<Target>, more: &[Target]| {
        target.iter().chain(more).any(|t| *t == Target::Permanent(id))
    };
    match item {
        StackItem::Spell { target, additional_targets, .. } => (aimed(target, additional_targets), false),
        StackItem::Trigger { source, trigger_source, effect, target, additional_targets, .. } => (
            aimed(target, additional_targets),
            *source == id
                || trigger_source.as_ref().and_then(EntityRef::as_card_id) == Some(id)
                || matches!(&**effect, Effect::WithTriggerBatch { ids, .. } | Effect::OverTriggerBatch { ids, .. } if ids.contains(&id)),
        ),
    }
}

/// Whether `kind` waits on something the permanent `id` will do. Its leaving is not
/// among them: a blink is that very event.
fn watches(kind: &DelayedKind, id: CardId) -> bool {
    use DelayedKind as K;
    matches!(kind,
        K::WhenTokenDies(c) | K::WhenHauntedCreatureDies(c) | K::WhenCardAttacksOpponentThisTurn(c)
        | K::WhenCardAttacksUnblockedThisTurn(c) | K::SourceDealsDamageThisTurn(c) | K::WhenCardDealtDamageThisTurn(c)
        | K::WhenCardDealtDamageByAttackerThisTurn(c)
        | K::SourceDealsCombatDamageToPlayerThisTurn(c) | K::SourceDealsCombatDamageUntilYourNextTurn(c)
        | K::SourceDealsCombatDamageToPlayerUntilYourNextTurn(c) if *c == id)
}

impl GameState {
    /// The permanent `id` is leaving the battlefield: abilities waiting on the
    /// stack don't follow it into its next zone (Viashino Sandstalker, exiled
    /// in response, stays in exile). CR 400.7f — but an Aura going the way of the
    /// permanent it enchanted is found by the trigger that saw that leave (a Genju).
    pub(crate) fn mark_gone_on_stack(&mut self, id: CardId) {
        let host = self.battlefield_find(id).and_then(|c| c.attached_to).filter(|h| self.battlefield_find(*h).is_none());
        // CR 603.4 — "if [this] is in the command zone or on the battlefield" (eminence)
        // is about this object: gone, even to the command zone, its trigger does nothing.
        let eminent = |t: &crate::card::TriggeredAbility| t.event.zone == crate::effect::TriggerZone::CommandZoneToo;
        let eminence = self
            .battlefield_find(id)
            .filter(|c| c.definition.triggered_abilities.iter().any(eminent))
            .map(|c| c.definition.arc());
        for i in 0..self.stack.len() {
            if let Some(def) = &eminence
                && matches!(&self.stack[i], StackItem::Trigger { source, effect, .. }
                    if *source == id && def.triggered_abilities.iter().any(|t| eminent(t) && t.effect == **effect))
                && let StackItem::Trigger { effect, .. } = &mut self.stack[i]
            {
                **effect = Effect::Noop;
            }
            let StackItem::Trigger { source, trigger_source, .. } = &self.stack[i] else { continue };
            let subject = trigger_source.as_ref().and_then(EntityRef::as_card_id);
            let bits = if *source == id && (host.is_none() || subject != host) { SOURCE_GONE } else { 0 }
                | if trigger_source.as_ref().and_then(EntityRef::as_permanent_id) == Some(id) { SUBJECT_GONE } else { 0 };
            if bits != 0 && let StackItem::Trigger { gone, .. } = &mut self.stack[i] {
                *gone |= bits;
            }
        }
    }

    /// `card` is about to enter the battlefield; every entry route calls this
    /// before the push. A token is minted with an id of its own.
    #[inline]
    pub(crate) fn part_from_old_object(&mut self, card: &CardInstance) {
        // Whatever controlled the old object says nothing of the new one
        // (Cloudshift on a creature under your Control Magic).
        if self.temporary_control.iter().any(|tc| tc.card == card.id) {
            self.temporary_control.retain(|tc| tc.card != card.id);
        }
        // What named the old object — a choice (Coffin Queen, Tyrannical Pitlord), a
        // "doesn't untap" of its own (Dungeon Geists) — says nothing of this one.
        let id = card.id;
        self.forget_ring_bearer(id);
        self.rearm_state_triggers(id);
        // "Sacrifice it at end of combat" named the one that attacked (decayed).
        if self.attacking_token_cleanup.iter().any(|(c, _)| *c == id) {
            self.attacking_token_cleanup.retain(|(c, _)| *c != id);
        }
        // Nor the one a haunt, or "when that creature attacks / is dealt damage", waits on.
        if self.delayed_triggers.iter().any(|t| watches(&t.kind, id)) {
            self.delayed_triggers.retain(|t| !watches(&t.kind, id));
        }
        // It is no longer the card that was discarded (Shadow of the Grave).
        if self.players[card.owner].discarded_this_turn.contains(&id) {
            self.players[card.owner].discarded_this_turn.retain(|d| *d != id);
        }
        for i in 0..self.battlefield.len() {
            let c = &self.battlefield[i];
            let locks = c.untap_locked_while_present == Some(id) || c.untap_locked_by == Some(id);
            if c.chosen_permanent == Some(id) {
                self.battlefield[i].chosen_permanent = None;
            }
            if locks {
                self.battlefield[i].release_untap_lock();
            }
        }
        // CR 702.26i — an Aura or Equipment phased out alone was on the old one.
        for i in 0..self.phased_out.len() {
            if self.phased_out[i].attached_to == Some(id) {
                self.phased_out[i].attached_to = None;
            }
        }
        let old = if self.stack.is_empty() { None } else { self.part_from_old_object_slow(card) };
        self.part_from_turn_logs(id, old);
    }

    /// What the old object `id` dealt this turn stays in the logs under a name of its own
    /// (`old`, if the stack gave it one): the new one has dealt nothing (Sengir Vampire, blinked).
    fn part_from_turn_logs(&mut self, id: CardId, old: Option<CardId>) {
        let dealt = self.turn.damage_by_source_this_turn.iter().any(|(s, _)| *s == id)
            || self.players.iter().any(|p| p.creatures_that_damaged_me_this_turn.contains(&id));
        if !dealt {
            return;
        }
        let old = old.unwrap_or_else(|| self.next_id());
        let turn = |c: &mut CardId| {
            if *c == id {
                *c = old;
            }
        };
        self.turn.damage_by_source_this_turn.iter_mut().for_each(|(s, _)| turn(s));
        self.turn.damage_sources_this_turn.iter_mut().for_each(|(_, s, _)| turn(s));
        self.turn.creature_damage_sources.iter_mut().for_each(turn);
        self.turn.combat_damaged_a_creature_this_turn.iter_mut().for_each(turn);
        for p in 0..self.players.len() {
            let pl = &mut self.players[p];
            pl.creatures_that_damaged_me_this_turn.iter_mut().for_each(turn);
            pl.creatures_that_combat_damaged_me_this_turn.iter_mut().for_each(turn);
            pl.damage_by_source_this_turn.iter_mut().for_each(|(s, _)| turn(s));
        }
        for i in 0..self.battlefield.len() {
            if self.battlefield[i].damaged_by_this_turn.contains(&id) {
                self.battlefield[i].damaged_by_this_turn.iter_mut().for_each(turn);
            }
        }
    }

    /// CR 607.2a — cards exiled with the last object of `card`, and the tokens
    /// it created, are not the new one's (Mimic Vat, Moonring Mirror). Asked
    /// where an effect other than its own puts it onto the battlefield: a craft
    /// finds its materials (CR 400.7j). One with a "when this leaves" of its own keeps
    /// them, for that trigger may be yet to come.
    pub(crate) fn drop_old_links(&mut self, id: CardId) {
        let linked = self.exile.iter().any(|c| c.exiled_with == Some(id))
            || self.battlefield.iter().any(|c| c.created_by == Some(id));
        let leaves = |t: &crate::card::TriggeredAbility| {
            t.event.scope == EventScope::SelfSource
                && matches!(t.event.kind, EventKind::PermanentLeavesBattlefield | EventKind::CreatureDied | EventKind::PermanentDied)
        };
        // An ability of the old one still waiting takes them (`part_from_old_object`).
        let waiting = || self.stack.iter().any(|i| names(i, id).1);
        if !linked || waiting() || self.find_card_in_zones(id).is_none_or(|c| c.definition.triggered_abilities.iter().any(leaves)) {
            return;
        }
        for i in 0..self.exile.len() {
            if self.exile[i].exiled_with == Some(id) {
                self.exile[i].exiled_with = None;
            }
        }
        let made: Vec<CardId> = self.battlefield.iter().filter(|c| c.created_by == Some(id)).map(|c| c.id).collect();
        for t in made {
            if let Some(c) = self.battlefield_find_mut(t) {
                c.created_by = None;
            }
        }
    }

    /// The id the old one goes by from here, if anything on the stack names it.
    fn part_from_old_object_slow(&mut self, card: &CardInstance) -> Option<CardId> {
        let id = card.id;
        let (mut aimed, mut read) = (false, false);
        for item in self.stack.iter() {
            let (a, r) = names(item, id);
            aimed |= a;
            read |= r;
        }
        // An Aura that fell off it, its "when this leaves" still to resolve, reads
        // the permanent it was attached to (Parallax Dementia, Reality Acid).
        let hosted: Vec<CardId> = self
            .stack
            .iter()
            .filter_map(|i| match i {
                StackItem::Trigger { source, .. } => Some(*source),
                _ => None,
            })
            .filter(|s| self.leaves_bf_lki.get(s).is_some_and(|a| a.attached_to == Some(id)))
            .collect();
        if !aimed && !read && hosted.is_empty() {
            return None;
        }
        let old = self.next_id();
        let kept = self.leaves_bf_lki.remove(&id);
        if read {
            let mut was = kept
                .or_else(|| self.died_card_snapshots.get(&id).cloned())
                .unwrap_or_else(|| card.clone());
            was.id = old;
            self.leaves_bf_lki.insert(old, was);
            // What was attached to it rode the old one (Hateful Eidolon, Cass).
            if self.auras_at_death.contains_key(&id)
                && let Some(riders) = self.auras_at_death.remove(&id)
            {
                self.auras_at_death.insert(old, riders);
            }
        }
        for s in hosted {
            if let Some(a) = self.leaves_bf_lki.get_mut(&s) {
                a.attached_to = Some(old);
            }
        }
        // Cards exiled with the old one are its own (CR 607.2a).
        for i in 0..self.exile.len() {
            let c = &self.exile[i];
            if c.exiled_with == Some(id) {
                self.exile[i].exiled_with = Some(old);
            }
            if self.exile[i].exiled_by.as_ref().is_some_and(|l| l.source == id)
                && let Some(l) = &mut self.exile[i].exiled_by
            {
                l.source = old;
            }
        }
        // What the old one was attacking or blocking as it left (CR 508.5).
        for a in self.deaths.left_while_attacking.iter_mut().filter(|a| a.attacker == id) {
            a.attacker = old;
        }
        for b in self.deaths.left_while_blocking.iter_mut().filter(|b| **b == id) {
            *b = old;
        }
        // The new one has blocked nothing and nothing has blocked it this turn.
        for i in 0..self.blocks_declared_this_turn.len() {
            let (b, a) = self.blocks_declared_this_turn[i];
            if b == id || a == id {
                let now = |c: CardId| if c == id { old } else { c };
                self.blocks_declared_this_turn[i] = (now(b), now(a));
            }
        }
        let turn = |t: &mut Target| {
            if *t == Target::Permanent(id) {
                *t = Target::Permanent(old);
            }
        };
        for i in 0..self.stack.len() {
            if names(&self.stack[i], id) == (false, false) {
                continue;
            }
            match &mut self.stack[i] {
                StackItem::Spell { target, additional_targets, .. } => {
                    target.iter_mut().chain(additional_targets).for_each(turn);
                }
                StackItem::Trigger { source, trigger_source, effect, target, additional_targets, .. } => {
                    target.iter_mut().chain(additional_targets).for_each(turn);
                    if *source == id {
                        *source = old;
                    }
                    match trigger_source {
                        Some(EntityRef::Permanent(c) | EntityRef::Card(c)) if *c == id => *c = old,
                        _ => {}
                    }
                    if let Effect::WithTriggerBatch { ids, .. } | Effect::OverTriggerBatch { ids, .. } = &mut **effect {
                        ids.iter_mut().filter(|c| **c == id).for_each(|c| *c = old);
                    }
                }
            }
        }
        Some(old)
    }
}
