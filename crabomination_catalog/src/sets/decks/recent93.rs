//! Blue Wizard payoffs (batch 4). All ride existing primitives (tap-other
//! costs, `LookPickToHand`, kicker-conditional ETB, the I/S-graveyard CDA).
//! Tests in `tests/recent93.rs`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType, DynamicPt, Effect, EventKind,
    EventScope, EventSpec, Keyword, Predicate, SelectionRequirement as R, Selector, Subtypes,
    Supertype, TriggeredAbility, Value,
};
use crate::effect::shortcut::{draw, etb, target_filtered};
use crate::effect::{PlayerRef, ZoneDest};
use crate::mana::{Color, cost, generic, r, u, x};

/// Galecaster Colossus — {5}{U}{U} 5/6 Giant Wizard. Tap an untapped Wizard you
/// control: return target nonland permanent you don't control to its owner's
/// hand.
pub fn galecaster_colossus() -> CardDefinition {
    CardDefinition {
        name: "Galecaster Colossus",
        cost: cost(&[generic(5), u(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Giant, CreatureType::Wizard],
            ..Default::default()
        },
        power: 5,
        toughness: 6,
        activated_abilities: vec![ActivatedAbility {
            tap_other_may_be_source: true,
            tap_other_filter: Some(R::HasCreatureType(CreatureType::Wizard)),
            effect: Effect::Move {
                what: target_filtered(R::Permanent.and(R::Nonland).and(R::ControlledByYou.negate())),
                to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Gadwick, the Wizened — {X}{U}{U}{U} 3/3 Human Wizard. Enters → draw X. Cast a
/// blue spell → tap target nonland permanent an opponent controls.
pub fn gadwick_the_wizened() -> CardDefinition {
    CardDefinition {
        name: "Gadwick, the Wizened",
        cost: cost(&[x(), u(), u(), u()]),
        card_types: vec![CardType::Creature],
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Wizard],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        triggered_abilities: vec![
            etb(Effect::Draw {
                who: Selector::You,
                amount: Value::XFromCost,
            }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(
                    Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::HasColor(Color::Blue),
                    },
                ),
                effect: Effect::Tap {
                    what: target_filtered(
                        R::Permanent.and(R::Nonland).and(R::ControlledByOpponent),
                    ),
                },
            },
        ],
        ..Default::default()
    }
}

/// Sphinx of Lost Truths — {3}{U}{U} 3/5 Sphinx, flying, Kicker {1}{U}. Enters →
/// draw three, then if it wasn't kicked, discard three.
pub fn sphinx_of_lost_truths() -> CardDefinition {
    CardDefinition {
        name: "Sphinx of Lost Truths",
        cost: cost(&[generic(3), u(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Sphinx],
            ..Default::default()
        },
        power: 3,
        toughness: 5,
        keywords: vec![Keyword::Flying, Keyword::Kicker(cost(&[generic(1), u()]))],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            draw(3),
            Effect::If {
                cond: Predicate::SpellWasKicked,
                then: Box::new(Effect::Noop),
                else_: Box::new(Effect::Discard {
                    who: Selector::You,
                    amount: Value::Const(3),
                    random: false,
                }),
            },
        ]))],
        ..Default::default()
    }
}

/// Rielle, the Everwise — {1}{U}{R} 0/3 Human Wizard. Gets +1/+0 for each
/// instant/sorcery card in your graveyard. Whenever you discard one or more
/// cards for the first time each turn, draw that many cards.
pub fn rielle_the_everwise() -> CardDefinition {
    CardDefinition {
        name: "Rielle, the Everwise",
        cost: cost(&[generic(1), u(), r()]),
        card_types: vec![CardType::Creature],
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Wizard],
            ..Default::default()
        },
        power: 0,
        toughness: 3,
        dynamic_pt: Some(crate::card::DynamicPt::Gets(Box::new(DynamicPt::InstantsSorceriesInControllerGraveyard { base_t: 3 }))),
        // `DiscardedOneOrMore` fires once per resolution and carries the
        // count. "For the first time each turn" is this batch being every
        // discard you've made this turn — not merely Rielle's first trigger
        // (a discard before she entered still counts).
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DiscardedOneOrMore, EventScope::YourControl)
                .with_filter(Predicate::ValueAtMost(
                    Value::CardsDiscardedThisTurn(PlayerRef::You),
                    Value::TriggerEventAmount,
                ))
                .once_per_turn(),
            effect: Effect::Draw { who: Selector::You, amount: Value::TriggerEventAmount },
        }],
        ..Default::default()
    }
}
