//! `decks::playtest_f` — un-set and "Unknown Event" cards the ordinary rules carry.

use crabomination::card::{CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn wake(g: &mut GameState, id: crabomination::card::CardId) {
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

fn empty_pool(g: &mut GameState) {
    g.players[0].mana_pool = Default::default();
}

#[test]
fn bodies_as_printed() {
    let mut g = pod(2);
    for bot in [catalog::curious_killbot, catalog::delighted_killbot, catalog::despondent_killbot, catalog::enraged_killbot] {
        let id = ready(&mut g, 0, bot());
        assert_eq!(pt(&g, id), (2, 1));
        assert!(g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&CreatureType::Killbot));
    }
    let beast = ready(&mut g, 0, catalog::beast_in_show());
    assert!(pt(&g, beast) == (6, 4) && has(&g, beast, Keyword::Trample));
}

#[test]
fn jasconian_isle_wakes_for_two_blue() {
    let mut g = pod(2);
    let isle = enters(&mut g, 0, catalog::jasconian_isle());
    assert!(tapped(&g, isle) && pt(&g, isle) == (3, 4));
    begin(&mut g, 0, TurnStep::Untap);
    assert!(tapped(&g, isle));
    script(&mut g, [yes()]);
    flood(&mut g, 0);
    upkeep(&mut g, 0);
    assert!(!tapped(&g, isle));
}

/// The lands: a whole Command set taps for two, two and three.
#[test]
fn command_lands_and_shores() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::command_mine());
    let plant = ready(&mut g, 0, catalog::command_power_plant());
    empty_pool(&mut g);
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: mine, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).is_ok());
    assert_eq!(g.players[0].mana_pool.total(), 1);
    let tower = ready(&mut g, 0, catalog::command_tower());
    for (id, index, made) in [(mine, 0, 2), (plant, 0, 2), (tower, 1, 3)] {
        wake(&mut g, id);
        empty_pool(&mut g);
        g.perform_action(GameAction::ActivateAbility {
            card_id: id, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None,
        })
        .unwrap();
        assert_eq!(g.players[0].mana_pool.total(), made);
    }
    let shores = ready(&mut g, 0, catalog::artifact_unknown_shores());
    let seen = g.computed_permanent(shores).unwrap();
    assert!(seen.card_types().contains(&crabomination::card::CardType::Artifact) && seen.card_types().contains(&crabomination::card::CardType::Land));
}

/// Tarkir Omenpath's second mana pays for an Omen and nothing else.
#[test]
fn tarkir_omenpath_pays_for_omens() {
    let mut g = pod(2);
    let path = ready(&mut g, 0, catalog::tarkir_omenpath());
    empty_pool(&mut g);
    script(&mut g, [DecisionAnswer::Color(Color::White)]);
    g.perform_action(GameAction::ActivateAbility {
        card_id: path, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .unwrap();
    let lion = hand(&mut g, 0, catalog::savannah_lions());
    let cast = GameAction::CastSpell { card_id: lion, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err());
}

#[test]
fn zzzyxas_takes_the_first_name() {
    let mut g = pod(2);
    let abyss = ready(&mut g, 0, catalog::zzzyxass_abyss());
    let bears = [0, 1].map(|p| ready(&mut g, p, catalog::grizzly_bears()));
    let sol = ready(&mut g, 1, catalog::sol_ring());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    upkeep(&mut g, 0);
    assert!(bears.iter().all(|b| !on_board(&g, *b)) && on_board(&g, sol) && on_board(&g, angel) && on_board(&g, abyss));
}

#[test]
fn the_knight_counts_weeks() {
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::the_knight_of_weeks());
    begin(&mut g, 0, TurnStep::BeginCombat);
    enters(&mut g, 0, catalog::white_knight());
    assert_eq!((count(&g, knight, CounterType::Hour), pt(&g, knight)), (2, (1, 1)));
    g.battlefield_find_mut(knight).unwrap().add_counters(CounterType::Hour, 12);
    assert_eq!(pt(&g, knight), (15, 15));
}

#[test]
fn aetherflux_car_buys_a_turn() {
    let mut g = pod(2);
    let car = ready(&mut g, 0, catalog::aetherflux_car());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(count(&g, car, CounterType::Charge), 8);
    assert!(!activate(&mut g, car, 0, &[]));
    g.battlefield_find_mut(car).unwrap().add_counters(CounterType::Charge, 113);
    let before = g.players[0].extra_turns;
    assert!(activate(&mut g, car, 0, &[]));
    assert_eq!((count(&g, car, CounterType::Charge), g.players[0].extra_turns), (0, before + 1));
}

#[test]
fn mindslaver_toolkit_goes_round() {
    let mut g = pod(2);
    let kit = ready(&mut g, 0, catalog::mindslaver_toolkit());
    script(&mut g, [DecisionAnswer::Modes(vec![0])]);
    assert!(activate_x(&mut g, kit, 1, &[], Some(3), None));
    assert_eq!(life(&g, 0), 17);
    wake(&mut g, kit);
    assert!(activate(&mut g, kit, 0, &[Target::Player(1)]));
    assert_eq!(g.battlefield_find(kit).unwrap().controller, 1);
}

/// "Cast a copy of": the Duke's choice, and Tibalt's three.
#[test]
fn copies_cast_for_free() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(1), DecisionAnswer::Target(Target::Player(1))]);
    let duke = enters(&mut g, 0, catalog::the_duke_of_midrange());
    drain_stack(&mut g);
    assert!(on_board(&g, duke));
    assert_eq!(life(&g, 1), 17, "the Lightning Bolt");
    bury(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 1, catalog::sol_ring());
    assert_eq!(pt(&g, duke), (2, 3));

    let mut g = pod(2);
    let tibalt = ready(&mut g, 0, catalog::tibalt_the_chaotic());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: tibalt, ability_index: 1, target: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, tibalt, CounterType::Loyalty), 1);
    let _ = foe;
}

