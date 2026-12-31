//! Doctor Who Commander (WHO) — the planes and phenomena `ohop` doesn't have.
//! Tests in `recent_b/planes`.

use std::sync::Arc;

use super::ohop::{arrival, chaos, grow, make, phenomenon, plane, token, upkeep, your_creatures};
use super::planes_moc::{become_vehicles, raise, when_yours_connect};
use super::planes_opca::{
    arrival_and_upkeep, at_your, counters_here, for_everyone, may, mark, onto_battlefield, st, subject_controller,
    when, when_a, when_you_roll,
};
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope, EventSpec, Keyword,
    LandType, MayPlayDuration, Predicate, SelectionRequirement as R, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{boast, investigate, may_provoke, target_any, target_filtered};
use crate::effect::{
    Duration, Effect, KeywordAct, PlanarAct, PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, cost, generic};
use crabomination_base::tokens::{food_token, treasure_token};

fn dalek() -> TokenDefinition {
    TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Dalek", 3, 3, vec![Color::Black], vec![CreatureType::Dalek], vec![Keyword::Menace])
    }
}

fn alien() -> TokenDefinition {
    token("Alien", 2, 2, vec![Color::White], vec![CreatureType::Alien], vec![])
}

fn yours() -> R {
    R::Creature.and(R::ControlledByYou)
}

fn theirs() -> R {
    R::Creature.and(R::ControlledByOpponent)
}

fn opponents_lose(to: Selector, amount: Value) -> Effect {
    Effect::LoseLife { who: to, amount }
}

/// "Then planeswalk."
fn then_planeswalk(first: Effect) -> Effect {
    Effect::Seq(vec![first, Effect::Planeswalk { who: PlayerRef::You }])
}

/// "For each opponent, … up to one target `filter`."
fn one_each(filter: R, effect: Effect) -> Effect {
    Effect::ForEachOpponentTarget {
        body: Box::new(Effect::ApplyToTargets { max_targets: 8, min_targets: 0, filter, effect: Box::new(effect) }),
    }
}

/// Amy's Home — a card a turn may wait; chaos time travels.
pub fn amys_home() -> CardDefinition {
    let wait = may(
        "Exile a nonland card from your hand with time counters equal to its mana value?",
        Effect::Seq(vec![
            Effect::ExileChosenFromHand {
                from: Selector::You,
                count: Value::ONE,
                filter: R::Nonland,
                face_down: false,
                link_to_source: false,
            },
            Effect::GrantSuspendManaValueCounters { what: Selector::ExiledThisResolution { filter: R::Any } },
        ]),
    );
    let [here, each_turn] = arrival_and_upkeep(wait);
    plane("Amy's Home", vec![], vec![here, each_turn, chaos(Effect::TimeTravel { who: PlayerRef::You })])
}

/// Aplan Mortarium — the radiation climbs; chaos wakes two Angels.
pub fn aplan_mortarium() -> CardDefinition {
    let angel = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![when_a(
            EventKind::SpellCast,
            EventScope::OpponentControl,
            R::Creature,
            Effect::LoseCardTypeUntilEot { what: Selector::This, card_type: CardType::Creature },
        )],
        ..token(
            "Alien Angel",
            2,
            2,
            vec![Color::Black],
            vec![CreatureType::Alien, CreatureType::Angel],
            vec![Keyword::FirstStrike, Keyword::Vigilance],
        )
    };
    plane(
        "Aplan Mortarium",
        vec![],
        vec![
            upkeep(Effect::Seq(vec![
                mark(CounterType::Exposure),
                Effect::LoseLife { who: Selector::You, amount: counters_here(CounterType::Exposure) },
            ])),
            chaos(make(Value::Const(2), angel)),
        ],
    )
}

/// Bad Wolf Bay — a creature is away for the turn; chaos leaves the exiled behind.
pub fn bad_wolf_bay() -> CardDefinition {
    plane(
        "Bad Wolf Bay",
        vec![],
        vec![
            at_your(
                TurnStep::BeginCombat,
                Effect::OptionalTargets {
                    min: 0,
                    body: Box::new(Effect::ExileReturnToOwnerNextEndStep {
                        what: target_filtered(R::Creature),
                        tapped: false,
                    }),
                },
            ),
            chaos(then_planeswalk(Effect::Planar(PlanarAct::NothingEntersFromExileThisTurn))),
        ],
    )
}

