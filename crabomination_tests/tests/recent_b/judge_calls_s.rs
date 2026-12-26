//! Judge questions, nineteenth part: extra combats, mana by the handful, and the loops people sit down with.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn tap(g: &mut GameState, id: CardId, index: usize) -> bool {
    g.priority.player_with_priority = g.battlefield_find(id).unwrap().controller;
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None }).is_ok()
}

fn empty(g: &mut GameState) {
    g.players[0].mana_pool.empty();
}

fn pool(g: &GameState) -> u32 {
    g.players[0].mana_pool.total()
}

/// Passes until the next declare-attackers step of the same turn.
fn next_combat(g: &mut GameState) -> bool {
    while matches!(g.step, TurnStep::BeginCombat | TurnStep::DeclareAttackers) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    for _ in 0..60 {
        g.perform_action(GameAction::PassPriority).unwrap();
        if g.step == TurnStep::DeclareAttackers || g.step == TurnStep::BeginCombat {
            until(g, 0, TurnStep::DeclareAttackers);
            return true;
        }
        if g.step == TurnStep::End {
            return false;
        }
    }
    false
}

#[test]
fn cr_505_a_moraug_and_two_lands() {
    let mut g = pod(2);
    let moraug = ready(&mut g, 0, catalog::moraug_fury_of_akoum());
    enters(&mut g, 0, catalog::forest());
    enters(&mut g, 0, catalog::forest());
    let mut hits = 0;
    let mut dealt = 0;
    g.players[1].life = 100;
    until(&mut g, 0, TurnStep::DeclareAttackers);
    loop {
        // The added combats come right after the main phase, before the ordinary one, and only they untap.
        if tapped(&g, moraug) {
            break;
        }
        assert!(attack(&mut g, moraug, 1));
        hits += 1;
        dealt += 6 + hits;
        while g.step != TurnStep::EndCombat {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(life(&g, 1), 100 - dealt);
        if !next_combat(&mut g) {
            break;
        }
    }
    assert_eq!(hits, 2, "one a land");
}

#[test]
fn cr_508_a_razer_never_hits_the_same_player_twice() {
    let mut g = pod(3);
    let razer = ready(&mut g, 0, catalog::port_razer());
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, razer, 1));
    assert!(next_combat(&mut g));
    assert!(!tapped(&g, razer));
    assert!(!attack(&mut g.clone(), razer, 1));
    assert!(attack(&mut g, razer, 2));
    assert!(next_combat(&mut g));
    assert!(!attack(&mut g.clone(), razer, 2));
}

#[test]
fn cr_508_4_a_boar_brings_a_friend_and_takes_it_home() {
    let mut g = pod(2);
    let boar = ready(&mut g, 0, catalog::ilharg_the_raze_boar());
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    assert!(attack(&mut g, boar, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 8, "{}", asked(&g));
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, wurm));
}

#[test]
fn cr_603_3_a_winota_human_joins_the_attack() {
    let mut g = pod(2);
    let winota = ready(&mut g, 0, catalog::winota_joiner_of_forces());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let thalia = on_top(&mut g, 0, catalog::champion_of_the_parish());
    script(&mut g, [DecisionAnswer::Cards(vec![thalia])]);
    // Winota is a Human: only the Bears trigger her.
    assert!(attack_all(&mut g, &[(winota, 1), (bear, 1)]));
    assert!(on_board(&g, thalia) && tapped(&g, thalia), "{}", asked(&g));
    cast(&mut g, catalog::murder(), &[perm(thalia)]);
    assert!(on_board(&g, thalia), "indestructible");
}

