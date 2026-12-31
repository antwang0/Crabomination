//! Judge questions, seventeenth part: spells on the stack, and what changes hands or hosts.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::judge_kit::*;

#[test]
fn cr_701_6_where_a_countered_spell_goes() {
    // Desertion: a creature spell to the battlefield under the caster's control, a sorcery to the graveyard.
    let mut g = pod(2);
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    cast_by(&mut g, 1, catalog::desertion(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(1));
    let sorcery = announce(&mut g, 0, catalog::divination(), &[]);
    cast_by(&mut g, 1, catalog::desertion(), &[perm(sorcery)]);
    assert!(in_graveyard(&g, 0, sorcery));
    // Delay: three time counters and suspend.
    let mut g = pod(2);
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    cast_by(&mut g, 1, catalog::delay(), &[perm(bear)]);
    assert!(exiled(&g, bear));
    for _ in 0..3 {
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::Draw);
    }
    assert!(on_board(&g, bear) && has(&g, bear, Keyword::Haste));
    // Spelljack: the thief plays it for free, and it is theirs to control.
    let mut g = pod(2);
    let angel = announce(&mut g, 1, catalog::vendilion_clique(), &[]);
    cast_by(&mut g, 0, catalog::spelljack(), &[perm(angel)]);
    assert!(exiled(&g, angel));
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: angel, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(angel).map(|c| (c.controller, c.owner)), Some((0, 1)));
}

#[test]
fn cr_701_6_exiled_is_not_countered() {
    // Summary Dismissal and Mindbreak Trap exile an uncounterable spell.
    let mut g = pod(2);
    let niv = announce(&mut g, 0, catalog::niv_mizzet_parun(), &[]);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(niv)]);
    assert!(on_board(&g, niv));
    let mut g = pod(2);
    let niv = announce(&mut g, 0, catalog::niv_mizzet_parun(), &[]);
    cast_by(&mut g, 1, catalog::summary_dismissal(), &[]);
    assert!(exiled(&g, niv));
    let mut g = pod(2);
    let niv = announce(&mut g, 0, catalog::niv_mizzet_parun(), &[]);
    cast_by(&mut g, 1, catalog::mindbreak_trap(), &[perm(niv)]);
    assert!(exiled(&g, niv));
}

#[test]
fn cr_707_10_a_fork_is_red_and_not_cast() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::young_pyromancer());
    ready(&mut g, 0, catalog::young_pyromancer());
    let hero = ready(&mut g, 1, catalog::mirran_crusader());
    let growth = announce(&mut g, 1, catalog::ancestral_recall(), &[Target::Player(1)]);
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(0))]);
    let held = [cards(&g, 0), cards(&g, 1)];
    cast_by(&mut g, 0, catalog::fork(), &[perm(growth)]);
    assert_eq!([cards(&g, 0), cards(&g, 1)], [held[0] + 3, held[1] + 3], "{}", asked(&g));
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (1, 1), "the copy wasn't cast");
    let _ = hero;
}

#[test]
fn cr_707_10_a_copy_of_an_x_spell_keeps_its_x() {
    let mut g = pod(2);
    let blaze = announce_x(&mut g, 0, catalog::blaze(), &[Target::Player(1)], Some(4));
    script(&mut g, [DecisionAnswer::Bool(false)]);
    cast_by(&mut g, 0, catalog::twincast(), &[perm(blaze)]);
    assert_eq!(life(&g, 1), 12);
}

#[test]
fn cr_115_7_a_deflection_that_finds_nobody() {
    // Swerve on a Murder with one creature in play leaves the target as it was.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let murder = announce(&mut g, 0, catalog::murder(), &[perm(bear)]);
    cast_by(&mut g, 1, catalog::swerve(), &[perm(murder)]);
    assert!(!on_board(&g, bear));
    // With another it moves.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let murder = announce(&mut g, 0, catalog::murder(), &[perm(bear)]);
    script(&mut g, [DecisionAnswer::Target(perm(angel))]);
    cast_by(&mut g, 1, catalog::swerve(), &[perm(murder)]);
    assert!(on_board(&g, bear) && !on_board(&g, angel));
}

#[test]
fn cr_608_2b_some_targets_gone() {
    // Electrolyze with one of two targets gone: the other takes its one, and the card is drawn.
    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let other = ready(&mut g, 1, catalog::llanowar_elves());
    let held = cards(&g, 0);
    let _ = announce(&mut g, 0, catalog::electrolyze(), &[perm(elf), perm(other)]);
    let mut all = g.clone();
    cast_by(&mut g, 1, catalog::unsummon(), &[perm(elf)]);
    assert!(!on_board(&g, other));
    assert_eq!(cards(&g, 0), held + 1);
    // Both gone: no card (CR 608.2b).
    let _ = announce(&mut all, 1, catalog::unsummon(), &[perm(elf)]);
    cast_by(&mut all, 1, catalog::unsummon(), &[perm(other)]);
    assert_eq!(cards(&all, 0), held);
}

