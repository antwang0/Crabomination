//! Conspiracy: Take the Crown (CN2) — the in-game half of the set: the
//! monarch shell, melee, goad, monstrosity and the council's dilemma votes.
//! The draft-matters cards ride the CR 905.2b shell and aren't here.
//! Tests in `classic_sets/cn2`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EquipBonus, EventKind,
    EventScope, EventSpec, Keyword, Predicate, SelectionRequirement as R, StaticAbility, Subtypes,
    ArtifactSubtype, Supertype, TokenDefinition, TriggeredAbility,
};
use crate::effect::{
    DraftNoteAgg, Duration, Effect, ManaPayload, PlayerRef, Selector,
    StaticEffect, Value, VoteOption, VoteTally,
    shortcut::{draw, etb, on_attack, target_filtered, token_copy_of},
};
use crate::game::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w, x};

fn creature(
    name: &'static str,
    c: ManaCost,
    types: Vec<CreatureType>,
    p: i32,
    t: i32,
) -> CardDefinition {
    CardDefinition {
        name,
        cost: c,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

/// "When this creature enters, you become the monarch." (CR 726.3)
fn etb_monarch() -> TriggeredAbility {
    etb(Effect::BecomeMonarch { who: PlayerRef::You })
}

/// `{cost}: Monstrosity n` (CR 701.37). **No timing rider** — the "sorcery-
/// speed like every printing" this said is not what CR 701.31a defines, and no
/// printing carries the restriction.
fn monstrosity(c: ManaCost, n: i32) -> ActivatedAbility {
    ActivatedAbility {
        mana_cost: c,
        effect: Effect::Monstrosity { n: Value::Const(n) },
        ..Default::default()
    }
}

/// "As long as this creature is monstrous, it has [keyword]."
fn monstrous_keyword(description: &'static str, keyword: Keyword) -> StaticAbility {
    StaticAbility {
        description,
        effect: StaticEffect::PumpSelfIf {
            condition: Predicate::SourceIsMonstrous,
            power: 0,
            toughness: 0,
            keywords: vec![keyword],
        },
    }
}

/// "Whenever this creature attacks, you may goad target creature defending
/// player controls." (CR 701.39)
fn on_attack_goad() -> TriggeredAbility {
    on_attack(Effect::MayDo {
        description: "Goad target creature defending player controls".to_string(),
        body: Box::new(Effect::Goad {
            what: target_filtered(R::Creature.and(R::ControlledByDefendingPlayer)),
        }),
    })
}

// ── Monarch ───────────────────────────────────────────────────────────────

/// Ballot Broker — {2}{W} 2/3 Human Advisor that votes twice (CR 701.38).
pub fn ballot_broker() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "While voting, you may vote an additional time.",
            effect: StaticEffect::AdditionalVotes(1),
        }],
        ..creature(
            "Ballot Broker",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Advisor],
            2,
            3,
        )
    }
}

/// Crown-Hunter Hireling — {4}{R} 4/4 Ogre Mercenary that crowns you, then can
/// only attack the monarch.
pub fn crown_hunter_hireling() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantAttackUnlessDefenderIsMonarch],
        triggered_abilities: vec![etb_monarch()],
        ..creature(
            "Crown-Hunter Hireling",
            cost(&[generic(4), r()]),
            vec![CreatureType::Ogre, CreatureType::Mercenary],
            4,
            4,
        )
    }
}

/// Garrulous Sycophant — {2}{B} 1/4 Human Advisor that drains 1 at your end
/// step while you wear the crown.
pub fn garrulous_sycophant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                .with_filter(Predicate::IsMonarch { who: PlayerRef::You }),
            effect: Effect::Seq(vec![
                Effect::LoseLife {
                    who: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::ONE,
                },
                Effect::GainLife { who: Selector::You, amount: Value::ONE },
            ]),
        }],
        ..creature(
            "Garrulous Sycophant",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Advisor],
            1,
            4,
        )
    }
}

/// Knights of the Black Rose — {3}{W}{B} 4/4 that crowns you, then punishes
/// whoever takes the crown off you.
pub fn knights_of_the_black_rose() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb_monarch(),
            TriggeredAbility {
                event: EventSpec::new(EventKind::BecameMonarch, EventScope::OpponentControl)
                    .with_filter(Predicate::WasMonarchAtTurnStart { who: PlayerRef::You }),
                effect: Effect::Seq(vec![
                    Effect::LoseLife {
                        who: Selector::Player(PlayerRef::Triggerer),
                        amount: Value::Const(2),
                    },
                    Effect::GainLife { who: Selector::You, amount: Value::Const(2) },
                ]),
            },
        ],
        ..creature(
            "Knights of the Black Rose",
            cost(&[generic(3), w(), b()]),
            vec![CreatureType::Human, CreatureType::Knight],
            4,
            4,
        )
    }
}

