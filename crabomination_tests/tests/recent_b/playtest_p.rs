//! `decks::playtest_p` and the last of `decks::unknown_event_g`, one test a rule.

use crabomination::card::{CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, shortcut};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn plain_cast(id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn total(g: &GameState, seat: usize) -> u32 {
    g.players[seat].mana_pool.total()
}

/// "Commander enchantment": cast on a commander in the command zone, and still on it when it comes, goes and comes back.
#[test]
fn a_lesson_outlasts_the_battlefield() {
    let mut g = edh(2);
    g.players[0].commanders.clear();
    let dog = g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()])[0];
    let held = cards(&g, 0);
    let vito = cast(&mut g, catalog::taught_by_vito(), &[perm(dog)]);
    assert_eq!((on_board(&g, vito), cards(&g, 0) - held), (true, 1));
    flood(&mut g, 0);
    let again = GameAction::CastFromCommandZone {
        card_id: dog,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    };
    g.perform_action(again).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, dog), has(&g, dog, Keyword::Lifelink)), ((3, 3), true));
    script(&mut g, [yes()]);
    destroy(&mut g, dog);
    cast(&mut g, catalog::fog(), &[]);
    assert!(g.players[0].command.iter().any(|c| c.id == dog) && on_board(&g, vito));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::taught_by_serra(), &[perm(bear)]));
}

#[test]
fn what_each_teacher_gives() {
    let taught = [
        (catalog::taught_by_surrak as fn() -> crabomination::card::CardDefinition, (4, 4), Keyword::Haste),
        (catalog::taught_by_serra, (2, 2), Keyword::Vigilance),
        (catalog::taught_by_bruce_tarl, (2, 2), Keyword::DoubleStrike),
    ];
    for (def, size, keyword) in taught {
        let mut g = edh(2);
        let dog = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
        g.players[0].commanders.push(dog);
        cast(&mut g, def(), &[perm(dog)]);
        assert_eq!((pt(&g, dog), has(&g, dog, keyword.clone())), (size, true), "{}", def().name);
    }
    let mut g = edh(2);
    let dog = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.players[0].commanders.push(dog);
    cast(&mut g, catalog::taught_by_narset(), &[perm(dog)]);
    cast(&mut g, catalog::fog(), &[]);
    assert_eq!(pt(&g, dog), (3, 3), "prowess");
}

