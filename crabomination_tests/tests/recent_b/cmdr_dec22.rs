//! `decks::cmdr_dec22` — EDHREC-ranked Commander cards no list had yet.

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
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 3);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn cast_x(g: &mut GameState, def: CardDefinition, target: Option<Target>, x: Option<u32>) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: x })
        .expect(name);
    drain_stack(g);
    id
}

fn cast(g: &mut GameState, def: CardDefinition, target: Option<Target>) -> CardId {
    cast_x(g, def, target, None)
}

fn destroy(g: &mut GameState, id: CardId, seat: usize) {
    let ctx = EffectContext::for_ability(id, seat, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn at(g: &mut GameState, step: TurnStep, seat: usize) {
    g.active_player_idx = seat;
    g.step = step;
    g.fire_step_triggers(step);
    drain_stack(g);
}

fn count(g: &GameState, seat: usize, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).count()
}

/// Savor the Moment: the extra turn is seat 0's and its untap step is skipped.
#[test]
fn savor_the_moment_skips_the_extra_untap() {
    let mut g = pod(3);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    g.battlefield_find_mut(ring).unwrap().tapped = true;
    cast(&mut g, catalog::savor_the_moment(), None);
    let turn = g.turn_number;
    while g.turn_number == turn || g.step == TurnStep::Untap {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.active_player_idx, 0, "an extra turn");
    assert!(g.battlefield_find(ring).unwrap().tapped, "no untap step");
}

/// Isildur's Fateful Strike: the destroyed creature's controller goes down to
/// four cards; a hand of three is untouched.
#[test]
fn isildurs_fateful_strike_trims_the_hand_to_four() {
    for (held, left) in [(7, 4), (3, 3)] {
        let mut g = pod(3);
        // A legendary instant needs a legendary creature (CR 205.4e).
        ready(&mut g, 0, catalog::muxus_goblin_grandee());
        let bear = ready(&mut g, 2, catalog::grizzly_bears());
        for _ in 0..held {
            g.add_card_to_hand(2, catalog::island());
        }
        cast(&mut g, catalog::isildurs_fateful_strike(), Some(Target::Permanent(bear)));
        assert!(g.battlefield_find(bear).is_none());
        assert_eq!(g.players[2].hand.len(), left);
        assert_eq!(g.exile.len(), held - left);
    }
}

/// Overwhelming Forces sweeps one opponent and draws per creature destroyed,
/// an indestructible one not counted.
#[test]
fn overwhelming_forces_draws_for_the_dead() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 1, catalog::darksteel_myr());
    let other = ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::overwhelming_forces(), Some(Target::Player(1)));
    assert_eq!(g.players[0].hand.len(), 2);
    assert_eq!(count(&g, 1, "Darksteel Myr"), 1);
    assert!(g.battlefield_find(other).is_some());
}

/// Dire-Strain Rampage: two basics for a destroyed land, one otherwise, for
/// the destroyed permanent's controller.
#[test]
fn dire_strain_rampage_pays_double_for_a_land() {
    for (def, basics) in [(catalog::island(), 2), (catalog::sol_ring(), 1)] {
        let mut g = pod(3);
        let hit = ready(&mut g, 1, def);
        let picks: Vec<_> = g.players[1].library.iter().take(basics).map(|c| c.id).collect();
        g.decider = Box::new(ScriptedDecider::new(picks.into_iter().map(|id| DecisionAnswer::Search(Some(id)))));
        cast(&mut g, catalog::dire_strain_rampage(), Some(Target::Permanent(hit)));
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == 1 && c.tapped).count(), basics);
    }
}

/// Illusions of Grandeur: +20 on entering, -20 whenever it leaves.
#[test]
fn illusions_of_grandeur_gives_and_takes_twenty() {
    let mut g = pod(2);
    let life = g.players[0].life;
    let ill = cast(&mut g, catalog::illusions_of_grandeur(), None);
    assert_eq!(g.players[0].life, life + 20);
    destroy(&mut g, ill, 0);
    assert_eq!(g.players[0].life, life);
}

/// Patient Rebuilding draws one per land among the three milled.
#[test]
fn patient_rebuilding_draws_per_land_milled() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::patient_rebuilding());
    for seat in [1, 2] {
        g.add_card_to_library(seat, catalog::grizzly_bears());
        g.players[seat].library.rotate_right(1);
    }
    at(&mut g, TurnStep::Upkeep, 0);
    assert_eq!(g.players[1].graveyard.len() + g.players[2].graveyard.len(), 3);
    assert_eq!(g.players[0].hand.len(), 2, "two Islands, one Bears");
}

