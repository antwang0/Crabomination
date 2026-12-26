//! Judge questions, twenty-first part: cards that ask about your commander, and copies on the stack.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::pod;
use super::judge_kit::*;

/// Two seats, seat 0 with `def` in its command zone.
fn led_by(def: CardDefinition) -> (GameState, CardId) {
    let mut g = pod(2);
    let id = g.seat_commanders(0, vec![now(def)])[0];
    g.seat_commanders(1, vec![catalog::isamaru_hound_of_konda()]);
    (g, id)
}

fn lead(g: &mut GameState, id: CardId) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastFromCommandZone { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None };
    let ok = g.perform_action(cast).is_ok();
    drain_stack(g);
    g.clear_sickness(id);
    ok
}

fn in_command(g: &GameState, id: CardId) -> bool {
    g.players.iter().any(|p| p.command.iter().any(|c| c.id == id))
}

#[test]
fn a_free_guardianship_wants_a_commander_in_play() {
    let (mut g, dog) = led_by(catalog::isamaru_hound_of_konda());
    let target = announce(&mut g, 1, catalog::ancestral_recall(), &[Target::Player(1)]);
    g.players[0].mana_pool.empty();
    let guard = hand(&mut g, 0, catalog::fierce_guardianship());
    let free = GameAction::CastSpellAlternative { card_id: guard, pitch_card: None, target: Some(perm(target)), additional_targets: vec![], mode: None, x_value: None };
    g.priority.player_with_priority = 0;
    assert!(g.clone().perform_action(free.clone()).is_err(), "in the command zone nobody controls it");
    // Anybody's commander will do, so long as you control it.
    let theirs = g.players[1].commanders[0];
    let i = g.players[1].command.iter().position(|c| c.id == theirs).unwrap();
    let mut card = g.players[1].command.remove(i);
    card.controller = 0;
    g.battlefield.push(card);
    let _ = dog;
    let held = cards(&g, 1);
    g.perform_action(free).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 1), held);
}

#[test]
fn a_beacon_takes_a_commander_to_hand_untaxed() {
    let (mut g, dog) = led_by(catalog::isamaru_hound_of_konda());
    assert!(lead(&mut g, dog));
    destroy(&mut g, dog);
    assert!(in_command(&g, dog));
    let beacon = ready(&mut g, 0, catalog::command_beacon());
    assert!(activate(&mut g, beacon, 1, &[]));
    assert!(in_hand(&g, 0, dog));
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::White, 1);
    let cast = GameAction::CastSpell { card_id: dog, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_ok());
}

#[test]
fn a_courser_lends_the_commander_for_a_turn() {
    let (mut g, dog) = led_by(catalog::isamaru_hound_of_konda());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![dog])]);
    cast(&mut g, catalog::hellkite_courser(), &[]);
    assert!(on_board(&g, dog) && has(&g, dog, Keyword::Haste), "{}", asked(&g));
    // Put, not cast: no tax later.
    end_step(&mut g, 0);
    assert!(in_command(&g, dog));
    g.step = TurnStep::PreCombatMain;
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::White, 1);
    let cast = GameAction::CastFromCommandZone { card_id: dog, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None };
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(cast).is_ok());
}

