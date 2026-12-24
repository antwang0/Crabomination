//! `decks::cmdr_dec22_ya` — Commander cards of EDHREC ranks 25,600-27,900.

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
    let ev = g
        .resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx)
        .unwrap();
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
    g.battlefield_find(id)
        .unwrap()
        .counter_count(CounterType::PlusOnePlusOne)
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

fn enters(g: &mut GameState, def: CardDefinition) -> CardId {
    cast(g, def, &[])
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(seat),
    }]))
    .expect("attack");
    drain_stack(g);
}

fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_hand(seat, def)
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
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

fn block(g: &mut GameState, pairs: Vec<(CardId, CardId)>) -> bool {
    let seat = g.battlefield_find(pairs[0].0).unwrap().controller;
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = seat;
    let ok = g.perform_action(GameAction::DeclareBlockers(pairs)).is_ok();
    drain_stack(g);
    ok
}

fn attach(g: &mut GameState, def: CardDefinition, host: CardId) -> CardId {
    cast(g, def, &[perm(host)])
}

fn delirium(g: &mut GameState, seat: usize) {
    for def in [
        catalog::grizzly_bears(),
        catalog::lightning_bolt(),
        catalog::island(),
        catalog::sol_ring(),
    ] {
        g.add_card_to_graveyard(seat, def);
    }
}

#[test]
fn tooth_collector_visits_each_opponents_upkeep() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::tooth_collector());
    delirium(&mut g, 0);
    let (a, b) = (
        ready(&mut g, 1, catalog::savannah_lions()),
        ready(&mut g, 2, catalog::savannah_lions()),
    );
    upkeep(&mut g, 2);
    assert!(on_board(&g, a) && !on_board(&g, b), "only the active player's creature");
    let mine = ready(&mut g, 0, catalog::savannah_lions());
    upkeep(&mut g, 0);
    assert!(on_board(&g, mine));
}

#[test]
fn pyrrhic_revival_returns_everyones_creatures_smaller() {
    let mut g = pod(3);
    let giant = g.add_card_to_graveyard(0, catalog::hill_giant());
    let theirs = g.add_card_to_graveyard(2, catalog::hill_giant());
    let lion = g.add_card_to_graveyard(1, catalog::ornithopter());
    cast(&mut g, catalog::pyrrhic_revival(), &[]);
    for (id, seat) in [(giant, 0), (theirs, 2), (lion, 1)] {
        assert_eq!(g.battlefield_find(id).map(|c| c.controller), Some(seat));
    }
    assert_eq!((pt(&g, giant), pt(&g, theirs)), ((2, 2), (2, 2)));
}

#[test]
fn expedition_diviner_needs_another_wizard_as_it_dies() {
    for friend in [false, true] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::expedition_diviner());
        if friend {
            ready(&mut g, 0, catalog::merrow_levitator());
        }
        destroy(&mut g, id);
        assert_eq!(g.players[0].hand.len(), friend as usize);
    }
}

#[test]
fn acolyte_of_the_inferno_burns_each_blocker() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::acolyte_of_the_inferno());
    let (a, b) = (
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::grizzly_bears()),
    );
    attack(&mut g, id, 1);
    assert!(block(&mut g, vec![(a, id), (b, id)]));
    assert!(!on_board(&g, a) && !on_board(&g, b), "CR 509.3d");
}

#[test]
fn vedalken_ghoul_bills_the_defending_player() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::vedalken_ghoul());
    let wall = ready(&mut g, 2, catalog::wall_of_granite());
    let before = (life(&g, 1), life(&g, 2));
    attack(&mut g, id, 2);
    assert!(block(&mut g, vec![(wall, id)]));
    assert_eq!((life(&g, 1), life(&g, 2)), (before.0, before.1 - 4));
}

#[test]
fn dwindle_kills_a_blocker() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::air_elemental());
    let mine = ready(&mut g, 0, catalog::hill_giant());
    attach(&mut g, catalog::dwindle(), theirs);
    assert_eq!(pt(&g, theirs), (-2, 4));
    attack(&mut g, mine, 1);
    assert!(block(&mut g, vec![(theirs, mine)]));
    assert!(!on_board(&g, theirs));
}

#[test]
fn dread_rider_eats_a_creature_card() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::dread_rider());
    let before = life(&g, 2);
    assert!(!activate(&mut g, id, 0, &[Target::Player(2)]));
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    assert!(activate(&mut g, id, 0, &[Target::Player(2)]));
    assert_eq!((life(&g, 2), g.players[0].graveyard.len()), (before - 3, 0));
}

#[test]
fn null_champion_levels() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::null_champion());
    for want in [(4, 2), (4, 2), (4, 2), (7, 3)] {
        assert!(activate(&mut g, id, 0, &[]));
        assert_eq!(pt(&g, id), want);
    }
}

