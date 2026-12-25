//! The two-hundred-twenty-ninth run, fifth part: a creature that has lost its
//! abilities has lost its keywords too, the ones the engine handles itself
//! included; and an enters trigger is one whoever pushes it.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::*;

type Card = fn() -> CardDefinition;

fn tokens(g: &GameState) -> usize {
    g.battlefield.iter().filter(|c| c.is_token).count()
}

fn counters(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).map_or(0, |c| c.counter_kinds().count())
}

/// CR 613.1f / 614.12 — a creature entering under Humility enters as a 1/1 with
/// no counters, choices, tokens or upkeep of its own, and is still there two
/// turns later.
#[test]
fn cr_613_1f_entering_under_humility() {
    let cards: [Card; 22] = [
        catalog::arcbound_worker,
        catalog::rakdos_cackler,
        catalog::zhur_taa_goblin,
        catalog::mycoloth,
        catalog::weaponcraft_enthusiast,
        catalog::changeling_hero,
        catalog::mogg_war_marshal,
        catalog::simic_initiate,
        catalog::etched_oracle,
        catalog::blastoderm,
        catalog::keldon_marauders,
        catalog::waning_wurm,
        catalog::stormblood_berserker,
        catalog::jotun_grunt,
        catalog::phyrexian_soulgorger,
        catalog::breezekeeper,
        catalog::avalanche_riders,
        catalog::deranged_hermit,
        catalog::keldon_champion,
        catalog::deep_forest_hermit,
        catalog::aven_riftwatcher,
        catalog::calciderm,
    ];
    for card in cards {
        let mut g = game(2);
        g.add_card_to_battlefield(1, catalog::humility());
        let name = card().name;
        g.players[1].life = 13;
        let id = play(&mut g, 0, card(), None);
        assert_eq!(pt(&g, id), (1, 1), "{name}");
        assert_eq!((counters(&g, id), tokens(&g)), (0, 0), "{name}");
        for p in [1, 0] {
            main_of(&mut g, p);
        }
        assert!(on_board(&g, id), "{name} stays");
        assert_eq!((counters(&g, id), tokens(&g)), (0, 0), "{name} later");
        assert_eq!((g.players[0].life, g.players[1].life), (20, 13), "{name}");
    }
}

/// CR 603.10a / 613.1f — what dies without abilities leaves nothing: no persist,
/// undying, afterlife or death trigger.
#[test]
fn cr_603_10a_a_frogs_death_triggers_nothing() {
    let cards: [Card; 9] = [
        catalog::young_wolf,
        catalog::kitchen_finks,
        catalog::doomed_traveler,
        catalog::hunted_witness,
        catalog::ministrant_of_obligation,
        catalog::sprouting_thrinax,
        catalog::mitotic_slime,
        catalog::arcbound_worker,
        catalog::sultai_emissary,
    ];
    for card in cards {
        for frog in [false, true] {
            let mut g = game(2);
            let name = card().name;
            let id = g.add_card_to_battlefield(0, card());
            if name == "Arcbound Worker" {
                g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
            }
            g.add_card_to_battlefield(0, catalog::memnite());
            if frog {
                play(&mut g, 1, catalog::turn_to_frog(), perm(id));
            }
            let before = g.battlefield.iter().filter(|c| c.controller == 0).count();
            script(&mut g, vec![DecisionAnswer::Bool(true); 3]);
            play(&mut g, 1, catalog::murder(), perm(id));
            let after = g.battlefield.iter().filter(|c| c.controller == 0).count();
            let grew = g.battlefield.iter().any(|c| c.definition.name == "Memnite" && c.counter_kinds().next().is_some());
            assert_eq!(after >= before || grew, !frog, "{name}, frog {frog}");
        }
    }
}

