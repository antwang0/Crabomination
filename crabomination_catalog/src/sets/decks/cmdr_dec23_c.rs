//! Commander-legal cards past EDHREC rank 13,000: hidden cards, forced attacks, opponents' choices.
//! Tests in `tests/recent_b/cmdr_dec23_c.rs`.

use super::cmdr_kit::{
    act, arc, aura, base_pt, card, color, counters_on, creature, destroy, discards, dmg, each,
    enchanted, end_step, equipment, etb_if, filtered, gain, gain_by, grant_eot, grow, how_many,
    kind, may, mint, n, named, next_upkeep, not, on, on_self, only_if, player, pump_by, put,
    sac_act, seq, shield, stat, subject, tap_act, target_player, targets, tgt, token, untap, up_to,
    upkeep, when, you_cast, your_turn, yours,
};
use crate::card::{
    ActivatedAbility, AdditionalCastCost, CardDefinition, CardType, CounterType, CreatureType,
    CumulativeUpkeepCost, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec,
    ExileReturnZone, Keyword, LandType, PlaneswalkerSubtype, SelectionRequirement as R, Subtypes,
    Supertype, TokenDefinition, TriggeredAbility, WardCost, Zone,
};
use crate::effect::shortcut::{
    blocks, choose_one_then, chosen_one, etb, on_attack, on_target_opponent, target_any,
};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, LibraryPosition, OpeningHandEffect, PlayerRef, Predicate,
    Selector, StaticEffect, Value, VoteOption, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, b, cost, g, generic, hybrid, r, u, w, x};

/// Radiant Grace — {W}. Enchant creature / Enchanted creature gets +1/+0 and has vigilance. / When enchanted
/// creature dies, return this card to the battlefield transformed under your control attached to target opponent.
/// // Radiant Restraints. Enchant player / Creatures enchanted player controls enter tapped.
pub fn radiant_grace() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::CreatureDied,
            EventScope::EnchantedBySource,
            Effect::ReturnSelfTransformedAttachedTo {
                host: tgt(R::OpponentPlayer),
            },
        )],
        back_face: Some(Box::new(CardDefinition {
            color_indicator: vec![crate::mana::Color::White],
            static_abilities: vec![stat(
                "Creatures enchanted player controls enter tapped.",
                StaticEffect::EntersTapped {
                    applies_to: Selector::ControlledBy {
                        who: PlayerRef::EnchantedPlayer,
                        filter: R::Creature,
                    },
                },
            )],
            subtypes: Subtypes {
                enchantment_subtypes: vec![EnchantmentSubtype::Aura, EnchantmentSubtype::Curse],
                ..Default::default()
            },
            ..aura(
                "Radiant Restraints",
                cost(&[]),
                R::Player,
                EquipBonus::default(),
            )
        })),
        ..aura(
            "Radiant Grace",
            cost(&[w()]),
            R::Creature,
            EquipBonus {
                power: 1,
                keywords: vec![Keyword::Vigilance],
                ..Default::default()
            },
        )
    }
}

/// Hidetsugu Consumes All — {1}{B}{R}. I — Destroy each nonland permanent with mana value 1 or less. / II — Exile
/// all graveyards. / III — Exile this Saga, then return it to the battlefield transformed under your control. //
/// Vessel of the All-Consuming — 3/3. Trample / Whenever this creature deals damage, put a +1/+1 counter on it. /
/// Whenever this creature deals damage to a player, if it has dealt 10 or more damage to that player this turn,
/// they lose the game.
pub fn hidetsugu_consumes_all() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Saga],
            ..Default::default()
        },
        saga_chapters: vec![
            (1, destroy(each(R::Nonland.and(R::ManaValueAtMost(1))))),
            (
                2,
                Effect::ExileAllGraveyards {
                    filter: None,
                    opponents_only: false,
                },
            ),
            (3, Effect::ExileSelfReturnTransformed),
        ],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Trample],
            triggered_abilities: vec![
                on_self(EventKind::DealsDamage, grow(Selector::This, 1)),
                on_self(
                    EventKind::DealsDamageToPlayer,
                    when(
                        Predicate::ValueAtLeast(
                            Value::DamageToPlayerBySourceThisTurn(PlayerRef::TriggerEventPlayer),
                            n(10),
                        ),
                        Effect::LoseGame {
                            who: PlayerRef::TriggerEventPlayer,
                        },
                    ),
                ),
            ],
            color_indicator: vec![Color::Black, Color::Red],
            card_types: vec![CardType::Enchantment, CardType::Creature],
            ..creature(
                "Vessel of the All-Consuming",
                cost(&[]),
                vec![CreatureType::Ogre, CreatureType::Shaman],
                3,
                3,
            )
        })),
        ..card(
            "Hidetsugu Consumes All",
            cost(&[generic(1), b(), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Wiretapping — {4}{U}. Hideaway 5 / Whenever you draw your first card during each of your draw steps, draw a
/// card. Then if you have nine or more cards in hand, you may play the exiled card without paying its mana cost.
pub fn wiretapping() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Hideaway { count: n(5) }),
            filtered(
                on(
                    EventKind::CardDrawn,
                    EventScope::YourControl,
                    seq(vec![
                        Effect::Draw {
                            who: Selector::You,
                            amount: n(1),
                        },
                        when(
                            Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::You), n(9)),
                            play_hidden(),
                        ),
                    ]),
                ),
                Predicate::All(vec![
                    your_turn(),
                    Predicate::CurrentStepIs(TurnStep::Draw),
                    Predicate::ValueEquals(Value::CardsDrawnThisStep(PlayerRef::You), n(1)),
                ]),
            ),
        ],
        ..card(
            "Wiretapping",
            cost(&[generic(4), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Demilich — {U}{U}{U}{U} 4/3. This spell costs {U} less to cast for each instant and sorcery spell you've cast
/// this turn. / Whenever this creature attacks, exile up to one target instant or sorcery card from your graveyard.
/// Copy it. You may cast the copy. / You may cast this card from your graveyard by exiling four instant and/or
/// sorcery cards from your graveyard in addition to paying its other costs.
pub fn demilich() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Escape(cost(&[u(), u(), u(), u()]), 4)],
        triggered_abilities: vec![on_attack(up_to(
            1,
            R::HasCardType(CardType::Instant)
                .or(R::HasCardType(CardType::Sorcery))
                .from_your_graveyard(),
            seq(vec![
                Effect::Move {
                    what: Selector::Target(0),
                    to: ZoneDest::Exile,
                },
                Effect::CopyCardMayCast {
                    what: Selector::Target(0),
                },
            ]),
        ))],
        static_abilities: vec![stat(
            "This spell costs {U} less to cast for each instant and sorcery spell you've cast this turn.",
            StaticEffect::SelfColoredCostReducedPer {
                less: cost(&[u()]),
                count: Value::InstantsOrSorceriesCastThisTurn(PlayerRef::You),
            },
        )],
        escape_exile_filter: Some(
            R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)),
        ),
        ..creature(
            "Demilich",
            cost(&[u(), u(), u(), u()]),
            vec![CreatureType::Skeleton, CreatureType::Wizard],
            4,
            3,
        )
    }
}

