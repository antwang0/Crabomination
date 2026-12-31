//! Apocalypse (APC), closing waves — the Volver kicker cycle, the Flagbearers,
//! the split cards and the remaining wedge utility. Tests in `classic_sets/apc2`.

use crate::card::{
    ActivatedAbility, AdditionalCastCost, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, Predicate,
    SelectionRequirement as R, SplitCard, SplitHalf, StaticAbility, StaticEffect, Subtypes,
    Supertype, TokenDefinition, TriggeredAbility, Value,
};
use crate::effect::shortcut::both;
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, LibraryPosition, ManaPayload, PlayerRef, Selector,
    ZoneDest,
    shortcut::{draw, etb, target_any, target_filtered},
};
use crate::game::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w, x};

fn creature(
    name: &'static str,
    c: ManaCost,
    types: Vec<CreatureType>,
    p: i32,
    t: i32,
) -> CardDefinition {
    CardDefinition {
        name,
        cost: c,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn enchantment(name: &'static str, c: ManaCost) -> CardDefinition {
    CardDefinition { name, cost: c, card_types: vec![CardType::Enchantment], ..Default::default() }
}

fn sorcery(name: &'static str, c: ManaCost, effect: Effect) -> CardDefinition {
    CardDefinition {
        name,
        cost: c,
        card_types: vec![CardType::Sorcery],
        effect,
        ..Default::default()
    }
}

/// An Aura that enchants a creature.
fn aura(name: &'static str, c: ManaCost) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        effect: Effect::Attach { what: Selector::This, to: target_filtered(R::Creature) },
        ..enchantment(name, c)
    }
}

/// The permanent this Aura is attached to.
fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

/// A 1/1 green Saproling.
pub(crate) fn saproling() -> TokenDefinition {
    TokenDefinition {
        name: "Saproling".to_string(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Green],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Saproling],
            ..Default::default()
        },
        ..Default::default()
    }
}

/// How many lands with the given basic type the controller has.
fn lands_you_control(land: LandType) -> Value {
    Value::PermanentCountControlledByMatching(PlayerRef::You, R::HasLandType(land))
}

/// Living Airship — {3}{U} 2/3 flier that regenerates for {2}{G}.
pub fn living_airship() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), g()]),
            effect: Effect::Regenerate { what: Selector::This },
            ..Default::default()
        }],
        ..creature("Living Airship", cost(&[generic(3), u()]), vec![CreatureType::Metathran], 2, 3)
    }
}

/// Llanowar Dead — {B}{G} 2/2 that taps for black.
pub fn llanowar_dead() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![Color::Black]),
            },
            ..Default::default()
        }],
        ..creature(
            "Llanowar Dead",
            cost(&[b(), g()]),
            vec![CreatureType::Zombie, CreatureType::Elf],
            2,
            2,
        )
    }
}

/// Minotaur Tactician — {3}{R} 1/1 haste that grows off allied colours.
pub fn minotaur_tactician() -> CardDefinition {
    let grows_with = |c: Color| StaticAbility {
        description: "Gets +1/+1 as long as you control a creature of an allied colour.",
        effect: StaticEffect::WhileCondition {
            condition: Predicate::SelectorExists(Selector::EachPermanent(
                R::Creature.and(R::ControlledByYou).and(R::HasColor(c)),
            )),
            inner: Box::new(StaticEffect::PumpPT {
                applies_to: Selector::This,
                power: 1,
                toughness: 1,
            }),
        },
    };
    CardDefinition {
        keywords: vec![Keyword::Haste],
        static_abilities: vec![grows_with(Color::White), grows_with(Color::Blue)],
        ..creature(
            "Minotaur Tactician",
            cost(&[generic(3), r()]),
            vec![CreatureType::Minotaur],
            1,
            1,
        )
    }
}

