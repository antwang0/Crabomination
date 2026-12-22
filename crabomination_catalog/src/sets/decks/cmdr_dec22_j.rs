//! The best EDHREC-ranked Commander cards still missing (ranks 9,668-19,700),
//! third batch: the ones that each needed a small primitive. Tests in
//! `tests/recent_b/cmdr_dec22_j.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, CumulativeUpkeepCost, EnchantmentSubtype,
    EnterMode, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, MayPlayDuration,
    SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility,
    WardCost,
};
use crate::effect::shortcut::{etb, on_dies, target_filtered};
use crate::effect::{
    Duration, Effect, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest, ZoneRef,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, generic, r, u, w};

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![kind],
        effect,
        ..Default::default()
    }
}

fn permanent(name: &'static str, mana: ManaCost, kind: CardType) -> CardDefinition {
    card(name, mana, kind, Effect::Noop)
}

fn token(name: &str, p: i32, t: i32, colors: Vec<Color>, types: Vec<CreatureType>) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn mint(count: Value, definition: TokenDefinition) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count,
        definition: Arc::new(definition),
    }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn gain(n: i32) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        duration: Duration::EndOfTurn,
    }
}

fn grant_eot(what: Selector, keyword: Keyword) -> Effect {
    Effect::GrantKeyword {
        what,
        keyword,
        duration: Duration::EndOfTurn,
    }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
    }
}

fn act(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        mana_cost: mana,
        effect,
        ..Default::default()
    }
}

fn up_to(max: u8, filter: R, effect: Effect) -> Effect {
    Effect::ApplyToTargets {
        max_targets: max,
        min_targets: 0,
        filter,
        effect: Box::new(effect),
    }
}

fn onto_battlefield(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Battlefield {
            controller: PlayerRef::You,
            tapped: false,
        },
    }
}

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn aura(name: &'static str, mana: ManaCost, enchant: R, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        equipped_bonus: Some(bonus),
        ..card(
            name,
            mana,
            CardType::Enchantment,
            Effect::Attach {
                what: Selector::This,
                to: target_filtered(enchant),
            },
        )
    }
}

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

fn parity(odd: bool) -> R {
    R::Creature.and(R::ManaValueParity { odd })
}

/// Spark of Creativity — {R}. Choose target creature; exile your top card, then have the spell deal its
/// mana value to that creature or play the card this turn.
pub fn spark_of_creativity() -> CardDefinition {
    card(
        "Spark of Creativity",
        cost(&[r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::ExileTopOfLibrary {
                who: Selector::You,
                amount: Value::ONE,
                link_to_source: false,
                face_down: false,
            },
            Effect::MayDoElse {
                description: "Deal damage equal to the exiled card's mana value to that creature?".into(),
                body: Box::new(deal(target_filtered(R::Creature), Value::LastExiledManaValue)),
                else_: Box::new(Effect::GrantMayPlay {
                    what: Selector::ExiledThisResolution { filter: R::Any },
                    duration: MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                }),
            },
        ]),
    )
}

/// Rainbow Vale — {T}: add one mana of any color. An opponent gains control of it at the next end step.
pub fn rainbow_vale() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                ManaCost::default(),
                Effect::Seq(vec![
                    Effect::AddMana {
                        who: PlayerRef::You,
                        pool: ManaPayload::AnyOneColor(Value::ONE),
                    },
                    Effect::AtNextEndStep {
                        body: Box::new(Effect::GainControl {
                            what: Selector::This,
                            to: Some(PlayerRef::HostileOpponent),
                            duration: Duration::Permanent,
                        }),
                    },
                ]),
            )
        }],
        ..permanent("Rainbow Vale", ManaCost::default(), CardType::Land)
    }
}