/// Protector of the Crown — {5}{W} 2/5 Giant Soldier that crowns you and eats
/// every point of damage aimed at you (CR 614.9).
pub fn protector_of_the_crown() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_monarch()],
        static_abilities: vec![StaticAbility {
            description: "All damage that would be dealt to you is dealt to this creature instead.",
            effect: StaticEffect::RedirectControllerDamageToSelf,
        }],
        ..creature(
            "Protector of the Crown",
            cost(&[generic(5), w()]),
            vec![CreatureType::Giant, CreatureType::Soldier],
            2,
            5,
        )
    }
}

/// Queen Marchesa — {1}{R}{W}{B} 3/3 deathtouch haste; crowns you on entry and
/// mints an Assassin each upkeep the crown sits elsewhere.
pub fn queen_marchesa() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Deathtouch, Keyword::Haste],
        triggered_abilities: vec![
            etb_monarch(),
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::StepBegins(TurnStep::Upkeep),
                    EventScope::YourControl,
                )
                .with_filter(Predicate::IsMonarch { who: PlayerRef::EachOpponent }),
                effect: Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    definition: std::sync::Arc::new(TokenDefinition {
                        name: "Assassin".to_string(),
                        power: 1,
                        toughness: 1,
                        colors: vec![Color::Black],
                        card_types: vec![CardType::Creature],
                        subtypes: Subtypes {
                            creature_types: vec![CreatureType::Assassin],
                            ..Default::default()
                        },
                        keywords: vec![Keyword::Deathtouch, Keyword::Haste],
                        ..Default::default()
                    }),
                },
            },
        ],
        ..creature(
            "Queen Marchesa",
            cost(&[generic(1), r(), w(), b()]),
            vec![CreatureType::Human, CreatureType::Assassin],
            3,
            3,
        )
    }
}

/// Throne of the High City — a colorless land that buys the crown outright.
pub fn throne_of_the_high_city() -> CardDefinition {
    CardDefinition {
        name: "Throne of the High City",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            super::tap_add_colorless(),
            ActivatedAbility {
                mana_cost: cost(&[generic(4)]),
                tap_cost: true,
                sac_cost: true,
                effect: Effect::BecomeMonarch { who: PlayerRef::You },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

// ── Melee ─────────────────────────────────────────────────────────────────

/// Wings of the Guard — {1}{W} 1/1 Bird with flying and melee.
pub fn wings_of_the_guard() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Melee],
        ..creature("Wings of the Guard", cost(&[generic(1), w()]), vec![CreatureType::Bird], 1, 1)
    }
}

/// Deputized Protester — {2}{R} 2/1 Human Warrior with menace and melee.
pub fn deputized_protester() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Melee],
        ..creature(
            "Deputized Protester",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Custodi Soulcaller — {1}{W}{W} 1/2 with melee whose attack reanimates a
/// creature costing at most the number of players it attacked.
pub fn custodi_soulcaller() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Melee],
        triggered_abilities: vec![on_attack(Effect::Move {
            what: Selector::TargetFiltered {
                slot: 0,
                filter: R::Creature
                    .and(R::InYourGraveyard)
                    .and(R::ManaValueAtMostOpponentsAttackedThisCombat),
            },
            to: crate::effect::ZoneDest::Battlefield {
                controller: PlayerRef::You,
                tapped: false,
            },
        })],
        ..creature(
            "Custodi Soulcaller",
            cost(&[generic(1), w(), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            2,
        )
    }
}

/// Fang of the Pack — {5}{G} 5/3 Wolf with melee that lends melee to a friend
/// at each of your combats.
pub fn fang_of_the_pack() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Melee],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(TurnStep::BeginCombat),
                EventScope::YourControl,
            ),
            effect: Effect::GrantKeyword {
                what: target_filtered(
                    R::Creature.and(R::ControlledByYou).and(R::OtherThanSource),
                ),
                keyword: Keyword::Melee,
                duration: Duration::EndOfTurn,
            },
        }],
        ..creature("Fang of the Pack", cost(&[generic(5), g()]), vec![CreatureType::Wolf], 5, 3)
    }
}

/// Grenzo's Ruffians — {2}{R}{R} 2/2 Goblin with melee that splashes its combat
/// damage onto every other opponent.
pub fn grenzos_ruffians() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Melee],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::DealDamage {
                to: Selector::Player(PlayerRef::EachOpponentExceptTriggerer),
                amount: Value::TriggerEventAmount,
            },
        }],
        ..creature("Grenzo's Ruffians", cost(&[generic(2), r(), r()]), vec![CreatureType::Goblin], 2, 2)
    }
}

// ── Goad ──────────────────────────────────────────────────────────────────

/// Coveted Peacock — {3}{U}{U} 3/4 flier that goads a blocker away each attack.
pub fn coveted_peacock() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack_goad()],
        ..creature("Coveted Peacock", cost(&[generic(3), u(), u()]), vec![CreatureType::Bird], 3, 4)
    }
}

