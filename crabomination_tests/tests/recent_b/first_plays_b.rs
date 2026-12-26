//! Cards no test had ever played, second part.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn of_name(g: &GameState, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.definition.name == name).map(|c| c.id).collect()
}

/// Reads chapter `n` of `id` in its controller's next precombat main phase.
fn chapter(g: &mut GameState, id: CardId, n: u32) {
    g.battlefield_find_mut(id).unwrap().remove_counters(CounterType::Lore, 99);
    put(g, id, CounterType::Lore, n - 1);
    g.active_player_idx = g.battlefield_find(id).unwrap().controller;
    g.step = TurnStep::Draw;
    while g.step != TurnStep::PreCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(g);
    settle(g);
}

#[test]
fn jinxed_choker() {
    let mut g = pod(2);
    let choker = ready(&mut g, 0, catalog::jinxed_choker());
    end_step(&mut g, 0);
    let c = g.battlefield_find(choker).unwrap();
    assert_eq!((c.controller, c.counter_count(CounterType::Charge)), (1, 1));
    upkeep(&mut g, 1);
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn geist_of_regret() {
    let mut g = pod(2);
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    let sorcery = g.add_card_to_library(0, catalog::divination());
    enters(&mut g, 0, catalog::geist_of_regret());
    assert!(in_graveyard(&g, 0, bolt) && in_graveyard(&g, 0, sorcery));
    let think = bury(&mut g, 0, catalog::think_twice());
    let held = cards(&g, 0);
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFlashback { card_id: think, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0) - held, 2);
}

#[test]
fn trial_of_a_time_lord() {
    let mut g = pod(2);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let saga = enters(&mut g, 0, catalog::trial_of_a_time_lord());
    assert!(exiled(&g, a));
    let mut gone = g.clone();
    destroy(&mut gone, saga);
    assert!(on_board(&gone, a));
    let b = ready(&mut g, 1, catalog::craw_wurm());
    chapter(&mut g, saga, 2);
    assert!(exiled(&g, b));
}

#[test]
fn rootcast_apprenticeship() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let card_id = hand(&mut g, 0, catalog::rootcast_apprenticeship());
    flood(&mut g, 0);
    let cast = GameAction::CastSpellSpree {
        card_id, spree_modes: vec![0, 2, 3], target: Some(perm(bear)), additional_targets: vec![Target::Player(0), Target::Player(1)], x_value: None,
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, bear), of_name(&g, "Squirrel").len(), on_board(&g, ring)), ((4, 4), 1, false));
}

#[test]
fn kate_stewart() {
    let mut g = pod(2);
    let kate = ready(&mut g, 0, catalog::kate_stewart());
    let wilf = ready(&mut g, 0, catalog::wilfred_mott());
    upkeep(&mut g, 0);
    assert_eq!(of_name(&g, "Soldier").len(), 1);
    put(&mut g, wilf, CounterType::Time, 2);
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, kate, 1));
    assert_eq!(pt(&g, kate), (6, 6), "{}", asked(&g));
}

#[test]
fn the_thing() {
    let mut g = pod(2);
    let thing = ready(&mut g, 0, catalog::the_thing());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, thing), (5, 5));
    g.step = TurnStep::PreCombatMain;
    cast(&mut g, catalog::opt(), &[]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, thing), (9, 9));
}

#[test]
fn moira_brown_guide_author() {
    let mut g = pod(2);
    let moira = enters(&mut g, 0, catalog::moira_brown_guide_author());
    g.clear_sickness(moira);
    let guide = of_name(&g, "Wasteland Survival Guide")[0];
    assert!(equip(&mut g, guide, moira));
    assert_eq!(pt(&g, moira), (2, 3));
    assert!(attack(&mut g, moira, 1));
    assert_eq!(pt(&g, moira), (3, 4));
}

#[test]
fn captain_jean_luc_picard() {
    let mut g = pod(2);
    let picard = ready(&mut g, 0, catalog::captain_jean_luc_picard());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    cast(&mut g, catalog::opt(), &[]);
    let officers = of_name(&g, "Officer");
    assert_eq!((officers.len(), pt(&g, officers[0]), pt(&g, picard)), (1, (2, 2), (2, 3)));
}

