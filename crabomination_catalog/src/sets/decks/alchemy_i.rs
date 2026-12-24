//! Magic: The Gathering Arena's own cards: seek, conjure, perpetual changes,
//! boons and spellbooks once more, O to Z. Tests in
//! `tests/recent_b/alchemy_i.rs`.

use super::alchemy_books as books;
use super::alchemy_h::{loyalty, prepares};
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, card, creature, destroy, discards, dmg, each, end_step, equipment, filtered, gain, gain_by, grant_eot,
    how_many, kind, mint, n, on, on_self, pump, put, sac_act, seq, stat, subject, tap_act, target_player, tgt,
    token, up_to, upkeep, when, you_cast, yours,
};
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType as C, EquipBonus, EventKind, EventScope,
    Keyword, LandType, MayPlayDuration, PlaneswalkerSubtype, Predicate, SelectionRequirement as R, Subtypes,
    TokenDefinition, WardCost, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, etb, on_attack, on_dies, warp};
use crate::effect::{
    Conjure, Conjured, Duration, Effect, ExiledPlaySpend, LibraryPosition, ManaPayload, Perpetual,
    PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::mana::{Color, b, cost, g, generic, hybrid, r, u, w, x};

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

fn cadet() -> TokenDefinition {
    token("Cadet", 2, 2, vec![], vec![C::Wizard, C::Soldier])
}

fn walker(kind: PlaneswalkerSubtype) -> Subtypes {
    Subtypes { planeswalker_subtypes: vec![kind], ..Default::default() }
}

/// Oko, Lord of the Fae — {1}{W}{W}, loyalty 3. Attacking your planeswalkers costs {1} a creature. +1: an artifact or
/// creature loses its abilities until your next turn. −1: a 2/2 Ox. −7: an emblem conjures a free planeswalker each upkeep.
pub fn oko_lord_of_the_fae() -> CardDefinition {
    let summons = seq(vec![
        conjures(Conjured::RandomMatching(R::Planeswalker), n(1), ZoneDest::Exile),
        playable(MayPlayDuration::EndOfThisTurn, true),
    ]);
    CardDefinition {
        base_loyalty: 3,
        subtypes: walker(PlaneswalkerSubtype::Oko),
        static_abilities: vec![stat(
            "Creatures can't attack planeswalkers you control unless their controller pays {1} for each of those \
             creatures.",
            StaticEffect::AttackTaxOnYourPlaneswalkers { amount: Value::ONE },
        )],
        loyalty_abilities: vec![
            loyalty(
                1,
                up_to(
                    1,
                    R::Artifact.or(R::Creature),
                    Effect::LoseAllAbilities { what: Selector::Target(0), duration: Duration::UntilNextTurn },
                ),
            ),
            loyalty(-1, mint(n(1), token("Ox", 2, 2, vec![Color::White], vec![C::Ox]))),
            loyalty(
                -7,
                Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Oko, Lord of the Fae".into(),
                    triggered: vec![upkeep(summons)],
                    statics: vec![],
                },
            ),
        ],
        ..legend(card(
            "Oko, Lord of the Fae",
            cost(&[generic(1), w(), w()]),
            CardType::Planeswalker,
            Effect::Noop,
        ))
    }
}

/// Oura, the Imitator — {1}{U}{B} 2/3 flash, flier, lifelink. Cast Faerie and instant cards off your library; your Faeries
/// have flash.
pub fn oura_the_imitator() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying, Keyword::Lifelink],
        static_abilities: vec![
            stat(
                "As long as the top card of your library is a Faerie or instant card, you may cast it.",
                StaticEffect::PlayFromLibraryTop { filter: kind(C::Faerie).or(R::HasCardType(CardType::Instant)) },
            ),
            stat(
                "You may cast Faerie spells as though they had flash.",
                StaticEffect::ControllerSpellsHaveFlash { filter: kind(C::Faerie) },
            ),
        ],
        ..legend(creature(
            "Oura, the Imitator",
            cost(&[generic(1), u(), b()]),
            vec![C::Faerie, C::Noble],
            2,
            3,
        ))
    }
}

/// Paradox Kraken — {4}{U}{U} 7/7. Into your graveyard: a Kraken Hatchling to hand. {1}{U}: it returns, once your graveyard
/// outgrows your library.
pub fn paradox_kraken() -> CardDefinition {
    let deep = Predicate::ValueAtLeast(
        Value::GraveyardSizeOf(PlayerRef::You),
        Value::Sum(vec![Value::LibrarySizeOf(PlayerRef::You), n(1)]),
    );
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::PutIntoGraveyard,
            conjure("Kraken Hatchling", to_your_hand()),
        )],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            sorcery_speed: true,
            condition: Some(deep),
            ..act(
                cost(&[generic(1), u()]),
                Effect::Move { what: Selector::This, to: onto_battlefield(false) },
            )
        }],
        ..creature("Paradox Kraken", cost(&[generic(4), u(), u()]), vec![C::Kraken], 7, 7)
    }
}

