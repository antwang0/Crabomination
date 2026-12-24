//! The last Commander-legal cards the catalog lacked, each waiting on a
//! primitive of its own: a graveyard card an opponent picks for you, a second
//! spell, a mirror on every death, combat damage dealt elsewhere. At the end,
//! plain cards a name search had long counted as there (Jump, Exile).
//! Tests in `tests/recent_b/cmdr_dec23_e.rs`.

use super::cmdr_kit::{
    act, arc, aura, card, color, combat_ends, counters_on, creature, dmg, each, filtered, control, gain, grant_eot,
    grow, kind, lose, may, n, named, on, on_self, player, pump, put, sac_act, self_if, seq, shed, stat,
    subject, tap_act, tgt, to_hand, token, untap, upkeep, when, your_turn, yours,
};
use crate::card::{
    ActivatedAbility, Adventure, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    CumulativeUpkeepCost, EnchantmentSubtype, EnterMode, EquipBonus, EventKind, EventScope, Keyword, LandType,
    LoyaltyAbility, MayPlayDuration, PlaneswalkerSubtype, SelectionRequirement as R, Subtypes, Supertype,
    TriggeredAbility, Zone,
};
use crate::effect::shortcut::{
    blocks, cast_in_steps, draw, etb, on_attack, on_dies, on_target_opponent, on_unblocked, partner_with_search,
    target_any,
};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, ExtraManaKind, KeywordAct, ManaPayload, PlayerRef, Predicate, Selector,
    StaticEffect, Value, ZoneDest, ZoneRef,
};
use crate::game::types::TurnStep;
use crate::mana::{
    Color, ManaCost, SpendRestriction, b, cost, g, generic, hybrid, r, u, w, x,
};

/// "You may play [those cards] [until]."
fn may_play(what: Selector, duration: MayPlayDuration) -> Effect {
    Effect::GrantMayPlay {
        what,
        duration,
        to_owner: false,
        exile_after: false,
        pay_own_cost: true,
        any_color: false,
    }
}

fn exiled_now(filter: R) -> Selector {
    Selector::ExiledThisResolution { filter }
}

fn cumulative(mana: ManaCost) -> Keyword {
    Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(mana))
}

/// "Target opponent chooses a card in your graveyard. You may pay [mana]. If you do, repeat this process … Then put
/// the last chosen card into your hand."
fn lore(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(
        name,
        mana.clone(),
        CardType::Sorcery,
        Effect::LoreChain {
            who: tgt(R::OpponentPlayer),
            cost: mana,
        },
    )
}

/// Premature Burial — {1}{B}. Destroy target nonblack creature that entered since your last turn ended.
pub fn premature_burial() -> CardDefinition {
    card(
        "Premature Burial",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: tgt(R::Creature
                .and(R::Not(arc(color(Color::Black))))
                .and(R::EnteredSinceYourLastTurn)),
        },
    )
}

/// Second Guess — {1}{U}. Counter target spell that's the second spell cast this turn.
pub fn second_guess() -> CardDefinition {
    card(
        "Second Guess",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::CounterSpell {
            what: tgt(R::IsSpellOnStack.and(R::SecondSpellCastThisTurn)),
        },
    )
}

/// Glass Asp — {1}{G}{G} 2/1. Whenever this creature deals combat damage to a player, that player loses 2 life at
/// the beginning of their next draw step unless they pay {2} before that step. (Asked as the step begins, as Nafs
/// Asp's is.)
pub fn glass_asp() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::DealsCombatDamageToPlayer,
            Effect::DelayUntilWithCapture {
                kind: DelayedTriggerKind::TargetsNextDrawStep,
                capture: player(PlayerRef::DefendingPlayer),
                body: Box::new(Effect::MayPayBy {
                    who: PlayerRef::Target(0),
                    description: "Pay {2} rather than lose 2 life?".into(),
                    mana_cost: cost(&[generic(2)]),
                    body: Box::new(Effect::Noop),
                    else_: Some(Box::new(lose(player(PlayerRef::Target(0)), 2))),
                }),
            },
        )],
        ..creature("Glass Asp", cost(&[generic(1), g(), g()]), vec![CreatureType::Snake], 2, 1)
    }
}

/// Dread Wight — {3}{B}{B} 3/4. At end of combat, put a paralyzation counter on each creature blocking or blocked by
/// this creature and tap those creatures. Each of those creatures doesn't untap during its controller's untap step
/// for as long as it has a paralyzation counter on it. Each of those creatures gains "{4}: Remove a paralyzation
/// counter from this creature."
pub fn dread_wight() -> CardDefinition {
    let fought = || each(R::Creature.and(R::InCombatWithSource));
    CardDefinition {
        triggered_abilities: vec![combat_ends(seq(vec![
            put(fought(), CounterType::Paralyzation, 1),
            Effect::GrantKeyword {
                what: fought(),
                keyword: Keyword::DoesntUntapWhileCounter(CounterType::Paralyzation),
                duration: Duration::Permanent,
            },
            Effect::GainActivatedAbility {
                what: fought(),
                ability: Box::new(act(
                    cost(&[generic(4)]),
                    shed(Selector::This, CounterType::Paralyzation, 1),
                )),
                duration: Duration::Permanent,
            },
            Effect::Tap { what: fought() },
        ]))],
        ..creature("Dread Wight", cost(&[generic(3), b(), b()]), vec![CreatureType::Zombie], 3, 4)
    }
}

/// Forgotten Lore — {G}. Target opponent chooses a card in your graveyard. You may pay {G}. If you do, repeat this
/// process except that opponent can't choose a card already chosen for Forgotten Lore. Then put the last chosen card
/// into your hand.
pub fn forgotten_lore() -> CardDefinition {
    lore("Forgotten Lore", cost(&[g()]))
}

/// Shrouded Lore — {B}. Target opponent chooses a card in your graveyard. You may pay {B}. If you do, repeat this
/// process except that opponent can't choose a card already chosen for Shrouded Lore. Then put the last chosen card
/// into your hand.
pub fn shrouded_lore() -> CardDefinition {
    lore("Shrouded Lore", cost(&[b()]))
}

