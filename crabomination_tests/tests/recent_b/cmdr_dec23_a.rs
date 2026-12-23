//! `decks::cmdr_dec23_a` — the plainer Commander cards past EDHREC rank 30,000.

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{EffectContext, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

type Factory = fn() -> CardDefinition;
const M1: CounterType = CounterType::MinusOneMinusOne;
const P1: CounterType = CounterType::PlusOnePlusOne;

fn of_color(c: Color) -> CardDefinition {
    match c {
        Color::White => catalog::savannah_lions(),
        Color::Blue => catalog::merfolk_looter(),
        Color::Black => catalog::walking_corpse(),
        Color::Red => catalog::goblin_piker(),
        Color::Green => catalog::grizzly_bears(),
    }
}

/// A gold creature of `a` and `b`.
fn gold(a: Color, b: Color) -> CardDefinition {
    CardDefinition { color_override: Some(vec![a, b]), ..catalog::grizzly_bears() }
}

#[test]
fn casting_a_color_wakes_them() {
    use Color::*;
    // Each Hatchling sheds one counter a color, and nothing for a third.
    for (def, a, b, other) in [
        (catalog::voracious_hatchling as Factory, White, Black, Green),
        (catalog::belligerent_hatchling, Red, White, Green),
        (catalog::shrewd_hatchling, Blue, Red, Green),
    ] {
        let mut g = pod(2);
        let id = cast(&mut g, def(), &[]);
        assert_eq!((pt(&g, id), count(&g, id, M1)), ((2, 2), 4));
        for (c, left) in [(a, 3), (b, 2), (other, 2)] {
            cast(&mut g, of_color(c), &[]);
            assert_eq!(count(&g, id, M1), left, "{}", def().name);
        }
    }
    for (def, big, lent, keyword) in [
        (catalog::emberstrike_duo as Factory, Black, Red, Keyword::FirstStrike),
        (catalog::thistledown_duo, White, Blue, Keyword::Flying),
        (catalog::safehold_duo, Green, White, Keyword::Vigilance),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let (p, t) = pt(&g, id);
        cast(&mut g, of_color(big), &[]);
        assert_eq!((pt(&g, id), has(&g, id, keyword.clone())), ((p + 1, t + 1), false), "{}", def().name);
        cast(&mut g, of_color(lent), &[]);
        assert_eq!((pt(&g, id), has(&g, id, keyword)), ((p + 1, t + 1), true), "{}", def().name);
    }
    for (def, a, b, stats, keyword) in [
        (catalog::nightsky_mimic as Factory, White, Black, (4, 4), Keyword::Flying),
        (catalog::shorecrasher_mimic, Green, Blue, (5, 3), Keyword::Trample),
        (catalog::riverfall_mimic, Blue, Red, (3, 3), Keyword::Unblockable),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        cast(&mut g, of_color(a), &[]);
        assert_eq!(pt(&g, id), (2, 1), "both colors or nothing");
        cast(&mut g, gold(a, b), &[]);
        assert_eq!((pt(&g, id), has(&g, id, keyword)), (stats, true), "{}", def().name);
    }
    let mut g = pod(2);
    let falcon = ready(&mut g, 0, catalog::loyal_gyrfalcon());
    cast(&mut g, of_color(Red), &[]);
    assert!(has(&g, falcon, Keyword::Defender));
    cast(&mut g, of_color(White), &[]);
    assert!(!has(&g, falcon, Keyword::Defender));
    let demon = ready(&mut g, 0, catalog::illusory_demon());
    cast(&mut g, of_color(Red), &[]);
    assert!(in_graveyard(&g, 0, demon), "any spell of yours");
    // A Giant from anyone.
    let elf = ready(&mut g, 0, catalog::elvish_handservant());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::hill_giant(), &[]);
    assert_eq!(count(&g, elf, P1), 1);
}

/// "Another red spell": the Giant's own cast doesn't count, and a Thief that
/// wasn't cast has no own spell to discount.
#[test]
fn another_spell_of_the_color() {
    let mut g = pod(2);
    let lone = cast(&mut g, catalog::hotheaded_giant(), &[]);
    assert_eq!(count(&g, lone, M1), 2);
    let second = cast(&mut g, catalog::hotheaded_giant(), &[]);
    assert_eq!(count(&g, second, M1), 0, "the first was a red spell");
    let mut g = pod(2);
    cast(&mut g, catalog::dream_thief(), &[]);
    assert_eq!(cards(&g, 0), 0);
    cast(&mut g, of_color(Color::Red), &[]);
    cast(&mut g, catalog::dream_thief(), &[]);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn switched_on_by_the_board() {
    let delirium: fn(&mut GameState) = |g| {
        for def in [catalog::grizzly_bears(), catalog::shock(), catalog::island(), catalog::sol_ring()] {
            bury(g, 0, def);
        }
    };
    let human: fn(&mut GameState) = |g| {
        ready(g, 1, catalog::elite_vanguard());
    };
    let hellbent: fn(&mut GameState) = |g| g.players[0].hand.clear();
    let low: fn(&mut GameState) = |g| g.players[0].life = 5;
    let island: fn(&mut GameState) = |g| {
        ready(g, 1, catalog::island());
    };
    let eight: fn(&mut GameState) = |g| {
        for _ in 0..8 {
            bury(g, 1, catalog::island());
        }
    };
    let theirs: fn(&mut GameState) = |g| g.active_player_idx = 1;
    for (def, flip, off, on, keyword) in [
        (catalog::nimana_skitter_sneak as Factory, eight, (3, 4), (4, 4), Some(Keyword::Menace)),
        (catalog::gathan_raiders, hellbent, (3, 3), (5, 5), None),
        (catalog::backwoods_survivalists, delirium, (4, 3), (5, 4), Some(Keyword::Trample)),
        (catalog::moorland_drifter, delirium, (2, 2), (2, 2), Some(Keyword::Flying)),
        (catalog::paranoid_parish_blade, delirium, (3, 2), (4, 2), Some(Keyword::FirstStrike)),
        (catalog::night_revelers, human, (4, 4), (4, 4), Some(Keyword::Haste)),
        (catalog::wu_admiral, island, (3, 3), (4, 4), None),
        (catalog::hardy_veteran, theirs, (2, 4), (2, 2), None),
        (catalog::wildwood_geist, theirs, (5, 5), (3, 3), None),
        (catalog::nightstalker_engine, delirium, (0, 3), (1, 3), None),
    ] {
        let mut g = pod(2);
        hand(&mut g, 0, catalog::island());
        let id = ready(&mut g, 0, def());
        let name = def().name;
        assert_eq!(pt(&g, id), off, "{name}");
        assert!(keyword.iter().all(|k| !has(&g, id, k.clone())), "{name}");
        flip(&mut g);
        assert_eq!(pt(&g, id), on, "{name}");
        assert!(keyword.iter().all(|k| has(&g, id, k.clone())), "{name}");
    }
    let mut g = pod(2);
    let smith = ready(&mut g, 0, catalog::gavony_ironwright());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    low(&mut g);
    assert_eq!((pt(&g, bear), pt(&g, smith)), ((3, 6), (1, 4)), "other creatures");
    let mut g = pod(2);
    let lions = ready(&mut g, 1, catalog::savannah_lions());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::sulfur_elemental());
    assert_eq!((pt(&g, bear), on_board(&g, lions)), ((2, 2), true));
    assert_eq!(pt(&g, lions), (3, 0));
    // An opponent's chosen board sizes the Lost Order.
    let mut g = pod(3);
    script(&mut g, [DecisionAnswer::Amount(1)]);
    let order = cast(&mut g, catalog::lost_order_of_jarkeld(), &[]);
    let chosen = g.battlefield_find(order).unwrap().chosen_player.expect("an opponent");
    assert_eq!(pt(&g, order), (1, 1));
    for seat in [0, 1, 1, 2, 2] {
        ready(&mut g, seat, catalog::grizzly_bears());
    }
    assert!(chosen != 0 && pt(&g, order) == (3, 3));
    // Riggers, a lifelinker with a counter, and the city's blessing.
    let mut g = pod(2);
    let contender = ready(&mut g, 0, catalog::sigiled_contender());
    assert!(!has(&g, contender, Keyword::Lifelink));
    g.battlefield_find_mut(contender).unwrap().add_counters(P1, 1);
    assert!(has(&g, contender, Keyword::Lifelink));
    let winder = ready(&mut g, 0, catalog::spire_winder());
    for _ in 0..8 {
        ready(&mut g, 0, catalog::island());
    }
    g.check_state_based_actions();
    assert_eq!(pt(&g, winder), (3, 4), "ten permanents");
}

/// A creature of `defender`'s blocks, or can't.
#[test]
fn who_may_block_whom() {
    let two = catalog::grizzly_bears as Factory;
    for (attacker, no, yes) in [
        (catalog::fleet_footed_monk as Factory, two, catalog::llanowar_elves as Factory),
        (catalog::rampart_smasher, catalog::wall_of_wood, two),
        (catalog::river_darter, catalog::colossal_dreadmaw, two),
        (catalog::mudbrawler_raiders, catalog::merfolk_looter, two),
        (catalog::barrenton_cragtreads, catalog::goblin_piker, two),
        (catalog::sacred_knight, catalog::goblin_piker, two),
        (catalog::prowling_nightstalker, two, catalog::walking_corpse),
        (catalog::greater_stone_spirit, catalog::air_elemental, two),
    ] {
        for (blocker, may) in [(no, false), (yes, true)] {
            let mut g = pod(2);
            let a = ready(&mut g, 0, attacker());
            let b = ready(&mut g, 1, blocker());
            assert!(attack(&mut g, a, 1));
            assert_eq!(block(&mut g, &[(b, a)]), may, "{} / {}", attacker().name, blocker().name);
        }
    }
    for (blocker, no, yes) in [
        (catalog::hinterland_drake as Factory, catalog::ornithopter as Factory, two),
        (catalog::cyclops_tyrant, two, catalog::hill_giant),
        (catalog::brassclaw_orcs, two, catalog::llanowar_elves),
        (catalog::stormcloud_djinn, two, catalog::air_elemental),
    ] {
        for (attacker, may) in [(no, false), (yes, true)] {
            let mut g = pod(2);
            let a = ready(&mut g, 0, attacker());
            let b = ready(&mut g, 1, blocker());
            assert!(attack(&mut g, a, 1));
            assert_eq!(block(&mut g, &[(b, a)]), may, "{} / {}", attacker().name, blocker().name);
        }
    }
    // Snow landwalk reads a snow land of the type (CR 702.14c).
    for (walker, plain, snow) in [
        (catalog::legions_of_lim_dul as Factory, catalog::swamp as Factory, catalog::snow_covered_swamp as Factory),
        (catalog::rime_dryad, catalog::forest, catalog::snow_covered_forest),
    ] {
        for (land, may) in [(plain, true), (snow, false)] {
            let mut g = pod(2);
            let a = ready(&mut g, 0, walker());
            let b = ready(&mut g, 1, two());
            ready(&mut g, 1, land());
            assert!(attack(&mut g, a, 1));
            assert_eq!(block(&mut g, &[(b, a)]), may, "{}", walker().name);
        }
    }
}

