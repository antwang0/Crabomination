//! Unseated cards against their own rulings, ranks 660 on, and the rows INCOMPLETE_CARDS kept open.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::{GameState, drain_stack};
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::judge_kit::*;

/// A Noble Banneret nobody drafted has no noted names, and no bonus of its own.
#[test]
fn an_undrafted_banneret_is_plain() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::noble_banneret());
    assert_eq!(pt(&g, id), (3, 3));
    assert!(!has(&g, id, Keyword::Lifelink));
}

/// Really Epic Punch's +2/+2 has no duration, so it outlasts the turn.
#[test]
fn a_really_epic_punch_lasts() {
    let mut g = pod(2);
    let mut host = catalog::hill_giant();
    host.supertypes.push(crabomination::card::Supertype::Host);
    let host = ready(&mut g, 0, host);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::really_epic_punch(), &[perm(host), perm(bear)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, host), (5, 5));
}

/// Flummoxed Cyclops: two attacked, so it can't block, though one is gone by then.
#[test]
fn the_cyclops_stays_flummoxed() {
    let mut g = pod(2);
    let bears = [(); 2].map(|()| ready(&mut g, 0, catalog::grizzly_bears()));
    let cyclops = ready(&mut g, 1, catalog::flummoxed_cyclops());
    assert!(attack_all(&mut g, &bears.map(|b| (b, 1))));
    drain_stack(&mut g);
    destroy(&mut g, bears[0]);
    assert!(has(&g, cyclops, Keyword::CantBlock));
    assert!(!block(&mut g, &[(cyclops, bears[1])]));
}

/// How Is This a Par Three?!: more words than cards, and the mill can't be chosen.
#[test]
fn a_short_library_is_over_par() {
    for (cards, milled) in [(1, 0), (2, 2)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::how_is_this_a_par_three());
        g.players[1].library.truncate(cards);
        script(&mut g, [yes()]);
        cast(&mut g, catalog::grizzly_bears(), &[]);
        assert_eq!(cards - g.players[1].library.len(), milled);
    }
}

/// Arcanum Things gone before the swap resolves: nothing is exchanged.
#[test]
fn no_half_of_an_equipment_swap() {
    let mut g = pod(2);
    let things = ready(&mut g, 0, catalog::arcanum_things());
    let sword = hand(&mut g, 0, catalog::bonesplitter());
    script(&mut g, [DecisionAnswer::Cards(vec![sword])]);
    assert!(activate_by(&mut g, 0, things, 0, &[]));
    let ev = g.remove_to_graveyard_with_triggers(things);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, sword));
}

/// Temporal Aperture: free while it is on top, a land too, and over once it isn't.
#[test]
fn temporal_aperture_frees_the_top_while_it_is_the_top() {
    let mut g = pod(2);
    let aperture = ready(&mut g, 0, catalog::temporal_aperture());
    g.players[0].library.clear();
    let bear = g.add_card_to_library(0, now(catalog::grizzly_bears()));
    assert!(activate(&mut g, aperture, 0, &[]));
    assert!(g.may_play_castable(0).contains(&bear), "a person and the bot are offered it");
    let mut other = g.clone();
    let cast = |id| GameAction::CastFromZoneWithoutPaying {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(cast(bear)).expect("free");
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    draws(&mut other, 0, 1);
    other.priority.player_with_priority = 0;
    assert!(other.perform_action(cast(bear)).is_err(), "drawn, it is a card in hand");

    let mut g = pod(2);
    let aperture = ready(&mut g, 0, catalog::temporal_aperture());
    g.players[0].library.clear();
    let forest = g.add_card_to_library(0, catalog::forest());
    assert!(activate(&mut g, aperture, 0, &[]));
    g.perform_action(GameAction::PlayLand(forest)).expect("a card is played, not only cast");
    assert!(on_board(&g, forest));
}

/// Duplicity stolen: the pile goes to its owner's graveyard, whoever has the enchantment.
#[test]
fn duplicity_lost_bins_its_owners_pile() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::duplicity(), &[]);
    assert_eq!(g.exile.iter().filter(|c| c.exiled_with == Some(id)).count(), 5);
    let steal = Effect::GainControl { what: Selector::This, to: None, duration: crabomination::effect::Duration::Permanent };
    resolve(&mut g, &steal, id, 1);
    assert!(on_board(&g, id));
    assert_eq!(g.players[0].graveyard.len(), 5);
}

