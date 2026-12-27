//! The "Unknown Planechase" planes and phenomena (Scryfall's `ounk`), those the ordinary rules carry. Legal in no
//! format, so no planar deck is dealt one. Tests in `recent_b/planes_unk`.

use std::sync::Arc;

use super::ohop::{all_have, arrival, chaos, grow, make, phenomenon, plane, token, upkeep, your_creatures};
use super::planes_moc::{copy_of, raise, when_yours_connect};
use super::planes_opca::{
    arrival_and_upkeep, farewell, instant_or_sorcery, may, onto_battlefield, st, subject_controller, when, when_a,
};
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope, Keyword,
    LandType, Predicate, SelectionRequirement as R, StaticAbility, TokenDefinition,
};
use crate::effect::shortcut::{choose_one_then, on_target_opponent, on_you_attack, target_any, target_filtered};
use crate::effect::{
    AttackingTokenCleanup, Duration, Effect, ManaPayload, PlayerRef, RevealMissDest, Selector, StaticEffect,
    Value, ZoneDest,
};
use crate::mana::{Color, ManaCost, cost, generic};
use crabomination_base::tokens::{food_token, map_token, tapped_treasure_token, treasure_token};

fn yours() -> R {
    R::Creature.and(R::ControlledByYou)
}

fn n(k: i32) -> Value {
    Value::Const(k)
}

fn count_of(filter: R) -> Value {
    Value::count(Selector::EachPermanent(filter))
}

fn draw(k: i32) -> Effect {
    Effect::Draw { who: Selector::You, amount: n(k) }
}

fn each_player(body: Effect) -> Effect {
    Effect::EachPlayerDoes { who: PlayerRef::EachPlayer, body: Box::new(body) }
}

fn put(what: Selector, kind: CounterType, amount: Value) -> Effect {
    Effect::AddCounter { what, kind, amount }
}

fn plus(what: Selector, amount: Value) -> Effect {
    put(what, CounterType::PlusOnePlusOne, amount)
}

fn gains(what: Selector, keyword: Keyword) -> Effect {
    Effect::GrantKeyword { what, keyword, duration: Duration::EndOfTurn }
}

fn up_to_one(body: Effect) -> Effect {
    Effect::OptionalTargets { min: 0, body: Box::new(body) }
}

