//! Commander-legal cards past EDHREC rank 9,000 that waited for a primitive or
//! a second look: exactly-three-color spells, transformed permanents, the
//! Heralds of Alara, Auras that shield what they enchant, old combat tricks.
//! Tests in `tests/recent_b/cmdr_dec23_d.rs`.

use super::cmdr_kit::{
    act, arc, aura, card, color, control, control_n, counters_on, creature, destroy, discards, dmg, each, equipment,
    filtered, gain, gain_by, grant_eot, grow, host_upkeep, how_many, kind, lose, may, may_pay, mint, n, named, not, on,
    on_self, only_if, player, pump, pump_by, put, sac_act, seq, shed, stat, subject, tap_act, target_player, tgt,
    theirs, to_hand, token, transforms, turned_up, untap, up_to, upkeep, upkeep_toll, when, when_attacked, your_turn,
    yours,
};
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, CumulativeUpkeepCost,
    EnchantmentSubtype, EntersChoiceMode, EquipBonus, EventKind, EventScope, Keyword, LandType, MayPlayDuration,
    SelectionRequirement as R, SplitCard, SplitHalf, StaticAbility, Subtypes, TokenDefinition, WardCost, Zone,
};
use crate::effect::shortcut::{
    blocks, choose_one_then, chosen_one, draw, etb, intervening_if, on_attack, on_dies, on_target_opponent,
    on_unblocked, target_any,
};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, LookPick, ManaPayload, PlayerRef, Predicate, Selector, StaticEffect, Value,
    VoteOption, ZoneDest, ZoneRef,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, phyrexian, r, u, w, x};

/// "[mana], {T}, Sacrifice a [color] creature, a [color] creature, and a [color] creature: Search your library for
/// a card named [name], put it onto the battlefield, then shuffle."
fn herald(mana: ManaCost, colors: [Color; 3], name: &'static str) -> ActivatedAbility {
    ActivatedAbility {
        sac_other_each: colors.map(|c| R::Creature.and(color(c))).to_vec(),
        ..tap_act(
            mana,
            Effect::Search {
                who: PlayerRef::You,
                filter: named(name),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: false,
                },
            },
        )
    }
}

/// "If enchanted land would be destroyed, instead sacrifice this Aura and that land gains indestructible until end
/// of turn."
fn saves_its_land() -> StaticAbility {
    stat(
        "If enchanted land would be destroyed, instead sacrifice this Aura and that land gains indestructible until \
         end of turn.",
        StaticEffect::SacrificedToSaveAttached,
    )
}

/// "Put that card onto the battlefield under your control. Sacrifice it when you lose control of this creature."
fn borrow(what: Selector) -> Effect {
    seq(vec![
        Effect::Move {
            what,
            to: ZoneDest::Battlefield {
                controller: PlayerRef::You,
                tapped: false,
            },
        },
        Effect::DelayUntilWithCapture {
            kind: DelayedTriggerKind::WhenYouLoseSource,
            capture: Selector::LastMoved,
            body: Box::new(Effect::SacrificePermanent {
                what: Selector::Target(0),
            }),
        },
    ])
}

/// "That player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where
/// X is the amount of mana that player paid this way." More than {2} buys nothing.
fn leak() -> Effect {
    Effect::AsPlayer {
        who: PlayerRef::ActivePlayer,
        body: Box::new(seq(vec![
            Effect::MayPayGenericUpTo {
                max: n(2),
                body: Box::new(Effect::PreventNextDamage {
                    target: Selector::You,
                    amount: Value::TriggerEventAmount,
                }),
            },
            dmg(Selector::You, n(2)),
        ])),
    }
}

/// "You may search your library and/or graveyard for a Rune card, reveal it, and put it into your hand."
fn may_rune() -> Effect {
    may(
        "Search for a Rune card?",
        crate::sets::search_library_and_or_graveyard(R::HasEnchantmentSubtype(EnchantmentSubtype::Rune)),
    )
}

/// Meandering Towershell — {3}{G}{G} 5/9. Islandwalk / Whenever this creature attacks, exile it. Return it to the
/// battlefield under your control tapped and attacking at the beginning of the declare attackers step on your next
/// turn.
pub fn meandering_towershell() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Island)],
        triggered_abilities: vec![on_attack(seq(vec![
            Effect::ExileLinked { what: Selector::This },
            Effect::DelayUntilWithCapture {
                kind: DelayedTriggerKind::YourNextTurnsDeclareAttackersStep,
                capture: Selector::This,
                body: Box::new(seq(vec![
                    Effect::Move {
                        what: Selector::TargetFiltered {
                            slot: 0,
                            filter: R::InExile,
                        },
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::You,
                            tapped: true,
                        },
                    },
                    Effect::JoinCombatAttackingChosen {
                        what: Selector::LastMoved,
                        cleanup: Default::default(),
                    },
                ])),
            },
        ]))],
        ..creature(
            "Meandering Towershell",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Turtle],
            5,
            9,
        )
    }
}

/// Haunted Plate Mail — {4}. Equipped creature gets +4/+4. / {0}: Until end of turn, this permanent becomes a 4/4
/// Spirit artifact creature that's no longer an Equipment. Activate only if you control no creatures. / Equip {4}
pub fn haunted_plate_mail() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(4)]))],
        activated_abilities: vec![only_if(
            not(control(R::Creature)),
            act(
                cost(&[]),
                seq(vec![
                    Effect::BecomeCreature {
                        what: Selector::This,
                        power: n(4),
                        toughness: n(4),
                        creature_types: vec![CreatureType::Spirit],
                        keywords: vec![],
                        duration: Duration::EndOfTurn,
                    },
                    Effect::BecomeArtifactSubtypesFor {
                        what: Selector::This,
                        subtypes: vec![],
                        duration: Duration::EndOfTurn,
                    },
                ]),
            ),
        )],
        ..equipment(
            "Haunted Plate Mail",
            cost(&[generic(4)]),
            EquipBonus {
                power: 4,
                toughness: 4,
                ..Default::default()
            },
        )
    }
}

/// Mindbender Spores — {2}{G} 0/1. Defender / Flying / Whenever this creature blocks a creature, put four fungus
/// counters on that creature. The creature gains "This creature doesn't untap during your untap step if it has a
/// fungus counter on it" and "At the beginning of your upkeep, remove a fungus counter from this creature."
pub fn mindbender_spores() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Flying],
        triggered_abilities: vec![blocks(seq(vec![
            put(Selector::BlockedAttacker, CounterType::Fungus, 4),
            Effect::GrantKeyword {
                what: Selector::BlockedAttacker,
                keyword: Keyword::DoesntUntapWhileCounter(CounterType::Fungus),
                duration: Duration::Permanent,
            },
            Effect::GrantTriggeredAbility {
                what: Selector::BlockedAttacker,
                trigger: Box::new(upkeep(shed(Selector::This, CounterType::Fungus, 1))),
                duration: Duration::Permanent,
            },
        ]))],
        ..creature(
            "Mindbender Spores",
            cost(&[generic(2), g()]),
            vec![CreatureType::Fungus, CreatureType::Wall],
            0,
            1,
        )
    }
}

/// Nature's Wrath — {4}{G}{G}. At the beginning of your upkeep, sacrifice this enchantment unless you pay {G}. /
/// Whenever a player puts an Island or blue permanent onto the battlefield, that player sacrifices an Island or
/// blue permanent of their choice. / Whenever a player puts a Swamp or black permanent onto the battlefield, that
/// player sacrifices a Swamp or black permanent of their choice.
pub fn natures_wrath() -> CardDefinition {
    CardDefinition {
        triggered_abilities: {
            let toll = |land: LandType, c: Color| {
                let caught = R::HasLandType(land).or(color(c));
                filtered(
                    on(
                        EventKind::EntersBattlefield,
                        EventScope::AnyPlayer,
                        Effect::Sacrifice {
                            who: player(PlayerRef::ControllerOf(arc(Selector::TriggerSource))),
                            count: Value::ONE,
                            filter: caught.clone(),
                        },
                    ),
                    subject(caught),
                )
            };
            vec![
                upkeep_toll(cost(&[g()])),
                toll(LandType::Island, Color::Blue),
                toll(LandType::Swamp, Color::Black),
            ]
        },
        ..card(
            "Nature's Wrath",
            cost(&[generic(4), g(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Soulcipher Board — {1}{U}. This artifact enters with three omen counters on it. / {1}{U}, {T}: Look at the top
/// two cards of your library. Put one of them into your graveyard. / Whenever a creature card is put into your
/// graveyard from anywhere, remove an omen counter from this artifact. Then if it has no omen counters on it,
/// transform it. // Cipherbound Spirit — 3/2. Flying / This creature can block only creatures with flying. /
/// {3}{U}: Draw two cards, then discard a card.
pub fn soulcipher_board() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::Omen, n(3))),
        activated_abilities: vec![tap_act(
            cost(&[generic(1), u()]),
            Effect::ChooseOneAmong {
                what: Selector::TopOfLibrary {
                    who: PlayerRef::You,
                    count: n(2),
                },
                chooser: PlayerRef::You,
                chosen: Box::new(Effect::Move {
                    what: Selector::SeparatedPile { chosen: true },
                    to: ZoneDest::Graveyard,
                }),
                other: Box::new(Effect::Noop),
            },
        )],
        triggered_abilities: vec![filtered(
            on(
                EventKind::PutIntoGraveyard,
                EventScope::YourControl,
                seq(vec![
                    shed(Selector::This, CounterType::Omen, 1),
                    when(
                        not(Predicate::SourceHasCountersAtLeast {
                            counter: CounterType::Omen,
                            n: 1,
                        }),
                        Effect::Transform { what: Selector::This },
                    ),
                ]),
            ),
            subject(R::Creature),
        )],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Flying, Keyword::CanBlockOnlyFlying],
            activated_abilities: vec![act(
                cost(&[generic(3), u()]),
                seq(vec![draw(2), discards(Selector::You, 1, false)]),
            )],
            color_indicator: vec![Color::Blue],
            ..creature("Cipherbound Spirit", cost(&[]), vec![CreatureType::Spirit], 3, 2)
        })),
        ..card(
            "Soulcipher Board",
            cost(&[generic(1), u()]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Gaze of Pain — {1}{B}. Until end of turn, whenever a creature you control attacks and isn't blocked, you may
/// choose to have it deal damage equal to its power to a target creature. If you do, it assigns no combat damage
/// this turn.
pub fn gaze_of_pain() -> CardDefinition {
    card(
        "Gaze of Pain",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        Effect::GrantTriggeredAbilityThisTurnToMatching {
            filter: yours(R::Creature),
            trigger: Box::new(on_unblocked(Effect::MayDealPowerThenNoCombatDamage {
                dealer: Selector::This,
                to: tgt(R::Creature),
            })),
        },
    )
}

/// Reins of the Vinesteed — {3}{G}. Enchant creature / Enchanted creature gets +2/+2. / When enchanted creature
/// dies, you may return this card from your graveyard to the battlefield attached to a creature that shares a
/// creature type with that creature.
pub fn reins_of_the_vinesteed() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::CreatureDied,
            EventScope::EnchantedBySource,
            may(
                "Return Reins of the Vinesteed?",
                choose_one_then(
                    Selector::SharingCreatureTypeWith(arc(Selector::TriggerSource)),
                    PlayerRef::You,
                    Effect::ReturnSelfAttachedTo { host: chosen_one() },
                ),
            ),
        )],
        ..aura(
            "Reins of the Vinesteed",
            cost(&[generic(3), g()]),
            R::Creature,
            EquipBonus {
                power: 2,
                toughness: 2,
                ..Default::default()
            },
        )
    }
}

/// Essence of the Wild — {3}{G}{G}{G} 6/6. Creatures you control enter as a copy of this creature.
pub fn essence_of_the_wild() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Creatures you control enter as a copy of this creature.",
            StaticEffect::CreaturesEnterAsCopyOf {
                filter: R::Creature,
                of: Selector::This,
            },
        )],
        ..creature(
            "Essence of the Wild",
            cost(&[generic(3), g(), g(), g()]),
            vec![CreatureType::Avatar],
            6,
            6,
        )
    }
}

