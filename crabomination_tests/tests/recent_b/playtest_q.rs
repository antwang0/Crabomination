//! `decks::playtest_q` — Pride, holiday and playtest cards.

use crabomination::card::{ArtifactSubtype, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{TurnStep, drain_stack};

use super::cmdr_kit::*;

#[test]
fn yahenni_punishes_attacks_on_the_weaker() {
    let mut g = pod(3);
    let me = ready(&mut g, 0, catalog::yahenni_slayer());
    let bears = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears())];
    (g.players[0].life, g.players[1].life, g.players[2].life) = (15, 20, 10);
    let time = count(&g, me, CounterType::Time);
    g.active_player_idx = 1;
    // Two creatures at seat 0 are one attack on a player; seat 2 is another.
    assert!(attack_all(&mut g, &[(bears[0], 0), (bears[1], 0)]));
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), count(&g, me, CounterType::Time)), (17, time + u32::from(time > 0)));
    let mut g = pod(3);
    ready(&mut g, 0, catalog::yahenni_slayer());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 2));
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 20, "nobody has less life");
}

#[test]
fn seasons_beatings_turns_a_family_on_itself() {
    let mut g = pod(2);
    let (wurm, giant) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::hill_giant()));
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::seasons_beatings(), &[crabomination::game::Target::Player(1)]);
    assert!(!on_board(&g, giant) && on_board(&g, wurm) && on_board(&g, mine));
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 3);
    // One alone has nobody to hit.
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::seasons_beatings(), &[crabomination::game::Target::Player(1)]);
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 0);
}

#[test]
fn snow_mercy_catches_who_hit_you() {
    let mut g = pod(2);
    let snow = ready(&mut g, 0, catalog::snow_mercy());
    let (bear, idle) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    combat(&mut g);
    assert_eq!(count(&g, bear, CounterType::Globe), 1);
    g.battlefield_find_mut(bear).unwrap().tapped = false;
    assert!(activate(&mut g, snow, 0, &[]));
    assert!(tapped(&g, bear) && !tapped(&g, idle));
}

#[test]
fn a_primeval_counter_silences() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::muraganda_eldrazi(), &[]);
    assert_eq!(count(&g, angel, CounterType::Primeval), 1, "the cast trigger");
    assert!(!has(&g, angel, Keyword::Flying));
    g.battlefield_find_mut(angel).unwrap().remove_counters(CounterType::Primeval, 1);
    super::judge_kit::settle(&mut g);
    assert!(has(&g, angel, Keyword::Flying), "for as long as it has the counter");
}

#[test]
fn a_seedling_proliferates_for_each_damage() {
    let mut g = pod(2);
    let seed = enters(&mut g, 0, catalog::phyrexian_seedling());
    g.clear_sickness(seed);
    assert_eq!(pt(&g, seed), (1, 1));
    assert!(attack(&mut g, seed, 1));
    combat(&mut g);
    assert_eq!(pt(&g, seed), (2, 2));
    g.step = TurnStep::PreCombatMain;
    g.battlefield_find_mut(seed).unwrap().tapped = false;
    assert!(attack(&mut g, seed, 1));
    combat(&mut g);
    assert_eq!(pt(&g, seed), (4, 4), "twice for two");
}

#[test]
fn a_good_thing_can_be_too_much() {
    let mut g = pod(2);
    let good = ready(&mut g, 0, catalog::a_good_thing());
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 40);
    assert!(!legal(&g, catalog::disenchant(), &[perm(good)]), "your own can't aim at it");
    g.players[0].life = 499;
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 0), g.players[0].is_alive()), (998, true));
    g.players[0].life = 500;
    upkeep(&mut g, 0);
    assert!(!g.players[0].is_alive());
}

#[test]
fn a_beholder_spends_its_eyes() {
    let mut g = pod(2);
    let eye = enters(&mut g, 0, catalog::underdark_beholder());
    g.clear_sickness(eye);
    cast(&mut g, catalog::lightning_bolt(), &[perm(eye)]);
    assert_eq!((count(&g, eye, CounterType::Eyestalk), g.battlefield_find(eye).unwrap().damage), (7, 0));
    // Its ray: a spell cheaper than the eyes left, free; a creature is passed over.
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    on_top(&mut g, 0, catalog::grizzly_bears());
    let library = g.players[0].library.len();
    script(&mut g, [yes()]);
    assert!(attack(&mut g, eye, 1));
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, bolt), "cast");
    assert_eq!((life(&g, 1), g.players[0].library.len()), (17, library - 1), "and the rest shuffled in");
    // Past the last eye.
    let mut g = pod(2);
    let eye = enters(&mut g, 0, catalog::underdark_beholder());
    g.battlefield_find_mut(eye).unwrap().remove_counters(CounterType::Eyestalk, 9);
    cast(&mut g, catalog::lightning_bolt(), &[perm(eye)]);
    assert!(!on_board(&g, eye));
}

