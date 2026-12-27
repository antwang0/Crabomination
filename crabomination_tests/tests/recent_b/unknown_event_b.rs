//! `decks::unknown_event_g` on, one test a rule.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, shortcut};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack, multi_player_game};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn mints(g: &mut GameState, seat: usize, effect: Effect) {
    resolve(g, &effect, CardId(0), seat);
}

#[test]
fn taller_than_most() {
    let mut g = pod(2);
    let judge = ready(&mut g, 0, catalog::the_judge_of_height());
    ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::ornithopter());
    ready(&mut g, 1, catalog::craw_wurm());
    assert_eq!(pt(&g, judge), (3, 6), "4, 2 and 10 against its 11");
}

#[test]
fn tokens_that_change_hands() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bloodspatter_vampire());
    mints(&mut g, 1, shortcut::create_clue());
    mints(&mut g, 0, shortcut::create_clue());
    assert_eq!((named(&g, "Blood"), named(&g, "Clue")), (1, 1));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dockbreacher());
    let held = cards(&g, 0);
    mints(&mut g, 1, shortcut::mint_treasures(3));
    mints(&mut g, 0, shortcut::mint_treasures(2));
    assert_eq!((named(&g, "Treasure"), cards(&g, 0) - held), (3, 2));
}

/// CR 103.5a / 902.5 — a vanguard card's hand modifier, and a mono eminence's, are in the opening hand and the maximum.
#[test]
fn cr_103_5a_the_opening_hand_takes_its_modifier() {
    let table = || {
        let mut g = multi_player_game(2);
        for seat in 0..2 {
            for _ in 0..40 {
                g.add_card_to_library(seat, catalog::island());
            }
        }
        g
    };
    let mut g = table();
    g.seat_vanguard(0, catalog::ashling_the_pilgrim_avatar());
    g.start_mulligan_phase();
    assert_eq!((cards(&g, 0), cards(&g, 1)), (6, 7));
    g.submit_decision(DecisionAnswer::TakeMulligan).unwrap();
    assert_eq!(cards(&g, 0), 6, "and again after a mulligan");
    let mut g = table();
    g.seat_commanders(0, vec![catalog::lorthos_tentacled_terror()]);
    g.seat_commanders(1, vec![catalog::theopholos_order_acolyte()]);
    g.start_mulligan_phase();
    assert_eq!((cards(&g, 0), g.players[0].max_hand_size), (8, Some(8)));
    assert_eq!((life(&g, 1), g.players[1].starting_life), (30, 30));
    // A deck of two colors has no eminence.
    let mut g = table();
    g.seat_commanders(0, vec![catalog::lorthos_tentacled_terror(), catalog::theopholos_order_acolyte()]);
    assert_eq!((life(&g, 0), g.players[0].max_hand_size), (20, Some(7)));
}

#[test]
fn numbers_named_in_secret() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Amount(3), DecisionAnswer::Amount(1)]);
    cast(&mut g, catalog::life_at_stake(), &[perm(bear)]);
    assert!(exiled(&g, bear));
    assert_eq!((life(&g, 0), life(&g, 1)), (17, 20));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Amount(1), DecisionAnswer::Amount(4)]);
    cast(&mut g, catalog::life_at_stake(), &[perm(bear)]);
    assert!(on_board(&g, bear));
    assert_eq!((life(&g, 0), life(&g, 1)), (17, 16));
}

#[test]
fn democracy() {
    let mut g = pod(3);
    let mut ev = vec![];
    g.set_monarch(1, &mut ev);
    enters(&mut g, 0, catalog::fioran_reformist());
    drain_stack(&mut g);
    assert_eq!(g.monarch, None);
    g.set_monarch(1, &mut ev);
    assert_eq!(g.monarch, None);
    for _ in 0..2 {
        ready(&mut g, 2, catalog::grizzly_bears());
    }
    let held = [cards(&g, 0), cards(&g, 2)];
    end_step(&mut g, 0);
    end_step(&mut g, 2);
    assert_eq!([cards(&g, 0) - held[0], cards(&g, 2) - held[1]], [0, 1]);
}

#[test]
fn affinity_for_affinity() {
    let mut g = pod(2);
    for _ in 0..4 {
        ready(&mut g, 0, catalog::frogmite());
    }
    let mite = hand(&mut g, 0, catalog::sojourners_enforcermite());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: mite, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
}