/// Mistcaller — {U} 1/1. Sacrifice: this turn, uncast nontoken creatures are exiled instead of entering.
pub fn mistcaller() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(ManaCost::default(), Effect::ExileUncastNontokenCreaturesThisTurn)
        }],
        ..creature(
            "Mistcaller",
            cost(&[u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Ashling's Prerogative — {1}{R}. Choose odd or even: creatures of that mana value have haste, the
/// others enter tapped.
pub fn ashlings_prerogative() -> CardDefinition {
    let mode = |label, odd| EnterMode {
        label,
        triggered_abilities: vec![],
        static_abilities: vec![
            static_ab(
                "Each creature with mana value of the chosen quality has haste.",
                StaticEffect::GrantKeyword {
                    applies_to: each(parity(odd)),
                    keyword: Keyword::Haste,
                },
            ),
            static_ab(
                "Each creature without mana value of the chosen quality enters tapped.",
                StaticEffect::EntersTapped {
                    applies_to: each(parity(!odd)),
                },
            ),
        ],
        keywords: vec![],
    };
    CardDefinition {
        enter_modes: Some(vec![mode("Odd", true), mode("Even", false)]),
        ..permanent("Ashling's Prerogative", cost(&[generic(1), r()]), CardType::Enchantment)
    }
}

/// Meek Attack — {2}{R}. {1}{R}: put a creature card with total power and toughness 5 or less from hand
/// onto the battlefield with haste; sacrifice it at the next end step.
pub fn meek_attack() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), r()]),
            Effect::PutFromHandOntoBattlefield {
                who: PlayerRef::You,
                filter: R::Creature.and(R::PowerPlusToughnessAtMost(5)),
                count: Value::ONE,
                tapped: false,
                haste: true,
                sacrifice_eot: true,
                return_eot: false,
                then: None,
            },
        )],
        ..permanent("Meek Attack", cost(&[generic(2), r()]), CardType::Enchantment)
    }
}

/// Infernal Darkness — {2}{B}{B}. Cumulative upkeep—pay {B} and 1 life. Lands tapped for mana make {B}.
pub fn infernal_darkness() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::ManaAndLife(cost(&[b()]), 1))],
        static_abilities: vec![static_ab(
            "If a land is tapped for mana, it produces {B} instead of any other type.",
            StaticEffect::LandsProduceColorInstead(Color::Black),
        )],
        ..permanent("Infernal Darkness", cost(&[generic(2), b(), b()]), CardType::Enchantment)
    }
}

/// Withercrown — {1}{B} Aura. Base power 0 and "At the beginning of your upkeep, you lose 1 life unless
/// you sacrifice this creature."
pub fn withercrown() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Enchanted creature has base power 0.",
            StaticEffect::SetBasePowerForMatching {
                applies_to: Selector::attached_to(Selector::This),
                power: 0,
            },
        )],
        ..aura(
            "Withercrown",
            cost(&[generic(1), b()]),
            R::Creature,
            EquipBonus {
                triggered_abilities: vec![step(
                    TurnStep::Upkeep,
                    EventScope::YourControl,
                    Effect::MayDoElse {
                        description: "Sacrifice this creature rather than lose 1 life?".into(),
                        body: Box::new(Effect::SacrificeSource),
                        else_: Box::new(Effect::LoseLife {
                            who: Selector::You,
                            amount: Value::ONE,
                        }),
                    },
                )],
                ..Default::default()
            },
        )
    }
}

/// Hurkyl's Final Meditation — {4}{U}{U}{U}, {3} more on others' turns. Bounce every nonland permanent;
/// end the turn.
pub fn hurkyls_final_meditation() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "During turns other than yours, this spell costs {3} more to cast.",
            StaticEffect::SelfCostIncreasedIf {
                condition: Predicate::Not(Box::new(Predicate::IsTurnOf(PlayerRef::You))),
                amount: 3,
            },
        )],
        ..card(
            "Hurkyl's Final Meditation",
            cost(&[generic(4), u(), u(), u()]),
            CardType::Instant,
            Effect::Seq(vec![
                Effect::Move {
                    what: each(R::Nonland),
                    to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                },
                Effect::EndTheTurn,
            ]),
        )
    }
}

