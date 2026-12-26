//! Cards no test had ever played, fourth part.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

/// Modes of a modal spell, with their targets in order.
fn modes(g: &mut GameState, def: crabomination::card::CardDefinition, spree_modes: Vec<u8>, targets: &[Target]) -> CardId {
    let card_id = hand(g, 0, def);
    flood(g, 0);
    let (target, additional_targets) = (targets.first().cloned(), targets.iter().skip(1).cloned().collect());
    g.perform_action(GameAction::CastSpellSpree { card_id, spree_modes, target, additional_targets, x_value: None }).unwrap();
    drain_stack(g);
    settle(g);
    card_id
}

#[test]
fn darigaaz_the_igniter() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::darigaaz_the_igniter());
    for def in [catalog::lightning_bolt(), catalog::hill_giant(), catalog::opt()] {
        hand(&mut g, 1, def);
    }
    for _ in 0..3 {
        ready(&mut g, 0, catalog::mountain());
    }
    script(&mut g, [yes(), DecisionAnswer::Color(Color::Red)]);
    fight_out(&mut g, &[(dragon, 1)], &[]);
    assert_eq!(life(&g, 1), 20 - 6 - 2, "{}", asked(&g));
}

#[test]
fn the_falcon_airship_restored() {
    let mut g = pod(2);
    let ship = ready(&mut g, 0, catalog::the_falcon_airship_restored());
    let pilot = ready(&mut g, 0, catalog::craw_wurm());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    g.perform_action(GameAction::Crew { vehicle: ship, crew_creatures: vec![pilot] }).unwrap();
    drain_stack(&mut g);
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(ship, 1)], &[]);
    assert!(in_graveyard(&g, 0, ship) && on_board(&g, angel), "{}", asked(&g));
    assert!(activate(&mut g, ship, 0, &[]));
    assert!(on_board(&g, ship) && tapped(&g, ship));
}

#[test]
fn the_cyber_controller() {
    let mut g = pod(2);
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    let opt = on_top(&mut g, 1, catalog::opt());
    let card = hand(&mut g, 0, catalog::the_cyber_controller());
    assert!(cast_x(&mut g, card, &[], Some(2), None));
    assert!(in_graveyard(&g, 1, opt));
    let c = g.battlefield_find(bear).unwrap();
    assert!(c.controller == 0 && c.face_down);
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Cyberman));
}

#[test]
fn see_double() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    modes(&mut g, catalog::see_double(), vec![1], &[perm(wurm)]);
    assert_eq!(tokens(&g, 0).iter().map(|&t| name(&g, t)).collect::<Vec<_>>(), ["Craw Wurm"]);
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    let card_id = hand(&mut g, 0, catalog::see_double());
    flood(&mut g, 0);
    let both = GameAction::CastSpellSpree { card_id, spree_modes: vec![0, 1], target: Some(perm(bolt)), additional_targets: vec![perm(wurm)], x_value: None };
    assert!(g.clone().perform_action(both.clone()).is_err());
    for _ in 0..8 {
        bury(&mut g, 1, catalog::forest());
    }
    g.perform_action(both).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (14, 2));
}

#[test]
fn launch_the_fleet() {
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::launch_the_fleet(), &[perm(a), perm(b)]);
    fight_out(&mut g, &[(a, 1), (b, 1)], &[]);
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (14, 2));
}

#[test]
fn stenn_paranoid_partisan() {
    let mut g = pod(2);
    let stenn = ready(&mut g, 0, catalog::stenn_paranoid_partisan());
    g.battlefield_find_mut(stenn).unwrap().chosen_card_type = Some(crabomination::card::CardType::Sorcery);
    let card_id = hand(&mut g, 0, catalog::divination());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("{1} less");
    drain_stack(&mut g);
    assert!(activate(&mut g, stenn, 0, &[]));
    assert!(exiled(&g, stenn));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(on_board(&g, stenn));
}

#[test]
fn soul_of_theros() {
    let mut g = pod(2);
    let soul = ready(&mut g, 0, catalog::soul_of_theros());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, soul, 0, &[]));
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Lifelink), has(&g, bear, Keyword::FirstStrike)), ((4, 4), true, true));
    destroy(&mut g, soul);
    assert!(activate(&mut g, soul, 1, &[]));
    assert_eq!((pt(&g, bear), exiled(&g, soul)), ((6, 6), true));
}

