//! CR 902, 904.12, 901.15 — a vanguard each, a scheme deck each, one planar deck between them.

use crabomination::card::{CardDefinition, CounterType};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::GameAction;
use crabomination::game::*;

type Card = fn() -> CardDefinition;

fn table(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    for seat in 0..n {
        for _ in 0..30 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.set_skip_first_draw(false);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn until(g: &mut GameState, seat: usize, step: TurnStep) {
    for _ in 0..400 {
        if g.active_player_idx == seat && g.step == step && g.stack.is_empty() {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    panic!("never got there");
}

/// The seat whose command zone the face-up plane is in, and who controls it.
fn plane(g: &GameState) -> (usize, usize) {
    let id = g.face_up_planes()[0];
    let owner = (0..g.players.len()).find(|&p| g.players[p].command.iter().any(|c| c.id == id)).unwrap();
    (owner, g.players[owner].command.iter().find(|c| c.id == id).unwrap().controller)
}

/// CR 902.5, 400.4b — a vanguard works from the command zone all game, not only until the first cleanup step.
#[test]
fn cr_902_5_an_avatar_outlasts_the_turn() {
    let mut g = table(2);
    g.seat_vanguard(0, catalog::orim());
    g.seat_vanguard(1, catalog::necropotence_avatar());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.players[1].hand.len(), 0, "no draw step");
    until(&mut g, 0, TurnStep::PreCombatMain);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&crabomination::card::Keyword::Reach));
}

/// CR 902.4 — each player's life and hand, their own avatar's.
#[test]
fn cr_902_4_each_their_own() {
    let mut g = table(3);
    for (seat, def) in [catalog::orim as Card, catalog::gerrard, catalog::serra].into_iter().enumerate() {
        g.seat_vanguard(seat, def());
    }
    assert_eq!([0, 1, 2].map(|s| g.players[s].life), [32, 20, 21]);
    assert_eq!([0, 1, 2].map(|s| g.starting_hand_size(s)), [7, 3, 8]);
}

/// CR 902.6, 109.4e — a vanguard's counters are its own, and it is its owner's whoever's turn it is.
#[test]
fn cr_902_6_counters_on_an_avatar() {
    let mut g = table(2);
    let id = g.seat_vanguard(1, catalog::necropotence_avatar());
    let one = Effect::AddCounter { what: Selector::This, kind: CounterType::Death, amount: Value::ONE };
    g.resolve_effect(&one, &EffectContext::for_ability(id, 1, None)).unwrap();
    assert_eq!(g.players[1].command.iter().find(|c| c.id == id).unwrap().counter_count(CounterType::Death), 1);
}

/// CR 904.12 — Supervillain Rumble: everyone starts at 40 and sets a scheme in motion on their own turn, and nobody is anyone's ally.
#[test]
fn cr_904_12_everyone_is_a_supervillain() {
    let mut g = table(3);
    let deck = || vec![catalog::i_delight_in_your_convulsions(); 5];
    g.seat_supervillains(vec![deck(), deck(), deck()]);
    assert_eq!([0, 1, 2].map(|s| g.players[s].life), [40, 40, 40]);
    assert!((0..3).all(|a| (0..3).all(|b| a == b || !g.same_team(a, b))));
    // Seat 1's: each opponent loses 3, and they gain what was lost.
    until(&mut g, 1, TurnStep::BeginCombat);
    assert_eq!([0, 1, 2].map(|s| g.players[s].life), [37, 46, 37]);
    until(&mut g, 2, TurnStep::BeginCombat);
    assert_eq!([0, 1, 2].map(|s| g.players[s].life), [34, 43, 43]);
}

/// CR 901.15 — with one planar deck the planar controller owns it, plane and all, and it passes with the turn and
/// from a player who leaves.
#[test]
fn cr_901_15_one_planar_deck() {
    let mut g = table(3);
    let deck: Vec<CardDefinition> = [catalog::akoum as Card, catalog::naar_isle, catalog::undercity_reaches, catalog::the_maelstrom].map(|f| f()).into();
    g.seat_communal_planar_deck(deck);
    g.set_starting_plane(0);
    assert_eq!(plane(&g), (0, 0));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!((plane(&g), g.players[1].planar_deck.len(), g.players[0].planar_deck.len()), ((1, 1), 3, 0));
    // Seat 1 walks: the next card of the same deck.
    let was = g.face_up_planes()[0];
    g.planeswalk(1);
    assert!(g.face_up_planes()[0] != was && g.players[1].planar_deck.len() == 3);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::Concede).unwrap();
    assert_eq!(g.face_up_planes().len(), 1);
    assert_eq!((plane(&g).0, g.players[2].planar_deck.len()), (2, 3));
}
