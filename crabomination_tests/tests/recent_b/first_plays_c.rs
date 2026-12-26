//! Cards no test had ever played, third part.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

/// `card_id` cast with `kickers` paid, off a full pool.
fn kicked(g: &mut GameState, card_id: CardId, kickers: Vec<u8>) {
    flood(g, 0);
    g.perform_action(GameAction::CastSpellKickers { card_id, kickers, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(g);
    settle(g);
}

#[test]
fn from_beyond() {
    let mut g = pod(2);
    let beyond = ready(&mut g, 0, catalog::from_beyond());
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (1, 1));
    let titan = g.add_card_to_library(0, catalog::emrakul_the_aeons_torn());
    script(&mut g, [DecisionAnswer::Search(Some(titan))]);
    assert!(activate(&mut g, beyond, 0, &[]));
    assert!(in_hand(&g, 0, titan) && !on_board(&g, beyond), "{}", asked(&g));
}

#[test]
fn exploding_barrel() {
    let mut g = pod(2);
    let barrel = ready(&mut g, 0, catalog::exploding_barrel());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    put(&mut g, barrel, CounterType::Pressure, 7);
    let blow = |g: &mut GameState, mana: u32| {
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(mana);
        g.priority.player_with_priority = 0;
        let act = GameAction::ActivateAbility { card_id: barrel, ability_index: 1, target: Some(perm(wurm)), additional_targets: vec![], x_value: None, mode: None };
        g.perform_action(act).is_ok()
    };
    assert!(!blow(&mut g.clone(), 0) && blow(&mut g, 1));
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, wurm) && !on_board(&g, barrel));
}

#[test]
fn sturdy_hatchling() {
    let mut g = pod(2);
    let egg = enters(&mut g, 0, catalog::sturdy_hatchling());
    assert_eq!(pt(&g, egg), (2, 2));
    cast(&mut g, catalog::opt(), &[]);
    cast(&mut g, catalog::coiling_oracle(), &[]);
    assert_eq!(pt(&g, egg), (5, 5), "a green and blue spell is both");
    assert!(activate(&mut g, egg, 0, &[]));
    assert!(has(&g, egg, Keyword::Shroud));
}

#[test]
fn general_tazri() {
    let mut g = pod(2);
    let ally = g.add_card_to_library(0, catalog::drana_liberator_of_malakir());
    script(&mut g, [DecisionAnswer::Search(Some(ally))]);
    let tazri = enters(&mut g, 0, catalog::general_tazri());
    assert!(in_hand(&g, 0, ally), "{}", asked(&g));
    let drana = ready(&mut g, 0, catalog::drana_liberator_of_malakir());
    assert!(activate(&mut g, tazri, 0, &[]));
    assert_eq!((pt(&g, tazri), pt(&g, drana)), ((5, 6), (4, 5)), "white and black");
}

#[test]
fn founding_the_third_path() {
    let mut g = pod(2);
    let bolt = bury(&mut g, 0, catalog::divination());
    let saga = ready(&mut g, 0, catalog::founding_the_third_path());
    let held = cards(&g, 0);
    script(&mut g, [yes()]);
    chapter(&mut g, saga, 3);
    assert!(exiled(&g, bolt));
    let _ = held;
}

#[test]
fn forgehammer_centurion() {
    let mut g = pod(2);
    let centurion = ready(&mut g, 0, catalog::forgehammer_centurion());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    for def in [catalog::memnite(), catalog::sol_ring()] {
        let id = ready(&mut g, 0, def);
        destroy(&mut g, id);
    }
    assert_eq!(count(&g, centurion, CounterType::Oil), 2);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, centurion, 1));
    assert_eq!(count(&g, centurion, CounterType::Oil), 0, "{}", asked(&g));
    assert!(!block(&mut g, &[(wall, centurion)]));
}

#[test]
fn thor_god_of_thunder() {
    let mut g = pod(2);
    let opt = bury(&mut g, 0, catalog::divination());
    enters(&mut g, 0, catalog::thor_god_of_thunder());
    assert!(exiled(&g, opt));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: opt, target: None, additional_targets: vec![], mode: None, x_value: None })
        .or_else(|_| g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: opt, target: None, additional_targets: vec![], mode: None, x_value: None }))
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 17, "a Divination's three");
}

