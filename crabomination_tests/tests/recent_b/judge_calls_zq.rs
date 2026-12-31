//! Judge questions, forty-third part: a blinked permanent has done nothing, promised nothing and owes nothing (CR 400.7).

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn blink(g: &mut GameState, seat: usize, id: CardId) {
    cast_by(g, seat, catalog::cloudshift(), &[perm(id)]);
    settle(g);
    assert!(on_board(g, id));
}

/// Sengir Vampire hears the bear it bit die; blinked first, it never bit it.
#[test]
fn a_sengir_that_never_bit() {
    let mut g = pod(2);
    let sengir = ready(&mut g, 0, catalog::sengir_vampire());
    let wurm = ready(&mut g, 1, catalog::indomitable_ancients());
    until(&mut g, 1, TurnStep::DeclareAttackers);
    fight_out(&mut g, &[(wurm, 0)], &[(sengir, wurm)]);
    assert!(on_board(&g, sengir) && on_board(&g, wurm));
    let mut fed = g.clone();
    destroy(&mut fed, wurm);
    assert_eq!(count(&fed, sengir, CounterType::PlusOnePlusOne), 1);
    blink(&mut g, 0, sengir);
    destroy(&mut g, wurm);
    assert_eq!(count(&g, sengir, CounterType::PlusOnePlusOne), 0);
}

/// Whirling Dervish dealt damage to an opponent this turn; the one that came back didn't.
#[test]
fn a_dervish_at_rest() {
    let mut g = pod(2);
    let dervish = ready(&mut g, 0, catalog::whirling_dervish());
    fight_out(&mut g, &[(dervish, 1)], &[]);
    let mut blinked = g.clone();
    until(&mut g, 0, TurnStep::End);
    settle(&mut g);
    assert_eq!(count(&g, dervish, CounterType::PlusOnePlusOne), 1);
    blink(&mut blinked, 0, dervish);
    until(&mut blinked, 0, TurnStep::End);
    settle(&mut blinked);
    assert_eq!(count(&blinked, dervish, CounterType::PlusOnePlusOne), 0);
}

/// Reciprocate and Avenging Arrow want the creature that did it.
#[test]
fn no_vengeance_on_the_innocent() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(bear, 1)], &[]);
    until(&mut g, 0, TurnStep::PostCombatMain);
    g.players[1].hand.clear();
    let aims = |g: &GameState, spell: crabomination::card::CardDefinition| {
        let mut g = g.clone();
        flood(&mut g, 1);
        let card_id = hand(&mut g, 1, spell);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(aims(&g, catalog::reciprocate()) && aims(&g, catalog::avenging_arrow()));
    blink(&mut g, 0, bear);
    assert!(!aims(&g, catalog::reciprocate()) && !aims(&g, catalog::avenging_arrow()));
}

/// Karador, once during each of your turns: a new Karador, a new once.
#[test]
fn karador_calls_again() {
    let mut g = pod(2);
    let karador = ready(&mut g, 0, catalog::karador_ghost_chieftain());
    let dead = [0, 1, 2].map(|_| bury(&mut g, 0, catalog::grizzly_bears()));
    let call = |g: &mut GameState, id: CardId| {
        flood(g, 0);
        g.priority.player_with_priority = 0;
        let cast = |act: GameAction, g: &mut GameState| g.perform_action(act).is_ok();
        let ok = cast(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }, g)
            || cast(GameAction::CastFlashback { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }, g);
        drain_stack(g);
        ok
    };
    assert!(call(&mut g, dead[0]));
    assert!(!call(&mut g, dead[1]));
    blink(&mut g, 0, karador);
    assert!(call(&mut g, dead[1]));
    assert!(!call(&mut g, dead[2]));
}

/// Gideon's lure is Gideon's: blinked, nobody has to attack him.
#[test]
fn a_gideon_out_of_mind() {
    let mut g = pod(2);
    let gideon = walker(&mut g, 0, catalog::gideon_jura(), 6);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(loyalty(&mut g, gideon, 0, Some(Target::Player(1))));
    let mut away = g.clone();
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(!attack(&mut g, bear, 0));
    away.remove_from_battlefield_to_exile(gideon);
    let back = crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false };
    let mv = crabomination::effect::Effect::Move { what: crabomination::effect::Selector::This, to: back };
    resolve(&mut away, &mv, gideon, 0);
    assert!(on_board(&away, gideon));
    until(&mut away, 1, TurnStep::DeclareAttackers);
    assert!(attack(&mut away, bear, 0));
}

/// Dark Sphere named the bear; the blinked bear hits for all of it.
#[test]
fn a_sphere_of_the_wrong_bear() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let sphere = ready(&mut g, 0, catalog::dark_sphere());
    until(&mut g, 1, TurnStep::PreCombatMain);
    script(&mut g, [DecisionAnswer::Target(perm(bear)), DecisionAnswer::Cards(vec![bear])]);
    assert!(activate_by(&mut g, 0, sphere, 0, &[]));
    settle(&mut g);
    script(&mut g, []);
    let mut blinked = g.clone();
    fight_out(&mut g, &[(bear, 0)], &[]);
    assert_eq!(life(&g, 0), 19);
    blink(&mut blinked, 1, bear);
    blinked.battlefield_find_mut(bear).unwrap().summoning_sick = false;
    fight_out(&mut blinked, &[(bear, 0)], &[]);
    assert_eq!(life(&blinked, 0), 18);
}
