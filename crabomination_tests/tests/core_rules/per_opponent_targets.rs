//! CR 601.2c — "for each opponent, [verb] up to one target X that player
//! controls". `Effect::ForEachOpponentTarget` is the constraint that says it:
//! at most one target per controller, at most one per opponent. Two-player
//! coverage of the cards themselves lives with their sets; these are the
//! assertions only a pod can make.

use crabomination::catalog;
use crabomination::game::*;

/// CR 601.2c — at three seats Sylvan Primordial destroys one noncreature
/// permanent from **each** opponent. Seat 1 gets two candidates and seat 2
/// one, so a picker that only avoided duplicate *objects* would take both of
/// seat 1's and leave seat 2 untouched.
#[test]
fn cr_601_2c_one_target_per_opponent_not_two_from_one() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = multi_player_game(3);
    let a1 = g.add_card_to_battlefield(1, catalog::razortip_whip());
    let a2 = g.add_card_to_battlefield(1, catalog::mind_stone());
    let b1 = g.add_card_to_battlefield(2, catalog::guardian_idol());
    let f1 = g.add_card_to_library(0, catalog::forest());
    let f2 = g.add_card_to_library(0, catalog::forest());
    let prim = g.add_card_to_battlefield(0, catalog::sylvan_primordial());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Search(Some(f1)),
        DecisionAnswer::Search(Some(f2)),
    ]));
    g.fire_self_etb_triggers(prim, 0);
    drain_stack(&mut g);

    let gone = |g: &GameState, id| g.battlefield_find(id).is_none();
    assert!(gone(&g, b1), "seat 2's only artifact is destroyed");
    assert_eq!(
        [a1, a2].iter().filter(|id| gone(&g, **id)).count(),
        1,
        "exactly one of seat 1's two — never both",
    );
}

/// An opponent with nothing to target costs the others nothing: the clause is
/// per opponent, and an iteration with no legal target simply does nothing.
#[test]
fn cr_601_2c_an_empty_opponent_does_not_consume_another_opponents_target() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = multi_player_game(3);
    let a1 = g.add_card_to_battlefield(1, catalog::razortip_whip());
    let a2 = g.add_card_to_battlefield(1, catalog::mind_stone());
    // Seat 2 controls nothing.
    let f1 = g.add_card_to_library(0, catalog::forest());
    let prim = g.add_card_to_battlefield(0, catalog::sylvan_primordial());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(f1))]));
    g.fire_self_etb_triggers(prim, 0);
    drain_stack(&mut g);
    assert_eq!(
        [a1, a2].iter().filter(|id| g.battlefield_find(**id).is_none()).count(),
        1,
        "one of seat 1's, and still only one",
    );
}

/// Two seats is one opponent, so the wrapper must leave a duel exactly where
/// it was — this is the same assertion the per-card tests make, at the level
/// of the primitive.
#[test]
fn cr_601_2c_a_duel_still_takes_exactly_one() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let a1 = g.add_card_to_battlefield(1, catalog::razortip_whip());
    let a2 = g.add_card_to_battlefield(1, catalog::mind_stone());
    let f1 = g.add_card_to_library(0, catalog::forest());
    let prim = g.add_card_to_battlefield(0, catalog::sylvan_primordial());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(f1))]));
    g.fire_self_etb_triggers(prim, 0);
    drain_stack(&mut g);
    assert_eq!(
        [a1, a2].iter().filter(|id| g.battlefield_find(**id).is_none()).count(),
        1,
    );
}

/// Grasp of Fate — the same clause on a permanent's ETB, at four seats: one
/// nonland permanent exiled per opponent, and each from a different one.
#[test]
fn cr_601_2c_grasp_of_fate_exiles_one_per_opponent() {
    let mut g = multi_player_game(4);
    let victims: Vec<_> = (1..4)
        .map(|seat| g.add_card_to_battlefield(seat, catalog::grizzly_bears()))
        .collect();
    // A second candidate on seat 1, so doubling up is possible if unguarded.
    let spare = g.add_card_to_battlefield(1, catalog::mind_stone());
    let grasp = g.add_card_to_battlefield(0, catalog::grasp_of_fate());
    g.fire_self_etb_triggers(grasp, 0);
    drain_stack(&mut g);

    let exiled = |g: &GameState, id| g.battlefield_find(id).is_none();
    assert_eq!(
        victims.iter().filter(|id| exiled(&g, **id)).count()
            + usize::from(exiled(&g, spare)),
        3,
        "three opponents, three permanents",
    );
    for seat in 1..4 {
        assert_eq!(
            g.battlefield.iter().filter(|c| c.controller == seat).count(),
            if seat == 1 { 1 } else { 0 },
            "seat {seat} kept exactly what the one-per-opponent rule leaves it",
        );
    }
}

