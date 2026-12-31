//! Mirrodin (MRD) gap batch 6 — the last of the blue/artifact rares. Tests in
//! `recent_a/mrd`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope,
    EventSpec, LandType, Predicate, SelectionRequirement as R, Selector, Subtypes,
    TriggeredAbility, Value,
};
use crate::effect::shortcut::{etb, target_filtered};
use crate::effect::{Duration, Effect, ManaPayload, PlayerRef};
use crate::game::TurnStep;
use crate::mana::{ManaCost, b, cost, generic, r, u};

fn artifact(name: &'static str, mana: ManaCost) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Artifact],
        ..Default::default()
    }
}

/// Extraplanar Lens — imprints a land; every land sharing its name pays double.
pub fn extraplanar_lens() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::MayDo {
                description: "Exile a land you control with this?".into(),
                body: Box::new(Effect::ExileWithSource {
                    what: target_filtered(R::Land.and(R::ControlledByYou)),
                }),
            }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::TappedForMana, EventScope::AnyPlayer).with_filter(
                    Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::Land.and(R::SameNameAsExiledWithSource),
                    },
                ),
                effect: Effect::AddMana {
                    who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource)),
                    pool: ManaPayload::AnyTypeTriggerSourceProduces,
                },
            },
        ],
        ..artifact("Extraplanar Lens", cost(&[generic(3)]))
    }
}

/// Quicksilver Fountain — floods the board one land at a time.
pub fn quicksilver_fountain() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(TurnStep::Upkeep),
                    EventScope::AnyPlayer,
                ),
                // CR 305.7 / 611.2b — the land is an Island (its other land
                // types gone) while the counter stays, Fountain or not.
                effect: Effect::AsPlayer {
                    who: crate::effect::PlayerRef::ActivePlayer,
                    body: Box::new(Effect::Seq(vec![
                    Effect::AddCounter {
                        what: Selector::TargetFiltered {
                            slot: 0,
                            // "target non-Island land they control" — the upkeep player's.
                            filter: R::Land
                                .and(R::Not(std::sync::Arc::new(R::HasLandType(LandType::Island))))
                                .and(R::ControlledByActivePlayer),
                        },
                        kind: CounterType::Flood,
                        amount: Value::ONE,
                    },
                    Effect::BecomeBasicLand {
                        what: Selector::Target(0),
                        land_type: LandType::Island,
                        duration: crate::effect::Duration::WhileHasCounter(CounterType::Flood),
                    },
                ])),
                },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer)
                    .with_filter(Predicate::Not(Box::new(Predicate::SelectorExists(
                        Selector::EachPermanent(
                            R::Land.and(R::Not(std::sync::Arc::new(R::HasLandType(LandType::Island)))),
                        ),
                    )))),
                // Only the flood counters go.
                effect: Effect::ForEach {
                    selector: Selector::EachPermanent(R::Land.and(R::WithCounter(CounterType::Flood))),
                    body: Box::new(Effect::RemoveCounter {
                        what: Selector::TriggerSource,
                        kind: CounterType::Flood,
                        amount: Value::CountersOn {
                            what: std::sync::Arc::new(Selector::TriggerSource),
                            kind: CounterType::Flood,
                        },
                    }),
                },
            },
        ],
        ..artifact("Quicksilver Fountain", cost(&[generic(3)]))
    }
}

/// Timesifter — every upkeep, the top of the decks bids for an extra turn.
pub fn timesifter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(TurnStep::Upkeep),
                EventScope::AnyPlayer,
            ),
            effect: Effect::ExileTopGreatestManaValueTakesExtraTurn,
        }],
        ..artifact("Timesifter", cost(&[generic(5)]))
    }
}

/// Proteus Staff — bottoms a creature and digs its controller a new one.
pub fn proteus_staff() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), u()]),
            tap_cost: true,
            sorcery_speed: true,
            effect: Effect::BottomThenRevealUntilCreature {
                what: target_filtered(R::Creature),
            },
            ..Default::default()
        }],
        ..artifact("Proteus Staff", cost(&[generic(3)]))
    }
}

/// Quicksilver Elemental — borrows every activated ability on the table, and
/// blue mana pays the colored pips of any ability it has, printed, borrowed
/// or granted (`SpendColorAsAnyForOwnAbilities`, CR 609.4b).
pub fn quicksilver_elemental() -> CardDefinition {
    CardDefinition {
        name: "Quicksilver Elemental",
        cost: cost(&[generic(3), u(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elemental],
            ..Default::default()
        },
        power: 3,
        toughness: 4,
        static_abilities: vec![crate::card::StaticAbility {
            description: "You may spend blue mana as though it were mana of any color to pay the activation costs of this creature's abilities.",
            effect: crate::effect::StaticEffect::SpendColorAsAnyForOwnAbilities { color: crate::mana::Color::Blue },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            effect: Effect::GainAllActivatedAbilitiesOf {
                what: target_filtered(R::Creature),
                duration: Duration::EndOfTurn,
                to: None,
                spend_as_any: None,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Mindslaver — {4}, {T}, sacrifice: take the wheel on a player's next turn.
pub fn mindslaver() -> CardDefinition {
    CardDefinition {
        supertypes: vec![crate::card::Supertype::Legendary],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4)]),
            tap_cost: true,
            sac_cost: true,
            effect: Effect::ControlPlayerNextTurn {
                who: PlayerRef::Target(0),
            },
            ..Default::default()
        }],
        ..artifact("Mindslaver", cost(&[generic(6)]))
    }
}

/// Confusion in the Ranks — every artifact, creature or enchantment that
/// enters swaps places with something sharing a card type.
pub fn confusion_in_the_ranks() -> CardDefinition {
    CardDefinition {
        name: "Confusion in the Ranks",
        cost: cost(&[generic(3), r(), r()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnyPlayer).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Artifact.or(R::Creature).or(R::Enchantment),
                },
            ),
            effect: Effect::OpponentChoosesPermanentThen {
                filter: R::SharesCardTypeWithTriggerSubject.and(R::ControlledByOtherThanTriggerSubjects),
                body: Box::new(Effect::ExchangeControl { a: Selector::TriggerSource, b: Selector::Target(0) }),
                chooser: Some(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource))),
                theirs: false,
                untargeted: false,
            },
        }],
        ..Default::default()
    }
}

/// Grim Reminder — punishes an opponent for casting the card you name, and
/// climbs back out of the graveyard on your upkeep.
pub fn grim_reminder() -> CardDefinition {
    CardDefinition {
        name: "Grim Reminder",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::SearchRevealPunishSameNameCasters {
            amount: Value::Const(6),
        },
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[b(), b()]),
            from_graveyard: true,
            condition: Some(Predicate::All(vec![
                Predicate::IsTurnOf(crate::effect::PlayerRef::You),
                Predicate::CurrentStepIs(TurnStep::Upkeep),
            ])),
            effect: Effect::Move {
                what: Selector::This,
                to: crate::effect::ZoneDest::Hand(PlayerRef::You),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}