/// Minotaur Illusionist — {3}{U}{R} 3/4 that dodges removal or throws itself.
pub fn minotaur_illusionist() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(1), u()]),
                effect: Effect::GrantKeyword {
                    what: Selector::This,
                    keyword: Keyword::Shroud,
                    duration: Duration::EndOfTurn,
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[r()]),
                sac_cost: true,
                effect: Effect::DealDamageEqualToPower {
                    source: Selector::This,
                    target: target_filtered(R::Creature),
                },
                ..Default::default()
            },
        ],
        ..creature(
            "Minotaur Illusionist",
            cost(&[generic(3), u(), r()]),
            vec![CreatureType::Minotaur, CreatureType::Wizard],
            3,
            4,
        )
    }
}

/// Putrid Warrior — {W}{B} 2/2 whose damage swings everyone's life total.
pub fn putrid_warrior() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsDamage, EventScope::SelfSource),
            effect: Effect::ChooseMode(vec![
                    Effect::LoseLife {
                        who: Selector::Player(PlayerRef::EachPlayer),
                        amount: Value::ONE,
                    },
                    Effect::GainLife {
                        who: Selector::Player(PlayerRef::EachPlayer),
                        amount: Value::ONE,
                    },
                ]),
        }],
        ..creature(
            "Putrid Warrior",
            cost(&[w(), b()]),
            vec![CreatureType::Zombie, CreatureType::Soldier, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Martyrs' Tomb — {2}{W}{B}. Life into damage prevention.
pub fn martyrs_tomb() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            life_cost: 2,
            effect: Effect::PreventNextDamage {
                target: target_filtered(R::Creature),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..enchantment("Martyrs' Tomb", cost(&[generic(2), w(), b()]))
    }
}

/// Tahngarth's Glare — {R}. You restack the opponent's top three; that player
/// restacks yours.
pub fn tahngarths_glare() -> CardDefinition {
    sorcery(
        "Tahngarth's Glare",
        cost(&[r()]),
        crate::effect::shortcut::on_target_opponent(Effect::Seq(vec![
            Effect::RearrangeTop { who: PlayerRef::Target(0), amount: Value::Const(3) },
            Effect::AsPlayer {
                who: PlayerRef::Target(0),
                body: Box::new(Effect::RearrangeTop {
                    who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::This)),
                    amount: Value::Const(3),
                }),
            },
        ])),
    )
}

/// Manacles of Decay — {1}{W} Aura. Pins a creature down, with colour riders.
pub fn manacles_of_decay() -> CardDefinition {
    CardDefinition {
        equipped_bonus: Some(EquipBonus {
            keywords: vec![Keyword::CantAttack],
            ..Default::default()
        }),
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[b()]),
                effect: Effect::PumpPT {
                    what: enchanted(),
                    power: Value::Const(-1),
                    toughness: Value::Const(-1),
                    duration: Duration::EndOfTurn,
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[r()]),
                effect: Effect::GrantKeyword {
                    what: enchanted(),
                    keyword: Keyword::CantBlock,
                    duration: Duration::EndOfTurn,
                },
                ..Default::default()
            },
        ],
        ..aura("Manacles of Decay", cost(&[generic(1), w()]))
    }
}

/// Yavimaya's Embrace — {5}{G}{U}{U} Aura. Steal it and make it bigger.
pub fn yavimayas_embrace() -> CardDefinition {
    CardDefinition {
        equipped_bonus: Some(EquipBonus {
            power: 2,
            toughness: 2,
            keywords: vec![Keyword::Trample],
            ..Default::default()
        }),
        static_abilities: vec![crate::effect::shortcut::control_enchanted()],
        ..aura("Yavimaya's Embrace", cost(&[generic(5), g(), u(), u()]))
    }
}

/// Soul Link — {1}{W}{B} Aura. Damage the creature deals or takes feeds you.
pub fn soul_link() -> CardDefinition {
    let gain = |kind| TriggeredAbility {
        event: EventSpec::new(kind, EventScope::EnchantedBySource),
        effect: Effect::GainLife { who: Selector::You, amount: Value::TriggerEventAmount },
    };
    CardDefinition {
        triggered_abilities: vec![gain(EventKind::DealsDamage), gain(EventKind::DealtDamage)],
        ..aura("Soul Link", cost(&[generic(1), w(), b()]))
    }
}

