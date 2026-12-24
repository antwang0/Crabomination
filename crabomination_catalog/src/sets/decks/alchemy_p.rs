//! Magic: The Gathering Arena's own cards printed since `alchemy_o`. Tests in `tests/recent_b/restricted.rs`.

use super::alchemy_kit::{conjure, conjure_n, into_library, legend, on_the_draw, onto_battlefield, once_per_batch};
use super::cmdr_kit::{
    arc, card, creature, each, filtered, gain, kind, may, mint, n, named, on,
    only_if, put, seq, stat, subject, tap_act, theirs, when, yours,
};
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CaseData, CounterType, CreatureType as C, EnchantmentSubtype,
    EventKind, EventScope, Keyword, Predicate, SelectionRequirement as R, Subtypes, Supertype,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, etb};
use crate::effect::{DelayedTriggerKind, Effect, LibraryPosition, ManaPayload, PlayerRef, Selector, StaticEffect, ZoneDest};
use crate::mana::{Color, b, cost, g, generic, r, u, w};
use crate::sets::{enters_tapped, tap_add};

fn draw(count: i32) -> Effect {
    Effect::Draw { who: Selector::You, amount: n(count) }
}

/// Abyssal Lotus — {0}, tapped. Descend 8 — {T}, exile it: three mana of any one color.
pub fn abyssal_lotus() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![only_if(
            Predicate::DescendActive { who: PlayerRef::You, count: 8 },
            ActivatedAbility {
                exile_self_cost: true,
                ..tap_act(
                    cost(&[]),
                    Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(n(3)) },
                )
            },
        )],
        ..card("Abyssal Lotus", cost(&[generic(0)]), CardType::Artifact, Effect::Noop)
    }
}

/// Calmwater Mentor — {2}{W}{W} 3/2. Enters: you may search for up to two creature cards of power 2 or less.
pub fn calmwater_mentor() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Search for up to two creature cards with power 2 or less?",
            Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::Creature.and(R::PowerAtMost(2)),
                to: ZoneDest::Hand(PlayerRef::You),
                count: n(2),
            },
        ))],
        ..creature("Calmwater Mentor", cost(&[generic(2), w(), w()]), vec![C::Seal, C::Monk], 3, 2)
    }
}

/// Goramou the Coral-Taken — {1}{R}{G} 3/4. Enters: a Blood. You discard land cards: you may exile one, which enters tapped at
/// the next end step.
pub fn goramou_the_coral_taken() -> CardDefinition {
    let discarded = Selector::MatchingAmong {
        inner: arc(Selector::BoundTriggerBatch),
        filter: R::Land.and(R::InYourGraveyard),
    };
    let sink = when(
        Predicate::SelectorExists(discarded.clone()),
        may(
            "Exile a land you discarded, to enter tapped at the next end step?",
            choose_one_then(
                discarded,
                PlayerRef::You,
                seq(vec![
                    Effect::Exile { what: chosen_one() },
                    Effect::DelayUntilWithCapture {
                        kind: DelayedTriggerKind::NextEndStep,
                        capture: chosen_one(),
                        body: Box::new(Effect::Move { what: Selector::Target(0), to: onto_battlefield(true) }),
                    },
                ]),
            ),
        ),
    );
    CardDefinition {
        triggered_abilities: vec![
            etb(mint(n(1), crabomination_base::tokens::blood_token())),
            once_per_batch(filtered(
                on(
                    EventKind::CardDiscarded,
                    EventScope::YourControl,
                    Effect::WithTriggerBatch { body: Box::new(sink), ids: vec![] },
                ),
                subject(R::Land),
            )),
        ],
        ..legend(creature("Goramou the Coral-Taken", cost(&[generic(1), r(), g()]), vec![C::Shark], 3, 4))
    }
}

/// Ring of Unity — {7}. Artifacts you control have "{T}: Add {C}{C}."
pub fn ring_of_unity() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Artifacts you control have \"{T}: Add {C}{C}.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(yours(R::Artifact)),
                ability: tap_act(
                    cost(&[]),
                    Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colorless(n(2)) },
                ),
                condition: None,
            },
        )],
        ..card("Ring of Unity", cost(&[generic(7)]), CardType::Artifact, Effect::Noop)
    }
}

