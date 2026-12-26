//! Judge questions, twenty-fifth part: sweeping the table, and fetching from the deck.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn all(g: &GameState, ids: &[CardId], there: bool) -> bool {
    ids.iter().all(|&i| on_board(g, i) == there)
}

#[test]
fn cr_202_3_what_a_ratchet_bomb_at_zero_takes() {
    // Tokens, an X creature, a manland (a land), the back of a transformed card (its front's mana value).
    let mut g = pod(2);
    let bomb = ready(&mut g, 0, catalog::ratchet_bomb());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let ballista = ready(&mut g, 1, catalog::walking_ballista());
    plus(&mut g, ballista, 2);
    let memnite = ready(&mut g, 1, catalog::memnite());
    let forest = ready(&mut g, 1, catalog::forest());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(activate(&mut g, bomb, 1, &[]));
    assert_eq!(tokens(&g, 0).len(), 0);
    assert!(all(&g, &[ballista, memnite], false) && all(&g, &[forest, elf], true));
}

#[test]
fn cr_702_44_explosives_count_colors() {
    let mut g = pod(2);
    let ee = hand(&mut g, 0, catalog::engineered_explosives());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: ee, target: None, additional_targets: vec![], mode: None, x_value: Some(3) }).unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, ee, CounterType::Charge), 2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, ee, 0, &[]));
    assert!(!on_board(&g, bear) && on_board(&g, angel));
}

#[test]
fn cr_701_8_oblivion_with_a_fate_counter() {
    let mut g = pod(2);
    let stone = ready(&mut g, 0, catalog::oblivion_stone());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let forest = ready(&mut g, 1, catalog::forest());
    assert!(activate(&mut g, stone, 0, &[perm(angel)]));
    g.battlefield_find_mut(stone).unwrap().tapped = false;
    assert!(activate(&mut g, stone, 1, &[]));
    assert!(all(&g, &[angel, forest], true) && all(&g, &[bear, stone], false));
    assert_eq!(count(&g, angel, CounterType::Fate), 0);
}

#[test]
fn cr_701_17_all_is_dust_is_a_sacrifice() {
    let mut g = pod(2);
    let god = ready(&mut g, 1, catalog::blightsteel_colossus());
    let avacyn = ready(&mut g, 1, catalog::darksteel_myr());
    let indest = ready(&mut g, 1, catalog::stuffy_doll());
    let adamaro = ready(&mut g, 1, catalog::ajanis_pridemate());
    let hero = ready(&mut g, 1, catalog::mirran_crusader());
    cast(&mut g, catalog::all_is_dust(), &[]);
    assert!(all(&g, &[god, avacyn, indest], true), "colorless");
    assert!(all(&g, &[adamaro, hero], false));
    // Sigarda's controller sacrifices nothing.
    let mut g = pod(2);
    let sig = ready(&mut g, 1, catalog::sigarda_host_of_herons());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::all_is_dust(), &[]);
    assert!(on_board(&g, sig) && !on_board(&g, mine));
}

#[test]
fn cr_704_a_deluge_and_the_indestructible() {
    let mut g = pod(2);
    let myr = ready(&mut g, 1, catalog::darksteel_myr());
    let titan = ready(&mut g, 1, catalog::primeval_titan());
    let deluge = hand(&mut g, 0, catalog::toxic_deluge());
    assert!(cast_x(&mut g, deluge, &[], Some(3), None));
    assert_eq!(life(&g, 0), 17);
    assert!(!on_board(&g, myr) && pt(&g, titan) == (3, 3));
    // What enters later is not shrunk (CR 611.2c).
    let bear = enters(&mut g, 1, catalog::grizzly_bears());
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn cr_608_2c_a_rebirth_counts_the_destroyed() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::darksteel_myr());
    for seat in [0, 1, 1] {
        ready(&mut g, seat, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::phyrexian_rebirth(), &[]);
    let horror = tokens(&g, 0)[0];
    assert_eq!(pt(&g, horror), (3, 3), "the indestructible Myr wasn't destroyed");
    // Sunfall counts the exiled, indestructible or not.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::darksteel_myr());
    ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::sunfall(), &[]);
    let egg = tokens(&g, 0)[0];
    assert_eq!(count(&g, egg, CounterType::PlusOnePlusOne), 2);
    assert!(activate(&mut g, egg, 0, &[]));
    assert_eq!(pt(&g, egg), (2, 2));
}

#[test]
fn cr_205_4_a_blast_spares_legends() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let blast = catalog::urzas_ruinous_blast;
    assert!(!legal(&g, blast(), &[]), "a legendary sorcery wants a legend");
    let thalia = ready(&mut g, 0, catalog::thalia_guardian_of_thraben());
    let forest = ready(&mut g, 1, catalog::forest());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    cast(&mut g, blast(), &[]);
    assert!(all(&g, &[thalia, forest], true) && all(&g, &[bear, ring], false));
}

#[test]
fn cr_712_a_giant_casts_himself_off() {
    let mut g = pod(2);
    let giant = hand(&mut g, 0, catalog::realm_cloaked_giant());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let titan = ready(&mut g, 1, catalog::sun_titan());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAdventure { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) && on_board(&g, titan), "all non-Giants");
    assert!(exiled(&g, giant));
}

#[test]
fn cr_608_2g_living_death_swaps_at_once() {
    let mut g = pod(2);
    let dead = bury(&mut g, 0, catalog::serra_angel());
    let theirs = bury(&mut g, 1, catalog::craw_wurm());
    let alive = ready(&mut g, 0, catalog::blood_artist());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::living_death(), &[]);
    assert!(all(&g, &[dead, theirs], true) && all(&g, &[alive, bear], false));
    assert_eq!(life(&g, 0), 22, "the Artist saw both die, itself included");
}