/// "Sacrifice this: [effect]", an artifact or enchantment token's.
fn trinket(name: &'static str, kind: CardType, mana: u32, tap: bool, effect: Effect) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        card_types: vec![kind],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: if mana == 0 { ManaCost::default() } else { cost(&[generic(mana)]) },
            tap_cost: tap,
            sac_cost: true,
            sorcery_speed: !tap,
            effect,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// "Destroy up to one target creature. Its controller reveals cards until a creature card, and puts that onto the
/// battlefield and the rest on the bottom."
fn recast() -> Effect {
    let theirs = || PlayerRef::ControllerOf(Arc::new(Selector::Target(0)));
    up_to_one(Effect::Seq(vec![
        Effect::Destroy { what: target_filtered(R::Creature) },
        Effect::RevealUntilFind {
            who: theirs(),
            find: R::Creature,
            to: onto_battlefield(theirs()),
            cap: n(i32::MAX),
            life_per_revealed: 0,
            miss_dest: RevealMissDest::BottomRandom,
        },
    ]))
}

/// Pizza Parlor — a Food with every creature; chaos eats artifacts for size.
pub fn pizza_parlor() -> CardDefinition {
    plane(
        "Pizza Parlor",
        vec![],
        vec![
            when_a(EventKind::EntersBattlefield, EventScope::YourControl, R::Creature.and(R::NotToken), make(n(1), food_token())),
            chaos(Effect::Seq(vec![
                Effect::SacrificeAnyNumber {
                    who: PlayerRef::You,
                    filter: R::Artifact,
                    per_each: Box::new(grow(your_creatures(), n(1), n(1), None)),
                },
                gains(your_creatures(), Keyword::Haste),
            ])),
        ],
    )
}

/// Shy Town — cowards on every side, and Warriors they can't block.
pub fn shy_town() -> CardDefinition {
    let warrior = TokenDefinition {
        static_abilities: vec![all_have(
            "Cowards can't block Warriors.",
            R::HasCreatureType(CreatureType::Warrior),
            Keyword::CantBeBlockedByCreatureType(CreatureType::Coward),
        )],
        ..token("Warrior", 2, 2, vec![Color::Red], vec![CreatureType::Warrior], vec![Keyword::Haste])
    };
    let shy = Effect::ForEachOpponentTarget {
        body: Box::new(Effect::ApplyToTargets {
            max_targets: 20,
            min_targets: 0,
            filter: R::Creature.and(R::ControlledByOpponent),
            effect: Box::new(Effect::Seq(vec![
                put(Selector::Target(0), CounterType::Shy, n(1)),
                Effect::AddCreatureTypes {
                    what: Selector::Target(0),
                    creature_types: vec![CreatureType::Coward],
                    duration: Duration::Permanent,
                },
            ])),
        }),
    };
    plane("Shy Town", vec![], vec![arrival(shy.clone()), chaos(shy), upkeep(make(n(1), warrior))])
}

/// Samut's Training Grounds — cheap, hasty creatures; chaos asks haste of a blocker.
pub fn samuts_training_grounds() -> CardDefinition {
    plane(
        "Samut's Training Grounds",
        vec![
            st("Creature spells cost {1} less to cast.", StaticEffect::AllPlayersCostReduction { filter: R::Creature, amount: 1 }),
            all_have("Creatures you control have haste.", yours(), Keyword::Haste),
        ],
        vec![chaos(gains(
            your_creatures(),
            Keyword::CantBeBlockedExceptBy(Arc::new(R::HasKeyword(Keyword::Haste))),
        ))],
    )
}

/// Tarnation — crime pays a card; chaos shoots.
pub fn tarnation() -> CardDefinition {
    plane(
        "Tarnation",
        vec![],
        vec![
            when(
                EventKind::CommittedCrime,
                EventScope::AnyPlayer,
                Effect::EachPlayerDoes { who: PlayerRef::TriggerEventPlayer, body: Box::new(may("Draw a card?", draw(1))) },
            ),
            chaos(Effect::DealDamage { to: target_any(), amount: n(1) }),
        ],
    )
}

/// "Cards in each player's hand have cycling {2}."
fn all_cycle() -> [StaticAbility; 2] {
    [
        super::planes_opca::for_everyone(),
        st(
            "Cards in each player's hand have cycling {2}.",
            StaticEffect::GrantCyclingToYourHandCards { filter: R::Any, cost: cost(&[generic(2)]) },
        ),
    ]
}

/// Bicycle Rack — everything cycles; chaos counts the discards.
pub fn bicycle_rack() -> CardDefinition {
    let shed = || Value::CardsDiscardedThisTurn(PlayerRef::You);
    plane("Bicycle Rack", all_cycle().into(), vec![chaos(grow(your_creatures(), shed(), shed(), None))])
}

/// Overstuffed Bicycle Rack — a loot a turn, everything cycles; chaos counts the draws.
pub fn overstuffed_bicycle_rack() -> CardDefinition {
    let loot = || {
        may(
            "Draw a card, then discard a card?",
            Effect::Seq(vec![draw(1), Effect::Discard { who: Selector::You, amount: n(1), random: false }]),
        )
    };
    let drawn = || Value::CardsDrawnThisTurn(PlayerRef::You);
    plane(
        "Overstuffed Bicycle Rack",
        all_cycle().into(),
        vec![arrival(loot()), upkeep(loot()), chaos(grow(your_creatures(), drawn(), drawn(), None))],
    )
}

/// Asmoranomardicadaistinaculdacar's Kitchen — a Food with every creature, and life gained is life taken; chaos cooks.
pub fn asmoranomardicadaistinaculdacars_kitchen() -> CardDefinition {
    plane(
        "Asmoranomardicadaistinaculdacar's Kitchen",
        vec![],
        vec![
            arrival(make(n(1), food_token())),
            when_a(EventKind::EntersBattlefield, EventScope::YourControl, R::Creature, make(n(1), food_token())),
            when(
                EventKind::LifeGained,
                EventScope::YourControl,
                Effect::LoseLife { who: target_filtered(R::Player.and(R::OpponentPlayer)), amount: Value::TriggerEventAmount },
            ),
            chaos(Effect::SacrificeAnyNumber {
                who: PlayerRef::You,
                filter: R::Artifact.or(R::Creature),
                per_each: Box::new(Effect::Seq(vec![draw(1), Effect::LoseLife { who: Selector::You, amount: n(1) }])),
            }),
        ],
    )
}

/// Phoenix Nest — the ground burns, fliers drink; chaos raises three on wings.
pub fn phoenix_nest() -> CardDefinition {
    let earthbound = R::Creature.and(R::HasKeyword(Keyword::Flying).negate());
    plane(
        "Phoenix Nest",
        vec![all_have(
            "Creatures you control with flying have lifelink.",
            yours().and(R::HasKeyword(Keyword::Flying)),
            Keyword::Lifelink,
        )],
        vec![
            arrival(Effect::DealDamage { to: Selector::EachPermanent(earthbound), amount: n(4) }),
            chaos(Effect::Seq(vec![
                Effect::ApplyToTargets {
                    max_targets: 3,
                    min_targets: 0,
                    filter: R::Creature.and(R::InYourGraveyard),
                    effect: Box::new(Effect::Seq(vec![
                        Effect::Move { what: Selector::Target(0), to: onto_battlefield(PlayerRef::You) },
                        Effect::AddKeywordCounter { what: Selector::LastMoved, keyword: Keyword::Flying, amount: n(1) },
                    ])),
                },
                gains(your_creatures(), Keyword::Haste),
            ])),
        ],
    )
}

/// Oteclán — chaos every turn; chaos discovers.
pub fn oteclan() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(Effect::ChaosEnsues { who: PlayerRef::You });
    plane("Oteclán", vec![], vec![here, each_turn, chaos(Effect::Discover { n: n(3), filter: None })])
}

