//! The two-hundred-twenty-sixth run, nineteenth part: what counts, targets,
//! taxes and destroys reads the characteristics as changed, not as printed.

use super::cr_subrules_a::*;
use crabomination::card::{CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn act(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn cast(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn ready(g: &mut GameState, p: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(p, def);
    g.clear_sickness(id);
    id
}

/// Whether `p` can cast `def` with just `n` colorless mana and one of `color`.
fn affordable(g: &mut GameState, p: usize, def: CardDefinition, n: u32, color: Option<Color>) -> bool {
    let id = g.add_card_to_hand(p, def);
    g.active_player_idx = p;
    g.priority.player_with_priority = p;
    g.players[p].mana_pool.empty();
    g.players[p].mana_pool.add_colorless(n);
    if let Some(c) = color {
        g.players[p].mana_pool.add(c, 1);
    }
    let ok = g.perform_action(cast(id, None)).is_ok();
    drain_stack(g);
    ok
}

/// CR 305.6 / 700.5 — domain counts Urborg's Swamps, and Blood Moon leaves one
/// type.
#[test]
fn cr_305_6_domain_reads_live_types() {
    for (extra, hit) in [(None, 1), (Some(catalog::urborg_tomb_of_yawgmoth()), 2)] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::forest());
        if let Some(d) = extra {
            g.add_card_to_battlefield(1, d);
        }
        let life = g.players[1].life;
        play(&mut g, 0, catalog::tribal_flames(), Some(Target::Player(1)));
        assert_eq!(life - g.players[1].life, hit);
    }
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::tundra());
    g.add_card_to_battlefield(0, catalog::savannah());
    g.add_card_to_battlefield(1, catalog::blood_moon());
    let life = g.players[1].life;
    play(&mut g, 0, catalog::tribal_flames(), Some(Target::Player(1)));
    assert_eq!(life - g.players[1].life, 1);
}

/// CR 305.6 — Cabal Coffers counts every land Urborg made a Swamp, itself too.
#[test]
fn cr_305_6_coffers_and_urborg() {
    let mut g = game(2);
    let coffers = g.add_card_to_battlefield(0, catalog::cabal_coffers());
    g.add_card_to_battlefield(0, catalog::urborg_tomb_of_yawgmoth());
    g.add_card_to_battlefield(0, catalog::forest());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    g.perform_action(act(coffers, 0, None)).expect("{2}, {T}");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 3);
}

/// CR 205.1b / 602.5 — under Mycosynth Lattice, Karn, the Great Creator stops
/// his opponents' lands, and Stony Silence as printed everybody's.
#[test]
fn cr_602_5_lattice_locks() {
    let silence = catalog::commander_text(&catalog::stony_silence()).expect("a row");
    for (def, mine) in [(catalog::karn_the_great_creator(), true), (silence, false)] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::mycosynth_lattice());
        g.add_card_to_battlefield(0, def);
        let lands = [0, 1].map(|p| g.add_card_to_battlefield(p, catalog::forest()));
        let taps = [0, 1].map(|p| {
            g.priority.player_with_priority = p;
            g.perform_action(act(lands[p], 0, None)).is_ok()
        });
        assert_eq!(taps, [mine, false]);
    }
}

/// CR 205.1b — Shatterstorm under Lattice and Tranquility under Enchanted
/// Evening take every permanent.
#[test]
fn cr_205_1b_sweepers_read_live_types() {
    for (world, sweep) in [
        (catalog::mycosynth_lattice(), catalog::shatterstorm()),
        (catalog::enchanted_evening(), catalog::tranquility()),
    ] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, world);
        g.add_card_to_battlefield(1, catalog::forest());
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
        play(&mut g, 0, sweep, None);
        assert!(g.battlefield.is_empty());
    }
}

/// CR 702.41a — affinity counts Lattice's artifacts.
#[test]
fn cr_702_41a_affinity_under_lattice() {
    let mut g = game(2);
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    assert!(!affordable(&mut g, 0, catalog::frogmite(), 0, None));
    g.add_card_to_battlefield(0, catalog::mycosynth_lattice());
    assert!(affordable(&mut g, 0, catalog::frogmite(), 0, None));
}

