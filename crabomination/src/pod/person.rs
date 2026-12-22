//! `CRAB_POD_PERSON=<n>`: the pod's first `n` seats are flagged as people
//! (`Player::manual_mana`) while their actions run, so every question only a
//! person is asked (`game/rehearsal.rs`) comes up and is answered by a bot. A
//! sweep tool; pair it with `CRAB_POD_FUZZ` for random answers.

use crate::game::types::GameEvent;
use crate::game::{GameAction, GameError, GameState};

pub(super) fn seats() -> usize {
    static SEATS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *SEATS.get_or_init(|| std::env::var("CRAB_POD_PERSON").ok().and_then(|s| s.parse().ok()).unwrap_or(0))
}

fn flag(g: &mut GameState, people: usize, on: bool) {
    for p in g.players.iter_mut().take(people) {
        p.manual_mana = on;
    }
}

/// Run `action` with the first `people` seats asked everything. A person taps
/// their own lands and a bot doesn't, so a refused one is retried as a bot's, from
/// the state before it (a refused answer spends its question); the flag is off
/// between actions, where the bots probe theirs.
pub(super) fn perform(g: &mut GameState, action: GameAction, people: usize) -> Result<Vec<GameEvent>, GameError> {
    if people == 0 {
        return g.perform_action(action);
    }
    let before = g.clone();
    flag(g, people, true);
    let asked = g.perform_action(action.clone());
    flag(g, people, false);
    asked.or_else(|_| {
        *g = before;
        g.perform_action(action)
    })
}
