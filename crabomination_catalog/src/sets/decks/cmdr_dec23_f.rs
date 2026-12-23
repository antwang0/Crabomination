//! More of the last Commander-legal cards: shields that answer (Judgment of
//! Alexander, Divine Deflection), a hero who takes the blows (Ascent of the
//! Worthy), copies out of the graveyard (Back from the Brink), untaps bought
//! with counters, and additional costs that aren't kickers.
//! Tests in `tests/recent_b/cmdr_dec23_e.rs`.

use super::cmdr_kit::{
    act, arc, aura, card, color, creature, each, enchanted, filtered, gain_by, may, n, on, on_self, put, seq, stat,
    tap_act, tgt, token, when, yours,
};
use crate::card::{
    AlternativeCost, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype, EquipBonus, EventKind,
    EventScope, Keyword, LandType, SelectionRequirement as R, SplitCard, SplitHalf, Subtypes, Zone,
};
use crate::effect::shortcut::{
    choose_one_then, chosen_one, etb, target_any,
};
use crate::effect::{
    Duration, Effect, LookPick, PlayerRef, Predicate, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{
    Color, ManaCost, b, cost, g, generic, r, u, w, x,
};

/// Scarecrow — {5} 2/2. {6}, {T}: Prevent all damage that would be dealt to you this turn by creatures with flying.
pub fn scarecrow() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![tap_act(
            cost(&[generic(6)]),
            Effect::ShieldYouThisTurn {
                from_flying: true,
                from_opponents: false,
                commanders_answer: false,
            },
        )],
        ..creature("Scarecrow", cost(&[generic(5)]), vec![CreatureType::Scarecrow], 2, 2)
    }
}

/// Judgment of Alexander — {2}{W}. Prevent all damage that would be dealt to you this turn by sources your opponents
/// control. Whenever damage from a creature is prevented this way, each commander creature you control deals damage
/// equal to its power to that creature.
pub fn judgment_of_alexander() -> CardDefinition {
    card(
        "Judgment of Alexander",
        cost(&[generic(2), w()]),
        CardType::Instant,
        Effect::ShieldYouThisTurn {
            from_flying: false,
            from_opponents: true,
            commanders_answer: true,
        },
    )
}

/// Divine Deflection — {X}{W}. Prevent the next X damage that would be dealt to you and/or permanents you control this
/// turn. If damage is prevented this way, Divine Deflection deals that much damage to any target.
pub fn divine_deflection() -> CardDefinition {
    card(
        "Divine Deflection",
        cost(&[x(), w()]),
        CardType::Instant,
        Effect::ShieldTeamDealing {
            amount: Value::XFromCost,
            to: target_any(),
        },
    )
}

