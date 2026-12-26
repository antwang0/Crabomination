//! Planechase Anthology (OPCA) — the planes and phenomena `ohop` doesn't have.
//! Tests in `recent_b/planes`.

use std::sync::Arc;

use super::ohop::{all_have, arrival, chaos, grow, make, phenomenon, plane, token, upkeep, your_creatures};
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope, EventSpec, Keyword,
    LandType, Predicate, SelectionRequirement as R, StateTriggeredAbility, StaticAbility, TriggeredAbility, Zone,
};
use crate::effect::shortcut::{exalted, target_any, target_filtered};
use crate::effect::{
    Duration, Effect, ExtraManaKind, KeywordAct, LibraryPosition, ManaPayload, PlanarAct, PlayerRef,
    Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::Color;

pub(super) fn st(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

/// The plane's statics are everybody's.
pub(super) fn for_everyone() -> StaticAbility {
    st("Each player has these.", StaticEffect::EachPlayerHasThese)
}

/// "Whenever [event], [effect]" for `scope`.
pub(super) fn when(kind: EventKind, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(kind, scope), effect }
}

/// [`when`] whose subject is a `filter`.
pub(super) fn when_a(kind: EventKind, scope: EventScope, filter: R, effect: Effect) -> TriggeredAbility {
    let filter = Predicate::EntityMatches { what: Selector::TriggerSource, filter };
    TriggeredAbility { event: EventSpec::new(kind, scope).with_filter(filter), effect }
}

/// "When you planeswalk away from this, …"
pub(super) fn farewell(effect: Effect) -> TriggeredAbility {
    when(EventKind::PlaneswalkedAwayFrom, EventScope::SelfSource, effect)
}

/// "When you planeswalk here and at the beginning of your upkeep, …"
pub(super) fn arrival_and_upkeep(effect: Effect) -> [TriggeredAbility; 2] {
    [arrival(effect.clone()), upkeep(effect)]
}

pub(super) fn at_your(step: TurnStep, effect: Effect) -> TriggeredAbility {
    when(EventKind::StepBegins(step), EventScope::ActivePlayer, effect)
}

pub(super) fn subject_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(Selector::TriggerSource))
}

pub(super) fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo { description: description.into(), body: Box::new(body) }
}

pub(super) fn instant_or_sorcery() -> R {
    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))
}

pub(super) fn counters_here(kind: CounterType) -> Value {
    Value::CountersOn { what: Arc::new(Selector::This), kind }
}

pub(super) fn mark(kind: CounterType) -> Effect {
    Effect::AddCounter { what: Selector::This, kind, amount: Value::ONE }
}

pub(super) fn onto_battlefield(controller: PlayerRef) -> ZoneDest {
    ZoneDest::Battlefield { controller, tapped: false }
}

pub(super) fn colored(colors: &[Color]) -> R {
    colors.iter().map(|c| R::HasColor(*c)).reduce(R::or).expect("a color")
}

/// Agyrem — the dead come back at the next end step, white ones to the
/// battlefield; chaos keeps everyone off you.
pub fn agyrem() -> CardDefinition {
    let back = |to| Effect::AtNextEndStep {
        body: Box::new(Effect::Move {
            what: Selector::MatchingAmong { inner: Arc::new(Selector::TriggerSource), filter: R::InGraveyard },
            to,
        }),
    };
    let white = || R::HasColor(Color::White);
    plane(
        "Agyrem",
        vec![],
        vec![
            when_a(EventKind::CreatureDied, EventScope::AnyPlayer, white(), back(onto_battlefield(PlayerRef::OwnerOfMoved))),
            when_a(
                EventKind::CreatureDied,
                EventScope::AnyPlayer,
                white().negate(),
                back(ZoneDest::Hand(PlayerRef::OwnerOfMoved)),
            ),
            chaos(Effect::Planar(PlanarAct::NoAttacksOnYou)),
        ],
    )
}