/// New Coopenna — three Pigeons a turn; chaos makes them terrible.
pub fn new_coopenna() -> CardDefinition {
    let pigeon = || R::HasCreatureType(CreatureType::Pigeon);
    let flock = make(n(3), token("Pigeon", 1, 1, vec![Color::White], vec![CreatureType::Pigeon], vec![Keyword::Flying]));
    let [here, each_turn] = arrival_and_upkeep(flock);
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Plane],
        subtypes: crate::card::Subtypes { creature_types: vec![CreatureType::Pigeon], ..Default::default() },
        ..plane(
            "New Coopenna",
            vec![],
            vec![here, each_turn, chaos(gains(Selector::EachPermanent(pigeon().and(R::ControlledByYou)), Keyword::Annihilator(2)))],
        )
    }
}

/// City Hall — the crown for arriving; chaos buys peace two Treasures at a time.
pub fn city_hall() -> CardDefinition {
    // The controller of a plane is the player whose turn it is (CR 311.5).
    let truce = Effect::AsPlayer {
        who: PlayerRef::ActivePlayer,
        body: Box::new(Effect::CantAttackYouDuringTheirNextTurn { who: PlayerRef::Triggerer }),
    };
    let bribe = Effect::MayDoBy {
        who: PlayerRef::Triggerer,
        description: "Create two tapped Treasures? You can't attack the plane's controller during your next turn.".into(),
        body: Box::new(Effect::Seq(vec![make(n(2), tapped_treasure_token()), truce])),
    };
    plane(
        "City Hall",
        vec![],
        vec![
            arrival(Effect::BecomeMonarch { who: PlayerRef::You }),
            chaos(Effect::ForEach { selector: Selector::Player(PlayerRef::EachPlayer), body: Box::new(bribe) }),
        ],
    )
}

