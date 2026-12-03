//! Secrets of Strixhaven — the Special Guests (SPG) sheet.

use crabomination::catalog;
use crabomination::game::types::GameAction;
use crabomination::game::{drain_stack, two_player_game};

/// Magus of the Library taps for {C} always, but only draws while the hand
/// is exactly seven cards deep.
#[test]
fn magus_of_the_library_draws_only_at_exactly_seven_cards() {
    let mut g = two_player_game();
    let magus = g.add_card_to_battlefield(0, catalog::magus_of_the_library());
    g.add_card_to_library(0, catalog::forest());
    g.clear_sickness(magus);
    g.priority.player_with_priority = 0;
    let draw = |id| GameAction::ActivateAbility {
        card_id: id,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };

    while g.players[0].hand.len() > 6 {
        g.players[0].hand.pop();
    }
    while g.players[0].hand.len() < 6 {
        g.add_card_to_hand(0, catalog::forest());
    }
    assert!(g.perform_action(draw(magus)).is_err(), "six cards is not seven");

    g.add_card_to_hand(0, catalog::forest());
    g.perform_action(draw(magus)).expect("seven cards");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 8);
}

/// Library of Leng: an effect's discard may go on top of the library (2004-10-04
/// rulings: the discard still happens, the choice is per card). A headless seat
/// tops what an opponent made it discard and bins its own pick.
#[test]
fn library_of_leng_puts_discards_on_top_of_the_library() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::library_of_leng());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let mut events = vec![];
    g.resolution_causer = Some(1);
    assert!(g.discard_card(0, bolt, &mut events));
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == bolt), "not the graveyard");
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(bolt));
    assert!(g.effective_max_hand_size(0).is_none(), "and no maximum hand size");

    g.resolution_causer = Some(0);
    let shock = g.add_card_to_hand(0, catalog::lightning_bolt());
    assert!(g.discard_card(0, shock, &mut events));
    assert!(g.players[0].graveyard.iter().any(|c| c.id == shock), "its own loot is binned");
}

/// Library of Leng (2004-10-04 ruling): "costs aren't effects" — a cycling
/// discard goes to the graveyard and isn't offered; an effect's discard asks.
#[test]
fn library_of_leng_skips_a_cost_discard_and_asks_for_an_effects() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::library_of_leng());
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::island());
    }
    g.add_card_to_library(0, catalog::island());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let sandbar = g.add_card_to_hand(0, catalog::lonely_sandbar());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Cycle { card_id: sandbar, x_value: None }).expect("cycle");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == sandbar), "a cost discard is binned");

    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let mut events = vec![];
    assert!(g.discard_card(0, bolt, &mut events));
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(bolt), "the scripted yes was still unspent");
}
