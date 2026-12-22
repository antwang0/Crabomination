//! `decks::cmdr_dec22_w` — Commander cards, ranks 25,980-26,660.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 5);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect(name);
    drain_stack(g);
    id
}

fn destroy(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).unwrap();
    (c.power, c.toughness)
}

fn has(g: &GameState, id: CardId, k: Keyword) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&k)
}

fn p1p1(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne)
}

fn perm(id: CardId) -> Target {
    Target::Permanent(id)
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn activate(g: &mut GameState, id: CardId, index: usize, targets: &[Target]) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            x_value: None,
            mode: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

fn in_hand(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].hand.iter().any(|c| c.id == id)
}

fn enters(g: &mut GameState, def: CardDefinition) -> CardId {
    cast(g, def, &[])
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(seat) }]))
        .expect("attack");
    drain_stack(g);
}

fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_hand(seat, def)
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

/// Mana spent only on kicker shapes: cast from hand, kicked.
fn cast_kicked(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = hand(g, 0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect(name);
    drain_stack(g);
    id
}

#[test]
fn veilborn_ghoul_rises_with_your_swamps_only() {
    let mut g = pod(2);
    let id = g.add_card_to_graveyard(0, catalog::veilborn_ghoul());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    for (seat, back) in [(1, false), (0, true)] {
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        let land = hand(&mut g, seat, catalog::swamp());
        g.perform_action(GameAction::PlayLand(land)).unwrap();
        drain_stack(&mut g);
        assert_eq!(in_hand(&g, 0, id), back);
    }
}

#[test]
fn short_circuit_grounds_only_creatures() {
    let mut g = pod(2);
    let geist = ready(&mut g, 1, catalog::tower_geist());
    cast(&mut g, catalog::short_circuit(), &[perm(geist)]);
    assert_eq!(pt(&g, geist), (-1, 2));
    assert!(!has(&g, geist, Keyword::Flying));
    let rock = ready(&mut g, 1, catalog::sol_ring());
    let aura = cast(&mut g, catalog::short_circuit(), &[perm(rock)]);
    assert!(on_board(&g, aura));
}

#[test]
fn grizzled_angler_flips_beside_a_colorless_creature() {
    let mut g = pod(3);
    g.players[0].library.clear();
    for def in [catalog::ornithopter(), catalog::island(), catalog::island()] {
        g.add_card_to_library(0, def);
    }
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = ready(&mut g, 0, catalog::grizzled_angler());
    g.add_card_to_graveyard(0, catalog::ornithopter());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (4, 5));
    let theirs = ready(&mut g, 2, catalog::grizzly_bears());
    g.active_player_idx = 2;
    assert!(activate(&mut g, id, 0, &[]));
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 2;
    assert!(
        g.perform_action(GameAction::DeclareAttackers(vec![])).is_err() || g.battlefield_find(theirs).is_none(),
        "CR 508.1d: it attacks if able"
    );
}

#[test]
fn avalanche_tusker_names_a_defender_of_the_attacked_player() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::avalanche_tusker());
    ready(&mut g, 1, catalog::craw_wurm());
    let theirs = ready(&mut g, 2, catalog::grizzly_bears());
    attack(&mut g, id, 2);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 2;
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![])).is_err(), "CR 509.1c");
    g.perform_action(GameAction::DeclareBlockers(vec![(theirs, id)])).unwrap();
}

#[test]
fn firemaw_kavu_burns_twice() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = enters(&mut g, catalog::firemaw_kavu());
    assert!(!on_board(&g, bear));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    destroy(&mut g, id);
    assert!(!on_board(&g, wurm));
}

#[test]
fn wasp_of_the_bitter_end_serves_bolas() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::wasp_of_the_bitter_end());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    cast(&mut g, catalog::nicol_bolas_the_deceiver(), &[]);
    assert!(in_graveyard(&g, 0, id) && in_graveyard(&g, 1, wurm));
}

#[test]
fn furnace_gremlin_incubates_its_last_power() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::furnace_gremlin());
    assert!(activate(&mut g, id, 0, &[]));
    assert!(activate(&mut g, id, 0, &[]));
    destroy(&mut g, id);
    let egg = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!(p1p1(&g, egg), 3, "CR 603.10a: 1 base + 2 pumps");
}

#[test]
fn somberwald_spider_enters_bigger_after_a_death() {
    let mut g = pod(2);
    let id = enters(&mut g, catalog::somberwald_spider());
    assert_eq!(p1p1(&g, id), 0);
    destroy(&mut g, id);
    let id = enters(&mut g, catalog::somberwald_spider());
    assert_eq!(p1p1(&g, id), 2);
}

#[test]
fn sea_legs_reads_its_wearer() {
    for (def, size) in [(catalog::grizzly_bears(), (0, 2)), (catalog::storm_fleet_pyromancer(), (3, 4))] {
        let mut g = pod(2);
        let id = ready(&mut g, 1, def);
        cast(&mut g, catalog::sea_legs(), &[perm(id)]);
        assert_eq!(pt(&g, id), size);
    }
}

#[test]
fn consign_to_dream_sends_red_and_green_to_the_library() {
    let mut g = pod(2);
    let green = ready(&mut g, 1, catalog::grizzly_bears());
    let blue = ready(&mut g, 1, catalog::tower_geist());
    cast(&mut g, catalog::consign_to_dream(), &[perm(green)]);
    cast(&mut g, catalog::consign_to_dream(), &[perm(blue)]);
    assert_eq!(g.players[1].library.first().map(|c| c.id), Some(green));
    assert!(in_hand(&g, 1, blue));
}

#[test]
fn frightful_delusion_always_costs_a_card() {
    let mut g = pod(2);
    let card = hand(&mut g, 1, catalog::island());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let spell = hand(&mut g, 1, catalog::divination());
    flood(&mut g, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    cast(&mut g, catalog::frightful_delusion(), &[perm(spell)]);
    assert!(in_graveyard(&g, 1, card));
}

#[test]
fn nath_s_elite_and_a_kicked_unity() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast_kicked(&mut g, catalog::dauntless_unity(), &[]);
    assert_eq!(pt(&g, bear), (4, 3));
    let id = ready(&mut g, 0, catalog::naths_elite());
    assert!(has(&g, id, Keyword::AllMustBlock));
}

#[test]
fn choking_miasma_grows_its_pick_before_the_shrink() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    cast_kicked(&mut g, catalog::choking_miasma(), &[]);
    assert!(on_board(&g, mine) && !on_board(&g, theirs));
}