/// Serra's Jace's Realm — spells are Phantasmal Angels; chaos untaps by the Illusion.
pub fn serras_jaces_realm() -> CardDefinition {
    let angel = TokenDefinition {
        triggered_abilities: vec![when(EventKind::BecameTarget, EventScope::SelfSource, Effect::SacrificeSource)],
        ..token("Phantasmal Angel", 4, 4, vec![Color::Blue], vec![CreatureType::Angel, CreatureType::Illusion], vec![Keyword::Flying])
    };
    let illusions = count_of(R::HasCreatureType(CreatureType::Illusion).and(R::ControlledByYou));
    plane(
        "Serra's Jace's Realm",
        vec![],
        vec![
            arrival(Effect::Seq(vec![
                Effect::Mill { who: Selector::Player(PlayerRef::EachPlayer), amount: n(4) },
                each_player(Effect::MoveChosen {
                    from: Selector::CardsInZone {
                        who: PlayerRef::You,
                        zone: crate::card::Zone::Graveyard,
                        filter: instant_or_sorcery(),
                    },
                    filter: None,
                    count: n(1),
                    up_to: false,
                    to: ZoneDest::Hand(PlayerRef::You),
                }),
            ])),
            when_a(EventKind::SpellCast, EventScope::YourControl, instant_or_sorcery(), make(n(1), angel)),
            chaos(Effect::CapTargetsAt {
                amount: Value::Sum(vec![n(1), illusions]),
                body: Box::new(Effect::ApplyToTargets {
                    max_targets: 20,
                    min_targets: 0,
                    filter: R::Permanent,
                    effect: Box::new(Effect::Untap { what: Selector::Target(0), up_to: None }),
                }),
            }),
        ],
    )
}

/// Cat Café — Food, and life in claws; chaos is as big as your biggest pile of counters.
pub fn cat_cafe() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(make(n(1), food_token()));
    let most = || Value::MostCountersOnOneOfYours;
    plane(
        "Cat Café",
        vec![],
        vec![
            here,
            each_turn,
            when(
                EventKind::LifeGained,
                EventScope::YourControl,
                Effect::Seq(vec![
                    plus(target_filtered(yours()), Value::TriggerEventAmount),
                    gains(Selector::Target(0), Keyword::Trample),
                ]),
            ),
            chaos(Effect::Seq(vec![
                make(n(1), token("Cat", 0, 0, vec![Color::Red], vec![CreatureType::Cat], vec![Keyword::Haste])),
                Effect::SetBasePT {
                    what: Selector::LastCreatedToken,
                    power: most(),
                    toughness: most(),
                    duration: Duration::Permanent,
                },
            ])),
        ],
    )
}

/// Waffle Hovel — a Food for every swing and fight, and a fight for {5}.
pub fn waffle_hovel() -> CardDefinition {
    let food = || make(n(1), food_token());
    let foods = || R::HasArtifactSubtype(ArtifactSubtype::Food).and(R::IsToken);
    let mine = || count_of(foods().and(R::ControlledByYou));
    let ahead = Value::Diff(Arc::new(mine()), Arc::new(Value::MostControlledByAnOpponent(foods())));
    let most_foods = each_player(Effect::If {
        cond: Predicate::All(vec![Predicate::ValueAtLeast(mine(), n(1)), Predicate::ValueAtLeast(ahead, n(0))]),
        then: Box::new(draw(2)),
        else_: Box::new(Effect::Noop),
    });
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(5)]),
            from_command_zone: true,
            effect: Effect::Fight {
                attacker: Selector::TargetFiltered { slot: 0, filter: yours() },
                defender: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByOpponent) },
            },
            ..Default::default()
        }],
        ..plane(
            "Waffle Hovel",
            vec![],
            vec![
                on_you_attack(food()),
                when_a(EventKind::Fights, EventScope::YourControl, R::Creature, food()),
                farewell(most_foods),
            ],
        )
    }
}

/// Alesha's Arena — mill, and the small ones march back; chaos trains one.
pub fn aleshas_arena() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(may("Mill three cards?", Effect::Mill { who: Selector::You, amount: n(3) }));
    plane(
        "Alesha's Arena",
        vec![],
        vec![
            here,
            each_turn,
            on_you_attack(Effect::Seq(vec![
                raise(R::Creature.and(R::PowerAtMost(2)), ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true }),
                Effect::JoinCombatAttackingChosen { cleanup: AttackingTokenCleanup::None, what: Selector::LastMoved },
            ])),
            chaos(Effect::Seq(vec![plus(target_filtered(yours()), n(3)), gains(Selector::Target(0), Keyword::FirstStrike)])),
        ],
    )
}