#[test]
fn who_may_attack() {
    for (def, land) in [
        (catalog::deep_sea_serpent as Factory, catalog::island as Factory),
        (catalog::red_cliffs_armada, catalog::island),
        (catalog::steam_frigate, catalog::island),
        (catalog::ethereal_whiskergill, catalog::island),
        (catalog::vodalian_knights, catalog::island),
        (catalog::bog_serpent, catalog::swamp),
    ] {
        let mut g = pod(3);
        ready(&mut g, 0, land());
        ready(&mut g, 2, land());
        let id = ready(&mut g, 0, def());
        assert!(!attack(&mut g.clone(), id, 1), "{} into no {}", def().name, land().name);
        assert!(attack(&mut g, id, 2), "{}", def().name);
    }
    // The last Island or Swamp going takes these with it.
    for (def, land) in [
        (catalog::vodalian_knights as Factory, catalog::island as Factory),
        (catalog::bog_serpent, catalog::swamp),
    ] {
        let mut g = pod(2);
        let land = ready(&mut g, 0, land());
        let id = ready(&mut g, 0, def());
        g.check_state_based_actions();
        drain_stack(&mut g);
        assert!(on_board(&g, id));
        destroy(&mut g, land);
        g.check_state_based_actions();
        drain_stack(&mut g);
        assert!(in_graveyard(&g, 0, id), "{}", def().name);
    }
    let mut g = pod(2);
    let serpent = ready(&mut g, 0, catalog::steelclad_serpent());
    assert!(!attack(&mut g.clone(), serpent, 1), "it doesn't count itself");
    ready(&mut g, 0, catalog::sol_ring());
    assert!(attack(&mut g, serpent, 1));
    // Formidable lets the Watcher off its post.
    let mut g = pod(2);
    let watcher = ready(&mut g, 0, catalog::glade_watcher());
    assert!(!activate(&mut g, watcher, 0, &[]) && !attack(&mut g.clone(), watcher, 1));
    ready(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, watcher, 0, &[]) && attack(&mut g, watcher, 1));
    // Qal Sisma Behemoth pays 2 to attack.
    let mut g = pod(2);
    let ogre = ready(&mut g, 0, catalog::qal_sisma_behemoth());
    g.players[0].mana_pool = Default::default();
    assert!(!attack(&mut g.clone(), ogre, 1));
    flood(&mut g, 0);
    assert!(attack(&mut g, ogre, 1));
}

/// (card, targets a creature?, what it becomes, a keyword it lends)
#[test]
fn activated_pumps() {
    for (def, index, theirs, before, after, keyword) in [
        (catalog::lantern_spirit as Factory, 0, false, None, None, None),
        (catalog::crossroads_consecrator, 0, true, Some(catalog::elite_vanguard as Factory), Some((3, 2)), None),
        (catalog::merrow_grimeblotter, 0, true, Some(catalog::grizzly_bears), Some((0, 2)), None),
        (catalog::minion_of_tevesh_szat, 0, true, Some(catalog::hill_giant), Some((6, 1)), None),
        (catalog::esper_battlemage, 1, true, Some(catalog::grizzly_bears), Some((1, 1)), None),
        (catalog::celestial_sword, 0, true, Some(catalog::grizzly_bears), Some((5, 5)), None),
        (catalog::whalebone_glider, 0, true, Some(catalog::grizzly_bears), Some((2, 2)), Some(Keyword::Flying)),
        (catalog::lowland_oaf, 0, true, Some(catalog::goblin_piker), Some((3, 1)), Some(Keyword::Flying)),
        (catalog::kelsinko_ranger, 0, true, Some(catalog::grizzly_bears), Some((2, 2)), Some(Keyword::FirstStrike)),
        (catalog::krovikan_elementalist, 0, true, Some(catalog::grizzly_bears), Some((3, 2)), None),
        (catalog::krovikan_elementalist, 1, true, Some(catalog::grizzly_bears), Some((2, 2)), Some(Keyword::Flying)),
        (catalog::zelyon_sword, 0, true, Some(catalog::grizzly_bears), Some((4, 2)), None),
        (catalog::spirit_shield, 0, true, Some(catalog::grizzly_bears), Some((2, 4)), None),
        (catalog::trigon_of_rage, 1, true, Some(catalog::grizzly_bears), Some((5, 2)), None),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let Some(before) = before else {
            assert!(activate(&mut g, id, index, &[]) && in_hand(&g, 0, id));
            continue;
        };
        let mate = ready(&mut g, 0, before());
        g.battlefield_find_mut(id).unwrap().tapped = def().name == "Merrow Grimeblotter";
        g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Charge, 1);
        if def().name == "Crossroads Consecrator" {
            assert!(!activate(&mut g, id, index, &[perm(mate)]), "attacking only");
            assert!(attack(&mut g, mate, 1));
        }
        assert!(theirs && activate(&mut g, id, index, &[perm(mate)]), "{}", def().name);
        assert_eq!(Some(pt(&g, mate)), after, "{}", def().name);
        assert!(keyword.iter().all(|k| has(&g, mate, k.clone())), "{}", def().name);
    }
    // Self-pumps.
    for (def, after, keyword) in [
        (catalog::merrow_wavebreakers as Factory, (3, 3), Some(Keyword::Flying)),
        (catalog::vectis_agents, (2, 3), Some(Keyword::Unblockable)),
        (catalog::soldevi_simulacrum, (3, 4), None),
        (catalog::vodalian_knights, (2, 2), Some(Keyword::Flying)),
        (catalog::paragon_of_the_amesha, (5, 5), Some(Keyword::Lifelink)),
        (catalog::wandering_goblins, (2, 3), None),
        (catalog::sunbathing_rootwalla, (4, 4), None),
        (catalog::topan_ascetic, (3, 3), None),
        (catalog::karplusan_giant, (4, 4), None),
        (catalog::stormcloud_djinn, (5, 3), None),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        ready(&mut g, 0, catalog::island());
        ready(&mut g, 0, catalog::snow_covered_forest());
        ready(&mut g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(id).unwrap().tapped = def().name == "Merrow Wavebreakers";
        assert!(activate(&mut g, id, 0, &[]), "{}", def().name);
        assert_eq!(pt(&g, id), after, "{}", def().name);
        assert!(keyword.iter().all(|k| has(&g, id, k.clone())), "{}", def().name);
        let once = def().name == "Sunbathing Rootwalla";
        let spent = matches!(def().name, "Merrow Wavebreakers" | "Topan Ascetic" | "Karplusan Giant");
        assert_eq!(activate(&mut g, id, 0, &[]), !once && !spent, "{}", def().name);
    }
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::paragon_of_the_amesha());
    activate(&mut g, angel, 0, &[]);
    assert_eq!(*g.computed_permanent(angel).unwrap().subtypes().creature_types, [CreatureType::Angel]);
    // The Pouncer waits for an opposing flier; the Ski Patrol for a snow Mountain.
    let mut g = pod(2);
    let cat = ready(&mut g, 0, catalog::groundling_pouncer());
    let ski = ready(&mut g, 0, catalog::goblin_ski_patrol());
    ready(&mut g, 0, catalog::mountain());
    assert!(!activate(&mut g, cat, 0, &[]) && !activate(&mut g, ski, 0, &[]));
    ready(&mut g, 1, catalog::air_elemental());
    ready(&mut g, 0, catalog::snow_covered_mountain());
    assert!(activate(&mut g, cat, 0, &[]) && activate(&mut g, ski, 0, &[]));
    assert_eq!((pt(&g, cat), pt(&g, ski)), ((3, 4), (3, 1)));
    assert!(!activate(&mut g, ski, 0, &[]), "only once");
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, ski));
    // The Sword's pump and the Oaf's lift cost the creature at the next end step.
    for (def, mate) in [
        (catalog::celestial_sword as Factory, catalog::hill_giant as Factory),
        (catalog::lowland_oaf, catalog::goblin_piker),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let mate = ready(&mut g, 0, mate());
        assert!(activate(&mut g, id, 0, &[perm(mate)]));
        end_step(&mut g, 0);
        assert!(in_graveyard(&g, 0, mate) && on_board(&g, id));
    }
}

