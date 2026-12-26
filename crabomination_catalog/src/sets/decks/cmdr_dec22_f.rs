//! EDHREC-ranked Commander cards no list had yet (ranks 9,000-19,500), sixth
//! batch: planeswalkers, conditional Auras, and odd templating.
//! Tests in `tests/recent_b/cmdr_dec22_e.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, ConditionalEquipBonus, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EquipScale, EventKind, EventScope, EventSpec, Keyword, LandType,
    LoyaltyAbility, MayPlayDuration, PlaneswalkerSubtype, SelectionRequirement as R, Selector, StaticAbility, Subtypes,
    Supertype, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{blocks, etb, on_attack, on_dies, target_filtered};
use crate::effect::{
    Duration, Effect, LookPick, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};

fn walker(
    name: &'static str,
    mana: ManaCost,
    kind: PlaneswalkerSubtype,
    loyalty: u32,
    abilities: Vec<(i32, Effect)>,
) -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![kind],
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

/// Spell mastery — two or more instant and/or sorcery cards in your graveyard.
fn spell_mastery() -> Predicate {
    Predicate::ValueAtLeast(
        Value::CardsInGraveyardMatching {
            who: PlayerRef::You,
            filter: R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)),
        },
        Value::Const(2),
    )
}

/// Search for one card of each listed land type, to hand.
fn fetch_types(types: &[LandType]) -> Effect {
    crate::effect::shortcut::one_search(Effect::Seq(
        types
            .iter()
            .map(|&t| Effect::Search {
                who: PlayerRef::You,
                filter: R::HasLandType(t),
                to: ZoneDest::Hand(PlayerRef::You),
            })
            .collect(),
    ))
}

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

fn pump(what: Selector, power: Value, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power,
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

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn you_cast(filter: R) -> EventSpec {
    EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::EntityMatches {
        what: Selector::TriggerSource,
        filter,
    })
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

fn your_upkeep() -> EventSpec {
    EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl)
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

/// Nissa, Nature's Artisan — {4}{G}{G} planeswalker, 5 loyalty. +3: gain 3 life. -4: the lands of
/// your top two onto the battlefield, the rest to hand. -12: your creatures get +5/+5 and trample.
pub fn nissa_natures_artisan() -> CardDefinition {
    walker(
        "Nissa, Nature's Artisan",
        cost(&[generic(4), g(), g()]),
        PlaneswalkerSubtype::Nissa,
        5,
        vec![
            (
                3,
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::Const(3),
                },
            ),
            (
                -4,
                Effect::LookPickToHand(Box::new(LookPick {
                    who: PlayerRef::You,
                    count: Value::Const(2),
                    take: Some(Value::Const(2)),
                    picked_matching_to_battlefield: Some(R::Land),
                    ..Default::default()
                })),
            ),
            (
                -12,
                Effect::Seq(vec![
                    pump(each(yours(R::Creature)), Value::Const(5), 5),
                    grant_eot(each(yours(R::Creature)), Keyword::Trample),
                ]),
            ),
        ],
    )
}

/// Huatli, Dinosaur Knight — {4}{R}{W} planeswalker, 4 loyalty. +2: two +1/+1 counters on up to one
/// target Dinosaur of yours. -3: it hits a creature you don't control for its power. -7: your
/// Dinosaurs get +4/+4.
pub fn huatli_dinosaur_knight() -> CardDefinition {
    walker(
        "Huatli, Dinosaur Knight",
        cost(&[generic(4), r(), w()]),
        PlaneswalkerSubtype::Huatli,
        4,
        vec![
            (
                2,
                Effect::ApplyToTargets {
                    max_targets: 1,
                    min_targets: 0,
                    filter: yours(R::HasCreatureType(CreatureType::Dinosaur)),
                    effect: Box::new(counters(Selector::Target(0), 2)),
                },
            ),
            (
                -3,
                Effect::DealDamageEqualToPower {
                    source: target_filtered(yours(R::HasCreatureType(CreatureType::Dinosaur))),
                    target: Selector::TargetFiltered {
                        slot: 1,
                        filter: R::Creature.and(R::ControlledByYou.negate()),
                    },
                },
            ),
            (
                -7,
                pump(
                    each(yours(R::HasCreatureType(CreatureType::Dinosaur))),
                    Value::Const(4),
                    4,
                ),
            ),
        ],
    )
}