/// Shimmering Citadel — tapped land. {T}: {W} or {U}. Exhaust — {3}{W}{U}, {T}: two cards, 1 life, and a depletion counter.
pub fn shimmering_citadel() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![
            tap_add(Color::White),
            tap_add(Color::Blue),
            ActivatedAbility {
                exhaust: true,
                ..tap_act(
                    cost(&[generic(3), w(), u()]),
                    seq(vec![draw(2), gain(1), put(Selector::This, CounterType::Depletion, 1)]),
                )
            },
        ],
        ..card("Shimmering Citadel", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Tecton, Malignant Ruin — {6}{B}{B} 5/5 menace, deathtouch, {1} less for each permanent card in your graveyard. You
/// sacrifice another permanent: draw a card.
pub fn tecton_malignant_ruin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Deathtouch],
        static_abilities: vec![stat(
            "This spell costs {1} less to cast for each permanent card in your graveyard.",
            StaticEffect::SelfCostReducedPerGraveyardCardMatching { filter: R::PermanentCard, per: 1 },
        )],
        triggered_abilities: vec![filtered(
            on(EventKind::PermanentSacrificed, EventScope::YourControl, draw(1)),
            subject(R::OtherThanSource),
        )],
        ..legend(creature(
            "Tecton, Malignant Ruin",
            cost(&[generic(6), b(), b()]),
            vec![C::Elemental, C::Kraken],
            5,
            5,
        ))
    }
}

/// Case of the Lost Witness — {1}{U}. Enters: four Fblthps shuffled into your library, and a card. Solved by a legendary
/// Homunculus: play lands and cast spells off your library.
pub fn case_of_the_lost_witness() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Case], ..Default::default() },
        triggered_abilities: vec![etb(seq(vec![
            conjure_n("Fblthp, the Lost", 4, into_library(LibraryPosition::Shuffled)),
            draw(1),
        ]))],
        case: Some(Box::new(CaseData {
            to_solve: super::cmdr_kit::control(kind(C::Homunculus).and(R::HasSupertype(Supertype::Legendary))),
            solved_triggered: vec![],
            solved_activated: vec![],
            solved_static: vec![
                stat("You may look at the top card of your library any time.", StaticEffect::MayLookAtOwnLibraryTop),
                stat(
                    "You may play lands and cast spells from the top of your library.",
                    StaticEffect::PlayFromLibraryTop { filter: R::Any },
                ),
            ],
        })),
        ..card("Case of the Lost Witness", cost(&[generic(1), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Euru, Acorn Scrounger — {2}{B}{G} 3/3. Enters: you may forage for a Chitterspitter. Squirrels of yours connect: you may
/// sacrifice a token for an acorn counter on each of them.
pub fn euru_acorn_scrounger() -> CardDefinition {
    const SPITTER: &str = "Chitterspitter";
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Forage {
                then: Box::new(Effect::ReflexiveTrigger { body: Box::new(conjure(SPITTER, onto_battlefield(false))) }),
            }),
            once_per_batch(filtered(
                on(
                    EventKind::DealsCombatDamageToPlayer,
                    EventScope::YourControl,
                    Effect::MaySacrifice {
                        description: "Sacrifice a token?".into(),
                        filter: R::IsToken,
                        count: n(1),
                        then: Box::new(put(each(yours(named(SPITTER))), CounterType::Acorn, 1)),
                        else_: None,
                    },
                ),
                subject(kind(C::Squirrel)),
            )),
        ],
        ..legend(creature(
            "Euru, Acorn Scrounger",
            cost(&[generic(2), b(), g()]),
            vec![C::Squirrel, C::Soldier],
            3,
            3,
        ))
    }
}

/// Perforator Crocodile — {3}{B}{B}{B} 6/5, cycling {1}{B}. Enters: a Stab Wound conjured onto each creature your opponents
/// control.
pub fn perforator_crocodile() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(1), b()]))],
        triggered_abilities: vec![etb(Effect::ForEach {
            selector: each(theirs(R::Creature)),
            body: Box::new(conjure("Stab Wound", ZoneDest::BattlefieldAttached { host: arc(Selector::TriggerSource) })),
        })],
        ..creature("Perforator Crocodile", cost(&[generic(3), b(), b(), b()]), vec![C::Crocodile], 6, 5)
    }
}

/// Forsaken Crossroads — tapped land of a chosen color. Enters: scry 1, or on the draw untap it instead.
pub fn forsaken_crossroads() -> CardDefinition {
    let scry = || Effect::Scry { who: PlayerRef::You, amount: n(1) };
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        as_enters_effect: Some(Effect::ChooseColorForSelf),
        triggered_abilities: vec![etb(Effect::If {
            cond: on_the_draw(),
            then: Box::new(Effect::MayDoElse {
                description: "Untap this land instead of scrying?".into(),
                body: Box::new(super::cmdr_kit::untap(Selector::This)),
                else_: Box::new(scry()),
            }),
            else_: Box::new(scry()),
        })],
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::ChosenColorOfSource },
        )],
        ..card("Forsaken Crossroads", cost(&[]), CardType::Land, Effect::Noop)
    }
}
