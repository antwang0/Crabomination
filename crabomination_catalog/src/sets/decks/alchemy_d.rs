//! Magic: The Gathering Arena's own cards, continued: every verb of
//! `alchemy_kit` at once. Tests in `tests/recent_b/alchemy_d.rs`.

use super::alchemy_kit::*;
use super::cmdr_kit::{
    arc, card, control, creature, dmg, each, end_step, etb_if, filtered, how_many, kind,
    lose, n, named, on, put, seq, stat, subject, tgt, up_to, when, you_cast, your_turn, yours,
};
use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword, LandType,
    PlaneswalkerSubtype, Predicate, SelectionRequirement as R, Subtypes, Supertype, TriggeredAbility, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, etb, on_attack, on_dies};
use crate::effect::{
    Conjured, DelayedTriggerKind, Effect, LibraryPosition, LoyaltyAbility, Perpetual, PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, b, cost, g, generic, r, u, w};

fn legend(d: CardDefinition) -> CardDefinition {
    CardDefinition { supertypes: vec![Supertype::Legendary], ..d }
}

fn once_each_turn(mut t: TriggeredAbility) -> TriggeredAbility {
    t.event.once_per_turn = true;
    t
}

fn second_main(effect: Effect) -> TriggeredAbility {
    on(EventKind::StepBegins(TurnStep::PostCombatMain), EventScope::YourControl, effect)
}

fn tapped_self() -> Predicate {
    Predicate::EntityMatches { what: Selector::This, filter: R::Tapped }
}

fn the_table() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

/// Mine Security — {1}{R} 3/1 trampler. Enters: a Flametongue Kavu into the top eight of your library, perpetually
/// castable for {0}.
pub fn mine_security() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(seq(vec![
            conjure("Flametongue Kavu", into_library(LibraryPosition::WithinTop(8))),
            perpetually(
                Selector::LastMoved,
                Perpetual { castable_for: Some(cost(&[generic(0)])), ..Default::default() },
            ),
        ]))],
        ..creature("Mine Security", cost(&[generic(1), r()]), vec![C::Kavu, C::Soldier], 3, 1)
    }
}

/// Hardened Bonds — {G} Enchantment. A +1/+1 counter is put on your creature, once each turn: seek a creature card,
/// perpetually +1/+1.
pub fn hardened_bonds() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![once_each_turn(filtered(
            on(
                EventKind::CounterAdded(CounterType::PlusOnePlusOne),
                EventScope::YourControl,
                seq(vec![seek(R::Creature), perpetual_pump(Selector::LastMoved, 1, 1)]),
            ),
            subject(R::Creature),
        ))],
        ..card("Hardened Bonds", cost(&[g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Urza's Construction Drone — {3} 3/3. Enters: the three Urza lands into your library, then shuffle. Attacks or dies:
/// seek an Urza's land card.
pub fn urzas_construction_drone() -> CardDefinition {
    let find = || seek(R::HasLandType(LandType::Urza));
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![
            etb(conjures(
                Conjured::Named(book(&["Urza's Mine", "Urza's Power Plant", "Urza's Tower"])),
                n(1),
                into_library(LibraryPosition::Shuffled),
            )),
            on_attack(find()),
            on_dies(find()),
        ],
        ..creature("Urza's Construction Drone", cost(&[generic(3)]), vec![C::Construct], 3, 3)
    }
}

/// Putrefying Rotboar — {2}{B}{B} 4/5 lifelink. A Boar of yours attacks: nonland cards in the defending player's hand
/// perpetually cost their caster 1 life.
pub fn putrefying_rotboar() -> CardDefinition {
    let toll = crate::effect::shortcut::on_cast(lose(Selector::You, 1));
    let theirs = Selector::CardsInZone { who: PlayerRef::DefendingPlayer, zone: Zone::Hand, filter: R::Nonland };
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![filtered(
            on(EventKind::Attacks, EventScope::YourControl, perpetual_trigger(theirs, toll)),
            subject(kind(C::Boar)),
        )],
        ..creature("Putrefying Rotboar", cost(&[generic(2), b(), b()]), vec![C::Elemental, C::Boar], 4, 5)
    }
}

/// Soulhunter Rakshasa — {3}{B}{B} 5/5, can't block. Enters, cast from your hand: 1 damage to target opponent for each
/// Swamp you control.
pub fn soulhunter_rakshasa() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        triggered_abilities: vec![etb_if(
            Predicate::SourceCastFromOwnersHand,
            dmg(tgt(R::OpponentPlayer), how_many(yours(R::HasLandType(LandType::Swamp)))),
        )],
        ..creature("Soulhunter Rakshasa", cost(&[generic(3), b(), b()]), vec![C::Demon], 5, 5)
    }
}