/// Besieged Viking Village — everybody boasts.
pub fn besieged_viking_village() -> CardDefinition {
    let grow = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE };
    plane(
        "Besieged Viking Village",
        vec![st(
            "All creatures have \"Boast — {1}: Put a +1/+1 counter on this creature.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: Selector::EachPermanent(R::Creature),
                ability: boast(cost(&[generic(1)]), grow),
                condition: None,
            },
        )],
        vec![chaos(Effect::AddCounter {
            what: target_filtered(yours().and(R::AttackedThisTurn)),
            kind: CounterType::Indestructible,
            amount: Value::ONE,
        })],
    )
}

/// Bowie Base One — the player to your left has to fight; chaos finds a way across the water.
pub fn bowie_base_one() -> CardDefinition {
    plane(
        "Bowie Base One",
        vec![],
        vec![
            at_your(
                TurnStep::End,
                Effect::Goad { what: target_filtered(R::Creature.and(R::ControlledByOpponentToYourLeft)) },
            ),
            chaos(Effect::GrantKeyword {
                what: target_filtered(R::Creature),
                keyword: Keyword::Landwalk(LandType::Island),
                duration: Duration::EndOfTurn,
            }),
        ],
    )
}

/// Caught in a Parallel Universe — everyone copies something of their neighbor's.
pub fn caught_in_a_parallel_universe() -> CardDefinition {
    let copy = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: Value::ONE,
        source: Selector::SeparatedPile { chosen: true },
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: None,
        override_colors: None,
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        extra_keywords: vec![Keyword::Menace],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    phenomenon(
        "Caught in a Parallel Universe",
        Effect::EachPlayerDoes {
            who: PlayerRef::EachPlayer,
            body: Box::new(Effect::ChooseOneAmong {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByOpponentToYourLeft)),
                chooser: PlayerRef::You,
                chosen: Box::new(copy),
                other: Box::new(Effect::Noop),
            }),
        },
    )
}

/// City of the Daleks — artifacts drain as you attack; chaos sends a Dalek after everyone.
pub fn city_of_the_daleks() -> CardDefinition {
    let artifacts = Value::count(Selector::EachPermanent(R::Artifact.and(R::ControlledByYou)));
    plane(
        "City of the Daleks",
        vec![],
        vec![
            when(
                EventKind::YouAttack,
                EventScope::YourControl,
                opponents_lose(target_filtered(R::OpponentPlayer), artifacts),
            ),
            chaos(Effect::ForEachOpponent {
                body: Box::new(Effect::Seq(vec![
                    make(Value::ONE, dalek()),
                    Effect::MustAttackPlayerFor {
                        attacker: Selector::LastCreatedToken,
                        defender: Selector::Player(PlayerRef::Triggerer),
                        duration: Duration::EndOfTurn,
                    },
                    Effect::GrantKeyword {
                        what: Selector::LastCreatedToken,
                        keyword: Keyword::Haste,
                        duration: Duration::Permanent,
                    },
                    Effect::SacrificeAtNextEndStep { what: Selector::LastCreatedToken },
                ])),
            }),
        ],
    )
}

/// Coal Hill School — a card for every historic spell, whoever casts it.
pub fn coal_hill_school() -> CardDefinition {
    plane(
        "Coal Hill School",
        vec![],
        vec![
            when_a(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                R::historic(),
                Effect::Draw { who: Selector::Player(subject_controller()), amount: Value::ONE },
            ),
            chaos(raise(R::historic(), ZoneDest::Hand(PlayerRef::You))),
        ],
    )
}

/// Dalek Intensive Care — a patient a turn comes out a Dalek; chaos has one fire.
pub fn dalek_intensive_care() -> CardDefinition {
    let is_dalek = || R::HasCreatureType(CreatureType::Dalek);
    let [here, each_turn] = arrival_and_upkeep(Effect::ChooseOneAmong {
        what: Selector::EachPermanent(yours().and(is_dalek().negate())),
        chooser: PlayerRef::You,
        chosen: Box::new(Effect::Seq(vec![
            Effect::Exile { what: Selector::SeparatedPile { chosen: true } },
            make(Value::ONE, dalek()),
            Effect::GrantKeyword {
                what: Selector::LastCreatedTokens,
                keyword: Keyword::Haste,
                duration: Duration::EndOfTurn,
            },
        ])),
        other: Box::new(Effect::Noop),
    });
    plane(
        "Dalek Intensive Care",
        vec![],
        vec![
            here,
            each_turn,
            chaos(Effect::DealDamageEqualToPower {
                source: target_filtered(R::Permanent.and(is_dalek()).and(R::ControlledByYou)),
                target: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) },
            }),
        ],
    )
}

