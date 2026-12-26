//! Judge questions, twenty-ninth part: gifts nobody wants, and what the whole table pays.

use crabomination::card::{CounterType, CreatureType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::judge_kit::*;

fn who(g: &crabomination::game::GameState, id: crabomination::card::CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

#[test]
fn cr_614_12_xantcha_enters_over_there() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::soul_warden());
    let xantcha = cast(&mut g, catalog::xantcha_sleeper_agent(), &[]);
    let host = who(&g, xantcha);
    assert_ne!(host, 0);
    assert_eq!(g.battlefield_find(xantcha).unwrap().owner, 0);
    // Anyone may use her.
    let held = cards(&g, 0);
    assert!(activate(&mut g, xantcha, 0, &[]));
    assert_eq!((life(&g, host), cards(&g, 0)), (18, held + 1));
    // She attacks each combat, and never her owner.
    g.active_player_idx = host;
    g.clear_sickness(xantcha);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = host;
    let other = 3 - host;
    let at = |seat| GameAction::DeclareAttackers(vec![Attack { attacker: xantcha, target: AttackTarget::Player(seat) }]);
    assert!(g.clone().perform_action(GameAction::DeclareAttackers(vec![])).is_err());
    assert!(g.clone().perform_action(at(0)).is_err());
    assert!(g.perform_action(at(other)).is_ok());
}

#[test]
fn cr_603_karona_goes_round() {
    let mut g = pod(3);
    let karona = ready(&mut g, 0, catalog::karona_false_god());
    g.battlefield_find_mut(karona).unwrap().tapped = true;
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!((who(&g, karona), tapped(&g, karona)), (1, false));
    // Her new controller's creatures of one type are bigger.
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Bear)]);
    assert!(attack(&mut g, karona, 2));
    assert_eq!(pt(&g, bear), (5, 5), "{}", asked(&g));
    until(&mut g, 2, TurnStep::Draw);
    assert_eq!(who(&g, karona), 2);
}

#[test]
fn cr_701_12_trades_that_need_both() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::island());
    let theirs = ready(&mut g, 1, catalog::ancient_tomb());
    cast(&mut g, catalog::political_trickery(), &[perm(mine), perm(theirs)]);
    assert_eq!((who(&g, mine), who(&g, theirs)), (1, 0));
    // One gone in response: no exchange at all.
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::island());
    let theirs = ready(&mut g, 1, catalog::ancient_tomb());
    announce(&mut g, 0, catalog::political_trickery(), &[perm(mine), perm(theirs)]);
    cast_by(&mut g, 1, catalog::boomerang(), &[perm(mine)]);
    assert_eq!(who(&g, theirs), 1);
}

#[test]
fn cr_109_5_the_illusions_ask_who_holds_them() {
    let mut g = pod(2);
    let ill = cast(&mut g, catalog::illusions_of_grandeur(), &[]);
    assert_eq!(life(&g, 0), 40);
    g.battlefield_find_mut(ill).unwrap().controller = 1;
    destroy(&mut g, ill);
    assert_eq!((life(&g, 0), life(&g, 1)), (40, 0));
}

#[test]
fn cr_508_4_a_barrier_and_a_table_of_four() {
    let mut g = pod(4);
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Bool(true)]);
    cast(&mut g, catalog::mystic_barrier(), &[]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let can: Vec<_> = (1..4).filter(|&s| attack(&mut g.clone(), bear, s)).collect();
    assert!(can == [1] || can == [3], "the nearest one way: {can:?}, {}", asked(&g));
}

#[test]
fn cr_603_a_horse_at_the_gates() {
    let mut g = pod(3);
    let horse = cast(&mut g, catalog::akroan_horse(), &[]);
    let host = who(&g, horse);
    assert_ne!(host, 0);
    upkeep(&mut g, host);
    for seat in 0..3 {
        assert_eq!(tokens(&g, seat).len(), usize::from(seat != host));
    }
}

#[test]
fn cr_603_7_a_defector_leaves_first() {
    // You draw, then it is gone: whoever controls it as it resolves, "you" is the activator.
    let mut g = pod(2);
    let def = ready(&mut g, 0, catalog::humble_defector());
    let held = cards(&g, 0);
    assert!(activate(&mut g, def, 0, &[Target::Player(1)]));
    assert_eq!((cards(&g, 0), who(&g, def)), (held + 2, 1));
}

#[test]
fn cr_603_a_reflection_of_every_loss() {
    // Paid life counts, and life gained back doesn't undo it.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::wound_reflection());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    gains(&mut g, 1, 10);
    end_step(&mut g, 0);
    assert_eq!(life(&g, 1), 20 - 3 + 10 - 3);
    // Two of them: the second sees the first's.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::wound_reflection());
    ready(&mut g, 0, catalog::wound_reflection());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    end_step(&mut g, 0);
    assert_eq!(life(&g, 1), 20 - 3 - 3 - 6);
}

