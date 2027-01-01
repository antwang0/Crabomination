//! Commander: the cards that stood between a most-built commander's EDHREC
//! average deck and a complete pod seat — one or two per deck, gathered here
//! rather than beside a commander of their own. Tests in
//! `tests/recent_a/cmdr_edhrec.rs`.

use crate::card::{
    ActivatedAbility, AdditionalCastCost, CardDefinition, CardType, CreatureType, EventKind,
    EventScope, EventSpec, Keyword, Predicate, SelectionRequirement as R, Selector, Subtypes,
    Supertype, TokenDefinition, TriggeredAbility, Value,
};
use crate::effect::shortcut::{etb, on_attack, target_filtered};
use crate::effect::{Duration, Effect, PlayerRef, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{b, cost, g, generic, hybrid, r, u, w, Color};
use std::sync::Arc;

fn creature_types(types: Vec<CreatureType>) -> Subtypes {
    Subtypes { creature_types: types, ..Default::default() }
}

fn token_1_1(name: &str, color: Color, kind: CreatureType) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![color],
        subtypes: creature_types(vec![kind]),
        ..Default::default()
    }
}

fn mint(token: TokenDefinition, count: Value) -> Effect {
    Effect::CreateToken { who: PlayerRef::You, count, definition: Arc::new(token) }
}

/// Cadira, Caller of the Small — trample; combat damage to a player makes a
/// 1/1 Rabbit for each token you control.
pub fn cadira_caller_of_the_small() -> CardDefinition {
    let tokens = Value::count(Selector::EachPermanent(R::ControlledByYou.and(R::IsToken)));
    CardDefinition {
        name: "Cadira, Caller of the Small",
        cost: cost(&[generic(1), g(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Orc, CreatureType::Ranger]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: mint(token_1_1("Rabbit", Color::White, CreatureType::Rabbit), tokens),
        }],
        ..Default::default()
    }
}

/// The Unbeatable Squirrel Girl — a Squirrel on entering and attacking;
/// {1}{G}{G}{G} makes one for each Squirrel you control.
pub fn the_unbeatable_squirrel_girl() -> CardDefinition {
    let squirrel = || token_1_1("Squirrel", Color::Green, CreatureType::Squirrel);
    let squirrels = Value::count(Selector::EachPermanent(
        R::ControlledByYou.and(R::HasCreatureType(CreatureType::Squirrel)),
    ));
    CardDefinition {
        name: "The Unbeatable Squirrel Girl",
        cost: cost(&[generic(1), g(), g(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Squirrel, CreatureType::Human, CreatureType::Hero]),
        power: 4,
        toughness: 4,
        triggered_abilities: vec![etb(mint(squirrel(), Value::ONE)), on_attack(mint(squirrel(), Value::ONE))],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), g(), g(), g()]),
            effect: mint(squirrel(), squirrels),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Forced Fruition — each spell an opponent casts draws them seven.
pub fn forced_fruition() -> CardDefinition {
    CardDefinition {
        name: "Forced Fruition",
        cost: cost(&[generic(4), u(), u()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::OpponentControl),
            effect: Effect::Draw { who: Selector::Player(PlayerRef::Triggerer), amount: Value::Const(7) },
        }],
        ..Default::default()
    }
}

/// Lesser Masticore — discard a card to cast it; {4}: 1 damage to target
/// creature; persist.
pub fn lesser_masticore() -> CardDefinition {
    CardDefinition {
        name: "Lesser Masticore",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Masticore]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Persist],
        additional_cast_cost: vec![AdditionalCastCost::Discard { count: 1, filter: None }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4)]),
            effect: Effect::DealDamage { to: target_filtered(R::Creature), amount: Value::ONE },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Dark Deal — each player discards their hand and draws one fewer.
pub fn dark_deal() -> CardDefinition {
    CardDefinition {
        name: "Dark Deal",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::DiscardHandDrawThatManyLess { who: Selector::Player(PlayerRef::EachPlayer), less: 1 },
        ..Default::default()
    }
}

/// Dream Stalker — entering returns a permanent you control to its owner's
/// hand.
pub fn dream_stalker() -> CardDefinition {
    CardDefinition {
        name: "Dream Stalker",
        cost: cost(&[generic(1), u()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Illusion]),
        power: 1,
        toughness: 5,
        triggered_abilities: vec![etb(Effect::ReturnOneYouControl { filter: R::Permanent, keep_best: false })],
        ..Default::default()
    }
}

/// Agent of Treachery — entering steals target permanent; your end step
/// draws three while you control three or more permanents you don't own.
pub fn agent_of_treachery() -> CardDefinition {
    let three_stolen = || Predicate::SelectorCountAtLeast {
        sel: Selector::EachPermanent(R::ControlledByYou.and(R::Not(std::sync::Arc::new(R::OwnedByYou)))),
        n: Value::Const(3),
    };
    CardDefinition {
        name: "Agent of Treachery",
        cost: cost(&[generic(5), u(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Rogue]),
        power: 2,
        toughness: 3,
        triggered_abilities: vec![
            etb(Effect::GainControl { what: target_filtered(R::Permanent), to: None, duration: Duration::Permanent }),
            crate::effect::shortcut::intervening_if(TriggeredAbility {
                // CR 603.4 — checked as it triggers and again as it resolves.
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                    .with_filter(three_stolen()),
                effect: Effect::If {
                    cond: three_stolen(),
                    then: Box::new(Effect::Draw { who: Selector::You, amount: Value::Const(3) }),
                    else_: Box::new(Effect::Noop),
                },
            }),
        ],
        ..Default::default()
    }
}

/// Worldfire — exile every permanent, hand and graveyard; each life total
/// becomes 1.
pub fn worldfire() -> CardDefinition {
    let zone = |zone| Selector::CardsInZone { who: PlayerRef::EachPlayer, zone, filter: R::Any };
    CardDefinition {
        name: "Worldfire",
        cost: cost(&[generic(6), r(), r(), r()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::Exile { what: Selector::EachPermanent(R::Permanent) },
            Effect::Move { what: zone(crate::card::Zone::Hand), to: ZoneDest::Exile },
            Effect::Move { what: zone(crate::card::Zone::Graveyard), to: ZoneDest::Exile },
            Effect::SetLifeTotal { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::ONE },
        ]),
        ..Default::default()
    }
}

/// Ganax, Astral Hunter — flying; it or another Dragon of yours entering
/// makes a Treasure. Choose a Background.
pub fn ganax_astral_hunter() -> CardDefinition {
    CardDefinition {
        name: "Ganax, Astral Hunter",
        cost: cost(&[generic(4), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Dragon]),
        power: 3,
        toughness: 4,
        keywords: vec![Keyword::Flying, Keyword::ChooseABackground],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCreatureType(CreatureType::Dragon),
                },
            ),
            effect: mint(crabomination_base::tokens::treasure_token(), Value::ONE),
        }],
        ..Default::default()
    }
}

/// Afterlife Insurance — your creatures gain afterlife 1 until end of turn;
/// draw a card.
pub fn afterlife_insurance() -> CardDefinition {
    CardDefinition {
        name: "Afterlife Insurance",
        cost: cost(&[generic(1), hybrid(Color::White, Color::Black)]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::GrantTriggeredAbility {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                trigger: Box::new(crate::effect::shortcut::afterlife(1)),
                duration: Duration::EndOfTurn,
            },
            Effect::Draw { who: Selector::You, amount: Value::ONE },
        ]),
        ..Default::default()
    }
}

/// Dockside Chef — {1}{B}, sacrifice an artifact or creature: draw a card.
pub fn dockside_chef() -> CardDefinition {
    CardDefinition {
        name: "Dockside Chef",
        cost: cost(&[b()]),
        card_types: vec![CardType::Enchantment, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Citizen]),
        power: 1,
        toughness: 2,
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            sac_other_filter: Some((R::Artifact.or(R::Creature), 1)),
            sac_other_may_be_source: true,
            effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Wizard's Staff — equipped creature has prowess and its triggered
/// abilities trigger an additional time (CR 603.2d). Equip Wizard {1},
/// equip {3}.
pub fn wizards_staff() -> CardDefinition {
    CardDefinition {
        name: "Wizard's Staff",
        cost: cost(&[generic(1), u()]),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![crate::card::ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(3)]))],
        equip_filtered_cost: Some((R::HasCreatureType(CreatureType::Wizard), cost(&[generic(1)]))),
        equipped_bonus: Some(crate::card::EquipBonus { keywords: vec![Keyword::Prowess], ..Default::default() }),
        static_abilities: vec![crate::card::StaticAbility {
            description: "If a triggered ability of equipped creature triggers, it triggers an additional time.",
            effect: crate::card::StaticEffect::DoubleControllerTriggersMatching {
                filter: R::IsHostOfSource,
                include_spells: false,
            },
        }],
        ..Default::default()
    }
}

/// Sorcerer Class — loot two on entering; level 2: your creatures tap for
/// {U} or {R} to spend on instants, sorceries and Class levels; level 3:
/// each instant or sorcery you cast deals damage to each opponent equal to
/// the instants and sorceries you've cast this turn.
pub fn sorcerer_class() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    use crate::effect::ManaPayload;
    let level_up = |mana, from| ActivatedAbility {
        mana_cost: mana,
        sorcery_speed: true,
        condition: Some(Predicate::SourceClassLevelIs(from)),
        effect: Effect::AdvanceClassLevel,
        ..Default::default()
    };
    let tap_for_mana = ActivatedAbility {
        tap_cost: true,
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::Restricted(
                Box::new(ManaPayload::OfColors(vec![Color::Blue, Color::Red], Value::ONE)),
                crate::mana::SpendRestriction::InstantSorceryOrClassLevel,
            ),
        },
        ..Default::default()
    };
    CardDefinition {
        name: "Sorcerer Class",
        cost: cost(&[u(), r()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![crate::card::EnchantmentSubtype::Class],
            ..Default::default()
        },
        triggered_abilities: vec![
            etb(Effect::Seq(vec![
                Effect::Draw { who: Selector::You, amount: Value::Const(2) },
                Effect::Discard { who: Selector::You, amount: Value::Const(2), random: false },
            ])),
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::All(vec![
                    Predicate::SourceClassLevelAtLeast(3),
                    crate::effect::shortcut::cast_is_instant_or_sorcery(),
                ])),
                effect: Effect::DealDamageFrom {
                    source: Selector::TriggerSource,
                    to: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::InstantsOrSorceriesCastThisTurn(PlayerRef::You),
                },
            },
        ],
        static_abilities: vec![StaticAbility {
            description: "Creatures you control have \"{T}: Add {U} or {R}. Spend this mana only to cast an \
                          instant or sorcery spell or to gain a Class level.\"",
            effect: StaticEffect::WhileClassLevelAtLeast {
                n: 2,
                inner: Box::new(StaticEffect::GrantActivatedAbility {
                    applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    ability: tap_for_mana,
                    condition: None,
                }),
            },
        }],
        activated_abilities: vec![
            level_up(cost(&[u(), r()]), 1),
            level_up(cost(&[generic(3), u(), r()]), 2),
        ],
        ..Default::default()
    }
}

/// Echo of Eons — each player shuffles hand and graveyard into their
/// library and draws seven; flashback {2}{U}.
pub fn echo_of_eons() -> CardDefinition {
    CardDefinition {
        name: "Echo of Eons",
        cost: cost(&[generic(4), u(), u()]),
        card_types: vec![CardType::Sorcery],
        keywords: vec![Keyword::Flashback(cost(&[generic(2), u()]))],
        effect: Effect::Seq(vec![
            Effect::ShuffleHandAndGraveyardIntoLibrary { who: PlayerRef::EachPlayer },
            Effect::Draw { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::Const(7) },
        ]),
        ..Default::default()
    }
}

/// Nine-Lives Familiar — enters with eight revival counters if cast; dying
/// with one, it returns at the next end step with one fewer.
pub fn nine_lives_familiar() -> CardDefinition {
    use crate::card::CounterType;
    let revival = || Value::CountersOn { what: std::sync::Arc::new(Selector::This), kind: CounterType::Revival };
    CardDefinition {
        name: "Nine-Lives Familiar",
        cost: cost(&[generic(1), b(), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Cat]),
        power: 1,
        toughness: 1,
        enters_with_counters: Some((
            CounterType::Revival,
            Value::IfPred {
                pred: Box::new(Predicate::SourceWasCast),
                then: std::sync::Arc::new(Value::Const(8)),
                else_: std::sync::Arc::new(Value::ZERO),
            },
        )),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::SelfSource)
                .with_filter(Predicate::ValueAtLeast(revival(), Value::ONE)),
            // CR 603.7c — the count is fixed as the delayed trigger is made.
            effect: Effect::WithX {
                x: Value::Diff(std::sync::Arc::new(revival()), std::sync::Arc::new(Value::ONE)),
                body: Box::new(Effect::AtNextEndStep {
                    body: Box::new(Effect::If {
                        cond: Predicate::EntityMatches { what: Selector::This, filter: R::InGraveyard },
                        then: Box::new(Effect::Seq(vec![
                            Effect::Move {
                                what: Selector::This,
                                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                            },
                            Effect::AddCounter {
                                what: Selector::This,
                                kind: CounterType::Revival,
                                amount: Value::XFromCost,
                            },
                        ])),
                        else_: Box::new(Effect::Noop),
                    }),
                }),
            },
        }],
        ..Default::default()
    }
}

/// Protean Hydra — enters with X +1/+1 counters; damage to it is prevented
/// and removes that many; each counter removed comes back as two at the next
/// end step.
pub fn protean_hydra() -> CardDefinition {
    use crate::card::{CounterType, StaticAbility, StaticEffect};
    CardDefinition {
        name: "Protean Hydra",
        cost: cost(&[crate::mana::x(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Hydra]),
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::XFromCost)),
        static_abilities: vec![StaticAbility {
            description: "If damage would be dealt to this creature, prevent that damage and remove that many +1/+1 counters from it.",
            effect: StaticEffect::PreventDamageByRemovingCounters {
                kind: CounterType::PlusOnePlusOne,
                single: false,
                even_without: true,
                deal_removed: false,
                or_sacrifice: false,
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CounterRemoved(CounterType::PlusOnePlusOne), EventScope::SelfSource),
            // One trigger per counter (CR 603.2c): the event carries the
            // count, and each counter is two back.
            effect: Effect::WithX {
                x: Value::Times(std::sync::Arc::new(Value::TriggerEventAmount), std::sync::Arc::new(Value::Const(2))),
                body: Box::new(Effect::AtNextEndStep {
                    body: Box::new(Effect::AddCounter {
                        what: Selector::This,
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::XFromCost,
                    }),
                }),
            },
        }],
        ..Default::default()
    }
}

/// Valakut Exploration — landfall exiles your top card, playable while it
/// stays exiled; your end step bins what's left and deals that much to each
/// opponent.
pub fn valakut_exploration() -> CardDefinition {
    use crate::effect::ZoneRef;
    let exiled = || Selector::EachMatching { zone: ZoneRef::Exile, filter: R::ExiledWithSource };
    CardDefinition {
        name: "Valakut Exploration",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                    Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Land },
                ),
                effect: Effect::Seq(vec![
                    Effect::Move {
                        what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE },
                        to: ZoneDest::ExileWithSourceStamp,
                    },
                    Effect::GrantMayPlay {
                        what: Selector::LastMoved,
                        duration: crate::card::MayPlayDuration::WhileExiled,
                        to_owner: false,
                        exile_after: false,
                        pay_own_cost: true,
                        any_color: false,
                    },
                ]),
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                    .with_filter(Predicate::ValueAtLeast(Value::CardsExiledWithSourceCount, Value::ONE)),
                effect: Effect::WithX {
                    x: Value::CardsExiledWithSourceCount,
                    body: Box::new(Effect::Seq(vec![
                        Effect::Move { what: exiled(), to: ZoneDest::Graveyard },
                        Effect::DealDamage { to: Selector::Player(PlayerRef::EachOpponent), amount: Value::XFromCost },
                    ])),
                },
            },
        ],
        ..Default::default()
    }
}

/// The Queen of Dale — each opponent's first noncreature spell each turn
/// makes you recruit (draw, discard; a nonland discard makes a 1/1 Human
/// Soldier).
pub fn the_queen_of_dale() -> CardDefinition {
    let soldier = TokenDefinition {
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Soldier]),
        ..token_1_1("Human Soldier", Color::White, CreatureType::Human)
    };
    CardDefinition {
        name: "The Queen of Dale",
        cost: cost(&[generic(1), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Noble]),
        power: 2,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::OpponentControl).with_filter(Predicate::All(vec![
                Predicate::CastSpellMatches(R::Noncreature),
                Predicate::ValueEquals(Value::NoncreatureSpellsCastThisTurn(PlayerRef::Triggerer), Value::ONE),
            ])),
            effect: Effect::Seq(vec![
                Effect::Draw { who: Selector::You, amount: Value::ONE },
                Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                Effect::If {
                    cond: Predicate::SelectorExists(Selector::DiscardedThisResolution { filter: R::Nonland }),
                    then: Box::new(mint(soldier, Value::ONE)),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        }],
        ..Default::default()
    }
}

/// Liberator, Urza's Battlethopter — flash, flying; colorless and artifact
/// spells have flash for you; a spell you cast with more mana spent than its
/// power grows it.
pub fn liberator_urzas_battlethopter() -> CardDefinition {
    use crate::card::{CounterType, StaticAbility, StaticEffect};
    let outspent = || {
        Predicate::ValueAtLeast(
            Value::CastSpellManaSpent,
            Value::Sum(vec![Value::PowerOf(std::sync::Arc::new(Selector::This)), Value::ONE]),
        )
    };
    CardDefinition {
        name: "Liberator, Urza's Battlethopter",
        cost: cost(&[generic(3)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Thopter]),
        power: 1,
        toughness: 2,
        keywords: vec![Keyword::Flash, Keyword::Flying],
        static_abilities: vec![StaticAbility {
            description: "You may cast colorless spells and artifact spells as though they had flash.",
            effect: StaticEffect::ControllerSpellsHaveFlash { filter: R::Colorless.or(R::Artifact) },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(outspent()),
            // CR 603.4 — asked again against its power as this resolves.
            effect: Effect::If {
                cond: outspent(),
                then: Box::new(Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE }),
                else_: Box::new(Effect::Noop),
            },
        }],
        ..Default::default()
    }
}

/// Ratadrabik of Urborg — vigilance, ward {2}; other Zombies have vigilance;
/// another legendary creature of yours dying leaves a nonlegendary 2/2 black
/// Zombie copy.
pub fn ratadrabik_of_urborg() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let copy = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: Value::ONE,
        source: Selector::TriggerSource,
        extra_creature_types: vec![CreatureType::Zombie],
        extra_card_types: vec![],
        override_pt: Some((2, 2)),
        override_colors: None,
        enters_tapped: false,
        non_legendary: true,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    CardDefinition {
        name: "Ratadrabik of Urborg",
        cost: cost(&[generic(2), w(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Zombie, CreatureType::Wizard]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Vigilance, Keyword::Ward(crate::card::WardCost::Mana(cost(&[generic(2)])))],
        static_abilities: vec![StaticAbility {
            description: "Other Zombies you control have vigilance.",
            effect: StaticEffect::AnthemForFilter {
                filter: R::HasCreatureType(CreatureType::Zombie)
                    .and(R::Creature)
                    .and(R::ControlledByYou)
                    .and(R::OtherThanSource),
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::Vigilance],
                opponents: false,
                all_players: false,
                only_your_turn: false,
                scale_by_counters_on_self: None,
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnotherOfYours).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasSupertype(Supertype::Legendary),
                },
            ),
            effect: Effect::Seq(vec![
                copy,
                Effect::AmendCopiableValues {
                    what: Selector::LastCreatedToken,
                    name: None,
                    set_creature_types: None,
                    add_creature_types: vec![],
                    legendary: false,
                    add_colors: vec![Color::Black],
                    set_card_types: None,
                },
            ]),
        }],
        ..Default::default()
    }
}

/// The Cabbage Merchant — an opponent's noncreature spell makes you a Food;
/// combat damage to you costs a Food; tap two untapped Foods for one mana of
/// any color.
pub fn the_cabbage_merchant() -> CardDefinition {
    use crate::effect::ManaPayload;
    let food = || R::HasArtifactSubtype(crate::card::ArtifactSubtype::Food).and(R::ControlledByYou);
    CardDefinition {
        name: "The Cabbage Merchant",
        cost: cost(&[generic(2), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Citizen]),
        power: 2,
        toughness: 2,
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::OpponentControl)
                    .with_filter(Predicate::CastSpellMatches(R::Noncreature)),
                effect: mint(crabomination_base::tokens::food_token(), Value::ONE),
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::ControllerDealtCombatDamage, EventScope::SelfSource),
                effect: Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: food().and(R::IsToken) },
            },
        ],
        activated_abilities: vec![ActivatedAbility {
            tap_others_cost: Some((food().and(R::Untapped), 2)),
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyColors(Value::ONE) },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Koth, the Geomancer — reach; landfall deals 1 to each opponent, and a
/// Mountain adds {R}.
pub fn koth_the_geomancer() -> CardDefinition {
    CardDefinition {
        name: "Koth, the Geomancer",
        cost: cost(&[generic(2), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Warrior]),
        power: 3,
        toughness: 2,
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![crate::effect::shortcut::landfall(Effect::Seq(vec![
            Effect::DealDamage { to: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE },
            Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasLandType(crate::card::LandType::Mountain),
                },
                then: Box::new(Effect::AddMana {
                    who: PlayerRef::You,
                    pool: crate::effect::ManaPayload::Colors(vec![Color::Red]),
                }),
                else_: Box::new(Effect::Noop),
            },
        ]))],
        ..Default::default()
    }
}

/// Gaea's Gift — a +1/+1 counter, then reach, trample, hexproof and
/// indestructible until end of turn, on a creature you control.
pub fn gaeas_gift() -> CardDefinition {
    CardDefinition {
        name: "Gaea's Gift",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::AddCounter {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                kind: crate::card::CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
            Effect::GrantKeywords {
                what: Selector::Target(0),
                keywords: vec![Keyword::Reach, Keyword::Trample, Keyword::Hexproof, Keyword::Indestructible],
                duration: Duration::EndOfTurn,
            },
        ]),
        ..Default::default()
    }
}

/// Conflux — tutor one card of each color.
pub fn conflux() -> CardDefinition {
    CardDefinition {
        name: "Conflux",
        cost: cost(&[generic(3), w(), u(), b(), r(), g()]),
        card_types: vec![CardType::Sorcery],
        effect: crate::effect::shortcut::one_search(Effect::Seq(
            [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green]
                .into_iter()
                .map(|c| Effect::Search {
                    who: PlayerRef::You,
                    filter: R::HasColor(c),
                    to: ZoneDest::Hand(PlayerRef::You),
                })
                .collect(),
        )),
        ..Default::default()
    }
}

/// Underrealm Lich — your draws become "look at the top three, keep one, the
/// rest into your graveyard"; pay 4 life for indestructible (and tap it).
pub fn underrealm_lich() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Underrealm Lich",
        cost: cost(&[generic(3), b(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Zombie, CreatureType::Elf, CreatureType::Shaman]),
        power: 4,
        toughness: 3,
        static_abilities: vec![StaticAbility {
            description: "If you would draw a card, instead look at the top three cards of your library, then \
                          put one into your hand and the rest into your graveyard.",
            effect: StaticEffect::ReplaceDrawWithLookN { count: 3, rest_to_graveyard: true },
        }],
        activated_abilities: vec![ActivatedAbility {
            life_cost: 4,
            effect: Effect::Seq(vec![
                Effect::GrantKeyword { what: Selector::This, keyword: Keyword::Indestructible, duration: Duration::EndOfTurn },
                Effect::Tap { what: Selector::This },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Eruth, Tormented Prophet — your draws become "exile the top two, play
/// them this turn".
pub fn eruth_tormented_prophet() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Eruth, Tormented Prophet",
        cost: cost(&[generic(1), u(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Wizard]),
        power: 2,
        toughness: 4,
        static_abilities: vec![StaticAbility {
            description: "If you would draw a card, exile the top two cards of your library instead. You may \
                          play those cards this turn.",
            effect: StaticEffect::ReplaceDrawWithImpulse { count: 2 },
        }],
        ..Default::default()
    }
}

/// Liesa, Forgotten Archangel — flying, lifelink; another nontoken creature
/// of yours dying returns to hand at the next end step; an opponent's dying
/// creature is exiled instead.
pub fn liesa_forgotten_archangel() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Liesa, Forgotten Archangel",
        cost: cost(&[generic(2), w(), w(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Angel]),
        power: 4,
        toughness: 5,
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        static_abilities: vec![StaticAbility {
            description: "If a creature an opponent controls would die, exile it instead.",
            effect: StaticEffect::ExileDyingOpponentCreatures { when_you_do: None, tokens_too: true },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnotherOfYours)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::NotToken }),
            effect: Effect::ReturnToOwnersHandAtNextEndStep { what: Selector::TriggerSource },
        }],
        ..Default::default()
    }
}

/// Virtue of Strength // Garenbrig Growth — basic lands you tap make three
/// times the mana; the adventure returns a creature or land card to hand.
pub fn virtue_of_strength() -> CardDefinition {
    use crate::card::{Adventure, StaticAbility, StaticEffect};
    CardDefinition {
        name: "Virtue of Strength",
        cost: cost(&[generic(5), g(), g()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "If you tap a basic land for mana, it produces three times as much of that mana instead.",
            effect: StaticEffect::BasicLandManaTripled,
        }],
        adventure: Some(Box::new(Adventure {
            name: "Garenbrig Growth",
            cost: cost(&[g()]),
            card_types: vec![CardType::Sorcery],
            effect: Effect::Move {
                what: target_filtered(R::Creature.or(R::Land).from_your_graveyard()),
                to: ZoneDest::Hand(PlayerRef::You),
            },
        })),
        ..Default::default()
    }
}

/// Deathgreeter — another creature dying may gain you 1 life.
pub fn deathgreeter() -> CardDefinition {
    CardDefinition {
        name: "Deathgreeter",
        cost: cost(&[b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Shaman]),
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer)
                .with_filter(Predicate::Not(Box::new(Predicate::TriggerSourceIsSelf))),
            effect: Effect::MayDo {
                description: "Gain 1 life?".into(),
                body: Box::new(Effect::GainLife { who: Selector::You, amount: Value::ONE }),
            },
        }],
        ..Default::default()
    }
}

/// Virulent Emissary — deathtouch; another creature of yours entering gains
/// you 1 life.
pub fn virulent_emissary() -> CardDefinition {
    CardDefinition {
        name: "Virulent Emissary",
        cost: cost(&[g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Assassin]),
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnotherOfYours)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature }),
            effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
        }],
        ..Default::default()
    }
}

/// "Discard a card: this creature gets +1/+1 until end of turn."
fn discard_pump() -> ActivatedAbility {
    ActivatedAbility {
        discard_cost: Some((R::Any, 1)),
        effect: Effect::PumpPT {
            what: Selector::This,
            power: Value::ONE,
            toughness: Value::ONE,
            duration: Duration::EndOfTurn,
        },
        ..Default::default()
    }
}

/// Noose Constrictor — reach; discard a card for +1/+1.
pub fn noose_constrictor() -> CardDefinition {
    CardDefinition {
        name: "Noose Constrictor",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Snake]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Reach],
        activated_abilities: vec![discard_pump()],
        ..Default::default()
    }
}

/// Oblivion Crown — flash Aura: enchanted creature discards cards for +1/+1.
pub fn oblivion_crown() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Oblivion Crown",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![crate::card::EnchantmentSubtype::Aura],
            ..Default::default()
        },
        keywords: vec![Keyword::Flash],
        effect: Effect::Attach { what: Selector::This, to: target_filtered(R::Creature) },
        static_abilities: vec![StaticAbility {
            description: "Enchanted creature has \"Discard a card: This creature gets +1/+1 until end of turn.\"",
            effect: StaticEffect::GrantActivatedAbility {
                applies_to: Selector::AttachedTo(std::sync::Arc::new(Selector::This)),
                ability: discard_pump(),
                condition: None,
            },
        }],
        ..Default::default()
    }
}

/// Ancestral Statue — entering returns a nonland permanent you control to
/// its owner's hand.
pub fn ancestral_statue() -> CardDefinition {
    CardDefinition {
        name: "Ancestral Statue",
        cost: cost(&[generic(4)]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Golem]),
        power: 3,
        toughness: 4,
        triggered_abilities: vec![etb(Effect::ReturnOneYouControl { filter: R::Nonland, keep_best: false })],
        ..Default::default()
    }
}

/// Rattleclaw Mystic — taps for {G}, {U} or {R}; morph {2}; turned face up,
/// adds {G}{U}{R}.
pub fn rattleclaw_mystic() -> CardDefinition {
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Rattleclaw Mystic",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Shaman]),
        power: 2,
        toughness: 1,
        keywords: vec![Keyword::Morph(cost(&[generic(2)]))],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::OfColors(vec![Color::Green, Color::Blue, Color::Red], Value::ONE),
            },
            ..Default::default()
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::TurnedFaceUp, EventScope::SelfSource),
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![Color::Green, Color::Blue, Color::Red]),
            },
        }],
        ..Default::default()
    }
}

/// Basal Sliver — every Sliver has "Sacrifice this permanent: Add {B}{B}."
pub fn basal_sliver() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Basal Sliver",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Sliver]),
        power: 2,
        toughness: 2,
        static_abilities: vec![StaticAbility {
            description: "All Slivers have \"Sacrifice this permanent: Add {B}{B}.\"",
            effect: StaticEffect::GrantActivatedAbility {
                applies_to: Selector::EachPermanent(R::HasCreatureType(CreatureType::Sliver)),
                ability: ActivatedAbility {
                    sac_cost: true,
                    effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Black, Color::Black]) },
                    ..Default::default()
                },
                condition: None,
            },
        }],
        ..Default::default()
    }
}

/// Training Grounds — your creatures' activated abilities cost {2} less, to
/// no less than one mana.
pub fn training_grounds() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Training Grounds",
        cost: cost(&[u()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Activated abilities of creatures you control cost {2} less to activate. This effect \
                          can't reduce the mana in that cost to less than one mana.",
            effect: StaticEffect::YourCreatureActivatedAbilitiesCostLess { amount: 2 },
        }],
        ..Default::default()
    }
}

/// Circle of Flame — a creature without flying attacking you or your
/// planeswalker takes 1 damage.
pub fn circle_of_flame() -> CardDefinition {
    CardDefinition {
        name: "Circle of Flame",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::ControllerAttackedByOpponent).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Not(std::sync::Arc::new(R::HasKeyword(Keyword::Flying))),
                },
            ),
            effect: Effect::DealDamage { to: Selector::TriggerSource, amount: Value::ONE },
        }],
        ..Default::default()
    }
}

/// Smash to Dust — destroy an artifact or a defender, or 1 damage to each
/// creature your opponents control.
pub fn smash_to_dust() -> CardDefinition {
    CardDefinition {
        name: "Smash to Dust",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::ChooseMode(vec![
            Effect::Destroy { what: target_filtered(R::Artifact) },
            Effect::Destroy { what: target_filtered(R::Creature.and(R::HasKeyword(Keyword::Defender))) },
            Effect::DealDamage {
                to: Selector::EachPermanent(R::Creature.and(R::ControlledByOpponent)),
                amount: Value::ONE,
            },
        ]),
        ..Default::default()
    }
}

/// Starnheim Courser — flying; artifact and enchantment spells cost {1}
/// less.
pub fn starnheim_courser() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Starnheim Courser",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Pegasus]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Flying],
        static_abilities: vec![StaticAbility {
            description: "Artifact and enchantment spells you cast cost {1} less to cast.",
            effect: StaticEffect::CostReduction { filter: R::Artifact.or(R::Enchantment), amount: 1 },
        }],
        ..Default::default()
    }
}

