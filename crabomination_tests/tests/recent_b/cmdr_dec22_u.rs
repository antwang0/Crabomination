//! `decks::cmdr_dec22_u` — Commander cards, the hard leftovers.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector, Value};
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

fn life(g: &GameState, seat: usize) -> i32 {
    g.players[seat].life
}

fn end_step(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(g);
}

fn upkeep(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(g);
}

#[test]
fn drain_life_gains_no_more_than_was_there() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = hand(&mut g, 0, catalog::drain_life());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(perm(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: Some(4),
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, bear));
    assert_eq!(life(&g, 0), 22, "a 2/2 is worth 2 life to four damage");
    let id = hand(&mut g, 0, catalog::drain_life());
    flood(&mut g, 0);
    g.players[1].life = 30;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: Some(4),
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (26, 26));
}

#[test]
fn torment_of_venom_offers_its_controller_the_way_out() {
    let mut g = pod(3);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::torment_of_venom(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (3, 1));
    assert_eq!(life(&g, 2), 20, "only the creature's controller pays");
}

#[test]
fn lithoform_blight_leaves_a_colorless_and_a_painful_tap() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::lithoform_blight(), &[perm(land)]);
    let c = g.computed_permanent(land).unwrap();
    assert!(c.subtypes().land_types.is_empty());
    assert_eq!(g.effective_mana_abilities(land).len(), 2);
}

#[test]
fn wake_to_slaughter_splits_two_dead_creatures() {
    let mut g = pod(3);
    let small = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let big = g.add_card_to_graveyard(0, catalog::craw_wurm());
    cast(&mut g, catalog::wake_to_slaughter(), &[perm(small), perm(big)]);
    let (kept, back) = if in_hand(&g, 0, small) { (small, big) } else { (big, small) };
    assert!(in_hand(&g, 0, kept) && on_board(&g, back));
    assert!(has(&g, back, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(!on_board(&g, back) && !in_graveyard(&g, 0, back), "exiled at the end step");
}

#[test]
fn split_the_spoils_returns_one_pile_and_bins_the_other() {
    let mut g = pod(3);
    let ids: Vec<_> = (0..4).map(|_| g.add_card_to_graveyard(0, catalog::grizzly_bears())).collect();
    let targets: Vec<_> = ids.iter().map(|&i| perm(i)).collect();
    cast(&mut g, catalog::split_the_spoils(), &targets);
    let (hand, grave) = (
        ids.iter().filter(|&&i| in_hand(&g, 0, i)).count(),
        ids.iter().filter(|&&i| in_graveyard(&g, 0, i)).count(),
    );
    assert_eq!(hand + grave, 4, "none stays in exile");
}

#[test]
fn flameblade_angel_answers_the_dealers_controller() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::flameblade_angel());
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]);
    for target in [Target::Player(0), perm(mine)] {
        let bolt = hand(&mut g, 2, catalog::lightning_bolt());
        flood(&mut g, 2);
        g.priority.player_with_priority = 2;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(target),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
    }
    assert_eq!((life(&g, 1), life(&g, 2)), (20, 18));
}

#[test]
fn beckoning_will_o_wisp_pumps_attackers_of_the_chosen_player_only() {
    let mut g = pod(3);
    let wisp = ready(&mut g, 0, catalog::beckoning_will_o_wisp());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(wisp).unwrap().chosen_player = Some(2);
    attack(&mut g, bear, 1);
    assert_eq!(pt(&g, bear), (2, 2));
    let mut g = pod(3);
    let wisp = ready(&mut g, 0, catalog::beckoning_will_o_wisp());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(wisp).unwrap().chosen_player = Some(2);
    attack(&mut g, bear, 2);
    assert_eq!(pt(&g, bear), (3, 2));
}

#[test]
fn hezrou_shrinks_every_blocker_once_a_combat() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hezrou());
    let mine: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::craw_wurm())).collect();
    let theirs: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::craw_wurm())).collect();
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(
        mine.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect(),
    ))
    .unwrap();
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(theirs[0], mine[0]), (theirs[1], mine[1])])).unwrap();
    drain_stack(&mut g);
    assert!(theirs.iter().all(|&b| pt(&g, b) == (5, 3)), "one trigger for the pair of blocked attackers");
}

#[test]
fn retched_wretch_returns_blank_only_with_a_counter() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::retched_wretch());
    g.battlefield_find_mut(id).unwrap().add_counters(CounterType::MinusOneMinusOne, 1);
    destroy(&mut g, id);
    assert!(on_board(&g, id));
    // The one that came back has no abilities, so its next counter saves nothing.
    g.battlefield_find_mut(id).unwrap().add_counters(CounterType::MinusOneMinusOne, 1);
    destroy(&mut g, id);
    assert!(in_graveyard(&g, 0, id));
}