/// CR 508.1c / 611.2b — the pump lasts while the Sword stays tapped.
#[test]
fn zelyon_sword_lets_go_when_it_untaps() {
    let mut g = pod(2);
    let sword = ready(&mut g, 0, catalog::zelyon_sword());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, sword, 0, &[perm(bear)]));
    end_step(&mut g, 0);
    assert_eq!(pt(&g, bear), (4, 2));
    g.battlefield_find_mut(sword).unwrap().tapped = false;
    g.check_state_based_actions();
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn damage_and_removal() {
    let bear = catalog::grizzly_bears as Factory;
    let giant = catalog::hill_giant as Factory;
    // (spell, what it kills, what it can't touch, seat 0's life after)
    for (def, victim, spared, after) in [
        (catalog::rekindled_flame as Factory, giant, None, 20),
        (catalog::smiting_helix, giant, None, 23),
        (catalog::vampiric_feast, giant, None, 24),
        (catalog::resounding_thunder, giant, None, 20),
        (catalog::burning_cloak, bear, None, 20),
        (catalog::vertigo, catalog::storm_crow, Some(giant), 20),
        (catalog::strangling_soot, giant, Some(catalog::air_elemental as Factory), 20),
        (catalog::stream_of_acid, bear, Some(catalog::walking_corpse), 20),
        (catalog::stream_of_acid, catalog::island, Some(catalog::sol_ring), 20),
        (catalog::nissas_defeat, catalog::forest, Some(catalog::island), 20),
        (catalog::scorch_the_fields, catalog::island, Some(bear), 20),
        (catalog::gloomlance, giant, None, 20),
        (catalog::consuming_bonfire, giant, None, 20),
        (catalog::wretched_banquet, bear, None, 20),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 1, victim());
        let other = ready(&mut g, 1, catalog::craw_wurm());
        if let Some(spared) = spared {
            let out = ready(&mut g, 1, spared());
            assert!(!legal(&g, def(), &[perm(out)]), "{}", def().name);
        }
        let spell = hand(&mut g, 0, def());
        assert!(cast_x(&mut g, spell, &[perm(id)], None, Some(0)), "{}", def().name);
        assert!(in_graveyard(&g, 1, id) && on_board(&g, other), "{}", def().name);
        assert_eq!(life(&g, 0), after, "{}", def().name);
    }
    // Wretched Banquet may be aimed at anything and checks as it resolves.
    let mut g = pod(2);
    let big = ready(&mut g, 1, giant());
    ready(&mut g, 0, bear());
    cast(&mut g, catalog::wretched_banquet(), &[perm(big)]);
    assert!(on_board(&g, big), "not the least power");
    // Gloomlance makes a green or white creature's controller discard.
    for (def, left) in [(bear, 0), (giant, 1)] {
        let mut g = pod(2);
        hand(&mut g, 1, catalog::island());
        let id = ready(&mut g, 1, def());
        cast(&mut g, catalog::gloomlance(), &[perm(id)]);
        assert_eq!(cards(&g, 1), left, "{}", def().name);
    }
    // Scorch the Fields burns every Human.
    let mut g = pod(2);
    let (land, human) = (ready(&mut g, 1, catalog::island()), ready(&mut g, 0, catalog::elite_vanguard()));
    cast(&mut g, catalog::scorch_the_fields(), &[perm(land)]);
    assert!(in_graveyard(&g, 0, human));
    // Fumarole: 3 life, a creature and a land.
    let mut g = pod(2);
    let (land, body) = (ready(&mut g, 1, catalog::island()), ready(&mut g, 1, giant()));
    cast(&mut g, catalog::fumarole(), &[perm(body), perm(land)]);
    assert!(in_graveyard(&g, 1, land) && in_graveyard(&g, 1, body) && life(&g, 0) == 17);
    // Consuming Bonfire's second mode: 7 to a Treefolk.
    let mut g = pod(2);
    let tree = ready(&mut g, 1, CardDefinition { toughness: 7, ..catalog::ironroot_treefolk() });
    let fire = hand(&mut g, 0, catalog::consuming_bonfire());
    assert!(cast_x(&mut g, fire, &[perm(tree)], None, Some(1)) && in_graveyard(&g, 1, tree));
    // Corpse Lunge throws the exiled creature's power.
    let mut g = pod(2);
    let buried = bury(&mut g, 0, giant());
    let victim = ready(&mut g, 1, giant());
    cast(&mut g, catalog::corpse_lunge(), &[perm(victim)]);
    assert!(in_graveyard(&g, 1, victim) && exiled(&g, buried));
    // Avalanche: X snow lands.
    let mut g = pod(2);
    let snow: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::snow_covered_forest())).collect();
    let bare = ready(&mut g, 1, catalog::forest());
    assert!(!legal(&g, catalog::avalanche(), &[perm(bare)]));
    let spell = hand(&mut g, 0, catalog::avalanche());
    assert!(cast_x(&mut g, spell, &[perm(snow[0]), perm(snow[1])], Some(2), None));
    assert!(snow.iter().all(|&l| in_graveyard(&g, 1, l)));
}

#[test]
fn combat_tricks_read_the_combat() {
    // The two "only if you've been attacked" spells (CR 601.3).
    let mut g = pod(2);
    g.active_player_idx = 1;
    let raider = ready(&mut g, 1, catalog::goblin_piker());
    let idle = ready(&mut g, 1, catalog::goblin_piker());
    for def in [catalog::remove as Factory, catalog::scorching_winds] {
        let targets = if def().name == "Remove" { vec![perm(raider)] } else { vec![] };
        assert!(!legal(&g, def(), &targets), "{}", def().name);
    }
    assert!(attack(&mut g, raider, 0));
    let mut h = g.clone();
    cast(&mut h, catalog::remove(), &[perm(raider)]);
    assert!(in_hand(&h, 1, raider));
    cast(&mut g, catalog::scorching_winds(), &[]);
    assert!(in_graveyard(&g, 1, raider) && on_board(&g, idle));
    // Attacking or blocking creatures only, of the color named.
    let mut g = pod(2);
    let lions = ready(&mut g, 0, catalog::savannah_lions());
    let corpse = ready(&mut g, 1, catalog::walking_corpse());
    assert!(!legal(&g, catalog::gideons_defeat(), &[perm(lions)]));
    assert!(attack(&mut g, lions, 1) && block(&mut g, &[(corpse, lions)]));
    let mut h = g.clone();
    cast(&mut h, catalog::gideons_defeat(), &[perm(lions)]);
    assert!(exiled(&h, lions) && life(&h, 0) == 20);
    cast(&mut g, catalog::surge_of_righteousness(), &[perm(corpse)]);
    assert!(in_graveyard(&g, 1, corpse) && life(&g, 0) == 22);
    // Deft Dismissal divides 3; Ignite Disorder wants white or blue.
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::savannah_lions()), ready(&mut g, 0, catalog::goblin_piker()));
    assert!(!legal(&g, catalog::ignite_disorder(), &[perm(b)]) && legal(&g, catalog::ignite_disorder(), &[perm(a)]));
    assert!(!legal(&g, catalog::deft_dismissal(), &[perm(a)]));
    assert!(attack_all(&mut g, &[(a, 1), (b, 1)]) && legal(&g, catalog::deft_dismissal(), &[perm(a), perm(b)]));
    // The defensive enchantments.
    let mut g = pod(2);
    let fort = ready(&mut g, 0, catalog::elven_fortress());
    let pact = ready(&mut g, 0, catalog::unlikely_alliance());
    let (a, b) = (ready(&mut g, 0, catalog::goblin_piker()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(!activate(&mut g, fort, 0, &[perm(b)]) && activate(&mut g, pact, 0, &[perm(a)]));
    assert_eq!(pt(&g, a), (2, 3));
    assert!(attack(&mut g, a, 1) && block(&mut g, &[(b, a)]));
    assert!(!activate(&mut g, pact, 0, &[perm(a)]) && activate(&mut g, fort, 0, &[perm(b)]));
    assert_eq!(pt(&g, b), (2, 3));
}

#[test]
fn bounce_and_tuck() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::temporal_eddy(), &[perm(bear)]);
    assert_eq!(g.players[1].library[0].id, bear);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    assert!(!legal(&g, catalog::temporal_eddy(), &[perm(ring)]));
    cast(&mut g, catalog::resounding_wave(), &[perm(ring)]);
    assert!(in_hand(&g, 1, ring));
    let ground = ready(&mut g, 0, catalog::hallowed_ground());
    let (snow, bare) = (ready(&mut g, 0, catalog::snow_covered_forest()), ready(&mut g, 0, catalog::forest()));
    assert!(!activate(&mut g, ground, 0, &[perm(snow)]) && activate(&mut g, ground, 0, &[perm(bare)]));
    assert!(in_hand(&g, 0, bare));
    let clique = ready(&mut g, 0, catalog::fencer_clique());
    assert!(activate(&mut g, clique, 0, &[]) && g.players[0].library[0].id == clique);
    let spirit = ready(&mut g, 0, catalog::flickering_spirit());
    g.battlefield_find_mut(spirit).unwrap().add_counters(P1, 1);
    assert!(activate(&mut g, spirit, 0, &[]) && pt(&g, spirit) == (2, 2));
    // The Vortex takes up to two and finds the planeswalker.
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    cast(&mut g, catalog::rhythmic_water_vortex(), &[perm(a), perm(b)]);
    assert_eq!(cards(&g, 1), 2);
    // The Gargantuan puts back a creature of yours, itself if it must.
    let mut g = pod(2);
    let beast = cast(&mut g, catalog::nulltread_gargantuan(), &[]);
    assert_eq!(g.players[0].library[0].id, beast);
}

/// CR 702.29c — cycling draws, and the "when you cycle" trigger is its own.
#[test]
fn cycled_or_cast() {
    fn cycle(g: &mut GameState, def: CardDefinition, answers: Vec<DecisionAnswer>) {
        let id = hand(g, 0, def);
        flood(g, 0);
        script(g, answers);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::Cycle { card_id: id, x_value: None }).unwrap();
        drain_stack(g);
        assert_eq!(cards(g, 0), 1, "a card for it");
    }
    let at = |ids: Vec<CardId>| {
        ids.into_iter().map(|id| DecisionAnswer::Target(perm(id))).collect::<Vec<_>>()
    };
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::sol_ring()));
    cycle(&mut g, catalog::resounding_wave(), at(vec![a, b]));
    assert!(in_hand(&g, 1, a) && in_hand(&g, 1, b));
    let mut g = pod(2);
    let big = ready(&mut g, 1, catalog::craw_wurm());
    cycle(&mut g, catalog::resounding_thunder(), at(vec![big]));
    assert!(on_board(&g, big) != (life(&g, 1) == 20), "six damage somewhere");
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    cycle(&mut g, catalog::resounding_roar(), at(vec![mine]));
    assert_eq!(pt(&g, mine), (8, 8));
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &[(a, 0), (b, 0)]));
    cycle(&mut g, catalog::resounding_silence(), at(vec![a, b]));
    assert!(exiled(&g, a) && exiled(&g, b));
    // The Sojourners do the same thing cycled or dying.
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let mut answers = vec![yes()];
    answers.extend(at(vec![mine]));
    answers.push(yes());
    cycle(&mut g, catalog::naya_sojourners(), answers);
    assert_eq!(count(&g, mine, P1), 1);
    for (def, seen) in [
        (catalog::jund_sojourners as Factory, (19, 1)),
        (catalog::grixis_sojourners, (20, 0)),
    ] {
        let mut g = pod(2);
        bury(&mut g, 1, catalog::island());
        let id = ready(&mut g, 0, def());
        script(&mut g, [yes(), yes()]);
        destroy(&mut g, id);
        let mine = g.players[0].graveyard.len();
        let theirs = g.players[1].graveyard.len();
        if seen.0 == 19 {
            assert_eq!((life(&g, 1), theirs), seen, "{}", def().name);
        } else {
            assert_eq!(mine + theirs, 1, "{}: one of the two cards", def().name);
        }
    }
}

