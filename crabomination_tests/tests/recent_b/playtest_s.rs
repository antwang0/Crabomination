//! `decks::playtest_s` — playtest and Pride cards the ordinary rules carry whole.

use crabomination::card::Keyword;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::Target;
use crabomination::game::{GameAction, TurnStep, drain_stack};

use super::cmdr_kit::*;

#[test]
fn a_helm_against_all_of_them() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let helm = ready(&mut g, 0, catalog::tinfoil_helm());
    g.battlefield_find_mut(helm).unwrap().attached_to = Some(bear);
    assert_eq!(pt(&g, bear), (4, 4));
    // A Bird and a hybrid creature can't block it; a Bear can.
    for (def, blocks) in [(catalog::storm_crow(), false), (catalog::kitchen_finks(), false), (catalog::grizzly_bears(), true)] {
        let mut g = g.clone();
        let wall = ready(&mut g, 1, def);
        assert!(attack(&mut g, bear, 1));
        assert_eq!(block(&mut g, &[(wall, bear)]), blocks);
    }
}

/// Yours was worth as much: a nonland card of theirs is gone until it leaves. A lesser one takes nothing.
#[test]
fn a_river_warlock_compares_the_discards() {
    let steal = |mine: crabomination::card::CardDefinition| {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::the_river_warlock());
        for (seat, top) in [(0, mine), (1, catalog::opt())] {
            g.players[seat].library.clear();
            g.add_card_to_library(seat, top);
        }
        let gem = hand(&mut g, 1, catalog::serra_angel());
        assert!(attack(&mut g, id, 1));
        drain_stack(&mut g);
        let taken = [g.players[1].hand.len(), g.exile.len()];
        destroy(&mut g, id);
        drain_stack(&mut g);
        (taken, in_hand(&g, 1, gem) || in_graveyard(&g, 1, gem))
    };
    assert_eq!(steal(catalog::craw_wurm()), ([0, 1], true));
    assert_eq!(steal(catalog::island()).0, [1, 0]);
}

/// CR 701.38: a vote each, from you on. War from an opponent is a counter and a fight with them.
#[test]
fn felothar_hears_the_vote() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::felothar_rights_and_wrongs());
    script(&mut g, [1, 0, 1].map(DecisionAnswer::Amount));
    let (held, was) = (cards(&g, 0), life(&g, 0));
    begin(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert_eq!((pt(&g, id), cards(&g, 0) - held, was - life(&g, 0)), ((6, 6), 2, 2));
    assert!(!attack(&mut g.clone(), id, 2), "it goes for the one who wanted war");
    assert!(attack(&mut g, id, 1));
}

#[test]
fn ral_and_what_he_leaves_behind() {
    let mut g = pod(2);
    let ral = ready(&mut g, 0, catalog::ral_smitten_with_order());
    let tomik = ready(&mut g, 0, catalog::tomik_distinguished_advokist());
    let up = GameAction::ActivateLoyaltyAbility { card_id: ral, ability_index: 0, target: Some(perm(tomik)), x_value: None };
    g.battlefield_find_mut(ral).unwrap().counters.insert(crabomination::card::CounterType::Loyalty, 8);
    let mut plus = g.clone();
    plus.perform_action(up).unwrap();
    drain_stack(&mut plus);
    assert_eq!((pt(&plus, tomik), has(&plus, tomik, Keyword::DoubleStrike)), ((3, 4), true));
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let down = GameAction::ActivateLoyaltyAbility { card_id: ral, ability_index: 2, target: None, x_value: None };
    g.perform_action(down).unwrap();
    drain_stack(&mut g);
    cast(&mut g, catalog::opt(), &[]);
    let was = life(&g, 1);
    flood(&mut g, 0);
    let again = GameAction::CastFlashback { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(again).unwrap();
    drain_stack(&mut g);
    assert_eq!((was - life(&g, 1), exiled(&g, bolt)), (6, true), "the bolt and one copy, for the Opt before it");
}

#[test]
fn it_is_coming() {
    let mut g = pod(2);
    let spawn = hand(&mut g, 0, catalog::infernal_spawn_of_evil());
    let was = life(&g, 1);
    flood(&mut g, 0);
    assert!(!activate(&mut g.clone(), spawn, 0, &[Target::Player(1)]), "in your upkeep");
    upkeep(&mut g, 0);
    assert!(activate(&mut g, spawn, 0, &[Target::Player(1)]));
    assert_eq!((was - life(&g, 1), in_hand(&g, 0, spawn)), (1, true));
    assert!(!activate(&mut g, spawn, 0, &[Target::Player(1)]), "once a turn");
}

#[test]
fn a_bear_is_crowned() {
    use crabomination::card::{CreatureType, Supertype};
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let held = cards(&g, 0);
    cast(&mut g, catalog::coronation_of_the_wilds(), &[perm(bear)]);
    let now = g.computed_permanent(bear).unwrap();
    assert!(now.subtypes().creature_types.contains(&CreatureType::Noble) && now.subtypes().creature_types.contains(&CreatureType::Bear));
    assert!(now.supertypes().contains(&Supertype::Legendary));
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn a_growth_goes_the_other_way() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let nerd = ready(&mut g, 1, catalog::surprise_nerd());
    cast(&mut g, catalog::giant_growth(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (3, 1));
    destroy(&mut g, nerd);
    cast(&mut g, catalog::giant_growth(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (6, 4));
}

#[test]
fn an_iguana_goes_first() {
    let mut g = pod(3);
    hand(&mut g, 0, catalog::impatient_iguana());
    g.fire_start_of_game_effects();
    assert_eq!(g.starting_player, 0, "already first");
    hand(&mut g, 2, catalog::impatient_iguana());
    g.fire_start_of_game_effects();
    assert_eq!((g.starting_player, g.active_player_idx, g.player_with_priority()), (2, 2, 2));
}

#[test]
fn a_bank_keeps_its_card() {
    let mut g = pod(2);
    let held = cards(&g, 0);
    let id = cast(&mut g, catalog::memory_bank(), &[]);
    assert_eq!((cards(&g, 0), exiled(&g, id)), (held + 1, true));
}

#[test]
fn mana_max_burns_what_is_left_lying() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::mana_max_afterburner());
    for tap in [false, false, true] {
        let land = ready(&mut g, 1, catalog::island());
        g.battlefield_find_mut(land).unwrap().tapped = tap;
    }
    let was = life(&g, 1);
    end_step(&mut g, 1);
    assert_eq!(was - life(&g, 1), 2);
    // Two mana left in seat 2's pool as a step ends: one Treasure each for the other two.
    let mut g = pod(3);
    ready(&mut g, 0, catalog::mana_max_afterburner());
    g.players[2].mana_pool.add(crabomination::mana::Color::Red, 2);
    let turn = g.turn_number;
    while g.step == TurnStep::PreCombatMain && g.turn_number == turn {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(&mut g);
    assert_eq!([0, 1, 2].map(|s| tokens(&g, s).len()), [1, 1, 0]);
}
