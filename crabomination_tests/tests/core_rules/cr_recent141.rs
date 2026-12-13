//! The hundred-third Commander run: CR 113.10b / 613.1f — a permanent that
//! lost all abilities has no static abilities left, including the rules-
//! modifying ones read at a funnel rather than through the layers.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::Target;
use crabomination::game::*;

/// Turn `victim` into a 1/1 Frog with no abilities (Turn to Frog, seat 1's).
fn frog(g: &mut GameState, victim: CardId) {
    let frog = catalog::turn_to_frog();
    let fx = frog.effect.clone();
    let src = g.add_card_to_battlefield(1, frog);
    g.resolve_effect(&fx, &EffectContext::for_ability(src, 1, Some(Target::Permanent(victim)))).expect("frog");
}

/// One +1/+1 counter on `bear`, put there by seat 0.
fn counter_on(g: &mut GameState, bear: CardId) -> u32 {
    let src = bear;
    g.resolve_effect(
        &Effect::AddCounter { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
        &EffectContext::for_ability(src, 0, Some(Target::Permanent(bear))),
    )
    .expect("counter");
    g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne)
}

/// CR 613.1f — a frogged Corpsejack Menace doubles no counters (the doubler
/// table read the printed static).
#[test]
fn cr_613_1f_a_stripped_corpsejack_menace_doubles_nothing() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let menace = g.add_card_to_battlefield(0, catalog::corpsejack_menace());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        if stripped {
            frog(&mut g, menace);
        }
        assert_eq!(counter_on(&mut g, bear), if stripped { 1 } else { 2 }, "stripped: {stripped}");
    }
}

/// CR 613.1f — the same for a doubler asked through `active_static`
/// (Witherbloom Pestseed's "twice that many of each kind").
#[test]
fn cr_613_1f_a_stripped_counter_doubler_creature_doubles_nothing() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let seed = g.add_card_to_battlefield(0, catalog::witherbloom_pestseed());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        if stripped {
            frog(&mut g, seed);
        }
        assert_eq!(counter_on(&mut g, bear), if stripped { 1 } else { 2 }, "stripped: {stripped}");
    }
}

/// CR 113.10b — a frogged Melira, Sylvok Outcast no longer stops poison
/// (`player_has_static` read the printed list).
#[test]
fn cr_113_10b_a_stripped_melira_lets_poison_through() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let melira = g.add_card_to_battlefield(0, catalog::melira_sylvok_outcast());
        if stripped {
            frog(&mut g, melira);
        }
        let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.resolve_effect(
            &Effect::AddPoison { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::Const(2) },
            &EffectContext::for_ability(src, 1, None),
        )
        .expect("poison");
        assert_eq!(g.players[0].poison_counters, if stripped { 2 } else { 0 }, "stripped: {stripped}");
    }
}

/// CR 113.10b — a frogged Platinum Angel no longer stops its controller
/// losing at 0 life (the can't-lose funnel read the printed list).
#[test]
fn cr_113_10b_a_stripped_platinum_angel_lets_you_lose() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let angel = g.add_card_to_battlefield(0, catalog::platinum_angel());
        if stripped {
            frog(&mut g, angel);
        }
        g.players[0].life = 0;
        g.check_state_based_actions();
        assert_eq!(g.is_game_over(), stripped, "stripped: {stripped}");
    }
}

/// CR 614.1 + 113.10b — a frogged Kalitas exiles no dying opponent's
/// creature: it goes to the graveyard.
#[test]
fn cr_113_10b_a_stripped_kalitas_exiles_nothing() {
    for stripped in [false, true] {
        let mut g = two_player_game();
        let kalitas = g.add_card_to_battlefield(0, catalog::kalitas_traitor_of_ghet());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        if stripped {
            frog(&mut g, kalitas);
        }
        g.resolve_effect(
            &Effect::Destroy { what: Selector::Target(0) },
            &EffectContext::for_ability(kalitas, 0, Some(Target::Permanent(bear))),
        )
        .expect("destroy");
        assert_eq!(g.players[1].graveyard.iter().any(|c| c.id == bear), stripped, "stripped: {stripped}");
    }
}