/// Goblin Racketeer — {3}{R} 4/2 Goblin Rogue with the same attack goad.
pub fn goblin_racketeer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack_goad()],
        ..creature(
            "Goblin Racketeer",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            4,
            2,
        )
    }
}

/// Jeering Homunculus — {1}{U} 0/4 that goads on the way in.
pub fn jeering_homunculus() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Goad target creature".to_string(),
            body: Box::new(Effect::Goad { what: target_filtered(R::Creature) }),
        })],
        ..creature(
            "Jeering Homunculus",
            cost(&[generic(1), u()]),
            vec![CreatureType::Homunculus],
            0,
            4,
        )
    }
}

/// Besmirch — {1}{R}{R} sorcery: borrow a creature for the turn, then goad it
/// so it can't come straight back at you.
pub fn besmirch() -> CardDefinition {
    CardDefinition {
        name: "Besmirch",
        cost: cost(&[generic(1), r(), r()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::GainControl {
                what: target_filtered(R::Creature),
                to: None,
                duration: Duration::EndOfTurn,
            },
            Effect::GrantKeyword {
                what: Selector::Target(0),
                keyword: Keyword::Haste,
                duration: Duration::EndOfTurn,
            },
            Effect::Untap { what: Selector::Target(0), up_to: None },
            Effect::Goad { what: Selector::Target(0) },
        ]),
        ..Default::default()
    }
}

/// Grenzo, Havoc Raiser — {R}{R} 2/2 whose connections either goad a blocker or
/// steal the top card of the damaged player's library.
pub fn grenzo_havoc_raiser() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl),
            effect: Effect::ChooseMode(vec![
                Effect::Goad {
                    what: target_filtered(R::Creature.and(R::ControlledByTriggerPlayer)),
                },
                Effect::Seq(vec![
                    Effect::ExileTopAndGrantMayPlay {
                        who: PlayerRef::TriggerEventPlayer,
                        count: Value::ONE,
                        duration: crate::card::MayPlayDuration::EndOfThisTurn,
                        pay_any_color: true,
                        max_mana_value: None,
                        pay_own_cost: true,
                        uncast_penalty: None,
                    },
                    // "You may CAST": an exiled land can't be played.
                    Effect::RestrictMayPlayToCasting { what: Selector::ExiledThisResolution { filter: crate::card::SelectionRequirement::Any } },
                ]),
            ]),
        }],
        ..creature(
            "Grenzo, Havoc Raiser",
            cost(&[r(), r()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            2,
            2,
        )
    }
}

// ── Monstrosity ───────────────────────────────────────────────────────────

/// Domesticated Hydra — {2}{G}{G} 3/3 with Monstrosity X and trample once
/// monstrous.
pub fn domesticated_hydra() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[x(), g(), g(), g()]),
            effect: Effect::Monstrosity { n: Value::XFromCost },
            ..Default::default()
        }],
        static_abilities: vec![monstrous_keyword(
            "As long as this creature is monstrous, it has trample.",
            Keyword::Trample,
        )],
        ..creature(
            "Domesticated Hydra",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Hydra],
            3,
            3,
        )
    }
}

/// Sinuous Vermin — {1}{B} 2/2 Rat Horror: Monstrosity 3, menace once monstrous.
pub fn sinuous_vermin() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![monstrosity(cost(&[generic(3), b(), b()]), 3)],
        static_abilities: vec![monstrous_keyword(
            "As long as this creature is monstrous, it has menace.",
            Keyword::Menace,
        )],
        ..creature(
            "Sinuous Vermin",
            cost(&[generic(1), b()]),
            vec![CreatureType::Rat, CreatureType::Horror],
            2,
            2,
        )
    }
}

/// Skittering Crustacean — {2}{U} 2/3 Crab: Monstrosity 4, hexproof once
/// monstrous.
pub fn skittering_crustacean() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![monstrosity(cost(&[generic(6), u()]), 4)],
        static_abilities: vec![monstrous_keyword(
            "As long as this creature is monstrous, it has hexproof.",
            Keyword::Hexproof,
        )],
        ..creature("Skittering Crustacean", cost(&[generic(2), u()]), vec![CreatureType::Crab], 2, 3)
    }
}

/// Splitting Slime — {3}{G}{G} 3/3 Ooze that clones itself when it goes
/// monstrous.
pub fn splitting_slime() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![monstrosity(cost(&[generic(4), g(), g()]), 3)],
        triggered_abilities: vec![crate::effect::shortcut::on_becomes_monstrous(
            Effect::CreateTokenCopyOf {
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
        )],
        ..creature("Splitting Slime", cost(&[generic(3), g(), g()]), vec![CreatureType::Ooze], 3, 3)
    }
}

// ── Council's dilemma & the rest ──────────────────────────────────────────