/// Phantasmal Extraction — {1}{B} Sorcery, {1} less on the draw. Exile a nonland card of mana value 4 or less from an
/// opponent's hand, or a card from their graveyard.
pub fn phantasmal_extraction() -> CardDefinition {
    let zone = |zone, filter| Selector::CardsInZone { who: PlayerRef::Target(0), zone, filter };
    let near = Selector::Both(
        arc(zone(Zone::Hand, R::Nonland.and(R::ManaValueAtMost(4)))),
        arc(zone(Zone::Graveyard, R::Any)),
    );
    CardDefinition {
        static_abilities: vec![cheaper_on_the_draw()],
        ..card(
            "Phantasmal Extraction",
            cost(&[generic(1), b()]),
            CardType::Sorcery,
            target_player(
                R::OpponentPlayer,
                seq(vec![
                    Effect::RevealHand { who: PlayerRef::Target(0) },
                    choose_one_then(near, PlayerRef::You, Effect::Exile { what: chosen_one() }),
                ]),
            ),
        )
    }
}

/// Quintorius, Fate Splitter — {3}{W}{U}, loyalty 5. The turn he enters, your planeswalkers may act twice. 0: proliferate,
/// gain 3. −1: seek another planeswalker card. −3: a Cadet, and a +1/+1 counter on each creature you control.
pub fn quintorius_fate_splitter() -> CardDefinition {
    let others = R::Planeswalker.and(R::HasPlaneswalkerType(PlaneswalkerSubtype::Quintorius).negate());
    CardDefinition {
        base_loyalty: 5,
        subtypes: walker(PlaneswalkerSubtype::Quintorius),
        triggered_abilities: vec![etb(Effect::LoyaltyAbilitiesTwiceThisTurn)],
        loyalty_abilities: vec![
            loyalty(0, seq(vec![Effect::Proliferate, gain(3)])),
            loyalty(-1, seek(others)),
            loyalty(
                -3,
                seq(vec![
                    mint(n(1), cadet()),
                    put(each(yours(R::Creature)), CounterType::PlusOnePlusOne, 1),
                ]),
            ),
        ],
        ..legend(card(
            "Quintorius, Fate Splitter",
            cost(&[generic(3), w(), u()]),
            CardType::Planeswalker,
            Effect::Noop,
        ))
    }
}

/// Rankle, Pitiless Trickster — {1}{B}{B} 1/3 flier; lifelink and haste while an opponent has no creatures. Enters: 1 life
/// makes each player discard a card and sacrifice a creature. Any discard perpetually gives it +1/+0.
pub fn rankle_pitiless_trickster() -> CardDefinition {
    let everyone = || Selector::Player(PlayerRef::EachPlayer);
    let cruelty = Effect::MayPayLife {
        description: "Pay 1 life?".into(),
        amount: n(1),
        body: Box::new(Effect::ReflexiveTrigger {
            body: Box::new(seq(vec![
                discards(everyone(), 1, false),
                Effect::Sacrifice { who: everyone(), count: n(1), filter: R::Creature },
            ])),
        }),
        else_: None,
    };
    let bereft = Predicate::ForAnyPlayer {
        who: PlayerRef::EachOpponent,
        pred: Box::new(Predicate::ValueAtMost(Value::CreatureCountControlledBy(PlayerRef::Triggerer), n(0))),
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "Rankle has lifelink and haste as long as an opponent controls no creatures.",
            super::cmdr_kit::self_if(bereft, 0, 0, vec![Keyword::Lifelink, Keyword::Haste]),
        )],
        triggered_abilities: vec![
            etb(cruelty),
            on(EventKind::CardDiscarded, EventScope::AnyPlayer, perpetual_pump(Selector::This, 1, 0)),
        ],
        ..legend(creature(
            "Rankle, Pitiless Trickster",
            cost(&[generic(1), b(), b()]),
            vec![C::Faerie, C::Rogue],
            1,
            3,
        ))
    }
}

/// Richlau, Headmaster — {1}{W}{U} 2/4. Your end step, for {1}: an artifact card in your graveyard perpetually costs {1}
/// less, gets +2/+2 as a creature or Vehicle, and goes second from the top.
pub fn richlau_headmaster() -> CardDefinition {
    let body = R::Creature.or(R::HasArtifactSubtype(crate::card::ArtifactSubtype::Vehicle));
    let restore = Effect::ReflexiveTrigger {
        body: Box::new(seq(vec![
            perpetual_discount(tgt(R::Artifact.and(R::InYourGraveyard)), 1),
            when(
                Predicate::EntityMatches { what: Selector::Target(0), filter: body },
                perpetual_pump(Selector::Target(0), 2, 2),
            ),
            Effect::Move { what: Selector::Target(0), to: into_library(LibraryPosition::FromTop(1)) },
        ])),
    };
    CardDefinition {
        triggered_abilities: vec![end_step(super::cmdr_kit::may_pay(
            "Pay {1} to restore an artifact card?",
            cost(&[generic(1)]),
            restore,
        ))],
        ..legend(creature(
            "Richlau, Headmaster",
            cost(&[generic(1), w(), u()]),
            vec![C::Human, C::Advisor],
            2,
            4,
        ))
    }
}