#[test]
fn mastermind_plum() {
    let mut g = pod(2);
    let plum = ready(&mut g, 0, catalog::mastermind_plum());
    let ring = bury(&mut g, 1, catalog::sol_ring());
    assert!(attack(&mut g, plum, 1));
    assert!(exiled(&g, ring));
    let treasure = of_name(&g, "Treasure")[0];
    g.step = TurnStep::PostCombatMain;
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let crack = GameAction::ActivateAbility { card_id: treasure, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(crack).unwrap();
    let held = cards(&g, 0);
    let card_id = hand(&mut g, 0, catalog::wayfarers_bauble());
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0) - held, life(&g, 0)), (1, 19));
}

#[test]
fn godo_bandit_warlord() {
    let mut g = pod(2);
    let blade = g.add_card_to_library(0, catalog::bonesplitter());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(blade))]);
    let godo = enters(&mut g, 0, catalog::godo_bandit_warlord());
    assert!(on_board(&g, blade), "{}", asked(&g));
    g.clear_sickness(godo);
    assert!(attack(&mut g, godo, 1));
    assert!(!tapped(&g, godo));
    while g.step != TurnStep::BeginCombat {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    fight_out(&mut g, &[(godo, 1)], &[]);
    assert_eq!((life(&g, 1), g.active_player_idx), (14, 0));
}

#[test]
fn treacherous_vampire() {
    let mut g = pod(2);
    let vampire = ready(&mut g, 0, catalog::treacherous_vampire());
    let mut fed = g.clone();
    let food = bury(&mut fed, 0, catalog::forest());
    script(&mut fed, [DecisionAnswer::Cards(vec![food])]);
    assert!(attack(&mut fed, vampire, 1));
    assert_eq!((on_board(&fed, vampire), exiled(&fed, food)), (true, true), "{}", asked(&fed));
    assert!(attack(&mut g.clone(), vampire, 1));
    for _ in 0..7 {
        bury(&mut g, 0, catalog::forest());
    }
    assert_eq!(pt(&g, vampire), (6, 6));
    destroy(&mut g, vampire);
    assert_eq!(life(&g, 0), 14);
}

#[test]
fn slimefoot_and_squee() {
    let mut g = pod(2);
    let duo = enters(&mut g, 0, catalog::slimefoot_and_squee());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    assert_eq!(of_name(&g, "Saproling").len(), 1);
    assert!(!activate(&mut g, duo, 0, &[perm(wurm)]), "from the graveyard");
    destroy(&mut g, duo);
    assert!(activate(&mut g, duo, 0, &[perm(wurm)]));
    assert!(on_board(&g, duo) && on_board(&g, wurm));
    assert_eq!(of_name(&g, "Saproling").len(), 1, "one sacrificed, one made");
}

#[test]
fn ob_nixilis_the_ascended() {
    let mut g = pod(2);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(a).unwrap().tapped = true;
    enters(&mut g, 0, catalog::ob_nixilis_the_ascended());
    assert_eq!((on_board(&g, a), on_board(&g, b), life(&g, 0)), (false, true, 21));
    end_step(&mut g, 1);
    assert_eq!(tokens(&g, 0).iter().map(|&t| (pt(&g, t), flying(&g, t))).collect::<Vec<_>>(), [((4, 4), true)]);
}

#[test]
fn nahiris_resolve() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::nahiris_resolve());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    assert_eq!(pt(&g, bear), (3, 2));
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    end_step(&mut g, 0);
    assert!(exiled(&g, bear) && on_board(&g, ring), "{}", asked(&g));
    upkeep(&mut g, 1);
    assert!(exiled(&g, bear));
    upkeep(&mut g, 0);
    assert!(on_board(&g, bear));
}

#[test]
fn wormfang_crab() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let crab = enters(&mut g, 0, catalog::wormfang_crab());
    assert!(exiled(&g, ring));
    destroy(&mut g, crab);
    assert!(on_board(&g, ring));
}