/// Face of Divinity — {2}{W} Aura. +2/+2; first strike and lifelink while another Aura is attached.
pub fn face_of_divinity() -> CardDefinition {
    aura(
        "Face of Divinity",
        cost(&[generic(2), w()]),
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 2,
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::EnchantedByAnotherAura,
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::FirstStrike, Keyword::Lifelink],
                condition: None,
                set_base_pt: None,
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

/// Nahiri's Binding — {1}{W}{W} Aura. On a creature or planeswalker: it can't attack or block or
/// activate abilities.
pub fn nahiris_binding() -> CardDefinition {
    aura(
        "Nahiri's Binding",
        cost(&[generic(1), w(), w()]),
        R::Creature.or(R::Planeswalker),
        EquipBonus {
            keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
            ..Default::default()
        },
    )
}

/// Inner Demon — {2}{B}{B} Aura. +2/+2, flying, and a Demon as well. ETB: non-Demon creatures get
/// -2/-2.
pub fn inner_demon() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(pump(
            each(R::Creature.and(R::HasCreatureType(CreatureType::Demon).negate())),
            Value::Const(-2),
            -2,
        ))],
        ..aura(
            "Inner Demon",
            cost(&[generic(2), b(), b()]),
            R::Creature,
            EquipBonus {
                power: 2,
                toughness: 2,
                keywords: vec![Keyword::Flying],
                add_creature_types: vec![CreatureType::Demon],
                ..Default::default()
            },
        )
    }
}

/// Deep Freeze — {2}{U} Aura. A 0/4 blue Wall with defender and no other abilities, on top of its
/// colors and types.
pub fn deep_freeze() -> CardDefinition {
    aura(
        "Deep Freeze",
        cost(&[generic(2), u()]),
        R::Creature,
        EquipBonus {
            set_base_pt: Some((0, 4)),
            add_creature_types: vec![CreatureType::Wall],
            add_colors: vec![Color::Blue],
            keywords: vec![Keyword::Defender],
            remove_abilities: true,
            ..Default::default()
        },
    )
}

/// Enslave — {4}{B}{B} Aura. You control the creature. Your upkeep: it deals 1 damage to its owner.
pub fn enslave() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::effect::shortcut::control_enchanted()],
        triggered_abilities: vec![
                        TriggeredAbility {
                event: your_upkeep(),
                effect: Effect::DealDamageFrom {
                    source: Selector::attached_to(Selector::This),
                    to: Selector::Player(PlayerRef::OwnerOf(Arc::new(Selector::attached_to(Selector::This)))),
                    amount: Value::ONE,
                },
            },
        ],
        ..aura(
            "Enslave",
            cost(&[generic(4), b(), b()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Curse of Chains — {1}{W/U} Aura. Each upkeep: tap the creature.
pub fn curse_of_chains() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer),
            effect: Effect::Tap {
                what: Selector::attached_to(Selector::This),
            },
        }],
        ..aura(
            "Curse of Chains",
            cost(&[generic(1), hybrid(Color::White, Color::Blue)]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Incriminating Impetus — {2}{B/R} Aura. +2/+2 and goaded. ETB: suspect the creature.
pub fn incriminating_impetus() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Suspect {
            what: Selector::attached_to(Selector::This),
        })],
        static_abilities: vec![static_ab(
            "Enchanted creature is goaded.",
            StaticEffect::AttachedIsGoaded,
        )],
        ..aura(
            "Incriminating Impetus",
            cost(&[generic(2), hybrid(Color::Black, Color::Red)]),
            R::Creature,
            EquipBonus {
                power: 2,
                toughness: 2,
                ..Default::default()
            },
        )
    }
}