/// Fixed Point in Time — nobody rolls their way out until your next turn.
pub fn fixed_point_in_time() -> CardDefinition {
    phenomenon("Fixed Point in Time", Effect::Planar(PlanarAct::WalksAreChaos))
}

/// Gardens of Tranquil Repose — the dead are kept; chaos makes Daleks of them.
pub fn gardens_of_tranquil_repose() -> CardDefinition {
    let kept = Selector::MatchingAmong { inner: Arc::new(Selector::TriggerSource), filter: R::InGraveyard };
    plane(
        "Gardens of Tranquil Repose",
        vec![],
        vec![
            when(
                EventKind::CreatureDied,
                EventScope::AnyPlayer,
                Effect::Seq(vec![
                    Effect::ExileWithSource { what: kept },
                    Effect::Scry { who: subject_controller(), amount: Value::ONE },
                ]),
            ),
            chaos(make(Value::Sum(vec![Value::ONE, Value::count(Selector::CardExiledWithSource)]), dalek())),
        ],
    )
}

/// Hotel of Fears — the top card costs its mana value in life; chaos feeds the faithful.
pub fn hotel_of_fears() -> CardDefinition {
    plane(
        "Hotel of Fears",
        vec![],
        vec![
            upkeep(Effect::Seq(vec![
                Effect::ExileTopOfLibrary {
                    who: Selector::You,
                    amount: Value::ONE,
                    link_to_source: false,
                    face_down: false,
                },
                Effect::LoseLife { who: Selector::You, amount: Value::LastExiledManaValue },
                Effect::GrantMayPlay {
                    what: Selector::ExiledThisResolution { filter: R::Any },
                    duration: MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                },
            ])),
            chaos(Effect::Planar(PlanarAct::PraiseHim { what: target_filtered(R::Creature.and(R::ControlledByYou)) })),
        ],
    )
}

/// Human—Time Lord Meta-Crisis — everyone merges two of their creatures into a token.
pub fn human_time_lord_meta_crisis() -> CardDefinition {
    let first = || Selector::SeparatedPile { chosen: true };
    let copy = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: Value::ONE,
        source: first(),
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: None,
        override_colors: None,
        enters_tapped: false,
        non_legendary: true,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    let second = Effect::ChooseSomeAmong {
        what: Selector::Except(Arc::new(Selector::EachPermanentExceptLastCreated(yours())), Arc::new(first())),
        chooser: PlayerRef::You,
        count: Value::ONE,
        up_to: true,
        chosen: Box::new(Effect::AddCounter {
            what: Selector::LastCreatedTokens,
            kind: CounterType::PlusOnePlusOne,
            amount: Value::PowerOf(Arc::new(first())),
        }),
        other: Box::new(Effect::Noop),
    };
    phenomenon(
        "Human—Time Lord Meta-Crisis",
        Effect::EachPlayerDoes {
            who: PlayerRef::EachPlayer,
            body: Box::new(Effect::ChooseOneAmong {
                what: Selector::EachPermanent(yours()),
                chooser: PlayerRef::You,
                chosen: Box::new(Effect::Seq(vec![copy, second])),
                other: Box::new(Effect::Noop),
            }),
        },
    )
}

/// Kerblam! Warehouse — Treasure for connecting; chaos arms your artifacts.
pub fn kerblam_warehouse() -> CardDefinition {
    let bang = ActivatedAbility {
        tap_cost: true,
        sac_cost: true,
        effect: Effect::FlipCoin {
            count: Value::ONE,
            on_heads: Box::new(Effect::DealDamage { to: target_any(), amount: Value::Const(3) }),
            on_tails: Box::new(Effect::Noop),
        },
        ..Default::default()
    };
    plane(
        "Kerblam! Warehouse",
        vec![],
        vec![
            when_yours_connect(None, make(Value::ONE, treasure_token())),
            chaos(Effect::GrantActivatedAbilityToMatching {
                filter: R::Artifact.and(R::Creature.negate()).and(R::ControlledByYou),
                ability: Box::new(bang),
                duration: Duration::UntilNextTurn,
            }),
        ],
    )
}

