//! The Unknown Event's playtest cards that needed one small rule each. Tests in `tests/recent_b/unknown_event.rs`.

use super::alchemy_kit::{legend, on_combat_damage};
use super::cmdr_kit::{
    act, arc, card, creature, each, filtered, grow, how_many, kind, may, mint, n, named, on, on_self, put, seq,
    stat, subject, tap_act, target_player, tgt, theirs, token, when, you_cast, yours,
};
use super::playtest_kit::*;
use super::unknown_event_a::{lord, random_token};
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword, LandType,
    Predicate, SelectionRequirement as R, Subtypes, Supertype,
};
use crate::effect::shortcut::{self, etb, on_attack};
use crate::effect::{Duration, Effect, LookPick, ManaPayload, PlayerRef, Selector, StaticEffect, Value, ZoneDest};
use crate::mana::{Color, SpendRestriction, b, cost, g, generic, r, u, w};
use crate::sets::{enters_tapped, tap_add_any_color, tap_add_colorless};
use crabomination_base::tokens::{food_token, treasure_token};

/// Crow Scarer — {4} 2/4. Everyone gets two black Birds. Birds are Cowards too; Cowards can't attack, nor block yours.
pub fn crow_scarer() -> CardDefinition {
    let mut crow = token("Bird", 1, 1, vec![Color::Black], vec![C::Bird]);
    crow.keywords = vec![Keyword::Flying];
    let coward = || R::Creature.and(kind(C::Coward));
    CardDefinition {
        static_abilities: vec![
            stat(
                "Birds are Cowards in addition to their other types.",
                StaticEffect::AddCreatureTypeToMatching { applies_to: each(kind(C::Bird)), creature_type: C::Coward },
            ),
            stat("Cowards can't attack.", StaticEffect::GrantKeyword { applies_to: each(coward()), keyword: Keyword::CantAttack }),
            lord(
                "Cowards can't block creatures you control.",
                R::Creature,
                0,
                0,
                vec![Keyword::CantBeBlockedByCreatureType(C::Coward)],
            ),
        ],
        triggered_abilities: vec![etb(Effect::EachPlayerDoes { who: PlayerRef::EachPlayer, body: Box::new(mint(n(2), crow)) })],
        ..creature("Crow Scarer", cost(&[generic(4)]), vec![C::Scarecrow], 2, 4)
    }
}

/// Mr. Wiggles, Helpful Butterfly — {2}{G} 1/1 flying, partner. Mono eminence, as your commander: your first upkeep fetches a tapped
/// Forest.
pub fn mr_wiggles_helpful_butterfly() -> CardDefinition {
    let mut help = super::cmdr_kit::upkeep(Effect::Search {
        who: PlayerRef::You,
        filter: R::HasLandType(LandType::Forest),
        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
    });
    help.event = help.event.command_zone_only().with_filter(both(
        Predicate::ValueEquals(Value::TurnsBegunBy(PlayerRef::You), n(1)),
        Predicate::ValueEquals(Value::CommandersColorIdentityCount(PlayerRef::You), n(1)),
    ));
    legend(CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Partner],
        triggered_abilities: vec![help],
        ..creature("Mr. Wiggles, Helpful Butterfly", cost(&[generic(2), g()]), vec![C::Insect], 1, 1)
    })
}

/// The Goblin Mastermind — {2}{B}{R} 3/3. From the battlefield or the command zone, all your permanents, spells and cards are
/// Goblins. A hit brings one of six Goblins at random.
pub fn the_goblin_mastermind() -> CardDefinition {
    let gang = ["Skirk Prospector", "Goblin Lackey", "Goblin Piledriver", "Goblin Warchief", "Boggart Harbinger", "Goblin Ringleader"];
    legend(CardDefinition {
        statics_in_command_zone: true,
        static_abilities: vec![
            stat(
                "Permanents you control are Goblins in addition to their other types.",
                StaticEffect::AddCreatureTypeToMatching { applies_to: each(yours(R::Permanent)), creature_type: C::Goblin },
            ),
            stat(
                "The same is true for spells you control and cards you own that aren't on the battlefield.",
                StaticEffect::OwnedCardsOffBattlefieldAreTypeToo { filter: R::Any, creature_type: C::Goblin },
            ),
        ],
        triggered_abilities: vec![on_combat_damage(random_token(&gang))],
        ..creature("The Goblin Mastermind", cost(&[generic(2), b(), r()]), vec![C::Goblin, C::Wizard], 3, 3)
    })
}

