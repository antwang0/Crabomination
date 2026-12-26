//! Judge questions, fifty-second part: layers, timestamps and what depends on what (CR 613).

use crabomination::card::{CardId, CardType, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn is_a(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn tribe(g: &GameState, id: CardId, t: CreatureType) -> bool {
    g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&t)
}

fn lands(g: &GameState, id: CardId) -> Vec<LandType> {
    g.computed_permanent(id).unwrap().subtypes().land_types.clone()
}

/// What tapping `id` for each of its first three abilities could give.
fn taps_for(g: &GameState, id: CardId, color: Color) -> bool {
    (0..3).any(|ability_index| {
        let mut g = g.clone();
        g.clear_sickness(id);
        let seat = g.battlefield_find(id).unwrap().controller;
        g.players[seat].mana_pool.empty();
        g.priority.player_with_priority = seat;
        let tap = GameAction::ActivateAbility { card_id: id, ability_index, target: None, additional_targets: vec![], x_value: None, mode: None };
        g.perform_action(tap).is_ok() && {
            drain_stack(&mut g);
            g.players[seat].mana_pool.amount(color) > 0
        }
    })
}

/// "All Swamps are creatures" depends on Urborg; under a Blood Moon Urborg has no say, and a Swamp still is one.
#[test]
fn a_bell_over_urborg() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kormus_bell());
    let forest = ready(&mut g, 1, catalog::forest());
    let swamp = ready(&mut g, 1, catalog::swamp());
    assert!(!is_a(&g, forest, CardType::Creature) && pt(&g, swamp) == (1, 1));
    ready(&mut g, 0, catalog::urborg_tomb_of_yawgmoth());
    assert_eq!((pt(&g, forest), g.computed_permanent(forest).unwrap().colors.contains(&Color::Black)), ((1, 1), true));
    ready(&mut g, 1, catalog::blood_moon());
    assert!(!is_a(&g, forest, CardType::Creature) && is_a(&g, swamp, CardType::Creature));
}

/// Living Plane with Humility: the lands are creatures, and creatures have no abilities, mana ones least of all.
#[test]
fn a_plane_of_humble_lands() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    ready(&mut g, 0, catalog::living_plane());
    assert!(taps_for(&g, forest, Color::Green));
    ready(&mut g, 1, catalog::humility());
    assert_eq!(pt(&g, forest), (1, 1));
    assert!(!taps_for(&g, forest, Color::Green));
}

/// Opalescence depends on Enchanted Evening: a land is an enchantment of mana value 0, so a 0/0.
#[test]
fn an_evening_in_opal() {
    let mut g = pod(2);
    let opal = ready(&mut g, 0, catalog::opalescence());
    let forest = ready(&mut g, 1, catalog::forest());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let evening = ready(&mut g, 0, catalog::enchanted_evening());
    assert_eq!((pt(&g, evening), pt(&g, ring), pt(&g, forest)), ((5, 5), (1, 1), (0, 0)));
    settle(&mut g);
    assert!(!on_board(&g, forest) && on_board(&g, ring) && on_board(&g, opal) && !is_a(&g, opal, CardType::Creature));
}

/// "Can't have or gain flying" beats a later Jump, and ends with the Archetype.
#[test]
fn an_archetype_clips_wings() {
    let mut g = pod(2);
    let archetype = ready(&mut g, 0, catalog::archetype_of_imagination());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!flying(&g, angel) && flying(&g, mine));
    cast_by(&mut g, 1, catalog::jump(), &[perm(angel)]);
    assert!(!flying(&g, angel));
    destroy(&mut g, archetype);
    assert!(flying(&g, angel) && !flying(&g, mine));
}

/// CR 613.4b — setters in timestamp order, then counters and pumps on whichever won.
#[test]
fn a_godhead_and_a_lignify() {
    for godhead_last in [true, false] {
        let mut g = pod(2);
        let wurm = ready(&mut g, 0, catalog::craw_wurm());
        plus(&mut g, wurm, 1);
        if !godhead_last {
            ready(&mut g, 1, catalog::godhead_of_awe());
        }
        cast(&mut g, catalog::lignify(), &[perm(wurm)]);
        if godhead_last {
            ready(&mut g, 1, catalog::godhead_of_awe());
        }
        assert_eq!(pt(&g, wurm), if godhead_last { (2, 2) } else { (1, 5) });
        cast(&mut g, catalog::giant_growth(), &[perm(wurm)]);
        assert_eq!(pt(&g, wurm), if godhead_last { (5, 5) } else { (4, 8) });
    }
}

