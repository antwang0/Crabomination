//! Cards no test had ever played, the wordiest first: each does what it says, once.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn of_name(g: &GameState, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.definition.name == name).map(|c| c.id).collect()
}

fn deck(g: &GameState, seat: usize) -> usize {
    g.players[seat].library.len()
}

/// Enters a Saga with `n` chapters already read, and reads the next.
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
fn venser_visionary_traveler() {
    let mut g = pod(3);
    let venser = walker(&mut g, 0, catalog::venser_visionary_traveler(), 5);
    let bear = enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 2, "it wasn't cast from the hand");
    let cast_one = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, cast_one), (2, 2));
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (1, 1), "nontoken");
    assert!(loyalty(&mut g, venser, 0, Some(perm(cast_one))));
    assert!(exiled(&g, cast_one));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, cast_one), (4, 4));
}

#[test]
fn nahiri_heir_of_the_ancients() {
    let mut g = pod(2);
    let nahiri = walker(&mut g, 0, catalog::nahiri_heir_of_the_ancients(), 4);
    let blade = ready(&mut g, 0, catalog::bonesplitter());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let mut made = g.clone();
    script(&mut made, [DecisionAnswer::Cards(vec![blade])]);
    assert!(loyalty(&mut made, nahiri, 0, None));
    assert_eq!(pt(&made, tokens(&made, 0)[0]), (3, 1), "{}", asked(&made));
    ready(&mut g, 0, catalog::bonesplitter());
    assert!(loyalty(&mut g, nahiri, 2, Some(perm(wurm))));
    settle(&mut g);
    assert!(!on_board(&g, wurm), "two Equipment, four damage");
}

#[test]
fn soul_of_shandalar() {
    let mut g = pod(2);
    let soul = ready(&mut g, 0, catalog::soul_of_shandalar());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, soul, 0, &[Target::Player(1), perm(bear)]));
    settle(&mut g);
    assert_eq!((life(&g, 1), on_board(&g, bear)), (17, false));
    let buried = bury(&mut g, 0, catalog::soul_of_shandalar());
    assert!(activate(&mut g, buried, 1, &[Target::Player(1)]));
    assert!(exiled(&g, buried) && life(&g, 1) == 14);
}

#[test]
fn tamiyo_compleated_sage() {
    let mut g = pod(2);
    let tamiyo = walker(&mut g, 0, catalog::tamiyo_compleated_sage(), 5);
    let ring = bury(&mut g, 0, catalog::sol_ring());
    let mut copied = g.clone();
    copied.priority.player_with_priority = 0;
    copied
        .perform_action(GameAction::ActivateLoyaltyAbility { card_id: tamiyo, ability_index: 1, target: Some(perm(ring)), x_value: Some(1) })
        .unwrap();
    drain_stack(&mut copied);
    assert!(exiled(&copied, ring) && of_name(&copied, "Sol Ring").len() == 1 && count(&copied, tamiyo, CounterType::Loyalty) == 4);
    put(&mut g, tamiyo, CounterType::Loyalty, 2);
    assert!(loyalty(&mut g, tamiyo, 2, None));
    let book = of_name(&g, "Tamiyo's Notebook")[0];
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    let card_id = hand(&mut g, 0, catalog::hill_giant());
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    let held = cards(&g, 0);
    g.clear_sickness(book);
    assert!(activate(&mut g, book, 0, &[]));
    assert_eq!(cards(&g, 0) - held, 1);
}

#[test]
fn ajani_unyielding() {
    let mut g = pod(2);
    let ajani = walker(&mut g, 0, catalog::ajani_unyielding(), 9);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    let mut plus_two = g.clone();
    assert!(loyalty(&mut plus_two, ajani, 0, None));
    assert!(in_hand(&plus_two, 0, bear) && !in_hand(&plus_two, 0, bolt));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let mut swords = g.clone();
    assert!(loyalty(&mut swords, ajani, 1, Some(perm(wurm))));
    assert_eq!((exiled(&swords, wurm), life(&swords, 1)), (true, 26));
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 3);
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(loyalty(&mut g, ajani, 2, None));
    assert_eq!((pt(&g, elves), count(&g, jace, CounterType::Loyalty), pt(&g, wurm)), ((6, 6), 8, (6, 4)));
}