/// Diabolic Revelation — {X}{3}{B}{B} Sorcery. Search your library for up to
/// X cards, put them into your hand, then shuffle.
pub fn diabolic_revelation() -> CardDefinition {
    use crate::mana::x;
    CardDefinition {
        name: "Diabolic Revelation",
        cost: cost(&[x(), generic(3), b(), b()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::SearchUpToN {
            who: PlayerRef::You,
            filter: R::Any,
            to: ZoneDest::Hand(PlayerRef::You),
            count: Value::XFromCost,
        },
        ..Default::default()
    }
}

/// Gelatinous Genesis — {X}{X}{G} Sorcery. Create X X/X green Ooze creature
/// tokens.
pub fn gelatinous_genesis() -> CardDefinition {
    use crate::mana::x;
    CardDefinition {
        name: "Gelatinous Genesis",
        cost: cost(&[x(), x(), g()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::XFromCost,
            definition: Arc::new(TokenDefinition {
                name: "Ooze".into(),
                power: 0,
                toughness: 0,
                card_types: vec![CardType::Creature],
                colors: vec![Color::Green],
                subtypes: creature_types(vec![CreatureType::Ooze]),
                dynamic_pt: Some((Value::XFromCost, Value::XFromCost)),
                ..Default::default()
            }),
        },
        ..Default::default()
    }
}

/// Children of Korlis — {W} 1/1. Sacrifice it: you gain life equal to the
/// life you've lost this turn.
pub fn children_of_korlis() -> CardDefinition {
    CardDefinition {
        name: "Children of Korlis",
        cost: cost(&[w()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Rebel, CreatureType::Cleric]),
        power: 1,
        toughness: 1,
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::GainLife {
                who: Selector::You,
                amount: Value::LifeLostThisTurn(PlayerRef::You),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Rodolf Duskbringer — {5}{B} 4/4 flying, deathtouch, lifelink. Gaining
/// life makes it indestructible this turn; at your end step you may pay
/// {1}{W/B} to return a creature card with mana value up to the life you
/// gained this turn from your graveyard to the battlefield.
pub fn rodolf_duskbringer() -> CardDefinition {
    CardDefinition {
        name: "Rodolf Duskbringer",
        cost: cost(&[generic(5), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Vampire, CreatureType::Angel]),
        power: 4,
        toughness: 4,
        keywords: vec![Keyword::Flying, Keyword::Deathtouch, Keyword::Lifelink],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::LifeGained, EventScope::YourControl),
                effect: Effect::GrantKeyword {
                    what: Selector::This,
                    keyword: Keyword::Indestructible,
                    duration: Duration::EndOfTurn,
                },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
                effect: Effect::MayPay {
                    description: "Pay {1}{W/B} to return a creature card?".into(),
                    mana_cost: cost(&[generic(1), hybrid(Color::White, Color::Black)]),
                    body: Box::new(Effect::Reflexive {
                        body: Box::new(Effect::Move {
                            what: target_filtered(
                                R::Creature.and(R::InYourGraveyard).and(R::ManaValueAtMostLifeGainedThisTurn),
                            ),
                            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                        }),
                    }),
                    else_: None,
                },
            },
        ],
        ..Default::default()
    }
}

/// Tor Wauki the Younger — {3}{B}{R} 3/3 reach, lifelink. Your other
/// sources' noncombat damage gets +1; casting an instant or sorcery shoots
/// any target for 2.
pub fn tor_wauki_the_younger() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Tor Wauki the Younger",
        cost: cost(&[generic(3), b(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Archer]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Reach, Keyword::Lifelink],
        static_abilities: vec![StaticAbility {
            description: "If another source you control would deal noncombat damage to a permanent or player, it deals that much damage plus 1 instead.",
            effect: StaticEffect::NoncombatDamageFromOtherSourcesBonus { amount: 1 },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(crate::effect::shortcut::cast_is_instant_or_sorcery()),
            effect: Effect::DealDamage { to: target_filtered(R::any_target()), amount: Value::Const(2) },
        }],
        ..Default::default()
    }
}

/// Linvala, Keeper of Silence — {2}{W}{W} 3/4 flying. Activated abilities of
/// creatures your opponents control can't be activated.
pub fn linvala_keeper_of_silence() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Linvala, Keeper of Silence",
        cost: cost(&[generic(2), w(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Angel]),
        power: 3,
        toughness: 4,
        keywords: vec![Keyword::Flying],
        static_abilities: vec![StaticAbility {
            description: "Activated abilities of creatures your opponents control can't be activated.",
            effect: StaticEffect::OpponentsCreatureAbilitiesLocked,
        }],
        ..Default::default()
    }
}

/// Jin-Gitaxias, Progress Tyrant — {5}{U}{U} 5/5. Once each turn, copy your
/// artifact, instant, or sorcery spell (a permanent copy becomes a token,
/// CR 707.10f); once each turn, counter an opponent's.
pub fn jin_gitaxias_progress_tyrant() -> CardDefinition {
    let ais = || {
        Predicate::CastSpellMatches(
            R::HasCardType(CardType::Artifact)
                .or(R::HasCardType(CardType::Instant))
                .or(R::HasCardType(CardType::Sorcery)),
        )
    };
    CardDefinition {
        name: "Jin-Gitaxias, Progress Tyrant",
        cost: cost(&[generic(5), u(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Praetor]),
        power: 5,
        toughness: 5,
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(ais()).once_per_turn(),
                effect: Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: Value::ONE },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::OpponentControl).with_filter(ais()).once_per_turn(),
                effect: Effect::CounterSpell { what: Selector::TriggerSource },
            },
        ],
        ..Default::default()
    }
}

/// Cerulean Wisps — {U} Instant. Target creature becomes blue until end of
/// turn; untap it. Draw a card.
pub fn cerulean_wisps() -> CardDefinition {
    CardDefinition {
        name: "Cerulean Wisps",
        cost: cost(&[u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::BecomeColor {
                what: target_filtered(R::Creature),
                colors: vec![Color::Blue],
                duration: Duration::EndOfTurn,
                additive: false,
            },
            Effect::Untap { what: Selector::Target(0), up_to: None },
            Effect::Draw { who: Selector::You, amount: Value::ONE },
        ]),
        ..Default::default()
    }
}

/// Phylath, World Sculptor — {4}{R}{G} 5/5. ETB: a 0/1 Plant per basic land
/// you control; landfall: four +1/+1 counters on target Plant you control.
pub fn phylath_world_sculptor() -> CardDefinition {
    use crate::card::CounterType;
    use crate::effect::shortcut::landfall;
    CardDefinition {
        name: "Phylath, World Sculptor",
        cost: cost(&[generic(4), r(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elemental]),
        power: 5,
        toughness: 5,
        triggered_abilities: vec![
            etb(Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(
                    R::Land.and(R::HasSupertype(Supertype::Basic)).and(R::ControlledByYou),
                ))),
                definition: Arc::new(TokenDefinition {
                    name: "Plant".into(),
                    power: 0,
                    toughness: 1,
                    card_types: vec![CardType::Creature],
                    colors: vec![Color::Green],
                    subtypes: creature_types(vec![CreatureType::Plant]),
                    ..Default::default()
                }),
            }),
            landfall(Effect::AddCounter {
                what: target_filtered(R::HasCreatureType(CreatureType::Plant).and(R::ControlledByYou)),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::Const(4),
            }),
        ],
        ..Default::default()
    }
}

/// Nissa, Vital Force — {3}{G}{G}, loyalty 5. +1: untap target land you
/// control; until your next turn it's a 5/5 Elemental with haste. −3: return
/// a permanent card from your graveyard to hand. −6: emblem "whenever a land
/// you control enters, you may draw a card."
pub fn nissa_vital_force() -> CardDefinition {
    use crate::card::{LoyaltyAbility, PlaneswalkerSubtype};
    CardDefinition {
        name: "Nissa, Vital Force",
        cost: cost(&[generic(3), g(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Nissa], ..Default::default() },
        base_loyalty: 5,
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: Effect::Seq(vec![
                    Effect::Untap { what: target_filtered(R::Land.and(R::ControlledByYou)), up_to: None },
                    Effect::BecomeCreature {
                        what: Selector::Target(0),
                        power: Value::Const(5),
                        toughness: Value::Const(5),
                        creature_types: vec![CreatureType::Elemental],
                        keywords: vec![Keyword::Haste],
                        duration: Duration::UntilNextTurn,
                    },
                ]),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -3,
                effect: Effect::Move {
                    what: target_filtered(R::Permanent.and(R::InYourGraveyard)),
                    to: ZoneDest::Hand(PlayerRef::You),
                },
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -6,
                effect: Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Nissa, Vital Force".into(),
                    triggered: vec![crate::effect::shortcut::landfall(Effect::MayDo {
                        description: "Draw a card?".into(),
                        body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                    })],
                    statics: vec![],
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Nissa of Shadowed Boughs — {2}{B}{G}, loyalty 4. Landfall adds a loyalty
/// counter. +1: untap target land you control; you may make it a 3/3 haste,
/// menace Elemental until end of turn. −5: you may put a creature card with
/// mana value up to your land count from your hand or graveyard onto the
/// battlefield with two +1/+1 counters (placed as it lands, not an
/// enters-with replacement).
pub fn nissa_of_shadowed_boughs() -> CardDefinition {
    use crate::card::{CounterType, LoyaltyAbility, PlaneswalkerSubtype, Zone};
    use crate::effect::shortcut::{choose_one_then, chosen_one, landfall};
    let creature_cards = || {
        let card = |zone| Selector::CardsInZone {
            who: PlayerRef::You,
            zone,
            filter: R::Creature.and(R::ManaValueAtMostYourCount(std::sync::Arc::new(R::Land))),
        };
        Selector::Both(std::sync::Arc::new(card(Zone::Hand)), std::sync::Arc::new(card(Zone::Graveyard)))
    };
    CardDefinition {
        name: "Nissa of Shadowed Boughs",
        cost: cost(&[generic(2), b(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Nissa], ..Default::default() },
        base_loyalty: 4,
        triggered_abilities: vec![landfall(Effect::AddCounter {
            what: Selector::This,
            kind: CounterType::Loyalty,
            amount: Value::ONE,
        })],
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: Effect::Seq(vec![
                    Effect::Untap { what: target_filtered(R::Land.and(R::ControlledByYou)), up_to: None },
                    Effect::MayDo {
                        description: "Make it a 3/3 Elemental with haste and menace?".into(),
                        body: Box::new(Effect::BecomeCreature {
                            what: Selector::Target(0),
                            power: Value::Const(3),
                            toughness: Value::Const(3),
                            creature_types: vec![CreatureType::Elemental],
                            keywords: vec![Keyword::Haste, Keyword::Menace],
                            duration: Duration::EndOfTurn,
                        }),
                    },
                ]),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -5,
                effect: Effect::If {
                    cond: Predicate::SelectorExists(creature_cards()),
                    then: Box::new(Effect::MayDo {
                        description: "Put a creature card from your hand or graveyard onto the battlefield?".into(),
                        body: Box::new(choose_one_then(
                            creature_cards(),
                            PlayerRef::You,
                            Effect::Seq(vec![
                                Effect::Move {
                                    what: chosen_one(),
                                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                                },
                                Effect::AddCounter {
                                    what: Selector::LastMoved,
                                    kind: CounterType::PlusOnePlusOne,
                                    amount: Value::Const(2),
                                },
                            ]),
                        )),
                    }),
                    else_: Box::new(Effect::Noop),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Mikaeus, the Unhallowed — {3}{B}{B}{B} 5/5 intimidate. A Human that
/// damages you is destroyed (opponents' Humans: the `OpponentSourceDamagedYou`
/// scope; a Human of your own hitting you is not covered). Other non-Human
/// creatures you control get +1/+1 and have undying.
pub fn mikaeus_the_unhallowed() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Mikaeus, the Unhallowed",
        cost: cost(&[generic(3), b(), b(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Zombie, CreatureType::Cleric]),
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Intimidate],
        triggered_abilities: vec![TriggeredAbility {
            // "a Human deals damage to you" — your own Humans too (2018-12-07 ruling).
            event: EventSpec::new(EventKind::PlayerDamaged, EventScope::SourceDamagedYou).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCreatureType(CreatureType::Human),
                },
            ),
            effect: Effect::Destroy { what: Selector::TriggerSource },
        }],
        static_abilities: vec![StaticAbility {
            description: "Other non-Human creatures you control get +1/+1 and have undying.",
            effect: StaticEffect::AnthemForFilter {
                filter: R::Creature
                    .and(R::OtherThanSource)
                    .and(R::Not(std::sync::Arc::new(R::HasCreatureType(CreatureType::Human)))),
                power: 1,
                toughness: 1,
                keywords: vec![Keyword::Undying],
                opponents: false,
                all_players: false,
                only_your_turn: false,
                scale_by_counters_on_self: None,
            },
        }],
        ..Default::default()
    }
}

/// Lich's Mastery — {3}{B}{B}{B} legendary enchantment, hexproof. You can't
/// lose the game; gaining life draws that many; each 1 life lost exiles a
/// permanent you control or a card from your hand or graveyard (graveyard
/// cards offered first); leaving the battlefield loses you the game.
pub fn lichs_mastery() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect, Zone};
    use crate::effect::shortcut::{choose_some_then, chosen_one};
    let card = |zone| Selector::CardsInZone { who: PlayerRef::You, zone, filter: R::Any };
    let fodder = Selector::Both(
        std::sync::Arc::new(card(Zone::Graveyard)),
        std::sync::Arc::new(Selector::Both(
            std::sync::Arc::new(card(Zone::Hand)),
            std::sync::Arc::new(Selector::EachPermanent(R::Permanent.and(R::ControlledByYou))),
        )),
    );
    CardDefinition {
        name: "Lich's Mastery",
        cost: cost(&[generic(3), b(), b(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Enchantment],
        keywords: vec![Keyword::Hexproof],
        static_abilities: vec![StaticAbility {
            description: "You can't lose the game.",
            effect: StaticEffect::ControllerCantLose,
        }],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::LifeGained, EventScope::YourControl),
                effect: Effect::Draw { who: Selector::You, amount: Value::TriggerEventAmount },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::LifeLost, EventScope::YourControl),
                effect: choose_some_then(
                    fodder,
                    PlayerRef::You,
                    Value::TriggerEventAmount,
                    false,
                    Effect::Move { what: chosen_one(), to: ZoneDest::Exile },
                ),
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
                effect: Effect::LoseGame { who: PlayerRef::You },
            },
        ],
        ..Default::default()
    }
}

/// Talion, the Kindly Lord — {2}{U}{B} 3/4 flying. As it enters, choose a
/// number from 1 to 10; whenever an opponent casts a spell with that mana
/// value, power, or toughness, they lose 2 life and you draw a card.
pub fn talion_the_kindly_lord() -> CardDefinition {
    let spell_stat_is_chosen = |stat: Value| Predicate::ValueEquals(stat, Value::ChosenNumberOfSource);
    let spell = || std::sync::Arc::new(Selector::TriggerSource);
    CardDefinition {
        name: "Talion, the Kindly Lord",
        cost: cost(&[generic(2), u(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Faerie, CreatureType::Noble]),
        power: 3,
        toughness: 4,
        keywords: vec![Keyword::Flying],
        as_enters_effect: Some(Effect::ChooseNumberForSource { max: 10, pays_life: false, min: 1, own_creature_pt: false }),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::OpponentControl).with_filter(Predicate::Any(vec![
                spell_stat_is_chosen(Value::ManaValueOf(spell())),
                spell_stat_is_chosen(Value::PowerOf(spell())),
                spell_stat_is_chosen(Value::ToughnessOf(spell())),
            ])),
            effect: Effect::Seq(vec![
                Effect::LoseLife { who: Selector::Player(PlayerRef::Triggerer), amount: Value::Const(2) },
                Effect::Draw { who: Selector::You, amount: Value::ONE },
            ]),
        }],
        ..Default::default()
    }
}

/// Ruthless Technomancer — {3}{B} 2/4. ETB: you may sacrifice another
/// creature for Treasures equal to its power. {2}{B}, sacrifice X artifacts
/// (X ≥ 1): return a creature card with power X or less from your graveyard
/// to the battlefield.
pub fn ruthless_technomancer() -> CardDefinition {
    CardDefinition {
        name: "Ruthless Technomancer",
        cost: cost(&[generic(3), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Wizard]),
        power: 2,
        toughness: 4,
        triggered_abilities: vec![etb(Effect::MaySacrifice {
            description: "Sacrifice another creature for Treasures equal to its power?".into(),
            filter: R::Creature.and(R::OtherThanSource),
            count: Value::ONE,
            then: Box::new(mint(crabomination_base::tokens::treasure_token(), Value::SacrificedPower)),
            else_: None,
        })],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), b()]),
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Artifact, 1)),
            sac_other_x: true,
            x_nonzero: true,
            effect: Effect::Move {
                what: target_filtered(R::Creature.and(R::InYourGraveyard).and(R::PowerAtMostXFromCost)),
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Gold-Forged Thopteryx — {W}{U} 1/3 flying, lifelink artifact creature.
/// Each legendary permanent you control has ward {2}.
pub fn gold_forged_thopteryx() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect, WardCost};
    CardDefinition {
        name: "Gold-Forged Thopteryx",
        cost: cost(&[w(), u()]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Dinosaur, CreatureType::Thopter]),
        power: 1,
        toughness: 3,
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        static_abilities: vec![StaticAbility {
            description: "Each legendary permanent you control has ward {2}.",
            effect: StaticEffect::GrantKeyword {
                applies_to: Selector::EachPermanent(R::HasSupertype(Supertype::Legendary).and(R::ControlledByYou)),
                keyword: Keyword::Ward(WardCost::Mana(cost(&[generic(2)]))),
            },
        }],
        ..Default::default()
    }
}

/// Will, Scion of Peace — {1}{W}{U} 2/4 vigilance. {T} (sorcery speed):
/// white and/or blue spells you cast this turn cost {X} less, X = the life
/// you gained this turn, fixed as it resolves (the Rowan, Scion of War
/// ruling).
pub fn will_scion_of_peace() -> CardDefinition {
    CardDefinition {
        name: "Will, Scion of Peace",
        cost: cost(&[generic(1), w(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Wizard]),
        power: 2,
        toughness: 4,
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sorcery_speed: true,
            effect: Effect::SpellsCostLessThisTurnByValue {
                filter: R::HasColor(Color::White).or(R::HasColor(Color::Blue)),
                amount: Value::LifeGainedThisTurn(PlayerRef::You),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Emiel the Blessed — {2}{W}{W} 4/4 Unicorn. {3}: blink another target
/// creature you control. Whenever another creature you control enters, you
/// may pay {G/W} for a +1/+1 counter on it (two if it's a Unicorn).
pub fn emiel_the_blessed() -> CardDefinition {
    use crate::card::CounterType;
    let counters = |n: i32| Effect::AddCounter {
        what: Selector::TriggerSource,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    };
    CardDefinition {
        name: "Emiel the Blessed",
        cost: cost(&[generic(2), w(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Unicorn]),
        power: 4,
        toughness: 4,
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            effect: Effect::ExileAndReturnToOwner {
                what: target_filtered(R::Creature.and(R::ControlledByYou).and(R::OtherThanSource)),
            },
            ..Default::default()
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature.and(R::OtherThanSource) },
            ),
            effect: Effect::MayPay {
                description: "Pay {G/W} for a +1/+1 counter?".into(),
                mana_cost: cost(&[hybrid(Color::Green, Color::White)]),
                body: Box::new(Effect::If {
                    cond: Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::HasCreatureType(CreatureType::Unicorn),
                    },
                    then: Box::new(counters(2)),
                    else_: Box::new(counters(1)),
                }),
                else_: None,
            },
        }],
        ..Default::default()
    }
}

/// Misthollow Griffin — {2}{U}{U} 3/3 flying; may be cast from exile.
pub fn misthollow_griffin() -> CardDefinition {
    CardDefinition {
        name: "Misthollow Griffin",
        cost: cost(&[generic(2), u(), u()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Griffin]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Flying, Keyword::ExileCast],
        ..Default::default()
    }
}

/// Mnemonic Deluge — {6}{U}{U}{U} Sorcery. Exile target instant or sorcery
/// card from a graveyard; cast up to three copies of it free (CR 707.12).
/// Exile Mnemonic Deluge.
pub fn mnemonic_deluge() -> CardDefinition {
    use crate::card::Zone;
    let free_copy = || Effect::CastWithoutPayingImmediate {
        what: Selector::LastMoved,
        source_zone: Zone::Exile,
        exile_after: false,
        copy: true,
        reduce_generic: 0,
        pay_own_cost: false,
    };
    CardDefinition {
        name: "Mnemonic Deluge",
        cost: cost(&[generic(6), u(), u(), u()]),
        card_types: vec![CardType::Sorcery],
        exile_on_resolve: true,
        effect: Effect::Seq(vec![
            Effect::Move {
                what: target_filtered(
                    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)).and(R::InGraveyard),
                ),
                to: ZoneDest::Exile,
            },
            free_copy(),
            free_copy(),
            free_copy(),
        ]),
        ..Default::default()
    }
}

/// Cultivator Colossus — {4}{G}{G}{G} */* trample, P/T = lands you control.
/// ETB: you may put a land card from your hand onto the battlefield tapped;
/// if you do, draw a card and repeat — one entry pass a land (CR 603.2).
pub fn cultivator_colossus() -> CardDefinition {
    use crate::card::DynamicPt;
    let process = Effect::RepeatWhile {
        body: Box::new(Effect::Seq(vec![
            Effect::ClearLastMoved,
            Effect::PutFromHandOntoBattlefield {
                who: PlayerRef::You,
                filter: R::Land,
                count: Value::ONE,
                tapped: true,
                haste: false,
                sacrifice_eot: false,
                return_eot: false,
                then: Some(Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE })),
            },
        ])),
        again: Predicate::EntityMatches { what: Selector::LastMoved, filter: R::OnBattlefield },
        max: u32::MAX,
    };
    CardDefinition {
        name: "Cultivator Colossus",
        cost: cost(&[generic(4), g(), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Plant, CreatureType::Beast]),
        keywords: vec![Keyword::Trample],
        dynamic_pt: Some(DynamicPt::LandsControlled { base: 0 }),
        triggered_abilities: vec![etb(process)],
        ..Default::default()
    }
}

/// Iridescent Hornbeetle — {4}{G} 3/4. At your end step, a 1/1 Insect for
/// each +1/+1 counter you put on creatures you control this turn.
pub fn iridescent_hornbeetle() -> CardDefinition {
    CardDefinition {
        name: "Iridescent Hornbeetle",
        cost: cost(&[generic(4), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Insect]),
        power: 3,
        toughness: 4,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
            effect: mint(
                token_1_1("Insect", Color::Green, CreatureType::Insect),
                Value::PlusOneCountersPutOnYourCreaturesThisTurn(PlayerRef::You),
            ),
        }],
        ..Default::default()
    }
}

/// South Wind Avatar — {3}{B} 3/4 deathtouch. Another creature of yours
/// dying gains you its toughness; each life gain drains each opponent 1.
pub fn south_wind_avatar() -> CardDefinition {
    CardDefinition {
        name: "South Wind Avatar",
        cost: cost(&[generic(3), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Snake, CreatureType::Spirit, CreatureType::Avatar]),
        power: 3,
        toughness: 4,
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::CreatureDied, EventScope::AnotherOfYours),
                effect: Effect::GainLife {
                    who: Selector::You,
                    amount: Value::ToughnessOf(std::sync::Arc::new(Selector::TriggerSource)),
                },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::LifeGained, EventScope::YourControl),
                effect: Effect::LoseLife { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE },
            },
        ],
        ..Default::default()
    }
}

/// Mirkwood Spider — {G} 1/1 deathtouch Spider. Attacking, it gives target
/// legendary creature you control deathtouch until end of turn.
pub fn mirkwood_spider() -> CardDefinition {
    CardDefinition {
        name: "Mirkwood Spider",
        cost: cost(&[g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Spider]),
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![on_attack(Effect::GrantKeyword {
            what: target_filtered(R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::ControlledByYou)),
            keyword: Keyword::Deathtouch,
            duration: Duration::EndOfTurn,
        })],
        ..Default::default()
    }
}

/// Oakhame Adversary — {3}{G} 2/3 deathtouch; {2} less if an opponent
/// controls a green permanent; combat damage to a player draws a card.
pub fn oakhame_adversary() -> CardDefinition {
    CardDefinition {
        name: "Oakhame Adversary",
        cost: cost(&[generic(3), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Warrior]),
        power: 2,
        toughness: 3,
        keywords: vec![Keyword::Deathtouch],
        self_cost_reduction_if: Some((
            Predicate::SelectorExists(Selector::EachPermanent(R::HasColor(Color::Green).and(R::ControlledByOpponent))),
            2,
        )),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
        }],
        ..Default::default()
    }
}

/// Tajuru Blightblade — {G} 1/1 deathtouch Elf Rogue.
pub fn tajuru_blightblade() -> CardDefinition {
    CardDefinition {
        name: "Tajuru Blightblade",
        cost: cost(&[g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Rogue]),
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Deathtouch],
        ..Default::default()
    }
}

/// Dreadmaw's Ire — {R} Instant. Target attacking creature gets +2/+2 and
/// trample, and "deals combat damage to a player: destroy target artifact
/// that player controls," until end of turn.
pub fn dreadmaws_ire() -> CardDefinition {
    let target = || Selector::TargetFiltered { slot: 0, filter: R::Creature.and(R::IsAttacking) };
    CardDefinition {
        name: "Dreadmaw's Ire",
        cost: cost(&[r()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::PumpPT { what: target(), power: Value::Const(2), toughness: Value::Const(2), duration: Duration::EndOfTurn },
            Effect::GrantKeyword { what: target(), keyword: Keyword::Trample, duration: Duration::EndOfTurn },
            Effect::GrantTriggeredAbility {
                what: target(),
                trigger: Box::new(TriggeredAbility {
                    event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
                    effect: Effect::Destroy { what: target_filtered(R::Artifact.and(R::ControlledByDefendingPlayer)) },
                }),
                duration: Duration::EndOfTurn,
            },
        ]),
        ..Default::default()
    }
}

/// Sheltering Light — {W} Instant. Target creature gains indestructible
/// until end of turn. Scry 1.
pub fn sheltering_light() -> CardDefinition {
    CardDefinition {
        name: "Sheltering Light",
        cost: cost(&[w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::GrantKeyword {
                what: target_filtered(R::Creature),
                keyword: Keyword::Indestructible,
                duration: Duration::EndOfTurn,
            },
            Effect::Scry { who: PlayerRef::You, amount: Value::ONE },
        ]),
        ..Default::default()
    }
}

/// Angelfire Ignition — {1}{R}{W} Sorcery. Two +1/+1 counters on target
/// creature; it gains vigilance, trample, lifelink, indestructible, and
/// haste until end of turn. Flashback {2}{R}{W}.
pub fn angelfire_ignition() -> CardDefinition {
    use crate::card::CounterType;
    let target = || Selector::TargetFiltered { slot: 0, filter: R::Creature };
    let mut steps = vec![Effect::AddCounter { what: target(), kind: CounterType::PlusOnePlusOne, amount: Value::Const(2) }];
    for keyword in [Keyword::Vigilance, Keyword::Trample, Keyword::Lifelink, Keyword::Indestructible, Keyword::Haste] {
        steps.push(Effect::GrantKeyword { what: target(), keyword, duration: Duration::EndOfTurn });
    }
    CardDefinition {
        name: "Angelfire Ignition",
        cost: cost(&[generic(1), r(), w()]),
        card_types: vec![CardType::Sorcery],
        keywords: vec![Keyword::Flashback(cost(&[generic(2), r(), w()]))],
        effect: Effect::Seq(steps),
        ..Default::default()
    }
}

/// Khenra Spellspear // Gitaxian Spellstalker — {1}{R} 2/2 trample,
/// prowess; {3}{U/P} (sorcery speed): transform into a 3/3 trample, ward
/// {2} with two instances of prowess (each triggers, CR 702.108b).
pub fn khenra_spellspear() -> CardDefinition {
    use crate::card::WardCost;
    use crate::effect::shortcut::prowess;
    use crate::mana::phyrexian;
    let stalker = CardDefinition {
        name: "Gitaxian Spellstalker",
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Jackal]),
        color_indicator: vec![Color::Blue, Color::Red],
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Trample, Keyword::Ward(WardCost::Mana(cost(&[generic(2)]))), Keyword::Prowess],
        // Two printed prowess instances: explicit pumps, each its own trigger.
        triggered_abilities: vec![prowess(), prowess()],
        ..Default::default()
    };
    CardDefinition {
        name: "Khenra Spellspear",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Jackal, CreatureType::Warrior]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Trample, Keyword::Prowess],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3), phyrexian(Color::Blue)]),
            sorcery_speed: true,
            effect: Effect::Transform { what: Selector::This },
            ..Default::default()
        }],
        back_face: Some(Box::new(stalker)),
        ..Default::default()
    }
}

/// Vraska, Soul of Stone — {U}{R}{W} 3/3. Artifact creatures you control
/// have vigilance; each noncreature spell you cast makes a 1/1 Sculpture
/// Treasure artifact creature.
pub fn vraska_soul_of_stone() -> CardDefinition {
    use crate::card::{ArtifactSubtype, StaticAbility, StaticEffect};
    let mut sculpture = crabomination_base::tokens::treasure_token();
    sculpture.name = "Sculpture".into();
    sculpture.power = 1;
    sculpture.toughness = 1;
    sculpture.card_types = vec![CardType::Artifact, CardType::Creature];
    sculpture.subtypes = Subtypes {
        artifact_subtypes: vec![ArtifactSubtype::Treasure],
        creature_types: vec![CreatureType::Sculpture],
        ..Default::default()
    };
    CardDefinition {
        name: "Vraska, Soul of Stone",
        cost: cost(&[u(), r(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Gorgon, CreatureType::Wizard]),
        power: 3,
        toughness: 3,
        static_abilities: vec![StaticAbility {
            description: "Artifact creatures you control have vigilance.",
            effect: StaticEffect::GrantKeyword {
                applies_to: Selector::EachPermanent(R::Artifact.and(R::Creature).and(R::ControlledByYou)),
                keyword: Keyword::Vigilance,
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: R::HasCardType(CardType::Creature).negate(),
            }),
            effect: mint(sculpture, Value::ONE),
        }],
        ..Default::default()
    }
}

/// See the Truth — {1}{U} Sorcery. Look at the top three; one to hand, the
/// rest on the bottom — all three to hand if it wasn't cast from your hand.
pub fn see_the_truth() -> CardDefinition {
    CardDefinition {
        name: "See the Truth",
        cost: cost(&[generic(1), u()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::If {
            cond: Predicate::Not(Box::new(Predicate::CastFromOutsideHand)),
            then: Box::new(Effect::LookPickToHand(Box::new(crate::effect::LookPick {
                who: PlayerRef::You,
                count: Value::Const(3),
                ..Default::default()
            }))),
            // Put into hand, not drawn (no draw triggers).
            else_: Box::new(Effect::Move {
                what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::Const(3) },
                to: ZoneDest::Hand(PlayerRef::You),
            }),
        },
        ..Default::default()
    }
}

/// Simulacrum Synthesizer — {2}{U} artifact. ETB scry 2; another artifact
/// you control with mana value 3+ entering makes a 0/0 Construct that gets
/// +1/+1 per artifact you control.
pub fn simulacrum_synthesizer() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let construct = TokenDefinition {
        name: "Construct".into(),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Construct]),
        static_abilities: vec![StaticAbility {
            description: "This creature gets +1/+1 for each artifact you control.",
            effect: StaticEffect::PumpSelfByControlledPermanents { filter: R::Artifact, per_power: 1, per_toughness: 1 },
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Simulacrum Synthesizer",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Artifact],
        triggered_abilities: vec![
            etb(Effect::Scry { who: PlayerRef::You, amount: Value::Const(2) }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                    Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::Artifact.and(R::OtherThanSource).and(R::ManaValueAtLeast(3)),
                    },
                ),
                effect: mint(construct, Value::ONE),
            },
        ],
        ..Default::default()
    }
}

/// Stoneskin — {2}{W} Aura with flash. Enchanted creature gets +0/+10.
pub fn stoneskin() -> CardDefinition {
    use crate::card::{EnchantmentSubtype, EquipBonus};
    CardDefinition {
        name: "Stoneskin",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        keywords: vec![Keyword::Flash],
        effect: Effect::Attach { what: Selector::This, to: Selector::TargetFiltered { slot: 0, filter: R::Creature } },
        equipped_bonus: Some(EquipBonus { power: 0, toughness: 10, ..Default::default() }),
        ..Default::default()
    }
}

/// Malcolm, Alluring Scoundrel — {1}{U} 2/1 flash, flying. Its combat
/// damage to a player adds a chorus counter and loots; with four or more
/// chorus counters you may cast the discarded card free.
pub fn malcolm_alluring_scoundrel() -> CardDefinition {
    use crate::card::{CounterType, Zone};
    CardDefinition {
        name: "Malcolm, Alluring Scoundrel",
        cost: cost(&[generic(1), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Siren, CreatureType::Pirate]),
        power: 2,
        toughness: 1,
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::Seq(vec![
                Effect::AddCounter { what: Selector::This, kind: CounterType::Chorus, amount: Value::ONE },
                Effect::Draw { who: Selector::You, amount: Value::ONE },
                Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                Effect::If {
                    cond: Predicate::ValueAtLeast(
                        Value::CountersOn { what: std::sync::Arc::new(Selector::This), kind: CounterType::Chorus },
                        Value::Const(4),
                    ),
                    then: Box::new(Effect::CastWithoutPayingImmediate {
                        what: Selector::DiscardedThisResolution { filter: R::Any },
                        source_zone: Zone::Graveyard,
                        exile_after: false,
                        copy: false,
                        reduce_generic: 0,
                        pay_own_cost: false,
                    }),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        }],
        ..Default::default()
    }
}

/// Likeness Looter — {U}{B} 1/1 flying. {T}: loot. {X} (sorcery speed):
/// becomes a copy of target creature card in your graveyard with mana value
/// X, except it has flying and this ability (CR 707.9a).
pub fn likeness_looter() -> CardDefinition {
    use crate::mana::x;
    CardDefinition {
        name: "Likeness Looter",
        cost: cost(&[u(), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Faerie, CreatureType::Shapeshifter]),
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Seq(vec![
                    Effect::Draw { who: Selector::You, amount: Value::ONE },
                    Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[x()]),
                sorcery_speed: true,
                effect: Effect::Seq(vec![
                    Effect::BecomeCopyOf {
                        what: Selector::This,
                        source: target_filtered(R::Creature.and(R::InYourGraveyard).and(R::ManaValueExactlyXFromCost)),
                        extra_creature_types: vec![],
                        keep_own_triggered: false,
                        keep_own_activated: false,
                        keep_name: false,
                    },
                    Effect::AmendCopy {
                        what: Selector::This,
                        keep_activated: vec![1],
                        keep_triggered: vec![],
                        pt: None,
                        keep_name: false,
                        legendary: false,
                        keywords: vec![Keyword::Flying],
                        card_types: vec![],
                        creature_types: vec![],
                    },
                ]),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Thornbite Staff — {2} Kindred Artifact — Shaman Equipment. Equipped
/// creature has "{2}, {T}: 1 damage to any target" and "whenever a creature
/// dies, untap this creature." Whenever a Shaman creature enters (any
/// player's), you may attach it to it. Equip {4}.
pub fn thornbite_staff() -> CardDefinition {
    use crate::card::{ArtifactSubtype, EquipBonus};
    CardDefinition {
        name: "Thornbite Staff",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Kindred, CardType::Artifact],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Shaman],
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(4)]))],
        equipped_bonus: Some(EquipBonus {
            activated_abilities: vec![ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                tap_cost: true,
                effect: Effect::DealDamage { to: target_filtered(R::any_target()), amount: Value::ONE },
                ..Default::default()
            }],
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer),
                effect: Effect::Untap { what: Selector::This, up_to: None },
            }],
            ..Default::default()
        }),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnyPlayer).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature.and(R::HasCreatureType(CreatureType::Shaman)),
                },
            ),
            effect: Effect::MayDo {
                description: "Attach Thornbite Staff to the entering Shaman?".into(),
                body: Box::new(Effect::Attach { what: Selector::This, to: Selector::TriggerSource }),
            },
        }],
        ..Default::default()
    }
}