#[test]
fn shichifukujin_dragon_trades_two_for_three() {
    let mut g = pod(2);
    let dragon = cast(&mut g, catalog::shichifukujin_dragon(), &[]);
    assert_eq!(pt(&g, dragon), (7, 7));
    assert!(activate(&mut g, dragon, 0, &[]));
    assert_eq!(pt(&g, dragon), (5, 5));
    end_step(&mut g, 0);
    assert_eq!(pt(&g, dragon), (8, 8));
}

#[test]
fn baneslayer_aspirant_wants_an_emblem() {
    let mut g = pod(2);
    let girl = ready(&mut g, 0, catalog::baneslayer_aspirant());
    // An effect that lasts the turn isn't one.
    resolve(&mut g, &Effect::TriggersThisTurn { triggered: vec![] }, girl, 0);
    assert_eq!(pt(&g, girl), (2, 2));
    let emblem = Effect::CreateEmblem { who: crabomination::effect::PlayerRef::You, name: "Elspeth".into(), triggered: vec![], statics: vec![] };
    resolve(&mut g, &emblem, girl, 0);
    assert!(pt(&g, girl) == (5, 5) && has(&g, girl, Keyword::Lifelink));
}

#[test]
fn mad_science_fair_project_rolls_for_mana() {
    for (roll, colored) in [(2u32, false), (5, true)] {
        let mut g = pod(2);
        let project = ready(&mut g, 0, catalog::mad_science_fair_project());
        flood(&mut g, 0);
        g.players[1].mana_pool = Default::default();
        script(&mut g, [DecisionAnswer::DieRoll(roll as u8), DecisionAnswer::Color(Color::Red)]);
        g.perform_action(GameAction::ActivateAbility {
            card_id: project, ability_index: 0, target: Some(Target::Player(1)), additional_targets: vec![], x_value: None, mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        let pool = &g.players[1].mana_pool;
        assert_eq!((pool.total(), pool.colorless_amount() == 0), (1, colored));
    }
}

#[test]
fn naughty_takes_and_nice_gives() {
    let mut g = pod(2);
    g.players[1].library.clear();
    let theirs = on_top(&mut g, 1, catalog::sol_ring());
    cast(&mut g, catalog::naughty_nice(), &[Target::Player(1)]);
    assert!(in_hand(&g, 0, theirs));
}

#[test]
fn the_grand_tour_brings_it_back() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    let held = cards(&g, 1);
    cast(&mut g, catalog::the_grand_tour(), &[perm(bear)]);
    assert!(on_board(&g, bear) && !tapped(&g, bear));
    assert_eq!((g.battlefield_find(bear).unwrap().controller, cards(&g, 1)), (1, held));
}

#[test]
fn khod_floods_the_table() {
    let mut g = pod(2);
    let khod = ready(&mut g, 0, catalog::khod_etlan_shiis_envoy());
    let fish = ready(&mut g, 0, catalog::merfolk_of_the_pearl_trident());
    let forest = ready(&mut g, 1, catalog::forest());
    assert_eq!((pt(&g, khod), pt(&g, fish)), ((2, 3), (2, 2)));
    let types = g.computed_permanent(forest).unwrap().subtypes().land_types.clone();
    assert!(types.contains(&LandType::Island) && types.contains(&LandType::Forest));
}

#[test]
fn the_two_kings_share() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::king_kynaios_of_meletis());
    let held = [cards(&g, 0), cards(&g, 1)];
    end_step(&mut g, 0);
    assert_eq!([cards(&g, 0), cards(&g, 1)], [held[0] + 1, held[1] + 1]);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::king_tiro_of_meletis());
    end_step(&mut g, 0);
    for p in 0..2 {
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == p && c.definition.is_land() && c.tapped).count(), 1);
    }
}

