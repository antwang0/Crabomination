//! The best EDHREC-ranked Commander cards still missing (ranks 9,668-19,700),
//! first batch: transforming cards, Sieges, planeswalkers and Sagas. Tests in
//! `tests/recent_b/cmdr_dec22_g.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, BattleSubtype, CardDefinition, CardType, CounterType, CreatureType, DynamicPt,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, LevelBand, LoyaltyAbility,
    MayPlayDuration, PlaneswalkerSubtype, SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype,
    TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{
    chosen_one, choose_one_then, craft, etb, intervening_if, on_attack, on_dies, on_you_attack, target_any,
    target_filtered, werewolf_day_transform, werewolf_night_transform,
};
use crate::effect::{
    Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
    ZoneRef,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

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

fn to_hand(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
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

fn your_graveyard_count(filter: R) -> Value {
    Value::CardsInGraveyardMatching {
        who: PlayerRef::You,
        filter,
    }
}

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

fn saga(name: &'static str, mana: ManaCost, chapters: Vec<(u32, Effect)>) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Saga],
            ..Default::default()
        },
        saga_chapters: chapters,
        ..permanent(name, mana, CardType::Enchantment)
    }
}

fn walker(
    name: &'static str,
    mana: ManaCost,
    subtype: PlaneswalkerSubtype,
    loyalty: u32,
    abilities: Vec<(i32, Effect)>,
) -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![subtype],
            ..Default::default()
        },
        base_loyalty: loyalty,
        loyalty_abilities: abilities
            .into_iter()
            .map(|(loyalty_cost, effect)| LoyaltyAbility {
                loyalty_cost,
                effect,
                ..Default::default()
            })
            .collect(),
        ..permanent(name, mana, CardType::Planeswalker)
    }
}

/// A Siege with its enters trigger and transformed face (CR 310.11).
fn siege(name: &'static str, mana: ManaCost, defense: u32, enters: Effect, back: CardDefinition) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            battle_subtypes: vec![BattleSubtype::Siege],
            ..Default::default()
        },
        defense,
        triggered_abilities: vec![etb(enters)],
        back_face: Some(Box::new(back)),
        ..permanent(name, mana, CardType::Battle)
    }
}

/// The night face of a daybound card: no mana cost, `color` as its indicator.
fn back(name: &'static str, colors: Vec<Color>, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        color_indicator: colors,
        ..creature(name, ManaCost::default(), types, p, t)
    }
}

fn day_night(mut front: CardDefinition, mut night: CardDefinition) -> CardDefinition {
    front.keywords.push(Keyword::Daybound);
    night.keywords.push(Keyword::Nightbound);
    front.back_face = Some(Box::new(night));
    front
}

/// Burly Breaker // Dire-Strain Demolisher — {3}{G}{G} 6/5 ward {1} // 8/7 ward {3}.
pub fn burly_breaker() -> CardDefinition {
    let ward = |n| vec![Keyword::Ward(WardCost::Mana(cost(&[generic(n)])))];
    day_night(
        CardDefinition {
            keywords: ward(1),
            ..creature(
                "Burly Breaker",
                cost(&[generic(3), g(), g()]),
                vec![CreatureType::Human, CreatureType::Werewolf],
                6,
                5,
            )
        },
        CardDefinition {
            keywords: ward(3),
            ..back("Dire-Strain Demolisher", vec![Color::Green], vec![CreatureType::Werewolf], 8, 7)
        },
    )
}

/// Fangblade Brigand // Fangblade Eviscerator — {3}{R} 3/4 // 4/5. {1}{R}: +1/+0 and first strike;
/// the night face also has "{4}{R}: Creatures you control get +2/+0."
pub fn fangblade_brigand() -> CardDefinition {
    let slash = || {
        act(
            cost(&[generic(1), r()]),
            Effect::Seq(vec![
                pump(Selector::This, 1, 0),
                grant_eot(Selector::This, Keyword::FirstStrike),
            ]),
        )
    };
    day_night(
        CardDefinition {
            activated_abilities: vec![slash()],
            ..creature(
                "Fangblade Brigand",
                cost(&[generic(3), r()]),
                vec![CreatureType::Human, CreatureType::Werewolf],
                3,
                4,
            )
        },
        CardDefinition {
            activated_abilities: vec![
                slash(),
                act(cost(&[generic(4), r()]), pump(each(yours(R::Creature)), 2, 0)),
            ],
            ..back("Fangblade Eviscerator", vec![Color::Red], vec![CreatureType::Werewolf], 4, 5)
        },
    )
}

/// Graveyard Trespasser // Graveyard Glutton — {2}{B} 3/3 // 4/4. Ward—Discard a card. Enters or
/// attacks: exile up to one (two) target graveyard cards, draining each opponent 1 per creature card.
pub fn graveyard_trespasser() -> CardDefinition {
    let feast = |n| {
        let body = || {
            Effect::Seq(vec![
                up_to(n, R::Any.from_any_graveyard(), Effect::Exile { what: Selector::Target(0) }),
                Effect::ForEach {
                    selector: Selector::ExiledThisResolution { filter: R::Creature },
                    body: Box::new(Effect::Seq(vec![
                        Effect::LoseLife {
                            who: Selector::Player(PlayerRef::EachOpponent),
                            amount: Value::ONE,
                        },
                        gain(1),
                    ])),
                },
            ])
        };
        vec![etb(body()), on_attack(body())]
    };
    let ward = || vec![Keyword::Ward(WardCost::Discard(1))];
    day_night(
        CardDefinition {
            keywords: ward(),
            triggered_abilities: feast(1),
            ..creature(
                "Graveyard Trespasser",
                cost(&[generic(2), b()]),
                vec![CreatureType::Human, CreatureType::Werewolf],
                3,
                3,
            )
        },
        CardDefinition {
            keywords: ward(),
            triggered_abilities: feast(2),
            ..back("Graveyard Glutton", vec![Color::Black], vec![CreatureType::Werewolf], 4, 4)
        },
    )
}

