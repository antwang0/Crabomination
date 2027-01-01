//! Archenemy (ARC) — scheme cards for the CR 904 variant. Schemes live face
//! down in the archenemy's scheme deck and are set in motion off the top at
//! the start of each of their precombat main phases. Tests in
//! `classic_sets/arc`.

use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope, EventSpec, Keyword,
    Predicate, SelectionRequirement as R, StaticAbility, Subtypes, Supertype, TokenDefinition,
    TriggeredAbility,
};
use crate::effect::shortcut::target_filtered;
use crate::effect::{Duration, Effect, PlayerRef, Selector, StaticEffect, Value, ZoneDest};
use crate::mana::{Color, b, cost};
use crate::game::types::TurnStep;

/// A scheme shell: the card type plus the "when you set this scheme in
/// motion" trigger every non-ongoing scheme is built around.
fn scheme(name: &'static str, on_set_in_motion: Effect) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Scheme],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SetInMotion, EventScope::SelfSource),
            effect: on_set_in_motion,
        }],
        ..Default::default()
    }
}

/// An ongoing scheme: statics that function from the command zone plus the
/// trigger that abandons it (CR 904.11).
fn ongoing_scheme(
    name: &'static str,
    statics: Vec<StaticAbility>,
    abandon: TriggeredAbility,
) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Scheme],
        supertypes: vec![Supertype::Ongoing],
        static_abilities: statics,
        triggered_abilities: vec![abandon],
        ..Default::default()
    }
}

fn token(
    name: &str,
    p: i32,
    t: i32,
    colors: Vec<Color>,
    types: Vec<CreatureType>,
    keywords: Vec<Keyword>,
) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        colors,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        keywords,
        ..Default::default()
    }
}

/// I Delight in Your Convulsions — each opponent loses 3 life; you gain the
/// life lost this way.
pub fn i_delight_in_your_convulsions() -> CardDefinition {
    scheme("I Delight in Your Convulsions", crate::effect::shortcut::drain_life_lost(Value::Const(3)))
}

/// Delight in the Hunt — a 3/3 Horror plus a fog for your board.
pub fn delight_in_the_hunt() -> CardDefinition {
    scheme(
        "Delight in the Hunt",
        Effect::Seq(vec![
            Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::ONE,
                definition: std::sync::Arc::new(token(
                    "Horror",
                    3,
                    3,
                    vec![Color::Black],
                    vec![CreatureType::Horror],
                    vec![],
                )),
            },
            Effect::PreventAllDamageThisTurn {
                target: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                redirect_to: None,
            },
        ]),
    )
}

/// Evil Comes to Fruition — seven Plants, or seven Elementals off ten lands.
pub fn evil_comes_to_fruition() -> CardDefinition {
    scheme(
        "Evil Comes to Fruition",
        Effect::If {
            cond: Predicate::ValueAtLeast(
                Value::PermanentCountControlledByMatching(PlayerRef::You, R::Land),
                Value::Const(10),
            ),
            then: Box::new(Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::Const(7),
                definition: std::sync::Arc::new(token(
                    "Elemental",
                    3,
                    3,
                    vec![Color::Green],
                    vec![CreatureType::Elemental],
                    vec![],
                )),
            }),
            else_: Box::new(Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::Const(7),
                definition: std::sync::Arc::new(token(
                    "Plant",
                    0,
                    1,
                    vec![Color::Green],
                    vec![CreatureType::Plant],
                    vec![],
                )),
            }),
        },
    )
}

/// Kneel Before My Legions — a Scarecrow, or a team pump.
pub fn kneel_before_my_legions() -> CardDefinition {
    scheme(
        "Kneel Before My Legions",
        Effect::ChooseMode(vec![
            Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::ONE,
                definition: std::sync::Arc::new(TokenDefinition {
                    name: "Scarecrow".into(),
                    power: 4,
                    toughness: 4,
                    card_types: vec![CardType::Artifact, CardType::Creature],
                    subtypes: Subtypes {
                        creature_types: vec![CreatureType::Scarecrow],
                        ..Default::default()
                    },
                    keywords: vec![Keyword::Vigilance],
                    ..Default::default()
                }),
            },
            Effect::Seq(vec![
                Effect::PumpPT {
                    what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    power: Value::Const(3),
                    toughness: Value::Const(3),
                    duration: Duration::EndOfTurn,
                },
                Effect::GrantKeyword {
                    what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    keyword: Keyword::Vigilance,
                    duration: Duration::EndOfTurn,
                },
                Effect::GrantKeyword {
                    what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    keyword: Keyword::Trample,
                    duration: Duration::EndOfTurn,
                },
            ]),
        ]),
    )
}

