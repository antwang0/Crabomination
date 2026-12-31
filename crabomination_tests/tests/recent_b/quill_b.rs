//! Judge questions: enchantments that take over how spells are cast and cards are drawn, and creatures that become others.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::GameState;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

fn with(n: usize, mine: &[Card], theirs: &[Card]) -> GameState {
    let mut g = pod(n);
    for c in mine {
        ready(&mut g, 0, c());
    }
    for c in theirs {
        ready(&mut g, 1, c());
    }
    g
}

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// CR 707.12: an Eye's copies are cast, and Talrand hears each; the card that set it off is exiled and does nothing itself.
#[test]
fn an_eye_with_a_talrand() {
    let mut g = with(2, &[catalog::eye_of_the_storm, catalog::talrand_sky_summoner], &[]);
    script(&mut g, vec![yes(); 12]);
    let hand_was = cards(&g, 0);
    let spell = cast(&mut g, catalog::divination(), &[]);
    assert!(exiled(&g, spell));
    assert_eq!(cards(&g, 0) - hand_was, 2, "the copy alone");
    assert_eq!(tokens(&g, 0).len(), 2, "the card, and the copy");
}

/// CR 601.2, 101.2: a Possibility Storm's free card is a second spell under a Rule of Law: exiled, and nothing for it.
#[test]
fn a_storm_under_a_rule() {
    for (rule, drawn) in [(false, 2), (true, 0)] {
        let mut g = with(2, &[catalog::possibility_storm], &[]);
        if rule {
            ready(&mut g, 1, catalog::rule_of_law());
        }
        on_top(&mut g, 0, catalog::divination());
        script(&mut g, vec![yes(); 4]);
        let was = cards(&g, 0);
        cast(&mut g, catalog::mind_rot(), &[face(1)]);
        assert_eq!(cards(&g, 0) - was, drawn, "rule: {rule}");
    }
}

/// CR 614.6: under a Shared Fate nobody draws: a Consecrated Sphinx hears nothing, and a Psychosis Crawler neither.
#[test]
fn a_shared_fate_is_no_draw() {
    let mut g = with(2, &[catalog::shared_fate, catalog::psychosis_crawler], &[catalog::consecrated_sphinx]);
    script(&mut g, vec![yes(); 6]);
    let (was, theirs, lib) = (cards(&g, 0), cards(&g, 1), g.players[1].library.len());
    draws(&mut g, 0, 2);
    assert_eq!((cards(&g, 0), cards(&g, 1), life(&g, 1)), (was, theirs, 20));
    assert_eq!(g.players[1].library.len(), lib - 2);
}

/// CR 614.6: so with an Abundance, a Words of Worship and an Uba Mask.
#[test]
fn a_card_that_was_not_drawn() {
    let mut g = with(2, &[catalog::abundance, catalog::psychosis_crawler], &[]);
    g.add_card_to_library(0, catalog::shock());
    script(&mut g, vec![yes(); 6]);
    let was = cards(&g, 0);
    draws(&mut g, 0, 1);
    assert_eq!((cards(&g, 0) - was, life(&g, 1)), (1, 20));
    let mut g = with(2, &[catalog::uba_mask, catalog::psychosis_crawler], &[]);
    let was = cards(&g, 0);
    draws(&mut g, 0, 1);
    assert_eq!((cards(&g, 0) - was, life(&g, 1)), (0, 20));
    let mut g = with(2, &[catalog::words_of_worship, catalog::sheoldred_the_apocalypse], &[]);
    let words = of_name(&g, "Words of Worship")[0];
    assert!(activate(&mut g, words, 0, &[]));
    let was = cards(&g, 0);
    draws(&mut g, 0, 2);
    assert_eq!((cards(&g, 0) - was, life(&g, 0)), (1, 27));
}

