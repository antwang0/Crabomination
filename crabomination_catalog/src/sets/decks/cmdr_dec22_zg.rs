//! EDHREC-ranked Commander cards no list had yet: symmetrical sweeps and a few
//! more plain ones. Tests in `tests/recent_b/cmdr_dec22_zg.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, CumulativeUpkeepCost, EventKind, EventScope,
    EventSpec, Keyword, SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype, TriggeredAbility,
};
use crate::effect::shortcut::etb;
use crate::effect::{Duration, Effect, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{ManaCost, b, cost, g, generic, r, w};

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![kind],
        effect,
        ..Default::default()
    }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        duration: Duration::EndOfTurn,
    }
}

fn act(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        mana_cost: mana,
        effect,
        ..Default::default()
    }
}

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

fn ab(description: &'static str, effect: StaticEffect) -> Vec<StaticAbility> {
    vec![static_ab(description, effect)]
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo {
        description: description.into(),
        body: Box::new(body),
    }
}

fn kind(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

fn flier() -> R {
    R::Creature.and(R::HasKeyword(Keyword::Flying))
}

fn on_event(event: EventKind, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(event, scope),
        effect,
    }
}

fn this_event(event: EventKind, effect: Effect) -> TriggeredAbility {
    on_event(event, EventScope::SelfSource, effect)
}

/// Kinship (CR 207.2c): "you may look at the top card … If it shares a creature type
/// with this creature, you may reveal it. If you do, …"
fn kinship(body: Effect) -> TriggeredAbility {
    let shares = Predicate::EntityMatches {
        what: Selector::TopOfLibrary {
            who: PlayerRef::You,
            count: Value::ONE,
        },
        filter: R::SharesCreatureTypeWithSource,
    };
    let reveal = Effect::Seq(vec![Effect::RevealTopOfLibrary { who: PlayerRef::You }, body]);
    on_event(
        EventKind::StepBegins(TurnStep::Upkeep),
        EventScope::YourControl,
        when(shares, may("Reveal the top card of your library?", reveal)),
    )
}

/// Minus the number of creatures blocking this one beyond the first.
fn beyond_first() -> Value {
    Value::Diff(
        Arc::new(Value::ONE),
        Arc::new(Value::BlockersOf(Arc::new(Selector::This))),
    )
}
/// Cold Snap — {2}{W} enchantment. Cumulative upkeep {2} At the beginning of each player's upkeep, this
/// enchantment deals damage to that player equal to the number of snow lands they control.
pub fn cold_snap() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(
            2,
        )])))],
        triggered_abilities: vec![on_event(
            EventKind::StepBegins(TurnStep::Upkeep),
            EventScope::AnyPlayer,
            deal(
                Selector::Player(PlayerRef::ActivePlayer),
                Value::CountOf(Arc::new(Selector::ControlledBy {
                    who: PlayerRef::ActivePlayer,
                    filter: R::Land.and(R::HasSupertype(Supertype::Snow)),
                })),
            ),
        )],
        ..card(
            "Cold Snap",
            cost(&[generic(2), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Rockcaster Platoon — {5}{W}{W} 5/7. {4}{G}: It deals 2 damage to each creature with flying and each player.
pub fn rockcaster_platoon() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(4), g()]),
            Effect::Seq(vec![
                deal(each(flier()), Value::Const(2)),
                deal(Selector::Player(PlayerRef::EachPlayer), Value::Const(2)),
            ]),
        )],
        ..creature(
            "Rockcaster Platoon",
            cost(&[generic(5), w(), w()]),
            vec![CreatureType::Rhino, CreatureType::Soldier],
            5,
            7,
        )
    }
}