/// Wolfbitten Captive // Krallenhorde Killer — {G} 1/1 // 2/2. Once a turn, {1}{G}: +2/+2 //
/// {3}{G}: +4/+4.
pub fn wolfbitten_captive() -> CardDefinition {
    let grow = |mana, n| ActivatedAbility {
        once_per_turn: true,
        ..act(mana, pump(Selector::This, n, n))
    };
    let killer = CardDefinition {
        activated_abilities: vec![grow(cost(&[generic(3), g()]), 4)],
        triggered_abilities: vec![werewolf_night_transform()],
        ..back("Krallenhorde Killer", vec![Color::Green], vec![CreatureType::Werewolf], 2, 2)
    };
    CardDefinition {
        activated_abilities: vec![grow(cost(&[generic(1), g()]), 2)],
        triggered_abilities: vec![werewolf_day_transform()],
        back_face: Some(Box::new(killer)),
        ..creature(
            "Wolfbitten Captive",
            cost(&[g()]),
            vec![CreatureType::Human, CreatureType::Werewolf],
            1,
            1,
        )
    }
}

/// Deathbonnet Sprout // Deathbonnet Hulk — {G} 1/1. Your upkeep: mill a card, then transform with
/// three creature cards in your graveyard. Back: 3/3 that eats a graveyard card each upkeep.
pub fn deathbonnet_sprout() -> CardDefinition {
    let hulk = CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::Seq(vec![
                Effect::MoveChosen {
                    from: Selector::EachMatching {
                        zone: ZoneRef::Graveyard(PlayerRef::EachPlayer),
                        filter: R::Any,
                    },
                    filter: None,
                    count: Value::ONE,
                    up_to: true,
                    to: ZoneDest::Exile,
                },
                when(
                    Predicate::SelectorExists(Selector::ExiledThisResolution { filter: R::Creature }),
                    counters(Selector::This, 1),
                ),
            ]),
        )],
        ..back(
            "Deathbonnet Hulk",
            vec![Color::Green],
            vec![CreatureType::Fungus, CreatureType::Horror],
            3,
            3,
        )
    };
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::Seq(vec![
                Effect::Mill {
                    who: Selector::You,
                    amount: Value::ONE,
                },
                when(
                    Predicate::ValueAtLeast(your_graveyard_count(R::Creature), Value::Const(3)),
                    Effect::Transform { what: Selector::This },
                ),
            ]),
        )],
        back_face: Some(Box::new(hulk)),
        ..creature("Deathbonnet Sprout", cost(&[g()]), vec![CreatureType::Fungus], 1, 1)
    }
}

/// Vengeful Strangler // Strangling Grasp — {1}{B} 2/1, can't block. Dies: returns as an Aura on an
/// opponent's creature or planeswalker whose controller sacrifices a nonland permanent each upkeep.
pub fn vengeful_strangler() -> CardDefinition {
    let host = || R::Creature.or(R::Planeswalker).and(R::ControlledByOpponent);
    let victim = || PlayerRef::ControllerOf(Arc::new(Selector::attached_to(Selector::This)));
    let grasp = CardDefinition {
        color_indicator: vec![Color::Black],
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::EachPlayerDoes {
                who: victim(),
                body: Box::new(Effect::Seq(vec![
                    Effect::Sacrifice {
                        who: Selector::You,
                        count: Value::ONE,
                        filter: R::Nonland,
                    },
                    Effect::LoseLife {
                        who: Selector::You,
                        amount: Value::ONE,
                    },
                ])),
            },
        )],
        ..card(
            "Strangling Grasp",
            ManaCost::default(),
            CardType::Enchantment,
            Effect::Attach {
                what: Selector::This,
                to: target_filtered(host()),
            },
        )
    };
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        triggered_abilities: vec![on_dies(Effect::ReturnSelfTransformedAttachedTo {
            host: target_filtered(host()),
        })],
        back_face: Some(Box::new(grasp)),
        ..creature(
            "Vengeful Strangler",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            1,
        )
    }
}

/// Saheeli's Lattice // Mastercraft Raptor — {1}{R}. ETB: may discard to draw two. Craft with one or
/// more Dinosaurs {4}{R}; the Raptor's power is the crafted cards' total power.
pub fn saheelis_lattice() -> CardDefinition {
    let raptor = CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        dynamic_pt: Some(DynamicPt::ExiledWithSourceTotalPowerFixedToughness { base_t: 4 }),
        ..back("Mastercraft Raptor", vec![Color::Red], vec![CreatureType::Dinosaur], 0, 4)
    };
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDiscard {
            description: "Discard a card to draw two?".into(),
            count: Value::ONE,
            then: Box::new(draw(2)),
            else_: None,
        })],
        activated_abilities: vec![craft(
            cost(&[generic(4), r()]),
            R::HasCreatureType(CreatureType::Dinosaur),
            0,
        )],
        back_face: Some(Box::new(raptor)),
        ..permanent("Saheeli's Lattice", cost(&[generic(1), r()]), CardType::Artifact)
    }
}

