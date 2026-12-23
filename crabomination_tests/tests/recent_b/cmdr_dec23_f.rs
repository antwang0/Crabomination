//! `decks::cmdr_dec23_f` — lands whose mana changes type, Back from the Brink, Taunt, Taste of Paradise.

use crabomination::card::{CardDefinition, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::{drain_stack, GameState};
use crabomination::mana::Color;

use super::cmdr_kit::*;

/// WUBRG then colorless.
fn pool(g: &GameState, seat: usize) -> [u32; 6] {
    let p = &g.players[seat].mana_pool;
    [
        p.amount(Color::White),
        p.amount(Color::Blue),
        p.amount(Color::Black),
        p.amount(Color::Red),
        p.amount(Color::Green),
        p.colorless_amount(),
    ]
}

fn tap_for_mana(g: &mut GameState, id: crabomination::card::CardId, index: usize) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
}

/// CR 614 — "instead of any other type" keeps the amount (Infernal Darkness's and Ritual of Subdual's rulings); only
/// "any other type and amount" (Contamination) makes it one. A land sacrificed for its mana was tapped for it too.
#[test]
fn cr_614_a_land_tapped_for_another_type_makes_as_much() {
    type Card = fn() -> CardDefinition;
    let rows: [(Card, Card, usize, [u32; 6]); 10] = [
        (catalog::infernal_darkness, catalog::ancient_tomb, 0, [0, 0, 2, 0, 0, 0]),
        (catalog::infernal_darkness, catalog::crystal_vein, 1, [0, 0, 2, 0, 0, 0]),
        (catalog::contamination, catalog::ancient_tomb, 0, [0, 0, 1, 0, 0, 0]),
        (catalog::ritual_of_subdual, catalog::forest, 0, [0, 0, 0, 0, 0, 1]),
        (catalog::ritual_of_subdual, catalog::boros_garrison, 0, [0, 0, 0, 0, 0, 2]),
        (catalog::naked_singularity, catalog::island, 0, [0, 0, 0, 0, 1, 0]),
        (catalog::naked_singularity, catalog::mountain, 0, [0, 1, 0, 0, 0, 0]),
        (catalog::naked_singularity, catalog::ancient_tomb, 0, [0, 0, 0, 0, 0, 2]),
        (catalog::reality_twist, catalog::plains, 0, [0, 0, 0, 1, 0, 0]),
        // Reality Twist leaves Islands alone.
        (catalog::reality_twist, catalog::island, 0, [0, 1, 0, 0, 0, 0]),
    ];
    for (warp, land, index, want) in rows {
        let mut g = pod(3);
        ready(&mut g, 1, warp());
        let id = ready(&mut g, 0, land());
        tap_for_mana(&mut g, id, index);
        assert_eq!(pool(&g, 0), want, "{} under {}", land().name, warp().name);
    }
}

/// Nor does it touch a mana rock's mana.
#[test]
fn cr_614_only_land_mana_changes_type() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::ritual_of_subdual());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    tap_for_mana(&mut g, elf, 0);
    assert_eq!(pool(&g, 0), [0, 0, 0, 0, 1, 0]);
}

/// Naked Singularity's ruling — a land of two types makes whichever color its player chooses.
#[test]
fn a_plains_swamp_makes_red_or_white_under_naked_singularity() {
    for (pick, want) in [(Color::Red, [0, 0, 0, 1, 0, 0]), (Color::White, [1, 0, 0, 0, 0, 0])] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::naked_singularity());
        let dual = ready(&mut g, 0, catalog::scrubland());
        script(&mut g, [DecisionAnswer::Color(pick)]);
        tap_for_mana(&mut g, dual, 0);
        assert_eq!(pool(&g, 0), want);
    }
}