/// Spectral Adversary — {1}{U} 2/1 flash, flying. ETB: pay {1}{U} any number of times for that many
/// counters, then phase out up to that many other artifacts, creatures and enchantments.
pub fn spectral_adversary() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::MayPayRepeatedly {
                who: PlayerRef::You,
                description: "Pay {1}{U} for a counter and a phase-out?".into(),
                mana_cost: cost(&[generic(1), u()]),
                body: Box::new(Effect::Noop),
            },
            when(
                Predicate::ValueAtLeast(Value::TimesPaidThisEffect, Value::ONE),
                Effect::WithX {
                    x: Value::TimesPaidThisEffect,
                    body: Box::new(Effect::ReflexiveTrigger {
                        body: Box::new(Effect::Seq(vec![
                            Effect::AddCounter {
                                what: Selector::This,
                                kind: CounterType::PlusOnePlusOne,
                                amount: Value::XFromCost,
                            },
                            Effect::CapTargetsAtX {
                                body: Box::new(up_to(
                                    20,
                                    R::Artifact
                                        .or(R::Creature)
                                        .or(R::Enchantment)
                                        .and(R::OtherThanSource),
                                    Effect::PhaseOut {
                                        what: Selector::Target(0),
                                        until_source_leaves: false,
                                    },
                                )),
                            },
                        ])),
                    }),
                },
            ),
        ]))],
        ..creature(
            "Spectral Adversary",
            cost(&[generic(1), u()]),
            vec![CreatureType::Spirit],
            2,
            1,
        )
    }
}

/// Graf Rats — {1}{B} 2/1. Your combat: with Midnight Scavengers, meld into Chittering Host.
pub fn graf_rats() -> CardDefinition {
    let partner = || yours(R::Creature.and(R::OwnedByYou).and(R::HasName("Midnight Scavengers".into())));
    let mut meld = step(
        TurnStep::BeginCombat,
        EventScope::YourControl,
        Effect::Meld {
            partner: "Midnight Scavengers".into(),
            into: "Chittering Host".into(),
            attacking: false,
        },
    );
    meld.event = meld.event.with_filter(Predicate::All(vec![
        Predicate::EntityMatches {
            what: Selector::This,
            filter: yours(R::OwnedByYou),
        },
        Predicate::SelectorExists(each(partner())),
    ]));
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::intervening_if(meld)],
        ..creature("Graf Rats", cost(&[generic(1), b()]), vec![CreatureType::Rat], 2, 1)
    }
}

/// Chittering Host — the 5/6 haste, menace meld. ETB: your other creatures get +1/+0 and menace.
pub fn chittering_host() -> CardDefinition {
    let others = || each(yours(R::Creature.and(R::OtherThanSource)));
    CardDefinition {
        keywords: vec![Keyword::Haste, Keyword::Menace],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            pump(others(), 1, 0),
            grant_eot(others(), Keyword::Menace),
        ]))],
        ..creature(
            "Chittering Host",
            ManaCost::default(),
            vec![CreatureType::Eldrazi, CreatureType::Horror],
            5,
            6,
        )
    }
}

/// Balduvian Trading Post — enters only for an untapped Mountain. {T}: {C}{R}. {1}, {T}: 1 damage to an
/// attacker.
pub fn balduvian_trading_post() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "If this land would enter, sacrifice an untapped Mountain instead. If you do, put this land onto the \
             battlefield. If you don't, put it into its owner's graveyard.",
            StaticEffect::EntersOnlyIfPaid {
                cost: WardCost::SacrificeMatchingN(
                    Arc::new(
                        R::Land
                            .and(R::HasLandType(LandType::Mountain))
                            .and(R::Untapped)
                            .and(R::OtherThanSource),
                    ),
                    1,
                ),
                optional: false,
            },
        )],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    ManaCost::default(),
                    Effect::Seq(vec![
                        Effect::AddMana {
                            who: PlayerRef::You,
                            pool: ManaPayload::Colorless(Value::ONE),
                        },
                        Effect::AddMana {
                            who: PlayerRef::You,
                            pool: ManaPayload::Colors(vec![Color::Red]),
                        },
                    ]),
                )
            },
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[generic(1)]),
                    deal(target_filtered(R::Creature.and(R::IsAttacking)), Value::ONE),
                )
            },
        ],
        ..permanent("Balduvian Trading Post", ManaCost::default(), CardType::Land)
    }
}