/// Triceraton Commander: {X}{X} for 2 makes two Dinosaurs, pumped on attack.
#[test]
fn triceraton_commander_brings_x_soldiers() {
    let mut g = pod(2);
    let tri = cast_x(&mut g, catalog::triceraton_commander(), None, Some(2));
    assert_eq!(count(&g, 0, "Dinosaur Soldier"), 2);
    g.clear_sickness(tri);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![types::Attack {
        attacker: tri,
        target: types::AttackTarget::Player(1),
    }]))
    .expect("attack");
    drain_stack(&mut g);
    let dino = g.battlefield.iter().find(|c| c.definition.name == "Dinosaur Soldier").unwrap().id;
    let cp = g.computed_permanent(dino).unwrap();
    assert_eq!(cp.power, 3);
    assert!(cp.keywords().contains(&Keyword::Flying));
    assert_eq!(g.computed_permanent(tri).unwrap().power, 2);
}

/// Burn from Within strips indestructible from what it burns and exiles it.
#[test]
fn burn_from_within_exiles_an_indestructible() {
    let mut g = pod(2);
    let myr = ready(&mut g, 1, catalog::darksteel_myr());
    cast_x(&mut g, catalog::burn_from_within(), Some(Target::Permanent(myr)), Some(1));
    assert!(g.exile.iter().any(|c| c.id == myr));
}

/// Kederekt Leviathan bounces every other nonland permanent to its owner.
#[test]
fn kederekt_leviathan_sweeps_the_table() {
    let mut g = pod(3);
    let mine = ready(&mut g, 0, catalog::sol_ring());
    let theirs = ready(&mut g, 2, catalog::grizzly_bears());
    let land = ready(&mut g, 1, catalog::island());
    let lev = cast(&mut g, catalog::kederekt_leviathan(), None);
    assert!(g.battlefield_find(lev).is_some() && g.battlefield_find(land).is_some());
    assert!(g.players[0].hand.iter().any(|c| c.id == mine) && g.players[2].hand.iter().any(|c| c.id == theirs));
}

/// Dregscape Sliver gives another Sliver card unearth {2} (CR 702.84a).
#[test]
fn dregscape_sliver_unearths_slivers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dregscape_sliver());
    let lancer = g.add_card_to_graveyard(0, catalog::lancer_sliver());
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    flood(&mut g, 0);
    let unearth = |id| GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    assert!(!g.would_accept(unearth(bear)));
    g.perform_action(unearth(lancer)).expect("unearth");
    drain_stack(&mut g);
    let cp = g.computed_permanent(lancer).unwrap();
    assert!(cp.keywords().contains(&Keyword::Haste) && cp.keywords().contains(&Keyword::FirstStrike));
}

/// Quillspike eats a -1/-1 counter from any creature you control.
#[test]
fn quillspike_grows_on_minus_counters() {
    let mut g = pod(2);
    let q = ready(&mut g, 0, catalog::quillspike());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    g.battlefield_find_mut(giant).unwrap().add_counters(CounterType::MinusOneMinusOne, 1);
    g.players[0].mana_pool.add(Color::Green, 2);
    let eat = GameAction::ActivateAbility {
        card_id: q,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    g.perform_action(eat.clone()).expect("eat");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(q).unwrap().power, 4);
    assert_eq!(g.computed_permanent(giant).unwrap().power, 3);
    assert!(!g.would_accept(eat), "no counter left");
}

/// Sanguine Sacrament goes under its owner's library.
#[test]
fn sanguine_sacrament_returns_to_the_bottom() {
    let mut g = pod(2);
    let life = g.players[0].life;
    let id = cast_x(&mut g, catalog::sanguine_sacrament(), None, Some(3));
    assert_eq!(g.players[0].life, life + 6);
    assert_eq!(g.players[0].library.last().unwrap().id, id);
}

/// Caravan Vigil: a creature death this turn offers the battlefield.
#[test]
fn caravan_vigil_with_morbid_ramps() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear, 1);
    let isle = g.players[0].library[0].id;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Search(Some(isle))]));
    cast(&mut g, catalog::caravan_vigil(), None);
    assert!(g.battlefield_find(isle).is_some_and(|c| !c.tapped));
}