/// Steam Vines gone with its trigger on the stack: the land and the damage don't need it.
#[test]
fn steam_vines_blows_up_the_land_from_the_grave() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::forest());
    let vines = cast(&mut g, catalog::steam_vines(), &[perm(land)]);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: land,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    assert_eq!(g.stack.len(), 1);
    let ev = g.remove_to_graveyard_with_triggers(vines);
    g.dispatch_triggers_for_events(&ev);
    let had = life(&g, 1);
    drain_stack(&mut g);
    assert!(!on_board(&g, land));
    assert_eq!(life(&g, 1), had - 1);
}

/// Zodiac Dragon stolen dies into its owner's graveyard, not "your graveyard".
#[test]
fn a_stolen_zodiac_dragon_stays_dead() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::zodiac_dragon());
    g.battlefield_find_mut(id).unwrap().controller = 1;
    script(&mut g, [yes()]);
    destroy(&mut g, id);
    assert!(in_graveyard(&g, 0, id));
}


/// Damnation: everything here dies in one event.
fn wrath(g: &mut GameState) {
    cast(g, catalog::damnation(), &[]);
}

/// CR 603.10a — "as long as you control another Wizard, this has 'When this dies'": two dying together both draw.
#[test]
fn two_diviners_die_together() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::expedition_diviner());
    ready(&mut g, 0, catalog::expedition_diviner());
    let had = cards(&g, 0);
    wrath(&mut g);
    assert_eq!(cards(&g, 0), had + 2);
    // Alone, it has no such ability.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::expedition_diviner());
    let had = cards(&g, 0);
    wrath(&mut g);
    assert_eq!(cards(&g, 0), had);
}

/// Relic Vial: the Cleric died beside the Bear, so both deaths drain.
#[test]
fn a_relic_vials_last_cleric_dies_in_company() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::relic_vial());
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::ancestors_chosen());
    let had = life(&g, 1);
    wrath(&mut g);
    assert_eq!(life(&g, 1), had - 2);
}

/// Decaying Soil: a wrath that fills the graveyard to seven didn't find threshold.
#[test]
fn decaying_soil_reads_threshold_before_the_wrath() {
    for (buried, offers) in [(5, 0), (7, 2)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::decaying_soil());
        for _ in 0..buried {
            bury(&mut g, 0, catalog::forest());
        }
        ready(&mut g, 0, catalog::grizzly_bears());
        ready(&mut g, 0, catalog::grizzly_bears());
        let id = hand(&mut g, 1, catalog::damnation());
        flood(&mut g, 1);
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        g.perform_action(GameAction::PassPriority).unwrap();
        g.perform_action(GameAction::PassPriority).unwrap();
        assert_eq!(g.stack.len(), offers, "{buried} cards before it");
    }
}

/// Kjeldoran Home Guard: gone with its trigger on the stack, the Deserter still comes; dead before it, no trigger.
#[test]
fn the_home_guards_deserter() {
    for (gone_first, deserters) in [(true, 0), (false, 1)] {
        let mut g = pod(2);
        let guard = ready(&mut g, 0, catalog::kjeldoran_home_guard());
        assert!(attack(&mut g, guard, 1));
        if gone_first {
            destroy(&mut g, guard);
        }
        g.step = TurnStep::EndCombat;
        g.fire_step_triggers(TurnStep::EndCombat);
        if !gone_first {
            let ev = g.remove_to_graveyard_with_triggers(guard);
            g.dispatch_triggers_for_events(&ev);
        }
        drain_stack(&mut g);
        assert_eq!(tokens(&g, 0).len(), deserters);
    }
}

