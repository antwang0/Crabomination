//! Commander-legal cards past EDHREC rank 30,000, the plainer texts.
//! Tests in `tests/recent_b/cmdr_dec23_a.rs`.

use super::cmdr_kit::{
    act, arc, aura, card, cast_another, color, combat_ends, control, creature, cycled,
    depletion_land, destroy, discards, dmg, during_combat, each, enchanted, end_of_combat, etb_if,
    etb_toll, fighting, filtered, gain, gain_by, go_deep, grant_eot, green_or_forest, grow, guard,
    has_walker, homebound, host_upkeep, how_many, kind, lace, lose, mana_of, may, may_pay, mimic,
    mint, n, named, next_upkeep, not, on, on_self, on_top, only_if, phoenix_return, player, pump,
    pump_by, put, sac_act, self_if, seq, shed, shield, stat, subject, tap_act, target_player,
    targets, tgt, theirs, to_hand, token, turned_up, untap_act, up_to, upkeep, upkeep_toll, when,
    when_attacked, you_cast, your_turn, your_turn_before_attackers, yours,
};
use crate::card::{
    ActivatedAbility, AdditionalCastCost, AlternativeCost, CardDefinition, CardType,
    ConditionalEquipBonus, CounterType, CreatureType, CumulativeUpkeepCost, DynamicPt, EquipBonus,
    EventKind, EventScope, Keyword, LandType, PlaneswalkerSubtype, PlayerTally,
    SelectionRequirement as R, SoulbondBonus, Subtypes, Supertype, TokenDefinition, WardCost,
};
use crate::effect::shortcut::{
    blocked_by_each, blocks, choose_one_then, chosen_one, dash, draw, etb, etb_explore,
    intervening_if, on_attack, on_dies, on_target_opponent, on_unblocked, revolt_value, target_any,
    trade_damage,
};
use crate::effect::{
    Duration, Effect, ExtraManaKind, LookPick, PlayerRef, Predicate, Selector, StaticEffect, Value,
    ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, b, cost, g, generic, hybrid, r, u, w, x};
use crate::sets::{ascend, enters_tapped, search_library_and_or_graveyard};

/// Voracious Hatchling — {3}{W/B} 6/6. Lifelink / This creature enters with four -1/-1 counters on it. / Whenever
/// you cast a white spell, remove a -1/-1 counter from this creature. / Whenever you cast a black spell, remove a
/// -1/-1 counter from this creature.
pub fn voracious_hatchling() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![
            you_cast(
                color(Color::White),
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
            you_cast(
                color(Color::Black),
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
        ],
        enters_with_counters: Some((CounterType::MinusOneMinusOne, n(4))),
        ..creature(
            "Voracious Hatchling",
            cost(&[generic(3), hybrid(Color::White, Color::Black)]),
            vec![CreatureType::Elemental],
            6,
            6,
        )
    }
}

/// Belligerent Hatchling — {3}{R/W} 6/6. First strike / This creature enters with four -1/-1 counters on it. /
/// Whenever you cast a red spell, remove a -1/-1 counter from this creature. / Whenever you cast a white spell,
/// remove a -1/-1 counter from this creature.
pub fn belligerent_hatchling() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![
            you_cast(
                color(Color::Red),
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
            you_cast(
                color(Color::White),
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
        ],
        enters_with_counters: Some((CounterType::MinusOneMinusOne, n(4))),
        ..creature(
            "Belligerent Hatchling",
            cost(&[generic(3), hybrid(Color::Red, Color::White)]),
            vec![CreatureType::Elemental],
            6,
            6,
        )
    }
}

/// Shrewd Hatchling — {3}{U/R} 6/6. This creature enters with four -1/-1 counters on it. / {U/R}: Target creature
/// can't block this creature this turn. / Whenever you cast a blue spell, remove a -1/-1 counter from this
/// creature. / Whenever you cast a red spell, remove a -1/-1 counter from this creature.
pub fn shrewd_hatchling() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            you_cast(
                color(Color::Blue),
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
            you_cast(
                color(Color::Red),
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
        ],
        activated_abilities: vec![act(
            cost(&[hybrid(Color::Blue, Color::Red)]),
            Effect::CantBlockSourceThisTurn {
                target: tgt(R::Creature),
            },
        )],
        enters_with_counters: Some((CounterType::MinusOneMinusOne, n(4))),
        ..creature(
            "Shrewd Hatchling",
            cost(&[generic(3), hybrid(Color::Blue, Color::Red)]),
            vec![CreatureType::Elemental],
            6,
            6,
        )
    }
}

/// Glint Hawk Idol — {2}. Whenever another artifact you control enters, you may have this artifact become a 2/2
/// Bird artifact creature with flying until end of turn. / {W}: This artifact becomes a 2/2 Bird artifact creature
/// with flying until end of turn.
pub fn glint_hawk_idol() -> CardDefinition {
    let fly = || Effect::BecomeCreature {
        what: Selector::This,
        power: n(2),
        toughness: n(2),
        creature_types: vec![CreatureType::Bird],
        keywords: vec![Keyword::Flying],
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::AnotherOfYours,
                may("Have Glint Hawk Idol become a 2/2 flying Bird?", fly()),
            ),
            subject(R::Artifact),
        )],
        activated_abilities: vec![act(cost(&[w()]), fly())],
        ..card(
            "Glint Hawk Idol",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Chrome Replicator — {5} 4/4. When this creature enters, if you control two or more nonland, nontoken permanents
/// with the same name as one another, create a 4/4 colorless Construct artifact creature token.
pub fn chrome_replicator() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_if(
            Predicate::ControlsSameNamedAtLeast {
                who: PlayerRef::You,
                filter: R::Nonland.and(R::NotToken),
                at_least: 2,
            },
            mint(
                n(1),
                TokenDefinition {
                    card_types: vec![CardType::Artifact, CardType::Creature],
                    ..token("Construct", 4, 4, vec![], vec![CreatureType::Construct])
                },
            ),
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Chrome Replicator",
            cost(&[generic(5)]),
            vec![CreatureType::Construct],
            4,
            4,
        )
    }
}

/// Molten-Tail Masticore — {4} 4/4. At the beginning of your upkeep, sacrifice this creature unless you discard a
/// card. / {4}, Exile a creature card from your graveyard: This creature deals 4 damage to any target. / {2}:
/// Regenerate this creature.
pub fn molten_tail_masticore() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(Effect::SacrificeSourceUnlessCost {
            cost: WardCost::Discard(1),
        })],
        activated_abilities: vec![
            ActivatedAbility {
                exile_other_filter: Some((R::Creature.and(R::InYourGraveyard), 1)),
                ..act(cost(&[generic(4)]), dmg(target_any(), n(4)))
            },
            act(
                cost(&[generic(2)]),
                Effect::Regenerate {
                    what: Selector::This,
                },
            ),
        ],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Molten-Tail Masticore",
            cost(&[generic(4)]),
            vec![CreatureType::Masticore],
            4,
            4,
        )
    }
}

/// Veldt — Land. This land doesn't untap during your untap step if it has a depletion counter on it. / At the
/// beginning of your upkeep, remove a depletion counter from this land. / {T}: Add {G} or {W}. Put a depletion
/// counter on this land.
pub fn veldt() -> CardDefinition {
    depletion_land("Veldt", Color::Green, Color::White)
}

/// Timberline Ridge — Land. This land doesn't untap during your untap step if it has a depletion counter on it. /
/// At the beginning of your upkeep, remove a depletion counter from this land. / {T}: Add {R} or {G}. Put a
/// depletion counter on this land.
pub fn timberline_ridge() -> CardDefinition {
    depletion_land("Timberline Ridge", Color::Red, Color::Green)
}

/// River Delta — Land. This land doesn't untap during your untap step if it has a depletion counter on it. / At the
/// beginning of your upkeep, remove a depletion counter from this land. / {T}: Add {U} or {B}. Put a depletion
/// counter on this land.
pub fn river_delta() -> CardDefinition {
    depletion_land("River Delta", Color::Blue, Color::Black)
}

/// Land Cap — Land. This land doesn't untap during your untap step if it has a depletion counter on it. / At the
/// beginning of your upkeep, remove a depletion counter from this land. / {T}: Add {W} or {U}. Put a depletion
/// counter on this land.
pub fn land_cap() -> CardDefinition {
    depletion_land("Land Cap", Color::White, Color::Blue)
}

/// Nimana Skitter-Sneak — {3}{B} 3/4. As long as an opponent has eight or more cards in their graveyard, this
/// creature gets +1/+0 and has menace.
pub fn nimana_skitter_sneak() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "As long as an opponent has eight or more cards in their graveyard, this creature gets +1/+0 and has menace.",
            self_if(
                Predicate::ValueAtLeast(
                    Value::GreatestGraveyardSizeAmong(PlayerRef::EachOpponent),
                    n(8),
                ),
                1,
                0,
                vec![Keyword::Menace],
            ),
        )],
        ..creature(
            "Nimana Skitter-Sneak",
            cost(&[generic(3), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            3,
            4,
        )
    }
}

/// Angel of Fury — {4}{W}{W} 3/5. Flying / When this creature dies, you may shuffle it into its owner's library.
pub fn angel_of_fury() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_dies(may(
            "Shuffle Angel of Fury into its owner's library?",
            Effect::ShuffleSelfIntoLibrary,
        ))],
        ..creature(
            "Angel of Fury",
            cost(&[generic(4), w(), w()]),
            vec![CreatureType::Angel],
            3,
            5,
        )
    }
}

/// Sangrophage — {B}{B} 3/3. At the beginning of your upkeep, tap this creature unless you pay 2 life.
pub fn sangrophage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(Effect::MayPayLife {
            description: "Pay 2 life to keep Sangrophage untapped?".into(),
            amount: n(2),
            body: Box::new(Effect::Noop),
            else_: Some(Box::new(Effect::Tap {
                what: Selector::This,
            })),
        })],
        ..creature(
            "Sangrophage",
            cost(&[b(), b()]),
            vec![CreatureType::Zombie],
            3,
            3,
        )
    }
}

/// Yanling's Harbinger — {3}{U}{U} 2/4. Flying / When this creature enters, you may search your library and/or
/// graveyard for a card named Mu Yanling, Celestial Wind, reveal it, and put it into your hand. If you search your
/// library this way, shuffle.
pub fn yanlings_harbinger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(may(
            "Search for Mu Yanling, Celestial Wind?",
            search_library_and_or_graveyard(named("Mu Yanling, Celestial Wind")),
        ))],
        ..creature(
            "Yanling's Harbinger",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Bird],
            2,
            4,
        )
    }
}

/// Scorching Winds — {R}. Cast this spell only during the declare attackers step and only if you've been attacked
/// this step. / Scorching Winds deals 1 damage to each attacking creature.
pub fn scorching_winds() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(when_attacked()),
        ..card(
            "Scorching Winds",
            cost(&[r()]),
            CardType::Instant,
            dmg(each(R::Creature.and(R::IsAttacking)), n(1)),
        )
    }
}

/// Remove — {U}. Cast this spell only during the declare attackers step and only if you've been attacked this step.
/// / Return target attacking creature to its owner's hand.
pub fn remove() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(when_attacked()),
        ..card(
            "Remove",
            cost(&[u()]),
            CardType::Instant,
            to_hand(tgt(R::Creature.and(R::IsAttacking))),
        )
    }
}

/// Freyalise Supplicant — {1}{G} 1/1. {T}, Sacrifice a red or white creature: This creature deals damage to any
/// target equal to half the sacrificed creature's power, rounded down.
pub fn freyalise_supplicant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_may_be_source: true,
            sac_other_filter: Some((
                R::Creature.and(color(Color::Red).or(color(Color::White))),
                1,
            )),
            ..tap_act(
                cost(&[]),
                dmg(
                    target_any(),
                    Value::HalvedRoundDown(arc(Value::SacrificedPower)),
                ),
            )
        }],
        ..creature(
            "Freyalise Supplicant",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Winter's Night — {R}{G}{W}. Whenever a player taps a snow land for mana, that player adds one mana of any type
/// that land produced. That land doesn't untap during its controller's next untap step.
pub fn winters_night() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::TappedForMana,
                EventScope::AnyPlayer,
                Effect::SkipNextUntap {
                    what: Selector::TriggerSource,
                },
            ),
            subject(R::Land.and(R::IsSnow)),
        )],
        static_abilities: vec![stat(
            "Whenever a player taps a snow land for mana, that player adds one mana of any type that land produced.",
            StaticEffect::ExtraManaOnLandTap {
                enchanted_only: false,
                filter: R::Land.and(R::IsSnow),
                extra: ExtraManaKind::Mirror,
                while_monarch: false,
            },
        )],
        supertypes: vec![Supertype::World],
        ..card(
            "Winter's Night",
            cost(&[r(), g(), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Goblin Sappers — {1}{R} 1/1. {R}{R}, {T}: Target creature you control can't be blocked this turn. Destroy it and
/// this creature at end of combat. / {R}{R}{R}{R}, {T}: Target creature you control can't be blocked this turn.
/// Destroy it at end of combat.
pub fn goblin_sappers() -> CardDefinition {
    let slip = || grant_eot(tgt(yours(R::Creature)), Keyword::Unblockable);
    CardDefinition {
        activated_abilities: vec![
            tap_act(
                cost(&[r(), r()]),
                seq(vec![
                    slip(),
                    end_of_combat(seq(vec![
                        destroy(Selector::Target(0)),
                        destroy(Selector::This),
                    ])),
                ]),
            ),
            tap_act(
                cost(&[r(), r(), r(), r()]),
                seq(vec![slip(), end_of_combat(destroy(Selector::Target(0)))]),
            ),
        ],
        ..creature(
            "Goblin Sappers",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin],
            1,
            1,
        )
    }
}

/// Earthlink — {3}{B}{R}{G}. At the beginning of your upkeep, sacrifice this enchantment unless you pay {2}. /
/// Whenever a creature dies, that creature's controller sacrifices a land of their choice.
pub fn earthlink() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            upkeep_toll(cost(&[generic(2)])),
            on(
                EventKind::CreatureDied,
                EventScope::AnyPlayer,
                Effect::Sacrifice {
                    who: player(PlayerRef::ControllerOf(arc(Selector::TriggerSource))),
                    count: n(1),
                    filter: R::Land,
                },
            ),
        ],
        ..card(
            "Earthlink",
            cost(&[generic(3), b(), r(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Mistfolk — {U}{U} 1/2. {U}: Counter target spell that targets this creature.
pub fn mistfolk() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[u()]),
            Effect::CounterSpell {
                what: tgt(R::IsSpellOnStack.and(R::SpellTargetsMatching(arc(R::IsSource)))),
            },
        )],
        ..creature(
            "Mistfolk",
            cost(&[u(), u()]),
            vec![CreatureType::Illusion],
            1,
            2,
        )
    }
}

/// Nulltread Gargantuan — {1}{G}{U} 5/6. When this creature enters, put a creature you control on top of its
/// owner's library.
pub fn nulltread_gargantuan() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(choose_one_then(
            each(yours(R::Creature)),
            PlayerRef::You,
            on_top(chosen_one()),
        ))],
        ..creature(
            "Nulltread Gargantuan",
            cost(&[generic(1), g(), u()]),
            vec![CreatureType::Beast],
            5,
            6,
        )
    }
}

/// Rekindled Flame — {2}{R}{R}. Rekindled Flame deals 4 damage to any target. / At the beginning of your upkeep, if
/// an opponent has no cards in hand, you may return this card from your graveyard to your hand.
pub fn rekindled_flame() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::StepBegins(TurnStep::Upkeep),
                EventScope::FromYourGraveyard,
                may(
                    "Return Rekindled Flame to your hand?",
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                ),
            ),
            Predicate::ValueAtLeast(Value::OpponentsWithHandSizeAtMost(0), n(1)),
        )],
        ..card(
            "Rekindled Flame",
            cost(&[generic(2), r(), r()]),
            CardType::Sorcery,
            dmg(target_any(), n(4)),
        )
    }
}

/// Rhythmic Water Vortex — {3}{U}{U}. Return up to two target creatures to their owner's hand. / Search your
/// library and/or graveyard for a card named Mu Yanling, reveal it, and put it into your hand. If you search your
/// library this way, shuffle.
pub fn rhythmic_water_vortex() -> CardDefinition {
    card(
        "Rhythmic Water Vortex",
        cost(&[generic(3), u(), u()]),
        CardType::Sorcery,
        seq(vec![
            up_to(2, R::Creature, to_hand(Selector::Target(0))),
            search_library_and_or_graveyard(named("Mu Yanling")),
        ]),
    )
}

/// Vodalian Knights — {1}{U}{U} 2/2. First strike / This creature can't attack unless defending player controls an
/// Island. / When you control no Islands, sacrifice this creature. / {U}: This creature gains flying until end of
/// turn.
pub fn vodalian_knights() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike, homebound(LandType::Island)],
        activated_abilities: vec![act(
            cost(&[u()]),
            grant_eot(Selector::This, Keyword::Flying),
        )],
        sacrifice_when_you_control_no_other: Some(R::HasLandType(LandType::Island)),
        ..creature(
            "Vodalian Knights",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Merfolk, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Hostile Realm — {2}{R}. Enchant land / Enchanted land has "{T}: Target creature can't block this turn."
pub fn hostile_realm() -> CardDefinition {
    aura(
        "Hostile Realm",
        cost(&[generic(2), r()]),
        R::Land,
        EquipBonus {
            activated_abilities: vec![tap_act(
                cost(&[]),
                grant_eot(tgt(R::Creature), Keyword::CantBlock),
            )],
            ..Default::default()
        },
    )
}

/// Worldheart Phoenix — {3}{R} 2/2. Flying / You may cast this card from your graveyard by paying {W}{U}{B}{R}{G}
/// rather than paying its mana cost. If you do, it enters with two +1/+1 counters on it.
pub fn worldheart_phoenix() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        alternative_cost: Some(AlternativeCost {
            mana_cost: cost(&[w(), u(), b(), r(), g()]),
            from_graveyard: true,
            ..Default::default()
        }),
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::IfPred {
                pred: Box::new(Predicate::CastFromGraveyard),
                then: arc(n(2)),
                else_: arc(n(0)),
            },
        )),
        ..creature(
            "Worldheart Phoenix",
            cost(&[generic(3), r()]),
            vec![CreatureType::Phoenix],
            2,
            2,
        )
    }
}