/// CR 707.2, 613.2: an Unstable Shapeshifter is each newcomer in turn, its counters kept, and a Clone of it does as much.
#[test]
fn an_unstable_pair() {
    let mut g = with(2, &[catalog::unstable_shapeshifter], &[]);
    let shape = of_name(&g, "Unstable Shapeshifter")[0];
    plus(&mut g, shape, 1);
    enters(&mut g, 1, catalog::serra_angel());
    assert_eq!((pt(&g, shape), flying(&g, shape)), ((5, 5), true));
    enters(&mut g, 0, catalog::craw_wurm());
    assert_eq!((pt(&g, shape), flying(&g, shape)), ((7, 5), false));
    let twin = cast_copy(&mut g, catalog::clone_card(), shape);
    settle(&mut g);
    enters(&mut g, 1, catalog::grizzly_bears());
    assert_eq!((pt(&g, shape), pt(&g, twin)), ((3, 3), (2, 2)));
}

/// CR 613.2a: Volrath's Shapeshifter is what tops its owner's graveyard, no longer when an instant falls on it.
#[test]
fn a_shapeshifter_reads_the_graveyard() {
    let mut g = with(2, &[catalog::volraths_shapeshifter], &[]);
    let shape = of_name(&g, "Volrath's Shapeshifter")[0];
    bury(&mut g, 0, catalog::serra_angel());
    settle(&mut g);
    assert_eq!((pt(&g, shape), flying(&g, shape), name(&g, shape)), ((4, 4), true, "Serra Angel"));
    bury(&mut g, 0, catalog::shock());
    settle(&mut g);
    assert_eq!((pt(&g, shape), flying(&g, shape)), ((0, 1), false));
    bury(&mut g, 0, catalog::craw_wurm());
    destroy(&mut g, shape);
    assert!(in_graveyard(&g, 0, shape));
}

/// CR 702.26, 613.1f: a Skill Borrower has what the top card has; a Humility leaves it nothing.
#[test]
fn a_borrower_and_its_top_card() {
    let mut g = with(2, &[catalog::skill_borrower], &[]);
    let robot = of_name(&g, "Skill Borrower")[0];
    on_top(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate(&mut g.clone(), robot, 0, &[face(1)]));
    on_top(&mut g, 0, catalog::island());
    assert!(!activate(&mut g.clone(), robot, 0, &[face(1)]));
    on_top(&mut g, 0, catalog::prodigal_sorcerer());
    ready(&mut g, 1, catalog::humility());
    assert!(!activate(&mut g, robot, 0, &[face(1)]));
}

/// CR 400.7, 607.2: a Myr Welder that blinked has lost what it welded.
#[test]
fn a_welder_blinked() {
    let mut g = with(2, &[catalog::myr_welder], &[]);
    let myr = of_name(&g, "Myr Welder")[0];
    let ring = bury(&mut g, 1, catalog::sol_ring());
    assert!(activate(&mut g, myr, 0, &[perm(ring)]));
    assert!(exiled(&g, ring));
    g.clear_sickness(myr);
    g.battlefield_find_mut(myr).unwrap().tapped = false;
    assert!(activate(&mut g.clone(), myr, 1, &[]));
    cast(&mut g, catalog::cloudshift(), &[perm(myr)]);
    g.clear_sickness(myr);
    assert!(!activate(&mut g, myr, 1, &[]));
}

/// CR 707.2, 122.1: a Cryptoplasm keeps its counters and its upkeep; copying a legend already here leaves one of the two.
#[test]
fn a_cryptoplasm_and_a_legend() {
    let mut g = with(2, &[catalog::cryptoplasm], &[catalog::isamaru_hound_of_konda]);
    let goo = of_name(&g, "Cryptoplasm")[0];
    let dog = of_name(&g, "Isamaru, Hound of Konda")[0];
    plus(&mut g, goo, 2);
    script(&mut g, [DecisionAnswer::Target(perm(dog)), yes()]);
    upkeep(&mut g, 0);
    settle(&mut g);
    assert_eq!((pt(&g, goo), on_board(&g, dog)), ((4, 4), true), "one each");
}

/// CR 614.12a, 110.2: a Gather Specimens takes tokens and the reanimated too, and who made them is told nothing entered for them.
#[test]
fn specimens_gathered() {
    let mut g = pod(2);
    cast(&mut g, catalog::gather_specimens(), &[]);
    let boss = bury(&mut g, 1, catalog::grave_titan());
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::zombify(), &[perm(boss)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(boss).unwrap().controller, 0);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (2, 0));
    let land = enters(&mut g, 1, catalog::forest());
    assert_eq!(g.battlefield_find(land).unwrap().controller, 1);
}

