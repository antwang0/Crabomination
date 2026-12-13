//! CR conformance for rules exercised by the RAV gap waves 8-9:
//! CR 615.12 source-scoped "damage can't be prevented" (Excruciator vs a
//! global prevention shield), CR 701.16 sacrifice-vs-regeneration (Woebringer
//! Demon's edict), and CR 702-Radiance's card-type scoping (Leave No Trace
//! spares same-color creatures).

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::game::types::{
    Attack, AttackTarget, PreventionShield, PreventionTarget, Target,
};
use crabomination::game::{drain_stack, two_player_game, GameAction, TurnStep};

/// CR 615.12 — Excruciator's damage can't be prevented, so a player-wide
/// prevention shield doesn't stop it; a different attacker's damage still is.
#[test]
fn cr_615_12_excruciator_source_scoped_unpreventable() {
    let mut g = two_player_game();
    g.players[1].life = 20;
    let exc = g.add_card_to_battlefield(0, catalog::excruciator()); // 7/7
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(exc);
    g.clear_sickness(bear);
    // A shield that would prevent all damage dealt to player 1.
    g.turn.prevention_shields.push(PreventionShield {
        target: PreventionTarget::Player(1),
        ..Default::default()
    });
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: exc, target: AttackTarget::Player(1) },
        Attack { attacker: bear, target: AttackTarget::Player(1) },
    ]))
    .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    // Excruciator's 7 lands (unpreventable); the bear's 2 is prevented by the shield.
    assert_eq!(g.players[1].life, 13, "only Excruciator's 7 got through");
}

/// CR 701.21 — the Demon's edict is a sacrifice, not destruction, so a
/// regeneration shield on the chosen creature doesn't save it.
#[test]
fn cr_701_16_edict_sacrifice_ignores_regeneration() {
    let mut g = two_player_game();
    let _demon = g.add_card_to_battlefield(0, catalog::woebringer_demon());
    let victim = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(victim).unwrap().regeneration_shields = 1;
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).is_none(), "sacrifice bypasses the regen shield");
}

/// CR 702 (Radiance) — Leave No Trace's Radiance fans out only over the
/// subject's card type (enchantments), so a same-color *creature* is spared.
#[test]
fn cr_702_radiance_is_scoped_to_the_subjects_card_type() {
    let mut g = two_player_game();
    let target = g.add_card_to_battlefield(0, catalog::glare_of_subdual()); // GW enchantment
    let white_creature = g.add_card_to_battlefield(0, catalog::savannah_lions()); // white
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Permanent(target)];
    let evs = g.resolve_effect(&catalog::leave_no_trace().effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(target).is_none(), "enchantment destroyed");
    assert!(g.battlefield_find(white_creature).is_some(), "same-color creature untouched");
}

// Keep the CR-tracker's counter row honest: Necroplasm's wrath reads its live
// +1/+1 counter count (CR 122 / 208.4b).
#[test]
fn cr_122_necroplasm_reads_live_counter_count() {
    let mut g = two_player_game();
    let nec = g.add_card_to_battlefield(0, catalog::necroplasm());
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(nec).unwrap().counter_count(CounterType::PlusOnePlusOne),
        1,
        "upkeep adds one counter",
    );
}

/// `attacker` (player 0's) attacks player 1.
fn attack_player_1(g: &mut crabomination::game::GameState, attacker: crabomination::card::CardId) {
    g.clear_sickness(attacker);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }]))
        .unwrap();
}

/// CR 615.12 — a Fog and Azorius Ploy's "prevent all combat damage target
/// creature would deal" are prevention effects, so Excruciator's damage gets
/// through both (the dealer-side reads knew only Questing Beast's exception).
#[test]
fn cr_615_12_excruciator_ignores_fog_and_dealer_side_prevention() {
    for ploy in [false, true] {
        let mut g = two_player_game();
        let exc = g.add_card_to_battlefield(0, catalog::excruciator());
        attack_player_1(&mut g, exc);
        if ploy {
            let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            let mut ctx = crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0);
            ctx.targets = vec![Target::Permanent(exc), Target::Permanent(bear)];
            g.resolve_effect(&catalog::azorius_ploy().effect, &ctx).unwrap();
        } else {
            g.prevent_combat_damage_this_turn = true;
        }
        g.step = TurnStep::CombatDamage;
        g.resolve_combat().unwrap();
        assert_eq!(g.players[1].life, 13, "ploy={ploy}: Excruciator's 7 can't be prevented");
    }
}