#[test]
fn alpine_houndmaster() {
    let mut g = pod(2);
    let dog = g.add_card_to_library(0, catalog::alpine_watchdog());
    let cur = g.add_card_to_library(0, catalog::igneous_cur());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(dog)), DecisionAnswer::Search(Some(cur))]);
    let master = enters(&mut g, 0, catalog::alpine_houndmaster());
    assert!(in_hand(&g, 0, dog) && in_hand(&g, 0, cur), "{}", asked(&g));
    g.clear_sickness(master);
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(master, 1), (a, 1), (b, 1)]));
    assert_eq!(pt(&g, master), (4, 2));
}

#[test]
fn lagomos_hand_of_hatred() {
    let mut g = pod(2);
    let lagomos = ready(&mut g, 0, catalog::lagomos_hand_of_hatred());
    begin(&mut g, 0, TurnStep::BeginCombat);
    let made = tokens(&g, 0);
    assert_eq!((pt(&g, made[0]), has(&g, made[0], Keyword::Haste)), ((2, 1), true));
    g.step = TurnStep::PreCombatMain;
    for _ in 0..4 {
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        destroy(&mut g, bear);
    }
    assert!(!activate(&mut g, lagomos, 0, &[]));
    destroy(&mut g, made[0]);
    let held = cards(&g, 0);
    assert!(activate(&mut g, lagomos, 0, &[]));
    assert_eq!(cards(&g, 0) - held, 1);
}

#[test]
fn thought_hemorrhage() {
    let mut g = pod(2);
    let ids = [hand(&mut g, 1, catalog::opt()), hand(&mut g, 1, catalog::opt()), bury(&mut g, 1, catalog::opt())];
    let deep = g.add_card_to_library(1, catalog::opt());
    script(&mut g, [DecisionAnswer::NamedCard("Opt".into())]);
    cast(&mut g, catalog::thought_hemorrhage(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 14, "{}", asked(&g));
    assert!(ids.iter().all(|&id| exiled(&g, id)) && exiled(&g, deep));
}

#[test]
fn ordeal_of_nylea() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    let ordeal = cast(&mut g, catalog::ordeal_of_nylea(), &[perm(bear)]);
    assert!(attack(&mut g, bear, 1));
    assert!(on_board(&g, ordeal) && pt(&g, bear) == (4, 4));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let lands = of_name(&g, "Island").len();
    assert!(attack(&mut g, bear, 1));
    assert_eq!((on_board(&g, ordeal), pt(&g, bear), of_name(&g, "Island").len() - lands), (false, (5, 5), 2));
}