#[test]
fn thicket_elemental() {
    let mut g = pod(2);
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    let forest = on_top(&mut g, 0, catalog::forest());
    let card = hand(&mut g, 0, catalog::thicket_elemental());
    script(&mut g, [yes()]);
    kicked(&mut g, card, vec![0]);
    assert!(on_board(&g, wurm), "{}", asked(&g));
    assert!(g.players[0].library.iter().any(|c| c.id == forest));
}

#[test]
fn kairi_the_swirling_sky() {
    let mut g = pod(2);
    let kairi = ready(&mut g, 0, catalog::kairi_the_swirling_sky());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let deck = g.players[0].library.len();
    destroy(&mut g, kairi);
    assert!(!on_board(&g, bear) || deck - g.players[0].library.len() == 6);
}

#[test]
fn julian_bashir_frontier_doctor() {
    let mut g = pod(2);
    let doctor = ready(&mut g, 0, catalog::julian_bashir_frontier_doctor());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    draws(&mut g, 0, 2);
    assert_eq!(pt(&g, doctor), (2, 2));
    assert!(attack(&mut g, doctor, 1));
    assert!(on_board(&g, bear));
}

#[test]
fn whip_vine() {
    let mut g = pod(2);
    let vine = ready(&mut g, 1, catalog::whip_vine());
    let angel = ready(&mut g, 0, catalog::wind_drake());
    assert!(attack(&mut g, angel, 1));
    assert!(block(&mut g, &[(vine, angel)]));
    assert!(activate_by(&mut g, 1, vine, 0, &[perm(angel)]));
    drain_stack(&mut g);
    assert!(tapped(&g, angel));
    g.battlefield_find_mut(vine).unwrap().tapped = true;
    until(&mut g, 1, TurnStep::Upkeep);
    g.battlefield_find_mut(vine).unwrap().tapped = true;
    let mut held = g.clone();
    until(&mut held, 0, TurnStep::PreCombatMain);
    assert!(tapped(&held, angel));
    destroy(&mut g, vine);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!tapped(&g, angel));
}

#[test]
fn the_mirari_conjecture() {
    let mut g = pod(2);
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let sorcery = bury(&mut g, 0, catalog::divination());
    let saga = enters(&mut g, 0, catalog::the_mirari_conjecture());
    assert!(in_hand(&g, 0, bolt));
    chapter(&mut g, saga, 2);
    assert!(in_hand(&g, 0, sorcery));
    chapter(&mut g, saga, 3);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 8);
}

#[test]
fn six_sided_die() {
    let mut fates = std::collections::HashSet::new();
    for seed in 0..40 {
        let mut g = pod(2);
        g.rng.reseed(seed);
        let wurm = ready(&mut g, 1, catalog::colossal_dreadmaw());
        cast(&mut g, catalog::six_sided_die(), &[perm(wurm)]);
        settle(&mut g);
        fates.insert(match g.battlefield_find(wurm) {
            Some(c) if c.damage == 3 => {
                assert_eq!(life(&g, 0), 23);
                3
            }
            Some(_) => match pt(&g, wurm) {
                (6, 1) => 1,
                (4, 4) => 2,
                (2, 2) => 4,
                other => panic!("{other:?}"),
            },
            None if exiled(&g, wurm) => 6,
            None => 5,
        });
    }
    assert_eq!(fates.len(), 6, "{fates:?}");
}

#[test]
fn myojin_of_infinite_rage() {
    let mut g = pod(2);
    let myojin = cast(&mut g, catalog::myojin_of_infinite_rage(), &[]);
    assert_eq!(count(&g, myojin, CounterType::Divinity), 1);
    let forest = ready(&mut g, 1, catalog::forest());
    assert!(has(&g, myojin, Keyword::Indestructible));
    assert!(activate(&mut g, myojin, 0, &[]));
    assert!(!on_board(&g, forest) && !has(&g, myojin, Keyword::Indestructible));
    let mut g = pod(2);
    let myojin = enters(&mut g, 0, catalog::myojin_of_infinite_rage());
    assert_eq!(count(&g, myojin, CounterType::Divinity), 0);
}

