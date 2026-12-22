//! CR 805.10b — the bot side of a team's one combined attack: each member's
//! creatures are picked as if the turn were theirs alone, then declared
//! together by whichever member the engine asks.

use crate::game::types::Attack;
use crate::game::{GameAction, GameState};

/// The merged declaration, `pick` answering for one seat on a state where it
/// is the only active player. A union the engine refuses (a cap, "attacks
/// alone") falls back to one member's attack over the other's forced one.
pub(super) fn pick(state: &GameState, mut pick: impl FnMut(&GameState, usize) -> Vec<Attack>) -> Vec<Attack> {
    let ok = |a: &[Attack]| state.would_accept(GameAction::DeclareAttackers(a.to_vec()));
    let mut full = Vec::new();
    let mut forced = Vec::new();
    for seat in state.active_team_members() {
        let mut solo = state.clone();
        solo.shared_team_turns = false;
        solo.active_player_idx = seat;
        solo.priority.player_with_priority = seat;
        full.push(pick(&solo, seat));
        forced.push(super::bot::forced_attacks(&solo));
    }
    let union = full.concat();
    if ok(&union) {
        return union;
    }
    for lead in 0..full.len() {
        let mixed: Vec<Attack> =
            (0..full.len()).flat_map(|i| if i == lead { full[i].clone() } else { forced[i].clone() }).collect();
        if ok(&mixed) {
            return mixed;
        }
    }
    let all_forced = forced.concat();
    if ok(&all_forced) { all_forced } else { Vec::new() }
}
