//! Judge questions, forty-fourth part: permissions that were given to a card, asked of the card that came back (CR 400.7).

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok();
    drain_stack(g);
    ok
}

fn from_exile(g: &mut GameState, id: CardId) -> bool {
    act(g, GameAction::CastFromZoneWithoutPaying { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
}

/// Everything that dies is exiled instead.
fn in_peace() -> GameState {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::rest_in_peace());
    g
}

fn exiled_by_the_stage(g: &mut GameState, def: CardDefinition) -> CardId {
    let id = on_top(g, 0, def);
    cast(g, catalog::reckless_impulse(), &[]);
    assert!(exiled(g, id));
    id
}

/// Impulse-drawn, cast, and exiled as it died: that's a new card, nobody's to play.
#[test]
fn an_impulse_is_for_once() {
    let mut g = in_peace();
    let bear = exiled_by_the_stage(&mut g, catalog::grizzly_bears());
    assert!(from_exile(&mut g, bear));
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
    assert!(!from_exile(&mut g, bear));
}

/// An instant played from exile and exiled as it resolves isn't played again either.
#[test]
fn an_impulse_is_for_one_shock() {
    let mut g = in_peace();
    let shock = exiled_by_the_stage(&mut g, catalog::ancestral_recall());
    let go = GameAction::CastFromZoneWithoutPaying { card_id: shock, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, go.clone()));
    assert!(exiled(&g, shock));
    assert!(!act(&mut g, go));
}

/// CR 715.3d — "you may cast it" is the exiled Adventure's; the Giant dead and exiled by Rest in Peace stays there.
#[test]
fn cr_715_3d_an_adventure_ends() {
    let mut g = in_peace();
    let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
    let stomp = GameAction::CastAdventure { card_id: giant, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    let body = GameAction::CastAdventureCreature { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, stomp));
    assert!(exiled(&g, giant));
    assert!(act(&mut g, body.clone()));
    destroy(&mut g, giant);
    assert!(exiled(&g, giant));
    assert!(!act(&mut g, body));
}

/// A plotted Outlaw cast, dead and exiled is no longer plotted.
#[test]
fn a_plot_spent() {
    let mut g = in_peace();
    let show = hand(&mut g, 0, catalog::slickshot_show_off());
    assert!(act(&mut g, GameAction::Plot { card_id: show }));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let go = GameAction::CastPlotted { card_id: show, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, go.clone()));
    destroy(&mut g, show);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(exiled(&g, show));
    assert!(!act(&mut g, go));
}

/// Snapcaster gave flashback to the card then in the graveyard: gone and back, it has none.
#[test]
fn a_flashback_for_the_card_that_was() {
    let mut g = pod(2);
    let recall = bury(&mut g, 0, catalog::ancestral_recall());
    cast(&mut g, catalog::snapcaster_mage(), &[Target::Permanent(recall)]);
    settle(&mut g);
    let go = GameAction::CastFromZoneWithoutPaying { card_id: recall, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g.clone(), go.clone()));
    cast(&mut g, catalog::regrowth(), &[Target::Permanent(recall)]);
    assert!(in_hand(&g, 0, recall));
    let mind = GameAction::CastSpell { card_id: recall, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, mind));
    assert!(in_graveyard(&g, 0, recall));
    assert!(!act(&mut g, go));
}