#[test]
fn living_laser() {
    let mut g = pod(2);
    let laser = ready(&mut g, 0, catalog::living_laser());
    for _ in 0..2 {
        hand(&mut g, 0, catalog::forest());
    }
    cast(&mut g, catalog::mind_rot(), &[Target::Player(0)]);
    fight_out(&mut g, &[(laser, 1)], &[]);
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (8, 2));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn kithkeeper() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::hill_giant());
    let keeper = cast(&mut g, catalog::kithkeeper(), &[]);
    assert_eq!(tokens(&g, 0).len(), 3, "white, green and red");
    assert!(activate(&mut g, keeper, 0, &[]));
    assert_eq!((pt(&g, keeper), flying(&g, keeper)), ((6, 3), true));
}

#[test]
fn flash_conscription() {
    for white in [false, true] {
        let mut g = pod(2);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let card_id = hand(&mut g, 0, catalog::flash_conscription());
        let pool = &mut g.players[0].mana_pool;
        pool.add(Color::Red, if white { 5 } else { 6 });
        pool.add(Color::White, u32::from(white));
        g.perform_action(GameAction::CastSpell { card_id, target: Some(perm(wurm)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
        drain_stack(&mut g);
        fight_out(&mut g, &[(wurm, 1)], &[]);
        assert_eq!((life(&g, 1), life(&g, 0)), (14, if white { 26 } else { 20 }));
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!(g.battlefield_find(wurm).unwrap().controller, 1);
    }
}

#[test]
fn nightscape_and_stormscape_battlemages() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let land = ready(&mut g, 1, catalog::forest());
    let card = hand(&mut g, 0, catalog::nightscape_battlemage());
    kicked(&mut g, card, vec![0, 1]);
    assert!(in_hand(&g, 1, bear) && in_graveyard(&g, 1, land));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let card = hand(&mut g, 0, catalog::stormscape_battlemage());
    kicked(&mut g, card, vec![0, 1]);
    assert_eq!((life(&g, 0), on_board(&g, bear)), (23, false));
    let plain = cast(&mut g, catalog::stormscape_battlemage(), &[]);
    assert!(on_board(&g, plain) && life(&g, 0) == 23);
}

#[test]
fn erratic_explosion() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::craw_wurm());
    let forest = on_top(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::erratic_explosion(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 14);
    assert!(g.players[0].library.iter().rev().take(2).any(|c| c.id == forest));
}

#[test]
fn tori_davenant_fury_rider() {
    let mut g = pod(2);
    let tori = ready(&mut g, 0, catalog::tori_davenant_fury_rider());
    let red = ready(&mut g, 0, catalog::hill_giant());
    let white = ready(&mut g, 0, catalog::white_knight());
    assert!(attack_all(&mut g, &[(tori, 1), (red, 1), (white, 1)]));
    assert_eq!((pt(&g, tori), pt(&g, red), pt(&g, white)), ((3, 3), (4, 4), (3, 3)));
    assert!(has(&g, red, Keyword::Trample) && !has(&g, white, Keyword::Trample) && !tapped(&g, white) && tapped(&g, red));
}

#[test]
fn oath_of_ghouls() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::oath_of_ghouls());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear])]);
    upkeep(&mut g, 1);
    assert!(in_graveyard(&g, 0, bear), "their graveyard has fewer");
    upkeep(&mut g, 0);
    assert!(in_hand(&g, 0, bear), "{}", asked(&g));
}

#[test]
fn moon_girl_and_devil_dinosaur() {
    let mut g = pod(2);
    let pair = ready(&mut g, 0, catalog::moon_girl_and_devil_dinosaur());
    let held = cards(&g, 0);
    enters(&mut g, 0, catalog::sol_ring());
    enters(&mut g, 0, catalog::sol_ring());
    assert_eq!(cards(&g, 0) - held, 1);
    draws(&mut g, 0, 1);
    assert_eq!((pt(&g, pair), has(&g, pair, Keyword::Trample)), ((6, 6), true));
}

#[test]
fn gurgling_anointer() {
    let mut g = pod(2);
    let horror = ready(&mut g, 0, catalog::gurgling_anointer());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    draws(&mut g, 0, 2);
    assert_eq!(pt(&g, horror), (2, 4));
    destroy(&mut g, horror);
    assert!(on_board(&g, bear));
}