/// Nissa's Defeat — {2}{G}. Destroy target Forest, green enchantment, or green planeswalker. If that permanent was
/// a Nissa planeswalker, draw a card.
pub fn nissas_defeat() -> CardDefinition {
    card(
        "Nissa's Defeat",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: R::HasPlaneswalkerType(PlaneswalkerSubtype::Nissa),
            },
            then: Box::new(seq(vec![destroy(green_or_forest()), draw(1)])),
            else_: Box::new(destroy(green_or_forest())),
        },
    )
}

/// Gideon's Defeat — {W}. Exile target white creature that's attacking or blocking. If it was a Gideon
/// planeswalker, you gain 5 life.
pub fn gideons_defeat() -> CardDefinition {
    card(
        "Gideon's Defeat",
        cost(&[w()]),
        CardType::Instant,
        Effect::If {
            cond: Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: R::HasPlaneswalkerType(PlaneswalkerSubtype::Gideon),
            },
            then: Box::new(seq(vec![
                Effect::Exile {
                    what: fighting(Color::White),
                },
                gain(5),
            ])),
            else_: Box::new(Effect::Exile {
                what: fighting(Color::White),
            }),
        },
    )
}

/// Risen Riptide — {2}{U} 0/5. Whenever you cast a kicked spell, this creature has base power and toughness 5/5
/// until end of turn.
pub fn risen_riptide() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::YourControl,
                Effect::SetBasePT {
                    what: Selector::This,
                    power: n(5),
                    toughness: n(5),
                    duration: Duration::EndOfTurn,
                },
            ),
            Predicate::CastSpellWasKicked,
        )],
        ..creature(
            "Risen Riptide",
            cost(&[generic(2), u()]),
            vec![CreatureType::Elemental],
            0,
            5,
        )
    }
}

/// Thing from the Deep — {6}{U}{U}{U} 9/9. Whenever this creature attacks, sacrifice it unless you sacrifice an
/// Island.
pub fn thing_from_the_deep() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::SacrificeSourceUnlessSacrifice {
            filter: R::HasLandType(LandType::Island),
            count: 1,
        })],
        ..creature(
            "Thing from the Deep",
            cost(&[generic(6), u(), u(), u()]),
            vec![CreatureType::Leviathan],
            9,
            9,
        )
    }
}

/// Resounding Silence — {3}{W}. Exile target attacking creature. / Cycling {5}{G}{W}{U} / When you cycle this card,
/// exile up to two target attacking creatures.
pub fn resounding_silence() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(5), g(), w(), u()]))],
        triggered_abilities: vec![cycled(up_to(
            2,
            R::Creature.and(R::IsAttacking),
            Effect::Exile {
                what: Selector::Target(0),
            },
        ))],
        ..card(
            "Resounding Silence",
            cost(&[generic(3), w()]),
            CardType::Instant,
            Effect::Exile {
                what: tgt(R::Creature.and(R::IsAttacking)),
            },
        )
    }
}

/// Resounding Wave — {2}{U}. Return target permanent to its owner's hand. / Cycling {5}{W}{U}{B} / When you cycle
/// this card, return two target permanents to their owners' hands.
pub fn resounding_wave() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(5), w(), u(), b()]))],
        triggered_abilities: vec![cycled(targets(
            2,
            2,
            R::Permanent,
            to_hand(Selector::Target(0)),
        ))],
        ..card(
            "Resounding Wave",
            cost(&[generic(2), u()]),
            CardType::Instant,
            to_hand(tgt(R::Permanent)),
        )
    }
}

/// Resounding Thunder — {2}{R}. Resounding Thunder deals 3 damage to any target. / Cycling {5}{B}{R}{G} / When you
/// cycle this card, it deals 6 damage to any target.
pub fn resounding_thunder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(5), b(), r(), g()]))],
        triggered_abilities: vec![cycled(dmg(target_any(), n(6)))],
        ..card(
            "Resounding Thunder",
            cost(&[generic(2), r()]),
            CardType::Instant,
            dmg(target_any(), n(3)),
        )
    }
}

/// Resounding Roar — {1}{G}. Target creature gets +3/+3 until end of turn. / Cycling {5}{R}{G}{W} / When you cycle
/// this card, target creature gets +6/+6 until end of turn.
pub fn resounding_roar() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(5), r(), g(), w()]))],
        triggered_abilities: vec![cycled(pump(tgt(R::Creature), 6, 6))],
        ..card(
            "Resounding Roar",
            cost(&[generic(1), g()]),
            CardType::Instant,
            pump(tgt(R::Creature), 3, 3),
        )
    }
}

/// Farrel's Zealot — {1}{W}{W} 2/2. Whenever this creature attacks and isn't blocked, you may have it deal 3 damage
/// to target creature. If you do, this creature assigns no combat damage this turn.
pub fn farrels_zealot() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_unblocked(may(
            "Deal 3 damage to target creature instead of combat damage?",
            seq(vec![
                dmg(tgt(R::Creature), n(3)),
                Effect::AssignsNoCombatDamageThisTurn {
                    what: Selector::This,
                },
            ]),
        ))],
        ..creature(
            "Farrel's Zealot",
            cost(&[generic(1), w(), w()]),
            vec![CreatureType::Human],
            2,
            2,
        )
    }
}

/// Orcish Squatters — {4}{R} 2/3. Whenever this creature attacks and isn't blocked, you may gain control of target
/// land defending player controls for as long as you control this creature. If you do, this creature assigns no
/// combat damage this turn.
pub fn orcish_squatters() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_unblocked(may(
            "Gain control of target land instead of dealing combat damage?",
            seq(vec![
                Effect::GainControlWhileYouControlSource {
                    what: tgt(R::Land.and(R::ControlledByDefendingPlayer)),
                },
                Effect::AssignsNoCombatDamageThisTurn {
                    what: Selector::This,
                },
            ]),
        ))],
        ..creature(
            "Orcish Squatters",
            cost(&[generic(4), r()]),
            vec![CreatureType::Orc],
            2,
            3,
        )
    }
}

/// Cloak of Confusion — {1}{B}. Enchant creature you control / Whenever enchanted creature attacks and isn't
/// blocked, you may have it assign no combat damage this turn. If you do, defending player discards a card at
/// random.
pub fn cloak_of_confusion() -> CardDefinition {
    aura(
        "Cloak of Confusion",
        cost(&[generic(1), b()]),
        R::Creature.and(R::ControlledByYou),
        EquipBonus {
            triggers_on_equipment: true,
            triggered_abilities: vec![on_unblocked(may(
                "Have it assign no combat damage and make defending player discard at random?",
                seq(vec![
                    Effect::AssignsNoCombatDamageThisTurn { what: enchanted() },
                    discards(
                        player(PlayerRef::DefendingPlayerOf(arc(enchanted()))),
                        1,
                        true,
                    ),
                ]),
            ))],
            ..Default::default()
        },
    )
}

/// Keeper of Tresserhorn — {5}{B} 6/6. Whenever this creature attacks and isn't blocked, it assigns no combat
/// damage this turn and defending player loses 2 life.
pub fn keeper_of_tresserhorn() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_unblocked(seq(vec![
            Effect::AssignsNoCombatDamageThisTurn {
                what: Selector::This,
            },
            lose(player(PlayerRef::DefendingPlayer), 2),
        ]))],
        ..creature(
            "Keeper of Tresserhorn",
            cost(&[generic(5), b()]),
            vec![CreatureType::Avatar],
            6,
            6,
        )
    }
}

/// Essence Flare — {U}. Enchant creature / Enchanted creature gets +2/+0. / At the beginning of the upkeep of
/// enchanted creature's controller, put a -0/-1 counter on that creature.
pub fn essence_flare() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_upkeep(put(
            enchanted(),
            CounterType::MinusZeroMinusOne,
            1,
        ))],
        ..aura(
            "Essence Flare",
            cost(&[u()]),
            R::Creature,
            EquipBonus {
                power: 2,
                ..Default::default()
            },
        )
    }
}

/// Lost Order of Jarkeld — {2}{W}{W} 1+*/1+*. As this creature enters, choose an opponent. / Lost Order of
/// Jarkeld's power and toughness are each equal to 1 plus the number of creatures the chosen player controls.
pub fn lost_order_of_jarkeld() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::ChoosePlayerForSource { opponent: true }),
        dynamic_pt: Some(DynamicPt::ChosenPlayerTally {
            base_p: 1,
            base_t: 1,
            what: PlayerTally::CreaturesControlled,
            power_only: false,
        }),
        ..creature(
            "Lost Order of Jarkeld",
            cost(&[generic(2), w(), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            1,
            1,
        )
    }
}

/// Wandering Goblins — {2}{R} 0/3. Domain — {3}: This creature gets +1/+0 until end of turn for each basic land
/// type among lands you control.
pub fn wandering_goblins() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(3)]),
            pump_by(Selector::This, Value::DomainCount(PlayerRef::You), n(0)),
        )],
        ..creature(
            "Wandering Goblins",
            cost(&[generic(2), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            0,
            3,
        )
    }
}

/// Sunbathing Rootwalla — {1}{G} 2/2. Domain — {3}{G}: Until end of turn, this creature gets +1/+1 for each basic
/// land type among lands you control. Activate only once each turn.
pub fn sunbathing_rootwalla() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..act(
                cost(&[generic(3), g()]),
                pump_by(
                    Selector::This,
                    Value::DomainCount(PlayerRef::You),
                    Value::DomainCount(PlayerRef::You),
                ),
            )
        }],
        ..creature(
            "Sunbathing Rootwalla",
            cost(&[generic(1), g()]),
            vec![CreatureType::Lizard],
            2,
            2,
        )
    }
}

/// Watcher of the Roost — {2}{W} 2/1. Flying / Morph—Reveal a white card in your hand. / When this creature is
/// turned face up, you gain 2 life.
pub fn watcher_of_the_roost() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::MorphCost(Box::new(WardCost::RevealMatching(arc(color(Color::White))))),
        ],
        triggered_abilities: vec![turned_up(gain(2))],
        ..creature(
            "Watcher of the Roost",
            cost(&[generic(2), w()]),
            vec![CreatureType::Bird, CreatureType::Soldier],
            2,
            1,
        )
    }
}

/// Horde Ambusher — {1}{R} 2/2. Whenever this creature blocks, it deals 1 damage to you. / Morph—Reveal a red card
/// in your hand. / When this creature is turned face up, target creature can't block this turn.
pub fn horde_ambusher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MorphCost(Box::new(WardCost::RevealMatching(arc(
            color(Color::Red),
        ))))],
        triggered_abilities: vec![
            blocks(dmg(Selector::You, n(1))),
            turned_up(grant_eot(tgt(R::Creature), Keyword::CantBlock)),
        ],
        ..creature(
            "Horde Ambusher",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Berserker],
            2,
            2,
        )
    }
}

/// Fylgja — {W}. Enchant creature / This Aura enters with four healing counters on it. / Remove a healing counter
/// from this Aura: Prevent the next 1 damage that would be dealt to enchanted creature this turn. / {2}{W}: Put a
/// healing counter on this Aura.
pub fn fylgja() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::Healing, 1)),
                ..act(cost(&[]), shield(enchanted(), 1))
            },
            act(
                cost(&[generic(2), w()]),
                put(Selector::This, CounterType::Healing, 1),
            ),
        ],
        enters_with_counters: Some((CounterType::Healing, n(4))),
        ..aura("Fylgja", cost(&[w()]), R::Creature, EquipBonus::default())
    }
}

/// Ursine Fylgja — {4}{W} 3/3. This creature enters with four healing counters on it. / Remove a healing counter
/// from this creature: Prevent the next 1 damage that would be dealt to this creature this turn. / {2}{W}: Put a
/// healing counter on this creature.
pub fn ursine_fylgja() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::Healing, 1)),
                ..act(cost(&[]), shield(Selector::This, 1))
            },
            act(
                cost(&[generic(2), w()]),
                put(Selector::This, CounterType::Healing, 1),
            ),
        ],
        enters_with_counters: Some((CounterType::Healing, n(4))),
        ..creature(
            "Ursine Fylgja",
            cost(&[generic(4), w()]),
            vec![CreatureType::Spirit, CreatureType::Bear],
            3,
            3,
        )
    }
}

/// Flamekin Bladewhirl — {R} 2/1. As an additional cost to cast this spell, reveal an Elemental card from your hand
/// or pay {3}.
pub fn flamekin_bladewhirl() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::RevealFromHandOrPay {
            filter: kind(CreatureType::Elemental),
            pay: 3,
        }],
        ..creature(
            "Flamekin Bladewhirl",
            cost(&[r()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Coalborn Entity — {4}{R} 4/4. {2}{R}: This creature deals 1 damage to target creature token, player, or
/// planeswalker.
pub fn coalborn_entity() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), r()]),
            dmg(
                tgt(R::Creature
                    .and(R::IsToken)
                    .or(R::Player)
                    .or(R::Planeswalker)),
                n(1),
            ),
        )],
        ..creature(
            "Coalborn Entity",
            cost(&[generic(4), r()]),
            vec![CreatureType::Elemental],
            4,
            4,
        )
    }
}

/// Gustrider Exuberant — {2}{W} 1/2. Flying / Sacrifice this creature: Creatures you control with power 5 or
/// greater gain flying until end of turn.
pub fn gustrider_exuberant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![sac_act(
            cost(&[]),
            grant_eot(
                each(yours(R::Creature.and(R::PowerAtLeast(5)))),
                Keyword::Flying,
            ),
        )],
        ..creature(
            "Gustrider Exuberant",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            2,
        )
    }
}

/// Fleet-Footed Monk — {1}{W} 1/1. This creature can't be blocked by creatures with power 2 or greater.
pub fn fleet_footed_monk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerAtLeast(2)],
        ..creature(
            "Fleet-Footed Monk",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Monk],
            1,
            1,
        )
    }
}

/// Gathan Raiders — {3}{R}{R} 3/3. Hellbent — This creature gets +2/+2 as long as you have no cards in hand. /
/// Morph—Discard a card.
pub fn gathan_raiders() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MorphCost(Box::new(WardCost::Discard(1)))],
        static_abilities: vec![stat(
            "Hellbent — This creature gets +2/+2 as long as you have no cards in hand.",
            self_if(
                Predicate::HellbentActive {
                    who: PlayerRef::You,
                },
                2,
                2,
                vec![],
            ),
        )],
        ..creature(
            "Gathan Raiders",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Slayer of the Wicked — {3}{W} 3/2. When this creature enters, you may destroy target Vampire, Werewolf, or
/// Zombie.
pub fn slayer_of_the_wicked() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Destroy target Vampire, Werewolf, or Zombie?",
            destroy(tgt(R::Permanent.and(
                kind(CreatureType::Vampire)
                    .or(kind(CreatureType::Werewolf))
                    .or(kind(CreatureType::Zombie)),
            ))),
        ))],
        ..creature(
            "Slayer of the Wicked",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Dusk Feaster — {5}{B}{B} 4/5. Delirium — This spell costs {2} less to cast if there are four or more card types
/// among cards in your graveyard. / Flying
pub fn dusk_feaster() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        self_cost_reduction_if_delirium: Some(2),
        ..creature(
            "Dusk Feaster",
            cost(&[generic(5), b(), b()]),
            vec![CreatureType::Vampire],
            4,
            5,
        )
    }
}

/// Trigon of Mending — {2}. This artifact enters with three charge counters on it. / {W}{W}, {T}: Put a charge
/// counter on this artifact. / {2}, {T}, Remove a charge counter from this artifact: Target player gains 3 life.
pub fn trigon_of_mending() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(
                cost(&[w(), w()]),
                put(Selector::This, CounterType::Charge, 1),
            ),
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::Charge, 1)),
                ..tap_act(
                    cost(&[generic(2)]),
                    Effect::GainLife {
                        who: tgt(R::Player),
                        amount: n(3),
                    },
                )
            },
        ],
        enters_with_counters: Some((CounterType::Charge, n(3))),
        ..card(
            "Trigon of Mending",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Trigon of Rage — {2}. This artifact enters with three charge counters on it. / {R}{R}, {T}: Put a charge counter
/// on this artifact. / {2}, {T}, Remove a charge counter from this artifact: Target creature gets +3/+0 until end
/// of turn.
pub fn trigon_of_rage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(
                cost(&[r(), r()]),
                put(Selector::This, CounterType::Charge, 1),
            ),
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::Charge, 1)),
                ..tap_act(cost(&[generic(2)]), pump(tgt(R::Creature), 3, 0))
            },
        ],
        enters_with_counters: Some((CounterType::Charge, n(3))),
        ..card(
            "Trigon of Rage",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Sunrise Seeker — {4}{W} 3/3. Vigilance / When this creature enters, it explores.
pub fn sunrise_seeker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![etb_explore()],
        ..creature(
            "Sunrise Seeker",
            cost(&[generic(4), w()]),
            vec![CreatureType::Human, CreatureType::Scout],
            3,
            3,
        )
    }
}

/// Godtoucher — {3}{G} 2/2. {1}{W}, {T}: Prevent all damage that would be dealt to target creature with power 5 or
/// greater this turn.
pub fn godtoucher() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(1), w()]),
            Effect::PreventAllDamageThisTurn {
                target: tgt(R::Creature.and(R::PowerAtLeast(5))),
                redirect_to: None,
            },
        )],
        ..creature(
            "Godtoucher",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elf, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Bala Ged Scorpion — {3}{B} 2/3. When this creature enters, you may destroy target creature with power 1 or less.
pub fn bala_ged_scorpion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Destroy target creature with power 1 or less?",
            destroy(tgt(R::Creature.and(R::PowerAtMost(1)))),
        ))],
        ..creature(
            "Bala Ged Scorpion",
            cost(&[generic(3), b()]),
            vec![CreatureType::Scorpion],
            2,
            3,
        )
    }
}

/// Fleshpulper Giant — {5}{R}{R} 4/4. When this creature enters, you may destroy target creature with toughness 2
/// or less.
pub fn fleshpulper_giant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Destroy target creature with toughness 2 or less?",
            destroy(tgt(R::Creature.and(R::ToughnessAtMost(2)))),
        ))],
        ..creature(
            "Fleshpulper Giant",
            cost(&[generic(5), r(), r()]),
            vec![CreatureType::Giant],
            4,
            4,
        )
    }
}

