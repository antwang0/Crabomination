//! The two-hundred-twenty-sixth run, ninth part: type changers feeding other
//! statics (CR 613.8), graveyard statics, and legend-rule deaths.

use super::cr_subrules_a::*;
use crabomination::card::{CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn is(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).expect("on the battlefield").card_types().contains(&t)
}

fn land_types(g: &GameState, id: CardId) -> Vec<LandType> {
    g.computed_permanent(id).unwrap().subtypes().land_types.clone()
}

/// A creature that is already a Goblin, a Bear, … by name.
fn tribe(t: CreatureType, p: i32, tough: i32) -> CardDefinition {
    let mut d = body("Tribal", p, tough, vec![]);
    d.subtypes.creature_types = vec![t];
    d
}

/// CR 613.8 — Kormus Bell animates every Swamp, one Urborg made included, in
/// either order.
#[test]
fn cr_613_8_kormus_bell_and_urborg() {
    for bell_first in [true, false] {
        let mut g = game(2);
        let forest = g.add_card_to_battlefield(1, catalog::forest());
        let mut order = [catalog::kormus_bell(), catalog::urborg_tomb_of_yawgmoth()];
        if !bell_first {
            order.reverse();
        }
        for d in order {
            g.add_card_to_battlefield(0, d);
        }
        assert!(is(&g, forest, CardType::Creature), "bell first: {bell_first}");
        assert_eq!(pt(&g, forest), (1, 1));
        assert!(g.computed_permanent(forest).unwrap().colors.contains(&Color::Black));
    }
}

/// CR 613.8 / 704.5f — Living Plane under Elesh Norn: an opponent's lands are
/// 1/1 creatures with -2/-2.
#[test]
fn cr_613_8_living_plane_under_elesh_norn() {
    let mut g = game(2);
    let theirs = g.add_card_to_battlefield(1, catalog::forest());
    let mine = g.add_card_to_battlefield(0, catalog::forest());
    play(&mut g, 0, catalog::living_plane(), None);
    play(&mut g, 0, catalog::elesh_norn_grand_cenobite(), None);
    assert!(g.battlefield_find(theirs).is_none());
    assert_eq!(pt(&g, mine), (3, 3));
}

/// CR 613.8 — Goblin King pumps a creature Xenograft made a Goblin.
#[test]
fn cr_613_8_xenograft_feeds_a_lord() {
    let mut g = game(2);
    let king = g.add_card_to_battlefield(0, catalog::goblin_king());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    play(&mut g, 0, catalog::xenograft(), None);
    assert_eq!((pt(&g, bear), pt(&g, theirs), pt(&g, king)), ((3, 3), (2, 2), (2, 2)));
}

