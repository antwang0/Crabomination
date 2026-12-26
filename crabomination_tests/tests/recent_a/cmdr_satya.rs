//! Commander: the Creative Energy precon (M3C, Satya, Aetherflux Genius,
//! `decks::cmdr_satya`).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 20);
    }
    g.players[seat].mana_pool.add_colorless(20);
}

fn cast(g: &mut GameState, seat: usize, id: CardId, target: Option<Target>) -> Result<(), String> {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn activate(g: &mut GameState, seat: usize, id: CardId, index: usize, target: Option<Target>) -> Result<(), String> {
    activate_x(g, seat, id, index, target, None)
}

fn activate_x(
    g: &mut GameState,
    seat: usize,
    id: CardId,
    index: usize,
    target: Option<Target>,
    x_value: Option<u32>,
) -> Result<(), String> {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target,
        additional_targets: vec![],
        x_value,
        mode: None,
    })
    .map(|_| ())
    .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn named(g: &GameState, seat: usize, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).map(|c| c.id).collect()
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).expect("on the battlefield");
    (c.power, c.toughness)
}

fn attack(g: &mut GameState, attackers: &[CardId]) {
    for &a in attackers {
        g.clear_sickness(a);
    }
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(
        attackers.iter().map(|&a| Attack { attacker: a, target: AttackTarget::Player(1) }).collect(),
    ))
    .expect("attack");
    drain_stack(g);
}

fn run(g: &mut GameState, effect: Effect, source: CardId) {
    let mut ctx = EffectContext::for_spell(0, None, 0, 0);
    ctx.source = Some(source);
    let events = g.resolve_effect(&effect, &ctx).expect("effect");
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

fn end_step(g: &mut GameState) {
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(g);
}

/// Satya — attacking copies another creature tapped and attacking and gets
/// {E}{E}; the copy stays past the end step only if its mana value is paid.
#[test]
fn satya_copies_and_charges_energy() {
    let mut g = pod(2);
    let s = g.add_card_to_battlefield(0, catalog::satya_aetherflux_genius());
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    attack(&mut g, &[s]);
    let copies: Vec<CardId> = named(&g, 0, "Hill Giant").into_iter().filter(|&id| id != giant).collect();
    assert_eq!(copies.len(), 1, "a token copy");
    assert!(g.battlefield_find(copies[0]).unwrap().tapped);
    assert_eq!(g.players[0].energy, 2);
    end_step(&mut g);
    assert!(g.battlefield_find(copies[0]).is_none(), "two {{E}} can't pay mana value 4");
    // With enough energy the copy is kept.
    let mut g = pod(2);
    let s = g.add_card_to_battlefield(0, catalog::satya_aetherflux_genius());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    attack(&mut g, &[s]);
    end_step(&mut g);
    assert_eq!(named(&g, 0, "Grizzly Bears").len(), 2, "paid {{E}}{{E}}");
    assert_eq!(g.players[0].energy, 0);
    // CR 614.13 bug fix: under Doubling Season both copies carry the end-step
    // rider — the twin the rider missed stayed forever.
    let mut g = pod(2);
    let s = g.add_card_to_battlefield(0, catalog::satya_aetherflux_genius());
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    g.add_card_to_battlefield(0, catalog::doubling_season());
    attack(&mut g, &[s]);
    assert_eq!(named(&g, 0, "Hill Giant").into_iter().filter(|&id| id != giant).count(), 2, "twins");
    end_step(&mut g);
    assert_eq!(named(&g, 0, "Hill Giant"), vec![giant], "both twins exiled");
}

/// CR 614.13 + Doubling Season ruling — "sacrifice that token unless you pay"
/// reaches every twin of a doubled copy. Bug fix: the end-step capture took
/// only the first twin, so the other stayed for free.
#[test]
fn cr_614_13_satya_charges_each_doubled_copy() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::doubling_season());
    let s = g.add_card_to_battlefield(0, catalog::satya_aetherflux_genius());
    g.add_card_to_battlefield(0, catalog::hill_giant());
    attack(&mut g, &[s]);
    assert_eq!(named(&g, 0, "Hill Giant").len(), 3, "the original and two twins");
    end_step(&mut g);
    assert_eq!(named(&g, 0, "Hill Giant").len(), 1, "two {{E}} can't keep either twin");
}

