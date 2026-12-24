//! Magic: The Gathering Arena's own cards, the last of them, A to G. Tests in
//! `tests/recent_b/alchemy_k.rs`.

use super::alchemy_books as books;
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, card, creature, dmg, each, end_step, etb_if, filtered, grant_eot, how_many, kind, may, mint, n, named,
    not, on, on_self, put, sac_act, seq, shed, stat, subject, tap_act, target_player, tgt, theirs, to_hand, token, up_to,
    upkeep, when, you_cast, yours,
};
use crate::card::{
    ActivatedAbility, AdditionalCastCost, Adventure, AlternativeCost, ArtifactSubtype, CardDefinition, CardType, CaseData,
    CounterType, CreatureType as C, EnchantmentSubtype, EventKind, EventScope, Gift, Keyword, LandType, Predicate,
    Prototype, RoomDoor, RoomDoors, SelectionRequirement as R, StationBand, Subtypes, TokenDefinition,
    WardCost, Zone,
};
use crate::effect::shortcut::{
    etb, intervening_if, investigate, landfall, on_attack, on_dies, repartee, target_any, unearth,
};
use crate::effect::{
    Conjure, Conjured, DelayedTriggerKind, Duration, Effect, LibraryPosition, Perpetual, PlayerRef, Selector, StaticEffect,
    Value, ZoneDest,
};
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

fn walker_or_creature() -> R {
    R::Creature.or(R::Planeswalker)
}

fn owners_battlefield(tapped: bool) -> ZoneDest {
    ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped }
}

/// Absorb Energy — {1}{U}{U} Instant. Counter target spell; cards in your hand sharing a card type with it perpetually
/// cost {1} less.
pub fn absorb_energy() -> CardDefinition {
    card(
        "Absorb Energy",
        cost(&[generic(1), u(), u()]),
        CardType::Instant,
        seq(vec![
            Effect::CounterSpell { what: tgt(R::IsSpellOnStack) },
            perpetual_discount(in_hand(R::SharesCardTypeWithTarget), 1),
        ]),
    )
}

/// Accident-Prone Apprentice // Amphibian Accident — {1}{R} 1/1. Your noncreature spells grow it for good, in exile too.
/// {1}{U} Instant — Adventure: a creature is a plain blue 1/1 Frog this turn.
pub fn accident_prone_apprentice() -> CardDefinition {
    let what = || tgt(R::Creature);
    let duration = Duration::EndOfTurn;
    let accident = seq(vec![
        Effect::LoseAllAbilities { what: what(), duration },
        Effect::BecomeColor { what: what(), colors: vec![Color::Blue], duration, additive: false },
        Effect::BecomeCreatureType { what: what(), creature_types: vec![C::Frog], duration },
        Effect::SetBasePT { what: what(), power: n(1), toughness: n(1), duration },
    ]);
    CardDefinition {
        triggered_abilities: in_exile_too(you_cast(R::Noncreature, perpetual_pump(Selector::This, 1, 1))),
        adventure: Some(Box::new(Adventure {
            name: "Amphibian Accident",
            cost: cost(&[generic(1), u()]),
            card_types: vec![CardType::Instant],
            effect: accident,
        })),
        ..creature("Accident-Prone Apprentice", cost(&[generic(1), r()]), vec![C::Otter, C::Wizard], 1, 1)
    }
}

/// Albiorix, Goose Tyrant // Wild Goose Chase — {1}{G}{U} 3/3 flying, trample, ward {1}. Your sacrificed tokens grow it for
/// good, in exile too. {G}{U} Instant — Adventure: draw two, discard two, a Food.
pub fn albiorix_goose_tyrant() -> CardDefinition {
    let feast = filtered(
        on(EventKind::PermanentSacrificed, EventScope::YourControl, perpetual_pump(Selector::This, 1, 1)),
        subject(R::IsToken),
    );
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample, Keyword::Ward(WardCost::generic(1))],
        triggered_abilities: in_exile_too(feast),
        adventure: Some(Box::new(Adventure {
            name: "Wild Goose Chase",
            cost: cost(&[g(), u()]),
            card_types: vec![CardType::Instant],
            effect: seq(vec![
                draw_n(2),
                super::cmdr_kit::discards(Selector::You, 2, false),
                mint(n(1), crabomination_base::tokens::food_token()),
            ]),
        })),
        ..legend(creature("Albiorix, Goose Tyrant", cost(&[generic(1), g(), u()]), vec![C::Bird], 3, 3))
    }
}

/// Steady Tortoise // Harried Dash — {4}{G} 3/3 ward {2}. You attack: it grows for good, in exile too. {R} Sorcery —
/// Adventure: a 1/1 Rabbit with haste.
pub fn steady_tortoise() -> CardDefinition {
    let rabbit = token("Rabbit", 1, 1, vec![Color::White], vec![C::Rabbit]);
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::generic(2))],
        triggered_abilities: in_exile_too(on(
            EventKind::YouAttack,
            EventScope::YourControl,
            perpetual_pump(Selector::This, 1, 1),
        )),
        adventure: Some(Box::new(Adventure {
            name: "Harried Dash",
            cost: cost(&[r()]),
            card_types: vec![CardType::Sorcery],
            effect: seq(vec![mint(n(1), rabbit), grant_eot(Selector::LastCreatedTokens, Keyword::Haste)]),
        })),
        ..creature("Steady Tortoise", cost(&[generic(4), g()]), vec![C::Turtle], 3, 3)
    }
}

