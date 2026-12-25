//! Outlaws of Thunder Junction staples (non-Spree): crime payoffs, Mounts,
//! Plot bodies, and utility spells. All ride existing engine primitives. Tests
//! in `tests/recent66.rs`.

use crate::card::SelectionRequirement as R;
use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType, Keyword, LandType, Predicate, Subtypes,
    TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{etb, target_filtered};
use crate::effect::{
    Duration, Effect, EventKind, EventScope, EventSpec, PlayerRef, Selector, Value, ZoneDest,
};
use crate::mana::{b, cost, g, generic, r, u, w};

fn attack_while_saddled(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource)
            .with_filter(Predicate::SourceSaddled),
        effect,
    }
}

fn mount(types: Vec<CreatureType>) -> Subtypes {
    let mut creature_types = types;
    creature_types.push(CreatureType::Mount);
    Subtypes {
        creature_types,
        ..Default::default()
    }
}

/// Vengeful Townsfolk — {2}{W} 3/3 Human Citizen. Whenever one or more other
/// creatures you control die, put a +1/+1 counter on this creature.
pub fn vengeful_townsfolk() -> CardDefinition {
    CardDefinition {
        name: "Vengeful Townsfolk",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Citizen],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        // "One or more other creatures you control die": one fire a death
        // batch (a lone self-death is a no-op counter on the departing card,
        // so no filter).
        triggered_abilities: vec![TriggeredAbility {
            // ⚠ "one or more **other** creatures you control die": without
            // the exclusion the Townsfolk's own death fires it too. The
            // counter lands on a permanent that has left, so nothing is
            // observable today — which is exactly why it would have
            // stayed wrong. `audit_another_trigger.py`.
            event: EventSpec::new(EventKind::CreatureDied, EventScope::YourControl)
                .with_filter(Predicate::Not(Box::new(Predicate::TriggerSourceIsSelf)))
                .once_per_batch(),
            effect: Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
        }],
        ..Default::default()
    }
}

/// Loan Shark — {3}{U} 3/4 Shark Rogue. ETB: if you've cast two or more spells
/// this turn, draw a card. Plot {3}{U}.
pub fn loan_shark() -> CardDefinition {
    CardDefinition {
        name: "Loan Shark",
        cost: cost(&[generic(3), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Shark, CreatureType::Rogue],
            ..Default::default()
        },
        power: 3,
        toughness: 4,
        triggered_abilities: vec![crate::effect::shortcut::intervening_if(etb(Effect::If {
            cond: Predicate::SpellsCastThisTurnAtLeast {
                who: PlayerRef::You,
                at_least: Value::Const(2),
            },
            then: Box::new(Effect::Draw {
                who: Selector::You,
                amount: Value::ONE,
            }),
            else_: Box::new(Effect::Noop),
        }))],
        plot_cost: Some(cost(&[generic(3), u()])),
        ..Default::default()
    }
}

/// Servant of the Stinger — {1}{B} 1/3 Human Warlock. Deathtouch. Whenever it
/// deals combat damage to a player, if you've committed a crime this turn, you
/// may sacrifice it to search your library for a card, put it into your hand.
pub fn servant_of_the_stinger() -> CardDefinition {
    CardDefinition {
        name: "Servant of the Stinger",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Warlock],
            ..Default::default()
        },
        power: 1,
        toughness: 3,
        keywords: vec![Keyword::Deathtouch],
        // CR 603.4 — "if you've committed a crime this turn".
        triggered_abilities: vec![crate::effect::shortcut::intervening_if(TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::If {
                cond: Predicate::CommittedCrimeThisTurn {
                    who: PlayerRef::You,
                },
                then: Box::new(Effect::MayDo {
                    description: "Sacrifice Servant of the Stinger to search your library?".into(),
                    body: Box::new(Effect::Seq(vec![
                        Effect::SacrificeSource,
                        Effect::Search {
                            who: PlayerRef::You,
                            filter: R::Any,
                            to: ZoneDest::Hand(PlayerRef::You),
                        },
                    ])),
                }),
                else_: Box::new(Effect::Noop),
            },
        })],
        ..Default::default()
    }
}

/// Rattleback Apothecary — {2}{B} 3/2 Gorgon Warlock. Deathtouch. Whenever you
/// commit a crime, target creature you control gains your
/// choice of menace or lifelink until end of turn.
pub fn rattleback_apothecary() -> CardDefinition {
    CardDefinition {
        name: "Rattleback Apothecary",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Gorgon, CreatureType::Warlock],
            ..Default::default()
        },
        power: 3,
        toughness: 2,
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CommittedCrime, EventScope::YourControl),
            effect: crate::effect::shortcut::your_choice_of([
                ("Menace", Effect::GrantKeyword {
                    what: target_filtered(R::Creature.and(R::ControlledByYou)),
                    keyword: Keyword::Menace,
                    duration: Duration::EndOfTurn,
                }),
                ("Lifelink", Effect::GrantKeyword {
                    what: target_filtered(R::Creature.and(R::ControlledByYou)),
                    keyword: Keyword::Lifelink,
                    duration: Duration::EndOfTurn,
                }),
            ]),
        }],
        ..Default::default()
    }
}

