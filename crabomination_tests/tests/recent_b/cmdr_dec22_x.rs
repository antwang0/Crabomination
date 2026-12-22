//! `decks::cmdr_dec22_x` — Commander cards, ranks 26,180-27,370.

use crabomination::card::{CardDefinition, CardId, Keyword};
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

fn tokens(g: &GameState, seat: usize) -> usize {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == seat).count()
}

fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_hand(seat, def)
}

fn life(g: &GameState, seat: usize) -> i32 {
    g.players[seat].life
}

fn upkeep(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(g);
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
fn kinship_needs_a_shared_type_and_a_yes() {
    for (top, gained) in [(catalog::wandering_graybeard(), 4), (catalog::island(), 0)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::wandering_graybeard());
        g.players[0].library.clear();
        g.add_card_to_library(0, top);
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        upkeep(&mut g, 0);
        assert_eq!(life(&g, 0), 20 + gained);
    }
}

#[test]
fn identity_crisis_empties_one_player() {
    let mut g = pod(3);
    for seat in 1..3 {
        hand(&mut g, seat, catalog::island());
        g.add_card_to_graveyard(seat, catalog::island());
    }
    cast(&mut g, catalog::identity_crisis(), &[Target::Player(1)]);
    let left: Vec<_> = g.players[1..].iter().map(|p| (p.hand.len(), p.graveyard.len())).collect();
    assert_eq!(left, [(0, 0), (1, 1)]);
}

#[test]
fn keldon_strike_team_lends_haste_the_turn_it_enters() {
    let mut g = pod(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    cast_kicked(&mut g, catalog::keldon_strike_team(), &[]);
    assert_eq!(tokens(&g, 0), 2);
    assert!(has(&g, bear, Keyword::Haste));
}

#[test]
fn grief_tyrant_hands_its_counters_on() {
    let mut g = pod(2);
    let id = enters(&mut g, catalog::grief_tyrant());
    assert_eq!(pt(&g, id), (4, 4));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    destroy(&mut g, id);
    assert!(in_graveyard(&g, 1, wurm), "a 6/4 under four -1/-1 counters");
}

#[test]
fn jaddi_lifestrider_and_deep_slumber_titan_tap_and_wake() {
    let mut g = pod(2);
    let titan = enters(&mut g, catalog::deep_slumber_titan());
    assert!(g.battlefield_find(titan).unwrap().tapped);
    cast(&mut g, catalog::lightning_bolt(), &[perm(titan)]);
    assert!(!g.battlefield_find(titan).unwrap().tapped);
    script(&mut g, vec![DecisionAnswer::Cards(vec![titan])]);
    enters(&mut g, catalog::jaddi_lifestrider());
    assert_eq!(life(&g, 0), 22);
}

#[test]
fn withering_gaze_counts_forests_and_green_cards() {
    let mut g = pod(3);
    for def in [catalog::forest(), catalog::grizzly_bears(), catalog::island()] {
        hand(&mut g, 1, def);
    }
    cast(&mut g, catalog::withering_gaze(), &[Target::Player(1)]);
    assert_eq!(g.players[0].hand.len(), 2);
}

#[test]
fn perilous_predicament_takes_two_from_each_opponent() {
    let mut g = pod(3);
    for seat in 0..3 {
        ready(&mut g, seat, catalog::ornithopter());
        ready(&mut g, seat, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::perilous_predicament(), &[]);
    let left: Vec<_> = (0..3).map(|s| g.battlefield.iter().filter(|c| c.controller == s).count()).collect();
    assert_eq!(left, [2, 0, 0]);
}

#[test]
fn unconventional_tactics_comes_back_with_a_zombie() {
    let mut g = pod(2);
    let id = g.add_card_to_graveyard(0, catalog::unconventional_tactics());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    enters(&mut g, catalog::ghoulsteed());
    assert!(in_hand(&g, 0, id));
}

#[test]
fn ghoulsteed_digs_itself_up() {
    let mut g = pod(2);
    let id = g.add_card_to_graveyard(0, catalog::ghoulsteed());
    for _ in 0..2 {
        hand(&mut g, 0, catalog::island());
    }
    assert!(activate(&mut g, id, 0, &[]));
    assert!(g.battlefield_find(id).is_some_and(|c| c.tapped));
    assert!(g.players[0].hand.is_empty());
}

#[test]
fn plague_rats_count_every_copy() {
    let mut g = pod(3);
    let ids: Vec<_> = (0..3).map(|seat| ready(&mut g, seat, catalog::plague_rats())).collect();
    assert_eq!(pt(&g, ids[0]), (3, 3));
}

#[test]
fn deathless_ancient_rises_on_three_vampires() {
    let mut g = pod(2);
    let id = g.add_card_to_graveyard(0, catalog::deathless_ancient());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::voracious_vampire());
    }
    assert!(!activate(&mut g, id, 0, &[]));
    ready(&mut g, 0, catalog::voracious_vampire());
    assert!(activate(&mut g, id, 0, &[]));
    assert!(in_hand(&g, 0, id));
}

#[test]
fn malady_invoker_shrinks_by_its_power() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::herbology_instructor());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, wurm), (6, 1));
}

#[test]
fn hollowborn_barghest_preys_on_empty_hands() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::hollowborn_barghest());
    hand(&mut g, 2, catalog::island());
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 1), life(&g, 2)), (18, 18));
    upkeep(&mut g, 1);
    upkeep(&mut g, 2);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (20, 16, 18));
}

#[test]
fn mycoid_shepherd_mourns_itself_and_the_strong() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::mycoid_shepherd());
    let (bear, wurm) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]);
    for (dying, total) in [(bear, 20), (wurm, 25), (id, 30)] {
        destroy(&mut g, dying);
        assert_eq!(life(&g, 0), total);
    }
}

#[test]
fn fathom_trawl_takes_three_nonlands() {
    let mut g = pod(2);
    g.players[0].library.clear();
    for def in [
        catalog::island(),
        catalog::grizzly_bears(),
        catalog::island(),
        catalog::grizzly_bears(),
        catalog::grizzly_bears(),
        catalog::grizzly_bears(),
    ] {
        g.add_card_to_library(0, def);
    }
    cast(&mut g, catalog::fathom_trawl(), &[]);
    assert_eq!(g.players[0].hand.iter().filter(|c| !c.definition.is_land()).count(), 3);
    assert_eq!((g.players[0].hand.len(), g.players[0].library.len(), g.players[0].graveyard.len()), (3, 3, 1));
}

#[test]
fn secure_the_scene_pays_the_exiled_permanents_controller() {
    let mut g = pod(3);
    let wurm = ready(&mut g, 2, catalog::craw_wurm());
    cast(&mut g, catalog::secure_the_scene(), &[perm(wurm)]);
    assert_eq!((tokens(&g, 0), tokens(&g, 1), tokens(&g, 2)), (0, 0, 1));
}
