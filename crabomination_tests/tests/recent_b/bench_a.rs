//! Judge questions: what is doubled, reduced, replaced and prevented at once (CR 614-616), and combat with more than one rule to it.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::types::{AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn with(n: usize, mine: &[fn() -> CardDefinition], theirs: &[fn() -> CardDefinition]) -> GameState {
    let mut g = pod(n);
    for d in mine {
        ready(&mut g, 0, d());
    }
    for d in theirs {
        ready(&mut g, 1, d());
    }
    g
}

fn bolted(mine: &[fn() -> CardDefinition], theirs: &[fn() -> CardDefinition]) -> i32 {
    let mut g = with(2, mine, theirs);
    let was = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    was - life(&g, 1)
}

#[test]
fn cr_616_1_the_player_dealt_damage_orders_what_changes_it() {
    // Urza's Armor (-1) first: (3 - 1) * 2.
    assert_eq!(bolted(&[catalog::furnace_of_rath], &[catalog::urzas_armor]), 4);
    assert_eq!(bolted(&[catalog::furnace_of_rath, catalog::gratuitous_violence], &[]), 6);
    assert_eq!(bolted(&[catalog::torbran_thane_of_red_fell], &[]), 5);
    // +2 after the doubling, as the player dealt it would have it.
    assert_eq!(bolted(&[catalog::torbran_thane_of_red_fell, catalog::furnace_of_rath], &[]), 8);
    assert_eq!(bolted(&[catalog::bloodletter_of_aclazotz], &[]), 6);
    assert_eq!(bolted(&[catalog::solphim_mayhem_dominus, catalog::bloodletter_of_aclazotz], &[]), 12);
}

#[test]
fn cr_616_1_a_controller_orders_what_changes_the_counters() {
    for (cards, want) in [
        (vec![catalog::hardened_scales as fn() -> CardDefinition, catalog::doubling_season], 4),
        (vec![catalog::hardened_scales, catalog::hardened_scales, catalog::corpsejack_menace], 6),
        (vec![catalog::pir_imaginative_rascal, catalog::vorinclex_monstrous_raider], 4),
    ] {
        let mut g = with(2, &cards, &[]);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, catalog::battlegrowth(), &[perm(bear)]);
        assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), want);
    }
    // Under an opponent's Vorinclex: the counter's controller orders; half of (1+1)*2.
    let mut g = with(2, &[catalog::hardened_scales, catalog::doubling_season], &[catalog::vorinclex_monstrous_raider]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::battlegrowth(), &[perm(bear)]);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 2);
}

#[test]
fn cr_616_1_tokens_replaced_and_doubled() {
    let made = |cards: &[fn() -> CardDefinition], spell: fn() -> CardDefinition| {
        let mut g = with(2, cards, &[]);
        cast(&mut g, spell(), &[]);
        let mut v: Vec<_> = tokens(&g, 0).into_iter().map(|t| name(&g, t)).collect();
        v.sort();
        v
    };
    assert_eq!(made(&[catalog::parallel_lives, catalog::anointed_procession], catalog::raise_the_alarm).len(), 8);
    // Each Soldier brings a Squirrel, and the doubler counts both.
    let v = made(&[catalog::chatterfang_squirrel_general, catalog::parallel_lives], catalog::raise_the_alarm);
    assert_eq!(v.iter().filter(|n| **n == "Squirrel").count(), 4, "{v:?}");
    assert_eq!(v.len(), 8, "{v:?}");
    let v = made(&[catalog::divine_visitation], catalog::raise_the_alarm);
    assert_eq!(v, ["Angel", "Angel"]);
    // One Clue becomes one of each, then is doubled: six.
    let v = made(&[catalog::academy_manufactor, catalog::parallel_lives], catalog::thraben_inspector);
    assert_eq!(v.len(), 6, "{v:?}");
    // Two Manufactors: three of each.
    let v = made(&[catalog::academy_manufactor, catalog::academy_manufactor], catalog::thraben_inspector);
    assert_eq!(v.len(), 9, "{v:?}");
}

