//! Commander: the cards the **Silverquill Statement** precon (C21, Breena,
//! the Demagogue) needed beyond what the catalog had. Tests in
//! `tests/recent_a/cmdr_breena.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EventKind, EventScope, EventSpec, Keyword, LandType, SelectionRequirement as R, Selector,
    StaticAbility, StaticEffect, Subtypes, Supertype, TokenDefinition, TriggeredAbility, Value,
};
use crate::effect::shortcut::{etb, target_filtered};
use crate::effect::{Duration, Effect, ManaPayload, PlayerRef, Predicate, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{b, cost, generic, hybrid, w, Color, ManaCost};

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn artifact(name: &'static str, mana: ManaCost) -> CardDefinition {
    CardDefinition { name, cost: mana, card_types: vec![CardType::Artifact], ..Default::default() }
}

fn inkling() -> TokenDefinition {
    TokenDefinition {
        name: "Inkling".into(),
        power: 2,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::White, Color::Black],
        subtypes: Subtypes { creature_types: vec![CreatureType::Inkling], ..Default::default() },
        keywords: vec![Keyword::Flying],
        ..Default::default()
    }
}

fn treasure() -> Arc<TokenDefinition> {
    Arc::new(crabomination_base::tokens::treasure_token())
}

/// "Whenever a player attacks one of your opponents" — CR 508.1.
fn opponent_attacked() -> EventSpec {
    EventSpec::new(EventKind::Attacks, EventScope::OpponentOfYoursAttacked)
}

fn your_end_step() -> EventSpec {
    EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::ActivePlayer)
}

/// Breena, the Demagogue — flying; whenever a player attacks one of your
/// opponents who has more life than another of your opponents, that player
/// draws and you put two +1/+1 counters on a creature you control.
pub fn breena_the_demagogue() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Flying],
        // CR 603.4: an intervening if, rechecked on resolution.
        triggered_abilities: vec![crate::effect::shortcut::recheck_filter(TriggeredAbility {
            event: opponent_attacked().with_filter(Predicate::ValueAtLeast(
                Value::LifeOf(PlayerRef::Triggerer),
                Value::Sum(vec![Value::LowestOpponentLife, Value::ONE]),
            )),
            effect: Effect::Seq(vec![
                Effect::Draw { who: Selector::Player(PlayerRef::Target(0)), amount: Value::ONE },
                Effect::ChooseOneAmong {
                    what: Selector::ControlledBy { who: PlayerRef::You, filter: R::Creature },
                    chooser: PlayerRef::You,
                    chosen: Box::new(Effect::AddCounter {
                        what: Selector::SeparatedPile { chosen: true },
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::Const(2),
                    }),
                    other: Box::new(Effect::Noop),
                },
            ]),
        })],
        ..creature(
            "Breena, the Demagogue",
            cost(&[generic(1), w(), b()]),
            vec![CreatureType::Bird, CreatureType::Warlock],
            1,
            3,
        )
    }
}

/// Author of Shadows — enters: exile every opponent's graveyard; you may cast
/// a nonland card exiled this way while it stays exiled, with mana of any
/// type.
pub fn author_of_shadows() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::ExilePlayerGraveyard { who: PlayerRef::EachOpponent, filter: None },
            // "Choose a nonland card exiled this way" (a bot: the priciest).
            Effect::ChooseOneAmong {
                what: Selector::ExiledThisResolution { filter: R::Nonland },
                chooser: PlayerRef::You,
                chosen: Box::new(Effect::GrantMayPlay {
                    what: Selector::SeparatedPile { chosen: true },
                    duration: crate::card::MayPlayDuration::WhileExiled,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: true,
                }),
                other: Box::new(Effect::Noop),
            },
        ]))],
        ..creature(
            "Author of Shadows",
            cost(&[generic(4), b()]),
            vec![CreatureType::Shade, CreatureType::Warlock],
            3,
            3,
        )
    }
}

