//! The Pride secret lair (Scryfall `punk`), and playtest and un-set cards that needed one small rule each. Tests in
//! `tests/recent_b/playtest_h.rs`.

use super::alchemy_kit::{intensify, legend};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, ExileReturnZone, Keyword, LandType,
    LoyaltyAbility, MayPlayDuration, PlaneswalkerSubtype as W, Predicate, SelectionRequirement as R, Subtypes, Supertype,
    TokenDefinition,
};
use crate::effect::shortcut::etb;
use crate::effect::{
    Duration, Effect, EventKind, EventScope, LookPick, ManaPayload, PlayerRef, RulebreakerCards, Selector,
    StaticEffect, Value, VoteOption, VoteTally,
};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};
use crabomination_base::tokens::{food_token, treasure_token};

fn loyal(loyalty_cost: i32, effect: Effect) -> LoyaltyAbility {
    LoyaltyAbility { loyalty_cost, effect, ..Default::default() }
}

fn walker(name: &'static str, mana: ManaCost, kind: W, loyalty: u32, loyalty_abilities: Vec<LoyaltyAbility>) -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes { planeswalker_subtypes: vec![kind], ..Default::default() },
        base_loyalty: loyalty,
        loyalty_abilities,
        ..card(name, mana, CardType::Planeswalker, Effect::Noop)
    }
}

/// "If [this] is your commander, a [name] card can also be your commander."
fn alongside(name: &str, kind: Option<W>) -> Keyword {
    let mut card = R::NameContains(format!("{name}, "));
    if let Some(kind) = kind {
        card = card.or(R::HasPlaneswalkerType(kind));
    }
    Keyword::AlsoCommander(arc(card))
}

/// "[This] can be your commander. If it is, a [name] card can also be your commander."
fn pride(name: &str, kind: W, d: CardDefinition) -> CardDefinition {
    CardDefinition { can_be_commander: true, keywords: vec![alongside(name, Some(kind))], ..d }
}

/// "When this token leaves the battlefield, put two loyalty counters on a [kind] planeswalker you control."
fn note(c: Color, kind: W) -> TokenDefinition {
    let love = crate::effect::shortcut::choose_one_then(
        each(yours(R::HasPlaneswalkerType(kind))),
        PlayerRef::You,
        put(crate::effect::shortcut::chosen_one(), CounterType::Loyalty, 2),
    );
    TokenDefinition {
        name: "Note".into(),
        card_types: vec![CardType::Artifact],
        colors: vec![c],
        triggered_abilities: vec![on_self(EventKind::PermanentLeavesBattlefield, love)],
        ..Default::default()
    }
}

/// "Sacrifice a Note. If you do, [then]."
fn burn_note(then: Effect) -> Effect {
    seq(vec![
        Effect::Sacrifice { who: Selector::You, count: n(1), filter: named("Note") },
        when(Predicate::PlayerSacrificedThisResolution(PlayerRef::You), then),
    ])
}

/// Nissa, Pride of Zendikar — {1}{G}{G}, loyalty 3. +1: a mana of any color. -1: a 2/2 Elemental. -X: X +1/+1 counters on each
/// Elemental of yours, X loyalty on each Chandra. A Chandra may share her command zone.
pub fn nissa_pride_of_zendikar() -> CardDefinition {
    let share = seq(vec![
        Effect::AddCounter {
            what: each(yours(R::Creature.and(kind(C::Elemental)))),
            kind: CounterType::PlusOnePlusOne,
            amount: Value::XFromCost,
        },
        Effect::AddCounter {
            what: each(yours(R::HasPlaneswalkerType(W::Chandra))),
            kind: CounterType::Loyalty,
            amount: Value::XFromCost,
        },
    ]);
    pride(
        "Chandra",
        W::Chandra,
        walker(
            "Nissa, Pride of Zendikar",
            cost(&[generic(1), g(), g()]),
            W::Nissa,
            3,
            vec![
                loyal(1, add(ManaPayload::AnyOneColor(n(1)))),
                loyal(-1, mint(n(1), token("Elemental", 2, 2, vec![Color::Green], vec![C::Elemental]))),
                LoyaltyAbility { x_cost: true, ..loyal(0, share) },
            ],
        ),
    )
}