/// CR 613.8 / 704.5f — Engineered Plague reads computed types too.
#[test]
fn cr_613_8_xenograft_feeds_engineered_plague() {
    let mut g = game(2);
    let small = g.add_card_to_battlefield(0, body("Squire", 1, 1, vec![]));
    script(&mut g, vec![DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    play(&mut g, 1, catalog::engineered_plague(), None);
    assert!(g.battlefield_find(small).is_some());
    script(&mut g, vec![DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    play(&mut g, 0, catalog::xenograft(), None);
    assert!(g.battlefield_find(small).is_none());
}

/// CR 702.73a — Coat of Arms: a changeling shares a type with everyone.
#[test]
fn cr_702_73a_coat_of_arms_counts_a_changeling() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::coat_of_arms());
    let gob = g.add_card_to_battlefield(0, tribe(CreatureType::Goblin, 1, 1));
    let elf = g.add_card_to_battlefield(1, tribe(CreatureType::Elf, 1, 1));
    let shape = g.add_card_to_battlefield(1, body("Shapeshifter", 1, 1, vec![Keyword::Changeling]));
    assert_eq!((pt(&g, gob), pt(&g, elf), pt(&g, shape)), ((2, 2), (2, 2), (3, 3)));
}

/// CR 702.14c — Lord of Atlantis's islandwalk sees a land Spreading Seas made
/// an Island; Elvish Champion's forestwalk one Yavimaya made a Forest.
#[test]
fn cr_702_14c_landwalk_reads_the_live_land_type() {
    for merfolk in [true, false] {
        let mut g = game(2);
        let land = g.add_card_to_battlefield(1, catalog::steam_vents());
        let a = if merfolk {
            g.add_card_to_battlefield(0, catalog::lord_of_atlantis());
            g.add_card_to_battlefield(0, tribe(CreatureType::Merfolk, 2, 2))
        } else {
            g.add_card_to_battlefield(0, catalog::elvish_champion());
            g.add_card_to_battlefield(0, tribe(CreatureType::Elf, 2, 2))
        };
        let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        if merfolk {
            let swamp = g.add_card_to_battlefield(1, catalog::forest());
            g.remove_to_graveyard_with_triggers(land);
            play(&mut g, 0, catalog::spreading_seas(), perm(swamp));
            assert_eq!(land_types(&g, swamp), vec![LandType::Island]);
        } else {
            g.add_card_to_battlefield(0, catalog::yavimaya_cradle_of_growth());
        }
        attack(&mut g, &[a], 1);
        step_to(&mut g, TurnStep::DeclareBlockers);
        assert!(g.perform_action(GameAction::DeclareBlockers(vec![(b, a)])).is_err(), "merfolk: {merfolk}");
    }
}

/// CR 305.7 / 613.7 — Dryad of the Ilysian Grove after Blood Moon gives every
/// basic type back; before it, only Mountain is left.
#[test]
fn cr_613_7_dryad_of_the_grove_and_blood_moon() {
    for dryad_first in [true, false] {
        let mut g = game(2);
        let vents = g.add_card_to_battlefield(0, catalog::steam_vents());
        let mut order = [catalog::dryad_of_the_ilysian_grove(), catalog::blood_moon()];
        if !dryad_first {
            order.reverse();
        }
        for d in order {
            play(&mut g, 0, d, None);
        }
        assert_eq!(land_types(&g, vents).len(), if dryad_first { 1 } else { 5 });
    }
}

/// CR 305.7 — Spreading Seas on Urborg: an Island that makes nothing a Swamp.
#[test]
fn cr_305_7_spreading_seas_on_urborg() {
    let mut g = game(2);
    let urborg = g.add_card_to_battlefield(1, catalog::urborg_tomb_of_yawgmoth());
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    assert_eq!(land_types(&g, forest).len(), 2);
    play(&mut g, 0, catalog::spreading_seas(), perm(urborg));
    assert_eq!(land_types(&g, urborg), vec![LandType::Island]);
    assert_eq!(land_types(&g, forest), vec![LandType::Forest]);
}

/// CR 113.6 — Anger works from the graveyard while its owner controls a
/// Mountain; Yixlid Jailer takes its abilities there.
#[test]
fn cr_113_6b_anger_and_yixlid_jailer() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::anger());
    assert!(!has(&g, bear, &Keyword::Haste), "no Mountain");
    g.add_card_to_battlefield(0, catalog::mountain());
    assert!(has(&g, bear, &Keyword::Haste));
    play(&mut g, 1, catalog::yixlid_jailer(), None);
    assert!(!has(&g, bear, &Keyword::Haste));
}

/// CR 700.4 / 614.6 — under Leyline of the Void an opponent's creature never
/// dies: Blood Artist is silent for it and hears its own side's.
#[test]
fn cr_700_4_leyline_of_the_void_stops_deaths() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::leyline_of_the_void());
    g.add_card_to_battlefield(0, catalog::blood_artist());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[1].life;
    play(&mut g, 0, catalog::murder(), perm(theirs));
    assert_eq!(g.players[1].life, life);
    play(&mut g, 0, catalog::murder(), perm(mine));
    assert_eq!(g.players[1].life, life - 1);
}

/// CR 704.5j / 700.4 — a permanent the legend rule puts into the graveyard
/// died: the second Kokusho drains for five.
#[test]
fn cr_704_5j_the_legend_rule_kills() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::kokusho_the_evening_star());
    let life = g.players[1].life;
    play(&mut g, 0, catalog::kokusho_the_evening_star(), None);
    assert_eq!(life - g.players[1].life, 5);
}

/// CR 616.1b — Gather Specimens: an opponent's creature enters under its
/// caster's control, and the enters ability is theirs.
#[test]
fn cr_616_1b_gather_specimens_takes_the_entry() {
    let mut g = game(2);
    let finks = put_on_stack(&mut g, 1, catalog::kitchen_finks(), None);
    let gs = g.add_card_to_hand(0, catalog::gather_specimens());
    fund(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: gs, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("in response");
    let life = [g.players[0].life, g.players[1].life];
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(finks).unwrap().controller, 0);
    assert_eq!((g.players[0].life - life[0], g.players[1].life - life[1]), (2, 0));
}

