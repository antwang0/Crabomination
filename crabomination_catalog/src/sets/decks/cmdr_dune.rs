//! Commander: the Secret Lair Dune commanders (released 2026-11-30; EDHREC
//! averages fetched that day) — Princess Irulan Corrino, Paul Atreides, Reverend
//! Mother Jessica, Padishah Emperor Shaddam IV, Chani (+ Shai-Hulud) and Mohiam
//! (+ Nix). Each average was one or two cards short. Tests in
//! `tests/recent_b/cmdr_dune.rs`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope, EventSpec,
    Keyword, LandType, Predicate, SelectionRequirement as R, Selector, StaticAbility, StaticEffect, Subtypes,
    Supertype, TriggeredAbility,
};
use crate::effect::shortcut::{etb, landfall, mint_treasures, prowess, target_filtered, training};
use crate::effect::{Duration, Effect, PlayerRef, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{b, cost, g, generic, r, u, w, ManaCost};

fn legend(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

/// Princess Irulan Corrino — {1}{W}{U}{B} 3/3. Your second draw each turn
/// gains you 2 life; an opponent's second draw each turn costs them 2 life.
/// {T}: you and target opponent each draw two cards.
pub fn princess_irulan_corrino() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::NthCardDrawnThisTurn(2), EventScope::YourControl),
                effect: Effect::GainLife { who: Selector::You, amount: Value::Const(2) },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::NthCardDrawnThisTurn(2), EventScope::OpponentControl),
                effect: Effect::LoseLife { who: Selector::Player(PlayerRef::Triggerer), amount: Value::Const(2) },
            },
        ],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::Seq(vec![
                Effect::Draw { who: Selector::You, amount: Value::Const(2) },
                Effect::Draw { who: target_filtered(R::OpponentPlayer), amount: Value::Const(2) },
            ]),
            ..Default::default()
        }],
        ..legend(
            "Princess Irulan Corrino",
            cost(&[generic(1), w(), u(), b()]),
            vec![CreatureType::Human, CreatureType::Noble, CreatureType::Advisor],
            3,
            3,
        )
    }
}

/// Paul Atreides, Ducal Heir — {1}{W} 1/2 vigilance, training. {T}: a +1/+1
/// counter on each other creature you control; only while its power is 4+.
pub fn paul_atreides_ducal_heir() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![training()],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            condition: Some(Predicate::ValueAtLeast(Value::PowerOf(std::sync::Arc::new(Selector::This)), Value::Const(4))),
            effect: Effect::AddCounter {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::OtherThanSource)),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..legend("Paul Atreides, Ducal Heir", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Noble], 1, 2)
    }
}

/// Reverend Mother Jessica — {2}{U} 2/2 with prowess twice (CR 702.108b: each
/// instance triggers). Attacking: for each opponent, tap up to one target
/// creature they control with lesser power and goad it.
pub fn reverend_mother_jessica() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![
            prowess(),
            prowess(),
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource),
                effect: Effect::ForEachOpponentTarget {
                    body: Box::new(Effect::ApplyToTargets {
                        max_targets: 8,
                        min_targets: 0,
                        filter: R::Creature.and(R::ControlledByOpponent).and(R::PowerLessThanSource),
                        effect: Box::new(Effect::Seq(vec![
                            Effect::Tap { what: Selector::Target(0) },
                            Effect::Goad { what: Selector::Target(0) },
                        ])),
                    }),
                },
            },
        ],
        ..legend(
            "Reverend Mother Jessica",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Noble, CreatureType::Advisor],
            2,
            2,
        )
    }
}

