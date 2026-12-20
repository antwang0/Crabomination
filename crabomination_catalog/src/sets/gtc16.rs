//! Gatecrash (GTC) wave 16: the remaining primitive-gated guild cards. Tests in
//! `classic_sets/gtc`.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType, EnchantmentSubtype, EventKind,
    EventScope, EventSpec, Keyword, MayPlayDuration, SelectionRequirement as R, StaticAbility,
    Subtypes, TriggeredAbility, Value,
};
use crate::effect::{Duration, Effect, PlayerRef, Selector, StaticEffect, ZoneDest};
use crate::mana::{Color, b, cost, g, generic, hybrid, r, u, w, x};

/// Aurelia's Fury — {X}{R}{W} Instant. Deals X damage divided among any number
/// of targets; each creature dealt damage this way is tapped, and each player
/// dealt damage this way can't cast noncreature spells this turn.
pub fn aurelias_fury() -> CardDefinition {
    CardDefinition {
        name: "Aurelia's Fury",
        cost: cost(&[x(), r(), w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::DealDamageDivided {
                retaliate_to_source: false,
                total: Value::XFromCost,
                filter: R::any_target(),
                max_targets: 20,
            },
            // `DamagedThisResolution` yields only creatures + players; Tap
            // ignores the players and the noncreature lock ignores the
            // creatures.
            Effect::Tap {
                what: Selector::DamagedThisResolution {
                    filter: R::Creature,
                },
            },
            Effect::CantCastNoncreatureThisTurn {
                who: Selector::DamagedThisResolution {
                    filter: R::Creature,
                },
            },
        ]),
        ..Default::default()
    }
}

/// Nightveil Specter — {U/B}{U/B}{U/B} 2/3 Specter. Flying; combat damage to a
/// player exiles that player's top library card, and its controller may play
/// lands / cast spells from among cards exiled with it (while it remains on
/// the battlefield — a new object has no link to them, CR 607.2a).
pub fn nightveil_specter() -> CardDefinition {
    let ub = || hybrid(Color::Blue, Color::Black);
    CardDefinition {
        name: "Nightveil Specter",
        cost: cost(&[ub(), ub(), ub()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Specter],
            ..Default::default()
        },
        power: 2,
        toughness: 3,
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::ExileTopAndGrantMayPlay {
                who: PlayerRef::DefendingPlayer,
                count: Value::Const(1),
                duration: MayPlayDuration::WhileSourceOnBattlefield {
                    source: crate::card::CardId(0),
                    one_spell_a_turn: false,
                    follows_control: true,
                    counts_lands: false,
                },
                pay_any_color: false,
                max_mana_value: None,
                pay_own_cost: true,
                uncast_penalty: None,
            },
        }],
        ..Default::default()
    }
}

/// Vizkopa Confessor — {3}{W}{B} 1/3 Human Cleric. Extort; ETB: pay any amount
/// of life, an opponent reveals that many cards, you exile one.
pub fn vizkopa_confessor() -> CardDefinition {
    use crate::effect::PlayerRef;
    CardDefinition {
        name: "Vizkopa Confessor",
        cost: cost(&[generic(3), w(), b()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Cleric],
            ..Default::default()
        },
        power: 1,
        toughness: 3,
        triggered_abilities: vec![
            crate::effect::shortcut::extort(),
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
                // "**Target opponent** reveals that many cards from their
                // hand" — one seat, chosen.
                effect: crate::effect::shortcut::on_target_opponent(Effect::PayLifeRevealExileFromHand {
                    opp: PlayerRef::Target(0),
                }),
            },
        ],
        ..Default::default()
    }
}

