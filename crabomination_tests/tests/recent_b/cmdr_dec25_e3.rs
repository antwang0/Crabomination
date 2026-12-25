//! Seated cards against their own rulings (two-hundred-twenty-eighth), part 3.

use super::cmdr_kit::*;
use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::{EffectContext, GameEvent, drain_stack};

/// CR 603.4 — "if this card is in your graveyard" is asked again as the trigger resolves.
#[test]
fn graveyard_triggers_need_their_card_still_there() {
    for gone in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        assert!(attack(&mut g, bear, 1));
        for def in [catalog::vengeful_pharaoh(), catalog::bridge_from_below()] {
            let effect = def.triggered_abilities[0].effect.clone();
            let id = if gone { hand(&mut g, 1, def) } else { bury(&mut g, 1, def) };
            g.resolve_effect(&effect, &EffectContext::for_ability(id, 1, Some(perm(bear)))).unwrap();
        }
        assert_eq!(on_board(&g, bear), gone);
        assert_eq!(tokens(&g, 1).len(), usize::from(!gone));
    }
}

/// Evolving Adaptive compares again on resolution: two 2/2s at once are one counter.
#[test]
fn evolving_adaptive_compares_on_resolution() {
    let mut g = pod(2);
    let adaptive = enters(&mut g, 0, catalog::evolving_adaptive());
    let entered = [(); 2].map(|_| GameEvent::PermanentEntered { card_id: ready(&mut g, 0, catalog::grizzly_bears()) });
    g.dispatch_triggers_for_events(&entered);
    drain_stack(&mut g);
    assert_eq!(count(&g, adaptive, CounterType::Oil), 2);
}

/// Evolving Door offers the card it just found, not one an earlier activation left in exile.
#[test]
fn evolving_door_casts_this_find() {
    let mut g = pod(2);
    let door = ready(&mut g, 0, catalog::evolving_door());
    ready(&mut g, 0, catalog::grizzly_bears());
    let old = g.add_card_to_exile(0, catalog::hill_giant());
    g.exile.iter_mut().find(|c| c.id == old).unwrap().exiled_with = Some(door);
    let found = g.add_card_to_library(0, catalog::creeping_trailblazer());
    assert!(activate(&mut g, door, 0, &[]));
    assert!(on_board(&g, found) && exiled(&g, old));
}

/// CR 603.3a — "whenever fortified land …" is the Fortification's: its controller's trigger, whoever has the land.
#[test]
fn a_fortification_owns_its_trigger() {
    for def in [catalog::darksteel_garrison(), catalog::c_a_m_p()] {
        let mut g = pod(2);
        let fort = ready(&mut g, 0, def);
        let forest = ready(&mut g, 1, catalog::forest());
        g.battlefield_find_mut(fort).unwrap().attached_to = Some(forest);
        let [mine, theirs] = [0, 1].map(|seat| ready(&mut g, seat, catalog::grizzly_bears()));
        g.priority.player_with_priority = 1;
        let tap =
            GameAction::ActivateAbility { card_id: forest, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
        g.perform_action(tap).unwrap();
        drain_stack(&mut g);
        assert_eq!((pt(&g, mine), pt(&g, theirs)), ((3, 3), (2, 2)));
    }
}

/// Leonin Bola's ability is the equipped creature's: its controller activates it.
#[test]
fn leonin_bola_arms_the_hosts_controller() {
    let mut g = pod(2);
    let bola = ready(&mut g, 0, catalog::leonin_bola());
    let host = ready(&mut g, 1, catalog::grizzly_bears());
    let victim = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bola).unwrap().attached_to = Some(host);
    g.priority.player_with_priority = 1;
    let throw = GameAction::ActivateAbility {
        card_id: host,
        ability_index: 0,
        target: Some(perm(victim)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    g.perform_action(throw).unwrap();
    drain_stack(&mut g);
    assert!(tapped(&g, host) && tapped(&g, victim));
    assert_eq!(g.battlefield_find(bola).unwrap().attached_to, None);
}

/// CR 700.4 — a creature exiled as it is destroyed didn't die: Kalitas makes no Vampire.
#[test]
fn kalitas_needs_the_creature_to_die() {
    for (peace, vampires) in [(false, 1), (true, 0)] {
        let mut g = pod(2);
        let kalitas = ready(&mut g, 0, catalog::kalitas_bloodchief_of_ghet());
        let victim = ready(&mut g, 1, catalog::serra_angel());
        if peace {
            ready(&mut g, 1, catalog::rest_in_peace());
        }
        assert!(activate(&mut g, kalitas, 0, &[perm(victim)]));
        assert!(!on_board(&g, victim));
        assert_eq!(tokens(&g, 0).len(), vampires);
    }
}

/// CR 603.4 — Vanille asks for {3}{B}{G} only with Fang beside it.
#[test]
fn vanille_asks_nothing_without_fang() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vanille_cheerful_lcie());
    flood(&mut g, 0);
    let full = g.players[0].mana_pool.total();
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.players[0].mana_pool.total(), full);
}

/// Jodah puts "the rest" on the bottom: the legend it found, left uncast, stays in exile.
#[test]
fn jodah_leaves_a_declined_legend_in_exile() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::jodah_the_unifier());
    let lotho = on_top(&mut g, 0, catalog::lotho_corrupt_shirriff());
    let passed = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Bool(false)]);
    cast(&mut g, catalog::zur_the_enchanter(), &[]);
    assert!(exiled(&g, lotho));
    assert_eq!(g.players[0].library.last().map(|c| c.id), Some(passed));
}