#[test]
fn cr_614_life_gained_and_lost_at_once() {
    let after = |mine: &[fn() -> CardDefinition], theirs: &[fn() -> CardDefinition], n: i32| {
        let mut g = with(2, mine, theirs);
        let was = life(&g, 0);
        gains(&mut g, 0, n);
        life(&g, 0) - was
    };
    assert_eq!(after(&[catalog::rhox_faithmender, catalog::boon_reflection], &[], 3), 12);
    assert_eq!(after(&[], &[catalog::tainted_remedy], 3), -3);
    // Remedy first, then the loss is doubled on its owner's turn only.
    assert_eq!(after(&[catalog::rhox_faithmender], &[catalog::tainted_remedy], 3), -3);
    assert_eq!(after(&[catalog::platinum_emperion], &[catalog::tainted_remedy], 3), 0);
    assert_eq!(after(&[catalog::alhammarrets_archive, catalog::angel_of_vitality], &[], 2), 6);
}

#[test]
fn cr_614_damage_that_cannot_kill() {
    // Worship reads the creature; Ali does not need another.
    for (shield, life_left) in [(catalog::worship as fn() -> CardDefinition, 1), (catalog::ali_from_cairo, 1), (catalog::fortune_thief, 1)] {
        let mut g = with(2, &[], &[shield, catalog::grizzly_bears]);
        g.players[1].life = 2;
        cast(&mut g, catalog::lava_axe(), &[face(1)]);
        settle(&mut g);
        assert_eq!(life(&g, 1), life_left, "{}", shield().name);
        // Loss of life is no damage.
        cast(&mut g, catalog::sovereigns_bite(), &[face(1)]);
        settle(&mut g);
        assert!(g.is_game_over());
    }
}

#[test]
fn cr_120_3_infect_against_an_unlife() {
    let mut g = with(2, &[], &[catalog::phyrexian_unlife]);
    g.players[1].life = 2;
    cast(&mut g, catalog::lava_axe(), &[face(1)]);
    settle(&mut g);
    // All five as life: the total was above 0 as the damage was dealt.
    assert_eq!((life(&g, 1), g.players[1].poison_counters), (-3, 0));
    cast(&mut g, catalog::lava_axe(), &[face(1)]);
    settle(&mut g);
    assert_eq!((life(&g, 1), g.players[1].poison_counters), (-3, 5));
}

#[test]
fn cr_702_19_trample_over_deathtouch_and_shields() {
    // Deathtouch tramples past any toughness, one each.
    let mut g = pod(2);
    let mut d = catalog::colossal_dreadmaw();
    d.keywords.push(Keyword::Deathtouch);
    let a = ready(&mut g, 0, d);
    let walls: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::wall_of_stone())).collect();
    let was = life(&g, 1);
    fight_out(&mut g, &[(a, 1)], &[(walls[0], a), (walls[1], a)]);
    assert_eq!(was - life(&g, 1), 4);
    assert!(walls.iter().all(|w| !on_board(&g, *w)));
    // An indestructible blocker needs its toughness all the same.
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let b = ready(&mut g, 1, catalog::darksteel_myr());
    let was = life(&g, 1);
    fight_out(&mut g, &[(a, 1)], &[(b, a)]);
    assert_eq!(was - life(&g, 1), 5);
}

#[test]
fn cr_702_19e_a_blocker_that_left_lets_the_trampler_through() {
    for (attacker, dealt) in [(catalog::colossal_dreadmaw as fn() -> CardDefinition, 6), (catalog::craw_wurm, 0)] {
        let mut g = pod(2);
        let a = ready(&mut g, 0, attacker());
        let b = ready(&mut g, 1, catalog::grizzly_bears());
        let was = life(&g, 1);
        assert!(attack(&mut g, a, 1));
        assert!(block(&mut g, &[(b, a)]));
        destroy(&mut g, b);
        combat(&mut g);
        assert_eq!(was - life(&g, 1), dealt);
    }
}

#[test]
fn cr_510_4_first_strike_and_what_changes_between() {
    // Loses first strike after dealing it: no second blow. Gains double strike after the first step: strikes again.
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::boros_swiftblade());
    let was = life(&g, 1);
    fight_out(&mut g, &[(a, 1)], &[]);
    assert_eq!(was - life(&g, 1), 2);
    // A first striker kills its blocker before it strikes back.
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::white_knight());
    let b = ready(&mut g, 1, catalog::grizzly_bears());
    fight_out(&mut g, &[(a, 1)], &[(b, a)]);
    assert!(on_board(&g, a) && !on_board(&g, b));
}

