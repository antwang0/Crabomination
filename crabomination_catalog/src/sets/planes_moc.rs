//! March of the Machine Commander (MOC) — its planes and phenomena. Tests in
//! `recent_b/planes`.

use std::sync::Arc;

use super::ohop::{all_have, arrival, chaos, grow, make, phenomenon, plane, token, your_creatures};
use super::planes_opca::{
    arrival_and_upkeep, at_your, colored, for_everyone, instant_or_sorcery, may, onto_battlefield, st,
    subject_controller, when, when_a, when_you_roll,
};
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope,
    EventSpec, Keyword, Predicate, SelectionRequirement as R, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{bolster, target_filtered, your_choice_of};
use crate::effect::{
    AttackingTokenCleanup, Duration, Effect, ExtraManaKind, KeywordAct, ManaPayload, PlanarAct, PlayerRef,
    RevealMissDest, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, cost, generic};
use crabomination_base::tokens::{food_token, tapped_treasure_token, treasure_token};

fn count_of(filter: R) -> Value {
    Value::count(Selector::EachPermanent(filter))
}

fn hand() -> ZoneDest {
    ZoneDest::Hand(PlayerRef::You)
}

/// Reveal until a `find`; it goes to `to`, the rest to the bottom at random.
fn dig(find: R, to: ZoneDest, miss_dest: RevealMissDest) -> Effect {
    Effect::RevealUntilFind {
        who: PlayerRef::You,
        find,
        to,
        cap: Value::Const(i32::MAX),
        life_per_revealed: 0,
        miss_dest,
    }
}

/// "You may put a [filter] card from your hand onto the battlefield."
fn drop_in(filter: R, tapped: bool) -> Effect {
    Effect::PutFromHandOntoBattlefield {
        who: PlayerRef::You,
        filter,
        count: Value::ONE,
        tapped,
        haste: false,
        sacrifice_eot: false,
        return_eot: false,
        then: None,
    }
}

/// "Return target creature card from your graveyard to `to`."
pub(super) fn raise(filter: R, to: ZoneDest) -> Effect {
    Effect::Move { what: target_filtered(filter.and(R::InYourGraveyard)), to }
}

/// Chaotic Aether — every blank is chaos.
pub fn chaotic_aether() -> CardDefinition {
    phenomenon("Chaotic Aether", Effect::Planar(PlanarAct::BlanksAreChaos))
}

/// Enigma Ridges — everyone catches up on lands; chaos draws and drops one.
pub fn enigma_ridges() -> CardDefinition {
    let behind = Value::Diff(
        Arc::new(Value::MostControlledByAnOpponent(R::Land)),
        Arc::new(count_of(R::Land.and(R::ControlledByYou))),
    );
    plane(
        "Enigma Ridges",
        vec![],
        vec![
            arrival(Effect::EachPlayerDoes {
                who: PlayerRef::EachPlayer,
                body: Box::new(Effect::If {
                    cond: Predicate::ValueAtLeast(behind.clone(), Value::ONE),
                    then: Box::new(Effect::SearchUpToN {
                        who: PlayerRef::You,
                        filter: R::IsBasicLand,
                        to: hand(),
                        count: behind,
                    }),
                    else_: Box::new(Effect::Noop),
                }),
            }),
            chaos(Effect::Seq(vec![
                Effect::Draw { who: Selector::You, amount: Value::ONE },
                drop_in(R::Land, false),
            ])),
        ],
    )
}

/// Esper — cheaper artifacts; chaos plates its colors.
pub fn esper() -> CardDefinition {
    let yours = || R::Creature.and(R::ControlledByYou);
    plane(
        "Esper",
        vec![st(
            "Artifact spells cost {1} less to cast.",
            StaticEffect::AllPlayersCostReduction { filter: R::Artifact, amount: 1 },
        )],
        vec![chaos(Effect::Seq(vec![
            Effect::AddCardTypeIndefinitely {
                what: Selector::EachPermanent(yours().and(colored(&[Color::White, Color::Blue, Color::Black]))),
                card_type: CardType::Artifact,
                until_eot: true,
            },
            Effect::GrantKeywords {
                what: Selector::EachPermanent(yours().and(R::Artifact)),
                keywords: vec![Keyword::Vigilance, Keyword::Menace, Keyword::Lifelink],
                duration: Duration::EndOfTurn,
            },
        ]))],
    )
}