/// Advanced Floral Invocations — {B/G} Class. Landfall: mill two. 2: landfall, creature cards in your graveyard
/// perpetually get +1/+1. 3: play lands and cast creatures from there, those with a finality counter.
pub fn advanced_floral_invocations() -> CardDefinition {
    let hue = || hybrid(Color::Black, Color::Green);
    let level = |mana: ManaCost, from: u8| ActivatedAbility {
        sorcery_speed: true,
        condition: Some(Predicate::SourceClassLevelIs(from)),
        ..act(mana, Effect::AdvanceClassLevel)
    };
    let third = |description, inner| {
        stat(description, StaticEffect::WhileClassLevelAtLeast { n: 3, inner: Box::new(inner) })
    };
    let bloom = landfall(when(
        Predicate::SourceClassLevelAtLeast(2),
        perpetual_pump(in_graveyard(R::Creature), 1, 1),
    ));
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Class], ..Default::default() },
        triggered_abilities: vec![
            landfall(Effect::Mill { who: Selector::You, amount: n(2) }),
            filtered(bloom, Predicate::SourceClassLevelAtLeast(2)),
        ],
        static_abilities: vec![
            third("You may play lands from your graveyard.", StaticEffect::MayPlayLandsFromGraveyard),
            third(
                "You may cast creature spells from your graveyard.",
                StaticEffect::CastFromGraveyardMatching { filter: R::Creature },
            ),
            third(
                "A creature you cast this way enters with a finality counter on it.",
                StaticEffect::MatchingEntersWithExtraCounters {
                    filter: R::Creature.and(R::WasCastFromGraveyard),
                    kind: CounterType::Finality,
                    amount: 1,
                },
            ),
        ],
        activated_abilities: vec![level(cost(&[hue()]), 1), level(cost(&[generic(4), hue(), hue()]), 2)],
        ..card("Advanced Floral Invocations", cost(&[hue()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Antique Collector — {1}{G} 2/2, unblockable by power 2 or less. Enters: your creatures perpetually gain "When this
/// dies, you may shuffle it into its owner's library. If you do, investigate."
pub fn antique_collector() -> CardDefinition {
    let there = || Predicate::EntityMatches { what: Selector::This, filter: R::InGraveyard };
    let relic = on_dies(when(
        there(),
        may(
            "Shuffle it into its owner's library to investigate?",
            when(
                there(),
                seq(vec![
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled },
                    },
                    investigate(1),
                ]),
            ),
        ),
    ));
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2)],
        triggered_abilities: vec![etb(perpetual_trigger(each(yours(R::Creature)), relic))],
        ..creature("Antique Collector", cost(&[generic(1), g()]), vec![C::Human, C::Rogue], 2, 2)
    }
}

/// Archival Whorl — {3}{U}{U} Sorcery, gift a Rhystic Study. Shuffle your hand and graveyard into your library and draw
/// seven; without the gift, so does each other player.
pub fn archival_whorl() -> CardDefinition {
    let wheel = |who: PlayerRef| {
        seq(vec![
            Effect::ShuffleHandAndGraveyardIntoLibrary { who: who.clone() },
            Effect::Draw { who: Selector::Player(who), amount: n(7) },
        ])
    };
    let study = Effect::Conjure(Box::new(Conjure {
        who: PlayerRef::ChosenPlayerOfSource,
        what: Conjured::Named(book(&["Rhystic Study"])),
        count: n(1),
        to: onto_battlefield(false),
    }));
    CardDefinition {
        gift: Some(Box::new(Gift {
            label: "a Rhystic Study",
            gifted_effect: seq(vec![study, wheel(PlayerRef::You)]),
        })),
        ..card(
            "Archival Whorl",
            cost(&[generic(3), u(), u()]),
            CardType::Sorcery,
            wheel(PlayerRef::EachPlayer),
        )
    }
}

/// Pool Resources — {2}{U} Instant, gift a tapped Fish. Draw two cards; with the gift, seek two nonland cards instead.
pub fn pool_resources() -> CardDefinition {
    let fish = TokenDefinition { tapped: true, ..token("Fish", 1, 1, vec![Color::Blue], vec![C::Fish]) };
    CardDefinition {
        gift: Some(Box::new(Gift {
            label: "a tapped Fish",
            gifted_effect: seq(vec![
                Effect::CreateToken { who: PlayerRef::ChosenPlayerOfSource, count: n(1), definition: arc(fish) },
                seek_n(R::Nonland, 2),
            ]),
        })),
        ..card("Pool Resources", cost(&[generic(2), u()]), CardType::Instant, draw_n(2))
    }
}

/// Argothian Uprooting — {X}{G} Sorcery. X lands of yours get two +1/+1 counters and are 0/0 Elementals with reach, haste
/// and "Leaves the battlefield: conjure a tapped Forest."
pub fn argothian_uprooting() -> CardDefinition {
    let sprout = seq(vec![
        put(Selector::Target(0), CounterType::PlusOnePlusOne, 2),
        Effect::BecomeCreature {
            what: Selector::Target(0),
            power: n(0),
            toughness: n(0),
            creature_types: vec![C::Elemental],
            keywords: vec![Keyword::Reach, Keyword::Haste],
            duration: Duration::Permanent,
        },
        Effect::GrantTriggeredAbility {
            what: Selector::Target(0),
            trigger: Box::new(on_self(
                EventKind::PermanentLeavesBattlefield,
                conjure("Forest", onto_battlefield(true)),
            )),
            duration: Duration::Permanent,
        },
    ]);
    card(
        "Argothian Uprooting",
        cost(&[x(), g()]),
        CardType::Sorcery,
        Effect::TargetsExactlyX { body: Box::new(up_to(20, yours(R::Land), sprout)) },
    )
}

