//! Playtest cards with a secret, a list to check off or a step out of its place. Tests in `tests/recent_b/playtest_r.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword, Predicate,
    SelectionRequirement as R, Supertype, TriggeredAbility,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, eminence, etb};
use crate::effect::{Effect, PlayerRef, Selector, StaticEffect, Value};
use crate::game::types::TurnStep;
use crate::mana::{b, cost, g, generic, r, u, w};

/// "You and an opponent each choose a number": yours is the source's own, theirs `Value::ChosenNumber`, inside `then`.
fn two_numbers(least: u32, most: u32, prompt: &str, then: Effect) -> Effect {
    let theirs = Effect::PlayerChoosesNumber {
        who: player(PlayerRef::ChosenPlayerOfSource),
        prompt: prompt.into(),
        max: n(most as i32),
        then: Box::new(then),
        uncapped: false,
    };
    seq(vec![
        Effect::ChooseNumberForSource { max: most, pays_life: false, min: least, own_creature_pt: false },
        an_opponent(theirs),
    ])
}

/// Power Level Analyzer — {3} 0/0. You and an opponent each name a number from 1 to 10: a +1/+1 counter for each between them,
/// or seven for the same one.
pub fn power_level_analyzer() -> CardDefinition {
    let (yours, theirs) = (|| Value::ChosenNumberOfSource, || Value::ChosenNumber);
    let apart = || Value::Max(arc(Value::Diff(arc(yours()), arc(theirs()))), arc(Value::Diff(arc(theirs()), arc(yours()))));
    let plus = |amount| Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount };
    let rate = Effect::If {
        cond: Predicate::ValueEquals(yours(), theirs()),
        then: Box::new(plus(n(7))),
        else_: Box::new(plus(apart())),
    };
    also(
        CardType::Artifact,
        CardDefinition {
            as_enters_effect: Some(two_numbers(1, 10, "How strong is this deck, from 1 to 10?", rate)),
            ..creature("Power Level Analyzer", cost(&[generic(3)]), vec![C::Construct], 0, 0)
        },
    )
}

/// Six-y Beast — {3}{R} 0/0 with up to six +1/+1 counters of your choice; an opponent who guesses how many has it sacrificed.
pub fn six_y_beast() -> CardDefinition {
    let guessed = seq(vec![
        Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ChosenNumberOfSource },
        when(Predicate::ValueEquals(Value::ChosenNumberOfSource, Value::ChosenNumber), Effect::SacrificeSource),
    ]);
    CardDefinition {
        as_enters_effect: Some(two_numbers(0, 6, "How many counters are on Six-y Beast?", guessed)),
        ..creature("Six-y Beast", cost(&[generic(3), r()]), vec![C::Beast], 0, 0)
    }
}

/// Creepy Crawler — {3}{B} 2/4 menace, reach. Connects with a player afraid of you: they discard, you draw. A Horror, Nightmare,
/// enchantment or face-down creature of yours that is still about must have entered or attacked this turn.
pub fn creepy_crawler() -> CardDefinition {
    let scary = kind(C::Horror).or(kind(C::Nightmare)).or(R::Enchantment).or(R::FaceDown.and(R::Creature));
    let afraid = Predicate::SelectorExists(each(yours(scary.and(R::EnteredThisTurn.or(R::AttackedThisTurn)))));
    let fright = seq(vec![discards(player(PlayerRef::Target(0)), 1, false), draw(1)]);
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Reach],
        triggered_abilities: vec![filtered(on_self(EventKind::DealsCombatDamageToPlayer, fright), afraid)],
        ..creature("Creepy Crawler", cost(&[generic(3), b()]), vec![C::Spider], 2, 4)
    }
}

