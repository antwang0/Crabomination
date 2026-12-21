//! Star Trek (TRK / TRC) cards the oracle cache lacked until the 2026-12-21
//! refresh: the last three Planet duals, Borg bodies and removal for the
//! artifact-creature and landfall decks. Tests in `tests/recent_b/trek_singles8.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EventKind, EventScope, EventSpec, Keyword, LandType, SelectionRequirement as R, Selector, Subtypes,
    TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{etb, on_dies, target_any, target_filtered};
use crate::effect::{Effect, PlayerRef, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

/// The "enters tapped, gain 1 life" Planet dual.
fn planet(name: &'static str, a: Color, b: Color) -> CardDefinition {
    let mut d = crate::sets::tapland_untyped(name, a, b, crate::sets::etb_gain_one());
    d.subtypes.land_types.push(LandType::Planet);
    d
}

fn borg(name: &'static str, mana: ManaCost, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Borg], ..Default::default() },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn artifact_token(name: &'static str, kind: CreatureType, size: i32) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::ONE,
        definition: Arc::new(TokenDefinition {
            name: name.into(),
            power: size,
            toughness: size,
            card_types: vec![CardType::Artifact, CardType::Creature],
            subtypes: Subtypes { creature_types: vec![kind], ..Default::default() },
            ..Default::default()
        }),
    }
}

/// "Beam me up {cost}": flashback that also returns a creature you control to
/// its owner's hand.
fn beam_me_up(name: &'static str, mana: ManaCost, beam: ManaCost, effect: Effect) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Sorcery],
        keywords: vec![Keyword::Flashback(beam)],
        flashback_additional_cost: vec![AdditionalCastCost::ReturnToHand {
            filter: R::Creature.and(R::ControlledByYou),
            count: 1,
            count_x: false,
        }],
        effect,
        ..Default::default()
    }
}

fn saga(name: &'static str, mana: ManaCost, chapters: Vec<(u32, Effect)>) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Saga], ..Default::default() },
        saga_chapters: chapters,
        ..Default::default()
    }
}

/// Andoria — land, Planet. Enters tapped; gain 1 life; {T}: {U} or {R}.
pub fn andoria() -> CardDefinition {
    planet("Andoria", Color::Blue, Color::Red)
}

/// Orion — land, Planet. Enters tapped; gain 1 life; {T}: {R} or {G}.
pub fn orion() -> CardDefinition {
    planet("Orion", Color::Red, Color::Green)
}

/// Romulus — land, Planet. Enters tapped; gain 1 life; {T}: {U} or {B}.
pub fn romulus() -> CardDefinition {
    planet("Romulus", Color::Blue, Color::Black)
}

/// Collation Trimatrix — {B} 1/1 Borg artifact creature. Tap three untapped
/// artifact creatures you control: draw a card and lose 1 life.
pub fn collation_trimatrix() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_others_cost: Some((R::Artifact.and(R::Creature), 3)),
            effect: Effect::Seq(vec![
                Effect::Draw { who: Selector::You, amount: Value::ONE },
                Effect::LoseLife { who: Selector::You, amount: Value::ONE },
            ]),
            ..Default::default()
        }],
        ..borg("Collation Trimatrix", cost(&[b()]), 1, 1)
    }
}

/// Assembly Specialist — {1}{W} 1/1 Borg. Entering makes a 1/1 Borg token.
pub fn assembly_specialist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(artifact_token("Borg", CreatureType::Borg, 1))],
        ..borg("Assembly Specialist", cost(&[generic(1), w()]), 1, 1)
    }
}

/// Tenacious Drone — {1}{B} 2/1 Borg. Dying makes a 1/1 Borg token.
pub fn tenacious_drone() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(artifact_token("Borg", CreatureType::Borg, 1))],
        ..borg("Tenacious Drone", cost(&[generic(1), b()]), 2, 1)
    }
}

/// Tribble Cluster — {2}{W} 1/1 Tribble. Your combat: a +1/+1 counter on it.
/// Dying makes X 1/1 white Tribbles that can't block, X its power.
pub fn tribble_cluster() -> CardDefinition {
    CardDefinition {
        name: "Tribble Cluster",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Tribble], ..Default::default() },
        power: 1,
        toughness: 1,
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
                effect: Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                },
            },
            on_dies(Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::PowerOf(Arc::new(Selector::This)),
                definition: Arc::new(TokenDefinition {
                    name: "Tribble".into(),
                    power: 1,
                    toughness: 1,
                    card_types: vec![CardType::Creature],
                    colors: vec![Color::White],
                    subtypes: Subtypes { creature_types: vec![CreatureType::Tribble], ..Default::default() },
                    keywords: vec![Keyword::CantBlock],
                    ..Default::default()
                }),
            }),
        ],
        ..Default::default()
    }
}

/// Adversary by Algorithm — {2}{G} sorcery: a 3/3 colorless Illusion artifact
/// creature token. Beam me up {3}{G}.
pub fn adversary_by_algorithm() -> CardDefinition {
    beam_me_up(
        "Adversary by Algorithm",
        cost(&[generic(2), g()]),
        cost(&[generic(3), g()]),
        artifact_token("Illusion", CreatureType::Illusion, 3),
    )
}

/// Transporter Malfunction — {1}{R} sorcery: 3 damage to any target. Beam me
/// up {3}{R}{R}{R}.
pub fn transporter_malfunction() -> CardDefinition {
    beam_me_up(
        "Transporter Malfunction",
        cost(&[generic(1), r()]),
        cost(&[generic(3), r(), r(), r()]),
        Effect::DealDamage { to: target_any(), amount: Value::Const(3) },
    )
}

/// Amok Time — {2}{G} Saga. I — target creature you control fights up to one
/// target creature an opponent controls. II — gain 3 life. III — return
/// target creature card from your graveyard to your hand.
pub fn amok_time() -> CardDefinition {
    saga(
        "Amok Time",
        cost(&[generic(2), g()]),
        vec![
            (
                1,
                Effect::OptionalTargets {
                    min: 1,
                    body: Box::new(Effect::Fight {
                        attacker: target_filtered(R::Creature.and(R::ControlledByYou)),
                        defender: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByOpponent) },
                    }),
                },
            ),
            (2, Effect::GainLife { who: Selector::You, amount: Value::Const(3) }),
            (
                3,
                Effect::Move {
                    what: target_filtered(R::Creature.from_your_graveyard()),
                    to: ZoneDest::Hand(PlayerRef::You),
                },
            ),
        ],
    )
}

/// Year of Hell — {1}{U}{R} Saga. I, II, III — each player draws a card; this
/// deals 2 damage to each player.
pub fn year_of_hell() -> CardDefinition {
    let chapter = || {
        Effect::Seq(vec![
            Effect::Draw { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::ONE },
            Effect::DealDamage { to: Selector::Player(PlayerRef::EachPlayer), amount: Value::Const(2) },
        ])
    };
    saga(
        "Year of Hell",
        cost(&[generic(1), u(), r()]),
        vec![(1, chapter()), (2, chapter()), (3, chapter())],
    )
}
