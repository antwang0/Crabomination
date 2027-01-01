//! EDHREC-ranked Commander cards no list had yet (ranks 21,000-22,000):
//! commons that need no new mechanic. Tests in
//! `tests/recent_b/cmdr_dec22_m.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EquipScale, EventKind, EventScope, EventSpec, Keyword, LandType,
    SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility,
    WardCost, Zone,
};
use crate::effect::shortcut::{enlist, etb, on_attack, on_dies, outlast, target_any, target_filtered};
use crate::effect::{
    Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate, RevealMissDest, StaticEffect,
    Value, ZoneDest,
};
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};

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

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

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

fn your_graveyard_count(filter: R) -> Value {
    Value::CardsInGraveyardMatching {
        who: PlayerRef::You,
        filter,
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

fn target_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))
}

fn equipment(name: &'static str, mana: ManaCost, equip: ManaCost, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(equip)],
        equipped_bonus: Some(bonus),
        ..permanent(name, mana, CardType::Artifact)
    }
}

fn hits_player(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
        effect,
    }
}

fn creature_of(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

fn energy(n: i32) -> Effect {
    Effect::AddEnergy(Value::Const(n))
}

fn zombie() -> TokenDefinition {
    token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])
}

fn saproling() -> TokenDefinition {
    token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling])
}

fn dig(count: i32, filter: R) -> LookPick {
    LookPick {
        who: PlayerRef::You,
        count: Value::Const(count),
        pick_filter: Some(filter),
        optional: true,
        rest_bottom_random: true,
        ..Default::default()
    }
}

fn flash_attack_energy(n: u32, then: Effect) -> TriggeredAbility {
    on_attack(Effect::MayDo {
        description: format!("Pay {n} energy?"),
        body: Box::new(Effect::PayEnergy {
            amount: n,
            then: Box::new(then),
        }),
    })
}

fn insect() -> TokenDefinition {
    token("Insect", 1, 1, vec![Color::Green], vec![CreatureType::Insect])
}

fn enters_or_attacks(effect: Effect) -> Vec<TriggeredAbility> {
    vec![etb(effect.clone()), on_attack(effect)]
}

/// Reinforcements — {W}. Put up to three creature cards from your graveyard on top of your library.
pub fn reinforcements() -> CardDefinition {
    card(
        "Reinforcements",
        cost(&[w()]),
        CardType::Instant,
        crate::effect::shortcut::graveyard_targets_to_top_any_order(3, R::Creature.and(R::InYourGraveyard)),
    )
}

/// Labyrinth Adversary — {3}{R} 4/3 trample. Whenever you attack, pay {1}{R}; when you do, a creature
/// can't block.
pub fn labyrinth_adversary() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![crate::effect::shortcut::on_you_attack(Effect::MayPay {
            description: "Pay {1}{R} so target creature can't block?".into(),
            mana_cost: cost(&[generic(1), r()]),
            body: Box::new(Effect::ReflexiveTrigger {
                body: Box::new(grant_eot(target_filtered(R::Creature), Keyword::CantBlock)),
            }),
            else_: None,
        })],
        ..creature(
            "Labyrinth Adversary",
            cost(&[generic(3), r()]),
            vec![CreatureType::Minotaur],
            4,
            3,
        )
    }
}

/// Scourge of Kher Ridges — {6}{R}{R} 6/6 flier. {1}{R}: 2 damage to each nonflier. {5}{R}: 6 damage to
/// each other flier.
pub fn scourge_of_kher_ridges() -> CardDefinition {
    let flying = || R::Creature.and(R::HasKeyword(Keyword::Flying));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![
            act(
                cost(&[generic(1), r()]),
                deal(
                    each(R::Creature.and(R::HasKeyword(Keyword::Flying).negate())),
                    Value::Const(2),
                ),
            ),
            act(
                cost(&[generic(5), r()]),
                deal(each(flying().and(R::OtherThanSource)), Value::Const(6)),
            ),
        ],
        ..creature(
            "Scourge of Kher Ridges",
            cost(&[generic(6), r(), r()]),
            vec![CreatureType::Dragon],
            6,
            6,
        )
    }
}