/// Orchard Elemental — {5}{G} 2/2 whose entry vote trades counters for life.
pub fn orchard_elemental() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Vote {
            options: vec![
                VoteOption {
                    label: "Sprout".to_string(),
                    effect: Effect::AddCounter {
                        what: Selector::This,
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::Const(2),
                    },
                },
                VoteOption {
                    label: "Harvest".to_string(),
                    effect: Effect::GainLife { who: Selector::You, amount: Value::Const(3) },
                },
            ],
            tally: VoteTally::PerVote,
        })],
        ..creature("Orchard Elemental", cost(&[generic(5), g()]), vec![CreatureType::Elemental], 2, 2)
    }
}

/// Illusion of Choice — {U} instant: you answer every ballot this turn, then
/// draw (CR 701.38).
pub fn illusion_of_choice() -> CardDefinition {
    CardDefinition {
        name: "Illusion of Choice",
        cost: cost(&[u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::ControlVotesThisTurn { who: PlayerRef::You },
            draw(1),
        ]),
        ..Default::default()
    }
}

/// Deadly Designs — {1}{B} enchantment anyone can feed; at five plot counters
/// it blows up for two creatures.
pub fn deadly_designs() -> CardDefinition {
    CardDefinition {
        name: "Deadly Designs",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Enchantment],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            any_player: true,
            effect: Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Plot,
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        state_trigger: Some(crate::card::StateTriggeredAbility {
            condition: Predicate::SourceHasCountersAtLeast {
                counter: CounterType::Plot,
                n: 5,
            },
            effect: Effect::Seq(vec![
                Effect::SacrificeSource,
                // "If you do": a second trigger finds it already gone.
                Effect::If {
                    cond: Predicate::PlayerSacrificedThisResolution(PlayerRef::You),
                    then: Box::new(Effect::Seq(vec![
                        Effect::ApplyToTargets {
                            max_targets: 2,
                            min_targets: 0,
                            filter: R::Creature,
                            effect: Box::new(Effect::Destroy { what: Selector::Target(0) }),
                        },
                    ])),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        }),
        ..Default::default()
    }
}

/// Spectral Grasp — {1}{W} Aura. Enchanted creature can't attack you or planeswalkers you control,
/// and can't block creatures you control.
pub fn spectral_grasp() -> CardDefinition {
    CardDefinition {
        name: "Spectral Grasp",
        cost: cost(&[generic(1), w()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![crate::card::EnchantmentSubtype::Aura],
            ..Default::default()
        },
        effect: Effect::Attach {
            what: Selector::This,
            to: target_filtered(R::Creature),
        },
        equipped_bonus: Some(EquipBonus { keywords: vec![Keyword::CantBlockAuraControllers], ..Default::default() }),
        static_abilities: vec![StaticAbility {
            description: "Enchanted creature can't attack you or planeswalkers you control.",
            effect: StaticEffect::CreaturesCantAttackController {
                protect_planeswalkers: true,
                filter: Some(R::IsHostOfSource),
            },
        }],
        ..Default::default()
    }
}

/// Selvala, Heart of the Wilds — {1}{G}{G} 2/3 Elf Scout: a draw for whoever
/// lands the biggest creature, and a mana ability the size of your board.
pub fn selvala_heart_of_the_wilds() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnyPlayer)
                .with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature.and(R::OtherThanSource),
                }),
            // "may draw a card if its power is greater …" is checked as the
            // ability resolves, not as it triggers (2016-08-23 ruling); a tie
            // draws nothing (strict).
            effect: Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasGreaterPowerThanEachOtherCreature,
                },
                then: Box::new(Effect::MayDoBy {
                    who: PlayerRef::Triggerer,
                    description: "Draw a card".to_string(),
                    body: Box::new(Effect::Draw {
                        who: Selector::Player(PlayerRef::Triggerer),
                        amount: Value::ONE,
                    }),
                }),
                else_: Box::new(Effect::Noop),
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[g()]),
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::AnyColors(Value::GreatestPowerControlled { who: PlayerRef::You }),
            },
            ..Default::default()
        }],
        ..creature(
            "Selvala, Heart of the Wilds",
            cost(&[generic(1), g(), g()]),
            vec![CreatureType::Elf, CreatureType::Scout],
            2,
            3,
        )
    }
}

// ── Draft-matters (CR 905.2b) — the half that functions in the game ───────

/// Archdemon of Paliano — {2}{B}{B} 5/4 flier; its draft clause (random picks
/// while face up) lives in `crabomination::draft::DraftPod`.
pub fn archdemon_of_paliano() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        ..creature("Archdemon of Paliano", cost(&[generic(2), b(), b()]), vec![CreatureType::Demon], 5, 4)
    }
}

/// Illusionary Informant — {1}{U} 1/3 flier; the peek is a draft-time action.
pub fn illusionary_informant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        ..creature(
            "Illusionary Informant",
            cost(&[generic(1), u()]),
            vec![CreatureType::Bird, CreatureType::Illusion],
            1,
            3,
        )
    }
}

