//! Judge questions: steps and turns skipped, added and ended (CR 500.7-500.11, 614.10, 724), and who wins when.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CounterType};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::GameState;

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

/// The seats whose turns begin, in order, from now on.
fn turns(g: &mut GameState, n: usize) -> Vec<usize> {
    let mut out = vec![];
    let mut turn = g.turn_number;
    while out.len() < n && !g.is_game_over() {
        if g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
        if g.turn_number != turn {
            turn = g.turn_number;
            out.push(g.active_player_idx);
        }
    }
    out
}

/// CR 614.10: a skipped upkeep has no triggers, no echo and no suspended card's countdown.
#[test]
fn an_eon_without_upkeeps() {
    let mut g = with(2, &[catalog::eon_hub, catalog::phyrexian_arena], &[]);
    let was = (cards(&g, 0), life(&g, 0));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((cards(&g, 0), life(&g, 0)), (was.0 + 1, was.1));
}

/// CR 614.10, 500.8: a Necropotence skips the draw step a Second Sun adds, not the untap and the upkeep.
#[test]
fn a_second_sun_without_a_draw() {
    let mut g = with(2, &[catalog::sphinx_of_the_second_sun, catalog::necropotence, catalog::howling_mine, catalog::fountain_of_renewal], &[]);
    let land = ready(&mut g, 0, catalog::forest());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    let (was, had) = (life(&g, 0), cards(&g, 0));
    until(&mut g, 0, TurnStep::PostCombatMain);
    until(&mut g, 0, TurnStep::End);
    assert_eq!((life(&g, 0) - was, cards(&g, 0) - had, tapped(&g, land)), (1, 0, false));
}

/// CR 500.7: extra turns stack last in, first out, and "skip your next turn" eats the first of them.
#[test]
fn a_meditation_before_a_warp() {
    let mut g = pod(2);
    cast(&mut g, catalog::time_warp(), &[face(0)]);
    cast(&mut g, catalog::meditate(), &[]);
    assert_eq!(turns(&mut g, 2), [1, 0]);
    let mut g = pod(3);
    cast(&mut g, catalog::time_stretch(), &[face(0)]);
    assert_eq!(turns(&mut g, 4), [0, 0, 1, 2]);
    // A Medomai takes no part in the turn it earned.
    let mut g = with(2, &[catalog::medomai_the_ageless], &[]);
    let owl = of_name(&g, "Medomai the Ageless")[0];
    fight_out(&mut g, &[(owl, 1)], &[]);
    assert_eq!(turns(&mut g, 1), [0]);
    assert!(!attack(&mut g, owl, 1));
}

/// CR 724.1: the turn ended with "you lose the game" on the stack: the loss is exiled with it.
#[test]
fn a_fortune_that_was_not_final() {
    let mut g = with(2, &[catalog::sundial_of_the_infinite], &[]);
    let dial = of_name(&g, "Sundial of the Infinite")[0];
    cast(&mut g, catalog::final_fortune(), &[]);
    assert_eq!(turns(&mut g, 1), [0]);
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1);
    g.battlefield_find_mut(dial).unwrap().tapped = false;
    assert!(activate_by(&mut g, 0, dial, 0, &[]));
    crabomination::game::drain_stack(&mut g);
    assert!(!g.is_game_over() && g.stack.is_empty());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(turns(&mut g, 1), [0]);
    assert!(!g.is_game_over());
}

/// CR 502.1: a turn whose untap step is skipped is a turn: summoning sickness ends, "until your next turn" too.
#[test]
fn a_moment_savored() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    cast(&mut g, catalog::savor_the_moment(), &[]);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(turns(&mut g, 1), [0]);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(tapped(&g, land));
    assert!(attack(&mut g, bear, 1));
}

/// CR 502.1: Stasis: nothing untaps for anyone, and it goes when nobody pays.
#[test]
fn a_stasis_for_everyone() {
    let mut g = with(2, &[catalog::stasis], &[]);
    let theirs = ready(&mut g, 1, catalog::forest());
    g.battlefield_find_mut(theirs).unwrap().tapped = true;
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, theirs));
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(named(&g, "Stasis"), 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, theirs));
}

/// CR 505.1, 506.1: two extra combats on one attack trigger: the second attack of an Aurelia adds none.
#[test]
fn an_aurelia_attacks_twice() {
    let mut g = with(2, &[catalog::aurelia_the_warleader], &[]);
    let angel = of_name(&g, "Aurelia, the Warleader")[0];
    assert!(attack(&mut g, angel, 1));
    until(&mut g, 0, TurnStep::EndCombat);
    until(&mut g, 0, TurnStep::BeginCombat);
    assert!(!tapped(&g, angel));
    assert!(attack(&mut g, angel, 1));
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(life(&g, 1), 14);
}

