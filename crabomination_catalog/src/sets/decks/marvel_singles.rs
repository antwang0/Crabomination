//! Marvel (MSH / MSC) and Hobbit (HOB) — the last Commander-legal cards of the
//! three sets (`set_gaps.py msh msc hob`). Tests in
//! `tests/recent_b/oracle_refresh.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EquipBonus, EventKind, EventScope, EventSpec, Keyword, SelectionRequirement as R, Selector, StaticAbility,
    Subtypes, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{etb, on_attack, target_any, target_filtered};
use crate::effect::{Duration, Effect, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};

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

fn artifact_creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    let mut c = creature(name, mana, types, p, t);
    c.card_types.insert(0, CardType::Artifact);
    c
}

fn vehicle(name: &'static str, mana: ManaCost, crew: u32, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Crew(crew)],
        ..creature(name, mana, vec![], p, t)
    }
}

fn spell(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition { name, cost: mana, card_types: vec![kind], effect, ..Default::default() }
}

fn aura(name: &'static str, mana: ManaCost, enchant: R, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        equipped_bonus: Some(bonus),
        ..spell(
            name,
            mana,
            CardType::Enchantment,
            Effect::Attach { what: Selector::This, to: target_filtered(enchant) },
        )
    }
}

fn token(name: &str, colors: Vec<Color>, types: Vec<CreatureType>) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        ..Default::default()
    }
}

fn mint(definition: TokenDefinition) -> Effect {
    Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(definition) }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        duration: Duration::EndOfTurn,
    }
}

fn counters(what: Selector, amount: Value) -> Effect {
    Effect::AddCounter { what, kind: CounterType::PlusOnePlusOne, amount }
}

fn burn(name: &'static str, mana: ManaCost, n: i32) -> CardDefinition {
    spell(
        name,
        mana,
        CardType::Instant,
        Effect::DealDamage { to: target_filtered(R::Creature), amount: Value::Const(n) },
    )
}

// ── Enchantments ────────────────────────────────────────────────────────────

/// Alien Invasion — {1}{R}{R}{G}. Your combat: a 1/1 hasty Alien that must
/// attack, with a +1/+1 counter per invasion counter here; then one more here.
pub fn alien_invasion() -> CardDefinition {
    let alien = TokenDefinition {
        keywords: vec![Keyword::Haste, Keyword::MustAttack],
        ..token("Alien", vec![Color::Red], vec![CreatureType::Alien])
    };
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
            effect: Effect::Seq(vec![
                mint(alien),
                counters(
                    Selector::LastCreatedToken,
                    Value::CountersOn { what: Arc::new(Selector::This), kind: CounterType::Invasion },
                ),
                Effect::AddCounter { what: Selector::This, kind: CounterType::Invasion, amount: Value::ONE },
            ]),
        }],
        ..spell("Alien Invasion", cost(&[generic(1), r(), r(), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Origin of the Hulk — {2}{G} Saga. I — a 1/1 green and white Citizen. II —
/// two +1/+1 counters on target creature you control. III — +3/+3 and trample.
pub fn origin_of_the_hulk() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Saga], ..Default::default() },
        saga_chapters: vec![
            (1, mint(token("Citizen", vec![Color::Green, Color::White], vec![CreatureType::Citizen]))),
            (2, counters(target_filtered(yours(R::Creature)), Value::Const(2))),
            (
                3,
                Effect::Seq(vec![
                    pump(target_filtered(yours(R::Creature)), 3, 3),
                    Effect::GrantKeyword {
                        what: Selector::Target(0),
                        keyword: Keyword::Trample,
                        duration: Duration::EndOfTurn,
                    },
                ]),
            ),
        ],
        ..spell("Origin of the Hulk", cost(&[generic(2), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Eagle's Rescue — {2}{W/U}{W/U} Aura: +2/+2 and flying. {2}{W/U}{W/U},
/// sorcery speed: return it from your graveyard attached to target creature
/// you control with power 1 or less.
pub fn eagles_rescue() -> CardDefinition {
    let wu = || hybrid(Color::White, Color::Blue);
    let mana = || cost(&[generic(2), wu(), wu()]);
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: mana(),
            from_graveyard: true,
            sorcery_speed: true,
            effect: Effect::ReturnSelfAttachedTo { host: target_filtered(yours(R::Creature).and(R::PowerAtMost(1))) },
            ..Default::default()
        }],
        ..aura(
            "Eagle's Rescue",
            mana(),
            R::Creature,
            EquipBonus { power: 2, toughness: 2, keywords: vec![Keyword::Flying], ..Default::default() },
        )
    }
}

/// Secure Detention — {3}{W} Aura for an artifact or creature: it can't attack
/// or block and its activated abilities can't be activated. ETB: a 1/1 Soldier.
pub fn secure_detention() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(token("Soldier", vec![Color::White], vec![CreatureType::Soldier])))],
        ..aura(
            "Secure Detention",
            cost(&[generic(3), w()]),
            R::Artifact.or(R::Creature),
            EquipBonus {
                keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
                ..Default::default()
            },
        )
    }
}

