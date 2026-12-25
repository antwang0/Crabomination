//! Commander: the cards the **From Cute to Brute** Secret Lair Commander
//! deck (SLD, Esika, God of the Tree) needed beyond what the catalog had —
//! almost all double-faced. Tests in `tests/recent_b/cmdr_esika.rs`.

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, LoyaltyAbility,
    PlaneswalkerSubtype, SelectionRequirement as R, Selector, StateTriggeredAbility, StaticAbility,
    StaticEffect, Subtypes, Supertype, TokenDefinition, TriggeredAbility, Value, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, etb, on_attack, target_any, target_filtered};
use crate::effect::{
    Duration, Effect, LookPick, ManaPayload, PlayerRef, Predicate, RevealMissDest, ZoneDest,
};
use crate::game::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w, x};
use crate::sets::{enters_tapped, tap_add, tap_add_any_color};
use crabomination_base::tokens::treasure_token;
use std::sync::Arc;

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn legendary(def: CardDefinition) -> CardDefinition {
    CardDefinition { supertypes: vec![Supertype::Legendary], ..def }
}

/// A transformed back face: no mana cost, a color indicator instead.
fn back(def: CardDefinition, colors: Vec<Color>) -> Box<CardDefinition> {
    Box::new(CardDefinition { color_indicator: colors, ..def })
}

fn walker(name: &'static str, mana: ManaCost, subtype: PlaneswalkerSubtype, loyalty: u32, abilities: Vec<LoyaltyAbility>) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: Subtypes { planeswalker_subtypes: vec![subtype], ..Default::default() },
        base_loyalty: loyalty,
        loyalty_abilities: abilities,
        ..Default::default()
    }
}

fn loyalty(cost: i32, effect: Effect) -> LoyaltyAbility {
    LoyaltyAbility { loyalty_cost: cost, effect, ..Default::default() }
}

fn land(name: &'static str, abilities: Vec<ActivatedAbility>) -> CardDefinition {
    CardDefinition { name, supertypes: vec![Supertype::Legendary], card_types: vec![CardType::Land], activated_abilities: abilities, ..Default::default() }
}

fn token(name: &str, colors: Vec<Color>, types: Vec<CreatureType>, p: i32, t: i32, keywords: Vec<Keyword>) -> Arc<TokenDefinition> {
    Arc::new(TokenDefinition {
        name: name.to_string(),
        power: p,
        toughness: t,
        card_types: vec![CardType::Creature],
        colors,
        keywords,
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        ..Default::default()
    })
}

fn make(who: PlayerRef, n: i32, def: Arc<TokenDefinition>) -> Effect {
    Effect::CreateToken { who, count: Value::Const(n), definition: def }
}

fn wolf() -> Arc<TokenDefinition> {
    token("Wolf", vec![Color::Green], vec![CreatureType::Wolf], 2, 2, vec![])
}

fn yours(filter: R) -> Selector {
    Selector::EachPermanent(filter.and(R::ControlledByYou))
}

fn transform_self() -> Effect {
    Effect::Transform { what: Selector::This }
}

fn tap(effect: Effect) -> ActivatedAbility {
    ActivatedAbility { tap_cost: true, effect, ..Default::default() }
}

fn add_colorless() -> ActivatedAbility {
    tap(Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colorless(Value::ONE) })
}

fn snow_dual(name: &'static str, types: [LandType; 2], colors: [Color; 2]) -> CardDefinition {
    CardDefinition {
        name,
        supertypes: vec![Supertype::Snow],
        card_types: vec![CardType::Land],
        subtypes: Subtypes { land_types: types.to_vec(), ..Default::default() },
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![tap_add(colors[0]), tap_add(colors[1])],
        ..Default::default()
    }
}

fn player_or_walker() -> Selector {
    target_filtered(R::Player.or(R::Planeswalker))
}

/// Archangel Avacyn // Avacyn, the Purifier — flash, flying, vigilance;
/// entering makes your creatures indestructible this turn; a non-Angel of
/// yours dying transforms her at the next upkeep, and the Purifier burns
/// everything else for 3.
pub fn archangel_avacyn() -> CardDefinition {
    let purifier = CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
            effect: Effect::Seq(vec![
                Effect::DealDamage { to: Selector::EachPermanent(R::Creature.and(R::OtherThanSource)), amount: Value::Const(3) },
                Effect::DealDamage { to: Selector::Player(PlayerRef::EachOpponent), amount: Value::Const(3) },
            ]),
        }],
        keywords: vec![Keyword::Flying],
        ..legendary(creature("Avacyn, the Purifier", ManaCost::default(), vec![CreatureType::Angel], 6, 5))
    };
    legendary(CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying, Keyword::Vigilance],
        triggered_abilities: vec![
            etb(Effect::GrantKeyword { what: yours(R::Creature), keyword: Keyword::Indestructible, duration: Duration::EndOfTurn }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::CreatureDied, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCreatureType(CreatureType::Angel).negate(),
                }),
                effect: Effect::AtNextTurnsUpkeep { body: Box::new(transform_self()) },
            },
        ],
        back_face: Some(back(purifier, vec![Color::Red])),
        ..creature("Archangel Avacyn", cost(&[generic(3), w(), w()]), vec![CreatureType::Angel], 4, 4)
    })
}

