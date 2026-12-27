//! Planechase (OHOP / PC2) — plane and phenomenon cards for the CR 901
//! variant. They live in the planar deck and function from the command zone;
//! the planar die's chaos face fires their `ChaosEnsues` triggers and its
//! Planeswalker face turns the next one face up. Tests in `classic_sets/ohop`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope,
    EventSpec,
    Keyword, Predicate, SelectionRequirement as R, StaticAbility, Subtypes, TokenDefinition,
    TriggeredAbility, Zone,
};
use crate::effect::shortcut::{
    choose_one_then, grant_tap_for_any_color, investigate, target_any, target_filtered,
};
use crate::effect::{
    Duration, Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, cost, r};

/// A plane: statics and triggers that function from the command zone.
pub(super) fn plane(
    name: &'static str,
    statics: Vec<StaticAbility>,
    triggered_abilities: Vec<TriggeredAbility>,
) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Plane],
        static_abilities: statics,
        triggered_abilities,
        ..Default::default()
    }
}

/// A phenomenon: one "when you encounter this" trigger, after which its
/// controller planeswalks away (CR 704.6f).
pub(super) fn phenomenon(name: &'static str, on_encounter: Effect) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Phenomenon],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Encountered, EventScope::SelfSource),
            effect: on_encounter,
        }],
        ..Default::default()
    }
}

/// "Whenever chaos ensues, …"
pub(super) fn chaos(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::ChaosEnsues, EventScope::SelfSource),
        effect,
    }
}

pub(super) fn token(
    name: &'static str,
    p: i32,
    t: i32,
    colors: Vec<Color>,
    types: Vec<CreatureType>,
    keywords: Vec<Keyword>,
) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        colors,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        keywords,
        ..Default::default()
    }
}

/// Academy at Tolaria West — an empty hand refills to seven; chaos empties it.
pub fn academy_at_tolaria_west() -> CardDefinition {
    plane(
        "Academy at Tolaria West",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(TurnStep::End),
                    EventScope::ActivePlayer,
                )
                .with_filter(Predicate::ValueAtMost(
                    Value::HandSizeOf(PlayerRef::You),
                    Value::ZERO,
                )),
                effect: Effect::Draw { who: Selector::You, amount: Value::Const(7) },
            },
            chaos(Effect::Discard {
                who: Selector::You,
                amount: Value::HandSizeOf(PlayerRef::You),
                random: false,
            }),
        ],
    )
}

/// Krosa — everything is two sizes bigger; chaos pays out all five colours.
pub fn krosa() -> CardDefinition {
    plane(
        "Krosa",
        vec![StaticAbility {
            description: "All creatures get +2/+2.",
            effect: StaticEffect::AnthemForFilter {
                filter: R::Creature,
                power: 2,
                toughness: 2,
                keywords: vec![],
                opponents: false,
                all_players: true,
                only_your_turn: false,
                scale_by_counters_on_self: None,
            },
        }],
        vec![chaos(Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::Colors(vec![
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Red,
                Color::Green,
            ]),
        })],
    )
}

/// Lethe Lake — ten off your library each upkeep, ten off anyone's on chaos.
pub fn lethe_lake() -> CardDefinition {
    plane(
        "Lethe Lake",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(TurnStep::Upkeep),
                    EventScope::ActivePlayer,
                ),
                effect: Effect::Mill { who: Selector::You, amount: Value::Const(10) },
            },
            chaos(Effect::Mill {
                who: Selector::Player(PlayerRef::Target(0)),
                amount: Value::Const(10),
            }),
        ],
    )
}

/// Panopticon — a card for arriving, one every draw step, one on chaos.
pub fn panopticon() -> CardDefinition {
    plane(
        "Panopticon",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::Encountered, EventScope::SelfSource),
                effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
            },
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(TurnStep::Draw),
                    EventScope::ActivePlayer,
                ),
                effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
            },
            chaos(Effect::Draw { who: Selector::You, amount: Value::ONE }),
        ],
    )
}

/// Sanctum of Serra — leaving it wipes the board; chaos resets you to 20.
pub fn sanctum_of_serra() -> CardDefinition {
    plane(
        "Sanctum of Serra",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::PlaneswalkedAwayFrom, EventScope::SelfSource),
                effect: Effect::Destroy {
                    what: Selector::EachPermanent(R::Land.negate()),
                },
            },
            chaos(Effect::MayDo {
                description: "Have your life total become 20".into(),
                body: Box::new(Effect::SetLifeTotal {
                    who: Selector::You,
                    amount: Value::Const(20),
                }),
            }),
        ],
    )
}

