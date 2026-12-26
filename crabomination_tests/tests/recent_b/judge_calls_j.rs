//! Judge questions, tenth part: planeswalkers, battles, mutated and face-down permanents.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn now(def: CardDefinition) -> CardDefinition {
    catalog::commander_text(&def).unwrap_or(def)
}

/// Seat 0's planeswalker with `n` loyalty.
fn walker(g: &mut GameState, def: CardDefinition, n: u32) -> CardId {
    let id = ready(g, 0, now(def));
    let c = g.battlefield_find_mut(id).unwrap();
    let had = c.counter_count(CounterType::Loyalty);
    c.remove_counters(CounterType::Loyalty, had);
    c.add_counters(CounterType::Loyalty, n);
    id
}

fn loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) -> bool {
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: index, target, x_value: None }).is_ok();
    drain_stack(g);
    ok
}

fn swing_at(g: &mut GameState, attacker: CardId, target: AttackTarget) -> bool {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = g.active_player_idx;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target }])).is_ok()
}

#[test]
fn cr_606_3_one_loyalty_ability_a_turn() {
    let mut g = pod(2);
    let lili = walker(&mut g, catalog::liliana_of_the_veil(), 4);
    assert!(loyalty(&mut g, lili, 0, None));
    assert!(!loyalty(&mut g, lili, 0, None));
    // CR 606.3 — The Chain Veil gives each of them one more.
    let veil = ready(&mut g, 0, catalog::the_chain_veil());
    assert!(activate(&mut g, veil, 0, &[]));
    assert!(loyalty(&mut g, lili, 0, None));
    assert!(!loyalty(&mut g, lili, 0, None));
    assert_eq!(count(&g, lili, CounterType::Loyalty), 6);
    // A new object hasn't used its own.
    let mut g = pod(2);
    let lili = walker(&mut g, catalog::liliana_of_the_veil(), 4);
    assert!(loyalty(&mut g, lili, 0, None));
    cast(&mut g, catalog::flicker(), &[perm(lili)]);
    assert_eq!(count(&g, lili, CounterType::Loyalty), 3);
    assert!(loyalty(&mut g, lili, 0, None));
}

#[test]
fn cr_120_3c_damage_to_a_walker() {
    let mut g = pod(2);
    let chandra = walker(&mut g, catalog::chandra_torch_of_defiance(), 4);
    // Deathtouch means nothing to it, lifelink does.
    let nighthawk = ready(&mut g, 1, catalog::vampire_nighthawk());
    g.active_player_idx = 1;
    assert!(swing_at(&mut g, nighthawk, AttackTarget::Planeswalker(chandra)));
    combat(&mut g);
    assert_eq!((count(&g, chandra, CounterType::Loyalty), life(&g, 0), life(&g, 1)), (2, 20, 22));
}

#[test]
fn cr_506_4c_the_attacked_walker_is_gone() {
    let mut g = pod(2);
    let chandra = walker(&mut g, catalog::chandra_torch_of_defiance(), 4);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::colossal_dreadmaw());
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    let both = [bear, wurm].map(|attacker| Attack { attacker, target: AttackTarget::Planeswalker(chandra) });
    g.perform_action(GameAction::DeclareAttackers(both.to_vec())).unwrap();
    destroy(&mut g, chandra);
    combat(&mut g);
    assert_eq!(life(&g, 0), 20, "trample or not, they attacked the walker");
}

#[test]
fn cr_704_5i_a_walker_at_zero_and_its_own_trigger() {
    let mut g = pod(2);
    let lili = walker(&mut g, catalog::liliana_of_the_veil(), 2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(loyalty(&mut g, lili, 1, Some(Target::Player(1))));
    assert!(!on_board(&g, lili) && !on_board(&g, bear), "the ability resolves without her");
}

#[test]
fn cr_310_a_siege_is_defended_by_the_other_player() {
    let mut g = pod(2);
    let siege = cast(&mut g, catalog::invasion_of_segovia(), &[]);
    let start = count(&g, siege, CounterType::Defense);
    assert_eq!(start, 4);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    assert!(swing_at(&mut g, wurm, AttackTarget::Battle(siege)));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
    assert!(!on_board(&g, siege) || g.battlefield_find(siege).unwrap().definition.name != "Invasion of Segovia", "defeated: exiled, and cast transformed");
    // CR 310.8 — burn can finish one.
    let mut g = pod(2);
    let siege = cast(&mut g, catalog::invasion_of_segovia(), &[]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(siege)]);
    assert_eq!(count(&g, siege, CounterType::Defense), 1);
}

