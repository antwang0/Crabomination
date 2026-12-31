//! Commander-legal cards past EDHREC rank 27,500: odder clocks, tides, transformers and old combat riders.
//! Tests in `tests/recent_b/cmdr_dec23_b.rs`.

use super::cmdr_kit::{
    act, arc, aura, base_pt, buried, card, cartouche_return, color, control, counters_on, creature,
    cycled, depletion_land, desert_near, destroy, discards, dmg, each, enchanted, end_of_combat,
    end_step, equipment, etb_if, filtered, gain, gain_by, grant_eot, grow, has_walker, hedge,
    host_upkeep, how_many, kind, lose, may, may_find, may_pay, mimic, mint, n, named, next_upkeep,
    not, on, on_self, on_top, only_if, player, pump, pump_by, put, sac_act, self_if, seq, shed,
    shield, stat, subject, tap_act, target_player, targets, tgt, theirs, to_hand, token,
    transforms, turned_up, turns_into, untap, up_to, upkeep, upkeep_toll, when, when_attacked,
    you_cast, your_turn, your_turn_before_attackers, yours,
};
use crate::card::{
    ActivatedAbility, AdditionalCastCost, AlternativeCost, ArtifactSubtype, CardDefinition,
    CardType, CounterType, CreatureType, CumulativeUpkeepCost, DynamicPt, EnchantmentSubtype,
    EquipBonus, EventKind, EventScope, ExileReturnZone, Keyword, LandType, MayPlayDuration,
    PlaneswalkerSubtype, SelectionRequirement as R, StateTriggeredAbility, Subtypes, Supertype,
    TokenDefinition, Zone,
};
use crate::effect::shortcut::{
    blocked_by_each, blocks, choose_one_then, chosen_one, dragon_as_cast, draw, enlist, etb,
    intervening_if, on_attack, on_cast, on_dies, on_target_opponent, on_unblocked, target_any,
    token_copy_of, trade_damage, werewolf_day_transform, werewolf_night_transform,
};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, KeywordAct, ManaPayload, PlayerRef, Predicate, Selector,
    StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{
    Color, SpendRestriction, b, cost, g, generic, hybrid, phyrexian, r, snow_mana, u, w, x,
};

/// Scarab of the Unseen — {2}. {T}, Sacrifice this artifact: Return all Auras attached to target permanent you own
/// to their owners' hands. Draw a card at the beginning of the next turn's upkeep.
pub fn scarab_of_the_unseen() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..sac_act(
                cost(&[]),
                seq(vec![
                    Effect::Move {
                        what: Selector::MatchingAmong {
                            inner: arc(Selector::AttachedToMe(arc(tgt(
                                R::Permanent.and(R::OwnedByYou)
                            )))),
                            filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Aura),
                        },
                        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                    },
                    next_upkeep(draw(1)),
                ]),
            )
        }],
        ..card(
            "Scarab of the Unseen",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Krovikan Horror — {3}{B} 2/2. At the beginning of the end step, if this card is in your graveyard with a
/// creature card directly above it, you may return this card to your hand. / {1}, Sacrifice a creature: This
/// creature deals 1 damage to any target.
pub fn krovikan_horror() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::StepBegins(TurnStep::End),
                EventScope::FromYourGraveyardAnyPlayer,
                may(
                    "Return Krovikan Horror to your hand?",
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                ),
            ),
            Predicate::CardsAboveSourceInGraveyard {
                filter: R::Creature,
                at_least: 1,
                adjacent: true,
            },
        )],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            sac_other_may_be_source: true,
            ..act(cost(&[generic(1)]), dmg(target_any(), n(1)))
        }],
        ..creature(
            "Krovikan Horror",
            cost(&[generic(3), b()]),
            vec![CreatureType::Horror, CreatureType::Spirit],
            2,
            2,
        )
    }
}

/// Nether Shadow — {B}{B} 1/1. Haste / At the beginning of your upkeep, if this card is in your graveyard with
/// three or more creature cards above it, you may put this card onto the battlefield.
pub fn nether_shadow() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![filtered(
            on(
                EventKind::StepBegins(TurnStep::Upkeep),
                EventScope::FromYourGraveyard,
                may(
                    "Put Nether Shadow onto the battlefield?",
                    Effect::ReturnSelf,
                ),
            ),
            Predicate::CardsAboveSourceInGraveyard {
                filter: R::Creature,
                at_least: 3,
                adjacent: false,
            },
        )],
        ..creature(
            "Nether Shadow",
            cost(&[b(), b()]),
            vec![CreatureType::Spirit],
            1,
            1,
        )
    }
}

/// Ashen Ghoul — {3}{B} 3/1. Haste / {B}: Return this card from your graveyard to the battlefield. Activate only
/// during your upkeep and only if three or more creature cards are above this card.
pub fn ashen_ghoul() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            ..only_if(
                Predicate::All(vec![
                    your_turn(),
                    Predicate::CurrentStepIs(TurnStep::Upkeep),
                    Predicate::CardsAboveSourceInGraveyard {
                        filter: R::Creature,
                        at_least: 3,
                        adjacent: false,
                    },
                ]),
                act(cost(&[b()]), Effect::ReturnSelf),
            )
        }],
        ..creature(
            "Ashen Ghoul",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie],
            3,
            1,
        )
    }
}

/// Death Spark — {R}. Death Spark deals 1 damage to any target. / At the beginning of your upkeep, if this card is
/// in your graveyard with a creature card directly above it, you may pay {1}. If you do, return this card to your
/// hand.
pub fn death_spark() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::StepBegins(TurnStep::Upkeep),
                EventScope::FromYourGraveyard,
                may_pay(
                    "Pay {1} to return Death Spark to your hand?",
                    cost(&[generic(1)]),
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                ),
            ),
            Predicate::CardsAboveSourceInGraveyard {
                filter: R::Creature,
                at_least: 1,
                adjacent: true,
            },
        )],
        ..card(
            "Death Spark",
            cost(&[r()]),
            CardType::Instant,
            dmg(target_any(), n(1)),
        )
    }
}

/// Breath of Dreams — {2}{U}{U}. Cumulative upkeep {U} / Green creatures have "Cumulative upkeep {1}."
pub fn breath_of_dreams() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[u()],
        )))],
        static_abilities: vec![stat(
            "Green creatures have \"Cumulative upkeep {1}.\"",
            StaticEffect::GrantKeyword {
                applies_to: each(R::Creature.and(color(Color::Green))),
                keyword: Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(1)]))),
            },
        )],
        ..card(
            "Breath of Dreams",
            cost(&[generic(2), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Scars of the Veteran — {4}{W}. You may exile a white card from your hand rather than pay this spell's mana cost.
/// / Prevent the next 7 damage that would be dealt to any target this turn. If it's a creature, put a +0/+1 counter
/// on it for each 1 damage prevented this way at the beginning of the next end step.
pub fn scars_of_the_veteran() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(AlternativeCost {
            exile_filter: Some(color(Color::White)),
            ..Default::default()
        }),
        ..card(
            "Scars of the Veteran",
            cost(&[generic(4), w()]),
            CardType::Instant,
            Effect::PreventNextDamageWithCounters {
                target: target_any(),
                amount: n(7),
                counter: Some(CounterType::PlusZeroPlusOne),
                at_end_step: true,
            },
        )
    }
}

/// Goblin Kites — {1}{R}. {R}: Target creature you control with toughness 2 or less gains flying until end of turn.
/// Flip a coin at the beginning of the next end step. If you lose the flip, sacrifice that creature.
pub fn goblin_kites() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[r()]),
            seq(vec![
                grant_eot(
                    tgt(yours(R::Creature.and(R::ToughnessAtMost(2)))),
                    Keyword::Flying,
                ),
                Effect::DelayUntil {
                    kind: DelayedTriggerKind::NextEndStep,
                    body: Box::new(Effect::FlipCoin {
                        count: n(1),
                        on_heads: Box::new(Effect::Noop),
                        on_tails: Box::new(Effect::SacrificePermanent {
                            what: Selector::Target(0),
                        }),
                    }),
                },
            ]),
        )],
        ..card(
            "Goblin Kites",
            cost(&[generic(1), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Mana Skimmer — {3}{B} 2/2. Flying / Whenever this creature deals damage to a player, tap target land that player
/// controls. That land doesn't untap during its controller's next untap step.
pub fn mana_skimmer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_self(
            EventKind::DealsDamageToPlayer,
            seq(vec![
                Effect::Tap {
                    what: tgt(R::Land.and(R::ControlledByTriggerPlayer)),
                },
                Effect::SkipNextUntap {
                    what: Selector::Target(0),
                },
            ]),
        )],
        ..creature(
            "Mana Skimmer",
            cost(&[generic(3), b()]),
            vec![CreatureType::Leech],
            2,
            2,
        )
    }
}

/// Canker Abomination — {2}{B/G}{B/G} 6/6. As this creature enters, choose an opponent. This creature enters with a
/// -1/-1 counter on it for each creature that player controls.
pub fn canker_abomination() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(seq(vec![
            Effect::ChoosePlayerForSource { opponent: true },
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::MinusOneMinusOne,
                amount: Value::PermanentCountControlledByMatching(
                    PlayerRef::ChosenPlayerOfSource,
                    R::Creature,
                ),
            },
        ])),
        ..creature(
            "Canker Abomination",
            cost(&[
                generic(2),
                hybrid(Color::Black, Color::Green),
                hybrid(Color::Black, Color::Green),
            ]),
            vec![CreatureType::Treefolk, CreatureType::Horror],
            6,
            6,
        )
    }
}

/// Memory Theft — {2}{B}. Target opponent reveals their hand. You choose a nonland card from it. That player
/// discards that card. You may put a card that has an Adventure that player owns from exile into that player's
/// graveyard.
pub fn memory_theft() -> CardDefinition {
    card(
        "Memory Theft",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            Effect::DiscardChosen {
                from: player(PlayerRef::Target(0)),
                count: n(1),
                filter: R::Nonland,
            },
            Effect::MoveChosen {
                from: Selector::CardsInZone {
                    who: PlayerRef::Target(0),
                    zone: Zone::Exile,
                    filter: R::HasAdventure,
                },
                filter: None,
                count: n(1),
                up_to: true,
                to: ZoneDest::Graveyard,
            },
        ])),
    )
}

/// Whip Vine — {2}{G} 1/4. Defender; reach / You may choose not to untap this creature during your untap step. /
/// {T}: Tap target creature with flying blocked by this creature. That creature doesn't untap during its
/// controller's untap step for as long as this creature remains tapped.
pub fn whip_vine() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Defender,
            Keyword::Reach,
            Keyword::MayChooseNotToUntap,
        ],
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::TapAndUntapLock {
                what: tgt(R::Creature
                    .and(R::HasKeyword(Keyword::Flying))
                    .and(R::BlockingOrBlockedBySource)),
            },
        )],
        ..creature(
            "Whip Vine",
            cost(&[generic(2), g()]),
            vec![CreatureType::Plant, CreatureType::Wall],
            1,
            4,
        )
    }
}

/// Friendly Fire — {3}{R}. Target creature's controller reveals a card at random from their hand. Friendly Fire
/// deals damage to that creature and that player equal to the revealed card's mana value.
pub fn friendly_fire() -> CardDefinition {
    card(
        "Friendly Fire",
        cost(&[generic(3), r()]),
        CardType::Instant,
        seq(vec![
            Effect::RevealRandomFromHand {
                who: player(PlayerRef::ControllerOf(arc(tgt(R::Creature)))),
            },
            dmg(
                Selector::Both(
                    arc(Selector::Target(0)),
                    arc(player(PlayerRef::ControllerOf(arc(Selector::Target(0))))),
                ),
                Value::LastRevealedManaValue,
            ),
        ]),
    )
}

/// Sinking Feeling — {2}{U}. Enchant creature / Enchanted creature doesn't untap during its controller's untap
/// step. / Enchanted creature has "{1}, Put a -1/-1 counter on this creature: Untap this creature."
pub fn sinking_feeling() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap {
                applies_to: enchanted(),
            },
        )],
        ..aura(
            "Sinking Feeling",
            cost(&[generic(2), u()]),
            R::Creature,
            EquipBonus {
                activated_abilities: vec![ActivatedAbility {
                    add_counter_cost: Some((CounterType::MinusOneMinusOne, 1)),
                    ..act(cost(&[generic(1)]), untap(Selector::This))
                }],
                ..Default::default()
            },
        )
    }
}

/// Flesh Allergy — {2}{B}{B}. As an additional cost to cast this spell, sacrifice a creature. / Destroy target
/// creature. Its controller loses life equal to the number of creatures that died this turn.
pub fn flesh_allergy() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::SacrificePermanent {
            filter: R::Creature,
            count: 1,
        }],
        ..card(
            "Flesh Allergy",
            cost(&[generic(2), b(), b()]),
            CardType::Sorcery,
            seq(vec![
                destroy(tgt(R::Creature)),
                Effect::LoseLife {
                    who: player(PlayerRef::ControllerOf(arc(Selector::Target(0)))),
                    amount: Value::CreaturesDiedThisTurnTotal,
                },
            ]),
        )
    }
}

/// Toil to Renown — {1}{G}. You gain 1 life for each tapped artifact, creature, and land you control.
pub fn toil_to_renown() -> CardDefinition {
    card(
        "Toil to Renown",
        cost(&[generic(1), g()]),
        CardType::Sorcery,
        gain_by(how_many(
            yours(R::Artifact.or(R::Creature).or(R::Land)).and(R::Tapped),
        )),
    )
}

/// Swordsworn Cavalier — {1}{W} 3/1. This creature has first strike as long as another Knight entered the
/// battlefield under your control this turn.
pub fn swordsworn_cavalier() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature has first strike as long as another Knight entered the battlefield under your control this turn.",
            self_if(
                Predicate::ValueAtLeast(
                    Value::OtherCreaturesOfTypeEnteredThisTurn(CreatureType::Knight),
                    n(1),
                ),
                0,
                0,
                vec![Keyword::FirstStrike],
            ),
        )],
        ..creature(
            "Swordsworn Cavalier",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            3,
            1,
        )
    }
}

/// Silburlind Snapper — {5}{U} 6/6. This creature can't attack unless you've cast a noncreature spell this turn.
pub fn silburlind_snapper() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature can't attack unless you've cast a noncreature spell this turn.",
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword: Keyword::CantAttack,
                condition: not(Predicate::NoncreatureSpellsCastThisTurnAtLeast {
                    who: PlayerRef::You,
                    at_least: n(1),
                }),
            },
        )],
        ..creature(
            "Silburlind Snapper",
            cost(&[generic(5), u()]),
            vec![CreatureType::Turtle],
            6,
            6,
        )
    }
}

/// Deep-Sea Terror — {4}{U}{U} 6/6. This creature can't attack unless there are seven or more cards in your
/// graveyard.
pub fn deep_sea_terror() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature can't attack unless there are seven or more cards in your graveyard.",
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword: Keyword::CantAttack,
                condition: not(Predicate::ValueAtLeast(
                    Value::GraveyardSizeOf(PlayerRef::You),
                    n(7),
                )),
            },
        )],
        ..creature(
            "Deep-Sea Terror",
            cost(&[generic(4), u(), u()]),
            vec![CreatureType::Serpent],
            6,
            6,
        )
    }
}

/// Soldevi Machinist — {1}{U} 1/1. {T}: Add {C}{C}. Spend this mana only to activate abilities of artifacts.
pub fn soldevi_machinist() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::Colorless(n(2))),
                    SpendRestriction::ArtifactAbilitiesOnly,
                ),
            },
        )],
        ..creature(
            "Soldevi Machinist",
            cost(&[generic(1), u()]),
            vec![
                CreatureType::Human,
                CreatureType::Wizard,
                CreatureType::Artificer,
            ],
            1,
            1,
        )
    }
}

/// Caribou Range — {2}{W}{W}. Enchant land you control / Enchanted land has "{W}{W}, {T}: Create a 0/1 white
/// Caribou creature token." / Sacrifice a Caribou token: You gain 1 life.
pub fn caribou_range() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::IsToken.and(kind(CreatureType::Caribou)), 1)),
            ..act(cost(&[]), gain(1))
        }],
        ..aura(
            "Caribou Range",
            cost(&[generic(2), w(), w()]),
            R::Land.and(R::ControlledByYou),
            EquipBonus {
                activated_abilities: vec![tap_act(
                    cost(&[w(), w()]),
                    mint(
                        n(1),
                        token(
                            "Caribou",
                            0,
                            1,
                            vec![Color::White],
                            vec![CreatureType::Caribou],
                        ),
                    ),
                )],
                ..Default::default()
            },
        )
    }
}

/// Druid of Horns — {3}{G} 2/3. Whenever you cast an Aura spell that targets this creature, create a 3/3 green
/// Beast creature token.
pub fn druid_of_horns() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::YourControl,
                mint(
                    n(1),
                    token("Beast", 3, 3, vec![Color::Green], vec![CreatureType::Beast]),
                ),
            ),
            Predicate::All(vec![
                Predicate::CastSpellMatches(R::HasEnchantmentSubtype(EnchantmentSubtype::Aura)),
                Predicate::CastSpellTargetsSource,
            ]),
        )],
        ..creature(
            "Druid of Horns",
            cost(&[generic(3), g()]),
            vec![CreatureType::Human, CreatureType::Druid],
            2,
            3,
        )
    }
}

/// Vodalian Mindsinger — {1}{U}{U} 2/2. Kicker {1}{R} and/or {1}{G} / This creature enters with two +1/+1 counters
/// on it for each time it was kicked. / When this creature enters, gain control of target creature with power less
/// than this creature's power for as long as you control this creature.
pub fn vodalian_mindsinger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainControlWhileYouControlSource {
            what: tgt(R::Creature.and(R::PowerLessThanSource)),
        })],
        kicker_options: vec![cost(&[generic(1), r()]), cost(&[generic(1), g()])],
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::Times(arc(n(2)), arc(Value::TimesKicked)),
        )),
        ..creature(
            "Vodalian Mindsinger",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Magus of the Scroll — {R} 1/1. {3}, {T}: Choose a card name, then reveal a card at random from your hand. If
/// that card has the chosen name, this creature deals 2 damage to any target.
pub fn magus_of_the_scroll() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(3)]),
            seq(vec![
                Effect::NameCard {
                    what: Selector::This,
                    restrict_to: None,
                },
                Effect::RevealRandomFromHand { who: Selector::You },
                when(
                    Predicate::EntityMatchesAny {
                        what: Selector::LastRevealedCard,
                        filter: R::NamedBySource,
                    },
                    dmg(target_any(), n(2)),
                ),
            ]),
        )],
        ..creature(
            "Magus of the Scroll",
            cost(&[r()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Barkweave Crusher — {3}{G} 2/5. Enlist
pub fn barkweave_crusher() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enlist()],
        ..creature(
            "Barkweave Crusher",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            2,
            5,
        )
    }
}