/// CR 613.1f — a frogged attacker attacks as a 1/1 and no more: annihilator,
/// battle cry, dethrone, melee, myriad, mobilize, flanking and lifelink go.
#[test]
fn cr_613_1f_a_frog_attacks_plainly() {
    let cards: [Card; 14] = [
        catalog::ulamogs_crusher,
        catalog::hero_of_bladehold,
        catalog::scourge_of_the_throne,
        catalog::adriana_captain_of_the_guard,
        catalog::geist_of_saint_traft,
        catalog::vampire_nighthawk,
        catalog::glistener_elf,
        catalog::skyhunter_skirmisher,
        catalog::topan_freeblade,
        catalog::parish_blade_trainee,
        catalog::goblin_guide,
        catalog::boros_challenger,
        catalog::fallen_askari,
        catalog::kitsune_blademaster,
    ];
    for card in cards {
        let mut g = game(2);
        let name = card().name;
        let id = g.add_card_to_battlefield(0, card());
        let mate = g.add_card_to_battlefield(0, catalog::memnite());
        for _ in 0..3 {
            g.add_card_to_battlefield(1, catalog::island());
        }
        put_on_stack(&mut g, 0, catalog::turn_to_frog(), perm(id));
        drain_stack(&mut g);
        attack(&mut g, &[id, mate], 1);
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!((g.players[0].life, g.players[1].life), (20, 18), "{name}");
        assert_eq!((g.players[1].poison_counters, tokens(&g)), (0, 0), "{name}");
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == 1).count(), 3, "{name}");
        assert_eq!(pt(&g, id), (1, 1), "{name}");
        assert_eq!(g.players[1].hand.len(), 0, "{name}");
    }
}

/// CR 613.1f / 702.25a, 702.45a, 702.21a — on defense too: a frogged Samurai has
/// no bushido, a warded creature no ward, a phaser doesn't phase.
#[test]
fn cr_613_1f_a_frog_defends_plainly() {
    let mut g = game(2);
    let samurai = g.add_card_to_battlefield(1, catalog::konda_lord_of_eiganjo());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::turn_to_frog(), perm(samurai));
    attack(&mut g, &[bear], 1);
    block(&mut g, &[(samurai, bear)]);
    drain_stack(&mut g);
    assert_eq!(pt(&g, samurai), (1, 1));
    step_to(&mut g, TurnStep::PostCombatMain);
    assert!(!on_board(&g, samurai) && on_board(&g, bear));

    let mut g = game(2);
    let guard = g.add_card_to_battlefield(1, catalog::tomakul_honor_guard());
    g.add_card_to_battlefield(0, catalog::humility());
    pool(&mut g, 0, 1, 0);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    assert!(act(&mut g, 0, plain(bolt, perm(guard))));
    drain_stack(&mut g);
    assert!(!on_board(&g, guard));

    let mut g = game(2);
    let keeper = g.add_card_to_battlefield(0, catalog::breezekeeper());
    g.add_card_to_battlefield(1, catalog::humility());
    main_of(&mut g, 0);
    assert!(on_board(&g, keeper));
}

/// CR 702.79a / 613.7 — a keyword granted after the strip works: undying from
/// Mikaeus on a creature Humility had stripped before he came.
#[test]
fn cr_613_7_undying_granted_after_a_strip() {
    let mut g = game(2);
    play(&mut g, 0, catalog::humility(), None);
    let bear = play(&mut g, 0, catalog::grizzly_bears(), None);
    play(&mut g, 0, catalog::undying_evil(), perm(bear));
    assert!(has(&g, bear, &Keyword::Undying));
    play(&mut g, 1, catalog::murder(), perm(bear));
    assert!(on_board(&g, bear));
    assert_eq!(counters(&g, bear), 1);
}