/// Planar Despair — {3}{B}{B}. Domain sweeper.
pub fn planar_despair() -> CardDefinition {
    let per_domain =
        || Value::Times(std::sync::Arc::new(Value::Const(-1)), std::sync::Arc::new(Value::DomainCount(PlayerRef::You)));
    sorcery(
        "Planar Despair",
        cost(&[generic(3), b(), b()]),
        Effect::PumpPT {
            what: Selector::EachPermanent(R::Creature),
            power: per_domain(),
            toughness: per_domain(),
            duration: Duration::EndOfTurn,
        },
    )
}

/// Mask of Intolerance — {2}. Punishes greedy mana bases.
pub fn mask_of_intolerance() -> CardDefinition {
    CardDefinition {
        name: "Mask of Intolerance",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer)
                .with_filter(Predicate::ValueAtLeast(
                    Value::DomainCount(PlayerRef::ActivePlayer),
                    Value::Const(4),
                )),
            effect: Effect::DealDamage {
                to: Selector::Player(PlayerRef::ActivePlayer),
                amount: Value::Const(3),
            },
        }],
        ..Default::default()
    }
}

/// Whirlpool Warrior — {2}{U} 2/2 that redraws your hand, then everyone's.
pub fn whirlpool_warrior() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ShuffleHandsDrawSame { who: PlayerRef::You })],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r()]),
            sac_cost: true,
            effect: Effect::ShuffleHandsDrawSame { who: PlayerRef::EachPlayer },
            ..Default::default()
        }],
        ..creature(
            "Whirlpool Warrior",
            cost(&[generic(2), u()]),
            vec![CreatureType::Merfolk, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Symbiotic Deployment — {2}{G}. Trades your draw step for creature taps.
pub fn symbiotic_deployment() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "Skip your draw step.",
            effect: StaticEffect::ControllerSkipsDrawStep,
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_n_filter: Some((R::Creature, 2)),
            effect: draw(1),
            ..Default::default()
        }],
        ..enchantment("Symbiotic Deployment", cost(&[generic(2), g()]))
    }
}

/// Wild Research — {2}{R}. Tutors an enchantment or an instant, at a price.
pub fn wild_research() -> CardDefinition {
    let dig = |pip, filter| ActivatedAbility {
        mana_cost: cost(&[generic(1), pip]),
        effect: Effect::Seq(vec![
            Effect::Search { who: PlayerRef::You, filter, to: ZoneDest::Hand(PlayerRef::You) },
            Effect::Discard { who: Selector::You, amount: Value::ONE, random: true },
        ]),
        ..Default::default()
    };
    CardDefinition {
        activated_abilities: vec![dig(w(), R::Enchantment), dig(u(), R::HasCardType(CardType::Instant))],
        ..enchantment("Wild Research", cost(&[generic(2), r()]))
    }
}

/// Guided Passage — {G}{U}{R}. Three cards, but an opponent picks them — ONE
/// opponent (`HostileOpponent`); `EachOpponent` resolved singularly dropped
/// seats in a pod (the `resolve_player` fan-out debug assert).
pub fn guided_passage() -> CardDefinition {
    let pick = |filter| Effect::SearchPickedBy {
        who: PlayerRef::You,
        picker: PlayerRef::ChosenPlayerOfSource,
        filter,
        to: ZoneDest::Hand(PlayerRef::You),
    };
    sorcery(
        "Guided Passage",
        cost(&[g(), u(), r()]),
        // "An opponent chooses": one opponent, the caster's pick, for all three.
        Effect::ChooseOpponentLedBy {
            lead: PlayerRef::HostileOpponent,
            then: Box::new(Effect::Seq(vec![
                pick(R::Creature),
                pick(R::Land),
                pick(R::Not(std::sync::Arc::new(R::Creature.or(R::Land)))),
            ])),
        },
    )
}

