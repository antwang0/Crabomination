//! Pods: a swing that kills an opponent through every chump block goes to
//! combat before the precombat main's casts and sinks. A 20-spell precombat
//! chain under Panharmonicon + Belladonna Took spent a 3-seat pod's whole
//! action budget with the opponent at 2 life (31941 game 528).

use crate::card::{CardInstance, Keyword};
use crate::game::{AttackTarget, GameState, TurnStep};

/// `seat` is in its precombat main with an empty stack and the greedy
/// declaration ([`super::bot::pick_attacks`]) kills some opponent even if
/// each of that opponent's untapped creatures chumps a different attacker,
/// biggest first. Pods only (a duel keeps its recorded line).
pub(super) fn lethal_swing_first(state: &GameState, seat: usize) -> bool {
    if state.players.len() <= 2
        || state.active_player_idx != seat
        || state.step != TurnStep::PreCombatMain
        || !state.stack.is_empty()
    {
        return false;
    }
    // Cheap prefilter: the seat's whole untapped team can't reach the
    // lowest living opponent's life.
    let reach: i64 = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && !c.tapped && state.computed_is_creature(c))
        .map(|c| i64::from(strike(state, c)))
        .sum();
    let floor = (0..state.players.len())
        .filter(|&q| q != seat && state.players[q].is_alive() && !state.same_team(seat, q))
        .map(|q| i64::from(state.effective_life(q)))
        .min();
    if floor.is_none_or(|f| reach < f) {
        return false;
    }
    let attacks = super::bot::pick_attacks(state, seat);
    let mut defenders: smallvec::SmallVec<[usize; 8]> =
        attacks.iter().filter_map(|a| if let AttackTarget::Player(d) = a.target { Some(d) } else { None }).collect();
    defenders.sort_unstable();
    defenders.dedup();
    defenders.into_iter().any(|d| {
        if state.player_cant_lose_game(d) || !state.players.get(d).is_some_and(|p| p.is_alive()) {
            return false;
        }
        let mut hits: smallvec::SmallVec<[i64; 16]> = attacks
            .iter()
            .filter(|a| a.target == AttackTarget::Player(d))
            .filter_map(|a| state.battlefield.find_by_id(a.attacker))
            .filter(|c| !c.has_keyword(&Keyword::Infect) && !state.combat_damage_prevented_for_dealer(c.id))
            .map(|c| i64::from(strike(state, c)))
            .collect();
        hits.sort_unstable_by(|a, b| b.cmp(a));
        let chumps = state
            .battlefield
            .iter()
            .filter(|c| state.same_team(c.controller, d) && !c.tapped && state.computed_is_creature(c))
            .count();
        let through: i64 = hits.iter().skip(chumps).sum();
        through > 0 && through >= i64::from(state.effective_life(d))
    })
}

/// `c`'s combat damage, at most: computed power, twice with double strike.
fn strike(state: &GameState, c: &CardInstance) -> i32 {
    let power = state.computed_permanent(c.id).map_or(0, |cp| cp.power).max(0);
    if c.has_keyword(&Keyword::DoubleStrike) { power.saturating_mul(2) } else { power }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{GameAction, multi_player_game};
    use crate::server::bot::{Bot, HeuristicBot};

    /// Bug fix (31941 3 seats game 528): with an opponent dead to the swing
    /// through every chump, the seat goes to combat before its main-phase
    /// plays; one chump too many and it plays its land as before.
    #[test]
    fn a_pod_seat_swings_before_casting_when_the_swing_is_lethal_through_chumps() {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.players[1].life = 4;
        for _ in 0..3 {
            let b = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
            g.clear_sickness(b);
        }
        g.add_card_to_hand(0, crate::catalog::forest());
        g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        assert!(lethal_swing_first(&g, 0), "3 bears into 1 chump: 4 through, at 4 life");
        assert!(matches!(HeuristicBot::new().next_action(&g, 0), Some(GameAction::PassPriority)));
        g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        assert!(!lethal_swing_first(&g, 0), "two chumps leave 2 through");
        assert!(matches!(HeuristicBot::new().next_action(&g, 0), Some(GameAction::PlayLand(_))));
    }
}