/// Psychotic Episode — {1}{B}{B}. Target player reveals their hand and the top card of their library. You choose a
/// card revealed this way. That player puts the chosen card on the bottom of their library. / Madness {1}{B}
pub fn psychotic_episode() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Madness(cost(&[generic(1), b()]))],
        ..card(
            "Psychotic Episode",
            cost(&[generic(1), b(), b()]),
            CardType::Sorcery,
            target_player(
                R::Player,
                seq(vec![
                    Effect::RevealHand {
                        who: PlayerRef::Target(0),
                    },
                    Effect::ChooseSomeAmong {
                        what: Selector::Both(
                            arc(Selector::CardsInZone {
                                who: PlayerRef::Target(0),
                                zone: Zone::Hand,
                                filter: R::Any,
                            }),
                            arc(Selector::TopOfLibrary {
                                who: PlayerRef::Target(0),
                                count: n(1),
                            }),
                        ),
                        chooser: PlayerRef::You,
                        count: n(1),
                        up_to: false,
                        chosen: Box::new(Effect::Move {
                            what: Selector::SeparatedPile { chosen: true },
                            to: ZoneDest::Library {
                                who: PlayerRef::OwnerOfMoved,
                                pos: LibraryPosition::Bottom,
                            },
                        }),
                        other: Box::new(Effect::Noop),
                    },
                ]),
            ),
        )
    }
}

/// Burning of Xinye — {4}{R}{R}. You destroy four lands you control, then target opponent destroys four lands they
/// control. Then Burning of Xinye deals 4 damage to each creature.
pub fn burning_of_xinye() -> CardDefinition {
    card(
        "Burning of Xinye",
        cost(&[generic(4), r(), r()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            pick_four(
                Selector::ControlledBy {
                    who: PlayerRef::You,
                    filter: R::Land.and(R::HasKeyword(Keyword::Indestructible).negate()),
                },
                PlayerRef::You,
            ),
            pick_four(
                Selector::ControlledBy {
                    who: PlayerRef::Target(0),
                    filter: R::Land.and(R::HasKeyword(Keyword::Indestructible).negate()),
                },
                PlayerRef::Target(0),
            ),
            dmg(each(R::Creature), n(4)),
        ])),
    )
}

/// Goblin Lyre — {3}. Sacrifice this artifact: Flip a coin. If you win the flip, this artifact deals damage to
/// target opponent or planeswalker equal to the number of creatures you control. If you lose the flip, this
/// artifact deals damage to you equal to the number of creatures that opponent or that planeswalker's controller
/// controls.
pub fn goblin_lyre() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(
            cost(&[]),
            Effect::FlipCoin {
                count: n(1),
                on_heads: Box::new(dmg(
                    tgt(R::OpponentPlayer.or(R::Planeswalker)),
                    how_many(yours(R::Creature)),
                )),
                on_tails: Box::new(dmg(
                    Selector::You,
                    Value::count(Selector::ControlledBy {
                        who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                        filter: R::Creature,
                    }),
                )),
            },
        )],
        ..card(
            "Goblin Lyre",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Display of Dominance — {1}{G}. Choose one — / • Destroy target blue or black noncreature permanent. / •
/// Permanents you control can't be the targets of blue or black spells your opponents control this turn.
pub fn display_of_dominance() -> CardDefinition {
    card(
        "Display of Dominance",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            destroy(tgt(R::Permanent.and(R::Noncreature).and(blue_or_black()))),
            // A rule for the turn: later arrivals too (ruling).
            Effect::GrantKeywordToMatchingThisTurn {
                filter: R::Permanent.and(R::ControlledByYou),
                keyword: Keyword::CantBeTargetedByOpponentSpellsMatching(arc(blue_or_black())),
            },
        ]),
    )
}

/// Ordruun Mentor — {2}{R/W} 3/2. Mentor / Whenever you attack a player, target creature that's attacking that
/// player gains first strike until end of turn.
pub fn ordruun_mentor() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            crate::effect::shortcut::mentor(),
            on(
                EventKind::Attacks,
                EventScope::YouAttackedPlayer,
                grant_eot(
                    tgt(R::Creature.and(R::IsAttackingTriggerPlayer)),
                    Keyword::FirstStrike,
                ),
            ),
        ],
        ..creature(
            "Ordruun Mentor",
            cost(&[generic(2), hybrid(Color::Red, Color::White)]),
            vec![CreatureType::Minotaur, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Nettling Imp — {2}{B} 1/1. {T}: Choose target non-Wall creature the active player has controlled continuously
/// since the beginning of the turn. That creature attacks this turn if able. Destroy it at the beginning of the
/// next end step if it didn't attack this turn. Activate only during an opponent's turn, before attackers are
/// declared.
pub fn nettling_imp() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::All(vec![not(your_turn()), before_attackers()]),
            tap_act(
                cost(&[]),
                seq(vec![
                    grant_eot(
                        tgt(R::Creature
                            .and(kind(CreatureType::Wall).negate())
                            .and(R::ControlledByActivePlayer)
                            .and(R::ControlledSinceYourTurnBegan)),
                        Keyword::MustAttack,
                    ),
                    Effect::DelayUntilWithCapture {
                        kind: DelayedTriggerKind::NextEndStep,
                        capture: Selector::Target(0),
                        body: Box::new(when(
                            Predicate::EntityMatches {
                                what: Selector::Target(0),
                                filter: R::AttackedThisTurn.negate(),
                            },
                            destroy(Selector::Target(0)),
                        )),
                    },
                ]),
            ),
        )],
        ..creature(
            "Nettling Imp",
            cost(&[generic(2), b()]),
            vec![CreatureType::Imp],
            1,
            1,
        )
    }
}

/// Siren's Call — {U}. Cast this spell only during an opponent's turn, before attackers are declared. / Creatures
/// the active player controls attack this turn if able. / At the beginning of the next end step, destroy all
/// non-Wall creatures that player controls that didn't attack this turn. Ignore this effect for each creature the
/// player didn't control continuously since the beginning of the turn.
pub fn sirens_call() -> CardDefinition {
    CardDefinition {
        cast_only_before_attackers: true,
        cast_condition: Some(not(your_turn())),
        ..card(
            "Siren's Call",
            cost(&[u()]),
            CardType::Instant,
            seq(vec![
                grant_eot(
                    each(R::Creature.and(R::ControlledByActivePlayer)),
                    Keyword::MustAttack,
                ),
                Effect::AtNextEndStep {
                    body: Box::new(destroy(each(
                        R::Creature
                            .and(kind(CreatureType::Wall).negate())
                            .and(R::ControlledByActivePlayer)
                            .and(R::AttackedThisTurn.negate())
                            .and(R::ControlledSinceYourTurnBegan),
                    ))),
                },
            ]),
        )
    }
}

