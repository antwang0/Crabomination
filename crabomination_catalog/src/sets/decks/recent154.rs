//! A cross-set wave (BLB / DSK / OTJ): an impulse Otter, a life-loss-matters
//! Gecko, an ETB value enchantment, and a graveyard-affinity Crab. All ride
//! existing primitives. Tests in `crabomination/src/tests/recent154.rs`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType, Keyword, MayPlayDuration, Predicate,
    SelectionRequirement as R, Selector, StaticAbility, Subtypes, Value,
};
use crate::effect::shortcut::etb;
use crate::effect::{
    Effect, EventKind, EventScope, EventSpec, ManaPayload, PlayerRef, StaticEffect,
};
use crate::mana::{Color, b, cost, generic, r, u};

/// Harnesser of Storms — {2}{R} 1/4 Otter Wizard. Once each turn, when you cast a
/// noncreature or Otter spell, impulse the top card (playable until end of turn).
pub fn harnesser_of_storms() -> CardDefinition {
    CardDefinition {
        name: "Harnesser of Storms",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Otter, CreatureType::Wizard],
            ..Default::default()
        },
        power: 1,
        toughness: 4,
        triggered_abilities: vec![crate::card::TriggeredAbility {
            event: EventSpec {
                once_per_turn: true,
                once_per_batch: false,
                ..EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(
                    Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::Not(std::sync::Arc::new(R::Creature))
                            .or(R::HasCreatureType(CreatureType::Otter)),
                    },
                )
            },
            // "you may exile the top card of your library".
            effect: Effect::MayDo {
                description: "Exile the top card of your library?".into(),
                body: Box::new(Effect::ExileTopAndGrantMayPlay {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    duration: MayPlayDuration::EndOfThisTurn,
                    pay_any_color: false,
                    max_mana_value: None,
                    pay_own_cost: true,
                    uncast_penalty: None,
                }),
            },
        }],
        ..Default::default()
    }
}

/// Flamecache Gecko — {1}{R} 2/2 Lizard Warlock. ETB: if an opponent lost life
/// this turn, add {B}{R}. {1}{R}, discard a card: draw a card.
pub fn flamecache_gecko() -> CardDefinition {
    CardDefinition {
        name: "Flamecache Gecko",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Lizard, CreatureType::Warlock],
            ..Default::default()
        },
        power: 2,
        toughness: 2,
        triggered_abilities: vec![crate::effect::shortcut::intervening_if(etb(Effect::If {
            cond: Predicate::PlayerLostLifeThisTurn {
                who: PlayerRef::EachOpponent,
            },
            then: Box::new(Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![Color::Black, Color::Red]),
            }),
            else_: Box::new(Effect::Noop),
        }))],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), r()]),
            discard_cost: Some((R::Any, 1)),
            effect: Effect::Draw {
                who: Selector::You,
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Intimidation Campaign — {1}{U}{B} Enchantment. ETB: each opponent loses 1
/// life, you gain 1, and you draw a card; and the commit-a-crime self-bounce,
/// which the doc claimed was omitted "the engine has no crime tracker yet"
/// long after `EventKind::CommittedCrime` landed and this card started using
/// it two fields below.
pub fn intimidation_campaign() -> CardDefinition {
    CardDefinition {
        name: "Intimidation Campaign",
        cost: cost(&[generic(1), u(), b()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![
            etb(Effect::Seq(vec![
                Effect::LoseLife {
                    who: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::ONE,
                },
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::ONE,
                },
                Effect::Draw {
                    who: Selector::You,
                    amount: Value::ONE,
                },
            ])),
            // "Whenever you commit a crime, you may return this enchantment
            // to its owner's hand."
            crate::card::TriggeredAbility {
                event: crate::effect::EventSpec::new(
                    crate::effect::EventKind::CommittedCrime,
                    crate::effect::EventScope::YourControl,
                ),
                effect: Effect::MayDo {
                    description: "return Intimidation Campaign to your hand".into(),
                    body: Box::new(Effect::Move {
                        what: Selector::This,
                        to: crate::effect::ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                    }),
                },
            },
        ],
        ..Default::default()
    }
}

/// Eddymurk Crab — {5}{U}{U} 5/5 Elemental Crab with flash. Costs {1} less per
/// instant/sorcery in your graveyard. Enters tapped if it's not your turn. ETB
/// taps up to two target creatures.
pub fn eddymurk_crab() -> CardDefinition {
    CardDefinition {
        name: "Eddymurk Crab",
        cost: cost(&[generic(5), u(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elemental, CreatureType::Crab],
            ..Default::default()
        },
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Flash],
        affinity_graveyard_filter: Some(
            R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)),
        ),
        static_abilities: vec![StaticAbility {
            description: "Enters tapped if it's not your turn.",
            effect: StaticEffect::EntersTappedUnless {
                applies_to: Selector::This,
                condition: Predicate::IsTurnOf(PlayerRef::You),
            },
        }],
        // CR 115.1b — "up to two target creatures": real slots.
        triggered_abilities: vec![etb(Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 0,
            filter: R::Creature,
            effect: Box::new(Effect::Tap { what: Selector::Target(0) }),
        })],
        ..Default::default()
    }
}