#[test]
fn rowan_fearless_sparkmage() {
    let mut g = pod(2);
    let rowan = walker(&mut g, 0, catalog::rowan_fearless_sparkmage(), 9);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    let mut burned = g.clone();
    assert!(loyalty(&mut burned, rowan, 1, Some(perm(bear))));
    assert_eq!(burned.battlefield_find(bear).unwrap().damage, 1);
    assert!(loyalty(&mut g, rowan, 2, None));
    let c = g.battlefield_find(bear).unwrap();
    assert_eq!((c.controller, c.tapped), (0, false));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

/// The Fallen Empires storage lands: a counter each upkeep while tapped, and a mana for each.
#[test]
fn storage_lands() {
    for (def, color) in [
        (catalog::sand_silos(), Color::Blue),
        (catalog::icatian_store(), Color::White),
        (catalog::dwarven_hold(), Color::Red),
        (catalog::bottomless_vault(), Color::Black),
    ] {
        let mut g = pod(2);
        let land = hand(&mut g, 0, def);
        g.perform_action(GameAction::PlayLand(land)).unwrap();
        assert!(tapped(&g, land));
        upkeep(&mut g, 0);
        upkeep(&mut g, 0);
        assert_eq!(count(&g, land, CounterType::Storage), 2);
        g.battlefield_find_mut(land).unwrap().tapped = false;
        upkeep(&mut g, 0);
        assert_eq!(count(&g, land, CounterType::Storage), 2, "untapped");
        g.players[0].mana_pool.empty();
        g.priority.player_with_priority = 0;
        let tap = GameAction::ActivateAbility { card_id: land, ability_index: 0, target: None, additional_targets: vec![], x_value: Some(2), mode: None };
        g.perform_action(tap).unwrap();
        drain_stack(&mut g);
        assert_eq!(g.players[0].mana_pool.amount(color), 2);
    }
}

#[test]
fn fugitive_of_the_judoon() {
    let mut g = pod(2);
    let saga = enters(&mut g, 0, catalog::fugitive_of_the_judoon());
    assert_eq!((of_name(&g, "Human").len(), of_name(&g, "Alien Rhino").len()), (1, 1));
    chapter(&mut g, saga, 2);
    assert_eq!(of_name(&g, "Clue").len(), 1);
}

#[test]
fn ranger_class() {
    let mut g = pod(2);
    let class = enters(&mut g, 0, catalog::ranger_class());
    let wolf = of_name(&g, "Wolf")[0];
    g.clear_sickness(wolf);
    assert!(activate(&mut g, class, 0, &[]));
    assert!(attack(&mut g.clone(), wolf, 1));
    g.step = TurnStep::PreCombatMain;
    assert!(activate(&mut g, class, 1, &[]));
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    assert!(attack(&mut g, wolf, 1));
    assert_eq!(pt(&g, wolf), (3, 3));
}

#[test]
fn mega_flare() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::craw_wurm());
    let a = ready(&mut g, 1, catalog::hill_giant());
    let b = ready(&mut g, 2, catalog::serra_angel());
    cast(&mut g, catalog::mega_flare(), &[perm(a), perm(b)]);
    settle(&mut g);
    assert!(!on_board(&g, a) && !on_board(&g, b) && tokens(&g, 0).is_empty());
}

#[test]
fn spirit_water_revival() {
    let mut g = pod(2);
    let held = cards(&g, 0);
    let spell = cast(&mut g, catalog::spirit_water_revival(), &[]);
    assert!(exiled(&g, spell));
    assert!(matches!(cards(&g, 0) - held, 2 | 7));
}

#[test]
fn edifice_of_authority() {
    let mut g = pod(2);
    let edifice = ready(&mut g, 0, catalog::edifice_of_authority());
    let elves = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(!activate(&mut g, edifice, 1, &[perm(elves)]));
    assert!(activate(&mut g, edifice, 0, &[perm(elves)]));
    assert_eq!(count(&g, edifice, CounterType::Brick), 1);
    put(&mut g, edifice, CounterType::Brick, 2);
    g.battlefield_find_mut(edifice).unwrap().tapped = false;
    assert!(activate(&mut g, edifice, 1, &[perm(elves)]));
    assert!(!activate_by(&mut g, 1, elves, 0, &[]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!attack(&mut g.clone(), elves, 0));
}

#[test]
fn brigids_command() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let card_id = hand(&mut g, 0, catalog::brigids_command());
    flood(&mut g, 0);
    let cast = GameAction::CastSpellSpree {
        card_id, spree_modes: vec![2, 3], target: Some(perm(bear)), additional_targets: vec![perm(bear), perm(giant)], x_value: None,
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert!(on_board(&g, bear) && !on_board(&g, giant));
}

#[test]
fn curse_of_unbinding() {
    let mut g = pod(2);
    let wurm = on_top(&mut g, 1, catalog::craw_wurm());
    let forest = on_top(&mut g, 1, catalog::forest());
    cast(&mut g, catalog::curse_of_unbinding(), &[Target::Player(1)]);
    upkeep(&mut g, 1);
    assert_eq!(g.battlefield_find(wurm).map(|c| c.controller), Some(0));
    assert!(in_graveyard(&g, 1, forest));
}

#[test]
fn enduring_friendship() {
    let mut g = pod(2);
    let friend = ready(&mut g, 0, catalog::enduring_friendship());
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(pt(&g, friend), (3, 3));
    destroy(&mut g, friend);
    let c = g.computed_permanent(friend).unwrap();
    assert!(c.card_types().contains(&crabomination::card::CardType::Enchantment) && !c.card_types().contains(&crabomination::card::CardType::Creature));
}

#[test]
fn night_dealings() {
    let mut g = pod(2);
    let dealings = ready(&mut g, 0, catalog::night_dealings());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(count(&g, dealings, CounterType::Theft), 3);
    let two = g.add_card_to_library(0, catalog::grizzly_bears());
    let three = g.add_card_to_library(0, catalog::divination());
    script(&mut g, [DecisionAnswer::Search(Some(two))]);
    assert!(activate_x(&mut g, dealings, 0, &[], Some(2), None));
    assert!(in_hand(&g, 0, two) && !in_hand(&g, 0, three), "{}", asked(&g));
    assert_eq!(count(&g, dealings, CounterType::Theft), 1);
}

#[test]
fn lightning_reflexes() {
    for at_instant_speed in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if at_instant_speed {
            g.active_player_idx = 1;
        }
        let aura = cast(&mut g, catalog::lightning_reflexes(), &[perm(bear)]);
        assert_eq!(pt(&g, bear), (3, 2));
        assert!(has(&g, bear, Keyword::FirstStrike));
        until(&mut g, usize::from(!at_instant_speed), TurnStep::Upkeep);
        assert_eq!(on_board(&g, aura), !at_instant_speed);
    }
}

