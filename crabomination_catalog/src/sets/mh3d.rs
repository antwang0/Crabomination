//! Modern Horizons 3 (MH3), batch 4 — Devoid Eldrazi (bounce/exile riders,
//! kicker choose-one/both, emerge tap-lock), a kicker exile with a mana-value
//! lifegain rider, and an umbra-armor Aura. Tests in `tests/mh3d.rs`.

use crate::card::{
    ActivatedAbility, Adventure, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, MayPlayDuration,
    Predicate, SelectionRequirement as R, StaticAbility, Subtypes, TriggeredAbility,
};
use crate::effect::shortcut::{emerge, etb, on_cast, target_filtered};
use crate::effect::{
    Duration, Effect, PlayerRef, Selector, StaticEffect, Value, ZoneDest, ZoneRef,
};
use crate::mana::{Color, b, colorless, cost, g, generic, r, u, w};

/// Back for the MH3 mono-U modal DFC: "As this land enters, you may pay 3 life.
/// If you don't, it enters tapped. {T}: Add {U}."
fn u_pain_land(name: &'static str) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        // CR 614.12 — pay-or-tapped is a replacement, not a trigger.
        as_enters_effect: Some(crate::catalog::sets::pay_life_or_enters_tapped(3)),
        activated_abilities: vec![super::tap_add(Color::Blue)],
        ..Default::default()
    }
}

/// Ugin's Binding — {2}{U} Devoid instant. Bounce a nonland permanent you don't
/// control. From the graveyard, casting a colorless spell of mana value 7+ lets
/// you exile it to bounce every nonland permanent you don't control.
pub fn ugins_binding() -> CardDefinition {
    CardDefinition {
        name: "Ugin's Binding",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Instant],
        keywords: vec![Keyword::Devoid],
        effect: Effect::Move {
            what: target_filtered(R::Permanent.and(R::Nonland).and(R::ControlledByYou.negate())),
            to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
        },
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::FromYourGraveyard).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Colorless.and(R::ManaValueAtLeast(7)),
                },
            ),
            // "When you do": it has to be there to exile.
            effect: Effect::If {
                cond: Predicate::EntityMatches { what: Selector::This, filter: R::InGraveyard },
                then: Box::new(Effect::MayDo {
                    description: "Exile Ugin's Binding from your graveyard to bounce all?".into(),
                    body: Box::new(Effect::Seq(vec![
                        Effect::Exile { what: Selector::This },
                        Effect::ReflexiveTrigger {
                            body: Box::new(Effect::Move {
                                what: Selector::EachMatching {
                                    zone: ZoneRef::Battlefield,
                                    filter: R::Permanent.and(R::Nonland).and(R::ControlledByYou.negate()),
                                },
                                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                            }),
                        },
                    ])),
                }),
                else_: Box::new(Effect::Noop),
            },
        }],
        ..Default::default()
    }
}

/// Abstruse Appropriation — {2}{W}{B} Devoid instant. Exile a nonland
/// permanent; you may cast it for as long as it stays exiled, spending
/// colorless mana as though it were mana of any color.
pub fn abstruse_appropriation() -> CardDefinition {
    CardDefinition {
        name: "Abstruse Appropriation",
        cost: cost(&[generic(2), w(), b()]),
        card_types: vec![CardType::Instant],
        keywords: vec![Keyword::Devoid],
        effect: Effect::Seq(vec![
            Effect::Exile {
                what: target_filtered(R::Permanent.and(R::Nonland)),
            },
            Effect::GrantMayPlay {
                what: Selector::Target(0),
                duration: MayPlayDuration::WhileExiledColorlessAsAny,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            },
        ]),
        ..Default::default()
    }
}

/// Expel the Unworthy — {1}{W} sorcery, Kicker {2}{W}. Exile a creature of mana
/// value 3 or less (any creature if kicked); its controller gains life equal to
/// its mana value.
pub fn expel_the_unworthy() -> CardDefinition {
    CardDefinition {
        name: "Expel the Unworthy",
        cost: cost(&[generic(1), w()]),
        card_types: vec![CardType::Sorcery],
        keywords: vec![Keyword::Kicker(cost(&[generic(2), w()]))],
        // Gain life first (while the target still has a controller), then exile.
        effect: Effect::Seq(vec![
            Effect::If {
                cond: Predicate::SpellWasKicked,
                then: Box::new(Effect::Exile {
                    what: target_filtered(R::Creature),
                }),
                else_: Box::new(Effect::Exile {
                    what: target_filtered(R::Creature.and(R::ManaValueAtMost(3))),
                }),
            },
            Effect::GainLife {
                who: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0)))),
                amount: Value::ManaValueOf(std::sync::Arc::new(Selector::Target(0))),
            },
        ]),
        ..Default::default()
    }
}