/// Lake Silencio — every spell is a still point in time; chaos fires at somebody.
pub fn lake_silencio() -> CardDefinition {
    plane(
        "Lake Silencio",
        vec![st("All spells have split second.", StaticEffect::YourSpellsHaveSplitSecond), for_everyone()],
        vec![chaos(Effect::Seq(vec![
            Effect::ExileIfWouldDieThisTurn { what: target_filtered(theirs()) },
            Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(6) },
        ]))],
    )
}

/// Mondassian Colony Ship — kin attack together; chaos converts a creature.
pub fn mondassian_colony_ship() -> CardDefinition {
    let kin = || {
        Value::Diff(
            Arc::new(Value::CreaturesSharingTypeWith(Arc::new(Selector::TriggerSource))),
            Arc::new(Value::ONE),
        )
    };
    plane(
        "Mondassian Colony Ship",
        vec![],
        vec![
            when(
                EventKind::Attacks,
                EventScope::AnyPlayer,
                Effect::EachPlayerDoes {
                    who: subject_controller(),
                    body: Box::new(grow(Selector::TriggerSource, kin(), kin(), None)),
                },
            ),
            chaos(Effect::PutFaceDownAsCyberman { what: target_filtered(R::Creature), tapped: false }),
        ],
    )
}

/// New New York — flying cars every turn; chaos sells one.
pub fn new_new_york() -> CardDefinition {
    let trinket = R::Artifact.and(R::Creature.negate()).and(R::ControlledByYou);
    plane(
        "New New York",
        vec![],
        vec![
            at_your(
                TurnStep::BeginCombat,
                become_vehicles(trinket, 3, 3, vec![Keyword::Flying, Keyword::Haste, Keyword::Crew(1)]),
            ),
            chaos(Effect::Seq(vec![make(Value::ONE, treasure_token()), make(Value::ONE, alien())])),
        ],
    )
}

/// North Pole Research Base — a present for an opponent each turn; chaos brings help that freezes one.
pub fn north_pole_research_base() -> CardDefinition {
    plane(
        "North Pole Research Base",
        vec![],
        vec![
            upkeep(Effect::TargetPlayerThen {
                filter: R::OpponentPlayer,
                then: Box::new(Effect::Seq(vec![
                    Effect::Draw { who: Selector::Player(PlayerRef::Target(0)), amount: Value::ONE },
                    Effect::CreateToken {
                        who: PlayerRef::Target(0),
                        count: Value::ONE,
                        definition: Arc::new(treasure_token()),
                    },
                ])),
            }),
            chaos(Effect::Seq(vec![
                make(Value::ONE, alien()),
                Effect::ReflexiveTrigger {
                    body: Box::new(Effect::Seq(vec![
                        Effect::Tap { what: target_filtered(theirs().and(R::NotToken)) },
                        Effect::AddCounter { what: Selector::Target(0), kind: CounterType::Stun, amount: Value::ONE },
                    ])),
                },
            ])),
        ],
    )
}

/// Ood Sphere — noncreature spells are sung together; chaos turns the red eyes on.
pub fn ood_sphere() -> CardDefinition {
    plane(
        "Ood Sphere",
        vec![
            st(
                "Noncreature spells have convoke.",
                StaticEffect::GrantConvokeToSpells { filter: R::Creature.negate() },
            ),
            for_everyone(),
        ],
        vec![chaos(one_each(
            theirs(),
            Effect::Seq(vec![
                Effect::Goad { what: Selector::Target(0) },
                Effect::GrantKeyword {
                    what: Selector::Target(0),
                    keyword: Keyword::TapsOnlyToAttack,
                    duration: Duration::UntilNextTurn,
                },
            ]),
        ))],
    )
}

