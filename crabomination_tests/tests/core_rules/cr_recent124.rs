//! Rerouted combat damage stays combat damage (CR 510.2): Treacherous Link,
//! Goblin Psychopath and Soltari Guerrillas send it through the noncombat
//! funnel, which must not treat it as noncombat.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, TurnStep};
use crabomination::game::*;

/// Seat 0's Ninja of the Deep Hours (2/2) attacks seat 1 and is blocked by a
/// Grizzly Bears wearing Treacherous Link; `setup` runs before combat.
/// Returns the game and the Ninja after combat damage and the stack drain.
fn linked_block(setup: impl FnOnce(&mut GameState)) -> (GameState, CardId) {
    let mut g = two_player_game();
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::island());
    }
    let ninja = g.add_card_to_battlefield(0, catalog::ninja_of_the_deep_hours());
    g.battlefield_find_mut(ninja).unwrap().summoning_sick = false;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let link = g.add_card_to_battlefield(0, catalog::treacherous_link());
    g.battlefield_find_mut(link).unwrap().attached_to = Some(bear);
    setup(&mut g);
    // The Ninja's "you may draw".
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: ninja, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(bear, ninja)])).expect("block");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    (g, ninja)
}

/// CR 614.9 — the Link's redirected damage is combat damage the
/// Ninja dealt to a player: its "deals combat damage to a player" trigger
/// fires, the noncombat-only Wanderer shield doesn't stop it, and Chandra's
/// Spitfire (noncombat damage to an opponent) doesn't hear it. Bug fix: it
/// ran as noncombat damage.
#[test]
fn cr_614_9_link_redirect_is_combat_damage_to_a_player() {
    let mut spitfire = None;
    let (g, _) = linked_block(|g| {
        g.add_card_to_battlefield(1, catalog::the_wanderer());
        spitfire = Some(g.add_card_to_battlefield(0, catalog::chandras_spitfire()));
    });
    assert_eq!(g.players[1].life, 18, "the Wanderer prevents only noncombat damage");
    assert_eq!(g.players[0].hand.len(), 1, "the Ninja's combat-damage trigger drew");
    assert_eq!(g.computed_permanent(spitfire.unwrap()).unwrap().power, 1, "no noncombat damage was dealt");
}

/// CR 614.5 — a replacement applies once per event: Furnace of Rath doubled
/// the damage to the blocker, and the redirect must not double it again.
/// Bug fix: the funnel re-scaled it (2 → 4 → 8).
#[test]
fn cr_614_5_link_redirect_is_scaled_once() {
    let (g, _) = linked_block(|g| {
        g.add_card_to_battlefield(1, catalog::furnace_of_rath());
    });
    assert_eq!(g.players[1].life, 16, "2 doubled once");
}

/// CR 726.2 — the monarch passes on combat damage to the monarch; a redirect onto
/// the monarch is that damage.
#[test]
fn cr_726_2_link_redirect_onto_the_monarch_takes_the_crown() {
    let (g, _) = linked_block(|g| {
        g.monarch = Some(1);
    });
    assert_eq!(g.monarch, Some(0));
}

/// CR 614.9 — Goblin Psychopath's diverted swing at its own controller is still combat
/// damage: the controller's Wanderer doesn't prevent it.
#[test]
fn cr_614_9_psychopath_diversion_ignores_a_noncombat_shield() {
    let mut g = two_player_game();
    let psycho = g.add_card_to_battlefield(0, catalog::goblin_psychopath());
    g.battlefield_find_mut(psycho).unwrap().summoning_sick = false;
    g.add_card_to_battlefield(0, catalog::the_wanderer());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(false)]));
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.declare_attackers(vec![Attack { attacker: psycho, target: AttackTarget::Player(1) }]).expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 20);
    assert_eq!(g.players[0].life, 15, "5 combat damage to its own controller");
}

/// CR 510.2 / 614.1 — Desperate Gambit's "the next time that source would deal
/// damage this turn" is met by combat damage: the swing is doubled and spends
/// it, so the next hit is not. Bug fix: only the noncombat funnel read it.
#[test]
fn cr_614_1_desperate_gambit_doubles_the_next_combat_hit() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().summoning_sick = false;
    let gambit = g.add_card_to_hand(0, catalog::desperate_gambit());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::CastSpell { card_id: gambit, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareAttackers;
    g.declare_attackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]).expect("attack");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 16, "2 doubled");
    let mut ev = vec![];
    g.deal_damage_to_from(crabomination::game::effects::EntityRef::Player(1), 2, Some(bear), &mut ev);
    assert_eq!(g.players[1].life, 14, "the double was spent");
}
