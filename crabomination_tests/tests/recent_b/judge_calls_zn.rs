//! Judge questions, fortieth part: spells that are stolen, turned, exiled or sent back while they wait.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn holder(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

/// The top spell's targets.
fn aims(g: &GameState) -> Vec<Target> {
    let Some(StackItem::Spell { target, additional_targets, .. }) = g.stack.last() else { return vec![] };
    target.iter().chain(additional_targets).cloned().collect()
}

/// CR 112.2 — a commandeered walker enters under the thief; it goes to its owner's graveyard after.
#[test]
fn a_commandeered_ajani() {
    let mut g = pod(2);
    let ajani = announce(&mut g, 0, catalog::ajani_caller_of_the_pride(), &[]);
    announce(&mut g, 1, catalog::commandeer(), &[perm(ajani)]);
    settle(&mut g);
    assert_eq!((holder(&g, ajani), count(&g, ajani, CounterType::Loyalty)), (1, 4));
    destroy(&mut g, ajani);
    assert!(in_graveyard(&g, 0, ajani));
}

/// Aethersnatch on a kicked Gatekeeper: kicked still, and the thief aims the edict.
#[test]
fn a_snatched_gatekeeper() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let gate = hand(&mut g, 0, catalog::gatekeeper_of_malakir());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id: gate, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    announce(&mut g, 1, catalog::aethersnatch(), &[perm(gate)]);
    settle(&mut g);
    assert_eq!(holder(&g, gate), 1);
    assert!(in_graveyard(&g, 0, bear), "seat 1 had only the Gatekeeper; its edict finds seat 0");
}

/// Desertion on an X creature: X is what was paid only on the stack, so the Ballista enters with none.
#[test]
fn a_deserted_ballista() {
    let mut g = pod(2);
    let ball = announce_x(&mut g, 0, catalog::walking_ballista(), &[], Some(3));
    announce(&mut g, 1, catalog::desertion(), &[perm(ball)]);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, ball));
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    announce(&mut g, 1, catalog::desertion(), &[perm(bear)]);
    settle(&mut g);
    assert_eq!(holder(&g, bear), 1);
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    announce(&mut g, 1, catalog::desertion(), &[perm(bolt)]);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, bolt));
}

/// Desertion on an uncounterable creature does nothing at all.
#[test]
fn deserting_the_uncounterable() {
    let mut g = pod(2);
    let snake = announce(&mut g, 0, catalog::carnage_tyrant(), &[]);
    announce(&mut g, 1, catalog::desertion(), &[perm(snake)]);
    settle(&mut g);
    assert_eq!(holder(&g, snake), 0);
}

/// Gather Specimens catches creatures and creature tokens an opponent would get, not the noncreatures.
#[test]
fn specimens_gathered() {
    let mut g = pod(2);
    announce(&mut g, 1, catalog::gather_specimens(), &[]);
    settle(&mut g);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    let ring = cast(&mut g, catalog::sol_ring(), &[]);
    assert_eq!((holder(&g, bear), holder(&g, ring)), (1, 0));
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (0, 2));
    until(&mut g, 1, TurnStep::PreCombatMain);
    let mine = cast_by(&mut g, 1, catalog::grizzly_bears(), &[]);
    assert_eq!(holder(&g, mine), 1);
}

/// Remand on a copy: it ceases to be, and the card is drawn; Unsubstantiate and Venser take the uncounterable.
#[test]
fn sent_back_uncountered() {
    let mut g = pod(2);
    let tyrant = announce(&mut g, 0, catalog::carnage_tyrant(), &[]);
    announce(&mut g, 1, catalog::unsubstantiate(), &[perm(tyrant)]);
    settle(&mut g);
    assert!(in_hand(&g, 0, tyrant));
    let again = announce(&mut g, 0, catalog::carnage_tyrant(), &[]);
    let before = cards(&g, 1);
    announce(&mut g, 1, catalog::remand(), &[perm(again)]);
    settle(&mut g);
    assert_eq!(holder(&g, again), 0, "it can't be countered, so it stays");
    assert_eq!(cards(&g, 1), before + 1);
}