#[test]
fn a_palace_counts_casts_and_an_insignia_too() {
    let (mut g, dog) = led_by(catalog::isamaru_hound_of_konda());
    ready(&mut g, 0, catalog::commanders_insignia());
    assert!(lead(&mut g, dog));
    assert_eq!(pt(&g, dog), (3, 3));
    destroy(&mut g, dog);
    let palace = ready(&mut g, 0, catalog::opal_palace());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(1);
    let tap = GameAction::ActivateAbility { card_id: palace, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.priority.player_with_priority = 0;
    g.perform_action(tap).unwrap();
    g.players[0].mana_pool.add_colorless(2);
    let cast = GameAction::CastFromCommandZone { card_id: dog, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    // The second cast: two counters, and +2/+2 from the Insignia.
    assert_eq!((count(&g, dog, CounterType::PlusOnePlusOne), pt(&g, dog)), (2, (6, 6)));
}

#[test]
fn a_vacuum_sends_every_commander_home() {
    let (mut g, dog) = led_by(catalog::isamaru_hound_of_konda());
    assert!(lead(&mut g, dog));
    cast(&mut g, catalog::leadership_vacuum(), &[Target::Player(0)]);
    assert!(in_command(&g, dog));
}

#[test]
fn jeskas_will_does_both_with_a_commander() {
    let (mut g, dog) = led_by(catalog::isamaru_hound_of_konda());
    for _ in 0..3 {
        hand(&mut g, 1, catalog::forest());
    }
    assert!(lead(&mut g, dog));
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    let will = hand(&mut g, 0, catalog::jeskas_will());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellSpree { card_id: will, spree_modes: vec![0, 1], target: Some(Target::Player(1)), additional_targets: vec![], x_value: None }).unwrap();
    let exile = g.exile.len();
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 3, "{}", asked(&g));
    assert_eq!(g.exile.len(), exile + 3);
}

#[test]
fn skullbriar_keeps_its_counters() {
    let (mut g, skull) = led_by(catalog::skullbriar_the_walking_grave());
    assert!(lead(&mut g, skull));
    plus(&mut g, skull, 3);
    destroy(&mut g, skull);
    assert!(in_command(&g, skull));
    assert!(lead(&mut g, skull));
    assert_eq!(pt(&g, skull), (4, 4));
    // Through a hand they are lost.
    script(&mut g, [DecisionAnswer::Bool(false)]);
    cast(&mut g, catalog::unsummon(), &[perm(skull)]);
    cast_x(&mut g, skull, &[], None, None);
    assert_eq!(pt(&g, skull), (1, 1));
}

#[test]
fn kediss_shares_the_blow() {
    let mut g = pod(4);
    let ids = g.seat_commanders(0, vec![now(catalog::kediss_emberclaw_familiar()), now(catalog::isamaru_hound_of_konda())]);
    for &id in &ids {
        assert!(lead(&mut g, id));
    }
    fight_out(&mut g, &[(ids[1], 1)], &[]);
    assert_eq!((1..4).map(|s| life(&g, s)).collect::<Vec<_>>(), [18, 18, 18]);
    // Its damage is no combat damage, so it isn't commander damage.
    assert_eq!(g.commander_damage.get(&(2, ids[1])), None);
}

#[test]
fn prossh_counts_the_tax() {
    let (mut g, prossh) = led_by(catalog::prossh_skyraider_of_kher());
    assert!(lead(&mut g, prossh));
    assert_eq!(tokens(&g, 0).len(), 6);
    destroy(&mut g, prossh);
    assert!(lead(&mut g, prossh));
    assert_eq!(tokens(&g, 0).len(), 14);
    // Countered, he still made them.
    destroy(&mut g, prossh);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromCommandZone { card_id: prossh, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None }).unwrap();
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(prossh)]);
    assert_eq!(tokens(&g, 0).len(), 24);
}

#[test]
fn a_resonator_copies_an_entry_trigger() {
    let mut g = pod(2);
    let res = ready(&mut g, 0, catalog::strionic_resonator());
    let elf = announce(&mut g, 0, catalog::elvish_visionary(), &[]);
    while !on_board(&g, elf) {
        g.resolve_top_of_stack().unwrap();
    }
    let held = cards(&g, 0);
    assert_eq!(g.stack.len(), 1);
    let trigger = g.top_ability_of(elf).unwrap();
    assert!(activate(&mut g, res, 0, &[perm(trigger)]));
    assert_eq!(cards(&g, 0), held + 2);
}