/// Dire Mimic — {2} flash Treasure. {3}: becomes a 5/5 Shapeshifter artifact creature this turn.
pub fn dire_mimic() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Treasure],
            ..Default::default()
        },
        keywords: vec![Keyword::Flash],
        activated_abilities: vec![
            ActivatedAbility {
                sac_cost: true,
                ..crate::sets::tap_add_any_color()
            },
            act(
                cost(&[generic(3)]),
                Effect::BecomeCreature {
                    what: Selector::This,
                    power: Value::Const(5),
                    toughness: Value::Const(5),
                    creature_types: vec![CreatureType::Shapeshifter],
                    keywords: vec![],
                    duration: Duration::EndOfTurn,
                },
            ),
        ],
        ..permanent("Dire Mimic", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Spontaneous Mutation — {U} flash Aura. −X/−0, X the cards in your graveyard.
pub fn spontaneous_mutation() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..aura(
            "Spontaneous Mutation",
            cost(&[u()]),
            R::Creature,
            EquipBonus {
                scale: Some(EquipScale {
                    per_power: -1,
                    count_graveyard: Some(R::Any),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
    }
}

/// Enduring Sliver — {1}{W} 2/2, outlast {2}. Your other Sliver creatures have outlast {2}.
pub fn enduring_sliver() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![outlast(cost(&[generic(2)]))],
        static_abilities: vec![static_ab(
            "Other Sliver creatures you control have outlast {2}.",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(yours(
                    R::Creature
                        .and(creature_of(CreatureType::Sliver))
                        .and(R::OtherThanSource),
                )),
                condition: None,
                ability: outlast(cost(&[generic(2)])),
            },
        )],
        ..creature("Enduring Sliver", cost(&[generic(1), w()]), vec![CreatureType::Sliver], 2, 2)
    }
}

/// Vampiric Sliver — {3}{B} 3/3. All Slivers grow when a creature they damaged this turn dies.
pub fn vampiric_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "All Sliver creatures have \"Whenever a creature dealt damage by this creature this turn dies, put a \
             +1/+1 counter on this creature.\"",
            StaticEffect::GrantTriggeredAbility {
                filter: R::Creature.and(creature_of(CreatureType::Sliver)),
                ability: Box::new(TriggeredAbility {
                    event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer).with_filter(
                        Predicate::EntityMatches {
                            what: Selector::TriggerSource,
                            filter: R::DamagedBySourceThisTurn,
                        },
                    ),
                    effect: counters(Selector::This, 1),
                }),
            },
        )],
        ..creature("Vampiric Sliver", cost(&[generic(3), b()]), vec![CreatureType::Sliver], 3, 3)
    }
}

/// Pit Keeper — {1}{B} 2/1. ETB with four creature cards in your graveyard: may return one to hand.
pub fn pit_keeper() -> CardDefinition {
    let mut dig_up = etb(Effect::MayDo {
        description: "Return that creature card to your hand?".into(),
        body: Box::new(to_hand(target_filtered(R::Creature.and(R::InYourGraveyard)))),
    });
    dig_up.event = dig_up.event.with_filter(Predicate::ValueAtLeast(
        your_graveyard_count(R::Creature),
        Value::Const(4),
    ));
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(crate::effect::shortcut::intervening_if(dig_up))],
        ..creature(
            "Pit Keeper",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Static Net — {3}{W}. ETB: exile an opponent's nonland permanent until this leaves. ETB: gain 2 and
/// make a tapped Powerstone.
pub fn static_net() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::ExileUntilSourceLeaves {
                what: target_filtered(R::Nonland.and(R::ControlledByOpponent)),
                return_to: crate::card::ExileReturnZone::Battlefield,
            }),
            etb(Effect::Seq(vec![
                gain(2),
                mint(
                    Value::ONE,
                    TokenDefinition {
                        tapped: true,
                        ..crabomination_base::tokens::powerstone_token()
                    },
                ),
            ])),
        ],
        ..permanent("Static Net", cost(&[generic(3), w()]), CardType::Enchantment)
    }
}

/// Old-Growth Dryads — {G} 3/3. ETB: each opponent may fetch a basic land onto the battlefield tapped.
pub fn old_growth_dryads() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::EachPlayerDoes {
            who: PlayerRef::EachOpponent,
            body: Box::new(Effect::MayDo {
                description: "Search for a basic land to put onto the battlefield tapped?".into(),
                body: Box::new(Effect::Search {
                    who: PlayerRef::You,
                    filter: R::IsBasicLand,
                    to: ZoneDest::Battlefield {
                        controller: PlayerRef::You,
                        tapped: true,
                    },
                }),
            }),
        })],
        ..creature("Old-Growth Dryads", cost(&[g()]), vec![CreatureType::Dryad], 3, 3)
    }
}

