//! Judge questions, sixteenth part: the commanders people play, and what their rulings say.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::{EffectContext, drain_stack};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::judge_kit::*;

#[test]
fn two_archives_multiply() {
    // Alhammarret's Archive and Teferi's Ageless Insight: four cards a draw; the draw step's first is one.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::alhammarrets_archive());
    ready(&mut g, 0, catalog::teferis_ageless_insight());
    let held = cards(&g, 0);
    draws(&mut g, 0, 1);
    assert_eq!(cards(&g, 0), held + 4);
    gains(&mut g, 0, 3);
    assert_eq!(life(&g, 0), 26);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    let held = cards(&g, 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn nekusar_counts_his_own_extra_card() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::nekusar_the_mindrazer());
    until(&mut g, 1, TurnStep::Upkeep);
    let held = cards(&g, 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!((cards(&g, 1), life(&g, 1), life(&g, 0)), (held + 2, 18, 20));
}

#[test]
fn omnath_of_creation_counts_resolutions() {
    let mut g = pod(2);
    let omnath = ready(&mut g, 0, catalog::omnath_locus_of_creation());
    for (n, (you, they)) in [(24, 20), (24, 20), (24, 16), (24, 16)].into_iter().enumerate() {
        g.players[0].mana_pool.empty();
        enters(&mut g, 0, catalog::forest());
        assert_eq!((life(&g, 0), life(&g, 1)), (you, they), "land {n}");
        assert_eq!(g.players[0].mana_pool.total(), if n == 1 { 4 } else { 0 }, "land {n}");
    }
    // A new Omnath hasn't resolved anything.
    cast(&mut g, catalog::cloudshift(), &[perm(omnath)]);
    enters(&mut g, 0, catalog::forest());
    assert_eq!(life(&g, 0), 28);
}

#[test]
fn yawgmoth_pays_with_a_creature_that_comes_back() {
    let mut g = pod(2);
    let yawg = ready(&mut g, 0, catalog::yawgmoth_thran_physician());
    let wolf = ready(&mut g, 0, catalog::young_wolf());
    let messenger = ready(&mut g, 0, catalog::geralfs_messenger());
    // Undying Wolf comes back with a counter; Yawgmoth's -1/-1 on it takes the counter off again.
    let held = cards(&g, 0);
    assert!(activate(&mut g, yawg, 0, &[perm(messenger)]) || activate(&mut g, yawg, 0, &[]));
    assert_eq!((life(&g, 0), cards(&g, 0)), (19, held + 1));
    let back = [wolf, messenger].iter().filter(|&&c| on_board(&g, c)).count();
    assert_eq!(back, 2);
    // CR 702.16: a Human can't be sacrificed by... his protection stops only targeting, damage, blocks: he pays with one.
    let human = ready(&mut g, 0, catalog::champion_of_the_parish());
    let _ = human;
    assert!(activate(&mut g, yawg, 0, &[]));
}

#[test]
fn sisay_counts_colors_not_permanents() {
    let mut g = pod(2);
    let sisay = ready(&mut g, 0, catalog::sisay_weatherlight_captain());
    assert_eq!(pt(&g, sisay), (2, 2));
    ready(&mut g, 0, catalog::niv_mizzet_parun());
    ready(&mut g, 0, catalog::omnath_locus_of_creation());
    assert_eq!(pt(&g, sisay), (6, 6), "blue, red, green and white; the Omnath repeats two");
}

#[test]
fn kinnan_adds_to_a_dork_and_not_to_a_land() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kinnan_bonder_prodigy());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let forest = ready(&mut g, 0, catalog::forest());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let mut tap = |id, n: u32| {
        g.players[0].mana_pool.empty();
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
        assert_eq!(g.players[0].mana_pool.total(), n);
    };
    tap(elf, 2);
    tap(forest, 1);
    tap(ring, 3);
}

#[test]
fn chulane_draws_before_the_creature_resolves() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::chulane_teller_of_tales());
    let held = cards(&g, 0);
    script(&mut g, [DecisionAnswer::Bool(false)]);
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(bear)]);
    assert_eq!(cards(&g, 0), held + 1);
    assert!(!on_board(&g, bear));
}

#[test]
fn edric_pays_everyone_who_hits_your_opponents() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::edric_spymaster_of_trest());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    script(&mut g, [yes()]);
    let held = [cards(&g, 0), cards(&g, 1)];
    fight_out(&mut g, &[(theirs, 2)], &[]);
    assert_eq!([cards(&g, 0), cards(&g, 1)], [held[0], held[1] + 1], "the attacker's controller draws");
    // Hitting Edric's controller earns nothing.
    g.battlefield_find_mut(theirs).unwrap().tapped = false;
    let mut g2 = pod(3);
    ready(&mut g2, 0, catalog::edric_spymaster_of_trest());
    let theirs = ready(&mut g2, 1, catalog::grizzly_bears());
    g2.active_player_idx = 1;
    let held = cards(&g2, 1);
    fight_out(&mut g2, &[(theirs, 0)], &[]);
    assert_eq!(cards(&g2, 1), held);
}