/// Path of Mettle // Metzali, Tower of Triumph — {R}{W}. ETB: 1 damage to each creature without first
/// strike, double strike, vigilance or haste; attacking with two that have one transforms it.
pub fn path_of_mettle() -> CardDefinition {
    let martial = || {
        R::HasKeyword(Keyword::FirstStrike)
            .or(R::HasKeyword(Keyword::DoubleStrike))
            .or(R::HasKeyword(Keyword::Vigilance))
            .or(R::HasKeyword(Keyword::Haste))
    };
    let metzali = CardDefinition {
        supertypes: vec![Supertype::Legendary],
        activated_abilities: vec![
            crate::sets::tap_add_any_color(),
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[generic(1), r()]),
                    Effect::DealDamage {
                        to: Selector::Player(PlayerRef::EachOpponent),
                        amount: Value::Const(2),
                    },
                )
            },
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[generic(2), w()]),
                    Effect::Destroy {
                        what: Selector::RandomAmong(R::Creature.and(R::AttackedThisTurn)),
                    },
                )
            },
        ],
        ..permanent("Metzali, Tower of Triumph", ManaCost::default(), CardType::Land)
    };
    let mut charge = on_you_attack(Effect::Transform { what: Selector::This });
    charge.event = charge.event.with_filter(Predicate::SelectorCountAtLeast {
        sel: each(yours(R::Creature.and(R::IsAttacking).and(martial()))),
        n: Value::Const(2),
    });
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![
            etb(Effect::DealDamage {
                to: each(R::Creature.and(martial().negate())),
                amount: Value::ONE,
            }),
            charge,
        ],
        back_face: Some(Box::new(metzali)),
        ..permanent("Path of Mettle", cost(&[r(), w()]), CardType::Enchantment)
    }
}

/// Invasion of Eldraine // Prickle Faeries — {3}{B} Siege, defense 4. ETB: target opponent discards
/// two. Back: 2/2 flier punishing hands of two or fewer.
pub fn invasion_of_eldraine() -> CardDefinition {
    siege(
        "Invasion of Eldraine",
        cost(&[generic(3), b()]),
        4,
        Effect::Discard {
            who: target_filtered(R::OpponentPlayer),
            amount: Value::Const(2),
            random: false,
        },
        CardDefinition {
            keywords: vec![Keyword::Flying],
            triggered_abilities: vec![intervening_if(TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::OpponentControl)
                    .with_filter(Predicate::ValueAtMost(
                        Value::HandSizeOf(PlayerRef::ActivePlayer),
                        Value::Const(2),
                    )),
                effect: Effect::DealDamage {
                    to: Selector::Player(PlayerRef::ActivePlayer),
                    amount: Value::Const(2),
                },
            })],
            ..back("Prickle Faeries", vec![Color::Black], vec![CreatureType::Faerie], 2, 2)
        },
    )
}

/// Invasion of Moag // Bloomwielder Dryads — {2}{G}{W} Siege, defense 5. ETB: a +1/+1 counter on each
/// creature you control. Back: 3/3 ward {2} that adds a counter each end step.
pub fn invasion_of_moag() -> CardDefinition {
    siege(
        "Invasion of Moag",
        cost(&[generic(2), g(), w()]),
        5,
        counters(each(yours(R::Creature)), 1),
        CardDefinition {
            keywords: vec![Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))],
            triggered_abilities: vec![step(
                TurnStep::End,
                EventScope::YourControl,
                counters(target_filtered(yours(R::Creature)), 1),
            )],
            ..back(
                "Bloomwielder Dryads",
                vec![Color::Green, Color::White],
                vec![CreatureType::Dryad],
                3,
                3,
            )
        },
    )
}

/// Invasion of Ulgrotha // Grandmother Ravi Sengir — {4}{B} Siege, defense 5. ETB: 3 damage to any
/// other target and you gain 3. Back: 3/3 flier growing as opponents' creatures die.
pub fn invasion_of_ulgrotha() -> CardDefinition {
    siege(
        "Invasion of Ulgrotha",
        cost(&[generic(4), b()]),
        5,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::any_target().and(R::OtherThanSource)),
                amount: Value::Const(3),
            },
            gain(3),
        ]),
        CardDefinition {
            supertypes: vec![Supertype::Legendary],
            keywords: vec![Keyword::Flying],
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::CreatureDied, EventScope::OpponentControl),
                effect: Effect::Seq(vec![counters(Selector::This, 1), gain(1)]),
            }],
            ..back(
                "Grandmother Ravi Sengir",
                vec![Color::Black],
                vec![CreatureType::Human, CreatureType::Wizard],
                3,
                3,
            )
        },
    )
}

/// Invasion of Azgol // Ashen Reaper — {B}{R} Siege, defense 4. ETB: target player sacrifices a
/// creature or planeswalker and loses 1. Back: 2/1 menace that grows when a permanent died.
pub fn invasion_of_azgol() -> CardDefinition {
    siege(
        "Invasion of Azgol",
        cost(&[b(), r()]),
        4,
        Effect::Seq(vec![
            Effect::Sacrifice {
                who: target_filtered(R::Player),
                count: Value::ONE,
                filter: R::Creature.or(R::Planeswalker),
            },
            Effect::LoseLife {
                who: Selector::Target(0),
                amount: Value::ONE,
            },
        ]),
        CardDefinition {
            keywords: vec![Keyword::Menace],
            triggered_abilities: vec![step(
                TurnStep::End,
                EventScope::YourControl,
                when(
                    Predicate::ValueAtLeast(
                        Value::PermanentsPutIntoGraveyardThisTurn,
                        Value::ONE,
                    ),
                    counters(Selector::This, 1),
                ),
            )],
            ..back(
                "Ashen Reaper",
                vec![Color::Black, Color::Red],
                vec![CreatureType::Zombie, CreatureType::Elemental],
                2,
                1,
            )
        },
    )
}

/// Invasion of Lorwyn // Winnowing Forces — {4}{B}{G} Siege, defense 5. ETB: destroy an opponent's
/// non-Elf creature with power at most your land count. Back: a land-count-sized Elf.
pub fn invasion_of_lorwyn() -> CardDefinition {
    siege(
        "Invasion of Lorwyn",
        cost(&[generic(4), b(), g()]),
        5,
        Effect::Destroy {
            what: target_filtered(
                R::Creature
                    .and(R::HasCreatureType(CreatureType::Elf).negate())
                    .and(R::ControlledByOpponent)
                    .and(R::PowerAtMostYourCount(Arc::new(R::Land))),
            ),
        },
        CardDefinition {
            dynamic_pt: Some(DynamicPt::LandsControlled { base: 0 }),
            ..back(
                "Winnowing Forces",
                vec![Color::Black, Color::Green],
                vec![CreatureType::Elf, CreatureType::Warrior],
                0,
                0,
            )
        },
    )
}