/// Bail Out — {B} Instant, overload {2}{B}{B}. Until end of turn a creature of yours gains "When this dies, return it tapped
/// under its owner's control. It deals 1 damage to each opponent."
pub fn bail_out() -> CardDefinition {
    let rescue = |what| Effect::GrantTriggeredAbility {
        what,
        trigger: Box::new(on_dies(seq(vec![Effect::ReturnSelfTapped, dmg(opponents(), n(1))]))),
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        alternative_cost: Some(AlternativeCost {
            mana_cost: cost(&[generic(2), b(), b()]),
            effect_override: Some(rescue(each(yours(R::Creature)))),
            ..Default::default()
        }),
        ..card("Bail Out", cost(&[b()]), CardType::Instant, rescue(tgt(yours(R::Creature))))
    }
}

/// Brazen Boarding — {2}{U}{R} Sorcery. 4 damage to a creature or planeswalker; the excess is the mana value of a Pirate
/// from its spellbook, Admiral Beckett Brass at 4 or more.
pub fn brazen_boarding() -> CardDefinition {
    // Its spellbook has one Pirate at each mana value.
    let crew = ["Spyglass Siren", "Staunch Crewmate", "Corsair Captain", "Admiral Beckett Brass"];
    let excess = |least| Predicate::ValueAtLeast(Value::ExcessDamageDealtThisResolution, n(least));
    let at = |i: usize, below: Effect| Effect::If {
        cond: excess(i as i32 + 1),
        then: Box::new(conjure(crew[i], onto_battlefield(false))),
        else_: Box::new(below),
    };
    card(
        "Brazen Boarding",
        cost(&[generic(2), u(), r()]),
        CardType::Sorcery,
        seq(vec![dmg(tgt(walker_or_creature()), n(4)), at(3, at(2, at(1, at(0, Effect::Noop))))]),
    )
}

/// Brittle Blast — {2}{R} Instant. Your opponents' creatures and planeswalkers perpetually gain "If this would die, exile
/// it instead." 5 damage to a creature or planeswalker.
pub fn brittle_blast() -> CardDefinition {
    card(
        "Brittle Blast",
        cost(&[generic(2), r()]),
        CardType::Instant,
        seq(vec![
            perpetually(
                each(theirs(walker_or_creature())),
                Perpetual { dies_to_exile: true, ..Default::default() },
            ),
            dmg(tgt(walker_or_creature()), n(5)),
        ]),
    )
}

/// Caldera Breaker — {3}{R}{R}{R} 6/6 trample. Enters: exile every Mountain card from your library and deal that much to an
/// opponent's creature or planeswalker. Dies: they enter, and four Volcanic Geysers go into your library.
pub fn caldera_breaker() -> CardDefinition {
    let mountains = || exiled_with_this(R::Any);
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![
            etb(seq(vec![
                Effect::Move {
                    what: in_library(R::HasLandType(LandType::Mountain)),
                    to: ZoneDest::ExileWithSourceStamp,
                },
                Effect::ShuffleLibrary { who: PlayerRef::You },
                when(
                    Predicate::SelectorExists(mountains()),
                    Effect::ReflexiveTrigger {
                        body: Box::new(dmg(tgt(theirs(walker_or_creature())), Value::CountOf(arc(mountains())))),
                    },
                ),
            ])),
            on_dies(seq(vec![
                Effect::Move { what: Selector::CardExiledWithSource, to: owners_battlefield(false) },
                conjure_n("Volcanic Geyser", 4, into_library(LibraryPosition::Shuffled)),
            ])),
        ],
        ..creature("Caldera Breaker", cost(&[generic(3), r(), r(), r()]), vec![C::Golem], 6, 6)
    }
}

/// Calim, Djinn Emperor — {3}{U}{U}{U} 5/6 flier, ward {2}. {1}{U}, discard it: tap a nonland permanent, draw, and exile two
/// more Calims from your graveyard to return it tapped. Discarded: another Calim seventh from the top.
pub fn calim_djinn_emperor() -> CardDefinition {
    let others = || in_graveyard(named("Calim, Djinn Emperor").and(R::OtherThanSource));
    let back = when(
        Predicate::EntityMatches { what: Selector::This, filter: R::InGraveyard },
        Effect::Move { what: Selector::This, to: onto_battlefield(true) },
    );
    let breath = seq(vec![
        up_to(1, R::Permanent.and(R::Nonland), Effect::Tap { what: Selector::Target(0) }),
        draw_n(1),
        when(
            Predicate::SelectorCountAtLeast { sel: others(), n: n(2) },
            may(
                "Exile two other Calims from your graveyard to return this one?",
                seq(vec![
                    Effect::Exile { what: Selector::Take { inner: arc(others()), count: arc(n(2)) } },
                    Effect::ReflexiveTrigger { body: Box::new(back) },
                ]),
            ),
        ),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Ward(WardCost::generic(2))],
        activated_abilities: vec![ActivatedAbility {
            from_hand: true,
            discard_self_cost: true,
            ..act(cost(&[generic(1), u()]), breath)
        }],
        triggered_abilities: vec![on_self(
            EventKind::CardDiscarded,
            conjure("Calim, Djinn Emperor", into_library(LibraryPosition::FromTop(6))),
        )],
        ..legend(creature(
            "Calim, Djinn Emperor",
            cost(&[generic(3), u(), u(), u()]),
            vec![C::Djinn, C::Noble],
            5,
            6,
        ))
    }
}

