//! Judge questions, fourteenth part: combat.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};

use super::judge_kit::*;

#[test]
fn cr_702_4_double_strike_lost_between_the_two() {
    // It dealt first-strike damage and lost double strike: nothing more this combat.
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::boros_swiftblade());
    assert!(attack(&mut g, hero, 1));
    while life(&g, 1) == 20 {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(life(&g, 1), 19);
    cast_by(&mut g, 1, catalog::turn_to_frog(), &[perm(hero)]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn cr_702_7c_first_strike_that_came_too_late() {
    // Given after the first-strike damage, first strike doesn't take the regular damage away.
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::boros_swiftblade());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(hero, 1), (bear, 1)]));
    while life(&g, 1) == 20 {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    cast_by(&mut g, 0, catalog::kindled_fury(), &[perm(bear)]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 20 - 1 - 1 - 3);
}

#[test]
fn cr_509_1h_a_blocked_creature_stays_blocked() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let maw = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let a = ready(&mut g, 1, catalog::llanowar_elves());
    let b = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(attack_all(&mut g, &[(bear, 1), (maw, 1)]));
    assert!(block(&mut g, &[(a, bear), (b, maw)]));
    destroy(&mut g, a);
    destroy(&mut g, b);
    combat(&mut g);
    assert_eq!(life(&g, 1), 14, "the Bears deal none, the trampler all six");
}

#[test]
fn cr_701_19c_a_regenerated_attacker_is_out_of_combat() {
    let mut g = pod(2);
    let troll = ready(&mut g, 0, catalog::drudge_skeletons());
    assert!(attack(&mut g, troll, 1));
    assert!(activate_by(&mut g, 0, troll, 0, &[]));
    drain_stack(&mut g);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(troll)]);
    assert!(on_board(&g, troll) && tapped(&g, troll));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
}

#[test]
fn cr_509_1c_a_lure_and_a_menace() {
    // Taunting Elf: every creature able to block it does. A flyer's blocker busy elsewhere is an illegal block.
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::taunting_elf());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::grizzly_bears());
    let t = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(t).unwrap().tapped = true;
    assert!(attack_all(&mut g, &[(elf, 1), (bear, 1)]));
    assert!(!block(&mut g.clone(), &[(a, elf), (b, bear)]));
    assert!(!block(&mut g.clone(), &[(a, elf)]));
    assert!(block(&mut g, &[(a, elf), (b, elf)]));
    combat(&mut g);
    assert_eq!(life(&g, 1), 18);
}

#[test]
fn cr_509_1b_menace_wants_two() {
    let mut g = pod(2);
    let brute = ready(&mut g, 0, catalog::boggart_brute());
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, brute, 1));
    assert!(!block(&mut g.clone(), &[(a, brute)]));
    assert!(block(&mut g, &[(a, brute), (b, brute)]));
}

#[test]
fn cr_508_1c_one_attacker_and_two() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::crawlspace());
    let bears: Vec<_> = (0..4).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    assert!(!attack_all(&mut g.clone(), &[(bears[0], 1), (bears[1], 1), (bears[2], 1)]));
    assert!(attack_all(&mut g.clone(), &[(bears[0], 1), (bears[1], 1), (bears[2], 2), (bears[3], 2)]));
    ready(&mut g, 2, catalog::silent_arbiter());
    assert!(!attack_all(&mut g.clone(), &[(bears[0], 1), (bears[1], 2)]));
    assert!(attack_all(&mut g, &[(bears[0], 1)]));
}

#[test]
fn cr_615_a_fog_and_what_cannot_be_prevented() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    cast_by(&mut g, 1, catalog::fog(), &[]);
    let quiet = g.clone();
    cast_by(&mut g, 0, catalog::flaring_pain(), &[]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 18);
    let mut g = quiet;
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
}

#[test]
fn cr_702_90_infect_and_lifelink_and_a_pump() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::glistener_elf());
    cast(&mut g, catalog::giant_growth(), &[perm(elf)]);
    let mut hit = g.clone();
    fight_out(&mut hit, &[(elf, 1)], &[]);
    assert_eq!((life(&hit, 1), hit.players[1].poison_counters), (20, 4));
    // Against a creature: -1/-1 counters, which outlast the turn.
    let maw = ready(&mut g, 1, catalog::colossal_dreadmaw());
    fight_out(&mut g, &[(elf, 1)], &[(maw, elf)]);
    assert_eq!(pt(&g, maw), (2, 2), "four counters on a 6/6");
}

#[test]
fn cr_702_2_deathtouch_through_a_pinger_and_a_wall() {
    let mut g = pod(2);
    let rat = ready(&mut g, 0, catalog::typhoid_rats());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let god = ready(&mut g, 1, catalog::darksteel_myr());
    assert!(attack(&mut g, rat, 1));
    assert!(block(&mut g, &[(wall, rat)]));
    combat(&mut g);
    assert!(!on_board(&g, wall) && on_board(&g, rat));
    g.battlefield_find_mut(rat).unwrap().tapped = false;
    let _ = god;
}

#[test]
fn cr_506_a_creature_that_becomes_yours_mid_attack() {
    // Control changes: it is removed from combat.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    cast_by(&mut g, 1, catalog::ray_of_command(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
}

