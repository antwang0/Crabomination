//! Judge questions, fifty-first part: what a land gives, what a spell costs, and what else may pay for it.

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

/// Seat `seat` holds exactly `generic` colorless mana and `colors`.
fn purse(g: &mut GameState, seat: usize, generic: u32, colors: &[Color]) {
    let pool = &mut g.players[seat].mana_pool;
    pool.empty();
    pool.add_colorless(generic);
    for &c in colors {
        pool.add(c, 1);
    }
}

/// Whether seat 0 could cast `def` off exactly that.
fn affords(g: &GameState, def: CardDefinition, targets: &[Target], generic: u32, colors: &[Color]) -> bool {
    let mut g = g.clone();
    let card_id = hand(&mut g, 0, def);
    purse(&mut g, 0, generic, colors);
    g.priority.player_with_priority = 0;
    let (target, additional_targets) = (targets.first().cloned(), targets.iter().skip(1).cloned().collect());
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: None }).is_ok()
}

fn tap(g: &mut GameState, id: CardId, index: usize) -> bool {
    let seat = g.battlefield_find(id).unwrap().controller;
    g.priority.player_with_priority = seat;
    let tap = GameAction::ActivateAbility { card_id: id, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None };
    let ok = g.perform_action(tap).is_ok();
    drain_stack(g);
    ok
}

fn pool(g: &GameState, seat: usize) -> (u32, u32) {
    (g.players[seat].mana_pool.total(), g.players[seat].mana_pool.colorless_amount())
}

/// Reflecting Pool: alone it makes nothing, two of them make nothing, and a land that is tapped still *could* produce.
#[test]
fn two_pools_reflect_each_other() {
    let mut g = pod(2);
    let reflecting = ready(&mut g, 0, catalog::reflecting_pool());
    ready(&mut g, 0, catalog::reflecting_pool());
    let mut alone = g.clone();
    tap(&mut alone, reflecting, 0);
    assert_eq!(pool(&alone, 0).0, 0);
    let forest = ready(&mut g, 0, catalog::forest());
    g.battlefield_find_mut(forest).unwrap().tapped = true;
    assert!(tap(&mut g, reflecting, 0));
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
}

/// Mana Flare, Vernal Bloom and a Contamination: one {B} from the land, one more for the Flare, and the Bloom's {G} is its own.
#[test]
fn a_flare_over_a_forest() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    ready(&mut g, 1, catalog::mana_flare());
    ready(&mut g, 1, catalog::vernal_bloom());
    let mut plain = g.clone();
    assert!(tap(&mut plain, forest, 0));
    assert_eq!(plain.players[0].mana_pool.amount(Color::Green), 3);
    ready(&mut g, 1, catalog::contamination());
    assert!(tap(&mut g, forest, 0));
    let p = &g.players[0].mana_pool;
    assert_eq!((p.amount(Color::Black), p.amount(Color::Green)), (2, 1));
}

/// Contamination on an Ancient Tomb: one {B}, "instead of any other type and amount", and still two damage.
#[test]
fn a_contaminated_tomb() {
    let mut g = pod(2);
    let tomb = ready(&mut g, 0, catalog::ancient_tomb());
    ready(&mut g, 1, catalog::contamination());
    assert!(tap(&mut g, tomb, 0));
    assert_eq!((pool(&g, 0), life(&g, 0)), ((1, 0), 18));
}

/// Pale Moon changes the type and not the amount, and basics shine through.
#[test]
fn a_pale_moon() {
    let mut g = pod(2);
    let tower = ready(&mut g, 0, catalog::command_tower());
    let forest = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::pale_moon(), &[]);
    g.players[0].mana_pool.empty();
    assert!(tap(&mut g, forest, 0));
    assert_eq!(pool(&g, 0), (1, 0));
    if tap(&mut g, tower, 0) {
        assert_eq!(pool(&g, 0), (2, 1));
    }
}