/// Akoum — enchantments at instant speed; chaos destroys a creature without one.
pub fn akoum() -> CardDefinition {
    plane(
        "Akoum",
        vec![st(
            "Players may cast enchantment spells as though they had flash.",
            StaticEffect::AnyPlayerSpellsHaveFlash { filter: R::Enchantment },
        )],
        vec![chaos(Effect::Destroy { what: target_filtered(R::Creature.and(R::IsEnchanted.negate())) })],
    )
}

/// Aretopolis — a scroll and that much life each turn, until the tenth.
pub fn aretopolis() -> CardDefinition {
    let scroll = || mark(CounterType::Scroll);
    let life = || Effect::GainLife { who: Selector::You, amount: counters_here(CounterType::Scroll) };
    let [here, each_turn] = arrival_and_upkeep(Effect::Seq(vec![scroll(), life()]));
    CardDefinition {
        state_trigger: Some(StateTriggeredAbility {
            condition: Predicate::ValueAtLeast(counters_here(CounterType::Scroll), Value::Const(10)),
            effect: Effect::Planeswalk { who: PlayerRef::You },
        }),
        ..plane(
            "Aretopolis",
            vec![],
            vec![
                here,
                each_turn,
                chaos(Effect::Seq(vec![
                    scroll(),
                    Effect::Draw { who: Selector::You, amount: counters_here(CounterType::Scroll) },
                ])),
            ],
        )
    }
}

/// Astral Arena — single combat.
pub fn astral_arena() -> CardDefinition {
    plane(
        "Astral Arena",
        vec![
            st("No more than one creature can attack each combat.", StaticEffect::MaxAttackersPerCombat(1)),
            st("No more than one creature can block each combat.", StaticEffect::MaxBlockersPerCombat(1)),
        ],
        vec![chaos(Effect::DealDamage { to: Selector::EachPermanent(R::Creature), amount: Value::Const(2) })],
    )
}

/// Bant — everything is exalted; chaos makes one creature divine.
pub fn bant() -> CardDefinition {
    let divine = R::Creature.and(colored(&[Color::Green, Color::White, Color::Blue]));
    plane(
        "Bant",
        vec![st(
            "All creatures have exalted.",
            StaticEffect::GrantTriggeredAbility { filter: R::Creature, ability: Box::new(exalted()) },
        )],
        vec![chaos(Effect::Seq(vec![
            Effect::AddCounter { what: target_filtered(divine), kind: CounterType::Divinity, amount: Value::ONE },
            Effect::GrantKeyword {
                what: Selector::Target(0),
                keyword: Keyword::Indestructible,
                duration: Duration::WhileHasCounter(CounterType::Divinity),
            },
        ]))],
    )
}

/// Celestine Reef — only fliers and islandwalkers attack; chaos keeps you in the game.
pub fn celestine_reef() -> CardDefinition {
    let stuck = R::Creature
        .and(R::HasKeyword(Keyword::Flying).negate())
        .and(R::HasKeyword(Keyword::Landwalk(LandType::Island)).negate());
    plane(
        "Celestine Reef",
        vec![all_have("Creatures without flying or islandwalk can't attack.", stuck, Keyword::CantAttack)],
        vec![chaos(Effect::Planar(PlanarAct::CantLose))],
    )
}

/// Cliffside Market — trade life totals, or permanents.
pub fn cliffside_market() -> CardDefinition {
    let trade = may(
        "Exchange life totals with target player?",
        Effect::ExchangeLifeTotals { a: Selector::You, b: target_filtered(R::Player) },
    );
    let [here, each_turn] = arrival_and_upkeep(trade);
    let other = R::Permanent.and(R::SharesCardTypeWithTargetSlot(0)).and(R::OtherThanTargetSlot(0));
    plane(
        "Cliffside Market",
        vec![],
        vec![
            here,
            each_turn,
            chaos(Effect::ExchangeControl {
                a: target_filtered(R::Permanent),
                b: Selector::TargetFiltered { slot: 1, filter: other },
            }),
        ],
    )
}

