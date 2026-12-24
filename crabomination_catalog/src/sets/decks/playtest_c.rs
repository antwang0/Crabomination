//! Playtest cards that needed one small rule: poison tolerance, the highest commander tax, and sorceries that lead a deck.
//! Tests in `tests/recent_b/playtest_c.rs`.

use super::cmdr_kit::{card, creature, dmg, each, equipment, gain, mint, n, pump_by, seq, stat, target_player, tgt, theirs, to_hand, token, up_to};
use super::playtest_kit::*;
use crate::card::{ArtifactSubtype, CardDefinition, CardType, CreatureType as C, EquipBonus, Keyword, Predicate, SelectionRequirement as R, StaticAbility, Subtypes};
use crate::effect::shortcut::{etb, target_any};
use crate::effect::{Effect, LookPick, PlayerRef, Selector, StaticEffect, Value};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

fn enchantment(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Enchantment, Effect::Noop)
}

/// "Poison Tolerance +[more] (It takes [more] additional poison counters for you to lose the game to poison.)"
fn tolerance(more: u32) -> StaticAbility {
    stat("It takes that many additional poison counters for you to lose the game to poison.", StaticEffect::PoisonTolerance(more))
}

/// "your highest commander tax among your commanders".
fn tax() -> Value {
    Value::HighestCommanderTax(PlayerRef::You)
}

/// "Spell commander (This card can be your commander.)"
fn spell_commander(d: CardDefinition) -> CardDefinition {
    CardDefinition { can_be_commander: true, ..d }
}

/// Drake with Set's Mechanic — {2}{U} 2/2 flier, poison tolerance +2.
pub fn drake_with_sets_mechanic() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![tolerance(2)],
        ..creature("Drake with Set's Mechanic", cost(&[generic(2), u()]), vec![C::Drake], 2, 2)
    }
}

/// Burn the Phyresis — {2}{R}, poison tolerance +2. Enters: 3 damage to any target.
pub fn burn_the_phyresis() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![tolerance(2)],
        triggered_abilities: vec![etb(dmg(target_any(), n(3)))],
        ..enchantment("Burn the Phyresis", cost(&[generic(2), r()]))
    }
}

/// Naturalize the Phyresis — {1}{G}, poison tolerance +1. Enters: destroy target artifact or enchantment an opponent controls.
pub fn naturalize_the_phyresis() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![tolerance(1)],
        triggered_abilities: vec![etb(super::cmdr_kit::destroy(tgt(theirs(R::Artifact.or(R::Enchantment)))))],
        ..enchantment("Naturalize the Phyresis", cost(&[generic(1), g()]))
    }
}

/// Long-Term Phyresis Study — {2}{B}, poison tolerance +1. Enters: up to one target creature card back to hand, then a card.
pub fn long_term_phyresis_study() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![tolerance(1)],
        triggered_abilities: vec![etb(seq(vec![
            up_to(1, R::Creature.and(R::InYourGraveyard), to_hand(Selector::Target(0))),
            draw(1),
        ]))],
        ..enchantment("Long-Term Phyresis Study", cost(&[generic(2), b()]))
    }
}

/// Melira's Snacks — {2} Food, poison tolerance +3. Enters: draw. {2}, {T}, sacrifice it: 3 life.
pub fn meliras_snacks() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Food], ..Default::default() },
        static_abilities: vec![tolerance(3)],
        triggered_abilities: vec![etb(draw(1))],
        activated_abilities: vec![eat(cost(&[generic(2)]), gain(3))],
        ..card("Melira's Snacks", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Rosewater's Nemesis — {3}{W}{W} 4/6 vigilance, protection from Phyrexians, poison tolerance +3.
pub fn rosewaters_nemesis() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance, Keyword::ProtectionFromCreatureType(C::Phyrexian)],
        static_abilities: vec![tolerance(3)],
        ..creature("Rosewater's Nemesis", cost(&[generic(3), w(), w()]), vec![C::Monkey, C::Cleric], 4, 6)
    }
}

/// Tax Bolt — {R} Instant. Your highest commander tax in damage to any target.
pub fn tax_bolt() -> CardDefinition {
    instant("Tax Bolt", cost(&[r()]), dmg(target_any(), tax()))
}