#[test]
fn dawn_of_the_dead() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dawn_of_the_dead());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 0), on_board(&g, wurm)), (19, true), "{}", asked(&g));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(exiled(&g, wurm));
}

#[test]
fn the_spear_of_bashenga() {
    let mut g = pod(2);
    let spear = enters(&mut g, 0, catalog::the_spear_of_bashenga());
    assert_eq!(g.monarch, Some(0));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, spear, bear));
    g.monarch = Some(1);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    g.battlefield_find_mut(ring).unwrap().tapped = true;
    assert!(attack(&mut g, bear, 1));
    assert!(!on_board(&g, ring) && !tapped(&g, bear));
}

#[test]
fn skyfisher_spider() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::memnite());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    script(&mut g, [yes()]);
    let spider = enters(&mut g, 0, catalog::skyfisher_spider());
    assert!(!on_board(&g, ring), "{}", asked(&g));
    script(&mut g, [yes()]);
    destroy(&mut g, spider);
    assert_eq!((life(&g, 0), exiled(&g, spider)), (22, true), "{}", asked(&g));
}

#[test]
fn gruesome_encore() {
    let mut g = pod(2);
    let wurm = bury(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::gruesome_encore(), &[perm(wurm)]);
    assert!(has(&g, wurm, Keyword::Haste));
    let mut bounced = g.clone();
    cast(&mut bounced, catalog::unsummon(), &[perm(wurm)]);
    assert!(exiled(&bounced, wurm));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(exiled(&g, wurm));
}

#[test]
fn vile_requiem() {
    let mut g = pod(2);
    let requiem = ready(&mut g, 0, catalog::vile_requiem());
    let green = ready(&mut g, 1, catalog::grizzly_bears());
    let black = ready(&mut g, 1, catalog::vampire_nighthawk());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    upkeep(&mut g, 0);
    assert_eq!(count(&g, requiem, CounterType::Verse), 2, "{}", asked(&g));
    assert!(!activate(&mut g.clone(), requiem, 0, &[perm(black)]));
    assert!(activate(&mut g, requiem, 0, &[perm(green)]));
    assert!(!on_board(&g, green));
}

#[test]
fn grilka_widowed_warrior() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    enters(&mut g, 0, catalog::grilka_widowed_warrior());
    fight_out(&mut g, &[(wurm, 1)], &[]);
    let treasures = of_name(&g, "Treasure");
    assert_eq!((treasures.len(), life(&g, 1)), (6, 14));
    assert!(treasures.iter().all(|&t| tapped(&g, t)));
}

#[test]
fn butch_deloria_tunnel_snake() {
    let mut g = pod(2);
    let butch = ready(&mut g, 0, catalog::butch_deloria_tunnel_snake());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, butch, 0, &[perm(bear)]));
    assert!(has(&g, bear, Keyword::Menace));
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Rogue));
    assert!(attack(&mut g, butch, 1));
    assert_eq!(pt(&g, butch), (3, 3));
}

#[test]
fn strength_testing_hammer() {
    let mut g = pod(2);
    let hammer = ready(&mut g, 0, catalog::strength_testing_hammer());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, hammer, bear));
    let held = cards(&g, 0);
    assert!(attack(&mut g, bear, 1));
    assert!((3..=8).contains(&pt(&g, bear).0));
    assert_eq!(cards(&g, 0) - held, 1);
}

#[test]
fn fell_shepherd() {
    let mut g = pod(2);
    let shepherd = ready(&mut g, 0, catalog::fell_shepherd());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let old = bury(&mut g, 0, catalog::craw_wurm());
    let elves = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(activate(&mut g, shepherd, 0, &[perm(elves)]));
    settle(&mut g);
    assert!(!on_board(&g, elves) && !on_board(&g, bear));
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(shepherd, 1)], &[]);
    assert!(in_hand(&g, 0, bear) && in_graveyard(&g, 0, old), "{}", asked(&g));
}

#[test]
fn spellbinder() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bolt])]);
    let binder = enters(&mut g, 0, catalog::spellbinder());
    assert!(exiled(&g, bolt), "{}", asked(&g));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, binder, bear));
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bolt]), yes(), DecisionAnswer::Target(Target::Player(1))]);
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!((life(&g, 1), exiled(&g, bolt)), (15, true), "{}", asked(&g));
}