/// All in Good Time — an extra turn off the scheme deck.
pub fn all_in_good_time() -> CardDefinition {
    scheme(
        "All in Good Time",
        Effect::Seq(vec![
            Effect::TakeExtraTurn { who: PlayerRef::You, count: Value::ONE },
            Effect::NoSchemesDuringExtraTurn { who: PlayerRef::You },
        ]),
    )
}

/// Embrace My Diabolical Vision — everyone reshuffles; you draw seven and they
/// draw four.
pub fn embrace_my_diabolical_vision() -> CardDefinition {
    scheme(
        "Embrace My Diabolical Vision",
        Effect::Seq(vec![
            Effect::ShuffleHandAndGraveyardIntoLibrary { who: PlayerRef::EachPlayer },
            Effect::Draw { who: Selector::You, amount: Value::Const(7) },
            Effect::Draw {
                who: Selector::Player(PlayerRef::EachOtherPlayer),
                amount: Value::Const(4),
            },
        ]),
    )
}

/// Fear My Authority — an ongoing anthem you keep paying for.
pub fn fear_my_authority() -> CardDefinition {
    ongoing_scheme(
        "Fear My Authority",
        vec![StaticAbility {
            description: "Creatures you control get +2/+2 and have fear.",
            effect: StaticEffect::AnthemForFilter {
                filter: R::Creature.and(R::ControlledByYou),
                power: 2,
                toughness: 2,
                keywords: vec![Keyword::Fear],
                opponents: false,
                all_players: false,
                only_your_turn: false,
                scale_by_counters_on_self: None,
            },
        }],
        TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::Punisher {
                chooser: Selector::You,
                options: vec![
                    Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                    Effect::LoseLife { who: Selector::You, amount: Value::Const(3) },
                ],
                otherwise: Box::new(Effect::AbandonThisScheme),
            },
        },
    )
}

/// I Bask in Your Silent Awe — an ongoing spell lock that lapses when your
/// opponents stop casting.
pub fn i_bask_in_your_silent_awe() -> CardDefinition {
    ongoing_scheme(
        "I Bask in Your Silent Awe",
        vec![StaticAbility {
            description: "Each opponent can't cast more than one spell each turn.",
            effect: StaticEffect::OpponentsOneSpellPerTurn,
        }],
        TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl)
                .with_filter(Predicate::Not(Box::new(Predicate::OpponentCastSpellSinceYourTurn { who: PlayerRef::You }))),
            effect: Effect::AbandonThisScheme,
        },
    )
}

/// `count` creature tokens for you.
fn make(count: i32, definition: TokenDefinition) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::Const(count),
        definition: std::sync::Arc::new(definition),
    }
}

/// "If you control six or more lands".
fn six_lands() -> Predicate {
    Predicate::ValueAtLeast(
        Value::PermanentCountControlledByMatching(PlayerRef::You, R::Land),
        Value::Const(6),
    )
}

/// Each opponent sacrifices `count` permanents that match `filter`.
fn opponents_sacrifice(count: i32, filter: R) -> Effect {
    Effect::Sacrifice {
        who: Selector::Player(PlayerRef::EachOpponent),
        count: Value::Const(count),
        filter,
    }
}

/// Behold the Power of Destruction — one opponent's board is gone, lands aside.
pub fn behold_the_power_of_destruction() -> CardDefinition {
    scheme(
        "Behold the Power of Destruction",
        Effect::TargetPlayerThen {
            filter: R::OpponentPlayer,
            then: Box::new(Effect::Destroy {
                what: Selector::ControlledBy {
                    who: PlayerRef::Target(0),
                    filter: R::Permanent.and(R::Nonland),
                },
            }),
        },
    )
}

/// Drench the Soil in Their Blood — a second combat, with everyone on guard.
pub fn drench_the_soil_in_their_blood() -> CardDefinition {
    scheme(
        "Drench the Soil in Their Blood",
        Effect::Seq(vec![
            Effect::AdditionalCombatPhaseAfterMain { count: Value::ONE },
            Effect::GrantKeyword {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                keyword: Keyword::Vigilance,
                duration: Duration::EndOfTurn,
            },
        ]),
    )
}

/// Introductions Are in Order — find a creature, or put one onto the table.
pub fn introductions_are_in_order() -> CardDefinition {
    scheme(
        "Introductions Are in Order",
        Effect::ChooseMode(vec![
            Effect::Search {
                who: PlayerRef::You,
                filter: R::Creature,
                to: ZoneDest::Hand(PlayerRef::You),
            },
            Effect::PutFromHandOntoBattlefield {
                who: PlayerRef::You,
                filter: R::Creature,
                count: Value::ONE,
                tapped: false,
                haste: false,
                sacrifice_eot: false,
                return_eot: false,
                then: None,
            },
        ]),
    )
}