/// The Eon Fog — nothing untaps; chaos untaps your board anyway.
pub fn the_eon_fog() -> CardDefinition {
    plane(
        "The Eon Fog",
        vec![StaticAbility {
            description: "Players skip their untap steps.",
            effect: StaticEffect::PermanentsDontUntap,
        }],
        vec![chaos(Effect::Untap {
            what: Selector::EachPermanent(R::ControlledByYou),
            up_to: None,
        })],
    )
}

/// The Fourth Sphere — a nonblack creature a turn; chaos pays you a Zombie.
pub fn the_fourth_sphere() -> CardDefinition {
    plane(
        "The Fourth Sphere",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(TurnStep::Upkeep),
                    EventScope::ActivePlayer,
                ),
                effect: Effect::Sacrifice {
                    who: Selector::You,
                    count: Value::ONE,
                    filter: R::Creature.and(R::HasColor(Color::Black).negate()),
                },
            },
            chaos(Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::ONE,
                definition: std::sync::Arc::new(token(
                    "Zombie",
                    2,
                    2,
                    vec![Color::Black],
                    vec![CreatureType::Zombie],
                    vec![],
                )),
            }),
        ],
    )
}

/// The Hippodrome — everything shrinks by five power; chaos finishes the job.
pub fn the_hippodrome() -> CardDefinition {
    plane(
        "The Hippodrome",
        vec![StaticAbility {
            description: "All creatures get -5/-0.",
            effect: StaticEffect::AnthemForFilter {
                filter: R::Creature,
                power: -5,
                toughness: 0,
                keywords: vec![],
                opponents: false,
                all_players: true,
                only_your_turn: false,
                scale_by_counters_on_self: None,
            },
        }],
        vec![chaos(Effect::MayDo {
            description: "Destroy target creature if its power is 0 or less?".into(),
            body: Box::new(Effect::Destroy {
                // Any creature; its power is asked as this resolves.
                what: crate::effect::Selector::MatchingAmong {
                    inner: std::sync::Arc::new(crate::effect::shortcut::target_filtered(R::Creature)),
                    filter: R::PowerAtMost(0),
                },
            }),
        })],
    )
}

/// Goldmeadow — every land brings three Goats; chaos brings one more.
pub fn goldmeadow() -> CardDefinition {
    plane(
        "Goldmeadow",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnyPlayer)
                    .with_filter(Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::Land,
                    }),
                effect: Effect::CreateToken {
                    who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource)),
                    count: Value::Const(3),
                    definition: std::sync::Arc::new(token(
                        "Goat",
                        0,
                        1,
                        vec![Color::White],
                        vec![CreatureType::Goat],
                        vec![],
                    )),
                },
            },
            chaos(Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::ONE,
                definition: std::sync::Arc::new(token(
                    "Goat",
                    0,
                    1,
                    vec![Color::White],
                    vec![CreatureType::Goat],
                    vec![],
                )),
            }),
        ],
    )
}

/// Shiv — every creature can firebreathe; chaos mints a Dragon.
pub fn shiv() -> CardDefinition {
    plane(
        "Shiv",
        vec![StaticAbility {
            description: "All creatures have \"{R}: This creature gets +1/+0 until end of turn.\"",
            effect: StaticEffect::GrantActivatedAbility {
                applies_to: Selector::EachPermanent(R::Creature),
                ability: ActivatedAbility {
                    mana_cost: cost(&[r()]),
                    effect: Effect::PumpPT {
                        what: Selector::This,
                        power: Value::ONE,
                        toughness: Value::ZERO,
                        duration: Duration::EndOfTurn,
                    },
                    ..Default::default()
                },
                condition: None,
            },
        }],
        vec![chaos(Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::ONE,
            definition: std::sync::Arc::new(token(
                "Dragon",
                5,
                5,
                vec![Color::Red],
                vec![CreatureType::Dragon],
                vec![Keyword::Flying],
            )),
        })],
    )
}

/// Fields of Summer — two life per spell; chaos offers ten.
pub fn fields_of_summer() -> CardDefinition {
    plane(
        "Fields of Summer",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::AnyPlayer),
                effect: Effect::MayDoBy {
                    who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource)),
                    description: "Gain 2 life".into(),
                    body: Box::new(Effect::GainLife {
                        who: Selector::You,
                        amount: Value::Const(2),
                    }),
                },
            },
            chaos(Effect::MayDo {
                description: "Gain 10 life".into(),
                body: Box::new(Effect::GainLife {
                    who: Selector::You,
                    amount: Value::Const(10),
                }),
            }),
        ],
    )
}

