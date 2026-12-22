//! `decks::cmdr_dec22_zg` — symmetrical sweeps and a few plainer cards.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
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

fn yes() -> DecisionAnswer {
    DecisionAnswer::Bool(true)
}

#[test]
fn sweeps_hit_every_flier_and_player() {
    let mut g = pod(3);
    let platoon = ready(&mut g, 0, catalog::rockcaster_platoon());
    let catapult = ready(&mut g, 0, catalog::whirling_catapult());
    let hawk = ready(&mut g, 2, catalog::suntail_hawk());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, platoon, 0, &[]));
    assert!(!on_board(&g, hawk) && on_board(&g, angel));
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [18, 18, 18]);
    let library = g.players[0].library.len();
    assert!(activate(&mut g, catapult, 0, &[]));
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [17, 17, 17]);
    assert_eq!((library - g.players[0].library.len(), g.exile.len()), (2, 2));
}

#[test]
fn cold_snap_counts_the_active_players_snow_lands() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::cold_snap());
    for d in [
        catalog::snow_covered_island(),
        catalog::snow_covered_island(),
        catalog::island(),
    ] {
        ready(&mut g, 2, d);
    }
    upkeep(&mut g, 2);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [20, 20, 18]);
}

#[test]
fn pyroclast_consul_reveals_kin() {
    for kin in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::pyroclast_consul());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let top = hand(
            &mut g,
            0,
            if kin {
                catalog::pyroclast_consul()
            } else {
                catalog::hill_giant()
            },
        );
        let card = g.players[0].remove_from_hand(top).unwrap();
        g.players[0].library.insert(0, card);
        script(&mut g, vec![yes()]);
        upkeep(&mut g, 0);
        assert_eq!(on_board(&g, bear), !kin);
    }
}

/// Only a name of the printed type may be chosen, and only the target's cards go.
#[test]
fn named_cards_leave_every_zone() {
    for (spell, named) in [
        (
            catalog::infinite_obliteration(),
            catalog::grizzly_bears as fn() -> CardDefinition,
        ),
        (catalog::dispossess(), catalog::ornithopter),
    ] {
        let mut g = pod(3);
        for seat in [1, 2] {
            hand(&mut g, seat, named());
            g.add_card_to_library(seat, named());
            g.add_card_to_graveyard(seat, named());
        }
        script(&mut g, vec![DecisionAnswer::NamedCard(named().name.into())]);
        cast(&mut g, spell, &[Target::Player(1)]);
        assert_eq!(g.exile.iter().filter(|c| c.owner == 1).count(), 3);
        assert_eq!(g.exile.iter().filter(|c| c.owner == 2).count(), 0);
    }
}

#[test]
fn soldiers_find_their_own() {
    for def in [catalog::legion_conquistador(), catalog::battalion_foot_soldier()] {
        let mut g = pod(2);
        for _ in 0..3 {
            g.add_card_to_library(0, def.clone());
        }
        script(&mut g, vec![yes()]);
        enters(&mut g, def.clone());
        let found = g.players[0]
            .hand
            .iter()
            .filter(|c| c.definition.name == def.name)
            .count();
        assert!(found >= 1, "{} found {found}", def.name);
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::cleric_of_the_forward_order());
    enters(&mut g, catalog::cleric_of_the_forward_order());
    assert_eq!(life(&g, 0), 24);
}

#[test]
fn combat_and_upkeep_bodies() {
    // -2/-1 for each blocker beyond the first.
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::johtull_wurm());
    let blockers = [(); 3].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    attack(&mut g, wurm, 1);
    assert!(block(&mut g, blockers.map(|b| (b, wurm)).to_vec()));
    assert_eq!(pt(&g, wurm), (2, 4));
    // Only a Wall blocks the Flow.
    let mut g = pod(2);
    let flow = ready(&mut g, 0, catalog::flow_of_maggots());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    attack(&mut g, flow, 1);
    assert!(!block(&mut g, vec![(bear, flow)]) && block(&mut g, vec![(wall, flow)]));
    // A corpse counter for each death at the table, each a regeneration.
    let mut g = pod(3);
    let ghoul = ready(&mut g, 0, catalog::scavenging_ghoul());
    for seat in [1, 2] {
        let bear = ready(&mut g, seat, catalog::grizzly_bears());
        destroy(&mut g, bear);
    }
    g.active_player_idx = 2;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(ghoul).unwrap().counter_count(CounterType::Corpse), 2);
    g.priority.player_with_priority = 0;
    assert!(activate(&mut g, ghoul, 0, &[]));
    destroy(&mut g, ghoul);
    assert!(on_board(&g, ghoul));
}

#[test]
fn team_spells() {
    let mut g = pod(2);
    let team = [(); 2].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    let theirs = ready(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 1, catalog::fyndhorn_pollen());
    assert_eq!((pt(&g, team[0]), pt(&g, theirs)), ((1, 2), (2, 3)));
    let censer = ready(&mut g, 0, catalog::samite_censer_bearer());
    assert!(activate(&mut g, censer, 0, &[]));
    enters(&mut g, catalog::subterranean_shambler());
    assert!(team.iter().all(|&id| on_board(&g, id)));
    assert_eq!(team.map(|id| g.battlefield_find(id).unwrap().damage), [0, 0]);
    assert_eq!(g.battlefield_find(theirs).unwrap().damage, 1);
    script(&mut g, vec![DecisionAnswer::Cards(team.to_vec())]);
    cast(&mut g, catalog::marshaling_the_troops(), &[]);
    assert_eq!(life(&g, 0) % 4, 0);
    assert!(life(&g, 0) > 20);
    // The Final Revels: +2/+0, or -0/-2.
    for (mode, stats) in [(0, Some((4, 2))), (1, None)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let id = hand(&mut g, 0, catalog::final_revels());
        flood(&mut g, 0);
        let cast = GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: Some(mode),
            x_value: None,
        };
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
        assert_eq!(on_board(&g, bear).then(|| pt(&g, bear)), stats);
    }
}