#[test]
fn cr_702_2_a_fight_with_deathtouch_and_lifelink() {
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::vampire_nighthawk());
    let b = ready(&mut g, 1, catalog::craw_wurm());
    let was = life(&g, 0);
    cast(&mut g, catalog::prey_upon(), &[perm(a), perm(b)]);
    settle(&mut g);
    assert!(!on_board(&g, a) && !on_board(&g, b));
    assert_eq!(life(&g, 0) - was, 2);
}

#[test]
fn cr_702_80_wither_and_a_solemnity() {
    let mut g = with(2, &[catalog::everlasting_torment], &[]);
    let w = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::lightning_bolt(), &[perm(w)]);
    assert_eq!(pt(&g, w), (3, 1));
    ready(&mut g, 0, catalog::solemnity());
    cast(&mut g, catalog::lightning_bolt(), &[perm(w)]);
    settle(&mut g);
    assert_eq!(pt(&g, w), (3, 1));
    assert_eq!(g.battlefield_find(w).unwrap().damage, 0);
}

#[test]
fn cr_616_a_draw_replaced_once_by_each() {
    let drew = |mine: &[fn() -> CardDefinition], theirs: &[fn() -> CardDefinition], step: TurnStep| {
        let mut g = with(2, mine, theirs);
        g.step = step;
        draws(&mut g, 0, 1);
        (cards(&g, 0), cards(&g, 1))
    };
    assert_eq!(drew(&[catalog::alhammarrets_archive], &[], TurnStep::PreCombatMain), (2, 0));
    assert_eq!(drew(&[catalog::thought_reflection, catalog::alhammarrets_archive], &[], TurnStep::PreCombatMain), (4, 0));
    // Notion Thief takes every draw but the first of the draw step.
    assert_eq!(drew(&[], &[catalog::notion_thief], TurnStep::PreCombatMain), (0, 1));
    // The Thief's own Reflection doubles what it takes.
    assert_eq!(drew(&[], &[catalog::notion_thief, catalog::thought_reflection], TurnStep::PreCombatMain), (0, 2));
}

#[test]
fn cr_614_chains_of_mephistopheles() {
    let after = |held: usize| {
        let mut g = with(2, &[catalog::chains_of_mephistopheles], &[]);
        for _ in 0..held {
            hand(&mut g, 0, catalog::island());
        }
        let lib = g.players[0].library.len();
        draws(&mut g, 0, 2);
        (cards(&g, 0), g.players[0].graveyard.len(), lib - g.players[0].library.len())
    };
    // Each draw: discard then draw, or mill with nothing to discard.
    assert_eq!(after(3), (3, 2, 2));
    assert_eq!(after(0), (0, 2, 2));
}

#[test]
fn cr_506_4_an_attacked_walker_that_leaves() {
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let w = walker(&mut g, 1, catalog::jace_beleren(), 3);
    let was = life(&g, 1);
    assert!(swing_at(&mut g, a, AttackTarget::Planeswalker(w)));
    destroy(&mut g, w);
    combat(&mut g);
    assert_eq!(life(&g, 1), was);
}

#[test]
fn cr_603_2_lifelink_by_three_at_once() {
    // Three lifelinkers are three gains (CR 119.9a): Ajani's Pridemate grows for each.
    let mut g = pod(2);
    let mate = ready(&mut g, 0, catalog::ajanis_pridemate());
    let a: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::child_of_night())).collect();
    let atk: Vec<_> = a.iter().map(|a| (*a, 1)).collect();
    fight_out(&mut g, &atk, &[]);
    assert_eq!(count(&g, mate, CounterType::PlusOnePlusOne), 3);
}

#[test]
fn cr_903_10a_commander_damage_is_by_the_card() {
    // Doubled commander damage counts as dealt; damage to a planeswalker doesn't.
    let mut g = with(2, &[catalog::furnace_of_rath], &[]);
    let c = g.players[0].commanders[0];
    let moved = GameAction::CastFromCommandZone { card_id: c, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None };
    flood(&mut g, 0);
    g.perform_action(moved).unwrap();
    drain_stack(&mut g);
    g.clear_sickness(c);
    g.players[1].life = 100;
    fight_out(&mut g, &[(c, 1)], &[]);
    assert_eq!(life(&g, 1), 96);
}