#[test]
fn slimefoots_survey() {
    let mut g = pod(2);
    let ids = [catalog::savannah(), catalog::mountain()].map(|d| g.add_card_to_library(0, d));
    script(&mut g, ids.map(|id| DecisionAnswer::Search(Some(id))));
    cast(&mut g, catalog::slimefoots_survey(), &[]);
    assert_eq!(ids.map(|id| g.battlefield_find(id).map(|c| c.tapped)), [Some(true); 2]);
}

#[test]
fn wilfred_mott() {
    let mut g = pod(2);
    let wilf = ready(&mut g, 0, catalog::wilfred_mott());
    put(&mut g, wilf, CounterType::Time, 1);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    upkeep(&mut g, 0);
    assert_eq!((count(&g, wilf, CounterType::Time), on_board(&g, bear)), (2, true), "{}", asked(&g));
}

#[test]
fn everything_pizza() {
    let mut g = pod(3);
    let held = cards(&g, 0);
    let pizza = enters(&mut g, 0, catalog::everything_pizza());
    assert_eq!(cards(&g, 0) - held, 1);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for seat in [1, 2] {
        hand(&mut g, seat, catalog::forest());
    }
    g.clear_sickness(pizza);
    assert!(activate(&mut g, pizza, 0, &[Target::Player(0), Target::Player(1), perm(bear)]));
    assert_eq!((life(&g, 0), cards(&g, 0) - held, cards(&g, 1), cards(&g, 2)), (23, 2, 0, 0));
    assert_eq!((life(&g, 1), pt(&g, bear)), (17, (5, 5)));
}

#[test]
fn kaito_cunning_infiltrator() {
    let mut g = pod(2);
    let kaito = walker(&mut g, 0, catalog::kaito_cunning_infiltrator(), 10);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(loyalty(&mut g, kaito, 2, None));
    cast_by(&mut g, 1, catalog::opt(), &[]);
    let ninja = tokens(&g, 0);
    assert_eq!(ninja.iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), [(2, 1)]);
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!(count(&g, kaito, CounterType::Loyalty), 2);
}

#[test]
fn ajani_valiant_protector() {
    let mut g = pod(2);
    let ajani = walker(&mut g, 0, catalog::ajani_valiant_protector(), 11);
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let mut dug = g.clone();
    let had = deck(&g, 0);
    assert!(loyalty(&mut dug, ajani, 1, None));
    assert!(in_hand(&dug, 0, bear) && deck(&dug, 0) == had - 1);
    assert!(loyalty(&mut g, ajani, 2, Some(perm(elves))));
    assert_eq!(pt(&g, elves), (21, 21));
    assert!(has(&g, elves, Keyword::Trample));
}

#[test]
fn the_wrath_of_khan() {
    let mut g = pod(3);
    let wurm = ready(&mut g, 1, catalog::colossal_dreadmaw());
    let khan = enters(&mut g, 0, catalog::the_wrath_of_khan());
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 4);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    assert!(has(&g, wurm, Keyword::Haste));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 1);
    let other = ready(&mut g, 2, catalog::sol_ring());
    chapter(&mut g, khan, 3);
    assert!(!on_board(&g, wurm) && !on_board(&g, other) && !on_board(&g, khan));
}

#[test]
fn mog_moogle_warrior() {
    let mut g = pod(2);
    let mog = ready(&mut g, 0, catalog::mog_moogle_warrior());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let opt = hand(&mut g, 1, catalog::opt());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear]), yes(), DecisionAnswer::Cards(vec![opt])]);
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, bear) && in_graveyard(&g, 1, opt), "{}", asked(&g));
    assert_eq!((cards(&g, 0), cards(&g, 1)), (1, 1));
    let made = tokens(&g, 0);
    assert_eq!((made.len(), pt(&g, made[0]), pt(&g, mog)), (1, (2, 3), (2, 3)));
}