/// Candela, Aegis of Adagia — {W} Spacecraft, flash. Enters: return a creature of yours to hand, perpetually +1/+1.
/// Station; 8+: a 3/3 flier that, connecting, deploys a creature card of mana value 3 or less.
pub fn candela_aegis_of_adagia() -> CardDefinition {
    let deploy = Effect::PutFromHandOntoBattlefield {
        who: PlayerRef::You,
        filter: R::Creature.and(R::ManaValueAtMost(3)),
        count: n(1),
        tapped: false,
        haste: false,
        sacrifice_eot: false,
        return_eot: false,
        then: None,
    };
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Spacecraft], ..Default::default() },
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(up_to(
            1,
            yours(R::Creature),
            seq(vec![perpetual_pump(Selector::Target(0), 1, 1), to_hand(Selector::Target(0))]),
        ))],
        activated_abilities: vec![crate::effect::shortcut::station()],
        station: vec![StationBand {
            min: 8,
            keywords: vec![Keyword::Flying],
            pt: Some((3, 3)),
            triggers: vec![on_combat_damage(deploy)],
            ..Default::default()
        }],
        ..legend(card("Candela, Aegis of Adagia", cost(&[w()]), CardType::Artifact, Effect::Noop))
    }
}

/// Captivating Crossroads — Land. Tapped in your first three turns if you were the starting player. As it enters, choose a
/// color; {T}: that color.
pub fn captivating_crossroads() -> CardDefinition {
    let early = Predicate::All(vec![
        started(),
        super::cmdr_kit::your_turn(),
        Predicate::ValueAtMost(Value::TurnsBegunBy(PlayerRef::You), n(3)),
    ]);
    CardDefinition {
        static_abilities: vec![stat(
            "During your first three turns of the game, this land enters tapped if you were the starting player.",
            StaticEffect::EntersTappedUnless { applies_to: Selector::This, condition: not(early) },
        )],
        as_enters_effect: Some(Effect::ChooseColorForSelf),
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::AddMana { who: PlayerRef::You, pool: crate::effect::ManaPayload::ChosenColorOfSource },
        )],
        ..card("Captivating Crossroads", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// "Damage isn't removed from creatures during cleanup steps."
pub(super) fn damage_stays() -> crate::card::StaticAbility {
    stat(
        "Damage isn't removed from creatures during cleanup steps.",
        StaticEffect::CreaturesKeepDamageThroughCleanup,
    )
}

/// Case of the Market Melee — {1}{R} Case. Enters: 1 damage to any target. Damage stays on creatures. Solved at three
/// damaged creatures: you attack, and that many damage divided as you choose.
pub fn case_of_the_market_melee() -> CardDefinition {
    let volley = Effect::DealDamageDivided {
        total: Value::TriggerEventAmount,
        filter: R::any_target(),
        max_targets: 20,
        retaliate_to_source: false,
    };
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Case], ..Default::default() },
        triggered_abilities: vec![etb(dmg(target_any(), n(1)))],
        static_abilities: vec![damage_stays()],
        case: Some(Box::new(CaseData {
            to_solve: Predicate::ValueAtLeast(how_many(R::Creature.and(R::HasMarkedDamage)), n(3)),
            solved_triggered: vec![filtered(
                on(EventKind::YouAttack, EventScope::YourControl, volley),
                Predicate::AttackedWithCreatureMatching { who: PlayerRef::You, filter: R::Creature },
            )],
            ..Default::default()
        })),
        ..card("Case of the Market Melee", cost(&[generic(1), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Victory of the Pyrohammer — {3}{R}{R} Saga. I: 4 damage to each creature and planeswalker, and damage stays on creatures
/// while it's here. II, III: 1 damage to each.
pub fn victory_of_the_pyrohammer() -> CardDefinition {
    let burn = |amount| dmg(each(walker_or_creature()), n(amount));
    let ember = Effect::AddCopiableStaticAbilities { what: Selector::This, statics: vec![damage_stays()] };
    saga(
        "Victory of the Pyrohammer",
        cost(&[generic(3), r(), r()]),
        vec![(1, seq(vec![burn(4), ember])), (2, burn(1)), (3, burn(1))],
    )
}

/// Chaos Balor — {3}{R}{R} 4/5 flier. Attacks or dies: two of a hand traded for nonland cards; 2 damage and two Treasures;
/// 2 damage to creatures that perpetually get +2/+0 — each at a different player.
pub fn chaos_balor() -> CardDefinition {
    let player = || tgt(R::Player);
    let treasures = Effect::CreateToken {
        who: PlayerRef::Target(0),
        count: n(2),
        definition: arc(crabomination_base::tokens::treasure_token()),
    };
    let crowd = || Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature };
    let modes = || Effect::ChooseN {
        picks: vec![2, 0],
        up_to: None,
        modes: vec![
            seq(vec![
                Effect::Discard { who: player(), amount: Value::HandSizeOf(PlayerRef::Target(0)), random: false },
                Effect::Seek {
                    who: PlayerRef::Target(0),
                    filter: R::Nonland,
                    count: Value::CardsDiscardedThisEffect,
                    to: ZoneDest::Hand(PlayerRef::Target(0)),
                },
            ]),
            seq(vec![dmg(player(), n(2)), treasures.clone()]),
            target_player(R::Player, seq(vec![dmg(crowd(), n(2)), perpetual_pump(crowd(), 2, 0)])),
        ],
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(modes()), on_dies(modes())],
        ..creature("Chaos Balor", cost(&[generic(3), r(), r()]), vec![C::Demon], 4, 5)
    }
}

/// Craterous Stomp — {1}{R} Kindred Instant — Giant. 3 damage to an opponent's creature; that player's others become Cowards
/// that can't block Giants or Warriors.
pub fn craterous_stomp() -> CardDefinition {
    let rest = || Selector::OtherCreaturesControlledByControllerOf(arc(Selector::Target(0)));
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Instant],
        subtypes: Subtypes { creature_types: vec![C::Giant], ..Default::default() },
        ..card(
            "Craterous Stomp",
            cost(&[generic(1), r()]),
            CardType::Instant,
            seq(vec![
                dmg(tgt(theirs(R::Creature)), n(3)),
                Effect::AddCreatureTypes {
                    what: rest(),
                    creature_types: vec![C::Coward],
                    duration: Duration::Permanent,
                },
                Effect::GrantKeyword {
                    what: rest(),
                    keyword: Keyword::CantBlockMatching(arc(kind(C::Giant).or(kind(C::Warrior)))),
                    duration: Duration::Permanent,
                },
            ]),
        )
    }
}