/// Shapeshifter's Marrow — {2}{U}{U}. At the beginning of each opponent's upkeep, that player reveals the top card
/// of their library. If it's a creature card, the player puts the card into their graveyard and this enchantment
/// becomes a copy of that card.
pub fn shapeshifters_marrow() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::StepBegins(TurnStep::Upkeep),
            EventScope::OpponentControl,
            Effect::RevealTopThenIf {
                who: PlayerRef::ActivePlayer,
                filter: R::Creature,
                then: Box::new(seq(vec![
                    Effect::Move {
                        what: Selector::TopOfLibrary {
                            who: PlayerRef::ActivePlayer,
                            count: Value::ONE,
                        },
                        to: ZoneDest::Graveyard,
                    },
                    Effect::BecomeCopyOf {
                        what: Selector::This,
                        source: Selector::LastMoved,
                        extra_creature_types: vec![],
                        keep_own_triggered: false,
                        keep_own_activated: false,
                        keep_name: false,
                    },
                ])),
                else_: None,
            },
        )],
        ..card(
            "Shapeshifter's Marrow",
            cost(&[generic(2), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Rite of Ruin — {5}{R}{R}. Choose an order for artifacts, creatures, and lands. Each player sacrifices one
/// permanent of their choice of the first type, sacrifices two of their choice of the second type, then sacrifices
/// three of their choice of the third type.
pub fn rite_of_ruin() -> CardDefinition {
    card("Rite of Ruin", cost(&[generic(5), r(), r()]), CardType::Sorcery, {
        let kinds = [
            ("Artifacts", R::Artifact),
            ("creatures", R::Creature),
            ("lands", R::Land),
        ];
        let options = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]]
            .iter()
            .map(|order| {
                let label = order.map(|k| kinds[k].0.to_lowercase()).join(", then ");
                let steps = order
                    .iter()
                    .zip(1..)
                    .map(|(&k, count)| Effect::Sacrifice {
                        who: player(PlayerRef::EachPlayer),
                        count: n(count),
                        filter: kinds[k].1.clone(),
                    })
                    .collect();
                VoteOption::new(&label, seq(steps))
            })
            .collect();
        Effect::PlayerChoosesOne {
            who: PlayerRef::You,
            options,
        }
    })
}

/// Temporal Firestorm — {3}{R}{R}. Kicker {1}{W} and/or {1}{U} / Choose up to X creatures and/or planeswalkers you
/// control, where X is the number of times this spell was kicked. Those permanents phase out. / Temporal Firestorm
/// deals 5 damage to each creature and each planeswalker.
pub fn temporal_firestorm() -> CardDefinition {
    CardDefinition {
        kicker_options: vec![cost(&[generic(1), w()]), cost(&[generic(1), u()])],
        ..card(
            "Temporal Firestorm",
            cost(&[generic(3), r(), r()]),
            CardType::Sorcery,
            {
                let kicked = |k: u8| Value::OneIf(Box::new(Predicate::SpellWasKickedWith(k)));
                let body = || R::Creature.or(R::Planeswalker);
                seq(vec![
                    Effect::ChooseSomeAmong {
                        what: each(yours(body())),
                        chooser: PlayerRef::You,
                        count: Value::Sum(vec![kicked(0), kicked(1)]),
                        up_to: true,
                        chosen: Box::new(Effect::PhaseOut {
                            what: Selector::SeparatedPile { chosen: true },
                            until_source_leaves: false,
                        }),
                        other: Box::new(Effect::Noop),
                    },
                    dmg(each(body()), n(5)),
                ])
            },
        )
    }
}

/// Spellshift — {3}{U}. Counter target instant or sorcery spell. Its controller reveals cards from the top of their
/// library until they reveal an instant or sorcery card. That player may cast that card without paying its mana
/// cost. Then the player shuffles.
pub fn spellshift() -> CardDefinition {
    card("Spellshift", cost(&[generic(3), u()]), CardType::Instant, {
        let spell = || R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery));
        seq(vec![
            Effect::CounterSpell {
                what: tgt(R::IsSpellOnStack.and(spell())),
            },
            Effect::AsPlayer {
                who: PlayerRef::CounteredSpellController,
                body: Box::new(seq(vec![
                    Effect::RevealUntilMayCastFree {
                        max_mv: n(i32::MAX),
                        filter: Some(spell()),
                    },
                    Effect::ShuffleLibrary { who: PlayerRef::You },
                ])),
            },
        ])
    })
}

/// Essence Vortex — {1}{U}{B}. Destroy target creature unless its controller pays life equal to its toughness. A
/// creature destroyed this way can't be regenerated.
pub fn essence_vortex() -> CardDefinition {
    card(
        "Essence Vortex",
        cost(&[generic(1), u(), b()]),
        CardType::Instant,
        Effect::PlayerMayPayLifeElse {
            who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
            life: Value::ToughnessOf(arc(Selector::Target(0))),
            else_: Box::new(Effect::DestroyNoRegen { what: tgt(R::Creature) }),
        },
    )
}

/// Grind — {1}{B}. Put a -1/-1 counter on each of up to two target creatures. // Dust — {3}{W}. Aftermath / Exile
/// any number of target creatures that have -1/-1 counters on them.
pub fn grind() -> CardDefinition {
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(3), w()]),
                card_types: vec![CardType::Sorcery],
                effect: up_to(
                    20,
                    R::Creature.and(R::WithCounter(CounterType::MinusOneMinusOne)),
                    Effect::Exile {
                        what: Selector::Target(0),
                    },
                ),
            },
            fuse: false,
            aftermath: true,
        })),
        ..card(
            "Grind // Dust",
            cost(&[generic(1), b()]),
            CardType::Sorcery,
            up_to(
                2,
                R::Creature,
                put(Selector::Target(0), CounterType::MinusOneMinusOne, 1),
            ),
        )
    }
}

/// Hour of Glory — {3}{B}. Exile target creature. If that creature was a God, its controller reveals their hand and
/// exiles all cards from it with the same name as that creature.
pub fn hour_of_glory() -> CardDefinition {
    card("Hour of Glory", cost(&[generic(3), b()]), CardType::Instant, {
        let owner = || PlayerRef::ControllerOf(arc(Selector::Target(0)));
        seq(vec![
            when(
                Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: kind(CreatureType::God),
                },
                seq(vec![
                    Effect::RevealHand { who: owner() },
                    Effect::Exile {
                        what: Selector::CardsInZone {
                            who: owner(),
                            zone: Zone::Hand,
                            filter: R::SameNameAsTarget,
                        },
                    },
                ]),
            ),
            Effect::Exile { what: tgt(R::Creature) },
        ])
    })
}

/// Legion's End — {1}{B}. Exile target creature an opponent controls with mana value 2 or less and all other
/// creatures that player controls with the same name as that creature. Then that player reveals their hand and
/// exiles all cards with that name from their hand and graveyard.
pub fn legions_end() -> CardDefinition {
    card("Legion's End", cost(&[generic(1), b()]), CardType::Sorcery, {
        let them = || PlayerRef::ControllerOf(arc(Selector::Target(0)));
        let named_in = |zone: Zone| Effect::Exile {
            what: Selector::CardsInZone {
                who: them(),
                zone,
                filter: R::SameNameAsTarget,
            },
        };
        seq(vec![
            Effect::RevealHand { who: them() },
            named_in(Zone::Hand),
            named_in(Zone::Graveyard),
            Effect::Exile {
                what: Selector::Both(
                    arc(tgt(theirs(R::Creature.and(R::ManaValueAtMost(2))))),
                    arc(Selector::MatchingAmong {
                        inner: arc(Selector::SharingNameWith(arc(Selector::Target(0)))),
                        filter: R::Creature.and(R::SameControllerAsTargetSlot(0)),
                    }),
                ),
            },
        ])
    })
}

/// Veteran Bodyguard — {3}{W}{W} 2/5. As long as this creature is untapped, all damage that would be dealt to you
/// by unblocked creatures is dealt to this creature instead.
pub fn veteran_bodyguard() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "As long as this creature is untapped, all damage that would be dealt to you by unblocked creatures is dealt to this creature instead.",
            StaticEffect::AbsorbUnblockedDamageWhileUntapped,
        )],
        ..creature(
            "Veteran Bodyguard",
            cost(&[generic(3), w(), w()]),
            vec![CreatureType::Human],
            2,
            5,
        )
    }
}

/// Chaos Lord — {4}{R}{R}{R} 7/7. First strike / At the beginning of your upkeep, target opponent gains control of
/// this creature if the number of permanents is even. / This creature can attack as though it had haste unless it
/// entered this turn.
pub fn chaos_lord() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![{
            let even = || not(Predicate::ValueIsOdd(how_many(R::Permanent)));
            intervening_if(upkeep(when(
                even(),
                on_target_opponent(Effect::GainControl {
                    what: Selector::This,
                    to: Some(PlayerRef::Target(0)),
                    duration: Duration::Permanent,
                }),
            )))
        }],
        static_abilities: vec![stat(
            "This creature can attack as though it had haste unless it entered this turn.",
            StaticEffect::SelfHasKeywordWhile {
                keyword: Keyword::AttacksAsThoughHaste,
                condition: R::EnteredThisTurn.negate(),
            },
        )],
        ..creature(
            "Chaos Lord",
            cost(&[generic(4), r(), r(), r()]),
            vec![CreatureType::Human],
            7,
            7,
        )
    }
}

/// Voltaic Visionary — {1}{R} 3/1. {T}: This creature deals 2 damage to you. Exile the top card of your library.
/// You may play that card this turn. Activate only as a sorcery. / When you play a card exiled with this creature,
/// transform this creature. // Volt-Charged Berserker — 4/3. This creature can't block.
pub fn voltaic_visionary() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..tap_act(
                cost(&[]),
                seq(vec![
                    dmg(Selector::You, n(2)),
                    Effect::ExileTopOfLibrary {
                        who: Selector::You,
                        amount: Value::ONE,
                        link_to_source: true,
                        face_down: false,
                    },
                    Effect::GrantMayPlay {
                        what: Selector::LastMoved,
                        duration: MayPlayDuration::EndOfThisTurn,
                        to_owner: false,
                        exile_after: false,
                        pay_own_cost: true,
                        any_color: false,
                    },
                ]),
            )
        }],
        triggered_abilities: [EventKind::SpellCast, EventKind::LandPlayed]
            .map(|played| {
                filtered(
                    on(
                        played,
                        EventScope::YourControl,
                        Effect::Transform { what: Selector::This },
                    ),
                    Predicate::TriggerCardExiledWithSource,
                )
            })
            .to_vec(),
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::CantBlock],
            color_indicator: vec![Color::Red],
            ..creature(
                "Volt-Charged Berserker",
                cost(&[]),
                vec![CreatureType::Human, CreatureType::Berserker],
                4,
                3,
            )
        })),
        ..creature(
            "Voltaic Visionary",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            3,
            1,
        )
    }
}

/// Kheru Lich Lord — {3}{B}{G}{U} 4/4. At the beginning of your upkeep, you may pay {2}{B}. If you do, return a
/// creature card at random from your graveyard to the battlefield. It gains flying, trample, and haste. Exile that
/// card at the beginning of your next end step. If it would leave the battlefield, exile it instead of putting it
/// anywhere else.
pub fn kheru_lich_lord() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(may_pay(
            "Pay {2}{B} to return a creature card at random?",
            cost(&[generic(2), b()]),
            Effect::ChooseOneAtRandomAmong {
                what: Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: Zone::Graveyard,
                    filter: R::Creature,
                },
                chosen: Box::new(seq(vec![
                    Effect::Move {
                        what: Selector::SeparatedPile { chosen: true },
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::You,
                            tapped: false,
                        },
                    },
                    Effect::GrantKeywords {
                        what: Selector::LastMoved,
                        keywords: vec![Keyword::Flying, Keyword::Trample, Keyword::Haste],
                        duration: Duration::Permanent,
                    },
                    Effect::ExileIfLeavesBattlefield {
                        what: Selector::LastMoved,
                    },
                    Effect::DelayUntilWithCapture {
                        kind: DelayedTriggerKind::YourNextEndStep,
                        capture: Selector::LastMoved,
                        body: Box::new(Effect::Exile {
                            what: Selector::Target(0),
                        }),
                    },
                ])),
                other: Box::new(Effect::Noop),
            },
        ))],
        ..creature(
            "Kheru Lich Lord",
            cost(&[generic(3), b(), g(), u()]),
            vec![CreatureType::Zombie, CreatureType::Wizard],
            4,
            4,
        )
    }
}

