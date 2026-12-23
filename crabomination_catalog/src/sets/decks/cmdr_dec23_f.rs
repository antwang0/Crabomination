//! More of the last missing Commander-legal cards: lands whose mana changes
//! type (CR 614), a graveyard each card of which has its own price, a taunt.
//! Tests in `tests/recent_b/cmdr_dec23_f.rs`.

use super::cmdr_kit::{arc, card, n, stat, tgt};
use crate::card::{
    CardDefinition, CardType, CumulativeUpkeepCost, Keyword, LandType, SelectionRequirement as R,
};
use crate::effect::{Effect, Selector, StaticEffect, Value};
use crate::mana::{Color, ManaCost, cost, g, generic, u};

/// A cumulative upkeep and "[lands] produce [mana] instead of any other type".
fn mana_warp(
    name: &'static str,
    mana: ManaCost,
    kind: CardType,
    upkeep: ManaCost,
    text: &'static str,
    rows: Vec<(Option<LandType>, Option<Color>)>,
) -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(upkeep))],
        static_abilities: vec![stat(text, StaticEffect::LandsProduceTypeInstead(rows))],
        ..card(name, mana, kind, Effect::Noop)
    }
}

/// Reality Twist — {U}{U}{U}. Cumulative upkeep {1}{U}{U} / If tapped for mana, Plains produce {R}, Swamps produce
/// {G}, Mountains produce {W}, and Forests produce {B} instead of any other type.
pub fn reality_twist() -> CardDefinition {
    mana_warp(
        "Reality Twist",
        cost(&[u(), u(), u()]),
        CardType::Enchantment,
        cost(&[generic(1), u(), u()]),
        "If tapped for mana, Plains produce {R}, Swamps produce {G}, Mountains produce {W}, and Forests produce {B} \
         instead of any other type.",
        vec![
            (Some(LandType::Plains), Some(Color::Red)),
            (Some(LandType::Swamp), Some(Color::Green)),
            (Some(LandType::Mountain), Some(Color::White)),
            (Some(LandType::Forest), Some(Color::Black)),
        ],
    )
}

/// Naked Singularity — {5}. Cumulative upkeep {3} / If tapped for mana, Plains produce {R}, Islands produce {G},
/// Swamps produce {W}, Mountains produce {U}, and Forests produce {B} instead of any other type.
pub fn naked_singularity() -> CardDefinition {
    mana_warp(
        "Naked Singularity",
        cost(&[generic(5)]),
        CardType::Artifact,
        cost(&[generic(3)]),
        "If tapped for mana, Plains produce {R}, Islands produce {G}, Swamps produce {W}, Mountains produce {U}, and \
         Forests produce {B} instead of any other type.",
        vec![
            (Some(LandType::Plains), Some(Color::Red)),
            (Some(LandType::Island), Some(Color::Green)),
            (Some(LandType::Swamp), Some(Color::White)),
            (Some(LandType::Mountain), Some(Color::Blue)),
            (Some(LandType::Forest), Some(Color::Black)),
        ],
    )
}

/// Ritual of Subdual — {4}{G}{G}. Cumulative upkeep {2} / If a land is tapped for mana, it produces colorless mana
/// instead of any other type.
pub fn ritual_of_subdual() -> CardDefinition {
    mana_warp(
        "Ritual of Subdual",
        cost(&[generic(4), g(), g()]),
        CardType::Enchantment,
        cost(&[generic(2)]),
        "If a land is tapped for mana, it produces colorless mana instead of any other type.",
        vec![(None, None)],
    )
}

/// Back from the Brink — {4}{U}{U}. Exile a creature card from your graveyard and pay its mana cost: Create a token
/// that's a copy of that card. Activate only as a sorcery.
pub fn back_from_the_brink() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Exile a creature card from your graveyard and pay its mana cost: Create a token that's a copy of that \
             card. Activate only as a sorcery.",
            StaticEffect::GraveyardCreaturesMayBecomeTokens,
        )],
        ..card(
            "Back from the Brink",
            cost(&[generic(4), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Taunt — {U}. During target player's next turn, creatures that player controls attack you if able.
pub fn taunt() -> CardDefinition {
    card(
        "Taunt",
        cost(&[u()]),
        CardType::Sorcery,
        Effect::LureCreaturesToSourceNextTurn { who: tgt(R::Player), to_you: true },
    )
}

/// Taste of Paradise — {3}{G}. As an additional cost to cast this spell, you may pay {1}{G} any number of times. /
/// You gain 3 life plus an additional 3 life for each additional {1}{G} you paid. (`Keyword::Squad` is that cost and
/// no kicker.)
pub fn taste_of_paradise() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Squad(cost(&[generic(1), g()]))],
        ..card(
            "Taste of Paradise",
            cost(&[generic(3), g()]),
            CardType::Sorcery,
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Sum(vec![n(3), Value::Times(arc(Value::SquadCount), arc(n(3)))]),
            },
        )
    }
}