fn room(name: &'static str, mana: ManaCost, left: RoomDoor, right: RoomDoor) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Room], ..Default::default() },
        room: Some(Box::new(RoomDoors { left, right })),
        ..card(name, mana, CardType::Enchantment, Effect::Noop)
    }
}

/// Crude Abattoir // Unsavory Kitchen — {R} // {2}{R} Room. Unlocked: 2 damage to a creature. // Your noncombat damage to a
/// creature: a creature card in your hand perpetually gets +2/+0 and haste.
pub fn crude_abattoir_unsavory_kitchen() -> CardDefinition {
    let spice = Perpetual { pump: Some((n(2), n(0))), keywords: vec![Keyword::Haste], ..Default::default() };
    let cook = Effect::IfTriggerDamageNoncombat {
        body: Box::new(choose_in_hand(R::Creature, |it| perpetually(it, spice))),
    };
    let yours_did_it = Predicate::All(vec![
        subject(R::Creature),
        Predicate::SamePlayer(PlayerRef::TriggerEventPlayer, PlayerRef::You),
    ]);
    room(
        "Crude Abattoir // Unsavory Kitchen",
        cost(&[r()]),
        RoomDoor {
            name: "Crude Abattoir".into(),
            cost: cost(&[r()]),
            triggered_abilities: vec![on_self(EventKind::DoorUnlocked, dmg(tgt(R::Creature), n(2)))],
            ..Default::default()
        },
        RoomDoor {
            name: "Unsavory Kitchen".into(),
            cost: cost(&[generic(2), r()]),
            triggered_abilities: vec![filtered(
                on(EventKind::DealtDamage, EventScope::AnyPlayer, cook),
                yours_did_it,
            )],
            ..Default::default()
        },
    )
}

/// Solitary Study // Endless Corridor — {1}{W} // {1}{W} Room. Your creatures get +1/+0. // Unlocked: a duplicate of this
/// Room to hand, and a creature of yours gains first strike.
pub fn solitary_study_endless_corridor() -> CardDefinition {
    let on_and_on = seq(vec![
        duplicate(Selector::This, to_your_hand()),
        Effect::ReflexiveTrigger { body: Box::new(grant_eot(tgt(yours(R::Creature)), Keyword::FirstStrike)) },
    ]);
    room(
        "Solitary Study // Endless Corridor",
        cost(&[generic(1), w()]),
        RoomDoor {
            name: "Solitary Study".into(),
            cost: cost(&[generic(1), w()]),
            static_abilities: vec![stat(
                "Creatures you control get +1/+0.",
                StaticEffect::PumpPT { applies_to: each(yours(R::Creature)), power: 1, toughness: 0 },
            )],
            ..Default::default()
        },
        RoomDoor {
            name: "Endless Corridor".into(),
            cost: cost(&[generic(1), w()]),
            triggered_abilities: vec![on_self(EventKind::DoorUnlocked, on_and_on)],
            ..Default::default()
        },
    )
}

/// Darigaaz, Shivan Champion — {2}{B}{R}{G} 5/5 flier. Your end step: a random Dragon from its spellbook, exiled face down
/// with three egg counters; each upkeep takes one, and it hatches.
pub fn darigaaz_shivan_champion() -> CardDefinition {
    let egg = || Predicate::SourceHasCountersAtLeast { counter: CounterType::Egg, n: 1 };
    let hatch = while_exiled(upkeep(seq(vec![
        shed(Selector::This, CounterType::Egg, 1),
        when(not(egg()), Effect::Move { what: Selector::This, to: onto_battlefield(false) }),
    ])));
    let lay = seq(vec![
        Effect::ExileFaceDown {
            body: Box::new(conjures(Conjured::RandomFrom(book(books::DARIGAAZ)), n(1), ZoneDest::Exile)),
        },
        put(Selector::LastMoved, CounterType::Egg, 3),
        perpetual_trigger(Selector::LastMoved, hatch),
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

/// Dragonsoul Prodigy — {2}{R} 2/2. Your first Omen spell each turn: a duplicate of the card onto the battlefield with
/// haste, shuffled away at the next end step.
pub fn dragonsoul_prodigy() -> CardDefinition {
    let summon = seq(vec![
        duplicate(Selector::TriggerSource, onto_battlefield(false)),
        grant_eot(Selector::LastMoved, Keyword::Haste),
        Effect::DelayUntilWithCapture {
            kind: DelayedTriggerKind::NextEndStep,
            capture: Selector::LastMoved,
            body: Box::new(Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled },
            }),
        },
    ]);
    CardDefinition {
        triggered_abilities: vec![once_each_turn(filtered(
            on(EventKind::SpellCast, EventScope::YourControl, summon),
            Predicate::CastSpellIsOmen,
        ))],
        ..creature("Dragonsoul Prodigy", cost(&[generic(2), r()]), vec![C::Human, C::Monk], 2, 2)
    }
}

/// "Enchanted creature gets +1/+1. When this token is put into a graveyard, each opponent loses 1 life." The other role
/// tokens live in another catalog part.
fn wicked_role() -> TokenDefinition {
    TokenDefinition {
        name: "Wicked".into(),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura, EnchantmentSubtype::Role],
            ..Default::default()
        },
        equipped_bonus: Some(crate::card::EquipBonus { power: 1, toughness: 1, ..Default::default() }),
        triggered_abilities: vec![on_self(
            EventKind::PermanentDied,
            Effect::LoseLife { who: opponents(), amount: n(1) },
        )],
        ..Default::default()
    }
}