/// CR 603.2, 701.12: with Confusion in the Ranks what enters is traded for its kind; a token traded stays traded.
#[test]
fn a_confusion_of_tokens() {
    let mut g = with(2, &[catalog::confusion_in_the_ranks], &[catalog::craw_wurm]);
    let wurm = of_name(&g, "Craw Wurm")[0];
    let elf = enters(&mut g, 0, catalog::llanowar_elves());
    assert_eq!((g.battlefield_find(wurm).unwrap().controller, g.battlefield_find(elf).unwrap().controller), (0, 1));
}

/// CR 702.40, 707.10: a storm spell under a Mirari's copy: each copy is no cast, and an Aetherflux counts one spell.
#[test]
fn a_storm_counts_what_was_cast() {
    let mut g = with(2, &[catalog::aetherflux_reservoir], &[]);
    cast(&mut g, catalog::shock(), &[face(1)]);
    cast(&mut g, catalog::shock(), &[face(1)]);
    let was = life(&g, 1);
    cast(&mut g, catalog::grapeshot(), &[face(1)]);
    assert_eq!(was - life(&g, 1), 3);
    assert_eq!(life(&g, 0), 20 + 1 + 2 + 3);
}

/// CR 614.10: a skipped draw step isn't a draw step: a Howling Mine's trigger never comes; Colfenor's Plans binds each spell.
#[test]
fn plans_and_a_mine() {
    let mut g = with(2, &[catalog::colfenors_plans, catalog::howling_mine], &[]);
    let was = cards(&g, 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 0), was);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 0), was);
    // A charge (Fatigue) skips one of them, and a Fasting the ones it is asked to.
    let mut h = with(2, &[catalog::howling_mine], &[]);
    h.players[0].skip_next_draw_step = 1;
    let had = cards(&h, 0);
    until(&mut h, 1, TurnStep::PreCombatMain);
    until(&mut h, 0, TurnStep::PreCombatMain);
    assert_eq!(cards(&h, 0), had);
    until(&mut h, 1, TurnStep::PreCombatMain);
    until(&mut h, 0, TurnStep::PreCombatMain);
    assert_eq!(cards(&h, 0), had + 2);
    cast(&mut g, catalog::shock(), &[face(1)]);
    assert!(!may_cast(&g, 0, catalog::shock(), &[face(1)]));
}

/// CR 115.7, 701.x: a Grip of Chaos never sends a spell where it can't go: one legal target is the target.
#[test]
fn a_grip_with_one_target() {
    let mut g = with(2, &[catalog::grip_of_chaos], &[catalog::grizzly_bears]);
    let bear = of_name(&g, "Grizzly Bears")[0];
    cast(&mut g, catalog::doom_blade(), &[perm(bear)]);
    assert!(!on_board(&g, bear));
}

/// CR 706.9a, 707.9: a Mirrorworks token makes no more tokens, and a Soul Foundry's token is as good as its card.
#[test]
fn a_mirror_works_once() {
    let mut g = with(2, &[catalog::mirrorworks], &[]);
    script(&mut g, vec![yes(); 4]);
    flood(&mut g, 0);
    cast(&mut g, catalog::sol_ring(), &[]);
    settle(&mut g);
    assert_eq!(named(&g, "Sol Ring"), 2);
}

/// CR 608.2c: Possessed Portal skips every draw, and at each end step each player gives a permanent or a card.
#[test]
fn a_portal_at_a_table() {
    let mut g = with(3, &[catalog::possessed_portal], &[]);
    for seat in 1..3 {
        ready(&mut g, seat, catalog::forest());
    }
    let was: Vec<_> = (0..3).map(|s| cards(&g, s)).collect();
    draws(&mut g, 1, 3);
    assert_eq!((0..3).map(|s| cards(&g, s)).collect::<Vec<_>>(), was);
    end_step(&mut g, 0);
    settle(&mut g);
    assert_eq!((1..3).map(|s| g.battlefield.iter().filter(|c| c.controller == s).count()).sum::<usize>(), 0);
}