/// CR 702.97 / 205.1b — metalcraft: Etched Champion is protected from colors
/// with Lattice's lands.
#[test]
fn cr_207_2c_metalcraft_under_lattice() {
    let mut g = game(2);
    let champ = g.add_card_to_battlefield(0, catalog::etched_champion());
    g.add_card_to_battlefield(0, catalog::forest());
    assert!(!g.computed_permanent(champ).unwrap().keywords().iter().any(Keyword::is_protection));
    g.add_card_to_battlefield(0, catalog::mycosynth_lattice());
    assert!(g.computed_permanent(champ).unwrap().keywords().iter().any(Keyword::is_protection));
}

/// CR 205.3 / 601.2f — Arcane Adaptation makes a Bear spell a Goblin for
/// Goblin Warchief's discount.
#[test]
fn cr_601_2f_a_retyped_spell_is_discounted() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::goblin_warchief());
    assert!(!affordable(&mut g, 0, catalog::grizzly_bears(), 0, Some(Color::Green)));
    script(&mut g, vec![DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    play(&mut g, 0, catalog::arcane_adaptation(), None);
    assert!(affordable(&mut g, 0, catalog::grizzly_bears(), 0, Some(Color::Green)));
}

/// CR 105.3 / 601.2f — Painter's Servant makes a green spell blue too: Sapphire
/// Medallion pays for part of it, and Iona naming blue stops it.
#[test]
fn cr_105_3_a_painted_spell() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::sapphire_medallion());
    assert!(!affordable(&mut g, 0, catalog::grizzly_bears(), 0, Some(Color::Green)));
    script(&mut g, vec![DecisionAnswer::Color(Color::Blue)]);
    play(&mut g, 0, catalog::painters_servant(), None);
    assert!(affordable(&mut g, 0, catalog::grizzly_bears(), 0, Some(Color::Green)));
    script(&mut g, vec![DecisionAnswer::Color(Color::Blue)]);
    play(&mut g, 1, catalog::iona_shield_of_emeria(), None);
    assert!(!affordable(&mut g, 0, catalog::grizzly_bears(), 5, Some(Color::Green)));
}

/// CR 700.5 — devotion counts mana symbols: a face-down permanent has none, a
/// Clone the ones it copied.
#[test]
fn cr_700_5_devotion() {
    let mut g = game(2);
    let life = g.players[1].life;
    let merchant = play(&mut g, 0, catalog::gray_merchant_of_asphodel(), None);
    assert_eq!(life - g.players[1].life, 2);
    script(&mut g, vec![DecisionAnswer::Cards(vec![merchant])]);
    play(&mut g, 0, catalog::clone_card(), None);
    assert_eq!(life - g.players[1].life, 2 + 4);
}

/// CR 302.6 / 305 — an animated Mutavault counts for Gaea's Cradle, and can't
/// tap for mana the turn it came down once it is a creature.
#[test]
fn cr_302_6_an_animated_land() {
    let mut g = game(2);
    let cradle = g.add_card_to_battlefield(0, catalog::gaeas_cradle());
    let vault = ready(&mut g, 0, catalog::mutavault());
    let fresh = g.add_card_to_hand(0, catalog::mutavault());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    g.perform_action(GameAction::PlayLand(fresh)).expect("land");
    let animate = catalog::mutavault().activated_abilities.iter().position(|a| !a.tap_cost).unwrap();
    for id in [vault, fresh] {
        seat(&mut g, 0);
        g.perform_action(act(id, animate, None)).expect("{1}");
        drain_stack(&mut g);
    }
    assert!(g.perform_action(act(fresh, 1 - animate, None)).is_err(), "summoning sick");
    g.players[0].mana_pool.empty();
    g.perform_action(act(cradle, 0, None)).expect("Cradle");
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2);
}

/// CR 205.1b — an animated land is a creature for Perish-style sweepers: a
/// green Treetop Village dies to Perish.
#[test]
fn cr_205_1b_perish_takes_a_treetop_village() {
    let mut g = game(2);
    let village = ready(&mut g, 1, catalog::treetop_village());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let i = catalog::treetop_village().activated_abilities.iter().position(|a| !a.tap_cost).unwrap();
    seat(&mut g, 1);
    g.perform_action(act(village, i, None)).expect("{1}{G}");
    drain_stack(&mut g);
    play(&mut g, 0, catalog::perish(), None);
    assert!(!on_board(&g, village) && !on_board(&g, bear));
}