/// CR 615.12 — Glacial Chasm's "prevent all damage that would be dealt to
/// you" doesn't stop Excruciator's combat damage.
#[test]
fn cr_615_12_excruciator_beats_glacial_chasm() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::glacial_chasm());
    let exc = g.add_card_to_battlefield(0, catalog::excruciator());
    attack_player_1(&mut g, exc);
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    assert_eq!(g.players[1].life, 13);
}

/// CR 122.1c + 615.12 (and the SNC ruling): a shield counter's prevention
/// still applies its additional effect — "that damage will be dealt and a
/// shield counter will still be removed." Noncombat (Shock under a "damage
/// can't be prevented this turn") and both combat legs (Excruciator's hit on
/// a shielded blocker, its strike-back as a blocker on a shielded attacker).
#[test]
fn cr_122_1c_unpreventable_damage_is_dealt_and_still_removes_a_shield_counter() {
    // Control: preventable damage is prevented and the counter goes.
    for unpreventable in [false, true] {
        let mut g = two_player_game();
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Shield, 1);
        g.damage_cant_be_prevented_this_turn = unpreventable;
        let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
        ctx.targets = vec![Target::Permanent(bear)];
        let evs = g.resolve_effect(&catalog::shock().effect, &ctx).unwrap();
        g.dispatch_triggers_for_events(&evs);
        drain_stack(&mut g);
        let left = g.battlefield_find(bear);
        assert_eq!(left.is_none(), unpreventable, "unpreventable={unpreventable}: Shock kills only when it can't be prevented");
        if let Some(b) = left {
            assert_eq!(b.counter_count(CounterType::Shield), 0, "the prevented hit took the counter");
        }
    }
    // Excruciator's combat damage to a shielded blocker.
    let mut g = two_player_game();
    let exc = g.add_card_to_battlefield(0, catalog::excruciator());
    let wall = g.add_card_to_battlefield(1, catalog::hill_giant()); // 3/3
    g.battlefield_find_mut(wall).unwrap().add_counters(CounterType::Shield, 1);
    attack_player_1(&mut g, exc);
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(wall, exc)])).unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    assert!(g.battlefield_find(wall).is_none(), "7 unpreventable damage killed the shielded blocker");
    // Excruciator blocks a shielded attacker: its strike-back is unpreventable too.
    let mut g = two_player_game();
    let exc = g.add_card_to_battlefield(1, catalog::excruciator());
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    g.battlefield_find_mut(giant).unwrap().add_counters(CounterType::Shield, 1);
    g.prevent_combat_damage_this_turn = true; // a Fog doesn't save it either
    attack_player_1(&mut g, giant);
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(exc, giant)])).unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    assert!(g.battlefield_find(giant).is_none(), "the blocking Excruciator's 7 got through shield and Fog");
}

/// CR 615.12 / 702.16e — protection's damage clause and Kiora's "prevent all
/// damage that would be dealt to and dealt by target permanent" are
/// prevention: a "damage can't be prevented this turn" (Flaring Pain) switches
/// both off for a red source's 2 damage (the noncombat funnel skipped the gate).
#[test]
fn cr_615_12_flaring_pain_turn_beats_protection_and_kiora() {
    use crabomination::game::effects::{EffectContext, EntityRef};
    for kiora in [false, true] {
        for unpreventable in [false, true] {
            let mut g = two_player_game();
            let victim = if kiora {
                let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
                let k = g.add_card_to_battlefield(0, catalog::kiora_the_crashing_wave());
                let mut ctx = EffectContext::for_ability(k, 0, None);
                ctx.targets = vec![Target::Permanent(bear)];
                g.resolve_effect(&catalog::kiora_the_crashing_wave().loyalty_abilities[0].effect, &ctx).unwrap();
                bear
            } else {
                g.add_card_to_battlefield(1, catalog::silver_knight()) // 2/2, pro red
            };
            let red = g.add_card_to_battlefield(0, catalog::goblin_piker()); // a red source
            g.damage_cant_be_prevented_this_turn = unpreventable;
            g.deal_damage_to_from(EntityRef::Permanent(victim), 2, Some(red), &mut Vec::new());
            g.check_state_based_actions();
            assert_eq!(g.battlefield_find(victim).is_none(), unpreventable, "kiora={kiora} unpreventable={unpreventable}");
        }
    }
}