/// "Until end of turn, `what` become `size`/`toughness` Vehicles in addition to
/// their other types and gain `keywords`."
pub(super) fn become_vehicles(filter: R, power: i32, toughness: i32, keywords: Vec<Keyword>) -> Effect {
    let what = || Selector::TriggerSource;
    let duration = Duration::EndOfTurn;
    Effect::ForEach {
        selector: Selector::EachPermanent(filter),
        body: Box::new(Effect::Seq(vec![
            Effect::AddArtifactSubtypeFor { what: what(), subtype: ArtifactSubtype::Vehicle, duration },
            Effect::SetBasePT { what: what(), power: Value::Const(power), toughness: Value::Const(toughness), duration },
            Effect::GrantKeywords { what: what(), keywords, duration },
        ])),
    }
}

/// Ghirapur — your trinkets race; chaos rebuilds one.
pub fn ghirapur() -> CardDefinition {
    let trinket = R::Artifact
        .and(R::Creature.negate())
        .and(R::HasArtifactSubtype(ArtifactSubtype::Vehicle).negate())
        .and(R::ControlledByYou);
    plane(
        "Ghirapur",
        vec![],
        vec![
            at_your(
                TurnStep::BeginCombat,
                become_vehicles(trinket, 5, 3, vec![Keyword::Trample, Keyword::Haste, Keyword::Crew(2)]),
            ),
            chaos(raise(R::Artifact.and(R::Creature.negate()), hand())),
        ],
    )
}

/// Glimmervoid Basin — a single-target spell hits everything; chaos copies a creature for the others.
pub fn glimmervoid_basin() -> CardDefinition {
    plane(
        "Glimmervoid Basin",
        vec![],
        vec![
            when_a(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                instant_or_sorcery().and(R::SpellWithSingleTarget),
                Effect::EachPlayerDoes {
                    who: subject_controller(),
                    body: Box::new(Effect::CopySpellForEachOtherTarget { what: Selector::TriggerSource }),
                },
            ),
            chaos(Effect::ApplyToTargets {
                max_targets: 1,
                min_targets: 1,
                filter: R::Creature,
                effect: Box::new(Effect::EachPlayerDoes {
                    who: PlayerRef::EachPlayerExceptControllerOf(Arc::new(Selector::Target(0))),
                    body: Box::new(copy_of(Selector::Target(0))),
                }),
            }),
        ],
    )
}

/// "You create a token that's a copy of `source`."
pub(super) fn copy_of(source: Selector) -> Effect {
    crate::effect::shortcut::token_copy_of(PlayerRef::You, Value::ONE, source)
}

/// Grove of the Dreampods — a creature a turn; chaos raises one.
pub fn grove_of_the_dreampods() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(Effect::RevealUntilOneToBattlefieldRestBottom {
        filter: R::Creature,
        damage_controller: false,
        may: false,
    });
    plane(
        "Grove of the Dreampods",
        vec![],
        vec![here, each_turn, chaos(raise(R::Creature, onto_battlefield(PlayerRef::You)))],
    )
}

/// Isle of Vesuva — nontoken creatures come in pairs; chaos destroys a set.
pub fn isle_of_vesuva() -> CardDefinition {
    plane(
        "Isle of Vesuva",
        vec![],
        vec![
            when_a(
                EventKind::EntersBattlefield,
                EventScope::AnyPlayer,
                R::Creature.and(R::NotToken),
                Effect::EachPlayerDoes { who: subject_controller(), body: Box::new(copy_of(Selector::TriggerSource)) },
            ),
            chaos(Effect::Destroy { what: Selector::SharingNameWith(Arc::new(target_filtered(R::Creature))) }),
        ],
    )
}

