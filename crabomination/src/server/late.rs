//! Latecomers: someone takes a bot's seat in a match that is being played
//! ([`ClientMsg::TakeSeat`]), and has it to its end as if they had begun it:
//! they can drop and come back, and play again at the table. The table's host
//! can say no to it ([`TableSettings::no_latecomers`]).
//!
//! [`ClientMsg::TakeSeat`]: crate::net::ClientMsg::TakeSeat
//! [`TableSettings::no_latecomers`]: crate::net::TableSettings::no_latecomers

use std::sync::atomic::{AtomicU32, Ordering};

use super::SeatChannel;
use crate::game::GameState;
use crate::look::Look;

/// Someone who comes to play for the bot in `seat`.
pub struct Latecomer {
    pub seat: usize,
    pub name: String,
    pub look: Look,
    /// What gets the seat back if they lose the connection.
    pub token: String,
    pub channel: SeatChannel,
}

/// How a match stands, for those who aren't in it.
#[derive(Debug, Default)]
pub struct Pulse {
    turn: AtomicU32,
    /// The seats that are out of the game, a bit each.
    out: AtomicU32,
}

impl Pulse {
    pub(super) fn note(&self, state: &GameState) {
        let out = |bits, (seat, player): (usize, &crate::player::Player)| bits | u32::from(player.eliminated) << seat;
        self.turn.store(state.turn_number, Ordering::Relaxed);
        self.out.store(state.players.iter().enumerate().fold(0, out), Ordering::Relaxed);
    }

    /// The turn it is in; 0 before it has begun.
    pub fn turn(&self) -> u32 {
        self.turn.load(Ordering::Relaxed)
    }

    pub fn is_out(&self, seat: usize) -> bool {
        self.out.load(Ordering::Relaxed) >> seat & 1 == 1
    }
}