#[test]
fn a_storm_counts_what_came_before() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thousand_year_storm());
    let held = cards(&g, 0);
    for n in 1..=3 {
        cast(&mut g, catalog::reach_through_mists(), &[]);
        assert_eq!(cards(&g, 0), held + n * (n + 1) / 2, "copies aren't cast");
    }
}

#[test]
fn magecraft_hears_the_copies() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::storm_kiln_artist());
    ready(&mut g, 0, catalog::swarm_intelligence());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::reach_through_mists(), &[]);
    assert_eq!(named(&g, "Treasure"), 2);
    // Veyran doubles both.
    ready(&mut g, 0, catalog::veyran_voice_of_duality());
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::reach_through_mists(), &[]);
    // Swarm triggers twice (two copies), and the Artist hears three spells, twice each.
    assert_eq!(named(&g, "Treasure"), 2 + 6);
}

#[test]
fn an_engine_copies_a_permanent_spell() {
    let mut g = pod(2);
    let engine = ready(&mut g, 0, catalog::lithoform_engine());
    let bear = announce(&mut g, 0, catalog::elvish_visionary(), &[]);
    let held = cards(&g, 0);
    assert!(activate_by(&mut g, 0, engine, 2, &[perm(bear)]));
    drain_stack(&mut g);
    assert_eq!((named(&g, "Elvish Visionary"), tokens(&g, 0).len()), (2, 1));
    assert_eq!(cards(&g, 0), held + 2);
}

#[test]
fn an_arcanist_casts_a_copy_every_turn() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bolt])]);
    let elite = cast(&mut g, catalog::elite_arcanist(), &[]);
    assert!(exiled(&g, bolt), "{}", asked(&g));
    g.clear_sickness(elite);
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    assert!(activate_x(&mut g, elite, 0, &[], Some(1), None));
    assert_eq!(life(&g, 1), 17, "{}", asked(&g));
    assert!(exiled(&g, bolt));
}

#[test]
fn a_progress_tyrant_once_a_side() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::jin_gitaxias_progress_tyrant());
    let held = cards(&g, 0);
    cast(&mut g, catalog::reach_through_mists(), &[]);
    cast(&mut g, catalog::reach_through_mists(), &[]);
    assert_eq!(cards(&g, 0), held + 3);
    let theirs = cards(&g, 1);
    cast_by(&mut g, 1, catalog::reach_through_mists(), &[]);
    cast_by(&mut g, 1, catalog::reach_through_mists(), &[]);
    assert_eq!(cards(&g, 1), theirs + 1, "the first is countered");
    // An artifact spell's copy becomes a token (next turn).
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    cast(&mut g, catalog::sol_ring(), &[]);
    assert_eq!((named(&g, "Sol Ring"), tokens(&g, 0).len()), (2, 1));
}

#[test]
fn norin_runs_from_everything() {
    let mut g = pod(2);
    let norin = ready(&mut g, 0, catalog::norin_the_wary());
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[perm(norin)]);
    let _ = bolt;
    drain_stack(&mut g);
    assert!(exiled(&g, norin));
    end_step(&mut g, 0);
    assert!(on_board(&g, norin));
}

#[test]
fn zedruu_gives_and_receives() {
    let mut g = pod(2);
    let zed = ready(&mut g, 0, catalog::zedruu_the_greathearted());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, zed, 0, &[Target::Player(1), perm(ring)]) || activate(&mut g, zed, 0, &[perm(ring), Target::Player(1)]));
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 1);
    let held = cards(&g, 0);
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 0), cards(&g, 0)), (21, held + 1));
}

#[test]
fn a_bridge_from_below_and_a_token() {
    let mut g = pod(2);
    let bridge = bury(&mut g, 0, catalog::bridge_from_below());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!(tokens(&g, 0).len(), 1);
    let zombie = tokens(&g, 0)[0];
    destroy(&mut g, zombie);
    assert_eq!(tokens(&g, 0).len(), 0, "a token makes none");
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, theirs);
    assert!(exiled(&g, bridge));
}