/// Chandra, Pride of Avishkar — {3}{R}{R}, loyalty 4. +1: a 3/1 Elemental, and yours have haste this turn. -2: 3 damage to a
/// creature or planeswalker. -7: an emblem, a free spell each turn of yours. A Nissa may share her command zone.
pub fn chandra_pride_of_avishkar() -> CardDefinition {
    let spark = seq(vec![
        mint(n(1), token("Elemental", 3, 1, vec![Color::Red], vec![C::Elemental])),
        grant_eot(each(yours(R::Creature.and(kind(C::Elemental)))), Keyword::Haste),
    ]);
    let emblem = Effect::CreateEmblem {
        who: PlayerRef::You,
        name: "Chandra, Pride of Avishkar".into(),
        triggered: vec![],
        statics: vec![stat(
            "Once during each of your turns, you may cast a spell without paying its mana cost.",
            StaticEffect::ZeroAlternativeCostOncePerYourTurn { filter: R::Any },
        )],
    };
    pride(
        "Nissa",
        W::Nissa,
        walker(
            "Chandra, Pride of Avishkar",
            cost(&[generic(3), r(), r()]),
            W::Chandra,
            4,
            vec![loyal(1, spark), loyal(-2, dmg(tgt(R::Creature.or(R::Planeswalker)), n(3))), loyal(-7, emblem)],
        ),
    )
}

/// Huatli, Inventor's Inspiration — {2}{R}{G}, loyalty 3. +1: a Note for Saheeli. -1: sacrifice a Note for a basic land, tapped. -7:
/// a copy of every token of yours. A Saheeli may share her command zone.
pub fn huatli_inventors_inspiration() -> CardDefinition {
    let double = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: n(1),
        source: Selector::TriggerSource,
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: None,
        override_colors: None,
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    pride(
        "Saheeli",
        W::Saheeli,
        walker(
            "Huatli, Inventor's Inspiration",
            cost(&[generic(2), r(), g()]),
            W::Huatli,
            3,
            vec![
                loyal(1, mint(n(1), note(Color::Green, W::Saheeli))),
                loyal(-1, burn_note(tutor(R::IsBasicLand, onto_yours(true)))),
                loyal(-7, Effect::ForEach { selector: each(yours(R::IsToken)), body: Box::new(double) }),
            ],
        ),
    )
}

/// Saheeli, Poet's Muse — {1}{U}{R}, loyalty 3. +1: a Note for Huatli. -1: sacrifice a Note for two cards. -8: five 3/3 Dinosaur
/// artifacts. A Huatli may share her command zone.
pub fn saheeli_poets_muse() -> CardDefinition {
    let mut dinosaur = token("Dinosaur", 3, 3, vec![], vec![C::Dinosaur]);
    dinosaur.card_types.insert(0, CardType::Artifact);
    pride(
        "Huatli",
        W::Huatli,
        walker(
            "Saheeli, Poet's Muse",
            cost(&[generic(1), u(), r()]),
            W::Saheeli,
            3,
            vec![loyal(1, mint(n(1), note(Color::Blue, W::Huatli))), loyal(-1, burn_note(draw(2))), loyal(-8, mint(n(5), dinosaur))],
        ),
    )
}

/// Tomik, Devoted to Chaos — {2}{W} 3/1 flying, lifelink. Rals' loyalty abilities you activate cost an additional +1. A Ral may share
/// his command zone.
pub fn tomik_devoted_to_chaos() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Lifelink, alongside("Ral", Some(W::Ral))],
        static_abilities: vec![stat(
            "Ral planeswalkers' loyalty abilities you activate cost an additional +1 to activate.",
            StaticEffect::MatchingLoyaltyAbilitiesCostExtra { filter: R::HasPlaneswalkerType(W::Ral), amount: 1 },
        )],
        ..legend(creature("Tomik, Devoted to Chaos", cost(&[generic(2), w()]), vec![C::Human, C::Advisor], 3, 1))
    }
}

/// Rocco, Snack Supplier — {3}{R}{G}{W} 5/5. Two Food. A Food sacrificed: each opponent gains 3 life. {4}, {T}: a creature card onto
/// the battlefield, its mana value at most the times players gained life this turn; as a sorcery.
pub fn rocco_snack_supplier() -> CardDefinition {
    let catch = tutor(R::Creature.and(R::ManaValueAtMostXFromCost), onto_yours(false));
    CardDefinition {
        triggered_abilities: vec![
            etb(mint(n(2), food_token())),
            filtered(
                on(
                    EventKind::PermanentSacrificed,
                    EventScope::YourControl,
                    Effect::GainLife { who: opponents(), amount: n(3) },
                ),
                subject(R::HasArtifactSubtype(ArtifactSubtype::Food)),
            ),
        ],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..tap_act(cost(&[generic(4)]), Effect::WithX { x: Value::LifeGainEventsThisTurn, body: Box::new(catch) })
        }],
        ..legend(creature("Rocco, Snack Supplier", cost(&[generic(3), r(), g(), w()]), vec![C::Elf, C::Druid], 5, 5))
    }
}