/// Anathemancer counts the target's nonbasic lands only.
#[test]
fn anathemancer_punishes_nonbasics() {
    let mut g = pod(2);
    for def in [catalog::ballroom(), catalog::crypt_of_the_eternals(), catalog::island()] {
        ready(&mut g, 1, def);
    }
    let life = g.players[1].life;
    cast(&mut g, catalog::anathemancer(), None);
    assert_eq!(g.players[1].life, life - 2);
}

/// Boneclub Berserker: +2/+0 per other Goblin of yours, none for itself.
#[test]
fn boneclub_berserker_counts_other_goblins() {
    let mut g = pod(2);
    let bone = ready(&mut g, 0, catalog::boneclub_berserker());
    ready(&mut g, 0, catalog::gristle_glutton());
    ready(&mut g, 1, catalog::gristle_glutton());
    let cp = g.computed_permanent(bone).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4));
}

/// Nightmare Sower listens only on opponents' turns.
#[test]
fn nightmare_sower_works_on_opposing_turns() {
    for active in [0, 1] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::nightmare_sower());
        let giant = ready(&mut g, 1, catalog::hill_giant());
        g.active_player_idx = active;
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(Target::Permanent(giant))]));
        cast(&mut g, catalog::lightning_bolt(), Some(Target::Player(1)));
        let c = g.battlefield_find(giant).unwrap().counter_count(CounterType::MinusOneMinusOne);
        assert_eq!(c, active as u32);
    }
}

/// Deluge of the Dead makes a Zombie only from an exiled creature card.
#[test]
fn deluge_of_the_dead_wants_creature_cards() {
    let mut g = pod(2);
    let back = catalog::invasion_of_innistrad().back_face.unwrap();
    let deluge = ready(&mut g, 0, *back);
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let bolt = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    for (id, zombies) in [(bolt, 0), (bear, 1)] {
        flood(&mut g, 0);
        g.perform_action(GameAction::ActivateAbility {
            card_id: deluge,
            ability_index: 0,
            target: Some(Target::Permanent(id)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("exile");
        drain_stack(&mut g);
        assert_eq!(count(&g, 0, "Zombie"), zombies);
    }
}

/// Gristle Glutton: blight 1 is paid up front; an empty hand draws nothing.
#[test]
fn gristle_glutton_rummages_for_blight() {
    let mut g = pod(2);
    let gob = ready(&mut g, 0, catalog::gristle_glutton());
    g.perform_action(GameAction::ActivateAbility {
        card_id: gob,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("blight");
    assert_eq!(g.battlefield_find(gob).unwrap().counter_count(CounterType::MinusOneMinusOne), 1);
    drain_stack(&mut g);
    assert!(g.players[0].hand.is_empty());
}

// ── decks::cmdr_dec22_b ─────────────────────────────────────────────────────

fn swing(g: &mut GameState, id: CardId, defender: usize) {
    g.clear_sickness(id);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![types::Attack {
        attacker: id,
        target: types::AttackTarget::Player(defender),
    }]))
    .expect("attack");
    drain_stack(g);
}

/// Kjeldoran Outpost (CR 614.1c): a Plains is sacrificed for it, or it goes to
/// the graveyard.
#[test]
fn kjeldoran_outpost_costs_a_plains() {
    for plains in [true, false] {
        let mut g = pod(2);
        let p = plains.then(|| ready(&mut g, 0, catalog::plains()));
        let post = g.add_card_to_hand(0, catalog::kjeldoran_outpost());
        g.perform_action(GameAction::PlayLand(post)).expect("land");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(post).is_some(), plains);
        assert!(p.is_none_or(|p| g.battlefield_find(p).is_none()));
        assert_eq!(g.players[0].graveyard.len(), 1);
    }
}

/// Sludge Titan takes one creature and one land from the five it mills — on
/// entering and on attacking.
#[test]
fn sludge_titan_digs_twice() {
    let mut g = pod(2);
    g.players[0].library.clear();
    for _ in 0..2 {
        for def in [catalog::grizzly_bears(), catalog::hill_giant(), catalog::forest(), catalog::island(), catalog::sol_ring()]
        {
            g.add_card_to_library(0, def);
        }
    }
    let ids = |g: &GameState| -> Vec<CardId> { g.players[0].library.iter().map(|c| c.id).collect() };
    let lib = ids(&g);
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Cards(vec![lib[1]]),
        DecisionAnswer::Cards(vec![lib[2]]),
        DecisionAnswer::Cards(vec![lib[5]]),
        DecisionAnswer::Cards(vec![lib[8]]),
    ]));
    let titan = cast(&mut g, catalog::sludge_titan(), None);
    let hand = |g: &GameState| -> Vec<CardId> { g.players[0].hand.iter().map(|c| c.id).collect() };
    assert_eq!(hand(&g), [lib[1], lib[2]]);
    swing(&mut g, titan, 1);
    assert_eq!(hand(&g), [lib[1], lib[2], lib[5], lib[8]]);
}