/// Edge of Malacol — your creatures grow instead of untapping.
pub fn edge_of_malacol() -> CardDefinition {
    plane(
        "Edge of Malacol",
        vec![st(
            "If a creature you control would untap during your untap step, put two +1/+1 counters on it instead.",
            StaticEffect::CountersInsteadOfUntapping { n: 2 },
        )],
        vec![chaos(Effect::Untap { what: your_creatures(), up_to: None })],
    )
}

/// Eloren Wilds — every permanent makes one more; chaos silences a player.
pub fn eloren_wilds() -> CardDefinition {
    plane(
        "Eloren Wilds",
        vec![st(
            "Whenever a player taps a permanent for mana, that player adds one mana of any type that permanent produced.",
            StaticEffect::ExtraManaOnLandTap {
                enchanted_only: false,
                filter: R::Permanent,
                extra: ExtraManaKind::MirrorAnyPermanent,
                while_monarch: false,
            },
        )],
        vec![chaos(Effect::Planar(PlanarAct::Silence { who: PlayerRef::Target(0) }))],
    )
}

/// Feeding Grounds — red and green come cheaper; chaos feeds a creature its mana value.
pub fn feeding_grounds() -> CardDefinition {
    let less = |description, color| {
        st(description, StaticEffect::AllPlayersCostReduction { filter: R::HasColor(color), amount: 1 })
    };
    plane(
        "Feeding Grounds",
        vec![
            less("Red spells cost {1} less to cast.", Color::Red),
            less("Green spells cost {1} less to cast.", Color::Green),
        ],
        vec![chaos(Effect::AddCounter {
            what: target_filtered(R::Creature),
            kind: CounterType::PlusOnePlusOne,
            amount: Value::ManaValueOf(Arc::new(Selector::Target(0))),
        })],
    )
}

/// Furnace Layer — somebody at random discards, and burns for a land.
pub fn furnace_layer() -> CardDefinition {
    let lost_a_land = Predicate::All(vec![
        Predicate::DiscardedThisEffect { who: PlayerRef::You },
        Predicate::Not(Box::new(Predicate::DiscardedNonlandThisEffect { who: PlayerRef::You })),
    ]);
    let [here, each_turn] = arrival_and_upkeep(Effect::EachPlayerDoes {
        who: PlayerRef::RandomPlayer,
        body: Box::new(Effect::Seq(vec![
            Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
            Effect::If {
                cond: lost_a_land,
                then: Box::new(Effect::LoseLife { who: Selector::You, amount: Value::Const(3) }),
                else_: Box::new(Effect::Noop),
            },
        ])),
    });
    plane(
        "Furnace Layer",
        vec![],
        vec![
            here,
            each_turn,
            chaos(may(
                "Destroy target nonland permanent?",
                Effect::Destroy { what: target_filtered(R::Permanent.and(R::Nonland)) },
            )),
        ],
    )
}

/// Glen Elendra — a creature that connected is worth one of theirs.
pub fn glen_elendra() -> CardDefinition {
    plane(
        "Glen Elendra",
        vec![],
        vec![
            at_your(
                TurnStep::EndCombat,
                may(
                    "Exchange control of the two creatures?",
                    Effect::ExchangeControl {
                        a: target_filtered(R::Creature.and(R::ControlledByYou).and(R::CombatDamagedAPlayerThisTurn)),
                        b: Selector::TargetFiltered {
                            slot: 1,
                            filter: R::Creature.and(R::ControlledByOpponent).and(R::ControllerCombatDamagedByTargetSlot(0)),
                        },
                    },
                ),
            ),
            chaos(Effect::GainControl {
                what: target_filtered(R::Creature.and(R::OwnedByYou)),
                to: None,
                duration: Duration::Permanent,
            }),
        ],
    )
}