/// Ramosian Greatsword — {4}{R} artifact. Convoke Equipment, equip {2}: +3/+1 and trample.
pub fn ramosian_greatsword() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Convoke, Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus {
            power: 3,
            toughness: 1,
            keywords: vec![Keyword::Trample],
            ..Default::default()
        }),
        ..permanent("Ramosian Greatsword", cost(&[generic(4), r()]), CardType::Artifact)
    }
}

/// Malefic Scythe — {1}{B} artifact. Equipment, equip {1}: enters with a soul counter; +1/+1 per
/// soul counter; another as its bearer dies.
pub fn malefic_scythe() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        enters_with_counters: Some((CounterType::Soul, Value::ONE)),
        equipped_bonus: Some(EquipBonus {
            scale: Some(EquipScale {
                per_power: 1,
                per_toughness: 1,
                count_self_counters: Some(CounterType::Soul),
                ..Default::default()
            }),
            triggers_on_equipment: true,
            triggered_abilities: vec![on_dies(Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Soul,
                amount: Value::ONE,
            })],
            ..Default::default()
        }),
        ..permanent("Malefic Scythe", cost(&[generic(1), b()]), CardType::Artifact)
    }
}

/// Gem of Becoming — {3} artifact. {3}, {T}, sacrifice: an Island, a Swamp and a Mountain card to
/// hand.
pub fn gem_of_becoming() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            tap_cost: true,
            sac_cost: true,
            effect: fetch_types(&[LandType::Island, LandType::Swamp, LandType::Mountain]),
            ..Default::default()
        }],
        ..permanent("Gem of Becoming", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Bubbling Cauldron — {2} artifact. {1}, {T}, sacrifice a creature: gain 4 life. With a Festering
/// Newt: drain each opponent for 4.
pub fn bubbling_cauldron() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                tap_cost: true,
                sac_other_may_be_source: true,
                sac_other_filter: Some((R::Creature, 1)),
                effect: Effect::GainLife {
                    who: Selector::You,
                    amount: Value::Const(4),
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                tap_cost: true,
                sac_other_may_be_source: true,
                sac_other_filter: Some((R::Creature.and(R::HasName("Festering Newt".into())), 1)),
                effect: crate::effect::shortcut::drain_life_lost(Value::Const(4)),
                ..Default::default()
            },
        ],
        ..permanent("Bubbling Cauldron", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Shard Convergence — {3}{G} sorcery. A Plains, an Island, a Swamp and a Mountain card to hand.
pub fn shard_convergence() -> CardDefinition {
    card(
        "Shard Convergence",
        cost(&[generic(3), g()]),
        CardType::Sorcery,
        fetch_types(&[LandType::Plains, LandType::Island, LandType::Swamp, LandType::Mountain]),
    )
}

/// Play of the Game — {6}{W}{W} sorcery. Assist. Exile all nonland permanents.
pub fn play_of_the_game() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist],
        ..card(
            "Play of the Game",
            cost(&[generic(6), w(), w()]),
            CardType::Sorcery,
            Effect::Exile {
                what: each(R::Permanent.and(R::Nonland)),
            },
        )
    }
}

/// Retrieve — {2}{G} sorcery. Up to one creature card and up to one noncreature permanent card from
/// your graveyard to hand. Exile it.
pub fn retrieve() -> CardDefinition {
    CardDefinition {
        exile_on_resolve: true,
        ..card(
            "Retrieve",
            cost(&[generic(2), g()]),
            CardType::Sorcery,
            Effect::OptionalTargets {
                min: 0,
                body: Box::new(Effect::Seq(vec![
                    Effect::Move {
                        what: target_filtered(R::Creature.from_your_graveyard()),
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                    Effect::Move {
                        what: Selector::TargetFiltered {
                            slot: 1,
                            filter: R::PermanentCard.and(R::Creature.negate()).from_your_graveyard(),
                        },
                        to: ZoneDest::Hand(PlayerRef::You),
                    },
                ])),
            },
        )
    }
}

/// Shell Shield — {U} instant. Kicker {1}. Target creature you control gets +0/+3, and hexproof if
/// kicked.
pub fn shell_shield() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1)]))],
        ..card(
            "Shell Shield",
            cost(&[u()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(yours(R::Creature)), Value::ZERO, 3),
                Effect::If {
                    cond: Predicate::SpellWasKicked,
                    then: Box::new(grant_eot(Selector::Target(0), Keyword::Hexproof)),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        )
    }
}