/// Naar Isle — the flames build every upkeep; chaos throws three at a player.
pub fn naar_isle() -> CardDefinition {
    plane(
        "Naar Isle",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(TurnStep::Upkeep),
                    EventScope::ActivePlayer,
                ),
                effect: Effect::Seq(vec![
                    Effect::AddCounter {
                        what: Selector::This,
                        kind: crate::card::CounterType::Flame,
                        amount: Value::ONE,
                    },
                    Effect::DealDamage {
                        to: Selector::You,
                        amount: Value::CountersOn {
                            what: std::sync::Arc::new(Selector::This),
                            kind: crate::card::CounterType::Flame,
                        },
                    },
                ]),
            },
            chaos(Effect::DealDamage {
                to: crate::effect::shortcut::target_filtered(R::Player.or(R::Planeswalker)),
                amount: Value::Const(3),
            }),
        ],
    )
}

/// Undercity Reaches — a card for every connecting hit.
pub fn undercity_reaches() -> CardDefinition {
    plane(
        "Undercity Reaches",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::AnyPlayer),
                effect: Effect::MayDoBy {
                    who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource)),
                    description: "Draw a card".into(),
                    body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                },
            },
            // "You have no maximum hand size for the rest of the game."
            chaos(Effect::SetNoMaxHandSize { who: Selector::You }),
        ],
    )
}

/// Planewide Disaster — the board is swept as you arrive.
pub fn planewide_disaster() -> CardDefinition {
    phenomenon(
        "Planewide Disaster",
        Effect::Destroy { what: Selector::EachPermanent(R::Creature) },
    )
}

/// Mutual Epiphany — everyone draws four on the way through.
pub fn mutual_epiphany() -> CardDefinition {
    phenomenon(
        "Mutual Epiphany",
        Effect::Draw { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::Const(4) },
    )
}

/// `count` creature tokens for you.
pub(super) fn make(count: Value, definition: TokenDefinition) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count,
        definition: std::sync::Arc::new(definition),
    }
}

/// "All creatures have [keyword]", or those `filter` says.
pub(super) fn all_have(description: &'static str, filter: R, keyword: Keyword) -> StaticAbility {
    StaticAbility {
        description,
        effect: StaticEffect::GrantKeyword { applies_to: Selector::EachPermanent(filter), keyword },
    }
}

/// "At the beginning of your upkeep, …"
pub(super) fn upkeep(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::ActivePlayer),
        effect,
    }
}

/// "When you planeswalk to this plane, …"
pub(super) fn arrival(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::Encountered, EventScope::SelfSource),
        effect,
    }
}

pub(super) fn your_creatures() -> Selector {
    Selector::EachPermanent(R::Creature.and(R::ControlledByYou))
}

/// `what` gets +`power`/+`toughness` and `keyword` until end of turn.
pub(super) fn grow(what: Selector, power: Value, toughness: Value, keyword: Option<Keyword>) -> Effect {
    let duration = Duration::EndOfTurn;
    let pump = Effect::PumpPT { what: what.clone(), power, toughness, duration };
    match keyword {
        Some(keyword) => Effect::Seq(vec![pump, Effect::GrantKeyword { what, keyword, duration }]),
        None => pump,
    }
}

/// Gavony — everyone's creatures have vigilance; chaos makes yours last.
pub fn gavony() -> CardDefinition {
    plane(
        "Gavony",
        vec![all_have("All creatures have vigilance.", R::Creature, Keyword::Vigilance)],
        vec![chaos(Effect::GrantKeyword {
            what: your_creatures(),
            keyword: Keyword::Indestructible,
            duration: Duration::EndOfTurn,
        })],
    )
}

/// The Great Forest — toughness deals the damage.
pub fn the_great_forest() -> CardDefinition {
    plane(
        "The Great Forest",
        vec![all_have(
            "Each creature assigns combat damage equal to its toughness rather than its power.",
            R::Creature,
            Keyword::AssignsCombatDamageByToughness,
        )],
        vec![chaos(grow(
            your_creatures(),
            Value::ZERO,
            Value::Const(2),
            Some(Keyword::Trample),
        ))],
    )
}