#[test]
fn degavolver() {
    let mut g = pod(2);
    flood(&mut g, 0);
    let card_id = hand(&mut g, 0, catalog::degavolver());
    g.perform_action(GameAction::CastSpellKickers { card_id, kickers: vec![0, 1], target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, card_id), (4, 4));
    assert!(has(&g, card_id, Keyword::FirstStrike));
    assert!(activate(&mut g, card_id, 0, &[]));
    destroy(&mut g, card_id);
    assert_eq!((on_board(&g, card_id), life(&g, 0)), (true, 17));
}

#[test]
fn see_the_unwritten() {
    for ferocious in [false, true] {
        let mut g = pod(2);
        if ferocious {
            ready(&mut g, 0, catalog::craw_wurm());
        }
        let ids: Vec<CardId> = (0..2).map(|_| on_top(&mut g, 0, catalog::serra_angel())).collect();
        script(&mut g, [DecisionAnswer::Cards(ids[..1 + usize::from(ferocious)].to_vec())]);
        cast(&mut g, catalog::see_the_unwritten(), &[]);
        assert_eq!(ids.iter().filter(|&&id| on_board(&g, id)).count(), 1 + usize::from(ferocious), "{}", asked(&g));
        assert_eq!(g.players[0].graveyard.len(), 8 + 1 - 1 - usize::from(ferocious));
    }
}

#[test]
fn osgood_operation_double() {
    let mut g = pod(2);
    cast(&mut g, catalog::osgood_operation_double(), &[]);
    assert_eq!(of_name(&g, "Osgood, Operation Double").len(), 2);
    assert_eq!(of_name(&g, "Clue").len(), 0);
    let think = bury(&mut g, 0, catalog::think_twice());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFlashback { card_id: think, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(of_name(&g, "Clue").len(), 2);
}

#[test]
fn interceptor_mechan() {
    let mut g = pod(2);
    let ring = bury(&mut g, 0, catalog::sol_ring());
    let mechan = enters(&mut g, 0, catalog::interceptor_mechan());
    assert!(in_hand(&g, 0, ring));
    let mut quiet = g.clone();
    end_step(&mut quiet, 0);
    assert_eq!(pt(&quiet, mechan), (2, 2));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    end_step(&mut g, 0);
    assert_eq!(pt(&g, mechan), (3, 3));
}

#[test]
fn helmut_zemo_mastermind() {
    let mut g = pod(2);
    let zemo = ready(&mut g, 0, catalog::helmut_zemo_mastermind());
    bury(&mut g, 0, catalog::divination());
    let opt = bury(&mut g, 0, catalog::opt());
    let held = cards(&g, 0);
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, zemo, 1));
    assert!(exiled(&g, opt), "{}", asked(&g));
    assert_eq!((cards(&g, 0) - held, pt(&g, zemo)), (1, (3, 3)));
}

