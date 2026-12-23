//! "If it attacked or blocked since your last upkeep" (the two Wiitigos):
//! this turn's combat is on the creatures already; an earlier turn's is noted
//! here as it ends, only while something that asks is on the battlefield.

use super::GameState;
use crate::card::{CardId, CardInstance};
use crate::effect::StaticEffect;

/// One creature's combat on one turn. Written once a turn at most.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct CombatNote {
    pub card: CardId,
    pub turn: u32,
    pub attacked: bool,
    pub blocked: bool,
    pub was_blocked: bool,
}

impl GameState {
    fn combat_is_remembered(&self) -> bool {
        self.battlefield.iter().any(|c| self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::RemembersCombat)))
    }

    /// The blocks of the ending turn are about to be cleared: who was blocked in them.
    pub(crate) fn keep_blocked_for_history(&mut self) {
        if self.combat_is_remembered() {
            let ids: Vec<CardId> = self.blocks_declared_this_turn.iter().map(|(_, a)| *a).collect();
            self.blocks_noted_at_cleanup.extend(ids);
        }
    }

    /// The turn before this one is over: note who fought in it.
    pub(crate) fn note_combat_history(&mut self) {
        if self.combat_is_remembered() {
            let turn = self.turn_number.saturating_sub(1);
            let notes: Vec<CombatNote> = self
                .battlefield
                .iter()
                .map(|c| CombatNote {
                    card: c.id,
                    turn,
                    attacked: c.attacked_this_turn,
                    blocked: c.blocked_this_turn,
                    was_blocked: self.blocks_noted_at_cleanup.contains(&c.id),
                })
                .filter(|n| n.attacked || n.blocked || n.was_blocked)
                .collect();
            if !notes.is_empty() {
                self.combat_history.extend(notes);
            }
        } else if !self.combat_history.is_empty() {
            self.combat_history.clear();
        }
        if !self.blocks_noted_at_cleanup.is_empty() {
            self.blocks_noted_at_cleanup.clear();
        }
    }

    /// `R::InCombatSinceYourLastUpkeep` for `seat`'s last upkeep.
    pub(crate) fn in_combat_since_last_upkeep(
        &self,
        card: &CardInstance,
        seat: usize,
        (attacked, blocked, was_blocked): (bool, bool, bool),
    ) -> bool {
        (attacked && card.attacked_this_turn)
            || (blocked && card.blocked_this_turn)
            || (was_blocked && self.blocks_declared_this_turn.iter().any(|(_, a)| *a == card.id))
            || self.combat_history.iter().any(|n| {
                n.card == card.id
                    // Every combat of the turn that held the last upkeep came after it.
                    && n.turn >= self.players[seat].last_turn_ended
                    && ((attacked && n.attacked) || (blocked && n.blocked) || (was_blocked && n.was_blocked))
            })
    }
}