/// Last Stand — {W}{U}{B}{R}{G}. Five basic-land payoffs at once.
pub fn last_stand() -> CardDefinition {
    sorcery(
        "Last Stand",
        cost(&[w(), u(), b(), r(), g()]),
        Effect::Seq(vec![
            Effect::LoseLife {
                who: Selector::TargetFiltered { slot: 0, filter: R::OpponentPlayer },
                amount: Value::Times(
                    std::sync::Arc::new(Value::Const(2)),
                    std::sync::Arc::new(lands_you_control(LandType::Swamp)),
                ),
            },
            Effect::DealDamage {
                to: Selector::TargetFiltered { slot: 1, filter: R::Creature },
                amount: lands_you_control(LandType::Mountain),
            },
            Effect::CreateToken {
                who: PlayerRef::You,
                count: lands_you_control(LandType::Forest),
                definition: std::sync::Arc::new(saproling()),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Times(
                    std::sync::Arc::new(Value::Const(2)),
                    std::sync::Arc::new(lands_you_control(LandType::Plains)),
                ),
            },
            Effect::Draw { who: Selector::You, amount: lands_you_control(LandType::Island) },
            Effect::Discard {
                who: Selector::You,
                amount: lands_you_control(LandType::Island),
                random: false,
            },
        ]),
    )
}

/// The Flagbearer restriction line (CR 601.2c), printed on every Flagbearer.
fn flagbearer_static() -> StaticAbility {
    StaticAbility {
        description: "An opponent choosing targets must choose a Flagbearer if able.",
        effect: StaticEffect::FlagbearersMustBeTargeted,
    }
}

/// Standard Bearer — {1}{W} 1/1 Flagbearer. Soaks up targeted removal.
pub fn standard_bearer() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![flagbearer_static()],
        ..creature(
            "Standard Bearer",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Flagbearer],
            1,
            1,
        )
    }
}

/// Coalition Honor Guard — {3}{W} 2/4 Flagbearer, sized to survive the soak.
pub fn coalition_honor_guard() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![flagbearer_static()],
        ..creature(
            "Coalition Honor Guard",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Flagbearer],
            2,
            4,
        )
    }
}

/// Coalition Flag — {W} Aura. Turns one of your creatures into the lightning rod.
pub fn coalition_flag() -> CardDefinition {
    CardDefinition {
        effect: Effect::Attach {
            what: Selector::This,
            to: target_filtered(R::Creature.and(R::ControlledByYou)),
        },
        static_abilities: vec![
            StaticAbility {
                description: "Enchanted creature is a Flagbearer.",
                effect: StaticEffect::AddCreatureTypeToMatching {
                    applies_to: Selector::attached_to(Selector::This),
                    creature_type: CreatureType::Flagbearer,
                },
            },
            flagbearer_static(),
        ],
        ..aura("Coalition Flag", cost(&[w()]))
    }
}

/// Life // Death — {G} // {1}{B}. Your lands swing, or your graveyard does.
pub fn life_death() -> CardDefinition {
    CardDefinition {
        name: "Life // Death",
        cost: cost(&[g()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::BecomeCreature {
            what: Selector::EachPermanent(R::Land.and(R::ControlledByYou)),
            power: Value::ONE,
            toughness: Value::ONE,
            creature_types: Vec::new(),
            keywords: Vec::new(),
            duration: Duration::EndOfTurn,
        },
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(1), b()]),
                card_types: vec![CardType::Sorcery],
                effect: Effect::Seq(vec![
                    Effect::Move {
                        what: Selector::TargetFiltered {
                            slot: 0,
                            filter: R::Creature.and(R::InYourGraveyard),
                        },
                        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                    },
                    Effect::LoseLife {
                        who: Selector::You,
                        amount: Value::ManaValueOf(std::sync::Arc::new(Selector::Target(0))),
                    },
                ]),
            },
            fuse: false,
            aftermath: false,
        })),
        ..Default::default()
    }
}

