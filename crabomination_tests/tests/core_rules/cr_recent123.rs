//! "Search your library and/or graveyard" (CR 701.23): the searcher picks the
//! zones, and only a searched library is gated, taxed and shuffled.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer, ScriptedDecider};
use crabomination::game::*;

/// Seat 0's library: ten Islands; its graveyard: a {1} artifact (Delivery
/// Moogle's target). Returns the game, the artifact and the library order.
fn table() -> (GameState, CardId, Vec<CardId>) {
    let mut g = two_player_game();
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::island());
    }
    let relic = g.add_card_to_graveyard(0, catalog::excalibur_ii());
    let order = g.players[0].library.iter().map(|c| c.id).collect();
    (g, relic, order)
}

fn library_order(g: &GameState) -> Vec<CardId> {
    g.players[0].library.iter().map(|c| c.id).collect()
}

/// CR 701.23 / the printed "and/or": a prompting seat may decline the library,
/// which leaves it unsearched and unshuffled, and the graveyard still yields.
#[test]
fn cr_701_23_and_or_search_lets_a_prompting_seat_skip_the_library() {
    let (mut g, relic, order) = table();
    g.players[0].wants_ui = true;
    g.move_card_to_battlefield_for_test(0, catalog::delivery_moogle());
    drain_stack(&mut g);
    let p = g.pending_decision.as_ref().expect("the zone choice is asked");
    assert!(matches!(p.decision, Decision::OptionalTrigger { .. }), "{:?}", p.decision);
    g.submit_decision(DecisionAnswer::Bool(false)).expect("graveyard only");
    drain_stack(&mut g);
    let p = g.pending_decision.as_ref().expect("the pick is asked");
    let Decision::SearchLibrary { candidates, .. } = &p.decision else { panic!("{:?}", p.decision) };
    assert_eq!(candidates.iter().map(|c| c.0).collect::<Vec<_>>(), vec![relic], "only the graveyard is offered");
    g.submit_decision(DecisionAnswer::Search(Some(relic))).expect("pick");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == relic));
    assert!(!g.players[0].searched_library_this_turn, "no library search happened");
    assert_eq!(library_order(&g), order, "an unsearched library isn't shuffled");
}

/// A yes keeps the old behaviour: the library is searched (and noted).
#[test]
fn cr_701_23_and_or_search_yes_searches_the_library_too() {
    let (mut g, relic, _) = table();
    g.players[0].wants_ui = true;
    g.move_card_to_battlefield_for_test(0, catalog::delivery_moogle());
    drain_stack(&mut g);
    g.submit_decision(DecisionAnswer::Bool(true)).expect("both zones");
    drain_stack(&mut g);
    g.submit_decision(DecisionAnswer::Search(Some(relic))).expect("pick");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == relic));
    assert!(g.players[0].searched_library_this_turn);
}

/// CR 701.23 — a library nobody may search (Shadow of Doubt's turn lock) no
/// longer cancels the graveyard half of an "and/or" search.
#[test]
fn cr_701_23_and_or_search_with_a_locked_library_still_searches_the_graveyard() {
    let (mut g, relic, order) = table();
    g.no_search_this_turn = true;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(relic))]));
    g.move_card_to_battlefield_for_test(0, catalog::delivery_moogle());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == relic), "the graveyard card is found");
    assert_eq!(library_order(&g), order);
}

/// Headless: under an opponent's Opposition Agent a library find would be
/// stolen, so a searcher with the card in its graveyard leaves the library be.
#[test]
fn cr_701_23_and_or_search_headless_skips_a_hijacked_library_for_a_graveyard_find() {
    let (mut g, relic, order) = table();
    g.add_card_to_battlefield(1, catalog::opposition_agent());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(relic))]));
    g.move_card_to_battlefield_for_test(0, catalog::delivery_moogle());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == relic));
    assert!(!g.players[0].searched_library_this_turn);
    assert_eq!(library_order(&g), order);
}

/// Kassandra's "graveyard, hand, and library … then shuffle" is no choice:
/// the library is searched and shuffled even with the card in the graveyard.
#[test]
fn cr_701_23_mandatory_three_zone_search_still_searches_the_library() {
    let (mut g, _, _) = table();
    g.players[0].wants_ui = true;
    g.add_card_to_graveyard(0, catalog::the_spear_of_leonidas());
    g.move_card_to_battlefield_for_test(0, catalog::kassandra_eagle_bearer());
    drain_stack(&mut g);
    let p = g.pending_decision.as_ref().expect("the pick is asked");
    assert!(matches!(p.decision, Decision::SearchLibrary { .. }), "no zone ask: {:?}", p.decision);
}