/// Rootha, Ardent Artisan // Next Iteration — {R}{G} 2/3. Sacrifice an artifact, once each turn: she becomes prepared.
/// {X}{R} Sorcery: a random artifact card of mana value X plus 1 onto the battlefield.
pub fn rootha_ardent_artisan() -> CardDefinition {
    let next = Effect::WithX {
        x: Value::Sum(vec![Value::XFromCost, n(1)]),
        body: Box::new(conjures(
            Conjured::RandomMatching(R::Artifact.and(R::ManaValueExactlyXFromCost)),
            n(1),
            onto_battlefield(false),
        )),
    };
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Artifact, 1)),
            sorcery_speed: true,
            once_per_turn: true,
            ..act(cost(&[]), prepares())
        }],
        prepare_spell: Some(arc(card("Next Iteration", cost(&[x(), r()]), CardType::Sorcery, next))),
        ..legend(creature(
            "Rootha, Ardent Artisan",
            cost(&[r(), g()]),
            vec![C::Orc, C::Artificer],
            2,
            3,
        ))
    }
}

/// Sarkhan, Wanderer to Shiv — {3}{R}, loyalty 4. +1: Dragon cards in your hand perpetually cost {1} less, or their mana
/// value in any mana. +1: a Shivan Dragon to hand. −2: 3 damage to a creature.
pub fn sarkhan_wanderer_to_shiv() -> CardDefinition {
    let change = Perpetual { cost_less: Some(n(1)), castable_for_mana_value: true, ..Default::default() };
    CardDefinition {
        base_loyalty: 4,
        subtypes: walker(PlaneswalkerSubtype::Sarkhan),
        loyalty_abilities: vec![
            loyalty(1, perpetually(in_hand(kind(C::Dragon)), change)),
            loyalty(1, conjure("Shivan Dragon", to_your_hand())),
            loyalty(-2, dmg(tgt(R::Creature), n(3))),
        ],
        ..legend(card(
            "Sarkhan, Wanderer to Shiv",
            cost(&[generic(3), r()]),
            CardType::Planeswalker,
            Effect::Noop,
        ))
    }
}

/// Scalar Scholar — {G}{U} 2/2 increment. Enters: your cards with {X} in their costs perpetually cost {1} less.
pub fn scalar_scholar() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            crate::effect::shortcut::increment_self_plus_one(),
            etb(perpetual_discount(Selector::CardsYouOwn(R::HasXInCost), 1)),
        ],
        ..creature("Scalar Scholar", cost(&[g(), u()]), vec![C::Salamander, C::Wizard], 2, 2)
    }
}

/// Scintillating Encore — {W/B} Instant. A creature of yours perpetually gets +2/+0; if it dies this turn it returns
/// tapped.
pub fn scintillating_encore() -> CardDefinition {
    let back = Effect::Move {
        what: Selector::TriggerSource,
        to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped: true },
    };
    card(
        "Scintillating Encore",
        cost(&[hybrid(Color::White, Color::Black)]),
        CardType::Instant,
        seq(vec![
            perpetual_pump(tgt(yours(R::Creature)), 2, 0),
            Effect::WhenTargetDiesThisTurn { body: Box::new(back), slot: 0, filter: None },
        ]),
    )
}

/// Skywriter Djinn — {3}{U} 3/4 flier. Domain — enters: random cards from its spellbook until you hold as many cards as you
/// control basic land types.
pub fn skywriter_djinn() -> CardDefinition {
    let page = conjures(Conjured::RandomFrom(book(books::SKYWRITER_DJINN)), n(1), to_your_hand());
    let more = Predicate::ValueAtLeast(
        Value::DomainCount(PlayerRef::You),
        Value::Sum(vec![Value::HandSizeOf(PlayerRef::You), n(1)]),
    );
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::RepeatWhile { body: Box::new(page), again: more, max: 6 })],
        ..creature("Skywriter Djinn", cost(&[generic(3), u()]), vec![C::Djinn], 3, 4)
    }
}

/// Slayer's Bounty — {W} legendary Clue. Enters: look at an opponent's creature cards. You sacrifice a Clue: draft from its
/// spellbook. {2}, sacrifice it: draw a card.
pub fn slayers_bounty() -> CardDefinition {
    let clue = R::HasArtifactSubtype(crate::card::ArtifactSubtype::Clue);
    let peek = target_player(
        R::OpponentPlayer,
        Effect::LookAtHand { who: Selector::Player(PlayerRef::Target(0)) },
    );
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![crate::card::ArtifactSubtype::Clue],
            ..Default::default()
        },
        triggered_abilities: vec![
            etb(peek),
            filtered(
                on(
                    EventKind::PermanentSacrificed,
                    EventScope::YourControl,
                    draft_to_hand(books::SLAYERS_BOUNTY),
                ),
                subject(clue.and(R::OtherThanSource)),
            ),
            on_self(EventKind::PermanentSacrificed, draft_to_hand(books::SLAYERS_BOUNTY)),
        ],
        activated_abilities: vec![sac_act(cost(&[generic(2)]), draw_n(1))],
        ..legend(card("Slayer's Bounty", cost(&[w()]), CardType::Artifact, Effect::Noop))
    }
}