/// That's Enough Slices — Pizza for everybody, two for whoever needs it.
pub fn thats_enough_slices() -> CardDefinition {
    let pizza = TokenDefinition {
        subtypes: crate::card::Subtypes { artifact_subtypes: vec![ArtifactSubtype::Food], ..Default::default() },
        ..trinket("Pizza", CardType::Artifact, 2, true, Effect::GainLife { who: Selector::You, amount: n(6) })
    };
    let least = Predicate::ValueAtMost(Value::LifeOf(PlayerRef::You), Value::LowestLifeTotal);
    phenomenon(
        "That's Enough Slices",
        each_player(Effect::If {
            cond: least,
            then: Box::new(make(n(2), pizza.clone())),
            else_: Box::new(make(n(1), pizza)),
        }),
    )
}

/// Jace's Capenna — an Angel a turn, and each one's fall breaks something; chaos pays by the roll.
pub fn jaces_capenna() -> CardDefinition {
    let angel = || token("Angel", 3, 3, vec![Color::White], vec![CreatureType::Angel], vec![Keyword::Flying]);
    let [here, each_turn] = arrival_and_upkeep(make(n(1), angel()));
    plane(
        "Jace's Capenna",
        vec![],
        vec![
            here,
            each_turn,
            when_a(
                EventKind::CreatureDied,
                EventScope::AnyPlayer,
                R::HasCreatureType(CreatureType::Angel),
                Effect::AsPlayer {
                    who: subject_controller(),
                    body: Box::new(up_to_one(Effect::Destroy {
                        what: target_filtered(R::Permanent.and(R::Creature.negate())),
                    })),
                },
            ),
            chaos(make(Value::PlanarDieRollsThisTurn, angel())),
        ],
    )
}

/// Jalira's Showroom — a loot with every creature spell; chaos recasts a creature.
pub fn jaliras_showroom() -> CardDefinition {
    plane(
        "Jalira's Showroom",
        vec![],
        vec![
            when_a(
                EventKind::SpellCast,
                EventScope::YourControl,
                R::Creature,
                Effect::Seq(vec![draw(1), Effect::Discard { who: Selector::You, amount: n(1), random: false }]),
            ),
            chaos(recast()),
        ],
    )
}

/// Jalira's Show — a flying Performer with each attack; arriving and chaos recast a creature.
pub fn jaliras_show() -> CardDefinition {
    let performer = token("Performer", 1, 1, vec![Color::Red], vec![CreatureType::Performer], vec![Keyword::Flying]);
    plane("Jalira's Show", vec![], vec![on_you_attack(make(n(1), performer)), arrival(recast()), chaos(recast())])
}

/// Lorwyn Arena — clash with everything; a win draws, and casts for free.
pub fn lorwyn_arena() -> CardDefinition {
    let clash = || {
        on_target_opponent(Effect::ClashWithOpponent {
            on_win: Box::new(Effect::Noop),
            on_lose: None,
            with: Some(PlayerRef::Target(0)),
        })
    };
    let [here, each_turn] = arrival_and_upkeep(clash());
    let won = when(
        EventKind::WonContest { clash: true },
        EventScope::YourControl,
        Effect::Seq(vec![draw(1), Effect::CastFromHandWithoutPaying { filter: None }]),
    );
    plane("Lorwyn Arena", vec![], vec![here, each_turn, won, chaos(clash())])
}

/// Omenpath Instability — everyone may break the plane once, and leave it once.
pub fn omenpath_instability() -> CardDefinition {
    let entropy = trinket("Entropy", CardType::Enchantment, 0, false, Effect::ChaosEnsues { who: PlayerRef::You });
    let omenpath = trinket("Omenpath", CardType::Enchantment, 0, false, Effect::Planeswalk { who: PlayerRef::You });
    phenomenon("Omenpath Instability", each_player(Effect::Seq(vec![make(n(1), entropy), make(n(1), omenpath)])))
}