/// CR 510, 500.8: a Hub's owner with a Haze has no upkeep at all to add one to.
#[test]
fn a_haze_over_a_hub() {
    let mut g = with(2, &[catalog::eon_hub, catalog::fountain_of_renewal], &[]);
    cast(&mut g, catalog::paradox_haze(), &[face(0)]);
    let was = life(&g, 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(life(&g, 0), was);
    let hub = of_name(&g, "Eon Hub")[0];
    destroy(&mut g, hub);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(life(&g, 0), was + 2);
}

/// CR 724.1c: a turn ended in combat: attackers are gone from it, "at end of combat" and "at the next end step" wait.
#[test]
fn an_end_to_a_combat() {
    let mut g = with(2, &[catalog::sundial_of_the_infinite], &[]);
    let dial = of_name(&g, "Sundial of the Infinite")[0];
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    assert!(attack(&mut g, bear, 1));
    assert!(activate_by(&mut g, 0, dial, 0, &[]));
    crabomination::game::drain_stack(&mut g);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!((life(&g, 1), pt(&g, bear)), (20, (2, 2)));
}

/// CR 104.2b: "you win the game" at the upkeep, asked again as it resolves; and not while an Abyssal Persecutor stands.
#[test]
fn who_wins_at_the_upkeep() {
    let wins = |mine: &[Card], prepare: fn(&mut GameState)| {
        let mut g = with(2, mine, &[]);
        prepare(&mut g);
        upkeep(&mut g, 0);
        settle(&mut g);
        g.is_game_over()
    };
    let rich = |g: &mut GameState| g.players[0].life = 50;
    assert!(wins(&[catalog::felidar_sovereign], rich));
    assert!(wins(&[catalog::test_of_endurance], rich));
    assert!(!wins(&[catalog::felidar_sovereign, catalog::abyssal_persecutor], rich));
    assert!(!wins(&[catalog::felidar_sovereign], |_| {}));
    let herd = |g: &mut GameState| {
        for _ in 0..20 {
            ready(g, 0, catalog::memnite());
        }
    };
    assert!(wins(&[catalog::epic_struggle], herd));
    // Eight artifacts of one name.
    assert!(wins(&[catalog::mechanized_production], |g| {
        let ring = ready(g, 0, catalog::sol_ring());
        let art = of_name(g, "Mechanized Production")[0];
        g.battlefield_find_mut(art).unwrap().attached_to = Some(ring);
        for _ in 0..6 {
            ready(g, 0, catalog::sol_ring());
        }
    }));
}

/// CR 122.1, 603.4: counters that win: a Helix Pinnacle at a hundred, a Simic Ascendancy at twenty.
#[test]
fn a_pinnacle_reached() {
    for (def, kind, n, want) in [
        (catalog::helix_pinnacle(), CounterType::Tower, 100, true),
        (catalog::helix_pinnacle(), CounterType::Tower, 99, false),
        (catalog::simic_ascendancy(), CounterType::Growth, 20, true),
        (catalog::azors_elocutors(), CounterType::Filibuster, 4, true),
        (catalog::azors_elocutors(), CounterType::Filibuster, 3, false),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        put(&mut g, id, kind, n);
        upkeep(&mut g, 0);
        settle(&mut g);
        assert_eq!(g.is_game_over(), want, "{name} at {n}");
    }
}

/// CR 726, 500.7: a Lighthouse Chronologist takes a turn after each other player's, and none after its own.
#[test]
fn a_lighthouse_between_turns() {
    let mut g = with(3, &[catalog::lighthouse_chronologist], &[]);
    let tower = of_name(&g, "Lighthouse Chronologist")[0];
    put(&mut g, tower, CounterType::Level, 7);
    assert_eq!(turns(&mut g, 4), [1, 0, 2, 0]);
}

/// CR 614.10a: a Time Vault untaps for the turn it skips.
#[test]
fn a_vault_of_time() {
    let mut g = with(2, &[catalog::time_vault], &[]);
    let vault = of_name(&g, "Time Vault")[0];
    g.battlefield_find_mut(vault).unwrap().tapped = false;
    assert!(activate(&mut g, vault, 0, &[]));
    assert_eq!(turns(&mut g, 1), [0]);
    assert!(tapped(&g, vault), "it doesn't untap in the untap step");
}