/// Sliver Weftwinder — {W}{U}{B}{R}{G} 7/7, warp {3}, which the Sliver cards in your hand have too. Your Slivers enter:
/// a random Sliver card into your top five, then draw.
pub fn sliver_weftwinder() -> CardDefinition {
    let weave = etb(seq(vec![
        conjures(
            Conjured::RandomFrom(book(books::SLIVERS)),
            n(1),
            into_library(LibraryPosition::WithinTop(5)),
        ),
        draw_n(1),
    ]));
    CardDefinition {
        alternative_cost: Some(warp(cost(&[generic(3)]))),
        static_abilities: vec![
            stat(
                "Sliver cards in your hand have warp {3}.",
                StaticEffect::GrantWarpToHandCards { filter: kind(C::Sliver), cost: cost(&[generic(3)]) },
            ),
            stat(
                "Sliver creatures you control have \"When this creature enters, conjure a random card from the \
                 Slivers Spellbook into the top five cards of your library at random, then draw a card.\"",
                StaticEffect::GrantTriggeredAbility {
                    filter: yours(R::Creature.and(kind(C::Sliver))),
                    ability: Box::new(weave),
                },
            ),
        ],
        ..legend(creature(
            "Sliver Weftwinder",
            cost(&[w(), u(), b(), r(), g()]),
            vec![C::Sliver],
            7,
            7,
        ))
    }
}

/// Sproutwatch Dryad — {1}{G}{G} 3/3. Each combat it gains, until end of turn, the keywords among your creatures and the
/// cards in your hand.
pub fn sproutwatch_dryad() -> CardDefinition {
    let learn = |k: Keyword| {
        let has = || R::HasKeyword(k.clone());
        let near = Predicate::Any(vec![
            Predicate::SelectorExists(each(yours(R::Creature.and(has())))),
            Predicate::SelectorExists(in_hand(has())),
        ]);
        when(near, grant_eot(Selector::This, k.clone()))
    };
    let all = [
        Keyword::Flying,
        Keyword::FirstStrike,
        Keyword::DoubleStrike,
        Keyword::Deathtouch,
        Keyword::Haste,
        Keyword::Hexproof,
        Keyword::Indestructible,
        Keyword::Lifelink,
        Keyword::Menace,
        Keyword::Reach,
        Keyword::Trample,
        Keyword::Vigilance,
    ];
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::StepBegins(crate::game::types::TurnStep::BeginCombat),
            EventScope::AnyPlayer,
            seq(all.into_iter().map(learn).collect()),
        )],
        ..creature("Sproutwatch Dryad", cost(&[generic(1), g(), g()]), vec![C::Dryad], 3, 3)
    }
}

/// Sune's Intervention — {4}{W}{W} Instant. One or more: two Knights; seek a small nonland permanent card; destroy an
/// artifact; destroy an enchantment; a player gains 3.
pub fn sunes_intervention() -> CardDefinition {
    let modes = vec![
        mint(n(2), super::alchemy_e::knight()),
        seek(R::Nonland.and(R::PermanentCard).and(R::ManaValueAtMost(3))),
        destroy(tgt(R::Artifact)),
        destroy(tgt(R::Enchantment)),
        Effect::GainLife { who: tgt(R::Player), amount: n(3) },
    ];
    card(
        "Sune's Intervention",
        cost(&[generic(4), w(), w()]),
        CardType::Instant,
        Effect::ChooseModesCast { modes, min: 1, max: 5, allow_repeats: false },
    )
}

/// Support Skyforge — {3}{W}{U} 4/4 Vehicle, flying, vigilance, crew 4. Enters: four 1/1 Servos. Attacks: draft a Vehicle
/// that is perpetually an artifact creature.
pub fn support_skyforge() -> CardDefinition {
    let servo = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Servo", 1, 1, vec![], vec![C::Servo])
    };
    let animate = Perpetual { card_types: vec![CardType::Artifact, CardType::Creature], ..Default::default() };
    CardDefinition {
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![crate::card::ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        keywords: vec![Keyword::Flying, Keyword::Vigilance, Keyword::Crew(4)],
        triggered_abilities: vec![
            etb(mint(n(4), servo)),
            on_attack(seq(vec![
                draft_to_hand(books::SUPPORT_SKYFORGE),
                perpetually(Selector::LastMoved, animate),
            ])),
        ],
        ..creature("Support Skyforge", cost(&[generic(3), w(), u()]), vec![], 4, 4)
    }
}