/// The Last Ronin — {4}{B}{G} Saga. I: destroy all creatures. II: mill four; when you do, regrow a
/// creature. III: this turn a lone attacker gets three counters, trample, lifelink, indestructible.
pub fn the_last_ronin() -> CardDefinition {
    let mut alone = on_attack(Effect::Seq(vec![
        counters(Selector::This, 3),
        grant_eot(Selector::This, Keyword::Trample),
        grant_eot(Selector::This, Keyword::Lifelink),
        grant_eot(Selector::This, Keyword::Indestructible),
    ]));
    alone.event = alone.event.with_filter(Predicate::AttackingAlone);
    saga(
        "The Last Ronin",
        cost(&[generic(4), b(), g()]),
        vec![
            (1, Effect::Destroy { what: each(R::Creature) }),
            (
                2,
                Effect::Seq(vec![
                    Effect::Mill {
                        who: Selector::You,
                        amount: Value::Const(4),
                    },
                    Effect::ReflexiveTrigger {
                        body: Box::new(to_hand(target_filtered(R::Creature.and(R::InYourGraveyard)))),
                    },
                ]),
            ),
            (
                3,
                Effect::GrantTriggeredAbilityThisTurnToMatching {
                    filter: yours(R::Creature),
                    trigger: Box::new(alone),
                },
            ),
        ],
    )
}

/// Kardur's Vicious Return — {2}{B}{R} Saga. I: may sacrifice a creature to deal 3. II: each player
/// discards. III: reanimate your creature with a +1/+1 counter and haste until your next turn.
pub fn kardurs_vicious_return() -> CardDefinition {
    saga(
        "Kardur's Vicious Return",
        cost(&[generic(2), b(), r()]),
        vec![
            (
                1,
                when(
                    Predicate::SelectorExists(each(yours(R::Creature))),
                    Effect::MayDo {
                        description: "Sacrifice a creature to deal 3 damage to any target?".into(),
                        body: Box::new(Effect::Seq(vec![
                            Effect::Sacrifice {
                                who: Selector::You,
                                count: Value::ONE,
                                filter: R::Creature,
                            },
                            Effect::ReflexiveTrigger {
                                body: Box::new(Effect::DealDamage {
                                    to: target_any(),
                                    amount: Value::Const(3),
                                }),
                            },
                        ])),
                    },
                ),
            ),
            (
                2,
                Effect::Discard {
                    who: Selector::Player(PlayerRef::EachPlayer),
                    amount: Value::ONE,
                    random: false,
                },
            ),
            (
                3,
                Effect::Seq(vec![
                    onto_battlefield(target_filtered(R::Creature.and(R::InYourGraveyard))),
                    counters(Selector::Target(0), 1),
                    Effect::GrantKeyword {
                        what: Selector::Target(0),
                        keyword: Keyword::Haste,
                        duration: Duration::UntilNextTurn,
                    },
                ]),
            ),
        ],
    )
}

/// Nissa, Genesis Mage — {5}{G}{G}, loyalty 5. +2: untap up to two creatures and two lands. −3:
/// +5/+5. −10: put any number of creatures and lands from your top ten onto the battlefield.
pub fn nissa_genesis_mage() -> CardDefinition {
    let untap = |filter| {
        up_to(
            2,
            filter,
            Effect::Untap {
                what: Selector::Target(0),
                up_to: None,
            },
        )
    };
    walker(
        "Nissa, Genesis Mage",
        cost(&[generic(5), g(), g()]),
        PlaneswalkerSubtype::Nissa,
        5,
        vec![
            (2, Effect::SlotGroups(vec![untap(R::Creature), untap(R::Land)])),
            (-3, pump(target_filtered(R::Creature), 5, 5)),
            (
                -10,
                Effect::LookTopPutMatchingOntoBattlefield {
                    count: Value::Const(10),
                    filter: R::Creature.or(R::Land),
                    then: None,
                    max: None,
                    tapped: false,
                    exile_rest: false,
                    rest_to_graveyard: false,
                    mandatory: false,
                },
            ),
        ],
    )
}

/// Liliana, the Necromancer — {3}{B}{B}, loyalty 4. +1: target player loses 2. −1: regrow a creature.
/// −7: destroy up to two creatures, then take up to two creature cards from graveyards.
pub fn liliana_the_necromancer() -> CardDefinition {
    walker(
        "Liliana, the Necromancer",
        cost(&[generic(3), b(), b()]),
        PlaneswalkerSubtype::Liliana,
        4,
        vec![
            (
                1,
                Effect::LoseLife {
                    who: target_filtered(R::Player),
                    amount: Value::Const(2),
                },
            ),
            (-1, to_hand(target_filtered(R::Creature.and(R::InYourGraveyard)))),
            (
                -7,
                Effect::Seq(vec![
                    up_to(2, R::Creature, Effect::Destroy { what: Selector::Target(0) }),
                    Effect::MoveChosen {
                        from: Selector::EachMatching {
                            zone: ZoneRef::Graveyard(PlayerRef::EachPlayer),
                            filter: R::Creature,
                        },
                        filter: None,
                        count: Value::Const(2),
                        up_to: true,
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::You,
                            tapped: false,
                        },
                    },
                ]),
            ),
        ],
    )
}

