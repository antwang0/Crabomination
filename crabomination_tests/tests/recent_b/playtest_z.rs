//! `decks/playtest_z.rs`.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;

use super::judge_kit::*;

#[test]
fn a_temple_of_khonshu_and_no_dimension() {
    let mut g = pod(2);
    let temple = enters(&mut g, 0, catalog::temple_of_khonshu());
    assert!(tapped(&g, temple));
    g.battlefield_find_mut(temple).unwrap().tapped = false;
    g.players[0].mana_pool.empty();
    assert!(activate(&mut g, temple, 1, &[]));
}

#[test]
fn a_land_station_far_from_home() {
    let mut g = pod(2);
    g.add_card_to_sideboard(0, catalog::plains());
    let had = cards(&g, 0);
    let station = cast(&mut g, catalog::land_station(), &[]);
    assert_eq!(cards(&g, 0), had + 1);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::forest());
    }
    ready(&mut g, 0, catalog::command_tower());
    put(&mut g, station, CounterType::Charge, 9);
    settle(&mut g);
    assert!(!g.computed_permanent(station).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    put(&mut g, station, CounterType::Charge, 1);
    assert_eq!(pt(&g, station), (3, 3));
    assert!(has(&g, station, Keyword::Flying));
}
