//! INCOMPLETE_CARDS' open rows of the readings, closed: payments a player keeps in hand, and what an effect named as it resolved.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::game::GameState;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::server::bot::{Bot, HeuristicBot};

use super::judge_kit::*;

/// `seat` pays what it is offered, if anything.
fn pays(g: &mut GameState, seat: usize) -> bool {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let way = g.compute_hand_affordances(seat).play_ways.into_iter().find(|w| matches!(w.action, GameAction::PayNow { .. }));
    way.is_some_and(|w| g.perform_action(w.action).is_ok())
}

/// "…unless they pay {2} before that step": in any window up to it, and not in it. Once paid it is over.
#[test]
fn an_asps_venom_is_paid_off_beforehand() {
    for (asp, life_lost) in [(catalog::glass_asp(), 2), (catalog::nafs_asp(), 1)] {
        let mut g = pod(2);
        let asp = ready(&mut g, 0, asp);
        fight_out(&mut g, &[(asp, 1)], &[]);
        let after = life(&g, 1);
        let mut paid = g.clone();
        assert!(!pays(&mut paid.clone(), 0), "the victim's to pay");
        assert!(pays(&mut paid, 1));
        assert!(!pays(&mut paid, 1), "once");
        for (g, lost) in [(&mut g, life_lost), (&mut paid, 0)] {
            until(g, 1, TurnStep::PreCombatMain);
            assert_eq!(after - life(g, 1), lost);
        }
    }
}

#[test]
fn a_cobras_second_counter() {
    let mut g = pod(2);
    let cobra = ready(&mut g, 0, catalog::sabertooth_cobra());
    fight_out(&mut g, &[(cobra, 1)], &[]);
    assert_eq!(g.players[1].poison_counters, 1);
    let mut paid = g.clone();
    assert!(pays(&mut paid, 1));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut paid, 1, TurnStep::PreCombatMain);
    assert_eq!((g.players[1].poison_counters, paid.players[1].poison_counters), (2, 1));
}

/// The fire comes back in the *caster's* upkeep, so its victim has a whole turn to find {U}.
#[test]
fn a_fire_quenched_on_your_own_turn() {
    let mut g = pod(2);
    cast(&mut g, catalog::quenchable_fire(), &[Target::Player(1)]);
    let after = life(&g, 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    let mut paid = g.clone();
    assert!(pays(&mut paid, 1));
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut paid, 0, TurnStep::PreCombatMain);
    assert_eq!((after - life(&g, 1), after - life(&paid, 1)), (3, 0));
}

/// "Until end of turn, you may pay {1} any time": as often as there is mana, and never tomorrow.
#[test]
fn a_guardian_angel_on_call() {
    let mut g = pod(2);
    let card = hand(&mut g, 0, catalog::guardian_angel());
    assert!(cast_x(&mut g, card, &[Target::Player(0)], Some(1), None));
    assert!(pays(&mut g, 0) && pays(&mut g, 0));
    assert!(!pays(&mut g, 1));
    let had = life(&g, 0);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), had, "one shield from the spell and two bought");
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!pays(&mut g, 0));
}

/// A bot with idle mana pays before the step comes.
#[test]
fn a_bot_pays_off_an_asp() {
    let mut g = pod(2);
    let asp = ready(&mut g, 0, catalog::glass_asp());
    fight_out(&mut g, &[(asp, 1)], &[]);
    for _ in 0..2 {
        ready(&mut g, 1, catalog::island());
    }
    until(&mut g, 0, TurnStep::End);
    g.priority.player_with_priority = 1;
    let act = HeuristicBot::new().next_action(&g, 1);
    assert!(matches!(act, Some(GameAction::PayNow { .. })), "{act:?}");
}

/// "After that turn, that player takes an extra turn": at a table of three, seat 1 still goes first.
#[test]
fn a_promised_end_waits_for_that_players_turn() {
    let mut g = pod(3);
    announce(&mut g, 0, catalog::emrakul_the_promised_end(), &[]);
    let aimed = g.stack.iter().find_map(|s| match s {
        crabomination::game::StackItem::Trigger { target: Some(Target::Player(p)), .. } => Some(*p),
        _ => None,
    });
    let victim = aimed.expect("an opponent");
    crabomination::game::drain_stack(&mut g);
    let mut turns = Vec::new();
    for _ in 0..4 {
        let now = g.turn_number;
        while g.turn_number == now {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        turns.push((g.active_player_idx, g.acting_seat_for(g.active_player_idx)));
    }
    let expected = if victim == 1 { [(1, 0), (1, 1), (2, 2), (0, 0)] } else { [(1, 1), (2, 0), (2, 2), (0, 0)] };
    assert_eq!(turns, expected);
}

/// CR 611.2c — Hellish Rebuke gives the ability to what is there as it resolves.
#[test]
fn a_rebuke_for_those_present() {
    let mut g = pod(2);
    let early = ready(&mut g, 1, catalog::prodigal_sorcerer());
    cast(&mut g, catalog::hellish_rebuke(), &[]);
    let late = ready(&mut g, 1, catalog::prodigal_sorcerer());
    let ping = |g: &mut GameState, id: CardId| {
        assert!(activate_by(g, 1, id, 0, &[Target::Player(0)]));
        crabomination::game::drain_stack(g);
        settle(g);
    };
    ping(&mut g, late);
    ping(&mut g, early);
    assert!(on_board(&g, late) && !on_board(&g, early));
}

/// A person who must discard the whole hand isn't asked which cards.
#[test]
fn a_whole_hand_is_no_question() {
    let mut g = pod(2);
    g.players[1].wants_ui = true;
    g.players[1].manual_mana = true;
    hand(&mut g, 1, catalog::forest());
    let kept = hand(&mut g, 1, catalog::forest());
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert!(g.pending_decision.is_none() && cards(&g, 1) == 0 && in_graveyard(&g, 1, kept));
}

/// "You may pay {X}. When you do …": {0} is an amount, and an Ancestral Vision is a card of mana value 0.
#[test]
fn a_forager_pays_nothing() {
    let mut g = pod(2);
    let vision = bury(&mut g, 0, catalog::ancestral_vision());
    let held = cards(&g, 0);
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::halo_forager());
    assert_eq!((cards(&g, 0) - held, exiled(&g, vision)), (3, true), "{}", asked(&g));
}