/// Sun-Blessed Guardian — {1}{W} 2/2. {5}{R/P}: Transform this creature. Activate only as a sorcery. // Furnace-
/// Blessed Conqueror — 3/3. Whenever this creature attacks, create a tapped and attacking token that's a copy of
/// it. Put a +1/+1 counter on that token for each +1/+1 counter on this creature. Sacrifice that token at the
/// beginning of the next end step.
pub fn sun_blessed_guardian() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![transforms(cost(&[generic(5), phyrexian(Color::Red)]))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![on_attack(seq(vec![
                Effect::TokenCopyTappedAttacking { source: Selector::This },
                Effect::AddCounter {
                    what: Selector::LastCreatedToken,
                    kind: CounterType::PlusOnePlusOne,
                    amount: counters_on(Selector::This, CounterType::PlusOnePlusOne),
                },
                Effect::SacrificeAtNextEndStep {
                    what: Selector::LastCreatedToken,
                },
            ]))],
            color_indicator: vec![Color::White, Color::Red],
            ..creature(
                "Furnace-Blessed Conqueror",
                cost(&[]),
                vec![CreatureType::Phyrexian, CreatureType::Cleric],
                3,
                3,
            )
        })),
        ..creature(
            "Sun-Blessed Guardian",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Spoils of the Hunt — {2}{G}. Target creature you control gets +1/+0 until end of turn for each mana from a
/// Treasure that was spent to cast this spell. Then that creature deals damage equal to its power to target
/// creature an opponent controls.
pub fn spoils_of_the_hunt() -> CardDefinition {
    card(
        "Spoils of the Hunt",
        cost(&[generic(2), g()]),
        CardType::Instant,
        seq(vec![
            pump_by(tgt(yours(R::Creature)), Value::TreasureManaSpentToCastSource, n(0)),
            Effect::DealDamageEqualToPower {
                source: Selector::Target(0),
                target: Selector::TargetFiltered {
                    slot: 1,
                    filter: theirs(R::Creature),
                },
            },
        ]),
    )
}

/// Energy Vortex — {3}{U}{U}. As this enchantment enters, choose an opponent. / At the beginning of your upkeep,
/// remove all vortex counters from this enchantment. / At the beginning of the chosen player's upkeep, this
/// enchantment deals 3 damage to that player unless they pay {1} for each vortex counter on this enchantment. /
/// {X}: Put X vortex counters on this enchantment. Activate only during your upkeep.
pub fn energy_vortex() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::ChoosePlayerForSource { opponent: true }),
        triggered_abilities: vec![
            upkeep(Effect::RemoveCounter {
                what: Selector::This,
                kind: CounterType::Vortex,
                amount: counters_on(Selector::This, CounterType::Vortex),
            }),
            filtered(
                on(
                    EventKind::StepBegins(TurnStep::Upkeep),
                    EventScope::AnyPlayer,
                    // Paying for no counters costs nothing.
                    when(
                        Predicate::SourceHasCountersAtLeast {
                            counter: CounterType::Vortex,
                            n: 1,
                        },
                        Effect::UnlessPlayerPays {
                            who: PlayerRef::ChosenPlayerOfSource,
                            cost: WardCost::GenericCountersOnSource(CounterType::Vortex),
                            then: Box::new(dmg(player(PlayerRef::ChosenPlayerOfSource), n(3))),
                            if_paid: None,
                        },
                    ),
                ),
                Predicate::IsTurnOf(PlayerRef::ChosenPlayerOfSource),
            ),
        ],
        activated_abilities: vec![only_if(
            Predicate::All(vec![your_turn(), Predicate::CurrentStepIs(TurnStep::Upkeep)]),
            act(
                cost(&[x()]),
                Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::Vortex,
                    amount: Value::XFromCost,
                },
            ),
        )],
        ..card(
            "Energy Vortex",
            cost(&[generic(3), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Ebon Praetor — {4}{B}{B} 5/5. First strike, trample / At the beginning of your upkeep, put a -2/-2 counter on
/// this creature. / Sacrifice a creature: Remove a -2/-2 counter from this creature. If the sacrificed creature was
/// a Thrull, put a +1/+0 counter on this creature. Activate only during your upkeep and only once each turn.
pub fn ebon_praetor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike, Keyword::Trample],
        triggered_abilities: vec![upkeep(put(Selector::This, CounterType::MinusTwoMinusTwo, 1))],
        activated_abilities: vec![only_if(
            Predicate::All(vec![your_turn(), Predicate::CurrentStepIs(TurnStep::Upkeep)]),
            ActivatedAbility {
                sac_other_filter: Some((R::Creature, 1)),
                sac_other_may_be_source: true,
                once_per_turn: true,
                ..act(
                    cost(&[]),
                    seq(vec![
                        shed(Selector::This, CounterType::MinusTwoMinusTwo, 1),
                        when(
                            Predicate::EntityMatches {
                                what: Selector::SacrificedCard,
                                filter: kind(CreatureType::Thrull),
                            },
                            put(Selector::This, CounterType::PlusOnePlusZero, 1),
                        ),
                    ]),
                )
            },
        )],
        ..creature(
            "Ebon Praetor",
            cost(&[generic(4), b(), b()]),
            vec![CreatureType::Avatar, CreatureType::Praetor],
            5,
            5,
        )
    }
}

/// Lim-Dûl's Paladin — {2}{B}{R} 0/3. Trample / At the beginning of your upkeep, you may discard a card. If you
/// don't, sacrifice this creature and draw a card. / Whenever this creature becomes blocked, it gets +6/+3 until
/// end of turn. / Whenever this creature attacks and isn't blocked, it assigns no combat damage this turn and
/// defending player loses 4 life.
pub fn lim_duls_paladin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![
            upkeep(Effect::MayDiscard {
                description: "Discard a card? If you don't, sacrifice Lim-Dûl's Paladin and draw a card.".into(),
                count: Value::ONE,
                then: Box::new(Effect::Noop),
                else_: Some(Box::new(seq(vec![Effect::SacrificeSource, draw(1)]))),
            }),
            on_self(EventKind::BecomesBlocked, pump(Selector::This, 6, 3)),
            on_unblocked(seq(vec![
                Effect::AssignsNoCombatDamageThisTurn { what: Selector::This },
                lose(player(PlayerRef::DefendingPlayer), 4),
            ])),
        ],
        ..creature(
            "Lim-Dûl's Paladin",
            cost(&[generic(2), b(), r()]),
            vec![CreatureType::Human, CreatureType::Knight],
            0,
            3,
        )
    }
}

/// Maelstrom Djinn — {7}{U} 5/6. Flying / Morph {2}{U} / When this creature is turned face up, put two time
/// counters on it and it gains vanishing.
pub fn maelstrom_djinn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Morph(cost(&[generic(2), u()]))],
        triggered_abilities: vec![turned_up(seq(vec![
            put(Selector::This, CounterType::Time, 2),
            Effect::GrantKeyword {
                what: Selector::This,
                keyword: Keyword::Vanishing(0),
                duration: Duration::Permanent,
            },
        ]))],
        ..creature(
            "Maelstrom Djinn",
            cost(&[generic(7), u()]),
            vec![CreatureType::Djinn],
            5,
            6,
        )
    }
}

/// Thelon's Chant — {1}{G}{G}. At the beginning of your upkeep, sacrifice this enchantment unless you pay {G}. /
/// Whenever a player puts a Swamp onto the battlefield, this enchantment deals 3 damage to that player unless the
/// player puts a -1/-1 counter on a creature they control.
pub fn thelons_chant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            upkeep_toll(cost(&[g()])),
            filtered(
                on(
                    EventKind::EntersBattlefield,
                    EventScope::AnyPlayer,
                    Effect::AsPlayer {
                        who: PlayerRef::ControllerOf(arc(Selector::TriggerSource)),
                        body: Box::new(Effect::If {
                            cond: control(R::Creature),
                            then: Box::new(Effect::MayDoElse {
                                description:
                                    "Put a -1/-1 counter on a creature you control instead of taking 3 damage?".into(),
                                body: Box::new(choose_one_then(
                                    each(yours(R::Creature)),
                                    PlayerRef::You,
                                    put(chosen_one(), CounterType::MinusOneMinusOne, 1),
                                )),
                                else_: Box::new(dmg(Selector::You, n(3))),
                            }),
                            else_: Box::new(dmg(Selector::You, n(3))),
                        }),
                    },
                ),
                subject(R::HasLandType(LandType::Swamp)),
            ),
        ],
        ..card(
            "Thelon's Chant",
            cost(&[generic(1), g(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Azra Bladeseeker — {2}{R} 3/2. When this creature enters, each player on your team may discard a card, then each
/// player who discarded a card this way draws a card.
pub fn azra_bladeseeker() -> CardDefinition {
    let rummage = || Effect::MayDiscard {
        description: "Discard a card to draw a card?".into(),
        count: Value::ONE,
        then: Box::new(draw(1)),
        else_: None,
    };
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            rummage(),
            Effect::EachPlayerDoes { who: PlayerRef::EachTeammate, body: Box::new(rummage()) },
        ]))],
        ..creature(
            "Azra Bladeseeker",
            cost(&[generic(2), r()]),
            vec![CreatureType::Azra, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Glamer Spinners — {4}{W/U} 2/4. Flash / Flying / When this creature enters, attach all Auras enchanting target
/// permanent to another permanent with the same controller.
pub fn glamer_spinners() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![etb(choose_one_then(
            Selector::MatchingAmong {
                inner: arc(Selector::EachPermanentExceptTargets(R::Permanent)),
                filter: R::SameControllerAsTargetSlot(0),
            },
            PlayerRef::You,
            Effect::Attach {
                what: Selector::MatchingAmong {
                    inner: arc(Selector::AttachedToMe(arc(tgt(R::Permanent)))),
                    filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Aura),
                },
                to: chosen_one(),
            },
        ))],
        ..creature(
            "Glamer Spinners",
            cost(&[generic(4), hybrid(Color::White, Color::Blue)]),
            vec![CreatureType::Faerie, CreatureType::Wizard],
            2,
            4,
        )
    }
}

/// Loyal Cathar — {W}{W} 2/2. Vigilance / When this creature dies, return it to the battlefield transformed under
/// your control at the beginning of the next end step. // Unhallowed Cathar — 2/1. This creature can't block.
pub fn loyal_cathar() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![on_dies(Effect::DelayUntil {
            kind: DelayedTriggerKind::NextEndStep,
            body: Box::new(Effect::ExileSelfReturnTransformed),
        })],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::CantBlock],
            color_indicator: vec![Color::Black],
            ..creature(
                "Unhallowed Cathar",
                cost(&[]),
                vec![CreatureType::Zombie, CreatureType::Soldier],
                2,
                1,
            )
        })),
        ..creature(
            "Loyal Cathar",
            cost(&[w(), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Phantasmal Sphere — {1}{U} 0/1. Flying / At the beginning of your upkeep, put a +1/+1 counter on this creature,
/// then sacrifice this creature unless you pay {1} for each +1/+1 counter on it. / When this creature leaves the
/// battlefield, target opponent creates an X/X blue Orb creature token with flying, where X is the number of +1/+1
/// counters on this creature.
pub fn phantasmal_sphere() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            upkeep(seq(vec![
                grow(Selector::This, 1),
                Effect::SacrificeSourceUnlessPayValue {
                    generic: counters_on(Selector::This, CounterType::PlusOnePlusOne),
                },
            ])),
            on_self(
                EventKind::PermanentLeavesBattlefield,
                on_target_opponent(Effect::CreateToken {
                    who: PlayerRef::Target(0),
                    count: Value::ONE,
                    definition: arc(TokenDefinition {
                        keywords: vec![Keyword::Flying],
                        dynamic_pt: Some((
                            counters_on(Selector::This, CounterType::PlusOnePlusOne),
                            counters_on(Selector::This, CounterType::PlusOnePlusOne),
                        )),
                        ..token("Orb", 0, 0, vec![Color::Blue], vec![CreatureType::Orb])
                    }),
                }),
            ),
        ],
        ..creature(
            "Phantasmal Sphere",
            cost(&[generic(1), u()]),
            vec![CreatureType::Illusion],
            0,
            1,
        )
    }
}