/// Aether Refinery — energy doubles; its tap makes an X/X for the {E} paid.
#[test]
fn aether_refinery_doubles_and_mints() {
    let mut g = pod(2);
    let ar = g.add_card_to_battlefield(0, catalog::aether_refinery());
    run(&mut g, Effect::AddEnergy(Value::Const(2)), ar);
    assert_eq!(g.players[0].energy, 4);
    activate(&mut g, 0, ar, 0, None).expect("refinery");
    let t = named(&g, 0, "Aetherborn");
    assert_eq!(t.len(), 1);
    assert_eq!(pt(&g, t[0]), (6, 6), "4 + 2 (doubled) {{E}} paid");
    assert_eq!(g.players[0].energy, 0);
    assert!(g.computed_permanent(t[0]).unwrap().colors.contains(Color::Black), "a black Aetherborn");
    // Bug fix: the X/X is minted, not set on the last token afterward — a
    // Doubling Season twin was a 0/0 that died (CR 707.2 / 614.13).
    g.add_card_to_battlefield(0, catalog::doubling_season());
    g.battlefield_find_mut(ar).unwrap().tapped = false;
    activate(&mut g, 0, ar, 0, None).expect("refinery again");
    let t = named(&g, 0, "Aetherborn");
    assert_eq!(t.len(), 3);
    assert!(t.iter().filter(|&&id| pt(&g, id) == (2, 2)).count() == 2, "the doubled {{E}} pays for two 2/2 twins");
}

/// Aethergeode Miner — attacking gets {E}{E}; {E}{E} blinks it.
#[test]
fn aethergeode_miner_charges_and_blinks() {
    let mut g = pod(2);
    let m = g.add_card_to_battlefield(0, catalog::aethergeode_miner());
    attack(&mut g, &[m]);
    assert_eq!(g.players[0].energy, 2);
    g.step = TurnStep::PostCombatMain;
    activate(&mut g, 0, m, 0, None).expect("blink");
    assert_eq!(g.players[0].energy, 0);
    assert_eq!(named(&g, 0, "Aethergeode Miner").len(), 1);
}

/// Aethersphere Harvester — {E}{E} on entering; {E} buys lifelink.
#[test]
fn aethersphere_harvester_lifelinks() {
    let mut g = pod(2);
    let h = g.add_card_to_hand(0, catalog::aethersphere_harvester());
    cast(&mut g, 0, h, None).expect("harvester");
    assert_eq!(g.players[0].energy, 2);
    activate(&mut g, 0, h, 0, None).expect("lifelink");
    assert!(g.computed_permanent(h).unwrap().keywords().contains(&Keyword::Lifelink));
    assert_eq!(g.players[0].energy, 1);
}

