//! CR 603.6a — a batch of permanents entering at once is checked against every
//! "whenever another [creature] enters" listener on the battlefield, the
//! newcomers included. The cast gate's stack half: a Doppelgang for X 20 on a
//! Selvala board made 21 Selvalas hearing ~400 entries each, 4,036 triggers to
//! the stack bound (8 seats 32195 game 833). The token count alone was in bounds.

use super::GameState;
use super::types::Target;
use crate::card::{CardId, CardInstance, EventKind, EventScope};
use crate::effect::Effect;

impl GameState {
    /// Entry listeners `src`, controlled by `owner`, carries that hear a
    /// permanent entering under `seat`. Filters aren't read: an upper bound,
    /// for a gate set high.
    fn entry_listeners_on(src: &CardInstance, owner: usize, seat: usize) -> i64 {
        src.definition
            .triggered_abilities
            .iter()
            .filter(|t| {
                t.event.kind == EventKind::EntersBattlefield
                    && match t.event.scope {
                        EventScope::AnyPlayer => true,
                        EventScope::YourControl | EventScope::AnotherOfYours => owner == seat,
                        EventScope::OpponentControl => owner != seat,
                        _ => false,
                    }
            })
            .count() as i64
    }

    /// Triggers `made` tokens from spell `id`, cast by `caster` at `targets`,
    /// queue on entry: each hears the board's listeners, and each token copy
    /// of a listening target hears the whole batch (CR 603.6a).
    pub(crate) fn token_entry_trigger_load(&self, id: CardId, caster: usize, targets: &[Target], made: i64) -> i64 {
        if made < 2 {
            return 0;
        }
        let board: i64 = self.battlefield.iter().map(|c| Self::entry_listeners_on(c, c.controller, caster)).sum();
        let copies = self
            .find_card_anywhere(id)
            .is_some_and(|c| c.definition.effect.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. })));
        let batch = if copies && !targets.is_empty() {
            let per = made / targets.len() as i64;
            targets
                .iter()
                .filter_map(|t| match t {
                    Target::Permanent(p) => self.battlefield_find(*p),
                    _ => None,
                })
                .map(|c| Self::entry_listeners_on(c, caster, caster).saturating_mul(per))
                .fold(0i64, i64::saturating_add)
        } else {
            0
        };
        made.saturating_mul(board.saturating_add(batch))
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Target;

    /// Bug fix (32195 8 seats game 833), CR 603.6a: each token copy of a
    /// listener hears the whole batch it enters with, so the load is quadratic.
    #[test]
    fn token_copies_of_an_entry_listener_hear_their_own_batch() {
        let mut g = crate::game::multi_player_game(3);
        let selvala = g.add_card_to_battlefield(0, crate::catalog::selvala_heart_of_the_wilds());
        let bear = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        let dopp = g.add_card_to_hand(0, crate::catalog::doppelgang());
        assert_eq!(g.token_entry_trigger_load(dopp, 0, &[Target::Permanent(selvala)], 400), 400 * 401);
        assert_eq!(g.token_entry_trigger_load(dopp, 0, &[Target::Permanent(bear)], 400), 400, "only the board's Selvala");
        assert!(400 <= crate::recommend::MAX_STACK_ITEMS / 2 && 400 * 401 > crate::recommend::MAX_STACK_ITEMS / 2);
    }
}
