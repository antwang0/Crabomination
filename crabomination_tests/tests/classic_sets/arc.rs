//! Archenemy (CR 314 / 900 / 904) — the scheme deck, setting schemes in
//! motion, the 904.10 abandon SBA and ongoing schemes (`catalog::sets::arc`).

use crabomination::card::{CardType, Supertype};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::*;
use crabomination::mana::Color;

/// A two-player Archenemy game with seat 0 as the archenemy.
fn archenemy_game(schemes: Vec<crabomination::card::CardDefinition>) -> GameState {
    let mut g = two_player_game();
    g.apply_format(crabomination::format::Format::Archenemy);
    g.seat_archenemy(0, schemes);
    g.step = TurnStep::Upkeep;
    g.priority.player_with_priority = 0;
    g
}

/// Walk from upkeep into the precombat main phase, resolving what triggers.
fn to_main(g: &mut GameState) {
    while g.step != TurnStep::PreCombatMain {
        let _ = g.advance_step(Vec::new());
    }
    drain_stack(g);
}

/// CR 904.5 / 904.6 — the archenemy starts at 40 and takes the first turn.
#[test]
fn cr_904_5_archenemy_starts_at_forty_and_goes_first() {
    let g = archenemy_game(vec![catalog::i_delight_in_your_convulsions()]);
    assert_eq!(g.players[0].life, 40);
    assert_eq!(g.players[1].life, 20);
    assert_eq!(g.active_player_idx, 0);
}

/// CR 904.2a-b — everyone but the archenemy is one team: they aren't each
/// other's opponents.
#[test]
fn cr_904_2_the_other_players_are_one_team() {
    for archenemy in [0, 2] {
        let mut g = multi_player_game(4);
        g.seat_archenemy(archenemy, vec![catalog::i_delight_in_your_convulsions()]);
        for seat in 0..4 {
            let mut foes = g.opponents_of(seat);
            foes.sort_unstable();
            let want: Vec<usize> = if seat == archenemy {
                (0..4).filter(|&s| s != archenemy).collect()
            } else {
                vec![archenemy]
            };
            assert_eq!(foes, want, "archenemy {archenemy}, seat {seat}");
        }
    }
}

/// CR 904.9 — the top scheme is set in motion as the precombat main begins,
/// and its "when you set this scheme in motion" trigger resolves.
#[test]
fn cr_904_9_precombat_main_sets_the_top_scheme_in_motion() {
    let mut g = archenemy_game(vec![catalog::i_delight_in_your_convulsions()]);
    assert_eq!(g.players[0].scheme_deck.len(), 1);
    to_main(&mut g);
    assert_eq!(g.players[1].life, 17, "drained for 3");
    assert_eq!(g.players[0].life, 43);
}

/// CR 904.10 — a non-ongoing scheme is abandoned to the bottom of the scheme
/// deck once its triggers have left the stack.
#[test]
fn cr_904_10_a_finished_scheme_is_abandoned() {
    let mut g = archenemy_game(vec![
        catalog::i_delight_in_your_convulsions(),
        catalog::delight_in_the_hunt(),
    ]);
    to_main(&mut g);
    let _ = g.check_state_based_actions();
    assert!(g.face_up_schemes(0).is_empty(), "swept off the command zone");
    assert_eq!(g.players[0].scheme_deck.len(), 2, "back on the bottom");
    assert_eq!(
        g.players[0].scheme_deck.last().unwrap().definition.name,
        "I Delight in Your Convulsions",
        "bottom of the deck, so the next scheme is a fresh one"
    );
}

/// CR 314.2 / 904.11 — an ongoing scheme stays face up in the command zone.
#[test]
fn cr_904_11_an_ongoing_scheme_stays_face_up() {
    let mut g = archenemy_game(vec![catalog::fear_my_authority()]);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    to_main(&mut g);
    let _ = g.check_state_based_actions();
    assert_eq!(g.face_up_schemes(0).len(), 1);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4), "+2/+2 from the command zone");
    assert!(cp.keywords().contains(&crabomination::card::Keyword::Fear));
}

/// CR 904.8 — an ongoing scheme's static functions from the command zone.
#[test]
fn cr_904_8_ongoing_scheme_static_locks_opponents_to_one_spell() {
    let mut g = archenemy_game(vec![catalog::i_bask_in_your_silent_awe()]);
    to_main(&mut g);
    let _ = g.check_state_based_actions();
    assert_eq!(g.face_up_schemes(0).len(), 1);
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[1].mana_pool.add(c, 20);
    }
    let first = g.add_card_to_hand(1, catalog::lightning_bolt());
    let second = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: first,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("first spell is fine");
    drain_stack(&mut g);
    g.priority.player_with_priority = 1;
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: second,
            target: Some(Target::Player(0)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_err(),
        "the second is locked out"
    );
}