/// CR 603.2 / 614.1 — Torpor Orb stops every enters trigger a creature brings,
/// whatever wrote it: exploit, fabricate, champion, echo's own upkeep excepted.
#[test]
fn cr_603_2_torpor_orb_and_keyword_triggers() {
    let cards: [Card; 7] = [
        catalog::weaponcraft_enthusiast,
        catalog::sidisi_undead_vizier,
        catalog::changeling_hero,
        catalog::mogg_war_marshal,
        catalog::deranged_hermit,
        catalog::avalanche_riders,
        catalog::keldon_marauders,
    ];
    for card in cards {
        let mut g = game(2);
        let name = card().name;
        g.add_card_to_battlefield(0, catalog::torpor_orb());
        g.add_card_to_battlefield(0, catalog::memnite());
        let land = g.add_card_to_battlefield(1, catalog::island());
        let id = play(&mut g, 0, card(), None);
        assert!(on_board(&g, id) && on_board(&g, land), "{name}");
        assert_eq!((tokens(&g), g.players[1].life), (0, 20), "{name}");
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 3, "{name}");
    }
}

/// CR 603.2d — Panharmonicon doubles them, the kicked and the offspring one
/// alike.
#[test]
fn cr_603_2d_panharmonicon_and_offspring() {
    for doubled in [false, true] {
        let mut g = game(2);
        if doubled {
            g.add_card_to_battlefield(0, catalog::panharmonicon());
        }
        let id = g.add_card_to_hand(0, catalog::flowerfoot_swordmaster());
        assert!(go(
            &mut g,
            0,
            GameAction::CastSpellKicked { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }
        ));
        assert_eq!(tokens(&g), if doubled { 2 } else { 1 });
    }
}

