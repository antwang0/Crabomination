//! INCOMPLETE_CARDS' open rows, closed: each a ruling or a printed clause nothing kept.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::TurnStep;

use super::judge_kit::*;

/// Sleep: "during that player's next untap step", whoever has the creature by then.
#[test]
fn sleep_waits_for_that_player() {
    let mut g = pod(3);
    let ids = [ready(&mut g, 2, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears())];
    cast(&mut g, catalog::sleep(), &[crabomination::game::types::Target::Player(2)]);
    assert!(tapped(&g, ids[0]) && tapped(&g, ids[1]));
    // Stolen: seat 1's untap step comes first, and isn't the one Sleep names.
    g.battlefield_find_mut(ids[0]).unwrap().controller = 1;
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, ids[0]));
    until(&mut g, 2, TurnStep::PreCombatMain);
    assert!(tapped(&g, ids[1]));
}

/// Goliath Hatchery draws for the creature its controller chooses, not the best one.
#[test]
fn goliath_hatchery_counts_the_chosen_creature() {
    for (chosen, cards_drawn) in [(0, 1), (1, 0)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::goliath_hatchery());
        let ids = [ready(&mut g, 0, catalog::pestilent_syphoner()), ready(&mut g, 0, catalog::grizzly_bears())];
        g.players[1].poison_counters = 3;
        script(&mut g, [DecisionAnswer::Cards(vec![ids[chosen]])]);
        let before = cards(&g, 0);
        begin(&mut g, 0, TurnStep::Upkeep);
        drain_stack(&mut g);
        assert_eq!(cards(&g, 0) - before, cards_drawn);
    }
}

/// Juxtapose: a tie for greatest mana value is its controller's to break.
#[test]
fn juxtapose_asks_who_is_tied() {
    let mut g = pod(2);
    let mine: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![mine[1]])]);
    cast(&mut g, catalog::juxtapose(), &[crabomination::game::types::Target::Player(1)]);
    let of = |id| g.battlefield_find(id).unwrap().controller;
    assert_eq!([of(mine[0]), of(mine[1]), of(theirs)], [0, 1, 0]);
}

/// Green Sun's Twilight at X = 5: "onto the battlefield or into your hand".
#[test]
fn green_suns_twilight_may_keep_them_in_hand() {
    assert!(format!("{:?}", catalog::green_suns_twilight().effect).contains("may_keep_in_hand: true"));
}

/// Call from the Grave picks the graveyard first: one body among many cards is as likely as the many.
#[test]
fn call_from_the_grave_picks_a_graveyard_first() {
    let mut lone = 0;
    for seed in 0..40 {
        let mut g = pod(2);
        g.rng = crabomination::game::rng::GameRng::seeded(seed);
        let only = bury(&mut g, 1, catalog::grizzly_bears());
        for _ in 0..12 {
            bury(&mut g, 0, catalog::craw_wurm());
        }
        cast(&mut g, catalog::call_from_the_grave(), &[]);
        lone += usize::from(on_board(&g, only));
    }
    assert!((10..=30).contains(&lone), "{lone} of 40");
}