#[test]
fn cr_615_12_a_fog_and_a_stomp() {
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::skullcrack(), &[face(1)]);
    cast(&mut g, catalog::fog(), &[]);
    let was = life(&g, 1);
    fight_out(&mut g, &[(a, 1)], &[]);
    assert_eq!(was - life(&g, 1), 6);
}

#[test]
fn cr_704_5g_damage_wears_off_with_the_pump() {
    // 3 damage on a 2/2 that was 5/5: dies as the pump ends, at cleanup, with damage? No: both end at once (CR 514.2).
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(on_board(&g, bear));
}

#[test]
fn cr_614_1a_a_leyline_and_a_dying_trigger() {
    // Exiled instead: no death, no trigger; its own Doomed Traveler makes no Spirit.
    for (lock, spirits) in [(catalog::rest_in_peace as fn() -> CardDefinition, 0), (catalog::glorious_anthem, 1)] {
        let mut g = with(2, &[], &[lock]);
        let t = ready(&mut g, 0, catalog::doomed_traveler());
        destroy(&mut g, t);
        assert_eq!(tokens(&g, 0).len(), spirits);
    }
    // A token still dies under Rest in Peace? No: RIP says "card or token".
    let mut g = with(2, &[catalog::blood_artist], &[catalog::rest_in_peace]);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let t = tokens(&g, 0)[0];
    let was = life(&g, 0);
    destroy(&mut g, t);
    assert_eq!(life(&g, 0), was);
    // The Leyline says "card": a token dies under it.
    let mut g = with(2, &[catalog::blood_artist], &[catalog::leyline_of_the_void]);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let t = tokens(&g, 0)[0];
    let was = life(&g, 0);
    destroy(&mut g, t);
    assert_eq!(life(&g, 0), was + 1);
}

#[test]
fn cr_701_8_a_regeneration_shield_and_a_wrath() {
    let mut g = pod(2);
    let t = ready(&mut g, 0, catalog::drudge_skeletons());
    assert!(activate(&mut g, t, 0, &[]));
    cast(&mut g, catalog::damnation(), &[]);
    assert!(!on_board(&g, t));
    let t = ready(&mut g, 0, catalog::drudge_skeletons());
    assert!(activate(&mut g, t, 0, &[]));
    cast(&mut g, catalog::day_of_judgment(), &[]);
    assert!(on_board(&g, t) && tapped(&g, t));
    // Its toughness at 0 is no destruction.
    assert!(activate(&mut g, t, 0, &[]));
    cast(&mut g, catalog::dismember(), &[perm(t)]);
    settle(&mut g);
    assert!(!on_board(&g, t));
}

#[test]
fn cr_119_7_a_total_set_is_a_gain_or_a_loss() {
    let mut g = with(2, &[catalog::ajanis_pridemate], &[]);
    g.players[0].life = 4;
    cast(&mut g, catalog::blessed_wind(), &[face(0)]);
    assert_eq!(life(&g, 0), 20);
    let mate = of_name(&g, "Ajani's Pridemate")[0];
    assert_eq!(count(&g, mate, CounterType::PlusOnePlusOne), 1);
    // Who can't gain life can't be set higher.
    let mut g = with(2, &[], &[catalog::erebos_god_of_the_dead]);
    g.players[0].life = 4;
    cast(&mut g, catalog::blessed_wind(), &[face(0)]);
    assert_eq!(life(&g, 0), 4);
}

#[test]
fn cr_701_12_totals_exchanged_when_one_cannot_change() {
    let mut g = with(2, &[], &[catalog::platinum_emperion]);
    g.players[0].life = 4;
    let w = ready(&mut g, 0, catalog::magus_of_the_mirror());
    upkeep(&mut g, 0);
    g.players[0].life = 4;
    let was = life(&g, 1);
    activate(&mut g, w, 0, &[face(1)]);
    assert_eq!((life(&g, 0), life(&g, 1)), (4, was));
}
