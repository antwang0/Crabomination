//! CR 603.2 — an end-step "a token for each +1/+1 counter you put on creatures
//! this turn" (Iridescent Hornbeetle) is sized by every counter the turn's
//! actions put: priced on the action that adds them, not at the end step.

use crate::card::{EventKind, EventScope};
use crate::effect::{Effect, Value};
use crate::game::types::{GameAction, TurnStep};
use crate::game::GameState;

fn per_put(e: &Effect) -> bool {
    matches!(e, Effect::CreateToken { count: Value::PlusOneCountersPutOnYourCreaturesThisTurn(_), .. })
}

/// The tokens `seat`'s end-step per-counter mints would make now.
fn pending(state: &GameState, seat: usize) -> i64 {
    let end = EventKind::StepBegins(TurnStep::End);
    state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| c.definition.triggered_abilities.iter().map(move |t| (c.id, t)))
        .filter(|(_, t)| t.event.kind == end && t.event.scope == EventScope::YourControl && t.effect.any_nested(&per_put))
        .map(|(id, t)| {
            let ctx = crate::game::effects::EffectContext::for_trigger(id, seat, None, 0);
            state.effect_token_estimate(&t.effect, &ctx)
        })
        .fold(0i64, i64::saturating_add)
}

/// `seat`'s `action` (settled as `settled` when the bot already played it)
/// grows its pending end-step per-counter mint past
/// [`crate::recommend::BOARD_GATE`]: Chatterfang's Squirrel sacrifices under
/// Mazirek put a counter on ~80 creatures each, 972 Insects at Iridescent
/// Hornbeetle's end step (8 seats 32240 game 263). Commander seats only.
pub(crate) fn outgrows_board(state: &GameState, seat: usize, action: &GameAction, settled: Option<&GameState>) -> bool {
    if matches!(
        action,
        GameAction::PassPriority
            | GameAction::SubmitDecision(_)
            | GameAction::DeclareAttackers(_)
            | GameAction::DeclareBlockers(_)
            | GameAction::PlayLand(_)
    ) || state.active_player_idx != seat
        || state.players.get(seat).is_none_or(|p| p.commanders.is_empty())
        || state.step == TurnStep::End
        || state.step == TurnStep::Cleanup
    {
        return false;
    }
    let before = pending(state, seat);
    if !state.battlefield.iter().any(|c| {
        c.controller == seat && c.definition.triggered_abilities.iter().any(|t| t.effect.any_nested(&per_put))
    }) {
        return false;
    }
    let mut post = match settled {
        Some(g) => g.clone(),
        None => match GameState::accept_on(state, action.clone()) {
            Some(g) => g,
            None => return false,
        },
    };
    super::loop_hazard::drain(&mut post, &super::bot::EvalWeights::default());
    let after = pending(&post, seat);
    after > before && post.battlefield.len() as i64 + after > crate::recommend::BOARD_GATE as i64
}

#[cfg(test)]
mod tests {
    use crate::mana::Color;
    use crate::catalog;
    use crate::game::multi_player_game;
    use crate::game::types::{GameAction, TurnStep};

    /// CR 603.2 — Pledge of Unity's counter on each of 21 creatures is 21
    /// Insects at Iridescent Hornbeetle's end step: held on a board ten short
    /// of the gate, cast on an empty one (8 seats 32240 game 263: 972 Insects).
    #[test]
    fn a_counter_spell_under_a_hornbeetle_stops_at_the_board_gate() {
        let mut g = multi_player_game(4);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, catalog::iridescent_hornbeetle());
        for _ in 0..20 {
            g.add_card_to_battlefield(0, catalog::grizzly_bears());
        }
        let pledge = g.add_card_to_hand(0, catalog::pledge_of_unity());
        g.players[0].mana_pool.add(Color::Green, 2);
        g.players[0].mana_pool.add(Color::White, 1);
        let cast =
            GameAction::CastSpell { card_id: pledge, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        assert!(!super::outgrows_board(&g, 0, &cast, None), "21 Insects fit");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 10 {
            g.add_card_to_battlefield(1, catalog::forest());
        }
        assert!(super::outgrows_board(&g, 0, &cast, None));
        g.active_player_idx = 1;
        assert!(!super::outgrows_board(&g, 0, &cast, None), "not my end step");
    }
}
