//! What `meta_sweep animated` found: what asks about "creatures" while their types are still being worked out.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CardType};
use crabomination::catalog;
use crabomination::effect::{Duration, Effect, Selector};
use crabomination::game::{GameState, drain_stack};
use crabomination::game::types::Target;

/// A 3/3 Vehicle that has become a creature (CR 301.7c).
fn crewed(g: &mut GameState, seat: usize) -> CardId {
    let id = ready(g, seat, catalog::smugglers_copter());
    let what = Selector::ExactObjects(vec![id]);
    resolve(g, &Effect::AnimateAsCreature { what, duration: Duration::Permanent }, id, seat);
    assert!(g.computed_permanent(id).unwrap().card_types().contains(&CardType::Creature));
    id
}

fn size(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).unwrap();
    (c.power, c.toughness)
}

/// CR 613.8a — "creatures you control get +1/+1" depends on the effect that makes a Vehicle a creature.
#[test]
fn a_lord_reaches_a_crewed_vehicle() {
    let lords: [(fn() -> CardDefinition, usize, (i32, i32)); 5] = [
        (catalog::miraris_wake, 0, (4, 4)),
        (catalog::glorious_anthem, 0, (4, 4)),
        (catalog::the_muckslinger_gang, 0, (6, 6)),
        (catalog::homicidal_seclusion, 0, (6, 4)),
        (catalog::curse_of_deaths_hold, 1, (2, 2)),
    ];
    for (lord, whose, want) in lords {
        let mut g = pod(2);
        let id = crewed(&mut g, whose);
        let idle = ready(&mut g, whose, catalog::smugglers_copter());
        let lord = ready(&mut g, 0, lord());
        if whose == 1 {
            g.battlefield_find_mut(lord).unwrap().attached_to_player = Some(1);
        }
        assert_eq!(size(&g, id), want, "{}", name(&g, lord));
        assert_eq!(size(&g, idle), (3, 3), "{}", name(&g, lord));
    }
}

/// CR 608.2h — the creature sacrificed was a Vehicle, crewed; and it cost {2}.
#[test]
fn a_crewed_vehicle_was_the_creature_sacrificed() {
    let mut g = pod(2);
    crewed(&mut g, 1);
    cast(&mut g, catalog::replicating_terror(), &[]);
    assert!(g.players[0].graveyard.iter().any(|c| c.definition.name == "Smuggler's Copter"));

    let mut g = pod(2);
    crewed(&mut g, 1);
    cast(&mut g, catalog::grave_choice(), &[Target::Player(1)]);
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Smuggler's Copter"));

    let mut g = pod(2);
    crewed(&mut g, 1);
    enters(&mut g, 0, catalog::voracious_fell_beast());
    assert_eq!(of_name(&g, "Food").len(), 1);
}

/// CR 109.2a — "if a creature card is put into a graveyard this way" asks the card: a Vehicle is none, a creature card
/// that had lost the type is one.
#[test]
fn come_back_wrong_asks_the_card() {
    let mut g = pod(2);
    let id = crewed(&mut g, 1);
    cast(&mut g, catalog::come_back_wrong(), &[Target::Permanent(id)]);
    assert!(g.battlefield_find(id).is_none());
    let mut g = pod(2);
    let id = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::come_back_wrong(), &[Target::Permanent(id)]);
    assert_eq!(g.battlefield_find(id).unwrap().controller, 0);
}

/// CR 707.9b — "except it's a 1/1 red Balloon creature": the copy of a crewed Vehicle is one, crew or no crew.
#[test]
fn a_balloon_of_a_vehicle_is_a_creature() {
    let mut g = pod(2);
    let man = ready(&mut g, 0, catalog::the_jolly_balloon_man());
    let id = crewed(&mut g, 0);
    assert!(activate_by(&mut g, 0, man, 0, &[Target::Permanent(id)]));
    drain_stack(&mut g);
    let copy = of_name(&g, "Smuggler's Copter").into_iter().find(|&c| c != id).unwrap();
    assert!(g.computed_permanent(copy).unwrap().card_types().contains(&CardType::Creature));
    assert_eq!(size(&g, copy), (1, 1));
}

/// CR 608.2h — "shares a card type with that permanent": as it last existed, a Vehicle that was a creature.
#[test]
fn that_permanent_was_a_creature_too() {
    let mut g = pod(2);
    let id = crewed(&mut g, 1);
    on_top(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::wild_magic_surge(), &[Target::Permanent(id)]);
    assert_eq!(of_name(&g, "Grizzly Bears").len(), 1);
    let mut g = pod(2);
    let id = crewed(&mut g, 0);
    on_top(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::reality_scramble(), &[Target::Permanent(id)]);
    assert_eq!(of_name(&g, "Grizzly Bears").len(), 1);
}

/// CR 613.8a — "as long as enchanted artifact isn't a creature" and "each noncreature artifact" wait for whatever else
/// makes it one: a crewed Copter is its own 3/3, not its mana value.
#[test]
fn what_wakes_a_noncreature_leaves_a_crewed_one_alone() {
    for wake in [catalog::animate_artifact as fn() -> CardDefinition, catalog::march_of_the_machines] {
        for first in [true, false] {
            let mut g = pod(2);
            let id = if first { crewed(&mut g, 0) } else { ready(&mut g, 0, catalog::smugglers_copter()) };
            let by = ready(&mut g, 0, wake());
            if g.battlefield_find(by).unwrap().definition.is_aura() {
                g.battlefield_find_mut(by).unwrap().attached_to = Some(id);
            }
            if !first {
                assert_eq!(size(&g, id), (2, 2), "{}", name(&g, by));
                let what = Selector::ExactObjects(vec![id]);
                resolve(&mut g, &Effect::AnimateAsCreature { what, duration: Duration::Permanent }, id, 0);
            }
            assert_eq!(size(&g, id), (3, 3), "{} {first}", name(&g, by));
        }
    }
}
