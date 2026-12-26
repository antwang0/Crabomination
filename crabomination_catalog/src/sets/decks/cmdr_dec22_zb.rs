//! EDHREC-ranked Commander cards no list had yet (ranks 16,000-29,400).
//! Tests in `tests/recent_b/cmdr_dec22_zb.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, BattleSubtype, CardDefinition, CardType, CounterType, CreatureType,
    CumulativeUpkeepCost, EventKind, EventScope, EventSpec, Keyword, SelectionRequirement as R, Selector,
    StaticAbility, Subtypes, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{embalm, etb, eternalize, may_once_each_turn, on_dies, target_any, target_filtered};
use crate::effect::{Duration, Effect, Predicate, PlayerRef, StaticEffect, Value};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition { name, cost: mana, card_types: vec![kind], effect, ..Default::default() }
}

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        power: p,
        toughness: t,
        ..card(name, mana, CardType::Creature, Effect::Noop)
    }
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn mine() -> R {
    R::Creature.and(R::ControlledByYou)
}

fn upkeep(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::ActivePlayer),
        effect,
    }
}

/// "Target [spell] that targets you."
fn spell_at_you() -> Selector {
    target_filtered(
        R::IsSpellOnStack
            .and(R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)))
            .and(R::SpellTargetsMatching(Arc::new(R::Player.and(R::ControlledByYou)))),
    )
}

/// Risen Executioner — {2}{B}{B} 4/3 that can't block; other Zombies +1/+1.
/// Castable from the graveyard for {1} more per other creature card there.
pub fn risen_executioner() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        static_abilities: vec![
            StaticAbility {
                description: "Other Zombie creatures you control get +1/+1.",
                effect: StaticEffect::PumpPT {
                    applies_to: each(R::HasCreatureType(CreatureType::Zombie).and(mine()).and(R::OtherThanSource)),
                    power: 1,
                    toughness: 1,
                },
            },
            StaticAbility {
                description: "You may cast this creature from your graveyard if you pay {1} more to cast it for each other creature card in your graveyard.",
                effect: StaticEffect::CastSelfFromGraveyardForMore {
                    extra: Value::count(Selector::CardsInZone {
                        who: PlayerRef::You,
                        zone: crate::card::Zone::Graveyard,
                        filter: R::Creature.and(R::OtherThanSource),
                    }),
                },
            },
        ],
        ..creature(
            "Risen Executioner",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Zombie, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Burn at the Stake — {2}{R}{R}{R} sorcery. Tap any number of your creatures: three damage for each.
pub fn burn_at_the_stake() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::TapAnyNumber { filter: R::Creature }],
        ..card(
            "Burn at the Stake",
            cost(&[generic(2), r(), r(), r()]),
            CardType::Sorcery,
            Effect::DealDamage {
                to: target_any(),
                amount: Value::Times(Arc::new(Value::Const(3)), Arc::new(Value::XFromCost)),
            },
        )
    }
}

/// Eerie Interference — {2}{W} instant. No damage from creatures to you or your creatures this turn.
pub fn eerie_interference() -> CardDefinition {
    let to = vec![Selector::You, each(mine())];
    let effect = Effect::PreventAllDamageByCreaturesThisTurn { to, gain_life: false, attacking: false };
    card("Eerie Interference", cost(&[generic(2), w()]), CardType::Instant, effect)
}

/// Chameleon Blur — {3}{G} instant. No damage from creatures to players this turn.
pub fn chameleon_blur() -> CardDefinition {
    let to = vec![Selector::Player(PlayerRef::EachPlayer)];
    let effect = Effect::PreventAllDamageByCreaturesThisTurn { to, gain_life: false, attacking: false };
    card("Chameleon Blur", cost(&[generic(3), g()]), CardType::Instant, effect)
}

/// Forfend — {1}{W} instant. No damage to creatures this turn.
pub fn forfend() -> CardDefinition {
    let effect = Effect::PreventAllDamageThisTurn { target: each(R::Creature), redirect_to: None };
    card("Forfend", cost(&[generic(1), w()]), CardType::Instant, effect)
}

/// Vexing Sphinx — {1}{U}{U} 4/4 flier. Cumulative upkeep: discard a card. Dies: a card per age counter.
pub fn vexing_sphinx() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Discard(1))],
        triggered_abilities: vec![on_dies(Effect::Draw {
            who: Selector::You,
            amount: Value::CountersOn { what: Arc::new(Selector::This), kind: CounterType::Age },
        })],
        ..creature("Vexing Sphinx", cost(&[generic(1), u(), u()]), vec![CreatureType::Sphinx], 4, 4)
    }
}

