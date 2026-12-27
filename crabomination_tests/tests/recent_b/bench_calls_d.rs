//! Judge questions, fifty-sixth part: "that player" and "its controller" when the card has moved on before the trigger resolves (CR 608.2h).

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

/// Everybody passes: the top of the stack resolves.
fn pass_once(g: &mut GameState) {
    for _ in 0..g.players.len() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// Seat 1 discards a creature Tergrid takes first: Megrim still hurts the one who discarded it.
#[test]
fn a_megrim_after_a_tergrid() {
    for megrim_first in [true, false] {
        let mut g = pod(2);
        if megrim_first {
            ready(&mut g, 0, catalog::megrim());
        }
        ready(&mut g, 0, catalog::tergrid_god_of_fright());
        if !megrim_first {
            ready(&mut g, 0, catalog::megrim());
        }
        let bears = hand(&mut g, 1, catalog::grizzly_bears());
        g.players[1].hand.retain(|c| c.id == bears);
        script(&mut g, [DecisionAnswer::Discard(vec![bears]), yes()]);
        cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
        assert_eq!(g.battlefield_find(bears).map(|c| c.controller), Some(0), "megrim_first {megrim_first}");
        assert_eq!((life(&g, 0), life(&g, 1)), (20, 18), "megrim_first {megrim_first}");
    }
}

/// A spell cast by one player and owned by another, countered under the trigger: the caster is still "that player".
#[test]
fn a_quandary_and_a_borrowed_spell() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::painful_quandary());
    // Seat 1 casts seat 0's card.
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    let i = g.players[1].hand.iter().position(|c| c.id == bolt).unwrap();
    g.players[1].hand[i].owner = 0;
    flood(&mut g, 1);
    g.players[1].hand.retain(|c| c.id == bolt);
    g.priority.player_with_priority = 1;
    let act = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    assert_eq!(g.stack.len(), 2);
    announce(&mut g, 0, catalog::counterspell(), &[perm(bolt)]);
    pass_once(&mut g);
    assert!(in_graveyard(&g, 0, bolt));
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 15));
}

fn steal(g: &mut GameState, id: CardId, seat: usize) {
    g.battlefield_find_mut(id).unwrap().controller = seat;
}

/// Harsh Mentor: the one who activated, though the creature is back in its owner's hand or somebody else's by then.
#[test]
fn a_harsh_mentor_and_a_stolen_rod() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::harsh_mentor());
    // Seat 1's ability, of a permanent seat 0 owns, returned to its owner under the trigger.
    let tim = ready(&mut g, 0, catalog::prodigal_sorcerer());
    steal(&mut g, tim, 1);
    g.clear_sickness(tim);
    assert!(activate_by(&mut g, 1, tim, 0, &[Target::Player(0)]));
    announce(&mut g, 0, catalog::unsummon(), &[perm(tim)]);
    pass_once(&mut g);
    assert!(in_hand(&g, 0, tim));
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (19, 18));
}

/// Massacre Wurm: a creature taken from the graveyard before the trigger resolves was still the opponent's.
#[test]
fn a_massacre_and_a_necromancy() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::massacre_wurm());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    announce(&mut g, 0, catalog::murder(), &[perm(bears)]);
    pass_once(&mut g);
    assert!(in_graveyard(&g, 1, bears) && g.stack.len() == 1);
    announce(&mut g, 0, catalog::necromancy(), &[perm(bears)]);
    while !on_board(&g, bears) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.battlefield_find(bears).map(|c| c.controller), Some(0), "{:?}", g.stack.len());
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 18));
}

/// Ankh of Mishra says "that land's controller": whoever has it now.
#[test]
fn an_ankh_and_a_stolen_land() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::ankh_of_mishra());
    let land = hand(&mut g, 0, catalog::island());
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    assert_eq!(g.stack.len(), 1);
    steal(&mut g, land, 1);
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 18));
}
