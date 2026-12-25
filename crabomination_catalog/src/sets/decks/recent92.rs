//! Izzet spell-copy artifacts/enchantments & payoffs (batch 3). All ride
//! existing primitives (`CopySpellMayChooseTargets`, `MayPay`,
//! `CastFromHandWithoutPaying`, `DiscardHandDrawThatMany`). Tests in
//! `tests/recent92.rs`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType, Effect, EnchantmentSubtype,
    EventKind, EventScope, EventSpec, Keyword, Predicate, SelectionRequirement as R, Selector,
    StaticAbility, StaticEffect, Subtypes, Supertype, TriggeredAbility, Value,
};
use crate::effect::shortcut::{cast_is_instant_or_sorcery, draw, target_any, you};
use crate::effect::{ManaPayload, PlayerRef};
use crate::mana::{cost, generic, r, u, x};

/// "Whenever you cast an instant or sorcery spell, [effect]" trigger.
fn on_cast_is(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
            .with_filter(cast_is_instant_or_sorcery()),
        effect,
    }
}

/// Copy the just-cast spell `count` times, each choosing new targets.
fn copy_cast_spell(count: Value) -> Effect {
    Effect::CopySpellMayChooseTargets {
        what: Selector::TriggerSource,
        count,
    }
}

/// [`copy_cast_spell`] behind a printed "you may copy that spell".
fn may_copy_cast_spell() -> Effect {
    Effect::MayDo { description: "Copy that spell?".into(), body: Box::new(copy_cast_spell(Value::ONE)) }
}

/// Firemind Vessel — {4} Artifact. Enters tapped. {T}: add two mana of
/// different colors.
pub fn firemind_vessel() -> CardDefinition {
    CardDefinition {
        name: "Firemind Vessel",
        cost: cost(&[generic(4)]),
        card_types: vec![CardType::Artifact],
        static_abilities: vec![StaticAbility {
            description: "This artifact enters tapped.",
            effect: StaticEffect::EntersTapped {
                applies_to: Selector::This,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::DifferentColors(Value::Const(2)),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Thousand-Year Storm — {4}{U}{R} Enchantment. Cast an I/S → copy it for each
/// other instant and sorcery spell **you've** cast before it this turn.
pub fn thousand_year_storm() -> CardDefinition {
    CardDefinition {
        name: "Thousand-Year Storm",
        cost: cost(&[generic(4), u(), r()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![on_cast_is(Effect::WithX {
            x: Value::AsTriggered(std::sync::Arc::new(Value::Diff(
                std::sync::Arc::new(Value::InstantsOrSorceriesCastThisTurn(PlayerRef::You)),
                std::sync::Arc::new(Value::ONE),
            ))),
            body: Box::new(copy_cast_spell(Value::XFromCost)),
        })],
        ..Default::default()
    }
}

/// Swarm Intelligence — {6}{U} Enchantment. Cast an I/S → you may copy that spell.
pub fn swarm_intelligence() -> CardDefinition {
    CardDefinition {
        name: "Swarm Intelligence",
        cost: cost(&[generic(6), u()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![on_cast_is(may_copy_cast_spell())],
        ..Default::default()
    }
}

/// Mirari — {5} Legendary Artifact. Cast an I/S → you may pay {3}; if you do,
/// copy that spell.
pub fn mirari() -> CardDefinition {
    CardDefinition {
        name: "Mirari",
        cost: cost(&[generic(5)]),
        card_types: vec![CardType::Artifact],
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![on_cast_is(Effect::MayPay {
            description: "Pay {3}: copy that spell.".into(),
            mana_cost: cost(&[generic(3)]),
            body: Box::new(copy_cast_spell(Value::Const(1))),
            else_: None,
        })],
        ..Default::default()
    }
}

/// Niv-Mizzet, Dracogenius — {2}{U}{U}{R}{R} 5/5 Dragon Wizard, flying.
/// Whenever it deals damage to a player, you may draw a card. {U}{R}: deal 1 to
/// any target.
pub fn nivmizzet_dracogenius() -> CardDefinition {
    CardDefinition {
        name: "Niv-Mizzet, Dracogenius",
        cost: cost(&[generic(2), u(), u(), r(), r()]),
        card_types: vec![CardType::Creature],
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Dragon, CreatureType::Wizard],
            ..Default::default()
        },
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            // It shipped on `DealtDamage` — drawing when Niv *took* damage.
            event: EventSpec::new(EventKind::DealsDamageToPlayer, EventScope::SelfSource),
            effect: Effect::MayDo {
                description: "Draw a card.".into(),
                body: Box::new(draw(1)),
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u(), r()]),
            effect: Effect::DealDamage {
                to: target_any(),
                amount: Value::Const(1),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Jhoira, Weatherlight Captain — {2}{U}{R} 3/3 Human Artificer. Cast a historic
/// spell (artifact, legendary, or Saga) → draw a card.
pub fn jhoira_weatherlight_captain() -> CardDefinition {
    CardDefinition {
        name: "Jhoira, Weatherlight Captain",
        cost: cost(&[generic(2), u(), r()]),
        card_types: vec![CardType::Creature],
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Artificer],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCardType(CardType::Artifact)
                        .or(R::HasSupertype(Supertype::Legendary))
                        .or(R::HasEnchantmentSubtype(EnchantmentSubtype::Saga)),
                },
            ),
            effect: draw(1),
        }],
        ..Default::default()
    }
}

/// Arjun, the Shifting Flame — {4}{U}{R} 5/5 Sphinx Wizard, flying. Cast a spell
/// → put your hand on the bottom of your library in the order you choose,
/// then draw that many.
pub fn arjun_the_shifting_flame() -> CardDefinition {
    CardDefinition {
        name: "Arjun, the Shifting Flame",
        cost: cost(&[generic(4), u(), r()]),
        card_types: vec![CardType::Creature],
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Sphinx, CreatureType::Wizard],
            ..Default::default()
        },
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
            effect: Effect::WithX {
                x: Value::HandSizeOf(PlayerRef::You),
                body: Box::new(Effect::Seq(vec![
                    Effect::Move {
                        what: Selector::CardsInZone {
                            who: PlayerRef::You,
                            zone: crate::card::Zone::Hand,
                            filter: crate::card::SelectionRequirement::Any,
                        },
                        to: crate::effect::ZoneDest::Library { who: PlayerRef::You, pos: crate::effect::LibraryPosition::Bottom },
                    },
                    Effect::OrderLibraryBottom { who: PlayerRef::You, count: Value::XFromCost },
                    Effect::Draw { who: you(), amount: Value::XFromCost },
                ])),
            },
        }],
        ..Default::default()
    }
}

/// Electrodominance — {X}{R}{R} Instant. Deal X to any target, then you may cast
/// a spell with mana value X or less from your hand without paying its cost.
pub fn electrodominance() -> CardDefinition {
    CardDefinition {
        name: "Electrodominance",
        cost: cost(&[x(), r(), r()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::DealDamage {
                to: target_any(),
                amount: Value::XFromCost,
            },
            Effect::CastFromHandWithoutPaying {
                filter: Some(R::ManaValueAtMostXFromCost),
            },
        ]),
        ..Default::default()
    }
}