#[test]
fn oath_of_lim_dul_asks_once_per_life() {
    let mut g = pod(2);
    let oath = ready(&mut g, 0, catalog::oath_of_lim_dul());
    let lands: Vec<_> = (0..4).map(|_| ready(&mut g, 0, catalog::swamp())).collect();
    let ctx = EffectContext::for_ability(oath, 0, None);
    let ev = g.resolve_effect(&Effect::LoseLife { who: Selector::You, amount: Value::Const(3) }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(on_board(&g, oath));
    assert_eq!(lands.iter().filter(|&&l| on_board(&g, l)).count(), 1, "an empty hand sacrifices three");
}

#[test]
fn withering_wisps_counts_its_snow_swamps() {
    let mut g = pod(3);
    let wisps = ready(&mut g, 0, catalog::withering_wisps());
    ready(&mut g, 0, catalog::swamp());
    assert!(!activate(&mut g, wisps, 0, &[]), "a plain Swamp allows none");
    ready(&mut g, 0, catalog::snow_covered_swamp());
    assert!(activate(&mut g, wisps, 0, &[]));
    assert!(!activate(&mut g, wisps, 0, &[]));
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (19, 19, 19));
    end_step(&mut g, 1);
    assert!(!on_board(&g, wisps), "any end step without creatures");
}

#[test]
fn countryside_crusher_digs_through_lands_and_grows() {
    let mut g = pod(2);
    g.players[0].library.clear();
    for def in [catalog::island(), catalog::island(), catalog::grizzly_bears(), catalog::island()] {
        g.add_card_to_library(0, def);
    }
    let id = ready(&mut g, 0, catalog::countryside_crusher());
    let lands_on_top =
        g.players[0].library.iter().take_while(|c| c.definition.is_land()).count();
    upkeep(&mut g, 0);
    assert_eq!(p1p1(&g, id) as usize, lands_on_top);
    assert_eq!(g.players[0].graveyard.len(), lands_on_top);
    assert_eq!(g.players[0].library.len(), 4 - lands_on_top);
}

#[test]
fn watchers_of_the_dead_leave_each_opponent_two_cards() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::watchers_of_the_dead());
    for seat in 0..3 {
        for _ in 0..4 {
            g.add_card_to_graveyard(seat, catalog::grizzly_bears());
        }
    }
    assert!(activate(&mut g, id, 0, &[]));
    let left: Vec<_> = g.players.iter().map(|p| p.graveyard.len()).collect();
    assert_eq!(left, [4, 2, 2]);
}

#[test]
fn guardian_of_the_ages_wakes_when_you_are_attacked() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::guardian_of_the_ages());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(0),
    }]))
    .unwrap();
    drain_stack(&mut g);
    assert!(!has(&g, id, Keyword::Defender) && has(&g, id, Keyword::Trample));
}

#[test]
fn soldevi_digger_recycles_the_top_graveyard_card() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::soldevi_digger());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let top = g.add_card_to_graveyard(0, catalog::craw_wurm());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(g.players[0].library.last().map(|c| c.id), Some(top));
}

#[test]
fn initiates_of_the_ebon_hand_burn_out_on_the_fourth_use() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::initiates_of_the_ebon_hand());
    for _ in 0..3 {
        assert!(activate(&mut g, id, 0, &[]));
    }
    end_step(&mut g, 0);
    assert!(on_board(&g, id));
    assert!(activate(&mut g, id, 0, &[]));
    end_step(&mut g, 0);
    assert!(!on_board(&g, id));
}

#[test]
fn flame_channeler_transforms_then_banks() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::flame_channeler());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(pt(&g, id), (3, 3));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::Flame), 1);
}

#[test]
fn to_the_slaughter_takes_one_of_each_under_delirium() {
    let mut g = pod(3);
    let creature = ready(&mut g, 1, catalog::grizzly_bears());
    let walker = ready(&mut g, 1, catalog::nicol_bolas_the_deceiver());
    cast(&mut g, catalog::to_the_slaughter(), &[Target::Player(1)]);
    assert_eq!([creature, walker].iter().filter(|&&c| on_board(&g, c)).count(), 1);
    let mut g = pod(3);
    let creature = ready(&mut g, 1, catalog::grizzly_bears());
    let walker = ready(&mut g, 1, catalog::nicol_bolas_the_deceiver());
    for def in [catalog::island(), catalog::grizzly_bears(), catalog::lightning_bolt(), catalog::divination()] {
        g.add_card_to_graveyard(0, def);
    }
    cast(&mut g, catalog::to_the_slaughter(), &[Target::Player(1)]);
    assert!(!on_board(&g, creature) && !on_board(&g, walker));
}