/// Dunbarrow Revivalist — {1}{B} 3/1 bargain. Enters: a boon, a Wicked Role on one of your next creatures; bargained, a
/// creature card back to hand.
pub fn dunbarrow_revivalist() -> CardDefinition {
    let crown = Effect::CreateTokenAttachedTo {
        target: Selector::TriggerSource,
        definition: arc(wicked_role()),
    };
    let raise = crate::effect::shortcut::choose_one_then(
        in_graveyard(R::Creature),
        PlayerRef::You,
        to_hand(crate::effect::shortcut::chosen_one()),
    );
    CardDefinition {
        keywords: vec![Keyword::Bargain],
        triggered_abilities: vec![etb(seq(vec![
            boon(once_per_batch(enters_yours(R::Creature, crown))),
            when(Predicate::SpellWasBargained, raise),
        ]))],
        ..creature("Dunbarrow Revivalist", cost(&[generic(1), b()]), vec![C::Human, C::Warlock], 3, 1)
    }
}

/// Fear of Ridicule — {1}{B}{B} 2/3 enchantment creature. Your enchantment creatures have menace and, connecting, exile a
/// random creature card from that player's library for a 1/1 enchantment copy.
pub fn fear_of_ridicule() -> CardDefinition {
    let ours = || R::Enchantment.and(R::Creature);
    let library =
        Selector::CardsInZone { who: PlayerRef::DefendingPlayer, zone: Zone::Library, filter: R::Creature };
    let mock = if_moved(
        Effect::Move { what: random_of(library), to: ZoneDest::Exile },
        Effect::CreateTokenCopyOf {
            who: PlayerRef::You,
            count: n(1),
            source: Selector::LastMoved,
            extra_creature_types: vec![],
            extra_card_types: vec![CardType::Enchantment],
            override_pt: Some((1, 1)),
            override_colors: None,
            enters_tapped: false,
            non_legendary: false,
            legendary: false,
            extra_keywords: vec![],
            no_mana_cost: false,
            enters_with_counters: None,
            remove_keywords: vec![],
        },
    );
    let mut jeer = filtered(
        on(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl, mock),
        subject(ours()),
    );
    jeer.event = jeer.event.once_per_batch_per_player();
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        static_abilities: vec![stat(
            "Enchantment creatures you control have menace.",
            StaticEffect::GrantKeyword { applies_to: each(yours(ours())), keyword: Keyword::Menace },
        )],
        triggered_abilities: vec![jeer],
        ..creature("Fear of Ridicule", cost(&[generic(1), b(), b()]), vec![C::Nightmare], 2, 3)
    }
}

/// Forgeborn Phoenix — {1}{R}{R} 2/2 Equipment creature, flying, reconfigure {R}; the wearer flies. It or the wearer dies:
/// that card perpetually rises when an equipped creature of yours connects.
pub fn forgeborn_phoenix() -> CardDefinition {
    let rise = |kind| {
        filtered(
            on(kind, EventScope::FromYourGraveyard, Effect::ReturnSelfTapped),
            subject(yours(R::Creature.and(R::IsEquipped))),
        )
    };
    let spark = |what| {
        perpetually(
            what,
            Perpetual {
                triggered: vec![
                    rise(EventKind::DealsCombatDamageToPlayer),
                    rise(EventKind::DealsCombatDamageToPlaneswalker),
                ],
                ..Default::default()
            },
        )
    };
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![C::Phoenix],
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Flying, Keyword::Reconfigure(cost(&[r()]))],
        equipped_bonus: Some(crate::card::EquipBonus { keywords: vec![Keyword::Flying], ..Default::default() }),
        triggered_abilities: vec![
            on_dies(spark(Selector::This)),
            filtered(
                on(EventKind::CreatureDied, EventScope::AnyPlayer, spark(Selector::TriggerSource)),
                Predicate::TriggerSourceIsSourceHost,
            ),
        ],
        ..creature("Forgeborn Phoenix", cost(&[generic(1), r(), r()]), vec![], 2, 2)
    }
}

/// Forgefire Automaton — {7} 8/5, prototype {2}{B} 3/2. Your upkeep: return a creature card of lesser power from your
/// graveyard, its base power perpetually this creature's.
pub fn forgefire_automaton() -> CardDefinition {
    let smaller = R::Creature.and(R::InYourGraveyard).and(R::PowerLessThanSource);
    let match_me =
        Perpetual { base_power: Some(Value::PowerOf(arc(Selector::This))), ..Default::default() };
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        prototype: Some(Box::new(Prototype { cost: cost(&[generic(2), b()]), power: 3, toughness: 2 })),
        triggered_abilities: vec![upkeep(seq(vec![
            Effect::Move { what: tgt(smaller), to: onto_battlefield(false) },
            perpetually(Selector::LastMoved, match_me),
        ]))],
        ..creature("Forgefire Automaton", cost(&[generic(7)]), vec![C::Construct], 8, 5)
    }
}

/// Gilded Ambusher — {1}{B}{R} 4/2. Attacks: sacrifice another nonland permanent and each opponent exiles a nonland,
/// nontoken permanent and a random nonland library card, and takes their total mana value.
pub fn gilded_ambusher() -> CardDefinition {
    let library = Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Library, filter: R::Nonland };
    let taken = Selector::ExiledThisResolution { filter: R::OwnedByYou };
    // Each opponent in turn is the body's "you".
    let toll = Effect::EachPlayerDoes {
        who: PlayerRef::EachOpponent,
        body: Box::new(seq(vec![
            Effect::PlayerExilesPermanents {
                who: PlayerRef::You,
                count: n(1),
                filter: R::Nonland.and(R::NotToken),
            },
            Effect::Exile { what: random_of(library) },
            dmg(Selector::You, Value::TotalManaValueOf(arc(taken))),
        ])),
    };
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        triggered_abilities: vec![on_attack(Effect::MaySacrifice {
            description: "Sacrifice another nonland permanent?".into(),
            filter: R::Nonland.and(R::OtherThanSource),
            count: n(1),
            then: Box::new(Effect::ReflexiveTrigger { body: Box::new(toll) }),
            else_: None,
        })],
        ..creature("Gilded Ambusher", cost(&[generic(1), b(), r()]), vec![C::Lizard, C::Glimmer], 4, 2)
    }
}

