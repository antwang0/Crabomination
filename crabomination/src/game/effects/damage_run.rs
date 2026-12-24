//! CR 120.3 / 704.3 — "3 damage to each creature and each player" is one event,
//! and nothing dies of it until it has all been dealt. Written as a `ForEach`
//! and a `Seq` of damage steps, each step swept the dead before the next: a Fire
//! Servant hit first by its controller's Earthquake doubled nothing after it, and
//! a Palisade Giant took only what came before it died (2026-12-24). A run of
//! damage steps holds the sweep to its end. Commander games only; a duel's bots
//! keep the order their nets were trained on.

use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crate::game::{GameEvent, GameState};

/// Does `e` only deal damage, sweeping the dead after each delivery?
pub(super) fn is_damage_step(e: &Effect) -> bool {
    match e {
        Effect::DealDamage { .. } => true,
        Effect::ForEach { body, .. } => is_damage_step(body),
        _ => false,
    }
}

/// "For each [permanent], bounce / exile / destroy it" as the one removal of all
/// of them, which leaves as a group (`open_leave_group`): Cyclonic Rift, Upheaval,
/// Sunfall.
pub(super) fn one_removal(all: &Selector, body: &Effect) -> Option<Effect> {
    let what = || all.clone();
    match body {
        Effect::Destroy { what: Selector::TriggerSource } => Some(Effect::Destroy { what: what() }),
        Effect::Exile { what: Selector::TriggerSource } => Some(Effect::Exile { what: what() }),
        Effect::Move { what: Selector::TriggerSource, to: ZoneDest::Exile } => Some(Effect::Move { what: what(), to: ZoneDest::Exile }),
        Effect::Move { what: Selector::TriggerSource, to: ZoneDest::Hand(PlayerRef::OwnerOf(it)) }
            if matches!(**it, Selector::TriggerSource) =>
        {
            Some(Effect::Move { what: what(), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) })
        }
        _ => None,
    }
}

impl GameState {
    /// Hold the sweep for a run of damage steps; true when this call opened the
    /// run, whose caller owes [`Self::close_damage_run`].
    pub(super) fn open_damage_run(&mut self) -> bool {
        if self.scratch.damage_run || !self.commander_game() {
            return false;
        }
        self.scratch.damage_run = true;
        true
    }

    /// The run is dealt: sweep once.
    pub(super) fn close_damage_run(&mut self, opened: bool, events: &mut Vec<GameEvent>) {
        if opened {
            self.scratch.damage_run = false;
            self.check_state_based_actions_mid_resolution(events);
        }
    }
}