/// Night // Day — {B} // {2}{W}. A shrink, or a team pump.
pub fn night_day() -> CardDefinition {
    CardDefinition {
        name: "Night // Day",
        cost: cost(&[b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::PumpPT {
            what: target_filtered(R::Creature),
            power: Value::Const(-1),
            toughness: Value::Const(-1),
            duration: Duration::EndOfTurn,
        },
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(2), w()]),
                card_types: vec![CardType::Instant],
                effect: Effect::PumpPT {
                    what: Selector::ControlledBy {
                        who: PlayerRef::Target(0),
                        filter: R::Creature,
                    },
                    power: Value::ONE,
                    toughness: Value::ONE,
                    duration: Duration::EndOfTurn,
                },
            },
            fuse: false,
            aftermath: false,
        })),
        ..Default::default()
    }
}

/// Order // Chaos — {3}{W} // {2}{R}. Exile an attacker, or turn off blocks.
pub fn order_chaos() -> CardDefinition {
    CardDefinition {
        name: "Order // Chaos",
        cost: cost(&[generic(3), w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Move {
            what: target_filtered(R::Creature.and(R::IsAttacking)),
            to: ZoneDest::Exile,
        },
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(2), r()]),
                card_types: vec![CardType::Instant],
                effect: Effect::GrantKeywordToMatchingThisTurn {
                    filter: R::Creature,
                    keyword: Keyword::CantBlock,
                },
            },
            fuse: false,
            aftermath: false,
        })),
        ..Default::default()
    }
}

/// Cromat — {W}{U}{B}{R}{G} 5/5 with a mode for every guild pair.
pub fn cromat() -> CardDefinition {
    let ability = |pips: &[crate::mana::ManaSymbol], effect| ActivatedAbility {
        mana_cost: cost(pips),
        effect,
        ..Default::default()
    };
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        activated_abilities: vec![
            ability(
                &[w(), b()],
                Effect::Destroy { what: target_filtered(R::Creature.and(R::InCombatWithSource)) },
            ),
            ability(
                &[u(), r()],
                Effect::GrantKeyword {
                    what: Selector::This,
                    keyword: Keyword::Flying,
                    duration: Duration::EndOfTurn,
                },
            ),
            ability(&[b(), g()], Effect::Regenerate { what: Selector::This }),
            ability(
                &[r(), w()],
                Effect::PumpPT {
                    what: Selector::This,
                    power: Value::ONE,
                    toughness: Value::ONE,
                    duration: Duration::EndOfTurn,
                },
            ),
            ability(
                &[g(), u()],
                Effect::Move {
                    what: Selector::This,
                    to: ZoneDest::Library {
                        who: PlayerRef::OwnerOf(std::sync::Arc::new(Selector::This)),
                        pos: LibraryPosition::Top,
                    },
                },
            ),
        ],
        ..creature(
            "Cromat",
            cost(&[w(), u(), b(), r(), g()]),
            vec![CreatureType::Illusion],
            5,
            5,
        )
    }
}

/// Dead Ringers — {4}{B}. Kills two nonblack creatures, but only a matched pair.
pub fn dead_ringers() -> CardDefinition {
    let nonblack = || R::Creature.and(R::Not(std::sync::Arc::new(R::HasColor(Color::Black))));
    sorcery(
        "Dead Ringers",
        cost(&[generic(4), b()]),
        Effect::If {
            cond: Predicate::TargetsHaveIdenticalColors(0, 1),
            then: Box::new(Effect::DestroyNoRegen {
                what: both(
                    Selector::TargetFiltered {
                        slot: 0,
                        filter: nonblack(),
                    },
                    Selector::TargetFiltered {
                        slot: 1,
                        filter: nonblack().and(R::OtherThanTargetSlot(0)),
                    },
                ),
            }),
            else_: Box::new(Effect::Noop),
        },
    )
}