/// Twisted Riddlekeeper — {8} 5/5 Eldrazi Sphinx with flying and Emerge
/// {5}{C}{U}. When cast, tap up to two target permanents and stun each.
pub fn twisted_riddlekeeper() -> CardDefinition {
    CardDefinition {
        name: "Twisted Riddlekeeper",
        cost: cost(&[generic(8)]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Eldrazi, CreatureType::Sphinx],
            ..Default::default()
        },
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Flying],
        alternative_cost: Some(emerge(cost(&[generic(5), colorless(1), u()]))),
        triggered_abilities: vec![on_cast(Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 0,
            filter: R::Permanent,
            effect: Box::new(Effect::Seq(vec![
                Effect::Tap {
                    what: Selector::Target(0),
                },
                Effect::AddCounter {
                    what: Selector::Target(0),
                    kind: CounterType::Stun,
                    amount: Value::Const(1),
                },
            ])),
        })],
        ..Default::default()
    }
}

/// Depth Defiler — {3}{U}{U} 3/5 Devoid Eldrazi, Kicker {C}. When cast, choose
/// one — bounce a creature, or you draw two then discard a card. If
/// kicked, choose both.
pub fn depth_defiler() -> CardDefinition {
    let bounce = Effect::Move {
        what: target_filtered(R::Creature),
        to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
    };
    // "Target player draws two cards, then discards a card": the second slot when both modes are chosen.
    let draw_discard = |slot: u8| Effect::Seq(vec![
        Effect::Draw {
            who: Selector::TargetFiltered { slot, filter: R::Player },
            amount: Value::Const(2),
        },
        Effect::Discard {
            who: Selector::Player(PlayerRef::Target(slot)),
            amount: Value::Const(1),
            random: false,
        },
    ]);
    CardDefinition {
        name: "Depth Defiler",
        cost: cost(&[generic(3), u(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Eldrazi],
            ..Default::default()
        },
        power: 3,
        toughness: 5,
        keywords: vec![Keyword::Devoid, Keyword::Kicker(cost(&[colorless(1)]))],
        triggered_abilities: vec![on_cast(Effect::If {
            cond: Predicate::CastSpellWasKicked,
            then: Box::new(Effect::Seq(vec![bounce.clone(), draw_discard(1)])),
            else_: Box::new(Effect::ChooseMode(vec![bounce, draw_discard(0)])),
        })],
        ..Default::default()
    }
}

/// Dog Umbra — {1}{W} flash Aura. Enchant creature. While another player
/// controls the enchanted creature it can't attack or block; otherwise this
/// Aura has umbra armor.
pub fn dog_umbra() -> CardDefinition {
    CardDefinition {
        name: "Dog Umbra",
        cost: cost(&[generic(1), w()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        keywords: vec![Keyword::Flash, Keyword::UmbraArmorWhileHostIsYours],
        effect: Effect::Attach {
            what: Selector::This,
            to: Selector::TargetFiltered {
                slot: 0,
                filter: R::Creature,
            },
        },
        equipped_bonus: Some(crate::card::EquipBonus {
            conditional: vec![crate::card::ConditionalEquipBonus {
                host_filter: R::Not(std::sync::Arc::new(R::ControlledByYou)),
                keywords: vec![Keyword::CantAttack, Keyword::CantBlock],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Thief of Existence — {1}{C}{G} 3/4 Devoid Eldrazi. When you cast it, exile
/// up to one noncreature, nonland permanent an opponent controls with mana
/// value 4 or less; if you do, the spell gains "When this creature leaves the
/// battlefield, target opponent draws a card" (CR 400.7a carries it over).
pub fn thief_of_existence() -> CardDefinition {
    CardDefinition {
        name: "Thief of Existence",
        cost: cost(&[generic(1), colorless(1), g()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Eldrazi],
            ..Default::default()
        },
        power: 3,
        toughness: 4,
        keywords: vec![Keyword::Devoid],
        triggered_abilities: vec![on_cast(Effect::ApplyToTargets {
            max_targets: 1,
            min_targets: 0,
            filter: R::Permanent
                .and(R::Noncreature)
                .and(R::Nonland)
                .and(R::ControlledByOpponent)
                .and(R::ManaValueAtMost(4)),
            effect: Box::new(Effect::Seq(vec![
                Effect::Exile {
                    what: Selector::Target(0),
                },
                Effect::GrantTriggeredAbility {
                    what: Selector::This,
                    trigger: Box::new(TriggeredAbility {
                        event: EventSpec::new(
                            EventKind::PermanentLeavesBattlefield,
                            EventScope::SelfSource,
                        ),
                        // "Target opponent draws a card."
                        effect: Effect::Draw {
                            who: target_filtered(R::OpponentPlayer),
                            amount: Value::Const(1),
                        },
                    }),
                    duration: Duration::Permanent,
                },
            ])),
        })],
        ..Default::default()
    }
}

/// Emperor of Bones — {1}{B} 2/2 Skeleton Noble. At the beginning of combat on
/// your turn, exile up to one target card from a graveyard (linked to it).
/// {1}{B}: Adapt 2. Whenever one or more +1/+1 counters are put on it, put a
/// creature card exiled with it onto the battlefield under your control with
/// a finality counter; it gains haste; sacrifice it at the next end step
/// (CR 603.7 delayed trigger).
pub fn emperor_of_bones() -> CardDefinition {
    CardDefinition {
        name: "Emperor of Bones",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Skeleton, CreatureType::Noble],
            ..Default::default()
        },
        power: 2,
        toughness: 2,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(crate::game::types::TurnStep::BeginCombat),
                EventScope::ActivePlayer,
            ),
            effect: Effect::ApplyToTargets {
                max_targets: 1,
                min_targets: 0,
                filter: R::InGraveyard,
                effect: Box::new(Effect::ExileLinked { what: Selector::Target(0) }),
            },
        },
        TriggeredAbility {
            event: EventSpec {
                once_per_batch: true,
                ..EventSpec::new(EventKind::CounterAdded(CounterType::PlusOnePlusOne), EventScope::SelfSource)
            },
            effect: Effect::ChooseOneAmong {
                what: Selector::EachMatching { zone: ZoneRef::Exile, filter: R::ExiledWithSource.and(R::Creature) },
                chooser: PlayerRef::You,
                chosen: Box::new(Effect::Seq(vec![
                    Effect::Move {
                        what: Selector::SeparatedPile { chosen: true },
                        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                    },
                    Effect::AddCounter { what: Selector::LastMoved, kind: CounterType::Finality, amount: Value::ONE },
                    Effect::GrantKeyword { what: Selector::LastMoved, keyword: Keyword::Haste, duration: Duration::Permanent },
                    Effect::SacrificeAtNextEndStep { what: Selector::LastMoved },
                ])),
                other: Box::new(Effect::Noop),
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            effect: crate::effect::shortcut::adapt(2),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Amphibian Downpour — {2}{U} flash Aura with Storm. Enchanted creature loses
/// all abilities and is a blue Frog with base power and toughness 1/1.
pub fn amphibian_downpour() -> CardDefinition {
    CardDefinition {
        name: "Amphibian Downpour",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        keywords: vec![Keyword::Flash, Keyword::Storm],
        effect: Effect::Attach {
            what: Selector::This,
            to: Selector::TargetFiltered {
                slot: 0,
                filter: R::Creature,
            },
        },
        equipped_bonus: Some(EquipBonus {
            // "is a blue Frog creature" — it loses its other card types.
            set_base_pt: Some((1, 1)),
            set_card_types: Some(vec![CardType::Creature]),
            set_creature_types: Some(vec![CreatureType::Frog]),
            set_colors: Some(vec![Color::Blue]),
            remove_abilities: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Herigast, Erupting Nullkite — {9} 6/6 Eldrazi Dragon with flying and Emerge
/// {6}{R}{R}. When cast, you may exile your hand; if you do, draw three cards.
/// Each creature spell you cast has emerge equal to its mana cost (CR 702.119).
pub fn herigast_erupting_nullkite() -> CardDefinition {
    CardDefinition {
        name: "Herigast, Erupting Nullkite",
        cost: cost(&[generic(9)]),
        supertypes: vec![crate::card::Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Eldrazi, CreatureType::Dragon],
            ..Default::default()
        },
        power: 6,
        toughness: 6,
        keywords: vec![Keyword::Flying],
        alternative_cost: Some(emerge(cost(&[generic(6), r(), r()]))),
        static_abilities: vec![crate::card::StaticAbility {
            description: "Each creature spell you cast has emerge. The emerge cost is equal to its mana cost.",
            effect: crate::effect::StaticEffect::GrantEmergeToSpells { filter: R::Creature },
        }],
        triggered_abilities: vec![on_cast(Effect::MayDo {
            description: "Exile your hand to draw three cards?".into(),
            body: Box::new(Effect::Seq(vec![
                Effect::Exile {
                    what: Selector::EachMatching {
                        zone: ZoneRef::Hand(PlayerRef::You),
                        filter: R::Any,
                    },
                },
                Effect::Draw {
                    who: Selector::You,
                    amount: Value::Const(3),
                },
            ])),
        })],
        ..Default::default()
    }
}

/// Ondu Knotmaster // Throw a Line — {2}{W}{B} 2/2 Kor Rogue with lifelink.
/// Whenever another modified creature you control dies, put two +1/+1 counters
/// on it. Adventure: Throw a Line {W}{B} — distribute two +1/+1 counters among
/// one or two target creatures.
pub fn ondu_knotmaster() -> CardDefinition {
    CardDefinition {
        name: "Ondu Knotmaster",
        cost: cost(&[generic(2), w(), b()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Kor, CreatureType::Rogue],
            ..Default::default()
        },
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnotherOfYours).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::IsModified,
                },
            ),
            effect: Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::Const(2),
            },
        }],
        adventure: Some(Box::new(Adventure {
            name: "Throw a Line",
            cost: cost(&[w(), b()]),
            card_types: vec![CardType::Sorcery],
            effect: Effect::DistributeCounters {
                total: Value::Const(2),
                counter: CounterType::PlusOnePlusOne,
                filter: R::Creature,
                max_targets: 2,
            },
        })),
        ..Default::default()
    }
}

/// Hydroelectric Specimen // Hydroelectric Laboratory — {2}{U} 1/4 Weird with
/// flash. ETB: you may change the target of a single-target instant or sorcery
/// to this creature. Back is a mono-U pain land.
pub fn hydroelectric_specimen() -> CardDefinition {
    CardDefinition {
        name: "Hydroelectric Specimen",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Weird],
            ..Default::default()
        },
        power: 1,
        toughness: 4,
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Change the target of an instant or sorcery to Hydroelectric Specimen?"
                .into(),
            body: Box::new(Effect::RedirectSpellTargetToSelf {
                // "...instant or sorcery spell with a single target".
                what: target_filtered(
                    R::IsSpellOnStack
                        .and(R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)))
                        .and(R::SpellWithSingleTarget),
                ),
            }),
        })],
        back_face: Some(Box::new(u_pain_land("Hydroelectric Laboratory"))),
        ..Default::default()
    }
}

