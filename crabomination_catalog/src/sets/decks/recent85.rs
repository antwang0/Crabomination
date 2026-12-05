//! Chosen-type keyword-grant batch (`StaticEffect::GrantKeywordToChosenType`):
//! Steely Resolve (shroud), Kindred Boon (indestructible), Cover of Darkness
//! (fear); plus Elvish Clancaller (fixed-type Elf lord + name-tutor). Tests in
//! `tests/recent85.rs`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType, Keyword, SelectionRequirement as R,
    StaticAbility, StaticEffect, Subtypes,
};

use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crate::mana::{b, cost, g, generic, w};

/// Enchantment that names a creature type at ETB and grants it `keyword`.
fn chosen_type_keyword(
    name: &'static str,
    mana: &[crate::mana::ManaSymbol],
    keyword: Keyword,
) -> CardDefinition {
    CardDefinition {
        name,
        cost: cost(mana),
        card_types: vec![CardType::Enchantment],
        // "As this enters, choose a creature type" is a replacement (CR 614.12),
        // not a trigger: destroyed in response, a trigger stamped the choice on
        // the card in the graveyard (CR 400.7; audit pod seed 16100460 game 5).
        as_enters_effect: Some(Effect::NameCreatureType { what: Selector::This }),
        static_abilities: vec![StaticAbility {
            description: "Creatures of the chosen type have the granted keyword.",
            // "Creatures of the chosen type" — every player's.
            effect: StaticEffect::GrantKeywordToChosenType {
                keyword,
                opponents: false,
                all_players: true,
            },
        }],
        ..Default::default()
    }
}

/// Steely Resolve — {1}{G} Enchantment. Choose a creature type. Creatures of the
/// chosen type have shroud.
pub fn steely_resolve() -> CardDefinition {
    chosen_type_keyword("Steely Resolve", &[generic(1), g()], Keyword::Shroud)
}

/// Kindred Boon — {2}{W}{W} Enchantment. As it enters, choose a creature
/// type (CR 614.12). {1}{W}: a divinity counter on target creature you
/// control of the chosen type; each creature you control with a divinity
/// counter has indestructible.
pub fn kindred_boon() -> CardDefinition {
    CardDefinition {
        name: "Kindred Boon",
        cost: cost(&[generic(2), w(), w()]),
        card_types: vec![CardType::Enchantment],
        as_enters_effect: Some(Effect::NameCreatureType { what: Selector::This }),
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), w()]),
            effect: Effect::AddCounter {
                what: crate::effect::shortcut::target_filtered(
                    R::Creature.and(R::ControlledByYou).and(R::IsSourceChosenCreatureType),
                ),
                kind: crate::card::CounterType::Divinity,
                amount: crate::card::Value::ONE,
            },
            ..Default::default()
        }],
        static_abilities: vec![StaticAbility {
            description: "Each creature you control with a divinity counter on it has indestructible.",
            effect: StaticEffect::GrantKeyword {
                applies_to: Selector::EachPermanent(
                    R::Creature.and(R::ControlledByYou).and(R::WithCounter(crate::card::CounterType::Divinity)),
                ),
                keyword: Keyword::Indestructible,
            },
        }],
        ..Default::default()
    }
}

/// Cover of Darkness — {1}{B} Enchantment. Choose a creature type. Creatures of
/// the chosen type have fear.
pub fn cover_of_darkness() -> CardDefinition {
    chosen_type_keyword("Cover of Darkness", &[generic(1), b()], Keyword::Fear)
}

/// Elvish Clancaller — {G}{G} 1/1 Elf. Other Elves you control get +1/+1.
/// {4}{G}{G}, {T}: Search your library for a card named Elvish Clancaller, put
/// it onto the battlefield, then shuffle.
pub fn elvish_clancaller() -> CardDefinition {
    let others = || {
        Selector::EachPermanent(
            R::HasCreatureType(CreatureType::Elf)
                .and(R::ControlledByYou)
                .and(R::OtherThanSource),
        )
    };
    CardDefinition {
        name: "Elvish Clancaller",
        cost: cost(&[g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elf, CreatureType::Druid],
            ..Default::default()
        },
        power: 1,
        toughness: 1,
        static_abilities: vec![StaticAbility {
            description: "Other Elves you control get +1/+1.",
            effect: StaticEffect::PumpPT {
                applies_to: others(),
                power: 1,
                toughness: 1,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4), g(), g()]),
            tap_cost: true,
            effect: Effect::Search {
                who: PlayerRef::You,
                filter: R::HasName("Elvish Clancaller".into()),
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}
