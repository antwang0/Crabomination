//! More Mystery Booster playtest cards, and what the Unknown Event had left that one line of rules carries. Tests in
//! `tests/recent_b/playtest_p.rs`.

use super::alchemy_kit::{conjure_n, perpetually, saga};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType as C, EventKind, EventScope, Keyword, Predicate,
    SelectionRequirement as R, Supertype,
};
use crate::effect::shortcut::{etb, on_cast, on_you_attack};
use crate::effect::{
    Duration, Effect, LibraryPosition, ManaPayload, OpeningHandEffect, Perpetual, PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

/// Puresteel Angel — {8} 4/4 flying, indestructible. Enters: exiles the artifacts that have a color. Connects: an emblem that turns one loss into 20
/// life, no poison and a graveyard shuffled away.
pub fn puresteel_angel() -> CardDefinition {
    let emblem = Effect::CreateEmblem {
        who: PlayerRef::You,
        name: "Puresteel Angel".into(),
        triggered: vec![],
        statics: vec![stat("If you would lose the game, instead your life total becomes 20.", StaticEffect::EmblemSavesOnce)],
    };
    also(
        CardType::Artifact,
        CardDefinition {
            keywords: vec![Keyword::Flying, Keyword::Indestructible],
            triggered_abilities: vec![
                etb(Effect::Exile { what: each(R::Artifact.and(R::Colorless.negate())) }),
                on_self(EventKind::DealsCombatDamageToPlayer, emblem),
            ],
            ..creature("Puresteel Angel", cost(&[generic(8)]), vec![C::Angel], 4, 4)
        },
    )
}

/// Transcantation — {1}{R} instant. An instant or sorcery spell becomes a Lightning Bolt, aimed again by its controller.
pub fn transcantation() -> CardDefinition {
    let spell = R::IsSpellOnStack.and(R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)));
    let bolt = Effect::SpellBecomesCopyOf { what: tgt(spell), name: "Lightning Bolt".into() };
    instant("Transcantation", cost(&[generic(1), r()]), bolt)
}

/// Learned Learner — {U} 0/3. With a maximum hand size that isn't seven, {T}: draw a card.
pub fn learned_learner() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::MaxHandSizeIsOdd { who: PlayerRef::You },
            tap_act(ManaCost::default(), draw(1)),
        )],
        ..creature("Learned Learner", cost(&[u()]), vec![C::Octopus, C::Wizard], 0, 3)
    }
}

/// Time Sidewalk — {4}{U}{U}{U}{U} sorcery. An extra turn. From an opening hand: exile it, and four Time Walks go into your deck.
pub fn time_sidewalk() -> CardDefinition {
    let deck = ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Shuffled };
    CardDefinition {
        opening_hand: Some(OpeningHandEffect::ExileThen(conjure_n("Time Walk", 4, deck))),
        ..sorcery("Time Sidewalk", cost(&[generic(4), u(), u(), u(), u()]), Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) })
    }
}

/// Jeskai Baller — {2}{W} 2/3. Cast: a 1/1 Athlete. Rebound, on a creature.
pub fn jeskai_baller() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Rebound],
        triggered_abilities: vec![on_cast(mint(n(1), token("Athlete", 1, 1, vec![Color::White], vec![C::Athlete])))],
        ..creature("Jeskai Baller", cost(&[generic(2), w()]), vec![C::Human, C::Athlete], 2, 3)
    }
}

/// Rule with an Even Hand — a conspiracy: no attack of an odd number. You attack: a creature's power doubles this turn.
pub fn rule_with_an_even_hand() -> CardDefinition {
    let double = Effect::DoublePower { what: tgt(R::Creature), times: n(1), duration: Duration::EndOfTurn };
    CardDefinition {
        static_abilities: vec![stat("You can't attack with an odd number of creatures.", StaticEffect::ControllerAttacksInEvenNumbers)],
        triggered_abilities: vec![on_you_attack(double)],
        ..card("Rule with an Even Hand", cost(&[]), CardType::Conspiracy, Effect::Noop)
    }
}

/// The Many Deeds of Belzenlok — {1}{B} Saga. Each chapter exiles up to one Saga card from a graveyard and does that chapter of it.
pub fn the_many_deeds_of_belzenlok() -> CardDefinition {
    let old = || R::HasEnchantmentSubtype(crate::card::EnchantmentSubtype::Saga).from_any_graveyard();
    let deed = |chapter| {
        let steps = vec![Effect::Exile { what: Selector::Target(0) }, Effect::CopyChapterOf { what: Selector::Target(0), chapter }];
        (chapter, up_to(1, old(), seq(steps)))
    };
    saga("The Many Deeds of Belzenlok", cost(&[generic(1), b()]), vec![deed(1), deed(2), deed(3)])
}

