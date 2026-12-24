//! Magic: The Gathering Arena's own cards, the odds and ends. Tests in
//! `tests/recent_b/alchemy_i.rs`.

use super::alchemy_books as books;
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, card, control, creature, dmg, each, end_step, filtered, gain_by, how_many, kind, mint, n, named, on, on_self,
    pump_by, seq, stat, subject, tgt, token, upkeep, when, you_cast, yours,
};
use crate::card::{
    ActivatedAbility, Adventure, ArtifactSubtype, CardDefinition, CardType, CreatureType as C, EventKind, EventScope,
    Keyword, MayPlayDuration, ModesWiden, Predicate, SelectionRequirement as R, StaticAbility, Subtypes,
    TokenDefinition, Zone,
};
use crate::effect::shortcut::{chosen_one, etb, on_attack, on_dies, target_any, unearth};
use crate::effect::{
    Conjured, DelayedTriggerKind, Effect, LibraryPosition, Perpetual, PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::mana::{Color, b, cost, g, generic, r, u, w};

/// Prophet of the Planeswalker — {1}{W} 1/4. Enters: a planeswalker you control or hold is beheld, and its loyalty abilities
/// perpetually cost an additional [+1].
pub fn prophet_of_the_planeswalker() -> CardDefinition {
    let near = Selector::Both(arc(each(yours(R::Planeswalker))), arc(in_hand(R::Planeswalker)));
    let blessing = perpetually(chosen_one(), Perpetual { loyalty_shift: 1, ..Default::default() });
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseSomeAmong {
            what: near,
            chooser: PlayerRef::You,
            count: n(1),
            up_to: true,
            chosen: Box::new(blessing),
            other: Box::new(Effect::Noop),
        })],
        ..creature("Prophet of the Planeswalker", cost(&[generic(1), w()]), vec![C::Human, C::Cleric], 1, 4)
    }
}

/// Consumed by History — {1}{R} Sorcery. Nontoken creatures that die this turn perpetually gain unearth {5}. 3 damage to
/// each creature.
pub fn consumed_by_history() -> CardDefinition {
    let relic = perpetually(
        Selector::TriggerSource,
        Perpetual { activated: vec![unearth(cost(&[generic(5)]))], ..Default::default() },
    );
    card(
        "Consumed by History",
        cost(&[generic(1), r()]),
        CardType::Sorcery,
        seq(vec![
            Effect::TriggersThisTurn {
                triggered: vec![filtered(
                    on(EventKind::CreatureDied, EventScope::AnyPlayer, relic),
                    subject(R::NotToken),
                )],
            },
            dmg(each(R::Creature), n(3)),
        ]),
    )
}

/// Assemble from Parts — {B} Instant. A creature card in your graveyard perpetually gains "{1}{B}{B}, exile this: a 4/4
/// black Zombie copy, then this is shuffled into your library."
pub fn assemble_from_parts() -> CardDefinition {
    let copy = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: n(1),
        source: Selector::This,
        extra_creature_types: vec![C::Zombie],
        extra_card_types: vec![],
        override_pt: Some((4, 4)),
        override_colors: Some(vec![Color::Black]),
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    let rebuild = ActivatedAbility {
        from_graveyard: true,
        exile_self_cost: true,
        sorcery_speed: true,
        ..act(
            cost(&[generic(1), b(), b()]),
            seq(vec![
                copy,
                Effect::Move { what: Selector::This, to: into_library(LibraryPosition::Shuffled) },
            ]),
        )
    };
    card(
        "Assemble from Parts",
        cost(&[b()]),
        CardType::Instant,
        perpetually(
            tgt(R::Creature.and(R::InYourGraveyard)),
            Perpetual { activated: vec![rebuild], ..Default::default() },
        ),
    )
}