/// Ascent of the Worthy — {1}{W}{B}. I, II — Choose a creature you control. Until your next turn, all damage that would
/// be dealt to creatures you control is dealt to that creature instead. III — Return target creature card from your
/// graveyard to the battlefield with a flying counter on it. That creature is an Angel Warrior in addition to its other
/// types.
pub fn ascent_of_the_worthy() -> CardDefinition {
    let bear = || {
        choose_one_then(
            each(yours(R::Creature)),
            PlayerRef::You,
            Effect::BearYourCreaturesDamage { what: chosen_one() },
        )
    };
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Saga],
            ..Default::default()
        },
        saga_chapters: vec![
            (1, bear()),
            (2, bear()),
            (
                3,
                seq(vec![
                    Effect::Move {
                        what: tgt(R::Creature.from_your_graveyard()),
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::You,
                            tapped: false,
                        },
                    },
                    Effect::AddKeywordCounter {
                        what: Selector::Target(0),
                        keyword: Keyword::Flying,
                        amount: Value::ONE,
                    },
                    Effect::AddCreatureTypes {
                        what: Selector::Target(0),
                        creature_types: vec![CreatureType::Angel, CreatureType::Warrior],
                        duration: Duration::Permanent,
                    },
                ]),
            ),
        ],
        ..card(
            "Ascent of the Worthy",
            cost(&[generic(1), w(), b()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Bounty of the Hunt — {3}{G}{G}. You may exile a green card from your hand rather than pay this spell's mana cost.
/// Distribute three +1/+1 counters among one, two, or three target creatures. For each +1/+1 counter you put on a
/// creature this way, remove a +1/+1 counter from that creature at the beginning of the next cleanup step.
pub fn bounty_of_the_hunt() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(AlternativeCost {
            mana_cost: ManaCost::default(),
            exile_filter: Some(color(Color::Green)),
            ..Default::default()
        }),
        ..card(
            "Bounty of the Hunt",
            cost(&[generic(3), g(), g()]),
            CardType::Instant,
            seq(vec![
                Effect::NoteCountersBefore {
                    kind: CounterType::PlusOnePlusOne,
                },
                Effect::DistributeCounters {
                    total: n(3),
                    counter: CounterType::PlusOnePlusOne,
                    filter: R::Creature,
                    max_targets: 3,
                },
                Effect::RemoveNewCountersAtNextCleanup {
                    kind: CounterType::PlusOnePlusOne,
                },
            ]),
        )
    }
}

/// Back from the Brink — {4}{U}{U}. Exile a creature card from your graveyard and pay its mana cost: Create a token
/// that's a copy of that card. Activate only as a sorcery.
pub fn back_from_the_brink() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Exile a creature card from your graveyard and pay its mana cost: Create a token that's a copy of that \
             card. Activate only as a sorcery.",
            StaticEffect::GraveyardCreaturesMintCopies,
        )],
        ..card(
            "Back from the Brink",
            cost(&[generic(4), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Bewitching Leechcraft — {1}{U}. Enchant creature / When this Aura enters, tap enchanted creature. / Enchanted
/// creature has "If this creature would untap during your untap step, remove a +1/+1 counter from it instead. If you
/// do, untap it."
pub fn bewitching_leechcraft() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Tap { what: enchanted() })],
        ..aura(
            "Bewitching Leechcraft",
            cost(&[generic(1), u()]),
            R::Creature,
            EquipBonus {
                keywords: vec![Keyword::UntapsByRemoving(CounterType::PlusOnePlusOne)],
                ..Default::default()
            },
        )
    }
}