/// Ravaging Blaze — {X}{R}{R} instant. X damage to target creature. Spell mastery — X to its
/// controller too.
pub fn ravaging_blaze() -> CardDefinition {
    card(
        "Ravaging Blaze",
        cost(&[x(), r(), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature),
                amount: Value::XFromCost,
            },
            Effect::If {
                cond: spell_mastery(),
                then: Box::new(Effect::DealDamage {
                    to: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))),
                    amount: Value::XFromCost,
                }),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// You Come to the Gnoll Camp — {1}{R} instant. Up to two target creatures can't block, or target
/// creature gets +3/+1.
pub fn you_come_to_the_gnoll_camp() -> CardDefinition {
    card(
        "You Come to the Gnoll Camp",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            Effect::ApplyToTargets {
                max_targets: 2,
                min_targets: 0,
                filter: R::Creature,
                effect: Box::new(grant_eot(Selector::Target(0), Keyword::CantBlock)),
            },
            pump(target_filtered(R::Creature), Value::Const(3), 1),
        ]),
    )
}

/// Piracy Charm — {U} instant. Islandwalk, +2/-1, or target player discards a card.
pub fn piracy_charm() -> CardDefinition {
    card(
        "Piracy Charm",
        cost(&[u()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            grant_eot(target_filtered(R::Creature), Keyword::Landwalk(LandType::Island)),
            pump(target_filtered(R::Creature), Value::Const(2), -1),
            Effect::Discard {
                who: target_filtered(R::Player),
                amount: Value::ONE,
                random: false,
            },
        ]),
    )
}

/// Celestial Flare — {W}{W} instant. Target player sacrifices an attacking or blocking creature.
pub fn celestial_flare() -> CardDefinition {
    card(
        "Celestial Flare",
        cost(&[w(), w()]),
        CardType::Instant,
        Effect::Sacrifice {
            who: target_filtered(R::Player),
            count: Value::ONE,
            filter: R::Creature.and(R::IsAttacking.or(R::IsBlocking)),
        },
    )
}

/// Predatory Rampage — {3}{G}{G} sorcery. Your creatures get +3/+3; your opponents' creatures block
/// this turn if able.
pub fn predatory_rampage() -> CardDefinition {
    card(
        "Predatory Rampage",
        cost(&[generic(3), g(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            pump(each(yours(R::Creature)), Value::Const(3), 3),
            // A rule for the turn: later arrivals too (ruling).
            Effect::GrantKeywordToMatchingThisTurn {
                filter: R::Creature.and(R::ControlledByOpponent),
                keyword: Keyword::MustBlock,
            },
        ]),
    )
}

/// Fertilid's Favor — {3}{G} instant. Target player fetches a basic land tapped; two +1/+1 counters
/// on up to one target artifact or creature.
pub fn fertilids_favor() -> CardDefinition {
    card(
        "Fertilid's Favor",
        cost(&[generic(3), g()]),
        CardType::Instant,
        Effect::OptionalTargets {
            min: 1,
            body: Box::new(Effect::Seq(vec![
                Effect::TargetPlayerThen {
                    filter: R::Player,
                    then: Box::new(Effect::Search {
                        who: PlayerRef::Target(0),
                        filter: R::IsBasicLand,
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::Target(0),
                            tapped: true,
                        },
                    }),
                },
                counters(
                    Selector::TargetFiltered {
                        slot: 1,
                        filter: R::Artifact.or(R::Creature),
                    },
                    2,
                ),
            ])),
        },
    )
}