/// Jund — its creatures devour 5; chaos brings Goblins to eat.
pub fn jund() -> CardDefinition {
    let goblin = token("Goblin", 1, 1, vec![Color::Red], vec![CreatureType::Goblin], vec![]);
    plane(
        "Jund",
        vec![],
        vec![
            when_a(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                R::Creature.and(colored(&[Color::Black, Color::Red, Color::Green])),
                Effect::SpellGainsKeyword { what: Selector::TriggerSource, keyword: Keyword::Devour(5) },
            ),
            chaos(make(Value::Const(2), goblin)),
        ],
    )
}

/// Ketria — a keyword counter a turn; chaos digs out a permanent.
pub fn ketria() -> CardDefinition {
    let put = |keyword| Effect::AddKeywordCounter {
        what: target_filtered(R::Creature.and(R::ControlledByYou)),
        keyword,
        amount: Value::ONE,
    };
    let [here, each_turn] = arrival_and_upkeep(your_choice_of([
        ("A vigilance counter", put(Keyword::Vigilance)),
        ("A menace counter", put(Keyword::Menace)),
        ("A trample counter", put(Keyword::Trample)),
    ]));
    plane(
        "Ketria",
        vec![],
        vec![here, each_turn, chaos(Effect::ExileTopUntilPermanentToBattlefieldOrHand)],
    )
}

/// Kharasha Foothills — your attackers go at everyone; chaos trades creatures for damage.
pub fn kharasha_foothills() -> CardDefinition {
    let spread = when(
        EventKind::Attacks,
        EventScope::SelfSource,
        Effect::CopiesAttackEachOtherOpponent {
            non_legendary: false,
            cleanup: AttackingTokenCleanup::ExileAtNextEndStep,
        },
    );
    plane(
        "Kharasha Foothills",
        vec![st(
            "Whenever a creature you control attacks a player, for each other opponent, you may create a token that's a copy of that creature, tapped and attacking that opponent. Exile those tokens at the beginning of the next end step.",
            StaticEffect::GrantTriggeredAbility { filter: R::Creature.and(R::ControlledByYou), ability: Box::new(spread) },
        )],
        vec![chaos(Effect::Seq(vec![
            Effect::SacrificeAnyNumber { who: PlayerRef::You, filter: R::Creature, per_each: Box::new(Effect::Noop) },
            Effect::DealDamage { to: target_filtered(R::Creature), amount: Value::SacrificedCount },
        ]))],
    )
}

/// Naktamun — your dead creatures have embalm; chaos rummages.
pub fn naktamun() -> CardDefinition {
    plane(
        "Naktamun",
        vec![st(
            "Each creature card in your graveyard has embalm. Its embalm cost is equal to its mana cost.",
            StaticEffect::GraveyardCreaturesHaveEmbalm,
        )],
        vec![chaos(may(
            "Discard a card to draw a card?",
            Effect::If {
                cond: Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::You), Value::ONE),
                then: Box::new(Effect::Seq(vec![
                    Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                    Effect::Draw { who: Selector::You, amount: Value::ONE },
                ])),
                else_: Box::new(Effect::Noop),
            },
        ))],
    )
}

/// New Argive — the historic hit harder; chaos digs one out.
pub fn new_argive() -> CardDefinition {
    plane(
        "New Argive",
        vec![],
        vec![
            when_a(
                EventKind::Attacks,
                EventScope::YourControl,
                R::Creature.and(R::historic()),
                grow(Selector::TriggerSource, Value::Const(2), Value::Const(2), None),
            ),
            chaos(dig(R::historic(), hand(), RevealMissDest::BottomRandom)),
        ],
    )
}

/// Norn's Seedcore — planes pile up.
pub fn norns_seedcore() -> CardDefinition {
    plane(
        "Norn's Seedcore",
        vec![],
        vec![arrival(Effect::ChaosEnsues { who: PlayerRef::You }), chaos(Effect::Planar(PlanarAct::AddPlane))],
    )
}

