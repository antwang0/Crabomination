//! The seventy-third Commander run: CR 118.3 — a "you may pay" mana cost the
//! seat has no way to pay isn't asked.

use crabomination::catalog;
use crabomination::decision::{DecisionAnswer as A, ScriptedDecider};
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::*;
use crabomination::mana::{cost, generic};

/// "You may pay {1}. If you do, draw", then "you may draw". The script's first
/// answer (`false`) goes to whichever ask comes first.
fn pay_then_may_draw() -> Effect {
    let draw = || Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE });
    Effect::Seq(vec![
        Effect::MayPay { description: "Pay {1}?".into(), mana_cost: cost(&[generic(1)]), body: draw(), else_: None },
        Effect::MayDo { description: "Draw?".into(), body: draw() },
    ])
}

fn run(tapped: bool) -> usize {
    run_with(pay_then_may_draw(), 0, tapped)
}

/// Resolves `effect` for seat 0 with one Forest under `forest_seat`, scripted
/// `false` then `true`; returns seat 0's hand size.
fn run_with(effect: Effect, forest_seat: usize, tapped: bool) -> usize {
    let mut g = two_player_game();
    g.players[0].hand.clear();
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let forest = g.add_card_to_battlefield(forest_seat, catalog::forest());
    g.battlefield_find_mut(forest).expect("forest").tapped = tapped;
    g.decider = Box::new(ScriptedDecider::new([A::Bool(false), A::Bool(true)]));
    g.resolve_effect(&effect, &EffectContext::for_ability(forest, 0, None)).expect("resolves");
    g.players[0].hand.len()
}

/// CR 118.3 — a player can't pay a cost without the resources to pay it, so
/// a seat with an empty pool and every mana source tapped isn't asked: the
/// `false` reaches the next "may" (an exhausted seat answered one ask per
/// Animation Module trigger — 7,414 asks in pod seed 31202).
#[test]
fn cr_118_3_an_unpayable_may_pay_mana_cost_is_not_asked() {
    assert_eq!(run(true), 0, "no source: the MayDo took the decline");
    assert_eq!(run(false), 1, "an untapped Forest: the MayPay took it");
}

/// CR 118.3 — the rhystic tax ("unless that player pays {1}", Rhystic Study)
/// skips a taxed seat with no way to pay; one with an untapped Forest is asked.
#[test]
fn cr_118_3_an_unpayable_rhystic_tax_is_not_asked() {
    use crabomination::card::WardCost;
    use crabomination::effect::PlayerRef;
    let tax = || {
        Effect::Seq(vec![
            Effect::UnlessPlayerPays {
                who: PlayerRef::EachOpponent,
                cost: WardCost::Mana(cost(&[generic(1)])),
                then: Box::new(Effect::Noop),
                if_paid: None,
            },
            Effect::MayDo {
                description: "Draw?".into(),
                body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
            },
        ])
    };
    assert_eq!(run_with(tax(), 1, true), 0, "the tapped-out opponent wasn't asked");
    assert_eq!(run_with(tax(), 1, false), 1, "the opponent with a Forest was");
}

/// CR 119.4 — a player can pay life only if their life total is at least the
/// payment: at 3 life "you may pay 5 life" isn't asked.
#[test]
fn cr_119_4_a_may_pay_life_the_seat_lacks_is_not_asked() {
    let draw = || Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE });
    let run = |life: i32| {
        let mut g = two_player_game();
        g.players[0].hand.clear();
        g.players[0].life = life;
        for _ in 0..3 {
            g.add_card_to_library(0, catalog::island());
        }
        let effect = Effect::Seq(vec![
            Effect::MayPayLife { description: "Pay 5 life?".into(), amount: Value::Const(5), body: draw(), else_: None },
            Effect::MayDo { description: "Draw?".into(), body: draw() },
        ]);
        g.decider = Box::new(ScriptedDecider::new([A::Bool(false), A::Bool(true)]));
        g.resolve_effect(&effect, &EffectContext::for_ability(crabomination::card::CardId(0), 0, None)).expect("resolves");
        g.players[0].hand.len()
    };
    assert_eq!(run(3), 0, "3 life: the MayDo took the decline");
    assert_eq!(run(20), 1, "20 life: the MayPayLife took it");
}

/// CR 119.4 — Sirocco's "pay 4 life to keep it" per card: at 5 life the
/// second card isn't offered once the first is paid for, so the script's
/// `false` reaches the trailing "may".
#[test]
fn cr_119_4_sirocco_stops_asking_once_the_life_is_spent() {
    use crabomination::card::{CardType, SelectionRequirement as R};
    use crabomination::effect::PlayerRef;
    use crabomination::mana::Color;
    let mut g = two_player_game();
    g.players[0].hand.clear();
    g.players[0].life = 5;
    g.add_card_to_hand(0, catalog::counterspell());
    g.add_card_to_hand(0, catalog::counterspell());
    g.add_card_to_library(0, catalog::island());
    let effect = Effect::Seq(vec![
        Effect::RevealHandDiscardMatchingUnlessPayLife {
            who: PlayerRef::You,
            filter: R::HasColor(Color::Blue).and(R::HasCardType(CardType::Instant)),
            life: 4,
        },
        Effect::MayDo {
            description: "Draw?".into(),
            body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
        },
    ]);
    g.decider = Box::new(ScriptedDecider::new([A::Bool(true), A::Bool(false), A::Bool(true)]));
    g.resolve_effect(&effect, &EffectContext::for_ability(crabomination::card::CardId(0), 0, None)).expect("resolves");
    assert_eq!(g.players[0].life, 1, "one card kept for 4 life");
    assert_eq!(g.players[0].hand.len(), 1, "the other discarded unasked, and the MayDo took the `false`");
}