/// Merfolk Observer — {1}{U} 2/1. When this creature enters, look at the top card of target player's library.
pub fn merfolk_observer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(target_player(
            R::Player,
            Effect::LookAtTop {
                who: PlayerRef::Target(0),
                amount: n(1),
            },
        ))],
        ..creature(
            "Merfolk Observer",
            cost(&[generic(1), u()]),
            vec![CreatureType::Merfolk, CreatureType::Rogue],
            2,
            1,
        )
    }
}

/// Mole Worms — {2}{B} 1/1. You may choose not to untap this creature during your untap step. / {T}: Tap target
/// land. It doesn't untap during its controller's untap step for as long as this creature remains tapped.
pub fn mole_worms() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MayChooseNotToUntap],
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::TapAndUntapLock { what: tgt(R::Land) },
        )],
        ..creature(
            "Mole Worms",
            cost(&[generic(2), b()]),
            vec![CreatureType::Worm],
            1,
            1,
        )
    }
}

/// Lantern Spirit — {2}{U} 2/1. Flying / {U}: Return this creature to its owner's hand.
pub fn lantern_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![act(cost(&[u()]), to_hand(Selector::This))],
        ..creature(
            "Lantern Spirit",
            cost(&[generic(2), u()]),
            vec![CreatureType::Spirit],
            2,
            1,
        )
    }
}

/// Viscerid Armor — {1}{U}. Enchant creature / Enchanted creature gets +1/+1. / {1}{U}: Return this Aura to its
/// owner's hand.
pub fn viscerid_armor() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(1), u()]), to_hand(Selector::This))],
        ..aura(
            "Viscerid Armor",
            cost(&[generic(1), u()]),
            R::Creature,
            EquipBonus {
                power: 1,
                toughness: 1,
                ..Default::default()
            },
        )
    }
}

/// Fencer Clique — {2}{U}{U} 3/2. Flying / {U}: Put this creature on top of its owner's library.
pub fn fencer_clique() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![act(cost(&[u()]), on_top(Selector::This))],
        ..creature(
            "Fencer Clique",
            cost(&[generic(2), u(), u()]),
            vec![CreatureType::Faerie, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Swirling Spriggan — {2}{G}{G} 3/3. {G/U}{G/U}: Target creature you control becomes the color or colors of your
/// choice until end of turn.
pub fn swirling_spriggan() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[
                hybrid(Color::Green, Color::Blue),
                hybrid(Color::Green, Color::Blue),
            ]),
            Effect::BecomeChosenColors {
                what: tgt(yours(R::Creature)),
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature(
            "Swirling Spriggan",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            3,
            3,
        )
    }
}

/// Prismwake Merrow — {2}{U} 2/1. Flash / When this creature enters, target permanent becomes the color or colors
/// of your choice until end of turn.
pub fn prismwake_merrow() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(Effect::BecomeChosenColors {
            what: tgt(R::Permanent),
            duration: Duration::EndOfTurn,
        })],
        ..creature(
            "Prismwake Merrow",
            cost(&[generic(2), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Shyft — {4}{U} 4/2. At the beginning of your upkeep, you may have this creature become the color or colors of
/// your choice.
pub fn shyft() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(may(
            "Have Shyft become the color or colors of your choice?",
            Effect::BecomeChosenColors {
                what: Selector::This,
                duration: Duration::Permanent,
            },
        ))],
        ..creature(
            "Shyft",
            cost(&[generic(4), u()]),
            vec![CreatureType::Shapeshifter],
            4,
            2,
        )
    }
}

/// Sylvan Echoes — {G}. Whenever you clash and win, you may draw a card.
pub fn sylvan_echoes() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::WonContest { clash: true },
            EventScope::YourControl,
            may("Draw a card?", draw(1)),
        )],
        ..card(
            "Sylvan Echoes",
            cost(&[g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Runed Arch — {3}. This artifact enters tapped. / {X}, {T}, Sacrifice this artifact: X target creatures with
/// power 2 or less can't be blocked this turn.
pub fn runed_arch() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..sac_act(
                cost(&[x()]),
                Effect::TargetsExactlyX {
                    body: Box::new(up_to(
                        20,
                        R::Creature.and(R::PowerAtMost(2)),
                        grant_eot(Selector::Target(0), Keyword::Unblockable),
                    )),
                },
            )
        }],
        static_abilities: vec![enters_tapped()],
        ..card(
            "Runed Arch",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Floodwater Dam — {3}. {X}{X}{1}, {T}: Tap X target lands.
pub fn floodwater_dam() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[x(), x(), generic(1)]),
            Effect::TargetsExactlyX {
                body: Box::new(up_to(
                    20,
                    R::Land,
                    Effect::Tap {
                        what: Selector::Target(0),
                    },
                )),
            },
        )],
        ..card(
            "Floodwater Dam",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Avalanche — {X}{2}{R}{R}. Destroy X target snow lands.
pub fn avalanche() -> CardDefinition {
    card(
        "Avalanche",
        cost(&[x(), generic(2), r(), r()]),
        CardType::Sorcery,
        Effect::TargetsExactlyX {
            body: Box::new(up_to(
                20,
                R::Land.and(R::IsSnow),
                destroy(Selector::Target(0)),
            )),
        },
    )
}

/// Warlord's Elite — {2}{W} 4/4. As an additional cost to cast this spell, tap two untapped artifacts, creatures,
/// and/or lands you control.
pub fn warlords_elite() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::TapPermanents {
            filter: R::Artifact.or(R::Creature).or(R::Land),
            count: 2,
        }],
        ..creature(
            "Warlord's Elite",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            4,
            4,
        )
    }
}

/// Browse — {2}{U}{U}. {2}{U}{U}: Look at the top five cards of your library, put one of them into your hand, and
/// exile the rest.
pub fn browse() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), u(), u()]),
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: n(5),
                rest_to_exile: true,
                ..Default::default()
            })),
        )],
        ..card(
            "Browse",
            cost(&[generic(2), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Emberstrike Duo — {1}{B/R} 1/1. Whenever you cast a black spell, this creature gets +1/+1 until end of turn. /
/// Whenever you cast a red spell, this creature gains first strike until end of turn.
pub fn emberstrike_duo() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            you_cast(color(Color::Black), pump(Selector::This, 1, 1)),
            you_cast(
                color(Color::Red),
                grant_eot(Selector::This, Keyword::FirstStrike),
            ),
        ],
        ..creature(
            "Emberstrike Duo",
            cost(&[generic(1), hybrid(Color::Black, Color::Red)]),
            vec![
                CreatureType::Elemental,
                CreatureType::Warrior,
                CreatureType::Shaman,
            ],
            1,
            1,
        )
    }
}

/// Thistledown Duo — {2}{W/U} 2/2. Whenever you cast a white spell, this creature gets +1/+1 until end of turn. /
/// Whenever you cast a blue spell, this creature gains flying until end of turn.
pub fn thistledown_duo() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            you_cast(color(Color::White), pump(Selector::This, 1, 1)),
            you_cast(
                color(Color::Blue),
                grant_eot(Selector::This, Keyword::Flying),
            ),
        ],
        ..creature(
            "Thistledown Duo",
            cost(&[generic(2), hybrid(Color::White, Color::Blue)]),
            vec![
                CreatureType::Kithkin,
                CreatureType::Soldier,
                CreatureType::Wizard,
            ],
            2,
            2,
        )
    }
}

/// Safehold Duo — {3}{G/W} 2/4. Whenever you cast a green spell, this creature gets +1/+1 until end of turn. /
/// Whenever you cast a white spell, this creature gains vigilance until end of turn.
pub fn safehold_duo() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            you_cast(color(Color::Green), pump(Selector::This, 1, 1)),
            you_cast(
                color(Color::White),
                grant_eot(Selector::This, Keyword::Vigilance),
            ),
        ],
        ..creature(
            "Safehold Duo",
            cost(&[generic(3), hybrid(Color::Green, Color::White)]),
            vec![
                CreatureType::Elf,
                CreatureType::Warrior,
                CreatureType::Shaman,
            ],
            2,
            4,
        )
    }
}

/// Pyroclastic Elemental — {3}{R}{R} 5/4. {1}{R}{R}: This creature deals 1 damage to target player.
pub fn pyroclastic_elemental() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), r(), r()]),
            dmg(tgt(R::Player), n(1)),
        )],
        ..creature(
            "Pyroclastic Elemental",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Elemental],
            5,
            4,
        )
    }
}

/// Night Market Aeronaut — {3}{B} 2/2. Flying / Revolt — This creature enters with a +1/+1 counter on it if a
/// permanent left the battlefield under your control this turn.
pub fn night_market_aeronaut() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        enters_with_counters: Some((CounterType::PlusOnePlusOne, revolt_value(1))),
        ..creature(
            "Night Market Aeronaut",
            cost(&[generic(3), b()]),
            vec![CreatureType::Aetherborn, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Deathlace — {B}. Target spell or permanent becomes black.
pub fn deathlace() -> CardDefinition {
    card(
        "Deathlace",
        cost(&[b()]),
        CardType::Instant,
        lace(Color::Black),
    )
}

/// Chaoslace — {R}. Target spell or permanent becomes red.
pub fn chaoslace() -> CardDefinition {
    card(
        "Chaoslace",
        cost(&[r()]),
        CardType::Instant,
        lace(Color::Red),
    )
}

/// Purelace — {W}. Target spell or permanent becomes white.
pub fn purelace() -> CardDefinition {
    card(
        "Purelace",
        cost(&[w()]),
        CardType::Instant,
        lace(Color::White),
    )
}

/// Lifelace — {G}. Target spell or permanent becomes green.
pub fn lifelace() -> CardDefinition {
    card(
        "Lifelace",
        cost(&[g()]),
        CardType::Instant,
        lace(Color::Green),
    )
}

/// Scorch the Fields — {4}{R}. Destroy target land. Scorch the Fields deals 1 damage to each Human creature.
pub fn scorch_the_fields() -> CardDefinition {
    card(
        "Scorch the Fields",
        cost(&[generic(4), r()]),
        CardType::Sorcery,
        seq(vec![
            destroy(tgt(R::Land)),
            dmg(each(R::Creature.and(kind(CreatureType::Human))), n(1)),
        ]),
    )
}

/// Jund Sojourners — {B}{R}{G} 3/2. When you cycle this card and when this creature dies, you may have it deal 1
/// damage to any target. / Cycling {2}{R}
pub fn jund_sojourners() -> CardDefinition {
    let ping = || may("Deal 1 damage to any target?", dmg(target_any(), n(1)));
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2), r()]))],
        triggered_abilities: vec![cycled(ping()), on_dies(ping())],
        ..creature(
            "Jund Sojourners",
            cost(&[b(), r(), g()]),
            vec![CreatureType::Lizard, CreatureType::Shaman],
            3,
            2,
        )
    }
}

/// Grixis Sojourners — {1}{U}{B}{R} 4/3. When you cycle this card and when this creature dies, you may exile target
/// card from a graveyard. / Cycling {2}{B}
pub fn grixis_sojourners() -> CardDefinition {
    let raid = || {
        may(
            "Exile target card from a graveyard?",
            Effect::Exile {
                what: tgt(R::InGraveyard),
            },
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2), b()]))],
        triggered_abilities: vec![cycled(raid()), on_dies(raid())],
        ..creature(
            "Grixis Sojourners",
            cost(&[generic(1), u(), b(), r()]),
            vec![CreatureType::Zombie, CreatureType::Ogre],
            4,
            3,
        )
    }
}

/// Naya Sojourners — {2}{R}{G}{W} 5/3. When you cycle this card and when this creature dies, you may put a +1/+1
/// counter on target creature. / Cycling {2}{G}
pub fn naya_sojourners() -> CardDefinition {
    let feed = || {
        may(
            "Put a +1/+1 counter on target creature?",
            grow(tgt(R::Creature), 1),
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2), g()]))],
        triggered_abilities: vec![cycled(feed()), on_dies(feed())],
        ..creature(
            "Naya Sojourners",
            cost(&[generic(2), r(), g(), w()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            5,
            3,
        )
    }
}

/// Venarian Glimmer — {X}{U}. Target player reveals their hand. You choose a nonland card with mana value X or less
/// from it. That player discards that card.
pub fn venarian_glimmer() -> CardDefinition {
    card(
        "Venarian Glimmer",
        cost(&[x(), u()]),
        CardType::Instant,
        Effect::DiscardChosen {
            from: tgt(R::Player),
            count: n(1),
            filter: R::Nonland.and(R::ManaValueAtMostXFromCost),
        },
    )
}

/// Glade Watcher — {1}{G} 3/3. Defender / Formidable — {G}: This creature can attack this turn as though it didn't
/// have defender. Activate only if creatures you control have total power 8 or greater.
pub fn glade_watcher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![only_if(
            Predicate::FormidableActive {
                who: PlayerRef::You,
            },
            act(
                cost(&[g()]),
                Effect::AttackDespiteDefenderThisTurn {
                    what: Selector::This,
                },
            ),
        )],
        ..creature(
            "Glade Watcher",
            cost(&[generic(1), g()]),
            vec![CreatureType::Elemental],
            3,
            3,
        )
    }
}

/// Lurking Arynx — {4}{G} 3/5. Formidable — {2}{G}: Target creature blocks this creature this turn if able.
/// Activate only if creatures you control have total power 8 or greater.
pub fn lurking_arynx() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::FormidableActive {
                who: PlayerRef::You,
            },
            act(
                cost(&[generic(2), g()]),
                Effect::MustBlockSource {
                    what: tgt(R::Creature),
                    chooser: None,
                },
            ),
        )],
        ..creature(
            "Lurking Arynx",
            cost(&[generic(4), g()]),
            vec![CreatureType::Cat, CreatureType::Beast],
            3,
            5,
        )
    }
}

/// Giant Ambush Beetle — {3}{B/G}{R} 4/3. Haste / When this creature enters, you may have target creature block it
/// this turn if able.
pub fn giant_ambush_beetle() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![etb(may(
            "Have target creature block it this turn if able?",
            Effect::MustBlockSource {
                what: tgt(R::Creature),
                chooser: None,
            },
        ))],
        ..creature(
            "Giant Ambush Beetle",
            cost(&[generic(3), hybrid(Color::Black, Color::Green), r()]),
            vec![CreatureType::Insect],
            4,
            3,
        )
    }
}

/// Supply Caravan — {4}{W} 3/5. When this creature enters, if you control a tapped creature, create a 1/1 white
/// Warrior creature token with vigilance.
pub fn supply_caravan() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_if(
            control(R::Creature.and(R::Tapped)),
            mint(
                n(1),
                TokenDefinition {
                    keywords: vec![Keyword::Vigilance],
                    ..token(
                        "Warrior",
                        1,
                        1,
                        vec![Color::White],
                        vec![CreatureType::Warrior],
                    )
                },
            ),
        )],
        ..creature(
            "Supply Caravan",
            cost(&[generic(4), w()]),
            vec![CreatureType::Camel],
            3,
            5,
        )
    }
}

/// Phyrexian Boon — {2}{B}. Enchant creature / Enchanted creature gets +2/+1 as long as it's black. Otherwise, it
/// gets -1/-2.
pub fn phyrexian_boon() -> CardDefinition {
    aura(
        "Phyrexian Boon",
        cost(&[generic(2), b()]),
        R::Creature,
        EquipBonus {
            conditional: vec![
                ConditionalEquipBonus {
                    host_filter: color(Color::Black),
                    power: 2,
                    toughness: 1,
                    ..Default::default()
                },
                ConditionalEquipBonus {
                    host_filter: color(Color::Black).negate(),
                    power: -1,
                    toughness: -2,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    )
}

/// Aurochs — {3}{G} 2/3. Trample / Whenever this creature attacks, it gets +1/+0 until end of turn for each other
/// attacking Aurochs.
pub fn aurochs() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(pump_by(
            Selector::This,
            how_many(
                R::Creature
                    .and(kind(CreatureType::Aurochs))
                    .and(R::IsAttacking)
                    .and(R::OtherThanSource),
            ),
            n(0),
        ))],
        ..creature(
            "Aurochs",
            cost(&[generic(3), g()]),
            vec![CreatureType::Aurochs],
            2,
            3,
        )
    }
}

/// Aurochs Herd — {5}{G} 4/4. Trample / When this creature enters, you may search your library for an Aurochs card,
/// reveal it, put it into your hand, then shuffle. / Whenever this creature attacks, it gets +1/+0 until end of
/// turn for each other attacking Aurochs.
pub fn aurochs_herd() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![
            etb(may(
                "Search your library for an Aurochs card?",
                Effect::Search {
                    who: PlayerRef::You,
                    filter: kind(CreatureType::Aurochs),
                    to: ZoneDest::Hand(PlayerRef::You),
                },
            )),
            on_attack(pump_by(
                Selector::This,
                how_many(
                    R::Creature
                        .and(kind(CreatureType::Aurochs))
                        .and(R::IsAttacking)
                        .and(R::OtherThanSource),
                ),
                n(0),
            )),
        ],
        ..creature(
            "Aurochs Herd",
            cost(&[generic(5), g()]),
            vec![CreatureType::Aurochs],
            4,
            4,
        )
    }
}

/// Corpse Lunge — {2}{B}. As an additional cost to cast this spell, exile a creature card from your graveyard. /
/// Corpse Lunge deals damage equal to the exiled card's power to target creature.
pub fn corpse_lunge() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::ExileFromGraveyardForPower {
            filter: R::Creature,
        }],
        ..card(
            "Corpse Lunge",
            cost(&[generic(2), b()]),
            CardType::Instant,
            dmg(tgt(R::Creature), Value::XFromCost),
        )
    }
}

/// Spire Winder — {3}{U} 2/3. Flying / Ascend / This creature gets +1/+1 as long as you have the city's blessing.
pub fn spire_winder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![
            ascend(),
            stat(
                "This creature gets +1/+1 as long as you have the city's blessing.",
                self_if(
                    Predicate::HasCityBlessing {
                        who: PlayerRef::You,
                    },
                    1,
                    1,
                    vec![],
                ),
            ),
        ],
        ..creature(
            "Spire Winder",
            cost(&[generic(3), u()]),
            vec![CreatureType::Snake],
            2,
            3,
        )
    }
}