/// Jaded Response — {1}{U}. A counter that only answers your own colours.
pub fn jaded_response() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Instant],
        ..sorcery(
            "Jaded Response",
            cost(&[generic(1), u()]),
            Effect::If {
                cond: Predicate::TargetSharesColorWithControlled { slot: 0, filter: R::Creature },
                then: Box::new(Effect::CounterSpell {
                    what: target_filtered(R::IsSpellOnStack),
                }),
                else_: Box::new(Effect::Noop),
            },
        )
    }
}

/// Gaea's Balance — {3}{G}. Five lands in, one of each basic type out.
pub fn gaeas_balance() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::SacrificePermanent {
            filter: R::Land,
            count: 5,
        }],
        ..sorcery(
            "Gaea's Balance",
            cost(&[generic(3), g()]),
            Effect::SearchEachBasicLandType { who: PlayerRef::You, tapped: false },
        )
    }
}

/// Squee's Revenge — {1}{U}{R}. Name a number, win every flip, draw double.
pub fn squees_revenge() -> CardDefinition {
    sorcery(
        "Squee's Revenge",
        cost(&[generic(1), u(), r()]),
        Effect::FlipCoinsChooseCount {
            max: 20,
            per_win: Box::new(Effect::Noop),
            per_loss: Box::new(Effect::Noop),
            all_won: Box::new(Effect::Draw {
                who: Selector::You,
                amount: Value::Times(std::sync::Arc::new(Value::Const(2)), std::sync::Arc::new(Value::XFromCost)),
            }),
            all_won_min: 1,
            stop_on_loss: true,
        },
    )
}

/// Captain's Maneuver — {X}{R}{W}. Hands the next X damage to someone else.
pub fn captains_maneuver() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Instant],
        ..sorcery(
            "Captain's Maneuver",
            cost(&[x(), r(), w()]),
            Effect::RedirectNextDamage {
                target: target_any(),
                to: Selector::TargetFiltered {
                    slot: 1,
                    filter: R::any_target().and(R::OtherThanTargetSlot(0)),
                },
                amount: Value::XFromCost,
            },
        )
    }
}

/// Legacy Weapon — {7}. Exiles anything, and never stays dead.
pub fn legacy_weapon() -> CardDefinition {
    CardDefinition {
        name: "Legacy Weapon",
        cost: cost(&[generic(7)]),
        card_types: vec![CardType::Artifact],
        supertypes: vec![Supertype::Legendary],
        shuffles_into_library_instead: true,
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w(), u(), b(), r(), g()]),
            effect: Effect::Move {
                what: target_filtered(R::Permanent),
                to: ZoneDest::Exile,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Suppress — {2}{B}. Their hand goes away for a turn.
pub fn suppress() -> CardDefinition {
    sorcery(
        "Suppress",
        cost(&[generic(2), b()]),
        Effect::Seq(vec![
            Effect::ExileHandLinked { who: PlayerRef::Target(0) },
            Effect::DelayUntil {
                kind: DelayedTriggerKind::TargetsNextEndStep,
                body: Box::new(Effect::ReturnLinkedExilesToHand { who: PlayerRef::Target(0) }),
            },
        ]),
    )
}

/// Emblazoned Golem — {2} 1/2. Kicker {X}, colored mana only and no more than
/// one of each color: five one-pip options, X is how many were paid.
pub fn emblazoned_golem() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        kicker_options: [w(), u(), b(), r(), g()].into_iter().map(|pip| cost(&[pip])).collect(),
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::Sum((0..5).map(|i| crate::sets::kicked_value(Predicate::SpellWasKickedWith(i), 1)).collect()),
        )),
        ..creature("Emblazoned Golem", cost(&[generic(2)]), vec![CreatureType::Golem], 1, 2)
    }
}