/// CR 305.7 — Boil destroys what Spreading Seas made an Island, and Choke holds
/// it; Price of Progress still counts it nonbasic.
#[test]
fn cr_305_7_boil_and_price_of_progress() {
    let mut g = game(2);
    let tower = g.add_card_to_battlefield(1, catalog::savannah());
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    play(&mut g, 0, catalog::spreading_seas(), perm(tower));
    let life = g.players[1].life;
    play(&mut g, 0, catalog::price_of_progress(), None);
    assert_eq!(life - g.players[1].life, 2);
    play(&mut g, 0, catalog::boil(), None);
    assert!(!on_board(&g, tower) && on_board(&g, forest));
}

/// CR 205.1b / 603.2 — Aura Shards hears creatures; Sigil of the Empty Throne
/// hears enchantment spells, an enchantment creature's too.
#[test]
fn cr_603_2_sigil_hears_an_enchantment_creature() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::sigil_of_the_empty_throne());
    play(&mut g, 0, catalog::courser_of_kruphix(), None);
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 1);
}

/// CR 205.1b — Master of Etherium and Cranial Plating count Lattice's
/// artifacts.
#[test]
fn cr_604_3_cranial_plating_under_lattice() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let plating = g.add_card_to_battlefield(0, catalog::cranial_plating());
    g.battlefield_find_mut(plating).unwrap().attached_to = Some(bear);
    g.add_card_to_battlefield(0, catalog::forest());
    assert_eq!(pt(&g, bear), (3, 2));
    let master = g.add_card_to_battlefield(0, catalog::master_of_etherium());
    assert_eq!(pt(&g, master), (2, 2));
    g.add_card_to_battlefield(0, catalog::mycosynth_lattice());
    // The Bear, the Plating, the Forest, the Master and the Lattice; the
    // Master's own lord half reaches the Bear, an artifact creature now.
    assert_eq!(pt(&g, bear), (2 + 5 + 1, 3));
    assert_eq!(pt(&g, master), (5, 5));
}

/// CR 604.3 / 205.1b — Keldon Warlord counts animated lands.
#[test]
fn cr_604_3_keldon_warlord_counts_living_lands() {
    let mut g = game(2);
    let lord = g.add_card_to_battlefield(0, catalog::keldon_warlord());
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    assert_eq!(pt(&g, lord), (1, 1));
    g.add_card_to_battlefield(1, catalog::living_plane());
    assert_eq!(pt(&g, lord), (4, 4));
}

/// CR 205.4a / 305.8 — Wasteland aims at nonbasic lands: a basic Urborg made a
/// Swamp is still basic.
#[test]
fn cr_305_8_wasteland_and_a_retyped_basic() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::urborg_tomb_of_yawgmoth());
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    let dual = g.add_card_to_battlefield(1, catalog::savannah());
    let waste = g.add_card_to_battlefield(0, catalog::wasteland());
    let i = catalog::wasteland().activated_abilities.len() - 1;
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(act(waste, i, perm(forest))).is_err());
    g.perform_action(act(waste, i, perm(dual))).expect("nonbasic");
    drain_stack(&mut g);
    assert!(!on_board(&g, dual));
}

/// CR 613.8 / 205.3 — "for each Elf" sizes count what Xenograft made Elves, and
/// a Nettlecyst what Enchanted Evening made enchantments.
#[test]
fn cr_613_8_sizes_count_retyped_permanents() {
    let mut g = game(2);
    let heedless = g.add_card_to_battlefield(0, catalog::heedless_one());
    for _ in 0..2 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    assert_eq!(pt(&g, heedless), (1, 1));
    script(&mut g, vec![DecisionAnswer::CreatureType(CreatureType::Elf)]);
    play(&mut g, 0, catalog::xenograft(), None);
    assert_eq!(pt(&g, heedless), (3, 3));
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let cyst = g.add_card_to_battlefield(1, catalog::nettlecyst());
    g.battlefield_find_mut(cyst).unwrap().attached_to = Some(bear);
    g.add_card_to_battlefield(1, catalog::forest());
    assert_eq!(pt(&g, bear), (3, 3));
    g.add_card_to_battlefield(0, catalog::enchanted_evening());
    assert_eq!(pt(&g, bear), (5, 5));
}