/// Eladamri, Korvecdal — {1}{G}{G} 3/3 Elf Warrior. You may look at the top
/// card of your library any time and cast creature spells from it. {G}, {T},
/// tap two untapped creatures you control: reveal a card from your hand or
/// the top card of your library; a creature card revealed this way enters the
/// battlefield. Your turn only. (The hand-or-top pick is the mode.)
pub fn eladamri_korvecdal() -> CardDefinition {
    let top = || Selector::TopOfLibrary { who: crate::effect::PlayerRef::You, count: Value::ONE };
    CardDefinition {
        name: "Eladamri, Korvecdal",
        cost: cost(&[generic(1), g(), g()]),
        supertypes: vec![crate::card::Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elf, CreatureType::Warrior],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        static_abilities: vec![
            StaticAbility {
                description: "You may look at the top card of your library any time.",
                effect: StaticEffect::MayLookAtOwnLibraryTop,
            },
            StaticAbility {
                description: "You may cast creature spells from the top of your library.",
                effect: StaticEffect::PlayFromLibraryTop {
                    filter: R::Creature,
                },
            },
        ],
        activated_abilities: vec![crate::card::ActivatedAbility {
            mana_cost: cost(&[g()]),
            tap_cost: true,
            tap_n_filter: Some((R::Creature.and(R::OtherThanSource), 2)),
            condition: Some(crate::effect::Predicate::IsTurnOf(crate::effect::PlayerRef::You)),
            effect: crate::effect::shortcut::your_choice_of([
                ("From your hand", Effect::PutFromHandOntoBattlefield {
                    who: crate::effect::PlayerRef::You,
                    filter: R::Creature,
                    count: Value::ONE,
                    tapped: false,
                    haste: false,
                    sacrifice_eot: false,
                    return_eot: false,
                    then: None,
                }),
                ("Top of your library", Effect::If {
                    cond: crate::effect::Predicate::EntityMatches { what: top(), filter: R::Creature },
                    then: Box::new(Effect::Move {
                        what: top(),
                        to: crate::effect::ZoneDest::Battlefield {
                            controller: crate::effect::PlayerRef::You,
                            tapped: false,
                        },
                    }),
                    else_: Box::new(Effect::Noop),
                }),
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Party Thrasher — {1}{R} 1/4 Lizard Wizard. At the beginning of your first
/// main phase, you may discard a card; if you do, exile the top two cards of
/// your library, choose one, and you may play it this turn. Noncreature
/// spells you cast from exile have convoke (`ExileCastSpellsHaveConvoke`).
pub fn party_thrasher() -> CardDefinition {
    CardDefinition {
        name: "Party Thrasher",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Lizard, CreatureType::Wizard],
            ..Default::default()
        },
        power: 1,
        toughness: 4,
        static_abilities: vec![crate::card::StaticAbility {
            description: "Noncreature spells you cast from exile have convoke.",
            effect: crate::effect::StaticEffect::ExileCastSpellsHaveConvoke { filter: R::Noncreature },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(crate::game::types::TurnStep::PreCombatMain),
                EventScope::YourControl,
            ),
            effect: Effect::MayPay {
                description: "Discard a card to dig two?".into(),
                mana_cost: cost(&[]),
                body: Box::new(Effect::Seq(vec![
                    Effect::Discard {
                        who: Selector::You,
                        amount: Value::Const(1),
                        random: false,
                    },
                    crate::effect::shortcut::if_discarded(Effect::Seq(vec![
                        Effect::ExileTopOfLibrary {
                            who: Selector::You,
                            amount: Value::Const(2),
                            link_to_source: false,
                            face_down: false,
                        },
                        Effect::ChooseOneAmong {
                            what: Selector::ExiledThisResolution { filter: R::Any },
                            chooser: PlayerRef::You,
                            chosen: Box::new(Effect::GrantMayPlay {
                                what: Selector::SeparatedPile { chosen: true },
                                duration: MayPlayDuration::EndOfThisTurn,
                                to_owner: false,
                                exile_after: false,
                                pay_own_cost: true,
                                any_color: false,
                            }),
                            other: Box::new(Effect::Noop),
                        },
                    ])),
                ])),
                else_: None,
            },
        }],
        ..Default::default()
    }
}

/// Back for an MH3 dual-color modal DFC land: enters tapped, taps for either of
/// its two colors.
fn dual_tapland(name: &'static str, a: Color, b: Color) -> CardDefinition {
    use crate::effect::ManaPayload;
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        static_abilities: vec![StaticAbility {
            description: "This land enters tapped.",
            effect: StaticEffect::EntersTapped {
                applies_to: Selector::This,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::OfColors(vec![a, b], Value::ONE),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Suppression Ray // Orderly Plaza — {3}{W/U}{W/U} Sorcery. Tap all creatures
/// target player controls; you may pay any amount of {E} and put a stun counter
/// on up to that many of the creatures tapped this way (chosen among the
/// untapped ones and stunned just before the tap — the same end state). Back is
/// a W/U tapland.
pub fn suppression_ray() -> CardDefinition {
    use crate::mana::hybrid;
    CardDefinition {
        name: "Suppression Ray",
        cost: cost(&[
            generic(3),
            hybrid(Color::White, Color::Blue),
            hybrid(Color::White, Color::Blue),
        ]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::PayAnyEnergy {
            then: Box::new(Effect::Seq(vec![
                Effect::ChooseSomeAmong {
                    what: Selector::ControlledBy {
                        who: PlayerRef::Target(0),
                        filter: R::Creature.and(R::Untapped),
                    },
                    chooser: PlayerRef::You,
                    count: Value::EnergyPaidThisEffect,
                    up_to: true,
                    chosen: Box::new(Effect::AddCounter {
                        what: Selector::SeparatedPile { chosen: true },
                        kind: crate::card::CounterType::Stun,
                        amount: Value::ONE,
                    }),
                    other: Box::new(Effect::Noop),
                },
                Effect::Tap {
                    what: Selector::ControlledBy {
                        who: PlayerRef::Target(0),
                        filter: R::Creature,
                    },
                },
            ])),
        },
        back_face: Some(Box::new(dual_tapland(
            "Orderly Plaza",
            Color::White,
            Color::Blue,
        ))),
        ..Default::default()
    }
}

/// Bloodsoaked Insight // Sanguine Morass — {5}{B/R}{B/R} Sorcery. Target
/// opponent exiles the top three cards of their library; until the end of your
/// next turn you may play them, spending mana of any type. Back is a B/R
/// tapland. This spell costs {1} less to cast for each 1 life your opponents
/// have lost this turn.
pub fn bloodsoaked_insight() -> CardDefinition {
    use crate::mana::hybrid;
    CardDefinition {
        name: "Bloodsoaked Insight",
        cost: cost(&[
            generic(5),
            hybrid(Color::Black, Color::Red),
            hybrid(Color::Black, Color::Red),
        ]),
        card_types: vec![CardType::Sorcery],
        self_cost_reduction_per: Some((Value::TotalLifeLostThisTurn(PlayerRef::EachOpponent), 1)),
        effect: Effect::TargetPlayerThen {
            filter: crate::card::SelectionRequirement::OpponentPlayer,
            then: Box::new(Effect::ExileTopAndGrantMayPlay {
                who: PlayerRef::Target(0),
                count: Value::Const(3),
                duration: MayPlayDuration::EndOfControllersNextTurn,
                pay_any_color: true,
                max_mana_value: None,
                pay_own_cost: false,
                uncast_penalty: None,
            }),
        },
        back_face: Some(Box::new(dual_tapland(
            "Sanguine Morass",
            Color::Black,
            Color::Red,
        ))),
        ..Default::default()
    }
}

/// Collective Resistance — {1}{G} instant, Escalate {G}. Choose one or more:
/// destroy target artifact; destroy target enchantment; target creature gains
/// hexproof and indestructible until end of turn. Escalate is paid as it is
/// cast (CR 702.120a).
pub fn collective_resistance() -> CardDefinition {
    CardDefinition {
        name: "Collective Resistance",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Instant],
        escalate: Some(crate::card::Escalate::Mana(cost(&[g()]))),
        effect: Effect::ChooseModesCast {
            min: 1,
            max: 3,
            allow_repeats: false,
            modes: vec![
                Effect::Destroy {
                    what: target_filtered(R::Artifact),
                },
                Effect::Destroy {
                    what: target_filtered(R::Enchantment),
                },
                Effect::Seq(vec![
                    Effect::GrantKeyword {
                        what: target_filtered(R::Creature),
                        keyword: Keyword::Hexproof,
                        duration: Duration::EndOfTurn,
                    },
                    Effect::GrantKeyword {
                        what: Selector::Target(0),
                        keyword: Keyword::Indestructible,
                        duration: Duration::EndOfTurn,
                    },
                ]),
            ],
        },
        ..Default::default()
    }
}

/// Ripples of Undeath — {1}{B} enchantment. At the beginning of your first main
/// phase, mill three cards; then you may pay {1} and 3 life (offered only
/// with 3+ life, CR 119.4) to put one of them into your hand.
pub fn ripples_of_undeath() -> CardDefinition {
    use crate::effect::shortcut::{choose_one_then, chosen_one};
    CardDefinition {
        name: "Ripples of Undeath",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(crate::game::types::TurnStep::PreCombatMain),
                EventScope::YourControl,
            ),
            effect: Effect::Seq(vec![
                Effect::Mill { who: Selector::You, amount: Value::Const(3) },
                Effect::If {
                    cond: Predicate::ValueAtLeast(Value::LifeOf(PlayerRef::You), Value::Const(3)),
                    then: Box::new(Effect::MayPay {
                        description: "Pay {1} and 3 life to put a milled card into your hand?".into(),
                        mana_cost: cost(&[generic(1)]),
                        body: Box::new(Effect::Seq(vec![
                            Effect::LoseLife { who: Selector::You, amount: Value::Const(3) },
                            choose_one_then(
                                Selector::LastMoved,
                                PlayerRef::You,
                                Effect::Move { what: chosen_one(), to: ZoneDest::Hand(PlayerRef::You) },
                            ),
                        ])),
                        else_: None,
                    }),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        }],
        ..Default::default()
    }
}

/// Genku, Future Shaper — {2}{W}{U} 2/5 Moonfolk Wizard. Whenever another
/// nontoken permanent you control leaves the battlefield, create one of three
/// creature tokens (Fox / Moonfolk / Rat). {3}{W}{U}: put a +1/+1 counter on
/// each creature you control. Each token must be one that hasn't been chosen
/// this turn.
pub fn genku_future_shaper() -> CardDefinition {
    use crate::card::TokenDefinition;
    let fox = TokenDefinition {
        name: "Fox".into(),
        power: 2,
        toughness: 2,
        card_types: vec![CardType::Creature],
        colors: vec![Color::White],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Fox],
            ..Default::default()
        },
        keywords: vec![Keyword::Vigilance],
        ..Default::default()
    };
    let moonfolk = TokenDefinition {
        name: "Moonfolk".into(),
        power: 1,
        toughness: 2,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Blue],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Moonfolk],
            ..Default::default()
        },
        keywords: vec![Keyword::Flying],
        ..Default::default()
    };
    let rat = TokenDefinition {
        name: "Rat".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Black],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Rat],
            ..Default::default()
        },
        keywords: vec![Keyword::Lifelink],
        ..Default::default()
    };
    let mk = |def| Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::ONE,
        definition: def,
    };
    CardDefinition {
        name: "Genku, Future Shaper",
        cost: cost(&[generic(2), w(), u()]),
        supertypes: vec![crate::card::Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Moonfolk, CreatureType::Wizard],
            ..Default::default()
        },
        power: 2,
        toughness: 5,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::PermanentLeavesBattlefield,
                EventScope::AnotherOfYours,
            )
            .with_filter(Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: R::NotToken,
            }),
            effect: Effect::ChooseUnchosenModeThisTurn {
                modes: vec![mk(std::sync::Arc::new(fox)), mk(std::sync::Arc::new(moonfolk)), mk(std::sync::Arc::new(rat))],
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3), w(), u()]),
            effect: Effect::AddCounter {
                what: Selector::EachMatching {
                    zone: ZoneRef::Battlefield,
                    filter: R::Creature.and(R::ControlledByYou),
                },
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Charitable Levy — {1}{W} enchantment. Noncreature spells cost {1} more.
/// Whenever a player casts a noncreature spell, put a collection counter on it
/// (modeled with a growth counter); with three or more, sacrifice it to draw a
/// card and search for a Plains onto the battlefield tapped.
pub fn charitable_levy() -> CardDefinition {
    use crate::card::LandType;
    CardDefinition {
        name: "Charitable Levy",
        cost: cost(&[generic(1), w()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Noncreature spells cost {1} more to cast.",
            // Every noncreature spell, the first one included (Thalia's
            // static, not Damping Sphere's).
            effect: StaticEffect::AdditionalCost {
                filter: R::Noncreature,
                amount: 1,
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::AnyPlayer).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Noncreature,
                },
            ),
            effect: Effect::Seq(vec![
                Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::Collection,
                    amount: Value::ONE,
                },
                Effect::If {
                    cond: Predicate::SourceHasCountersAtLeast {
                        counter: CounterType::Collection,
                        n: 3,
                    },
                    then: Box::new(Effect::Seq(vec![
                        Effect::SacrificeSource,
                        Effect::If {
                            cond: Predicate::PlayerSacrificedThisResolution(PlayerRef::You),
                            then: Box::new(Effect::Seq(vec![
                                Effect::Draw { who: Selector::You, amount: Value::ONE },
                                crate::effect::shortcut::may_search(Effect::Search {
                                    who: PlayerRef::You,
                                    filter: R::HasLandType(LandType::Plains),
                                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                                }),
                            ])),
                            else_: Box::new(Effect::Noop),
                        },
                    ])),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        }],
        ..Default::default()
    }
}