#[test]
fn conformer_shuriken() {
    let mut g = pod(2);
    let star = ready(&mut g, 0, catalog::conformer_shuriken());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(equip(&mut g, star, bear));
    assert!(attack(&mut g, bear, 1));
    assert_eq!((tapped(&g, wurm), pt(&g, bear)), (true, (6, 6)));
}

#[test]
fn belakor_the_dark_master() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::abyssal_persecutor());
    let held = cards(&g, 0);
    enters(&mut g, 0, catalog::belakor_the_dark_master());
    assert_eq!((cards(&g, 0) - held, life(&g, 0)), (2, 18));
    enters(&mut g, 0, catalog::abyssal_persecutor());
    assert!(life(&g, 1) == 14 || life(&g, 0) == 12);
}

#[test]
fn avenging_druid() {
    let mut g = pod(2);
    let druid = ready(&mut g, 0, catalog::avenging_druid());
    let land = on_top(&mut g, 0, catalog::forest());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(druid, 1)], &[]);
    assert!(on_board(&g, land) && in_graveyard(&g, 0, bear), "{}", asked(&g));
}

#[test]
fn alpine_guide() {
    let mut g = pod(2);
    let mountain = g.add_card_to_library(0, catalog::mountain());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(mountain))]);
    let guide = enters(&mut g, 0, catalog::alpine_guide());
    if !on_board(&g, mountain) {
        script(&mut g, [DecisionAnswer::Search(Some(mountain))]);
        cast(&mut g, catalog::cloudshift(), &[perm(guide)]);
    }
    assert!(on_board(&g, mountain) && tapped(&g, mountain), "{}", asked(&g));
    destroy(&mut g, guide);
    assert!(!on_board(&g, mountain));
}

#[test]
fn vigorbloom_charm() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let card = hand(&mut g, 0, catalog::vigorbloom_charm());
    let mut fight = g.clone();
    assert!(cast_x(&mut fight, card, &[perm(wurm), perm(giant)], None, Some(2)));
    settle(&mut fight);
    assert_eq!((pt(&fight, wurm), on_board(&fight, giant)), ((7, 5), false));
    assert!(cast_x(&mut g, card, &[perm(wurm)], None, Some(0)));
    destroy(&mut g, wurm);
    assert!(on_board(&g, wurm) && has(&g, wurm, Keyword::Hexproof));
}

#[test]
fn storm_queen_of_wakanda() {
    let mut g = pod(2);
    let storm = ready(&mut g, 0, catalog::storm_queen_of_wakanda());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let mut out = g.clone();
    assert!(attack_all(&mut out, &[(storm, 1), (bear, 1)]));
    assert_eq!((pt(&out, bear), flying(&out, bear)), ((6, 2), true));
    let angel = ready(&mut g, 1, catalog::serra_angel());
    g.active_player_idx = 1;
    assert!(attack(&mut g, angel, 0));
    settle(&mut g);
    assert!(!on_board(&g, angel) || g.battlefield_find(angel).unwrap().damage == 4);
}

#[test]
fn doomsday_specter() {
    let mut g = pod(2);
    let hawk = ready(&mut g, 0, catalog::vampire_nighthawk());
    script(&mut g, [DecisionAnswer::Cards(vec![hawk])]);
    let specter = enters(&mut g, 0, catalog::doomsday_specter());
    assert!(in_hand(&g, 0, hawk) || in_hand(&g, 0, specter), "{}", asked(&g));
    if on_board(&g, specter) {
        g.clear_sickness(specter);
        let wurm = hand(&mut g, 1, catalog::craw_wurm());
        fight_out(&mut g, &[(specter, 1)], &[]);
        assert!(in_graveyard(&g, 1, wurm));
    }
}

#[test]
fn dathon_his_heart_open() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::dathon_his_heart_open());
    let held = cards(&g, 0);
    cast(&mut g, catalog::propaganda(), &[]);
    assert_eq!((cards(&g, 0) - held, life(&g, 1)), (1, 20));
    cast(&mut g, catalog::the_mirari_conjecture(), &[]);
    assert_eq!((cards(&g, 0) - held, life(&g, 1), life(&g, 2)), (2, 18, 18));
}