/// Arlinn Kord // Arlinn, Embraced by the Moon.
pub fn arlinn_kord() -> CardDefinition {
    let embraced = walker(
        "Arlinn, Embraced by the Moon",
        ManaCost::default(),
        PlaneswalkerSubtype::Arlinn,
        0,
        vec![
            loyalty(
                1,
                Effect::Seq(vec![
                    Effect::PumpPT { what: yours(R::Creature), power: Value::ONE, toughness: Value::ONE, duration: Duration::EndOfTurn },
                    Effect::GrantKeyword { what: yours(R::Creature), keyword: Keyword::Trample, duration: Duration::EndOfTurn },
                ]),
            ),
            loyalty(-1, Effect::Seq(vec![Effect::DealDamage { to: target_any(), amount: Value::Const(3) }, transform_self()])),
            loyalty(
                -6,
                Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Arlinn, Embraced by the Moon".into(),
                    triggered: vec![],
                    statics: vec![
                        StaticAbility {
                            description: "Creatures you control have haste.",
                            effect: StaticEffect::GrantKeyword { applies_to: yours(R::Creature), keyword: Keyword::Haste },
                        },
                        StaticAbility {
                            description: "Creatures you control have \"{T}: This creature deals damage equal to its power to any target.\"",
                            effect: StaticEffect::GrantActivatedAbility {
                                applies_to: yours(R::Creature),
                                ability: tap(Effect::DealDamage { to: target_any(), amount: Value::PowerOf(std::sync::Arc::new(Selector::This)) }),
                                condition: None,
                            },
                        },
                    ],
                },
            ),
        ],
    );
    CardDefinition {
        back_face: Some(back(embraced, vec![Color::Red, Color::Green])),
        ..walker(
            "Arlinn Kord",
            cost(&[generic(2), r(), g()]),
            PlaneswalkerSubtype::Arlinn,
            3,
            vec![
                loyalty(
                    1,
                    Effect::ApplyToTargets {
                        max_targets: 1,
                        min_targets: 0,
                        filter: R::Creature,
                        effect: Box::new(Effect::Seq(vec![
                            Effect::PumpPT { what: Selector::Target(0), power: Value::Const(2), toughness: Value::Const(2), duration: Duration::EndOfTurn },
                            Effect::GrantKeyword { what: Selector::Target(0), keyword: Keyword::Vigilance, duration: Duration::EndOfTurn },
                            Effect::GrantKeyword { what: Selector::Target(0), keyword: Keyword::Haste, duration: Duration::EndOfTurn },
                        ])),
                    },
                ),
                loyalty(0, Effect::Seq(vec![make(PlayerRef::You, 1, wolf()), transform_self()])),
            ],
        )
    }
}

/// Arlinn, the Pack's Hope // Arlinn, the Moon's Fury — daybound; +1: until
/// your next turn, creature spells have flash and creatures enter with an
/// extra +1/+1 counter; −3: two Wolves. Night: +2: {R}{G}; 0: a 5/5
/// trampling, indestructible, hasty Werewolf.
pub fn arlinn_the_packs_hope() -> CardDefinition {
    let fury = CardDefinition {
        keywords: vec![Keyword::Nightbound],
        ..walker(
            "Arlinn, the Moon's Fury",
            ManaCost::default(),
            PlaneswalkerSubtype::Arlinn,
            4,
            vec![
                loyalty(2, Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Red, Color::Green]) }),
                loyalty(
                    0,
                    Effect::BecomeCreature {
                        what: Selector::This,
                        power: Value::Const(5),
                        toughness: Value::Const(5),
                        creature_types: vec![CreatureType::Werewolf],
                        keywords: vec![Keyword::Trample, Keyword::Indestructible, Keyword::Haste],
                        duration: Duration::EndOfTurn,
                    },
                ),
            ],
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Daybound],
        back_face: Some(back(fury, vec![Color::Red, Color::Green])),
        ..walker(
            "Arlinn, the Pack's Hope",
            cost(&[generic(2), r(), g()]),
            PlaneswalkerSubtype::Arlinn,
            4,
            vec![
                loyalty(
                    1,
                    Effect::Seq(vec![
                        Effect::GrantCreatureSpellsFlashUntilYourNextTurn { who: PlayerRef::You },
                        Effect::CreaturesEnterWithExtraCounterUntilYourNextTurn { who: PlayerRef::You },
                    ]),
                ),
                loyalty(-3, make(PlayerRef::You, 2, wolf())),
            ],
        )
    }
}

/// Azor's Gateway // Sanctum of the Sun — {1}, {T}: draw, then exile a card
/// from hand; with enough exiled, gain 5, untap, transform. The Sanctum taps
/// for mana equal to your life.
pub fn azors_gateway() -> CardDefinition {
    let sanctum = land(
        "Sanctum of the Sun",
        vec![tap(Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::LifeOf(PlayerRef::You)) })],
    );
    CardDefinition {
        name: "Azor's Gateway",
        cost: cost(&[generic(2)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            effect: Effect::Seq(vec![
                Effect::Draw { who: Selector::You, amount: Value::ONE },
                Effect::ExileFromHandLinked { who: Selector::You, amount: Value::ONE },
                Effect::If {
                    cond: Predicate::ValueAtLeast(Value::DistinctManaValuesExiledWith, Value::Const(5)),
                    then: Box::new(Effect::Seq(vec![
                        Effect::GainLife { who: Selector::You, amount: Value::Const(5) },
                        Effect::Untap { what: Selector::This, up_to: None },
                        transform_self(),
                    ])),
                    else_: Box::new(Effect::Noop),
                },
            ]),
            ..Default::default()
        }],
        back_face: Some(Box::new(sanctum)),
        ..Default::default()
    }
}

/// Chandra, Fire of Kaladesh // Chandra, Roaring Flame.
pub fn chandra_fire_of_kaladesh() -> CardDefinition {
    let flame = walker(
        "Chandra, Roaring Flame",
        ManaCost::default(),
        PlaneswalkerSubtype::Chandra,
        4,
        vec![
            loyalty(1, Effect::DealDamage { to: player_or_walker(), amount: Value::Const(2) }),
            loyalty(-2, Effect::DealDamage { to: target_filtered(R::Creature), amount: Value::Const(2) }),
            loyalty(
                -7,
                Effect::Seq(vec![
                    Effect::DealDamage { to: Selector::Player(PlayerRef::EachOpponent), amount: Value::Const(6) },
                    Effect::CreateEmblem {
                        who: PlayerRef::EachOpponent,
                        name: "Chandra, Roaring Flame".into(),
                        triggered: vec![TriggeredAbility {
                            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                            effect: Effect::DealDamage { to: Selector::Player(PlayerRef::You), amount: Value::Const(3) },
                        }],
                        statics: vec![],
                    },
                ]),
            ),
        ],
    );
    legendary(CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::CastSpellMatches(R::HasColor(Color::Red))),
            effect: Effect::Untap { what: Selector::This, up_to: None },
        }],
        activated_abilities: vec![tap(Effect::Seq(vec![
            Effect::DealDamage { to: player_or_walker(), amount: Value::ONE },
            Effect::If {
                cond: Predicate::ValueAtLeast(Value::DamageDealtBySourceThisTurn, Value::Const(3)),
                then: Box::new(Effect::ExileSelfReturnTransformedToOwner),
                else_: Box::new(Effect::Noop),
            },
        ]))],
        back_face: Some(back(flame, vec![Color::Red])),
        ..creature(
            "Chandra, Fire of Kaladesh",
            cost(&[generic(1), r(), r()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            2,
            2,
        )
    })
}

