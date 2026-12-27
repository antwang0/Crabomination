//! Playtest and Pride cards the ordinary rules carry whole. Tests in `tests/recent_b/playtest_s.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType as C, EquipBonus, EventKind, EventScope, ExileReturnZone, Keyword,
    LoyaltyAbility, PlaneswalkerSubtype, Predicate, SelectionRequirement as R, Supertype, Zone,
};
use crate::effect::shortcut::{on_attack, target_any};
use crate::effect::{Duration, Effect, ManaPayload, OpeningHandEffect, PlayerRef, Selector, StaticEffect, Value, VoteOption, VoteTally};
use crate::game::types::TurnStep;
use crate::mana::{ManaCost, b, cost, g, generic, r, u, w};

/// Tinfoil Helm — {2} Equipment, equip {2}. +2/+2 and protection from Aliens, Birds, Eldrazi, Lizards, Mutants, Robots, Yetis
/// and hybrid mana. The wearer damages a player with a conspiracy: draw.
pub fn tinfoil_helm() -> CardDefinition {
    let them = [C::Bird, C::Eldrazi, C::Lizard, C::Mutant, C::Robot, C::Yeti].map(kind).into_iter().fold(kind(C::Alien), R::or);
    let plots = Selector::CardsInZone { who: PlayerRef::Target(0), zone: Zone::Command, filter: R::HasCardType(CardType::Conspiracy) };
    let bonus = EquipBonus {
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::ProtectionFromMatching(arc(them.or(R::HasHybridManaInCost)))],
        triggers_on_equipment: true,
        triggered_abilities: vec![on_self(EventKind::DealsDamageToPlayer, when(Predicate::SelectorExists(plots), draw(1)))],
        ..Default::default()
    };
    CardDefinition { keywords: vec![Keyword::Equip(cost(&[generic(2)]))], ..equipment("Tinfoil Helm", cost(&[generic(2)]), bonus) }
}

/// The River Warlock — {1}{B}{R}{G} 1/1. Your turn: flying, lifelink, indestructible. Attacks: you and the defending player loot;
/// if yours was worth as much, a nonland card of theirs goes away until it leaves.
pub fn the_river_warlock() -> CardDefinition {
    let them = || player(PlayerRef::DefendingPlayer);
    let look = seq(vec![
        Effect::LookAtHand { who: them() },
        Effect::ExileChosenUntilSourceLeaves { from: them(), count: n(1), filter: R::Nonland, return_to: ExileReturnZone::Hand },
    ]);
    let traded = seq(vec![
        draw(1),
        Effect::Draw { who: them(), amount: n(1) },
        discards(Selector::You, 1, false),
        discards(them(), 1, false),
        when(Predicate::YouDiscardedGreatestManaValueThisEffect, look),
    ]);
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        static_abilities: vec![stat(
            "During your turn, The River Warlock has flying, lifelink, and indestructible.",
            self_if(your_turn(), 0, 0, vec![Keyword::Flying, Keyword::Lifelink, Keyword::Indestructible]),
        )],
        triggered_abilities: vec![on_attack(traded)],
        ..creature("The River Warlock", cost(&[generic(1), b(), r(), g()]), vec![C::Human, C::Warlock], 1, 1)
    }
}

/// Felothar, Rights and Wrongs — {3}{W}{B}{G} 5/5 menace, trample, lifelink. Your combat: each player votes; war is a +1/+1
/// counter and someone to attack, peace a card for 1 life.
pub fn felothar_rights_and_wrongs() -> CardDefinition {
    // A vote of yours sends it at nobody: the last of the others who voted for war is who it must attack.
    let picked = Effect::MustAttackPlayerThisTurn { attacker: Selector::This, defender: player(PlayerRef::CurrentVoter) };
    let war = seq(vec![grow(Selector::This, 1), when(Predicate::PlayerIsOpponent { who: PlayerRef::CurrentVoter }, picked)]);
    let peace = seq(vec![draw(1), lose(Selector::You, 1)]);
    let ballot = Effect::Vote { options: vec![VoteOption::new("War", war), VoteOption::new("Peace", peace)], tally: VoteTally::PerVote };
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Menace, Keyword::Trample, Keyword::Lifelink],
        triggered_abilities: vec![on(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl, ballot)],
        ..creature("Felothar, Rights and Wrongs", cost(&[generic(3), w(), b(), g()]), vec![C::Human, C::Warrior], 5, 5)
    }
}