#[test]
fn whatever_happens_one_one() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::just_a_lil_guy(), &[perm(wurm)]);
    cast(&mut g, catalog::giant_growth(), &[perm(wurm)]);
    assert_eq!((pt(&g, wurm), has(&g, wurm, Keyword::Hexproof)), ((1, 1), true));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, wurm), (6, 4));
}

#[test]
fn fossils_on_show() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sue_everlasting_dinosaur());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    g.players[0].mana_pool.add(Color::Green, 4);
    let dig = GameAction::ActivateAbility { card_id: wurm, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(dig).unwrap();
    drain_stack(&mut g);
    let types = g.computed_permanent(wurm).unwrap().card_types().to_vec();
    assert_eq!(types, vec![crabomination::card::CardType::Artifact]);
    assert_eq!(count(&g, wurm, CounterType::Finality), 1);
}

#[test]
fn a_gate_that_looks_around() {
    let mut g = pod(2);
    let gate = ready(&mut g, 0, catalog::reflective_gate());
    let tap = |g: &mut GameState| {
        let a = GameAction::ActivateAbility { card_id: gate, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None };
        g.perform_action(a).ok();
        Color::ALL.map(|c| g.players[0].mana_pool.amount(c)).iter().sum::<u32>()
    };
    assert_eq!(tap(&mut g.clone()), 0);
    ready(&mut g, 1, catalog::grizzly_bears());
    assert_eq!(tap(&mut g), 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
}

#[test]
fn ratmanship() {
    let mut g = pod(2);
    let boss = ready(&mut g, 0, catalog::mister_cheddar_cheese_sliver());
    let sliver = ready(&mut g, 0, catalog::muscle_sliver());
    let kinds = g.computed_permanent(sliver).unwrap().subtypes().creature_types.clone();
    assert!(kinds.contains(&CreatureType::Rat));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let rat = ready(&mut g, 1, catalog::typhoid_rats());
    attack_all(&mut g, &[(sliver, 1), (boss, 1)]);
    assert!(!block(&mut g.clone(), &[(bear, sliver)]));
    assert!(block(&mut g, &[(rat, sliver)]));
}

#[test]
fn a_taxed_ninja() {
    let mut g = pod(2);
    let ids = g.seat_commanders(0, vec![catalog::monet_sensei_of_the_sewers()]);
    let monet = ids[0];
    g.commander_cast_count.insert(monet, 1);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    attack(&mut g, bear, 1);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 0;
    let slip = GameAction::Ninjutsu { ninja: monet, returning: bear };
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    assert!(g.perform_action(slip.clone()).is_err(), "two more for the time she was cast");
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(slip).unwrap();
    drain_stack(&mut g);
    let turtles = g.battlefield.iter().filter(|c| c.definition.name == "Turtle").map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(turtles.len(), 4);
    assert!(turtles.iter().all(|&t| tapped(&g, t) && g.attacking().iter().any(|a| a.attacker == t)));
}

#[test]
fn a_new_costume_each_morning() {
    let mut g = pod(2);
    g.rng.reseed(7);
    let fan = cast(&mut g, catalog::the_zabulous_cosplayer(), &[]);
    let Some(first) = g.battlefield_find(fan).map(|c| c.definition.name) else { return };
    assert_ne!(first, "The Zabulous Cosplayer");
    upkeep(&mut g, 0);
    let next = g.battlefield_find(fan).map(|c| c.definition.name);
    assert_ne!(next, Some(first), "a one-in-thousands coincidence aside");
}

#[test]
fn backwards_counters() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::uh_squen_and_cragg_made_a_card());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    g.battlefield_find_mut(wurm).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::MinusOneMinusOne, 3);
    g.check_state_based_actions();
    assert_eq!((pt(&g, wurm), pt(&g, bear)), ((4, 2), (5, 5)));
}