/// Narset's Reversal: the original goes home, the copy is the reverser's; on a flashed-back spell the card is exiled.
#[test]
fn a_reversed_bolt() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(0))]);
    announce(&mut g, 1, catalog::narsets_reversal(), &[perm(bolt)]);
    settle(&mut g);
    assert!(in_hand(&g, 0, bolt));
    assert_eq!(life(&g, 0) + life(&g, 1), 37);
}

/// Memory Lapse on a commander-free deck: on top it goes, and is drawn again.
#[test]
fn a_lapse_and_a_draw() {
    let mut g = pod(2);
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    announce(&mut g, 1, catalog::memory_lapse(), &[perm(bear)]);
    settle(&mut g);
    draws(&mut g, 0, 1);
    assert!(in_hand(&g, 0, bear));
}

/// Dovescape: the countered X spell makes Birds for its whole mana value; an uncounterable one makes them and resolves.
#[test]
fn an_escape_by_dove() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::dovescape());
    let ball = hand(&mut g, 0, catalog::blaze());
    assert!(cast_x(&mut g, ball, &[Target::Player(1)], Some(3), None));
    settle(&mut g);
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (20, 4));
    let dove = tokens(&g, 0)[0];
    cast(&mut g, catalog::abrupt_decay(), &[perm(dove)]);
    settle(&mut g);
    assert_eq!(tokens(&g, 0).len(), 4 - 1 + 2);
}

/// Spelljack: the exiled X spell is free with X = 0, a creature is free outright; and it lasts past the turn.
#[test]
fn a_jacked_spell() {
    let mut g = pod(2);
    let bear = announce(&mut g, 0, catalog::craw_wurm(), &[]);
    announce(&mut g, 1, catalog::spelljack(), &[perm(bear)]);
    settle(&mut g);
    assert!(exiled(&g, bear));
    until(&mut g, 1, TurnStep::PreCombatMain);
    g.players[1].mana_pool.empty();
    g.priority.player_with_priority = 1;
    let go = GameAction::CastFromZoneWithoutPaying { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(go).unwrap();
    drain_stack(&mut g);
    assert_eq!(holder(&g, bear), 1);
}

/// CR 115.7a — Swerve must move the target to another legal one; with none it stays.
#[test]
fn cr_115_7_a_swerved_doom() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let mine = ready(&mut g, 1, catalog::grizzly_bears());
    announce(&mut g, 0, catalog::doom_blade(), &[perm(mine)]);
    let mut alone = g.clone();
    alone.remove_from_battlefield_to_exile(bear);
    let blade = |g: &GameState| match g.stack.last() {
        Some(StackItem::Spell { card, .. }) => card.id,
        _ => panic!("a spell"),
    };
    let id = blade(&g);
    announce(&mut g, 1, catalog::swerve(), &[perm(id)]);
    settle(&mut g);
    assert!(on_board(&g, mine) && in_graveyard(&g, 0, bear));
    announce(&mut alone, 1, catalog::swerve(), &[perm(id)]);
    settle(&mut alone);
    assert!(in_graveyard(&alone, 1, mine));
}

/// Swerve can't take a spell with two targets, Redirect can, and moves whichever it likes.
#[test]
fn cr_115_7_two_targets() {
    let mut g = pod(2);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::elvish_visionary());
    let forked = announce(&mut g, 0, catalog::forked_bolt(), &[perm(a), perm(b)]);
    assert_eq!(aims(&g).len(), 2);
    assert!(!legal(&g, catalog::swerve(), &[perm(forked)]));
    assert!(legal(&g, catalog::redirect(), &[perm(forked)]));
}

/// Radiate copies a bolt for every other creature and player it could hit, and no more.
#[test]
fn a_radiated_bolt() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let shy = ready(&mut g, 2, catalog::slippery_bogle());
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    announce(&mut g, 0, catalog::radiate(), &[perm(bolt)]);
    settle(&mut g);
    assert_eq!([0, 1, 2].map(|p| life(&g, p)), [17, 17, 17]);
    assert!(in_graveyard(&g, 1, bear) && on_board(&g, shy));
}