/// Aetherstorm Roc — creatures entering give {E}; attacking pays {E}{E} for
/// a counter and a tapped blocker.
#[test]
fn aetherstorm_roc_taps_a_blocker() {
    let mut g = pod(2);
    let roc = g.add_card_to_hand(0, catalog::aetherstorm_roc());
    cast(&mut g, 0, roc, None).expect("roc");
    let b = g.add_card_to_hand(0, catalog::grizzly_bears());
    cast(&mut g, 0, b, None).expect("bears");
    assert_eq!(g.players[0].energy, 2);
    let blocker = g.add_card_to_battlefield(1, catalog::serra_angel());
    attack(&mut g, &[roc]);
    assert_eq!(g.battlefield_find(roc).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert!(g.battlefield_find(blocker).unwrap().tapped);
}

/// Aurora Shifter — its combat damage becomes energy, and energy turns it
/// into a copy that keeps its triggers.
#[test]
fn aurora_shifter_copies_with_energy() {
    let mut g = pod(2);
    let a = g.add_card_to_battlefield(0, catalog::aurora_shifter());
    g.add_card_to_battlefield(0, catalog::serra_angel());
    g.players[0].energy = 2;
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    let c = g.battlefield_find(a).unwrap();
    assert_eq!(c.definition.name, "Serra Angel");
    assert!(c.definition.triggered_abilities.iter().any(|t| matches!(t.effect, Effect::AddEnergy(_))));
}

/// Blaster Hulk — energy spent this turn discounts it.
#[test]
fn blaster_hulk_discounts_by_energy_spent() {
    let mut g = pod(2);
    g.players[0].energy_spent_this_turn = 4;
    let bh = g.add_card_to_hand(0, catalog::blaster_hulk());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: bh, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("{2}{R}{R} after four {E}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bh).is_some());
}

/// Cayth — fabricate on entering; its tap proliferates.
#[test]
fn cayth_fabricates_and_proliferates() {
    let mut g = pod(2);
    let c = g.add_card_to_hand(0, catalog::cayth_famed_mechanist());
    cast(&mut g, 0, c, None).expect("cayth");
    let counters = g.battlefield_find(c).unwrap().counter_count(CounterType::PlusOnePlusOne);
    let servos = named(&g, 0, "Servo").len();
    assert_eq!(counters as usize + servos, 1, "a counter or a Servo");
    g.clear_sickness(c);
    g.players[0].energy = 1;
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: c,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: Some(1),
    })
    .expect("proliferate");
    drain_stack(&mut g);
    assert_eq!(g.players[0].energy, 2, "proliferate adds energy");
}

/// "Other nontoken creatures you control have fabricate 1" — a cast Bears
/// fabricates; a Servo token (and an opponent's Bears) doesn't.
#[test]
fn cayth_grants_fabricate_to_other_nontoken_creatures() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::cayth_famed_mechanist());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    cast(&mut g, 0, bear, None).expect("bears");
    let counters = g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
    let servos = named(&g, 0, "Servo").len();
    assert_eq!(counters as usize + servos, 1, "the Bears fabricated once");
    if servos == 1 {
        assert_eq!(named(&g, 0, "Servo").len(), 1, "the Servo token doesn't fabricate");
    }
    let theirs = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    cast(&mut g, 1, theirs, None).expect("their bears");
    assert_eq!(g.battlefield_find(theirs).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
    assert!(named(&g, 1, "Servo").is_empty());
}

/// Conversion Apparatus — energy for mana of any colors.
#[test]
fn conversion_apparatus_converts() {
    let mut g = pod(2);
    let ca = g.add_card_to_battlefield(0, catalog::conversion_apparatus());
    g.players[0].energy = 3;
    g.players[0].mana_pool = Default::default();
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: ca,
        ability_index: 2,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("convert");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 3);
    assert_eq!(g.players[0].energy, 0);
}

/// Gonti's Aether Heart — artifacts entering give {E}{E}.
#[test]
fn gontis_aether_heart_charges() {
    let mut g = pod(2);
    let h = g.add_card_to_hand(0, catalog::gontis_aether_heart());
    cast(&mut g, 0, h, None).expect("heart");
    let ring = g.add_card_to_hand(0, catalog::sol_ring());
    cast(&mut g, 0, ring, None).expect("ring");
    assert_eq!(g.players[0].energy, 4);
}

/// Filigree Racer's attack payoff grants jump-start (CR 702.133): the card is
/// cast from the graveyard for its cost plus a discard, then exiled; the
/// grant ends at cleanup.
#[test]
fn filigree_racer_grants_jump_start() {
    let mut g = pod(2);
    let racer = g.add_card_to_battlefield(0, catalog::filigree_racer());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let fodder = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].energy = 2;
    // "you may pay {E}{E}" — say yes.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    let pay = catalog::filigree_racer().triggered_abilities[1].effect.clone();
    let mut ctx = EffectContext::for_spell(0, Some(Target::Permanent(bolt)), 0, 0);
    ctx.source = Some(racer);
    g.resolve_effect(&pay, &ctx).expect("pay {E}{E}");
    drain_stack(&mut g); // CR 603.12 — "when you do" is its own trigger
    assert_eq!(g.players[0].energy, 0);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFlashback {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("jump-start");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 17);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == fodder), "discarded as a cost");
    assert!(g.exile.iter().any(|c| c.id == bolt));
    // Unused, the grant wears off at cleanup.
    let again = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.players[0].energy = 2;
    let ctx = EffectContext { targets: vec![Target::Permanent(again)], ..ctx };
    g.resolve_effect(&pay, &ctx).expect("pay again");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == again && c.has_jump_start()));
    let _ = g.do_cleanup(&mut Vec::new());
    assert!(g.find_card_anywhere(again).is_some_and(|c| !c.has_jump_start()));
}

