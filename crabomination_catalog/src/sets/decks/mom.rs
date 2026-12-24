//! March of the Machine **Battle — Siege** cards (CR 310). Each enters with
//! defense counters and a chosen protector; when defeated it's exiled and its
//! transformed back face enters. Tests in `crabomination/src/tests/mom.rs`.

use crate::card::{
    ActivatedAbility, BattleSubtype, CardDefinition, CardType, CreatureType, EnchantmentSubtype, EntersAsCopy,
    EventKind, EventScope,
    EventSpec, Keyword, Predicate, SelectionRequirement, Selector, Subtypes, Supertype,
    TriggeredAbility, Value,
};
use crate::effect::shortcut::{etb, exactly_two_colors, target_filtered};
use crate::effect::{Effect, ManaPayload, PlayerRef, ZoneDest};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

/// Shared Siege subtypes block.
fn siege() -> Subtypes {
    Subtypes {
        battle_subtypes: vec![BattleSubtype::Siege],
        ..Default::default()
    }
}

/// Invasion of Zendikar // Awakened Skyclave — {3}{G} Siege, defense 3. ETB:
/// search up to two basic lands onto the battlefield tapped. Back: a 4/4
/// Elemental with vigilance, haste, and a {T}: any-color mana ability; as long
/// as it's on the battlefield, it's a land in addition to its other types.
pub fn invasion_of_zendikar() -> CardDefinition {
    let skyclave = CardDefinition {
        name: "Awakened Skyclave",
        card_types: vec![CardType::Creature],
        color_indicator: vec![Color::Green],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elemental],
            ..Default::default()
        },
        power: 4,
        toughness: 4,
        keywords: vec![Keyword::Vigilance, Keyword::Haste],
        static_abilities: vec![crate::card::StaticAbility {
            description: "As long as this creature is on the battlefield, it's a land in addition to its other types.",
            effect: crate::effect::StaticEffect::AddCardTypeToMatching {
                applies_to: Selector::This,
                card_type: CardType::Land,
                artifact_subtype: None,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            mana_cost: ManaCost::default(),
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::AnyOneColor(Value::Const(1)),
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Invasion of Zendikar",
        cost: cost(&[generic(3), g()]),
        card_types: vec![CardType::Battle],
        subtypes: siege(),
        defense: 3,
        triggered_abilities: vec![etb(Effect::SearchUpToN {
            who: PlayerRef::You,
            filter: SelectionRequirement::IsBasicLand,
            to: ZoneDest::Battlefield {
                controller: PlayerRef::You,
                tapped: true,
            },
            count: Value::Const(2),
        })],
        back_face: Some(Box::new(skyclave)),
        ..Default::default()
    }
}

/// Invasion of Kaladesh // Aetherwing, Golden-Scale Flagship — {U}{R} Siege,
/// defense 4. ETB: make a 1/1 flying Thopter. Back: a Legendary Artifact —
/// Vehicle, */4 flying, Crew 1, power = the artifacts you control.
pub fn invasion_of_kaladesh() -> CardDefinition {
    let thopter = crate::card::TokenDefinition {
        name: "Thopter".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Thopter],
            ..Default::default()
        },
        keywords: vec![Keyword::Flying],
        ..Default::default()
    };
    // CR 301.7 — a Vehicle is not a creature until it is crewed, so shipping
    // it as an `Artifact Creature` let it attack the turn it flipped in and
    // put it in range of every creature-only removal spell. Crew 1 is cheap,
    // not free.
    let aetherwing = CardDefinition {
        name: "Aetherwing, Golden-Scale Flagship",
        card_types: vec![CardType::Artifact],
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            artifact_subtypes: vec![crate::card::ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        color_indicator: vec![Color::Blue, Color::Red],
        power: 0,
        toughness: 4,
        dynamic_pt: Some(crate::card::DynamicPt::ArtifactsControlledPower {
            base_p: 0,
            base_t: 4,
        }),
        keywords: vec![Keyword::Flying, Keyword::Crew(1)],
        ..Default::default()
    };
    CardDefinition {
        name: "Invasion of Kaladesh",
        cost: cost(&[u(), r()]),
        card_types: vec![CardType::Battle],
        subtypes: siege(),
        defense: 4,
        triggered_abilities: vec![etb(Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::Const(1),
            definition: std::sync::Arc::new(thopter),
        })],
        back_face: Some(Box::new(aetherwing)),
        ..Default::default()
    }
}