#[test]
fn lands_that_cost_mana() {
    let mut g = pod(2);
    let glade = hand(&mut g, 0, catalog::glade_of_the_pump_spells());
    assert!(g.perform_action(GameAction::PlayLand(glade)).is_err());
    assert!(in_hand(&g, 0, glade));
    g.players[0].mana_pool.add(Color::Green, 3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.perform_action(GameAction::PlayLand(glade)).unwrap();
    drain_stack(&mut g);
    assert_eq!((total(&g, 0), pt(&g, bear)), (0, (4, 4)));
    let mut g = pod(2);
    let pool = ready(&mut g, 0, catalog::the_bird_pool());
    for _ in 0..7 {
        hand(&mut g, 0, catalog::island());
    }
    assert!(has(&g, pool, Keyword::Flying));
    assert!(activate(&mut g, pool, 0, &[]));
    assert_eq!(cards(&g, 0), 8);
}

#[test]
fn an_emblem_that_saves_once() {
    let mut g = pod(2);
    let mox = ready(&mut g, 1, catalog::mox_ruby());
    let shade = ready(&mut g, 1, catalog::baleful_strix());
    let angel = enters(&mut g, 0, catalog::puresteel_angel());
    drain_stack(&mut g);
    g.clear_sickness(angel);
    assert!(on_board(&g, mox) && exiled(&g, shade));
    attack(&mut g, angel, 1);
    combat(&mut g);
    g.players[0].poison_counters = 12;
    cast(&mut g, catalog::fog(), &[]);
    assert_eq!((g.is_game_over(), life(&g, 0), g.players[0].poison_counters), (false, 20, 0));
    g.players[0].life = 0;
    g.check_state_based_actions();
    assert!(g.is_game_over());
}

#[test]
fn everything_is_a_bolt() {
    let mut g = pod(2);
    flood(&mut g, 1);
    let theirs = hand(&mut g, 1, catalog::giant_growth());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.priority.player_with_priority = 1;
    g.perform_action(plain_cast(theirs, Some(perm(bear)))).unwrap();
    cast(&mut g, catalog::transcantation(), &[perm(theirs)]);
    assert!(!on_board(&g, bear) || life(&g, 0) == 17, "its controller aims it again");
    let card = g.players[1].graveyard.iter().find(|c| c.id == theirs).unwrap();
    assert_eq!(card.definition.name, "Giant Growth");
}

#[test]
fn a_learner_with_room() {
    let mut g = pod(2);
    let pupil = ready(&mut g, 0, catalog::learned_learner());
    assert!(!activate(&mut g.clone(), pupil, 0, &[]));
    g.players[0].max_hand_size = Some(9);
    assert!(activate(&mut g.clone(), pupil, 0, &[]));
    g.players[0].max_hand_size = None;
    assert!(!activate(&mut g, pupil, 0, &[]), "no maximum at all isn't one");
}

#[test]
fn four_walks_in_the_deck() {
    let mut g = pod(2);
    let side = hand(&mut g, 0, catalog::time_sidewalk());
    g.fire_start_of_game_effects();
    assert!(exiled(&g, side));
    assert_eq!(g.players[0].library.iter().filter(|c| c.definition.name == "Time Walk").count(), 4);
}

#[test]
fn a_creature_that_rebounds() {
    let mut g = pod(2);
    let ball = cast(&mut g, catalog::jeskai_baller(), &[]);
    assert_eq!((exiled(&g, ball), named(&g, "Athlete")), (true, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    script(&mut g, [yes()]);
    until(&mut g, 0, TurnStep::Draw);
    assert!(on_board(&g, ball));
    assert_eq!(named(&g, "Athlete"), 2, "cast again");
}

#[test]
fn attack_in_pairs() {
    let mut g = pod(2);
    g.seat_commanders(0, vec![catalog::rule_with_an_even_hand()]);
    let [a, b] = [0, 1].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(!attack(&mut g.clone(), a, 1));
    assert!(attack_all(&mut g, &[(a, 1), (b, 1)]));
    let sum = pt(&g, a).0 + pt(&g, b).0;
    assert_eq!(sum, 6);
}

#[test]
fn deeds_out_of_old_sagas() {
    let mut g = pod(2);
    let tale = bury(&mut g, 1, catalog::history_of_benalia());
    script(&mut g, [DecisionAnswer::Target(perm(tale))]);
    cast(&mut g, catalog::the_many_deeds_of_belzenlok(), &[]);
    assert!(exiled(&g, tale));
    assert_eq!(named(&g, "Knight"), 1);
}

#[test]
fn a_creature_with_no_name() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let fear = enters(&mut g, 0, catalog::fear_of_forgetting_names());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().definition.name, "");
    g.clear_sickness(fear);
    let ornithopter = ready(&mut g, 1, catalog::ornithopter());
    attack(&mut g, fear, 1);
    assert!(!block(&mut g.clone(), &[(bear, fear)]));
    assert!(block(&mut g, &[(ornithopter, fear)]));
}

#[test]
fn a_card_held_for_ransom() {
    let mut g = pod(2);
    let angel = hand(&mut g, 1, catalog::serra_angel());
    enters(&mut g, 0, catalog::frogkin_kidnapper());
    drain_stack(&mut g);
    assert!(exiled(&g, angel));
    g.players[1].mana_pool.add_colorless(3);
    g.priority.player_with_priority = 1;
    let pay = GameAction::ActivateAbility { card_id: angel, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(pay).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 1, angel));
}

#[test]
fn a_bear_goes_twice() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::bear_with_sets_mechanic());
    let friend = ready(&mut g, 0, catalog::serra_angel());
    attack_all(&mut g, &[(bear, 1), (friend, 1)]);
    while g.step != TurnStep::BeginCombat {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(&mut g);
    assert!(!attack(&mut g.clone(), friend, 1));
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20 - 2 - 4 - 2);
}

#[test]
fn a_third_side() {
    let mut g = pod(2);
    let maker = enters(&mut g, 0, catalog::incubation_triformer());
    drain_stack(&mut g);
    let egg = tokens(&g, 0)[0];
    assert!(!activate(&mut g.clone(), maker, 0, &[perm(egg)]), "an Incubator yet");
    assert!(activate(&mut g, egg, 0, &[]));
    assert!(activate(&mut g, maker, 0, &[perm(egg)]));
    assert_eq!(pt(&g, egg), (4, 4), "3/3 and its counter");
    assert!(g.computed_permanent(egg).unwrap().subtypes().creature_types.contains(&CreatureType::Horror));
}

#[test]
fn ten_life_and_no_more() {
    let mut g = pod(2);
    cast(&mut g, catalog::you_compleat_me(), &[]);
    assert_eq!(life(&g, 0), 10);
    resolve(&mut g, &shortcut::gain_life(5), CardId(0), 0);
    assert_eq!(life(&g, 0), 10);
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 9);
    resolve(&mut g, &shortcut::gain_life(5), CardId(0), 0);
    assert_eq!(life(&g, 0), 10);
    let _ = (CardType::Artifact, CounterType::PlusOnePlusOne, Selector::You, Effect::Noop);
}

#[test]
fn a_land_of_no_type() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::barrys_land());
    let before = total(&g, 0);
    let tap = GameAction::ActivateAbility { card_id: land, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(tap).unwrap();
    assert_eq!(total(&g, 0) - before, 1);
    assert!(g.battlefield_find(land).unwrap().definition.is_basic());
}
