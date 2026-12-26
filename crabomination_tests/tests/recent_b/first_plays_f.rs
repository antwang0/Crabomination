//! Cards no test had ever played, sixth part.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::judge_kit::*;

/// The Eventide Hatchlings hatch by the colors of what you cast: a gold spell counts for both.
#[test]
fn hatchlings() {
    for (egg, gold, keyword) in [
        (catalog::belligerent_hatchling(), catalog::lightning_helix(), Keyword::FirstStrike),
        (catalog::voracious_hatchling(), catalog::castigate(), Keyword::Lifelink),
    ] {
        let mut g = pod(2);
        let name = egg.name;
        let id = enters(&mut g, 0, egg);
        assert_eq!((pt(&g, id), has(&g, id, keyword)), ((2, 2), true), "{name}");
        announce(&mut g, 0, gold, &[Target::Player(1)]);
        drain_stack(&mut g);
        assert_eq!(pt(&g, id), (4, 4), "{name}");
        cast(&mut g, catalog::opt(), &[]);
        assert_eq!(pt(&g, id), (4, 4), "{name}");
    }
}

#[test]
fn blue_dragon() {
    let mut g = pod(2);
    let ids: Vec<CardId> = (0..3).map(|_| ready(&mut g, 1, catalog::craw_wurm())).collect();
    enters(&mut g, 0, catalog::blue_dragon());
    let mut powers: Vec<i32> = ids.iter().map(|&id| pt(&g, id).0).collect();
    powers.sort_unstable();
    assert_eq!(powers[0], 3, "{powers:?}");
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(ids.iter().map(|&id| pt(&g, id).0).min(), Some(3));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(ids.iter().map(|&id| pt(&g, id).0).min(), Some(6));
}

#[test]
fn shrine_of_limitless_power() {
    let mut g = pod(2);
    let shrine = ready(&mut g, 0, catalog::shrine_of_limitless_power());
    upkeep(&mut g, 0);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::murder(), &[perm(bear)]);
    assert_eq!(count(&g, shrine, CounterType::Charge), 2);
    for _ in 0..3 {
        hand(&mut g, 1, catalog::forest());
    }
    assert!(activate(&mut g, shrine, 0, &[Target::Player(1)]));
    assert_eq!(cards(&g, 1), 1);
}

#[test]
fn riftmarked_knight() {
    let mut g = pod(2);
    let knight = hand(&mut g, 0, catalog::riftmarked_knight());
    flood(&mut g, 0);
    g.perform_action(GameAction::Suspend { card_id: knight }).unwrap();
    for _ in 0..3 {
        until(&mut g, 1, TurnStep::PreCombatMain);
        until(&mut g, 0, TurnStep::PreCombatMain);
    }
    let token = tokens(&g, 0)[0];
    assert!(on_board(&g, knight) && has(&g, token, Keyword::Haste) && has(&g, token, Keyword::Protection(Color::White)));
}

#[test]
fn rayblade_trooper() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::rayblade_trooper());
    let grown = g.battlefield.iter().find(|c| c.counter_count(CounterType::PlusOnePlusOne) == 1).unwrap().id;
    let other = if grown == bear { None } else { Some(bear) };
    if let Some(id) = other {
        destroy(&mut g, id);
        assert!(tokens(&g, 0).is_empty());
    }
    destroy(&mut g, grown);
    assert_eq!(tokens(&g, 0).len(), 1);
}

#[test]
fn orcish_squatters() {
    let mut g = pod(2);
    let orcs = ready(&mut g, 0, catalog::orcish_squatters());
    let forest = ready(&mut g, 1, catalog::forest());
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(orcs, 1)], &[]);
    assert_eq!((g.battlefield_find(forest).unwrap().controller, life(&g, 1)), (0, 20), "{}", asked(&g));
    destroy(&mut g, orcs);
    assert_eq!(g.battlefield_find(forest).unwrap().controller, 1);
}