/// Oko, the Trickster — {4}{G}{U}, loyalty 4. +1: two counters on up to one creature you control. 0:
/// Oko copies your creature this turn, damage to him prevented. −7: your creatures are 10/10 tramplers.
pub fn oko_the_trickster() -> CardDefinition {
    walker(
        "Oko, the Trickster",
        cost(&[generic(4), g(), u()]),
        PlaneswalkerSubtype::Oko,
        4,
        vec![
            (1, up_to(1, yours(R::Creature), counters(Selector::Target(0), 2))),
            (
                0,
                Effect::Seq(vec![
                    Effect::BecomeCopyOfFor {
                        what: Selector::This,
                        source: target_filtered(yours(R::Creature)),
                        duration: Duration::EndOfTurn,
                        non_legendary: false,
                    },
                    Effect::PreventAllDamageThisTurn {
                        target: Selector::This,
                        redirect_to: None,
                    },
                ]),
            ),
            (
                -7,
                Effect::Seq(vec![
                    Effect::SetBasePT {
                        what: each(yours(R::Creature)),
                        power: Value::Const(10),
                        toughness: Value::Const(10),
                        duration: Duration::EndOfTurn,
                    },
                    grant_eot(each(yours(R::Creature)), Keyword::Trample),
                ]),
            ),
        ],
    )
}

/// Samut, the Tested — {2}{R}{G}, loyalty 4. +1: up to one creature gains double strike. −2: 2 damage
/// among one or two targets. −7: search for up to two creature and/or planeswalker cards.
pub fn samut_the_tested() -> CardDefinition {
    walker(
        "Samut, the Tested",
        cost(&[generic(2), r(), g()]),
        PlaneswalkerSubtype::Samut,
        4,
        vec![
            (
                1,
                up_to(1, R::Creature, grant_eot(Selector::Target(0), Keyword::DoubleStrike)),
            ),
            (
                -2,
                Effect::DealDamageDivided {
                    total: Value::Const(2),
                    filter: R::any_target(),
                    max_targets: 2,
                    retaliate_to_source: false,
                },
            ),
            (
                -7,
                Effect::SearchUpToN {
                    who: PlayerRef::You,
                    filter: R::Creature.or(R::Planeswalker),
                    to: ZoneDest::Battlefield {
                        controller: PlayerRef::You,
                        tapped: false,
                    },
                    count: Value::Const(2),
                },
            ),
        ],
    )
}

/// Sarkhan the Mad — {3}{B}{R}, loyalty 7. 0: take the top card, Sarkhan takes its mana value in
/// damage. −2: turn a creature into its controller's 5/5 Dragon. −4: your Dragons burn a player.
pub fn sarkhan_the_mad() -> CardDefinition {
    let dragon = TokenDefinition {
        keywords: vec![Keyword::Flying],
        ..token("Dragon", 5, 5, vec![Color::Red], vec![CreatureType::Dragon])
    };
    walker(
        "Sarkhan the Mad",
        cost(&[generic(3), b(), r()]),
        PlaneswalkerSubtype::Sarkhan,
        7,
        vec![
            (
                0,
                Effect::Seq(vec![
                    Effect::RevealTopOfLibrary { who: PlayerRef::You },
                    Effect::Move {
                        what: Selector::TopOfLibrary {
                            who: PlayerRef::You,
                            count: Value::ONE,
                        },
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                    Effect::DealDamage {
                        to: Selector::This,
                        amount: Value::ManaValueOf(Arc::new(Selector::LastMoved)),
                    },
                ]),
            ),
            (
                -2,
                Effect::Seq(vec![
                    Effect::SacrificeSelected {
                        what: target_filtered(R::Creature),
                    },
                    Effect::CreateToken {
                        who: PlayerRef::ControllerOf(Arc::new(Selector::Target(0))),
                        count: Value::ONE,
                        definition: Arc::new(dragon),
                    },
                ]),
            ),
            (
                -4,
                Effect::EachDealsDamageEqualToPower {
                    dealers: each(yours(R::Creature.and(R::HasCreatureType(CreatureType::Dragon)))),
                    target: target_filtered(R::Player.or(R::Planeswalker)),
                },
            ),
        ],
    )
}

/// Enclave Cryptologist — {U} 0/1. Level up {1}{U}. Levels 1-2: "{T}: Loot." Level 3+: "{T}: Draw."
pub fn enclave_cryptologist() -> CardDefinition {
    let levels = || Value::CountersOn {
        what: Arc::new(Selector::This),
        kind: CounterType::Level,
    };
    let tap = |condition, effect| ActivatedAbility {
        tap_cost: true,
        condition: Some(condition),
        ..act(ManaCost::default(), effect)
    };
    CardDefinition {
        level_bands: vec![
            LevelBand { min: 1, max: Some(2), power: 0, toughness: 1, keywords: vec![] },
            LevelBand { min: 3, max: None, power: 0, toughness: 1, keywords: vec![] },
        ],
        activated_abilities: vec![
            level_up(cost(&[generic(1), u()])),
            tap(
                Predicate::All(vec![
                    Predicate::ValueAtLeast(levels(), Value::ONE),
                    Predicate::ValueAtMost(levels(), Value::Const(2)),
                ]),
                Effect::Seq(vec![
                    draw(1),
                    Effect::Discard {
                        who: Selector::You,
                        amount: Value::ONE,
                        random: false,
                    },
                ]),
            ),
            tap(Predicate::ValueAtLeast(levels(), Value::Const(3)), draw(1)),
        ],
        ..creature(
            "Enclave Cryptologist",
            cost(&[u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            0,
            1,
        )
    }
}

fn level_up(mana: ManaCost) -> ActivatedAbility {
    ActivatedAbility {
        sorcery_speed: true,
        ..act(
            mana,
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Level,
                amount: Value::ONE,
            },
        )
    }
}

/// Transcendent Master — {1}{W}{W} 3/3. Level up {1}. Level 6-11: 6/6 lifelink. Level 12+: 9/9
/// lifelink, indestructible.
pub fn transcendent_master() -> CardDefinition {
    CardDefinition {
        level_bands: vec![
            LevelBand { min: 6, max: Some(11), power: 6, toughness: 6, keywords: vec![Keyword::Lifelink] },
            LevelBand {
                min: 12,
                max: None,
                power: 9,
                toughness: 9,
                keywords: vec![Keyword::Lifelink, Keyword::Indestructible],
            },
        ],
        activated_abilities: vec![level_up(cost(&[generic(1)]))],
        ..creature(
            "Transcendent Master",
            cost(&[generic(1), w(), w()]),
            vec![CreatureType::Human, CreatureType::Cleric, CreatureType::Avatar],
            3,
            3,
        )
    }
}

/// Yggdrasil, Rebirth Engine — {3}. ETB: exile your graveyard's creature cards. {T}: exile your top
/// three. {4}, {T}: put a creature card exiled with it onto the battlefield, with haste.
pub fn yggdrasil_rebirth_engine() -> CardDefinition {
    let link = |what| Effect::ExileWithSource { what };
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![etb(link(Selector::CardsInZone {
            who: PlayerRef::You,
            zone: crate::card::Zone::Graveyard,
            filter: R::Creature,
        }))],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    ManaCost::default(),
                    Effect::ExileTopOfLibrary {
                        who: Selector::You,
                        amount: Value::Const(3),
                        link_to_source: true,
                        face_down: false,
                    },
                )
            },
            ActivatedAbility {
                tap_cost: true,
                sorcery_speed: true,
                ..act(
                    cost(&[generic(4)]),
                    Effect::Seq(vec![
                        Effect::MoveChosen {
                            from: Selector::CardExiledWithSource,
                            filter: Some(R::Creature),
                            count: Value::ONE,
                            up_to: false,
                            to: ZoneDest::Battlefield {
                                controller: PlayerRef::You,
                                tapped: false,
                            },
                        },
                        grant_eot(Selector::LastMoved, Keyword::Haste),
                    ]),
                )
            },
        ],
        ..permanent("Yggdrasil, Rebirth Engine", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Endless Horizons — {3}{W}. ETB: search for any number of Plains and exile them. Your upkeep: you
/// may put one of them into your hand.
pub fn endless_horizons() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::SearchExileLinked {
                who: PlayerRef::You,
                filter: R::HasLandType(LandType::Plains),
                count: Value::Const(100),
            }),
            step(
                TurnStep::Upkeep,
                EventScope::YourControl,
                Effect::MoveChosen {
                    from: Selector::CardExiledWithSource,
                    filter: Some(R::OwnedByYou),
                    count: Value::ONE,
                    up_to: true,
                    to: ZoneDest::Hand(PlayerRef::You),
                },
            ),
        ],
        ..permanent("Endless Horizons", cost(&[generic(3), w()]), CardType::Enchantment)
    }
}