#[test]
fn cr_702_2_frostfang_only_while_they_attack() {
    let mut g = pod(2);
    let frost = ready(&mut g, 0, catalog::ohran_frostfang());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let held = cards(&g, 0);
    fight_out(&mut g, &[(elf, 1), (frost, 1)], &[(wurm, elf)]);
    assert!(!on_board(&g, wurm));
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn cr_608_2h_an_altar_reads_the_power_it_had() {
    let mut g = pod(2);
    let altar = ready(&mut g, 0, catalog::altar_of_dementia());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    let deck = g.players[1].library.len();
    assert!(activate(&mut g, altar, 0, &[Target::Player(1)]));
    assert_eq!(g.players[1].library.len(), deck - 5);
}

#[test]
fn cr_106_mana_doubled_twice() {
    // Two Mana Reflections: four. Nyxbloom beside one: six.
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    ready(&mut g, 0, catalog::mana_reflection());
    let one = g.clone();
    ready(&mut g, 0, catalog::mana_reflection());
    assert!(tap(&mut g, forest, 0));
    assert_eq!(pool(&g), 4);
    let mut g = one;
    ready(&mut g, 0, catalog::nyxbloom_ancient());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    assert!(tap(&mut g, forest, 0));
    assert_eq!(pool(&g), 6);
    assert!(tap(&mut g, ring, 0));
    assert_eq!(pool(&g), 18, "any permanent tapped for mana");
}

#[test]
fn cr_605_4a_a_caged_sun_shines_once_a_land() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    enters(&mut g, 0, catalog::caged_sun());
    let cradle = ready(&mut g, 0, catalog::gaeas_cradle());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    empty(&mut g);
    assert!(tap(&mut g, cradle, 0));
    assert_eq!(pool(&g), 4, "an additional one, whatever the land made");
    let bear = g.battlefield.iter().find(|c| c.definition.name == "Grizzly Bears").unwrap().id;
    assert_eq!(pt(&g, bear), (3, 3));
}

#[test]
fn cr_107_4f_devotion_for_a_shrine() {
    let mut g = pod(2);
    let nyx = ready(&mut g, 0, catalog::nykthos_shrine_to_nyx());
    ready(&mut g, 0, catalog::boros_reckoner());
    ready(&mut g, 0, catalog::ball_lightning());
    empty(&mut g);
    g.players[0].mana_pool.add_colorless(2);
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    assert!(tap(&mut g, nyx, 1));
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 6, "a hybrid symbol is red as well as white");
}

#[test]
fn cr_106_4_mana_that_stays() {
    let mut g = pod(2);
    let omnath = ready(&mut g, 0, catalog::omnath_locus_of_mana());
    empty(&mut g);
    g.players[0].mana_pool.add(Color::Green, 3);
    g.players[0].mana_pool.add(Color::Red, 3);
    assert_eq!(pt(&g, omnath), (4, 4));
    until(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((g.players[0].mana_pool.amount(Color::Green), g.players[0].mana_pool.amount(Color::Red)), (3, 0));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, omnath), (4, 4), "from turn to turn");
    // Kruphix: what would be lost is colorless.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kruphix_god_of_horizons());
    empty(&mut g);
    g.players[0].mana_pool.add(Color::Red, 3);
    until(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((pool(&g), g.players[0].mana_pool.amount(Color::Red)), (3, 0));
}

#[test]
fn cr_106_4_a_yurlok_burns_what_is_lost() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::yurlok_of_scorch_thrash());
    empty(&mut g);
    g.players[1].mana_pool.empty();
    g.players[1].mana_pool.add(Color::Red, 4);
    until(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 16));
}

#[test]
fn cr_701_doubling_a_cube() {
    let mut g = pod(2);
    let cube = ready(&mut g, 0, catalog::doubling_cube());
    empty(&mut g);
    g.players[0].mana_pool.add(Color::Green, 4);
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::Red, 1);
    script(&mut g, []);
    assert!(tap(&mut g, cube, 0));
    assert_eq!(pool(&g), 10, "eight less three, twice");
}

#[test]
fn cr_602_a_monolith_with_a_power_artifact() {
    // {3} to untap becomes {1}: a profit of two each time round.
    let mut g = pod(2);
    let mono = ready(&mut g, 0, catalog::basalt_monolith());
    let aura = ready(&mut g, 0, catalog::power_artifact());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(mono);
    empty(&mut g);
    for n in 1..5 {
        assert!(tap(&mut g, mono, 0));
        assert!(tap(&mut g, mono, 1));
        drain_stack(&mut g);
        assert_eq!(pool(&g), 2 * n);
    }
}