// ── Sorceries and instants ──────────────────────────────────────────────────

/// Worlds Within Worlds — {5}{G}{U} sorcery. Exile all creatures; each player
/// may put any number of creature cards from hand onto the battlefield; then
/// the exiled cards go to their owners' hands. Exiles itself.
pub fn worlds_within_worlds() -> CardDefinition {
    CardDefinition {
        exile_on_resolve: true,
        ..spell(
            "Worlds Within Worlds",
            cost(&[generic(5), g(), u()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::ExileWithSource { what: Selector::EachPermanent(R::Creature) },
                Effect::EachPlayerDoes {
                    who: PlayerRef::EachPlayer,
                    body: Box::new(Effect::PutFromHandOntoBattlefield {
                        who: PlayerRef::You,
                        filter: R::Creature,
                        count: Value::Const(i32::MAX),
                        tapped: false,
                        haste: false,
                        sacrifice_eot: false,
                        return_eot: false,
                        then: None,
                    }),
                },
                Effect::Move { what: Selector::CardExiledWithSource, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
            ]),
        )
    }
}

/// Truck Toss — {2}{R}{R} instant, {2} less if you control a Vehicle: 4 damage
/// to any target.
pub fn truck_toss() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "This spell costs {2} less to cast if you control a Vehicle.",
            effect: StaticEffect::SelfCostReducedIfPredicate {
                amount: 2,
                condition: Predicate::SelectorExists(Selector::EachPermanent(yours(R::HasArtifactSubtype(
                    ArtifactSubtype::Vehicle,
                )))),
            },
        }],
        ..spell(
            "Truck Toss",
            cost(&[generic(2), r(), r()]),
            CardType::Instant,
            Effect::DealDamage { to: target_any(), amount: Value::Const(4) },
        )
    }
}

/// Ultimate Alliance — {W} instant: damage to target creature equal to the
/// creatures you control.
pub fn ultimate_alliance() -> CardDefinition {
    spell(
        "Ultimate Alliance",
        cost(&[w()]),
        CardType::Instant,
        Effect::DealDamage {
            to: target_filtered(R::Creature),
            amount: Value::CountOf(Arc::new(Selector::EachPermanent(yours(R::Creature)))),
        },
    )
}

/// Concentrated Fire — {3}{R} instant: 5 damage to target creature.
pub fn concentrated_fire() -> CardDefinition {
    burn("Concentrated Fire", cost(&[generic(3), r()]), 5)
}

/// Marvelous Melee — {4}{R} instant: 6 damage to target creature. Basic
/// landcycling {2}.
pub fn marvelous_melee() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Typecycling(Box::new((cost(&[generic(2)]), R::IsBasicLand)))],
        ..burn("Marvelous Melee", cost(&[generic(4), r()]), 6)
    }
}

/// Inspired Fire — {3}{R} instant, {1} less per card you've drawn this turn: 4
/// damage to target creature.
pub fn inspired_fire() -> CardDefinition {
    CardDefinition {
        self_cost_reduction_per_cards_drawn: true,
        ..burn("Inspired Fire", cost(&[generic(3), r()]), 4)
    }
}

// ── Artifacts and creatures ─────────────────────────────────────────────────

/// Captain America's Motorcycle — {1}{R} 3/1 Vehicle with flash, crew 1. ETB:
/// target creature or Vehicle gets +2/+0.
pub fn captain_americas_motorcycle() -> CardDefinition {
    let mut c = vehicle("Captain America's Motorcycle", cost(&[generic(1), r()]), 1, 3, 1);
    c.keywords.insert(0, Keyword::Flash);
    c.triggered_abilities = vec![etb(pump(
        target_filtered(R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)).and(R::Permanent)),
        2,
        0,
    ))];
    c
}