#[test]
fn aggravate_marks_only_what_it_damaged() {
    let mut g = pod(3);
    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    let other = ready(&mut g, 2, catalog::craw_wurm());
    cast(&mut g, catalog::aggravate(), &[Target::Player(1)]);
    assert!(has(&g, theirs, Keyword::MustAttack));
    assert!(!has(&g, other, Keyword::MustAttack));
}

#[test]
fn cerebral_eruption_hits_one_opponent_and_a_land_brings_it_back() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[1].library.clear();
    g.add_card_to_library(1, catalog::craw_wurm());
    let spell = cast(&mut g, catalog::cerebral_eruption(), &[Target::Player(1)]);
    assert_eq!((life(&g, 1), life(&g, 2)), (14, 20));
    assert!(in_graveyard(&g, 1, bear) && in_graveyard(&g, 0, spell));
    let spell = cast(&mut g, catalog::cerebral_eruption(), &[Target::Player(2)]);
    assert!(in_hand(&g, 0, spell), "seat 2's top card is an Island");
}

#[test]
fn corpseweft_doubles_the_cards_it_ate() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::corpseweft());
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    flood(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: Some(2),
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    let horror = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!(pt(&g, horror), (4, 4));
    assert!(g.battlefield_find(horror).unwrap().tapped);
    assert_eq!(g.players[0].graveyard.len(), 1);
}

#[test]
fn invasive_surgery_exiles_namesakes_only_under_delirium() {
    for delirious in [false, true] {
        let mut g = pod(2);
        let copy = g.add_card_to_graveyard(1, catalog::divination());
        if delirious {
            for def in [catalog::island(), catalog::grizzly_bears(), catalog::lightning_bolt(), catalog::divination()] {
                g.add_card_to_graveyard(0, def);
            }
        }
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
        cast(&mut g, catalog::invasive_surgery(), &[perm(spell)]);
        assert_eq!(in_graveyard(&g, 1, copy), !delirious);
    }
}

#[test]
fn nullhide_ferox_lets_anyone_blank_it() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::nullhide_ferox());
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    let try_bolt = |g: &mut GameState| {
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!try_bolt(&mut g));
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(!has(&g, id, Keyword::Hexproof));
    assert!(try_bolt(&mut g), "its own lock is one of the abilities it lost");
}

#[test]
fn ice_cage_melts_when_the_creature_is_targeted() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let cage = cast(&mut g, catalog::ice_cage(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::CantBlock));
    cast(&mut g, catalog::updraft(), &[perm(bear)]);
    assert!(!on_board(&g, cage));
}

#[test]
fn sage_eye_avengers_compares_power_on_resolution() {
    for (def, leaves) in [(catalog::grizzly_bears(), true), (catalog::craw_wurm(), false)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::sage_eye_avengers());
        let target = ready(&mut g, 1, def);
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        attack(&mut g, id, 1);
        assert_eq!(!on_board(&g, target), leaves);
    }
}

#[test]
fn sandstalker_moloch_needs_an_opponents_blue_or_black_spell() {
    let mut g = pod(3);
    let before = g.players[0].library.len();
    enters(&mut g, catalog::sandstalker_moloch());
    assert_eq!(g.players[0].hand.len(), 0);
    assert_eq!(g.players[0].library.len(), before);
}

#[test]
fn woodcaller_automaton_shares_its_size_with_a_land() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    enters(&mut g, catalog::woodcaller_automaton());
    assert_eq!(pt(&g, land), (8, 8));
    assert!(has(&g, land, Keyword::Haste));
}

#[test]
fn lost_in_the_woods_pulls_the_attacker_out_on_a_forest() {
    for (top, removed) in [(catalog::forest(), true), (catalog::island(), false)] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::lost_in_the_woods());
        g.players[0].library.clear();
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.players[0].library.clear();
        let card = g.add_card_to_library(0, top);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.active_player_idx = 1;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: bear,
            target: AttackTarget::Player(0),
        }]))
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(g.attacking().iter().any(|a| a.attacker == bear), !removed);
        assert_eq!(g.players[0].library.last().map(|c| c.id), Some(card));
    }
}

#[test]
fn maestros_ascendancy_casts_once_for_a_creature_and_exiles_the_spell() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::maestros_ascendancy());
    let fodder: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let bolts: Vec<_> = (0..2).map(|_| g.add_card_to_graveyard(0, catalog::lightning_bolt())).collect();
    let mut go = |id| {
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastSpell {
                card_id: id,
                target: Some(Target::Player(1)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        drain_stack(&mut g);
        ok
    };
    assert!(go(bolts[0]));
    assert!(!go(bolts[1]), "once during each of your turns");
    assert_eq!(fodder.iter().filter(|&&c| on_board(&g, c)).count(), 1);
    assert_eq!(life(&g, 1), 17);
    assert!(g.exile.iter().any(|c| c.id == bolts[0]), "exiled, not binned");
}