/// Lammastide Weave — {1}{G}. Choose a card name, then target player mills a card. If a card with the chosen name
/// was milled this way, you gain life equal to its mana value. / Draw a card.
pub fn lammastide_weave() -> CardDefinition {
    card(
        "Lammastide Weave",
        cost(&[generic(1), g()]),
        CardType::Instant,
        seq(vec![
            Effect::NameCard {
                what: Selector::This,
                restrict_to: None,
            },
            Effect::Mill {
                who: tgt(R::Player),
                amount: Value::ONE,
            },
            when(
                Predicate::EntityMatches {
                    what: Selector::LastMoved,
                    filter: R::NamedBySource,
                },
                gain_by(Value::ManaValueOf(arc(Selector::LastMoved))),
            ),
            draw(1),
        ]),
    )
}

/// Martyr of Bones — {B} 1/1. {1}, Reveal X black cards from your hand, Sacrifice this creature: Exile up to X
/// target cards from a single graveyard.
pub fn martyr_of_bones() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(
            cost(&[generic(1)]),
            Effect::CapTargetsAt {
                amount: Value::CardsInHandMatching {
                    who: PlayerRef::You,
                    filter: color(Color::Black),
                },
                body: Box::new(up_to(
                    20,
                    R::InGraveyard.and(R::SameGraveyardAsTargetSlot(0)),
                    Effect::Exile {
                        what: Selector::Target(0),
                    },
                )),
            },
        )],
        ..creature(
            "Martyr of Bones",
            cost(&[b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Rally — {W}{W}. Blocking creatures get +1/+1 until end of turn.
pub fn rally() -> CardDefinition {
    card(
        "Rally",
        cost(&[w(), w()]),
        CardType::Instant,
        pump(each(R::Creature.and(R::IsBlocking)), 1, 1),
    )
}

/// Thought Hemorrhage — {2}{B}{R}. Choose a nonland card name. Target player reveals their hand. Thought Hemorrhage
/// deals 3 damage to that player for each card with the chosen name revealed this way. Search that player's
/// graveyard, hand, and library for all cards with that name and exile them. Then that player shuffles.
pub fn thought_hemorrhage() -> CardDefinition {
    card(
        "Thought Hemorrhage",
        cost(&[generic(2), b(), r()]),
        CardType::Sorcery,
        Effect::NameCardThenExileFromZones {
            who: PlayerRef::ControllerOf(arc(tgt(R::Player))),
            count: u32::MAX,
            filter: R::Nonland,
            per_hand_card: Box::new(dmg(Selector::You, Value::Times(arc(n(3)), arc(Value::XFromCost)))),
        },
    )
}

/// Unmoored Ego — {1}{U}{B}. Choose a card name. Search target opponent's graveyard, hand, and library for up to
/// four cards with that name and exile them. That player shuffles, then draws a card for each card exiled from
/// their hand this way.
pub fn unmoored_ego() -> CardDefinition {
    card(
        "Unmoored Ego",
        cost(&[generic(1), u(), b()]),
        CardType::Sorcery,
        on_target_opponent(Effect::NameCardThenExileFromZones {
            who: PlayerRef::Target(0),
            count: 4,
            filter: R::Any,
            per_hand_card: Box::new(Effect::Draw {
                who: Selector::You,
                amount: Value::XFromCost,
            }),
        }),
    )
}

/// Ogre Geargrabber — {4}{R}{R} 4/4. Whenever this creature attacks, gain control of target Equipment an opponent
/// controls until end of turn. Attach it to this creature. When you lose control of that Equipment, unattach it.
pub fn ogre_geargrabber() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(seq(vec![
            Effect::GainControl {
                what: tgt(theirs(R::HasArtifactSubtype(ArtifactSubtype::Equipment))),
                to: None,
                duration: Duration::EndOfTurn,
            },
            Effect::Attach {
                what: Selector::Target(0),
                to: Selector::This,
            },
            // Off whatever creature it's on by then (ruling).
            Effect::DelayUntilWithCapture {
                kind: crate::effect::DelayedTriggerKind::WhenYouLoseControlOfTarget,
                capture: Selector::Target(0),
                body: Box::new(Effect::Unattach { what: Selector::Target(0) }),
            },
        ]))],
        ..creature(
            "Ogre Geargrabber",
            cost(&[generic(4), r(), r()]),
            vec![CreatureType::Ogre, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Kudzu — {1}{G}{G}. Enchant land / When enchanted land becomes tapped, destroy it. That land's controller may
/// attach this Aura to a land of their choice.
pub fn kudzu() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::Tapped,
            EventScope::EnchantedBySource,
            seq(vec![
                destroy(Selector::TriggerSource),
                Effect::ChooseSomeAmong {
                    what: each(R::Land),
                    chooser: PlayerRef::ControllerOf(arc(Selector::TriggerSource)),
                    count: Value::ONE,
                    up_to: true,
                    chosen: Box::new(Effect::Attach {
                        what: Selector::This,
                        to: Selector::SeparatedPile { chosen: true },
                    }),
                    other: Box::new(Effect::Noop),
                },
            ]),
        )],
        ..aura("Kudzu", cost(&[generic(1), g(), g()]), R::Land, EquipBonus::default())
    }
}

/// Ashnod's Cylix — {2}. {3}, {T}: Target player looks at the top three cards of their library, puts one of them
/// back on top of their library, then exiles the rest.
pub fn ashnods_cylix() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(3)]),
            target_player(
                R::Player,
                Effect::AsPlayer {
                    who: PlayerRef::Target(0),
                    body: Box::new(Effect::LookPickToHand(Box::new(LookPick {
                        count: n(3),
                        keep_on_top: true,
                        rest_to_exile: true,
                        ..Default::default()
                    }))),
                },
            ),
        )],
        ..card("Ashnod's Cylix", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Runed Crown — {3}. When this Equipment enters, you may search your library, hand, and/or graveyard for a Rune
/// card and put it onto the battlefield attached to this Equipment. If you search your library this way, shuffle. /
/// Equipped creature gets +1/+1. / Equip {2}
pub fn runed_crown() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        triggered_abilities: vec![etb(may(
            "Search for a Rune card?",
            Effect::SearchZones {
                who: PlayerRef::You,
                zones: vec![Zone::Library, Zone::Hand, Zone::Graveyard],
                library_optional: true,
                filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Rune),
                to: ZoneDest::BattlefieldAttached {
                    host: arc(Selector::This),
                },
            },
        ))],
        ..equipment(
            "Runed Crown",
            cost(&[generic(3)]),
            EquipBonus {
                power: 1,
                toughness: 1,
                ..Default::default()
            },
        )
    }
}

/// Foraging Wickermaw — {2} 1/3. When this creature enters, surveil 1. / {1}: Add one mana of any color. This
/// creature becomes that color until end of turn. Activate only once each turn.
pub fn foraging_wickermaw() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Surveil {
            who: PlayerRef::You,
            amount: Value::ONE,
        })],
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..act(
                cost(&[generic(1)]),
                seq(vec![
                    Effect::BecomeChosenColor {
                        what: Selector::This,
                        duration: Duration::EndOfTurn,
                    },
                    Effect::AddMana {
                        who: PlayerRef::You,
                        pool: ManaPayload::AnyColorOfSource,
                    },
                ]),
            )
        }],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Foraging Wickermaw",
            cost(&[generic(2)]),
            vec![CreatureType::Scarecrow],
            1,
            3,
        )
    }
}

/// Stench of Evil — {2}{B}{B}. Destroy all Plains. For each land destroyed this way, Stench of Evil deals 1 damage
/// to that land's controller unless they pay {2}.
pub fn stench_of_evil() -> CardDefinition {
    card("Stench of Evil", cost(&[generic(2), b(), b()]), CardType::Sorcery, {
        let owner = || PlayerRef::ControllerOf(arc(Selector::TriggerSource));
        seq(vec![
            destroy(each(R::HasLandType(LandType::Plains))),
            Effect::ForEach {
                selector: Selector::DestroyedThisResolution { filter: R::Any },
                body: Box::new(Effect::UnlessPlayerPays {
                    who: owner(),
                    cost: WardCost::Mana(cost(&[generic(2)])),
                    then: Box::new(dmg(player(owner()), n(1))),
                    if_paid: None,
                }),
            },
        ])
    })
}

/// Lich — {B}{B}{B}{B}. As this enchantment enters, you lose life equal to your life total. / You don't lose the
/// game for having 0 or less life. / If you would gain life, draw that many cards instead. / Whenever you're dealt
/// damage, sacrifice that many nontoken permanents. If you can't, you lose the game. / When this enchantment is put
/// into a graveyard from the battlefield, you lose the game.
pub fn lich() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::LoseLife {
            who: Selector::You,
            amount: Value::LifeOf(PlayerRef::You),
        }),
        static_abilities: vec![
            stat(
                "You don't lose the game for having 0 or less life.",
                StaticEffect::ControllerDoesntLoseForZeroLife,
            ),
            stat(
                "If you would gain life, draw that many cards instead.",
                StaticEffect::LifeGainBecomesDraw,
            ),
        ],
        triggered_abilities: vec![
            on(
                EventKind::PlayerDamaged,
                EventScope::YourControl,
                Effect::If {
                    cond: Predicate::ValueAtLeast(
                        how_many(yours(R::Permanent.and(R::NotToken))),
                        Value::TriggerEventAmount,
                    ),
                    then: Box::new(Effect::Sacrifice {
                        who: Selector::You,
                        count: Value::TriggerEventAmount,
                        filter: R::Permanent.and(R::NotToken),
                    }),
                    else_: Box::new(Effect::LoseGame { who: PlayerRef::You }),
                },
            ),
            on_self(EventKind::PermanentDied, Effect::LoseGame { who: PlayerRef::You }),
        ],
        ..card("Lich", cost(&[b(), b(), b(), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Memory Vampire — {4}{U}{B} 4/4. Flying / Whenever this creature deals combat damage to a player, any number of
/// target players each mill that many cards. Then you may collect evidence 9. When you do, you may cast target
/// nonland card from defending player's graveyard without paying its mana cost.
pub fn memory_vampire() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_self(
            EventKind::DealsCombatDamageToPlayer,
            seq(vec![
                up_to(
                    20,
                    R::Player,
                    Effect::Mill {
                        who: Selector::Target(0),
                        amount: Value::TriggerEventAmount,
                    },
                ),
                Effect::CollectEvidence {
                    amount: n(9),
                    then: Box::new(Effect::ReflexiveTrigger {
                        body: Box::new(Effect::CastWithoutPayingImmediate {
                            what: tgt(R::Nonland.and(R::InGraveyard).and(R::OwnedByDefendingPlayer)),
                            source_zone: Zone::Graveyard,
                            exile_after: false,
                            copy: false,
                            reduce_generic: 0,
                            pay_own_cost: false,
                        }),
                    }),
                },
            ]),
        )],
        ..creature(
            "Memory Vampire",
            cost(&[generic(4), u(), b()]),
            vec![CreatureType::Vampire, CreatureType::Detective],
            4,
            4,
        )
    }
}

