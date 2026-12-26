//! Judge questions, eleventh part: copies, lands under Blood Moon, layers, and entering.

use crabomination::card::{CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::judge_kit::*;

#[test]
fn cr_707_5_a_copy_makes_its_own_choice() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    let voice = cast(&mut g, catalog::voice_of_all(), &[]);
    assert!(has(&g, voice, Keyword::Protection(Color::Red)));
    // The Clone chooses a color of its own.
    script(&mut g, [DecisionAnswer::Cards(vec![voice]), DecisionAnswer::Color(Color::Black)]);
    let clone = cast(&mut g, catalog::clone_card(), &[]);
    assert_eq!(name(&g, clone), "Voice of All", "{}", asked(&g));
    assert!(has(&g, clone, Keyword::Protection(Color::Black)) && !has(&g, clone, Keyword::Protection(Color::Red)));
}

#[test]
fn cr_707_9_a_clone_of_an_altered_copy() {
    // Dack's Duplicate's "except it has haste and dethrone" is copiable; a pump is not.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let dup = cast_copy(&mut g, catalog::dacks_duplicate(), bear);
    assert!(has(&g, dup, Keyword::Haste));
    cast(&mut g, catalog::giant_growth(), &[perm(dup)]);
    let clone = cast_copy(&mut g, catalog::clone_card(), dup);
    assert!(has(&g, clone, Keyword::Haste) && !g.battlefield_find(clone).unwrap().definition.triggered_abilities.is_empty());
    assert_eq!(pt(&g, clone), (2, 2));
    // CR 707.9b — a 7/7 Gargantuan Bears is copied at 7/7.
    let garg = cast_copy(&mut g, catalog::quicksilver_gargantuan(), bear);
    assert_eq!((name(&g, garg), pt(&g, garg)), ("Grizzly Bears", (7, 7)));
    let clone = cast_copy(&mut g, catalog::clone_card(), garg);
    assert_eq!(pt(&g, clone), (7, 7));
}

#[test]
fn cr_707_9_helm_of_the_host_and_a_legend() {
    let mut g = pod(2);
    let thalia = ready(&mut g, 0, catalog::thalia_guardian_of_thraben());
    let helm = ready(&mut g, 0, catalog::helm_of_the_host());
    g.battlefield_find_mut(helm).unwrap().attached_to = Some(thalia);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(named(&g, "Thalia, Guardian of Thraben"), 2);
    g.step = TurnStep::PreCombatMain;
    // A Clone of the token isn't legendary either.
    let token = tokens(&g, 0)[0];
    assert!(has(&g, token, Keyword::Haste));
    let clone = cast_copy(&mut g, catalog::clone_card(), token);
    assert!(on_board(&g, clone));
    assert_eq!(named(&g, "Thalia, Guardian of Thraben"), 3);
    assert!(!has(&g, clone, Keyword::Haste), "'that token gains haste' is not part of the copy");
}

#[test]
fn cr_707_sakashima_keeps_its_name() {
    let mut g = pod(2);
    let thalia = ready(&mut g, 0, catalog::thalia_guardian_of_thraben());
    let sak = cast_copy(&mut g, catalog::sakashima_the_impostor(), thalia);
    assert!(on_board(&g, thalia) && on_board(&g, sak));
    assert_eq!((name(&g, sak), pt(&g, sak)), ("Sakashima the Impostor", (2, 1)));
    assert!(has(&g, sak, Keyword::FirstStrike));
}

#[test]
fn cr_614_12_lands_entering_under_a_blood_moon() {
    let mut g = pod(2);
    let moon = ready(&mut g, 1, catalog::blood_moon());
    // It enters as a Mountain: untapped, nothing asked, nothing scried.
    let temple = hand(&mut g, 0, catalog::temple_of_silence());
    g.perform_action(GameAction::PlayLand(temple)).unwrap();
    assert!(g.stack.is_empty() && !tapped(&g, temple));
    // Dark Depths came in without counters, so it goes the moment the Moon does.
    let depths = enters(&mut g, 0, catalog::dark_depths());
    assert_eq!(count(&g, depths, CounterType::Ice), 0);
    destroy(&mut g, moon);
    assert!(!on_board(&g, depths));
    assert_eq!(named(&g, "Marit Lage"), 1);
}

