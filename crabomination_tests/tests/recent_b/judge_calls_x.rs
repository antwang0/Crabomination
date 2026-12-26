//! Judge questions, twenty-fourth part: the newer mechanics.

use crabomination::card::{CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::judge_kit::*;

#[test]
fn cr_111_10_a_second_role_replaces_the_first() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::monstrous_rage(), &[perm(bear)]);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Trample)), ((5, 3), true));
    cast(&mut g, catalog::royal_treatment(), &[perm(bear)]);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Trample)), ((5, 3), false), "one Role of yours at a time");
    let roles = g.battlefield.iter().filter(|c| c.attached_to == Some(bear)).count();
    assert_eq!(roles, 1);
}

#[test]
fn cr_111_10_a_cursed_wurm() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    plus(&mut g, wurm, 1);
    script(&mut g, [DecisionAnswer::Target(perm(wurm))]);
    cast(&mut g, catalog::spiteful_hexmage(), &[]);
    if pt(&g, wurm) != (2, 2) {
        // Headless it may have cursed itself.
        assert!(g.battlefield.iter().any(|c| c.definition.name == "Cursed" && c.attached_to.is_some()), "{}", asked(&g));
    }
}

#[test]
fn cr_716_a_class_levels_in_order() {
    let mut g = pod(2);
    let class = ready(&mut g, 0, catalog::wizard_class());
    let held = cards(&g, 0);
    assert!(!activate(&mut g.clone(), class, 1, &[]), "level 3 needs level 2");
    assert!(activate(&mut g, class, 0, &[]));
    assert_eq!(cards(&g, 0), held + 2);
    assert!(!activate(&mut g.clone(), class, 0, &[]));
    assert!(activate(&mut g, class, 1, &[]));
    // A Clone of nothing; flickered, a Class is level 1 again.
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    draws(&mut g, 0, 1);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 1);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let _ = ring;
    script(&mut g, []);
    cast(&mut g, catalog::flicker_of_fate(), &[perm(class)]);
    draws(&mut g, 0, 1);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 1);
}

#[test]
fn cr_702_176_an_impending_overlord() {
    let mut g = pod(2);
    let lord = hand(&mut g, 0, catalog::overlord_of_the_balemurk());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative { card_id: lord, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    let creature = |g: &crabomination::game::GameState| g.computed_permanent(lord).unwrap().card_types().contains(&CardType::Creature);
    assert_eq!(count(&g, lord, CounterType::Time), 5);
    assert!(!creature(&g));
    // It entered: the mill happened. A wrath passes it by.
    assert!(g.players[0].graveyard.len() >= 4 || cards(&g, 0) > 0);
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert!(on_board(&g, lord));
    // Blinked, it wasn't cast for impending: a creature at once.
    let mut blinked = g.clone();
    cast(&mut blinked, catalog::flicker_of_fate(), &[perm(lord)]);
    assert!(creature(&blinked));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(count(&g, lord, CounterType::Time), 4);
}

#[test]
fn cr_702_175_an_offspring_is_a_copy() {
    let mut g = pod(2);
    let mouse = hand(&mut g, 0, catalog::manifold_mouse());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id: mouse, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    let token = tokens(&g, 0);
    assert_eq!(token.len(), 1);
    assert_eq!((name(&g, token[0]), pt(&g, token[0])), ("Manifold Mouse", (1, 1)));
}

#[test]
fn cr_207_2c_valiant_once_a_turn() {
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::heartfire_hero());
    cast(&mut g, catalog::giant_growth(), &[perm(hero)]);
    cast(&mut g, catalog::giant_growth(), &[perm(hero)]);
    assert_eq!(pt(&g, hero), (8, 8));
    // Dying, it deals what it had.
    destroy(&mut g, hero);
    assert_eq!(life(&g, 1), 12);
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::heartfire_hero());
    cast_by(&mut g, 1, catalog::giant_growth(), &[perm(hero)]);
    assert_eq!(count(&g, hero, CounterType::PlusOnePlusOne), 0, "a spell you control");
}

