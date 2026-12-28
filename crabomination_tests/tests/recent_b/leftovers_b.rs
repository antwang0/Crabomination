//! Judge questions about a spell on its way to the stack and there: the face it is cast as, and its X (CR 202.3e, 709.3b, 715.3b).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::game::types::{GameAction as A, StackItem, Target};
use crabomination::game::{GameState, drain_stack};

fn table() -> GameState {
    let mut g = pod(2);
    flood(&mut g, 0);
    g
}

fn plain(card_id: CardId, target: Option<Target>, x_value: Option<u32>) -> A {
    A::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value }
}

fn adventure(card_id: CardId, target: Option<Target>) -> A {
    A::CastAdventure { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn does(g: &mut GameState, action: A) -> bool {
    g.priority.player_with_priority = 0;
    flood(g, 0);
    g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok()
}

fn triggers(g: &GameState) -> usize {
    g.stack.iter().filter(|s| matches!(s, StackItem::Trigger { .. })).count()
}

fn face() -> Option<Target> {
    Some(Target::Player(1))
}

/// CR 715.3b — an Adventure cast is an instant or a sorcery to what allows one noncreature, or nonartifact, spell a turn.
#[test]
fn one_noncreature_spell_a_turn_counts_an_adventure() {
    for lock in [catalog::deafening_silence, catalog::ethersworn_canonist] {
        let mut g = table();
        ready(&mut g, 1, lock());
        let [a, b, c] = [0; 3].map(|_| hand(&mut g, 0, catalog::bonecrusher_giant()));
        assert!(does(&mut g, adventure(a, face())));
        drain_stack(&mut g);
        assert!(!does(&mut g, adventure(b, face())), "{}", lock().name);
        // Its creature is a spell the Canonist counts and the Silence doesn't.
        assert_eq!(does(&mut g, plain(c, None, None)), lock().name == "Deafening Silence");
    }
}

/// "Whenever you cast a spell with mana value 5 or greater": X counts, and so does the half, never the whole card.
#[test]
fn a_cast_trigger_by_mana_value_reads_the_spell() {
    let mut g = table();
    ready(&mut g, 0, catalog::up_the_beanstalk());
    for (x, heard) in [(3, 0), (4, 1)] {
        let mut g = g.clone();
        let id = hand(&mut g, 0, catalog::blaze());
        assert!(does(&mut g, plain(id, face(), Some(x))));
        assert_eq!(triggers(&g), heard, "Blaze for {x}");
    }
    // Commit is four, Memory six, the card ten.
    let mut h = g.clone();
    let bear = ready(&mut h, 1, catalog::grizzly_bears());
    let id = hand(&mut h, 0, catalog::commit_memory());
    assert!(does(&mut h, plain(id, Some(Target::Permanent(bear)), None)));
    assert_eq!(triggers(&h), 0, "Commit");
    let id = bury(&mut g, 0, catalog::commit_memory());
    let memory = A::CastAftermath { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(does(&mut g, memory));
    assert_eq!(triggers(&g), 1, "Memory");
}

/// Imoti: a Hydroid Krasis for 4 is a six and cascades, one for 3 doesn't.
#[test]
fn imoti_gives_cascade_by_the_x_chosen() {
    for (x, cascades) in [(3, 0), (4, 1)] {
        let mut g = table();
        ready(&mut g, 0, catalog::imoti_celebrant_of_bounty());
        let id = hand(&mut g, 0, catalog::hydroid_krasis());
        assert!(does(&mut g, plain(id, None, Some(x))));
        // The Krasis has a cast trigger of its own.
        assert_eq!(triggers(&g), 1 + cascades, "X = {x}");
    }
}

/// CR 115.4 / 202.3e — "target spell with mana value N or less" on an X spell and an Adventure.
#[test]
fn a_counterspell_by_mana_value_reads_the_spell() {
    let aims = |spell: &dyn Fn(CardId) -> A, theirs: CardDefinition, counter: CardDefinition| {
        let mut g = table();
        let id = hand(&mut g, 0, theirs);
        assert!(does(&mut g, spell(id)));
        may_cast(&g, 1, counter, &[Target::Permanent(id)])
    };
    let stomp = |id| adventure(id, face());
    let giant = |id| plain(id, None, None);
    assert!(aims(&stomp, catalog::bonecrusher_giant(), catalog::spell_snare()));
    assert!(!aims(&giant, catalog::bonecrusher_giant(), catalog::spell_snare()));
    for (x, reached) in [(2, false), (3, true)] {
        let blaze = move |id| plain(id, face(), Some(x));
        assert_eq!(aims(&blaze, catalog::blaze(), catalog::disdainful_stroke()), reached, "X = {x}");
        assert_eq!(aims(&blaze, catalog::blaze(), catalog::spell_snare()), false);
    }
}

/// Chalice of the Void on 2 counters Stomp, not its Giant; on 0, a face-down creature (ruling 2021-03-19).
#[test]
fn a_chalice_reads_the_spell() {
    let on = |n: u32| {
        let mut g = table();
        let id = ready(&mut g, 1, catalog::chalice_of_the_void());
        put(&mut g, id, CounterType::Charge, n);
        g
    };
    let mut g = on(2);
    let id = hand(&mut g, 0, catalog::bonecrusher_giant());
    assert!(does(&mut g, adventure(id, face())));
    assert_eq!(triggers(&g), 1);
    let mut g = on(2);
    let id = hand(&mut g, 0, catalog::bonecrusher_giant());
    assert!(does(&mut g, plain(id, None, None)));
    assert_eq!(triggers(&g), 0);
    let mut g = on(0);
    let id = hand(&mut g, 0, catalog::exalted_angel());
    assert!(does(&mut g, A::CastFaceDown { card_id: id }));
    assert_eq!(triggers(&g), 1);
}

/// CR 601.2f — a discount comes off what X adds: Blaze for 3 under a Goblin Electromancer is {3}.
#[test]
fn a_discount_comes_off_x() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::goblin_electromancer());
    let id = hand(&mut g, 0, catalog::blaze());
    let may = |mana: u32| {
        let mut g = g.clone();
        g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.players[0].mana_pool.add_colorless(mana - 1);
        g.perform_action(plain(id, face(), Some(3))).is_ok()
    };
    assert!(may(3) && !may(2));
}

/// Kozilek, the Great Distortion: discard a card with the spell's mana value — a split card's is both halves' (CR 709.4b), and
/// an X in a hand is 0.
#[test]
fn kozilek_matches_the_spell_with_the_card() {
    let mut g = table();
    ready(&mut g, 0, catalog::kozilek_the_great_distortion());
    g.active_player_idx = 1;
    let theirs = announce_x(&mut g, 1, catalog::blaze(), &[Target::Player(0)], Some(3));
    let at = |g: &GameState, card: CardDefinition| {
        let mut g = g.clone();
        g.players[0].hand.clear();
        hand(&mut g, 0, card);
        let kozilek = of_name(&g, "Kozilek, the Great Distortion")[0];
        activate_by(&mut g, 0, kozilek, 0, &[Target::Permanent(theirs)])
    };
    assert!(at(&g, catalog::fire_ice()), "2 + 2");
    assert!(!at(&g, catalog::blaze()), "1");
    assert!(!at(&g, catalog::grizzly_bears()), "2");
}