/// Cosima, God of the Voyage // The Omenkeel. At your upkeep Cosima may
/// exile itself; while so exiled, each land you control entering either adds
/// a voyage counter or returns it with that many +1/+1 counters and draws
/// that many (`TriggerZone::WhileSelfExiled`, `Effect::Voyage`).
pub fn cosima_god_of_the_voyage() -> CardDefinition {
    let omenkeel = CardDefinition {
        name: "The Omenkeel",
        cost: cost(&[generic(1), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Crew(1)],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl).with_filter(
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::HasArtifactSubtype(ArtifactSubtype::Vehicle) },
            ),
            // "You may play lands from among those cards for as long as they
            // remain exiled."
            effect: Effect::Seq(vec![
                Effect::ExileTopOfLibrary {
                    who: Selector::Player(PlayerRef::TriggerEventPlayer),
                    amount: Value::TriggerEventAmount,
                    link_to_source: true,
                    face_down: false,
                },
                Effect::GrantMayPlay {
                    what: Selector::CardsInZone {
                        who: PlayerRef::EachPlayer,
                        zone: crate::card::Zone::Exile,
                        filter: R::ExiledWithSource.and(R::Land),
                    },
                    duration: crate::card::MayPlayDuration::WhileExiled,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: false,
                    any_color: false,
                },
            ]),
        }],
        ..Default::default()
    };
    let voyage_landfall = TriggeredAbility {
        event: EventSpec { zone: crate::effect::TriggerZone::WhileSelfExiled, ..EventSpec::new(EventKind::LandPlayed, EventScope::YourControl) },
        effect: Effect::MayDoElse {
            description: "Put a voyage counter on Cosima? (No returns it)".into(),
            body: Box::new(Effect::Voyage { home: false }),
            else_: Box::new(Effect::Voyage { home: true }),
        },
    };
    legendary(CardDefinition {
        back_face: Some(Box::new(omenkeel)),
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                effect: Effect::MayDo {
                    description: "Exile Cosima on its voyage?".into(),
                    body: Box::new(Effect::Move { what: Selector::This, to: ZoneDest::ExileWithSourceStamp }),
                },
            },
            voyage_landfall,
        ],
        ..creature("Cosima, God of the Voyage", cost(&[generic(2), u()]), vec![CreatureType::God], 2, 4)
    })
}

/// Dennick, Pious Apprentice // Dennick, Pious Apparition — lifelink; cards
/// in graveyards can't be targeted; disturb {2}{W}{U}; the Apparition flies
/// and investigates once a turn when creature cards hit graveyards.
pub fn dennick_pious_apprentice() -> CardDefinition {
    let apparition = CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            // Creature *cards* to graveyards from anywhere (mills and discards too).
            event: EventSpec::new(EventKind::PutIntoGraveyard, EventScope::AnyPlayer)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature })
                .once_per_turn(),
            effect: crate::effect::shortcut::investigate(1),
        }],
        ..legendary(creature(
            "Dennick, Pious Apparition",
            ManaCost::default(),
            vec![CreatureType::Spirit, CreatureType::Soldier],
            3,
            2,
        ))
    };
    legendary(CardDefinition {
        keywords: vec![Keyword::Lifelink, Keyword::Disturb(cost(&[generic(2), w(), u()]))],
        static_abilities: vec![StaticAbility {
            description: "Cards in graveyards can't be the targets of spells or abilities.",
            effect: StaticEffect::GraveyardCardsUntargetable,
        }],
        back_face: Some(back(apparition, vec![Color::White, Color::Blue])),
        ..creature(
            "Dennick, Pious Apprentice",
            cost(&[w(), u()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            3,
        )
    })
}

/// Dowsing Dagger // Lost Vale — an opponent gets two 0/2 defender Plants;
/// equipped creature gets +2/+1 and connecting may transform it into a land
/// that taps for three mana of one color; equip {2}.
pub fn dowsing_dagger() -> CardDefinition {
    let vale = CardDefinition {
        supertypes: vec![],
        ..land("Lost Vale", vec![tap(Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::Const(3)) })])
    };
    CardDefinition {
        name: "Dowsing Dagger",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        triggered_abilities: vec![etb(crate::effect::shortcut::on_target_opponent(make(
            PlayerRef::Target(0),
            2,
            token("Plant", vec![Color::Green], vec![CreatureType::Plant], 0, 2, vec![Keyword::Defender]),
        )))],
        equipped_bonus: Some(EquipBonus {
            power: 2,
            toughness: 1,
            triggers_on_equipment: true,
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
                effect: Effect::MayDo { description: "Transform Dowsing Dagger?".into(), body: Box::new(transform_self()) },
            }],
            ..Default::default()
        }),
        back_face: Some(Box::new(vale)),
        ..Default::default()
    }
}

/// Elbrus, the Binding Blade // Withengar Unbound — +1/+0; connecting
/// unattaches and transforms it into a 13/13 that grows by thirteen +1/+1
/// counters whenever a player loses the game.
pub fn elbrus_the_binding_blade() -> CardDefinition {
    let withengar = CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Intimidate, Keyword::Trample],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PlayerLeftGame, EventScope::AnyPlayer),
            effect: Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::Const(13) },
        }],
        ..legendary(creature("Withengar Unbound", ManaCost::default(), vec![CreatureType::Demon], 13, 13))
    };
    CardDefinition {
        name: "Elbrus, the Binding Blade",
        cost: cost(&[generic(7)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        equipped_bonus: Some(EquipBonus {
            power: 1,
            triggers_on_equipment: true,
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
                effect: Effect::Seq(vec![Effect::Unattach { what: Selector::This }, transform_self()]),
            }],
            ..Default::default()
        }),
        back_face: Some(back(withengar, vec![Color::Black])),
        ..Default::default()
    }
}