/// Revealing Wind — {2}{G}. Prevent all combat damage that would be dealt this turn. You may look at each face-down
/// creature that's attacking or blocking.
pub fn revealing_wind() -> CardDefinition {
    card(
        "Revealing Wind",
        cost(&[generic(2), g()]),
        CardType::Instant,
        seq(vec![
            Effect::PreventAllCombatDamageThisTurn,
            Effect::LookAtFaceDown {
                what: each(
                    R::Creature
                        .and(R::FaceDown)
                        .and(R::IsAttacking.or(R::IsBlocking)),
                ),
            },
        ]),
    )
}

/// Auriok Replica — {3} 2/2. {W}, Sacrifice this creature: Prevent all damage a source of your choice would deal to
/// you this turn.
pub fn auriok_replica() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(
            cost(&[w()]),
            Effect::PreventNextDamageFromChosenSource {
                filter: R::Any,
                reflect: false,
                to: None,
                gain_life: false,
                redirect_to: None,
                whole_turn: true,
                exile_top_per_prevented: false,
            },
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Auriok Replica",
            cost(&[generic(3)]),
            vec![CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Dementia Sliver — {3}{U}{B} 3/3. All Slivers have "{T}: Choose a card name. Target opponent reveals a card at
/// random from their hand. If that card has the chosen name, that player discards it. Activate only during your
/// turn."
pub fn dementia_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "All Slivers have \"{T}: Choose a card name. Target opponent reveals a card at random from their hand. If that card has the chosen name, that player discards it. Activate only during your turn.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(kind(CreatureType::Sliver)),
                ability: only_if(
                    your_turn(),
                    tap_act(
                        cost(&[]),
                        on_target_opponent(Effect::NameCardRevealRandomDiscardNamed {
                            who: PlayerRef::Target(0),
                            count: n(1),
                        }),
                    ),
                ),
                condition: None,
            },
        )],
        ..creature(
            "Dementia Sliver",
            cost(&[generic(3), u(), b()]),
            vec![CreatureType::Sliver],
            3,
            3,
        )
    }
}

/// Battery Bearer — {2}{G}{U} 3/4. Creatures you control have "{T}: Add {C}. This mana can't be spent to cast a
/// nonartifact spell." / Whenever you cast an artifact spell with mana value 6 or greater, draw a card.
pub fn battery_bearer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![you_cast(
            R::Artifact.and(R::ManaValueAtLeast(6)),
            Effect::Draw {
                who: Selector::You,
                amount: n(1),
            },
        )],
        static_abilities: vec![stat(
            "Creatures you control have \"{T}: Add {C}. This mana can't be spent to cast a nonartifact spell.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(yours(R::Creature)),
                ability: crabomination_base::tokens::powerstone_token().activated_abilities[0]
                    .clone(),
                condition: None,
            },
        )],
        ..creature(
            "Battery Bearer",
            cost(&[generic(2), g(), u()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            3,
            4,
        )
    }
}

/// Whetwheel — {4}. {X}{X}, {T}: Target player mills X cards. / Morph {3}
pub fn whetwheel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Morph(cost(&[generic(3)]))],
        activated_abilities: vec![tap_act(
            cost(&[x(), x()]),
            Effect::Mill {
                who: tgt(R::Player),
                amount: Value::XFromCost,
            },
        )],
        ..card(
            "Whetwheel",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Haphazard Bombardment — {5}{R}. When this enchantment enters, choose four nonenchantment permanents you don't
/// control and put an aim counter on each of them. / At the beginning of your end step, if two or more permanents
/// you don't control have an aim counter on them, destroy one of those permanents at random.
pub fn haphazard_bombardment() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::ChooseSomeAmong {
                what: each(
                    R::Permanent
                        .and(R::Enchantment.negate())
                        .and(R::ControlledByYou.negate()),
                ),
                chooser: PlayerRef::You,
                count: n(4),
                up_to: false,
                chosen: Box::new(put(
                    Selector::SeparatedPile { chosen: true },
                    CounterType::Aim,
                    1,
                )),
                other: Box::new(Effect::Noop),
            }),
            filtered(
                end_step(destroy(Selector::RandomAmong(aimed().and(R::HasKeyword(Keyword::Indestructible).negate())))),
                Predicate::ValueAtLeast(how_many(aimed()), n(2)),
            ),
        ],
        ..card(
            "Haphazard Bombardment",
            cost(&[generic(5), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Sarkhan's Whelp — {2}{R} 2/2. Flying / Whenever you activate an ability of a Sarkhan planeswalker, this creature
/// deals 1 damage to any target.
pub fn sarkhans_whelp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![filtered(
            on(
                EventKind::AbilityActivated,
                EventScope::YourControl,
                dmg(target_any(), n(1)),
            ),
            subject(R::HasPlaneswalkerType(PlaneswalkerSubtype::Sarkhan)),
        )],
        ..creature(
            "Sarkhan's Whelp",
            cost(&[generic(2), r()]),
            vec![CreatureType::Dragon],
            2,
            2,
        )
    }
}

/// Creepy Puppeteer — {3}{R} 4/3. Haste / Whenever this creature attacks, if you attacked with exactly one other
/// creature this combat, you may have that creature's base power and toughness become 4/3 until end of turn.
pub fn creepy_puppeteer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![filtered(
            on_attack(may(
                "That creature becomes 4/3 this turn?",
                base_pt(each(yours(R::IsAttacking.and(R::OtherThanSource))), 4, 3),
            )),
            Predicate::ValueEquals(
                how_many(yours(R::IsAttacking.and(R::OtherThanSource))),
                n(1),
            ),
        )],
        ..creature(
            "Creepy Puppeteer",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            4,
            3,
        )
    }
}

/// Bladecoil Serpent — {X}{6} 5/4. When this creature enters, for each {U}{U} spent to cast it, draw a card. / When
/// this creature enters, for each {B}{B} spent to cast it, each opponent discards a card. / When this creature
/// enters, for each {R}{R} spent to cast it, it gets +1/+0 and gains trample and haste until end of turn.
pub fn bladecoil_serpent() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Draw {
                who: Selector::You,
                amount: pairs(Color::Blue),
            }),
            etb(Effect::Discard {
                who: player(PlayerRef::EachOpponent),
                amount: pairs(Color::Black),
                random: false,
            }),
            etb(when(
                Predicate::ValueAtLeast(pairs(Color::Red), n(1)),
                seq(vec![
                    pump_by(Selector::This, pairs(Color::Red), n(0)),
                    grant_eot(Selector::This, Keyword::Trample),
                    grant_eot(Selector::This, Keyword::Haste),
                ]),
            )),
        ],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Bladecoil Serpent",
            cost(&[x(), generic(6)]),
            vec![CreatureType::Serpent],
            5,
            4,
        )
    }
}

