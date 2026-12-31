//! Remaining real STX (Strixhaven 2021) printed cards — final sweep. These
//! ride existing primitives plus the new `SelectionRequirement::EnteredThisTurn`
//! and `Duration::Permanent` land-animation. Each ships with a test in
//! `crate::tests::stx`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, Effect, EventKind,
    EventScope, EventSpec, Keyword, LoyaltyAbility, MayPlayDuration, PlaneswalkerSubtype,
    Predicate, SelectionRequirement, Selector, StaticAbility, StaticEffect, Subtypes, Supertype,
    TokenDefinition, TriggeredAbility, Value, WardCost, Zone,
};
use crate::effect::shortcut::{dies_gain_life, draw, etb, magecraft, target_filtered};
use crate::effect::{DelayedTriggerKind, Duration, LibraryPosition, PlayerRef, ZoneDest};
use crate::mana::{Color, b, cost, g, generic, r, u, w, x};

/// Emergent Sequence — {1}{G} Sorcery. Search your library for a basic land,
/// put it onto the battlefield tapped, then shuffle. That land becomes a 0/0
/// green-and-blue Fractal creature that's still a land. Put a +1/+1 counter on
/// it for each land you had enter under your control this turn.
pub fn emergent_sequence() -> CardDefinition {
    CardDefinition {
        name: "Emergent Sequence",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::Search {
                who: PlayerRef::You,
                filter: SelectionRequirement::IsBasicLand,
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: true,
                },
            },
            crate::effect::shortcut::colored_animation(Effect::BecomeCreature {
                what: Selector::LastMoved,
                power: Value::Const(0),
                toughness: Value::Const(0),
                creature_types: vec![CreatureType::Fractal],
                keywords: vec![],
                duration: Duration::Permanent,
            }, &[crate::mana::Color::Green, crate::mana::Color::Blue]),
            Effect::AddCounter {
                what: Selector::LastMoved,
                kind: crate::card::CounterType::PlusOnePlusOne,
                // A fetch land cracked this turn entered too.
                amount: Value::LandsEnteredThisTurn(PlayerRef::You),
            },
        ]),
        ..Default::default()
    }
}

/// Echoing Equation — {3}{U}{U} Sorcery, back face of Augmenter Pugilist.
/// Choose target creature you control. Each other creature you control
/// becomes a copy of it until end of turn, except they aren't legendary
/// (CR 707.2 / `Effect::BecomeCopyOfFor`).
fn echoing_equation() -> CardDefinition {
    CardDefinition {
        name: "Echoing Equation",
        cost: cost(&[generic(3), u(), u()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::BecomeCopyOfFor {
            // The resolver skips the copy source, giving "each other".
            what: Selector::EachPermanent(
                SelectionRequirement::Creature.and(SelectionRequirement::ControlledByYou),
            ),
            source: target_filtered(
                SelectionRequirement::Creature.and(SelectionRequirement::ControlledByYou),
            ),
            duration: Duration::EndOfTurn,
            non_legendary: true,
        },
        ..Default::default()
    }
}

/// Augmenter Pugilist — {1}{G}{G} 3/3 Troll Druid with trample. While you
/// control eight or more lands it gets +5/+5. // Echoing Equation.
pub fn augmenter_pugilist() -> CardDefinition {
    CardDefinition {
        name: "Augmenter Pugilist",
        cost: cost(&[generic(1), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Troll, CreatureType::Druid],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Trample],
        static_abilities: vec![StaticAbility {
            description: "As long as you control eight or more lands, this gets +5/+5.",
            effect: StaticEffect::PumpSelfIf {
                condition: crate::card::Predicate::SelectorCountAtLeast {
                    sel: Selector::EachPermanent(
                        SelectionRequirement::Land.and(SelectionRequirement::ControlledByYou),
                    ),
                    n: Value::Const(8),
                },
                power: 5,
                toughness: 5,
                keywords: vec![],
            },
        }],
        back_face: Some(Box::new(echoing_equation())),
        ..Default::default()
    }
}

/// Flamethrower Sonata — {1}{R} Sorcery, back face of Torrent Sculptor.
/// Discard a card, then draw a card. When you discard an instant or sorcery
/// card this way, deal damage equal to its mana value to target creature or
/// planeswalker you don't control. (A target is chosen on cast; the damage is
/// skipped when the discard isn't an instant/sorcery.)
fn flamethrower_sonata() -> CardDefinition {
    let is = SelectionRequirement::HasCardType(CardType::Instant)
        .or(SelectionRequirement::HasCardType(CardType::Sorcery));
    CardDefinition {
        name: "Flamethrower Sonata",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::Discard {
                who: Selector::You,
                amount: Value::Const(1),
                random: false,
            },
            draw(1),
            Effect::If {
                cond: Predicate::SelectorExists(Selector::DiscardedThisResolution {
                    filter: is.clone(),
                }),
                then: Box::new(Effect::DealDamage {
                    // "...target creature or planeswalker you don't control."
                    to: Selector::TargetFiltered {
                        slot: 0,
                        filter: SelectionRequirement::Creature
                            .or(SelectionRequirement::Planeswalker)
                            .and(SelectionRequirement::ControlledByYou.negate()),
                    },
                    amount: Value::ManaValueOf(std::sync::Arc::new(Selector::DiscardedThisResolution {
                        filter: is,
                    })),
                }),
                else_: Box::new(Effect::Noop),
            },
        ]),
        ..Default::default()
    }
}