/// A legendary land that can be your commander, enters tapped, and rewards its `colors` spent on a spell of the `kind`.
fn command_land(name: &'static str, colors: &[Color], spell: R, reward: Effect, wake: ActivatedAbility) -> CardDefinition {
    /// Its own mana, told from another marked source's.
    const MARK: u8 = 7;
    let marked = |c: Color| add(ManaPayload::Restricted(Box::new(ManaPayload::Colors(vec![c])), SpendRestriction::MarksCast(MARK)));
    let mut spent = you_cast(spell.clone(), reward);
    spent.event = spent.event.with_filter(both(
        subject(spell),
        Predicate::CastWithMarkedMana { what: Selector::TriggerSource, mark: MARK },
    ));
    let mut abilities: Vec<ActivatedAbility> = colors.iter().map(|&c| tap_act(cost(&[]), marked(c))).collect();
    abilities.push(wake);
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        can_be_commander: true,
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![spent],
        activated_abilities: abilities,
        ..card(name, cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// The Goblin Sparring Grounds — a tapped {B}/{R} legend: Goblins cast with it are experience, and {B}{R} makes it a Goblin as big.
pub fn the_goblin_sparring_grounds() -> CardDefinition {
    let experience = || Value::ControllerExperience;
    let wake = Effect::Seq(vec![
        Effect::BecomeCreature {
            what: Selector::This,
            power: n(0),
            toughness: n(0),
            creature_types: vec![C::Goblin],
            keywords: vec![],
            duration: Duration::EndOfTurn,
        },
        Effect::SetBasePtLive { what: Selector::This, power: experience(), toughness: experience(), duration: Duration::EndOfTurn },
    ]);
    command_land(
        "The Goblin Sparring Grounds",
        &[Color::Black, Color::Red],
        kind(C::Goblin),
        Effect::AddExperience(n(1)),
        act(cost(&[b(), r()]), wake),
    )
}

/// The Magical City, New — a tapped {W}/{U}/{R} legend: legendary spells cast with it grow it, and {4} makes it a 1/1 Human Artist.
pub fn the_magical_city_new() -> CardDefinition {
    let wake = seq(vec![
        Effect::BecomeCreature {
            what: Selector::This,
            power: n(1),
            toughness: n(1),
            creature_types: vec![C::Human, C::Artist],
            keywords: vec![],
            duration: Duration::EndOfTurn,
        },
        Effect::SetCardTypesFor { what: Selector::This, card_types: vec![CardType::Creature], duration: Duration::EndOfTurn },
        Effect::BecomeColor {
            what: Selector::This,
            colors: vec![Color::White, Color::Blue, Color::Red],
            duration: Duration::EndOfTurn,
            additive: false,
        },
    ]);
    command_land(
        "The Magical City, New",
        &[Color::White, Color::Blue, Color::Red],
        R::HasSupertype(Supertype::Legendary),
        grow(Selector::This, 1),
        act(cost(&[generic(4)]), wake),
    )
}

/// Blended Twistling — {2}{G/W} 2/2 changeling, +X/+X for your devotion to hybrid.
pub fn blended_twistling() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Changeling],
        static_abilities: vec![stat(
            "This creature gets +X/+X, where X is your devotion to hybrid.",
            StaticEffect::PumpSelfByValue { amount: Value::DevotionToHybrid, per_power: 1, per_toughness: 1 },
        )],
        ..creature(
            "Blended Twistling",
            cost(&[generic(2), crate::mana::hybrid(Color::Green, Color::White)]),
            vec![C::Shapeshifter],
            2,
            2,
        )
    }
}