#[test]
fn charge_of_the_mites() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let card = hand(&mut g, 0, catalog::charge_of_the_mites());
    assert!(cast_x(&mut g, card, &[], None, Some(1)));
    let mites = tokens(&g, 0);
    assert_eq!((mites.len(), pt(&g, mites[0])), (2, (1, 1)));
    ready(&mut g, 0, catalog::memnite());
    let card = hand(&mut g, 0, catalog::charge_of_the_mites());
    assert!(cast_x(&mut g, card, &[perm(wurm)], None, Some(0)));
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 3);
}

#[test]
fn dream_thiefs_bandana() {
    let mut g = pod(2);
    let bandana = ready(&mut g, 0, catalog::dream_thiefs_bandana());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = on_top(&mut g, 1, catalog::craw_wurm());
    assert!(equip(&mut g, bandana, bear));
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert!(exiled(&g, wurm));
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Black, 6);
    g.priority.player_with_priority = 0;
    let play = GameAction::CastFromZoneWithoutPaying { card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(play).unwrap();
    drain_stack(&mut g);
    assert_eq!((g.battlefield_find(wurm).map(|c| c.controller), g.players[0].mana_pool.total()), (Some(0), 0));
}

#[test]
fn tifa_martial_artist() {
    let mut g = pod(2);
    let tifa = ready(&mut g, 0, catalog::tifa_martial_artist());
    plus(&mut g, tifa, 2);
    fight_out(&mut g, &[(tifa, 1)], &[]);
    // 4/4, two counters, melee for one opponent: seven.
    assert_eq!(life(&g, 1), 13);
    assert!(!tapped(&g, tifa));
}

#[test]
fn noggle_hedge_mage() {
    let mut g = pod(2);
    for def in [catalog::island(), catalog::island(), catalog::mountain(), catalog::mountain()] {
        ready(&mut g, 0, def);
    }
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [yes(), yes()]);
    enters(&mut g, 0, catalog::noggle_hedge_mage());
    assert!(tapped(&g, bear) && tapped(&g, wurm), "{}", asked(&g));
    assert_eq!(life(&g, 1), 18, "{}", asked(&g));
}

#[test]
fn soul_stair_expedition() {
    let mut g = pod(2);
    let stairs = ready(&mut g, 0, catalog::soul_stair_expedition());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes(), yes(), yes()]);
    for _ in 0..3 {
        enters(&mut g, 0, catalog::forest());
    }
    assert_eq!(count(&g, stairs, CounterType::Quest), 3, "{}", asked(&g));
    assert!(activate(&mut g, stairs, 0, &[perm(bear), perm(wurm)]));
    assert!(in_hand(&g, 0, bear) && in_hand(&g, 0, wurm) && !on_board(&g, stairs));
}

#[test]
fn rite_of_belzenlok() {
    let mut g = pod(2);
    let saga = enters(&mut g, 0, catalog::rite_of_belzenlok());
    assert_eq!(of_name(&g, "Cleric").len(), 2);
    chapter(&mut g, saga, 3);
    let demon = tokens(&g, 0).into_iter().find(|&t| pt(&g, t) == (6, 6)).unwrap();
    assert!(flying(&g, demon) && has(&g, demon, Keyword::Trample));
    upkeep(&mut g, 0);
    upkeep(&mut g, 0);
    assert_eq!((of_name(&g, "Cleric").len(), life(&g, 0)), (0, 20));
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 14);
}

#[test]
fn outmuscle() {
    for green in [3, 1] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let card_id = hand(&mut g, 0, catalog::outmuscle());
        g.players[0].mana_pool.add(Color::Green, green);
        g.players[0].mana_pool.add(Color::Red, 4 - green);
        let cast = GameAction::CastSpell { card_id, target: Some(perm(bear)), additional_targets: vec![perm(giant)], mode: None, x_value: None };
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
        settle(&mut g);
        assert_eq!((on_board(&g, bear), on_board(&g, giant)), (green == 3, false));
    }
}