/// Whirling Catapult — {4} artifact. {2}, Exile the top two cards of your library: This artifact deals 1 damage
/// to each creature with flying and each player.
pub fn whirling_catapult() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            exile_top_cost: 2,
            ..act(
                cost(&[generic(2)]),
                Effect::Seq(vec![
                    deal(each(flier()), Value::Const(1)),
                    deal(Selector::Player(PlayerRef::EachPlayer), Value::Const(1)),
                ]),
            )
        }],
        ..card(
            "Whirling Catapult",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Pyroclast Consul — {3}{R}{R} 3/3. Kinship — At the beginning of your upkeep, you may look at the top card of
/// your library. If it shares a creature type with it, you may reveal it. If you do, it deals 2 damage to each
/// creature.
pub fn pyroclast_consul() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![kinship(deal(each(R::Creature), Value::Const(2)))],
        ..creature(
            "Pyroclast Consul",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Elemental, CreatureType::Shaman],
            3,
            3,
        )
    }
}

/// Infinite Obliteration — {1}{B}{B} sorcery. Choose a creature card name. Search target opponent's graveyard,
/// hand, and library for any number of cards with that name and exile them. Then that player shuffles.
pub fn infinite_obliteration() -> CardDefinition {
    card(
        "Infinite Obliteration",
        cost(&[generic(1), b(), b()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::OpponentPlayer,
            then: Box::new(Effect::NameCardThenExileFromZones {
                who: PlayerRef::Target(0),
                count: 99,
                filter: R::Creature,
                per_hand_card: Box::new(Effect::Noop),
            }),
        },
    )
}

/// Dispossess — {2}{B} sorcery. Choose an artifact card name. Search target opponent's graveyard, hand, and
/// library for any number of cards with the chosen name and exile them. Then that player shuffles.
pub fn dispossess() -> CardDefinition {
    card(
        "Dispossess",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::OpponentPlayer,
            then: Box::new(Effect::NameCardThenExileFromZones {
                who: PlayerRef::Target(0),
                count: 99,
                filter: R::Artifact,
                per_hand_card: Box::new(Effect::Noop),
            }),
        },
    )
}

/// Legion Conquistador — {2}{W} 2/2. When it enters, you may search your library for any number of cards named
/// Legion Conquistador, reveal them, put them into your hand, then shuffle.
pub fn legion_conquistador() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Search for others of its name?",
            Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::HasName("Legion Conquistador".into()),
                to: ZoneDest::Hand(PlayerRef::You),
                count: Value::Const(99),
            },
        ))],
        ..creature(
            "Legion Conquistador",
            cost(&[generic(2), w()]),
            vec![CreatureType::Vampire, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Battalion Foot Soldier — {2}{W} 2/2. When it enters, you may search your library for any number of cards
/// named Battalion Foot Soldier, reveal them, put them into your hand, then shuffle.
pub fn battalion_foot_soldier() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Search for others of its name?",
            Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::HasName("Battalion Foot Soldier".into()),
                to: ZoneDest::Hand(PlayerRef::You),
                count: Value::Const(99),
            },
        ))],
        ..creature(
            "Battalion Foot Soldier",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Johtull Wurm — {5}{G} 6/6. Whenever it becomes blocked, it gets -2/-1 until end of turn for each creature
/// blocking it beyond the first.
pub fn johtull_wurm() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(
            EventKind::BecomesBlocked,
            Effect::PumpPT {
                what: Selector::This,
                power: Value::Times(Arc::new(beyond_first()), Arc::new(Value::Const(2))),
                toughness: beyond_first(),
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature("Johtull Wurm", cost(&[generic(5), g()]), vec![CreatureType::Wurm], 6, 6)
    }
}

/// Marshaling the Troops — {1}{G} sorcery. Tap any number of untapped creatures you control. You gain 4 life for
/// each creature tapped this way.
pub fn marshaling_the_troops() -> CardDefinition {
    card(
        "Marshaling the Troops",
        cost(&[generic(1), g()]),
        CardType::Sorcery,
        Effect::TapAnyNumberThen {
            filter: R::Creature,
            body: Box::new(Effect::GainLife {
                who: Selector::You,
                amount: Value::Times(Arc::new(Value::XFromCost), Arc::new(Value::Const(4))),
            }),
        },
    )
}

/// Scavenging Ghoul — {3}{B} 2/2. At the beginning of each end step, put a corpse counter on it for each
/// creature that died this turn. Remove a corpse counter from it: Regenerate it.
pub fn scavenging_ghoul() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_event(
            EventKind::StepBegins(TurnStep::End),
            EventScope::AnyPlayer,
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Corpse,
                amount: Value::CreaturesDiedThisTurnTotal,
            },
        )],
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Corpse, 1)),
            ..act(cost(&[]), Effect::Regenerate { what: Selector::This })
        }],
        ..creature(
            "Scavenging Ghoul",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie],
            2,
            2,
        )
    }
}

