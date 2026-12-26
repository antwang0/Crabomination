//! Cards no test had ever played, eighth part.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{Target, TurnStep};

use super::judge_kit::*;

#[test]
fn rampaging_aetherhood() {
    let mut g = pod(2);
    let snake = ready(&mut g, 0, catalog::rampaging_aetherhood());
    upkeep(&mut g, 0);
    assert_eq!((count(&g, snake, CounterType::PlusOnePlusOne), g.players[0].energy), (4, 0));
}

/// Only while it is monstrous, and only that player's enchantment.
#[test]
fn polis_crusher() {
    for monstrous in [false, true] {
        let mut g = pod(3);
        let cyclops = ready(&mut g, 0, catalog::polis_crusher());
        let hit = ready(&mut g, 1, catalog::glorious_anthem());
        let other = ready(&mut g, 2, catalog::glorious_anthem());
        if monstrous {
            assert!(activate(&mut g, cyclops, 0, &[]));
            assert_eq!(pt(&g, cyclops), (7, 7));
        }
        fight_out(&mut g, &[(cyclops, 1)], &[]);
        assert_eq!((on_board(&g, hit), on_board(&g, other)), (!monstrous, true));
    }
}

/// It is that player's oath, on that player's upkeep, against a fuller hand.
#[test]
fn oath_of_scholars() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::oath_of_scholars());
    for _ in 0..5 {
        hand(&mut g, 0, catalog::forest());
    }
    let held = hand(&mut g, 1, catalog::forest());
    g.active_player_idx = 1;
    script(&mut g, [yes()]);
    upkeep(&mut g, 1);
    assert_eq!((cards(&g, 1), in_graveyard(&g, 1, held)), (3, true), "{}", asked(&g));
}

#[test]
fn draugrs_helm() {
    let mut g = pod(2);
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    let helm = cast(&mut g, catalog::draugrs_helm(), &[]);
    let zombie = tokens(&g, 0)[0];
    assert_eq!((pt(&g, zombie), has(&g, zombie, Keyword::Menace)), ((4, 4), true), "{}", asked(&g));
    assert_eq!(g.battlefield_find(helm).unwrap().attached_to, Some(zombie));
}

/// CR 614.12 — a permanent's own "enters with" counts when it is about that permanent alone.
#[test]
fn brokers_safeguard() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    cast(&mut g, catalog::brokers_safeguard(), &[perm(bear)]);
    assert_eq!((count(&g, bear, CounterType::Shield), count(&g, bear, CounterType::PlusOnePlusOne)), (1, 0));
}

/// Cast from hand it takes the hand; put onto the battlefield it takes nothing.
#[test]
fn hypnox() {
    let mut g = pod(2);
    let ids: Vec<_> = (0..2).map(|_| hand(&mut g, 1, catalog::forest())).collect();
    let mut put_in = g.clone();
    enters(&mut put_in, 0, catalog::hypnox());
    assert!(ids.iter().all(|&id| in_hand(&put_in, 1, id)));
    let horror = cast(&mut g, catalog::hypnox(), &[]);
    assert!(ids.iter().all(|&id| exiled(&g, id)));
    destroy(&mut g, horror);
    assert!(ids.iter().all(|&id| in_hand(&g, 1, id)));
}

/// Dealt damage for the first time each turn only.
#[test]
fn hercules_olympian_hero() {
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::hercules_olympian_hero());
    let n = |g: &_| count(g, hero, CounterType::PlusOnePlusOne);
    cast(&mut g, catalog::shock(), &[perm(hero)]);
    assert_eq!(n(&g), 2);
    cast(&mut g, catalog::shock(), &[perm(hero)]);
    assert_eq!(n(&g), 2);
    assert!(attack(&mut g, hero, 1));
    assert_eq!((n(&g), has(&g, hero, Keyword::Indestructible)), (3, true));
}

#[test]
fn epharas_enlightenment() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::epharas_enlightenment(), &[perm(bear)]);
    assert_eq!((pt(&g, bear), flying(&g, bear)), ((3, 3), true));
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::grizzly_bears());
    assert!(in_hand(&g, 0, aura) && !flying(&g, bear), "{}", asked(&g));
}

/// The gold spell calls it back; a red one doesn't.
#[test]
fn aurora_eidolon() {
    let mut g = pod(2);
    let spirit = bury(&mut g, 0, catalog::aurora_eidolon());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 0, spirit));
    cast(&mut g, catalog::lightning_helix(), &[Target::Player(1)]);
    assert!(in_hand(&g, 0, spirit), "{}", asked(&g));
}