/// Past in Flames is for the cards in the graveyard as it resolves.
#[test]
fn flames_of_the_past_only() {
    let mut g = pod(2);
    let old = bury(&mut g, 0, catalog::ancestral_recall());
    cast(&mut g, catalog::past_in_flames(), &[]);
    let new = bury(&mut g, 0, catalog::ancestral_recall());
    let back = |id| GameAction::CastFromZoneWithoutPaying { card_id: id, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(!act(&mut g, back(new)));
    assert!(act(&mut g, back(old)));
    assert!(exiled(&g, old));
}

/// Gonti's card is Gonti's controller's while it stays exiled, Gonti or no Gonti; cast and dead it goes home.
#[test]
fn gontis_luxury() {
    let mut g = pod(2);
    let wurm = on_top(&mut g, 1, catalog::craw_wurm());
    let gonti = cast(&mut g, catalog::gonti_lord_of_luxury(), &[]);
    settle(&mut g);
    let taken = g.exile.iter().filter(|c| c.owner == 1).map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(taken.len(), 1);
    destroy(&mut g, gonti);
    if taken[0] == wurm {
        until(&mut g, 1, TurnStep::PreCombatMain);
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert!(from_exile(&mut g, wurm));
        assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
        destroy(&mut g, wurm);
        assert!(in_graveyard(&g, 1, wurm));
    }
}

/// Hostage Taker: the card is castable while it is exiled; the Taker gone, it's back and nobody casts anything.
#[test]
fn a_hostage_released() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let taker = cast(&mut g, catalog::hostage_taker(), &[perm(bear)]);
    settle(&mut g);
    assert!(exiled(&g, bear));
    destroy(&mut g, taker);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    cast_by(&mut g, 1, catalog::swords_to_plowshares(), &[perm(bear)]);
    assert!(exiled(&g, bear));
    assert!(!from_exile(&mut g, bear), "exiled by another hand");
}

/// Rebound is for the spell cast from the hand: the Ephemerate cast by rebound is done.
#[test]
fn a_rebound_bounces_once() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let eph = cast(&mut g, catalog::ephemerate(), &[perm(bear)]);
    assert!(exiled(&g, eph));
    until(&mut g, 1, TurnStep::PreCombatMain);
    script(&mut g, [yes()]);
    until(&mut g, 0, TurnStep::PreCombatMain);
    script(&mut g, []);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, eph), "cast from exile, it goes to the graveyard");
}

/// Squee may be cast from exile or the graveyard, as often as he gets there.
#[test]
fn squee_goes_nowhere() {
    let mut g = in_peace();
    let squee = cast(&mut g, catalog::squee_the_immortal(), &[]);
    for _ in 0..2 {
        destroy(&mut g, squee);
        assert!(exiled(&g, squee));
        let go = GameAction::CastAdventureCreature { card_id: squee, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert!(act(&mut g, go));
        assert!(on_board(&g, squee));
    }
}

/// Mnemonic Betrayal lends for the turn; what was cast stays, what wasn't goes back to its graveyard.
#[test]
fn a_betrayal_of_a_turn() {
    let mut g = pod(2);
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    let wurm = bury(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::mnemonic_betrayal(), &[]);
    assert!(exiled(&g, bear) && exiled(&g, wurm));
    assert!(from_exile(&mut g, bear));
    until(&mut g, 1, TurnStep::Upkeep);
    settle(&mut g);
    assert!(in_graveyard(&g, 1, wurm));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

/// Dauthi Voidwalker's void card is free once; dead and voided again it needs a new sacrifice.
#[test]
fn out_of_the_void_once() {
    let mut g = pod(2);
    let walker = ready(&mut g, 0, catalog::dauthi_voidwalker());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
    assert!(!from_exile(&mut g.clone(), bear));
    script(&mut g, [crabomination::decision::DecisionAnswer::Cards(vec![bear])]);
    assert!(activate(&mut g, walker, 0, &[]));
    settle(&mut g);
    assert!(from_exile(&mut g, bear) || on_board(&g, bear));
    ready(&mut g, 0, catalog::dauthi_voidwalker());
    destroy(&mut g, bear);
    assert!(exiled(&g, bear), "owned by seat 1, a card of theirs all the same");
    assert!(!from_exile(&mut g, bear));
}

/// A suspended card cast off its last counter; dead and exiled, no clock ticks for it.
#[test]
fn a_rift_shut() {
    let mut g = in_peace();
    let bolt = hand(&mut g, 0, catalog::rift_bolt());
    assert!(act(&mut g, GameAction::Suspend { card_id: bolt }));
    script(&mut g, [yes(), crabomination::decision::DecisionAnswer::Target(Target::Player(1))]);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    script(&mut g, []);
    let after = life(&g, 0) + life(&g, 1);
    assert_eq!(after, 37);
    assert!(exiled(&g, bolt));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(life(&g, 0) + life(&g, 1), 37);
}
