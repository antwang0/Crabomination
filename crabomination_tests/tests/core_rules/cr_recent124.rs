//! Rerouted combat damage stays combat damage (CR 510.2): Treacherous Link,
//! Goblin Psychopath and Soltari Guerrillas send it through the noncombat
//! funnel, which must not treat it as noncombat.

use crabomination::card::{CardId, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::effects::EffectContext;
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

/// Seat 0's Grizzly Bears attacks seat 1, blocked by a Hill Giant when
/// `block`; `pre` runs first. Returns the game, the Bears and the Giant.
fn bears_swing(pre: impl FnOnce(&mut GameState), block: bool) -> (GameState, CardId, Option<CardId>) {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().summoning_sick = false;
    let giant = block.then(|| g.add_card_to_battlefield(1, catalog::hill_giant()));
    pre(&mut g);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    if let Some(giant) = giant {
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareBlockers(vec![(giant, bear)])).expect("block");
    }
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    (g, bear, giant)
}

fn run(g: &mut GameState, seat: usize, e: Effect) {
    g.resolve_effect(&e, &EffectContext::for_spell(seat, None, 0, 0)).expect("resolves");
}

fn named(n: &str) -> Selector {
    Selector::EachPermanent(R::HasName(n.into()))
}

/// CR 615 — Kiora, the Crashing Wave / Dovin's "prevent all damage that would
/// be dealt to and dealt by" covers combat damage both ways. Bug fix: only
/// the noncombat funnel read the lock.
#[test]
fn cr_615_damage_lock_stops_combat_damage_both_ways() {
    let lock = |n: &str| Effect::PreventDamageToAndByUntilYourNextTurn { target: named(n) };
    let (g, ..) = bears_swing(|g| run(g, 1, lock("Grizzly Bears")), false);
    assert_eq!(g.players[1].life, 20, "the locked attacker deals nothing");
    let (g, _, giant) = bears_swing(|g| run(g, 0, lock("Hill Giant")), true);
    assert_eq!(g.battlefield_find(giant.unwrap()).unwrap().damage, 0, "the locked blocker takes nothing");
}

/// CR 614.9 — Jade Monolith's "the next time a source would deal damage to
/// target creature, it deals that damage to you instead" meets combat damage,
/// and that damage stays combat damage. Bug fix: combat never read it.
#[test]
fn cr_614_9_next_damage_redirect_meets_combat_damage() {
    let (g, _, giant) = bears_swing(
        |g| {
            run(g, 1, Effect::RedirectNextDamageTo {
                what: named("Hill Giant"),
                to: Selector::You,
                chosen_source: false,
                whole_turn: false,
            })
        },
        true,
    );
    assert_eq!(g.battlefield_find(giant.unwrap()).unwrap().damage, 0);
    assert_eq!(g.players[1].life, 18, "the Bears' 2 went to the Monolith's controller");
}

/// CR 614.9 — Blood of the Martyr takes the combat damage to its controller's
/// creature, and (the headless "may") leaves the opponent's creature alone.
#[test]
fn cr_614_9_blood_of_the_martyr_takes_combat_damage_for_your_creatures() {
    let (g, bear, giant) = bears_swing(|g| run(g, 1, Effect::RedirectCreatureDamageToYouThisTurn), true);
    assert_eq!(g.battlefield_find(giant.unwrap()).unwrap().damage, 0);
    assert_eq!(g.players[1].life, 18);
    assert!(g.battlefield_find(bear).is_none(), "the attacker's Bears still took the Giant's 3");
}

/// Eye for an Eye — the next hit its caster takes, a combat hit included, is
/// paid back to the source's controller. Bug fix: combat damage skipped it.
#[test]
fn eye_for_an_eye_mirrors_a_combat_hit() {
    let (g, ..) = bears_swing(|g| run(g, 1, Effect::MirrorNextDamageToYouThisTurn), false);
    assert_eq!(g.players[1].life, 18);
    assert_eq!(g.players[0].life, 18, "paid back in kind");
}

/// CR 615 — the lock covers a planeswalker attacked in combat too.
#[test]
fn cr_615_damage_lock_shields_an_attacked_planeswalker() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().summoning_sick = false;
    let pw = g.add_card_to_battlefield(1, catalog::the_wanderer());
    let loyalty = g.battlefield_find(pw).unwrap().counter_count(crabomination::card::CounterType::Loyalty);
    run(&mut g, 0, Effect::PreventDamageToAndByUntilYourNextTurn { target: named("The Wanderer") });
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Planeswalker(pw) }]))
        .expect("attack");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    assert_eq!(g.battlefield_find(pw).unwrap().counter_count(crabomination::card::CounterType::Loyalty), loyalty);
}

/// CR 702.164c — Toxic gives poison to a player dealt combat damage by the
/// creature, and the Link's redirect is that. Bug fix: the rerouted hit
/// skipped the combat-to-player record.
#[test]
fn cr_702_164c_toxic_rides_a_link_redirect() {
    let mut g = two_player_game();
    let skull = g.add_card_to_battlefield(0, catalog::bilious_skulldweller());
    g.battlefield_find_mut(skull).unwrap().summoning_sick = false;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let link = g.add_card_to_battlefield(0, catalog::treacherous_link());
    g.battlefield_find_mut(link).unwrap().attached_to = Some(bear);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: skull, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(bear, skull)])).expect("block");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 19);
    assert_eq!(g.players[1].poison_counters, 1);
}

/// CR 615 — Well-Laid Plans prevents combat damage between creatures sharing a
/// color, both ways. Bug fix: only the noncombat funnel read it.
#[test]
fn cr_615_well_laid_plans_stops_combat_between_shared_colors() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::well_laid_plans());
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(atk).unwrap().summoning_sick = false;
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: atk, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    assert_eq!(g.battlefield_find(atk).unwrap().damage, 0);
    assert_eq!(g.battlefield_find(blk).unwrap().damage, 0);
}

/// CR 702.90b — noncombat infect damage to a player is poison through the one
/// poison funnel: Melira, the Living Cure's "instead you get one poison
/// counter" holds. Bug fix: the funnel wrote the counters itself.
#[test]
fn cr_702_90b_noncombat_infect_meets_melira() {
    let mut g = two_player_game();
    let elf = g.add_card_to_battlefield(0, catalog::glistener_elf());
    g.add_card_to_battlefield(1, catalog::melira_the_living_cure());
    let mut ev = vec![];
    g.deal_damage_to_from(crabomination::game::effects::EntityRef::Player(1), 3, Some(elf), &mut ev);
    assert_eq!(g.players[1].poison_counters, 1);
    assert_eq!(g.players[1].life, 20, "infect damage costs no life");
}

/// CR 118.8 / 119.4 — a block tax paid in life (Heat Wave) is a life payment:
/// `PaidLife` and `LifeLost` reach the triggers. Bug fix: the declaration
/// wrote the life total directly.
#[test]
fn cr_118_8_life_block_tax_is_paid_life() {
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(attacker).unwrap().summoning_sick = false;
    g.add_card_to_battlefield(0, catalog::heat_wave());
    let blocker = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }]))
        .expect("attack");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    let ev = g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).expect("block");
    assert_eq!(g.players[1].life, 19);
    assert!(ev.iter().any(|e| matches!(e, GameEvent::PaidLife { player: 1, amount: 1 })), "{ev:?}");
    assert!(ev.iter().any(|e| matches!(e, GameEvent::LifeLost { player: 1, amount: 1 })));
}