/// Chimeric Mass — {X}. Enters with X charge counters. {1}: becomes a Construct artifact creature
/// whose power and toughness are each its charge counters, until end of turn.
pub fn chimeric_mass() -> CardDefinition {
    let charge = || Value::CountersOn {
        what: Arc::new(Selector::This),
        kind: CounterType::Charge,
    };
    CardDefinition {
        enters_with_counters: Some((CounterType::Charge, Value::XFromCost)),
        activated_abilities: vec![act(
            cost(&[generic(1)]),
            Effect::Seq(vec![
                Effect::BecomeCreature {
                    what: Selector::This,
                    power: charge(),
                    toughness: charge(),
                    creature_types: vec![CreatureType::Construct],
                    keywords: vec![],
                    duration: Duration::EndOfTurn,
                },
                Effect::SetBasePtLive {
                    what: Selector::This,
                    power: charge(),
                    toughness: charge(),
                    duration: Duration::EndOfTurn,
                },
            ]),
        )],
        ..permanent("Chimeric Mass", cost(&[crate::mana::x()]), CardType::Artifact)
    }
}

/// Sigil of Distinction — {X} Equipment. Enters with X charge counters; the bearer gets +1/+1 for each.
/// Equip—Remove a charge counter.
pub fn sigil_of_distinction() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![crate::card::ArtifactSubtype::Equipment],
            ..Default::default()
        },
        enters_with_counters: Some((CounterType::Charge, Value::XFromCost)),
        equipped_bonus: Some(EquipBonus {
            scale: Some(crate::card::EquipScale {
                per_power: 1,
                per_toughness: 1,
                count_self_counters: Some(CounterType::Charge),
                ..Default::default()
            }),
            ..Default::default()
        }),
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            remove_counter_cost: Some((CounterType::Charge, 1)),
            ..act(
                ManaCost::default(),
                Effect::Attach {
                    what: Selector::This,
                    to: target_filtered(yours(R::Creature)),
                },
            )
        }],
        ..permanent("Sigil of Distinction", cost(&[crate::mana::x()]), CardType::Artifact)
    }
}

/// Two-Headed Giant — {2}{R}{R} 4/4. Attacks: flip two coins; two heads give double strike, two tails
/// give menace.
pub fn two_headed_giant() -> CardDefinition {
    let flip = |on_heads, on_tails| Effect::FlipCoin {
        count: Value::ONE,
        on_heads: Box::new(on_heads),
        on_tails: Box::new(on_tails),
    };
    CardDefinition {
        triggered_abilities: vec![on_attack(crate::effect::shortcut::uncalled(flip(
            flip(grant_eot(Selector::This, Keyword::DoubleStrike), Effect::Noop),
            flip(Effect::Noop, grant_eot(Selector::This, Keyword::Menace)),
        )))],
        ..creature(
            "Two-Headed Giant",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Giant, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Prince of Thralls — {4}{U}{B}{B}{R} 7/7. An opponent's permanent hits the graveyard: it enters under
/// your control unless that opponent pays 3 life.
pub fn prince_of_thralls() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentDied, EventScope::OpponentControl),
            effect: Effect::UnlessPlayerPays {
                who: PlayerRef::ControllerOf(Arc::new(Selector::TriggerSource)),
                cost: WardCost::Life(3),
                then: Box::new(onto_battlefield(Selector::TriggerSource)),
                if_paid: None,
            },
        }],
        ..creature(
            "Prince of Thralls",
            cost(&[generic(4), u(), b(), b(), r()]),
            vec![CreatureType::Demon],
            7,
            7,
        )
    }
}

