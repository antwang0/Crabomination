//! Judge questions, twenty-eighth part: sizes switched, words changed, and lands that are something else.

use crabomination::card::{CardId, CardType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn lands(g: &GameState, id: CardId) -> Vec<LandType> {
    g.computed_permanent(id).unwrap().subtypes().land_types.to_vec()
}

fn is(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

/// Tapped for mana by the first ability it may use (a basic land type's own comes after what is printed).
fn tap(g: &mut GameState, id: CardId) -> bool {
    g.players[0].mana_pool.empty();
    g.battlefield_find_mut(id).unwrap().tapped = false;
    g.priority.player_with_priority = 0;
    (0..6).any(|ability_index| {
        g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index, target: None, additional_targets: vec![], x_value: None, mode: None }).is_ok()
    })
}

#[test]
fn cr_613_4d_a_switch_comes_last() {
    // Switched, then pumped: the pump is applied first (CR 613.4d).
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::serra_angel());
    plus(&mut g, bear, 1);
    cast(&mut g, catalog::about_face(), &[perm(bear)]);
    cast(&mut g, catalog::moment_of_craving(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (3, 3), "5/5 less 2/2, and switched");
    let maw = ready(&mut g, 0, catalog::typhoid_rats());
    cast(&mut g, catalog::giant_growth(), &[perm(maw)]);
    cast(&mut g, catalog::about_face(), &[perm(maw)]);
    cast(&mut g, catalog::about_face(), &[perm(maw)]);
    assert_eq!(pt(&g, maw), (4, 4));
    // A 0-power creature switched dies.
    let wall = ready(&mut g, 1, catalog::ornithopter());
    cast(&mut g, catalog::twisted_image(), &[perm(wall)]);
    assert!(in_graveyard(&g, 1, wall));
}

#[test]
fn cr_612_an_evolution_changes_the_words() {
    // Goblin becomes Elf on a Goblin King: it pumps Elves now, and is one if it was a Goblin.
    let mut g = pod(2);
    let king = ready(&mut g, 0, catalog::goblin_king());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let goblin = ready(&mut g, 0, catalog::raging_goblin());
    assert_eq!((pt(&g, elf), pt(&g, goblin)), ((1, 1), (2, 2)));
    script(&mut g, [DecisionAnswer::CreatureTypePair(CreatureType::Goblin, CreatureType::Elf)]);
    cast(&mut g, catalog::artificial_evolution(), &[perm(king)]);
    assert_eq!((pt(&g, elf), pt(&g, goblin)), ((2, 2), (1, 1)), "{}", asked(&g));
    assert!(g.computed_permanent(king).unwrap().subtypes().creature_types.contains(&CreatureType::Elf));
}

#[test]
fn cr_707_a_mirage_for_a_turn() {
    let mut g = pod(2);
    let mirror = ready(&mut g, 0, catalog::mirage_mirror());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let depths = ready(&mut g, 0, catalog::dark_depths());
    put(&mut g, depths, crabomination::card::CounterType::Ice, 10);
    assert!(activate(&mut g, mirror, 0, &[perm(angel)]));
    assert_eq!((name(&g, mirror), pt(&g, mirror)), ("Serra Angel", (4, 4)));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(name(&g, mirror), "Mirage Mirror");
    // A Dark Depths without counters, one of two by that name.
    until(&mut g, 0, TurnStep::PreCombatMain);
    script(&mut g, [DecisionAnswer::KeptLegend(mirror)]);
    assert!(activate(&mut g, mirror, 0, &[perm(depths)]));
    assert_eq!(named(&g, "Marit Lage"), 1, "{}", asked(&g));
}

#[test]
fn cr_508_a_bridge_and_a_hand() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::ensnaring_bridge());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!attack(&mut g.clone(), bear, 1), "the Bridge's controller has no cards");
    hand(&mut g, 1, catalog::forest());
    hand(&mut g, 1, catalog::forest());
    assert!(attack(&mut g.clone(), bear, 1));
    // Pumped once it attacks, it is attacking still.
    assert!(attack(&mut g, bear, 1));
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 15);
}

#[test]
fn cr_502_a_meekstone_reads_the_power_now() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::meekstone());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let rancor = ready(&mut g, 1, catalog::rancor());
    g.battlefield_find_mut(rancor).unwrap().attached_to = Some(bear);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    for id in [angel, bear, elf] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!([angel, bear, elf].map(|id| tapped(&g, id)), [true, true, false]);
}