/// Fossil Find — {R/G}. Return a card at random from your graveyard to your hand, then reorder your graveyard as you
/// choose.
pub fn fossil_find() -> CardDefinition {
    card(
        "Fossil Find",
        cost(&[hybrid(Color::Red, Color::Green)]),
        CardType::Sorcery,
        seq(vec![
            Effect::ReturnRandomFromGraveyard {
                who: PlayerRef::You,
                filter: R::Any,
                count: Value::ONE,
            },
            Effect::ReorderGraveyard,
        ]),
    )
}

/// Kjeldoran Royal Guard — {3}{W}{W} 2/5. {T}: All combat damage that would be dealt to you by unblocked creatures
/// this turn is dealt to this creature instead.
pub fn kjeldoran_royal_guard() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), Effect::RedirectUnblockedCombatDamageToSource)],
        ..creature(
            "Kjeldoran Royal Guard",
            cost(&[generic(3), w(), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            5,
        )
    }
}

/// Skizzik Surger — {4}{R}{R} 6/4. Haste / Echo—Sacrifice two lands.
pub fn skizzik_surger() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Haste,
            Keyword::EchoSacrifice {
                filter: arc(R::Land),
                count: 2,
            },
        ],
        ..creature(
            "Skizzik Surger",
            cost(&[generic(4), r(), r()]),
            vec![CreatureType::Elemental],
            6,
            4,
        )
    }
}

/// Void Maw — {4}{B}{B} 4/5. Trample / If another creature would die, exile it instead. / Put a card exiled with this
/// creature into its owner's graveyard: This creature gets +2/+2 until end of turn.
pub fn void_maw() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        static_abilities: vec![stat(
            "If another creature would die, exile it instead.",
            StaticEffect::ExileOtherDyingCreaturesWithThis,
        )],
        activated_abilities: vec![ActivatedAbility {
            exiled_with_self_to_graveyard_cost: Some(R::Any),
            ..act(cost(&[]), pump(Selector::This, 2, 2))
        }],
        ..creature("Void Maw", cost(&[generic(4), b(), b()]), vec![CreatureType::Horror], 4, 5)
    }
}

/// Hibernation's End — {4}{G}. Cumulative upkeep {1} / Whenever you pay this enchantment's cumulative upkeep, you may
/// search your library for a creature card with mana value equal to the number of age counters on this enchantment,
/// put it onto the battlefield, then shuffle.
pub fn hibernations_end() -> CardDefinition {
    CardDefinition {
        keywords: vec![cumulative(cost(&[generic(1)]))],
        triggered_abilities: vec![filtered(
            on(
                EventKind::Performed(KeywordAct::CumulativeUpkeepPaid),
                EventScope::YourControl,
                may(
                    "Search for a creature card?",
                    Effect::Search {
                        who: PlayerRef::You,
                        filter: R::Creature.and(R::ManaValueEqualsSourceCounters(CounterType::Age)),
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::You,
                            tapped: false,
                        },
                    },
                ),
            ),
            subject(R::IsSource),
        )],
        ..card(
            "Hibernation's End",
            cost(&[generic(4), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Sages of the Anima — {3}{G}{U} 3/4. If you would draw a card, instead reveal the top three cards of your library.
/// Put all creature cards revealed this way into your hand and the rest on the bottom of your library in any order.
pub fn sages_of_the_anima() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "If you would draw a card, instead reveal the top three cards of your library. Put all creature cards \
             revealed this way into your hand and the rest on the bottom of your library in any order.",
            StaticEffect::ReplaceDrawWithRevealedCreatures { count: 3 },
        )],
        ..creature(
            "Sages of the Anima",
            cost(&[generic(3), g(), u()]),
            vec![CreatureType::Elf, CreatureType::Wizard],
            3,
            4,
        )
    }
}

/// Gloom Surgeon — {1}{B} 2/1. If combat damage would be dealt to this creature, prevent that damage and exile that
/// many cards from the top of your library.
pub fn gloom_surgeon() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "If combat damage would be dealt to this creature, prevent that damage and exile that many cards from the \
             top of your library.",
            StaticEffect::PreventCombatDamageToSelfExilingLibrary,
        )],
        ..creature("Gloom Surgeon", cost(&[generic(1), b()]), vec![CreatureType::Spirit], 2, 1)
    }
}

/// War Historian — {2}{G} 3/3. Reach / This creature has indestructible as long as it attacked a battle this turn.
pub fn war_historian() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        static_abilities: vec![stat(
            "This creature has indestructible as long as it attacked a battle this turn.",
            self_if(
                Predicate::SourceAttackedBattleThisTurn,
                0,
                0,
                vec![Keyword::Indestructible],
            ),
        )],
        ..creature(
            "War Historian",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Monk],
            3,
            3,
        )
    }
}

/// Eelectrocute — {1}{R}. Eelectrocute deals 2 damage to any target. / You may cast this card from your graveyard as
/// long as you've rolled a 6 this turn. If you cast it this way and it would be put into your graveyard, exile it
/// instead.
pub fn eelectrocute() -> CardDefinition {
    let mana = cost(&[generic(1), r()]);
    CardDefinition {
        keywords: vec![Keyword::Flashback(mana.clone())],
        flashback_condition: Some(Predicate::ValueAtLeast(
            Value::PlayersWhoRolledThisTurn(PlayerRef::You, 6),
            Value::ONE,
        )),
        ..card("Eelectrocute", mana, CardType::Instant, dmg(target_any(), n(2)))
    }
}

/// Diseased Vermin — {2}{B} 1/1. Whenever this creature deals combat damage to a player, put an infection counter on
/// it. / At the beginning of your upkeep, this creature deals X damage to target opponent previously dealt damage by
/// it, where X is the number of infection counters on it.
pub fn diseased_vermin() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on_self(
                EventKind::DealsCombatDamageToPlayer,
                put(Selector::This, CounterType::Infection, 1),
            ),
            upkeep(dmg(
                tgt(R::OpponentPlayer.and(R::PlayerDamagedBySourceThisGame)),
                counters_on(Selector::This, CounterType::Infection),
            )),
        ],
        ..creature("Diseased Vermin", cost(&[generic(2), b()]), vec![CreatureType::Rat], 1, 1)
    }
}

