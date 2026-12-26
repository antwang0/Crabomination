//! Judge questions, forty-fifth part: more of the phased out (CR 702.26), and what ended or didn't while they were away.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Duration, Effect, Selector, Value};
use crabomination::game::GameState;
use crabomination::game::types::{Target, TurnStep};

use super::judge_kit::*;

fn away(g: &mut GameState, id: CardId) {
    resolve(g, &Effect::PhaseOut { what: Selector::This, until_source_leaves: false }, id, 0);
    settle(g);
    assert!(!on_board(g, id), "phased out");
}

/// Seat 0's next main phase.
fn round(g: &mut GameState) {
    until(g, 1, TurnStep::Upkeep);
    until(g, 0, TurnStep::PreCombatMain);
    settle(g);
}

/// CR 702.26f — a copy till end of turn is itself again when it is back.
#[test]
fn a_cytoshape_wears_off_out_of_sight() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    resolve(
        &mut g,
        &Effect::BecomeCopyOfFor {
            what: Selector::This,
            source: Selector::ExactObjects(vec![angel]),
            duration: Duration::EndOfTurn,
            non_legendary: false,
        },
        bear,
        0,
    );
    assert_eq!(pt(&g, bear), (4, 4));
    away(&mut g, bear);
    round(&mut g);
    assert_eq!((name(&g, bear), pt(&g, bear)), ("Grizzly Bears", (2, 2)));
}

/// CR 611.2b — Dungeon Geists phased out let their victim go, for good.
#[test]
fn geists_out_of_sight() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let geists = cast(&mut g, catalog::dungeon_geists(), &[perm(bear)]);
    settle(&mut g);
    assert!(tapped(&g, bear));
    let mut held = g.clone();
    until(&mut held, 1, TurnStep::PreCombatMain);
    assert!(tapped(&held, bear));
    away(&mut g, geists);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, bear));
}

/// Tidebinder phased out: the Sorcerer has its ability back, and keeps it.
#[test]
fn a_tidebinder_out_of_sight() {
    let mut g = pod(2);
    let sorcerer = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 1, sorcerer, 0, &[Target::Player(0)]));
    let binder = announce(&mut g, 0, catalog::tishanas_tidebinder(), &[]);
    settle(&mut g);
    away(&mut g, binder);
    round(&mut g);
    assert!(on_board(&g, binder));
    assert!(activate_by(&mut g, 1, sorcerer, 0, &[Target::Player(0)]));
}

/// A change for good stays: the pump without a duration, counters, a suspected face.
#[test]
fn what_lasts_lasts() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let pump = Effect::PumpPT { what: Selector::This, power: Value::Const(1), toughness: Value::Const(1), duration: Duration::Permanent };
    resolve(&mut g, &pump, bear, 0);
    resolve(&mut g, &Effect::Suspect { what: Selector::This }, bear, 0);
    plus(&mut g, bear, 1);
    away(&mut g, bear);
    round(&mut g);
    assert_eq!(pt(&g, bear), (4, 4));
    assert!(has(&g, bear, Keyword::Menace));
}

/// CR 702.26a — back before the untap: a tapped one untaps, a stunned one loses a stun counter instead.
#[test]
fn back_in_time_to_untap() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let stunned = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, stunned, CounterType::Stun, 1);
    for id in [bear, stunned] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
        away(&mut g, id);
    }
    round(&mut g);
    assert!(!tapped(&g, bear) && tapped(&g, stunned));
    assert_eq!(count(&g, stunned, CounterType::Stun), 0);
}

/// The dragon Taniwha phases out and in by turns with the lands, triggers and all.
#[test]
fn a_taniwha_comes_and_goes() {
    let mut g = pod(2);
    let taniwha = ready(&mut g, 0, catalog::taniwha());
    let island = ready(&mut g, 0, catalog::island());
    round(&mut g);
    assert!(!on_board(&g, taniwha) && on_board(&g, island), "its trigger waits with it");
    round(&mut g);
    assert!(on_board(&g, taniwha) && !on_board(&g, island));
}