/// Isolation at Orthanc — {3}{U}. Put target creature into its owner's library second from the top.
pub fn isolation_at_orthanc() -> CardDefinition {
    card(
        "Isolation at Orthanc",
        cost(&[generic(3), u()]),
        CardType::Instant,
        Effect::PutIntoLibraryBeneathTop {
            what: target_filtered(R::Creature),
            count: Value::ONE,
        },
    )
}

/// Shining Armor — {1}{W} flash Equipment, equip {3}. Enters attached to a Knight. +0/+2, vigilance.
pub fn shining_armor() -> CardDefinition {
    let mut armor = CardDefinition {
        triggered_abilities: vec![etb(Effect::Attach {
            what: Selector::This,
            to: target_filtered(yours(R::Creature.and(creature_of(CreatureType::Knight)))),
        })],
        ..equipment(
            "Shining Armor",
            cost(&[generic(1), w()]),
            cost(&[generic(3)]),
            EquipBonus {
                toughness: 2,
                keywords: vec![Keyword::Vigilance],
                ..Default::default()
            },
        )
    };
    armor.keywords.push(Keyword::Flash);
    armor
}

/// Shard of Broken Glass — {1} Equipment, equip {1}. +1/+0; attacks: you may mill two.
pub fn shard_of_broken_glass() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![],
        ..equipment(
            "Shard of Broken Glass",
            cost(&[generic(1)]),
            cost(&[generic(1)]),
            EquipBonus {
                power: 1,
                triggers_on_equipment: true,
                triggered_abilities: vec![on_attack(Effect::MayDo {
                    description: "Mill two cards?".into(),
                    body: Box::new(Effect::Mill {
                        who: Selector::You,
                        amount: Value::Const(2),
                    }),
                })],
                ..Default::default()
            },
        )
    }
}

/// Force Away — {1}{U}. Bounce target creature. Ferocious — you may draw a card, then discard one.
pub fn force_away() -> CardDefinition {
    card(
        "Force Away",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            to_hand(target_filtered(R::Creature)),
            when(
                Predicate::FerociousActive { who: PlayerRef::You },
                Effect::MayDo {
                    description: "Draw a card, then discard a card?".into(),
                    body: Box::new(Effect::Seq(vec![
                        draw(1),
                        Effect::Discard {
                            who: Selector::You,
                            amount: Value::ONE,
                            random: false,
                        },
                    ])),
                },
            ),
        ]),
    )
}

/// Hostile Takeover — {2}{U}{B}{R}. Up to one creature becomes 1/1, up to one other 4/4; then 3 damage to
/// each creature.
pub fn hostile_takeover() -> CardDefinition {
    let shape = |slot: u8, filter, n| Effect::SetBasePT {
        what: Selector::TargetFiltered { slot, filter },
        power: Value::Const(n),
        toughness: Value::Const(n),
        duration: Duration::EndOfTurn,
    };
    card(
        "Hostile Takeover",
        cost(&[generic(2), u(), b(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::OptionalTargets {
                min: 0,
                body: Box::new(Effect::Seq(vec![
                    shape(0, R::Creature, 1),
                    shape(1, R::Creature.and(R::OtherThanTargetSlot(0)), 4),
                ])),
            },
            deal(each(R::Creature), Value::Const(3)),
        ]),
    )
}

/// Thriving Turtle — {U} 0/3. ETB: {E}{E}. Attacks: pay {E}{E} for a +1/+1 counter.
pub fn thriving_turtle() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(energy(2)), flash_attack_energy(2, counters(Selector::This, 1))],
        ..creature("Thriving Turtle", cost(&[u()]), vec![CreatureType::Turtle], 0, 3)
    }
}

/// Explosive Prodigy — {1}{R} 1/1. Vivid — ETB: X damage to an opponent's creature, X the colors among
/// your permanents.
pub fn explosive_prodigy() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(deal(
            target_filtered(R::Creature.and(R::ControlledByOpponent)),
            Value::DistinctColorsAmong(Arc::new(each(R::ControlledByYou))),
        ))],
        ..creature(
            "Explosive Prodigy",
            cost(&[generic(1), r()]),
            vec![CreatureType::Elemental, CreatureType::Sorcerer],
            1,
            1,
        )
    }
}