/// Black Lotus Lounge — a Black Lotus a turn; chaos draws by the artifact token.
pub fn black_lotus_lounge() -> CardDefinition {
    let lotus = TokenDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_cost: true,
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(n(3)) },
            ..Default::default()
        }],
        ..trinket("Black Lotus", CardType::Artifact, 0, true, Effect::Noop)
    };
    let [here, each_turn] = arrival_and_upkeep(make(n(1), lotus));
    let theirs = count_of(R::Artifact.and(R::IsToken).and(R::ControlledByYou));
    plane(
        "Black Lotus Lounge",
        vec![],
        vec![here, each_turn, chaos(each_player(Effect::Draw { who: Selector::You, amount: theirs }))],
    )
}

/// Sky Deck — glass underfoot; leaving, it breaks.
pub fn sky_deck() -> CardDefinition {
    let glaze = up_to_one(put(target_filtered(R::Permanent.and(R::Nonland)), CounterType::Glass, n(1)));
    let [here, each_turn] = arrival_and_upkeep(glaze.clone());
    plane(
        "Sky Deck",
        vec![],
        vec![
            here,
            each_turn,
            chaos(glaze),
            farewell(Effect::Destroy { what: Selector::EachPermanent(R::WithCounter(CounterType::Glass)) }),
        ],
    )
}

/// Circus of the Sun — two Performers a turn; a flier that connects may come home for cards.
pub fn circus_of_the_sun() -> CardDefinition {
    let performer =
        token("Performer", 1, 1, vec![Color::Red], vec![CreatureType::Performer], vec![Keyword::Flying, Keyword::Haste]);
    let [here, each_turn] = arrival_and_upkeep(make(n(2), performer));
    let flier = Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::HasKeyword(Keyword::Flying) };
    let home = may(
        "Return it to your hand and draw cards equal to its power?",
        Effect::Seq(vec![
            Effect::Draw { who: Selector::You, amount: Value::PowerOf(Arc::new(Selector::TriggerSource)) },
            Effect::Move { what: Selector::TriggerSource, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        ]),
    );
    plane(
        "Circus of the Sun",
        vec![],
        vec![
            here,
            each_turn,
            when_yours_connect(Some(flier), home),
            chaos(up_to_one(Effect::Seq(vec![
                Effect::AddKeywordCounter { what: target_filtered(R::Creature), keyword: Keyword::Flying, amount: n(1) },
                Effect::AddCreatureTypes {
                    what: Selector::Target(0),
                    creature_types: vec![CreatureType::Performer],
                    duration: Duration::Permanent,
                },
            ]))),
        ],
    )
}

/// The Bean — reflections of your own; they fight only each other.
pub fn the_bean() -> CardDefinition {
    let reflect = || {
        let mut copy = copy_of(Selector::SeparatedPile { chosen: true });
        if let Effect::CreateTokenCopyOf { extra_creature_types, .. } = &mut copy {
            extra_creature_types.push(CreatureType::Reflection);
        }
        choose_one_then(your_creatures(), PlayerRef::You, copy)
    };
    plane(
        "The Bean",
        vec![all_have("All Reflections have shadow.", R::HasCreatureType(CreatureType::Reflection), Keyword::Shadow)],
        vec![arrival(each_player(reflect())), chaos(reflect())],
    )
}

/// Preston's Stage — a Hat for every trick; chaos hides creatures up your sleeve.
pub fn prestons_stage() -> CardDefinition {
    let rabbit = token("Rabbit", 1, 1, vec![Color::White], vec![CreatureType::Rabbit], vec![]);
    let hat = || trinket("Hat", CardType::Artifact, 1, true, make(n(1), rabbit.clone()));
    let trick = |who| Effect::CreateToken { who, count: n(1), definition: Arc::new(hat()) };
    plane(
        "Preston's Stage",
        vec![],
        vec![
            when_a(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                R::HasCardType(CardType::Instant).or(R::HasKeyword(Keyword::Flash)),
                trick(PlayerRef::Triggerer),
            ),
            when(EventKind::TurnedFaceUp, EventScope::AnyPlayer, trick(subject_controller())),
            chaos(Effect::GrantCreatureSpellsFlashUntilYourNextTurn { who: PlayerRef::You }),
        ],
    )
}