/// Life Finds a Way — {2}{G} Enchantment. Whenever a nontoken creature with
/// power 4 or greater enters under your control, populate.
pub fn life_finds_a_way() -> CardDefinition {
    CardDefinition {
        name: "Life Finds a Way",
        cost: cost(&[generic(2), g()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature.and(R::NotToken).and(R::PowerAtLeast(4)),
                },
            ),
            effect: Effect::Populate { who: PlayerRef::You },
        }],
        ..Default::default()
    }
}

/// Terisian Mindbreaker — {7} 6/4 artifact Juggernaut. Attacking, the
/// defending player mills half their library, rounded up. Unearth
/// {1}{U}{U}{U}.
pub fn terisian_mindbreaker() -> CardDefinition {
    CardDefinition {
        name: "Terisian Mindbreaker",
        cost: cost(&[generic(7)]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Juggernaut]),
        power: 6,
        toughness: 4,
        triggered_abilities: vec![on_attack(Effect::MillHalf {
            who: Selector::Player(PlayerRef::DefendingPlayer),
            rounded_up: true,
        })],
        activated_abilities: vec![crate::effect::shortcut::unearth(cost(&[generic(1), u(), u(), u()]))],
        ..Default::default()
    }
}

/// Vantress Gargoyle — {1}{U} 5/4 flying artifact Gargoyle. Can't attack
/// unless defending player has seven or more cards in their graveyard; can't
/// block unless you have four or more cards in hand. {T}: each player mills
/// a card.
pub fn vantress_gargoyle() -> CardDefinition {
    CardDefinition {
        name: "Vantress Gargoyle",
        cost: cost(&[generic(1), u()]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Gargoyle]),
        power: 5,
        toughness: 4,
        keywords: vec![
            Keyword::Flying,
            Keyword::CantAttackUnlessDefenderGraveyardAtLeast(7),
            Keyword::CantBlockUnlessHandSizeAtLeast(4),
        ],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::Mill { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::ONE },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Rammas Echor, Ancient Shield — {3}{W} legendary artifact. Your second
/// spell each turn draws a card and makes a 0/3 Wall with defender; at the
/// beginning of combat on your turn, your defenders gain exalted until end
/// of turn.
pub fn rammas_echor_ancient_shield() -> CardDefinition {
    use crate::effect::shortcut::{exalted, flurry};
    let wall = TokenDefinition {
        name: "Wall".into(),
        power: 0,
        toughness: 3,
        card_types: vec![CardType::Creature],
        colors: vec![Color::White],
        subtypes: creature_types(vec![CreatureType::Wall]),
        keywords: vec![Keyword::Defender],
        ..Default::default()
    };
    CardDefinition {
        name: "Rammas Echor, Ancient Shield",
        cost: cost(&[generic(3), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        triggered_abilities: vec![
            flurry(Effect::Seq(vec![
                Effect::Draw { who: Selector::You, amount: Value::ONE },
                mint(wall, Value::ONE),
            ])),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
                effect: Effect::GrantTriggeredAbility {
                    what: Selector::EachPermanent(R::Creature.and(R::HasKeyword(Keyword::Defender)).and(R::ControlledByYou)),
                    trigger: Box::new(exalted()),
                    duration: Duration::EndOfTurn,
                },
            },
        ],
        ..Default::default()
    }
}

/// Ghalta the Immovable — {8}{W} 0/7 Elder Dinosaur. Costs {X} less, X =
/// the greatest toughness among creatures you control. Your creatures can
/// attack as though they lacked defender; those with toughness greater than
/// power assign combat damage equal to their toughness (CR 510.1c).
pub fn ghalta_the_immovable() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Ghalta the Immovable",
        cost: cost(&[generic(8), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elder, CreatureType::Dinosaur]),
        power: 0,
        toughness: 7,
        self_cost_reduction_per: Some((Value::ToughnessOf(std::sync::Arc::new(Selector::GreatestToughnessYouControl)), 1)),
        static_abilities: vec![
            StaticAbility {
                description: "Creatures you control can attack as though they didn't have defender.",
                effect: StaticEffect::YourCreaturesCanAttackAsThoughNoDefender,
            },
            StaticAbility {
                description: "Each creature you control with toughness greater than its power assigns combat damage equal to its toughness rather than its power.",
                effect: StaticEffect::GrantKeyword {
                    applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    keyword: Keyword::AssignsCombatDamageByGreaterToughness,
                },
            },
        ],
        ..Default::default()
    }
}

/// Echoing Deeps — Land — Cave. You may have it enter tapped as a copy of
/// any land card in a graveyard, except it's a Cave besides. {T}: Add {C}.
pub fn echoing_deeps() -> CardDefinition {
    use crate::card::{EntersAsCopy, LandType};
    CardDefinition {
        name: "Echoing Deeps",
        card_types: vec![CardType::Land],
        subtypes: Subtypes { land_types: vec![LandType::Cave], ..Default::default() },
        activated_abilities: vec![crate::sets::tap_add_colorless()],
        enters_as_copy: Some(EntersAsCopy {
            filter: R::Land,
            from_graveyards: true,
            tapped: true,
            extra_land_types: vec![LandType::Cave],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Blossoming Tortoise — {2}{G}{G} 3/3 Turtle. Entering or attacking, mill
/// three, then return a land card from your graveyard to the battlefield
/// tapped. Activated abilities of your lands cost {1} less; land creatures
/// you control get +1/+1.
pub fn blossoming_tortoise() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect, Zone};
    use crate::effect::shortcut::{choose_one_then, chosen_one};
    let dig = || {
        Effect::Seq(vec![
            Effect::Mill { who: Selector::You, amount: Value::Const(3) },
            choose_one_then(
                Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: R::Land },
                PlayerRef::You,
                Effect::Move { what: chosen_one(), to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true } },
            ),
        ])
    };
    CardDefinition {
        name: "Blossoming Tortoise",
        cost: cost(&[generic(2), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Turtle]),
        power: 3,
        toughness: 3,
        triggered_abilities: vec![etb(dig()), on_attack(dig())],
        static_abilities: vec![
            StaticAbility {
                description: "Activated abilities of lands you control cost {1} less to activate.",
                effect: StaticEffect::MatchingActivatedAbilitiesCostLess { filter: R::Land, amount: 1 },
            },
            StaticAbility {
                description: "Land creatures you control get +1/+1.",
                effect: StaticEffect::AnthemForFilter {
                    filter: R::Land.and(R::Creature),
                    power: 1,
                    toughness: 1,
                    keywords: vec![],
                    opponents: false,
                    all_players: false,
                    only_your_turn: false,
                    scale_by_counters_on_self: None,
                },
            },
        ],
        ..Default::default()
    }
}

/// Thran Vigil — {1}{B} Enchantment. Whenever one or more artifact and/or
/// creature cards leave your graveyard during your turn, put a +1/+1 counter
/// on target creature you control (CR 603.2c — once per batch).
pub fn thran_vigil() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Thran Vigil",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CardLeftGraveyard, EventScope::YourControl)
                .with_filter(Predicate::All(vec![
                    Predicate::IsTurnOf(PlayerRef::You),
                    Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact.or(R::Creature) },
                ]))
                .once_per_batch(),
            effect: Effect::AddCounter {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
        }],
        ..Default::default()
    }
}

/// Vohar, Vodalian Desecrator — {U}{B} 1/2. {T}: loot; discarding an instant
/// or sorcery drains each opponent 1. {2}, sacrifice Vohar (sorcery speed):
/// you may cast target instant or sorcery card from your graveyard this
/// turn, exiled if it would hit the graveyard.
pub fn vohar_vodalian_desecrator() -> CardDefinition {
    use crate::card::MayPlayDuration;
    let is = || R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery));
    CardDefinition {
        name: "Vohar, Vodalian Desecrator",
        cost: cost(&[u(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Merfolk, CreatureType::Wizard]),
        power: 1,
        toughness: 2,
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Seq(vec![
                    Effect::Draw { who: Selector::You, amount: Value::ONE },
                    Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                    Effect::If {
                        cond: Predicate::SelectorExists(Selector::DiscardedThisResolution { filter: is() }),
                        then: Box::new(Effect::Seq(vec![
                            Effect::LoseLife { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE },
                            Effect::GainLife { who: Selector::You, amount: Value::ONE },
                        ])),
                        else_: Box::new(Effect::Noop),
                    },
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                sac_cost: true,
                sorcery_speed: true,
                effect: Effect::GrantMayPlay {
                    what: target_filtered(is().and(R::InYourGraveyard)),
                    duration: MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: true,
                    pay_own_cost: true,
                    any_color: false,
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Iron Spider, Stark Upgrade — {3} 2/3 vigilance artifact creature. {T}:
/// a +1/+1 counter on each artifact creature and/or Vehicle you control.
/// {2}, remove two +1/+1 counters from among your artifacts: draw a card.
pub fn iron_spider_stark_upgrade() -> CardDefinition {
    use crate::card::{ArtifactSubtype, CounterType};
    CardDefinition {
        name: "Iron Spider, Stark Upgrade",
        cost: cost(&[generic(3)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Spider, CreatureType::Hero]),
        power: 2,
        toughness: 3,
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::AddCounter {
                    what: Selector::EachPermanent(
                        R::ControlledByYou.and(R::Artifact.and(R::Creature).or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle))),
                    ),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                remove_counter_among_filter: Some((Some(CounterType::PlusOnePlusOne), 2, R::Artifact)),
                effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Zur, Eternal Schemer — {W}{U}{B} 1/4 flying. Enchantment creatures you
/// control have deathtouch, lifelink, and hexproof. {1}{W}: target non-Aura
/// enchantment you control becomes a creature in addition to its other
/// types with base P/T equal to its mana value.
pub fn zur_eternal_schemer() -> CardDefinition {
    use crate::card::{EnchantmentSubtype, StaticAbility, StaticEffect};
    let ench_creatures = || Selector::EachPermanent(R::Enchantment.and(R::Creature).and(R::ControlledByYou));
    let grant = |keyword: Keyword, description: &'static str| StaticAbility {
        description,
        effect: StaticEffect::GrantKeyword { applies_to: ench_creatures(), keyword },
    };
    CardDefinition {
        name: "Zur, Eternal Schemer",
        cost: cost(&[w(), u(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Wizard]),
        power: 1,
        toughness: 4,
        keywords: vec![Keyword::Flying],
        static_abilities: vec![
            grant(Keyword::Deathtouch, "Enchantment creatures you control have deathtouch."),
            grant(Keyword::Lifelink, "Enchantment creatures you control have lifelink."),
            grant(Keyword::Hexproof, "Enchantment creatures you control have hexproof."),
        ],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), w()]),
            effect: Effect::BecomeCreature {
                what: target_filtered(
                    R::Enchantment
                        .and(R::Not(std::sync::Arc::new(R::HasEnchantmentSubtype(EnchantmentSubtype::Aura))))
                        .and(R::ControlledByYou),
                ),
                power: Value::ManaValueOf(std::sync::Arc::new(Selector::Target(0))),
                toughness: Value::ManaValueOf(std::sync::Arc::new(Selector::Target(0))),
                creature_types: vec![],
                keywords: vec![],
                duration: Duration::Permanent,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Karn, Legacy Reforged — {5} */* legendary artifact Golem, P/T = the
/// greatest mana value among artifacts you control. Your upkeep adds {C}
/// per artifact you control, kept through the turn's steps and phases and
/// not spendable on nonartifact spells.
pub fn karn_legacy_reforged() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    use crate::mana::SpendRestriction;
    let greatest_mv = || {
        Value::ManaValueOf(std::sync::Arc::new(Selector::GreatestManaValueControlledMatching {
            who: PlayerRef::You,
            filter: R::Artifact,
        }))
    };
    CardDefinition {
        name: "Karn, Legacy Reforged",
        cost: cost(&[generic(5)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Golem]),
        power: 0,
        toughness: 0,
        static_abilities: vec![StaticAbility {
            description: "Karn's power and toughness are each equal to the greatest mana value among artifacts you control.",
            // A CDA (CR 604.3): it works in every zone, and a base-P/T setter overwrites it.
            effect: StaticEffect::SelfBasePtFromValue { power: greatest_mv(), toughness: greatest_mv() },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::AddColorlessKeptThisTurn {
                who: PlayerRef::You,
                amount: Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::Artifact.and(R::ControlledByYou)))),
                restriction: Some(SpendRestriction::NoNonartifactSpells),
            },
        }],
        ..Default::default()
    }
}

/// Scorn-Blade Berserker — {B} 0/1. Backup 1 (CR 702.164): the backed-up
/// creature, if another, gains "{1}, sacrifice this creature: draw a card"
/// until end of turn — which it prints itself.
pub fn scorn_blade_berserker() -> CardDefinition {
    use crate::card::CounterType;
    let sac_draw = ActivatedAbility {
        mana_cost: cost(&[generic(1)]),
        sac_cost: true,
        effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
        ..Default::default()
    };
    let target = || Selector::TargetFiltered { slot: 0, filter: R::Creature };
    CardDefinition {
        name: "Scorn-Blade Berserker",
        cost: cost(&[b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Berserker]),
        power: 0,
        toughness: 1,
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::AddCounter { what: target(), kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
            Effect::If {
                cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::OtherThanSource },
                then: Box::new(Effect::GainActivatedAbility {
                    what: target(),
                    ability: Box::new(sac_draw.clone()),
                    duration: Duration::EndOfTurn,
                }),
                else_: Box::new(Effect::Noop),
            },
        ]))],
        activated_abilities: vec![sac_draw],
        ..Default::default()
    }
}

/// Reality Acid — {2}{U} Aura, enchant permanent, vanishing 3. When it
/// leaves the battlefield, the enchanted permanent's controller sacrifices
/// it.
pub fn reality_acid() -> CardDefinition {
    use crate::card::EnchantmentSubtype;
    CardDefinition {
        name: "Reality Acid",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        keywords: vec![Keyword::Vanishing(3)],
        effect: Effect::Attach { what: Selector::This, to: Selector::TargetFiltered { slot: 0, filter: R::Permanent } },
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
            effect: Effect::SacrificeSelected { what: Selector::AttachedTo(std::sync::Arc::new(Selector::This)) },
        }],
        ..Default::default()
    }
}

/// Venser, the Sojourner — {3}{W}{U}, loyalty 3. +2: exile target permanent
/// you own; it returns under your control at the next end step. −1:
/// creatures can't be blocked this turn (granted to the creatures on the
/// battlefield as it resolves). −8: emblem — whenever you cast a spell,
/// exile target permanent.
pub fn venser_the_sojourner() -> CardDefinition {
    use crate::card::{LoyaltyAbility, PlaneswalkerSubtype};
    use crate::effect::DelayedTriggerKind;
    CardDefinition {
        name: "Venser, the Sojourner",
        cost: cost(&[generic(3), w(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Venser], ..Default::default() },
        base_loyalty: 3,
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 2,
                effect: Effect::Seq(vec![
                    Effect::Exile { what: target_filtered(R::Permanent.and(R::OwnedByYou)) },
                    Effect::DelayUntil {
                        kind: DelayedTriggerKind::NextEndStep,
                        body: Box::new(Effect::Move {
                            what: Selector::Target(0),
                            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                        }),
                    },
                ]),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -1,
                effect: Effect::GrantKeywordToMatchingThisTurn { filter: R::Creature, keyword: Keyword::Unblockable },
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -8,
                effect: Effect::CreateEmblem {
                    who: PlayerRef::You,
                    name: "Venser, the Sojourner".into(),
                    triggered: vec![TriggeredAbility {
                        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
                        effect: Effect::Exile { what: target_filtered(R::Permanent) },
                    }],
                    statics: vec![],
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Queen Allenal of Ruadach — {G}{W}{W} */* Elf Noble, P/T = creatures you
/// control. Creature tokens created under your control come with a 1/1 white
/// Soldier (CR 614.1a, once per resolution).
pub fn queen_allenal_of_ruadach() -> CardDefinition {
    use crate::card::{DynamicPt, StaticAbility, StaticEffect};
    CardDefinition {
        name: "Queen Allenal of Ruadach",
        cost: cost(&[g(), w(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Noble]),
        dynamic_pt: Some(DynamicPt::CreaturesControlled { base: 0 }),
        static_abilities: vec![StaticAbility {
            description: "If one or more creature tokens would be created under your control, those tokens plus a 1/1 white Soldier creature token are created instead.",
            effect: StaticEffect::CreatureTokenCreationAddsToken {
                definition: token_1_1("Soldier", Color::White, CreatureType::Soldier),
            },
        }],
        ..Default::default()
    }
}

/// Rabble Rousing — {4}{W} Enchantment, hideaway 5. Attacking with one or
/// more creatures makes that many 1/1 green-white Citizens; then with ten
/// or more creatures you may play the hidden card free.
pub fn rabble_rousing() -> CardDefinition {
    let mut citizen = token_1_1("Citizen", Color::Green, CreatureType::Citizen);
    citizen.colors = vec![Color::Green, Color::White];
    CardDefinition {
        name: "Rabble Rousing",
        cost: cost(&[generic(4), w()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![
            etb(Effect::Hideaway { count: Value::Const(5) }),
            TriggeredAbility {
                // "That many" is fixed as it triggers (CR 603.2).
                event: EventSpec::new(EventKind::YouAttack, EventScope::YourControl)
                    .with_filter(Predicate::AttackedWithCreatureMatching { who: PlayerRef::You, filter: R::Creature }),
                effect: Effect::Seq(vec![
                    mint(citizen, Value::TriggerEventAmount),
                    Effect::If {
                        cond: Predicate::ValueAtLeast(
                            Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::Creature.and(R::ControlledByYou)))),
                            Value::Const(10),
                        ),
                        then: Box::new(Effect::Seq(vec![
                            Effect::PlayLandAmongNow { what: Selector::CardExiledWithSource },
                            Effect::CastWithoutPayingImmediate {
                                what: Selector::CardExiledWithSource,
                                source_zone: crate::card::Zone::Exile,
                                exile_after: false,
                                copy: false,
                                reduce_generic: 0,
                                pay_own_cost: false,
                            },
                        ])),
                        else_: Box::new(Effect::Noop),
                    },
                ]),
            },
        ],
        ..Default::default()
    }
}

/// Tinybones, Bauble Burglar — {1}{B} 1/3. An opponent's discarded card is
/// exiled with a stash counter. On your turns, while you control Tinybones, you
/// may play stashed cards you don't own, spending mana as though of any type:
/// granted as they are stashed and as it enters, and again each upkeep (a stolen
/// Tinybones is its new controller's). {3}{B}, {T} (sorcery speed): each
/// opponent discards a card.
pub fn tinybones_bauble_burglar() -> CardDefinition {
    use crate::card::{CounterType, MayPlayDuration};
    use crate::effect::ZoneRef;
    let grant = |what: Selector| Effect::GrantMayPlay {
        what,
        duration: MayPlayDuration::WhileHolderControlsSource { source: crate::card::CardId(0), your_turn: true },
        to_owner: false,
        exile_after: false,
        pay_own_cost: true,
        any_color: true,
    };
    let stashed = || Selector::EachMatching {
        zone: ZoneRef::Exile,
        filter: R::WithCounter(CounterType::Stash).and(R::Not(std::sync::Arc::new(R::OwnedByYou))),
    };
    CardDefinition {
        name: "Tinybones, Bauble Burglar",
        cost: cost(&[generic(1), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Skeleton, CreatureType::Rogue]),
        power: 1,
        toughness: 3,
        as_enters_effect: Some(grant(stashed())),
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::CardDiscarded, EventScope::OpponentControl),
                effect: Effect::Seq(vec![
                    Effect::ClearLastMoved,
                    Effect::Move {
                        what: Selector::MatchingAmong {
                            inner: std::sync::Arc::new(Selector::TriggerSource),
                            filter: R::InGraveyard,
                        },
                        to: ZoneDest::Exile,
                    },
                    Effect::AddCounter { what: Selector::LastMoved, kind: CounterType::Stash, amount: Value::ONE },
                    grant(Selector::LastMoved),
                ]),
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                effect: grant(stashed()),
            },
        ],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3), b()]),
            tap_cost: true,
            sorcery_speed: true,
            effect: Effect::Discard { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE, random: false },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Grolnok, the Omnivore — {2}{G}{U} 3/3 Frog. A Frog you control attacking
/// mills three; a permanent card milled into your graveyard is exiled with a
/// croak counter, and you may play it while Grolnok remains (the grant is
/// stamped as it is exiled and bound to this Grolnok).
pub fn grolnok_the_omnivore() -> CardDefinition {
    use crate::card::{CounterType, MayPlayDuration};
    CardDefinition {
        name: "Grolnok, the Omnivore",
        cost: cost(&[generic(2), g(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Frog]),
        power: 3,
        toughness: 3,
        // The permission is on the counter, not on the Grolnok that put it there.
        as_enters_effect: Some(Effect::GrantMayPlay {
            what: Selector::EachMatching {
                zone: crate::effect::ZoneRef::Exile,
                filter: R::WithCounter(CounterType::Croak).and(R::OwnedByYou),
            },
            duration: MayPlayDuration::WhileSourceOnBattlefield { source: crate::card::CardId(0), one_spell_a_turn: false, follows_control: false, counts_lands: false },
            to_owner: false,
            exile_after: false,
            pay_own_cost: true,
            any_color: false,
        }),
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature.and(R::HasCreatureType(CreatureType::Frog)),
                }),
                effect: Effect::Mill { who: Selector::You, amount: Value::Const(3) },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::CardMilled, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::PermanentCard,
                }),
                effect: Effect::Seq(vec![
                    Effect::Move { what: Selector::TriggerSource, to: ZoneDest::Exile },
                    Effect::AddCounter { what: Selector::LastMoved, kind: CounterType::Croak, amount: Value::ONE },
                    Effect::GrantMayPlay {
                        what: Selector::LastMoved,
                        duration: MayPlayDuration::WhileSourceOnBattlefield { source: crate::card::CardId(0), one_spell_a_turn: false, follows_control: false, counts_lands: false },
                        to_owner: false,
                        exile_after: false,
                        pay_own_cost: true,
                        any_color: false,
                    },
                ]),
            },
        ],
        ..Default::default()
    }
}

/// Mnemonic Betrayal — {1}{U}{B} sorcery. Exile all opponents' graveyards;
/// this turn you may cast spells from among them with mana of any type, and
/// at the next end step the ones still exiled go back. Exiles itself.
pub fn mnemonic_betrayal() -> CardDefinition {
    use crate::card::MayPlayDuration;
    use crate::effect::{DelayedTriggerKind, ZoneRef};
    CardDefinition {
        name: "Mnemonic Betrayal",
        cost: cost(&[generic(1), u(), b()]),
        card_types: vec![CardType::Sorcery],
        exile_on_resolve: true,
        effect: Effect::Seq(vec![
            Effect::ExileLinked {
                what: Selector::EachMatching { zone: ZoneRef::Graveyard(PlayerRef::EachOpponent), filter: R::Any },
            },
            // "Cast spells": lands can't be cast, so they get no grant.
            Effect::GrantMayPlay {
                what: Selector::ExiledThisResolution { filter: R::Not(std::sync::Arc::new(R::Land)) },
                duration: MayPlayDuration::EndOfThisTurn,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: true,
            },
            Effect::DelayUntil {
                kind: DelayedTriggerKind::NextEndStep,
                body: Box::new(Effect::Move { what: Selector::CardExiledWithSource, to: ZoneDest::Graveyard }),
            },
        ]),
        ..Default::default()
    }
}

/// Rona, Herald of Invasion // Rona, Tolarian Obliterator — {1}{U} 1/3.
/// Untaps when you cast a legendary spell; {T}: loot; {5}{B/P} (sorcery
/// speed): transform. Back: 5/5 trample; whenever a source deals damage to
/// it, that source's controller exiles a card at random from hand — you may
/// put a land onto the battlefield or cast anything else free.
pub fn rona_herald_of_invasion() -> CardDefinition {
    use crate::mana::ManaSymbol;
    let may = |description: &str, body: Effect| Effect::MayDo { description: description.into(), body: Box::new(body) };
    let damager = PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource));
    let back = CardDefinition {
        color_indicator: vec![crate::mana::Color::Blue, crate::mana::Color::Black],
        name: "Rona, Tolarian Obliterator",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Wizard]),
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealtDamage, EventScope::SelfSource).per_damage_source(),
            effect: Effect::Seq(vec![
                Effect::Move {
                    what: Selector::RandomOf(std::sync::Arc::new(Selector::EachMatching { zone: crate::effect::ZoneRef::Hand(damager), filter: R::Any })),
                    to: ZoneDest::Exile,
                },
                Effect::If {
                    cond: Predicate::EntityMatches { what: Selector::LastMoved, filter: R::Land },
                    then: Box::new(may(
                        "Put the exiled land onto the battlefield under your control?",
                        Effect::Move { what: Selector::LastMoved, to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false } },
                    )),
                    // The free cast asks its own "may".
                    else_: Box::new(Effect::CastWithoutPayingImmediate {
                        what: Selector::LastMoved,
                        source_zone: crate::card::Zone::Exile,
                        exile_after: false,
                        copy: false,
                        reduce_generic: 0,
                        pay_own_cost: false,
                    }),
                },
            ]),
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Rona, Herald of Invasion",
        cost: cost(&[generic(1), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Wizard]),
        power: 1,
        toughness: 3,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: R::HasSupertype(Supertype::Legendary),
            }),
            effect: Effect::Untap { what: Selector::This, up_to: None },
        }],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Seq(vec![
                    Effect::Draw { who: Selector::You, amount: Value::ONE },
                    Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: crate::mana::ManaCost { symbols: vec![ManaSymbol::Generic(5), ManaSymbol::Phyrexian(Color::Black)] },
                sorcery_speed: true,
                effect: Effect::Transform { what: Selector::This },
                ..Default::default()
            },
        ],
        back_face: Some(Box::new(back)),
        ..Default::default()
    }
}

/// Mech Hangar — Land. {T}: {C}; {T}: one mana of any color, spent only on a
/// Pilot or Vehicle spell; {3}, {T}: target Vehicle becomes an artifact
/// creature until end of turn.
pub fn mech_hangar() -> CardDefinition {
    use crate::card::ArtifactSubtype;
    use crate::effect::ManaPayload;
    use crate::mana::SpendRestriction;
    CardDefinition {
        name: "Mech Hangar",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            crate::sets::tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Restricted(
                        Box::new(ManaPayload::AnyOneColor(Value::ONE)),
                        SpendRestriction::PilotOrVehicleSpells,
                    ),
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(3)]),
                tap_cost: true,
                effect: Effect::AnimateAsCreature {
                    what: target_filtered(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)),
                    duration: Duration::EndOfTurn,
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Inga and Esika — {2}{G}{U} 4/4 Human God. Creatures you control have
/// vigilance and "{T}: Add one mana of any color, only for a creature spell";
/// a creature spell cast with three or more mana from creatures draws a card.
pub fn inga_and_esika() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    use crate::effect::ManaPayload;
    use crate::mana::SpendRestriction;
    let yours = || Selector::EachPermanent(R::Creature.and(R::ControlledByYou));
    CardDefinition {
        name: "Inga and Esika",
        cost: cost(&[generic(2), g(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::God]),
        power: 4,
        toughness: 4,
        static_abilities: vec![
            StaticAbility {
                description: "Creatures you control have vigilance.",
                effect: StaticEffect::GrantKeyword { applies_to: yours(), keyword: Keyword::Vigilance },
            },
            StaticAbility {
                description: "Creatures you control have \"{T}: Add one mana of any color. Spend this mana only to cast a creature spell.\"",
                effect: StaticEffect::GrantActivatedAbility {
                    applies_to: yours(),
                    ability: ActivatedAbility {
                        tap_cost: true,
                        effect: Effect::AddMana {
                            who: PlayerRef::You,
                            pool: ManaPayload::Restricted(
                                Box::new(ManaPayload::AnyOneColor(Value::ONE)),
                                SpendRestriction::CreatureOnlyFromCreature,
                            ),
                        },
                        ..Default::default()
                    },
                    condition: None,
                },
            },
        ],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::All(vec![
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature },
                Predicate::ValueAtLeast(Value::CreatureManaSpentToCastTriggerSource, Value::Const(3)),
            ])),
            effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
        }],
        ..Default::default()
    }
}

/// Tam, Mindful First-Year — {1}{G/U} 2/2 Gorgon Wizard. Each other creature
/// you control has hexproof from each of its colors; {T}: target creature you
/// control becomes all colors until end of turn.
pub fn tam_mindful_first_year() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Tam, Mindful First-Year",
        cost: cost(&[generic(1), hybrid(Color::Green, Color::Blue)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Gorgon, CreatureType::Wizard]),
        power: 2,
        toughness: 2,
        static_abilities: vec![StaticAbility {
            description: "Each other creature you control has hexproof from each of its colors.",
            effect: StaticEffect::GrantKeyword {
                applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::OtherThanSource)),
                keyword: Keyword::HexproofFromItsColors,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::BecomeColor {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                colors: Color::ALL.to_vec(),
                duration: Duration::EndOfTurn,
                additive: false,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The Skullspore Nexus — {6}{G}{G} Legendary Artifact; costs {X} less, X the
/// greatest power among your creatures. One or more of your nontoken
/// creatures dying makes a green Fungus Dinosaur whose base P/T is their total
/// power; {2}, {T}: double target creature's power until end of turn.
pub fn the_skullspore_nexus() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let fungus = TokenDefinition {
        name: "Fungus Dinosaur".into(),
        power: 0,
        toughness: 0,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Green],
        subtypes: creature_types(vec![CreatureType::Fungus, CreatureType::Dinosaur]),
        ..Default::default()
    };
    let total = || Value::PowerOf(std::sync::Arc::new(Selector::BoundTriggerBatch));
    CardDefinition {
        name: "The Skullspore Nexus",
        cost: cost(&[generic(6), g(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        static_abilities: vec![StaticAbility {
            description: "This spell costs {X} less to cast, where X is the greatest power among creatures you control.",
            effect: StaticEffect::SelfCostReducedByGreatestPower,
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Not(std::sync::Arc::new(R::IsToken)) })
                .once_per_batch(),
            effect: Effect::WithTriggerBatch {
                body: Box::new(Effect::Seq(vec![
                    // Base P/T at mint (CR 707.2): a doubled or copied Fungus is X/X too.
                    Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Value::ONE,
                        definition: Arc::new(TokenDefinition { dynamic_pt: Some((total(), total())), ..fungus }),
                    },
                ])),
                ids: vec![],
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            tap_cost: true,
            effect: Effect::PumpPT {
                what: target_filtered(R::Creature),
                power: Value::PowerOf(std::sync::Arc::new(Selector::Target(0))),
                toughness: Value::Const(0),
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Welcome to . . . // Jurassic Park — {1}{G}{G} Saga. I: for each opponent,
/// up to one target noncreature artifact of theirs becomes a 0/4 defender
/// Wall artifact creature while this Saga remains (a control change of the
/// Saga isn't watched); II: a 3/3 trample Dinosaur with haste this turn; III:
/// destroy all Walls, then exile and return transformed. Jurassic Park
/// (Legendary Land): your graveyard's Dinosaur cards have escape (mana cost
/// plus exiling three others); {T}: {G} per Dinosaur you control.
pub fn welcome_to() -> CardDefinition {
    use crate::card::{EnchantmentSubtype, StaticAbility, StaticEffect};
    use crate::effect::ManaPayload;
    let dino = TokenDefinition {
        name: "Dinosaur".into(),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Trample],
        card_types: vec![CardType::Creature],
        colors: vec![Color::Green],
        subtypes: creature_types(vec![CreatureType::Dinosaur]),
        ..Default::default()
    };
    let park = CardDefinition {
        name: "Jurassic Park",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Land],
        static_abilities: vec![StaticAbility {
            description: "Each Dinosaur card in your graveyard has escape: its mana cost plus exile three other cards from your graveyard.",
            effect: StaticEffect::GraveyardCardsHaveEscapeMatching {
                filter: R::HasCreatureType(CreatureType::Dinosaur),
                exile_count: 3,
                your_turn_only: false,
                once_per_turn: false,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::OfColor(
                    Color::Green,
                    Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(
                        R::HasCreatureType(CreatureType::Dinosaur).and(R::ControlledByYou),
                    ))),
                ),
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Welcome to . . .",
        cost: cost(&[generic(1), g(), g()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Saga], ..Default::default() },
        saga_chapters: vec![
            (
                1,
                Effect::ForEachOpponentTarget {
                    body: Box::new(Effect::ApplyToTargets {
                        max_targets: 8,
                        min_targets: 0,
                        filter: R::Artifact.and(R::Not(std::sync::Arc::new(R::Creature))).and(R::ControlledByOpponent),
                        effect: Box::new(Effect::BecomeCreature {
                            what: Selector::Target(0),
                            power: Value::Const(0),
                            toughness: Value::Const(4),
                            creature_types: vec![CreatureType::Wall],
                            keywords: vec![Keyword::Defender],
                            duration: Duration::WhileSourceOnBattlefield,
                        }),
                    }),
                },
            ),
            (
                2,
                Effect::Seq(vec![
                    Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(dino) },
                    Effect::GrantKeyword { what: Selector::LastCreatedToken, keyword: Keyword::Haste, duration: Duration::EndOfTurn },
                ]),
            ),
            (
                3,
                Effect::Seq(vec![
                    Effect::Destroy { what: Selector::EachPermanent(R::HasCreatureType(CreatureType::Wall)) },
                    Effect::ExileSelfReturnTransformed,
                ]),
            ),
        ],
        back_face: Some(Box::new(park)),
        ..Default::default()
    }
}

/// Mechtitan Core — {2} Vehicle 2/4, crew 2. {5}, exile it and four other
/// artifact creatures and/or Vehicles you control: create Mechtitan, a
/// legendary all-colors 10/10 Construct with flying, vigilance, trample,
/// lifelink and haste; when it leaves, the others return tapped under their
/// owners' control (the Core stays exiled).
pub fn mechtitan_core() -> CardDefinition {
    use crate::card::ArtifactSubtype;
    let fuel = || R::Artifact.and(R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)))
        .and(R::ControlledByYou)
        .and(R::OtherThanSource);
    let mechtitan = TokenDefinition {
        name: "Mechtitan".into(),
        power: 10,
        toughness: 10,
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Flying, Keyword::Vigilance, Keyword::Trample, Keyword::Lifelink, Keyword::Haste],
        card_types: vec![CardType::Artifact, CardType::Creature],
        colors: Color::ALL.to_vec(),
        subtypes: creature_types(vec![CreatureType::Construct]),
        ..Default::default()
    };
    CardDefinition {
        name: "Mechtitan Core",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        power: 2,
        toughness: 4,
        keywords: vec![Keyword::Crew(2)],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(5)]),
            exile_self_cost: true,
            exile_permanent_cost: Some((fuel(), 4)),
            effect: Effect::Seq(vec![
                Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(mechtitan) },
                Effect::WhenLastCreatedTokenLeaves {
                    body: Box::new(Effect::Move {
                        what: Selector::CardExiledWithSource,
                        to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped: true },
                    }),
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Efficient Construction — {3}{U} Enchantment. Casting an artifact spell
/// makes a 1/1 flying Thopter.
pub fn efficient_construction() -> CardDefinition {
    CardDefinition {
        name: "Efficient Construction",
        cost: cost(&[generic(3), u()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact }),
            effect: Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::ONE,
                definition: Arc::new(TokenDefinition {
                    name: "Thopter".into(),
                    power: 1,
                    toughness: 1,
                    keywords: vec![Keyword::Flying],
                    card_types: vec![CardType::Artifact, CardType::Creature],
                    subtypes: creature_types(vec![CreatureType::Thopter]),
                    ..Default::default()
                }),
            },
        }],
        ..Default::default()
    }
}