/// Padishah Emperor Shaddam IV — {5}{B}{B} 2/4. Enters: you become the
/// monarch. Another nontoken creature dying while you're the monarch: you may
/// pay 1 life for a Treasure. Your end step: destroy target creature with the
/// greatest power among creatures your opponents control.
pub fn padishah_emperor_shaddam_iv() -> CardDefinition {
    let theirs = || R::Creature.and(R::ControlledByOpponent);
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::BecomeMonarch { who: PlayerRef::You }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer).with_filter(Predicate::All(vec![
                    Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::NotToken.and(R::OtherThanSource) },
                    Predicate::IsMonarch { who: PlayerRef::You },
                ])),
                effect: Effect::MayPayLife {
                    description: "Pay 1 life to create a Treasure?".into(),
                    amount: Value::ONE,
                    body: Box::new(mint_treasures(1)),
                    else_: None,
                },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
                effect: Effect::Destroy {
                    what: target_filtered(theirs().and(R::HasGreatestPowerAmong(std::sync::Arc::new(theirs())))),
                },
            },
        ],
        ..legend(
            "Padishah Emperor Shaddam IV",
            cost(&[generic(5), b(), b()]),
            vec![CreatureType::Human, CreatureType::Noble],
            2,
            4,
        )
    }
}

/// Chani, Blade of Sietch Tabr — {3}{R}{G} 3/3 double strike; an additional
/// land each turn. Landfall: a +1/+1 counter on target creature; if the land
/// is a Desert, that creature also gains vigilance, hexproof and haste until
/// end of turn.
pub fn chani_blade_of_sietch_tabr() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        static_abilities: vec![StaticAbility {
            description: "You may play an additional land on each of your turns.",
            effect: StaticEffect::ExtraLandPerTurn,
        }],
        triggered_abilities: vec![landfall(Effect::Seq(vec![
            Effect::AddCounter {
                what: target_filtered(R::Creature),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
            Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasLandType(LandType::Desert),
                },
                then: Box::new(Effect::GrantKeywords {
                    what: Selector::Target(0),
                    keywords: vec![Keyword::Vigilance, Keyword::Hexproof, Keyword::Haste],
                    duration: Duration::EndOfTurn,
                }),
                else_: Box::new(Effect::Noop),
            },
        ]))],
        ..legend(
            "Chani, Blade of Sietch Tabr",
            cost(&[generic(3), r(), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Shai-Hulud — {6}{G}{G}{G} 12/12 trample, indestructible Wurm. Enters:
/// destroy all artifacts and enchantments; for each player who controlled one
/// destroyed this way, search for a basic land or Desert card, onto the
/// battlefield tapped.
pub fn shai_hulud() -> CardDefinition {
    CardDefinition {
        name: "Shai-Hulud",
        cost: cost(&[generic(6), g(), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Wurm], ..Default::default() },
        power: 12,
        toughness: 12,
        keywords: vec![Keyword::Trample, Keyword::Indestructible],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Destroy { what: Selector::EachPermanent(R::Artifact.or(R::Enchantment)) },
            Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::IsBasicLand.or(R::HasLandType(LandType::Desert)),
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                count: Value::PlayersWithPermanentsDestroyedThisResolution,
            },
        ]))],
        ..Default::default()
    }
}