/// Kamachal, Ship's Mascot — {2}{R} 2/2 menace. {R}: +1/+0. Connects: a Treasure, and a random card of mana value equal to
/// the damage from that library, castable this turn.
pub fn kamachal_ships_mascot() -> CardDefinition {
    let hold = Selector::CardsInZone {
        who: PlayerRef::DefendingPlayer,
        zone: Zone::Library,
        filter: R::Nonland.and(R::ManaValueExactlyXFromCost),
    };
    let plunder = Effect::WithX {
        x: Value::TriggerEventAmount,
        body: Box::new(seq(vec![
            Effect::ClearLastMoved,
            Effect::Move { what: random_of(hold), to: ZoneDest::Exile },
            playable(MayPlayDuration::EndOfThisTurn, false),
        ])),
    };
    CardDefinition {
        keywords: vec![Keyword::Menace],
        activated_abilities: vec![act(cost(&[r()]), pump_by(Selector::This, n(1), n(0)))],
        triggered_abilities: vec![on_combat_damage(seq(vec![
            crate::effect::shortcut::mint_treasures(1),
            plunder,
        ]))],
        ..legend(creature(
            "Kamachal, Ship's Mascot",
            cost(&[generic(2), r()]),
            vec![C::Dinosaur, C::Pirate],
            2,
            2,
        ))
    }
}

/// Junkyard Scrapper — {2}{R} 3/3. A nontoken artifact of yours enters: a random cheaper nonland artifact card is exiled
/// from your library, castable until the end of your next turn.
pub fn junkyard_scrapper() -> CardDefinition {
    let less = Value::Diff(arc(Value::ManaValueOf(arc(Selector::TriggerSource))), arc(n(1)));
    let heap = in_library(R::Artifact.and(R::Nonland).and(R::ManaValueAtMostXFromCost));
    let dig = when(
        Predicate::ValueAtLeast(less.clone(), n(0)),
        Effect::WithX {
            x: less,
            body: Box::new(seq(vec![
                Effect::ClearLastMoved,
                Effect::Move { what: random_of(heap), to: ZoneDest::Exile },
                playable(MayPlayDuration::EndOfControllersNextTurn, false),
            ])),
        },
    );
    CardDefinition {
        triggered_abilities: vec![enters_yours(R::Artifact.and(R::NotToken), dig)],
        ..creature("Junkyard Scrapper", cost(&[generic(2), r()]), vec![C::Goblin, C::Artificer], 3, 3)
    }
}