/// Shadowborn Demon wants a creature each upkeep until six creature cards are
/// in your graveyard.
#[test]
fn shadowborn_demon_eats_until_six_are_buried() {
    for (buried, survives) in [(5, false), (6, true)] {
        let mut g = pod(2);
        let demon = ready(&mut g, 0, catalog::shadowborn_demon());
        for _ in 0..buried {
            g.add_card_to_graveyard(0, catalog::grizzly_bears());
        }
        at(&mut g, TurnStep::Upkeep, 0);
        assert_eq!(g.battlefield_find(demon).is_some(), survives);
    }
}

/// Darkheart Sliver's grant reaches every player's Slivers, and the life goes
/// to whoever sacrifices.
#[test]
fn darkheart_sliver_feeds_every_sliver_player() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::darkheart_sliver());
    let theirs = ready(&mut g, 1, catalog::lancer_sliver());
    let life = g.players[1].life;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: theirs,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("sacrifice");
    drain_stack(&mut g);
    assert!(g.battlefield_find(theirs).is_none());
    assert_eq!(g.players[1].life, life + 3);
}

/// Into the Wilds puts a land from the top onto the battlefield, and leaves a
/// nonland where it was.
#[test]
fn into_the_wilds_takes_lands_only() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::into_the_wilds());
    let top = g.players[0].library[0].id;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(top))]));
    at(&mut g, TurnStep::Upkeep, 0);
    assert!(g.battlefield_find(top).is_some());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    g.players[0].library.rotate_right(1);
    at(&mut g, TurnStep::Upkeep, 0);
    assert_eq!(g.players[0].library[0].id, bear);
}

/// You Meet in a Tavern takes every creature card among the five.
#[test]
fn you_meet_in_a_tavern_forms_a_party() {
    let mut g = pod(2);
    let party: Vec<CardId> = (0..2).map(|_| g.add_card_to_library(0, catalog::grizzly_bears())).collect();
    g.players[0].library.rotate_right(2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(party.clone())]));
    let id = g.add_card_to_hand(0, catalog::you_meet_in_a_tavern());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: Some(0),
        x_value: None,
    })
    .expect("tavern");
    drain_stack(&mut g);
    assert!(party.iter().all(|p| g.players[0].hand.iter().any(|c| c.id == *p)));
    assert_eq!(g.players[0].library.len(), 10);
}

/// Momo's Heist borrows the artifact until the next end step, when it is
/// sacrificed into its owner's graveyard.
#[test]
fn momos_heist_sacrifices_the_loot() {
    let mut g = pod(3);
    let ring = ready(&mut g, 2, catalog::sol_ring());
    g.battlefield_find_mut(ring).unwrap().tapped = true;
    cast(&mut g, catalog::momos_heist(), Some(Target::Permanent(ring)));
    let c = g.battlefield_find(ring).unwrap();
    assert!(c.controller == 0 && !c.tapped);
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(g.players[2].graveyard.iter().any(|c| c.id == ring));
}

/// Emancipation Angel alone returns itself: "a permanent you control".
#[test]
fn emancipation_angel_alone_returns_itself() {
    let mut g = pod(2);
    let angel = cast(&mut g, catalog::emancipation_angel(), None);
    assert!(g.players[0].hand.iter().any(|c| c.id == angel));
}

/// Vampire Scrivener watches both life directions, on its controller's turn.
#[test]
fn vampire_scrivener_grows_on_your_turn_only() {
    for (active, counters) in [(0, 2), (1, 0)] {
        let mut g = pod(2);
        let vamp = ready(&mut g, 0, catalog::vampire_scrivener());
        g.active_player_idx = active;
        for fx in [
            Effect::GainLife { who: Selector::You, amount: crabomination::effect::Value::ONE },
            Effect::LoseLife { who: Selector::You, amount: crabomination::effect::Value::ONE },
        ] {
            let ev = g.resolve_effect(&fx, &EffectContext::for_ability(vamp, 0, None)).unwrap();
            g.dispatch_triggers_for_events(&ev);
            drain_stack(&mut g);
        }
        assert_eq!(g.battlefield_find(vamp).unwrap().counter_count(CounterType::PlusOnePlusOne), counters);
    }
}