/// Gitrog, Horror of Zhava — {2}{B}{G} 6/6 menace. Each combat, untapped: an opponent may sacrifice a nontoken creature to
/// tap it, and you seek a land onto the battlefield. Landfall: the land perpetually gains "{B}{G}, {T}, sacrifice: draw."
pub fn gitrog_horror_of_zhava() -> CardDefinition {
    let untapped = || Predicate::EntityMatches { what: Selector::This, filter: R::Untapped };
    let fed = seq(vec![
        Effect::Sacrifice {
            who: Selector::Player(PlayerRef::AcceptingPlayer),
            count: n(1),
            filter: R::Creature.and(R::NotToken),
        },
        when(
            Predicate::PlayerSacrificedThisResolution(PlayerRef::AcceptingPlayer),
            seq(vec![
                Effect::Tap { what: Selector::This },
                seek_to(R::Land, n(1), onto_battlefield(true)),
            ]),
        ),
    ]);
    let hunger = Effect::AnyPlayerMayAccept {
        who: PlayerRef::EachOpponent,
        prompt: "Sacrifice a nontoken creature to tap Gitrog?".into(),
        accepted: Box::new(fed),
        otherwise: Box::new(Effect::Noop),
    };
    let bog = ActivatedAbility { tap_cost: true, ..sac_act(cost(&[b(), g()]), draw_n(1)) };
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![
            intervening_if(filtered(
                on(
                    EventKind::StepBegins(crate::game::types::TurnStep::BeginCombat),
                    EventScope::AnyPlayer,
                    when(untapped(), hunger),
                ),
                untapped(),
            )),
            landfall(perpetually(
                Selector::TriggerSource,
                Perpetual { activated: vec![bog], ..Default::default() },
            )),
        ],
        ..legend(creature(
            "Gitrog, Horror of Zhava",
            cost(&[generic(2), b(), g()]),
            vec![C::Frog, C::Horror],
            6,
            6,
        ))
    }
}

/// Gixian Recycler — {2} 3/1, unearth {1}{B}. Dies, or goes to your graveyard from hand or library: another one into your
/// graveyard.
pub fn gixian_recycler() -> CardDefinition {
    let again = || conjure("Gixian Recycler", ZoneDest::Graveyard);
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![
            on_dies(again()),
            on_self(EventKind::PutIntoGraveyardFromHand, again()),
            on_self(EventKind::CardMilled, again()),
        ],
        activated_abilities: vec![unearth(cost(&[generic(1), b()]))],
        ..creature("Gixian Recycler", cost(&[generic(2)]), vec![C::Phyrexian, C::Horror], 3, 1)
    }
}

/// Goblin Crash Pilot — {1}{R} 2/1. Crews a Vehicle: it gains haste and is sacrificed at the next end step, dealing damage
/// equal to its power to any target.
pub fn goblin_crash_pilot() -> CardDefinition {
    let scrap = || Effect::SacrificeSelected { what: Selector::Target(0) };
    let wreck = Effect::WithX {
        x: Value::PowerOf(arc(Selector::Target(0))),
        body: Box::new(Effect::If {
            cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::Creature },
            then: Box::new(seq(vec![
                scrap(),
                when(
                    Predicate::PlayerSacrificedThisResolution(PlayerRef::You),
                    Effect::ReflexiveTrigger { body: Box::new(dmg(target_any(), Value::XFromCost)) },
                ),
            ])),
            else_: Box::new(scrap()),
        }),
    };
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_self(
                EventKind::CrewsOrSaddles { main_phase_only: false },
                seq(vec![
                    grant_eot(Selector::TriggerSource, Keyword::Haste),
                    Effect::DelayUntilWithCapture {
                        kind: DelayedTriggerKind::NextEndStep,
                        capture: Selector::TriggerSource,
                        body: Box::new(wreck),
                    },
                ]),
            ),
            subject(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)),
        )],
        ..creature("Goblin Crash Pilot", cost(&[generic(1), r()]), vec![C::Goblin, C::Pilot], 2, 1)
    }
}

/// Goblin Morale Sergeant — {1}{R} 2/1 haste, enlist. Enlists a nontoken creature: you may shuffle a duplicate, perpetually
/// +1/+0 with haste, into the top five cards of your library.
pub fn goblin_morale_sergeant() -> CardDefinition {
    let enlisted = || Selector::LastMoved;
    let zeal = Perpetual { pump: Some((n(1), n(0))), keywords: vec![Keyword::Haste], ..Default::default() };
    let recruit = may(
        "Conjure a duplicate of the enlisted creature into your top five cards?",
        seq(vec![
            Effect::WithTargets {
                what: enlisted(),
                body: Box::new(seq(vec![
                    Effect::ClearLastMoved,
                    duplicate(Selector::Target(0), into_library(LibraryPosition::WithinTop(5))),
                ])),
            },
            perpetually(Selector::LastMoved, zeal),
        ]),
    );
    let real = Predicate::EntityMatches { what: enlisted(), filter: R::NotToken };
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![on_attack(Effect::EnlistThen { then: Box::new(when(real, recruit)) })],
        ..creature("Goblin Morale Sergeant", cost(&[generic(1), r()]), vec![C::Goblin, C::Soldier], 2, 1)
    }
}