/// Grand Ossuary — the dead leave their power behind; chaos turns everyone's
/// board into Saprolings, then moves on.
pub fn grand_ossuary() -> CardDefinition {
    let saproling = token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling], vec![]);
    plane(
        "Grand Ossuary",
        vec![],
        vec![
            when(
                EventKind::CreatureDied,
                EventScope::AnyPlayer,
                Effect::EachPlayerDoes {
                    who: subject_controller(),
                    body: Box::new(Effect::DistributeCountersAmong {
                        what: your_creatures(),
                        total: Value::PowerOf(Arc::new(Selector::TriggerSource)),
                        counter: CounterType::PlusOnePlusOne,
                    }),
                },
            ),
            chaos(Effect::Seq(vec![
                Effect::EachPlayerDoes {
                    who: PlayerRef::EachPlayer,
                    body: Box::new(Effect::WithX {
                        x: Value::TotalPowerControlled,
                        body: Box::new(Effect::Seq(vec![
                            Effect::Exile { what: your_creatures() },
                            make(Value::XFromCost, saproling),
                        ])),
                    }),
                },
                Effect::Planeswalk { who: PlayerRef::You },
            ])),
        ],
    )
}

/// Grixis — unearth for every blue, black or red creature card; chaos takes one from any graveyard.
pub fn grixis() -> CardDefinition {
    let undying = R::Creature.and(colored(&[Color::Blue, Color::Black, Color::Red]));
    plane(
        "Grixis",
        vec![st(
            "Blue, black, and/or red creature cards in your graveyard have unearth. The unearth cost is equal to the card's mana cost.",
            StaticEffect::GraveyardCardsHaveUnearthAtManaCost { filter: undying },
        )],
        vec![chaos(Effect::Move {
            what: target_filtered(R::Creature.and(R::InGraveyard)),
            to: onto_battlefield(PlayerRef::You),
        })],
    )
}

/// Horizon Boughs — everything untaps on every turn; chaos finds three basics.
pub fn horizon_boughs() -> CardDefinition {
    plane(
        "Horizon Boughs",
        vec![
            st("All permanents untap during each player's untap step.", StaticEffect::UntapAllYoursEachUntapStep),
            for_everyone(),
        ],
        vec![chaos(may(
            "Search your library for up to three basic land cards?",
            Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::IsBasicLand,
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                count: Value::Const(3),
            },
        ))],
    )
}

/// Immersturm — every creature may arrive swinging at anything; chaos flickers one.
pub fn immersturm() -> CardDefinition {
    plane(
        "Immersturm",
        vec![],
        vec![
            when_a(
                EventKind::EntersBattlefield,
                EventScope::AnyPlayer,
                R::Creature,
                Effect::MayDoBy {
                    who: subject_controller(),
                    description: "Have that creature deal damage equal to its power to any target?".into(),
                    body: Box::new(Effect::DealDamageEqualToPower { source: Selector::TriggerSource, target: target_any() }),
                },
            ),
            chaos(Effect::Seq(vec![
                Effect::Exile { what: target_filtered(R::Creature) },
                Effect::Move { what: Selector::Target(0), to: onto_battlefield(PlayerRef::OwnerOfMoved) },
            ])),
        ],
    )
}

/// Interplanar Tunnel — pick the next plane out of five.
pub fn interplanar_tunnel() -> CardDefinition {
    phenomenon("Interplanar Tunnel", Effect::Planar(PlanarAct::KeepOneOfFive))
}

/// Izzet Steam Maze — every instant and sorcery twice; chaos makes yours cheap.
pub fn izzet_steam_maze() -> CardDefinition {
    plane(
        "Izzet Steam Maze",
        vec![],
        vec![
            when_a(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                instant_or_sorcery(),
                Effect::EachPlayerDoes {
                    who: subject_controller(),
                    body: Box::new(Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: Value::ONE }),
                },
            ),
            chaos(Effect::SpellsCostLessThisTurn { filter: instant_or_sorcery(), amount: 3 }),
        ],
    )
}