/// Hedron Fields of Agadeem — the biggest creatures sit still; chaos brings an
/// Eldrazi that does too.
pub fn hedron_fields_of_agadeem() -> CardDefinition {
    let huge = || R::Creature.and(R::PowerAtLeast(7));
    plane(
        "Hedron Fields of Agadeem",
        vec![
            all_have("Creatures with power 7 or greater can't attack.", huge(), Keyword::CantAttack),
            all_have("Creatures with power 7 or greater can't block.", huge(), Keyword::CantBlock),
        ],
        vec![chaos(make(
            Value::ONE,
            token("Eldrazi", 7, 7, vec![], vec![CreatureType::Eldrazi], vec![Keyword::Annihilator(1)]),
        ))],
    )
}

/// Llanowar — every creature taps for two green; chaos untaps yours.
pub fn llanowar() -> CardDefinition {
    plane(
        "Llanowar",
        vec![StaticAbility {
            description: "All creatures have \"{T}: Add {G}{G}.\"",
            effect: StaticEffect::GrantActivatedAbility {
                applies_to: Selector::EachPermanent(R::Creature),
                ability: ActivatedAbility {
                    tap_cost: true,
                    effect: Effect::AddMana {
                        who: PlayerRef::You,
                        pool: ManaPayload::Colors(vec![Color::Green, Color::Green]),
                    },
                    ..Default::default()
                },
                condition: None,
            },
        }],
        vec![chaos(Effect::Untap { what: your_creatures(), up_to: None })],
    )
}

/// Megaflora Jungle — small creatures aren't; chaos brings a Butterfly.
pub fn megaflora_jungle() -> CardDefinition {
    plane(
        "Megaflora Jungle",
        vec![StaticAbility {
            description: "Each creature with mana value 2 or less gets +2/+2.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(R::Creature.and(R::ManaValueAtMost(2))),
                power: 2,
                toughness: 2,
            },
        }],
        vec![chaos(make(
            Value::ONE,
            token(
                "Butterfly",
                1,
                1,
                vec![Color::Green],
                vec![CreatureType::Insect],
                vec![Keyword::Flying],
            ),
        ))],
    )
}

/// Onakke Catacomb — everything is black and deadly.
pub fn onakke_catacomb() -> CardDefinition {
    plane(
        "Onakke Catacomb",
        vec![
            StaticAbility {
                description: "All creatures are black.",
                effect: StaticEffect::SetColorOfMatching {
                    applies_to: Selector::EachPermanent(R::Creature),
                    color: Color::Black,
                },
            },
            all_have("All creatures have deathtouch.", R::Creature, Keyword::Deathtouch),
        ],
        vec![chaos(grow(
            your_creatures(),
            Value::ONE,
            Value::ZERO,
            Some(Keyword::FirstStrike),
        ))],
    )
}

/// Raven's Run — damage withers; chaos withers three creatures more and more.
pub fn ravens_run() -> CardDefinition {
    let wither = |slot: u8| Effect::AddCounter {
        what: Selector::TargetFiltered { slot, filter: R::Creature },
        kind: CounterType::MinusOneMinusOne,
        amount: Value::Const(slot as i32 + 1),
    };
    plane(
        "Raven's Run",
        vec![all_have("All creatures have wither.", R::Creature, Keyword::Wither)],
        vec![chaos(Effect::OptionalTargets {
            min: 1,
            body: Box::new(Effect::Seq(vec![wither(0), wither(1), wither(2)])),
        })],
    )
}

/// Riptide Island — two Slivers a turn; chaos sends them all in.
pub fn riptide_island() -> CardDefinition {
    let slivers = || R::HasCreatureType(CreatureType::Sliver).and(R::ControlledByYou);
    let two = || {
        make(Value::Const(2), token("Sliver", 1, 1, vec![], vec![CreatureType::Sliver], vec![]))
    };
    let how_many = || Value::count(Selector::EachPermanent(slivers()));
    plane(
        "Riptide Island",
        vec![],
        vec![
            arrival(two()),
            upkeep(two()),
            chaos(grow(
                Selector::EachPermanent(slivers()),
                how_many(),
                how_many(),
                Some(Keyword::Haste),
            )),
        ],
    )
}

/// Sokenzan — bigger, faster, and again on chaos.
pub fn sokenzan() -> CardDefinition {
    plane(
        "Sokenzan",
        vec![StaticAbility {
            description: "All creatures get +1/+1 and have haste.",
            effect: StaticEffect::AnthemForFilter {
                filter: R::Creature,
                power: 1,
                toughness: 1,
                keywords: vec![Keyword::Haste],
                opponents: false,
                all_players: true,
                only_your_turn: false,
                scale_by_counters_on_self: None,
            },
        }],
        vec![chaos(Effect::Seq(vec![
            Effect::Untap {
                what: Selector::EachPermanent(R::Creature.and(R::AttackedThisTurn)),
                up_to: None,
            },
            Effect::AdditionalCombatPhaseAfterMain { count: Value::ONE },
        ]))],
    )
}