#[test]
fn cr_614_12_a_shock_land_under_a_blood_moon() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::blood_moon());
    script(&mut g, [yes()]);
    let garden = hand(&mut g, 0, catalog::temple_garden());
    g.perform_action(GameAction::PlayLand(garden)).unwrap();
    assert!(!tapped(&g, garden));
    assert_eq!(life(&g, 0), 20, "a Mountain asks for no life");
    // A basic is a basic.
    let island = ready(&mut g, 0, catalog::island());
    assert!(g.computed_permanent(island).unwrap().subtypes().land_types.contains(&crabomination::card::LandType::Island));
}

#[test]
fn cr_613_8_yavimaya_loses_its_ability_to_the_moon() {
    use crabomination::card::LandType::{Forest, Mountain};
    let types = |g: &crabomination::game::GameState, id| g.computed_permanent(id).unwrap().subtypes().land_types.to_vec();
    for moon_first in [true, false] {
        let mut g = pod(2);
        if moon_first {
            ready(&mut g, 1, catalog::blood_moon());
        }
        let yav = ready(&mut g, 0, catalog::yavimaya_cradle_of_growth());
        if !moon_first {
            ready(&mut g, 1, catalog::blood_moon());
        }
        let island = ready(&mut g, 0, catalog::island());
        assert!(!types(&g, island).contains(&Forest), "Moon first: {moon_first}");
        assert_eq!(types(&g, yav), vec![Mountain]);
    }
}

#[test]
fn cr_613_1f_a_jailer_over_the_graveyards() {
    let mut g = pod(2);
    let jailer = enters(&mut g, 1, catalog::yixlid_jailer());
    settle(&mut g);
    flood(&mut g, 0);
    let twice = bury(&mut g, 0, catalog::think_twice());
    let flash = GameAction::CastFlashback { card_id: twice, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(flash.clone()).is_err());
    // Persist and dies triggers look back at the battlefield, so they are not touched.
    let finks = ready(&mut g, 0, catalog::kitchen_finks());
    destroy(&mut g, finks);
    assert!(on_board(&g, finks));
    // A creature that would return itself from the graveyard doesn't trigger there.
    destroy(&mut g, jailer);
    assert!(g.perform_action(flash).is_ok());
}

#[test]
fn cr_704_a_bolt_and_a_goyf() {
    // Tarmogoyf 1/2 with a creature in a graveyard; the Bolt is there too before anything checks: 2/3 with 3 damage.
    let mut g = pod(2);
    bury(&mut g, 1, catalog::grizzly_bears());
    let goyf = ready(&mut g, 1, catalog::tarmogoyf());
    assert_eq!(pt(&g, goyf), (1, 2));
    cast(&mut g, catalog::lightning_bolt(), &[perm(goyf)]);
    assert!(!on_board(&g, goyf));
    let mut g = pod(2);
    bury(&mut g, 1, catalog::grizzly_bears());
    bury(&mut g, 1, catalog::divination());
    let goyf = ready(&mut g, 1, catalog::tarmogoyf());
    assert_eq!(pt(&g, goyf), (2, 3));
    cast(&mut g, catalog::lightning_bolt(), &[perm(goyf)]);
    assert!(on_board(&g, goyf), "a 3/4 by the time state-based actions look");
    assert_eq!(pt(&g, goyf), (3, 4));
}

#[test]
fn cr_613_a_type_given_everywhere() {
    // Arcane Adaptation reaches the hand and the stack: a Bolt-like tribal discount, a Cavern's color.
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    enters(&mut g, 0, catalog::arcane_adaptation());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Goblin));
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!g.computed_permanent(theirs).unwrap().subtypes().creature_types.contains(&CreatureType::Goblin));
    let warchief = ready(&mut g, 0, catalog::goblin_warchief());
    let _ = warchief;
    // Goblin spells you cast cost {1} less: a Grizzly Bears for {G}.
    let id = hand(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Green, 1);
    let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_ok());
}

#[test]
fn cr_613_4_a_lignified_drake_and_a_pump() {
    let mut g = pod(2);
    let drake = ready(&mut g, 1, catalog::crackling_drake());
    bury(&mut g, 1, catalog::divination());
    assert_eq!(pt(&g, drake), (1, 4));
    cast(&mut g, catalog::giant_growth(), &[perm(drake)]);
    cast(&mut g, catalog::lignify(), &[perm(drake)]);
    assert_eq!(pt(&g, drake), (3, 7), "0/4, and the Growth on top whenever it came");
    assert!(!flying(&g, drake));
}