#[test]
fn enters_abilities() {
    // "You may destroy target …", and what it can't take.
    for (def, victim, safe) in [
        (catalog::slayer_of_the_wicked as Factory, catalog::walking_corpse as Factory, catalog::hill_giant as Factory),
        (catalog::bala_ged_scorpion, catalog::llanowar_elves, catalog::grizzly_bears),
        (catalog::fleshpulper_giant, catalog::grizzly_bears, catalog::hill_giant),
        (catalog::marshdrinker_giant, catalog::swamp, catalog::forest),
    ] {
        let mut g = pod(2);
        let safe = ready(&mut g, 1, safe());
        let victim = ready(&mut g, 1, victim());
        script(&mut g, [yes(), yes()]);
        cast(&mut g, def(), &[]);
        assert!(in_graveyard(&g, 1, victim) && on_board(&g, safe), "{}", def().name);
    }
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::llanowar_elves());
    script(&mut g, [DecisionAnswer::Target(perm(mine))]);
    cast(&mut g, catalog::cultbrand_cinder(), &[]);
    assert!(in_graveyard(&g, 0, mine));
    // Metalcraft counts as it enters and as it resolves (CR 603.4).
    for artifacts in [2, 3] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        for _ in 0..artifacts {
            ready(&mut g, 0, catalog::sol_ring());
        }
        let on = artifacts == 3;
        let raider = cast(&mut g, catalog::blade_tribe_berserkers(), &[]);
        assert_eq!((pt(&g, raider), has(&g, raider, Keyword::Haste)), (if on { (6, 6) } else { (3, 3) }, on));
        cast(&mut g, catalog::lumengrid_drake(), &[]);
        assert_eq!(g.battlefield.iter().filter(|c| c.id == bear || c.id == raider).count(), if on { 1 } else { 2 });
    }
    // The tolls: a discard of the kind named, or the creature.
    for (def, pays, short) in [
        (catalog::mercenary_knight as Factory, catalog::grizzly_bears as Factory, catalog::island as Factory),
        (catalog::thundering_wurm, catalog::island, catalog::grizzly_bears),
    ] {
        for (card, stays) in [(pays, true), (short, false)] {
            let mut g = pod(2);
            hand(&mut g, 0, card());
            script(&mut g, [yes()]);
            let id = cast(&mut g, def(), &[]);
            assert_eq!((on_board(&g, id), cards(&g, 0)), (stays, usize::from(!stays)), "{}", def().name);
        }
    }
    let mut g = pod(2);
    let horde = cast(&mut g, catalog::pillaging_horde(), &[]);
    assert!(in_graveyard(&g, 0, horde), "no card to discard");
    for forests in [2, 3] {
        let mut g = pod(2);
        for _ in 0..forests {
            ready(&mut g, 0, catalog::forest());
        }
        script(&mut g, [yes()]);
        let force = cast(&mut g, catalog::primeval_force(), &[]);
        assert_eq!(on_board(&g, force), forests == 3);
    }
    // Chrome Replicator wants a matching pair of nontoken permanents.
    for pair in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::grizzly_bears());
        ready(&mut g, 0, if pair { catalog::grizzly_bears() } else { catalog::hill_giant() });
        cast(&mut g, catalog::chrome_replicator(), &[]);
        assert_eq!(tokens(&g, 0).len(), usize::from(pair));
    }
    // Supply Caravan and a tapped creature.
    for t in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().tapped = t;
        cast(&mut g, catalog::supply_caravan(), &[]);
        assert_eq!(tokens(&g, 0).len(), usize::from(t));
    }
    // Woodland Sleuth with and without a death this turn.
    for died in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if died {
            destroy(&mut g, bear);
        } else {
            bury(&mut g, 0, catalog::grizzly_bears());
        }
        cast(&mut g, catalog::woodland_sleuth(), &[]);
        assert_eq!(cards(&g, 0), usize::from(died));
    }
    // Night Market Aeronaut: revolt.
    let mut g = pod(2);
    let first = cast(&mut g, catalog::night_market_aeronaut(), &[]);
    assert_eq!(count(&g, first, P1), 0);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    let second = cast(&mut g, catalog::night_market_aeronaut(), &[]);
    assert_eq!(count(&g, second, P1), 1);
    // The Herd fetches its own; the Manticore marks one and burns another.
    let mut g = pod(2);
    let other = g.add_card_to_library(0, catalog::aurochs());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(other))]);
    cast(&mut g, catalog::aurochs_herd(), &[]);
    assert_eq!(cards(&g, 0), 1);
    let mut g = pod(2);
    let manticore = cast(&mut g, catalog::manticore_of_the_gauntlet(), &[]);
    assert_eq!((count(&g, manticore, M1), life(&g, 1)), (1, 17));
    let mut g = pod(2);
    let lone = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::predatory_nightstalker(), &[]);
    assert!(in_graveyard(&g, 1, lone));
    // Everyone on your side of the table grows with the Lightsmith.
    let mut g = pod(2);
    let (mine, theirs) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::dwarven_lightsmith(), &[]);
    assert_eq!((pt(&g, mine), pt(&g, theirs)), ((3, 3), (2, 2)));
    // Pyknite's card comes at the next turn's upkeep.
    let mut g = pod(2);
    cast(&mut g, catalog::pyknite(), &[]);
    assert_eq!(cards(&g, 0), 0);
    g.turn_number += 1;
    upkeep(&mut g, 1);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn upkeep_abilities() {
    // Pay, or tap.
    for (answer, state) in [(true, (18, false)), (false, (20, true))] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::sangrophage());
        script(&mut g, [DecisionAnswer::Bool(answer)]);
        upkeep(&mut g, 0);
        assert_eq!((life(&g, 0), tapped(&g, id)), state);
    }
    // The Masticore eats a card a turn; Deep Spawn mills two.
    for full in [false, true] {
        let mut g = pod(2);
        if full {
            hand(&mut g, 0, catalog::island());
        } else {
            g.players[0].library.truncate(1);
        }
        let masticore = ready(&mut g, 0, catalog::molten_tail_masticore());
        let spawn = ready(&mut g, 0, catalog::deep_spawn());
        script(&mut g, [yes(), yes(), yes()]);
        upkeep(&mut g, 0);
        assert_eq!((on_board(&g, masticore), on_board(&g, spawn)), (full, full));
    }
    // Minion: {B}{B} or 2 damage. Earthlink: {2}, or gone.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::minion_of_tevesh_szat());
    let link = ready(&mut g, 0, catalog::earthlink());
    script(&mut g, []);
    upkeep(&mut g, 0);
    assert!(life(&g, 0) == 18 && in_graveyard(&g, 0, link));
    // Each death costs that creature's controller a land.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::earthlink());
    let (land, bear) = (ready(&mut g, 1, catalog::island()), ready(&mut g, 1, catalog::grizzly_bears()));
    ready(&mut g, 0, catalog::island());
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 1, land) && g.players[0].graveyard.is_empty());
    // Rekindled Flame comes back once an opponent's hand is empty.
    for empty in [false, true] {
        let mut g = pod(2);
        if !empty {
            hand(&mut g, 1, catalog::island());
        }
        let flame = bury(&mut g, 0, catalog::rekindled_flame());
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(in_hand(&g, 0, flame), empty);
    }
    // Essence Flare wears its host down on the host's controller's upkeep.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::essence_flare(), &[perm(bear)]);
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, bear), (4, 2));
    upkeep(&mut g, 1);
    assert_eq!(pt(&g, bear), (4, 1));
    // Shyft picks its colors.
    let mut g = pod(2);
    let shyft = ready(&mut g, 0, catalog::shyft());
    script(&mut g, [yes(), DecisionAnswer::Color(Color::Red)]);
    upkeep(&mut g, 0);
    assert!(!g.computed_permanent(shyft).unwrap().colors.contains(&Color::Blue));
}

/// The depletion duals: tapped for mana, they sit out the next untap step.
#[test]
fn depletion_lands_rest_a_turn() {
    for (def, a, b) in [
        (catalog::veldt as Factory, Color::Green, Color::White),
        (catalog::timberline_ridge, Color::Red, Color::Green),
        (catalog::river_delta, Color::Blue, Color::Black),
        (catalog::land_cap, Color::White, Color::Blue),
    ] {
        for c in [a, b] {
            let mut g = pod(2);
            let land = ready(&mut g, 0, def());
            script(&mut g, [DecisionAnswer::Color(c)]);
            g.priority.player_with_priority = 0;
            g.perform_action(GameAction::ActivateAbility {
                card_id: land,
                ability_index: 0,
                target: None,
                additional_targets: vec![],
                x_value: None,
                mode: None,
            })
            .unwrap();
            assert_eq!(g.players[0].mana_pool.amount(c), 1, "{} {c:?}", def().name);
            assert_eq!(count(&g, land, CounterType::Depletion), 1);
            g.do_untap();
            assert!(tapped(&g, land));
            upkeep(&mut g, 0);
            g.do_untap();
            assert!(!tapped(&g, land), "{}", def().name);
        }
    }
}

#[test]
fn attack_abilities() {
    // (card, stats while attacking)
    for (def, after) in [
        (catalog::benalish_veteran as Factory, (3, 3)),
        (catalog::reckless_pangolin, (3, 3)),
        (catalog::bramble_creeper, (5, 3)),
        (catalog::unchained_berserker, (3, 1)),
        (catalog::lunk_errant, (5, 5)),
        (catalog::skyline_scout, (2, 1)),
        (catalog::aurochs, (2, 3)),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        flood(&mut g, 0);
        script(&mut g, [yes()]);
        assert!(attack(&mut g, id, 1), "{}", def().name);
        assert_eq!(pt(&g, id), after, "{}", def().name);
        assert_eq!(has(&g, id, Keyword::Flying), def().name == "Skyline Scout");
    }
    // Two Aurochs and a Bear: the other Aurochs counts.
    let mut g = pod(2);
    let ids: Vec<_> = [catalog::aurochs(), catalog::aurochs_herd(), catalog::grizzly_bears()]
        .into_iter()
        .map(|d| ready(&mut g, 0, d))
        .collect();
    assert!(attack_all(&mut g, &ids.iter().map(|&i| (i, 1)).collect::<Vec<_>>()));
    assert_eq!((pt(&g, ids[0]), pt(&g, ids[1])), ((3, 3), (5, 4)));
    // Alone, or not: Lunk Errant and the Infantry.
    let mut g = pod(2);
    let (lunk, foot) = (ready(&mut g, 0, catalog::lunk_errant()), ready(&mut g, 0, catalog::yuan_shaos_infantry()));
    let mut h = g.clone();
    assert!(attack(&mut h, foot, 1) && has(&h, foot, Keyword::Unblockable));
    assert!(attack_all(&mut g, &[(lunk, 1), (foot, 1)]));
    assert!(pt(&g, lunk) == (4, 4) && !has(&g, foot, Keyword::Unblockable));
    // Sickle Dancer beside another Warrior.
    for mate in [false, true] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::sickle_dancer());
        if mate {
            ready(&mut g, 0, catalog::sickle_dancer());
        }
        assert!(attack(&mut g, id, 1) && pt(&g, id) == if mate { (4, 3) } else { (3, 2) });
    }
    // What the defending player suffers, at a table of three.
    let mut g = pod(3);
    for seat in [1, 2] {
        hand(&mut g, seat, catalog::island());
    }
    let specter = ready(&mut g, 0, catalog::shrieking_specter());
    let spirit = ready(&mut g, 0, catalog::sibilant_spirit());
    script(&mut g, [yes()]);
    assert!(attack_all(&mut g, &[(specter, 2), (spirit, 1)]));
    assert_eq!((cards(&g, 1), cards(&g, 2)), (2, 0));
    // The Leviathan needs an Island each time.
    let mut g = pod(2);
    let leviathan = ready(&mut g, 0, catalog::thing_from_the_deep());
    ready(&mut g, 0, catalog::island());
    script(&mut g, [yes(), yes()]);
    assert!(attack(&mut g, leviathan, 1) && on_board(&g, leviathan));
    g.battlefield_find_mut(leviathan).unwrap().tapped = false;
    g.attacking.clear();
    assert!(attack(&mut g, leviathan, 1) && in_graveyard(&g, 0, leviathan));
    // A Crane's peck.
    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let crane = ready(&mut g, 0, catalog::fire_omen_crane());
    assert!(attack(&mut g, crane, 1) && in_graveyard(&g, 1, elf));
}