/// Liliana's Spoils — {3}{B}. Target opponent discards; dig five for a black card.
pub fn lilianas_spoils() -> CardDefinition {
    card(
        "Liliana's Spoils",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Discard {
                who: target_filtered(R::OpponentPlayer),
                amount: Value::ONE,
                random: false,
            },
            Effect::LookPickToHand(Box::new(dig(5, R::HasColor(Color::Black)))),
        ]),
    )
}

/// Falkenrath Torturer — {2}{B} 2/1. Sacrifice a creature: flying; a Human also adds a +1/+1 counter.
pub fn falkenrath_torturer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            sac_other_may_be_source: true,
            ..act(
                ManaCost::default(),
                Effect::Seq(vec![
                    grant_eot(Selector::This, Keyword::Flying),
                    when(
                        Predicate::EntityMatches {
                            what: Selector::SacrificedCard,
                            filter: creature_of(CreatureType::Human),
                        },
                        counters(Selector::This, 1),
                    ),
                ]),
            )
        }],
        ..creature("Falkenrath Torturer", cost(&[generic(2), b()]), vec![CreatureType::Vampire], 2, 1)
    }
}

/// Lifetap — {U}{U}. An opponent's Forest becomes tapped: gain 1 life.
pub fn lifetap() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Tapped, EventScope::OpponentControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Land.and(R::HasLandType(LandType::Forest)),
                },
            ),
            effect: gain(1),
        }],
        ..permanent("Lifetap", cost(&[u(), u()]), CardType::Enchantment)
    }
}

/// Ossuary Rats — {5}{B} 3/2. ETB: X damage to an opposing creature or planeswalker, X your graveyard's
/// creature cards.
pub fn ossuary_rats() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(deal(
            target_filtered(R::Creature.or(R::Planeswalker).and(R::ControlledByOpponent)),
            your_graveyard_count(R::Creature),
        ))],
        ..creature("Ossuary Rats", cost(&[generic(5), b()]), vec![CreatureType::Rat], 3, 2)
    }
}

/// Drunau Corpse Trawler — {3}{U} 1/1. ETB: a Zombie. {2}{B}: target Zombie gains deathtouch.
pub fn drunau_corpse_trawler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(Value::ONE, zombie()))],
        activated_abilities: vec![act(
            cost(&[generic(2), b()]),
            grant_eot(target_filtered(creature_of(CreatureType::Zombie)), Keyword::Deathtouch),
        )],
        ..creature("Drunau Corpse Trawler", cost(&[generic(3), u()]), vec![CreatureType::Zombie], 1, 1)
    }
}

/// Corpsehatch — {3}{B}{B}. Destroy target nonblack creature; two Eldrazi Spawn.
pub fn corpsehatch() -> CardDefinition {
    let spawn = TokenDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(
                ManaCost::default(),
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Colorless(Value::ONE),
                },
            )
        }],
        ..token("Eldrazi Spawn", 0, 1, vec![], vec![CreatureType::Eldrazi, CreatureType::Spawn])
    };
    card(
        "Corpsehatch",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature.and(R::HasColor(Color::Black).negate())),
            },
            mint(Value::Const(2), spawn),
        ]),
    )
}

/// Fodder Launch — {3}{B}, sacrifice a Goblin. −5/−5; 5 damage to that creature's controller.
pub fn fodder_launch() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Sorcery],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Goblin],
            ..Default::default()
        },
        additional_cast_cost: vec![AdditionalCastCost::SacrificePermanent {
            filter: creature_of(CreatureType::Goblin),
            count: 1,
        }],
        ..card(
            "Fodder Launch",
            cost(&[generic(3), b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), -5, -5),
                deal(Selector::Player(target_controller()), Value::Const(5)),
            ]),
        )
    }
}

/// Ballista Watcher // Ballista Wielder — {2}{R}{R} 4/3: {2}{R}, {T}: 1 damage. Back 5/5: {2}{R}: 1
/// damage; a creature dealt damage this way can't block.
pub fn ballista_watcher() -> CardDefinition {
    let mana = || cost(&[generic(2), r()]);
    day_night(
        CardDefinition {
            activated_abilities: vec![ActivatedAbility {
                tap_cost: true,
                ..act(mana(), deal(target_any(), Value::ONE))
            }],
            ..creature(
                "Ballista Watcher",
                cost(&[generic(2), r(), r()]),
                vec![CreatureType::Human, CreatureType::Soldier, CreatureType::Werewolf],
                4,
                3,
            )
        },
        CardDefinition {
            activated_abilities: vec![act(
                mana(),
                Effect::Seq(vec![
                    deal(target_any(), Value::ONE),
                    grant_eot(
                        Selector::DamagedThisResolution { filter: R::Creature },
                        Keyword::CantBlock,
                    ),
                ]),
            )],
            ..back("Ballista Wielder", vec![Color::Red], vec![CreatureType::Werewolf], 5, 5)
        },
    )
}