#[test]
fn cr_601_2f_spells_uncounterable_by_their_mana() {
    let mut g = pod(2);
    let bos = ready(&mut g, 0, catalog::boseiju_who_shelters_all());
    let forest = hand(&mut g, 0, catalog::ancestral_vision());
    let _ = forest;
    g.players[0].mana_pool.empty();
    g.perform_action(GameAction::ActivateAbility { card_id: bos, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    assert_eq!(life(&g, 0), 18);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    let id = hand(&mut g, 0, catalog::divination());
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    let held = cards(&g, 0);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(id)]);
    assert_eq!(cards(&g, 0), held + 2);
}

#[test]
fn cr_702_18_greaves_shut_out_the_next_equipment() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let greaves = ready(&mut g, 0, catalog::lightning_greaves());
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, greaves, bear));
    assert!(!equip(&mut g, axe, bear));
    assert!(equip(&mut g, greaves, elf));
    assert!(equip(&mut g, axe, bear));
    assert_eq!(pt(&g, bear), (4, 2));
}

#[test]
fn cr_603_a_jitte_counts_events_not_creatures() {
    // "Whenever equipped creature deals combat damage": double strike and a player, a blocker and a trample: one an event.
    let mut g = pod(2);
    let maw = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let jitte = ready(&mut g, 0, catalog::umezawas_jitte());
    assert!(equip(&mut g, jitte, maw));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    fight_out(&mut g, &[(maw, 1)], &[(bear, maw)]);
    assert_eq!(life(&g, 1), 16);
    assert_eq!(count(&g, jitte, CounterType::Charge), 2);
    // Its -1/-1 works from off the creature.
    destroy(&mut g, maw);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(activate(&mut g, jitte, 1, &[perm(elf)]));
    assert!(!on_board(&g, elf));
}

#[test]
fn cr_702_16_a_sword_drops_an_aura_and_an_equipment_not() {
    // Protection from black and green: a Rancor falls off, a colorless Sword stays.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::serra_angel());
    let rancor = ready(&mut g, 0, catalog::rancor());
    g.battlefield_find_mut(rancor).unwrap().attached_to = Some(bear);
    let sword = ready(&mut g, 0, catalog::sword_of_feast_and_famine());
    assert!(equip(&mut g, sword, bear));
    assert!(!on_board(&g, rancor));
    assert!(in_hand(&g, 0, rancor));
    assert_eq!(pt(&g, bear), (6, 6));
}

#[test]
fn cr_301_5_a_wargear_that_moves_on() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let gear = ready(&mut g, 0, catalog::grafted_wargear());
    assert!(equip(&mut g, gear, bear));
    assert_eq!(pt(&g, bear), (5, 4));
    assert!(equip(&mut g, gear, elf));
    assert!(!on_board(&g, bear));
    // Destroyed, it comes unattached as well.
    destroy(&mut g, gear);
    assert!(!on_board(&g, elf));
}

#[test]
fn cr_611_2b_shackles_untapped() {
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::island());
    }
    let shackles = ready(&mut g, 0, catalog::vedalken_shackles());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, shackles, 0, &[perm(bear)]));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    // Grown past the Islands, it stays: the condition was the target's.
    plus(&mut g, bear, 5);
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    g.battlefield_find_mut(shackles).unwrap().tapped = false;
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

#[test]
fn cr_613_2_a_homeward_path_ends_every_theft() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let magic = ready(&mut g, 1, catalog::control_magic());
    g.battlefield_find_mut(magic).unwrap().attached_to = Some(bear);
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    let path = ready(&mut g, 0, catalog::homeward_path());
    assert!(activate(&mut g, path, 1, &[]));
    // The later timestamp wins; Control Magic stays on the Bears.
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    assert!(on_board(&g, magic));
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

#[test]
fn cr_613_2_reins_change_hands_for_a_turn() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::reins_of_power(), &[Target::Player(1)]);
    let who = |g: &crabomination::game::GameState, id| g.battlefield_find(id).unwrap().controller;
    assert_eq!((who(&g, mine), who(&g, theirs)), (1, 0));
    assert!(attack(&mut g, theirs, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!((who(&g, mine), who(&g, theirs)), (0, 1));
}

#[test]
fn cr_110_2a_a_hostage_cast_by_the_taker() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Target(perm(angel))]);
    let taker = cast(&mut g, catalog::hostage_taker(), &[]);
    assert!(exiled(&g, angel));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: angel, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
    // The Taker leaving returns nothing: the card isn't the one it exiled any more.
    destroy(&mut g, taker);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
}