#[test]
fn glyph_of_reincarnation() {
    let mut g = pod(2);
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    fight_out(&mut g, &[(bear, 1)], &[(wall, bear)]);
    cast(&mut g, catalog::glyph_of_reincarnation(), &[perm(wall)]);
    settle(&mut g);
    assert!(!on_board(&g, bear) || !on_board(&g, wurm), "one died, one came back");
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 1);
}

#[test]
fn aspiring_champion() {
    let mut g = pod(3);
    let champion = ready(&mut g, 0, catalog::aspiring_champion());
    let demon = on_top(&mut g, 0, catalog::abyssal_persecutor());
    fight_out(&mut g, &[(champion, 1)], &[]);
    assert!(!on_board(&g, champion) && on_board(&g, demon));
    assert_eq!((life(&g, 1), life(&g, 2)), (20 - 3 - 6, 14));
}

#[test]
fn loki_the_deceiver() {
    let mut g = pod(2);
    let loki = ready(&mut g, 0, catalog::loki_the_deceiver());
    let klaw = ready(&mut g, 0, catalog::klaw_master_of_sound());
    let held = cards(&g, 0);
    assert!(attack(&mut g, loki, 1));
    let copy = tokens(&g, 0)[0];
    assert_eq!((name(&g, copy), tapped(&g, copy)), ("Klaw, Master of Sound", true));
    assert!(on_board(&g, klaw), "it isn't legendary");
    combat(&mut g);
    assert_eq!((life(&g, 1), cards(&g, 0) - held), (13, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn kiora_sovereign_of_the_deep() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kiora_sovereign_of_the_deep());
    let bolt = on_top(&mut g, 0, catalog::divination());
    let held = cards(&g, 0);
    script(&mut g, [DecisionAnswer::Cards(vec![bolt])]);
    cast(&mut g, catalog::stormsurge_kraken(), &[]);
    assert!(in_graveyard(&g, 0, bolt), "{}", asked(&g));
    assert_eq!(cards(&g, 0) - held, 2);
}

#[test]
fn counters_and_jars() {
    let mut g = pod(2);
    let shrine = ready(&mut g, 0, catalog::shrine_of_piercing_vision());
    let jar = ready(&mut g, 0, catalog::jar_of_eyeballs());
    upkeep(&mut g, 0);
    cast(&mut g, catalog::opt(), &[]);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(count(&g, shrine, CounterType::Charge), 2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    on_top(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    let mut peek = g.clone();
    assert!(activate(&mut peek, jar, 0, &[]));
    assert!(in_hand(&peek, 0, wurm), "{}", asked(&peek));
    assert!(activate(&mut g, shrine, 0, &[]));
    assert!(in_hand(&g, 0, wurm) && !on_board(&g, shrine), "{}", asked(&g));
}

#[test]
fn sibylline_soothsayer() {
    let mut g = pod(2);
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    on_top(&mut g, 0, catalog::shock());
    cast(&mut g, catalog::sibylline_soothsayer(), &[]);
    let c = g.exile.iter().find(|c| c.id == wurm).unwrap();
    assert_eq!(c.counter_count(CounterType::Time), 3);
    for _ in 0..3 {
        until(&mut g, 1, TurnStep::PreCombatMain);
        until(&mut g, 0, TurnStep::PreCombatMain);
    }
    assert!(on_board(&g, wurm) && has(&g, wurm, Keyword::Haste));
}

#[test]
fn intrude_on_the_mind() {
    let mut g = pod(2);
    let had = (deck(&g, 0), g.players[0].graveyard.len(), cards(&g, 0));
    cast(&mut g, catalog::intrude_on_the_mind(), &[]);
    settle(&mut g);
    let binned = g.players[0].graveyard.len() - had.1 - 1;
    assert_eq!((had.0 - deck(&g, 0), cards(&g, 0) - had.2 + binned), (5, 5));
    let thopter = tokens(&g, 0);
    assert_eq!(thopter.len(), usize::from(binned > 0));
    if binned > 0 {
        assert_eq!(pt(&g, thopter[0]), (binned as i32, binned as i32));
    }
}

#[test]
fn summon_kujata() {
    let mut g = pod(3);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let kujata = enters(&mut g, 0, catalog::summon_kujata());
    assert!(!on_board(&g, a));
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    let held = cards(&g, 0);
    script(&mut g, [DecisionAnswer::Discard(vec![wurm])]);
    chapter(&mut g, kujata, 3);
    assert!(in_graveyard(&g, 0, wurm), "{}", asked(&g));
    // The turn's draw is behind the chapter: two cards for the one.
    assert!(cards(&g, 0) > held);
    assert_eq!((life(&g, 1), life(&g, 2)), (14, 14));
}

#[test]
fn gossips_talent() {
    let mut g = pod(2);
    let class = ready(&mut g, 0, catalog::gossips_talent());
    put(&mut g, class, CounterType::Level, 0);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, class, 0, &[]), "level 2");
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(attack(&mut g, bear, 1));
    assert!(!block(&mut g, &[(wall, bear)]));
}

#[test]
fn the_cruelty_of_gix() {
    let mut g = pod(2);
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    let opt = hand(&mut g, 1, catalog::opt());
    let gix = enters(&mut g, 0, catalog::the_cruelty_of_gix());
    if in_hand(&g, 1, bear) {
        chapter(&mut g, gix, 1);
    }
    assert!(in_graveyard(&g, 1, bear) && in_hand(&g, 1, opt));
    chapter(&mut g, gix, 3);
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(0));
}

