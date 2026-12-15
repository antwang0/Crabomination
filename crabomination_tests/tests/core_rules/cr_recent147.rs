//! The hundred-sixteenth Commander run: CR 113.10b / 722.2a — a station
//! card's `{N+}` bands are the permanent's own abilities, so a permanent that
//! lost all abilities has none of them.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;

/// Turn `victim` into a 1/1 Frog with no abilities (Turn to Frog, seat 1's).
fn frog(g: &mut GameState, victim: CardId) {
    let frog = catalog::turn_to_frog();
    let fx = frog.effect.clone();
    let src = g.add_card_to_battlefield(1, frog);
    g.resolve_effect(&fx, &EffectContext::for_ability(src, 1, Some(Target::Permanent(victim)))).expect("frog");
}

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

fn warriors(g: &GameState) -> usize {
    g.battlefield.iter().filter(|c| c.definition.name == "Klingon Warrior").count()
}

/// CR 113.10b / 722.2a — a frogged D-7 Battle Cruiser at 3 charge counters
/// makes no Warrior at the beginning of combat.
#[test]
fn cr_113_10b_a_stripped_station_card_has_no_band_trigger() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let ship = g.add_card_to_battlefield(0, catalog::d_7_battle_cruiser());
        g.battlefield_find_mut(ship).unwrap().add_counters(CounterType::Charge, 3);
        if stripped {
            frog(&mut g, ship);
        }
        advance_to(&mut g, TurnStep::BeginCombat);
        drain_stack(&mut g);
        assert_eq!(warriors(&g), usize::from(!stripped), "stripped: {stripped}");
    }
}

/// CR 113.10b / 722.2 — a frogged Hearthhull at 8 charge counters is a 1/1
/// with neither the 8+ band's flying nor the 2+ band's activated ability.
#[test]
fn cr_113_10b_a_stripped_station_card_has_no_band_keyword_or_activation() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let hh = g.add_card_to_battlefield(0, catalog::hearthhull_the_worldseed());
        g.add_card_to_battlefield(0, catalog::forest());
        g.battlefield_find_mut(hh).unwrap().add_counters(CounterType::Charge, 8);
        if stripped {
            frog(&mut g, hh);
        }
        let cp = g.computed_permanent(hh).unwrap();
        assert_eq!(cp.keywords().contains(&Keyword::Flying), !stripped, "flying, stripped: {stripped}");
        assert_eq!((cp.power, cp.toughness), if stripped { (1, 1) } else { (6, 7) });
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.clear_sickness(hh);
        g.players[0].mana_pool.add_colorless(1);
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: hh,
            ability_index: 1,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        });
        assert_eq!(r.is_err(), stripped, "2+ ability, stripped: {stripped}: {r:?}");
    }
}

/// CR 601.2c — a cast naming slots 1+ but not a required slot 0 is refused:
/// Reckless Spite announcing `[None, a, b]` passed the slot count and cast,
/// its slot-0 destroy aimed at nobody. Naming slot 0 casts.
#[test]
fn cr_601_2c_a_slot_1_target_does_not_stand_in_for_slot_0() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spite = g.add_card_to_hand(0, catalog::reckless_spite());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 3);
    let cast = |target, additional_targets| GameAction::CastSpell {
        card_id: spite,
        target,
        additional_targets,
        mode: None,
        x_value: None,
    };
    let err = g.perform_action(cast(None, vec![Target::Permanent(a), Target::Permanent(b)]));
    assert!(err.is_err(), "slot 1 alone: {err:?}");
    assert!(g.stack.is_empty() && g.players[0].hand.iter().any(|c| c.id == spite), "nothing was cast");
    g.perform_action(cast(Some(Target::Permanent(a)), vec![Target::Permanent(b)])).expect("both slots");
    assert_eq!(g.stack.len(), 1);
}