/// CR 510.1c — an unblocked attacker that takes the offer assigns no combat damage.
#[test]
fn unblocked_attackers_trade_their_damage() {
    let run = |def: Factory, setup: &dyn Fn(&mut GameState), answers: Vec<DecisionAnswer>| {
        let mut g = pod(3);
        setup(&mut g);
        let id = ready(&mut g, 0, def());
        script(&mut g, answers);
        assert!(attack(&mut g, id, 1));
        combat(&mut g);
        (g, id)
    };
    let (g, _) = run(catalog::keeper_of_tresserhorn, &|_| {}, vec![]);
    assert_eq!((life(&g, 1), life(&g, 2)), (18, 20));
    let giant = |g: &mut GameState| {
        ready(g, 1, catalog::hill_giant());
        ready(g, 1, catalog::island());
    };
    let (g, _) = run(catalog::farrels_zealot, &giant, vec![yes()]);
    assert_eq!((life(&g, 1), g.players[1].graveyard.len()), (20, 1));
    let (mut g, squatter) = run(catalog::orcish_squatters, &giant, vec![yes()]);
    let land = g.battlefield.iter().find(|c| c.definition.name == "Island").unwrap().id;
    assert_eq!((life(&g, 1), g.battlefield_find(land).unwrap().controller), (20, 0));
    destroy(&mut g, squatter);
    assert_eq!(g.computed_permanent(land).unwrap().controller, 1, "while you control the Squatters");
    // Declining, the Zealot hits for 2.
    let (g, _) = run(catalog::farrels_zealot, &giant, vec![DecisionAnswer::Bool(false)]);
    assert_eq!(life(&g, 1), 18);
    // The Cloak belongs to the Aura's controller.
    let mut g = pod(2);
    hand(&mut g, 1, catalog::island());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::cloak_of_confusion(), &[perm(bear)]);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!((life(&g, 1), cards(&g, 1)), (20, 0));
}

#[test]
fn blocking_abilities() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::hill_giant()), ready(&mut g, 1, catalog::royal_trooper()));
    assert!(attack(&mut g, a, 1) && block(&mut g, &[(b, a)]) && pt(&g, b) == (4, 4));
    // Slinking Giant shrinks either way; the Cohort denies regeneration.
    for attacks in [false, true] {
        let mut g = pod(2);
        let (mine, theirs) = if attacks {
            (catalog::slinking_giant(), catalog::hill_giant())
        } else {
            (catalog::hill_giant(), catalog::slinking_giant())
        };
        let (a, b) = (ready(&mut g, 0, mine), ready(&mut g, 1, theirs));
        assert!(attack(&mut g, a, 1) && block(&mut g, &[(b, a)]));
        assert_eq!(pt(&g, if attacks { a } else { b }), (1, 4));
    }
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::lim_duls_cohort()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(attack(&mut g, a, 1) && block(&mut g, &[(b, a)]));
    let ctx = EffectContext::for_ability(b, 1, None);
    let regen = crabomination::effect::Effect::Regenerate { what: crabomination::effect::Selector::This };
    g.resolve_effect(&regen, &ctx).unwrap();
    destroy(&mut g, b);
    assert!(in_graveyard(&g, 1, b));
    // The Frostbeast kills whatever fought it, as combat ends.
    let mut g = pod(2);
    let big = CardDefinition { toughness: 9, ..catalog::wall_of_wood() };
    let (a, b) = (ready(&mut g, 0, catalog::kjeldoran_frostbeast()), ready(&mut g, 1, big));
    let idle = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(attack(&mut g, a, 1) && block(&mut g, &[(b, a)]));
    combat(&mut g);
    assert!(in_graveyard(&g, 1, b) && on_board(&g, a) && on_board(&g, idle));
    // The Home Guard loses a point and a man for each fight.
    let mut g = pod(2);
    let guard = ready(&mut g, 0, catalog::kjeldoran_home_guard());
    assert!(attack(&mut g, guard, 1));
    assert!(tokens(&g, 0).is_empty(), "not before combat ends");
    combat(&mut g);
    assert_eq!((pt(&g, guard), tokens(&g, 0).len()), ((1, 5), 1));
    // Made to block (CR 509.1c).
    for (def, index) in [(catalog::lurking_arynx as Factory, true), (catalog::rampant_elephant, true)] {
        let mut g = pod(2);
        let lure = ready(&mut g, 0, def());
        ready(&mut g, 0, catalog::craw_wurm());
        let other = ready(&mut g, 0, catalog::grizzly_bears());
        let b = ready(&mut g, 1, catalog::hill_giant());
        assert!(index && activate(&mut g, lure, 0, &[perm(b)]), "{}", def().name);
        assert!(attack_all(&mut g, &[(lure, 1), (other, 1)]));
        assert!(!block(&mut g.clone(), &[(b, other)]), "{}", def().name);
        assert!(block(&mut g, &[(b, lure)]), "{}", def().name);
    }
    let mut g = pod(2);
    let b = ready(&mut g, 1, catalog::hill_giant());
    script(&mut g, [yes()]);
    let beetle = cast(&mut g, catalog::giant_ambush_beetle(), &[]);
    let other = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(beetle, 1), (other, 1)]));
    assert!(!block(&mut g.clone(), &[(b, other)]) && block(&mut g, &[(b, beetle)]));
    // And made not to.
    let mut g = pod(2);
    let hatchling = ready(&mut g, 0, catalog::shrewd_hatchling());
    let b = ready(&mut g, 1, catalog::hill_giant());
    assert!(activate(&mut g, hatchling, 0, &[perm(b)]) && attack(&mut g, hatchling, 1));
    assert!(!block(&mut g, &[(b, hatchling)]));
    let mut g = pod(2);
    let (kept, held) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::grizzly_bears()));
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![kept])]);
    cast(&mut g, catalog::eunuchs_intrigues(), &[Target::Player(1)]);
    assert!(attack(&mut g, a, 1));
    let free = [kept, held].into_iter().filter(|&b| block(&mut g.clone(), &[(b, a)])).count();
    assert_eq!(free, 1, "all but the one they chose");
}

#[test]
fn hand_spells() {
    // Talara's Bane: only a green or white creature, and its toughness in life.
    let mut g = pod(2);
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    let giant = hand(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::talaras_bane(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, bear) && in_hand(&g, 1, giant) && life(&g, 0) == 22);
    // Venarian Glimmer's X caps the card.
    let mut g = pod(2);
    let (cheap, dear) = (hand(&mut g, 1, catalog::shock()), hand(&mut g, 1, catalog::craw_wurm()));
    let spell = hand(&mut g, 0, catalog::venarian_glimmer());
    assert!(cast_x(&mut g, spell, &[Target::Player(1)], Some(1), None));
    assert!(in_graveyard(&g, 1, cheap) && in_hand(&g, 1, dear));
    // Voices from the Void counts your land types.
    let mut g = pod(2);
    for def in [catalog::island(), catalog::swamp(), catalog::swamp()] {
        ready(&mut g, 0, def);
    }
    for _ in 0..4 {
        hand(&mut g, 1, catalog::shock());
    }
    cast(&mut g, catalog::voices_from_the_void(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 1), 2);
    cast(&mut g, catalog::mind_knives(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 1), 1);
    // Prying Questions and Stunted Growth send cards back.
    let mut g = pod(2);
    for _ in 0..5 {
        hand(&mut g, 1, catalog::shock());
    }
    cast(&mut g, catalog::prying_questions(), &[Target::Player(1)]);
    assert_eq!((cards(&g, 1), life(&g, 1), g.players[1].library.len()), (4, 17, 11));
    cast(&mut g, catalog::stunted_growth(), &[Target::Player(1)]);
    assert_eq!((cards(&g, 1), g.players[1].library.len()), (1, 14));
    // Splitting Headache's modes.
    for (mode, left) in [(0, 1), (1, 2)] {
        let mut g = pod(2);
        for _ in 0..3 {
            hand(&mut g, 1, catalog::shock());
        }
        let spell = hand(&mut g, 0, catalog::splitting_headache());
        assert!(cast_x(&mut g, spell, &[Target::Player(1)], None, Some(mode)));
        assert_eq!(cards(&g, 1), left);
    }
    // Self-Inflicted Wound costs life only when something green or white went.
    for (def, state) in [(catalog::grizzly_bears as Factory, (18, 1)), (catalog::hill_giant, (20, 0))] {
        let mut g = pod(2);
        ready(&mut g, 1, def());
        cast(&mut g, catalog::self_inflicted_wound(), &[Target::Player(1)]);
        assert_eq!((life(&g, 1), g.players[1].graveyard.len()), state, "{}", def().name);
    }
    // Living Destiny reads the creature revealed.
    let mut g = pod(2);
    assert!(!legal(&g, catalog::living_destiny(), &[]), "a creature card to reveal");
    hand(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::living_destiny(), &[]);
    assert_eq!((life(&g, 0), cards(&g, 0)), (26, 1));
    // Take Inventory counts the copies already buried, not itself.
    let mut g = pod(2);
    for (copies, drawn) in [(0, 1), (1, 3), (2, 6)] {
        assert_eq!(g.players[0].graveyard.len(), copies);
        cast(&mut g, catalog::take_inventory(), &[]);
        assert_eq!(cards(&g, 0), drawn);
    }
}