/// The Curve Keeper — {4}{W}{W} 3/3. Your creatures get +X/+0, X the longest unbroken curve among your nonland, nontoken permanents.
pub fn the_curve_keeper() -> CardDefinition {
    legend(CardDefinition {
        static_abilities: vec![stat(
            "Creatures you control get +X/+0, where X is the greatest number of consecutive nonland, nontoken permanents in a mana curve you control.",
            StaticEffect::PumpPTByValue { applies_to: each(yours(R::Creature)), power: Value::LongestManaCurve, toughness: n(0) },
        )],
        ..creature("The Curve Keeper", cost(&[generic(4), w(), w()]), vec![C::Human, C::Soldier], 3, 3)
    })
}

/// Xerex Squire — {2}{U} 1/1. Attacks: it takes the size of another creature of yours, along the hypotenuse.
pub fn xerex_squire() -> CardDefinition {
    let one = || arc(shortcut::chosen_one());
    let square = |v: Value| Value::Times(arc(v.clone()), arc(v));
    let c = || Value::RootUp(arc(Value::Sum(vec![square(Value::PowerOf(one())), square(Value::ToughnessOf(one()))])));
    let study = shortcut::choose_one_then(
        each(yours(R::Creature).and(R::OtherThanSource)),
        PlayerRef::You,
        Effect::SetBasePT { what: Selector::This, power: c(), toughness: c(), duration: Duration::EndOfTurn },
    );
    CardDefinition {
        triggered_abilities: vec![on_attack(study)],
        ..creature("Xerex Squire", cost(&[generic(2), u()]), vec![C::Human, C::Knight], 1, 1)
    }
}

/// Autumn Willow and Baron Sengir — {4}{B}{G} 5/5 shroud, flying. Your Vampires take a +2/+2 counter for each opposing creature they
/// hurt that dies.
pub fn autumn_willow_and_baron_sengir() -> CardDefinition {
    let feast = filtered(
        on(EventKind::CreatureDied, EventScope::AnyPlayer, put(Selector::This, CounterType::PlusTwoPlusTwo, 1)),
        subject(R::DamagedBySourceThisTurn.and(R::ControlledByOpponent)),
    );
    legend(CardDefinition {
        keywords: vec![Keyword::Shroud, Keyword::Flying],
        static_abilities: vec![stat(
            "Whenever a creature an opponent controls dies, put a +2/+2 counter on each Vampire you control that dealt damage to it this turn.",
            StaticEffect::GrantTriggeredAbility { filter: yours(kind(C::Vampire)), ability: Box::new(feast) },
        )],
        ..creature("Autumn Willow and Baron Sengir", cost(&[generic(4), b(), g()]), vec![C::Avatar, C::Vampire, C::Noble], 5, 5)
    })
}

/// Arcbound Mamba — {3}{G} 0/0 deathtouch, poison modular 2: its counters go to an artifact creature, or to a player as poison.
pub fn arcbound_mamba() -> CardDefinition {
    let left = || super::cmdr_kit::counters_on(Selector::This, CounterType::PlusOnePlusOne);
    let bite = may(
        "Put its +1/+1 counters on that player or artifact creature?",
        seq(vec![
            Effect::AddPoison { who: tgt(R::Player.or(R::Artifact.and(R::Creature))), amount: left() },
            Effect::AddCounter { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, amount: left() },
        ]),
    );
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        enters_with_counters: Some((CounterType::PlusOnePlusOne, n(2))),
        triggered_abilities: vec![on_self(EventKind::CreatureDied, bite)],
        ..also(CardType::Artifact, creature("Arcbound Mamba", cost(&[generic(3), g()]), vec![C::Snake], 0, 0))
    }
}