/// Esika, God of the Tree // The Prismatic Bridge.
pub fn esika_god_of_the_tree() -> CardDefinition {
    let bridge = CardDefinition {
        name: "The Prismatic Bridge",
        cost: cost(&[w(), u(), b(), r(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::RevealUntilFind {
                who: PlayerRef::You,
                find: R::Creature.or(R::Planeswalker),
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                cap: Value::Const(100),
                life_per_revealed: 0,
                miss_dest: RevealMissDest::BottomRandom,
            },
        }],
        ..Default::default()
    };
    legendary(CardDefinition {
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![tap_add_any_color()],
        static_abilities: vec![
            StaticAbility {
                description: "Other legendary creatures you control have vigilance.",
                effect: StaticEffect::GrantKeyword {
                    applies_to: yours(R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::OtherThanSource)),
                    keyword: Keyword::Vigilance,
                },
            },
            StaticAbility {
                description: "Other legendary creatures you control have \"{T}: Add one mana of any color.\"",
                effect: StaticEffect::GrantActivatedAbility {
                    applies_to: yours(R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::OtherThanSource)),
                    ability: tap_add_any_color(),
                    condition: None,
                },
            },
        ],
        back_face: Some(Box::new(bridge)),
        ..creature("Esika, God of the Tree", cost(&[generic(1), g(), g()]), vec![CreatureType::God], 1, 4)
    })
}

/// Garruk Relentless // Garruk, the Veil-Cursed.
pub fn garruk_relentless() -> CardDefinition {
    let cursed = walker(
        "Garruk, the Veil-Cursed",
        ManaCost::default(),
        PlaneswalkerSubtype::Garruk,
        0,
        vec![
            loyalty(1, make(PlayerRef::You, 1, token("Wolf", vec![Color::Black], vec![CreatureType::Wolf], 1, 1, vec![Keyword::Deathtouch]))),
            loyalty(
                -1,
                Effect::Seq(vec![
                    Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: R::Creature },
                    // "If you do" — no creature to sacrifice, no search.
                    Effect::If {
                        cond: Predicate::PlayerSacrificedThisResolution(PlayerRef::You),
                        then: Box::new(Effect::Search {
                            who: PlayerRef::You,
                            filter: R::Creature,
                            to: ZoneDest::Hand(PlayerRef::You),
                        }),
                        else_: Box::new(Effect::Noop),
                    },
                ]),
            ),
            loyalty(-3, {
                let n = || Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: R::Creature };
                Effect::Seq(vec![
                    Effect::GrantKeyword { what: yours(R::Creature), keyword: Keyword::Trample, duration: Duration::EndOfTurn },
                    Effect::PumpPT { what: yours(R::Creature), power: n(), toughness: n(), duration: Duration::EndOfTurn },
                ])
            }),
        ],
    );
    CardDefinition {
        state_trigger: Some(StateTriggeredAbility {
            condition: Predicate::Not(Box::new(Predicate::SourceHasCountersAtLeast { counter: CounterType::Loyalty, n: 3 })),
            effect: transform_self(),
        }),
        back_face: Some(back(cursed, vec![Color::Black, Color::Green])),
        ..walker(
            "Garruk Relentless",
            cost(&[generic(3), g()]),
            PlaneswalkerSubtype::Garruk,
            3,
            vec![
                loyalty(
                    0,
                    Effect::Seq(vec![
                        Effect::DealDamage { to: target_filtered(R::Creature), amount: Value::Const(3) },
                        Effect::DealDamageFrom {
                            source: Selector::Target(0),
                            to: Selector::This,
                            amount: Value::PowerOf(std::sync::Arc::new(Selector::Target(0))),
                        },
                    ]),
                ),
                loyalty(0, make(PlayerRef::You, 1, wolf())),
            ],
        )
    }
}

