//! The two-hundred-fifteenth Commander run: what a seat is asked to pay as
//! something resolves is what it can really pay.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::GameState;

use super::cmdr_kit::*;

fn person(g: &mut GameState, seat: usize) {
    g.players[seat].wants_ui = true;
    g.players[seat].manual_mana = true;
}

/// Seat 0 casts `card` off the mana it has.
fn play(g: &mut GameState, card: CardId) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    settle(g);
}

/// Everyone passes until the stack is empty or a question is open.
fn settle(g: &mut GameState) {
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

fn asked_amount(g: &GameState) -> Option<u32> {
    match g.pending_decision.as_ref().map(|p| &p.decision) {
        Some(Decision::ChooseAmount { max, .. }) => Some(*max),
        other => panic!("not an amount: {other:?}"),
    }
}

/// CR 107.3f — "you may pay {X}{R}": a Sol Ring is two of the X, and without red
/// there is nothing to offer.
#[test]
fn cr_107_3f_may_pay_x_offers_what_the_sources_make() {
    let mut g = pod(2);
    person(&mut g, 0);
    let dragon = ready(&mut g, 0, catalog::flameblast_dragon());
    let rings: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::sol_ring())).collect();
    ready(&mut g, 0, catalog::mountain());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: dragon, target: AttackTarget::Player(1) }])).unwrap();
    settle(&mut g);
    if matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::ChooseTarget { .. })) {
        g.submit_decision(DecisionAnswer::Target(Target::Player(1))).unwrap();
        settle(&mut g);
    }
    assert_eq!(asked_amount(&g), Some(4), "two Sol Rings; the Mountain is the {{R}}");
    let before = life(&g, 1);
    g.submit_decision(DecisionAnswer::Amount(4)).unwrap();
    settle(&mut g);
    assert_eq!(life(&g, 1), before - 4);
    assert!(rings.iter().all(|&r| tapped(&g, r)));
}

/// CR 207.2c / 601.2h — join forces: a bot pledges all its sources make, and a
/// person's pledge is paid though which land to tap was a choice.
#[test]
fn cr_207_2c_join_forces_pledges_are_what_can_be_paid() {
    let mut g = edh(2);
    g.players[1].manual_mana = true;
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    for land in [catalog::forest(), catalog::mountain(), catalog::island()] {
        ready(&mut g, 1, land);
    }
    for seat in 0..2 {
        for _ in 0..8 {
            on_top(&mut g, seat, catalog::plains());
        }
    }
    script(&mut g, [DecisionAnswer::Amount(9), DecisionAnswer::Amount(2)]);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    let spell = hand(&mut g, 0, catalog::alliance_of_arms());
    play(&mut g, spell);
    assert_eq!(tokens(&g, 0).len(), 6, "four from the Rings, two from the lands");
}

/// Leonin Arbiter's ruling: {2} any time that player has priority. A pod seat
/// that searches paid it, off its lands.
#[test]
fn a_pod_seat_pays_leonin_arbiter_off_its_lands() {
    let mut g = edh(2);
    ready(&mut g, 1, catalog::leonin_arbiter());
    on_top(&mut g, 0, catalog::forest());
    let lands: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::wastes())).collect();
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    let spell = hand(&mut g, 0, catalog::rampant_growth());
    play(&mut g, spell);
    assert!(lands.iter().all(|&l| tapped(&g, l)), "the {{2}} is paid");
    assert_eq!(named(&g, "Forest"), 1);
}