/// Descent into Madness — {3}{B}{B}. At the beginning of your upkeep, put a despair counter on this enchantment, then
/// each player exiles X permanents they control and/or cards from their hand, where X is the number of despair
/// counters on this enchantment.
pub fn descent_into_madness() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(seq(vec![
            put(Selector::This, CounterType::Despair, 1),
            Effect::EachPlayerExilesPermanentsOrHand {
                count: counters_on(Selector::This, CounterType::Despair),
            },
        ]))],
        ..card(
            "Descent into Madness",
            cost(&[generic(3), b(), b()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Call to the Void — {4}{B}. Each player secretly chooses a creature they control and a creature they don't control.
/// Then those choices are revealed. Destroy each creature chosen this way.
pub fn call_to_the_void() -> CardDefinition {
    card(
        "Call to the Void",
        cost(&[generic(4), b()]),
        CardType::Sorcery,
        Effect::EachPlayerSecretlyDooms,
    )
}

/// March of Burgeoning Life — {X}{G}. As an additional cost to cast this spell, you may exile any number of green
/// cards from your hand. This spell costs {2} less to cast for each card exiled this way. / Choose target creature
/// with mana value less than X. Search your library for a creature card with the same name as that creature, put it
/// onto the battlefield tapped, then shuffle.
pub fn march_of_burgeoning_life() -> CardDefinition {
    let smaller = R::Creature
        .and(R::ManaValueAtMostXFromCost)
        .and(R::Not(arc(R::ManaValueExactlyXFromCost)));
    CardDefinition {
        static_abilities: vec![stat(
            "As an additional cost to cast this spell, you may exile any number of green cards from your hand. This \
             spell costs {2} less to cast for each card exiled this way.",
            StaticEffect::ExileFromHandCostReduction {
                per: 2,
                filter: color(Color::Green),
            },
        )],
        ..card(
            "March of Burgeoning Life",
            cost(&[x(), g()]),
            CardType::Instant,
            // The count names the target, so the slot is declared (CR 601.2c).
            Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::Creature.and(R::SameNameAsTarget),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: true,
                },
                count: Value::CountOf(arc(tgt(smaller))),
            },
        )
    }
}

/// Flameskull — {1}{R}{R} 3/1. Flying / This creature can't block. / Rejuvenation — When this creature dies, exile
/// it. If you do, exile the top card of your library. Until the end of your next turn, you may play one of those
/// cards.
pub fn flameskull() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CantBlock],
        triggered_abilities: vec![on_dies(seq(vec![
            Effect::Exile { what: Selector::This },
            when(
                Predicate::SelectorExists(exiled_now(R::Any)),
                seq(vec![
                    Effect::Exile {
                        what: Selector::TopOfLibrary {
                            who: PlayerRef::You,
                            count: Value::ONE,
                        },
                    },
                    may_play(exiled_now(R::Any), MayPlayDuration::EndOfControllersNextTurn),
                    Effect::OneCastAmongGranted {
                        what: exiled_now(R::Any),
                    },
                ]),
            ),
        ]))],
        ..creature(
            "Flameskull",
            cost(&[generic(1), r(), r()]),
            vec![CreatureType::Skeleton],
            3,
            1,
        )
    }
}