/// Invasion of Amonkhet // Lazotep Convert — {1}{U}{B} Siege, defense 4. ETB:
/// each player mills three, then each opponent discards a card and you draw.
/// Back: Lazotep Convert, a 4/4 black Zombie that may enter as a copy of any
/// creature card in a graveyard, "except it's a 4/4 black Zombie in addition
/// to its other colors and types" (CR 707.9b).
pub fn invasion_of_amonkhet() -> CardDefinition {
    let convert = CardDefinition {
        color_indicator: vec![crate::mana::Color::Blue, crate::mana::Color::Black],
        name: "Lazotep Convert",
        card_types: vec![CardType::Creature],
        enters_as_copy: Some(EntersAsCopy {
            filter: SelectionRequirement::Creature,
            from_graveyards: true,
            extra_creature_types: vec![CreatureType::Zombie],
            override_pt: Some((4, 4)),
            add_colors: vec![Color::Black],
            ..Default::default()
        }),
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Zombie],
            ..Default::default()
        },
        power: 4,
        toughness: 4,
        ..Default::default()
    };
    CardDefinition {
        name: "Invasion of Amonkhet",
        cost: cost(&[generic(1), u(), b()]),
        card_types: vec![CardType::Battle],
        subtypes: siege(),
        defense: 4,
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Mill {
                who: Selector::Player(PlayerRef::EachPlayer),
                amount: Value::Const(3),
            },
            Effect::Discard {
                who: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::Const(1),
                random: false,
            },
            Effect::Draw {
                who: Selector::You,
                amount: Value::Const(1),
            },
        ]))],
        back_face: Some(Box::new(convert)),
        ..Default::default()
    }
}

/// Invasion of Ravnica // Guildpact Paragon — {5} Siege, defense 4. ETB: exile
/// target nonland permanent an opponent controls that isn't exactly two colors.
/// Back: a 5/5 artifact Construct; whenever you cast a spell that's exactly two
/// colors, look at the top six, you may reveal an exactly-two-colors card and
/// put it into your hand, the rest on the bottom in a random order.
pub fn invasion_of_ravnica() -> CardDefinition {
    let paragon = CardDefinition {
        name: "Guildpact Paragon",
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Construct],
            ..Default::default()
        },
        power: 5,
        toughness: 5,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::CastSpellMatches(exactly_two_colors())),
            effect: Effect::LookPickToHand(Box::new(crate::effect::LookPick {
                count: Value::Const(6),
                pick_filter: Some(exactly_two_colors()),
                optional: true,
                rest_bottom_random: true,
                ..Default::default()
            })),
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Invasion of Ravnica",
        cost: cost(&[generic(5)]),
        card_types: vec![CardType::Battle],
        subtypes: siege(),
        defense: 4,
        triggered_abilities: vec![etb(Effect::Exile {
            what: target_filtered(
                SelectionRequirement::Nonland
                    .and(SelectionRequirement::ControlledByOpponent)
                    .and(SelectionRequirement::Not(std::sync::Arc::new(exactly_two_colors()))),
            ),
        })],
        back_face: Some(Box::new(paragon)),
        ..Default::default()
    }
}