/// CR 601.2c on the family's one *spell*: a submitted target list that names
/// two permanents the same opponent controls is rejected as the cast is
/// announced, the same place CR 115.3's distinct-*object* rule is checked.
#[test]
fn cr_601_2c_a_cast_cannot_name_one_opponent_twice() {
    let mut g = multi_player_game(3);
    let a1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let a2 = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let b1 = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::tempted_by_the_oriq());
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 3);
    g.players[0].mana_pool.add_colorless(1);

    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(Target::Permanent(a1)),
            additional_targets: vec![Target::Permanent(a2)],
            mode: None,
            x_value: None,
        })
        .is_err(),
        "two targets one opponent controls is not one per opponent",
    );
    // The legal pair — one from each opponent — is accepted.
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(a1)),
        additional_targets: vec![Target::Permanent(b1)],
        mode: None,
        x_value: None,
    })
    .expect("one target per opponent");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(a1).expect("stolen").controller, 0);
    assert_eq!(g.battlefield_find(b1).expect("stolen").controller, 0);
    assert_eq!(g.battlefield_find(a2).expect("untouched").controller, 1);
}

/// CR 601.2c — "two target creatures" needs two: Windborne Charge with one
/// creature named is not a legal cast (Hex's six, Aether Gale's six, the same).
#[test]
fn cr_601_2c_a_fixed_target_count_is_a_minimum() {
    use crabomination::game::types::{GameAction, Target, TurnStep};
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let charge = g.add_card_to_hand(0, catalog::windborne_charge());
    let cast = |g: &mut GameState, targets: Vec<Target>| {
        g.players[0].mana_pool.add(crabomination::mana::Color::White, 4);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: charge,
            target: targets.first().cloned(),
            additional_targets: targets.into_iter().skip(1).collect(),
            mode: None,
            x_value: None,
        })
    };
    assert!(cast(&mut g, vec![Target::Permanent(a)]).is_err(), "one target is not two");
    assert!(g.players[0].hand.iter().any(|c| c.id == charge), "the card stays in hand");
    cast(&mut g, vec![Target::Permanent(a), Target::Permanent(b)]).expect("two targets");
}

/// CR 601.2c — every required slot of a multi-slot spell is filled, not only
/// an "N target" instance's: Prey Upon names its second creature or isn't
/// cast, while Dissection Practice's two "up to one" creatures may be left out.
#[test]
fn cr_601_2c_every_required_slot_is_filled_and_up_to_slots_may_not_be() {
    use crabomination::game::types::{GameAction, Target, TurnStep};
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let prey = g.add_card_to_hand(0, catalog::prey_upon());
    let practice = g.add_card_to_hand(0, catalog::dissection_practice());
    let cast = |g: &mut GameState, card, color, targets: Vec<Target>| {
        g.players[0].mana_pool.add(color, 1);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: card,
            target: targets.first().cloned(),
            additional_targets: targets.into_iter().skip(1).collect(),
            mode: None,
            x_value: None,
        })
    };
    use crabomination::mana::Color::{Black, Green};
    assert!(cast(&mut g, prey, Green, vec![Target::Permanent(mine)]).is_err(), "Prey Upon's second creature is required");
    assert!(g.players[0].hand.iter().any(|c| c.id == prey), "the card stays in hand");
    cast(&mut g, prey, Green, vec![Target::Permanent(mine), Target::Permanent(theirs)]).expect("both creatures");
    drain_stack(&mut g);
    let life = g.players[1].life;
    cast(&mut g, practice, Black, vec![Target::Player(1)]).expect("the creature slots are up to one");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1);
}

/// CR 115.3 — "each of up to three targets" is one instance of the word
/// "target", so no player is named twice, under Shower of Coals' threshold
/// `If` too: naming the opponent three times dealt 6 where 2 is printed.
#[test]
fn cr_115_3_one_up_to_n_instance_names_each_target_once_under_a_condition() {
    use crabomination::game::types::{GameAction, Target, TurnStep};
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let shower = g.add_card_to_hand(0, catalog::shower_of_coals());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let cast = |g: &mut GameState, targets: Vec<Target>| {
        g.players[0].mana_pool.add(crabomination::mana::Color::Red, 5);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: shower,
            target: targets.first().cloned(),
            additional_targets: targets.into_iter().skip(1).collect(),
            mode: None,
            x_value: None,
        })
    };
    let three = vec![Target::Player(1); 3];
    assert!(cast(&mut g, three).is_err(), "one opponent named three times");
    let life = g.players[1].life;
    cast(&mut g, vec![Target::Player(1), Target::Permanent(bear)]).expect("two different targets");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 2);
    assert!(g.battlefield_find(bear).is_none());
}