/// A Sorceress Queen sets a Tarmogoyf, whatever it counts.
#[test]
fn a_queen_and_a_goyf() {
    let mut g = pod(2);
    let queen = ready(&mut g, 0, catalog::sorceress_queen());
    let goyf = ready(&mut g, 1, catalog::tarmogoyf());
    bury(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 0, catalog::opt());
    assert_eq!(pt(&g, goyf), (2, 3));
    assert!(activate(&mut g, queen, 0, &[perm(goyf)]));
    assert_eq!(pt(&g, goyf), (0, 2));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, goyf), (2, 3));
}

/// CR 208.2a — a Tarmogoyf with no ability to count by is 0/1, a Nightmare 0/0.
#[test]
fn a_goyf_dressed_down() {
    let mut g = pod(2);
    let goyf = ready(&mut g, 0, catalog::tarmogoyf());
    let mare = ready(&mut g, 0, catalog::nightmare());
    ready(&mut g, 0, catalog::swamp());
    bury(&mut g, 0, catalog::opt());
    cast(&mut g, catalog::dress_down(), &[]);
    assert_eq!(pt(&g, goyf), (0, 1));
    assert!(!on_board(&g, mare));
}

/// Lignify on a lord: no lord, no Elf; the Elves around it shrink.
#[test]
fn a_lignified_archdruid() {
    let mut g = pod(2);
    let lord = ready(&mut g, 0, catalog::elvish_archdruid());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    assert_eq!(pt(&g, elf), (2, 2));
    cast(&mut g, catalog::lignify(), &[perm(lord)]);
    assert_eq!((pt(&g, elf), pt(&g, lord)), ((1, 1), (0, 4)));
    assert!(tribe(&g, lord, CreatureType::Treefolk) && !tribe(&g, lord, CreatureType::Elf));
}

/// Ensoul Artifact: a Citadel that fights, taps and can't be destroyed; a Ballista keeps its counters on top.
#[test]
fn a_citadel_with_a_soul() {
    let mut g = pod(2);
    let citadel = ready(&mut g, 0, catalog::darksteel_citadel());
    cast(&mut g, catalog::ensoul_artifact(), &[perm(citadel)]);
    assert_eq!(pt(&g, citadel), (5, 5));
    assert!(is_a(&g, citadel, CardType::Land) && has(&g, citadel, Keyword::Indestructible));
    let ballista = ready(&mut g, 0, catalog::walking_ballista());
    plus(&mut g, ballista, 2);
    cast(&mut g, catalog::ensoul_artifact(), &[perm(ballista)]);
    assert_eq!(pt(&g, ballista), (7, 7));
}

/// Titania's Song: a Ring is a silent 1/1, a Citadel loses its indestructibility and its life; a Memnite was a creature already.
#[test]
fn a_song_for_artifacts() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let citadel = ready(&mut g, 0, catalog::darksteel_citadel());
    let myr = ready(&mut g, 0, catalog::darksteel_myr());
    let song = ready(&mut g, 1, catalog::titanias_song());
    assert_eq!(pt(&g, ring), (1, 1));
    assert!(!activate(&mut g, ring, 0, &[]) && has(&g, myr, Keyword::Indestructible));
    settle(&mut g);
    assert!(!on_board(&g, citadel));
    destroy(&mut g, song);
    assert_eq!(pt(&g, ring), (1, 1), "until end of turn");
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!is_a(&g, ring, CardType::Creature));
}

/// Crovax: a white-black creature is white, so it gets the bonus and not the other; a Painter makes everyone welcome.
#[test]
fn a_hero_of_one_color() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::crovax_ascendant_hero());
    let green = ready(&mut g, 1, catalog::craw_wurm());
    let white = ready(&mut g, 1, catalog::white_knight());
    assert_eq!((pt(&g, green), pt(&g, white)), ((5, 3), (3, 3)));
    let painter = ready(&mut g, 0, catalog::painters_servant());
    g.battlefield_find_mut(painter).unwrap().chosen_color = Some(Color::White);
    assert_eq!((pt(&g, green), pt(&g, white)), ((7, 5), (3, 3)));
}

