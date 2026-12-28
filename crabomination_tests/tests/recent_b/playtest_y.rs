//! `decks/playtest_y.rs`: convention promos and holiday cards.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::judge_kit::*;

#[test]
fn a_gleemox_taps_for_any_color() {
    let mut g = pod(2);
    let mox = ready(&mut g, 0, catalog::gleemox());
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    g.players[0].mana_pool.empty();
    g.perform_action(GameAction::ActivateAbility { card_id: mox, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
}

#[test]
fn a_dungeon_master_and_the_party() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::DieRoll(3)]);
    let dm = cast(&mut g, catalog::dungeon_master(), &[]);
    assert_eq!(count(&g, dm, CounterType::Loyalty), 4, "1d4 and 1: {}", asked(&g));
    assert!(loyalty(&mut g, dm, 0, Some(Target::Player(1))));
    let skeleton = tokens(&g, 1)[0];
    let was = [life(&g, 0), life(&g, 1)];
    destroy(&mut g, skeleton);
    assert_eq!([life(&g, 0) - was[0], life(&g, 1) - was[1]], [2, 0]);
    for (roll, cards_drawn) in [(12, 1), (5, 0)] {
        let mut g = g.clone();
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::PreCombatMain);
        let had = cards(&g, 0);
        script(&mut g, [DecisionAnswer::DieRoll(roll)]);
        assert!(loyalty(&mut g, dm, 1, None));
        assert_eq!(cards(&g, 0) - had, cards_drawn, "a {roll}");
    }
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    script(&mut g, [DecisionAnswer::DieRoll(1)]);
    assert!(loyalty(&mut g, dm, 1, None));
    until(&mut g, 1, TurnStep::Upkeep);
    g.perform_action(GameAction::PassPriority).unwrap();
    for _ in 0..200 {
        if g.step == TurnStep::Upkeep && g.turn_number > 0 && g.stack.is_empty() && g.active_player_idx == 0 {
            panic!("seat 0's next turn is skipped");
        }
        if g.active_player_idx == 1 && g.step == TurnStep::End {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let dm = walker(&mut g, 0, catalog::dungeon_master(), 6);
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 0;
    assert!(loyalty(&mut g, dm, 2, None));
    let party = tokens(&g, 0);
    assert_eq!(party.len(), 4);
    assert!(party.iter().any(|&t| has(&g, t, Keyword::Hexproof) && pt(&g, t) == (2, 2)));
}

#[test]
fn inzerva_and_an_open_hand() {
    let mut g = pod(3);
    let inzerva = walker(&mut g, 0, catalog::inzerva_master_of_insights(), 6);
    let (a, b) = (on_top(&mut g, 1, catalog::serra_angel()), on_top(&mut g, 2, catalog::shivan_dragon()));
    script(&mut g, [DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![a] }, DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![b] }]);
    assert!(loyalty(&mut g, inzerva, 1, None));
    assert!(g.players[1].library.last().is_some_and(|c| c.id == a) && g.players[2].library.last().is_some_and(|c| c.id == b), "{}", asked(&g));
    let inzerva = walker(&mut g, 0, catalog::inzerva_master_of_insights(), 6);
    assert!(loyalty(&mut g, inzerva, 2, None));
    let was = [life(&g, 0), life(&g, 1)];
    draws(&mut g, 1, 2);
    draws(&mut g, 0, 2);
    assert_eq!([was[0] - life(&g, 0), was[1] - life(&g, 1)], [0, 2]);
}

#[test]
fn kharis_checks_charisma() {
    for (roll, humans, size) in [(20, 4, 3), (9, 1, 2), (8, 1, 1)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::DieRoll(roll)]);
        enters(&mut g, 0, catalog::kharis_and_the_beholder());
        // The Human and the Bears are copied off a 20, each as it now is: a copy has no counter.
        assert_eq!(tokens(&g, 0).len(), if humans == 4 { 3 } else { 1 }, "a {roll}: {}", asked(&g));
        assert_eq!(pt(&g, tokens(&g, 0)[0]).0, size.min(2), "a {roll} and three creatures");
    }
}

#[test]
fn ersta_calls_in_a_favor() {
    let mut g = pod(2);
    let ersta = walker(&mut g, 0, catalog::ersta_friend_to_all(), 5);
    let angel = g.add_card_to_library(0, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Amount(3), DecisionAnswer::Search(Some(angel))]);
    assert!(loyalty(&mut g, ersta, 1, None));
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(angel), "a Worldly Tutor: {}", asked(&g));
    let ersta = walker(&mut g, 0, catalog::ersta_friend_to_all(), 9);
    assert!(loyalty(&mut g, ersta, 2, None));
    for _ in 0..20 {
        ready(&mut g, 0, catalog::prodigal_sorcerer());
    }
    upkeep(&mut g, 0);
    assert!(g.is_game_over());
}