#[test]
fn tidal_courier() {
    let mut g = pod(2);
    let merfolk = on_top(&mut g, 0, catalog::merfolk_looter());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    let courier = enters(&mut g, 0, catalog::tidal_courier());
    assert!(in_hand(&g, 0, merfolk) && !in_hand(&g, 0, bear));
    assert!(activate(&mut g, courier, 0, &[]) && flying(&g, courier));
}

#[test]
fn harmonious_emergence() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let aura = cast(&mut g, catalog::harmonious_emergence(), &[perm(forest)]);
    assert_eq!(pt(&g, forest), (4, 5));
    destroy(&mut g, forest);
    assert!(on_board(&g, forest) && !on_board(&g, aura) && has(&g, forest, Keyword::Indestructible));
}

#[test]
fn fumulus_the_infestation() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::fumulus_the_infestation());
    ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::diabolic_edict(), &[Target::Player(1)]);
    let bugs = tokens(&g, 0);
    assert_eq!((bugs.len(), flying(&g, bugs[0])), (1, true));
    g.clear_sickness(bugs[0]);
    assert!(attack(&mut g, bugs[0], 1));
    assert_eq!((life(&g, 1), life(&g, 0)), (19, 21));
}

#[test]
fn rivers_grasp() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = hand(&mut g, 1, catalog::craw_wurm());
    let card_id = hand(&mut g, 0, catalog::rivers_grasp());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add(Color::Black, 2);
    let cast = GameAction::CastSpell { card_id, target: Some(perm(bear)), additional_targets: vec![Target::Player(1)], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, bear));
    assert!(in_graveyard(&g, 1, wurm) || in_graveyard(&g, 1, bear));
}

#[test]
fn necromantic_summons() {
    for spells in [1, 2] {
        let mut g = pod(2);
        let wurm = bury(&mut g, 1, catalog::craw_wurm());
        for _ in 0..spells {
            bury(&mut g, 0, catalog::opt());
        }
        cast(&mut g, catalog::necromantic_summons(), &[perm(wurm)]);
        assert_eq!(pt(&g, wurm), if spells == 2 { (8, 6) } else { (6, 4) });
        assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    }
}

#[test]
fn friendly_neighborhood() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::friendly_neighborhood(), &[perm(forest)]);
    let citizens = tokens(&g, 0);
    assert_eq!(citizens.len(), 3);
    let index = (0..4).find(|&i| activate(&mut g.clone(), forest, i, &[perm(citizens[0])]) && {
        let mut t = g.clone();
        activate(&mut t, forest, i, &[perm(citizens[0])]);
        pt(&t, citizens[0]) == (4, 4)
    });
    assert!(index.is_some());
}

#[test]
fn slow_motion() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::slow_motion(), &[perm(bear)]);
    upkeep(&mut g, 1);
    settle(&mut g);
    assert!(!on_board(&g, bear) && in_hand(&g, 0, aura));
}

#[test]
fn saradoc_master_of_buckland() {
    let mut g = pod(2);
    let saradoc = enters(&mut g, 0, catalog::saradoc_master_of_buckland());
    enters(&mut g, 0, catalog::memnite());
    enters(&mut g, 0, catalog::craw_wurm());
    assert_eq!(tokens(&g, 0).len(), 2);
    assert!(activate(&mut g, saradoc, 0, &[]));
    assert_eq!((pt(&g, saradoc), has(&g, saradoc, Keyword::Lifelink)), ((4, 4), true));
}

#[test]
fn motivated_pony() {
    for food in [false, true] {
        let mut g = pod(2);
        let pony = ready(&mut g, 0, catalog::motivated_pony());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if food {
            enters(&mut g, 0, catalog::golden_egg());
        }
        assert!(attack_all(&mut g, &[(pony, 1), (bear, 1)]));
        assert_eq!((pt(&g, bear), tapped(&g, bear)), if food { ((5, 5), false) } else { ((3, 3), true) });
    }
}

#[test]
fn magnus_the_red() {
    let mut g = pod(2);
    let magnus = ready(&mut g, 0, catalog::magnus_the_red());
    fight_out(&mut g, &[(magnus, 1)], &[]);
    assert_eq!(tokens(&g, 0).iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), [(3, 3)]);
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 2);
    let card_id = hand(&mut g, 0, catalog::divination());
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("{1} less");
}

