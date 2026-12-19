//! CR 603.10a — a counter hoard under a "whenever a creature you control
//! leaves, a token per counter on it" trigger (The Ooze): moving the hoard
//! onto one creature hands its death to whoever can kill it.

use crate::card::{CardId, CounterType, EventKind, EventScope};
use crate::effect::{Effect, Selector, Value};
use crate::game::GameState;

/// `source`'s optional body moves its own +1/+1 counters onto a creature
/// (The Ozolith) and `seat`'s per-counter leave mint would carry the board
/// past [`crate::recommend::BOARD_GATE`] when that creature leaves: an
/// opponent's bounce of an Ozolith-fed Kami under The Ooze and Doubling Season
/// made 932 Mutagens (8 seats 32138 game 342; 32136 game 1533, 980).
pub(super) fn counter_move_outgrows_board(state: &GameState, seat: usize, source: CardId, body: &Effect) -> bool {
    if !body.any_nested(&|e| matches!(e, Effect::MoveAllCounters { from: Selector::This, .. })) {
        return false;
    }
    let Some(n) = state.battlefield_find(source).map(|c| c.counter_count(CounterType::PlusOnePlusOne)) else {
        return false;
    };
    let per_counter = |e: &Effect| {
        matches!(e, Effect::CreateToken { count: Value::CountersOn { what, kind: CounterType::PlusOnePlusOne }, .. }
            if matches!(**what, Selector::TriggerSource))
    };
    let minters = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| c.definition.triggered_abilities.iter())
        .filter(|t| {
            matches!(t.event.kind, EventKind::PermanentLeavesBattlefield | EventKind::CreatureDied)
                && matches!(t.event.scope, EventScope::YourControl | EventScope::AnotherOfYours)
                && t.effect.any_nested(&per_counter)
        })
        .count() as i64;
    // The move puts the counters (CR 122.5): Doubling Season, Shang-Chi and
    // Branching Evolution scale them on the creature it picks.
    let placed = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && state.computed_is_creature(c))
        .map(|c| state.scaled_counter_count_on(c.id, CounterType::PlusOnePlusOne, n))
        .max()
        .unwrap_or(n);
    let made = minters.saturating_mul(i64::from(state.scaled_token_count(seat, placed, false)));
    // An end-step "token per +1/+1 counter you put this turn" reads the move
    // too: The Ozolith's hoard under Innkeeper's Talent left 976 Insects for
    // Iridescent Hornbeetle (6 seats 32151 game 228).
    let end = EventKind::StepBegins(crate::game::types::TurnStep::End);
    let per_put = |e: &Effect| matches!(e, Effect::CreateToken { count: Value::PlusOneCountersPutOnYourCreaturesThisTurn(_), .. });
    let end_step: i64 = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| c.definition.triggered_abilities.iter().map(move |t| (c.id, t)))
        .filter(|(_, t)| t.event.kind == end && t.event.scope == EventScope::YourControl && t.effect.any_nested(&per_put))
        .map(|(id, t)| {
            let ctx = crate::game::effects::EffectContext::for_trigger(id, seat, None, 0);
            state.effect_token_estimate(&t.effect, &ctx).saturating_add(i64::from(state.scaled_token_count(seat, placed, true)))
        })
        .fold(0i64, i64::saturating_add);
    let made = made.saturating_add(end_step);
    n > 0 && state.battlefield.len() as i64 + made > crate::recommend::BOARD_GATE as i64
}

#[cfg(test)]
mod tests {
    use crate::catalog;
    use crate::decision::OptionalKind;
    use crate::game::multi_player_game;
    use crate::server::bot::{EvalWeights, decide_optional_trigger};

    /// CR 603.10a — The Ozolith's 100 counters land as 200 under Doubling
    /// Season, 400 Mutagens the moment their creature leaves: the move is
    /// declined on a board that can't hold them, taken on an empty one.
    #[test]
    fn an_ozolith_hoard_under_the_ooze_stays_put_on_a_crowded_board() {
        let mut g = multi_player_game(4);
        let oz = g.add_card_to_battlefield(0, catalog::the_ozolith());
        g.battlefield_find_mut(oz).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 100);
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.add_card_to_battlefield(0, catalog::doubling_season());
        let ask = "Move all counters onto target creature?";
        let body = crate::server::bot::optional_trigger_def(&g, oz)
            .and_then(|d| crate::server::bot::optional_trigger_body(d, ask))
            .cloned()
            .unwrap();
        g.add_card_to_battlefield(0, catalog::the_ooze());
        assert!(!super::counter_move_outgrows_board(&g, 0, oz, &body), "400 fit an empty board");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 300 {
            g.add_card_to_battlefield(1, catalog::forest());
        }
        assert!(super::counter_move_outgrows_board(&g, 0, oz, &body));
        assert!(!decide_optional_trigger(&g, 0, oz, &OptionalKind::MayBody, ask, &EvalWeights::default(), false));
    }

    /// CR 122.5 — moved counters are put, so Iridescent Hornbeetle's end step
    /// mints an Insect for each (6 seats 32151 game 228: 976).
    #[test]
    fn an_ozolith_hoard_under_a_hornbeetle_stays_put_on_a_crowded_board() {
        let mut g = multi_player_game(4);
        let oz = g.add_card_to_battlefield(0, catalog::the_ozolith());
        g.battlefield_find_mut(oz).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 300);
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let ask = "Move all counters onto target creature?";
        let body = crate::server::bot::optional_trigger_def(&g, oz)
            .and_then(|d| crate::server::bot::optional_trigger_body(d, ask))
            .cloned()
            .unwrap();
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 200 {
            g.add_card_to_battlefield(1, catalog::forest());
        }
        assert!(!super::counter_move_outgrows_board(&g, 0, oz, &body), "no minter");
        g.add_card_to_battlefield(0, catalog::iridescent_hornbeetle());
        assert!(super::counter_move_outgrows_board(&g, 0, oz, &body));
    }
}
