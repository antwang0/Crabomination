//! When to feed a spell its own ability from the stack (`game/stack_borne.rs`).

use crate::effect::Effect;
use crate::game::types::{StackItem, Target};
use crate::game::{GameAction, GameState};

/// Lightning Storm: turned away when it is about to hit this seat or its board, or fed when that finishes its target.
pub(super) fn pick_stack_borne(state: &GameState, seat: usize) -> Option<GameAction> {
    let StackItem::Spell { card, target, .. } = state.stack.last()? else { return None };
    if card.definition.activated_abilities.is_empty() || !matches!(card.definition.effect, Effect::DealDamage { .. }) {
        return None;
    }
    let damage = 3 + card.counter_count(crate::card::CounterType::Charge) as i32;
    let wanted = match target {
        Some(Target::Player(p)) if state.same_team(*p, seat) => true,
        Some(Target::Player(p)) => {
            let life = state.players[*p].life;
            life > damage && life <= damage + 2
        }
        Some(Target::Permanent(id)) => state.battlefield_find(*id).is_some_and(|c| state.same_team(c.controller, seat)),
        None => false,
    };
    if !wanted {
        return None;
    }
    state.stack_borne_actions(state, seat).into_iter().next().map(|(action, ..)| action)
}