/// Cleric of the Forward Order — {1}{W} 2/2. When it enters, you gain 2 life for each creature you control named
/// Cleric of the Forward Order.
pub fn cleric_of_the_forward_order() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Times(
                Arc::new(Value::CountOf(Arc::new(each(yours(
                    R::Creature.and(R::HasName("Cleric of the Forward Order".into())),
                ))))),
                Arc::new(Value::Const(2)),
            ),
        })],
        ..creature(
            "Cleric of the Forward Order",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Fyndhorn Pollen — {2}{G} enchantment. Cumulative upkeep {1} All creatures get -1/-0. {1}{G}: All creatures
/// get -1/-0 until end of turn.
pub fn fyndhorn_pollen() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(
            1,
        )])))],
        static_abilities: ab(
            "All creatures get -1/-0.",
            StaticEffect::PumpPT {
                applies_to: each(R::Creature),
                power: -1,
                toughness: 0,
            },
        ),
        activated_abilities: vec![act(cost(&[generic(1), g()]), pump(each(R::Creature), -1, 0))],
        ..card(
            "Fyndhorn Pollen",
            cost(&[generic(2), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Subterranean Shambler — {3}{R} 2/3. Echo {3}{R} When it enters or leaves the battlefield, it deals 1 damage
/// to each creature without flying.
pub fn subterranean_shambler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Echo(cost(&[generic(3), r()]))],
        triggered_abilities: vec![
            etb(deal(
                each(R::Creature.and(R::HasKeyword(Keyword::Flying).negate())),
                Value::ONE,
            )),
            this_event(
                EventKind::PermanentLeavesBattlefield,
                deal(
                    each(R::Creature.and(R::HasKeyword(Keyword::Flying).negate())),
                    Value::ONE,
                ),
            ),
        ],
        ..creature(
            "Subterranean Shambler",
            cost(&[generic(3), r()]),
            vec![CreatureType::Elemental],
            2,
            3,
        )
    }
}

/// Final Revels — {4}{B} sorcery. Choose one — • All creatures get +2/+0 until end of turn. • All creatures get
/// -0/-2 until end of turn.
pub fn final_revels() -> CardDefinition {
    card(
        "Final Revels",
        cost(&[generic(4), b()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![pump(each(R::Creature), 2, 0), pump(each(R::Creature), 0, -2)]),
    )
}

/// Flow of Maggots — {2}{B} 2/2. Cumulative upkeep {1} It can't be blocked by non-Wall creatures.
pub fn flow_of_maggots() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(1)]))),
            Keyword::CantBeBlockedExceptBy(Arc::new(kind(CreatureType::Wall))),
        ],
        ..creature(
            "Flow of Maggots",
            cost(&[generic(2), b()]),
            vec![CreatureType::Insect],
            2,
            2,
        )
    }
}

/// Samite Censer-Bearer — {W} 1/1. {W}, Sacrifice it: Prevent the next 1 damage that would be dealt to each
/// creature you control this turn.
pub fn samite_censer_bearer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(
                cost(&[w()]),
                Effect::ForEach {
                    selector: each(yours(R::Creature)),
                    body: Box::new(Effect::PreventNextDamage {
                        target: Selector::TriggerSource,
                        amount: Value::ONE,
                    }),
                },
            )
        }],
        ..creature(
            "Samite Censer-Bearer",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Rebel, CreatureType::Cleric],
            1,
            1,
        )
    }
}
