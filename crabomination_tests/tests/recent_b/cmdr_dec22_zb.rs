//! `decks::cmdr_dec22_zb` — Commander cards of EDHREC ranks 16,000-29,400.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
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
        g.players[seat].mana_pool.add(c, 9);
    }
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn announce(g: &mut GameState, seat: usize, def: CardDefinition, target: Option<Target>, x_value: Option<u32>) -> CardId {
    let card_id = g.add_card_to_hand(seat, def);
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let cast = GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value };
    g.perform_action(cast).unwrap_or_else(|e| panic!("cast: {e:?}"));
    card_id
}

fn cast(g: &mut GameState, def: CardDefinition, target: Option<Target>) -> CardId {
    let id = announce(g, 0, def, target, None);
    drain_stack(g);
    id
}

fn at(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: impl IntoIterator<Item = DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).unwrap();
    (c.power, c.toughness)
}

fn lives(g: &GameState) -> Vec<i32> {
    g.players.iter().map(|p| p.life).collect()
}

/// {1} more for each other creature card in the graveyard, and only from there.
#[test]
fn risen_executioner_costs_more_the_fuller_the_graveyard() {
    for (others, mana, ok) in [(2, 6, true), (2, 5, false), (0, 4, true)] {
        let mut g = pod(2);
        let id = g.add_card_to_graveyard(0, catalog::risen_executioner());
        for _ in 0..others {
            g.add_card_to_graveyard(0, catalog::grizzly_bears());
        }
        g.players[0].mana_pool.add(Color::Black, mana);
        let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(cast).is_ok(), ok, "{others} others, {mana} mana");
    }
    let mut g = pod(2);
    let ghoul = ready(&mut g, 0, catalog::diregraf_ghoul());
    cast(&mut g, catalog::risen_executioner(), None);
    assert_eq!(pt(&g, ghoul), (3, 3));
}

/// The creatures tapped are the cast's X; a tapped one can't pay again.
#[test]
fn burn_at_the_stake_counts_the_creatures_tapped() {
    let mut g = pod(3);
    let ids: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let before = g.players[2].life;
    announce(&mut g, 0, catalog::burn_at_the_stake(), Some(Target::Player(2)), Some(2));
    drain_stack(&mut g);
    assert_eq!(lives(&g)[2], before - 6);
    assert_eq!(ids.iter().filter(|&&id| g.battlefield_find(id).unwrap().tapped).count(), 2);
}

/// CR 615 — whose damage, and to whom: creatures' only, to you and your creatures; to
/// every player; anyone's, to every creature.
#[test]
fn cr_615_the_shields_ask_who_deals_and_who_takes() {
    // (bolt at a player, bolt at a bear, a prodigal's ping at each)
    for (def, bolt_me, bolt_bear, ping_me, ping_bear, ping_other) in [
        (catalog::eerie_interference(), true, true, false, false, true),
        (catalog::chameleon_blur(), true, true, false, true, false),
        (catalog::forfend(), true, false, true, false, true),
    ] {
        let name = def.name;
        let mut g = pod(3);
        let wall = ready(&mut g, 0, catalog::wall_of_stone());
        cast(&mut g, def, None);
        let hits = |g: &mut GameState, creature: bool, target: Target| -> bool {
            let before = (lives(g), g.battlefield_find(wall).unwrap().damage);
            if creature {
                let tim = ready(g, 1, catalog::prodigal_sorcerer());
                g.priority.player_with_priority = 1;
                g.perform_action(GameAction::ActivateAbility {
                    card_id: tim,
                    ability_index: 0,
                    target: Some(target),
                    additional_targets: vec![],
                    x_value: None,
                    mode: None,
                })
                .unwrap();
            } else {
                announce(g, 1, catalog::lightning_bolt(), Some(target), None);
            }
            drain_stack(g);
            before != (lives(g), g.battlefield_find(wall).unwrap().damage)
        };
        let got = [
            hits(&mut g, false, Target::Player(0)),
            hits(&mut g, false, Target::Permanent(wall)),
            hits(&mut g, true, Target::Player(0)),
            hits(&mut g, true, Target::Permanent(wall)),
            hits(&mut g, true, Target::Player(2)),
        ];
        assert_eq!(got, [bolt_me, bolt_bear, ping_me, ping_bear, ping_other], "{name}");
    }
}