/// Machinist's Dismissal — {4}{U} Instant, {1} less for each artifact you control and artifact card in your hand. Counter
/// a noncreature spell.
pub fn machinists_dismissal() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This spell costs {1} less for each artifact you control and each artifact card in your hand.",
            StaticEffect::SelfCostReducedByValue {
                amount: Value::Sum(vec![how_many(yours(R::Artifact)), Value::CountOf(arc(in_hand(R::Artifact)))]),
            },
        )],
        ..card(
            "Machinist's Dismissal",
            cost(&[generic(4), u()]),
            CardType::Instant,
            Effect::CounterSpell { what: tgt(R::IsSpellOnStack.and(R::Noncreature)) },
        )
    }
}

/// Freyalise, Skyshroud Partisan — {1}{G}{G}, loyalty 4. +1: untap up to one Elf; it and a random Elf creature card in
/// your hand perpetually get +1/+1. -1: seek an Elf card. -6: a Regal Force onto the battlefield.
pub fn freyalise_skyshroud_partisan() -> CardDefinition {
    let elf = || kind(C::Elf);
    let ability = |loyalty_cost, effect| LoyaltyAbility { loyalty_cost, effect, ..Default::default() };
    CardDefinition {
        base_loyalty: 4,
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Freyalise], ..Default::default() },
        loyalty_abilities: vec![
            ability(
                1,
                seq(vec![
                    up_to(
                        1,
                        elf().and(R::Permanent),
                        seq(vec![
                            Effect::Untap { what: Selector::Target(0), up_to: None },
                            perpetual_pump(Selector::Target(0), 1, 1),
                        ]),
                    ),
                    perpetual_pump(random_of(in_hand(R::Creature.and(elf()))), 1, 1),
                ]),
            ),
            ability(-1, seek(elf())),
            ability(-6, conjure("Regal Force", onto_battlefield(false))),
        ],
        ..legend(card(
            "Freyalise, Skyshroud Partisan",
            cost(&[generic(1), g(), g()]),
            CardType::Planeswalker,
            Effect::Noop,
        ))
    }
}

/// Goblin Trapfinder — {R} 1/1. Dies: seek a creature card of mana value 3 or less that perpetually has haste, costs {1}
/// less, and is sacrificed at your end step.
pub fn goblin_trapfinder() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(seq(vec![
            seek(R::Creature.and(R::ManaValueAtMost(3))),
            perpetually(
                Selector::LastMoved,
                Perpetual {
                    keywords: vec![Keyword::Haste],
                    cost_less: Some(n(1)),
                    triggered: vec![end_step(Effect::SacrificeSource)],
                    ..Default::default()
                },
            ),
        ]))],
        ..creature("Goblin Trapfinder", cost(&[r()]), vec![C::Goblin], 1, 1)
    }
}

/// Honor the Past — {2}{W} Sorcery. A creature card of mana value 6 or less from your graveyard to the battlefield; it's an
/// artifact.
pub fn honor_the_past() -> CardDefinition {
    card(
        "Honor the Past",
        cost(&[generic(2), w()]),
        CardType::Sorcery,
        seq(vec![
            Effect::Move {
                what: tgt(R::Creature.and(R::InYourGraveyard).and(R::ManaValueAtMost(6))),
                to: onto_battlefield(false),
            },
            Effect::SetCardTypesTo {
                what: Selector::Target(0),
                card_types: vec![CardType::Artifact],
            },
        ]),
    )
}

/// A double-teamer: its trigger ahead of the rest.
fn team(mut d: CardDefinition) -> CardDefinition {
    d.triggered_abilities.insert(0, on_attack(Effect::DoubleTeam));
    d
}