/// Kessig — only Werewolves draw blood; chaos makes yours Werewolves.
pub fn kessig() -> CardDefinition {
    plane(
        "Kessig",
        vec![st(
            "Prevent all combat damage that would be dealt by non-Werewolf creatures.",
            StaticEffect::PreventAllCombatDamageByMatching {
                filter: R::Creature.and(R::HasCreatureType(CreatureType::Werewolf).negate()),
            },
        )],
        vec![chaos(Effect::Seq(vec![
            grow(your_creatures(), Value::Const(2), Value::Const(2), Some(Keyword::Trample)),
            Effect::AddCreatureTypes {
                what: your_creatures(),
                creature_types: vec![CreatureType::Werewolf],
                duration: Duration::EndOfTurn,
            },
        ]))],
    )
}

/// Kilnspire District — more red mana every turn; chaos spends it.
pub fn kilnspire_district() -> CardDefinition {
    let stoke = || {
        Effect::Seq(vec![
            mark(CounterType::Charge),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::OfColor(Color::Red, counters_here(CounterType::Charge)),
            },
        ])
    };
    plane(
        "Kilnspire District",
        vec![],
        vec![
            arrival(stoke()),
            at_your(TurnStep::PreCombatMain, stoke()),
            chaos(Effect::MayPayX {
                description: "Pay {X} to deal X damage to any target?".into(),
                body: Box::new(Effect::DealDamage { to: target_any(), amount: Value::XFromCost }),
            }),
        ],
    )
}

/// Lair of the Ashen Idol — a creature a turn, or you leave; chaos hands out Zombies.
pub fn lair_of_the_ashen_idol() -> CardDefinition {
    let zombie = token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie], vec![]);
    plane(
        "Lair of the Ashen Idol",
        vec![],
        vec![
            upkeep(Effect::If {
                cond: Predicate::SelectorCountAtLeast { sel: your_creatures(), n: Value::ONE },
                then: Box::new(Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: R::Creature }),
                else_: Box::new(Effect::Planeswalk { who: PlayerRef::You }),
            }),
            chaos(Effect::ApplyToTargets {
                max_targets: 8,
                min_targets: 0,
                filter: R::Player,
                effect: Box::new(Effect::CreateToken {
                    who: PlayerRef::Target(0),
                    count: Value::ONE,
                    definition: Arc::new(zombie),
                }),
            }),
        ],
    )
}

/// "You may cast it without paying its mana cost", of a library's top card.
fn cast_free_off_library(what: Selector) -> Effect {
    Effect::CastWithoutPayingImmediate {
        what,
        source_zone: Zone::Library,
        exile_after: false,
        copy: false,
        reduce_generic: 0,
        pay_own_cost: false,
    }
}

/// Mirrored Depths — every spell on a coin; chaos may cast somebody's top card.
pub fn mirrored_depths() -> CardDefinition {
    let top = || Selector::TopOfLibrary { who: PlayerRef::Target(0), count: Value::ONE };
    plane(
        "Mirrored Depths",
        vec![],
        vec![
            when(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                Effect::FlipCoinBy {
                    flipper: PlayerRef::Triggerer,
                    on_heads: Box::new(Effect::Noop),
                    on_tails: Box::new(Effect::CounterSpell { what: Selector::TriggerSource }),
                },
            ),
            chaos(Effect::RevealTopThenIf {
                who: PlayerRef::Target(0),
                filter: R::Nonland,
                then: Box::new(cast_free_off_library(top())),
                else_: None,
            }),
        ],
    )
}

/// Morphic Tide — Warp World on the way through.
pub fn morphic_tide() -> CardDefinition {
    phenomenon("Morphic Tide", Effect::WarpWorld { planeswalkers: true })
}