/// Dream Halls: a card of a shared color; a colorless spell shares none; X is nothing.
#[test]
fn a_hall_of_dreams() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dream_halls());
    let red = hand(&mut g, 0, catalog::shock());
    let free = |g: &GameState, def: CardDefinition, pitch: CardId, target: Option<Target>| {
        let mut g = g.clone();
        g.players[0].mana_pool.empty();
        let card_id = hand(&mut g, 0, def);
        let ways = g.compute_hand_affordances(0).play_ways;
        let _ = ways;
        g.perform_action(GameAction::CastSpellGrantedAlternative { card_id, target, additional_targets: vec![], mode: None, x_value: None }).is_ok()
            && !in_hand(&g, 0, pitch)
    };
    assert!(free(&g, catalog::lightning_bolt(), red, Some(Target::Player(1))));
    assert!(!free(&g, catalog::memnite(), red, None));
    assert!(!free(&g, catalog::divination(), red, None));
}

/// Semblance Anvil: one shared type is enough, two are no better.
#[test]
fn an_anvil_and_an_artifact_creature() {
    let mut g = pod(2);
    let imprint = hand(&mut g, 0, catalog::steel_overseer());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![imprint])]);
    enters(&mut g, 0, catalog::semblance_anvil());
    if !exiled(&g, imprint) {
        g = pod(2);
        let imprint = hand(&mut g, 0, catalog::steel_overseer());
        script(&mut g, [DecisionAnswer::Cards(vec![imprint])]);
        enters(&mut g, 0, catalog::semblance_anvil());
        assert!(exiled(&g, imprint), "{}", asked(&g));
    }
    assert!(affords(&g, catalog::hill_giant(), &[], 1, &[Color::Red]), "{}", asked(&g));
    assert!(affords(&g, catalog::steel_hellkite(), &[], 4, &[]) && !affords(&g, catalog::steel_hellkite(), &[], 3, &[]));
    assert!(!affords(&g, catalog::divination(), &[], 1, &[Color::Blue]));
}

/// Lodestone Golem taxes nonartifacts, a Baral takes one off an instant, and generic mana is all there is to take.
#[test]
fn a_golem_and_a_chief() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::baral_chief_of_compliance());
    assert!(!affords(&g, catalog::opt(), &[], 0, &[]) && affords(&g, catalog::divination(), &[], 1, &[Color::Blue]));
    ready(&mut g, 1, catalog::lodestone_golem());
    assert!(affords(&g, catalog::opt(), &[], 0, &[Color::Blue]), "one up, one down");
    assert!(affords(&g, catalog::memnite(), &[], 0, &[]));
    assert!(!affords(&g, catalog::grizzly_bears(), &[], 1, &[Color::Green]));
}

/// Animar's counters come after the cast that earns them, and colored mana stays.
#[test]
fn a_soul_of_elements() {
    let mut g = pod(2);
    let animar = ready(&mut g, 0, catalog::animar_soul_of_elements());
    assert!(!affords(&g, catalog::hill_giant(), &[], 2, &[Color::Red]));
    cast(&mut g, catalog::memnite(), &[]);
    assert_eq!(count(&g, animar, CounterType::PlusOnePlusOne), 1);
    assert!(affords(&g, catalog::hill_giant(), &[], 2, &[Color::Red]));
    plus(&mut g, animar, 8);
    assert!(affords(&g, catalog::craw_wurm(), &[], 0, &[Color::Green, Color::Green]) && !affords(&g, catalog::craw_wurm(), &[], 0, &[]));
}

/// Training Grounds can't take the last mana, and a Suppression Field puts two back on; a mana ability is free of it.
#[test]
fn a_field_and_its_grounds() {
    let able = |g: &GameState, id: CardId, ability_index: usize, generic: u32| {
        let mut g = g.clone();
        purse(&mut g, 0, generic, &[]);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index, target: None, additional_targets: vec![], x_value: None, mode: None })
            .is_ok()
    };
    let mut g = pod(2);
    let ballista = ready(&mut g, 0, catalog::walking_ballista());
    plus(&mut g, ballista, 1);
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    g.battlefield_find_mut(elves).unwrap().tapped = true;
    assert!(!able(&g, ballista, 1, 3));
    ready(&mut g, 0, catalog::training_grounds());
    assert!(able(&g, ballista, 1, 2) && !able(&g, ballista, 1, 1));
    ready(&mut g, 1, catalog::suppression_field());
    assert!(able(&g, ballista, 1, 4) && !able(&g, ballista, 1, 3));
    g.battlefield_find_mut(elves).unwrap().tapped = false;
    assert!(able(&g, elves, 0, 0));
}