/// Cyclopean Giant — {2}{B}{B} 4/2. When this creature dies, target land becomes a Swamp. Exile this card.
pub fn cyclopean_giant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(seq(vec![
            Effect::BecomeBasicLand {
                what: tgt(R::Land),
                land_type: LandType::Swamp,
                duration: Duration::Permanent,
            },
            Effect::Exile {
                what: Selector::This,
            },
        ]))],
        ..creature(
            "Cyclopean Giant",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Zombie, CreatureType::Giant],
            4,
            2,
        )
    }
}

/// Marshdrinker Giant — {3}{G}{G} 4/3. When this creature enters, destroy target Island or Swamp an opponent
/// controls.
pub fn marshdrinker_giant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(destroy(tgt(theirs(
            R::HasLandType(LandType::Island).or(R::HasLandType(LandType::Swamp)),
        ))))],
        ..creature(
            "Marshdrinker Giant",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Giant, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Sulfur Elemental — {2}{R} 3/2. Flash / Split second / White creatures get +1/-1.
pub fn sulfur_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::SplitSecond],
        static_abilities: vec![stat(
            "White creatures get +1/-1.",
            StaticEffect::PumpPT {
                applies_to: each(R::Creature.and(color(Color::White))),
                power: 1,
                toughness: -1,
            },
        )],
        ..creature(
            "Sulfur Elemental",
            cost(&[generic(2), r()]),
            vec![CreatureType::Elemental],
            3,
            2,
        )
    }
}

/// Goblin Ski Patrol — {1}{R} 1/1. {1}{R}: This creature gets +2/+0 and gains flying. Its controller sacrifices it
/// at the beginning of the next end step. Activate only once and only if you control a snow Mountain.
pub fn goblin_ski_patrol() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            activate_once: true,
            ..only_if(
                control(R::HasLandType(LandType::Mountain).and(R::IsSnow)),
                act(
                    cost(&[generic(1), r()]),
                    seq(vec![
                        pump(Selector::This, 2, 0),
                        grant_eot(Selector::This, Keyword::Flying),
                        Effect::SacrificeAtNextEndStep {
                            what: Selector::This,
                        },
                    ]),
                ),
            )
        }],
        ..creature(
            "Goblin Ski Patrol",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin],
            1,
            1,
        )
    }
}

/// Kjeldoran Home Guard — {3}{W} 1/6. At end of combat, if this creature attacked or blocked this combat, put a
/// -0/-1 counter on this creature and create a 0/1 white Deserter creature token.
pub fn kjeldoran_home_guard() -> CardDefinition {
    let desert = || {
        seq(vec![
            put(Selector::This, CounterType::MinusZeroMinusOne, 1),
            mint(
                n(1),
                token(
                    "Deserter",
                    0,
                    1,
                    vec![Color::White],
                    vec![CreatureType::Deserter],
                ),
            ),
        ])
    };
    CardDefinition {
        triggered_abilities: vec![super::cmdr_kit::fought_this_combat(desert())],
        ..creature(
            "Kjeldoran Home Guard",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            1,
            6,
        )
    }
}

/// Creakwood Ghoul — {4}{B} 3/3. {B/G}{B/G}: Exile target card from a graveyard. You gain 1 life.
pub fn creakwood_ghoul() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[
                hybrid(Color::Black, Color::Green),
                hybrid(Color::Black, Color::Green),
            ]),
            seq(vec![
                Effect::Exile {
                    what: tgt(R::InGraveyard),
                },
                gain(1),
            ]),
        )],
        ..creature(
            "Creakwood Ghoul",
            cost(&[generic(4), b()]),
            vec![CreatureType::Plant, CreatureType::Zombie],
            3,
            3,
        )
    }
}

/// Prying Questions — {2}{B}. Target opponent loses 3 life and puts a card from their hand on top of their library.
pub fn prying_questions() -> CardDefinition {
    card(
        "Prying Questions",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            lose(player(PlayerRef::Target(0)), 3),
            Effect::PutCardFromHandOnTopOfLibrary {
                who: player(PlayerRef::Target(0)),
            },
        ])),
    )
}

/// Ivory Gargoyle — {4}{W} 2/2. Flying / When this creature dies, return it to the battlefield under its owner's
/// control at the beginning of the next end step and you skip your next draw step. / {4}{W}: Exile this creature.
pub fn ivory_gargoyle() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_dies(phoenix_return())],
        activated_abilities: vec![act(
            cost(&[generic(4), w()]),
            Effect::Exile {
                what: Selector::This,
            },
        )],
        ..creature(
            "Ivory Gargoyle",
            cost(&[generic(4), w()]),
            vec![CreatureType::Gargoyle],
            2,
            2,
        )
    }
}

/// Molten Firebird — {4}{R} 2/2. Flying / When this creature dies, return it to the battlefield under its owner's
/// control at the beginning of the next end step and you skip your next draw step. / {4}{R}: Exile this creature.
pub fn molten_firebird() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_dies(phoenix_return())],
        activated_abilities: vec![act(
            cost(&[generic(4), r()]),
            Effect::Exile {
                what: Selector::This,
            },
        )],
        ..creature(
            "Molten Firebird",
            cost(&[generic(4), r()]),
            vec![CreatureType::Phoenix],
            2,
            2,
        )
    }
}

/// Smiting Helix — {3}{B}. Smiting Helix deals 3 damage to any target and you gain 3 life. / Flashback {R}{W}
pub fn smiting_helix() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[r(), w()]))],
        ..card(
            "Smiting Helix",
            cost(&[generic(3), b()]),
            CardType::Sorcery,
            seq(vec![dmg(target_any(), n(3)), gain(3)]),
        )
    }
}

/// Vampiric Feast — {5}{B}{B}. Vampiric Feast deals 4 damage to any target and you gain 4 life.
pub fn vampiric_feast() -> CardDefinition {
    card(
        "Vampiric Feast",
        cost(&[generic(5), b(), b()]),
        CardType::Sorcery,
        seq(vec![dmg(target_any(), n(4)), gain(4)]),
    )
}

/// Rampart Smasher — {R/G}{R/G}{R/G}{R/G} 5/5. This creature can't be blocked by Knights or Walls.
pub fn rampart_smasher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(
            kind(CreatureType::Knight).or(kind(CreatureType::Wall))
        ))],
        ..creature(
            "Rampart Smasher",
            cost(&[
                hybrid(Color::Red, Color::Green),
                hybrid(Color::Red, Color::Green),
                hybrid(Color::Red, Color::Green),
                hybrid(Color::Red, Color::Green),
            ]),
            vec![CreatureType::Giant],
            5,
            5,
        )
    }
}

/// Surge of Righteousness — {1}{W}. Destroy target black or red creature that's attacking or blocking. You gain 2
/// life.
pub fn surge_of_righteousness() -> CardDefinition {
    card(
        "Surge of Righteousness",
        cost(&[generic(1), w()]),
        CardType::Instant,
        seq(vec![
            destroy(tgt(R::Creature
                .and(color(Color::Black).or(color(Color::Red)))
                .and(R::IsAttacking.or(R::IsBlocking)))),
            gain(2),
        ]),
    )
}

/// Wretched Camel — {1}{B} 2/1. When this creature dies, if you control a Desert or there is a Desert card in your
/// graveyard, target player discards a card.
pub fn wretched_camel() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(on_dies(when(
            Predicate::Any(vec![
                control(R::HasLandType(LandType::Desert)),
                Predicate::ValueAtLeast(
                    Value::CardsInGraveyardMatching {
                        who: PlayerRef::You,
                        filter: R::HasLandType(LandType::Desert),
                    },
                    n(1),
                ),
            ]),
            discards(tgt(R::Player), 1, false),
        )))],
        ..creature(
            "Wretched Camel",
            cost(&[generic(1), b()]),
            vec![CreatureType::Zombie, CreatureType::Camel],
            2,
            1,
        )
    }
}

/// Woodland Sleuth — {3}{G} 2/3. Morbid — When this creature enters, if a creature died this turn, return a
/// creature card at random from your graveyard to your hand.
pub fn woodland_sleuth() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_if(
            Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: n(1) },
            Effect::ReturnRandomFromGraveyard {
                who: PlayerRef::You,
                filter: R::Creature,
                count: n(1),
            },
        )],
        ..creature(
            "Woodland Sleuth",
            cost(&[generic(3), g()]),
            vec![CreatureType::Human, CreatureType::Scout],
            2,
            3,
        )
    }
}

/// Merrow Wavebreakers — {4}{U} 3/3. {1}{U}, {Q}: This creature gains flying until end of turn.
pub fn merrow_wavebreakers() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![untap_act(
            cost(&[generic(1), u()]),
            grant_eot(Selector::This, Keyword::Flying),
        )],
        ..creature(
            "Merrow Wavebreakers",
            cost(&[generic(4), u()]),
            vec![CreatureType::Merfolk, CreatureType::Soldier],
            3,
            3,
        )
    }
}

/// Merrow Grimeblotter — {3}{U/B} 2/2. {1}{U/B}, {Q}: Target creature gets -2/-0 until end of turn.
pub fn merrow_grimeblotter() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![untap_act(
            cost(&[generic(1), hybrid(Color::Blue, Color::Black)]),
            pump(tgt(R::Creature), -2, 0),
        )],
        ..creature(
            "Merrow Grimeblotter",
            cost(&[generic(3), hybrid(Color::Blue, Color::Black)]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Stream of Acid — {2}{B}{B}. Destroy target land or nonblack creature.
pub fn stream_of_acid() -> CardDefinition {
    card(
        "Stream of Acid",
        cost(&[generic(2), b(), b()]),
        CardType::Sorcery,
        destroy(tgt(
            R::Land.or(R::Creature.and(color(Color::Black).negate()))
        )),
    )
}

/// Crossroads Consecrator — {G} 1/2. {G}, {T}: Target attacking Human gets +1/+1 until end of turn.
pub fn crossroads_consecrator() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[g()]),
            pump(
                tgt(R::Creature
                    .and(kind(CreatureType::Human))
                    .and(R::IsAttacking)),
                1,
                1,
            ),
        )],
        ..creature(
            "Crossroads Consecrator",
            cost(&[g()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            2,
        )
    }
}

/// Temporal Eddy — {2}{U}{U}. Put target creature or land on top of its owner's library.
pub fn temporal_eddy() -> CardDefinition {
    card(
        "Temporal Eddy",
        cost(&[generic(2), u(), u()]),
        CardType::Sorcery,
        on_top(tgt(R::Creature.or(R::Land))),
    )
}

/// Mercenary Knight — {2}{B} 4/4. When this creature enters, sacrifice it unless you discard a creature card.
pub fn mercenary_knight() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_toll(WardCost::DiscardMatching(arc(R::Creature), 1))],
        ..creature(
            "Mercenary Knight",
            cost(&[generic(2), b()]),
            vec![
                CreatureType::Human,
                CreatureType::Mercenary,
                CreatureType::Knight,
            ],
            4,
            4,
        )
    }
}

/// Thundering Wurm — {2}{G} 4/4. When this creature enters, sacrifice it unless you discard a land card.
pub fn thundering_wurm() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_toll(WardCost::DiscardMatching(arc(R::Land), 1))],
        ..creature(
            "Thundering Wurm",
            cost(&[generic(2), g()]),
            vec![CreatureType::Wurm],
            4,
            4,
        )
    }
}

/// Pillaging Horde — {2}{R}{R} 5/5. When this creature enters, sacrifice it unless you discard a card at random.
pub fn pillaging_horde() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_toll(WardCost::DiscardRandom(1))],
        ..creature(
            "Pillaging Horde",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Human, CreatureType::Barbarian],
            5,
            5,
        )
    }
}

/// Primeval Force — {2}{G}{G}{G} 8/8. When this creature enters, sacrifice it unless you sacrifice three Forests.
pub fn primeval_force() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::SacrificeSourceUnlessSacrifice {
            filter: R::HasLandType(LandType::Forest),
            count: 3,
        })],
        ..creature(
            "Primeval Force",
            cost(&[generic(2), g(), g(), g()]),
            vec![CreatureType::Elemental],
            8,
            8,
        )
    }
}

/// Backwoods Survivalists — {3}{G} 4/3. Delirium — This creature gets +1/+1 and has trample as long as there are
/// four or more card types among cards in your graveyard.
pub fn backwoods_survivalists() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Delirium — This creature gets +1/+1 and has trample as long as there are four or more card types among cards in your graveyard.",
            self_if(
                Predicate::DeliriumActive {
                    who: PlayerRef::You,
                },
                1,
                1,
                vec![Keyword::Trample],
            ),
        )],
        ..creature(
            "Backwoods Survivalists",
            cost(&[generic(3), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Moorland Drifter — {1}{W} 2/2. Delirium — This creature has flying as long as there are four or more card types
/// among cards in your graveyard.
pub fn moorland_drifter() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Delirium — This creature has flying as long as there are four or more card types among cards in your graveyard.",
            self_if(
                Predicate::DeliriumActive {
                    who: PlayerRef::You,
                },
                0,
                0,
                vec![Keyword::Flying],
            ),
        )],
        ..creature(
            "Moorland Drifter",
            cost(&[generic(1), w()]),
            vec![CreatureType::Spirit],
            2,
            2,
        )
    }
}

/// Paranoid Parish-Blade — {2}{W} 3/2. Delirium — This creature gets +1/+0 and has first strike as long as there
/// are four or more card types among cards in your graveyard.
pub fn paranoid_parish_blade() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Delirium — This creature gets +1/+0 and has first strike as long as there are four or more card types among cards in your graveyard.",
            self_if(
                Predicate::DeliriumActive {
                    who: PlayerRef::You,
                },
                1,
                0,
                vec![Keyword::FirstStrike],
            ),
        )],
        ..creature(
            "Paranoid Parish-Blade",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Mind Knives — {1}{B}. Target opponent discards a card at random.
pub fn mind_knives() -> CardDefinition {
    card(
        "Mind Knives",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        on_target_opponent(discards(player(PlayerRef::Target(0)), 1, true)),
    )
}

/// Controlled Instincts — {U}. Enchant red or green creature / Enchanted creature doesn't untap during its
/// controller's untap step.
pub fn controlled_instincts() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap {
                applies_to: enchanted(),
            },
        )],
        ..aura(
            "Controlled Instincts",
            cost(&[u()]),
            R::Creature.and(color(Color::Red).or(color(Color::Green))),
            EquipBonus::default(),
        )
    }
}

/// Savage Conception — {3}{G}{G}. Create a 3/3 green Beast creature token. / Retrace
pub fn savage_conception() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Retrace],
        ..card(
            "Savage Conception",
            cost(&[generic(3), g(), g()]),
            CardType::Sorcery,
            mint(
                n(1),
                token("Beast", 3, 3, vec![Color::Green], vec![CreatureType::Beast]),
            ),
        )
    }
}

/// Hallowed Ground — {1}{W}. {W}{W}: Return target nonsnow land you control to its owner's hand.
pub fn hallowed_ground() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[w(), w()]),
            to_hand(tgt(yours(R::Land.and(R::IsSnow.negate())))),
        )],
        ..card(
            "Hallowed Ground",
            cost(&[generic(1), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Sigiled Contender — {3}{W} 3/3. This creature has lifelink as long as it has a +1/+1 counter on it.
pub fn sigiled_contender() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature has lifelink as long as it has a +1/+1 counter on it.",
            StaticEffect::SelfHasKeywordWhileCountersAtLeast {
                kind: CounterType::PlusOnePlusOne,
                n: 1,
                keyword: Keyword::Lifelink,
            },
        )],
        ..creature(
            "Sigiled Contender",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Opal Guardian — {W}{W}{W}. When an opponent casts a creature spell, if this permanent is an enchantment, this
/// enchantment becomes a 3/4 Gargoyle creature with flying and protection from red.
pub fn opal_guardian() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::OpponentControl,
                Effect::BecomeCreatureLosingTypes {
                    what: Selector::This,
                    power: n(3),
                    toughness: n(4),
                    creature_types: vec![CreatureType::Gargoyle],
                    keywords: vec![Keyword::Flying, Keyword::Protection(Color::Red)],
                },
            ),
            Predicate::All(vec![
                Predicate::CastSpellMatches(R::Creature),
                Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::Enchantment,
                },
            ]),
        )],
        ..card(
            "Opal Guardian",
            cost(&[w(), w(), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Homarid Warrior — {4}{U} 3/3. {U}: This creature gains shroud until end of turn and doesn't untap during your
/// next untap step. Tap it.
pub fn homarid_warrior() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[u()]), go_deep())],
        ..creature(
            "Homarid Warrior",
            cost(&[generic(4), u()]),
            vec![CreatureType::Homarid, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Deep Spawn — {5}{U}{U}{U} 6/6. Trample / At the beginning of your upkeep, sacrifice this creature unless you
/// mill two cards. / {U}: This creature gains shroud until end of turn and doesn't untap during your next untap
/// step. Tap this creature.
pub fn deep_spawn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![upkeep(Effect::If {
            cond: Predicate::ValueAtLeast(Value::LibrarySizeOf(PlayerRef::You), n(2)),
            then: Box::new(Effect::MayDoElse {
                description: "Mill two cards to keep Deep Spawn?".into(),
                body: Box::new(Effect::Mill {
                    who: Selector::You,
                    amount: n(2),
                }),
                else_: Box::new(Effect::SacrificeSource),
            }),
            else_: Box::new(Effect::SacrificeSource),
        })],
        activated_abilities: vec![act(cost(&[u()]), go_deep())],
        ..creature(
            "Deep Spawn",
            cost(&[generic(5), u(), u(), u()]),
            vec![CreatureType::Homarid],
            6,
            6,
        )
    }
}

/// Blade-Tribe Berserkers — {3}{R} 3/3. Metalcraft — When this creature enters, if you control three or more
/// artifacts, this creature gets +3/+3 and gains haste until end of turn.
pub fn blade_tribe_berserkers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_if(
            Predicate::MetalcraftActive {
                who: PlayerRef::You,
            },
            seq(vec![
                pump(Selector::This, 3, 3),
                grant_eot(Selector::This, Keyword::Haste),
            ]),
        )],
        ..creature(
            "Blade-Tribe Berserkers",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Berserker],
            3,
            3,
        )
    }
}

