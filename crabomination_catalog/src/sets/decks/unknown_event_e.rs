//! The last of the Unknown Event's playtest cards that need a rule a line long. Tests in `tests/recent_b/unknown_event.rs`.

use super::alchemy_kit::legend;
use super::cmdr_kit::{act, card, creature, destroy, each, gain, kind, lose, n, named, seq, stat, tgt, theirs, upkeep, when, yours};
use super::playtest_kit::*;
use super::unknown_event_a::lord;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EquipBonus, Keyword, Predicate,
    SelectionRequirement as R, Subtypes,
};
use crate::effect::shortcut::{self, etb, on_attack};
use crate::effect::{Effect, PlayerRef, Selector, StaticEffect, Value, ZoneRef};
use crate::mana::{b, cost, g, generic, r, u};

/// The Wizardly Barge — {2}{U}{R} 3/5 Vehicle, crew 1. A lord of Wizards. Attacks: a token copy of a Wizard creature at random.
pub fn the_wizardly_barge() -> CardDefinition {
    let mage = R::Creature.and(kind(C::Wizard)).and(R::IsPlaytest.negate());
    let mut d = legend(CardDefinition {
        keywords: vec![Keyword::Crew(1)],
        static_abilities: vec![lord("Other Wizards you control get +1/+1.", R::Creature.and(kind(C::Wizard)).and(R::OtherThanSource), 1, 1, vec![])],
        triggered_abilities: vec![on_attack(Effect::TokenOfRandomCard { filter: mage })],
        power: 3,
        toughness: 5,
        subtypes: Subtypes { creature_types: vec![C::Wizard], artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        ..card("The Wizardly Barge", cost(&[generic(2), u(), r()]), CardType::Artifact, Effect::Noop)
    });
    d.card_types.push(CardType::Kindred);
    d
}

/// Everyone's an Impostor — a conspiracy: all creatures have changeling.
pub fn everyones_an_impostor() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "All creatures have changeling.",
            StaticEffect::GrantKeyword { applies_to: each(R::Creature), keyword: Keyword::Changeling },
        )],
        ..card("Everyone's an Impostor", cost(&[]), CardType::Conspiracy, Effect::Noop)
    }
}

/// Platinum Persecutor — {5} 5/5 flier. Nobody loses or wins. Your upkeep with every library empty: sacrifice it and you win.
pub fn platinum_persecutor() -> CardDefinition {
    let card_left = Selector::EachMatching { zone: ZoneRef::Library(PlayerRef::EachPlayer), filter: R::Any };
    let empty = Predicate::Not(Box::new(Predicate::SelectorExists(card_left)));
    also(
        CardType::Artifact,
        CardDefinition {
            keywords: vec![Keyword::Flying],
            static_abilities: vec![
                stat("You can't lose the game and your opponents can't win the game.", StaticEffect::ControllerCantLoseGame),
                stat("You can't win the game and your opponents can't lose the game.", StaticEffect::ControllerCantWinGame),
            ],
            triggered_abilities: vec![upkeep(when(empty, seq(vec![Effect::SacrificeSource, Effect::WinGame { who: PlayerRef::You }])))],
            ..creature("Platinum Persecutor", cost(&[generic(5)]), vec![C::Angel, C::Demon], 5, 5)
        },
    )
}

/// Invasion Specialist — {4}{B} 5/4. Your battles have "Remove three defense counters: you draw a card and lose 1 life."
pub fn invasion_specialist() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Battles you control have \"\u{2212}3: You draw a card and lose 1 life.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(yours(R::HasCardType(CardType::Battle))),
                ability: ActivatedAbility {
                    remove_counter_cost: Some((CounterType::Defense, 3)),
                    ..act(cost(&[]), seq(vec![draw(1), lose(Selector::You, 1)]))
                },
                condition: None,
            },
        )],
        ..creature("Invasion Specialist", cost(&[generic(4), b()]), vec![C::Phyrexian, C::Cleric], 5, 4)
    }
}

/// Shedding Snake — {4}{B} 6/5 menace. Enters: may pay 2 life for a commander tax of nothing.
pub fn shedding_snake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![etb(Effect::MayPayLife {
            description: "Pay 2 life to take the tax off your commanders?".into(),
            amount: n(2),
            body: Box::new(Effect::ResetCommanderTax),
            else_: None,
        })],
        ..creature("Shedding Snake", cost(&[generic(4), b()]), vec![C::Snake], 6, 5)
    }
}

/// Soul Drainer — {5}{B} 4/5 deathtouch. Enters: an opponent's commander dies, and what it dealt you is forgotten.
pub fn soul_drainer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![etb(seq(vec![
            Effect::ForgetCommanderDamage { what: tgt(theirs(R::IsCommander)) },
            Effect::Destroy { what: Selector::Target(0) },
        ]))],
        ..creature("Soul Drainer", cost(&[generic(5), b()]), vec![C::Giant, C::Wizard], 4, 5)
    }
}

/// Gingerbehemoth — {6} 6/6 Food, {2} less for each Food you've sacrificed this turn. Vigilance, trample. {4}, {T}, sacrifice: 6 life.
pub fn gingerbehemoth() -> CardDefinition {
    let mut d = also(
        CardType::Artifact,
        CardDefinition {
            keywords: vec![Keyword::Vigilance, Keyword::Trample],
            static_abilities: vec![stat(
                "Gingerbehemoth costs {2} less to cast for each Food you've sacrificed this turn.",
                StaticEffect::SelfCostReducedByValue {
                    amount: Value::Times(Value::FoodsSacrificedThisTurn(PlayerRef::You).into(), n(2).into()),
                },
            )],
            activated_abilities: vec![eat(cost(&[generic(4)]), gain(6))],
            ..creature("Gingerbehemoth", cost(&[generic(6)]), vec![C::Golem], 6, 6)
        },
    );
    d.subtypes.artifact_subtypes = vec![ArtifactSubtype::Food];
    d
}

/// You and Ooze Army? — {3}{G} Sorcery. Amass Oozes, one for each creature type in play, changelings aside.
pub fn you_and_ooze_army() -> CardDefinition {
    let amass = Effect::Amass { who: PlayerRef::You, count: Value::CreatureTypesInPlay, extra_type: Some(C::Ooze) };
    card("You and Ooze Army?", cost(&[generic(3), g()]), CardType::Sorcery, amass)
}

/// Karlov's Crossbow — {5} Equipment, equip {1}. The host attacks: sacrifice it to destroy an opponent's creature. Forecast {0}: your
/// Crossbows cost {1} less for the rest of the game.
pub fn karlovs_crossbow() -> CardDefinition {
    let shot = on_attack(seq(vec![Effect::SacrificeSource, destroy(tgt(theirs(R::Creature)))]));
    let practice = Effect::CreateEmblem {
        who: PlayerRef::You,
        name: "Karlov's Crossbow".into(),
        triggered: vec![],
        statics: vec![stat(
            "Spells you cast named Karlov's Crossbow cost {1} less to cast.",
            StaticEffect::CostReduction { filter: named("Karlov's Crossbow"), amount: 1 },
        )],
    };
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        // The Equipment's own trigger (CR 603.3a).
        equipped_bonus: Some(EquipBonus { triggers_on_equipment: true, triggered_abilities: vec![shot], ..Default::default() }),
        activated_abilities: vec![shortcut::forecast(cost(&[]), practice)],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        ..card("Karlov's Crossbow", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}