/// Infestation Expert // Infested Werewolf — {4}{G} 3/4 // 4/5. Enters or attacks: one // two Insects.
pub fn infestation_expert() -> CardDefinition {
    let swarm = |n| enters_or_attacks(mint(Value::Const(n), insect()));
    day_night(
        CardDefinition {
            triggered_abilities: swarm(1),
            ..creature(
                "Infestation Expert",
                cost(&[generic(4), g()]),
                vec![CreatureType::Human, CreatureType::Werewolf],
                3,
                4,
            )
        },
        CardDefinition {
            triggered_abilities: swarm(2),
            ..back("Infested Werewolf", vec![Color::Green], vec![CreatureType::Werewolf], 4, 5)
        },
    )
}

/// Talara's Battalion — {1}{G} 4/3 trample. Castable only after another green spell this turn.
pub fn talaras_battalion() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        cast_condition: Some(Predicate::CastSpellThisTurnWith {
            who: PlayerRef::You,
            colors: vec![Color::Green],
            types: vec![],
        }),
        ..creature(
            "Talara's Battalion",
            cost(&[generic(1), g()]),
            vec![CreatureType::Elf, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Deadly Grub — {2}{B} 3/1, vanishing 3. Dies with no time counters: a 6/1 shrouded Insect.
pub fn deadly_grub() -> CardDefinition {
    let mut hatch = on_dies(mint(
        Value::ONE,
        TokenDefinition {
            keywords: vec![Keyword::Shroud],
            ..token("Insect", 6, 1, vec![Color::Green], vec![CreatureType::Insect])
        },
    ));
    hatch.event = hatch
        .event
        .with_filter(Predicate::Not(Box::new(Predicate::TriggerSourceHadCounter(CounterType::Time))));
    CardDefinition {
        keywords: vec![Keyword::Vanishing(3)],
        triggered_abilities: vec![hatch],
        ..creature("Deadly Grub", cost(&[generic(2), b()]), vec![CreatureType::Insect], 3, 1)
    }
}

/// Purple Worm — {5}{G}{G} 8/7 ward {2}. {2} less if a creature died this turn.
pub fn purple_worm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))],
        static_abilities: vec![static_ab(
            "This spell costs {2} less to cast if a creature died this turn.",
            StaticEffect::SelfCostReducedIfCreatureDiedThisTurn { amount: 2 },
        )],
        ..creature("Purple Worm", cost(&[generic(5), g(), g()]), vec![CreatureType::Worm], 8, 7)
    }
}

/// Deathcoil Wurm — {6}{G}{G} 7/6. May assign its combat damage as though it weren't blocked.
pub fn deathcoil_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::AssignsDamageAsThoughUnblocked],
        ..creature("Deathcoil Wurm", cost(&[generic(6), g(), g()]), vec![CreatureType::Wurm], 7, 6)
    }
}

/// Sudden Reclamation — {3}{G}. Mill four, then return a creature card and a land card to your hand.
pub fn sudden_reclamation() -> CardDefinition {
    let take = |filter| Effect::MoveChosen {
        from: Selector::CardsInZone {
            who: PlayerRef::You,
            zone: Zone::Graveyard,
            filter,
        },
        filter: None,
        count: Value::ONE,
        up_to: false,
        to: ZoneDest::Hand(PlayerRef::You),
    };
    card(
        "Sudden Reclamation",
        cost(&[generic(3), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Mill {
                who: Selector::You,
                amount: Value::Const(4),
            },
            take(R::Creature),
            take(R::Land),
        ]),
    )
}

/// Rona's Vortex — {U}, kicker {2}{B}. Bounce an opposing creature or planeswalker; kicked, bottom it.
pub fn ronas_vortex() -> CardDefinition {
    let victim = || target_filtered(R::Creature.or(R::Planeswalker).and(R::ControlledByYou.negate()));
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(2), b()]))],
        ..card(
            "Rona's Vortex",
            cost(&[u()]),
            CardType::Instant,
            Effect::If {
                cond: Predicate::SpellWasKicked,
                then: Box::new(Effect::Move {
                    what: victim(),
                    to: ZoneDest::Library {
                        who: PlayerRef::OwnerOfMoved,
                        pos: LibraryPosition::Bottom,
                    },
                }),
                else_: Box::new(to_hand(victim())),
            },
        )
    }
}