/// Rattleblaze Scarecrow — {6} 5/3. Persist beside a black creature, haste beside a red one.
pub fn rattleblaze_scarecrow() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        static_abilities: vec![
            static_ab(
                "This creature has persist as long as you control a black creature.",
                StaticEffect::WhileCondition {
                    condition: Predicate::SelectorExists(each(yours(R::Creature.and(R::HasColor(Color::Black))))),
                    inner: Box::new(StaticEffect::GrantKeyword {
                        applies_to: Selector::This,
                        keyword: Keyword::Persist,
                    }),
                },
            ),
            static_ab(
                "This creature has haste as long as you control a red creature.",
                StaticEffect::WhileCondition {
                    condition: Predicate::SelectorExists(each(yours(R::Creature.and(R::HasColor(Color::Red))))),
                    inner: Box::new(StaticEffect::GrantKeyword {
                        applies_to: Selector::This,
                        keyword: Keyword::Haste,
                    }),
                },
            ),
        ],
        ..creature(
            "Rattleblaze Scarecrow",
            cost(&[generic(6)]),
            vec![CreatureType::Scarecrow],
            5,
            3,
        )
    }
}

/// Liege of the Pit — {5}{B}{B}{B} 7/7. Flying, trample. Your upkeep: sacrifice another creature,
/// or it deals 7 damage to you. Morph {B}{B}{B}{B}.
pub fn liege_of_the_pit() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::Trample,
            Keyword::Morph(cost(&[b(), b(), b(), b()])),
        ],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::If {
                cond: Predicate::SelectorExists(each(yours(R::Creature.and(R::OtherThanSource)))),
                then: Box::new(Effect::Sacrifice {
                    who: Selector::You,
                    count: Value::ONE,
                    filter: R::Creature.and(R::OtherThanSource),
                }),
                else_: Box::new(Effect::DealDamage {
                    to: Selector::You,
                    amount: Value::Const(7),
                }),
            },
        }],
        ..creature(
            "Liege of the Pit",
            cost(&[generic(5), b(), b(), b()]),
            vec![CreatureType::Demon],
            7,
            7,
        )
    }
}

/// Sage of Epityr — {U} 1/1. ETB: rearrange your top four cards.
pub fn sage_of_epityr() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::RearrangeTop {
            who: PlayerRef::You,
            amount: Value::Const(4),
        })],
        ..creature(
            "Sage of Epityr",
            cost(&[u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Swarm Shambler — {G} 0/0. Enters with a +1/+1 counter. Your creature with one is targeted by an
/// opponent's spell: a 1/1 green Insect. {1}, {T}: a +1/+1 counter.
pub fn swarm_shambler() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::ONE)),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::YourPermanentTargetedByOpponent)
                .with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature.and(R::WithCounter(CounterType::PlusOnePlusOne)),
                })
                .caused_by(R::IsSpellOnStack),
            effect: mint(
                Value::ONE,
                token("Insect", 1, 1, vec![Color::Green], vec![CreatureType::Insect]),
            ),
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            effect: counters(Selector::This, 1),
            ..Default::default()
        }],
        ..creature(
            "Swarm Shambler",
            cost(&[g()]),
            vec![CreatureType::Fungus, CreatureType::Beast],
            0,
            0,
        )
    }
}