#[test]
fn nissa_leyline_tamer() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::nissa_leyline_tamer());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let wurm = g.add_card_to_library(0, catalog::craw_wurm());
    let held = cards(&g, 0);
    enters(&mut g, 0, catalog::forest());
    assert!(on_board(&g, bear) && !on_board(&g, wurm));
    enters(&mut g, 0, catalog::forest());
    assert!(!on_board(&g, wurm));
    assert_eq!(cards(&g, 0) - held, 2);
}

#[test]
fn lightning_coils() {
    let mut g = pod(2);
    let coils = ready(&mut g, 0, catalog::lightning_coils());
    put(&mut g, coils, CounterType::Charge, 4);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    upkeep(&mut g, 0);
    assert!(tokens(&g, 0).is_empty());
    destroy(&mut g, bear);
    upkeep(&mut g, 0);
    let made = tokens(&g, 0);
    assert_eq!((made.len(), pt(&g, made[0]), count(&g, coils, CounterType::Charge)), (5, (3, 1), 0));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn cabaretti_confluence() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let card_id = hand(&mut g, 0, catalog::cabaretti_confluence());
    flood(&mut g, 0);
    let cast = GameAction::CastSpellSpree {
        card_id, spree_modes: vec![0, 1, 2], target: Some(perm(bear)), additional_targets: vec![perm(ring), Target::Player(0)], x_value: None,
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, ring), "{}", asked(&g));
    let copy = tokens(&g, 0)[0];
    assert_eq!((pt(&g, copy), pt(&g, bear)), ((3, 3), (3, 3)));
    assert!(has(&g, copy, Keyword::Haste) && has(&g, bear, Keyword::FirstStrike));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn pink_horror() {
    let mut g = pod(2);
    let pink = ready(&mut g, 0, catalog::pink_horror());
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(life(&g, 1), 18);
    destroy(&mut g, pink);
    let blues = tokens(&g, 0);
    assert_eq!((blues.len(), pt(&g, blues[0])), (2, (2, 2)));
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(life(&g, 1), 16);
}