#[test]
fn the_beast_deathless_prince() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let beast = cast(&mut g, catalog::the_beast_deathless_prince(), &[]);
    assert_eq!((tapped(&g, beast), count(&g, beast, CounterType::Stun)), (true, 6));
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    let held = cards(&g, 0);
    fight_out(&mut g, &[(wurm, 1)], &[]);
    assert_eq!((life(&g, 1), cards(&g, 0) - held, count(&g, beast, CounterType::Stun)), (14, 1, 5));
}

#[test]
fn sins_of_the_father() {
    let mut g = pod(3);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 2, catalog::grizzly_bears());
    let saga = enters(&mut g, 0, catalog::sins_of_the_father());
    assert!(!on_board(&g, a) && !on_board(&g, b));
    chapter(&mut g, saga, 2);
    assert_eq!(tokens(&g, 0).len(), 2);
    bury(&mut g, 1, catalog::craw_wurm());
    chapter(&mut g, saga, 3);
    let lost = (20 - life(&g, 1), 20 - life(&g, 2));
    assert!(lost == (2, 2) || lost == (1, 1), "{lost:?}");
}

#[test]
fn pallid_mycoderm() {
    let mut g = pod(2);
    let fungus = ready(&mut g, 0, catalog::pallid_mycoderm());
    for _ in 0..3 {
        upkeep(&mut g, 0);
    }
    assert!(activate(&mut g, fungus, 0, &[]) && !activate(&mut g, fungus, 0, &[]));
    assert!(activate(&mut g, fungus, 1, &[]));
    assert_eq!((pt(&g, fungus), tokens(&g, 0).len()), ((3, 5), 0));
}

#[test]
fn duggan_private_detective() {
    let mut g = pod(2);
    hand(&mut g, 0, catalog::forest());
    hand(&mut g, 0, catalog::forest());
    let duggan = enters(&mut g, 0, catalog::duggan_private_detective());
    let n = cards(&g, 0) as i32;
    assert_eq!((pt(&g, duggan), of_name(&g, "Clue").len()), ((n, n), 1));
    g.clear_sickness(duggan);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(activate(&mut g, duggan, 0, &[perm(wurm)]));
    assert_eq!(g.battlefield_find(wurm).map(|c| c.damage as i32), (2 * n < 4).then_some(2 * n));
    g.battlefield_find_mut(duggan).unwrap().tapped = false;
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!activate(&mut g, duggan, 0, &[perm(bear)]));
}

#[test]
fn zimone_and_dina() {
    let mut g = pod(2);
    let duo = ready(&mut g, 0, catalog::zimone_and_dina());
    draws(&mut g, 0, 2);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
    ready(&mut g, 0, catalog::grizzly_bears());
    let forest = hand(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Cards(vec![forest])]);
    let held = cards(&g, 0);
    assert!(activate(&mut g, duo, 0, &[]));
    assert!(on_board(&g, forest) && tapped(&g, forest), "{}", asked(&g));
    assert_eq!(cards(&g, 0), held);
}

#[test]
fn the_sword_of_kahless() {
    let mut g = pod(2);
    let sword = ready(&mut g, 0, catalog::the_sword_of_kahless());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, sword, bear));
    let warrior = on_top(&mut g, 0, catalog::mardu_shadowspear());
    script(&mut g, [DecisionAnswer::Cards(vec![warrior])]);
    assert!(attack(&mut g, bear, 1));
    assert!(on_board(&g, warrior) && pt(&g, bear) == (4, 4), "{}", asked(&g));
}

#[test]
fn eowyn_lady_of_rohan() {
    let mut g = pod(2);
    let eowyn = ready(&mut g, 0, catalog::eowyn_lady_of_rohan());
    let blade = ready(&mut g, 0, catalog::bonesplitter());
    g.players[0].mana_pool.empty();
    g.perform_action(GameAction::Equip { equipment: blade, target: eowyn }).expect("equip {1} costs nothing");
    drain_stack(&mut g);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(has(&g, eowyn, Keyword::FirstStrike) && has(&g, eowyn, Keyword::Vigilance));
}

