//! Rows of INCOMPLETE_CARDS, each asked of the card with its own ruling.

use crabomination::card::{CardId, CardType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn take(g: &mut GameState, id: CardId, seat: usize) {
    resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, seat);
}

/// "At the time the ability triggers, determine which creature Celestial Mantle is enchanting."
#[test]
fn a_mantle_moved_in_response() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::hill_giant());
    let mantle = ready(&mut g, 0, catalog::celestial_mantle());
    g.battlefield_find_mut(mantle).unwrap().attached_to = Some(bear);
    let was = [life(&g, 0), life(&g, 1)];
    g.step = TurnStep::DeclareAttackers;
    assert!(attack(&mut g, bear, 1));
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let shift = Effect::Attach { what: Selector::This, to: Selector::ExactObjects(vec![theirs]) };
    let ev = g.resolve_effect(&shift, &crabomination::game::effects::EffectContext::for_ability(mantle, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!([life(&g, 0), life(&g, 1)], [2 * was[0], was[1] - 5]);
}

/// Both gone in response: a token of the artifact as it last was. Either way, eight of a name still win.
#[test]
fn a_production_line_shut_down() {
    for both in [true, false] {
        let mut g = pod(2);
        let ring = ready(&mut g, 0, catalog::sol_ring());
        let line = ready(&mut g, 0, catalog::mechanized_production());
        g.battlefield_find_mut(line).unwrap().attached_to = Some(ring);
        for _ in 0..8 {
            ready(&mut g, 0, catalog::ornithopter());
        }
        g.active_player_idx = 0;
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        assert_eq!(g.stack.len(), 1);
        let gone = if both { vec![ring, line] } else { vec![ring] };
        let ev = g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(gone) }, &crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0)).unwrap();
        g.dispatch_triggers_for_events(&ev);
        g.check_state_based_actions();
        drain_stack(&mut g);
        assert!(!both || tokens(&g, 0).len() == 1);
        assert!(g.is_game_over(), "both {both}");
    }
}

/// "If you didn't choose an opponent when Stalking Leonin entered, you can't pay the cost to activate its last ability."
#[test]
fn a_stolen_leonin_has_no_quarry() {
    for stolen in [false, true] {
        let mut g = pod(3);
        script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
        let cat = enters(&mut g, 0, catalog::stalking_leonin());
        let hunter = if stolen { 2 } else { 0 };
        if stolen {
            take(&mut g, cat, 2);
        }
        let prey = ready(&mut g, 1, catalog::grizzly_bears());
        g.active_player_idx = 1;
        assert!(attack(&mut g, prey, hunter));
        assert_eq!(activate_by(&mut g, hunter, cat, 0, &[perm(prey)]), !stolen, "stolen {stolen}: {}", asked(&g));
        drain_stack(&mut g);
        assert_eq!(exiled(&g, prey), !stolen);
    }
}

/// "Only cares that the second creature was a Zombie at the moment it blocked."
#[test]
fn a_zombie_then_and_now() {
    for (was, is) in [(true, false), (false, true)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let wall = ready(&mut g, 1, if was { catalog::walking_corpse() } else { catalog::hill_giant() });
        assert!(attack(&mut g, bear, 1) && block(&mut g, &[(wall, bear)]));
        let turned = Effect::BecomeCreatureType {
            what: Selector::This,
            creature_types: vec![if is { CreatureType::Zombie } else { CreatureType::Elf }],
            duration: Duration::EndOfTurn,
        };
        resolve(&mut g, &turned, wall, 1);
        assert_eq!(may_cast(&g, 0, catalog::time_to_reflect(), &[perm(bear)]), was, "was {was}, is {is}");
    }
}

/// "You don't choose a card to cast as the ability resolves": one that dies later that turn will do.
#[test]
fn a_dagger_waits_for_the_body() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let dagger = ready(&mut g, 0, catalog::whispersteel_dagger());
    g.battlefield_find_mut(dagger).unwrap().attached_to = Some(bear);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    destroy(&mut g, giant);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastFromZoneWithoutPaying { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).expect("the Giant");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(giant).map(|c| c.controller), Some(0));
    let second = bury(&mut g, 1, catalog::grizzly_bears());
    let again = GameAction::CastFromZoneWithoutPaying { card_id: second, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(again).is_err(), "a creature spell, not two");
}

