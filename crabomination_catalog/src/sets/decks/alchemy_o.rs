//! Magic: The Gathering Arena's own cards that act from exile, remember their
//! last combat, or watch counters go. Tests in `tests/recent_b/alchemy_j.rs`.

use super::alchemy_books as books;
use super::alchemy_kit::*;
use super::cmdr_kit::{
    arc, card, creature, discards, end_step, filtered, how_many, kind, mint, n, on, put, seq, shed, tgt, token,
    up_to, when, you_cast, yours,
};
use crate::card::{
    Adventure, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword,
    Predicate, SelectionRequirement as R, TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::on_attack;
use crate::effect::{
    Conjured, Duration, Effect, KeywordAct, Perpetual, Selector, TriggerZone, Value, ZoneDest,
};
use crate::mana::{Color, cost, g, generic, r, u, w, b};

/// `t` from exile (CR 113.6).
fn while_exiled(mut t: TriggeredAbility) -> TriggeredAbility {
    t.event.zone = TriggerZone::WhileExiled;
    t
}

/// "[t]. This ability also triggers if this card is in exile."
fn in_exile_too(t: TriggeredAbility) -> Vec<TriggeredAbility> {
    vec![t.clone(), while_exiled(t)]
}

/// Accident-Prone Apprentice // Amphibian Accident — {1}{R} 1/1. A noncreature spell of yours, even from exile: it
/// perpetually gets +1/+1. {1}{U} Instant — Adventure: a creature is a blue 1/1 Frog without abilities this turn.
pub fn accident_prone_apprentice() -> CardDefinition {
    let frog = seq(vec![
        Effect::LoseAllAbilities { what: tgt(R::Creature), duration: Duration::EndOfTurn },
        Effect::SetBasePT {
            what: Selector::Target(0),
            power: n(1),
            toughness: n(1),
            duration: Duration::EndOfTurn,
        },
        Effect::BecomeColor {
            what: Selector::Target(0),
            colors: vec![Color::Blue],
            duration: Duration::EndOfTurn,
            additive: false,
        },
        Effect::BecomeCreatureType {
            what: Selector::Target(0),
            creature_types: vec![C::Frog],
            duration: Duration::EndOfTurn,
        },
    ]);
    CardDefinition {
        triggered_abilities: in_exile_too(you_cast(R::Noncreature, perpetual_pump(Selector::This, 1, 1))),
        adventure: Some(Box::new(Adventure {
            name: "Amphibian Accident",
            cost: cost(&[generic(1), u()]),
            card_types: vec![CardType::Instant],
            effect: frog,
        })),
        ..creature("Accident-Prone Apprentice", cost(&[generic(1), r()]), vec![C::Otter, C::Wizard], 1, 1)
    }
}

/// Albiorix, Goose Tyrant // Wild Goose Chase — {1}{G}{U} 3/3 flying, trample, ward {1}. You sacrifice a token, even with it
/// in exile: it perpetually gets +1/+1. {G}{U} Instant — Adventure: draw two, discard two, a Food.
pub fn albiorix_goose_tyrant() -> CardDefinition {
    let honk = filtered(
        on(EventKind::PermanentSacrificed, EventScope::YourControl, perpetual_pump(Selector::This, 1, 1)),
        super::cmdr_kit::subject(R::IsToken),
    );
    let chase = seq(vec![
        draw_n(2),
        discards(Selector::You, 2, false),
        mint(n(1), crabomination_base::tokens::food_token()),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample, Keyword::Ward(WardCost::generic(1))],
        triggered_abilities: in_exile_too(honk),
        adventure: Some(Box::new(Adventure {
            name: "Wild Goose Chase",
            cost: cost(&[g(), u()]),
            card_types: vec![CardType::Instant],
            effect: chase,
        })),
        ..legend(creature("Albiorix, Goose Tyrant", cost(&[generic(1), g(), u()]), vec![C::Bird], 3, 3))
    }
}

/// Steady Tortoise // Harried Dash — {4}{G} 3/3 ward {2}. You attack, even with it in exile: it perpetually gets +1/+1. {R}
/// Sorcery — Adventure: a hasty 1/1 Rabbit.
pub fn steady_tortoise() -> CardDefinition {
    let plod = on(EventKind::YouAttack, EventScope::YourControl, perpetual_pump(Selector::This, 1, 1));
    let dash = seq(vec![
        mint(n(1), token("Rabbit", 1, 1, vec![Color::White], vec![C::Rabbit])),
        super::cmdr_kit::grant_eot(Selector::LastCreatedToken, Keyword::Haste),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::generic(2))],
        triggered_abilities: in_exile_too(plod),
        adventure: Some(Box::new(Adventure {
            name: "Harried Dash",
            cost: cost(&[r()]),
            card_types: vec![CardType::Sorcery],
            effect: dash,
        })),
        ..creature("Steady Tortoise", cost(&[generic(4), g()]), vec![C::Turtle], 3, 3)
    }
}

