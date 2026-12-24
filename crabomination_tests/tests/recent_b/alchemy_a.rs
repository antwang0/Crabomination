//! `decks::alchemy_a` — Arena's plain cards, "the starting player", and seek (CR 701.52).

use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::types::TurnStep;
use crabomination::game::GameState;

use super::cmdr_kit::*;

/// Names in seat `s`'s hand.
fn held(g: &GameState, s: usize) -> Vec<&'static str> {
    g.players[s].hand.iter().map(|c| c.definition.name).collect()
}

fn shelve(g: &mut GameState, s: usize, defs: Vec<CardDefinition>) {
    for d in defs {
        g.add_card_to_library(s, d);
    }
}

/// CR 701.52 — a seek takes a random matching card without a reveal or a shuffle, and finds nothing when none matches.
#[test]
fn cr_701_52_seek_takes_only_what_matches() {
    for (def, fit, name) in [
        (catalog::skyshroud_lookout(), catalog::llanowar_elves(), "Llanowar Elves"),
        (catalog::hollowhenge_wrangler(), catalog::forest(), "Island"),
    ] {
        let mut g = pod(2);
        if name != "Island" {
            shelve(&mut g, 0, vec![catalog::grizzly_bears(), fit]);
        }
        let before = g.players[0].library.len();
        enters(&mut g, 0, def);
        assert_eq!((held(&g, 0), g.players[0].library.len()), (vec![name], before - 1));
    }
    let mut g = pod(2);
    enters(&mut g, 0, catalog::skyshroud_lookout());
    assert!(held(&g, 0).is_empty(), "no Elf to find");
}

/// A seek keyed on a number: mana value equal to it, at most it, under it.
#[test]
fn a_seek_reads_its_number_as_it_resolves() {
    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::serra_angel(), catalog::grizzly_bears(), catalog::llanowar_elves()]);
    ready(&mut g, 0, catalog::cabaretti_revels());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(named(&g, "Llanowar Elves"), 1, "lesser than the Bears' 2");
    assert_eq!(named(&g, "Serra Angel"), 0);

    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::serra_angel(), catalog::craw_wurm()]);
    for _ in 0..5 {
        ready(&mut g, 0, catalog::forest());
    }
    let wolf = ready(&mut g, 0, catalog::geistpack_alpha());
    destroy(&mut g, wolf);
    assert_eq!(held(&g, 0), ["Serra Angel"], "mana value 5, five lands");

    // Crucias's lesser half asks for less than what was discarded; the dearest under the cap for Cerise.
    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::llanowar_elves(), catalog::grizzly_bears(), catalog::serra_angel()]);
    ready(&mut g, 0, catalog::cerise_slayer_of_fear());
    g.players[0].life_gained_this_turn = 3;
    until(&mut g, 0, TurnStep::PostCombatMain);
    drain_all(&mut g);
    assert_eq!(held(&g, 0), ["Grizzly Bears"], "the highest of 3 or less");
}

fn drain_all(g: &mut GameState) {
    crabomination::game::drain_stack(g);
}

/// Sought cards that go back: Arius at the next end step, Perilous Iteration at the end of *your* next turn.
#[test]
fn sought_cards_are_discarded_when_they_said() {
    let mut g = pod(2);
    g.players[0].library.clear();
    shelve(&mut g, 0, vec![catalog::llanowar_elves(), catalog::serra_angel()]);
    cast(&mut g, catalog::perilous_iteration(), &[]);
    assert_eq!(cards(&g, 0), 2);
    end_step(&mut g, 0);
    assert_eq!(cards(&g, 0), 2, "not this turn's");

    let mut g = pod(2);
    let arius = ready(&mut g, 0, catalog::arius_flyby_trawler());
    assert!(attack(&mut g, arius, 1));
    drain_all(&mut g);
    assert_eq!(held(&g, 0), ["Island"]);
    end_step(&mut g, 0);
    assert_eq!((cards(&g, 0), pt(&g, arius)), (0, (2, 2)), "the discard grew it");
}

/// "Whenever you seek one or more cards" hears a batch once.
#[test]
fn vexyr_and_val_hear_a_seek() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vexyr_ich_tekiks_heir());
    ready(&mut g, 0, catalog::val_marooned_surveyor());
    let life = life(&g, 1);
    cast(&mut g, catalog::choice_of_fortunes(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1, "two cards, one seek");
    assert_eq!(super::cmdr_kit::life(&g, 1), life - 2);
}

/// CR 103.1 — "if you weren't the starting player".
#[test]
fn cr_103_1_the_starting_player_misses_the_bonus() {
    for first in [0, 1] {
        let mut g = pod(2);
        g.starting_player = first;
        let prey = ready(&mut g, 1, catalog::serra_angel());
        let before = life(&g, 0);
        cast(&mut g, catalog::radiant_smite(), &[perm(prey)]);
        assert!(!on_board(&g, prey));
        assert_eq!(life(&g, 0) - before, 4 * first as i32);

        let land = enters(&mut g, 0, catalog::potential_horizon());
        assert_eq!(tapped(&g, land), first == 0);

        let prey = ready(&mut g, 1, catalog::grizzly_bears());
        cast(&mut g, catalog::cindercone_smite(), &[perm(prey)]);
        assert_eq!(named(&g, "Treasure"), first);
    }
}