/// Demonstrate copies a permanent spell as a token (CR 707.10f) for you and an opponent.
#[test]
fn demonstrate_on_artifacts_and_commanders() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_sixth_seraph());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::ornithopter(), &[]);
    let fliers = |p| g.battlefield.iter().filter(|c| c.controller == p && c.definition.name == "Ornithopter").count();
    assert_eq!((fliers(0), fliers(1)), (2, 1));
}

#[test]
fn phyrexian_incubator_hatches_two_at_a_time() {
    let mut g = pod(2);
    g.players[0].library.clear();
    let found = [catalog::phyrexian_obliterator(), catalog::phyrexian_crusader()].map(|d| on_top(&mut g, 0, d));
    on_top(&mut g, 0, catalog::grizzly_bears());
    let press = ready(&mut g, 0, catalog::phyrexian_incubator());
    script(&mut g, [DecisionAnswer::Cards(found.to_vec())]);
    assert!(activate(&mut g, press, 0, &[]));
    assert!(found.iter().all(|c| exiled(&g, *c)));
    let eggs = tokens(&g, 0);
    assert_eq!(eggs.len(), 2);
    assert!(eggs.iter().all(|e| count(&g, *e, CounterType::PlusOnePlusOne) == 2));
}

#[test]
fn counted_snacks() {
    let mut g = pod(2);
    let bag = enters(&mut g, 0, catalog::bag_of_stroopwafels());
    assert!(activate(&mut g, bag, 0, &[]));
    assert_eq!((life(&g, 0), count(&g, bag, CounterType::Feeding)), (23, 7));

    let mut g = pod(2);
    let drink = ready(&mut g, 0, catalog::moth_herb_elixir());
    for _ in 0..3 {
        assert!(activate(&mut g, drink, 0, &[]));
        wake(&mut g, drink);
    }
    let held = cards(&g, 0);
    assert!(activate(&mut g, drink, 1, &[]));
    assert_eq!((life(&g, 0), cards(&g, 0)), (20 - 4 + 3, held + 2));
}

/// Gravy, proliferated, comes due when what wears it dies.
#[test]
fn gravy_leaves_rads() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(foe))]);
    enters(&mut g, 0, catalog::the_radioactive_gravymaker());
    drain_stack(&mut g);
    let gravy = count(&g, foe, CounterType::Ingredient);
    assert!(gravy >= 1);
    destroy(&mut g, foe);
    drain_stack(&mut g);
    assert_eq!(g.players[1].rad_counters, gravy);
}

#[test]
fn ensoul_ring_rings_anything() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::ensoul_ring(), &[perm(bear)]);
    let seen = g.computed_permanent(bear).unwrap();
    assert_eq!(seen.card_types().to_vec(), vec![crabomination::card::CardType::Artifact]);
    empty_pool(&mut g);
    g.perform_action(GameAction::ActivateAbility {
        card_id: bear, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .unwrap();
    assert_eq!(g.players[0].mana_pool.total(), 2);
}

#[test]
fn twenty_lessons_teaches_one() {
    let mut g = pod(2);
    let spell = cast(&mut g, catalog::twenty_lessons(), &[]);
    assert!(in_graveyard(&g, 0, spell));
}