/// Mount Keralia — the pressure goes off as you leave; chaos shelters your side from it.
pub fn mount_keralia() -> CardDefinition {
    plane(
        "Mount Keralia",
        vec![],
        vec![
            at_your(TurnStep::End, mark(CounterType::Pressure)),
            farewell(Effect::DealDamage {
                to: Selector::EachPermanent(R::Creature.or(R::Planeswalker)),
                amount: counters_here(CounterType::Pressure),
            }),
            chaos(Effect::Planar(PlanarAct::ShieldYoursFromNamesakes)),
        ],
    )
}

/// Naya — all the lands you hold; chaos counts them.
pub fn naya() -> CardDefinition {
    let lands = || Value::count(Selector::EachPermanent(R::Land.and(R::ControlledByYou)));
    let yours = R::Creature.and(R::ControlledByYou).and(colored(&[Color::Red, Color::Green, Color::White]));
    plane(
        "Naya",
        vec![st("You may play any number of lands on each of your turns.", StaticEffect::AnyNumberOfLandPlays)],
        vec![chaos(grow(target_filtered(yours), lands(), lands(), None))],
    )
}

/// Norn's Dominion — leaving it destroys whatever has no fate.
pub fn norns_dominion() -> CardDefinition {
    let fated = || R::WithCounter(CounterType::Fate);
    let fate_of = Value::CountersOn { what: Arc::new(Selector::TriggerSource), kind: CounterType::Fate };
    plane(
        "Norn's Dominion",
        vec![],
        vec![
            farewell(Effect::Seq(vec![
                Effect::Destroy { what: Selector::EachPermanent(R::Nonland.and(fated().negate())) },
                Effect::ForEach {
                    selector: Selector::EachPermanent(fated()),
                    body: Box::new(Effect::RemoveCounter {
                        what: Selector::TriggerSource,
                        kind: CounterType::Fate,
                        amount: fate_of,
                    }),
                },
            ])),
            chaos(may(
                "Put a fate counter on target permanent?",
                Effect::AddCounter { what: target_filtered(R::Permanent), kind: CounterType::Fate, amount: Value::ONE },
            )),
        ],
    )
}

/// Orzhova — leaving it empties the graveyards of creatures; chaos picks some out first.
pub fn orzhova() -> CardDefinition {
    plane(
        "Orzhova",
        vec![],
        vec![
            farewell(Effect::Move {
                what: Selector::CardsInZone { who: PlayerRef::EachPlayer, zone: Zone::Graveyard, filter: R::Creature },
                to: onto_battlefield(PlayerRef::OwnerOfMoved),
            }),
            chaos(Effect::ForEachOpponentTarget {
                body: Box::new(Effect::ApplyToTargets {
                    max_targets: 8,
                    min_targets: 0,
                    filter: R::Creature.and(R::InGraveyard).and(R::OwnedByYou.negate()),
                    effect: Box::new(Effect::Exile { what: Selector::Target(0) }),
                }),
            }),
        ],
    )
}

/// Otaria — flashback for every instant and sorcery card; chaos takes another turn.
pub fn otaria() -> CardDefinition {
    plane(
        "Otaria",
        vec![
            st(
                "Instant and sorcery cards in graveyards have flashback. The flashback cost is equal to the card's mana cost.",
                StaticEffect::GraveyardMatchingHaveFlashback { filter: instant_or_sorcery(), cost: None },
            ),
            for_everyone(),
        ],
        vec![chaos(Effect::TakeExtraTurn { who: PlayerRef::You, count: Value::ONE })],
    )
}

/// Pools of Becoming — a new hand each turn; chaos borrows three planes' chaos.
pub fn pools_of_becoming() -> CardDefinition {
    plane(
        "Pools of Becoming",
        vec![],
        vec![
            at_your(TurnStep::End, Effect::BottomHandThenDrawThatMany { who: PlayerRef::You }),
            chaos(Effect::Planar(PlanarAct::ChaosOnTop(3))),
        ],
    )
}