/// Augur of Skulls — {1}{B} 1/1. {1}{B}: regenerate. Sacrifice, only during your upkeep: target
/// player discards two.
pub fn augur_of_skulls() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(1), b()]),
                effect: Effect::Regenerate { what: Selector::This },
                ..Default::default()
            },
            ActivatedAbility {
                sac_cost: true,
                condition: Some(Predicate::All(vec![
                    Predicate::IsTurnOf(PlayerRef::You),
                    Predicate::CurrentStepIs(TurnStep::Upkeep),
                ])),
                effect: Effect::Discard {
                    who: target_filtered(R::Player),
                    amount: Value::Const(2),
                    random: false,
                },
                ..Default::default()
            },
        ],
        ..creature(
            "Augur of Skulls",
            cost(&[generic(1), b()]),
            vec![CreatureType::Skeleton, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Wildfire Elemental — {2}{R}{R} 3/3. An opponent is dealt noncombat damage: your creatures get
/// +1/+0.
pub fn wildfire_elemental() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PlayerDealtNoncombatDamage, EventScope::OpponentControl),
            effect: pump(each(yours(R::Creature)), Value::ONE, 0),
        }],
        ..creature(
            "Wildfire Elemental",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Elemental],
            3,
            3,
        )
    }
}

/// Mistford River Turtle — {3}{U} 1/5. Attacks: another target attacking non-Human creature can't
/// be blocked.
pub fn mistford_river_turtle() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(grant_eot(
            target_filtered(
                R::Creature
                    .and(R::IsAttacking)
                    .and(R::HasCreatureType(CreatureType::Human).negate())
                    .and(R::OtherThanSource),
            ),
            Keyword::Unblockable,
        ))],
        ..creature(
            "Mistford River Turtle",
            cost(&[generic(3), u()]),
            vec![CreatureType::Turtle],
            1,
            5,
        )
    }
}

/// Morkrut Necropod — {5}{B} 7/7. Menace. Attacks or blocks: sacrifice another creature or land.
pub fn morkrut_necropod() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![
            on_attack(Effect::Sacrifice {
                who: Selector::You,
                count: Value::ONE,
                filter: R::Creature.or(R::Land).and(R::OtherThanSource),
            }),
            blocks(Effect::Sacrifice {
                who: Selector::You,
                count: Value::ONE,
                filter: R::Creature.or(R::Land).and(R::OtherThanSource),
            }),
        ],
        ..creature(
            "Morkrut Necropod",
            cost(&[generic(5), b()]),
            vec![CreatureType::Slug, CreatureType::Horror],
            7,
            7,
        )
    }
}

/// Mistfire Adept — {3}{U} 3/3. Prowess. Casting a noncreature spell: target creature gains flying.
pub fn mistfire_adept() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: grant_eot(target_filtered(R::Creature), Keyword::Flying),
        }],
        ..creature(
            "Mistfire Adept",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Monk],
            3,
            3,
        )
    }
}

/// Kulrath Zealot — {5}{R} 6/5. ETB: exile your top card; playable until the end of your next turn.
/// Basic landcycling {1}{R}.
pub fn kulrath_zealot() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Typecycling(Box::new((
            cost(&[generic(1), r()]),
            R::IsBasicLand,
        )))],
        triggered_abilities: vec![etb(Effect::ExileTopAndGrantMayPlay {
            who: PlayerRef::You,
            count: Value::ONE,
            duration: MayPlayDuration::EndOfControllersNextTurn,
            pay_any_color: false,
            max_mana_value: None,
            pay_own_cost: true,
            uncast_penalty: None,
        })],
        ..creature(
            "Kulrath Zealot",
            cost(&[generic(5), r()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            6,
            5,
        )
    }
}

/// Warchanter Skald — {2}{W} 2/3. Becomes tapped while enchanted or equipped: a 2/1 red Dwarf
/// Berserker.
pub fn warchanter_skald() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(TriggeredAbility {
            event: EventSpec::new(EventKind::Tapped, EventScope::SelfSource).with_filter(Predicate::EntityMatches {
                what: Selector::This,
                filter: R::IsEnchanted.or(R::IsEquipped),
            }),
            effect: mint(
                Value::ONE,
                token(
                    "Dwarf Berserker",
                    2,
                    1,
                    vec![Color::Red],
                    vec![CreatureType::Dwarf, CreatureType::Berserker],
                ),
            ),
        })],
        ..creature(
            "Warchanter Skald",
            cost(&[generic(2), w()]),
            vec![CreatureType::Dwarf, CreatureType::Cleric],
            2,
            3,
        )
    }
}
