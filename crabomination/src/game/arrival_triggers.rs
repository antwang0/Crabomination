//! CR 603.3 / 704.3 — a permanent entering mid-resolution triggers at once, but
//! the ability goes on the stack (mode and targets chosen, CR 603.3c-d) only
//! once the resolution is over and state-based actions have been checked: a
//! reanimated Karmic Guide that died on arrival can return itself, and Living
//! Death's first arrival can aim at its last. Commander games only: a duel
//! keeps the at-entry push its nets and traces were recorded under.
//!
//! CR 603.6a / 603.4 — whether an arrival triggers at all, and how often, is
//! read off the board its event left: two Ghitu Journeymages returned together
//! see each other, and a Panharmonicon doubles what enters beside it. The event
//! is the innermost effect that moved the cards ([`GameState::run_effect`]).

use super::GameState;
use super::types::PendingTriggerPush;
use crate::card::{CardDefinition, CardId, CardInstance};
use crate::effect::Effect;

/// The open event's earlier arrivals with their board positions
/// ([`GameState::set_aside_co_arrivals`]).
pub(crate) struct CoArrivals {
    cards: Vec<(usize, CardInstance)>,
    group_was_open: bool,
}

impl GameState {
    /// Does an entering permanent's own trigger wait for the resolution's end?
    pub(crate) fn holds_arrival_triggers(&self) -> bool {
        self.resolution_depth > 0 && self.commander_game()
    }

    /// Whether a trigger is waiting to be put on the stack.
    pub(crate) fn triggers_held(&self) -> bool {
        !self.scratch.prompt_trigger_backlog.is_empty()
            || !self.scratch.arrival_triggers.is_empty()
            || !self.scratch.unjudged_arrivals.is_empty()
    }

    /// Open an entry group for an effect that moves its permanents one body run
    /// at a time but as one event; `true` if this call opened it.
    pub(crate) fn open_entry_group(&mut self, effect: &Effect) -> bool {
        let group = matches!(effect,
            Effect::ForEach { body, .. } | Effect::ApplyToTargets { effect: body, .. } if matches!(**body, Effect::Move { .. }));
        if !group || self.scratch.entry_group_open || !self.holds_arrival_triggers() {
            return false;
        }
        self.scratch.entry_group_open = true;
        true
    }

    /// The event is complete: judge what entered in it.
    pub(crate) fn judge_arrivals(&mut self, opened: bool) {
        if opened {
            self.scratch.entry_group_open = false;
        }
        if self.scratch.unjudged_arrivals.is_empty() || self.scratch.entry_group_open {
            return;
        }
        for (card, controller) in std::mem::take(&mut self.scratch.unjudged_arrivals) {
            self.judge_self_etb_triggers(card, controller);
        }
    }

    /// An arrival leaving within the effect that brought it still entered: its
    /// trigger is judged while it is here to be read.
    pub(crate) fn judge_before_leaving(&mut self, id: CardId) {
        if let Some(i) = self.scratch.unjudged_arrivals.iter().position(|&(a, _)| a == id) {
            let (card, controller) = self.scratch.unjudged_arrivals.remove(i);
            self.judge_self_etb_triggers(card, controller);
        }
    }

    /// CR 614.12 / 614.13a — a permanent's entry replacements neither read nor
    /// choose what enters at the same time: a Clone in Living Death has nothing
    /// to copy, a devourer can't eat its fellow arrivals, and an Authority of
    /// the Consuls arriving too taps none of them. Lift the event's earlier
    /// arrivals off the board while the next one enters; `None` when there are
    /// none.
    pub(crate) fn set_aside_co_arrivals(&mut self) -> Option<CoArrivals> {
        if self.scratch.unjudged_arrivals.is_empty() {
            return None;
        }
        let ids: Vec<CardId> = self.scratch.unjudged_arrivals.iter().map(|&(id, _)| id).collect();
        let at: Vec<usize> =
            (0..self.battlefield.len()).filter(|&i| ids.contains(&self.battlefield[i].id)).collect();
        if at.is_empty() {
            return None;
        }
        // Back to front, so each index is still good.
        let mut cards: Vec<(usize, CardInstance)> =
            at.into_iter().rev().map(|i| (i, self.battlefield.remove(i))).collect();
        cards.reverse();
        let group_was_open = std::mem::replace(&mut self.scratch.entry_group_open, true);
        Some(CoArrivals { cards, group_was_open })
    }

    /// The battlefield but for what is entering in the event under way: what may
    /// enter was settled before any of it did (CR 614.12), so a Grafdigger's Cage
    /// or Kunoros put down first locks out nothing beside it.
    pub(crate) fn settled_permanents(&self) -> impl Iterator<Item = &CardInstance> {
        self.battlefield.iter().filter(|c| !self.scratch.unjudged_arrivals.iter().any(|&(id, _)| id == c.id))
    }

    /// Whether a token of `def` could read what entered with it: a batch of
    /// plain tokens (a hundred Treasures) is minted without the lifting. The
    /// tokens of one batch are alike, so its last arrival speaks for the rest.
    pub(crate) fn mint_reads_co_arrivals(&self, def: &CardDefinition, with_counters: bool) -> bool {
        let Some(&(last, _)) = self.scratch.unjudged_arrivals.last() else { return false };
        with_counters
            || def.enters_as_copy.is_some()
            || def.enters_with_counters.is_some()
            || def.enters_as_choice.is_some()
            || def.as_enters_effect.is_some()
            || def.keywords.iter().any(|k| matches!(k, crate::card::Keyword::Devour(_)))
            || !def.static_abilities.is_empty()
            || self.battlefield_find(last).is_some_and(|c| !c.definition.static_abilities.is_empty())
    }

    pub(crate) fn restore_co_arrivals(&mut self, aside: CoArrivals) {
        for (i, card) in aside.cards {
            let i = i.min(self.battlefield.len());
            self.battlefield.insert(i, card);
        }
        self.scratch.entry_group_open = aside.group_was_open;
    }

    /// Put the held triggers on the stack in APNAP order (CR 603.3b), each
    /// arrival's mode picked now. Call with no resolution or decision open.
    pub(crate) fn flush_held_triggers(&mut self) {
        self.judge_arrivals(self.scratch.entry_group_open);
        let mut queue: Vec<PendingTriggerPush> = Vec::new();
        if !self.scratch.arrival_triggers.is_empty() {
            queue = std::mem::take(&mut self.scratch.arrival_triggers);
            let turn_order = self.apnap_sort((0..self.players.len()).collect());
            queue.sort_by_key(|t| turn_order.iter().position(|&s| s == t.controller));
            for held in &mut queue {
                if held.mode.is_none() {
                    held.mode = self.pick_trigger_mode(&held.effect, held.source, held.controller);
                }
            }
        }
        if !self.scratch.prompt_trigger_backlog.is_empty() {
            queue.append(&mut self.scratch.prompt_trigger_backlog);
        }
        self.drain_trigger_queue(queue);
    }

    /// CR 725.1a — ending the turn or the combat phase drops the triggers not
    /// yet on the stack.
    pub(crate) fn drop_held_arrivals(&mut self) {
        if !self.scratch.arrival_triggers.is_empty() {
            self.scratch.arrival_triggers.clear();
        }
        if !self.scratch.unjudged_arrivals.is_empty() {
            self.scratch.unjudged_arrivals.clear();
        }
    }
}