/// Pyramid of the Pantheon's second ability wakes at three brick counters.
#[test]
fn pyramid_of_the_pantheon_needs_three_bricks() {
    let mut g = pod(2);
    let pyr = ready(&mut g, 0, catalog::pyramid_of_the_pantheon());
    let big = GameAction::ActivateAbility {
        card_id: pyr,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    g.battlefield_find_mut(pyr).unwrap().add_counters(CounterType::Brick, 2);
    assert!(!g.would_accept(big.clone()));
    g.battlefield_find_mut(pyr).unwrap().add_counters(CounterType::Brick, 1);
    g.perform_action(big).expect("three");
    assert_eq!(g.players[0].mana_pool.total(), 3);
}

/// Hivestone makes your creatures Slivers, so Lancer Sliver's grant finds them.
#[test]
fn hivestone_recruits_for_the_hive() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hivestone());
    ready(&mut g, 0, catalog::lancer_sliver());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let strikes = |g: &GameState, id| g.computed_permanent(id).unwrap().keywords().contains(&Keyword::FirstStrike);
    assert!(strikes(&g, bear) && !strikes(&g, theirs));
}

/// Storm the Seedcore: "up to four" lets it be cast for the keywords alone, and
/// named targets split the four counters.
#[test]
fn storm_the_seedcore_works_with_and_without_targets() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let plus = |g: &GameState| g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
    cast(&mut g, catalog::storm_the_seedcore(), None);
    assert_eq!(plus(&g), 0);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Trample));
    cast(&mut g, catalog::storm_the_seedcore(), Some(Target::Permanent(bear)));
    assert_eq!(plus(&g), 4);
}

/// CR 608.2h — "if it wasn't cast" reads the permanent as it last existed:
/// Preston, the Vanisher copies neither a cast creature that dies on arrival
/// under an opposing Elesh Norn nor a commander cast from the command zone
/// (bug fix, 6-seat pod 32774 game 1333). One put onto the battlefield is
/// copied.
#[test]
fn cr_608_2h_preston_reads_a_dead_arrival_as_cast() {
    let copies = |norn: bool, from_command: bool| {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::preston_the_vanisher());
        if norn {
            ready(&mut g, 2, catalog::elesh_norn_grand_cenobite());
        }
        if from_command {
            let cmd = g.seat_commanders(0, vec![catalog::hill_giant()])[0];
            flood(&mut g, 0);
            g.perform_action(GameAction::CastFromCommandZone {
                card_id: cmd,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
                alternative: false,
                pitch_card: None,
            })
            .expect("commander");
            drain_stack(&mut g);
        } else {
            cast(&mut g, catalog::grizzly_bears(), None);
        }
        g.players[0].tokens_created_this_turn
    };
    assert_eq!(copies(false, false), 0);
    assert_eq!(copies(true, false), 0, "cast, though it died on arrival");
    assert_eq!(copies(false, true), 0, "cast from the command zone");
}

// ── decks::cmdr_dec22_c ───────────────────────────────────────

