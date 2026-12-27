//! What a pod seat names, keeps and gives up when a card asks.

use crabomination::catalog;

use super::judge_kit::*;

/// CR 201.3 — what a pod bot names: a commander for a spell lock, a working ability (not a mana land) for a Needle.
#[test]
fn a_lock_names_what_it_would_lock() {
    let named = |def: fn() -> crabomination::card::CardDefinition| {
        let mut g = pod(3);
        g.seat_commanders(1, vec![catalog::sigarda_host_of_herons()]);
        ready(&mut g, 1, catalog::temple_garden());
        ready(&mut g, 1, catalog::temple_garden());
        hand(&mut g, 2, catalog::counterspell());
        ready(&mut g, 2, catalog::sol_ring());
        ready(&mut g, 2, catalog::prodigal_sorcerer());
        let id = cast(&mut g, def(), &[]);
        g.battlefield_find(id).unwrap().named_card.clone().unwrap_or_default()
    };
    for lock in [catalog::meddling_mage, catalog::nevermore, catalog::silverquill_silencer] {
        assert_eq!(named(lock), "Sigarda, Host of Herons");
    }
    assert_eq!(named(catalog::council_of_the_absolute), "Counterspell", "not a creature's name");
    for lock in [catalog::pithing_needle, catalog::phyrexian_revoker] {
        assert_eq!(named(lock), "Prodigal Sorcerer");
    }
    assert_eq!(named(catalog::gideons_intervention), "Prodigal Sorcerer");
}
