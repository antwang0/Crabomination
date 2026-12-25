//! Targets an opponent chooses, and the last seated cards against their own
//! rulings (two-hundred-twenty-eighth).

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{StackItem, Target};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

/// Activate ability 0 of `id` at `targets` and leave it on the stack.
fn on_stack(g: &mut GameState, id: crabomination::card::CardId, targets: &[Target]) -> bool {
    flood(g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: targets.first().cloned(),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .is_ok()
}

fn stacked_targets(g: &GameState) -> Vec<Target> {
    match g.stack.last().unwrap() {
        StackItem::Spell { target, additional_targets, .. } | StackItem::Trigger { target, additional_targets, .. } => {
            target.iter().chain(additional_targets).cloned().collect()
        }
    }
}

/// CR 601.2c — Arena's second creature is a target chosen as the ability goes on the stack; when it is gone by
/// resolution nobody picks another (CR 608.2b), and the first is still tapped.
#[test]
fn arenas_second_fighter_is_announced() {
    let mut g = pod(2);
    let arena = ready(&mut g, 0, catalog::arena());
    let mine = ready(&mut g, 0, catalog::hill_giant());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(on_stack(&mut g, arena, &[Target::Permanent(mine)]));
    assert_eq!(stacked_targets(&g), [Target::Permanent(mine), Target::Permanent(bear)]);
    g.battlefield.retain(|c| c.id != bear);
    drain_stack(&mut g);
    assert!(g.battlefield_find(mine).unwrap().tapped);
    assert!(!g.battlefield_find(giant).unwrap().tapped);
    assert_eq!(named(&g, "Hill Giant"), 2);
}

/// CR 601.2c — with no creature an opponent could name, the ability can't be activated.
#[test]
fn an_opponents_choice_needs_something_to_choose() {
    for card in [catalog::arena, catalog::magus_of_the_arena, catalog::preacher] {
        for theirs in [false, true] {
            let def = card();
            let mut g = pod(2);
            let mine = ready(&mut g, 0, catalog::hill_giant());
            if theirs {
                ready(&mut g, 1, catalog::grizzly_bears());
            }
            let targets = if def.name == "Preacher" { vec![] } else { vec![Target::Permanent(mine)] };
            let name = def.name;
            let id = ready(&mut g, 0, def);
            assert_eq!(on_stack(&mut g, id, &targets), theirs, "{name}");
        }
    }
}

/// CR 702.11b — the Witches' second target is their controller's to be stopped by hexproof, whoever picks it.
#[test]
fn cuombajj_witches_second_point_obeys_its_controllers_hexproof() {
    let mut g = pod(2);
    let witches = ready(&mut g, 0, catalog::cuombajj_witches());
    let slippery = ready(&mut g, 1, catalog::slippery_bogle());
    let mine = ready(&mut g, 0, catalog::slippery_bogle());
    script(&mut g, [DecisionAnswer::Target(Target::Permanent(slippery)), DecisionAnswer::Target(Target::Permanent(mine))]);
    assert!(on_stack(&mut g, witches, &[Target::Player(1)]));
    let picks = stacked_targets(&g);
    assert_eq!(picks.len(), 2);
    assert_ne!(picks[1], Target::Permanent(slippery));
}

/// A prompting opponent is asked before anyone gets priority, and the answer joins the ability's targets.
#[test]
fn a_person_picks_before_priority() {
    let mut g = pod(3);
    for p in &mut g.players {
        p.wants_ui = true;
    }
    let preacher = ready(&mut g, 0, catalog::preacher());
    ready(&mut g, 1, catalog::grizzly_bears());
    let far = [catalog::grizzly_bears(), catalog::hill_giant()].map(|d| ready(&mut g, 2, d));
    assert!(on_stack(&mut g, preacher, &[]));
    assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 0);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Player(2)))).unwrap();
    assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 2);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(far[1])))).unwrap();
    assert!(g.pending_decision.is_none());
    assert_eq!(stacked_targets(&g), [Target::Permanent(far[1])]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(far[1]).unwrap().controller, 0);
}