/// Stronghold Furnace — all damage doubles.
pub fn stronghold_furnace() -> CardDefinition {
    plane(
        "Stronghold Furnace",
        vec![StaticAbility {
            description: "If a source would deal damage, it deals double that damage instead.",
            effect: StaticEffect::DoubleDamageDealt,
        }],
        vec![chaos(Effect::DealDamage { to: target_any(), amount: Value::ONE })],
    )
}

/// Takenuma — a card for each creature that leaves; chaos takes one of yours
/// home.
pub fn takenuma() -> CardDefinition {
    plane(
        "Takenuma",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::AnyPlayer)
                    .with_filter(Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::Creature,
                    }),
                effect: Effect::Draw {
                    who: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(
                        Selector::TriggerSource,
                    ))),
                    amount: Value::ONE,
                },
            },
            chaos(Effect::Move {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            }),
        ],
    )
}

/// Tazeem — nothing blocks; chaos draws a card for each of your lands.
pub fn tazeem() -> CardDefinition {
    plane(
        "Tazeem",
        vec![all_have("Creatures can't block.", R::Creature, Keyword::CantBlock)],
        vec![chaos(Effect::Draw {
            who: Selector::You,
            amount: Value::PermanentCountControlledByMatching(PlayerRef::You, R::Land),
        })],
    )
}

/// Truga Jungle — every land makes any colour; chaos finds more of them.
pub fn truga_jungle() -> CardDefinition {
    plane(
        "Truga Jungle",
        vec![grant_tap_for_any_color(R::Land)],
        vec![chaos(Effect::RevealTopTakeMatchingToHand {
            may: false,
            who: PlayerRef::You,
            count: Value::Const(3),
            filter: R::Land,
            distinct_powers: false,
        })],
    )
}

/// UNIT Headquarters — a Soldier a turn; chaos trains them all.
pub fn unit_headquarters() -> CardDefinition {
    let soldier = || {
        let soldier =
            token("Soldier", 1, 1, vec![Color::White], vec![CreatureType::Soldier], vec![]);
        make(Value::ONE, TokenDefinition { tapped: true, ..soldier })
    };
    plane(
        "UNIT Headquarters",
        vec![],
        vec![
            arrival(soldier()),
            upkeep(soldier()),
            chaos(Effect::AddCounter {
                what: your_creatures(),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            }),
        ],
    )
}

/// The Zephyr Maze — fliers hit harder than walkers; chaos lifts one of them.
pub fn the_zephyr_maze() -> CardDefinition {
    let pump = |description, filter, power| StaticAbility {
        description,
        effect: StaticEffect::PumpPT {
            applies_to: Selector::EachPermanent(filter),
            power,
            toughness: 0,
        },
    };
    let flies = || R::HasKeyword(Keyword::Flying);
    plane(
        "The Zephyr Maze",
        vec![
            pump("Creatures with flying get +2/+0.", R::Creature.and(flies()), 2),
            pump("Creatures without flying get -2/-0.", R::Creature.and(flies().negate()), -2),
        ],
        vec![chaos(Effect::GrantKeyword {
            what: target_filtered(R::Creature),
            keyword: Keyword::Flying,
            duration: Duration::EndOfTurn,
        })],
    )
}

/// Antarctic Research Base — a Clue a turn; chaos grows something odd.
pub fn antarctic_research_base() -> CardDefinition {
    let artifacts = R::Artifact.and(R::ControlledByYou);
    plane(
        "Antarctic Research Base",
        vec![],
        vec![
            arrival(investigate(1)),
            upkeep(investigate(1)),
            chaos(Effect::Seq(vec![
                Effect::AddCounter {
                    what: target_filtered(R::Creature.and(R::ControlledByYou)),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::count(Selector::EachPermanent(artifacts)),
                },
                Effect::AddCreatureTypes {
                    what: Selector::Target(0),
                    creature_types: vec![CreatureType::Plant],
                    duration: Duration::Permanent,
                },
            ])),
        ],
    )
}

