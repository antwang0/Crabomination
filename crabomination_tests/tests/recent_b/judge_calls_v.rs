//! Judge questions, twenty-second part: damage prevented, redirected and answered, and the politics of a table.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::judge_kit::*;

#[test]
fn cr_120_an_obliterator_and_whose_source() {
    let mut g = pod(2);
    let obl = ready(&mut g, 1, catalog::phyrexian_obliterator());
    for _ in 0..5 {
        ready(&mut g, 0, catalog::forest());
    }
    cast(&mut g, catalog::lightning_bolt(), &[perm(obl)]);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 2);
    // Fighting its own side costs its controller.
    let mut g = pod(2);
    let obl = ready(&mut g, 1, catalog::phyrexian_obliterator());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    for _ in 0..3 {
        ready(&mut g, 1, catalog::swamp());
    }
    cast(&mut g, catalog::blood_feud(), &[perm(obl), perm(wurm)]);
    // Six damage to the Obliterator, by its controller's Wurm: six permanents, all there are.
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 1).count(), 0);
}

#[test]
fn cr_615_a_vigor_grows_them() {
    let mut g = pod(2);
    let vigor = ready(&mut g, 0, catalog::vigor());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (5, 5));
    // Not itself; and when damage can't be prevented, no counters.
    let mut bolted = g.clone();
    cast_by(&mut bolted, 1, catalog::lightning_bolt(), &[perm(vigor)]);
    assert_eq!(bolted.battlefield_find(vigor).unwrap().damage, 3);
    cast_by(&mut g, 1, catalog::flaring_pain(), &[]);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    assert_eq!((pt(&g, bear), g.battlefield_find(bear).unwrap().damage), ((5, 5), 3));
    // Milled, it goes back into the library.
    let mut g = pod(2);
    let v = on_top(&mut g, 0, catalog::vigor());
    cast(&mut g, catalog::thought_scour(), &[Target::Player(0)]);
    assert!(!in_graveyard(&g, 0, v));
}

#[test]
fn cr_614_a_hydra_that_likes_it() {
    let mut g = pod(2);
    let hydra = ready(&mut g, 0, catalog::phytohydra());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(hydra)]);
    assert_eq!(pt(&g, hydra), (4, 4));
    // Deathtouch and infect deal nothing to it.
    let rat = ready(&mut g, 1, catalog::typhoid_rats());
    let elf = ready(&mut g, 1, catalog::glistener_elf());
    assert!(attack(&mut g, hydra, 1));
    assert!(block(&mut g, &[(rat, hydra), (elf, hydra)]));
    combat(&mut g);
    assert_eq!(pt(&g, hydra), (6, 6));
}

#[test]
fn cr_615_swans_pay_whoever_shoots() {
    let mut g = pod(2);
    let swans = ready(&mut g, 0, catalog::swans_of_bryn_argoll());
    let held = [cards(&g, 0), cards(&g, 1)];
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(swans)]);
    assert_eq!([cards(&g, 0), cards(&g, 1)], [held[0], held[1] + 3]);
    assert_eq!(g.battlefield_find(swans).unwrap().damage, 0);
}

#[test]
fn cr_614_a_lich_lord_sacrifices() {
    let mut g = pod(2);
    let dralnu = ready(&mut g, 0, catalog::dralnu_lich_lord());
    for _ in 0..4 {
        ready(&mut g, 0, catalog::island());
    }
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(dralnu)]);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 2);
    if on_board(&g, dralnu) {
        assert_eq!(g.battlefield_find(dralnu).unwrap().damage, 0);
    }
}

#[test]
fn cr_120_a_doll_and_a_reckoner() {
    // The Reckoner's trigger at the Doll it chose: three to the Doll, three to the chosen player.
    let mut g = pod(2);
    let reck = ready(&mut g, 0, catalog::boros_reckoner());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    let doll = enters(&mut g, 0, catalog::stuffy_doll());
    script(&mut g, [DecisionAnswer::Target(perm(doll))]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(reck)]);
    if life(&g, 1) == 20 {
        // Headless, the Reckoner may simply have hit the player.
        panic!("{}", asked(&g));
    }
    assert_eq!(life(&g, 1), 17);
}

