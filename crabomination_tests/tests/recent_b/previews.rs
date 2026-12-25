//! Cards previewed for sets not out yet (`decks/previews.rs`).

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn dark_tutor(card_id: crabomination::card::CardId) -> GameAction {
    GameAction::CastAftermath { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }
}

/// Valiant once a turn, and "up to one target God".
#[test]
fn beta_ray_bill_shares_his_counter() {
    for god in [false, true] {
        let mut g = pod(2);
        let bill = ready(&mut g, 0, catalog::beta_ray_bill());
        let other = ready(&mut g, 0, if god { catalog::rhonas_the_indomitable() } else { catalog::grizzly_bears() });
        cast(&mut g, catalog::giant_growth(), &[perm(bill)]);
        cast(&mut g, catalog::giant_growth(), &[perm(bill)]);
        assert_eq!(count(&g, bill, CounterType::PlusOnePlusOne), 1);
        assert_eq!(count(&g, other, CounterType::PlusOnePlusOne), u32::from(god));
    }
}

/// Anyone's loss on your turn, once a turn, when the "may" is taken.
#[test]
fn hela_raises_what_was_lost() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::hela_mistress_of_darkness());
    script(&mut g, [DecisionAnswer::Bool(false), yes(), yes()]);
    for amount in 0..3 {
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1 + amount % 2)]);
    }
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 3, "declined, taken, spent");
    assert!(made.iter().all(|&t| tapped(&g, t)));
}

/// Her Vengeance half is cast only from the graveyard, then exiled; the card is
/// a black 6-drop creature card and nothing else until then.
#[test]
fn hela_is_a_tutor_from_the_graveyard() {
    for to_graveyard in [false, true] {
        let mut g = pod(2);
        let held = hand(&mut g, 0, catalog::hela_mistress_of_darkness());
        flood(&mut g, 0);
        assert!(g.perform_action(GameAction::CastSplitRight {
            card_id: held, target: None, additional_targets: vec![], mode: None, x_value: None
        }).is_err());
        assert!(g.perform_action(dark_tutor(held)).is_err());
        let hela = bury(&mut g, 0, catalog::hela_mistress_of_darkness());
        let card = g.players[0].graveyard.iter().find(|c| c.id == hela).unwrap();
        assert!(card.face_view(false).is_none(), "no combined characteristics");
        let want = g.add_card_to_library(0, catalog::black_lotus());
        script(&mut g, [DecisionAnswer::Search(Some(want)), DecisionAnswer::Amount(u32::from(to_graveyard))]);
        flood(&mut g, 0);
        g.perform_action(dark_tutor(hela)).unwrap();
        let spell = g.stack.iter().find_map(|i| match i {
            crabomination::game::StackItem::Spell { card, .. } => card.face_view(true),
            _ => None,
        });
        assert_eq!(spell.unwrap().definition.cost.cmc(), 3);
        drain_stack(&mut g);
        assert_eq!((in_hand(&g, 0, want), in_graveyard(&g, 0, want)), (!to_graveyard, to_graveyard));
        assert!(exiled(&g, hela));
        assert_eq!(life(&g, 0), 17);
    }
}

#[test]
fn rise_from_the_nether_counts_spells() {
    let mut g = pod(2);
    for def in [catalog::lightning_bolt(), catalog::sol_ring(), catalog::island(), catalog::grizzly_bears(), catalog::ornithopter()] {
        bury(&mut g, 0, def);
    }
    cast(&mut g, catalog::rise_from_the_nether(), &[]);
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 2);
    assert_eq!(pt(&g, made[0]), (3, 1));
    let types = g.computed_permanent(made[0]).unwrap().subtypes().creature_types.clone();
    assert_eq!(types.iter().map(|t| t.label()).collect::<Vec<_>>(), ["Mindless-One"]);
}

/// From the command zone, your first upkeep only.
#[test]
fn the_noble_serpent_mills_once_and_returns_the_deep() {
    let mut g = pod(2);
    let serpent = g.next_id();
    g.players[0].command.push(crabomination::card::CardInstance::new(serpent, catalog::the_noble_serpent(), 0));
    let whale = bury(&mut g, 0, catalog::vizzerdrix());
    let sea = bury(&mut g, 0, catalog::kraken_hatchling());
    upkeep(&mut g, 0);
    let milled = g.players[0].graveyard.len();
    assert_eq!(milled, 6);
    g.players[0].turns_begun += 1;
    upkeep(&mut g, 0);
    assert_eq!(g.players[0].graveyard.len(), milled);
    ready(&mut g, 0, catalog::the_noble_serpent());
    end_step(&mut g, 0);
    assert!(on_board(&g, sea) && !on_board(&g, whale));
}

/// CR 702.119 — a sea monster's emerge cost is its mana cost less the sacrifice; what emerged draws, what was cast plainly
/// doesn't.
#[test]
fn xeketh_lets_the_deep_emerge() {
    let mut g = pod(2);
    let xeketh = ready(&mut g, 0, catalog::xeketh_revenist_faithful());
    let fodder = ready(&mut g, 0, catalog::hill_giant());
    let emerge = |card_id| GameAction::CastSpellAlternative {
        card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None
    };
    let sea = hand(&mut g, 0, catalog::sea_monster());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 2);
    let before = cards(&g, 0);
    g.perform_action(emerge(sea)).expect("{4}{U}{U} less four is {U}{U}");
    drain_stack(&mut g);
    assert!(on_board(&g, sea) && !on_board(&g, fodder) && on_board(&g, xeketh));
    assert_eq!(cards(&g, 0), before, "-1 cast, +2, -1");
    let plain = |g: &mut GameState, def| {
        let before = cards(g, 0);
        cast(g, def, &[]);
        cards(g, 0) - before
    };
    assert_eq!(plain(&mut g, catalog::sea_monster()), 0);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    assert!(g.perform_action(emerge(bear)).is_err(), "no sea monster");
}