/// CR 613.4d — the switch comes last: a pump that arrives after it still counts before it.
#[test]
fn a_reflection_and_an_anthem() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let card = hand(&mut g, 0, catalog::twisted_reflection());
    assert!(cast_x(&mut g, card, &[perm(wurm)], None, Some(1)));
    assert_eq!(pt(&g, wurm), (4, 6));
    cast(&mut g, catalog::brute_strength(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (5, 9), "+3/+1 on 6/4, then turned round");
}

/// Sudden Spoiling fixes who is there, and an anthem and counters still apply.
#[test]
fn a_sudden_spoiling() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    plus(&mut g, angel, 1);
    ready(&mut g, 1, catalog::glorious_anthem());
    cast(&mut g, catalog::sudden_spoiling(), &[Target::Player(1)]);
    let late = ready(&mut g, 1, catalog::serra_angel());
    assert_eq!((pt(&g, angel), flying(&g, angel), pt(&g, late), flying(&g, late)), ((2, 4), false, (5, 5), true));
}

/// Assault Formation: toughness is what is dealt, an unblocked 0/8 for eight, power stays what it is.
#[test]
fn a_wall_on_the_march() {
    let mut g = pod(2);
    let formation = ready(&mut g, 0, catalog::assault_formation());
    let wall = ready(&mut g, 0, catalog::wall_of_stone());
    assert!(!attack(&mut g.clone(), wall, 1));
    assert!(activate(&mut g, formation, 0, &[perm(wall)]));
    fight_out(&mut g, &[(wall, 1)], &[]);
    assert_eq!((life(&g, 1), pt(&g, wall).0), (12, 0));
}

/// An animated Forest is a creature only while the Druid is there; summoning sickness is the land's.
#[test]
fn a_druid_and_her_forest() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let druid = cast(&mut g, catalog::awakener_druid(), &[perm(forest)]);
    assert_eq!(pt(&g, forest), (4, 5));
    assert!(attack(&mut g.clone(), forest, 1) && taps_for(&g, forest, Color::Green));
    destroy(&mut g, druid);
    assert!(!is_a(&g, forest, CardType::Creature));
}

/// Sedge Sliver's gift says "you": each Sliver asks its own controller for a Swamp.
#[test]
fn slivers_and_their_swamps() {
    let mut g = pod(2);
    let sedge = ready(&mut g, 0, catalog::sedge_sliver());
    let theirs = ready(&mut g, 1, catalog::muscle_sliver());
    ready(&mut g, 1, catalog::swamp());
    assert_eq!((pt(&g, sedge), pt(&g, theirs)), ((3, 3), (3, 3)), "the Muscle's to both, the Swamp's to theirs");
}

/// Deep Freeze takes flying away; a Levitation that comes after gives it back, one that came before doesn't.
#[test]
fn a_frozen_angel_floats() {
    for lift_last in [true, false] {
        let mut g = pod(2);
        let angel = ready(&mut g, 0, catalog::serra_angel());
        if !lift_last {
            ready(&mut g, 0, catalog::levitation());
        }
        cast(&mut g, catalog::deep_freeze(), &[perm(angel)]);
        if lift_last {
            ready(&mut g, 0, catalog::levitation());
        }
        assert_eq!((pt(&g, angel), flying(&g, angel), has(&g, angel, Keyword::Defender)), ((0, 4), lift_last, true));
        assert!(tribe(&g, angel, CreatureType::Wall) && tribe(&g, angel, CreatureType::Angel));
    }
}

/// A Raging Ravine woken under Humility came later than it: a 3/3 that grows.
#[test]
fn a_ravine_under_humility() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::humility());
    let ravine = ready(&mut g, 0, catalog::raging_ravine());
    let index = catalog::raging_ravine().activated_abilities.len() - 1;
    assert!(activate(&mut g, ravine, index, &[]));
    assert_eq!(pt(&g, ravine), (3, 3));
    assert!(attack(&mut g, ravine, 1));
    assert_eq!(pt(&g, ravine), (4, 4));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(count(&g, ravine, CounterType::PlusOnePlusOne), 1);
}