/// Lumengrid Drake — {3}{U} 2/2. Flying / Metalcraft — When this creature enters, if you control three or more
/// artifacts, return target creature to its owner's hand.
pub fn lumengrid_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb_if(
            Predicate::MetalcraftActive {
                who: PlayerRef::You,
            },
            to_hand(tgt(R::Creature)),
        )],
        ..creature(
            "Lumengrid Drake",
            cost(&[generic(3), u()]),
            vec![CreatureType::Drake],
            2,
            2,
        )
    }
}

/// Manticore of the Gauntlet — {4}{R} 5/4. When this creature enters, put a -1/-1 counter on target creature you
/// control. This creature deals 3 damage to target opponent or planeswalker.
pub fn manticore_of_the_gauntlet() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            put(tgt(yours(R::Creature)), CounterType::MinusOneMinusOne, 1),
            dmg(
                Selector::TargetFiltered {
                    slot: 1,
                    filter: R::OpponentPlayer.or(R::Planeswalker),
                },
                n(3),
            ),
        ]))],
        ..creature(
            "Manticore of the Gauntlet",
            cost(&[generic(4), r()]),
            vec![CreatureType::Manticore],
            5,
            4,
        )
    }
}

/// Nightsky Mimic — {1}{W/B} 2/1. Whenever you cast a spell that's both white and black, this creature has base
/// power and toughness 4/4 until end of turn and gains flying until end of turn.
pub fn nightsky_mimic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![mimic(
            Color::White,
            Color::Black,
            4,
            4,
            grant_eot(Selector::This, Keyword::Flying),
        )],
        ..creature(
            "Nightsky Mimic",
            cost(&[generic(1), hybrid(Color::White, Color::Black)]),
            vec![CreatureType::Shapeshifter],
            2,
            1,
        )
    }
}

/// Shorecrasher Mimic — {1}{G/U} 2/1. Whenever you cast a spell that's both green and blue, this creature has base
/// power and toughness 5/3 until end of turn and gains trample until end of turn.
pub fn shorecrasher_mimic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![mimic(
            Color::Green,
            Color::Blue,
            5,
            3,
            grant_eot(Selector::This, Keyword::Trample),
        )],
        ..creature(
            "Shorecrasher Mimic",
            cost(&[generic(1), hybrid(Color::Green, Color::Blue)]),
            vec![CreatureType::Shapeshifter],
            2,
            1,
        )
    }
}

/// Riverfall Mimic — {1}{U/R} 2/1. Whenever you cast a spell that's both blue and red, this creature has base power
/// and toughness 3/3 until end of turn and can't be blocked this turn.
pub fn riverfall_mimic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![mimic(
            Color::Blue,
            Color::Red,
            3,
            3,
            grant_eot(Selector::This, Keyword::Unblockable),
        )],
        ..creature(
            "Riverfall Mimic",
            cost(&[generic(1), hybrid(Color::Blue, Color::Red)]),
            vec![CreatureType::Shapeshifter],
            2,
            1,
        )
    }
}

/// Kolaghan Skirmisher — {1}{B} 2/2. Dash {2}{B}
pub fn kolaghan_skirmisher() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(dash(cost(&[generic(2), b()]))),
        ..creature(
            "Kolaghan Skirmisher",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Jade Statue — {4}. {2}: This artifact becomes a 3/6 Golem artifact creature until end of combat. Activate only
/// during combat.
pub fn jade_statue() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            during_combat(),
            act(
                cost(&[generic(2)]),
                Effect::BecomeCreature {
                    what: Selector::This,
                    power: n(3),
                    toughness: n(6),
                    creature_types: vec![CreatureType::Golem],
                    keywords: vec![],
                    duration: Duration::EndOfCombat,
                },
            ),
        )],
        ..card(
            "Jade Statue",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Elvish Handservant — {G} 1/1. Whenever a player casts a Giant spell, you may put a +1/+1 counter on this
/// creature.
pub fn elvish_handservant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                may(
                    "Put a +1/+1 counter on Elvish Handservant?",
                    grow(Selector::This, 1),
                ),
            ),
            Predicate::CastSpellMatches(kind(CreatureType::Giant)),
        )],
        ..creature(
            "Elvish Handservant",
            cost(&[g()]),
            vec![CreatureType::Elf, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Wretched Banquet — {B}. Destroy target creature if it has the least power or is tied for least power among
/// creatures on the battlefield.
pub fn wretched_banquet() -> CardDefinition {
    card(
        "Wretched Banquet",
        cost(&[b()]),
        CardType::Sorcery,
        when(
            Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: R::HasLeastPowerAmong(arc(R::Creature)),
            },
            destroy(tgt(R::Creature)),
        ),
    )
}

/// Self-Inflicted Wound — {1}{B}. Target opponent sacrifices a green or white creature of their choice. If that
/// player does, they lose 2 life.
pub fn self_inflicted_wound() -> CardDefinition {
    card(
        "Self-Inflicted Wound",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            Effect::Sacrifice {
                who: player(PlayerRef::Target(0)),
                count: n(1),
                filter: R::Creature.and(color(Color::Green).or(color(Color::White))),
            },
            when(
                Predicate::PlayerSacrificedThisResolution(PlayerRef::Target(0)),
                lose(player(PlayerRef::Target(0)), 2),
            ),
        ])),
    )
}

/// Geist Trappers — {4}{G} 3/5. Soulbond / As long as this creature is paired with another creature, both creatures
/// have reach.
pub fn geist_trappers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Soulbond],
        soulbond_bonus: Some(SoulbondBonus {
            keywords: vec![Keyword::Reach],
            ..Default::default()
        }),
        ..creature(
            "Geist Trappers",
            cost(&[generic(4), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            5,
        )
    }
}

/// Cultbrand Cinder — {4}{B/R} 3/3. When this creature enters, put a -1/-1 counter on target creature.
pub fn cultbrand_cinder() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(put(tgt(R::Creature), CounterType::MinusOneMinusOne, 1))],
        ..creature(
            "Cultbrand Cinder",
            cost(&[generic(4), hybrid(Color::Black, Color::Red)]),
            vec![CreatureType::Elemental, CreatureType::Shaman],
            3,
            3,
        )
    }
}

/// Gavony Ironwright — {2}{W} 1/4. Fateful hour — As long as you have 5 or less life, other creatures you control
/// get +1/+4.
pub fn gavony_ironwright() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Fateful hour — As long as you have 5 or less life, other creatures you control get +1/+4.",
            StaticEffect::PumpTeamIf {
                condition: Predicate::PlayerLifeAtMost {
                    who: PlayerRef::You,
                    life: 5,
                },
                applies_to: each(yours(R::Creature.and(R::OtherThanSource))),
                power: 1,
                toughness: 4,
                keywords: vec![],
            },
        )],
        ..creature(
            "Gavony Ironwright",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            1,
            4,
        )
    }
}

/// Grotag Siege-Runner — {1}{R} 2/1. {R}, Sacrifice this creature: Destroy target creature with defender. This
/// creature deals 2 damage to that creature's controller.
pub fn grotag_siege_runner() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(
            cost(&[r()]),
            seq(vec![
                destroy(tgt(R::Creature.and(R::HasKeyword(Keyword::Defender)))),
                dmg(
                    player(PlayerRef::ControllerOf(arc(Selector::Target(0)))),
                    n(2),
                ),
            ]),
        )],
        ..creature(
            "Grotag Siege-Runner",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            2,
            1,
        )
    }
}

/// Voices from the Void — {4}{B}. Domain — Target player discards a card for each basic land type among lands you
/// control.
pub fn voices_from_the_void() -> CardDefinition {
    card(
        "Voices from the Void",
        cost(&[generic(4), b()]),
        CardType::Sorcery,
        Effect::Discard {
            who: tgt(R::Player),
            amount: Value::DomainCount(PlayerRef::You),
            random: false,
        },
    )
}

/// Talara's Bane — {1}{B}. Target opponent reveals their hand. You choose a green or white creature card from it.
/// You gain life equal to that creature card's toughness, then that player discards that card.
pub fn talaras_bane() -> CardDefinition {
    card(
        "Talara's Bane",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            Effect::DiscardChosen {
                from: player(PlayerRef::Target(0)),
                count: n(1),
                filter: R::Creature.and(color(Color::Green).or(color(Color::White))),
            },
            gain_by(Value::ToughnessOf(arc(Selector::DiscardedThisResolution {
                filter: R::Creature,
            }))),
        ])),
    )
}

/// Deep-Sea Serpent — {4}{U}{U} 5/5. This creature can't attack unless defending player controls an Island.
pub fn deep_sea_serpent() -> CardDefinition {
    CardDefinition {
        keywords: vec![homebound(LandType::Island)],
        ..creature(
            "Deep-Sea Serpent",
            cost(&[generic(4), u(), u()]),
            vec![CreatureType::Serpent],
            5,
            5,
        )
    }
}

/// Red Cliffs Armada — {4}{U} 5/4. This creature can't attack unless defending player controls an Island.
pub fn red_cliffs_armada() -> CardDefinition {
    CardDefinition {
        keywords: vec![homebound(LandType::Island)],
        ..creature(
            "Red Cliffs Armada",
            cost(&[generic(4), u()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            5,
            4,
        )
    }
}

/// Steam Frigate — {2}{U} 3/3. This creature can't attack unless defending player controls an Island.
pub fn steam_frigate() -> CardDefinition {
    CardDefinition {
        keywords: vec![homebound(LandType::Island)],
        ..creature(
            "Steam Frigate",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Pirate],
            3,
            3,
        )
    }
}

/// Ethereal Whiskergill — {3}{U} 4/3. Flying / This creature can't attack unless defending player controls an
/// Island.
pub fn ethereal_whiskergill() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, homebound(LandType::Island)],
        ..creature(
            "Ethereal Whiskergill",
            cost(&[generic(3), u()]),
            vec![CreatureType::Elemental],
            4,
            3,
        )
    }
}

/// Bog Serpent — {5}{B} 5/5. This creature can't attack unless defending player controls a Swamp. / When you
/// control no Swamps, sacrifice this creature.
pub fn bog_serpent() -> CardDefinition {
    CardDefinition {
        keywords: vec![homebound(LandType::Swamp)],
        sacrifice_when_you_control_no_other: Some(R::HasLandType(LandType::Swamp)),
        ..creature(
            "Bog Serpent",
            cost(&[generic(5), b()]),
            vec![CreatureType::Serpent],
            5,
            5,
        )
    }
}

/// Suicidal Charge — {3}{B}{R}. Sacrifice this enchantment: Creatures your opponents control get -1/-1 until end of
/// turn. Those creatures attack this turn if able.
pub fn suicidal_charge() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(
            cost(&[]),
            seq(vec![
                pump(each(theirs(R::Creature)), -1, -1),
                grant_eot(each(theirs(R::Creature)), Keyword::MustAttack),
            ]),
        )],
        ..card(
            "Suicidal Charge",
            cost(&[generic(3), b(), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Unchained Berserker — {1}{R} 1/1. Protection from white / This creature gets +2/+0 as long as it's attacking.
pub fn unchained_berserker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Protection(Color::White)],
        static_abilities: vec![stat(
            "This creature gets +2/+0 as long as it's attacking.",
            self_if(
                Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::IsAttacking,
                },
                2,
                0,
                vec![],
            ),
        )],
        ..creature(
            "Unchained Berserker",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Berserker],
            1,
            1,
        )
    }
}

/// Vivien's Crocodile — {2}{G} 3/3. This creature gets +1/+1 as long as you control a Vivien planeswalker.
pub fn viviens_crocodile() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature gets +1/+1 as long as you control a Vivien planeswalker.",
            self_if(has_walker(PlaneswalkerSubtype::Vivien), 1, 1, vec![]),
        )],
        ..creature(
            "Vivien's Crocodile",
            cost(&[generic(2), g()]),
            vec![CreatureType::Crocodile, CreatureType::Spirit],
            3,
            3,
        )
    }
}

/// Tezzeret's Strider — {3} 3/1. As long as you control a Tezzeret planeswalker, this creature has menace.
pub fn tezzerets_strider() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "As long as you control a Tezzeret planeswalker, this creature has menace.",
            self_if(
                has_walker(PlaneswalkerSubtype::Tezzeret),
                0,
                0,
                vec![Keyword::Menace],
            ),
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Tezzeret's Strider",
            cost(&[generic(3)]),
            vec![CreatureType::Golem],
            3,
            1,
        )
    }
}

/// Rowan's Battleguard — {3}{R} 3/3. First strike / As long as you control a Rowan planeswalker, this creature gets
/// +3/+0.
pub fn rowans_battleguard() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        static_abilities: vec![stat(
            "As long as you control a Rowan planeswalker, this creature gets +3/+0.",
            self_if(has_walker(PlaneswalkerSubtype::Rowan), 3, 0, vec![]),
        )],
        ..creature(
            "Rowan's Battleguard",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Knight],
            3,
            3,
        )
    }
}

/// Angrath's Ambusher — {2}{B} 2/3. This creature gets +2/+0 as long as you control an Angrath planeswalker.
pub fn angraths_ambusher() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature gets +2/+0 as long as you control an Angrath planeswalker.",
            self_if(has_walker(PlaneswalkerSubtype::Angrath), 2, 0, vec![]),
        )],
        ..creature(
            "Angrath's Ambusher",
            cost(&[generic(2), b()]),
            vec![CreatureType::Orc, CreatureType::Pirate],
            2,
            3,
        )
    }
}

/// Celestial Messenger — {2}{U}{U} 3/2. Flash / Flying / This creature gets +1/+1 as long as you control a Yanling
/// planeswalker.
pub fn celestial_messenger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        static_abilities: vec![stat(
            "This creature gets +1/+1 as long as you control a Yanling planeswalker.",
            self_if(has_walker(PlaneswalkerSubtype::Yanling), 1, 1, vec![]),
        )],
        ..creature(
            "Celestial Messenger",
            cost(&[generic(2), u(), u()]),
            vec![CreatureType::Bird, CreatureType::Spirit],
            3,
            2,
        )
    }
}

/// Sacred White Deer — {1}{G} 2/2. {3}{G}, {T}: You gain 4 life. Activate only if you control a Yanggu
/// planeswalker.
pub fn sacred_white_deer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            has_walker(PlaneswalkerSubtype::Yanggu),
            tap_act(cost(&[generic(3), g()]), gain(4)),
        )],
        ..creature(
            "Sacred White Deer",
            cost(&[generic(1), g()]),
            vec![CreatureType::Elk],
            2,
            2,
        )
    }
}

/// Vivien's Jaguar — {2}{G} 3/2. Reach / {2}{G}: Return this card from your graveyard to your hand. Activate only
/// if you control a Vivien planeswalker.
pub fn viviens_jaguar() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            ..only_if(
                has_walker(PlaneswalkerSubtype::Vivien),
                act(
                    cost(&[generic(2), g()]),
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                ),
            )
        }],
        ..creature(
            "Vivien's Jaguar",
            cost(&[generic(2), g()]),
            vec![CreatureType::Cat, CreatureType::Spirit],
            3,
            2,
        )
    }
}

/// Night Revelers — {4}{R} 4/4. This creature has haste as long as an opponent controls a Human.
pub fn night_revelers() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature has haste as long as an opponent controls a Human.",
            self_if(
                Predicate::SelectorExists(each(theirs(kind(CreatureType::Human)))),
                0,
                0,
                vec![Keyword::Haste],
            ),
        )],
        ..creature(
            "Night Revelers",
            cost(&[generic(4), r()]),
            vec![CreatureType::Vampire],
            4,
            4,
        )
    }
}

/// Fumarole — {3}{B}{R}. As an additional cost to cast this spell, pay 3 life. / Destroy target creature and target
/// land.
pub fn fumarole() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::PayLife { amount: 3 }],
        ..card(
            "Fumarole",
            cost(&[generic(3), b(), r()]),
            CardType::Sorcery,
            seq(vec![
                destroy(tgt(R::Creature)),
                destroy(Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Land,
                }),
            ]),
        )
    }
}

/// Earthlore — {G}. Enchant land you control / Tap enchanted land: Target blocking creature gets +1/+2 until end of
/// turn. Activate only if enchanted land is untapped.
pub fn earthlore() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(R::IsHostOfSource),
            ..act(cost(&[]), pump(tgt(R::Creature.and(R::IsBlocking)), 1, 2))
        }],
        ..aura(
            "Earthlore",
            cost(&[g()]),
            R::Land.and(R::ControlledByYou),
            EquipBonus::default(),
        )
    }
}

/// Skulking Knight — {2}{B} 3/3. Flanking / When this creature becomes the target of a spell or ability, sacrifice
/// it.
pub fn skulking_knight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flanking],
        triggered_abilities: vec![on_self(EventKind::BecameTarget, Effect::SacrificeSource)],
        ..creature(
            "Skulking Knight",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Knight],
            3,
            3,
        )
    }
}

/// Chaos Harlequin — {2}{R}{R} 2/4. {R}: Exile the top card of your library. If that card is a land card, this
/// creature gets -4/-0 until end of turn. Otherwise, this creature gets +2/+0 until end of turn.
pub fn chaos_harlequin() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[r()]),
            seq(vec![
                Effect::ExileTopOfLibrary {
                    who: Selector::You,
                    amount: n(1),
                    link_to_source: false,
                    face_down: false,
                },
                Effect::If {
                    cond: Predicate::SelectorExists(Selector::ExiledThisResolution {
                        filter: R::Land,
                    }),
                    then: Box::new(pump(Selector::This, -4, 0)),
                    else_: Box::new(pump(Selector::This, 2, 0)),
                },
            ]),
        )],
        ..creature(
            "Chaos Harlequin",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Human],
            2,
            4,
        )
    }
}

/// Zelyon Sword — {3}. You may choose not to untap this artifact during your untap step. / {3}, {T}: Target
/// creature gets +2/+0 for as long as this artifact remains tapped.
pub fn zelyon_sword() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MayChooseNotToUntap],
        activated_abilities: vec![tap_act(
            cost(&[generic(3)]),
            Effect::PumpPT {
                what: tgt(R::Creature),
                power: n(2),
                toughness: n(0),
                duration: Duration::WhileSourceTapped,
            },
        )],
        ..card(
            "Zelyon Sword",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Spirit Shield — {3}. You may choose not to untap this artifact during your untap step. / {2}, {T}: Target
/// creature gets +0/+2 for as long as this artifact remains tapped.
pub fn spirit_shield() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MayChooseNotToUntap],
        activated_abilities: vec![tap_act(
            cost(&[generic(2)]),
            Effect::PumpPT {
                what: tgt(R::Creature),
                power: n(0),
                toughness: n(2),
                duration: Duration::WhileSourceTapped,
            },
        )],
        ..card(
            "Spirit Shield",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Fire-Omen Crane — {3}{R}{R} 3/3. Flying / Whenever this creature attacks, it deals 1 damage to target creature
/// an opponent controls.
pub fn fire_omen_crane() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(dmg(tgt(theirs(R::Creature)), n(1)))],
        ..creature(
            "Fire-Omen Crane",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Bird, CreatureType::Spirit],
            3,
            3,
        )
    }
}