/// Invasion of Theros // Ephara, Ever-Sheltering — {2}{W} Siege, defense 4.
/// ETB: search your library for an Aura, God, or Demigod card to hand. Back: a 4/4 God that draws when another enchantment you
/// control enters, with lifelink and indestructible beside three other enchantments.
pub fn invasion_of_theros() -> CardDefinition {
    let ephara = CardDefinition {
        name: "Ephara, Ever-Sheltering",
        card_types: vec![CardType::Enchantment, CardType::Creature],
        supertypes: vec![Supertype::Legendary],
        color_indicator: vec![Color::White, Color::Blue],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::God],
            ..Default::default()
        },
        power: 4,
        toughness: 4,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: SelectionRequirement::Enchantment
                        .and(SelectionRequirement::OtherThanSource),
                }),
            effect: Effect::Draw {
                who: Selector::You,
                amount: Value::Const(1),
            },
        }],
        static_abilities: vec![crate::card::StaticAbility {
            description: "Ephara has lifelink and indestructible as long as you control at least three other enchantments.",
            effect: crate::card::StaticEffect::PumpSelfIf {
                condition: Predicate::SelectorCountAtLeast {
                    sel: Selector::ControlledBy {
                        who: PlayerRef::You,
                        filter: SelectionRequirement::Enchantment.and(SelectionRequirement::OtherThanSource),
                    },
                    n: Value::Const(3),
                },
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::Lifelink, Keyword::Indestructible],
            },
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Invasion of Theros",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Battle],
        subtypes: siege(),
        defense: 4,
        triggered_abilities: vec![etb(Effect::Search {
            who: PlayerRef::You,
            filter: SelectionRequirement::HasEnchantmentSubtype(EnchantmentSubtype::Aura)
                .or(SelectionRequirement::HasCreatureType(CreatureType::God))
                .or(SelectionRequirement::HasCreatureType(CreatureType::Demigod)),
            to: ZoneDest::Hand(PlayerRef::You),
        })],
        back_face: Some(Box::new(ephara)),
        ..Default::default()
    }
}

/// Invasion of Tarkir // Defiant Thundermaw — {1}{R} Siege, defense 5. ETB:
/// reveal any number of Dragon cards from your hand; when you do, X plus 2
/// damage to any other target, X the cards revealed. Back: a 4/4 Dragon with flying and trample; whenever a
/// Dragon you control attacks, it deals 2 damage to any target.
pub fn invasion_of_tarkir() -> CardDefinition {
    let thundermaw = CardDefinition {
        name: "Defiant Thundermaw",
        card_types: vec![CardType::Creature],
        color_indicator: vec![Color::Red],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Dragon],
            ..Default::default()
        },
        power: 4,
        toughness: 4,
        keywords: vec![Keyword::Flying, Keyword::Trample],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: SelectionRequirement::HasCreatureType(CreatureType::Dragon),
            }),
            effect: Effect::DealDamageFrom {
                source: Selector::TriggerSource,
                to: crate::effect::shortcut::target_any(),
                amount: Value::Const(2),
            },
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Invasion of Tarkir",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Battle],
        subtypes: siege(),
        defense: 5,
        triggered_abilities: vec![etb(Effect::RevealAnyNumberFromHand {
            filter: crate::card::SelectionRequirement::HasCreatureType(CreatureType::Dragon),
            then: Box::new(Effect::WithX {
                x: Value::CardsRevealedThisEffect,
                // CR 603.12 — "When you do"; X can be 0.
                body: Box::new(Effect::ReflexiveTrigger { body: Box::new(Effect::DealDamage {
            // "any other target": every any-target kind but this Siege.
            to: target_filtered(
                crate::card::SelectionRequirement::Creature
                    .or(crate::card::SelectionRequirement::Player)
                    .or(crate::card::SelectionRequirement::Planeswalker)
                    .or(crate::card::SelectionRequirement::HasCardType(CardType::Battle)
                        .and(crate::card::SelectionRequirement::OtherThanSource)),
            ),
            amount: Value::Sum(vec![Value::XFromCost, Value::Const(2)]),
        }) }),
            }),
        })],
        back_face: Some(Box::new(thundermaw)),
        ..Default::default()
    }
}
