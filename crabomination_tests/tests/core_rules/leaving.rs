//! CR 800.4 — what a player who leaves the game takes along, read from the
//! whole catalog at once (`meta_sweep quit / parted / returned / willed /
//! thinned / vain`).

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;

/// `owner`'s permanent under seat 0's control.
fn borrowed(g: &mut GameState, owner: usize, def: crabomination::card::CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(0, def);
    g.battlefield_find_mut(id).unwrap().owner = owner;
    id
}

fn main_phase(g: &mut GameState, seat: usize) {
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
}

/// CR 800.4a / 113.7a — the owner of an Equipment leaves with its trigger on
/// the stack: the trigger is its controller's, and "equipped creature" is the
/// one it was last attached to.
#[test]
fn cr_113_7a_a_trigger_outlives_the_owner_of_its_source() {
    let mut g = multi_player_game(4);
    main_phase(&mut g, 0);
    let blade = borrowed(&mut g, 2, catalog::blade_of_the_bloodchief());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(blade).unwrap().attached_to = Some(bear);
    let victim = g.add_card_to_battlefield(1, catalog::craw_wurm());
    let mut events = Vec::new();
    g.destroy_permanent(victim, false, &mut events);
    g.dispatch_triggers_for_events(&events);
    g.check_state_based_actions();
    assert_eq!(g.stack.len(), 1, "the Blade's trigger waits");

    g.concede(2);
    assert!(g.battlefield_find(blade).is_none(), "the Blade left with its owner");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// CR 608.2h — "its power" is the power it left with, counters and all.
#[test]
fn cr_608_2h_a_source_gone_with_its_owner_keeps_its_last_power() {
    let mut g = multi_player_game(4);
    let jenova = borrowed(&mut g, 2, catalog::jenova_ancient_calamity());
    g.battlefield_find_mut(jenova).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    for _ in 0..8 {
        if g.step == TurnStep::BeginCombat { break; }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1, "the beginning-of-combat trigger waits");

    g.concede(2);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 4);
}

/// CR 800.4a / 603.10a — permanents that leave with their owner left the
/// battlefield: void, and "a permanent you controlled left this turn" for the
/// seat that held one.
#[test]
fn cr_800_4a_what_leaves_with_its_owner_left_the_battlefield() {
    let mut g = multi_player_game(4);
    main_phase(&mut g, 0);
    borrowed(&mut g, 2, catalog::grizzly_bears());
    assert!(!g.nonland_permanent_left_bf_this_turn);
    g.concede(2);
    assert!(g.nonland_permanent_left_bf_this_turn, "void");
    assert!(g.players[0].permanent_left_battlefield_this_turn, "revolt, for its controller");
    assert_eq!(g.players[0].creatures_left_battlefield_count, 1);
    assert!(!g.players[1].permanent_left_battlefield_this_turn);
}

/// CR 603.6c — "whenever this becomes unattached, sacrifice that permanent" is
/// its controller's, though the Equipment is another player's who left.
#[test]
fn cr_603_6c_equipment_that_leaves_with_its_owner_becomes_unattached() {
    let mut g = multi_player_game(4);
    main_phase(&mut g, 0);
    let graft = borrowed(&mut g, 2, catalog::stitchers_graft());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(graft).unwrap().attached_to = Some(bear);
    g.concede(2);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "sacrificed");
}

/// CR 610.3 — an Oubliette that leaves with its owner gives the creature back,
/// tapped as it says.
#[test]
fn cr_610_3_an_oubliette_gone_with_its_owner_phases_its_prisoner_in_tapped() {
    let mut g = multi_player_game(4);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let oubliette = g.add_card_to_hand(0, catalog::oubliette());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: oubliette, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "phased out");
    g.concede(0);
    assert!(g.battlefield_find(bear).is_some_and(|c| c.tapped));
}

/// CR 109.2 — "target creature" is a permanent, though the spell would move it:
/// a creature card in a graveyard is no target, picked or named.
#[test]
fn cr_109_2_exile_target_creature_never_takes_a_graveyard_card() {
    for (def, mana) in [
        (catalog::final_death(), 5),
        (catalog::cruel_revival(), 5),
        (catalog::revoke_existence(), 2),
        (catalog::inevitable_defeat(), 4),
    ] {
        let mut g = multi_player_game(3);
        let dead = g.add_card_to_graveyard(1, if def.name == "Revoke Existence" { catalog::sol_ring() } else { catalog::grizzly_bears() });
        let spell = g.add_card_to_hand(0, def.clone());
        main_phase(&mut g, 0);
        for c in crabomination::mana::Color::ALL { g.players[0].mana_pool.add(c, mana); }
        assert_eq!(g.auto_targets_for_effect_all_slots(&def.effect, 0, None).0, None, "{}", def.name);
        let cast = GameAction::CastSpell {
            card_id: spell, target: Some(Target::Permanent(dead)), additional_targets: vec![], mode: None, x_value: None,
        };
        assert!(g.perform_action(cast).is_err(), "{} at a graveyard card", def.name);
    }
}

/// ... and a "card" stays one: regrowth and graveyard hate still reach theirs.
#[test]
fn cr_109_2_a_target_card_is_still_found_in_a_graveyard() {
    for def in [catalog::disentomb(), catalog::cremate()] {
        let mut g = multi_player_game(3);
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
        assert_eq!(g.auto_targets_for_effect_all_slots(&def.effect, 0, None).0, Some(Target::Permanent(dead)), "{}", def.name);
    }
}

/// CR 115.1 — "target permanent" is no player, though the effect would shrug
/// at one (`meta_sweep agree`: what is offered is what is taken).
#[test]
fn cr_115_1_target_permanent_is_not_a_player() {
    for def in [catalog::rescue(), catalog::rescind(), catalog::temporal_spring()] {
        let mut g = multi_player_game(3);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let spell = g.add_card_to_hand(0, def.clone());
        main_phase(&mut g, 0);
        for c in crabomination::mana::Color::ALL { g.players[0].mana_pool.add(c, 3); }
        let at = |t| GameAction::CastSpell { card_id: spell, target: Some(t), additional_targets: vec![], mode: None, x_value: None };
        assert!(g.perform_action(at(Target::Player(0))).is_err(), "{} at a player", def.name);
        g.perform_action(at(Target::Permanent(bear))).unwrap_or_else(|e| panic!("{}: {e:?}", def.name));
    }
}

/// CR 109.2 — nor is the "any target" of a wrapped effect a creature card in a
/// graveyard (Words of War's next draw).
#[test]
fn cr_109_2_a_wrapped_any_target_is_on_the_battlefield() {
    let mut g = multi_player_game(3);
    let words = g.add_card_to_battlefield(0, catalog::words_of_war());
    let dead = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    let at = |t| GameAction::ActivateAbility { card_id: words, ability_index: 0, target: Some(t), additional_targets: vec![], x_value: None, mode: None };
    assert!(g.perform_action(at(Target::Permanent(dead))).is_err());
    g.perform_action(at(Target::Player(1))).expect("a player is any target");
}
