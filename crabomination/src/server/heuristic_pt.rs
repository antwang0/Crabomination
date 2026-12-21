//! CR 613.4 — the power and toughness a bot combat heuristic reads.
//!
//! `CardInstance::power()` is printed plus counters and one-shot pumps: no
//! anthems, no equipment, no layer effects. In a Commander game the heuristics
//! read the computed values (two 108-power equipped Thorins read as 3s). The
//! duel keeps the printed read its frozen pools and trained nets were built on.

use crate::card::CardInstance;
use crate::game::GameState;

/// `c`'s power for a heuristic: computed in a Commander game, else printed.
pub(crate) fn power(state: &GameState, c: &CardInstance) -> i32 {
    if state.commander_game()
        && let Some(cp) = state.computed_permanent_on(c)
    {
        return cp.power;
    }
    c.power()
}

/// `c`'s toughness for a heuristic: computed in a Commander game, else printed.
pub(crate) fn toughness(state: &GameState, c: &CardInstance) -> i32 {
    if state.commander_game()
        && let Some(cp) = state.computed_permanent_on(c)
    {
        return cp.toughness;
    }
    c.toughness()
}

#[cfg(test)]
mod tests {
    use crate::game::multi_player_game;

    /// CR 613.4 — Glorious Anthem's +1/+1 is in a Commander game's read and
    /// not in the duel's (the frozen pools' printed read).
    #[test]
    fn cr_613_4_a_commander_game_reads_the_anthem() {
        let mut g = multi_player_game(3);
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.add_card_to_battlefield(0, crate::catalog::glorious_anthem());
        let pt = |g: &crate::game::GameState| {
            let c = g.battlefield_find(bear).unwrap();
            (super::power(g, c), super::toughness(g, c))
        };
        assert_eq!(pt(&g), (2, 2), "no commander: the printed read");
        g.players[1].commanders.push(bear);
        assert_eq!(pt(&g), (3, 3));
    }
}