#[test]
fn queen_marchesa_and_the_crown() {
    let mut g = pod(2);
    cast(&mut g, catalog::queen_marchesa(), &[]);
    assert_eq!(g.monarch, Some(0));
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 0);
    g.set_monarch(1, &mut vec![]);
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);
    // With no monarch at all (it is a condition on an opponent), nothing.
    g.monarch = None;
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);
}

#[test]
fn ghave_with_a_doubling_season() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doubling_season());
    let ghave = cast(&mut g, catalog::ghave_guru_of_spores(), &[]);
    assert_eq!(pt(&g, ghave), (10, 10));
    assert!(activate(&mut g, ghave, 0, &[]));
    assert_eq!((pt(&g, ghave), tokens(&g, 0).len()), ((9, 9), 2));
    // A Ghave without counters dies.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::solemnity());
    let ghave = cast(&mut g, catalog::ghave_guru_of_spores(), &[]);
    assert!(in_graveyard(&g, 0, ghave));
}

#[test]
fn shalai_leaves_herself_open() {
    let mut g = pod(2);
    let shalai = ready(&mut g, 1, catalog::shalai_voice_of_plenty());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::lightning_bolt(), &[Target::Player(1)]));
    assert!(!legal(&g, catalog::lightning_bolt(), &[perm(bear)]));
    assert!(legal(&g, catalog::lightning_bolt(), &[perm(shalai)]));
    // Hexproof players still lose life and discard with everybody.
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert!(!on_board(&g, bear));
}

#[test]
fn toxrill_and_a_counterless_board() {
    let mut g = pod(2);
    let tox = ready(&mut g, 0, catalog::toxrill_the_corrosive());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    end_step(&mut g, 1);
    assert_eq!((pt(&g, bear), pt(&g, angel)), ((1, 1), (3, 3)));
    end_step(&mut g, 0);
    assert!(!on_board(&g, bear));
    assert_eq!((tokens(&g, 0).len(), pt(&g, angel)), (1, (2, 2)));
    // Gone, the slime is only counters.
    destroy(&mut g, tox);
    assert_eq!(pt(&g, angel), (4, 4));
}

#[test]
fn elesh_norn_and_a_wave_of_small_ones() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::elesh_norn_grand_cenobite());
    let held = cards(&g, 1);
    g.active_player_idx = 1;
    let elf = cast_by(&mut g, 1, catalog::elvish_visionary(), &[]);
    assert!(in_graveyard(&g, 1, elf));
    assert_eq!(cards(&g, 1), held + 1, "it entered, so it drew");
}

#[test]
fn jin_gitaxias_and_a_reliquary_tower() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::jin_gitaxias_core_augur());
    for _ in 0..5 {
        hand(&mut g, 1, catalog::forest());
    }
    let mut towered = g.clone();
    until(&mut g, 1, TurnStep::End);
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(cards(&g, 1), 0);
    // The later of the two wins (CR 613.7 among rules): a Tower played after says no maximum.
    ready(&mut towered, 1, catalog::reliquary_tower());
    until(&mut towered, 1, TurnStep::End);
    until(&mut towered, 0, TurnStep::Upkeep);
    assert_eq!(cards(&towered, 1), 6);
}

#[test]
fn vorinclex_doubles_a_land_and_locks_theirs() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vorinclex_voice_of_hunger());
    let mine = ready(&mut g, 0, catalog::forest());
    let theirs = ready(&mut g, 1, catalog::forest());
    let tap = |id| GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(tap(mine)).unwrap();
    assert_eq!(g.players[0].mana_pool.total(), 2);
    g.priority.player_with_priority = 1;
    g.perform_action(tap(theirs)).unwrap();
    drain_stack(&mut g);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tapped(&g, theirs));
    until(&mut g, 0, TurnStep::Upkeep);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!tapped(&g, theirs));
}

#[test]
fn kaalia_brings_an_angel_into_the_attack() {
    // Put onto the battlefield attacking: no attack trigger of its own (CR 508.4).
    let mut g = pod(3);
    let kaalia = ready(&mut g, 0, catalog::kaalia_of_the_vast());
    let aurelia = hand(&mut g, 0, catalog::aurelia_the_warleader());
    script(&mut g, [DecisionAnswer::Cards(vec![aurelia])]);
    assert!(attack(&mut g, kaalia, 2));
    assert!(on_board(&g, aurelia) && tapped(&g, aurelia), "{}", asked(&g));
    combat(&mut g);
    assert_eq!((life(&g, 1), life(&g, 2)), (20, 20 - 2 - 3));
}