/// Bloodhill Bastion — creatures arrive swinging; chaos sends one of yours in
/// again.
pub fn bloodhill_bastion() -> CardDefinition {
    let arrives = |keyword| Effect::GrantKeyword {
        what: Selector::TriggerSource,
        keyword,
        duration: Duration::EndOfTurn,
    };
    plane(
        "Bloodhill Bastion",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnyPlayer)
                    .with_filter(Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::Creature,
                    }),
                effect: Effect::Seq(vec![arrives(Keyword::DoubleStrike), arrives(Keyword::Haste)]),
            },
            chaos(Effect::Seq(vec![
                Effect::Exile {
                    what: target_filtered(
                        R::Creature.and(R::ControlledByYou).and(R::NotToken),
                    ),
                },
                Effect::Move {
                    what: Selector::Target(0),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
            ])),
        ],
    )
}

/// Inys Haen — three off your library a turn; the lands come back when you
/// leave, anything else on chaos.
pub fn inys_haen() -> CardDefinition {
    let mill = || Effect::Mill { who: Selector::You, amount: Value::Const(3) };
    plane(
        "Inys Haen",
        vec![],
        vec![
            arrival(mill()),
            upkeep(mill()),
            TriggeredAbility {
                event: EventSpec::new(EventKind::PlaneswalkedAwayFrom, EventScope::SelfSource),
                effect: Effect::Move {
                    what: Selector::CardsInZone {
                        who: PlayerRef::EachPlayer,
                        zone: Zone::Graveyard,
                        filter: R::Land,
                    },
                    to: ZoneDest::Battlefield {
                        controller: PlayerRef::OwnerOfMoved,
                        tapped: true,
                    },
                },
            },
            chaos(Effect::Move {
                what: target_filtered(R::Nonland.from_your_graveyard()),
                to: ZoneDest::Hand(PlayerRef::You),
            }),
        ],
    )
}

/// Littjara — a changeling a turn; chaos grows one tribe.
pub fn littjara() -> CardDefinition {
    let changeling = || {
        let shapeshifter = token(
            "Shapeshifter",
            2,
            2,
            vec![Color::Blue],
            vec![CreatureType::Shapeshifter],
            vec![Keyword::Changeling],
        );
        make(Value::ONE, shapeshifter)
    };
    plane(
        "Littjara",
        vec![],
        vec![
            arrival(changeling()),
            upkeep(changeling()),
            chaos(Effect::ChooseCreatureTypeThen {
                who: PlayerRef::You,
                then: Box::new(Effect::AddCounter {
                    what: Selector::EachPermanent(
                        R::Creature.and(R::ControlledByYou).and(R::IsSourceChosenCreatureType),
                    ),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                }),
            }),
        ],
    )
}

/// Minamo — a card per spell, for whoever casts it.
pub fn minamo() -> CardDefinition {
    plane(
        "Minamo",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::AnyPlayer),
                effect: Effect::MayDoBy {
                    who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource)),
                    description: "Draw a card".into(),
                    body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                },
            },
            chaos(Effect::EachPlayerDoes {
                who: PlayerRef::EachPlayer,
                body: Box::new(Effect::MayDo {
                    description: "Return a blue card from your graveyard to your hand".into(),
                    body: Box::new(choose_one_then(
                        Selector::CardsInZone {
                            who: PlayerRef::You,
                            zone: Zone::Graveyard,
                            filter: R::HasColor(Color::Blue),
                        },
                        PlayerRef::You,
                        Effect::Move {
                            what: Selector::SeparatedPile { chosen: true },
                            to: ZoneDest::Hand(PlayerRef::You),
                        },
                    )),
                }),
            }),
        ],
    )
}

/// Murasa — a basic for every creature; chaos wakes a land for good.
pub fn murasa() -> CardDefinition {
    plane(
        "Murasa",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnyPlayer)
                    .with_filter(Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::Creature.and(R::NotToken),
                    }),
                effect: Effect::MayDoBy {
                    who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource)),
                    description: "Search your library for a basic land card".into(),
                    body: Box::new(Effect::Search {
                        who: PlayerRef::You,
                        filter: R::IsBasicLand,
                        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                    }),
                },
            },
            chaos(Effect::BecomeCreature {
                what: target_filtered(R::Land),
                power: Value::Const(4),
                toughness: Value::Const(4),
                creature_types: vec![],
                keywords: vec![],
                duration: Duration::Permanent,
            }),
        ],
    )
}

