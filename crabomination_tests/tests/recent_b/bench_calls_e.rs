//! Judge questions, fifty-seventh part: a trigger about a creature that died, or entered, and has become a new object since (CR 400.7, 608.2h).

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

/// Everybody passes: the top of the stack resolves.
fn pass_once(g: &mut GameState) {
    for _ in 0..g.players.len() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// Moves `id` with nothing else happening: whatever is on the stack stays there.
fn quietly(g: &mut GameState, id: CardId, to: ZoneDest) {
    let _ = g.resolve_effect(&Effect::Move { what: Selector::This, to }, &EffectContext::for_ability(id, 0, None)).unwrap();
}

/// `seat`'s side of the board gets it, a new object.
fn raise(g: &mut GameState, id: CardId, seat: usize) {
    quietly(g, id, ZoneDest::Battlefield { controller: PlayerRef::Seat(seat), tapped: false });
    assert_eq!(g.battlefield_find(id).map(|c| c.controller), Some(seat));
}

fn blink(g: &mut GameState, id: CardId, seat: usize) {
    quietly(g, id, ZoneDest::Exile);
    raise(g, id, seat);
}

/// Seat `seat`'s Bears, grown to 5/5, die with `watcher` in play for seat 0; the watcher's trigger waits on the stack.
fn a_death(watcher: CardDefinition, seat: usize) -> (GameState, CardId, CardId) {
    let mut g = pod(2);
    let w = ready(&mut g, 0, watcher);
    let bears = ready(&mut g, seat, catalog::grizzly_bears());
    plus(&mut g, bears, 3);
    script(&mut g, [yes()]);
    announce(&mut g, 0, catalog::murder(), &[perm(bears)]);
    pass_once(&mut g);
    assert!(in_graveyard(&g, seat, bears) && g.stack.len() == 1, "{}", g.stack.len());
    (g, w, bears)
}

#[test]
fn a_proper_burial_of_what_came_back() {
    let (mut g, _, bears) = a_death(catalog::proper_burial(), 0);
    raise(&mut g, bears, 0);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 25);
}

#[test]
fn a_kresh_and_what_came_back() {
    let (mut g, kresh, bears) = a_death(catalog::kresh_the_bloodbraided(), 1);
    raise(&mut g, bears, 0);
    drain_stack(&mut g);
    assert_eq!(count(&g, kresh, CounterType::PlusOnePlusOne), 5);
}

#[test]
fn a_stalking_vengeance_for_what_came_back() {
    let (mut g, _, bears) = a_death(catalog::stalking_vengeance(), 0);
    raise(&mut g, bears, 0);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 15);
}

#[test]
fn a_deaths_presence_for_what_came_back() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::deaths_presence());
    let heir = ready(&mut g, 0, catalog::memnite());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bears, 3);
    announce(&mut g, 0, catalog::murder(), &[perm(bears)]);
    pass_once(&mut g);
    raise(&mut g, bears, 1);
    drain_stack(&mut g);
    assert_eq!(count(&g, heir, CounterType::PlusOnePlusOne), 5);
}

/// The one who had it draws, not the one who has it now.
#[test]
fn a_fecundity_for_what_was_taken() {
    let (mut g, _, bears) = a_death(catalog::fecundity(), 1);
    let had = (cards(&g, 0), cards(&g, 1));
    raise(&mut g, bears, 0);
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (had.0, had.1 + 1));
}

#[test]
fn a_dingus_egg_for_a_land_that_was_taken() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dingus_egg());
    let land = ready(&mut g, 1, catalog::island());
    g.active_player_idx = 0;
    announce(&mut g, 0, catalog::stone_rain(), &[perm(land)]);
    pass_once(&mut g);
    assert!(in_graveyard(&g, 1, land) && g.stack.len() == 1);
    raise(&mut g, land, 0);
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 18));
}

/// Seat `seat`'s Bears enter with `watcher` in play for seat 0, and grow to 5/5 under its trigger.
fn an_arrival(watcher: CardDefinition, seat: usize) -> (GameState, CardId) {
    let mut g = pod(2);
    ready(&mut g, 0, watcher);
    g.active_player_idx = seat;
    script(&mut g, [yes()]);
    let bears = announce(&mut g, seat, catalog::grizzly_bears(), &[]);
    pass_once(&mut g);
    assert!(on_board(&g, bears) && g.stack.len() == 1, "{}", g.stack.len());
    plus(&mut g, bears, 3);
    (g, bears)
}

#[test]
fn a_warstorm_surge_and_a_blink() {
    let (mut g, bears) = an_arrival(catalog::warstorm_surge(), 0);
    blink(&mut g, bears, 0);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 15);
}

#[test]
fn an_angelic_chorus_and_a_blink() {
    let (mut g, bears) = an_arrival(catalog::angelic_chorus(), 0);
    blink(&mut g, bears, 0);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 25);
}