#[test]
fn cr_120_a_repercussion_of_an_act() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::repercussion());
    for _ in 0..2 {
        ready(&mut g, 1, catalog::grizzly_bears());
    }
    g.players[1].life = 40;
    cast(&mut g, catalog::blasphemous_act(), &[]);
    assert_eq!(life(&g, 1), 40 - 26);
}

#[test]
fn cr_603_7_an_arcbond_goes_off() {
    let mut g = pod(3);
    let myr = ready(&mut g, 0, catalog::darksteel_myr());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::arcbond(), &[perm(myr)]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(myr)]);
    assert_eq!((0..3).map(|s| life(&g, s)).collect::<Vec<_>>(), [17, 17, 17]);
    assert!(!on_board(&g, bear));
}

#[test]
fn cr_615_a_palm_and_a_comeuppance() {
    let mut g = pod(2);
    let maw = ready(&mut g, 1, catalog::colossal_dreadmaw());
    g.active_player_idx = 1;
    assert!(attack(&mut g, maw, 0));
    script(&mut g, [DecisionAnswer::Cards(vec![maw]), DecisionAnswer::Target(perm(maw))]);
    let mut other = g.clone();
    cast(&mut g, catalog::deflecting_palm(), &[]);
    combat(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 14), "{}", asked(&g));
    // Comeuppance hits the creature itself.
    cast(&mut other, catalog::comeuppance(), &[]);
    combat(&mut other);
    assert_eq!((life(&other, 0), life(&other, 1)), (20, 20));
    assert!(!on_board(&other, maw));
}

#[test]
fn cr_120_a_vindicator_answers_for_all_of_it() {
    let mut g = pod(2);
    let vind = ready(&mut g, 0, catalog::phyrexian_vindicator());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(vind)]);
    assert_eq!((life(&g, 1), g.battlefield_find(vind).unwrap().damage), (17, 0), "{}", asked(&g));
}

#[test]
fn cr_702_24_a_chasm_that_floods() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let chasm = hand(&mut g, 0, catalog::glacial_chasm());
    g.perform_action(GameAction::PlayLand(chasm)).unwrap();
    crabomination::game::drain_stack(&mut g);
    assert!(!on_board(&g, forest) || !on_board(&g, chasm));
    let mut g = pod(2);
    let chasm = ready(&mut g, 0, catalog::glacial_chasm());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!attack(&mut g.clone(), bear, 1));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 20);
    // Losing life isn't damage: the upkeep grows by two a turn.
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 0), count(&g, chasm, CounterType::Age)), (18, 1), "{}", asked(&g));
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 14);
}

#[test]
fn cr_702_27_mists_bought_back_with_a_land() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    let mists = hand(&mut g, 0, catalog::constant_mists());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellBuyback { card_id: mists, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    crabomination::game::drain_stack(&mut g);
    assert!(in_hand(&g, 0, mists) && !on_board(&g, forest));
    combat(&mut g);
    assert_eq!(life(&g, 0), 20);
}

#[test]
fn cr_508_1h_what_it_costs_to_attack() {
    // A Sphere of Safety counts its controller's enchantments; a planeswalker is covered too.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::sphere_of_safety());
    ready(&mut g, 1, catalog::propaganda());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let chandra = walker(&mut g, 1, catalog::chandra_torch_of_defiance(), 4);
    let mut try_with = |mana: u32, target| {
        let mut g = g.clone();
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(mana);
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target }])).is_ok()
    };
    assert!(!try_with(3, AttackTarget::Player(1)));
    assert!(try_with(4, AttackTarget::Player(1)), "two for the Sphere, two for Propaganda");
    assert!(!try_with(1, AttackTarget::Planeswalker(chandra)));
    assert!(try_with(2, AttackTarget::Planeswalker(chandra)), "Propaganda guards the player alone");
}