/// Ral, Smitten with Order — {2}{U}{R}, loyalty 4, a commander, and a Tomik with him. +1: +1/+1, and double strike for Tomik.
/// −1: 2 damage. −8: your buried instants and sorceries have flashback {1} and storm.
pub fn ral_smitten_with_order() -> CardDefinition {
    let tomik = || R::NameStartsWith("Tomik".into());
    let trick = || R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery));
    let ally = || tgt(yours(R::Creature));
    let smitten = seq(vec![
        pump(ally(), 1, 1),
        when(Predicate::EntityMatches { what: Selector::Target(0), filter: tomik() }, grant_eot(Selector::Target(0), Keyword::DoubleStrike)),
    ]);
    let yard = Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: trick() };
    let storm = you_cast(
        trick().and(R::WasCastFromGraveyard),
        Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: Value::StormCount },
    );
    let ardor = seq(vec![
        Effect::GrantFlashbackWithCostThisTurn { what: yard, cost: cost(&[generic(1)]) },
        Effect::TriggersThisTurn { triggered: vec![storm] },
    ]);
    let ability = |loyalty_cost, effect| LoyaltyAbility { loyalty_cost, effect, ..Default::default() };
    let mut d = CardDefinition {
        supertypes: vec![Supertype::Legendary],
        can_be_commander: true,
        base_loyalty: 4,
        keywords: vec![Keyword::AlsoCommander(arc(tomik()))],
        loyalty_abilities: vec![ability(1, smitten), ability(-1, dmg(target_any(), n(2))), ability(-8, ardor)],
        ..card("Ral, Smitten with Order", cost(&[generic(2), u(), r()]), CardType::Planeswalker, Effect::Noop)
    };
    d.subtypes.planeswalker_subtypes.push(PlaneswalkerSubtype::Ral);
    d
}

/// Infernal Spawn of Evil — {6}{B}{B}{B} 7/7 flying, first strike. {1}{B}, revealed from your hand in your upkeep, once a turn:
/// 1 damage to an opponent or a planeswalker.
pub fn infernal_spawn_of_evil() -> CardDefinition {
    let coming = ActivatedAbility {
        from_hand: true,
        once_per_turn: true,
        ..only_if(
            both(your_turn(), Predicate::CurrentStepIs(TurnStep::Upkeep)),
            act(cost(&[generic(1), b()]), dmg(tgt(R::OpponentPlayer.or(R::Planeswalker)), n(1))),
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::FirstStrike],
        activated_abilities: vec![coming],
        ..creature("Infernal Spawn of Evil", cost(&[generic(6), b(), b(), b()]), vec![C::Beast], 7, 7)
    }
}

/// Coronation of the Wilds — {2}{G} sorcery. A creature of yours is a legendary Noble too, and taps for any color. Draw a card.
/// 🟡 The Adventure alone: its creature, Keeper of the Crown, costs {L} (mana from a legendary source).
pub fn coronation_of_the_wilds() -> CardDefinition {
    let it = || Selector::Target(0);
    let mana = tap_act(ManaCost::default(), add(ManaPayload::AnyOneColor(n(1))));
    let crowned = seq(vec![
        Effect::ChangeSupertype { what: it(), supertype: Supertype::Legendary, gain: true, duration: Duration::Permanent },
        Effect::AddCreatureTypes { what: it(), creature_types: vec![C::Noble], duration: Duration::Permanent },
        Effect::GainStaticAbility {
            what: it(),
            ability: Box::new(stat(
                "{T}: Add one mana of any color.",
                StaticEffect::GrantActivatedAbility { applies_to: Selector::This, ability: mana, condition: None },
            )),
        },
    ]);
    sorcery("Coronation of the Wilds", cost(&[generic(2), g()]), seq(vec![targets(1, 1, yours(R::Creature), crowned), draw(1)]))
}

/// Surprise, Nerd! — {4}{B} enchantment, flash. What would get +N/+M until end of turn gets -N/-M.
pub fn surprise_nerd() -> CardDefinition {
    let line = "If a creature would get + some amount of power or toughness until end of turn, instead it gets - that amount.";
    CardDefinition {
        keywords: vec![Keyword::Flash],
        static_abilities: vec![stat(line, StaticEffect::BoostsThisTurnInverted)],
        ..card("Surprise, Nerd!", cost(&[generic(4), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Impatient Iguana — {1}{R} 2/1 haste. In your opening hand, on the draw: you may show it and go first.
pub fn impatient_iguana() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        opening_hand: Some(OpeningHandEffect::BecomeStartingPlayer),
        ..creature("Impatient Iguana", cost(&[generic(1), r()]), vec![C::Lizard, C::Wizard], 2, 1)
    }
}

/// Memory Bank — {1}{U} sorcery. Draw a card. Cast from your hand, it is put by in exile for the match's next game.
pub fn memory_bank() -> CardDefinition {
    let banked = when(Predicate::CastFromHand, Effect::ExileResolvingSpell);
    sorcery("Memory Bank", cost(&[generic(1), u()]), seq(vec![draw(1), banked]))
}

/// Mana Max, Afterburner — {3}{R} 4/4. Each end step: damage to its player for their untapped lands. Unspent mana lost: a
/// Treasure for each of that player's opponents.
pub fn mana_max_afterburner() -> CardDefinition {
    let idle = Value::PermanentCountControlledByMatching(PlayerRef::ActivePlayer, R::Land.and(R::Untapped));
    let burn = on(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer, dmg(player(PlayerRef::ActivePlayer), idle));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        static_abilities: vec![stat(
            "Whenever a player loses one or more unspent mana, each of that player's opponents creates a Treasure token.",
            StaticEffect::UnspentManaBecomesOpponentsTreasure,
        )],
        triggered_abilities: vec![burn],
        ..creature("Mana Max, Afterburner", cost(&[generic(3), r()]), vec![C::Human, C::Survivor, C::Pilot], 4, 4)
    }
}