/// Crystal Skull, Isu Spyglass — {2}{U}{U} Legendary Artifact. Look at your
/// library's top any time; play historic lands and cast historic spells from
/// there; {T}: {U}.
pub fn crystal_skull_isu_spyglass() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Crystal Skull, Isu Spyglass",
        cost: cost(&[generic(2), u(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        static_abilities: vec![
            StaticAbility {
                description: "You may look at the top card of your library any time.",
                effect: StaticEffect::MayLookAtOwnLibraryTop,
            },
            StaticAbility {
                description: "You may play historic lands and cast historic spells from the top of your library.",
                effect: StaticEffect::PlayFromLibraryTop { filter: R::historic() },
            },
        ],
        activated_abilities: vec![crate::sets::tap_add(Color::Blue)],
        ..Default::default()
    }
}

/// Mirrodin Besieged — {2}{U} Enchantment; as it enters, choose Mirran (an
/// artifact spell makes a 1/1 Myr) or Phyrexian (your end step loots, then
/// with fifteen or more artifact cards in your graveyard target opponent
/// loses the game).
pub fn mirrodin_besieged() -> CardDefinition {
    use crate::card::EnterMode;
    let myr = TokenDefinition {
        name: "Myr".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Myr]),
        ..Default::default()
    };
    CardDefinition {
        name: "Mirrodin Besieged",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Enchantment],
        enter_modes: Some(vec![
            EnterMode {
                label: "Mirran",
                triggered_abilities: vec![TriggeredAbility {
                    event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                        .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact }),
                    effect: Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(myr) },
                }],
                ..Default::default()
            },
            EnterMode {
                label: "Phyrexian",
                triggered_abilities: vec![TriggeredAbility {
                    event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
                    effect: Effect::Seq(vec![
                        Effect::Draw { who: Selector::You, amount: Value::ONE },
                        Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                        Effect::If {
                            cond: Predicate::ValueAtLeast(
                                Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: R::Artifact },
                                Value::Const(15),
                            ),
                            // "Target opponent" — a player slot read through
                            // `ControllerOf`, as Tariel's.
                            then: Box::new(Effect::LoseGame {
                                who: PlayerRef::ControllerOf(std::sync::Arc::new(target_filtered(R::OpponentPlayer))),
                            }),
                            else_: Box::new(Effect::Noop),
                        },
                    ]),
                }],
                ..Default::default()
            },
        ]),
        ..Default::default()
    }
}

/// Rings of Brighthearth — {3} Artifact. Whenever you activate a nonmana
/// ability, you may pay {2} to copy it (new targets allowed).
pub fn rings_of_brighthearth() -> CardDefinition {
    CardDefinition {
        name: "Rings of Brighthearth",
        cost: cost(&[generic(3)]),
        card_types: vec![CardType::Artifact],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::AbilityActivated, EventScope::YourControl),
            effect: Effect::MayPay {
                description: "Pay {2} to copy that ability?".into(),
                mana_cost: cost(&[generic(2)]),
                body: Box::new(Effect::CopyActivatedAbilityMayChooseTargets),
                else_: None,
            },
        }],
        ..Default::default()
    }
}

/// The Reality Chip — {1}{U} Legendary Artifact Creature — Equipment Jellyfish
/// 0/4. Look at your library's top any time; while attached to a creature, play
/// lands and cast spells from there. Reconfigure {2}{U}.
pub fn the_reality_chip() -> CardDefinition {
    use crate::card::{ArtifactSubtype, StaticAbility, StaticEffect};
    CardDefinition {
        name: "The Reality Chip",
        cost: cost(&[generic(1), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            creature_types: vec![CreatureType::Jellyfish],
            ..Default::default()
        },
        power: 0,
        toughness: 4,
        keywords: vec![Keyword::Reconfigure(cost(&[generic(2), u()]))],
        static_abilities: vec![
            StaticAbility {
                description: "You may look at the top card of your library any time.",
                effect: StaticEffect::MayLookAtOwnLibraryTop,
            },
            StaticAbility {
                description: "As long as The Reality Chip is attached to a creature, you may play lands and cast spells from the top of your library.",
                effect: StaticEffect::WhileCondition {
                    condition: Predicate::EntityMatches { what: Selector::This, filter: R::AttachedToCreature },
                    inner: Box::new(StaticEffect::PlayFromLibraryTop { filter: R::Any }),
                },
            },
        ],
        ..Default::default()
    }
}

/// Illustrious Wanderglyph — {4}{W} 2/2 Golem, ascend. Other artifact
/// creatures you control get +2/+2 with the city's blessing; each upkeep makes
/// a 1/1 Gnome artifact creature.
pub fn illustrious_wanderglyph() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let gnome = TokenDefinition {
        name: "Gnome".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Gnome]),
        ..Default::default()
    };
    CardDefinition {
        name: "Illustrious Wanderglyph",
        cost: cost(&[generic(4), w()]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Golem]),
        power: 2,
        toughness: 2,
        static_abilities: vec![
            StaticAbility { description: "Ascend", effect: StaticEffect::Ascend },
            StaticAbility {
                description: "Other artifact creatures you control get +2/+2 as long as you have the city's blessing.",
                effect: StaticEffect::WhileCondition {
                    condition: Predicate::HasCityBlessing { who: PlayerRef::You },
                    inner: Box::new(StaticEffect::PumpPT {
                        applies_to: Selector::EachPermanent(
                            R::Artifact.and(R::Creature).and(R::ControlledByYou).and(R::OtherThanSource),
                        ),
                        power: 2,
                        toughness: 2,
                    }),
                },
            },
        ],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer),
            effect: Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(gnome) },
        }],
        ..Default::default()
    }
}

/// The Gnome Soldier both faces of Thousand Moons Smithy make: P/T each equal
/// to the artifacts and/or creatures you control.
fn gnome_soldier() -> TokenDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let count = || Value::count(Selector::EachPermanent(R::Artifact.or(R::Creature).and(R::ControlledByYou)));
    TokenDefinition {
        name: "Gnome Soldier".into(),
        card_types: vec![CardType::Artifact, CardType::Creature],
        colors: vec![Color::White],
        subtypes: creature_types(vec![CreatureType::Gnome, CreatureType::Soldier]),
        static_abilities: vec![StaticAbility {
            description: "This token's power and toughness are each equal to the number of artifacts and/or creatures you control.",
            effect: StaticEffect::SelfBasePtFromValue { power: count(), toughness: count() },
        }],
        ..Default::default()
    }
}

/// Thousand Moons Smithy // Barracks of the Thousand — {2}{W}{W} Legendary
/// Artifact. ETB: a Gnome Soldier; at your first main phase you may tap five
/// untapped artifacts and/or creatures to transform. Barracks (Legendary
/// Artifact Land): {T}: {W}; an artifact or creature spell cast with its mana
/// makes a Gnome Soldier (`SpendRestriction::MarksCast`).
pub fn thousand_moons_smithy() -> CardDefinition {
    use crate::effect::ManaPayload;
    use crate::mana::SpendRestriction;
    let barracks = CardDefinition {
        name: "Barracks of the Thousand",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Land],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(Box::new(ManaPayload::Colors(vec![Color::White])), SpendRestriction::MarksCast(0)),
            },
            ..Default::default()
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::All(vec![
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact.or(R::Creature) },
                Predicate::CastWithMarkedMana { what: Selector::TriggerSource, mark: 0 },
            ])),
            effect: Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(gnome_soldier()) },
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Thousand Moons Smithy",
        cost: cost(&[generic(2), w(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        triggered_abilities: vec![
            etb(Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(gnome_soldier()) }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::PreCombatMain), EventScope::YourControl),
                effect: Effect::MayTap {
                    description: "Tap five untapped artifacts and/or creatures to transform Thousand Moons Smithy?".into(),
                    filter: R::Artifact.or(R::Creature).and(R::ControlledByYou),
                    count: Value::Const(5),
                    then: Box::new(Effect::Transform { what: Selector::This }),
                    else_: None,
                },
            },
        ],
        back_face: Some(Box::new(barracks)),
        ..Default::default()
    }
}

/// Raid Bombardment — {2}{R} Enchantment. A creature you control with power 2
/// or less attacking deals 1 to the player or planeswalker it attacks (from
/// this enchantment).
pub fn raid_bombardment() -> CardDefinition {
    CardDefinition {
        name: "Raid Bombardment",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::PowerAtMost(2) }),
            effect: Effect::DealDamage { to: Selector::AttackedByTriggerSource, amount: Value::ONE },
        }],
        ..Default::default()
    }
}

/// Patriar's Seal — {3} Artifact. {T}: any color; {1}, {T}: untap target
/// legendary creature you control.
pub fn patriars_seal() -> CardDefinition {
    CardDefinition {
        name: "Patriar's Seal",
        cost: cost(&[generic(3)]),
        card_types: vec![CardType::Artifact],
        activated_abilities: vec![
            crate::sets::tap_add_any_color(),
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                tap_cost: true,
                effect: Effect::Untap {
                    what: target_filtered(R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::ControlledByYou)),
                    up_to: None,
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Ashcoat of the Shadow Swarm — {3}{B} 3/4 Rat Warlock. Attacking or
/// blocking, other Rats you control get +X/+X (X = your Rats); your end step
/// may mill four to return up to two Rat creature cards to hand.
pub fn ashcoat_of_the_shadow_swarm() -> CardDefinition {
    let rats = || R::HasCreatureType(CreatureType::Rat).and(R::ControlledByYou);
    let x = || Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(rats())));
    let pump = || Effect::PumpPT {
        what: Selector::EachPermanent(rats().and(R::OtherThanSource)),
        power: x(),
        toughness: x(),
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        name: "Ashcoat of the Shadow Swarm",
        cost: cost(&[generic(3), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Rat, CreatureType::Warlock]),
        power: 3,
        toughness: 4,
        triggered_abilities: vec![
            TriggeredAbility { event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource), effect: pump() },
            TriggeredAbility { event: EventSpec::new(EventKind::Blocks, EventScope::SelfSource), effect: pump() },
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
                effect: Effect::MayDo {
                    description: "Mill four and return up to two Rat creature cards?".into(),
                    body: Box::new(Effect::Seq(vec![
                        Effect::Mill { who: Selector::You, amount: Value::Const(4) },
                        // "You choose which Rat creature cards" (2023 ruling).
                        Effect::MoveChosen {
                            from: Selector::EachMatching {
                                zone: crate::effect::ZoneRef::Graveyard(PlayerRef::You),
                                filter: R::Creature.and(R::HasCreatureType(CreatureType::Rat)),
                            },
                            filter: None,
                            count: Value::Const(2),
                            up_to: true,
                            to: ZoneDest::Hand(PlayerRef::You),
                        },
                    ])),
                },
            },
        ],
        ..Default::default()
    }
}

/// Rat King, Verminister — {1}{B} 1/1 Rat Avatar. Disappear — your end step,
/// if a permanent left the battlefield under your control this turn: a 1/1
/// Rat and a +1/+1 counter. {T}, sacrifice three Rats: return target creature
/// card and every other card with its name from your graveyard, tapped.
pub fn rat_king_verminister() -> CardDefinition {
    use crate::card::CounterType;
    let rat = TokenDefinition {
        name: "Rat".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Black],
        subtypes: creature_types(vec![CreatureType::Rat]),
        ..Default::default()
    };
    let tapped = || ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true };
    CardDefinition {
        name: "Rat King, Verminister",
        cost: cost(&[generic(1), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Rat, CreatureType::Avatar]),
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                .with_filter(Predicate::RevoltActive { who: PlayerRef::You }),
            effect: Effect::Seq(vec![
                Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(rat) },
                Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
            ]),
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_other_filter: Some((R::HasCreatureType(CreatureType::Rat), 3)),
            sac_other_may_be_source: true,
            // The target and every card sharing its name, in its owner's
            // (your) graveyard.
            effect: Effect::Move {
                what: Selector::SharingNameWith(std::sync::Arc::new(target_filtered(R::Creature.and(R::InYourGraveyard)))),
                to: tapped(),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Plague of Vermin — {6}{B} Sorcery. Starting with you, each player may pay
/// any amount of life, repeating until no one pays; each makes a 1/1 Rat per
/// life paid (`Effect::EachPlayerPaysLifeForTokens`).
pub fn plague_of_vermin() -> CardDefinition {
    CardDefinition {
        name: "Plague of Vermin",
        cost: cost(&[generic(6), b()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::EachPlayerPaysLifeForTokens {
            definition: Arc::new(TokenDefinition {
                name: "Rat".into(),
                power: 1,
                toughness: 1,
                card_types: vec![CardType::Creature],
                colors: vec![Color::Black],
                subtypes: creature_types(vec![CreatureType::Rat]),
                ..Default::default()
            }),
        },
        ..Default::default()
    }
}

/// Demon's Disciple — {2}{B} 3/1 Human Cleric. ETB: each player sacrifices a
/// creature or planeswalker of their choice.
pub fn demons_disciple() -> CardDefinition {
    CardDefinition {
        name: "Demon's Disciple",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Cleric]),
        power: 3,
        toughness: 1,
        triggered_abilities: vec![etb(Effect::Sacrifice {
            who: Selector::Player(PlayerRef::EachPlayer),
            count: Value::ONE,
            filter: R::Creature.or(R::Planeswalker),
        })],
        ..Default::default()
    }
}

/// Force of Despair — {1}{B}{B} Instant. Off your turn, exile a black card
/// from hand instead of paying. Destroy all creatures that entered this turn.
pub fn force_of_despair() -> CardDefinition {
    CardDefinition {
        name: "Force of Despair",
        cost: cost(&[generic(1), b(), b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Destroy { what: Selector::EachPermanent(R::Creature.and(R::EnteredThisTurn)) },
        alternative_cost: Some(crate::card::AlternativeCost {
            mana_cost: crate::mana::ManaCost::default(),
            exile_filter: Some(R::HasColor(Color::Black)),
            not_your_turn_only: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Vona's Hunger — {2}{B} Instant, ascend. Each opponent sacrifices a
/// creature; with the city's blessing, half their creatures, rounded up.
pub fn vonas_hunger() -> CardDefinition {
    let opps = || Selector::Player(PlayerRef::EachOpponent);
    CardDefinition {
        name: "Vona's Hunger",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::Ascend { who: PlayerRef::You },
            Effect::If {
                cond: Predicate::HasCityBlessing { who: PlayerRef::You },
                then: Box::new(Effect::SacrificeHalf { who: opps(), filter: R::Creature, rounded_up: true }),
                else_: Box::new(Effect::Sacrifice { who: opps(), count: Value::ONE, filter: R::Creature }),
            },
        ]),
        ..Default::default()
    }
}

/// Patron of the Arts — {2}{R} 3/1 Dragon Noble. Entering or dying makes a
/// Treasure.
pub fn patron_of_the_arts() -> CardDefinition {
    let treasure = || Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::ONE,
        definition: Arc::new(crabomination_base::tokens::treasure_token()),
    };
    CardDefinition {
        name: "Patron of the Arts",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Dragon, CreatureType::Noble]),
        power: 3,
        toughness: 1,
        triggered_abilities: vec![
            etb(treasure()),
            TriggeredAbility { event: EventSpec::new(EventKind::CreatureDied, EventScope::SelfSource), effect: treasure() },
        ],
        ..Default::default()
    }
}

/// Sting, the Glinting Dagger — {2} Legendary Equipment. Equipped creature
/// gets +1/+1 and haste; each combat untaps it; it has first strike while
/// blocking or blocked by a Goblin or Orc. Equip {2}.
pub fn sting_the_glinting_dagger() -> CardDefinition {
    use crate::card::{ArtifactSubtype, EquipBonus, StaticAbility, StaticEffect};
    let host = || Selector::AttachedTo(std::sync::Arc::new(Selector::This));
    CardDefinition {
        name: "Sting, the Glinting Dagger",
        cost: cost(&[generic(2)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus { power: 1, toughness: 1, keywords: vec![Keyword::Haste], ..Default::default() }),
        static_abilities: vec![StaticAbility {
            description: "Equipped creature has first strike as long as it's blocking or blocked by a Goblin or Orc.",
            effect: StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(Selector::EachPermanent(
                    R::HasCreatureType(CreatureType::Goblin)
                        .or(R::HasCreatureType(CreatureType::Orc))
                        .and(R::BlockingOrBlockedByHostOfSource),
                )),
                inner: Box::new(StaticEffect::GrantKeyword { applies_to: host(), keyword: Keyword::FirstStrike }),
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::AnyPlayer),
            effect: Effect::Untap { what: host(), up_to: None },
        }],
        ..Default::default()
    }
}

/// Hobgoblin Bandit Lord — {1}{R}{R} 2/3 Goblin Rogue. Other Goblins you
/// control get +1/+1; {R}, {T}: damage to any target equal to the Goblins
/// that entered under your control this turn (ones still found).
pub fn hobgoblin_bandit_lord() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Hobgoblin Bandit Lord",
        cost: cost(&[generic(1), r(), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Goblin, CreatureType::Rogue]),
        power: 2,
        toughness: 3,
        static_abilities: vec![StaticAbility {
            description: "Other Goblins you control get +1/+1.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(R::HasCreatureType(CreatureType::Goblin).and(R::ControlledByYou).and(R::OtherThanSource)),
                power: 1,
                toughness: 1,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r()]),
            tap_cost: true,
            effect: Effect::DealDamage {
                to: target_filtered(R::any_target()),
                // The Lord counts itself the turn it enters (with haste).
                amount: Value::Sum(vec![
                    Value::OtherCreaturesOfTypeEnteredThisTurn(CreatureType::Goblin),
                    Value::OneIf(Box::new(Predicate::EntityMatches {
                        what: Selector::This,
                        filter: R::EnteredThisTurn.and(R::HasCreatureType(CreatureType::Goblin)),
                    })),
                ]),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Muxus, Goblin Grandee — {4}{R}{R} 4/4 Goblin Noble. ETB: reveal six, every
/// Goblin creature card with mana value 5 or less enters, the rest go to the
/// bottom; attacking, +1/+1 for each other Goblin you control.
pub fn muxus_goblin_grandee() -> CardDefinition {
    let others = || Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(
        R::HasCreatureType(CreatureType::Goblin).and(R::ControlledByYou).and(R::OtherThanSource),
    )));
    CardDefinition {
        name: "Muxus, Goblin Grandee",
        cost: cost(&[generic(4), r(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Goblin, CreatureType::Noble]),
        power: 4,
        toughness: 4,
        triggered_abilities: vec![
            etb(Effect::RevealTopNPutMatchingToBattlefield {
                who: PlayerRef::You,
                count: Value::Const(6),
                filter: R::Creature.and(R::HasCreatureType(CreatureType::Goblin)).and(R::ManaValueAtMost(5)),
                all_tapped: false, all: true,
            }),
            on_attack(Effect::PumpPT { what: Selector::This, power: others(), toughness: others(), duration: Duration::EndOfTurn }),
        ],
        ..Default::default()
    }
}

/// Dolmen Gate — {2} Artifact. Prevent all combat damage that would be dealt
/// to attacking creatures you control.
pub fn dolmen_gate() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Dolmen Gate",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        static_abilities: vec![StaticAbility {
            description: "Prevent all combat damage that would be dealt to attacking creatures you control.",
            effect: StaticEffect::PreventAllCombatDamageToMatching {
                filter: R::Creature.and(R::IsAttacking).and(R::ControlledByYou),
            },
        }],
        ..Default::default()
    }
}

/// Subira, Tulzidi Caravanner — {2}{R} 2/3, haste. {1}: another creature with
/// power 2 or less can't be blocked this turn. {1}{R}, {T}, discard your hand:
/// this turn, a creature you control with power 2 or less dealing combat
/// damage to a player draws a card.
pub fn subira_tulzidi_caravanner() -> CardDefinition {
    CardDefinition {
        name: "Subira, Tulzidi Caravanner",
        cost: cost(&[generic(2), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Shaman]),
        power: 2,
        toughness: 3,
        keywords: vec![Keyword::Haste],
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                effect: Effect::GrantKeyword {
                    what: target_filtered(R::Creature.and(R::PowerAtMost(2)).and(R::OtherThanSource)),
                    keyword: Keyword::Unblockable,
                    duration: Duration::EndOfTurn,
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(1), r()]),
                tap_cost: true,
                discard_hand_cost: true,
                effect: Effect::CreaturesYouControlDealingCombatDamageThisTurn {
                    filter: Some(R::PowerAtMost(2)),
                    body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// The Battle of Bywater — {1}{W}{W} Sorcery. Destroy all creatures with power
/// 3 or greater, then a Food for each creature you control.
pub fn the_battle_of_bywater() -> CardDefinition {
    CardDefinition {
        name: "The Battle of Bywater",
        cost: cost(&[generic(1), w(), w()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::Destroy { what: Selector::EachPermanent(R::Creature.and(R::PowerAtLeast(3))) },
            Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::Creature.and(R::ControlledByYou)))),
                definition: Arc::new(crabomination_base::tokens::food_token()),
            },
        ]),
        ..Default::default()
    }
}

/// Kagha, Shadow Archdruid — {2}{B}{G} 1/4 Elf Druid. Attacking, it gains
/// deathtouch until end of turn and you mill two; once during each of your
/// turns, play a land or cast a permanent spell from among cards milled into
/// your graveyard this turn.
pub fn kagha_shadow_archdruid() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Kagha, Shadow Archdruid",
        cost: cost(&[generic(2), b(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Druid]),
        power: 1,
        toughness: 4,
        triggered_abilities: vec![on_attack(Effect::Seq(vec![
            Effect::GrantKeyword { what: Selector::This, keyword: Keyword::Deathtouch, duration: Duration::EndOfTurn },
            Effect::Mill { who: Selector::You, amount: Value::Const(2) },
        ]))],
        static_abilities: vec![StaticAbility {
            description: "Once during each of your turns, you may play a land or cast a permanent spell from among cards in your graveyard that were put there from your library this turn.",
            effect: StaticEffect::MayPlayOwnMilledPermanentOncePerTurn,
        }],
        ..Default::default()
    }
}

/// Malignus — {3}{R}{R} */* Elemental Spirit; P/T each half the highest life
/// total among your opponents, rounded up; its damage can't be prevented.
pub fn malignus() -> CardDefinition {
    use crate::card::{DynamicPt, StaticAbility, StaticEffect};
    CardDefinition {
        name: "Malignus",
        cost: cost(&[generic(3), r(), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elemental, CreatureType::Spirit]),
        dynamic_pt: Some(DynamicPt::HalfHighestOpponentLife),
        static_abilities: vec![StaticAbility {
            description: "Damage that would be dealt by this creature can't be prevented.",
            effect: StaticEffect::SourceDamageCantBePrevented,
        }],
        ..Default::default()
    }
}

/// Yargle and Multani — {3}{B}{B}{G} 18/6 Legendary Frog Spirit Elemental.
pub fn yargle_and_multani() -> CardDefinition {
    CardDefinition {
        name: "Yargle and Multani",
        cost: cost(&[generic(3), b(), b(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Frog, CreatureType::Spirit, CreatureType::Elemental]),
        power: 18,
        toughness: 6,
        ..Default::default()
    }
}

/// Weaver of Harmony — {1}{G} 2/2 Enchantment Creature — Snake Druid. Other
/// enchantment creatures you control get +1/+1; {G}, {T}: copy target ability
/// you control from an enchantment source (new targets allowed).
pub fn weaver_of_harmony() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Weaver of Harmony",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Enchantment, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Snake, CreatureType::Druid]),
        power: 2,
        toughness: 2,
        static_abilities: vec![StaticAbility {
            description: "Other enchantment creatures you control get +1/+1.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(R::Enchantment.and(R::Creature).and(R::ControlledByYou).and(R::OtherThanSource)),
                power: 1,
                toughness: 1,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[g()]),
            tap_cost: true,
            effect: Effect::CopyAbility {
                what: target_filtered(R::HasAbilityOnStack.and(R::ControlledByYou).and(R::Enchantment)),
                times: Value::ONE,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Yenna, Redtooth Regent — {2}{G}{W} 4/4 Elf Noble. {2}, {T} (sorcery speed):
/// a nonlegendary token copy of target enchantment you control with no
/// same-named other permanent; an Aura copy untaps Yenna and scries 2.
pub fn yenna_redtooth_regent() -> CardDefinition {
    CardDefinition {
        name: "Yenna, Redtooth Regent",
        cost: cost(&[generic(2), g(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Noble]),
        power: 4,
        toughness: 4,
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            tap_cost: true,
            sorcery_speed: true,
            effect: Effect::Seq(vec![
                Effect::CreateTokenCopyOf {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    source: target_filtered(
                        R::Enchantment.and(R::ControlledByYou).and(R::Not(std::sync::Arc::new(R::SharesNameWithAnotherPermanentYouControl))),
                    ),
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
                },
                Effect::If {
                    cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::HasEnchantmentSubtype(crate::card::EnchantmentSubtype::Aura) },
                    then: Box::new(Effect::Seq(vec![
                        Effect::Untap { what: Selector::This, up_to: None },
                        Effect::Scry { who: PlayerRef::You, amount: Value::Const(2) },
                    ])),
                    else_: Box::new(Effect::Noop),
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Hallowed Haunting — {2}{W}{W} Enchantment. With seven or more enchantments,
/// your creatures have flying and vigilance; casting an enchantment spell
/// makes a white Spirit Cleric with P/T equal to your Spirits.
pub fn hallowed_haunting() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let seven = || Predicate::ValueAtLeast(
        Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::Enchantment.and(R::ControlledByYou)))),
        Value::Const(7),
    );
    let grant = |kw: Keyword| StaticEffect::WhileCondition {
        condition: seven(),
        inner: Box::new(StaticEffect::GrantKeyword {
            applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
            keyword: kw,
        }),
    };
    let spirits = || Value::count(Selector::EachPermanent(R::HasCreatureType(CreatureType::Spirit).and(R::ControlledByYou)));
    let spirit = TokenDefinition {
        name: "Spirit Cleric".into(),
        card_types: vec![CardType::Creature],
        colors: vec![Color::White],
        subtypes: creature_types(vec![CreatureType::Spirit, CreatureType::Cleric]),
        static_abilities: vec![StaticAbility {
            description: "This token's power and toughness are each equal to the number of Spirits you control.",
            effect: StaticEffect::SelfBasePtFromValue { power: spirits(), toughness: spirits() },
        }],
        ..Default::default()
    };
    CardDefinition {
        name: "Hallowed Haunting",
        cost: cost(&[generic(2), w(), w()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![
            StaticAbility { description: "As long as you control seven or more enchantments, creatures you control have flying.", effect: grant(Keyword::Flying) },
            StaticAbility { description: "As long as you control seven or more enchantments, creatures you control have vigilance.", effect: grant(Keyword::Vigilance) },
        ],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Enchantment }),
            effect: Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(spirit) },
        }],
        ..Default::default()
    }
}

/// Archpriest of Shadows — {3}{B}{B} 4/4 Human Warlock. Backup 1 (deathtouch
/// and its combat trigger to the backed-up creature); combat damage to a
/// player or battle returns target creature card from your graveyard to the battlefield.
pub fn archpriest_of_shadows() -> CardDefinition {
    let reanimate = TriggeredAbility {
        event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource).or_battle(),
        effect: Effect::Move {
            what: target_filtered(R::Creature.and(R::InYourGraveyard)),
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        },
    };
    CardDefinition {
        name: "Archpriest of Shadows",
        cost: cost(&[generic(3), b(), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Warlock]),
        power: 4,
        toughness: 4,
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![
            crate::effect::shortcut::backup_with(1, vec![Keyword::Deathtouch], vec![reanimate.clone()]),
            reanimate,
        ],
        ..Default::default()
    }
}

/// Rev, Tithe Extractor — {3}{B} 3/3 Human Rogue. Whenever you attack, target
/// creature gains deathtouch this turn; your creatures hitting a player make a
/// Treasure and exile that player's top card face down, castable while exiled.
pub fn rev_tithe_extractor() -> CardDefinition {
    CardDefinition {
        name: "Rev, Tithe Extractor",
        cost: cost(&[generic(3), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Rogue]),
        power: 3,
        toughness: 3,
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::YourControl).once_per_batch(),
                effect: Effect::GrantKeyword {
                    what: target_filtered(R::Creature),
                    keyword: Keyword::Deathtouch,
                    duration: Duration::EndOfTurn,
                },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl).once_per_batch(),
                effect: Effect::Seq(vec![
                    Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Value::ONE,
                        definition: Arc::new(crabomination_base::tokens::treasure_token()),
                    },
                    Effect::ExileTopFaceDownGrantPlay {
                        library: PlayerRef::Target(0),
                        grantee: PlayerRef::You,
                        spend: crate::effect::ExiledPlaySpend::Own,
                        cast_only: true,
                    },
                ]),
            },
        ],
        ..Default::default()
    }
}

/// Forge Anew — {2}{W} Enchantment. ETB: return target Equipment card from
/// your graveyard to the battlefield. During your turn, equip at instant
/// speed; your first equip each of your turns may cost {0}.
pub fn forge_anew() -> CardDefinition {
    use crate::card::{ArtifactSubtype, StaticAbility, StaticEffect};
    CardDefinition {
        name: "Forge Anew",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![etb(Effect::Move {
            what: target_filtered(R::HasArtifactSubtype(ArtifactSubtype::Equipment).and(R::InYourGraveyard)),
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        })],
        static_abilities: vec![
            StaticAbility {
                description: "During your turn, you may activate equip abilities any time you could cast an instant.",
                effect: StaticEffect::WhileYourTurn { inner: Box::new(StaticEffect::ControllerEquipAtInstantSpeed) },
            },
            StaticAbility {
                description: "You may pay {0} rather than pay the equip cost of the first equip ability you activate during each of your turns.",
                effect: StaticEffect::EquipmentYouControlEquipZeroWhile {
                    condition: Predicate::All(vec![
                        Predicate::IsTurnOf(PlayerRef::You),
                        Predicate::ValueAtMost(Value::EquipsActivatedThisTurn(PlayerRef::You), Value::Const(0)),
                    ]),
                },
            },
        ],
        ..Default::default()
    }
}

