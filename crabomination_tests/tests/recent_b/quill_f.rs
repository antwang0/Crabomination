//! Comprehensive Rules subrules no test had named: turns taken over and ended, faces, piles, players' things (CR 712-731).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, Keyword};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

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

fn mutate(g: &mut GameState, seat: usize, def: CardDefinition, host: CardId, on_top: bool) -> CardId {
    flood(g, seat);
    let id = hand(g, seat, def);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastMutate { card_id: id, target: host, on_top, x_value: None }).unwrap();
    drain_stack(g);
    settle(g);
    host
}

/// CR 724.1b — a Mindslaver waits for a turn its victim takes: one they skip doesn't count.
#[test]
fn cr_724_1b_a_slaver_waits_out_a_skipped_turn() {
    let mut g = with(2, &[catalog::mindslaver], &[]);
    let helm = of_name(&g, "Mindslaver")[0];
    resolve(&mut g, &Effect::SkipTurns { who: PlayerRef::EachOpponent, count: Value::ONE }, helm, 0);
    assert!(activate(&mut g, helm, 0, &[face(1)]));
    until(&mut g, 0, TurnStep::End);
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.acting_seat_for(1), 0, "seat 0 has seat 1's turn");
}

/// CR 712.13, 712.12a — a double-faced permanent isn't turned face down; one manifested so can't transform.
#[test]
fn cr_712_12a_a_delver_face_down() {
    let mut g = with(2, &[catalog::delver_of_secrets], &[]);
    let bug = of_name(&g, "Delver of Secrets")[0];
    cast(&mut g, catalog::ixidron(), &[]);
    settle(&mut g);
    assert_eq!((pt(&g, bug), name(&g, bug)), ((1, 1), "Delver of Secrets"));
    let bug = on_top(&mut g, 0, catalog::delver_of_secrets());
    resolve(&mut g, &Effect::Manifest { who: PlayerRef::You, amount: Value::ONE }, CardId(0), 0);
    resolve(&mut g, &Effect::Transform { what: Selector::This }, bug, 0);
    assert_eq!((pt(&g, bug), flying(&g, bug)), ((2, 2), false));
}

/// CR 731.2i — a pile with a double-faced card in it transforms by that card: under another it changes what it lends, not what it is.
#[test]
fn cr_731_2i_a_pile_that_transforms() {
    let mut g = with(2, &[catalog::ulvenwald_captive], &[]);
    let beast = of_name(&g, "Ulvenwald Captive")[0];
    mutate(&mut g, 0, catalog::gemrazer(), beast, true);
    assert_eq!((pt(&g, beast), has(&g, beast, Keyword::Defender)), ((4, 4), true));
    resolve(&mut g, &Effect::Transform { what: Selector::This }, beast, 0);
    assert_eq!((pt(&g, beast), name(&g, beast), has(&g, beast, Keyword::Defender)), ((4, 4), "Gemrazer", false));
}

/// CR 731.3c — "return it": whoever finds the pile finds each card of it.
#[test]
fn cr_731_3c_a_pile_put_away() {
    let mut g = with(2, &[catalog::craw_wurm], &[]);
    let beast = of_name(&g, "Craw Wurm")[0];
    mutate(&mut g, 0, catalog::gemrazer(), beast, true);
    cast(&mut g, catalog::cloudshift(), &[perm(beast)]);
    settle(&mut g);
    assert_eq!((named(&g, "Craw Wurm"), named(&g, "Gemrazer")), (1, 1));
}

/// CR 603.10a — an Aura and what it was on leave at once, and each is seen by what hears the other.
#[test]
fn cr_603_10a_a_creature_leaves_with_everything_it_had() {
    // An Aura on a creature that dies with it: both leave at once, and an Eidolon of both hears both.
    let mut g = with(2, &[catalog::hateful_eidolon], &[]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::rancor(), &[perm(bear)]);
    cast(&mut g, catalog::holy_strength(), &[perm(bear)]);
    let was = cards(&g, 0);
    cast(&mut g, catalog::murder(), &[perm(bear)]);
    settle(&mut g);
    // Two cards for two Auras, and the Rancor back.
    assert_eq!(cards(&g, 0) - was, 3);
}