/// Tiefling Outcasts — {R} 1/1 double team. Your other Demons, Devils, Imps and Tieflings get +1/+0.
pub fn tiefling_outcasts() -> CardDefinition {
    let kin = kind(C::Demon).or(kind(C::Devil)).or(kind(C::Imp)).or(kind(C::Tiefling));
    team(CardDefinition {
        static_abilities: vec![stat(
            "Other Demons, Devils, Imps, and Tieflings you control get +1/+0.",
            StaticEffect::PumpPT { applies_to: each(yours(kin.and(R::OtherThanSource))), power: 1, toughness: 0 },
        )],
        ..creature("Tiefling Outcasts", cost(&[r()]), vec![C::Tiefling, C::Peasant], 1, 1)
    })
}

/// Moradin's Disciples — {3}{W} 2/3 double team. Attacks: tap a creature the defending player controls.
pub fn moradins_disciples() -> CardDefinition {
    team(CardDefinition {
        triggered_abilities: vec![on_attack(Effect::Tap {
            what: tgt(R::Creature.and(R::ControlledByDefendingPlayer)),
        })],
        ..creature("Moradin's Disciples", cost(&[generic(3), w()]), vec![C::Dwarf, C::Cleric], 2, 3)
    })
}

/// Amber-Plate Ainok — {1}{G} 2/2 double team. Your second main phase, if tapped: it endures 1.
pub fn amber_plate_ainok() -> CardDefinition {
    team(CardDefinition {
        triggered_abilities: vec![second_main(when(
            tapped_self(),
            Effect::Endure { target: Selector::This, n: n(1) },
        ))],
        ..creature("Amber-Plate Ainok", cost(&[generic(1), g()]), vec![C::Dog, C::Mercenary], 2, 2)
    })
}

/// Gnoll Hunting Party — {5}{R} 4/4 double team, {1} less for each creature you attacked with this turn. First strike on
/// your turn.
pub fn gnoll_hunting_party() -> CardDefinition {
    team(CardDefinition {
        static_abilities: vec![
            stat(
                "This spell costs {1} less to cast for each creature you attacked with this turn.",
                StaticEffect::SelfCostReducedByValue {
                    amount: Value::CreaturesAttackedWithThisTurn(PlayerRef::You),
                },
            ),
            stat(
                "During your turn, this creature has first strike.",
                StaticEffect::SelfHasKeywordWhilePredicate {
                    keyword: Keyword::FirstStrike,
                    condition: your_turn(),
                },
            ),
        ],
        ..creature("Gnoll Hunting Party", cost(&[generic(5), r()]), vec![C::Gnoll], 4, 4)
    })
}

/// Replicating Terror — {1}{B} Instant. Each opponent sacrifices a nontoken creature; a duplicate of each into your
/// graveyard.
pub fn replicating_terror() -> CardDefinition {
    card(
        "Replicating Terror",
        cost(&[generic(1), b()]),
        CardType::Instant,
        seq(vec![
            Effect::Sacrifice { who: the_table(), count: n(1), filter: R::Creature.and(R::NotToken) },
            duplicate(Selector::SacrificedThisResolution { filter: R::Creature }, ZoneDest::Graveyard),
        ]),
    )
}

/// Jessie Zane, Fangbringer — {1}{G}{G} 3/4 deathtouch. Enters, or you cast a Snake spell: an Ambush Viper into the top six
/// of your library, perpetually with "When this creature enters, draw a card."
pub fn jessie_zane_fangbringer() -> CardDefinition {
    let viper = || {
        seq(vec![
            conjure("Ambush Viper", into_library(LibraryPosition::WithinTop(6))),
            perpetual_trigger(Selector::LastMoved, etb(draw_n(1))),
        ])
    };
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![etb(viper()), you_cast(kind(C::Snake), viper())],
        ..legend(creature(
            "Jessie Zane, Fangbringer",
            cost(&[generic(1), g(), g()]),
            vec![C::Human, C::Assassin],
            3,
            4,
        ))
    }
}

/// Chittering Skullspeaker — {1}{B} 1/1. Enters: your Skullspeakers intensify, then draw and lose that many.
pub fn chittering_skullspeaker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            perpetually(
                Selector::CardsYouOwn(named("Chittering Skullspeaker")),
                Perpetual { intensify: Some(n(1)), ..Default::default() },
            ),
            Effect::Draw { who: Selector::You, amount: Value::SourceIntensity },
            Effect::LoseLife { who: Selector::You, amount: Value::SourceIntensity },
        ]))],
        ..creature("Chittering Skullspeaker", cost(&[generic(1), b()]), vec![C::Squirrel, C::Warlock], 1, 1)
    }
}