#[test]
fn vexing_sphinx_discards_and_pays_out() {
    let mut g = pod(2);
    let sphinx = ready(&mut g, 0, catalog::vexing_sphinx());
    g.battlefield.iter_mut().find(|c| c.id == sphinx).unwrap().add_counters(CounterType::Age, 1);
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::grizzly_bears());
    }
    g.step = TurnStep::Untap;
    while g.step != TurnStep::Draw {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.battlefield_find(sphinx).unwrap().counter_count(CounterType::Age), 2);
    let hand = g.players[0].hand.len();
    assert_eq!(g.players[0].graveyard.len(), 2, "two age counters, two cards");
    announce(&mut g, 0, catalog::murder(), at(sphinx), None);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 2);
}

#[test]
fn brain_gorgers_can_be_bought_off() {
    for pays in [true, false] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Bool(false), DecisionAnswer::Bool(pays)]);
        let id = cast(&mut g, catalog::brain_gorgers(), None);
        assert_eq!(g.battlefield_find(id).is_some(), !pays);
        assert_eq!(g.battlefield_find(bear).is_some(), !pays);
    }
}

/// CR 712 — kept a Human by any one opponent's sacrifice, else a 3/3 flier.
#[test]
fn innocent_traveler_turns_when_nobody_pays() {
    for pays in [true, false] {
        let mut g = pod(3);
        ready(&mut g, 2, catalog::white_knight());
        let id = ready(&mut g, 0, catalog::innocent_traveler());
        // Seat 1 has no creature to sacrifice and isn't asked.
        script(&mut g, [DecisionAnswer::Bool(pays)]);
        g.step = TurnStep::Untap;
        while g.step != TurnStep::Draw {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let flies = g.computed_permanent(id).unwrap().keywords().contains(&Keyword::Flying);
        assert_eq!((flies, pt(&g, id)), if pays { (false, (1, 3)) } else { (true, (5, 3)) });
    }
}

#[test]
fn herald_of_anafenza_brings_a_warrior_with_each_outlast() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::herald_of_anafenza());
    flood(&mut g, 0);
    let (card_id, additional_targets) = (id, vec![]);
    g.perform_action(GameAction::ActivateAbility { card_id, ability_index: 0, target: None, additional_targets, x_value: None, mode: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, id), (2, 3));
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token && c.controller == 0).count(), 1);
}

/// Its own two counters are one placement: one counter comes off another creature.
#[test]
fn defiant_greatmaw_moves_the_pain_around() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    g.battlefield.iter_mut().find(|c| c.id == giant).unwrap().add_counters(CounterType::MinusOneMinusOne, 2);
    let id = g.add_card_to_hand(0, catalog::defiant_greatmaw());
    flood(&mut g, 0);
    g.players[0].wants_ui = true;
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    for target in [id, giant] {
        while g.pending_decision.is_none() && !g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        // The one legal target of the second trigger isn't asked for.
        if g.pending_decision.is_some() {
            g.submit_decision(DecisionAnswer::Target(Target::Permanent(target))).unwrap();
        }
    }
    drain_stack(&mut g);
    assert_eq!((pt(&g, id), pt(&g, giant)), ((2, 3), (2, 2)));
}

#[test]
fn invasion_of_kylem_pumps_and_its_warriors_grow_together() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::invasion_of_kylem(), None);
    assert_eq!(pt(&g, bear), (4, 2));
    let back = catalog::invasion_of_kylem().back_face.unwrap();
    cast(&mut g, (*back).clone(), None);
    let warriors: Vec<CardId> = g.battlefield.iter().filter(|c| c.is_token).map(|c| c.id).collect();
    for &w in &warriors {
        g.clear_sickness(w);
    }
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let attacks = warriors.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect();
    g.perform_action(GameAction::DeclareAttackers(attacks)).unwrap();
    drain_stack(&mut g);
    assert!(warriors.iter().all(|&w| pt(&g, w) == (4, 3)));
}