/// Nephalia — seven into the graveyard and one back at random, every turn.
pub fn nephalia() -> CardDefinition {
    plane(
        "Nephalia",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(TurnStep::End),
                    EventScope::ActivePlayer,
                ),
                effect: Effect::Seq(vec![
                    Effect::Mill { who: Selector::You, amount: Value::Const(7) },
                    Effect::ReturnRandomFromGraveyard {
                        who: PlayerRef::You,
                        filter: R::Any,
                        count: Value::ONE,
                    },
                ]),
            },
            chaos(Effect::Move {
                what: target_filtered(R::InYourGraveyard),
                to: ZoneDest::Hand(PlayerRef::You),
            }),
        ],
    )
}

/// Orochi Colony — a basic for every hit; chaos lets one through.
pub fn orochi_colony() -> CardDefinition {
    plane(
        "Orochi Colony",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl),
                effect: Effect::MayDo {
                    description: "Search your library for a basic land card".into(),
                    body: Box::new(Effect::Search {
                        who: PlayerRef::You,
                        filter: R::IsBasicLand,
                        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                    }),
                },
            },
            chaos(Effect::GrantKeyword {
                what: target_filtered(R::Creature),
                keyword: Keyword::Unblockable,
                duration: Duration::EndOfTurn,
            }),
        ],
    )
}

/// Spectrox Mines — three life for a Treasure, every turn.
pub fn spectrox_mines() -> CardDefinition {
    let dig = || {
        Effect::Seq(vec![
            Effect::LoseLife { who: Selector::You, amount: Value::Const(3) },
            make(Value::ONE, crabomination_base::tokens::treasure_token()),
        ])
    };
    let rogue = token(
        "Human Rogue",
        2,
        2,
        vec![Color::Black],
        vec![CreatureType::Human, CreatureType::Rogue],
        vec![],
    );
    plane(
        "Spectrox Mines",
        vec![],
        vec![
            arrival(dig()),
            upkeep(dig()),
            chaos(Effect::Seq(vec![
                make(Value::ONE, crabomination_base::tokens::food_token()),
                make(Value::ONE, rogue),
            ])),
        ],
    )
}

/// Tember City — lands burn their players; chaos costs the others a permanent.
pub fn tember_city() -> CardDefinition {
    plane(
        "Tember City",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::TappedForMana, EventScope::AnyPlayer).with_filter(
                    Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Land },
                ),
                effect: Effect::DealDamage {
                    to: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(
                        Selector::TriggerSource,
                    ))),
                    amount: Value::ONE,
                },
            },
            chaos(Effect::Sacrifice {
                who: Selector::Player(PlayerRef::EachOpponent),
                count: Value::ONE,
                filter: R::Permanent.and(R::Nonland),
            }),
        ],
    )
}

