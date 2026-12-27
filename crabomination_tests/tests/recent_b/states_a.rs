//! What a permanent has been through, and the same thing done another way: found by `meta_sweep` `sized`, `shut`, `ways` and their kin.

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::effect::{Duration, Effect, Perpetual, Selector, Value};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::{Color, ManaPool};

use super::cmdr_kit::*;

/// CR 613.4: a perpetual +1/+1 is over whatever set the base size, before it or after it.
#[test]
fn a_perpetual_boost_is_over_a_base_size() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let grow = |p, t| Effect::Perpetually {
        what: Selector::This,
        change: Box::new(Perpetual { pump: Some((Value::Const(p), Value::Const(t))), ..Default::default() }),
    };
    resolve(&mut g, &grow(1, 2), bear, 0);
    assert_eq!(pt(&g, bear), (3, 4));
    let frog = Effect::SetBasePT { what: Selector::This, power: Value::ONE, toughness: Value::ONE, duration: Duration::EndOfTurn };
    resolve(&mut g, &frog, bear, 0);
    assert_eq!(pt(&g, bear), (2, 3));
    resolve(&mut g, &grow(1, 0), bear, 0);
    assert_eq!(pt(&g, bear), (3, 3));
    // "Has base power and toughness 5/5", perpetually, is under what it got before.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &grow(1, 2), bear, 0);
    let five = Perpetual { base_pt: Some((Value::Const(5), Value::Const(5))), ..Default::default() };
    resolve(&mut g, &Effect::Perpetually { what: Selector::This, change: Box::new(five) }, bear, 0);
    assert_eq!(pt(&g, bear), (6, 7));
}

/// CR 702.29e: typecycling is cycling. Stabilizer stops it, Fluctuator and New Perspectives pay for it, and it is a card cycled this turn.
#[test]
fn landcycling_is_cycling() {
    // Whether an Eternal Dragon ({2}: Plainscycling) is cycled off this much mana, with this in play.
    let cycled = |with: Option<fn() -> crabomination::card::CardDefinition>, mana: u32| {
        let mut g = pod(2);
        if let Some(d) = with { ready(&mut g, 0, d()); }
        g.add_card_to_library(0, catalog::plains());
        let dragon = hand(&mut g, 0, catalog::eternal_dragon());
        for _ in 0..7 { hand(&mut g, 0, catalog::grizzly_bears()); }
        g.players[0].mana_pool = ManaPool::default();
        g.players[0].mana_pool.add(Color::Red, mana);
        let ok = g.perform_action(GameAction::Landcycle { card_id: dragon }).is_ok();
        drain_stack(&mut g);
        assert_eq!(g.players[0].cards_cycled_this_turn, u32::from(ok));
        assert_eq!(in_graveyard(&g, 0, dragon), ok);
        ok
    };
    assert!(cycled(None, 2) && !cycled(None, 0));
    assert!(!cycled(Some(catalog::stabilizer), 2));
    assert!(cycled(Some(catalog::fluctuator), 0));
    assert!(cycled(Some(catalog::new_perspectives), 0));
}

/// CR 118.12: cards exiled to pay a cost, or out of a graveyard or library by whatever path, were put into exile from there.
#[test]
fn a_card_exiled_to_pay_a_cost_was_put_into_exile() {
    // Seat 0 exiles a creature card out of its graveyard: Dread Rider's cost.
    let paid = |watcher: crabomination::card::CardDefinition| {
        let mut g = pod(2);
        for _ in 0..6 { g.add_card_to_library(0, catalog::plains()); }
        let w = enters(&mut g, 0, watcher);
        let rider = ready(&mut g, 0, catalog::dread_rider());
        bury(&mut g, 0, catalog::grizzly_bears());
        let (hand, size) = (cards(&g, 0), pt(&g, w));
        assert!(activate(&mut g, rider, 0, &[crabomination::game::types::Target::Player(1)]));
        drain_stack(&mut g);
        (cards(&g, 0) - hand, pt(&g, w).0 - size.0)
    };
    assert_eq!(paid(catalog::ketramose_the_new_dawn()).0, 1);
    assert_eq!(paid(catalog::laelia_the_blade_reforged()).1, 1);
    assert_eq!(paid(catalog::rakshasa_vizier()).1, 1);
    assert_eq!(paid(catalog::stonebinders_familiar()).1, 1);
}

/// "Whenever a card is put into exile from anywhere": a spell exiled off the stack, a card off the library, each once.
#[test]
fn whatever_goes_into_exile_the_war_doctor_hears() {
    let mut g = pod(2);
    let doctor = enters(&mut g, 0, catalog::the_war_doctor());
    let ticks = |g: &GameState| count(g, doctor, CounterType::Time);
    // Think Twice, flashed back: exiled as it leaves the stack.
    let twice = bury(&mut g, 0, catalog::think_twice());
    for c in Color::ALL { g.players[0].mana_pool.add(c, 8); }
    for _ in 0..12 { g.add_card_to_library(0, catalog::plains()); }
    g.perform_action(GameAction::CastFlashback { card_id: twice, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, twice));
    assert_eq!(ticks(&g), 1);
    // Demonic Consultation: the six are one batch, what is dug through after them is in it too.
    cast(&mut g, catalog::demonic_consultation(), &[]);
    assert_eq!(ticks(&g), 2);
    // Swords to Plowshares: one creature, one counter.
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::swords_to_plowshares(), &[perm(bear)]);
    assert_eq!(ticks(&g), 3);
}

/// CR 400.7 / 603.6c: "put into exile from the battlefield" isn't "from the graveyard".
#[test]
fn a_god_eternal_exiled_from_a_graveyard_stays_there() {
    let mut g = pod(2);
    let kefnet = bury(&mut g, 0, catalog::god_eternal_kefnet());
    let all = Effect::Exile { what: Selector::ExactObjects(vec![kefnet]) };
    let stone = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes(), yes()]);
    resolve(&mut g, &all, stone, 1);
    drain_stack(&mut g);
    assert!(exiled(&g, kefnet));
}