#[test]
fn cr_508_1h_an_annex_takes_life() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::norns_annex());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    assert!(attack(&mut g, bear, 1));
    assert_eq!(life(&g, 0), 18);
}

#[test]
fn cr_701_a_wreckage_and_its_lands() {
    let mut g = pod(2);
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &[(bears[0], 0), (bears[1], 0)]));
    let lands: Vec<_> = g.players[1].library.iter().take(2).map(|c| c.id).collect();
    script(&mut g, [yes(), DecisionAnswer::Cards(lands.clone()), DecisionAnswer::Search(Some(lands[0])), DecisionAnswer::Search(Some(lands[1]))]);
    cast(&mut g, catalog::settle_the_wreckage(), &[Target::Player(1)]);
    assert!(bears.iter().all(|&b| exiled(&g, b)));
    let found = g.battlefield.iter().filter(|c| c.controller == 1 && c.definition.is_land() && c.tapped).count();
    assert_eq!(found, 2, "{}", asked(&g));
}

#[test]
fn cr_701_an_aetherspouts_from_top_or_bottom() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    cast(&mut g, catalog::aetherspouts(), &[]);
    let lib = &g.players[1].library;
    assert!(lib.first().unwrap().id == bear || lib.last().unwrap().id == bear);
}

#[test]
fn cr_110_a_suit_changes_hands() {
    // Assault Suit: lent to an opponent, the creature can't attack the Suit's controller, and nobody sacrifices it.
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let suit = ready(&mut g, 0, catalog::assault_suit());
    assert!(equip(&mut g, suit, bear));
    script(&mut g, [yes()]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1, "{}", asked(&g));
    assert!(!attack(&mut g.clone(), bear, 0));
    assert!(attack(&mut g.clone(), bear, 2));
    cast(&mut g.clone(), catalog::diabolic_edict(), &[Target::Player(1)]);
    let mut edict = g.clone();
    edict.priority.player_with_priority = 0;
    cast(&mut edict, catalog::diabolic_edict(), &[Target::Player(1)]);
    assert!(on_board(&edict, bear));
    until(&mut g, 2, TurnStep::Upkeep);
    assert_ne!(g.battlefield_find(bear).unwrap().controller, 1);
}

#[test]
fn cr_508_1d_a_heritage_for_anyones_attack() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::duelists_heritage());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    script(&mut g, [yes(), DecisionAnswer::Target(perm(bear))]);
    assert!(attack(&mut g, bear, 2));
    if !has(&g, bear, Keyword::DoubleStrike) {
        panic!("{}", asked(&g));
    }
    combat(&mut g);
    assert_eq!(life(&g, 2), 16);
}

#[test]
fn cr_701_an_offer_too_good() {
    let mut g = pod(3);
    let mine = g.players[0].library[0].id;
    let theirs = g.players[1].library[0].id;
    let _ = (mine, theirs, Color::Green);
    cast(&mut g, catalog::tempt_with_discovery(), &[]);
    let lands = |s: usize| g.battlefield.iter().filter(|c| c.controller == s && c.definition.is_land()).count();
    let takers = lands(1) + lands(2);
    assert_eq!(lands(0), 1 + takers, "one, and one for each who took it");
}

#[test]
fn cr_701_38_time_or_money() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let spell = cast(&mut g, catalog::expropriate(), &[]);
    assert!(exiled(&g, spell));
    let turns = g.battlefield_find(ring).unwrap().controller == 0;
    until(&mut g, 0, TurnStep::End);
    g.perform_action(GameAction::PassPriority).unwrap();
    until_turn_changes(&mut g);
    assert!(turns || g.active_player_idx == 0, "each vote bought something");
}

fn until_turn_changes(g: &mut crabomination::game::GameState) {
    let turn = g.turn_number;
    while g.turn_number == turn {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}