/// Refraction Trap deals the damage, not the source it was prevented from: its lifelink gains nothing.
#[test]
fn a_trap_refracts_on_its_own() {
    let mut g = pod(2);
    let hawk = ready(&mut g, 1, catalog::vampire_nighthawk());
    let theirs = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Cards(vec![hawk])]);
    cast(&mut g, catalog::refraction_trap(), &[perm(theirs)]);
    g.active_player_idx = 1;
    let was = life(&g, 1);
    assert!(attack(&mut g, hawk, 0));
    combat(&mut g);
    assert_eq!(life(&g, 1), was, "no lifelink");
    assert!(on_board(&g, theirs), "2 damage, and no deathtouch");
    assert_eq!(g.battlefield_find(theirs).unwrap().damage, 2);
}

/// They come back together: each Soul Warden hears the other.
#[test]
fn a_rescue_of_two_at_once() {
    let mut g = pod(2);
    let dead = bury(&mut g, 0, catalog::soul_warden());
    let given = ready(&mut g, 0, catalog::soul_warden());
    cast(&mut g, catalog::rescue_from_the_underworld(), &[perm(dead)]);
    assert!(in_graveyard(&g, 0, given));
    until(&mut g, 1, TurnStep::Upkeep);
    let was = life(&g, 0);
    until(&mut g, 0, TurnStep::Draw);
    assert!(on_board(&g, dead) && on_board(&g, given));
    assert_eq!(life(&g, 0) - was, 2);
}

/// "As long as this Spacecraft isn't a creature": animated by something else, it is one.
#[test]
fn a_bird_of_prey_decloaks() {
    let mut g = pod(2);
    let ship = ready(&mut g, 0, catalog::romulan_bird_of_prey());
    assert!(has(&g, ship, Keyword::Hexproof));
    ready(&mut g, 1, catalog::march_of_the_machines());
    assert!(g.computed_permanent(ship).unwrap().card_types().contains(&CardType::Creature));
    assert!(!has(&g, ship, Keyword::Hexproof));
}

/// Planeswalkers "you control" as the damage would be dealt: one that came later is covered.
#[test]
fn a_comeuppance_for_a_late_walker() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::comeuppance(), &[]);
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 3);
    resolve(&mut g, &Effect::DealDamage { to: Selector::ExactObjects(vec![jace]), amount: Value::Const(2) }, angel, 1);
    assert_eq!(count(&g, jace, crabomination::card::CounterType::Loyalty), 3);
    assert_eq!(g.battlefield_find(angel).unwrap().damage, 2, "it comes up");
}

/// "They haven't already sacrificed a permanent to end the effect this turn."
#[test]
fn a_damping_engine_is_paid_once() {
    let mut g = pod(2);
    let engine = ready(&mut g, 1, catalog::damping_engine());
    for _ in 0..5 {
        ready(&mut g, 0, catalog::forest());
    }
    assert!(!may_cast(&g, 0, catalog::grizzly_bears(), &[]));
    assert!(activate(&mut g, engine, 0, &[]));
    assert!(may_cast(&g, 0, catalog::grizzly_bears(), &[]));
    assert!(!activate(&mut g, engine, 0, &[]), "once a turn");
}

/// "Two cards in your hand drawn this turn": the ones drawn, not the newest that came.
#[test]
fn a_library_knows_what_was_drawn() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::sylvan_library());
    let raised = bury(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    let had = cards(&g, 0);
    g.players[0].wants_ui = true;
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    // With the trigger on the stack, after the turn's draw: no draw itself.
    resolve_now(&mut g, &Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::You) }, raised);
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.submit_decision(yes()).unwrap();
    let q = format!("{:?}", g.pending_decision.as_ref().unwrap().decision);
    assert_eq!(cards(&g, 0), had + 4);
    assert!(!q.contains("Grizzly Bears"), "{q}");
}

/// `effect` with the stack left as it is.
fn resolve_now(g: &mut GameState, effect: &Effect, source: CardId) {
    let ev = g.resolve_effect(effect, &crabomination::game::effects::EffectContext::for_ability(source, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
}