/// Amy Rose — {2}{R}{W} 3/3 Hedgehog Warrior, haste. Attacking, attach up to
/// one target Equipment you control to her, then up to one other target
/// attacking creature gets +X/+0 this turn, X her power.
pub fn amy_rose() -> CardDefinition {
    use crate::card::ArtifactSubtype;
    CardDefinition {
        name: "Amy Rose",
        cost: cost(&[generic(2), r(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Hedgehog, CreatureType::Warrior]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![on_attack(Effect::OptionalTargets {
            min: 0,
            body: Box::new(Effect::Seq(vec![
                Effect::Attach {
                    what: Selector::TargetFiltered {
                        slot: 0,
                        // "target Equipment" — any controller's (it keeps controlling it).
                        filter: R::HasArtifactSubtype(ArtifactSubtype::Equipment),
                    },
                    to: Selector::This,
                },
                Effect::PumpPT {
                    what: Selector::TargetFiltered {
                        slot: 1,
                        filter: R::Creature.and(R::IsAttacking).and(R::OtherThanSource),
                    },
                    power: Value::NonNeg(std::sync::Arc::new(Value::PowerOf(std::sync::Arc::new(Selector::This)))),
                    toughness: Value::Const(0),
                    duration: Duration::EndOfTurn,
                },
            ])),
        })],
        ..Default::default()
    }
}

/// Errant and Giada — {1}{W}{U} 2/3 Human Angel, flash, flying. Look at your
/// library's top any time; cast spells with flash or flying from there.
pub fn errant_and_giada() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Errant and Giada",
        cost: cost(&[generic(1), w(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Angel]),
        power: 2,
        toughness: 3,
        keywords: vec![Keyword::Flash, Keyword::Flying],
        static_abilities: vec![
            StaticAbility { description: "You may look at the top card of your library any time.", effect: StaticEffect::MayLookAtOwnLibraryTop },
            StaticAbility {
                description: "You may cast spells with flash or flying from the top of your library.",
                effect: StaticEffect::PlayFromLibraryTop {
                    filter: R::Not(std::sync::Arc::new(R::Land))
                        .and(R::HasKeyword(Keyword::Flash).or(R::HasKeyword(Keyword::Flying))),
                },
            },
        ],
        ..Default::default()
    }
}

/// Miles "Tails" Prower — {1}{W}{U} 3/1 Fox Artificer, flash, flying. A
/// Vehicle entering under your control draws a card if it has flying, else
/// gets a flying counter.
pub fn miles_tails_prower() -> CardDefinition {
    use crate::card::ArtifactSubtype;
    CardDefinition {
        name: "Miles \"Tails\" Prower",
        cost: cost(&[generic(1), w(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Fox, CreatureType::Artificer]),
        power: 3,
        toughness: 1,
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: R::HasArtifactSubtype(ArtifactSubtype::Vehicle),
            }),
            effect: Effect::If {
                cond: Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::HasKeyword(Keyword::Flying) },
                then: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                else_: Box::new(Effect::AddKeywordCounter { what: Selector::TriggerSource, keyword: Keyword::Flying, amount: Value::ONE }),
            },
        }],
        ..Default::default()
    }
}

/// Jeskai Barricade — {1}{W} 0/4 Wall, flash, defender. ETB: you may return
/// another target creature you control to its owner's hand.
pub fn jeskai_barricade() -> CardDefinition {
    CardDefinition {
        name: "Jeskai Barricade",
        cost: cost(&[generic(1), w()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Wall]),
        power: 0,
        toughness: 4,
        keywords: vec![Keyword::Flash, Keyword::Defender],
        triggered_abilities: vec![etb(Effect::OptionalTargets {
            min: 0,
            body: Box::new(Effect::Move {
                what: target_filtered(R::Creature.and(R::ControlledByYou).and(R::OtherThanSource)),
                to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
            }),
        })],
        ..Default::default()
    }
}

/// Stalwart Shield-Bearers — {1}{W} 0/3 Human Soldier, defender. Your other
/// creatures with defender get +0/+2.
pub fn stalwart_shield_bearers() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Stalwart Shield-Bearers",
        cost: cost(&[generic(1), w()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Soldier]),
        power: 0,
        toughness: 3,
        keywords: vec![Keyword::Defender],
        static_abilities: vec![StaticAbility {
            description: "Other creatures you control with defender get +0/+2.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(
                    R::Creature.and(R::HasKeyword(Keyword::Defender)).and(R::ControlledByYou).and(R::OtherThanSource),
                ),
                power: 0,
                toughness: 2,
            },
        }],
        ..Default::default()
    }
}

/// Wall of Tanglecord — {2} 0/6 Artifact Creature — Wall, defender. {G}: it
/// gains reach until end of turn.
pub fn wall_of_tanglecord() -> CardDefinition {
    CardDefinition {
        name: "Wall of Tanglecord",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Wall]),
        power: 0,
        toughness: 6,
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[g()]),
            effect: Effect::GrantKeyword { what: Selector::This, keyword: Keyword::Reach, duration: Duration::EndOfTurn },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Bar the Door — {2}{W} Instant. Creatures you control get +0/+4 this turn.
pub fn bar_the_door() -> CardDefinition {
    CardDefinition {
        name: "Bar the Door",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::PumpPT {
            what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
            power: Value::Const(0),
            toughness: Value::Const(4),
            duration: Duration::EndOfTurn,
        },
        ..Default::default()
    }
}

/// Emberwilde Captain — {3}{R} 4/2 Djinn Pirate. ETB: you become the monarch.
/// An opponent attacking you while you're the monarch takes damage equal to
/// the cards in their hand.
pub fn emberwilde_captain() -> CardDefinition {
    let attacker = || PlayerRef::Target(0);
    CardDefinition {
        name: "Emberwilde Captain",
        cost: cost(&[generic(3), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Djinn, CreatureType::Pirate]),
        power: 4,
        toughness: 2,
        triggered_abilities: vec![
            etb(Effect::BecomeMonarch { who: PlayerRef::You }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::ControllerAttackedDirectlyByOpponent)
                    .with_filter(Predicate::IsMonarch { who: PlayerRef::You })
                    .once_per_batch(),
                effect: Effect::DealDamage { to: Selector::Player(attacker()), amount: Value::HandSizeOf(attacker()) },
            },
        ],
        ..Default::default()
    }
}

/// Court of Ambition — {2}{B}{B} Enchantment. ETB: you become the monarch.
/// Your upkeep: each opponent loses 3 life unless they discard a card — 6
/// unless two while you're the monarch.
pub fn court_of_ambition() -> CardDefinition {
    use crate::card::WardCost;
    let squeeze = |life: i32, cards: u32| Effect::ForEachOpponent {
        body: Box::new(Effect::UnlessPlayerPays {
            who: PlayerRef::Triggerer,
            cost: WardCost::Discard(cards),
            then: Box::new(Effect::LoseLife { who: Selector::Player(PlayerRef::Triggerer), amount: Value::Const(life) }),
            if_paid: None,
        }),
    };
    CardDefinition {
        name: "Court of Ambition",
        cost: cost(&[generic(2), b(), b()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![
            etb(Effect::BecomeMonarch { who: PlayerRef::You }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                effect: Effect::If {
                    cond: Predicate::IsMonarch { who: PlayerRef::You },
                    then: Box::new(squeeze(6, 2)),
                    else_: Box::new(squeeze(3, 1)),
                },
            },
        ],
        ..Default::default()
    }
}

/// Court of Embereth — {2}{R}{R} Enchantment. ETB: you become the monarch.
/// Your upkeep: a 3/1 red Knight, then, as the monarch, X damage to each
/// opponent, X your creatures.
pub fn court_of_embereth() -> CardDefinition {
    let knight = TokenDefinition {
        name: "Knight".into(),
        power: 3,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Red],
        subtypes: creature_types(vec![CreatureType::Knight]),
        ..Default::default()
    };
    CardDefinition {
        name: "Court of Embereth",
        cost: cost(&[generic(2), r(), r()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![
            etb(Effect::BecomeMonarch { who: PlayerRef::You }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                effect: Effect::Seq(vec![
                    Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(knight) },
                    Effect::If {
                        cond: Predicate::IsMonarch { who: PlayerRef::You },
                        then: Box::new(Effect::DealDamage {
                            to: Selector::Player(PlayerRef::EachOpponent),
                            amount: Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::Creature.and(R::ControlledByYou)))),
                        }),
                        else_: Box::new(Effect::Noop),
                    },
                ]),
            },
        ],
        ..Default::default()
    }
}

/// Agatha of the Vile Cauldron — {R}{G} 1/1 Human Warlock. Activated abilities
/// of creatures you control cost {X} less (X her power, floored at one mana);
/// {4}{R}{G}: other creatures you control get +1/+1, trample and haste until
/// end of turn.
pub fn agatha_of_the_vile_cauldron() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    use crate::effect::Duration;
    let others = || Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::OtherThanSource));
    CardDefinition {
        name: "Agatha of the Vile Cauldron",
        cost: cost(&[r(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Warlock]),
        power: 1,
        toughness: 1,
        static_abilities: vec![StaticAbility {
            description: "Activated abilities of creatures you control cost {X} less to activate, where X is Agatha's power.",
            effect: StaticEffect::YourCreatureActivatedAbilitiesCostLessBySourcePower,
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4), r(), g()]),
            effect: Effect::Seq(vec![
                Effect::PumpPT { what: others(), power: Value::ONE, toughness: Value::ONE, duration: Duration::EndOfTurn },
                Effect::GrantKeywords {
                    what: others(),
                    keywords: vec![Keyword::Trample, Keyword::Haste],
                    duration: Duration::EndOfTurn,
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Gluntch, the Bestower — {1}{G}{W} 0/5 flying Jellyfish. Your end step: one
/// chosen player puts two +1/+1 counters on a creature they control, a second
/// draws a card, a third makes two Treasures.
pub fn gluntch_the_bestower() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Gluntch, the Bestower",
        cost: cost(&[generic(1), g(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Jellyfish]),
        power: 0,
        toughness: 5,
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
            effect: Effect::ChooseDistinctPlayers(vec![
                Effect::ChooseOneAmong {
                    what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    chooser: PlayerRef::You,
                    chosen: Box::new(Effect::AddCounter {
                        what: Selector::SeparatedPile { chosen: true },
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::Const(2),
                    }),
                    other: Box::new(Effect::Noop),
                },
                Effect::Draw { who: Selector::You, amount: Value::ONE },
                mint(crabomination_base::tokens::treasure_token(), Value::Const(2)),
            ]),
        }],
        ..Default::default()
    }
}

/// The Theorist, Jace Beleren — {2}{U}{U}, loyalty 3. Each opponent's draw
/// step, you draw. +1: a 1/1 blue Illusion. −2: for each opponent, return up
/// to one target artifact or creature they control to its owner's hand. −6:
/// draw three, then X +1/+1 counters on each creature you control, X your hand
/// size.
pub fn the_theorist_jace_beleren() -> CardDefinition {
    use crate::card::{CounterType, LoyaltyAbility, PlaneswalkerSubtype};
    CardDefinition {
        name: "The Theorist, Jace Beleren",
        cost: cost(&[generic(2), u(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Planeswalker],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Jace], ..Default::default() },
        base_loyalty: 3,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Draw), EventScope::OpponentControl),
            effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
        }],
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: mint(token_1_1("Illusion", Color::Blue, CreatureType::Illusion), Value::ONE),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -2,
                effect: Effect::ForEachOpponentTarget {
                    body: Box::new(Effect::ApplyToTargets {
                        max_targets: 8,
                        min_targets: 0,
                        filter: R::Artifact.or(R::Creature).and(R::ControlledByOpponent),
                        effect: Box::new(Effect::Move {
                            what: Selector::Target(0),
                            to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
                        }),
                    }),
                },
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -6,
                effect: Effect::Seq(vec![
                    Effect::Draw { who: Selector::You, amount: Value::Const(3) },
                    Effect::AddCounter {
                        what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::HandSizeOf(PlayerRef::You),
                    },
                ]),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Azula, Cunning Usurper — {2}{U}{B}{B} 4/4 Human Noble Rogue, firebending 2.
/// ETB: target opponent exiles a nontoken creature they control, then a
/// nonland card from their graveyard. During your turn you may cast the cards
/// exiled with Azula, as though they had flash, with mana of any type.
pub fn azula_cunning_usurper() -> CardDefinition {
    use crate::card::{CardId, MayPlayDuration, Zone};
    let opp = || PlayerRef::ControllerOf(std::sync::Arc::new(target_filtered(R::OpponentPlayer)));
    let exile_pick = |what: Selector| Effect::ChooseOneAmong {
        what,
        chooser: opp(),
        chosen: Box::new(Effect::ExileLinkedTo { what: Selector::SeparatedPile { chosen: true }, link: Selector::This }),
        other: Box::new(Effect::Noop),
    };
    CardDefinition {
        name: "Azula, Cunning Usurper",
        cost: cost(&[generic(2), u(), b(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Noble, CreatureType::Rogue]),
        power: 4,
        toughness: 4,
        keywords: vec![Keyword::Firebending(2)],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            exile_pick(Selector::ControlledBy { who: opp(), filter: R::Creature.and(R::NotToken) }),
            exile_pick(Selector::CardsInZone { who: opp(), zone: Zone::Graveyard, filter: R::Nonland }),
            Effect::GrantMayPlay {
                what: Selector::CardExiledWithSource,
                duration: MayPlayDuration::HolderTurnsWhileSource { holder: 0, source: CardId(0), flash: true },
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: true,
            },
            Effect::RestrictMayPlayToCasting { what: Selector::CardExiledWithSource },
        ]))],
        ..Default::default()
    }
}

/// Ozai, the Phoenix King — {2}{B}{B}{R}{R} 7/7 Human Noble; trample,
/// firebending 4, haste. Mana you'd lose becomes red instead; flying and
/// indestructible while you have six or more unspent mana.
pub fn ozai_the_phoenix_king() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let six = || Predicate::ValueAtLeast(Value::UnspentManaOf(PlayerRef::You), Value::Const(6));
    let grant = |keyword| StaticEffect::WhileCondition {
        condition: six(),
        inner: Box::new(StaticEffect::GrantKeyword { applies_to: Selector::This, keyword }),
    };
    CardDefinition {
        name: "Ozai, the Phoenix King",
        cost: cost(&[generic(2), b(), b(), r(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Noble]),
        power: 7,
        toughness: 7,
        keywords: vec![Keyword::Trample, Keyword::Firebending(4), Keyword::Haste],
        static_abilities: vec![
            StaticAbility {
                description: "If you would lose unspent mana, that mana becomes red instead.",
                effect: StaticEffect::UnspentManaBecomesRed,
            },
            StaticAbility {
                description: "Ozai has flying as long as you have six or more unspent mana.",
                effect: grant(Keyword::Flying),
            },
            StaticAbility {
                description: "Ozai has indestructible as long as you have six or more unspent mana.",
                effect: grant(Keyword::Indestructible),
            },
        ],
        ..Default::default()
    }
}

/// Zuko, Firebending Master — {1}{R} 2/2 Human Noble Ally; first strike,
/// firebending X (your experience counters). A spell you cast during combat
/// gets you an experience counter.
pub fn zuko_firebending_master() -> CardDefinition {
    let combat = Predicate::Any(
        [
            TurnStep::BeginCombat,
            TurnStep::DeclareAttackers,
            TurnStep::DeclareBlockers,
            TurnStep::FirstStrikeDamage,
            TurnStep::CombatDamage,
            TurnStep::EndCombat,
        ]
        .into_iter()
        .map(Predicate::CurrentStepIs)
        .collect(),
    );
    CardDefinition {
        name: "Zuko, Firebending Master",
        cost: cost(&[generic(1), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Noble, CreatureType::Ally]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::FirstStrike, Keyword::FirebendingExperience],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(combat),
            effect: Effect::AddExperience(Value::ONE),
        }],
        ..Default::default()
    }
}

/// Vorinclex, Monstrous Raider — {4}{G}{G} 6/6 trample, haste. Counters you
/// put on a permanent or player are doubled; counters an opponent puts are
/// halved, rounded down.
pub fn vorinclex_monstrous_raider() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Vorinclex, Monstrous Raider",
        cost: cost(&[generic(4), g(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Praetor]),
        power: 6,
        toughness: 6,
        keywords: vec![Keyword::Trample, Keyword::Haste],
        static_abilities: vec![StaticAbility {
            description: "Counters you put are doubled; counters an opponent puts are halved, rounded down.",
            effect: StaticEffect::CountersByPlacerDoubledOpponentsHalved,
        }],
        ..Default::default()
    }
}

/// Defiler of Vigor — {3}{G}{G} 6/6 trample Phyrexian Wurm. Green permanent
/// spells may pay 2 life for {G}; casting one puts a +1/+1 counter on each
/// creature you control.
pub fn defiler_of_vigor() -> CardDefinition {
    use crate::card::{CounterType, StaticAbility, StaticEffect};
    let green_permanent = || R::HasColor(Color::Green).and(R::PermanentCard);
    CardDefinition {
        name: "Defiler of Vigor",
        cost: cost(&[generic(3), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Wurm]),
        power: 6,
        toughness: 6,
        keywords: vec![Keyword::Trample],
        static_abilities: vec![StaticAbility {
            description: "Green permanent spells may pay 2 life for {G}.",
            effect: StaticEffect::PhyrexianPipForSpells { filter: green_permanent(), color: Color::Green },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::CastSpellMatches(green_permanent())),
            effect: Effect::AddCounter {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
        }],
        ..Default::default()
    }
}

/// Invigorating Surge — {2}{G} Instant. A +1/+1 counter on target creature
/// you control, then double the +1/+1 counters on it.
pub fn invigorating_surge() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Invigorating Surge",
        cost: cost(&[generic(2), g()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::AddCounter {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
            Effect::DoubleCountersOnEach { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne },
        ]),
        ..Default::default()
    }
}

/// Agrus Kos, Eternal Soldier — {3}{W} 3/4 vigilance Spirit Soldier. When it
/// becomes the target of an ability that targets only it, you may pay
/// {1}{R/W} to copy that ability for each other creature you control it could
/// target, each copy aimed at a different one.
pub fn agrus_kos_eternal_soldier() -> CardDefinition {
    CardDefinition {
        name: "Agrus Kos, Eternal Soldier",
        cost: cost(&[generic(3), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Spirit, CreatureType::Soldier]),
        power: 3,
        toughness: 4,
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::SelfSource)
                .with_filter(Predicate::AbilityOnStackTargetsOnlySource),
            effect: Effect::MayPay {
                description: "Pay {1}{R/W} to copy that ability for each other creature you control?".into(),
                mana_cost: cost(&[generic(1), hybrid(Color::Red, Color::White)]),
                body: Box::new(Effect::CopyAbilityTargetingSourceForEachOtherCreature),
                else_: None,
            },
        }],
        ..Default::default()
    }
}

fn aura_card(name: &'static str, mana: crate::mana::ManaCost, enchant: R, curse: bool) -> CardDefinition {
    use crate::card::EnchantmentSubtype;
    let mut subs = vec![EnchantmentSubtype::Aura];
    if curse {
        subs.push(EnchantmentSubtype::Curse);
    }
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: subs, ..Default::default() },
        effect: Effect::Attach { what: Selector::This, to: target_filtered(enchant) },
        ..Default::default()
    }
}

/// Light-Paws, Emperor's Voice — {1}{W} 2/2 Fox Advisor. Whenever an Aura you
/// control enters, if you cast it, you may search for an Aura with mana value
/// at most that Aura's and a name no Aura you control has, and put it onto the
/// battlefield attached to Light-Paws.
pub fn light_paws_emperors_voice() -> CardDefinition {
    use crate::card::EnchantmentSubtype;
    CardDefinition {
        name: "Light-Paws, Emperor's Voice",
        cost: cost(&[generic(1), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Fox, CreatureType::Advisor]),
        power: 2,
        toughness: 2,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(Predicate::All(vec![
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Aura),
                },
                Predicate::TriggerSourceWasCast,
            ])),
            effect: Effect::SearchAuraAttachToSource { cap: Some(Selector::TriggerSource), everywhere: false },
        }],
        ..Default::default()
    }
}

/// Clawing Torment — {B} Aura (artifact or creature). A creature it enchants
/// gets -1/-1 and can't block; the enchanted permanent's controller loses 1
/// life at their upkeep.
pub fn clawing_torment() -> CardDefinition {
    use crate::card::{ConditionalEquipBonus, EquipBonus};
    CardDefinition {
        equipped_bonus: Some(EquipBonus {
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::Creature,
                power: -1,
                toughness: -1,
                keywords: vec![Keyword::CantBlock],
                ..Default::default()
            }],
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                effect: Effect::LoseLife { who: Selector::You, amount: Value::ONE },
            }],
            ..Default::default()
        }),
        ..aura_card("Clawing Torment", cost(&[b()]), R::Artifact.or(R::Creature), false)
    }
}

/// Trespasser's Curse — {1}{B} Aura Curse (player). Whenever a creature the
/// enchanted player controls enters, they lose 1 life and you gain 1.
pub fn trespassers_curse() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnyPlayer).with_filter(Predicate::All(vec![
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature },
                Predicate::SamePlayer(PlayerRef::Triggerer, PlayerRef::EnchantedPlayer),
            ])),
            effect: Effect::Seq(vec![
                Effect::LoseLife { who: Selector::Player(PlayerRef::EnchantedPlayer), amount: Value::ONE },
                Effect::GainLife { who: Selector::You, amount: Value::ONE },
            ]),
        }],
        ..aura_card("Trespasser's Curse", cost(&[generic(1), b()]), R::Player, true)
    }
}

/// Vampiric Link — {B} Aura. Whenever enchanted creature deals damage, you
/// gain that much life.
pub fn vampiric_link() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsDamage, EventScope::EnchantedBySource),
            effect: Effect::GainLife { who: Selector::You, amount: Value::TriggerEventAmount },
        }],
        ..aura_card("Vampiric Link", cost(&[b()]), R::Creature, false)
    }
}

/// Faerie Harbinger — {3}{U} 2/2 flash, flying Faerie Wizard. ETB: you may
/// search for a Faerie card and put it on top of your library.
pub fn faerie_harbinger() -> CardDefinition {
    CardDefinition {
        name: "Faerie Harbinger",
        cost: cost(&[generic(3), u()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Faerie, CreatureType::Wizard]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Search for a Faerie card to put on top?".into(),
            body: Box::new(Effect::Search {
                who: PlayerRef::You,
                filter: R::HasCreatureType(CreatureType::Faerie),
                to: ZoneDest::Library { who: PlayerRef::You, pos: crate::effect::LibraryPosition::Top },
            }),
        })],
        ..Default::default()
    }
}

/// Voracious Tome-Skimmer — {U/B}{U/B}{U/B} 2/3 flying Faerie Rogue. A spell
/// you cast during an opponent's turn lets you pay 1 life to draw.
pub fn voracious_tome_skimmer() -> CardDefinition {
    CardDefinition {
        name: "Voracious Tome-Skimmer",
        cost: cost(&[hybrid(Color::Blue, Color::Black), hybrid(Color::Blue, Color::Black), hybrid(Color::Blue, Color::Black)]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Faerie, CreatureType::Rogue]),
        power: 2,
        toughness: 3,
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::PlayerIsOpponent { who: PlayerRef::ActivePlayer }),
            effect: Effect::MayPayLife {
                description: "Pay 1 life to draw a card?".into(),
                amount: Value::ONE,
                body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                else_: None,
            },
        }],
        ..Default::default()
    }
}

/// Harmonized Crescendo — {4}{U}{U} Instant, convoke. Choose a creature type;
/// draw a card for each permanent you control of that type.
pub fn harmonized_crescendo() -> CardDefinition {
    CardDefinition {
        name: "Harmonized Crescendo",
        cost: cost(&[generic(4), u(), u()]),
        card_types: vec![CardType::Instant],
        keywords: vec![Keyword::Convoke],
        effect: Effect::ChooseCreatureTypeThen {
            who: PlayerRef::You,
            then: Box::new(Effect::Draw {
                who: Selector::You,
                amount: Value::count(Selector::EachPermanent(R::ControlledByYou.and(R::IsSourceChosenCreatureType))),
            }),
        },
        ..Default::default()
    }
}

/// Unwind — {2}{U} Instant. Counter target noncreature spell; untap up to
/// three lands.
pub fn unwind() -> CardDefinition {
    CardDefinition {
        name: "Unwind",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::CounterSpell { what: target_filtered(crate::card::SelectionRequirement::IsSpellOnStack.and(R::Noncreature)) },
            Effect::Untap {
                what: Selector::EachPermanent(R::Land.and(R::Tapped)),
                up_to: Some(Value::Const(3)),
            },
        ]),
        ..Default::default()
    }
}

/// Transcendent Message — {X}{U}{U}{U}{U} Instant, convoke. Draw X cards.
pub fn transcendent_message() -> CardDefinition {
    use crate::mana::x;
    CardDefinition {
        name: "Transcendent Message",
        cost: cost(&[x(), u(), u(), u(), u()]),
        card_types: vec![CardType::Instant],
        keywords: vec![Keyword::Convoke],
        effect: Effect::Draw { who: Selector::You, amount: Value::XFromCost },
        ..Default::default()
    }
}

/// Explosive Singularity — {8}{R}{R} Sorcery. You may tap any number of
/// untapped creatures you control as you cast it; it costs {1} less for each.
/// 10 damage to any target.
pub fn explosive_singularity() -> CardDefinition {
    CardDefinition {
        name: "Explosive Singularity",
        cost: cost(&[generic(8), r(), r()]),
        card_types: vec![CardType::Sorcery],
        keywords: vec![Keyword::TapCreaturesForGeneric],
        effect: Effect::DealDamage { to: crate::effect::shortcut::target_any(), amount: Value::Const(10) },
        ..Default::default()
    }
}

/// Skyclave Pick-Axe — {G} Equipment. ETB: attach to target creature you
/// control. Landfall: equipped creature gets +2/+2 until end of turn. Equip
/// {2}{G}.
pub fn skyclave_pick_axe() -> CardDefinition {
    use crate::effect::Duration;
    use crate::effect::shortcut::landfall;
    CardDefinition {
        name: "Skyclave Pick-Axe",
        cost: cost(&[g()]),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![crate::card::ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(2), g()]))],
        triggered_abilities: vec![
            etb(Effect::Attach { what: Selector::This, to: target_filtered(R::Creature.and(R::ControlledByYou)) }),
            landfall(Effect::PumpPT {
                what: Selector::AttachedTo(std::sync::Arc::new(Selector::This)),
                power: Value::Const(2),
                toughness: Value::Const(2),
                duration: Duration::EndOfTurn,
            }),
        ],
        ..Default::default()
    }
}

/// Staff of Titania — {2} Equipment. Equipped creature gets +X/+X, X your
/// Forests; when it attacks, create a 1/1 green Forest Dryad land creature
/// token. Equip {3}.
pub fn staff_of_titania() -> CardDefinition {
    use crate::card::{EquipBonus, EquipScale, LandType};
    let dryad = TokenDefinition {
        name: "Forest Dryad".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Land, CardType::Creature],
        colors: vec![Color::Green],
        activated_abilities: vec![crate::sets::tap_add(Color::Green)],
        subtypes: Subtypes { creature_types: vec![CreatureType::Dryad], land_types: vec![LandType::Forest], ..Default::default() },
        ..Default::default()
    };
    CardDefinition {
        name: "Staff of Titania",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![crate::card::ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(3)]))],
        equipped_bonus: Some(EquipBonus {
            scale: Some(EquipScale {
                filter: R::HasLandType(LandType::Forest).and(R::ControlledByYou),
                per_power: 1,
                per_toughness: 1,
                ..Default::default()
            }),
            // The Equipment's own trigger (CR 603.3a): "you" is its controller.
            triggers_on_equipment: true,
            triggered_abilities: vec![on_attack(mint(dryad, Value::ONE))],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Scythecat Cub — {1}{G} 2/2 trample Cat. Landfall: a +1/+1 counter on
/// target creature you control — the second resolution this turn doubles its
/// +1/+1 counters instead. (Counted to the tenth landfall a turn.)
pub fn scythecat_cub() -> CardDefinition {
    use crate::card::CounterType;
    use crate::effect::shortcut::landfall;
    let counter = || Effect::AddCounter {
        what: target_filtered(R::Creature.and(R::ControlledByYou)),
        kind: CounterType::PlusOnePlusOne,
        amount: Value::ONE,
    };
    let mut branches = vec![
        counter(),
        Effect::DoubleCountersOnEach {
            what: target_filtered(R::Creature.and(R::ControlledByYou)),
            kind: CounterType::PlusOnePlusOne,
        },
    ];
    branches.extend((0..8).map(|_| counter()));
    CardDefinition {
        name: "Scythecat Cub",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Cat]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![landfall(Effect::NthResolutionThisTurn { branches })],
        ..Default::default()
    }
}

/// Roaring Earth — {1}{G} Enchantment. Landfall: a +1/+1 counter on target
/// creature or Vehicle you control. Channel — {X}{G}{G}, discard it: X +1/+1
/// counters on target land you control; it becomes a 0/0 green Spirit
/// creature with haste that's still a land.
pub fn roaring_earth() -> CardDefinition {
    use crate::card::{ArtifactSubtype, CounterType};
    use crate::effect::Duration;
    use crate::effect::shortcut::landfall;
    use crate::mana::x;
    CardDefinition {
        name: "Roaring Earth",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![landfall(Effect::AddCounter {
            what: target_filtered(
                R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)).and(R::ControlledByYou),
            ),
            kind: CounterType::PlusOnePlusOne,
            amount: Value::ONE,
        })],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[x(), g(), g()]),
            from_hand: true,
            discard_self_cost: true,
            effect: Effect::Seq(vec![
                Effect::AddCounter {
                    what: target_filtered(R::Land.and(R::ControlledByYou)),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::XFromCost,
                },
                Effect::BecomeCreature {
                    what: Selector::Target(0),
                    power: Value::Const(0),
                    toughness: Value::Const(0),
                    creature_types: vec![CreatureType::Spirit],
                    keywords: vec![Keyword::Haste],
                    duration: Duration::Permanent,
                },
                Effect::BecomeColor {
                    what: Selector::Target(0),
                    colors: vec![Color::Green],
                    duration: Duration::Permanent,
                    additive: false,
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Longshot, Rebel Bowman — {3}{R} 3/3 reach Human Rebel Ally. Noncreature
/// spells you cast cost {1} less; casting one deals 2 damage to each opponent.
pub fn longshot_rebel_bowman() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Longshot, Rebel Bowman",
        cost: cost(&[generic(3), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Rebel, CreatureType::Ally]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Reach],
        static_abilities: vec![StaticAbility {
            description: "Noncreature spells you cast cost {1} less to cast.",
            effect: StaticEffect::CostReduction { filter: R::Noncreature, amount: 1 },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::CastSpellMatches(R::Noncreature)),
            effect: Effect::DealDamage { to: Selector::Player(PlayerRef::EachOpponent), amount: Value::Const(2) },
        }],
        ..Default::default()
    }
}

/// Allied Teamwork — {2}{W} Enchantment. ETB: a 1/1 white Ally. Allies you
/// control get +1/+1.
pub fn allied_teamwork() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Allied Teamwork",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![etb(mint(token_1_1("Ally", Color::White, CreatureType::Ally), Value::ONE))],
        static_abilities: vec![StaticAbility {
            description: "Allies you control get +1/+1.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(R::HasCreatureType(CreatureType::Ally).and(R::ControlledByYou)),
                power: 1,
                toughness: 1,
            },
        }],
        ..Default::default()
    }
}

/// Sokka's Charge — {3}{W} Enchantment. During your turn, Allies you control
/// have double strike and lifelink.
pub fn sokkas_charge() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let grant = |keyword| StaticEffect::WhileYourTurn {
        inner: Box::new(StaticEffect::GrantKeyword {
            applies_to: Selector::EachPermanent(R::HasCreatureType(CreatureType::Ally).and(R::ControlledByYou)),
            keyword,
        }),
    };
    CardDefinition {
        name: "Sokka's Charge",
        cost: cost(&[generic(3), w()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![
            StaticAbility { description: "During your turn, Allies you control have double strike.", effect: grant(Keyword::DoubleStrike) },
            StaticAbility { description: "During your turn, Allies you control have lifelink.", effect: grant(Keyword::Lifelink) },
        ],
        ..Default::default()
    }
}

/// Chandra's Pyreling — {1}{R} 1/3 Elemental Lizard. Whenever a source you
/// control deals noncombat damage to an opponent, +1/+0 and double strike
/// until end of turn.
pub fn chandras_pyreling() -> CardDefinition {
    use crate::effect::Duration;
    CardDefinition {
        name: "Chandra's Pyreling",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elemental, CreatureType::Lizard]),
        power: 1,
        toughness: 3,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PlayerDealtNoncombatDamage, EventScope::YourSourceDamagedOpponent),
            effect: Effect::Seq(vec![
                Effect::PumpPT { what: Selector::This, power: Value::ONE, toughness: Value::Const(0), duration: Duration::EndOfTurn },
                Effect::GrantKeywords { what: Selector::This, keywords: vec![Keyword::DoubleStrike], duration: Duration::EndOfTurn },
            ]),
        }],
        ..Default::default()
    }
}

/// Hissing Iguanar — {2}{R} 3/1 Lizard. Whenever another creature dies, you
/// may have it deal 1 damage to target player or planeswalker.
pub fn hissing_iguanar() -> CardDefinition {
    CardDefinition {
        name: "Hissing Iguanar",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Lizard]),
        power: 3,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer)
                .with_filter(Predicate::Not(Box::new(Predicate::TriggerSourceIsSelf))),
            effect: Effect::MayDo {
                description: "Deal 1 damage to target player or planeswalker?".into(),
                body: Box::new(Effect::DealDamage {
                    to: target_filtered(R::Player.or(R::Planeswalker)),
                    amount: Value::ONE,
                }),
            },
        }],
        ..Default::default()
    }
}