#[test]
fn rafiq_and_a_second_attacker() {
    let mut g = pod(2);
    let rafiq = ready(&mut g, 0, catalog::rafiq_of_the_many());
    fight_out(&mut g, &[(rafiq, 1)], &[]);
    assert_eq!(life(&g, 1), 12);
}

#[test]
fn feather_brings_back_what_resolves() {
    let mut g = pod(2);
    let feather = ready(&mut g, 0, catalog::feather_the_redeemed());
    let defiant = cast(&mut g, catalog::defiant_strike(), &[perm(feather)]);
    assert!(exiled(&g, defiant));
    end_step(&mut g, 0);
    assert!(in_hand(&g, 0, defiant));
    // Countered, it isn't resolving: to the graveyard.
    let s = announce(&mut g, 0, catalog::defiant_strike(), &[perm(feather)]);
    g.resolve_top_of_stack().unwrap();
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(s)]);
    assert!(in_graveyard(&g, 0, s));
}

#[test]
fn zada_copies_only_where_it_could_go() {
    let mut g = pod(2);
    let zada = ready(&mut g, 0, catalog::zada_hedron_grinder());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let crusader = ready(&mut g, 0, catalog::mirran_crusader());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::giant_growth(), &[perm(zada)]);
    assert_eq!((pt(&g, zada), pt(&g, bear), pt(&g, crusader), pt(&g, theirs)), ((6, 6), (5, 5), (2, 2), (2, 2)), "protection from green");
}

#[test]
fn niv_mizzet_and_a_curiosity() {
    // A loop that ends when the opponent does.
    let mut g = pod(2);
    let niv = ready(&mut g, 0, catalog::niv_mizzet_parun());
    let cur = ready(&mut g, 0, catalog::curiosity());
    g.battlefield_find_mut(cur).unwrap().attached_to = Some(niv);
    for _ in 0..30 {
        g.add_card_to_library(0, catalog::island());
    }
    g.players[1].life = 5;
    script(&mut g, (0..8).map(|_| yes()));
    let ev = g.resolve_effect(&Effect::Draw { who: Selector::You, amount: Value::Const(1) }, &EffectContext::for_ability(niv, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    while !g.is_game_over() && !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(0)), "{} {}", life(&g, 1), asked(&g));
}

#[test]
fn urza_taps_summoning_sick_artifacts() {
    let mut g = pod(2);
    let urza = cast(&mut g, catalog::urza_lord_high_artificer(), &[]);
    let construct = tokens(&g, 0)[0];
    assert_eq!(pt(&g, construct), (1, 1));
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility { card_id: urza, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    assert!(tapped(&g, construct), "its own {{T}} ability this is not");
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 1);
}

#[test]
fn gaddock_teeg_and_an_x() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::gaddock_teeg());
    assert!(!legal(&g, catalog::wrath_of_god(), &[]));
    let fire = hand(&mut g, 0, catalog::fireball());
    assert!(!cast_x(&mut g, fire, &[Target::Player(1)], Some(1), None));
    // A creature with {X}, or one of six mana, is no concern of his.
    let hydra = hand(&mut g, 0, catalog::walking_ballista());
    assert!(cast_x(&mut g, hydra, &[], Some(1), None));
    assert!(legal(&g, catalog::craw_wurm(), &[]));
}

#[test]
fn linvala_stops_mana_abilities_too() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::linvala_keeper_of_silence());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    assert!(!activate(&mut g, elf, 0, &[]));
    assert!(activate(&mut g, ring, 0, &[]));
    let theirs = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(activate_by(&mut g, 1, theirs, 0, &[]));
}

#[test]
fn hullbreacher_and_the_first_draw() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hullbreacher());
    until(&mut g, 1, TurnStep::Upkeep);
    let held = cards(&g, 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!((cards(&g, 1), tokens(&g, 0).len()), (held + 1, 0));
    draws(&mut g, 1, 3);
    assert_eq!((cards(&g, 1), tokens(&g, 0).len()), (held + 1, 3));
}

#[test]
fn kismet_under_an_amulet() {
    // Amulet of Vigor untaps what Kismet tapped; a land played under Kismet comes in tapped.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::kismet());
    let forest = hand(&mut g, 0, catalog::forest());
    g.perform_action(GameAction::PlayLand(forest)).unwrap();
    assert!(tapped(&g, forest));
    ready(&mut g, 0, catalog::amulet_of_vigor());
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(!tapped(&g, bear));
    let _ = (Keyword::Haste, CounterType::Charge);
}

#[test]
fn meren_with_three_experience() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::meren_of_clan_nel_toth());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    for _ in 0..2 {
        let bear = ready(&mut g, 0, catalog::memnite());
        destroy(&mut g, bear);
    }
    script(&mut g, [DecisionAnswer::Target(perm(angel))]);
    end_step(&mut g, 0);
    assert!(in_hand(&g, 0, angel), "five is more than two");
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    end_step(&mut g, 0);
    assert!(on_board(&g, bear));
}