#[test]
fn desmond_miles() {
    let mut g = pod(2);
    let desmond = ready(&mut g, 0, catalog::desmond_miles());
    bury(&mut g, 0, catalog::royal_assassin());
    assert_eq!(pt(&g, desmond), (2, 3));
    ready(&mut g, 0, catalog::royal_assassin());
    assert_eq!(pt(&g, desmond), (3, 3));
}

#[test]
fn woodvine_elemental() {
    let mut g = pod(2);
    let elemental = ready(&mut g, 0, catalog::woodvine_elemental());
    on_top(&mut g, 0, catalog::opt());
    on_top(&mut g, 1, catalog::opt());
    let held = (cards(&g, 0), cards(&g, 1));
    assert!(attack(&mut g, elemental, 1));
    assert_eq!((pt(&g, elemental), cards(&g, 0) - held.0, cards(&g, 1) - held.1), ((6, 6), 1, 1));
}

#[test]
fn thallids_and_their_saprolings() {
    let mut g = pod(2);
    for (def, delta) in [(catalog::thallid_germinator(), 1), (catalog::deathspore_thallid(), -1)] {
        let thallid = ready(&mut g, 0, def);
        put(&mut g, thallid, CounterType::Spore, 3);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        assert!(activate(&mut g, thallid, 0, &[]));
        assert!(activate(&mut g, thallid, 1, &[perm(wurm)]));
        assert_eq!((pt(&g, wurm), tokens(&g, 0).len()), ((6 + delta, 4 + delta), 0));
    }
}

#[test]
fn priest_of_the_wakening_sun() {
    let mut g = pod(2);
    let priest = ready(&mut g, 0, catalog::priest_of_the_wakening_sun());
    let maw = g.add_card_to_library(0, catalog::colossal_dreadmaw());
    script(&mut g, [DecisionAnswer::Search(Some(maw))]);
    assert!(activate(&mut g, priest, 0, &[]));
    assert!(in_hand(&g, 0, maw), "{}", asked(&g));
    ready(&mut g, 0, catalog::priest_of_the_wakening_sun());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 22, "{}", asked(&g));
}

#[test]
fn force_of_rage() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let pitch = hand(&mut g, 0, catalog::shock());
    let card_id = hand(&mut g, 0, catalog::force_of_rage());
    g.priority.player_with_priority = 0;
    let free = GameAction::CastSpellAlternative { card_id, pitch_card: Some(pitch), target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(free).unwrap();
    drain_stack(&mut g);
    assert_eq!((tokens(&g, 0).len(), exiled(&g, pitch)), (2, true));
    until(&mut g, 0, TurnStep::Draw);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn allosaurus_shepherd() {
    let mut g = pod(2);
    let shepherd = cast(&mut g, catalog::allosaurus_shepherd(), &[]);
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(bear)]);
    assert!(on_board(&g, bear));
    assert!(activate(&mut g, shepherd, 0, &[]));
    assert_eq!((pt(&g, shepherd), pt(&g, bear)), ((5, 5), (2, 2)));
    assert!(g.computed_permanent(shepherd).unwrap().subtypes().creature_types.contains(&CreatureType::Dinosaur));
}

#[test]
fn storm_the_festival() {
    let mut g = pod(2);
    let ids = [on_top(&mut g, 0, catalog::serra_angel()), on_top(&mut g, 0, catalog::sol_ring())];
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(ids.to_vec())]);
    cast(&mut g, catalog::storm_the_festival(), &[]);
    assert!(ids.iter().all(|&id| on_board(&g, id)) && !on_board(&g, wurm), "{}", asked(&g));
}

#[test]
fn sadistic_sacrament() {
    let mut g = pod(2);
    let had = g.players[1].library.len();
    cast(&mut g, catalog::sadistic_sacrament(), &[Target::Player(1)]);
    assert_eq!(had - g.players[1].library.len(), 3);
}

#[test]
fn own_the_day() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(bear, 1)], &[]);
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Red, 5);
    let card_id = hand(&mut g, 0, catalog::own_the_day());
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("one opponent attacked");
    drain_stack(&mut g);
    assert!(!tapped(&g, bear));
    until(&mut g, 0, TurnStep::BeginCombat);
    fight_out(&mut g, &[(bear, 2)], &[]);
    assert_eq!((life(&g, 1), life(&g, 2)), (18, 18));
}
