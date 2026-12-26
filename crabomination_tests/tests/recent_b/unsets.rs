//! `decks::unsets_a` — what was left of the un-sets that a rule carries.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::{Target, TurnStep, drain_stack};

use super::cmdr_kit::*;

#[test]
fn double_header_reads_two_words() {
    let mut g = pod(2);
    let one = ready(&mut g, 1, catalog::ornithopter());
    let two = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::double_header());
    drain_stack(&mut g);
    assert_eq!((on_board(&g, one), on_board(&g, two)), (true, false));
}

#[test]
fn a_temp_lasts_a_die_of_upkeeps() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::temp_of_the_damned());
    drain_stack(&mut g);
    let funk = count(&g, id, CounterType::Funk);
    assert!((1..=6).contains(&funk));
    for left in (0..funk).rev() {
        upkeep(&mut g, 0);
        drain_stack(&mut g);
        assert_eq!(count(&g, id, CounterType::Funk), left);
    }
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, id));
}

#[test]
fn mine_mine_mine_is_everyones() {
    let mut g = pod(2);
    let (deck, held) = (g.players[1].library.len(), cards(&g, 1));
    let id = enters(&mut g, 0, catalog::mine_mine_mine());
    drain_stack(&mut g);
    assert_eq!((g.players[1].library.len(), cards(&g, 1)), (0, held + deck));
    // An empty library loses nobody the game.
    upkeep(&mut g, 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!g.is_game_over());
    destroy(&mut g, id);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 1), 0);
    assert!(g.players[1].library.len() >= deck);
}

#[test]
fn free_for_all_deals_the_creatures_out() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::serra_angel());
    let id = enters(&mut g, 0, catalog::free_for_all());
    drain_stack(&mut g);
    assert!(exiled(&g, mine) && exiled(&g, theirs));
    upkeep(&mut g, 1);
    drain_stack(&mut g);
    let back = if exiled(&g, mine) { theirs } else { mine };
    assert_eq!(g.battlefield_find(back).unwrap().controller, 1);
    destroy(&mut g, id);
    drain_stack(&mut g);
    assert_eq!(g.exile.len(), 0);
    assert!(in_graveyard(&g, 0, mine) || in_graveyard(&g, 1, theirs));
}

#[test]
fn gerrymandering_keeps_the_count() {
    some_stream(|g| {
        let mine: Vec<_> = (0..3).map(|_| ready(g, 0, catalog::forest())).collect();
        ready(g, 1, catalog::island());
        cast(g, catalog::gerrymandering(), &[]);
        let lands = |p| g.battlefield.iter().filter(|c| c.controller == p && c.definition.is_land()).count();
        assert_eq!((lands(0), lands(1)), (3, 1));
        mine.iter().any(|&id| g.battlefield_find(id).unwrap().controller == 1)
    });
}

#[test]
fn team_spirit_is_one_players() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::team_spirit(), &[Target::Player(0)]);
    assert_eq!((pt(&g, a), pt(&g, b)), ((3, 3), (2, 2)));
}

#[test]
fn the_fire_penguin_comes_back() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let curse = cast(&mut g, catalog::curse_of_the_fire_penguin(), &[perm(angel)]);
    assert_eq!((pt(&g, angel), has(&g, angel, Keyword::Flying), has(&g, angel, Keyword::Trample)), ((6, 5), false, true));
    destroy(&mut g, angel);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(curse).and_then(|c| c.attached_to), Some(bear));
}

#[test]
fn greater_morphling_shifts() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::greater_morphling());
    flood(&mut g, 0);
    script(&mut g, [DecisionAnswer::Amount(4)]);
    assert!(activate(&mut g, id, 0, &[]));
    assert!(has(&g, id, Keyword::Shadow));
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, id, 3, &[]));
    assert_eq!(pt(&g, id), (3, 7));
}

#[test]
fn shellephant_is_one_or_the_other() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::shellephant());
    assert_eq!(pt(&g, id), (3, 3));
    script(&mut g, [DecisionAnswer::Amount(0)]);
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (1, 4));
}

#[test]
fn storybook_ride_reads_a_page() {
    // The roll that visits it is what counts it: until one of 2, 5 or 6.
    some_stream(|g| {
        let page = on_top(g, 0, catalog::lightning_bolt());
        let ride = ready(g, 0, catalog::storybook_ride());
        resolve(g, &Effect::RollToVisitAttractions, ride, 0);
        drain_stack(g);
        if !exiled(g, page) {
            return false;
        }
        assert!(g.exile.iter().any(|c| c.id == page && c.may_play_until.is_some()));
        end_step(g, 0);
        drain_stack(g);
        assert_eq!(g.players[0].library.last().map(|c| c.id), Some(page));
        true
    });
}

/// Alpha strike: Jetpack Janitor is before Serra Angel in the alphabet and after Grizzly Bears.
#[test]
fn alpha_strike_reads_the_alphabet() {
    for (foe, lives) in [(catalog::hill_giant(), false), (catalog::savannah_lions(), true)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::jetpack_janitor());
        let foe = ready(&mut g, 1, foe);
        assert!(attack(&mut g, id, 1));
        assert!(block(&mut g, &[(foe, id)]));
        combat(&mut g);
        assert_eq!((on_board(&g, id), on_board(&g, foe)), (lives, false));
    }
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::aardwolfs_advantage(), &[]);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::AlphaStrike)), ((4, 2), true));
}

#[test]
fn champions_of_archery_count_commanders() {
    let mut g = edh(2);
    let id = ready(&mut g, 0, catalog::champions_of_archery());
    assert_eq!(pt(&g, id), (1, 4));
    g.players[0].commanders.push(id);
    assert_eq!(pt(&g, id), (2, 4));
}

#[test]
fn the_fabled_path_gives_landwalk() {
    let mut g = pod(2);
    let path = ready(&mut g, 0, catalog::fabled_path_of_searo_point());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wall = ready(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 1, catalog::forest());
    flood(&mut g, 0);
    assert!(activate(&mut g, path, 1, &[]));
    assert!(attack(&mut g, bear, 1));
    assert!(!block(&mut g, &[(wall, bear)]));
    assert!(catalog::shellephant().subtypes.creature_types.contains(&CreatureType::Turtle));
}