/// Pompeii — the mountain fills, and chaos sets it off.
pub fn pompeii() -> CardDefinition {
    let fill = || mark(CounterType::Eruption);
    let erupt = |selector| Effect::ForEach {
        selector,
        body: Box::new(Effect::DealDamage {
            to: Selector::TriggerSource,
            amount: counters_here(CounterType::Eruption),
        }),
    };
    let [here, each_turn] = arrival_and_upkeep(fill());
    plane(
        "Pompeii",
        vec![],
        vec![
            here,
            each_turn,
            when_you_roll(
                KeywordAct::PlanarBlankRolled,
                Effect::Seq(vec![Effect::Scry { who: PlayerRef::You, amount: Value::Const(2) }, fill()]),
            ),
            chaos(then_planeswalk(Effect::Seq(vec![
                erupt(Selector::EachPermanent(R::Creature)),
                erupt(Selector::Player(PlayerRef::EachPlayer)),
                Effect::Sacrifice {
                    who: Selector::Player(PlayerRef::EachPlayer),
                    count: Value::ONE,
                    filter: R::Land,
                },
            ]))),
        ],
    )
}

/// Prime Minister's Cabinet Room — one of yours takes one of theirs' place; chaos puts it to a vote.
pub fn prime_ministers_cabinet_room() -> CardDefinition {
    plane(
        "Prime Minister's Cabinet Room",
        vec![],
        vec![
            at_your(
                TurnStep::BeginCombat,
                Effect::OptionalTargets {
                    min: 1,
                    body: Box::new(Effect::BecomeCopyOf {
                        what: Selector::TargetFiltered { slot: 1, filter: yours() },
                        source: target_filtered(theirs()),
                        extra_creature_types: vec![],
                        keep_own_triggered: false,
                        keep_own_activated: false,
                        keep_name: false,
                    }),
                },
            ),
            chaos(Effect::WillOfTheCouncilExile { filter: theirs() }),
        ],
    )
}

/// Singing Towers of Darillium — everything can be foretold; chaos fulfils one.
pub fn singing_towers_of_darillium() -> CardDefinition {
    plane(
        "Singing Towers of Darillium",
        vec![st(
            "Each nonland card in your hand without foretell has foretell. Its foretell cost is equal to its mana cost reduced by {2}.",
            StaticEffect::HandNonlandCardsHaveForetell { reduce: 2 },
        )],
        vec![chaos(Effect::Planar(PlanarAct::CastAForetoldFree))],
    )
}

/// Stormcage Containment Facility — your dead creatures break out; chaos locks one of theirs up.
pub fn stormcage_containment_facility() -> CardDefinition {
    plane(
        "Stormcage Containment Facility",
        vec![st(
            "Each creature card in your graveyard has escape. The escape cost is equal to the card's mana cost plus exile three other cards from your graveyard.",
            StaticEffect::GraveyardCardsHaveEscapeMatching {
                filter: R::Creature,
                exile_count: 3,
                your_turn_only: false,
                once_per_turn: false,
            },
        )],
        vec![chaos(Effect::Detain { what: target_filtered(theirs()) })],
    )
}

/// TARDIS Bay — your first real spell each turn cascades; chaos takes an artifact and goes.
pub fn tardis_bay() -> CardDefinition {
    let first = Predicate::All(vec![
        Predicate::IsTurnOf(PlayerRef::You),
        Predicate::CastSpellFirstMatchingThisTurn(R::ManaValueAtLeast(2)),
    ]);
    plane(
        "TARDIS Bay",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(first),
                effect: Effect::Cascade {
                    max_mv: Value::ManaValueOf(Arc::new(Selector::TriggerSource)),
                    filter: None,
                },
            },
            chaos(then_planeswalk(Effect::GainControl {
                what: target_filtered(R::Artifact),
                to: None,
                duration: Duration::Permanent,
            })),
        ],
    )
}

/// Temple of Atropos — a second beginning each turn; chaos turns time around.
pub fn temple_of_atropos() -> CardDefinition {
    plane(
        "Temple of Atropos",
        vec![],
        vec![
            at_your(TurnStep::PostCombatMain, Effect::AdditionalBeginningPhase { count: Value::ONE }),
            chaos(then_planeswalk(Effect::ReverseTurnOrder)),
        ],
    )
}

/// The Cave of Skulls — bones to scavenge; chaos brings the tribe.
pub fn the_cave_of_skulls() -> CardDefinition {
    let warrior = token("Warrior", 1, 1, vec![Color::White], vec![CreatureType::Warrior], vec![]);
    plane(
        "The Cave of Skulls",
        vec![st(
            "Each creature card in your graveyard has scavenge. The scavenge cost is equal to its mana cost.",
            StaticEffect::GraveyardCreaturesHaveScavenge,
        )],
        vec![chaos(make(Value::Const(2), warrior))],
    )
}