/// Teysa of the Ghost Council — {2}{W}{B} 0/5. Enters: a 1/1 flying Spirit, and Teysa intensifies. Your Spirits get +X/+0,
/// X her intensity. Your end step: she may leave until your next upkeep.
pub fn teysa_of_the_ghost_council() -> CardDefinition {
    let ghost = TokenDefinition {
        keywords: vec![Keyword::Flying],
        ..token("Spirit", 1, 1, vec![Color::White, Color::Black], vec![C::Spirit])
    };
    CardDefinition {
        triggered_abilities: vec![
            etb(seq(vec![mint(n(1), ghost), intensify(Selector::This, n(1))])),
            end_step(Effect::MayExileSelfReturnNextUpkeepHaste),
        ],
        static_abilities: vec![stat(
            "Spirits you control get +X/+0, where X is Teysa's intensity.",
            StaticEffect::PumpPTByValue {
                applies_to: each(yours(R::Creature.and(kind(C::Spirit)))),
                power: Value::SourceIntensity,
                toughness: n(0),
            },
        )],
        ..legend(creature(
            "Teysa of the Ghost Council",
            cost(&[generic(2), w(), b()]),
            vec![C::Spirit, C::Advisor],
            0,
            5,
        ))
    }
}

/// Thendar, the Overminer — {2}{R}{R} 4/4 menace. A nonbasic land dies: its controller gets a tapped Wastes. Your end step
/// with two tapped creatures: destroy up to one nonbasic land.
pub fn thendar_the_overminer() -> CardDefinition {
    let wastes = Effect::Conjure(Box::new(Conjure {
        who: PlayerRef::ControllerOf(arc(Selector::TriggerSource)),
        what: Conjured::Named(vec!["Wastes".into()]),
        count: n(1),
        to: onto_battlefield(true),
    }));
    let weary = Predicate::ValueAtLeast(how_many(yours(R::Creature.and(R::Tapped))), n(2));
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![
            filtered(
                on(EventKind::PermanentDied, EventScope::AnyPlayer, wastes),
                subject(R::IsNonbasicLand),
            ),
            crate::effect::shortcut::intervening_if(end_step(when(
                weary,
                up_to(1, R::IsNonbasicLand, destroy(Selector::Target(0))),
            ))),
        ],
        ..legend(creature(
            "Thendar, the Overminer",
            cost(&[generic(2), r(), r()]),
            vec![C::Kavu, C::Pirate],
            4,
            4,
        ))
    }
}

/// Thorna and Twigtooth — {1}{R}{W}{B} 6/7, entering with two -1/-1 counters. Attacks: strip a creature of yours of its
/// counters; drain X, and your topmost creature card perpetually gets +X/+X.
pub fn thorna_and_twigtooth() -> CardDefinition {
    let shed = Effect::WithX {
        x: Value::TotalCountersOn { what: arc(Selector::Target(0)) },
        body: Box::new(seq(vec![
            Effect::RemoveAllCounters { what: tgt(yours(R::Creature)) },
            Effect::LoseLife { who: opponents(), amount: Value::XFromCost },
            gain_by(Value::XFromCost),
            perpetual_pump_by(topmost(R::Creature), Value::XFromCost, Value::XFromCost),
        ])),
    };
    CardDefinition {
        enters_with_counters: Some((CounterType::MinusOneMinusOne, n(2))),
        triggered_abilities: vec![on_attack(shed)],
        ..legend(creature(
            "Thorna and Twigtooth",
            cost(&[generic(1), r(), w(), b()]),
            vec![C::Giant, C::Treefolk],
            6,
            7,
        ))
    }
}

/// Thought Partition — {W} Sorcery. A nonland card in an opponent's hand perpetually becomes white and costs {5}.
pub fn thought_partition() -> CardDefinition {
    let muddle =
        Perpetual { colors: Some(vec![Color::White]), mana_cost: Some(cost(&[generic(5)])), ..Default::default() };
    let theirs = Selector::CardsInZone { who: PlayerRef::Target(0), zone: Zone::Hand, filter: R::Nonland };
    card(
        "Thought Partition",
        cost(&[w()]),
        CardType::Sorcery,
        target_player(
            R::OpponentPlayer,
            seq(vec![
                Effect::RevealHand { who: PlayerRef::Target(0) },
                Effect::ChooseSomeAmong {
                    what: theirs,
                    chooser: PlayerRef::You,
                    count: n(1),
                    up_to: true,
                    chosen: Box::new(perpetually(chosen_one(), muddle)),
                    other: Box::new(Effect::Noop),
                },
            ]),
        ),
    )
}