/// Ethrimik, Imagined Fiend — {1}{W}{W} 4/4. Enters: manifest dread. Your other creatures get +1/+1. It can't attack or
/// block while you control another creature.
pub fn ethrimik_imagined_fiend() -> CardDefinition {
    let other = || R::Creature.and(R::OtherThanSource);
    let idle = |keyword| {
        stat(
            "As long as you control another creature, Ethrimik can't attack or block.",
            StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition: control(other()) },
        )
    };
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ManifestDread { who: PlayerRef::You })],
        static_abilities: vec![
            stat(
                "Other creatures you control get +1/+1.",
                StaticEffect::PumpPT { applies_to: each(yours(other())), power: 1, toughness: 1 },
            ),
            idle(Keyword::CantAttack),
            idle(Keyword::CantBlock),
        ],
        ..legend(creature(
            "Ethrimik, Imagined Fiend",
            cost(&[generic(1), w(), w()]),
            vec![C::Illusion, C::Beast],
            4,
            4,
        ))
    }
}

/// Fear of Change — {G}{U} 2/3. Enters or dies: exile another creature you control for a random creature card two mana
/// values up.
pub fn fear_of_change() -> CardDefinition {
    let change = || {
        when(
            control(R::Creature.and(R::OtherThanSource)),
            choose_one_then(
                each(yours(R::Creature.and(R::OtherThanSource))),
                PlayerRef::You,
                Effect::WithX {
                    x: Value::Sum(vec![Value::ManaValueOf(arc(chosen_one())), n(2)]),
                    body: Box::new(seq(vec![
                        Effect::Exile { what: chosen_one() },
                        conjures(
                            Conjured::RandomMatching(R::Creature.and(R::ManaValueExactlyXFromCost)),
                            n(1),
                            onto_battlefield(false),
                        ),
                    ])),
                },
            ),
        )
    };
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        triggered_abilities: vec![etb(change()), on_dies(change())],
        ..creature("Fear of Change", cost(&[g(), u()]), vec![C::Nightmare], 2, 3)
    }
}

/// Kardum, Patron of Flames — {2}{R}{R} 4/3 haste. Attacks: a flame counter, then seek a card of that mana value into
/// exile. Dies: those cards into your hand, discarded at the end of your next turn.
pub fn kardum_patron_of_flames() -> CardDefinition {
    let flames = || super::cmdr_kit::counters_on(Selector::This, CounterType::Flame);
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![
            on_attack(seq(vec![
                put(Selector::This, CounterType::Flame, 1),
                Effect::WithX {
                    x: flames(),
                    body: Box::new(Effect::ExileFaceDown {
                        body: Box::new(seek_to(
                            R::ManaValueExactlyXFromCost,
                            n(1),
                            ZoneDest::ExileWithSourceStamp,
                        )),
                    }),
                },
            ])),
            on_dies(seq(vec![
                Effect::Move {
                    what: Selector::CardsInZone {
                        who: PlayerRef::You,
                        zone: Zone::Exile,
                        filter: R::ExiledWithSource,
                    },
                    to: to_your_hand(),
                },
                discard_later(DelayedTriggerKind::YourNextTurnsEndStep),
            ])),
        ],
        ..legend(creature("Kardum, Patron of Flames", cost(&[generic(2), r(), r()]), vec![C::Demon], 4, 3))
    }
}

/// Nashi, Illusion Gadgeteer — {1}{B}{G}{U} 4/4 menace, ward {2}. Enters: a duplicate of a card in your graveyard into your
/// hand; a nonland one perpetually has flash.
pub fn nashi_illusion_gadgeteer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Ward(crate::card::WardCost::generic(2))],
        triggered_abilities: vec![etb(choose_one_then(
            in_graveyard(R::Any),
            PlayerRef::You,
            seq(vec![
                duplicate(chosen_one(), to_your_hand()),
                perpetual_keywords(
                    Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: R::Nonland },
                    vec![Keyword::Flash],
                ),
            ]),
        ))],
        ..legend(creature(
            "Nashi, Illusion Gadgeteer",
            cost(&[generic(1), b(), g(), u()]),
            vec![C::Rat, C::Rogue],
            4,
            4,
        ))
    }
}