/// Nyx — creatures are enchantments, and enchantments are life; chaos pays devotion.
pub fn nyx() -> CardDefinition {
    plane(
        "Nyx",
        vec![st(
            "Nontoken creatures are enchantments in addition to their other types.",
            StaticEffect::AddCardTypeToMatching {
                applies_to: Selector::EachPermanent(R::Creature.and(R::NotToken)),
                card_type: CardType::Enchantment,
                artifact_subtype: None,
            },
        )],
        vec![
            when_a(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                R::Enchantment,
                Effect::GainLife { who: Selector::You, amount: Value::ONE },
            ),
            chaos(Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::DevotionOfChosenColor }),
        ],
    )
}

/// "Whenever one or more creatures you control deal combat damage to a player, …"
pub(super) fn when_yours_connect(filter: Option<Predicate>, effect: Effect) -> TriggeredAbility {
    let event = EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl).once_per_batch();
    TriggeredAbility { event: EventSpec { filter, ..event }, effect }
}

/// Paliano — connecting takes an empty throne; chaos hires an Assassin.
pub fn paliano() -> CardDefinition {
    let vacant = || Predicate::Not(Box::new(Predicate::ThereIsAMonarch));
    let assassin = token(
        "Assassin",
        1,
        1,
        vec![Color::Black],
        vec![CreatureType::Assassin],
        vec![Keyword::Deathtouch, Keyword::Haste],
    );
    plane(
        "Paliano",
        vec![],
        vec![
            when_yours_connect(
                Some(vacant()),
                Effect::If {
                    cond: vacant(),
                    then: Box::new(Effect::BecomeMonarch { who: PlayerRef::You }),
                    else_: Box::new(Effect::Noop),
                },
            ),
            chaos(make(Value::ONE, assassin)),
        ],
    )
}

/// Reality Shaping — everyone drops a permanent on the way through.
pub fn reality_shaping() -> CardDefinition {
    phenomenon(
        "Reality Shaping",
        Effect::EachPlayerMayPutPermanentFromHand {
            filter: R::PermanentCard,
            others_only: false,
            opponents_only: false,
            repeat: false,
            step: 0,
            put_this_round: false,
        },
    )
}

/// Selesnya Loft Gardens — tokens and counters double; chaos doubles your lands' mana.
pub fn selesnya_loft_gardens() -> CardDefinition {
    plane(
        "Selesnya Loft Gardens",
        vec![
            st(
                "If an effect would create one or more tokens, it creates twice that many of those tokens instead.",
                StaticEffect::DoubleTokensEveryone,
            ),
            st(
                "If an effect would put one or more counters on a permanent, it puts twice that many of those counters on that permanent instead.",
                StaticEffect::DoubleCounters,
            ),
            for_everyone(),
        ],
        vec![chaos(Effect::StaticsThisTurn {
            statics: vec![st(
                "Whenever you tap a land for mana, add one mana of any type that land produced.",
                StaticEffect::ExtraManaOnLandTap {
                    enchanted_only: false,
                    filter: R::Land.and(R::ControlledByYou),
                    extra: ExtraManaKind::Mirror,
                    while_monarch: false,
                },
            )],
        })],
    )
}

/// Spatial Merging — two planes at once.
pub fn spatial_merging() -> CardDefinition {
    phenomenon("Spatial Merging", Effect::Planar(PlanarAct::MergeTwo))
}

/// Stensia — first blood each turn makes a creature stronger; chaos gives yours a sting.
pub fn stensia() -> CardDefinition {
    let first_blood = TriggeredAbility {
        event: EventSpec::new(EventKind::DealsDamageToPlayer, EventScope::SelfSource).once_per_turn(),
        effect: Effect::AddCounter {
            what: Selector::This,
            kind: CounterType::PlusOnePlusOne,
            amount: Value::ONE,
        },
    };
    plane(
        "Stensia",
        vec![st(
            "Whenever a creature deals damage to one or more players for the first time each turn, put a +1/+1 counter on it.",
            StaticEffect::GrantTriggeredAbility { filter: R::Creature, ability: Box::new(first_blood) },
        )],
        vec![chaos(Effect::GrantActivatedAbilityToMatching {
            filter: R::Creature.and(R::ControlledByYou),
            ability: Box::new(ActivatedAbility {
                tap_cost: true,
                effect: Effect::DealDamage {
                    to: target_filtered(R::Player.or(R::Planeswalker)),
                    amount: Value::ONE,
                },
                ..Default::default()
            }),
            duration: Duration::EndOfTurn,
        })],
    )
}