/// CR 115.3 — "any number of target opponents" names each player at most
/// once, even with an untargeted rider after it (Wheel and Deal's "Draw a
/// card." — a `Seq` the distinct-target check didn't look inside): the slot
/// walker named seat 1 in all eight slots; now no player twice, and a cast
/// naming one twice is rejected.
#[test]
fn cr_115_3_any_number_of_target_players_are_distinct_players() {
    let mut g = multi_player_game(3);
    let wheel = g.add_card_to_hand(0, catalog::wheel_and_deal());
    let eff = catalog::wheel_and_deal().effect;
    let (first, rest) = g.auto_targets_for_effect_all_slots_x(&eff, 0, None, false, Some(wheel), None);
    let picked: Vec<Target> = first.into_iter().chain(rest).collect();
    assert!(!picked.is_empty());
    assert!(picked.iter().enumerate().all(|(i, t)| !picked[..i].contains(t)), "{picked:?}");
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    let twice = GameAction::CastSpell {
        card_id: wheel,
        target: Some(Target::Player(1)),
        additional_targets: vec![Target::Player(1)],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(twice).is_err(), "one opponent named twice");
}

/// CR 115.1 / 601.2c — "target opponent" never takes its own controller. A
/// bare `PlayerRef::Target(n)` slot is any player, so these took the caster
/// (`scripts/audit_implicit_target_opponent.py --gate`, 17 cards to 0): a
/// spell's slot 0 (Reap), a single-slot activation (Dubious Delicacy) and a
/// multi-slot one whose opponent is slot 0 (Zedruu).
#[test]
fn cr_115_1_target_opponent_refuses_its_own_controller() {
    use crabomination::game::types::{GameAction, Target};
    use crabomination::mana::Color;
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let reap = g.add_card_to_hand(0, catalog::reap());
    let food = g.add_card_to_battlefield(0, catalog::dubious_delicacy());
    let zedruu = g.add_card_to_battlefield(0, catalog::zedruu_the_greathearted());
    let gift = g.add_card_to_battlefield(0, catalog::mind_stone());
    let me = Some(Target::Player(0));
    let tries = [
        GameAction::CastSpell { card_id: reap, target: me.clone(), additional_targets: vec![], mode: None, x_value: None },
        GameAction::ActivateAbility {
            card_id: food, ability_index: 1, target: me.clone(), additional_targets: vec![], x_value: None, mode: None,
        },
        GameAction::ActivateAbility {
            card_id: zedruu,
            ability_index: 0,
            target: me,
            additional_targets: vec![Target::Permanent(gift)],
            x_value: None,
            mode: None,
        },
    ];
    for a in tries {
        for c in [Color::Green, Color::Blue, Color::Red, Color::White] {
            g.players[0].mana_pool.add(c, 2);
        }
        assert!(g.perform_action(a.clone()).is_err(), "{a:?}");
        let a = match a {
            GameAction::CastSpell { card_id, additional_targets, mode, x_value, .. } => {
                GameAction::CastSpell { card_id, target: Some(Target::Player(1)), additional_targets, mode, x_value }
            }
            GameAction::ActivateAbility { card_id, ability_index, additional_targets, x_value, mode, .. } => {
                GameAction::ActivateAbility { card_id, ability_index, target: Some(Target::Player(1)), additional_targets, x_value, mode }
            }
            a => a,
        };
        g.perform_action(a.clone()).unwrap_or_else(|e| panic!("{a:?}: {e:?}"));
        drain_stack(&mut g);
    }
    assert_eq!(g.players[1].life, 17, "Dubious Delicacy drained seat 1");
    assert_eq!(g.battlefield_find(gift).map(|c| c.controller), Some(1), "Zedruu gave seat 1 the Mind Stone");
}

/// Sylvan Primordial's current Oracle: "up to X Forest cards, where X is the
/// number of permanents destroyed this way" — an indestructible target is
/// destroyed by nothing and fetches nothing (CR 702.12b).
#[test]
fn cr_702_12b_sylvan_primordial_counts_only_what_it_destroyed() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = multi_player_game(3);
    let idol = g.add_card_to_battlefield(1, catalog::darksteel_ingot());
    let whip = g.add_card_to_battlefield(2, catalog::razortip_whip());
    let f1 = g.add_card_to_library(0, catalog::forest());
    let f2 = g.add_card_to_library(0, catalog::forest());
    let prim = g.add_card_to_battlefield(0, catalog::sylvan_primordial());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Search(Some(f1)),
        DecisionAnswer::Search(Some(f2)),
    ]));
    g.fire_self_etb_triggers(prim, 0);
    drain_stack(&mut g);
    assert!(g.battlefield_find(idol).is_some() && g.battlefield_find(whip).is_none());
    let forests = [f1, f2].iter().filter(|f| g.battlefield_find(**f).is_some()).count();
    assert_eq!(forests, 1, "one permanent destroyed, one Forest");
}