/// Hangarback Assembler — {1}{W} Artifact. Start your engines! Enters: a Hangarback Walker onto the battlefield with a
/// +1/+1 counter. Max speed: your end step puts one on each artifact creature and Vehicle you control.
pub fn hangarback_assembler() -> CardDefinition {
    let crewable = R::Artifact.and(R::Creature).or(R::HasArtifactSubtype(crate::card::ArtifactSubtype::Vehicle));
    CardDefinition {
        keywords: vec![Keyword::StartYourEngines],
        triggered_abilities: vec![
            etb(seq(vec![
                conjure("Hangarback Walker", onto_battlefield(false)),
                put(Selector::LastMoved, CounterType::PlusOnePlusOne, 1),
            ])),
            filtered(
                end_step(put(each(yours(crewable)), CounterType::PlusOnePlusOne, 1)),
                Predicate::SpeedAtLeast { who: PlayerRef::You, speed: 4 },
            ),
        ],
        ..card("Hangarback Assembler", cost(&[generic(1), w()]), CardType::Artifact, Effect::Noop)
    }
}

/// Norn's Fetchling — {1}{W} 1/1 toxic 1. Enters: a Plains into your hand; corrupted, you may seek a nonland card instead.
pub fn norns_fetchling() -> CardDefinition {
    let plains = || conjure("Plains", to_your_hand());
    CardDefinition {
        keywords: vec![Keyword::Toxic(1)],
        triggered_abilities: vec![etb(Effect::If {
            cond: Predicate::CorruptedActive { who: PlayerRef::You },
            then: Box::new(Effect::MayDoElse {
                description: "Seek a nonland card instead of conjuring a Plains?".into(),
                body: Box::new(seek(R::Nonland)),
                else_: Box::new(plains()),
            }),
            else_: Box::new(plains()),
        })],
        ..creature("Norn's Fetchling", cost(&[generic(1), w()]), vec![C::Phyrexian, C::Insect], 1, 1)
    }
}

/// Ace Flockbringer — {1}{W}{U} 3/3 flier. You cast a creature spell without flying, once each turn: a duplicate of it into
/// your hand, perpetually with flying.
pub fn ace_flockbringer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![once_each_turn(you_cast(
            R::Creature.and(R::HasKeyword(Keyword::Flying).negate()),
            seq(vec![
                duplicate(Selector::TriggerSource, to_your_hand()),
                perpetual_keywords(Selector::LastMoved, vec![Keyword::Flying]),
            ]),
        ))],
        ..creature("Ace Flockbringer", cost(&[generic(1), w(), u()]), vec![C::Bird, C::Scout], 3, 3)
    }
}

/// Teyo, Aegis Adept — {2}{W}{W}, loyalty 4. +1: up to one creature's base power perpetually becomes
/// its toughness, and it can attack despite defender. -2: a Lumbering Lightshield onto the battlefield. -6: an emblem that
/// returns a white creature card each end step and gains life equal to its toughness.
pub fn teyo_aegis_adept() -> CardDefinition {
    let ability = |loyalty_cost, effect| LoyaltyAbility { loyalty_cost, effect, ..Default::default() };
    let recall = end_step(seq(vec![
        Effect::Move {
            what: tgt(R::Creature.and(R::HasColor(Color::White)).and(R::InYourGraveyard)),
            to: onto_battlefield(false),
        },
        super::cmdr_kit::gain_by(Value::ToughnessOf(arc(Selector::Target(0)))),
    ]));
    CardDefinition {
        base_loyalty: 4,
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Teyo], ..Default::default() },
        loyalty_abilities: vec![
            ability(
                1,
                up_to(
                    1,
                    R::Creature,
                    perpetually(
                        Selector::Target(0),
                        Perpetual {
                            base_power: Some(Value::ToughnessOf(arc(Selector::Target(0)))),
                            keywords: vec![Keyword::AttacksAsThoughNoDefender],
                            ..Default::default()
                        },
                    ),
                ),
            ),
            ability(-2, conjure("Lumbering Lightshield", onto_battlefield(false))),
            ability(
                -6,
                Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Teyo, Aegis Adept".into(),
                    triggered: vec![recall],
                    statics: vec![],
                },
            ),
        ],
        ..legend(card(
            "Teyo, Aegis Adept",
            cost(&[generic(2), w(), w()]),
            CardType::Planeswalker,
            Effect::Noop,
        ))
    }
}