/// Niko, Spark of Victory — {1}{W}{U} 2/4. Enters: a Shard for each other creature of yours. {4}, {T}: exile another target creature
/// until target Shard leaves; {3} less on a creature of yours.
pub fn niko_spark_of_victory() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(how_many(yours(R::Creature.and(R::OtherThanSource))), super::recent329::shard_token()))],
        activated_abilities: vec![ActivatedAbility {
            cost_reduction_if_targets: Some((yours(R::Creature), 3)),
            ..tap_act(
                cost(&[generic(4)]),
                Effect::ExileUntilAnchorLeaves {
                    what: tgt(R::Creature.and(R::OtherThanSource)),
                    anchor: Selector::TargetFiltered { slot: 1, filter: named("Shard") },
                    return_to: ExileReturnZone::Battlefield,
                },
            )
        }],
        ..legend(creature("Niko, Spark of Victory", cost(&[generic(1), w(), u()]), vec![C::Human, C::Wizard], 2, 4))
    }
}

/// Yuma, Plant Parent — {3}{G}{G} 3/4. Enters: Kirri, a legendary 4/2 Plant Warrior. Counters put on Yuma are put on Kirri too.
/// Landfall: a +1/+1 counter on target creature.
pub fn yuma_plant_parent() -> CardDefinition {
    let mut kirri = token("Kirri", 4, 2, vec![Color::Green], vec![C::Plant, C::Warrior]);
    kirri.supertypes = vec![Supertype::Legendary];
    CardDefinition {
        triggered_abilities: vec![
            etb(mint(n(1), kirri)),
            on_self(
                EventKind::AnyCounterAdded,
                Effect::AddCounterOfTriggerKind { what: each(named("Kirri")), amount: Value::TriggerEventAmount, event_placer: false },
            ),
            crate::effect::shortcut::landfall(grow(tgt(R::Creature), 1)),
        ],
        ..legend(creature("Yuma, Plant Parent", cost(&[generic(3), g(), g()]), vec![C::Human, C::Ranger], 3, 4))
    }
}

/// Mr. Monopoly, On the Go — {3}{R}, loyalty 5. 0: a d6 of loyalty. -2: a target opponent's top two, playable this turn with any
/// mana. -4: destroy target artifact. -40: 200 Treasures.
pub fn mr_monopoly_on_the_go() -> CardDefinition {
    let roll = Effect::RollDie {
        sides: 6,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![(1, 6, Effect::AddCounter { what: Selector::This, kind: CounterType::Loyalty, amount: Value::LastDieRoll })],
        on_doubles: None,
    };
    let heist = target_player(
        R::OpponentPlayer,
        Effect::ExileTopAndGrantMayPlay {
            who: PlayerRef::Target(0),
            count: n(2),
            duration: MayPlayDuration::EndOfThisTurn,
            pay_any_color: true,
            max_mana_value: None,
            pay_own_cost: true,
            uncast_penalty: None,
        },
    );
    CardDefinition {
        subtypes: Subtypes::default(),
        ..walker(
            "Mr. Monopoly, On the Go",
            cost(&[generic(3), r()]),
            W::Ral,
            5,
            vec![loyal(0, roll), loyal(-2, heist), loyal(-4, destroy(tgt(R::Artifact))), loyal(-40, mint(n(200), treasure_token()))],
        )
    }
}