/// CR 701.33 — an ongoing scheme abandons itself when its condition fires.
#[test]
fn cr_701_33_fear_my_authority_abandons_when_the_life_isnt_paid() {
    let mut g = archenemy_game(vec![catalog::fear_my_authority()]);
    to_main(&mut g);
    let _ = g.check_state_based_actions();
    assert_eq!(g.face_up_schemes(0).len(), 1);
    // Broke: the 3-life payment is impossible, so the else_ branch abandons.
    g.players[0].life = 2;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.face_up_schemes(0).is_empty(), "abandoned");
    assert_eq!(g.players[0].scheme_deck.len(), 1);
}

/// CR 314.2 — schemes are never permanents and never castable.
#[test]
fn cr_314_2_schemes_are_not_permanents() {
    let def = catalog::i_delight_in_your_convulsions();
    assert_eq!(def.card_types, vec![CardType::Scheme]);
    assert!(!def.is_permanent());
    assert!(catalog::fear_my_authority().supertypes.contains(&Supertype::Ongoing));
    assert!(catalog::fear_my_authority().is_ongoing_scheme());
    assert!(!catalog::i_delight_in_your_convulsions().is_ongoing_scheme());
}

/// Evil Comes to Fruition scales off ten lands.
#[test]
fn evil_comes_to_fruition_scales_with_lands() {
    let mut g = archenemy_game(vec![catalog::evil_comes_to_fruition()]);
    to_main(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Plant").count(), 7);

    let mut g = archenemy_game(vec![catalog::evil_comes_to_fruition()]);
    for _ in 0..10 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    to_main(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Elemental").count(), 7);
}

/// Delight in the Hunt mints a Horror and fogs your board.
#[test]
fn delight_in_the_hunt_mints_a_horror_and_fogs() {
    let mut g = archenemy_game(vec![catalog::delight_in_the_hunt()]);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    to_main(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Horror"));
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Red, 5);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 0, "prevented");
}

/// All in Good Time hands the archenemy an extra turn.
#[test]
fn all_in_good_time_grants_an_extra_turn() {
    let mut g = archenemy_game(vec![catalog::all_in_good_time()]);
    to_main(&mut g);
    assert!(g.players[0].extra_turns > 0);
}

/// Kneel Before My Legions' second mode pumps the team.
#[test]
fn kneel_before_my_legions_pumps_on_mode_one() {
    let mut g = archenemy_game(vec![catalog::kneel_before_my_legions()]);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Mode(1),
    ]));
    to_main(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (5, 5));
    assert!(cp.keywords().contains(&crabomination::card::Keyword::Vigilance), "and vigilance");
    assert!(cp.keywords().contains(&crabomination::card::Keyword::Trample), "and trample");
}

/// Embrace My Diabolical Vision refills both sides.
#[test]
fn embrace_my_diabolical_vision_refills_hands() {
    let mut g = archenemy_game(vec![catalog::embrace_my_diabolical_vision()]);
    for seat in 0..2 {
        for _ in 0..12 {
            g.add_card_to_library(seat, catalog::grizzly_bears());
        }
        g.players[seat].hand.clear();
    }
    to_main(&mut g);
    assert_eq!(g.players[0].hand.len(), 7);
    assert_eq!(g.players[1].hand.len(), 4);
}

