//! CR 800.4 — what a player who leaves the game takes along, read from the
//! whole catalog at once (`meta_sweep quit / parted / returned / willed /
//! thinned / vain`).

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::game::types::{GameAction, TurnStep};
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
