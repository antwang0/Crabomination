//! A card with suspend and no mana cost (Wheel of Fate, Ancestral Vision,
//! Living End) can only be cast by suspending it (CR 702.62a), and no bot
//! path suspended anything — Wheel of Fate was never played in 300 four-seat
//! pods (seed 10130, card census). The bot suspends such a card as soon as
//! it can; a castable card with suspend is left to the cast enumeration.

use crate::card::Keyword;
use crate::game::GameState;
use crate::game::types::GameAction;

/// The first accepted suspend of a hand card that has no mana cost. `None`
/// without one in hand — a hand walk, so the common case costs nothing more.
pub(super) fn pick_suspend_only(state: &GameState, seat: usize) -> Option<GameAction> {
    state.players[seat]
        .hand
        .iter()
        .filter(|c| {
            c.definition.cost.symbols.is_empty()
                && c.definition.keywords.iter().any(|k| matches!(k, Keyword::Suspend(..)))
        })
        .map(|c| GameAction::Suspend { card_id: c.id })
        .find(|a| state.would_accept(a.clone()))
}

/// Suspend X (Aeon Chronicler — N = 0 with an {X} in the cost) with mana the
/// bot would otherwise leave idle: the largest accepted X up to
/// [`SUSPEND_X_CAP`] (each X is a time counter and, for Aeon Chronicler, a
/// card drawn on the way in). `None` without such a card in hand.
pub(super) fn pick_suspend_x(state: &GameState, seat: usize) -> Option<GameAction> {
    let card = state.players[seat].hand.iter().find(|c| {
        c.definition.keywords.iter().any(|k| matches!(k, Keyword::Suspend(0, cost) if cost.has_x()))
    })?;
    (1..=SUSPEND_X_CAP)
        .rev()
        .map(|x_value| GameAction::SuspendX { card_id: card.id, x_value })
        .find(|a| state.would_accept(a.clone()))
}

/// The largest X [`pick_suspend_x`] tries: past four turns of counters a
/// suspended card is out of the game too long to matter.
const SUSPEND_X_CAP: u32 = 4;

/// CR 702.139a — the companion this seat's deck may have, with {3} nothing else wants. No bot ever
/// called one. Only a companion the deck was judged for (`PlayerCold::companions`).
pub(super) fn pick_companion(state: &GameState, seat: usize) -> Option<GameAction> {
    state.players[seat]
        .companions
        .iter()
        .flatten()
        .map(|&id| GameAction::CompanionToHand(id))
        .find(|a| state.would_accept(a.clone()))
}

/// CR 702.37e — a morph whose cost has an {X} (Warbreak Trumpeter), turned up with idle mana for the
/// largest it buys. `TurnFaceUp` alone is X = 0.
pub(super) fn pick_turn_up_for_x(state: &GameState, seat: usize) -> Option<GameAction> {
    let has_x = |k: &Keyword| matches!(k, Keyword::Morph(m) | Keyword::Megamorph(m) | Keyword::Disguise(m) if m.has_x());
    let card = state.battlefield.iter().find(|c| {
        c.controller == seat && c.face_down && c.face_up_def.as_ref().is_some_and(|d| d.keywords.iter().any(has_x))
    })?;
    (1..=TURN_UP_X_CAP)
        .rev()
        .map(|x_value| GameAction::TurnFaceUpForX { card_id: card.id, x_value })
        .find(|a| state.would_accept(a.clone()))
}

const TURN_UP_X_CAP: u32 = 8;

#[cfg(test)]
mod tests {
    use super::*;

    /// CR 702.139a — a bot with {3} to spare calls the companion its deck allows, once.
    #[test]
    fn a_bot_calls_its_companion() {
        let mut g = crate::game::two_player_game();
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let id = g.add_card_to_sideboard(0, crate::catalog::lurrus_of_the_dream_den());
        g.players[0].mana_pool.add_colorless(6);
        assert_eq!(pick_companion(&g, 0), None, "no deck was judged");
        g.players[0].companions = Some(vec![id]);
        let call = pick_companion(&g, 0).expect("called");
        g.perform_action(call).unwrap();
        assert!(g.players[0].hand.iter().any(|c| c.id == id));
        assert_eq!(pick_companion(&g, 0), None);
    }

    /// CR 702.37e — Warbreak Trumpeter ({X}{X}{R}) comes up for the Goblins its mana buys.
    #[test]
    fn a_bot_turns_up_a_morph_for_x() {
        let mut g = crate::game::two_player_game();
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let id = g.add_card_to_hand(0, crate::catalog::warbreak_trumpeter());
        g.players[0].mana_pool.add_colorless(3);
        g.perform_action(GameAction::CastFaceDown { card_id: id }).unwrap();
        crate::game::drain_stack(&mut g);
        g.players[0].mana_pool.add(Color::Red, 5);
        assert_eq!(pick_turn_up_for_x(&g, 0), Some(GameAction::TurnFaceUpForX { card_id: id, x_value: 2 }));
    }
    use crate::game::types::TurnStep;
    use crate::mana::Color;

    /// CR 702.62a — Wheel of Fate has no mana cost, so suspending it is the
    /// only way to cast it: the bot does, once it can pay {1}{R}.
    #[test]
    fn a_suspend_only_card_is_suspended() {
        let mut g = crate::game::two_player_game();
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let wheel = g.add_card_to_hand(0, crate::catalog::wheel_of_fate());
        g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        assert_eq!(pick_suspend_only(&g, 0), None, "no mana");
        g.players[0].mana_pool.add(Color::Red, 2);
        assert!(matches!(pick_suspend_only(&g, 0), Some(GameAction::Suspend { card_id }) if card_id == wheel));
    }

    /// CR 702.62a — Suspend X: the bot names the largest X its mana pays for
    /// ({X}{3}{U} with six mana is X = 2), and nothing without the {3}{U}.
    #[test]
    fn suspend_x_takes_the_largest_affordable_x() {
        let mut g = crate::game::two_player_game();
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let aeon = g.add_card_to_hand(0, crate::catalog::aeon_chronicler());
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.players[0].mana_pool.add_colorless(3);
        assert_eq!(pick_suspend_x(&g, 0), None, "X can't be 0");
        g.players[0].mana_pool.add_colorless(2);
        assert_eq!(pick_suspend_x(&g, 0), Some(GameAction::SuspendX { card_id: aeon, x_value: 2 }));
    }
}