/// "Pay 3 life: Regenerate this creature."
fn pay_three_regenerate() -> ActivatedAbility {
    ActivatedAbility {
        life_cost: 3,
        effect: Effect::Regenerate { what: Selector::This },
        ..Default::default()
    }
}

/// "Whenever this creature deals damage, you gain that much life."
fn damage_lifelink() -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::DealsDamage, EventScope::SelfSource),
        effect: Effect::GainLife { who: Selector::You, amount: Value::TriggerEventAmount },
    }
}

/// One Volver kicker half's granted ability, applied as it enters (CR 614.1c).
fn volver_rider(option: u8, grant: Effect) -> Effect {
    Effect::If {
        cond: Predicate::SpellWasKickedWith(option),
        then: Box::new(grant),
        else_: Box::new(Effect::Noop),
    }
}

/// The Volver cycle (CR 702.33b) — "Kicker {A} and/or {B}", each half worth
/// counters plus an ability.
fn volver(
    name: &'static str,
    c: ManaCost,
    p: i32,
    t: i32,
    big: (ManaCost, Effect),
    small: (crate::mana::ManaSymbol, Effect),
) -> CardDefinition {
    CardDefinition {
        kicker_options: vec![big.0, cost(&[small.0])],
        // CR 614.1c — two counters for the {A} half, one for the {B} half.
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::Sum(vec![
                crate::sets::kicked_value(Predicate::SpellWasKickedWith(0), 2),
                crate::sets::kicked_value(Predicate::SpellWasKickedWith(1), 1),
            ]),
        )),
        as_enters_effect: Some(Effect::Seq(vec![volver_rider(0, big.1), volver_rider(1, small.1)])),
        ..creature(name, c, vec![CreatureType::Volver], p, t)
    }
}

fn grant_keyword(keyword: Keyword) -> Effect {
    Effect::GrantKeyword { what: Selector::This, keyword, duration: Duration::Permanent }
}

fn grant_regenerate() -> Effect {
    Effect::GainActivatedAbility {
        what: Selector::This,
        ability: Box::new(pay_three_regenerate()),
        duration: Duration::Permanent,
    }
}

fn grant_lifelink_trigger() -> Effect {
    Effect::GrantTriggeredAbility {
        what: Selector::This,
        trigger: Box::new(damage_lifelink()),
        duration: Duration::Permanent,
    }
}

/// Anavolver — {3}{G} 3/3. Kicker {1}{U} and/or {B}.
pub fn anavolver() -> CardDefinition {
    volver(
        "Anavolver",
        cost(&[generic(3), g()]),
        3,
        3,
        (cost(&[generic(1), u()]), grant_keyword(Keyword::Flying)),
        (b(), grant_regenerate()),
    )
}

/// Cetavolver — {1}{U} 1/1. Kicker {1}{R} and/or {G}.
pub fn cetavolver() -> CardDefinition {
    volver(
        "Cetavolver",
        cost(&[generic(1), u()]),
        1,
        1,
        (cost(&[generic(1), r()]), grant_keyword(Keyword::FirstStrike)),
        (g(), grant_keyword(Keyword::Trample)),
    )
}

/// Degavolver — {1}{W} 1/1. Kicker {1}{B} and/or {R}.
pub fn degavolver() -> CardDefinition {
    volver(
        "Degavolver",
        cost(&[generic(1), w()]),
        1,
        1,
        (cost(&[generic(1), b()]), grant_regenerate()),
        (r(), grant_keyword(Keyword::FirstStrike)),
    )
}

/// Necravolver — {2}{B} 2/2. Kicker {1}{G} and/or {W}.
pub fn necravolver() -> CardDefinition {
    volver(
        "Necravolver",
        cost(&[generic(2), b()]),
        2,
        2,
        (cost(&[generic(1), g()]), grant_keyword(Keyword::Trample)),
        (w(), grant_lifelink_trigger()),
    )
}