/// Bold Plagiarist — flash; an opponent putting counters on a creature they
/// control (keyword counters included) puts as many of that kind on this.
pub fn bold_plagiarist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![TriggeredAbility {
            // CR 122.6 — "THEY put the same … on this": the opponent is the
            // placer of the copied counters too, so an opponent's own
            // Plagiarist sees counters a player put on a creature that player
            // doesn't control, and two Plagiarists can't feed each other.
            event: EventSpec::new(EventKind::AnyCounterAdded, EventScope::OpponentPutsCountersOnTheirOwn)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature }),
            effect: Effect::AddCounterOfTriggerKind {
                what: Selector::This,
                amount: Value::TriggerEventAmount,
                event_placer: true,
            },
        }],
        ..creature(
            "Bold Plagiarist",
            cost(&[generic(3), b()]),
            vec![CreatureType::Vampire, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Boreas Charger — flying; leaving the battlefield fetches as many Plains as
/// the land gap to the opponent with the most lands: one onto the battlefield
/// tapped, the rest to hand. With no gap the search finds nothing, and still shuffles (ruling).
pub fn boreas_charger() -> CardDefinition {
    let gap = Value::NonNeg(std::sync::Arc::new(Value::Diff(
        std::sync::Arc::new(Value::MostControlledByAnOpponent(R::Land)),
        std::sync::Arc::new(Value::PermanentCountControlledByMatching(PlayerRef::You, R::Land)),
    )));
    let plains = R::HasLandType(LandType::Plains);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
            effect: Effect::If {
                cond: Predicate::ValueAtLeast(gap.clone(), Value::ONE),
                // One enters, the rest go to hand; the gap is read before it closes by one.
                then: Box::new(Effect::WithX {
                    x: gap,
                    body: Box::new(crate::effect::shortcut::one_search(Effect::Seq(vec![
                        Effect::Search {
                            who: PlayerRef::You,
                            filter: plains.clone(),
                            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                        },
                        Effect::SearchUpToN {
                            who: PlayerRef::You,
                            filter: plains,
                            to: ZoneDest::Hand(PlayerRef::You),
                            count: Value::Diff(std::sync::Arc::new(Value::XFromCost), std::sync::Arc::new(Value::ONE)),
                        },
                    ]))),
                }),
                else_: Box::new(Effect::ShuffleLibrary { who: PlayerRef::You }),
            },
        }],
        ..creature("Boreas Charger", cost(&[generic(2), w()]), vec![CreatureType::Pegasus], 2, 1)
    }
}

/// Combat Calligrapher — flying; Inklings can't attack you or your
/// planeswalkers; whenever a player attacks one of your opponents, that player
/// gets a tapped 2/1 flying Inkling attacking that opponent.
pub fn combat_calligrapher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![StaticAbility {
            description: "Inklings can't attack you or planeswalkers you control.",
            effect: StaticEffect::CreaturesCantAttackController {
                protect_planeswalkers: true,
                filter: Some(R::HasCreatureType(CreatureType::Inkling)),
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: opponent_attacked(),
            effect: Effect::CreateTokenAttacking {
                who: PlayerRef::Target(0),
                count: Value::ONE,
                definition: Arc::new(inkling()),
                cleanup: Default::default(),
                defender: Some(PlayerRef::Triggerer),
            },
        }],
        ..creature(
            "Combat Calligrapher",
            cost(&[generic(3), w()]),
            vec![CreatureType::Bird, CreatureType::Cleric],
            3,
            3,
        )
    }
}