/// Freyalise's Winds — {2}{G}{G}. Whenever a permanent becomes tapped, put a wind counter on it. If a permanent with a
/// wind counter on it would untap during its controller's untap step, remove all wind counters from it instead.
pub fn freyalises_winds() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::Tapped,
            EventScope::AnyPlayer,
            put(Selector::TriggerSource, CounterType::Wind, 1),
        )],
        static_abilities: vec![stat(
            "If a permanent with a wind counter on it would untap during its controller's untap step, remove all wind \
             counters from it instead.",
            StaticEffect::CountersReplaceUntap(CounterType::Wind),
        )],
        ..card(
            "Freyalise's Winds",
            cost(&[generic(2), g(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Swindler's Scheme — {2}{U}. Whenever an opponent casts a spell from their hand, you may reveal the top card of your
/// library. If it shares a card type with that spell, counter that spell and that opponent may cast the revealed card
/// without paying its mana cost.
pub fn swindlers_scheme() -> CardDefinition {
    let top = |who: PlayerRef| Selector::TopOfLibrary { who, count: Value::ONE };
    let owner = PlayerRef::ControllerOf(arc(Selector::This));
    let shares = Predicate::Any(
        [
            CardType::Artifact,
            CardType::Battle,
            CardType::Creature,
            CardType::Enchantment,
            CardType::Instant,
            CardType::Kindred,
            CardType::Planeswalker,
            CardType::Sorcery,
        ]
        .into_iter()
        .map(|t| {
            Predicate::All(vec![
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCardType(t.clone()),
                },
                Predicate::EntityMatches {
                    what: top(PlayerRef::You),
                    filter: R::HasCardType(t),
                },
            ])
        })
        .collect(),
    );
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::OpponentControl,
                may(
                    "Reveal the top card of your library?",
                    seq(vec![
                        Effect::RevealTopOfLibrary { who: PlayerRef::You },
                        when(
                            shares,
                            seq(vec![
                                Effect::CounterSpell {
                                    what: Selector::TriggerSource,
                                },
                                Effect::AsPlayer {
                                    who: PlayerRef::Triggerer,
                                    body: Box::new(Effect::CastWithoutPayingImmediate {
                                        what: top(owner),
                                        source_zone: Zone::Library,
                                        exile_after: false,
                                        copy: false,
                                        reduce_generic: 0,
                                        pay_own_cost: false,
                                    }),
                                },
                            ]),
                        ),
                    ]),
                ),
            ),
            Predicate::CastSpellFromHand,
        )],
        ..card(
            "Swindler's Scheme",
            cost(&[generic(2), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Illusion // Reality — {U} // {2}{G}. Target spell or permanent becomes the color of your choice until end of turn.
/// // Destroy target artifact.
pub fn illusion_reality() -> CardDefinition {
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(2), g()]),
                card_types: vec![CardType::Instant],
                effect: Effect::Destroy {
                    what: tgt(R::Artifact),
                },
            },
            fuse: false,
            aftermath: false,
        })),
        ..card(
            "Illusion // Reality",
            cost(&[u()]),
            CardType::Instant,
            Effect::BecomeChosenColor {
                what: tgt(R::Permanent.or(R::IsSpellOnStack)),
                duration: Duration::EndOfTurn,
            },
        )
    }
}

/// Delif's Cube — {1}. {2}, {T}: This turn, when target creature you control attacks and isn't blocked, it assigns no
/// combat damage this turn and you put a cube counter on this artifact. {2}, Remove a cube counter from this artifact:
/// Regenerate target creature.
pub fn delifs_cube() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(
                cost(&[generic(2)]),
                // The slot's filter is declared by the wrapper, as Delif's Cone's is.
                Effect::TargetPlayerThen {
                    filter: yours(R::Creature),
                    then: Box::new(Effect::WhenTargetAttacksUnblockedThisTurn {
                        slot: 0,
                        body: Box::new(seq(vec![
                            Effect::AssignsNoCombatDamageThisTurn {
                                what: Selector::TriggerSource,
                            },
                            put(Selector::This, CounterType::Cube, 1),
                        ])),
                    }),
                },
            ),
            crate::card::ActivatedAbility {
                remove_counter_cost: Some((CounterType::Cube, 1)),
                ..act(
                    cost(&[generic(2)]),
                    Effect::Regenerate {
                        what: tgt(R::Creature),
                    },
                )
            },
        ],
        ..card("Delif's Cube", cost(&[generic(1)]), CardType::Artifact, Effect::Noop)
    }
}

/// Foul Emissary — {2}{G} 1/1. When this creature enters, look at the top four cards of your library. You may reveal a
/// creature card from among them and put it into your hand. Put the rest on the bottom of your library in any order. /
/// When you sacrifice this creature while casting a spell with emerge, create a 3/2 colorless Eldrazi Horror creature
/// token.
pub fn foul_emissary() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: n(4),
                pick_filter: Some(R::Creature),
                optional: true,
                ..Default::default()
            }))),
            filtered(
                on_self(
                    EventKind::CreatureSacrificed,
                    Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Value::ONE,
                        definition: arc(token(
                            "Eldrazi Horror",
                            3,
                            2,
                            vec![],
                            vec![CreatureType::Eldrazi, CreatureType::Horror],
                        )),
                    },
                ),
                Predicate::SourceSacrificedToEmerge,
            ),
        ],
        ..creature(
            "Foul Emissary",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Horror],
            1,
            1,
        )
    }
}