/// Daredevil Dragster wrecked with two counters on it, its trigger on the stack: two cards all the same.
#[test]
fn the_dragster_pays_out_from_the_grave() {
    let mut g = pod(2);
    let car = ready(&mut g, 0, catalog::daredevil_dragster());
    let man = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, car, CounterType::Velocity, 2);
    g.perform_action(GameAction::Crew { vehicle: car, crew_creatures: vec![man] }).unwrap();
    drain_stack(&mut g);
    assert!(attack(&mut g, car, 1));
    g.step = TurnStep::EndCombat;
    g.fire_step_triggers(TurnStep::EndCombat);
    assert_eq!(g.stack.len(), 1);
    let ev = g.remove_to_graveyard_with_triggers(car);
    g.dispatch_triggers_for_events(&ev);
    let had = cards(&g, 0);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), had + 2);
}

/// Unidentified Hovership with two of one player's cards under it: that player manifests once.
#[test]
fn one_manifest_a_player_for_the_hovership() {
    let mut g = pod(3);
    let ship = ready(&mut g, 0, catalog::unidentified_hovership());
    for seat in [1, 1, 2] {
        let id = g.add_card_to_exile(seat, catalog::grizzly_bears());
        g.exile.iter_mut().find(|c| c.id == id).unwrap().exiled_with = Some(ship);
    }
    destroy(&mut g, ship);
    let made = |g: &GameState, seat| g.battlefield.iter().filter(|c| c.controller == seat && c.face_down).count();
    assert_eq!([0, 1, 2].map(|s| made(&g, s)), [0, 1, 1]);
}

/// Goliath Hatchery: the creature is your choice; nobody asked, it is the most toxic.
#[test]
fn the_hatchery_chooses_a_creature() {
    for scripted in [true, false] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::goliath_hatchery());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        ready(&mut g, 0, catalog::bilious_skulldweller());
        g.players[1].poison_counters = 3;
        if scripted {
            script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
        }
        let had = cards(&g, 0);
        upkeep(&mut g, 0);
        drain_stack(&mut g);
        assert_eq!(cards(&g, 0) - had, usize::from(!scripted));
    }
}

/// Juxtapose: a player with two permanents tied for greatest chooses which goes.
#[test]
fn juxtapose_ties_are_their_controllers_pick() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::hill_giant());
    let other = ready(&mut g, 1, catalog::gray_ogre());
    // Two of their three-drops tie; seat 1 gives up the second.
    let tied = ready(&mut g, 1, catalog::gray_ogre());
    destroy(&mut g, other);
    let ogre = ready(&mut g, 1, catalog::hill_giant());
    let giants: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Hill Giant").map(|c| c.id).collect();
    script(&mut g, [DecisionAnswer::Cards(vec![ogre])]);
    cast(&mut g, catalog::juxtapose(), &[Target::Player(1)]);
    let seat = |g: &GameState, id| g.battlefield_find(id).unwrap().controller;
    assert_eq!(seat(&g, mine), 1);
    assert_eq!(seat(&g, ogre), 0);
    assert_eq!(seat(&g, giants[0]), 1);
    assert_eq!(seat(&g, tied), 1);
}

/// Call from the Grave picks the graveyard before the card: one creature against nine is even odds.
#[test]
fn a_random_graveyard_before_a_random_card() {
    let mut from_the_small_one = 0;
    for seed in 0..40 {
        let mut g = pod(2);
        g.rng.reseed(seed);
        let lone = bury(&mut g, 0, catalog::hill_giant());
        for _ in 0..9 {
            bury(&mut g, 1, catalog::grizzly_bears());
        }
        cast(&mut g, catalog::call_from_the_grave(), &[]);
        from_the_small_one += usize::from(on_board(&g, lone));
    }
    assert!((10..=30).contains(&from_the_small_one), "{from_the_small_one} of 40");
}