/// CR 108.3 / 611 — Homeward Path gives back what a Control Magic holds, for
/// good only while nothing newer says otherwise.
#[test]
fn cr_613_1b_homeward_path() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::control_magic(), perm(bear));
    let path = g.add_card_to_battlefield(1, catalog::homeward_path());
    g.priority.player_with_priority = 1;
    let ix = g.battlefield_find(path).unwrap().definition.activated_abilities.len() - 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: path, ability_index: ix, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("homeward");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 1);
}

/// CR 613.4b / 613.1f — Oko's Elk: no abilities, 3/3, and a lord's bonus or a
/// counter still counts.
#[test]
fn cr_613_4b_an_elk_keeps_its_counters() {
    let mut g = game(2);
    let oko = play(&mut g, 0, catalog::oko_thief_of_crowns(), None);
    let d = g.add_card_to_battlefield(1, body("Drake", 6, 6, vec![Keyword::Flying]));
    g.battlefield_find_mut(d).unwrap().add_counters(crabomination::card::CounterType::PlusOnePlusOne, 2);
    fund(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: oko, ability_index: 1, target: perm(d), x_value: None }).expect("+1");
    drain_stack(&mut g);
    assert_eq!(pt(&g, d), (5, 5));
    assert!(!has(&g, d, &Keyword::Flying));
    assert_eq!(g.computed_permanent(d).unwrap().subtypes().creature_types, vec![CreatureType::Elk]);
}

/// CR 205.1b / 613.1d — Ashaya: nontoken creatures are Forest lands too, tap
/// for {G}, and its own size counts them.
#[test]
fn cr_205_1b_ashaya_makes_creatures_lands() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ashaya = g.add_card_to_battlefield(0, catalog::ashaya_soul_of_the_wild());
    assert!(is(&g, bear, CardType::Land) && is(&g, bear, CardType::Creature));
    assert_eq!(pt(&g, ashaya), (2, 2));
    let land = g.add_card_to_battlefield(0, catalog::forest());
    assert_eq!(pt(&g, ashaya), (3, 3));
    let _ = land;
}

/// CR 903.10a / 707.2 — a copy of a commander is no commander: its combat
/// damage doesn't count toward 21.
#[test]
fn cr_903_10a_a_copy_of_a_commander_deals_no_commander_damage() {
    let mut g = game(2);
    let ids = g.seat_commanders(0, vec![catalog::kokusho_the_evening_star()]);
    let brute = g.add_card_to_battlefield(1, body("Brute", 21, 21, vec![]));
    g.players[1].life = 100;
    script(&mut g, vec![DecisionAnswer::Cards(vec![brute])]);
    let copy = play(&mut g, 0, catalog::clone_card(), None);
    g.clear_sickness(copy);
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: copy, target: AttackTarget::Player(1) }])).unwrap();
    step_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).unwrap();
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, 79);
    assert!(!g.players[1].eliminated && !ids.contains(&copy));
}

/// CR 613.8 / 613.1f — Titania's Song: a noncreature artifact is a creature
/// with no abilities, an artifact Mycosynth Lattice made too.
#[test]
fn cr_613_8_titanias_song_sees_lattices_artifacts() {
    let mut g = game(2);
    let axe = g.add_card_to_battlefield(0, catalog::bonesplitter());
    play(&mut g, 0, catalog::titanias_song(), None);
    assert_eq!(pt(&g, axe), (1, 1));
    assert!(g.computed_permanent(axe).unwrap().keywords().is_empty());
    let moon = g.add_card_to_battlefield(1, catalog::glorious_anthem());
    play(&mut g, 0, catalog::mycosynth_lattice(), None);
    assert!(is(&g, moon, CardType::Creature));
    assert_eq!(pt(&g, moon), (3, 3), "mana value 3, and its own anthem gone");
}

/// CR 305.7 — under Blood Moon a Tundra is a Mountain, and Anger is awake.
#[test]
fn cr_305_7_anger_reads_the_retyped_land() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::anger());
    g.add_card_to_battlefield(0, catalog::tundra());
    assert!(!has(&g, bear, &Keyword::Haste));
    g.add_card_to_battlefield(1, catalog::blood_moon());
    assert!(has(&g, bear, &Keyword::Haste));
}

/// CR 613.8 — Kormus Bell leaves a Swamp alone that Spreading Seas made an
/// Island.
#[test]
fn cr_613_8_kormus_bell_and_spreading_seas() {
    let mut g = game(2);
    let swamp = g.add_card_to_battlefield(1, catalog::swamp());
    g.add_card_to_battlefield(0, catalog::kormus_bell());
    assert!(is(&g, swamp, CardType::Creature));
    play(&mut g, 0, catalog::spreading_seas(), perm(swamp));
    assert!(!is(&g, swamp, CardType::Creature));
}