/// The Cheetah Planet — a Cat a turn; chaos sets them on something.
pub fn the_cheetah_planet() -> CardDefinition {
    let cat = || R::HasCreatureType(CreatureType::Cat);
    let [here, each_turn] = arrival_and_upkeep(Effect::Seq(vec![
        Effect::AddCounter {
            what: target_filtered(yours().and(cat().negate())),
            kind: CounterType::PlusOnePlusOne,
            amount: Value::Const(2),
        },
        Effect::AddCreatureTypes {
            what: Selector::Target(0),
            creature_types: vec![CreatureType::Cat],
            duration: Duration::Permanent,
        },
    ]));
    plane(
        "The Cheetah Planet",
        vec![],
        vec![
            here,
            each_turn,
            chaos(Effect::GrantTriggeredAbility {
                what: Selector::EachPermanent(cat()),
                trigger: Box::new(may_provoke()),
                duration: Duration::EndOfTurn,
            }),
        ],
    )
}

/// The Dining Car — Food for all, and the weakest first; chaos makes your tokens cheap to use.
pub fn the_dining_car() -> CardDefinition {
    plane(
        "The Dining Car",
        vec![],
        vec![
            arrival(Effect::CreateToken {
                who: PlayerRef::EachPlayer,
                count: Value::ONE,
                definition: Arc::new(food_token()),
            }),
            upkeep(Effect::Seq(vec![
                Effect::Sacrifice {
                    who: Selector::You,
                    count: Value::ONE,
                    filter: R::HasLeastToughnessAmong(Arc::new(yours())),
                },
                investigate(1),
            ])),
            chaos(Effect::StaticsThisTurn {
                statics: vec![st(
                    "Activated abilities of artifact tokens you control cost {2} less to activate this turn.",
                    StaticEffect::MatchingActivatedAbilitiesCostLess { filter: R::Artifact.and(R::IsToken), amount: 2 },
                )],
            }),
        ],
    )
}

/// The Doctor's Childhood Barn — creatures arrive tapped; chaos hides something of everyone's.
pub fn the_doctors_childhood_barn() -> CardDefinition {
    plane(
        "The Doctor's Childhood Barn",
        vec![st(
            "Creatures enter tapped.",
            StaticEffect::EntersTapped { applies_to: Selector::EachPermanent(R::Creature) },
        )],
        vec![chaos(one_each(
            R::Permanent.and(R::Nonland).and(R::ControlledByOpponent),
            Effect::Seq(vec![
                Effect::Untap { what: Selector::Target(0), up_to: None },
                Effect::PhaseOut { what: Selector::Target(0), until_source_leaves: true },
            ]),
        ))],
    )
}

/// The Doctor's Tomb — nothing dies here; chaos shuffles everyone's life.
pub fn the_doctors_tomb() -> CardDefinition {
    plane(
        "The Doctor's Tomb",
        vec![st(
            "If a creature would die, instead exile it and that creature's controller loses 2 life.",
            StaticEffect::DyingCreaturesExiledTheirControllersLose { n: 2 },
        )],
        vec![chaos(Effect::RedistributeLifeTotals)],
    )
}

/// The Drum, Mining Facility — a rush for every roll; chaos ends the turn.
pub fn the_drum_mining_facility() -> CardDefinition {
    plane(
        "The Drum, Mining Facility",
        vec![],
        vec![
            when_you_roll(
                KeywordAct::PlanarDieRolled,
                grow(your_creatures(), Value::ONE, Value::ONE, Some(Keyword::Haste)),
            ),
            chaos(Effect::EndTheTurn),
        ],
    )
}

/// The Lux Foundation Library — a card for every connecting hit; chaos counts the shadows.
pub fn the_lux_foundation_library() -> CardDefinition {
    plane(
        "The Lux Foundation Library",
        vec![st("Players have no maximum hand size.", StaticEffect::AllPlayersNoMaximumHandSize)],
        vec![
            when(
                EventKind::DealsCombatDamageToPlayer,
                EventScope::YourControl,
                may("Draw a card?", Effect::Draw { who: Selector::You, amount: Value::ONE }),
            ),
            chaos(Effect::AddKeywordCounter {
                what: target_filtered(R::Creature),
                keyword: Keyword::Shadow,
                amount: Value::ONE,
            }),
        ],
    )
}

