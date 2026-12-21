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

/// CR 903.10a / 702.4b — commander damage an unblocked hit of `c` deals: a
/// double striker deals its power twice. Reyav, Master Smith's granted double
/// strike (8 + 8) was read as 8, so a 21st point went unblocked at 987 life
/// (4 seats 32733 g2073, an all-lose draw under Abyssal Persecutor).
pub(crate) fn commander_hit(state: &GameState, c: &CardInstance, power: i32) -> u32 {
    let double = match state.computed_permanent_on(c) {
        Some(cp) => crate::card::KeywordSlice::has_kw(cp.keywords(), &crate::card::Keyword::DoubleStrike),
        None => c.has_keyword(&crate::card::Keyword::DoubleStrike),
    };
    (power.max(0) as u32).saturating_mul(if double { 2 } else { 1 })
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
