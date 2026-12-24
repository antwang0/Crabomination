//! "Why can't I play this?": the engine's refusal of a hand card, in words for
//! the player holding it (`ClientView::why_not`).

use crate::card::CardId;
use crate::game::{GameError, GameState};

/// Why `seat` can't play each of `refused` right now.
pub(super) fn reasons(state: &GameState, seat: usize, refused: &[(CardId, GameError)]) -> Vec<(CardId, String)> {
    refused.iter().filter_map(|(id, why)| Some((*id, reason(state, seat, *id, why)?))).collect()
}

fn reason(state: &GameState, seat: usize, card: CardId, why: &GameError) -> Option<String> {
    let def = &state.players[seat].hand.iter().find(|c| c.id == card)?.definition;
    Some(match why {
        // One line for a land and a spell alike; a player who has played a
        // game knows it as "sorcery speed", and a new one doesn't.
        GameError::SorcerySpeedOnly => "Only in your own main phase, with nothing on the stack".into(),
        // It found no target of its own accord, so there is none.
        GameError::TargetRequired
        | GameError::InvalidTarget
        | GameError::SelectionRequirementViolated
        | GameError::TargetHasHexproof(_)
        | GameError::TargetHasShroud(_)
        | GameError::TargetHasProtection(_) => "There is nothing for it to target".into(),
        GameError::Mana(_) => {
            let cost = def.cost.summary();
            if state.could_pay_cost(seat, &def.cost) {
                format!("It costs more than {cost} now, and you can't pay that")
            } else if state.could_pay_generic(seat, def.cost.cmc()) {
                format!("You have enough mana for {cost}, but not in the right colors")
            } else {
                format!("Not enough mana: it costs {cost}")
            }
        }
        other => other.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use crate::catalog;
    use crate::game::GameState;
    use crate::player::Player;

    fn why(state: &GameState, name: &str) -> Option<String> {
        let view = super::super::view::project(state, 0);
        let card = state.players[0].hand.iter().find(|c| c.definition.name == name).expect("in hand").id;
        assert_ne!(view.castable_hand.contains(&card), view.why_not.iter().any(|(id, _)| *id == card), "{name}: one or the other");
        view.why_not.into_iter().find(|(id, _)| *id == card).map(|(_, why)| why)
    }

    /// Each hand card that can't be played says why, and one that can says
    /// nothing.
    #[test]
    fn a_card_that_cannot_be_played_says_why() {
        let mut state = GameState::new(vec![Player::new(0, "Ann"), Player::new(1, "Ben")]);
        state.step = crate::game::TurnStep::PreCombatMain;
        for seat in [0, 1] {
            state.players[seat].wants_ui = true;
            state.players[seat].manual_mana = true;
            for _ in 0..5 {
                state.add_card_to_library(seat, catalog::island());
            }
        }
        for card in [catalog::forest(), catalog::grizzly_bears(), catalog::lightning_bolt(), catalog::doom_blade(), catalog::sol_ring()] {
            state.add_card_to_hand(0, card);
        }
        assert_eq!(why(&state, "Forest"), None);
        assert_eq!(why(&state, "Grizzly Bears").as_deref(), Some("Not enough mana: it costs {1}{G}"));
        for _ in 0..2 {
            state.add_card_to_battlefield(0, catalog::swamp());
        }
        assert_eq!(why(&state, "Sol Ring"), None);
        assert_eq!(
            why(&state, "Grizzly Bears").as_deref(),
            Some("You have enough mana for {1}{G}, but not in the right colors")
        );
        assert_eq!(why(&state, "Doom Blade").as_deref(), Some("There is nothing for it to target"));
        state.add_card_to_battlefield(1, catalog::grizzly_bears());
        assert_eq!(why(&state, "Doom Blade"), None);
        state.players[0].lands_played_this_turn = 1;
        assert_eq!(why(&state, "Forest").as_deref(), Some("You've already played a land this turn"));
        state.step = crate::game::TurnStep::Upkeep;
        assert_eq!(why(&state, "Sol Ring").as_deref(), Some("Only in your own main phase, with nothing on the stack"));
    }
}