/// Torrent Sculptor // Flamethrower Sonata — {2}{U}{U} 2/2 Merfolk Wizard with
/// Ward {2}. ETB: exile an instant or sorcery card from your graveyard and put
/// +1/+1 counters on this equal to half that card's mana value, rounded up.
pub fn torrent_sculptor() -> CardDefinition {
    let is = SelectionRequirement::HasCardType(CardType::Instant)
        .or(SelectionRequirement::HasCardType(CardType::Sorcery));
    CardDefinition {
        name: "Torrent Sculptor",
        cost: cost(&[generic(2), u(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Merfolk, CreatureType::Wizard],
            ..Default::default()
        },
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Ward(WardCost::generic(2))],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            // "Exile an instant or sorcery card" — your pick.
            crate::effect::shortcut::choose_one_then(
                Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: is },
                PlayerRef::You,
                Effect::Move { what: crate::effect::shortcut::chosen_one(), to: ZoneDest::Exile },
            ),
            // ceil(mv/2) = floor((mv+1)/2).
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::HalfDown(std::sync::Arc::new(Value::Sum(vec![
                    Value::ManaValueOf(std::sync::Arc::new(Selector::LastMoved)),
                    Value::Const(1),
                ]))),
            },
        ]))],
        back_face: Some(Box::new(flamethrower_sonata())),
        ..Default::default()
    }
}

/// Imbraham, Dean of Theory — {2}{U}{U} 3/3 Bird Wizard with flying (back of
/// Kianne). {X}{U}{U}, {T}: exile the top X cards of your library with a study
/// counter on each, then you may put a study-countered card you own in exile
/// into your hand.
fn imbraham_dean_of_theory() -> CardDefinition {
    CardDefinition {
        name: "Imbraham, Dean of Theory",
        cost: cost(&[generic(2), u(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Bird, CreatureType::Wizard],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[x(), u(), u()]),
            tap_cost: true,
            effect: Effect::Seq(vec![
                Effect::ExileTopWithCounters {
                    count: Value::XFromCost,
                    counter: CounterType::Study,
                },
                Effect::MayDo {
                    description: "Put a study-countered card you own in exile into your hand."
                        .into(),
                    body: Box::new(Effect::ReturnFromExileWithCounter {
                        counter: CounterType::Study,
                    }),
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Kianne, Dean of Substance // Imbraham, Dean of Theory — {2}{G} 2/2 Elf
/// Druid. {T}: exile the top card of your library — a land goes to your hand,
/// otherwise it stays exiled with a study counter. {4}{G}: create a 0/0 GU
/// Fractal with a +1/+1 counter for each different mana value among nonland
/// cards you own in exile with study counters.
pub fn kianne_dean_of_substance() -> CardDefinition {
    let fractal = TokenDefinition {
        name: "Fractal".into(),
        power: 0,
        toughness: 0,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Green, Color::Blue],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Fractal],
            ..Default::default()
        },
        ..Default::default()
    };
    CardDefinition {
        name: "Kianne, Dean of Substance",
        cost: cost(&[generic(2), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Elf, CreatureType::Druid],
            ..Default::default()
        },
        power: 2,
        toughness: 2,
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::StudyTopCard {
                    counter: CounterType::Study,
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(4), g()]),
                effect: Effect::Seq(vec![
                    Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Value::Const(1),
                        definition: std::sync::Arc::new(fractal.entering_with(CounterType::PlusOnePlusOne, Value::DistinctManaValuesInExileWithCounter {
                            counter: CounterType::Study,
                        })),
                    },
                ]),
                ..Default::default()
            },
        ],
        back_face: Some(Box::new(imbraham_dean_of_theory())),
        ..Default::default()
    }
}