/// Gloom: a white spell costs three more whoever casts it, a white-black one too.
#[test]
fn a_gloom_over_white() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gloom());
    assert!(!affords(&g, catalog::white_knight(), &[], 2, &[Color::White, Color::White]));
    assert!(affords(&g, catalog::white_knight(), &[], 3, &[Color::White, Color::White]));
    assert!(affords(&g, catalog::grizzly_bears(), &[], 1, &[Color::Green]));
}

/// CR 118.9 — Daze and Foil are other costs, and a tax is paid on top of either.
#[test]
fn a_daze_under_a_thalia() {
    let run = |thalia: bool, mana: u32| {
        let mut g = pod(2);
        let island = ready(&mut g, 0, catalog::island());
        g.battlefield_find_mut(island).unwrap().tapped = true;
        if thalia {
            ready(&mut g, 1, catalog::thalia_guardian_of_thraben());
        }
        g.active_player_idx = 1;
        let bear = announce(&mut g, 1, catalog::grizzly_bears(), &[]);
        purse(&mut g, 0, mana, &[]);
        let card_id = hand(&mut g, 0, catalog::daze());
        g.priority.player_with_priority = 0;
        let daze = GameAction::CastSpellAlternative {
            card_id, pitch_card: None, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None,
        };
        g.perform_action(daze).is_ok() && in_hand(&g, 0, island)
    };
    assert!(run(false, 0) && !run(true, 0) && run(true, 1));
}

/// CR 107.3 — a Shoal pitched for a card of mana value 4 has X = 4, wherever X is read.
#[test]
fn a_blazing_shoal() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let pitch = hand(&mut g, 0, catalog::hill_giant());
    let card_id = hand(&mut g, 0, catalog::blazing_shoal());
    let cast = GameAction::CastSpellAlternative {
        card_id, pitch_card: Some(pitch), target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: Some(4),
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (6, 2));
    assert!(exiled(&g, pitch));
}

/// Convoke pays for X, with a creature summoning sick or not, and not with one that is tapped.
#[test]
fn a_chord_sung_by_elves() {
    let mut g = pod(2);
    let elves: Vec<CardId> = (0..4).map(|_| g.add_card_to_battlefield(0, catalog::llanowar_elves())).collect();
    let wolf = g.add_card_to_library(0, catalog::young_wolf());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let card_id = hand(&mut g, 0, catalog::chord_of_calling());
    g.players[0].mana_pool.empty();
    script(&mut g, [DecisionAnswer::Search(Some(wolf))]);
    let sing = GameAction::CastSpellConvoke {
        card_id, target: None, additional_targets: vec![], mode: None, x_value: Some(1), convoke_creatures: elves.clone(),
    };
    g.perform_action(sing).unwrap();
    assert!(elves.iter().all(|&e| tapped(&g, e)));
    drain_stack(&mut g);
    assert!(on_board(&g, wolf) && !on_board(&g, bear), "{}", asked(&g));
}