/// Leovold's Operative — {2}{G} 3/2; the extra pick is a draft-time action.
pub fn leovolds_operative() -> CardDefinition {
    creature(
        "Leovold's Operative",
        cost(&[generic(2), g()]),
        vec![CreatureType::Elf, CreatureType::Rogue],
        3,
        2,
    )
}

/// Garbage Fire — {2}{R} instant that burns for the highest pick number noted
/// for Garbage Fire during the draft.
pub fn garbage_fire() -> CardDefinition {
    CardDefinition {
        name: "Garbage Fire",
        cost: cost(&[generic(2), r()]),
        card_types: vec![CardType::Instant],
        effect: Effect::DealDamage {
            to: target_filtered(R::Creature),
            amount: Value::DraftNoteNumber { agg: DraftNoteAgg::Max },
        },
        ..Default::default()
    }
}

/// Pyretic Hunter — {4}{R} 0/0 with menace, sized by its highest noted pick.
pub fn pyretic_hunter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::DraftNoteNumber { agg: DraftNoteAgg::Max },
        )),
        ..creature(
            "Pyretic Hunter",
            cost(&[generic(4), r()]),
            vec![CreatureType::Elemental, CreatureType::Cat],
            0,
            0,
        )
    }
}

/// Custodi Peacekeeper — {2}{W} 2/3 that taps anything up to its noted pick
/// number.
pub fn custodi_peacekeeper() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w()]),
            tap_cost: true,
            effect: Effect::Tap {
                what: target_filtered(R::Creature.and(R::PowerAtMostDraftNoteMax)),
            },
            ..Default::default()
        }],
        ..creature(
            "Custodi Peacekeeper",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Smuggler Captain — {3}{B} 2/2 that tutors up whatever name it noted.
pub fn smuggler_captain() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(crate::effect::shortcut::may_search(Effect::Search {
            who: PlayerRef::You,
            filter: R::NameNotedForSource,
            to: crate::effect::ZoneDest::Hand(PlayerRef::You),
        }))],
        ..creature(
            "Smuggler Captain",
            cost(&[generic(3), b()]),
            vec![CreatureType::Human, CreatureType::Pirate],
            2,
            2,
        )
    }
}

/// Noble Banneret — {2}{W}{W} 3/3 that anthems itself and every creature
/// sharing a name it noted during the draft.
pub fn noble_banneret() -> CardDefinition {
    let band = || R::NameNotedForSource.or(R::IsSource);
    CardDefinition {
        static_abilities: vec![
            StaticAbility {
                description: "This creature and creatures with a noted name get +1/+1.",
                effect: StaticEffect::PumpPT {
                    applies_to: Selector::ControlledBy {
                        who: PlayerRef::You,
                        filter: R::Creature.and(band()),
                    },
                    power: 1,
                    toughness: 1,
                },
            },
            StaticAbility {
                description: "…and have lifelink.",
                effect: StaticEffect::GrantKeyword {
                    applies_to: Selector::ControlledBy {
                        who: PlayerRef::You,
                        filter: R::Creature.and(band()),
                    },
                    keyword: Keyword::Lifelink,
                },
            },
        ],
        ..creature(
            "Noble Banneret",
            cost(&[generic(2), w(), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            3,
            3,
        )
    }
}

/// Regicide — {B} instant that kills anything wearing one of the three colors
/// chosen as you drafted it. (The color check is a resolution-time gate rather
/// than a targeting restriction: the notes are keyed by the spell's name,
/// which isn't reachable during cast-time target validation.)
pub fn regicide() -> CardDefinition {
    CardDefinition {
        name: "Regicide",
        cost: cost(&[b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::ApplyToTargets {
            max_targets: 1,
            min_targets: 1,
            filter: R::Creature,
            effect: Box::new(Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::HasDraftNotedColorOfSource,
                },
                then: Box::new(Effect::Destroy { what: Selector::Target(0) }),
                else_: Box::new(Effect::Noop),
            }),
        },
        ..Default::default()
    }
}

// ── The rest ──────────────────────────────────────────────────────────────

/// Canal Courier — {5}{U} 3/5. ETB: you become the monarch. Whenever it and another creature attack
/// different players, it can't be blocked this combat.
pub fn canal_courier() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb_monarch(),
            // Both must be attacking players (a planeswalker is no player).
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource).with_filter(Predicate::All(vec![
                    Predicate::EntityMatches { what: Selector::This, filter: R::IsAttackingOpponentPlayer },
                    Predicate::SelectorExists(Selector::EachPermanent(
                        R::IsAttackingOpponentPlayer
                            .and(R::ControlledByYou)
                            .and(R::OtherThanSource)
                            .and(R::IsAttackingSameAsSource.negate()),
                    )),
                ])),
                effect: Effect::GrantKeyword {
                    what: Selector::This,
                    keyword: Keyword::Unblockable,
                    duration: Duration::EndOfCombat,
                },
            },
        ],
        ..creature(
            "Canal Courier",
            cost(&[generic(5), u()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            3,
            5,
        )
    }
}