#[test]
fn cr_101_a_city_of_solitude() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::city_of_solitude());
    let pinger = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(!activate_by(&mut g, 1, pinger, 0, &[Target::Player(0)]));
    let forest = ready(&mut g, 1, catalog::forest());
    assert!(!activate_by(&mut g, 1, forest, 0, &[]), "mana abilities are activated too");
    // Triggers still trigger.
    ready(&mut g, 1, catalog::soul_warden());
    cast(&mut g, catalog::memnite(), &[]);
    assert_eq!(life(&g, 1), 21);
}

#[test]
fn cr_704_5j_everything_is_legendary() {
    let mut g = pod(2);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::grizzly_bears());
    let forests = [ready(&mut g, 1, catalog::forest()), ready(&mut g, 1, catalog::forest())];
    cast(&mut g, catalog::leyline_of_singularity(), &[]);
    assert_eq!([a, b].iter().filter(|&&c| on_board(&g, c)).count(), 1);
    assert!(forests.iter().all(|&f| on_board(&g, f)));
    cast_by(&mut g, 0, catalog::raise_the_alarm(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
}

#[test]
fn cr_106_a_contaminated_land() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::contamination());
    let forest = ready(&mut g, 0, catalog::forest());
    let tomb = ready(&mut g, 0, catalog::ancient_tomb());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    for (id, black, all) in [(forest, 1, 1), (tomb, 1, 1), (ring, 0, 2)] {
        assert!(tap(&mut g, id));
        assert_eq!((g.players[0].mana_pool.amount(Color::Black), g.players[0].mana_pool.total()), (black, all));
    }
}

#[test]
fn cr_305_7_a_dawn_over_every_land() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::celestial_dawn());
    let island = ready(&mut g, 0, catalog::island());
    let theirs = ready(&mut g, 1, catalog::island());
    assert_eq!((lands(&g, island), lands(&g, theirs)), (vec![LandType::Plains], vec![LandType::Island]));
    // White mana is as good as any.
    assert!(tap(&mut g, island));
    assert_eq!(g.players[0].mana_pool.amount(Color::White), 1);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    let cast = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_ok());
}

#[test]
fn cr_205_1a_liquid_metal() {
    let mut g = pod(2);
    let coat = ready(&mut g, 0, catalog::liquimetal_coating());
    let forest = ready(&mut g, 1, catalog::forest());
    assert!(!legal(&g, catalog::ancient_grudge(), &[perm(forest)]));
    assert!(activate(&mut g, coat, 0, &[perm(forest)]));
    assert!(is(&g, forest, CardType::Artifact) && is(&g, forest, CardType::Land));
    cast(&mut g, catalog::ancient_grudge(), &[perm(forest)]);
    assert!(!on_board(&g, forest));
}

#[test]
fn cr_205_an_artifact_no_more() {
    // Neurok Transmuter's second ability: an artifact creature that isn't an artifact keeps its creature types.
    let mut g = pod(2);
    let neurok = ready(&mut g, 0, catalog::neurok_transmuter());
    let worker = ready(&mut g, 1, catalog::steel_overseer());
    assert!(activate(&mut g, neurok, 1, &[perm(worker)]));
    assert!(!is(&g, worker, CardType::Artifact) && is(&g, worker, CardType::Creature));
    assert!(!legal(&g, catalog::ancient_grudge(), &[perm(worker)]));
}

#[test]
fn cr_613_a_karned_mox_and_a_song() {
    let mut g = pod(2);
    let karn = ready(&mut g, 0, catalog::karn_silver_golem());
    let mox = ready(&mut g, 1, catalog::mox_pearl());
    let stone = ready(&mut g, 1, catalog::gilded_lotus());
    assert!(activate(&mut g, karn, 0, &[perm(mox)]));
    assert!(!on_board(&g, mox), "a 0/0");
    cast(&mut g, catalog::titanias_song(), &[]);
    assert_eq!(pt(&g, stone), (5, 5));
    assert!(!activate_by(&mut g, 1, stone, 0, &[]), "no abilities left");
    assert_eq!(pt(&g, karn), (4, 4), "already a creature, already with abilities");
}