/// Rakavolver — {2}{R} 2/2. Kicker {1}{W} and/or {U}.
pub fn rakavolver() -> CardDefinition {
    volver(
        "Rakavolver",
        cost(&[generic(2), r()]),
        2,
        2,
        (cost(&[generic(1), w()]), grant_lifelink_trigger()),
        (u(), grant_keyword(Keyword::Flying)),
    )
}

/// Illuminate — {X}{R}. Kicker {2}{R} and/or {3}{U}; X damage, then extras.
pub fn illuminate() -> CardDefinition {
    CardDefinition {
        kicker_options: vec![cost(&[generic(2), r()]), cost(&[generic(3), u()])],
        ..sorcery(
            "Illuminate",
            cost(&[x(), r()]),
            Effect::Seq(vec![
                Effect::DealDamage {
                    to: target_filtered(R::Creature),
                    amount: Value::XFromCost,
                },
                Effect::If {
                    cond: Predicate::SpellWasKickedWith(0),
                    then: Box::new(Effect::DealDamage {
                        to: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0)))),
                        amount: Value::XFromCost,
                    }),
                    else_: Box::new(Effect::Noop),
                },
                Effect::If {
                    cond: Predicate::SpellWasKickedWith(1),
                    then: Box::new(Effect::Draw {
                        who: Selector::You,
                        amount: Value::XFromCost,
                    }),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        )
    }
}

/// Vodalian Mystic — {1}{U} 1/1 that recolours a spell on the stack.
pub fn vodalian_mystic() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::SpellBecomesChosenColor {
                what: target_filtered(
                    R::IsSpellOnStack.and(
                        R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)),
                    ),
                ),
                colorless: false,
            },
            ..Default::default()
        }],
        ..creature(
            "Vodalian Mystic",
            cost(&[generic(1), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Zombie Boa — {4}{B} 3/3 that names a colour and eats blockers of it.
pub fn zombie_boa() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            sorcery_speed: true,
            effect: Effect::Seq(vec![
                Effect::ChooseColorForSelf,
                Effect::GrantTriggeredAbility {
                    what: Selector::This,
                    trigger: Box::new(TriggeredAbility {
                        event: EventSpec::new(EventKind::BecomesBlocked, EventScope::SelfSource),
                        effect: Effect::Destroy {
                            what: Selector::MatchingAmong {
                                inner: std::sync::Arc::new(Selector::BlockingCreatures),
                                filter: R::HasChosenColorOfSource,
                            },
                        },
                    }),
                    duration: Duration::EndOfTurn,
                },
            ]),
            ..Default::default()
        }],
        ..creature(
            "Zombie Boa",
            cost(&[generic(4), b()]),
            vec![CreatureType::Zombie, CreatureType::Snake],
            3,
            3,
        )
    }
}

/// Mind Extraction — {2}{B}. A creature's colours strip their hand.
pub fn mind_extraction() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::SacrificePermanent {
            filter: R::Creature,
            count: 1,
        }],
        ..sorcery(
            "Mind Extraction",
            cost(&[generic(2), b()]),
            Effect::RevealHandDiscardAllMatching {
                who: PlayerRef::Target(0),
                filter: R::SharesColorWithSacrificed,
            },
        )
    }
}

/// False Dawn — {1}{W}. Every colour you make turns white, and pays for anything.
pub fn false_dawn() -> CardDefinition {
    sorcery(
        "False Dawn",
        cost(&[generic(1), w()]),
        Effect::Seq(vec![
            Effect::ColoredManaBecomesThisTurn { who: PlayerRef::You, color: Color::White },
            draw(1),
        ]),
    )
}

/// Ice Cave — {3}{U}{U}. Anyone can buy out a spell by matching its cost.
pub fn ice_cave() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::AnyPlayer),
            effect: Effect::OtherPlayerMayPayToCounter { what: Selector::TriggerSource },
        }],
        ..enchantment("Ice Cave", cost(&[generic(3), u(), u()]))
    }
}
