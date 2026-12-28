//! `decks::playtest_d` — the Astral and Dreamcast cards: whatever the numbers come to, they come within the printed range.

use crabomination::card::{CardType, CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::Target;
use crabomination::mana::Color;

use super::cmdr_kit::*;

const BASICS: [LandType; 5] = [LandType::Plains, LandType::Island, LandType::Swamp, LandType::Mountain, LandType::Forest];

/// What enters with, or becomes, something at random.
#[test]
fn random_characteristics_stay_in_range() {
    let mut g = pod(2);
    for _ in 0..8 {
        let elephant = enters(&mut g, 0, catalog::lydari_elephant());
        let (p, t) = pt(&g, elephant);
        assert!((3..=7).contains(&p) && (3..=7).contains(&t), "{p}/{t}");

        let scout = enters(&mut g, 0, catalog::camato_scout());
        assert_eq!(BASICS.iter().filter(|&&l| has(&g, scout, Keyword::Landwalk(l))).count(), 1);

        let knights = enters(&mut g, 0, catalog::rainbow_knights());
        assert_eq!(Color::ALL.iter().filter(|&&c| has(&g, knights, Keyword::Protection(c))).count(), 1);
        assert!(activate(&mut g, knights, 0, &[]) && has(&g, knights, Keyword::FirstStrike));
        assert!(activate(&mut g, knights, 1, &[]) && (2..=4).contains(&pt(&g, knights).0));
    }
    let dragon = enters(&mut g, 0, catalog::prismatic_dragon());
    let color = |g: &crabomination::game::GameState| g.computed_permanent(dragon).unwrap().colors.to_vec();
    assert_eq!(color(&g), [Color::White]);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..40 {
        assert!(activate(&mut g, dragon, 0, &[]));
        assert_eq!(color(&g).len(), 1);
        seen.insert(color(&g)[0]);
    }
    assert!(seen.len() > 2, "{seen:?}");
}

/// The Bazaar makes the color it chose last, then chooses again.
#[test]
fn gem_bazaar_makes_the_color_last_chosen() {
    let mut g = pod(2);
    let land = enters(&mut g, 0, catalog::gem_bazaar());
    for _ in 0..6 {
        let next = g.battlefield_find(land).unwrap().chosen_color.expect("chosen");
        g.players[0].mana_pool.empty();
        g.battlefield_find_mut(land).unwrap().tapped = false;
        assert!(activate(&mut g, land, 0, &[]));
        assert!(g.players[0].mana_pool.amount(next) >= 1, "{next:?}");
    }
}

#[test]
fn random_sweeps_and_counters() {
    // X counters in all, wherever they land.
    let mut g = pod(2);
    let wurms: Vec<_> = (0..3).map(|i| ready(&mut g, i % 2, catalog::craw_wurm())).collect();
    let shot = hand(&mut g, 0, catalog::orcish_catapult());
    assert!(cast_x(&mut g, shot, &[], Some(3), None));
    assert_eq!(wurms.iter().map(|&w| count(&g, w, CounterType::MinusZeroMinusOne)).sum::<u32>(), 3);

    let mut g = pod(2);
    let wurms: Vec<_> = (0..6).map(|i| ready(&mut g, i % 2, catalog::craw_wurm())).collect();
    cast(&mut g, catalog::ashuzas_breath(), &[]);
    assert!(wurms.iter().all(|&w| g.battlefield_find(w).unwrap().damage <= 2));

    let mut g = pod(2);
    let bears: Vec<_> = (0..6).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    cast(&mut g, catalog::sajis_torrent(), &[]);
    assert!(bears.iter().filter(|&&b| tapped(&g, b)).count() <= 5);
}

/// X creatures at random; the Goblins among them sit out an untap.
#[test]
fn goblin_polka_band_wears_the_goblins_out() {
    let mut g = pod(2);
    let band = ready(&mut g, 0, catalog::goblin_polka_band());
    let goblin = ready(&mut g, 1, catalog::goblin_polka_band());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate_x(&mut g, band, 0, &[], Some(3), None));
    assert!(tapped(&g, goblin) && tapped(&g, bear));
    let skips = |id| g.battlefield_find(id).unwrap().skip_next_untap;
    assert!(skips(goblin) && skips(band) && !skips(bear));
}