/// Spaghetti Junction — Land. {C}. {4}, {T}: a 3/2 Vehicle, crew 1. Your Vehicles' attacks put traffic counters on it; at eight,
/// sacrifice it for Atlantakul, a 20/20 with annihilator 2.
pub fn spaghetti_junction() -> CardDefinition {
    let car = TokenDefinition {
        name: "Vehicle".into(),
        power: 3,
        toughness: 2,
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Crew(1)],
        ..Default::default()
    };
    let mut atlantakul = token("Atlantakul", 20, 20, vec![], vec![C::Eldrazi]);
    atlantakul.supertypes = vec![Supertype::Legendary];
    atlantakul.keywords = vec![Keyword::Annihilator(2)];
    let gridlock = seq(vec![Effect::SacrificeSource, when(Predicate::PlayerSacrificedThisResolution(PlayerRef::You), mint(n(1), atlantakul))]);
    let full = Predicate::ValueAtLeast(counters_on(Selector::This, CounterType::Charge), n(8));
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), add(ManaPayload::Colorless(n(1)))), tap_act(cost(&[generic(4)]), mint(n(1), car))],
        triggered_abilities: vec![
            filtered(
                on(EventKind::Attacks, EventScope::YourControl, put(Selector::This, CounterType::Charge, 1)),
                subject(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)),
            ),
            filtered(on_self(EventKind::CounterAdded(CounterType::Charge), gridlock), full),
        ],
        ..card("Spaghetti Junction", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Yet Another Night in Vegas — {2}{B}{B}. Your upkeeps, each once: surveil 3; +1/+0 and menace; everybody's creature gone while it
/// stays; every mode again for 5 life; and the end of it.
pub fn yet_another_night_in_vegas() -> CardDefinition {
    let trouble = seq(vec![pump(tgt(R::Creature), 1, 0), grant_eot(Selector::Target(0), Keyword::Menace)]);
    let night = Effect::ChooseUnchosenMode {
        modes: vec![
            Effect::Surveil { who: PlayerRef::You, amount: n(3) },
            trouble,
            Effect::EachPlayerExilesChosenUntilSourceLeaves { count: n(1), filter: R::Creature },
            seq(vec![Effect::ForgetChosenModes, lose(Selector::You, 5)]),
            Effect::SacrificeSource,
        ],
    };
    CardDefinition {
        triggered_abilities: vec![upkeep(night)],
        ..card("Yet Another Night in Vegas", cost(&[generic(2), b(), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// The Brewing Chef — {2}{G}{W}{U} 3/3. Enters: a card that creates a token from your top six. Your creature tokens get +1/+1 for
/// each differently named token of yours.
pub fn the_brewing_chef() -> CardDefinition {
    let shop = Effect::LookPickToHand(Box::new(LookPick {
        count: n(6),
        pick_filter: Some(R::CreatesToken(None)),
        optional: true,
        rest_bottom_random: true,
        ..Default::default()
    }));
    let menu = || Value::DistinctNamesControlledMatching(R::IsToken);
    CardDefinition {
        triggered_abilities: vec![etb(shop)],
        static_abilities: vec![stat(
            "Creature tokens you control get +1/+1 for each differently named token you control.",
            StaticEffect::PumpPTByValue { applies_to: each(yours(R::Creature.and(R::IsToken))), power: menu(), toughness: menu() },
        )],
        ..legend(creature("The Brewing Chef", cost(&[generic(2), g(), w(), u()]), vec![C::Human, C::Chef], 3, 3))
    }
}

/// The Waffle Restaurant — Legendary Land, a commander whose deck holds basics and every card that can make a Food. {C}. {3}, {T}: a
/// target opponent takes any number of Food off you; a card and a Treasure for each.
pub fn the_waffle_restaurant() -> CardDefinition {
    let taken = || Selector::SeparatedPile { chosen: true };
    let serve = target_player(
        R::OpponentPlayer,
        Effect::ChooseSomeAmong {
            what: each(yours(R::HasArtifactSubtype(ArtifactSubtype::Food))),
            chooser: PlayerRef::You,
            count: n(99),
            up_to: true,
            chosen: Box::new(seq(vec![
                Effect::GainControl { what: taken(), to: Some(PlayerRef::Target(0)), duration: Duration::Permanent },
                draw_by(Value::CountOf(arc(taken()))),
                mint(Value::CountOf(arc(taken())), treasure_token()),
            ])),
            other: Box::new(Effect::Noop),
        },
    );
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        can_be_commander: true,
        static_abilities: vec![stat(
            "Your deck can contain any basic land cards and cards of any color identity that can create Food tokens.",
            StaticEffect::RulebreakerAnyColorIdentity { cards: RulebreakerCards::CreatingToken("Food".into()) },
        )],
        activated_abilities: vec![tap_act(cost(&[]), add(ManaPayload::Colorless(n(1)))), tap_act(cost(&[generic(3)]), serve)],
        ..card("The Waffle Restaurant", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Lazotep Archway — Land, tapped: {W} or {B}. Eternalize {3}{W}{B}, as a 4/4 black Zombie that is no land.
pub fn lazotep_archway() -> CardDefinition {
    let mut rise = crate::effect::shortcut::eternalize(cost(&[generic(3), w(), b()]));
    rise.effect = seq(vec![
        std::mem::take(&mut rise.effect),
        Effect::AmendCopiableValues {
            what: Selector::LastCreatedToken,
            name: None,
            set_creature_types: None,
            add_creature_types: vec![C::Zombie],
            legendary: false,
            add_colors: vec![],
            set_card_types: Some(vec![CardType::Creature]),
        },
    ]);
    CardDefinition {
        static_abilities: vec![stat("This land enters tapped.", StaticEffect::EntersTapped { applies_to: Selector::This })],
        activated_abilities: vec![tap_act(cost(&[]), mana_of(vec![Color::White])), tap_act(cost(&[]), mana_of(vec![Color::Black])), rise],
        ..card("Lazotep Archway", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Hammer Jammer — {3}{R} 0/0. Enters with a d6 of +1/+1 counters; whenever you roll a die, that many instead.
pub fn hammer_jammer() -> CardDefinition {
    let reset = seq(vec![
        Effect::RemoveCounter {
            what: Selector::This,
            kind: CounterType::PlusOnePlusOne,
            amount: counters_on(Selector::This, CounterType::PlusOnePlusOne),
        },
        Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::TriggerEventAmount },
    ]);
    CardDefinition {
        as_enters_effect: Some(d6_counters()),
        triggered_abilities: vec![on(EventKind::RolledDice, EventScope::YourControl, reset)],
        ..creature("Hammer Jammer", cost(&[generic(3), r()]), vec![C::Goblin, C::Warrior], 0, 0)
    }
}

/// Roll a d6: that many +1/+1 counters on this.
fn d6_counters() -> Effect {
    roll_d6(Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::LastDieRoll })
}

fn roll_d6(then: Effect) -> Effect {
    Effect::RollDie {
        sides: 6,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![(1, 6, then)],
        on_doubles: None,
    }
}

/// Jumbo Imp — {2}{B} 0/0 flier. Enters with a d6 of +1/+1 counters; a d6 more each upkeep of yours, a d6 fewer each end step.
pub fn jumbo_imp() -> CardDefinition {
    let wane = roll_d6(Effect::RemoveCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::LastDieRoll });
    CardDefinition {
        keywords: vec![Keyword::Flying],
        as_enters_effect: Some(d6_counters()),
        triggered_abilities: vec![upkeep(d6_counters()), end_step(wane)],
        ..creature("Jumbo Imp", cost(&[generic(2), b()]), vec![C::Imp], 0, 0)
    }
}

/// Chicken à la King — {1}{U}{U} 2/2. Any 6 on a d6: a +1/+1 counter on each Bird. Tap an untapped Bird of yours: roll a d6.
pub fn chicken_a_la_king() -> CardDefinition {
    let crow = Effect::Repeat { count: Value::LastRollFaceCount(6), body: Box::new(grow(each(kind(C::Bird)), 1)) };
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(EventKind::RolledDice, EventScope::AnyPlayer, crow),
            Predicate::ValueAtLeast(Value::LastRollFaceCount(6), n(1)),
        )],
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(yours(kind(C::Bird))),
            tap_other_may_be_source: true,
            ..act(cost(&[]), roll_d6(Effect::Noop))
        }],
        ..creature("Chicken à la King", cost(&[generic(1), u(), u()]), vec![C::Bird, C::Noble], 2, 2)
    }
}

/// Omniclown Colossus // Pie-roclasm — {8}{R}{R} 7/7 trample, affinity for Clowns // {3}{R}{R} Sorcery — Adventure: pi damage to
/// each non-Clown creature, which is 3 to a toughness.
pub fn omniclown_colossus() -> CardDefinition {
    also(
        CardType::Artifact,
        CardDefinition {
            keywords: vec![Keyword::Trample],
            static_abilities: vec![stat(
                "Affinity for Clowns",
                StaticEffect::SelfCostReducedPerPermanentMatching { filter: yours(kind(C::Clown)), per: 1 },
            )],
            adventure: Some(Box::new(crate::card::Adventure {
                name: "Pie-roclasm",
                cost: cost(&[generic(3), r(), r()]),
                card_types: vec![CardType::Sorcery],
                effect: dmg(each(R::Creature.and(kind(C::Clown).negate())), n(3)),
            })),
            ..creature("Omniclown Colossus", cost(&[generic(8), r(), r()]), vec![C::Clown, C::Robot], 7, 7)
        },
    )
}

/// Mana Conference — Land. Enters: each player names a basic land type, and it gains every one named.
pub fn mana_conference() -> CardDefinition {
    let types = [
        ("Plains", LandType::Plains),
        ("Island", LandType::Island),
        ("Swamp", LandType::Swamp),
        ("Mountain", LandType::Mountain),
        ("Forest", LandType::Forest),
    ];
    let vote = Effect::Vote {
        options: types
            .into_iter()
            .map(|(name, t)| {
                VoteOption::new(name, Effect::GainLandType { what: Selector::This, land_type: t, duration: Duration::Permanent })
            })
            .collect(),
        tally: VoteTally::EachOnceForX,
    };
    CardDefinition { triggered_abilities: vec![etb(vote)], ..card("Mana Conference", cost(&[]), CardType::Land, Effect::Noop) }
}

/// Triple Threat — {2}{R}. Commander damage dealt to an opponent counts three times.
pub fn triple_threat() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "If an opponent would be dealt commander damage, they receive triple that amount of commander damage instead.",
            StaticEffect::CommanderDamageToOpponentsTripled,
        )],
        ..card("Triple Threat", cost(&[generic(2), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Friarball — {3}{W} Sorcery. A 2/2 Monk. Coststorm: a copy for each different mana value among the turn's other spells and lands of
/// yours.
pub fn friarball() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::on_cast(Effect::CopySpell {
            what: Selector::This,
            count: Value::DistinctManaValuesPlayedThisTurn,
        })],
        ..sorcery("Friarball", cost(&[generic(3), w()]), mint(n(1), token("Monk", 2, 2, vec![Color::White], vec![C::Monk])))
    }
}

/// Mijo, the Bull — {2}{R} 2/3. Enters: Rock, an Equipment (equip {1}): "{1}, {T}, sacrifice Rock: 2 damage to any target". Your
/// sources' damage of exactly 2 is 3.
pub fn mijo_the_bull() -> CardDefinition {
    let throw = ActivatedAbility { sac_attachment_cost: true, ..tap_act(cost(&[generic(1)]), dmg(tgt(R::any_target()), n(2))) };
    let rock = TokenDefinition {
        name: "Rock".into(),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        equipped_bonus: Some(crate::card::EquipBonus { activated_abilities: vec![throw], ..Default::default() }),
        ..Default::default()
    };
    CardDefinition {
        triggered_abilities: vec![etb(mint(n(1), rock))],
        static_abilities: vec![stat(
            "If a source you control would deal exactly 2 damage to a permanent or player, it deals 3 damage instead.",
            StaticEffect::YourDamageOfExactlyBecomes { exactly: 2, instead: 3 },
        )],
        ..legend(creature("Mijo, the Bull", cost(&[generic(2), r()]), vec![C::Ox, C::Athlete], 2, 3))
    }
}

/// The Keeper of Dark Pacts — {4}{B} 4/4. Your upkeep: lose 1 life, draw 1 card, and double both for the rest of the game.
pub fn the_keeper_of_dark_pacts() -> CardDefinition {
    CardDefinition {
        intensity: 1,
        triggered_abilities: vec![upkeep(seq(vec![
            Effect::LoseLife { who: Selector::You, amount: Value::SourceIntensity },
            draw_by(Value::SourceIntensity),
            intensify(Selector::This, Value::SourceIntensity),
        ]))],
        ..legend(creature("The Keeper of Dark Pacts", cost(&[generic(4), b()]), vec![C::Human, C::Wizard], 4, 4))
    }
}

/// The Inspector Inspector — {2}{W} 1/2. Your other creatures enter as copies of Thraben Inspector. {2}, sacrifice: a card.
pub fn the_inspector_inspector() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Other creatures you control enter the battlefield as a copy of Thraben Inspector.",
            StaticEffect::CreaturesEnterAsCopyOfNamed { filter: R::Creature.and(R::OtherThanSource), name: "Thraben Inspector".into() },
        )],
        activated_abilities: vec![ActivatedAbility { sac_cost: true, ..act(cost(&[generic(2)]), draw(1)) }],
        ..legend(creature("The Inspector Inspector", cost(&[generic(2), w()]), vec![C::Human, C::Detective], 1, 2))
    }
}