/// Urborg Lhurgoyf — {1}{G} */1+*. Kicker {U} and/or {B}; mills three per kick as it enters. Sized by
/// your graveyard's creature cards.
pub fn urborg_lhurgoyf() -> CardDefinition {
    let kicked = |n| Value::OneIf(Box::new(Predicate::SpellWasKickedWith(n)));
    CardDefinition {
        kicker_options: vec![cost(&[u()]), cost(&[b()])],
        as_enters_effect: Some(Effect::Mill {
            who: Selector::You,
            amount: Value::Times(
                Arc::new(Value::Const(3)),
                Arc::new(Value::Sum(vec![kicked(0), kicked(1)])),
            ),
        }),
        static_abilities: vec![StaticAbility {
            description: "Urborg Lhurgoyf's power is equal to the number of creature cards in your graveyard and \
                          its toughness is equal to that number plus 1.",
            effect: StaticEffect::SelfBasePtFromValue {
                power: your_graveyard_count(R::Creature),
                toughness: Value::Sum(vec![your_graveyard_count(R::Creature), Value::ONE]),
            },
        }],
        ..creature("Urborg Lhurgoyf", cost(&[generic(1), g()]), vec![CreatureType::Lhurgoyf], 0, 1)
    }
}

/// Rebuild the City — {3}{B}{R}{G}. Three copies of target land that are also 3/3 creatures with
/// vigilance and menace.
pub fn rebuild_the_city() -> CardDefinition {
    card(
        "Rebuild the City",
        cost(&[generic(3), b(), r(), g()]),
        CardType::Sorcery,
        Effect::CreateTokenCopyOf {
            who: PlayerRef::You,
            count: Value::Const(3),
            source: target_filtered(R::Land),
            extra_creature_types: vec![],
            extra_card_types: vec![CardType::Creature],
            override_pt: Some((3, 3)),
            override_colors: None,
            enters_tapped: false,
            non_legendary: false,
            legendary: false,
            extra_keywords: vec![Keyword::Vigilance, Keyword::Menace],
            no_mana_cost: false,
            enters_with_counters: None,
            remove_keywords: vec![],
        },
    )
}

/// Rampaging Growth — {3}{G} instant. Fetch a basic land onto the battlefield; until end of turn it's
/// a 4/3 Insect creature with reach and haste.
pub fn rampaging_growth() -> CardDefinition {
    card(
        "Rampaging Growth",
        cost(&[generic(3), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Search {
                who: PlayerRef::You,
                filter: R::IsBasicLand,
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: false,
                },
            },
            Effect::BecomeCreature {
                what: Selector::LastMoved,
                power: Value::Const(4),
                toughness: Value::Const(3),
                creature_types: vec![CreatureType::Insect],
                keywords: vec![Keyword::Reach, Keyword::Haste],
                duration: Duration::EndOfTurn,
            },
        ]),
    )
}

/// Uncle's Musings — {2}{G}{G}. Converge — return up to X permanent cards from your graveyard to your
/// hand, X the colors of mana spent. Exile it.
pub fn uncles_musings() -> CardDefinition {
    CardDefinition {
        exile_on_resolve: true,
        ..card(
            "Uncle's Musings",
            cost(&[generic(2), g(), g()]),
            CardType::Sorcery,
            Effect::MoveChosen {
                from: Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: crate::card::Zone::Graveyard,
                    filter: R::PermanentCard,
                },
                filter: None,
                count: Value::ConvergedValue,
                up_to: true,
                to: ZoneDest::Hand(PlayerRef::You),
            },
        )
    }
}

/// Once and Future — {3}{G} instant. Return a graveyard card to hand and up to one other to the top of
/// your library; with adamant (green), both to hand. Exile it.
pub fn once_and_future() -> CardDefinition {
    let other = || Selector::TargetFiltered {
        slot: 1,
        filter: R::InYourGraveyard.and(R::OtherThanTargetSlot(0)),
    };
    CardDefinition {
        exile_on_resolve: true,
        ..card(
            "Once and Future",
            cost(&[generic(3), g()]),
            CardType::Instant,
            Effect::OptionalTargets {
                min: 1,
                body: Box::new(Effect::Seq(vec![
                    to_hand(target_filtered(R::InYourGraveyard)),
                    Effect::If {
                        cond: Predicate::ManaSpentOfColorAtLeast {
                            color: Color::Green,
                            at_least: 3,
                        },
                        then: Box::new(to_hand(other())),
                        else_: Box::new(Effect::Move {
                            what: other(),
                            to: ZoneDest::Library {
                                who: PlayerRef::OwnerOfMoved,
                                pos: LibraryPosition::Top,
                            },
                        }),
                    },
                ])),
            },
        )
    }
}