/// Selkie Hedge-Mage — {2}{G/U} 2/2. When this creature enters, if you control two or more Forests, you may gain 3
/// life. / When this creature enters, if you control two or more Islands, you may return target tapped creature to
/// its owner's hand.
pub fn selkie_hedge_mage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            hedge(LandType::Forest, "Gain 3 life?", gain(3)),
            hedge(
                LandType::Island,
                "Return target tapped creature to its owner's hand?",
                to_hand(tgt(R::Creature.and(R::Tapped))),
            ),
        ],
        ..creature(
            "Selkie Hedge-Mage",
            cost(&[generic(2), hybrid(Color::Green, Color::Blue)]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Hag Hedge-Mage — {2}{B/G} 2/2. When this creature enters, if you control two or more Swamps, you may have target
/// player discard a card. / When this creature enters, if you control two or more Forests, you may put target card
/// from your graveyard on top of your library.
pub fn hag_hedge_mage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            hedge(
                LandType::Swamp,
                "Have target player discard a card?",
                discards(tgt(R::Player), 1, false),
            ),
            hedge(
                LandType::Forest,
                "Put target card from your graveyard on top of your library?",
                on_top(tgt(R::InYourGraveyard)),
            ),
        ],
        ..creature(
            "Hag Hedge-Mage",
            cost(&[generic(2), hybrid(Color::Black, Color::Green)]),
            vec![CreatureType::Hag, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Noggle Hedge-Mage — {2}{U/R} 2/2. When this creature enters, if you control two or more Islands, you may tap two
/// target permanents. / When this creature enters, if you control two or more Mountains, you may have this creature
/// deal 2 damage to target player or planeswalker.
pub fn noggle_hedge_mage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            hedge(
                LandType::Island,
                "Tap two target permanents?",
                targets(
                    2,
                    2,
                    R::Permanent,
                    Effect::Tap {
                        what: Selector::Target(0),
                    },
                ),
            ),
            hedge(
                LandType::Mountain,
                "Deal 2 damage to target player or planeswalker?",
                dmg(tgt(R::Player.or(R::Planeswalker)), n(2)),
            ),
        ],
        ..creature(
            "Noggle Hedge-Mage",
            cost(&[generic(2), hybrid(Color::Blue, Color::Red)]),
            vec![CreatureType::Noggle, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Spike Tiller — {3}{G}{G} 0/0. This creature enters with three +1/+1 counters on it. / {2}, Remove a +1/+1
/// counter from this creature: Put a +1/+1 counter on target creature. / {2}, Remove a +1/+1 counter from this
/// creature: Target land becomes a 2/2 creature that's still a land. Put a +1/+1 counter on it.
pub fn spike_tiller() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::PlusOnePlusOne, 1)),
                ..act(cost(&[generic(2)]), grow(tgt(R::Creature), 1))
            },
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::PlusOnePlusOne, 1)),
                ..act(
                    cost(&[generic(2)]),
                    seq(vec![
                        Effect::BecomeCreature {
                            what: tgt(R::Land),
                            power: n(2),
                            toughness: n(2),
                            creature_types: vec![],
                            keywords: vec![],
                            duration: Duration::Permanent,
                        },
                        grow(Selector::Target(0), 1),
                    ]),
                )
            },
        ],
        enters_with_counters: Some((CounterType::PlusOnePlusOne, n(3))),
        ..creature(
            "Spike Tiller",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Spike],
            0,
            0,
        )
    }
}

/// Tornado — {4}{G}. Cumulative upkeep {G} / {2}{G}, Pay 3 life for each velocity counter on this enchantment:
/// Destroy target permanent and put a velocity counter on this enchantment. Activate only once each turn.
pub fn tornado() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[g()],
        )))],
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            life_cost_value: Some(Value::Times(
                arc(n(3)),
                arc(counters_on(Selector::This, CounterType::Velocity)),
            )),
            ..act(
                cost(&[generic(2), g()]),
                seq(vec![
                    destroy(tgt(R::Permanent)),
                    put(Selector::This, CounterType::Velocity, 1),
                ]),
            )
        }],
        ..card(
            "Tornado",
            cost(&[generic(4), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Daredevil Dragster — {3} 4/4. At end of combat, if this Vehicle attacked or blocked this combat, put a velocity
/// counter on it. Then if it has two or more velocity counters on it, sacrifice it and draw two cards. / Crew 2
pub fn daredevil_dragster() -> CardDefinition {
    let velocity = Value::CountersOn { what: arc(Selector::This), kind: CounterType::Velocity };
    // Gone with two counters on it, it still pays out.
    let crash = seq(vec![
        when(Predicate::SourceOnBattlefield, put(Selector::This, CounterType::Velocity, 1)),
        when(Predicate::ValueAtLeast(velocity, n(2)), seq(vec![Effect::SacrificeSource, draw(2)])),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Crew(2)],
        triggered_abilities: vec![super::cmdr_kit::fought_this_combat(crash)],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        power: 4,
        toughness: 4,
        ..card(
            "Daredevil Dragster",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Living Artifact — {G}. Enchant artifact / Whenever you're dealt damage, put that many vitality counters on this
/// Aura. / At the beginning of your upkeep, you may remove a vitality counter from this Aura. If you do, you gain 1
/// life.
pub fn living_artifact() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on(
                EventKind::PlayerDamaged,
                EventScope::YourControl,
                Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::Vitality,
                    amount: Value::TriggerEventAmount,
                },
            ),
            upkeep(when(
                Predicate::SourceHasCountersAtLeast {
                    counter: CounterType::Vitality,
                    n: 1,
                },
                may(
                    "Remove a vitality counter to gain 1 life?",
                    seq(vec![
                        shed(Selector::This, CounterType::Vitality, 1),
                        gain(1),
                    ]),
                ),
            )),
        ],
        ..aura(
            "Living Artifact",
            cost(&[g()]),
            R::Artifact,
            EquipBonus::default(),
        )
    }
}

/// Crowd of Cinders — {3}{B} */*. Fear / Crowd of Cinders's power and toughness are each equal to the number of
/// black permanents you control.
pub fn crowd_of_cinders() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Fear],
        dynamic_pt: Some(DynamicPt::PermanentsControlledMatching {
            base_p: 0,
            base_t: 0,
            filter: arc(color(Color::Black)),
        }),
        ..creature(
            "Crowd of Cinders",
            cost(&[generic(3), b()]),
            vec![CreatureType::Elemental],
            0,
            0,
        )
    }
}

/// Soulsurge Elemental — {3}{R} */1. First strike / Soulsurge Elemental's power is equal to the number of creatures
/// you control.
pub fn soulsurge_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        dynamic_pt: Some(DynamicPt::CreaturesControlledPower {
            base_p: 0,
            base_t: 1,
        }),
        ..creature(
            "Soulsurge Elemental",
            cost(&[generic(3), r()]),
            vec![CreatureType::Elemental],
            0,
            1,
        )
    }
}

/// Matca Rioters — {2}{G} */*. Domain — Matca Rioters's power and toughness are each equal to the number of basic
/// land types among lands you control.
pub fn matca_rioters() -> CardDefinition {
    CardDefinition {
        dynamic_pt: Some(DynamicPt::DomainCount),
        ..creature(
            "Matca Rioters",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            0,
            0,
        )
    }
}

/// Aven Trailblazer — {2}{W} 2/*. Flying / Domain — Aven Trailblazer's toughness is equal to the number of basic
/// land types among lands you control.
pub fn aven_trailblazer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "Domain — Aven Trailblazer's toughness is equal to the number of basic land types among lands you control.",
            StaticEffect::SelfBasePtFromValue {
                power: n(2),
                toughness: Value::DomainCount(PlayerRef::You),
            },
        )],
        ..creature(
            "Aven Trailblazer",
            cost(&[generic(2), w()]),
            vec![CreatureType::Bird, CreatureType::Soldier],
            2,
            0,
        )
    }
}

/// Umbra Stalker — {4}{B}{B}{B} */*. Chroma — Umbra Stalker's power and toughness are each equal to the number of
/// black mana symbols in the mana costs of cards in your graveyard.
pub fn umbra_stalker() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Chroma — Umbra Stalker's power and toughness are each equal to the number of black mana symbols in the mana costs of cards in your graveyard.",
            StaticEffect::SelfBasePtFromValue {
                power: Value::ManaSymbolsIn {
                    what: arc(Selector::CardsInZone {
                        who: PlayerRef::You,
                        zone: Zone::Graveyard,
                        filter: R::Any,
                    }),
                    color: Color::Black,
                },
                toughness: Value::ManaSymbolsIn {
                    what: arc(Selector::CardsInZone {
                        who: PlayerRef::You,
                        zone: Zone::Graveyard,
                        filter: R::Any,
                    }),
                    color: Color::Black,
                },
            },
        )],
        ..creature(
            "Umbra Stalker",
            cost(&[generic(4), b(), b(), b()]),
            vec![CreatureType::Elemental],
            0,
            0,
        )
    }
}

/// Chaotic Backlash — {4}{R}. Chaotic Backlash deals damage to target player equal to twice the number of white
/// and/or blue permanents they control.
pub fn chaotic_backlash() -> CardDefinition {
    card(
        "Chaotic Backlash",
        cost(&[generic(4), r()]),
        CardType::Instant,
        target_player(
            R::Player,
            dmg(
                player(PlayerRef::Target(0)),
                Value::Times(
                    arc(n(2)),
                    arc(Value::PermanentCountControlledByMatching(
                        PlayerRef::Target(0),
                        color(Color::White).or(color(Color::Blue)),
                    )),
                ),
            ),
        ),
    )
}

/// Reaper of Flight Moonsilver — {3}{W}{W} 3/3. Flying / Delirium — Sacrifice another creature: This creature gets
/// +2/+1 until end of turn. Activate only if there are four or more card types among cards in your graveyard.
pub fn reaper_of_flight_moonsilver() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            ..only_if(
                Predicate::DeliriumActive {
                    who: PlayerRef::You,
                },
                act(cost(&[]), pump(Selector::This, 2, 1)),
            )
        }],
        ..creature(
            "Reaper of Flight Moonsilver",
            cost(&[generic(3), w(), w()]),
            vec![CreatureType::Angel],
            3,
            3,
        )
    }
}

/// Cragganwick Cremator — {2}{R}{R} 5/4. When this creature enters, discard a card at random. If you discard a
/// creature card this way, this creature deals damage equal to that card's power to target player or planeswalker.
pub fn cragganwick_cremator() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            discards(Selector::You, 1, true),
            when(
                Predicate::SelectorExists(Selector::DiscardedThisResolution {
                    filter: R::Creature,
                }),
                dmg(
                    tgt(R::Player.or(R::Planeswalker)),
                    Value::PowerOf(arc(Selector::DiscardedThisResolution {
                        filter: R::Creature,
                    })),
                ),
            ),
        ]))],
        ..creature(
            "Cragganwick Cremator",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Giant, CreatureType::Shaman],
            5,
            4,
        )
    }
}

/// Ember Gale — {3}{R}. Creatures target player controls can't block this turn. Ember Gale deals 1 damage to each
/// white and/or blue creature that player controls.
pub fn ember_gale() -> CardDefinition {
    card(
        "Ember Gale",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        target_player(
            R::Player,
            seq(vec![
                // Later arrivals too (ruling).
                Effect::AsPlayer {
                    who: PlayerRef::Target(0),
                    body: Box::new(Effect::MatchingCantBlockThisTurn { filter: yours(R::Creature), live: true }),
                },
                dmg(
                    Selector::ControlledBy {
                        who: PlayerRef::Target(0),
                        filter: R::Creature.and(color(Color::White).or(color(Color::Blue))),
                    },
                    n(1),
                ),
            ]),
        ),
    )
}

/// Form of the Dinosaur — {4}{R}{R}. When this enchantment enters, your life total becomes 15. / At the beginning
/// of your upkeep, this enchantment deals 15 damage to target creature an opponent controls and that creature deals
/// damage equal to its power to you.
pub fn form_of_the_dinosaur() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::SetLifeTotal {
                who: Selector::You,
                amount: n(15),
            }),
            upkeep(seq(vec![
                dmg(tgt(theirs(R::Creature)), n(15)),
                Effect::DealDamageEqualToPower {
                    source: Selector::Target(0),
                    target: Selector::You,
                },
            ])),
        ],
        ..card(
            "Form of the Dinosaur",
            cost(&[generic(4), r(), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Spectral Force — {3}{G}{G} 8/8. Trample / Whenever this creature attacks, if defending player controls no black
/// permanents, it doesn't untap during your next untap step.
pub fn spectral_force() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(when(
            not(Predicate::SelectorExists(each(
                color(Color::Black).and(R::ControlledByDefendingPlayer),
            ))),
            Effect::SkipNextUntap {
                what: Selector::This,
            },
        ))],
        ..creature(
            "Spectral Force",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Elemental, CreatureType::Spirit],
            8,
            8,
        )
    }
}

/// Guerrilla Tactics — {1}{R}. Guerrilla Tactics deals 2 damage to any target. / When a spell or ability an
/// opponent controls causes you to discard this card, it deals 4 damage to any target.
pub fn guerrilla_tactics() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::OpponentCausedYouToDiscard,
            dmg(target_any(), n(4)),
        )],
        ..card(
            "Guerrilla Tactics",
            cost(&[generic(1), r()]),
            CardType::Instant,
            dmg(target_any(), n(2)),
        )
    }
}

/// Quagnoth — {5}{G} 4/5. Split second / Shroud / When a spell or ability an opponent controls causes you to
/// discard this card, return it to your hand.
pub fn quagnoth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::SplitSecond, Keyword::Shroud],
        triggered_abilities: vec![on_self(
            EventKind::OpponentCausedYouToDiscard,
            Effect::Move {
                what: Selector::This,
                to: ZoneDest::Hand(PlayerRef::You),
            },
        )],
        ..creature(
            "Quagnoth",
            cost(&[generic(5), g()]),
            vec![CreatureType::Beast],
            4,
            5,
        )
    }
}

/// Graveyard Shovel — {2}. {2}, {T}: Target player exiles a card from their graveyard. If it's a creature card, you
/// gain 2 life.
pub fn graveyard_shovel() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(2)]),
            target_player(
                R::Player,
                seq(vec![
                    Effect::PlayerChoosesFromGraveyard {
                        who: PlayerRef::Target(0),
                        filter: R::Any,
                        to: ZoneDest::Exile,
                    },
                    when(
                        Predicate::SelectorExists(Selector::ExiledThisResolution {
                            filter: R::Creature,
                        }),
                        gain(2),
                    ),
                ]),
            ),
        )],
        ..card(
            "Graveyard Shovel",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Thraben Sentry — {3}{W} 2/2. Vigilance / Whenever another creature you control dies, you may transform this
/// creature. // Thraben Militia — 5/4. Trample
pub fn thraben_sentry() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![filtered(
            on(
                EventKind::CreatureDied,
                EventScope::AnotherOfYours,
                may(
                    "Transform Thraben Sentry?",
                    Effect::Transform {
                        what: Selector::This,
                    },
                ),
            ),
            subject(R::Creature),
        )],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Trample],
            color_indicator: vec![Color::White],
            ..creature(
                "Thraben Militia",
                cost(&[]),
                vec![CreatureType::Human, CreatureType::Soldier],
                5,
                4,
            )
        })),
        ..creature(
            "Thraben Sentry",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Cloistered Youth — {1}{W} 1/1. At the beginning of your upkeep, you may transform this creature. // Unholy Fiend
/// — 3/3. At the beginning of your end step, you lose 1 life.
pub fn cloistered_youth() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(may(
            "Transform Cloistered Youth?",
            Effect::Transform {
                what: Selector::This,
            },
        ))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![end_step(lose(Selector::You, 1))],
            color_indicator: vec![Color::Black],
            ..creature("Unholy Fiend", cost(&[]), vec![CreatureType::Horror], 3, 3)
        })),
        ..creature(
            "Cloistered Youth",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human],
            1,
            1,
        )
    }
}

/// Order of the Mirror — {1}{U} 2/1. {3}{W/P}: Transform this creature. Activate only as a sorcery. // Order of the
/// Alabaster Host — 3/3. Whenever this creature becomes blocked by a creature, the blocking creature gets -1/-1
/// until end of turn.
pub fn order_of_the_mirror() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![transforms(cost(&[generic(3), phyrexian(Color::White)]))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![blocked_by_each(
                R::Creature,
                pump(Selector::TriggerSource, -1, -1),
            )],
            color_indicator: vec![Color::Blue, Color::White],
            ..creature(
                "Order of the Alabaster Host",
                cost(&[]),
                vec![CreatureType::Phyrexian, CreatureType::Knight],
                3,
                3,
            )
        })),
        ..creature(
            "Order of the Mirror",
            cost(&[generic(1), u()]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            1,
        )
    }
}

/// Harried Artisan — {2}{R} 2/3. Haste / {3}{W/P}: Transform this creature. Activate only as a sorcery. //
/// Phyrexian Skyflayer — 3/4. Flying, haste
pub fn harried_artisan() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        activated_abilities: vec![transforms(cost(&[generic(3), phyrexian(Color::White)]))],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Flying, Keyword::Haste],
            color_indicator: vec![Color::Red, Color::White],
            ..creature(
                "Phyrexian Skyflayer",
                cost(&[]),
                vec![CreatureType::Phyrexian, CreatureType::Artificer],
                3,
                4,
            )
        })),
        ..creature(
            "Harried Artisan",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            2,
            3,
        )
    }
}