/// Master of Barbs — {1}{R} 2/1 menace Lizard Bard. Whenever one or more
/// opponents are dealt noncombat damage, creatures you control get +1/+0
/// until end of turn.
pub fn master_of_barbs() -> CardDefinition {
    use crate::effect::Duration;
    CardDefinition {
        name: "Master of Barbs",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Lizard, CreatureType::Bard]),
        power: 2,
        toughness: 1,
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PlayerDealtNoncombatDamage, EventScope::OpponentControl).once_per_batch(),
            effect: Effect::PumpPT {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                power: Value::ONE,
                toughness: Value::Const(0),
                duration: Duration::EndOfTurn,
            },
        }],
        ..Default::default()
    }
}

/// Collective Inferno — {3}{R}{R} Enchantment, convoke. As it enters, choose a
/// creature type; sources you control of that type deal double damage.
pub fn collective_inferno() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Collective Inferno",
        cost: cost(&[generic(3), r(), r()]),
        card_types: vec![CardType::Enchantment],
        keywords: vec![Keyword::Convoke],
        as_enters_effect: Some(Effect::NameCreatureType { what: Selector::This }),
        static_abilities: vec![StaticAbility {
            description: "Double all damage that sources you control of the chosen type would deal.",
            effect: StaticEffect::DoubleDamageFromControlledMatching { filter: R::IsSourceChosenCreatureType },
        }],
        ..Default::default()
    }
}

/// Ingenuity Engine — {7} Artifact, cascade. {1}, {T}, sacrifice an artifact:
/// return target artifact you control to its owner's hand.
pub fn ingenuity_engine() -> CardDefinition {
    CardDefinition {
        name: "Ingenuity Engine",
        cost: cost(&[generic(7)]),
        card_types: vec![CardType::Artifact],
        keywords: vec![Keyword::Cascade],
        triggered_abilities: vec![crate::effect::shortcut::cascade(7)],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            sac_other_filter: Some((R::Artifact, 1)),
            sac_other_may_be_source: true,
            effect: Effect::Move {
                what: target_filtered(R::Artifact.and(R::ControlledByYou)),
                to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Alena, Kessig Trapper — {4}{R} 4/3 first strike Human Scout, partner. {T}:
/// add {R} equal to the greatest power among creatures you control that
/// entered this turn.
pub fn alena_kessig_trapper() -> CardDefinition {
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Alena, Kessig Trapper",
        cost: cost(&[generic(4), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Scout]),
        power: 4,
        toughness: 3,
        keywords: vec![Keyword::FirstStrike, Keyword::Partner],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::OfColor(
                    Color::Red,
                    Value::PowerOf(std::sync::Arc::new(Selector::GreatestPowerControlledMatching(R::Creature.and(R::EnteredThisTurn)))),
                ),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Maelstrom Colossus — {8} 7/7 Golem artifact creature with cascade.
pub fn maelstrom_colossus() -> CardDefinition {
    CardDefinition {
        name: "Maelstrom Colossus",
        cost: cost(&[generic(8)]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Golem]),
        power: 7,
        toughness: 7,
        keywords: vec![Keyword::Cascade],
        triggered_abilities: vec![crate::effect::shortcut::cascade(8)],
        ..Default::default()
    }
}

/// Myojin of Roaring Blades — {5}{R}{R}{R} 7/4 Spirit. Enters with an
/// indestructible counter if cast from hand; remove one: 7 damage to each of
/// up to three targets.
pub fn myojin_of_roaring_blades() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Myojin of Roaring Blades",
        cost: cost(&[generic(5), r(), r(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Spirit]),
        power: 7,
        toughness: 4,
        enters_with_counters: Some((
            CounterType::Indestructible,
            Value::IfPred { pred: Box::new(Predicate::CastFromHand), then: std::sync::Arc::new(Value::ONE), else_: std::sync::Arc::new(Value::ZERO) },
        )),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Indestructible, 1)),
            effect: Effect::ApplyToTargets {
                max_targets: 3,
                min_targets: 0,
                filter: R::Creature.or(R::Player).or(R::Planeswalker).or(R::HasCardType(CardType::Battle)),
                effect: Box::new(Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(7) }),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Arbaaz Mir — {R}{W} 2/2 Human Assassin. Whenever it or another nontoken
/// historic permanent you control enters, 1 damage to each opponent and you
/// gain 1 life.
pub fn arbaaz_mir() -> CardDefinition {
    CardDefinition {
        name: "Arbaaz Mir",
        cost: cost(&[r(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Assassin]),
        power: 2,
        toughness: 2,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(Predicate::Any(vec![
                Predicate::TriggerSourceIsSelf,
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::historic().and(R::NotToken) },
            ])),
            effect: Effect::Seq(vec![
                Effect::DealDamage { to: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE },
                Effect::GainLife { who: Selector::You, amount: Value::ONE },
            ]),
        }],
        ..Default::default()
    }
}

/// Gala Greeters — {1}{G} 1/1 Elf Druid. Alliance: whenever another creature
/// you control enters, choose one not chosen this turn — a +1/+1 counter on
/// it, a tapped Treasure, or 2 life.
pub fn gala_greeters() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Gala Greeters",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Druid]),
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(Predicate::All(vec![
                Predicate::Not(Box::new(Predicate::TriggerSourceIsSelf)),
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature },
            ])),
            effect: Effect::ChooseUnchosenModeThisTurn {
                modes: vec![
                    Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
                    mint(TokenDefinition { tapped: true, ..crabomination_base::tokens::treasure_token() }, Value::ONE),
                    Effect::GainLife { who: Selector::You, amount: Value::Const(2) },
                ],
            },
        }],
        ..Default::default()
    }
}

/// Saltskitter — {3}{W} 3/4 Wurm. Whenever another creature enters, exile it;
/// it returns under its owner's control at the beginning of the next end step.
pub fn saltskitter() -> CardDefinition {
    CardDefinition {
        name: "Saltskitter",
        cost: cost(&[generic(3), w()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Wurm]),
        power: 3,
        toughness: 4,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnyPlayer).with_filter(Predicate::All(vec![
                Predicate::Not(Box::new(Predicate::TriggerSourceIsSelf)),
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature },
            ])),
            effect: Effect::ExileReturnToOwnerNextEndStep { what: Selector::This, tapped: false },
        }],
        ..Default::default()
    }
}

/// Blessed Sanctuary — {3}{W}{W} Enchantment. Prevent all noncombat damage to
/// you and creatures you control. Whenever a nontoken creature you control
/// enters, create a 2/2 white Unicorn.
pub fn blessed_sanctuary() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let unicorn = TokenDefinition {
        name: "Unicorn".into(),
        power: 2,
        toughness: 2,
        card_types: vec![CardType::Creature],
        colors: vec![Color::White],
        subtypes: creature_types(vec![CreatureType::Unicorn]),
        ..Default::default()
    };
    CardDefinition {
        name: "Blessed Sanctuary",
        cost: cost(&[generic(3), w(), w()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![
            StaticAbility {
                description: "Prevent all noncombat damage that would be dealt to you.",
                effect: StaticEffect::PreventNoncombatDamageToYou,
            },
            StaticAbility {
                description: "Prevent all noncombat damage that would be dealt to creatures you control.",
                effect: StaticEffect::PreventNoncombatDamageToYourCreatures,
            },
        ],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: R::Creature.and(R::NotToken),
            }),
            effect: mint(unicorn, Value::ONE),
        }],
        ..Default::default()
    }
}

/// Ayula, Queen Among Bears — {1}{G} 2/2 Bear. Whenever another Bear you
/// control enters, choose one — two +1/+1 counters on target Bear; or target
/// Bear you control fights target creature you don't control.
pub fn ayula_queen_among_bears() -> CardDefinition {
    use crate::card::CounterType;
    let bear = || R::HasCreatureType(CreatureType::Bear);
    CardDefinition {
        name: "Ayula, Queen Among Bears",
        cost: cost(&[generic(1), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Bear]),
        power: 2,
        toughness: 2,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(Predicate::All(vec![
                Predicate::Not(Box::new(Predicate::TriggerSourceIsSelf)),
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: bear() },
            ])),
            effect: Effect::ChooseMode(vec![
                Effect::AddCounter {
                    what: target_filtered(bear().and(R::Creature)),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::Const(2),
                },
                Effect::Fight {
                    attacker: target_filtered(bear().and(R::Creature).and(R::ControlledByYou)),
                    defender: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) },
                },
            ]),
        }],
        ..Default::default()
    }
}

/// Beorn the Fierce — {3}{G}{G} 6/6 trample Bear Shapeshifter Warrior. Other
/// Bears you control get +2/+2. At the beginning of combat on your turn, a
/// trample counter on up to one target creature you control, which becomes a
/// Bear too; then with three or more Bears, draw two.
pub fn beorn_the_fierce() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    use crate::effect::Duration;
    let bear = || R::HasCreatureType(CreatureType::Bear);
    CardDefinition {
        name: "Beorn the Fierce",
        cost: cost(&[generic(3), g(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Bear, CreatureType::Shapeshifter, CreatureType::Warrior]),
        power: 6,
        toughness: 6,
        keywords: vec![Keyword::Trample],
        static_abilities: vec![StaticAbility {
            description: "Other Bears you control get +2/+2.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(bear().and(R::Creature).and(R::ControlledByYou).and(R::OtherThanSource)),
                power: 2,
                toughness: 2,
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
            effect: Effect::Seq(vec![
                Effect::OptionalTargets {
                    min: 0,
                    body: Box::new(Effect::Seq(vec![
                        Effect::AddKeywordCounter {
                            what: target_filtered(R::Creature.and(R::ControlledByYou)),
                            keyword: Keyword::Trample,
                            amount: Value::ONE,
                        },
                        Effect::AddCreatureTypes {
                            what: Selector::Target(0),
                            creature_types: vec![CreatureType::Bear],
                            duration: Duration::Permanent,
                        },
                    ])),
                },
                Effect::If {
                    cond: Predicate::ValueAtLeast(
                        Value::count(Selector::EachPermanent(bear().and(R::Creature).and(R::ControlledByYou))),
                        Value::Const(3),
                    ),
                    then: Box::new(Effect::Draw { who: Selector::You, amount: Value::Const(2) }),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        }],
        ..Default::default()
    }
}

/// King Darien XLVIII — {1}{G}{W} 2/3 Human Soldier. Other creatures you
/// control get +1/+1. {3}{G}{W}: a +1/+1 counter on it and a 1/1 white
/// Soldier. Sacrifice it: creature tokens you control gain hexproof and
/// indestructible until end of turn.
pub fn king_darien_xlviii() -> CardDefinition {
    use crate::card::{CounterType, StaticAbility, StaticEffect};
    use crate::effect::Duration;
    CardDefinition {
        name: "King Darien XLVIII",
        cost: cost(&[generic(1), g(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Soldier]),
        power: 2,
        toughness: 3,
        static_abilities: vec![StaticAbility {
            description: "Other creatures you control get +1/+1.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::OtherThanSource)),
                power: 1,
                toughness: 1,
            },
        }],
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(3), g(), w()]),
                effect: Effect::Seq(vec![
                    Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
                    mint(token_1_1("Soldier", Color::White, CreatureType::Soldier), Value::ONE),
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                sac_cost: true,
                effect: Effect::GrantKeywords {
                    what: Selector::EachPermanent(R::Creature.and(R::IsToken).and(R::ControlledByYou)),
                    keywords: vec![Keyword::Hexproof, Keyword::Indestructible],
                    duration: Duration::EndOfTurn,
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Wilson, Refined Grizzly — {1}{G} 2/2 Bear Warrior. Can't be countered;
/// reach, vigilance, trample; ward {2}; choose a Background.
pub fn wilson_refined_grizzly() -> CardDefinition {
    use crate::card::WardCost;
    CardDefinition {
        name: "Wilson, Refined Grizzly",
        cost: cost(&[generic(1), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Bear, CreatureType::Warrior]),
        power: 2,
        toughness: 2,
        keywords: vec![
            Keyword::CantBeCountered,
            Keyword::Reach,
            Keyword::Vigilance,
            Keyword::Trample,
            Keyword::Ward(WardCost::Mana(cost(&[generic(2)]))),
            Keyword::ChooseABackground,
        ],
        ..Default::default()
    }
}

/// Greymond, Avacyn's Stalwart — {2}{W}{W} 3/4 Human Soldier. As it enters,
/// choose two of first strike, vigilance and lifelink; Humans you control have
/// them. With four or more Humans, Humans you control get +2/+2. (The pair is
/// the source's chosen number: 1 first strike + vigilance, 2 first strike +
/// lifelink, 3 vigilance + lifelink.)
pub fn greymond_avacyns_stalwart() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let humans = || Selector::EachPermanent(R::HasCreatureType(CreatureType::Human).and(R::Creature).and(R::ControlledByYou));
    let n = || Value::ChosenNumberOfSource;
    let is = |k: i32| Predicate::All(vec![Predicate::ValueAtLeast(n(), Value::Const(k)), Predicate::ValueAtMost(n(), Value::Const(k))]);
    let grant = |condition: Predicate, keyword: Keyword, description: &'static str| StaticAbility {
        description,
        effect: StaticEffect::WhileCondition {
            condition,
            inner: Box::new(StaticEffect::GrantKeyword { applies_to: humans(), keyword }),
        },
    };
    CardDefinition {
        name: "Greymond, Avacyn's Stalwart",
        cost: cost(&[generic(2), w(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Soldier]),
        power: 3,
        toughness: 4,
        as_enters_effect: Some(Effect::AsEntersChooseMode(vec![
            Effect::SetSourceChosenNumber(1),
            Effect::SetSourceChosenNumber(2),
            Effect::SetSourceChosenNumber(3),
        ])),
        static_abilities: vec![
            grant(Predicate::Any(vec![is(1), is(2)]), Keyword::FirstStrike, "Humans you control have first strike (if chosen)."),
            grant(Predicate::Any(vec![is(1), is(3)]), Keyword::Vigilance, "Humans you control have vigilance (if chosen)."),
            grant(Predicate::Any(vec![is(2), is(3)]), Keyword::Lifelink, "Humans you control have lifelink (if chosen)."),
            StaticAbility {
                description: "As long as you control four or more Humans, Humans you control get +2/+2.",
                effect: StaticEffect::WhileCondition {
                    condition: Predicate::ValueAtLeast(Value::count(humans()), Value::Const(4)),
                    inner: Box::new(StaticEffect::PumpPT { applies_to: humans(), power: 2, toughness: 2 }),
                },
            },
        ],
        ..Default::default()
    }
}

/// Hope of Ghirapur — {1} 1/1 flying legendary artifact creature Thopter.
/// Sacrifice it: until your next turn, target player it dealt combat damage
/// this turn can't cast noncreature spells.
pub fn hope_of_ghirapur() -> CardDefinition {
    CardDefinition {
        name: "Hope of Ghirapur",
        cost: cost(&[generic(1)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Thopter]),
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::CantCastNoncreatureUntilYourNextTurn {
                who: target_filtered(R::Player.and(R::PlayerCombatDamagedBySourceThisTurn)),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Lena, Selfless Champion — {4}{W}{W} 3/3 Human Knight. ETB: a 1/1 white
/// Soldier for each nontoken creature you control. Sacrifice it: creatures you
/// control with power less than its power gain indestructible until end of
/// turn.
pub fn lena_selfless_champion() -> CardDefinition {
    use crate::effect::Duration;
    CardDefinition {
        name: "Lena, Selfless Champion",
        cost: cost(&[generic(4), w(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Knight]),
        power: 3,
        toughness: 3,
        triggered_abilities: vec![etb(mint(
            token_1_1("Soldier", Color::White, CreatureType::Soldier),
            Value::count(Selector::EachPermanent(R::Creature.and(R::NotToken).and(R::ControlledByYou))),
        ))],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::GrantKeywords {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::PowerLessThanSource)),
                keywords: vec![Keyword::Indestructible],
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Phoenix Chick — {R} 1/1 flying, haste Phoenix; can't block. Whenever you
/// attack with three or more creatures, you may pay {R}{R} to return it from
/// your graveyard tapped and attacking with a +1/+1 counter.
pub fn phoenix_chick() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Phoenix Chick",
        cost: cost(&[r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phoenix]),
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Flying, Keyword::Haste, Keyword::CantBlock],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::YouAttack, EventScope::FromYourGraveyard).with_filter(Predicate::ValueAtLeast(
                Value::count(Selector::EachPermanent(R::Creature.and(R::IsAttacking).and(R::ControlledByYou))),
                Value::Const(3),
            )),
            effect: Effect::MayPay {
                description: "Pay {R}{R} to return Phoenix Chick tapped and attacking?".into(),
                mana_cost: cost(&[r(), r()]),
                body: Box::new(Effect::Seq(vec![
                    Effect::Move { what: Selector::This, to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true } },
                    Effect::JoinCombatAttackingChosen { cleanup: crate::effect::AttackingTokenCleanup::None, what: Selector::This },
                    Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
                ])),
                else_: None,
            },
        }],
        ..Default::default()
    }
}

/// Mr. Orfeo, the Boulder — {1}{B}{R}{G} 2/4 Rhino Warrior. Whenever you
/// attack, double target creature's power until end of turn.
pub fn mr_orfeo_the_boulder() -> CardDefinition {
    use crate::effect::Duration;
    CardDefinition {
        name: "Mr. Orfeo, the Boulder",
        cost: cost(&[generic(1), b(), r(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Rhino, CreatureType::Warrior]),
        power: 2,
        toughness: 4,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::YouAttack, EventScope::YourControl),
            effect: Effect::DoublePower { what: target_filtered(R::Creature), times: Value::ONE, duration: Duration::EndOfTurn },
        }],
        ..Default::default()
    }
}

/// Riveteers Ascendancy — {B}{R}{G} Enchantment. Whenever you sacrifice a
/// creature, you may return target creature card with lesser mana value from
/// your graveyard to the battlefield tapped. Once each turn.
pub fn riveteers_ascendancy() -> CardDefinition {
    CardDefinition {
        name: "Riveteers Ascendancy",
        cost: cost(&[b(), r(), g()]),
        card_types: vec![CardType::Enchantment],
        // "Do this only once each turn": spent when the return is taken.
        triggered_abilities: vec![crate::effect::shortcut::once_each_turn_on_take(TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureSacrificed, EventScope::YourControl),
            effect: Effect::MayDo {
                description: "Return a creature card with lesser mana value tapped?".into(),
                body: Box::new(Effect::Move {
                    what: target_filtered(R::Creature.and(R::InYourGraveyard).and(R::ManaValueLessThanEventAmount)),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                }),
            },
        })],
        ..Default::default()
    }
}

/// Chakram Retriever — {4}{U} 2/4 Elemental Dog, partner with Chakram
/// Slinger. Whenever you cast a spell during your turn, untap target creature.
pub fn chakram_retriever() -> CardDefinition {
    CardDefinition {
        name: "Chakram Retriever",
        cost: cost(&[generic(4), u()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elemental, CreatureType::Dog]),
        power: 2,
        toughness: 4,
        keywords: vec![Keyword::PartnerWith("Chakram Slinger".into())],
        triggered_abilities: vec![crate::effect::shortcut::partner_with_search("Chakram Slinger"), TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::IsTurnOf(PlayerRef::You)),
            effect: Effect::Untap { what: target_filtered(R::Creature), up_to: None },
        }],
        ..Default::default()
    }
}

/// Zimone, Paradox Sculptor — {2}{G}{U} 1/4 Human Wizard. At the beginning of
/// combat on your turn, a +1/+1 counter on each of up to two target creatures
/// you control. {G}{U}, {T}: double each kind of counter on up to two target
/// creatures and/or artifacts you control.
pub fn zimone_paradox_sculptor() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Zimone, Paradox Sculptor",
        cost: cost(&[generic(2), g(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Wizard]),
        power: 1,
        toughness: 4,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
            effect: Effect::ApplyToTargets {
                max_targets: 2,
                min_targets: 0,
                filter: R::Creature.and(R::ControlledByYou),
                effect: Box::new(Effect::AddCounter { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, amount: Value::ONE }),
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[g(), u()]),
            tap_cost: true,
            effect: Effect::ApplyToTargets {
                max_targets: 2,
                min_targets: 0,
                filter: R::Creature.or(R::Artifact).and(R::ControlledByYou),
                effect: Box::new(Effect::DoubleAllCountersOn { what: Selector::Target(0) }),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Brokers Ascendancy — {G}{W}{U} Enchantment. At the beginning of your end
/// step, a +1/+1 counter on each creature you control and a loyalty counter on
/// each planeswalker you control.
pub fn brokers_ascendancy() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Brokers Ascendancy",
        cost: cost(&[g(), w(), u()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
            effect: Effect::Seq(vec![
                Effect::AddCounter {
                    what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                },
                Effect::AddCounter {
                    what: Selector::EachPermanent(R::Planeswalker.and(R::ControlledByYou)),
                    kind: CounterType::Loyalty,
                    amount: Value::ONE,
                },
            ]),
        }],
        ..Default::default()
    }
}

/// Generous Plunderer — {1}{R} 2/2 menace Human Rogue. At your upkeep you may
/// make a Treasure; when you do, target opponent makes a tapped Treasure.
/// Attacking, it deals damage to the defending player equal to the artifacts
/// they control.
pub fn generous_plunderer() -> CardDefinition {
    let treasure = crabomination_base::tokens::treasure_token;
    CardDefinition {
        name: "Generous Plunderer",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Rogue]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                effect: Effect::MayDo {
                    description: "Create a Treasure (an opponent gets a tapped one)?".into(),
                    body: Box::new(Effect::Seq(vec![
                        mint(treasure(), Value::ONE),
                        Effect::ReflexiveTrigger {
                            body: Box::new(Effect::CreateToken {
                                who: PlayerRef::ControllerOf(std::sync::Arc::new(target_filtered(R::OpponentPlayer))),
                                count: Value::ONE,
                                definition: Arc::new(TokenDefinition { tapped: true, ..treasure() }),
                            }),
                        },
                    ])),
                },
            },
            on_attack(Effect::DealDamage {
                to: Selector::Player(PlayerRef::DefendingPlayer),
                amount: Value::count(Selector::EachPermanent(R::Artifact.and(R::ControlledByDefendingPlayer))),
            }),
        ],
        ..Default::default()
    }
}

/// Jan Jansen, Chaos Crafter — {R}{W}{B} 3/3 haste Gnome Artificer. {T},
/// sacrifice an artifact creature: two Treasures. {T}, sacrifice a noncreature
/// artifact: two 1/1 Construct artifact creatures.
pub fn jan_jansen_chaos_crafter() -> CardDefinition {
    let construct = TokenDefinition {
        name: "Construct".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Construct]),
        ..Default::default()
    };
    CardDefinition {
        name: "Jan Jansen, Chaos Crafter",
        cost: cost(&[r(), w(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Gnome, CreatureType::Artificer]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Haste],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                sac_other_may_be_source: true,
                sac_other_filter: Some((R::Artifact.and(R::Creature), 1)),
                effect: mint(crabomination_base::tokens::treasure_token(), Value::Const(2)),
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                sac_other_may_be_source: true,
                sac_other_filter: Some((R::Artifact.and(R::Noncreature), 1)),
                effect: mint(construct, Value::Const(2)),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Smaug the Magnificent — {2}{R}{R} 4/3 flying, haste Dragon. Attacking, he
/// deals damage equal to your Treasures to any target. Your upkeep: a
/// Treasure.
pub fn smaug_the_magnificent() -> CardDefinition {
    CardDefinition {
        name: "Smaug the Magnificent",
        cost: cost(&[generic(2), r(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Dragon]),
        power: 4,
        toughness: 3,
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![
            on_attack(Effect::DealDamage {
                to: crate::effect::shortcut::target_any(),
                amount: Value::count(Selector::EachPermanent(R::ControlledByYou.and(R::HasArtifactSubtype(crate::card::ArtifactSubtype::Treasure)))),
            }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                effect: mint(crabomination_base::tokens::treasure_token(), Value::ONE),
            },
        ],
        ..Default::default()
    }
}

/// Icatian Moneychanger — {W} 0/2 Human. Enters with three credit counters;
/// ETB: 3 damage to you. Your upkeep: a credit counter. Sacrifice it during
/// your upkeep: gain 1 life per credit counter.
pub fn icatian_moneychanger() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Icatian Moneychanger",
        cost: cost(&[w()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human]),
        power: 0,
        toughness: 2,
        enters_with_counters: Some((CounterType::Credit, Value::Const(3))),
        triggered_abilities: vec![
            etb(Effect::DealDamage { to: Selector::Player(PlayerRef::You), amount: Value::Const(3) }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                effect: Effect::AddCounter { what: Selector::This, kind: CounterType::Credit, amount: Value::ONE },
            },
        ],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            condition: Some(Predicate::All(vec![
                Predicate::IsTurnOf(PlayerRef::You),
                Predicate::CurrentStepIs(TurnStep::Upkeep),
            ])),
            effect: Effect::GainLife {
                who: Selector::You,
                amount: Value::CountersOn { what: std::sync::Arc::new(Selector::This), kind: CounterType::Credit },
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Shang-Chi, Master of Kung Fu — {1}{G} 2/2 Human Warrior Hero. Your
/// creatures' abilities may be activated as though they had haste. {T}: two
/// mana of any one color, spent only on abilities of creature sources.
pub fn shang_chi_master_of_kung_fu() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    use crate::effect::ManaPayload;
    use crate::mana::SpendRestriction;
    CardDefinition {
        name: "Shang-Chi, Master of Kung Fu",
        cost: cost(&[generic(1), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Warrior, CreatureType::Hero]),
        power: 2,
        toughness: 2,
        static_abilities: vec![StaticAbility {
            description: "You may activate abilities of creatures you control as though those creatures had haste.",
            effect: StaticEffect::ControllerCreatureAbilitiesAsThoughHaste,
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::AnyOneColor(Value::Const(2))),
                    SpendRestriction::CreatureAbilitiesOnly,
                ),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// White Plume Adventurer — {2}{W} 3/3 Orc Cleric. ETB: you take the
/// initiative. At the beginning of each opponent's upkeep, untap a creature
/// you control — all of them if you've completed a dungeon.
pub fn white_plume_adventurer() -> CardDefinition {
    let yours = || Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::Tapped));
    CardDefinition {
        name: "White Plume Adventurer",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Orc, CreatureType::Cleric]),
        power: 3,
        toughness: 3,
        triggered_abilities: vec![
            etb(Effect::TakeInitiative { who: PlayerRef::You }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::OpponentControl),
                effect: Effect::If {
                    cond: Predicate::ValueAtLeast(Value::DungeonsCompleted, Value::ONE),
                    then: Box::new(Effect::Untap { what: yours(), up_to: None }),
                    else_: Box::new(Effect::Untap { what: yours(), up_to: Some(Value::ONE) }),
                },
            },
        ],
        ..Default::default()
    }
}

/// Nature's Chosen — {G} Aura (creature you control). {0}: untap enchanted
/// creature, on your turn, once a turn. Tap enchanted creature: untap target
/// artifact, creature, or land — only while it's white and untapped, once a
/// turn.
pub fn natures_chosen() -> CardDefinition {
    let host = || Selector::AttachedTo(std::sync::Arc::new(Selector::This));
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                once_per_turn: true,
                condition: Some(Predicate::IsTurnOf(PlayerRef::You)),
                effect: Effect::Untap { what: host(), up_to: None },
                ..Default::default()
            },
            ActivatedAbility {
                once_per_turn: true,
                tap_others_cost: Some((R::IsHostOfSource, 1)),
                condition: Some(Predicate::EntityMatches {
                    what: host(),
                    filter: R::HasColor(Color::White).and(R::Untapped),
                }),
                effect: Effect::Untap {
                    what: target_filtered(R::Artifact.or(R::Creature).or(R::Land)),
                    up_to: None,
                },
                ..Default::default()
            },
        ],
        ..aura_card("Nature's Chosen", cost(&[g()]), R::Creature.and(R::ControlledByYou), false)
    }
}

/// Ich-Tekik, Salvage Splicer — {4}{G} 1/1 Phyrexian Human Artificer, partner.
/// ETB: a 3/3 Phyrexian Golem artifact creature. Whenever an artifact goes to
/// a graveyard from the battlefield, a +1/+1 counter on it and on each Golem
/// you control.
pub fn ich_tekik_salvage_splicer() -> CardDefinition {
    use crate::card::CounterType;
    let golem = TokenDefinition {
        name: "Phyrexian Golem".into(),
        power: 3,
        toughness: 3,
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Golem]),
        ..Default::default()
    };
    CardDefinition {
        name: "Ich-Tekik, Salvage Splicer",
        cost: cost(&[generic(4), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Human, CreatureType::Artificer]),
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Partner],
        triggered_abilities: vec![
            etb(mint(golem, Value::ONE)),
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentDied, EventScope::AnyPlayer)
                    .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact }),
                effect: Effect::Seq(vec![
                    Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
                    Effect::AddCounter {
                        what: Selector::EachPermanent(R::HasCreatureType(CreatureType::Golem).and(R::ControlledByYou)),
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::ONE,
                    },
                ]),
            },
        ],
        ..Default::default()
    }
}

/// Oltec Matterweaver — {2}{W} 2/4 Human Artificer. Whenever you cast a
/// creature spell, choose one — a 1/1 Gnome artifact creature; or a token
/// copy of target artifact token you control.
pub fn oltec_matterweaver() -> CardDefinition {
    let gnome = TokenDefinition {
        name: "Gnome".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Gnome]),
        ..Default::default()
    };
    CardDefinition {
        name: "Oltec Matterweaver",
        cost: cost(&[generic(2), w()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Artificer]),
        power: 2,
        toughness: 4,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::CastSpellMatches(R::Creature)),
            effect: Effect::ChooseMode(vec![
                mint(gnome, Value::ONE),
                Effect::CreateTokenCopyOf {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    source: target_filtered(R::Artifact.and(R::IsToken).and(R::ControlledByYou)),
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
                },
            ]),
        }],
        ..Default::default()
    }
}

/// Urza, Prince of Kroog — {2}{W}{U} 2/3 Human Artificer. Artifact creatures
/// you control get +2/+2. {6}: a token copy of target artifact you control,
/// except it's a 1/1 Soldier creature in addition to its other types.
pub fn urza_prince_of_kroog() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Urza, Prince of Kroog",
        cost: cost(&[generic(2), w(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Artificer]),
        power: 2,
        toughness: 3,
        static_abilities: vec![StaticAbility {
            description: "Artifact creatures you control get +2/+2.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(R::Artifact.and(R::Creature).and(R::ControlledByYou)),
                power: 2,
                toughness: 2,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(6)]),
            effect: Effect::CreateTokenCopyOf {
                who: PlayerRef::You,
                count: Value::ONE,
                source: target_filtered(R::Artifact.and(R::ControlledByYou)),
                extra_creature_types: vec![CreatureType::Soldier],
                extra_card_types: vec![CardType::Creature],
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
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Night of the Sweets' Revenge — {3}{G} Enchantment. ETB: a Food. Foods you
/// control have "{T}: Add {G}." {5}{G}{G}, sacrifice it: creatures you control
/// get +X/+X until end of turn, X your Foods (sorcery speed).
pub fn night_of_the_sweets_revenge() -> CardDefinition {
    use crate::card::{ArtifactSubtype, StaticAbility, StaticEffect};
    use crate::effect::{Duration, ManaPayload};
    let foods = || Selector::EachPermanent(R::HasArtifactSubtype(ArtifactSubtype::Food).and(R::ControlledByYou));
    CardDefinition {
        name: "Night of the Sweets' Revenge",
        cost: cost(&[generic(3), g()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![etb(mint(crabomination_base::tokens::food_token(), Value::ONE))],
        static_abilities: vec![StaticAbility {
            description: "Foods you control have \"{T}: Add {G}.\"",
            effect: StaticEffect::GrantActivatedAbility {
                applies_to: foods(),
                ability: ActivatedAbility {
                    tap_cost: true,
                    effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Green]) },
                    ..Default::default()
                },
                condition: None,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(5), g(), g()]),
            sac_cost: true,
            sorcery_speed: true,
            effect: Effect::PumpPT {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                power: Value::count(foods()),
                toughness: Value::count(foods()),
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn desert(name: &'static str, extra: ActivatedAbility) -> CardDefinition {
    use crate::card::LandType;
    use crate::effect::ManaPayload;
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        subtypes: Subtypes { land_types: vec![LandType::Desert], ..Default::default() },
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colorless(Value::ONE) },
                ..Default::default()
            },
            extra,
        ],
        ..Default::default()
    }
}

/// Grasping Dunes — Land — Desert. {T}: {C}. {1}, {T}, sacrifice it: a -1/-1
/// counter on target creature (sorcery speed).
pub fn grasping_dunes() -> CardDefinition {
    use crate::card::CounterType;
    desert(
        "Grasping Dunes",
        ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            sac_cost: true,
            sorcery_speed: true,
            effect: Effect::AddCounter { what: target_filtered(R::Creature), kind: CounterType::MinusOneMinusOne, amount: Value::ONE },
            ..Default::default()
        },
    )
}

/// Survivors' Encampment — Land — Desert. {T}: {C}. {T}, tap an untapped
/// creature you control: one mana of any color.
pub fn survivors_encampment() -> CardDefinition {
    use crate::effect::ManaPayload;
    desert(
        "Survivors' Encampment",
        ActivatedAbility {
            tap_cost: true,
            tap_others_cost: Some((R::Creature.and(R::ControlledByYou), 1)),
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::ONE) },
            ..Default::default()
        },
    )
}

