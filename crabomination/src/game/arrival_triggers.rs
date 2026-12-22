//! CR 603.3 / 704.3 — a permanent entering mid-resolution triggers at once, but
//! the ability goes on the stack (mode and targets chosen, CR 603.3c-d) only
//! once the resolution is over and state-based actions have been checked: a
//! reanimated Karmic Guide that died on arrival can return itself, and Living
//! Death's first arrival can aim at its last. Commander games only: a duel
//! keeps the at-entry push its nets and traces were recorded under.

use super::GameState;
use super::types::PendingTriggerPush;

impl GameState {
    /// Does an entering permanent's own trigger wait for the resolution's end?
    pub(crate) fn holds_arrival_triggers(&self) -> bool {
        self.resolution_depth > 0 && self.commander_game()
    }

    /// Whether a trigger is waiting to be put on the stack.
    pub(crate) fn triggers_held(&self) -> bool {
        !self.scratch.prompt_trigger_backlog.is_empty() || !self.scratch.arrival_triggers.is_empty()
    }

    /// Put the held triggers on the stack in APNAP order (CR 603.3b), each
    /// arrival's mode picked now. Call with no resolution or decision open.
    pub(crate) fn flush_held_triggers(&mut self) {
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
    }
}