/// Gnottvold Hermit — {3}{G} 4/4. {5}{U/P}: Transform this creature. Activate only as a sorcery. // Chrome Host
/// Hulk — 5/5. Whenever this creature attacks, up to one other target creature has base power and toughness 5/5
/// until end of turn.
pub fn gnottvold_hermit() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![transforms(cost(&[generic(5), phyrexian(Color::Blue)]))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![on_attack(Effect::OptionalTargets {
                min: 0,
                body: Box::new(base_pt(tgt(R::Creature.and(R::OtherThanSource)), 5, 5)),
            })],
            color_indicator: vec![Color::Green, Color::Blue],
            ..creature(
                "Chrome Host Hulk",
                cost(&[]),
                vec![CreatureType::Phyrexian, CreatureType::Troll],
                5,
                5,
            )
        })),
        ..creature(
            "Gnottvold Hermit",
            cost(&[generic(3), g()]),
            vec![CreatureType::Troll],
            4,
            4,
        )
    }
}

/// Solitary Hunter — {3}{G} 3/4. At the beginning of each upkeep, if no spells were cast last turn, transform this
/// creature. // One of the Pack — 5/6. At the beginning of each upkeep, if a player cast two or more spells last
/// turn, transform this creature.
pub fn solitary_hunter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![werewolf_day_transform()],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![werewolf_night_transform()],
            color_indicator: vec![Color::Green],
            ..creature(
                "One of the Pack",
                cost(&[]),
                vec![CreatureType::Werewolf],
                5,
                6,
            )
        })),
        ..creature(
            "Solitary Hunter",
            cost(&[generic(3), g()]),
            vec![
                CreatureType::Human,
                CreatureType::Warrior,
                CreatureType::Werewolf,
            ],
            3,
            4,
        )
    }
}

/// Convicted Killer — {2}{R} 2/2. At the beginning of each upkeep, if no spells were cast last turn, transform this
/// creature. // Branded Howler — 4/4. At the beginning of each upkeep, if a player cast two or more spells last
/// turn, transform this creature.
pub fn convicted_killer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![werewolf_day_transform()],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![werewolf_night_transform()],
            color_indicator: vec![Color::Red],
            ..creature(
                "Branded Howler",
                cost(&[]),
                vec![CreatureType::Werewolf],
                4,
                4,
            )
        })),
        ..creature(
            "Convicted Killer",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Werewolf],
            2,
            2,
        )
    }
}

/// Grizzled Outcasts — {4}{G} 4/4. At the beginning of each upkeep, if no spells were cast last turn, transform
/// this creature. // Krallenhorde Wantons — 7/7. At the beginning of each upkeep, if a player cast two or more
/// spells last turn, transform this creature.
pub fn grizzled_outcasts() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![werewolf_day_transform()],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![werewolf_night_transform()],
            color_indicator: vec![Color::Green],
            ..creature(
                "Krallenhorde Wantons",
                cost(&[]),
                vec![CreatureType::Werewolf],
                7,
                7,
            )
        })),
        ..creature(
            "Grizzled Outcasts",
            cost(&[generic(4), g()]),
            vec![CreatureType::Human, CreatureType::Werewolf],
            4,
            4,
        )
    }
}

/// Shady Traveler — {2}{B} 2/3. Menace / Daybound // Stalking Predator — 4/4. Menace / Nightbound
pub fn shady_traveler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Daybound],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Menace, Keyword::Nightbound],
            color_indicator: vec![Color::Black],
            ..creature(
                "Stalking Predator",
                cost(&[]),
                vec![CreatureType::Werewolf],
                4,
                4,
            )
        })),
        ..creature(
            "Shady Traveler",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Werewolf],
            2,
            3,
        )
    }
}

/// Town Gossipmonger — {W} 1/1. {T}, Tap an untapped creature you control: Transform this creature. // Incited
/// Rabble — 2/3. This creature attacks each combat if able. / {2}: This creature gets +1/+0 until end of turn.
pub fn town_gossipmonger() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(R::Creature),
            ..tap_act(
                cost(&[]),
                Effect::Transform {
                    what: Selector::This,
                },
            )
        }],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::MustAttack],
            activated_abilities: vec![act(cost(&[generic(2)]), pump(Selector::This, 1, 0))],
            color_indicator: vec![Color::Red],
            ..creature("Incited Rabble", cost(&[]), vec![CreatureType::Human], 2, 3)
        })),
        ..creature(
            "Town Gossipmonger",
            cost(&[w()]),
            vec![CreatureType::Human],
            1,
            1,
        )
    }
}

/// Civilized Scholar — {2}{U} 0/1. {T}: Draw a card, then discard a card. If a creature card is discarded this way,
/// untap this creature, then transform it. // Homicidal Brute — 5/1. At the beginning of your end step, if this
/// creature didn't attack this turn, tap this creature, then transform it.
pub fn civilized_scholar() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            seq(vec![
                draw(1),
                discards(Selector::You, 1, false),
                when(
                    Predicate::SelectorExists(Selector::DiscardedThisResolution {
                        filter: R::Creature,
                    }),
                    seq(vec![
                        untap(Selector::This),
                        Effect::Transform {
                            what: Selector::This,
                        },
                    ]),
                ),
            ]),
        )],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![intervening_if(end_step(when(
                not(Predicate::SourceAttackedThisTurn),
                seq(vec![
                    Effect::Tap {
                        what: Selector::This,
                    },
                    Effect::Transform {
                        what: Selector::This,
                    },
                ]),
            )))],
            color_indicator: vec![Color::Red],
            ..creature(
                "Homicidal Brute",
                cost(&[]),
                vec![CreatureType::Human, CreatureType::Mutant],
                5,
                1,
            )
        })),
        ..creature(
            "Civilized Scholar",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Advisor],
            0,
            1,
        )
    }
}

/// Avacynian Missionaries — {3}{W} 3/3. At the beginning of your end step, if this creature is equipped, transform
/// it. // Lunarch Inquisitors — 4/4. When this creature transforms into Lunarch Inquisitors, you may exile another
/// target creature until this creature leaves the battlefield.
pub fn avacynian_missionaries() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(end_step(when(
            Predicate::SourceIsEquipped,
            Effect::Transform {
                what: Selector::This,
            },
        )))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![on_self(
                EventKind::Transformed,
                may(
                    "Exile another target creature?",
                    Effect::ExileUntilSourceLeaves {
                        what: tgt(R::Creature.and(R::OtherThanSource)),
                        return_to: ExileReturnZone::Battlefield,
                    },
                ),
            )],
            color_indicator: vec![Color::White],
            ..creature(
                "Lunarch Inquisitors",
                cost(&[]),
                vec![CreatureType::Human, CreatureType::Cleric],
                4,
                4,
            )
        })),
        ..creature(
            "Avacynian Missionaries",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            3,
            3,
        )
    }
}

/// Covert Cutpurse — {2}{B} 2/1. When this creature enters, destroy target creature you don't control that was
/// dealt damage this turn. / Disturb {4}{B} // Covetous Geist — 2/2. Flying, deathtouch / If Covetous Geist would
/// be put into a graveyard from anywhere, exile it instead.
pub fn covert_cutpurse() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Disturb(cost(&[generic(4), b()]))],
        triggered_abilities: vec![etb(destroy(tgt(R::Creature
            .and(R::ControlledByYou.negate())
            .and(R::DealtDamageThisTurn))))],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Flying, Keyword::Deathtouch],
            dies_to_exile: true,
            color_indicator: vec![Color::Black],
            ..creature(
                "Covetous Geist",
                cost(&[]),
                vec![CreatureType::Spirit, CreatureType::Rogue],
                2,
                2,
            )
        })),
        ..creature(
            "Covert Cutpurse",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            1,
        )
    }
}

/// Dance of the Skywise — {1}{U}. Until end of turn, target creature you control becomes a blue Dragon Illusion
/// with base power and toughness 4/4, loses all abilities, and gains flying.
pub fn dance_of_the_skywise() -> CardDefinition {
    card(
        "Dance of the Skywise",
        cost(&[generic(1), u()]),
        CardType::Instant,
        seq(vec![
            Effect::LoseAllAbilities {
                what: tgt(yours(R::Creature)),
                duration: Duration::EndOfTurn,
            },
            base_pt(Selector::Target(0), 4, 4),
            Effect::BecomeColor {
                what: Selector::Target(0),
                colors: vec![Color::Blue],
                duration: Duration::EndOfTurn,
                additive: false,
            },
            turns_into(
                Selector::Target(0),
                vec![CreatureType::Dragon, CreatureType::Illusion],
            ),
            grant_eot(Selector::Target(0), Keyword::Flying),
        ]),
    )
}

/// Ursine Champion — {1}{G} 2/2. {5}{G}: This creature gets +3/+3 and becomes a Bear Berserker until end of turn.
/// Activate only once each turn.
pub fn ursine_champion() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..act(
                cost(&[generic(5), g()]),
                seq(vec![
                    pump(Selector::This, 3, 3),
                    turns_into(
                        Selector::This,
                        vec![CreatureType::Bear, CreatureType::Berserker],
                    ),
                ]),
            )
        }],
        ..creature(
            "Ursine Champion",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Berserker],
            2,
            2,
        )
    }
}

/// Harm's Way — {W}. The next 2 damage that a source of your choice would deal to you and/or permanents you control
/// this turn is dealt to any target instead.
pub fn harms_way() -> CardDefinition {
    card(
        "Harm's Way",
        cost(&[w()]),
        CardType::Instant,
        Effect::PreventNextFromChosenSourceToTeam {
            creatures_only: false,
            deals: false,
            amount: n(2),
            to: target_any(),
            one_event: false,
            gain_life_colors: vec![],
        },
    )
}

/// Blizzard — {G}{G}. Cast this spell only if you control a snow land. / Cumulative upkeep {2} / Creatures with
/// flying don't untap during their controllers' untap steps.
pub fn blizzard() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[generic(2)],
        )))],
        static_abilities: vec![stat(
            "Creatures with flying don't untap during their controllers' untap steps.",
            StaticEffect::PreventUntapGlobal {
                applies_to: each(R::Creature.and(R::HasKeyword(Keyword::Flying))),
                condition: None,
            },
        )],
        cast_condition: Some(control(R::Land.and(R::IsSnow))),
        ..card(
            "Blizzard",
            cost(&[g(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Avid Reclaimer — {2}{G} 2/2. {T}: Add {G} or {U}. If you control a Nissa planeswalker, you gain 2 life.
pub fn avid_reclaimer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            seq(vec![
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::OfColors(vec![Color::Green, Color::Blue], Value::ONE),
                },
                when(has_walker(PlaneswalkerSubtype::Nissa), gain(2)),
            ]),
        )],
        ..creature(
            "Avid Reclaimer",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Druid],
            2,
            2,
        )
    }
}

/// Thoughtcutter Agent — {U}{B} 1/1. {U}{B}, {T}: Target player loses 1 life and reveals their hand.
pub fn thoughtcutter_agent() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[u(), b()]),
            target_player(
                R::Player,
                seq(vec![
                    lose(player(PlayerRef::Target(0)), 1),
                    Effect::RevealHand {
                        who: PlayerRef::Target(0),
                    },
                ]),
            ),
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Thoughtcutter Agent",
            cost(&[u(), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Battle Cry — {2}{W}. Untap all white creatures you control. / Whenever a creature blocks this turn, it gets
/// +0/+1 until end of turn.
pub fn battle_cry() -> CardDefinition {
    card(
        "Battle Cry",
        cost(&[generic(2), w()]),
        CardType::Instant,
        seq(vec![
            untap(each(yours(R::Creature.and(color(Color::White))))),
            Effect::OnMatchingBlocksThisTurn {
                filter: R::Creature,
                body: Box::new(pump(Selector::TriggerSource, 0, 1)),
            },
        ]),
    )
}

/// Volcanic Eruption — {X}{U}{U}{U}. Destroy X target Mountains. Volcanic Eruption deals damage to each creature
/// and each player equal to the number of Mountains put into a graveyard this way.
pub fn volcanic_eruption() -> CardDefinition {
    card(
        "Volcanic Eruption",
        cost(&[x(), u(), u(), u()]),
        CardType::Sorcery,
        seq(vec![
            Effect::TargetsExactlyX {
                body: Box::new(up_to(
                    20,
                    R::HasLandType(LandType::Mountain),
                    destroy(Selector::Target(0)),
                )),
            },
            dmg(
                Selector::Both(arc(each(R::Creature)), arc(player(PlayerRef::EachPlayer))),
                Value::PermanentsDestroyedThisResolution,
            ),
        ]),
    )
}

/// Vigil for the Lost — {3}{W}. Whenever a creature you control dies, you may pay {X}. If you do, you gain X life.
pub fn vigil_for_the_lost() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::CreatureDied,
            EventScope::YourControl,
            Effect::MayPayX {
                description: "Pay {X} to gain X life?".into(),
                body: Box::new(gain_by(Value::XFromCost)),
            },
        )],
        ..card(
            "Vigil for the Lost",
            cost(&[generic(3), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Talons of Falkenrath — {1}{R}. Flash / Enchant creature / Enchanted creature has "{1}{R}: This creature gets
/// +2/+0 until end of turn."
pub fn talons_of_falkenrath() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..aura(
            "Talons of Falkenrath",
            cost(&[generic(1), r()]),
            R::Creature,
            EquipBonus {
                activated_abilities: vec![act(
                    cost(&[generic(1), r()]),
                    pump(Selector::This, 2, 0),
                )],
                ..Default::default()
            },
        )
    }
}

/// Malicious Intent — {1}{R}. Enchant creature / Enchanted creature has "{T}: Target creature can't block this
/// turn."
pub fn malicious_intent() -> CardDefinition {
    aura(
        "Malicious Intent",
        cost(&[generic(1), r()]),
        R::Creature,
        EquipBonus {
            activated_abilities: vec![tap_act(
                cost(&[]),
                grant_eot(tgt(R::Creature), Keyword::CantBlock),
            )],
            ..Default::default()
        },
    )
}

/// Death's Caress — {3}{B}{B}. Destroy target creature. If that creature was a Human, you gain life equal to its
/// toughness.
pub fn deaths_caress() -> CardDefinition {
    card(
        "Death's Caress",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: kind(CreatureType::Human),
            },
            then: Box::new(seq(vec![
                destroy(tgt(R::Creature)),
                gain_by(Value::ToughnessOf(arc(Selector::Target(0)))),
            ])),
            else_: Box::new(destroy(tgt(R::Creature))),
        },
    )
}

/// Mind Warp — {X}{3}{B}. Look at target player's hand and choose X cards from it. That player discards those
/// cards.
pub fn mind_warp() -> CardDefinition {
    card(
        "Mind Warp",
        cost(&[x(), generic(3), b()]),
        CardType::Sorcery,
        Effect::DiscardChosen {
            from: tgt(R::Player),
            count: Value::XFromCost,
            filter: R::Any,
        },
    )
}

/// Slayer's Cleaver — {3}. Equipped creature gets +3/+1 and must be blocked by an Eldrazi if able. / Equip {4}
pub fn slayers_cleaver() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(4)]))],
        static_abilities: vec![stat(
            "Equipped creature must be blocked by an Eldrazi if able.",
            StaticEffect::EquippedMustBeBlockedByIfAble {
                filter: kind(CreatureType::Eldrazi),
            },
        )],
        ..equipment(
            "Slayer's Cleaver",
            cost(&[generic(3)]),
            EquipBonus {
                power: 3,
                toughness: 1,
                ..Default::default()
            },
        )
    }
}

/// Thrashing Frontliner — {1}{R} 2/2. Trample / Whenever this creature attacks a battle, it gets +1/+1 until end of
/// turn.
pub fn thrashing_frontliner() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![filtered(
            on_attack(pump(Selector::This, 1, 1)),
            Predicate::EntityMatches {
                what: Selector::This,
                filter: R::IsAttackingBattle,
            },
        )],
        ..creature(
            "Thrashing Frontliner",
            cost(&[generic(1), r()]),
            vec![CreatureType::Phyrexian, CreatureType::Lizard],
            2,
            2,
        )
    }
}

/// Spectral Shield — {1}{W}{U}. Enchant creature / Enchanted creature gets +0/+2 and can't be the target of spells.
pub fn spectral_shield() -> CardDefinition {
    aura(
        "Spectral Shield",
        cost(&[generic(1), w(), u()]),
        R::Creature,
        EquipBonus {
            toughness: 2,
            keywords: vec![Keyword::CantBeTargetedBySpells],
            ..Default::default()
        },
    )
}

/// Sturdy Hatchling — {3}{G/U} 6/6. This creature enters with four -1/-1 counters on it. / {G/U}: This creature
/// gains shroud until end of turn. / Whenever you cast a green spell, remove a -1/-1 counter from this creature. /
/// Whenever you cast a blue spell, remove a -1/-1 counter from this creature.
pub fn sturdy_hatchling() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            you_cast(
                color(Color::Green),
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
            you_cast(
                color(Color::Blue),
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
        ],
        activated_abilities: vec![act(
            cost(&[hybrid(Color::Green, Color::Blue)]),
            grant_eot(Selector::This, Keyword::Shroud),
        )],
        enters_with_counters: Some((CounterType::MinusOneMinusOne, n(4))),
        ..creature(
            "Sturdy Hatchling",
            cost(&[generic(3), hybrid(Color::Green, Color::Blue)]),
            vec![CreatureType::Elemental],
            6,
            6,
        )
    }
}

/// Deepcavern Imp — {2}{B} 2/2. Flying, haste / Echo—Discard a card.
pub fn deepcavern_imp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste, Keyword::EchoDiscard],
        ..creature(
            "Deepcavern Imp",
            cost(&[generic(2), b()]),
            vec![CreatureType::Imp, CreatureType::Rebel],
            2,
            2,
        )
    }
}

/// Lava Tubes — Land. This land doesn't untap during your untap step if it has a depletion counter on it. / At the
/// beginning of your upkeep, remove a depletion counter from this land. / {T}: Add {B} or {R}. Put a depletion
/// counter on this land.
pub fn lava_tubes() -> CardDefinition {
    depletion_land("Lava Tubes", Color::Black, Color::Red)
}

/// Ghoulflesh — {B}. Enchant creature / Enchanted creature gets -1/-1 and is a black Zombie in addition to its
/// other colors and types.
pub fn ghoulflesh() -> CardDefinition {
    aura(
        "Ghoulflesh",
        cost(&[b()]),
        R::Creature,
        EquipBonus {
            power: -1,
            toughness: -1,
            add_creature_types: vec![CreatureType::Zombie],
            add_colors: vec![Color::Black],
            ..Default::default()
        },
    )
}