/// Deathbringer Liege — your other white creatures and your other black
/// creatures each get +1/+1; a white spell may tap a creature, a black spell
/// may destroy a tapped one.
pub fn deathbringer_liege() -> CardDefinition {
    let lord = |c: Color| StaticAbility {
        description: "Other creatures of a color you control get +1/+1.",
        effect: StaticEffect::PumpPT {
            applies_to: Selector::EachPermanent(
                R::Creature.and(R::HasColor(c)).and(R::ControlledByYou).and(R::OtherThanSource),
            ),
            power: 1,
            toughness: 1,
        },
    };
    let on_cast = |c: Color, effect: Effect| TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
            .with_filter(Predicate::CastSpellMatches(R::HasColor(c))),
        effect,
    };
    let wb = || hybrid(Color::White, Color::Black);
    CardDefinition {
        static_abilities: vec![lord(Color::White), lord(Color::Black)],
        triggered_abilities: vec![
            on_cast(
                Color::White,
                Effect::MayDo {
                    description: "Tap target creature?".into(),
                    body: Box::new(Effect::Tap { what: target_filtered(R::Creature) }),
                },
            ),
            on_cast(
                Color::Black,
                Effect::MayDo {
                    description: "Destroy target creature if it's tapped?".into(),
                    // "If it's tapped" is read as this resolves: the white
                    // trigger may have tapped it since.
                    body: Box::new(Effect::If {
                        cond: Predicate::EntityMatches { what: target_filtered(R::Creature), filter: R::Tapped },
                        then: Box::new(Effect::Destroy { what: target_filtered(R::Creature) }),
                        else_: Box::new(Effect::Noop),
                    }),
                },
            ),
        ],
        ..creature("Deathbringer Liege", cost(&[generic(2), wb(), wb(), wb()]), vec![CreatureType::Horror], 3, 4)
    }
}

/// Deathbringer Regent — flying; entering from a cast from hand with five or
/// more other creatures around destroys all other creatures.
pub fn deathbringer_regent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![crate::effect::shortcut::recheck_filter(TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource).with_filter(
                Predicate::All(vec![
                    Predicate::CastFromHand,
                    Predicate::SelectorCountAtLeast {
                        sel: Selector::EachPermanent(R::Creature.and(R::OtherThanSource)),
                        n: Value::Const(5),
                    },
                ]),
            ),
            effect: Effect::Destroy { what: Selector::EachPermanent(R::Creature.and(R::OtherThanSource)) },
        })],
        ..creature("Deathbringer Regent", cost(&[generic(5), b(), b()]), vec![CreatureType::Dragon], 5, 6)
    }
}

/// Guardian Archon — flying; as it enters, secretly choose an opponent; once:
/// you and target permanent you control gain protection from them this turn.
/// The pick is secret: no seat's view or observation shows `chosen_player`.
pub fn guardian_archon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        as_enters_effect: Some(Effect::ChoosePlayerForSource { opponent: true }),
        activated_abilities: vec![ActivatedAbility {
            activate_once: true,
            effect: Effect::Seq(vec![
                Effect::GainProtectionFromPlayer {
                    what: target_filtered(R::Permanent.and(R::ControlledByYou)),
                    from: PlayerRef::ChosenPlayerOfSource,
                    duration: Duration::EndOfTurn,
                },
                Effect::GainProtectionFromPlayer {
                    what: Selector::You,
                    from: PlayerRef::ChosenPlayerOfSource,
                    duration: Duration::EndOfTurn,
                },
            ]),
            ..Default::default()
        }],
        ..creature("Guardian Archon", cost(&[generic(4), w(), w()]), vec![CreatureType::Archon], 5, 5)
    }
}

/// Inkshield — prevent all combat damage to you this turn and make a 2/1
/// flying Inkling for each point prevented this way, as it is prevented
/// (`WheneverCombatDamageToYouPreventedThisTurn`).
pub fn inkshield() -> CardDefinition {
    CardDefinition {
        name: "Inkshield",
        cost: cost(&[generic(3), w(), b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::PreventAllCombatDamageToPlayerThisTurn { who: PlayerRef::You },
            Effect::WheneverCombatDamageToYouPreventedThisTurn {
                body: Box::new(Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Value::TriggerEventAmount,
                    definition: Arc::new(inkling()),
                }),
            },
        ]),
        ..Default::default()
    }
}