/// Big Wheel — {2}{R} 4/4 trample Vehicle, crew 2. ETB: you may discard a card
/// to draw a card.
pub fn big_wheel() -> CardDefinition {
    let mut c = vehicle("Big Wheel", cost(&[generic(2), r()]), 2, 4, 4);
    c.keywords.insert(0, Keyword::Trample);
    c.triggered_abilities = vec![etb(Effect::MayDiscard {
        description: "Discard a card to draw a card?".into(),
        count: Value::ONE,
        then: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
        else_: None,
    })];
    c
}

/// Voracious Brood — {2}{G} 1/1. Enters with a +1/+1 counter per creature card
/// in your graveyard, and gets one per creature card put there.
pub fn voracious_brood() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: R::Creature },
        )),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PutIntoGraveyard, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature })
                .once_per_batch(),
            effect: Effect::WithTriggerBatch {
                ids: vec![],
                body: Box::new(counters(Selector::This, Value::CountOf(Arc::new(Selector::BoundTriggerBatch)))),
            },
        }],
        ..creature(
            "Voracious Brood",
            cost(&[generic(2), g()]),
            vec![CreatureType::Alien, CreatureType::Insect],
            1,
            1,
        )
    }
}

/// Wakandan Drone Flock — {3}{W} 3/3 flying artifact creature. ETB: scry 2.
pub fn wakandan_drone_flock() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Scry { who: PlayerRef::You, amount: Value::Const(2) })],
        ..artifact_creature("Wakandan Drone Flock", cost(&[generic(3), w()]), vec![CreatureType::Robot], 3, 3)
    }
}

/// Virtuous Variant — {2}{W} 1/2 flying. ETB: a +1/+1 counter on target
/// creature you control.
pub fn virtuous_variant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(counters(target_filtered(yours(R::Creature)), Value::ONE))],
        ..creature(
            "Virtuous Variant",
            cost(&[generic(2), w()]),
            vec![CreatureType::Spider, CreatureType::Human, CreatureType::Hero],
            1,
            2,
        )
    }
}

/// Ant-Man's Air Force — {1}{U} 2/1 flying. Attacks: up to one target creature
/// gets -1/-0.
pub fn ant_mans_air_force() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(Effect::OptionalTargets {
            min: 0,
            body: Box::new(pump(target_filtered(R::Creature), -1, 0)),
        })],
        ..creature("Ant-Man's Air Force", cost(&[generic(1), u()]), vec![CreatureType::Insect], 2, 1)
    }
}

/// Shipwreck Patrol — {3}{U} 3/3. ETB: tap target creature an opponent
/// controls and put a stun counter on it.
pub fn shipwreck_patrol() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Tap { what: target_filtered(R::Creature.and(R::ControlledByOpponent)) },
            Effect::AddCounter { what: Selector::Target(0), kind: CounterType::Stun, amount: Value::ONE },
        ]))],
        ..creature(
            "Shipwreck Patrol",
            cost(&[generic(3), u()]),
            vec![CreatureType::Merfolk, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Virtual Assistant — {1}{U} 3/3 defender artifact creature. Casting a spell
/// using teamwork makes a 1/1 flying Robot Hero artifact creature.
pub fn virtual_assistant() -> CardDefinition {
    let robot = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying],
        ..token("Robot Hero", vec![], vec![CreatureType::Robot, CreatureType::Hero])
    };
    CardDefinition {
        keywords: vec![Keyword::Defender],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::CastSpellUsedTeamwork),
            effect: mint(robot),
        }],
        ..artifact_creature(
            "Virtual Assistant",
            cost(&[generic(1), u()]),
            vec![CreatureType::Illusion, CreatureType::Advisor],
            3,
            3,
        )
    }
}

/// Glamorous Grapplers — {3}{B} 3/3 menace.
pub fn glamorous_grapplers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        ..creature(
            "Glamorous Grapplers",
            cost(&[generic(3), b()]),
            vec![CreatureType::Human, CreatureType::Performer, CreatureType::Villain],
            3,
            3,
        )
    }
}