/// Painter's Servant names black: every spell is black, so nothing that targets can touch a White Knight.
#[test]
fn a_painted_bolt() {
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::white_knight());
    assert!(may_cast(&g, 1, catalog::lightning_bolt(), &[perm(knight)]));
    let painter = ready(&mut g, 1, catalog::painters_servant());
    g.battlefield_find_mut(painter).unwrap().chosen_color = Some(Color::Black);
    assert!(!may_cast(&g, 1, catalog::lightning_bolt(), &[perm(knight)]));
    let elves = ready(&mut g, 1, catalog::llanowar_elves());
    g.active_player_idx = 0;
    assert!(attack(&mut g, knight, 1));
    assert!(!block(&mut g, &[(elves, knight)]));
}

/// Celestial Dawn: your Forest is a Plains, your Ring white; theirs are as they were.
#[test]
fn a_celestial_dawn() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let theirs = ready(&mut g, 1, catalog::forest());
    ready(&mut g, 0, catalog::celestial_dawn());
    assert_eq!((lands(&g, forest), lands(&g, theirs)), (vec![LandType::Plains], vec![LandType::Forest]));
    assert!(g.computed_permanent(ring).unwrap().colors.contains(&Color::White));
    assert!(taps_for(&g, forest, Color::White) && !taps_for(&g, forest, Color::Green));
}

/// Song of the Dryads on a planeswalker: a Forest with loyalty counters, and a Jace again when it goes.
#[test]
fn a_jace_in_the_woods() {
    let mut g = pod(2);
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 3);
    let song = cast(&mut g, catalog::song_of_the_dryads(), &[perm(jace)]);
    assert!(is_a(&g, jace, CardType::Land) && !is_a(&g, jace, CardType::Planeswalker));
    assert!(taps_for(&g, jace, Color::Green));
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let draw = GameAction::ActivateLoyaltyAbility { card_id: jace, ability_index: 0, target: None, x_value: None };
    assert!(g.clone().perform_action(draw.clone()).is_err());
    destroy(&mut g, song);
    assert_eq!(count(&g, jace, CounterType::Loyalty), 3);
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(draw).is_ok());
}

/// Conspiracy sets, Maskwood Nexus sets too: the later one is what they are. A Xenograft only adds.
#[test]
fn what_tribe_are_you() {
    for nexus_last in [true, false] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let conspire = |g: &mut GameState| {
            let id = ready(g, 0, catalog::conspiracy());
            g.battlefield_find_mut(id).unwrap().chosen_creature_type = Some(CreatureType::Goblin);
        };
        if nexus_last {
            conspire(&mut g);
        }
        ready(&mut g, 0, catalog::maskwood_nexus());
        if !nexus_last {
            conspire(&mut g);
        }
        ready(&mut g, 0, catalog::goblin_king());
        assert_eq!(pt(&g, bear), (3, 3), "a Goblin either way");
        ready(&mut g, 0, catalog::elvish_archdruid());
        assert_eq!(pt(&g, bear), if nexus_last { (4, 4) } else { (3, 3) }, "{nexus_last}");
    }
}

/// A Dryad Arbor under Spreading Seas: an Island and a green creature that taps for {U}.
#[test]
fn an_arbor_at_sea() {
    let mut g = pod(2);
    let arbor = ready(&mut g, 1, catalog::dryad_arbor());
    cast(&mut g, catalog::spreading_seas(), &[perm(arbor)]);
    assert_eq!((lands(&g, arbor), pt(&g, arbor)), (vec![LandType::Island], (1, 1)));
    assert!(g.computed_permanent(arbor).unwrap().colors.contains(&Color::Green));
    assert!(taps_for(&g, arbor, Color::Blue) && !taps_for(&g, arbor, Color::Green));
}

/// Life and Limb: a Saproling taps for {G} and a Forest dies to a Wrath; an anthem reaches both.
#[test]
fn a_life_and_its_limbs() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::life_and_limb());
    let forest = ready(&mut g, 0, catalog::forest());
    ready(&mut g, 0, catalog::glorious_anthem());
    assert_eq!(pt(&g, forest), (2, 2));
    assert!(tribe(&g, forest, CreatureType::Saproling));
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert!(!on_board(&g, forest));
}

/// Thermal Flux: a Forest made snow is snow to a filter that asks.
#[test]
fn a_flux_of_snow() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let snow = |g: &GameState| g.computed_permanent(forest).unwrap().supertypes().contains(&crabomination::card::Supertype::Snow);
    assert!(!snow(&g));
    let card = hand(&mut g, 0, catalog::thermal_flux());
    assert!(cast_x(&mut g, card, &[perm(forest)], None, Some(0)));
    assert!(snow(&g));
}