/// CR 702.176a / 613.1f — a creature that lost its abilities can attack as a
/// defender couldn't, and block as a "can't block" couldn't.
#[test]
fn cr_613_1f_restrictions_go_with_the_abilities() {
    let mut g = game(2);
    let wall = g.add_card_to_battlefield(0, catalog::wall_of_omens());
    let goblin = g.add_card_to_battlefield(1, body("Coward", 2, 2, vec![Keyword::CantBlock]));
    play(&mut g, 1, catalog::humility(), None);
    g.active_player_idx = 0;
    attack(&mut g, &[wall], 1);
    block(&mut g, &[(goblin, wall)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert!(!on_board(&g, wall) && !on_board(&g, goblin));
}

/// CR 608.2d — Global Ruin and Planar Overlay: each player chooses the lands,
/// and a dual land may answer for both its types.
#[test]
fn cr_608_2d_a_land_of_each_basic_type_is_chosen() {
    for ruin in [false, true] {
        let mut g = game(2);
        let isle = g.add_card_to_battlefield(0, catalog::island());
        let other = g.add_card_to_battlefield(0, catalog::island());
        let dual = g.add_card_to_battlefield(0, catalog::underground_sea());
        let theirs = g.add_card_to_battlefield(1, catalog::forest());
        script(&mut g, vec![DecisionAnswer::Cards(vec![other])]);
        play(&mut g, 0, if ruin { catalog::global_ruin() } else { catalog::planar_overlay() }, None);
        let there = [isle, other, dual, theirs].map(|id| on_board(&g, id));
        assert_eq!(there, if ruin { [false, true, true, true] } else { [true, false, false, false] });
    }
}

/// CR 614.12 — a daybound creature entering under Humility starts no day.
#[test]
fn cr_702_145d_no_day_from_a_stripped_werewolf() {
    for strip in [false, true] {
        let mut g = game(2);
        if strip {
            g.add_card_to_battlefield(1, catalog::humility());
        }
        play(&mut g, 0, catalog::brutal_cathar(), None);
        assert_eq!(g.day_night.is_some(), !strip);
    }
}

/// CR 603.2 — "you may put one of those cards": Search the City's owner may
/// leave the card in exile.
#[test]
fn cr_608_2d_search_the_city_may_leave_the_card() {
    for take in [false, true] {
        let mut g = game(2);
        g.players[0].library.clear();
        g.add_card_to_library(0, catalog::grizzly_bears());
        let city = play(&mut g, 0, catalog::search_the_city(), None);
        script(&mut g, vec![DecisionAnswer::Bool(take)]);
        play(&mut g, 0, catalog::grizzly_bears(), None);
        assert_eq!((g.players[0].hand.len(), on_board(&g, city)), (usize::from(take), !take));
    }
}

/// CR 701.23a — whoever searches picks: Auratouched Mage from the library alone
/// (into hand if she is gone), Boonweaver Giant from three zones, Gaea's Balance
/// a land for each type.
#[test]
fn cr_701_23a_the_searcher_picks_the_card() {
    for (departed, everywhere) in [(false, false), (true, false), (false, true)] {
        let mut g = game(2);
        let gone = g.add_card_to_graveyard(0, catalog::spectra_ward());
        g.add_card_to_library(0, catalog::spectra_ward());
        let rancor = g.add_card_to_library(0, catalog::rancor());
        let host = g.add_card_to_hand(0, if everywhere { catalog::boonweaver_giant() } else { catalog::auratouched_mage() });
        fund(&mut g, 0);
        g.active_player_idx = 0;
        assert!(act(&mut g, 0, plain(host, None)));
        resolve_top(&mut g);
        if departed {
            let kill = g.add_card_to_hand(1, catalog::murder());
            fund(&mut g, 1);
            assert!(act(&mut g, 1, plain(kill, perm(host))));
            resolve_top(&mut g);
        }
        script(
            &mut g,
            match (departed, everywhere) {
                (true, _) => vec![DecisionAnswer::Search(Some(rancor))],
                (_, true) => vec![DecisionAnswer::Bool(true), DecisionAnswer::Cards(vec![gone])],
                _ => vec![DecisionAnswer::Cards(vec![rancor])],
            },
        );
        drain_stack(&mut g);
        assert_eq!(held(&g, 0, rancor), departed);
        assert_eq!(buried(&g, 0, gone), !everywhere);
        let worn = if everywhere { gone } else { rancor };
        assert_eq!(g.battlefield_find(worn).and_then(|c| c.attached_to), (!departed).then_some(host));
    }

    let mut g = game(2);
    for _ in 0..5 {
        g.add_card_to_battlefield(0, catalog::wastes());
    }
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::forest());
    let dual = g.add_card_to_library(0, catalog::tropical_island());
    script(&mut g, vec![DecisionAnswer::Search(Some(dual))]);
    play(&mut g, 0, catalog::gaeas_balance(), None);
    assert!(on_board(&g, dual), "the Island");
}

/// CR 702.145d — a daybound spell makes no day until it is a permanent.
#[test]
fn cr_702_145d_a_countered_werewolf_starts_no_day() {
    let mut g = game(2);
    let id = put_on_stack(&mut g, 0, catalog::brutal_cathar(), None);
    assert!(g.day_night.is_none());
    let stop = g.add_card_to_hand(1, catalog::counterspell());
    fund(&mut g, 1);
    assert!(act(&mut g, 1, plain(stop, perm(id))));
    drain_stack(&mut g);
    assert!(g.day_night.is_none());
}

/// CR 702.145b-c — a daybound creature transforms by daybound alone (Moonmist
/// does nothing), and at once when it is night and it has the keyword again.
#[test]
fn cr_702_145b_daybound_alone_transforms_it() {
    use crabomination::game::types::DayNight;
    let mut g = game(2);
    let id = play(&mut g, 0, catalog::brutal_cathar(), None);
    play(&mut g, 0, catalog::moonmist(), None);
    assert!(!g.battlefield_find(id).unwrap().transformed);

    let mut g = game(2);
    let humility = play(&mut g, 1, catalog::humility(), None);
    let id = play(&mut g, 0, catalog::brutal_cathar(), None);
    g.set_day_night(DayNight::Night, &mut vec![]);
    assert!(!g.battlefield_find(id).unwrap().transformed);
    play(&mut g, 1, catalog::disenchant(), perm(humility));
    assert!(g.battlefield_find(id).unwrap().transformed);
}