/// Know Naught but Fire — a point for every card each opponent holds.
pub fn know_naught_but_fire() -> CardDefinition {
    scheme(
        "Know Naught but Fire",
        Effect::ForEachOpponent {
            body: Box::new(Effect::DealDamage {
                to: Selector::TriggerSource,
                amount: Value::HandSizeOf(PlayerRef::Triggerer),
            }),
        },
    )
}

/// Look Skyward and Despair — a 5/5 Dragon.
pub fn look_skyward_and_despair() -> CardDefinition {
    let dragon =
        token("Dragon", 5, 5, vec![Color::Red], vec![CreatureType::Dragon], vec![Keyword::Flying]);
    scheme("Look Skyward and Despair", make(1, dragon))
}

/// Choose Your Demise — a face-up pile and a face-down one off your top four; an opponent hands you one.
pub fn choose_your_demise() -> CardDefinition {
    scheme(
        "Choose Your Demise",
        Effect::FactOrFiction { count: Value::Const(4), to_bottom: true, you_split: true, face_down: true },
    )
}

/// Every Hope Shall Vanish — a nonland card out of each opponent's hand.
pub fn every_hope_shall_vanish() -> CardDefinition {
    scheme(
        "Every Hope Shall Vanish",
        Effect::ForEachOpponent {
            body: Box::new(Effect::DiscardChosen {
                from: Selector::Player(PlayerRef::Triggerer),
                count: Value::ONE,
                filter: R::Nonland,
            }),
        },
    )
}

/// Make Yourself Useful — kill a creature for its toughness in life.
pub fn make_yourself_useful() -> CardDefinition {
    scheme(
        "Make Yourself Useful",
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature.and(R::ControlledByOpponent)),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::ToughnessOf(std::sync::Arc::new(Selector::Target(0))),
            },
        ]),
    )
}

/// My Genius Knows No Bounds — X mana for X life and X cards.
pub fn my_genius_knows_no_bounds() -> CardDefinition {
    scheme(
        "My Genius Knows No Bounds",
        Effect::MayPayX {
            description: "Pay {X} to gain X life and draw X cards".into(),
            body: Box::new(Effect::Seq(vec![
                Effect::GainLife { who: Selector::You, amount: Value::XFromCost },
                Effect::Draw { who: Selector::You, amount: Value::XFromCost },
            ])),
        },
    )
}

/// My Wealth Will Bury You — a Treasure for each of their artifacts and
/// enchantments, and at least four.
pub fn my_wealth_will_bury_you() -> CardDefinition {
    let theirs = R::Artifact.or(R::Enchantment).and(R::ControlledByOpponent);
    scheme(
        "My Wealth Will Bury You",
        Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::Max(
                std::sync::Arc::new(Value::count(Selector::EachPermanent(theirs))),
                std::sync::Arc::new(Value::Const(4)),
            ),
            definition: std::sync::Arc::new(crabomination_base::tokens::treasure_token()),
        },
    )
}

/// No One Will Hear Your Cries — each opponent keeps one creature.
pub fn no_one_will_hear_your_cries() -> CardDefinition {
    scheme(
        "No One Will Hear Your Cries",
        Effect::SacrificeAllButN {
            who: Selector::Player(PlayerRef::EachOpponent),
            keep: Value::ONE,
            filter: R::Creature,
        },
    )
}