#[test]
fn purestrain_genestealer() {
    let mut g = pod(2);
    let stealer = enters(&mut g, 0, catalog::purestrain_genestealer());
    g.clear_sickness(stealer);
    script(&mut g, [yes()]);
    let lands = of_name(&g, "Island").len();
    assert!(attack(&mut g, stealer, 1));
    assert_eq!((pt(&g, stealer), of_name(&g, "Island").len() - lands), ((2, 2), 1), "{}", asked(&g));
}

#[test]
fn mul_daya_channelers() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::mul_daya_channelers());
    on_top(&mut g, 0, catalog::opt());
    assert_eq!(pt(&g, elf), (2, 2));
    assert!(!activate(&mut g, elf, 0, &[]));
    on_top(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, elf), (5, 5));
    on_top(&mut g, 0, catalog::forest());
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let tap = GameAction::ActivateAbility { card_id: elf, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    assert!(g.perform_action(tap).is_ok());
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 2);
}

#[test]
fn the_flood_of_mars() {
    let mut g = pod(2);
    let flood_ = ready(&mut g, 0, catalog::the_flood_of_mars());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, flood_, 1));
    assert_eq!((name(&g, bear), count(&g, bear, CounterType::Flood)), ("The Flood of Mars", 1));
    destroy(&mut g, bear);
    let forest = ready(&mut g, 1, catalog::forest());
    g.battlefield_find_mut(flood_).unwrap().tapped = false;
    assert!(attack(&mut g, flood_, 1));
    let kinds = g.computed_permanent(forest).unwrap().subtypes().land_types.clone();
    assert!(kinds.contains(&LandType::Island) && kinds.contains(&LandType::Forest));
}

#[test]
fn primordial_ooze() {
    let mut g = pod(2);
    let ooze = ready(&mut g, 0, catalog::primordial_ooze());
    g.players[0].mana_pool.empty();
    upkeep(&mut g, 0);
    assert_eq!((pt(&g, ooze), tapped(&g, ooze), life(&g, 0)), ((2, 2), true, 19));
}

#[test]
fn dragon_breath() {
    let mut g = pod(2);
    let breath = bury(&mut g, 0, catalog::dragon_breath());
    script(&mut g, [yes()]);
    let wurm = enters(&mut g, 0, catalog::craw_wurm());
    assert_eq!(g.battlefield_find(breath).and_then(|c| c.attached_to), Some(wurm), "{}", asked(&g));
    assert!(has(&g, wurm, Keyword::Haste));
}

#[test]
fn flaming_tyrannosaurus() {
    let mut g = pod(3);
    let rex = ready(&mut g, 0, catalog::flaming_tyrannosaurus());
    let think = bury(&mut g, 0, catalog::think_twice());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFlashback { card_id: think, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, rex), life(&g, 1) + life(&g, 2)), ((6, 6), 37));
    destroy(&mut g, rex);
    assert_eq!(life(&g, 1) + life(&g, 2), 25);
}

#[test]
fn necrosquito() {
    let mut g = pod(2);
    let bug = enters(&mut g, 0, catalog::necrosquito());
    assert_eq!(pt(&g, bug), (2, 2));
    let ring = ready(&mut g, 0, catalog::sol_ring());
    destroy(&mut g, ring);
    assert_eq!(pt(&g, bug), (3, 3));
}

#[test]
fn go_ninja_go_and_exploding_borders() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::craw_wurm());
    let visionary = ready(&mut g, 0, catalog::elvish_visionary());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let card_id = hand(&mut g, 0, catalog::go_ninja_go());
    flood(&mut g, 0);
    let held = cards(&g, 0);
    let both = GameAction::CastSpellSpree { card_id, spree_modes: vec![0, 1], target: Some(perm(visionary)), additional_targets: vec![perm(giant)], x_value: None };
    g.perform_action(both).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert_eq!((cards(&g, 0), on_board(&g, giant)), (held, false));
    ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::exploding_borders(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 18, "a Forest and the Island it fetched");
}