/// Trial of Strength — {2}{G}. When this enchantment enters, create a 4/2 green Beast creature token. / When a
/// Cartouche you control enters, return this enchantment to its owner's hand.
pub fn trial_of_strength() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(mint(
                n(1),
                token("Beast", 4, 2, vec![Color::Green], vec![CreatureType::Beast]),
            )),
            cartouche_return(),
        ],
        ..card(
            "Trial of Strength",
            cost(&[generic(2), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Trial of Solidarity — {2}{W}. When this enchantment enters, creatures you control get +2/+1 and gain vigilance
/// until end of turn. / When a Cartouche you control enters, return this enchantment to its owner's hand.
pub fn trial_of_solidarity() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(seq(vec![
                pump(each(yours(R::Creature)), 2, 1),
                grant_eot(each(yours(R::Creature)), Keyword::Vigilance),
            ])),
            cartouche_return(),
        ],
        ..card(
            "Trial of Solidarity",
            cost(&[generic(2), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Soul Reap — {1}{B}. Destroy target nongreen creature. Its controller loses 3 life if you've cast another black
/// spell this turn.
pub fn soul_reap() -> CardDefinition {
    card(
        "Soul Reap",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        seq(vec![
            destroy(tgt(R::Creature.and(color(Color::Green).negate()))),
            when(
                Predicate::ValueAtLeast(
                    Value::SpellsOfColorCastThisTurn(PlayerRef::You, Color::Black),
                    n(2),
                ),
                lose(player(PlayerRef::ControllerOf(arc(Selector::Target(0)))), 3),
            ),
        ]),
    )
}

/// Ethereal Elk — {3}{G}{G} 3/3. Trample / When this creature enters, you may search your library and/or graveyard
/// for a card named Vivien, Nature's Avenger, reveal it, and put it into your hand. If you search your library this
/// way, shuffle.
pub fn ethereal_elk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(may_find("Vivien, Nature's Avenger"))],
        ..creature(
            "Ethereal Elk",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Elk, CreatureType::Spirit],
            3,
            3,
        )
    }
}

/// Rowan's Stalwarts — {4}{R} 5/2. When this creature enters, you may search your library and/or graveyard for a
/// card named Rowan, Fearless Sparkmage, reveal it, and put it into your hand. If you search your library this way,
/// shuffle.
pub fn rowans_stalwarts() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may_find("Rowan, Fearless Sparkmage"))],
        ..creature(
            "Rowan's Stalwarts",
            cost(&[generic(4), r()]),
            vec![CreatureType::Human, CreatureType::Knight],
            5,
            2,
        )
    }
}

/// Ral's Dispersal — {3}{U}{U}. Return target creature to its owner's hand. You may search your library and/or
/// graveyard for a card named Ral, Caller of Storms, reveal it, and put it into your hand. If you search your
/// library this way, shuffle.
pub fn rals_dispersal() -> CardDefinition {
    card(
        "Ral's Dispersal",
        cost(&[generic(3), u(), u()]),
        CardType::Instant,
        seq(vec![
            to_hand(tgt(R::Creature)),
            may_find("Ral, Caller of Storms"),
        ]),
    )
}

/// Oko's Hospitality — {3}{G}{U}. Creatures you control have base power and toughness 3/3 until end of turn. You
/// may search your library and/or graveyard for a card named Oko, the Trickster, reveal it, and put it into your
/// hand. If you search your library this way, shuffle.
pub fn okos_hospitality() -> CardDefinition {
    card(
        "Oko's Hospitality",
        cost(&[generic(3), g(), u()]),
        CardType::Instant,
        seq(vec![
            base_pt(each(yours(R::Creature)), 3, 3),
            may_find("Oko, the Trickster"),
        ]),
    )
}

/// Wishful Merfolk — {1}{U} 3/2. Defender / {1}{U}: This creature loses defender and becomes a Human until end of
/// turn.
pub fn wishful_merfolk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![act(
            cost(&[generic(1), u()]),
            seq(vec![
                Effect::LoseKeyword {
                    what: Selector::This,
                    keyword: Keyword::Defender,
                    duration: Duration::EndOfTurn,
                },
                turns_into(Selector::This, vec![CreatureType::Human]),
            ]),
        )],
        ..creature(
            "Wishful Merfolk",
            cost(&[generic(1), u()]),
            vec![CreatureType::Merfolk],
            3,
            2,
        )
    }
}

/// Bog-Strider Ash — {3}{G} 2/4. Swampwalk / Whenever a player casts a Goblin spell, you may pay {G}. If you do,
/// you gain 2 life.
pub fn bog_strider_ash() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Swamp)],
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                may_pay("Pay {G} to gain 2 life?", cost(&[g()]), gain(2)),
            ),
            Predicate::CastSpellMatches(kind(CreatureType::Goblin)),
        )],
        ..creature(
            "Bog-Strider Ash",
            cost(&[generic(3), g()]),
            vec![CreatureType::Treefolk, CreatureType::Shaman],
            2,
            4,
        )
    }
}

/// Phyrexian War Beast — {3} 3/4. When this creature leaves the battlefield, sacrifice a land and this creature
/// deals 1 damage to you.
pub fn phyrexian_war_beast() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::PermanentLeavesBattlefield,
            seq(vec![
                Effect::Sacrifice {
                    who: Selector::You,
                    count: n(1),
                    filter: R::Land,
                },
                dmg(Selector::You, n(1)),
            ]),
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Phyrexian War Beast",
            cost(&[generic(3)]),
            vec![CreatureType::Phyrexian, CreatureType::Beast],
            3,
            4,
        )
    }
}

/// Puppet Conjurer — {1}{B} 1/2. {U}, {T}: Create a 0/1 blue Homunculus artifact creature token. / At the beginning
/// of your upkeep, sacrifice a Homunculus.
pub fn puppet_conjurer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(Effect::Sacrifice {
            who: Selector::You,
            count: n(1),
            filter: kind(CreatureType::Homunculus),
        })],
        activated_abilities: vec![tap_act(
            cost(&[u()]),
            mint(
                n(1),
                TokenDefinition {
                    card_types: vec![CardType::Artifact, CardType::Creature],
                    ..token(
                        "Homunculus",
                        0,
                        1,
                        vec![Color::Blue],
                        vec![CreatureType::Homunculus],
                    )
                },
            ),
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Puppet Conjurer",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            2,
        )
    }
}

/// Dragonsoul Knight — {2}{R} 2/2. First strike / {W}{U}{B}{R}{G}: Until end of turn, this creature becomes a
/// Dragon, gets +5/+3, and gains flying and trample.
pub fn dragonsoul_knight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        activated_abilities: vec![act(
            cost(&[w(), u(), b(), r(), g()]),
            seq(vec![
                turns_into(Selector::This, vec![CreatureType::Dragon]),
                pump(Selector::This, 5, 3),
                grant_eot(Selector::This, Keyword::Flying),
                grant_eot(Selector::This, Keyword::Trample),
            ]),
        )],
        ..creature(
            "Dragonsoul Knight",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Diplomacy of the Wastes — {2}{B}. Target opponent reveals their hand. You choose a nonland card from it. That
/// player discards that card. If you control a Warrior, that player loses 2 life.
pub fn diplomacy_of_the_wastes() -> CardDefinition {
    card(
        "Diplomacy of the Wastes",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            Effect::DiscardChosen {
                from: player(PlayerRef::Target(0)),
                count: n(1),
                filter: R::Nonland,
            },
            when(
                control(kind(CreatureType::Warrior)),
                lose(player(PlayerRef::Target(0)), 2),
            ),
        ])),
    )
}

/// Idle Thoughts — {3}{U}. {2}: Draw a card if you have no cards in hand.
pub fn idle_thoughts() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2)]),
            when(
                Predicate::ValueAtMost(Value::HandSizeOf(PlayerRef::You), n(0)),
                draw(1),
            ),
        )],
        ..card(
            "Idle Thoughts",
            cost(&[generic(3), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Sludge Strider — {1}{W}{U}{B} 3/3. Whenever another artifact you control enters or leaves the battlefield, you
/// may pay {1}. If you do, target player loses 1 life and you gain 1 life.
pub fn sludge_strider() -> CardDefinition {
    let sip = || {
        may_pay(
            "Pay {1} to drain target player for 1?",
            cost(&[generic(1)]),
            seq(vec![lose(tgt(R::Player), 1), gain(1)]),
        )
    };
    CardDefinition {
        triggered_abilities: vec![
            filtered(
                on(
                    EventKind::EntersBattlefield,
                    EventScope::AnotherOfYours,
                    sip(),
                ),
                subject(R::Artifact),
            ),
            filtered(
                on(
                    EventKind::PermanentLeavesBattlefield,
                    EventScope::AnotherOfYours,
                    sip(),
                ),
                subject(R::Artifact),
            ),
        ],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Sludge Strider",
            cost(&[generic(1), w(), u(), b()]),
            vec![CreatureType::Insect],
            3,
            3,
        )
    }
}

/// Springmantle Cleric — {4}{G} 2/3. This creature enters with a +1/+1 counter on it for each color of mana spent
/// to cast it.
pub fn springmantle_cleric() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::ConvergedValue)),
        ..creature(
            "Springmantle Cleric",
            cost(&[generic(4), g()]),
            vec![CreatureType::Elf, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Chamber Sentry — {X} 0/0. This creature enters with a +1/+1 counter on it for each color of mana spent to cast
/// it. / {X}, {T}, Remove X +1/+1 counters from this creature: It deals X damage to any target. / {W}{U}{B}{R}{G}:
/// Return this card from your graveyard to your hand.
pub fn chamber_sentry() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                remove_counter_x: Some(CounterType::PlusOnePlusOne),
                ..tap_act(cost(&[x()]), dmg(target_any(), Value::XFromCost))
            },
            ActivatedAbility {
                from_graveyard: true,
                ..act(
                    cost(&[w(), u(), b(), r(), g()]),
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                )
            },
        ],
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::ConvergedValue)),
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Chamber Sentry",
            cost(&[x()]),
            vec![CreatureType::Construct],
            0,
            0,
        )
    }
}

/// Touch of the Eternal — {5}{W}{W}. At the beginning of your upkeep, count the number of permanents you control.
/// Your life total becomes that number.
pub fn touch_of_the_eternal() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(Effect::SetLifeTotal {
            who: Selector::You,
            amount: how_many(yours(R::Permanent)),
        })],
        ..card(
            "Touch of the Eternal",
            cost(&[generic(5), w(), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Elemental Augury — {U}{B}{R}. {3}: Look at the top three cards of target player's library, then put them back in
/// any order.
pub fn elemental_augury() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(3)]),
            target_player(
                R::Player,
                Effect::RearrangeTop {
                    who: PlayerRef::Target(0),
                    amount: n(3),
                },
            ),
        )],
        ..card(
            "Elemental Augury",
            cost(&[u(), b(), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Sunflare Shaman — {1}{R} 2/1. {1}{R}, {T}: This creature deals X damage to any target and X damage to itself,
/// where X is the number of Elemental cards in your graveyard.
pub fn sunflare_shaman() -> CardDefinition {
    let fuel = || Value::CardsInGraveyardMatching {
        who: PlayerRef::You,
        filter: kind(CreatureType::Elemental),
    };
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(1), r()]),
            seq(vec![dmg(target_any(), fuel()), dmg(Selector::This, fuel())]),
        )],
        ..creature(
            "Sunflare Shaman",
            cost(&[generic(1), r()]),
            vec![CreatureType::Elemental, CreatureType::Shaman],
            2,
            1,
        )
    }
}

/// Glaciers — {2}{W}{U}. At the beginning of your upkeep, sacrifice this enchantment unless you pay {W}{U}. / All
/// Mountains are Plains.
pub fn glaciers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep_toll(cost(&[w(), u()]))],
        static_abilities: vec![stat(
            "All Mountains are Plains.",
            StaticEffect::LandTypeChanger {
                applies_to: each(R::HasLandType(LandType::Mountain)),
                land_type: LandType::Plains,
                replace: true,
            },
        )],
        ..card(
            "Glaciers",
            cost(&[generic(2), w(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Garenbrig Squire — {1}{G} 2/2. Whenever you cast a creature spell that has an Adventure, this creature gets
/// +1/+1 until end of turn.
pub fn garenbrig_squire() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![you_cast(
            R::Creature.and(R::HasAdventure),
            pump(Selector::This, 1, 1),
        )],
        ..creature(
            "Garenbrig Squire",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Arrogant Bloodlord — {1}{B}{B} 4/4. Whenever this creature blocks or becomes blocked by a creature with power 1
/// or less, destroy this creature at end of combat.
pub fn arrogant_bloodlord() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            blocked_by_each(
                R::Creature.and(R::PowerAtMost(1)),
                end_of_combat(destroy(Selector::This)),
            ),
            // The other creature's power is read as blocks are declared (ruling).
            filtered(
                blocks(end_of_combat(destroy(Selector::This))),
                Predicate::EntityMatchesAny { what: Selector::BlockedAttacker, filter: R::PowerAtMost(1) },
            ),
        ],
        ..creature(
            "Arrogant Bloodlord",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Vampire, CreatureType::Knight],
            4,
            4,
        )
    }
}

/// Necrite — {1}{B}{B} 2/2. Whenever this creature attacks and isn't blocked, you may sacrifice it. If you do,
/// destroy target creature defending player controls. It can't be regenerated.
pub fn necrite() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_unblocked(Effect::MaySacrificeSource {
            description: "Sacrifice Necrite to destroy target creature?".into(),
            then: Box::new(Effect::DestroyNoRegen {
                what: tgt(R::Creature.and(R::ControlledByDefendingPlayer)),
            }),
            else_: None,
        })],
        ..creature(
            "Necrite",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Thrull],
            2,
            2,
        )
    }
}

/// Earthbrawn — {1}{G}. Target creature gets +3/+3 until end of turn. / Reinforce 1—{1}{G}
pub fn earthbrawn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reinforce(1, cost(&[generic(1), g()]))],
        ..card(
            "Earthbrawn",
            cost(&[generic(1), g()]),
            CardType::Instant,
            pump(tgt(R::Creature), 3, 3),
        )
    }
}

/// Boreal Elemental — {4}{U} 3/4. Flying / Spells your opponents cast that target this creature cost {2} more to
/// cast.
pub fn boreal_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "Spells your opponents cast that target this creature cost {2} more to cast.",
            StaticEffect::TaxOpponentSpellsTargetingThis { amount: 2 },
        )],
        ..creature(
            "Boreal Elemental",
            cost(&[generic(4), u()]),
            vec![CreatureType::Elemental],
            3,
            4,
        )
    }
}

/// Drag Down — {2}{B}. Domain — Target creature gets -1/-1 until end of turn for each basic land type among lands
/// you control.
pub fn drag_down() -> CardDefinition {
    card(
        "Drag Down",
        cost(&[generic(2), b()]),
        CardType::Instant,
        pump_by(
            tgt(R::Creature),
            Value::Negate(arc(Value::DomainCount(PlayerRef::You))),
            Value::Negate(arc(Value::DomainCount(PlayerRef::You))),
        ),
    )
}

/// Goblin Firestarter — {R} 1/1. Sacrifice this creature: It deals 1 damage to any target. Activate only during
/// your turn, before attackers are declared.
pub fn goblin_firestarter() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            your_turn_before_attackers(),
            sac_act(cost(&[]), dmg(target_any(), n(1))),
        )],
        ..creature(
            "Goblin Firestarter",
            cost(&[r()]),
            vec![CreatureType::Goblin],
            1,
            1,
        )
    }
}

/// Alaborn Veteran — {2}{W} 2/2. {T}: Target creature gets +2/+2 until end of turn. Activate only during your turn,
/// before attackers are declared.
pub fn alaborn_veteran() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            your_turn_before_attackers(),
            tap_act(cost(&[]), pump(tgt(R::Creature), 2, 2)),
        )],
        ..creature(
            "Alaborn Veteran",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Steam Catapult — {3}{W}{W} 2/3. {T}: Destroy target tapped creature. Activate only during your turn, before
/// attackers are declared.
pub fn steam_catapult() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            your_turn_before_attackers(),
            tap_act(cost(&[]), destroy(tgt(R::Creature.and(R::Tapped)))),
        )],
        ..creature(
            "Steam Catapult",
            cost(&[generic(3), w(), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            3,
        )
    }
}

/// Gremlin Infestation — {3}{R}. Enchant artifact / At the beginning of your end step, this Aura deals 2 damage to
/// enchanted artifact's controller. / When enchanted artifact is put into a graveyard, create a 2/2 red Gremlin
/// creature token.
pub fn gremlin_infestation() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on(
                EventKind::PermanentDied,
                EventScope::EnchantedBySource,
                mint(
                    n(1),
                    token(
                        "Gremlin",
                        2,
                        2,
                        vec![Color::Red],
                        vec![CreatureType::Gremlin],
                    ),
                ),
            ),
            end_step(dmg(player(PlayerRef::ControllerOf(arc(enchanted()))), n(2))),
        ],
        ..aura(
            "Gremlin Infestation",
            cost(&[generic(3), r()]),
            R::Artifact,
            EquipBonus::default(),
        )
    }
}

/// Singe-Mind Ogre — {2}{B}{R} 3/2. When this creature enters, target player reveals a card at random from their
/// hand, then loses life equal to that card's mana value.
pub fn singe_mind_ogre() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(target_player(
            R::Player,
            seq(vec![
                Effect::RevealRandomFromHand {
                    who: player(PlayerRef::Target(0)),
                },
                Effect::LoseLife {
                    who: player(PlayerRef::Target(0)),
                    amount: Value::LastRevealedManaValue,
                },
            ]),
        ))],
        ..creature(
            "Singe-Mind Ogre",
            cost(&[generic(2), b(), r()]),
            vec![CreatureType::Ogre, CreatureType::Mutant],
            3,
            2,
        )
    }
}

/// Champion's Drake — {1}{U} 1/1. Flying / This creature gets +3/+3 as long as you control a creature with three or
/// more level counters on it.
pub fn champions_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "This creature gets +3/+3 as long as you control a creature with three or more level counters on it.",
            self_if(
                control(R::Creature.and(R::WithCounterAtLeast(CounterType::Level, 3))),
                3,
                3,
                vec![],
            ),
        )],
        ..creature(
            "Champion's Drake",
            cost(&[generic(1), u()]),
            vec![CreatureType::Drake],
            1,
            1,
        )
    }
}