#[test]
fn big_mother_mouser() {
    let mut g = pod(2);
    let mouser = enters(&mut g, 0, catalog::big_mother_mouser());
    g.clear_sickness(mouser);
    assert!(attack(&mut g, mouser, 1));
    assert_eq!(pt(&g, mouser), (4, 4));
    destroy(&mut g, mouser);
    assert_eq!(tokens(&g, 0).len(), 4);
}

#[test]
fn obelisk_of_alara() {
    let untap = |g: &mut GameState, id| g.battlefield_find_mut(id).unwrap().tapped = false;
    let mut g = pod(2);
    let obelisk = ready(&mut g, 0, catalog::obelisk_of_alara());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let held = cards(&g, 0);
    for (i, targets) in [vec![], vec![], vec![perm(bear)], vec![Target::Player(1)], vec![perm(mine)]].into_iter().enumerate() {
        assert!(activate(&mut g, obelisk, i, &targets));
        settle(&mut g);
        untap(&mut g, obelisk);
    }
    assert_eq!((life(&g, 0), cards(&g, 0), on_board(&g, bear), life(&g, 1), pt(&g, mine)), (25, held, false, 17, (6, 6)));
}

#[test]
fn exploratory_mission() {
    let mut g = pod(2);
    let mission = ready(&mut g, 0, catalog::exploratory_mission());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    on_top(&mut g, 0, catalog::forest());
    enters(&mut g, 0, catalog::forest());
    assert!(exiled(&g, bear));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .or_else(|_| g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None }))
        .unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    put(&mut g, mission, CounterType::Quest, 3);
    g.players[0].mana_pool.empty();
    enters(&mut g, 0, catalog::forest());
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 2);
}

#[test]
fn hellcarver_demon() {
    let mut g = pod(2);
    let demon = ready(&mut g, 0, catalog::hellcarver_demon());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let held = hand(&mut g, 0, catalog::forest());
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Discard(vec![held]), yes()]);
    fight_out(&mut g, &[(demon, 1)], &[]);
    assert_eq!((on_board(&g, ring), in_graveyard(&g, 0, held), on_board(&g, demon)), (false, true, true), "{}", asked(&g));
    assert!(on_board(&g, wurm), "{}", asked(&g));
}

#[test]
fn grim_reapers_sprint() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(bear, 1)], &[]);
    cast(&mut g, catalog::grim_reapers_sprint(), &[perm(bear)]);
    assert!(!tapped(&g, bear));
    until(&mut g, 0, TurnStep::BeginCombat);
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!(life(&g, 1), 20 - 2 - 4);
}

#[test]
fn grave_venerations() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::grave_venerations());
    assert_eq!(g.monarch, Some(0));
    destroy(&mut g, bear);
    assert_eq!((life(&g, 0), life(&g, 1)), (21, 19));
    end_step(&mut g, 0);
    assert!(in_hand(&g, 0, bear));
}

#[test]
fn defenders_of_humanity() {
    let mut g = pod(2);
    let card = hand(&mut g, 0, catalog::defenders_of_humanity());
    assert!(cast_x(&mut g, card, &[], Some(2), None));
    let made = tokens(&g, 0);
    assert_eq!((made.len(), pt(&g, made[0])), (2, (2, 2)));
    assert!(!activate_x(&mut g, card, 0, &[], Some(1), None));
    for id in made {
        destroy(&mut g, id);
    }
    assert!(activate_x(&mut g, card, 0, &[], Some(1), None));
    assert!(exiled(&g, card) && tokens(&g, 0).len() == 1);
}

#[test]
fn aetherworks_marvel() {
    let mut g = pod(2);
    let marvel = ready(&mut g, 0, catalog::aetherworks_marvel());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!(g.players[0].energy, 1);
    assert!(!activate(&mut g, marvel, 0, &[]));
    g.players[0].energy = 6;
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    assert!(activate(&mut g, marvel, 0, &[]));
    assert!(on_board(&g, wurm) && g.players[0].energy == 0, "{}", asked(&g));
}