/// Daretti, Ingenious Iconoclast — {1}{B}{R} walker: Construct chumps, an
/// artifact-fuelled kill, and a triple copy of any artifact.
pub fn daretti_ingenious_iconoclast() -> CardDefinition {
    CardDefinition {
        name: "Daretti, Ingenious Iconoclast",
        cost: cost(&[generic(1), b(), r()]),
        card_types: vec![CardType::Planeswalker],
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![crate::card::PlaneswalkerSubtype::Daretti],
            ..Default::default()
        },
        base_loyalty: 3,
        loyalty_abilities: vec![
            crate::card::LoyaltyAbility {
                loyalty_cost: 1,
                effect: Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    definition: std::sync::Arc::new(TokenDefinition {
                        name: "Construct".to_string(),
                        power: 1,
                        toughness: 1,
                        card_types: vec![CardType::Artifact, CardType::Creature],
                        subtypes: Subtypes {
                            creature_types: vec![CreatureType::Construct],
                            ..Default::default()
                        },
                        keywords: vec![Keyword::Defender],
                        ..Default::default()
                    }),
                },
                ..Default::default()
            },
            crate::card::LoyaltyAbility {
                loyalty_cost: -1,
                effect: Effect::MaySacrifice {
                    description: "Sacrifice an artifact to destroy target artifact or creature"
                        .to_string(),
                    filter: R::Artifact.and(R::ControlledByYou),
                    count: Value::ONE,
                    then: Box::new(Effect::Destroy {
                        what: target_filtered(R::Artifact.or(R::Creature)),
                    }),
                    else_: None,
                },
                ..Default::default()
            },
            crate::card::LoyaltyAbility {
                loyalty_cost: -6,
                effect: Effect::CreateTokenCopyOf {
                    who: PlayerRef::You,
                    count: Value::Const(3),
                    // "target artifact card **in a graveyard** or artifact
                    // **on the battlefield**" — a mixed clause, and neither
                    // half reaches a hand, a library or exile.
                    source: target_filtered(
                        R::Artifact.and(R::OnBattlefield.or(R::InGraveyard)),
                    ),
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
            },
        ],
        ..Default::default()
    }
}

/// Kaya, Ghost Assassin — {2}{W}{B} walker: blink at the cost of 2 life,
/// drain, or a symmetrical discard-for-a-draw.
pub fn kaya_ghost_assassin() -> CardDefinition {
    CardDefinition {
        name: "Kaya, Ghost Assassin",
        cost: cost(&[generic(2), w(), b()]),
        card_types: vec![CardType::Planeswalker],
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![crate::card::PlaneswalkerSubtype::Kaya],
            ..Default::default()
        },
        base_loyalty: 5,
        loyalty_abilities: vec![
            crate::card::LoyaltyAbility {
                loyalty_cost: 0,
                effect: Effect::OptionalTargets { min: 0, body: Box::new(Effect::Seq(vec![
                    // Kaya or the target: chosen as it resolves (ruling), and
                    // with no target chosen it is Kaya.
                    Effect::If {
                        cond: Predicate::SelectorExists(Selector::Target(0)),
                        then: Box::new(Effect::MayDoElse {
                            description: "Exile the creature, rather than Kaya?".into(),
                            body: Box::new(Effect::ExileReturnAtYourNextUpkeep { what: target_filtered(R::Creature) }),
                            else_: Box::new(Effect::ExileReturnAtYourNextUpkeep { what: Selector::This }),
                        }),
                        else_: Box::new(Effect::ExileReturnAtYourNextUpkeep { what: Selector::This }),
                    },
                    Effect::LoseLife { who: Selector::You, amount: Value::Const(2) },
                ])) },
                ..Default::default()
            },
            crate::card::LoyaltyAbility {
                loyalty_cost: -1,
                effect: Effect::Seq(vec![
                    Effect::LoseLife {
                        who: Selector::Player(PlayerRef::EachOpponent),
                        amount: Value::Const(2),
                    },
                    Effect::GainLife { who: Selector::You, amount: Value::Const(2) },
                ]),
                ..Default::default()
            },
            crate::card::LoyaltyAbility {
                loyalty_cost: -2,
                effect: Effect::Seq(vec![
                    Effect::Discard {
                        who: Selector::Player(PlayerRef::EachOpponent),
                        amount: Value::ONE,
                        random: false,
                    },
                    draw(1),
                ]),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Borderland Explorer — {1}{G} 3/1 that offers everyone a rummage into a
/// basic land.
pub fn borderland_explorer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::EachPlayerMayDiscardThenTutorBasic)],
        ..creature(
            "Borderland Explorer",
            cost(&[generic(1), g()]),
            vec![CreatureType::Elf, CreatureType::Scout],
            3,
            1,
        )
    }
}