/// Library of Lat-Nam — {4}{U}. An opponent chooses one — / • You draw three cards at the beginning of the next
/// turn's upkeep. / • You search your library for a card, put that card into your hand, then shuffle.
pub fn library_of_lat_nam() -> CardDefinition {
    card(
        "Library of Lat-Nam",
        cost(&[generic(4), u()]),
        CardType::Sorcery,
        opponent_picks(vec![
            (
                "They draw three cards at the next turn's upkeep",
                next_upkeep(Effect::Draw {
                    who: Selector::You,
                    amount: n(3),
                }),
            ),
            (
                "They search their library for a card",
                Effect::Search {
                    who: PlayerRef::You,
                    filter: R::Any,
                    to: ZoneDest::Hand(PlayerRef::You),
                },
            ),
        ]),
    )
}

/// Jokulmorder — {4}{U}{U}{U} 12/12. Trample / This creature enters tapped. / When this creature enters, sacrifice
/// it unless you sacrifice five lands. / This creature doesn't untap during your untap step. / Whenever you play an
/// Island, you may untap this creature.
pub fn jokulmorder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![
            etb(Effect::SacrificeSourceUnlessSacrifice {
                count: 5,
                filter: R::Land,
            }),
            filtered(
                on(
                    EventKind::LandPlayed,
                    EventScope::YourControl,
                    may("Untap this?", untap(Selector::This)),
                ),
                Predicate::All(vec![
                    crate::effect::shortcut::land_was_played(),
                    subject(R::HasLandType(LandType::Island)),
                ]),
            ),
        ],
        static_abilities: vec![
            stat(
                "This creature enters tapped.",
                StaticEffect::EntersTapped {
                    applies_to: Selector::This,
                },
            ),
            stat(
                "This creature doesn't untap during your untap step.",
                StaticEffect::PreventUntap {
                    applies_to: Selector::This,
                },
            ),
        ],
        ..creature(
            "Jokulmorder",
            cost(&[generic(4), u(), u(), u()]),
            vec![CreatureType::Leviathan],
            12,
            12,
        )
    }
}

/// Orcish Librarian — {1}{R} 1/1. {R}, {T}: Look at the top eight cards of your library. Exile four of them at
/// random, then put the rest on top of your library in any order.
pub fn orcish_librarian() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[r()]),
            seq(vec![
                Effect::Move {
                    what: Selector::TakeRandom {
                        inner: arc(Selector::TopOfLibrary {
                            who: PlayerRef::You,
                            count: n(8),
                        }),
                        count: arc(n(4)),
                    },
                    to: ZoneDest::Exile,
                },
                Effect::RearrangeTop {
                    who: PlayerRef::You,
                    amount: n(4),
                },
            ]),
        )],
        ..creature(
            "Orcish Librarian",
            cost(&[generic(1), r()]),
            vec![CreatureType::Orc],
            1,
            1,
        )
    }
}

/// Makeshift Mannequin — {3}{B}. Return target creature card from your graveyard to the battlefield with a
/// mannequin counter on it. For as long as that creature has a mannequin counter on it, it has "When this creature
/// becomes the target of a spell or ability, sacrifice it."
pub fn makeshift_mannequin() -> CardDefinition {
    card(
        "Makeshift Mannequin",
        cost(&[generic(3), b()]),
        CardType::Instant,
        seq(vec![
            Effect::Move {
                what: tgt(R::Creature.from_your_graveyard()),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: false,
                },
            },
            put(Selector::LastMoved, CounterType::Mannequin, 1),
            Effect::GrantTriggeredAbility {
                what: Selector::LastMoved,
                trigger: Box::new(filtered(
                    on_self(EventKind::BecameTarget, Effect::SacrificeSource),
                    Predicate::EntityMatches {
                        what: Selector::This,
                        filter: R::WithCounter(CounterType::Mannequin),
                    },
                )),
                duration: Duration::Permanent,
            },
        ]),
    )
}

/// Spare Dagger — {1}. Equipped creature gets +1/+0 and has "Whenever this creature attacks, you may sacrifice
/// Spare Dagger. When you do, this creature deals 1 damage to any target." / Equip {1}
pub fn spare_dagger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        ..equipment(
            "Spare Dagger",
            cost(&[generic(1)]),
            EquipBonus {
                power: 1,
                triggers_on_equipment: true,
                triggered_abilities: vec![on_attack(Effect::MaySacrificeSource {
                    description: "Sacrifice Spare Dagger for 1 damage?".into(),
                    then: Box::new(Effect::ReflexiveTrigger {
                        body: Box::new(Effect::DealDamageFrom {
                            source: Selector::TriggerSource,
                            to: target_any(),
                            amount: n(1),
                        }),
                    }),
                    else_: None,
                })],
                ..Default::default()
            },
        )
    }
}

/// Magnanimous Magistrate — {5}{W} 3/4. This creature enters with five reprieve counters on it. / Whenever another
/// nontoken creature you control dies, if its mana value was 1 or greater, you may remove that many reprieve
/// counters from this creature. If you do, return that card to the battlefield under its owner's control.
pub fn magnanimous_magistrate() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::CreatureDied,
                EventScope::AnotherOfYours,
                when(
                    Predicate::ValueAtLeast(
                        counters_on(Selector::This, CounterType::Reprieve),
                        dead_mv(),
                    ),
                    may(
                        "Remove that many reprieve counters to return it?",
                        seq(vec![
                            Effect::RemoveCounter {
                                what: Selector::This,
                                kind: CounterType::Reprieve,
                                amount: dead_mv(),
                            },
                            Effect::Move {
                                what: Selector::TriggerSource,
                                to: ZoneDest::Battlefield {
                                    controller: PlayerRef::OwnerOfMoved,
                                    tapped: false,
                                },
                            },
                        ]),
                    ),
                ),
            ),
            Predicate::All(vec![
                subject(R::NotToken),
                Predicate::ValueAtLeast(dead_mv(), n(1)),
            ]),
        )],
        enters_with_counters: Some((CounterType::Reprieve, n(5))),
        ..creature(
            "Magnanimous Magistrate",
            cost(&[generic(5), w()]),
            vec![CreatureType::Human, CreatureType::Advisor],
            3,
            4,
        )
    }
}