/// Bank Job — {1}{B}{R} Enchantment. Your upkeep: exile your library's bottom creature card, castable this turn. Still there
/// at the end step, it goes to your graveyard for a Treasure.
pub fn bank_job() -> CardDefinition {
    let vault = Selector::TakeLast { inner: arc(in_library(R::Creature)), count: arc(n(1)) };
    let fence = when(
        Predicate::EntityMatches { what: Selector::Target(0), filter: R::InExile },
        seq(vec![
            Effect::Move { what: Selector::Target(0), to: ZoneDest::Graveyard },
            crate::effect::shortcut::mint_treasures(1),
        ]),
    );
    CardDefinition {
        triggered_abilities: vec![upkeep(seq(vec![
            Effect::Move { what: vault, to: ZoneDest::Exile },
            when(
                Predicate::SelectorExists(Selector::LastMoved),
                seq(vec![
                    playable(MayPlayDuration::EndOfThisTurn, false),
                    Effect::DelayUntilWithCapture {
                        kind: DelayedTriggerKind::NextEndStep,
                        capture: Selector::LastMoved,
                        body: Box::new(fence),
                    },
                ]),
            ),
        ]))],
        ..card("Bank Job", cost(&[generic(1), b(), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Switchgrass Grazer — {2}{R}{R} 4/4 haste, saddle 1. Attacks: 1 damage to any target; saddled, a creature so hit perpetually
/// can't block or heal.
pub fn switchgrass_grazer() -> CardDefinition {
    let scar = Perpetual {
        keywords: vec![Keyword::CantBlock],
        statics: vec![StaticAbility {
            description: "Damage isn't removed from this creature during cleanup steps.",
            effect: StaticEffect::KeepsDamageThroughCleanup,
        }],
        ..Default::default()
    };
    let saddled = Predicate::All(vec![
        Predicate::SourceSaddled,
        Predicate::EntityMatches { what: Selector::Target(0), filter: R::Creature },
    ]);
    CardDefinition {
        keywords: vec![Keyword::Haste, Keyword::Saddle(1)],
        triggered_abilities: vec![on_attack(seq(vec![
            dmg(target_any(), n(1)),
            when(saddled, perpetually(Selector::Target(0), scar)),
        ]))],
        ..creature("Switchgrass Grazer", cost(&[generic(2), r(), r()]), vec![C::Horse, C::Mount], 4, 4)
    }
}

/// Valiant Batrider — {2}{W} 3/3 flier. Connects: that player gets a boon, their next noncreature spell costs {1} more or
/// each of their opponents draws.
pub fn valiant_batrider() -> CardDefinition {
    let toll = Effect::MayPayBy {
        who: PlayerRef::You,
        description: "Pay {1} so your opponents don't draw?".into(),
        mana_cost: cost(&[generic(1)]),
        body: Box::new(Effect::Noop),
        else_: Some(Box::new(Effect::Draw { who: Selector::Player(PlayerRef::EachOpponent), amount: n(1) })),
    };
    let burden = Effect::AsPlayer {
        who: PlayerRef::DefendingPlayer,
        body: Box::new(boon(you_cast(R::Noncreature, toll))),
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_combat_damage(burden)],
        ..creature("Valiant Batrider", cost(&[generic(2), w()]), vec![C::Human, C::Knight], 3, 3)
    }
}

/// The Conundrum of Bowls — {2}{U}{U} Saga. I: seek a card cheaper than your hand is big. II: a dearer one. III: a spell of
/// exactly that mana value is free from your hand.
pub fn the_conundrum_of_bowls() -> CardDefinition {
    let hand = || Value::HandSizeOf(PlayerRef::You);
    let small = Effect::WithX {
        x: Value::Diff(arc(hand()), arc(n(1))),
        body: Box::new(when(
            Predicate::ValueAtLeast(hand(), n(1)),
            seek(R::ManaValueAtMostXFromCost),
        )),
    };
    let large = Effect::WithX { x: hand(), body: Box::new(seek(R::ManaValueAtMostXFromCost.negate())) };
    let exact = Effect::WithX {
        x: hand(),
        body: Box::new(Effect::MayCastFromHandFreeMatching {
            filter: R::ManaValueAtMostControllerHand
                .and(R::ManaValueExactlyXFromCost),
            max_mv: Value::XFromCost,
            else_: Box::new(Effect::Noop),
        }),
    };
    saga(
        "The Conundrum of Bowls",
        cost(&[generic(2), u(), u()]),
        vec![(1, small), (2, large), (3, exact)],
    )
}

/// High Marshal Arguel — {1}{W}{B} 3/1. Dies: an Arguel's Blood Fast, which may transform; or, with both of its faces in
/// play, two 4/3 flying Vampire Demons.
pub fn high_marshal_arguel() -> CardDefinition {
    let fiend = TokenDefinition {
        keywords: vec![Keyword::Flying],
        ..token("Vampire Demon", 4, 3, vec![Color::White, Color::Black], vec![C::Vampire, C::Demon])
    };
    let both = Predicate::All(vec![
        control(R::Enchantment.and(named("Arguel's Blood Fast"))),
        control(R::Land.and(named("Temple of Aclazotz"))),
    ]);
    let bequest = Effect::If {
        cond: both,
        then: Box::new(mint(n(2), fiend)),
        else_: Box::new(seq(vec![
            conjure("Arguel's Blood Fast", onto_battlefield(false)),
            super::cmdr_kit::may("Transform it?", Effect::Transform { what: Selector::LastMoved }),
        ])),
    };
    CardDefinition {
        triggered_abilities: vec![on_dies(bequest)],
        ..legend(creature(
            "High Marshal Arguel",
            cost(&[generic(1), w(), b()]),
            vec![C::Vampire, C::Knight],
            3,
            1,
        ))
    }
}

/// Porcine Portent // Lend a Ham — {3}{W} Enchantment. Enters: a Pig of your choice. Your Boars get +1/+1. {2}{B} Instant —
/// Adventure: exile a creature, gain 1 life for each Boar you control.
pub fn porcine_portent() -> CardDefinition {
    let boars = || yours(R::Creature.and(kind(C::Boar)));
    CardDefinition {
        triggered_abilities: vec![etb(conjures(
            Conjured::ChosenFrom(book(books::THREE_PIGS)),
            n(1),
            onto_battlefield(false),
        ))],
        static_abilities: vec![stat(
            "Boars you control get +1/+1.",
            StaticEffect::PumpPT { applies_to: each(boars()), power: 1, toughness: 1 },
        )],
        adventure: Some(Box::new(Adventure {
            name: "Lend a Ham",
            cost: cost(&[generic(2), b()]),
            card_types: vec![CardType::Instant],
            effect: seq(vec![Effect::Exile { what: tgt(R::Creature) }, gain_by(how_many(boars()))]),
        })),
        ..card("Porcine Portent", cost(&[generic(3), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Surge of Acclaim — {1}{U} Instant, jump-start. Seek a card with start your engines, or a nonland card; both at max speed.
pub fn surge_of_acclaim() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::JumpStart],
        modes_widen: Some(ModesWiden::If(Predicate::SpeedAtLeast { who: PlayerRef::You, speed: 4 })),
        ..card(
            "Surge of Acclaim",
            cost(&[generic(1), u()]),
            CardType::Instant,
            Effect::ChooseModesCast {
                modes: vec![seek(R::HasKeyword(Keyword::StartYourEngines)), seek(R::Nonland)],
                min: 1,
                max: 1,
                allow_repeats: false,
            },
        )
    }
}

/// Semblance Scanner — {2}{U} 3/2 Equipment creature, reconfigure {1}. It or the creature it equips connects: a duplicate of
/// that card, no token, to hand.
pub fn semblance_scanner() -> CardDefinition {
    let scan = |what: Selector| {
        when(
            Predicate::EntityMatches { what: what.clone(), filter: R::NotToken },
            duplicate(what, to_your_hand()),
        )
    };
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            creature_types: vec![C::Shapeshifter],
            ..Default::default()
        },
        keywords: vec![Keyword::Reconfigure(cost(&[generic(1)]))],
        triggered_abilities: vec![
            on_combat_damage(scan(Selector::This)),
            filtered(
                on(
                    EventKind::DealsCombatDamageToPlayer,
                    EventScope::AnyPlayer,
                    scan(Selector::TriggerSource),
                ),
                Predicate::TriggerSourceIsSourceHost,
            ),
        ],
        ..creature("Semblance Scanner", cost(&[generic(2), u()]), vec![], 3, 2)
    }
}

/// Effluence Devourer — {B}{R}{G} 4/3, blitz {B}{R}{G}. You sacrifice a creature: it perpetually gains "{2}, exile this from
/// your graveyard: an X/X Ooze, X this card's power."
pub fn effluence_devourer() -> CardDefinition {
    let own = || Value::PowerOf(arc(Selector::This));
    let ooze = ActivatedAbility {
        from_graveyard: true,
        exile_self_cost: true,
        sorcery_speed: true,
        ..act(
            cost(&[generic(2)]),
            mint(
                n(1),
                TokenDefinition {
                    dynamic_pt: Some((own(), own())),
                    ..token("Ooze", 0, 0, vec![Color::Green], vec![C::Ooze])
                },
            ),
        )
    };
    let seep = |what| perpetually(what, Perpetual { activated: vec![ooze.clone()], ..Default::default() });
    let mana = || cost(&[b(), r(), g()]);
    CardDefinition {
        alternative_cost: Some(crate::effect::shortcut::blitz(mana())),
        triggered_abilities: vec![
            on_self(EventKind::CreatureSacrificed, seep(Selector::This)),
            filtered(
                on(EventKind::CreatureSacrificed, EventScope::YourControl, seep(Selector::TriggerSource)),
                subject(R::OtherThanSource),
            ),
        ],
        ..creature("Effluence Devourer", mana(), vec![C::Crocodile], 4, 3)
    }
}

/// Saint Elenda — {4}{W}{W}{W} 4/7 lifelink. Enters: a card of your choice from its spellbook, free this turn. Your end step,
/// if you gained life: an X/X Avatar, X the life gained this turn.
pub fn saint_elenda() -> CardDefinition {
    let gained = || Value::LifeGainedThisTurn(PlayerRef::You);
    let avatar = TokenDefinition {
        dynamic_pt: Some((gained(), gained())),
        ..token("Avatar", 0, 0, vec![Color::White], vec![C::Avatar])
    };
    let blessed = Predicate::PlayerGainedLifeThisTurn { who: PlayerRef::You };
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![
            etb(seq(vec![
                conjures(Conjured::ChosenFrom(book(books::SAINT_ELENDA)), n(1), to_your_hand()),
                playable(MayPlayDuration::EndOfThisTurn, true),
            ])),
            crate::effect::shortcut::intervening_if(end_step(when(blessed, mint(n(1), avatar)))),
        ],
        ..legend(creature(
            "Saint Elenda",
            cost(&[generic(4), w(), w(), w()]),
            vec![C::Vampire, C::Cleric],
            4,
            7,
        ))
    }
}