/// CR 101.2 / 514.2 — damage stays on the opponents' creatures only.
#[test]
fn uthgardt_fury_keeps_damage_on_their_creatures() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::patient_zero());
    let theirs = ready(&mut g, 1, catalog::serra_angel());
    let mine = ready(&mut g, 0, catalog::serra_angel());
    for id in [theirs, mine] {
        g.battlefield_find_mut(id).unwrap().damage = 2;
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(theirs).unwrap().damage, 2);
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 0);
}

#[test]
fn cards_that_count() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::avoided_stairwurm());
    assert_eq!(pt(&g, wurm), (5, 5));
    shelve(&mut g, 0, vec![catalog::grizzly_bears(), catalog::serra_angel()]);
    assert_eq!(pt(&g, wurm), (3, 3));

    let a = ready(&mut g, 0, catalog::baloth_packhunter());
    let b = enters(&mut g, 0, catalog::baloth_packhunter());
    assert_eq!((pt(&g, a), pt(&g, b)), ((5, 5), (3, 3)));

    bury(&mut g, 0, catalog::compound_fracture());
    let bear = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::compound_fracture(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (2, 2));

    let priest = ready(&mut g, 0, catalog::hallowed_priest());
    enters(&mut g, 0, catalog::angel_of_mercy());
    assert_eq!(pt(&g, priest), (2, 2));
}

#[test]
fn welcome_the_darkness_sets_life_and_ends_life_gain() {
    let mut g = pod(2);
    let card = hand(&mut g, 0, catalog::welcome_the_darkness());
    assert!(cast_x(&mut g, card, &[], Some(3), None));
    assert_eq!((cards(&g, 0), life(&g, 0)), (3, 3));
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (3, 3));
    enters(&mut g, 0, catalog::angel_of_mercy());
    assert_eq!(life(&g, 0), 3);
}

#[test]
fn seeks_on_a_board() {
    // Spawning Pod: one mana value up, and a Phyrexian.
    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::hill_giant(), catalog::craw_wurm()]);
    let podlike = ready(&mut g, 0, catalog::spawning_pod());
    ready(&mut g, 0, catalog::grizzly_bears());
    shelve(&mut g, 0, vec![catalog::gnarled_mass()]);
    assert!(activate(&mut g, podlike, 0, &[]));
    assert_eq!(named(&g, "Gnarled Mass"), 1);

    // Darkstar Banisher: its owner seeks a card of a type it had.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    shelve(&mut g, 1, vec![catalog::hill_giant()]);
    let bat = enters(&mut g, 0, catalog::darkstar_banisher());
    assert!(exiled(&g, bear));
    destroy(&mut g, bat);
    assert_eq!(held(&g, 1), ["Hill Giant"]);

    // Anguished Recollection: neither shares a type with the discard.
    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::hill_giant()]);
    hand(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::anguished_recollection(), &[]);
    assert_eq!(held(&g, 0), ["Island", "Island"]);

    // Inquisitor Captain: one in, one back.
    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::grizzly_bears(); 20]);
    let before = g.players[0].library.len();
    cast(&mut g, catalog::inquisitor_captain(), &[]);
    assert_eq!((named(&g, "Grizzly Bears"), g.players[0].library.len()), (1, before - 1));
}

#[test]
fn gates_seek_once() {
    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::grizzly_bears(), catalog::hill_giant()]);
    let gate = ready(&mut g, 0, catalog::gate_to_the_citadel());
    assert!(activate(&mut g, gate, 1, &[]));
    assert_eq!(cards(&g, 0), 1);
    g.battlefield_find_mut(gate).unwrap().tapped = false;
    assert!(!activate(&mut g, gate, 1, &[]), "only once");
}

#[test]
fn kindred_denial_reads_the_spell_it_counters() {
    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::hill_giant(), catalog::gnarled_mass(), catalog::craw_wurm()]);
    g.priority.player_with_priority = 1;
    g.active_player_idx = 1;
    flood(&mut g, 1);
    let spell = hand(&mut g, 1, catalog::craw_wurm());
    g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: spell,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    cast(&mut g, catalog::kindred_denial(), &[perm(spell)]);
    assert!(in_graveyard(&g, 1, spell));
    assert_eq!(held(&g, 0), ["Craw Wurm"]);
}

#[test]
fn chomping_mastasaur_throws_what_it_discards() {
    let mut g = pod(2);
    hand(&mut g, 0, catalog::serra_angel());
    let before = life(&g, 1);
    enters(&mut g, 0, catalog::chomping_mastasaur());
    assert_eq!(life(&g, 1), before - 5);
}

#[test]
fn solitary_defiance_minds_the_count() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::solitary_defiance());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(has(&g, bear, Keyword::Vigilance));
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!has(&g, bear, Keyword::Vigilance));
}

#[test]
fn glistening_extractor_counts_down() {
    let mut g = pod(2);
    shelve(&mut g, 0, vec![catalog::hill_giant(); 2]);
    let art = enters(&mut g, 0, catalog::glistening_extractor());
    assert_eq!(count(&g, art, CounterType::Oil), 4);
    upkeep(&mut g, 0);
    assert_eq!((held(&g, 0), count(&g, art, CounterType::Oil)), (vec!["Hill Giant"], 3));
}

/// CR 614.1a — Saiba Syphoner is shuffled in instead of dying; a discarded one is only discarded.
#[test]
fn cr_614_1a_saiba_syphoner_never_dies() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_artist());
    let ninja = ready(&mut g, 0, catalog::saiba_syphoner());
    let before = g.players[0].library.len();
    destroy(&mut g, ninja);
    assert_eq!((g.players[0].library.len(), life(&g, 0)), (before + 1, 20), "no death to hear");
    assert!(!in_graveyard(&g, 0, ninja));
}