/// Aquamorph Entity — {2}{U}{U} */*. As this creature enters or is turned face up, it becomes your choice of 5/1 or
/// 1/5. / Morph {2}{U}
pub fn aquamorph_entity() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Morph(cost(&[generic(2), u()]))],
        enters_as_choice: Some(vec![
            EntersChoiceMode {
                power: 5,
                toughness: 1,
                keywords: vec![], creature_types: vec![],
                ..Default::default()
            },
            EntersChoiceMode {
                power: 1,
                toughness: 5,
                keywords: vec![], creature_types: vec![],
                ..Default::default()
            },
        ]),
        as_turned_face_up: Some(Effect::PlayerChoosesOne {
            who: PlayerRef::You,
            options: [(5, 1), (1, 5)]
                .map(|(p, t)| {
                    VoteOption::new(
                        &format!("{p}/{t}"),
                        Effect::SetBasePT {
                            what: Selector::This,
                            power: n(p),
                            toughness: n(t),
                            duration: Duration::Permanent,
                        },
                    )
                })
                .to_vec(),
        }),
        ..creature(
            "Aquamorph Entity",
            cost(&[generic(2), u(), u()]),
            vec![CreatureType::Shapeshifter],
            0,
            0,
        )
    }
}

/// Harsh Justice — {2}{W}. Cast this spell only during the declare attackers step and only if you've been attacked
/// this step. / This turn, whenever an attacking creature deals combat damage to you, it deals that much damage to
/// its controller.
pub fn harsh_justice() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(when_attacked()),
        ..card(
            "Harsh Justice",
            cost(&[generic(2), w()]),
            CardType::Instant,
            Effect::TriggersThisTurn {
                triggered: vec![on(
                    EventKind::ControllerDealtCombatDamage,
                    EventScope::SelfSource,
                    Effect::DealDamageFrom {
                        source: Selector::TriggerSource,
                        to: player(PlayerRef::ControllerOf(arc(Selector::TriggerSource))),
                        amount: Value::TriggerEventAmount,
                    },
                )],
            },
        )
    }
}

/// Invasion of Pyrulea — {G}{U}.  / When this Siege enters, scry 3, then reveal the top card of your library. If
/// it's a land or double-faced card, draw a card. // Gargantuan Slabhorn — 4/4. Trample, ward {2} / Other
/// transformed permanents you control have trample and ward {2}.
pub fn invasion_of_pyrulea() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            Effect::Scry {
                who: PlayerRef::You,
                amount: n(3),
            },
            Effect::RevealTopThenIf {
                who: PlayerRef::You,
                filter: R::Land.or(R::HasBackFace),
                then: Box::new(draw(1)),
                else_: None,
            },
        ]))],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Trample, Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))],
            static_abilities: [Keyword::Trample, Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))]
                .map(|keyword| {
                    stat(
                        "Other transformed permanents you control have trample and ward {2}.",
                        StaticEffect::GrantKeyword {
                            applies_to: each(yours(R::Permanent.and(R::IsTransformed).and(R::OtherThanSource))),
                            keyword,
                        },
                    )
                })
                .to_vec(),
            color_indicator: vec![Color::Blue, Color::Green],
            ..creature("Gargantuan Slabhorn", cost(&[]), vec![CreatureType::Beast], 4, 4)
        })),
        defense: 4,
        subtypes: Subtypes {
            battle_subtypes: vec![crate::card::BattleSubtype::Siege],
            ..Default::default()
        },
        ..card("Invasion of Pyrulea", cost(&[g(), u()]), CardType::Battle, Effect::Noop)
    }
}

/// Mutagen Connoisseur — {1}{G}{U} 0/5. Flying, vigilance / This creature gets +1/+0 for each transformed permanent
/// you control.
pub fn mutagen_connoisseur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        static_abilities: vec![stat(
            "This creature gets +1/+0 for each transformed permanent you control.",
            StaticEffect::PumpSelfByControlledPermanents {
                filter: R::IsTransformed,
                per_power: 1,
                per_toughness: 0,
            },
        )],
        ..creature(
            "Mutagen Connoisseur",
            cost(&[generic(1), g(), u()]),
            vec![CreatureType::Vedalken, CreatureType::Mutant],
            0,
            5,
        )
    }
}

/// Oculus Whelp — {3}{U} 3/2. Flying / As long as you control a transformed permanent, this creature has "When this
/// creature dies, draw a card."
pub fn oculus_whelp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![filtered(on_dies(draw(1)), Predicate::ControlledAsItLeft { filter: R::IsTransformed })],
        ..creature(
            "Oculus Whelp",
            cost(&[generic(3), u()]),
            vec![CreatureType::Phyrexian, CreatureType::Dragon],
            3,
            2,
        )
    }
}

/// Threefold Signal — {3}. When this artifact enters, scry 3. / Each spell you cast that's exactly three colors has
/// replicate {3}.
pub fn threefold_signal() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Scry {
            who: PlayerRef::You,
            amount: n(3),
        })],
        static_abilities: vec![stat(
            "Each spell you cast that's exactly three colors has replicate {3}.",
            StaticEffect::YourSpellsHaveReplicateFor {
                filter: R::ColorCount(3),
                cost: cost(&[generic(3)]),
            },
        )],
        ..card(
            "Threefold Signal",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Blazing Hope — {W}. Exile target creature with power greater than or equal to your life total.
pub fn blazing_hope() -> CardDefinition {
    card(
        "Blazing Hope",
        cost(&[w()]),
        CardType::Instant,
        Effect::Exile {
            what: tgt(R::Creature.and(R::PowerAtLeastYourLife)),
        },
    )
}

/// Favor of the Mighty — {1}{W}. Each creature with the greatest mana value has protection from each color.
pub fn favor_of_the_mighty() -> CardDefinition {
    CardDefinition {
        static_abilities: Color::ALL
            .map(|c| {
                stat(
                    "Each creature with the greatest mana value has protection from each color.",
                    StaticEffect::GrantKeyword {
                        applies_to: each(R::Creature.and(R::HasGreatestManaValueAmong(arc(R::Creature)))),
                        keyword: Keyword::Protection(c),
                    },
                )
            })
            .to_vec(),
        ..CardDefinition {
            card_types: vec![CardType::Kindred, CardType::Enchantment],
            subtypes: Subtypes {
                creature_types: vec![CreatureType::Giant],
                ..Default::default()
            },
            ..card(
                "Favor of the Mighty",
                cost(&[generic(1), w()]),
                CardType::Enchantment,
                Effect::Noop,
            )
        }
    }
}

/// Venerated Teacher — {2}{U} 2/2. When this creature enters, put two level counters on each creature you control
/// with level up.
pub fn venerated_teacher() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(put(
            each(yours(R::Creature.and(R::HasLevelUp))),
            CounterType::Level,
            2,
        ))],
        ..creature(
            "Venerated Teacher",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Stone Giant — {2}{R}{R} 3/4. {T}: Target creature you control with toughness less than this creature's power
/// gains flying until end of turn. Destroy that creature at the beginning of the next end step.
pub fn stone_giant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            seq(vec![
                grant_eot(
                    tgt(yours(R::Creature.and(R::ToughnessLessThanSourcePower))),
                    Keyword::Flying,
                ),
                Effect::DestroyAtNextEndStep {
                    what: Selector::Target(0),
                },
            ]),
        )],
        ..creature(
            "Stone Giant",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Giant],
            3,
            4,
        )
    }
}

/// Hiveheart Shaman — {3}{G} 3/5. Whenever this creature attacks, you may search your library for a basic land card
/// that doesn't share a land type with a land you control, put that card onto the battlefield, then shuffle. /
/// {5}{G}: Create a 1/1 green Insect creature token. Put X +1/+1 counters on it, where X is the number of basic
/// land types among lands you control. Activate only as a sorcery.
pub fn hiveheart_shaman() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(may(
            "Search for a basic land of a type you don't control?",
            Effect::Search {
                who: PlayerRef::You,
                filter: R::IsBasicLand.and(R::SharesLandTypeWithLandYouControl.negate()),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: false,
                },
            },
        ))],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(
                cost(&[generic(5), g()]),
                seq(vec![
                    mint(
                        n(1),
                        token("Insect", 1, 1, vec![Color::Green], vec![CreatureType::Insect]),
                    ),
                    Effect::AddCounter {
                        what: Selector::LastCreatedToken,
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::DomainCount(PlayerRef::You),
                    },
                ]),
            )
        }],
        ..creature(
            "Hiveheart Shaman",
            cost(&[generic(3), g()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            3,
            5,
        )
    }
}

/// Twinning Glass — {4}. {1}, {T}: You may cast a spell from your hand without paying its mana cost if it has the
/// same name as a spell that was cast this turn.
pub fn twinning_glass() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(1)]),
            Effect::CastFromHandWithoutPaying {
                filter: Some(R::SameNameAsSpellCastThisTurn),
            },
        )],
        ..card("Twinning Glass", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Runeforge Champion — {2}{W} 2/3. When this creature enters, you may search your library and/or graveyard for a
/// Rune card, reveal it, and put it into your hand. If you search your library this way, shuffle. / You may pay {1}
/// rather than pay the mana cost for Rune spells you cast.
pub fn runeforge_champion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may_rune())],
        static_abilities: vec![stat(
            "You may pay {1} rather than pay the mana cost for Rune spells you cast.",
            StaticEffect::AlternativeCostForFilter {
                filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Rune),
                cost: cost(&[generic(1)]),
            },
        )],
        ..creature(
            "Runeforge Champion",
            cost(&[generic(2), w()]),
            vec![CreatureType::Dwarf, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// Shield of the Realm — {2}. If a source would deal damage to equipped creature, prevent 2 of that damage. / Equip
/// {1}
pub fn shield_of_the_realm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        static_abilities: vec![stat(
            "If a source would deal damage to equipped creature, prevent 2 of that damage.",
            StaticEffect::PreventDamageToAttached {
                amount: Some(2),
                chosen_color: false,
            },
        )],
        ..equipment("Shield of the Realm", cost(&[generic(2)]), EquipBonus::default())
    }
}

/// Prismatic Ward — {1}{W}. Enchant creature / As this Aura enters, choose a color. / Prevent all damage that would
/// be dealt to enchanted creature by sources of the chosen color.
pub fn prismatic_ward() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::ChooseColorForSelf),
        static_abilities: vec![stat(
            "Prevent all damage that would be dealt to enchanted creature by sources of the chosen color.",
            StaticEffect::PreventDamageToAttached {
                amount: None,
                chosen_color: true,
            },
        )],
        ..aura(
            "Prismatic Ward",
            cost(&[generic(1), w()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Chromatic Armor — {1}{W}{U}. Enchant creature / As this Aura enters, choose a color. / This Aura enters with a
/// sleight counter on it. / Prevent all damage that would be dealt to enchanted creature by sources of the last
/// chosen color. / {X}: Put a sleight counter on this Aura and choose a color. X is the number of sleight counters
/// on this Aura.
pub fn chromatic_armor() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::ChooseColorForSelf),
        enters_with_counters: Some((CounterType::Sleight, n(1))),
        static_abilities: vec![stat(
            "Prevent all damage that would be dealt to enchanted creature by sources of the last chosen color.",
            StaticEffect::PreventDamageToAttached {
                amount: None,
                chosen_color: true,
            },
        )],
        activated_abilities: vec![ActivatedAbility {
            generic_cost_value: Some(counters_on(Selector::This, CounterType::Sleight)),
            ..act(
                cost(&[]),
                seq(vec![
                    put(Selector::This, CounterType::Sleight, 1),
                    Effect::ChooseColorForSelf,
                ]),
            )
        }],
        ..aura(
            "Chromatic Armor",
            cost(&[generic(1), w(), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Goblin Furrier — {1}{R} 2/2. Prevent all damage that this creature would deal to snow creatures.
pub fn goblin_furrier() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Prevent all damage that this creature would deal to snow creatures.",
            StaticEffect::PreventThisDamageToMatching {
                filter: R::Creature.and(R::IsSnow),
            },
        )],
        ..creature(
            "Goblin Furrier",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Rogue Skycaptain — {2}{R} 3/4. Flying / At the beginning of your upkeep, put a wage counter on this creature.
/// You may pay {2} for each wage counter on it. If you don't, remove all wage counters from this creature and an
/// opponent gains control of it.
pub fn rogue_skycaptain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![upkeep(seq(vec![
            put(Selector::This, CounterType::Wage, 1),
            Effect::UnlessPlayerPays {
                who: PlayerRef::You,
                cost: WardCost::GenericPerCounterOnSource(CounterType::Wage, 2),
                then: Box::new(seq(vec![
                    Effect::RemoveCounter {
                        what: Selector::This,
                        kind: CounterType::Wage,
                        amount: counters_on(Selector::This, CounterType::Wage),
                    },
                    Effect::ChooseOpponentThen {
                        then: Box::new(Effect::GainControl {
                            what: Selector::This,
                            to: Some(PlayerRef::ChosenPlayerOfSource),
                            duration: Duration::Permanent,
                        }),
                    },
                ])),
                if_paid: None,
            },
        ]))],
        ..creature(
            "Rogue Skycaptain",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Rogue, CreatureType::Mercenary],
            3,
            4,
        )
    }
}

/// Explosive Revelation — {3}{R}{R}. Choose any target. Reveal cards from the top of your library until you reveal
/// a nonland card. Explosive Revelation deals damage equal to that card's mana value to that permanent or player.
/// Put the nonland card into your hand and the rest on the bottom of your library in any order.
pub fn explosive_revelation() -> CardDefinition {
    card(
        "Explosive Revelation",
        cost(&[generic(3), r(), r()]),
        CardType::Sorcery,
        Effect::RevealUntilNonlandDamageToHand { to: target_any() },
    )
}

/// Harmonious Emergence — {3}{G}. Enchant land you control / Enchanted land is a 4/5 green Spirit creature with
/// vigilance and haste. It's still a land. / If enchanted land would be destroyed, instead sacrifice this Aura and
/// that land gains indestructible until end of turn.
pub fn harmonious_emergence() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![saves_its_land()],
        ..aura(
            "Harmonious Emergence",
            cost(&[generic(3), g()]),
            yours(R::Land),
            EquipBonus {
                set_base_pt: Some((4, 5)),
                set_colors: Some(vec![Color::Green]),
                add_card_types: vec![CardType::Creature],
                set_creature_types: Some(vec![CreatureType::Spirit]),
                keywords: vec![Keyword::Vigilance, Keyword::Haste],
                ..Default::default()
            },
        )
    }
}