/// Brain Gorgers — {3}{B} 4/2. Cast: any player may sacrifice a creature to counter it. Madness {1}{B}.
pub fn brain_gorgers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Madness(cost(&[generic(1), b()]))],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::SelfSource),
            effect: Effect::AnyPlayerMayAccept {
                who: PlayerRef::EachPlayer,
                prompt: "Sacrifice a creature to counter Brain Gorgers?".into(),
                accepted: Box::new(Effect::If {
                    cond: Predicate::SelectorExists(Selector::ControlledBy {
                        who: PlayerRef::AcceptingPlayer,
                        filter: R::Creature,
                    }),
                    then: Box::new(Effect::Seq(vec![
                        Effect::Sacrifice {
                            who: Selector::Player(PlayerRef::AcceptingPlayer),
                            count: Value::ONE,
                            filter: R::Creature,
                        },
                        Effect::CounterSpell { what: Selector::TriggerSource },
                    ])),
                    else_: Box::new(Effect::Noop),
                }),
                otherwise: Box::new(Effect::Noop),
            },
        }],
        ..creature("Brain Gorgers", cost(&[generic(3), b()]), vec![CreatureType::Zombie], 4, 2)
    }
}

/// Innocent Traveler // Malicious Invader — {2}{B}{B} 1/3. Your upkeep: unless an opponent sacrifices a creature,
/// it becomes a 3/3 flier, +2/+0 while an opponent controls a Human.
pub fn innocent_traveler() -> CardDefinition {
    let invader = CardDefinition {
        keywords: vec![Keyword::Flying],
        color_indicator: vec![Color::Black],
        static_abilities: vec![StaticAbility {
            description: "This creature gets +2/+0 as long as an opponent controls a Human.",
            effect: StaticEffect::PumpSelfIf {
                condition: Predicate::SelectorExists(each(
                    R::HasCreatureType(CreatureType::Human).and(R::ControlledByOpponent),
                )),
                power: 2,
                toughness: 0,
                keywords: vec![],
            },
        }],
        ..creature("Malicious Invader", ManaCost::default(), vec![CreatureType::Vampire], 3, 3)
    };
    CardDefinition {
        triggered_abilities: vec![upkeep(Effect::PlayersMayAccept {
            who: PlayerRef::EachOpponent,
            description: "Sacrifice a creature to keep Innocent Traveler innocent?".into(),
            on_accept: Box::new(Effect::Sacrifice {
                who: Selector::Player(PlayerRef::Target(0)),
                count: Value::ONE,
                filter: R::Creature,
            }),
            if_any: Box::new(Effect::Noop),
            otherwise: Box::new(Effect::Transform { what: Selector::This }),
        })],
        back_face: Some(Box::new(invader)),
        ..creature("Innocent Traveler", cost(&[generic(2), b(), b()]), vec![CreatureType::Human], 1, 3)
    }
}

/// Herald of Anafenza — {W} 1/2. Outlast {2}{W}; whenever you activate it, a 1/1 white Warrior.
pub fn herald_of_anafenza() -> CardDefinition {
    let warrior = TokenDefinition {
        name: "Warrior".into(),
        power: 1,
        toughness: 1,
        colors: vec![Color::White],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Warrior], ..Default::default() },
        ..Default::default()
    };
    CardDefinition {
        activated_abilities: vec![crate::effect::shortcut::outlast(cost(&[generic(2), w()]))],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::AbilityActivatedWith(crate::effect::ActivationTrait::Outlast),
                EventScope::SelfSource,
            ),
            effect: Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(warrior) },
        }],
        ..creature("Herald of Anafenza", cost(&[w()]), vec![CreatureType::Human, CreatureType::Soldier], 1, 2)
    }
}

/// Defiant Greatmaw — {2}{G} 4/5. Enters: two -1/-1 counters on a creature of yours. Whenever you put any on
/// it, one comes off another.
pub fn defiant_greatmaw() -> CardDefinition {
    let kind = CounterType::MinusOneMinusOne;
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::AddCounter { what: target_filtered(mine()), kind, amount: Value::Const(2) }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::CounterAdded(kind), EventScope::YouPutCounters)
                    .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::IsSource }),
                effect: Effect::RemoveCounter {
                    what: target_filtered(mine().and(R::OtherThanSource)),
                    kind,
                    amount: Value::ONE,
                },
            },
        ],
        ..creature("Defiant Greatmaw", cost(&[generic(2), g()]), vec![CreatureType::Hippo], 4, 5)
    }
}

/// Invasion of Kylem // Valor's Reach Tag Team — {2}{R}{W} Siege, defense 5. Up to two creatures get +2/+0,
/// vigilance and haste. Defeated: two 3/2 Warriors that grow attacking alongside another token.
pub fn invasion_of_kylem() -> CardDefinition {
    let attacking_tokens = each(mine().and(R::IsToken).and(R::IsAttacking));
    let warrior = TokenDefinition {
        name: "Warrior".into(),
        power: 3,
        toughness: 2,
        colors: vec![Color::Red, Color::White],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Warrior], ..Default::default() },
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource)
                .with_filter(Predicate::SelectorCountAtLeast { sel: attacking_tokens, n: Value::Const(2) }),
            effect: Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
        }],
        ..Default::default()
    };
    let pump = |keyword| Effect::GrantKeyword { what: Selector::Target(0), keyword, duration: Duration::EndOfTurn };
    CardDefinition {
        subtypes: Subtypes { battle_subtypes: vec![BattleSubtype::Siege], ..Default::default() },
        defense: 5,
        triggered_abilities: vec![etb(Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 0,
            filter: R::Creature,
            effect: Box::new(Effect::Seq(vec![
                Effect::PumpPT {
                    what: Selector::Target(0),
                    power: Value::Const(2),
                    toughness: Value::ZERO,
                    duration: Duration::EndOfTurn,
                },
                pump(Keyword::Vigilance),
                pump(Keyword::Haste),
            ])),
        })],
        back_face: Some(Box::new(CardDefinition {
            color_indicator: vec![Color::Red, Color::White],
            ..card(
                "Valor's Reach Tag Team",
                ManaCost::default(),
                CardType::Sorcery,
                Effect::CreateToken { who: PlayerRef::You, count: Value::Const(2), definition: Arc::new(warrior) },
            )
        })),
        ..card("Invasion of Kylem", cost(&[generic(2), r(), w()]), CardType::Battle, Effect::Noop)
    }
}