/// Hourglass of the Lost — X is the number of time counters removed, chosen
/// as the cost is paid (CR 107.3), not all of them.
#[test]
fn hourglass_of_the_lost_returns_mv_x() {
    let mut g = pod(2);
    let hg = g.add_card_to_battlefield(0, catalog::hourglass_of_the_lost());
    g.battlefield_find_mut(hg).unwrap().add_counters(CounterType::Time, 4);
    let bears = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let giant = g.add_card_to_graveyard(0, catalog::hill_giant());
    assert!(activate_x(&mut g, 0, hg, 1, None, Some(5)).is_err(), "only four to remove");
    activate_x(&mut g, 0, hg, 1, None, Some(2)).expect("hourglass");
    assert!(g.battlefield_find(bears).is_some(), "mana value 2");
    assert!(g.battlefield_find(giant).is_none(), "mana value 4");
    assert!(g.battlefield_find(hg).is_none(), "exiled");
}

/// Localized Destruction — a creature with power equal to the {E} paid
/// survives the wipe.
#[test]
fn localized_destruction_spares_the_matching_power() {
    let mut g = pod(2);
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.players[0].energy = 2;
    let ld = g.add_card_to_hand(0, catalog::localized_destruction());
    cast(&mut g, 0, ld, None).expect("destruction");
    assert!(g.battlefield_find(giant).is_some(), "power 3 = {{E}} paid");
    assert!(g.battlefield_find(bears).is_none());
    assert!(g.battlefield_find(theirs).is_none());
}

/// Overclocked Electromancer — {E}{E}{E} for a counter, and attacking
/// doubles its power.
#[test]
fn overclocked_electromancer_doubles() {
    let mut g = pod(2);
    let oe = g.add_card_to_battlefield(0, catalog::overclocked_electromancer());
    g.players[0].energy = 3;
    // "You may pay {E}{E}{E}" — accept.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    attack(&mut g, &[oe]);
    assert_eq!(pt(&g, oe), (6, 3));
}

/// CR 120.10 — its combat damage to a blocker pays out the damage beyond
/// lethal as {E}: 4 power (doubled) into a 1/1 is 3 excess. A blocker that
/// takes no excess pays nothing.
#[test]
fn overclocked_electromancer_banks_excess_damage() {
    for (blocker, gained) in [(catalog::llanowar_elves(), 3), (catalog::serra_angel(), 0)] {
        let mut g = pod(2);
        let oe = g.add_card_to_battlefield(0, catalog::overclocked_electromancer());
        let b = g.add_card_to_battlefield(1, blocker);
        attack(&mut g, &[oe]);
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareBlockers(vec![(b, oe)])).expect("block");
        while g.step != TurnStep::EndCombat {
            let _ = g.advance_step(Vec::new());
            drain_stack(&mut g);
        }
        assert_eq!(g.players[0].energy, gained);
    }
}