#[test]
fn the_old_way_is_infect() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::old_way_phyrexian());
    let toxic = ready(&mut g, 0, catalog::crawling_chorus());
    let theirs = ready(&mut g, 1, catalog::crawling_chorus());
    let toxin = |g: &crabomination::game::GameState, id| {
        g.computed_permanent(id).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Toxic(_)))
    };
    assert_eq!((has(&g, toxic, Keyword::Infect), toxin(&g, toxic)), (true, false));
    assert_eq!((has(&g, theirs, Keyword::Infect), toxin(&g, theirs)), (false, true));
}

#[test]
fn echoing_echo_bills_every_namesake() {
    let mut g = pod(2);
    let bears = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears())];
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::echoing_echo(), &[perm(bears[0])]);
    let echo = |g: &crabomination::game::GameState, id| {
        g.computed_permanent(id).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Echo(_)))
    };
    assert_eq!((bears.map(|b| echo(&g, b)), echo(&g, giant)), ([true, true], false));
}

#[test]
fn praetorhoof_counts_every_praetor() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    hand(&mut g, 0, catalog::sheoldred_whispering_one());
    on_top(&mut g, 0, catalog::jin_gitaxias_core_augur());
    bury(&mut g, 0, catalog::vorinclex_voice_of_hunger());
    enters(&mut g, 0, catalog::praetorhoof_behemoth());
    drain_stack(&mut g);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Trample)), ((6, 6), true), "three hidden and itself");
}

#[test]
fn groaaaaag_eats() {
    let mut g = pod(2);
    let ooze = ready(&mut g, 0, catalog::groaaaaag_hungry_monster());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    let held = cards(&g, 0);
    script(&mut g, [DecisionAnswer::Amount(2)]);
    assert!(attack(&mut g, ooze, 1));
    drain_stack(&mut g);
    assert_eq!((pt(&g, ooze), life(&g, 0), cards(&g, 0)), ((6, 6), 22, held + 2));
    assert_eq!(named(&g, "Grizzly Bears"), 1);
}

#[test]
fn the_multifaceted_makes_elk() {
    let mut g = pod(2);
    let me = ready(&mut g, 0, catalog::the_multifaceted_phyrexian());
    ready(&mut g, 0, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, me, 0, &[perm(angel)]));
    let cp = g.computed_permanent(angel).unwrap();
    assert_eq!((pt(&g, angel), life(&g, 0)), ((3, 3), 19));
    assert!(cp.subtypes().creature_types.contains(&CreatureType::Elk) && !cp.subtypes().creature_types.contains(&CreatureType::Angel));
    assert!(has(&g, angel, Keyword::Flying), "it keeps its abilities");
}

#[test]
fn sod_is_all_that_is_left() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::wrath_of_sod(), &[]);
    let cp = g.computed_permanent(angel).unwrap();
    assert_eq!(cp.card_types().to_vec(), [crabomination::card::CardType::Land]);
    assert!(!has(&g, angel, Keyword::Flying));
    g.priority.player_with_priority = 1;
    let white = g.players[1].mana_pool.amount(crabomination::mana::Color::White);
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: angel,
        ability_index: g.battlefield_find(angel).unwrap().definition.activated_abilities.len(),
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    assert_eq!(g.players[1].mana_pool.amount(crabomination::mana::Color::White), white + 1);
}

#[test]
fn seven_globes_are_a_wish() {
    let mut g = pod(2);
    let library = g.players[0].library.len();
    enters(&mut g, 0, catalog::shen_wish_granter());
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.len(), library + 7);
    let globes: Vec<_> = g.players[0].library.iter().filter(|c| c.definition.name == "Dragonstorm Globe").map(|c| c.id).collect();
    assert_eq!(globes.len(), 7);
    let held = cards(&g, 0);
    for i in 0..7 {
        assert!(!g.is_game_over(), "not at {i}");
        enters(&mut g, 0, catalog::dragonstorm_globe());
        drain_stack(&mut g);
    }
    assert!(g.is_game_over() && cards(&g, 0) >= held + 7);
}