/// Whalebone Glider — {2}. {2}, {T}: Target creature with power 3 or less gains flying until end of turn.
pub fn whalebone_glider() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(2)]),
            grant_eot(tgt(R::Creature.and(R::PowerAtMost(3))), Keyword::Flying),
        )],
        ..card(
            "Whalebone Glider",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Champion Lancer — {4}{W}{W} 3/3. Prevent all damage that would be dealt to this creature by creatures.
pub fn champion_lancer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::PreventDamageFromMatching(arc(R::Creature))],
        ..creature(
            "Champion Lancer",
            cost(&[generic(4), w(), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            3,
            3,
        )
    }
}

/// Tresserhorn Skyknight — {5}{B}{B} 5/3. Flying / Prevent all damage that would be dealt to this creature by
/// creatures with first strike.
pub fn tresserhorn_skyknight() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::PreventDamageFromMatching(arc(
                R::Creature.and(R::HasKeyword(Keyword::FirstStrike))
            )),
        ],
        ..creature(
            "Tresserhorn Skyknight",
            cost(&[generic(5), b(), b()]),
            vec![CreatureType::Zombie, CreatureType::Knight],
            5,
            3,
        )
    }
}

/// Deft Dismissal — {3}{W}. Deft Dismissal deals 3 damage divided as you choose among one, two, or three target
/// attacking or blocking creatures.
pub fn deft_dismissal() -> CardDefinition {
    card(
        "Deft Dismissal",
        cost(&[generic(3), w()]),
        CardType::Instant,
        Effect::DealDamageDivided {
            total: n(3),
            filter: R::Creature.and(R::IsAttacking.or(R::IsBlocking)),
            max_targets: 3,
            retaliate_to_source: false,
        },
    )
}

/// Ignite Disorder — {1}{R}. Ignite Disorder deals 3 damage divided as you choose among one, two, or three target
/// white and/or blue creatures.
pub fn ignite_disorder() -> CardDefinition {
    card(
        "Ignite Disorder",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::DealDamageDivided {
            total: n(3),
            filter: R::Creature.and(color(Color::White).or(color(Color::Blue))),
            max_targets: 3,
            retaliate_to_source: false,
        },
    )
}

/// Nath's Buffoon — {1}{B} 1/1. Protection from Elves
pub fn naths_buffoon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::ProtectionFromCreatureType(CreatureType::Elf)],
        ..creature(
            "Nath's Buffoon",
            cost(&[generic(1), b()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Warren-Scourge Elf — {1}{G} 1/1. Protection from Goblins
pub fn warren_scourge_elf() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::ProtectionFromCreatureType(CreatureType::Goblin)],
        ..creature(
            "Warren-Scourge Elf",
            cost(&[generic(1), g()]),
            vec![CreatureType::Elf, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Eunuchs' Intrigues — {2}{R}. Target opponent chooses a creature they control. Other creatures they control can't
/// block this turn.
pub fn eunuchs_intrigues() -> CardDefinition {
    card(
        "Eunuchs' Intrigues",
        cost(&[generic(2), r()]),
        CardType::Sorcery,
        on_target_opponent(choose_one_then(
            Selector::ControlledBy {
                who: PlayerRef::Target(0),
                filter: R::Creature,
            },
            PlayerRef::Target(0),
            grant_eot(
                Selector::SeparatedPile { chosen: false },
                Keyword::CantBlock,
            ),
        )),
    )
}

/// Greater Stone Spirit — {4}{R}{R} 4/4. This creature can't be blocked by creatures with flying. / {2}{R}: Until
/// end of turn, target creature gets +0/+2 and gains "{R}: This creature gets +1/+0 until end of turn."
pub fn greater_stone_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(R::HasKeyword(
            Keyword::Flying,
        )))],
        activated_abilities: vec![act(
            cost(&[generic(2), r()]),
            seq(vec![
                pump(tgt(R::Creature), 0, 2),
                Effect::GainActivatedAbility {
                    what: Selector::Target(0),
                    ability: Box::new(act(cost(&[r()]), pump(Selector::This, 1, 0))),
                    duration: Duration::EndOfTurn,
                },
            ]),
        )],
        ..creature(
            "Greater Stone Spirit",
            cost(&[generic(4), r(), r()]),
            vec![CreatureType::Elemental, CreatureType::Spirit],
            4,
            4,
        )
    }
}

/// Flickering Spirit — {3}{W} 2/2. Flying / {3}{W}: Exile this creature, then return it to the battlefield under
/// its owner's control.
pub fn flickering_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![act(
            cost(&[generic(3), w()]),
            Effect::ExileAndReturnToOwner {
                what: Selector::This,
            },
        )],
        ..creature(
            "Flickering Spirit",
            cost(&[generic(3), w()]),
            vec![CreatureType::Spirit],
            2,
            2,
        )
    }
}

/// Shield of the Ages — {2}. {2}: Prevent the next 1 damage that would be dealt to you this turn.
pub fn shield_of_the_ages() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(2)]), shield(Selector::You, 1))],
        ..card(
            "Shield of the Ages",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Conservator — {4}. {3}, {T}: Prevent the next 2 damage that would be dealt to you this turn.
pub fn conservator() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[generic(3)]), shield(Selector::You, 2))],
        ..card(
            "Conservator",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Combat Medic — {2}{W} 0/2. {1}{W}: Prevent the next 1 damage that would be dealt to any target this turn.
pub fn combat_medic() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(1), w()]), shield(target_any(), 1))],
        ..creature(
            "Combat Medic",
            cost(&[generic(2), w()]),
            vec![
                CreatureType::Human,
                CreatureType::Cleric,
                CreatureType::Soldier,
            ],
            0,
            2,
        )
    }
}

/// Midvast Protector — {3}{W} 2/3. When this creature enters, target creature you control gains protection from the
/// color of your choice until end of turn.
pub fn midvast_protector() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GrantProtectionFromChosenColor {
            what: tgt(yours(R::Creature)),
            duration: Duration::EndOfTurn,
        })],
        ..creature(
            "Midvast Protector",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            3,
        )
    }
}

/// Minion of Tevesh Szat — {4}{B}{B}{B} 4/4. At the beginning of your upkeep, this creature deals 2 damage to you
/// unless you pay {B}{B}. / {T}: Target creature gets +3/-2 until end of turn.
pub fn minion_of_tevesh_szat() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(Effect::PayManaOrElse {
            mana_cost: cost(&[b(), b()]),
            otherwise: Box::new(dmg(Selector::You, n(2))),
        })],
        activated_abilities: vec![tap_act(cost(&[]), pump(tgt(R::Creature), 3, -2))],
        ..creature(
            "Minion of Tevesh Szat",
            cost(&[generic(4), b(), b(), b()]),
            vec![CreatureType::Demon, CreatureType::Minion],
            4,
            4,
        )
    }
}

/// Svyelunite Priest — {1}{U} 1/1. {U}{U}, {T}: Target creature gains shroud until end of turn. Activate only
/// during your upkeep.
pub fn svyelunite_priest() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::All(vec![
                your_turn(),
                Predicate::CurrentStepIs(TurnStep::Upkeep),
            ]),
            tap_act(
                cost(&[u(), u()]),
                grant_eot(tgt(R::Creature), Keyword::Shroud),
            ),
        )],
        ..creature(
            "Svyelunite Priest",
            cost(&[generic(1), u()]),
            vec![CreatureType::Merfolk, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// River Darter — {2}{U} 2/3. This creature can't be blocked by Dinosaurs.
pub fn river_darter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByCreatureType(CreatureType::Dinosaur)],
        ..creature(
            "River Darter",
            cost(&[generic(2), u()]),
            vec![CreatureType::Merfolk, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// Farrelite Priest — {1}{W}{W} 1/3. {1}: Add {W}. If this ability has been activated four or more times this turn,
/// sacrifice this creature at the beginning of the next end step.
pub fn farrelite_priest() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            max_activations_per_turn: Some(u32::MAX),
            ..act(
                cost(&[generic(1)]),
                seq(vec![
                    mana_of(vec![Color::White]),
                    when(
                        Predicate::ValueAtLeast(Value::SourceActivationsThisTurn, n(4)),
                        Effect::SacrificeAtNextEndStep {
                            what: Selector::This,
                        },
                    ),
                ]),
            )
        }],
        ..creature(
            "Farrelite Priest",
            cost(&[generic(1), w(), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            3,
        )
    }
}

/// Ceaseless Searblades — {3}{R} 2/4. Whenever you activate an ability of an Elemental, this creature gets +1/+0
/// until end of turn.
pub fn ceaseless_searblades() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::AbilityActivated,
                EventScope::YourControl,
                pump(Selector::This, 1, 0),
            ),
            // Of an Elemental permanent, not of a card elsewhere (ruling); one sacrificed as the cost counts.
            subject(kind(CreatureType::Elemental).and(R::OnBattlefield.or(R::PutIntoGraveyardFromBattlefieldThisTurn))),
        )],
        ..creature(
            "Ceaseless Searblades",
            cost(&[generic(3), r()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            2,
            4,
        )
    }
}

/// Strangling Soot — {2}{B}. Destroy target creature with toughness 3 or less. / Flashback {5}{R}
pub fn strangling_soot() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(5), r()]))],
        ..card(
            "Strangling Soot",
            cost(&[generic(2), b()]),
            CardType::Instant,
            destroy(tgt(R::Creature.and(R::ToughnessAtMost(3)))),
        )
    }
}

/// Steelclad Serpent — {5}{U} 4/5. This creature can't attack unless you control another artifact.
pub fn steelclad_serpent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantAttackOrBlockUnlessYouControlCount {
            filter: arc(R::Artifact),
            min: 1,
            attack_only: true,
            block_only: false,
            exclude_self: true,
        }],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Steelclad Serpent",
            cost(&[generic(5), u()]),
            vec![CreatureType::Serpent],
            4,
            5,
        )
    }
}

/// Exiled Boggart — {1}{B} 2/2. When this creature dies, discard a card.
pub fn exiled_boggart() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(discards(Selector::You, 1, false))],
        ..creature(
            "Exiled Boggart",
            cost(&[generic(1), b()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Kjeldoran Frostbeast — {3}{G}{W} 2/4. At end of combat, destroy all creatures blocking or blocked by this
/// creature.
pub fn kjeldoran_frostbeast() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![combat_ends(destroy(each(
            R::Creature.and(R::InCombatWithSource),
        )))],
        ..creature(
            "Kjeldoran Frostbeast",
            cost(&[generic(3), g(), w()]),
            vec![CreatureType::Elemental, CreatureType::Beast],
            2,
            4,
        )
    }
}

/// Pale Wayfarer — {5}{W}{W} 4/4. {2}{W}{W}, {Q}: Target creature gains protection from the color of its
/// controller's choice until end of turn.
pub fn pale_wayfarer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![untap_act(
            cost(&[generic(2), w(), w()]),
            Effect::AsPlayer {
                who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                body: Box::new(Effect::GrantProtectionFromChosenColor {
                    what: tgt(R::Creature),
                    duration: Duration::EndOfTurn,
                }),
            },
        )],
        ..creature(
            "Pale Wayfarer",
            cost(&[generic(5), w(), w()]),
            vec![CreatureType::Spirit, CreatureType::Giant],
            4,
            4,
        )
    }
}

/// Qal Sisma Behemoth — {2}{R} 5/5. This creature can't attack or block unless you pay {2}.
pub fn qal_sisma_behemoth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantAttackOrBlockUnlessPay(2)],
        ..creature(
            "Qal Sisma Behemoth",
            cost(&[generic(2), r()]),
            vec![CreatureType::Ogre, CreatureType::Warrior],
            5,
            5,
        )
    }
}

/// Consuming Bonfire — {3}{R}{R}. Choose one — / • Consuming Bonfire deals 4 damage to target non-Elemental
/// creature. / • Consuming Bonfire deals 7 damage to target Treefolk creature.
pub fn consuming_bonfire() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elemental],
            ..Default::default()
        },
        card_types: vec![CardType::Kindred, CardType::Sorcery],
        ..card(
            "Consuming Bonfire",
            cost(&[generic(3), r(), r()]),
            CardType::Sorcery,
            Effect::ChooseMode(vec![
                dmg(
                    tgt(R::Creature.and(kind(CreatureType::Elemental).negate())),
                    n(4),
                ),
                dmg(tgt(R::Creature.and(kind(CreatureType::Treefolk))), n(7)),
            ]),
        )
    }
}

/// Hinterland Drake — {2}{U} 2/3. Flying / This creature can't block artifact creatures.
pub fn hinterland_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::CantBlockMatching(arc(R::Artifact.and(R::Creature))),
        ],
        ..creature(
            "Hinterland Drake",
            cost(&[generic(2), u()]),
            vec![CreatureType::Drake],
            2,
            3,
        )
    }
}

/// Chronosavant — {5}{W} 5/5. {1}{W}: Return this card from your graveyard to the battlefield tapped. You skip your
/// next turn.
pub fn chronosavant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            ..act(
                cost(&[generic(1), w()]),
                seq(vec![
                    Effect::ReturnSelfTapped,
                    Effect::SkipTurns {
                        who: PlayerRef::You,
                        count: n(1),
                    },
                ]),
            )
        }],
        ..creature(
            "Chronosavant",
            cost(&[generic(5), w()]),
            vec![CreatureType::Giant],
            5,
            5,
        )
    }
}

/// Sophic Centaur — {3}{G} 1/1. {2}{G}{G}, {T}, Discard a card: You gain 2 life for each card in your hand.
pub fn sophic_centaur() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            ..tap_act(
                cost(&[generic(2), g(), g()]),
                gain_by(Value::Times(
                    arc(n(2)),
                    arc(Value::HandSizeOf(PlayerRef::You)),
                )),
            )
        }],
        ..creature(
            "Sophic Centaur",
            cost(&[generic(3), g()]),
            vec![CreatureType::Centaur, CreatureType::Spellshaper],
            1,
            1,
        )
    }
}

/// Maestros Initiate — {2}{B} 3/1. {4}{U/R}, Exile this card from your graveyard: Draw two cards, then discard a
/// card.
pub fn maestros_initiate() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_self_cost: true,
            ..act(
                cost(&[generic(4), hybrid(Color::Blue, Color::Red)]),
                seq(vec![draw(2), discards(Selector::You, 1, false)]),
            )
        }],
        ..creature(
            "Maestros Initiate",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Citizen],
            3,
            1,
        )
    }
}

/// Fire Bowman — {R} 1/1. Sacrifice this creature: It deals 1 damage to any target. Activate only during your turn,
/// before attackers are declared.
pub fn fire_bowman() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            your_turn_before_attackers(),
            sac_act(cost(&[]), dmg(target_any(), n(1))),
        )],
        ..creature(
            "Fire Bowman",
            cost(&[r()]),
            vec![
                CreatureType::Human,
                CreatureType::Soldier,
                CreatureType::Archer,
            ],
            1,
            1,
        )
    }
}

/// Temple Elder — {2}{W} 1/2. {T}: You gain 1 life. Activate only during your turn, before attackers are declared.
pub fn temple_elder() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            your_turn_before_attackers(),
            tap_act(cost(&[]), gain(1)),
        )],
        ..creature(
            "Temple Elder",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            2,
        )
    }
}

/// Zuran Enchanter — {1}{U} 1/1. {2}{B}, {T}: Target player discards a card. Activate only during your turn.
pub fn zuran_enchanter() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            your_turn(),
            tap_act(cost(&[generic(2), b()]), discards(tgt(R::Player), 1, false)),
        )],
        ..creature(
            "Zuran Enchanter",
            cost(&[generic(1), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Balm of Restoration — {2}. {1}, {T}, Sacrifice this artifact: Choose one — / • You gain 2 life. / • Prevent the
/// next 2 damage that would be dealt to any target this turn.
pub fn balm_of_restoration() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..sac_act(
                cost(&[generic(1)]),
                Effect::ChooseMode(vec![gain(2), shield(target_any(), 2)]),
            )
        }],
        ..card(
            "Balm of Restoration",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Royal Trooper — {2}{W} 2/2. Whenever this creature blocks, it gets +2/+2 until end of turn.
pub fn royal_trooper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![blocks(pump(Selector::This, 2, 2))],
        ..creature(
            "Royal Trooper",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Waterkin Shaman — {1}{U} 2/1. Whenever a creature you control with flying enters, this creature gets +1/+1 until
/// end of turn.
pub fn waterkin_shaman() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                pump(Selector::This, 1, 1),
            ),
            subject(R::Creature.and(R::HasKeyword(Keyword::Flying))),
        )],
        ..creature(
            "Waterkin Shaman",
            cost(&[generic(1), u()]),
            vec![CreatureType::Elemental, CreatureType::Shaman],
            2,
            1,
        )
    }
}

/// Weldfast Wingsmith — {3}{U} 3/3. Whenever an artifact you control enters, this creature gains flying until end
/// of turn.
pub fn weldfast_wingsmith() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                grant_eot(Selector::This, Keyword::Flying),
            ),
            subject(R::Artifact),
        )],
        ..creature(
            "Weldfast Wingsmith",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            3,
            3,
        )
    }
}

/// Herd Gnarr — {3}{G} 2/2. Whenever another creature you control enters, this creature gets +2/+2 until end of
/// turn.
pub fn herd_gnarr() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::AnotherOfYours,
                pump(Selector::This, 2, 2),
            ),
            subject(R::Creature),
        )],
        ..creature(
            "Herd Gnarr",
            cost(&[generic(3), g()]),
            vec![CreatureType::Beast],
            2,
            2,
        )
    }
}