/// Grachtengordel — a tour boat for everyone, and canals for them all; chaos floods a land and draws by the flood.
pub fn grachtengordel() -> CardDefinition {
    let boat = TokenDefinition {
        power: 3,
        toughness: 2,
        card_types: vec![CardType::Artifact],
        subtypes: crate::card::Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Crew(1)],
        name: "Rondvaartboot".into(),
        ..Default::default()
    };
    let vehicles = || R::HasArtifactSubtype(ArtifactSubtype::Vehicle);
    plane(
        "Grachtengordel",
        vec![
            all_have("All Vehicles have islandwalk.", vehicles(), Keyword::Landwalk(LandType::Island)),
            st(
                "All Vehicles have \"Whenever this creature deals combat damage to a player, draw a card.\"",
                StaticEffect::GrantTriggeredAbility {
                    filter: vehicles(),
                    ability: Box::new(when(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource, draw(1))),
                },
            ),
        ],
        vec![
            arrival(each_player(make(n(1), boat))),
            chaos(Effect::Seq(vec![
                put(target_filtered(R::Land), CounterType::Flood, n(1)),
                Effect::GainLandType { what: Selector::Target(0), land_type: LandType::Island, duration: Duration::Permanent },
                Effect::Draw {
                    who: Selector::You,
                    amount: Value::CountersOn { what: Arc::new(Selector::EachPermanent(R::Permanent)), kind: CounterType::Flood },
                },
            ])),
        ],
    )
}

/// Forbidden Peach Orchard — land for everyone, and Food for the others when you tap a good one; chaos wakes the worm.
pub fn forbidden_peach_orchard() -> CardDefinition {
    let food = Effect::CreateToken { who: PlayerRef::EachOpponent, count: n(1), definition: Arc::new(food_token()) };
    let ground = Effect::PutFromHandOntoBattlefield {
        who: PlayerRef::You,
        filter: R::Land,
        count: n(1),
        tapped: false,
        haste: false,
        sacrifice_eot: false,
        return_eot: false,
        then: None,
    };
    plane(
        "Forbidden Peach Orchard",
        vec![],
        vec![
            arrival(Effect::Seq(vec![
                Effect::Draw { who: Selector::Player(PlayerRef::EachPlayer), amount: n(1) },
                each_player(ground),
            ])),
            when_a(EventKind::TappedForMana, EventScope::YourControl, R::Land.and(R::IsNonbasicLand), food),
            chaos(Effect::Seq(vec![
                make(n(1), token("Worm", 0, 0, vec![Color::Green], vec![CreatureType::Worm], vec![Keyword::Trample])),
                plus(Selector::LastCreatedToken, count_of(R::HasArtifactSubtype(ArtifactSubtype::Food))),
            ])),
        ],
    )
}

/// Bagel Valley — a counter of everything a turn; attacks discover by them, and chaos doubles what has one.
pub fn bagel_valley() -> CardDefinition {
    let schmear = || R::WithCounter(CounterType::Everything);
    let lands = || Selector::EachPermanent(R::Land.and(schmear()));
    let all_types = "A land with an everything counter on it has all land types.";
    let mut statics = vec![st(all_types, StaticEffect::GrantAllBasicLandTypes { applies_to: lands() })];
    statics.extend(
        LandType::NONBASIC
            .iter()
            .map(|&land_type| st(all_types, StaticEffect::LandTypeChanger { applies_to: lands(), land_type, replace: false })),
    );
    statics.push(st(
        "A creature with an everything counter on it has all creature types.",
        StaticEffect::EveryCreatureType { applies_to: Selector::EachPermanent(R::Creature.and(schmear())) },
    ));
    let target = R::Creature.or(R::Land).and(R::ControlledByYou);
    let [here, each_turn] = arrival_and_upkeep(put(target_filtered(target), CounterType::Everything, n(1)));
    let marked = Value::CountersOn { what: Arc::new(Selector::EachPermanent(R::Permanent)), kind: CounterType::Everything };
    plane(
        "Bagel Valley",
        statics,
        vec![
            here,
            each_turn,
            on_you_attack(Effect::Discover { n: marked, filter: None }),
            chaos(Effect::ForEach {
                selector: Selector::EachPermanent(schmear().and(R::ControlledByYou)),
                body: Box::new(copy_of(Selector::TriggerSource)),
            }),
        ],
    )
}