#[test]
fn shaun_father_of_synths() {
    let mut g = pod(2);
    let shaun = ready(&mut g, 0, catalog::shaun_father_of_synths());
    let klaw = ready(&mut g, 0, catalog::klaw_master_of_sound());
    script(&mut g, [yes()]);
    assert!(attack_all(&mut g, &[(klaw, 1)]));
    let synth = tokens(&g, 0);
    assert_eq!(synth.len(), 1, "{}", asked(&g));
    assert_eq!(name(&g, synth[0]), "Klaw, Master of Sound");
    assert!(g.computed_permanent(synth[0]).unwrap().subtypes().creature_types.contains(&CreatureType::Synth));
    destroy(&mut g, shaun);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn the_horus_heresy() {
    let mut g = pod(3);
    let a = ready(&mut g, 1, catalog::craw_wurm());
    let b = ready(&mut g, 2, catalog::serra_angel());
    let heresy = enters(&mut g, 0, catalog::the_horus_heresy());
    assert_eq!([a, b].map(|id| g.battlefield_find(id).unwrap().controller), [0, 0]);
    let held = cards(&g, 0);
    chapter(&mut g, heresy, 2);
    assert!(cards(&g, 0) - held >= 2);
    let mut gone = g.clone();
    destroy(&mut gone, heresy);
    assert_eq!([a, b].map(|id| gone.battlefield_find(id).unwrap().controller), [1, 2]);
}

#[test]
fn conjurers_mantle() {
    let mut g = pod(2);
    let mantle = ready(&mut g, 0, catalog::conjurers_mantle());
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(equip(&mut g, mantle, elves));
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    let druid = on_top(&mut g, 0, catalog::elvish_visionary());
    script(&mut g, [DecisionAnswer::Cards(vec![druid])]);
    assert!(attack(&mut g, elves, 1));
    assert!(in_hand(&g, 0, druid) && !in_hand(&g, 0, bear), "{}", asked(&g));
    assert_eq!((pt(&g, elves), tapped(&g, elves)), ((2, 2), false));
}

#[test]
fn gwaihir_greatest_of_the_eagles() {
    let mut g = pod(2);
    let gwaihir = ready(&mut g, 0, catalog::gwaihir_greatest_of_the_eagles());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(gwaihir, 1), (bear, 1)]));
    assert!(flying(&g, bear));
    gains(&mut g, 0, 2);
    let mut two = g.clone();
    end_step(&mut two, 0);
    assert!(tokens(&two, 0).is_empty());
    gains(&mut g, 0, 1);
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).iter().map(|&t| (pt(&g, t), flying(&g, t))).collect::<Vec<_>>(), [((3, 3), true)]);
}

#[test]
fn chromatic_armor() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    let armor = cast(&mut g, catalog::chromatic_armor(), &[perm(bear)]);
    assert_eq!(count(&g, armor, CounterType::Sleight), 1, "{}", asked(&g));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    settle(&mut g);
    assert!(on_board(&g, bear));
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    assert!(activate_x(&mut g, armor, 0, &[], Some(1), None));
    assert_eq!(count(&g, armor, CounterType::Sleight), 2);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    settle(&mut g);
    assert!(!on_board(&g, bear));
}

#[test]
fn necrosynthesis() {
    let mut g = pod(2);
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    cast(&mut g, catalog::necrosynthesis(), &[perm(elves)]);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!(pt(&g, elves), (2, 2));
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    on_top(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    destroy(&mut g, elves);
    assert!(in_hand(&g, 0, wurm), "{}", asked(&g));
}

#[test]
fn the_rani() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::the_rani());
    assert_eq!((of_name(&g, "Mark of the Rani").len(), pt(&g, bear)), (1, (4, 4)));
    g.active_player_idx = 1;
    fight_out(&mut g, &[(bear, 2)], &[]);
    assert_eq!((life(&g, 2), of_name(&g, "Clue").len()), (16, 1));
}

#[test]
fn kobayashi_maru_scenario() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kobayashi_maru_scenario());
    let mut turns = 0;
    while !g.is_game_over() {
        upkeep(&mut g, 0);
        settle(&mut g);
        turns += 1;
        assert!(turns <= 4);
    }
    assert_eq!((turns, g.game_over), (4, Some(Some(1))));
}