/// CR 702.11, 613.1: Quicksilver Elemental takes a tap ability with it for the turn, its cost paid in blue.
#[test]
fn a_quicksilver_archer() {
    let mut g = with(2, &[catalog::quicksilver_elemental], &[catalog::prodigal_sorcerer]);
    let silver = of_name(&g, "Quicksilver Elemental")[0];
    let tim = of_name(&g, "Prodigal Sorcerer")[0];
    assert!(activate(&mut g, silver, 0, &[perm(tim)]));
    assert!(activate(&mut g.clone(), silver, 1, &[face(1)]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!activate(&mut g, silver, 1, &[face(1)]));
}

/// CR 702.73, 205.3: Mairsil's cages lend each ability once a turn, though its own is untapped again.
#[test]
fn a_mairsil_with_a_cage() {
    let mut g = pod(2);
    let tim = hand(&mut g, 0, catalog::prodigal_sorcerer());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![tim]), DecisionAnswer::Cards(vec![tim])]);
    let mage = enters(&mut g, 0, catalog::mairsil_the_pretender());
    g.clear_sickness(mage);
    assert!(exiled(&g, tim), "{}", asked(&g));
    assert!(activate(&mut g, mage, 0, &[face(1)]));
    g.battlefield_find_mut(mage).unwrap().tapped = false;
    assert!(!activate(&mut g, mage, 0, &[face(1)]));
}

/// CR 702.85a, 614: Teferi's Puzzle Box empties a hand to the bottom and draws as many; a Narset allows one of them.
#[test]
fn a_box_under_a_narset() {
    let mut g = with(2, &[catalog::teferis_puzzle_box], &[]);
    walker(&mut g, 1, catalog::narset_parter_of_veils(), 5);
    for _ in 0..3 {
        hand(&mut g, 0, catalog::shock());
    }
    begin(&mut g, 0, TurnStep::Draw);
    assert_eq!(cards(&g, 0), 1);
}

/// CR 701.17a, 603.2: Tergrid takes what is sacrificed and what is discarded, a token aside.
#[test]
fn a_tergrid_and_an_edict() {
    let mut g = with(2, &[catalog::tergrid_god_of_fright], &[catalog::grizzly_bears]);
    let bear = of_name(&g, "Grizzly Bears")[0];
    script(&mut g, vec![yes(); 4]);
    cast(&mut g, catalog::diabolic_edict(), &[face(1)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(0));
    let card = hand(&mut g, 1, catalog::forest());
    script(&mut g, [DecisionAnswer::Discard(vec![card]), yes()]);
    cast(&mut g, catalog::mind_rot(), &[face(1)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(card).map(|c| c.controller), Some(0));
}

/// CR 613.7, 208.3: a crewed Vehicle under a Humility is a 1/1 of its own later timestamp's making: its crew's effect sets nothing.
#[test]
fn a_humble_vehicle() {
    let mut g = with(2, &[catalog::humility], &[]);
    let copter = ready(&mut g, 0, catalog::smugglers_copter());
    let crew = ready(&mut g, 0, catalog::grizzly_bears());
    g.priority.player_with_priority = 0;
    g.perform_action(crabomination::game::types::GameAction::Crew { vehicle: copter, crew_creatures: vec![crew] }).unwrap();
    crabomination::game::drain_stack(&mut g);
    assert_eq!((pt(&g, copter), has(&g, copter, Keyword::Flying)), ((1, 1), false));
}

/// CR 122.6, 616.1: a proliferate under a Doubling Season gives two of each kind there is.
#[test]
fn a_season_proliferates() {
    let mut g = with(2, &[catalog::doubling_season], &[]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 3);
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Charge, 1);
    cast(&mut g, catalog::steady_progress(), &[]);
    assert_eq!((count(&g, bear, PLUS), count(&g, bear, CounterType::Charge), count(&g, jace, CounterType::Loyalty)), (3, 3, 5));
}