/// Hadana's Climb // Winged Temple of Orazca.
pub fn hadanas_climb() -> CardDefinition {
    let temple = land(
        "Winged Temple of Orazca",
        vec![
            tap_add_any_color(),
            ActivatedAbility {
                mana_cost: cost(&[generic(1), g(), u()]),
                tap_cost: true,
                effect: Effect::Seq(vec![
                    Effect::GrantKeyword {
                        what: target_filtered(R::Creature.and(R::ControlledByYou)),
                        keyword: Keyword::Flying,
                        duration: Duration::EndOfTurn,
                    },
                    Effect::PumpPT {
                        what: Selector::Target(0),
                        power: Value::NonNeg(std::sync::Arc::new(Value::PowerOf(std::sync::Arc::new(Selector::Target(0))))),
                        toughness: Value::NonNeg(std::sync::Arc::new(Value::PowerOf(std::sync::Arc::new(Selector::Target(0))))),
                        duration: Duration::EndOfTurn,
                    },
                ]),
                ..Default::default()
            },
        ],
    );
    CardDefinition {
        name: "Hadana's Climb",
        cost: cost(&[generic(1), g(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
            effect: Effect::Seq(vec![
                Effect::AddCounter {
                    what: target_filtered(R::Creature.and(R::ControlledByYou)),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                },
                Effect::If {
                    cond: Predicate::ValueAtLeast(
                        Value::CountersOn { what: std::sync::Arc::new(Selector::Target(0)), kind: CounterType::PlusOnePlusOne },
                        Value::Const(3),
                    ),
                    then: Box::new(transform_self()),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        }],
        back_face: Some(Box::new(temple)),
        ..Default::default()
    }
}

/// Jace, Vryn's Prodigy // Jace, Telepath Unbound — the +1's -2/-0 lasts
/// until your next turn.
pub fn jace_vryns_prodigy() -> CardDefinition {
    let unbound = walker(
        "Jace, Telepath Unbound",
        ManaCost::default(),
        PlaneswalkerSubtype::Jace,
        5,
        vec![
            loyalty(
                1,
                Effect::ApplyToTargets {
                    max_targets: 1,
                    min_targets: 0,
                    filter: R::Creature,
                    effect: Box::new(Effect::PumpPT {
                        what: Selector::Target(0),
                        power: Value::Const(-2),
                        toughness: Value::ZERO,
                        duration: Duration::UntilNextTurn,
                    }),
                },
            ),
            loyalty(
                -3,
                Effect::GrantMayPlay {
                    what: target_filtered(
                        R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)).and(R::InYourGraveyard),
                    ),
                    duration: crate::card::MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: true,
                    pay_own_cost: true,
                    any_color: false,
                },
            ),
            loyalty(
                -9,
                Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Jace, Telepath Unbound".into(),
                    triggered: vec![TriggeredAbility {
                        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
                        // "target opponent mills five cards" — one, not each.
                        effect: crate::effect::shortcut::on_target_opponent(Effect::Mill {
                            who: Selector::Player(PlayerRef::Target(0)),
                            amount: Value::Const(5),
                        }),
                    }],
                    statics: vec![],
                },
            ),
        ],
    );
    legendary(CardDefinition {
        activated_abilities: vec![tap(Effect::Seq(vec![
            Effect::Draw { who: Selector::You, amount: Value::ONE },
            Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
            Effect::If {
                cond: Predicate::ValueAtLeast(Value::GraveyardSizeOf(PlayerRef::You), Value::Const(5)),
                then: Box::new(Effect::ExileSelfReturnTransformedToOwner),
                else_: Box::new(Effect::Noop),
            },
        ]))],
        back_face: Some(back(unbound, vec![Color::Blue])),
        ..creature("Jace, Vryn's Prodigy", cost(&[generic(1), u()]), vec![CreatureType::Human, CreatureType::Wizard], 0, 2)
    })
}

/// Journey to Eternity // Atzal, Cave of Eternity — enchanted creature of
/// yours dying comes back, and the Aura returns as Atzal.
pub fn journey_to_eternity() -> CardDefinition {
    let atzal = land(
        "Atzal, Cave of Eternity",
        vec![
            tap_add_any_color(),
            ActivatedAbility {
                mana_cost: cost(&[generic(3), b(), g()]),
                tap_cost: true,
                effect: Effect::Move {
                    what: target_filtered(R::Creature.and(R::InYourGraveyard)),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
                ..Default::default()
            },
        ],
    );
    CardDefinition {
        name: "Journey to Eternity",
        cost: cost(&[generic(1), b(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        effect: Effect::Attach { what: Selector::This, to: target_filtered(R::Creature.and(R::ControlledByYou)) },
        // "When enchanted creature dies, return it to the battlefield under
        // your control, then return Journey to Eternity to the battlefield
        // transformed under your control."
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::EnchantedBySource),
            effect: Effect::Seq(vec![
                Effect::Move {
                    what: Selector::TriggerSource,
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
                Effect::ExileSelfReturnTransformed,
            ]),
        }],
        back_face: Some(Box::new(atzal)),
        ..Default::default()
    }
}

/// Kinnan, Bonder Prodigy — nonland mana permanents make an extra mana;
/// {5}{G}{U}: put a non-Human creature from the top five onto the
/// battlefield.
pub fn kinnan_bonder_prodigy() -> CardDefinition {
    legendary(CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::TappedForMana, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Nonland }),
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyTypeTriggerSourceProduces },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(5), g(), u()]),
            effect: Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(5),
                pick_filter: Some(R::Creature.and(R::HasCreatureType(CreatureType::Human).negate())),
                to_battlefield: true,
                optional: true,
                rest_bottom_random: true,
                ..Default::default()
            })),
            ..Default::default()
        }],
        ..creature("Kinnan, Bonder Prodigy", cost(&[g(), u()]), vec![CreatureType::Human, CreatureType::Druid], 2, 2)
    })
}

/// Kolvori, God of Kinship // The Ringhart Crest.
pub fn kolvori_god_of_kinship() -> CardDefinition {
    let crest = CardDefinition {
        name: "The Ringhart Crest",
        cost: cost(&[generic(1), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        as_enters_effect: Some(Effect::NameCreatureType { what: Selector::This }),
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::RestrictedToChosenTypeOrLegendary(Box::new(ManaPayload::Colors(
                    vec![Color::Green],
                ))),
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    let three_legends = || Predicate::SelectorCountAtLeast {
        sel: yours(R::Creature.and(R::HasSupertype(Supertype::Legendary))),
        n: Value::Const(3),
    };
    legendary(CardDefinition {
        static_abilities: vec![
            StaticAbility {
                description: "As long as you control three or more legendary creatures, Kolvori gets +4/+2.",
                effect: StaticEffect::WhileCondition {
                    condition: three_legends(),
                    inner: Box::new(StaticEffect::PumpPT { applies_to: Selector::This, power: 4, toughness: 2 }),
                },
            },
            StaticAbility {
                description: "As long as you control three or more legendary creatures, Kolvori has vigilance.",
                effect: StaticEffect::WhileCondition {
                    condition: three_legends(),
                    inner: Box::new(StaticEffect::GrantKeyword { applies_to: Selector::This, keyword: Keyword::Vigilance }),
                },
            },
        ],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), g()]),
            tap_cost: true,
            effect: Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(6),
                pick_filter: Some(R::Creature.and(R::HasSupertype(Supertype::Legendary))),
                // "You may reveal …"; "the rest … in a random order".
                optional: true,
                rest_bottom_random: true,
                ..Default::default()
            })),
            ..Default::default()
        }],
        back_face: Some(Box::new(crest)),
        ..creature("Kolvori, God of Kinship", cost(&[generic(2), g(), g()]), vec![CreatureType::God], 2, 4)
    })
}

