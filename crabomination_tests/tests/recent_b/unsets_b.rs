//! `decks::unsets_b` — Un-set cards with one line of their own.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{TurnStep, drain_stack};

use super::cmdr_kit::*;

#[test]
fn a_letter_pays_in_life() {
    let mut g = pod(2);
    // S is the nineteenth letter.
    script(&mut g, [DecisionAnswer::Amount(18)]);
    cast(&mut g, catalog::staff_of_the_letter_magus(), &[]);
    let before = life(&g, 0);
    cast(&mut g, catalog::sleight_of_hand(), &[]);
    assert_eq!(life(&g, 0), before + 1);
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(life(&g, 0), before + 1, "no S in Opt");
}

#[test]
fn a_togglodyte_is_switched_by_spells() {
    let mut g = pod(2);
    let golem = enters(&mut g, 0, catalog::togglodyte());
    assert!(!has(&g, golem, Keyword::CantAttack));
    cast(&mut g, catalog::opt(), &[]);
    assert!(has(&g, golem, Keyword::CantAttack) && has(&g, golem, Keyword::CantBlock) && has(&g, golem, Keyword::DealsNoDamage));
    cast(&mut g, catalog::opt(), &[]);
    assert!(!has(&g, golem, Keyword::CantBlock));
}

#[test]
fn the_fallen_apart_comes_apart() {
    let mut g = pod(2);
    let zombie = enters(&mut g, 0, catalog::the_fallen_apart());
    let limbs = |g: &crabomination::game::GameState| (count(g, zombie, CounterType::Arm), count(g, zombie, CounterType::Leg));
    assert_eq!(limbs(&g), (2, 2));
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Mode(0)]);
    for left in [(2, 1), (2, 0), (1, 0), (0, 0)] {
        g.battlefield_find_mut(zombie).unwrap().damage = 0;
        cast(&mut g, catalog::shock(), &[perm(zombie)]);
        assert_eq!(limbs(&g), left);
    }
    assert!(has(&g, zombie, Keyword::CantAttack) && has(&g, zombie, Keyword::CantBlock));
}

#[test]
fn a_sly_spy_rolls_for_life() {
    let mut g = pod(2);
    let spy = ready(&mut g, 0, catalog::sly_spy());
    script(&mut g, [DecisionAnswer::DieRoll(5)]);
    assert!(attack(&mut g, spy, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 13);
}

#[test]
fn whack_doodle_or_buzz() {
    for (mine, theirs, works) in [(0, 0, 0), (1, 1, 1), (0, 1, 2)] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Amount(mine), DecisionAnswer::Amount(theirs)]);
        let id = enters(&mut g, 0, catalog::buzzing_whack_a_doodle());
        drain_stack(&mut g);
        for i in 0..3 {
            let mut g = g.clone();
            let targets = if i == 0 { vec![crabomination::game::Target::Player(1)] } else { vec![] };
            assert_eq!(activate(&mut g, id, i, &targets), i == works, "{mine} {theirs}: {i}");
        }
    }
}

#[test]
fn super_haste_is_paid_later_or_dearly() {
    let launch = |pays: bool| {
        let mut g = pod(2);
        let slug = hand(&mut g, 0, catalog::rocket_powered_turbo_slug());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        assert!(attack(&mut g, bear, 1));
        g.priority.player_with_priority = 0;
        assert!(activate(&mut g, slug, 0, &[]), "in the declare attackers step");
        combat(&mut g);
        assert_eq!(life(&g, 1), 15, "both connect");
        until(&mut g, 0, TurnStep::PreCombatMain);
        if pays {
            flood(&mut g, 0);
            g.priority.player_with_priority = 0;
            g.perform_action(crabomination::game::GameAction::PayNow { source: slug, index: 0 }).unwrap();
        }
        while (g.active_player_idx, g.step) != (1, TurnStep::Upkeep) && g.perform_action(crabomination::game::GameAction::PassPriority).is_ok() {}
        g.players[0].is_alive()
    };
    assert_eq!((launch(true), launch(false)), (true, false));
}

#[test]
fn a_seraph_builds_itself() {
    let mut g = pod(2);
    let seraph = ready(&mut g, 0, catalog::do_it_yourself_seraph());
    let part = on_top(&mut g, 0, catalog::wurmcoil_engine());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(part))]);
    assert!(attack(&mut g, seraph, 1));
    drain_stack(&mut g);
    assert!(exiled(&g, part) && has(&g, seraph, Keyword::Lifelink) && has(&g, seraph, Keyword::Flying));
    destroy(&mut g, seraph);
    assert_eq!(tokens(&g, 0).len(), 2, "its dies trigger too");
}

#[test]
fn infinity_is_a_lot() {
    let mut g = pod(2);
    let big = ready(&mut g, 0, catalog::infinity_elemental());
    assert!(attack(&mut g, big, 1));
    while g.perform_action(crabomination::game::GameAction::PassPriority).is_ok() {}
    assert!(!g.players[1].is_alive());
}