/// Ureni's Lair — the first of your creatures to come each of your turns is a Dragon; chaos sends them all in.
pub fn urenis_lair() -> CardDefinition {
    let it = || Selector::TriggerSource;
    let mut hatch = when_a(
        EventKind::EntersBattlefield,
        EventScope::YourControl,
        R::Creature,
        Effect::Seq(vec![
            Effect::AddKeywordCounter { what: it(), keyword: Keyword::Flying, amount: n(1) },
            Effect::SetBasePT { what: it(), power: n(5), toughness: n(5), duration: Duration::Permanent },
            Effect::AddCreatureTypes {
                what: it(),
                creature_types: vec![CreatureType::Spirit, CreatureType::Dragon],
                duration: Duration::Permanent,
            },
        ]),
    );
    hatch.event = hatch.event.once_per_turn();
    let dragons = || Selector::EachPermanent(yours().and(R::HasCreatureType(CreatureType::Dragon)));
    plane(
        "Ureni's Lair",
        vec![],
        vec![hatch, chaos(Effect::Seq(vec![gains(dragons(), Keyword::Menace), gains(dragons(), Keyword::Haste)]))],
    )
}

/// Explore the Local Scene — everyone has somewhere to suggest, and a Map to it.
pub fn explore_the_local_scene() -> CardDefinition {
    phenomenon(
        "Explore the Local Scene",
        each_player(may("Suggest a local restaurant or attraction? You create a Map token.", make(n(1), map_token()))),
    )
}

/// You Encounter a Beholder! — a d20 each, two for whoever has their commander about.
pub fn you_encounter_a_beholder() -> CardDefinition {
    let roll = |ignore_lowest| Effect::RollDie {
        sides: 20,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest,
        results: vec![
            (1, 9, make(n(1), treasure_token())),
            (10, 19, draw(1)),
            (
                20,
                20,
                Effect::Seq(vec![
                    make(n(1), treasure_token()),
                    draw(1),
                    Effect::CastFromHandWithoutPaying { filter: None },
                ]),
            ),
        ],
        on_doubles: None,
    };
    phenomenon(
        "You Encounter a Beholder!",
        each_player(Effect::If {
            cond: Predicate::SelectorExists(Selector::EachPermanent(R::IsCommander.and(R::ControlledByYou).and(R::OwnedByYou))),
            then: Box::new(roll(1)),
            else_: Box::new(roll(0)),
        }),
    )
}

/// "Create an Elvish Impersonators token": the card, its dice and all.
fn impersonators() -> Effect {
    Effect::TokenOfRandomCard { filter: R::HasName("Elvish Impersonators".into()) }
}

/// Elvish Impersonation Contest — another King a turn; chaos crowns one, for a Treasure.
pub fn elvish_impersonation_contest() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(impersonators());
    let king = target_filtered(R::HasName("Elvish Impersonators".into()));
    plane(
        "Elvish Impersonation Contest",
        vec![],
        vec![
            here,
            each_turn,
            chaos(Effect::Seq(vec![
                Effect::SetBasePT { what: king, power: n(6), toughness: n(6), duration: Duration::Permanent },
                Effect::CreateToken {
                    who: PlayerRef::ControllerOf(Arc::new(Selector::Target(0))),
                    count: n(1),
                    definition: Arc::new(treasure_token()),
                },
            ])),
        ],
    )
}

/// Elvish Impersonation Contest, the phenomenon — one for everybody, and the crown for you.
pub fn elvish_impersonation_contest_phenomenon() -> CardDefinition {
    phenomenon(
        "Elvish Impersonation Contest (Phenomenon)",
        Effect::Seq(vec![each_player(impersonators()), Effect::BecomeMonarch { who: PlayerRef::You }]),
    )
}
