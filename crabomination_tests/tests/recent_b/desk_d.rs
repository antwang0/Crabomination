//! More rows of INCOMPLETE_CARDS, and what the relations of `meta_sweep_parts/arrangements.rs` turned up.

use crabomination::card::{CardDefinition, CardType, CounterType, Keyword, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::effect::shortcut::target_filtered;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{StackItem, Target};
use crabomination::game::GameState;
use crabomination::mana::{cost, r};

use super::judge_kit::*;

/// "2 damage to target player, destroy target creature."
fn two_aims() -> CardDefinition {
    CardDefinition {
        name: "Two Aims",
        cost: cost(&[r()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::DealDamage { to: target_filtered(R::Player), amount: Value::Const(2) },
            Effect::Destroy { what: Selector::TargetFiltered { slot: 1, filter: R::Creature } },
        ]),
        ..Default::default()
    }
}

fn aims(g: &GameState) -> Vec<Target> {
    g.stack
        .iter()
        .find_map(|i| match i {
            StackItem::Spell { target, additional_targets, .. } => Some(target.iter().chain(additional_targets).cloned().collect()),
            _ => None,
        })
        .unwrap_or_default()
}

/// CR 115.7a — "change the targets": every one, or none. With one creature in play its slot can't move, so the player's doesn't.
#[test]
fn cr_115_7a_all_the_targets_or_none() {
    for spare in [true, false] {
        let mut g = pod(2);
        let goblin = ready(&mut g, 0, catalog::goblin_flectomancer());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let other = spare.then(|| ready(&mut g, 1, catalog::hill_giant()));
        let was = vec![Target::Player(0), perm(bear)];
        let spell = announce(&mut g, 1, two_aims(), &was);
        g.priority.player_with_priority = 0;
        script(&mut g, [yes()]);
        g.perform_action(crabomination::game::types::GameAction::ActivateAbility {
            card_id: goblin,
            ability_index: 0,
            target: Some(perm(spell)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        while g.stack.len() > 1 {
            g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
        }
        assert_eq!(aims(&g), other.map_or(was, |giant| vec![Target::Player(1), perm(giant)]));
    }
}

/// "If either you or this card would be dealt damage from multiple sources at the same time, the redirection will apply to both chunks",
/// and once only: what comes later that turn is dealt.
#[test]
fn a_glarecaster_and_one_combat() {
    for at_me in [false, true] {
        let mut g = pod(3);
        let bird = ready(&mut g, 0, catalog::glarecaster());
        let reach = |d: CardDefinition| CardDefinition { keywords: vec![Keyword::Reach], ..d };
        let (a, b) = (ready(&mut g, 1, reach(catalog::grizzly_bears())), ready(&mut g, 1, reach(catalog::hill_giant())));
        assert!(activate(&mut g, bird, 0, &[Target::Player(2)]));
        let was = [life(&g, 0), life(&g, 2)];
        if at_me {
            g.active_player_idx = 1;
            fight_out(&mut g, &[(a, 0), (b, 0)], &[]);
        } else {
            fight_out(&mut g, &[(bird, 1)], &[(a, bird), (b, bird)]);
        }
        assert_eq!([life(&g, 0), life(&g, 2)], [was[0], was[1] - 5], "at_me {at_me}");
        assert_eq!(g.battlefield_find(bird).map(|c| c.damage), Some(0));
        let shot = Effect::DealDamage { to: Selector::ExactObjects(vec![bird]), amount: Value::ONE };
        resolve(&mut g, &shot, a, 1);
        assert_eq!(g.battlefield_find(bird).map(|c| c.damage), Some(1), "one charge between the two");
    }
}

/// "The next time target creature would deal damage": all of it, to each creature it is dealt to at once.
#[test]
fn a_strike_awed_on_both_sides() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::craw_wurm());
    let (a, b) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    let was = life(&g, 0);
    assert!(attack_all(&mut g, &[(giant, 1)]) && block(&mut g, &[(a, giant), (b, giant)]));
    cast(&mut g, catalog::awe_strike(), &[perm(giant)]);
    combat(&mut g);
    assert!(on_board(&g, a) && on_board(&g, b));
    assert_eq!([a, b].map(|id| g.battlefield_find(id).unwrap().damage), [0, 0]);
    assert_eq!(life(&g, 0) - was, 6);
}

/// A bear that says "whenever this or another creature you control dies, each opponent loses 1 life".
fn mourner() -> CardDefinition {
    CardDefinition { name: "Mourner", triggered_abilities: catalog::zulaport_cutthroat().triggered_abilities, ..catalog::grizzly_bears() }
}

/// CR 608.2c — "destroy X and Y" and "destroy any number of" are one instruction: each sees the others go, and they are one batch to
/// "one or more".
#[test]
fn cr_608_2c_two_named_by_one_verb() {
    for verb in [catalog::reckless_spite, catalog::v_a_t_s] {
        let mut g = pod(2);
        let (a, b) = (ready(&mut g, 0, mourner()), ready(&mut g, 0, mourner()));
        let folk = ready(&mut g, 0, catalog::vengeful_townsfolk());
        let was = life(&g, 1);
        cast(&mut g, verb(), &[perm(a), perm(b)]);
        assert!(in_graveyard(&g, 0, a) && in_graveyard(&g, 0, b));
        assert_eq!((was - life(&g, 1), count(&g, folk, CounterType::PlusOnePlusOne)), (4, 1), "{}", verb().name);
    }
}

/// ... and what comes back at once is there at once: two Soul Wardens hear each other.
#[test]
fn cr_608_2c_two_returned_by_one_verb() {
    let mut g = pod(2);
    let back = [bury(&mut g, 0, catalog::soul_warden()), bury(&mut g, 0, catalog::soul_warden())];
    let raise = Effect::ApplyToTargets {
        min_targets: 0,
        max_targets: 2,
        filter: R::Creature.from_your_graveyard(),
        effect: Box::new(Effect::Move {
            what: Selector::Target(0),
            to: crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false },
        }),
    };
    let was = life(&g, 0);
    let spell = CardDefinition { name: "Two Back", cost: cost(&[r()]), card_types: vec![CardType::Sorcery], effect: raise, ..Default::default() };
    cast(&mut g, spell, &back.map(perm));
    assert!(back.iter().all(|&id| on_board(&g, id)));
    assert_eq!(life(&g, 0) - was, 2);
}

/// CR 101.4 — "each player" does it at once: each one's Blood Artist hears the other's go.
#[test]
fn cr_101_4_each_player_at_once() {
    for verb in [catalog::innocent_blood, catalog::fleshbag_marauder, catalog::pox] {
        let mut g = pod(2);
        for p in 0..2 {
            g.players[p].life = 3000;
            ready(&mut g, p, catalog::blood_artist());
        }
        // Four drains, two a seat: they come out even but for the Marauder, which seat 0 may give up instead.
        let gains = g.players.iter().map(|p| p.life_gained_this_turn).sum::<u32>();
        cast(&mut g, verb(), &[]);
        settle(&mut g);
        let gone = 2 - g.battlefield.iter().filter(|c| c.definition.name == "Blood Artist").count() as u32;
        let died = g.players.iter().map(|p| p.creatures_died_this_turn).sum::<u32>();
        let heard = g.players.iter().map(|p| p.life_gained_this_turn).sum::<u32>() - gains;
        assert_eq!((died, heard), (2, 4), "{}: {gone} of the two gone", verb().name);
    }
}

/// ... and each one's Soul Warden hears the other's come back.
#[test]
fn cr_101_4_each_player_returns_one_at_once() {
    for verb in [catalog::exhume, catalog::living_death] {
        let mut g = pod(2);
        for p in 0..2 {
            bury(&mut g, p, catalog::soul_warden());
        }
        let was = life(&g, 0) + life(&g, 1);
        cast(&mut g, verb(), &[]);
        settle(&mut g);
        assert_eq!(life(&g, 0) + life(&g, 1) - was, 2, "{}", verb().name);
    }
}

/// CR 701.7 — "create an A token, a B token and a C token" is one event to "one or more tokens you control enter" (Marneus Calgar).
#[test]
fn cr_701_7_tokens_of_several_kinds_at_once() {
    for (verb, tokens_made) in [(catalog::bestial_menace as fn() -> CardDefinition, 3), (catalog::forbidden_friendship, 2)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::marneus_calgar());
        let had = cards(&g, 0);
        cast(&mut g, verb(), &[]);
        settle(&mut g);
        assert_eq!((tokens(&g, 0).len(), cards(&g, 0) - had), (tokens_made, 1), "{}", verb().name);
    }
}

/// CR 601.2h, 602.2b — "sacrifice two creatures" as a cost is one payment: each of the two hears the other.
#[test]
fn cr_601_2h_two_sacrificed_as_a_cost() {
    for spell in [true, false] {
        let mut g = pod(2);
        for _ in 0..2 {
            ready(&mut g, 0, mourner());
        }
        let was = life(&g, 1);
        if spell {
            cast(&mut g, catalog::bankrupt_in_blood(), &[]);
        } else {
            let claw = ready(&mut g, 0, catalog::tooth_and_claw());
            assert!(activate(&mut g, claw, 0, &[]));
        }
        settle(&mut g);
        assert_eq!(was - life(&g, 1), 4, "spell {spell}");
    }
}
