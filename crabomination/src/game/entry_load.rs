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
    pub(crate) fn entry_listeners_on(src: &CardInstance, owner: usize, seat: usize) -> i64 {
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

impl GameState {
    /// Tokens one more devoured victim mints later (CR 702.82a): `per_each`'s
    /// +1/+1 counters on `source`, each read by its "for each +1/+1 counter"
    /// mint, under `p`'s counter and token doublers. Mycoloth devoured ~50
    /// Saprolings under Doubling Season and Parallel Lives — 211 counters, 844
    /// Saprolings at the next upkeep (8 seats 32224 game 275).
    pub(crate) fn counter_fed_mint(&self, p: usize, source: Option<CardId>, per_each: &Effect) -> i64 {
        use crate::card::CounterType;
        use crate::effect::{Selector, Value};
        let Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::Const(k) } = per_each
        else {
            return 0;
        };
        let Some(src) = source.and_then(|s| self.find_card_anywhere(s)) else { return 0 };
        let per_counter = |e: &Effect| {
            matches!(e, Effect::CreateToken { count: Value::CountersOn { what, kind: CounterType::PlusOnePlusOne }, .. }
                if matches!(**what, Selector::This))
        };
        let mints = src.definition.triggered_abilities.iter().filter(|t| t.effect.any_nested(&per_counter)).count() as i64;
        if mints == 0 || *k <= 0 {
            return 0;
        }
        let counters = i64::from(self.scaled_counter_count_on(src.id, CounterType::PlusOnePlusOne, *k as u32));
        mints.saturating_mul(counters).saturating_mul(i64::from(self.scaled_token_count(p, 1, true)))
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
        const { assert!(400 <= crate::recommend::MAX_STACK_ITEMS / 2 && 400 * 401 > crate::recommend::MAX_STACK_ITEMS / 2) };
    }

    /// Bug fix (8 seats 32224 game 275), CR 702.82a: a headless Mycoloth's
    /// devour stops where its next upkeep's Saprolings would pass the gate.
    #[test]
    fn devour_into_a_per_counter_mint_stops_at_the_board_gate() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
        for _ in 0..300 {
            let s = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
            g.battlefield_find_mut(s).unwrap().is_token = true;
        }
        let myco = g.add_card_to_battlefield(0, crate::catalog::mycoloth());
        let devour = g.find_card_anywhere(myco).unwrap().definition.as_enters_effect.clone().expect("devour");
        let ctx = crate::game::effects::EffectContext::for_trigger(myco, 0, None, 0);
        g.players[0].wants_ui = true;
        g.run_effect(&devour, &ctx, &mut Vec::new()).expect("devour");
        let free = match g.suspend_signal.as_ref().map(|s| &s.0) {
            Some(crate::decision::Decision::ChooseCards { value: crate::decision::PickValue::Free(n), .. }) => i64::from(*n),
            other => panic!("{other:?}"),
        };
        // Each victim: 2 counters, doubled, each a Saproling doubled twice.
        let board = g.battlefield.len() as i64;
        assert!(free > 0 && free < 300, "a small devour still happens: {free}");
        assert!(board - free + free * 16 <= crate::recommend::BOARD_GATE as i64, "{free} free on a {board} board");
    }
}