/// Soul Ransom — {2}{U}{B} Aura. Enchant creature; you control it. Only an
/// opponent may pay "Discard two cards" to make its controller sacrifice it
/// (returning the creature) and draw two cards.
pub fn soul_ransom() -> CardDefinition {
    use crate::effect::PlayerRef;
    CardDefinition {
        name: "Soul Ransom",
        cost: cost(&[generic(2), u(), b()]),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        effect: Effect::Attach {
            what: Selector::This,
            to: Selector::TargetFiltered {
                slot: 0,
                filter: R::Creature,
            },
        },
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
            effect: Effect::GainControlWhileSourceRemains {
                what: Selector::AttachedTo(std::sync::Arc::new(Selector::This)),
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 2)),
            opponents_only: true,
            // Draw for the Aura's controller before it's sacrificed (control of
            // the creature reverts as the Aura leaves).
            effect: Effect::Seq(vec![
                Effect::Draw {
                    who: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::This))),
                    amount: Value::Const(2),
                },
                Effect::SacrificeSource,
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Unexpected Results — {2}{G}{U} Sorcery. Shuffle, reveal top: a nonland is
/// cast for free; a land enters the battlefield and this spell returns to hand.
pub fn unexpected_results() -> CardDefinition {
    CardDefinition {
        name: "Unexpected Results",
        cost: cost(&[generic(2), g(), u()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::UnexpectedResults,
        ..Default::default()
    }
}

/// Signal the Clans — {R}{G} Instant. Search for three creature cards; if
/// three have different names, one is put into your hand at random. Shuffle.
pub fn signal_the_clans() -> CardDefinition {
    CardDefinition {
        name: "Signal the Clans",
        cost: cost(&[r(), g()]),
        card_types: vec![CardType::Instant],
        effect: Effect::SignalTheClans,
        ..Default::default()
    }
}

/// Bane Alley Broker — {1}{U}{B} 0/3 Human Rogue. {T}: draw, then stash a card
/// from hand face down under it; {U}{B}, {T}: return a stashed card to its
/// owner's hand.
pub fn bane_alley_broker() -> CardDefinition {
    CardDefinition {
        name: "Bane Alley Broker",
        cost: cost(&[generic(1), u(), b()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Human, CreatureType::Rogue],
            ..Default::default()
        },
        power: 0,
        toughness: 3,
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Seq(vec![
                    Effect::Draw {
                        who: Selector::You,
                        amount: Value::Const(1),
                    },
                    Effect::ExileChosenFromHand {
                        from: Selector::You,
                        count: Value::Const(1),
                        filter: R::Any,
                        link_to_source: true,
                        face_down: true,
                    },
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[u(), b()]),
                // "Return a card exiled with this creature" — your pick.
                effect: crate::effect::shortcut::choose_one_then(
                    Selector::CardExiledWithSource,
                    PlayerRef::You,
                    Effect::Move { what: crate::effect::shortcut::chosen_one(), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
                ),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Glaring Spotlight — {1} Artifact. Opponents' hexproof creatures can be
/// targeted by your spells and abilities; {3}, Sacrifice it: your creatures
/// gain hexproof and can't be blocked this turn.
pub fn glaring_spotlight() -> CardDefinition {
    CardDefinition {
        name: "Glaring Spotlight",
        cost: cost(&[generic(1)]),
        card_types: vec![CardType::Artifact],
        static_abilities: vec![StaticAbility {
            description: "Opponents' hexproof creatures can be targeted by your spells and abilities.",
            effect: StaticEffect::IgnoreOpponentsCreatureHexproof,
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            sac_cost: true,
            // CR 611.2c — "gain hexproof" binds the creatures here now; "can't
            // be blocked" changes no characteristic, so later arrivals get it too.
            effect: Effect::Seq(vec![
                Effect::GrantKeyword {
                    what: Selector::EachPermanent(R::Creature.and(R::ControlledByYou)),
                    keyword: Keyword::Hexproof,
                    duration: Duration::EndOfTurn,
                },
                Effect::GrantKeywordToMatchingThisTurn {
                    filter: R::Creature.and(R::ControlledByYou),
                    keyword: Keyword::Unblockable,
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}
