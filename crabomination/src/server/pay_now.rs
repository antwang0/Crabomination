//! When to pay a cost offered "any time you could cast an instant" (`game/pay_now.rs`).

use crate::game::types::{DelayedKind, TurnStep};
use crate::game::{GameAction, GameState};

/// "Unless they pay before that step": out of idle mana, or as the last chance. A shield bought for the
/// turn (Guardian Angel): once blocks are in, or in answer to something on the stack.
pub(super) fn pick_pay_now(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.delayed_triggers.is_empty() {
        return None;
    }
    let mine = state.active_player_idx == seat;
    let idle = state.stack.is_empty()
        && match state.step {
            TurnStep::PostCombatMain | TurnStep::Upkeep => mine,
            TurnStep::End => true,
            _ => false,
        };
    let shield = !state.stack.is_empty() || (state.step == TurnStep::DeclareBlockers && state.blockers_declared());
    state.pay_now_offers(seat).into_iter().find_map(|(i, source, _)| {
        let wanted = if state.delayed_triggers[i].kind == DelayedKind::OfferedThisTurn { shield } else { idle };
        let action = GameAction::PayNow { source, index: i as u32 };
        (wanted && state.would_accept(action.clone())).then_some(action)
    })
}
