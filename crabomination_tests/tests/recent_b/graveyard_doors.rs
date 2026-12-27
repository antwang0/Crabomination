//! "Entered from a graveyard or was cast from one" by every way out of there: Celes, Rune Knight counts them.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn celes() -> (GameState, CardId) {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::celes_rune_knight());
    (g, id)
}

fn seen(g: &GameState, celes: CardId) -> u32 {
    count(g, celes, CounterType::PlusOnePlusOne)
}

fn act(g: &mut GameState, action: GameAction) {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(action).unwrap_or_else(|e| panic!("{e:?} {:?}", g.battlefield.iter().map(|c| c.definition.name).collect::<Vec<_>>()));
    drain_stack(g);
}

fn plain(card_id: CardId) -> GameAction {
    GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }
}

#[test]
fn a_creature_cast_from_the_graveyard() {
    let escape = |g: &mut GameState, card_id: CardId| {
        let exile_cards = (0..8).map(|_| bury(g, 0, catalog::island())).collect();
        act(g, GameAction::CastEscape { card_id, exile_cards, target: None, additional_targets: vec![], mode: None, x_value: None });
    };
    let disturb = |g: &mut GameState, card_id: CardId| {
        act(g, GameAction::CastDisturb { card_id, target: None, additional_targets: vec![] });
    };
    let own = |g: &mut GameState, card_id: CardId| {
        act(g, GameAction::CastFlashback { card_id, target: None, additional_targets: vec![], mode: None, x_value: None });
    };
    let lent = |by: fn() -> CardDefinition| {
        move |g: &mut GameState, id: CardId| {
            ready(g, 0, by());
            act(g, plain(id));
        }
    };
    type Way = Box<dyn Fn(&mut GameState, CardId)>;
    let ways: Vec<(CardDefinition, Way)> = vec![
        (catalog::ox_of_agonas(), Box::new(escape)),
        (catalog::baithook_angler(), Box::new(disturb)),
        (catalog::squee_the_immortal(), Box::new(own)),
        (catalog::grizzly_bears(), Box::new(lent(catalog::muldrotha_the_gravetide))),
        (catalog::grizzly_bears(), Box::new(lent(catalog::karador_ghost_chieftain))),
        (catalog::grizzly_bears(), Box::new(lent(catalog::lurrus_of_the_dream_den))),
        (catalog::grizzly_bears(), Box::new(lent(catalog::serra_paragon))),
    ];
    for (def, way) in ways {
        let name = def.name;
        let (mut g, watcher) = celes();
        let id = bury(&mut g, 0, def);
        way(&mut g, id);
        assert!(on_board(&g, id), "{name}");
        assert_eq!(seen(&g, watcher), 1, "{name}");
    }
}

#[test]
fn a_creature_put_onto_the_battlefield_from_the_graveyard() {
    let spell = |def: fn() -> CardDefinition| move |g: &mut GameState, id: CardId| drop(cast(g, def(), &[perm(id)]));
    type Way = Box<dyn Fn(&mut GameState, CardId)>;
    let own = |g: &mut GameState, id: CardId| assert!(activate(g, id, 0, &[]));
    let ways: Vec<(CardDefinition, Way)> = vec![
        (catalog::grizzly_bears(), Box::new(spell(catalog::reanimate))),
        (catalog::grizzly_bears(), Box::new(spell(catalog::animate_dead))),
        (catalog::reassembling_skeleton(), Box::new(own)),
        (catalog::dregscape_zombie(), Box::new(own)),
        (catalog::hellspark_elemental(), Box::new(own)),
        (catalog::bloodghast(), Box::new(|g: &mut GameState, _| {
            let land = hand(g, 0, catalog::island());
            act(g, GameAction::PlayLand(land));
        })),
        (catalog::grizzly_bears(), Box::new(|g: &mut GameState, _| drop(cast(g, catalog::living_death(), &[])))),
    ];
    for (i, (def, way)) in ways.into_iter().enumerate() {
        let name = def.name;
        let (mut g, watcher) = celes();
        let id = bury(&mut g, 0, def);
        script(&mut g, [yes(), yes()]);
        way(&mut g, id);
        assert!(on_board(&g, id), "{i} {name}");
        if i < 6 {
            assert_eq!(seen(&g, watcher), 1, "{i} {name}");
        }
    }
}

/// CR 400.7: the one that dies and comes straight back entered from the graveyard too.
#[test]
fn a_creature_that_dies_and_comes_back() {
    for (def, trick) in [
        (catalog::kitchen_finks(), None),
        (catalog::young_wolf(), None),
        (catalog::grizzly_bears(), Some(catalog::undying_malice())),
        (catalog::grizzly_bears(), Some(catalog::supernatural_stamina())),
        (catalog::grizzly_bears(), Some(catalog::feign_death())),
    ] {
        let name = (def.name, trick.as_ref().map(|t| t.name));
        let (mut g, watcher) = celes();
        let id = ready(&mut g, 0, def);
        if let Some(trick) = trick {
            cast(&mut g, trick, &[perm(id)]);
        }
        destroy(&mut g, id);
        assert!(on_board(&g, id), "{name:?}");
        assert_eq!(seen(&g, watcher), 1, "{name:?}");
    }
}

/// A creature cast from hand, one reanimated for another player, and a token: none of them.
#[test]
fn what_came_from_elsewhere_is_not_counted() {
    let (mut g, watcher) = celes();
    cast(&mut g, catalog::grizzly_bears(), &[]);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let id = bury(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    let foe = hand(&mut g, 1, catalog::reanimate());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let act = GameAction::CastSpell { card_id: foe, target: Some(Target::Permanent(id)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, id) && g.step == TurnStep::PreCombatMain);
    assert_eq!(seen(&g, watcher), 0);
}