/// CR 608.2h — the countered spell is copied as it last was; without spell mastery, no
/// copy; a spell at your permanent isn't one "that targets you".
#[test]
fn cr_608_2h_psychic_rebuttal_copies_what_it_countered() {
    for mastery in [true, false] {
        let mut g = pod(3);
        for _ in 0..if mastery { 2 } else { 1 } {
            g.add_card_to_graveyard(0, catalog::lightning_bolt());
        }
        let bolt = announce(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)), None);
        script(&mut g, [DecisionAnswer::Bool(true), DecisionAnswer::Target(Target::Player(2))]);
        announce(&mut g, 0, catalog::psychic_rebuttal(), at(bolt), None);
        let before = lives(&g);
        drain_stack(&mut g);
        let lost: Vec<i32> = before.iter().zip(lives(&g)).map(|(b, a)| b - a).collect();
        assert_eq!(lost, [0, 0, if mastery { 3 } else { 0 }]);
        assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt));
    }
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), at(bear), None);
    let id = g.add_card_to_hand(0, catalog::psychic_rebuttal());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastSpell { card_id: id, target: at(bolt), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err());
}

#[test]
fn corruption_of_towashi_draws_once_a_turn() {
    let mut g = pod(2);
    cast(&mut g, catalog::corruption_of_towashi(), None);
    let egg = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    let hand = g.players[0].hand.len();
    script(&mut g, [DecisionAnswer::Bool(true)]);
    flood(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility { card_id: egg, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, egg), g.players[0].hand.len()), ((4, 4), hand + 1));
}

/// A spell sacrifices the Guardian, an ability doesn't.
#[test]
fn labyrinth_guardian_fears_spells_only() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::labyrinth_guardian());
    let tim = ready(&mut g, 0, catalog::prodigal_sorcerer());
    g.perform_action(GameAction::ActivateAbility { card_id: tim, ability_index: 0, target: at(id), additional_targets: vec![], x_value: None, mode: None })
        .unwrap();
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).is_some());
    cast(&mut g, catalog::giant_growth(), at(id));
    assert!(g.battlefield_find(id).is_none());
}

#[test]
fn hail_storm_hits_attackers_twice_as_hard() {
    let mut g = pod(2);
    let (attacker, theirs) = (ready(&mut g, 0, catalog::wall_of_stone()), ready(&mut g, 1, catalog::wall_of_stone()));
    g.attacking.push(Attack { attacker, target: AttackTarget::Player(1) });
    let before = lives(&g);
    announce(&mut g, 0, catalog::hail_storm(), None, None);
    drain_stack(&mut g);
    let damage = |id| g.battlefield_find(id).unwrap().damage;
    assert_eq!((damage(attacker), damage(theirs)), (3, 0));
    assert_eq!((before[0] - g.players[0].life, before[1] - g.players[1].life), (1, 0));
}

/// The Hydromorphs save a creature, not you; Mirror and Shell save you, not a creature.
#[test]
fn what_a_spell_must_target_is_read_narrowly() {
    for (def, saves_me, index) in [
        (catalog::hydromorph_guardian(), false, 0),
        (catalog::shell_of_the_last_kappa(), true, 0),
        (catalog::mirror_sheen(), true, 0),
    ] {
        for me in [true, false] {
            let mut g = pod(2);
            let bear = ready(&mut g, 0, catalog::grizzly_bears());
            let id = ready(&mut g, 0, def.clone());
            let bolt = announce(&mut g, 1, catalog::lightning_bolt(), if me { Some(Target::Player(0)) } else { at(bear) }, None);
            flood(&mut g, 0);
            g.priority.player_with_priority = 0;
            let act = GameAction::ActivateAbility { card_id: id, ability_index: index, target: at(bolt), additional_targets: vec![], x_value: None, mode: None };
            assert_eq!(g.perform_action(act).is_ok(), me == saves_me, "{} {me}", def.name);
        }
    }
}