#[test]
fn cr_613_swamps_that_are_creatures() {
    let mut g = pod(2);
    let urborg = ready(&mut g, 0, catalog::urborg_tomb_of_yawgmoth());
    let forest = ready(&mut g, 1, catalog::forest());
    ready(&mut g, 0, catalog::kormus_bell());
    assert_eq!((pt(&g, forest), pt(&g, urborg)), ((1, 1), (1, 1)));
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert!(!on_board(&g, forest) && !on_board(&g, urborg));
}

#[test]
fn cr_603_2c_life_gained_in_two_events() {
    // Two lifelinkers hit at once: two gains, two triggers. One gain of four is one.
    let mut g = pod(2);
    let mate = ready(&mut g, 0, catalog::ajanis_pridemate());
    let a = ready(&mut g, 0, catalog::vampire_nighthawk());
    let b = ready(&mut g, 0, catalog::vampire_nighthawk());
    fight_out(&mut g, &[(a, 1), (b, 1)], &[]);
    assert_eq!((count(&g, mate, CounterType::PlusOnePlusOne), life(&g, 0)), (2, 24));
}

#[test]
fn cr_603_6a_creatures_entering_together_see_each_other() {
    let mut g = pod(2);
    let warden = ready(&mut g, 0, catalog::soul_warden());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(life(&g, 0), 22);
    let _ = warden;
    // Cathars' Crusade: three enter, three triggers, each of them on all.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::cathars_crusade());
    cast(&mut g, catalog::captains_call(), &[]);
    let soldiers = tokens(&g, 0);
    assert_eq!(soldiers.len(), 3);
    assert!(soldiers.iter().all(|&s| pt(&g, s) == (4, 4)));
}

#[test]
fn cr_603_10a_artists_see_the_whole_wrath() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::blood_artist());
    ready(&mut g, 0, catalog::zulaport_cutthroat());
    ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1)); 0]);
    cast(&mut g, catalog::wrath_of_god(), &[]);
    // Artist: three deaths. Cutthroat: its own controller's two.
    assert_eq!(life(&g, 0), 25);
    assert_eq!(life(&g, 1) + life(&g, 2), 40 - 3 - 4);
}

#[test]
fn cr_121_2_two_sphinxes_and_one_draw() {
    // Consecrated Sphinx: "an opponent draws a card, you may draw two", one trigger a card.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::consecrated_sphinx());
    let held = cards(&g, 0);
    script(&mut g, [yes(), yes()]);
    draws(&mut g, 1, 2);
    assert_eq!(cards(&g, 0), held + 4);
}

#[test]
fn cr_707_a_leveled_creature_is_copied_at_level_zero() {
    let mut g = pod(2);
    let student = ready(&mut g, 0, catalog::student_of_warfare());
    put(&mut g, student, CounterType::Level, 7);
    assert_eq!(pt(&g, student), (4, 4));
    let clone = cast_copy(&mut g, catalog::clone_card(), student);
    assert_eq!(pt(&g, clone), (1, 1));
}

#[test]
fn cr_718_a_prototype_and_its_copies() {
    let mut g = pod(2);
    let rust = hand(&mut g, 0, catalog::rust_goliath());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastPrototype { card_id: rust, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, rust), (3, 5));
    let clone = cast_copy(&mut g, catalog::clone_card(), rust);
    assert_eq!(pt(&g, clone), (3, 5), "CR 718.3c: the prototype's numbers are copiable");
    // Flickered it is the whole Goliath.
    cast(&mut g, catalog::cloudshift(), &[perm(rust)]);
    assert_eq!(pt(&g, rust), (10, 10));
}

#[test]
fn cr_205_1b_an_animated_land_stays_a_land() {
    let mut g = pod(2);
    let tar = ready(&mut g, 0, catalog::celestial_colonnade());
    assert!(activate(&mut g, tar, 2, &[]));
    let c = g.computed_permanent(tar).unwrap();
    assert!(c.card_types().contains(&CardType::Land) && c.card_types().contains(&CardType::Creature));
    assert_eq!(pt(&g, tar), (4, 4));
    cast(&mut g, catalog::turn_to_frog(), &[perm(tar)]);
    assert_eq!(pt(&g, tar), (1, 1));
    // Frog and Colonnade both end with the turn.
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!g.computed_permanent(tar).unwrap().card_types().contains(&CardType::Creature));
}