/// Desert's Hold — {2}{W} Aura. Can't attack, block or activate. ETB with a Desert out or in your
/// graveyard: gain 3.
pub fn deserts_hold() -> CardDefinition {
    let desert = || R::HasLandType(LandType::Desert);
    let mut oasis = etb(gain(3));
    oasis.event = oasis.event.with_filter(Predicate::Any(vec![
        Predicate::SelectorExists(each(yours(desert()))),
        Predicate::ValueAtLeast(your_graveyard_count(desert()), Value::ONE),
    ]));
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(crate::effect::shortcut::intervening_if(oasis))],
        ..aura(
            "Desert's Hold",
            cost(&[generic(2), w()]),
            R::Creature,
            EquipBonus {
                keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
                ..Default::default()
            },
        )
    }
}

/// Crystallization — {G/U}{W} Aura. Can't attack or block; targeted, the creature is exiled.
pub fn crystallization() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::AnyPlayer)
                .with_filter(Predicate::TriggerSourceIsSourceHost),
            effect: Effect::Exile { what: Selector::TriggerSource },
        }],
        ..aura(
            "Crystallization",
            cost(&[hybrid(Color::Green, Color::Blue), w()]),
            R::Creature,
            EquipBonus {
                keywords: vec![Keyword::CantAttack, Keyword::CantBlock],
                ..Default::default()
            },
        )
    }
}

/// Gnarlbark Elm — {2}{B} 3/4 with two −1/−1 counters. {2}{B}, remove two counters: −2/−2, sorcery speed.
pub fn gnarlbark_elm() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::MinusOneMinusOne, Value::Const(2))),
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            remove_counter_among_filter: Some((None, 2, R::IsSource)),
            ..act(cost(&[generic(2), b()]), pump(target_filtered(R::Creature), -2, -2))
        }],
        ..creature(
            "Gnarlbark Elm",
            cost(&[generic(2), b()]),
            vec![CreatureType::Treefolk, CreatureType::Warlock],
            3,
            4,
        )
    }
}

/// Urborg Syphon-Mage — {2}{B} 2/2. {2}{B}, {T}, discard: each other player loses 2; gain what was lost.
pub fn urborg_syphon_mage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            ..act(
                cost(&[generic(2), b()]),
                Effect::DrainLifeLost {
                    from: Selector::Player(PlayerRef::EachOtherPlayer),
                    to: Selector::You,
                    amount: Value::Const(2),
                },
            )
        }],
        ..creature(
            "Urborg Syphon-Mage",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Spellshaper],
            2,
            2,
        )
    }
}

/// Coalition Warbrute — {3}{R} 3/4 trample, enlist.
pub fn coalition_warbrute() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![enlist()],
        ..creature(
            "Coalition Warbrute",
            cost(&[generic(3), r()]),
            vec![CreatureType::Minotaur, CreatureType::Berserker],
            3,
            4,
        )
    }
}

/// Gallows at Willow Hill — {3}. {3}, {T}, tap three Humans: destroy a creature; its controller gets a
/// 1/1 flying Spirit.
pub fn gallows_at_willow_hill() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            tap_n_filter: Some((creature_of(CreatureType::Human), 3)),
            ..act(
                cost(&[generic(3)]),
                Effect::Seq(vec![
                    Effect::Destroy {
                        what: target_filtered(R::Creature),
                    },
                    Effect::CreateToken {
                        who: target_controller(),
                        count: Value::ONE,
                        definition: Arc::new(TokenDefinition {
                            keywords: vec![Keyword::Flying],
                            ..token("Spirit", 1, 1, vec![Color::White], vec![CreatureType::Spirit])
                        }),
                    },
                ]),
            )
        }],
        ..permanent("Gallows at Willow Hill", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Empyrial Archangel — {4}{G}{W}{W}{U} 5/8 flying, shroud. Your damage is dealt to it instead.
pub fn empyrial_archangel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Shroud],
        static_abilities: vec![static_ab(
            "All damage that would be dealt to you is dealt to this creature instead.",
            StaticEffect::RedirectControllerDamageToSelf,
        )],
        ..creature(
            "Empyrial Archangel",
            cost(&[generic(4), g(), w(), w(), u()]),
            vec![CreatureType::Angel],
            5,
            8,
        )
    }
}