/// Prahv — cast or attack, not both.
pub fn prahv() -> CardDefinition {
    plane(
        "Prahv",
        vec![
            st(
                "If you cast a spell this turn, you can't attack with creatures.",
                StaticEffect::WhileCondition {
                    condition: Predicate::SpellsCastThisTurnAtLeast { who: PlayerRef::You, at_least: Value::ONE },
                    inner: Box::new(StaticEffect::GrantKeyword {
                        applies_to: your_creatures(),
                        keyword: Keyword::CantAttack,
                    }),
                },
            ),
            st(
                "If you attacked with creatures this turn, you can't cast spells.",
                StaticEffect::ControllerCantCastAfterAttacking,
            ),
        ],
        vec![chaos(Effect::GainLife { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You) })],
    )
}

/// Quicksilver Sea — scry 4 a turn; chaos plays the top card.
pub fn quicksilver_sea() -> CardDefinition {
    let [here, each_turn] = arrival_and_upkeep(Effect::Scry { who: PlayerRef::You, amount: Value::Const(4) });
    let top = || Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE };
    let play = Effect::RevealTopThenIf {
        who: PlayerRef::You,
        filter: R::Land,
        then: Box::new(may("Play that land?", Effect::PlayLandAmongNow { what: top() })),
        else_: Some(Box::new(cast_free_off_library(top()))),
    };
    plane("Quicksilver Sea", vec![], vec![here, each_turn, chaos(play)])
}

/// Sea of Sand — lands heal and spells hurt as they are drawn.
pub fn sea_of_sand() -> CardDefinition {
    let drew = |filter, effect| when_a(EventKind::CardDrawn, EventScope::AnyPlayer, filter, effect);
    let drawer = || Selector::Player(PlayerRef::OwnerOf(Arc::new(Selector::TriggerSource)));
    plane(
        "Sea of Sand",
        vec![],
        vec![
            drew(R::Land, Effect::GainLife { who: drawer(), amount: Value::Const(3) }),
            drew(R::Nonland, Effect::LoseLife { who: drawer(), amount: Value::Const(3) }),
            chaos(Effect::Move {
                what: target_filtered(R::Permanent),
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Top },
            }),
        ],
    )
}

/// Skybreen — nothing like the top of a library can be cast; chaos weighs a hand.
pub fn skybreen() -> CardDefinition {
    plane(
        "Skybreen",
        vec![
            st("Players play with the top card of their libraries revealed.", StaticEffect::AllLibraryTopsRevealed),
            st(
                "Spells that share a card type with the top card of a library can't be cast.",
                StaticEffect::NoSpellSharingATypeWithALibraryTop,
            ),
        ],
        vec![chaos(Effect::LoseLife {
            who: Selector::Player(PlayerRef::Target(0)),
            amount: Value::HandSizeOf(PlayerRef::Target(0)),
        })],
    )
}

/// "Whenever you roll the planar die, …"
pub(super) fn when_you_roll(act: KeywordAct, effect: Effect) -> TriggeredAbility {
    when(EventKind::Performed(act), EventScope::YourControl, effect)
}

/// Stairs to Infinity — a card a roll; chaos looks one plane ahead.
pub fn stairs_to_infinity() -> CardDefinition {
    plane(
        "Stairs to Infinity",
        vec![st("Players have no maximum hand size.", StaticEffect::AllPlayersNoMaximumHandSize)],
        vec![
            when_you_roll(KeywordAct::PlanarDieRolled, Effect::Draw { who: Selector::You, amount: Value::ONE }),
            chaos(Effect::Planar(PlanarAct::PeekMayBottom)),
        ],
    )
}