/// The Matrix of Time — everybody's top cards, played at their owners' cost.
pub fn the_matrix_of_time() -> CardDefinition {
    let top_of = |who| Effect::Seq(vec![
        Effect::ExileTopOfLibrary { who, amount: Value::ONE, link_to_source: true, face_down: false },
        Effect::AsPlayer {
            who: PlayerRef::ActivePlayer,
            body: Box::new(Effect::GrantMayPlay {
                what: Selector::CardExiledWithSource,
                duration: MayPlayDuration::EndOfThisTurn,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            }),
        },
    ]);
    let toll = |kind| TriggeredAbility {
        event: EventSpec::new(kind, EventScope::YourControl).with_filter(Predicate::All(vec![
            Predicate::IsTurnOf(PlayerRef::You),
            Predicate::TriggerCardExiledWithSource,
        ])),
        effect: Effect::EachPlayerDoes {
            who: PlayerRef::OwnerOf(Arc::new(Selector::TriggerSource)),
            body: Box::new(Effect::Seq(vec![
                Effect::LoseLife { who: Selector::You, amount: Value::Const(3) },
                top_of(Selector::You),
            ])),
        },
    };
    plane(
        "The Matrix of Time",
        vec![st(
            "During your turn, you may play lands and cast spells from among cards exiled with this plane.",
            StaticEffect::PlayExiledWithThisOnYourTurn,
        )],
        vec![
            arrival(top_of(Selector::Player(PlayerRef::EachPlayer))),
            toll(EventKind::LandPlayed),
            toll(EventKind::SpellCast),
            chaos(make(Value::Const(2), treasure_token())),
        ],
    )
}

/// The Moonbase — low gravity; chaos raises everyone's dead as Cybermen.
pub fn the_moonbase() -> CardDefinition {
    let lift = ActivatedAbility {
        mana_cost: cost(&[generic(2)]),
        effect: Effect::GrantKeyword {
            what: Selector::This,
            keyword: Keyword::Flying,
            duration: Duration::EndOfTurn,
        },
        sorcery_speed: true,
        ..Default::default()
    };
    plane(
        "The Moonbase",
        vec![st(
            "All creatures have \"{2}: This creature gains flying until end of turn. Activate only as a sorcery.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: Selector::EachPermanent(R::Creature),
                ability: lift,
                condition: None,
            },
        )],
        vec![chaos(one_each(
            R::Creature.and(R::InGraveyard).and(R::OwnedByYou.negate()),
            Effect::PutFaceDownAsCyberman { what: Selector::Target(0), tapped: false },
        ))],
    )
}

/// The Pyramid of Mars — surveil 2 a turn; chaos raises a creature.
pub fn the_pyramid_of_mars() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(Effect::Surveil { who: PlayerRef::You, amount: Value::Const(2) });
    plane(
        "The Pyramid of Mars",
        vec![],
        vec![here, each_turn, chaos(raise(R::Creature, onto_battlefield(PlayerRef::You)))],
    )
}

/// Two Streams Facility — green anchor for lands, red waterfall for speed.
pub fn two_streams_facility() -> CardDefinition {
    let choose = || Effect::Planar(PlanarAct::ChooseStreams { swap: false });
    plane(
        "Two Streams Facility",
        vec![st(
            "Each player who last chose green anchor may play an additional land during each of their turns. Creatures controlled by players who last chose red waterfall get +2/+0 and have haste.",
            StaticEffect::AnchorOrWaterfall,
        )],
        vec![
            arrival(choose()),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::ActivePlayer)
                    .with_filter(Predicate::ValueAtMost(Value::TurnNumber, Value::ONE)),
                effect: choose(),
            },
            chaos(Effect::Planar(PlanarAct::ChooseStreams { swap: true })),
        ],
    )
}

/// Unleash the Flux — everyone loses a permanent, again and again, until you win a flip.
pub fn unleash_the_flux() -> CardDefinition {
    phenomenon("Unleash the Flux", Effect::Planar(PlanarAct::Flux))
}