#[test]
fn small_activations() {
    let me = [Target::Player(0)];
    let them = [Target::Player(1)];
    // (card, ability, targets, seat 0's life, seat 1's life)
    for (def, index, targets, lives) in [
        (catalog::trigon_of_mending as Factory, 1, &me[..], (23, 20)),
        (catalog::pyroclastic_elemental, 0, &them[..], (20, 19)),
        (catalog::coalborn_entity, 0, &them[..], (20, 19)),
        (catalog::fire_bowman, 0, &them[..], (20, 19)),
        (catalog::temple_elder, 0, &[][..], (21, 20)),
        (catalog::royal_herbalist, 0, &[][..], (21, 20)),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Charge, 3);
        assert!(activate(&mut g, id, index, targets), "{}", def().name);
        assert_eq!((life(&g, 0), life(&g, 1)), lives, "{}", def().name);
    }
}

#[test]
fn costs_and_conditions() {
    // Before attackers on your turn; your turn; your upkeep.
    for (def, step, ok) in [
        (catalog::fire_bowman as Factory, TurnStep::PostCombatMain, false),
        (catalog::temple_elder, TurnStep::DeclareBlockers, false),
        (catalog::jade_statue, TurnStep::PreCombatMain, false),
        (catalog::jade_statue, TurnStep::BeginCombat, true),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        g.step = step;
        let targets = if def().name == "Fire Bowman" { vec![Target::Player(1)] } else { vec![] };
        assert_eq!(activate(&mut g, id, 0, &targets), ok, "{}", def().name);
    }
    let mut g = pod(2);
    let statue = ready(&mut g, 0, catalog::jade_statue());
    g.step = TurnStep::BeginCombat;
    assert!(activate(&mut g, statue, 0, &[]) && pt(&g, statue) == (3, 6));
    combat(&mut g);
    assert!(!g.computed_permanent(statue).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    let mut g = pod(2);
    let priest = ready(&mut g, 0, catalog::svyelunite_priest());
    let enchanter = ready(&mut g, 0, catalog::zuran_enchanter());
    hand(&mut g, 1, catalog::shock());
    assert!(!activate(&mut g, priest, 0, &[perm(priest)]));
    let mut h = g.clone();
    h.active_player_idx = 1;
    assert!(!activate(&mut h, enchanter, 0, &[Target::Player(1)]));
    assert!(activate(&mut g, enchanter, 0, &[Target::Player(1)]) && cards(&g, 1) == 0);
    g.step = TurnStep::Upkeep;
    assert!(activate(&mut g, priest, 0, &[perm(priest)]) && has(&g, priest, Keyword::Shroud));
    // Planeswalker tribes.
    let mut g = pod(2);
    let deer = ready(&mut g, 0, catalog::sacred_white_deer());
    let jaguar = bury(&mut g, 0, catalog::viviens_jaguar());
    let crocodile = ready(&mut g, 0, catalog::viviens_crocodile());
    assert!(!activate(&mut g, deer, 0, &[]) && !activate(&mut g, jaguar, 0, &[]) && pt(&g, crocodile) == (3, 3));
    ready(&mut g, 0, catalog::vivien_reid());
    assert!(activate(&mut g, jaguar, 0, &[]) && in_hand(&g, 0, jaguar) && pt(&g, crocodile) == (4, 4));
    // Sacrifices, discards, a graveyard to spend, an untapped land to tap.
    let mut g = pod(2);
    let supplicant = ready(&mut g, 0, catalog::freyalise_supplicant());
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g, supplicant, 0, &[Target::Player(1)]), "red or white");
    ready(&mut g, 0, catalog::hill_giant());
    assert!(activate(&mut g, supplicant, 0, &[Target::Player(1)]) && life(&g, 1) == 19, "half of 3, rounded down");
    let mut g = pod(2);
    let bind = ready(&mut g, 0, catalog::stormbind());
    assert!(!activate(&mut g, bind, 0, &[Target::Player(1)]));
    hand(&mut g, 0, catalog::island());
    assert!(activate(&mut g, bind, 0, &[Target::Player(1)]) && (life(&g, 1), cards(&g, 0)) == (18, 0));
    let mut g = pod(2);
    let dead = ready(&mut g, 0, catalog::balduvian_dead());
    let masticore = ready(&mut g, 0, catalog::molten_tail_masticore());
    bury(&mut g, 0, catalog::island());
    assert!(!activate(&mut g, dead, 0, &[]), "a creature card");
    bury(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, masticore, 0, &[Target::Player(1)]) && life(&g, 1) == 16);
    assert!(activate(&mut g, dead, 0, &[]) && has(&g, tokens(&g, 0)[0], Keyword::Haste));
    end_step(&mut g, 0);
    assert!(tokens(&g, 0).is_empty());
    let mut g = pod(2);
    let centaur = ready(&mut g, 0, catalog::sophic_centaur());
    for _ in 0..3 {
        hand(&mut g, 0, catalog::island());
    }
    assert!(activate(&mut g, centaur, 0, &[]) && life(&g, 0) == 24, "the two left");
    // Seasoned Tactician exiles four for a shield.
    let mut g = pod(2);
    let tactician = ready(&mut g, 0, catalog::seasoned_tactician());
    let raider = ready(&mut g, 1, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Target(perm(raider))]);
    assert!(activate(&mut g, tactician, 0, &[]));
    assert_eq!((g.players[0].library.len(), g.exile.len()), (6, 4));
    // Earthlore taps its own land.
    let mut g = pod(2);
    let (land, spare) = (ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::forest()));
    let lore = cast(&mut g, catalog::earthlore(), &[perm(land)]);
    let (a, b) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 0, catalog::grizzly_bears()));
    g.active_player_idx = 1;
    assert!(!activate(&mut g, lore, 0, &[perm(b)]), "blocking creatures only");
    assert!(attack(&mut g, a, 0) && block(&mut g, &[(b, a)]));
    assert!(activate(&mut g, lore, 0, &[perm(b)]) && pt(&g, b) == (3, 4));
    assert!(tapped(&g, land) && !tapped(&g, spare));
    assert!(!activate(&mut g, lore, 0, &[perm(b)]), "the enchanted land is tapped");
    // Warlord's Elite taps two; Flamekin Bladewhirl reveals or pays 3.
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    assert!(!legal(&g, catalog::warlords_elite(), &[]));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::warlords_elite(), &[]);
    assert!(tapped(&g, ring) && tapped(&g, bear));
    // Farrelite Priest: the fourth white costs the Priest.
    for (uses, stays) in [(3, true), (4, false)] {
        let mut g = pod(2);
        let priest = ready(&mut g, 0, catalog::farrelite_priest());
        for _ in 0..uses {
            assert!(activate(&mut g, priest, 0, &[]));
        }
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, priest), stays);
    }
    // Ceaseless Searblades watches every Elemental's abilities.
    let mut g = pod(2);
    let blades = ready(&mut g, 0, catalog::ceaseless_searblades());
    let entity = ready(&mut g, 0, catalog::coalborn_entity());
    let scout = ready(&mut g, 0, catalog::soldevi_simulacrum());
    assert!(activate(&mut g, scout, 0, &[]) && pt(&g, blades) == (2, 4));
    assert!(activate(&mut g, entity, 0, &[Target::Player(1)]) && pt(&g, blades) == (3, 4));
}

#[test]
fn what_dies_and_what_comes_back() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::angel_of_fury());
    script(&mut g, [yes()]);
    destroy(&mut g, angel);
    assert_eq!((g.players[0].library.len(), g.players[0].graveyard.len()), (11, 0));
    hand(&mut g, 0, catalog::island());
    let boggart = ready(&mut g, 0, catalog::exiled_boggart());
    destroy(&mut g, boggart);
    assert_eq!(cards(&g, 0), 0);
    // Gargoyle and Firebird rise at the next end step and cost the draw step.
    for def in [catalog::ivory_gargoyle as Factory, catalog::molten_firebird] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        destroy(&mut g, id);
        assert!(in_graveyard(&g, 0, id));
        end_step(&mut g, 0);
        assert!(on_board(&g, id), "{}", def().name);
        assert!(activate(&mut g, id, 0, &[]) && exiled(&g, id), "{}", def().name);
    }
    // Cyclopean Giant salts a land with Swamp and leaves for good.
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::island());
    let giant = ready(&mut g, 0, catalog::cyclopean_giant());
    destroy(&mut g, giant);
    assert!(exiled(&g, giant));
    assert_eq!(*g.computed_permanent(land).unwrap().subtypes().land_types, [LandType::Swamp]);
    // Wretched Camel wants a Desert on the battlefield or in the graveyard.
    for desert in [0, 1, 2] {
        let mut g = pod(2);
        hand(&mut g, 1, catalog::island());
        let camel = ready(&mut g, 0, catalog::wretched_camel());
        match desert {
            1 => ready(&mut g, 0, catalog::desert()),
            2 => bury(&mut g, 0, catalog::desert()),
            _ => camel,
        };
        destroy(&mut g, camel);
        assert_eq!(cards(&g, 1), usize::from(desert == 0));
    }
    // From the graveyard.
    let mut g = pod(2);
    let phoenix = bury(&mut g, 0, catalog::worldheart_phoenix());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: phoenix,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, phoenix), (4, 4));
    let fresh = cast(&mut g, catalog::worldheart_phoenix(), &[]);
    assert_eq!(pt(&g, fresh), (2, 2));
    let giant = bury(&mut g, 0, catalog::chronosavant());
    assert!(activate(&mut g, giant, 0, &[]) && tapped(&g, giant));
    let initiate = bury(&mut g, 0, catalog::maestros_initiate());
    let before = cards(&g, 0);
    assert!(activate(&mut g, initiate, 0, &[]) && exiled(&g, initiate) && cards(&g, 0) == before + 1);
    // Guards who die with the one they watched.
    for (def, p) in [(catalog::kjeldoran_guard as Factory, 3), (catalog::kjeldoran_elite_guard, 4)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let ward = ready(&mut g, 0, catalog::grizzly_bears());
        assert!(!activate(&mut g, id, 0, &[perm(ward)]), "only during combat");
        let raider = ready(&mut g, 0, catalog::hill_giant());
        assert!(attack(&mut g, raider, 1));
        let mut h = g.clone();
        ready(&mut h, 1, catalog::snow_covered_forest());
        assert_eq!(activate(&mut h, id, 0, &[perm(ward)]), p == 4, "{}", def().name);
        assert!(activate(&mut g, id, 0, &[perm(ward)]) && pt(&g, ward).0 == p);
        destroy(&mut g, ward);
        assert!(in_graveyard(&g, 0, id), "{}", def().name);
    }
    // The Knight that hates attention.
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::skulking_knight());
    cast(&mut g, catalog::resounding_roar(), &[perm(knight)]);
    assert!(in_graveyard(&g, 0, knight));
}