/// Orcish Farmer — {1}{R}{R} 2/2. {T}: Target land becomes a Swamp until its controller's next untap step.
pub fn orcish_farmer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::TargetPlayerThen {
                filter: R::Land,
                then: Box::new(Effect::AsPlayer {
                    who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                    body: Box::new(Effect::BecomeBasicLand {
                        what: Selector::Target(0),
                        land_type: LandType::Swamp,
                        duration: Duration::UntilYourNextUntap,
                    }),
                }),
            },
        )],
        ..creature("Orcish Farmer", cost(&[generic(1), r(), r()]), vec![CreatureType::Orc], 2, 2)
    }
}

/// Undergrowth — {G}. As an additional cost to cast this spell, you may pay {2}{R}. Prevent all combat damage that
/// would be dealt this turn. If this spell's additional cost was paid, this effect doesn't affect combat damage that
/// would be dealt by red creatures.
pub fn undergrowth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(2), r()])), Keyword::PaidNotKicked],
        ..card(
            "Undergrowth",
            cost(&[g()]),
            CardType::Instant,
            Effect::If {
                cond: Predicate::SpellWasKicked,
                then: Box::new(Effect::PreventAllCombatDamageByMatchingThisTurn {
                    filter: R::Creature.and(R::Not(arc(color(Color::Red)))),
                }),
                else_: Box::new(Effect::PreventAllCombatDamageThisTurn),
            },
        )
    }
}

/// Taste of Paradise — {3}{G}. As an additional cost to cast this spell, you may pay {1}{G} any number of times. You
/// gain 3 life plus an additional 3 life for each additional {1}{G} you paid.
pub fn taste_of_paradise() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Multikicker(cost(&[generic(1), g()])), Keyword::PaidNotKicked],
        ..card(
            "Taste of Paradise",
            cost(&[generic(3), g()]),
            CardType::Sorcery,
            gain_by(Value::Sum(vec![n(3), Value::Times(arc(Value::TimesKicked), arc(n(3)))])),
        )
    }
}

/// Curse of Leeches — {2}{B}. Enchant player / As this permanent transforms into Curse of Leeches, attach it to a
/// player. / At the beginning of enchanted player's upkeep, they lose 1 life and you gain 1 life. / Daybound //
/// Leeching Lurker — 4/4. Lifelink / Nightbound
pub fn curse_of_leeches() -> CardDefinition {
    let host = || Selector::Player(PlayerRef::EnchantedPlayer);
    CardDefinition {
        keywords: vec![Keyword::Daybound],
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura, EnchantmentSubtype::Curse],
            ..Default::default()
        },
        as_transforms_effect: Some(Effect::ChooseOpponentLedBy {
            lead: PlayerRef::HostileOpponent,
            then: Box::new(Effect::Attach {
                what: Selector::This,
                to: Selector::Player(PlayerRef::ChosenPlayerOfSource),
            }),
        }),
        triggered_abilities: vec![filtered(
            on(
                EventKind::StepBegins(TurnStep::Upkeep),
                EventScope::AnyPlayer,
                seq(vec![
                    Effect::LoseLife {
                        who: host(),
                        amount: Value::ONE,
                    },
                    gain_by(Value::ONE),
                ]),
            ),
            Predicate::IsTurnOf(PlayerRef::EnchantedPlayer),
        )],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Lifelink, Keyword::Nightbound],
            color_indicator: vec![Color::Black],
            ..creature(
                "Leeching Lurker",
                cost(&[]),
                vec![CreatureType::Leech, CreatureType::Horror],
                4,
                4,
            )
        })),
        ..card(
            "Curse of Leeches",
            cost(&[generic(2), b()]),
            CardType::Enchantment,
            Effect::Attach {
                what: Selector::This,
                to: tgt(R::Player),
            },
        )
    }
}