/// Scaleguard Sentinels — {G}{G} 2/3. As an additional cost to cast this spell, you may reveal a Dragon card from
/// your hand. / This creature enters with a +1/+1 counter on it if you revealed a Dragon card or controlled a
/// Dragon as you cast this spell.
pub fn scaleguard_sentinels() -> CardDefinition {
    CardDefinition {
        as_cast_condition: Some(dragon_as_cast()),
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::IfPred {
                pred: Box::new(Predicate::CastConditionHeld),
                then: arc(n(1)),
                else_: arc(n(0)),
            },
        )),
        ..creature(
            "Scaleguard Sentinels",
            cost(&[g(), g()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            3,
        )
    }
}

/// Skullknocker Ogre — {3}{R} 4/3. Whenever this creature deals damage to an opponent, that player discards a card
/// at random. If the player does, they draw a card.
pub fn skullknocker_ogre() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_self(
                EventKind::DealsDamageToPlayer,
                seq(vec![
                    discards(player(PlayerRef::TriggerEventPlayer), 1, true),
                    when(
                        Predicate::DiscardedThisEffect {
                            who: PlayerRef::TriggerEventPlayer,
                        },
                        Effect::Draw {
                            who: player(PlayerRef::TriggerEventPlayer),
                            amount: n(1),
                        },
                    ),
                ]),
            ),
            Predicate::PlayerIsOpponent {
                who: PlayerRef::TriggerEventPlayer,
            },
        )],
        ..creature(
            "Skullknocker Ogre",
            cost(&[generic(3), r()]),
            vec![CreatureType::Ogre],
            4,
            3,
        )
    }
}

/// Armament Corps — {2}{W}{B}{G} 4/4. When this creature enters, distribute two +1/+1 counters among one or two
/// target creatures you control.
pub fn armament_corps() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::DistributeCounters {
            total: n(2),
            counter: CounterType::PlusOnePlusOne,
            filter: yours(R::Creature),
            max_targets: 2,
        })],
        ..creature(
            "Armament Corps",
            cost(&[generic(2), w(), b(), g()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            4,
            4,
        )
    }
}

/// Screeching Silcaw — {1}{U} 1/2. Flying / Metalcraft — Whenever this creature deals combat damage to a player, if
/// you control three or more artifacts, that player mills four cards.
pub fn screeching_silcaw() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![intervening_if(on_self(
            EventKind::DealsCombatDamageToPlayer,
            when(
                Predicate::MetalcraftActive {
                    who: PlayerRef::You,
                },
                Effect::Mill {
                    who: player(PlayerRef::TriggerEventPlayer),
                    amount: n(4),
                },
            ),
        ))],
        ..creature(
            "Screeching Silcaw",
            cost(&[generic(1), u()]),
            vec![CreatureType::Bird],
            1,
            2,
        )
    }
}

/// Demigod of Revenge — {B/R}{B/R}{B/R}{B/R}{B/R} 5/4. When you cast this spell, return all cards named Demigod of
/// Revenge from your graveyard to the battlefield. / Flying, haste
pub fn demigod_of_revenge() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![on_cast(Effect::Move {
            what: Selector::CardsInZone {
                who: PlayerRef::You,
                zone: Zone::Graveyard,
                filter: named("Demigod of Revenge"),
            },
            to: ZoneDest::Battlefield {
                controller: PlayerRef::You,
                tapped: false,
            },
        })],
        ..creature(
            "Demigod of Revenge",
            cost(&[
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
            ]),
            vec![CreatureType::Spirit, CreatureType::Avatar],
            5,
            4,
        )
    }
}

/// Draconian Cylix — {3}. {2}, {T}, Discard a card at random: Regenerate target creature.
pub fn draconian_cylix() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            discard_cost_random: true,
            ..tap_act(
                cost(&[generic(2)]),
                Effect::Regenerate {
                    what: tgt(R::Creature),
                },
            )
        }],
        ..card(
            "Draconian Cylix",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Lingering Phantom — {5}{B} 5/4. Whenever you cast a historic spell, you may pay {B}. If you do, return this card
/// from your graveyard to your hand.
pub fn lingering_phantom() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::FromYourGraveyard,
                may_pay(
                    "Pay {B} to return Lingering Phantom to your hand?",
                    cost(&[b()]),
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                ),
            ),
            Predicate::CastSpellMatches(R::historic()),
        )],
        ..creature(
            "Lingering Phantom",
            cost(&[generic(5), b()]),
            vec![CreatureType::Spirit],
            5,
            4,
        )
    }
}

/// Arsenal Thresher — {2}{W/B}{U} 2/2. As this creature enters, you may reveal any number of other artifact cards
/// from your hand. This creature enters with a +1/+1 counter on it for each card revealed this way.
pub fn arsenal_thresher() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::RevealAnyNumberFromHand {
            filter: R::Artifact,
            then: Box::new(Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::CardsRevealedThisEffect,
            }),
        }),
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Arsenal Thresher",
            cost(&[generic(2), hybrid(Color::White, Color::Black), u()]),
            vec![CreatureType::Construct],
            2,
            2,
        )
    }
}

/// Unquenchable Thirst — {1}{U}. Enchant creature / When this Aura enters, if you control a Desert or there is a
/// Desert card in your graveyard, tap enchanted creature. / Enchanted creature doesn't untap during its
/// controller's untap step.
pub fn unquenchable_thirst() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_if(desert_near(), Effect::Tap { what: enchanted() })],
        static_abilities: vec![stat(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap {
                applies_to: enchanted(),
            },
        )],
        ..aura(
            "Unquenchable Thirst",
            cost(&[generic(1), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Martyr of Spores — {G} 1/1. {1}, Reveal X green cards from your hand, Sacrifice this creature: Target creature
/// gets +X/+X until end of turn.
pub fn martyr_of_spores() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(
            cost(&[generic(1)]),
            pump_by(
                tgt(R::Creature),
                Value::CardsInHandMatching {
                    who: PlayerRef::You,
                    filter: color(Color::Green),
                },
                Value::CardsInHandMatching {
                    who: PlayerRef::You,
                    filter: color(Color::Green),
                },
            ),
        )],
        ..creature(
            "Martyr of Spores",
            cost(&[g()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Valleymaker — {5}{R/G} 5/5. {T}, Sacrifice a Mountain: This creature deals 3 damage to target creature. / {T},
/// Sacrifice a Forest: Choose a player. That player adds {G}{G}{G}.
pub fn valleymaker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                sac_other_may_be_source: true,
                sac_other_filter: Some((R::HasLandType(LandType::Mountain), 1)),
                ..tap_act(cost(&[]), dmg(tgt(R::Creature), n(3)))
            },
            ActivatedAbility {
                sac_other_may_be_source: true,
                sac_other_filter: Some((R::HasLandType(LandType::Forest), 1)),
                ..tap_act(
                    cost(&[]),
                    Effect::AddMana {
                        who: PlayerRef::PlayerOfYourChoice,
                        pool: ManaPayload::Colors(vec![Color::Green; 3]),
                    },
                )
            },
        ],
        ..creature(
            "Valleymaker",
            cost(&[generic(5), hybrid(Color::Red, Color::Green)]),
            vec![CreatureType::Giant, CreatureType::Shaman],
            5,
            5,
        )
    }
}

/// Charnel Troll — {1}{B}{G} 4/4. Trample / At the beginning of your upkeep, exile a creature card from your
/// graveyard. If you do, put a +1/+1 counter on this creature. Otherwise, sacrifice it. / {B}{G}, Discard a
/// creature card: Put a +1/+1 counter on this creature.
pub fn charnel_troll() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![upkeep(Effect::If {
            cond: buried(R::Creature, 1),
            then: Box::new(seq(vec![
                Effect::MoveChosen {
                    from: Selector::CardsInZone {
                        who: PlayerRef::You,
                        zone: Zone::Graveyard,
                        filter: R::Creature,
                    },
                    filter: None,
                    count: n(1),
                    up_to: false,
                    to: ZoneDest::Exile,
                },
                grow(Selector::This, 1),
            ])),
            else_: Box::new(Effect::SacrificeSource),
        })],
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Creature, 1)),
            ..act(cost(&[b(), g()]), grow(Selector::This, 1))
        }],
        ..creature(
            "Charnel Troll",
            cost(&[generic(1), b(), g()]),
            vec![CreatureType::Troll],
            4,
            4,
        )
    }
}

/// Mind Whip — {2}{B}{B}. Enchant creature / At the beginning of the upkeep of enchanted creature's controller,
/// that player may pay {3}. If they don't, this Aura deals 2 damage to that player and you tap that creature.
pub fn mind_whip() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_upkeep(Effect::MayPayBy {
            who: PlayerRef::ControllerOf(arc(enchanted())),
            description: "Pay {3} to avoid Mind Whip?".into(),
            mana_cost: cost(&[generic(3)]),
            body: Box::new(Effect::Noop),
            else_: Some(Box::new(seq(vec![
                dmg(player(PlayerRef::ControllerOf(arc(enchanted()))), n(2)),
                Effect::Tap { what: enchanted() },
            ]))),
        })],
        ..aura(
            "Mind Whip",
            cost(&[generic(2), b(), b()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Maddening Wind — {2}{G}. Enchant creature / Cumulative upkeep {G} / At the beginning of the upkeep of enchanted
/// creature's controller, this Aura deals 2 damage to that player.
pub fn maddening_wind() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[g()],
        )))],
        triggered_abilities: vec![host_upkeep(dmg(
            player(PlayerRef::ControllerOf(arc(enchanted()))),
            n(2),
        ))],
        ..aura(
            "Maddening Wind",
            cost(&[generic(2), g()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Undercover Butler — {2}{U/B} 2/3. Whenever this creature attacks the player with the most life or tied for most
/// life, it can't be blocked this turn.
pub fn undercover_butler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_attack(grant_eot(Selector::This, Keyword::Unblockable)),
            Predicate::All(vec![
                Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::IsAttackingOpponentPlayer,
                },
                Predicate::PlayerHasMostLife {
                    who: PlayerRef::DefendingPlayer,
                },
            ]),
        )],
        ..creature(
            "Undercover Butler",
            cost(&[generic(2), hybrid(Color::Blue, Color::Black)]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            3,
        )
    }
}

/// Stenchskipper — {3}{B} 6/5. Flying / At the beginning of the end step, if you control no Goblins, sacrifice this
/// creature.
pub fn stenchskipper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![intervening_if(on(
            EventKind::StepBegins(TurnStep::End),
            EventScope::AnyPlayer,
            when(
                not(control(kind(CreatureType::Goblin))),
                Effect::SacrificeSource,
            ),
        ))],
        ..creature(
            "Stenchskipper",
            cost(&[generic(3), b()]),
            vec![CreatureType::Elemental],
            6,
            5,
        )
    }
}

/// Champion's Victory — {U}. Cast this spell only during the declare attackers step and only if you've been
/// attacked this step. / Return target attacking creature to its owner's hand.
pub fn champions_victory() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(when_attacked()),
        ..card(
            "Champion's Victory",
            cost(&[u()]),
            CardType::Instant,
            to_hand(tgt(R::Creature.and(R::IsAttacking))),
        )
    }
}

/// Just Fate — {2}{W}. Cast this spell only during the declare attackers step and only if you've been attacked this
/// step. / Destroy target attacking creature.
pub fn just_fate() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(when_attacked()),
        ..card(
            "Just Fate",
            cost(&[generic(2), w()]),
            CardType::Instant,
            destroy(tgt(R::Creature.and(R::IsAttacking))),
        )
    }
}

/// Defiant Stand — {1}{W}. Cast this spell only during the declare attackers step and only if you've been attacked
/// this step. / Target creature gets +1/+3 until end of turn. Untap that creature.
pub fn defiant_stand() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(when_attacked()),
        ..card(
            "Defiant Stand",
            cost(&[generic(1), w()]),
            CardType::Instant,
            seq(vec![
                pump(tgt(R::Creature), 1, 3),
                untap(Selector::Target(0)),
            ]),
        )
    }
}

/// Treetop Defense — {1}{G}. Cast this spell only during the declare attackers step and only if you've been
/// attacked this step. / Creatures you control gain reach until end of turn.
pub fn treetop_defense() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(when_attacked()),
        ..card(
            "Treetop Defense",
            cost(&[generic(1), g()]),
            CardType::Instant,
            grant_eot(each(yours(R::Creature)), Keyword::Reach),
        )
    }
}

/// Glittering Wish — {G}{W}. You may reveal a multicolored card you own from outside the game and put it into your
/// hand. Exile Glittering Wish.
pub fn glittering_wish() -> CardDefinition {
    CardDefinition {
        exile_on_resolve: true,
        ..card(
            "Glittering Wish",
            cost(&[g(), w()]),
            CardType::Sorcery,
            Effect::WishToHand {
                filter: R::Multicolored,
            },
        )
    }
}

/// Steelclad Spirit — {1}{U} 3/3. Defender / Whenever an enchantment you control enters, this creature can attack
/// this turn as though it didn't have defender.
pub fn steelclad_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        triggered_abilities: vec![filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                Effect::AttackDespiteDefenderThisTurn {
                    what: Selector::This,
                },
            ),
            subject(R::Enchantment),
        )],
        ..creature(
            "Steelclad Spirit",
            cost(&[generic(1), u()]),
            vec![CreatureType::Spirit],
            3,
            3,
        )
    }
}

/// Impromptu Raid — {3}{R/G}. {2}{R/G}: Reveal the top card of your library. If it isn't a creature card, put it
/// into your graveyard. Otherwise, put that card onto the battlefield. That creature gains haste. Sacrifice it at
/// the beginning of the next end step.
pub fn impromptu_raid() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), hybrid(Color::Red, Color::Green)]),
            Effect::RevealTopDeployIfMatch {
                filter: R::Creature,
                haste: true,
                sacrifice_at_next_end_step: true,
                miss_to_graveyard: true,
                tapped: false,
            },
        )],
        ..card(
            "Impromptu Raid",
            cost(&[generic(3), hybrid(Color::Red, Color::Green)]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Inferno Elemental — {4}{R}{R} 4/4. Whenever this creature blocks or becomes blocked by a creature, this creature
/// deals 3 damage to that creature.
pub fn inferno_elemental() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            blocked_by_each(R::Creature, dmg(Selector::TriggerSource, n(3))),
            blocks(dmg(Selector::BlockedAttacker, n(3))),
        ],
        ..creature(
            "Inferno Elemental",
            cost(&[generic(4), r(), r()]),
            vec![CreatureType::Elemental],
            4,
            4,
        )
    }
}

/// Mishra's Groundbreaker — {4}. {T}, Sacrifice this artifact: Target land becomes a 3/3 artifact creature that's
/// still a land.
pub fn mishras_groundbreaker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..sac_act(
                cost(&[]),
                seq(vec![
                    Effect::BecomeCreature {
                        what: tgt(R::Land),
                        power: n(3),
                        toughness: n(3),
                        creature_types: vec![],
                        keywords: vec![],
                        duration: Duration::Permanent,
                    },
                    Effect::AddCardTypeIndefinitely {
                        what: Selector::Target(0),
                        card_type: CardType::Artifact,
                        until_eot: false,
                    },
                ]),
            )
        }],
        ..card(
            "Mishra's Groundbreaker",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Ingenious Thief — {1}{U} 1/1. Flying / When this creature enters, look at target player's hand.
pub fn ingenious_thief() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::LookAtHand {
            who: tgt(R::Player),
        })],
        ..creature(
            "Ingenious Thief",
            cost(&[generic(1), u()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Trigon of Thought — {5}. This artifact enters with three charge counters on it. / {U}{U}, {T}: Put a charge
/// counter on this artifact. / {2}, {T}, Remove a charge counter from this artifact: Draw a card.
pub fn trigon_of_thought() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(
                cost(&[u(), u()]),
                put(Selector::This, CounterType::Charge, 1),
            ),
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::Charge, 1)),
                ..tap_act(cost(&[generic(2)]), draw(1))
            },
        ],
        enters_with_counters: Some((CounterType::Charge, n(3))),
        ..card(
            "Trigon of Thought",
            cost(&[generic(5)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Magmaroth — {3}{R} 5/5. At the beginning of your upkeep, put a -1/-1 counter on this creature. / Whenever you
/// cast a noncreature spell, remove a -1/-1 counter from this creature.
pub fn magmaroth() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            upkeep(put(Selector::This, CounterType::MinusOneMinusOne, 1)),
            you_cast(
                R::Noncreature,
                shed(Selector::This, CounterType::MinusOneMinusOne, 1),
            ),
        ],
        ..creature(
            "Magmaroth",
            cost(&[generic(3), r()]),
            vec![CreatureType::Elemental],
            5,
            5,
        )
    }
}

/// Infectious Bloodlust — {1}{R}. Enchant creature / Enchanted creature gets +2/+1, has haste, and attacks each
/// combat if able. / When enchanted creature dies, you may search your library for a card named Infectious
/// Bloodlust, reveal it, put it into your hand, then shuffle.
pub fn infectious_bloodlust() -> CardDefinition {
    aura(
        "Infectious Bloodlust",
        cost(&[generic(1), r()]),
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 1,
            keywords: vec![Keyword::Haste, Keyword::MustAttack],
            triggers_on_equipment: true,
            triggered_abilities: vec![on_dies(may(
                "Search your library for Infectious Bloodlust?",
                Effect::Search {
                    who: PlayerRef::You,
                    filter: named("Infectious Bloodlust"),
                    to: ZoneDest::Hand(PlayerRef::You),
                },
            ))],
            ..Default::default()
        },
    )
}

/// Viscerid Drone — {1}{U} 1/2. {T}, Sacrifice a creature and a Swamp: Destroy target nonartifact creature. It
/// can't be regenerated. / {T}, Sacrifice a creature and a snow Swamp: Destroy target creature. It can't be
/// regenerated.
pub fn viscerid_drone() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                sac_other_filter: Some((R::Creature, 1)),
                sac_other_may_be_source: true,
                sac_other_second: Some((R::HasLandType(LandType::Swamp), 1)),
                ..tap_act(
                    cost(&[]),
                    Effect::DestroyNoRegen {
                        what: tgt(R::Creature.and(R::Artifact.negate())),
                    },
                )
            },
            ActivatedAbility {
                sac_other_filter: Some((R::Creature, 1)),
                sac_other_may_be_source: true,
                sac_other_second: Some((R::HasLandType(LandType::Swamp).and(R::IsSnow), 1)),
                ..tap_act(
                    cost(&[]),
                    Effect::DestroyNoRegen {
                        what: tgt(R::Creature),
                    },
                )
            },
        ],
        ..creature(
            "Viscerid Drone",
            cost(&[generic(1), u()]),
            vec![CreatureType::Homarid, CreatureType::Drone],
            1,
            2,
        )
    }
}