/// Spire Phantasm — {2}{U}{U} 3/2 flier that draws if its draft-time guess at
/// the next pick out of its own pack was right (noted as a 1).
pub fn spire_phantasm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::If {
            cond: Predicate::ValueAtLeast(
                Value::DraftNoteNumber { agg: DraftNoteAgg::Max },
                Value::ONE,
            ),
            then: Box::new(draw(1)),
            else_: Box::new(Effect::Noop),
        })],
        ..creature(
            "Spire Phantasm",
            cost(&[generic(2), u(), u()]),
            vec![CreatureType::Gargoyle, CreatureType::Illusion],
            3,
            2,
        )
    }
}

/// Animus of Predation — {4}{G} 4/4 that wears the keywords of every card it
/// removed from the draft (CR 905.2b notes taken by `PickAction::Remove`).
pub fn animus_of_predation() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "This creature has each keyword ability noted for cards named \
                          Animus of Predation.",
            effect: StaticEffect::SelfHasDraftNotedKeywords,
        }],
        ..creature(
            "Animus of Predation",
            cost(&[generic(4), g()]),
            vec![CreatureType::Avatar],
            4,
            4,
        )
    }
}

/// Paliano Vanguard — {1}{W} 2/2; other creatures of a creature type it noted
/// during the draft get +1/+1.
pub fn paliano_vanguard() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "Other creatures you control of a type noted for cards named \
                          Paliano Vanguard get +1/+1.",
            effect: StaticEffect::AnthemForFilter {
                filter: R::OtherThanSource
                    .and(R::Creature)
                    .and(R::HasDraftNotedCreatureTypeOfSource),
                power: 1,
                toughness: 1,
                keywords: vec![],
                opponents: false,
                all_players: false,
                only_your_turn: false,
                scale_by_counters_on_self: None,
            },
        }],
        ..creature(
            "Paliano Vanguard",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Cards this seat exiled before the game with cards sharing the source's
/// name (`GameState::seat_draft_exile` notes them under that name).
fn draft_exiled(filter: R) -> Selector {
    Selector::CardsInZone {
        who: PlayerRef::You,
        zone: crate::card::Zone::Exile,
        filter: R::NameNotedForSource.and(filter),
    }
}

/// Arcane Savant — {3}{U}{U} 3/3; its ETB copies an instant or sorcery it
/// exiled before the game and lets you cast the copy for free.
pub fn arcane_savant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::CastWithoutPayingImmediate {
            what: draft_exiled(
                R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)),
            ),
            source_zone: crate::card::Zone::Exile,
            exile_after: false,
            copy: true,
            reduce_generic: 0,
            pay_own_cost: false,
        })],
        ..creature(
            "Arcane Savant",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            3,
            3,
        )
    }
}

/// Caller of the Untamed — {3}{G} 2/4; {X}, {T} mints a token copy of a
/// creature it exiled before the game whose mana value is X.
pub fn caller_of_the_untamed() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[x()]),
            tap_cost: true,
            effect: token_copy_of(
                PlayerRef::You,
                Value::ONE,
                draft_exiled(R::Creature.and(R::ManaValueExactlyXFromCost)),
            ),
            ..Default::default()
        }],
        ..creature(
            "Caller of the Untamed",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            2,
            4,
        )
    }
}

/// Volatile Chimera — {2}{R} 3/2; {1}{R} turns it into a random creature it
/// exiled before the game, keeping the ability so it can shift again.
pub fn volatile_chimera() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), r()]),
            effect: Effect::BecomeCopyOf {
                what: Selector::This,
                source: Selector::RandomOf(std::sync::Arc::new(draft_exiled(R::Creature))),
                extra_creature_types: vec![],
                keep_own_triggered: false,
                keep_own_activated: true,
                keep_name: false,
            },
            ..Default::default()
        }],
        ..creature(
            "Volatile Chimera",
            cost(&[generic(2), r()]),
            vec![CreatureType::Elemental, CreatureType::Chimera],
            3,
            2,
        )
    }
}

/// Expropriate — {7}{U}{U} council's dilemma: extra turns per "time" vote,
/// and a permanent owned by each "money" voter.
pub fn expropriate() -> CardDefinition {
    CardDefinition {
        name: "Expropriate",
        cost: cost(&[generic(7), u(), u()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            Effect::Vote {
                options: vec![
                    VoteOption::new(
                        "Time",
                        Effect::TakeExtraTurn { who: PlayerRef::You, count: Value::ONE },
                    ),
                    VoteOption::new(
                        "Money",
                        Effect::ChooseOneAmong {
                            what: Selector::OwnedBy {
                                who: PlayerRef::CurrentVoter,
                                filter: R::Any,
                            },
                            chooser: PlayerRef::You,
                            chosen: Box::new(Effect::GainControl {
                                what: Selector::SeparatedPile { chosen: true },
                                to: Some(PlayerRef::You),
                                duration: Duration::Permanent,
                            }),
                            other: Box::new(Effect::Noop),
                        },
                    ),
                ],
                tally: VoteTally::PerVote,
            },
            Effect::ExileResolvingSpell,
        ]),
        ..Default::default()
    }
}