/// Keen Duelist — your upkeep: you and target opponent reveal your top cards,
/// each lose life equal to the other's card's mana value, and each take it.
pub fn keen_duelist() -> CardDefinition {
    let top = |who: PlayerRef| Selector::TopOfLibrary { who, count: Value::ONE };
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::ActivePlayer),
            effect: Effect::Seq(vec![
                Effect::LoseLife {
                    who: target_filtered(R::Player.and(R::ControlledByOpponent)),
                    amount: Value::ManaValueOf(std::sync::Arc::new(top(PlayerRef::You))),
                },
                Effect::LoseLife {
                    who: Selector::You,
                    amount: Value::ManaValueOf(std::sync::Arc::new(top(PlayerRef::Target(0)))),
                },
                Effect::Move { what: top(PlayerRef::You), to: ZoneDest::Hand(PlayerRef::You) },
                Effect::Move { what: top(PlayerRef::Target(0)), to: ZoneDest::Hand(PlayerRef::Target(0)) },
            ]),
        }],
        ..creature("Keen Duelist", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 2)
    }
}

/// Nils, Discipline Enforcer — your end step puts a +1/+1 counter on up to one
/// target creature of each player's; creatures with counters can't attack you
/// or your planeswalkers unless their controller pays {X}, X their counters.
pub fn nils_discipline_enforcer() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        static_abilities: vec![StaticAbility {
            description: "Each creature with counters on it can't attack you or planeswalkers you control unless its controller pays {X}, X its counters.",
            effect: StaticEffect::AttackTaxToController {
                amount: Value::TotalCountersOn { what: std::sync::Arc::new(Selector::TriggerSource) },
                protect_planeswalkers: true,
                filter: Some(R::WithAnyCounter),
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: your_end_step(),
            // "For each player, … up to one target creature that player
            // controls" (CR 601.2c — one target per player).
            effect: Effect::ForEachPlayerTarget {
                body: Box::new(Effect::ApplyToTargets {
                    max_targets: 15,
                    min_targets: 0,
                    filter: R::Creature,
                    effect: Box::new(Effect::AddCounter {
                        what: Selector::Target(0),
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::ONE,
                    }),
                }),
            },
        }],
        ..creature(
            "Nils, Discipline Enforcer",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Parasitic Impetus — enchanted creature gets +2/+2 and is goaded; when it
/// attacks, its controller loses 2 and you gain 2.
pub fn parasitic_impetus() -> CardDefinition {
    CardDefinition {
        name: "Parasitic Impetus",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        effect: Effect::Attach { what: Selector::This, to: target_filtered(R::Creature) },
        static_abilities: vec![
            StaticAbility {
                description: "Enchanted creature gets +2/+2.",
                effect: StaticEffect::PumpPT {
                    applies_to: Selector::AttachedTo(std::sync::Arc::new(Selector::This)),
                    power: 2,
                    toughness: 2,
                },
            },
            StaticAbility { description: "Enchanted creature is goaded.", effect: StaticEffect::AttachedIsGoaded },
        ],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::EnchantedBySource),
                effect: Effect::Drain {
                    from: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::AttachedTo(std::sync::Arc::new(
                        Selector::This,
                    ))))),
                    to: Selector::You,
                    amount: Value::Const(2),
                },
            },
        ],
        ..Default::default()
    }
}