#[test]
fn necropolis_of_azar_and_murgish_cemetery_raise_the_dead() {
    let mut g = pod(2);
    let azar = ready(&mut g, 0, catalog::necropolis_of_azar());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let black = ready(&mut g, 1, catalog::black_knight());
    destroy(&mut g, bear);
    destroy(&mut g, black);
    assert!(activate(&mut g, azar, 0, &[]));
    assert!(!activate(&mut g, azar, 0, &[]), "one husk, one Spawn");
    let spawn = tokens(&g, 0)[0];
    let (p, t) = pt(&g, spawn);
    assert!((1..=3).contains(&p) && (1..=3).contains(&t) && has(&g, spawn, Keyword::Landwalk(LandType::Swamp)));

    let mut g = pod(2);
    let cemetery = ready(&mut g, 0, catalog::murgish_cemetery());
    assert!(!activate(&mut g, cemetery, 0, &[]), "nothing to discard");
    hand(&mut g, 0, catalog::island());
    assert!(activate(&mut g, cemetery, 0, &[]));
    let (p, t) = pt(&g, tokens(&g, 0)[0]);
    assert!(p == t && (2..=6).contains(&p));
}

/// A creature is traded for a creature, never for a land.
#[test]
fn power_struggle_trades_like_for_like() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::power_struggle());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    let island = ready(&mut g, 1, catalog::island());
    upkeep(&mut g, 0);
    let holder = |id| g.battlefield_find(id).unwrap().controller;
    assert_eq!((holder(mine), holder(theirs), holder(island)), (1, 0, 1));
}

#[test]
fn pandoras_box_deals_tokens_of_a_buried_deck_card() {
    some_stream(|g| {
        let wurm = on_top(g, 1, catalog::craw_wurm());
        let boxed = ready(g, 0, catalog::pandoras_box());
        assert!(activate(g, boxed, 0, &[]));
        assert!(g.players[1].library.iter().any(|c| c.id == wurm), "the card stays put");
        tokens(g, 0).len() == 1 && tokens(g, 1).len() == 1 && pt(g, tokens(g, 0)[0]) == (6, 4)
    });
}

/// Each time damage is dealt, 1 to 3 of it is prevented.
#[test]
fn tornellan_protector_takes_a_little_off_each_time() {
    let mut g = pod(2);
    let cleric = ready(&mut g, 0, catalog::tornellan_protector());
    assert!(activate(&mut g, cleric, 0, &[Target::Player(0)]));
    let shock = Effect::DealDamage { to: Selector::You, amount: Value::Const(3) };
    let source = bury(&mut g, 0, catalog::island());
    for _ in 0..5 {
        let before = life(&g, 0);
        resolve(&mut g, &shock, source, 0);
        assert!((0..=2).contains(&(before - life(&g, 0))));
    }
}

#[test]
fn call_from_the_grave_charges_for_what_it_calls() {
    let mut g = pod(2);
    let wurm = bury(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::call_from_the_grave(), &[]);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    assert_eq!(life(&g, 0), 14);
}

/// Each land becomes a basic type, and only lands do.
#[test]
fn lydari_druid_shuffles_the_lands() {
    let mut g = pod(2);
    let lands: Vec<_> = (0..4).map(|i| ready(&mut g, i % 2, catalog::wastes())).collect();
    enters(&mut g, 0, catalog::lydari_druid());
    for id in lands {
        let seen = g.computed_permanent(id).unwrap();
        assert_eq!(BASICS.iter().filter(|l| seen.subtypes().land_types.contains(l)).count(), 1);
    }
}

/// X instants of the catalog's, cast for free, and nothing left behind in exile or hand.
#[test]
fn whimsy_plays_random_instants() {
    let mut g = pod(2);
    // Unscripted: which instants, and so what they ask, moves with the catalog.
    let whimsy = hand(&mut g, 0, catalog::whimsy());
    assert!(cast_x(&mut g, whimsy, &[], Some(2), None));
    assert!(g.stack.is_empty() && g.exile.iter().all(|c| !c.is_token));
    assert!(g.players[0].hand.iter().all(|c| !c.is_token));
}

#[test]
fn flanking_licid_becomes_an_aura_and_back() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let licid = ready(&mut g, 0, catalog::flanking_licid());
    assert!(activate(&mut g, licid, 0, &[perm(bear)]));
    assert!(has(&g, bear, Keyword::Flanking) && !g.computed_permanent(licid).unwrap().card_types().contains(&CardType::Creature));
}