/// Ohran Yeti — {3}{R} 3/3. {2}{S}: Target snow creature gains first strike until end of turn.
pub fn ohran_yeti() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), snow_mana()]),
            grant_eot(tgt(R::Creature.and(R::IsSnow)), Keyword::FirstStrike),
        )],
        supertypes: vec![Supertype::Snow],
        ..creature(
            "Ohran Yeti",
            cost(&[generic(3), r()]),
            vec![CreatureType::Yeti],
            3,
            3,
        )
    }
}

/// Stalking Yeti — {2}{R}{R} 3/3. When this creature enters, if it's on the battlefield, it deals damage equal to
/// its power to target creature an opponent controls and that creature deals damage equal to its power to this
/// creature. / {2}{S}: Return this creature to its owner's hand. Activate only as a sorcery.
pub fn stalking_yeti() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_if(
            Predicate::SourceOnBattlefield,
            trade_damage(tgt(theirs(R::Creature))),
        )],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(cost(&[generic(2), snow_mana()]), to_hand(Selector::This))
        }],
        supertypes: vec![Supertype::Snow],
        ..creature(
            "Stalking Yeti",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Yeti],
            3,
            3,
        )
    }
}

/// Bant Sojourners — {1}{G}{W}{U} 2/4. When you cycle this card and when this creature dies, you may create a 1/1
/// white Soldier creature token. / Cycling {2}{W}
pub fn bant_sojourners() -> CardDefinition {
    let recruit = || {
        may(
            "Create a 1/1 Soldier?",
            mint(
                n(1),
                token(
                    "Soldier",
                    1,
                    1,
                    vec![Color::White],
                    vec![CreatureType::Soldier],
                ),
            ),
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2), w()]))],
        triggered_abilities: vec![cycled(recruit()), on_dies(recruit())],
        ..creature(
            "Bant Sojourners",
            cost(&[generic(1), g(), w(), u()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            4,
        )
    }
}

/// Hatchet Bully — {3}{R} 3/3. {2}{R}, {T}, Put a -1/-1 counter on a creature you control: This creature deals 2
/// damage to any target.
pub fn hatchet_bully() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            blight_cost: 1,
            ..tap_act(cost(&[generic(2), r()]), dmg(target_any(), n(2)))
        }],
        ..creature(
            "Hatchet Bully",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Wandering Mage — {W}{U}{B} 0/3. {W}, Pay 1 life: Prevent the next 2 damage that would be dealt to target
/// creature this turn. / {U}: Prevent the next 1 damage that would be dealt to target Cleric or Wizard creature
/// this turn. / {B}, Put a -1/-1 counter on a creature you control: Prevent the next 2 damage that would be dealt
/// to target player or planeswalker this turn.
pub fn wandering_mage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                life_cost: 1,
                ..act(cost(&[w()]), shield(tgt(R::Creature), 2))
            },
            act(
                cost(&[u()]),
                shield(
                    tgt(R::Creature.and(kind(CreatureType::Cleric).or(kind(CreatureType::Wizard)))),
                    1,
                ),
            ),
            ActivatedAbility {
                blight_cost: 1,
                ..act(cost(&[b()]), shield(tgt(R::Player.or(R::Planeswalker)), 2))
            },
        ],
        ..creature(
            "Wandering Mage",
            cost(&[w(), u(), b()]),
            vec![
                CreatureType::Human,
                CreatureType::Cleric,
                CreatureType::Wizard,
            ],
            0,
            3,
        )
    }
}

/// Geist of the Lonely Vigil — {1}{W} 2/3. Defender, flying / Delirium — This creature can attack as though it
/// didn't have defender as long as there are four or more card types among cards in your graveyard.
pub fn geist_of_the_lonely_vigil() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Flying],
        static_abilities: vec![stat(
            "Delirium — This creature can attack as though it didn't have defender as long as there are four or more card types among cards in your graveyard.",
            StaticEffect::CanAttackIgnoringDefenderWhile {
                condition: Predicate::DeliriumActive {
                    who: PlayerRef::You,
                },
            },
        )],
        ..creature(
            "Geist of the Lonely Vigil",
            cost(&[generic(1), w()]),
            vec![CreatureType::Spirit, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Atarka Beastbreaker — {1}{G} 2/2. Formidable — {4}{G}: This creature gets +4/+4 until end of turn. Activate only
/// if creatures you control have total power 8 or greater.
pub fn atarka_beastbreaker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::FormidableActive {
                who: PlayerRef::You,
            },
            act(cost(&[generic(4), g()]), pump(Selector::This, 4, 4)),
        )],
        ..creature(
            "Atarka Beastbreaker",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Woodlurker Mimic — {1}{B/G} 2/1. Whenever you cast a spell that's both black and green, this creature has base
/// power and toughness 4/5 until end of turn and gains wither until end of turn.
pub fn woodlurker_mimic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![mimic(
            Color::Black,
            Color::Green,
            4,
            5,
            grant_eot(Selector::This, Keyword::Wither),
        )],
        ..creature(
            "Woodlurker Mimic",
            cost(&[generic(1), hybrid(Color::Black, Color::Green)]),
            vec![CreatureType::Shapeshifter],
            2,
            1,
        )
    }
}

/// Wellgabber Apothecary — {4}{W} 2/3. {1}{W}: Prevent all damage that would be dealt to target tapped Merfolk or
/// Kithkin creature this turn.
pub fn wellgabber_apothecary() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), w()]),
            Effect::PreventAllDamageThisTurn {
                target: tgt(R::Creature
                    .and(R::Tapped)
                    .and(kind(CreatureType::Merfolk).or(kind(CreatureType::Kithkin)))),
                redirect_to: None,
            },
        )],
        ..creature(
            "Wellgabber Apothecary",
            cost(&[generic(4), w()]),
            vec![CreatureType::Merfolk, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Nalathni Dragon — {2}{R}{R} 1/1. Flying; banding / {R}: This creature gets +1/+0 until end of turn. If this
/// ability has been activated four or more times this turn, sacrifice this creature at the beginning of the next
/// end step.
pub fn nalathni_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Banding],
        activated_abilities: vec![ActivatedAbility {
            max_activations_per_turn: Some(u32::MAX),
            ..act(
                cost(&[r()]),
                seq(vec![
                    pump(Selector::This, 1, 0),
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
            "Nalathni Dragon",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Dragon],
            1,
            1,
        )
    }
}

/// Balduvian Hydra — {X}{R}{R} 0/1. This creature enters with X +1/+0 counters on it. / Remove a +1/+0 counter from
/// this creature: Prevent the next 1 damage that would be dealt to it this turn. / {R}{R}{R}: Put a +1/+0 counter
/// on this creature. Activate only during your upkeep.
pub fn balduvian_hydra() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::PlusOnePlusZero, 1)),
                ..act(cost(&[]), shield(Selector::This, 1))
            },
            only_if(
                Predicate::All(vec![
                    your_turn(),
                    Predicate::CurrentStepIs(TurnStep::Upkeep),
                ]),
                act(
                    cost(&[r(), r(), r()]),
                    put(Selector::This, CounterType::PlusOnePlusZero, 1),
                ),
            ),
        ],
        enters_with_counters: Some((CounterType::PlusOnePlusZero, Value::XFromCost)),
        ..creature(
            "Balduvian Hydra",
            cost(&[x(), r(), r()]),
            vec![CreatureType::Hydra],
            0,
            1,
        )
    }
}

/// Craven Hulk — {3}{R} 4/4. This creature can't block alone.
pub fn craven_hulk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlockUnlessOthersBlock(1)],
        ..creature(
            "Craven Hulk",
            cost(&[generic(3), r()]),
            vec![CreatureType::Giant, CreatureType::Coward],
            4,
            4,
        )
    }
}

/// Orcish Conscripts — {R} 2/2. This creature can't attack unless at least two other creatures attack. / This
/// creature can't block unless at least two other creatures block.
pub fn orcish_conscripts() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::CantAttackUnlessOthersAttack(2),
            Keyword::CantBlockUnlessOthersBlock(2),
        ],
        ..creature(
            "Orcish Conscripts",
            cost(&[r()]),
            vec![CreatureType::Orc],
            2,
            2,
        )
    }
}

/// Orgg — {3}{R}{R} 6/6. Trample / This creature can't attack if defending player controls an untapped creature
/// with power 3 or greater. / This creature can't block creatures with power 3 or greater.
pub fn orgg() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Trample,
            Keyword::CantAttackIfDefenderControls(arc(R::Creature
                .and(R::Untapped)
                .and(R::PowerAtLeast(3)))),
            Keyword::CantBlockPowerAtLeast(3),
        ],
        ..creature(
            "Orgg",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Orgg],
            6,
            6,
        )
    }
}

/// Goblin Mutant — {2}{R}{R} 5/3. Trample / This creature can't attack if defending player controls an untapped
/// creature with power 3 or greater. / This creature can't block creatures with power 3 or greater.
pub fn goblin_mutant() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Trample,
            Keyword::CantAttackIfDefenderControls(arc(R::Creature
                .and(R::Untapped)
                .and(R::PowerAtLeast(3)))),
            Keyword::CantBlockPowerAtLeast(3),
        ],
        ..creature(
            "Goblin Mutant",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Goblin, CreatureType::Mutant],
            5,
            3,
        )
    }
}

/// Orcish Veteran — {2}{R} 2/2. This creature can't block white creatures with power 2 or greater. / {R}: This
/// creature gains first strike until end of turn.
pub fn orcish_veteran() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlockMatching(arc(
            color(Color::White).and(R::PowerAtLeast(2))
        ))],
        activated_abilities: vec![act(
            cost(&[r()]),
            grant_eot(Selector::This, Keyword::FirstStrike),
        )],
        ..creature(
            "Orcish Veteran",
            cost(&[generic(2), r()]),
            vec![CreatureType::Orc],
            2,
            2,
        )
    }
}

/// Ironclaw Buzzardiers — {2}{R} 2/2. This creature can't block creatures with power 2 or greater. / {R}: This
/// creature gains flying until end of turn.
pub fn ironclaw_buzzardiers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlockPowerAtLeast(2)],
        activated_abilities: vec![act(
            cost(&[r()]),
            grant_eot(Selector::This, Keyword::Flying),
        )],
        ..creature(
            "Ironclaw Buzzardiers",
            cost(&[generic(2), r()]),
            vec![CreatureType::Orc, CreatureType::Scout],
            2,
            2,
        )
    }
}

/// Sentry Oak — {4}{W} 3/5. Defender / At the beginning of combat on your turn, you may clash with an opponent. If
/// you win, this creature gets +2/+0 and loses defender until end of turn.
pub fn sentry_oak() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        triggered_abilities: vec![on(
            EventKind::StepBegins(TurnStep::BeginCombat),
            EventScope::YourControl,
            may(
                "Clash with an opponent?",
                Effect::ClashWithOpponent {
                    on_win: Box::new(seq(vec![
                        pump(Selector::This, 2, 0),
                        Effect::LoseKeyword {
                            what: Selector::This,
                            keyword: Keyword::Defender,
                            duration: Duration::EndOfTurn,
                        },
                    ])),
                    on_lose: None,
                    with: None,
                },
            ),
        )],
        ..creature(
            "Sentry Oak",
            cost(&[generic(4), w()]),
            vec![CreatureType::Treefolk, CreatureType::Warrior],
            3,
            5,
        )
    }
}

/// Rebellion of the Flamekin — {3}{R}. Whenever you clash, you may pay {1}. If you do, create a 3/1 red Elemental
/// Shaman creature token. If you won, that token gains haste until end of turn.
pub fn rebellion_of_the_flamekin() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::Performed(KeywordAct::Clashed),
            EventScope::YourControl,
            may_pay(
                "Pay {1} to create a 3/1 Elemental Shaman?",
                cost(&[generic(1)]),
                seq(vec![
                    mint(
                        n(1),
                        token(
                            "Elemental Shaman",
                            3,
                            1,
                            vec![Color::Red],
                            vec![CreatureType::Elemental, CreatureType::Shaman],
                        ),
                    ),
                    when(
                        Predicate::ValueAtLeast(Value::TriggerEventAmount, n(1)),
                        grant_eot(Selector::LastCreatedToken, Keyword::Haste),
                    ),
                ]),
            ),
        )],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elemental],
            ..Default::default()
        },
        card_types: vec![CardType::Kindred, CardType::Enchantment],
        ..card(
            "Rebellion of the Flamekin",
            cost(&[generic(3), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Entangling Trap — {1}{W}. Whenever you clash, tap target creature an opponent controls. If you won, that
/// creature doesn't untap during its controller's next untap step.
pub fn entangling_trap() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::Performed(KeywordAct::Clashed),
            EventScope::YourControl,
            seq(vec![
                Effect::Tap {
                    what: tgt(theirs(R::Creature)),
                },
                when(
                    Predicate::ValueAtLeast(Value::TriggerEventAmount, n(1)),
                    Effect::SkipNextUntap {
                        what: Selector::Target(0),
                    },
                ),
            ]),
        )],
        ..card(
            "Entangling Trap",
            cost(&[generic(1), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Magmatic Core — {2}{R}{R}. Cumulative upkeep {1} / At the beginning of your end step, this enchantment deals X
/// damage divided as you choose among any number of target creatures, where X is the number of age counters on it.
pub fn magmatic_core() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[generic(1)],
        )))],
        triggered_abilities: vec![end_step(Effect::DealDamageDivided {
            total: counters_on(Selector::This, CounterType::Age),
            filter: R::Creature,
            max_targets: 20,
            retaliate_to_source: false,
        })],
        ..card(
            "Magmatic Core",
            cost(&[generic(2), r(), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Homarid — {2}{U} 2/2. This creature enters with a tide counter on it. / At the beginning of your upkeep, put a
/// tide counter on this creature. / As long as there is exactly one tide counter on this creature, it gets -1/-1. /
/// As long as there are exactly three tide counters on this creature, it gets +1/+1. / Whenever there are four or
/// more tide counters on this creature, remove all tide counters from it.
pub fn homarid() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(put(Selector::This, CounterType::Tide, 1))],
        static_abilities: vec![
            stat(
                "As long as there is exactly one tide counter on this creature, it gets -1/-1.",
                self_if(
                    Predicate::ValueEquals(counters_on(Selector::This, CounterType::Tide), n(1)),
                    -1,
                    -1,
                    vec![],
                ),
            ),
            stat(
                "As long as there are exactly three tide counters on this creature, it gets +1/+1.",
                self_if(
                    Predicate::ValueEquals(counters_on(Selector::This, CounterType::Tide), n(3)),
                    1,
                    1,
                    vec![],
                ),
            ),
        ],
        enters_with_counters: Some((CounterType::Tide, n(1))),
        state_trigger: Some(StateTriggeredAbility {
            condition: Predicate::SourceHasCountersAtLeast {
                counter: CounterType::Tide,
                n: 4,
            },
            effect: Effect::RemoveCounter {
                what: Selector::This,
                kind: CounterType::Tide,
                amount: counters_on(Selector::This, CounterType::Tide),
            },
        }),
        ..creature(
            "Homarid",
            cost(&[generic(2), u()]),
            vec![CreatureType::Homarid],
            2,
            2,
        )
    }
}

/// Tidal Influence — {2}{U}. Cast this spell only if no permanents named Tidal Influence are on the battlefield. /
/// This enchantment enters with a tide counter on it. / At the beginning of your upkeep, put a tide counter on this
/// enchantment. / As long as there is exactly one tide counter on this enchantment, all blue creatures get -2/-0. /
/// As long as there are exactly three tide counters on this enchantment, all blue creatures get +2/+0. / Whenever
/// there are four or more tide counters on this enchantment, remove all tide counters from it.
pub fn tidal_influence() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(put(Selector::This, CounterType::Tide, 1))],
        static_abilities: vec![
            stat(
                "As long as there is exactly one tide counter on this enchantment, all blue creatures get -2/-0.",
                StaticEffect::PumpTeamIf {
                    condition: Predicate::ValueEquals(
                        counters_on(Selector::This, CounterType::Tide),
                        n(1),
                    ),
                    applies_to: each(R::Creature.and(color(Color::Blue))),
                    power: -2,
                    toughness: 0,
                    keywords: vec![],
                },
            ),
            stat(
                "As long as there are exactly three tide counters on this enchantment, all blue creatures get +2/+0.",
                StaticEffect::PumpTeamIf {
                    condition: Predicate::ValueEquals(
                        counters_on(Selector::This, CounterType::Tide),
                        n(3),
                    ),
                    applies_to: each(R::Creature.and(color(Color::Blue))),
                    power: 2,
                    toughness: 0,
                    keywords: vec![],
                },
            ),
        ],
        cast_condition: Some(not(Predicate::SelectorExists(each(named(
            "Tidal Influence",
        ))))),
        enters_with_counters: Some((CounterType::Tide, n(1))),
        state_trigger: Some(StateTriggeredAbility {
            condition: Predicate::SourceHasCountersAtLeast {
                counter: CounterType::Tide,
                n: 4,
            },
            effect: Effect::RemoveCounter {
                what: Selector::This,
                kind: CounterType::Tide,
                amount: counters_on(Selector::This, CounterType::Tide),
            },
        }),
        ..card(
            "Tidal Influence",
            cost(&[generic(2), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Knollspine Invocation — {1}{R}{R}. {X}, Discard a card with mana value X: This enchantment deals X damage to any
/// target.
pub fn knollspine_invocation() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::ManaValueExactlyXFromCost, 1)),
            ..act(cost(&[x()]), dmg(target_any(), Value::XFromCost))
        }],
        ..card(
            "Knollspine Invocation",
            cost(&[generic(1), r(), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Tattermunge Duo — {2}{R/G} 2/3. Whenever you cast a red spell, this creature gets +1/+1 until end of turn. /
/// Whenever you cast a green spell, this creature gains forestwalk until end of turn.
pub fn tattermunge_duo() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            you_cast(color(Color::Red), pump(Selector::This, 1, 1)),
            you_cast(
                color(Color::Green),
                grant_eot(Selector::This, Keyword::Landwalk(LandType::Forest)),
            ),
        ],
        ..creature(
            "Tattermunge Duo",
            cost(&[generic(2), hybrid(Color::Red, Color::Green)]),
            vec![
                CreatureType::Goblin,
                CreatureType::Warrior,
                CreatureType::Shaman,
            ],
            2,
            3,
        )
    }
}

