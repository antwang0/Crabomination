//! Comprehensive Rules subrules no test had named: designations, speed, stations, pairs and keyword actions (CR 701, 702).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

fn with(n: usize, mine: &[Card], theirs: &[Card]) -> GameState {
    let mut g = pod(n);
    for c in mine {
        ready(&mut g, 0, c());
    }
    for c in theirs {
        ready(&mut g, 1, c());
    }
    g
}

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// CR 702.179d — a rise in speed is a trigger: it waits on the stack, once a turn, and a Disallow counters it.
#[test]
fn cr_702_179d_speed_is_a_trigger() {
    let mut g = with(2, &[], &[]);
    enters(&mut g, 0, catalog::glitch_ghost_surveyor());
    assert_eq!(g.players[0].speed, 1);
    announce(&mut g, 0, catalog::lightning_bolt(), &[face(1)]);
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!((life(&g, 1), g.players[0].speed, g.stack.len()), (17, 1, 1));
    let mut countered = g.clone();
    drain_stack(&mut g);
    assert_eq!(g.players[0].speed, 2);
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    assert_eq!(g.players[0].speed, 2);
    // Countered, it has still triggered this turn.
    countered.stack.pop();
    cast(&mut countered, catalog::lightning_bolt(), &[face(1)]);
    assert_eq!(countered.players[0].speed, 1);
}

/// CR 701.60b — suspected is no copiable value: a copy of a suspect isn't one, nor is the card once it left.
#[test]
fn cr_701_60b_a_copy_of_a_suspect() {
    let mut g = pod(2);
    let rat = enters(&mut g, 0, catalog::repeat_offender());
    g.clear_sickness(rat);
    assert!(activate(&mut g, rat, 0, &[]));
    assert!(has(&g, rat, Keyword::Menace));
    let twin = cast_copy(&mut g, catalog::clone_card(), rat);
    settle(&mut g);
    assert!(!has(&g, twin, Keyword::Menace));
    cast(&mut g, catalog::cloudshift(), &[perm(rat)]);
    assert!(!has(&g, rat, Keyword::Menace));
}

/// CR 701.36b — nothing to populate, nothing made.
#[test]
fn cr_701_36b_a_populate_of_nothing() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    let one = Effect::Populate { who: PlayerRef::You };
    resolve(&mut g, &one, CardId(0), 0);
    assert!(tokens(&g, 0).is_empty());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    resolve(&mut g, &one, CardId(0), 0);
    assert_eq!(tokens(&g, 0).len(), 3);
}

/// CR 702.95d — a creature is paired with one other: a second soulbonder finds it taken.
#[test]
fn cr_702_95d_one_to_a_pair() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(bear))]);
    let first = enters(&mut g, 0, catalog::wingcrafter());
    assert!(flying(&g, bear) && flying(&g, first), "{}", asked(&g));
    script(&mut g, [yes(), DecisionAnswer::Target(perm(bear))]);
    let second = enters(&mut g, 0, catalog::wingcrafter());
    assert!(!flying(&g, second), "nobody is left for it");
    destroy(&mut g, first);
    assert!(!flying(&g, bear));
}

/// CR 701.40e — several cards manifested are manifested one at a time: each is heard, and the second under what the first brought.
#[test]
fn cr_701_40e_two_manifested() {
    let mut g = with(2, &[catalog::soul_warden], &[]);
    let was = life(&g, 0);
    resolve(&mut g, &Effect::Manifest { who: PlayerRef::You, amount: Value::Const(2) }, CardId(0), 0);
    assert_eq!(life(&g, 0) - was, 2);
}

/// CR 122.1c-d, 701.8 — a shield counter stops a destruction and a damage event, one each, and no sacrifice.
#[test]
fn cr_122_1c_a_shield_for_each() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, bear, CounterType::Shield, 2);
    cast(&mut g, catalog::murder(), &[perm(bear)]);
    assert_eq!(count(&g, bear, CounterType::Shield), 1);
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    settle(&mut g);
    assert_eq!((on_board(&g, bear), count(&g, bear, CounterType::Shield)), (true, 0));
    put(&mut g, bear, CounterType::Shield, 1);
    resolve(&mut g, &Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: crabomination::card::SelectionRequirement::Creature }, CardId(0), 0);
    assert!(!on_board(&g, bear));
}

/// CR 701.63b — endure 0 is nothing: no counter, no Spirit.
#[test]
fn cr_701_63b_nothing_endured() {
    for n in [0, 2] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        resolve(&mut g, &Effect::Endure { target: Selector::This, n: Value::Const(n) }, bear, 0);
        assert_eq!(tokens(&g, 0).is_empty() && count(&g, bear, PLUS) == 0, n == 0);
    }
}

/// CR 702.140d — a creature merging twice has mutated twice: each trigger in the pile is heard each time.
#[test]
fn cr_702_140d_two_mutations() {
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::craw_wurm());
    let stack = |g: &mut GameState, def| {
        let id = hand(g, 0, def);
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastMutate { card_id: id, target: beast, on_top: true, x_value: None }).unwrap();
        drain_stack(g);
        settle(g);
    };
    let was = cards(&g, 0);
    stack(&mut g, catalog::sea_dasher_octopus());
    stack(&mut g, catalog::cavern_whisperer());
    assert_eq!((name(&g, beast), g.battlefield.iter().filter(|c| c.controller == 0).count()), ("Cavern Whisperer", 1));
    assert_eq!(cards(&g, 0), was);
}

/// CR 702.184a, c — a station is manned by power, or by toughness under a Tapestry Warden where that is more.
#[test]
fn cr_702_184c_a_station_manned_by_toughness() {
    for (warden, want) in [(false, 0), (true, 8)] {
        let mut g = with(2, &[catalog::the_eternity_elevator], &[]);
        if warden {
            let w = ready(&mut g, 0, catalog::tapestry_warden());
            g.battlefield_find_mut(w).unwrap().tapped = true;
        }
        let ship = of_name(&g, "The Eternity Elevator")[0];
        ready(&mut g, 0, catalog::wall_of_stone());
        let index = g.battlefield_find(ship).unwrap().definition.activated_abilities.iter().position(|a| a.tap_other_filter.is_some()).unwrap();
        assert!(activate(&mut g, ship, index, &[]));
        assert_eq!(count(&g, ship, CounterType::Charge), want, "Warden: {warden}");
    }
}