/// Selvala's Stampede — {4}{G}{G} council's dilemma: dig out a creature per
/// "wild" vote, drop a permanent from hand per "free" vote.
pub fn selvalas_stampede() -> CardDefinition {
    CardDefinition {
        name: "Selvala's Stampede",
        cost: cost(&[generic(4), g(), g()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::Vote {
            options: vec![
                VoteOption::new(
                    "Wild",
                    Effect::RevealUntilMatchingToBattlefield {
                        filter: R::Creature,
                        count: Value::XFromCost,
                        rest_bottom: false,
                        any_number: false,
                    },
                ),
                VoteOption::new(
                    "Free",
                    Effect::PutFromHandOntoBattlefield {
                        who: PlayerRef::You,
                        filter: R::Permanent,
                        count: Value::XFromCost,
                        tapped: false,
                        haste: false,
                        sacrifice_eot: false,
                        return_eot: false,
                        then: None,
                    },
                ),
            ],
            // One dig for all the wild votes, one shuffle, then the free ones (its ruling).
            tally: VoteTally::EachOnceForX,
        },
        ..Default::default()
    }
}

// ── Conspiracies & Spy Kit ────────────────────────────────────────────────

fn conspiracy(name: &'static str) -> CardDefinition {
    CardDefinition { name, card_types: vec![CardType::Conspiracy], ..Default::default() }
}

/// Echoing Boon — hidden agenda; your instants and sorceries aimed at a
/// creature with the chosen name get copied.
pub fn echoing_boon() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCardType(CardType::Instant)
                        .or(R::HasCardType(CardType::Sorcery))
                        .and(R::SpellTargetsMatching(std::sync::Arc::new(
                            R::Creature.and(R::ControlledByYou).and(R::NamedBySource),
                        ))),
                },
            ),
            effect: Effect::MayDo {
                description: "Copy that spell?".to_string(),
                body: Box::new(Effect::CopySpellMayChooseTargets {
                    what: Selector::TriggerSource,
                    count: Value::ONE,
                }),
            },
        }],
        ..conspiracy("Echoing Boon")
    }
}

/// Emissary's Ploy — creature spells at the chosen mana value cast off any
/// color. The 1/2/3 pick lands on the conspiracy's `chosen_number`.
pub fn emissarys_ploy() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "You may spend mana as though it were mana of any color to cast \
                          creature spells with mana value equal to the chosen number.",
            effect: StaticEffect::MaySpendManaAsAnyColorForCreaturesWithChosenMv,
        }],
        ..conspiracy("Emissary's Ploy")
    }
}

/// Summoner's Bond — double agenda; casting one named creature tutors the
/// other.
pub fn summoners_bond() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature.and(R::NamedByEitherAgendaOfSource),
                },
            ),
            effect: Effect::SearchForOtherChosenName,
        }],
        ..conspiracy("Summoner's Bond")
    }
}

/// Sovereign's Realm — no basics in your deck and a five-card grip, but your
/// basics tap for anything and you can pull more out of thin air.
pub fn sovereigns_realm() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            exile_from_hand_cost: Some(R::Any),
            from_command_zone: true,
            effect: Effect::BasicLandFromOutsideGameToHand,
            ..Default::default()
        }],
        static_abilities: vec![
            StaticAbility {
                description: "Your starting deck can't have basic land cards.",
                effect: StaticEffect::StartingDeckCantHaveBasicLands,
            },
            StaticAbility {
                description: "Your starting hand size is five.",
                effect: StaticEffect::StartingHandSizeReduced(2),
            },
            StaticAbility {
                description: "Basic lands you control have \"{T}: Add one mana of any color.\"",
                effect: StaticEffect::GrantActivatedAbility {
                    applies_to: Selector::EachPermanent(R::IsBasicLand.and(R::ControlledByYou)),
                    ability: ActivatedAbility {
                        tap_cost: true,
                        effect: Effect::AddMana {
                            who: PlayerRef::You,
                            pool: ManaPayload::AnyColors(Value::ONE),
                        },
                        ..Default::default()
                    },
                    condition: None,
                },
            },
        ],
        ..conspiracy("Sovereign's Realm")
    }
}

/// Spy Kit — the equipped creature answers to every nonlegendary creature
/// card's name.
pub fn spy_kit() -> CardDefinition {
    CardDefinition {
        name: "Spy Kit",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus { power: 1, toughness: 1, ..Default::default() }),
        static_abilities: vec![StaticAbility {
            description: "Equipped creature has all names of nonlegendary creature cards in \
                          addition to its name.",
            effect: StaticEffect::GrantsAllNonlegendaryCreatureNames,
        }],
        ..Default::default()
    }
}
