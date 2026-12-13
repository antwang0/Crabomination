//! The ninety-third Commander run: CR 603.10a — leaves-the-battlefield
//! listeners removed with their peers look back at the whole batch.

use crabomination::catalog;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    stock_libraries(&mut g, 5);
    g
}

fn cast_free(g: &mut GameState, def: crabomination::card::CardDefinition) {
    let id = g.add_card_to_hand(0, def);
    g.players[0].mana_pool.add(Color::White, 3);
    g.players[0].mana_pool.add(Color::Blue, 3);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(g);
}

/// CR 603.10a — Nadier's Nightblade destroyed by Wrath of God with two of its
/// controller's tokens still sees both tokens leave: two drains.
#[test]
fn cr_603_10a_nightblade_sees_the_tokens_a_wrath_kills_with_it() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::nadiers_nightblade());
    for _ in 0..2 {
        g.add_token_to_battlefield(0, &crabomination_base::tokens::spirit_token());
    }
    cast_free(&mut g, catalog::wrath_of_god());
    assert!(g.battlefield.is_empty());
    assert_eq!((g.players[0].life, g.players[1].life), (22, 18));
}

/// CR 603.10a — Dour Port-Mage bounced by Evacuation with a Bear sees the Bear
/// leave without dying: one card.
#[test]
fn cr_603_10a_port_mage_sees_the_creature_bounced_with_it() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::dour_port_mage());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hand = g.players[0].hand.len();
    cast_free(&mut g, catalog::evacuation());
    assert!(g.battlefield.is_empty());
    assert_eq!(g.players[0].hand.len(), hand + 2 + 1, "two bounced, one drawn");
}

/// CR 603.10a — the reverse order: the Bear is put onto the battlefield first.
#[test]
fn cr_603_10a_port_mage_sees_the_creature_bounced_with_it_either_order() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::dour_port_mage());
    let hand = g.players[0].hand.len();
    cast_free(&mut g, catalog::evacuation());
    assert_eq!(g.players[0].hand.len(), hand + 2 + 1, "two bounced, one drawn");
}

/// CR 603.10a — Nadier's Nightblade bounced by Evacuation with two tokens.
#[test]
fn cr_603_10a_nightblade_sees_the_tokens_bounced_with_it() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::nadiers_nightblade());
    for _ in 0..2 {
        g.add_token_to_battlefield(0, &crabomination_base::tokens::spirit_token());
    }
    cast_free(&mut g, catalog::evacuation());
    assert_eq!((g.players[0].life, g.players[1].life), (22, 18));
}

/// CR 603.2c / 603.6 — "whenever another creature you control leaves the
/// battlefield without dying" is per creature, not "one or more": Hibernation
/// bouncing two Bears grows Imperial Cosmographer twice (four counters).
/// Bug fix: the kind didn't fan out, so a batch fired once.
#[test]
fn cr_603_2c_a_per_creature_leaves_trigger_fires_per_bounced_creature() {
    let mut g = main_phase();
    let cosmo = g.add_card_to_battlefield(0, catalog::imperial_cosmographer());
    for _ in 0..2 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    let hib = g.add_card_to_hand(0, catalog::hibernation());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: hib, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    let c = g.battlefield_find(cosmo).expect("Cosmographer stays");
    assert_eq!(c.counter_count(crabomination::card::CounterType::PlusOnePlusOne), 4);
}

/// CR 603.10a — Genku, destroyed by Wrath of God with a Bear, saw the Bear (a
/// nontoken permanent) leave: one token, made after the Wrath.
#[test]
fn cr_603_10a_genku_sees_the_bear_a_wrath_kills_with_it() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::genku_future_shaper());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    cast_free(&mut g, catalog::wrath_of_god());
    assert_eq!(g.battlefield.len(), 1, "one Genku token");
    assert!(g.battlefield[0].is_token);
}

/// CR 603.10a — every per-object exile loop opens the leaves batch: Ghostway
/// exiles Nadier's Nightblade ahead of two tokens, and it still sees both go.
#[test]
fn cr_603_10a_a_flicker_all_exiles_its_permanents_together() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::nadiers_nightblade());
    for _ in 0..2 {
        g.add_token_to_battlefield(0, &crabomination_base::tokens::spirit_token());
    }
    cast_free(&mut g, catalog::ghostway());
    assert_eq!((g.players[0].life, g.players[1].life), (22, 18));
}

/// CR 603.10a / 704.3 — the same look-back off one state-based sweep: Sweltering
/// Suns' damage kills Nadier's Nightblade and two tokens together; it drains
/// once per token, not again on a later dispatch of the same deaths.
#[test]
fn cr_603_10a_nightblade_sees_the_tokens_one_sweep_kills_with_it() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::nadiers_nightblade());
    for _ in 0..2 {
        g.add_token_to_battlefield(0, &crabomination_base::tokens::spirit_token());
    }
    let suns = g.add_card_to_hand(0, catalog::sweltering_suns());
    g.players[0].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastSpell { card_id: suns, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield.is_empty());
    assert_eq!((g.players[0].life, g.players[1].life), (22, 18));
}

/// CR 603.10a — Stormfront Riders bounced by Evacuation ahead of a Bear sees
/// both returns (its own and the Bear's): two Soldiers.
#[test]
fn cr_603_10a_stormfront_riders_sees_the_creature_bounced_after_it() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::stormfront_riders());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    cast_free(&mut g, catalog::evacuation());
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 2);
}

/// CR 101.4 — Sothera, the Supervoid: every opponent chooses, then each chosen
/// creature is exiled (one per opponent of a three-seat pod).
#[test]
fn sothera_each_opponent_exiles_one_creature() {
    let mut g = multi_player_game(3);
    stock_libraries(&mut g, 5);
    g.add_card_to_battlefield(0, catalog::sothera_the_supervoid());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs: Vec<_> = (1..3).map(|p| g.add_card_to_battlefield(p, catalog::grizzly_bears())).collect();
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::types::Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert!(theirs.iter().all(|id| g.exile.iter().any(|c| c.id == *id)));
}