#[test]
fn cr_602_freed_from_a_bloom_tender() {
    let mut g = pod(2);
    let tender = ready(&mut g, 0, catalog::bloom_tender());
    let freed = ready(&mut g, 0, catalog::freed_from_the_real());
    g.battlefield_find_mut(freed).unwrap().attached_to = Some(tender);
    empty(&mut g);
    for n in 1..4 {
        assert!(tap(&mut g, tender, 0));
        assert!(tap(&mut g, freed, 1));
        drain_stack(&mut g);
        assert_eq!(g.players[0].mana_pool.amount(Color::Green), n);
    }
    assert_eq!(pool(&g), 3);
}

#[test]
fn cr_702_95_a_drake_and_a_navigator() {
    // Peregrine Drake blinked by its partner untaps five lands each time.
    let mut g = pod(2);
    let nav = ready(&mut g, 0, catalog::deadeye_navigator());
    let lands: Vec<_> = (0..5).map(|_| ready(&mut g, 0, catalog::island())).collect();
    script(&mut g, [yes(), yes()]);
    let drake = cast(&mut g, catalog::peregrine_drake(), &[]);
    let paired = g.battlefield_find(drake).unwrap().soulbond_partner;
    assert_eq!(paired, Some(nav), "{}", asked(&g));
    empty(&mut g);
    for &l in &lands {
        g.battlefield_find_mut(l).unwrap().tapped = false;
        assert!(tap(&mut g, l, 0));
    }
    assert_eq!(pool(&g), 5);
    let n = g.battlefield_find(drake).unwrap().definition.activated_abilities.len();
    assert!(tap(&mut g, drake, n));
    drain_stack(&mut g);
    assert!(lands.iter().all(|&l| !tapped(&g, l)));
    assert_eq!(pool(&g), 3);
}

#[test]
fn cr_603_an_alarm_untaps_everyones() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::intruder_alarm());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    for id in [mine, theirs] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tapped(&g, theirs), "it doesn't untap in the untap step");
    enters(&mut g, 0, catalog::memnite());
    assert!(!tapped(&g, theirs) && !tapped(&g, mine));
}

#[test]
fn cr_603_dockside_counts_opponents_only() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 1, catalog::sol_ring());
    ready(&mut g, 1, catalog::soul_warden());
    ready(&mut g, 2, catalog::propaganda());
    ready(&mut g, 2, catalog::enchanted_evening());
    // Under Enchanted Evening every permanent of theirs is an enchantment.
    cast(&mut g, catalog::dockside_extortionist(), &[]);
    assert_eq!(tokens(&g, 0).len(), 4);
}

#[test]
fn cr_509_1b_a_champion_nobody_blocks() {
    let mut g = pod(2);
    let champ = ready(&mut g, 0, catalog::champion_of_lambholt());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::memnite());
    let elf = enters(&mut g, 0, catalog::llanowar_elves());
    g.clear_sickness(elf);
    assert_eq!(pt(&g, champ), (3, 3));
    assert!(attack(&mut g, elf, 1));
    assert!(!block(&mut g.clone(), &[(bear, elf)]));
    // Equal power may block.
    plus(&mut g, bear, 1);
    assert!(block(&mut g, &[(bear, elf)]));
}

#[test]
fn cr_603_4_exalted_in_the_first_combat_only() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::finest_hour());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, bear, 1));
    assert!(next_combat(&mut g));
    assert!(!tapped(&g, bear));
    assert!(attack(&mut g, bear, 1));
    assert!(!next_combat(&mut g));
    assert_eq!(life(&g, 1), 20 - 3 - 4);
}

#[test]
fn cr_702_41_a_seized_day_and_its_mains() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.step = TurnStep::PostCombatMain;
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    cast(&mut g, catalog::seize_the_day(), &[perm(bear)]);
    assert!(!tapped(&g, bear));
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, bear, 1));
    until(&mut g, 0, TurnStep::PostCombatMain);
    // The additional main phase: a sorcery may be cast.
    cast(&mut g, catalog::divination(), &[]);
    let _ = CounterType::Charge;
    assert_eq!(life(&g, 1), 18);
}