#[test]
fn the_magic_mirror() {
    let mut g = pod(2);
    let mirror = ready(&mut g, 0, catalog::the_magic_mirror());
    put(&mut g, mirror, CounterType::Knowledge, 1);
    let held = cards(&g, 0);
    upkeep(&mut g, 0);
    assert_eq!((cards(&g, 0) - held, count(&g, mirror, CounterType::Knowledge)), (2, 2));
}

#[test]
fn samut_the_tested() {
    let mut g = pod(2);
    let samut = walker(&mut g, 0, catalog::samut_the_tested(), 7);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let mut strike = g.clone();
    assert!(loyalty(&mut strike, samut, 0, Some(perm(bear))));
    fight_out(&mut strike, &[(bear, 1)], &[]);
    assert_eq!(life(&strike, 1), 16);
    let ids = [catalog::craw_wurm(), catalog::jace_beleren()].map(|d| g.add_card_to_library(0, d));
    script(&mut g, ids.map(|id| DecisionAnswer::Search(Some(id))));
    assert!(loyalty(&mut g, samut, 2, None));
    assert!(ids.iter().all(|&id| on_board(&g, id)), "{}", asked(&g));
}

#[test]
fn raging_battle_mouse() {
    let mut g = pod(2);
    let mouse = ready(&mut g, 0, catalog::raging_battle_mouse());
    let mine = |g: &GameState| g.battlefield.iter().filter(|c| c.controller == 0).map(|c| pt(g, c.id).0).sum::<i32>();
    cast(&mut g, catalog::memnite(), &[]);
    let one = GameAction::CastSpell { card_id: hand(&mut g, 0, catalog::hill_giant()), target: None, additional_targets: vec![], mode: None, x_value: None };
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(one).expect("the second spell costs {1} less");
    drain_stack(&mut g);
    let before = mine(&g);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(mine(&g), before + 1);
    let _ = mouse;
}

#[test]
fn vincent_vengeful_atoner() {
    let mut g = pod(3);
    let vincent = ready(&mut g, 0, catalog::vincent_vengeful_atoner());
    plus(&mut g, vincent, 4);
    fight_out(&mut g, &[(vincent, 1)], &[]);
    assert_eq!((life(&g, 1), life(&g, 2), pt(&g, vincent)), (13, 13, (8, 8)));
}

#[test]
fn shaman_en_kor() {
    let mut g = pod(2);
    let shaman = ready(&mut g, 0, catalog::shaman_en_kor());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, shaman, 0, &[perm(wurm)]) && activate(&mut g, shaman, 0, &[perm(wurm)]));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(shaman)]);
    settle(&mut g);
    assert_eq!((g.battlefield_find(shaman).map(|c| c.damage), g.battlefield_find(wurm).unwrap().damage), (Some(1), 2));
}

#[test]
fn kardurs_vicious_return() {
    let mut g = pod(2);
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    let saga = enters(&mut g, 0, catalog::kardurs_vicious_return());
    chapter(&mut g, saga, 3);
    assert_eq!(pt(&g, wurm), (7, 5));
    assert!(has(&g, wurm, Keyword::Haste));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(has(&g, wurm, Keyword::Haste));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!has(&g, wurm, Keyword::Haste));
}

#[test]
fn high_score() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::high_score());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::dragonscale_boon(), &[perm(bear)]);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 3);
    let held = cards(&g, 0);
    end_step(&mut g, 0);
    assert_eq!(cards(&g, 0), held);
    destroy(&mut g, wurm);
    end_step(&mut g, 0);
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn mirrorpool() {
    let mut g = pod(2);
    let pool = ready(&mut g, 0, catalog::mirrorpool());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let mut spell = g.clone();
    let bolt = announce(&mut spell, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert!(activate(&mut spell, pool, 1, &[perm(bolt)]));
    assert_eq!(life(&spell, 1), 14);
    assert!(activate(&mut g, pool, 2, &[perm(bear)]));
    assert_eq!((of_name(&g, "Grizzly Bears").len(), on_board(&g, pool)), (2, false));
}