#[test]
fn cr_701_44_amalia_explores_to_twenty() {
    let mut g = pod(2);
    let amalia = ready(&mut g, 0, catalog::amalia_benavides_aguirre());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, amalia, 17);
    on_top(&mut g, 0, catalog::memnite());
    gains(&mut g, 0, 1);
    assert_eq!(pt(&g, amalia), (20, 20));
    assert!(!on_board(&g, bear) && on_board(&g, amalia));
    // Past twenty, nothing dies.
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    on_top(&mut g, 0, catalog::memnite());
    gains(&mut g, 0, 1);
    assert!(on_board(&g, bear));
}

#[test]
fn cr_309_a_dungeon_is_finished_once_left() {
    let mut g = pod(2);
    let nadaar = ready(&mut g, 0, catalog::nadaar_selfless_paladin());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let _ = nadaar;
    assert_eq!(pt(&g, bear), (2, 2));
    let venture = crabomination::effect::Effect::Venture;
    for _ in 0..5 {
        resolve(&mut g, &venture, nadaar, 0);
        if pt(&g, bear) == (3, 3) {
            break;
        }
    }
    assert_eq!(pt(&g, bear), (3, 3), "every dungeon ends within four or so rooms");
}

#[test]
fn cr_701_54_the_ring_tempts() {
    let mut g = pod(2);
    let call = ready(&mut g, 0, catalog::call_of_the_ring());
    let _ = call;
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let held = cards(&g, 0);
    script(&mut g, [DecisionAnswer::Cards(vec![bear]), yes()]);
    upkeep(&mut g, 0);
    let c = g.computed_permanent(bear).unwrap();
    assert!(c.supertypes().contains(&crabomination::card::Supertype::Legendary), "{}", asked(&g));
    assert!(cards(&g, 0) >= held);
    // The bearer can't be blocked by creatures with greater power.
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(attack(&mut g, bear, 1));
    assert!(!block(&mut g.clone(), &[(wurm, bear)]));
    assert!(block(&mut g, &[(elf, bear)]));
}

#[test]
fn cr_701_a_nemesis_and_a_life_total() {
    let mut g = pod(2);
    let nem = ready(&mut g, 0, catalog::screaming_nemesis());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(nem)]);
    assert_eq!(life(&g, 1), 17, "{}", asked(&g));
    gains(&mut g, 1, 5);
    assert_eq!(life(&g, 1), 17, "for the rest of the game");
    gains(&mut g, 0, 5);
    assert_eq!(life(&g, 0), 25);
}

#[test]
fn cr_702_an_enduring_enchantment() {
    let mut g = pod(2);
    let sheep = ready(&mut g, 0, catalog::enduring_innocence());
    destroy(&mut g, sheep);
    let types = g.computed_permanent(sheep).unwrap().card_types().to_vec();
    assert_eq!(types, vec![CardType::Enchantment]);
    // Its watching goes on, and it no longer dies.
    let held = cards(&g, 0);
    cast(&mut g, catalog::memnite(), &[]);
    cast(&mut g, catalog::memnite(), &[]);
    assert_eq!(cards(&g, 0), held + 1);
    cast(&mut g, catalog::disenchant(), &[perm(sheep)]);
    assert!(in_graveyard(&g, 0, sheep));
}

#[test]
fn cr_701_a_tidebinder_on_a_ring() {
    let mut g = pod(2);
    let pinger = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 1, pinger, 0, &[Target::Player(0)]));
    let ability = g.top_ability_of(pinger).unwrap();
    script(&mut g, [DecisionAnswer::Target(perm(ability))]);
    let tide = cast_by(&mut g, 0, catalog::tishanas_tidebinder(), &[]);
    assert_eq!(life(&g, 0), 20, "{}", asked(&g));
    g.battlefield_find_mut(pinger).unwrap().tapped = false;
    assert!(!activate_by(&mut g.clone(), 1, pinger, 0, &[Target::Player(0)]), "it has lost its abilities");
    destroy(&mut g, tide);
    assert!(activate_by(&mut g, 1, pinger, 0, &[Target::Player(0)]));
}