/// Kytheon, Hero of Akros // Gideon, Battle-Forged.
pub fn kytheon_hero_of_akros() -> CardDefinition {
    let gideon = walker(
        "Gideon, Battle-Forged",
        ManaCost::default(),
        PlaneswalkerSubtype::Gideon,
        3,
        vec![
            // +2: up to one target creature an opponent controls attacks
            // Gideon during its controller's next turn if able.
            loyalty(
                2,
                Effect::OptionalTargets {
                    min: 0,
                    body: Box::new(Effect::LureTargetToSourceNextTurn {
                        what: target_filtered(R::Creature.and(R::ControlledByOpponent)),
                    }),
                },
            ),
            loyalty(
                1,
                Effect::Seq(vec![
                    Effect::GrantKeyword {
                        what: target_filtered(R::Creature),
                        keyword: Keyword::Indestructible,
                        duration: Duration::UntilNextTurn,
                    },
                    Effect::Untap { what: Selector::Target(0), up_to: None },
                ]),
            ),
            loyalty(
                0,
                Effect::Seq(vec![
                    Effect::BecomeCreature {
                        what: Selector::This,
                        power: Value::Const(4),
                        toughness: Value::Const(4),
                        creature_types: vec![CreatureType::Human, CreatureType::Soldier],
                        keywords: vec![Keyword::Indestructible],
                        duration: Duration::EndOfTurn,
                    },
                    Effect::PreventAllDamageThisTurn { target: Selector::This, redirect_to: None },
                ]),
            ),
        ],
    );
    legendary(CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::EndCombat), EventScope::YourControl).with_filter(Predicate::All(vec![
                Predicate::EntityMatches { what: Selector::This, filter: R::IsAttacking },
                Predicate::AttackedWithCountAtLeast { who: PlayerRef::You, at_least: 3 },
            ])),
            effect: Effect::ExileSelfReturnTransformedToOwner,
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), w()]),
            effect: Effect::GrantKeyword { what: Selector::This, keyword: Keyword::Indestructible, duration: Duration::EndOfTurn },
            ..Default::default()
        }],
        back_face: Some(back(gideon, vec![Color::White])),
        ..creature("Kytheon, Hero of Akros", cost(&[w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 1)
    })
}

/// Liliana, Heretical Healer // Liliana, Defiant Necromancer — the −8's
/// emblem returns each creature that dies at the next end step.
pub fn liliana_heretical_healer() -> CardDefinition {
    let necromancer = walker(
        "Liliana, Defiant Necromancer",
        ManaCost::default(),
        PlaneswalkerSubtype::Liliana,
        3,
        vec![
            loyalty(2, Effect::Discard { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::ONE, random: false }),
            LoyaltyAbility { condition: None,
                loyalty_cost: 0,
                x_cost: true,
                effect: Effect::Move {
                    what: target_filtered(
                        R::Creature
                            .and(R::HasSupertype(Supertype::Legendary).negate())
                            .and(R::ManaValueExactlyXFromCost)
                            .and(R::InYourGraveyard),
                    ),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
            },
            // −8: "Whenever a creature dies, return it to the battlefield
            // under your control at the beginning of the next end step."
            loyalty(
                -8,
                Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Liliana, Defiant Necromancer".into(),
                    statics: vec![],
                    triggered: vec![TriggeredAbility {
                        event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer),
                        effect: Effect::DelayUntilWithCapture {
                            kind: crate::effect::DelayedTriggerKind::NextEndStep,
                            capture: Selector::TriggerSource,
                            body: Box::new(Effect::If {
                                cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::InGraveyard },
                                then: Box::new(Effect::Move {
                                    what: Selector::Target(0),
                                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                                }),
                                else_: Box::new(Effect::Noop),
                            }),
                        },
                    }],
                },
            ),
        ],
    );
    legendary(CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnotherOfYours)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::NotToken }),
            // "If you do": only the trigger that still finds the creature
            // Liliana flips her and makes a Zombie (ruling: one of several).
            effect: Effect::If {
                cond: Predicate::EntityMatches { what: Selector::This, filter: R::Creature.and(R::OnBattlefield) },
                then: Box::new(Effect::Seq(vec![
                    Effect::ExileSelfReturnTransformedToOwner,
                    make(PlayerRef::You, 1, token("Zombie", vec![Color::Black], vec![CreatureType::Zombie], 2, 2, vec![])),
                ])),
                else_: Box::new(Effect::Noop),
            },
        }],
        back_face: Some(back(necromancer, vec![Color::Black])),
        ..creature(
            "Liliana, Heretical Healer",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            3,
        )
    })
}

/// Ludevic, Necrogenius // Olag, Ludevic's Hubris — transforms exiling X
/// creature cards; Olag copies the one you choose.
pub fn ludevic_necrogenius() -> CardDefinition {
    // CR 712.11 / 707.9b — "as this transforms", it becomes a copy of a
    // creature card the cost exiled, then gets one +1/+1 counter per such card.
    let olag = CardDefinition {
        as_transforms_effect: Some(Effect::Seq(vec![
            crate::effect::shortcut::choose_one_then(
                Selector::MatchingAmong { inner: std::sync::Arc::new(Selector::CardExiledWithSource), filter: R::Creature },
                PlayerRef::You,
                Effect::BecomeCopyOfExiledCard { what: crate::effect::shortcut::chosen_one(), base_pt: Some((4, 4)) },
            ),
            Effect::AmendCopiableValues {
                what: Selector::This,
                name: Some("Olag, Ludevic's Hubris"),
                set_creature_types: None,
                add_creature_types: vec![CreatureType::Zombie],
                legendary: true,
                add_colors: vec![Color::Blue, Color::Black],
                set_card_types: None,
            },
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::CardsExiledWithSourceMatching(R::Creature),
            },
        ])),
        ..legendary(creature("Olag, Ludevic's Hubris", ManaCost::default(), vec![CreatureType::Zombie], 4, 4))
    };
    let mill = || Effect::Mill { who: Selector::You, amount: Value::ONE };
    legendary(CardDefinition {
        triggered_abilities: vec![etb(mill()), on_attack(mill())],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[x(), u(), u(), b(), b()]),
            sorcery_speed: true,
            exile_other_filter: Some((R::Creature.and(R::InYourGraveyard), 1)),
            exile_other_x: true,
            exile_other_linked: true,
            x_nonzero: true,
            effect: transform_self(),
            ..Default::default()
        }],
        back_face: Some(back(olag, vec![Color::Blue, Color::Black])),
        ..creature("Ludevic, Necrogenius", cost(&[u(), b()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 3)
    })
}