/// CR 702.21a — ward hears a target its own controller chose for the opponent's spell.
#[test]
fn ward_hears_an_opponents_choice() {
    let mut g = pod(2);
    let arena = ready(&mut g, 0, catalog::arena());
    let mine = ready(&mut g, 0, catalog::hill_giant());
    ready(&mut g, 1, catalog::waterfall_aerialist());
    assert!(on_stack(&mut g, arena, &[Target::Permanent(mine)]));
    assert_eq!(g.stack.len(), 2);
}

/// Forgotten Ancient moves any number: a share its controller gives the Ancient itself stays.
#[test]
fn forgotten_ancient_may_keep_some_counters() {
    let mut g = pod(2);
    let ancient = ready(&mut g, 0, catalog::forgotten_ancient());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(ancient).unwrap().add_counters(CounterType::PlusOnePlusOne, 5);
    g.players[0].wants_ui = true;
    upkeep(&mut g, 0);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).unwrap();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::DamageDivision(vec![2, 3]))).unwrap();
    let on = |id| count(&g, id, CounterType::PlusOnePlusOne);
    assert_eq!((on(bear), on(ancient)), (2, 3));
}

/// CR 107.1b — "+X/+X, where X is its power" of a creature with negative power is +0/+0, not a shrink.
#[test]
fn a_negative_power_pumps_nothing() {
    for card in [catalog::chameleon_colossus, catalog::yew_spirit] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, card());
        g.battlefield_find_mut(id).unwrap().pump(-6, 0);
        let before = pt(&g, id);
        assert!(before.0 < 0);
        assert!(activate(&mut g, id, 0, &[]), "{}", card().name);
        assert_eq!(pt(&g, id), before, "{}", card().name);
    }
    for card in [catalog::berserk, catalog::xenagos_god_of_revels, catalog::storm_queen_of_wakanda] {
        assert!(format!("{:?}", card()).contains("NonNeg(PowerOf"), "{}", card().name);
    }
}

/// "Tap or untap": a bot leaves an opponent's tapped permanent alone, a person may pick either.
#[test]
fn tap_or_untap_is_a_choice() {
    use crabomination::effect::{Effect, Selector};
    let body = Effect::TapOrUntap { what: Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature) };
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    for id in [mine, theirs] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    resolve(&mut g, &body, mine, 0);
    assert_eq!((tapped(&g, mine), tapped(&g, theirs)), (false, true));
}

/// CR 701.21a — "sacrifice it at the beginning of the next end step" is yours to do, so a creature stolen since stays.
#[test]
fn a_stolen_creature_outlives_its_reanimators_end_step() {
    for stolen in [false, true] {
        let mut g = pod(2);
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, catalog::footsteps_of_the_goryo(), &[perm(bear)]);
        if stolen {
            g.battlefield_find_mut(bear).unwrap().controller = 1;
        }
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, bear), stolen);
    }
}

/// "Gains your choice of flying, deathtouch, or lifelink" is chosen as the ability resolves (CR 608.2d), not announced.
#[test]
fn a_keyword_of_your_choice_is_chosen_on_resolution() {
    use crabomination::card::Keyword;
    for (card, n, keyword) in [
        (catalog::assassin_initiate as fn() -> crabomination::card::CardDefinition, 2, Keyword::Lifelink),
        (catalog::jodahs_avenger, 0, Keyword::DoubleStrike),
        (catalog::urzas_avenger, 1, Keyword::Flying),
    ] {
        let mut g = pod(2);
        g.players[0].wants_ui = true;
        let id = ready(&mut g, 0, card());
        assert!(on_stack(&mut g, id, &[]), "{}", card().name);
        assert!(g.pending_decision.is_none(), "{}: nothing is announced", card().name);
        drain_stack(&mut g);
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Amount(n))).unwrap();
        assert!(has(&g, id, keyword), "{}", card().name);
    }
}