/// Covetous Urge — {U/B}x4. Target opponent reveals their hand; exile a nonland card from their hand
/// or graveyard, castable by you with mana of any color while it stays exiled.
pub fn covetous_urge() -> CardDefinition {
    let ub = || crate::mana::hybrid(Color::Blue, Color::Black);
    card(
        "Covetous Urge",
        cost(&[ub(), ub(), ub(), ub()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::OpponentPlayer,
            then: Box::new(Effect::Seq(vec![
                Effect::ExileChosenFromHandOrGraveyard {
                    who: PlayerRef::Target(0),
                    filter: R::Nonland,
                },
                Effect::GrantMayPlay {
                    what: Selector::ExiledThisResolution { filter: R::Nonland },
                    duration: MayPlayDuration::WhileExiled,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: true,
                },
            ])),
        },
    )
}

/// Shadow of the Enemy — {3}{B}{B}{B}. Exile target player's graveyard creatures; you may cast them
/// with mana of any type while they stay exiled.
pub fn shadow_of_the_enemy() -> CardDefinition {
    card(
        "Shadow of the Enemy",
        cost(&[generic(3), b(), b(), b()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::Seq(vec![
                Effect::Exile {
                    what: Selector::CardsInZone {
                        who: PlayerRef::Target(0),
                        zone: crate::card::Zone::Graveyard,
                        filter: R::Creature,
                    },
                },
                Effect::GrantMayPlay {
                    what: Selector::ExiledThisResolution { filter: R::Creature },
                    duration: MayPlayDuration::WhileExiled,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: true,
                },
            ])),
        },
    )
}

/// Slimefoot's Survey — {4}{G}. Domain — fetch up to two lands with basic land types tapped, then dig
/// your domain deep, keeping up to one card on top.
pub fn slimefoots_survey() -> CardDefinition {
    let basic_typed = [LandType::Plains, LandType::Island, LandType::Swamp, LandType::Mountain, LandType::Forest]
        .into_iter()
        .map(R::HasLandType)
        .reduce(R::or)
        .unwrap();
    card(
        "Slimefoot's Survey",
        cost(&[generic(4), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::Land.and(basic_typed),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: true,
                },
                count: Value::Const(2),
            },
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::DomainCount(PlayerRef::You),
                optional: true,
                keep_on_top: true,
                rest_bottom_random: true,
                ..Default::default()
            })),
        ]),
    )
}

/// Moonveil Regent — {3}{R} 4/4 flier. Cast a spell: you may discard your hand to draw a card for each
/// of its colors. Dies: X damage to any target, X the colors among your permanents.
pub fn moonveil_regent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
                effect: Effect::MayDo {
                    description: "Discard your hand to draw a card for each of that spell's colors?".into(),
                    body: Box::new(Effect::Seq(vec![
                        Effect::Discard {
                            who: Selector::You,
                            amount: Value::HandSizeOf(PlayerRef::You),
                            random: false,
                        },
                        Effect::Draw {
                            who: Selector::You,
                            amount: Value::ColorCountOf(Arc::new(Selector::TriggerSource)),
                        },
                    ])),
                },
            },
            on_dies(Effect::DealDamage {
                to: target_any(),
                amount: Value::DistinctColorsAmong(Arc::new(each(R::ControlledByYou))),
            }),
        ],
        ..creature("Moonveil Regent", cost(&[generic(3), r()]), vec![CreatureType::Dragon], 4, 4)
    }
}

/// Emrakul's Evangel — {2}{G} 3/2. {T}, sacrifice it and any number of other non-Eldrazi creatures:
/// create a 3/2 colorless Eldrazi Horror for each creature sacrificed.
pub fn emrakuls_evangel() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_cost: true,
            sac_any_number_filter: Some(yours(
                R::Creature
                    .and(R::OtherThanSource)
                    .and(R::HasCreatureType(CreatureType::Eldrazi).negate()),
            )),
            ..act(
                ManaCost::default(),
                mint(
                    Value::SacrificedCount,
                    token("Eldrazi Horror", 3, 2, vec![], vec![CreatureType::Eldrazi, CreatureType::Horror]),
                ),
            )
        }],
        ..creature(
            "Emrakul's Evangel",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Horror],
            3,
            2,
        )
    }
}

/// Incriminate — {1}{B}. Choose two target creatures controlled by the same player; that player
/// sacrifices one of them.
pub fn incriminate() -> CardDefinition {
    let second = Selector::TargetFiltered {
        slot: 1,
        filter: R::Creature.and(R::OtherThanTargetSlot(0)).and(R::SameControllerAsTargetSlot(0)),
    };
    card(
        "Incriminate",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        choose_one_then(
            Selector::Both(Arc::new(target_filtered(R::Creature)), Arc::new(second)),
            PlayerRef::ControllerOf(Arc::new(Selector::Target(0))),
            Effect::SacrificeSelected { what: chosen_one() },
        ),
    )
}

/// Mesmeric Sliver — {3}{U} 2/2. All Slivers have "When this permanent enters, you may fateseal 1."
pub fn mesmeric_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "All Slivers have \"When this permanent enters, you may fateseal 1.\"",
            effect: StaticEffect::GrantTriggeredAbility {
                filter: R::HasCreatureType(CreatureType::Sliver),
                ability: Box::new(etb(Effect::MayDo {
                    description: "Fateseal 1?".into(),
                    body: Box::new(Effect::Fateseal {
                        who: PlayerRef::HostileOpponent,
                        amount: Value::ONE,
                    }),
                })),
            },
        }],
        ..creature("Mesmeric Sliver", cost(&[generic(3), u()]), vec![CreatureType::Sliver], 2, 2)
    }
}

/// Visage of Bolas — {4}. ETB: you may find Nicol Bolas, the Deceiver. {T}: add {U}, {B} or {R}.
pub fn visage_of_bolas() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Search for Nicol Bolas, the Deceiver?".into(),
            body: Box::new(crate::sets::search_library_and_or_graveyard(R::HasName(
                "Nicol Bolas, the Deceiver".into(),
            ))),
        })],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                ManaCost::default(),
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::OfColors(vec![Color::Blue, Color::Black, Color::Red], Value::ONE),
                },
            )
        }],
        ..permanent("Visage of Bolas", cost(&[generic(4)]), CardType::Artifact)
    }
}