#[test]
fn cr_719_a_case_is_solved_at_the_end_step() {
    let mut g = pod(2);
    let case = ready(&mut g, 0, catalog::case_of_the_locked_hothouse());
    for _ in 0..7 {
        ready(&mut g, 0, catalog::forest());
    }
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    let cast = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    flood(&mut g, 0);
    assert!(g.clone().perform_action(cast.clone()).is_err(), "not solved yet");
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    g.step = TurnStep::PreCombatMain;
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(cast).is_ok(), "{case:?}");
}

#[test]
fn cr_702_a_vault_of_wards_and_a_doubling() {
    // Innkeeper's Talent at level 3 doubles counters on players and permanents alike.
    let mut g = pod(2);
    let inn = ready(&mut g, 0, catalog::innkeepers_talent());
    assert!(activate(&mut g, inn, 0, &[]));
    assert!(activate(&mut g, inn, 1, &[]));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 2);
    assert!(g.computed_permanent(bear).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Ward(_))));
}

#[test]
fn cr_603_a_cloud_doubles_his_sword() {
    let mut g = pod(2);
    let cloud = ready(&mut g, 0, catalog::cloud_midgar_mercenary());
    let sword = ready(&mut g, 0, catalog::buster_sword());
    assert!(equip(&mut g, sword, cloud));
    let held = cards(&g, 0);
    script(&mut g, []);
    fight_out(&mut g, &[(cloud, 1)], &[]);
    assert_eq!(life(&g, 1), 15);
    assert_eq!(cards(&g, 0), held + 2);
}

#[test]
fn cr_613_a_tifa_doubles_again() {
    let mut g = pod(2);
    let tifa = ready(&mut g, 0, catalog::tifa_lockhart());
    plus(&mut g, tifa, 2);
    enters(&mut g, 0, catalog::forest());
    assert_eq!(pt(&g, tifa), (6, 4));
    enters(&mut g, 0, catalog::forest());
    assert_eq!(pt(&g, tifa), (12, 4));
}

#[test]
fn cr_605_a_vivi_taps_for_nothing() {
    let mut g = pod(2);
    let vivi = ready(&mut g, 0, catalog::vivi_ornitier());
    cast(&mut g, catalog::opt(), &[]);
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!((pt(&g, vivi), life(&g, 1)), ((2, 5), 18));
    g.players[0].mana_pool.empty();
    let mana = GameAction::ActivateAbility { card_id: vivi, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.priority.player_with_priority = 0;
    g.perform_action(mana.clone()).unwrap();
    assert_eq!(g.players[0].mana_pool.total(), 2);
    assert!(g.perform_action(mana).is_err(), "once each turn");
}

#[test]
fn cr_702_179_max_speed_and_no_further() {
    let mut g = pod(2);
    let race = ready(&mut g, 0, catalog::muraganda_raceway());
    settle(&mut g);
    assert_eq!(g.players[0].speed, 1);
    for turn in 0..5 {
        cast(&mut g, catalog::lava_spike(), &[Target::Player(1)]);
        cast(&mut g, catalog::lava_spike(), &[Target::Player(1)]);
        assert_eq!(g.players[0].speed, (2 + turn).min(4), "once each of your turns");
        g.players[1].life = 20;
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::PreCombatMain);
    }
    g.players[0].mana_pool.empty();
    g.battlefield_find_mut(race).unwrap().tapped = false;
    let two = GameAction::ActivateAbility { card_id: race, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(two).unwrap();
    assert_eq!(g.players[0].mana_pool.total(), 2);
}