/// Tax Draw — {3}{U} Instant. Cards equal to your highest commander tax.
pub fn tax_draw() -> CardDefinition {
    instant("Tax Draw", cost(&[generic(3), u()]), draw_by(tax()))
}

/// Tax Hounds — {2}{W} Sorcery. A 1/1 Dog for each point of your highest commander tax.
pub fn tax_hounds() -> CardDefinition {
    sorcery(
        "Tax Hounds",
        cost(&[generic(2), w()]),
        mint(tax(), token("Dog", 1, 1, vec![Color::White], vec![C::Dog])),
    )
}

/// Tax Keeper — {1}{G} 1/1, larger by your highest commander tax.
pub fn tax_keeper() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "It gets +X/+X, where X is your highest commander tax among your commanders.",
            StaticEffect::PumpSelfByValue { amount: tax(), per_power: 1, per_toughness: 1 },
        )],
        ..creature("Tax Keeper", cost(&[generic(1), g()]), vec![C::Elf, C::Advisor], 1, 1)
    }
}

/// Tax Sweeper — {2}{B} Sorcery. Creatures get -X/-X, X your highest commander tax.
pub fn tax_sweeper() -> CardDefinition {
    let less = || Value::Negate(super::cmdr_kit::arc(tax()));
    sorcery("Tax Sweeper", cost(&[generic(2), b()]), pump_by(each(R::Creature), less(), less()))
}

/// Lava, Axe — {4}{R} Sorcery, your commander if you like. 5 damage to target player or planeswalker.
pub fn lava_axe_commander() -> CardDefinition {
    spell_commander(sorcery("Lava, Axe", cost(&[generic(4), r()]), dmg(tgt(R::Player.or(R::Planeswalker)), n(5))))
}

/// Clear, the Mind — {2}{U} Sorcery, spell commander. Target player shuffles their graveyard in; draw a card.
pub fn clear_the_mind_commander() -> CardDefinition {
    spell_commander(sorcery(
        "Clear, the Mind",
        cost(&[generic(2), u()]),
        target_player(
            R::Player,
            seq(vec![Effect::ShuffleGraveyardIntoLibrary { who: PlayerRef::Target(0) }, draw(1)]),
        ),
    ))
}

/// Rampant, Growth — {1}{G} Sorcery, spell commander. A tapped basic land from your library.
pub fn rampant_growth_commander() -> CardDefinition {
    spell_commander(sorcery(
        "Rampant, Growth",
        cost(&[generic(1), g()]),
        tutor(R::IsBasicLand, onto_yours(true)),
    ))
}

/// Ransack, the Lab — {1}{B} Sorcery, spell commander. Of your top three cards, one to hand and the rest to the graveyard.
pub fn ransack_the_lab_commander() -> CardDefinition {
    let look = LookPick { who: PlayerRef::You, count: n(3), take: Some(n(1)), rest_to_graveyard: true, ..Default::default() };
    spell_commander(sorcery("Ransack, the Lab", cost(&[generic(1), b()]), Effect::LookPickToHand(Box::new(look))))
}

/// Gather, the Townsfolk — {1}{W} Sorcery, spell commander. Two 1/1 Humans, or five at 5 or less life.
pub fn gather_the_townsfolk_commander() -> CardDefinition {
    let folk = Value::IfPred {
        pred: Box::new(Predicate::PlayerLifeAtMost { who: PlayerRef::You, life: 5 }),
        then: super::cmdr_kit::arc(n(5)),
        else_: super::cmdr_kit::arc(n(2)),
    };
    spell_commander(sorcery(
        "Gather, the Townsfolk",
        cost(&[generic(1), w()]),
        mint(folk, token("Human", 1, 1, vec![Color::White], vec![C::Human])),
    ))
}

/// Segovian Sword — {3}. +2/+2 and skulk; enters on a -1/-1 blue Squid of its own. Equip {3}.
pub fn segovian_sword() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(3)]))],
        triggered_abilities: vec![etb(seq(vec![
            mint(n(1), token("Squid", -1, -1, vec![Color::Blue], vec![C::Squid])),
            Effect::Attach { what: Selector::This, to: Selector::LastCreatedToken },
        ]))],
        ..equipment(
            "Segovian Sword",
            cost(&[generic(3)]),
            EquipBonus { power: 2, toughness: 2, keywords: vec![Keyword::Skulk], ..Default::default() },
        )
    }
}