#[test]
fn heart_of_yavimaya() {
    let mut g = pod(2);
    let heart = hand(&mut g, 0, catalog::heart_of_yavimaya());
    let mut none = g.clone();
    let _ = none.perform_action(GameAction::PlayLand(heart));
    drain_stack(&mut none);
    assert!(in_graveyard(&none, 0, heart));
    let forest = ready(&mut g, 0, catalog::forest());
    script(&mut g, [yes()]);
    g.perform_action(GameAction::PlayLand(heart)).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, heart) && !on_board(&g, forest), "{}", asked(&g));
}

#[test]
fn extirpate() {
    let mut g = pod(2);
    let buried = bury(&mut g, 1, catalog::opt());
    let held = hand(&mut g, 1, catalog::opt());
    let deep = g.add_card_to_library(1, catalog::opt());
    let forest = bury(&mut g, 1, catalog::forest());
    assert!(!may_cast(&g, 0, catalog::extirpate(), &[perm(forest)]));
    announce(&mut g, 0, catalog::extirpate(), &[perm(buried)]);
    assert!(!may_cast(&g, 1, catalog::opt(), &[]), "split second");
    drain_stack(&mut g);
    assert!([buried, held, deep].iter().all(|&id| exiled(&g, id)));
}

#[test]
fn aven_warcraft() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::aven_warcraft(), &[]);
    assert_eq!(pt(&g, bear), (2, 4));
    for _ in 0..7 {
        bury(&mut g, 0, catalog::forest());
    }
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    cast(&mut g, catalog::aven_warcraft(), &[]);
    assert!(has(&g, bear, Keyword::Protection(Color::Red)) && pt(&g, bear) == (2, 6), "{}", asked(&g));
}

#[test]
fn volraths_dungeon() {
    let mut g = pod(2);
    let dungeon = ready(&mut g, 0, catalog::volraths_dungeon());
    hand(&mut g, 0, catalog::forest());
    let wurm = hand(&mut g, 1, catalog::craw_wurm());
    assert!(activate(&mut g, dungeon, 1, &[Target::Player(1)]));
    assert_eq!(g.players[1].library[0].id, wurm);
    assert!(!activate_by(&mut g, 1, dungeon, 0, &[]), "only during their own turn");
    g.active_player_idx = 1;
    assert!(activate_by(&mut g, 1, dungeon, 0, &[]));
    drain_stack(&mut g);
    assert_eq!((on_board(&g, dungeon), life(&g, 1)), (false, 15));
}

#[test]
fn uncovered_clues() {
    let mut g = pod(2);
    let ids = [on_top(&mut g, 0, catalog::opt()), on_top(&mut g, 0, catalog::divination())];
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(ids.to_vec())]);
    cast(&mut g, catalog::uncovered_clues(), &[]);
    assert!(ids.iter().all(|&id| in_hand(&g, 0, id)) && !in_hand(&g, 0, bear), "{}", asked(&g));
}

#[test]
fn sleep_with_the_fishes() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::sleep_with_the_fishes(), &[perm(wurm)]);
    let fish = tokens(&g, 0)[0];
    assert!(tapped(&g, wurm));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, wurm));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.clear_sickness(fish);
    assert!(attack(&mut g, fish, 1));
    assert!(!block(&mut g, &[(bear, fish)]));
}

#[test]
fn planewide_celebration() {
    let mut g = pod(2);
    let ring = bury(&mut g, 0, catalog::sol_ring());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    let card_id = hand(&mut g, 0, catalog::planewide_celebration());
    flood(&mut g, 0);
    let cast = GameAction::CastSpellSpree { card_id, spree_modes: vec![0, 1, 2, 3], target: Some(perm(ring)), additional_targets: vec![], x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!((tokens(&g, 0).len(), in_hand(&g, 0, ring), life(&g, 0)), (1, true, 24));
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 2);
}

#[test]
fn najal_the_storm_runner() {
    let mut g = pod(2);
    let najal = ready(&mut g, 0, catalog::najal_the_storm_runner());
    g.step = TurnStep::Upkeep;
    assert!(may_cast(&g, 0, catalog::divination(), &[]) && !may_cast(&g, 0, catalog::grizzly_bears(), &[]));
    for _ in 0..2 {
        ready(&mut g, 0, catalog::island());
    }
    script(&mut g, [yes()]);
    assert!(attack(&mut g, najal, 1));
    let held = cards(&g, 0);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(cards(&g, 0) - held, 4, "{}", asked(&g));
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(cards(&g, 0) - held, 6, "the next one only");
}