#[test]
fn cr_603_a_mine_tapped() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::howling_mine());
    until(&mut g, 1, TurnStep::Upkeep);
    let mut on = g.clone();
    let held = cards(&g, 1);
    until(&mut on, 1, TurnStep::PreCombatMain);
    assert_eq!(cards(&on, 1), held + 2);
    g.battlefield_find_mut(mine).unwrap().tapped = true;
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 1), held + 1);
}

#[test]
fn cr_608_2c_a_sanitarium_draws_then_discards() {
    let mut g = pod(2);
    let san = ready(&mut g, 0, catalog::geier_reach_sanitarium());
    let held = [cards(&g, 0), cards(&g, 1)];
    assert!(activate(&mut g, san, 1, &[]));
    assert_eq!([cards(&g, 0), cards(&g, 1)], held);
    assert_eq!([g.players[0].graveyard.len(), g.players[1].graveyard.len()], [1, 1]);
}

#[test]
fn cr_120_a_heartless_half() {
    let mut g = pod(3);
    let hide = ready(&mut g, 0, catalog::heartless_hidetsugu());
    g.players[1].life = 13;
    g.players[2].life = 1;
    assert!(activate(&mut g, hide, 0, &[]));
    assert_eq!((0..3).map(|s| life(&g, s)).collect::<Vec<_>>(), [10, 7, 1]);
    // Doubled, half is all: an even life total goes to nothing.
    let mut g = pod(2);
    let hide = ready(&mut g, 0, catalog::heartless_hidetsugu());
    ready(&mut g, 0, catalog::fiery_emancipation());
    g.players[0].life = 21;
    assert!(activate(&mut g, hide, 0, &[]) || g.is_game_over());
    assert!(g.is_game_over());
}

#[test]
fn cr_605_the_price_of_nonbasics() {
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 1, catalog::ancient_tomb());
        ready(&mut g, 0, catalog::forest());
    }
    cast(&mut g, catalog::price_of_progress(), &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 14));
    // Manabarbs: a trigger, so the mana is there first; Burning Earth minds nonbasics only.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::manabarbs());
    ready(&mut g, 1, catalog::burning_earth());
    let forest = ready(&mut g, 0, catalog::forest());
    let tower = ready(&mut g, 0, catalog::command_tower());
    let _ = tower;
    assert!(activate(&mut g, forest, 0, &[]));
    assert_eq!(life(&g, 0), 19);
    let cavern = ready(&mut g, 0, catalog::mutavault());
    assert!(activate(&mut g, cavern, 0, &[]));
    assert_eq!(life(&g, 0), 17);
}

#[test]
fn cr_603_pillars_and_mentors() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::pyrostatic_pillar());
    ready(&mut g, 1, catalog::spellshock());
    cast(&mut g, catalog::serra_angel(), &[]);
    assert_eq!(life(&g, 0), 18);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(life(&g, 0), 14);
    let mut g = pod(2);
    ready(&mut g, 1, catalog::harsh_mentor());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let pinger = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate(&mut g, ring, 0, &[]));
    assert_eq!(life(&g, 0), 20, "mana abilities are free");
    assert!(activate(&mut g, pinger, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 0), 18);
}

#[test]
fn cr_603_teysa_and_a_lone_artist() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::teysa_karlov());
    let artist = ready(&mut g, 0, catalog::blood_artist());
    destroy(&mut g, artist);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18), "its own death, twice");
}

#[test]
fn cr_701_a_swine_herd() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::blightsteel_colossus());
    let theirs = ready(&mut g, 1, catalog::darksteel_myr());
    let curse = hand(&mut g, 0, catalog::curse_of_the_swine());
    assert!(cast_x(&mut g, curse, &[perm(mine), perm(theirs)], Some(2), None));
    assert!(exiled(&g, mine) && exiled(&g, theirs));
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (1, 1));
    let _ = (CounterType::Charge, Color::Red);
}

#[test]
fn cr_702_63_an_acid_that_runs_out() {
    let mut g = pod(2);
    let forest = ready(&mut g, 1, catalog::darksteel_citadel());
    let acid = cast(&mut g, catalog::reality_acid(), &[perm(forest)]);
    assert_eq!(count(&g, acid, CounterType::Time), 3);
    cast(&mut g, catalog::boomerang(), &[perm(acid)]);
    assert!(!on_board(&g, forest), "sacrificed, indestructible or not");
    drain_stack(&mut g);
}