#[test]
fn shields() {
    // (shield, ability, target, damage left of a Shock at seat 0)
    for (def, dealt) in [
        (catalog::shield_of_the_ages as Factory, 1),
        (catalog::conservator, 0),
        (catalog::esper_battlemage, 0),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        assert!(activate(&mut g, id, 0, &[]));
        cast(&mut g, catalog::shock(), &[Target::Player(0)]);
        assert_eq!(life(&g, 0), 20 - dealt, "{}", def().name);
    }
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let medic = ready(&mut g, 0, catalog::combat_medic());
    let land = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::hot_springs(), &[perm(land)]);
    assert!(activate(&mut g, medic, 0, &[perm(bear)]) && activate(&mut g, land, 1, &[perm(bear)]));
    cast(&mut g, catalog::shock(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 0);
    // Fylgja and her bear spend healing counters.
    for aura in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let (source, warded) = if aura {
            (cast(&mut g, catalog::fylgja(), &[perm(bear)]), bear)
        } else {
            let id = cast(&mut g, catalog::ursine_fylgja(), &[]);
            (id, id)
        };
        assert_eq!(count(&g, source, CounterType::Healing), 4);
        assert!(activate(&mut g, source, 0, &[]) && activate(&mut g, source, 0, &[]));
        cast(&mut g, catalog::shock(), &[perm(warded)]);
        assert_eq!(g.battlefield_find(warded).unwrap().damage, 0);
        assert!(activate(&mut g, source, 1, &[]) && count(&g, source, CounterType::Healing) == 3);
    }
    // Godtoucher only helps the big; the Lancer ignores creatures.
    let mut g = pod(2);
    let toucher = ready(&mut g, 0, catalog::godtoucher());
    let (bear, wurm) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::craw_wurm()));
    assert!(!activate(&mut g, toucher, 0, &[perm(bear)]) && activate(&mut g, toucher, 0, &[perm(wurm)]));
    cast(&mut g, catalog::shock(), &[perm(wurm)]);
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 0);
    for (def, foe, hurt) in [
        (catalog::champion_lancer as Factory, catalog::hill_giant as Factory, false),
        (catalog::tresserhorn_skyknight, catalog::youthful_knight, false),
        (catalog::tresserhorn_skyknight, catalog::grizzly_bears, true),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 1, def());
        let foe = ready(&mut g, 0, foe());
        assert!(attack(&mut g, foe, 1) && block(&mut g, &[(id, foe)]));
        combat(&mut g);
        assert_eq!(g.battlefield_find(id).unwrap().damage > 0, hurt, "{}", def().name);
    }
    let mut g = pod(2);
    let geist = ready(&mut g, 0, catalog::moonlight_geist());
    assert!(activate(&mut g, geist, 0, &[]) && attack(&mut g, geist, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20, "nor does it deal any");
}

#[test]
fn colors_and_auras() {
    for (def, c) in [
        (catalog::deathlace as Factory, Color::Black),
        (catalog::chaoslace, Color::Red),
        (catalog::purelace, Color::White),
        (catalog::lifelace, Color::Green),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 1, catalog::merfolk_looter());
        cast(&mut g, def(), &[perm(id)]);
        end_step(&mut g, 0);
        assert_eq!(g.computed_permanent(id).unwrap().colors.iter().collect::<Vec<_>>(), [c]);
    }
    // Moonlace and Deathlace reach a spell (CR 115.1): a green spell turns.
    let mut g = pod(2);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    flood(&mut g, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    for def in [catalog::moonlace as Factory, catalog::deathlace] {
        assert!(legal(&g, def(), &[perm(bear)]), "{}", def().name);
    }
    // Phyrexian Boon: a black host grows, any other withers.
    for (host, after) in [(catalog::walking_corpse as Factory, (4, 3)), (catalog::hill_giant, (2, 1))] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, host());
        cast(&mut g, catalog::phyrexian_boon(), &[perm(id)]);
        assert_eq!(pt(&g, id), after);
    }
    let mut g = pod(2);
    let (giant, corpse) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::walking_corpse()));
    assert!(!legal(&g, catalog::controlled_instincts(), &[perm(corpse)]));
    cast(&mut g, catalog::controlled_instincts(), &[perm(giant)]);
    g.battlefield_find_mut(giant).unwrap().tapped = true;
    g.battlefield_find_mut(corpse).unwrap().tapped = true;
    g.active_player_idx = 1;
    g.do_untap();
    assert!(tapped(&g, giant) && !tapped(&g, corpse));
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let gloom = cast(&mut g, catalog::melancholy(), &[perm(giant)]);
    assert!(tapped(&g, giant));
    script(&mut g, []);
    g.players[0].mana_pool = Default::default();
    upkeep(&mut g, 0);
    assert!(!on_board(&g, gloom));
    // Lands that shoot, pump and hold back blockers.
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::forbidden_lore(), &[perm(land)]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, land, 1, &[perm(bear)]) && pt(&g, bear) == (4, 3));
    let land = ready(&mut g, 0, catalog::mountain());
    cast(&mut g, catalog::hostile_realm(), &[perm(land)]);
    let wall = ready(&mut g, 1, catalog::wall_of_wood());
    assert!(activate(&mut g, land, 1, &[perm(wall)]) && attack(&mut g, bear, 1));
    assert!(!block(&mut g, &[(wall, bear)]));
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let embrace = cast(&mut g, catalog::flowstone_embrace(), &[perm(giant)]);
    let armor = cast(&mut g, catalog::viscerid_armor(), &[perm(giant)]);
    assert!(activate(&mut g, embrace, 0, &[]) && pt(&g, giant) == (6, 2));
    assert!(activate(&mut g, armor, 0, &[]) && in_hand(&g, 0, armor) && pt(&g, giant) == (5, 1));
}

/// "Taps a snow land for mana": both players' snow lands double and then sleep
/// through their controller's next untap step.
#[test]
fn winters_night_doubles_snow() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::winters_night());
    let (snow, bare) = (ready(&mut g, 0, catalog::snow_covered_forest()), ready(&mut g, 0, catalog::forest()));
    for (land, green) in [(bare, 1), (snow, 3)] {
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: land,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(g.players[0].mana_pool.amount(Color::Green), green);
    }
    g.do_untap();
    assert!(tapped(&g, snow) && !tapped(&g, bare));
}

/// CR 502.3 / 611.2b — what a Mole Worms holds stays down while the Worms are tapped.
#[test]
fn held_down() {
    let mut g = pod(2);
    let worms = ready(&mut g, 0, catalog::mole_worms());
    let land = ready(&mut g, 1, catalog::island());
    assert!(activate(&mut g, worms, 0, &[perm(land)]) && tapped(&g, land));
    g.active_player_idx = 1;
    g.do_untap();
    assert!(tapped(&g, land));
    // Dive: shroud, tapped, and no untap next time.
    for def in [catalog::homarid_warrior as Factory, catalog::deep_spawn] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let index = g.battlefield_find(id).unwrap().definition.activated_abilities.len() - 1;
        assert!(activate(&mut g, id, index, &[]) && has(&g, id, Keyword::Shroud) && tapped(&g, id));
        g.do_untap();
        assert!(tapped(&g, id), "{}", def().name);
        g.do_untap();
        assert!(!tapped(&g, id), "{}", def().name);
    }
    let mut g = pod(2);
    let dam = ready(&mut g, 0, catalog::floodwater_dam());
    let lands: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::island())).collect();
    assert!(activate_x(&mut g, dam, 0, &[perm(lands[0]), perm(lands[1])], Some(2), None));
    assert!(lands.iter().all(|&l| tapped(&g, l)));
}

#[test]
fn turned_up_and_morphed() {
    fn turn_up(g: &mut GameState, def: CardDefinition) -> (CardId, bool) {
        let id = hand(g, 0, def);
        flood(g, 0);
        g.perform_action(GameAction::CastFaceDown { card_id: id }).unwrap();
        drain_stack(g);
        assert_eq!(pt(g, id), (2, 2));
        let ok = g.perform_action(GameAction::TurnFaceUp { card_id: id }).is_ok();
        drain_stack(g);
        (id, ok)
    }
    // The reveal (CR 702.37e) needs a card of the color.
    for (def, shown) in [
        (catalog::watcher_of_the_roost as Factory, catalog::savannah_lions as Factory),
        (catalog::horde_ambusher, catalog::goblin_piker),
    ] {
        for with in [false, true] {
            let mut g = pod(2);
            hand(&mut g, 0, if with { shown() } else { catalog::island() });
            let wall = ready(&mut g, 1, catalog::wall_of_wood());
            script(&mut g, [DecisionAnswer::Target(perm(wall))]);
            let (_, ok) = turn_up(&mut g, def());
            assert_eq!((ok, cards(&g, 0)), (with, 1), "{}", def().name);
            match def().name {
                "Watcher of the Roost" => assert_eq!(life(&g, 0), if with { 22 } else { 20 }),
                _ => assert_eq!(has(&g, wall, Keyword::CantBlock), with),
            }
        }
    }
    let mut g = pod(2);
    hand(&mut g, 0, catalog::island());
    let (raiders, ok) = turn_up(&mut g, catalog::gathan_raiders());
    assert!(ok && pt(&g, raiders) == (5, 5), "the discard empties the hand");
}