#[test]
fn sentinel_of_the_pearl_trident() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::sentinel_of_the_pearl_trident());
    assert!(exiled(&g, ring), "{}", asked(&g));
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(on_board(&g, ring));
}

/// The goaded one is his to make, and any goaded creature's damage to an opponent pays.
#[test]
fn puppet_master_string_puller() {
    let mut g = pod(3);
    let puppeteer = ready(&mut g, 0, catalog::puppet_master_string_puller());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, puppeteer, 1));
    assert!(has(&g, bear, Keyword::CantBlock));
    until(&mut g, 1, TurnStep::PreCombatMain);
    fight_out(&mut g, &[(bear, 2)], &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
}

#[test]
fn prism_array() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let array = hand(&mut g, 0, catalog::prism_array());
    for land in [catalog::island(), catalog::island(), catalog::forest(), catalog::swamp(), catalog::plains()] {
        ready(&mut g, 0, land);
    }
    let go = crabomination::game::types::GameAction::CastSpell { card_id: array, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(go).unwrap();
    drain_stack(&mut g);
    for _ in 0..4 {
        g.battlefield_find_mut(bear).unwrap().tapped = false;
        assert!(activate(&mut g, array, 0, &[perm(bear)]) && tapped(&g, bear));
    }
    assert!(!activate(&mut g, array, 0, &[perm(bear)]), "four colors, four crystals");
}

#[test]
fn ordeal_of_thassa() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::ordeal_of_thassa(), &[perm(bear)]);
    plus(&mut g, bear, 2);
    let held = cards(&g, 0);
    assert!(attack(&mut g, bear, 1));
    assert_eq!((in_graveyard(&g, 0, aura), cards(&g, 0) - held, pt(&g, bear)), (true, 2, (5, 5)));
}

#[test]
fn lulu_loyal_hollyphant() {
    for left in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::lulu_loyal_hollyphant());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let rested = ready(&mut g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().tapped = true;
        if left {
            let ring = ready(&mut g, 0, catalog::sol_ring());
            destroy(&mut g, ring);
        }
        until(&mut g, 0, TurnStep::End);
        drain_stack(&mut g);
        assert_eq!((pt(&g, bear), tapped(&g, bear), pt(&g, rested)), (if left { (3, 3) } else { (2, 2) }, !left, (2, 2)));
    }
}

/// The deaths it causes feed it, until the last one is not another creature's.
#[test]
fn electric_seaweed() {
    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let wall = enters(&mut g, 0, catalog::electric_seaweed());
    assert!(activate(&mut g, wall, 0, &[perm(elf)]));
    assert_eq!((on_board(&g, elf), g.battlefield_find(bear).unwrap().damage, g.battlefield_find(giant).unwrap().damage), (false, 1, 1));
    cast(&mut g, catalog::shock(), &[perm(bear)]);
    assert_eq!((on_board(&g, bear), g.battlefield_find(giant).unwrap().damage, g.battlefield_find(wall).unwrap().damage), (false, 2, 0));
}

/// Without a Treasure's mana the choice is theirs, a land included.
#[test]
fn devour_intellect() {
    let mut g = pod(2);
    let wurm = hand(&mut g, 1, catalog::craw_wurm());
    let forest = hand(&mut g, 1, catalog::forest());
    script(&mut g, [DecisionAnswer::Cards(vec![forest])]);
    cast(&mut g, catalog::devour_intellect(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, forest) && in_hand(&g, 1, wurm), "{}", asked(&g));
}

/// The copy is hasty, gone at the end step, and never legendary.
#[test]
fn tempestra_dame_of_games() {
    let mut g = pod(2);
    let dame = ready(&mut g, 0, catalog::tempestra_dame_of_games());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let dog = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    assert!(!activate(&mut g.clone(), dame, 0, &[perm(dame)]), "another creature");
    assert!(activate(&mut g, dame, 0, &[perm(dog)]));
    let copy = tokens(&g, 0)[0];
    assert!(!on_board(&g, ring) && on_board(&g, dog) && has(&g, copy, Keyword::Haste));
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(tokens(&g, 0).is_empty() && on_board(&g, dog));
}

#[test]
fn nucklavee() {
    let mut g = pod(2);
    let red = bury(&mut g, 0, catalog::lava_spike());
    let blue = bury(&mut g, 0, catalog::counterspell());
    let burn = bury(&mut g, 0, catalog::shock());
    script(&mut g, [yes(), yes()]);
    enters(&mut g, 0, catalog::nucklavee());
    assert!(in_hand(&g, 0, red) && in_hand(&g, 0, blue) && !in_hand(&g, 0, burn), "{}", asked(&g));
}