/// Legion Angel — {2}{W}{W} 4/3. Flying / When this creature enters, you may reveal a card you own named Legion
/// Angel from outside the game and put it into your hand.
pub fn legion_angel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::WishToHand {
            filter: named("Legion Angel"),
        })],
        ..creature(
            "Legion Angel",
            cost(&[generic(2), w(), w()]),
            vec![CreatureType::Angel, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Ajani's Aid — {2}{G}{W}. When this enchantment enters, you may search your library and/or graveyard for a card
/// named Ajani, Valiant Protector, reveal it, and put it into your hand. If you search your library this way,
/// shuffle. / Sacrifice this enchantment: Prevent all combat damage a creature of your choice would deal this turn.
pub fn ajanis_aid() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::SearchZones {
            who: PlayerRef::You,
            zones: vec![Zone::Library, Zone::Graveyard],
            library_optional: true,
            filter: named("Ajani, Valiant Protector"),
            to: ZoneDest::Hand(PlayerRef::You),
        })],
        activated_abilities: vec![sac_act(
            cost(&[]),
            choose_one_then(
                each(R::Creature),
                PlayerRef::You,
                Effect::PreventCombatDamageByTargetThisTurn {
                    target: chosen_one(),
                },
            ),
        )],
        ..card(
            "Ajani's Aid",
            cost(&[generic(2), g(), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Earthbind — {R}. Enchant creature / When this Aura enters, if enchanted creature has flying, this Aura deals 2
/// damage to that creature and this Aura gains "Enchanted creature loses flying."
pub fn earthbind() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(when(
            Predicate::EntityMatches {
                what: enchanted(),
                filter: R::HasKeyword(Keyword::Flying),
            },
            seq(vec![
                dmg(enchanted(), n(2)),
                Effect::LoseKeyword {
                    what: enchanted(),
                    keyword: Keyword::Flying,
                    duration: Duration::WhileSourceAttached,
                },
            ]),
        ))],
        ..aura(
            "Earthbind",
            cost(&[r()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Sanity Grinding — {U}{U}{U}. Chroma — Reveal the top ten cards of your library. For each blue mana symbol in the
/// mana costs of the revealed cards, target opponent mills a card. Then put the cards you revealed this way on the
/// bottom of your library in any order.
pub fn sanity_grinding() -> CardDefinition {
    card(
        "Sanity Grinding",
        cost(&[u(), u(), u()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            Effect::RevealTopOfLibrary {
                who: PlayerRef::You,
            },
            Effect::Mill {
                who: player(PlayerRef::Target(0)),
                amount: Value::ManaSymbolsIn {
                    what: arc(Selector::TopOfLibrary {
                        who: PlayerRef::You,
                        count: n(10),
                    }),
                    color: Color::Blue,
                },
            },
            Effect::Move {
                what: Selector::TopOfLibrary {
                    who: PlayerRef::You,
                    count: n(10),
                },
                to: ZoneDest::Library {
                    who: PlayerRef::You,
                    pos: LibraryPosition::Bottom,
                },
            },
        ])),
    )
}

/// Tidal Control — {1}{U}{U}. Cumulative upkeep {2} / Pay 2 life or {2}: Counter target red or green spell. Any
/// player may activate this ability.
pub fn tidal_control() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[generic(2)],
        )))],
        activated_abilities: vec![
            anyone(ActivatedAbility {
                life_cost: 2,
                ..act(
                    cost(&[]),
                    Effect::CounterSpell {
                        what: tgt(R::IsSpellOnStack.and(color(Color::Red).or(color(Color::Green)))),
                    },
                )
            }),
            anyone(act(
                cost(&[generic(2)]),
                Effect::CounterSpell {
                    what: tgt(R::IsSpellOnStack.and(color(Color::Red).or(color(Color::Green)))),
                },
            )),
        ],
        ..card(
            "Tidal Control",
            cost(&[generic(1), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Wheel of Sun and Moon — {G/W}{G/W}. Enchant player / If a card would be put into enchanted player's graveyard
/// from anywhere, instead that card is revealed and put on the bottom of that player's library.
pub fn wheel_of_sun_and_moon() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "If a card would be put into enchanted player's graveyard from anywhere, instead that card is revealed and put on the bottom of that player's library.",
            StaticEffect::EnchantedPlayersGraveyardCardsGoToLibraryBottom,
        )],
        ..aura(
            "Wheel of Sun and Moon",
            cost(&[
                hybrid(Color::Green, Color::White),
                hybrid(Color::Green, Color::White),
            ]),
            R::Player,
            EquipBonus::default(),
        )
    }
}

/// Psychic Miasma — {1}{B}. Target player discards a card. If a land card is discarded this way, return Psychic
/// Miasma to its owner's hand.
pub fn psychic_miasma() -> CardDefinition {
    card(
        "Psychic Miasma",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        target_player(
            R::Player,
            seq(vec![
                discards(player(PlayerRef::Target(0)), 1, false),
                when(
                    Predicate::SelectorExists(Selector::DiscardedThisResolution {
                        filter: R::Land,
                    }),
                    Effect::ReturnResolvingSpellToHand,
                ),
            ]),
        ),
    )
}

/// Arctic Foxes — {1}{W} 1/1. This creature can't be blocked by creatures with power 2 or greater as long as
/// defending player controls a snow land.
pub fn arctic_foxes() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature can't be blocked by creatures with power 2 or greater as long as defending player controls a snow land.",
            StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(Selector::ControlledBy {
                    who: PlayerRef::DefendingPlayer,
                    filter: R::Land.and(R::HasSupertype(Supertype::Snow)),
                }),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::CantBeBlockedByPowerAtLeast(2),
                }),
            },
        )],
        ..creature(
            "Arctic Foxes",
            cost(&[generic(1), w()]),
            vec![CreatureType::Fox],
            1,
            1,
        )
    }
}

/// Providence — {5}{W}{W}. You may reveal this card from your opening hand. If you do, at the beginning of the
/// first upkeep, your life total becomes 26. / Your life total becomes 26.
pub fn providence() -> CardDefinition {
    CardDefinition {
        opening_hand: Some(OpeningHandEffect::RevealForDelayedTrigger {
            kind: DelayedTriggerKind::NextUpkeep,
            body: set_life(26),
        }),
        ..card(
            "Providence",
            cost(&[generic(5), w(), w()]),
            CardType::Sorcery,
            set_life(26),
        )
    }
}

/// Backstreet Bruiser — {1}{U} 3/3. Defender / As long as there are two or more counters among creatures you
/// control, this creature can attack as though it didn't have defender.
pub fn backstreet_bruiser() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        static_abilities: vec![stat(
            "As long as there are two or more counters among creatures you control, this creature can attack as though it didn't have defender.",
            StaticEffect::CanAttackIgnoringDefenderWhile {
                condition: Predicate::ValueAtLeast(
                    Value::TotalCountersOn {
                        what: arc(each(yours(R::Creature))),
                    },
                    n(2),
                ),
            },
        )],
        ..creature(
            "Backstreet Bruiser",
            cost(&[generic(1), u()]),
            vec![CreatureType::Octopus, CreatureType::Rogue],
            3,
            3,
        )
    }
}