/// Nassari, Dean of Expression — {3}{R}{R} 4/4 Efreet Shaman (back of Uvilda).
/// At your upkeep, exile the top card of each opponent's library; you may cast
/// those until end of turn, spending mana as though it were mana of any type.
/// Whenever you cast a spell from exile, put a +1/+1 counter on Nassari.
fn nassari_dean_of_expression() -> CardDefinition {
    CardDefinition {
        name: "Nassari, Dean of Expression",
        cost: cost(&[generic(3), r(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Efreet, CreatureType::Shaman],
            ..Default::default()
        },
        power: 4,
        toughness: 4,
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(crate::game::types::TurnStep::Upkeep),
                    EventScope::YourControl,
                ),
                effect: Effect::Seq(vec![
                    Effect::ExileTopAndGrantMayPlay {
                        who: PlayerRef::EachOpponent,
                        count: Value::Const(1),
                        duration: MayPlayDuration::EndOfThisTurn,
                        pay_any_color: true,
                        max_mana_value: None,
                        pay_own_cost: true,
                        uncast_penalty: None,
                    },
                    // "You may CAST": an exiled land can't be played.
                    Effect::RestrictMayPlayToCasting { what: Selector::ExiledThisResolution { filter: crate::card::SelectionRequirement::Any } },
                ]),
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                    .with_filter(Predicate::CastSpellFromExile),
                effect: Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::Const(1),
                },
            },
        ],
        ..Default::default()
    }
}

/// Uvilda, Dean of Perfection // Nassari, Dean of Expression — {2}{U} 2/2 Djinn
/// Wizard. {T}: you may exile an instant or sorcery from your hand with three
/// hone counters; it ticks down one per your upkeep and is castable from exile
/// for {4} less once the last comes off.
pub fn uvilda_dean_of_perfection() -> CardDefinition {
    CardDefinition {
        name: "Uvilda, Dean of Perfection",
        cost: cost(&[generic(2), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Djinn, CreatureType::Wizard],
            ..Default::default()
        },
        power: 2,
        toughness: 2,
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::HoneFromHand {
                count: Value::Const(3),
            },
            ..Default::default()
        }],
        back_face: Some(Box::new(nassari_dean_of_expression())),
        ..Default::default()
    }
}

/// Scholarship Sponsor — {3}{W} 3/3 Human Advisor. When it enters, each player
/// controlling fewer lands than the player with the most searches their library
/// for up to that many basic lands, puts them onto the battlefield tapped, then
/// shuffles.
pub fn scholarship_sponsor() -> CardDefinition {
    CardDefinition {
        name: "Scholarship Sponsor",
        cost: cost(&[generic(3), w()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Advisor],
            ..Default::default()
        },
        power: 3,
        toughness: 3,
        triggered_abilities: vec![etb(Effect::CatchUpBasicLands { target: None, tapped: true })],
        ..Default::default()
    }
}

/// Radiant Scrollwielder — {2}{R}{W} 2/4 Dwarf Cleric. Instant and sorcery
/// spells you control have lifelink. At the beginning of your upkeep, exile an
/// instant or sorcery card at random from your graveyard; you may cast it this
/// turn, and it's exiled instead if it would be put into a graveyard.
pub fn radiant_scrollwielder() -> CardDefinition {
    let is = SelectionRequirement::HasCardType(CardType::Instant)
        .or(SelectionRequirement::HasCardType(CardType::Sorcery));
    CardDefinition {
        name: "Radiant Scrollwielder",
        cost: cost(&[generic(2), r(), w()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Dwarf, CreatureType::Cleric],
            ..Default::default()
        },
        power: 2,
        toughness: 4,
        static_abilities: vec![StaticAbility {
            description: "Instant and sorcery spells you control have lifelink.",
            effect: StaticEffect::YourInstantSorcerySpellsHaveLifelink,
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(crate::game::types::TurnStep::Upkeep),
                EventScope::YourControl,
            ),
            effect: Effect::Seq(vec![
                Effect::Move {
                    what: Selector::TakeRandom {
                        inner: std::sync::Arc::new(Selector::CardsInZone {
                            who: PlayerRef::You,
                            zone: Zone::Graveyard,
                            filter: is,
                        }),
                        count: std::sync::Arc::new(Value::Const(1)),
                    },
                    to: ZoneDest::Exile,
                },
                Effect::GrantMayPlay {
                    what: Selector::LastMoved,
                    duration: MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: true,
                    pay_own_cost: true,
                    any_color: false,
                },
            ]),
        }],
        ..Default::default()
    }
}

/// 1/1 black-and-green Pest token with "When this token dies, you gain 1 life."
/// (Valentin's reflexive; distinct from SOS's attack-trigger Pest.)
fn valentin_pest_token() -> TokenDefinition {
    TokenDefinition {
        name: "Pest".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Black, Color::Green],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Pest],
            ..Default::default()
        },
        triggered_abilities: vec![dies_gain_life(1)],
        ..Default::default()
    }
}