/// Crackling Emergence — {1}{R}. Enchant land you control / Enchanted land is a 3/3 red Spirit creature with haste.
/// It's still a land. / If enchanted land would be destroyed, instead sacrifice this Aura and that land gains
/// indestructible until end of turn.
pub fn crackling_emergence() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![saves_its_land()],
        ..aura(
            "Crackling Emergence",
            cost(&[generic(1), r()]),
            yours(R::Land),
            EquipBonus {
                set_base_pt: Some((3, 3)),
                set_colors: Some(vec![Color::Red]),
                add_card_types: vec![CardType::Creature],
                set_creature_types: Some(vec![CreatureType::Spirit]),
                keywords: vec![Keyword::Haste],
                ..Default::default()
            },
        )
    }
}

/// Krovikan Vampire — {3}{B}{B} 3/3. At the beginning of each end step, if a creature dealt damage by this creature
/// this turn died, put that card onto the battlefield under your control. Sacrifice it when you lose control of
/// this creature.
pub fn krovikan_vampire() -> CardDefinition {
    let bitten = || Selector::EachMatching {
        zone: ZoneRef::Graveyard(PlayerRef::EachPlayer),
        filter: R::DamagedBySourceThisTurn.and(R::PutIntoGraveyardFromBattlefieldThisTurn),
    };
    let mut rise = on(
        EventKind::StepBegins(TurnStep::End),
        EventScope::AnyPlayer,
        Effect::ForEach { selector: bitten(), body: Box::new(borrow(Selector::TriggerSource)) },
    );
    rise.event = rise.event.with_filter(Predicate::SelectorExists(bitten()));
    CardDefinition {
        triggered_abilities: vec![rise],
        ..creature(
            "Krovikan Vampire",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Vampire],
            3,
            3,
        )
    }
}

/// Seraph — {6}{W} 4/4. Flying / Whenever a creature dealt damage by this creature this turn dies, put that card
/// onto the battlefield under your control at the beginning of the next end step. Sacrifice the creature when you
/// lose control of this creature.
pub fn seraph() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![filtered(
            on(
                EventKind::CreatureDied,
                EventScope::AnyPlayer,
                Effect::DelayUntilWithCapture {
                    kind: DelayedTriggerKind::NextEndStep,
                    capture: Selector::TriggerSource,
                    body: Box::new(borrow(Selector::Target(0))),
                },
            ),
            subject(R::DamagedBySourceThisTurn),
        )],
        ..creature("Seraph", cost(&[generic(6), w()]), vec![CreatureType::Angel], 4, 4)
    }
}

/// Revoke Privileges — {2}{W}. Enchant creature / Enchanted creature can't attack, block, or crew Vehicles.
pub fn revoke_privileges() -> CardDefinition {
    aura(
        "Revoke Privileges",
        cost(&[generic(2), w()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantCrew],
            ..Default::default()
        },
    )
}

/// Dwarven Catapult — {X}{R}. Dwarven Catapult deals X damage divided evenly, rounded down, among all creatures
/// target opponent controls.
pub fn dwarven_catapult() -> CardDefinition {
    card(
        "Dwarven Catapult",
        cost(&[x(), r()]),
        CardType::Instant,
        on_target_opponent({
            let theirs = || Selector::ControlledBy {
                who: PlayerRef::Target(0),
                filter: R::Creature,
            };
            dmg(
                theirs(),
                Value::DivDownBy(arc(Value::XFromCost), arc(Value::CountOf(arc(theirs())))),
            )
        }),
    )
}

/// Behemoth's Herald — {G} 1/1. {2}{G}, {T}, Sacrifice a red creature, a green creature, and a white creature:
/// Search your library for a card named Godsire, put it onto the battlefield, then shuffle.
pub fn behemoths_herald() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![herald(
            cost(&[generic(2), g()]),
            [Color::Red, Color::Green, Color::White],
            "Godsire",
        )],
        ..creature(
            "Behemoth's Herald",
            cost(&[g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Angel's Herald — {W} 1/1. {2}{W}, {T}, Sacrifice a green creature, a white creature, and a blue creature: Search
/// your library for a card named Empyrial Archangel, put it onto the battlefield, then shuffle.
pub fn angels_herald() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![herald(
            cost(&[generic(2), w()]),
            [Color::Green, Color::White, Color::Blue],
            "Empyrial Archangel",
        )],
        ..creature(
            "Angel's Herald",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Dragon's Herald — {R} 1/1. {2}{R}, {T}, Sacrifice a black creature, a red creature, and a green creature: Search
/// your library for a card named Hellkite Overlord, put it onto the battlefield, then shuffle.
pub fn dragons_herald() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![herald(
            cost(&[generic(2), r()]),
            [Color::Black, Color::Red, Color::Green],
            "Hellkite Overlord",
        )],
        ..creature(
            "Dragon's Herald",
            cost(&[r()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Demon's Herald — {B} 1/1. {2}{B}, {T}, Sacrifice a blue creature, a black creature, and a red creature: Search
/// your library for a card named Prince of Thralls, put it onto the battlefield, then shuffle.
pub fn demons_herald() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![herald(
            cost(&[generic(2), b()]),
            [Color::Blue, Color::Black, Color::Red],
            "Prince of Thralls",
        )],
        ..creature(
            "Demon's Herald",
            cost(&[b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Sphinx's Herald — {U} 1/1. {2}{U}, {T}, Sacrifice a white creature, a blue creature, and a black creature:
/// Search your library for a card named Sphinx Sovereign, put it onto the battlefield, then shuffle.
pub fn sphinxs_herald() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![herald(
            cost(&[generic(2), u()]),
            [Color::White, Color::Blue, Color::Black],
            "Sphinx Sovereign",
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Sphinx's Herald",
            cost(&[u()]),
            vec![CreatureType::Vedalken, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Personal Incarnation — {3}{W}{W}{W} 6/6. {0}: The next 1 damage that would be dealt to this creature this turn
/// is dealt to its owner instead. Only this creature's owner may activate this ability. / When this creature dies,
/// its owner loses half their life, rounded up.
pub fn personal_incarnation() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::SamePlayer(PlayerRef::You, PlayerRef::OwnerOf(arc(Selector::This))),
            ActivatedAbility {
                any_player: true,
                ..act(
                    cost(&[]),
                    Effect::RedirectNextDamage {
                        target: Selector::This,
                        to: player(PlayerRef::OwnerOf(arc(Selector::This))),
                        amount: Value::ONE,
                    },
                )
            },
        )],
        triggered_abilities: vec![on_dies(Effect::LoseHalfLife {
            who: player(PlayerRef::OwnerOf(arc(Selector::This))),
            rounded_up: true,
        })],
        ..creature(
            "Personal Incarnation",
            cost(&[generic(3), w(), w(), w()]),
            vec![CreatureType::Avatar, CreatureType::Incarnation],
            6,
            6,
        )
    }
}

/// Sheltered Valley — If this land would enter, instead sacrifice each other permanent named Sheltered Valley you
/// control, then put this land onto the battlefield. / At the beginning of your upkeep, if you control three or
/// fewer lands, you gain 1 life. / {T}: Add {C}.
pub fn sheltered_valley() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::SacrificeAllMatching {
            who: Selector::You,
            filter: named("Sheltered Valley").and(R::OtherThanSource),
        }),
        triggered_abilities: vec![{
            let few = || not(control_n(R::Land, 4));
            intervening_if(filtered(upkeep(when(few(), gain(1))), few()))
        }],
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colorless(n(1)),
            },
        )],
        ..card("Sheltered Valley", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Reclamation — {2}{G}{W}. Black creatures can't attack unless their controller sacrifices a land of their choice
/// for each black creature they control that's attacking.
pub fn reclamation() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Black creatures can't attack unless their controller sacrifices a land for each black creature they control that's attacking.",
            StaticEffect::GrantKeyword {
                applies_to: each(R::Creature.and(color(Color::Black))),
                keyword: Keyword::AttackCostSacrifice(arc(R::Land), 1),
            },
        )],
        ..card(
            "Reclamation",
            cost(&[generic(2), g(), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Thelon's Curse — {G}{G}. Blue creatures don't untap during their controllers' untap steps. / At the beginning of
/// each player's upkeep, that player may choose any number of tapped blue creatures they control and pay {U} for
/// each creature chosen this way. If the player does, untap those creatures.
pub fn thelons_curse() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Blue creatures don't untap during their controllers' untap steps.",
            StaticEffect::PreventUntap {
                applies_to: each(R::Creature.and(color(Color::Blue))),
            },
        )],
        triggered_abilities: vec![on(
            EventKind::StepBegins(TurnStep::Upkeep),
            EventScope::AnyPlayer,
            Effect::MayPayRepeatedly {
                who: PlayerRef::ActivePlayer,
                description: "Pay {U} to untap a tapped blue creature?".into(),
                mana_cost: cost(&[u()]),
                body: Box::new(Effect::Untap {
                    what: each(yours(R::Creature.and(color(Color::Blue)).and(R::Tapped))),
                    up_to: Some(Value::ONE),
                }),
            },
        )],
        ..card("Thelon's Curse", cost(&[g(), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Heroism — {2}{W}. Sacrifice a white creature: For each attacking red creature, prevent all combat damage that
/// would be dealt by that creature this turn unless its controller pays {2}{R}.
pub fn heroism() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Creature.and(color(Color::White)), 1)),
            ..act(
                cost(&[]),
                Effect::ForEach {
                    selector: each(R::Creature.and(color(Color::Red)).and(R::IsAttacking)),
                    body: Box::new(Effect::UnlessPlayerPays {
                        who: PlayerRef::ControllerOf(arc(Selector::TriggerSource)),
                        cost: WardCost::Mana(cost(&[generic(2), r()])),
                        then: Box::new(Effect::PreventCombatDamageByTargetThisTurn {
                            target: Selector::TriggerSource,
                        }),
                        if_paid: None,
                    }),
                },
            )
        }],
        ..card("Heroism", cost(&[generic(2), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Tidal Flats — {U}. {U}{U}: For each attacking creature without flying, its controller may pay {1}. If that
/// player doesn't, creatures you control blocking that creature gain first strike until end of turn.
pub fn tidal_flats() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[u(), u()]),
            Effect::ForEach {
                selector: each(
                    R::Creature
                        .and(R::IsAttacking)
                        .and(R::HasKeyword(Keyword::Flying).negate()),
                ),
                body: Box::new(Effect::UnlessPlayerPays {
                    who: PlayerRef::ControllerOf(arc(Selector::TriggerSource)),
                    cost: WardCost::Mana(cost(&[generic(1)])),
                    then: Box::new(grant_eot(
                        Selector::MatchingAmong {
                            inner: arc(Selector::CreaturesInCombatWith(arc(Selector::TriggerSource))),
                            filter: R::ControlledByYou,
                        },
                        Keyword::FirstStrike,
                    )),
                    if_paid: None,
                }),
            },
        )],
        ..card("Tidal Flats", cost(&[u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Dreams of the Dead — {3}{U}. {1}{U}: Return target white or black creature card from your graveyard to the
/// battlefield. That creature gains "Cumulative upkeep {2}." If the creature would leave the battlefield, exile it
/// instead of putting it anywhere else.
pub fn dreams_of_the_dead() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), u()]),
            seq(vec![
                Effect::Move {
                    what: tgt(R::Creature
                        .and(color(Color::White).or(color(Color::Black)))
                        .and(R::InYourGraveyard)),
                    to: ZoneDest::Battlefield {
                        controller: PlayerRef::You,
                        tapped: false,
                    },
                },
                Effect::GrantKeyword {
                    what: Selector::LastMoved,
                    keyword: Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(2)]))),
                    duration: Duration::Permanent,
                },
                Effect::ExileIfLeavesBattlefield {
                    what: Selector::LastMoved,
                },
            ]),
        )],
        ..card(
            "Dreams of the Dead",
            cost(&[generic(3), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Cycle of Life — {1}{G}{G}. Return this enchantment to its owner's hand: Target creature you cast this turn has
/// base power and toughness 0/1 until your next upkeep. At the beginning of your next upkeep, put a +1/+1 counter
/// on that creature.
pub fn cycle_of_life() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            return_self_cost: true,
            ..act(
                cost(&[]),
                seq(vec![
                    Effect::SetBasePT {
                        what: tgt(yours(R::Creature.and(R::EnteredByCast).and(R::EnteredThisTurn))),
                        power: n(0),
                        toughness: n(1),
                        duration: Duration::UntilYourNextUpkeep,
                    },
                    Effect::DelayUntil {
                        kind: DelayedTriggerKind::YourNextUpkeep,
                        body: Box::new(grow(Selector::Target(0), 1)),
                    },
                ]),
            )
        }],
        ..card(
            "Cycle of Life",
            cost(&[generic(1), g(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Bison Whistle — {1}{G}. {1}, {T}: Look at the top card of your library. If it's a Bison card, you may put it
/// onto the battlefield. If it's a creature card, you may reveal it and put it into your hand. Otherwise, you may
/// put it into your graveyard.
pub fn bison_whistle() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[generic(1)]), {
            let top = || Selector::TopOfLibrary {
                who: PlayerRef::You,
                count: Value::ONE,
            };
            let is = |filter: R| Predicate::EntityMatches { what: top(), filter };
            let send = |to: ZoneDest| Effect::Move { what: top(), to };
            let take = || {
                may(
                    "Reveal the creature card and put it into your hand?",
                    send(ZoneDest::Hand(PlayerRef::You)),
                )
            };
            seq(vec![
                Effect::LookAtTop {
                    who: PlayerRef::You,
                    amount: Value::ONE,
                },
                Effect::If {
                    cond: is(kind(CreatureType::Bison)),
                    then: Box::new(Effect::MayDoElse {
                        description: "Put the Bison onto the battlefield?".into(),
                        body: Box::new(send(ZoneDest::Battlefield {
                            controller: PlayerRef::You,
                            tapped: false,
                        })),
                        else_: Box::new(when(is(R::Creature), take())),
                    }),
                    else_: Box::new(Effect::If {
                        cond: is(R::Creature),
                        then: Box::new(take()),
                        else_: Box::new(may("Put the card into your graveyard?", send(ZoneDest::Graveyard))),
                    }),
                },
            ])
        })],
        ..card(
            "Bison Whistle",
            cost(&[generic(1), g()]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Jester's Mask — {5}. This artifact enters tapped. / {1}, {T}, Sacrifice this artifact: Target opponent puts the
/// cards from their hand on top of their library. Search that player's library for that many cards. That player
/// puts those cards into their hand, then shuffles.
pub fn jesters_mask() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..sac_act(
                cost(&[generic(1)]),
                on_target_opponent(Effect::HeadGames {
                    who: PlayerRef::Target(0),
                }),
            )
        }],
        ..card("Jester's Mask", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}

/// Erebos's Titan — {1}{B}{B}{B} 5/5. As long as your opponents control no creatures, this creature has
/// indestructible. / Whenever a creature card leaves an opponent's graveyard, you may discard a card. If you do,
/// return this card from your graveyard to your hand.
pub fn ereboss_titan() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "As long as your opponents control no creatures, this creature has indestructible.",
            StaticEffect::SelfHasKeywordIf {
                keyword: Keyword::Indestructible,
                condition: not(Predicate::SelectorExists(each(theirs(R::Creature)))),
            },
        )],
        triggered_abilities: vec![filtered(
            on(
                EventKind::CardLeftGraveyard,
                EventScope::FromYourGraveyardAnyPlayer,
                Effect::MayDiscard {
                    description: "Discard a card to return Erebos's Titan to your hand?".into(),
                    count: Value::ONE,
                    then: Box::new(to_hand(Selector::This)),
                    else_: None,
                },
            ),
            subject(R::Creature.and(R::OwnedByYou.negate())),
        )],
        ..creature(
            "Erebos's Titan",
            cost(&[generic(1), b(), b(), b()]),
            vec![CreatureType::Giant],
            5,
            5,
        )
    }
}

