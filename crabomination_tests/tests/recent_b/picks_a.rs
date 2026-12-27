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

/// CR 712.8a — a modal card played as its back is its front again in the graveyard, through a save as well.
#[test]
fn a_land_played_as_a_back_face_is_saved_as_one() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::hydroelectric_specimen());
    g.battlefield_find_mut(id).unwrap().play_back_face();
    let mut back: crabomination::game::GameState = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!(back.battlefield_find(id).unwrap().definition.name, "Hydroelectric Laboratory");
    destroy(&mut back, id);
    let card = back.players[0].graveyard.iter().find(|c| c.id == id).expect("in the graveyard");
    assert_eq!(card.definition.name, "Hydroelectric Specimen");
}