/// Dramatic Entrance — {3}{G}{G}. You may put a green creature card from your hand onto the battlefield.
pub fn dramatic_entrance() -> CardDefinition {
    card(
        "Dramatic Entrance",
        cost(&[generic(3), g(), g()]),
        CardType::Instant,
        Effect::PutFromHandOntoBattlefield {
            who: PlayerRef::You,
            filter: R::Creature.and(R::HasColor(Color::Green)),
            count: Value::ONE,
            tapped: false,
            haste: false,
            sacrifice_eot: false,
            return_eot: false,
            then: None,
        },
    )
}

/// Devastating Summons — {R}, sacrifice X lands. Two X/X Elementals.
pub fn devastating_summons() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::SacrificeXFromCost { filter: R::Land }],
        ..card(
            "Devastating Summons",
            cost(&[r()]),
            CardType::Sorcery,
            mint(
                Value::Const(2),
                TokenDefinition {
                    dynamic_pt: Some((Value::XFromCost, Value::XFromCost)),
                    ..token("Elemental", 0, 0, vec![Color::Red], vec![CreatureType::Elemental])
                },
            ),
        )
    }
}

/// Misthios's Fury — {1}{R}. 3 damage to a creature; with an Equipment, 2 more to its controller.
pub fn misthioss_fury() -> CardDefinition {
    card(
        "Misthios's Fury",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            deal(target_filtered(R::Creature), Value::Const(3)),
            when(
                Predicate::SelectorExists(each(yours(R::HasArtifactSubtype(ArtifactSubtype::Equipment)))),
                deal(Selector::Player(target_controller()), Value::Const(2)),
            ),
        ]),
    )
}

/// Saddled Rimestag — {1}{G} snow 2/2. +2/+2 if another creature entered under you this turn.
pub fn saddled_rimestag() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        static_abilities: vec![static_ab(
            "This creature gets +2/+2 as long as you had another creature enter the battlefield under your control \
             this turn.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::AnotherCreatureEnteredThisTurn { who: PlayerRef::You },
                power: 2,
                toughness: 2,
                keywords: vec![],
            },
        )],
        ..creature("Saddled Rimestag", cost(&[generic(1), g()]), vec![CreatureType::Elk], 2, 2)
    }
}

/// Thornwatch Scarecrow — {6} 4/4. Wither with a green creature, vigilance with a white one.
pub fn thornwatch_scarecrow() -> CardDefinition {
    let while_you_have = |description, color, keyword| {
        static_ab(
            description,
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword,
                condition: Predicate::SelectorExists(each(yours(R::Creature.and(R::HasColor(color))))),
            },
        )
    };
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        static_abilities: vec![
            while_you_have(
                "This creature has wither as long as you control a green creature.",
                Color::Green,
                Keyword::Wither,
            ),
            while_you_have(
                "This creature has vigilance as long as you control a white creature.",
                Color::White,
                Keyword::Vigilance,
            ),
        ],
        ..creature("Thornwatch Scarecrow", cost(&[generic(6)]), vec![CreatureType::Scarecrow], 4, 4)
    }
}

/// Morbid Bloom — {4}{B}{G}. Exile a creature card from a graveyard; Saprolings equal to its toughness.
pub fn morbid_bloom() -> CardDefinition {
    card(
        "Morbid Bloom",
        cost(&[generic(4), b(), g()]),
        CardType::Sorcery,
        // X is its toughness in the graveyard (ruling), read before it goes.
        Effect::WithX {
            x: Value::ToughnessOf(Arc::new(Selector::Target(0))),
            body: Box::new(Effect::Seq(vec![
                Effect::Exile { what: target_filtered(R::Creature.from_any_graveyard()) },
                mint(Value::XFromCost, saproling()),
            ])),
        },
    )
}

/// Demonlord of Ashmouth — {2}{B}{B} 5/4 flier, undying. ETB: exile it unless you sacrifice another
/// creature.
pub fn demonlord_of_ashmouth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Undying],
        triggered_abilities: vec![etb(Effect::UnlessPlayerPays {
            who: PlayerRef::You,
            cost: WardCost::SacrificeMatchingN(Arc::new(R::Creature.and(R::OtherThanSource)), 1),
            then: Box::new(Effect::Exile { what: Selector::This }),
            if_paid: None,
        })],
        ..creature(
            "Demonlord of Ashmouth",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Demon],
            5,
            4,
        )
    }
}

