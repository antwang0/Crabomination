//! Judge questions: hands too big and cleanup steps repeated (CR 402.2, 514), worlds, day and night, what untaps and when.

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

/// How many of ten cards seat 0 has once its turn is over.
fn kept(mine: &[Card], theirs: &[Card]) -> usize {
    let mut g = with(2, mine, theirs);
    for _ in 0..10 {
        hand(&mut g, 0, catalog::forest());
    }
    until(&mut g, 1, TurnStep::Upkeep);
    cards(&g, 0)
}

/// CR 402.2, 613.11: what sets and what changes the size of a hand, in timestamp order.
#[test]
fn how_big_a_hand_may_be() {
    assert_eq!(kept(&[], &[]), 7);
    assert_eq!(kept(&[catalog::reliquary_tower], &[]), 10);
    assert_eq!(kept(&[catalog::spellbook], &[]), 10);
    assert_eq!(kept(&[catalog::null_profusion], &[]), 2);
    assert_eq!(kept(&[], &[catalog::cursed_rack]), 7, "no opponent was chosen");
    assert_eq!(kept(&[], &[catalog::gnat_miser]), 6);
    assert_eq!(kept(&[], &[catalog::gnat_miser, catalog::locust_miser]), 4);
    assert_eq!(kept(&[], &[catalog::jin_gitaxias_core_augur]), 0);
    assert_eq!(kept(&[catalog::reliquary_tower], &[catalog::gnat_miser]), 10);
}

/// The later of "no maximum" and "seven less" or "two" has its way (Reliquary Tower's ruling).
#[test]
fn a_tower_and_a_profusion_in_order() {
    assert_eq!(kept(&[catalog::null_profusion, catalog::reliquary_tower], &[]), 10);
    assert_eq!(kept(&[catalog::reliquary_tower, catalog::null_profusion], &[]), 2);
    // "Each opponent's maximum hand size is reduced by one" after "is two".
    let mut g = with(2, &[catalog::null_profusion], &[]);
    ready(&mut g, 1, catalog::gnat_miser());
    for _ in 0..10 {
        hand(&mut g, 0, catalog::forest());
    }
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(cards(&g, 0), 1);
}

/// CR 514.3a: a trigger in the cleanup step gives players priority, and another cleanup step follows: what was pumped then is healed.
#[test]
fn a_second_cleanup() {
    let mut g = with(2, &[], &[catalog::megrim]);
    for _ in 0..9 {
        hand(&mut g, 0, catalog::forest());
    }
    let bear = ready(&mut g, 0, catalog::craw_wurm());
    while g.step != TurnStep::Cleanup || g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
        assert_eq!(g.active_player_idx, 0, "the discards are heard in seat 0's cleanup");
    }
    assert_eq!(g.stack.len(), 2);
    g.priority.player_with_priority = 0;
    announce(&mut g, 0, catalog::giant_growth(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!((life(&g, 0), pt(&g, bear)), (16, (6, 4)));
}

/// CR 704.5k: a second world enchantment sends the first away, whoever has them, and two at once both go.
#[test]
fn one_world_at_a_time() {
    let mut g = with(2, &[], &[]);
    let old = enters(&mut g, 1, catalog::concordant_crossroads());
    let new = enters(&mut g, 0, catalog::nether_void());
    assert_eq!((on_board(&g, old), on_board(&g, new)), (false, true));
}

/// CR 730.2: day and night turn on what the player whose turn ended had cast; a permanent that comes at night is its night face.
#[test]
fn a_night_after_a_quiet_turn() {
    let mut g = pod(2);
    let cathar = enters(&mut g, 0, catalog::village_watch());
    let day = name(&g, cathar);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_ne!(name(&g, cathar), day, "seat 0 cast nothing: night");
    let late = enters(&mut g, 1, catalog::village_watch());
    assert_eq!(name(&g, late), name(&g, cathar));
    g.step = TurnStep::PreCombatMain;
    for _ in 0..2 {
        cast_by(&mut g, 1, catalog::shock(), &[face(0)]);
    }
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!((name(&g, cathar), name(&g, late)), (day, day));
}

/// CR 714.2b, 616: a Vorinclex reads two chapters at once, both of them; an opponent's halves the one to none.
#[test]
fn a_history_read_quickly() {
    let mut g = with(2, &[catalog::vorinclex_monstrous_raider], &[]);
    let story = cast(&mut g, catalog::history_of_benalia(), &[]);
    settle(&mut g);
    assert_eq!((count(&g, story, CounterType::Lore), tokens(&g, 0).len()), (2, 2));
    let mut g = with(2, &[], &[catalog::vorinclex_monstrous_raider]);
    let story = cast(&mut g, catalog::history_of_benalia(), &[]);
    settle(&mut g);
    assert_eq!((count(&g, story, CounterType::Lore), tokens(&g, 0).len()), (0, 0));
}

/// CR 502.3, 613: what is allowed to untap when several rules speak: the least of them.
#[test]
fn an_orb_and_an_orb() {
    let untapped = |mine: &[Card], lands: usize, bears: usize| {
        let mut g = with(2, mine, &[]);
        let mut ids = vec![];
        for _ in 0..lands {
            ids.push(ready(&mut g, 0, catalog::forest()));
        }
        for _ in 0..bears {
            ids.push(ready(&mut g, 0, catalog::grizzly_bears()));
        }
        ids.iter().for_each(|&i| g.battlefield_find_mut(i).unwrap().tapped = true);
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::Upkeep);
        ids.iter().filter(|&&i| !tapped(&g, i)).count()
    };
    assert_eq!(untapped(&[], 4, 2), 6);
    assert_eq!(untapped(&[catalog::winter_orb], 4, 2), 3);
    assert_eq!(untapped(&[catalog::static_orb], 4, 2), 2);
    assert_eq!(untapped(&[catalog::winter_orb, catalog::static_orb], 4, 0), 1);
    assert_eq!(untapped(&[catalog::imi_statue], 4, 2), 6);
    assert_eq!(untapped(&[catalog::rising_waters], 4, 2), 3);
}