#[test]
fn odds_and_ends() {
    // Glint Hawk Idol wakes for another artifact.
    let mut g = pod(2);
    let idol = ready(&mut g, 0, catalog::glint_hawk_idol());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::sol_ring(), &[]);
    assert!(pt(&g, idol) == (2, 2) && has(&g, idol, Keyword::Flying));
    // Mistfolk counters what targets it and nothing else.
    let mut g = pod(2);
    let folk = ready(&mut g, 0, catalog::mistfolk());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for (aim, saved) in [(bear, false), (folk, true)] {
        let mut g = g.clone();
        g.active_player_idx = 1;
        let shock = hand(&mut g, 1, catalog::shock());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: shock,
            target: Some(perm(aim)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        assert_eq!(activate(&mut g, folk, 0, &[perm(shock)]), saved);
        assert_eq!(on_board(&g, aim), saved);
    }
    // The Sappers' two fuses.
    for (index, survives) in [(0, false), (1, true)] {
        let mut g = pod(2);
        let sappers = ready(&mut g, 0, catalog::goblin_sappers());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        assert!(activate(&mut g, sappers, index, &[perm(bear)]) && has(&g, bear, Keyword::Unblockable));
        assert!(attack(&mut g, bear, 1));
        combat(&mut g);
        assert!(in_graveyard(&g, 0, bear) && on_board(&g, sappers) == survives);
    }
    // Karplusan Yeti trades blows.
    let mut g = pod(2);
    let yeti = ready(&mut g, 0, catalog::karplusan_yeti());
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, yeti, 0, &[perm(foe)]) && in_graveyard(&g, 1, foe));
    assert_eq!(g.battlefield_find(yeti).unwrap().damage, 2);
    // Holy Justiciar taps, and exiles a Zombie.
    let mut g = pod(2);
    let judge = ready(&mut g, 0, catalog::holy_justiciar());
    let zombie = ready(&mut g, 1, catalog::walking_corpse());
    assert!(activate(&mut g, judge, 0, &[perm(zombie)]) && exiled(&g, zombie));
    // Chaos Harlequin: +2 off a spell, -4 off a land.
    for (top, p) in [(catalog::island as Factory, -2), (catalog::shock, 4)] {
        let mut g = pod(2);
        g.players[0].library.clear();
        g.add_card_to_library(0, top());
        let id = ready(&mut g, 0, catalog::chaos_harlequin());
        assert!(activate(&mut g, id, 0, &[]) && pt(&g, id) == (p, 4) && g.exile.len() == 1);
    }
    // Suicidal Charge drags them all into combat.
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::hill_giant());
    let charge = ready(&mut g, 0, catalog::suicidal_charge());
    assert!(activate(&mut g, charge, 0, &[]) && pt(&g, foe) == (2, 2) && has(&g, foe, Keyword::MustAttack));
    // Marauding Maulhorn is calm beside its Advocate.
    let mut g = pod(2);
    let maul = ready(&mut g, 0, catalog::marauding_maulhorn());
    assert!(has(&g, maul, Keyword::MustAttack));
    ready(&mut g, 0, catalog::advocate_of_the_beast());
    assert!(!has(&g, maul, Keyword::MustAttack));
    // Woeleecher: no counter, no life.
    let mut g = pod(2);
    let (leech, bear) = (ready(&mut g, 0, catalog::woeleecher()), ready(&mut g, 0, catalog::hill_giant()));
    assert!(activate(&mut g, leech, 0, &[perm(bear)]) && life(&g, 0) == 20);
    g.battlefield_find_mut(leech).unwrap().tapped = false;
    g.battlefield_find_mut(bear).unwrap().add_counters(M1, 1);
    assert!(activate(&mut g, leech, 0, &[perm(bear)]) && life(&g, 0) == 22 && pt(&g, bear) == (3, 3));
    // Soldevi Steam Beast's exhaust, whatever taps it.
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::soldevi_steam_beast());
    assert!(attack(&mut g, beast, 1) && life(&g, 1) == 22);
    // Derelor taxes your black spells, not theirs.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::derelor());
    let corpse = hand(&mut g, 0, catalog::walking_corpse());
    for (black, ok) in [(1, false), (2, true)] {
        g.players[0].mana_pool = Default::default();
        g.players[0].mana_pool.add(Color::Black, black);
        g.players[0].mana_pool.add_colorless(1);
        g.priority.player_with_priority = 0;
        let cast = GameAction::CastSpell {
            card_id: corpse,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert_eq!(g.clone().perform_action(cast).is_ok(), ok, "{black} black");
    }
    // Hungering Yeti at instant speed beside a green or blue permanent.
    let mut g = pod(2);
    g.step = TurnStep::End;
    assert!(!legal(&g, catalog::hungering_yeti(), &[]));
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(legal(&g, catalog::hungering_yeti(), &[]));
    // Dusk Feaster and delirium.
    let mut g = pod(2);
    let feaster = hand(&mut g, 0, catalog::dusk_feaster());
    for def in [catalog::grizzly_bears(), catalog::shock(), catalog::island(), catalog::sol_ring()] {
        bury(&mut g, 0, def);
    }
    g.players[0].mana_pool.add(Color::Black, 5);
    let cast_it = GameAction::CastSpell {
        card_id: feaster,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(cast_it).is_ok(), "five mana, not seven");
    // Kolaghan Skirmisher dashes home (CR 702.109a).
    let mut g = pod(2);
    let dasher = hand(&mut g, 0, catalog::kolaghan_skirmisher());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: dasher,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(has(&g, dasher, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(in_hand(&g, 0, dasher));
    // Unnerving Assault reads the colors spent.
    for (c, mine, theirs) in [(Color::Blue, 2, 1), (Color::Red, 3, 2)] {
        let mut g = pod(2);
        let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
        let id = hand(&mut g, 0, catalog::unnerving_assault());
        g.players[0].mana_pool.add(c, 1);
        g.players[0].mana_pool.add_colorless(2);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!((pt(&g, a).0, pt(&g, b).0), (mine, theirs), "{c:?}");
    }
    // Browse keeps one of five and exiles four.
    let mut g = pod(2);
    let browse = ready(&mut g, 0, catalog::browse());
    assert!(activate(&mut g, browse, 0, &[]));
    assert_eq!((cards(&g, 0), g.exile.len(), g.players[0].library.len()), (1, 4, 5));
    // Creakwood Ghoul, Balm of Restoration, Grotag Siege-Runner.
    let mut g = pod(2);
    let ghoul = ready(&mut g, 0, catalog::creakwood_ghoul());
    let card = bury(&mut g, 1, catalog::island());
    assert!(activate(&mut g, ghoul, 0, &[perm(card)]) && exiled(&g, card) && life(&g, 0) == 21);
    let balm = ready(&mut g, 0, catalog::balm_of_restoration());
    assert!(activate_x(&mut g, balm, 0, &[], None, Some(0)) && life(&g, 0) == 23);
    let wall = ready(&mut g, 1, catalog::wall_of_wood());
    let runner = ready(&mut g, 0, catalog::grotag_siege_runner());
    assert!(activate(&mut g, runner, 0, &[perm(wall)]) && in_graveyard(&g, 1, wall) && life(&g, 1) == 18);
    // Opal Guardian stands up for an opponent's creature spell and stops being an enchantment.
    let mut g = pod(2);
    let opal = ready(&mut g, 1, catalog::opal_guardian());
    let titan = ready(&mut g, 1, catalog::opal_titan());
    cast(&mut g, catalog::goblin_piker(), &[]);
    assert!(pt(&g, opal) == (3, 4) && has(&g, opal, Keyword::Protection(Color::Red)));
    assert!(pt(&g, titan) == (4, 4) && has(&g, titan, Keyword::Protection(Color::Red)), "the spell's color");
    assert!(!has(&g, titan, Keyword::Protection(Color::Green)));
}

#[test]
fn the_last_few() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant()));
    cast(&mut g, catalog::wind_sail(), &[perm(a), perm(b)]);
    assert!(has(&g, a, Keyword::Flying) && has(&g, b, Keyword::Flying));
    cast(&mut g, catalog::battle_frenzy(), &[]);
    assert_eq!((pt(&g, a), pt(&g, b)), ((3, 3), (4, 3)));
    let exuberant = ready(&mut g, 0, catalog::gustrider_exuberant());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, exuberant, 0, &[]) && has(&g, wurm, Keyword::Flying));
    let arch = ready(&mut g, 0, catalog::runed_arch());
    let small = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(!activate_x(&mut g, arch, 0, &[perm(wurm)], Some(1), None), "power 2 or less");
    assert!(activate_x(&mut g, arch, 0, &[perm(small)], Some(1), None) && has(&g, small, Keyword::Unblockable));
    // Greater Stone Spirit lends firebreathing.
    let spirit = ready(&mut g, 0, catalog::greater_stone_spirit());
    assert!(activate(&mut g, spirit, 0, &[perm(wurm)]) && pt(&g, wurm).1 == 4 + 2);
    let p = pt(&g, wurm).0;
    assert!(activate(&mut g, wurm, 0, &[]) && pt(&g, wurm).0 == p + 1);
    // Protection a creature's controller, or its caster, names.
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    cast(&mut g, catalog::midvast_protector(), &[]);
    assert!(g.battlefield.iter().any(|c| has(&g, c.id, Keyword::Protection(Color::Red))));
    let wayfarer = ready(&mut g, 0, catalog::pale_wayfarer());
    g.battlefield_find_mut(wayfarer).unwrap().tapped = true;
    let theirs = ready(&mut g, 1, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Color(Color::Blue)]);
    assert!(activate(&mut g, wayfarer, 0, &[perm(theirs)]) && has(&g, theirs, Keyword::Protection(Color::Blue)));
    // Soulbond's reach (CR 702.95).
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), yes()]);
    let trappers = cast(&mut g, catalog::geist_trappers(), &[]);
    assert!(has(&g, bear, Keyword::Reach) && has(&g, trappers, Keyword::Reach));
    // Varchild's Crusader is out of reach, then out of the game.
    let crusader = ready(&mut g, 0, catalog::varchilds_crusader());
    let guard = ready(&mut g, 1, catalog::hill_giant());
    assert!(activate(&mut g, crusader, 0, &[]) && attack(&mut g, crusader, 1));
    assert!(!block(&mut g, &[(guard, crusader)]));
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, crusader));
    // Riptide, Shaman, Wingsmith, Gnarr.
    let mut g = pod(2);
    let ids: Vec<_> = [catalog::waterkin_shaman(), catalog::weldfast_wingsmith(), catalog::herd_gnarr(), catalog::risen_riptide()]
        .into_iter()
        .map(|d| ready(&mut g, 0, d))
        .collect();
    cast(&mut g, catalog::ornithopter(), &[]);
    assert_eq!((pt(&g, ids[0]), pt(&g, ids[2])), ((3, 2), (4, 4)));
    assert!(has(&g, ids[1], Keyword::Flying) && pt(&g, ids[3]) == (0, 5));
    // Spell-scale tokens and searches.
    cast(&mut g, catalog::savage_conception(), &[]);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (3, 3));
}