/// Lisette, Dean of the Root — {2}{G}{G} 4/4 Human Druid (back of Valentin).
/// Whenever you gain life, you may pay {1}; if you do, put a +1/+1 counter on
/// each creature you control and those creatures gain trample until end of turn.
fn lisette_dean_of_the_root() -> CardDefinition {
    let yours = || {
        Selector::EachPermanent(
            SelectionRequirement::Creature.and(SelectionRequirement::ControlledByYou),
        )
    };
    CardDefinition {
        name: "Lisette, Dean of the Root",
        cost: cost(&[generic(2), g(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Druid],
            ..Default::default()
        },
        power: 4,
        toughness: 4,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LifeGained, EventScope::YourControl),
            effect: Effect::MayPay {
                description: "Pay {1}: +1/+1 counter on each creature you control + trample EOT."
                    .into(),
                mana_cost: cost(&[generic(1)]),
                body: Box::new(Effect::Seq(vec![
                    Effect::AddCounter {
                        what: yours(),
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::Const(1),
                    },
                    Effect::GrantKeyword {
                        what: yours(),
                        keyword: Keyword::Trample,
                        duration: Duration::EndOfTurn,
                    },
                ])),
                else_: None,
            },
        }],
        ..Default::default()
    }
}

/// Valentin, Dean of the Vein // Lisette, Dean of the Root — {B} 1/1 Legendary
/// Vampire Warlock with menace + lifelink. If a nontoken creature an opponent
/// controls would die, exile it instead; when you do, you may pay {2} to make a
/// 1/1 BG Pest with "when this dies, you gain 1 life."
pub fn valentin_dean_of_the_vein() -> CardDefinition {
    CardDefinition {
        name: "Valentin, Dean of the Vein",
        cost: cost(&[b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Vampire, CreatureType::Warlock],
            ..Default::default()
        },
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Menace, Keyword::Lifelink],
        static_abilities: vec![StaticAbility {
            description: "If a nontoken creature an opponent controls would die, exile it instead. \
                When you do, you may pay {2}: create a 1/1 BG Pest.",
            effect: StaticEffect::ExileDyingOpponentCreatures {
                when_you_do: Some(Box::new(Effect::MayPay {
                    description: "Pay {2} to create a 1/1 BG Pest.".into(),
                    mana_cost: cost(&[generic(2)]),
                    body: Box::new(Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Value::Const(1),
                        definition: std::sync::Arc::new(valentin_pest_token()),
                    }),
                    else_: None,
                })),
                tokens_too: false,
            },
        }],
        back_face: Some(Box::new(lisette_dean_of_the_root())),
        ..Default::default()
    }
}