/// Nicol Bolas, the Ravager // Nicol Bolas, the Arisen — the −12 exiles all
/// but the last card of target player's library.
pub fn nicol_bolas_the_ravager() -> CardDefinition {
    let arisen = walker(
        "Nicol Bolas, the Arisen",
        ManaCost::default(),
        PlaneswalkerSubtype::Bolas,
        7,
        vec![
            loyalty(2, Effect::Draw { who: Selector::You, amount: Value::Const(2) }),
            loyalty(-3, Effect::DealDamage { to: target_filtered(R::Creature.or(R::Planeswalker)), amount: Value::Const(10) }),
            loyalty(
                -4,
                Effect::Move {
                    what: target_filtered(R::Creature.or(R::Planeswalker).and(R::InGraveyard)),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
            ),
            // −12: exile all but the last card of target player's library.
            loyalty(
                -12,
                Effect::ExileTopOfLibrary {
                    who: target_filtered(R::Player),
                    amount: Value::Diff(std::sync::Arc::new(Value::LibrarySizeOf(PlayerRef::Target(0))), std::sync::Arc::new(Value::ONE)),
                    link_to_source: false,
                    face_down: false,
                },
            ),
        ],
    );
    legendary(CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Discard {
            who: Selector::Player(PlayerRef::EachOpponent),
            amount: Value::ONE,
            random: false,
        })],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4), u(), b(), r()]),
            sorcery_speed: true,
            effect: Effect::ExileSelfReturnTransformedToOwner,
            ..Default::default()
        }],
        back_face: Some(back(arisen, vec![Color::Blue, Color::Black, Color::Red])),
        ..creature(
            "Nicol Bolas, the Ravager",
            cost(&[generic(1), u(), b(), r()]),
            vec![CreatureType::Elder, CreatureType::Dragon],
            4,
            4,
        )
    })
}

/// Nissa, Vastwood Seer // Nissa, Sage Animist.
pub fn nissa_vastwood_seer() -> CardDefinition {
    let animist = walker(
        "Nissa, Sage Animist",
        ManaCost::default(),
        PlaneswalkerSubtype::Nissa,
        3,
        vec![
            loyalty(
                1,
                Effect::If {
                    cond: Predicate::SelectorExists(Selector::MatchingAmong {
                        inner: std::sync::Arc::new(Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE }),
                        filter: R::Land,
                    }),
                    then: Box::new(Effect::Move {
                        what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE },
                        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                    }),
                    else_: Box::new(Effect::Move {
                        what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE },
                        to: ZoneDest::Hand(PlayerRef::You),
                    }),
                },
            ),
            loyalty(
                -2,
                make(
                    PlayerRef::You,
                    1,
                    Arc::new(TokenDefinition {
                        supertypes: vec![Supertype::Legendary],
                        ..(*token("Ashaya, the Awoken World", vec![Color::Green], vec![CreatureType::Elemental], 4, 4, vec![])).clone()
                    }),
                ),
            ),
            loyalty(
                -7,
                Effect::ApplyToTargets {
                    max_targets: 6,
                    min_targets: 0,
                    filter: R::Land,
                    effect: Box::new(Effect::Seq(vec![
                        Effect::Untap { what: Selector::Target(0), up_to: None },
                        Effect::BecomeCreature {
                            what: Selector::Target(0),
                            power: Value::Const(6),
                            toughness: Value::Const(6),
                            creature_types: vec![CreatureType::Elemental],
                            keywords: vec![],
                            duration: Duration::Permanent,
                        },
                    ])),
                },
            ),
        ],
    );
    legendary(CardDefinition {
        triggered_abilities: vec![
            etb(Effect::MayDo {
                description: "Search for a basic Forest card?".into(),
                body: Box::new(Effect::Search {
                    who: PlayerRef::You,
                    filter: R::IsBasicLand.and(R::HasLandType(LandType::Forest)),
                    to: ZoneDest::Hand(PlayerRef::You),
                }),
            }),
            crate::effect::shortcut::recheck_filter(TriggeredAbility {
                event: EventSpec::new(EventKind::LandPlayed, EventScope::YourControl).with_filter(Predicate::SelectorCountAtLeast {
                    sel: yours(R::Land),
                    n: Value::Const(7),
                }),
                effect: Effect::ExileSelfReturnTransformedToOwner,
            }),
        ],
        back_face: Some(back(animist, vec![Color::Green])),
        ..creature("Nissa, Vastwood Seer", cost(&[generic(2), g()]), vec![CreatureType::Elf, CreatureType::Scout], 2, 2)
    })
}

/// Rimewood Falls — Snow Land — Forest Island, enters tapped.
pub fn rimewood_falls() -> CardDefinition {
    snow_dual("Rimewood Falls", [LandType::Forest, LandType::Island], [Color::Green, Color::Blue])
}

/// Sisay, Weatherlight Captain — +1/+1 per color among your other
/// legendary permanents; {W}{U}{B}{R}{G}: fetch a legendary permanent with
/// mana value less than its power.
pub fn sisay_weatherlight_captain() -> CardDefinition {
    let colors = || {
        Value::DistinctColorsAmong(std::sync::Arc::new(yours(R::Permanent.and(R::HasSupertype(Supertype::Legendary)).and(R::OtherThanSource))))
    };
    legendary(CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "Sisay gets +1/+1 for each color among other legendary permanents you control.",
            effect: StaticEffect::PumpSelfByValue { amount: colors(), per_power: 1, per_toughness: 1 },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w(), u(), b(), r(), g()]),
            effect: Effect::Search {
                who: PlayerRef::You,
                filter: R::PermanentCard.and(R::HasSupertype(Supertype::Legendary)).and(R::ManaValueLessThanSourcePower),
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
            },
            ..Default::default()
        }],
        ..creature(
            "Sisay, Weatherlight Captain",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    })
}