#[test]
fn cr_702_73_a_vault_among_slivers() {
    let mut g = pod(2);
    let legion = ready(&mut g, 0, catalog::sliver_legion());
    let vault = ready(&mut g, 0, catalog::mutavault());
    assert_eq!(pt(&g, legion), (7, 7));
    assert!(activate(&mut g, vault, 1, &[]));
    assert_eq!((pt(&g, legion), pt(&g, vault)), ((8, 8), (3, 3)));
    // One turned into a Frog is no Sliver: it gets nothing and counts for nothing.
    let muscle = ready(&mut g, 0, catalog::muscle_sliver());
    assert_eq!(pt(&g, legion), (10, 10));
    cast(&mut g, catalog::turn_to_frog(), &[perm(muscle)]);
    assert_eq!((pt(&g, legion), pt(&g, muscle)), ((8, 8), (1, 1)));
}

#[test]
fn cr_613_a_starfield_of_enchantments() {
    let mut g = pod(2);
    let star = ready(&mut g, 0, catalog::starfield_of_nyx());
    let others: Vec<_> = [catalog::rhystic_study(), catalog::propaganda(), catalog::rest_in_peace()].into_iter().map(|d| ready(&mut g, 0, d)).collect();
    assert!(!is(&g, others[0], CardType::Creature));
    let fifth = ready(&mut g, 0, catalog::phyrexian_arena());
    assert_eq!((pt(&g, others[0]), pt(&g, others[2]), pt(&g, fifth)), ((3, 3), (2, 2), (3, 3)));
    assert!(!is(&g, star, CardType::Creature));
}

#[test]
fn cr_305_7_lush_growth_takes_and_gives() {
    let mut g = pod(2);
    let tomb = ready(&mut g, 0, catalog::ancient_tomb());
    let aura = ready(&mut g, 0, catalog::lush_growth());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(tomb);
    assert_eq!(lands(&g, tomb).len(), 3);
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    let hp = life(&g, 0);
    assert!(tap(&mut g, tomb));
    assert_eq!((g.players[0].mana_pool.total(), life(&g, 0)), (1, hp), "the Tomb's own ability is gone");
}

#[test]
fn cr_702_11_a_spotlight() {
    let mut g = pod(2);
    let bogle = ready(&mut g, 1, catalog::slippery_bogle());
    let shroud = ready(&mut g, 1, catalog::blastoderm());
    assert!(!legal(&g, catalog::murder(), &[perm(bogle)]));
    ready(&mut g, 0, catalog::glaring_spotlight());
    assert!(legal(&g, catalog::murder(), &[perm(bogle)]));
    assert!(!legal(&g, catalog::murder(), &[perm(shroud)]), "shroud is something else");
}

#[test]
fn cr_502_an_orb_while_untapped() {
    let mut g = pod(2);
    let orb = ready(&mut g, 0, catalog::static_orb());
    let all: Vec<_> = (0..4).map(|_| ready(&mut g, 1, catalog::forest())).collect();
    for &id in &all {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    let mut off = g.clone();
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(all.iter().filter(|&&i| !tapped(&g, i)).count(), 2);
    off.battlefield_find_mut(orb).unwrap().tapped = true;
    until(&mut off, 1, TurnStep::Upkeep);
    assert_eq!(all.iter().filter(|&&i| !tapped(&off, i)).count(), 4);
}

#[test]
fn cr_603_a_cauldron_returns_the_land() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::storm_cauldron());
    let forest = ready(&mut g, 0, catalog::forest());
    assert!(tap(&mut g, forest));
    assert_eq!(g.players[0].mana_pool.total(), 1);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, forest));
    assert!(g.perform_action(GameAction::PlayLand(forest)).is_ok());
    let other = hand(&mut g, 0, catalog::forest());
    assert!(g.perform_action(GameAction::PlayLand(other)).is_ok(), "one additional land");
}

#[test]
fn cr_201_3_a_spy_with_every_name() {
    // Named like the Bears it is Bile Blighted with them, and no legend's name is among them.
    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let kit = ready(&mut g, 1, catalog::spy_kit());
    g.battlefield_find_mut(kit).unwrap().attached_to = Some(elf);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::echoing_truth(), &[perm(bear)]);
    assert!(in_hand(&g, 1, bear) && in_hand(&g, 1, elf));
}