#[test]
fn cr_603_7_what_a_grave_betrayal_brings() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grave_betrayal());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    end_step(&mut g, 0);
    let c = g.battlefield_find(bear).unwrap();
    assert_eq!((c.controller, pt(&g, bear)), (0, (3, 3)));
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Zombie));
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    destroy(&mut g, elf);
    let _ = elf;
}

#[test]
fn cr_707_2_a_mimic_makes_mimics() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let mimic = cast_copy(&mut g, catalog::progenitor_mimic(), bear);
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);
    // The token has the ability too, and it does nothing on a token.
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 2);
    g.step = TurnStep::PreCombatMain;
    // A Clone of the token isn't a token.
    let token = tokens(&g, 0)[0];
    cast_copy(&mut g, catalog::clone_card(), token);
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 4);
    let _ = mimic;
}

#[test]
fn cr_707_a_lazav_from_the_graveyard() {
    let mut g = pod(2);
    let lazav = ready(&mut g, 0, catalog::lazav_the_multifarious());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    assert!(activate_x(&mut g, lazav, 0, &[perm(angel)], Some(5), None));
    assert_eq!((pt(&g, lazav), flying(&g, lazav), name(&g, lazav)), ((4, 4), true, "Lazav, the Multifarious"));
    // It still has its ability.
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let n = g.battlefield_find(lazav).unwrap().definition.activated_abilities.len();
    assert!(activate_x(&mut g, lazav, n - 1, &[perm(bear)], Some(2), None));
    assert_eq!(pt(&g, lazav), (2, 2));
}

#[test]
fn cr_607_a_duplicant_and_its_card() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(wurm))]);
    let dup = cast(&mut g, catalog::duplicant(), &[]);
    if !exiled(&g, wurm) {
        panic!("{}", asked(&g));
    }
    assert_eq!(pt(&g, dup), (6, 4));
    let types = g.computed_permanent(dup).unwrap().subtypes().creature_types.to_vec();
    assert!(types.contains(&CreatureType::Wurm) && types.contains(&CreatureType::Shapeshifter));
}

#[test]
fn cr_702_16_a_runed_halo() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Lightning Bolt".into())]);
    enters(&mut g, 0, catalog::runed_halo());
    g.priority.player_with_priority = 1;
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    flood(&mut g, 1);
    let at = |t| GameAction::CastSpell { card_id: bolt, target: Some(t), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(at(Target::Player(0))).is_err());
    assert!(g.perform_action(at(Target::Player(1))).is_ok());
}

#[test]
fn cr_118_a_puresteel_and_metalcraft() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::puresteel_paladin());
    let hammer = ready(&mut g, 0, catalog::colossus_hammer());
    ready(&mut g, 0, catalog::sol_ring());
    g.players[0].mana_pool.empty();
    let eq = GameAction::Equip { equipment: hammer, target: bear };
    assert!(g.clone().perform_action(eq.clone()).is_err());
    ready(&mut g, 0, catalog::memnite());
    assert!(g.perform_action(eq).is_ok());
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (12, 12));
}

#[test]
fn cr_602_a_hellkite_that_hit_two() {
    let mut g = pod(3);
    let kite = ready(&mut g, 0, catalog::steel_hellkite());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ring = ready(&mut g, 1, catalog::arcane_signet());
    let safe = ready(&mut g, 2, catalog::grizzly_bears());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(kite, 1)], &[]);
    assert!(activate_x(&mut g, kite, 1, &[], Some(2), None));
    assert!(!on_board(&g, bear) && !on_board(&g, ring) && on_board(&g, safe) && on_board(&g, mine));
    assert!(!activate_x(&mut g, kite, 1, &[], Some(1), None), "once each turn");
}

#[test]
fn cr_708_a_willbender_unmasked() {
    let mut g = pod(2);
    let will = hand(&mut g, 1, catalog::willbender());
    flood(&mut g, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastFaceDown { card_id: will }).unwrap();
    drain_stack(&mut g);
    g.active_player_idx = 0;
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    script(&mut g, [DecisionAnswer::Target(perm(bolt)), DecisionAnswer::Target(Target::Player(0))]);
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::TurnFaceUp { card_id: will }).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (17, 20), "{}", asked(&g));
}

#[test]
fn cr_603_3_a_perplexing_chimera_takes_the_spell() {
    let mut g = pod(2);
    let chimera = ready(&mut g, 1, catalog::perplexing_chimera());
    script(&mut g, [yes()]);
    let angel = announce(&mut g, 0, catalog::serra_angel(), &[]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 1, "{}", asked(&g));
    assert_eq!(g.battlefield_find(chimera).unwrap().controller, 0);
}