#[test]
fn incendiary() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::incendiary(), &[perm(bear)]);
    put(&mut g, aura, CounterType::Fuse, 3);
    destroy(&mut g, bear);
    assert_eq!(life(&g, 1), 17);
}

#[test]
fn gimlis_reckless_might() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gimlis_reckless_might());
    let wurm = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let prey = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(wurm, 1), (giant, 1)]), "haste");
    settle(&mut g);
    assert!(!on_board(&g, prey));
}

#[test]
fn embodiment_of_fury() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::embodiment_of_fury());
    script(&mut g, [yes()]);
    let forest = enters(&mut g, 0, catalog::forest());
    assert_eq!(pt(&g, forest), (3, 3), "{}", asked(&g));
    assert!(has(&g, forest, Keyword::Trample) && has(&g, forest, Keyword::Haste));
}

#[test]
fn clockwork_hydra() {
    let mut g = pod(2);
    let hydra = enters(&mut g, 0, catalog::clockwork_hydra());
    g.clear_sickness(hydra);
    assert_eq!(pt(&g, hydra), (4, 4));
    assert!(attack(&mut g, hydra, 1));
    assert_eq!((pt(&g, hydra), life(&g, 1)), ((3, 3), 19));
    g.battlefield_find_mut(hydra).unwrap().tapped = false;
    assert!(activate(&mut g, hydra, 0, &[]));
    assert_eq!(pt(&g, hydra), (4, 4));
}

#[test]
fn bhaal_lord_of_murder() {
    let mut g = pod(2);
    let bhaal = ready(&mut g, 0, catalog::bhaal_lord_of_murder());
    assert!(!has(&g, bhaal, Keyword::Indestructible));
    let half = g.players[0].starting_life / 2;
    g.players[0].life = half;
    assert!(has(&g, bhaal, Keyword::Indestructible));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    destroy(&mut g, bear);
    assert_eq!(count(&g, wurm, CounterType::PlusOnePlusOne) + count(&g, bhaal, CounterType::PlusOnePlusOne), 1);
}

#[test]
fn bala_ged_thief() {
    let mut g = pod(2);
    let opt = hand(&mut g, 1, catalog::opt());
    enters(&mut g, 0, catalog::bala_ged_thief());
    assert!(in_graveyard(&g, 1, opt));
}

#[test]
fn unmoored_ego() {
    let mut g = pod(2);
    let ids = [hand(&mut g, 1, catalog::opt()), bury(&mut g, 1, catalog::opt()), g.add_card_to_library(1, catalog::opt())];
    script(&mut g, [DecisionAnswer::NamedCard("Opt".into())]);
    cast(&mut g, catalog::unmoored_ego(), &[Target::Player(1)]);
    assert!(ids.iter().all(|&id| exiled(&g, id)), "{}", asked(&g));
    assert_eq!(cards(&g, 1), 1);
}

#[test]
fn sigiled_sword_of_valeron() {
    let mut g = pod(2);
    let sword = ready(&mut g, 0, catalog::sigiled_sword_of_valeron());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, sword, bear));
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Knight));
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (14, 1));
}

#[test]
fn serpentine_spike() {
    let mut g = pod(2);
    let ids: Vec<CardId> = (0..3).map(|_| ready(&mut g, 1, catalog::craw_wurm())).collect();
    cast(&mut g, catalog::serpentine_spike(), &ids.iter().map(|&i| perm(i)).collect::<Vec<_>>());
    settle(&mut g);
    assert_eq!(ids.iter().map(|&i| g.battlefield_find(i).map(|c| c.damage)).collect::<Vec<_>>(), [Some(2), Some(3), None]);
    assert!(exiled(&g, ids[2]));
}

#[test]
fn kookus() {
    let mut g = pod(2);
    let kookus = ready(&mut g, 0, catalog::kookus());
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 17);
    ready(&mut g, 0, catalog::keeper_of_kookus());
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 17);
    assert!(activate(&mut g, kookus, 0, &[]));
    assert_eq!(pt(&g, kookus), (4, 5));
}