/// River's Grasp — {3}{U/B}. If {U} was spent to cast this spell, return up to one target creature to its owner's
/// hand. If {B} was spent to cast this spell, target player reveals their hand, you choose a nonland card from it,
/// then that player discards that card.
pub fn rivers_grasp() -> CardDefinition {
    card(
        "River's Grasp",
        cost(&[generic(3), hybrid(Color::Blue, Color::Black)]),
        CardType::Sorcery,
        seq(vec![
            when(
                Predicate::ManaSpentOfColorAtLeast {
                    color: Color::Blue,
                    at_least: 1,
                },
                Effect::OptionalTargets {
                    min: 0,
                    body: Box::new(to_hand(tgt(R::Creature))),
                },
            ),
            when(
                Predicate::ManaSpentOfColorAtLeast {
                    color: Color::Black,
                    at_least: 1,
                },
                Effect::DiscardChosen {
                    from: Selector::TargetFiltered {
                        slot: 1,
                        filter: R::Player,
                    },
                    count: n(1),
                    filter: R::Nonland,
                },
            ),
        ]),
    )
}

/// Ral's Staticaster — {2}{U}{R} 3/3. Trample / Whenever this creature attacks, if you control a Ral planeswalker,
/// this creature gets +1/+0 for each card in your hand until end of turn.
pub fn rals_staticaster() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![intervening_if(on_attack(when(
            has_walker(PlaneswalkerSubtype::Ral),
            pump_by(Selector::This, Value::HandSizeOf(PlayerRef::You), n(0)),
        )))],
        ..creature(
            "Ral's Staticaster",
            cost(&[generic(2), u(), r()]),
            vec![CreatureType::Lizard, CreatureType::Wizard],
            3,
            3,
        )
    }
}

/// Elkin Bottle — {3}. {3}, {T}: Exile the top card of your library. Until the beginning of your next upkeep, you
/// may play that card.
pub fn elkin_bottle() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(3)]),
            Effect::ExileTopAndGrantMayPlay {
                who: PlayerRef::You,
                count: n(1),
                duration: MayPlayDuration::UntilSeatsNextTurn { seat: 0 },
                pay_any_color: false,
                max_mana_value: None,
                pay_own_cost: true,
                uncast_penalty: None,
            },
        )],
        ..card(
            "Elkin Bottle",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Thick-Skinned Goblin — {1}{R} 2/1. You may pay {0} rather than pay the echo cost for permanents you control. /
/// {R}: This creature gains protection from red until end of turn.
pub fn thick_skinned_goblin() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[r()]),
            grant_eot(Selector::This, Keyword::Protection(Color::Red)),
        )],
        static_abilities: vec![stat(
            "You may pay {0} rather than pay the echo cost for permanents you control.",
            StaticEffect::EchoCostsZero,
        )],
        ..creature(
            "Thick-Skinned Goblin",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            2,
            1,
        )
    }
}

/// Soldevi Golem — {4} 5/3. This creature doesn't untap during your untap step. / At the beginning of your upkeep,
/// you may untap target tapped creature an opponent controls. If you do, untap this creature.
pub fn soldevi_golem() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(may(
            "Untap target creature to untap Soldevi Golem?",
            seq(vec![
                untap(tgt(theirs(R::Creature.and(R::Tapped)))),
                untap(Selector::This),
            ]),
        ))],
        static_abilities: vec![stat(
            "This creature doesn't untap during your untap step.",
            StaticEffect::PreventUntap {
                applies_to: Selector::This,
            },
        )],
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(
            "Soldevi Golem",
            cost(&[generic(4)]),
            vec![CreatureType::Golem],
            5,
            3,
        )
    }
}

/// Tourach's Gate — {1}{B}{B}. Enchant land you control / Sacrifice a Thrull: Put three time counters on this Aura.
/// / At the beginning of your upkeep, remove a time counter from this Aura. If there are no time counters on this
/// Aura, sacrifice it. / Tap enchanted land: Attacking creatures you control get +2/-1 until end of turn. Activate
/// only if enchanted land is untapped.
pub fn tourachs_gate() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(seq(vec![
            shed(Selector::This, CounterType::Time, 1),
            when(
                not(Predicate::SourceHasCountersAtLeast {
                    counter: CounterType::Time,
                    n: 1,
                }),
                Effect::SacrificeSource,
            ),
        ]))],
        activated_abilities: vec![
            ActivatedAbility {
                sac_other_may_be_source: true,
                sac_other_filter: Some((kind(CreatureType::Thrull), 1)),
                ..act(cost(&[]), put(Selector::This, CounterType::Time, 3))
            },
            ActivatedAbility {
                tap_other_filter: Some(R::IsHostOfSource),
                ..act(
                    cost(&[]),
                    pump(each(yours(R::Creature.and(R::IsAttacking))), 2, -1),
                )
            },
        ],
        ..aura(
            "Tourach's Gate",
            cost(&[generic(1), b(), b()]),
            R::Land.and(R::ControlledByYou),
            EquipBonus::default(),
        )
    }
}

/// Fiery Bombardment — {1}{R}. Chroma — {2}, Sacrifice a creature: This enchantment deals damage to any target
/// equal to the number of red mana symbols in the sacrificed creature's mana cost.
pub fn fiery_bombardment() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Creature, 1)),
            ..act(
                cost(&[generic(2)]),
                dmg(
                    target_any(),
                    Value::ManaSymbolsIn {
                        what: arc(Selector::SacrificedCard),
                        color: Color::Red,
                    },
                ),
            )
        }],
        ..card(
            "Fiery Bombardment",
            cost(&[generic(1), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Krovikan Plague — {2}{B}. Enchant non-Wall creature you control / When this Aura enters, draw a card at the
/// beginning of the next turn's upkeep. / Tap enchanted creature: This Aura deals 1 damage to any target. Put a
/// -0/-1 counter on enchanted creature. Activate only if enchanted creature is untapped.
pub fn krovikan_plague() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(next_upkeep(draw(1)))],
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(R::IsHostOfSource),
            ..act(
                cost(&[]),
                seq(vec![
                    dmg(target_any(), n(1)),
                    put(enchanted(), CounterType::MinusZeroMinusOne, 1),
                ]),
            )
        }],
        ..aura(
            "Krovikan Plague",
            cost(&[generic(2), b()]),
            yours(R::Creature.and(kind(CreatureType::Wall).negate())),
            EquipBonus::default(),
        )
    }
}

/// Efreet Weaponmaster — {3}{U}{R}{W} 4/3. First strike / When this creature enters or is turned face up, another
/// target creature you control gets +3/+0 until end of turn. / Morph {2}{U}{R}{W}
pub fn efreet_weaponmaster() -> CardDefinition {
    let arm = || pump(tgt(yours(R::Creature.and(R::OtherThanSource))), 3, 0);
    CardDefinition {
        keywords: vec![
            Keyword::FirstStrike,
            Keyword::Morph(cost(&[generic(2), u(), r(), w()])),
        ],
        triggered_abilities: vec![etb(arm()), turned_up(arm())],
        ..creature(
            "Efreet Weaponmaster",
            cost(&[generic(3), u(), r(), w()]),
            vec![CreatureType::Efreet, CreatureType::Monk],
            4,
            3,
        )
    }
}

/// Illusionary Presence — {1}{U}{U} 2/2. Cumulative upkeep {U} / At the beginning of your upkeep, choose a land
/// type. This creature gains landwalk of the chosen type until end of turn.
pub fn illusionary_presence() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[u()],
        )))],
        triggered_abilities: vec![upkeep(Effect::GrantChosenTypeLandwalk {
            what: Selector::This,
            duration: Duration::EndOfTurn,
        })],
        ..creature(
            "Illusionary Presence",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Illusion],
            2,
            2,
        )
    }
}

/// Fleshformer — {2}{B} 2/2. {W}{U}{B}{R}{G}: This creature gets +2/+2 and gains fear until end of turn. Target
/// creature gets -2/-2 until end of turn. Activate only during your turn.
pub fn fleshformer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            your_turn(),
            act(
                cost(&[w(), u(), b(), r(), g()]),
                seq(vec![
                    pump(tgt(R::Creature), -2, -2),
                    pump(Selector::This, 2, 2),
                    grant_eot(Selector::This, Keyword::Fear),
                ]),
            ),
        )],
        ..creature(
            "Fleshformer",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Phobian Phantasm — {1}{B}{B} 3/3. Flying; fear / Cumulative upkeep {B}
pub fn phobian_phantasm() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::Fear,
            Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[b()]))),
        ],
        ..creature(
            "Phobian Phantasm",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Illusion],
            3,
            3,
        )
    }
}

/// Ana Battlemage — {2}{G} 2/2. Kicker {2}{U} and/or {1}{B} / When this creature enters, if it was kicked with its
/// {2}{U} kicker, target player discards three cards. / When this creature enters, if it was kicked with its {1}{B}
/// kicker, tap target untapped creature and that creature deals damage equal to its power to its controller.
pub fn ana_battlemage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            filtered(
                etb(discards(tgt(R::Player), 3, false)),
                Predicate::SpellWasKickedWith(0),
            ),
            filtered(
                etb(seq(vec![
                    Effect::Tap {
                        what: tgt(R::Creature.and(R::Untapped)),
                    },
                    Effect::DealDamageEqualToPower {
                        source: Selector::Target(0),
                        target: player(PlayerRef::ControllerOf(arc(Selector::Target(0)))),
                    },
                ])),
                Predicate::SpellWasKickedWith(1),
            ),
        ],
        kicker_options: vec![cost(&[generic(2), u()]), cost(&[generic(1), b()])],
        ..creature(
            "Ana Battlemage",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Staff of the Ages — {3}. Creatures with landwalk abilities can be blocked as though they didn't have those
/// abilities.
pub fn staff_of_the_ages() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Creatures with landwalk abilities can be blocked as though they didn't have those abilities.",
            StaticEffect::AllLandwalkIgnored,
        )],
        ..card(
            "Staff of the Ages",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Tunnel — {R}. Destroy target Wall. It can't be regenerated.
pub fn tunnel() -> CardDefinition {
    card(
        "Tunnel",
        cost(&[r()]),
        CardType::Instant,
        Effect::DestroyNoRegen {
            what: tgt(kind(CreatureType::Wall)),
        },
    )
}

/// Word of Blasting — {1}{R}. Destroy target Wall. It can't be regenerated. Word of Blasting deals damage equal to
/// that Wall's mana value to the Wall's controller.
pub fn word_of_blasting() -> CardDefinition {
    card(
        "Word of Blasting",
        cost(&[generic(1), r()]),
        CardType::Instant,
        seq(vec![
            Effect::DestroyNoRegen {
                what: tgt(kind(CreatureType::Wall)),
            },
            dmg(
                player(PlayerRef::ControllerOf(arc(Selector::Target(0)))),
                Value::ManaValueOf(arc(Selector::Target(0))),
            ),
        ]),
    )
}

/// Trip Wire — {2}{G}. Destroy target creature with horsemanship.
pub fn trip_wire() -> CardDefinition {
    card(
        "Trip Wire",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        destroy(tgt(R::Creature.and(R::HasKeyword(Keyword::Horsemanship)))),
    )
}

/// Weldfast Engineer — {1}{B}{R} 3/3. At the beginning of combat on your turn, target artifact creature you control
/// gets +2/+0 until end of turn.
pub fn weldfast_engineer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::StepBegins(TurnStep::BeginCombat),
            EventScope::YourControl,
            pump(tgt(yours(R::Creature.and(R::Artifact))), 2, 0),
        )],
        ..creature(
            "Weldfast Engineer",
            cost(&[generic(1), b(), r()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            3,
            3,
        )
    }
}

/// Brutal Nightstalker — {3}{B}{B} 3/2. When this creature enters, you may have target opponent discard a card.
pub fn brutal_nightstalker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Have target opponent discard a card?",
            on_target_opponent(discards(player(PlayerRef::Target(0)), 1, false)),
        ))],
        ..creature(
            "Brutal Nightstalker",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Nightstalker],
            3,
            2,
        )
    }
}

/// Plant Elemental — {1}{G} 3/4. When this creature enters, sacrifice it unless you sacrifice a Forest.
pub fn plant_elemental() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::SacrificeSourceUnlessSacrifice {
            filter: R::HasLandType(LandType::Forest),
            count: 1,
        })],
        ..creature(
            "Plant Elemental",
            cost(&[generic(1), g()]),
            vec![CreatureType::Plant, CreatureType::Elemental],
            3,
            4,
        )
    }
}

/// Raven's Run Dragoon — {2}{G/W}{G/W} 3/3. This creature can't be blocked by black creatures.
pub fn ravens_run_dragoon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(color(Color::Black)))],
        ..creature(
            "Raven's Run Dragoon",
            cost(&[
                generic(2),
                hybrid(Color::Green, Color::White),
                hybrid(Color::Green, Color::White),
            ]),
            vec![CreatureType::Elf, CreatureType::Knight],
            3,
            3,
        )
    }
}

/// Wanderbrine Rootcutters — {2}{U/B}{U/B} 3/3. This creature can't be blocked by green creatures.
pub fn wanderbrine_rootcutters() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(color(Color::Green)))],
        ..creature(
            "Wanderbrine Rootcutters",
            cost(&[
                generic(2),
                hybrid(Color::Blue, Color::Black),
                hybrid(Color::Blue, Color::Black),
            ]),
            vec![CreatureType::Merfolk, CreatureType::Rogue],
            3,
            3,
        )
    }
}

/// Sootwalkers — {2}{B/R}{B/R} 3/3. This creature can't be blocked by white creatures.
pub fn sootwalkers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(color(Color::White)))],
        ..creature(
            "Sootwalkers",
            cost(&[
                generic(2),
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
            ]),
            vec![CreatureType::Elemental, CreatureType::Rogue],
            3,
            3,
        )
    }
}

/// Stone Spirit — {4}{R} 4/3. This creature can't be blocked by creatures with flying.
pub fn stone_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(arc(R::HasKeyword(
            Keyword::Flying,
        )))],
        ..creature(
            "Stone Spirit",
            cost(&[generic(4), r()]),
            vec![CreatureType::Elemental, CreatureType::Spirit],
            4,
            3,
        )
    }
}

/// Putrid Cyclops — {2}{B} 3/3. When this creature enters, scry 1, then reveal the top card of your library. This
/// creature gets -X/-X until end of turn, where X is that card's mana value.
pub fn putrid_cyclops() -> CardDefinition {
    let top_mv = || {
        Value::Negate(arc(Value::ManaValueOf(arc(Selector::TopOfLibrary {
            who: PlayerRef::You,
            count: n(1),
        }))))
    };
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            Effect::Scry {
                who: PlayerRef::You,
                amount: n(1),
            },
            Effect::RevealTopCard {
                who: PlayerRef::You,
            },
            pump_by(Selector::This, top_mv(), top_mv()),
        ]))],
        ..creature(
            "Putrid Cyclops",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Cyclops],
            3,
            3,
        )
    }
}

/// Grizzled Wolverine — {1}{R}{R} 2/2. {R}: This creature gets +2/+0 until end of turn. Activate only during the
/// declare blockers step, only if at least one creature is blocking this creature, and only once each turn.
pub fn grizzled_wolverine() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..only_if(
                Predicate::All(vec![
                    Predicate::CurrentStepIs(TurnStep::DeclareBlockers),
                    Predicate::ValueAtLeast(Value::BlockersOf(arc(Selector::This)), n(1)),
                ]),
                act(cost(&[r()]), pump(Selector::This, 2, 0)),
            )
        }],
        ..creature(
            "Grizzled Wolverine",
            cost(&[generic(1), r(), r()]),
            vec![CreatureType::Wolverine],
            2,
            2,
        )
    }
}

/// Renewing Dawn — {1}{W}. You gain 2 life for each Mountain target opponent controls.
pub fn renewing_dawn() -> CardDefinition {
    card(
        "Renewing Dawn",
        cost(&[generic(1), w()]),
        CardType::Sorcery,
        on_target_opponent(gain_by(Value::Times(
            arc(n(2)),
            arc(Value::PermanentCountControlledByMatching(
                PlayerRef::Target(0),
                R::HasLandType(LandType::Mountain),
            )),
        ))),
    )
}

/// Elvish Healer — {2}{W} 1/2. {T}: Prevent the next 1 damage that would be dealt to any target this turn. If it's
/// a green creature, prevent the next 2 damage instead.
pub fn elvish_healer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::Creature.and(color(Color::Green)),
                },
                then: Box::new(shield(target_any(), 2)),
                else_: Box::new(shield(target_any(), 1)),
            },
        )],
        ..creature(
            "Elvish Healer",
            cost(&[generic(2), w()]),
            vec![CreatureType::Elf, CreatureType::Cleric],
            1,
            2,
        )
    }
}

/// Crag Puca — {U/R}{U/R}{U/R} 2/4. {U/R}: Switch this creature's power and toughness until end of turn.
pub fn crag_puca() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[hybrid(Color::Blue, Color::Red)]),
            Effect::SwitchPT {
                what: Selector::This,
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature(
            "Crag Puca",
            cost(&[
                hybrid(Color::Blue, Color::Red),
                hybrid(Color::Blue, Color::Red),
                hybrid(Color::Blue, Color::Red),
            ]),
            vec![CreatureType::Shapeshifter],
            2,
            4,
        )
    }
}

/// Village Survivors — {4}{G} 4/5. Vigilance / Fateful hour — As long as you have 5 or less life, other creatures
/// you control have vigilance.
pub fn village_survivors() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        static_abilities: vec![stat(
            "Fateful hour — As long as you have 5 or less life, other creatures you control have vigilance.",
            StaticEffect::PumpTeamIf {
                condition: Predicate::PlayerLifeAtMost {
                    who: PlayerRef::You,
                    life: 5,
                },
                applies_to: each(yours(R::Creature.and(R::OtherThanSource))),
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::Vigilance],
            },
        )],
        ..creature(
            "Village Survivors",
            cost(&[generic(4), g()]),
            vec![CreatureType::Human],
            4,
            5,
        )
    }
}