#[test]
fn cr_101_4_a_cataclysm_in_turn_order() {
    let mut g = pod(2);
    for seat in 0..2 {
        for def in [catalog::forest(), catalog::forest(), catalog::grizzly_bears(), catalog::grizzly_bears(), catalog::sol_ring(), catalog::soul_warden()] {
            ready(&mut g, seat, def);
        }
        walker(&mut g, seat, catalog::chandra_torch_of_defiance(), 4);
    }
    cast(&mut g, catalog::cataclysm(), &[]);
    for seat in 0..2 {
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == seat).count(), 3, "a land, a creature and an artifact");
    }
}

#[test]
fn cr_701_a_balance_with_nothing_on_one_side() {
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 1, catalog::forest());
        ready(&mut g, 1, catalog::grizzly_bears());
        hand(&mut g, 1, catalog::forest());
    }
    ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::balance(), &[]);
    assert_eq!(cards(&g, 1), 0);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 1).count(), 1);
}

#[test]
fn cr_701_23_a_zenith_goes_home() {
    let mut g = pod(2);
    let arbor = g.add_card_to_library(0, catalog::dryad_arbor());
    let zen = hand(&mut g, 0, catalog::green_suns_zenith());
    script(&mut g, [DecisionAnswer::Search(Some(arbor))]);
    assert!(cast_x(&mut g, zen, &[], Some(0), None));
    assert!(on_board(&g, arbor), "{}", asked(&g));
    assert!(g.players[0].library.iter().any(|c| c.id == zen));
    // Countered it is only a card in the graveyard.
    let zen = announce_x(&mut g, 0, catalog::green_suns_zenith(), &[], Some(0));
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(zen)]);
    assert!(in_graveyard(&g, 0, zen));
}

#[test]
fn cr_107_3_a_finale_of_ten() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Search(Some(angel)), DecisionAnswer::Cards(vec![angel])]);
    let fin = hand(&mut g, 0, catalog::finale_of_devastation());
    assert!(cast_x(&mut g, fin, &[], Some(10), None));
    assert!(on_board(&g, angel), "{}", asked(&g));
    assert_eq!((pt(&g, angel), pt(&g, bear)), ((14, 14), (12, 12)));
}

#[test]
fn cr_608_2h_a_pod_reads_what_it_ate() {
    let mut g = pod(2);
    let birthing = ready(&mut g, 0, catalog::birthing_pod());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let three = g.add_card_to_library(0, catalog::eternal_witness());
    let four = g.add_card_to_library(0, catalog::hero_of_bladehold());
    script(&mut g, [DecisionAnswer::Search(Some(three))]);
    assert!(activate(&mut g, birthing, 0, &[]));
    assert!(!on_board(&g, bear) && on_board(&g, three) && !on_board(&g, four), "{}", asked(&g));
}

#[test]
fn cr_701_a_bard_sings_upward() {
    let mut g = pod(2);
    let yisan = ready(&mut g, 0, catalog::yisan_the_wanderer_bard());
    let elf = g.add_card_to_library(0, catalog::llanowar_elves());
    script(&mut g, [DecisionAnswer::Search(Some(elf))]);
    assert!(activate(&mut g, yisan, 0, &[]));
    assert!(on_board(&g, elf) && count(&g, yisan, CounterType::Verse) == 1, "{}", asked(&g));
}

#[test]
fn cr_101_4_everybody_shows() {
    let mut g = pod(2);
    let emrakul = hand(&mut g, 0, catalog::emrakul_the_aeons_torn());
    let ring = hand(&mut g, 1, catalog::sol_ring());
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    script(&mut g, [DecisionAnswer::Cards(vec![emrakul]), DecisionAnswer::Cards(vec![ring])]);
    let turn = g.turn_number;
    cast(&mut g, catalog::show_and_tell(), &[]);
    assert!(on_board(&g, emrakul) && on_board(&g, ring) && in_hand(&g, 1, bolt), "{}", asked(&g));
    // Not cast: no extra turn.
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.turn_number, turn + 1);
}

#[test]
fn cr_701_an_oath_for_the_one_behind() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::oath_of_druids());
    let angel = on_top(&mut g, 0, catalog::serra_angel());
    on_top(&mut g, 0, catalog::forest());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert!(!on_board(&g, angel), "nobody has more creatures");
    ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert!(on_board(&g, angel), "{}", asked(&g));
}

#[test]
fn cr_702_96_winds_for_one_or_all() {
    let mut g = pod(3);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 2, catalog::slippery_bogle());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let winds = hand(&mut g, 0, catalog::winds_of_abandon());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative { card_id: winds, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, a) && exiled(&g, b) && on_board(&g, mine));
    let lands = |s| g.battlefield.iter().filter(|c| c.controller == s && c.definition.is_land() && c.tapped).count();
    assert_eq!((lands(0), lands(1), lands(2)), (0, 1, 1));
}

#[test]
fn cr_400_farewell_to_graveyards() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let bolt = bury(&mut g, 1, catalog::lightning_bolt());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let far = hand(&mut g, 0, catalog::farewell());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellSpree { card_id: far, spree_modes: vec![1, 3], target: None, additional_targets: vec![], x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, bear) && exiled(&g, bolt) && on_board(&g, ring));
    let _ = Target::Player(0);
}
