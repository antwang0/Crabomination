//! The first card previewed for 2027, and an Unknown Event Spacecraft. Tests in `tests/recent_b/playtest_z.rs`.

use super::cmdr_kit::*;
use crate::card::{ArtifactSubtype, CardDefinition, CardType, Keyword, SelectionRequirement as R, StationBand, Subtypes, Supertype};
use crate::effect::{shortcut::etb, Effect, Selector, StaticEffect};
use crate::mana::{cost, g, generic, Color};

/// Temple of Khonshu — enters tapped unless you control a Dimension; no card is one yet, nor does any say what kind of card it is. {T}: Add
/// {W} or {B}.
pub fn temple_of_khonshu() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![tap_act(cost(&[]), mana_of(vec![Color::White])), tap_act(cost(&[]), mana_of(vec![Color::Black]))],
        ..card("Temple of Khonshu", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Land Station — {1}{G} Spacecraft. Enters: a basic land card from outside the game to your hand. 10+: a flying 0/0 with +1/+1 for each
/// basic land you control.
pub fn land_station() -> CardDefinition {
    let basic = || R::Land.and(R::HasSupertype(Supertype::Basic));
    let each_basic = || how_many(yours(basic()));
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Spacecraft], ..Default::default() },
        triggered_abilities: vec![etb(Effect::WishToHand { filter: basic() })],
        activated_abilities: vec![crate::effect::shortcut::station()],
        station: vec![StationBand {
            min: 10,
            keywords: vec![Keyword::Flying],
            pt: Some((0, 0)),
            statics: vec![StaticEffect::PumpPTByValue { applies_to: Selector::This, power: each_basic(), toughness: each_basic() }],
            ..Default::default()
        }],
        ..card("Land Station", cost(&[generic(1), g()]), CardType::Artifact, Effect::Noop)
    }
}
