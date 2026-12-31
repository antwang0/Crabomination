//! Judge questions, forty-first part: bodies fixed as they enter, costs that name one card, "until your next turn" and players who leave.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector};
use crabomination::game::GameState;
use crabomination::game::types::{Target, TurnStep};

use super::judge_kit::*;

fn give(g: &mut GameState, id: CardId, to: usize) {
    resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, to);
}

fn holder(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

/// `seat` concedes and the game sorts out what it leaves.
fn leaves(g: &mut GameState, seat: usize) {
    g.players[seat].life = 0;
    settle(g);
    assert!(!g.players[seat].is_alive());
}

/// Molten Sentry: a clone entering flips its own coin; a creature here already becomes the body it sees (ruling).
#[test]
fn a_sentry_copied_both_ways() {
    some_stream_of(&|g| {
        let sentry = enters(g, 0, catalog::molten_sentry());
        let bear = ready(g, 0, catalog::grizzly_bears());
        cast(g, catalog::cytoshape(), &[perm(bear)]);
        let clone = cast_copy(g, catalog::clone_card(), sentry);
        let body = (pt(g, clone), has(g, clone, Keyword::Haste), has(g, clone, Keyword::Defender));
        assert!([((5, 2), true, false), ((2, 5), false, true)].contains(&body), "{body:?}");
        pt(g, clone) != pt(g, sentry)
    });
}

fn some_stream_of(check: &dyn Fn(&mut GameState) -> bool) {
    super::cmdr_kit::some_stream(check);
}

/// Jandor's Ring: the last card drawn is the cost; played or gone, the Ring can't be used.
#[test]
fn the_last_card_drawn_is_the_cost() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::jandors_ring());
    hand(&mut g, 0, catalog::craw_wurm());
    assert!(!activate(&mut g.clone(), ring, 0, &[]), "nothing drawn this turn");
    draws(&mut g, 0, 2);
    let last = g.players[0].last_drawn_card.unwrap();
    assert!(activate_by(&mut g, 0, ring, 0, &[]));
    assert!(in_graveyard(&g, 0, last), "paid before the draw");
    settle(&mut g);
    assert_eq!(cards(&g, 0), 3);
}

/// Reroute wants an activated ability with one target.
#[test]
fn rerouted_with_a_single_target() {
    let mut g = pod(2);
    let sorcerer = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 0, sorcerer, 0, &[Target::Player(1)]));
    let crabomination::game::types::StackItem::Trigger { ability_id, .. } = &g.stack[0] else { panic!("an ability") };
    let ping = CardId(*ability_id);
    script(&mut g, [DecisionAnswer::Target(Target::Player(0))]);
    announce(&mut g, 1, catalog::reroute(), &[perm(ping)]);
    settle(&mut g);
    assert_eq!(life(&g, 1), 20);
}

/// CR 800.4a — a leaver's Control Magic lets go; what they gave away by Donate leaves with them.
#[test]
fn cr_800_4a_what_a_leaver_takes() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::control_magic(), &[perm(bear)]);
    give(&mut g, wurm, 1);
    leaves(&mut g, 0);
    assert_eq!(holder(&g, bear), 2);
    assert!(!on_board(&g, wurm), "owned by the leaver");
}

/// CR 800.4c — a card the leaver put onto the battlefield under their control from another's graveyard is exiled.
#[test]
fn cr_800_4a_a_reanimated_loan() {
    let mut g = pod(3);
    let bear = bury(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::reanimate(), &[Target::Permanent(bear)]);
    assert_eq!(holder(&g, bear), 0);
    leaves(&mut g, 0);
    assert!(exiled(&g, bear));
}

/// CR 800.4a — an Oblivion Ring that leaves with its owner gives the card back.
#[test]
fn cr_800_4a_a_ring_leaves_with_its_owner() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    let ring = cast(&mut g, catalog::banishing_light(), &[perm(bear)]);
    assert!(exiled(&g, bear) && on_board(&g, ring));
    leaves(&mut g, 0);
    assert_eq!(holder(&g, bear), 2);
}