/// Seer of Stolen Sight — {2}{B} 2/3 menace. Your artifacts and creatures hitting the graveyard: surveil 1.
pub fn seer_of_stolen_sight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureOrArtifactDied, EventScope::YourControl).once_per_batch(),
            effect: Effect::Surveil {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
        }],
        ..creature(
            "Seer of Stolen Sight",
            cost(&[generic(2), b()]),
            vec![CreatureType::Phyrexian, CreatureType::Warlock],
            2,
            3,
        )
    }
}

/// Blessed Reincarnation — {3}{U}, rebound. Exile an opponent's creature; they reveal until a creature and
/// put it onto the battlefield, shuffling the rest.
pub fn blessed_reincarnation() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Rebound],
        ..card(
            "Blessed Reincarnation",
            cost(&[generic(3), u()]),
            CardType::Instant,
            Effect::Seq(vec![
                Effect::Exile {
                    what: target_filtered(R::Creature.and(R::ControlledByOpponent)),
                },
                Effect::RevealUntilFind {
                    who: target_controller(),
                    find: R::Creature,
                    to: ZoneDest::Battlefield {
                        controller: target_controller(),
                        tapped: false,
                    },
                    cap: Value::Const(1000),
                    life_per_revealed: 0,
                    miss_dest: RevealMissDest::ShuffleIntoLibrary,
                },
            ]),
        )
    }
}

/// Smoldering Werewolf // Erupting Dreadwolf — {2}{R}{R} 3/2. ETB: 1 damage to each of up to two
/// creatures. {4}{R}{R}: transform. Back: 6/4, attacks for 2 damage to any target.
pub fn smoldering_werewolf() -> CardDefinition {
    let dreadwolf = CardDefinition {
        triggered_abilities: vec![on_attack(deal(target_any(), Value::Const(2)))],
        ..back(
            "Erupting Dreadwolf",
            vec![],
            vec![CreatureType::Eldrazi, CreatureType::Werewolf],
            6,
            4,
        )
    };
    CardDefinition {
        triggered_abilities: vec![etb(up_to(2, R::Creature, deal(Selector::Target(0), Value::ONE)))],
        activated_abilities: vec![act(
            cost(&[generic(4), r(), r()]),
            Effect::Transform { what: Selector::This },
        )],
        back_face: Some(Box::new(dreadwolf)),
        ..creature(
            "Smoldering Werewolf",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Werewolf, CreatureType::Horror],
            3,
            2,
        )
    }
}

/// Shrill Howler // Howling Chorus — {2}{G} 3/1, unblockable by less power. {5}{G}: transform. Back: 3/5,
/// connects for a 3/2 Eldrazi Horror.
pub fn shrill_howler() -> CardDefinition {
    let chorus = CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerLess],
        triggered_abilities: vec![hits_player(mint(
            Value::ONE,
            token("Eldrazi Horror", 3, 2, vec![], vec![CreatureType::Eldrazi, CreatureType::Horror]),
        ))],
        ..back(
            "Howling Chorus",
            vec![],
            vec![CreatureType::Eldrazi, CreatureType::Werewolf],
            3,
            5,
        )
    };
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerLess],
        activated_abilities: vec![act(
            cost(&[generic(5), g()]),
            Effect::Transform { what: Selector::This },
        )],
        back_face: Some(Box::new(chorus)),
        ..creature(
            "Shrill Howler",
            cost(&[generic(2), g()]),
            vec![CreatureType::Werewolf, CreatureType::Horror],
            3,
            1,
        )
    }
}

/// Undercity Upheaval — {1}{G}{G}. Undergrowth — distribute X +1/+1 counters among your creatures, X your
/// graveyard's creature cards; your creatures gain vigilance.
pub fn undercity_upheaval() -> CardDefinition {
    CardDefinition {
        // CR 601.2d — X is fixed, and the counters divided, on cast (ruling).
        x_as_cast: Some(your_graveyard_count(R::Creature)),
        ..card(
        "Undercity Upheaval",
        cost(&[generic(1), g(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DistributeCounters {
                total: Value::XFromCost,
                counter: CounterType::PlusOnePlusOne,
                filter: yours(R::Creature),
                max_targets: 20,
            },
            grant_eot(each(yours(R::Creature)), Keyword::Vigilance),
        ]),
    )
    }
}