/// Gargantuan Gorilla — {4}{G}{G}{G} 7/7. At the beginning of your upkeep, you may sacrifice a Forest. If you
/// sacrifice a snow Forest this way, this creature gains trample until end of turn. If you don't sacrifice a
/// Forest, sacrifice this creature and it deals 7 damage to you. / {T}: This creature deals damage equal to its
/// power to another target creature. That creature deals damage equal to its power to this creature.
pub fn gargantuan_gorilla() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(Effect::MaySacrifice {
            description: "Sacrifice a Forest? If you don't, sacrifice Gargantuan Gorilla and it deals 7 damage to you."
                .into(),
            filter: R::HasLandType(LandType::Forest),
            count: Value::ONE,
            then: Box::new(when(
                Predicate::SelectorExists(Selector::SacrificedThisResolution { filter: R::IsSnow }),
                grant_eot(Selector::This, Keyword::Trample),
            )),
            else_: Some(Box::new(seq(vec![Effect::SacrificeSource, dmg(Selector::You, n(7))]))),
        })],
        activated_abilities: vec![tap_act(
            cost(&[]),
            seq(vec![
                Effect::DealDamageEqualToPower {
                    source: Selector::This,
                    target: tgt(R::Creature.and(R::OtherThanSource)),
                },
                Effect::DealDamageEqualToPower {
                    source: Selector::Target(0),
                    target: Selector::This,
                },
            ]),
        )],
        ..creature(
            "Gargantuan Gorilla",
            cost(&[generic(4), g(), g(), g()]),
            vec![CreatureType::Ape],
            7,
            7,
        )
    }
}

/// Goblin Researcher — {3}{R} 3/3. When this creature enters, exile the top card of your library. During any turn
/// you attacked with this creature, you may play that card.
pub fn goblin_researcher() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ExileTopAndGrantMayPlay {
            who: PlayerRef::You,
            count: Value::ONE,
            duration: MayPlayDuration::TurnsSourceAttacks {
                holder: 0,
                source: crate::card::CardId(0),
            },
            pay_any_color: false,
            max_mana_value: None,
            pay_own_cost: true,
            uncast_penalty: None,
        })],
        ..creature(
            "Goblin Researcher",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin, CreatureType::Wizard],
            3,
            3,
        )
    }
}

/// Power Leak — {1}{U}. Enchant enchantment / At the beginning of the upkeep of enchanted enchantment's controller,
/// that player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where
/// X is the amount of mana that player paid this way.
pub fn power_leak() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_upkeep(leak())],
        ..aura(
            "Power Leak",
            cost(&[generic(1), u()]),
            R::Enchantment,
            EquipBonus::default(),
        )
    }
}

/// Errant Minion — {2}{U}. Enchant creature / At the beginning of the upkeep of enchanted creature's controller,
/// that player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where
/// X is the amount of mana that player paid this way.
pub fn errant_minion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_upkeep(leak())],
        ..aura(
            "Errant Minion",
            cost(&[generic(2), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Swooping Pteranodon — {3}{R}{W} 3/3. Flying, haste / Whenever this creature or another Dinosaur you control with
/// flying enters, gain control of target creature an opponent controls until end of turn. Untap that creature. It
/// gains flying and haste until end of turn. At the beginning of the next end step, target land deals 3 damage to
/// that creature.
pub fn swooping_pteranodon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                seq(vec![
                    Effect::GainControl {
                        what: tgt(theirs(R::Creature)),
                        to: None,
                        duration: Duration::EndOfTurn,
                    },
                    untap(Selector::Target(0)),
                    Effect::GrantKeywords {
                        what: Selector::Target(0),
                        keywords: vec![Keyword::Flying, Keyword::Haste],
                        duration: Duration::EndOfTurn,
                    },
                    // The land is a target of the delayed trigger, not of this one.
                    Effect::DelayUntil {
                        kind: DelayedTriggerKind::NextEndStep,
                        body: Box::new(Effect::ForEach {
                            selector: Selector::Target(0),
                            body: Box::new(Effect::Reflexive {
                                body: Box::new(Effect::DealDamageFrom {
                                    source: tgt(R::Land),
                                    to: Selector::TriggerSource,
                                    amount: n(3),
                                }),
                            }),
                        }),
                    },
                ]),
            ),
            subject(
                kind(CreatureType::Dinosaur)
                    .and(R::HasKeyword(Keyword::Flying))
                    .or(R::IsSource),
            ),
        )],
        ..creature(
            "Swooping Pteranodon",
            cost(&[generic(3), r(), w()]),
            vec![CreatureType::Dinosaur],
            3,
            3,
        )
    }
}