/// Anointed Peacekeeper — {2}{W} 3/3 vigilance. Name a card as it enters (looking at an opponent's
/// hand): opponents' spells with that name and nonmana abilities of its sources cost {2} more.
pub fn anointed_peacekeeper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        as_enters_effect: Some(Effect::Seq(vec![
            Effect::LookAtHand {
                who: Selector::Player(PlayerRef::HostileOpponent),
            },
            Effect::NameCard {
                what: Selector::This,
                restrict_to: None,
            },
        ])),
        static_abilities: vec![
            static_ab(
                "Spells your opponents cast with the chosen name cost {2} more to cast.",
                StaticEffect::OpponentsNamedSpellTax { amount: 2 },
            ),
            static_ab(
                "Activated abilities of sources with the chosen name cost {2} more to activate unless they're mana \
                 abilities.",
                StaticEffect::NamedSourcesActivationTax { amount: 2 },
            ),
        ],
        ..creature(
            "Anointed Peacekeeper",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            3,
            3,
        )
    }
}

/// Cemetery Desecrator — {4}{B}{B} 4/4 menace. Enters or dies: exile another graveyard card; when you do,
/// strip that many counters from a permanent or give an opposing creature −X/−X.
pub fn cemetery_desecrator() -> CardDefinition {
    let desecrate = || {
        Effect::Seq(vec![
            Effect::MoveChosen {
                from: Selector::EachMatching {
                    zone: ZoneRef::Graveyard(PlayerRef::EachPlayer),
                    filter: R::OtherThanSource,
                },
                filter: None,
                count: Value::ONE,
                up_to: false,
                to: ZoneDest::Exile,
            },
            when(
                Predicate::SelectorExists(Selector::ExiledThisResolution { filter: R::Any }),
                Effect::WithX {
                    x: Value::LastExiledManaValue,
                    body: Box::new(Effect::ReflexiveTrigger {
                        body: Box::new(Effect::ChooseMode(vec![
                            Effect::RemoveCountersUpTo {
                                what: target_filtered(R::Permanent),
                                amount: Value::XFromCost,
                                only_helpful: false,
                            },
                            Effect::PumpPT {
                                what: target_filtered(R::Creature.and(R::ControlledByOpponent)),
                                power: Value::Negate(Arc::new(Value::XFromCost)),
                                toughness: Value::Negate(Arc::new(Value::XFromCost)),
                                duration: Duration::EndOfTurn,
                            },
                        ])),
                    }),
                },
            ),
        ])
    };
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![etb(desecrate()), on_dies(desecrate())],
        ..creature(
            "Cemetery Desecrator",
            cost(&[generic(4), b(), b()]),
            vec![CreatureType::Zombie],
            4,
            4,
        )
    }
}

/// Urza's Sylex — {3}. {2}{W}{W}, {T}, exile it: each player keeps six lands, everything else is
/// destroyed. Exiled from the battlefield: pay {2} to find a planeswalker.
pub fn urzas_sylex() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            exile_self_cost: true,
            sorcery_speed: true,
            ..act(
                cost(&[generic(2), w(), w()]),
                Effect::Seq(vec![
                    Effect::EachPlayerKeepsNSacrificesRest {
                        keep: Value::Const(6),
                        filter: Some(R::Land),
                        destroy: true,
                    },
                    Effect::Destroy {
                        what: each(R::Nonland),
                    },
                ]),
            )
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource).with_filter(
                Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::InExile,
                },
            ),
            effect: Effect::MayPay {
                description: "Pay {2} to search for a planeswalker card?".into(),
                mana_cost: cost(&[generic(2)]),
                body: Box::new(Effect::Search {
                    who: PlayerRef::You,
                    filter: R::Planeswalker,
                    to: ZoneDest::Hand(PlayerRef::You),
                }),
                else_: None,
            },
        }],
        ..permanent("Urza's Sylex", cost(&[generic(3)]), CardType::Artifact)
    }
}
