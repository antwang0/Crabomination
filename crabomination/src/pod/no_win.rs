//! A pod bound for boards no seat can win: every living seat "can't lose the
//! game" (two Heralds of Eternal Dawn, Platinum Angels on both sides), so no
//! seat can be eliminated and none can win (`player_cant_win_game` mirrors
//! it). The rules let such a game run until something changes; the simulator
//! stops it as an action cap once the lock has held for `NO_WIN_LOCK_TURNS`
//! turns in a row (seed 30530, 4 seats, game 538 ran 756 s to the cap).

use crate::game::GameState;

/// Consecutive turns a no-seat-can-win lock may hold before the pod calls it.
pub(crate) const NO_WIN_LOCK_TURNS: u32 = 30;

/// True when two or more seats are alive and every one of them can't lose.
pub(crate) fn no_seat_can_win(g: &GameState) -> bool {
    let mut alive = 0;
    for (seat, p) in g.players.iter().enumerate() {
        if !p.is_alive() {
            continue;
        }
        if !g.player_cant_lose_game(seat) {
            return false;
        }
        alive += 1;
    }
    alive >= 2
}

/// The per-game lock watch: sample once per turn, count the streak.
#[derive(Default)]
pub(crate) struct NoWinWatch {
    turn: u32,
    streak: u32,
}

impl NoWinWatch {
    /// Feed the state after an action; true once the lock has held long enough.
    pub(crate) fn locked(&mut self, g: &GameState) -> bool {
        if g.turn_number == self.turn {
            return false;
        }
        self.turn = g.turn_number;
        self.streak = if no_seat_can_win(g) { self.streak + 1 } else { 0 };
        self.streak >= NO_WIN_LOCK_TURNS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    /// CR 104.3d — with both seats unable to lose, neither can win; the watch
    /// fires only after the lock has held for `NO_WIN_LOCK_TURNS` turns, and a
    /// broken lock resets it.
    #[test]
    fn a_two_herald_board_is_called_after_the_streak() {
        let mut g = crate::game::two_player_game();
        let h0 = g.add_card_to_battlefield(0, catalog::herald_of_eternal_dawn());
        assert!(!no_seat_can_win(&g), "one Herald: its opponent can still lose");
        g.add_card_to_battlefield(1, catalog::herald_of_eternal_dawn());
        assert!(no_seat_can_win(&g));
        let mut w = NoWinWatch::default();
        for t in 1..NO_WIN_LOCK_TURNS {
            g.turn_number = t;
            assert!(!w.locked(&g), "turn {t}");
        }
        g.remove_to_graveyard_with_triggers(h0);
        g.turn_number = NO_WIN_LOCK_TURNS;
        assert!(!w.locked(&g), "the lock broke");
        let _ = g.add_card_to_battlefield(0, catalog::herald_of_eternal_dawn());
        for t in 0..NO_WIN_LOCK_TURNS {
            g.turn_number = NO_WIN_LOCK_TURNS + 1 + t;
            let fired = w.locked(&g);
            assert_eq!(fired, t + 1 == NO_WIN_LOCK_TURNS, "turn offset {t}");
        }
    }
}