/// Candles of Leng — {2}. {4}, {T}: Reveal the top card of your library. If it has the same name as a card in your
/// graveyard, put it into your graveyard. Otherwise, draw a card.
pub fn candles_of_leng() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(4)]),
            Effect::RevealTopThenIf {
                who: PlayerRef::You,
                filter: R::SharesNameWithControllerGraveyardCard,
                then: Box::new(Effect::Mill {
                    who: Selector::You,
                    amount: n(1),
                }),
                else_: Some(Box::new(Effect::Draw {
                    who: Selector::You,
                    amount: n(1),
                })),
            },
        )],
        ..card(
            "Candles of Leng",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Spectral Prison — {1}{U}. Enchant creature / Enchanted creature doesn't untap during its controller's untap
/// step. / When enchanted creature becomes the target of a spell, sacrifice this Aura.
pub fn spectral_prison() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::EnchantedBySource)
                .caused_by(R::IsSpellOnStack),
            effect: Effect::SacrificeSource,
        }],
        static_abilities: vec![stat(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntapGlobal {
                applies_to: enchanted(),
                condition: None,
            },
        )],
        ..aura(
            "Spectral Prison",
            cost(&[generic(1), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Surge of Strength — {R}{G}. As an additional cost to cast this spell, discard a red or green card. / Target
/// creature gains trample and gets +X/+0 until end of turn, where X is that creature's mana value.
pub fn surge_of_strength() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::Discard {
            count: 1,
            filter: Some(color(Color::Red).or(color(Color::Green))),
        }],
        ..card(
            "Surge of Strength",
            cost(&[r(), g()]),
            CardType::Instant,
            seq(vec![
                grant_eot(tgt(R::Creature), Keyword::Trample),
                pump_by(
                    Selector::Target(0),
                    Value::ManaValueOf(arc(Selector::Target(0))),
                    n(0),
                ),
            ]),
        )
    }
}

/// Erratic Mutation — {2}{U}. Choose target creature. Reveal cards from the top of your library until you reveal a
/// nonland card. That creature gets +X/-X until end of turn, where X is that card's mana value. Put all cards
/// revealed this way on the bottom of your library in any order.
pub fn erratic_mutation() -> CardDefinition {
    card(
        "Erratic Mutation",
        cost(&[generic(2), u()]),
        CardType::Instant,
        targets(
            1,
            1,
            R::Creature,
            Effect::RevealUntilNonlandThen {
                any_order: true,
                then: Box::new(pump_by(
                    Selector::Target(0),
                    Value::LastRevealedManaValue,
                    Value::Negate(arc(Value::LastRevealedManaValue)),
                )),
            },
        ),
    )
}

/// Perish the Thought — {2}{B}. Target opponent reveals their hand. You choose a card from it. That player shuffles
/// that card into their library.
pub fn perish_the_thought() -> CardDefinition {
    card(
        "Perish the Thought",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            Effect::RevealHand {
                who: PlayerRef::Target(0),
            },
            hand_pick(R::Any, LibraryPosition::Shuffled),
        ])),
    )
}

/// Lost Hours — {1}{B}. Target player reveals their hand. You choose a nonland card from it. That player puts that
/// card into their library third from the top.
pub fn lost_hours() -> CardDefinition {
    card(
        "Lost Hours",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        target_player(
            R::Player,
            seq(vec![
                Effect::RevealHand {
                    who: PlayerRef::Target(0),
                },
                hand_pick(R::Nonland, LibraryPosition::FromTop(2)),
            ]),
        ),
    )
}

/// Stomping Slabs — {2}{R}. Reveal the top seven cards of your library, then put those cards on the bottom of your
/// library in any order. If a card named Stomping Slabs was revealed this way, Stomping Slabs deals 7 damage to any
/// target.
pub fn stomping_slabs() -> CardDefinition {
    card(
        "Stomping Slabs",
        cost(&[generic(2), r()]),
        CardType::Sorcery,
        seq(vec![
            when(
                Predicate::SelectorExists(Selector::MatchingAmong {
                    inner: arc(Selector::TopOfLibrary {
                        who: PlayerRef::You,
                        count: n(7),
                    }),
                    filter: named("Stomping Slabs"),
                }),
                dmg(target_any(), n(7)),
            ),
            Effect::Move {
                what: Selector::TopOfLibrary {
                    who: PlayerRef::You,
                    count: n(7),
                },
                to: ZoneDest::Library {
                    who: PlayerRef::You,
                    pos: LibraryPosition::Bottom,
                },
            },
        ]),
    )
}

/// Cruel Fate — {4}{U}. Look at the top five cards of target opponent's library. Put one of those cards into that
/// player's graveyard and the rest on top of their library in any order.
pub fn cruel_fate() -> CardDefinition {
    card(
        "Cruel Fate",
        cost(&[generic(4), u()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            choose_one_then(
                Selector::TopOfLibrary {
                    who: PlayerRef::Target(0),
                    count: n(5),
                },
                PlayerRef::You,
                Effect::Move {
                    what: chosen_one(),
                    to: ZoneDest::Graveyard,
                },
            ),
            Effect::RearrangeTop {
                who: PlayerRef::Target(0),
                amount: n(4),
            },
        ])),
    )
}

/// Vectis Dominator — {1}{W}{B} 0/2. {T}: Tap target creature unless its controller pays 2 life.
pub fn vectis_dominator() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::UnlessPlayerPays {
                who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                cost: WardCost::Life(2),
                then: Box::new(Effect::Tap {
                    what: tgt(R::Creature),
                }),
                if_paid: None,
            },
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Vectis Dominator",
            cost(&[generic(1), w(), b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            0,
            2,
        )
    }
}

/// Krovikan Whispers — {3}{U}. Enchant creature / Cumulative upkeep {U} or {B} / You control enchanted creature. /
/// When this Aura is put into a graveyard from the battlefield, you lose 2 life for each age counter on it.
pub fn krovikan_whispers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[hybrid(Color::Blue, Color::Black)],
        )))],
        triggered_abilities: vec![on_self(
            EventKind::PermanentDied,
            Effect::LoseLife {
                who: Selector::You,
                amount: Value::Times(
                    arc(n(2)),
                    arc(counters_on(Selector::This, CounterType::Age)),
                ),
            },
        )],
        static_abilities: vec![stat(
            "You control enchanted creature.",
            StaticEffect::ControlEnchanted,
        )],
        ..aura(
            "Krovikan Whispers",
            cost(&[generic(3), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Barreling Attack — {2}{R}{R}. Target creature gains trample until end of turn. When that creature becomes
/// blocked this turn, it gets +1/+1 until end of turn for each creature blocking it.
pub fn barreling_attack() -> CardDefinition {
    card(
        "Barreling Attack",
        cost(&[generic(2), r(), r()]),
        CardType::Instant,
        seq(vec![
            grant_eot(tgt(R::Creature), Keyword::Trample),
            Effect::GrantTriggeredAbility {
                what: Selector::Target(0),
                trigger: Box::new(on_self(
                    EventKind::BecomesBlocked,
                    pump_by(
                        Selector::This,
                        Value::BlockersOf(arc(Selector::This)),
                        Value::BlockersOf(arc(Selector::This)),
                    ),
                )),
                duration: Duration::EndOfTurn,
            },
        ]),
    )
}

/// Brackwater Elemental — {2}{U} 4/4. When this creature attacks or blocks, sacrifice it at the beginning of the
/// next end step. / Unearth {2}{U}
pub fn brackwater_elemental() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on_attack(Effect::SacrificeAtNextEndStep {
                what: Selector::This,
            }),
            blocks(Effect::SacrificeAtNextEndStep {
                what: Selector::This,
            }),
        ],
        activated_abilities: vec![crate::effect::shortcut::unearth(cost(&[generic(2), u()]))],
        ..creature(
            "Brackwater Elemental",
            cost(&[generic(2), u()]),
            vec![CreatureType::Elemental],
            4,
            4,
        )
    }
}