#[test]
fn a_show_with_three_guests() {
    let mut g = pod(2);
    let sphere = ready(&mut g, 0, catalog::the_mysterious_sphere());
    for def in [catalog::island(), catalog::grizzly_bears(), catalog::divination()] {
        on_top(&mut g, 0, def);
    }
    for _ in 0..3 {
        g.battlefield_find_mut(sphere).unwrap().tapped = false;
        assert!(activate(&mut g, sphere, 0, &[]));
    }
    assert_eq!(life(&g, 0), 23);
    let held = cards(&g, 0);
    script(&mut g, [yes(), yes(), yes()]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((cards(&g, 0) - held, g.players[0].graveyard.len()), (2, 3));
    let bear = tokens(&g, 0)[0];
    assert!(has(&g, bear, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(!on_board(&g, bear));
}

#[test]
fn feelings_shared() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_sad_creaturez());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!attack(&mut g.clone(), bear, 1));
    assert!(activate(&mut g, bear, 0, &[]));
    assert_eq!((pt(&g, bear), life(&g, 0)), ((3, 3), 21));
    assert!(attack(&mut g, bear, 1));
    let _ = (PlayerRef::You, Target::Player(0));
}

/// The event's two teams: seats 0 and 2 on one, seat 1 on the other.
#[test]
fn which_team_are_you_on() {
    let on = |seat, def: crabomination::card::CardDefinition| {
        let mut g = pod(2);
        let id = ready(&mut g, seat, def);
        (g, id)
    };
    let (g, cat) = on(0, catalog::unclaimed_cat());
    assert!(has(&g, cat, Keyword::Lifelink) && !has(&g, cat, Keyword::Toxic(1)));
    let (g, cat) = on(1, catalog::unclaimed_cat());
    assert!(!has(&g, cat, Keyword::Lifelink) && has(&g, cat, Keyword::Toxic(1)));
    for seat in 0..2 {
        let (mut g, _) = on(seat, catalog::furnace_oriflamme());
        let bear = ready(&mut g, seat, catalog::grizzly_bears());
        assert_eq!(pt(&g, bear), (3, 2));
        assert_eq!((has(&g, bear, Keyword::Haste), has(&g, bear, Keyword::Trample)), (seat == 0, seat == 1));
    }
    let mut g = pod(2);
    assert!(legal(&g, catalog::good_knight(), &[]) && !legal(&g, catalog::bad_knight(), &[]));
    cast(&mut g, catalog::team_acceleration(), &[]);
    assert_eq!(named(&g, "Warrior"), 2);
    let (wurm, bear) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::draw_team_lines(), &[]);
    assert!(!on_board(&g, wurm) && on_board(&g, bear));
    cast(&mut g, catalog::unclaimed_blessing(), &[perm(bear)]);
    assert!(pt(&g, bear) == (3, 3) && has(&g, bear, Keyword::Lifelink));
    let (ring, plate) = (on_top(&mut g, 0, catalog::sol_ring()), on_top(&mut g, 0, catalog::platinum_angel()));
    enters(&mut g, 0, catalog::tricky_mage());
    enters(&mut g, 0, catalog::team_mage());
    assert!(in_hand(&g, 0, ring) && in_hand(&g, 0, plate));
    // {1} less for one team, green for life from the other.
    let tanadon = catalog::unclaimed_tanadon();
    assert!(tanadon.self_cost_reduction_if.is_some() && tanadon.alternative_cost.unwrap().condition.is_some());
}

#[test]
fn a_dial_and_a_bin() {
    let mut g = pod(2);
    let dial = enters(&mut g, 0, catalog::power_level_analyzer());
    assert!((1..=9).contains(&count(&g, dial, CounterType::PlusOnePlusOne)));

    let mut g = pod(2);
    let gull = enters(&mut g, 0, catalog::bin_chicken());
    let food = tokens(&g, 0)[0];
    let life = g.players[0].life;
    on_top(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, food, 1, &[]), "as Junk: exile the top card");
    assert_eq!((g.players[0].life, g.exile.len()), (life, 1));
    destroy(&mut g, gull);
    bury(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, gull, 0, &[]));
    assert!(on_board(&g, gull));
}

#[test]
fn unknown_event_shores() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Blue)]);
    let shores = enters(&mut g, 0, catalog::unknown_event_shores());
    assert!(activate(&mut g, shores, 0, &[]));
    let pool = &g.players[0].mana_pool;
    assert_eq!(pool.amount(Color::Blue), pool.amount(Color::Green) + 1);
}
