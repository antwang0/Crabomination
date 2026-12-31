//! CR 704.3 — a state-based action pass checks every condition against one
//! board and performs the results together. The pass destroys permanents
//! before it reaches the player-loss conditions, so a "can't lose" source
//! (Platinum Angel, an opponent's Abyssal Persecutor) or a zero-life waiver
//! dying in the same pass is read here, before anything moves.

use super::{GameEvent, GameState};

/// Per-seat bits taken at the start of a pass: `cant_lose` (CR 104.3d) and
/// `zero_life_waived` (Phyrexian Unlife, CR 704.5a's life half only).
#[derive(Clone, Copy, Default)]
pub(crate) struct LossCover {
    cant_lose: u64,
    zero_life_waived: u64,
}

impl LossCover {
    pub(crate) fn cant_lose(self, seat: usize) -> bool {
        seat < 64 && self.cant_lose & (1 << seat) != 0
    }

    pub(crate) fn zero_life_waived(self, seat: usize) -> bool {
        seat < 64 && self.zero_life_waived & (1 << seat) != 0
    }
}

impl GameState {
    /// The cover of every seat standing on a loss as the pass opens; empty
    /// (two field reads a seat) when no seat is.
    pub(crate) fn loss_cover_at_pass_start(&self) -> LossCover {
        let mut cover = LossCover::default();
        if !self.a_seat_stands_on_a_loss() {
            return cover;
        }
        for i in 0..self.players.len().min(64) {
            if !self.players[i].is_alive() {
                continue;
            }
            if self.player_cant_lose_game(i) {
                cover.cant_lose |= 1 << i;
            }
            if self.effective_life(i) <= 0 && self.player_zero_life_waived(i) {
                cover.zero_life_waived |= 1 << i;
            }
        }
        cover
    }
}

impl GameState {
    /// CR 104.1 / 104.2b — an effect says `winner` wins: the game ends there,
    /// a seat that "can't lose" included (Lich's Mastery's ruling). Only "your
    /// opponents can't win the game" stops it (Platinum Angel, CR 104.3d).
    /// A teammate wins with them (CR 810.8a).
    pub(crate) fn award_win(&mut self, winner: usize, events: &mut Vec<GameEvent>) {
        if self.player_cant_win_game(winner) {
            return;
        }
        for idx in 0..self.players.len() {
            // CR 810.8a — a teammate has won too.
            // CR 801.14 — and one out of range plays on.
            if !self.same_team(idx, winner) && self.player_in_range_of(winner, idx) {
                self.players[idx].eliminated = true;
                self.players[idx].loss_cause.get_or_insert(crate::player::LossCause::Other);
            }
        }
        // The win is immediate, not the next sweep's.
        self.settle_then_sweep_mid_resolution(events);
    }
}