/// Fettergeist — {2}{U} 3/4. Flying / At the beginning of your upkeep, sacrifice this creature unless you pay {1}
/// for each other creature you control.
pub fn fettergeist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![upkeep(Effect::SacrificeSourceUnlessPayValue {
            generic: how_many(yours(R::Creature.and(R::OtherThanSource))),
        })],
        ..creature(
            "Fettergeist",
            cost(&[generic(2), u()]),
            vec![CreatureType::Spirit],
            3,
            4,
        )
    }
}

/// Resounding Scream — {2}{B}. Target player discards a card at random. / Cycling {5}{U}{B}{R} / When you cycle
/// this card, target player discards two cards at random.
pub fn resounding_scream() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(5), u(), b(), r()]))],
        triggered_abilities: vec![cycled(discards(tgt(R::Player), 2, true))],
        ..card(
            "Resounding Scream",
            cost(&[generic(2), b()]),
            CardType::Sorcery,
            discards(tgt(R::Player), 1, true),
        )
    }
}

/// Valorous Charge — {1}{W}{W}. White creatures get +2/+0 until end of turn.
pub fn valorous_charge() -> CardDefinition {
    card(
        "Valorous Charge",
        cost(&[generic(1), w(), w()]),
        CardType::Sorcery,
        pump(each(R::Creature.and(color(Color::White))), 2, 0),
    )
}

/// Sound the Call — {2}{G}. Create a 1/1 green Wolf creature token. It has "This token gets +1/+1 for each card
/// named Sound the Call in each graveyard."
pub fn sound_the_call() -> CardDefinition {
    card(
        "Sound the Call",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        mint(
            n(1),
            TokenDefinition {
                static_abilities: vec![stat(
                    "This token gets +1/+1 for each card named Sound the Call in each graveyard.",
                    StaticEffect::PumpSelfByValue {
                        amount: Value::CardsInAllGraveyardsMatching {
                            filter: named("Sound the Call"),
                        },
                        per_power: 1,
                        per_toughness: 1,
                    },
                )],
                ..token("Wolf", 1, 1, vec![Color::Green], vec![CreatureType::Wolf])
            },
        ),
    )
}

/// Ronom Hulk — {4}{G} 5/6. Protection from snow / Cumulative upkeep {1}
pub fn ronom_hulk() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(1)]))),
            Keyword::ProtectionFromMatching(arc(R::IsSnow)),
        ],
        ..creature(
            "Ronom Hulk",
            cost(&[generic(4), g()]),
            vec![CreatureType::Beast],
            5,
            6,
        )
    }
}

/// Wilderness Hypnotist — {2}{U}{U} 1/3. {T}: Target red or green creature gets -2/-0 until end of turn.
pub fn wilderness_hypnotist() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            pump(
                tgt(R::Creature.and(color(Color::Red).or(color(Color::Green)))),
                -2,
                0,
            ),
        )],
        ..creature(
            "Wilderness Hypnotist",
            cost(&[generic(2), u(), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            1,
            3,
        )
    }
}

/// Quill-Slinger Boggart — {3}{B} 3/2. Whenever a player casts a Kithkin spell, you may have target player lose 1
/// life.
pub fn quill_slinger_boggart() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                may("Have target player lose 1 life?", lose(tgt(R::Player), 1)),
            ),
            Predicate::CastSpellMatches(kind(CreatureType::Kithkin)),
        )],
        ..creature(
            "Quill-Slinger Boggart",
            cost(&[generic(3), b()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Icatian Lieutenant — {W}{W} 1/2. {1}{W}: Target Soldier creature gets +1/+0 until end of turn.
pub fn icatian_lieutenant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), w()]),
            pump(tgt(R::Creature.and(kind(CreatureType::Soldier))), 1, 0),
        )],
        ..creature(
            "Icatian Lieutenant",
            cost(&[w(), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            1,
            2,
        )
    }
}

/// Lurking Nightstalker — {B}{B} 1/1. Whenever this creature attacks, it gets +2/+0 until end of turn.
pub fn lurking_nightstalker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(pump(Selector::This, 2, 0))],
        ..creature(
            "Lurking Nightstalker",
            cost(&[b(), b()]),
            vec![CreatureType::Nightstalker],
            1,
            1,
        )
    }
}

/// Bramblefort Fink — {1}{G} 2/2. {8}: This creature has base power and toughness 10/10 until end of turn. Activate
/// only if you control an Oko planeswalker.
pub fn bramblefort_fink() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            has_walker(PlaneswalkerSubtype::Oko),
            act(cost(&[generic(8)]), base_pt(Selector::This, 10, 10)),
        )],
        ..creature(
            "Bramblefort Fink",
            cost(&[generic(1), g()]),
            vec![CreatureType::Ouphe],
            2,
            2,
        )
    }
}

/// Rampaging Cyclops — {3}{R} 4/4. This creature gets -2/-0 as long as two or more creatures are blocking it.
pub fn rampaging_cyclops() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature gets -2/-0 as long as two or more creatures are blocking it.",
            self_if(
                Predicate::ValueAtLeast(Value::BlockersOf(arc(Selector::This)), n(2)),
                -2,
                0,
                vec![],
            ),
        )],
        ..creature(
            "Rampaging Cyclops",
            cost(&[generic(3), r()]),
            vec![CreatureType::Cyclops],
            4,
            4,
        )
    }
}

/// Foul Spirit — {2}{B} 3/2. Flying / When this creature enters, sacrifice a land.
pub fn foul_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Sacrifice {
            who: Selector::You,
            count: n(1),
            filter: R::Land,
        })],
        ..creature(
            "Foul Spirit",
            cost(&[generic(2), b()]),
            vec![CreatureType::Spirit],
            3,
            2,
        )
    }
}

/// Undying Beast — {3}{B} 3/2. When this creature dies, put it on top of its owner's library.
pub fn undying_beast() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(on_top(Selector::This))],
        ..creature(
            "Undying Beast",
            cost(&[generic(3), b()]),
            vec![CreatureType::Beast],
            3,
            2,
        )
    }
}

/// Return of the Nightstalkers — {5}{B}{B}. Return all Nightstalker permanent cards from your graveyard to the
/// battlefield. Then destroy all Swamps you control.
pub fn return_of_the_nightstalkers() -> CardDefinition {
    card(
        "Return of the Nightstalkers",
        cost(&[generic(5), b(), b()]),
        CardType::Sorcery,
        seq(vec![
            Effect::Move {
                what: Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: Zone::Graveyard,
                    filter: R::PermanentCard.and(kind(CreatureType::Nightstalker)),
                },
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: false,
                },
            },
            destroy(each(yours(R::HasLandType(LandType::Swamp)))),
        ]),
    )
}

/// Mystic Might — {U}. Enchant land you control / Cumulative upkeep {1}{U} / Enchanted land has "{T}: Target
/// creature gets +2/+2 until end of turn."
pub fn mystic_might() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(
            &[generic(1), u()],
        )))],
        ..aura(
            "Mystic Might",
            cost(&[u()]),
            R::Land.and(R::ControlledByYou),
            EquipBonus {
                activated_abilities: vec![tap_act(cost(&[]), pump(tgt(R::Creature), 2, 2))],
                ..Default::default()
            },
        )
    }
}

/// Mountain Titan — {2}{B}{R} 2/2. {1}{R}{R}: Until end of turn, whenever you cast a black spell, put a +1/+1
/// counter on this creature.
pub fn mountain_titan() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), r(), r()]),
            Effect::GrantTriggeredAbility {
                what: Selector::This,
                trigger: Box::new(you_cast(color(Color::Black), grow(Selector::This, 1))),
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature(
            "Mountain Titan",
            cost(&[generic(2), b(), r()]),
            vec![CreatureType::Giant],
            2,
            2,
        )
    }
}

/// Kjeldoran Pride — {1}{W}. Enchant creature / Enchanted creature gets +1/+2. / {2}{U}: Attach this Aura to target
/// creature other than enchanted creature.
pub fn kjeldoran_pride() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), u()]),
            Effect::Attach {
                what: Selector::This,
                to: tgt(R::Creature.and(R::IsHostOfSource.negate())),
            },
        )],
        ..aura(
            "Kjeldoran Pride",
            cost(&[generic(1), w()]),
            R::Creature,
            EquipBonus {
                power: 1,
                toughness: 2,
                ..Default::default()
            },
        )
    }
}

/// Durkwood Tracker — {4}{G} 4/3. {1}{G}, {T}: If this creature is on the battlefield, it deals damage equal to its
/// power to target attacking creature. That creature deals damage equal to its power to this creature.
pub fn durkwood_tracker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(1), g()]),
            when(
                Predicate::SourceOnBattlefield,
                trade_damage(tgt(R::Creature.and(R::IsAttacking))),
            ),
        )],
        ..creature(
            "Durkwood Tracker",
            cost(&[generic(4), g()]),
            vec![CreatureType::Giant],
            4,
            3,
        )
    }
}

/// Wormwood Dryad — {2}{G} 3/1. {G}: This creature gains forestwalk until end of turn and deals 1 damage to you. /
/// {B}: This creature gains swampwalk until end of turn and deals 1 damage to you.
pub fn wormwood_dryad() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            act(
                cost(&[g()]),
                seq(vec![
                    grant_eot(Selector::This, Keyword::Landwalk(LandType::Forest)),
                    dmg(Selector::You, n(1)),
                ]),
            ),
            act(
                cost(&[b()]),
                seq(vec![
                    grant_eot(Selector::This, Keyword::Landwalk(LandType::Swamp)),
                    dmg(Selector::You, n(1)),
                ]),
            ),
        ],
        ..creature(
            "Wormwood Dryad",
            cost(&[generic(2), g()]),
            vec![CreatureType::Dryad],
            3,
            1,
        )
    }
}

/// Trained Cheetah — {2}{G} 2/2. Whenever this creature becomes blocked, it gets +1/+1 until end of turn.
pub fn trained_cheetah() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::BecomesBlocked,
            pump(Selector::This, 1, 1),
        )],
        ..creature(
            "Trained Cheetah",
            cost(&[generic(2), g()]),
            vec![CreatureType::Cat],
            2,
            2,
        )
    }
}

/// Town Sentry — {2}{W} 2/2. Whenever this creature blocks, it gets +0/+2 until end of turn.
pub fn town_sentry() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![blocks(pump(Selector::This, 0, 2))],
        ..creature(
            "Town Sentry",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Soul Shred — {3}{B}{B}. Soul Shred deals 3 damage to target nonblack creature. You gain 3 life.
pub fn soul_shred() -> CardDefinition {
    card(
        "Soul Shred",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        seq(vec![
            dmg(tgt(R::Creature.and(color(Color::Black).negate())), n(3)),
            gain(3),
        ]),
    )
}

/// Cylian Sunsinger — {1}{G} 2/2. {R}{G}{W}: This creature and each other creature with the same name as it get
/// +3/+3 until end of turn.
pub fn cylian_sunsinger() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[r(), g(), w()]),
            pump(
                Selector::Both(
                    arc(Selector::This),
                    arc(each(
                        R::Creature
                            .and(R::OtherThanSource)
                            .and(R::SharesNameWithSource),
                    )),
                ),
                3,
                3,
            ),
        )],
        ..creature(
            "Cylian Sunsinger",
            cost(&[generic(1), g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Orcish Healer — {R}{R} 1/1. {R}{R}, {T}: Target creature can't be regenerated this turn. / {B}{B}{R}, {T}:
/// Regenerate target black or green creature. / {R}{G}{G}, {T}: Regenerate target black or green creature.
pub fn orcish_healer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(
                cost(&[r(), r()]),
                Effect::CantBeRegeneratedThisTurn {
                    what: tgt(R::Creature),
                },
            ),
            tap_act(
                cost(&[b(), b(), r()]),
                Effect::Regenerate {
                    what: tgt(R::Creature.and(color(Color::Black).or(color(Color::Green)))),
                },
            ),
            tap_act(
                cost(&[r(), g(), g()]),
                Effect::Regenerate {
                    what: tgt(R::Creature.and(color(Color::Black).or(color(Color::Green)))),
                },
            ),
        ],
        ..creature(
            "Orcish Healer",
            cost(&[r(), r()]),
            vec![CreatureType::Orc, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Smoke Teller — {1}{G} 2/2. {1}{U}: Look at target face-down creature.
pub fn smoke_teller() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), u()]),
            Effect::LookAtFaceDown {
                what: tgt(R::Creature.and(R::FaceDown)),
            },
        )],
        ..creature(
            "Smoke Teller",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Noggle Bridgebreaker — {2}{U/R}{U/R} 4/3. When this creature enters, return a land you control to its owner's
/// hand.
pub fn noggle_bridgebreaker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(choose_one_then(
            each(yours(R::Land)),
            PlayerRef::You,
            to_hand(chosen_one()),
        ))],
        ..creature(
            "Noggle Bridgebreaker",
            cost(&[
                generic(2),
                hybrid(Color::Blue, Color::Red),
                hybrid(Color::Blue, Color::Red),
            ]),
            vec![CreatureType::Noggle, CreatureType::Rogue],
            4,
            3,
        )
    }
}

/// Whimwader — {4}{U} 6/4. This creature can't attack unless defending player controls a blue permanent.
pub fn whimwader() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CanAttackOnlyIfDefenderControls(arc(color(
            Color::Blue,
        )))],
        ..creature(
            "Whimwader",
            cost(&[generic(4), u()]),
            vec![CreatureType::Elemental],
            6,
            4,
        )
    }
}

/// Skittering Monstrosity — {3}{B}{B} 5/5. When you cast a creature spell, sacrifice this creature.
pub fn skittering_monstrosity() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![you_cast(R::Creature, Effect::SacrificeSource)],
        ..creature(
            "Skittering Monstrosity",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Horror],
            5,
            5,
        )
    }
}

/// Phantasmal Fiend — {3}{B} 1/5. {B}: This creature gets +1/-1 until end of turn. / {1}{U}: Switch this creature's
/// power and toughness until end of turn.
pub fn phantasmal_fiend() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[b()]), pump(Selector::This, 1, -1)),
            act(
                cost(&[generic(1), u()]),
                Effect::SwitchPT {
                    what: Selector::This,
                    duration: Duration::EndOfTurn,
                },
            ),
        ],
        ..creature(
            "Phantasmal Fiend",
            cost(&[generic(3), b()]),
            vec![CreatureType::Illusion],
            1,
            5,
        )
    }
}

/// Bone Shaman — {2}{R}{R} 3/3. {B}: Until end of turn, this creature gains "Creatures dealt damage by this
/// creature this turn can't be regenerated this turn."
pub fn bone_shaman() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[b()]),
            Effect::GrantDamageDeniesRegenerationThisTurn {
                what: Selector::This,
            },
        )],
        ..creature(
            "Bone Shaman",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Giant, CreatureType::Shaman],
            3,
            3,
        )
    }
}

/// Soldevi Heretic — {2}{U} 2/2. {W}, {T}: Prevent the next 2 damage that would be dealt to target creature this
/// turn. Target opponent may draw a card.
pub fn soldevi_heretic() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[w()]),
            seq(vec![
                shield(tgt(R::Creature), 2),
                Effect::MayDoBy {
                    who: PlayerRef::Target(1),
                    description: "Draw a card?".into(),
                    body: Box::new(Effect::Draw {
                        who: Selector::TargetFiltered {
                            slot: 1,
                            filter: R::OpponentPlayer,
                        },
                        amount: n(1),
                    }),
                },
            ]),
        )],
        ..creature(
            "Soldevi Heretic",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Venomous Breath — {3}{G}. Choose target creature. At this turn's next end of combat, destroy all creatures that
/// blocked or were blocked by it this turn.
pub fn venomous_breath() -> CardDefinition {
    card(
        "Venomous Breath",
        cost(&[generic(3), g()]),
        CardType::Instant,
        Effect::AtEndOfCombat {
            body: Box::new(destroy(Selector::BlockPartnersThisTurn(arc(tgt(
                R::Creature,
            ))))),
        },
    )
}

/// Specter's Shriek — {B}. Target opponent reveals their hand. You may choose a nonland card from it. If you do,
/// that player exiles that card. If a nonblack card is exiled this way, exile a card from your hand.
pub fn specters_shriek() -> CardDefinition {
    card(
        "Specter's Shriek",
        cost(&[b()]),
        CardType::Sorcery,
        on_target_opponent(seq(vec![
            Effect::MayPickFromHand { body: Box::new(Effect::ExileChosenFromHand {
                from: player(PlayerRef::Target(0)),
                count: n(1),
                filter: R::Nonland,
                link_to_source: false,
                face_down: false,
            }) },
            when(
                Predicate::SelectorExists(Selector::ExiledThisResolution {
                    filter: color(Color::Black).negate(),
                }),
                Effect::ExileFromHand {
                    who: Selector::You,
                    amount: n(1),
                },
            ),
        ])),
    )
}

/// Imperial Mask — {4}{W}. When this enchantment enters, if it's not a token, each of your teammates creates a
/// token that's a copy of this enchantment. / You have hexproof.
pub fn imperial_mask() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_if(
            Predicate::EntityMatches {
                what: Selector::This,
                filter: R::NotToken,
            },
            Effect::EachPlayerDoes {
                who: PlayerRef::EachTeammate,
                body: Box::new(token_copy_of(PlayerRef::You, n(1), Selector::This)),
            },
        )],
        static_abilities: vec![stat(
            "You have hexproof.",
            StaticEffect::ControllerHasHexproof,
        )],
        ..card(
            "Imperial Mask",
            cost(&[generic(4), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Cankerous Thirst — {3}{B/G}. If {B} was spent to cast this spell, you may have target creature get -3/-3 until
/// end of turn. If {G} was spent to cast this spell, you may have target creature get +3/+3 until end of turn.
pub fn cankerous_thirst() -> CardDefinition {
    card(
        "Cankerous Thirst",
        cost(&[generic(3), hybrid(Color::Black, Color::Green)]),
        CardType::Instant,
        seq(vec![
            when(
                Predicate::ManaSpentOfColorAtLeast {
                    color: Color::Black,
                    at_least: 1,
                },
                may("Give -3/-3?", pump(tgt(R::Creature), -3, -3)),
            ),
            when(
                Predicate::ManaSpentOfColorAtLeast {
                    color: Color::Green,
                    at_least: 1,
                },
                may(
                    "Give +3/+3?",
                    pump(
                        Selector::TargetFiltered {
                            slot: 1,
                            filter: R::Creature,
                        },
                        3,
                        3,
                    ),
                ),
            ),
        ]),
    )
}
