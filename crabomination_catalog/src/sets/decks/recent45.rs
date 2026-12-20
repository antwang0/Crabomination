//! White removal staples (artifact/enchantment hate, attacker removal, a board
//! wipe, and an exile-and-replace). All reuse existing primitives. Tests in
//! `tests/recent45.rs`.

use crate::card::{
    CardDefinition, CardType, CreatureType, Effect, Keyword, Predicate,
    SelectionRequirement as R, Selector, Subtypes, TokenDefinition, Value,
};
use crate::effect::PlayerRef;
use crate::effect::shortcut::target_filtered;
use crate::mana::{cost, generic, w};

/// Fragmentize — {W} Sorcery. Destroy target artifact or enchantment with mana
/// value 4 or less.
pub fn fragmentize() -> CardDefinition {
    CardDefinition {
        name: "Fragmentize",
        cost: cost(&[w()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Destroy {
            what: target_filtered((R::Artifact.or(R::Enchantment)).and(R::ManaValueAtMost(4))),
        },
        ..Default::default()
    }
}

/// Erase — {W} Instant. Exile target enchantment.
pub fn erase() -> CardDefinition {
    CardDefinition {
        name: "Erase",
        cost: cost(&[w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Exile {
            what: target_filtered(R::Enchantment),
        },
        ..Default::default()
    }
}

/// Rebuke — {2}{W} Instant. Destroy target attacking creature.
pub fn rebuke() -> CardDefinition {
    CardDefinition {
        name: "Rebuke",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Destroy {
            what: target_filtered(R::Creature.and(R::IsAttacking)),
        },
        ..Default::default()
    }
}

/// Depopulate — {2}{W}{W} Sorcery. "Each player who controls a multicolored
/// creature draws a card. Then destroy all creatures."
///
/// Was "destroy all nontoken creatures" with no draw at all — two deviations
/// in one line, both found by `audit_oracle_verbs.py`'s `draw` class. The
/// draw is per player in APNAP order, so `EachPlayerDoes` runs the gate with
/// that player as the controller.
pub fn depopulate() -> CardDefinition {
    CardDefinition {
        name: "Depopulate",
        cost: cost(&[generic(2), w(), w()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::EachPlayerDoes {
                who: PlayerRef::EachPlayer,
                body: Box::new(Effect::If {
                    cond: Predicate::SelectorCountAtLeast {
                        sel: Selector::EachPermanent(
                            R::Creature.and(R::ControlledByYou).and(R::Multicolored),
                        ),
                        n: Value::Const(1),
                    },
                    then: Box::new(Effect::Draw {
                        who: Selector::You,
                        amount: Value::Const(1),
                    }),
                    else_: Box::new(Effect::Noop),
                }),
            },
            Effect::Destroy { what: Selector::EachPermanent(R::Creature) },
        ]),
        ..Default::default()
    }
}

/// Crib Swap — {2}{W} Instant. Exile target creature; its controller creates a
/// 1/1 colorless Shapeshifter creature token with changeling.
pub fn crib_swap() -> CardDefinition {
    let shapeshifter = TokenDefinition {
        name: "Shapeshifter".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        keywords: vec![Keyword::Changeling],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Shapeshifter],
            ..Default::default()
        },
        ..Default::default()
    };
    CardDefinition {
        name: "Crib Swap",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Instant, CardType::Kindred],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Shapeshifter],
            ..Default::default()
        },
        keywords: vec![Keyword::Changeling],
        effect: Effect::Seq(vec![
            Effect::CreateToken {
                who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0))),
                count: Value::Const(1),
                definition: std::sync::Arc::new(shapeshifter),
            },
            Effect::Exile {
                what: target_filtered(R::Creature),
            },
        ]),
        ..Default::default()
    }
}