/// Psychic Rebuttal — {1}{U} instant. Counter an instant or sorcery aimed at you; spell mastery: you may copy it.
pub fn psychic_rebuttal() -> CardDefinition {
    let mastery = Predicate::ValueAtLeast(
        Value::count(Selector::CardsInZone {
            who: PlayerRef::You,
            zone: crate::card::Zone::Graveyard,
            filter: R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)),
        }),
        Value::Const(2),
    );
    card(
        "Psychic Rebuttal",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterSpell { what: spell_at_you() },
            Effect::If {
                // "The spell countered this way": one that can't be stays on the stack.
                cond: Predicate::All(vec![
                    mastery,
                    Predicate::Not(Box::new(Predicate::EntityMatches {
                        what: Selector::Target(0),
                        filter: R::IsSpellOnStack,
                    })),
                ]),
                then: Box::new(Effect::MayDo {
                    description: "Copy the countered spell?".into(),
                    body: Box::new(Effect::CopySpellMayChooseTargets { what: Selector::Target(0), count: Value::ONE }),
                }),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Mirror Sheen — {1}{U/R}{U/R} enchantment. The same again: copy an instant or sorcery aimed at you.
pub fn mirror_sheen() -> CardDefinition {
    let price = || cost(&[generic(1), hybrid(Color::Blue, Color::Red), hybrid(Color::Blue, Color::Red)]);
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: price(),
            effect: Effect::CopySpellMayChooseTargets { what: spell_at_you(), count: Value::ONE },
            ..Default::default()
        }],
        ..card("Mirror Sheen", price(), CardType::Enchantment, Effect::Noop)
    }
}

/// Corruption of Towashi — {4}{U} enchantment. Enters: incubate 4. Once each turn, a card as a permanent of
/// yours transforms or enters transformed.
pub fn corruption_of_towashi() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Incubate { who: PlayerRef::You, amount: Value::Const(4) }),
            may_once_each_turn(
                EventSpec::new(EventKind::Transformed, EventScope::YourControl),
                "Draw a card?",
                Effect::Draw { who: Selector::You, amount: Value::ONE },
            ),
            may_once_each_turn(
                EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::IsTransformed,
                }),
                "Draw a card?",
                Effect::Draw { who: Selector::You, amount: Value::ONE },
            ),
        ],
        ..card("Corruption of Towashi", cost(&[generic(4), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Labyrinth Guardian — {1}{U} 2/3 Illusion, sacrificed when a spell targets it. Embalm {3}{U}.
pub fn labyrinth_guardian() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::SelfSource).caused_by(R::IsSpellOnStack),
            effect: Effect::SacrificeSource,
        }],
        activated_abilities: vec![embalm(cost(&[generic(3), u()]))],
        ..creature(
            "Labyrinth Guardian",
            cost(&[generic(1), u()]),
            vec![CreatureType::Illusion, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// Resilient Khenra — {1}{G} 2/2. Enters: a creature gets +X/+X, X this one's power. Eternalize {4}{G}{G}.
pub fn resilient_khenra() -> CardDefinition {
    let x = || Value::NonNeg(Arc::new(Value::PowerOf(Arc::new(Selector::This))));
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Give the creature +X/+X?".into(),
            body: Box::new(Effect::PumpPT {
                what: target_filtered(R::Creature),
                power: x(),
                toughness: x(),
                duration: Duration::EndOfTurn,
            }),
        })],
        activated_abilities: vec![eternalize(cost(&[generic(4), g(), g()]))],
        ..creature(
            "Resilient Khenra",
            cost(&[generic(1), g()]),
            vec![CreatureType::Jackal, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Hail Storm — {1}{G}{G} instant. 2 damage to each attacker, 1 to you and each creature you control.
pub fn hail_storm() -> CardDefinition {
    let hit = |to, n| Effect::DealDamage { to, amount: Value::Const(n) };
    card(
        "Hail Storm",
        cost(&[generic(1), g(), g()]),
        CardType::Instant,
        Effect::Seq(vec![hit(each(R::Creature.and(R::IsAttacking)), 2), hit(Selector::You, 1), hit(each(mine()), 1)]),
    )
}