/// What each of these does when it is set in motion, on a board with a Bear on
/// either side, one of the opponent's a bigger one with an Aura's worth of
/// artifacts beside it.
#[test]
fn schemes_do_what_they_say() {
    struct Seen {
        /// Before, and after.
        was: GameState,
        g: GameState,
    }
    impl Seen {
        fn made(&self, name: &str) -> usize {
            self.g.battlefield.iter().filter(|c| c.definition.name == name && c.controller == 0).count()
        }
        fn theirs(&self) -> usize {
            self.g.battlefield.iter().filter(|c| c.controller == 1).count()
        }
        fn drew(&self) -> usize {
            self.g.players[0].hand.len() - self.was.players[0].hand.len()
        }
        fn lost(&self) -> i32 {
            self.was.players[1].life - self.g.players[1].life
        }
    }
    /// They have a Bear, a Hill Giant, two Sol Rings and three Islands: seven.
    fn run(scheme: crabomination::card::CardDefinition, lands: usize) -> Seen {
        let mut g = archenemy_game(vec![scheme]);
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        for _ in 0..lands {
            g.add_card_to_battlefield(0, catalog::forest());
        }
        for card in [catalog::grizzly_bears(), catalog::hill_giant(), catalog::sol_ring(), catalog::sol_ring()] {
            g.add_card_to_battlefield(1, card);
        }
        for _ in 0..3 {
            g.add_card_to_battlefield(1, catalog::island());
        }
        for seat in 0..2 {
            for _ in 0..20 {
                g.add_card_to_library(seat, catalog::plains());
            }
            for _ in 0..4 {
                g.add_card_to_hand(seat, catalog::lightning_bolt());
            }
        }
        let was = g.clone();
        to_main(&mut g);
        g.check_state_based_actions();
        Seen { was, g }
    }
    let theirs = 7;

    assert_eq!(run(catalog::behold_the_power_of_destruction(), 0).theirs(), 3, "their lands stay");
    assert_eq!(run(catalog::know_naught_but_fire(), 0).lost(), 4, "a point a card");
    assert_eq!(run(catalog::look_skyward_and_despair(), 0).made("Dragon"), 1);
    let useful = run(catalog::make_yourself_useful(), 0);
    assert_eq!(useful.theirs(), theirs - 1);
    assert!(useful.g.players[0].life > useful.was.players[0].life);
    assert_eq!(run(catalog::my_wealth_will_bury_you(), 0).made("Treasure"), 4, "never fewer than four");
    assert_eq!(run(catalog::no_one_will_hear_your_cries(), 0).theirs(), theirs - 1, "one creature is kept");
    assert_eq!(run(catalog::pay_tribute_to_me(), 5).theirs(), theirs - 1);
    assert_eq!(run(catalog::pay_tribute_to_me(), 6).theirs(), theirs - 2, "two off six lands");
    assert_eq!(run(catalog::roots_of_all_evil(), 0).made("Saproling"), 5);
    let ooze = run(catalog::rot_like_the_scum_you_are(), 0);
    let id = ooze.g.battlefield.iter().find(|c| c.definition.name == "Ooze").unwrap().id;
    assert_eq!(ooze.g.computed_permanent(id).map(|c| (c.power, c.toughness)), Some((5, 5)), "2/2 and three lands");
    assert_eq!(run(catalog::the_iron_guardian_stirs(), 0).made("Golem"), 1);
    assert_eq!(run(catalog::the_mighty_will_fall(), 0).lost(), 7);
    let refuge = run(catalog::there_is_no_refuge(), 0);
    assert_eq!(refuge.made("Horror"), 1);
    assert_eq!(refuge.theirs(), theirs - 1, "three damage takes either of their creatures");
    let world = run(catalog::this_world_belongs_to_me(), 0);
    assert_eq!(world.drew(), 2);
    assert_eq!(run(catalog::tooth_claw_and_tail(), 0).theirs(), theirs - 3);
    let mine = run(catalog::whats_yours_is_now_mine(), 0);
    assert_eq!(mine.theirs(), theirs - 1);
    assert_eq!(run(catalog::you_are_unworthy_of_mercy(), 5).theirs(), theirs - 1);
    assert_eq!(run(catalog::you_are_unworthy_of_mercy(), 6).theirs(), theirs - 3);
    assert_eq!(run(catalog::realms_befitting_my_majesty(), 0).was.players[0].library.len(), 20);
}

/// Drench the Soil in Their Blood: a second combat after this main phase, with
/// everyone on guard.
#[test]
fn drench_the_soil_in_their_blood_adds_a_combat() {
    let mut g = archenemy_game(vec![catalog::drench_the_soil_in_their_blood()]);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    to_main(&mut g);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&crabomination::card::Keyword::Vigilance));
    let turn = g.turn_number;
    let mut combats = 0;
    while g.turn_number == turn && g.active_player_idx == 0 {
        let _ = g.advance_step(Vec::new());
        combats += usize::from(g.step == TurnStep::BeginCombat);
        if g.step == TurnStep::End {
            break;
        }
    }
    assert_eq!(combats, 2);
}

/// Introductions Are in Order: a creature from the library, or one from the hand
/// onto the battlefield.
#[test]
fn introductions_are_in_order_finds_or_plays_a_creature() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    for mode in [0, 1] {
        let mut g = archenemy_game(vec![catalog::introductions_are_in_order()]);
        let wurm = g.add_card_to_library(0, catalog::craw_wurm());
        let giant = g.add_card_to_hand(0, catalog::hill_giant());
        let which = [DecisionAnswer::Search(Some(wurm)), DecisionAnswer::Cards(vec![giant])];
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(mode), which[mode].clone()]));
        to_main(&mut g);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == wurm), mode == 0);
        assert_eq!(g.battlefield_find(giant).is_some(), mode == 1);
    }
}

/// My Genius Knows No Bounds: what you pay is what you get.
#[test]
fn my_genius_knows_no_bounds_pays_x() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = archenemy_game(vec![catalog::my_genius_knows_no_bounds()]);
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::plains());
        g.add_card_to_battlefield(0, catalog::forest());
    }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(3)]));
    to_main(&mut g);
    assert_eq!((g.players[0].hand.len(), g.players[0].life), (3, 43));
}