/// Graven Archfiend — {3}{B}{B} 4/5 flier. You may sacrifice a non-Demon creature as you cast it: a Demonic Pact enters
/// with it.
pub fn graven_archfiend() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying],
        kicker_action_cost: Some(AdditionalCastCost::SacrificePermanent {
            filter: R::Creature.and(kind(C::Demon).negate()),
            count: 1,
        }),
        triggered_abilities: vec![etb_if(
            Predicate::SpellWasKicked,
            conjure("Demonic Pact", onto_battlefield(false)),
        )],
        ..creature("Graven Archfiend", cost(&[generic(3), b(), b()]), vec![C::Gargoyle, C::Demon], 4, 5)
    }
}

/// Gutmorn, Pactbound Servant — {2}{B} 1/3 flying, deathtouch. Enters: each player discards a nonland card. A discard on your
/// turn: that player picks another, who gets a prismatic duplicate.
pub fn gutmorn_pactbound_servant() -> CardDefinition {
    let nonland = || Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Hand, filter: R::Nonland };
    let purge = Effect::EachPlayerDoes {
        who: PlayerRef::EachPlayer,
        body: Box::new(crate::effect::shortcut::choose_one_then(
            nonland(),
            PlayerRef::You,
            Effect::DiscardThese { what: crate::effect::shortcut::chosen_one(), exile: false },
        )),
    };
    let gift = seq(vec![
        Effect::Conjure(Box::new(Conjure {
            who: PlayerRef::ChosenPlayerOfSource,
            what: Conjured::DuplicateOf(Selector::TriggerSource),
            count: n(1),
            to: to_your_hand(),
        })),
        prismatic(Selector::LastMoved),
    ]);
    let pass_on = Effect::AsPlayer {
        who: PlayerRef::Triggerer,
        body: Box::new(Effect::ChooseOpponentThen { then: Box::new(gift) }),
    };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Deathtouch],
        triggered_abilities: vec![
            etb(purge),
            filtered(
                on(EventKind::CardDiscarded, EventScope::AnyPlayer, pass_on),
                super::cmdr_kit::your_turn(),
            ),
        ],
        ..legend(creature("Gutmorn, Pactbound Servant", cost(&[generic(2), b()]), vec![C::Demon], 1, 3))
    }
}

/// Gyox, Brutal Carnivora — {1}{B}{G} 2/4. Your end step: an oil counter on a creature. A nontoken creature of yours with X
/// oil counters dies: X duplicates, perpetually +X/+X, into your library.
pub fn gyox_brutal_carnivora() -> CardDefinition {
    let oil = || Value::CountersOn { what: arc(Selector::TriggerSource), kind: CounterType::Oil };
    let spill = Effect::WithX {
        x: oil(),
        body: Box::new(seq(vec![
            Effect::ClearLastMoved,
            conjures(Conjured::DuplicateOf(Selector::TriggerSource), Value::XFromCost, ZoneDest::Exile),
            perpetual_pump_by(Selector::LastMoved, Value::XFromCost, Value::XFromCost),
            Effect::Move { what: Selector::LastMoved, to: into_library(LibraryPosition::Shuffled) },
        ])),
    };
    CardDefinition {
        triggered_abilities: vec![
            end_step(up_to(1, R::Creature, put(Selector::Target(0), CounterType::Oil, 1))),
            filtered(
                on(EventKind::CreatureDied, EventScope::YourControl, spill),
                Predicate::All(vec![
                    subject(R::NotToken),
                    Predicate::TriggerSourceHadCounter(CounterType::Oil),
                ]),
            ),
        ],
        ..legend(creature(
            "Gyox, Brutal Carnivora",
            cost(&[generic(1), b(), g()]),
            vec![C::Phyrexian, C::Warlock],
            2,
            4,
        ))
    }
}

/// Highway Reaver — {2}{B}{R} 4/4 flier, start your engines. Enters or attacks: a creature card in your graveyard perpetually
/// gains unearth for its mana cost. Max speed: your first unearth each turn is free.
pub fn highway_reaver() -> CardDefinition {
    let wake = || {
        perpetually(
            tgt(R::Creature.and(R::InYourGraveyard).and(R::HasUnearth.negate())),
            Perpetual { unearth_for_own_cost: true, ..Default::default() },
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::StartYourEngines],
        triggered_abilities: vec![etb(wake()), on_attack(wake())],
        static_abilities: vec![stat(
            "Max speed — You may pay {0} rather than pay the unearth cost of the first unearth ability you activate each \
             turn.",
            StaticEffect::WhileCondition {
                condition: Predicate::SpeedAtLeast { who: PlayerRef::You, speed: 4 },
                inner: Box::new(StaticEffect::FirstUnearthEachTurnFree),
            },
        )],
        ..creature("Highway Reaver", cost(&[generic(2), b(), r()]), vec![C::Scorpion, C::Dragon], 4, 4)
    }
}

/// Head of the Class — {W}{B} 2/2. Your first creature-targeting spell on each of your turns costs {W}{B} less. Repartee: it
/// perpetually gets +1/+1.
pub fn head_of_the_class() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "The first spell you cast during each of your turns that targets a creature costs {W}{B} less to cast.",
            StaticEffect::WhileYourTurn {
                inner: Box::new(StaticEffect::FirstCreatureTargetingSpellColoredLess { less: cost(&[w(), b()]) }),
            },
        )],
        triggered_abilities: vec![repartee(perpetual_pump(Selector::This, 1, 1))],
        ..creature("Head of the Class", cost(&[w(), b()]), vec![C::Kithkin, C::Cleric], 2, 2)
    }
}