/// Thought-String Analyst — {U}{B} 2/2. Your upkeep: exile the top card of an opponent's library face down and lose life
/// equal to its mana value; it's yours to play with any mana.
pub fn thought_string_analyst() -> CardDefinition {
    let top = || Selector::TopOfLibrary { who: PlayerRef::Target(0), count: n(1) };
    let read = Effect::WithX {
        x: Value::ManaValueOf(arc(top())),
        body: Box::new(seq(vec![
            Effect::ExileTopFaceDownGrantPlay {
                library: PlayerRef::Target(0),
                grantee: PlayerRef::You,
                spend: ExiledPlaySpend::AnyType,
                cast_only: false,
            },
            Effect::LoseLife { who: Selector::You, amount: Value::XFromCost },
        ])),
    };
    CardDefinition {
        triggered_abilities: vec![upkeep(target_player(R::OpponentPlayer, read))],
        ..creature("Thought-String Analyst", cost(&[u(), b()]), vec![C::Human, C::Wizard], 2, 2)
    }
}

/// Tome of the Infinite — {2}{U} legendary Book. {U}, {T}: a random card from its spellbook, any colour's mana to cast it.
pub fn tome_of_the_infinite() -> CardDefinition {
    let read = conjures(Conjured::RandomFrom(book(books::TOME_OF_THE_INFINITE)), n(1), to_your_hand());
    CardDefinition {
        supertypes: vec![crate::card::Supertype::Legendary],
        subtypes: Subtypes { artifact_subtypes: vec![crate::card::ArtifactSubtype::Book], ..Default::default() },
        activated_abilities: vec![tap_act(cost(&[u()]), seq(vec![read, prismatic(Selector::LastMoved)]))],
        ..card("Tome of the Infinite", cost(&[generic(2), u()]), CardType::Artifact, Effect::Noop)
    }
}

/// Tome of Gadwick — {U} Equipment, equip {1}. +1/+0 and ward {1}; the wearer attacks: a random cantrip from its spellbook.
pub fn tome_of_gadwick() -> CardDefinition {
    let read = conjures(Conjured::RandomFrom(book(books::TOME_OF_GADWICK)), n(1), to_your_hand());
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        triggered_abilities: vec![filtered(
            on(EventKind::Attacks, EventScope::AnyPlayer, read),
            Predicate::TriggerSourceIsSourceHost,
        )],
        subtypes: Subtypes {
            artifact_subtypes: vec![
                crate::card::ArtifactSubtype::Book,
                crate::card::ArtifactSubtype::Equipment,
            ],
            ..Default::default()
        },
        ..equipment(
            "Tome of Gadwick",
            cost(&[u()]),
            EquipBonus {
                power: 1,
                keywords: vec![Keyword::Ward(WardCost::generic(1))],
                ..Default::default()
            },
        )
    }
}

/// Turbocharged Escape — {3}{W}{W} Sorcery. Destroy all non-Vehicle creatures; a Vehicle of yours is perpetually an artifact
/// creature.
pub fn turbocharged_escape() -> CardDefinition {
    let vehicle = || R::HasArtifactSubtype(crate::card::ArtifactSubtype::Vehicle);
    let awake = Perpetual { card_types: vec![CardType::Artifact, CardType::Creature], ..Default::default() };
    card(
        "Turbocharged Escape",
        cost(&[generic(3), w(), w()]),
        CardType::Sorcery,
        seq(vec![
            destroy(each(R::Creature.and(vehicle().negate()))),
            choose_one_then(each(yours(vehicle())), PlayerRef::You, perpetually(chosen_one(), awake)),
        ]),
    )
}

/// "gains double team until end of turn"
fn teams_up(what: Selector) -> Effect {
    Effect::GrantTriggeredAbility {
        what,
        trigger: Box::new(on_attack(Effect::DoubleTeam)),
        duration: Duration::EndOfTurn,
    }
}

/// Ulder Ravengard, Marshal — {1}{R}{W} 3/3. Enters: another nontoken creature of yours gains double team. Attacks: a
/// duplicate of another nontoken attacker to hand.
pub fn ulder_ravengard_marshal() -> CardDefinition {
    let other = || R::Creature.and(R::NotToken).and(R::OtherThanSource);
    CardDefinition {
        triggered_abilities: vec![
            etb(teams_up(tgt(yours(other())))),
            on_attack(duplicate(tgt(other().and(R::IsAttacking)), to_your_hand())),
        ],
        ..legend(creature(
            "Ulder Ravengard, Marshal",
            cost(&[generic(1), r(), w()]),
            vec![C::Human, C::Noble, C::Soldier],
            3,
            3,
        ))
    }
}

/// Unexpected Allies — {1}{R} Sorcery. A nontoken creature of yours gets +2/+0 and double team, and first strike if you have
/// another of its name in play or in your graveyard.
pub fn unexpected_allies() -> CardDefinition {
    let twin = Predicate::Any(vec![
        Predicate::ValueAtLeast(
            Value::CountOf(arc(Selector::MatchingAmong {
                inner: arc(Selector::SharingNameWith(arc(Selector::Target(0)))),
                filter: yours(R::Creature),
            })),
            n(2),
        ),
        Predicate::EntityMatches {
            what: Selector::Target(0),
            filter: R::SharesNameWithControllerGraveyardCard,
        },
    ]);
    card(
        "Unexpected Allies",
        cost(&[generic(1), r()]),
        CardType::Sorcery,
        seq(vec![
            pump(tgt(yours(R::Creature.and(R::NotToken))), 2, 0),
            teams_up(Selector::Target(0)),
            when(twin, grant_eot(Selector::Target(0), Keyword::FirstStrike)),
        ]),
    )
}

