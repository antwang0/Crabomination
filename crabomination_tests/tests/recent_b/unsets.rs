//! `decks::unsets_a` — what was left of the un-sets that a rule carries.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::{GameAction, Target, TurnStep, drain_stack};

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

#[test]
fn chandra_counts_her_gremlins() {
    let mut g = pod(2);
    let chandra = ready(&mut g, 0, catalog::chandra_gremlin_wrangler());
    let walk = catalog::chandra_gremlin_wrangler().loyalty_abilities;
    resolve(&mut g, &walk[0].effect, chandra, 0);
    resolve(&mut g, &walk[0].effect, chandra, 0);
    let had = life(&g, 1);
    g.priority.player_with_priority = 0;
    let shot = GameAction::ActivateLoyaltyAbility { card_id: chandra, ability_index: 1, target: Some(Target::Player(1)), x_value: None };
    g.perform_action(shot).unwrap();
    drain_stack(&mut g);
    assert_eq!((tokens(&g, 0).len(), life(&g, 1)), (2, had - 2));
}

#[test]
fn nira_turns_a_loss_into_five_life() {
    let mut g = pod(2);
    for _ in 0..4 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    enters(&mut g, 0, catalog::nira_hellkite_duelist());
    g.players[0].life = 2;
    let had = g.players[0].hand.len();
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!((life(&g, 0), g.players[0].hand.len()), (5, had + 3));
}

#[test]
fn form_of_the_squirrel_is_you() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::form_of_the_squirrel());
    let you = tokens(&g, 0)[0];
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::grizzly_bears(), &[]) && !legal(&g, catalog::lightning_bolt(), &[perm(bear)]));
    destroy(&mut g, you);
    assert!(!g.players[0].is_alive());
}

#[test]
fn jalum_grifter_plays_the_odds() {
    // Found one time in three, he goes; else what he aimed at does.
    let gone = |seed: u64| {
        let mut g = pod(2);
        g.rng.reseed(seed);
        for _ in 0..2 {
            ready(&mut g, 0, catalog::mountain());
        }
        let jalum = ready(&mut g, 0, catalog::jalum_grifter());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        assert!(activate(&mut g, jalum, 0, &[perm(bear)]));
        assert_ne!(on_board(&g, jalum), on_board(&g, bear));
        !on_board(&g, jalum)
    };
    let found = (0..30).filter(|&s| gone(s)).count();
    assert!((3..20).contains(&found), "{found}");
}

/// Take the High Ground and Point to the Scoreboard do what they say, and are gone for good.
#[test]
fn unknown_event_team_spells() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let id = cast(&mut g, catalog::take_the_high_ground(), &[perm(mine), perm(theirs)]);
    assert!(!on_board(&g, theirs) && exiled(&g, id));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::point_to_the_scoreboard(), &[perm(bear)]), "untapped");
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    let id = cast(&mut g, catalog::point_to_the_scoreboard(), &[perm(bear)]);
    assert!(in_hand(&g, 1, bear) && exiled(&g, id));
}

/// Alesha, Who Makes History brings a small creature back twice, attacking the second time.
#[test]
fn alesha_who_makes_history_returns_them() {
    let mut g = pod(2);
    let bears = [bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::elvish_mystic())];
    let alesha = cast(&mut g, catalog::alesha_who_makes_history(), &[]);
    let back = |g: &crabomination::game::GameState| bears.iter().filter(|b| on_board(g, **b)).count();
    assert_eq!(back(&g), 1);
    g.clear_sickness(alesha);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, alesha, 1));
    assert_eq!((back(&g), g.attacking().len()), (2, 2));
}

/// Auspicious Aquarium: +2/+2, and a win with twelve different sea creatures and no Brushwagg.
#[test]
fn auspicious_aquarium_fills_up() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::auspicious_aquarium());
    let merfolk = ready(&mut g, 0, catalog::merfolk_of_the_pearl_trident());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!((pt(&g, merfolk), pt(&g, bear)), ((3, 3), (2, 2)));
    upkeep(&mut g, 0);
    assert!(g.game_over.is_none());
    for i in 0..11 {
        let mut fish = catalog::merfolk_of_the_pearl_trident();
        fish.name = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K"][i];
        ready(&mut g, 0, fish);
    }
    upkeep(&mut g, 0);
    assert!(g.game_over.is_some());
}

/// The Archenemy's Charm: the third scheme destroys, and pays its toughness.
#[test]
fn the_archenemys_charm_is_three_schemes() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let charm = hand(&mut g, 0, catalog::the_archenemys_charm());
    let before = life(&g, 0);
    assert!(cast_x(&mut g, charm, &[perm(giant)], None, Some(2)));
    assert!(!on_board(&g, giant));
    assert_eq!(life(&g, 0), before + 3);
}
