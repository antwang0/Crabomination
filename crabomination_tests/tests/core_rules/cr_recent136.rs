//! The eighty-sixth Commander run: CR 400.7 last-known information for a
//! resolving ability whose source left and came back under the same id.

use crabomination::card::{ActivatedAbility, CardDefinition, CardType, Keyword};
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

/// A 2/2 persist creature: "Sacrifice this: you gain life equal to its
/// power" (or toughness).
fn persister(read: fn(Box<Selector>) -> Value) -> CardDefinition {
    CardDefinition {
        name: "Test Persister",
        card_types: vec![CardType::Creature],
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Persist],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::GainLife { who: Selector::You, amount: read(Box::new(Selector::This)) },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// CR 400.7 / 608.2h — "its power" on a sacrificed source reads the object
/// that was sacrificed (2/2), not the 1/1 persist returned under the same id.
/// Bug fix: `Value::PowerOf(This)` / `ToughnessOf(This)` read the live 1/1.
#[test]
fn cr_400_7_sacrificed_source_back_by_persist_reads_its_lki() {
    for read in [Value::PowerOf as fn(Box<Selector>) -> Value, Value::ToughnessOf] {
        let mut g = main_phase();
        let id = g.add_card_to_battlefield(0, persister(read));
        let life = g.players[0].life;
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("activates");
        drain_stack(&mut g);
        assert!(g.battlefield_find(id).is_some(), "persisted back");
        assert_eq!(g.players[0].life, life + 2, "the sacrificed 2/2, not the returned 1/1");
    }
}
