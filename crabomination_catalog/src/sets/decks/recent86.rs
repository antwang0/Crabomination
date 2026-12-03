//! Chosen-type cost-reduction batch (`StaticEffect::ChosenTypeSpellCostReduction`)
//! + a discard-fuelled burn engine. Tests in `tests/recent86.rs`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, SelectionRequirement as R, StaticAbility,
    StaticEffect,
};
use crate::effect::shortcut::deal;
use crate::effect::{Effect, Selector};
use crate::mana::{cost, generic, r};

/// Enchantment/artifact that names a creature type at ETB and makes creature
/// spells of that type cost `amount` less.
fn incubator(
    name: &'static str,
    mana: &[crate::mana::ManaSymbol],
    types: Vec<CardType>,
    amount: u32,
    any_caster: bool,
) -> CardDefinition {
    CardDefinition {
        name,
        cost: cost(mana),
        card_types: types,
        // "As this enters, choose a creature type" is a replacement (CR 614.12),
        // not a trigger: destroyed in response, a trigger stamped the choice on
        // the card in the graveyard (CR 400.7; audit pod seed 16100460 game 5).
        as_enters_effect: Some(Effect::NameCreatureType { what: Selector::This }),
        static_abilities: vec![StaticAbility {
            description: "Creature spells of the chosen type cost less.",
            effect: StaticEffect::ChosenTypeSpellCostReduction { amount, any_caster },
        }],
        ..Default::default()
    }
}

/// Urza's Incubator — {3} Artifact. Choose a creature type. Creature spells of
/// the chosen type cost {2} less to cast.
pub fn urzas_incubator() -> CardDefinition {
    incubator(
        "Urza's Incubator",
        &[generic(3)],
        vec![CardType::Artifact],
        2,
        true,
    )
}

/// Herald's Horn — {3} Artifact. As this artifact enters, choose a creature
/// type. Creature spells you cast of the chosen type cost {1} less to cast. At
/// the beginning of your upkeep, look at the top card of your library. If it's
/// a creature card of the chosen type, you may reveal it and put it into your
/// hand.
pub fn heralds_horn() -> CardDefinition {
    use crate::card::{EventKind, EventScope, EventSpec, Predicate, TriggeredAbility, Value};
    use crate::effect::{PlayerRef, ZoneDest};
    use crate::game::types::TurnStep;
    let top = || Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE };
    let mut horn = incubator("Herald's Horn", &[generic(3)], vec![CardType::Artifact], 1, false);
    horn.triggered_abilities.push(TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
        effect: Effect::If {
            cond: Predicate::EntityMatches {
                what: top(),
                filter: R::Creature.and(R::IsSourceChosenCreatureType),
            },
            then: Box::new(Effect::MayDo {
                description: "Reveal it and put it into your hand?".into(),
                body: Box::new(Effect::Move { what: top(), to: ZoneDest::Hand(PlayerRef::You) }),
            }),
            else_: Box::new(Effect::Noop),
        },
    });
    horn
}

/// Seismic Assault — {R}{R}{R} Enchantment. Discard a land card: Seismic Assault
/// deals 2 damage to any target.
pub fn seismic_assault() -> CardDefinition {
    CardDefinition {
        name: "Seismic Assault",
        cost: cost(&[r(), r(), r()]),
        card_types: vec![CardType::Enchantment],
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Land, 1)),
            effect: deal(2, crate::effect::shortcut::target_any()),
            ..Default::default()
        }],
        ..Default::default()
    }
}