#[test]
fn disciple_of_deceit() {
    let mut g = pod(2);
    let disciple = ready(&mut g, 0, catalog::disciple_of_deceit());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let wanted = g.add_card_to_library(0, catalog::white_knight());
    g.battlefield_find_mut(disciple).unwrap().tapped = true;
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear]), DecisionAnswer::Search(Some(wanted))]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(in_graveyard(&g, 0, bear) && in_hand(&g, 0, wanted), "{}", asked(&g));
}

#[test]
fn alien_symbiosis() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::alien_symbiosis(), &[perm(bear)]);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Menace)), ((3, 3), true));
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Symbiote));
}

#[test]
fn worldly_counsel() {
    let mut g = pod(2);
    for def in [catalog::forest(), catalog::island(), catalog::swamp()] {
        ready(&mut g, 0, def);
    }
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    on_top(&mut g, 0, catalog::forest());
    on_top(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    cast(&mut g, catalog::worldly_counsel(), &[]);
    assert!(in_hand(&g, 0, wurm), "{}", asked(&g));
}

#[test]
fn mudbutton_clanger_and_waterspout_weavers() {
    let mut g = pod(2);
    let goblin = ready(&mut g, 0, catalog::mudbutton_clanger());
    on_top(&mut g, 0, catalog::raging_goblin());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, goblin), (2, 2), "{}", asked(&g));
    let mut g = pod(2);
    let weavers = ready(&mut g, 0, catalog::waterspout_weavers());
    on_top(&mut g, 0, catalog::raging_goblin());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert!(!flying(&g, weavers), "a Goblin is no kin");
}

#[test]
fn crackleburr() {
    let mut g = pod(2);
    let burr = ready(&mut g, 0, catalog::crackleburr());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::hill_giant());
    }
    assert!(activate(&mut g, burr, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 1), g.battlefield.iter().filter(|c| c.tapped).count()), (17, 3));
}

#[test]
fn brightling() {
    let mut g = pod(2);
    let brightling = ready(&mut g, 0, catalog::brightling());
    assert!(activate(&mut g, brightling, 0, &[]) && activate(&mut g, brightling, 1, &[]));
    assert!(has(&g, brightling, Keyword::Vigilance) && has(&g, brightling, Keyword::Lifelink));
    assert!(activate(&mut g, brightling, 2, &[]));
    assert!(in_hand(&g, 0, brightling));
}

#[test]
fn summon_ixion() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let ixion = enters(&mut g, 0, catalog::summon_ixion());
    assert!(exiled(&g, wurm));
    chapter(&mut g, ixion, 2);
    assert_eq!(count(&g, ixion, CounterType::PlusOnePlusOne), 1);
    destroy(&mut g, ixion);
    assert!(on_board(&g, wurm));
}

#[test]
fn space_marine_scout() {
    for behind in [false, true] {
        let mut g = pod(2);
        if behind {
            ready(&mut g, 1, catalog::forest());
        }
        let plains = g.add_card_to_library(0, catalog::plains());
        script(&mut g, [yes(), DecisionAnswer::Search(Some(plains))]);
        enters(&mut g, 0, catalog::space_marine_scout());
        if !behind {
            assert!(!on_board(&g, plains));
        } else if !on_board(&g, plains) {
            script(&mut g, [DecisionAnswer::Search(Some(plains))]);
            enters(&mut g, 0, catalog::space_marine_scout());
            assert!(on_board(&g, plains) && tapped(&g, plains), "{}", asked(&g));
        }
    }
}

#[test]
fn entomber_exarch() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let opt = hand(&mut g, 1, catalog::opt());
    script(&mut g, [DecisionAnswer::Mode(1)]);
    enters(&mut g, 0, catalog::entomber_exarch());
    assert!(in_graveyard(&g, 1, opt) && in_graveyard(&g, 0, bear), "{}", asked(&g));
    enters(&mut g, 0, catalog::entomber_exarch());
    assert!(in_hand(&g, 0, bear));
}

#[test]
fn arana_heart_of_the_spider() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::arana_heart_of_the_spider());
    let top = on_top(&mut g, 0, catalog::memnite());
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!((life(&g, 1), exiled(&g, top)), (17, true));
}