/// Map to Lorthos's Temple — {U}. An artifact, a Merfolk, an instant or sorcery: each once, and it is a Lorthos.
pub fn map_to_lorthoss_temple() -> CardDefinition {
    // A counter of its own is the tick beside each line.
    let (gear, merfolk, ritual) = (CounterType::Component, CounterType::Tide, CounterType::Ritual);
    let ticked = |k| Predicate::SourceHasCountersAtLeast { counter: k, n: 1 };
    let found = move || {
        let all = Predicate::All([gear, merfolk, ritual].map(ticked).into());
        let lorthos = Effect::TokenOfRandomCard { filter: named("Lorthos, the Tidemaker") };
        when(all, seq(vec![Effect::SacrificeSource, lorthos]))
    };
    let tick = |k, t: TriggeredAbility| {
        let once = seq(vec![put(Selector::This, k, 1), found()]);
        TriggeredAbility { effect: when(not(ticked(k)), once), ..t }
    };
    let arrives = |f| filtered(on(EventKind::EntersBattlefield, EventScope::YourControl, Effect::Noop), subject(f));
    CardDefinition {
        triggered_abilities: vec![
            tick(gear, arrives(R::Artifact)),
            tick(merfolk, arrives(kind(C::Merfolk))),
            tick(ritual, you_cast(R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)), Effect::Noop)),
        ],
        ..card("Map to Lorthos's Temple", cost(&[u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Niv-Mizzet's Diary — {3}{U}{R} Book. Instants and sorceries are exiled with it as they resolve. Upkeep: you may cast a copy
/// of one for free; with three there, it is Niv-Mizzet, the Firemind.
pub fn niv_mizzets_diary() -> CardDefinition {
    let reread = may(
        "Cast a copy of a card in the diary for free?",
        choose_one_then(Selector::CardExiledWithSource, PlayerRef::You, Effect::CopyCardAndCastFree { what: chosen_one() }),
    );
    let niv = Effect::TokenOfRandomCard { filter: named("Niv-Mizzet, the Firemind") };
    let full = when(
        Predicate::ValueAtLeast(Value::CardsExiledWithSourceCount, n(3)),
        seq(vec![Effect::SacrificeSource, niv]),
    );
    let mut d = CardDefinition {
        static_abilities: vec![stat(
            "Whenever a player casts an instant or sorcery spell, exile it as it resolves.",
            StaticEffect::ExileResolvingInstantsAndSorceries,
        )],
        triggered_abilities: vec![upkeep(seq(vec![reread, full]))],
        ..card("Niv-Mizzet's Diary", cost(&[generic(3), u(), r()]), CardType::Artifact, Effect::Noop)
    };
    d.subtypes.artifact_subtypes.push(ArtifactSubtype::Book);
    d
}

/// Untap, Upkeep, Draw — {1}{U} sorcery. After this phase comes another untap, upkeep or draw step; entwine {3}.
pub fn untap_upkeep_draw() -> CardDefinition {
    let step = |step| Effect::AdditionalStepAfterPhase { step };
    CardDefinition {
        keywords: vec![Keyword::Entwine(cost(&[generic(3)]))],
        ..sorcery(
            "Untap, Upkeep, Draw",
            cost(&[generic(1), u()]),
            Effect::ChooseMode(vec![step(TurnStep::Untap), step(TurnStep::Upkeep), step(TurnStep::Draw)]),
        )
    }
}

/// Jiffy, Vehicle Repairer — {R}{W} 3/2. Vehicles in your graveyard have jump-start, and nothing you jump-start is exiled.
pub fn jiffy_vehicle_repairer() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        static_abilities: vec![
            stat(
                "Vehicles in your graveyard have jump-start.",
                StaticEffect::GraveyardCardsHaveJumpStart { filter: R::HasArtifactSubtype(ArtifactSubtype::Vehicle) },
            ),
            stat("Spells you cast with jump-start aren't exiled.", StaticEffect::JumpStartDoesntExile),
        ],
        ..creature("Jiffy, Vehicle Repairer", cost(&[r(), w()]), vec![C::Dwarf, C::Artificer], 3, 2)
    }
}

/// The Highland Runner — {4}{W}{W} 6/6, ready to run. Enters, or your first upkeep with it in the command zone: everyone may be
/// at 20 life, and your commanders are ordinary cards in your library.
pub fn the_highland_runner() -> CardDefinition {
    let race = || {
        may(
            "Have each player's life total become 20, and shuffle your commanders into your library for good?",
            seq(vec![Effect::SetLifeTotal { who: player(PlayerRef::EachPlayer), amount: n(20) }, Effect::RetireCommanders]),
        )
    };
    let first = Predicate::ValueAtMost(Value::TurnsBegunBy(PlayerRef::You), n(1));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::PartnerLabel("Ready to run".into())],
        triggered_abilities: vec![etb(race()), eminence(filtered(upkeep(race()), first))],
        ..creature("The Highland Runner", cost(&[generic(4), w(), w()]), vec![C::Elk, C::Gamer], 6, 6)
    }
}

/// A battle its controller protects and an opponent may take.
fn control_point(name: &'static str, mana: crate::mana::ManaCost, defense: u32) -> CardDefinition {
    CardDefinition {
        subtypes: crate::card::Subtypes { battle_subtypes: vec![crate::card::BattleSubtype::ControlPoint], ..Default::default() },
        defense,
        ..card(name, mana, CardType::Battle, Effect::Noop)
    }
}

/// Occupation of Kulrath — {1}{R} Control Point, defense 2. Enters: rummage. {T}: {R}.
pub fn occupation_of_kulrath() -> CardDefinition {
    let rummage = Effect::MayDiscard { description: "Discard a card to draw a card?".into(), count: n(1), then: Box::new(draw(1)), else_: None };
    CardDefinition {
        triggered_abilities: vec![etb(rummage)],
        activated_abilities: vec![tap_act(cost(&[]), mana_of(vec![crate::mana::Color::Red]))],
        ..control_point("Occupation of Kulrath", cost(&[generic(1), r()]), 2)
    }
}

/// Occupation of Llanowar — {1}{G} Control Point, defense 4. Your combat: a +1/+1 counter on a creature of yours.
pub fn occupation_of_llanowar() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![super::alchemy_kit::begin_combat(grow(tgt(yours(R::Creature)), 1))],
        ..control_point("Occupation of Llanowar", cost(&[generic(1), g()]), 4)
    }
}
