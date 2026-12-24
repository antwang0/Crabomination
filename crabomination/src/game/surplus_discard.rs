//! Pods: a bot told to "discard any number of cards" (Cavalier of Flame, Rites
//! of Spring) discarded none. It parts with the lands it no longer needs. Duels
//! keep the empty answer.

use super::GameState;
use crate::card::CardId;
use crate::decision::DeciderKind;

/// Lands a pod seat wants between its board and its hand.
const LANDS_WANTED: usize = 7;

impl GameState {
    /// The lands among `candidates` bot seat `p` holds past its next drop and
    /// [`LANDS_WANTED`], at most `cap`; none for a duel or a scripted seat.
    pub(crate) fn surplus_discards(&self, p: usize, candidates: &[(CardId, String)], cap: Option<u32>) -> Vec<CardId> {
        if !self.commander_game() || !matches!(self.decider.kind(), DeciderKind::Auto) {
            return Vec::new();
        }
        let is_land = |id: CardId| self.players[p].hand.iter().any(|c| c.id == id && c.definition.is_land());
        let out = self.battlefield.iter().filter(|c| c.controller == p && c.definition.is_land()).count();
        let held = self.players[p].hand.iter().filter(|c| c.definition.is_land()).count();
        let spare = held.saturating_sub(LANDS_WANTED.saturating_sub(out).max(1));
        candidates
            .iter()
            .map(|(id, _)| *id)
            .filter(|&id| is_land(id))
            .take(spare.min(cap.map_or(usize::MAX, |n| n as usize)))
            .collect()
    }
}