/// Ursine Guide // Ranger's Merit — {2}{G} 3/3, entering prepared. A spell from outside your starting deck: a Bear Cub, and
/// it becomes prepared. {3}{G}{G} Sorcery: a +1/+1 counter on each of your Bears, and trample.
pub fn ursine_guide() -> CardDefinition {
    let bears = || each(yours(R::Creature.and(kind(C::Bear))));
    let merit = seq(vec![
        put(bears(), CounterType::PlusOnePlusOne, 1),
        grant_eot(bears(), Keyword::Trample),
    ]);
    CardDefinition {
        enters_with_counters: Some((CounterType::Prepared, n(1))),
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::YourControl,
                seq(vec![conjure("Bear Cub", onto_battlefield(false)), prepares()]),
            ),
            Predicate::CastSpellNotFromStartingDeck,
        )],
        prepare_spell: Some(arc(card(
            "Ranger's Merit",
            cost(&[generic(3), g(), g()]),
            CardType::Sorcery,
            merit,
        ))),
        ..creature("Ursine Guide", cost(&[generic(2), g()]), vec![C::Bear, C::Druid], 3, 3)
    }
}

/// Valiant Farewell — {1}{W} Instant. A creature of yours gets +2/+0; leaving this turn it leaves a boon, your next creature
/// spell perpetually gets +2/+0. Draw a card.
pub fn valiant_farewell() -> CardDefinition {
    let legacy = boon(you_cast(R::Creature, perpetual_pump(Selector::TriggerSource, 2, 0)));
    card(
        "Valiant Farewell",
        cost(&[generic(1), w()]),
        CardType::Instant,
        seq(vec![
            pump(tgt(yours(R::Creature)), 2, 0),
            Effect::WhenTargetLeavesBattlefieldThisTurn { what: Selector::Target(0), body: Box::new(legacy) },
            draw_n(1),
        ]),
    )
}

/// Variable Solutions — {X}{G} Sorcery. X 1: a basic land, tapped. X 2: each opponent sacrifices an artifact. X 3: a random
/// creature card of mana value X. X 4 or more: gain 2, then all of them.
pub fn variable_solutions() -> CardDefinition {
    let is = |k: i32| Predicate::ValueEquals(Value::XFromCost, n(k));
    let land = || seek_to(R::IsBasicLand, n(1), onto_battlefield(true));
    let edict = || Effect::Sacrifice { who: opponents(), count: n(1), filter: R::Artifact };
    let beast = || {
        conjures(
            Conjured::RandomMatching(R::Creature.and(R::ManaValueExactlyXFromCost)),
            n(1),
            onto_battlefield(false),
        )
    };
    card(
        "Variable Solutions",
        cost(&[x(), g()]),
        CardType::Sorcery,
        seq(vec![
            when(is(1), land()),
            when(is(2), edict()),
            when(is(3), beast()),
            when(
                Predicate::ValueAtLeast(Value::XFromCost, n(4)),
                seq(vec![gain(2), land(), edict(), beast()]),
            ),
        ]),
    )
}

/// Verdant Rejuvenation — {6}{G}{G} Sorcery. Seek X creature, enchantment or planeswalker cards onto the battlefield, X the
/// greatest mana value among your creatures.
pub fn verdant_rejuvenation() -> CardDefinition {
    let greatest = Value::HighestManaValueAmong(arc(each(yours(R::Creature))));
    let any = R::Creature.or(R::Enchantment).or(R::Planeswalker);
    card(
        "Verdant Rejuvenation",
        cost(&[generic(6), g(), g()]),
        CardType::Sorcery,
        seek_to(any, greatest, onto_battlefield(false)),
    )
}