/// CR 702.151a — reconfigure {2} or {E}{E}{E}: with three energy and no
/// mana it attaches, and the same price unattaches it.
#[test]
fn razorfield_ripper_reconfigures_for_energy() {
    let mut g = pod(2);
    let rr = g.add_card_to_battlefield(0, catalog::razorfield_ripper());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].energy = 6;
    g.perform_action(GameAction::ActivateAbility {
        card_id: rr,
        ability_index: 0,
        target: Some(Target::Permanent(bears)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("attach for {E}{E}{E}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(rr).and_then(|c| c.attached_to), Some(bears));
    assert_eq!(g.players[0].energy, 3);
    assert!(!g.computed_permanent(rr).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    activate_free(&mut g, rr, 1);
    assert_eq!(g.battlefield_find(rr).and_then(|c| c.attached_to), None);
    assert_eq!(g.players[0].energy, 0);
    assert!(activate_free_err(&mut g, rr, 1), "unattach needs it attached (and the energy)");
}

fn activate_free(g: &mut GameState, id: CardId, index: usize) {
    assert!(!activate_free_err(g, id, index));
}

fn activate_free_err(g: &mut GameState, id: CardId, index: usize) -> bool {
    let r = g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    });
    drain_stack(g);
    r.is_err()
}

/// Razorfield Ripper — attacking gets {E} and +X/+X for your {E}.
#[test]
fn razorfield_ripper_pumps_by_energy() {
    let mut g = pod(2);
    let rr = g.add_card_to_battlefield(0, catalog::razorfield_ripper());
    g.players[0].energy = 2;
    attack(&mut g, &[rr]);
    assert_eq!(pt(&g, rr), (6, 6));
}

/// Salvation Colossus — attacking pumps and protects your other creatures.
#[test]
fn salvation_colossus_rallies() {
    let mut g = pod(2);
    let sc = g.add_card_to_battlefield(0, catalog::salvation_colossus());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    attack(&mut g, &[sc]);
    assert_eq!(pt(&g, bears), (4, 4));
    assert!(g.computed_permanent(bears).unwrap().keywords().contains(&Keyword::Indestructible));
}

/// Sphinx of the Revelation — life gained becomes {E}, spent to draw.
#[test]
fn sphinx_of_the_revelation_draws_with_energy() {
    let mut g = pod(2);
    let s = g.add_card_to_battlefield(0, catalog::sphinx_of_the_revelation());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    run(&mut g, Effect::GainLife { who: Selector::Player(PlayerRef::You), amount: Value::Const(3) }, s);
    assert_eq!(g.players[0].energy, 3);
    g.clear_sickness(s);
    let hand = g.players[0].hand.len();
    activate_x(&mut g, 0, s, 0, None, Some(2)).expect("draw");
    assert_eq!(g.players[0].hand.len(), hand + 2, "X {{E}} paid as a cost (CR 107.14)");
    assert_eq!(g.players[0].energy, 1);
}

/// Stone Idol Generator — each attacker gives {E}; six make a Construct.
#[test]
fn stone_idol_generator_builds() {
    let mut g = pod(2);
    let sig = g.add_card_to_battlefield(0, catalog::stone_idol_generator());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::hill_giant());
    attack(&mut g, &[a, b]);
    assert_eq!(g.players[0].energy, 2);
    g.players[0].energy = 6;
    g.step = TurnStep::PostCombatMain;
    activate(&mut g, 0, sig, 0, None).expect("construct");
    let c = named(&g, 0, "Construct");
    assert_eq!(c.len(), 1);
    assert_eq!(pt(&g, c[0]), (6, 12));
}

/// Regression: an Aurora Shifter re-copying keeps its *printed* two
/// triggers once. It used to re-append whatever it currently had, so a pair
/// copying each other doubled their trigger lists every combat (a 6-seat pod
/// ran out of memory, seed 11115 game 548).
#[test]
fn aurora_shifter_recopying_does_not_stack_triggers() {
    let mut g = pod(2);
    let a = g.add_card_to_battlefield(0, catalog::aurora_shifter());
    let b = g.add_card_to_battlefield(0, catalog::aurora_shifter());
    for _ in 0..4 {
        g.players[0].energy = 4;
        g.step = TurnStep::BeginCombat;
        g.fire_step_triggers(TurnStep::BeginCombat);
        drain_stack(&mut g);
    }
    for id in [a, b] {
        let n = g.battlefield_find(id).unwrap().definition.triggered_abilities.len();
        assert_eq!(n, 2, "two printed triggers, no matter how often it copies");
    }
}