/// The Weekly Princess — {1}{R}{G} 3/3. Brings the day, grows at each dawn, and with seven counters burns the table. When she leaves,
/// there is no day or night.
pub fn the_weekly_princess() -> CardDefinition {
    let dawn = seq(vec![
        grow(Selector::This, 1),
        when(
            Predicate::SourceHasCountersAtLeast { counter: CounterType::PlusOnePlusOne, n: 7 },
            super::cmdr_kit::dmg(opponents(), Value::PowerOf(arc(Selector::This))),
        ),
    ]);
    let neither = both(
        Predicate::Not(Box::new(Predicate::IsDay)),
        Predicate::Not(Box::new(Predicate::IsNight)),
    );
    legend(CardDefinition {
        as_enters_effect: Some(when(neither, Effect::BecomeDay)),
        triggered_abilities: vec![
            filtered(on(EventKind::DayNightChanged, EventScope::AnyPlayer, dawn), Predicate::IsDay),
            on_self(EventKind::PermanentLeavesBattlefield, Effect::EndDayAndNight),
        ],
        ..creature("The Weekly Princess", cost(&[generic(1), r(), g()]), vec![C::Human, C::Noble], 3, 3)
    })
}

/// The Kinnan Hirer — {3}{G}{U} 2/2 flying, vigilance. Enters or hits: a nonlegendary Kinnan. {T}: any color. {5}{G}{U}: each Kinnan digs.
pub fn the_kinnan_hirer() -> CardDefinition {
    let kinnan = "Kinnan, Bonder Prodigy";
    let hire = || {
        seq(vec![
            random_token(&[kinnan]),
            Effect::ChangeSupertype {
                what: Selector::LastCreatedToken,
                supertype: Supertype::Legendary,
                gain: false,
                duration: Duration::Permanent,
            },
        ])
    };
    let dig = Effect::LookPickToHand(Box::new(LookPick {
        who: PlayerRef::You,
        count: n(5),
        pick_filter: Some(R::Creature.and(kind(C::Human).negate())),
        to_battlefield: true,
        optional: true,
        rest_bottom_random: true,
        ..Default::default()
    }));
    legend(CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        triggered_abilities: vec![etb(hire()), on_combat_damage(hire())],
        activated_abilities: vec![
            tap_add_any_color(),
            act(cost(&[generic(5), g(), u()]), Effect::ForEach { selector: each(yours(R::Creature.and(named(kinnan)))), body: Box::new(dig) }),
        ],
        ..creature("The Kinnan Hirer", cost(&[generic(3), g(), u()]), vec![C::Bird, C::Druid], 2, 2)
    })
}

/// The Sabertooth Wizard — {2}{B}{G} 3/2. Your legends get +1/+1 for each legend of yours that is a "The". Attacks: mill its power, then a
/// "The" from the graveyard: back to play for {W}{U}{B}{R}{G}, or to hand; with none, a Treasure.
pub fn the_sabertooth_wizard() -> CardDefinition {
    let the = || R::NameStartsWith("The ".into());
    let legends = || R::Creature.and(R::HasSupertype(Supertype::Legendary));
    let club = || how_many(yours(legends().and(the())));
    let buried = || Selector::CardsInZone {
        who: PlayerRef::You,
        zone: crate::card::Zone::Graveyard,
        filter: R::Creature.or(R::Planeswalker).and(the()),
    };
    let home = |to| Box::new(Effect::Move { what: shortcut::chosen_one(), to });
    let pick = shortcut::choose_one_then(
        buried(),
        PlayerRef::You,
        Effect::MayPay {
            description: "Pay {W}{U}{B}{R}{G} to return it to the battlefield?".into(),
            mana_cost: cost(&[w(), u(), b(), r(), g()]),
            body: home(onto_yours(false)),
            else_: Some(home(ZoneDest::Hand(PlayerRef::You))),
        },
    );
    legend(CardDefinition {
        static_abilities: vec![stat(
            "Each legendary creature you control gets +1/+1 for each legendary creature you control whose name begins with \"The.\"",
            StaticEffect::PumpPTByValue { applies_to: each(yours(legends())), power: club(), toughness: club() },
        )],
        triggered_abilities: vec![on_attack(seq(vec![
            Effect::Mill { who: Selector::You, amount: Value::NonNeg(arc(Value::PowerOf(arc(Selector::This)))) },
            Effect::If {
                cond: Predicate::SelectorExists(buried()),
                then: Box::new(pick),
                else_: Box::new(mint(n(1), treasure_token())),
            },
        ]))],
        ..creature("The Sabertooth Wizard", cost(&[generic(2), b(), g()]), vec![C::Squirrel, C::Wizard], 3, 2)
    })
}