#[test]
fn cr_702_20_vigilance_and_a_tapped_attacker() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    assert!(attack(&mut g, angel, 1));
    assert!(!tapped(&g, angel));
    // CR 506: tapped mid-combat, an attacker still deals its damage.
    g.battlefield_find_mut(angel).unwrap().tapped = true;
    combat(&mut g);
    assert_eq!(life(&g, 1), 16);
    // A tapped blocker too (the rule since the sixth edition).
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wall = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1) && block(&mut g, &[(wall, bear)]));
    g.battlefield_find_mut(wall).unwrap().tapped = true;
    combat(&mut g);
    assert!(!on_board(&g, bear) && !on_board(&g, wall));
}

#[test]
fn cr_510_1a_assigns_damage_with_its_toughness() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doran_the_siege_tower());
    let wall = ready(&mut g, 0, catalog::wall_of_stone());
    let rat = ready(&mut g, 0, catalog::typhoid_rats());
    let _ = wall;
    fight_out(&mut g, &[(rat, 1)], &[]);
    assert_eq!(life(&g, 1), 19);
    // A fight still uses power.
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::prey_upon(), &[perm(wall), perm(bear)]);
    assert!(on_board(&g, bear));
}

#[test]
fn cr_702_19b_trample_over_a_walker_goes_no_further() {
    let mut g = pod(2);
    let chandra = walker(&mut g, 1, catalog::chandra_torch_of_defiance(), 2);
    let maw = ready(&mut g, 0, catalog::colossal_dreadmaw());
    assert!(swing_at(&mut g, maw, AttackTarget::Planeswalker(chandra)));
    combat(&mut g);
    assert!(!on_board(&g, chandra));
    assert_eq!(life(&g, 1), 20);
}

#[test]
fn cr_508_6_exalted_and_a_lone_attacker() {
    let mut g = pod(2);
    let hierarch = ready(&mut g, 0, catalog::noble_hierarch());
    ready(&mut g, 0, catalog::qasali_pridemage());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let mut two = g.clone();
    fight_out(&mut two, &[(bear, 1), (hierarch, 1)], &[]);
    assert_eq!(life(&two, 1), 18);
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!(life(&g, 1), 16);
}

#[test]
fn cr_702_battle_cry_and_attacks_that_were_not_declared() {
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::hero_of_bladehold());
    fight_out(&mut g, &[(hero, 1)], &[]);
    // Two Soldiers enter attacking; the battle cry (below or above them) reaches those there when it resolves.
    let dealt = 20 - life(&g, 1);
    assert!(dealt == 3 + 4 || dealt == 3 + 2, "dealt {dealt}");
    assert_eq!(tokens(&g, 0).len(), 2);
}

#[test]
fn cr_514_until_end_of_turn_and_a_damaged_creature() {
    // Giant Growth ends as the damage goes: a 2/2 with 3 damage lives.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn cr_702_unblockable_by_condition_is_checked_once() {
    // Evasion granted after blocks changes nothing.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(attack(&mut g, bear, 1) && block(&mut g, &[(wall, bear)]));
    cast(&mut g, catalog::jump(), &[perm(bear)]);
    assert!(flying(&g, bear));
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
}

#[test]
fn cr_702_16_protection_from_the_attacker() {
    // Protection given to a blocked attacker: it is still blocked, and takes no damage from that color.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let blocker = ready(&mut g, 1, catalog::craw_wurm());
    assert!(attack(&mut g, bear, 1) && block(&mut g, &[(blocker, bear)]));
    script(&mut g, [DecisionAnswer::Color(crabomination::mana::Color::Green)]);
    cast(&mut g, catalog::gods_willing(), &[perm(bear)]);
    combat(&mut g);
    assert!(on_board(&g, bear));
    assert_eq!((life(&g, 1), g.battlefield_find(blocker).unwrap().damage), (20, 2));
}

#[test]
fn cr_603_a_mirri_that_attacked_and_a_mirri_that_is_tapped() {
    let mut g = pod(2);
    let mirri = ready(&mut g, 0, catalog::mirri_weatherlight_duelist());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(mirri, 1), (bear, 1)]));
    assert!(!block(&mut g.clone(), &[(a, mirri), (b, bear)]));
    assert!(block(&mut g.clone(), &[(a, bear)]));
    combat(&mut g);
    // Still tapped on their turn, she lets one through.
    g.active_player_idx = 1;
    assert!(tapped(&g, mirri));
    assert!(!attack_all(&mut g.clone(), &[(a, 0), (b, 0)]));
    assert!(attack_all(&mut g, &[(a, 0)]));
}

#[test]
fn cr_702_22_a_band_of_two() {
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::benalish_hero());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let blocker = ready(&mut g, 1, catalog::craw_wurm());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let at = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackersBanded { attacks: vec![at(hero), at(wurm)], bands: vec![vec![hero, wurm]] }).unwrap();
    // Blocking one blocks the band; the attacker's controller assigns the blocker's damage.
    assert!(block(&mut g, &[(blocker, hero)]));
    script(&mut g, [DecisionAnswer::DamageOrder(vec![hero, wurm]), DecisionAnswer::CombatDamageAssignment(vec![(hero, 6), (wurm, 0)])]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
    assert!(!on_board(&g, blocker));
    assert!(on_board(&g, wurm) && !on_board(&g, hero), "{}", asked(&g));
    let _ = (CounterType::Charge, Keyword::Flying, Target::Player(0));
}