/// Realms Uncharted — {2}{G} Instant. Search for up to four land cards with
/// different names and reveal them; an opponent chooses two for your
/// graveyard, the rest go to your hand; shuffle.
pub fn realms_uncharted() -> CardDefinition {
    CardDefinition {
        name: "Realms Uncharted",
        cost: cost(&[generic(2), g()]),
        card_types: vec![CardType::Instant],
        effect: Effect::SearchSplitOpponentChooses {
            opponent: Selector::None,
            count: 4,
            opponent_picks: 2,
            chosen_to: ZoneDest::Graveyard,
            rest_to: ZoneDest::Hand(PlayerRef::You),
            filter: Some(R::Land),
            exact: false,
            any_names: false,
            unlike: false,
        },
        ..Default::default()
    }
}

/// Nahiri's Lithoforming — {X}{R}{R} Sorcery. Sacrifice X lands, drawing a
/// card for each; you may play X additional lands this turn; lands you control
/// enter tapped this turn.
pub fn nahiris_lithoforming() -> CardDefinition {
    use crate::mana::x;
    CardDefinition {
        name: "Nahiri's Lithoforming",
        cost: cost(&[x(), r(), r()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::Sacrifice { who: Selector::You, count: Value::XFromCost, filter: R::Land },
            Effect::Draw { who: Selector::You, amount: Value::SacrificedCount },
            Effect::GrantExtraLandPlay { who: PlayerRef::You, count: Value::XFromCost },
            Effect::YourLandsEnterTappedThisTurn,
        ]),
        ..Default::default()
    }
}

/// Ojer Pakpatiq, Deepest Epoch // Temple of Cyclical Time — {2}{U}{U} 4/3
/// flying God. An instant you cast from your hand gains rebound. Dying, it
/// returns tapped and transformed with three time counters. The Temple taps
/// for {U} and sheds a time counter; {2}{U}, {T}: transform it back once it has
/// none (sorcery speed).
pub fn ojer_pakpatiq_deepest_epoch() -> CardDefinition {
    use crate::card::CounterType;
    let temple = CardDefinition {
        name: "Temple of Cyclical Time",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Seq(vec![
                    Effect::AddMana { who: PlayerRef::You, pool: crate::effect::ManaPayload::Colors(vec![Color::Blue]) },
                    Effect::RemoveCounter { what: Selector::This, kind: CounterType::Time, amount: Value::ONE },
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(2), u()]),
                sorcery_speed: true,
                condition: Some(Predicate::Not(Box::new(Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::WithCounter(CounterType::Time),
                }))),
                effect: Effect::Transform { what: Selector::This },
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    CardDefinition {
        name: "Ojer Pakpatiq, Deepest Epoch",
        cost: cost(&[generic(2), u(), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::God]),
        power: 4,
        toughness: 3,
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCardType(CardType::Instant).and(R::WasCastFromHand),
                }),
                effect: Effect::GrantReboundToSpell { what: Selector::TriggerSource },
            },
            crate::effect::shortcut::on_dies(Effect::Seq(vec![
                Effect::ReturnSelfTransformedTappedToOwner,
                Effect::AddCounter { what: Selector::This, kind: CounterType::Time, amount: Value::Const(3) },
            ])),
        ],
        back_face: Some(Box::new(temple)),
        ..Default::default()
    }
}

/// Blur — {2}{U} Instant. Exile target creature you control, then return it
/// to the battlefield under its owner's control. Draw a card.
pub fn blur() -> CardDefinition {
    CardDefinition {
        name: "Blur",
        cost: cost(&[generic(2), u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::ExileAndReturnToOwner { what: target_filtered(R::Creature.and(R::ControlledByYou)) },
            Effect::Draw { who: Selector::You, amount: Value::ONE },
        ]),
        ..Default::default()
    }
}

/// Flow of Knowledge — {4}{U} Instant. Draw a card for each Island you
/// control, then discard two cards.
pub fn flow_of_knowledge() -> CardDefinition {
    use crate::card::LandType;
    CardDefinition {
        name: "Flow of Knowledge",
        cost: cost(&[generic(4), u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::Draw {
                who: Selector::You,
                amount: Value::count(Selector::EachPermanent(R::HasLandType(LandType::Island).and(R::ControlledByYou))),
            },
            Effect::Discard { who: Selector::You, amount: Value::Const(2), random: false },
        ]),
        ..Default::default()
    }
}

/// Aquitect's Will — {U} Kindred Sorcery — Merfolk. A flood counter on target
/// land, an Island too while it has one; with a Merfolk, draw a card.
pub fn aquitects_will() -> CardDefinition {
    use crate::card::{CounterType, LandType};
    CardDefinition {
        name: "Aquitect's Will",
        cost: cost(&[u()]),
        card_types: vec![CardType::Kindred, CardType::Sorcery],
        subtypes: creature_types(vec![CreatureType::Merfolk]),
        effect: Effect::Seq(vec![
            Effect::AddCounter { what: target_filtered(R::Land), kind: CounterType::Flood, amount: Value::ONE },
            Effect::GainLandType {
                what: Selector::Target(0),
                land_type: LandType::Island,
                duration: crate::effect::Duration::WhileHasCounter(CounterType::Flood),
            },
            Effect::If {
                cond: Predicate::SelectorExists(Selector::EachPermanent(R::HasCreatureType(CreatureType::Merfolk).and(R::ControlledByYou))),
                then: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                else_: Box::new(Effect::Noop),
            },
        ]),
        ..Default::default()
    }
}

fn heartwood() -> TokenDefinition {
    use crate::effect::ManaPayload;
    TokenDefinition {
        name: "Heartwood".into(),
        card_types: vec![CardType::Artifact],
        colors: vec![Color::Red, Color::Green],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::OfColors(vec![Color::Red, Color::Green], Value::ONE) },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Aerid Konstrari — {1}{R}{G}{G} 5/4 flying Elder Sphinx. Entering or dying,
/// a Heartwood token ({T}: {R} or {G}). {6}: a Heartwood, then +X/+0 until end
/// of turn, X your artifacts.
pub fn aerid_konstrari() -> CardDefinition {
    use crate::effect::Duration;
    CardDefinition {
        name: "Aerid Konstrari",
        cost: cost(&[generic(1), r(), g(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elder, CreatureType::Sphinx]),
        power: 5,
        toughness: 4,
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(mint(heartwood(), Value::ONE)),
            crate::effect::shortcut::on_dies(mint(heartwood(), Value::ONE)),
        ],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(6)]),
            effect: Effect::Seq(vec![
                mint(heartwood(), Value::ONE),
                Effect::PumpPT {
                    what: Selector::This,
                    power: Value::count(Selector::EachPermanent(R::Artifact.and(R::ControlledByYou))),
                    toughness: Value::Const(0),
                    duration: Duration::EndOfTurn,
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Ingenious Artillerist — {2}{R} 3/1 Human Artificer. Whenever one or more
/// artifacts you control enter, it deals that much damage to each opponent.
pub fn ingenious_artillerist() -> CardDefinition {
    CardDefinition {
        name: "Ingenious Artillerist",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Artificer]),
        power: 3,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact })
                .once_per_batch(),
            effect: Effect::WithTriggerBatch {
                body: Box::new(Effect::DealDamage {
                    to: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::count(Selector::BoundTriggerBatch),
                }),
                ids: vec![],
            },
        }],
        ..Default::default()
    }
}

/// Sarinth Steelseeker — {1}{G} 1/2 Human Artificer Scout. Whenever an
/// artifact you control enters, look at the top card: a land goes to your
/// hand, anything else may go to your graveyard.
pub fn sarinth_steelseeker() -> CardDefinition {
    CardDefinition {
        name: "Sarinth Steelseeker",
        cost: cost(&[generic(1), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Artificer, CreatureType::Scout]),
        power: 1,
        toughness: 2,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact }),
            effect: Effect::LookTopLandToHandElseBin { who: PlayerRef::You },
        }],
        ..Default::default()
    }
}

/// Svella, Ice Shaper — {1}{R}{G} 2/4 legendary snow Troll Warrior. {3}, {T}:
/// an Icy Manalith (snow artifact, {T}: one mana of any color). {6}{R}{G},
/// {T}: look at the top four; you may cast a spell from among them free; the
/// rest go to the bottom.
pub fn svella_ice_shaper() -> CardDefinition {
    let manalith = TokenDefinition {
        name: "Icy Manalith".into(),
        card_types: vec![CardType::Artifact],
        supertypes: vec![Supertype::Snow],
        activated_abilities: vec![crate::sets::tap_add_any_color()],
        ..Default::default()
    };
    CardDefinition {
        name: "Svella, Ice Shaper",
        cost: cost(&[generic(1), r(), g()]),
        supertypes: vec![Supertype::Legendary, Supertype::Snow],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Troll, CreatureType::Warrior]),
        power: 2,
        toughness: 4,
        activated_abilities: vec![
            ActivatedAbility { mana_cost: cost(&[generic(3)]), tap_cost: true, effect: mint(manalith, Value::ONE), ..Default::default() },
            ActivatedAbility {
                mana_cost: cost(&[generic(6), r(), g()]),
                tap_cost: true,
                effect: Effect::RevealTopMayCastOneFree { count: Value::Const(4), max_mv: Value::Const(99), filter: None },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Karlach, Fury of Avernus — {4}{R} 5/4 Tiefling Barbarian; choose a
/// Background. Whenever you attack in the turn's first combat, untap the
/// attackers; they gain first strike, and another combat phase follows.
pub fn karlach_fury_of_avernus() -> CardDefinition {
    use crate::effect::Duration;
    let attackers = || Selector::EachPermanent(R::Creature.and(R::IsAttacking).and(R::ControlledByYou));
    CardDefinition {
        name: "Karlach, Fury of Avernus",
        cost: cost(&[generic(4), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Tiefling, CreatureType::Barbarian]),
        power: 5,
        toughness: 4,
        keywords: vec![Keyword::ChooseABackground],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::YouAttack, EventScope::YourControl).with_filter(Predicate::IsFirstCombatPhaseThisTurn),
            effect: Effect::Seq(vec![
                Effect::Untap { what: attackers(), up_to: None },
                Effect::GrantKeywords { what: attackers(), keywords: vec![Keyword::FirstStrike], duration: Duration::EndOfTurn },
                Effect::AdditionalCombatPhase { count: Value::ONE },
            ]),
        }],
        ..Default::default()
    }
}

/// Audacious Thief — {2}{B} 2/2 Human Rogue. Attacking, you draw a card and
/// lose 1 life.
pub fn audacious_thief() -> CardDefinition {
    CardDefinition {
        name: "Audacious Thief",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Rogue]),
        power: 2,
        toughness: 2,
        triggered_abilities: vec![on_attack(Effect::Seq(vec![
            Effect::Draw { who: Selector::You, amount: Value::ONE },
            Effect::LoseLife { who: Selector::You, amount: Value::ONE },
        ]))],
        ..Default::default()
    }
}

/// Mardu Ascendancy — {R}{W}{B} Enchantment. Whenever a nontoken creature you
/// control attacks, a 1/1 red Goblin enters tapped and attacking. Sacrifice
/// it: creatures you control get +0/+3 until end of turn.
pub fn mardu_ascendancy() -> CardDefinition {
    use crate::effect::Duration;
    CardDefinition {
        name: "Mardu Ascendancy",
        cost: cost(&[r(), w(), b()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::NotToken }),
            effect: Effect::CreateTokenAttacking {
                who: PlayerRef::You,
                count: Value::ONE,
                definition: Arc::new(token_1_1("Goblin", Color::Red, CreatureType::Goblin)),
                cleanup: Default::default(),
                defender: None,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::PumpPT {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                power: Value::Const(0),
                toughness: Value::Const(3),
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The Spear of Leonidas — {2}{R} legendary Equipment. Whenever equipped
/// creature attacks, choose one — double strike until end of turn; Phobos, a
/// legendary 3/2 red Horse; or discard two, then draw two. Equip {2}.
pub fn the_spear_of_leonidas() -> CardDefinition {
    use crate::card::{ArtifactSubtype, EquipBonus};
    use crate::effect::Duration;
    let phobos = TokenDefinition {
        name: "Phobos".into(),
        power: 3,
        toughness: 2,
        card_types: vec![CardType::Creature],
        supertypes: vec![Supertype::Legendary],
        colors: vec![Color::Red],
        subtypes: creature_types(vec![CreatureType::Horse]),
        ..Default::default()
    };
    CardDefinition {
        name: "The Spear of Leonidas",
        cost: cost(&[generic(2), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus {
            // The Equipment's own trigger (CR 603.3a): "you" is its controller.
            triggers_on_equipment: true,
            triggered_abilities: vec![on_attack(Effect::ChooseMode(vec![
                Effect::GrantKeywords {
                    what: Selector::AttachedTo(std::sync::Arc::new(Selector::This)),
                    keywords: vec![Keyword::DoubleStrike],
                    duration: Duration::EndOfTurn,
                },
                mint(phobos, Value::ONE),
                Effect::Seq(vec![
                    Effect::Discard { who: Selector::You, amount: Value::Const(2), random: false },
                    Effect::Draw { who: Selector::You, amount: Value::Const(2) },
                ]),
            ]))],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Akiri, Fearless Voyager — {1}{R}{W} 3/3 Kor Warrior. Whenever you attack
/// with one or more equipped creatures, draw a card. {W}: you may unattach an
/// Equipment from a creature you control; if you do, tap that creature and it
/// gains indestructible until end of turn.
pub fn akiri_fearless_voyager() -> CardDefinition {
    use crate::card::ArtifactSubtype;
    use crate::effect::Duration;
    let host = || Selector::AttachedTo(std::sync::Arc::new(Selector::SeparatedPile { chosen: true }));
    CardDefinition {
        name: "Akiri, Fearless Voyager",
        cost: cost(&[generic(1), r(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Kor, CreatureType::Warrior]),
        power: 3,
        toughness: 3,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::YouAttackedPlayer)
                // Once per player attacked (CR 506.2), by an equipped creature.
                .with_filter(Predicate::PlayerAttackedByMatching {
                    player: PlayerRef::Triggerer,
                    filter: R::IsEquipped,
                }),
            effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w()]),
            effect: Effect::MayDo {
                description: "Unattach an Equipment to tap its creature and make it indestructible?".into(),
                body: Box::new(Effect::ChooseOneAmong {
                    what: Selector::EachPermanent(
                        R::HasArtifactSubtype(ArtifactSubtype::Equipment).and(R::AttachedToCreatureYouControl),
                    ),
                    chooser: PlayerRef::You,
                    chosen: Box::new(Effect::Seq(vec![
                        Effect::Tap { what: host() },
                        Effect::GrantKeywords { what: host(), keywords: vec![Keyword::Indestructible], duration: Duration::EndOfTurn },
                        Effect::Unattach { what: Selector::SeparatedPile { chosen: true } },
                    ])),
                    other: Box::new(Effect::Noop),
                }),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Fighter Class — {R}{W} Class. ETB: tutor an Equipment to hand. Level 2
/// ({1}{R}{W}): your equip abilities cost {2} less. Level 3 ({3}{R}{W}):
/// whenever a creature you control attacks, up to one target creature blocks
/// it this combat if able.
pub fn fighter_class() -> CardDefinition {
    use crate::card::{ArtifactSubtype, StaticAbility, StaticEffect};
    let level_up = |mana, from| ActivatedAbility {
        mana_cost: mana,
        sorcery_speed: true,
        condition: Some(Predicate::SourceClassLevelIs(from)),
        effect: Effect::AdvanceClassLevel,
        ..Default::default()
    };
    CardDefinition {
        name: "Fighter Class",
        cost: cost(&[r(), w()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![crate::card::EnchantmentSubtype::Class], ..Default::default() },
        triggered_abilities: vec![
            etb(Effect::Search {
                who: PlayerRef::You,
                filter: R::HasArtifactSubtype(ArtifactSubtype::Equipment),
                to: ZoneDest::Hand(PlayerRef::You),
            }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::YourControl).with_filter(Predicate::SourceClassLevelAtLeast(3)),
                effect: Effect::OptionalTargets {
                    min: 0,
                    body: Box::new(Effect::MustBlockTarget { blocker: target_filtered(R::Creature), attacker: Selector::TriggerSource }),
                },
            },
        ],
        static_abilities: vec![StaticAbility {
            description: "Equip abilities you activate cost {2} less to activate.",
            effect: StaticEffect::WhileClassLevelAtLeast { n: 2, inner: Box::new(StaticEffect::EquipCostReduction { amount: 2 }) },
        }],
        activated_abilities: vec![level_up(cost(&[generic(1), r(), w()]), 1), level_up(cost(&[generic(3), r(), w()]), 2)],
        ..Default::default()
    }
}

/// Mishra, Claimed by Gix — {2}{B}{R} 3/5 Phyrexian Human Artificer. Whenever
/// you attack, each opponent loses X life and you gain X, X the attacking
/// creatures; if Mishra and a Phyrexian Dragon Engine you own and control are
/// attacking, they meld into Mishra, Lost to Phyrexia, tapped and attacking.
pub fn mishra_claimed_by_gix() -> CardDefinition {
    let attackers = || Value::count(Selector::EachPermanent(R::Creature.and(R::IsAttacking).and(R::ControlledByYou)));
    CardDefinition {
        name: "Mishra, Claimed by Gix",
        cost: cost(&[generic(2), b(), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Human, CreatureType::Artificer]),
        power: 3,
        toughness: 5,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::YouAttack, EventScope::YourControl),
            effect: Effect::Seq(vec![
                Effect::LoseLife { who: Selector::Player(PlayerRef::EachOpponent), amount: attackers() },
                Effect::GainLife { who: Selector::You, amount: attackers() },
                Effect::Meld {
                    partner: "Phyrexian Dragon Engine".into(),
                    into: "Mishra, Lost to Phyrexia".into(),
                    attacking: true,
                },
            ]),
        }],
        ..Default::default()
    }
}

/// Phyrexian Dragon Engine — {3} 2/2 double strike Phyrexian Dragon artifact
/// creature. When it enters from your graveyard, you may discard your hand and
/// draw three. Unearth {3}{R}{R}. Melds with Mishra, Claimed by Gix.
pub fn phyrexian_dragon_engine() -> CardDefinition {
    CardDefinition {
        name: "Phyrexian Dragon Engine",
        cost: cost(&[generic(3)]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Dragon]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::DoubleStrike],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource)
                .with_filter(Predicate::TriggerSourceEnteredStraightFromGraveyard),
            effect: Effect::MayDo {
                description: "Discard your hand and draw three?".into(),
                body: Box::new(Effect::Seq(vec![
                    Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false },
                    Effect::Draw { who: Selector::You, amount: Value::Const(3) },
                ])),
            },
        }],
        activated_abilities: vec![crate::effect::shortcut::unearth(cost(&[generic(3), r(), r()]))],
        ..Default::default()
    }
}

/// Mishra, Lost to Phyrexia — melded 9/9 legendary Phyrexian Artificer
/// artifact creature. Entering or attacking, choose three — target opponent
/// discards two; 3 damage to any target; destroy target artifact or
/// planeswalker; your creatures gain menace and trample; theirs get -1/-1;
/// two tapped Powerstones. (Default picks: damage, evasion, Powerstones.)
pub fn mishra_lost_to_phyrexia() -> CardDefinition {
    use crate::effect::Duration;
    let modes = || {
        Effect::ChooseN { up_to: None,
            picks: vec![1, 3, 5],
            modes: vec![
                Effect::Discard { who: target_filtered(R::OpponentPlayer), amount: Value::Const(2), random: false },
                Effect::DealDamage { to: crate::effect::shortcut::target_any(), amount: Value::Const(3) },
                Effect::Destroy {
                    what: target_filtered(R::Artifact.or(R::Planeswalker)),
                },
                Effect::GrantKeywords {
                    what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    keywords: vec![Keyword::Menace, Keyword::Trample],
                    duration: Duration::EndOfTurn,
                },
                Effect::PumpPT {
                    what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou.negate())),
                    power: Value::Const(-1),
                    toughness: Value::Const(-1),
                    duration: Duration::EndOfTurn,
                },
                mint(TokenDefinition { tapped: true, ..crabomination_base::tokens::powerstone_token() }, Value::Const(2)),
            ],
        }
    };
    CardDefinition {
        name: "Mishra, Lost to Phyrexia",
        no_mana_cost: true,
        color_indicator: vec![Color::Black, Color::Red],
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Artificer]),
        power: 9,
        toughness: 9,
        triggered_abilities: vec![etb(modes()), on_attack(modes())],
        ..Default::default()
    }
}

/// Great Hall of the Citadel — Land. {T}: Add {C}. {1}, {T}: Add two mana in
/// any combination of colors; spend this mana only to cast legendary spells.
pub fn great_hall_of_the_citadel() -> CardDefinition {
    use crate::effect::ManaPayload;
    use crate::mana::SpendRestriction;
    CardDefinition {
        name: "Great Hall of the Citadel",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            crate::sets::tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(1)]),
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Restricted(
                        Box::new(ManaPayload::AnyColors(Value::Const(2))),
                        SpendRestriction::LegendarySpell,
                    ),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Hajar, Loyal Bodyguard — {R}{G} Legendary 3/3 Human Soldier. Sacrifice
/// Hajar: legendary creatures you control get +1/+0 and gain indestructible
/// until end of turn.
pub fn hajar_loyal_bodyguard() -> CardDefinition {
    // CR 611.2c — the set is locked in as the ability resolves; Hajar is
    // already gone (sacrificed as a cost), so it never pumps itself.
    let legends = || Selector::EachPermanent(R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::ControlledByYou));
    CardDefinition {
        name: "Hajar, Loyal Bodyguard",
        cost: cost(&[r(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Soldier]),
        power: 3,
        toughness: 3,
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::Seq(vec![
                Effect::PumpPT { what: legends(), power: Value::ONE, toughness: Value::Const(0), duration: Duration::EndOfTurn },
                Effect::GrantKeyword { what: legends(), keyword: Keyword::Indestructible, duration: Duration::EndOfTurn },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Kethis, the Hidden Hand — {W}{B}{G} Legendary 3/4 Elf Advisor. Legendary
/// spells you cast cost {1} less. Exile two legendary cards from your
/// graveyard: until end of turn, each legendary card in your graveyard gains
/// "You may play this card from your graveyard."
pub fn kethis_the_hidden_hand() -> CardDefinition {
    use crate::card::{MayPlayDuration, StaticAbility};
    use crate::effect::{StaticEffect, ZoneRef};
    let legendary = || R::HasSupertype(Supertype::Legendary);
    CardDefinition {
        name: "Kethis, the Hidden Hand",
        cost: cost(&[w(), b(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Advisor]),
        power: 3,
        toughness: 4,
        static_abilities: vec![StaticAbility {
            description: "Legendary spells you cast cost {1} less to cast.",
            effect: StaticEffect::CostReduction { filter: legendary(), amount: 1 },
        }],
        activated_abilities: vec![ActivatedAbility {
            exile_other_filter: Some((legendary(), 2)),
            // CR 611.2c — "each legendary card in your graveyard" is the set
            // there as it resolves; a card put there later gains nothing. A
            // stamped permission per card is exactly that, paid at its own
            // cost; a land rides the graveyard land-play gate.
            effect: Effect::GrantMayPlay {
                what: Selector::EachMatching { zone: ZoneRef::Graveyard(PlayerRef::You), filter: legendary() },
                duration: MayPlayDuration::EndOfThisTurn,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Yoshimaru, Ever Faithful — {W} Legendary 1/1 Dog with partner. Whenever
/// another legendary permanent you control enters, put a +1/+1 counter on it.
pub fn yoshimaru_ever_faithful() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Yoshimaru, Ever Faithful",
        cost: cost(&[w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Dog]),
        power: 1,
        toughness: 1,
        keywords: vec![Keyword::Partner],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnotherOfYours).with_filter(
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::HasSupertype(Supertype::Legendary) },
            ),
            effect: Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
        }],
        ..Default::default()
    }
}

/// The Shire — Legendary Land. Enters tapped unless you control a legendary
/// creature. {T}: Add {G}. {1}{G}, {T}, Tap an untapped creature you control:
/// Create a Food token.
pub fn the_shire() -> CardDefinition {
    use crate::card::StaticAbility;
    use crate::effect::StaticEffect;
    CardDefinition {
        name: "The Shire",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Land],
        static_abilities: vec![StaticAbility {
            description: "The Shire enters tapped unless you control a legendary creature.",
            effect: StaticEffect::EntersTappedUnless {
                applies_to: Selector::This,
                condition: Predicate::SelectorExists(Selector::EachPermanent(
                    R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::ControlledByYou),
                )),
            },
        }],
        activated_abilities: vec![
            crate::sets::tap_add(Color::Green),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(1), g()]),
                tap_others_cost: Some((R::Creature.and(R::ControlledByYou), 1)),
                effect: mint(crabomination_base::tokens::food_token(), Value::ONE),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Elanor Gardner — {3}{G} Legendary 2/4 Halfling Scout. When she enters,
/// create a Food. At the beginning of your end step, if you sacrificed a Food
/// this turn, you may search for a basic land card and put it onto the
/// battlefield tapped.
pub fn elanor_gardner() -> CardDefinition {
    let sacrificed_food = || Predicate::SacrificedFoodThisTurn { who: PlayerRef::You };
    CardDefinition {
        name: "Elanor Gardner",
        cost: cost(&[generic(3), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Halfling, CreatureType::Scout]),
        power: 2,
        toughness: 4,
        triggered_abilities: vec![
            etb(mint(crabomination_base::tokens::food_token(), Value::ONE)),
            crate::effect::shortcut::intervening_if(TriggeredAbility {
                // CR 603.4 — checked as it triggers and again as it resolves.
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                    .with_filter(sacrificed_food()),
                effect: Effect::If {
                    cond: sacrificed_food(),
                    then: Box::new(Effect::MayDo {
                        description: "Search for a basic land and put it onto the battlefield tapped?".into(),
                        body: Box::new(Effect::Search {
                            who: PlayerRef::You,
                            filter: R::IsBasicLand,
                            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                        }),
                    }),
                    else_: Box::new(Effect::Noop),
                },
            }),
        ],
        ..Default::default()
    }
}

/// Viridian Revel — {1}{G}{G} Enchantment. Whenever an artifact is put into an
/// opponent's graveyard from the battlefield, you may draw a card.
pub fn viridian_revel() -> CardDefinition {
    CardDefinition {
        name: "Viridian Revel",
        cost: cost(&[generic(1), g(), g()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            // "An opponent's graveyard" is its owner's (CR 404.2), so the
            // filter reads ownership, not who controlled it.
            event: EventSpec::new(EventKind::PermanentDied, EventScope::AnyPlayer).with_filter(Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: R::Artifact.and(R::OwnedByYou.negate()),
            }),
            effect: Effect::MayDo {
                description: "Draw a card?".into(),
                body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
            },
        }],
        ..Default::default()
    }
}

/// Fade from History — {2}{G}{G} Sorcery. Each player who controls an artifact
/// or enchantment creates a 2/2 green Bear. Then destroy all artifacts and
/// enchantments.
pub fn fade_from_history() -> CardDefinition {
    let bear = TokenDefinition {
        name: "Bear".into(),
        power: 2,
        toughness: 2,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Green],
        subtypes: creature_types(vec![CreatureType::Bear]),
        ..Default::default()
    };
    CardDefinition {
        name: "Fade from History",
        cost: cost(&[generic(2), g(), g()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::EachPlayerDoes {
                who: PlayerRef::EachPlayer,
                body: Box::new(Effect::If {
                    cond: Predicate::SelectorExists(Selector::EachPermanent(
                        R::Artifact.or(R::Enchantment).and(R::ControlledByYou),
                    )),
                    then: Box::new(mint(bear, Value::ONE)),
                    else_: Box::new(Effect::Noop),
                }),
            },
            Effect::Destroy { what: Selector::EachPermanent(R::Artifact.or(R::Enchantment)) },
        ]),
        ..Default::default()
    }
}

/// "Draw a card at the beginning of the next turn's upkeep" — whoever's turn
/// that is (CR 603.7a).
fn draw_next_upkeep() -> Effect {
    Effect::AtNextTurnsUpkeep { body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }) }
}

/// Enervate — {1}{U} Instant. Tap target artifact, creature, or land. Draw a
/// card at the beginning of the next turn's upkeep.
pub fn enervate() -> CardDefinition {
    CardDefinition {
        name: "Enervate",
        cost: cost(&[generic(1), u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::Tap { what: target_filtered(R::Artifact.or(R::Creature).or(R::Land)) },
            draw_next_upkeep(),
        ]),
        ..Default::default()
    }
}

/// Thermal Flux — {U} Instant. Choose one — target nonsnow permanent becomes
/// snow until end of turn; or target snow permanent isn't snow until end of
/// turn. Draw a card at the beginning of the next turn's upkeep.
pub fn thermal_flux() -> CardDefinition {
    let mode = |filter: R, gain: bool| {
        Effect::Seq(vec![
            Effect::ChangeSupertype {
                what: target_filtered(R::Permanent.and(filter)),
                supertype: Supertype::Snow,
                gain,
                duration: Duration::EndOfTurn,
            },
            draw_next_upkeep(),
        ])
    };
    CardDefinition {
        name: "Thermal Flux",
        cost: cost(&[u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::ChooseMode(vec![mode(R::IsSnow.negate(), true), mode(R::IsSnow, false)]),
        ..Default::default()
    }
}

/// Twiddle — {U} Instant. You may tap or untap target artifact, creature, or
/// land.
pub fn twiddle() -> CardDefinition {
    CardDefinition {
        name: "Twiddle",
        cost: cost(&[u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::TapOrUntap { what: target_filtered(R::Artifact.or(R::Creature).or(R::Land)) },
        ..Default::default()
    }
}

/// Vesuvan Duplimancy — {3}{U} Enchantment. Whenever you cast a spell that
/// targets only a single artifact or creature you control, create a token
/// that's a copy of that artifact or creature, except it's not legendary.
pub fn vesuvan_duplimancy() -> CardDefinition {
    CardDefinition {
        name: "Vesuvan Duplimancy",
        cost: cost(&[generic(3), u()]),
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(
                Predicate::CastSpellTargetsOnlyOneMatching(R::Artifact.or(R::Creature).and(R::ControlledByYou)),
            ),
            effect: Effect::CreateTokenCopyOf {
                who: PlayerRef::You,
                count: Value::ONE,
                source: Selector::CastSpellTarget(0),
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
            },
        }],
        ..Default::default()
    }
}

/// Ertai Resurrected — {2}{U}{B} Legendary 3/2 Phyrexian Human Wizard, flash.
/// When it enters, choose up to one — counter target spell, activated ability,
/// or triggered ability, and its controller draws a card; or destroy another
/// target creature or planeswalker, and its controller draws a card.
pub fn ertai_resurrected() -> CardDefinition {
    // A declined target is the "none" mode.
    let then_its_controller_draws = |body: Effect| Effect::OptionalTargets {
        min: 0,
        body: Box::new(Effect::Seq(vec![
            body,
            Effect::Draw {
                who: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0)))),
                amount: Value::ONE,
            },
        ])),
    };
    CardDefinition {
        name: "Ertai Resurrected",
        cost: cost(&[generic(2), u(), b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Human, CreatureType::Wizard]),
        power: 3,
        toughness: 2,
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            then_its_controller_draws(Effect::CounterSpellOrAbility {
                what: target_filtered(R::IsSpellOnStack.or(R::HasAbilityOnStack)),
            }),
            then_its_controller_draws(Effect::Destroy {
                what: target_filtered(R::Creature.or(R::Planeswalker).and(R::OtherThanSource)),
            }),
        ]))],
        ..Default::default()
    }
}

/// Ioreth of the Healing House — {2}{U} Legendary 1/4 Human Cleric. {T}: Untap
/// another target permanent. {T}: Untap two other target legendary creatures.
pub fn ioreth_of_the_healing_house() -> CardDefinition {
    CardDefinition {
        name: "Ioreth of the Healing House",
        cost: cost(&[generic(2), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Cleric]),
        power: 1,
        toughness: 4,
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Untap { what: target_filtered(R::Permanent.and(R::OtherThanSource)), up_to: None },
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::ApplyToTargets {
                    max_targets: 2,
                    min_targets: 2,
                    filter: R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::OtherThanSource),
                    effect: Box::new(Effect::Untap { what: Selector::Target(0), up_to: None }),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Samut, Hazoret's Champion — {1}{R} Legendary 2/2 Human Warrior Cleric.
/// Creatures you control have haste.
pub fn samut_hazorets_champion() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Samut, Hazoret's Champion",
        cost: cost(&[generic(1), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Warrior, CreatureType::Cleric]),
        power: 2,
        toughness: 2,
        static_abilities: vec![StaticAbility {
            description: "Creatures you control have haste.",
            effect: StaticEffect::GrantKeyword {
                applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                keyword: Keyword::Haste,
            },
        }],
        ..Default::default()
    }
}