/// Pendant of Prosperity — enters under an opponent's control; {2}, {T}: its
/// controller and then its owner each draw and may put a land from hand onto
/// the battlefield.
pub fn pendant_of_prosperity() -> CardDefinition {
    let draw_and_land = |who: PlayerRef| {
        Effect::Seq(vec![
            Effect::Draw { who: Selector::Player(who.clone()), amount: Value::ONE },
            Effect::PutFromHandOntoBattlefield {
                who,
                filter: R::Land,
                count: Value::ONE,
                tapped: false,
                haste: false,
                sacrifice_eot: false,
                return_eot: false,
                then: None,
            },
        ])
    };
    let owner = PlayerRef::OwnerOf(std::sync::Arc::new(Selector::This));
    CardDefinition {
        enters_under_opponent_control: true,
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            mana_cost: cost(&[generic(2)]),
            effect: Effect::Seq(vec![
                draw_and_land(PlayerRef::You),
                Effect::AsPlayer { who: owner.clone(), body: Box::new(draw_and_land(PlayerRef::You)) },
            ]),
            ..Default::default()
        }],
        ..artifact("Pendant of Prosperity", cost(&[generic(3)]))
    }
}

/// Stinging Study — draw X and lose X, X the mana value of a commander you
/// own on the battlefield or in the command zone; with two, you choose which
/// (its ruling), so it is a resolution pick (CR 608.2d), not the greater.
pub fn stinging_study() -> CardDefinition {
    let mv = || Value::ManaValueOf(std::sync::Arc::new(Selector::SeparatedPile { chosen: true }));
    CardDefinition {
        name: "Stinging Study",
        cost: cost(&[generic(4), b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::ChooseOneAmong {
            what: Selector::Both(
                std::sync::Arc::new(Selector::OwnedBy { who: PlayerRef::You, filter: R::IsCommander }),
                std::sync::Arc::new(Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: crate::card::Zone::Command,
                    filter: R::IsCommander,
                }),
            ),
            chooser: PlayerRef::You,
            chosen: Box::new(Effect::Seq(vec![
                Effect::Draw { who: Selector::You, amount: mv() },
                Effect::LoseLife { who: Selector::You, amount: mv() },
            ])),
            other: Box::new(Effect::Noop),
        },
        ..Default::default()
    }
}

/// Tempting Contract — your upkeep: each opponent may create a Treasure, and
/// you create one for each who does.
pub fn tempting_contract() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::ActivePlayer),
            effect: Effect::PlayersMayAccept {
                who: PlayerRef::EachOpponent,
                description: "Create a Treasure token?".into(),
                on_accept: Box::new(Effect::Seq(vec![
                    Effect::CreateToken { who: PlayerRef::Target(0), count: Value::ONE, definition: treasure() },
                    Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: treasure() },
                ])),
                if_any: Box::new(Effect::Noop),
                otherwise: Box::new(Effect::Noop),
            },
        }],
        ..artifact("Tempting Contract", cost(&[generic(4)]))
    }
}

/// Tragic Arrogance — for each player an artifact, a creature, an enchantment
/// and a planeswalker are kept — the caster chooses them all (headless: its
/// own best of each type, each opponent's weakest) — and everything else
/// nonland is sacrificed.
pub fn tragic_arrogance() -> CardDefinition {
    CardDefinition {
        name: "Tragic Arrogance",
        cost: cost(&[generic(3), w(), w()]),
        card_types: vec![CardType::Sorcery],
        // The caster chooses for every player: its own best of each type, an
        // opponent's weakest (`SacrificeAllButOnePerTypeYouChoose`).
        effect: Effect::SacrificeAllButOnePerTypeYouChoose { who: Selector::Player(PlayerRef::EachPlayer) },
        ..Default::default()
    }
}

/// Victory Chimes — untaps during each other player's untap step; {T}: a player
/// of your choice adds {C} (a seat ballot, you first; still a mana ability).
pub fn victory_chimes() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "Untap this artifact during each other player's untap step.",
            effect: StaticEffect::UntapSelfEachOtherUntapStep,
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana { who: PlayerRef::PlayerOfYourChoice, pool: ManaPayload::Colorless(Value::ONE) },
            ..Default::default()
        }],
        ..artifact("Victory Chimes", cost(&[generic(3)]))
    }
}