#[test]
fn dedicated_dollmaker() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::isamaru_hound_of_konda());
    let maker = enters(&mut g, 0, catalog::dedicated_dollmaker());
    assert!(!on_board(&g, theirs));
    let doll = tokens(&g, 1)[0];
    assert_eq!((name(&g, doll), pt(&g, doll)), ("Isamaru, Hound of Konda", (2, 2)));
    assert!(g.battlefield_find(doll).unwrap().definition.is_artifact());
    assert!(activate(&mut g, maker, 0, &[]) && !activate(&mut g, maker, 0, &[]));
}

#[test]
fn the_inner_light() {
    let mut g = pod(2);
    let angel = bury(&mut g, 0, catalog::serra_angel());
    let saga = enters(&mut g, 0, catalog::the_inner_light());
    assert!(on_board(&g, angel));
    chapter(&mut g, saga, 2);
    g.clear_sickness(angel);
    let held = cards(&g, 0);
    fight_out(&mut g, &[(angel, 1)], &[]);
    assert_eq!(cards(&g, 0) - held, 4);
    chapter(&mut g, saga, 3);
    assert_eq!((life(&g, 0), of_name(&g, "Treasure").len()), (24, 1));
}

#[test]
fn fire_nation_salvagers() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = bury(&mut g, 1, catalog::craw_wurm());
    let _ = enters(&mut g, 0, catalog::fire_nation_salvagers());
    plus(&mut g, mine, 1);
    fight_out(&mut g, &[(mine, 1)], &[]);
    assert_eq!(g.battlefield_find(wurm).map(|c| c.controller), Some(0));
}

#[test]
fn sycorax_commander() {
    let mut g = pod(2);
    for _ in 0..3 {
        hand(&mut g, 1, catalog::forest());
    }
    enters(&mut g, 0, catalog::sycorax_commander());
    let (left, hurt) = (cards(&g, 1), 20 - life(&g, 1));
    assert!((left, hurt) == (2, 0) || (left, hurt) == (3, 3), "{left} {hurt}");
}

#[test]
fn sierra_nukas_biggest_fan() {
    let mut g = pod(2);
    let sierra = ready(&mut g, 0, catalog::sierra_nukas_biggest_fan());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(sierra, 1), (bear, 1)], &[]);
    assert_eq!((count(&g, sierra, CounterType::Quest), of_name(&g, "Food").len()), (1, 1));
    let food = of_name(&g, "Food")[0];
    g.clear_sickness(food);
    let before: i32 = [sierra, bear].iter().map(|&id| pt(&g, id).0).sum();
    assert!(activate(&mut g, food, 0, &[]));
    assert_eq!([sierra, bear].iter().map(|&id| pt(&g, id).0).sum::<i32>(), before + 1);
}

#[test]
fn sentinel_sarah_lyons() {
    let mut g = pod(2);
    let sarah = ready(&mut g, 0, catalog::sentinel_sarah_lyons());
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::sol_ring());
    assert_eq!(pt(&g, a), (2, 2));
    cast(&mut g, catalog::ornithopter(), &[]);
    assert_eq!(pt(&g, a), (4, 4));
    assert!(attack_all(&mut g, &[(sarah, 1), (a, 1), (b, 1)]));
    assert_eq!(life(&g, 1), 18);
}

#[test]
fn rakavolver() {
    for (kickers, size, flies) in [(vec![], (2, 2), false), (vec![0], (4, 4), false), (vec![1], (3, 3), true), (vec![0, 1], (5, 5), true)] {
        let mut g = pod(2);
        flood(&mut g, 0);
        let card_id = hand(&mut g, 0, catalog::rakavolver());
        let both = kickers.contains(&0);
        let cast = GameAction::CastSpellKickers { card_id, kickers, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
        assert_eq!((pt(&g, card_id), flying(&g, card_id)), (size, flies));
        g.clear_sickness(card_id);
        fight_out(&mut g, &[(card_id, 1)], &[]);
        assert_eq!(life(&g, 0), if both { 20 + size.0 } else { 20 });
    }
}