/// Strixhaven — everything demonstrates; chaos returns a lesson.
pub fn strixhaven() -> CardDefinition {
    plane(
        "Strixhaven",
        vec![],
        vec![
            when_a(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                instant_or_sorcery(),
                Effect::EachPlayerDoes { who: subject_controller(), body: Box::new(Effect::Demonstrate) },
            ),
            chaos(Effect::OptionalTargets {
                min: 0,
                body: Box::new(Effect::Move {
                    what: target_filtered(instant_or_sorcery().and(R::InGraveyard)),
                    to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                }),
            }),
        ],
    )
}

/// Ten Wizards Mountain — a counter a roll; chaos lifts your side.
pub fn ten_wizards_mountain() -> CardDefinition {
    plane(
        "Ten Wizards Mountain",
        vec![],
        vec![
            when_you_roll(
                KeywordAct::PlanarDieRolled,
                Effect::OptionalTargets {
                    min: 0,
                    body: Box::new(Effect::AddCounter {
                        what: target_filtered(R::Creature),
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::ONE,
                    }),
                },
            ),
            chaos(Effect::GrantKeyword {
                what: your_creatures(),
                keyword: Keyword::Flying,
                duration: Duration::EndOfTurn,
            }),
        ],
    )
}

/// The Aether Flues — trade a creature in for the next one down; chaos drops one from your hand.
pub fn the_aether_flues() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(Effect::MaySacrifice {
        description: "Sacrifice a creature to reveal another?".into(),
        filter: R::Creature,
        count: Value::ONE,
        then: Box::new(dig(R::Creature, onto_battlefield(PlayerRef::You), RevealMissDest::ShuffleIntoLibrary)),
        else_: None,
    });
    plane("The Aether Flues", vec![], vec![here, each_turn, chaos(drop_in(R::Creature, false))])
}

/// The Caldaia — blitz {3} for the creatures you cast; chaos brings one back.
pub fn the_caldaia() -> CardDefinition {
    plane(
        "The Caldaia",
        vec![st(
            "Creature spells you cast from your hand have blitz {3}.",
            StaticEffect::CreatureSpellsFromHandHaveBlitz { cost: cost(&[generic(3)]) },
        )],
        vec![chaos(raise(R::Creature, hand()))],
    )
}

/// The Fertile Lands of Saulvinia — lands give one more; chaos borrows the next plane's.
pub fn the_fertile_lands_of_saulvinia() -> CardDefinition {
    plane(
        "The Fertile Lands of Saulvinia",
        vec![st(
            "Whenever a player taps a land for mana, that player adds one mana of any type that land produced.",
            StaticEffect::ExtraManaOnLandTap {
                enchanted_only: false,
                filter: R::Land,
                extra: ExtraManaKind::Mirror,
                while_monarch: false,
            },
        )],
        vec![chaos(Effect::Planar(PlanarAct::ChaosOnNextPlane))],
    )
}

/// The Golden City of Orazca — Treasure for connecting; chaos drops a permanent.
pub fn the_golden_city_of_orazca() -> CardDefinition {
    plane(
        "The Golden City of Orazca",
        vec![st("Ascend", StaticEffect::Ascend)],
        vec![
            when_yours_connect(
                None,
                Effect::Seq(vec![
                    make(Value::ONE, treasure_token()),
                    Effect::If {
                        cond: Predicate::HasCityBlessing { who: PlayerRef::You },
                        then: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                        else_: Box::new(Effect::Noop),
                    },
                ]),
            ),
            chaos(drop_in(R::PermanentCard, true)),
        ],
    )
}