/// CR 502.3: "untap all .. you control during each other player's untap step": a Prophet, a Clock, a Liege, each its kind; a stun counter goes instead.
#[test]
fn untapped_out_of_turn() {
    for (def, tapper, up) in [
        (catalog::prophet_of_kruphix as Card, catalog::grizzly_bears as Card, true),
        (catalog::prophet_of_kruphix, catalog::forest, true),
        (catalog::prophet_of_kruphix, catalog::sol_ring, false),
        (catalog::unwinding_clock, catalog::sol_ring, true),
        (catalog::unwinding_clock, catalog::forest, false),
        (catalog::murkfiend_liege, catalog::grizzly_bears, true),
        (catalog::murkfiend_liege, catalog::hill_giant, false),
        (catalog::seedborn_muse, catalog::sol_ring, true),
    ] {
        let mut g = with(2, &[def], &[]);
        let id = ready(&mut g, 0, tapper());
        g.battlefield_find_mut(id).unwrap().tapped = true;
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!(!tapped(&g, id), up, "{} and {}", def().name, tapper().name);
    }
    let mut g = with(2, &[catalog::seedborn_muse], &[]);
    let id = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(id).unwrap().tapped = true;
    put(&mut g, id, CounterType::Stun, 1);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!((tapped(&g, id), count(&g, id, CounterType::Stun)), (true, 0));
}

/// CR 500.5: mana kept: green by an Omnath, all of it by an Upwelling, made colorless by a Kruphix.
#[test]
fn mana_that_stays() {
    use crabomination::mana::Color;
    for (def, green, red, grey) in [
        (catalog::omnath_locus_of_mana as Card, 2, 0, 0),
        (catalog::upwelling, 2, 1, 0),
        (catalog::kruphix_god_of_horizons, 0, 0, 3),
        (catalog::horizon_stone, 0, 0, 3),
        (catalog::leyline_tyrant, 0, 1, 0),
    ] {
        let mut g = with(2, &[def], &[]);
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::Green, 2);
        g.players[0].mana_pool.add(Color::Red, 1);
        until(&mut g, 0, TurnStep::PostCombatMain);
        let pool = &g.players[0].mana_pool;
        assert_eq!((pool.amount(Color::Green), pool.amount(Color::Red), pool.floating()), (green, red, green + red + grey), "{}", def().name);
    }
}

/// CR 704.5g: damage stays marked: a 5/5 with four damage that becomes a 2/2, or loses its Anthem, dies.
#[test]
fn damage_waits() {
    let mut g = with(2, &[catalog::glorious_anthem], &[]);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    cast(&mut g, catalog::shock(), &[perm(angel)]);
    cast(&mut g, catalog::shock(), &[perm(angel)]);
    settle(&mut g);
    assert!(on_board(&g, angel));
    let anthem = of_name(&g, "Glorious Anthem")[0];
    destroy(&mut g, anthem);
    assert!(!on_board(&g, angel));
}

/// CR 508.1, 118.9: extra combats: an Aggravated Assault after a Sword untaps creatures; a main phase follows each.
#[test]
fn an_assault_with_lands() {
    let mut g = with(2, &[catalog::aggravated_assault], &[]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let rage = of_name(&g, "Aggravated Assault")[0];
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert!(tapped(&g, bear));
    assert!(activate(&mut g, rage, 0, &[]));
    assert!(!tapped(&g, bear));
    until(&mut g, 0, TurnStep::BeginCombat);
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!(life(&g, 1), 16);
}

/// CR 107.4, 603.2: lands tapped for mana under a Manabarbs and a Mana Flare: one trigger a tap, not one a mana.
#[test]
fn a_barbed_flare() {
    let mut g = with(2, &[catalog::manabarbs, catalog::mana_flare], &[]);
    let land = ready(&mut g, 0, catalog::forest());
    g.players[0].mana_pool.empty();
    assert!(g.perform_action(GameAction::ActivateAbility { card_id: land, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).is_ok());
    crabomination::game::drain_stack(&mut g);
    assert_eq!((life(&g, 0), g.players[0].mana_pool.floating()), (19, 2));
}