#[test]
fn a_higher_level_copy() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::craw_wurm());
    let id = cast(&mut g, catalog::higher_level_zone_monster(), &[]);
    assert_eq!(pt(&g, id), (7, 5));
}

#[test]
fn a_bin_chicken_mixes_food_and_junk() {
    let mut g = pod(2);
    let bird = cast(&mut g, catalog::bin_chicken(), &[]);
    let [food] = tokens(&g, 0)[..] else { panic!("{:?}", tokens(&g, 0)) };
    let cp = g.computed_permanent(food).unwrap();
    assert!([ArtifactSubtype::Food, ArtifactSubtype::Junk].iter().all(|t| cp.subtypes().artifact_subtypes.contains(t)));
    // Back out of the graveyard for an artifact card.
    destroy(&mut g, bird);
    assert!(!activate(&mut g, bird, 0, &[]), "nothing to exile");
    bury(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, bird, 0, &[]));
    assert!(on_board(&g, bird));
}

#[test]
fn two_monsters_are_mashed_into_one() {
    let mut g = pod(2);
    let (angel, wurm) = (bury(&mut g, 1, catalog::serra_angel()), bury(&mut g, 0, catalog::craw_wurm()));
    let boss = ready(&mut g, 0, catalog::grusilda_monster_masher());
    assert!(activate(&mut g, boss, 0, &[perm(angel), perm(wurm)]));
    assert_eq!((pt(&g, angel), on_board(&g, wurm)), ((10, 8), false));
    let c = g.battlefield_find(angel).unwrap();
    assert_eq!((c.controller, c.definition.name), (0, "Serra Angel and Craw Wurm"));
    assert!(has(&g, angel, Keyword::Flying) && has(&g, angel, Keyword::Menace));
    // They separate as it leaves, each to its owner's graveyard.
    destroy(&mut g, angel);
    assert!(in_graveyard(&g, 1, angel) && in_graveyard(&g, 0, wurm));
    assert_eq!(g.players[1].graveyard.iter().find(|c| c.id == angel).unwrap().definition.name, "Serra Angel");
}

/// CR 702.175 / 702.157: offspring for a commander, squad for the family; no copy is legendary.
#[test]
fn a_family_grows_as_it_is_cast() {
    use crabomination::game::GameAction;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::robby_another_dwarf());
    let boss = hand(&mut g, 0, catalog::isamaru_hound_of_konda());
    flood(&mut g, 0);
    let squad = |card_id, times| GameAction::CastSpellSquad { card_id, times, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(squad(boss, 2)).unwrap();
    drain_stack(&mut g);
    assert_eq!(named(&g, "Isamaru, Hound of Konda"), 3);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    assert!(g.perform_action(squad(bear, 1)).is_err(), "no Dwarf, no legend");

    let mut g = pod(2);
    ready(&mut g, 0, catalog::proud_parent());
    let boss = hand(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.players[0].commanders.push(boss);
    flood(&mut g, 0);
    let kicked = |card_id| GameAction::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(kicked(boss)).unwrap();
    drain_stack(&mut g);
    let [pup] = tokens(&g, 0)[..] else { panic!() };
    assert_eq!((pt(&g, pup), named(&g, "Isamaru, Hound of Konda")), ((1, 1), 2));
    let angel = hand(&mut g, 0, catalog::serra_angel());
    g.perform_action(kicked(angel)).unwrap();
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 1, "not a commander");
}

#[test]
fn the_karst_finds_things_unlike() {
    let mut g = pod(2);
    let karst = ready(&mut g, 0, catalog::the_karst_enchanted());
    ready(&mut g, 0, catalog::grizzly_bears());
    let [angel, wurm, opt, ring] =
        [catalog::serra_angel(), catalog::craw_wurm(), catalog::opt(), catalog::sol_ring()].map(|d| on_top(&mut g, 0, d));
    // The Wurm is a creature too, and the Ring's mana value is Opt's.
    script(&mut g, [DecisionAnswer::Cards(vec![angel, wurm, opt, ring]), DecisionAnswer::Cards(vec![angel, opt])]);
    assert!(activate(&mut g, karst, 0, &[crabomination::game::Target::Player(1)]));
    assert!(in_graveyard(&g, 0, angel) && in_graveyard(&g, 0, opt) && !in_hand(&g, 0, wurm) && !in_hand(&g, 0, ring));
}