fn activate(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

/// The Borderposts cost {1} and a returned basic; a nonbasic can't be returned.
#[test]
fn borderposts_swap_for_a_basic() {
    for post in [catalog::fieldmist_borderpost, catalog::firewild_borderpost, catalog::wildfield_borderpost] {
        for (land, ok) in [(catalog::island(), true), (catalog::command_tower(), false)] {
            let mut g = pod(3);
            let land = ready(&mut g, 0, land);
            let id = g.add_card_to_hand(0, post());
            g.players[0].mana_pool.add_colorless(1);
            let cast = g.perform_action(GameAction::CastSpellAlternative {
                card_id: id,
                pitch_card: None,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            });
            assert_eq!(cast.is_ok(), ok);
            drain_stack(&mut g);
            assert_eq!(g.battlefield_find(id).is_some_and(|c| c.tapped), ok);
            assert_eq!(g.players[0].hand.iter().any(|c| c.id == land), ok);
        }
    }
}

/// The land Auras hand their land's controller the mana ability.
#[test]
fn land_auras_grant_a_mana_ability() {
    for (def, made) in [(catalog::sheltered_aerie(), 2), (catalog::urban_utopia(), 1)] {
        let mut g = pod(2);
        let land = ready(&mut g, 0, catalog::forest());
        cast(&mut g, def, Some(Target::Permanent(land)));
        g.players[0].mana_pool = Default::default();
        g.perform_action(GameAction::ActivateAbility {
            card_id: land,
            ability_index: 1,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("granted ability");
        assert_eq!(g.players[0].mana_pool.total(), made);
    }
}

/// "All Sliver creatures" reaches every player's; "Sliver creatures you
/// control" only yours.
#[test]
fn slivers_share_across_the_table_or_not() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::synchronous_sliver());
    ready(&mut g, 0, catalog::battle_sliver());
    let theirs = ready(&mut g, 1, catalog::screeching_sliver());
    let c = g.computed_permanent(theirs).unwrap();
    assert!(c.keywords().contains(&Keyword::Vigilance));
    assert_eq!(c.power, 1);
}

/// Mindlash Sliver: any Sliver is sacrificed for one card from every hand.
#[test]
fn mindlash_sliver_empties_every_hand_by_one() {
    let mut g = pod(3);
    let mindlash = ready(&mut g, 0, catalog::mindlash_sliver());
    for seat in 0..3 {
        g.add_card_to_hand(seat, catalog::island());
    }
    let own = g.battlefield_find(mindlash).unwrap().definition.activated_abilities.len();
    assert!(activate(&mut g, mindlash, own, None));
    assert!((0..3).all(|s| g.players[s].hand.is_empty()));
    assert!(g.battlefield_find(mindlash).is_none());
}

/// Death Wind shrinks by the X paid, as Crater's Claws burns for X — plus 2
/// beside a creature with power 4 or greater.
#[test]
fn x_spells_read_the_x_paid() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast_x(&mut g, catalog::death_wind(), Some(Target::Permanent(giant)), Some(2));
    let c = g.computed_permanent(giant).unwrap();
    assert_eq!((c.power, c.toughness), (1, 1));
    let life = g.players[1].life;
    cast_x(&mut g, catalog::craters_claws(), Some(Target::Player(1)), Some(3));
    assert_eq!(g.players[1].life, life - 3);
    ready(&mut g, 0, catalog::golden_bear());
    cast_x(&mut g, catalog::craters_claws(), Some(Target::Player(1)), Some(3));
    assert_eq!(g.players[1].life, life - 8);
}

/// Ferocious attackers grow only beside a creature with power 4 or greater.
#[test]
fn ferocious_attackers_need_a_big_friend() {
    use crabomination::game::types::{Attack, AttackTarget};
    for (def, base, grown) in [(catalog::heir_of_the_wilds(), 2, 3), (catalog::ornery_dilophosaur(), 2, 4)] {
        for friend in [false, true] {
            let mut g = pod(3);
            let id = ready(&mut g, 0, def.clone());
            if friend {
                ready(&mut g, 0, catalog::golden_bear());
            }
            g.step = TurnStep::DeclareAttackers;
            g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: id, target: AttackTarget::Player(2) }]))
                .expect("attack");
            drain_stack(&mut g);
            assert_eq!(g.computed_permanent(id).unwrap().power, if friend { grown } else { base });
        }
    }
}

/// Ashenmoor Liege pumps a black and red creature twice, and the opponent who
/// targets it — not another one — loses 4 life.
#[test]
fn ashenmoor_liege_punishes_the_player_who_targets_it() {
    let mut g = pod(3);
    let liege = ready(&mut g, 0, catalog::ashenmoor_liege());
    let imp = ready(&mut g, 0, catalog::blight_keeper());
    assert_eq!(g.computed_permanent(imp).unwrap().power, 2);
    let lives: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    let giant = g.add_card_to_hand(2, catalog::giant_growth());
    flood(&mut g, 2);
    g.priority.player_with_priority = 2;
    g.perform_action(GameAction::CastSpell {
        card_id: giant,
        target: Some(Target::Permanent(liege)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    let now: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    assert_eq!(now, [lives[0], lives[1], lives[2] - 4]);
}

/// Temporary Lockdown takes every cheap nonland permanent, tokens and its own
/// controller's included, until it leaves.
#[test]
fn temporary_lockdown_holds_the_cheap_permanents() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 2, catalog::hill_giant());
    ready(&mut g, 2, catalog::island());
    let lock = cast(&mut g, catalog::temporary_lockdown(), None);
    assert_eq!(count(&g, 0, "Sol Ring") + count(&g, 1, "Grizzly Bears"), 0);
    assert_eq!(count(&g, 2, "Hill Giant") + count(&g, 2, "Island"), 2);
    destroy(&mut g, lock, 0);
    assert_eq!(count(&g, 0, "Sol Ring") + count(&g, 1, "Grizzly Bears"), 2);
}

/// Tectonic Rift grounds the nonflyers, not a flyer.
#[test]
fn tectonic_rift_stops_ground_blockers() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::island());
    let attacker = ready(&mut g, 0, catalog::grizzly_bears());
    let ground = ready(&mut g, 1, catalog::hill_giant());
    let flyer = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::tectonic_rift(), Some(Target::Permanent(land)));
    assert!(g.battlefield_find(land).is_none());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }])).expect("attack");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(!g.would_accept(GameAction::DeclareBlockers(vec![(ground, attacker)])));
    assert!(g.would_accept(GameAction::DeclareBlockers(vec![(flyer, attacker)])));
}