/// Phosphorescent Feast — {2}{G}{G}{G}. Chroma — Reveal any number of cards in your hand. You gain 2 life for each
/// green mana symbol in those cards' mana costs.
pub fn phosphorescent_feast() -> CardDefinition {
    card(
        "Phosphorescent Feast",
        cost(&[generic(2), g(), g(), g()]),
        CardType::Sorcery,
        gain_by(Value::Times(
            arc(n(2)),
            arc(Value::ManaSymbolsIn {
                what: arc(Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: Zone::Hand,
                    filter: R::Any,
                }),
                color: Color::Green,
            }),
        )),
    )
}

/// Misfortune — {1}{B}{R}{G}. An opponent chooses one — / • You put a +1/+1 counter on each creature you control
/// and gain 4 life. / • You put a -1/-1 counter on each creature that player controls and Misfortune deals 4 damage
/// to that player.
pub fn misfortune() -> CardDefinition {
    card(
        "Misfortune",
        cost(&[generic(1), b(), r(), g()]),
        CardType::Sorcery,
        opponent_picks(vec![
            (
                "They grow and gain 4 life",
                seq(vec![grow(each(yours(R::Creature)), 1), gain(4)]),
            ),
            (
                "My creatures shrink and I take 4",
                seq(vec![
                    put(
                        Selector::ControlledBy {
                            who: PlayerRef::ChosenPlayerOfSource,
                            filter: R::Creature,
                        },
                        CounterType::MinusOneMinusOne,
                        1,
                    ),
                    dmg(player(PlayerRef::ChosenPlayerOfSource), n(4)),
                ]),
            ),
        ]),
    )
}

/// Martyr of Ashes — {R} 1/1. {2}, Reveal X red cards from your hand, Sacrifice this creature: This creature deals
/// X damage to each creature without flying.
pub fn martyr_of_ashes() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(
            cost(&[generic(2)]),
            // "Reveal X red cards": as many as you like.
            Effect::RevealAnyNumberFromHand {
                filter: color(Color::Red),
                then: Box::new(dmg(
                    each(R::Creature.and(R::HasKeyword(Keyword::Flying).negate())),
                    Value::CardsRevealedThisEffect,
                )),
            },
        )],
        ..creature(
            "Martyr of Ashes",
            cost(&[r()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Diviner's Lockbox — {4}. {1}, {T}: Choose a card name, then reveal the top card of your library. If that card
/// has the chosen name, sacrifice this artifact and draw three cards. Activate only as a sorcery.
pub fn diviners_lockbox() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..tap_act(
                cost(&[generic(1)]),
                seq(vec![
                    Effect::NameCard {
                        what: Selector::This,
                        restrict_to: None,
                    },
                    Effect::RevealTopThenIf {
                        who: PlayerRef::You,
                        filter: R::NamedBySource,
                        then: Box::new(seq(vec![
                            Effect::SacrificeSource,
                            Effect::Draw {
                                who: Selector::You,
                                amount: n(3),
                            },
                        ])),
                        else_: None,
                    },
                ]),
            )
        }],
        ..card(
            "Diviner's Lockbox",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Icy Prison — {U}{U}. When this enchantment enters, exile target creature. / At the beginning of your upkeep,
/// sacrifice this enchantment unless any player pays {3}. / When this enchantment leaves the battlefield, return
/// the exiled card to the battlefield under its owner's control.
pub fn icy_prison() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::card::StaticAbility {
            description: "The exiled card returns by this permanent's own leave trigger.",
            effect: crate::effect::StaticEffect::ExileReturnIsLeaveTrigger,
        }],
        triggered_abilities: vec![
            etb(Effect::ExileUntilSourceLeaves {
                what: tgt(R::Creature),
                return_to: ExileReturnZone::Battlefield,
            }),
            upkeep(Effect::UnlessPlayerPays {
                who: PlayerRef::EachPlayer,
                cost: WardCost::Mana(cost(&[generic(3)])),
                then: Box::new(Effect::SacrificeSource),
                if_paid: None,
            }),
        ],
        ..card(
            "Icy Prison",
            cost(&[u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Splintering Wind — {2}{G}{G}. {2}{G}: This enchantment deals 1 damage to target creature. Create a 1/1 green
/// Splinter creature token. It has flying and "Cumulative upkeep {G}." When it leaves the battlefield, it deals 1
/// damage to you and each creature you control.
pub fn splintering_wind() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), g()]),
            seq(vec![dmg(tgt(R::Creature), n(1)), mint(n(1), splinter())]),
        )],
        ..card(
            "Splintering Wind",
            cost(&[generic(2), g(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Sewers of Estark — {2}{B}{B}. Choose target creature. If it's attacking, it can't be blocked this turn. If it's
/// blocking, prevent all combat damage that would be dealt this combat by it and each creature it's blocking.
pub fn sewers_of_estark() -> CardDefinition {
    card(
        "Sewers of Estark",
        cost(&[generic(2), b(), b()]),
        CardType::Instant,
        targets(
            1,
            1,
            R::Creature,
            seq(vec![
                when(
                    Predicate::EntityMatches {
                        what: Selector::Target(0),
                        filter: R::IsAttacking,
                    },
                    grant_eot(Selector::Target(0), Keyword::Unblockable),
                ),
                when(
                    Predicate::EntityMatches {
                        what: Selector::Target(0),
                        filter: R::IsBlocking,
                    },
                    seq(vec![
                        Effect::PreventCombatDamageByTargetThisTurn {
                            target: Selector::CreaturesInCombatWith(arc(Selector::Target(0))),
                        },
                        Effect::PreventCombatDamageByTargetThisTurn {
                            target: Selector::Target(0),
                        },
                    ]),
                ),
            ]),
        ),
    )
}

/// Nissa's Encouragement — {4}{G}. Search your library and graveyard for a card named Forest, a card named
/// Brambleweft Behemoth, and a card named Nissa, Genesis Mage. Reveal those cards, put them into your hand, then
/// shuffle.
pub fn nissas_encouragement() -> CardDefinition {
    card(
        "Nissa's Encouragement",
        cost(&[generic(4), g()]),
        CardType::Sorcery,
        seq(["Forest", "Brambleweft Behemoth", "Nissa, Genesis Mage"]
            .into_iter()
            .map(|name| fetch(named(name)))
            .collect()),
    )
}

/// Journey for the Elixir — {2}{G}. Search your library and graveyard for a basic land card and a card named Jiang
/// Yanggu, reveal them, put them into your hand, then shuffle.
pub fn journey_for_the_elixir() -> CardDefinition {
    card(
        "Journey for the Elixir",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        seq(vec![fetch(R::IsBasicLand), fetch(named("Jiang Yanggu"))]),
    )
}

/// Coax from the Blind Eternities — {2}{U}. You may reveal an Eldrazi card you own from outside the game or choose
/// a face-up Eldrazi card you own in exile. Put that card into your hand.
pub fn coax_from_the_blind_eternities() -> CardDefinition {
    card(
        "Coax from the Blind Eternities",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::WishToHandOrFaceUpExile {
            filter: kind(CreatureType::Eldrazi),
        },
    )
}

/// North Wind Avatar — {2}{U}{U}{R} 5/5. Flying / When this creature enters, if you cast it, you may put a card you
/// own from outside the game into your hand.
pub fn north_wind_avatar() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb_if(
            Predicate::TriggerSourceEnteredByCast,
            Effect::WishToHand { filter: R::Any },
        )],
        ..creature(
            "North Wind Avatar",
            cost(&[generic(2), u(), u(), r()]),
            vec![
                CreatureType::Dragon,
                CreatureType::Spirit,
                CreatureType::Avatar,
            ],
            5,
            5,
        )
    }
}

/// Rageform — {2}{R}{R}. When this enchantment enters, it becomes an Aura with enchant creature. Manifest the top
/// card of your library and attach this enchantment to it. / Enchanted creature has double strike.
pub fn rageform() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ManifestTopAttachSource)],
        static_abilities: vec![stat(
            "Enchanted creature has double strike.",
            StaticEffect::GrantKeyword {
                applies_to: enchanted(),
                keyword: Keyword::DoubleStrike,
            },
        )],
        ..card(
            "Rageform",
            cost(&[generic(2), r(), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Rock Hydra — {X}{R}{R} 0/0. This creature enters with X +1/+1 counters on it. / For each 1 damage that would be
/// dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from it and prevent that 1
/// damage. / {R}: Prevent the next 1 damage that would be dealt to this creature this turn. / {R}{R}{R}: Put a
/// +1/+1 counter on this creature. Activate only during your upkeep.
pub fn rock_hydra() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[r()]), shield(Selector::This, 1)),
            only_if(
                Predicate::All(vec![
                    your_turn(),
                    Predicate::CurrentStepIs(TurnStep::Upkeep),
                ]),
                act(cost(&[r(), r(), r()]), grow(Selector::This, 1)),
            ),
        ],
        static_abilities: vec![stat(
            "For each 1 damage that would be dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from it and prevent that 1 damage.",
            StaticEffect::PreventDamageByRemovingCounters {
                kind: CounterType::PlusOnePlusOne,
                single: false,
                even_without: false,
                deal_removed: false,
                or_sacrifice: false,
            },
        )],
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::XFromCost)),
        ..creature(
            "Rock Hydra",
            cost(&[x(), r(), r()]),
            vec![CreatureType::Hydra],
            0,
            0,
        )
    }
}