/// Lukka, Wayward Bonder — {4}{R}{R} Lukka planeswalker (back of Mila), 5
/// loyalty. +1: you may discard a card; if you do, draw a card (two if a
/// creature card was discarded). −2: reanimate a creature card with haste,
/// exiled at your next upkeep. −7: an emblem firing power-damage on each
/// creature you control entering.
fn lukka_wayward_bonder() -> CardDefinition {
    CardDefinition {
        name: "Lukka, Wayward Bonder",
        cost: cost(&[generic(4), r(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![PlaneswalkerSubtype::Lukka],
            ..Default::default()
        },
        base_loyalty: 5,
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: Effect::MayDo {
                    description: "Discard a card; draw one (two if it was a creature).".into(),
                    body: Box::new(Effect::Seq(vec![
                        Effect::Discard {
                            who: Selector::You,
                            amount: Value::Const(1),
                            random: false,
                        },
                        Effect::If {
                            cond: Predicate::ValueAtLeast(
                                Value::CreatureCardsDiscardedThisEffect,
                                Value::Const(1),
                            ),
                            then: Box::new(draw(2)),
                            else_: Box::new(draw(1)),
                        },
                    ])),
                },
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -2,
                effect: Effect::Seq(vec![
                    Effect::Move {
                        what: target_filtered(SelectionRequirement::Creature.from_your_graveyard()),
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::You,
                            tapped: false,
                        },
                    },
                    Effect::GrantKeyword {
                        what: Selector::Target(0),
                        keyword: Keyword::Haste,
                        duration: Duration::EndOfTurn,
                    },
                    Effect::DelayUntil {
                        kind: DelayedTriggerKind::YourNextUpkeep,
                        body: Box::new(Effect::Exile {
                            what: Selector::Target(0),
                        }),
                    },
                ]),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -7,
                effect: Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Lukka, Wayward Bonder".into(),
                    statics: vec![],
                    triggered: vec![TriggeredAbility {
                        event: EventSpec::new(
                            EventKind::EntersBattlefield,
                            EventScope::YourControl,
                        )
                        .with_filter(Predicate::EntityMatches {
                            what: Selector::TriggerSource,
                            filter: SelectionRequirement::Creature,
                        }),
                        effect: Effect::DealDamage {
                            to: target_filtered(
                                SelectionRequirement::any_target(),
                            ),
                            amount: Value::PowerOf(std::sync::Arc::new(Selector::TriggerSource)),
                        },
                    }],
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Mila, Crafty Companion // Lukka, Wayward Bonder — {1}{W}{W} 2/3 Legendary
/// Fox. When an opponent attacks a planeswalker you control, add a loyalty
/// counter to each planeswalker you control; when a permanent you control
/// becomes the target of an opponent's spell or ability, you may draw a card.
pub fn mila_crafty_companion() -> CardDefinition {
    CardDefinition {
        name: "Mila, Crafty Companion",
        cost: cost(&[generic(1), w(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Fox],
            ..Default::default()
        },
        power: 2,
        toughness: 3,
        triggered_abilities: vec![
            // "Whenever an opponent attacks one or more planeswalkers you
            // control" — planeswalker-attack-only scope (attacks on the
            // player don't fire it).
            TriggeredAbility {
                // CR 603.2c — once per declaration however many attack
                // (ruling).
                event: EventSpec::new(
                    EventKind::Attacks,
                    EventScope::ControllerPlaneswalkerAttackedByOpponent,
                )
                .once_per_batch(),
                effect: Effect::AddCounter {
                    what: Selector::EachPermanent(
                        SelectionRequirement::Planeswalker
                            .and(SelectionRequirement::ControlledByYou),
                    ),
                    kind: CounterType::Loyalty,
                    amount: Value::Const(1),
                },
            },
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::BecameTarget,
                    EventScope::YourPermanentTargetedByOpponent,
                ),
                effect: Effect::MayDo {
                    description: "Draw a card.".into(),
                    body: Box::new(draw(1)),
                },
            },
        ],
        back_face: Some(Box::new(lukka_wayward_bonder())),
        ..Default::default()
    }
}

/// IS-cost-reduction static shared by the Rowan // Will scholars.
fn is_costs_one_less() -> StaticAbility {
    StaticAbility {
        description: "Instant and sorcery spells you cast cost {1} less to cast.",
        effect: StaticEffect::CostReduction {
            filter: SelectionRequirement::HasCardType(CardType::Instant)
                .or(SelectionRequirement::HasCardType(CardType::Sorcery)),
            amount: 1,
        },
    }
}

/// Will, Scholar of Frost — {4}{U} Will planeswalker (back of Rowan), 4 loyalty.
/// IS spells you cast cost {1} less. +1: up to one target creature has base 0/2 until your
/// next turn. −3: draw two. −7: exile up to five target permanents; each one's
/// controller creates a 4/4 blue and red Elemental (made as it is exiled, so
/// it names the controller the permanent had).
fn will_scholar_of_frost() -> CardDefinition {
    CardDefinition {
        name: "Will, Scholar of Frost",
        cost: cost(&[generic(4), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![PlaneswalkerSubtype::Will],
            ..Default::default()
        },
        static_abilities: vec![is_costs_one_less()],
        base_loyalty: 4,
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: Effect::OptionalTargets { min: 0, body: Box::new(Effect::SetBasePT {
                    what: target_filtered(SelectionRequirement::Creature),
                    power: Value::Const(0),
                    toughness: Value::Const(2),
                    duration: Duration::UntilNextTurn,
                }) },
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -3,
                effect: draw(2),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -7,
                effect: Effect::ApplyToTargets {
                    max_targets: 5,
                    min_targets: 0,
                    filter: SelectionRequirement::Permanent,
                    effect: Box::new(Effect::Seq(vec![
                        Effect::Exile { what: Selector::Target(0) },
                        Effect::CreateToken {
                            who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0))),
                            count: Value::ONE,
                            definition: std::sync::Arc::new(TokenDefinition {
                                name: "Elemental".into(),
                                power: 4,
                                toughness: 4,
                                colors: vec![Color::Blue, Color::Red],
                                card_types: vec![CardType::Creature],
                                subtypes: Subtypes {
                                    creature_types: vec![CreatureType::Elemental],
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        },
                    ])),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Rowan, Scholar of Sparks // Will, Scholar of Frost — {2}{R} Rowan
/// planeswalker, 2 loyalty. IS spells you cast cost {1} less. +1: deal 1 to each
/// opponent (3 instead if you've drawn three or more cards this turn). −4: an
/// emblem with "Whenever you cast an instant or sorcery spell, you may pay {2};
/// if you do, copy it and may choose new targets."
pub fn rowan_scholar_of_sparks() -> CardDefinition {
    CardDefinition {
        name: "Rowan, Scholar of Sparks",
        cost: cost(&[generic(2), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![PlaneswalkerSubtype::Rowan],
            ..Default::default()
        },
        static_abilities: vec![is_costs_one_less()],
        base_loyalty: 2,
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: Effect::If {
                    cond: Predicate::ValueAtLeast(
                        Value::CardsDrawnThisTurn(PlayerRef::You),
                        Value::Const(3),
                    ),
                    then: Box::new(Effect::DealDamage {
                        to: Selector::Player(PlayerRef::EachOpponent),
                        amount: Value::Const(3),
                    }),
                    else_: Box::new(Effect::DealDamage {
                        to: Selector::Player(PlayerRef::EachOpponent),
                        amount: Value::Const(1),
                    }),
                },
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -4,
                effect: Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Rowan, Scholar of Sparks".into(),
                    statics: vec![],
                    triggered: vec![magecraft(Effect::MayPay {
                        description: "Pay {2} to copy that spell (you may choose new targets)."
                            .into(),
                        mana_cost: cost(&[generic(2)]),
                        body: Box::new(Effect::CopySpellMayChooseTargets {
                            what: Selector::TriggerSource,
                            count: Value::Const(1),
                        }),
                        else_: None,
                    })],
                },
                ..Default::default()
            },
        ],
        back_face: Some(Box::new(will_scholar_of_frost())),
        ..Default::default()
    }
}

/// Awaken the Blood Avatar — {6}{B}{R} Sorcery, back face of Extus. Each
/// opponent sacrifices a creature of their choice; create a 3/6 black-and-red
/// Avatar with haste and an attack trigger that deals 3 to each opponent.
/// Optional additional cost: sacrifice any number of creatures, {2} less each
/// (`StaticEffect::SacrificeCostReduction`, cast via `CastSpellSacrificeReduce`).
fn awaken_the_blood_avatar() -> CardDefinition {
    let avatar = TokenDefinition {
        name: "Avatar".into(),
        power: 3,
        toughness: 6,
        keywords: vec![Keyword::Haste],
        card_types: vec![CardType::Creature],
        colors: vec![Color::Black, Color::Red],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Avatar],
            ..Default::default()
        },
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource),
            effect: Effect::DealDamage {
                to: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::Const(3),
            },
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Awaken the Blood Avatar",
        cost: cost(&[generic(6), b(), r()]),
        card_types: vec![CardType::Sorcery],
        static_abilities: vec![StaticAbility {
            description: "As an additional cost, you may sacrifice any number of creatures. This spell costs {2} less to cast for each creature sacrificed this way.",
            effect: StaticEffect::SacrificeCostReduction { per: 2 },
        }],
        effect: Effect::Seq(vec![
            Effect::Sacrifice {
                who: Selector::Player(PlayerRef::EachOpponent),
                count: Value::Const(1),
                filter: SelectionRequirement::Creature,
            },
            Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::Const(1),
                definition: std::sync::Arc::new(avatar),
            },
        ]),
        ..Default::default()
    }
}