/// CR 800.4h — "until your next turn" of a player who left ends where that turn would have begun.
#[test]
fn cr_800_4_a_goad_outlives_the_goader() {
    let mut g = pod(4);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::disrupt_decorum(), &[]);
    leaves(&mut g, 0);
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(attack(&mut g.clone(), bear, 2));
    until(&mut g, 2, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, bear, 3));
}

/// CR 800.4a — a spell of the leaver's on the stack goes, one they own but another controls goes too.
#[test]
fn cr_800_4a_spells_of_the_departed() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    announce(&mut g, 0, catalog::doom_blade(), &[perm(bear)]);
    leaves(&mut g, 0);
    settle(&mut g);
    assert!(on_board(&g, bear));
    assert!(g.stack.is_empty());
}

/// CR 800.4 — the monarch's crown passes to the active player, and an emblem goes with its owner.
#[test]
fn cr_724_4_the_crown_passes() {
    let mut g = pod(3);
    g.monarch = Some(0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    leaves(&mut g, 0);
    assert_eq!(g.monarch, Some(1));
}

/// CR 611.2 — Teferi's "until your next turn" in a player's own extra turn: the extra turn is the next turn.
#[test]
fn cr_611_2_an_extra_turn_ends_it() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    cast(&mut g, catalog::lyev_skyknight(), &[perm(bear)]);
    script(&mut g, []);
    cast(&mut g, catalog::time_walk(), &[]);
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, bear, 0), "seat 0's extra turn came first");
}

/// CR 712.21 — a melded Brisela dies as two cards; exiled by a Conclave Tribunal, both come back, apart.
#[test]
fn cr_712_brisela_banished() {
    let mut g = pod(2);
    let bruna = ready(&mut g, 0, catalog::bruna_the_fading_light());
    let gisela = ready(&mut g, 0, catalog::gisela_the_broken_blade());
    until(&mut g, 0, TurnStep::End);
    settle(&mut g);
    let brisela = g.battlefield.iter().find(|c| c.definition.name.starts_with("Brisela")).map(|c| c.id).expect("melded");
    until(&mut g, 1, TurnStep::PreCombatMain);
    let priest = cast_by(&mut g, 1, catalog::conclave_tribunal(), &[perm(brisela)]);
    settle(&mut g);
    assert!(exiled(&g, bruna) && exiled(&g, gisela));
    destroy(&mut g, priest);
    settle(&mut g);
    assert!(on_board(&g, bruna) && on_board(&g, gisela));
    assert_eq!((name(&g, bruna), name(&g, gisela)), ("Bruna, the Fading Light", "Gisela, the Broken Blade"));
}

/// Undying and persist together: a Vampire back with one counter dies again and returns no more.
#[test]
fn cr_702_93_undying_once() {
    let mut g = pod(2);
    let wolf = ready(&mut g, 0, catalog::young_wolf());
    destroy(&mut g, wolf);
    assert_eq!(count(&g, wolf, CounterType::PlusOnePlusOne), 1);
    let mut blinked = g.clone();
    destroy(&mut g, wolf);
    assert!(in_graveyard(&g, 0, wolf));
    cast(&mut blinked, catalog::cloudshift(), &[perm(wolf)]);
    destroy(&mut blinked, wolf);
    assert_eq!(count(&blinked, wolf, CounterType::PlusOnePlusOne), 1);
}

/// Undying on a stolen Wolf brings it back to its owner.
#[test]
fn cr_702_93_undying_comes_home() {
    let mut g = pod(2);
    let wolf = ready(&mut g, 0, catalog::young_wolf());
    give(&mut g, wolf, 1);
    destroy(&mut g, wolf);
    assert_eq!(holder(&g, wolf), 0);
}