/// CR 601.2g — the auto-payer reads what the lands make now, colour by colour.
#[test]
fn the_auto_payer_pays_with_the_changed_types() {
    let rows: [(fn() -> CardDefinition, bool); 3] =
        [(catalog::counterspell, true), (catalog::grizzly_bears, false), (catalog::raise_the_alarm, false)];
    for (def, ok) in rows {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::naked_singularity());
        for _ in 0..2 {
            ready(&mut g, 0, catalog::mountain());
        }
        if ok {
            // Something to counter.
            let shock = hand(&mut g, 1, catalog::shock());
            g.players[1].mana_pool.add(Color::Red, 1);
            g.priority.player_with_priority = 1;
            g.perform_action(cast_at(shock, crabomination::game::types::Target::Player(0))).unwrap();
            g.priority.player_with_priority = 0;
            let id = hand(&mut g, 0, def());
            g.perform_action(cast_at(id, perm(shock))).unwrap();
        } else {
            let id = hand(&mut g, 0, def());
            let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
            assert!(g.perform_action(cast).is_err(), "{}", def().name);
        }
    }
}

fn cast_at(id: crabomination::card::CardId, target: crabomination::game::types::Target) -> GameAction {
    GameAction::CastSpell { card_id: id, target: Some(target), additional_targets: vec![], mode: None, x_value: None }
}

/// Hall of Gemstone says "any other color": a Wastes still makes {C}.
#[test]
fn hall_of_gemstone_leaves_colorless_mana_alone() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hall_of_gemstone());
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let named = g.players[0].lands_produce_color_this_turn.expect("named a color");
    let tomb = ready(&mut g, 0, catalog::ancient_tomb());
    tap_for_mana(&mut g, tomb, 0);
    assert_eq!(pool(&g, 0)[5], 2);
    let garrison = ready(&mut g, 0, catalog::boros_garrison());
    tap_for_mana(&mut g, garrison, 0);
    assert_eq!(g.players[0].mana_pool.amount(named), 2);
}

/// Back from the Brink: each creature card at its own mana cost, {X} being 0 (ruling 2011-09-22); the token is a
/// plain copy.
#[test]
fn back_from_the_brink_copies_a_card_for_its_mana_cost() {
    let mut g = pod(3);
    let angel = bury(&mut g, 0, catalog::serra_angel());
    assert!(!activate(&mut g, angel, 0, &[]), "nothing offers it yet");
    ready(&mut g, 0, catalog::back_from_the_brink());
    flood(&mut g, 0);
    let before = g.players[0].mana_pool.total();
    assert!(activate(&mut g, angel, 0, &[]));
    assert_eq!(before + 35 - g.players[0].mana_pool.total(), 5, "`activate` floods again");
    assert!(exiled(&g, angel));
    let [token] = tokens(&g, 0)[..] else { panic!("one token") };
    assert_eq!(pt(&g, token), (4, 4));
    assert!(has(&g, token, Keyword::Flying));
    let c = g.battlefield_find(token).unwrap();
    assert_eq!((c.definition.name, c.definition.cost.cmc()), ("Serra Angel", 5), "no Zombie, no missing cost");
    // Sorcery speed.
    let bears = bury(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!activate(&mut g, bears, 0, &[]));
}

/// CR 508.1d — in a pod the taunted player's creatures attack the one who said it, on their next turn only.
#[test]
fn cr_508_1d_taunt_aims_the_whole_side_at_you() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::taunt(), &[crabomination::game::types::Target::Player(1)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!attack(&mut g, bear, 2), "it could have attacked seat 0");
    assert!(!attack_all(&mut g, &[]));
    assert!(attack(&mut g, bear, 0));
    until(&mut g, 2, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(attack_all(&mut g, &[]), "that turn is over");
}

/// CR 601.2f — each {1}{G} paid on top is 3 more life, and it is no kicker (CR 702.33).
#[test]
fn taste_of_paradise_counts_what_was_paid_on_top() {
    for times in [0, 2] {
        let mut g = pod(2);
        let id = hand(&mut g, 0, catalog::taste_of_paradise());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let before = (life(&g, 0), g.players[0].mana_pool.total());
        g.perform_action(GameAction::CastSpellSquad {
            card_id: id,
            times,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        assert_eq!(before.1 - g.players[0].mana_pool.total(), 4 + 2 * times);
        drain_stack(&mut g);
        assert_eq!(life(&g, 0) - before.0, 3 + 3 * times as i32);
    }
}