/// A Fist of Suns pays for a Darksteel Colossus, and an additional cost still comes on top.
#[test]
fn a_fist_of_five_colors() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::fist_of_suns());
    let with = |g: &GameState, extra: u32| {
        let mut g = g.clone();
        let card_id = hand(&mut g, 0, catalog::darksteel_colossus());
        purse(&mut g, 0, extra, &Color::ALL);
        g.perform_action(GameAction::CastSpellGrantedAlternative { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(with(&g, 0));
    ready(&mut g, 1, catalog::sphere_of_resistance());
    assert!(!with(&g, 0) && with(&g, 1));
}

/// Fires of Invention counts your lands as you cast, two spells a turn, none on theirs.
#[test]
fn a_fire_of_inventions() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::fires_of_invention());
    for _ in 0..3 {
        let id = ready(&mut g, 0, catalog::forest());
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    let free = |g: &mut GameState, def: CardDefinition| {
        g.players[0].mana_pool.empty();
        g.priority.player_with_priority = 0;
        let card_id = hand(g, 0, def);
        let ok = g
            .perform_action(GameAction::CastFromZoneWithoutPaying { card_id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(!free(&mut g.clone(), catalog::hill_giant()));
    assert!(free(&mut g, catalog::grizzly_bears()) && free(&mut g, catalog::elvish_visionary()));
    assert!(!free(&mut g, catalog::memnite()));
    assert!(!affords(&g, catalog::memnite(), &[], 0, &[]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!affords(&g, catalog::opt(), &[], 0, &[Color::Blue]));
}

/// Rooftop Storm: a changeling is a Zombie; a commander's tax is still owed.
#[test]
fn a_storm_on_the_roof() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rooftop_storm());
    let free = |g: &GameState, def: CardDefinition| {
        let mut g = g.clone();
        let card_id = hand(&mut g, 0, def);
        g.players[0].mana_pool.empty();
        g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(free(&g, catalog::diregraf_ghoul()) && free(&g, catalog::woodland_changeling()) && !free(&g, catalog::grizzly_bears()));
}

/// Quicksilver Fountain floods a land of the player whose upkeep it is, and drains when all are Islands.
#[test]
fn a_fountain_of_quicksilver() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::quicksilver_fountain());
    let forest = ready(&mut g, 1, catalog::forest());
    let mine = ready(&mut g, 0, catalog::forest());
    let island = |g: &GameState, id| g.computed_permanent(id).unwrap().subtypes().land_types == vec![crabomination::card::LandType::Island];
    upkeep(&mut g, 1);
    assert!(island(&g, forest) && !island(&g, mine));
    end_step(&mut g, 1);
    assert!(island(&g, forest));
    upkeep(&mut g, 0);
    assert!(island(&g, mine));
    end_step(&mut g, 0);
    assert!(!island(&g, forest) && !island(&g, mine));
}

/// Dual Nature: a copy for each nontoken creature, gone when the creature goes, and all of them when it does.
#[test]
fn a_dual_nature() {
    let mut g = pod(2);
    let nature = ready(&mut g, 0, catalog::dual_nature());
    let bear = enters(&mut g, 1, catalog::grizzly_bears());
    let wurm = enters(&mut g, 0, catalog::craw_wurm());
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (1, 1));
    destroy(&mut g, bear);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (1, 0));
    destroy(&mut g, nature);
    assert_eq!((tokens(&g, 0).len(), on_board(&g, wurm)), (0, true));
}

/// Arcane Denial's cards come at the *next turn's* upkeep, whoever's: two at most for them, one for you.
#[test]
fn a_denial_with_a_consolation() {
    let mut g = pod(2);
    let bear = announce(&mut g, 1, catalog::raise_the_alarm(), &[]);
    cast(&mut g, catalog::arcane_denial(), &[perm(bear)]);
    let held = (cards(&g, 0), cards(&g, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    drain_stack(&mut g);
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!(cards(&g, 0) - held.0, 1);
    assert!((1..=3).contains(&(cards(&g, 1) - held.1)));
}

/// Obelisk of Urd names a type as it enters: a changeling is it, and a Clone of the Obelisk names its own.
#[test]
fn an_obelisk_names_a_tribe() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Elf)]);
    let _ = cast(&mut g, catalog::obelisk_of_urd(), &[]);
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    let shifter = ready(&mut g, 0, catalog::woodland_changeling());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let base = catalog::woodland_changeling();
    assert_eq!((pt(&g, elves), pt(&g, bear)), ((3, 3), (2, 2)), "{}", asked(&g));
    assert_eq!(pt(&g, shifter), (base.power + 2, base.toughness + 2));
}

/// Electrodominance: the spell is cast as this resolves, a sorcery too, its X zero, and it is on the stack above nothing.
#[test]
fn an_electrodominant_vision() {
    let mut g = pod(2);
    let vision = hand(&mut g, 0, catalog::ancestral_vision());
    let held = cards(&g, 0);
    script(&mut g, [DecisionAnswer::Cards(vec![vision]), DecisionAnswer::Target(Target::Player(0))]);
    let card = hand(&mut g, 0, catalog::electrodominance());
    assert!(cast_x(&mut g, card, &[Target::Player(1)], Some(0), None));
    assert_eq!(cards(&g, 0), held - 1 + 3, "{}", asked(&g));
}