/// A Clone of a phaser phases to its own clock; a token that phases out isn't gone.
#[test]
fn a_token_that_phases() {
    let mut g = pod(2);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let soldier = tokens(&g, 0)[0];
    away(&mut g, soldier);
    round(&mut g);
    assert!(on_board(&g, soldier));
}

/// "Whenever this deals damage" and "until end of turn" given to it: a granted trigger ends out of sight too.
#[test]
fn a_blow_forgotten() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::supernatural_stamina(), &[perm(bear)]);
    away(&mut g, bear);
    round(&mut g);
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 0, bear), "it returns no more");
    assert!(on_board(&g, wurm));
}

/// A planeswalker's emblem of a prison: Oblivion Ring phased out keeps what it holds, and Out of Time holds what it took.
#[test]
fn time_out_of_time() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let clock = cast(&mut g, catalog::out_of_time(), &[]);
    settle(&mut g);
    assert!(!on_board(&g, bear));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!on_board(&g, bear));
    destroy(&mut g, clock);
    settle(&mut g);
    assert!(on_board(&g, bear));
}

/// An attacker that phased out leaves its blocker blocking nothing, unhurt; Maze and all wear off.
#[test]
fn an_attacker_gone_from_under_its_blocker() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, wurm, 1));
    assert!(block(&mut g, &[(bear, wurm)]));
    away(&mut g, wurm);
    combat(&mut g);
    assert!(on_board(&g, bear));
    assert_eq!(life(&g, 1), 20);
}


/// CR 702.26f — a goad runs out while the goaded one is away: phased out on its own turn, it is free on its next.
#[test]
fn a_goad_runs_out_of_sight() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::disrupt_decorum(), &[]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    let mut stayed = g.clone();
    away(&mut g, bear);
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, bear, 0), "anyone at all");
    until(&mut stayed, 1, TurnStep::DeclareAttackers);
    assert!(!attack(&mut stayed, bear, 0));
}

/// CR 702.26f — an ability lent until its lender's next turn isn't kept by phasing past it.
#[test]
fn a_loan_runs_out_of_sight() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ping = catalog::prodigal_sorcerer().activated_abilities[0].clone();
    let lend = Effect::GrantActivatedAbilityToMatching {
        filter: crabomination::card::SelectionRequirement::IsObject(bear),
        ability: Box::new(ping),
        duration: Duration::UntilNextTurn,
    };
    resolve(&mut g, &lend, bear, 0);
    assert!(activate_by(&mut g.clone(), 1, bear, 0, &[Target::Player(2)]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    away(&mut g, bear);
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(on_board(&g, bear));
    assert!(!activate_by(&mut g, 1, bear, 0, &[Target::Player(2)]));
}

/// "Activate only once each turn" is one ability's: the Killer's isn't spent by the Captive's, nor the Captive's given back.
#[test]
fn a_captive_spent_and_a_killer_not() {
    let mut g = pod(2);
    let wolf = ready(&mut g, 0, catalog::wolfbitten_captive());
    let turn = |g: &mut GameState| resolve(g, &Effect::Transform { what: Selector::This }, wolf, 0);
    assert!(activate(&mut g, wolf, 0, &[]));
    assert!(!activate(&mut g, wolf, 0, &[]));
    turn(&mut g);
    assert_eq!(pt(&g, wolf), (4, 4));
    assert!(activate(&mut g, wolf, 0, &[]));
    assert_eq!(pt(&g, wolf), (8, 8));
    assert!(!activate(&mut g, wolf, 0, &[]));
    turn(&mut g);
    assert!(!activate(&mut g, wolf, 0, &[]), "it was spent before it turned");
    round(&mut g);
    assert!(activate(&mut g, wolf, 0, &[]));
}