/// "You may play the exiled card without paying its mana cost" — a hideaway payoff.
fn play_hidden() -> Effect {
    may(
        "Play the hidden card free?",
        seq(vec![
            Effect::PlayLandAmongNow {
                what: Selector::CardExiledWithSource,
            },
            Effect::CastWithoutPayingImmediate {
                what: Selector::CardExiledWithSource,
                source_zone: Zone::Exile,
                exile_after: false,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: false,
            },
        ]),
    )
}

/// `who` picks four of `lands` to destroy (all of them, if fewer).
fn pick_four(lands: Selector, who: PlayerRef) -> Effect {
    Effect::ChooseSomeAmong {
        what: lands,
        chooser: who,
        count: n(4),
        up_to: false,
        chosen: Box::new(destroy(Selector::SeparatedPile { chosen: true })),
        other: Box::new(Effect::Noop),
    }
}

fn blue_or_black() -> R {
    color(Color::Blue).or(color(Color::Black))
}

/// Before the active player's attackers are declared.
fn before_attackers() -> Predicate {
    Predicate::Any(
        [
            TurnStep::Untap,
            TurnStep::Upkeep,
            TurnStep::Draw,
            TurnStep::PreCombatMain,
            TurnStep::BeginCombat,
        ]
        .map(Predicate::CurrentStepIs)
        .to_vec(),
    )
}

fn aimed() -> R {
    R::WithCounter(CounterType::Aim).and(R::ControlledByYou.negate())
}

/// "For each {c}{c} spent to cast it".
fn pairs(c: Color) -> Value {
    Value::DivDown(arc(Value::SourceCastManaOfColor(c)), 2)
}

/// "An opponent chooses one": their pick, carried out by the spell's controller.
fn opponent_picks(options: Vec<(&str, Effect)>) -> Effect {
    Effect::ChooseOpponentLedBy {
        lead: PlayerRef::HostileOpponent,
        then: Box::new(Effect::PlayerChoosesOne {
            who: PlayerRef::ChosenPlayerOfSource,
            options: options
                .into_iter()
                .map(|(label, effect)| {
                    let who = PlayerRef::ControllerOf(arc(Selector::This));
                    VoteOption::new(
                        label,
                        Effect::AsPlayer {
                            who,
                            body: Box::new(effect),
                        },
                    )
                })
                .collect(),
        }),
    }
}

/// The dead creature's mana value, as it last was.
fn dead_mv() -> Value {
    Value::ManaValueOf(arc(Selector::TriggerSource))
}

/// "Any player may activate this ability."
fn anyone(ability: ActivatedAbility) -> ActivatedAbility {
    ActivatedAbility {
        any_player: true,
        ..ability
    }
}

fn set_life(to: i32) -> Effect {
    Effect::SetLifeTotal {
        who: Selector::You,
        amount: n(to),
    }
}

/// "You choose a [filter] card from it. That player puts it into their library" at `pos`.
fn hand_pick(filter: R, pos: LibraryPosition) -> Effect {
    choose_one_then(
        Selector::CardsInZone {
            who: PlayerRef::Target(0),
            zone: Zone::Hand,
            filter,
        },
        PlayerRef::You,
        Effect::Move {
            what: chosen_one(),
            to: ZoneDest::Library {
                who: PlayerRef::OwnerOfMoved,
                pos,
            },
        },
    )
}

/// Splintering Wind's token: flying, cumulative upkeep {G}, and a parting shot at its own side.
fn splinter() -> TokenDefinition {
    TokenDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[g()]))),
        ],
        triggered_abilities: vec![on_self(
            EventKind::PermanentLeavesBattlefield,
            seq(vec![
                dmg(Selector::You, n(1)),
                dmg(each(yours(R::Creature)), n(1)),
            ]),
        )],
        ..token(
            "Splinter",
            1,
            1,
            vec![Color::Green],
            vec![CreatureType::Splinter],
        )
    }
}

/// "Search your library and graveyard for a [card], put it into your hand."
fn fetch(filter: R) -> Effect {
    Effect::SearchZones {
        who: PlayerRef::You,
        zones: vec![Zone::Library, Zone::Graveyard],
        library_optional: false,
        filter,
        to: ZoneDest::Hand(PlayerRef::You),
    }
}