/// Grinning Totem — {4}. {2}, {T}, Sacrifice this artifact: Search target opponent's library for a card and exile it.
/// Then that player shuffles. Until the beginning of your next upkeep, you may play that card. At the beginning of
/// your next upkeep, if you haven't played it, put it into its owner's graveyard.
pub fn grinning_totem() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..sac_act(
                cost(&[generic(2)]),
                seq(vec![
                    on_target_opponent(Effect::SearchPickedBy {
                        who: PlayerRef::Target(0),
                        picker: PlayerRef::You,
                        filter: R::Any,
                        to: ZoneDest::Exile,
                    }),
                    may_play(
                        exiled_now(R::Any),
                        MayPlayDuration::UntilSeatsNextTurn { seat: 0 },
                    ),
                    Effect::DelayUntilWithCapture {
                        kind: DelayedTriggerKind::YourNextUpkeep,
                        capture: exiled_now(R::Any),
                        body: Box::new(Effect::Move {
                            what: Selector::TargetFiltered {
                                slot: 0,
                                filter: R::InExile,
                            },
                            to: ZoneDest::Graveyard,
                        }),
                    },
                ]),
            )
        }],
        ..card("Grinning Totem", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Roiling Horror — {3}{B}{B} */*. Roiling Horror's power and toughness are each equal to your life total minus the
/// life total of an opponent with the most life. / Suspend X—{X}{B}{B}{B}. X can't be 0. / Whenever a time counter is
/// removed from this card while it's exiled, target player loses 1 life and you gain 1 life.
pub fn roiling_horror() -> CardDefinition {
    let lead = || {
        Value::Diff(
            arc(Value::LifeOf(PlayerRef::You)),
            arc(Value::LifeOf(PlayerRef::HighestLifeOpponent)),
        )
    };
    let mut ebb = on_self(
        EventKind::CounterRemoved(CounterType::Time),
        seq(vec![lose(tgt(R::Player), 1), gain(1)]),
    );
    ebb.event = ebb.event.while_suspended();
    CardDefinition {
        keywords: vec![Keyword::Suspend(0, cost(&[x(), b(), b(), b()]))],
        static_abilities: vec![stat(
            "Roiling Horror's power and toughness are each equal to your life total minus the life total of an \
             opponent with the most life.",
            StaticEffect::SelfBasePtFromValue {
                power: lead(),
                toughness: lead(),
            },
        )],
        triggered_abilities: vec![ebb],
        ..creature(
            "Roiling Horror",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Horror],
            0,
            0,
        )
    }
}

/// Shorecrasher Elemental — {U}{U}{U} 3/3. {U}: Exile this creature, then return it to the battlefield face down under
/// its owner's control. / {1}: This creature gets +1/-1 or -1/+1 until end of turn. / Megamorph {4}{U}
pub fn shorecrasher_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Megamorph(cost(&[generic(4), u()]))],
        activated_abilities: vec![
            act(
                cost(&[u()]),
                seq(vec![
                    Effect::Exile { what: Selector::This },
                    Effect::PutFaceDownOntoBattlefield {
                        what: exiled_now(R::Any),
                        owners: true,
                    },
                ]),
            ),
            act(
                cost(&[generic(1)]),
                Effect::ChooseMode(vec![pump(Selector::This, 1, -1), pump(Selector::This, -1, 1)]),
            ),
        ],
        ..creature(
            "Shorecrasher Elemental",
            cost(&[u(), u(), u()]),
            vec![CreatureType::Elemental],
            3,
            3,
        )
    }
}

/// Mercenaries — {3}{W} 3/3. {3}: The next time this creature would deal damage to you this turn, prevent that damage.
/// Any player may activate this ability.
pub fn mercenaries() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            any_player: true,
            ..act(
                cost(&[generic(3)]),
                Effect::PreventNextDamageFromChosenSource {
                    filter: R::IsSource,
                    reflect: false,
                    to: None,
                    gain_life: false,
                    redirect_to: None,
                    whole_turn: false,
                    exile_top_per_prevented: false,
                },
            )
        }],
        ..creature(
            "Mercenaries",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Mercenary],
            3,
            3,
        )
    }
}

/// Quenchable Fire — {3}{R}. Quenchable Fire deals 3 damage to target player or planeswalker. It deals an additional 3
/// damage to that player or planeswalker at the beginning of your next upkeep step unless that player or that
/// planeswalker's controller pays {U} before that step. (Asked as the step begins.)
pub fn quenchable_fire() -> CardDefinition {
    card(
        "Quenchable Fire",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        seq(vec![
            dmg(tgt(R::Player.or(R::Planeswalker)), n(3)),
            Effect::DelayUntilWithCapture {
                kind: DelayedTriggerKind::YourNextUpkeep,
                capture: Selector::Target(0),
                body: Box::new(Effect::MayPayBy {
                    who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                    description: "Pay {U} to quench the fire?".into(),
                    mana_cost: cost(&[u()]),
                    body: Box::new(Effect::Noop),
                    else_: Some(Box::new(dmg(Selector::Target(0), n(3)))),
                }),
            },
        ]),
    )
}

/// Melee — {4}{R}. Cast this spell only during combat on your turn before blockers are declared. / You choose which
/// creatures block this combat and how those creatures block. / Whenever a creature attacks and isn't blocked this
/// combat, untap it and remove it from combat.
pub fn melee() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(Predicate::All(vec![
            your_turn(),
            cast_in_steps(&[TurnStep::BeginCombat, TurnStep::DeclareAttackers]),
        ])),
        ..card(
            "Melee",
            cost(&[generic(4), r()]),
            CardType::Instant,
            seq(vec![
                Effect::ChooseBlocksThisCombat,
                Effect::GrantTriggeredAbility {
                    what: each(R::Creature),
                    trigger: Box::new(on_unblocked(seq(vec![
                        Effect::Untap {
                            what: Selector::This,
                            up_to: None,
                        },
                        Effect::RemoveFromCombat { what: Selector::This },
                    ]))),
                    duration: Duration::EndOfCombat,
                },
            ]),
        )
    }
}

/// Sarpadian Empires, Vol. VII — {3}. As this artifact enters, choose white Citizen, blue Camarid, black Thrull, red
/// Goblin, or green Saproling. / {3}, {T}: Create a 1/1 creature token of the chosen color and type.
pub fn sarpadian_empires_vol_vii() -> CardDefinition {
    let volume = |label: &'static str, name: &'static str, c: Color, t: CreatureType| EnterMode {
        label,
        static_abilities: vec![stat(
            "{3}, {T}: Create a 1/1 creature token of the chosen color and type.",
            StaticEffect::GrantActivatedAbility {
                applies_to: Selector::This,
                ability: tap_act(
                    cost(&[generic(3)]),
                    super::cmdr_kit::mint(Value::ONE, token(name, 1, 1, vec![c], vec![t])),
                ),
                condition: None,
            },
        )],
        ..Default::default()
    };
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Book],
            ..Default::default()
        },
        enter_modes: Some(vec![
            volume("White Citizen", "Citizen", Color::White, CreatureType::Citizen),
            volume("Blue Camarid", "Camarid", Color::Blue, CreatureType::Camarid),
            volume("Black Thrull", "Thrull", Color::Black, CreatureType::Thrull),
            volume("Red Goblin", "Goblin", Color::Red, CreatureType::Goblin),
            volume("Green Saproling", "Saproling", Color::Green, CreatureType::Saproling),
        ]),
        ..card(
            "Sarpadian Empires, Vol. VII",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Mangara's Tome — {5}. When this artifact enters, search your library for five cards, exile them in a face-down
/// pile, and shuffle that pile. Then shuffle your library. / {2}: The next time you would draw a card this turn,
/// instead put the top card of the exiled pile into its owner's hand.
pub fn mangaras_tome() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Book],
            ..Default::default()
        },
        triggered_abilities: vec![etb(Effect::Seq(vec![
                Effect::ExileFaceDown {
                    body: Box::new(Effect::SearchUpToN {
                        who: PlayerRef::You,
                        filter: R::Any,
                        to: ZoneDest::ExileWithSourceStamp,
                        count: Value::Const(5),
                    }),
                },
                Effect::ShuffleExiledPile,
            ]))],
        activated_abilities: vec![act(
            cost(&[generic(2)]),
            Effect::ReplaceYourNextDrawThisTurn {
                body: Box::new(Effect::Move {
                    what: Selector::Take {
                        inner: arc(Selector::CardExiledWithSource),
                        count: arc(Value::ONE),
                    },
                    to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                }),
            },
        )],
        ..card("Mangara's Tome", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}

/// Meeting of the Five — {3}{W}{U}{B}{R}{G}. Exile the top ten cards of your library. You may cast spells with exactly
/// three colors from among them this turn. Add {W}{W}{U}{U}{B}{B}{R}{R}{G}{G}. Spend this mana only to cast spells
/// with exactly three colors.
pub fn meeting_of_the_five() -> CardDefinition {
    card(
        "Meeting of the Five",
        cost(&[generic(3), w(), u(), b(), r(), g()]),
        CardType::Sorcery,
        seq(vec![
            Effect::Exile {
                what: Selector::TopOfLibrary {
                    who: PlayerRef::You,
                    count: n(10),
                },
            },
            may_play(exiled_now(R::ColorCount(3)), MayPlayDuration::EndOfThisTurn),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::Colors(Color::ALL.into_iter().flat_map(|c| [c, c]).collect())),
                    SpendRestriction::ThreeColorSpells,
                ),
            },
        ]),
    )
}

/// Fae of Wishes // Granted — {1}{U} 1/4. Flying / {1}{U}, Discard two cards: Return this creature to its owner's hand.
/// // Granted — {3}{U}. You may reveal a noncreature card you own from outside the game and put it into your hand.
pub fn fae_of_wishes() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 2)),
            ..act(cost(&[generic(1), u()]), to_hand(Selector::This))
        }],
        adventure: Some(Box::new(Adventure {
            name: "Granted",
            cost: cost(&[generic(3), u()]),
            card_types: vec![CardType::Sorcery],
            effect: Effect::WishToHand { filter: R::Noncreature },
        })),
        ..creature(
            "Fae of Wishes",
            cost(&[generic(1), u()]),
            vec![CreatureType::Faerie, CreatureType::Wizard],
            1,
            4,
        )
    }
}

/// False Orders — {R}. Cast this spell only during the declare blockers step. / Remove target creature defending
/// player controls from combat. Creatures it was blocking that had become blocked by only that creature this combat
/// become unblocked. You may have it block an attacking creature of your choice.
pub fn false_orders() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(Predicate::CurrentStepIs(TurnStep::DeclareBlockers)),
        ..card(
            "False Orders",
            cost(&[r()]),
            CardType::Instant,
            Effect::RemoveBlockerThenReblock {
                what: tgt(R::Creature.and(R::ControlledByDefendingPlayer)),
                may: true,
            },
        )
    }
}

/// Grimoire Thief — {U}{U} 2/2. Whenever this creature becomes tapped, exile the top three cards of target opponent's
/// library face down. / You may look at cards exiled with this creature. / {U}, Sacrifice this creature: Turn all
/// cards exiled with this creature face up. Counter all spells with those names.
pub fn grimoire_thief() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::Tapped,
            seq(vec![
                Effect::ExileTopOfLibrary {
                    who: tgt(R::OpponentPlayer),
                    amount: n(3),
                    link_to_source: true,
                    face_down: true,
                },
                Effect::LookAtFaceDown { what: Selector::CardExiledWithSource },
            ]),
        )],
        activated_abilities: vec![sac_act(
            cost(&[u()]),
            seq(vec![
                Effect::TurnExiledWithSourceFaceUp,
                Effect::CounterSpell {
                    what: Selector::EachMatching {
                        zone: ZoneRef::Stack,
                        filter: R::SameNameAsExiledWithSource,
                    },
                },
            ]),
        )],
        ..creature(
            "Grimoire Thief",
            cost(&[u(), u()]),
            vec![CreatureType::Merfolk, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Yixlid Jailer — {1}{B} 2/1. Cards in graveyards lose all abilities.
pub fn yixlid_jailer() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Cards in graveyards lose all abilities.",
            StaticEffect::GraveyardCardsLoseAbilities,
        )],
        ..creature(
            "Yixlid Jailer",
            cost(&[generic(1), b()]),
            vec![CreatureType::Zombie, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Dormant Gomazoa — {1}{U}{U} 5/5. Flying / This creature enters tapped. / This creature doesn't untap during your
/// untap step. / Whenever you become the target of a spell, you may untap this creature.
pub fn dormant_gomazoa() -> CardDefinition {
    let mut roused = on(
        EventKind::BecameTarget,
        EventScope::YouTargeted,
        may("Untap Dormant Gomazoa?", untap(Selector::This)),
    );
    roused.event.causer_filter = Some(R::IsSpellOnStack);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![
            stat("This creature enters tapped.", StaticEffect::EntersTapped { applies_to: Selector::This }),
            stat(
                "This creature doesn't untap during your untap step.",
                StaticEffect::PreventUntap {
                    applies_to: Selector::This,
                },
            ),
        ],
        triggered_abilities: vec![roused],
        ..creature(
            "Dormant Gomazoa",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Jellyfish],
            5,
            5,
        )
    }
}

/// "Spend this mana only to pay cumulative upkeep costs."
fn upkeep_mana(pool: ManaPayload) -> Effect {
    Effect::AddMana {
        who: PlayerRef::You,
        pool: ManaPayload::Restricted(Box::new(pool), SpendRestriction::CumulativeUpkeepOnly),
    }
}

/// Apple of Eden, Isu Relic — {4}. {T}, Pay 4 life, Sacrifice Apple of Eden: Look at target opponent's hand and exile
/// those cards face down. You may play those cards this turn, and mana of any type can be spent to cast them. Until
/// end of turn, whenever you play a land or cast a spell this way, its owner draws a card. At the beginning of the
/// next end step, return the exiled cards to their owner's hand. Activate only as a sorcery.
pub fn apple_of_eden_isu_relic() -> CardDefinition {
    let taken = || Selector::EachMatching {
        zone: ZoneRef::Exile,
        filter: R::ExiledWithSource,
    };
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            life_cost: 4,
            sorcery_speed: true,
            ..sac_act(
                cost(&[]),
                on_target_opponent(seq(vec![
                    Effect::ExileFaceDown {
                        body: Box::new(Effect::ExileLinked {
                            what: Selector::CardsInZone {
                                who: PlayerRef::Target(0),
                                zone: Zone::Hand,
                                filter: R::Any,
                            },
                        }),
                    },
                    Effect::GrantMayPlay {
                        what: taken(),
                        duration: MayPlayDuration::EndOfThisTurn,
                        to_owner: false,
                        exile_after: false,
                        pay_own_cost: true,
                        any_color: true,
                    },
                    Effect::WhenPlayedThisWayThisTurn {
                        what: taken(),
                        body: Box::new(Effect::Draw {
                            who: player(PlayerRef::OwnerOf(arc(Selector::TriggerSource))),
                            amount: Value::ONE,
                        }),
                    },
                    Effect::DelayUntil {
                        kind: DelayedTriggerKind::NextEndStep,
                        body: Box::new(Effect::Move {
                            what: taken(),
                            to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                        }),
                    },
                ])),
            )
        }],
        ..card(
            "Apple of Eden, Isu Relic",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Drain Power — {U}{U}. Target player activates a mana ability of each land they control. Then that player loses all
/// unspent mana and you add the mana lost this way.
pub fn drain_power() -> CardDefinition {
    card(
        "Drain Power",
        cost(&[u(), u()]),
        CardType::Sorcery,
        Effect::DrainPower { who: tgt(R::Player) },
    )
}

/// Adarkar Unicorn — {1}{W}{W} 2/2. {T}: Add {U} or {C}{U}. Spend this mana only to pay cumulative upkeep costs.
pub fn adarkar_unicorn() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(cost(&[]), upkeep_mana(ManaPayload::Colors(vec![Color::Blue]))),
            tap_act(
                cost(&[]),
                seq(vec![
                    upkeep_mana(ManaPayload::Colorless(Value::ONE)),
                    upkeep_mana(ManaPayload::Colors(vec![Color::Blue])),
                ]),
            ),
        ],
        ..creature(
            "Adarkar Unicorn",
            cost(&[generic(1), w(), w()]),
            vec![CreatureType::Unicorn],
            2,
            2,
        )
    }
}

/// Snowfall — {2}{U}. Cumulative upkeep {U} / Whenever an Island is tapped for mana, its controller may add an
/// additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only
/// to pay cumulative upkeep costs. (Added without asking: it can only be wasted.)
pub fn snowfall() -> CardDefinition {
    let snow = || R::HasSupertype(Supertype::Snow);
    let flurry = |description, filter: R, amount| {
        stat(
            description,
            StaticEffect::ExtraManaOnLandTap {
                enchanted_only: false,
                filter: R::HasLandType(LandType::Island).and(filter),
                extra: ExtraManaKind::Restricted(Color::Blue, amount, SpendRestriction::CumulativeUpkeepOnly),
                while_monarch: false,
            },
        )
    };
    CardDefinition {
        keywords: vec![cumulative(cost(&[u()]))],
        static_abilities: vec![
            flurry(
                "Whenever an Island is tapped for mana, its controller may add an additional {U}, spent only to pay \
                 cumulative upkeep costs.",
                R::Not(arc(snow())),
                1,
            ),
            flurry(
                "If that Island is snow, its controller may add an additional {U}{U} instead.",
                snow(),
                2,
            ),
        ],
        ..card("Snowfall", cost(&[generic(2), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Evershrike — {3}{W/B}{W/B} 2/2. Flying / This creature gets +2/+2 for each Aura attached to it. / {X}{W/B}{W/B}:
/// Return this card from your graveyard to the battlefield. You may put an Aura card with mana value X or less from
/// your hand onto the battlefield attached to it. If you don't, exile this creature.
pub fn evershrike() -> CardDefinition {
    let wb = || hybrid(Color::White, Color::Black);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "This creature gets +2/+2 for each Aura attached to it.",
            StaticEffect::PumpSelfByValue {
                amount: Value::CountOf(arc(Selector::MatchingAmong {
                    inner: arc(Selector::AttachedToMe(arc(Selector::This))),
                    filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Aura),
                })),
                per_power: 2,
                per_toughness: 2,
            },
        )],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            ..act(
                cost(&[x(), wb(), wb()]),
                seq(vec![
                    Effect::ReturnSelf,
                    Effect::PutAuraFromHandAttachedTo {
                        host: Selector::This,
                        max_mv: Some(Value::XFromCost),
                        else_: Some(Box::new(Effect::Exile { what: Selector::This })),
                    },
                ]),
            )
        }],
        ..creature(
            "Evershrike",
            cost(&[generic(3), wb(), wb()]),
            vec![CreatureType::Elemental, CreatureType::Spirit],
            2,
            2,
        )
    }
}

/// Captured by the Consulate — {3}{W}. Enchant creature you don't control / Enchanted creature can't attack. /
/// Whenever an opponent casts a spell, if it has a single target, change the target to enchanted creature if able.
pub fn captured_by_the_consulate() -> CardDefinition {
    let aimed = || Predicate::EntityMatches {
        what: Selector::TriggerSource,
        filter: R::SpellWithSingleTarget,
    };
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::OpponentControl,
                when(
                    aimed(),
                    Effect::RedirectSpellTargetToHost {
                        what: Selector::TriggerSource,
                    },
                ),
            ),
            aimed(),
        )],
        ..aura(
            "Captured by the Consulate",
            cost(&[generic(3), w()]),
            R::Creature.and(R::Not(arc(R::ControlledByYou))),
            EquipBonus {
                keywords: vec![Keyword::CantAttack],
                ..Default::default()
            },
        )
    }
}

/// Long List of the Ents — {G}. I, II, III, IV, V, VI — Note a creature type that hasn't been noted for this Saga.
/// When you next cast a creature spell of that type this turn, that creature enters with an additional +1/+1 counter
/// on it.
pub fn long_list_of_the_ents() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Saga],
            ..Default::default()
        },
        saga_chapters: (1..=6).map(|i| (i, Effect::NoteTypeForNextSpell)).collect(),
        ..card(
            "Long List of the Ents",
            cost(&[g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Tezzeret, Cruel Machinist — {4}{U}{U}, loyalty 4. +1: Draw a card. / 0: Until your next turn, target artifact you
/// control becomes a 5/5 creature in addition to its other types. / −7: Put any number of cards from your hand onto
/// the battlefield face down. They're 5/5 artifact creatures.
pub fn tezzeret_cruel_machinist() -> CardDefinition {
    walker(
        "Tezzeret, Cruel Machinist",
        cost(&[generic(4), u(), u()]),
        PlaneswalkerSubtype::Tezzeret,
        4,
        vec![
            (1, draw(1)),
            (
                0,
                Effect::BecomeCreature {
                    what: tgt(yours(R::Artifact)),
                    power: n(5),
                    toughness: n(5),
                    creature_types: vec![],
                    keywords: vec![],
                    duration: Duration::UntilNextTurn,
                },
            ),
            (-7, Effect::PutHandFaceDownAsConstructs),
        ],
    )
}

/// "If you control [creatures/artifacts] named A and B, … instead."
fn completes_the_set(of: R, a: &str, c: &str) -> Predicate {
    Predicate::All(vec![control(of.clone().and(named(a))), control(of.and(named(c)))])
}

fn artifact_creature(name: &'static str, mana: ManaCost, t: CreatureType, power: i32, toughness: i32) -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature(name, mana, vec![t], power, toughness)
    }
}

/// "Partner with [name]" and its search (CR 702.124j).
fn partner_with(name: &'static str) -> (Keyword, TriggeredAbility) {
    (Keyword::PartnerWith(name.into()), partner_with_search(name))
}

/// Tower Worker — {3} 1/3. Reach / {T}: Add {C}. If you control creatures named Mine Worker and Power Plant Worker,
/// add {C}{C}{C} instead.
pub fn tower_worker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colorless(Value::IfPred {
                    pred: Box::new(completes_the_set(R::Creature, "Mine Worker", "Power Plant Worker")),
                    then: arc(n(3)),
                    else_: arc(n(1)),
                }),
            },
        )],
        ..artifact_creature("Tower Worker", cost(&[generic(3)]), CreatureType::AssemblyWorker, 1, 3)
    }
}

/// Power Plant Worker — {5} 4/4. {3}: This creature gets +2/+2 until end of turn. If you control creatures named Mine
/// Worker and Tower Worker, put two +1/+1 counters on this creature instead. Activate only once each turn.
pub fn power_plant_worker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..act(
                cost(&[generic(3)]),
                Effect::If {
                    cond: completes_the_set(R::Creature, "Mine Worker", "Tower Worker"),
                    then: Box::new(grow(Selector::This, 2)),
                    else_: Box::new(pump(Selector::This, 2, 2)),
                },
            )
        }],
        ..artifact_creature("Power Plant Worker", cost(&[generic(5)]), CreatureType::AssemblyWorker, 4, 4)
    }
}

/// Assembly-Worker — {3} 2/2. {T}: Target Assembly-Worker creature gets +1/+1 until end of turn.
pub fn assembly_worker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            pump(tgt(R::Creature.and(kind(CreatureType::AssemblyWorker))), 1, 1),
        )],
        ..artifact_creature("Assembly-Worker", cost(&[generic(3)]), CreatureType::AssemblyWorker, 2, 2)
    }
}

/// Crown of Empires — {2}. {3}, {T}: Tap target creature. Gain control of that creature instead if you control
/// artifacts named Scepter of Empires and Throne of Empires.
pub fn crown_of_empires() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(3)]),
            Effect::If {
                cond: completes_the_set(R::Artifact, "Scepter of Empires", "Throne of Empires"),
                then: Box::new(Effect::GainControl {
                    what: tgt(R::Creature),
                    to: None,
                    duration: Duration::Permanent,
                }),
                else_: Box::new(Effect::Tap { what: tgt(R::Creature) }),
            },
        )],
        ..card("Crown of Empires", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Stream of Life — {X}{G}. Target player gains X life.
pub fn stream_of_life() -> CardDefinition {
    card(
        "Stream of Life",
        cost(&[x(), g()]),
        CardType::Sorcery,
        Effect::GainLife {
            who: tgt(R::Player),
            amount: Value::XFromCost,
        },
    )
}

/// Exile — {2}{W}. Exile target nonwhite attacking creature. You gain life equal to its toughness.
pub fn exile() -> CardDefinition {
    card(
        "Exile",
        cost(&[generic(2), w()]),
        CardType::Instant,
        seq(vec![
            Effect::GainLife {
                who: Selector::You,
                amount: Value::ToughnessOf(arc(Selector::Target(0))),
            },
            Effect::Exile {
                what: tgt(R::Creature
                    .and(R::Not(arc(color(Color::White))))
                    .and(R::IsAttacking)),
            },
        ]),
    )
}

/// Jump — {U}. Target creature gains flying until end of turn.
pub fn jump() -> CardDefinition {
    card(
        "Jump",
        cost(&[u()]),
        CardType::Instant,
        grant_eot(tgt(R::Creature), Keyword::Flying),
    )
}

/// Lore Weaver — {3}{U} 2/2. Partner with Ley Weaver / {5}{U}{U}: Target player draws two cards.
pub fn lore_weaver() -> CardDefinition {
    let (keyword, search) = partner_with("Ley Weaver");
    CardDefinition {
        keywords: vec![keyword],
        triggered_abilities: vec![search],
        activated_abilities: vec![act(
            cost(&[generic(5), u(), u()]),
            Effect::Draw {
                who: tgt(R::Player),
                amount: n(2),
            },
        )],
        ..creature(
            "Lore Weaver",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Blaring Captain — {3}{B} 2/2. Partner with Blaring Recruiter / Whenever this creature attacks, attacking Warriors
/// get +1/+1 until end of turn.
pub fn blaring_captain() -> CardDefinition {
    let (keyword, search) = partner_with("Blaring Recruiter");
    CardDefinition {
        keywords: vec![keyword],
        triggered_abilities: vec![
            search,
            on_attack(pump(each(kind(CreatureType::Warrior).and(R::IsAttacking)), 1, 1)),
        ],
        ..creature(
            "Blaring Captain",
            cost(&[generic(3), b()]),
            vec![CreatureType::Azra, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Soulblade Corrupter — {4}{B} 3/3. Partner with Soulblade Renewer / Deathtouch / Whenever a creature with a +1/+1
/// counter on it attacks one of your opponents, that creature gains deathtouch until end of turn.
pub fn soulblade_corrupter() -> CardDefinition {
    let (keyword, search) = partner_with("Soulblade Renewer");
    CardDefinition {
        keywords: vec![Keyword::Deathtouch, keyword],
        triggered_abilities: vec![
            search,
            filtered(
                on(
                    EventKind::Attacks,
                    EventScope::AnyPlayer,
                    grant_eot(Selector::TriggerSource, Keyword::Deathtouch),
                ),
                subject(R::WithCounter(CounterType::PlusOnePlusOne).and(R::IsAttackingOpponentPlayer)),
            ),
        ],
        ..creature(
            "Soulblade Corrupter",
            cost(&[generic(4), b()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Bogbrew Witch — {3}{B} 1/3. {2}, {T}: Search your library for a card named Festering Newt or Bubbling Cauldron, put
/// it onto the battlefield tapped, then shuffle.
pub fn bogbrew_witch() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(2)]),
            Effect::Search {
                who: PlayerRef::You,
                filter: named("Festering Newt").or(named("Bubbling Cauldron")),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: true,
                },
            },
        )],
        ..creature(
            "Bogbrew Witch",
            cost(&[generic(3), b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            3,
        )
    }
}

/// Ogre Warrior — {3}{R} 3/3.
pub fn ogre_warrior() -> CardDefinition {
    creature(
        "Ogre Warrior",
        cost(&[generic(3), r()]),
        vec![CreatureType::Ogre, CreatureType::Warrior],
        3,
        3,
    )
}

/// Giant Badger — {1}{G}{G} 2/2. Whenever this creature blocks, it gets +2/+2 until end of turn.
pub fn giant_badger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![blocks(pump(Selector::This, 2, 2))],
        ..creature("Giant Badger", cost(&[generic(1), g(), g()]), vec![CreatureType::Badger], 2, 2)
    }
}

fn walker(
    name: &'static str,
    mana: ManaCost,
    t: PlaneswalkerSubtype,
    base_loyalty: u32,
    abilities: Vec<(i32, Effect)>,
) -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![t],
            ..Default::default()
        },
        base_loyalty,
        loyalty_abilities: abilities
            .into_iter()
            .map(|(loyalty_cost, effect)| LoyaltyAbility {
                loyalty_cost,
                effect,
                ..Default::default()
            })
            .collect(),
        ..card(name, mana, CardType::Planeswalker, Effect::Noop)
    }
}

/// Dovin, Architect of Law — {4}{W}{U}, loyalty 5. +1: You gain 2 life and draw a card. / −1: Tap target creature. It
/// doesn't untap during its controller's next untap step. / −9: Tap all permanents target opponent controls. That
/// player skips their next untap step.
pub fn dovin_architect_of_law() -> CardDefinition {
    walker(
        "Dovin, Architect of Law",
        cost(&[generic(4), w(), u()]),
        PlaneswalkerSubtype::Dovin,
        5,
        vec![
            (1, seq(vec![gain(2), draw(1)])),
            (
                -1,
                seq(vec![
                    Effect::Tap { what: tgt(R::Creature) },
                    Effect::SkipNextUntap {
                        what: Selector::Target(0),
                    },
                ]),
            ),
            (
                -9,
                on_target_opponent(seq(vec![
                    Effect::Tap {
                        what: Selector::ControlledBy {
                            who: PlayerRef::Target(0),
                            filter: R::Permanent,
                        },
                    },
                    Effect::SkipPlayerUntapStep {
                        player: PlayerRef::Target(0),
                    },
                ])),
            ),
        ],
    )
}

/// Domri, City Smasher — {4}{R}{G}, loyalty 4. +2: Creatures you control get +1/+1 and gain haste until end of turn. /
/// −3: Domri deals 3 damage to any target. / −8: Put three +1/+1 counters on each creature you control. Those
/// creatures gain trample until end of turn.
pub fn domri_city_smasher() -> CardDefinition {
    let mine = || each(yours(R::Creature));
    walker(
        "Domri, City Smasher",
        cost(&[generic(4), r(), g()]),
        PlaneswalkerSubtype::Domri,
        4,
        vec![
            (2, seq(vec![pump(mine(), 1, 1), grant_eot(mine(), Keyword::Haste)])),
            (-3, dmg(target_any(), n(3))),
            (-8, seq(vec![grow(mine(), 3), grant_eot(mine(), Keyword::Trample)])),
        ],
    )
}

/// Shapeshifter — {6} */7-*. As this creature enters, choose a number between 0 and 7. / At the beginning of your
/// upkeep, you may choose a number between 0 and 7. / Shapeshifter's power is equal to the last chosen number and its
/// toughness is equal to 7 minus that number.
pub fn shapeshifter() -> CardDefinition {
    let choose = || Effect::ChooseNumberForSource {
        min: 0,
        max: 7,
        pays_life: false,
        own_creature_pt: false,
    };
    CardDefinition {
        as_enters_effect: Some(choose()),
        triggered_abilities: vec![upkeep(may("Choose a new number?", choose()))],
        static_abilities: vec![stat(
            "Shapeshifter's power is equal to the last chosen number and its toughness is equal to 7 minus that number.",
            StaticEffect::SelfBasePtFromValue {
                power: Value::ChosenNumberOfSource,
                toughness: Value::Diff(arc(n(7)), arc(Value::ChosenNumberOfSource)),
            },
        )],
        ..artifact_creature("Shapeshifter", cost(&[generic(6)]), CreatureType::Shapeshifter, 0, 0)
    }
}