#[test]
fn cr_702_140_a_mutated_pile() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let octopus = hand(&mut g, 0, catalog::sea_dasher_octopus());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastMutate { card_id: octopus, target: bear, on_top: false, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (3, 3), "the Bears are on top, counter and all");
    // Its ability is in there: combat damage draws.
    let held = cards(&g, 0);
    attack(&mut g, bear, 1);
    combat(&mut g);
    assert_eq!(cards(&g, 0), held + 1);
    // CR 730.3 — it dies as one and leaves both cards.
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 0, bear) && in_graveyard(&g, 0, octopus));
}

#[test]
fn cr_702_140c_a_mutating_spell_without_a_target() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let octopus = hand(&mut g, 0, catalog::sea_dasher_octopus());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastMutate { card_id: octopus, target: bear, on_top: true, x_value: None }).unwrap();
    destroy(&mut g, bear);
    drain_stack(&mut g);
    assert!(on_board(&g, octopus), "it resolves as a creature spell");
    assert_eq!(pt(&g, octopus), (2, 2));
}

#[test]
fn cr_708_2_a_face_down_card_is_nothing_but_a_two_two() {
    let mut g = pod(2);
    let angel = hand(&mut g, 0, catalog::exalted_angel());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id: angel }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, angel), (2, 2));
    // "Destroy target creature with mana value 3 or less" would, and a black-only removal sees no color.
    assert_eq!(g.computed_permanent(angel).unwrap().colors.len(), 0);
    assert!(legal(&g, catalog::doom_blade(), &[perm(angel)]));
    // CR 708.7 — turned up mid-combat it is the Angel, and it didn't enter.
    g.clear_sickness(angel);
    attack(&mut g, angel, 1);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::TurnFaceUp { card_id: angel }).unwrap();
    combat(&mut g);
    assert_eq!((life(&g, 1), life(&g, 0)), (16, 24));
}

#[test]
fn cr_708_4_ixidron_turns_them_down() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 1, catalog::shivan_dragon());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let ix = cast(&mut g, catalog::ixidron(), &[]);
    assert_eq!((pt(&g, dragon), pt(&g, angel)), ((2, 2), (2, 2)));
    assert_eq!(pt(&g, ix), (2, 2), "one for each face-down creature");
    assert!(!has(&g, dragon, Keyword::Flying));
    destroy(&mut g, dragon);
    let card = g.players[1].graveyard.iter().find(|c| c.id == dragon).unwrap();
    assert_eq!(card.definition.name, "Shivan Dragon");
}

#[test]
fn cr_122_a_skate_doubles_what_is_there() {
    let mut g = pod(2);
    let chandra = walker(&mut g, catalog::chandra_torch_of_defiance(), 4);
    let skate = cast(&mut g, catalog::deepglow_skate(), &[perm(chandra)]);
    let _ = (skate, CardType::Planeswalker);
    assert_eq!(count(&g, chandra, CounterType::Loyalty), 8);
    assert!(loyalty(&mut g, chandra, 3, Some(Target::Player(1))));
    assert_eq!(count(&g, chandra, CounterType::Loyalty), 1);
}

#[test]
fn cr_601_3_a_free_cast_minds_when_it_may_be_cast() {
    // Take the Bait: "only during combat on an opponent's turn". Invoke Calamity casts the other one and is exiled.
    let mut g = pod(2);
    let bait = hand(&mut g, 0, catalog::take_the_bait());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let calamity = cast(&mut g, catalog::invoke_calamity(), &[]);
    assert!(in_hand(&g, 0, bait));
    assert!(exiled(&g, bolt) && exiled(&g, calamity));
}

#[test]
fn cr_205_1a_a_land_that_is_one_no_longer() {
    // Darksteel Mutation takes a Dryad Arbor's landhood, its Forest and its mana with it.
    let mut g = pod(2);
    let arbor = ready(&mut g, 0, catalog::dryad_arbor());
    cast(&mut g, catalog::darksteel_mutation(), &[perm(arbor)]);
    let cp = g.computed_permanent(arbor).unwrap();
    assert!(!cp.card_types().contains(&CardType::Land) && cp.subtypes().land_types.is_empty());
    let forest = crabomination::card::SelectionRequirement::HasLandType(crabomination::card::LandType::Forest);
    assert!(!g.evaluate_requirement_static(&forest, &perm(arbor), 0, None));
    let tap = GameAction::ActivateAbility { card_id: arbor, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(tap).is_err());
}

#[test]
fn cr_903_9b_a_commander_by_command() {
    let mut g = edh(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let old = g.players[0].commanders[0];
    cast(&mut g, catalog::youre_in_command(), &[perm(bear)]);
    assert!(g.is_commander(bear) && !g.is_commander(old));
    script(&mut g, [yes()]);
    cast(&mut g, catalog::unsummon(), &[perm(bear)]);
    assert!(g.players[0].command.iter().any(|c| c.id == bear), "it may go to the command zone instead of the hand");
}