/// Every plane and phenomenon there is here, for a table's planar decks.
pub fn planes() -> Vec<CardDefinition> {
    vec![
        academy_at_tolaria_west(),
        krosa(),
        lethe_lake(),
        panopticon(),
        sanctum_of_serra(),
        the_eon_fog(),
        the_fourth_sphere(),
        the_hippodrome(),
        goldmeadow(),
        shiv(),
        fields_of_summer(),
        naar_isle(),
        undercity_reaches(),
        gavony(),
        the_great_forest(),
        hedron_fields_of_agadeem(),
        llanowar(),
        megaflora_jungle(),
        onakke_catacomb(),
        ravens_run(),
        riptide_island(),
        sokenzan(),
        stronghold_furnace(),
        takenuma(),
        tazeem(),
        truga_jungle(),
        unit_headquarters(),
        the_zephyr_maze(),
        antarctic_research_base(),
        bloodhill_bastion(),
        inys_haen(),
        littjara(),
        minamo(),
        murasa(),
        nephalia(),
        orochi_colony(),
        spectrox_mines(),
        tember_city(),
        planewide_disaster(),
        mutual_epiphany(),
        super::planes_opca::agyrem(),
        super::planes_opca::akoum(),
        super::planes_opca::aretopolis(),
        super::planes_opca::astral_arena(),
        super::planes_opca::bant(),
        super::planes_opca::celestine_reef(),
        super::planes_opca::cliffside_market(),
        super::planes_opca::edge_of_malacol(),
        super::planes_opca::eloren_wilds(),
        super::planes_opca::feeding_grounds(),
        super::planes_opca::furnace_layer(),
        super::planes_opca::glen_elendra(),
        super::planes_opca::grand_ossuary(),
        super::planes_opca::grixis(),
        super::planes_opca::horizon_boughs(),
        super::planes_opca::immersturm(),
        super::planes_opca::interplanar_tunnel(),
        super::planes_opca::izzet_steam_maze(),
        super::planes_opca::kessig(),
        super::planes_opca::kilnspire_district(),
        super::planes_opca::lair_of_the_ashen_idol(),
        super::planes_opca::mirrored_depths(),
        super::planes_opca::morphic_tide(),
        super::planes_opca::mount_keralia(),
        super::planes_opca::naya(),
        super::planes_opca::norns_dominion(),
        super::planes_opca::orzhova(),
        super::planes_opca::otaria(),
        super::planes_opca::pools_of_becoming(),
        super::planes_opca::prahv(),
        super::planes_opca::quicksilver_sea(),
        super::planes_opca::sea_of_sand(),
        super::planes_opca::skybreen(),
        super::planes_opca::stairs_to_infinity(),
        super::planes_opca::talon_gates(),
        super::planes_opca::the_dark_barony(),
        super::planes_opca::the_maelstrom(),
        super::planes_opca::time_distortion(),
        super::planes_opca::trail_of_the_mage_rings(),
        super::planes_opca::velis_vel(),
        super::planes_opca::windriddle_palaces(),
        super::planes_moc::chaotic_aether(),
        super::planes_moc::enigma_ridges(),
        super::planes_moc::esper(),
        super::planes_moc::ghirapur(),
        super::planes_moc::glimmervoid_basin(),
        super::planes_moc::grove_of_the_dreampods(),
        super::planes_moc::isle_of_vesuva(),
        super::planes_moc::jund(),
        super::planes_moc::ketria(),
        super::planes_moc::kharasha_foothills(),
        super::planes_moc::naktamun(),
        super::planes_moc::new_argive(),
        super::planes_moc::norns_seedcore(),
        super::planes_moc::nyx(),
        super::planes_moc::paliano(),
        super::planes_moc::reality_shaping(),
        super::planes_moc::selesnya_loft_gardens(),
        super::planes_moc::spatial_merging(),
        super::planes_moc::stensia(),
        super::planes_moc::strixhaven(),
        super::planes_moc::ten_wizards_mountain(),
        super::planes_moc::the_aether_flues(),
        super::planes_moc::the_caldaia(),
        super::planes_moc::the_fertile_lands_of_saulvinia(),
        super::planes_moc::the_golden_city_of_orazca(),
        super::planes_moc::the_great_aerie(),
        super::planes_moc::the_pit(),
        super::planes_moc::the_western_cloud(),
        super::planes_moc::the_wilds(),
        super::planes_moc::towashi(),
        super::planes_moc::turri_island(),
        super::planes_moc::unyaro(),
        super::planes_moc::valors_reach(),
        super::planes_who::amys_home(),
        super::planes_who::aplan_mortarium(),
        super::planes_who::bad_wolf_bay(),
        super::planes_who::besieged_viking_village(),
        super::planes_who::bowie_base_one(),
        super::planes_who::caught_in_a_parallel_universe(),
        super::planes_who::city_of_the_daleks(),
        super::planes_who::coal_hill_school(),
        super::planes_who::dalek_intensive_care(),
        super::planes_who::fixed_point_in_time(),
        super::planes_who::gardens_of_tranquil_repose(),
        super::planes_who::hotel_of_fears(),
        super::planes_who::human_time_lord_meta_crisis(),
        super::planes_who::kerblam_warehouse(),
        super::planes_who::lake_silencio(),
        super::planes_who::mondassian_colony_ship(),
        super::planes_who::new_new_york(),
        super::planes_who::north_pole_research_base(),
        super::planes_who::ood_sphere(),
        super::planes_who::pompeii(),
        super::planes_who::prime_ministers_cabinet_room(),
        super::planes_who::singing_towers_of_darillium(),
        super::planes_who::stormcage_containment_facility(),
        super::planes_who::tardis_bay(),
        super::planes_who::temple_of_atropos(),
        super::planes_who::the_cave_of_skulls(),
        super::planes_who::the_cheetah_planet(),
        super::planes_who::the_dining_car(),
        super::planes_who::the_doctors_childhood_barn(),
        super::planes_who::the_doctors_tomb(),
        super::planes_who::the_drum_mining_facility(),
        super::planes_who::the_lux_foundation_library(),
        super::planes_who::the_matrix_of_time(),
        super::planes_who::the_moonbase(),
        super::planes_who::the_pyramid_of_mars(),
        super::planes_who::two_streams_facility(),
        super::planes_who::unleash_the_flux(),
    ]
}