/// Soldevi Steam Beast — {5} 4/2. Whenever this creature becomes tapped, target opponent gains 2 life. / {2}:
/// Regenerate this creature.
pub fn soldevi_steam_beast() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::Tapped,
            on_target_opponent(Effect::GainLife {
                who: player(PlayerRef::Target(0)),
                amount: n(2),
            }),
        )],
        activated_abilities: vec![act(
            cost(&[generic(2)]),
            Effect::Regenerate {
                what: Selector::This,
            },
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Soldevi Steam Beast",
            cost(&[generic(5)]),
            vec![CreatureType::Beast],
            4,
            2,
        )
    }
}

/// Derelor — {3}{B} 4/4. Black spells you cast cost {B} more to cast.
pub fn derelor() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Black spells you cast cost {B} more to cast.",
            StaticEffect::ColoredSpellTax {
                filter: color(Color::Black),
                more: cost(&[b()]),
            },
        )],
        ..creature(
            "Derelor",
            cost(&[generic(3), b()]),
            vec![CreatureType::Thrull],
            4,
            4,
        )
    }
}

/// Dwarven Lightsmith — {5}{W} 3/4. Assist / When this creature enters, creatures your team controls get +1/+1
/// until end of turn.
pub fn dwarven_lightsmith() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist],
        triggered_abilities: vec![etb(pump(
            each(R::Creature.and(R::ControlledByOpponent.negate())),
            1,
            1,
        ))],
        ..creature(
            "Dwarven Lightsmith",
            cost(&[generic(5), w()]),
            vec![CreatureType::Dwarf, CreatureType::Cleric],
            3,
            4,
        )
    }
}

/// Varchild's Crusader — {3}{R} 3/2. {0}: This creature can't be blocked this turn except by Walls. Sacrifice this
/// creature at the beginning of the next end step.
pub fn varchilds_crusader() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[]),
            seq(vec![
                grant_eot(
                    Selector::This,
                    Keyword::CantBeBlockedExceptBy(arc(kind(CreatureType::Wall))),
                ),
                Effect::SacrificeAtNextEndStep {
                    what: Selector::This,
                },
            ]),
        )],
        ..creature(
            "Varchild's Crusader",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Knight],
            3,
            2,
        )
    }
}

/// Living Destiny — {3}{G}. As an additional cost to cast this spell, reveal a creature card from your hand. / You
/// gain life equal to the revealed card's mana value.
pub fn living_destiny() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::RevealFromHand {
            filter: R::Creature,
        }],
        ..card(
            "Living Destiny",
            cost(&[generic(3), g()]),
            CardType::Instant,
            gain_by(Value::RevealedForCostManaValue),
        )
    }
}

/// Stunted Growth — {3}{G}{G}. Target player chooses three cards from their hand and puts them on top of their
/// library in any order.
pub fn stunted_growth() -> CardDefinition {
    card(
        "Stunted Growth",
        cost(&[generic(3), g(), g()]),
        CardType::Sorcery,
        target_player(
            R::Player,
            Effect::PutOnLibraryFromHand {
                who: PlayerRef::Target(0),
                count: n(3),
            },
        ),
    )
}

/// Elven Fortress — {G}. {1}{G}: Target blocking creature gets +0/+1 until end of turn.
pub fn elven_fortress() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), g()]),
            pump(tgt(R::Creature.and(R::IsBlocking)), 0, 1),
        )],
        ..card(
            "Elven Fortress",
            cost(&[g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Unlikely Alliance — {1}{W}. {1}{W}: Target nonattacking, nonblocking creature gets +0/+2 until end of turn.
pub fn unlikely_alliance() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), w()]),
            pump(
                tgt(R::Creature
                    .and(R::IsAttacking.negate())
                    .and(R::IsBlocking.negate())),
                0,
                2,
            ),
        )],
        ..card(
            "Unlikely Alliance",
            cost(&[generic(1), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Gloomlance — {3}{B}{B}. Destroy target creature. If that creature was green or white, its controller discards a
/// card.
pub fn gloomlance() -> CardDefinition {
    card(
        "Gloomlance",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: color(Color::Green).or(color(Color::White)),
            },
            then: Box::new(seq(vec![
                destroy(tgt(R::Creature)),
                discards(
                    player(PlayerRef::ControllerOf(arc(Selector::Target(0)))),
                    1,
                    false,
                ),
            ])),
            else_: Box::new(destroy(tgt(R::Creature))),
        },
    )
}

/// Shrieking Specter — {5}{B} 2/2. Flying / Whenever this creature attacks, defending player discards a card.
pub fn shrieking_specter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(discards(
            player(PlayerRef::DefendingPlayer),
            1,
            false,
        ))],
        ..creature(
            "Shrieking Specter",
            cost(&[generic(5), b()]),
            vec![CreatureType::Specter],
            2,
            2,
        )
    }
}

/// Burning Cloak — {R}. Target creature gets +2/+0 until end of turn. Burning Cloak deals 2 damage to that
/// creature.
pub fn burning_cloak() -> CardDefinition {
    card(
        "Burning Cloak",
        cost(&[r()]),
        CardType::Sorcery,
        seq(vec![
            pump(tgt(R::Creature), 2, 0),
            dmg(Selector::Target(0), n(2)),
        ]),
    )
}

/// Celestial Sword — {6}. {3}, {T}: Target creature you control gets +3/+3 until end of turn. Its controller
/// sacrifices it at the beginning of the next end step.
pub fn celestial_sword() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(3)]),
            seq(vec![
                pump(tgt(yours(R::Creature)), 3, 3),
                Effect::SacrificeAtNextEndStep {
                    what: Selector::Target(0),
                },
            ]),
        )],
        ..card(
            "Celestial Sword",
            cost(&[generic(6)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Paragon of the Amesha — {2}{W} 2/2. First strike / {W}{U}{B}{R}{G}: Until end of turn, this creature becomes an
/// Angel, gets +3/+3, and gains flying and lifelink.
pub fn paragon_of_the_amesha() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        activated_abilities: vec![act(
            cost(&[w(), u(), b(), r(), g()]),
            seq(vec![
                Effect::BecomeCreatureType {
                    what: Selector::This,
                    creature_types: vec![CreatureType::Angel],
                    duration: Duration::EndOfTurn,
                },
                pump(Selector::This, 3, 3),
                grant_eot(Selector::This, Keyword::Flying),
                grant_eot(Selector::This, Keyword::Lifelink),
            ]),
        )],
        ..creature(
            "Paragon of the Amesha",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Melancholy — {2}{B}. Enchant creature / When this Aura enters, tap enchanted creature. / Enchanted creature
/// doesn't untap during its controller's untap step. / At the beginning of your upkeep, sacrifice this Aura unless
/// you pay {B}.
pub fn melancholy() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Tap { what: enchanted() }),
            upkeep_toll(cost(&[b()])),
        ],
        static_abilities: vec![stat(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap {
                applies_to: enchanted(),
            },
        )],
        ..aura(
            "Melancholy",
            cost(&[generic(2), b()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Battle Frenzy — {2}{R}. Green creatures you control get +1/+1 until end of turn. / Nongreen creatures you
/// control get +1/+0 until end of turn.
pub fn battle_frenzy() -> CardDefinition {
    card(
        "Battle Frenzy",
        cost(&[generic(2), r()]),
        CardType::Instant,
        seq(vec![
            pump(each(yours(R::Creature.and(color(Color::Green)))), 1, 1),
            pump(
                each(yours(R::Creature.and(color(Color::Green).negate()))),
                1,
                0,
            ),
        ]),
    )
}

/// Lowland Oaf — {3}{R} 3/3. {T}: Target Goblin creature you control gets +1/+0 and gains flying until end of turn.
/// Sacrifice that creature at the beginning of the next end step.
pub fn lowland_oaf() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            seq(vec![
                pump(
                    tgt(yours(R::Creature.and(kind(CreatureType::Goblin)))),
                    1,
                    0,
                ),
                grant_eot(Selector::Target(0), Keyword::Flying),
                Effect::SacrificeAtNextEndStep {
                    what: Selector::Target(0),
                },
            ]),
        )],
        ..creature(
            "Lowland Oaf",
            cost(&[generic(3), r()]),
            vec![CreatureType::Giant, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Soldevi Simulacrum — {4} 2/4. Cumulative upkeep {1} / {1}: This creature gets +1/+0 until end of turn.
pub fn soldevi_simulacrum() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[generic(1)],
        )))],
        activated_abilities: vec![act(cost(&[generic(1)]), pump(Selector::This, 1, 0))],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Soldevi Simulacrum",
            cost(&[generic(4)]),
            vec![CreatureType::Soldier],
            2,
            4,
        )
    }
}

/// Predatory Nightstalker — {3}{B}{B} 3/2. When this creature enters, you may have target opponent sacrifice a
/// creature of their choice.
pub fn predatory_nightstalker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Have target opponent sacrifice a creature?",
            on_target_opponent(Effect::Sacrifice {
                who: player(PlayerRef::Target(0)),
                count: n(1),
                filter: R::Creature,
            }),
        ))],
        ..creature(
            "Predatory Nightstalker",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Nightstalker],
            3,
            2,
        )
    }
}

/// Pyknite — {2}{G} 1/1. When this creature enters, draw a card at the beginning of the next turn's upkeep.
pub fn pyknite() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(next_upkeep(draw(1)))],
        ..creature(
            "Pyknite",
            cost(&[generic(2), g()]),
            vec![CreatureType::Ouphe],
            1,
            1,
        )
    }
}

/// Woeleecher — {5}{W} 3/5. {W}, {T}: Remove a -1/-1 counter from target creature. If you do, you gain 2 life.
pub fn woeleecher() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[w()]),
            seq(vec![
                shed(tgt(R::Creature), CounterType::MinusOneMinusOne, 1),
                when(
                    Predicate::ValueAtLeast(Value::CountersRemovedThisEffect, n(1)),
                    gain(2),
                ),
            ]),
        )],
        ..creature(
            "Woeleecher",
            cost(&[generic(5), w()]),
            vec![CreatureType::Elemental],
            3,
            5,
        )
    }
}

/// Marauding Maulhorn — {2}{R}{R} 5/3. This creature attacks each combat if able unless you control a creature
/// named Advocate of the Beast.
pub fn marauding_maulhorn() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature attacks each combat if able unless you control a creature named Advocate of the Beast.",
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword: Keyword::MustAttack,
                condition: not(control(R::Creature.and(named("Advocate of the Beast")))),
            },
        )],
        ..creature(
            "Marauding Maulhorn",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Beast],
            5,
            3,
        )
    }
}

/// Balduvian Dead — {3}{B} 2/3. {2}{R}, Exile a creature card from your graveyard: Create a 3/1 black and red
/// Graveborn creature token with haste. Sacrifice it at the beginning of the next end step.
pub fn balduvian_dead() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            exile_other_filter: Some((R::Creature.and(R::InYourGraveyard), 1)),
            ..act(
                cost(&[generic(2), r()]),
                seq(vec![
                    mint(
                        n(1),
                        TokenDefinition {
                            keywords: vec![Keyword::Haste],
                            ..token(
                                "Graveborn",
                                3,
                                1,
                                vec![Color::Black, Color::Red],
                                vec![CreatureType::Graveborn],
                            )
                        },
                    ),
                    Effect::SacrificeLastCreatedTokensAtNextEndStep,
                ]),
            )
        }],
        ..creature(
            "Balduvian Dead",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie],
            2,
            3,
        )
    }
}

/// Slinking Giant — {2}{R}{R} 4/4. Wither / Whenever this creature blocks or becomes blocked, it gets -3/-0 until
/// end of turn.
pub fn slinking_giant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Wither],
        triggered_abilities: vec![
            on_self(EventKind::Blocks, pump(Selector::This, -3, 0)),
            on_self(EventKind::BecomesBlocked, pump(Selector::This, -3, 0)),
        ],
        ..creature(
            "Slinking Giant",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Giant, CreatureType::Rogue],
            4,
            4,
        )
    }
}

/// Legions of Lim-Dûl — {1}{B}{B} 2/3. Snow swampwalk
pub fn legions_of_lim_dul() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::LandwalkFiltered(arc(R::HasLandType(
            LandType::Swamp,
        )
        .and(R::IsSnow)))],
        ..creature(
            "Legions of Lim-Dûl",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Zombie],
            2,
            3,
        )
    }
}

/// Rime Dryad — {G} 1/2. Snow forestwalk
pub fn rime_dryad() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::LandwalkFiltered(arc(R::HasLandType(
            LandType::Forest,
        )
        .and(R::IsSnow)))],
        ..creature("Rime Dryad", cost(&[g()]), vec![CreatureType::Dryad], 1, 2)
    }
}

/// Karplusan Yeti — {3}{R}{R} 3/3. {T}: This creature deals damage equal to its power to target creature. That
/// creature deals damage equal to its power to this creature.
pub fn karplusan_yeti() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), trade_damage(tgt(R::Creature)))],
        ..creature(
            "Karplusan Yeti",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Yeti],
            3,
            3,
        )
    }
}

/// Benalish Veteran — {2}{W} 2/2. Whenever this creature attacks, it gets +1/+1 until end of turn.
pub fn benalish_veteran() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(pump(Selector::This, 1, 1))],
        ..creature(
            "Benalish Veteran",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Reckless Pangolin — {2}{G} 2/2. Whenever this creature attacks, it gets +1/+1 until end of turn.
pub fn reckless_pangolin() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(pump(Selector::This, 1, 1))],
        ..creature(
            "Reckless Pangolin",
            cost(&[generic(2), g()]),
            vec![CreatureType::Pangolin],
            2,
            2,
        )
    }
}

/// Bramble Creeper — {4}{G} 0/3. Whenever this creature attacks, it gets +5/+0 until end of turn.
pub fn bramble_creeper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(pump(Selector::This, 5, 0))],
        ..creature(
            "Bramble Creeper",
            cost(&[generic(4), g()]),
            vec![CreatureType::Elemental],
            0,
            3,
        )
    }
}

/// Wu Admiral — {4}{U} 3/3. This creature gets +1/+1 as long as an opponent controls an Island.
pub fn wu_admiral() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature gets +1/+1 as long as an opponent controls an Island.",
            self_if(
                Predicate::SelectorExists(each(theirs(R::HasLandType(LandType::Island)))),
                1,
                1,
                vec![],
            ),
        )],
        ..creature(
            "Wu Admiral",
            cost(&[generic(4), u()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            3,
            3,
        )
    }
}

/// Take Inventory — {1}{U}. Draw a card, then draw cards equal to the number of cards named Take Inventory in your
/// graveyard.
pub fn take_inventory() -> CardDefinition {
    card(
        "Take Inventory",
        cost(&[generic(1), u()]),
        CardType::Sorcery,
        seq(vec![
            draw(1),
            Effect::Draw {
                who: Selector::You,
                amount: Value::CardsInGraveyardMatching {
                    who: PlayerRef::You,
                    filter: named("Take Inventory"),
                },
            },
        ]),
    )
}

/// Esper Battlemage — {2}{U} 2/2. {W}, {T}: Prevent the next 2 damage that would be dealt to you this turn. / {B},
/// {T}: Target creature gets -1/-1 until end of turn.
pub fn esper_battlemage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(cost(&[w()]), shield(Selector::You, 2)),
            tap_act(cost(&[b()]), pump(tgt(R::Creature), -1, -1)),
        ],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Esper Battlemage",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Flowstone Embrace — {1}{R}. Enchant creature / {T}: Enchanted creature gets +2/-2 until end of turn.
pub fn flowstone_embrace() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), pump(enchanted(), 2, -2))],
        ..aura(
            "Flowstone Embrace",
            cost(&[generic(1), r()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Splitting Headache — {3}{B}. Choose one — / • Target player discards two cards. / • Target player reveals their
/// hand. You choose a card from it. That player discards that card.
pub fn splitting_headache() -> CardDefinition {
    card(
        "Splitting Headache",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![
            discards(tgt(R::Player), 2, false),
            Effect::DiscardChosen {
                from: tgt(R::Player),
                count: n(1),
                filter: R::Any,
            },
        ]),
    )
}

/// Topan Ascetic — {2}{G} 2/2. Tap an untapped creature you control: This creature gets +1/+1 until end of turn.
pub fn topan_ascetic() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(R::Creature),
            tap_other_may_be_source: true,
            ..act(cost(&[]), pump(Selector::This, 1, 1))
        }],
        ..creature(
            "Topan Ascetic",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Monk],
            2,
            2,
        )
    }
}

/// Karplusan Giant — {6}{R} 3/3. Tap an untapped snow land you control: This creature gets +1/+1 until end of turn.
pub fn karplusan_giant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(R::Land.and(R::IsSnow)),
            ..act(cost(&[]), pump(Selector::This, 1, 1))
        }],
        ..creature(
            "Karplusan Giant",
            cost(&[generic(6), r()]),
            vec![CreatureType::Giant],
            3,
            3,
        )
    }
}

/// Hardy Veteran — {1}{G} 2/2. During your turn, this creature gets +0/+2.
pub fn hardy_veteran() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "During your turn, this creature gets +0/+2.",
            self_if(your_turn(), 0, 2, vec![]),
        )],
        ..creature(
            "Hardy Veteran",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Wildwood Geist — {4}{G} 3/3. During your turn, this creature gets +2/+2.
pub fn wildwood_geist() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "During your turn, this creature gets +2/+2.",
            self_if(your_turn(), 2, 2, vec![]),
        )],
        ..creature(
            "Wildwood Geist",
            cost(&[generic(4), g()]),
            vec![CreatureType::Spirit],
            3,
            3,
        )
    }
}

/// Moonlight Geist — {2}{W} 2/1. Flying / {3}{W}: Prevent all combat damage that would be dealt to and dealt by
/// this creature this turn.
pub fn moonlight_geist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![act(
            cost(&[generic(3), w()]),
            Effect::PreventAllCombatDamageInvolving {
                target: Selector::This,
                this_combat: false,
            },
        )],
        ..creature(
            "Moonlight Geist",
            cost(&[generic(2), w()]),
            vec![CreatureType::Spirit],
            2,
            1,
        )
    }
}