/// Discover the Impossible — {2}{U}. Look at the top five cards of your library. Exile one of them face down and
/// put the rest on the bottom of your library in a random order. You may cast the exiled card without paying its
/// mana cost if it's an instant spell with mana value 2 or less. If you don't, put that card into your hand.
pub fn discover_the_impossible() -> CardDefinition {
    card(
        "Discover the Impossible",
        cost(&[generic(2), u()]),
        CardType::Instant,
        {
            let picked = || Selector::SeparatedPile { chosen: true };
            let castable = R::HasCardType(CardType::Instant).and(R::ManaValueAtMost(2));
            Effect::ChooseOneAmong {
                what: Selector::TopOfLibrary {
                    who: PlayerRef::You,
                    count: n(5),
                },
                chooser: PlayerRef::You,
                chosen: Box::new(seq(vec![
                    Effect::Move {
                        what: picked(),
                        to: ZoneDest::Exile,
                    },
                    when(
                        Predicate::EntityMatches {
                            what: picked(),
                            filter: castable,
                        },
                        Effect::CastWithoutPayingImmediate {
                            what: picked(),
                            source_zone: Zone::Exile,
                            exile_after: false,
                            copy: false,
                            reduce_generic: 0,
                            pay_own_cost: false,
                        },
                    ),
                    Effect::Move {
                        what: Selector::MatchingAmong {
                            inner: arc(picked()),
                            filter: R::InExile,
                        },
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                ])),
                other: Box::new(Effect::BottomInRandomOrder {
                    what: Selector::SeparatedPile { chosen: false },
                }),
            }
        },
    )
}

/// Dubious Challenge — {3}{G}. Look at the top ten cards of your library, exile up to two creature cards from among
/// them, then shuffle. Target opponent may choose one of the exiled cards and put it onto the battlefield under
/// their control. Put the rest onto the battlefield under your control.
pub fn dubious_challenge() -> CardDefinition {
    card(
        "Dubious Challenge",
        cost(&[generic(3), g()]),
        CardType::Sorcery,
        on_target_opponent({
            let pile = |chosen: bool| Selector::SeparatedPile { chosen };
            let deploy = |chosen: bool, who: PlayerRef| {
                Box::new(Effect::Move {
                    what: pile(chosen),
                    to: ZoneDest::Battlefield {
                        controller: who,
                        tapped: false,
                    },
                })
            };
            seq(vec![
                Effect::ChooseSomeAmong {
                    what: Selector::MatchingAmong {
                        inner: arc(Selector::TopOfLibrary {
                            who: PlayerRef::You,
                            count: n(10),
                        }),
                        filter: R::Creature,
                    },
                    chooser: PlayerRef::You,
                    count: n(2),
                    up_to: true,
                    chosen: Box::new(Effect::Move {
                        what: pile(true),
                        to: ZoneDest::Exile,
                    }),
                    other: Box::new(Effect::Noop),
                },
                Effect::ShuffleLibrary { who: PlayerRef::You },
                Effect::ChooseSomeAmong {
                    what: Selector::ExiledThisResolution { filter: R::Any },
                    chooser: PlayerRef::Target(0),
                    count: Value::ONE,
                    up_to: true,
                    chosen: deploy(true, PlayerRef::Target(0)),
                    other: deploy(false, PlayerRef::You),
                },
            ])
        }),
    )
}

/// Clarion Ultimatum — {G}{G}{W}{W}{W}{U}{U}. Choose five permanents you control. For each of those permanents, you
/// may search your library for a card with the same name as that permanent. Put those cards onto the battlefield
/// tapped, then shuffle.
pub fn clarion_ultimatum() -> CardDefinition {
    card(
        "Clarion Ultimatum",
        cost(&[g(), g(), w(), w(), w(), u(), u()]),
        CardType::Sorcery,
        Effect::ChooseSomeAmong {
            what: each(yours(R::Permanent)),
            chooser: PlayerRef::You,
            count: n(5),
            up_to: false,
            chosen: Box::new(Effect::OneSearch {
                body: Box::new(Effect::ForEach {
                    selector: Selector::SeparatedPile { chosen: true },
                    body: Box::new(Effect::SearchSameNameAs {
                        who: PlayerRef::You,
                        subject: Selector::TriggerSource,
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::You,
                            tapped: true,
                        },
                        count: Some(Value::ONE),
                    }),
                }), may: false }),
            other: Box::new(Effect::Noop),
        },
    )
}

/// Infernal Denizen — {7}{B} 5/7. At the beginning of your upkeep, sacrifice two Swamps. If you can't, tap this
/// creature, and an opponent may gain control of a creature you control of their choice for as long as this
/// creature remains on the battlefield. / {T}: Gain control of target creature for as long as this creature remains
/// on the battlefield.
pub fn infernal_denizen() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![{
            let swamp = || R::HasLandType(LandType::Swamp);
            upkeep(Effect::If {
                cond: control_n(swamp(), 2),
                then: Box::new(Effect::Sacrifice {
                    who: Selector::You,
                    count: n(2),
                    filter: swamp(),
                }),
                else_: Box::new(seq(vec![
                    Effect::Tap { what: Selector::This },
                    Effect::ChooseOpponentThen {
                        then: Box::new(Effect::ChooseSomeAmong {
                            what: each(yours(R::Creature)),
                            chooser: PlayerRef::ChosenPlayerOfSource,
                            count: Value::ONE,
                            up_to: true,
                            chosen: Box::new(Effect::AsPlayer {
                                who: PlayerRef::ChosenPlayerOfSource,
                                body: Box::new(Effect::GainControlWhileSourceRemains {
                                    what: Selector::SeparatedPile { chosen: true },
                                }),
                            }),
                            other: Box::new(Effect::Noop),
                        }),
                    },
                ])),
            })
        }],
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::GainControlWhileSourceRemains { what: tgt(R::Creature) },
        )],
        ..creature(
            "Infernal Denizen",
            cost(&[generic(7), b()]),
            vec![CreatureType::Demon],
            5,
            7,
        )
    }
}

/// Goblin Flotilla — {2}{R} 2/2. Islandwalk / At the beginning of each combat, unless you pay {R}, whenever this
/// creature blocks or becomes blocked by a creature this combat, that creature gains first strike until end of
/// turn.
pub fn goblin_flotilla() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Island)],
        triggered_abilities: vec![on(
            EventKind::StepBegins(TurnStep::BeginCombat),
            EventScope::AnyPlayer,
            Effect::MayPay {
                description: "Pay {R} for Goblin Flotilla?".into(),
                mana_cost: cost(&[r()]),
                body: Box::new(Effect::Noop),
                else_: Some(Box::new(seq(vec![
                    Effect::GrantTriggeredAbility {
                        what: Selector::This,
                        trigger: Box::new(blocks(grant_eot(Selector::BlockedAttacker, Keyword::FirstStrike))),
                        duration: Duration::EndOfTurn,
                    },
                    Effect::GrantTriggeredAbility {
                        what: Selector::This,
                        trigger: Box::new(on_self(
                            EventKind::BecomesBlocked,
                            grant_eot(Selector::BlockingCreatures, Keyword::FirstStrike),
                        )),
                        duration: Duration::EndOfTurn,
                    },
                ]))),
            },
        )],
        ..creature(
            "Goblin Flotilla",
            cost(&[generic(2), r()]),
            vec![CreatureType::Goblin],
            2,
            2,
        )
    }
}

/// Sworn Defender — {2}{W}{W} 1/3. {1}: This creature's power becomes the toughness of target creature blocking or
/// being blocked by this creature minus 1 until end of turn, and its toughness becomes 1 plus the power of that
/// creature until end of turn.
pub fn sworn_defender() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1)]),
            Effect::SetBasePT {
                what: Selector::This,
                power: Value::Diff(
                    arc(Value::ToughnessOf(arc(tgt(R::Creature.and(R::InCombatWithSource))))),
                    arc(n(1)),
                ),
                toughness: Value::Sum(vec![n(1), Value::PowerOf(arc(Selector::Target(0)))]),
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature(
            "Sworn Defender",
            cost(&[generic(2), w(), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            1,
            3,
        )
    }
}

/// Keeper of the Lens — {1} 1/2. You may look at face-down creatures you don't control any time.
pub fn keeper_of_the_lens() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        static_abilities: vec![stat(
            "You may look at face-down creatures you don't control any time.",
            StaticEffect::MayLookAtTheirFaceDownCreatures,
        )],
        ..creature("Keeper of the Lens", cost(&[generic(1)]), vec![CreatureType::Golem], 1, 2)
    }
}

/// Flowering Lumberknot — {3}{G} 5/5. This creature can't attack or block unless it's paired with a creature with
/// soulbond.
pub fn flowering_lumberknot() -> CardDefinition {
    let unpaired = || {
        Predicate::Not(Box::new(Predicate::EntityMatches {
            what: Selector::SoulbondPartner,
            filter: R::HasKeyword(Keyword::Soulbond),
        }))
    };
    let text = "This creature can't attack or block unless it's paired with a creature with soulbond.";
    CardDefinition {
        static_abilities: [Keyword::CantAttack, Keyword::CantBlock]
            .map(|keyword| stat(text, StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition: unpaired() }))
            .to_vec(),
        ..creature("Flowering Lumberknot", cost(&[generic(3), g()]), vec![CreatureType::Treefolk], 5, 5)
    }
}

/// Joint Assault — {G}. Target creature gets +2/+2 until end of turn. If it's paired with a creature, that creature
/// also gets +2/+2 until end of turn.
pub fn joint_assault() -> CardDefinition {
    card(
        "Joint Assault",
        cost(&[g()]),
        CardType::Instant,
        seq(vec![
            pump(tgt(R::Creature), 2, 2),
            pump(Selector::SoulbondPartnerOf(arc(Selector::Target(0))), 2, 2),
        ]),
    )
}

/// Touch of Vitae — {2}{G}. Until end of turn, target creature gains haste and "{0}: Untap this creature. Activate
/// only once." / Draw a card at the beginning of the next turn's upkeep.
pub fn touch_of_vitae() -> CardDefinition {
    card(
        "Touch of Vitae",
        cost(&[generic(2), g()]),
        CardType::Instant,
        seq(vec![
            grant_eot(tgt(R::Creature), Keyword::Haste),
            Effect::GainActivatedAbility {
                what: Selector::Target(0),
                ability: Box::new(ActivatedAbility { activate_once: true, ..act(cost(&[]), untap(Selector::This)) }),
                duration: Duration::EndOfTurn,
            },
            Effect::DelayUntil { kind: DelayedTriggerKind::NextUpkeep, body: Box::new(draw(1)) },
        ]),
    )
}

/// Barbarian Guides — {2}{R} 1/2. {2}{R}, {T}: Choose a land type. Target creature you control gains snow landwalk of
/// the chosen type until end of turn. Return that creature to its owner's hand at the beginning of the next end step.
pub fn barbarian_guides() -> CardDefinition {
    // No snow land has a nonbasic land type.
    let walk = |t: LandType| {
        let snow = R::IsSnow.and(R::HasLandType(t));
        VoteOption::new(&format!("Snow {t:?}walk"), grant_eot(Selector::Target(0), Keyword::LandwalkFiltered(arc(snow))))
    };
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(2), r()]),
            Effect::ApplyToTargets {
                max_targets: 1,
                min_targets: 1,
                filter: yours(R::Creature),
                effect: Box::new(seq(vec![
                    Effect::PlayerChoosesOne { who: PlayerRef::You, options: LandType::BASICS.map(walk).to_vec() },
                    Effect::DelayUntil {
                        kind: DelayedTriggerKind::NextEndStep,
                        body: Box::new(to_hand(Selector::Target(0))),
                    },
                ])),
            },
        )],
        ..creature(
            "Barbarian Guides",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Barbarian],
            1,
            2,
        )
    }
}

/// Baneblade Scoundrel — {3}{B} 4/3. Whenever this creature becomes blocked, each creature blocking it gets -1/-1
/// until end of turn. / Daybound // Baneclaw Marauder — 5/4. Whenever this creature becomes blocked, each creature
/// blocking it gets -1/-1 until end of turn. / Whenever a creature blocking this creature dies, that creature's
/// controller loses 1 life. / Nightbound
pub fn baneblade_scoundrel() -> CardDefinition {
    let shrink = || {
        on_self(
            EventKind::BecomesBlocked,
            pump(Selector::BlockingCreatures, -1, -1),
        )
    };
    let toll = filtered(
        on(
            EventKind::CreatureDied,
            EventScope::AnyPlayer,
            lose(Selector::Player(PlayerRef::ControllerOf(arc(Selector::TriggerSource))), 1),
        ),
        Predicate::All(vec![
            subject(R::BlockedSourceThisCombat),
            Predicate::EntityMatches { what: Selector::This, filter: R::IsAttacking },
        ]),
    );
    CardDefinition {
        keywords: vec![Keyword::Daybound],
        triggered_abilities: vec![shrink()],
        back_face: Some(Box::new(CardDefinition {
            color_indicator: vec![Color::Black],
            keywords: vec![Keyword::Nightbound],
            triggered_abilities: vec![shrink(), toll],
            ..creature("Baneclaw Marauder", ManaCost::default(), vec![CreatureType::Werewolf], 5, 4)
        })),
        ..creature(
            "Baneblade Scoundrel",
            cost(&[generic(3), b()]),
            vec![CreatureType::Human, CreatureType::Rogue, CreatureType::Werewolf],
            4,
            3,
        )
    }
}