/// Keldon Megaliths fires only with an empty hand.
#[test]
fn keldon_megaliths_is_hellbent() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::keldon_megaliths());
    let life = g.players[1].life;
    let held = g.add_card_to_hand(0, catalog::island());
    assert!(!activate(&mut g, land, 1, Some(Target::Player(1))));
    g.players[0].hand.retain(|c| c.id != held);
    assert!(activate(&mut g, land, 1, Some(Target::Player(1))));
    assert_eq!(g.players[1].life, life - 1);
}

/// Kor Blademaster shares double strike with equipped Warriors only.
#[test]
fn kor_blademaster_arms_equipped_warriors() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kor_blademaster());
    let warrior = ready(&mut g, 0, catalog::heir_of_the_wilds());
    let hood = ready(&mut g, 0, catalog::executioners_hood());
    let ds = |g: &GameState| g.computed_permanent(warrior).unwrap().keywords().contains(&Keyword::DoubleStrike);
    assert!(!ds(&g));
    g.battlefield_find_mut(hood).unwrap().attached_to = Some(warrior);
    assert!(ds(&g));
}

// ── decks::cmdr_dec22_d ───────────────────────────────────────

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    use crabomination::game::types::{Attack, AttackTarget};
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(seat) }]))
        .expect("attack");
    drain_stack(g);
}

fn has(g: &GameState, id: CardId, k: Keyword) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&k)
}

/// "Each opponent" riders reach the whole table, once each; the gains don't
/// scale with it.
#[test]
fn small_drains_hit_every_opponent_once() {
    for (def, dies, gained) in [
        (catalog::infectious_horror(), false, 0),
        (catalog::blistergrub(), true, 0),
        (catalog::nocturnal_feeder(), true, 2),
    ] {
        let mut g = pod(4);
        let id = ready(&mut g, 0, def);
        let life = g.players[0].life;
        if dies {
            destroy(&mut g, id, 0);
        } else {
            attack(&mut g, id, 1);
        }
        assert!((1..4).all(|s| g.players[s].life == life - 2));
        assert_eq!(g.players[0].life, life + gained);
    }
}

/// Swathcutter Giant sweeps the defending player's creatures only.
#[test]
fn swathcutter_giant_burns_the_defenders_side() {
    let mut g = pod(3);
    let giant = ready(&mut g, 0, catalog::swathcutter_giant());
    let hit = ready(&mut g, 2, catalog::zephyr_sprite());
    let spared = ready(&mut g, 1, catalog::zephyr_sprite());
    attack(&mut g, giant, 2);
    assert!(g.battlefield_find(hit).is_none());
    assert!(g.battlefield_find(spared).is_some());
}

/// Falconer Adept's Bird is tapped and attacking the same player.
#[test]
fn falconer_adepts_bird_joins_the_attack() {
    let mut g = pod(3);
    let adept = ready(&mut g, 0, catalog::falconer_adept());
    attack(&mut g, adept, 2);
    let bird = g.battlefield.iter().find(|c| c.is_token).expect("a Bird");
    assert!(bird.tapped && bird.definition.keywords.contains(&Keyword::Flying));
    assert!(g.attacking.iter().any(|a| a.attacker == bird.id));
}

/// Blood Burglar's lifelink is there on its controller's turn only.
#[test]
fn blood_burglar_drinks_on_your_turn() {
    let mut g = pod(2);
    let vamp = ready(&mut g, 0, catalog::blood_burglar());
    assert!(has(&g, vamp, Keyword::Lifelink));
    g.active_player_idx = 1;
    assert!(!has(&g, vamp, Keyword::Lifelink));
}

