//! Long-deferred primitive cards (TODO.md "need new primitives" list):
//! Pulmonic Sliver, Twilight Prophet, Goblin Welder, Gilt-Leaf Archdruid.
//! Tests in `tests/recent104.rs`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType, EventKind, EventScope, EventSpec,
    Keyword, SelectionRequirement, Selector, StaticAbility, Subtypes, TriggeredAbility, Value,
};
use crate::effect::shortcut::target_filtered;
use crate::effect::{Duration, Effect, PlayerRef, Predicate, StaticEffect};
use crate::mana::{b, cost, g, generic, r, u, w};

/// Pulmonic Sliver — {3}{W}{W} 3/3 Sliver. All Sliver creatures have flying.
/// All Slivers may go to their owner's library top instead of the graveyard.
pub fn pulmonic_sliver() -> CardDefinition {
    let slivers = SelectionRequirement::HasCreatureType(CreatureType::Sliver);
    CardDefinition {
        name: "Pulmonic Sliver",
        cost: cost(&[generic(3), w(), w()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Sliver],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        static_abilities: vec![
            StaticAbility {
                description: "All Sliver creatures have flying.",
                effect: StaticEffect::GrantKeyword {
                    applies_to: Selector::EachPermanent(slivers.clone()),
                    keyword: Keyword::Flying,
                },
            },
            StaticAbility {
                description: "All Slivers may be put on top of their owner's library instead of \
                              a graveyard.",
                effect: StaticEffect::DiesToLibraryTopInstead { filter: slivers, may: true },
            },
        ],
        ..Default::default()
    }
}

/// Twilight Prophet — {2}{B}{B} 2/4 Vampire Cleric. Flying, Ascend; at your
/// upkeep with the city's blessing, reveal top to hand and drain its MV.
pub fn twilight_prophet() -> CardDefinition {
    CardDefinition {
        name: "Twilight Prophet",
        cost: cost(&[generic(2), b(), b()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Vampire, CreatureType::Cleric],
            ..Default::default()
        },
        power: 2,
        toughness: 4,
        keywords: vec![Keyword::Flying],
        static_abilities: vec![crate::sets::ascend()],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(crate::game::TurnStep::Upkeep),
                    EventScope::YourControl,
                )
                .with_filter(Predicate::HasCityBlessing {
                    who: PlayerRef::You,
                }),
                effect: Effect::RevealTopToHandLoseMv {
                    who: PlayerRef::EachOpponent,
                    you_gain: true,
                },
            },
        ],
        ..Default::default()
    }
}

/// Goblin Welder — {R} 1/1 Goblin Artificer. {T}: choose target artifact a
/// player controls and target artifact card in that player's graveyard; if
/// both are still legal, that player swaps them (CR 601.2c cross-slot).
pub fn goblin_welder() -> CardDefinition {
    CardDefinition {
        name: "Goblin Welder",
        cost: cost(&[r()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Goblin, CreatureType::Artificer],
            ..Default::default()
        },
        power: 1,
        toughness: 1,
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::WeldArtifacts {
                a: target_filtered(SelectionRequirement::Artifact),
                b: Selector::TargetFiltered {
                    slot: 1,
                    filter: SelectionRequirement::Artifact
                        .and(SelectionRequirement::InGraveyard)
                        .and(SelectionRequirement::InGraveyardOfTargetSlotController(0)),
                },
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Paradox Haze — {2}{U} Aura, enchant player. At the beginning of the
/// enchanted player's first upkeep each turn, that player gets an additional
/// upkeep step after this one (CR 500.9).
pub fn paradox_haze() -> CardDefinition {
    CardDefinition {
        name: "Paradox Haze",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Enchantment],
        subtypes: crate::card::Subtypes {
            enchantment_subtypes: vec![crate::card::EnchantmentSubtype::Aura],
            ..Default::default()
        },
        effect: Effect::Attach {
            what: Selector::This,
            to: target_filtered(SelectionRequirement::Player),
        },
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(crate::game::TurnStep::Upkeep),
                EventScope::AnyPlayer,
            )
            .with_filter(Predicate::All(vec![
                Predicate::IsTurnOf(PlayerRef::EnchantedPlayer),
                Predicate::IsFirstUpkeepThisTurn,
            ])),
            effect: Effect::AdditionalUpkeepStep { count: Value::ONE },
        }],
        ..Default::default()
    }
}

/// Gilt-Leaf Archdruid — {3}{G}{G} 3/3 Elf Druid. Cast a Druid spell: you may
/// draw.
/// Tap seven untapped Druids you control: steal target player's lands.
pub fn gilt_leaf_archdruid() -> CardDefinition {
    let druids = SelectionRequirement::Creature
        .and(SelectionRequirement::HasCreatureType(CreatureType::Druid));
    CardDefinition {
        name: "Gilt-Leaf Archdruid",
        cost: cost(&[generic(3), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elf, CreatureType::Druid],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(
                Predicate::CastSpellMatches(SelectionRequirement::HasCreatureType(
                    CreatureType::Druid,
                )),
            ),
            effect: Effect::MayDo {
                description: "Draw a card?".into(),
                body: Box::new(Effect::Draw {
                    who: Selector::You,
                    amount: Value::ONE,
                }),
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_n_filter: Some((druids, 7)),
            effect: Effect::GainControl {
                what: Selector::ControlledBy {
                    who: PlayerRef::Target(0),
                    filter: SelectionRequirement::Land,
                },
                to: None,
                duration: Duration::Permanent,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Centaur of Attention — {3}{G}{G} 3/3. CR 706.8: it stores five d6 results,
/// rerolls them each combat, and grows by its biggest matching set.
pub fn centaur_of_attention() -> CardDefinition {
    CardDefinition {
        name: "Centaur of Attention",
        cost: cost(&[generic(3), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Centaur, CreatureType::Performer],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
                effect: Effect::RollAndStoreDice {
                    what: Selector::This,
                    count: Value::Const(5),
                    sides: 6,
                },
            },
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(crate::game::TurnStep::BeginCombat),
                    EventScope::YourControl,
                ),
                effect: Effect::MayDo {
                    description: "Reroll any number of stored results?".into(),
                    body: Box::new(Effect::RerollStoredResults { what: Selector::This }),
                },
            },
        ],
        static_abilities: vec![StaticAbility {
            description: "Centaur of Attention gets +X/+X, where X is the greatest number of \
                          stored results on it of the same value.",
            effect: StaticEffect::PumpSelfByValue {
                amount: Value::GreatestSameStoredResult,
                per_power: 1,
                per_toughness: 1,
            },
        }],
        ..Default::default()
    }
}