/// Volatile Orbit — {R}{G} Enchantment. Enters, with a Planet: 4 damage to any target. {1}{R}{G}, sacrifice it: a Planet of
/// your choice, tapped with eight charge counters.
pub fn volatile_orbit() -> CardDefinition {
    let launch = seq(vec![
        conjures(Conjured::ChosenFrom(book(books::PLANETS)), n(1), onto_battlefield(true)),
        put(Selector::LastMoved, CounterType::Charge, 8),
    ]);
    CardDefinition {
        triggered_abilities: vec![super::cmdr_kit::etb_if(
            super::cmdr_kit::control(R::HasLandType(LandType::Planet)),
            dmg(crate::effect::shortcut::target_any(), n(4)),
        )],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..sac_act(cost(&[generic(1), r(), g()]), launch)
        }],
        ..card("Volatile Orbit", cost(&[r(), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Water Weird — {3}{U} 3/4. Connects: a +1/+1 counter if your top card is nonland, else you may mill it. {1}{U}: +1/-1.
pub fn water_weird() -> CardDefinition {
    let top = Selector::TopOfLibrary { who: PlayerRef::You, count: n(1) };
    let sample = Effect::If {
        cond: Predicate::EntityMatches { what: top, filter: R::Nonland },
        then: Box::new(put(Selector::This, CounterType::PlusOnePlusOne, 1)),
        else_: Box::new(super::cmdr_kit::may(
            "Mill a card?",
            Effect::Mill { who: Selector::You, amount: n(1) },
        )),
    };
    CardDefinition {
        triggered_abilities: vec![on_combat_damage(sample)],
        activated_abilities: vec![act(cost(&[generic(1), u()]), pump(Selector::This, 1, -1))],
        ..creature("Water Weird", cost(&[generic(3), u()]), vec![C::Elemental, C::Weird], 3, 4)
    }
}

/// Waystone's Guidance — {1}{W} Enchantment. Your attacking tokens get +1/+0. Your first creature spell each turn gains
/// mobilize 1.
pub fn waystones_guidance() -> CardDefinition {
    let march = Effect::SpellGainsTrigger {
        what: Selector::TriggerSource,
        trigger: Box::new(crate::effect::shortcut::mobilize(1)),
    };
    CardDefinition {
        static_abilities: vec![stat(
            "Attacking tokens you control get +1/+0.",
            StaticEffect::PumpPT {
                applies_to: each(yours(R::Creature.and(R::IsToken).and(R::IsAttacking))),
                power: 1,
                toughness: 0,
            },
        )],
        triggered_abilities: vec![filtered(
            on(EventKind::SpellCast, EventScope::YourControl, march),
            Predicate::CastSpellFirstMatchingThisTurn(R::Creature),
        )],
        ..card("Waystone's Guidance", cost(&[generic(1), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Wildgrove Summoner — {2}{G}{G}{G} 4/7. Enters: the Forest cards in your hand and library perpetually are hasty 3/4
/// Treefolk with reach too. Dies: seek two Forests onto the battlefield.
pub fn wildgrove_summoner() -> CardDefinition {
    let forest = || R::HasLandType(LandType::Forest);
    let wake = Perpetual {
        base_pt: Some((n(3), n(4))),
        card_types: vec![CardType::Creature],
        creature_types: vec![C::Treefolk],
        keywords: vec![Keyword::Reach, Keyword::Haste],
        ..Default::default()
    };
    let grove = Selector::Both(arc(in_hand(forest())), arc(in_library(forest())));
    CardDefinition {
        triggered_abilities: vec![
            etb(perpetually(grove, wake)),
            on_dies(seek_to(forest(), n(2), onto_battlefield(false))),
        ],
        ..creature(
            "Wildgrove Summoner",
            cost(&[generic(2), g(), g(), g()]),
            vec![C::Treefolk, C::Druid],
            4,
            7,
        )
    }
}

/// Pep, Raucous Raider — {2}{R}{G} 3/3 trample, haste. Your creatures connect: exile the top card of that library, an
/// artifact if a nonland permanent card, playable this turn. {T}, sacrifice an artifact: three mana of one color.
pub fn pep_raucous_raider() -> CardDefinition {
    let taken = || Selector::ExiledThisResolution { filter: R::Any };
    let scrap = Predicate::EntityMatches {
        what: taken(),
        filter: R::PermanentCard.and(R::Nonland),
    };
    let raid = seq(vec![
        Effect::ExileTopAndGrantMayPlay {
            who: PlayerRef::DefendingPlayer,
            count: n(1),
            duration: MayPlayDuration::EndOfThisTurn,
            pay_any_color: false,
            max_mana_value: None,
            pay_own_cost: true,
            uncast_penalty: None,
        },
        when(
            scrap,
            perpetually(
                taken(),
                Perpetual { card_types: vec![CardType::Artifact], ..Default::default() },
            ),
        ),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Trample, Keyword::Haste],
        triggered_abilities: vec![filtered(
            on(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl, raid),
            subject(R::Creature),
        )],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Artifact, 1)),
            ..tap_act(cost(&[]), Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(n(3)) })
        }],
        ..legend(creature(
            "Pep, Raucous Raider",
            cost(&[generic(2), r(), g()]),
            vec![C::Noggle, C::Rogue],
            3,
            3,
        ))
    }
}

/// Veteran Ghoulcaller — {1}{B} 2/2 menace. A card of yours goes from graveyard to hand: a duplicate of it too.
pub fn veteran_ghoulcaller() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![on(
            EventKind::PutIntoHandFromGraveyard,
            EventScope::YourControl,
            duplicate(Selector::TriggerSource, to_your_hand()),
        )],
        ..creature("Veteran Ghoulcaller", cost(&[generic(1), b()]), vec![C::Human, C::Rogue], 2, 2)
    }
}
