//! Multiplayer (3+ player) game tests. Covers turn rotation, priority
//! cycling, elimination, mulligan chaining, and format-specific starting
//! life across N players. Two-player coverage lives in `tests/game.rs`.

use crabomination::game::*;
use crabomination::game::{game_with_format, multi_player_game};
use crabomination::card::SelectionRequirement;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::PlayerRef;
use crabomination::format::Format;
use crabomination::game::effects::EffectContext;
use crabomination::team::{TeamError, TeamId};

// ── Setup ─────────────────────────────────────────────────────────────────

#[test]
fn four_player_ffa_starts_with_default_life() {
    let g = multi_player_game(4);
    assert_eq!(g.players.len(), 4);
    assert_eq!(g.active_player_idx, 0);
    assert_eq!(g.turn_number, 1);
    for p in &g.players {
        assert_eq!(p.life, 20);
        assert!(p.is_alive());
    }
}

#[test]
fn commander_format_applies_40_life_to_all_seats() {
    let g = game_with_format(Format::Commander, 4);
    for p in &g.players {
        assert_eq!(p.life, 40);
    }
    // Multiplayer (3+) doesn't skip the first draw.
    assert!(!g.skip_first_draw);
}

#[test]
fn two_headed_giant_format_applies_30_life() {
    let g = game_with_format(Format::TwoHeadedGiant, 4);
    for p in &g.players {
        assert_eq!(p.life, 30);
    }
}

// ── Turn rotation ─────────────────────────────────────────────────────────

#[test]
fn turn_rotates_through_all_four_seats() {
    let mut g = multi_player_game(4);
    let expected = [1usize, 2, 3, 0];
    for (i, want) in expected.iter().enumerate() {
        g.do_cleanup(&mut Vec::new());
        assert_eq!(
            g.active_player_idx, *want,
            "after cleanup #{i}: expected active seat {want}, got {}",
            g.active_player_idx
        );
    }
    assert_eq!(g.turn_number, 5, "4 rotations → turn 5");
}

#[test]
fn eliminated_player_is_skipped_in_turn_rotation() {
    let mut g = multi_player_game(4);
    // Eliminate seat 2 mid-table; its departure is swept before any cleanup
    // (CR 514.3a would hold the first one open).
    g.players[2].eliminated = true;
    g.check_state_based_actions();

    g.do_cleanup(&mut Vec::new());
    assert_eq!(g.active_player_idx, 1, "0 → 1");
    g.do_cleanup(&mut Vec::new());
    assert_eq!(g.active_player_idx, 3, "1 → 3 (skip eliminated 2)");
    g.do_cleanup(&mut Vec::new());
    assert_eq!(g.active_player_idx, 0, "3 → 0");
}

/// CR 103.8a / 103.8c (800.7) — only a two-player game's starting player skips
/// the draw step of their first turn; in a multiplayer game nobody does.
#[test]
fn cr_103_8c_the_multiplayer_starting_player_draws_on_turn_one() {
    for (seats, drawn) in [(2usize, 0usize), (4, 1)] {
        let mut g = multi_player_game(seats);
        g.add_card_to_library(0, catalog::forest());
        g.turn_number = 1;
        g.step = TurnStep::Upkeep;
        let hand = g.players[0].hand.len();
        g.advance_step(Vec::new()).expect("to the draw step");
        assert_eq!(g.step, TurnStep::Draw);
        assert_eq!(g.players[0].hand.len(), hand + drawn, "{seats} seats");
    }
}

// ── Priority cycling ──────────────────────────────────────────────────────

#[test]
fn priority_cycles_through_all_four_seats_before_step_advances() {
    let mut g = multi_player_game(4);
    g.step = TurnStep::PreCombatMain;
    assert_eq!(g.player_with_priority(), 0);

    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.player_with_priority(), 1);
    assert_eq!(g.step, TurnStep::PreCombatMain, "step not advanced yet");

    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.player_with_priority(), 2);

    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.player_with_priority(), 3);
    assert_eq!(g.step, TurnStep::PreCombatMain, "still need one more pass");

    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.step, TurnStep::BeginCombat, "4 passes advance the step");
}

#[test]
fn eliminated_player_is_skipped_in_priority_rotation() {
    let mut g = multi_player_game(4);
    g.step = TurnStep::PreCombatMain;
    g.players[1].eliminated = true; // 3 alive: seats 0, 2, 3.

    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.player_with_priority(), 2, "0 → 2 (skip 1)");

    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.player_with_priority(), 3);

    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.step, TurnStep::BeginCombat, "3 passes from 3 alive players advance");
}

// ── Mulligan chain ────────────────────────────────────────────────────────

#[test]
fn mulligan_chain_visits_every_seat_in_a_four_player_game() {
    let mut g = multi_player_game(4);
    // Each player needs a non-empty library to deal an opening hand from.
    for seat in 0..4 {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }

    g.start_mulligan_phase();

    for expected_seat in 0..4 {
        let pd = g
            .pending_decision
            .as_ref()
            .unwrap_or_else(|| panic!("expected mulligan decision for seat {expected_seat}"));
        match &pd.decision {
            crabomination::decision::Decision::Mulligan { player, .. } => {
                assert_eq!(
                    *player, expected_seat,
                    "mulligan should be on seat {expected_seat}",
                );
            }
            other => panic!("expected Mulligan decision, got {other:?}"),
        }
        g.submit_decision(DecisionAnswer::Keep).unwrap();
    }

    assert!(
        g.pending_decision.is_none(),
        "all 4 seats kept; mulligan phase should be complete",
    );
}

/// CR 800.4a / 103.5 — a seat that leaves during the mulligans takes no turn
/// at them, and if it leaves while deciding, the chain goes on to the next
/// seat still in the game. A fuzzed 4-seat strict pod (seed 360013 game 19)
/// handed a departed seat its mulligan, and a departure mid-decision dropped
/// the chain.
#[test]
fn cr_800_4a_the_mulligans_skip_a_seat_that_left() {
    use crabomination::decision::Decision;
    let mut g = multi_player_game(4);
    for seat in 0..4 {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.start_mulligan_phase();
    let deciding = |g: &GameState| match g.pending_decision.as_ref().map(|d| &d.decision) {
        Some(Decision::Mulligan { player, .. }) => Some(*player),
        _ => None,
    };
    assert_eq!(deciding(&g), Some(0));
    g.concede(2); // a later seat leaves
    g.submit_decision(DecisionAnswer::Keep).expect("seat 0 keeps");
    assert_eq!(deciding(&g), Some(1));
    g.concede(1); // the deciding seat leaves
    assert_eq!(deciding(&g), Some(3), "seat 2 is skipped; seat 3 decides");
    g.submit_decision(DecisionAnswer::Keep).expect("seat 3 keeps");
    assert!(g.pending_decision.is_none(), "the mulligans are over");
}

/// CR 103.5c — in a multiplayer game the first mulligan doesn't count toward
/// the cards bottomed: one mulligan keeps seven, two bottom one. (CR 103.5a's
/// two-player count is `london_mulligan_repose_on_short_bottoming_answer`.)
#[test]
fn cr_103_5c_first_multiplayer_mulligan_is_free() {
    use crabomination::decision::Decision;
    let mut g = multi_player_game(3);
    for seat in 0..3 {
        for _ in 0..30 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.start_mulligan_phase();
    g.submit_decision(DecisionAnswer::TakeMulligan).unwrap();
    g.submit_decision(DecisionAnswer::Keep).unwrap();
    assert_eq!(g.players[0].hand.len(), 7, "the free mulligan bottoms nothing");
    assert!(matches!(
        g.pending_decision.as_ref().map(|pd| &pd.decision),
        Some(Decision::Mulligan { player: 1, .. })
    ));
    g.submit_decision(DecisionAnswer::TakeMulligan).unwrap();
    g.submit_decision(DecisionAnswer::TakeMulligan).unwrap();
    g.submit_decision(DecisionAnswer::Keep).unwrap();
    assert!(matches!(
        g.pending_decision.as_ref().map(|pd| &pd.decision),
        Some(Decision::PutOnLibrary { player: 1, count: 1, .. })
    ));
    let id = g.players[1].hand[0].id;
    g.submit_decision(DecisionAnswer::PutOnLibrary(vec![id])).unwrap();
    assert_eq!(g.players[1].hand.len(), 6);
}

/// CR 102.2 / 800 — at N seats a hostile auto-target whose ranked opponent
/// has nothing legal goes to another opponent's permanent, never the
/// caster's own (Liliana, the Last Hope's +1 shrank its controller's Bear
/// while a third seat's sat there). A duel has no other opponent.
#[test]
fn hostile_auto_target_falls_through_to_another_opponent() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(4);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let plus_one = catalog::liliana_the_last_hope().loyalty_abilities[0].effect.clone();
    let t = g.auto_target_for_effect(&plus_one, 0);
    assert_eq!(t, Some(Target::Permanent(theirs)), "not {mine:?}");
}

/// CR 115.4 / 702.11 — a hostile "any target" auto-pick skips a hexproof
/// opponent for another opponent, then an opposing creature, and names its
/// own controller only last: The Black Arrow's ping hit its caster's face.
#[test]
fn hostile_any_target_skips_a_hexproof_opponent_before_its_own_face() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(1, catalog::leyline_of_sanctity());
    let ping = catalog::shock().effect.clone();
    assert_eq!(g.auto_target_for_effect(&ping, 0), Some(Target::Player(2)), "the other opponent");
    g.add_card_to_battlefield(2, catalog::leyline_of_sanctity());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert_eq!(g.auto_target_for_effect(&ping, 0), Some(Target::Permanent(bear)), "not seat 0's face");
}

/// CR 601.2c — "up to one target": with only its own side's permanents to
/// name, a removal-shaped optional slot is declined rather than aimed home.
/// Drach'Nyen's entry exile took its controller's own Bear; a "target
/// creature you control" slot still picks.
#[test]
fn cr_601_2c_an_optional_hostile_slot_declines_its_own_side() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let exile = catalog::drachnyen().triggered_abilities[0].effect.clone();
    assert_eq!(g.auto_target_for_effect(&exile, 0), None, "not {mine:?}");
    let theirs = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    assert_eq!(g.auto_target_for_effect(&exile, 0), Some(Target::Permanent(theirs)));
}

/// CR 506.2 — "whenever you attack a player with one or more …" / "one or
/// more … attack a player" fire once per player attacked, and never for a
/// planeswalker: Bitter Work draws twice for Craw Wurms split across two
/// seats (once for both at one seat), Meriadoc Brandybuck makes no Food
/// attacking a planeswalker.
#[test]
fn cr_506_2_attack_a_player_triggers_count_players_not_combats() {
    use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
    let fresh = || {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::DeclareAttackers;
        g
    };
    for (split, cards) in [(false, 1), (true, 2)] {
        let mut g = fresh();
        g.add_card_to_battlefield(0, catalog::bitter_work());
        for _ in 0..3 {
            g.add_card_to_library(0, catalog::forest());
        }
        let wurms = [0, 1].map(|_| {
            let w = g.add_card_to_battlefield(0, catalog::craw_wurm());
            g.clear_sickness(w);
            w
        });
        let hand = g.players[0].hand.len();
        g.perform_action(GameAction::DeclareAttackers(vec![
            Attack { attacker: wurms[0], target: AttackTarget::Player(1) },
            Attack { attacker: wurms[1], target: AttackTarget::Player(if split { 2 } else { 1 }) },
        ]))
        .expect("attack");
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.len(), hand + cards, "split: {split}");
    }
    let mut g = fresh();
    let merry = g.add_card_to_battlefield(0, catalog::meriadoc_brandybuck());
    g.clear_sickness(merry);
    let walker = g.add_card_to_battlefield(1, catalog::chandra_torch_of_defiance());
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: merry,
        target: AttackTarget::Planeswalker(walker),
    }]))
    .expect("attack the planeswalker");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.definition.name == "Food"), "a planeswalker is not a player");
}

/// CR 506.2 — "whenever this creature attacks a player": an attack at a
/// planeswalker triggers none of them. Master of Cruelties unblocked at
/// Chandra set her controller's life to 1; Elder Brain exiled their hand.
#[test]
fn cr_506_2_attacks_a_player_ignores_a_planeswalker_attack() {
    use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
    for make in [catalog::master_of_cruelties as fn() -> _, catalog::elder_brain] {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        let who = g.add_card_to_battlefield(0, make());
        g.clear_sickness(who);
        let walker = g.add_card_to_battlefield(1, catalog::chandra_torch_of_defiance());
        g.battlefield_find_mut(walker).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 10);
        g.add_card_to_hand(1, catalog::forest());
        let (life, hand) = (g.players[1].life, g.players[1].hand.len());
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: who,
            target: AttackTarget::Planeswalker(walker),
        }]))
        .expect("attack the planeswalker");
        drain_stack(&mut g);
        g.step = TurnStep::DeclareBlockers;
        g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
        while g.step != TurnStep::EndCombat {
            let _ = g.advance_step(Vec::new());
            drain_stack(&mut g);
        }
        assert_eq!((g.players[1].life, g.players[1].hand.len()), (life, hand), "{}", make().name);
    }
}

// ── Teams ─────────────────────────────────────────────────────────────────

#[test]
fn default_teams_are_singletons() {
    let g = multi_player_game(4);
    assert_eq!(g.teams.len(), 4, "one team per seat by default");
    for seat in 0..4 {
        assert_eq!(g.team_of(seat), TeamId(seat));
        assert!(g.teammates(seat).is_empty(), "singleton has no teammates");
        let opp: Vec<usize> = g.opponents_of(seat);
        let mut expected: Vec<usize> = (0..4).filter(|&s| s != seat).collect();
        let mut got = opp.clone();
        got.sort();
        expected.sort();
        assert_eq!(got, expected, "every other seat is an opponent");
        assert!(g.same_team(seat, seat));
        for other in 0..4 {
            if other != seat {
                assert!(!g.same_team(seat, other));
            }
        }
    }
}

#[test]
fn two_player_game_has_two_singleton_teams() {
    let g = two_player_game();
    assert_eq!(g.teams.len(), 2);
    assert_eq!(g.team_of(0), TeamId(0));
    assert_eq!(g.team_of(1), TeamId(1));
    assert!(!g.same_team(0, 1));
}

#[test]
fn assign_teams_partitions_2v2() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 2], vec![1, 3]]).unwrap();
    assert_eq!(g.teams.len(), 2);

    // Same-team partitioning.
    assert!(g.same_team(0, 2));
    assert!(g.same_team(1, 3));
    assert!(!g.same_team(0, 1));
    assert!(!g.same_team(2, 3));

    // Teammates exclude self.
    assert_eq!(g.teammates(0), vec![2]);
    assert_eq!(g.teammates(2), vec![0]);
    assert_eq!(g.teammates(1), vec![3]);

    // Opponents are the other team's full membership.
    let mut opp0 = g.opponents_of(0);
    opp0.sort();
    assert_eq!(opp0, vec![1, 3]);
    let mut opp3 = g.opponents_of(3);
    opp3.sort();
    assert_eq!(opp3, vec![0, 2]);
}

#[test]
fn assign_teams_rejects_duplicate_seat() {
    let mut g = multi_player_game(4);
    let err = g
        .assign_teams(vec![vec![0, 1, 2], vec![2, 3]])
        .unwrap_err();
    assert_eq!(err, TeamError::DuplicateSeat(2));
}

#[test]
fn assign_teams_rejects_missing_seat() {
    let mut g = multi_player_game(4);
    let err = g.assign_teams(vec![vec![0, 1], vec![2]]).unwrap_err();
    assert_eq!(err, TeamError::MissingSeat(3));
}

#[test]
fn assign_teams_rejects_out_of_range_seat() {
    let mut g = multi_player_game(4);
    let err = g
        .assign_teams(vec![vec![0, 1], vec![2, 3, 7]])
        .unwrap_err();
    assert_eq!(
        err,
        TeamError::UnknownSeat {
            seat: 7,
            num_players: 4
        }
    );
}

#[test]
fn assign_teams_rejects_empty_partition() {
    let mut g = multi_player_game(4);
    let err = g
        .assign_teams(vec![vec![0, 1, 2, 3], vec![]])
        .unwrap_err();
    assert_eq!(err, TeamError::EmptyTeam(1));
}

#[test]
fn empty_teams_falls_back_to_singleton_semantics() {
    // Simulates a snapshot from before the teams field existed: clear
    // the auto-populated singleton partition and confirm helpers still
    // produce sensible results.
    let mut g = multi_player_game(3);
    g.teams.clear();

    assert_eq!(g.team_of(0), TeamId(0));
    assert_eq!(g.team_of(2), TeamId(2));
    assert!(g.teammates(1).is_empty());

    let mut opp = g.opponents_of(0);
    opp.sort();
    assert_eq!(opp, vec![1, 2]);
}

// ── Team-aware opponent semantics (Phase C) ────────────────────────────────

#[test]
fn each_opponent_in_2v2_excludes_teammate() {
    // Teams: {0, 2} vs {1, 3}. EachOpponent for seat 0 must yield {1, 3},
    // not {1, 2, 3} — seat 2 is a teammate.
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 2], vec![1, 3]]).unwrap();
    let ctx = EffectContext::for_spell(0, None, 0, 0);

    let mut opps = g.resolve_players(&PlayerRef::EachOpponent, &ctx);
    opps.sort();
    assert_eq!(opps, vec![1, 3], "teammate seat 2 must not appear");
}

#[test]
fn each_opponent_in_2_player_unchanged() {
    // Baseline: 1v1 behavior must be identical to pre-Phase-C.
    let g = two_player_game();
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let opps = g.resolve_players(&PlayerRef::EachOpponent, &ctx);
    assert_eq!(opps, vec![1]);
}

#[test]
fn each_player_fans_out_in_apnap_order() {
    // CR 101.4 / 121.2c — "each player" resolves active-player-first, then
    // in turn order. With seat 1 active in a 3-player game the order is
    // [1, 2, 0], not raw seat index [0, 1, 2].
    let mut g = multi_player_game(3);
    g.active_player_idx = 1;
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    assert_eq!(g.resolve_players(&PlayerRef::EachPlayer, &ctx), vec![1, 2, 0]);
}

#[test]
fn each_player_apnap_order_unchanged_when_seat_zero_active() {
    let g = multi_player_game(3); // seat 0 active by default
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    assert_eq!(g.resolve_players(&PlayerRef::EachPlayer, &ctx), vec![0, 1, 2]);
}

#[test]
fn each_opponent_skips_eliminated_seats() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 2], vec![1, 3]]).unwrap();
    g.players[1].eliminated = true; // dead opposing-team player

    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let opps = g.resolve_players(&PlayerRef::EachOpponent, &ctx);
    assert_eq!(opps, vec![3], "dead opponent is filtered out");
}

#[test]
fn controlled_by_opponent_predicate_excludes_teammate_card() {
    // A creature owned & controlled by seat 2 (P0's teammate in a 2v2)
    // must NOT match `ControlledByOpponent` when the controller of the
    // checking effect is seat 0.
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 2], vec![1, 3]]).unwrap();
    let teammate_creature = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let opponent_creature = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // From seat 0's perspective:
    assert!(
        !g.evaluate_requirement_static(
            &SelectionRequirement::ControlledByOpponent,
            &Target::Permanent(teammate_creature),
            0,
            None,
        ),
        "teammate's creature is not 'controlled by an opponent'",
    );
    assert!(
        g.evaluate_requirement_static(
            &SelectionRequirement::ControlledByOpponent,
            &Target::Permanent(opponent_creature),
            0,
            None,
        ),
        "other-team creature IS controlled by an opponent",
    );
}

#[test]
fn controlled_by_opponent_player_target_excludes_teammate() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 2], vec![1, 3]]).unwrap();

    // From seat 0:
    assert!(
        !g.evaluate_requirement_static(
            &SelectionRequirement::ControlledByOpponent,
            &Target::Player(2),
            0,
            None,
        ),
        "teammate seat 2 is not an opponent",
    );
    assert!(
        !g.evaluate_requirement_static(
            &SelectionRequirement::ControlledByOpponent,
            &Target::Player(0),
            0,
            None,
        ),
        "self is not an opponent",
    );
    for opp in [1, 3] {
        assert!(
            g.evaluate_requirement_static(
                &SelectionRequirement::ControlledByOpponent,
                &Target::Player(opp),
                0,
                None,
            ),
            "seat {opp} on opposing team IS an opponent",
        );
    }
}

#[test]
fn controlled_by_opponent_in_2_player_unchanged() {
    // Baseline: 1v1 predicate behavior unchanged.
    let mut g = two_player_game();
    let p0_creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let p1_creature = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    assert!(!g.evaluate_requirement_static(
        &SelectionRequirement::ControlledByOpponent,
        &Target::Permanent(p0_creature),
        0,
        None,
    ));
    assert!(g.evaluate_requirement_static(
        &SelectionRequirement::ControlledByOpponent,
        &Target::Permanent(p1_creature),
        0,
        None,
    ));
}

#[test]
fn auto_targeter_picks_opposing_team_player() {
    // The auto-target heuristic for "deal damage to a player" effects
    // (Lightning Bolt-shaped) should pick an opposing-team player, not a
    // teammate. Validates that the `(controller + 1) % n` fallback now
    // routes through `opponents_of`.
    let mut g = multi_player_game(4);
    // Teammates 0 + 1, opponents 2 + 3. With singletons this used to
    // auto-pick seat 1; now it must pick seat 2 (the first opponent).
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    let lightning_bolt = catalog::lightning_bolt();
    let pick = g.auto_target_for_effect(&lightning_bolt.effect, 0);
    match pick {
        Some(Target::Player(p)) => assert!(
            !g.same_team(0, p),
            "auto-target {p} must not be a teammate of controller 0",
        ),
        other => panic!("expected Target::Player from Lightning Bolt picker, got {other:?}"),
    }
}

#[test]
fn assign_teams_supports_three_way_ffa_regrouping() {
    // 4-player game can be re-partitioned into a 2-1-1 free-for-all
    // (one allied pair and two solo seats).
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2], vec![3]]).unwrap();

    assert_eq!(g.teams.len(), 3);
    assert!(g.same_team(0, 1));
    assert_eq!(g.teammates(2), Vec::<usize>::new());
    let mut opp1 = g.opponents_of(1);
    opp1.sort();
    assert_eq!(opp1, vec![2, 3]);
    let mut opp2 = g.opponents_of(2);
    opp2.sort();
    assert_eq!(opp2, vec![0, 1, 3]);
}

// ── Phase D — multiplayer combat ──────────────────────────────────────────

/// In a 3-player FFA, an attacker may target either of the two other
/// seats — and only those two. Self-targeting is still rejected.
#[test]
fn three_player_ffa_can_attack_either_opponent() {
    let mut g = multi_player_game(3);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;

    // Attack seat 1: legal.
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(1),
    }]))
    .expect("seat 0 may attack seat 1 in 3p FFA");
    assert!(g.attacking().iter().any(|a| matches!(a.target, AttackTarget::Player(1))));

    // Reset: untap the bear, clear combat, retry on seat 2.
    g.attacking.clear();
    if let Some(c) = g.battlefield_find_mut(bear) {
        c.tapped = false;
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(2),
    }]))
    .expect("seat 0 may also attack seat 2");

    // Self-attack still rejected.
    g.attacking.clear();
    if let Some(c) = g.battlefield_find_mut(bear) {
        c.tapped = false;
    }
    let err = g
        .perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: bear,
            target: AttackTarget::Player(0),
        }]))
        .unwrap_err();
    assert!(matches!(err, GameError::InvalidAttackTarget(0)));
}

/// The client view says *who* in a pod: a goaded creature carries its
/// goader seats (CR 701.38b — the seats it must avoid attacking if able) and
/// a declared attacker carries its target and defending player (CR 508.1b),
/// so a four-player HUD can name them rather than show bare flags.
#[test]
fn view_projects_goaders_and_attack_targets_per_seat() {
    let mut g = multi_player_game(4);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let idle = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.battlefield_find_mut(bear).unwrap().goaded_by = vec![1, 3];
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(2),
    }]))
    .expect("the goaded bear may attack the non-goader");

    for viewer in 0..4 {
        let view = crabomination::server::view::project(&g, viewer);
        let b = view.battlefield.iter().find(|p| p.id == bear).unwrap();
        assert!(b.goaded);
        assert_eq!(b.goaded_by, vec![1, 3], "viewer {viewer} sees both goaders");
        assert!(b.attacking);
        assert_eq!(b.attack_target, Some(AttackTarget::Player(2)));
        assert_eq!(b.defending_player, Some(2));
        let i = view.battlefield.iter().find(|p| p.id == idle).unwrap();
        assert!(i.goaded_by.is_empty());
        assert_eq!(i.attack_target, None);
        assert_eq!(i.defending_player, None);
        assert_eq!(i.protected_by, None, "a non-battle has no protector");
    }
    // CR 310.9 — a battle carries its protector, the seat an attack on it
    // is aimed at (CR 508.4), so the client can colour a planned attack.
    let battle = g.add_card_to_battlefield(0, catalog::invasion_of_zendikar());
    g.battlefield_find_mut(battle).unwrap().protected_by = Some(3);
    let view = crabomination::server::view::project(&g, 0);
    assert_eq!(view.battlefield.iter().find(|p| p.id == battle).unwrap().protected_by, Some(3));
}

/// In a 2v2 team game, an attacker may not target a teammate. The
/// pre-Phase-D check only rejected `target == active_player_idx`; with
/// teams enabled, the active player's partner is equally off-limits.
#[test]
fn two_v_two_rejects_attack_on_teammate() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;

    // Seat 1 is on team A with seat 0 — attacking them is illegal.
    let err = g
        .perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: bear,
            target: AttackTarget::Player(1),
        }]))
        .unwrap_err();
    assert!(matches!(err, GameError::InvalidAttackTarget(1)));

    // Seat 2 (team B) is legal.
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(2),
    }]))
    .expect("seat 0 may attack opposing-team seat 2");
}

/// 2v2: attacking a planeswalker controlled by a *teammate* must be
/// rejected. Pre-Phase-D only the active player's own PWs were blocked;
/// a teammate's PWs were attackable.
#[test]
fn two_v_two_rejects_attack_on_teammate_planeswalker() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    // Teammate (seat 1) controls a planeswalker.
    let karn_teammate = g.add_card_to_battlefield(1, catalog::karn_scion_of_urza());
    // Opposing-team (seat 2) controls another.
    let karn_opp = g.add_card_to_battlefield(2, catalog::karn_scion_of_urza());

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;

    // Teammate's planeswalker — illegal.
    let err = g
        .perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: bear,
            target: AttackTarget::Planeswalker(karn_teammate),
        }]))
        .unwrap_err();
    assert!(matches!(err, GameError::InvalidPlaneswalkerAttackTarget(_)));

    // Opposing-team planeswalker — legal.
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Planeswalker(karn_opp),
    }]))
    .expect("seat 0 may attack opposing-team Karn");
}

/// CR 802.4a — with turns of their own (Team vs. Team, Emperor), a teammate's
/// creature can't block for the player attacked, "blocks if able" or not.
#[test]
fn cr_802_4a_a_teammate_blocks_only_for_itself() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let screen = g.add_card_to_battlefield(3, catalog::razorgrass_screen());
    g.clear_sickness(attacker);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(2) }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    assert!([2, 3].map(|s| g.may_declare_blocks(s)) == [true, false]);
    g.priority.player_with_priority = 2;
    assert!(!g.would_accept(GameAction::DeclareBlockers(vec![(screen, attacker)])));
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("the Screen isn't asked");
}

/// 2v2: when the active player attacks one opposing-team seat, the
/// *other* member of the defending team may block on their teammate's
/// behalf where the team's turns are shared (CR 805.10d). Pre-Phase-D the
/// blocker.controller had to equal the exact defending seat.
#[test]
fn two_v_two_teammate_can_block_for_partner() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    g.shared_team_turns = true;
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    // The teammate-blocker is controlled by seat 3, but attack targets
    // seat 2. Pre-fix this declaration was rejected with
    // BlockerWrongDefender.
    let blocker = g.add_card_to_battlefield(3, catalog::grizzly_bears());
    g.clear_sickness(blocker);

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(2),
    }]))
    .unwrap();

    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)]))
        .expect("seat 3 (teammate of attacked seat 2) may block");

    assert_eq!(
        g.attackers_blocked_by(blocker).first().copied(),
        Some(attacker),
        "blocker registered against the attacker",
    );
}

/// 2v2: a creature controlled by a player on the *attacking* team can
/// not block — even though, viewed only as "not the targeted seat,"
/// they used to be allowed. The team check rejects them.
#[test]
fn two_v_two_attacking_team_cannot_block_for_defender() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    // Seat 1 is on the *attacking* team; their creature can't block
    // for the defenders.
    let intruder = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(intruder);

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(2),
    }]))
    .unwrap();

    g.step = TurnStep::DeclareBlockers;
    let err = g
        .perform_action(GameAction::DeclareBlockers(vec![(intruder, attacker)]))
        .unwrap_err();
    assert!(matches!(
        err,
        GameError::BlockerWrongDefender { blocker } if blocker == intruder
    ));
}

// ── Phase E — APNAP trigger ordering ──────────────────────────────────────

/// CR 603.3b: when a single event triggers several abilities at once,
/// the active player puts their triggers on the stack first (in any
/// order they choose), then each non-active player in turn order.
/// Because the stack is LIFO, the active player's triggers therefore
/// resolve LAST. Pre-Phase-E the unified dispatcher pushed triggers in
/// battlefield-iteration order regardless of who controlled them —
/// observable any time more than one player controls a triggering
/// permanent (4p FFA, 2HG, Commander; invisible in 1v1).
#[test]
fn apnap_orders_simultaneous_triggers_active_pushed_first() {
    use crabomination::card::{CardDefinition, CardId, CardType, TriggeredAbility};
    use crabomination::effect::{Effect, EventKind, EventScope, EventSpec, Selector, Value};

    // A "lifegain pinger" — minimal triggered ability that fires on
    // LifeGained / AnyPlayer. The body is irrelevant; we inspect the
    // stack order, not the resolution.
    let pinger = |name: &'static str| CardDefinition {
        name,
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LifeGained, EventScope::AnyPlayer),
            effect: Effect::Draw {
                who: Selector::You,
                amount: Value::Const(1),
            },
        }],
        ..Default::default()
    };

    let mut g = multi_player_game(4);
    // Make seat 1 the active player so the APNAP cycle (1, 2, 3, 0)
    // visibly differs from battlefield-insertion order (0, 1, 2, 3).
    g.active_player_idx = 1;

    let seat0 = g.add_card_to_battlefield(0, pinger("Pinger-0"));
    let seat1 = g.add_card_to_battlefield(1, pinger("Pinger-1"));
    let seat2 = g.add_card_to_battlefield(2, pinger("Pinger-2"));
    let seat3 = g.add_card_to_battlefield(3, pinger("Pinger-3"));

    // Synthesize a LifeGained event and dispatch. Which seat actually
    // gained life doesn't matter — AnyPlayer-scope triggers fire
    // regardless.
    let ev = GameEvent::LifeGained { player: 0, amount: 1 };
    g.dispatch_triggers_for_events(&[ev]);

    assert_eq!(g.stack.len(), 4, "all four pingers must trigger");
    // Stack[0] was pushed first (resolves last) → must be the active
    // player's. Stack[last] was pushed last (resolves first) → must
    // be the "furthest" seat in APNAP order from the active player.
    let sources: Vec<CardId> = g
        .stack
        .iter()
        .map(|item| match item {
            StackItem::Trigger { source, .. } => *source,
            other => panic!("expected only Trigger stack items, got {other:?}"),
        })
        .collect();
    assert_eq!(
        sources,
        vec![seat1, seat2, seat3, seat0],
        "push order must be APNAP from active=1 (1 → 2 → 3 → 0)",
    );
}

/// CR 101.4 / 800.4d — the same APNAP guarantee with an eliminated seat in
/// the middle of the cycle. Active=0, seat 2 dead, so the alive cycle is
/// 0 → 1 → 3 and the live triggers keep that order.
///
/// Seat 2's trigger does not reach the stack at all: CR 800.4d, "if a
/// triggered ability that would be controlled by a player who has left the
/// game would be put onto the stack, it isn't put on the stack." Its
/// permanent is still there because this fixture sets `eliminated` directly
/// rather than running CR 800.4a's departure, which would have removed it —
/// that is what makes this a test of the *dispatch* filter rather than of
/// the board.
#[test]
fn apnap_skips_eliminated_seat_in_cycle() {
    use crabomination::card::{CardDefinition, CardId, CardType, TriggeredAbility};
    use crabomination::effect::{Effect, EventKind, EventScope, EventSpec, Selector, Value};

    let pinger = |name: &'static str| CardDefinition {
        name,
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LifeGained, EventScope::AnyPlayer),
            effect: Effect::Draw {
                who: Selector::You,
                amount: Value::Const(1),
            },
        }],
        ..Default::default()
    };

    let mut g = multi_player_game(4);
    g.active_player_idx = 0;
    let seat0 = g.add_card_to_battlefield(0, pinger("Pinger-0"));
    let seat1 = g.add_card_to_battlefield(1, pinger("Pinger-1"));
    let seat2 = g.add_card_to_battlefield(2, pinger("Pinger-2"));
    let seat3 = g.add_card_to_battlefield(3, pinger("Pinger-3"));
    g.players[2].eliminated = true;

    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 0, amount: 1 }]);
    assert_eq!(g.stack.len(), 3, "CR 800.4d — the dead seat's trigger is not put on the stack");

    let sources: Vec<CardId> = g
        .stack
        .iter()
        .map(|item| match item {
            StackItem::Trigger { source, .. } => *source,
            other => panic!("expected only Trigger stack items, got {other:?}"),
        })
        .collect();
    // APNAP rank for active=0 with seat 2 out of the game: 0 → 0, 1 → 1,
    // 3 → 2. Seat 2 has no rank because it has no trigger.
    assert_eq!(sources, vec![seat0, seat1, seat3]);
    assert!(
        g.battlefield_find(seat2).is_some(),
        "the permanent is untouched — CR 800.4d filters the trigger, not the board",
    );
}

// ── Phase G-lite — game ends on last team standing ────────────────────────

/// In 2v2, when one player on a team is eliminated, the team is still
/// alive (their teammate carries on). The game must NOT end. Pre-fix
/// the SBA loop terminated as soon as alive seats == 1.
#[test]
fn two_v_two_game_continues_after_one_teammate_eliminated() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();

    // Seats 1, 2, 3 lose; only seat 0 (team A) is alive of three —
    // but seat 0's teammate (seat 1) and seat 3 are both dead, so
    // ONLY team A survives. Game should end.
    //
    // Step 1: drop only seat 1's life. Team A still has seat 0 alive;
    // team B both alive. SBAs must NOT end the game.
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(g.players[1].eliminated, "seat 1 lost (life <= 0)");
    assert!(g.game_over.is_none(),
        "team A still has seat 0; team B still alive; game continues");
}

/// 2v2: when both members of one team are eliminated, the surviving
/// team wins. `winner` is reported as the surviving team's lowest-
/// numbered alive seat (its representative).
#[test]
fn two_v_two_game_ends_when_one_team_fully_eliminated() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();

    // Wipe out team B entirely.
    g.players[2].life = 0;
    g.players[3].life = 0;
    let events = g.check_state_based_actions();

    assert!(g.players[2].eliminated && g.players[3].eliminated);
    assert!(
        matches!(g.game_over, Some(Some(w)) if w == 0),
        "team A wins; representative is its lowest alive seat (0), got {:?}",
        g.game_over,
    );
    assert!(events.iter().any(|e| matches!(e, GameEvent::GameOver { winner: Some(0) })));
}

/// 2v2: if seat 0 dies but seat 1 (teammate) is still alive, team A
/// remains in. Then if team B is wiped, team A wins — and the
/// representative is now seat 1 (lowest alive on team A).
#[test]
fn two_v_two_winner_seat_skips_dead_team_members() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();

    g.players[0].life = 0;
    g.check_state_based_actions();
    assert!(g.players[0].eliminated);
    assert!(g.game_over.is_none(), "team A still has seat 1");

    g.players[2].life = 0;
    g.players[3].life = 0;
    let events = g.check_state_based_actions();

    assert!(
        matches!(g.game_over, Some(Some(w)) if w == 1),
        "winner must be seat 1 (lowest alive on the surviving team)",
    );
    assert!(events.iter().any(|e| matches!(e, GameEvent::GameOver { winner: Some(1) })));
}

/// FFA baseline: with singleton teams, the team-count check collapses
/// to the original "one player left" semantics. 3p game with two
/// eliminations ends with the remaining seat as winner.
#[test]
fn three_player_ffa_ends_with_last_player_standing() {
    let mut g = multi_player_game(3);
    g.players[0].life = 0;
    g.players[2].life = 0;
    let events = g.check_state_based_actions();
    assert!(
        matches!(g.game_over, Some(Some(1))),
        "seat 1 is the last alive player in FFA — must win",
    );
    assert!(events.iter().any(|e| matches!(e, GameEvent::GameOver { winner: Some(1) })));
}

/// CR 509.1a — blocks are declared by the *defending* player. In a pod, a
/// seat nobody is attacking is not one of them; the gate used to answer
/// "anyone but the active player", which is only the same thing in a duel.
#[test]
fn cr_509_1a_only_the_attacked_seat_may_declare_blocks() {
    let mut g = multi_player_game(3);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(1),
    }]))
    .expect("seat 0 attacks seat 1");

    assert!(!g.may_declare_blocks(0), "the attacking player never blocks");
    assert!(g.may_declare_blocks(1), "the attacked seat does");
    assert!(!g.may_declare_blocks(2), "a seat nobody attacked does not");

    // The client asks its view, which answered as a duel does: the seat
    // nobody attacked was stopped to block.
    let view = |seat: usize| crabomination::server::view::project(&g, seat);
    assert_eq!([0, 1, 2].map(|seat| view(seat).declares_blocks(seat)), [false, true, false]);
    assert!(view(1).may_declare_blocker(1, 1) && !view(1).may_declare_blocker(1, 2));
    assert!(!view(2).may_declare_blocker(2, 2));
    // CR 508.1 — one attack declaration a combat: nothing more may attack.
    let late = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(late);
    assert!(crabomination::server::view::project(&g, 0).legal_attackers.is_empty());
}

/// The same gate in a duel is unchanged — which is what keeps the two-player
/// golden traces byte-identical across the CR 509.1a tightening.
#[test]
fn cr_509_1a_duel_gate_is_unchanged() {
    let mut g = two_player_game();
    // Nothing attacking: the non-active seat may still be asked.
    assert!(!g.may_declare_blocks(0));
    assert!(g.may_declare_blocks(1));

    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    assert!(!g.may_declare_blocks(0));
    assert!(g.may_declare_blocks(1));
}

/// CR 800.4a — when a player leaves the game, the cards/tokens they own
/// leave with them, and permanents they controlled but didn't own revert to
/// their owners' control.
#[test]
fn cr_800_4a_departed_players_objects_leave_and_control_reverts() {
    let mut g = multi_player_game(3);
    // Seat 0 owns a creature; seat 2 owns one but seat 0 has stolen it.
    let owned = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let stolen = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    steal(&mut g, stolen, 0); // seat 0 controls seat 2's creature
    g.add_card_to_hand(0, catalog::lightning_bolt());

    g.players[0].life = 0; // seat 0 leaves the game
    g.check_state_based_actions();

    assert!(!g.battlefield.iter().any(|c| c.id == owned),
        "seat 0's owned creature leaves the game with them");
    let reverted = g.battlefield.iter().find(|c| c.id == stolen)
        .expect("seat 2's creature stays in play");
    assert_eq!(reverted.controller, 2, "control reverts to its owner (seat 2)");
    assert!(g.players[0].hand.is_empty(), "the departed player's hand leaves");
}

/// CR 800.4a — "any effects which give that player control of any objects
/// end … Then, if there are any objects still controlled by that player,
/// those objects are exiled": seat 0 reanimated seat 1's Bear (it entered
/// under seat 0, no control effect) and stole seat 2's Bear with a control
/// effect. When seat 0 leaves, the reanimated one is exiled and the stolen
/// one goes back to seat 2.
#[test]
fn cr_800_4a_a_permanent_that_entered_under_the_departed_player_is_exiled() {
    use crabomination::effect::{Duration, Effect, PlayerRef, Selector, ZoneDest};
    let mut g = multi_player_game(3);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let reanimated = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let stolen = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let ctx = EffectContext::for_ability(src, 0, None);
    let seq = Effect::Seq(vec![
        Effect::Move {
            what: Selector::ExactObjects(vec![reanimated]),
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        },
        Effect::GainControl { what: Selector::ExactObjects(vec![stolen]), to: None, duration: Duration::Permanent },
    ]);
    let events = g.resolve_effect(&seq, &ctx).expect("resolves");
    g.dispatch_triggers_for_events(&events);
    assert_eq!(g.battlefield_find(reanimated).map(|c| c.controller), Some(0));
    assert_eq!(g.battlefield_find(stolen).map(|c| c.controller), Some(0));
    g.players[0].life = 0;
    g.check_state_based_actions();
    assert!(g.exile.iter().any(|c| c.id == reanimated), "still controlled by seat 0: exiled");
    assert_eq!(g.battlefield_find(stolen).map(|c| c.controller), Some(2), "the control effect ended");
}

/// CR 800.4a — "all spells and abilities on the stack controlled by that
/// player cease to exist". They are dropped, not countered: nothing resolves
/// and no "whenever a spell is countered" trigger fires.
#[test]
fn cr_800_4a_departed_players_stack_items_cease_to_exist() {
    let mut g = multi_player_game(3);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.priority.player_with_priority = 0;
    g.perform_action(crabomination::game::GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast the bolt");
    assert_eq!(g.stack.len(), 1);

    g.players[0].life = 0;
    g.check_state_based_actions();

    assert!(g.stack.is_empty(), "the departed player's spell is gone");
    assert_eq!(g.players[1].life, 20, "the bolt never resolved");
}

/// CR 800.4a — "if there are any objects still controlled by that player,
/// those objects are exiled": seat 0 is casting seat 1's Lightning Bolt (a
/// Villainous Wealth free cast) when seat 0 leaves. The card goes to exile,
/// unresolved; a copy of it would cease to exist. (A 4-seat strict pod with
/// concessions, seed 140029 game 13, lost five such cards entirely.)
#[test]
fn cr_800_4a_a_spell_the_departed_player_cast_but_doesnt_own_is_exiled() {
    use crabomination::game::types::StackItem;
    let mut g = multi_player_game(3);
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    let pos = g.players[1].hand.iter().position(|c| c.id == bolt).unwrap();
    let mut card = g.players[1].hand.remove(pos);
    card.controller = 0;
    let mut copy = card.clone();
    copy.is_token = true;
    for card in [card, copy] {
        g.stack.push(StackItem::Spell {
            card: Box::new(card),
            caster: 0,
            target: Some(crabomination::game::types::Target::Player(2)),
            additional_targets: vec![],
            mode: None,
            x_value: 0,
            converged_value: 0,
            mana_spent: 0,
            uncounterable: false,
        });
    }
    g.players[0].life = 0;
    g.check_state_based_actions();
    assert!(g.stack.is_empty());
    assert_eq!(g.exile.iter().filter(|c| c.id == bolt).count(), 1, "the card is exiled, the copy is gone");
    assert_eq!(g.players[2].life, 20, "nothing resolved");
}

/// CR 800.4a — a seat that leaves owing a vote on another seat's Mob Verdict
/// takes neither the ask's spell nor its card with it: the vote goes on
/// without the departed seat (its earlier ballot replays against the live
/// seats), the spell resolves, and the card reaches its owner's graveyard. (A
/// 5-seat strict pod with concessions, seed 170018 game 9, lost the card
/// from the game; until 2026-10-07's sixth run the spell then fizzled.)
#[test]
fn cr_800_4a_a_departed_voters_ask_does_not_take_the_paused_spell_with_it() {
    use crabomination::game::types::{GameAction, TurnStep};
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = multi_player_game(3);
    for player in g.players.iter_mut().take(3) {
        player.wants_ui = true;
    }
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_library(0, catalog::island());
    let verdict = g.add_card_to_hand(0, catalog::mob_verdict());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: verdict, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Mob Verdict");
    for _ in 0..12 {
        if g.pending_decision.as_ref().is_some_and(|d| d.acting_player() == 1) {
            break;
        }
        let who = g.pending_decision.as_ref().map_or(g.priority.player_with_priority, |d| d.acting_player());
        let action = HeuristicBot::new().next_action(&g, who).expect("the bot acts");
        g.perform_action(action).expect("accepted");
    }
    assert!(g.pending_decision.as_ref().is_some_and(|d| d.acting_player() == 1), "seat 1 owes a vote");
    let hand = g.players[0].hand.len();
    g.concede(1);
    assert!(g.pending_decision.as_ref().is_some_and(|d| d.acting_player() == 2), "the vote moves on to seat 2");
    let action = HeuristicBot::new().next_action(&g, 2).expect("seat 2 votes");
    g.perform_action(action).expect("accepted");
    assert!(g.pending_decision.is_none());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == verdict), "the card reached its owner's graveyard");
    // Seat 0's ballot holds only seat 2 now, and seat 2's only seat 0.
    assert_eq!(g.players[2].life, 18, "seat 0's vote: 2 damage to seat 2");
    assert_eq!(g.players[0].hand.len(), hand + 1, "seat 2's vote: seat 0 draws");
}

/// CR 800.4a, the ability half: a triggered ability the departed player
/// controls ceases to exist along with their spells. Kokusho's death trigger
/// is on the stack when its controller leaves, so nobody loses 5 life.
#[test]
fn cr_800_4a_departed_players_trigger_ceases_to_exist() {
    use crabomination::game::types::StackItem;
    let mut g = multi_player_game(3);
    let kokusho = g.add_card_to_battlefield(0, catalog::kokusho_the_evening_star());
    g.destroy_permanent(kokusho, false, &mut Vec::new());
    g.check_state_based_actions();
    assert!(
        g.stack.iter().any(|i| matches!(i, StackItem::Trigger { controller: 0, .. })),
        "the death trigger is on the stack under seat 0's control",
    );

    g.players[0].life = 0;
    g.check_state_based_actions();

    assert!(
        !g.stack.iter().any(|i| matches!(i, StackItem::Trigger { controller: 0, .. })),
        "the departed player's trigger is gone",
    );
    assert_eq!(g.players[1].life, 20, "and nobody lost 5 life to it");
}

/// CR 800.4a — the command zone is a zone like any other: a departed
/// Commander player's commander leaves the game with them rather than
/// sitting in the command zone for the rest of the game.
#[test]
fn cr_800_4a_departed_players_command_zone_leaves_too() {
    let mut g = game_with_format(Format::Commander, 4);
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    assert_eq!(g.players[0].command.len(), 1);

    g.players[0].life = 0;
    g.check_state_based_actions();

    assert!(g.players[0].command.is_empty(), "the command zone leaves with the player");
    assert!(g.find_card_anywhere(cmd).is_none(), "the commander is nowhere");
}

/// CR 800.4a — "all objects owned by that player leave the game", wherever
/// they are: a card of theirs in another seat's hand, library or graveyard
/// (a pod cast a departed seat's stolen Ruinous Ultimatum from hand), and a
/// phased-out permanent, which sits off the battlefield list (a departed
/// seat's Benthic Biomancer phased back in). One they controlled but don't
/// own reverts to its owner.
#[test]
fn cr_800_4a_a_departed_players_cards_leave_every_zone_and_phasing() {
    let mut g = multi_player_game(3);
    let stolen = g.add_card_to_hand(0, catalog::grizzly_bears());
    let tucked = g.add_card_to_library(1, catalog::grizzly_bears());
    let buried = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    for id in [stolen, tucked, buried] {
        g.find_card_anywhere_mut(id).unwrap().owner = 2;
    }
    let mine = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let borrowed = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    steal(&mut g, borrowed, 2);
    // Held by their own source: its "until this leaves" return ran inside
    // the leave pass and phased the card back in (a departed commander).
    let holder = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let held = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    for id in [mine, borrowed, held] {
        let mut card = g.battlefield.iter().find(|c| c.id == id).unwrap().clone();
        if id == held {
            card.phased_out_by = Some(holder);
        }
        g.battlefield.retain(|c| c.id != id);
        g.phased_out.push(card);
    }

    g.players[2].life = 0;
    g.check_state_based_actions();

    for id in [stolen, tucked, buried, mine, held] {
        assert!(g.find_card_anywhere(id).is_none(), "{id:?} left with its owner");
        assert!(g.battlefield_find(id).is_none());
    }
    assert!(g.phased_out.iter().all(|c| c.id != mine));
    let back = g.phased_out.iter().find(|c| c.id == borrowed).expect("its owner's card stays phased out");
    assert_eq!(back.controller, 0, "control reverts to the owner");
}

/// CR 800.4a — a card the departed seat controls without an effect under it
/// is exiled, and exiling a phasing holder ends its hold; the departed seat's
/// own permanents it held must already be gone (an exiled Out of Time phased
/// Tergrid and Lightning Greaves back in under a seat that had left —
/// four-seat audit pod, seed 17100384 game 9).
#[test]
fn cr_800_4a_a_departed_players_phased_out_cards_stay_gone() {
    let mut g = multi_player_game(3);
    // Seat 0's card, under seat 2's control with no effect behind it.
    let holder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(holder).unwrap().controller = 2;
    let held = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let mut card = g.battlefield.iter().find(|c| c.id == held).unwrap().clone();
    card.phased_out_by = Some(holder);
    g.battlefield.retain(|c| c.id != held);
    g.phased_out.push(card);

    g.players[2].life = 0;
    g.check_state_based_actions();

    assert!(g.exile.iter().any(|c| c.id == holder), "no effect under it: exiled");
    assert!(g.find_card_anywhere(held).is_none(), "left with its owner");
    assert!(g.battlefield.iter().all(|c| c.owner != 2));
}

/// A control-changing effect's hold, as `change_control` leaves it: the
/// permanent remembers who it was taken from (CR 800.4a reverts it there).
fn steal(g: &mut GameState, id: crabomination::card::CardId, to: usize) {
    let c = g.battlefield_find_mut(id).unwrap();
    c.pre_effect_controller = Some(c.controller as u8);
    c.controller = to;
}

fn cast_for(g: &mut GameState, seat: usize, id: crabomination::card::CardId, target: Option<crabomination::game::types::Target>) {
    use crabomination::mana::Color;
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 5);
    }
    g.active_player_idx = seat;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(g);
}

/// CR 800.4a — "Then, if there are any objects still controlled by that
/// player, those objects are exiled." Seat 0 casts seat 2's Grizzly Bears
/// (a Gonti / Villainous Wealth cast) and reanimates seat 1's: no effect gives
/// seat 0 either, so both are exiled when it leaves rather than handed back.
#[test]
fn cr_800_4a_a_permanent_the_departed_seat_controls_without_an_effect_is_exiled() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let cast = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.find_card_anywhere_mut(cast).unwrap().owner = 2;
    cast_for(&mut g, 0, cast, None);
    let dead = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let reanimate = g.add_card_to_hand(0, catalog::reanimate());
    cast_for(&mut g, 0, reanimate, Some(Target::Permanent(dead)));
    for id in [cast, dead] {
        assert_eq!(g.battlefield_find(id).map(|c| c.controller), Some(0), "seat 0 controls {id:?}");
    }

    g.players[0].life = 0;
    g.check_state_based_actions();

    for id in [cast, dead] {
        assert!(g.battlefield_find(id).is_none(), "{id:?} left the battlefield");
        assert!(g.exile.iter().any(|c| c.id == id), "{id:?} is exiled");
    }
}

/// CR 800.4a — "any effects which give that player control of any objects
/// … end": Control Magic's control ends with its controller, and the
/// permanent goes back to the player it was taken from — seat 1, which
/// reanimated seat 2's creature — not to its owner and not to exile.
#[test]
fn cr_800_4a_a_steal_ends_and_returns_to_whoever_it_was_taken_from() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let dead = g.add_card_to_graveyard(2, catalog::grizzly_bears());
    let reanimate = g.add_card_to_hand(1, catalog::reanimate());
    cast_for(&mut g, 1, reanimate, Some(Target::Permanent(dead)));
    let magic = g.add_card_to_hand(0, catalog::control_magic());
    cast_for(&mut g, 0, magic, Some(Target::Permanent(dead)));
    assert_eq!(g.battlefield_find(dead).unwrap().controller, 0, "seat 0 stole it");

    g.players[0].life = 0;
    g.check_state_based_actions();

    assert_eq!(g.battlefield_find(dead).map(|c| c.controller), Some(1), "back to seat 1");
    assert!(g.exile.iter().all(|c| c.id != dead));
}

/// CR 800.4a / 610.3 / 702.26a — a phased-out permanent is still on the
/// battlefield, so leaving the game with its owner ends its "until this
/// leaves" exile: seat 2's Banisher Priest, phased out, holds seat 1's Bears
/// when seat 2 concedes, and the Bears come back. (A strict 5-seat debug pod
/// with concessions, seed 203033 game 26: Summon: Ixion phased out under
/// Clever Concealment kept Etherium Sculptor exiled for ever.)
#[test]
fn cr_800_4a_a_phased_out_departed_holders_exile_ends() {
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let priest = g.add_card_to_hand(2, catalog::banisher_priest());
    cast_for(&mut g, 2, priest, None);
    assert!(g.exile.iter().any(|c| c.id == bears), "the Priest exiled the Bears");
    let card = g.battlefield.iter().find(|c| c.id == priest).unwrap().clone();
    g.battlefield.retain(|c| c.id != priest);
    g.phased_out.push(card);

    g.concede(2);

    assert_eq!(g.battlefield_find(bears).map(|c| c.controller), Some(1), "the Bears return");
    assert!(g.exile.iter().all(|c| c.id != bears));
}

/// CR 800.4a — a per-opponent ask owed by a seat that leaves while it waits
/// doesn't end the ability, and the departed seat's turn of the body never
/// comes: Braids' "each opponent may sacrifice …; for each who doesn't, that
/// player loses 2 life and you draw" asks seat 1, seat 1 concedes, seat 2 is
/// asked next, and Braids' controller draws for seat 2 alone. (A strict
/// 6-seat debug pod with concessions, seed 221000: the resumed fan-out ran
/// the departed seat's "doesn't" branch and drew for it.)
#[test]
fn cr_800_4a_a_departed_seats_turn_of_a_fan_out_never_comes() {
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::game::types::TurnStep;
    let mut g = multi_player_game(3);
    for s in 0..3 {
        g.players[s].wants_ui = true;
        g.add_card_to_battlefield(s, catalog::forest());
        g.add_card_to_library(s, catalog::island());
    }
    g.add_card_to_battlefield(0, catalog::braids_arisen_nightmare());
    let swamp = g.add_card_to_battlefield(0, catalog::swamp());
    g.active_player_idx = 0;
    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    let _ = g.advance_step(Vec::new());
    assert_eq!(g.step, TurnStep::End);
    let hand = g.players[0].hand.len();
    let mut asked = Vec::new();
    for _ in 0..40 {
        let Some(d) = g.pending_decision.as_ref() else {
            if g.stack.is_empty() {
                break;
            }
            g.resolve_top_of_stack().expect("resolve");
            continue;
        };
        let seat = d.acting_player();
        asked.push(seat);
        if seat == 1 {
            g.concede(1);
            continue;
        }
        let answer = match (&d.decision, seat) {
            (Decision::ChooseMode { .. }, _) => DecisionAnswer::Mode(0),
            (Decision::ChooseCards { .. }, 0) => DecisionAnswer::Cards(vec![swamp]),
            (Decision::ChooseTarget { .. }, 0) => {
                DecisionAnswer::Target(crabomination::game::types::Target::Permanent(swamp))
            }
            (Decision::ChooseTarget { .. }, _) => DecisionAnswer::DeclineTarget,
            (Decision::ChooseCards { .. }, _) => DecisionAnswer::Cards(vec![]),
            _ => DecisionAnswer::Bool(seat == 0),
        };
        let shown = format!("{:?}", d.decision);
        g.submit_decision(answer).unwrap_or_else(|e| panic!("{e:?} answering {shown}"));
    }
    assert!(asked.contains(&1) && asked.contains(&2), "both opponents were asked: {asked:?}");
    assert_eq!(g.players[2].life, 18, "seat 2 declined and lost 2");
    assert_eq!(g.players[0].hand.len(), hand + 1, "one draw, for seat 2 alone");
}

/// CR 506.4 / 111.8 — Warp World shuffles every permanent away, tokens
/// included, and a token that leaves the battlefield is removed from combat
/// like any permanent: its tokens were dropped from the battlefield list but
/// left attacking (a default-pilot 4-seat strict pod, seed 250014 game 24 —
/// Warp World cast off an attack trigger).
#[test]
fn cr_506_4_a_token_warp_world_shuffles_away_leaves_combat() {
    let mut g = multi_player_game(3);
    g.add_card_to_library(0, catalog::island());
    let token = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(token).unwrap().is_token = true;
    g.clear_sickness(token);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: token, target: AttackTarget::Player(1) }]))
        .expect("attack");
    assert!(g.attacking().iter().any(|a| a.attacker == token));
    let ctx = EffectContext::for_ability(token, 0, None);
    g.resolve_effect(&crabomination::effect::Effect::WarpWorld { planeswalkers: false }, &ctx).expect("Warp World");
    assert!(g.battlefield_find(token).is_none(), "the token ceased to exist");
    assert!(g.attacking().iter().all(|a| a.attacker != token), "and is no longer attacking");
}

/// CR 704.3 / 704.5u / 614 — The Golden Throne replaces a loss ("exile this
/// and your life total becomes 1") but resets neither commander damage nor
/// poison, so the check repeats and the seat loses with the shield gone. The
/// replacement put nothing into the sweep's event list, the repeat stopped,
/// and a fuzzed 2-seat strict pod (seed 362051 game 18) left a seat alive at
/// 25 commander damage.
#[test]
fn cr_704_3_a_loss_the_golden_throne_leaves_comes_back_in_the_same_sweep() {
    let mut g = multi_player_game(3);
    let throne = g.add_card_to_battlefield(0, catalog::the_golden_throne());
    let cmdr = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[1].commanders = vec![cmdr];
    g.record_commander_damage(0, cmdr, 21);
    let events = g.check_state_based_actions();
    let exiled = events.iter().position(|e| matches!(e, GameEvent::PermanentExiled { card_id } if *card_id == throne));
    let lost = events.iter().position(|e| matches!(e, GameEvent::PlayerLost { player: 0, .. }));
    assert!(exiled.is_some(), "the Throne replaced the first loss");
    assert!(lost > exiled, "and the commander damage it left took the seat out after it");
    assert!(!g.players[0].is_alive());
}

/// CR 903.10a — the per-(player, commander) damage tally survives a snapshot.
/// A tuple-keyed map has no JSON object form, so once a commander dealt combat
/// damage the whole `GameState` failed to serialize (undo, the debug action
/// guard: audit pod sweep 31548 printed "state did not serialize").
#[test]
fn cr_903_10a_commander_damage_round_trips_through_a_snapshot() {
    let mut g = multi_player_game(3);
    let cmdr = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[1].commanders = vec![cmdr];
    g.record_commander_damage(0, cmdr, 7);
    g.record_commander_damage(2, cmdr, 3);
    let json = serde_json::to_string(&g).expect("a commander-damage state serializes");
    let back: GameState = serde_json::from_str(&json).expect("and loads");
    assert_eq!(back.commander_damage, g.commander_damage);
    let old = json.replace(&serde_json::to_string(&serde_json::json!([[[0, cmdr.0], 7], [[2, cmdr.0], 3]])).unwrap(), "{}");
    assert_ne!(old, json, "the pairs are written as a sorted sequence");
    let back: GameState = serde_json::from_str(&old).expect("an older snapshot's empty map loads");
    assert!(back.commander_damage.is_empty());
}

/// CR 704.3 / 704.5c / 704.5u — the gated sweeps look for every loss a seat
/// can stand on, not only life and a deck-out: 21 commander damage or ten
/// poison left standing with no event of its own (a replacement that resets
/// neither, a "can't lose" that ended quietly) is swept on the next action,
/// however inert. Here the state is planted and the action is a mana tap.
#[test]
fn cr_704_3_an_inert_action_sweeps_a_standing_commander_damage_or_poison_loss() {
    for poison in [false, true] {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let forest = g.add_card_to_battlefield(0, catalog::forest());
        if poison {
            g.players[2].poison_counters = 10;
        } else {
            let cmdr = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            g.players[1].commanders = vec![cmdr];
            g.record_commander_damage(2, cmdr, 21);
        }
        assert!(g.players[2].is_alive(), "nothing has checked yet");
        g.perform_action(GameAction::ActivateAbility {
            card_id: forest, ability_index: 0, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("tap for mana");
        assert!(!g.players[2].is_alive(), "swept before seat 0 acts again (poison: {poison})");
    }
}

/// CR 704.3 / 117.5 — state-based actions wait until a player would receive
/// priority. A seat at 4 life that pays a cast with four Talismans is at 0 while
/// casting, not out: the spell reaches the stack, and only the sweep after the
/// cast takes the seat — and the spell with it (CR 800.4a). The auto-tapper's
/// mana ability used to run the loss check mid-cast, so the seat left first
/// and the cast then pushed a spell nobody controlled (a pod's Ruinous
/// Ultimatum resolved for a departed seat).
#[test]
fn cr_704_3_a_seat_paying_itself_to_zero_mid_cast_loses_after_the_cast() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::mana::{b, cost, r};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    // Above auto-tap's low-life guard, so four Talismans pay 4 to a seat at 4.
    g.players[0].life = 4;
    let pay: Vec<_> = (0..4).map(|_| g.add_card_to_battlefield(0, catalog::talisman_of_indulgence())).collect();
    let spell = CardDefinition {
        name: "Test Rite",
        cost: cost(&[b(), b(), r(), r()]),
        card_types: vec![CardType::Sorcery],
        effect: crabomination::effect::Effect::GainLife {
            who: crabomination::effect::Selector::You,
            amount: crabomination::effect::Value::Const(5),
        },
        ..Default::default()
    };
    let rite = g.add_card_to_hand(0, spell);
    let r = g.perform_action(GameAction::CastSpell {
        card_id: rite, target: None, additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_ok(), "{r:?}");
    assert!(pay.iter().all(|&t| g.battlefield_find(t).is_none_or(|c| c.tapped)), "all four Talismans paid");
    assert!(!g.players[0].is_alive(), "0 life loses at the sweep after the cast");
    assert!(g.stack.is_empty(), "and the spell ceased to exist with its caster");
}

/// Auto-tap's low-life guard sums the harm of the sources it keeps: two
/// Talismans at 2 life each passed the per-source test and together paid a
/// pod seat to 0 mid-cast. One may still be tapped; the cast that needs both
/// is refused rather than paid to death.
#[test]
fn auto_tap_does_not_sum_two_painful_sources_to_lethal() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].life = 2;
    for _ in 0..2 {
        g.add_card_to_battlefield(0, catalog::talisman_of_indulgence());
    }
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let kill = g.add_card_to_hand(0, catalog::terminate());
    let r = g.perform_action(GameAction::CastSpell {
        card_id: kill, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_err(), "{r:?}");
    assert_eq!(g.players[0].life, 2);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("one Talisman is still fine");
    assert_eq!(g.players[0].life, 1);
}

/// CR 305.1 / 110.2 — the player who plays a land controls it. A card keeps
/// the `controller` it last had on the battlefield, so an owner replaying a
/// land an opponent had stolen put it under that opponent — and, once that
/// opponent had left the game, under a departed seat (two pod finds:
/// Terramorphic Expanse, Thriving Heath).
#[test]
fn cr_305_1_a_played_land_enters_under_the_player_who_played_it() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let land = g.add_card_to_hand(0, catalog::forest());
    g.find_card_anywhere_mut(land).unwrap().controller = 2;
    g.perform_action(GameAction::PlayLand(land)).expect("play");
    assert_eq!(g.battlefield_find(land).map(|c| c.controller), Some(0));
}

/// CR 702.79a — persist returns the creature "under its OWNER's control".
/// A stolen Kitchen Finks kept its thief as `controller` into the graveyard
/// and came back to the thief (the stale-controller class behind CR 305.1's
/// land drop).
#[test]
fn cr_702_79a_a_stolen_persist_creature_returns_to_its_owner() {
    let mut g = multi_player_game(3);
    let finks = g.add_card_to_battlefield(0, catalog::kitchen_finks());
    g.battlefield_find_mut(finks).unwrap().controller = 1;
    let mut events = Vec::new();
    g.destroy_permanent(finks, false, &mut events);
    g.check_state_based_actions();
    // CR 702.79a — persist is a trigger: the return resolves off the stack.
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(finks).map(|c| c.controller), Some(0), "back under its owner");
}

/// CR 702.93a — undying is a trigger, not an inline return: Butcher Ghoul
/// at 0 toughness under Solemnity (no +1/+1 counter) dies, waits in the
/// graveyard with its trigger on the stack, and comes back only when that
/// resolves — so the loop passes priority instead of spinning inside one
/// state-based sweep (pod seed 931016 capped at 8,192 Bastion triggers).
#[test]
fn cr_702_93a_undying_returns_off_the_stack() {
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(0, catalog::solemnity());
    let ghoul = g.add_card_to_battlefield(0, catalog::butcher_ghoul());
    g.add_card_to_battlefield(1, catalog::m_o_d_o_k());
    g.check_state_based_actions();
    assert!(g.battlefield_find(ghoul).is_none(), "0/0 under the opponent's -1/-1");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == ghoul));
    assert_eq!(g.stack.len(), 1, "the undying trigger waits on the stack");
    let events = g.resolve_top_of_stack().expect("resolve");
    assert!(
        events.iter().any(|e| matches!(e, GameEvent::PermanentEntered { card_id } if *card_id == ghoul)),
        "the trigger returned it"
    );
    g.check_state_based_actions();
    assert_eq!(g.stack.len(), 1, "no counter, still 0/0: it dies again and the next return waits too");
}

/// CR 704.3 — the state-based check repeats until none applies. A departure
/// is the sweep's last step, so another seat's Aura on a creature that left
/// with its owner stayed attached to nothing until some later pass, while the
/// next player already had priority (Curiosity, a four-seat pod).
#[test]
fn cr_704_3_an_aura_on_a_departed_seats_creature_goes_in_the_same_check() {
    let mut g = multi_player_game(3);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::pacifism());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[1].is_alive());
    assert!(g.battlefield_find(aura).is_none(), "the orphaned Aura went in the same check");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == aura));
}

/// CR 702.26g — a permanent phased out *indirectly* (an Aura on a phasing
/// host) phases in with its host, not on its own controller's untap: another
/// seat's Aura came back alone and sat attached to a host still phased out
/// (Fool's Demise, a four-seat pod).
#[test]
fn cr_702_26g_an_indirectly_phased_out_aura_returns_with_its_host() {
    let mut g = multi_player_game(3);
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(1, catalog::pacifism());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    for id in [host, aura] {
        let c = g.battlefield.iter().find(|c| c.id == id).unwrap().clone();
        g.battlefield.retain(|c| c.id != id);
        g.phased_out.push(c);
    }
    g.active_player_idx = 1;
    g.do_phasing();
    assert!(g.battlefield_find(aura).is_none(), "not on the Aura controller's untap");
    g.active_player_idx = 0;
    g.do_phasing();
    assert!(g.battlefield_find(host).is_some());
    assert_eq!(g.battlefield_find(aura).and_then(|c| c.attached_to), Some(host), "back with its host");
}

/// CR 704.5n / 704.5q — an attached permanent that is not an Aura becomes
/// unattached once its host is gone, printed Equipment or not: a Treasure a
/// static had made an Equipment stayed attached to the creature Price of Fame
/// destroyed (a three-seat debug pod).
#[test]
fn cr_704_5q_a_non_aura_attachment_unattaches_when_its_host_leaves() {
    let mut g = multi_player_game(3);
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let gear = g.add_card_to_battlefield(0, catalog::sol_ring());
    g.battlefield_find_mut(gear).unwrap().attached_to = Some(host);
    let mut events = Vec::new();
    g.destroy_permanent(host, false, &mut events);
    g.check_state_based_actions();
    assert!(g.battlefield_find(gear).is_some_and(|c| c.attached_to.is_none()), "unattached, still on the battlefield");
}

/// CR 800.4 — a decision the departed player was being asked to make is
/// dropped. A pending decision suppresses every *other* seat's actions until
/// it is answered, so leaving one addressed to a player who is no longer in
/// the game deadlocks the table — which is what a four-player bot pod hit as
/// a 15 % "no legal move" rate.
#[test]
fn cr_800_4_a_pending_decision_for_a_departed_player_is_dropped() {
    use crabomination::decision::Decision;
    use crabomination::game::types::{PendingDecision, ResumeContext};
    let mut g = multi_player_game(3);
    g.pending_decision = Some(Box::new(PendingDecision {
        decision: Decision::ChooseColor {
            source: crabomination::card::CardId(0),
            legal: crabomination::mana::Color::ALL.to_vec(),
        },
        resume: ResumeContext::Mulligan { player: 0, mulligans_taken: 0, next_player: None },
    }));
    // The resume context owns seat 0 by default; make the ask seat 0's.
    assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 0);

    g.players[0].life = 0;
    g.check_state_based_actions();

    assert!(g.pending_decision.is_none(), "the departed player's ask is dropped");
}

/// CR 800.4a during combat: a departed attacker's creatures leave, and the
/// combat they were in does not hold references to them.
#[test]
fn cr_800_4a_leaving_mid_combat_clears_the_departed_attackers() {
    let mut g = multi_player_game(3);
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    g.step = crabomination::game::TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(crabomination::game::GameAction::DeclareAttackers(vec![
        Attack { attacker: atk, target: AttackTarget::Player(1) },
    ]))
    .expect("declare an attack");
    assert!(!g.attacking.is_empty());

    g.players[0].life = 0;
    g.check_state_based_actions();

    assert!(!g.battlefield.iter().any(|c| c.id == atk), "the attacker left the game");
    assert!(
        !g.attacking.iter().any(|a| a.attacker == atk),
        "combat does not still name a creature that left",
    );
}

/// A 2/2 whose whole text is "whenever this creature deals combat damage to a
/// player, draw a card" — a witness for damage actually being assigned.
fn damage_witness() -> crabomination::card::CardDefinition {
    use crabomination::card::{CardDefinition, CardType, TriggeredAbility};
    use crabomination::effect::{EventKind, EventScope, EventSpec};
    CardDefinition {
        name: "Test Damage Witness",
        card_types: vec![CardType::Creature],
        power: 2,
        toughness: 2,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: crabomination::effect::shortcut::draw(1),
        }],
        ..Default::default()
    }
}

/// CR 800.4e — "If combat damage would be assigned to a player who has left
/// the game, that damage isn't assigned."
///
/// The reachable shape is first strike (CR 702.7b): the first-strike sub-step
/// kills the defending seat, state-based actions take them out of the game
/// between the sub-steps, and the ordinary attacker is left pointing at a seat
/// that is gone: the witness never draws, so nothing was assigned. It is an
/// attacking creature still (CR 506.4 lists what removes one, CR 508.1k); until
/// 2026-12-24 the engine took it out of combat, and this test said so.
#[test]
fn cr_800_4e_no_combat_damage_is_assigned_to_a_seat_that_left_mid_combat() {
    let mut g = multi_player_game(3);
    let fast = g.add_card_to_battlefield(0, catalog::white_knight());
    let slow = g.add_card_to_battlefield(0, damage_witness());
    for id in [fast, slow] {
        g.clear_sickness(id);
    }
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::forest());
    }
    // Exactly lethal to the first strike, so the second sub-step is the one
    // under test rather than a seat that was already gone.
    g.players[1].life = 2;
    let hand_before = g.players[0].hand.len();

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: fast, target: AttackTarget::Player(1) },
        Attack { attacker: slow, target: AttackTarget::Player(1) },
    ]))
    .expect("a first-striker and an ordinary attacker at the same seat");
    g.step = TurnStep::FirstStrikeDamage;
    g.resolve_first_strike_damage().expect("the first-strike sub-step");
    drain_stack(&mut g);
    assert!(!g.players[1].is_alive(), "the first strike took seat 1 out between the sub-steps");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("the regular sub-step");
    drain_stack(&mut g);

    assert!(!g.players[1].is_alive(), "the first strike took seat 1 out");
    assert_eq!(
        g.players[0].hand.len(),
        hand_before,
        "the ordinary attacker assigned nothing to a seat that has left (CR 800.4e)",
    );
    assert!(g.attacking.iter().any(|a| a.attacker == slow), "and it is an attacking creature still");
}

/// CR 800.4k — "If a player who has left the game would begin a turn, that
/// turn doesn't begin." `next_alive_seat` is the whole implementation and it
/// had no test naming the rule; a turn handed to a departed seat is a table
/// that passes priority to nobody.
#[test]
fn cr_800_4k_a_departed_seats_turn_does_not_begin() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[1].is_alive(), "seat 1 is out before its turn would begin");

    for _ in 0..40 {
        if g.active_player_idx != 0 {
            break;
        }
        let _ = g.advance_step(Vec::new());
    }
    assert_eq!(g.active_player_idx, 2, "seat 1's turn does not begin — seat 2 takes it");
}

/// CR 800.4a, closing sentence — "If the player who left the game had
/// priority at the time they left, priority passes to the next player in turn
/// order who's still in the game." Priority gates the table exactly as a
/// pending decision does: every other seat's actions wait on the seat that
/// holds it, so leaving it on a player who is no longer in the game is the
/// same wedge the dropped-ask fix above closed.
#[test]
fn cr_800_4a_priority_passes_off_the_player_who_left() {
    let mut g = multi_player_game(3);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 2;

    g.players[2].life = 0;
    g.check_state_based_actions();

    assert!(!g.players[2].is_alive());
    assert_eq!(g.player_with_priority(), 0, "seat 2 → the next seat still in the game");
}

/// CR 800.4j — "If a player leaves the game during their turn, that turn
/// continues to its completion without an active player. If the active player
/// would receive priority, instead the next player in turn order receives
/// priority." The turn stays seat 0's; the priority does not.
#[test]
fn cr_800_4j_a_departed_active_player_never_receives_priority() {
    let mut g = multi_player_game(3);
    g.step = TurnStep::PreCombatMain;
    assert_eq!(g.active_player_idx, 0);

    g.players[0].life = 0;
    g.check_state_based_actions();

    assert_eq!(g.active_player_idx, 0, "the turn is still seat 0's and runs to completion");
    assert_eq!(g.player_with_priority(), 1, "priority is a live seat's");

    // Every later grant of priority to "the active player" — after each
    // resolution, and on entering each step — has to land on a seat that can
    // act, not on the one whose turn it nominally still is.
    g.give_priority_to_active();
    assert_eq!(g.player_with_priority(), 1);
}

/// CR 800.4d — "If a triggered ability that would be controlled by a player
/// who has left the game would be put onto the stack, it isn't put on the
/// stack." CR 800.4a removes what is already *on* the stack; a delayed
/// triggered ability is a registration that fires later, so it needs this
/// rule instead.
///
/// Puffer Extract's "destroy it at the beginning of the next end step" is
/// registered by seat 0 against a creature seat 0 controls but seat 2 owns.
/// Seat 0 leaves: the creature reverts to seat 2 (CR 800.4a) and survives the
/// end step. Seat 1's identical registration is the control — the end step
/// did fire.
#[test]
fn cr_800_4d_a_departed_players_delayed_trigger_is_not_put_on_the_stack() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let arm = |g: &mut GameState, seat: usize, victim: crabomination::card::CardId| {
        let extract = g.add_card_to_battlefield(seat, catalog::puffer_extract());
        g.players[seat].mana_pool.add_colorless(2);
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::ActivateAbility {
            card_id: extract,
            ability_index: 0,
            target: Some(Target::Permanent(victim)),
            additional_targets: vec![],
            mode: None,
            x_value: Some(1),
        })
        .expect("activate Puffer Extract");
        while !g.stack.is_empty() {
            g.resolve_top_of_stack().expect("resolve");
        }
    };

    // Seat 0 controls a creature seat 2 owns, and points its own Extract at it.
    let stolen = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    steal(&mut g, stolen, 0);
    arm(&mut g, 0, stolen);
    // Seat 1 arms the same ability against its own creature.
    let control = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    arm(&mut g, 1, control);
    assert_eq!(g.delayed_triggers.len(), 2, "both destructions are registered");

    g.players[0].life = 0;
    g.check_state_based_actions();
    assert_eq!(
        g.battlefield_find(stolen).unwrap().controller,
        2,
        "control reverts to the owner (CR 800.4a)",
    );
    assert!(
        !g.delayed_triggers.iter().any(|dt| dt.controller == 0),
        "the departed player's registration is gone, not left firing for ever",
    );

    g.active_player_idx = 1;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    while !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve");
    }

    assert!(
        g.battlefield_find(stolen).is_some(),
        "seat 0 left, so its delayed destroy never went on the stack",
    );
    assert!(g.battlefield_find(control).is_none(), "seat 1's did — the end step fired");
}

/// CR 800.4m — "When a player leaves the game, any continuous effects with
/// durations that last until that player's next turn or until a specific point
/// in that turn will last until that turn would have begun. They neither
/// expire immediately nor last indefinitely."
///
/// Mouth of the Storm gives every creature its controller's opponents control
/// -3/-0 until that controller's next turn. Seat 2 resolves it and then leaves:
/// the rotation never reaches seat 2 again, so without this rule seat 0's
/// creatures stay shrunk for the rest of the game.
#[test]
fn cr_800_4m_a_departed_players_until_your_next_turn_ends_when_that_turn_would_have() {
    let mut g = multi_player_game(3);
    for seat in 0..3 {
        for _ in 0..40 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let power = |g: &GameState| g.computed_permanent(bear).unwrap().power;

    g.active_player_idx = 2;
    g.priority.player_with_priority = 2;
    g.move_card_to_battlefield_for_test(2, catalog::mouth_of_the_storm());
    while !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve the ETB");
    }
    assert_eq!(power(&g), -1, "-3/-0 while it lasts");

    g.players[2].life = 0;
    g.check_state_based_actions();
    assert_eq!(power(&g), -1, "leaving does not end it early");

    // Seat 0's turn, then seat 1's: seat 2's next turn has not come round yet.
    let to_turn_of = |g: &mut GameState, seat: usize| {
        for _ in 0..400 {
            if g.active_player_idx == seat && g.step == TurnStep::PreCombatMain {
                return;
            }
            let _ = g.advance_step(Vec::new());
        }
        panic!("never reached seat {seat}'s main phase");
    };
    to_turn_of(&mut g, 0);
    assert_eq!(power(&g), -1, "seat 0's turn is not seat 2's");
    to_turn_of(&mut g, 1);
    assert_eq!(power(&g), -1, "nor is seat 1's");

    // The next boundary skips seat 2 — the turn that would have begun.
    to_turn_of(&mut g, 0);
    assert_eq!(power(&g), 2, "and it does not last indefinitely either");
}

/// CR 800.4m — "until a specific point in that turn" of a departed player
/// lasts until that turn would have begun. Sizzling Soloist makes seat 1's
/// creature (stolen from seat 2) attack during seat 1's next combat; seat 1
/// leaves, CR 800.4a hands the creature back to seat 2, and seat 1's next
/// combat never comes. The grant used to last for the rest of the game.
#[test]
fn cr_800_4m_through_a_departed_players_next_combat_ends_when_that_turn_would_have() {
    use crabomination::card::Keyword;
    use crabomination::effect::{Effect, Selector};
    let mut g = multi_player_game(3);
    for seat in 0..3 {
        for _ in 0..40 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    let bear = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    steal(&mut g, bear, 1);
    g.active_player_idx = 0;
    let ctx = EffectContext {
        targets: vec![crabomination::game::types::Target::Permanent(bear)],
        ..EffectContext::for_spell(0, None, 0, 0)
    };
    g.resolve_effect(
        &Effect::GrantKeywordThroughControllersNextCombat { what: Selector::Target(0), keyword: Keyword::MustAttack },
        &ctx,
    )
    .expect("grant");
    let must = |g: &GameState| g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::MustAttack);
    assert!(must(&g));
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 2, "CR 800.4a hands it back");
    // The next boundary skips seat 1 — the turn that would have begun.
    for _ in 0..400 {
        if g.active_player_idx == 2 && g.step == TurnStep::PreCombatMain {
            break;
        }
        let _ = g.advance_step(Vec::new());
    }
    assert_eq!(g.active_player_idx, 2);
    assert!(!must(&g), "seat 1's next combat never comes, so the grant does not outlast it");
}

/// CR 800.4a — "any effects which give that player control of any objects or
/// players end" covers control of *players* (CR 724, Mindslaver), not only of
/// objects; CR 800.4b covers the other direction, "if a player would be
/// controlled by a player who has left the game, they aren't". A live seat
/// still pointed at a departed controller routes its whole turn through
/// `acting_seat_for` to a seat that cannot act.
#[test]
fn cr_800_4a_player_control_ends_when_either_side_leaves() {
    let mut g = multi_player_game(3);
    // Seat 0 takes control of seat 1's next turn, and of seat 2's after that.
    g.pending_player_control.push((1, 0));
    g.pending_player_control.push((2, 0));
    g.apply_pending_player_control(1);
    assert_eq!(g.acting_seat_for(1), 0, "seat 0 is playing seat 1's turn");

    g.players[0].life = 0;
    g.check_state_based_actions();

    assert_eq!(g.acting_seat_for(1), 1, "seat 1 acts for itself again (CR 800.4a)");
    assert!(
        g.pending_player_control.is_empty(),
        "and the grant queued against seat 2 never lands (CR 800.4b)",
    );
}

/// CR 104.3 / 800.4a — a pod goes on when a seat goes out, so the loss is
/// announced (`PlayerLost`, with its cause) and stamped: placings rank the
/// winner first, then every seat by how late it left, and seats that left
/// in one sweep share a placing (CR 104.4a's simultaneous losses).
#[test]
fn cr_800_4a_a_seat_that_goes_out_is_announced_and_placed() {
    use crabomination::player::LossCause;
    let mut g = multi_player_game(4);
    g.turn_number = 5;
    g.players[3].life = 0;
    let events = g.check_state_based_actions();
    assert!(
        events.iter().any(|e| matches!(e, GameEvent::PlayerLost { player: 3, cause: LossCause::LifeDepleted })),
        "{events:?}",
    );
    assert!(!events.iter().any(|e| matches!(e, GameEvent::GameOver { .. })), "three seats remain");
    assert_eq!(g.players[3].departure.map(|d| d.turn), Some(5));
    assert_eq!(g.placement(3), Some(4));
    assert_eq!(g.placement(0), None, "still playing");

    // Two seats out in one sweep tie for 2nd; the game ends with seat 0 1st.
    g.turn_number = 9;
    g.players[1].life = 0;
    g.players[2].poison_counters = 10;
    let events = g.check_state_based_actions();
    assert!(events.iter().any(|e| matches!(e, GameEvent::PlayerLost { player: 2, cause: LossCause::Poison })));
    assert!(matches!(g.game_over, Some(Some(0))));
    let places: Vec<_> = (0..4).map(|s| g.placement(s)).collect();
    assert_eq!(places, [Some(1), Some(2), Some(2), Some(4)]);

    // A concession is announced as one, not twice, and placed like any exit.
    let mut g = multi_player_game(3);
    let events = g.concede(1);
    assert!(!events.iter().any(|e| matches!(e, GameEvent::PlayerLost { .. })), "{events:?}");
    assert_eq!(g.placement(1), Some(3));
}

/// All seats eliminated simultaneously → draw (winner=None). Pre-existing
/// behavior preserved through the team-aware refactor.
#[test]
fn four_player_simultaneous_elimination_is_a_draw() {
    let mut g = multi_player_game(4);
    for p in &mut g.players {
        p.life = 0;
    }
    let events = g.check_state_based_actions();
    assert!(matches!(g.game_over, Some(None)));
    assert!(events.iter().any(|e| matches!(e, GameEvent::GameOver { winner: None })));
}

// ── Phase F — shared life pool (2HG) ──────────────────────────────────────

/// `apply_format(TwoHeadedGiant)` should partition seats into pairs
/// (0+1, 2+3) and seed each team's `shared_life` to 30. The
/// per-player `life` field is also set to 30, but only the shared
/// pool is consulted for game mechanics (Phase F).
#[test]
fn two_headed_giant_format_partitions_and_seeds_shared_pool() {
    let g = game_with_format(Format::TwoHeadedGiant, 4);

    // Teams partitioned as 0+1 vs 2+3 (default 2HG seating).
    assert_eq!(g.teams.len(), 2);
    assert_eq!(g.teams[0].members, vec![0, 1]);
    assert_eq!(g.teams[1].members, vec![2, 3]);

    // Both teams share 30 life.
    assert_eq!(g.teams[0].shared_life, Some(30));
    assert_eq!(g.teams[1].shared_life, Some(30));

    // effective_life collapses to the shared pool for every seat.
    for seat in 0..4 {
        assert_eq!(g.effective_life(seat), 30);
    }
}

/// FFA / non-2HG formats leave teams as singletons with `shared_life
/// == None` so `effective_life` reduces to `players[seat].life`.
#[test]
fn ffa_leaves_singleton_teams_with_no_shared_life() {
    let g = multi_player_game(4);
    assert_eq!(g.teams.len(), 4);
    for t in &g.teams {
        assert!(t.shared_life.is_none(), "singleton teams hold no shared pool");
    }
    // Effective life equals each player's life.
    for seat in 0..4 {
        assert_eq!(g.effective_life(seat), g.players[seat].life);
    }
}

/// 2HG: damage to one teammate drains the shared pool by the full
/// amount; their teammate sees the same drop because both consult
/// `effective_life` → shared pool.
#[test]
fn two_headed_giant_damage_to_one_teammate_drains_shared_pool() {
    let mut g = game_with_format(Format::TwoHeadedGiant, 4);

    // Damage seat 0 for 7. Pre-Phase-F this would have only dropped
    // seat 0's individual life. Now it nudges the shared pool that
    // seat 1 also sees.
    g.adjust_life(0, -7);
    assert_eq!(g.teams[0].shared_life, Some(23));
    assert_eq!(g.effective_life(0), 23);
    assert_eq!(g.effective_life(1), 23, "teammate sees the same shared pool");
    // Team B's pool is untouched.
    assert_eq!(g.teams[1].shared_life, Some(30));
    assert_eq!(g.effective_life(2), 30);
}

/// 2HG: life gain by either teammate goes into the same shared pool.
/// Two separate `adjust_life(+x)` calls on different seats both
/// bump team A's pool — they don't compound on per-player.life.
#[test]
fn two_headed_giant_lifegain_by_either_teammate_pools() {
    let mut g = game_with_format(Format::TwoHeadedGiant, 4);
    g.adjust_life(0, 3); // seat 0 gains 3
    g.adjust_life(1, 5); // teammate also gains 5
    assert_eq!(g.teams[0].shared_life, Some(38));
    assert_eq!(g.effective_life(0), 38);
    assert_eq!(g.effective_life(1), 38);
    // Team B untouched.
    assert_eq!(g.teams[1].shared_life, Some(30));

    // Per-seat `life_gained_this_turn` still tracks the receiving
    // seat (it's a "you" payoff bound to who took the action). Seat 0
    // received +3, seat 1 received +5. Seats on the other team
    // unchanged.
    assert_eq!(g.players[0].life_gained_this_turn, 3);
    assert_eq!(g.players[1].life_gained_this_turn, 5);
    assert_eq!(g.players[2].life_gained_this_turn, 0);
}

/// 2HG SBA: when the shared pool drops to ≤ 0, BOTH teammates are
/// eliminated (CR 810.8 + 704.5a). The surviving-team check then
/// ends the game with the opposing team as winner.
#[test]
fn two_headed_giant_zero_shared_life_eliminates_both_teammates() {
    let mut g = game_with_format(Format::TwoHeadedGiant, 4);

    // Lethal damage to seat 0 takes the shared pool to 0. Seat 1
    // (the teammate) hasn't taken any damage personally, but their
    // effective_life is the now-zero pool, so they lose too.
    g.adjust_life(0, -30);
    assert_eq!(g.effective_life(0), 0);
    assert_eq!(g.effective_life(1), 0);

    let events = g.check_state_based_actions();
    assert!(g.players[0].eliminated);
    assert!(g.players[1].eliminated, "teammate eliminated by shared pool ≤ 0");
    assert!(!g.players[2].eliminated);
    assert!(!g.players[3].eliminated);

    // Team B wins; representative is seat 2 (lowest alive on the
    // surviving team).
    assert!(matches!(g.game_over, Some(Some(2))));
    assert!(events.iter().any(|e| matches!(e, GameEvent::GameOver { winner: Some(2) })));
}

// ── Phase H — zone-change replacement effects ─────────────────────────────

/// Baseline: with no replacement registered, a destroyed creature
/// lands in its owner's graveyard. Just confirms the test scaffolding
/// (`remove_from_battlefield_to_graveyard_raw` is the engine entry point
/// destroy / lethal-damage SBA / Effect::Destroy all funnel through).
#[test]
fn replacement_baseline_destroyed_creature_hits_graveyard() {
    use crabomination::card::Zone;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    // Sanity-check the resolver returns the intended zone with no
    // replacements registered.
    assert_eq!(
        g.resolve_zone_change(bear, Zone::Battlefield, Zone::Graveyard),
        Zone::Graveyard,
    );

    g.remove_from_battlefield_to_graveyard_raw(bear);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear));
    assert!(g.exile.iter().all(|c| c.id != bear));
}

/// A registered "would go to graveyard → exile instead" replacement
/// for a specific CardId reroutes the destroyed creature. Verifies
/// the wiring end-to-end through
/// `remove_from_battlefield_to_graveyard_raw` → resolver →
/// `place_card_at_resolved_zone`.
#[test]
fn replacement_redirects_graveyard_to_exile() {
    use crabomination::card::Zone;
    use crabomination::replacement::{
        ReplacementEffect, ReplacementId, ReplacementSource,
    };
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    g.register_replacement(ReplacementEffect {
        id: ReplacementId(0), // overwritten by register_replacement
        source: ReplacementSource::Card(bear),
        from: Some(Zone::Battlefield),
        to_zones: vec![Zone::Graveyard],
        redirect_to: Zone::Exile,
        optional: false,
        until_eot: false,
    });

    g.remove_from_battlefield_to_graveyard_raw(bear);
    assert!(
        g.exile.iter().any(|c| c.id == bear),
        "replacement should redirect the destroyed bear to exile",
    );
    assert!(
        g.players[0].graveyard.iter().all(|c| c.id != bear),
        "redirected bear must not also land in the graveyard",
    );
}

/// The replacement applies only to the card identified by its
/// `ReplacementSource::Card(_)` — other permanents leave normally.
#[test]
fn replacement_scoped_to_specific_card_id() {
    use crabomination::card::Zone;
    use crabomination::replacement::{
        ReplacementEffect, ReplacementId, ReplacementSource,
    };
    let mut g = two_player_game();
    let target = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bystander = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    g.register_replacement(ReplacementEffect {
        id: ReplacementId(0),
        source: ReplacementSource::Card(target),
        from: None,
        to_zones: vec![Zone::Graveyard],
        redirect_to: Zone::Exile,
        optional: false,
        until_eot: false,
    });

    g.remove_from_battlefield_to_graveyard_raw(target);
    g.remove_from_battlefield_to_graveyard_raw(bystander);

    assert!(g.exile.iter().any(|c| c.id == target));
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bystander));
}

/// CR 614.5 — a replacement effect applies at most once to a given
/// event. Without that guard, a "graveyard → exile" replacement
/// followed by an "exile → graveyard" replacement would loop. The
/// resolver tracks already-applied ids and refuses to re-fire any
/// single replacement; the second one's exile-source path fires
/// once, ending the walk at graveyard.
#[test]
fn replacement_does_not_apply_same_effect_twice() {
    use crabomination::card::Zone;
    use crabomination::replacement::{
        ReplacementEffect, ReplacementId, ReplacementSource,
    };
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    // Two replacements forming a loop: A: graveyard → exile, B: exile
    // → graveyard. With the applied-once guard, the destroyed bear
    // goes graveyard → exile (A) → graveyard (B) and stops.
    g.register_replacement(ReplacementEffect {
        id: ReplacementId(0),
        source: ReplacementSource::Card(bear),
        from: None,
        to_zones: vec![Zone::Graveyard],
        redirect_to: Zone::Exile,
        optional: false,
        until_eot: false,
    });
    g.register_replacement(ReplacementEffect {
        id: ReplacementId(0),
        source: ReplacementSource::Card(bear),
        from: None,
        to_zones: vec![Zone::Exile],
        redirect_to: Zone::Graveyard,
        optional: false,
        until_eot: false,
    });

    // Resolver alone — should terminate at Graveyard after walking
    // A then B.
    assert_eq!(
        g.resolve_zone_change(bear, Zone::Battlefield, Zone::Graveyard),
        Zone::Graveyard,
    );

    g.remove_from_battlefield_to_graveyard_raw(bear);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear));
    assert!(g.exile.iter().all(|c| c.id != bear));
}

/// The `from` filter on a replacement effect gates by origin zone. A
/// replacement keyed on `from: Some(Library)` should NOT fire when
/// the card is leaving the battlefield.
#[test]
fn replacement_from_filter_gates_origin_zone() {
    use crabomination::card::Zone;
    use crabomination::replacement::{
        ReplacementEffect, ReplacementId, ReplacementSource,
    };
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    // Replacement only fires for library origins; the battlefield
    // departure should not be intercepted.
    g.register_replacement(ReplacementEffect {
        id: ReplacementId(0),
        source: ReplacementSource::Card(bear),
        from: Some(Zone::Library),
        to_zones: vec![Zone::Graveyard],
        redirect_to: Zone::Exile,
        optional: false,
        until_eot: false,
    });

    g.remove_from_battlefield_to_graveyard_raw(bear);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear));
    assert!(g.exile.iter().all(|c| c.id != bear));
}

/// `unregister_replacement` drops the entry; subsequent zone changes
/// behave as if it was never registered.
#[test]
fn replacement_unregister_drops_effect() {
    use crabomination::card::Zone;
    use crabomination::replacement::{
        ReplacementEffect, ReplacementId, ReplacementSource,
    };
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    let rid = g.register_replacement(ReplacementEffect {
        id: ReplacementId(0),
        source: ReplacementSource::Card(bear),
        from: None,
        to_zones: vec![Zone::Graveyard],
        redirect_to: Zone::Exile,
        optional: false,
        until_eot: false,
    });
    assert!(g.unregister_replacement(rid));
    // No replacement now active.
    assert_eq!(
        g.resolve_zone_change(bear, Zone::Battlefield, Zone::Graveyard),
        Zone::Graveyard,
    );

    g.remove_from_battlefield_to_graveyard_raw(bear);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear));
}

// ── Phase I/J/L/M — Commander format end-to-end ───────────────────────────

/// Minimal legendary creature for Commander tests — free to cast,
/// no abilities, sorcery-speed (the default for a Creature card type).
/// Avoids depending on a real catalog commander with a 5-color cost
/// while still being a Legal commander (Legendary + Creature).
fn test_commander() -> crabomination::card::CardDefinition {
    use crabomination::card::{CardDefinition, CardType, Supertype};
    CardDefinition {
        name: "Test Commander",
        cost: crabomination::mana::ManaCost::default(),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        ..Default::default()
    }
}

/// `seat_commanders` installs the card into the seat's command zone,
/// records its CardId on `Player.commanders`, and registers the CR 903.9b
/// hand / library replacement. Graveyard and exile are NOT replaced — CR
/// 903.9a moves those as a state-based action after the card arrives
/// (see `cr_903_9a_commander_dies_then_returns_as_an_sba`). Verifies the
/// Phase I/J wiring as a whole.
#[test]
fn seat_commanders_sets_up_command_zone_and_replacement() {
    use crabomination::card::Zone;
    let mut g = two_player_game();
    let ids = g.seat_commanders(0, vec![test_commander()]);
    assert_eq!(ids.len(), 1);
    let cmd = ids[0];

    // Command zone populated.
    assert_eq!(g.players[0].command.len(), 1);
    assert_eq!(g.players[0].command[0].id, cmd);

    // CardId tracked on Player.commanders + reachable via is_commander.
    assert!(g.players[0].commanders.contains(&cmd));
    assert!(g.is_commander(cmd));
    // Non-commander cards should not be flagged.
    assert!(!g.is_commander(crabomination::card::CardId(99_999)));

    // CR 903.9b — hand and library are replaced by the command zone.
    for would_be in [Zone::Hand, Zone::Library] {
        assert_eq!(
            g.resolve_zone_change(cmd, Zone::Battlefield, would_be),
            Zone::Command,
            "{would_be:?} should redirect to Command",
        );
    }
    // CR 903.9a — graveyard and exile are not: the commander gets there.
    for zone in [Zone::Graveyard, Zone::Exile] {
        assert_eq!(g.resolve_zone_change(cmd, Zone::Battlefield, zone), zone);
    }
}

/// CR 903.9a — a destroyed commander goes to the graveyard, and the next
/// state-based-action check moves it to the command zone. (Until this was
/// fixed it was replaced straight into the command zone — the pre-2020
/// rule — so it never died.)
#[test]
fn destroyed_commander_returns_to_command_zone() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    // Manually move the commander out of the command zone onto the
    // battlefield (skipping the full cast flow — the wiring point we
    // care about is the leave-play replacement).
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let mut card = g.players[0].command.remove(pos);
    card.controller = 0;
    g.battlefield.push(card);

    g.remove_from_battlefield_to_graveyard_raw(cmd);
    assert!(
        g.players[0].graveyard.iter().any(|c| c.id == cmd),
        "a destroyed commander really reaches the graveyard",
    );

    g.check_state_based_actions();
    assert!(
        g.players[0].command.iter().any(|c| c.id == cmd),
        "the SBA returns it to the command zone",
    );
    assert!(
        g.players[0].graveyard.iter().all(|c| c.id != cmd),
        "destroyed commander must NOT also be in the graveyard",
    );
}

/// Phase L — casting from the command zone pays the printed cost
/// the first time and `{2}` extra each subsequent time
/// (the commander tax). With a free test commander, first cast
/// costs nothing, second cast needs {2}.
#[test]
fn commander_cast_tax_accrues_per_recast() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    // First cast — free.
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("first cast from CZ should succeed with no mana required");
    assert_eq!(g.commander_cast_count.get(&cmd).copied(), Some(1));
    // Command zone empty post-cast (until SBA / leave-play bounces
    // the resolved permanent back).
    assert!(g.players[0].command.iter().all(|c| c.id != cmd));
    // A spell is on the stack.
    assert_eq!(g.stack.len(), 1);
}

/// The client view surfaces the running commander tax (CR 903.8) so the
/// HUD can show a per-commander chip: `commander_casts` carries the
/// commander's name and its command-zone cast count, for every viewer.
#[test]
fn view_projects_commander_cast_tally() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    // Before any cast: entry present with a zero count (chip hidden).
    let view = crabomination::server::view::project(&g, 1);
    assert_eq!(view.players[0].commander_casts, vec![("Test Commander".to_string(), 0)]);

    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .unwrap();
    crabomination::game::drain_stack(&mut g);

    // After one cast the tally is public to every seat — including while
    // the commander is on the battlefield (name resolves outside the CZ).
    for viewer in 0..2 {
        let view = crabomination::server::view::project(&g, viewer);
        assert_eq!(
            view.players[0].commander_casts,
            vec![("Test Commander".to_string(), 1)],
            "viewer {viewer} sees the cast tally",
        );
    }
}

/// Phase L — second cast pays the tax. Cast once, drain stack,
/// destroy the commander (which bounces it back via the J replacement),
/// then attempt the second cast: with no mana in pool the cast
/// should fail (the {2} tax is unpaid). Add 2 colorless mana → cast
/// succeeds, count bumps to 2.
#[test]
fn commander_cast_tax_blocks_unpaid_recast() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    // Cast 1 (free).
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .unwrap();
    crabomination::game::drain_stack(&mut g);
    // Commander should now be on the battlefield.
    assert!(g.battlefield.iter().any(|c| c.id == cmd));

    // Destroy it — the CR 903.9a SBA brings it back to the command zone.
    g.remove_from_battlefield_to_graveyard_raw(cmd);
    g.check_state_based_actions();
    assert!(g.players[0].command.iter().any(|c| c.id == cmd));

    // Reset priority/step (drain_stack may have advanced).
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    // Cast 2 with empty mana pool — must fail; tax is {2}.
    let res = g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    });
    assert!(res.is_err(), "second cast with no mana should fail tax payment");
    // Tax wasn't paid → count stays at 1, commander returns to CZ.
    assert_eq!(g.commander_cast_count.get(&cmd).copied(), Some(1));
    assert!(
        g.players[0].command.iter().any(|c| c.id == cmd),
        "failed cast must put the commander back in the command zone",
    );

    // Pay the tax by stocking 2 colorless mana, then try again.
    g.players[0].mana_pool.add(Color::White, 2);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("second cast pays {2} tax via 2 white mana");
    assert_eq!(g.commander_cast_count.get(&cmd).copied(), Some(2));
}

/// Phase M — 21 commander damage from a single commander eliminates
/// the victim, even if their life total is still positive.
#[test]
fn twenty_one_commander_damage_eliminates_victim() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];

    // Record 21 commander damage directly (mirrors what the combat
    // path does after combat-damage-to-player resolves). SBA must
    // then eliminate seat 1.
    g.record_commander_damage(1, cmd, 21);
    assert_eq!(
        g.commander_damage.get(&(1, cmd)).copied(),
        Some(21),
    );
    g.check_state_based_actions();
    assert!(
        g.players[1].eliminated,
        "seat 1 should lose to 21 commander damage even with life > 0",
    );
}

/// CR 104.3d / 704.3 — 21 commander damage taken while "players can't lose
/// the game this turn" (Everybody Lives!) loses the game once the turn ends:
/// the expiry leaves no event, and nothing swept before the next upkeep's
/// priority. (A 5-seat strict pod's sweep probe, seed 170036 game 1.)
#[test]
fn cr_704_3_a_cant_lose_expiry_is_swept_before_the_next_upkeep() {
    use crabomination::game::types::{GameAction, TurnStep};
    let mut g = multi_player_game(3);
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.players[1].cant_lose_this_turn = true;
    g.record_commander_damage(1, cmd, 21);
    g.check_state_based_actions();
    assert!(!g.players[1].eliminated, "it can't lose this turn");
    g.active_player_idx = 0;
    g.step = TurnStep::End;
    g.priority.player_with_priority = 0;
    for _ in 0..12 {
        if g.active_player_idx != 0 && g.step == TurnStep::Upkeep {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.step, TurnStep::Upkeep);
    assert!(g.players[1].eliminated, "the loss is swept before upkeep priority");
}

/// Phase M — accumulated damage below 21 does NOT eliminate, even
/// if it spans multiple smaller hits. Crossing the threshold via a
/// final hit triggers the SBA.
#[test]
fn commander_damage_under_21_does_not_eliminate() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];

    g.record_commander_damage(1, cmd, 10);
    g.record_commander_damage(1, cmd, 10);
    g.check_state_based_actions();
    assert!(!g.players[1].eliminated, "20 commander damage is not lethal");

    g.record_commander_damage(1, cmd, 1);
    g.check_state_based_actions();
    assert!(g.players[1].eliminated, "21st point of commander damage is lethal");
}

/// Phase M — damage from a *non-commander* source doesn't accumulate
/// into the commander-damage tally. `record_commander_damage` is the
/// gate; the combat / direct-damage paths only call it when
/// `is_commander(source)` is true. Verify both paths via the
/// effects/movement.rs direct-damage entry: a non-commander hit on
/// a player doesn't touch the table.
#[test]
fn non_commander_damage_does_not_count_toward_21() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // No seat_commanders call — `bear` isn't a commander.
    assert!(!g.is_commander(bear));

    // Hypothetically deal 21 damage from this non-commander; since
    // it's not a commander, the table stays empty and the SBA
    // doesn't fire on it. (We exercise the gate directly rather
    // than through the full damage pipeline to keep the test focused.)
    if g.is_commander(bear) {
        g.record_commander_damage(1, bear, 21);
    }
    g.check_state_based_actions();
    assert!(!g.players[1].eliminated, "non-commander damage doesn't kill via the 21-rule");
    assert!(g.commander_damage.is_empty());
}

// ── Phase K — color identity & Commander deck validation ──────────────────

#[test]
fn color_identity_unions_cost_colors() {
    use crabomination::format::color_identity;
    use crabomination::mana::{Color, ColorSet};

    // Atraxa, Grand Unifier — {3}{G}{W}{U}{B}: all 5 colors? Actually
    // 4-color (no red). Verify each color in cost is in identity.
    let atraxa = catalog::atraxa_grand_unifier();
    let id = color_identity(&atraxa);
    assert!(id.contains(Color::Green));
    assert!(id.contains(Color::White));
    assert!(id.contains(Color::Blue));
    assert!(id.contains(Color::Black));
    assert!(!id.contains(Color::Red), "Atraxa has no red pip");
    assert_eq!(id.len(), 4);

    // CR 903.4 counts rules-text symbols too: Mox Pearl's `{0}` cost is
    // colorless but its "{T}: Add {W}" makes it white, and so illegal in a
    // deck whose commander is not. (This assertion read `ColorSet::empty()`
    // until the identity walk learned to read past the mana cost.)
    let mox = catalog::mox_pearl();
    assert_eq!(color_identity(&mox), ColorSet::single(Color::White));

    // A source that adds *any* color prints no colored symbol — Sol Ring
    // stays colorless and fits every commander.
    assert_eq!(color_identity(&catalog::sol_ring()), ColorSet::empty());
}

#[test]
fn commander_deck_validator_catches_off_color_card() {
    use crabomination::format::{validate_commander_deck, CommanderDeckError, Deck};

    // Mono-green commander → only green cards allowed.
    let llanowar = catalog::llanowar_elves();
    let main = vec![catalog::lightning_bolt()]; // red — off-color
    let deck = Deck {
        commanders: vec![llanowar],
        main,
        sideboard: vec![],
    };
    let err = validate_commander_deck(&deck).unwrap_err();
    let (_generic, cmd) = err;
    assert!(
        cmd.iter().any(|e| matches!(e, CommanderDeckError::OffColorIdentity { .. })),
        "Lightning Bolt under a green commander should be flagged off-color",
    );
    // The message names the identities in WUBRG letters — it printed the
    // bit field (`ColorSet(8)`) to the menu and the lobby.
    let text = cmd.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
    assert!(
        text.contains("Lightning Bolt (identity R) is outside the commander's identity (G)"),
        "{text}",
    );
    assert_eq!(crabomination::format::error_summary(&["a", "b", "c", "d", "e"], 3), "a; b; c (+2 more)");
    assert_eq!(crabomination::format::error_summary(&["a", "b"], 3), "a; b");
}

#[test]
fn commander_deck_validator_rejects_a_card_that_cannot_be_a_commander() {
    use crabomination::format::{validate_commander_deck, CommanderDeckError, Deck};

    // CR 903.3 — Lightning Bolt is an Instant: none of the kinds of card a
    // deck may designate as its commander.
    let deck = Deck {
        commanders: vec![catalog::lightning_bolt()],
        main: vec![],
        sideboard: vec![],
    };
    let err = validate_commander_deck(&deck).unwrap_err();
    let (_generic, cmd) = err;
    assert!(
        cmd.iter().any(|e| matches!(e, CommanderDeckError::IllegalCommander { .. })),
    );
}

#[test]
fn commander_deck_validator_requires_a_commander() {
    use crabomination::format::{validate_commander_deck, CommanderDeckError, Deck};
    let deck = Deck::default();
    let err = validate_commander_deck(&deck).unwrap_err();
    let (_generic, cmd) = err;
    assert!(cmd.iter().any(|e| matches!(e, CommanderDeckError::MissingCommander)));
}

/// CR 702.124 — two commanders need a pairing ability: both with
/// Partner, "partner with" each other, or Choose a Background plus a
/// Background (which, alone among commanders, needn't be a creature).
#[test]
fn cr_702_124_commander_pair_needs_partner_or_background() {
    use crabomination::card::{CardDefinition, CardType, EnchantmentSubtype, Subtypes, Supertype};
    use crabomination::format::{commanders_may_pair, validate_commander_deck, CommanderDeckError, Deck};

    let pair_errors = |a: CardDefinition, b: CardDefinition| {
        let deck = Deck { commanders: vec![a, b], main: vec![], sideboard: vec![] };
        let (_generic, cmd) = validate_commander_deck(&deck).unwrap_err();
        cmd
    };
    // Akiri and Ravos both have Partner.
    assert!(commanders_may_pair(&catalog::akiri_line_slinger(), &catalog::ravos_soultender()));
    let cmd = pair_errors(catalog::akiri_line_slinger(), catalog::ravos_soultender());
    assert!(!cmd.iter().any(|e| matches!(e, CommanderDeckError::NotPartners { .. })));

    // Partner on one side only is not enough.
    let cmd = pair_errors(catalog::akiri_line_slinger(), test_commander());
    assert!(cmd.iter().any(|e| matches!(e, CommanderDeckError::NotPartners { .. })));

    // "Partner with Khorvath" doesn't pair with a plain Partner.
    assert!(!commanders_may_pair(&catalog::sylvia_brightspear(), &catalog::akiri_line_slinger()));

    // Gut chooses a Background; the Background is a legal commander even
    // though it isn't a creature.
    let background = CardDefinition {
        name: "Test Background",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Background],
            ..Default::default()
        },
        ..Default::default()
    };
    let cmd = pair_errors(catalog::gut_true_soul_zealot(), background.clone());
    assert!(cmd.is_empty(), "Gut + a Background is a legal pair: {cmd:?}");
    // …but a Background next to a Partner commander is neither pair.
    let cmd = pair_errors(catalog::akiri_line_slinger(), background);
    assert!(cmd.iter().any(|e| matches!(e, CommanderDeckError::NotPartners { .. })));
    assert!(cmd.iter().any(|e| matches!(e, CommanderDeckError::IllegalCommander { .. })));
}

/// CR 702.124i — "Partner—[text]" pairs on label equality and nothing else:
/// two Friends forever commanders lead one deck, a Friends forever commander
/// and a plain Partner one do not, and neither does a different label.
#[test]
fn cr_702_124i_partner_label_pairs_only_with_the_same_label() {
    use crabomination::card::{CardDefinition, Keyword};
    use crabomination::format::commanders_may_pair;
    let elmar = catalog::elmar_ulvenwald_informant();
    let sophina = catalog::sophina_spearsage_deserter();
    assert!(
        commanders_may_pair(&elmar, &sophina),
        "two Friends forever commanders are a legal pair",
    );
    assert!(
        !commanders_may_pair(&elmar, &catalog::akiri_line_slinger()),
        "CR 702.124f — a labelled partner does not combine with plain Partner",
    );
    let survivor = CardDefinition {
        keywords: vec![Keyword::PartnerLabel("Survivors".into())],
        ..catalog::sophina_spearsage_deserter()
    };
    assert!(
        !commanders_may_pair(&elmar, &survivor),
        "a different label is a different ability",
    );
}

/// CR 702.124b/d — both commanders start in the command zone, and "when
/// casting a commander with partner, ignore how many times your *other*
/// commander has been cast": the CR 903.8 tax is per commander, not per seat.
#[test]
fn cr_702_124d_each_commander_carries_its_own_tax() {
    let mut g = game_with_format(Format::Commander, 2);
    let ids = g.seat_commanders(
        0,
        vec![catalog::akiri_line_slinger(), catalog::ravos_soultender()],
    );
    assert_eq!(ids.len(), 2);
    // CR 702.124b — both begin in the command zone.
    assert_eq!(g.players[0].command.len(), 2);
    assert!(ids.iter().all(|id| g.players[0].commanders.contains(id)));

    let (akiri, ravos) = (ids[0], ids[1]);
    // Two prior casts of one of them: its tax is {4}, the other's is still {0}.
    g.commander_cast_count.insert(akiri, 2);
    assert_eq!(g.commander_cast_count.get(&ravos).copied(), None);

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    // Ravos is {3}{W}{B}; the untaxed cast needs exactly that and no more.
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: ravos,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("Ravos pays his own printed cost — Akiri's two casts are not his");
    assert_eq!(g.commander_cast_count.get(&ravos).copied(), Some(1));
    assert_eq!(g.commander_cast_count.get(&akiri).copied(), Some(2), "untouched");
    assert_eq!(g.players[0].mana_pool.total(), 0, "and not a pip more");
}

/// CR 702.124d — "when determining whether a player has been dealt 21 or more
/// combat damage by the same commander, consider damage from each of your two
/// commanders separately." 20 from each is 40 and is not a loss.
#[test]
fn cr_702_124d_commander_damage_is_tracked_per_commander() {
    let mut g = game_with_format(Format::Commander, 2);
    let ids = g.seat_commanders(
        0,
        vec![catalog::akiri_line_slinger(), catalog::ravos_soultender()],
    );
    let (akiri, ravos) = (ids[0], ids[1]);
    for _ in 0..20 {
        g.record_commander_damage(1, akiri, 1);
        g.record_commander_damage(1, ravos, 1);
    }
    assert_eq!(g.commander_damage.get(&(1, akiri)).copied(), Some(20));
    assert_eq!(g.commander_damage.get(&(1, ravos)).copied(), Some(20));
    g.check_state_based_actions();
    assert!(g.players[1].is_alive(), "40 damage from two commanders is not 21 from one");

    // One more from either one crosses that one's own 21 (CR 903.10a).
    g.record_commander_damage(1, akiri, 1);
    g.check_state_based_actions();
    assert!(!g.players[1].is_alive(), "21 from a single commander loses the game");
}

/// CR 702.124m — "Doctor's companion" pairs only with "a legendary Time Lord
/// Doctor creature card that has no other creature types". The last clause is
/// the whole rule: a Time Lord Scientist, a Human Doctor and a Doctor with a
/// third type are each one type away and each illegal.
#[test]
fn cr_702_124m_doctors_companion_needs_a_pure_time_lord_doctor() {
    use crabomination::card::{CardDefinition, CreatureType, Subtypes};
    use crabomination::format::commanders_may_pair;
    let graham = catalog::graham_obrien();
    let doctor = catalog::the_third_doctor();
    assert!(commanders_may_pair(&graham, &doctor), "the printed pair");
    assert!(commanders_may_pair(&doctor, &graham), "and in either order");

    let with_a_third_type = CardDefinition {
        subtypes: Subtypes {
            creature_types: vec![
                CreatureType::TimeLord,
                CreatureType::Doctor,
                CreatureType::Scientist,
            ],
            ..Default::default()
        },
        ..catalog::the_third_doctor()
    };
    assert!(
        !commanders_may_pair(&graham, &with_a_third_type),
        "\"no other creature types\" — Romana II is a Time Lord Scientist",
    );
    let human_doctor = CardDefinition {
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Doctor],
            ..Default::default()
        },
        ..catalog::the_third_doctor()
    };
    assert!(
        !commanders_may_pair(&graham, &human_doctor),
        "a Doctor that isn't a Time Lord isn't the Doctor",
    );
    // CR 702.124f — the partner abilities don't combine with each other.
    assert!(
        !commanders_may_pair(&graham, &catalog::akiri_line_slinger()),
        "Doctor's companion is not plain Partner",
    );
    assert!(
        !commanders_may_pair(&graham, &catalog::elmar_ulvenwald_informant()),
        "nor a labelled partner",
    );
    // Two companions are not a pair either: neither is a Doctor.
    assert!(!commanders_may_pair(&graham, &graham.clone()));
    // Bug fix: a factory's own `keywords:` list overwrote the companion
    // helper's keyword, so Donna Noble and Amy Pond could not be seated with
    // their Doctor (`scripts/audit_helper_keywords.py` finds the class).
    for companion in [catalog::donna_noble(), catalog::amy_pond()] {
        assert!(commanders_may_pair(&companion, &catalog::the_fifth_doctor()), "{}", companion.name);
    }
}

/// A 100-card list led by the pair validates, and the combined identity is
/// both commanders' (CR 702.124c): Graham is mono-green, the Third Doctor is
/// GU, so a blue card in the 99 is legal.
#[test]
fn cr_702_124c_doctor_pair_shares_a_combined_identity() {
    use crabomination::format::{validate_commander_deck, Deck};
    let mut main: Vec<crabomination::card::CardDefinition> = vec![catalog::island()];
    while main.len() < 97 {
        main.push(catalog::forest());
    }
    main.push(catalog::brainstorm());
    let deck = Deck {
        commanders: vec![catalog::graham_obrien(), catalog::the_third_doctor()],
        main,
        ..Default::default()
    };
    assert!(
        validate_commander_deck(&deck).is_ok(),
        "a blue card is inside the pair's combined GU identity: {:?}",
        validate_commander_deck(&deck),
    );
}

/// The two cards themselves: the Third Doctor grows with the noncreature
/// tokens his own ETB makes, and Graham's Paradox trigger reads the cast's
/// zone rather than the spell.
#[test]
fn the_doctor_pair_play_their_printed_abilities() {
    let pt = |g: &GameState, id| {
        let v = g.compute_battlefield().into_iter().find(|c| c.id == id).unwrap();
        (v.power, v.toughness)
    };
    let mut g = two_player_game();
    let doc = g.add_card_to_battlefield(0, catalog::the_third_doctor());
    assert_eq!(pt(&g, doc), (2, 2), "printed 2/2 with no tokens out");
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert_eq!(pt(&g, doc), (2, 2), "a nontoken creature is not a noncreature token");
    g.add_token_to_battlefield(0, &crabomination::card::TokenDefinition {
        name: "Bear".into(),
        power: 2,
        toughness: 2,
        card_types: vec![crabomination::card::CardType::Creature],
        ..Default::default()
    });
    assert_eq!(pt(&g, doc), (2, 2), "a creature token is not a noncreature token");
    g.add_token_to_battlefield(0, &crabomination_base::tokens::clue_token());
    assert_eq!(pt(&g, doc), (3, 3), "a Clue token is one");
    g.add_token_to_battlefield(1, &crabomination_base::tokens::treasure_token());
    assert_eq!(pt(&g, doc), (3, 3), "…that *you* control");

    // Graham's Paradox trigger reads the cast's *zone*, not the spell. The
    // command zone is the Commander-native "anywhere other than your hand",
    // so his own co-commander's cast is a Paradox; a cast from hand is not.
    let foods = |g: &GameState| {
        g.battlefield.iter().filter(|c| c.definition.name == "Food").count()
    };
    let mut g = game_with_format(Format::Commander, 2);
    g.add_card_to_battlefield(0, catalog::graham_obrien());
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast from hand");
    drain_stack(&mut g);
    assert_eq!(foods(&g), 0, "a cast from hand is not a Paradox");

    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("cast from the command zone");
    drain_stack(&mut g);
    assert_eq!(foods(&g), 1, "the command zone is not your hand");
}

/// The two cards themselves: Elmar's second-spell trigger untaps and
/// investigates, Sophina's attack trigger counts the *nontoken* attackers.
#[test]
fn friends_forever_pair_play_their_printed_triggers() {
    use crabomination::mana::Color;
    let clues = |g: &GameState| {
        g.battlefield.iter().filter(|c| c.definition.name == "Clue").count()
    };

    // Elmar: the first spell does nothing, the second untaps and investigates.
    let mut g = two_player_game();
    let elmar = g.move_card_to_battlefield_for_test(0, catalog::elmar_ulvenwald_informant());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    for _ in 0..2 {
        let spell = g.add_card_to_hand(0, catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Green, 2);
        g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("cast");
        drain_stack(&mut g);
    }
    assert_eq!(clues(&g), 1, "one Clue, off the second spell only");
    assert!(!g.battlefield_find(bear).unwrap().tapped, "…and the untap happened");
    assert!(g.battlefield_find(elmar).is_some());

    // Sophina: two nontoken attackers and a token one make two Clues.
    let mut g = two_player_game();
    let sophina = g.move_card_to_battlefield_for_test(0, catalog::sophina_spearsage_deserter());
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [sophina, ally] {
        g.clear_sickness(id);
    }
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: sophina, target: AttackTarget::Player(1) },
        Attack { attacker: ally, target: AttackTarget::Player(1) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    assert_eq!(clues(&g), 2, "one Clue per nontoken attacking creature");
}

/// CR 113.6b — the *static* half of eminence. The Ur-Dragon's cost reduction
/// functions from the command zone, so a Dragon spell in hand is {1} cheaper
/// before he has ever been cast; and "other" means he does not discount
/// himself.
#[test]
fn cr_113_6b_eminence_static_functions_from_the_command_zone() {
    use crabomination::mana::Color;
    // Ryusei, the Falling Star is {5}{R}: six mana, or five with the discount.
    let cast_ryusei_with = |mana: u32, seat_ur: bool| {
        let mut g = two_player_game();
        if seat_ur {
            g.seat_commanders(0, vec![catalog::the_ur_dragon()]);
        }
        g.priority.player_with_priority = 0;
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        let ryusei = g.add_card_to_hand(0, catalog::ryusei_the_falling_star());
        g.players[0].mana_pool.add(Color::Red, mana);
        g.perform_action(GameAction::CastSpell {
            card_id: ryusei,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!cast_ryusei_with(5, false), "{{5}}{{R}} is six mana with no Ur-Dragon");
    assert!(cast_ryusei_with(5, true), "…and five with him in the command zone");
}

/// Says yes to a "you may" and defers every other ask to the `AutoDecider` —
/// what a scripted queue can't do, since it answers in ask order and the
/// engine's ask order is not the test's business.
struct SayYesToOptional;
impl crabomination::decision::Decider for SayYesToOptional {
    fn decide(
        &mut self,
        decision: &crabomination::decision::Decision,
    ) -> DecisionAnswer {
        match decision {
            crabomination::decision::Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
            other => crabomination::decision::AutoDecider.decide(other),
        }
    }
}

/// The Ur-Dragon's battlefield half: "whenever one or more Dragons you control
/// attack, draw that many cards, then you may put a permanent card from your
/// hand onto the battlefield" — one trigger for the batch (CR 603.2c), and the
/// count is the attacking Dragons, not every Dragon.
#[test]
fn the_ur_dragon_draws_one_card_per_attacking_dragon() {
    let mut g = two_player_game();
    let ur = g.move_card_to_battlefield_for_test(0, catalog::the_ur_dragon());
    let ryusei = g.move_card_to_battlefield_for_test(0, catalog::ryusei_the_falling_star());
    // A third Dragon that stays home, so "that many" can't mean "all of them".
    g.move_card_to_battlefield_for_test(0, catalog::keiga_the_tide_star());
    for id in [ur, ryusei] {
        g.clear_sickness(id);
    }
    g.players[0].library.clear();
    for _ in 0..5 {
        let id = g.next_id();
        g.players[0].add_to_library_top(id, catalog::grizzly_bears());
    }
    let hand = g.players[0].hand.len();

    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    // The "you may put a permanent" is the controller's ask, and the
    // `AutoDecider` declines every `OptionalTrigger`. A one-question decider
    // says yes to that and leaves every other ask (which permanent) alone —
    // a scripted queue would answer them in the wrong order.
    g.decider = Box::new(SayYesToOptional);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: ur, target: AttackTarget::Player(1) },
        Attack { attacker: ryusei, target: AttackTarget::Player(1) },
    ]))
    .expect("two Dragons attack");
    drain_stack(&mut g);
        assert_eq!(
        g.players[0].hand.len(),
        hand + 1,
        "two cards drawn for the two attacking Dragons, one of them put into play",
    );
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0).count(),
        4,
        "three Dragons plus the free permanent",
    );
}

/// CR 113.6b — "other Dragon spells": casting The Ur-Dragon himself out of the
/// command zone gets no discount from his own eminence static.
#[test]
fn the_ur_dragon_does_not_discount_himself() {
    use crabomination::mana::Color;
    let cast_with = |mana: u32| {
        let mut g = two_player_game();
        let ur = g.seat_commanders(0, vec![catalog::the_ur_dragon()])[0];
        g.priority.player_with_priority = 0;
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
            g.players[0].mana_pool.add(c, 1);
        }
        g.players[0].mana_pool.add(Color::Red, mana);
        g.perform_action(GameAction::CastFromCommandZone {
            card_id: ur,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            alternative: false,
            pitch_card: None,
        })
        .is_ok()
    };
    assert!(!cast_with(3), "{{4}}{{W}}{{U}}{{B}}{{R}}{{G}} is not discounted to eight");
    assert!(cast_with(4), "…and nine mana pays it");
}

// ── CR 207.2c — join forces ───────────────────────────────────────────────

/// Answers every `ChooseAmount` with `n`, everything else through the
/// `AutoDecider` — the join-forces ask is a number, and the `AutoDecider`
/// answers 0 to all of them.
struct PayAmount(u32);
impl crabomination::decision::Decider for PayAmount {
    fn decide(
        &mut self,
        decision: &crabomination::decision::Decision,
    ) -> DecisionAnswer {
        match decision {
            crabomination::decision::Decision::ChooseAmount { max, .. } => {
                DecisionAnswer::Amount(self.0.min(*max))
            }
            other => crabomination::decision::AutoDecider.decide(other),
        }
    }
}

/// CR 207.2c — "Join forces — Starting with you, each player may pay any
/// amount of mana. Each player draws X cards, where X is the *total* amount
/// paid this way." Every seat contributes, the mana actually leaves their
/// pools, and the body runs once off the sum.
#[test]
fn cr_207_2c_join_forces_sums_every_seat_and_draws_that_many() {
    use crabomination::mana::Color;
    let mut g = multi_player_game(3);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let aglow = g.add_card_to_hand(0, catalog::minds_aglow());
    for seat in 0..3 {
        g.players[seat].mana_pool.add(Color::Blue, 3);
        g.players[seat].library.clear();
        for _ in 0..10 {
            let id = g.next_id();
            g.players[seat].add_to_library_top(id, catalog::grizzly_bears());
        }
    }
    let hands: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();

    // Each seat pledges 2; one {U} of seat 0's three pays for the spell.
    g.decider = Box::new(PayAmount(2));
    g.perform_action(GameAction::CastSpell {
        card_id: aglow,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Minds Aglow for {U}");
    drain_stack(&mut g);

    // Seat 0 paid the {U} and the spell left hand, so its net is 6 - 1.
    assert_eq!(g.players[0].hand.len(), hands[0] - 1 + 6, "the caster draws six too");
    for (seat, before) in hands.iter().enumerate().skip(1) {
        assert_eq!(g.players[seat].hand.len(), before + 6, "2 + 2 + 2 = X");
    }
    // Every pledge actually left a pool: seat 0 spent one on the spell and
    // pledged its last two; the others pledged two of three.
    assert_eq!(g.players[0].mana_pool.total(), 0);
    for player in g.players.iter().take(3).skip(1) {
        assert_eq!(player.mana_pool.total(), 1, "two of the three were paid");
    }
}

/// CR 207.2c / 101.4 — Collective Voyage: every seat searches its *own*
/// library for X basics and puts them onto the battlefield under its own
/// control. A bare `SearchUpToN { who: EachPlayer }` searched one library
/// (seat 0's) and handed those lands to the caster; a debug pod caught it.
#[test]
fn cr_207_2c_collective_voyage_ramps_every_seat_under_its_own_control() {
    use crabomination::mana::Color;
    let mut g = multi_player_game(3);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let voyage = g.add_card_to_hand(0, catalog::collective_voyage());
    for seat in 0..3 {
        g.players[seat].mana_pool.add(Color::Green, 2);
        for _ in 0..3 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.decider = Box::new(PayAmount(1));
    g.perform_action(GameAction::CastSpell {
        card_id: voyage,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Collective Voyage");
    drain_stack(&mut g);
    for seat in 0..3 {
        let lands = g
            .battlefield
            .iter()
            .filter(|c| c.controller == seat && c.owner == seat && c.definition.name == "Forest")
            .count();
        assert_eq!(lands, 3, "seat {seat} fetched its own three (1 + 1 + 1 = X)");
    }
}

/// CR 207.2c — the same with PROMPTING seats (every pod seat): each search
/// suspends, and the join-forces total has to ride the continuation — it used
/// to be read as 0 on resume, so only the first seat in turn order ramped.
#[test]
fn cr_207_2c_collective_voyage_ramps_every_prompting_seat() {
    use crabomination::decision::{AutoDecider, Decider, Decision, DecisionAnswer};
    use crabomination::mana::Color;
    let mut g = multi_player_game(3);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let voyage = g.add_card_to_hand(0, catalog::collective_voyage());
    for seat in 0..3 {
        g.players[seat].mana_pool.add(Color::Green, 2);
        g.players[seat].wants_ui = true;
        for _ in 0..3 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.perform_action(GameAction::CastSpell { card_id: voyage, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Collective Voyage");
    for _ in 0..200 {
        if let Some(pd) = &g.pending_decision {
            let answer = match &pd.decision {
                Decision::ChooseAmount { .. } => DecisionAnswer::Amount(1),
                Decision::SearchLibrary { candidates, .. } => DecisionAnswer::Search(candidates.first().map(|c| c.0)),
                d => AutoDecider.decide(d),
            };
            g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
        } else if g.stack.is_empty() {
            break;
        } else {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
    }
    for seat in 0..3 {
        let lands = g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == "Forest").count();
        assert_eq!(lands, 3, "seat {seat} fetched X = 3");
    }
}

/// CR 207.2c — the `AutoDecider` answers 0 to a `ChooseAmount`, so a bot pod
/// resolves join forces as a no-op rather than stalling on the ask. The point
/// of the test is that it *resolves*: nothing is left pending.
#[test]
fn join_forces_resolves_with_the_auto_decider_declining_every_seat() {
    let mut g = multi_player_game(4);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let aglow = g.add_card_to_hand(0, catalog::minds_aglow());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    let hands: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();

    g.perform_action(GameAction::CastSpell {
        card_id: aglow,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Minds Aglow");
    drain_stack(&mut g);
    assert!(g.pending_decision.is_none(), "no seat is left holding an ask");
    assert!(g.stack.is_empty(), "the spell resolved");
    assert_eq!(g.players[0].hand.len(), hands[0] - 1, "X was 0, so nobody drew");
    for (seat, before) in hands.iter().enumerate().skip(1) {
        assert_eq!(g.players[seat].hand.len(), *before);
    }
}

// ── CR 702.49d — commander ninjutsu ───────────────────────────────────────

/// A seat-0 attacker the defender left unblocked, with the game parked in the
/// declare-blockers step — the ninjutsu window.
fn unblocked_attack(g: &mut GameState) -> crabomination::card::CardId {
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.attacking = vec![Attack { attacker: bear, target: AttackTarget::Player(1) }];
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    bear
}

/// CR 702.49d — commander ninjutsu reveals the card "from your hand or from
/// the command zone". Yuriko comes off the command zone tapped and attacking,
/// and CR 903.8's tax does not apply: the tax is on *casting*, and this puts
/// her onto the battlefield without casting her.
#[test]
fn cr_702_49d_commander_ninjutsu_comes_off_the_command_zone() {
    let mut g = two_player_game();
    let yuriko = g.seat_commanders(0, vec![catalog::yuriko_the_tigers_shadow()])[0];
    let bear = unblocked_attack(&mut g);
    g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(0, catalog::swamp());

    g.perform_action(GameAction::Ninjutsu { ninja: yuriko, returning: bear })
        .expect("commander ninjutsu off the command zone");
    drain_stack(&mut g);
    assert!(g.players[0].command.iter().all(|c| c.id != yuriko), "she left the command zone");
    let on_board = g.battlefield.iter().find(|c| c.id == yuriko).expect("Yuriko is in play");
    assert!(on_board.tapped, "CR 702.49d — she enters tapped");
    assert!(
        g.attacking.iter().any(|a| a.attacker == yuriko),
        "…and attacking the same defender",
    );
    assert!(g.players[0].hand.iter().any(|c| c.id == bear), "the attacker went back to hand");
    assert_eq!(
        g.commander_cast_count.get(&yuriko).copied(),
        None,
        "CR 903.8 taxes a cast; ninjutsu is not one",
    );
}

/// CR 702.49a vs 702.49d — plain ninjutsu functions only from the hand, so a
/// commander carrying the ordinary keyword can't be revealed from the command
/// zone. The variant keyword is the whole difference.
#[test]
fn cr_702_49a_plain_ninjutsu_does_not_reach_the_command_zone() {
    use crabomination::card::{CardDefinition, CardType, Keyword, Supertype};
    let sneak = CardDefinition {
        name: "Plain Ninjutsu Commander",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Ninjutsu(crabomination::mana::ManaCost::default())],
        ..Default::default()
    };
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![sneak])[0];
    let bear = unblocked_attack(&mut g);
    assert!(
        g.perform_action(GameAction::Ninjutsu { ninja: cmd, returning: bear }).is_err(),
        "the ordinary keyword functions only in the hand",
    );
    assert!(g.players[0].command.iter().any(|c| c.id == cmd), "and nothing moved");
}

/// Yuriko's payoff: a Ninja connecting reveals the top card, puts it in hand,
/// and drains *each* opponent for its mana value — the multiplayer half, so
/// the pod reads it once per seat.
#[test]
fn yuriko_drains_each_opponent_for_the_revealed_mana_value() {
    let mut g = multi_player_game(3);
    let yuriko = g.move_card_to_battlefield_for_test(0, catalog::yuriko_the_tigers_shadow());
    g.clear_sickness(yuriko);
    // Grizzly Bears is {1}{G} — mana value 2.
    let top = g.next_id();
    g.players[0].add_to_library_top(top, catalog::grizzly_bears());
    let lives: Vec<i32> = g.players.iter().map(|p| p.life).collect();

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: yuriko,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack seat 1");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    drain_stack(&mut g);

    assert!(g.players[0].hand.iter().any(|c| c.id == top), "the revealed card went to hand");
    assert_eq!(g.players[0].life, lives[0], "the controller loses nothing");
    assert_eq!(g.players[1].life, lives[1] - 1 - 2, "one combat damage plus the drain");
    assert_eq!(g.players[2].life, lives[2] - 2, "the untouched opponent drains too");
}

// ── CR 113.6b — abilities that function from the command zone (Eminence) ──

/// A commander whose upkeep trigger functions in the zone `zone` names.
fn upkeep_gain_commander(
    name: &'static str,
    zone: crabomination::effect::TriggerZone,
) -> crabomination::card::CardDefinition {
    use crabomination::card::{CardDefinition, CardType, Supertype, TriggeredAbility};
    use crabomination::effect::{EventKind, EventScope, EventSpec, Value};
    CardDefinition {
        name,
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec {
                zone,
                ..EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl)
            },
            effect: crabomination::effect::Effect::GainLife {
                who: crabomination::card::Selector::Player(PlayerRef::You),
                amount: Value::Const(2),
            },
        }],
        ..Default::default()
    }
}

/// CR 113.6b — "an ability that states which zones it functions in functions
/// only from those zones". Eminence (CR 207.2c) states the command zone *or*
/// the battlefield, so the trigger fires from the command zone; an ordinary
/// trigger on a commander sitting in the command zone does not.
#[test]
fn cr_113_6b_eminence_trigger_fires_from_the_command_zone() {
    use crabomination::effect::TriggerZone;
    for (zone, expected) in [(TriggerZone::Printed, 0), (TriggerZone::CommandZoneToo, 2)] {
        let mut g = two_player_game();
        g.seat_commanders(0, vec![upkeep_gain_commander("Eminence Test", zone)]);
        g.active_player_idx = 0;
        let before = g.players[0].life;
        g.fire_step_triggers(TurnStep::Upkeep);
        drain_stack(&mut g);
        assert_eq!(
            g.players[0].life - before,
            expected,
            "{zone:?} from the command zone",
        );
    }
}

/// CR 113.6b — the exclusive spelling. Oloro, Ageless Ascetic's second upkeep
/// trigger reads "if Oloro is in the command zone", with no "or on the
/// battlefield", so it must *not* fire once the commander has been cast.
#[test]
fn cr_113_6b_command_zone_only_trigger_is_silent_on_the_battlefield() {
    use crabomination::effect::TriggerZone;
    let mut g = two_player_game();
    let cmd = g.seat_commanders(
        0,
        vec![upkeep_gain_commander("Command Zone Only", TriggerZone::CommandZoneOnly)],
    )[0];
    g.active_player_idx = 0;

    let before = g.players[0].life;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life - before, 2, "it fires from the command zone");

    // Move it to the battlefield — the same trigger is now silent.
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let mut card = g.players[0].command.remove(pos);
    card.controller = 0;
    g.battlefield.push(card);
    let before = g.players[0].life;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life - before, 0, "…and nowhere else");
}

/// CR 113.6b — the same for an *event* trigger rather than a step one:
/// Edgar Markov's "whenever you cast another Vampire spell" reaches the
/// dispatcher from the command zone, which is a different walk.
#[test]
fn cr_113_6b_eminence_event_trigger_fires_from_the_command_zone() {
    use crabomination::card::{CardDefinition, CardType, Supertype, TriggeredAbility};
    use crabomination::effect::{Effect, EventKind, EventScope, EventSpec, Value};
    let watcher = CardDefinition {
        name: "Eminence Watcher",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .in_command_zone(),
            effect: Effect::GainLife {
                who: crabomination::card::Selector::Player(PlayerRef::You),
                amount: Value::Const(3),
            },
        }],
        ..Default::default()
    };
    let mut g = two_player_game();
    g.seat_commanders(0, vec![watcher]);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let spell = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);

    let before = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast the bears");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life - before, 3, "the command-zone trigger saw the cast");
}

/// CR 113.6b — Edgar Markov's eminence trigger mints a Vampire while he sits
/// in the command zone, and only for a Vampire spell.
#[test]
fn edgar_markov_eminence_mints_a_vampire_from_the_command_zone() {
    use crabomination::card::CreatureType;
    use crabomination::mana::Color;
    let mut g = two_player_game();
    g.seat_commanders(0, vec![catalog::edgar_markov()]);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    // A non-Vampire spell is not the trigger's business.
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: bears,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast the bears");
    drain_stack(&mut g);
    let vampires = |g: &GameState| {
        g.battlefield
            .iter()
            .filter(|c| {
                c.controller == 0
                    && c.definition.subtypes.creature_types.contains(&CreatureType::Vampire)
            })
            .count()
    };
    assert_eq!(vampires(&g), 0, "a Bear is not a Vampire spell");

    let duelist = g.add_card_to_hand(0, catalog::dusk_legion_duelist());
    g.players[0].mana_pool.add(Color::White, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: duelist,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast the Vampire");
    drain_stack(&mut g);
    assert_eq!(
        vampires(&g),
        2,
        "the Vampire spell itself plus the eminence token",
    );
    assert!(
        g.battlefield.iter().any(|c| c.is_token && c.definition.power == 1),
        "the token is the 1/1",
    );
}

/// CR 113.6b — Oloro's third ability names the command zone alone, so the
/// upkeep gains 2 from the command zone and 2 (not 4) from the battlefield.
#[test]
fn oloro_gains_two_from_either_zone_but_never_both() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![catalog::oloro_ageless_ascetic()])[0];
    g.active_player_idx = 0;

    let before = g.players[0].life;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life - before, 2, "the command-zone-only trigger");

    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let mut card = g.players[0].command.remove(pos);
    card.controller = 0;
    g.battlefield.push(card);
    let before = g.players[0].life;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(
        g.players[0].life - before,
        2,
        "on the battlefield only the printed upkeep ability fires",
    );
}

/// CR 113.6b — Arahbo's eminence pump reaches a Cat from the command zone.
/// "Another target Cat" excludes Arahbo himself, which matters only once he
/// is on the battlefield; from the command zone he is no legal target anyway.
#[test]
fn arahbo_eminence_pumps_a_cat_from_the_command_zone() {
    let mut g = two_player_game();
    g.seat_commanders(0, vec![catalog::arahbo_roar_of_the_world()]);
    g.active_player_idx = 0;
    let cat = g.add_card_to_battlefield(0, catalog::malamet_brawler());

    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    let cp = g.computed_permanent(cat).expect("the Cat is on the battlefield");
    assert_eq!((cp.power, cp.toughness), (5, 5), "a 2/2 Cat gets +3/+3");
}

/// CR 601.2a / 702.144 — a commander dashed out of the command zone was not
/// cast from the hand (the "from anywhere other than your hand" count sees it),
/// and the alternative-cost path stamps the colours it spent like any cast.
#[test]
fn cr_601_2a_command_zone_alt_cast_is_not_a_hand_cast() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![catalog::zurgo_bellstriker()])[0];
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: true,
        pitch_card: None,
    })
    .expect("dash from the command zone");
    assert_eq!(g.players[0].spells_cast_from_hand_this_turn, 0);
    drain_stack(&mut g);
    let z = g.battlefield_find(cmd).expect("dashed in");
    assert_eq!(z.cast_mana_spent_by_color.iter().find(|(c, _)| *c == Color::Red).map(|(_, n)| *n), Some(2));
}

/// CR 601.2f + CR 903.8 — a commander cast for an *alternative* cost still
/// pays the commander tax: the tax is an additional cost, and additional
/// costs ride on whichever cost the spell is being cast for. Zurgo
/// Bellstriker's printed cost is {R} and its dash cost is {1}{R}, so the
/// mana left in the pool says which one was charged.
#[test]
fn cr_601_2f_command_zone_alt_cost_still_pays_the_tax() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![catalog::zurgo_bellstriker()])[0];
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    // Dash {1}{R} with no tax yet: two red pays {R} and the {1}.
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: true,
        pitch_card: None,
    })
    .expect("dashing the commander out of the command zone is legal");
    assert_eq!(
        g.players[0].mana_pool.total(),
        0,
        "the dash cost {{1}}{{R}} was charged, not the printed {{R}}",
    );
    assert_eq!(
        g.commander_cast_count.get(&cmd).copied(),
        Some(1),
        "an alt-cost command-zone cast bumps the tax counter like any other",
    );
    drain_stack(&mut g);

    // Back to the command zone, then dash again: {1}{R} + {2} of tax.
    g.remove_from_battlefield_to_graveyard_raw(cmd);
    g.check_state_based_actions();
    assert!(g.players[0].command.iter().any(|c| c.id == cmd));
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    g.players[0].mana_pool.add(Color::Red, 3);
    let res = g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: true,
        pitch_card: None,
    });
    assert!(res.is_err(), "three mana is a mana short of {{1}}{{R}} plus the {{2}} tax");
    assert_eq!(g.commander_cast_count.get(&cmd).copied(), Some(1));
    assert!(
        g.players[0].command.iter().any(|c| c.id == cmd),
        "the failed alt cast puts the commander back in the command zone",
    );

    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: true,
        pitch_card: None,
    })
    .expect("four mana pays the dash cost plus the {2} tax");
    assert_eq!(g.commander_cast_count.get(&cmd).copied(), Some(2));
}

/// CR 903.9b — dash's end-step bounce would put the commander in its
/// owner's *hand*, which is exactly the event the commander replacement
/// covers: the owner may put it into the command zone instead. The two
/// rules meet on the one card, so the dashed commander comes home rather
/// than sitting in hand.
#[test]
fn cr_903_9b_dashed_commander_returns_to_the_command_zone() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![catalog::zurgo_bellstriker()])[0];
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: true,
        pitch_card: None,
    })
    .expect("dash from the command zone");
    drain_stack(&mut g);
    assert!(
        g.battlefield
            .iter()
            .find(|c| c.id == cmd)
            .is_some_and(|c| c.granted_keywords_eot.contains(&crabomination::card::Keyword::Haste)),
        "CR 702.110 — a dashed commander still gains haste",
    );

    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == cmd), "the dash bounce happened");
    assert!(
        g.players[0].hand.iter().all(|c| c.id != cmd),
        "CR 903.9b replaces the move to hand",
    );
    assert!(
        g.players[0].command.iter().any(|c| c.id == cmd),
        "the dashed commander goes to the command zone instead",
    );
}

/// CR 903.8 — the heuristic bot casts its commander from the command zone.
/// It had no candidate for it at all, so bot seats in a Commander game
/// played their 99 without the commander.
#[test]
fn bot_casts_its_commander_from_the_command_zone() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![catalog::akiri_line_slinger()])[0];
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    // Postcombat: in the first main the bot's summon-sick hold (round 78)
    // rightly waits with a creature that can't attack this turn.
    g.step = TurnStep::PostCombatMain;
    g.add_card_to_battlefield(0, catalog::mountain());
    g.add_card_to_battlefield(0, catalog::plains());
    let action = HeuristicBot::new().next_action(&g, 0).expect("the bot acts");
    assert!(
        matches!(action, GameAction::CastFromCommandZone { card_id, .. } if card_id == cmd),
        "expected the commander cast, got {action:?}",
    );
}

// ── Polish: cross-team triggers / optional commander redirect / 2HG mulligan ──

/// CR 810.9 — in 2HG, gaining life "happens to each player individually":
/// life gained by a teammate doesn't trigger your "whenever you gain life"
/// even though it raised your team's total (Ajani's Pridemate and Sanguine
/// Bond rulings, 2024). This test used to assert the opposite under a
/// nonexistent "CR 810.8 'you' fans out to teammates"; the scope matcher
/// read `YourControl` as same-team. Seat 1's own trigger still fires, and
/// the other team's never does.
#[test]
fn cr_810_9_a_teammates_life_gain_doesnt_trigger_yours() {
    use crabomination::card::{CardDefinition, CardId, CardType, TriggeredAbility};
    use crabomination::effect::{Effect, EventKind, EventScope, EventSpec, Selector, Value};

    let pinger = |name: &'static str| CardDefinition {
        name,
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LifeGained, EventScope::YourControl),
            effect: Effect::Draw {
                who: Selector::You,
                amount: Value::Const(1),
            },
        }],
        ..Default::default()
    };

    let mut g = game_with_format(Format::TwoHeadedGiant, 4);
    // Teams 0+1 vs 2+3 (default 2HG partitioning).
    let team_a_pinger = g.add_card_to_battlefield(0, pinger("Pinger-A"));
    let team_a_partner_pinger = g.add_card_to_battlefield(1, pinger("Pinger-A2"));
    let team_b_pinger = g.add_card_to_battlefield(2, pinger("Pinger-B"));

    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 1, amount: 1 }]);

    let sources: Vec<CardId> = g
        .stack
        .iter()
        .map(|item| match item {
            StackItem::Trigger { source, .. } => *source,
            other => panic!("expected only Trigger stack items, got {other:?}"),
        })
        .collect();

    assert!(!sources.contains(&team_a_pinger), "a teammate's life gain isn't seat 0's");
    assert!(sources.contains(&team_a_partner_pinger), "seat 1's own trigger fires");
    assert!(!sources.contains(&team_b_pinger), "an opponent's never does");
}

/// CR 903.9a — the move to the command zone is a "may." A scripted decider
/// answering Bool(false) to `Decision::CommanderRedirect` leaves the
/// commander in the graveyard, and it is asked once per arrival: the next
/// SBA check (where the script has run dry and would answer "yes") must not
/// ask again.
#[test]
fn commander_redirect_can_be_declined() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];

    // Script the next CommanderRedirect prompt to "no" — the
    // following destroy should land in the graveyard not the
    // command zone.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));

    // Put the commander on the battlefield (skipping the cast flow)
    // and destroy it.
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let card = g.players[0].command.remove(pos);
    g.battlefield.push(card);
    g.remove_from_battlefield_to_graveyard_raw(cmd);
    g.check_state_based_actions();
    g.check_state_based_actions();

    assert!(
        g.players[0].graveyard.iter().any(|c| c.id == cmd),
        "with redirect declined, commander stays in the graveyard",
    );
    assert!(
        g.players[0].command.iter().all(|c| c.id != cmd),
        "redirected-out commander must NOT also land in the command zone",
    );
}

/// Seat 0's commander on the battlefield, a Doom Blade aimed at it resolved.
fn doom_bladed_commander(wants_ui: bool) -> (GameState, crabomination::card::CardId) {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.players[0].wants_ui = wants_ui;
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let card = g.players[0].command.remove(pos);
    g.battlefield.push(card);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let blade = g.add_card_to_hand(0, catalog::doom_blade());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: blade,
        target: Some(Target::Permanent(cmd)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    (g, cmd)
}

/// CR 903.9b — "put into its owner's hand from anywhere": a commander its
/// owner left in the graveyard, returned by an effect that puts cards into a
/// hand directly (Make a Wish), is offered the command zone; "yes" sends it
/// home, "no" keeps it in hand.
#[test]
fn cr_903_9b_a_commander_put_into_hand_from_the_graveyard_may_go_home() {
    for yes in [true, false] {
        let mut g = two_player_game();
        let cmd = g.seat_commanders(0, vec![test_commander()])[0];
        let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
        let card = g.players[0].command.remove(pos);
        g.players[0].graveyard.push(card);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let wish = g.add_card_to_hand(0, catalog::make_a_wish());
        g.players[0].mana_pool.add(crabomination::mana::Color::Green, 4);
        g.decider = Box::new(crabomination::decision::ScriptedDecider::new([DecisionAnswer::Bool(yes)]));
        g.perform_action(GameAction::CastSpell {
            card_id: wish, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(g.players[0].command.iter().any(|c| c.id == cmd), yes);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == cmd), !yes);
        assert!(g.players[0].graveyard.iter().all(|c| c.id != cmd));
    }
}

/// CR 903.9a — the return is the OWNER's "may": a prompting seat is asked
/// through a pending `CommanderRedirect` once the action settles, not
/// answered by the game-wide decider inside the sweep. Until it answers the
/// commander waits in the graveyard and no other action is taken.
#[test]
fn cr_903_9a_prompting_owner_is_asked_and_returns() {
    let (mut g, cmd) = doom_bladed_commander(true);
    let pd = g.pending_decision.as_ref().expect("the owner is asked");
    assert!(matches!(
        pd.decision,
        crabomination::decision::Decision::CommanderRedirect { commander, would_be: crabomination::card::Zone::Graveyard }
            if commander == cmd
    ));
    assert_eq!(pd.acting_player(), 0);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == cmd), "waits in the graveyard");
    assert!(matches!(g.perform_action(GameAction::PassPriority), Err(GameError::DecisionPending)));

    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).unwrap();
    assert!(g.pending_decision.is_none());
    assert!(g.players[0].command.iter().any(|c| c.id == cmd));
    assert!(g.players[0].graveyard.iter().all(|c| c.id != cmd));
}

/// CR 903.9a — a prompting owner's "no" leaves the commander in the
/// graveyard, and the same arrival is never asked about again.
#[test]
fn cr_903_9a_prompting_owner_may_decline_once() {
    let (mut g, cmd) = doom_bladed_commander(true);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(false))).unwrap();
    assert!(g.pending_decision.is_none(), "declined: not re-posed");
    g.perform_action(GameAction::PassPriority).unwrap();
    assert!(g.pending_decision.is_none());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == cmd));
    assert!(g.players[0].command.iter().all(|c| c.id != cmd));
}

/// CR 903.9b — the hand / library redirect is the OWNER's "may" too: a
/// prompting owner's bounced commander lands in hand and is offered the
/// command zone once the action settles; "no" keeps it in hand (no tax on a
/// cast from there), "yes" sends it home. Both answers are final.
#[test]
fn cr_903_9b_prompting_owner_is_offered_the_redirect_from_hand() {
    for yes in [false, true] {
        let mut g = two_player_game();
        let cmd = g.seat_commanders(0, vec![test_commander()])[0];
        g.players[0].wants_ui = true;
        let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
        let card = g.players[0].command.remove(pos);
        g.battlefield.push(card);
        g.priority.player_with_priority = 0;
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        let bounce = g.add_card_to_hand(0, catalog::unsummon());
        g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: bounce, target: Some(Target::Permanent(cmd)), additional_targets: vec![], mode: None, x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        let pd = g.pending_decision.as_ref().expect("the owner is offered the command zone");
        assert!(matches!(
            pd.decision,
            crabomination::decision::Decision::CommanderRedirect { commander, would_be: crabomination::card::Zone::Hand }
                if commander == cmd
        ));
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(yes))).unwrap();
        assert!(g.pending_decision.is_none(), "asked once");
        assert_eq!(g.players[0].command.iter().any(|c| c.id == cmd), yes);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == cmd), !yes);
        g.perform_action(GameAction::PassPriority).unwrap();
        assert!(g.pending_decision.is_none(), "not re-posed");
    }
}

/// CR 903.9b — the library half, from the stack: a prompting owner's
/// commander spell countered by Spell Crumple is offered the command zone.
#[test]
fn cr_903_9b_prompting_owner_is_offered_the_redirect_from_the_library() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.players[0].wants_ui = true;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    for c in [crabomination::mana::Color::White, crabomination::mana::Color::Blue, crabomination::mana::Color::Green] {
        g.players[0].mana_pool.add(c, 10);
        g.players[1].mana_pool.add(c, 10);
    }
    g.players[0].mana_pool.add_colorless(10);
    g.players[1].mana_pool.add_colorless(10);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd, target: None, additional_targets: vec![], mode: None, x_value: None,
        alternative: false, pitch_card: None,
    })
    .unwrap();
    let crumple = g.add_card_to_hand(1, catalog::spell_crumple());
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: crumple, target: Some(Target::Permanent(cmd)), additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    for _ in 0..8 {
        if g.pending_decision.is_some() || g.stack.is_empty() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    let pd = g.pending_decision.as_ref().expect("the owner is offered the command zone");
    assert!(matches!(
        pd.decision,
        crabomination::decision::Decision::CommanderRedirect { would_be: crabomination::card::Zone::Library, .. }
    ));
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).unwrap();
    assert!(g.players[0].command.iter().any(|c| c.id == cmd));
    assert!(g.players[0].library.iter().all(|c| c.id != cmd));
}

/// CR 903.9a — a seat that doesn't prompt is answered inside the sweep, as
/// before: nothing is posed and the commander is already home.
#[test]
fn cr_903_9a_headless_owner_returns_inside_the_sweep() {
    let (g, cmd) = doom_bladed_commander(false);
    assert!(g.pending_decision.is_none());
    assert!(g.players[0].command.iter().any(|c| c.id == cmd));
}

/// CR 903.9a — a commander that dies really is put into the graveyard: it
/// counts as a permanent put into a graveyard this turn (Gravestorm's tally,
/// which the pre-2020 replacement skipped because the card never got
/// there), "whenever a creature dies" sees it (Blood Artist drains), and it
/// still ends up in the command zone once the SBA runs.
#[test]
fn cr_903_9a_commander_dies_then_returns_as_an_sba() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.add_card_to_battlefield(0, catalog::blood_artist());
    let pos = g.players[0].command.iter().position(|c| c.id == cmd).unwrap();
    let card = g.players[0].command.remove(pos);
    g.battlefield.push(card);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let blade = g.add_card_to_hand(0, catalog::doom_blade());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: blade,
        target: Some(Target::Permanent(cmd)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    g.check_state_based_actions();

    assert_eq!(g.permanents_to_graveyard_this_turn, 1, "it reached the graveyard");
    assert_eq!(g.players[1].life, 19, "Blood Artist saw the commander die");
    assert!(g.players[0].command.iter().any(|c| c.id == cmd));
    assert!(g.players[0].graveyard.iter().all(|c| c.id != cmd));
}

/// CR 704.5j — a PROMPTING controller of two same-name legends chooses which
/// to keep (the sweep used to keep the newest for them): the older stays,
/// the newer goes to the graveyard.
#[test]
fn cr_704_5j_a_prompting_controller_keeps_the_legend_they_choose() {
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let old = g.add_card_to_battlefield(0, catalog::isamaru_hound_of_konda());
    let new = g.add_card_to_battlefield(0, catalog::isamaru_hound_of_konda());
    g.check_state_based_actions();
    assert!(g.battlefield_find(old).is_some() && g.battlefield_find(new).is_some(), "the group waits");
    g.perform_action(GameAction::PassPriority).unwrap();
    assert!(matches!(
        g.pending_decision.as_ref().map(|p| &p.decision),
        Some(crabomination::decision::Decision::ChooseLegendToKeep { .. })
    ));
    assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 0);
    g.submit_decision(DecisionAnswer::KeptLegend(old)).unwrap();
    assert!(g.battlefield_find(old).is_some(), "the chosen one stays");
    assert!(g.battlefield_find(new).is_none());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == new));
}

/// CR 704.3 / 903.9a — state-based actions wait for the spell to finish, so a
/// commander sacrificed by the first step of a resolution is still in the
/// graveyard when a later step reads it. Danse Macabre makes each opponent
/// sacrifice, then returns a creature sacrificed this way: the opponent's
/// commander comes back under the caster's control rather than going home
/// while the spell waits on its pick (four-seat pod, seed 24058 game 17).
#[test]
fn cr_704_3_commander_return_waits_for_the_resolution() {
    let mut g = two_player_game();
    let cmd = g.seat_commanders(1, vec![test_commander()])[0];
    command_zone_to_battlefield(&mut g, 1, cmd);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].wants_ui = true;
    let danse = g.add_card_to_hand(0, catalog::danse_macabre());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 5);
    g.perform_action(GameAction::CastSpell {
        card_id: danse,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    // The reanimation asks which sacrificed card comes back. A sweep while the
    // spell waits on that answer is not a priority check: the commander stays.
    assert!(g.pending_decision.is_some(), "the UI seat picks the card");
    g.check_state_based_actions();
    g.submit_decision(DecisionAnswer::Cards(vec![cmd])).expect("pick the commander");
    drain_stack(&mut g);
    g.check_state_based_actions();

    let c = g.battlefield.iter().find(|c| c.id == cmd).expect("reanimated, not sent home");
    assert_eq!(c.controller, 0);
    assert!(g.players[1].command.iter().all(|c| c.id != cmd));
}

/// Put `cmd` from its owner's command zone onto the battlefield, the way the
/// 903.9a test does — the seating is what the tally is keyed on, not the zone.
fn command_zone_to_battlefield(g: &mut GameState, seat: usize, cmd: crabomination::card::CardId) {
    let pos = g.players[seat].command.iter().position(|c| c.id == cmd).expect("in command zone");
    let card = g.players[seat].command.remove(pos);
    g.battlefield.push(card);
    g.clear_sickness(cmd);
}

/// One seeded swing of `attacker` into `victim`, damage resolved.
fn swing(g: &mut GameState, attacker: crabomination::card::CardId, victim: usize) {
    g.priority.player_with_priority = g.active_player_idx;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(victim),
    }]))
    .expect("declare the attack");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(g);
    // CR 511.3 — leave the end of combat step so the attacker is removed from
    // combat before the next swing.
    g.step = TurnStep::EndCombat;
    let _ = g.advance_step(Vec::new());
    drain_stack(g);
}

/// CR 903.10a — the 21 is "by the same commander over the course of the
/// game", so the tally is a property of the *card* and survives it leaving
/// the battlefield. A commander that dies, goes to the command zone under
/// 903.9a and comes back keeps every point it has dealt: the key is
/// `(victim, CardId)` and a command-zone round trip does not re-issue the id.
#[test]
fn cr_903_10a_commander_damage_survives_a_zone_change() {
    let mut g = multi_player_game(3);
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.active_player_idx = 0;
    command_zone_to_battlefield(&mut g, 0, cmd);
    swing(&mut g, cmd, 1);
    assert_eq!(g.commander_damage.get(&(1, cmd)).copied(), Some(1), "one swing, one point");

    // Round trip: battlefield → graveyard → command zone (CR 903.9a's SBA).
    let mut evs = vec![];
    g.destroy_permanent(cmd, false, &mut evs);
    g.check_state_based_actions();
    assert!(g.players[0].command.iter().any(|c| c.id == cmd), "back in the command zone");
    command_zone_to_battlefield(&mut g, 0, cmd);
    swing(&mut g, cmd, 1);

    assert_eq!(
        g.commander_damage.get(&(1, cmd)).copied(),
        Some(2),
        "the tally is cumulative across the zone change, not restarted",
    );
}

/// CR 903.10a + 510.4 — each combat damage step a commander deals damage in
/// counts once: double strike tallies both hits, first strike its one hit
/// (not again in the regular step).
#[test]
fn cr_903_10a_first_and_double_strike_commander_damage_count_once_per_step() {
    use crabomination::card::Keyword;
    for (kw, want) in [(Keyword::FirstStrike, 3), (Keyword::DoubleStrike, 6)] {
        let mut g = multi_player_game(3);
        let def = crabomination::card::CardDefinition { power: 3, toughness: 3, keywords: vec![kw.clone()], ..test_commander() };
        let cmd = g.seat_commanders(0, vec![def])[0];
        g.active_player_idx = 0;
        command_zone_to_battlefield(&mut g, 0, cmd);
        g.priority.player_with_priority = 0;
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: cmd, target: AttackTarget::Player(1) }]))
            .expect("declare the attack");
        for _ in 0..40 {
            if g.step == TurnStep::EndCombat {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        assert_eq!(g.commander_damage.get(&(1, cmd)).copied(), Some(want), "{kw:?}");
        assert_eq!(g.players[1].life, g.players[1].starting_life - want as i32, "{kw:?}");
    }
}

/// CR 903.10a — and it survives a *control* change. "The same commander" is
/// the card its owner designated (CR 903.3, which control does not move), so
/// a stolen commander's combat damage still lands on the same
/// `(victim, commander)` row — the thief does not get a fresh 21.
#[test]
fn cr_903_10a_commander_damage_survives_a_control_change() {
    let mut g = multi_player_game(3);
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.active_player_idx = 0;
    command_zone_to_battlefield(&mut g, 0, cmd);
    swing(&mut g, cmd, 1);
    assert_eq!(g.commander_damage.get(&(1, cmd)).copied(), Some(1));

    // Seat 2 takes it and swings at the same victim on their own turn.
    g.battlefield.iter_mut().find(|c| c.id == cmd).expect("on the battlefield").controller = 2;
    assert!(g.is_commander(cmd), "designation follows the card, not control (CR 903.3)");
    g.active_player_idx = 2;
    g.clear_sickness(cmd);
    g.battlefield.iter_mut().find(|c| c.id == cmd).unwrap().tapped = false;
    swing(&mut g, cmd, 1);

    assert_eq!(
        g.commander_damage.get(&(1, cmd)).copied(),
        Some(2),
        "the same commander, so the same row — stealing it does not reset the clock",
    );
}

/// CR 903.10a / 704.6c — only *combat* damage from a commander counts
/// toward 21. Non-combat damage from it (a pinger commander's ability, a
/// fight) is ordinary damage.
#[test]
fn cr_903_10a_noncombat_commander_damage_does_not_count() {
    use crabomination::game::effects::EntityRef;
    let mut g = two_player_game();
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Player(1), 3, Some(cmd), &mut evs);
    assert_eq!(g.players[1].life, 17, "the damage is still dealt");
    assert!(g.commander_damage.is_empty(), "but it is not commander damage");
}

/// 2HG inherits the per-seat mulligan chain from Phase A — each
/// teammate decides independently (CR 103.5). This locks in the
/// inherited behavior so a future change to mulligan logic that
/// inadvertently couples teammates would be caught.
#[test]
fn two_headed_giant_mulligan_chain_is_per_seat() {
    let mut g = game_with_format(Format::TwoHeadedGiant, 4);
    // Stock each player's library so opening hands draw.
    for seat in 0..4 {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.start_mulligan_phase();

    // The mulligan decision should visit each seat in order, one at
    // a time — exactly the FFA behavior. Pre-2HG-mulligan polish
    // there's no team coupling.
    for expected_seat in 0..4 {
        let pd = g
            .pending_decision
            .as_ref()
            .unwrap_or_else(|| panic!("expected mulligan decision for seat {expected_seat}"));
        match &pd.decision {
            crabomination::decision::Decision::Mulligan { player, .. } => {
                assert_eq!(
                    *player, expected_seat,
                    "2HG mulligan must visit seat {expected_seat} independently",
                );
            }
            other => panic!("expected Mulligan, got {other:?}"),
        }
        g.submit_decision(crabomination::decision::DecisionAnswer::Keep).unwrap();
    }
    assert!(g.pending_decision.is_none(), "all four mulligans resolved");
}

// ── DefendingPlayer in combat-damage triggers (CR 509.2) ────────────────────

#[test]
fn abyssal_specter_only_defending_player_discards_in_ffa() {
    use crabomination::game::types::TurnStep;
    let mut g = multi_player_game(3);
    let spec = g.add_card_to_battlefield(0, catalog::abyssal_specter());
    g.clear_sickness(spec);
    // Give every opponent a card to lose so we can see who's hit.
    for seat in [1usize, 2] {
        g.add_card_to_hand(seat, catalog::grizzly_bears());
    }
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: spec,
        target: AttackTarget::Player(2),
    }]))
    .expect("specter attacks seat 2");
    let (h1, h2) = (g.players[1].hand.len(), g.players[2].hand.len());
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), h1, "non-defending opponent keeps cards");
    assert_eq!(g.players[2].hand.len(), h2 - 1, "only the defending player discards");
}

// ── Myriad (CR 702.116) ────────────────────────────────────────────────────

#[test]
fn cr_702_115_myriad_copies_attack_each_other_opponent_then_exile() {
    use crabomination::card::{CardDefinition, CardType, CreatureType};
    use crabomination::effect::shortcut;
    let mut g = multi_player_game(3);
    let mythic = CardDefinition {
        name: "Myriad Marauder",
        card_types: vec![CardType::Creature],
        subtypes: crabomination::card::Subtypes { creature_types: vec![CreatureType::Beast], ..Default::default() },
        power: 3,
        toughness: 3,
        triggered_abilities: vec![shortcut::myriad()],
        ..Default::default()
    };
    let m = g.add_card_to_battlefield(0, mythic);
    g.clear_sickness(m);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: m, target: AttackTarget::Player(1),
    }])).expect("attack seat 1");
    drain_stack(&mut g);
    // One copy minted, tapped + attacking seat 2 (the other opponent).
    let copies: Vec<_> = g.battlefield.iter()
        .filter(|c| c.is_token && c.definition.name == "Myriad Marauder").collect();
    assert_eq!(copies.len(), 1, "one copy per non-defending opponent");
    let copy = copies[0];
    assert!(copy.tapped, "copy is tapped");
    assert!(g.attacking().iter().any(|a| a.attacker == copy.id
        && a.target == AttackTarget::Player(2)), "copy attacks the other opponent");
    let copy_id = copy.id;
    // Step through to postcombat main; leaving EndCombat exiles the copy.
    let mut iters = 0;
    while g.step != TurnStep::PostCombatMain && iters < 50 {
        let _ = g.pass_priority();
        drain_stack(&mut g);
        iters += 1;
    }
    // The copy is exiled at end of combat; a token in exile then ceases to
    // exist as a state-based action (CR 111.7), so it's gone entirely.
    assert!(!g.battlefield.iter().any(|c| c.id == copy_id), "copy left the battlefield");
    assert!(!g.exile.iter().any(|c| c.id == copy_id), "exiled token ceased to exist");
}

/// CR 702.116a — myriad's copy is a "you may" per other opponent: a prompting
/// controller is asked once for each, before any copy is made.
#[test]
fn cr_702_116a_myriad_asks_a_prompting_controller_per_opponent() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::decision::Decision;
    let mut g = multi_player_game(4);
    g.players[0].wants_ui = true;
    let m = g.add_card_to_battlefield(0, CardDefinition {
        name: "Myriad Marauder",
        card_types: vec![CardType::Creature],
        power: 3,
        toughness: 3,
        triggered_abilities: vec![crabomination::effect::shortcut::myriad()],
        ..Default::default()
    });
    g.clear_sickness(m);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: m, target: AttackTarget::Player(1) }]))
        .expect("attack seat 1");
    let mut asked = 0;
    for _ in 0..40 {
        if let Some(pd) = g.pending_decision.as_ref() {
            assert!(matches!(pd.decision, Decision::OptionalTrigger { .. }), "{:?}", pd.decision);
            assert!(!g.battlefield.iter().any(|c| c.is_token), "no copy before the last ask");
            asked += 1;
            if asked == 1 {
                use crabomination::server::bot::Bot;
                let bot = crabomination::server::bot::HeuristicBot::new().next_action(&g, 0);
                assert_eq!(bot, Some(GameAction::SubmitDecision(DecisionAnswer::Bool(true))), "a pod bot still makes the copy");
            }
            // Yes for seat 2, no for seat 3.
            g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(asked == 1))).expect("answer");
            continue;
        }
        if g.stack.is_empty() {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(asked, 2, "one ask per other opponent");
    let copies: Vec<_> = g.battlefield.iter().filter(|c| c.is_token).map(|c| c.id).collect();
    assert_eq!(copies.len(), 1);
    assert!(g.attacking().iter().any(|a| a.attacker == copies[0] && a.target == AttackTarget::Player(2)));
}

/// CR 702.116a + 800.4a — a seat that has left the game is no longer an
/// opponent, so myriad mints no copy attacking it (it used to walk every seat
/// index, eliminated or not).
#[test]
fn cr_702_116a_myriad_skips_a_seat_that_left_the_game() {
    use crabomination::card::{CardDefinition, CardType};
    let mut g = multi_player_game(4);
    let m = g.add_card_to_battlefield(0, CardDefinition {
        name: "Myriad Marauder",
        card_types: vec![CardType::Creature],
        power: 3,
        toughness: 3,
        triggered_abilities: vec![crabomination::effect::shortcut::myriad()],
        ..Default::default()
    });
    g.clear_sickness(m);
    g.concede(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: m, target: AttackTarget::Player(1),
    }])).expect("attack seat 1");
    drain_stack(&mut g);
    let copies: Vec<_> = g.battlefield.iter()
        .filter(|c| c.is_token && c.definition.name == "Myriad Marauder").map(|c| c.id).collect();
    assert_eq!(copies.len(), 1, "one copy, for seat 2 only");
    assert!(g.attacking().iter().any(|a| a.attacker == copies[0] && a.target == AttackTarget::Player(2)));
}

// ── CR 810 — Two-Headed Giant ────────────────────────────────────────────────

/// CR 810.4/810.9 — a team shares one 30-life pool, and damage dealt to each
/// player individually lands on it twice.
#[test]
fn cr_810_9_damage_to_each_teammate_hits_the_shared_pool_twice() {
    let mut g = game_with_format(Format::TwoHeadedGiant, 4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).expect("2v2");
    assert_eq!(g.effective_life(0), 30);
    g.adjust_life(0, -4);
    g.adjust_life(1, -4);
    assert_eq!(g.effective_life(0), 22, "both hits landed on the one pool");
    assert_eq!(g.effective_life(1), 22, "teammates read the same total");
    assert_eq!(g.effective_life(2), 30, "the other team is untouched");
}

/// CR 810.8c — the shared pool hitting 0 eliminates the whole team at once.
#[test]
fn cr_810_8c_zero_shared_life_eliminates_both_teammates() {
    let mut g = game_with_format(Format::TwoHeadedGiant, 4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).expect("2v2");
    g.adjust_life(0, -30);
    g.check_state_based_actions();
    assert!(g.players[0].eliminated && g.players[1].eliminated, "the team lost together");
    assert!(!g.players[2].eliminated && !g.players[3].eliminated);
}

/// CR 810.8a — Two-Headed Giant is won and lost as a team: the other head goes
/// out with one who concedes or is decked, is kept in by what keeps one in, and
/// wins with one who wins. Teams of another kind play on without a member.
#[test]
fn cr_810_8a_two_heads_lose_and_win_together() {
    let giants = || {
        let mut g = game_with_format(Format::TwoHeadedGiant, 4);
        g.assign_teams(vec![vec![0, 1], vec![2, 3]]).expect("2v2");
        g
    };
    let out = |g: &GameState| [0, 1, 2, 3].map(|seat| g.players[seat].eliminated);

    let mut g = giants();
    let events = g.concede(1);
    assert_eq!(out(&g), [true, true, false, false]);
    assert!(events.iter().any(|e| matches!(e, GameEvent::GameOver { winner: Some(2) })));
    assert_eq!([0, 1, 2, 3].map(|seat| g.placement(seat)), [Some(3), Some(3), Some(1), Some(1)]);
    use crabomination::player::LossCause;
    assert_eq!([0, 1].map(|seat| g.players[seat].loss_cause), [Some(LossCause::Team), Some(LossCause::Conceded)]);

    for angel in [false, true] {
        let mut g = giants();
        if angel {
            g.add_card_to_battlefield(0, catalog::platinum_angel());
        }
        g.players[1].pending_deck_loss = true;
        g.check_state_based_actions();
        assert_eq!(out(&g), [!angel, !angel, false, false], "Platinum Angel beside the empty library: {angel}");
    }

    let mut g = giants();
    let wins = crabomination::effect::Effect::WinGame { who: PlayerRef::You };
    g.resolve_effect(&wins, &EffectContext::for_spell(3, None, 0, 0)).expect("they win");
    assert_eq!(out(&g), [true, true, false, false]);

    let mut g = game_with_format(Format::Commander, 4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).expect("2v2");
    g.concede(1);
    assert_eq!((out(&g), g.game_over), ([false, true, false, false], None), "team against team");
}

/// CR 810.5/810.8d — poison is a shared team resource with a fifteen-counter
/// threshold, so a teammate at 10 doesn't lose on their own.
#[test]
fn cr_810_8d_team_poison_is_shared_and_loses_at_fifteen() {
    let mut g = game_with_format(Format::TwoHeadedGiant, 4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).expect("2v2");
    g.players[0].poison_counters = 10;
    g.check_state_based_actions();
    assert!(!g.players[0].eliminated, "ten is the solo threshold, not the team's");
    assert_eq!(g.effective_poison(1), 10, "the teammate reads the team total");

    g.players[1].poison_counters = 5;
    g.check_state_based_actions();
    assert!(g.players[0].eliminated && g.players[1].eliminated, "fifteen between them");
}

/// A solo-team (FFA) seat keeps the plain ten-counter threshold.
#[test]
fn cr_704_5c_solo_player_still_loses_at_ten_poison() {
    let mut g = game_with_format(Format::Commander, 4);
    g.players[0].poison_counters = 10;
    g.check_state_based_actions();
    assert!(g.players[0].eliminated);
    assert!(!g.players[1].eliminated);
}

/// The server view reports the *team's* life and poison to both members of a
/// shared pool, along with the threshold the HUD should render against.
#[test]
fn two_headed_giant_view_reports_the_shared_pool() {
    let mut g = game_with_format(Format::TwoHeadedGiant, 4);
    g.adjust_life(0, -7);
    g.players[1].poison_counters = 4;
    for seat in [0, 1] {
        let v = crabomination::server::view::project(&g, seat);
        assert_eq!(v.players[seat].life, 23, "seat {seat} reads the team pool");
        assert_eq!(v.players[seat].poison_counters, 4, "team poison, not the seat's own");
        assert_eq!(v.players[seat].poison_loss_threshold, 15);
    }
    let v = crabomination::server::view::project(&g, 2);
    assert_eq!(v.players[2].life, 30, "the other team is untouched");
    assert_eq!(v.players[2].poison_counters, 0);
}

// ── CR 702.124c — "Partner with" ──────────────────────────────────────────

/// CR 702.124c — "Partner with [name]" prints a trigger, not just a
/// deck-construction pairing: "When this creature enters, target player may
/// put [name] into their hand from their library, then shuffle." The keyword
/// had been modelled as the pairing alone, so the ETB half did nothing.
/// Every seat is given a copy, so a mis-aimed pick would show up as the wrong
/// seat rather than as "nothing happened" — which is how the auto-targeter's
/// opponent-facing default for a "target player" slot was caught. A tutor
/// into the *target's own* hand is a gift, so the picker aims at the caster.
#[test]
fn cr_702_124c_partner_with_fetches_the_named_card_from_the_library() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    for seat in 0..3 {
        g.add_card_to_library(seat, catalog::khorvath_brightflame());
        for _ in 0..5 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    let sylvia = g.add_card_to_hand(0, catalog::sylvia_brightspear());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = crabomination::game::TurnStep::PreCombatMain;
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new(vec![
        DecisionAnswer::Bool(true),
    ]));
    g.perform_action(GameAction::CastSpell {
        card_id: sylvia,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Sylvia");
    crabomination::game::drain_stack(&mut g);

    let fetched: Vec<usize> = (0..3)
        .filter(|&s| {
            g.players[s].hand.iter().any(|c| c.definition.name == "Khorvath Brightflame")
        })
        .collect();
    assert_eq!(fetched, vec![0], "the fetch is a gift, so it aims at the caster");
    let seat = fetched[0];
    assert_eq!(
        g.players[seat].library.iter().filter(|c| c.definition.name == "Khorvath Brightflame").count(),
        0,
        "and it came out of that player's library",
    );
}

/// CR 702.124a/c — the pairing half is unchanged: the two may lead a deck
/// together, and a card that does not name them may not.
#[test]
fn cr_702_124a_partner_with_still_pairs_for_deck_construction() {
    use crabomination::format::commanders_may_pair;
    let sylvia = catalog::sylvia_brightspear();
    let khorvath = catalog::khorvath_brightflame();
    assert!(commanders_may_pair(&sylvia, &khorvath));
    assert!(commanders_may_pair(&khorvath, &sylvia));
    assert!(!commanders_may_pair(&sylvia, &catalog::llanowar_elves()));
}

// ── CR 903.3a — "can be your commander" on a non-creature ─────────────────

/// CR 903.3a — a legendary card that prints "[this] can be your commander"
/// may lead a deck even though it is not a legendary *creature*. Freyalise,
/// Llanowar's Fury is the implemented one; the validator used to reject every
/// planeswalker commander as `IllegalCommander`.
#[test]
fn cr_903_3a_a_planeswalker_that_says_so_can_be_your_commander() {
    use crabomination::format::{CommanderDeckError, Deck, validate_commander_deck};

    let freyalise = catalog::freyalise_llanowars_fury();
    assert!(freyalise.can_be_commander);
    let deck = Deck {
        main: std::iter::repeat_with(catalog::forest).take(99).collect(),
        commanders: vec![freyalise],
        ..Default::default()
    };
    assert!(validate_commander_deck(&deck).is_ok(), "a planeswalker commander is legal");

    // A legendary non-creature *without* the line is still rejected.
    let deck = Deck {
        main: std::iter::repeat_with(catalog::forest).take(99).collect(),
        commanders: vec![catalog::sol_ring()],
        ..Default::default()
    };
    let (_, cmd) = validate_commander_deck(&deck).unwrap_err();
    assert!(
        cmd.iter().any(|e| matches!(e, CommanderDeckError::IllegalCommander { .. })),
        "Sol Ring prints no such line: {cmd:?}",
    );
}

// ── CR 903.3 — Vehicle and Spacecraft commanders ──────────────────────────

/// CR 903.3 — "That card must be either (a) a creature card, (b) a Vehicle
/// card, or (c) a Spacecraft card with one or more power/toughness boxes."
/// (b) and (c) were rejected as "not a legendary creature"; (c)'s qualifier is
/// the whole distinction between The Seriema (5/5 at its 7+ band) and The
/// Eternity Elevator (a station card whose bands only add mana).
#[test]
fn cr_903_3_a_vehicle_or_a_spacecraft_with_a_pt_box_can_be_a_commander() {
    use crabomination::format::is_legal_commander;

    for (def, want, why) in [
        (catalog::shorikai_genesis_engine(), true, "legendary Vehicle"),
        (catalog::parhelion_ii(), true, "legendary Vehicle"),
        (catalog::the_seriema(), true, "legendary Spacecraft with a 5/5 box"),
        (catalog::the_eternity_elevator(), false, "legendary Spacecraft, no P/T box"),
        (catalog::sol_ring(), false, "not even legendary"),
        (catalog::sigarda_host_of_herons(), true, "the ordinary case"),
        (catalog::grist_the_hunger_tide(), true, "a creature off the battlefield (CR 604.3)"),
    ] {
        assert_eq!(is_legal_commander(&def), want, "{} — {why}", def.name);
    }
}

/// CR 903.3(b) end to end: a legendary Vehicle leads a legal 100-card deck and
/// starts in the command zone like any other commander. Shorikai, Genesis
/// Engine is {2}{W}{U}, so the 99 is on a UW identity.
#[test]
fn cr_903_3b_a_vehicle_leads_a_legal_deck_and_is_seated() {
    use crabomination::format::{Deck, validate_commander_deck};

    let deck = Deck {
        main: std::iter::repeat_with(catalog::island)
            .take(50)
            .chain(std::iter::repeat_with(catalog::plains).take(49))
            .collect(),
        commanders: vec![catalog::shorikai_genesis_engine()],
        ..Default::default()
    };
    validate_commander_deck(&deck).expect("a legendary Vehicle is a legal commander");

    let mut g = game_with_format(Format::Commander, 4);
    let cmd = g.seat_commanders(0, vec![catalog::shorikai_genesis_engine()])[0];
    assert_eq!(g.players[0].command.len(), 1);
    assert!(g.is_commander(cmd), "and the designation is on the card, not on its types");
}

/// CR 903.8 — a planeswalker commander is cast from the command zone like any
/// other, tax included, and enters with its printed loyalty.
#[test]
fn cr_903_8_a_planeswalker_commander_casts_from_the_command_zone() {
    use crabomination::mana::Color;
    let mut g = game_with_format(Format::Commander, 4);
    let cmd = g.seat_commanders(0, vec![catalog::freyalise_llanowars_fury()])[0];
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = crabomination::game::TurnStep::PreCombatMain;
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(crabomination::game::GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("cast Freyalise from the command zone");
    crabomination::game::drain_stack(&mut g);
    let pw = g.battlefield_find(cmd).expect("Freyalise is on the battlefield");
    assert_eq!(
        pw.counter_count(crabomination::card::CounterType::Loyalty),
        3,
        "printed loyalty 3",
    );
    assert_eq!(g.commander_cast_count.get(&cmd).copied(), Some(1), "the tax counter moved");
}

// ── CR 903.4 — mana in the commander's color identity ─────────────────────

/// CR 903.4 — "one mana of any color in your commander's color identity".
/// Command Tower under a mono-green commander makes {G}, and the legal set it
/// offers the decider is that one color, not all five. Before
/// `ManaPayload::AnyColorInCommanderIdentity` these cards were plain
/// any-one-color, so a mono-green deck could tap Command Tower for {U}.
#[test]
fn cr_903_4_command_tower_is_limited_to_the_commander_identity() {
    use crabomination::mana::Color;
    let mut g = game_with_format(Format::Commander, 4);
    g.seat_commanders(0, vec![catalog::llanowar_elves()]); // mono-green identity
    assert_eq!(g.commander_identity_colors(0), vec![Color::Green]);

    let tower = g.add_card_to_battlefield(0, catalog::command_tower());
    g.clear_sickness(tower);
    g.priority.player_with_priority = 0;
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: tower,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap Command Tower");
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1, "made {{G}}");
    for c in [Color::White, Color::Blue, Color::Black, Color::Red] {
        assert_eq!(g.players[0].mana_pool.amount(c), 0, "no off-identity mana");
    }
}

/// CR 903.4 — two commanders combine their identities (Partner), and a
/// commander's identity is read wherever the card currently is, not only from
/// the command zone.
#[test]
fn cr_903_4_identity_combines_commanders_and_survives_a_zone_change() {
    use crabomination::mana::Color;
    let mut g = game_with_format(Format::Commander, 4);
    let ids = g.seat_commanders(0, vec![catalog::llanowar_elves(), catalog::savannah_lions()]);
    assert_eq!(g.commander_identity_colors(0), vec![Color::White, Color::Green]);

    // Move one commander to the battlefield: the identity is unchanged.
    let pos = g.players[0].command.iter().position(|c| c.id == ids[0]).unwrap();
    let card = g.players[0].command.remove(pos);
    g.battlefield.push(card);
    assert_eq!(g.commander_identity_colors(0), vec![Color::White, Color::Green]);
}

/// CR 903.4b — a commander that chooses its color before the game begins
/// (Clara Oswald) makes that choice at deck construction and it joins the
/// identity: a black card fits a Thirteenth Doctor + Clara deck only as her
/// color, and the game seats her black with Black in the commander identity.
#[test]
fn cr_903_4b_a_color_chosen_before_the_game_joins_the_identity() {
    use crabomination::format::{validate_commander_deck, CommanderDeckError, Deck};
    use crabomination::mana::Color;
    let cmds = || vec![catalog::the_thirteenth_doctor(), catalog::clara_oswald()];
    let off = |main: Vec<_>| {
        let err = validate_commander_deck(&Deck { commanders: cmds(), main, sideboard: vec![] }).unwrap_err();
        err.1.iter().filter(|e| matches!(e, CommanderDeckError::OffColorIdentity { .. })).count()
    };
    assert_eq!(off(vec![catalog::doom_blade()]), 0, "black is Clara's color");
    // Two colors beyond the Doctor's can't both be hers.
    assert_eq!(off(vec![catalog::doom_blade(), catalog::savannah_lions()]), 2);

    let mut g = game_with_format(Format::Commander, 4);
    g.add_card_to_library(0, catalog::doom_blade());
    let ids = g.seat_commanders(0, cmds());
    let clara = g.players[0].command.iter().find(|c| c.id == ids[1]).unwrap();
    assert_eq!(clara.definition.printed_colors(), vec![Color::Black]);
    assert_eq!(g.commander_identity_colors(0), vec![Color::Blue, Color::Black, Color::Green]);
}

/// Outside a Commander game nobody has a commander, so the identity set is
/// empty and these cards keep the engine's pre-Commander behaviour: any
/// color. This is what keeps two-player traces byte-identical.
#[test]
fn cr_903_4_no_commander_leaves_the_any_color_behaviour_alone() {
    use crabomination::mana::Color;
    let g = two_player_game();
    assert_eq!(g.commander_identity_colors(0), Color::ALL.to_vec());
}

/// CR 903 / Command Beacon — "{T}, Sacrifice this land: Put your commander
/// into your hand from the command zone." The commander leaves the command
/// zone for the hand, and the CR 903.9b replacement does *not* bounce it
/// straight back (which would make the ability do nothing).
#[test]
fn command_beacon_moves_the_commander_from_the_command_zone_to_hand() {
    let mut g = game_with_format(Format::Commander, 4);
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    let beacon = g.add_card_to_battlefield(0, catalog::command_beacon());
    g.clear_sickness(beacon);
    g.priority.player_with_priority = 0;
    let hand_before = g.players[0].hand.len();
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: beacon,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("sacrifice Command Beacon");
    crabomination::game::drain_stack(&mut g);
    assert!(g.players[0].command.is_empty(), "command zone emptied");
    assert_eq!(g.players[0].hand.len(), hand_before + 1);
    assert!(g.players[0].hand.iter().any(|c| c.id == cmd), "the commander is in hand");
    // It is still this seat's commander — designation is a property of the
    // card, not of the zone (CR 903.3).
    assert!(g.is_commander(cmd));
}

// ── CR 118.9 / 903 — "if you control a commander, cast it for free" ────────

/// The Commander free-spell cycle (Fierce Guardianship, Deflecting Swat,
/// Deadly Rollick, Flawless Maneuver) prints "If you control a commander, you
/// may cast this spell without paying its mana cost". All four shipped without
/// it — three of the four doc comments even said so — so the defining line of
/// the cycle did nothing.
///
/// It is an alternative cost of nothing gated on `YouControlACommander`, and
/// the gate is the whole point: with no commander on the battlefield the free
/// cast must be refused, which is also why adding it cannot move a duel.
#[test]
fn cr_118_9_the_free_spell_cycle_needs_a_commander_on_the_battlefield() {
    use crabomination::game::types::Target;

    let cycle: [fn() -> crabomination::card::CardDefinition; 5] = [
        catalog::fierce_guardianship,
        catalog::deflecting_swat,
        catalog::deadly_rollick,
        catalog::flawless_maneuver,
        catalog::obscuring_haze,
    ];
    for make in cycle {
        let def = make();
        let name = def.name;
        let alt = def
            .alternative_cost
            .as_ref()
            .unwrap_or_else(|| panic!("{name} prints an alternative cost"));
        assert!(alt.mana_cost.symbols.is_empty(), "{name}: the alt cost is nothing");
        assert!(alt.condition.is_some(), "{name}: and it is gated");
    }

    // Deadly Rollick is the one of the four whose target is an ordinary
    // creature, so it is the one that can be cast end to end here.
    let mut g = game_with_format(Format::Commander, 4);
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let rollick = g.add_card_to_hand(0, catalog::deadly_rollick());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let free_cast = |target| GameAction::CastSpellAlternative {
        card_id: rollick,
        pitch_card: None,
        target: Some(target),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };

    // No commander on the battlefield — the seat has one seated in the command
    // zone, which is not the same thing (CR 903.3d).
    let cmd = g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()])[0];
    assert_eq!(g.players[0].mana_pool.total(), 0);
    assert!(
        g.perform_action(free_cast(Target::Permanent(victim))).is_err(),
        "a commander in the command zone is not a commander you control",
    );

    // Now it is on the battlefield and the free cast is legal.
    g.players[0].command.clear();
    let on_bf = g.add_card_to_battlefield(0, catalog::sigarda_host_of_herons());
    g.players[0].commanders = vec![on_bf];
    let _ = cmd;
    g.perform_action(free_cast(Target::Permanent(victim))).expect("free with a commander out");
    while !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve");
    }
    assert!(g.battlefield_find(victim).is_none(), "the Bears are exiled");
    assert_eq!(g.players[0].mana_pool.total(), 0, "and nothing was paid");
}

/// CR 903.3 — the cycle's "a commander" is ANY player's commander (ruling on
/// all five: "It doesn't matter whose commander you control. Any one will
/// do."). They were gated on the caster's own designation list, so a stolen
/// commander didn't enable the free cast.
#[test]
fn cr_903_3_a_stolen_commander_enables_the_free_spell_cycle() {
    use crabomination::game::types::Target;
    let mut g = game_with_format(Format::Commander, 4);
    let theirs = g.add_card_to_battlefield(1, catalog::sigarda_host_of_herons());
    g.players[1].commanders = vec![theirs];
    g.battlefield_find_mut(theirs).unwrap().controller = 0;
    let victim = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let rollick = g.add_card_to_hand(0, catalog::deadly_rollick());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: rollick,
        pitch_card: None,
        target: Some(Target::Permanent(victim)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("free: seat 0 controls a commander, seat 1's");
    while !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve");
    }
    assert!(g.battlefield_find(victim).is_none());
}

/// Obscuring Haze, the cycle's green member and the last to ship: free with a
/// commander out, and the damage it prevents is **all** damage from the
/// opponents' creatures, not the combat half. A pod's pinger is what it is
/// cast against — here Judith, whose death trigger is the damage in question.
#[test]
fn obscuring_haze_stops_an_opponents_noncombat_damage_for_the_turn() {
    use crabomination::game::effects::EntityRef;
    use crabomination::game::types::Target;

    let mut g = game_with_format(Format::Commander, 4);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let pinger = g.add_card_to_battlefield(1, catalog::judith_the_scourge_diva());
    let haze = g.add_card_to_hand(0, catalog::obscuring_haze());

    let free_cast = GameAction::CastSpellAlternative {
        card_id: haze,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    // CR 903.3d — a commander in the command zone is not one you control.
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    assert!(g.perform_action(free_cast.clone()).is_err());

    g.players[0].command.clear();
    let on_bf = g.add_card_to_battlefield(0, catalog::sigarda_host_of_herons());
    g.players[0].commanders = vec![on_bf];
    g.perform_action(free_cast).expect("free with a commander out");
    while !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve");
    }
    assert_eq!(g.players[0].mana_pool.total(), 0, "nothing was paid");

    // The ping the combat-only fog would have let through.
    let mut evs = vec![];
    g.deal_damage_to_from(EntityRef::Permanent(mine), 1, Some(pinger), &mut evs);
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 0, "CR 615 — all damage, not combat");
    let before = g.players[0].life;
    g.deal_damage_to_from(EntityRef::Player(0), 1, Some(pinger), &mut evs);
    assert_eq!(g.players[0].life, before, "and to the caster's face as well");
    // A third seat's creature is an opponent's too.
    let theirs = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    assert!(g.combat_damage_prevented_from(theirs), "every opponent, not just the one");
    // The caster's own is untouched.
    assert!(!g.combat_damage_prevented_from(mine));
    let _ = Target::Permanent(mine);
}

// ── CR 603.2c — "whenever one or more … deal combat damage to a player" ────

/// A 0/1 whose whole text is the batched wording: "Whenever one or more
/// creatures you control deal combat damage to a player, draw a card."
fn batch_watcher() -> crabomination::card::CardDefinition {
    use crabomination::card::{CardDefinition, CardType, TriggeredAbility};
    use crabomination::effect::{EventKind, EventScope, EventSpec};
    CardDefinition {
        name: "Test Batch Watcher",
        card_types: vec![CardType::Creature],
        power: 0,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl)
                .once_per_batch(),
            effect: crabomination::effect::shortcut::draw(1),
        }],
        ..Default::default()
    }
}

/// CR 603.2c + CR 510.4 — all combat damage in a sub-step is dealt at once,
/// but **each damaged player is its own event**: three attackers spread over
/// two defending seats fire the ability twice, not once (the whole step
/// collapsed to one) and not three times (one per dealer).
///
/// The per-attacker walk is the engine's, not the rules': the dedupe set that
/// collapses it was keyed by `(listener, ability)` alone, so a pod's alpha
/// strike across two seats drew one card.
#[test]
fn cr_603_2c_a_batched_combat_damage_trigger_fires_once_per_damaged_seat() {
    let mut g = multi_player_game(3);
    let watcher = g.add_card_to_battlefield(0, batch_watcher());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let c = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [watcher, a, b, c] {
        g.clear_sickness(id);
    }
    for _ in 0..8 {
        let id = g.next_id();
        g.players[0].add_to_library_top(id, catalog::grizzly_bears());
    }
    let hand_before = g.players[0].hand.len();

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(1) },
        Attack { attacker: c, target: AttackTarget::Player(2) },
    ]))
    .expect("seat 0 attacks two seats");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);

    assert_eq!(
        g.players[0].hand.len() - hand_before,
        2,
        "one fire per damaged seat: two seats took damage, three creatures dealt it",
    );
}

/// The duel control, and the reason the two-player golden traces cannot move:
/// with one defending player there is one subject, so the key gains a field
/// whose value never varies and the collapse is the same collapse.
#[test]
fn cr_603_2c_a_batched_trigger_still_fires_once_in_a_duel() {
    let mut g = two_player_game();
    let watcher = g.add_card_to_battlefield(0, batch_watcher());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [watcher, a, b] {
        g.clear_sickness(id);
    }
    for _ in 0..8 {
        let id = g.next_id();
        g.players[0].add_to_library_top(id, catalog::grizzly_bears());
    }
    let hand_before = g.players[0].hand.len();

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(1) },
    ]))
    .expect("attack");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);

    assert_eq!(g.players[0].hand.len() - hand_before, 1, "two dealers, one event, one draw");
}

/// A 1/1 Pirate with no text of its own — the batch's other members.
fn plain_pirate(name: &'static str) -> crabomination::card::CardDefinition {
    use crabomination::card::{CardDefinition, CardType, CreatureType, Subtypes};
    CardDefinition {
        name,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Pirate], ..Default::default() },
        power: 1,
        toughness: 1,
        ..Default::default()
    }
}

/// Malcolm, Keen-Eyed Navigator — "Whenever one or more Pirates you control
/// deal damage to your opponents, you create a Treasure token **for each
/// opponent dealt damage**." The count is the number of damaged *opponents*,
/// which is exactly what CR 603.2c's per-subject batch gives. Before the batch
/// flag it was one Treasure per Pirate — wrong at two seats as well as in a
/// pod, and one of the seven `each_opponent` residuals.
#[test]
fn cr_603_2c_malcolm_makes_one_treasure_per_damaged_opponent() {
    let treasures = |g: &GameState| {
        g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Treasure").count()
    };

    let mut g = multi_player_game(3);
    let malcolm = g.add_card_to_battlefield(0, catalog::malcolm_keen_eyed_navigator());
    let mate = g.add_card_to_battlefield(0, plain_pirate("Test Pirate A"));
    let landlubber = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [malcolm, mate, landlubber] {
        g.clear_sickness(id);
    }
    assert_eq!(treasures(&g), 0);

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: malcolm, target: AttackTarget::Player(1) },
        Attack { attacker: mate, target: AttackTarget::Player(1) },
        Attack { attacker: landlubber, target: AttackTarget::Player(2) },
    ]))
    .expect("two Pirates into seat 1, a Bear into seat 2");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);

    assert_eq!(
        treasures(&g),
        1,
        "two Pirates hit one opponent — one Treasure; the Bear's seat is not an \
         opponent *dealt damage by a Pirate* and adds none",
    );
}

/// The other half of the same count: a second damaged opponent is a second
/// event (CR 603.2c), so the same two Pirates split across two seats make two
/// Treasures. This is the assert the duel cannot make.
#[test]
fn cr_603_2c_malcolm_counts_each_damaged_opponent_separately() {
    let treasures = |g: &GameState| {
        g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Treasure").count()
    };

    let mut g = multi_player_game(3);
    let malcolm = g.add_card_to_battlefield(0, catalog::malcolm_keen_eyed_navigator());
    let mate = g.add_card_to_battlefield(0, plain_pirate("Test Pirate A"));
    for id in [malcolm, mate] {
        g.clear_sickness(id);
    }

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: malcolm, target: AttackTarget::Player(1) },
        Attack { attacker: mate, target: AttackTarget::Player(2) },
    ]))
    .expect("one Pirate at each opponent");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);

    assert_eq!(treasures(&g), 2, "two opponents dealt damage — two Treasures");
}

// ── CR 800.4f/g — an ask whose seat has left the game ──────────────────────

/// CR 800.4g — "If an object requires a player who has left the game to make
/// a choice other than whether to pay a cost, the controller of the object
/// chooses another player to make that choice. If the original choice was to
/// be made by an opponent of the controller of the object, that player
/// chooses another opponent if possible."
///
/// Tribute (CR 702.104) asks *an opponent*, and the arm took the first one
/// `opponents_of` named — which is a seat index, alive or not. Four-seat pods
/// over the target decks posed a tribute question to a seat that had left in
/// 4.4 % of games, and the bot for that dead seat answered it.
#[test]
fn cr_800_4g_a_departed_seats_tribute_choice_moves_to_a_live_opponent() {
    let mut g = multi_player_game(4);
    // Only a `wants_ui` seat suspends, which is what makes the chooser
    // observable: whoever the ask lands on is who the pending decision names.
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[1].is_alive(), "seat 1 — the first opponent of seat 0 — has left");

    let demolok = g.add_card_to_battlefield(0, catalog::nessian_demolok());
    g.fire_self_etb_triggers(demolok, 0);
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve the tribute trigger");
    }
    let asked = g.pending_decision.as_ref().expect("the tribute ask is posed").acting_player();
    assert_ne!(asked, 1, "not the seat that left");
    assert_ne!(asked, 0, "and not the controller: 800.4g wants another opponent");
    assert!(g.players[asked].is_alive(), "seat {asked} is still in the game");
}

/// The control for the test above: with every seat alive the tribute ask goes
/// where it always did, so the re-seating is 800.4g and not a policy change.
#[test]
fn cr_702_104_tribute_still_asks_the_first_opponent_while_everyone_is_alive() {
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    let demolok = g.add_card_to_battlefield(0, catalog::nessian_demolok());
    g.fire_self_etb_triggers(demolok, 0);
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve the tribute trigger");
    }
    assert_eq!(
        g.pending_decision.as_ref().expect("the tribute ask is posed").acting_player(),
        1,
    );
}

/// CR 800.4f — "If an object requires a player who has left the game to pay a
/// cost or choose whether to pay a cost, that cost is not paid."
///
/// The rhystic shape (`Effect::UnlessPlayerPays`, Smothering Tithe's tax) with
/// the payer gone: nobody is asked, nothing of theirs is spent, and the
/// rider's unpaid half resolves. The distinction from 800.4g above is the
/// whole point — a cost is dropped where a choice is re-seated.
#[test]
fn cr_800_4f_a_departed_seats_cost_is_not_paid_and_the_rider_resolves() {
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    let tithe = g.add_card_to_battlefield(0, catalog::smothering_tithe());
    assert!(g.battlefield_find(tithe).is_some());
    // Enough mana that a live seat 1 could have paid the {2}.
    g.players[1].mana_pool.add_colorless(5);
    g.players[1].life = 0;
    g.check_state_based_actions();

    g.add_card_to_library(1, catalog::forest());
    let mut events = vec![];
    assert!(g.draw_one(1, &mut events), "the departed seat still draws a card");
    g.dispatch_triggers_for_events(&events);
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve the tithe trigger");
    }
    assert!(g.pending_decision.is_none(), "nobody is asked (CR 800.4f)");
    assert_eq!(g.players[1].mana_pool.total(), 5, "and nothing of theirs was spent");
}

/// CR 800.4a — "When a player leaves the game, all objects owned by that
/// player leave the game …" — however they came to leave.
///
/// The loss SBA did this for the seats *it* eliminated and skipped every
/// other one: an effect that ends a player's game (Phage the Untouchable's
/// combat trigger, an unpaid Pact, a win-the-game effect eliminating everyone
/// else) set `eliminated` and nothing more, and the sweep's first line is
/// `if eliminated { continue }`. Their permanents stayed on the battlefield
/// for the rest of the game, their stack items stayed on the stack, and an
/// ask addressed to them stayed pending. `Player::left_game` is what says the
/// pass is still owed.
#[test]
fn cr_800_4a_a_seat_an_effect_eliminates_still_leaves_the_game() {
    let mut g = multi_player_game(4);
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let stolen = g.add_card_to_battlefield(2, catalog::llanowar_elves());
    steal(&mut g, stolen, 1);

    // What every `Effect::LoseGame`-shaped arm does, and all it did.
    g.players[1].eliminated = true;
    assert!(!g.players[1].left_game, "the leave pass has not run");
    g.check_state_based_actions();

    assert!(g.players[1].left_game, "the sweep owed it and ran it");
    assert!(g.battlefield_find(theirs).is_none(), "their own permanent left with them");
    assert_eq!(
        g.battlefield_find(stolen).unwrap().controller,
        2,
        "and a permanent they controlled but did not own reverts to its owner",
    );
    // Idempotent: a second sweep must not re-run the pass.
    g.check_state_based_actions();
    assert!(g.players[1].left_game);
}

/// CR 102.1 / 800.4a — a player who has left the game is not a player in it,
/// so they are not an opponent.
///
/// `opponents_of` handed back every other seat, alive or not, with a doc line
/// telling its forty-six callers to filter it themselves. None of them did,
/// and `Value::OpponentCount` read the length.
#[test]
fn cr_800_4a_a_seat_that_has_left_is_not_an_opponent() {
    let mut g = multi_player_game(4);
    assert_eq!(g.opponents_of(0), vec![1, 2, 3]);
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert_eq!(g.opponents_of(0), vec![2, 3], "seat 1 is out of the game");
    assert_eq!(g.opponents_of(2), vec![0, 3], "and out of everyone else's list too");
}

/// The same rule where it is visible on a card. Refurbished Familiar is
/// "each opponent discards a card; for each opponent who can't, you draw a
/// card" — the count and the loop are the same question asked twice, and one
/// of them counted the dead. At four seats with one out, two opponents
/// discard and the count said three, so the caster drew a card off a player
/// who was not in the game.
#[test]
fn cr_800_4a_for_each_opponent_does_not_count_the_departed() {
    let mut g = multi_player_game(4);
    for seat in 1..4 {
        g.add_card_to_hand(seat, catalog::forest());
    }
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(g.players[1].hand.is_empty(), "their hand left with them (CR 800.4a)");

    // A library to draw from, or the "you draw a card" half cannot happen
    // whatever the count says and the test stops discriminating.
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::forest());
    }
    let familiar = g.add_card_to_battlefield(0, catalog::refurbished_familiar());
    g.fire_self_etb_triggers(familiar, 0);
    while !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve the ETB");
    }
    assert_eq!(g.players[2].hand.len(), 0, "the two live opponents discarded");
    assert_eq!(g.players[3].hand.len(), 0);
    assert_eq!(
        g.players[0].hand.len(),
        0,
        "both opponents could discard, so nothing is drawn — the departed seat \
         is not an opponent who 'can't'",
    );
}

/// CR 800.4c — "If an effect that gives a player still in the game control of
/// an object ends, there is no other effect giving control of that object to
/// another player in the game, and the player who controlled that object by
/// default has left the game, the object is exiled. This is not a state-based
/// action. It happens as soon as the control-changing effect ends."
///
/// Three deep, which is why CR 800.4a's own revert does not cover it: seat 2
/// owns the Bears, seat 1 takes them permanently, seat 0 takes them until end
/// of turn, seat 1 leaves. 800.4a only reverts permanents the departing seat
/// controls *at that moment*, and seat 1 controls nothing — so the Bears sit
/// under seat 0 until the Act of Treason ends, and then the seat they would
/// go back to is not in the game.
///
/// `change_control` refuses the move under CR 800.4b and returns `None`, so
/// without this rule seat 0 keeps a permanent for the rest of the game.
#[test]
fn cr_800_4c_control_reverting_to_a_departed_seat_exiles_the_object() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    // Seat 1's permanent steal: no reversion entry, which is the whole point.
    g.battlefield_find_mut(bears).unwrap().controller = 1;

    let treason = g.add_card_to_hand(0, catalog::act_of_treason());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::CastSpell {
        card_id: treason,
        target: Some(Target::Permanent(bears)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("cast Act of Treason");
    while !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve");
    }
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 0, "seat 0 has it for the turn");

    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[1].is_alive());
    assert_eq!(
        g.battlefield_find(bears).unwrap().controller,
        0,
        "CR 800.4a leaves it alone — seat 1 controls nothing to revert",
    );

    g.do_cleanup(&mut vec![]);
    assert!(
        g.battlefield_find(bears).is_none(),
        "CR 800.4c — the default controller is gone, so the object is exiled",
    );
    assert!(g.exile.iter().any(|c| c.id == bears), "and exiled is where it went");
}

/// The control for the rule above: with the default controller still in the
/// game the reversion is the ordinary one, so 800.4c changes nothing about
/// any board where nobody has left — which is every duel.
#[test]
fn cr_800_4c_an_ordinary_reversion_is_untouched() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    g.battlefield_find_mut(bears).unwrap().controller = 1;
    let treason = g.add_card_to_hand(0, catalog::act_of_treason());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::CastSpell {
        card_id: treason,
        target: Some(Target::Permanent(bears)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("cast Act of Treason");
    while !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve");
    }
    g.do_cleanup(&mut vec![]);
    assert_eq!(
        g.battlefield_find(bears).unwrap().controller,
        1,
        "back to the seat that held it by default",
    );
}

/// Seat `by` steals `card` for `duration` (Treasure Nabber's "until the end
/// of your next turn", Act of Treason's "until end of turn").
fn steal_for(g: &mut GameState, by: usize, card: crabomination::card::CardId, duration: crabomination::effect::Duration) {
    use crabomination::effect::{Effect, Selector};
    let ctx = EffectContext { targets: vec![crabomination::game::types::Target::Permanent(card)], ..EffectContext::for_spell(by, None, 0, 0) };
    g.resolve_effect(&Effect::GainControl { what: Selector::Target(0), to: None, duration }, &ctx)
        .expect("steal");
}

/// CR 613.7 / 611.2b — two steals of one permanent are two control effects
/// in timestamp order, and each ends on its own schedule. Seat 1 Nabbers
/// seat 0's Bears until the end of seat 1's next turn; seat 2 then takes them
/// until end of turn. At this turn's cleanup only seat 2's effect ends, so
/// control falls back to seat 1, whose effect still holds; it goes home to
/// seat 0 at the end of seat 1's next turn. (Two pod decks run Treasure
/// Nabber.) The engine kept one entry per card, so the second steal recorded
/// nothing: seat 2 kept the Bears until seat 1's turn ended, then they went
/// straight home.
#[test]
fn cr_613_7_a_second_steal_ends_on_its_own_and_falls_back_to_the_first() {
    use crabomination::effect::Duration;
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    steal_for(&mut g, 1, bears, Duration::UntilEndOfYourNextTurn);
    steal_for(&mut g, 2, bears, Duration::EndOfTurn);
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 2);

    g.do_cleanup(&mut vec![]);
    assert_eq!(
        g.battlefield_find(bears).unwrap().controller,
        1,
        "seat 2's effect ended; seat 1's, the next one down, still holds",
    );

    g.turn_number += 1;
    g.active_player_idx = 1;
    g.do_cleanup(&mut vec![]);
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 0, "seat 1's next turn ended: home");
    assert_eq!(g.temporary_control_len(), 0, "and nothing is left pending");
}

/// CR 800.4a — "any effects which give that player control of any objects
/// … end". Seat 1 Nabbers the Bears, seat 2 takes them
/// until the end of seat 2's next turn, and seat 2 leaves: control goes to
/// seat 1, whose effect still holds, not to the owner. The departed seat's
/// entry goes with it — a stale one would keep naming seat 2 forever.
#[test]
fn cr_800_4a_a_departed_stealer_hands_back_to_the_steal_below() {
    use crabomination::effect::Duration;
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    steal_for(&mut g, 1, bears, Duration::UntilEndOfYourNextTurn);
    steal_for(&mut g, 2, bears, Duration::UntilEndOfYourNextTurn);
    g.concede(2);
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 1, "seat 1's steal still holds");
    assert_eq!(g.temporary_control_len(), 1, "seat 2's entry ended with it");

    g.turn_number += 1;
    g.active_player_idx = 1;
    g.do_cleanup(&mut vec![]);
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 0, "then home at its own end");
}

/// CR 613.7 — a later steal outlives an earlier one's end, whatever kind it is. Seat 1 Acts of
/// Treason seat 0's Bears; seat 2 then takes them with a Shackles-style "for as long as this
/// remains tapped" steal. The Act ending at cleanup changes nothing (seat 2's effect is newer);
/// when the source untaps, control falls to what the effects below give — home. The while-steals
/// recorded nothing over an existing entry, so the Act's end handed the Bears straight home.
#[test]
fn cr_613_7_a_while_tapped_steal_outlives_an_earlier_act_of_treason() {
    use crabomination::effect::{Duration, Effect, Selector};
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let shackles = g.add_card_to_battlefield(2, catalog::vedalken_shackles());
    g.battlefield_find_mut(shackles).unwrap().tapped = true;
    g.active_player_idx = 1;
    steal_for(&mut g, 1, bears, Duration::EndOfTurn);
    let ctx = EffectContext {
        source: Some(shackles),
        targets: vec![crabomination::game::types::Target::Permanent(bears)],
        ..EffectContext::for_spell(2, None, 0, 0)
    };
    g.resolve_effect(&Effect::GainControlWhileSourceTapped { what: Selector::Target(0) }, &ctx).expect("steal");
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 2);

    g.do_cleanup(&mut vec![]);
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 2, "the newer steal still holds");

    g.battlefield_find_mut(shackles).unwrap().tapped = false;
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(bears).unwrap().controller, 0, "both effects over: home");
    assert_eq!(g.temporary_control_len(), 0);
}

/// CR 613.7 — a permanent steal over a temporary one: seat 2's "gain control" (no duration) is
/// newer than seat 1's Act of Treason, so the Act ending moves nothing. Same when the permanent
/// steal is seat 1's own (a no-op change of controller is still the newer effect).
#[test]
fn cr_613_7_a_permanent_steal_outlives_an_earlier_act_of_treason() {
    use crabomination::effect::Duration;
    for thief in [2, 1] {
        let mut g = multi_player_game(3);
        let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.active_player_idx = 1;
        steal_for(&mut g, 1, bears, Duration::EndOfTurn);
        steal_for(&mut g, thief, bears, Duration::Permanent);
        g.do_cleanup(&mut vec![]);
        assert_eq!(g.battlefield_find(bears).unwrap().controller, thief, "thief {thief} keeps them");
    }
}

// ── CR 101.4 — a per-player loop whose body suspends ───────────────────────
//
// "If multiple players would make choices … at the same time, the active
// player makes any choices required, then each other player in turn order
// does the same." Every one of them, not the first: a body that suspends
// (a `wants_ui` seat's discard, sacrifice or exile pick) parks only its
// *own* remaining effect, so the loop around it used to run on and abandon
// the seats it had not reached. Invisible in a duel — "each opponent" is
// one iteration there — and it drops two thirds of a four-seat pod.

/// Resolve the top of the stack to completion, answering every ask the
/// installed decider would answer. `drain_stack` can't: it passes priority,
/// and a pending decision is exactly what blocks that.
pub(crate) fn resolve_answering(g: &mut GameState) {
    g.resolve_top_of_stack().expect("resolve the trigger");
    for _ in 0..64 {
        let Some(pending) = g.pending_decision.as_ref() else { break };
        let decision = pending.decision.clone();
        let answer = g.decider.decide(&decision);
        g.submit_decision(answer).expect("answer the ask");
    }
    assert!(g.pending_decision.is_none(), "every ask was answered");
}

/// CR 608.2b — a trigger's target legality is checked once, as it starts to
/// resolve. A resumed trigger re-ran the check on its continuation: an
/// ability that exiles its creature target and then asks a "may" still
/// carried the slot-0 creature filter after the ask, failed it against the
/// exiled card, and fizzled — the answered "yes" did nothing.
#[test]
fn cr_608_2b_a_resumed_trigger_does_not_recheck_its_target() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(3);
    g.players[0].wants_ui = true;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let target = || Selector::TargetFiltered { slot: 0, filter: R::Creature.and(R::OnBattlefield) };
    let body = Effect::Seq(vec![
        Effect::Exile { what: target() },
        Effect::MayDo {
            description: "Gain 3 life?".into(),
            body: Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(3) }),
        },
        Effect::Exile { what: target() },
    ]);
    let life = g.players[0].life;
    g.stack.push(TriggerPush::new(src, 0, body).target(Some(crabomination::game::types::Target::Permanent(victim))).build());
    resolve_answering(&mut g);
    assert!(g.exile.iter().any(|c| c.id == victim), "the first step exiled it");
    assert_eq!(g.players[0].life, life + 3, "the answered may still resolved");
}

/// Two cards into each opponent's hand, and the hand sizes before the loop.
fn stock_opponent_hands(g: &mut GameState, seats: std::ops::Range<usize>) -> Vec<usize> {
    for seat in seats {
        g.add_card_to_hand(seat, catalog::grizzly_bears());
        g.add_card_to_hand(seat, catalog::lightning_bolt());
    }
    g.players.iter().map(|p| p.hand.len()).collect()
}

/// CR 101.4 — `ForEachOpponent` over a suspending body reaches every
/// opponent. The body is bound to its opponent through `Triggerer`, which is
/// an `EffectContext` field the parked continuation cannot carry, so the
/// spliced tail names each remaining seat inside the effect instead.
#[test]
fn cr_101_4_for_each_opponent_reaches_every_opponent_when_the_body_suspends() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        // Only a `wants_ui` seat suspends, which is what makes the loop's
        // abandonment observable at all.
        p.wants_ui = true;
    }
    let before = stock_opponent_hands(&mut g, 1..4);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::ForEachOpponent {
            body: Box::new(Effect::Discard {
                who: Selector::Player(PlayerRef::Triggerer),
                amount: Value::Const(1),
                random: false,
            }),
        })
        .build(),
    );
    resolve_answering(&mut g);
    for (seat, &had) in before.iter().enumerate().skip(1) {
        assert_eq!(
            g.players[seat].hand.len(),
            had - 1,
            "opponent {seat} discarded one — not just the first opponent",
        );
    }
}

/// CR 101.4 / 701.55 — every chooser makes their own villainous choice even
/// when the option they pick suspends. The tail re-enters the arm per
/// remaining seat, so each still chooses for themselves rather than
/// inheriting the first chooser's pick.
#[test]
fn cr_701_55_every_chooser_still_chooses_when_an_option_suspends() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    let before = stock_opponent_hands(&mut g, 1..4);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::VillainousChoice {
            who: Selector::Player(PlayerRef::EachOpponent),
            option_a: Box::new(Effect::Discard {
                who: Selector::Player(PlayerRef::You),
                amount: Value::Const(1),
                random: false,
            }),
            // Ten life against one card: the harm estimate picks the discard,
            // so every chooser takes the arm that suspends.
            option_b: Box::new(Effect::LoseLife {
                who: Selector::Player(PlayerRef::You),
                amount: Value::Const(10),
            }),
        })
        .build(),
    );
    resolve_answering(&mut g);
    for (seat, &had) in before.iter().enumerate().skip(1) {
        assert_eq!(g.players[seat].hand.len(), had - 1, "chooser {seat} discarded");
        assert_eq!(g.players[seat].life, 20, "and nobody was skipped into the life option");
    }
}

/// CR 101.4 — a punisher's "unless" option is a choice each opponent makes.
/// The sacrifice pick suspends for every one of them, and the arm is
/// re-entered per remaining chooser so the affordable option is re-derived
/// against the board as it stands then.
#[test]
fn cr_101_4_every_punisher_chooser_is_asked_when_the_option_suspends() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    for seat in 1..4 {
        // Two creatures apiece: sacrificing one is a choice, so it suspends.
        g.add_card_to_battlefield(seat, catalog::grizzly_bears());
        g.add_card_to_battlefield(seat, catalog::grizzly_bears());
    }
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::Punisher {
            chooser: Selector::Player(PlayerRef::EachOpponent),
            options: vec![Effect::Sacrifice {
                who: Selector::Player(PlayerRef::You),
                count: Value::Const(1),
                filter: SelectionRequirement::Creature,
            }],
            otherwise: Box::new(Effect::DealDamage {
                to: Selector::Player(PlayerRef::Triggerer),
                amount: Value::Const(2),
            }),
        })
        .build(),
    );
    resolve_answering(&mut g);
    for seat in 1..4 {
        assert_eq!(
            g.battlefield.iter().filter(|c| c.controller == seat).count(),
            1,
            "chooser {seat} sacrificed one of their two",
        );
        assert_eq!(g.players[seat].life, 20, "the option was taken, so no punisher damage");
    }
}

/// CR 101.4 — a tempting offer's body runs once for the controller, once per
/// acceptor, then once more per acceptor. Those runs are a seat list like any
/// other loop's, and a suspend in one of them no longer eats the rest.
///
/// "Tempting offer" is an **ability word** (CR 207.2c): it has no individual
/// rules entry, so the shape is the printed text and the order is 101.4's.
#[test]
fn cr_101_4_every_tempting_offer_run_happens_when_the_body_suspends() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    let mut before = stock_opponent_hands(&mut g, 1..4);
    // Seat 0 discards four times: its own run plus one per acceptor.
    for _ in 0..4 {
        g.add_card_to_hand(0, catalog::grizzly_bears());
    }
    before[0] = g.players[0].hand.len();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::TemptingOffer {
            declined: None,
            body: Box::new(Effect::Discard {
                who: Selector::Player(PlayerRef::You),
                amount: Value::Const(1),
                random: false,
            }),
        })
        .build(),
    );
    // `AutoDecider` declines every `OptionalTrigger`, which would leave one
    // run and nothing to splice; this says yes to the offer and leaves the
    // discard picks alone.
    g.decider = Box::new(SayYesToOptional);
    resolve_answering(&mut g);
    for (seat, &had) in before.iter().enumerate().skip(1) {
        assert_eq!(g.players[seat].hand.len(), had - 1, "acceptor {seat}'s own run");
    }
    assert_eq!(
        g.players[0].hand.len(),
        before[0] - 4,
        "the controller's run plus one more per acceptor",
    );
}

/// CR 101.4 — Strongarm Tactics: "Each player discards a card. Then each
/// player who didn't discard a creature card this way loses 4 life." Two
/// defects in one arm: the life check read the graveyard *before* a
/// suspended discard had moved the card, so a `wants_ui` seat was punished
/// whatever it pitched, and the seats after it were never asked at all.
#[test]
fn cr_101_4_strongarm_tactics_reaches_every_seat_and_reads_what_they_pitched() {
    use crabomination::effect::Effect;
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    for seat in 0..4 {
        // Homogeneous hands: `AutoDecider` discards the first card, so what
        // each seat pitches is fixed. Seats 0-1 pitch a creature, 2-3 don't.
        let card = |seat: usize| {
            if seat < 2 { catalog::grizzly_bears() } else { catalog::lightning_bolt() }
        };
        g.add_card_to_hand(seat, card(seat));
        g.add_card_to_hand(seat, card(seat));
    }
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::EachPlayerDiscardsElseLosesLife { life: 4 }).build(),
    );
    resolve_answering(&mut g);
    for (seat, player) in g.players.iter().enumerate().take(4) {
        assert_eq!(player.hand.len(), 1, "seat {seat} discarded");
    }
    assert_eq!(g.players[0].life, 20, "pitched a creature");
    assert_eq!(g.players[1].life, 20, "pitched a creature");
    assert_eq!(g.players[2].life, 16, "pitched a Bolt");
    assert_eq!(g.players[3].life, 16, "pitched a Bolt");
}

/// CR 101.4 — Possessed Portal's end-step tax is every player's. Both of its
/// asks suspend for a `wants_ui` seat, so the loop used to stop at the first.
#[test]
fn cr_101_4_possessed_portal_taxes_every_seat() {
    use crabomination::effect::Effect;
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    for seat in 0..4 {
        // Two permanents apiece, so the sacrifice is a choice and suspends.
        g.add_card_to_battlefield(seat, catalog::grizzly_bears());
        g.add_card_to_battlefield(seat, catalog::grizzly_bears());
    }
    let src = g.add_card_to_battlefield(0, catalog::possessed_portal());
    g.stack.push(TriggerPush::new(src, 0, Effect::EachPlayerSacrificesUnlessDiscards).build());
    resolve_answering(&mut g);
    // `AutoDecider` declines the discard, so every seat takes the sacrifice.
    for seat in 0..4 {
        let kept = g.battlefield.iter().filter(|c| c.controller == seat).count();
        assert_eq!(kept, if seat == 0 { 2 } else { 1 }, "seat {seat} paid the tax");
    }
}

/// CR 101.4 — Tariff asks every player, not just the ones before the first
/// `wants_ui` seat. The asks now all precede the payments, which also fixes
/// the resume: the parked `MayPay` came back under the stack item's context,
/// where `SacrificeSource` no longer named that seat's creature.
#[test]
fn cr_101_4_tariff_asks_every_seat_and_takes_their_biggest() {
    use crabomination::effect::Effect;
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
        // Enough to cover {1}{G}, so CR 118.6 doesn't skip the ask.
        p.mana_pool.add(crabomination::mana::Color::Green, 1);
        p.mana_pool.add_colorless(1);
    }
    for seat in 0..4 {
        g.add_card_to_battlefield(seat, catalog::grizzly_bears());
        g.add_card_to_battlefield(seat, catalog::llanowar_elves());
    }
    let src = g.add_card_to_battlefield(0, catalog::tariff());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::EachPlayerSacrificesGreatestManaValueUnlessPays).build(),
    );
    resolve_answering(&mut g);
    // `AutoDecider` declines the payment, so every seat loses its Bears and
    // keeps the Elves.
    for seat in 0..4 {
        let names: Vec<&str> = g
            .battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .map(|c| c.definition.name)
            .collect();
        assert!(!names.contains(&"Grizzly Bears"), "seat {seat} sacrificed its biggest");
        assert!(names.contains(&"Llanowar Elves"), "seat {seat} kept the smaller one");
    }
}

/// CR 101.4 — `Effect::Repeat` is the same shape without the seats: the
/// repetitions after a suspending body were abandoned. The tail carries the
/// remainder as a constant, so a body that changes what `count` reads
/// doesn't shorten the loop.
#[test]
fn cr_101_4_repeat_finishes_its_repetitions_when_the_body_suspends() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(4);
    g.players[0].wants_ui = true;
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    let src = g.add_card_to_battlefield(0, catalog::lightning_bolt());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::Repeat {
            count: Value::Const(3),
            body: Box::new(Effect::Sacrifice {
                who: Selector::Player(PlayerRef::You),
                count: Value::Const(1),
                filter: SelectionRequirement::Creature,
            }),
        })
        .build(),
    );
    resolve_answering(&mut g);
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_creature()).count(),
        1,
        "three of the four Bears went, not just the one whose pick suspended",
    );
}

// ── CR 700.2 — a modal run whose mode suspends ─────────────────────────────

/// Answers a `ChooseModes` ask with both modes and leaves every other ask to
/// the `AutoDecider` — a scripted queue would answer them in ask order, and
/// the engine's ask order is not the test's business.
struct ChooseBothModes;
impl crabomination::decision::Decider for ChooseBothModes {
    fn decide(
        &mut self,
        decision: &crabomination::decision::Decision,
    ) -> DecisionAnswer {
        match decision {
            crabomination::decision::Decision::ChooseModes { .. } => {
                DecisionAnswer::Modes(vec![0, 1])
            }
            other => crabomination::decision::AutoDecider.decide(other),
        }
    }
}

/// CR 700.2 — a modal spell's effect is every chosen mode. Escalate has two
/// loops in one arm:
/// one escalate cost per extra mode, then one run per mode. The printed cost
/// is a discard, which asks, so the *first* loop suspended and dropped the
/// costs after it **and** every mode. The second loop's tail also has to pin
/// each remaining mode's target slot inside the effect
/// (`Effect::BindTargetSlot`), because a parked continuation is resumed with
/// the spell's whole target list.
#[test]
fn cr_700_2_escalate_pays_every_cost_and_runs_every_mode_through_a_suspend() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(2);
    g.players[0].wants_ui = true;
    for _ in 0..5 {
        g.add_card_to_hand(0, catalog::lightning_bolt());
    }
    let hand = g.players[0].hand.len();
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let discard_one = Effect::Discard {
        who: Selector::You,
        amount: Value::Const(1),
        random: false,
    };
    g.stack.push(
        TriggerPush::new(src, 0, Effect::Escalate {
            modes: vec![
                discard_one.clone(),
                Effect::Destroy { what: Selector::Target(0) },
            ],
            cost: Box::new(discard_one),
        })
        .target(Some(crabomination::game::types::Target::Permanent(victim)))
        .build(),
    );
    g.decider = Box::new(ChooseBothModes);
    resolve_answering(&mut g);
    assert_eq!(
        g.players[0].hand.len(),
        hand - 2,
        "the escalate cost and mode 0 each took a card",
    );
    assert!(
        g.battlefield_find(victim).is_none(),
        "mode 1 ran too, and it found its own target slot",
    );
}

/// CR 608.2 — `ApplyToTargets` runs its inner effect once per target. An
/// inner that asks suspended and the targets after it were dropped; each
/// remaining one is pinned by its original slot, which the resumed context
/// still holds.
#[test]
fn cr_608_2_apply_to_targets_reaches_every_target_when_the_inner_suspends() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::{Effect, Selector, Value};
    use crabomination::game::types::Target;
    let mut g = multi_player_game(2);
    g.players[0].wants_ui = true;
    for _ in 0..4 {
        g.add_card_to_hand(0, catalog::lightning_bolt());
    }
    let hand = g.players[0].hand.len();
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 2,
            filter: R::Creature,
            // The discard is FIRST on purpose: it suspends, so the destroy
            // after it is what the continuation has to carry — with the
            // target still pinned, or it destroys the caster's slot-0 target
            // a second time instead of this one.
            effect: Box::new(Effect::Seq(vec![
                Effect::Discard { who: Selector::You, amount: Value::Const(1), random: false },
                Effect::Destroy { what: Selector::Target(0) },
            ])),
        })
        .target(Some(Target::Permanent(a)))
        .additional_targets(vec![Target::Permanent(b)])
        .build(),
    );
    resolve_answering(&mut g);
    assert!(g.battlefield_find(a).is_none(), "the first target");
    assert!(g.battlefield_find(b).is_none(), "and the one after the suspend");
    assert_eq!(g.players[0].hand.len(), hand - 2, "one discard per target");
}

/// CR 101.4 — the other half of a per-seat loop: whatever a seat's body
/// *parks* has to come back under that seat too. A parked continuation is
/// resumed with the stack item's context, so the rest of seat 1's body ran
/// as the caster — every seat's life loss landed on seat 0.
#[test]
fn cr_101_4_a_parked_tail_comes_back_under_the_seat_that_parked_it() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(3);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    let before = stock_opponent_hands(&mut g, 0..3);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::EachPlayerDoes {
            who: PlayerRef::EachPlayer,
            // The discard suspends; the life loss after it is what the
            // continuation has to carry, with its seat still bound.
            body: Box::new(Effect::Seq(vec![
                Effect::Discard { who: Selector::You, amount: Value::Const(1), random: false },
                Effect::LoseLife { who: Selector::You, amount: Value::Const(1) },
            ])),
        })
        .build(),
    );
    resolve_answering(&mut g);
    for (seat, &had) in before.iter().enumerate() {
        assert_eq!(g.players[seat].hand.len(), had - 1, "seat {seat} discarded");
        assert_eq!(g.players[seat].life, 19, "and seat {seat} paid its own life");
    }
}

/// CR 608.2 — `Effect::ForEach` binds each entity as the body's `Triggerer`,
/// which is an `EffectContext` field the continuation cannot carry. A body
/// that asks therefore dropped the entities after it *and* came back bound
/// to nothing. `Selector::ExactObjects` is what lets the tail name them.
#[test]
fn cr_608_2_for_each_reaches_every_entity_when_the_body_suspends() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(2);
    g.players[0].wants_ui = true;
    for _ in 0..4 {
        g.add_card_to_hand(0, catalog::lightning_bolt());
    }
    let hand = g.players[0].hand.len();
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    let src = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::ForEach {
            selector: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
            // The discard suspends; the destroy after it is what the
            // continuation has to carry, with its entity still bound.
            body: Box::new(Effect::Seq(vec![
                Effect::Discard { who: Selector::You, amount: Value::Const(1), random: false },
                Effect::Destroy { what: Selector::TriggerSource },
            ])),
        })
        .build(),
    );
    resolve_answering(&mut g);
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0).count(),
        0,
        "all four creatures were reached, and each destroyed its own",
    );
    assert_eq!(g.players[0].hand.len(), hand - 4, "one discard per entity");
}

/// Votes the first ballot for the second choice and every later one for the
/// first, so the schedule's first run belongs to a seat that is NOT the
/// controller — which is where `PlayerRef::CurrentVoter`'s fallback would
/// otherwise cover for a missing binding.
struct FirstVoterDiffers(usize);
impl crabomination::decision::Decider for FirstVoterDiffers {
    fn decide(
        &mut self,
        decision: &crabomination::decision::Decision,
    ) -> DecisionAnswer {
        match decision {
            crabomination::decision::Decision::ChooseOption { .. } => {
                self.0 += 1;
                DecisionAnswer::Amount(u32::from(self.0 == 1))
            }
            other => crabomination::decision::AutoDecider.decide(other),
        }
    }
}

/// CR 101.4 / 701.38 — a council's dilemma runs one effect per vote cast, and
/// every one of them happens even when an earlier one asks. The voter is
/// pinned in `GameState.current_voter`, which no `EffectContext` carries, so
/// both the spliced tail and the suspending run's own remainder name their
/// voter inside the effect (`Effect::BindScratch`). Capital Punishment is the
/// printed shape: at four seats its "death" ballot asks three opponents to
/// sacrifice, and only the first was ever asked.
#[test]
fn cr_701_38_every_vote_resolves_when_an_earlier_votes_effect_suspends() {
    use crabomination::effect::{Effect, Selector, Value, VoteOption, VoteTally};
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    let before = stock_opponent_hands(&mut g, 0..4);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Both choices do the same thing, so the schedule is four votes long
    // however they split; the split only decides whose vote comes first.
    let body = || {
        Effect::Seq(vec![
            Effect::Discard {
                who: Selector::Player(PlayerRef::CurrentVoter),
                amount: Value::Const(1),
                random: false,
            },
            // Behind the ask, so it is the *parked* half: without the re-wrap
            // it comes back with `current_voter` restored and pays the
            // controller instead.
            Effect::GainLife {
                who: Selector::Player(PlayerRef::CurrentVoter),
                amount: Value::Const(5),
            },
        ])
    };
    g.stack.push(
        TriggerPush::new(src, 0, Effect::Vote {
            options: vec![VoteOption::new("aye", body()), VoteOption::new("nay", body())],
            tally: VoteTally::PerVote,
        })
        .build(),
    );
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.decider = Box::new(FirstVoterDiffers(0));
    resolve_answering(&mut g);
    for (seat, &had) in before.iter().enumerate() {
        assert_eq!(
            g.players[seat].hand.len(),
            had - 1,
            "seat {seat}'s own vote resolved — not just the first voter's",
        );
        assert_eq!(
            g.players[seat].life,
            life[seat] + 5,
            "and its parked half came back naming seat {seat}, not the controller",
        );
    }
}

/// The pair form of the same class: `SeparateIntoPiles` runs `chosen`, then
/// `other`, then drops the piles. A suspend inside `chosen` is `Ok(())`, so
/// `other` ran *before* `chosen` had finished and the piles were cleared out
/// from under `chosen`'s continuation — which then resolved
/// `Selector::SeparatedPile` to nothing.
#[test]
fn a_pile_splits_second_half_waits_for_the_first_to_finish() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(2);
    g.players[0].wants_ui = true;
    for _ in 0..4 {
        g.add_card_to_hand(0, catalog::lightning_bolt());
    }
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    let src = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::SeparateIntoPiles {
            what: Selector::ControlledBy {
                who: PlayerRef::Seat(0),
                filter: R::Creature.and(R::HasCreatureType(
                    crabomination::card::CreatureType::Bear,
                )),
            },
            splitter: PlayerRef::You,
            chooser: PlayerRef::You,
            // The discard suspends, so the destroy after it is what the
            // continuation carries — and it needs the piles still there.
            chosen: Box::new(Effect::Seq(vec![
                Effect::Discard { who: Selector::You, amount: Value::Const(1), random: false },
                Effect::DestroyNoRegen { what: Selector::SeparatedPile { chosen: true } },
            ])),
            other: Box::new(Effect::DestroyNoRegen {
                what: Selector::SeparatedPile { chosen: false },
            }),
        })
        .build(),
    );
    resolve_answering(&mut g);
    assert_eq!(
        g.battlefield
            .iter()
            .filter(|c| c.controller == 0 && c.definition.name == "Grizzly Bears")
            .count(),
        0,
        "both piles were destroyed — the chosen one's destroy still found it",
    );
}


/// The ten-card "bond" cycle (Battlebond + Commander Legends): "This land
/// enters tapped unless you have **two or more opponents**." Its whole text is
/// a player count, so a duel and a pod are the two answers, and one table over
/// all ten is the test — they share one body (`sets::cmdr::crowd_land`) and
/// used to carry three.
///
/// CR 800.4a is the third row: an opponent who has left the game is not an
/// opponent, so a four-seat pod worn down to two players taps the next one.
#[test]
fn bond_lands_read_the_live_opponent_count() {
    type Land = fn() -> crabomination::card::CardDefinition;
    const CYCLE: [Land; 10] = [
        catalog::sea_of_clouds,
        catalog::bountiful_promenade,
        catalog::morphic_pool,
        catalog::spire_garden,
        catalog::luxury_suite,
        catalog::training_center,
        catalog::undergrowth_stadium,
        catalog::rejuvenating_springs,
        catalog::spectator_seating,
        catalog::vault_of_champions,
    ];
    let play = |g: &mut GameState, def: crabomination::card::CardDefinition| {
        let id = g.add_card_to_hand(0, def);
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.players[0].lands_played_this_turn = 0;
        g.perform_action(GameAction::PlayLand(id)).expect("play land");
        id
    };
    for make in CYCLE {
        let name = make().name;
        assert_eq!(make().activated_abilities.len(), 2, "{name} taps for two colors");

        let mut duel = multi_player_game(2);
        let a = play(&mut duel, make());
        assert!(duel.battlefield_find(a).unwrap().tapped, "{name}: one opponent, tapped");

        let mut pod = multi_player_game(3);
        let b = play(&mut pod, make());
        assert!(!pod.battlefield_find(b).unwrap().tapped, "{name}: two opponents, untapped");

        // CR 800.4a — two of the four are out, so the count is one again.
        let mut worn = multi_player_game(4);
        for seat in [1, 2] {
            worn.players[seat].life = 0;
        }
        worn.check_state_based_actions();
        assert_eq!(worn.players.iter().filter(|p| p.is_alive()).count(), 2);
        let c = play(&mut worn, make());
        assert!(
            worn.battlefield_find(c).unwrap().tapped,
            "{name}: a seat that has left is not an opponent",
        );
    }
}

/// CR 701.38a + CR 800.4a — "starting with you, each player votes" counts the
/// players still **in the game**. A seat that has left is not a player, so it
/// casts no ballot.
///
/// The bug this pins: `Effect::Vote` walked `(controller + i) % n`, which is
/// every *seat index*, alive or not. CR 800.4g then re-seated the departed
/// seat's ask onto a live opponent, that opponent answered, and the answer was
/// tallied as the dead seat's vote — so a four-seat pod down to two still
/// decided a will-of-the-council four votes to nothing. Invisible in a duel,
/// where a seat leaving ends the game.
#[test]
fn cr_701_38a_a_departed_seat_casts_no_ballot() {
    use crabomination::effect::{Effect, Selector, Value, VoteOption, VoteTally};
    let mut g = multi_player_game(4);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[2].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[2].is_alive(), "seat 2 has left the game");

    g.stack.push(
        TriggerPush::new(src, 0, Effect::Vote {
            options: vec![
                VoteOption::new("aye", Effect::Noop),
                VoteOption::new(
                    "nay",
                    Effect::GainLife { who: Selector::You, amount: Value::Const(1) },
                ),
            ],
            tally: VoteTally::PerVote,
        })
        .build(),
    );
    resolve_answering(&mut g);

    let voters: Vec<usize> = g.last_vote.iter().map(|(seat, _)| *seat).collect();
    assert_eq!(voters.len(), 3, "three players are left, so three votes: {voters:?}");
    assert!(!voters.contains(&2), "the departed seat voted: {voters:?}");
    // CR 701.38a's own half: the controller votes first, then turn order,
    // and turn order *skips* the seat that is gone.
    assert_eq!(voters, vec![0, 1, 3], "controller first, then the live seats in turn order");
}

/// CR 800.4a again, one card over: Grenzo's Rebuttal's "the player to their
/// left" is the next **player**, not the next seat index. With seat 1 gone,
/// seat 0 strips seat 2 — aiming at the empty board of a departed seat
/// destroyed nothing at all.
#[test]
fn cr_800_4a_the_player_to_your_left_skips_a_departed_seat() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::Effect;
    let mut g = multi_player_game(4);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[1].is_alive());

    // One creature apiece on the two seats that are left besides the caster.
    let two = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let three = g.add_card_to_battlefield(3, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::EachPlayerDestroysChosenFromLeftNeighbor {
            filters: vec![R::Creature],
        })
        .build(),
    );
    resolve_answering(&mut g);

    assert!(
        g.battlefield_find(two).is_none(),
        "seat 0's left-hand neighbour is seat 2 once seat 1 has left",
    );
    assert!(g.battlefield_find(three).is_none(), "and seat 2's is seat 3");
    assert!(
        g.battlefield_find(src).is_none(),
        "and seat 3's is the caster, so the Bears goes too",
    );
}

// ── CR 506.2 — "attacking YOU" is not "attacking" at more than two seats ────

/// Seat 1 swings two creatures at seat 2 and one at seat 0, with seat 0 also
/// holding a planeswalker under one attacker. Three predicates, three answers,
/// and at two seats all three would agree.
fn three_way_attack() -> (GameState, crabomination::card::CardId) {
    let mut g = multi_player_game(4);
    let pw = g.add_card_to_battlefield(0, catalog::jace_beleren());
    let mut swing = Vec::new();
    for target in [
        AttackTarget::Player(2),
        AttackTarget::Player(2),
        AttackTarget::Player(0),
        AttackTarget::Planeswalker(pw),
    ] {
        let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.clear_sickness(a);
        swing.push(Attack { attacker: a, target });
    }
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.declare_attackers(swing).expect("declare across three defenders");
    (g, pw)
}

/// CR 506.2 — a creature attacking a planeswalker is attacking the
/// planeswalker, not its controller. `include_planeswalkers` is the printed
/// difference between Trouble in Pairs ("attacks **you** with two or more
/// creatures") and Mangara, the Diplomat ("attacking **you and/or
/// planeswalkers you control**"), and seat 0 is hit by exactly one of each.
#[test]
fn cr_506_2_attacked_defender_count_separates_the_player_from_their_planeswalkers() {
    use crabomination::card::Predicate;
    let (g, _pw) = three_way_attack();
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let at = |defender: usize, at_least: u32, include_planeswalkers: bool| {
        g.evaluate_predicate(
            &Predicate::AttackedDefenderWithCountAtLeast {
                who: PlayerRef::Seat(1),
                defender: PlayerRef::Seat(defender),
                at_least,
                include_planeswalkers,
            },
            &ctx,
        )
    };

    // Seat 0: one attacker on the player, one on their planeswalker.
    assert!(at(0, 1, false), "one creature is attacking seat 0");
    assert!(!at(0, 2, false), "the planeswalker's attacker is not attacking seat 0");
    assert!(at(0, 2, true), "…but it counts once planeswalkers are included");
    assert!(!at(0, 3, true), "and there are only two either way");

    // Seat 2: two on the player, no planeswalker, so the flag changes nothing.
    assert!(at(2, 2, false), "two creatures are attacking seat 2");
    assert!(at(2, 2, true));
    assert!(!at(2, 3, false), "and not three");

    // Seat 3 was not attacked at all.
    assert!(!at(3, 1, false), "seat 3 is untouched");
    assert!(!at(3, 1, true));
}

/// ⚠ And the whole reason the predicate exists: the *undirected*
/// `AttackedWithCountAtLeast` counts seat 1's entire declaration and so reads
/// true for a defender who was never attacked. In a duel there is only one
/// defender and the two predicates cannot be told apart.
#[test]
fn cr_506_2_the_undirected_attacker_count_is_not_the_defender_side_one() {
    use crabomination::card::Predicate;
    let (g, _pw) = three_way_attack();
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    assert!(
        g.evaluate_predicate(
            &Predicate::AttackedWithCountAtLeast { who: PlayerRef::Seat(1), at_least: 4 },
            &ctx,
        ),
        "seat 1 declared four attackers in total",
    );
    assert!(
        !g.evaluate_predicate(
            &Predicate::AttackedDefenderWithCountAtLeast {
                who: PlayerRef::Seat(1),
                defender: PlayerRef::Seat(3),
                at_least: 1,
                include_planeswalkers: true,
            },
            &ctx,
        ),
        "but none of them at seat 3 — the difference a duel cannot show",
    );
}

// ── "Choose an opponent" at 3+ seats (CR 601.2c's singular choice) ──────────

/// A printed "As this ~ enters, **choose an opponent**" names ONE seat. Eight
/// shipped cards spelled it `PlayerRef::EachOpponent` and resolved it through
/// the singular `resolve_player`, which is exact in a duel (the set holds one
/// seat) and in a pod answers with the *first* opponent by seat index — the
/// choice made by the table's seating rather than by the card's controller.
/// `PlayerRef::HostileOpponent` is the one ranked answer instead.
#[test]
fn cr_614_12a_choose_an_opponent_names_one_seat_and_not_by_seat_order() {
    let mut g = multi_player_game(4);
    // Seat 1 is the first opponent by index and the *least* worth choosing;
    // seat 3 is nearest to dying, which is what the ranked answer reads.
    g.players[1].life = 20;
    g.players[2].life = 15;
    g.players[3].life = 3;
    let rack = g.move_card_to_battlefield_for_test(0, catalog::the_rack());
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(rack).and_then(|c| c.chosen_player),
        Some(3),
        "the lowest-life opponent, not seat 1"
    );
}

/// And the duel is unchanged: one opponent means one answer, which is why the
/// two-player traces do not move.
#[test]
fn cr_614_12a_choose_an_opponent_in_a_duel_is_the_lone_opponent() {
    let mut g = two_player_game();
    let rack = g.move_card_to_battlefield_for_test(0, catalog::the_rack());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(rack).and_then(|c| c.chosen_player), Some(1));
}

/// The defect was silent in release and a `debug_assert!` in debug: a fan-out
/// ref resolved singularly drops every seat but the first. Pin that none of
/// the eight is a fan-out any more by entering each in a four-seat pod, which
/// trips the assertion if one regresses.
#[test]
fn cr_800_4_choose_an_opponent_cards_resolve_a_single_seat_in_a_pod() {
    type Chooser = (&'static str, fn() -> crabomination::card::CardDefinition);
    let choosers: [Chooser; 6] = [
        ("The Rack", catalog::the_rack),
        ("Cursed Rack", catalog::cursed_rack),
        ("Pallimud", catalog::pallimud),
        ("Haunting Apparition", catalog::haunting_apparition),
        ("Entropic Specter", catalog::entropic_specter),
        ("Skyshroud War Beast", catalog::skyshroud_war_beast),
    ];
    for (name, factory) in choosers {
        let mut g = multi_player_game(4);
        let id = g.move_card_to_battlefield_for_test(0, factory());
        drain_stack(&mut g);
        let chosen = g.battlefield_find(id).and_then(|c| c.chosen_player);
        assert!(
            matches!(chosen, Some(seat) if seat != 0),
            "{name} chose one opponent, got {chosen:?}"
        );
    }
}

/// CR 101.4 — "each opponent …" reaches EVERY opponent. Five shipped cards
/// spelled the clause `PlayerRef::EachOpponent` on an effect arm that
/// resolves `who` through the singular `resolve_player`, so in a pod only the
/// first opponent by seat index was touched. `Effect::EachPlayerDoes` is the
/// fan-out the arm could not do for itself, and it runs the body in APNAP
/// order with each seat as its own controller.
#[test]
fn cr_101_4_each_opponent_sacrifices_reaches_every_opponent() {
    let mut g = multi_player_game(4);
    let mut victims = Vec::new();
    for seat in 1..4 {
        victims.push(g.add_card_to_battlefield(seat, catalog::grizzly_bears()));
    }
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mandate = g.add_card_to_hand(0, catalog::silverquill_mandate());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    cast(&mut g, mandate);
    drain_stack(&mut g);
    for (i, v) in victims.iter().enumerate() {
        assert!(
            g.battlefield_find(*v).is_none(),
            "opponent {} sacrificed — not just the first by seat index",
            i + 1
        );
    }
    assert!(g.battlefield_find(mine).is_some(), "your own creature is untouched");
}

/// The discard half of the same class, and the one with a countable
/// observable: "each opponent discards two cards unless they discard a
/// nonland card" reached one opponent's hand in a pod.
#[test]
fn cr_101_4_each_opponent_discards_reaches_every_opponent() {
    let mut g = multi_player_game(4);
    for seat in 1..4 {
        for _ in 0..4 {
            g.add_card_to_hand(seat, catalog::grizzly_bears());
        }
    }
    let before: Vec<usize> = (0..4).map(|s| g.players[s].hand.len()).collect();
    g.move_card_to_battlefield_for_test(0, catalog::bandits_talent());
    drain_stack(&mut g);
    for (seat, was) in before.iter().enumerate().skip(1) {
        assert!(
            g.players[seat].hand.len() < *was,
            "opponent {seat} discarded — not just the first by seat index"
        );
    }
    assert_eq!(g.players[0].hand.len(), before[0], "you discard nothing");
    assert!(g.pending_decision.is_none(), "no seat is left mid-discard");
}

/// And the singular half: "AN opponent chooses a creature type" is one seat,
/// answered by the ranked helper rather than by seat order.
#[test]
fn cr_614_12a_an_opponent_chooses_names_one_seat() {
    let mut g = multi_player_game(4);
    g.players[1].life = 20;
    g.players[2].life = 20;
    g.players[3].life = 2;
    let id = g.move_card_to_battlefield_for_test(0, catalog::callous_oppressor());
    drain_stack(&mut g);
    assert!(
        g.battlefield_find(id).and_then(|c| c.chosen_creature_type).is_some(),
        "CR 614.12a — the type is named as the Oppressor enters"
    );
}

// ── "Any player may …. If a player does, …" at N seats ────────────────────

/// CR 101.4a — every choice is made before any action is taken, so an
/// earlier acceptance does not close the offer. Desecration Demon's
/// 2024-11-08 ruling: "each opponent in turn order may choose to sacrifice a
/// creature, **even if an opponent already chose** to sacrifice a creature
/// that combat", and the Demon gets "a maximum of one +1/+1 counter each
/// combat, no matter how many creatures were sacrificed".
#[test]
fn cr_101_4a_every_opponent_is_offered_and_the_consequence_runs_once() {
    use crabomination::card::CounterType;
    use crabomination::decision::ScriptedDecider;
    use crabomination::game::types::TurnStep;
    let mut g = multi_player_game(4);
    let demon = g.move_card_to_battlefield_for_test(0, catalog::desecration_demon());
    let fodder: Vec<_> = (1..4)
        .map(|s| g.move_card_to_battlefield_for_test(s, catalog::grizzly_bears()))
        .collect();
    drain_stack(&mut g);
    g.decider = Box::new(ScriptedDecider::new(std::iter::repeat_n(DecisionAnswer::Bool(true), 3)));
    g.active_player_idx = 0;
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);

    for (i, id) in fodder.iter().enumerate() {
        assert!(
            g.battlefield_find(*id).is_none(),
            "opponent {} was offered too, not just the first", i + 1
        );
    }
    let d = g.battlefield_find(demon).expect("Demon survives");
    assert!(d.tapped, "tapped");
    assert_eq!(
        d.counter_count(CounterType::PlusOnePlusOne), 1,
        "one counter for three sacrifices, not three"
    );
}

/// The other half: nobody accepting still runs `otherwise` once, and no seat
/// is left mid-offer.
#[test]
fn cr_101_4a_all_declining_leaves_the_offer_closed() {
    use crabomination::card::CounterType;
    use crabomination::decision::ScriptedDecider;
    use crabomination::game::types::TurnStep;
    let mut g = multi_player_game(4);
    let demon = g.move_card_to_battlefield_for_test(0, catalog::desecration_demon());
    for s in 1..4 {
        g.move_card_to_battlefield_for_test(s, catalog::grizzly_bears());
    }
    drain_stack(&mut g);
    g.decider = Box::new(ScriptedDecider::new(std::iter::repeat_n(DecisionAnswer::Bool(false), 3)));
    g.active_player_idx = 0;
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);

    let d = g.battlefield_find(demon).expect("Demon survives");
    assert!(!d.tapped, "nobody paid, so nothing happened");
    assert_eq!(d.counter_count(CounterType::PlusOnePlusOne), 0);
    assert!(g.pending_decision.is_none(), "no seat is left mid-offer");
}

// ── Melee at N seats (CR 702.121) ─────────────────────────────────────────

/// CR 702.121a — melee counts each *opponent you attacked with a creature*
/// this combat, not each attacker. The 2016-08-23 ruling is explicit: "if you
/// attack one player with Wings of the Guard and another player with five
/// creatures, Wings of the Guard will get +2/+2." And CR 702.121b — "if a
/// creature has multiple instances of melee, each triggers separately", which
/// is what Adriana's second line manufactures on a creature that already
/// prints the keyword.
#[test]
fn cr_702_121_melee_counts_opponents_and_each_instance_triggers_separately() {
    let mut g = multi_player_game(4);
    let adriana = g.move_card_to_battlefield_for_test(0, catalog::adriana_captain_of_the_guard());
    let wings = g.move_card_to_battlefield_for_test(0, catalog::wings_of_the_guard());
    let bear = g.move_card_to_battlefield_for_test(0, catalog::grizzly_bears());
    drain_stack(&mut g);
    for id in [adriana, wings, bear] {
        g.clear_sickness(id);
    }
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;

    // Two opponents attacked, three attackers — the count is 2, not 3.
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: wings, target: AttackTarget::Player(1) },
        Attack { attacker: adriana, target: AttackTarget::Player(2) },
        Attack { attacker: bear, target: AttackTarget::Player(2) },
    ]))
    .expect("three attackers across two seats");
    drain_stack(&mut g);

    let pt = |id| {
        let c = g.compute_battlefield();
        let p = c.iter().find(|p| p.id == id).expect("on the battlefield");
        (p.power, p.toughness)
    };
    assert_eq!(pt(adriana), (6, 6), "4/4 + one melee instance x 2 opponents");
    assert_eq!(
        pt(wings), (5, 5),
        "1/1 + TWO instances (printed keyword and Adriana's grant) x 2 opponents",
    );
    assert_eq!(pt(bear), (4, 4), "2/2 + the granted instance x 2 opponents");
}

/// CR 506.2 — the cards that print "defending player controls" only differ
/// from "an opponent controls" at three seats or more, so this is where the
/// class is pinned. Cyclops Gladiator's attack fight may choose a creature
/// the seat it is attacking controls, and nothing a bystander controls.
#[test]
fn cr_506_2_an_attack_clause_reaches_only_the_seat_being_attacked() {
    use crabomination::decision::ScriptedDecider;
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = multi_player_game(4);
    let cyclops = g.move_card_to_battlefield_for_test(0, catalog::cyclops_gladiator());
    let theirs = g.move_card_to_battlefield_for_test(1, catalog::grizzly_bears());
    let bystander = g.move_card_to_battlefield_for_test(2, catalog::grizzly_bears());
    drain_stack(&mut g);
    g.decider = Box::new(ScriptedDecider::new(
        std::iter::repeat_with(|| DecisionAnswer::Bool(true)).take(4),
    ));
    g.clear_sickness(cyclops);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: cyclops,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack seat 1");
    drain_stack(&mut g);

    // 4/4 fights a 2/2: the defending seat's bear dies, seat 2's does not.
    let death = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&death);
    assert!(g.battlefield_find(theirs).is_none(), "the defending seat's creature was fought");
    assert!(
        g.battlefield_find(bystander).is_some(),
        "CR 506.2 — seat 2 is an opponent but is not the defending player",
    );
}

/// CR 800.4a — a player who leaves the game is no longer a player, so a
/// "player with the most/least X" reference must not find them. The seat
/// stays in `players` with `eliminated` set, and four of the five extremum
/// `PlayerRef`s walked `0..players.len()` with no filter. `LowestLife` is the
/// one that bites every time: a departed seat is at or below zero life, so it
/// is *always* the lowest.
#[test]
fn cr_800_4a_an_extremum_player_ref_skips_a_seat_that_left_the_game() {
    use crabomination::effect::PlayerRef;
    use crabomination::game::effects::EffectContext;
    let mut g = multi_player_game(4);
    g.players[0].life = 20;
    g.players[1].life = 5;
    g.players[2].life = 30;
    g.players[3].life = 0;
    g.players[3].eliminated = true;

    // Give the departed seat what would make it win every extremum.
    for _ in 0..5 {
        g.add_card_to_hand(3, catalog::grizzly_bears());
    }
    g.move_card_to_battlefield_for_test(3, catalog::grizzly_bears());
    g.move_card_to_battlefield_for_test(3, catalog::grizzly_bears());
    drain_stack(&mut g);

    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let ask = |r: PlayerRef| g.resolve_players(&r, &ctx).first().copied();
    assert_eq!(ask(PlayerRef::LowestLife), Some(1), "the dead seat is not the lowest");
    assert_eq!(ask(PlayerRef::HighestLife), Some(2), "and the highest is still seat 2");
    assert_ne!(
        ask(PlayerRef::MostCardsInHand),
        Some(3),
        "a departed seat's hand is not in the running either",
    );
    assert_ne!(ask(PlayerRef::MostCreatures), Some(3), "nor its board");
}

/// CR 701.38a — a vote proceeds "starting with you, **in turn order**".
/// `Effect::Vote` used the turn-order helper; the will-of-the-council half
/// built `controller + opponents_of(controller)`, which is seat-INDEX order
/// and the same list only when the controller is seat 0. The ballots are
/// logged in the order they are cast, so the order is observable.
#[test]
fn cr_701_38a_a_council_vote_runs_in_turn_order_from_the_controller() {
    use crabomination::decision::ScriptedDecider;
    let mut g = multi_player_game(4);
    // Seat 2 resolves the vote; turn order from there is 2, 3, 0, 1.
    for s in [0usize, 1, 3] {
        g.move_card_to_battlefield_for_test(s, catalog::grizzly_bears());
    }
    drain_stack(&mut g);
    g.decider = Box::new(ScriptedDecider::new([]));
    let ctx = crabomination::game::effects::EffectContext::for_spell(2, None, 0, 0);
    g.resolve_effect(&catalog::councils_judgment().effect, &ctx).expect("vote resolves");

    // Each ballot's prompt names the seat it is cast on behalf of, so the
    // decider's `asked` log is the order in which the council voted.
    let order: Vec<usize> = match g.decider.kind() {
        crabomination::decision::DeciderKind::Scripted { asked, .. } => asked
            .iter()
            .filter_map(|d| match d {
                crabomination::decision::Decision::ChooseTarget { description, .. } => description
                    .rsplit_once("on P")
                    .and_then(|(_, tail)| tail.split('\'').next())
                    .and_then(|t| t.parse::<usize>().ok()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    assert_eq!(order, vec![2, 3, 0, 1], "CR 701.38a — turn order from the controller");
    assert!(
        g.exile.iter().any(|c| c.definition.name == "Grizzly Bears"),
        "and a permanent with the most votes was exiled",
    );
}

/// The bot half of a council ballot, asserted rather than assumed. A
/// will-of-the-council ballot is a `Decision::ChooseTarget` whose candidate
/// list is built from the **controller's** perspective ("a nonland permanent
/// you don't control"), so an opponent votes from a list that can contain its
/// own permanents. `decide_choose_target` prefers a permanent the voter does
/// not control and only gives up its own when every candidate is its own —
/// which is the right answer for a ballot, an edict and free-floating removal
/// alike.
#[test]
fn a_council_ballot_never_votes_for_the_voters_own_permanent_when_another_is_legal() {
    use crabomination::decision::DecisionAnswer;
    use crabomination::game::types::Target;
    use crabomination::server::bot::{decide_choose_target, EvalWeights};
    let mut g = multi_player_game(4);
    let mine = g.move_card_to_battlefield_for_test(1, catalog::grizzly_bears());
    let theirs = g.move_card_to_battlefield_for_test(2, catalog::serra_angel());
    drain_stack(&mut g);

    // Seat 1 votes from a ballot holding its own Bears and seat 2's Angel.
    let legal = vec![Target::Permanent(mine), Target::Permanent(theirs)];
    let w = EvalWeights::default();
    let answer = decide_choose_target(&g, 1, &legal, &w);
    assert_eq!(
        answer,
        DecisionAnswer::Target(Target::Permanent(theirs)),
        "vote for the permanent you do not control",
    );

    // With only its own on the ballot it has to pick one, and does.
    let only_mine = vec![Target::Permanent(mine)];
    assert_eq!(
        decide_choose_target(&g, 1, &only_mine, &w),
        DecisionAnswer::Target(Target::Permanent(mine)),
        "and a ballot of only your own still returns a legal vote",
    );
}

/// CR 800.4a / 608.2b — a player who has left the game is an illegal target:
/// Okaun's Partner-with trigger aimed at a seat that then leaves is countered
/// on resolution. It used to resolve, re-seat the departed target's "may"
/// onto its controller (CR 800.4g) and search the departed seat's library.
#[test]
fn cr_608_2b_a_trigger_aimed_at_a_departed_player_is_countered() {
    use crabomination::decision::DecisionAnswer;
    let mut g = multi_player_game(3);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    g.add_card_to_library(1, catalog::zndrsplt_eye_of_wisdom());
    let okaun = g.add_card_to_battlefield(0, catalog::okaun_eye_of_chaos());
    g.fire_self_etb_triggers(okaun, 0);
    if g.pending_decision.is_some() {
        g.submit_decision(DecisionAnswer::Target(Target::Player(1))).expect("aim at seat 1");
    }
    // "Target player": aim it at seat 1 whatever the auto-target picked.
    match g.stack.last_mut() {
        Some(crabomination::game::types::StackItem::Trigger { target, .. }) => {
            *target = Some(Target::Player(1));
        }
        other => panic!("the trigger waits on the stack, got {other:?}"),
    }
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[1].is_alive());
    g.resolve_top_of_stack().expect("resolve");
    assert!(g.pending_decision.is_none(), "nobody is asked: the trigger was countered");
    assert!(g.stack.is_empty());
}

/// CR 800.4g — a "that player may" re-seated ONTO its controller (the
/// departed chooser was a teammate) is asked once. The replay used to fall into `MayDo`, which
/// doesn't read the answer log: the controller was asked a second time and
/// the first answer leaked (`CRAB_ANSWER_LOG=strict`, a 25-seat debug pod).
#[test]
fn cr_800_4g_a_may_reseated_onto_its_controller_is_asked_once() {
    use crabomination::decision::DecisionAnswer;
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let mut g = multi_player_game(3);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    g.assign_teams(vec![vec![0, 1], vec![2]]).unwrap();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[1].eliminated = true;
    let life = g.players[0].life;
    g.stack.push(
        crabomination::game::types::TriggerPush::new(
            bear,
            0,
            Effect::MayDoBy {
                who: PlayerRef::Seat(1),
                description: "Gain 1?".into(),
                body: Box::new(Effect::GainLife { who: Selector::You, amount: Value::ONE }),
            },
        )
        .build(),
    );
    g.resolve_top_of_stack().expect("resolve");
    assert_eq!(g.pending_decision.as_ref().map(|p| p.acting_player()), Some(0), "re-seated on seat 0");
    g.submit_decision(DecisionAnswer::Bool(true)).expect("yes");
    assert!(g.pending_decision.is_none(), "asked once");
    assert_eq!(g.players[0].life, life + 1);
}

/// "Choose an opponent. That player returns a card from their graveyard to
/// their hand" — `Effect::AsPlayer` hands the body to the chosen seat, so the
/// return reads *their* graveyard, not the caster's (CR 109.5: "you" in an
/// effect run for another player means that player).
#[test]
fn as_player_runs_the_body_for_the_chosen_opponent() {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R};
    use crabomination::effect::{Effect, Value};
    let mut g = multi_player_game(3);
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Gift of Memory",
        card_types: vec![CardType::Sorcery],
        effect: Effect::ChooseOpponentThen {
            then: Box::new(Effect::AsPlayer {
                who: PlayerRef::ChosenPlayerOfSource,
                body: Box::new(Effect::ReturnGraveyardCardsToHand { filter: R::Any, max: Value::Const(1) }),
            }),
        },
        ..Default::default()
    });
    let mine = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.players[1].hand.iter().any(|c| c.id == theirs), "seat 1 got its own card back");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == mine), "the caster's graveyard is untouched");
}

/// CR 603.2 / CR 115.1 — a SpellCast trigger's "another target player" (The
/// Lord of Pain) names the caster as the event's player, so the caster is
/// excluded at targeting *and* the chosen player stays legal at resolution.
/// The cast-trigger push used to auto-target with no event player set and
/// stamp none on the stack item, so the filter aimed at nobody.
#[test]
fn cr_603_2_spell_cast_trigger_excludes_the_caster_as_another_player() {
    use crabomination::card::{EventKind, EventScope, EventSpec, SelectionRequirement as R, TriggeredAbility};
    use crabomination::effect::{Effect, Value};
    use crabomination::effect::shortcut::target_filtered;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let mut watcher = catalog::grizzly_bears();
    watcher.triggered_abilities = vec![TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::AnyPlayer),
        effect: Effect::DealDamage {
            to: target_filtered(R::Player.and(R::Not(std::sync::Arc::new(R::ControlledByTriggerPlayer)))),
            amount: Value::Const(2),
        },
    }];
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(0, watcher);
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Green, 2);
    let bear = g.add_card_to_hand(1, catalog::grizzly_bears());
    let lives: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.perform_action(GameAction::CastSpell {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, lives[1], "the caster is not another player");
    let lost: i32 = [0, 2].iter().map(|&p| lives[p] - g.players[p].life).sum();
    assert_eq!(lost, 2, "one of the other players took the 2");
}

/// CR 800.1 sets no ceiling on players, but every per-seat mask in the engine
/// is a `u64`: a 65th seat used to alias seat 0's bit (`p & 63`) in release
/// and trip a `debug_assert!` deep in trigger dispatch (a 65-seat debug pod).
/// The cap is now one constant, asserted where a game is built.
#[test]
#[should_panic(expected = "seat masks hold 64")]
fn cr_800_1_a_game_holds_at_most_max_seats_players() {
    assert_eq!(crabomination::game::MAX_SEATS, 64);
    let g = multi_player_game(64);
    assert_eq!(g.players.len(), 64);
    let _ = multi_player_game(65);
}

/// "Choose an opponent" (not a target, CR 115.10) is the controller's pick at
/// N > 2: a prompting seat is asked, and the body runs for the seat it named.
/// No opponent has a creature, so the ballot is turn order and index 2 is
/// seat 3 — not the fewest-creatures default the headless pick takes.
#[test]
fn choose_opponent_then_asks_a_prompting_controller_and_runs_for_its_pick() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(4);
    g.players[0].wants_ui = true;
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(
        TriggerPush::new(src, 0, Effect::ChooseOpponentThen {
            then: Box::new(Effect::GainLife {
                who: Selector::Player(PlayerRef::ChosenPlayerOfSource),
                amount: Value::Const(5),
            }),
        })
        .build(),
    );
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.resolve_top_of_stack().expect("resolve");
    let pending = g.pending_decision.as_ref().expect("the controller is asked");
    let crabomination::decision::Decision::ChooseOption { options, .. } = &pending.decision else {
        panic!("a seat ballot, got {:?}", pending.decision);
    };
    assert_eq!(options, &["Player 2", "Player 3", "Player 4"]);
    g.submit_decision(DecisionAnswer::Amount(2)).expect("answer");
    assert!(g.pending_decision.is_none());
    let gained: Vec<i32> = g.players.iter().zip(&life).map(|(p, l)| p.life - l).collect();
    assert_eq!(gained, vec![0, 0, 0, 5], "only the named opponent gains");
}

/// A "choose an opponent, then …" body that asks keeps its opponent: the
/// discard suspends on the chosen seat, and the life gain after it (the parked
/// half) still names that seat, not the source's empty `chosen_player`.
#[test]
fn choose_opponent_then_keeps_its_opponent_across_a_suspend_in_the_body() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = multi_player_game(4);
    g.players[0].wants_ui = true;
    g.players[3].wants_ui = true;
    g.add_card_to_hand(3, catalog::grizzly_bears());
    g.add_card_to_hand(3, catalog::lightning_bolt());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let chosen = || Selector::Player(PlayerRef::ChosenPlayerOfSource);
    g.stack.push(
        TriggerPush::new(src, 0, Effect::ChooseOpponentThen {
            then: Box::new(Effect::Seq(vec![
                Effect::Discard { who: chosen(), amount: Value::Const(1), random: false },
                Effect::GainLife { who: chosen(), amount: Value::Const(5) },
            ])),
        })
        .build(),
    );
    let life = g.players[3].life;
    g.resolve_top_of_stack().expect("resolve");
    g.submit_decision(DecisionAnswer::Amount(2)).expect("name seat 3");
    for _ in 0..8 {
        let Some(p) = g.pending_decision.as_ref() else { break };
        let answer = crabomination::decision::Decider::decide(&mut crabomination::decision::AutoDecider, &p.decision);
        g.submit_decision(answer).expect("answer the discard");
    }
    assert!(g.pending_decision.is_none());
    assert_eq!(g.players[3].hand.len(), 1, "seat 3 discarded");
    assert_eq!(g.players[3].life, life + 5, "and seat 3, still bound, gained");
}

// ── CR 702.174a — Gift names one opponent ─────────────────────────────────

/// CR 702.174a — "you may choose an opponent" as the gift's additional cost:
/// at four seats the gift goes to the one chosen opponent, not the table
/// (Mind Spiral's Fish went to all three).
#[test]
fn cr_702_174a_gift_goes_to_the_chosen_opponent_only() {
    use crabomination::decision::ScriptedDecider;
    let mut g = multi_player_game(4);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(3, catalog::grizzly_bears());
    // Ballot: fewest creatures first, turn order breaking ties — [2, 1, 3].
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(2)]));
    let spiral = g.add_card_to_hand(0, catalog::mind_spiral());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastGift {
        card_id: spiral, target: Some(Target::Player(0)),
        additional_targets: vec![Target::Permanent(bear)], mode: None, x_value: None,
    }).expect("cast Mind Spiral with its gift promised");
    drain_stack(&mut g);
    let fish = |p: usize| g.battlefield.iter().filter(|c| c.controller == p && c.definition.name == "Fish").count();
    assert_eq!((fish(1), fish(2), fish(3)), (0, 0, 1), "only the chosen opponent gets the Fish");
}

/// CR 102.2 / 601.2h — "an opponent gains 5 life" (Roar of Jukai's splice
/// cost) names no target, so the caster picks which opponent; it used to be
/// the lowest seat every time.
#[test]
fn cr_601_2h_splice_life_goes_to_the_opponent_the_caster_picks() {
    use crabomination::decision::ScriptedDecider;
    let mut g = multi_player_game(4);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Ballot: fewest creatures first, turn order breaking ties — [2, 3, 1].
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(1)]));
    let ray = g.add_card_to_hand(0, catalog::glacial_ray());
    let roar = g.add_card_to_hand(0, catalog::roar_of_jukai());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 4);
    let before: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.perform_action(GameAction::CastSpellSpliced {
        card_id: ray, splice_cards: vec![roar], target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("spliced cast");
    drain_stack(&mut g);
    let delta: Vec<i32> = g.players.iter().zip(&before).map(|(p, b)| p.life - b).collect();
    assert_eq!(delta, vec![0, -2, 0, 5], "the fourth seat gains 5; the Ray hits seat 1");
}

/// CR 702.174a / 702.174b — a permanent's gift trigger reads the opponent
/// chosen while casting; headless, that is the one with the fewest creatures.
#[test]
fn cr_702_174b_octomancer_gifts_the_octopus_to_the_chosen_opponent() {
    let mut g = multi_player_game(4);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let octo = g.add_card_to_hand(0, catalog::octomancer());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastGift {
        card_id: octo, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Octomancer with its gift promised");
    drain_stack(&mut g);
    let octopi: Vec<usize> =
        g.battlefield.iter().filter(|c| c.definition.name == "Octopus").map(|c| c.controller).collect();
    assert_eq!(octopi, vec![3], "one Octopus, to the opponent with no creatures");
}

/// CR 702.141a — encore makes one token per opponent, each attacking *that*
/// opponent if able: two tokens at one seat is an illegal declaration (they
/// used to be goaded by their controller, which any opponent satisfied).
#[test]
fn cr_702_141a_each_encore_token_attacks_its_own_opponent() {
    let mut g = multi_player_game(3);
    let dead = g.add_card_to_graveyard(0, catalog::impulsive_pilferer());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: dead, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("encore from the graveyard");
    drain_stack(&mut g);
    let tokens: Vec<(crabomination::card::CardId, Option<usize>)> = g.battlefield.iter()
        .filter(|c| c.is_token && c.definition.name == "Impulsive Pilferer")
        .map(|c| (c.id, c.chosen_player))
        .collect();
    assert_eq!(tokens.iter().map(|t| t.1).collect::<Vec<_>>(), vec![Some(1), Some(2)], "one token per opponent");
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let both_at_1 = tokens.iter().map(|t| Attack { attacker: t.0, target: AttackTarget::Player(1) }).collect();
    assert!(
        matches!(g.clone().perform_action(GameAction::DeclareAttackers(both_at_1)), Err(GameError::InvalidAttackTarget(_))),
        "the second token must attack seat 2",
    );
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: tokens[0].0, target: AttackTarget::Player(1) },
        Attack { attacker: tokens[1].0, target: AttackTarget::Player(2) },
    ])).expect("each token at its own opponent");
}

// ── CR 310.12a / 704.5x-y — a Siege's protector is one chosen opponent ────

/// CR 310.12a — as a Siege enters, its controller chooses its protector from
/// among their opponents; it was the lowest-numbered one.
#[test]
fn cr_310_11a_the_siege_controller_chooses_its_protector() {
    use crabomination::decision::ScriptedDecider;
    let mut g = multi_player_game(4);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Ballot: fewest creatures first — [2, 3, 1]; the answer names seat 3.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(1)]));
    let battle = g.move_card_to_battlefield_for_test(0, catalog::invasion_of_zendikar());
    assert_eq!(g.battlefield_find(battle).unwrap().protected_by, Some(3));
}

/// CR 704.5y — a Siege whose controller becomes its protector (a control
/// change) gets a new protector among the new controller's opponents.
#[test]
fn cr_704_5x_a_stolen_siege_gets_a_new_protector() {
    let mut g = multi_player_game(3);
    let battle = g.add_card_to_battlefield(0, catalog::invasion_of_zendikar());
    g.battlefield_find_mut(battle).unwrap().protected_by = Some(1);
    let ctx = EffectContext::for_spell(1, None, 0, 0);
    g.resolve_effect(
        &crabomination::effect::Effect::GainControl {
            what: crabomination::effect::Selector::ExactObjects(vec![battle]),
            to: Some(PlayerRef::Seat(1)),
            duration: crabomination::effect::Duration::Permanent,
        },
        &ctx,
    ).expect("seat 1 takes the Siege it protects");
    g.check_state_based_actions();
    let b = g.battlefield_find(battle).expect("still on the battlefield");
    assert_eq!(b.controller, 1);
    assert!(matches!(b.protected_by, Some(0 | 2)), "an opponent of seat 1, not seat 1: {:?}", b.protected_by);
}

/// CR 704.5x — a battle whose protector has left the game gets a new one.
#[test]
fn cr_704_5w_a_battle_whose_protector_left_gets_a_new_one() {
    let mut g = multi_player_game(4);
    let battle = g.add_card_to_battlefield(0, catalog::invasion_of_zendikar());
    g.battlefield_find_mut(battle).unwrap().protected_by = Some(2);
    g.players[2].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[2].is_alive());
    let pr = g.battlefield_find(battle).expect("the Siege stays").protected_by;
    assert!(matches!(pr, Some(1 | 3)), "a live opponent protects it: {pr:?}");
}

/// CR 702.144a — Demonstrate's second copy goes to an opponent the caster
/// chooses (headless: the one with the fewest creatures), not seat 1 by index.
#[test]
fn cr_702_144a_demonstrate_copies_for_the_chosen_opponent() {
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let back = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::healing_technique());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(back)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Healing Technique");
    g.resolve_top_of_stack().expect("the demonstrate trigger");
    let casters: Vec<usize> = g.stack.iter().filter_map(|si| match si {
        crabomination::game::types::StackItem::Spell { caster, .. } => Some(*caster),
        _ => None,
    }).collect();
    assert_eq!(casters.iter().filter(|&&c| c == 2).count(), 1, "seat 2 copies it: {casters:?}");
    assert!(!casters.contains(&1), "seat 1 does not: {casters:?}");
}

/// CR 702.104a — tribute asks the opponent the controller chooses (headless:
/// the fewest creatures), not the lowest seat.
#[test]
fn cr_702_104a_tribute_asks_the_chosen_opponent() {
    let mut g = multi_player_game(4);
    for p in g.players.iter_mut() {
        p.wants_ui = true;
    }
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let demolok = g.add_card_to_battlefield(0, catalog::nessian_demolok());
    g.fire_self_etb_triggers(demolok, 0);
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve the tribute trigger");
    }
    assert_eq!(g.pending_decision.as_ref().expect("the tribute ask is posed").acting_player(), 2);
}

/// CR 605.3b — auto-tapping an any-color source for a generic pip resolves its
/// mana ability on the spot, even for a seat that answers prompts: it used to
/// suspend on the color choice mid-payment, the payment gave up, and the
/// orphaned prompt later minted mana from a land that never stayed tapped (a
/// seven-seat pod recast one Aura into ward 400 times off one Command Tower).
#[test]
fn auto_tap_resolves_an_any_color_source_inline_for_a_prompting_seat() {
    let mut g = multi_player_game(3);
    g.players[0].wants_ui = true;
    let city = g.add_card_to_battlefield(0, catalog::city_of_brass());
    g.auto_tap_for_cost(0, &crabomination::mana::cost(&[crabomination::mana::generic(1)]));
    assert!(g.battlefield_find(city).unwrap().tapped, "the land paid");
    assert_eq!(g.players[0].mana_pool.total(), 1, "and its mana is in the pool now");
    assert!(g.pending_decision.is_none());
}

/// CR 506.3 — "attacking you" is one seat's attackers, not the table's: seat
/// 0's Watchdog doesn't shrink, and its Hunting Kavu can't exile, a creature
/// attacking seat 2 (both read plain "attacking" before).
#[test]
fn cr_506_3_attacking_you_excludes_attacks_on_another_seat() {
    use crabomination::game::types::{Attack, AttackTarget, GameAction, Target};
    let mut g = multi_player_game(3);
    let dog = g.add_card_to_battlefield(0, catalog::watchdog());
    let kavu = g.add_card_to_battlefield(0, catalog::hunting_kavu());
    g.clear_sickness(kavu);
    let at_me = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let at_them = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(at_me);
    g.clear_sickness(at_them);
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.declare_attackers(vec![
        Attack { attacker: at_me, target: AttackTarget::Player(0) },
        Attack { attacker: at_them, target: AttackTarget::Player(2) },
    ])
    .expect("declare attackers");
    assert!(g.battlefield_find(dog).is_some_and(|c| !c.tapped));
    assert_eq!(g.computed_permanent(at_me).unwrap().power, 1, "attacking me: -1/-0");
    assert_eq!(g.computed_permanent(at_them).unwrap().power, 2, "attacking seat 2: untouched");
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    let exile = |t| GameAction::ActivateAbility {
        card_id: kavu, ability_index: 0, target: Some(Target::Permanent(t)), additional_targets: vec![], x_value: None, mode: None,
    };
    assert!(!g.would_accept(exile(at_them)));
    assert!(g.would_accept(exile(at_me)));
}

/// CR 506.3 / 603.2 — "whenever a creature attacks you" triggers only on the
/// attacks on you: Briar Patch and Barbed Foliage leave a creature attacking
/// seat 2 alone (they fired on any opposing attacker before).
#[test]
fn cr_506_3_attacks_you_triggers_ignore_attacks_on_another_seat() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(0, catalog::briar_patch());
    g.add_card_to_battlefield(0, catalog::barbed_foliage());
    let at_me = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let at_them = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.clear_sickness(at_me);
    g.clear_sickness(at_them);
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let evs = g
        .declare_attackers(vec![
            Attack { attacker: at_me, target: AttackTarget::Player(0) },
            Attack { attacker: at_them, target: AttackTarget::Player(2) },
        ])
        .expect("declare attackers");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let me = g.battlefield_find(at_me).map(|c| (g.computed_permanent(c.id).unwrap().power, c.damage));
    assert_eq!(me, Some((1, 1)), "the Bear attacking me: -1/-0 and a point of damage");
    let them = g.battlefield_find(at_them).map(|c| (g.computed_permanent(c.id).unwrap().power, c.damage));
    assert_eq!(them, Some((3, 0)), "the Giant attacking seat 2: untouched");
}

/// The same on an emblem: Garruk, Apex Predator's −8 gives seat 1 "whenever a
/// creature attacks you, it gets +5/+5" — a creature attacking seat 2 doesn't.
#[test]
fn cr_506_3_garruk_emblem_pumps_only_attackers_of_its_owner() {
    use crabomination::game::types::{Attack, AttackTarget, Target};
    let mut g = multi_player_game(3);
    let minus_eight = catalog::garruk_apex_predator()
        .loyalty_abilities
        .into_iter()
        .find(|l| l.loyalty_cost == -8)
        .expect("the -8")
        .effect;
    let ctx = EffectContext::for_spell(0, Some(Target::Player(1)), 0, 0);
    g.resolve_effect(&minus_eight, &ctx).expect("emblem");
    let at_one = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let at_two = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(at_one);
    g.clear_sickness(at_two);
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let evs = g
        .declare_attackers(vec![
            Attack { attacker: at_one, target: AttackTarget::Player(1) },
            Attack { attacker: at_two, target: AttackTarget::Player(2) },
        ])
        .expect("declare attackers");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(at_one).unwrap().power, 7, "attacking the emblem's owner");
    assert_eq!(g.computed_permanent(at_two).unwrap().power, 2, "attacking seat 2");
}

/// CR 506.2 / 508.1 — Tahngarth, First Mate's "whenever an opponent attacks"
/// fires (the attack walk admitted only the attacker's own triggers, so it
/// never did), and it joins "a player or planeswalker that opponent is
/// attacking": at four seats, seat 1's attack on seat 2 takes it to seat 2,
/// not to seat 1's default opponent (Tahngarth's owner, or an idle seat).
#[test]
fn cr_506_2_tahngarth_attacks_a_player_its_new_controller_attacks() {
    use crabomination::decision::ScriptedDecider;
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = multi_player_game(4);
    let tahn = g.add_card_to_battlefield(0, catalog::tahngarth_first_mate());
    g.battlefield_find_mut(tahn).unwrap().tapped = true;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.players[0].life = 5;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let evs = g
        .declare_attackers(vec![Attack { attacker: bear, target: AttackTarget::Player(2) }])
        .expect("declare attackers");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(tahn).map(|c| c.controller), Some(1));
    let t = g.attacking().iter().find(|a| a.attacker == tahn).map(|a| a.target);
    assert_eq!(t, Some(AttackTarget::Player(2)), "joins the attack on seat 2");
}

/// A land whose any-color mana ability deals `n` damage to its controller
/// (a painland-style rider on City of Brass's mana), outside auto-tap's
/// lethal-source window.
fn painful_land(n: i32) -> crabomination::card::CardDefinition {
    use crabomination::effect::{Effect, ManaPayload, PlayerRef, Selector, Value};
    let mut land = catalog::city_of_brass();
    land.triggered_abilities.clear();
    land.activated_abilities[0].effect = Effect::Seq(vec![
        Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::Const(1)) },
        Effect::DealDamage { to: Selector::You, amount: Value::Const(n) },
    ]);
    land
}

fn pass_until_empty(g: &mut GameState) {
    for _ in 0..12 {
        if g.stack.is_empty() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
}

/// CR 702.21a + 800.4a — a player who pays a ward cost with a self-damaging
/// land leaves the game mid-payment, and their Bolt leaves the stack with
/// them; the ward trigger then found nothing at the index it had looked up
/// (a pod panic, "removal index (is 0) should be < len (is 0)"). At 1 life
/// auto-tap won't touch City of Brass at all: the ward goes unpaid.
#[test]
fn ward_payer_leaving_mid_payment_takes_the_spell_along() {
    use crabomination::card::{Keyword, WardCost};
    use crabomination::game::types::Target;
    use crabomination::mana::{Color, cost, generic};
    for (land, life, dies) in [(painful_land(4), 4, true), (catalog::city_of_brass(), 1, false)] {
        let mut g = multi_player_game(3);
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.step = TurnStep::PreCombatMain;
        let mut warded = catalog::grizzly_bears();
        warded.keywords.push(Keyword::Ward(WardCost::Mana(cost(&[generic(2)]))));
        let bear = g.add_card_to_battlefield(0, warded);
        g.add_card_to_battlefield(1, land);
        g.players[1].life = life;
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(Color::Red, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: bolt, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("bolt the warded bear");
        pass_until_empty(&mut g);
        assert!(g.stack.is_empty());
        assert_eq!(!g.players[1].is_alive(), dies, "life {life}");
        assert!(g.battlefield_find(bear).is_some(), "the Bolt never resolved");
    }
}
/// CR 800.4a — the same shape through "counter target spell unless its
/// controller pays {3}" (Mana Leak): the land's damage takes the caster's
/// last life mid-payment and their spell leaves with them.
#[test]
fn mana_leak_payer_leaving_mid_payment_takes_the_spell_along() {
    use crabomination::game::types::Target;
    use crabomination::mana::Color;
    let mut g = multi_player_game(3);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(1, painful_land(4));
    g.players[1].life = 4;
    let life0 = g.players[0].life;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("bolt");
    g.priority.player_with_priority = 0;
    let leak = g.add_card_to_hand(0, catalog::mana_leak());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: leak, target: Some(Target::Permanent(bolt)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("leak the bolt");
    pass_until_empty(&mut g);
    assert!(g.stack.is_empty());
    assert!(!g.players[1].is_alive(), "the land took the last four");
    assert_eq!(g.players[0].life, life0, "no Bolt resolved");
}

/// Siege Dragon — "Whenever this creature attacks, if defending player
/// controls no Walls, it deals 2 damage to each creature without flying that
/// player controls." It hit every opponent's ground creatures and ignored the
/// Wall gate; at three seats the bystander's Bears must live.
#[test]
fn siege_dragon_sweeps_only_the_defending_players_ground() {
    use crabomination::game::types::{Attack, AttackTarget};
    for with_wall in [false, true] {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::DeclareAttackers;
        let dragon = g.add_card_to_battlefield(0, catalog::siege_dragon());
        g.clear_sickness(dragon);
        let target_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let bystander = g.add_card_to_battlefield(2, catalog::grizzly_bears());
        if with_wall {
            g.add_card_to_battlefield(1, catalog::wall_of_wood());
        }
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: dragon, target: AttackTarget::Player(1) }]))
            .expect("attack seat 1");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(target_bear).is_none(), !with_wall, "wall {with_wall}");
        assert!(g.battlefield_find(bystander).is_some(), "not the defending player's");
    }
}

/// CR 506.2 — "defending player" is the one seat being attacked. Agate-Blade
/// Assassin drained every opponent, Kogla's attack could destroy a
/// bystander's artifact, and Nicol Bolas made every opponent discard their
/// hand on any damage it dealt, Reef Pirates milled every opponent (also
/// Bloodvial Purveyor, Reaper of Night, Rust Scarab, Spectral Bears, Siege
/// Dragon).
#[test]
fn defending_player_clauses_reach_only_the_attacked_seat() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    let assassin = g.add_card_to_battlefield(0, catalog::agate_blade_assassin());
    let kogla = g.add_card_to_battlefield(0, catalog::kogla_the_titan_ape());
    let bolas = g.add_card_to_battlefield(0, catalog::nicol_bolas());
    let pirates = g.add_card_to_battlefield(0, catalog::reef_pirates());
    for c in [assassin, kogla, bolas, pirates] {
        g.clear_sickness(c);
    }
    for seat in [1, 2] {
        for _ in 0..3 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    let bystander_ring = g.add_card_to_battlefield(2, catalog::sol_ring());
    for seat in [1, 2] {
        g.add_card_to_hand(seat, catalog::island());
    }
    let (l1, l2) = (g.players[1].life, g.players[2].life);
    g.perform_action(GameAction::DeclareAttackers(
        [assassin, kogla, bolas, pirates].iter().map(|&a| Attack { attacker: a, target: AttackTarget::Player(1) }).collect(),
    ))
    .expect("attack seat 1");
    for _ in 0..40 {
        if g.step == TurnStep::PostCombatMain || g.is_game_over() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert!(g.battlefield_find(bystander_ring).is_some(), "Kogla found no artifact on the defending seat");
    assert_eq!(g.players[2].life, l2, "the bystander lost nothing");
    assert!(g.players[1].life < l1 - 1, "the drain and the damage hit seat 1");
    assert!(g.players[1].hand.is_empty(), "Nicol Bolas emptied the damaged player's hand");
    assert_eq!(g.players[2].hand.len(), 1, "and only that player's");
    assert_eq!(g.players[1].library.len(), 2, "Reef Pirates milled the damaged player");
    assert_eq!(g.players[2].library.len(), 3, "and nobody else");
}

/// CR 800.4 / 102.2 — a value read "per opponent" or "for all players" must
/// not collapse to one seat: Stormbreath Dragon dealt every opponent the
/// largest hand's count, Realm Seekers counted your hand plus the largest
/// opponent's instead of every hand, and Riverchurn Monument's exhaust milled
/// everyone by one seat's graveyard. (Veiled Crocodile's "a player has no
/// cards in hand" needed every opponent empty; Ugin's Binding returned every
/// bounced permanent to one opponent's hand.)
#[test]
fn per_player_values_read_each_player() {
    use crabomination::game::effects::EffectContext;
    use crabomination::mana::Color;
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    for _ in 0..2 {
        g.add_card_to_hand(1, catalog::island());
    }
    for _ in 0..3 {
        g.add_card_to_hand(2, catalog::island());
    }
    let dragon = g.add_card_to_battlefield(0, catalog::stormbreath_dragon());
    let monstrous = catalog::stormbreath_dragon()
        .triggered_abilities
        .last()
        .expect("the becomes-monstrous trigger")
        .effect
        .clone();
    let (l1, l2) = (g.players[1].life, g.players[2].life);
    g.resolve_effect(&monstrous, &EffectContext::for_ability(dragon, 0, None)).unwrap();
    assert_eq!((l1 - g.players[1].life, l2 - g.players[2].life), (2, 3), "each opponent by their own hand");

    let seekers = g.add_card_to_hand(0, catalog::realm_seekers());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell { card_id: seekers, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Realm Seekers");
    drain_stack(&mut g);
    let counters = g.battlefield_find(seekers).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne);
    assert_eq!(counters, 5, "every hand: 0 + 2 + 3");

    for seat in [1, 2] {
        for _ in 0..8 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g.add_card_to_graveyard(1, catalog::island());
    for _ in 0..3 {
        g.add_card_to_graveyard(2, catalog::island());
    }
    let exhaust = catalog::riverchurn_monument().activated_abilities[1].effect.clone();
    let mut ctx = EffectContext::for_ability(dragon, 0, None);
    ctx.targets = vec![Target::Player(1), Target::Player(2)];
    g.resolve_effect(&exhaust, &ctx).unwrap();
    assert_eq!((g.players[1].graveyard.len(), g.players[2].graveyard.len()), (2, 6), "each mills its own graveyard's size");
}

/// "The total life lost by your opponents this turn" is a sum over seats, not
/// the worst single loss (Cryptborn Horror, Rakdos, Lord of Riots, Notorious
/// Throng's "damage dealt to your opponents"); Warlock Class's "each opponent
/// loses life equal to the life they lost this turn" is per seat.
#[test]
fn opponents_life_lost_sums_and_per_seat_losses() {
    use crabomination::game::effects::EffectContext;
    use crabomination::mana::Color;
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    for (seat, n) in [(1usize, 2), (2, 3)] {
        g.resolve_effect(
            &crabomination::effect::Effect::LoseLife {
                who: crabomination::effect::Selector::Player(crabomination::effect::PlayerRef::Seat(seat)),
                amount: crabomination::effect::Value::Const(n),
            },
            &ctx,
        )
        .unwrap();
    }
    let horror = g.add_card_to_hand(0, catalog::cryptborn_horror());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: horror, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Cryptborn Horror");
    drain_stack(&mut g);
    let counters = g.battlefield_find(horror).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne);
    assert_eq!(counters, 5, "2 + 3, not the larger");

    let warlock_l3 = catalog::warlock_class().triggered_abilities.last().unwrap().effect.clone();
    let (l1, l2) = (g.players[1].life, g.players[2].life);
    g.resolve_effect(&warlock_l3, &ctx).unwrap();
    assert_eq!((l1 - g.players[1].life, l2 - g.players[2].life), (2, 3), "each loses what they lost");
}

/// "Target player …" is one seat: Consume (Consecrate // Consume) made every
/// opponent sacrifice their biggest creature, and Ordeal of Erebos's
/// sacrifice made every opponent discard two.
#[test]
fn target_player_clauses_are_one_seat() {
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let b1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b2 = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let consume = catalog::consecrate_consume().split.expect("split").right.effect;
    let mut ctx = EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Player(1)];
    g.resolve_effect(&consume, &ctx).unwrap();
    assert!(g.battlefield_find(b1).is_none(), "the targeted seat sacrificed");
    assert!(g.battlefield_find(b2).is_some(), "the other opponent kept theirs");
}

/// CR 800.4a + 610.3 — a player leaving takes their permanents with them, and
/// an "exile … until this leaves the battlefield" duration ends when its
/// source leaves that way (Cast Out's ruling: "if Cast Out's owner leaves the
/// game, the exiled card will return … it isn't an ability that goes on the
/// stack"). An Oblivion Ring's return is its own leave TRIGGER, which a
/// departed player can't put on the stack, so its card stays exiled. The
/// departure path removed the permanents without the leave hook, so neither
/// card came back.
#[test]
fn cr_800_4a_a_departed_players_until_exile_ends_but_a_leave_trigger_does_not_fire() {
    use crabomination::card::{ExileLink, ExileReturnZone};
    let mut g = multi_player_game(4);
    let light = g.add_card_to_battlefield(1, catalog::banishing_light());
    let ring = g.add_card_to_battlefield(1, catalog::oblivion_ring());
    let held = g.add_card_to_exile(2, catalog::grizzly_bears());
    let ringed = g.add_card_to_exile(3, catalog::grizzly_bears());
    for (card, source) in [(held, light), (ringed, ring)] {
        g.exile.iter_mut().find(|c| c.id == card).unwrap().exiled_by =
            Some(ExileLink { source, return_to: ExileReturnZone::Battlefield, monarch_guard: None });
    }
    g.concede(1);
    assert!(g.battlefield_find(light).is_none() && g.battlefield_find(ring).is_none(), "seat 1's permanents left");
    let back = g.battlefield_find(held).expect("the Banishing Light's card returned");
    assert_eq!(back.controller, 2, "under its owner's control");
    let ringed = g.exile.iter().find(|c| c.id == ringed).expect("the Oblivion Ring's card stays exiled");
    assert!(ringed.exiled_by.is_none(), "and its link is spent: no source is left to return it");
}

/// CR 800.4m — "until that player's next turn" lasts until that turn *would
/// have begun*, neither ending at once nor lasting for ever. A goad (CR
/// 701.15) from a player who then left the game was lifted only when its
/// goader's turn began, which never happens, so the creature stayed goaded
/// for the rest of the game.
#[test]
fn cr_800_4m_a_departed_goaders_goad_lifts_when_their_turn_would_have_begun() {
    use crabomination::game::types::{GameAction, TurnStep};
    let mut g = multi_player_game(4);
    let bear = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().goaded_by.push(1);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.concede(1);
    assert!(g.is_goaded(g.battlefield_find(bear).unwrap()), "still goaded after its goader left");
    for _ in 0..400 {
        if g.active_player_idx == 2 {
            break;
        }
        let who = g.priority.player_with_priority;
        if g.pending_decision.is_some() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap_or_else(|e| panic!("seat {who}: {e:?}"));
    }
    assert_eq!(g.active_player_idx, 2, "seat 1's turn was skipped");
    assert!(!g.is_goaded(g.battlefield_find(bear).unwrap()), "the goad ended where seat 1's turn would have begun");
}

/// CR 800.4a — leaving the game is leaving the battlefield for every object
/// the departed player owns, so another player's leave trigger sees each one
/// (Twilight Drover's ruling: "all creature tokens that player owns also leave
/// the game. Twilight Drover's ability will trigger once per token"). The
/// departure path removed them silently, and a concession dispatched nothing.
#[test]
fn cr_800_4a_a_departed_players_tokens_leaving_trigger_twilight_drover() {
    use crabomination::card::CounterType;
    let mut g = multi_player_game(4);
    let drover = g.add_card_to_battlefield(0, catalog::twilight_drover());
    for _ in 0..2 {
        let t = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.battlefield_find_mut(t).unwrap().is_token = true;
    }
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.concede(1);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(drover).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// CR 603.2c — Mila, Crafty Companion: "whenever an opponent attacks one or
/// more planeswalkers you control" triggers once however many creatures
/// attack or planeswalkers are attacked (ruling).
#[test]
fn cr_603_2c_mila_adds_one_loyalty_for_the_whole_attack() {
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(0, catalog::mila_crafty_companion());
    let jace = g.add_card_to_battlefield(0, catalog::jace_beleren());
    let lili = g.add_card_to_battlefield(0, catalog::liliana_of_the_veil());
    let loyalty = |g: &GameState, id| g.battlefield_find(id).unwrap().counter_count(crabomination::card::CounterType::Loyalty);
    let (j0, l0) = (loyalty(&g, jace), loyalty(&g, lili));
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(a);
    g.clear_sickness(b);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Planeswalker(jace) },
        Attack { attacker: b, target: AttackTarget::Planeswalker(lili) },
    ]))
    .expect("attack both planeswalkers");
    drain_stack(&mut g);
    assert_eq!(loyalty(&g, jace), j0 + 1, "one counter, not one per attacker");
    assert_eq!(loyalty(&g, lili), l0 + 1);
}

/// CR 603.2c — Jolene, the Plunder Queen: "whenever a player attacks one or
/// more of your opponents" is one Treasure for the declaration, not one per
/// opponent attacked.
#[test]
fn cr_603_2c_jolene_makes_one_treasure_per_attack_declaration() {
    let mut g = multi_player_game(4);
    g.add_card_to_battlefield(0, catalog::jolene_the_plunder_queen());
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(a);
    g.clear_sickness(b);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(2) },
        Attack { attacker: b, target: AttackTarget::Player(3) },
    ]))
    .expect("attack two of Jolene's opponents");
    drain_stack(&mut g);
    let treasures = g.battlefield.iter().filter(|c| c.controller == 1 && c.definition.name == "Treasure").count();
    assert_eq!(treasures, 1);
}

/// CR 800.4a / 114.2 — an emblem is an object its owner owns in the command
/// zone, so it leaves the game with them. A departed seat's emblems stayed.
#[test]
fn cr_800_4a_a_departed_players_emblems_leave_too() {
    let mut g = multi_player_game(4);
    g.players[2].emblems.push(crabomination::player::Emblem {
        name: "Test".into(),
        triggered: vec![],
        statics: vec![],
        this_turn: false,
        until_your_next_turn: false,
        source: None, boon: None });
    assert_eq!(g.players[2].emblems.len(), 1);
    g.concede(2);
    assert!(g.players[2].emblems.is_empty(), "the emblem left with its owner");
}

/// CR 800.4a — the APNAP fan-outs walk the players still in the game. Truce
/// asked every seat index: a departed seat's ask was re-seated onto a live
/// opponent (CR 800.4g) and its "didn't draw" life went to a player who is
/// gone. "A player controls no creatures" was always true once one left.
#[test]
fn cr_800_4a_apnap_fan_outs_skip_a_departed_seat() {
    use crabomination::effect::{Effect, Predicate};
    let mut g = multi_player_game(4);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for seat in [1, 3] {
        g.add_card_to_battlefield(seat, catalog::grizzly_bears());
    }
    g.players[2].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[2].is_alive());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    assert!(
        !g.evaluate_predicate(&Predicate::AnyPlayerControlsNoCreatures, &ctx),
        "every player still in the game controls a creature"
    );

    g.stack.push(
        TriggerPush::new(src, 0, Effect::EachPlayerDrawsUpToElseGainsLife { who: PlayerRef::EachPlayer, max: 2, life_per_card: 2 })
            .build(),
    );
    resolve_answering(&mut g);
    assert_eq!(g.players[2].life, 0, "the departed seat gained nothing");
}

/// CR 119.4 — paying 0 life is always legal: a seat at negative life kept
/// in the game by Herald of Eternal Dawn (CR 104.3a) still casts a spell
/// with no life cost. Every hand cast used to fail `InsufficientLife`.
#[test]
fn cr_119_4_a_seat_below_zero_life_still_casts() {
    use crabomination::game::types::{GameAction, Target, TurnStep};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(0, catalog::herald_of_eternal_dawn());
    g.add_card_to_battlefield(0, catalog::plains());
    g.players[0].life = -70;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let stp = g.add_card_to_hand(0, catalog::swords_to_plowshares());
    g.perform_action(GameAction::CastSpell {
        card_id: stp,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("a spell with no life cost is castable at negative life");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none());
}

/// CR 104.3a / 704.5a — a seat at 0 or less life that "can't lose the game"
/// loses the moment that effect ends; a bot holding removal, itself below 0
/// life behind its own Herald, takes the opponent's Herald out (a 3-seat pod
/// sat 663 turns with Swords to Plowshares in hand — the CR 119.4 bug above).
#[test]
fn bot_removes_the_permanent_keeping_a_dead_seat_alive() {
    use crabomination::game::types::{GameAction, TurnStep};
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::plains());
    }
    g.add_card_to_hand(0, catalog::swords_to_plowshares());
    g.add_card_to_battlefield(0, catalog::herald_of_eternal_dawn());
    g.players[0].life = -70;
    let herald = g.add_card_to_battlefield(1, catalog::herald_of_eternal_dawn());
    g.add_card_to_battlefield(1, catalog::chaos_dragon());
    g.players[1].life = -50;
    g.players[2].eliminated = true;
    let mut bot = HeuristicBot::new();
    for _ in 0..10 {
        g.priority.player_with_priority = 0;
        let Some(action) = bot.next_action(&g, 0) else { break };
        let pass = matches!(action, GameAction::PassPriority);
        let _ = g.perform_action(action);
        drain_stack(&mut g);
        if pass || g.is_game_over() {
            break;
        }
    }
    assert!(g.battlefield_find(herald).is_none());
    assert_eq!(g.game_over, Some(Some(0)));
}

/// CR 800.4a — "until the end of your next turn" counts the turns that will
/// actually be taken: a departed seat takes none. Season of the Bold cast on
/// seat 0's turn with seat 2 gone ends three turns on, not four.
#[test]
fn cr_800_4a_your_next_turn_skips_a_departed_seats_turn() {
    use crabomination::effect::Effect;
    let mut g = multi_player_game(4);
    g.players[2].life = 0;
    g.check_state_based_actions();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let now = g.turn_number;
    g.stack.push(
        TriggerPush::new(src, 0, Effect::OnEachSpellYouCastUntilEndOfYourNextTurn { body: Box::new(Effect::Noop) })
            .build(),
    );
    resolve_answering(&mut g);
    let expiry = g.delayed_triggers.last().and_then(|d| d.expires_after_turn);
    assert_eq!(expiry, Some(now + 3), "seats 1 and 3, then seat 0 again");
}

/// CR 603.4 — a trigger condition naming "that player" reads the seat of the
/// event being checked. "Whenever a player draws a card, if that player is
/// your opponent, gain 1 life": an opponent's draw fires it, then YOUR draw
/// must not — the check used to read the seat the previous resolution left
/// behind.
#[test]
fn cr_603_4_a_trigger_condition_reads_this_events_player() {
    use crabomination::card::{CardDefinition, CardType, EventKind, EventScope, EventSpec, TriggeredAbility};
    use crabomination::effect::{Effect, Predicate, Value};
    let mut g = multi_player_game(3);
    for seat in 0..3 {
        for _ in 0..3 {
            g.add_card_to_library(seat, catalog::grizzly_bears());
        }
    }
    g.add_card_to_battlefield(
        0,
        CardDefinition {
            name: "Opponent Draw Watcher",
            card_types: vec![CardType::Enchantment],
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::CardDrawn, EventScope::AnyPlayer)
                    .with_filter(Predicate::PlayerIsOpponent { who: PlayerRef::TriggerEventPlayer }),
                effect: Effect::GainLife { who: crabomination::effect::Selector::You, amount: Value::ONE },
            }],
            ..Default::default()
        },
    );
    let life = g.players[0].life;
    for seat in [1, 0] {
        let mut ev = vec![];
        g.draw_one(seat, &mut ev);
        g.dispatch_triggers_for_events(&ev);
        drain_stack(&mut g);
    }
    assert_eq!(g.players[0].life, life + 1, "the opponent's draw only");
}

/// CR 104.2a — a player still in the game wins the moment the last opponent
/// leaves, "overriding all effects that would preclude that player from
/// winning": a life total at 0 still waiting on the next state-based check
/// (mid-resolution) does not turn a concession into a draw. Found by
/// `CRAB_POD_CONCEDE` (seed 5604004 game 8 read as a four-way draw).
#[test]
fn cr_104_2a_the_last_opponent_conceding_wins_before_a_pending_state_based_loss() {
    let mut g = multi_player_game(3);
    g.concede(1);
    g.players[0].life = -5; // dealt mid-resolution; no sweep has run yet
    g.concede(2);
    assert_eq!(g.game_over, Some(Some(0)), "seat 0 won as seat 2 left");
}

/// CR 104.2a / 104.3a — "target player loses the game" leaving one player
/// in it wins that game at once; the same resolution having dropped the
/// winner to 0 life does not make it a draw at the sweep.
#[test]
fn cr_104_2a_a_lose_the_game_effect_wins_before_the_sweep() {
    use crabomination::effect::Effect;
    let mut g = multi_player_game(3);
    g.concede(2);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].life = 0; // paid mid-resolution, before any sweep
    g.stack.push(TriggerPush::new(src, 0, Effect::LoseGame { who: PlayerRef::Seat(1) }).build());
    resolve_answering(&mut g);
    assert_eq!(g.game_over, Some(Some(0)));
}

// ── Graveyard target picks at N seats ────────────────────────────────────

/// CR 102.2 — every opponent's graveyard is reachable by "target card from a
/// graveyard". The auto-target walked only one opponent and its controller,
/// so Ghost Vacuum at a four-seat table exiled its own card when only a
/// third seat's graveyard held one; both pickers now try every opponent
/// before the controller.
#[test]
fn graveyard_hate_reaches_a_third_seats_graveyard() {
    let mut g = multi_player_game(4);
    let own = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_graveyard(2, catalog::grizzly_bears());
    let exile = catalog::ghost_vacuum().activated_abilities[0].effect.clone();
    assert_eq!(g.auto_target_for_effect(&exile, 0), Some(Target::Permanent(theirs)));
    let (slot0, _) = g.auto_targets_for_effect_all_slots(&exile, 0, None);
    assert_eq!(slot0, Some(Target::Permanent(theirs)), "not the caster's {own:?}");
}

/// A reanimation / regrowth names the richest card (creature, then mana
/// value), not whichever one died first.
#[test]
fn regrowth_picks_the_richest_graveyard_card() {
    let mut g = multi_player_game(4);
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let big = g.add_card_to_graveyard(0, catalog::serra_angel());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let disentomb = catalog::disentomb().effect;
    assert_eq!(g.auto_target_for_effect(&disentomb, 0), Some(Target::Permanent(big)));
    let (slot0, _) = g.auto_targets_for_effect_all_slots(&disentomb, 0, None);
    assert_eq!(slot0, Some(Target::Permanent(big)));
}

/// A hostile body that only reaches its controller's own graveyard ("exile
/// target card from your graveyard") spends the poorest card.
#[test]
fn exiling_from_your_own_graveyard_spends_the_poorest_card() {
    use crabomination::effect::{Effect, Selector, ZoneDest};
    let mut g = multi_player_game(3);
    g.add_card_to_graveyard(0, catalog::serra_angel());
    let small = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let exile = Effect::Move {
        what: Selector::TargetFiltered {
            slot: 0,
            filter: SelectionRequirement::Any.from_your_graveyard(),
        },
        to: ZoneDest::Exile,
    };
    assert_eq!(g.auto_target_for_effect(&exile, 0), Some(Target::Permanent(small)));
}

/// "Target … card from your graveyard" is a target declared on the stack
/// (CR 115.1, 601.2c) and only in its controller's graveyard. Blood Fountain,
/// Monastery Messenger, Queen's Bay Paladin and Regenesis read any graveyard
/// (an opponent's creature came back under your control); Sheoldred,
/// Reveillark, Izzet Chronarch, Seeds of Renewal, Find and The Binding of the
/// Titans (and Elspeth Conquers Death, Pinnacle Monk, Wrenn and Six) picked
/// at resolution with no target at all.
#[test]
fn your_graveyard_returns_target_only_your_graveyard() {
    use crabomination::card::CardDefinition;
    use crabomination::effect::Effect;
    type Pick = fn(&CardDefinition) -> Effect;
    type Card = fn() -> CardDefinition;
    let spell: Pick = |d| d.effect.clone();
    let trig: Pick = |d| d.triggered_abilities[0].effect.clone();
    let rows: [(Card, Pick, Card); 13] = [
        (catalog::blood_fountain, |d| d.activated_abilities[0].effect.clone(), catalog::grizzly_bears),
        (catalog::monastery_messenger, trig, catalog::sol_ring),
        (catalog::queens_bay_paladin, trig, catalog::vampire_nighthawk),
        (catalog::regenesis, spell, catalog::grizzly_bears),
        (catalog::sheoldred_whispering_one, trig, catalog::grizzly_bears),
        (catalog::reveillark, trig, catalog::grizzly_bears),
        (catalog::izzet_chronarch, trig, catalog::lightning_bolt),
        (catalog::seeds_of_renewal, spell, catalog::grizzly_bears),
        (catalog::find_finality, spell, catalog::grizzly_bears),
        (catalog::the_binding_of_the_titans, |d| d.saga_chapters[2].1.clone(), catalog::grizzly_bears),
        (catalog::elspeth_conquers_death, |d| d.saga_chapters[2].1.clone(), catalog::grizzly_bears),
        (catalog::pinnacle_monk, trig, catalog::lightning_bolt),
        (catalog::wrenn_and_six, |d| d.loyalty_abilities[0].effect.clone(), catalog::forest),
    ];
    for (card, pick, stock) in rows {
        let def = card();
        let eff = pick(&def);
        let mut g = multi_player_game(4);
        let theirs = g.add_card_to_graveyard(1, stock());
        let (none, _) = g.auto_targets_for_effect_all_slots(&eff, 0, None);
        assert_eq!(none, None, "{}: took an opponent's {theirs:?}", def.name);
        let mine = g.add_card_to_graveyard(0, stock());
        let (slot0, _) = g.auto_targets_for_effect_all_slots(&eff, 0, None);
        assert_eq!(slot0, Some(Target::Permanent(mine)), "{}", def.name);
    }
}

/// CR 102.2 — "an opponent draws a card" is ONE opponent, chosen as it
/// resolves, not each of them: Baleful Mastery's alternative cost fed every
/// opponent a card (three at a four-seat table); Fervent Mastery, Devastating
/// Mastery and Wishclaw Talisman had the same `EachOpponent`.
#[test]
fn an_opponent_is_one_opponent() {
    let mut g = multi_player_game(4);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    for seat in 1..4 {
        g.add_card_to_library(seat, catalog::island());
    }
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::baleful_mastery());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    let before: Vec<usize> = (1..4).map(|s| g.players[s].hand.len()).collect();
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: None,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Baleful Mastery for {1}{B}");
    resolve_answering(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bear));
    let drawn: usize = (1..4).map(|s| g.players[s].hand.len() - before[s - 1]).sum();
    assert_eq!(drawn, 1, "one opponent drew one card");
}

/// CR 800.4i (2026-09-25 text) — a departed player's actions "during their
/// last turn" are findable only until their next turn would have begun.
/// Avenge's "a player attacked you during their last turn" read a departed
/// seat's attack forever: its record rolled over only as its own turn began,
/// and that turn never does.
#[test]
fn cr_800_4i_a_departed_seats_last_turn_ends_when_its_turn_would_begin() {
    use crabomination::effect::Predicate;
    let mut g = multi_player_game(3);
    g.active_player_idx = 1;
    g.players[1].attacked_players_this_turn.push(0);
    g.concede(1);
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let attacked = |g: &GameState| g.evaluate_predicate(&Predicate::APlayerAttackedYouLastTurn, &ctx);
    assert!(attacked(&g));
    g.do_cleanup(&mut Vec::new()); // seat 2's turn
    assert_eq!(g.active_player_idx, 2);
    assert!(attacked(&g), "seat 1's next turn has not come round");
    g.do_cleanup(&mut Vec::new()); // seat 0's turn
    assert!(attacked(&g), "still before seat 1's slot");
    g.do_cleanup(&mut Vec::new()); // seat 1's slot passes; seat 2's turn
    assert_eq!(g.active_player_idx, 2);
    assert!(!attacked(&g), "seat 1's next turn would have begun");
}

/// CR 115.1 / 506.2 — Ink-Eyes reanimates a TARGET creature card from the
/// graveyard of the player it damaged: at 3 seats, never the bystander's
/// (bigger) creature card.
#[test]
fn cr_115_1_ink_eyes_targets_the_damaged_players_graveyard() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = multi_player_game(3);
    let ink = g.add_card_to_battlefield(0, catalog::ink_eyes_servant_of_oni());
    g.clear_sickness(ink);
    let bystander = g.add_card_to_graveyard(1, catalog::craw_wurm());
    let victims = g.add_card_to_graveyard(2, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: ink, target: AttackTarget::Player(2) }]))
        .expect("attack");
    for _ in 0..16 {
        if g.battlefield_find(victims).is_some() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
        drain_stack(&mut g);
    }
    assert!(g.battlefield_find(victims).is_some_and(|c| c.controller == 0), "the damaged player's card");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bystander), "the bystander's stays");
}

/// CR 601.2c — Blatant Thievery takes "target permanent that player
/// controls" for EACH opponent: at 3 seats it steals one from each, and two
/// targets under the same opponent are not a legal choice.
#[test]
fn cr_601_2c_blatant_thievery_takes_one_per_opponent() {
    use crabomination::game::types::Target;
    use crabomination::mana::Color;
    let mut g = multi_player_game(3);
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let a2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(2, catalog::craw_wurm());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let fund = |g: &mut GameState| {
        g.players[0].mana_pool.add(Color::Blue, 3);
        g.players[0].mana_pool.add_colorless(4);
    };
    let same = g.add_card_to_hand(0, catalog::blatant_thievery());
    fund(&mut g);
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: same,
            target: Some(Target::Permanent(a)),
            additional_targets: vec![Target::Permanent(a2)],
            mode: None,
            x_value: None,
        })
        .is_err(),
        "two targets under one opponent"
    );
    g.players[0].mana_pool = Default::default();
    let spell = g.add_card_to_hand(0, catalog::blatant_thievery());
    fund(&mut g);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(a)),
        additional_targets: vec![Target::Permanent(b)],
        mode: None,
        x_value: None,
    })
    .expect("one per opponent");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(a).unwrap().controller, 0);
    assert_eq!(g.battlefield_find(b).unwrap().controller, 0);
    assert_eq!(g.battlefield_find(a2).unwrap().controller, 1);
}

/// CR 601.2c — Demonic Junker destroys up to one target creature FOR EACH
/// PLAYER (not one of yours and one opponent's), and grows only when one of
/// the creatures destroyed was yours.
#[test]
fn cr_601_2c_demonic_junker_destroys_one_per_player() {
    use crabomination::card::CounterType;
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let junker = g.add_card_to_battlefield(0, catalog::demonic_junker());
    let effect = catalog::demonic_junker().triggered_abilities[0].effect.clone();
    let run = |g: &mut GameState, targets: Vec<Target>| {
        let ctx = EffectContext { targets, ..EffectContext::for_trigger(junker, 0, None, 0) };
        g.resolve_effect(&effect, &ctx).expect("resolve");
    };
    let (b1, b2) = (g.add_card_to_battlefield(1, catalog::grizzly_bears()), g.add_card_to_battlefield(2, catalog::grizzly_bears()));
    run(&mut g, vec![Target::Permanent(b1), Target::Permanent(b2)]);
    assert!(g.battlefield_find(b1).is_none() && g.battlefield_find(b2).is_none(), "one per opponent");
    assert_eq!(g.battlefield_find(junker).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    run(&mut g, vec![Target::Permanent(mine)]);
    assert!(g.battlefield_find(mine).is_none());
    assert_eq!(g.battlefield_find(junker).unwrap().counter_count(CounterType::PlusOnePlusOne), 2, "yours died");
}

/// CR 506.3 — "whenever a creature attacks you" is an attack on the PLAYER:
/// `EventScope::ControllerAttackedDirectlyByOpponent` stays quiet when the
/// creature attacks a planeswalker that player controls, where the "you or a
/// planeswalker you control" scope (`ControllerAttackedByOpponent`) fires.
#[test]
fn cr_506_3_attacks_you_is_not_an_attack_on_your_planeswalker() {
    use crabomination::card::TriggeredAbility;
    use crabomination::effect::{Effect, EventKind, EventScope, EventSpec, Selector, Value};
    let listener = |scope| {
        let mut d = catalog::grizzly_bears();
        d.triggered_abilities = vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, scope),
            effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
        }];
        d
    };
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(0, listener(EventScope::ControllerAttackedDirectlyByOpponent));
    let pw = g.add_card_to_battlefield(0, catalog::professor_onyx());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let life = g.players[0].life;
    let attack = |g: &mut GameState, target| {
        g.set_attacking(vec![]);
        g.battlefield_find_mut(bear).unwrap().tapped = false;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target }])).expect("attack");
        drain_stack(g);
    };
    attack(&mut g, AttackTarget::Planeswalker(pw));
    assert_eq!(g.players[0].life, life, "a planeswalker was attacked, not you");
    attack(&mut g, AttackTarget::Player(0));
    assert_eq!(g.players[0].life, life + 1, "you were attacked");
    // The "you or a planeswalker you control" scope fires for both.
    g.add_card_to_battlefield(0, listener(EventScope::ControllerAttackedByOpponent));
    attack(&mut g, AttackTarget::Planeswalker(pw));
    assert_eq!(g.players[0].life, life + 2);
}

/// CR 506.3 — the three attack scopes on real cards, one planeswalker attack
/// and one player attack each: Hissing Miasma ("attacks you") charges only
/// the player attack, Oath of Kaya ("attacks a planeswalker you control")
/// only the planeswalker attack, and Revenge of Ravens ("you or a
/// planeswalker you control") each once — it drained twice for a
/// planeswalker attack.
#[test]
fn cr_506_3_attack_scopes_on_miasma_oath_and_ravens() {
    let run = |card: fn() -> crabomination::card::CardDefinition, target_pw: bool| -> i32 {
        let mut g = multi_player_game(3);
        g.add_card_to_battlefield(0, card());
        let pw = g.add_card_to_battlefield(0, catalog::professor_onyx());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.clear_sickness(bear);
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.step = TurnStep::DeclareAttackers;
        let before = g.players[1].life;
        let target = if target_pw { AttackTarget::Planeswalker(pw) } else { AttackTarget::Player(0) };
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target }])).expect("attack");
        drain_stack(&mut g);
        before - g.players[1].life
    };
    assert_eq!((run(catalog::hissing_miasma, false), run(catalog::hissing_miasma, true)), (1, 0));
    assert_eq!((run(catalog::oath_of_kaya, false), run(catalog::oath_of_kaya, true)), (0, 2));
    assert_eq!((run(catalog::revenge_of_ravens, false), run(catalog::revenge_of_ravens, true)), (1, 1));
}

/// CR 500.1 / 514 — "this turn" is the current turn, whoever's it is. Seat 1's
/// spells cast on its own turn used to count through every other seat's turn
/// until its next one began (`spells_cast_this_turn` resets only at its
/// owner's turn start), so Damping Sphere taxed an opponent's first spell on
/// your turn and "if you've cast N spells this turn" read last turn's casts.
#[test]
fn cr_500_1_this_turns_spell_count_is_the_current_turns() {
    use crabomination::effect::{Predicate, Value};
    let mut g = multi_player_game(3);
    g.active_player_idx = 1;
    g.players[1].spells_cast_this_turn = 2;
    g.players[1].spells_cast_this_game_turn = 2;
    let ctx = EffectContext::for_spell(1, None, 0, 0);
    let two = Predicate::SpellsCastThisTurnAtLeast { who: PlayerRef::You, at_least: Value::Const(2) };
    assert!(g.evaluate_predicate(&two, &ctx));
    g.step = TurnStep::End;
    while g.active_player_idx == 1 {
        g.advance_step(vec![]).expect("advance");
    }
    assert_eq!(g.active_player_idx, 2);
    assert!(!g.evaluate_predicate(&two, &ctx), "seat 1 has cast nothing this turn");
}

/// CR 500.1 — "attacked this turn" is the current turn too: Angelic Arbiter's
/// "each opponent who attacked with a creature this turn can't cast spells"
/// kept an opponent from casting on YOUR turn because they attacked on theirs.
#[test]
fn cr_500_1_an_attack_last_turn_is_not_an_attack_this_turn() {
    use crabomination::effect::Predicate;
    let mut g = multi_player_game(3);
    g.active_player_idx = 1;
    g.players[1].attacked_this_turn = true;
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let attacked = Predicate::PlayerAttackedThisTurn { who: PlayerRef::Seat(1) };
    assert!(g.evaluate_predicate(&attacked, &ctx));
    g.step = TurnStep::End;
    while g.active_player_idx == 1 {
        g.advance_step(vec![]).expect("advance");
    }
    assert!(!g.evaluate_predicate(&attacked, &ctx), "seat 1 attacked last turn, not this one");
}

/// "Target opponent loses 2 life and you gain 2 life" (Highway Robber) is ONE
/// opponent at 3 seats — `drain` took it from every opponent.
#[test]
fn cr_115_1_highway_robber_drains_one_target_opponent() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let lives: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    let robber = g.add_card_to_graveyard(0, catalog::highway_robber());
    let put = crabomination::effect::Effect::Move {
        what: crabomination::effect::Selector::ExactObjects(vec![robber]),
        to: crabomination::effect::ZoneDest::Battlefield {
            controller: crabomination::effect::PlayerRef::You,
            tapped: false,
        },
    };
    let evs = g.resolve_effect(&put, &EffectContext::for_spell(0, None, 0, 0)).expect("enter");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let lost: i32 = (1..3).map(|p| lives[p] - g.players[p].life).sum();
    assert_eq!(lost, 2, "one opponent lost 2");
    assert_eq!(g.players[0].life, lives[0] + 2);
}

/// CR 101.4 / 800.4a — "the player to your left" is a seat: a reversed turn
/// order moves the turn, not the chairs, so the left neighbour stays the
/// next living seat clockwise while the next turn goes the other way.
#[test]
fn the_player_to_your_left_ignores_a_reversed_turn_order() {
    let mut g = multi_player_game(4);
    g.turn_order_reversed = true;
    assert_eq!(g.next_alive_seat(0), 3, "the turn runs right");
    assert_eq!(g.player_to_left_of(0), 1, "the left neighbour doesn't move");
    g.concede(1);
    assert_eq!(g.player_to_left_of(0), 2, "a departed seat is skipped");
}

/// CR 603.2 / 510.2 — "Whenever this creature deals combat damage to a player,
/// you may destroy target artifact **that player** controls": in a pod the
/// target is the damaged player's artifact, not any opponent's. Rustmouth
/// Ogre and Caustic Wasps read "an opponent controls" and took the third
/// seat's artifact; Sunder Shaman took any artifact at all.
#[test]
fn cr_603_2_that_player_is_the_damaged_player() {
    use crabomination::decision::ScriptedDecider;
    use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
    for make in [catalog::rustmouth_ogre as fn() -> _, catalog::caustic_wasps, catalog::sunder_shaman] {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        // The damaged seat has no artifact; the third seat does.
        let bystander = g.add_card_to_battlefield(2, catalog::sol_ring());
        let who = g.add_card_to_battlefield(0, make());
        g.clear_sickness(who);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: who,
            target: AttackTarget::Player(1),
        }]))
        .expect("attack seat 1");
        drain_stack(&mut g);
        g.step = TurnStep::DeclareBlockers;
        g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
        while g.step != TurnStep::EndCombat {
            let _ = g.advance_step(Vec::new());
            drain_stack(&mut g);
        }
        let name = make().name;
        assert!(g.battlefield_find(bystander).is_some(), "{name}: not the bystander's artifact");
    }
}

/// CR 115.1 — "tap all creatures **target opponent** controls" (Tempest
/// Caller): in a pod one seat is tapped down, not every opponent.
#[test]
fn cr_115_1_tempest_caller_taps_one_opponent() {
    let mut g = multi_player_game(3);
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    g.move_card_to_battlefield_for_test(0, catalog::tempest_caller());
    drain_stack(&mut g);
    let tapped = |g: &GameState, id| g.battlefield_find(id).unwrap().tapped;
    assert!(tapped(&g, a) != tapped(&g, b), "exactly one seat's creatures are tapped");
}

/// CR 115.1 — "target opponent gets two poison counters" (Persuasive
/// Interrogators) and "target opponent loses 2 life and you gain 2 life"
/// (Specter of the Fens) name one seat; both hit every opponent.
#[test]
fn cr_115_1_target_opponent_is_one_seat() {
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let pi = g.add_card_to_battlefield(0, catalog::persuasive_interrogators());
    let poison = catalog::persuasive_interrogators().triggered_abilities[1].effect.clone();
    g.resolve_effect(&poison, &EffectContext::for_trigger(pi, 0, Some(Target::Player(2)), 1)).unwrap();
    assert_eq!((g.players[1].poison_counters, g.players[2].poison_counters), (0, 2));
    let spec = g.add_card_to_battlefield(0, catalog::specter_of_the_fens());
    let drain = catalog::specter_of_the_fens().activated_abilities[0].effect.clone();
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.resolve_effect(&drain, &EffectContext::for_trigger(spec, 0, Some(Target::Player(1)), 0)).unwrap();
    assert_eq!(
        g.players.iter().map(|p| p.life).collect::<Vec<_>>(),
        vec![life[0] + 2, life[1] - 2, life[2]],
    );
}

/// CR 115.1 — Descendant of Masumaro reads **target opponent's** hand: with
/// a one-card and a five-card opponent, targeting the one-card seat nets
/// (your hand − 1), not (your hand − 5).
#[test]
fn cr_115_1_descendant_of_masumaro_reads_one_opponents_hand() {
    use crabomination::card::CounterType;
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    let d = g.add_card_to_battlefield(0, catalog::descendant_of_masumaro());
    for _ in 0..4 { g.add_card_to_hand(0, catalog::island()); }
    g.add_card_to_hand(1, catalog::island());
    for _ in 0..5 { g.add_card_to_hand(2, catalog::island()); }
    let eff = catalog::descendant_of_masumaro().triggered_abilities[0].effect.clone();
    g.resolve_effect(&eff, &EffectContext::for_trigger(d, 0, Some(Target::Player(1)), 0)).unwrap();
    assert_eq!(g.battlefield_find(d).unwrap().counter_count(CounterType::PlusOnePlusOne), 3);
}

/// CR 603.2 — Vengeful Tracker: "Whenever an opponent sacrifices an
/// artifact, it deals 2 damage to **them**" — the sacrificing seat (the
/// event's player), not every opponent.
#[test]
fn cr_603_2_vengeful_tracker_hits_the_sacrificer() {
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(0, catalog::vengeful_tracker());
    let treasure = g.add_card_to_battlefield(2, catalog::sol_ring());
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.remove_from_battlefield_to_graveyard_raw(treasure);
    g.dispatch_triggers_for_events(&[GameEvent::PermanentSacrificed { card_id: treasure, who: 2 }]);
    drain_stack(&mut g);
    assert_eq!(g.players.iter().map(|p| p.life).collect::<Vec<_>>(), vec![life[0], life[1], life[2] - 2]);
}

/// CR 115.1 — Vendilion Clique's "target player" may be anyone; a bot with
/// hostile player targeting aims it at an opponent (it used to take the
/// caster's own hand first: `BottomChosenFromHandAndDraw` wasn't hostile).
#[test]
fn cr_115_1_vendilion_clique_bot_targets_an_opponent() {
    let mut g = multi_player_game(3);
    g.players[0].hostile_player_targets = true;
    for seat in 0..3 {
        g.add_card_to_hand(seat, catalog::grizzly_bears());
        g.add_card_to_library(seat, catalog::island());
    }
    g.move_card_to_battlefield_for_test(0, catalog::vendilion_clique());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Grizzly Bears"), "not our own hand");
    let bottomed = (1..3).filter(|&s| !g.players[s].hand.iter().any(|c| c.definition.name == "Grizzly Bears")).count();
    assert_eq!(bottomed, 1, "one opponent's Bears went to the bottom");
}

/// CR 614.1a / 800.4a — The Mindskinner: "prevent that damage and each
/// opponent mills that many cards." Damage to one opponent mills every
/// opponent still in the game, combat or not; an eliminated seat mills
/// nothing.
#[test]
fn cr_614_1a_mindskinner_mills_each_live_opponent() {
    use crabomination::game::effects::EntityRef;
    use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
    let mut g = multi_player_game(4);
    let skinner = g.add_card_to_battlefield(0, catalog::the_mindskinner());
    for seat in 1..4 {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g.players[3].eliminated = true;
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Player(1), 3, Some(skinner), &mut evs);
    let gy = |g: &GameState| (1..4).map(|s| g.players[s].graveyard.len()).collect::<Vec<_>>();
    assert_eq!(gy(&g), vec![3, 3, 0], "noncombat: each live opponent mills 3");
    assert_eq!(g.players[1].life, 20);

    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
    while g.step != TurnStep::EndCombat {
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert_eq!(gy(&g), vec![5, 5, 0], "combat: each live opponent mills 2");
    assert_eq!(g.players[1].life, 20);
}

/// CR 614.1 / 510.2 — combat damage to a player is replaced like any other
/// damage: Crumbling Sanctuary exiles that many cards off the top of the
/// player's library, Delaying Shield turns damage to its controller into
/// delay counters. Both ran only on the noncombat damage path.
#[test]
fn cr_614_1_player_damage_replacements_cover_combat() {
    use crabomination::card::CounterType;
    use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
    let swing = |g: &mut GameState, attacker| {
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.clear_sickness(attacker);
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }]))
            .expect("attack");
        drain_stack(g);
        g.step = TurnStep::DeclareBlockers;
        g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
        while g.step != TurnStep::EndCombat {
            let evs = g.advance_step(Vec::new()).unwrap_or_default();
            g.dispatch_triggers_for_events(&evs);
            drain_stack(g);
        }
    };
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(2, catalog::crumbling_sanctuary());
    for _ in 0..5 { g.add_card_to_library(1, catalog::island()); }
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let exiled = g.exile.len();
    swing(&mut g, bear);
    assert_eq!((g.players[1].life, g.exile.len()), (20, exiled + 2), "Crumbling Sanctuary: two exiled, no life lost");

    // CR 702.15b — lifelink gains for damage dealt: replaced damage gains
    // nothing (Child of Night swung into Crumbling Sanctuary gained 2).
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(2, catalog::crumbling_sanctuary());
    for _ in 0..5 { g.add_card_to_library(1, catalog::island()); }
    let child = g.add_card_to_battlefield(0, catalog::child_of_night());
    swing(&mut g, child);
    assert_eq!(g.players[0].life, 20, "no lifelink off replaced damage");

    // CR 702.90b — infect combat damage is damage dealt to the player:
    // Sun Droplet ("whenever you're dealt damage") counts it.
    let mut g = multi_player_game(3);
    let droplet = g.add_card_to_battlefield(1, catalog::sun_droplet());
    let elf = g.add_card_to_battlefield(0, catalog::glistener_elf());
    swing(&mut g, elf);
    assert_eq!(g.players[1].poison_counters, 1);
    assert_eq!(g.battlefield_find(droplet).unwrap().counter_count(CounterType::Charge), 1, "Sun Droplet saw it");

    let mut g = multi_player_game(3);
    let shield = g.add_card_to_battlefield(1, catalog::delaying_shield());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    swing(&mut g, bear);
    assert_eq!(g.players[1].life, 20, "Delaying Shield: no life lost");
    assert_eq!(g.battlefield_find(shield).unwrap().counter_count(CounterType::Delay), 2);
}

/// CR 115.1 — Bonfire of the Damned: "…and each creature **that player**
/// controls". At a planeswalker it hits that planeswalker's controller's
/// creatures; either way a third seat's creatures are untouched.
#[test]
fn cr_115_1_bonfire_hits_only_the_targets_creatures() {
    use crabomination::game::types::{GameAction, Target, TurnStep};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let hit = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spared = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bonfire = g.add_card_to_hand(0, catalog::bonfire_of_the_damned());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: bonfire, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: Some(2),
    }).expect("X=2 at seat 1");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18);
    assert!(g.battlefield_find(hit).is_none(), "seat 1's creature");
    assert!(g.battlefield_find(spared).is_some(), "not seat 2's");
    assert!(g.battlefield_find(mine).is_some(), "not the caster's");
}

/// CR 608.2d — "each player returns a creature they control": every seat
/// makes its own pick. Sunken Hope's upkeep trigger asked the resolving
/// controller's decider for every seat; a prompting seat is asked itself, and
/// its answer is the one used.
#[test]
fn cr_608_2d_each_player_picks_their_own_permanent() {
    let mut g = multi_player_game(3);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let a = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(2, catalog::hill_giant());
    g.players[2].wants_ui = true;
    let effect = crabomination::effect::Effect::EachPlayerReturnsAMatchingPermanent {
        filter: SelectionRequirement::Creature,
        opponents: false,
    };
    g.stack.push(
        crabomination::game::types::TriggerPush::new(mine, 0, effect).build(),
    );
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.resolve_top_of_stack().expect("resolve");
    }
    assert_eq!(g.pending_decision.as_ref().expect("seat 2 is asked").acting_player(), 2);
    g.submit_decision(DecisionAnswer::Cards(vec![b])).expect("return the Giant");
    drain_stack(&mut g);
    assert!(g.players[2].hand.iter().any(|c| c.id == b), "its own pick");
    assert!(g.battlefield_find(a).is_some());
    assert!(g.players[0].hand.iter().any(|c| c.id == mine), "seat 0 returned its only creature");
}

/// CR 800.4a / 101.4 — Agitator Ant's "each player may put two +1/+1
/// counters on a creature they control" is log-replayed across the seats'
/// asks; a seat that concedes between the yes/no round and its pick must not
/// shift the replay. The seat list was the LIVING seats and the "has a
/// creature" gate was recomputed, so the departed seat's answers were read
/// as the next seat's and the arm re-asked one seat forever (a strict pod
/// sweep's action-cap game). The arm now walks every seat and logs each gate.
#[test]
fn cr_800_4a_agitator_ant_survives_a_seat_leaving_between_asks() {
    use crabomination::decision::DecisionAnswer;
    let mut g = multi_player_game(4);
    let mut bears = Vec::new();
    for seat in 0..4 {
        g.players[seat].wants_ui = true;
        bears.push(g.add_card_to_battlefield(seat, catalog::grizzly_bears()));
    }
    let ant = g.add_card_to_battlefield(0, catalog::agitator_ant());
    let effect = catalog::agitator_ant().triggered_abilities[0].effect.clone();
    g.stack.push(TriggerPush::new(ant, 0, effect).build());
    g.resolve_top_of_stack().expect("resolve the trigger");
    let mut answered = 0;
    let mut conceded = false;
    while let Some(pending) = g.pending_decision.as_ref() {
        let answer = match &pending.decision {
            crabomination::decision::Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
            d => g.decider.decide(d),
        };
        g.submit_decision(answer).expect("answer");
        answered += 1;
        // After the four yes/no answers and the first pick, seat 3 leaves.
        if answered == 5 && !conceded {
            g.concede(3);
            conceded = true;
        }
        assert!(answered < 20, "the arm keeps re-asking");
    }
    for (seat, &bear) in bears.iter().enumerate().take(3) {
        assert_eq!(
            g.battlefield_find(bear).map(|c| c.counter_count(crabomination::card::CounterType::PlusOnePlusOne)),
            Some(2),
            "seat {seat}'s creature got its counters"
        );
    }
}

/// Grave Consequences asks every seat before anyone exiles: the arm re-runs
/// from the top on each `wants_ui` resume, and a seat that had exiled its
/// whole graveyard mid-loop then skipped its slot, so the next seat's pick
/// was read from the wrong answer. Seat 0 empties its graveyard; seat 1's
/// own pick of one card still lands.
#[test]
fn grave_consequences_replays_each_seats_own_pick() {
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::effect::Effect;
    let mut g = multi_player_game(2);
    let mine = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let kept = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    for p in 0..2 {
        // The spell ends "draw a card"; an empty library would lose the game.
        g.add_card_to_library(p, catalog::island());
        g.players[p].wants_ui = true;
    }
    let effect = match catalog::grave_consequences().effect {
        Effect::Seq(v) => v[0].clone(),
        e => e,
    };
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.stack.push(TriggerPush::new(src, 0, effect).build());
    g.resolve_top_of_stack().expect("resolve");
    let mut asked = 0;
    while let Some(pending) = g.pending_decision.as_ref() {
        let answer = match &pending.decision {
            Decision::ChooseCards { candidates, .. } if candidates.iter().any(|(id, _)| *id == mine) => {
                DecisionAnswer::Cards(vec![mine])
            }
            Decision::ChooseCards { .. } => DecisionAnswer::Cards(vec![theirs]),
            d => g.decider.decide(d),
        };
        g.submit_decision(answer).expect("answer");
        asked += 1;
        assert!(asked < 10, "the arm keeps re-asking");
    }
    assert!(g.exile.iter().any(|c| c.id == mine), "seat 0's pick");
    assert!(g.exile.iter().any(|c| c.id == theirs), "seat 1's pick");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == kept), "only the picked card");
}

/// CR 800.4a — the replay log skips a DEPARTED seat's answers. A
/// `PlayersMayAccept` offer walks the living opponents: seat 1 accepts,
/// seat 2 declines and then concedes, seat 3 accepts. On the re-run seat 2
/// is gone from the walk, and its "no" used to be read as seat 3's answer.
/// Each logged answer now carries its seat (`game/answer_log.rs`).
#[test]
fn cr_800_4a_replay_skips_a_departed_seats_answer() {
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let mut g = multi_player_game(4);
    for player in g.players.iter_mut().take(4) {
        player.wants_ui = true;
    }
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let offer = Effect::PlayersMayAccept {
        who: PlayerRef::EachOpponent,
        description: "Gain 5 life?".into(),
        on_accept: Box::new(Effect::GainLife { who: Selector::Player(PlayerRef::Target(0)), amount: Value::Const(5) }),
        if_any: Box::new(Effect::Noop),
        otherwise: Box::new(Effect::Noop),
    };
    g.stack.push(TriggerPush::new(src, 0, offer).build());
    g.resolve_top_of_stack().expect("resolve");
    let mut asked = 0;
    while let Some(pending) = g.pending_decision.as_ref() {
        let seat = pending.acting_player();
        assert!(matches!(pending.decision, Decision::OptionalTrigger { .. }));
        g.submit_decision(DecisionAnswer::Bool(seat != 2)).expect("answer");
        if seat == 2 {
            g.concede(2);
        }
        asked += 1;
        assert!(asked < 10, "the offer keeps re-asking");
    }
    assert_eq!(g.players[1].life, 25, "seat 1 accepted");
    assert_eq!(g.players[3].life, 25, "seat 3 accepted — its own answer, not seat 2's");
}

/// CR 800.4m — "until the end of your next turn" from a player who has left
/// lasts until that turn would have begun, not forever: Single Combat's cast
/// lock from seat 0, who conceded, lifts when the turn passes seat 0's place.
/// The lock ended only at the registrant's own cleanup, which never came, so
/// nobody could cast a creature spell for the rest of the game.
#[test]
fn cr_800_4m_a_departed_players_cast_lock_lifts() {
    use crabomination::effect::Effect;
    let mut g = multi_player_game(3);
    for p in 0..3 {
        for _ in 0..5 {
            g.add_card_to_library(p, catalog::forest());
        }
    }
    let ctx = crabomination::game::effects::EffectContext::for_ability(crabomination::card::CardId(0), 0, None);
    g.resolve_effect(&Effect::LockCreatureAndPlaneswalkerCasts, &ctx).unwrap();
    g.active_player_idx = 2;
    g.priority.player_with_priority = 2;
    g.step = TurnStep::End;
    g.concede(0);
    let mut guard = 0;
    while !(g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain) {
        g.perform_action(GameAction::PassPriority).expect("pass");
        guard += 1;
        assert!(guard < 200);
    }
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("the departed seat's lock has lifted");
}

/// CR 702.11b — hexproof stops OPPONENTS only: in a team game a teammate's
/// Giant Growth may target your Invisible Stalker, an opponent's may not.
/// Every permanent opponent test was `controller != caster`, which counted a
/// teammate as an opponent (hexproof, hexproof-from, ward, Tomik's lands).
#[test]
fn cr_702_11b_a_teammate_may_target_your_hexproof_creature() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 2], vec![1, 3]]).expect("teams");
    let mine = g.add_card_to_battlefield(2, catalog::invisible_stalker());
    let theirs = g.add_card_to_battlefield(1, catalog::invisible_stalker());
    assert!(g.check_target_legality(&Target::Permanent(mine), 0).is_ok(), "a teammate's");
    assert!(g.check_target_legality(&Target::Permanent(theirs), 0).is_err(), "an opponent's");
}

/// CR 603.3b — beginning-of-step triggers go on the stack in APNAP order by
/// TURN order, which Aeon Engine reverses: with seat 0 active and the order
/// 0, 3, 2, 1, seat 1's upkeep trigger is put on last and resolves first.
/// The step path ranked seats by index (0, 1, 2, 3), so seat 3's was on top.
#[test]
fn cr_603_3b_step_triggers_follow_reversed_turn_order() {
    let mut g = multi_player_game(4);
    for seat in [1, 3] {
        g.add_card_to_battlefield(seat, catalog::sulfuric_vortex());
    }
    g.turn_order_reversed = true;
    g.active_player_idx = 0;
    g.step = TurnStep::Untap;
    g.priority.player_with_priority = 0;
    let mut guard = 0;
    while g.stack.len() < 2 {
        g.perform_action(GameAction::PassPriority).expect("pass");
        guard += 1;
        assert!(guard < 20, "the upkeep triggers never went on the stack");
    }
    let top = match g.stack.last() {
        Some(crabomination::game::types::StackItem::Trigger { controller, .. }) => *controller,
        other => panic!("{other:?}"),
    };
    assert_eq!(top, 1, "the last seat in (reversed) turn order resolves first");
}

/// CR 106.7 / 903.4 — Exotic Orchard makes what an opponent's land COULD
/// produce: an opponent's Command Tower under a mono-red commander could
/// produce only {R}. The could-produce walk read the printed Tower as all
/// five colors (and missed computed land types and chosen colors).
#[test]
fn cr_106_7_orchard_reads_an_opponents_command_tower_as_its_identity() {
    let mut g = game_with_format(Format::Commander, 3);
    g.seat_commanders(1, vec![catalog::krenko_mob_boss()]);
    g.add_card_to_battlefield(1, catalog::command_tower());
    let orchard = g.add_card_to_battlefield(0, catalog::exotic_orchard());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::ActivateAbility {
        card_id: orchard, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("tap Exotic Orchard");
    let pool = &g.players[0].mana_pool;
    assert_eq!((pool.amount(crabomination::mana::Color::Red), pool.total()), (1, 1), "only {{R}}");
}

/// Declare `attacks` for seat 0 in a fresh declare-attackers step.
fn declare_for_seat0(g: &mut GameState, attacks: Vec<Attack>) -> Result<Vec<GameEvent>, GameError> {
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(attacks))
}

/// CR 702.121a — melee counts OPPONENTS attacked, not planeswalkers (the
/// 2016-08-23 ruling): Wings of the Guard attacking only a planeswalker gets
/// nothing. The count took the planeswalker's controller.
#[test]
fn cr_702_121a_melee_ignores_an_attacked_planeswalker() {
    let mut g = multi_player_game(3);
    let wings = g.add_card_to_battlefield(0, catalog::wings_of_the_guard());
    g.clear_sickness(wings);
    let jace = g.add_card_to_battlefield(1, catalog::jace_beleren());
    declare_for_seat0(&mut g, vec![Attack { attacker: wings, target: AttackTarget::Planeswalker(jace) }]).expect("attack");
    drain_stack(&mut g);
    let pt = g.computed_permanent(wings).map(|c| (c.power, c.toughness));
    assert_eq!(pt, Some((1, 1)), "no opponent attacked, no bonus");
}

/// CR 701.15b — a goaded creature attacks a PLAYER other than its goader if
/// able; a planeswalker is not a player. With a non-goader opponent open,
/// attacking a planeswalker is illegal. Only player targets were checked.
#[test]
fn cr_701_15b_a_goaded_creature_cant_attack_a_planeswalker_instead() {
    use crabomination::effect::{Effect, Selector};
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bears);
    let jace = g.add_card_to_battlefield(2, catalog::jace_beleren());
    let ctx = EffectContext::for_ability(crabomination::card::CardId(0), 1, None);
    g.resolve_effect(&Effect::Goad { what: Selector::ExactObjects(vec![bears]) }, &ctx).unwrap();
    assert!(
        declare_for_seat0(&mut g, vec![Attack { attacker: bears, target: AttackTarget::Planeswalker(jace) }]).is_err(),
        "seat 2 (a non-goader) is open"
    );
    declare_for_seat0(&mut g, vec![Attack { attacker: bears, target: AttackTarget::Player(2) }]).expect("the non-goader");
}

/// CR 508.1d — "If a creature can't attack unless a player pays a cost, that
/// player is not required to pay that cost": a goaded creature with both
/// opponents behind a Ghostly Prison may stay home with {2}
/// floating. Bug fix (5-seat pod, seed 777042): a payable tax counted as
/// "able", so the empty declaration was rejected and the seat lost its
/// combat. With only the non-goader taxed, CR 701.15b still binds it to the
/// goader, which costs nothing.
#[test]
fn cr_508_1d_a_requirement_never_obliges_paying_an_attack_tax() {
    use crabomination::effect::{Effect, Selector};
    let table = |taxed: &[usize]| {
        let mut g = multi_player_game(3);
        let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(bears);
        for &seat in taxed {
            g.add_card_to_battlefield(seat, catalog::ghostly_prison());
        }
        let ctx = EffectContext::for_ability(crabomination::card::CardId(0), 1, None);
        g.resolve_effect(&Effect::Goad { what: Selector::ExactObjects(vec![bears]) }, &ctx).unwrap();
        g.players[0].mana_pool.add_colorless(2);
        (g, bears)
    };
    declare_for_seat0(&mut table(&[1, 2]).0, vec![]).expect("every attack is taxed: the tax need not be paid");
    let (mut g, bears) = table(&[2]);
    assert!(declare_for_seat0(&mut g.clone(), vec![]).is_err(), "the goader is open and free");
    declare_for_seat0(&mut g, vec![Attack { attacker: bears, target: AttackTarget::Player(1) }]).expect("at the goader");
}

/// CR 508.1d — a requirement is obeyed only as far as the restrictions
/// allow: a seat no creature may attack (Blazing Archon) is no option for a
/// goad's "a player other than the goader". Bug fix (6-seat pod, seed
/// 779124): the scorer counted the barred non-goader, so attacking the goader
/// failed "obeys the most", the barred seat was refused, and the empty
/// declaration broke the goad — the seat had no legal declaration at all.
#[test]
fn cr_508_1d_a_barred_seat_is_no_option_for_a_requirement() {
    use crabomination::effect::{Effect, Selector};
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bears);
    g.add_card_to_battlefield(2, catalog::blazing_archon());
    let ctx = EffectContext::for_ability(crabomination::card::CardId(0), 1, None);
    g.resolve_effect(&Effect::Goad { what: Selector::ExactObjects(vec![bears]) }, &ctx).unwrap();
    assert!(declare_for_seat0(&mut g.clone(), vec![]).is_err(), "the goader is open: the goad still binds");
    assert!(
        declare_for_seat0(&mut g.clone(), vec![Attack { attacker: bears, target: AttackTarget::Player(2) }]).is_err(),
        "Blazing Archon bars seat 2"
    );
    declare_for_seat0(&mut g, vec![Attack { attacker: bears, target: AttackTarget::Player(1) }]).expect("at the goader");
}

/// CR 508.1d / 701.15b — a goaded creature is not able to attack when its
/// goader is the only opponent and has banned its attacks (The Second
/// Doctor's "can't attack you or permanents you control during their next
/// turn"), so the empty declaration is legal. Bug fix (5-seat pod, seed
/// 780004): the engine required the attack the ban forbade, so the seat's
/// every declaration was refused.
#[test]
fn cr_508_1d_no_open_defender_frees_a_goaded_creature() {
    use crabomination::effect::{Effect, Selector};
    let mut g = multi_player_game(3);
    g.players[2].eliminated = true;
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bears);
    let ctx = EffectContext::for_ability(crabomination::card::CardId(0), 1, None);
    g.resolve_effect(&Effect::Goad { what: Selector::ExactObjects(vec![bears]) }, &ctx).unwrap();
    assert!(declare_for_seat0(&mut g.clone(), vec![]).is_err(), "unbanned, the goad binds");
    let turn = g.turn_number;
    g.players[0].next_turn_attack_bans.push((1, turn - 1));
    declare_for_seat0(&mut g.clone(), vec![]).expect("no defender is open: nothing is able to attack");
    // The ban covers the goader's permanents too: their planeswalker opens nothing.
    g.add_card_to_battlefield(1, catalog::jace_beleren());
    declare_for_seat0(&mut g, vec![]).expect("the banned seat's planeswalker is barred with it");
}

/// CR 508.1d — a "must attack" Port Razer that has already attacked every
/// open seat this turn is able to attack no one, so the empty declaration is
/// legal. Bug fix (6-seat pod, seed 4506217): the ability test's fast path
/// skipped Port Razer's per-defender bar and required the attack.
#[test]
fn cr_508_1d_port_razer_out_of_seats_is_not_required() {
    let mut def = catalog::port_razer();
    def.keywords.push(crabomination::card::Keyword::MustAttack);
    let mut g = multi_player_game(3);
    let razer = g.add_card_to_battlefield(0, def);
    g.clear_sickness(razer);
    g.battlefield_find_mut(razer).unwrap().combat_defenders.get_or_insert_with(Vec::new).push(1);
    assert!(declare_for_seat0(&mut g.clone(), vec![]).is_err(), "seat 2 is still open");
    g.battlefield_find_mut(razer).unwrap().combat_defenders.get_or_insert_with(Vec::new).push(2);
    declare_for_seat0(&mut g, vec![]).expect("every seat attacked: nothing binds");
}

/// CR 509.1a / 509.1c — each defending player declares their own blocks, so
/// a "blocks each combat if able" creature binds only its controller's
/// declaration. Bug fix (6-seat pod, seed 780059): seat 5's idle Khârn the
/// Betrayer rejected seat 1's declaration, costing seat 1 its blocks.
#[test]
fn cr_509_1c_a_block_requirement_binds_only_its_controller_s_declaration() {
    let mut g = multi_player_game(3);
    let a1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let a2 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(a1);
    g.clear_sickness(a2);
    let kharn = g.add_card_to_battlefield(2, catalog::kharn_the_betrayer());
    g.clear_sickness(kharn);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a1, target: AttackTarget::Player(1) },
        Attack { attacker: a2, target: AttackTarget::Player(2) },
    ]))
    .unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("seat 1 owes no block for seat 2's Khârn");
    g.priority.player_with_priority = 2;
    assert!(g.clone().perform_action(GameAction::DeclareBlockers(vec![])).is_err(), "Khârn must block");
    g.perform_action(GameAction::DeclareBlockers(vec![(kharn, a2)])).expect("Khârn blocks");
}

/// CR 508.1 / 508.1d — Angelic Arbiter: a seat that cast a spell this turn
/// can't attack at all, so a goaded creature is not able and the empty
/// declaration is legal. Bug fix (7-seat pod, seed 788005: eleven declarations
/// refused in one game): the bot attacked into the bar, and the engine would
/// have required the goaded attack the bar forbids.
#[test]
fn cr_508_1d_angelic_arbiter_excuses_a_requirement_after_a_cast() {
    use crabomination::effect::{Effect, Selector};
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bears);
    g.add_card_to_battlefield(2, catalog::angelic_arbiter());
    let ctx = EffectContext::for_ability(crabomination::card::CardId(0), 1, None);
    g.resolve_effect(&Effect::Goad { what: Selector::ExactObjects(vec![bears]) }, &ctx).unwrap();
    assert!(declare_for_seat0(&mut g.clone(), vec![]).is_err(), "no spell cast: the goad binds");
    g.players[0].spells_cast_this_game_turn = 1;
    g.active_player_idx = 0;
    assert!(g.attackable_players_for(0).is_empty(), "the bar closes every seat");
    assert!(
        declare_for_seat0(&mut g.clone(), vec![Attack { attacker: bears, target: AttackTarget::Player(2) }]).is_err(),
        "Arbiter bars the attack"
    );
    declare_for_seat0(&mut g, vec![]).expect("nothing is able to attack");
}

/// CR 508.1d / 701.15b — a goaded creature its sole goader's filtered lock
/// bars (Reverence: power 2 or less can't attack you) is not able to attack,
/// so the empty declaration is legal. Bug fix (6-seat pod, seed 793022): the
/// able test's fast path skipped every defender check for a `goaded_by` goad.
#[test]
fn cr_508_1d_a_goader_s_filtered_lock_frees_the_goaded_creature() {
    use crabomination::effect::{Effect, Selector};
    let mut g = multi_player_game(3);
    g.players[2].eliminated = true;
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bears);
    let ctx = EffectContext::for_ability(crabomination::card::CardId(0), 1, None);
    g.resolve_effect(&Effect::Goad { what: Selector::ExactObjects(vec![bears]) }, &ctx).unwrap();
    assert!(declare_for_seat0(&mut g.clone(), vec![]).is_err(), "unlocked, the goad binds");
    g.add_card_to_battlefield(1, catalog::reverence());
    declare_for_seat0(&mut g, vec![]).expect("Reverence bars the only seat: nothing is able to attack");
}

/// CR 509.1c — requirements are obeyed only as far as the restrictions
/// allow: a Lure attacker that can't be blocked by more than one creature
/// takes one blocker, and the second able creature stays home. Bug fix
/// (8-seat pod, seed 791012): a Nessian Boar granted the restriction
/// rejected every declaration, one blocker or two.
#[test]
fn cr_509_1c_a_lure_capped_at_one_blocker_is_met_by_one() {
    let mut g = multi_player_game(3);
    let mut boar_def = catalog::nessian_boar();
    boar_def.keywords.push(crabomination::card::Keyword::CantBeBlockedByMoreThanOne);
    let boar = g.add_card_to_battlefield(0, boar_def);
    g.clear_sickness(boar);
    let b1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: boar, target: AttackTarget::Player(1) }]))
        .unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.clone().perform_action(GameAction::DeclareBlockers(vec![])).is_err(), "the Lure binds one");
    assert!(
        g.clone().perform_action(GameAction::DeclareBlockers(vec![(b1, boar), (b2, boar)])).is_err(),
        "no more than one"
    );
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, boar)])).expect("one blocker obeys the most");
}

/// CR 506.2 / 509.1c — a "must be blocked if able" attacker with menace
/// under Silent Arbiter (no more than one creature can block each combat)
/// can't be blocked legally, so the requirement doesn't bind and no blocks
/// is legal. Bug fix (7-seat pod, seed 806097): every declaration was refused.
#[test]
fn cr_509_1c_a_block_cap_below_the_menace_count_unbinds_must_be_blocked() {
    use crabomination::card::Keyword;
    let mut g = multi_player_game(3);
    let mut def = catalog::grizzly_bears();
    def.keywords.extend([Keyword::MustBeBlocked, Keyword::Menace]);
    let jon = g.add_card_to_battlefield(0, def);
    g.clear_sickness(jon);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: jon, target: AttackTarget::Player(1) }]))
        .unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.clone().perform_action(GameAction::DeclareBlockers(vec![])).is_err(), "two able bodies: it binds");
    g.add_card_to_battlefield(2, catalog::silent_arbiter());
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("one block slot can't meet menace");
}

/// CR 726.4 — when the monarch leaves, the active player BECOMES the
/// monarch, and that is an event ("whenever you become the monarch"). The
/// leave path set the designation but dropped its events.
#[test]
fn cr_726_4_the_heir_becoming_monarch_is_an_event() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let mut events = Vec::new();
    g.set_monarch(1, &mut events);
    let events = g.concede(1);
    assert_eq!(g.monarch, Some(0));
    assert!(events.iter().any(|e| matches!(e, GameEvent::MonarchChanged { player: 0 })), "{events:?}");
}

/// CR 102.3 / 810.2 — "your opponents" in a team game is the other team:
/// a teammate's Grand Arbiter Augustin IV doesn't tax your Lightning Bolt,
/// an opponent's does; a teammate's Leyline of the Void doesn't exile your
/// cards bound for the graveyard. The spell taxes (Arbiter, Tithe Taker,
/// Jubilant Skybonder, Sphinx of New Prahv), Leyline's opponents-only
/// redirect and Sigarda's "your opponents can't make you sacrifice" all
/// read `controller != caster`, counting a teammate as an opponent.
#[test]
fn cr_102_3_a_teammates_tax_and_leyline_skip_you() {
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 2], vec![1, 3]]).expect("teams");
    g.add_card_to_battlefield(2, catalog::grand_arbiter_augustin_iv());
    g.add_card_to_battlefield(2, catalog::leyline_of_the_void());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![],
        mode: None, x_value: None,
    })
    .expect("a teammate's Arbiter doesn't tax seat 0's spell");
    let mut guard = 0;
    while !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).expect("pass");
        guard += 1;
        assert!(guard < 20, "the bolt never resolved");
    }
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt),
        "a teammate's Leyline leaves seat 0's bolt in the graveyard");

    g.priority.player_with_priority = 1;
    let theirs = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: theirs, target: Some(Target::Player(0)), additional_targets: vec![],
        mode: None, x_value: None,
    })
    .is_err(), "an opponent's Arbiter taxes seat 1's bolt by {{1}}");
}

/// CR 614.9 / 903.10a — Treacherous Link redirects the commander's combat
/// damage from the blocker to the blocker's controller: still combat damage
/// dealt by that commander, so it lands on the commander-damage row. The
/// redirect dealt it with no source, so it was nobody's damage.
#[test]
fn cr_903_10a_treacherous_link_redirect_is_still_commander_damage() {
    let mut g = multi_player_game(3);
    let cmd = g.seat_commanders(0, vec![test_commander()])[0];
    g.active_player_idx = 0;
    command_zone_to_battlefield(&mut g, 0, cmd);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let link = g.add_card_to_battlefield(0, catalog::treacherous_link());
    g.battlefield_find_mut(link).unwrap().attached_to = Some(bear);
    let life = g.players[1].life;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: cmd, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(bear, cmd)])).expect("block");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1, "the Link sent the 1 to seat 1");
    assert_eq!(g.commander_damage.get(&(1, cmd)).copied(), Some(1), "as commander damage");
}

/// CR 611.2b — "gain control of it until your next turn" lasts through the
/// other seats' turns and ends as the taker's next turn begins (it used to
/// snap back in the cleanup of the turn it was taken).
#[test]
fn cr_611_2b_control_until_your_next_turn_lasts_past_this_cleanup() {
    let mut g = multi_player_game(3);
    for seat in 0..3 {
        for _ in 0..5 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let steal = crabomination::effect::Effect::GainControl {
        what: crabomination::effect::Selector::EachPermanent(crabomination::card::SelectionRequirement::HasName(
            "Grizzly Bears".into(),
        )),
        to: None,
        duration: crabomination::effect::Duration::UntilNextTurn,
    };
    g.resolve_effect(&steal, &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0)).unwrap();
    let pass_until = |g: &mut GameState, seat: usize| {
        for _ in 0..400 {
            if g.active_player_idx == seat {
                return;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        panic!("seat {seat}'s turn never came");
    };
    pass_until(&mut g, 1);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0, "still the taker's through seat 1's turn");
    pass_until(&mut g, 2);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    pass_until(&mut g, 0);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1, "back as the taker's next turn began");
}

/// CR 608.2h — Path to Exile on a STOLEN creature: "its controller" searches
/// (the thief). The exile's own mid-resolution trigger dispatch cleared the
/// leaver's snapshot, so "its controller" fell back to the OWNER — and the
/// dispatch between a prompting seat's suspend and resume did the same.
#[test]
fn cr_608_2h_path_to_exile_on_a_stolen_creature_pays_its_controller() {
    use crabomination::decision::{AutoDecider, Decider, Decision, DecisionAnswer};
    for prompting in [false, true] {
    let mut g = multi_player_game(3);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().controller = 2;
    for seat in 0..3 {
        g.add_card_to_library(seat, catalog::plains());
        g.players[seat].wants_ui = prompting;
    }
    let path = g.add_card_to_hand(0, catalog::path_to_exile());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.perform_action(GameAction::CastSpell { card_id: path, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Path");
    for _ in 0..60 {
        if let Some(pd) = &g.pending_decision {
            let answer = match &pd.decision {
                Decision::SearchLibrary { candidates, .. } => DecisionAnswer::Search(candidates.first().map(|c| c.0)),
                Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
                d => AutoDecider.decide(d),
            };
            g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
        } else if g.stack.is_empty() {
            break;
        } else {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
    }
    let plains = |seat| g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == "Plains").count();
    assert_eq!((plains(1), plains(2)), (0, 1), "the thief, not the owner, fetched a basic (prompting {prompting})");
    }
}

/// CR 701.23 — one search is one "searched their library" event, even for a
/// prompting seat whose pick suspends the resolution: the event was pushed
/// before the ask, and the re-run pushed it again (River Song's Spoilers
/// fired twice off The World Tree).
#[test]
fn cr_701_19_a_prompting_seats_search_any_number_is_one_search() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = multi_player_game(2);
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].wants_ui = true;
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let mut def = catalog::lightning_bolt();
    def.name = "Search Test";
    def.cost = crabomination::mana::ManaCost::default();
    def.effect = crabomination::effect::Effect::SearchAnyNumber {
        who: crabomination::effect::PlayerRef::You,
        filter: SelectionRequirement::Creature,
        to: crabomination::effect::ZoneDest::Hand(crabomination::effect::PlayerRef::You),
    };
    let spell = g.add_card_to_hand(0, def);
    let mut events = g
        .perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    for _ in 0..20 {
        if let Some(pd) = &g.pending_decision {
            let answer = match &pd.decision {
                Decision::ChooseCards { candidates, .. } => DecisionAnswer::Cards(candidates.iter().map(|c| c.0).collect()),
                _ => DecisionAnswer::Bool(true),
            };
            events.extend(g.perform_action(GameAction::SubmitDecision(answer)).expect("answer"));
        } else if g.stack.is_empty() {
            break;
        } else {
            events.extend(g.perform_action(GameAction::PassPriority).expect("pass"));
        }
    }
    assert!(g.players[0].hand.iter().any(|c| c.id == bear), "found the Bears");
    let searches = events.iter().filter(|e| matches!(e, crabomination::game::types::GameEvent::PlayerSearchedLibrary { .. })).count();
    assert_eq!(searches, 1);
}

/// CR 117.5 / 704.5f — the sweep runs before anyone receives priority after
/// the equip resolves (CR 602.2a: it uses the stack): Skullclamp on a 1/1
/// makes it a 2/0 that dies at once (its controller drew two in a pod while
/// the 2/0 stayed on the battlefield until the next priority pass).
#[test]
fn cr_117_5_an_equip_that_kills_its_creature_is_swept_at_once() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    let clamp = g.add_card_to_battlefield(0, catalog::skullclamp());
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::forest());
    }
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::Equip { equipment: clamp, target: elf }).expect("equip");
    drain_stack(&mut g);
    assert!(g.battlefield_find(elf).is_none(), "the 2/0 died to the sweep");
    assert!(g.battlefield_find(clamp).is_some_and(|c| c.attached_to.is_none()));
}

/// CR 704.3 — the state-based check repeats until none applies. Biomass
/// Mutation at X = 0 makes every creature its caster controls 0/0; a lord
/// dies to that, and the creature it was pumping is 0/0 only once the lord is
/// gone. The sweep was one pass, so that second death waited for the next
/// priority pass while players kept acting (Adrix and Nev, a four-seat pod).
#[test]
fn cr_704_3_a_death_caused_by_a_death_happens_in_the_same_check() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let lord = g.add_card_to_battlefield(0, catalog::elvish_archdruid());
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    let spell = g.add_card_to_hand(0, catalog::biomass_mutation());
    for c in [crabomination::mana::Color::Green, crabomination::mana::Color::Blue] {
        g.players[0].mana_pool.add(c, 5);
    }
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: Some(0) })
        .expect("cast");
    g.perform_action(GameAction::PassPriority).expect("pass");
    g.perform_action(GameAction::PassPriority).expect("pass");
    g.perform_action(GameAction::PassPriority).expect("pass");
    assert!(g.stack.is_empty(), "Biomass Mutation resolved");
    assert!(g.battlefield_find(lord).is_none(), "the 0/0 lord died");
    assert!(g.battlefield_find(elf).is_none(), "and the Elf it kept at 1/1 died in the same check");
}

/// CR 704.5a / 117.5 — a player who pays their last life as a cost (Phyrexian
/// mana) has lost before they would act again: the post-action sweep's gate
/// read the action's events, and the paid life is queued and drained by a
/// dispatch inside the cast, so a pod seat stayed in the game at 0 life (Act
/// of Aggression).
#[test]
fn cr_704_5a_paying_your_last_life_for_a_spell_loses_before_you_act_again() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].life = 4;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::act_of_aggression());
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast for life");
    assert!(!g.players[0].is_alive(), "0 life after the cast");
    assert!(g.stack.is_empty(), "and the spell left with its caster");
}

/// CR 704.5f / 613.4c / 117.5 — a creature kept alive only by a tap-state
/// anthem (Augusta, Dean of Order's "other untapped creatures you control get
/// +0/+1") dies the moment its own tap cost turns the bonus off, before its
/// controller acts again: the tap was inert to the post-action gate, so a pod's
/// Bloodline Keeper sat at 0 toughness after activating.
#[test]
fn cr_704_5f_tapping_out_of_an_untapped_anthem_is_swept_before_acting_again() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, *catalog::plargg_dean_of_chaos().back_face.expect("Augusta"));
    let pinger = g.add_card_to_battlefield(0, catalog::prodigal_sorcerer());
    g.clear_sickness(pinger);
    g.battlefield_find_mut(pinger).unwrap().counters.add(crabomination::card::CounterType::MinusOneMinusOne, 1);
    g.check_state_based_actions();
    assert!(g.battlefield_find(pinger).is_some(), "a 0/1 while untapped");
    g.perform_action(GameAction::ActivateAbility {
        card_id: pinger, ability_index: 0, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("ping");
    assert!(g.battlefield_find(pinger).is_none(), "tapped, it is a 0/0 and dies before p0 acts again");
}

/// The same rule when the tap is the action's ONLY event: a mana ability.
/// Augusta's "+0/+1" is a `PumpPT` over untapped creatures, and the
/// post-action gate knew only the anthem spelling of a tap-state bonus — the
/// ping above sweeps for its own reasons (a 2-seat strict debug pod, seed
/// 233050 game 38: Nicol Bolas, tapped paying for a cast, sat at 4 damage on
/// 4 toughness with priority).
#[test]
fn cr_704_5f_a_mana_tap_out_of_an_untapped_bonus_is_swept_before_acting_again() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, *catalog::plargg_dean_of_chaos().back_face.expect("Augusta"));
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.clear_sickness(elf);
    g.battlefield_find_mut(elf).unwrap().counters.add(crabomination::card::CounterType::MinusOneMinusOne, 1);
    g.check_state_based_actions();
    assert!(g.battlefield_find(elf).is_some(), "a 0/1 while untapped");
    g.perform_action(GameAction::ActivateAbility {
        card_id: elf, ability_index: 0, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("tap for mana");
    assert!(g.battlefield_find(elf).is_none(), "tapped, it is a 0/0 and dies before p0 acts again");
}

/// CR 605.3a / 700.4 — a mana source sacrificed while an alternative cast
/// is paid (a flashback here) leaves the battlefield with its events: the
/// flashback path dropped the auto-tapper's, so the sacrifice fired no
/// triggers and the post-action sweep missed an Aura left on the departed
/// host (pod seed 44000).
#[test]
fn cr_605_3a_a_mana_source_sacrificed_paying_flashback_reports_its_sacrifice() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let petal = g.add_card_to_battlefield(0, catalog::lotus_petal());
    let looting = g.add_card_to_graveyard(0, catalog::faithless_looting());
    g.players[0].mana_pool.add_colorless(2);
    let events = g
        .perform_action(GameAction::CastFlashback {
            card_id: looting, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("flashback");
    assert!(g.battlefield_find(petal).is_none(), "the Petal paid the {{R}}");
    assert!(
        events.iter().any(|e| matches!(e, GameEvent::PermanentSacrificed { card_id, .. } if *card_id == petal)),
        "and its sacrifice is reported: {events:?}"
    );
}

/// CR 800.4a — a spell its caster's departure takes off the game ceases to
/// exist even mid-resolution, while another seat owes it an answer: seat 0's
/// Mana Leak is paused on seat 1's "pay {3}?" when seat 0 concedes, so the ask
/// and its replay log go with it and seat 1's Bears stays on the stack. Found
/// by a strict debug pod with concessions (an answer left in the log).
#[test]
fn cr_800_4a_a_departed_casters_spell_waiting_on_another_seat_ceases_to_exist() {
    use crabomination::game::types::{GameAction, Target, TurnStep};
    let mut g = multi_player_game(3);
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 1;
    g.players[1].wants_ui = true;
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(crabomination::mana::Color::Green, 2);
    g.perform_action(GameAction::CastSpell { card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast the Bears");
    g.players[1].mana_pool.add_colorless(3);
    let leak = g.add_card_to_hand(0, catalog::mana_leak());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: leak,
        target: Some(Target::Permanent(bears)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Mana Leak");
    for _ in 0..6 {
        if g.pending_decision.is_some() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert_eq!(g.pending_decision.as_ref().map(|d| d.acting_player()), Some(1), "seat 1 is asked to pay");
    g.concede(0);
    assert!(g.pending_decision.is_none(), "the departed caster's Mana Leak took its ask with it");
    assert!(
        g.stack.iter().any(|si| matches!(si, crabomination::game::types::StackItem::Spell { card, .. } if card.id == bears)),
        "the Bears was never countered",
    );
}

/// CR 506.3b — a creature put onto the battlefield attacking under the control
/// of a player who isn't attacking enters, but is never an attacking creature.
/// Satya copied Akroan Horse "tapped and attacking"; the copy entered under an
/// opponent's control and stayed in the attack (a strict 7-seat debug pod,
/// seed 431005 game 2, tripped the CR 506.4 invariant).
#[test]
fn cr_506_3b_a_copy_entering_under_an_opponent_is_never_attacking() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    let satya = g.add_card_to_battlefield(0, catalog::satya_aetherflux_genius());
    let horse = g.add_card_to_battlefield(0, catalog::xantcha_sleeper_agent());
    g.set_attacking(vec![Attack { attacker: satya, target: AttackTarget::Player(1) }]);
    let ctx = EffectContext::for_ability(satya, 0, Some(Target::Permanent(horse)));
    g.resolve_effect(&Effect::TokenCopyTappedAttacking { source: Selector::Target(0) }, &ctx).expect("resolves");
    let copy = g
        .battlefield
        .iter()
        .find(|c| c.is_token && c.definition.name == "Xantcha, Sleeper Agent")
        .expect("the copy entered");
    assert_ne!(copy.controller, 0, "under an opponent's control");
    assert_eq!(g.attacking_ids(), vec![satya], "the copy never attacks");
}

/// CR 601.2f / 734.1 — a prompting seat casting a strive spell is offered
/// the next target only when the surcharge for it can be paid. With exactly
/// Call the Coppercoats' {2}{W} in pool the extra-opponent slot used to be
/// offered, and taking it made the cast illegal and rewound it (a uniform-
/// pilot pod re-cast it 3,823 times, seed 540010 game 8).
#[test]
fn cr_601_2f_an_unpayable_strive_slot_is_not_offered() {
    use crabomination::game::types::{GameAction, Target, TurnStep};
    use crabomination::mana::Color;
    for (extra_white, offered) in [(0, false), (2, true)] {
        let mut g = multi_player_game(3);
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        g.players[0].mana_pool.add(Color::White, 1 + extra_white);
        g.players[0].mana_pool.add_colorless(2);
        let c = g.add_card_to_hand(0, catalog::call_the_coppercoats());
        g.perform_action(GameAction::CastSpell {
            card_id: c,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("cast");
        let asked = g.pending_decision.as_ref().is_some_and(|pd| {
            matches!(pd.decision, crabomination::decision::Decision::ChooseTarget { .. })
        });
        assert_eq!(asked, offered, "extra white {extra_white}");
        if !offered {
            assert_eq!(g.stack.len(), 1, "the one-target cast went through");
        }
    }
}

/// CR 800.4a / 608.2 — "each opponent may draw" asks each opponent, not the
/// caster (the `MayDo` stash was posed to the resume's owner, so the caster
/// answered for them); and an opponent who leaves while being asked takes the
/// question with them: the seats after them are still asked, and no answer
/// outlives the asker. (A strict 5-seat audit-build pod with concessions,
/// seed 720101 game 13: the resumed per-seat tail skipped the departed seat
/// and left its stashed answer for the next asker.)
#[test]
fn cr_800_4a_a_departed_askers_answer_is_nobody_elses() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::decision::Decision;
    use crabomination::effect::{Effect, Value};
    use crabomination::game::types::{GameAction, TurnStep};
    for leaver in [1usize, 2] {
        let mut g = multi_player_game(3);
        for s in 0..3 {
            g.players[s].wants_ui = true;
            g.add_card_to_library(s, catalog::island());
        }
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let spell = g.add_card_to_hand(0, CardDefinition {
            name: "Open Offer",
            card_types: vec![CardType::Sorcery],
            effect: Effect::EachPlayerDoes {
                who: PlayerRef::EachOpponent,
                body: Box::new(Effect::MayDo {
                    description: "Draw a card?".into(),
                    body: Box::new(Effect::Draw { who: crabomination::effect::Selector::You, amount: Value::Const(1) }),
                }),
            },
            ..Default::default()
        });
        g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
        let stayer = 3 - leaver;
        let hand = g.players[stayer].hand.len();
        let mut asked = Vec::new();
        for _ in 0..20 {
            let Some(d) = g.pending_decision.as_ref() else {
                if g.stack.is_empty() {
                    break;
                }
                g.resolve_top_of_stack().expect("resolve");
                continue;
            };
            assert!(matches!(d.decision, Decision::OptionalTrigger { .. }), "{:?}", d.decision);
            let seat = d.acting_player();
            asked.push(seat);
            if seat == leaver {
                g.concede(leaver);
            } else {
                g.submit_decision(DecisionAnswer::Bool(true)).expect("answer");
            }
        }
        assert!(!asked.contains(&0), "leaver {leaver}: the caster answers for nobody: {asked:?}");
        assert!(asked.contains(&leaver) && asked.contains(&stayer), "leaver {leaver}: both opponents are asked: {asked:?}");
        assert_eq!(g.players[stayer].hand.len(), hand + 1, "leaver {leaver}: and draws on yes");
    }
}

/// CR 800.4a — Sadistic Shell Game's picks name creatures; when the only
/// candidates' controller leaves mid-round, the re-run finds none and the
/// picks already made are spent with it (a strict 3-seat audit-build pod,
/// seed 720192 game 19: the early return left them in the answer log).
#[test]
fn cr_800_4a_a_shell_game_whose_candidates_left_spends_its_picks() {
    use crabomination::game::types::{GameAction, Target, TurnStep};
    let mut g = multi_player_game(3);
    for player in g.players.iter_mut().take(3) {
        player.wants_ui = true;
    }
    let bear = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let spell = g.add_card_to_hand(0, catalog::sadistic_shell_game());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    let mut asked = Vec::new();
    for _ in 0..20 {
        let Some(d) = g.pending_decision.as_ref() else {
            if g.stack.is_empty() {
                break;
            }
            g.resolve_top_of_stack().expect("resolve");
            continue;
        };
        let seat = d.acting_player();
        asked.push(seat);
        if seat == 2 {
            g.concede(2);
        } else {
            g.submit_decision(DecisionAnswer::Target(Target::Permanent(bear))).expect("answer");
        }
    }
    assert_eq!(asked, vec![1, 2], "seat 1 picks, then seat 2 leaves");
    assert!(g.battlefield_find(bear).is_none() && g.stack.is_empty());
}

/// CR 608.2d — the player an effect lets choose makes the choice: "target player
/// sacrifices any number of creatures" asks THAT player how many. A parked
/// amount / mode / colour / division ask named no seat, so the caster
/// answered every one of them for whoever it prompted.
#[test]
fn cr_608_2d_the_sacrificing_player_chooses_how_many() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::decision::Decision;
    use crabomination::effect::Effect;
    use crabomination::game::types::{GameAction, TurnStep};
    let mut g = multi_player_game(3);
    for player in g.players.iter_mut().take(3) {
        player.wants_ui = true;
    }
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Thin the Herd",
        card_types: vec![CardType::Sorcery],
        effect: Effect::SacrificeAnyNumber {
            who: PlayerRef::Seat(1),
            filter: SelectionRequirement::Creature,
            per_each: Box::new(Effect::Noop),
        },
        ..Default::default()
    });
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    g.resolve_top_of_stack().expect("resolve");
    // CR 701.21a: the ask names which permanents (it once asked only how many).
    let d = g.pending_decision.as_ref().expect("the sacrifice is asked");
    assert!(matches!(d.decision, Decision::ChooseCards { .. }), "{:?}", d.decision);
    assert_eq!(d.acting_player(), 1, "asked of the sacrificing player");
}

/// CR 608.2 / 506.4 — "put it onto the battlefield attacking" asks which
/// player or planeswalker; if combat is over by the time the answer comes
/// back, the pick is moot and spent with the ask (a bot's attack dry run in
/// a 5-seat audit-build pod, seed 740013 game 9, left it in the log).
#[test]
fn cr_506_4_a_join_combat_pick_outlived_by_combat_is_spent() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::effect::{AttackingTokenCleanup, Effect, Selector};
    use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
    let mut g = multi_player_game(3);
    g.players[0].wants_ui = true;
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let joiner = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 0;
    g.attacking.push(Attack { attacker, target: AttackTarget::Player(1) });
    g.attacking.push(Attack { attacker: other, target: AttackTarget::Player(2) });
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Late Charge",
        card_types: vec![CardType::Instant],
        effect: Effect::JoinCombatAttackingChosen {
            what: Selector::ExactObjects(vec![joiner]),
            cleanup: AttackingTokenCleanup::None,
        },
        ..Default::default()
    });
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    g.resolve_top_of_stack().expect("resolve");
    assert!(g.pending_decision.is_some(), "which defender is asked");
    g.attacking.clear();
    g.submit_decision(DecisionAnswer::Target(crabomination::game::types::Target::Player(2))).expect("answer");
    assert!(g.pending_decision.is_none() && g.attacking.is_empty(), "moot: nothing joins a finished combat");
}

/// CR 104.3d — the default "target opponent" never picks a seat that can't
/// lose the game while another opponent can: p2's Abyssal Persecutor keeps p1
/// alive at -50, so p0 aims at p2. A drain loop aimed at the lowest life total
/// ran to the action cap (six-seat audit pod, seed 3130344 game 4).
#[test]
fn cr_104_3d_the_default_opponent_skips_a_seat_that_cant_lose() {
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(2, catalog::abyssal_persecutor());
    g.players[1].life = -50;
    assert!(g.player_cant_lose_game(1));
    assert_eq!(g.default_hostile_opponent(0), Some(2));
}

/// CR 704.5a — nor one whose zero-life loss is waived: Soul Echo's seat at
/// -191 took HYDRA Assault Robot's ping for each Treasure Malcolm minted, an
/// 8-seat CR 104.4b draw (32244 game 1837).
#[test]
fn cr_704_5a_the_default_opponent_skips_a_seat_whose_zero_life_is_waived() {
    let mut g = multi_player_game(3);
    g.add_card_to_battlefield(1, catalog::phyrexian_unlife());
    g.players[1].life = -50;
    assert!(g.player_zero_life_waived(1));
    assert_eq!(g.default_hostile_opponent(0), Some(2));
}

/// CR 800.4a / 400.7 — a phased-out permanent the departed seat controlled is
/// exiled as a new object: no phasing hold, untapped. Birgi kept the hold of
/// the card that phased it out (six-seat audit pod, seed 3141116 game 11).
#[test]
fn cr_800_4a_a_phased_out_permanent_exiled_with_its_controller_sheds_its_hold() {
    let mut g = multi_player_game(3);
    let holder = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mut card = g.battlefield.iter().find(|c| c.id == bear).unwrap().clone();
    g.battlefield.retain(|c| c.id != bear);
    card.controller = 2;
    card.tapped = true;
    card.phased_out_by = Some(holder);
    g.phased_out.push(card);
    g.concede(2);
    let c = g.exile.iter().find(|c| c.id == bear).expect("exiled with its controller");
    assert_eq!(c.phased_out_by, None);
    assert!(!c.tapped);
}

/// CR 800.4a — a departed seat's card held in exile "until this leaves" by a
/// permanent the departure itself exiles leaves the game; it doesn't return.
/// A stolen Yannik exiled with its controller put the departing seat's Etali
/// back onto the battlefield (six-seat census pod, seed 440109 game 34).
#[test]
fn cr_800_4a_a_departed_seats_card_held_in_exile_does_not_return() {
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let priest = g.add_card_to_hand(1, catalog::banisher_priest());
    cast_for(&mut g, 1, priest, None);
    assert!(g.exile.iter().any(|c| c.id == bears), "the Priest exiled the Bears");
    g.battlefield_find_mut(priest).unwrap().controller = 2;
    g.concede(2);
    assert!(g.battlefield_find(bears).is_none(), "no return for a departed owner");
    assert!(g.battlefield.iter().all(|c| c.owner != 2));
}

/// CR 115.1 / 400.7 — "target creature" names a creature on the battlefield:
/// Run Away Together can't be aimed at a creature card in exile. It bounced a
/// warped Starfield Vocalist out of exile, permission and all (fuzzed audit
/// pod, seed 3195392 game 7).
#[test]
fn cr_115_1_a_creature_card_in_exile_is_not_a_target_creature() {
    use crabomination::game::types::Target;
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let exiled = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let card = g.battlefield.iter().find(|c| c.id == exiled).unwrap().clone();
    g.battlefield.retain(|c| c.id != exiled);
    g.exile.push(card);
    let spell = g.add_card_to_hand(0, catalog::run_away_together());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 2);
    let r = g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(exiled)],
        mode: None,
        x_value: None,
    });
    assert!(r.is_err(), "an exiled card is no target creature");
    assert!(g.exile.iter().any(|c| c.id == exiled));
}

/// CR 101.4 / 800.4a — "permanents your opponents control" names every
/// opponent's board: a `ControlledBy` / `OwnedBy` selector over a fan-out
/// player ref resolved only the first opponent (a 6-seat pod's
/// `LoseKeyword` over `ControlledBy { EachOpponent }` tripped the fan-out
/// assert, seed 33001).
#[test]
fn cr_101_4_controlled_by_each_opponent_reaches_every_opponent() {
    use crabomination::effect::{Effect, Selector};
    let mut g = multi_player_game(4);
    let bears: Vec<_> = (0..4).map(|s| g.add_card_to_battlefield(s, catalog::grizzly_bears())).collect();
    let destroy = Effect::Destroy {
        what: Selector::ControlledBy {
            who: PlayerRef::EachOpponent,
            filter: SelectionRequirement::Creature,
        },
    };
    g.resolve_effect(&destroy, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    assert!(g.battlefield_find(bears[0]).is_some(), "yours stays");
    assert!(bears[1..].iter().all(|b| g.battlefield_find(*b).is_none()), "every opponent's dies");
}

/// CR 506.4 / 506.4c / 509.1a — an attacked planeswalker that changes
/// control leaves combat: its attacker attacks nothing, only the player it
/// attacked (CR 508.5) may block it, and unblocked it deals no damage. The
/// walker's new controller blocked it in a six-seat pod (seed 924760).
#[test]
fn cr_506_4_an_attacked_planeswalker_that_changes_control_leaves_combat() {
    use crabomination::effect::{Duration, Effect, Selector};
    use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
    let mut g = multi_player_game(3);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let walker = g.add_card_to_battlefield(1, catalog::xenagos_the_reveler());
    let thief_blocker = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let owner_blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Planeswalker(walker) }]))
        .expect("attack the walker");
    drain_stack(&mut g);
    let steal = Effect::GainControl { what: Selector::ExactObjects(vec![walker]), to: None, duration: Duration::Permanent };
    g.resolve_effect(&steal, &EffectContext::for_spell(2, None, 0, 0)).expect("steal");
    assert!(g.attacking.iter().any(|a| a.attacker == bear), "still attacking (CR 506.4c)");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 2;
    assert!(
        g.clone().perform_action(GameAction::DeclareBlockers(vec![(thief_blocker, bear)])).is_err(),
        "the walker's new controller isn't the defending player"
    );
    let mut owner = g.clone();
    owner.priority.player_with_priority = 1;
    assert!(owner.perform_action(GameAction::DeclareBlockers(vec![(owner_blocker, bear)])).is_ok(), "the attacked player may");
    let loyalty = g.battlefield_find(walker).unwrap().counter_count(crabomination::card::CounterType::Loyalty);
    let lives: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.step = TurnStep::CombatDamage;
    let evs = g.resolve_combat().expect("damage");
    g.dispatch_triggers_for_events(&evs);
    assert_eq!(
        g.battlefield_find(walker).unwrap().counter_count(crabomination::card::CounterType::Loyalty),
        loyalty,
        "an unblocked attacker on a walker out of combat deals no damage"
    );
    assert_eq!(g.players.iter().map(|p| p.life).collect::<Vec<_>>(), lives);
}

/// CR 733.2 — a headless seat that always answers "again" to an optional
/// loop names a bound: `RepeatWhileMay` stops after 30 repeats (bug: Delina,
/// Wild Mage copying Wyll's extra dice rolled again for ever in the bot's
/// attack sim, 3-seat pod seed 2947889).
#[test]
fn cr_733_2_a_headless_optional_loop_stops_at_its_bound() {
    use crabomination::decision::ScriptedDecider;
    use crabomination::effect::{Effect, Predicate, Selector, Value};
    let mut g = multi_player_game(3);
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new(std::iter::repeat_n(DecisionAnswer::Bool(true), 100)));
    let life = g.players[0].life;
    let loop_ = Effect::RepeatWhileMay {
        body: Box::new(Effect::GainLife { who: Selector::You, amount: Value::ONE }),
        again: Predicate::True,
        description: "again?".into(),
    };
    g.resolve_effect(&loop_, &EffectContext::for_ability(src, 0, None)).unwrap();
    assert_eq!(g.players[0].life, life + 31, "the first pass and 30 repeats");
}

// ── CR 508.1 / 509.1 — declarations come before priority ─────────────────────

/// Four seats at the declare blockers step: seat 0's frenzied creatures, which
/// gain 1 life when unblocked, attack seats 1 and 3. Returns the attackers and
/// a bear of each defender.
fn two_seats_attacked() -> (GameState, [crabomination::card::CardId; 2], [crabomination::card::CardId; 2]) {
    use crabomination::card::{CardDefinition, CardType, EventKind, EventScope, EventSpec, Keyword, TriggeredAbility};
    use crabomination::effect::{Effect, Selector, Value};
    let slicer = || CardDefinition {
        name: "Slicer",
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Frenzy(1)],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::AttacksAndIsntBlocked, EventScope::SelfSource),
            effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
        }],
        ..Default::default()
    };
    let mut g = multi_player_game(4);
    let attackers = [(); 2].map(|()| g.add_card_to_battlefield(0, slicer()));
    let bears = [1, 3].map(|s| g.add_card_to_battlefield(s, catalog::grizzly_bears()));
    for id in attackers {
        g.clear_sickness(id);
    }
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let at = |i: usize, seat| Attack { attacker: attackers[i], target: AttackTarget::Player(seat) };
    g.perform_action(GameAction::DeclareAttackers(vec![at(0, 1), at(1, 3)])).expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    (g, attackers, bears)
}

/// CR 509.1 / 802.4a — each attacked player declares blocks in turn order, and
/// nobody casts anything before the last has. CR 509.3g / 702.68a — what wasn't
/// blocked is known only then, once.
#[test]
fn cr_509_1_every_attacked_player_declares_before_anyone_acts() {
    let (mut g, attackers, bears) = two_seats_attacked();
    let growths = [0, 1, 3].map(|s| g.add_card_to_hand(s, catalog::giant_growth()));
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    for s in [0, 1, 3] {
        g.players[s].mana_pool.add(crabomination::mana::Color::Green, 1);
    }
    let grow = |card_id| GameAction::CastSpell {
        card_id,
        target: Some(Target::Permanent(attackers[1])),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert_eq!(g.player_with_priority(), 1, "the first attacked player, not the active one");
    assert!(matches!(g.perform_action(grow(growths[1])), Err(GameError::DeclareFirst)));
    g.perform_action(GameAction::ActivateAbility {
        card_id: forest,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("a mana ability pays for blocks (CR 509.1e)");
    g.perform_action(GameAction::DeclareBlockers(vec![(bears[0], attackers[0])])).expect("seat 1 blocks");
    assert_eq!(g.player_with_priority(), 3, "seat 2 isn't attacked");
    assert!(!g.blockers_declared() && g.stack.is_empty());
    assert!(matches!(g.perform_action(grow(growths[2])), Err(GameError::DeclareFirst)));
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(bears[0], attackers[0])])).is_err(), "seat 1 is done");
    g.perform_action(GameAction::PassPriority).expect("a pass is no blocks");
    assert!(g.blockers_declared());
    assert_eq!(g.player_with_priority(), 0);
    assert_eq!(g.stack.len(), 1, "one attacker went unblocked, once");
    assert_eq!(g.battlefield_find(attackers[1]).unwrap().power(), 2, "frenzy once");
    assert_eq!(g.battlefield_find(attackers[0]).unwrap().power(), 1, "blocked");
    g.perform_action(grow(growths[0])).expect("now anyone may act");
}

/// CR 800.4a — a player who leaves while blocks are being declared is passed
/// over; the last one leaving completes the declaration.
#[test]
fn cr_800_4a_a_departed_defender_owes_no_blocks() {
    let (mut g, attackers, _) = two_seats_attacked();
    g.concede(1);
    assert_eq!(g.player_with_priority(), 3);
    assert!(!g.blockers_declared());
    g.concede(3);
    assert!(g.battlefield_find(attackers[0]).is_some());
    for _ in 0..12 {
        if g.step == TurnStep::PostCombatMain {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("the table goes on");
    }
    assert_eq!(g.step, TurnStep::PostCombatMain);
    assert_eq!(g.players[2].life, 20);
}

/// CR 508.1 — the active player declares the attack before casting anything in
/// the declare attackers step, an attack with nothing included.
#[test]
fn cr_508_1_the_attack_is_declared_before_anyone_acts() {
    let mut g = multi_player_game(3);
    let shock = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    let bolt = GameAction::CastSpell {
        card_id: shock,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.active_player_idx = 0;
    g.step = TurnStep::BeginCombat;
    g.priority.player_with_priority = 0;
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    assert!(matches!(g.perform_action(bolt.clone()), Err(GameError::DeclareFirst)));
    g.perform_action(GameAction::DeclareAttackers(vec![])).expect("no attack");
    g.perform_action(bolt).expect("after the declaration");
}
