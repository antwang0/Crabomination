//! CR 113.7a / 508.5 / 608.2h — an ability whose source has left resolves on
//! last known information (`game/departed_attacks.rs`), CR 701.44 — explore, and
//! picks that don't depend on the chair. Found by `examples/meta_sweep.rs`.

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// `n` Commander seats, seat 0 about to act, two lands on top of each library.
fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    for seat in 0..n {
        for _ in 0..20 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

/// `attacker` attacks seat 1; its trigger is left on the stack.
fn attack(g: &mut GameState, attacker: CardId) {
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }])).expect("attack");
    assert!(!g.stack.is_empty());
}

fn exile(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_spell(1, Some(Target::Permanent(id)), 0, 0);
    g.resolve_effect(&Effect::Exile { what: Selector::Target(0) }, &ctx).expect("exile");
    assert!(g.battlefield_find(id).is_none());
}

fn named(g: &GameState, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.definition.name == name).map(|c| c.id).collect()
}

fn attacked(g: &GameState, id: CardId) -> Option<AttackTarget> {
    g.attack_for(id).map(|a| a.target)
}

/// CR 508.5 — "defending player" is still the one the attacker was attacking
/// before it was removed from combat, not whichever opponent is weakest.
#[test]
fn cr_508_5_a_departed_attacker_keeps_its_defending_player() {
    let mut g = pod(3);
    g.players[2].life = 5;
    let skimmer = ready(&mut g, 0, catalog::silent_skimmer());
    let life = g.players[1].life;
    attack(&mut g, skimmer);
    exile(&mut g, skimmer);
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, g.players[2].life), (life - 2, 5));
}

/// CR 508.4 / 508.5 — "tapped and attacking" tokens still arrive, attacking the
/// player their dead maker attacked.
#[test]
fn cr_508_4_a_departed_attackers_tokens_attack_its_defender() {
    let mut g = pod(3);
    g.players[2].life = 5;
    let garrison = ready(&mut g, 0, catalog::hanweir_garrison());
    attack(&mut g, garrison);
    exile(&mut g, garrison);
    drain_stack(&mut g);
    let humans = named(&g, "Human");
    assert_eq!(humans.len(), 2);
    assert!(humans.iter().all(|&h| attacked(&g, h) == Some(AttackTarget::Player(1))));
}

/// CR 702.116a / 608.2h — myriad copies the creature as it last existed, for
/// each opponent but the one it attacked.
#[test]
fn cr_702_116a_myriad_outlives_its_creature() {
    let mut g = pod(4);
    let herald = ready(&mut g, 0, catalog::herald_of_the_host());
    attack(&mut g, herald);
    exile(&mut g, herald);
    drain_stack(&mut g);
    let mut hit: Vec<_> = named(&g, "Herald of the Host").into_iter().filter_map(|h| attacked(&g, h)).collect();
    hit.sort_by_key(|t| format!("{t:?}"));
    assert_eq!(hit, [AttackTarget::Player(2), AttackTarget::Player(3)]);
}

/// CR 608.2h — "Combustion Man deals damage equal to his power": last known.
#[test]
fn cr_608_2h_a_departed_source_pays_with_its_last_power() {
    let mut g = pod(2);
    let rock = ready(&mut g, 1, catalog::sol_ring());
    let man = ready(&mut g, 0, catalog::combustion_man());
    g.battlefield_find_mut(man).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    let life = g.players[1].life;
    attack(&mut g, man);
    exile(&mut g, man);
    drain_stack(&mut g);
    assert!(g.players[1].life == life - 6 || g.battlefield_find(rock).is_none(), "destroyed, or six damage");
}

/// Cyclops Gladiator, 2010-08-15 — it isn't a fight: a Gladiator gone first
/// still deals its damage. Shadowfax, 2023-06-16 — "lesser power" compares with
/// its last power. Witch-king, 2023-06-16 — a departed Wraith's power counts.
#[test]
fn rulings_on_attack_triggers_whose_source_left() {
    let mut g = pod(2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let cyclops = ready(&mut g, 0, catalog::cyclops_gladiator());
    attack(&mut g, cyclops);
    exile(&mut g, cyclops);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none());

    let mut g = pod(2);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![bear])]));
    let shadowfax = ready(&mut g, 0, catalog::shadowfax_lord_of_horses());
    attack(&mut g, shadowfax);
    exile(&mut g, shadowfax);
    drain_stack(&mut g);
    assert_eq!(attacked(&g, bear), Some(AttackTarget::Player(1)));

    let mut g = pod(2);
    let king = ready(&mut g, 0, catalog::witch_king_sky_scourge());
    attack(&mut g, king);
    exile(&mut g, king);
    let before = g.exile.len();
    drain_stack(&mut g);
    assert_eq!(g.exile.len(), before + 5);
}