/// Mohiam, Imperial Truthsayer — {1}{U}{B} 1/3. {T}: look at the top card of
/// target player's library; you may mill it. Your end step: you may pay {2};
/// when you do, exile the top card of two target players' libraries — each
/// nonland one costs its owner life equal to its mana value and is plotted.
pub fn mohiam_imperial_truthsayer() -> CardDefinition {
    let exile_top = |slot: u8, filter: R| {
        let who = PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TargetFiltered { slot, filter }));
        Effect::ForEach {
            selector: Selector::TopOfLibrary { who, count: Value::ONE },
            body: Box::new(Effect::If {
                cond: Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Nonland },
                then: Box::new(Effect::Seq(vec![
                    Effect::LoseLife {
                        who: Selector::Player(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::TriggerSource))),
                        amount: Value::ManaValueOf(std::sync::Arc::new(Selector::TriggerSource)),
                    },
                    Effect::Move { what: Selector::TriggerSource, to: ZoneDest::ExilePlotted },
                ])),
                else_: Box::new(Effect::Move { what: Selector::TriggerSource, to: ZoneDest::Exile }),
            }),
        }
    };
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            // "You may put it into their graveyard": the look-then-choose
            // primitive at a life cost of 0.
            effect: Effect::LookTopMayPayLifeToBin {
                who: PlayerRef::ControllerOf(std::sync::Arc::new(target_filtered(R::Player))),
                filter: R::Any,
                life: 0,
            },
            ..Default::default()
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
            effect: Effect::MayPay {
                description: "Pay {2} to exile the top card of two players' libraries?".into(),
                mana_cost: cost(&[generic(2)]),
                body: Box::new(Effect::ReflexiveTrigger {
                    body: Box::new(Effect::Seq(vec![
                        exile_top(0, R::Player),
                        exile_top(1, R::Player.and(R::OtherThanTargetSlot(0))),
                    ])),
                }),
                else_: None,
            },
        }],
        ..legend("Mohiam, Imperial Truthsayer", cost(&[generic(1), u(), b()]), vec![CreatureType::Human, CreatureType::Advisor], 1, 3)
    }
}

/// Nix — {U} instant. Counter target spell if no mana was spent to cast it
/// (any spell may be targeted; the condition is read on resolution).
pub fn nix() -> CardDefinition {
    CardDefinition {
        name: "Nix",
        cost: cost(&[u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::If {
            cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::SpellNoManaSpent },
            then: Box::new(Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack) }),
            else_: Box::new(Effect::Noop),
        },
        ..Default::default()
    }
}

/// Baron Vladimir Harkonnen — {3}{U}{B}{R} 3/5. Whenever an opponent sacrifices
/// a nontoken creature, you draw a card. {T}, Sacrifice another legendary
/// creature: target opponent sacrifices a nontoken creature of their choice
/// and loses 3 life.
pub fn baron_vladimir_harkonnen() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureSacrificed, EventScope::OpponentControl).with_filter(
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::NotToken },
            ),
            effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_other_filter: Some((R::Creature.and(R::HasSupertype(Supertype::Legendary)), 1)),
            effect: crate::effect::shortcut::on_target_opponent(Effect::Seq(vec![
                Effect::Sacrifice {
                    who: Selector::Player(PlayerRef::Target(0)),
                    count: Value::ONE,
                    filter: R::Creature.and(R::NotToken),
                },
                Effect::LoseLife { who: Selector::Player(PlayerRef::Target(0)), amount: Value::Const(3) },
            ])),
            ..Default::default()
        }],
        ..legend(
            "Baron Vladimir Harkonnen",
            cost(&[generic(3), u(), b(), r()]),
            vec![CreatureType::Human, CreatureType::Noble],
            3,
            5,
        )
    }
}

/// Muad'Dib, Prophet Foretold — {G}{U}{R} 3/3. You may look at the top card
/// of your library any time. Landfall — you may mill a card. Delirium — you
/// may play the top card of your library.
pub fn muaddib_prophet_foretold() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            StaticAbility {
                description: "You may look at the top card of your library any time.",
                effect: StaticEffect::MayLookAtOwnLibraryTop,
            },
            StaticAbility {
                description: "Delirium — you may play the top card of your library.",
                effect: StaticEffect::WhileCondition {
                    condition: Predicate::DeliriumActive { who: PlayerRef::You },
                    inner: Box::new(StaticEffect::PlayFromLibraryTop { filter: R::Any }),
                },
            },
        ],
        triggered_abilities: vec![landfall(Effect::MayDo {
            description: "Mill a card?".into(),
            body: Box::new(Effect::Mill { who: Selector::You, amount: Value::ONE }),
        })],
        ..legend(
            "Muad'Dib, Prophet Foretold",
            cost(&[g(), u(), r()]),
            vec![CreatureType::Human, CreatureType::Noble, CreatureType::Warrior],
            3,
            3,
        )
    }
}