#[test]
fn skyclave_aerialist_puts_a_land_down_as_it_transforms() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::skyclave_aerialist());
    let board = g.battlefield.len();
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((pt(&g, id), g.battlefield.len()), ((2, 4), board + 1));
}

#[test]
fn board_and_graveyard_statics_switch_on() {
    for (def, friend, copies, off, on, k) in [
        (catalog::moldgraf_scavenger(), None, 0, (0, 4), (3, 4), None),
        (
            catalog::aerial_engineer(),
            Some(catalog::sol_ring()),
            1,
            (2, 4),
            (4, 4),
            Some(Keyword::Flying),
        ),
        (
            catalog::ezuris_brigade(),
            Some(catalog::ornithopter()),
            3,
            (4, 4),
            (8, 8),
            Some(Keyword::Trample),
        ),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        assert_eq!(pt(&g, id), off);
        match friend {
            Some(f) => (0..copies).for_each(|_| {
                ready(&mut g, 0, f.clone());
            }),
            None => delirium(&mut g, 0),
        }
        assert_eq!(pt(&g, id), on);
        assert!(k.is_none_or(|k| has(&g, id, k)));
    }
    let mut g = pod(2);
    let fish = ready(&mut g, 0, catalog::vivid_flying_fish());
    assert!(!has(&g, fish, Keyword::Flying));
    attack(&mut g, fish, 1);
    assert!(has(&g, fish, Keyword::Flying));
}

#[test]
fn entering_with_a_condition() {
    for on in [false, true] {
        let mut g = pod(2);
        if on {
            ready(&mut g, 0, catalog::rotting_fensnake());
        }
        let before = life(&g, 1);
        enters(&mut g, catalog::parasitic_strix());
        assert_eq!(before - life(&g, 1), if on { 2 } else { 0 }, "a black permanent: {on}");

        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        enters(&mut g, catalog::lamplighter_of_selhoff());
        assert_eq!(g.players[0].graveyard.len(), on as usize, "another Zombie: {on}");
    }
}

#[test]
fn seismic_elemental_locks_later_arrivals_too() {
    let mut g = pod(2);
    let id = enters(&mut g, catalog::seismic_elemental());
    g.clear_sickness(id);
    let (late, flier) = (
        ready(&mut g, 1, catalog::grizzly_bears()),
        ready(&mut g, 1, catalog::air_elemental()),
    );
    attack(&mut g, id, 1);
    assert!(!block(&mut g, vec![(late, id)]), "CR 611.2c");
    assert!(block(&mut g, vec![(flier, id)]));
}

#[test]
fn discard_and_death_watchers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::ominous_sphinx());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    hand(&mut g, 0, catalog::island());
    cast(&mut g, catalog::mental_agony(), &[Target::Player(0)]);
    assert_eq!(pt(&g, bear), (0, 2));
    let beast = ready(&mut g, 0, catalog::molder_beast());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    destroy(&mut g, ring);
    assert_eq!(pt(&g, beast), (7, 3));
    let cultist = ready(&mut g, 0, catalog::exultant_cultist());
    let held = g.players[0].hand.len();
    destroy(&mut g, cultist);
    assert_eq!(g.players[0].hand.len(), held + 1);
}

#[test]
fn hollowsage_taxes_a_hand_as_it_untaps() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::hollowsage());
    g.battlefield_find_mut(id).unwrap().tapped = true;
    hand(&mut g, 1, catalog::island());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let ctx = EffectContext::for_ability(id, 0, None);
    let ev = g
        .resolve_effect(
            &Effect::Untap {
                what: Selector::This,
                up_to: None,
            },
            &ctx,
        )
        .unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(g.players[1].hand.is_empty());
}

#[test]
fn undercity_necrolisk_wants_another_body() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::undercity_necrolisk());
    assert!(!activate(&mut g, id, 0, &[]), "\"another creature\"");
    ready(&mut g, 0, catalog::ornithopter());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((p1p1(&g, id), has(&g, id, Keyword::Menace)), (1, true));
}

/// CR 602.1a — "Sacrifice a creature" (not "another") may be paid with the
/// source itself. Bug fix: five shipped outlets refused.
#[test]
fn cr_602_1a_a_sacrifice_cost_may_take_its_own_source() {
    for (def, target) in [
        // Not Tymaret, the Murder King: his is "Sacrifice another creature".
        (catalog::toxrill_the_corrosive(), None::<Target>),
        (catalog::phyrexian_ghoul(), None),
        (catalog::atogatog(), None),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        assert!(activate(&mut g, id, 0, target.as_slice()), "{name}");
        assert!(in_graveyard(&g, 0, id), "{name}");
    }
    let mut g = pod(2);
    let aura = ready(&mut g, 0, catalog::arensons_aura());
    let theirs = ready(&mut g, 1, catalog::blind_obedience());
    assert!(activate(&mut g, aura, 0, &[perm(theirs)]));
    assert!(in_graveyard(&g, 0, aura) && in_graveyard(&g, 1, theirs));
}