/// CR 113.7a — a choice the ability makes as it resolves ("choose a card type")
/// is read back though its source is gone.
#[test]
fn cr_113_7a_a_departed_source_still_chooses() {
    let mut g = pod(2);
    let alrund = ready(&mut g, 0, catalog::alrund_god_of_the_cosmos());
    // The headless pick is "creature".
    for _ in 0..2 {
        let bear = crabomination::card::CardInstance::new(g.next_id(), catalog::grizzly_bears(), 0);
        g.players[0].library.insert(0, bear);
    }
    g.step = TurnStep::PostCombatMain;
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    exile(&mut g, alrund);
    let hand = g.players[0].hand.len();
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 2, "both Bears");
}

/// Seat 0's Merfolk Branchwalker explores off `top`, with one land in play.
fn explore(top: CardDefinition, answer: Option<bool>) -> (GameState, CardId) {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::forest());
    if let Some(yes) = answer {
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(yes)]));
    }
    let top = g.add_card_to_library(0, top);
    let card = g.players[0].library.iter().position(|c| c.id == top).map(|i| g.players[0].library.remove(i)).unwrap();
    g.players[0].library.insert(0, card);
    let walker = g.add_card_to_hand(0, catalog::merfolk_branchwalker());
    g.players[0].mana_pool.add(Color::Green, 2);
    cast(&mut g, walker);
    (g, top)
}

/// CR 701.44a — a nonland card may go back or into the graveyard; an answer
/// decides, and a pod's bot bins what it can't cast soon.
#[test]
fn cr_701_44a_explore_may_put_the_card_into_the_graveyard() {
    for (top, answer, bins) in [
        (catalog::grizzly_bears(), Some(true), true),
        (catalog::grizzly_bears(), Some(false), false),
        (catalog::grizzly_bears(), None, false),
        (catalog::craw_wurm(), None, true),
    ] {
        let name = top.name;
        let (g, id) = explore(top, answer);
        let walker = named(&g, "Merfolk Branchwalker")[0];
        assert_eq!(g.battlefield_find(walker).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
        assert_eq!(g.players[0].graveyard.iter().any(|c| c.id == id), bins, "{name} {answer:?}");
        assert_eq!(g.players[0].library.first().is_some_and(|c| c.id == id), !bins, "{name} {answer:?}");
    }
}

/// CR 701.44c — a permanent that left before it would explore still does: its
/// last controller reveals, and a land goes to hand.
#[test]
fn cr_701_44c_a_departed_permanent_explores() {
    let mut g = pod(2);
    let sulu = ready(&mut g, 0, catalog::lieutenant_hikaru_sulu());
    attack(&mut g, sulu);
    exile(&mut g, sulu);
    let hand = g.players[0].hand.len();
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1);
}

/// The headless target pick ranks opponents (lowest life first here) for every
/// slot: a numbered or filtered one used to name the lowest seat, so seat 0
/// took every Lightning Bolt cast at a pod.
#[test]
fn target_picks_do_not_depend_on_the_chair() {
    for me in 0..4 {
        let mut g = pod(4);
        let weakest = (me + 2) % 4;
        g.players[weakest].life = 11;
        for def in [catalog::lightning_bolt(), catalog::mind_rot()] {
            let (first, _) = g.auto_targets_for_effect_all_slots(&def.effect, me, None);
            assert_eq!(first, Some(Target::Player(weakest)), "{} from seat {me}", def.name);
        }
        // "Exile up to one target card from a graveyard" spares its own.
        for seat in 0..4 {
            g.add_card_to_graveyard(seat, catalog::llanowar_elves());
        }
        let remover = ready(&mut g, me, catalog::wreck_remover());
        let effect = g.battlefield_find(remover).unwrap().definition.triggered_abilities[0].effect.clone();
        let Some(Target::Permanent(id)) = g.auto_target_for_ability(&effect, me, remover) else { panic!("no target, seat {me}") };
        assert!(g.players[weakest].graveyard.iter().any(|c| c.id == id), "seat {me}");
    }
}

/// The Wraith filter reads as the attack is declared (Witch-king).
#[test]
fn witch_king_ignores_other_attackers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::witch_king_sky_scourge());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!g.battlefield_find(bear).unwrap().definition.subtypes.creature_types.contains(&CreatureType::Wraith));
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }])).unwrap();
    assert!(g.stack.is_empty());
}