/// The Great Aerie — bolster 3 a turn; chaos has two creatures trade toughness.
pub fn the_great_aerie() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(bolster(3));
    plane(
        "The Great Aerie",
        vec![],
        vec![
            here,
            each_turn,
            chaos(Effect::OptionalTargets {
                min: 0,
                body: Box::new(Effect::DealDamageToEachOther {
                    first: target_filtered(R::Creature.and(R::ControlledByYou)),
                    second: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByOpponent) },
                    first_amount: Value::ToughnessOf(Arc::new(Selector::Target(0))),
                    second_amount: Value::ToughnessOf(Arc::new(Selector::Target(1))),
                }),
            }),
        ],
    )
}

/// The Pit — an Angel or a hungry Demon for everyone; chaos eats a creature each.
pub fn the_pit() -> CardDefinition {
    let angel = token("Angel", 3, 3, vec![Color::White], vec![CreatureType::Angel], vec![Keyword::Flying]);
    let others = R::Creature.and(R::ControlledByYou).and(R::OtherThanSource);
    let demon = TokenDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::If {
                cond: Predicate::SelectorCountAtLeast { sel: Selector::EachPermanent(others), n: Value::ONE },
                then: Box::new(Effect::Sacrifice {
                    who: Selector::You,
                    count: Value::ONE,
                    filter: R::Creature.and(R::OtherThanSource),
                }),
                else_: Box::new(Effect::DealDamage { to: Selector::You, amount: Value::Const(6) }),
            },
        }],
        ..token("Demon", 6, 6, vec![Color::Black], vec![CreatureType::Demon], vec![Keyword::Flying, Keyword::Trample])
    };
    plane(
        "The Pit",
        vec![],
        vec![
            arrival(Effect::EachPlayerDoes {
                who: PlayerRef::EachPlayer,
                body: Box::new(your_choice_of([
                    ("A 3/3 Angel with flying", make(Value::ONE, angel)),
                    ("A 6/6 Demon with flying and trample, to be fed", make(Value::ONE, demon)),
                ])),
            }),
            chaos(Effect::Sacrifice {
                who: Selector::Player(PlayerRef::EachPlayer),
                count: Value::ONE,
                filter: R::Creature.and(R::Artifact.negate()),
            }),
        ],
    )
}

/// The Western Cloud — your side can't be hurt; chaos sets off three Treasures.
pub fn the_western_cloud() -> CardDefinition {
    let bodies = || R::Creature.or(R::Planeswalker);
    plane(
        "The Western Cloud",
        vec![st(
            "Prevent all damage that would be dealt to creatures and planeswalkers you control.",
            StaticEffect::PreventAllDamageToYours { filter: bodies() },
        )],
        vec![chaos(Effect::Seq(vec![
            make(Value::Const(3), tapped_treasure_token()),
            Effect::EachDealsDamage {
                dealers: Selector::LastCreatedTokens,
                to: Selector::EachPermanent(bodies()),
                amount: Value::ONE,
            },
        ]))],
    )
}

/// The Wilds — a Food a turn; chaos cooks somebody's creature.
pub fn the_wilds() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(make(Value::ONE, food_token()));
    let big = Predicate::ValueAtLeast(Value::SacrificedToughness, Value::Const(4));
    plane(
        "The Wilds",
        vec![],
        vec![
            here,
            each_turn,
            chaos(Effect::Seq(vec![
                Effect::SacrificeAndRemember { who: PlayerRef::Target(0), filter: R::Creature },
                Effect::If {
                    cond: Predicate::ValueAtLeast(Value::SacrificedCount, Value::ONE),
                    then: Box::new(Effect::If {
                        cond: big,
                        then: Box::new(make(Value::Const(2), food_token())),
                        else_: Box::new(make(Value::ONE, food_token())),
                    }),
                    else_: Box::new(Effect::Noop),
                },
            ])),
        ],
    )
}