/// Royal Herbalist — {W} 1/1. {2}, Exile the top card of your library: You gain 1 life.
pub fn royal_herbalist() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            exile_top_cost: 1,
            ..act(cost(&[generic(2)]), gain(1))
        }],
        ..creature(
            "Royal Herbalist",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Forbidden Lore — {2}{G}. Enchant land / Enchanted land has "{T}: Target creature gets +2/+1 until end of turn."
pub fn forbidden_lore() -> CardDefinition {
    aura(
        "Forbidden Lore",
        cost(&[generic(2), g()]),
        R::Land,
        EquipBonus {
            activated_abilities: vec![tap_act(cost(&[]), pump(tgt(R::Creature), 2, 1))],
            ..Default::default()
        },
    )
}

/// Hot Springs — {1}{G}. Enchant land you control / Enchanted land has "{T}: Prevent the next 1 damage that would
/// be dealt to any target this turn."
pub fn hot_springs() -> CardDefinition {
    aura(
        "Hot Springs",
        cost(&[generic(1), g()]),
        R::Land.and(R::ControlledByYou),
        EquipBonus {
            activated_abilities: vec![tap_act(cost(&[]), shield(target_any(), 1))],
            ..Default::default()
        },
    )
}

/// Lunk Errant — {5}{R} 4/4. Whenever this creature attacks alone, it gets +1/+1 and gains trample until end of
/// turn.
pub fn lunk_errant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_attack(seq(vec![
                pump(Selector::This, 1, 1),
                grant_eot(Selector::This, Keyword::Trample),
            ])),
            Predicate::AttackingAlone,
        )],
        ..creature(
            "Lunk Errant",
            cost(&[generic(5), r()]),
            vec![CreatureType::Giant, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Yuan Shao's Infantry — {3}{R} 2/2. Whenever this creature attacks alone, this creature can't be blocked this
/// combat.
pub fn yuan_shaos_infantry() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_attack(Effect::GrantKeyword {
                what: Selector::This,
                keyword: Keyword::Unblockable,
                duration: Duration::EndOfCombat,
            }),
            Predicate::AttackingAlone,
        )],
        ..creature(
            "Yuan Shao's Infantry",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Kjeldoran Elite Guard — {3}{W} 2/2. {T}: Target creature gets +2/+2 until end of turn. When that creature leaves
/// the battlefield this turn, sacrifice this creature. Activate only during combat.
pub fn kjeldoran_elite_guard() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(during_combat(), tap_act(cost(&[]), guard(2)))],
        ..creature(
            "Kjeldoran Elite Guard",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Kjeldoran Guard — {1}{W} 1/1. {T}: Target creature gets +1/+1 until end of turn. When that creature leaves the
/// battlefield this turn, sacrifice this creature. Activate only during combat and only if defending player
/// controls no snow lands.
pub fn kjeldoran_guard() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::All(vec![
                during_combat(),
                not(Predicate::SelectorExists(each(
                    R::Land.and(R::IsSnow).and(R::ControlledByDefendingPlayer),
                ))),
            ]),
            tap_act(cost(&[]), guard(1)),
        )],
        ..creature(
            "Kjeldoran Guard",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            1,
            1,
        )
    }
}

/// Illusory Demon — {1}{U}{B} 4/3. Flying / When you cast a spell, sacrifice this creature.
pub fn illusory_demon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on(
            EventKind::SpellCast,
            EventScope::YourControl,
            Effect::SacrificeSource,
        )],
        ..creature(
            "Illusory Demon",
            cost(&[generic(1), u(), b()]),
            vec![CreatureType::Demon, CreatureType::Illusion],
            4,
            3,
        )
    }
}

/// Sickle Dancer — {2}{B} 3/2. Whenever this creature attacks, if your team controls another Warrior, this creature
/// gets +1/+1 until end of turn.
pub fn sickle_dancer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(on_attack(when(
            Predicate::SelectorExists(each(
                kind(CreatureType::Warrior)
                    .and(R::OtherThanSource)
                    .and(R::ControlledByOpponent.negate()),
            )),
            pump(Selector::This, 1, 1),
        )))],
        ..creature(
            "Sickle Dancer",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Cyclops Tyrant — {5}{R} 3/4. Intimidate / This creature can't block creatures with power 2 or less.
pub fn cyclops_tyrant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Intimidate, Keyword::CantBlockPowerAtMost(2)],
        ..creature(
            "Cyclops Tyrant",
            cost(&[generic(5), r()]),
            vec![CreatureType::Cyclops],
            3,
            4,
        )
    }
}

/// Brassclaw Orcs — {2}{R} 3/2. This creature can't block creatures with power 2 or greater.
pub fn brassclaw_orcs() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlockPowerAtLeast(2)],
        ..creature(
            "Brassclaw Orcs",
            cost(&[generic(2), r()]),
            vec![CreatureType::Orc],
            3,
            2,
        )
    }
}

/// Vectis Agents — {3}{U}{B} 4/3. {U}{B}: This creature gets -2/-0 until end of turn and can't be blocked this
/// turn.
pub fn vectis_agents() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[u(), b()]),
            seq(vec![
                pump(Selector::This, -2, 0),
                grant_eot(Selector::This, Keyword::Unblockable),
            ]),
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Vectis Agents",
            cost(&[generic(3), u(), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            4,
            3,
        )
    }
}

/// Stormbind — {1}{R}{G}. {2}, Discard a card at random: This enchantment deals 2 damage to any target.
pub fn stormbind() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            discard_cost_random: true,
            ..act(cost(&[generic(2)]), dmg(target_any(), n(2)))
        }],
        ..card(
            "Stormbind",
            cost(&[generic(1), r(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Mudbrawler Raiders — {2}{R/G}{R/G} 3/3. This creature can't be blocked by blue creatures.
pub fn mudbrawler_raiders() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(color(Color::Blue)))],
        ..creature(
            "Mudbrawler Raiders",
            cost(&[
                generic(2),
                hybrid(Color::Red, Color::Green),
                hybrid(Color::Red, Color::Green),
            ]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Barrenton Cragtreads — {2}{W/U}{W/U} 3/3. This creature can't be blocked by red creatures.
pub fn barrenton_cragtreads() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(color(Color::Red)))],
        ..creature(
            "Barrenton Cragtreads",
            cost(&[
                generic(2),
                hybrid(Color::White, Color::Blue),
                hybrid(Color::White, Color::Blue),
            ]),
            vec![CreatureType::Kithkin, CreatureType::Scout],
            3,
            3,
        )
    }
}

/// Sacred Knight — {3}{W} 3/2. This creature can't be blocked by black and/or red creatures.
pub fn sacred_knight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(
            color(Color::Black).or(color(Color::Red))
        ))],
        ..creature(
            "Sacred Knight",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            3,
            2,
        )
    }
}

/// Taoist Mystic — {2}{G} 2/2. This creature can't be blocked by creatures with horsemanship.
pub fn taoist_mystic() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(R::HasKeyword(
            Keyword::Horsemanship,
        )))],
        ..creature(
            "Taoist Mystic",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Mystic],
            2,
            2,
        )
    }
}

/// Prowling Nightstalker — {3}{B} 2/2. This creature can't be blocked except by black creatures.
pub fn prowling_nightstalker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedExceptBy(arc(color(Color::Black)))],
        ..creature(
            "Prowling Nightstalker",
            cost(&[generic(3), b()]),
            vec![CreatureType::Nightstalker],
            2,
            2,
        )
    }
}

/// Unnerving Assault — {2}{U/R}. Creatures your opponents control get -1/-0 until end of turn if {U} was spent to
/// cast this spell, and creatures you control get +1/+0 until end of turn if {R} was spent to cast this spell.
pub fn unnerving_assault() -> CardDefinition {
    card(
        "Unnerving Assault",
        cost(&[generic(2), hybrid(Color::Blue, Color::Red)]),
        CardType::Instant,
        seq(vec![
            when(
                Predicate::ManaSpentOfColorAtLeast {
                    color: Color::Blue,
                    at_least: 1,
                },
                pump(each(theirs(R::Creature)), -1, 0),
            ),
            when(
                Predicate::ManaSpentOfColorAtLeast {
                    color: Color::Red,
                    at_least: 1,
                },
                pump(each(yours(R::Creature)), 1, 0),
            ),
        ]),
    )
}

/// Sibilant Spirit — {5}{U} 5/6. Flying / Whenever this creature attacks, defending player may draw a card.
pub fn sibilant_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(Effect::MayDoBy {
            who: PlayerRef::DefendingPlayer,
            description: "Draw a card?".into(),
            body: Box::new(Effect::Draw {
                who: player(PlayerRef::DefendingPlayer),
                amount: n(1),
            }),
        })],
        ..creature(
            "Sibilant Spirit",
            cost(&[generic(5), u()]),
            vec![CreatureType::Spirit],
            5,
            6,
        )
    }
}

/// Seasoned Tactician — {2}{W} 1/3. {3}, Exile the top four cards of your library: The next time a source of your
/// choice would deal damage to you this turn, prevent that damage.
pub fn seasoned_tactician() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            exile_top_cost: 4,
            ..act(
                cost(&[generic(3)]),
                Effect::PreventNextDamageFromChosenSource {
                    filter: R::Any,
                    reflect: false,
                    to: None,
                    gain_life: false,
                    redirect_to: None,
                    whole_turn: false,
                    exile_top_per_prevented: false,
                },
            )
        }],
        ..creature(
            "Seasoned Tactician",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Advisor],
            1,
            3,
        )
    }
}

/// Wind Sail — {1}{U}. One or two target creatures gain flying until end of turn.
pub fn wind_sail() -> CardDefinition {
    card(
        "Wind Sail",
        cost(&[generic(1), u()]),
        CardType::Sorcery,
        targets(
            1,
            2,
            R::Creature,
            grant_eot(Selector::Target(0), Keyword::Flying),
        ),
    )
}

/// Hungering Yeti — {4}{R} 4/4. As long as you control a green or blue permanent, you may cast this spell as though
/// it had flash.
pub fn hungering_yeti() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "As long as you control a green or blue permanent, you may cast this spell as though it had flash.",
            StaticEffect::SelfFlashIf {
                condition: control(color(Color::Green).or(color(Color::Blue))),
            },
        )],
        ..creature(
            "Hungering Yeti",
            cost(&[generic(4), r()]),
            vec![CreatureType::Yeti],
            4,
            4,
        )
    }
}

/// Loyal Gyrfalcon — {3}{W} 3/3. Defender, flying / Whenever you cast a white spell, this creature loses defender
/// until end of turn.
pub fn loyal_gyrfalcon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Flying],
        triggered_abilities: vec![you_cast(
            color(Color::White),
            Effect::LoseKeyword {
                what: Selector::This,
                keyword: Keyword::Defender,
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature(
            "Loyal Gyrfalcon",
            cost(&[generic(3), w()]),
            vec![CreatureType::Bird],
            3,
            3,
        )
    }
}

/// Groundling Pouncer — {1}{G/U} 2/1. {G/U}: This creature gets +1/+3 and gains flying until end of turn. Activate
/// only once each turn and only if an opponent controls a creature with flying.
pub fn groundling_pouncer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..only_if(
                Predicate::SelectorExists(each(theirs(
                    R::Creature.and(R::HasKeyword(Keyword::Flying)),
                ))),
                act(
                    cost(&[hybrid(Color::Green, Color::Blue)]),
                    seq(vec![
                        pump(Selector::This, 1, 3),
                        grant_eot(Selector::This, Keyword::Flying),
                    ]),
                ),
            )
        }],
        ..creature(
            "Groundling Pouncer",
            cost(&[generic(1), hybrid(Color::Green, Color::Blue)]),
            vec![CreatureType::Faerie],
            2,
            1,
        )
    }
}

/// Skyline Scout — {1}{W} 2/1. Whenever this creature attacks, you may pay {1}{W}. If you do, it gains flying until
/// end of turn.
pub fn skyline_scout() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(may_pay(
            "Pay {1}{W} to gain flying?",
            cost(&[generic(1), w()]),
            grant_eot(Selector::This, Keyword::Flying),
        ))],
        ..creature(
            "Skyline Scout",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Scout],
            2,
            1,
        )
    }
}

/// Nightstalker Engine — {4}{B} */3. Nightstalker Engine's power is equal to the number of creature cards in your
/// graveyard.
pub fn nightstalker_engine() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Nightstalker Engine's power is equal to the number of creature cards in your graveyard.",
            StaticEffect::SelfBasePtFromValue {
                power: Value::CardsInGraveyardMatching {
                    who: PlayerRef::You,
                    filter: R::Creature,
                },
                toughness: n(3),
            },
        )],
        ..creature(
            "Nightstalker Engine",
            cost(&[generic(4), b()]),
            vec![CreatureType::Nightstalker],
            0,
            3,
        )
    }
}

/// Holy Justiciar — {3}{W} 2/1. {2}{W}, {T}: Tap target creature. If that creature is a Zombie, exile it.
pub fn holy_justiciar() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(2), w()]),
            seq(vec![
                Effect::Tap {
                    what: tgt(R::Creature),
                },
                when(
                    Predicate::EntityMatches {
                        what: Selector::Target(0),
                        filter: kind(CreatureType::Zombie),
                    },
                    Effect::Exile {
                        what: Selector::Target(0),
                    },
                ),
            ]),
        )],
        ..creature(
            "Holy Justiciar",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            1,
        )
    }
}

/// Vertigo — {R}. Vertigo deals 2 damage to target creature with flying. That creature loses flying until end of
/// turn.
pub fn vertigo() -> CardDefinition {
    card(
        "Vertigo",
        cost(&[r()]),
        CardType::Instant,
        seq(vec![
            dmg(tgt(R::Creature.and(R::HasKeyword(Keyword::Flying))), n(2)),
            Effect::LoseKeyword {
                what: Selector::Target(0),
                keyword: Keyword::Flying,
                duration: Duration::EndOfTurn,
            },
        ]),
    )
}

/// Kinscaer Harpoonist — {3}{U} 2/2. Flying / Whenever this creature attacks, you may have target creature lose
/// flying until end of turn.
pub fn kinscaer_harpoonist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(may(
            "Have target creature lose flying?",
            Effect::LoseKeyword {
                what: tgt(R::Creature),
                keyword: Keyword::Flying,
                duration: Duration::EndOfTurn,
            },
        ))],
        ..creature(
            "Kinscaer Harpoonist",
            cost(&[generic(3), u()]),
            vec![CreatureType::Kithkin, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Kelsinko Ranger — {W} 1/1. {1}{W}: Target green creature gains first strike until end of turn.
pub fn kelsinko_ranger() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), w()]),
            grant_eot(
                tgt(R::Creature.and(color(Color::Green))),
                Keyword::FirstStrike,
            ),
        )],
        ..creature(
            "Kelsinko Ranger",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Ranger],
            1,
            1,
        )
    }
}

/// Lim-Dûl's Cohort — {1}{B}{B} 2/3. Whenever this creature blocks or becomes blocked by a creature, that creature
/// can't be regenerated this turn.
pub fn lim_duls_cohort() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            blocked_by_each(
                R::Creature,
                Effect::CantBeRegeneratedThisTurn {
                    what: Selector::TriggerSource,
                },
            ),
            blocks(Effect::CantBeRegeneratedThisTurn {
                what: Selector::BlockedAttacker,
            }),
        ],
        ..creature(
            "Lim-Dûl's Cohort",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Zombie],
            2,
            3,
        )
    }
}

/// Illusionary Forces — {3}{U} 4/4. Flying / Cumulative upkeep {U}
pub fn illusionary_forces() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[u()]))),
        ],
        ..creature(
            "Illusionary Forces",
            cost(&[generic(3), u()]),
            vec![CreatureType::Illusion],
            4,
            4,
        )
    }
}

/// Hotheaded Giant — {3}{R} 4/4. Haste / This creature enters with two -1/-1 counters on it unless you've cast
/// another red spell this turn.
pub fn hotheaded_giant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        enters_with_counters: Some((
            CounterType::MinusOneMinusOne,
            Value::IfPred {
                pred: Box::new(cast_another(Color::Red)),
                then: arc(n(0)),
                else_: arc(n(2)),
            },
        )),
        ..creature(
            "Hotheaded Giant",
            cost(&[generic(3), r()]),
            vec![CreatureType::Giant, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Stormcloud Djinn — {4}{U} 3/3. Flying / This creature can block only creatures with flying. / {R}{R}: This
/// creature gets +2/+0 until end of turn and deals 1 damage to you.
pub fn stormcloud_djinn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CanBlockOnlyFlying],
        activated_abilities: vec![act(
            cost(&[r(), r()]),
            seq(vec![pump(Selector::This, 2, 0), dmg(Selector::You, n(1))]),
        )],
        ..creature(
            "Stormcloud Djinn",
            cost(&[generic(4), u()]),
            vec![CreatureType::Djinn],
            3,
            3,
        )
    }
}

/// Krovikan Elementalist — {B}{B} 1/1. {2}{R}: Target creature gets +1/+0 until end of turn. / {U}{U}: Target
/// creature you control gains flying until end of turn. Sacrifice it at the beginning of the next end step.
pub fn krovikan_elementalist() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[generic(2), r()]), pump(tgt(R::Creature), 1, 0)),
            act(
                cost(&[u(), u()]),
                seq(vec![
                    grant_eot(tgt(yours(R::Creature)), Keyword::Flying),
                    Effect::SacrificeAtNextEndStep {
                        what: Selector::Target(0),
                    },
                ]),
            ),
        ],
        ..creature(
            "Krovikan Elementalist",
            cost(&[b(), b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Steamflogger Boss — {3}{R} 3/3. Other Riggers you control get +1/+0 and have haste. / If a Rigger you control
/// would assemble a Contraption, it assembles two Contraptions instead.
pub fn steamflogger_boss() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Other Riggers you control get +1/+0 and have haste.",
            StaticEffect::PumpTeamIf {
                condition: Predicate::True,
                applies_to: each(yours(kind(CreatureType::Rigger).and(R::OtherThanSource))),
                power: 1,
                toughness: 0,
                keywords: vec![Keyword::Haste],
            },
        ), stat(
            "If a Rigger you control would assemble a Contraption, it assembles two Contraptions instead.",
            StaticEffect::RiggersAssembleTwo,
        )],
        ..creature(
            "Steamflogger Boss",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin, CreatureType::Rigger],
            3,
            3,
        )
    }
}

/// Dream Thief — {2}{U} 2/1. Flying / When this creature enters, draw a card if you've cast another blue spell this
/// turn.
pub fn dream_thief() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(when(cast_another(Color::Blue), draw(1)))],
        ..creature(
            "Dream Thief",
            cost(&[generic(2), u()]),
            vec![CreatureType::Faerie, CreatureType::Rogue],
            2,
            1,
        )
    }
}