/// Hex, Kellan's Companion — {1}{G} 1/1 haste. An Adventure spell of yours, even with it in exile: it perpetually gets +1/+1
/// and goes to fetch, exiled with a counter. A spell cast from exile brings it back.
pub fn hex_kellans_companion() -> CardDefinition {
    let tale = |then: Vec<Effect>| {
        let grown = std::iter::once(perpetual_pump(Selector::This, 1, 1)).chain(then).collect();
        filtered(
            on(EventKind::SpellCast, EventScope::YourControl, seq(grown)),
            Predicate::CastSpellIsAdventure,
        )
    };
    let fetch = when(
        Predicate::SourceOnBattlefield,
        seq(vec![Effect::Exile { what: Selector::This }, put(Selector::This, CounterType::Fetch, 1)]),
    );
    let back = when(
        Predicate::EntityMatches { what: Selector::This, filter: R::WithCounter(CounterType::Fetch) },
        Effect::Move { what: Selector::This, to: onto_battlefield(false) },
    );
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![
            tale(vec![fetch]),
            while_exiled(tale(vec![])),
            while_exiled(filtered(
                on(EventKind::SpellCast, EventScope::YourControl, back),
                Predicate::CastSpellFromExile,
            )),
        ],
        ..legend(creature("Hex, Kellan's Companion", cost(&[generic(1), g()]), vec![C::Dog], 1, 1))
    }
}

/// "At the beginning of your upkeep, if this card is exiled, …"
fn exiled_upkeep(effect: Effect) -> TriggeredAbility {
    while_exiled(super::cmdr_kit::upkeep(effect))
}

/// Darigaaz, Shivan Champion — {2}{B}{R}{G} 5/5 flier. Your end step: a random Dragon from its spellbook into exile, face
/// down under three egg counters; one goes each of your upkeeps, and the last hatches it.
pub fn darigaaz_shivan_champion() -> CardDefinition {
    let eggs = Value::CountersOn { what: arc(Selector::This), kind: CounterType::Egg };
    let brood = exiled_upkeep(seq(vec![
        shed(Selector::This, CounterType::Egg, 1),
        when(
            Predicate::ValueAtMost(eggs, n(0)),
            Effect::Move { what: Selector::This, to: onto_battlefield(false) },
        ),
    ]));
    let lay = seq(vec![
        conjures(Conjured::RandomFrom(book(books::DARIGAAZ)), n(1), ZoneDest::Exile),
        put(Selector::LastMoved, CounterType::Egg, 3),
        perpetual_trigger(Selector::LastMoved, brood),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![end_step(lay)],
        ..legend(creature(
            "Darigaaz, Shivan Champion",
            cost(&[generic(2), b(), r(), g()]),
            vec![C::Dragon],
            5,
            5,
        ))
    }
}

/// Tawnos Endures — {W} Instant. Exile a creature; each of its owner's upkeeps it perpetually gets +1/+1, then may come
/// back.
pub fn tawnos_endures() -> CardDefinition {
    let back = Effect::Move { what: Selector::This, to: onto_battlefield(false) };
    let mend = exiled_upkeep(seq(vec![
        perpetual_pump(Selector::This, 1, 1),
        super::cmdr_kit::may("Put it onto the battlefield?", back),
    ]));
    card(
        "Tawnos Endures",
        cost(&[w()]),
        CardType::Instant,
        seq(vec![Effect::Exile { what: tgt(R::Creature) }, perpetual_trigger(Selector::Target(0), mend)]),
    )
}

/// By Elspeth's Command — {2}{W} Enchantment. Your combat, one not chosen last time: a Soldier perpetually gets +1/+1 and
/// flying; a Soldier card in your hand +1/+1 and vigilance; or a 1/1 Soldier artifact creature.
pub fn by_elspeths_command() -> CardDefinition {
    let drill = |k| Perpetual { pump: Some((n(1), n(1))), keywords: vec![k], ..Default::default() };
    let recruit = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Soldier", 1, 1, vec![], vec![C::Soldier])
    };
    CardDefinition {
        triggered_abilities: vec![begin_combat(Effect::ChooseModeUnlikeLast {
            modes: vec![
                up_to(
                    1,
                    R::Permanent.and(kind(C::Soldier)),
                    perpetually(Selector::Target(0), drill(Keyword::Flying)),
                ),
                choose_in_hand(kind(C::Soldier), |it| perpetually(it, drill(Keyword::Vigilance))),
                mint(n(1), recruit),
            ],
        })],
        ..card("By Elspeth's Command", cost(&[generic(2), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Yotian Courier — {U}{R} 2/2 flier. Attacks, one not chosen last time: a tapped Powerstone; or seek a nonland card of mana
/// value equal to your Powerstones.
pub fn yotian_courier() -> CardDefinition {
    let stones = how_many(yours(R::HasArtifactSubtype(ArtifactSubtype::Powerstone)));
    let stone =
        TokenDefinition { tapped: true, ..crabomination_base::tokens::powerstone_token() };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(Effect::ChooseModeUnlikeLast {
            modes: vec![mint(n(1), stone), seek_mv(R::Nonland, stones)],
        })],
        ..creature("Yotian Courier", cost(&[u(), r()]), vec![C::Human, C::Artificer], 2, 2)
    }
}

/// Cloudsculpt Armorer — {3}{U} 3/3. Enters: a shield counter on an artifact or creature. Counters leave a permanent of
/// yours: seek a nonland card.
pub fn cloudsculpt_armorer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            crate::effect::shortcut::etb(put(
                tgt(R::Artifact.or(R::Creature)),
                CounterType::Shield,
                1,
            )),
            on(
                EventKind::Performed(KeywordAct::CountersRemoved),
                EventScope::YourControl,
                seek(R::Nonland),
            ),
        ],
        ..creature("Cloudsculpt Armorer", cost(&[generic(3), u()]), vec![C::Jellyfish, C::Artificer], 3, 3)
    }
}