/// Thaumatic Compass // Spires of Orazca.
pub fn thaumatic_compass() -> CardDefinition {
    let spires = CardDefinition {
        supertypes: vec![],
        ..land(
            "Spires of Orazca",
            vec![
                add_colorless(),
                tap(Effect::Seq(vec![
                    Effect::Untap { what: target_filtered(R::Creature.and(R::IsAttacking).and(R::ControlledByOpponent)), up_to: None },
                    Effect::RemoveFromCombat { what: Selector::Target(0) },
                ])),
            ],
        )
    };
    CardDefinition {
        name: "Thaumatic Compass",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            tap_cost: true,
            effect: Effect::Search { who: PlayerRef::You, filter: R::IsBasicLand, to: ZoneDest::Hand(PlayerRef::You) },
            ..Default::default()
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                .with_filter(Predicate::SelectorCountAtLeast { sel: yours(R::Land), n: Value::Const(7) }),
            effect: transform_self(),
        }],
        back_face: Some(Box::new(spires)),
        ..Default::default()
    }
}

/// Treasure Map // Treasure Cove.
pub fn treasure_map() -> CardDefinition {
    let cove = CardDefinition {
        supertypes: vec![],
        ..land(
            "Treasure Cove",
            vec![
                add_colorless(),
                ActivatedAbility {
                    tap_cost: true,
                    sac_other_filter: Some((R::HasArtifactSubtype(ArtifactSubtype::Treasure), 1)),
                    effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
                    ..Default::default()
                },
            ],
        )
    };
    CardDefinition {
        name: "Treasure Map",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            effect: Effect::Seq(vec![
                Effect::Scry { who: PlayerRef::You, amount: Value::ONE },
                Effect::AddCounter { what: Selector::This, kind: CounterType::Landmark, amount: Value::ONE },
                Effect::If {
                    cond: Predicate::SourceHasCountersAtLeast { counter: CounterType::Landmark, n: 3 },
                    then: Box::new(Effect::Seq(vec![
                        Effect::RemoveCounter { what: Selector::This, kind: CounterType::Landmark, amount: Value::Const(3) },
                        transform_self(),
                        make(PlayerRef::You, 3, Arc::new(treasure_token())),
                    ])),
                    else_: Box::new(Effect::Noop),
                },
            ]),
            ..Default::default()
        }],
        back_face: Some(Box::new(cove)),
        ..Default::default()
    }
}

/// Valki, God of Lies // Tibalt, Cosmic Impostor — the cards Tibalt exiles
/// are yours to play with mana of any color (his emblem).
pub fn valki_god_of_lies() -> CardDefinition {
    // The emblem Tibalt gives as he enters: "you may play cards exiled with
    // Tibalt, and spend mana as though it were mana of any color to cast
    // those spells" — stamped on each card as his abilities exile it, so it
    // outlives him as the emblem does.
    let playable = |what: Selector| Effect::GrantMayPlay {
        what,
        duration: crate::card::MayPlayDuration::WhileExiled,
        to_owner: false,
        exile_after: false,
        pay_own_cost: true,
        any_color: true,
    };
    let exiled = || Selector::ExiledThisResolution { filter: R::Any };
    let tibalt = walker(
        "Tibalt, Cosmic Impostor",
        cost(&[generic(5), b(), r()]),
        PlaneswalkerSubtype::Tibalt,
        5,
        vec![
            loyalty(
                2,
                Effect::Seq(vec![
                    Effect::ExileTopOfLibrary {
                        who: Selector::Player(PlayerRef::EachPlayer),
                        amount: Value::ONE,
                        link_to_source: true,
                        face_down: false,
                    },
                    playable(exiled()),
                ]),
            ),
            loyalty(
                -3,
                Effect::Seq(vec![
                    Effect::Move { what: target_filtered(R::Artifact.or(R::Creature)), to: ZoneDest::Exile },
                    playable(exiled()),
                ]),
            ),
            loyalty(
                -8,
                Effect::Seq(vec![
                    Effect::Move {
                        what: Selector::EachMatching {
                            zone: crate::effect::ZoneRef::Graveyard(PlayerRef::EachPlayer),
                            filter: R::Any,
                        },
                        to: ZoneDest::Exile,
                    },
                    playable(exiled()),
                    Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Red, Color::Red, Color::Red]) },
                ]),
            ),
        ],
    );
    legendary(CardDefinition {
        triggered_abilities: vec![etb(Effect::ForEach {
            selector: Selector::Player(PlayerRef::EachOpponent),
            // "a creature card they revealed" — your pick per opponent (CR 608.2d).
            body: Box::new(choose_one_then(
                Selector::CardsInZone { who: PlayerRef::Triggerer, zone: Zone::Hand, filter: R::Creature },
                PlayerRef::You,
                Effect::ExileUntilSourceLeaves { what: chosen_one(), return_to: crate::card::ExileReturnZone::Hand },
            )),
        })],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[x()]),
            effect: Effect::BecomeCopyOfExiledCard {
                what: Selector::MatchingAmong {
                    inner: std::sync::Arc::new(Selector::CardExiledWithSource),
                    filter: R::ManaValueExactlyXFromCost,
                },
                base_pt: None,
            },
            ..Default::default()
        }],
        back_face: Some(Box::new(tibalt)),
        ..creature("Valki, God of Lies", cost(&[generic(1), b()]), vec![CreatureType::God], 2, 1)
    })
}

/// Voldaren Pariah // Abolisher of Bloodlines — flying; madness {B}{B}{B};
/// sacrifice three other creatures: transform, and the Abolisher makes an
/// opponent sacrifice three.
pub fn voldaren_pariah() -> CardDefinition {
    let abolisher = CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
            effect: crate::effect::shortcut::on_target_opponent(Effect::Sacrifice { who: Selector::Player(PlayerRef::Target(0)), count: Value::Const(3), filter: R::Creature }),
        }],
        ..creature("Abolisher of Bloodlines", ManaCost::default(), vec![CreatureType::Eldrazi, CreatureType::Vampire], 6, 5)
    };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Madness(cost(&[b(), b(), b()]))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature.and(R::OtherThanSource), 3)),
            effect: transform_self(),
            ..Default::default()
        }],
        back_face: Some(back(abolisher, vec![])),
        ..creature(
            "Voldaren Pariah",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Vampire, CreatureType::Horror],
            3,
            3,
        )
    }
}

/// Woodland Chasm — Snow Land — Swamp Forest, enters tapped.
pub fn woodland_chasm() -> CardDefinition {
    snow_dual("Woodland Chasm", [LandType::Swamp, LandType::Forest], [Color::Black, Color::Green])
}