/// Urza's Hot Dog Stand — an Urza's Vehicle land 3/3, hexproof from red. {C}; {7}: two Hot Dogs, each a Treasure when sold. Two Foods
/// crew it.
pub fn urzas_hot_dog_stand() -> CardDefinition {
    let mut dog = food_token();
    dog.name = "Hot Dog".into();
    let sold = filtered(
        on(EventKind::PermanentSacrificed, EventScope::YourControl, mint(n(1), treasure_token())),
        subject(named("Hot Dog")),
    );
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Land],
        subtypes: Subtypes {
            land_types: vec![LandType::Urza],
            artifact_subtypes: vec![ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        keywords: vec![Keyword::HexproofFromColor(Color::Red)],
        triggered_abilities: vec![sold],
        activated_abilities: vec![
            tap_add_colorless(),
            tap_act(cost(&[generic(7)]), mint(n(2), dog)),
            ActivatedAbility {
                tap_others_cost: Some((R::HasArtifactSubtype(ArtifactSubtype::Food), 2)),
                ..act(cost(&[]), Effect::AnimateAsCreature { what: Selector::This, duration: Duration::EndOfTurn })
            },
        ],
        power: 3,
        toughness: 3,
        ..card("Urza's Hot Dog Stand", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Hero's Uncle — {1}{W} 2/2. When he dies, a legendary team-up creature (one "and" another) from your library to your hand.
pub fn heros_uncle() -> CardDefinition {
    let team_up = R::Creature
        .and(R::HasSupertype(Supertype::Legendary))
        .and(R::NameContains(" and ".into()).or(R::NameContains(" & ".into())));
    CardDefinition {
        triggered_abilities: vec![shortcut::on_dies(shortcut::may_search(tutor_to_hand(team_up)))],
        ..creature("Hero's Uncle", cost(&[generic(1), w()]), vec![C::Human], 2, 2)
    }
}

/// Devoted Sultai — {2}{G} 3/3. Enters: a card of mana value up to your devotion to {U}, {B} and {G} back to hand.
pub fn devoted_sultai() -> CardDefinition {
    let deep = R::InYourGraveyard.and(R::ManaValueAtMostDevotionTo(vec![Color::Blue, Color::Black, Color::Green]));
    CardDefinition {
        triggered_abilities: vec![etb(may("Return that card to your hand?", super::cmdr_kit::to_hand(tgt(deep))))],
        ..creature("Devoted Sultai", cost(&[generic(2), g()]), vec![C::Snake, C::Druid], 3, 3)
    }
}

/// Devoted Jeskai — {3}{U} 3/4 flying. Enters: an opponent's creature of mana value up to your devotion to {U}, {R} and {W} goes home.
pub fn devoted_jeskai() -> CardDefinition {
    let light = theirs(R::Creature).and(R::ManaValueAtMostDevotionTo(vec![Color::Blue, Color::Red, Color::White]));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(may("Return that creature to its owner's hand?", super::cmdr_kit::to_hand(tgt(light))))],
        ..creature("Devoted Jeskai", cost(&[generic(3), u()]), vec![C::Bird, C::Monk], 3, 4)
    }
}

/// Hidetsugu's Poison Rite — {3}{B} Sorcery. Target player with exactly seven poison counters loses the game.
pub fn hidetsugus_poison_rite() -> CardDefinition {
    sorcery(
        "Hidetsugu's Poison Rite",
        cost(&[generic(3), b()]),
        target_player(R::PlayerWithPoison(7), Effect::LoseGame { who: PlayerRef::Target(0) }),
    )
}