/// Cultist of the Absolute — {B} Legendary Enchantment — Background.
/// Commander creatures you own get +3/+3 and have flying, deathtouch,
/// "Ward—Pay 3 life," and "At the beginning of your upkeep, sacrifice a
/// creature."
pub fn cultist_of_the_absolute() -> CardDefinition {
    use crate::card::{EnchantmentSubtype, StaticAbility, StaticEffect, WardCost};
    let yours = || R::Creature.and(R::IsCommander).and(R::OwnedByYou);
    let keyword = |keyword: Keyword| StaticAbility {
        description: "Commander creatures you own have flying, deathtouch, and \"Ward—Pay 3 life.\"",
        effect: StaticEffect::GrantKeyword { applies_to: Selector::EachPermanent(yours()), keyword },
    };
    CardDefinition {
        name: "Cultist of the Absolute",
        cost: cost(&[b()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Background], ..Default::default() },
        static_abilities: vec![
            StaticAbility {
                description: "Commander creatures you own get +3/+3.",
                effect: StaticEffect::PumpPT { applies_to: Selector::EachPermanent(yours()), power: 3, toughness: 3 },
            },
            keyword(Keyword::Flying),
            keyword(Keyword::Deathtouch),
            keyword(Keyword::Ward(WardCost::Life(3))),
            StaticAbility {
                description: "Commander creatures you own have \"At the beginning of your upkeep, sacrifice a creature.\"",
                effect: StaticEffect::GrantTriggeredAbility {
                    filter: yours(),
                    ability: Box::new(TriggeredAbility {
                        event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
                        effect: Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: R::Creature },
                    }),
                },
            },
        ],
        ..Default::default()
    }
}

/// Orvar, the All-Form — {3}{U} Legendary 3/3 Shapeshifter, changeling.
/// Whenever you cast an instant or sorcery spell, if it targets one or more
/// other permanents you control, create a token that's a copy of one of those
/// permanents. When a spell or ability an opponent controls causes you to
/// discard this card, create a token that's a copy of target permanent.
pub fn orvar_the_all_form() -> CardDefinition {
    let copy_of = |source: Selector| Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: Value::ONE,
        source,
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
    let yours = || Selector::MatchingAmong {
        inner: std::sync::Arc::new(Selector::AllCastSpellTargets),
        filter: R::Permanent.and(R::ControlledByYou).and(R::OtherThanSource),
    };
    CardDefinition {
        name: "Orvar, the All-Form",
        cost: cost(&[generic(3), u()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Shapeshifter]),
        power: 3,
        toughness: 3,
        keywords: vec![Keyword::Changeling],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(
                    Predicate::All(vec![
                        crate::effect::shortcut::cast_is_instant_or_sorcery(),
                        Predicate::SelectorExists(yours()),
                    ]),
                ),
                effect: crate::effect::shortcut::choose_one_then(
                    yours(),
                    PlayerRef::You,
                    copy_of(crate::effect::shortcut::chosen_one()),
                ),
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::OpponentCausedYouToDiscard, EventScope::SelfSource),
                effect: copy_of(target_filtered(R::Permanent)),
            },
        ],
        ..Default::default()
    }
}

/// "Whenever you cast a noncreature spell, …" — the cast trigger shared by
/// Gandalf and Vivi's Wizard token.
fn on_noncreature_cast(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
            .with_filter(Predicate::CastSpellMatches(R::Noncreature)),
        effect,
    }
}

/// Gandalf, Goblins' Bane — {2}{R} Legendary 2/3 Avatar Wizard. Whenever you
/// cast a noncreature spell, Gandalf gets +1/+1 until end of turn and deals 1
/// damage to each opponent. Adventure: Flameshape — {1}{R} Sorcery. Look at the
/// top two cards of your library and exile them face down; for as long as they
/// remain exiled, you may play them if you control a Wizard.
pub fn gandalf_goblins_bane() -> CardDefinition {
    CardDefinition {
        name: "Gandalf, Goblins' Bane",
        cost: cost(&[generic(2), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Avatar, CreatureType::Wizard]),
        power: 2,
        toughness: 3,
        triggered_abilities: vec![on_noncreature_cast(Effect::Seq(vec![
            Effect::PumpPT { what: Selector::This, power: Value::ONE, toughness: Value::ONE, duration: Duration::EndOfTurn },
            Effect::DealDamage { to: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE },
        ]))],
        adventure: Some(Box::new(crate::card::Adventure {
            name: "Flameshape",
            cost: cost(&[generic(1), r()]),
            card_types: vec![CardType::Sorcery],
            effect: Effect::ExileTopFaceDownPlayIfYouControl { count: Value::Const(2), creature_type: CreatureType::Wizard },
        })),
        ..Default::default()
    }
}

/// Tomik, Izzet Sparkmage — {1}{R} Legendary 1/2 Human Wizard, prowess. If a
/// source you control would deal noncombat damage to an opponent or a
/// permanent an opponent controls, it deals that much damage plus 1 instead.
pub fn tomik_izzet_sparkmage() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Tomik, Izzet Sparkmage",
        cost: cost(&[generic(1), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Wizard]),
        power: 1,
        toughness: 2,
        keywords: vec![Keyword::Prowess],
        static_abilities: vec![StaticAbility {
            description: "If a source you control would deal noncombat damage to an opponent or a permanent an opponent controls, it deals that much damage plus 1 instead.",
            effect: StaticEffect::NoncombatDamageToOpponentsBonus { amount: 1, while_revolt: false, players_only: false },
        }],
        ..Default::default()
    }
}

/// Vivi's Persistence — {1}{R} Instant. Create a 0/1 black Wizard token with
/// "Whenever you cast a noncreature spell, this token deals 1 damage to each
/// opponent." Whenever your commander enters or attacks, you may pay {2}; if
/// you do, return this card from your graveyard to your hand.
pub fn vivis_persistence() -> CardDefinition {
    let wizard = TokenDefinition {
        name: "Wizard".into(),
        power: 0,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Black],
        subtypes: creature_types(vec![CreatureType::Wizard]),
        triggered_abilities: vec![on_noncreature_cast(Effect::DealDamage {
            to: Selector::Player(PlayerRef::EachOpponent),
            amount: Value::ONE,
        })],
        ..Default::default()
    };
    let come_back = |kind: EventKind| TriggeredAbility {
        event: EventSpec::new(kind, EventScope::FromYourGraveyard).with_filter(Predicate::EntityMatches {
            what: Selector::TriggerSource,
            filter: R::IsCommander.and(R::OwnedByYou),
        }),
        effect: Effect::MayPay {
            description: "Pay {2} to return Vivi's Persistence to your hand?".into(),
            mana_cost: cost(&[generic(2)]),
            body: Box::new(Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::You) }),
            else_: None,
        },
    };
    CardDefinition {
        name: "Vivi's Persistence",
        cost: cost(&[generic(1), r()]),
        card_types: vec![CardType::Instant],
        effect: mint(wizard, Value::ONE),
        triggered_abilities: vec![come_back(EventKind::EntersBattlefield), come_back(EventKind::Attacks)],
        ..Default::default()
    }
}

/// Wizard's Lightning — {2}{R} Instant. Costs {2} less if you control a
/// Wizard. 3 damage to any target.
pub fn wizards_lightning() -> CardDefinition {
    CardDefinition {
        name: "Wizard's Lightning",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Instant],
        self_cost_reduction_if_control: vec![(R::HasCreatureType(CreatureType::Wizard).and(R::ControlledByYou), 2)],
        effect: Effect::DealDamage { to: crate::effect::shortcut::target_any(), amount: Value::Const(3) },
        ..Default::default()
    }
}

fn myr() -> R {
    R::HasCreatureType(CreatureType::Myr)
}

/// Myr Reservoir — {3} Artifact. {T}: Add {C}{C}; spend it only to cast Myr
/// spells or activate abilities of Myr. {3}, {T}: Return target Myr card from
/// your graveyard to your hand.
pub fn myr_reservoir() -> CardDefinition {
    use crate::effect::ManaPayload;
    use crate::mana::SpendRestriction;
    CardDefinition {
        name: "Myr Reservoir",
        cost: cost(&[generic(3)]),
        card_types: vec![CardType::Artifact],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                // Every Myr spell is a creature spell (no Kindred Myr exists),
                // so the creature-type restriction is the printed one.
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Restricted(
                        Box::new(ManaPayload::Colorless(Value::Const(2))),
                        SpendRestriction::CreatureOfTypeOrItsAbility(CreatureType::Myr),
                    ),
                },
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(3)]),
                effect: Effect::Move {
                    what: target_filtered(myr().from_your_graveyard()),
                    to: ZoneDest::Hand(PlayerRef::You),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn myr_body(name: &'static str, mana: u32, power: i32, toughness: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: cost(&[generic(mana)]),
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Myr]),
        power,
        toughness,
        ..Default::default()
    }
}

/// Darksteel Myr — {3} 0/1 Myr artifact creature, indestructible.
pub fn darksteel_myr() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Indestructible], ..myr_body("Darksteel Myr", 3, 0, 1) }
}

/// Myr Galvanizer — {3} 2/2 Myr. Other Myr creatures you control get +1/+1.
/// {1}, {T}: Untap each other Myr you control.
pub fn myr_galvanizer() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    let other_myr = || myr().and(R::ControlledByYou).and(R::OtherThanSource);
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "Other Myr creatures you control get +1/+1.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(R::Creature.and(other_myr())),
                power: 1,
                toughness: 1,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            mana_cost: cost(&[generic(1)]),
            effect: Effect::Untap { what: Selector::EachPermanent(other_myr()), up_to: None },
            ..Default::default()
        }],
        ..myr_body("Myr Galvanizer", 3, 2, 2)
    }
}

/// Myr Propagator — {3} 1/1 Myr. {3}, {T}: Create a token that's a copy of
/// this creature.
pub fn myr_propagator() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            mana_cost: cost(&[generic(3)]),
            effect: Effect::CreateTokenCopyOf {
                who: PlayerRef::You,
                count: Value::ONE,
                source: Selector::This,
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
            },
            ..Default::default()
        }],
        ..myr_body("Myr Propagator", 3, 1, 1)
    }
}

/// Perilous Myr — {2} 1/1 Phyrexian Myr. When it dies, it deals 2 damage to
/// any target.
pub fn perilous_myr() -> CardDefinition {
    CardDefinition {
        subtypes: creature_types(vec![CreatureType::Phyrexian, CreatureType::Myr]),
        triggered_abilities: vec![crate::effect::shortcut::dies_ping_any(2)],
        ..myr_body("Perilous Myr", 2, 1, 1)
    }
}

/// Citanul Stalwart — {G} 1/1 Elf Druid Soldier. {T}, Tap an untapped
/// artifact or creature you control: Add one mana of any color.
pub fn citanul_stalwart() -> CardDefinition {
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Citanul Stalwart",
        cost: cost(&[g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Druid, CreatureType::Soldier]),
        power: 1,
        toughness: 1,
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            tap_others_cost: Some((R::Artifact.or(R::Creature).and(R::ControlledByYou), 1)),
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::ONE) },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Loam Dryad — {G} 1/2 Dryad Horror. {T}, Tap an untapped creature you
/// control: Add one mana of any color.
pub fn loam_dryad() -> CardDefinition {
    CardDefinition {
        name: "Loam Dryad",
        subtypes: creature_types(vec![CreatureType::Dryad, CreatureType::Horror]),
        toughness: 2,
        activated_abilities: vec![ActivatedAbility {
            tap_others_cost: Some((R::Creature.and(R::ControlledByYou), 1)),
            ..citanul_stalwart().activated_abilities.remove(0)
        }],
        ..citanul_stalwart()
    }
}

/// Dawnglade Regent — {5}{G}{G} 8/8 Elk. When it enters, you become the
/// monarch. As long as you're the monarch, permanents you control have
/// hexproof.
pub fn dawnglade_regent() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Dawnglade Regent",
        cost: cost(&[generic(5), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elk]),
        power: 8,
        toughness: 8,
        triggered_abilities: vec![etb(Effect::BecomeMonarch { who: PlayerRef::You })],
        static_abilities: vec![StaticAbility {
            description: "As long as you're the monarch, permanents you control have hexproof.",
            effect: StaticEffect::WhileCondition {
                condition: Predicate::IsMonarch { who: PlayerRef::You },
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::EachPermanent(R::Permanent.and(R::ControlledByYou)),
                    keyword: Keyword::Hexproof,
                }),
            },
        }],
        ..Default::default()
    }
}

/// Giant Ankheg — {6}{G}{G} 8/8 Insect, trample, ward {2}. Other creatures
/// you control have trample and ward {2}.
pub fn giant_ankheg() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect, WardCost};
    let grant = |keyword: Keyword| StaticAbility {
        description: "Other creatures you control have trample and ward {2}.",
        effect: StaticEffect::GrantKeyword {
            applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::OtherThanSource)),
            keyword,
        },
    };
    CardDefinition {
        name: "Giant Ankheg",
        cost: cost(&[generic(6), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Insect]),
        power: 8,
        toughness: 8,
        keywords: vec![Keyword::Trample, Keyword::Ward(WardCost::generic(2))],
        static_abilities: vec![grant(Keyword::Trample), grant(Keyword::Ward(WardCost::generic(2)))],
        ..Default::default()
    }
}

/// Impervious Greatwurm — {7}{G}{G}{G} 16/16 Wurm, convoke, indestructible.
pub fn impervious_greatwurm() -> CardDefinition {
    CardDefinition {
        name: "Impervious Greatwurm",
        cost: cost(&[generic(7), g(), g(), g()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Wurm]),
        power: 16,
        toughness: 16,
        keywords: vec![Keyword::Convoke, Keyword::Indestructible],
        ..Default::default()
    }
}

fn equipment(name: &'static str, mana: crate::mana::ManaCost, equip: crate::mana::ManaCost, bonus: crate::card::EquipBonus) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![crate::card::ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(equip)],
        equipped_bonus: Some(bonus),
        ..Default::default()
    }
}

/// Beamtown Beatstick — {R} Equipment. Equipped creature gets +1/+0 and has
/// menace; whenever it deals combat damage to a player or battle, create a
/// Treasure. Equip {2}.
pub fn beamtown_beatstick() -> CardDefinition {
    use crate::card::EquipBonus;
    equipment(
        "Beamtown Beatstick",
        cost(&[r()]),
        cost(&[generic(2)]),
        EquipBonus {
            triggers_on_equipment: true,
            power: 1,
            keywords: vec![Keyword::Menace],
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource).or_battle(),
                effect: crate::effect::shortcut::mint_treasures(1),
            }],
            ..Default::default()
        },
    )
}

/// Infiltration Lens — {1} Equipment. Whenever equipped creature becomes
/// blocked by a creature, you may draw two cards. Equip {1}.
pub fn infiltration_lens() -> CardDefinition {
    use crate::card::EquipBonus;
    equipment(
        "Infiltration Lens",
        cost(&[generic(1)]),
        cost(&[generic(1)]),
        EquipBonus {
            // CR 509.3d — one fire per blocking creature. The source is the Equipment, so the blocker is judged by its host.
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::Blocks, EventScope::AnyPlayer).with_filter(
                        Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::BlockingHostOfSource },
                    ),
                effect: Effect::MayDo {
                    description: "Draw two cards?".into(),
                    body: Box::new(Effect::Draw { who: Selector::You, amount: Value::Const(2) }),
                },
            }],
            // The Equipment's own trigger: "you" is its controller (CR 603.3a).
            triggers_on_equipment: true,
            ..Default::default()
        },
    )
}

/// Thran Power Suit — {2} Equipment. Equipped creature gets +1/+1 for each
/// Aura and Equipment attached to it and has ward {2}. Equip {2}.
pub fn thran_power_suit() -> CardDefinition {
    use crate::card::{EnchantmentSubtype, EquipBonus, EquipScale, WardCost};
    equipment(
        "Thran Power Suit",
        cost(&[generic(2)]),
        cost(&[generic(2)]),
        EquipBonus {
            keywords: vec![Keyword::Ward(WardCost::generic(2))],
            scale: Some(EquipScale {
                filter: R::Any,
                per_power: 1,
                per_toughness: 1,
                count_host_attachments: Some(
                    R::HasEnchantmentSubtype(EnchantmentSubtype::Aura)
                        .or(R::HasArtifactSubtype(crate::card::ArtifactSubtype::Equipment)),
                ),
                ..Default::default()
            }),
            ..Default::default()
        },
    )
}

/// Two-Handed Axe — {2}{R} Equipment. Whenever equipped creature attacks,
/// double its power until end of turn. Equip {1}{R}. Adventure: Sweeping
/// Cleave — {1}{R} Instant. Target creature you control gains double strike
/// until end of turn.
pub fn two_handed_axe() -> CardDefinition {
    use crate::card::EquipBonus;
    CardDefinition {
        adventure: Some(Box::new(crate::card::Adventure {
            name: "Sweeping Cleave",
            cost: cost(&[generic(1), r()]),
            card_types: vec![CardType::Instant],
            effect: Effect::GrantKeyword {
                what: target_filtered(R::Creature.and(R::ControlledByYou)),
                keyword: Keyword::DoubleStrike,
                duration: Duration::EndOfTurn,
            },
        })),
        ..equipment(
            "Two-Handed Axe",
            cost(&[generic(2), r()]),
            cost(&[generic(1), r()]),
            // The Equipment's own trigger (CR 603.3a).
            EquipBonus {
                triggers_on_equipment: true,
                triggered_abilities: vec![on_attack(Effect::DoublePower {
                    what: Selector::AttachedTo(std::sync::Arc::new(Selector::This)),
                    times: Value::ONE,
                    duration: Duration::EndOfTurn,
                })],
                ..Default::default()
            },
        )
    }
}

fn rats_you_control() -> Selector {
    Selector::EachPermanent(R::HasCreatureType(CreatureType::Rat).and(R::ControlledByYou))
}

/// Rat Colony — {1}{B} 2/1 Rat. It gets +1/+0 for each other Rat you control.
/// A deck can have any number of cards named Rat Colony.
pub fn rat_colony() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Rat Colony",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Rat]),
        power: 2,
        toughness: 1,
        static_abilities: vec![
            StaticAbility {
                description: "This creature gets +1/+0 for each other Rat you control.",
                effect: StaticEffect::PumpSelfByControlledPermanents {
                    filter: R::HasCreatureType(CreatureType::Rat).and(R::OtherThanSource),
                    per_power: 1,
                    per_toughness: 0,
                },
            },
            crate::sets::deck_may_have_copies(None),
        ],
        ..Default::default()
    }
}

/// Swarm of Rats — {1}{B} */1 Rat. Its power is the number of Rats you
/// control.
pub fn swarm_of_rats() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    CardDefinition {
        name: "Swarm of Rats",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Rat]),
        power: 0,
        toughness: 1,
        static_abilities: vec![StaticAbility {
            description: "Swarm of Rats's power is equal to the number of Rats you control.",
            effect: StaticEffect::SelfBasePtFromValue {
                power: Value::CountOf(std::sync::Arc::new(rats_you_control())),
                toughness: Value::ONE,
            },
        }],
        ..Default::default()
    }
}

/// Foul-Tongue Shriek — {B} Instant. Target opponent loses 1 life for each
/// attacking creature you control; you gain that much life.
pub fn foul_tongue_shriek() -> CardDefinition {
    let attackers = || Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::IsAttacking.and(R::ControlledByYou))));
    CardDefinition {
        name: "Foul-Tongue Shriek",
        cost: cost(&[b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::LoseLife { who: target_filtered(R::OpponentPlayer), amount: attackers() },
            Effect::GainLife { who: Selector::You, amount: attackers() },
        ]),
        ..Default::default()
    }
}

/// Gruesome Fate — {2}{B} Sorcery. Each opponent loses 1 life for each
/// creature you control.
pub fn gruesome_fate() -> CardDefinition {
    CardDefinition {
        name: "Gruesome Fate",
        cost: cost(&[generic(2), b()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::LoseLife {
            who: Selector::Player(PlayerRef::EachOpponent),
            amount: Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::Creature.and(R::ControlledByYou)))),
        },
        ..Default::default()
    }
}

/// Thrumming Stone — {5} Legendary Artifact. Spells you cast have ripple 4.
pub fn thrumming_stone() -> CardDefinition {
    CardDefinition {
        name: "Thrumming Stone",
        cost: cost(&[generic(5)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact],
        // Each spell's ripple is its own cast trigger (CR 702.60b); a rippled
        // copy is cast too, so it ripples again.
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
            effect: Effect::Ripple { n: Value::Const(4), of_trigger_spell: true },
        }],
        ..Default::default()
    }
}

/// Kamahl, Heart of Krosa — {6}{G}{G} Legendary 5/5 Human Druid, partner. At
/// the beginning of combat on your turn, creatures you control get +3/+3 and
/// gain trample until end of turn. {1}{G}: Until end of turn, target land you
/// control becomes a 1/1 Elemental creature with vigilance, indestructible,
/// and haste. It's still a land.
pub fn kamahl_heart_of_krosa() -> CardDefinition {
    let yours = || Selector::EachPermanent(R::Creature.and(R::ControlledByYou));
    CardDefinition {
        name: "Kamahl, Heart of Krosa",
        cost: cost(&[generic(6), g(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Druid]),
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Partner],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
            effect: Effect::Seq(vec![
                Effect::PumpPT { what: yours(), power: Value::Const(3), toughness: Value::Const(3), duration: Duration::EndOfTurn },
                Effect::GrantKeyword { what: yours(), keyword: Keyword::Trample, duration: Duration::EndOfTurn },
            ]),
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), g()]),
            effect: Effect::BecomeCreature {
                what: target_filtered(R::Land.and(R::ControlledByYou)),
                power: Value::ONE,
                toughness: Value::ONE,
                creature_types: vec![CreatureType::Elemental],
                keywords: vec![Keyword::Vigilance, Keyword::Indestructible, Keyword::Haste],
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Radha, Heir to Keld — {R}{G} Legendary 2/2 Elf Warrior. Whenever Radha
/// attacks, you may add {R}{R}. {T}: Add {G}.
pub fn radha_heir_to_keld() -> CardDefinition {
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Radha, Heir to Keld",
        cost: cost(&[r(), g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Elf, CreatureType::Warrior]),
        power: 2,
        toughness: 2,
        triggered_abilities: vec![on_attack(Effect::MayDo {
            description: "Add {R}{R}?".into(),
            body: Box::new(Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Red, Color::Red]) }),
        })],
        activated_abilities: vec![crate::sets::tap_add(Color::Green)],
        ..Default::default()
    }
}

/// Spider Manifestation — {1}{R/G} 2/2 Spider Avatar, reach. {T}: Add {R} or
/// {G}. Whenever you cast a spell with mana value 4 or greater, untap it.
pub fn spider_manifestation() -> CardDefinition {
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Spider Manifestation",
        cost: cost(&[generic(1), hybrid(Color::Red, Color::Green)]),
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Spider, CreatureType::Avatar]),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Reach],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::OfColors(vec![Color::Red, Color::Green], Value::ONE) },
            ..Default::default()
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::CastSpellMatches(R::ManaValueAtLeast(4))),
            effect: Effect::Untap { what: Selector::This, up_to: None },
        }],
        ..Default::default()
    }
}

/// Elven Chorus — {3}{G} Enchantment. You may look at the top card of your
/// library any time. You may cast creature spells from the top of your
/// library. Creatures you control have "{T}: Add one mana of any color."
pub fn elven_chorus() -> CardDefinition {
    use crate::card::{StaticAbility, StaticEffect};
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Elven Chorus",
        cost: cost(&[generic(3), g()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![
            StaticAbility {
                description: "You may look at the top card of your library any time.",
                effect: StaticEffect::MayLookAtOwnLibraryTop,
            },
            StaticAbility {
                // "Cast creature spells": a land creature (Dryad Arbor) is
                // played, not cast, so the filter leaves lands out.
                description: "You may cast creature spells from the top of your library.",
                effect: StaticEffect::PlayFromLibraryTop { filter: R::Creature.and(R::Nonland) },
            },
            StaticAbility {
                description: "Creatures you control have \"{T}: Add one mana of any color.\"",
                effect: StaticEffect::GrantActivatedAbility {
                    applies_to: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    ability: ActivatedAbility {
                        tap_cost: true,
                        effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::ONE) },
                        ..Default::default()
                    },
                    condition: None,
                },
            },
        ],
        ..Default::default()
    }
}

/// Leyline of Abundance — {2}{G}{G} Enchantment. If it's in your opening hand,
/// you may begin the game with it on the battlefield. Whenever you tap a
/// creature for mana, add an additional {G}. {6}{G}{G}: Put a +1/+1 counter on
/// each creature you control.
pub fn leyline_of_abundance() -> CardDefinition {
    use crate::card::CounterType;
    use crate::effect::{ManaPayload, OpeningHandEffect};
    CardDefinition {
        name: "Leyline of Abundance",
        cost: cost(&[generic(2), g(), g()]),
        card_types: vec![CardType::Enchantment],
        opening_hand: Some(OpeningHandEffect::StartInPlay { tapped: false, extra: Effect::Noop }),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::TappedForMana, EventScope::YourControl)
                .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature }),
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Green]) },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(6), g(), g()]),
            effect: Effect::AddCounter {
                what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Mangara of Corondor — {1}{W}{W} Legendary Creature — Human Wizard 1/1.
/// `{T}: Exile Mangara and target permanent.` (Athreos, Shroud-Veiled's seat.)
/// The target goes even if Mangara has already left (CR 608.2b reads only the
/// target).
pub fn mangara_of_corondor() -> CardDefinition {
    CardDefinition {
        name: "Mangara of Corondor",
        cost: cost(&[generic(1), w(), w()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Human, CreatureType::Wizard]),
        power: 1,
        toughness: 1,
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::Seq(vec![
                Effect::Exile { what: target_filtered(R::Permanent) },
                Effect::If { cond: crate::card::Predicate::SourceOnBattlefield, then: Box::new(Effect::Exile { what: Selector::This }), else_: Box::new(Effect::Noop) },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Dargo, the Shipwrecker — {6}{R} Legendary Creature — Giant Pirate 7/5.
/// As an additional cost, you may sacrifice any number of artifacts and/or
/// creatures. It costs {2} less for each permanent sacrificed this way and
/// {2} less for each other artifact or creature you've sacrificed this turn.
/// Trample; partner. (Rakdos, the Muscle's seat.)
///
/// The count sacrificed this way rides the cast's X (`SacrificeAnyNumber`,
/// Rottenmouth Viper's shape at {2} each); "other" is the per-turn tally as
/// the cost is determined, before this cast's sacrifices (CR 601.2f).
pub fn dargo_the_shipwrecker() -> CardDefinition {
    CardDefinition {
        name: "Dargo, the Shipwrecker",
        cost: cost(&[generic(6), r()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: creature_types(vec![CreatureType::Giant, CreatureType::Pirate]),
        power: 7,
        toughness: 5,
        keywords: vec![Keyword::Trample, Keyword::Partner],
        additional_cast_cost: vec![AdditionalCastCost::SacrificeAnyNumber { filter: R::Artifact.or(R::Creature) }],
        self_cost_reduction_per_sacrificed: true,
        self_cost_reduction_per_sacrificed_amount: 2,
        self_cost_reduction_per: Some((Value::ArtifactsOrCreaturesSacrificedThisTurn(PlayerRef::You), 2)),
        ..Default::default()
    }
}

/// Burnt Offering — {B} Instant. As an additional cost, sacrifice a creature.
/// Add X mana in any combination of {B} and/or {R}, where X is the sacrificed
/// creature's mana value. (Rakdos, the Muscle's seat.)
pub fn burnt_offering() -> CardDefinition {
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Burnt Offering",
        cost: cost(&[b()]),
        card_types: vec![CardType::Instant],
        additional_cast_cost: vec![AdditionalCastCost::SacrificePermanent {
            filter: R::Creature.and(R::ControlledByYou),
            count: 1,
        }],
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::OfColors(vec![Color::Black, Color::Red], Value::SacrificedManaValue),
        },
        ..Default::default()
    }
}

/// Sacrifice — {B} Instant. As an additional cost, sacrifice a creature. Add
/// an amount of {B} equal to the sacrificed creature's mana value. (Rakdos,
/// the Muscle's seat.)
pub fn sacrifice() -> CardDefinition {
    use crate::effect::ManaPayload;
    CardDefinition {
        name: "Sacrifice",
        cost: cost(&[b()]),
        card_types: vec![CardType::Instant],
        additional_cast_cost: vec![AdditionalCastCost::SacrificePermanent {
            filter: R::Creature.and(R::ControlledByYou),
            count: 1,
        }],
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::OfColor(Color::Black, Value::SacrificedManaValue),
        },
        ..Default::default()
    }
}

/// The bonus of an Aura or Equipment, "while the creature it's attached to
/// matches `filter`" — `WhileCondition` over `AttachedTo(This)`.
fn while_attached_matches(filter: R, inner: crate::card::StaticEffect) -> crate::card::StaticEffect {
    crate::card::StaticEffect::WhileCondition {
        condition: Predicate::EntityMatches { what: Selector::AttachedTo(std::sync::Arc::new(Selector::This)), filter },
        inner: Box::new(inner),
    }
}

fn aura(name: &'static str, mana: crate::mana::ManaCost) -> CardDefinition {
    use crate::card::EnchantmentSubtype;
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        effect: Effect::Attach { what: Selector::This, to: target_filtered(R::Creature) },
        ..Default::default()
    }
}

fn attached_gets(power: i32, toughness: i32) -> crate::card::StaticEffect {
    crate::card::StaticEffect::PumpPT { applies_to: Selector::AttachedTo(std::sync::Arc::new(Selector::This)), power, toughness }
}

fn attached_has(keyword: Keyword) -> crate::card::StaticEffect {
    crate::card::StaticEffect::GrantKeyword { applies_to: Selector::AttachedTo(std::sync::Arc::new(Selector::This)), keyword }
}

/// Inquisitor's Flail — {2} Equipment. Equipped creature deals double combat
/// damage, and another creature deals it double combat damage (CR 614.1a).
/// Equip {2}. (Kotis, the Fangkeeper's seat.)
pub fn inquisitors_flail() -> CardDefinition {
    use crate::card::{ArtifactSubtype, StaticAbility, StaticEffect};
    CardDefinition {
        name: "Inquisitor's Flail",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        static_abilities: vec![
            StaticAbility {
                description: "If equipped creature would deal combat damage, it deals double that damage instead.",
                effect: StaticEffect::AttachedDealsDoubleCombatDamage,
            },
            StaticAbility {
                description: "If another creature would deal combat damage to equipped creature, it deals double that damage to equipped creature instead.",
                effect: StaticEffect::AttachedTakesDoubleCombatDamage,
            },
        ],
        ..Default::default()
    }
}

/// Aether Tunnel — {1}{U} Aura. Enchanted creature gets +1/+0 and can't be
/// blocked. (Kotis, the Fangkeeper's seat.)
pub fn aether_tunnel() -> CardDefinition {
    use crate::card::EquipBonus;
    CardDefinition {
        equipped_bonus: Some(EquipBonus { power: 1, keywords: vec![Keyword::Unblockable], ..Default::default() }),
        ..aura("Aether Tunnel", cost(&[generic(1), u()]))
    }
}

/// Combat Research — {U} Aura. Enchanted creature has "Whenever this creature
/// deals combat damage to a player, draw a card." As long as it's legendary,
/// it gets +1/+1 and has ward {1}. (Kotis, the Fangkeeper's seat.)
pub fn combat_research() -> CardDefinition {
    use crate::card::{EquipBonus, StaticAbility, WardCost};
    let legendary = || R::HasSupertype(Supertype::Legendary);
    CardDefinition {
        equipped_bonus: Some(EquipBonus {
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
                effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
            }],
            ..Default::default()
        }),
        static_abilities: vec![
            StaticAbility {
                description: "As long as enchanted creature is legendary, it gets +1/+1.",
                effect: while_attached_matches(legendary(), attached_gets(1, 1)),
            },
            StaticAbility {
                description: "As long as enchanted creature is legendary, it has ward {1}.",
                effect: while_attached_matches(
                    legendary(),
                    attached_has(Keyword::Ward(WardCost::Mana(cost(&[generic(1)])))),
                ),
            },
        ],
        ..aura("Combat Research", cost(&[u()]))
    }
}

/// Favor of the Overbeing — {1}{G/U} Aura. While enchanted creature is green,
/// +1/+1 and vigilance; while it's blue, +1/+1 and flying. (Kotis, the
/// Fangkeeper's seat.)
pub fn favor_of_the_overbeing() -> CardDefinition {
    use crate::card::StaticAbility;
    let green = || R::HasColor(Color::Green);
    let blue = || R::HasColor(Color::Blue);
    CardDefinition {
        static_abilities: vec![
            StaticAbility {
                description: "As long as enchanted creature is green, it gets +1/+1.",
                effect: while_attached_matches(green(), attached_gets(1, 1)),
            },
            StaticAbility {
                description: "As long as enchanted creature is green, it has vigilance.",
                effect: while_attached_matches(green(), attached_has(Keyword::Vigilance)),
            },
            StaticAbility {
                description: "As long as enchanted creature is blue, it gets +1/+1.",
                effect: while_attached_matches(blue(), attached_gets(1, 1)),
            },
            StaticAbility {
                description: "As long as enchanted creature is blue, it has flying.",
                effect: while_attached_matches(blue(), attached_has(Keyword::Flying)),
            },
        ],
        ..aura("Favor of the Overbeing", cost(&[generic(1), hybrid(Color::Green, Color::Blue)]))
    }
}

/// Security Bypass — {1}{U} Aura. While enchanted creature is attacking alone,
/// it can't be blocked; it has "Whenever this creature deals combat damage to
/// a player, it connives" (CR 701.50). (Kotis, the Fangkeeper's seat.)
pub fn security_bypass() -> CardDefinition {
    use crate::card::{EquipBonus, StaticAbility};
    CardDefinition {
        equipped_bonus: Some(EquipBonus {
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
                effect: Effect::Connive { what: Selector::This, amount: Value::ONE },
            }],
            ..Default::default()
        }),
        static_abilities: vec![StaticAbility {
            description: "As long as enchanted creature is attacking alone, it can't be blocked.",
            effect: while_attached_matches(R::IsAttackingAlone, attached_has(Keyword::Unblockable)),
        }],
        ..aura("Security Bypass", cost(&[generic(1), u()]))
    }
}