/// Wrangler of the Damned — {3}{W}{U} 1/4 Human Soldier. Flash. At the beginning
/// of your end step, if you haven't cast a spell from your hand this turn,
/// create a 2/2 white Spirit with flying.
pub fn wrangler_of_the_damned() -> CardDefinition {
    use crate::mana::Color;
    CardDefinition {
        name: "Wrangler of the Damned",
        cost: cost(&[generic(3), w(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Soldier],
            ..Default::default()
        },
        power: 1,
        toughness: 4,
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(crate::game::TurnStep::End),
                EventScope::YourControl,
            )
            .with_filter(Predicate::NoSpellCastFromHandThisTurn { who: PlayerRef::You }),
            effect: Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::ONE,
                definition: std::sync::Arc::new(TokenDefinition {
                    name: "Spirit".into(),
                    power: 2,
                    toughness: 2,
                    keywords: vec![Keyword::Flying],
                    card_types: vec![CardType::Creature],
                    colors: vec![Color::White],
                    subtypes: Subtypes {
                        creature_types: vec![CreatureType::Spirit],
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            },
        }],
        ..Default::default()
    }
}

/// Bounding Felidar — {5}{W} 4/7 Cat Beast Mount. Saddle 2. Attacks while
/// saddled → put a +1/+1 counter on each other creature you control; gain 1
/// life for each of those creatures.
pub fn bounding_felidar() -> CardDefinition {
    let others =
        || Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::OtherThanSource));
    CardDefinition {
        name: "Bounding Felidar",
        cost: cost(&[generic(5), w()]),
        card_types: vec![CardType::Creature],
        subtypes: mount(vec![CreatureType::Cat, CreatureType::Beast]),
        power: 4,
        toughness: 7,
        keywords: vec![Keyword::Saddle(2)],
        triggered_abilities: vec![attack_while_saddled(Effect::Seq(vec![
            Effect::AddCounter {
                what: others(),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::count(others()),
            },
        ]))],
        ..Default::default()
    }
}