/// Extus, Oriq Overlord // Awaken the Blood Avatar — {1}{W}{B}{B} 2/4 Legendary
/// Human Warlock with double strike. Magecraft: return target nonlegendary
/// creature card from your graveyard to your hand.
pub fn extus_oriq_overlord() -> CardDefinition {
    CardDefinition {
        name: "Extus, Oriq Overlord",
        cost: cost(&[generic(1), w(), b(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Warlock],
            ..Default::default()
        },
        power: 2,
        toughness: 4,
        keywords: vec![Keyword::DoubleStrike],
        triggered_abilities: vec![crate::effect::shortcut::with_copies(magecraft(Effect::Move {
            what: crate::effect::shortcut::target_filtered(
                SelectionRequirement::Creature
                    .and(SelectionRequirement::HasSupertype(Supertype::Legendary).negate())
                    .and(SelectionRequirement::InYourGraveyard),
            ),
            to: ZoneDest::Hand(PlayerRef::You),
        }))],
        back_face: Some(Box::new(awaken_the_blood_avatar())),
        ..Default::default()
    }
}

/// Search for Blex — {2}{B}{B} Sorcery, back face of Blex. Look at the top five
/// cards of your library; put any number into your hand and the rest into your
/// graveyard. Lose 3 life for each card put into your hand this way.
fn search_for_blex() -> CardDefinition {
    CardDefinition {
        name: "Search for Blex",
        cost: cost(&[generic(2), b(), b()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::DigToHandLoseLife {
            count: Value::Const(5),
            life_per_card: Value::Const(3),
        },
        ..Default::default()
    }
}

/// Blex, Vexing Pest // Search for Blex — {2}{G} 3/2 Legendary Pest. Anthem for
/// your Pests/Bats/Insects/Snakes/Spiders; dies → gain 4 life.
pub fn blex_vexing_pest() -> CardDefinition {
    let kin = SelectionRequirement::HasCreatureType(CreatureType::Pest)
        .or(SelectionRequirement::HasCreatureType(CreatureType::Bat))
        .or(SelectionRequirement::HasCreatureType(CreatureType::Insect))
        .or(SelectionRequirement::HasCreatureType(CreatureType::Snake))
        .or(SelectionRequirement::HasCreatureType(CreatureType::Spider));
    CardDefinition {
        name: "Blex, Vexing Pest",
        cost: cost(&[generic(2), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Pest],
            ..Default::default()
        },
        power: 3,
        toughness: 2,
        static_abilities: vec![StaticAbility {
            description: "Other Pests, Bats, Insects, Snakes, and Spiders you control get +1/+1.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(
                    kin.and(SelectionRequirement::ControlledByYou)
                        .and(SelectionRequirement::OtherThanSource),
                ),
                power: 1,
                toughness: 1,
            },
        }],
        triggered_abilities: vec![dies_gain_life(4)],
        back_face: Some(Box::new(search_for_blex())),
        ..Default::default()
    }
}

/// Codie, Vociferous Codex — {3} Legendary Artifact Creature — Book Construct
/// 1/4. You can't cast permanent spells. {4}, {T}: Add {W}{U}{B}{R}{G}; when
/// you next cast a spell this turn, exile from the top until an instant or
/// sorcery with lesser mana value, castable free this turn.
pub fn codie_vociferous_codex() -> CardDefinition {
    use crate::effect::{ActivatedAbility, ManaPayload, StaticEffect};
    use crate::mana::Color;
    let lesser_is = SelectionRequirement::HasCardType(CardType::Instant)
        .or(SelectionRequirement::HasCardType(CardType::Sorcery))
        .and(SelectionRequirement::ManaValueAtMostXFromCost);
    let spells_mv = || Value::ManaValueOf(std::sync::Arc::new(Selector::TriggerSource));
    let found = || Selector::ExiledThisResolution { filter: SelectionRequirement::InExile };
    CardDefinition {
        name: "Codie, Vociferous Codex",
        cost: cost(&[generic(3)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes {
            // 2023 oracle type line: "… — Book Construct".
            creature_types: vec![CreatureType::Book, CreatureType::Construct],
            ..Default::default()
        },
        power: 1,
        toughness: 4,
        static_abilities: vec![crate::card::StaticAbility {
            description: "You can't cast permanent spells.",
            effect: StaticEffect::ControllerCantCastPermanentSpells,
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            mana_cost: cost(&[generic(4)]),
            effect: Effect::Seq(vec![
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Colors(vec![
                        Color::White,
                        Color::Blue,
                        Color::Black,
                        Color::Red,
                        Color::Green,
                    ]),
                },
                Effect::OnYourNextSpellCastThisTurn {
                    // Nothing has less than a mana value of 0.
                    body: Box::new(Effect::If {
                        cond: crate::effect::Predicate::ValueAtLeast(spells_mv(), Value::ONE),
                        then: Box::new(Effect::WithX {
                            x: Value::Diff(std::sync::Arc::new(spells_mv()), std::sync::Arc::new(Value::ONE)),
                            body: Box::new(Effect::Seq(vec![
                                Effect::RevealUntilFind {
                                    who: PlayerRef::You,
                                    find: lesser_is,
                                    to: crate::effect::ZoneDest::Exile,
                                    cap: Value::Const(1000),
                                    life_per_revealed: 0,
                                    miss_dest: crate::effect::RevealMissDest::BottomRandom,
                                },
                                Effect::GrantMayPlay {
                                    what: found(),
                                    duration: crate::card::MayPlayDuration::EndOfThisTurn,
                                    to_owner: false,
                                    exile_after: false,
                                    pay_own_cost: false,
                                    any_color: false,
                                },
                                Effect::RestrictMayPlayToCasting { what: found() },
                            ])),
                        }),
                        else_: Box::new(Effect::Noop),
                    }),
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Ecological Appreciation — {X}{2}{G} Sorcery. Search library + graveyard
/// for up to four creature cards with different names, MV ≤ X; an opponent
/// shuffles two away, the rest enter the battlefield. "Exile Ecological
/// Appreciation" — the spell exiles itself on resolution instead of going
/// to the graveyard.
pub fn ecological_appreciation() -> CardDefinition {
    CardDefinition {
        name: "Ecological Appreciation",
        cost: cost(&[x(), generic(2), g()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::SearchSplitWithOpponent {
                count: 4,
                filter: SelectionRequirement::Creature,
                mv_at_most_x: true,
                graveyard: true,
                denied: ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Shuffled },
                rest: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                denied_smallest: false,
            },
            Effect::ExileResolvingSpell,
        ]),
        ..Default::default()
    }
}

/// Journey to the Oracle — {2}{G}{G} Sorcery, back face of Jadzi. Put any
/// number of land cards from your hand onto the battlefield; then if you
/// control eight or more lands, you may discard a card to return this to hand.
fn journey_to_the_oracle() -> CardDefinition {
    CardDefinition {
        name: "Journey to the Oracle",
        cost: cost(&[generic(2), g(), g()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::PutFromHandOntoBattlefield {
                who: PlayerRef::You,
                filter: SelectionRequirement::Land,
                count: Value::Const(i32::MAX),
                tapped: false,
                haste: false,
                sacrifice_eot: false,
                return_eot: false,
                then: None,
            },
            Effect::If {
                cond: Predicate::SelectorCountAtLeast {
                    sel: Selector::EachPermanent(
                        SelectionRequirement::Land.and(SelectionRequirement::ControlledByYou),
                    ),
                    n: Value::Const(8),
                },
                then: Box::new(Effect::MayDo {
                    description: "Discard a card to return Journey to the Oracle to your hand?"
                        .into(),
                    body: Box::new(Effect::Seq(vec![
                        Effect::Discard {
                            who: Selector::You,
                            amount: Value::Const(1),
                            random: false,
                        },
                        Effect::ReturnResolvingSpellToHand,
                    ])),
                }),
                else_: Box::new(Effect::Noop),
            },
        ]),
        ..Default::default()
    }
}

/// Jadzi, Oracle of Arcavios — {6}{U}{U} 5/5 Legendary Human Wizard.
/// Discard a card: return Jadzi to hand. Magecraft — reveal the top card:
/// a land enters the battlefield, a nonland may be cast for {1} instead.
/// // Journey to the Oracle.
pub fn jadzi_oracle_of_arcavios() -> CardDefinition {
    use crate::card::Zone;
    let top = || Selector::TopOfLibrary {
        who: PlayerRef::You,
        count: Value::Const(1),
    };
    CardDefinition {
        name: "Jadzi, Oracle of Arcavios",
        cost: cost(&[generic(6), u(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Wizard],
            ..Default::default()
        },
        power: 5,
        toughness: 5,
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((SelectionRequirement::Any, 1)),
            effect: Effect::Move {
                what: Selector::This,
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
            ..Default::default()
        }],
        triggered_abilities: vec![crate::effect::shortcut::with_copies(magecraft(Effect::If {
            cond: Predicate::EntityMatches {
                what: top(),
                filter: SelectionRequirement::Land,
            },
            then: Box::new(Effect::Move {
                what: top(),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: false,
                },
            }),
            else_: Box::new(Effect::MayPay {
                description: "Pay {1} to cast the top card of your library?".into(),
                mana_cost: cost(&[generic(1)]),
                body: Box::new(Effect::CastWithoutPayingImmediate {
                    reduce_generic: 0,
                                pay_own_cost: false,
                    what: top(),
                    source_zone: Zone::Library,
                    exile_after: false,
                    copy: false,
                }),
                else_: None,
            }),
        }))],
        back_face: Some(Box::new(journey_to_the_oracle())),
        ..Default::default()
    }
}

/// Revel in Silence — {W}{W} Instant, back face of Flamescroll Celebrant.
/// Opponents can't cast spells or activate loyalty abilities this turn;
/// exiles itself.
fn revel_in_silence() -> CardDefinition {
    CardDefinition {
        name: "Revel in Silence",
        cost: cost(&[w(), w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::SilencePlayersThisTurn {
                who: PlayerRef::EachOpponent,
            },
            Effect::ExileResolvingSpell,
        ]),
        ..Default::default()
    }
}

/// Flamescroll Celebrant — {1}{R} 2/1 Human Shaman. Whenever an opponent
/// activates a non-mana ability, deal 1 damage to that player. {1}{R}:
/// +2/+0 until end of turn. // Revel in Silence.
pub fn flamescroll_celebrant() -> CardDefinition {
    CardDefinition {
        name: "Flamescroll Celebrant",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Shaman],
            ..Default::default()
        },
        power: 2,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::AbilityActivated, EventScope::OpponentControl),
            effect: Effect::DealDamage {
                to: Selector::Player(PlayerRef::TriggerEventPlayer),
                amount: Value::Const(1),
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), r()]),
            effect: Effect::PumpPT {
                what: Selector::This,
                power: Value::Const(2),
                toughness: Value::Const(0),
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        back_face: Some(Box::new(revel_in_silence())),
        ..Default::default()
    }
}