/// Talon Gates — any card may wait its mana value out; chaos hurries yours along.
pub fn talon_gates() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            effect: Effect::GrantSuspendManaValueCounters { what: Selector::ExiledForCost },
            exile_from_hand_cost: Some(R::Nonland),
            sorcery_speed: true,
            from_command_zone: true,
            ..Default::default()
        }],
        ..plane(
            "Talon Gates",
            vec![],
            vec![chaos(Effect::Planar(PlanarAct::TickYourSuspended(2)))],
        )
    }
}

/// The Dark Barony — a life for every nonblack card buried; chaos makes the others discard.
pub fn the_dark_barony() -> CardDefinition {
    plane(
        "The Dark Barony",
        vec![],
        vec![
            when_a(
                EventKind::PutIntoGraveyard,
                EventScope::AnyPlayer,
                R::HasColor(Color::Black).negate().and(R::NotToken),
                Effect::LoseLife {
                    who: Selector::Player(PlayerRef::OwnerOf(Arc::new(Selector::TriggerSource))),
                    amount: Value::ONE,
                },
            ),
            chaos(Effect::Discard {
                who: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::ONE,
                random: false,
            }),
        ],
    )
}

/// The Maelstrom — the top card, if it's a permanent; chaos raises one from the graveyard.
pub fn the_maelstrom() -> CardDefinition {
    let top = || Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE };
    let bottom =
        || Effect::Move { what: top(), to: ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Bottom } };
    let [here, each_turn] = arrival_and_upkeep(may(
        "Reveal the top card of your library?",
        Effect::RevealTopThenIf {
            who: PlayerRef::You,
            filter: R::PermanentCard,
            then: Box::new(Effect::MayDoElse {
                description: "Put it onto the battlefield?".into(),
                body: Box::new(Effect::Move { what: top(), to: onto_battlefield(PlayerRef::You) }),
                else_: Box::new(bottom()),
            }),
            else_: Some(Box::new(bottom())),
        },
    ));
    plane(
        "The Maelstrom",
        vec![],
        vec![
            here,
            each_turn,
            chaos(Effect::Move {
                what: target_filtered(R::PermanentCard.and(R::InYourGraveyard)),
                to: onto_battlefield(PlayerRef::You),
            }),
        ],
    )
}

/// Time Distortion — the turn order runs backwards.
pub fn time_distortion() -> CardDefinition {
    phenomenon("Time Distortion", Effect::ReverseTurnOrder)
}

/// Trail of the Mage-Rings — every instant and sorcery rebounds; chaos finds one.
pub fn trail_of_the_mage_rings() -> CardDefinition {
    plane(
        "Trail of the Mage-Rings",
        vec![
            st("Instant and sorcery spells have rebound.", StaticEffect::YourInstantsAndSorceriesHaveRebound),
            for_everyone(),
        ],
        vec![chaos(may(
            "Search your library for an instant or sorcery card?",
            Effect::Search { who: PlayerRef::You, filter: instant_or_sorcery(), to: ZoneDest::Hand(PlayerRef::You) },
        ))],
    )
}

/// Velis Vel — kin make each other larger; chaos makes one creature everyone's kin.
pub fn velis_vel() -> CardDefinition {
    plane(
        "Velis Vel",
        vec![st(
            "Each creature gets +1/+1 for each other creature on the battlefield that shares at least one creature type with it.",
            StaticEffect::PumpPerSharedType { power: 1, toughness: 1 },
        )],
        vec![chaos(Effect::GrantKeyword {
            what: target_filtered(R::Creature),
            keyword: Keyword::Changeling,
            duration: Duration::EndOfTurn,
        })],
    )
}

/// Windriddle Palaces — every library's top card is yours to play.
pub fn windriddle_palaces() -> CardDefinition {
    plane(
        "Windriddle Palaces",
        vec![
            st("Players play with the top card of their libraries revealed.", StaticEffect::AllLibraryTopsRevealed),
            st(
                "You may play lands and cast spells from the top of any player's library.",
                StaticEffect::PlayFromAnyLibraryTop,
            ),
        ],
        vec![chaos(Effect::Mill { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::ONE })],
    )
}