/// Trained Arynx — {1}{W} 3/1 Cat Beast Mount. Saddle 2. Attacks while saddled
/// → gains first strike until end of turn and scry 1.
pub fn trained_arynx() -> CardDefinition {
    CardDefinition {
        name: "Trained Arynx",
        cost: cost(&[generic(1), w()]),
        card_types: vec![CardType::Creature],
        subtypes: mount(vec![CreatureType::Cat, CreatureType::Beast]),
        power: 3,
        toughness: 1,
        keywords: vec![Keyword::Saddle(2)],
        triggered_abilities: vec![attack_while_saddled(Effect::Seq(vec![
            Effect::GrantKeyword {
                what: Selector::This,
                keyword: Keyword::FirstStrike,
                duration: Duration::EndOfTurn,
            },
            Effect::Scry {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
        ]))],
        ..Default::default()
    }
}

/// Rambling Possum — {2}{G} 3/3 Possum Mount. Saddle 1. Attacks while saddled → +1/+2 until end of
/// turn, then you may return any number of its saddlers to hand.
pub fn rambling_possum() -> CardDefinition {
    CardDefinition {
        name: "Rambling Possum",
        cost: cost(&[generic(2), g()]),
        card_types: vec![CardType::Creature],
        subtypes: mount(vec![CreatureType::Possum]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Saddle(1)],
        // "Then you may return any number of creatures that saddled it this
        // turn to their owner's hand."
        triggered_abilities: vec![attack_while_saddled(Effect::Seq(vec![
            Effect::PumpPT {
                what: Selector::This,
                power: Value::ONE,
                toughness: Value::Const(2),
                duration: Duration::EndOfTurn,
            },
            Effect::ChooseSomeAmong {
                what: Selector::CreaturesThatSaddledSource,
                chooser: PlayerRef::You,
                count: Value::count(Selector::CreaturesThatSaddledSource),
                up_to: true,
                chosen: Box::new(Effect::Move {
                    what: Selector::SeparatedPile { chosen: true },
                    to: crate::effect::ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                }),
                other: Box::new(Effect::Noop),
            },
        ]))],
        ..Default::default()
    }
}

/// Quick Draw — {R} Instant. Target creature you control gets +1/+1 and gains
/// first strike until end of turn. Creatures target opponent controls lose
/// first strike and double strike until end of turn.
pub fn quick_draw() -> CardDefinition {
    CardDefinition {
        name: "Quick Draw",
        cost: cost(&[r()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::PumpPT {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                power: Value::ONE,
                toughness: Value::ONE,
                duration: Duration::EndOfTurn,
            },
            crate::effect::shortcut::declare_target_opponent_slot(1),
            Effect::GrantKeyword {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                keyword: Keyword::FirstStrike,
                duration: Duration::EndOfTurn,
            },
            Effect::LoseKeyword { duration: Duration::EndOfTurn,
                what: Selector::ControlledBy {
                    who: PlayerRef::Target(1),
                    filter: R::Creature,
                },
                keyword: Keyword::FirstStrike,
            },
            Effect::LoseKeyword { duration: Duration::EndOfTurn,
                what: Selector::ControlledBy {
                    who: PlayerRef::Target(1),
                    filter: R::Creature,
                },
                keyword: Keyword::DoubleStrike,
            },
        ]),
        ..Default::default()
    }
}

/// Desert's Due — {1}{B} Instant. Target creature gets -2/-2 until end of turn,
/// and an additional -1/-1 for each Desert you control.
pub fn deserts_due() -> CardDefinition {
    let deserts = Value::count(Selector::EachPermanent(
        R::HasLandType(LandType::Desert).and(R::ControlledByYou),
    ));
    let debuff = Value::Diff(std::sync::Arc::new(Value::Const(-2)), std::sync::Arc::new(deserts));
    CardDefinition {
        name: "Desert's Due",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::PumpPT {
            what: target_filtered(R::Creature),
            power: debuff.clone(),
            toughness: debuff,
            duration: Duration::EndOfTurn,
        },
        ..Default::default()
    }
}

/// Prickly Pair — {2}{R} 2/2 Plant Mercenary. ETB create a 1/1 red Mercenary
/// with "{T}: Target creature you control gets +1/+0 until end of turn.
/// Activate only as a sorcery."
pub fn prickly_pair() -> CardDefinition {
    CardDefinition {
        name: "Prickly Pair",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Plant, CreatureType::Mercenary],
            ..Default::default()
        },
        power: 2,
        toughness: 2,
        triggered_abilities: vec![etb(Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::ONE,
            definition: std::sync::Arc::new(mercenary_token()),
        })],
        ..Default::default()
    }
}

/// The Weatherseed Treaty — {2}{G} Saga with Read Ahead (CR 702.155 / 715).
/// I: search your library for a basic land, put it onto the battlefield tapped.
/// II: create a 1/1 green Saproling. III: Domain — target creature you control
/// gets +X/+X and gains trample until end of turn, where X is the number of
/// basic land types among lands you control.
pub fn the_weatherseed_treaty() -> CardDefinition {
    use crate::mana::Color;
    CardDefinition {
        name: "The Weatherseed Treaty",
        cost: cost(&[generic(2), g()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![crate::card::EnchantmentSubtype::Saga],
            ..Default::default()
        },
        read_ahead: true,
        saga_chapters: vec![
            (
                1,
                Effect::Search {
                    who: PlayerRef::You,
                    filter: R::IsBasicLand,
                    to: ZoneDest::Battlefield {
                        controller: PlayerRef::You,
                        tapped: true,
                    },
                },
            ),
            (
                2,
                Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    definition: std::sync::Arc::new(TokenDefinition {
                        name: "Saproling".into(),
                        power: 1,
                        toughness: 1,
                        card_types: vec![CardType::Creature],
                        colors: vec![Color::Green],
                        subtypes: Subtypes {
                            creature_types: vec![CreatureType::Saproling],
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                },
            ),
            (
                3,
                Effect::Seq(vec![
                    Effect::PumpPT {
                        what: target_filtered(R::Creature.and(R::ControlledByYou)),
                        power: Value::DomainCount(PlayerRef::You),
                        toughness: Value::DomainCount(PlayerRef::You),
                        duration: Duration::EndOfTurn,
                    },
                    Effect::GrantKeyword {
                        what: target_filtered(R::Creature.and(R::ControlledByYou)),
                        keyword: Keyword::Trample,
                        duration: Duration::EndOfTurn,
                    },
                ]),
            ),
        ],
        ..Default::default()
    }
}

/// The 1/1 red Mercenary token minted by Prickly Pair.
fn mercenary_token() -> TokenDefinition {
    use crate::card::ActivatedAbility;
    use crate::mana::Color;
    TokenDefinition {
        name: "Mercenary".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Red],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Mercenary],
            ..Default::default()
        },
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sorcery_speed: true,
            effect: Effect::PumpPT {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                power: Value::ONE,
                toughness: Value::ZERO,
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}