/// Towashi — the modified trample and draw; chaos modifies three.
pub fn towashi() -> CardDefinition {
    let modified = || R::Creature.and(R::ControlledByYou).and(R::IsModified);
    let draws = |kind| {
        st(
            "Modified creatures you control have \"Whenever this creature deals combat damage to a player or planeswalker, draw a card.\"",
            StaticEffect::GrantTriggeredAbility {
                filter: modified(),
                ability: Box::new(when(
                    kind,
                    EventScope::SelfSource,
                    Effect::Draw { who: Selector::You, amount: Value::ONE },
                )),
            },
        )
    };
    plane(
        "Towashi",
        vec![
            all_have("Modified creatures you control have trample.", modified(), Keyword::Trample),
            draws(EventKind::DealsCombatDamageToPlayer),
            draws(EventKind::DealsCombatDamageToPlaneswalker),
        ],
        vec![chaos(Effect::DistributeCounters {
            total: Value::Const(3),
            counter: CounterType::PlusOnePlusOne,
            filter: R::Creature.and(R::ControlledByYou),
            max_targets: 3,
        })],
    )
}

/// Turri Island — creatures cost {2} less; chaos finds more.
pub fn turri_island() -> CardDefinition {
    plane(
        "Turri Island",
        vec![st(
            "Creature spells cost {2} less to cast.",
            StaticEffect::AllPlayersCostReduction { filter: R::Creature, amount: 2 },
        )],
        vec![chaos(Effect::RevealTopTakeMatchingRestToGraveyard {
            who: PlayerRef::You,
            count: Value::Const(3),
            filter: R::Creature,
        })],
    )
}

/// Unyaro — whoever arrives sends every creature away until the next planeswalk.
pub fn unyaro() -> CardDefinition {
    let knight =
        token("Knight", 2, 2, vec![Color::White, Color::Blue], vec![CreatureType::Knight], vec![Keyword::Vigilance]);
    let all = || Selector::EachPermanent(R::Creature);
    plane(
        "Unyaro",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::ActivePlayer)
                    .with_filter(Predicate::PlaneswalkedToSourceThisTurn),
                effect: Effect::Seq(vec![
                    Effect::Untap { what: all(), up_to: None },
                    Effect::PhaseOut { what: all(), until_source_leaves: true },
                ]),
            },
            chaos(make(Value::Const(2), knight)),
        ],
    )
}

/// Valor's Reach — pairs strike twice; chaos fights another round.
pub fn valors_reach() -> CardDefinition {
    let pair = Predicate::All(vec![
        Predicate::AttackedWithCountAtLeast { who: PlayerRef::You, at_least: 2 },
        Predicate::Not(Box::new(Predicate::AttackedWithCountAtLeast { who: PlayerRef::You, at_least: 3 })),
    ]);
    let slot = |slot| Effect::Untap {
        what: Selector::TargetFiltered { slot, filter: R::Creature.and(R::ControlledByOpponent.negate()) },
        up_to: None,
    };
    plane(
        "Valor's Reach",
        vec![],
        vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::YouAttack, EventScope::YourControl).with_filter(pair),
                effect: Effect::GrantKeyword {
                    what: Selector::EachPermanent(R::Creature.and(R::IsAttacking)),
                    keyword: Keyword::DoubleStrike,
                    duration: Duration::EndOfTurn,
                },
            },
            chaos(Effect::Seq(vec![
                Effect::OptionalTargets { min: 0, body: Box::new(Effect::Seq(vec![slot(0), slot(1)])) },
                Effect::If {
                    cond: Predicate::Any(vec![
                        Predicate::CurrentStepIs(TurnStep::PreCombatMain),
                        Predicate::CurrentStepIs(TurnStep::PostCombatMain),
                    ]),
                    then: Box::new(Effect::AdditionalCombatPhaseAfterMain { count: Value::ONE }),
                    else_: Box::new(Effect::Noop),
                },
            ])),
        ],
    )
}