/// "That player" is the one it entered under.
#[test]
fn a_suture_priest_and_a_theft() {
    let (mut g, bears) = an_arrival(catalog::suture_priest(), 1);
    g.battlefield_find_mut(bears).unwrap().controller = 0;
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 19));
}

/// "That creature's controller": the last one it had, with the last power it had.
#[test]
fn a_pandemonium_and_a_bounce() {
    let (mut g, bears) = an_arrival(catalog::pandemonium(), 1);
    quietly(&mut g, bears, ZoneDest::Hand(PlayerRef::OwnerOfMoved));
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (15, 20));
}

/// A countered X spell is still worth its X to a trigger that saw it cast (CR 202.3e, 608.2h).
#[test]
fn a_kaervek_and_a_countered_blaze() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kaervek_the_merciless());
    g.active_player_idx = 1;
    let blaze = announce_x(&mut g, 1, catalog::blaze(), &[Target::Player(0)], Some(4));
    assert_eq!(g.stack.len(), 2);
    announce(&mut g, 0, catalog::counterspell(), &[perm(blaze)]);
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 15));
}

/// Zo-Zu: a borrowed land gone back to its owner's hand was the borrower's.
#[test]
fn a_zo_zu_and_a_borrowed_land() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::zo_zu_the_punisher());
    let land = g.add_card_to_exile(0, catalog::island());
    let enter = Effect::Move { what: Selector::This, to: ZoneDest::Battlefield { controller: PlayerRef::Seat(1), tapped: false } };
    let ev = g.resolve_effect(&enter, &EffectContext::for_ability(land, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    assert_eq!(g.stack.len(), 1);
    quietly(&mut g, land, ZoneDest::Hand(PlayerRef::OwnerOfMoved));
    assert!(in_hand(&g, 0, land));
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 18));
}

/// And one still on the stack.
#[test]
fn a_kaervek_and_a_blaze() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kaervek_the_merciless());
    g.active_player_idx = 1;
    announce_x(&mut g, 1, catalog::blaze(), &[Target::Player(0)], Some(4));
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (16, 15));
}

/// An Adventure half countered was a spell of the half's mana value (CR 715.3b).
#[test]
fn a_kaervek_and_a_countered_adventure() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kaervek_the_merciless());
    let id = hand(&mut g, 1, now(catalog::bonecrusher_giant()));
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let cast = GameAction::CastAdventure { card_id: id, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    announce(&mut g, 0, catalog::counterspell(), &[perm(id)]);
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 18));
}

/// Pain Distributor, Sardian Avenger: an artifact somebody else owned was still "an artifact an opponent controls".
#[test]
fn a_borrowed_artifact_dies() {
    for watcher in [catalog::pain_distributor, catalog::sardian_avenger] {
        let mut g = pod(2);
        ready(&mut g, 0, watcher());
        let ring = ready(&mut g, 0, catalog::sol_ring());
        g.battlefield_find_mut(ring).unwrap().controller = 1;
        destroy(&mut g, ring);
        assert_eq!((life(&g, 0), life(&g, 1)), (20, 19), "{}", watcher().name);
    }
}

/// Immolation Shaman, Burning-Tree Shaman, Harsh Mentor: whoever activated it pays, whoever has the creature by then.
#[test]
fn an_ability_of_a_creature_since_stolen() {
    for (watcher, hurt) in [(catalog::immolation_shaman as fn() -> CardDefinition, 1), (catalog::burning_tree_shaman, 1), (catalog::harsh_mentor, 2)] {
        let mut g = pod(2);
        ready(&mut g, 0, watcher());
        let tim = ready(&mut g, 1, catalog::prodigal_sorcerer());
        assert!(activate_by(&mut g, 1, tim, 0, &[Target::Player(0)]));
        g.battlefield_find_mut(tim).unwrap().controller = 0;
        drain_stack(&mut g);
        assert_eq!((life(&g, 0), life(&g, 1)), (19, 20 - hurt), "{}", watcher().name);
    }
}

/// "That player" of a land that entered under an opponent, and has changed hands before the trigger resolves.
#[test]
fn a_land_since_stolen() {
    for (watcher, lost) in [(catalog::polluted_bonds as fn() -> CardDefinition, 2), (catalog::nightshade_harvester, 1), (catalog::zo_zu_the_punisher, 0)] {
        let mut g = pod(2);
        ready(&mut g, 0, watcher());
        g.active_player_idx = 1;
        let land = hand(&mut g, 1, catalog::island());
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::PlayLand(land)).unwrap();
        assert_eq!(g.stack.len(), 1);
        g.battlefield_find_mut(land).unwrap().controller = 0;
        drain_stack(&mut g);
        assert_eq!(life(&g, 1), 20 - lost, "{}", watcher().name);
    }
}
