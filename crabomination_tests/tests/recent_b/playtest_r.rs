//! `decks::playtest_r` — secrets, lists and steps out of their place.

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{GameAction, GameState, TurnStep, drain_stack};

use super::cmdr_kit::*;

#[test]
fn an_analyzer_measures_the_disagreement() {
    for (mine, theirs, size) in [(9, 4, 5), (2, 8, 6), (7, 7, 7)] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Amount(mine), DecisionAnswer::Amount(theirs)]);
        let id = cast(&mut g, catalog::power_level_analyzer(), &[]);
        assert_eq!(pt(&g, id), (size, size), "{mine} against {theirs}");
    }
}

#[test]
fn a_beast_nobody_can_count() {
    for (guess, lives) in [(6, false), (3, true)] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Amount(6), DecisionAnswer::Amount(guess)]);
        let id = cast(&mut g, catalog::six_y_beast(), &[]);
        assert_eq!(on_board(&g, id), lives);
        assert!(!lives || pt(&g, id) == (6, 6));
    }
}

#[test]
fn a_crawler_wants_them_afraid() {
    let hit = |scary: bool| {
        let mut g = pod(2);
        let spider = ready(&mut g, 0, catalog::creepy_crawler());
        hand(&mut g, 1, catalog::opt());
        if scary {
            enters(&mut g, 0, catalog::glorious_anthem());
        }
        let held = cards(&g, 0);
        assert!(attack(&mut g, spider, 1));
        combat(&mut g);
        (cards(&g, 0) - held, cards(&g, 1))
    };
    assert_eq!((hit(true), hit(false)), ((1, 0), (0, 1)));
}

#[test]
fn a_map_is_ticked_off_once_a_line() {
    let mut g = pod(2);
    let map = ready(&mut g, 0, catalog::map_to_lorthoss_temple());
    enters(&mut g, 0, catalog::sol_ring());
    drain_stack(&mut g);
    enters(&mut g, 0, catalog::ornithopter());
    drain_stack(&mut g);
    assert_eq!(count(&g, map, CounterType::Component), 1, "one tick for the gear");
    cast(&mut g, catalog::opt(), &[]);
    assert!(on_board(&g, map));
    enters(&mut g, 0, catalog::merfolk_of_the_pearl_trident());
    drain_stack(&mut g);
    assert!(!on_board(&g, map));
    assert_eq!(named(&g, "Lorthos, the Tidemaker"), 1);
}

#[test]
fn a_diary_fills_up() {
    let mut g = pod(2);
    let diary = ready(&mut g, 0, catalog::niv_mizzets_diary());
    for _ in 0..2 {
        cast(&mut g, catalog::divination(), &[]);
    }
    let held = cards(&g, 0);
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert_eq!(cards(&g, 0), held + 2, "a copy, free");
    assert!(on_board(&g, diary));
    g.step = TurnStep::PreCombatMain;
    cast(&mut g, catalog::divination(), &[]);
    upkeep(&mut g, 0);
    assert!(!on_board(&g, diary));
    assert_eq!(named(&g, "Niv-Mizzet, the Firemind"), 1);
}

/// CR 500.8: the steps follow the main phase they were made in, and the turn goes on where it would have.
#[test]
fn untap_upkeep_and_draw_come_round_again() {
    // Past the turn whose draw is skipped (CR 103.8a).
    let pod = |n| {
        let mut g = pod(n);
        g.turn_number = 5;
        g
    };
    let steps = |g: &mut GameState| {
        let mut seen = vec![g.step];
        while g.step != TurnStep::BeginCombat {
            g.perform_action(GameAction::PassPriority).unwrap();
            if seen.last() != Some(&g.step) {
                seen.push(g.step);
            }
        }
        seen
    };
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::island());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    let id = hand(&mut g, 0, catalog::untap_upkeep_draw());
    assert!(cast_x(&mut g, id, &[], None, Some(2)));
    let held = cards(&g, 0);
    let turn = g.turn_number;
    assert_eq!(steps(&mut g), [TurnStep::PreCombatMain, TurnStep::Draw, TurnStep::BeginCombat]);
    assert_eq!((cards(&g, 0), tapped(&g, land), g.turn_number), (held + 1, true, turn));
    // Entwined: all three, in their order.
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::island());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    flood(&mut g, 0);
    let card_id = hand(&mut g, 0, catalog::untap_upkeep_draw());
    g.perform_action(GameAction::CastSpellEntwine { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    let held = cards(&g, 0);
    assert_eq!(steps(&mut g), [TurnStep::PreCombatMain, TurnStep::Upkeep, TurnStep::Draw, TurnStep::BeginCombat]);
    assert_eq!((cards(&g, 0), tapped(&g, land)), (held + 1, false));
}

/// CR 702.133a's exile is what Jiffy takes away: a Vehicle that is countered can be jump-started again.
#[test]
fn jiffy_starts_a_dead_car() {
    let mut g = pod(2);
    let car = bury(&mut g, 0, catalog::smugglers_copter());
    let jump = GameAction::CastFlashback { card_id: car, target: None, additional_targets: vec![], mode: None, x_value: None };
    flood(&mut g, 0);
    hand(&mut g, 0, catalog::island());
    assert!(g.clone().perform_action(jump.clone()).is_err());
    ready(&mut g, 0, catalog::jiffy_vehicle_repairer());
    g.perform_action(jump).unwrap();
    assert_eq!(cards(&g, 0), 0, "a card discarded");
    let no = hand(&mut g, 1, catalog::counterspell());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell { card_id: no, target: Some(perm(car)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, car));
}

#[test]
fn the_runner_ends_the_commander_game() {
    let mut g = pod(3);
    g.seat_commanders(0, vec![catalog::serra_angel()]);
    let boss = g.players[0].commanders[0];
    (g.players[1].life, g.players[2].life) = (40, 7);
    script(&mut g, [yes()]);
    cast(&mut g, catalog::the_highland_runner(), &[]);
    drain_stack(&mut g);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [20, 20, 20]);
    assert_eq!((g.players[0].commanders.clone(), g.players[0].command.len()), (vec![], 0));
    assert!(g.players[0].library.iter().any(|c| c.id == boss));
}

/// A Control Point is its controller's to defend; defeated, it is whoever's took it.
#[test]
fn an_occupation_changes_hands() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = pod(3);
    let point = cast(&mut g, catalog::occupation_of_llanowar(), &[]);
    assert_eq!((count(&g, point, CounterType::Defense), g.battlefield_find(point).unwrap().protected_by), (4, Some(0)));
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    let theirs = ready(&mut g, 2, catalog::craw_wurm());
    let swing = |g: &mut GameState, seat: usize, attacker| {
        g.active_player_idx = seat;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Battle(point) }])).is_ok()
    };
    assert!(!swing(&mut g.clone(), 0, mine), "not your own");
    assert!(swing(&mut g, 2, theirs));
    combat(&mut g);
    drain_stack(&mut g);
    let c = g.battlefield_find(point).expect("back at once");
    assert_eq!((c.controller, c.protected_by, count(&g, point, CounterType::Defense)), (2, Some(2), 4));
}