/// Pay Tribute to Me — a creature from each opponent, two off six lands.
pub fn pay_tribute_to_me() -> CardDefinition {
    scheme(
        "Pay Tribute to Me",
        Effect::Seq(vec![
            opponents_sacrifice(1, R::Creature),
            Effect::If {
                cond: six_lands(),
                then: Box::new(opponents_sacrifice(1, R::Creature)),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Realms Befitting My Majesty — two basics onto the battlefield.
pub fn realms_befitting_my_majesty() -> CardDefinition {
    scheme(
        "Realms Befitting My Majesty",
        Effect::SearchUpToN {
            who: PlayerRef::You,
            filter: R::IsBasicLand,
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
            count: Value::Const(2),
        },
    )
}

/// Roots of All Evil — five Saprolings.
pub fn roots_of_all_evil() -> CardDefinition {
    let saproling =
        token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling], vec![]);
    scheme("Roots of All Evil", make(5, saproling))
}

/// Rot Like the Scum You Are — an Ooze as big as all their lands.
pub fn rot_like_the_scum_you_are() -> CardDefinition {
    let ooze = token("Ooze", 2, 2, vec![Color::Green], vec![CreatureType::Ooze], vec![]);
    scheme(
        "Rot Like the Scum You Are",
        Effect::Seq(vec![
            make(1, ooze),
            Effect::AddCounter {
                what: Selector::LastCreatedToken,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::count(Selector::EachPermanent(
                    R::Land.and(R::ControlledByOpponent),
                )),
            },
        ]),
    )
}

/// The Iron Guardian Stirs — a 4/6 Golem.
pub fn the_iron_guardian_stirs() -> CardDefinition {
    let golem = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Golem", 4, 6, vec![], vec![CreatureType::Golem], vec![])
    };
    scheme("The Iron Guardian Stirs", make(1, golem))
}

/// The Mighty Will Fall — seven off whoever stands tallest.
pub fn the_mighty_will_fall() -> CardDefinition {
    scheme(
        "The Mighty Will Fall",
        Effect::ChooseOpponentWithMostLifeThen {
            then: Box::new(Effect::LoseLife {
                who: Selector::Player(PlayerRef::ChosenPlayerOfSource),
                amount: Value::Const(7),
            }),
        },
    )
}

/// There Is No Refuge — three damage to a creature, and a Horror.
pub fn there_is_no_refuge() -> CardDefinition {
    let horror = token("Horror", 3, 3, vec![Color::Black], vec![CreatureType::Horror], vec![]);
    scheme(
        "There Is No Refuge",
        Effect::Seq(vec![
            Effect::ApplyToTargets {
                max_targets: 1,
                min_targets: 0,
                filter: R::Creature,
                effect: Box::new(Effect::DealDamage {
                    to: Selector::Target(0),
                    amount: Value::Const(3),
                }),
            },
            make(1, horror),
        ]),
    )
}

/// This World Belongs to Me — two cards and a land drop.
pub fn this_world_belongs_to_me() -> CardDefinition {
    scheme(
        "This World Belongs to Me",
        Effect::Seq(vec![
            Effect::Draw { who: Selector::You, amount: Value::Const(2) },
            Effect::GrantExtraLandPlay { who: PlayerRef::You, count: Value::ONE },
        ]),
    )
}

/// Tooth, Claw, and Tail — up to three permanents destroyed.
pub fn tooth_claw_and_tail() -> CardDefinition {
    scheme(
        "Tooth, Claw, and Tail",
        Effect::ApplyToTargets {
            max_targets: 3,
            min_targets: 0,
            filter: R::Permanent.and(R::Nonland),
            effect: Box::new(Effect::Destroy { what: Selector::Target(0) }),
        },
    )
}

/// What's Yours Is Now Mine — a creature, for good.
pub fn whats_yours_is_now_mine() -> CardDefinition {
    scheme(
        "What's Yours Is Now Mine",
        Effect::Seq(vec![
            Effect::GainControl {
                what: target_filtered(R::Creature.and(R::ControlledByOpponent)),
                to: None,
                duration: Duration::Permanent,
            },
            Effect::Untap { what: Selector::Target(0), up_to: None },
        ]),
    )
}

/// You Are Unworthy of Mercy — a permanent from each opponent, three off six
/// lands.
pub fn you_are_unworthy_of_mercy() -> CardDefinition {
    let nonland = || R::Permanent.and(R::Nonland);
    scheme(
        "You Are Unworthy of Mercy",
        Effect::If {
            cond: six_lands(),
            then: Box::new(opponents_sacrifice(3, nonland())),
            else_: Box::new(opponents_sacrifice(1, nonland())),
        },
    )
}

/// Every scheme there is here, for a table's scheme deck.
pub fn schemes() -> Vec<CardDefinition> {
    vec![
        i_delight_in_your_convulsions(),
        delight_in_the_hunt(),
        evil_comes_to_fruition(),
        kneel_before_my_legions(),
        all_in_good_time(),
        embrace_my_diabolical_vision(),
        fear_my_authority(),
        i_bask_in_your_silent_awe(),
        behold_the_power_of_destruction(),
        drench_the_soil_in_their_blood(),
        introductions_are_in_order(),
        know_naught_but_fire(),
        look_skyward_and_despair(),
        choose_your_demise(),
        every_hope_shall_vanish(),
        make_yourself_useful(),
        my_genius_knows_no_bounds(),
        my_wealth_will_bury_you(),
        no_one_will_hear_your_cries(),
        pay_tribute_to_me(),
        realms_befitting_my_majesty(),
        roots_of_all_evil(),
        rot_like_the_scum_you_are(),
        the_iron_guardian_stirs(),
        the_mighty_will_fall(),
        there_is_no_refuge(),
        this_world_belongs_to_me(),
        tooth_claw_and_tail(),
        whats_yours_is_now_mine(),
        you_are_unworthy_of_mercy(),
    ]
}

/// The Archenemy's Charm — {B}{B}{B} instant. One of three schemes, set in motion.
pub fn the_archenemys_charm() -> CardDefinition {
    let set = |d: CardDefinition| d.triggered_abilities[0].effect.clone();
    CardDefinition {
        name: "The Archenemy's Charm",
        cost: cost(&[b(), b(), b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::ChooseMode(vec![
            set(choose_your_demise()),
            set(every_hope_shall_vanish()),
            set(make_yourself_useful()),
        ]),
        ..Default::default()
    }
}