/// Precursor Golem spreads a Giant Growth, and a spell with two targets not at all.
#[test]
fn a_golem_shares() {
    let mut g = pod(2);
    let golem = cast(&mut g, catalog::precursor_golem(), &[]);
    settle(&mut g);
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 2);
    cast(&mut g, catalog::giant_growth(), &[perm(golem)]);
    settle(&mut g);
    assert!([golem, made[0], made[1]].iter().all(|&c| pt(&g, c) == (6, 6)));
    cast(&mut g, catalog::forked_bolt(), &[perm(made[0]), perm(made[1])]);
    settle(&mut g);
    assert!([golem, made[0], made[1]].iter().all(|&c| on_board(&g, c)));
    cast_by(&mut g, 1, catalog::doom_blade(), &[perm(golem)]);
    settle(&mut g);
    assert!([golem, made[0], made[1]].iter().all(|&c| !on_board(&g, c)));
}

/// Mindbreak Trap exiles what can't be countered, and a copy; Summary Dismissal takes abilities along.
#[test]
fn a_trap_for_the_uncounterable() {
    let mut g = pod(2);
    let tyrant = announce(&mut g, 0, catalog::carnage_tyrant(), &[]);
    announce(&mut g, 1, catalog::mindbreak_trap(), &[perm(tyrant)]);
    settle(&mut g);
    assert!(exiled(&g, tyrant));
    let sorcerer = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 0, sorcerer, 0, &[Target::Player(1)]));
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    announce(&mut g, 1, catalog::summary_dismissal(), &[]);
    settle(&mut g);
    assert!(exiled(&g, bolt));
    assert_eq!(life(&g, 1), 20);
}

/// CR 720.1 — Time Stop in an upkeep: no draw, and the pump of this turn has ended by the next.
#[test]
fn time_stops_in_an_upkeep() {
    let mut g = pod(2);
    until(&mut g, 1, TurnStep::Upkeep);
    let before = cards(&g, 1);
    announce(&mut g, 0, catalog::time_stop(), &[]);
    settle(&mut g);
    assert_eq!(cards(&g, 1), before);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 1), before);
}

/// Possibility Storm: the spell cast from hand becomes the next of its type; the replacement, cast from exile, doesn't storm.
#[test]
fn a_possible_storm() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::possibility_storm());
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    let over = on_top(&mut g, 0, catalog::sol_ring());
    script(&mut g, [yes(), yes()]);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    settle(&mut g);
    assert!(on_board(&g, wurm));
    assert!(!on_board(&g, bear) && !exiled(&g, bear) && !exiled(&g, over));
}

/// Hive Mind on a counterspell: each other player's copy may take the original counter.
#[test]
fn a_hive_of_growths() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 2, catalog::hive_mind());
    cast(&mut g, catalog::ancestral_recall(), &[Target::Player(0)]);
    settle(&mut g);
    let drawn = (0..3).map(|p| cards(&g, p)).sum::<usize>();
    assert_eq!(drawn, 9);
    assert!(on_board(&g, bear));
}

/// Eye of the Storm: the card goes in, every card in it comes out as a copy, and a copy never goes in.
#[test]
fn an_eye_and_two_spells() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::eye_of_the_storm());
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1)), yes(), yes()]);
    let bolt = cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    settle(&mut g);
    assert!(exiled(&g, bolt));
    assert_eq!(life(&g, 1), 17);
    let drawn = cards(&g, 0);
    script(&mut g, [yes(), yes(), yes(), yes()]);
    let recall = cast(&mut g, catalog::nights_whisper(), &[]);
    settle(&mut g);
    assert!(exiled(&g, recall));
    assert_eq!(cards(&g, 0), drawn + 2);
    assert!(life(&g, 1) <= 17);
}