/// Mistmeadow Council costs {1} less beside a Kithkin.
#[test]
fn mistmeadow_council_is_cheaper_among_kithkin() {
    for (kithkin, ok) in [(false, false), (true, true)] {
        let mut g = pod(2);
        if kithkin {
            ready(&mut g, 0, catalog::timid_shieldbearer());
        }
        let id = g.add_card_to_hand(0, catalog::mistmeadow_council());
        g.players[0].mana_pool.add(Color::Green, 4);
        let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.would_accept(cast), ok);
    }
}

/// Ghitu Journeymage needs another Wizard — it doesn't count itself, and an
/// opponent's doesn't count.
#[test]
fn ghitu_journeymage_wants_a_second_wizard() {
    for (seat, burned) in [(None, 0), (Some(1), 0), (Some(0), 2)] {
        let mut g = pod(3);
        if let Some(s) = seat {
            ready(&mut g, s, catalog::blinding_mage());
        }
        let life = g.players[2].life;
        cast(&mut g, catalog::ghitu_journeymage(), None);
        assert_eq!(life - g.players[2].life, burned);
    }
}

/// Snubhorn Sentry gets +3/+0 with ten permanents, and keeps it after (CR
/// 702.131c).
#[test]
fn snubhorn_sentry_ascends() {
    let mut g = pod(2);
    let sentry = cast(&mut g, catalog::snubhorn_sentry(), None);
    assert_eq!(g.computed_permanent(sentry).unwrap().power, 0);
    let lands: Vec<CardId> = (0..8).map(|_| ready(&mut g, 0, catalog::island())).collect();
    cast(&mut g, catalog::zephyr_sprite(), None);
    assert_eq!(g.computed_permanent(sentry).unwrap().power, 3);
    destroy(&mut g, lands[0], 0);
    assert_eq!(g.computed_permanent(sentry).unwrap().power, 3);
}

/// Consume the Meek beats a regeneration shield and spares mana value 4.
#[test]
fn consume_the_meek_ignores_regeneration() {
    let mut g = pod(2);
    let wall = ready(&mut g, 0, catalog::wall_of_bone());
    assert!(activate(&mut g, wall, 0, None));
    let big = ready(&mut g, 1, catalog::living_wall());
    cast(&mut g, catalog::consume_the_meek(), None);
    assert!(g.battlefield_find(wall).is_none());
    assert!(g.battlefield_find(big).is_some());
}

/// Hideous End finds the controller of the creature it destroys.
#[test]
fn hideous_end_bills_the_controller() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    let life = g.players[2].life;
    cast(&mut g, catalog::hideous_end(), Some(Target::Permanent(bear)));
    assert!(g.battlefield_find(bear).is_none());
    assert_eq!(g.players[2].life, life - 2);
    assert_eq!(g.players[1].life, life);
}

/// Deal Gone Bad takes a creature and a player.
#[test]
fn deal_gone_bad_takes_two_targets() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::deal_gone_bad());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![Target::Player(2)],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none());
    assert_eq!(g.players[2].graveyard.len(), 3);
}

/// Implement of Examination draws twice off its own sacrifice.
#[test]
fn implement_of_examination_pays_twice() {
    let mut g = pod(2);
    let imp = ready(&mut g, 0, catalog::implement_of_examination());
    assert!(activate(&mut g, imp, 0, None));
    assert_eq!(g.players[0].hand.len(), 2);
}

/// Oath of the Ancient Wood hears itself and your other enchantments, not an
/// opponent's.
#[test]
fn oath_of_the_ancient_wood_hears_your_enchantments() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let n = |g: &GameState| g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true); 3]));
    cast(&mut g, catalog::oath_of_the_ancient_wood(), None);
    assert_eq!(n(&g), 1);
    cast(&mut g, catalog::oakenform(), Some(Target::Permanent(bear)));
    assert_eq!(n(&g), 2);
}

/// Goblin Glory Chaser has menace only once renowned.
#[test]
fn goblin_glory_chaser_turns_menacing() {
    let mut g = pod(2);
    let gob = ready(&mut g, 0, catalog::goblin_glory_chaser());
    assert!(!has(&g, gob, Keyword::Menace));
    attack(&mut g, gob, 1);
    while g.battlefield_find(gob).unwrap().counter_count(CounterType::PlusOnePlusOne) == 0 {
        g.perform_action(GameAction::PassPriority).expect("pass");
        assert!(g.step != TurnStep::End, "renown never triggered");
    }
    assert!(has(&g, gob, Keyword::Menace));
}