/// Fear of Forgetting Names — {3}{U} 3/4. Enters: a creature loses its name. Yours have protection from the nameless.
pub fn fear_of_forgetting_names() -> CardDefinition {
    let mut d = CardDefinition {
        triggered_abilities: vec![etb(Effect::BecomeNamed { what: tgt(R::Creature), name: "" })],
        static_abilities: vec![stat(
            "Creatures you control have protection from creatures with no names.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(R::Creature)),
                keyword: Keyword::ProtectionFromMatching(arc(R::Creature.and(R::NameLettersAtLeast(1).negate()))),
            },
        )],
        ..creature("Fear of Forgetting Names", cost(&[generic(3), u()]), vec![C::Nightmare], 3, 4)
    };
    d.card_types.insert(0, CardType::Enchantment);
    d
}

/// Frogkin Kidnapper — {1}{B} 2/1. Enters: a nonland card out of an opponent's hand, held in exile until its owner pays {3}.
pub fn frogkin_kidnapper() -> CardDefinition {
    let ransom = ActivatedAbility {
        from_exile: true,
        ..act(cost(&[generic(3)]), to_hand(Selector::This))
    };
    let taken = seq(vec![
        Effect::ExileChosenFromHand {
            from: tgt(R::OpponentPlayer),
            count: n(1),
            filter: R::Nonland,
            link_to_source: false,
            face_down: false,
        },
        perpetually(Selector::LastMoved, Perpetual { activated: vec![ransom], ..Default::default() }),
    ]);
    CardDefinition {
        triggered_abilities: vec![etb(taken)],
        ..creature("Frogkin Kidnapper", cost(&[generic(1), b()]), vec![C::Frog, C::Rogue], 2, 1)
    }
}

/// Barry's Land — a basic land of no color. {T}: {C}.
pub fn barrys_land() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Basic],
        activated_abilities: vec![tap_act(ManaCost::default(), add(ManaPayload::Colorless(n(1))))],
        ..card("Barry's Land", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Bear with Set's Mechanic — {1}{G} 2/2 vigilance. Aggressive: a second combat on your turn, for the aggressive alone.
pub fn bear_with_sets_mechanic() -> CardDefinition {
    let again = seq(vec![
        Effect::AdditionalCombatPhase { count: n(1) },
        Effect::AtTheAddedCombat {
            body: Box::new(Effect::GrantKeyword {
                what: each(yours(R::Creature.and(named("Bear with Set's Mechanic").negate()))),
                keyword: Keyword::CantAttack,
                duration: Duration::EndOfCombat,
            }),
        },
    ]);
    let first = both(your_turn(), Predicate::IsFirstCombatPhaseThisTurn);
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![filtered(on(EventKind::StepBegins(TurnStep::EndCombat), EventScope::YourControl, again), first)],
        ..creature("Bear with Set's Mechanic", cost(&[generic(1), g()]), vec![C::Bear], 2, 2)
    }
}

/// Incubation Triformer — {2}{B} 3/3. Enters: incubate 1. {3}: a transformed Phyrexian token of yours turns again, into a 3/3 Phyrexian Horror.
pub fn incubation_triformer() -> CardDefinition {
    let third = seq(vec![
        Effect::SetBasePT { what: tgt(yours(kind(C::Phyrexian).and(R::IsToken).and(R::IsTransformed))), power: n(3), toughness: n(3), duration: Duration::Permanent },
        Effect::BecomeCreatureType { what: Selector::Target(0), creature_types: vec![C::Phyrexian, C::Horror], duration: Duration::Permanent },
    ]);
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Incubate { who: PlayerRef::You, amount: n(1) })],
        activated_abilities: vec![act(cost(&[generic(3)]), third)],
        ..creature("Incubation Triformer", cost(&[generic(2), b()]), vec![C::Phyrexian, C::Cleric], 3, 3)
    }
}

/// You Compleat Me — {1}{B}{B} sorcery. Ten life at most, now and for good; and an emblem with "Pay 2 life: any color" and a Phyrexian Arena.
pub fn you_compleat_me() -> CardDefinition {
    let high = Predicate::ValueAtLeast(Value::LifeOf(PlayerRef::You), n(11));
    let oil = ActivatedAbility {
        life_cost: 2,
        emblem_ability: true,
        from_command_zone: true,
        ..act(ManaCost::default(), add(ManaPayload::AnyOneColor(n(1))))
    };
    let emblem = Effect::CreateEmblem {
        who: PlayerRef::You,
        name: "You Compleat Me".into(),
        triggered: vec![upkeep(seq(vec![draw(1), lose(Selector::You, 1)]))],
        statics: vec![
            stat("Your maximum life total is 10.", StaticEffect::ControllerLifeCap(10)),
            stat("Pay 2 life: Add one mana of any color.", StaticEffect::EmblemHasAbility { ability: Box::new(oil) }),
        ],
    };
    let ten = when(high, Effect::SetLifeTotal { who: Selector::You, amount: n(10) });
    sorcery("You Compleat Me", cost(&[generic(1), b(), b()]), seq(vec![ten, emblem]))
}
