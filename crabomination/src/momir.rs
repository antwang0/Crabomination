//! Momir: nobody brings a deck. Everyone plays sixty basic lands and the avatar of
//! Momir Vig, which turns a card in hand and any amount of mana into a random
//! creature of that mana value, once in each of its owner's turns.

use serde::{Deserialize, Serialize};

use crate::card::{CardDefinition, CardId};
use crate::catalog;
use crate::cube::card_arc;
use crate::game::{GameAction, GameState};

pub const AVATAR: &str = "Momir Vig, Simic Visionary Avatar";

/// How many of each basic land a deck has.
const OF_EACH: usize = 12;

/// Which cards "a random card" can be, in this game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RandomCards {
    #[default]
    All,
    /// Those that were ever printed.
    Paper,
    /// Those, without Universes Beyond.
    PaperOfMagic,
}

impl RandomCards {
    pub(crate) fn has(self, name: &str) -> bool {
        use crate::catalog::sets::all_factories::is_digital_only;
        match self {
            Self::All => true,
            Self::Paper => !is_digital_only(name),
            Self::PaperOfMagic => !is_digital_only(name) && !crate::is_universes_beyond(name),
        }
    }
}

/// A game of Momir for so many. `beyond`: creatures of Universes Beyond too.
pub fn deal(seats: usize, beyond: bool) -> GameState {
    let basics = [catalog::plains, catalog::island, catalog::swamp, catalog::mountain, catalog::forest];
    let deck: Vec<_> = basics.iter().flat_map(|land| std::iter::repeat_n(card_arc(*land), OF_EACH)).collect();
    let mut game = crate::draft::deal_limited(vec![&deck[..]; seats]);
    game.random_cards = if beyond { RandomCards::Paper } else { RandomCards::PaperOfMagic };
    for seat in 0..seats {
        game.seat_vanguard(seat, avatar());
    }
    game
}

/// Whether it is what is played.
pub fn is_played(game: &GameState) -> bool {
    game.random_cards != RandomCards::All
}

/// The avatar of `seat`, while they may have it make a creature.
pub(crate) fn can_make(game: &GameState, seat: usize) -> Option<CardId> {
    let card_id = game.players[seat].command.iter().find(|c| is_played(game) && c.definition.name == AVATAR)?.id;
    game.would_accept(make(card_id, 0)).then_some(card_id)
}

fn make(card_id: CardId, value: u32) -> GameAction {
    let (target, additional_targets, mode) = (None, Vec::new(), None);
    GameAction::ActivateAbility { card_id, ability_index: 0, target, additional_targets, x_value: Some(value), mode }
}

pub fn avatar() -> CardDefinition {
    catalog::momir_vig_simic_visionary_avatar()
}

/// With so many lands a bot stops playing them: a land in hand is worth more as a
/// creature.
const ENOUGH_LANDS: usize = 8;

/// A bot's creature for the turn, with all the mana it has, if it is `seat`'s to
/// make: after its land, and none for a single mana, which would cost it the turn
/// on which it has the most.
pub(crate) fn pick(game: &GameState, seat: usize) -> Option<GameAction> {
    let player = &game.players[seat];
    let card_id = player.command.iter().find(|c| c.definition.name == AVATAR)?.id;
    let lands = game.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count();
    let has_land = player.hand.iter().any(|c| c.definition.is_land());
    if !game.stack.is_empty() || player.hand.is_empty() || lands < ENOUGH_LANDS && has_land && player.can_play_land() {
        return None;
    }
    let mana = crate::server::bot::mana_upper_bound(game, seat);
    let least = if player.hand.len() > 7 { 1 } else { 2 };
    (least..=mana)
        .rev()
        .filter(|value| crate::game::effects::digital::has_creature_of(*value, game.random_cards))
        .map(|value| make(card_id, value))
        .find(|action| game.would_accept(action.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::TurnStep;

    /// A game with so many lands for whoever is first, on their main phase.
    fn with_lands(lands: usize) -> GameState {
        let mut game = deal(2, false);
        game.rng.reseed(7);
        game.set_starting_player(0);
        game.step = TurnStep::PreCombatMain;
        for _ in 0..lands {
            let id = game.add_card_to_battlefield(0, catalog::forest());
            game.clear_sickness(id);
        }
        for _ in 0..3 {
            game.add_card_to_hand(0, catalog::island());
        }
        game
    }

    fn make(game: &GameState, value: u32) -> GameAction {
        super::make(game.players[0].command[0].id, value)
    }

    #[test]
    fn everyone_has_basic_lands_and_the_avatar() {
        let game = deal(3, true);
        assert_eq!(avatar().name, AVATAR);
        for player in &game.players {
            assert_eq!((player.life, player.library.len(), player.command.len()), (24, 60, 1));
            assert!(player.library.iter().all(|c| c.definition.is_land()));
        }
    }

    #[test]
    fn a_card_and_mana_make_a_random_creature_of_that_value_once_a_turn() {
        for value in [1, 3, 6, 12] {
            let mut game = with_lands(12);
            assert_eq!(can_make(&game, 0), Some(game.players[0].command[0].id));
            game.perform_action(make(&game, value)).unwrap();
            game.resolve_top_of_stack().unwrap();
            let made: Vec<_> = game.battlefield.iter().filter(|c| c.is_token && c.definition.cost.cmc() == value).collect();
            assert_eq!((made.len(), game.players[0].hand.len(), game.players[0].graveyard.len()), (1, 2, 1), "{value}");
            assert!(made[0].definition.is_creature() && RandomCards::PaperOfMagic.has(made[0].definition.name));
            assert!(can_make(&game, 0).is_none() && game.perform_action(make(&game, 0)).is_err(), "once a turn");
        }
        let mut theirs = with_lands(3);
        theirs.active_player_idx = 1;
        assert!(theirs.perform_action(make(&theirs, 1)).is_err(), "on their own turn");
    }

    #[test]
    fn a_bot_plays_its_land_and_then_makes_the_dearest_creature() {
        let mut game = with_lands(3);
        assert_eq!(pick(&game, 0), None, "its land first");
        game.players[0].lands_played_this_turn = 1;
        assert_eq!(pick(&game, 0), Some(make(&game, 3)));
        assert_eq!(pick(&with_lands(1), 0), None);
        // There is nothing for fourteen mana.
        assert_eq!(pick(&with_lands(14), 0), Some(make(&with_lands(14), 13)));
        // One mana is not worth the card, and none at all still less.
        let mut one = with_lands(1);
        one.players[0].lands_played_this_turn = 1;
        let does = crate::server::Bot::next_action(&mut crate::server::HeuristicBot::new(), &one, 0);
        assert!(matches!(does, Some(GameAction::PassPriority)), "{does:?}");
    }
}
