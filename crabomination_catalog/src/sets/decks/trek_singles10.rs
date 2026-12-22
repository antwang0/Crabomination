//! Star Trek (TRK / TRC) — the last Commander-legal cards of both sets
//! (`set_gaps.py trk trc`). Tests in `tests/recent_b/oracle_refresh.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, CreatureType, CounterType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, MayPlayDuration,
    SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{
    declare_target_opponent, etb, landfall, mint_treasures, target_any, target_filtered,
};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, ExiledPlaySpend, GraveyardPlayRider, LibraryPosition, LookPick, ManaPayload,
    PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};
use crate::sets::{tap_add_any_color, tap_add_colorless};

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

fn artifact_creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    let mut c = creature(name, mana, types, p, t);
    c.card_types.insert(0, CardType::Artifact);
    c
}

fn spell(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition { name, cost: mana, card_types: vec![kind], effect, ..Default::default() }
}

fn aura(name: &'static str, mana: ManaCost, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        equipped_bonus: Some(bonus),
        ..spell(
            name,
            mana,
            CardType::Enchantment,
            Effect::Attach { what: Selector::This, to: target_filtered(R::Creature) },
        )
    }
}

fn saga(name: &'static str, mana: ManaCost, chapters: Vec<(u32, Effect)>) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Saga], ..Default::default() },
        saga_chapters: chapters,
        ..spell(name, mana, CardType::Enchantment, Effect::Noop)
    }
}

fn token(name: &str, colors: Vec<Color>, kind: CreatureType, p: i32, t: i32) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes { creature_types: vec![kind], ..Default::default() },
        ..Default::default()
    }
}

fn holo_token() -> TokenDefinition {
    TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Illusion", vec![], CreatureType::Illusion, 3, 3)
    }
}

fn mint(definition: TokenDefinition) -> Effect {
    Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: Arc::new(definition) }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        duration: Duration::EndOfTurn,
    }
}

fn grant_eot(what: Selector, keyword: Keyword) -> Effect {
    Effect::GrantKeyword { what, keyword, duration: Duration::EndOfTurn }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter { what, kind: CounterType::PlusOnePlusOne, amount: Value::Const(n) }
}

fn draw_you(n: i32) -> Effect {
    Effect::Draw { who: Selector::You, amount: Value::Const(n) }
}

fn surveil(n: i32) -> Effect {
    Effect::Surveil { who: PlayerRef::You, amount: Value::Const(n) }
}

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

/// "The number of differently named lands you control" (strange new worlds).
fn land_names() -> Value {
    Value::DistinctNamesControlledMatching(R::Land)
}

fn basic_landcycling(mana: ManaCost) -> Keyword {
    Keyword::Typecycling(Box::new((mana, R::IsBasicLand)))
}

// ── Artifacts and lands ─────────────────────────────────────────────────────

/// Gaseous Anomaly — land. {T}: {C}. {5}{U}, {T}, sacrifice: draw two, then a
/// tapped Planet land token with "{T}: Add one mana of any color."
pub fn gaseous_anomaly() -> CardDefinition {
    let planet = TokenDefinition {
        name: "New Planet".into(),
        card_types: vec![CardType::Land],
        subtypes: Subtypes { land_types: vec![LandType::Planet], ..Default::default() },
        activated_abilities: vec![tap_add_any_color()],
        tapped: true,
        ..Default::default()
    };
    CardDefinition {
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                mana_cost: cost(&[generic(5), u()]),
                tap_cost: true,
                sac_cost: true,
                effect: Effect::Seq(vec![draw_you(2), mint(planet)]),
                ..Default::default()
            },
        ],
        ..spell("Gaseous Anomaly", ManaCost::default(), CardType::Land, Effect::Noop)
    }
}

/// The Holodeck — {7} legendary artifact. Once during each of your turns, you
/// may play a permanent card from outside the game or from your graveyard.
/// Commander has no outside the game to play from (CR 903.5f, 903.11).
/// Residual: a sideboard is not offered in the formats that have one.
pub fn the_holodeck() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        static_abilities: vec![static_ab(
            "Once during each of your turns, you may play a permanent card you own from outside the game or from your graveyard.",
            StaticEffect::GraveyardPlayOncePerTurnWithRider {
                filter: R::PermanentCard.and(R::Nonland),
                rider: GraveyardPlayRider::None,
                land_filter: None,
            },
        )],
        ..spell("The Holodeck", cost(&[generic(7)]), CardType::Artifact, Effect::Noop)
    }
}

/// Combadge — {3} Communicator Equipment, equip {2}. Casting it copies it (the
/// copy is a token). Equipped creature can't be blocked this turn when it
/// attacks beside another creature with a Communicator attached.
pub fn combadge() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Communicator, ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::SelfSource),
            effect: Effect::CopySpell { what: Selector::This, count: Value::ONE },
        }],
        equipped_bonus: Some(EquipBonus {
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource).with_filter(Predicate::SelectorExists(
                    Selector::EachPermanent(yours(R::Creature).and(R::OtherThanSource).and(R::EquippedByMatching(
                        Arc::new(R::HasArtifactSubtype(ArtifactSubtype::Communicator)),
                    ))),
                )),
                effect: grant_eot(Selector::This, Keyword::Unblockable),
            }],
            ..Default::default()
        }),
        ..spell("Combadge", cost(&[generic(3)]), CardType::Artifact, Effect::Noop)
    }
}

// ── Sorceries and instants ──────────────────────────────────────────────────

/// Live Long and Prosper — {5}{W}{U} sorcery. Can't be countered. Double your
/// life total, draw cards equal to the cards in your hand, and no maximum hand
/// size until your next turn.
pub fn live_long_and_prosper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        ..spell(
            "Live Long and Prosper",
            cost(&[generic(5), w(), u()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::DoubleLife { who: Selector::You },
                Effect::Draw { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You) },
                // The limit is read only at cleanup, so untap-to-upkeep is the
                // same (Enter the Infinite).
                Effect::SetNoMaxHandSize { who: Selector::You },
                Effect::DelayUntil {
                    kind: DelayedTriggerKind::YourNextUpkeep,
                    body: Box::new(Effect::SetMaxHandSize { who: Selector::You, size: Value::Const(7) }),
                },
            ]),
        )
    }
}

/// Rules of Acquisition — {3}{U}{U} sorcery. Steal target nonland permanent
/// and that opponent draws three; or give a target opponent target nonland
/// permanent of yours and, if they gain it, draw three.
pub fn rules_of_acquisition() -> CardDefinition {
    let gives = R::Permanent.and(R::Nonland).and(R::ControlledByYou);
    spell(
        "Rules of Acquisition",
        cost(&[generic(3), u(), u()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![
            // `ForEach` binds "that opponent" before control changes.
            Effect::ForEach {
                selector: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))),
                body: Box::new(Effect::Seq(vec![
                    Effect::GainControl {
                        what: target_filtered(R::Permanent.and(R::Nonland).and(R::ControlledByOpponent)),
                        to: None,
                        duration: Duration::Permanent,
                    },
                    Effect::Draw { who: Selector::Player(PlayerRef::Triggerer), amount: Value::Const(3) },
                ])),
            },
            Effect::Seq(vec![
                declare_target_opponent(),
                Effect::GainControl {
                    what: Selector::TargetFiltered { slot: 1, filter: gives },
                    to: Some(PlayerRef::Target(0)),
                    duration: Duration::Permanent,
                },
                Effect::If {
                    cond: Predicate::EntityMatches {
                        what: Selector::Target(1),
                        filter: R::Permanent.and(R::Not(Arc::new(R::ControlledByYou))),
                    },
                    then: Box::new(draw_you(3)),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        ]),
    )
}

/// Infinite Diversity — {7}{R}{R} sorcery. Exile target instant or sorcery
/// card from your graveyard and cast up to X copies free, X the creature types
/// among your non-Borg creatures. Exiles itself.
pub fn infinite_diversity() -> CardDefinition {
    CardDefinition {
        exile_on_resolve: true,
        ..spell(
            "Infinite Diversity",
            cost(&[generic(7), r(), r()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::Move {
                    what: target_filtered(
                        R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)).and(R::InYourGraveyard),
                    ),
                    to: ZoneDest::Exile,
                },
                Effect::Repeat {
                    count: Value::DistinctCreatureTypesAmongYourNonBorgCreatures,
                    body: Box::new(Effect::CastWithoutPayingImmediate {
                        what: Selector::Target(0),
                        source_zone: crate::card::Zone::Exile,
                        exile_after: false,
                        copy: true,
                        reduce_generic: 0,
                        pay_own_cost: false,
                    }),
                },
            ]),
        )
    }
}

/// Mirror Universe Intrusion — {1}{U}{B} sorcery, kicker {4}{U}{B}. A menace
/// token copy of target creature an opponent controls; kicked, of each
/// creature target opponent controls instead.
pub fn mirror_universe_intrusion() -> CardDefinition {
    let copy = |source: Selector| Effect::CreateTokenCopyOf {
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
        extra_keywords: vec![Keyword::Menace],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(4), u(), b()]))],
        ..spell(
            "Mirror Universe Intrusion",
            cost(&[generic(1), u(), b()]),
            CardType::Sorcery,
            Effect::If {
                cond: Predicate::SpellWasKicked,
                then: Box::new(Effect::Seq(vec![
                    declare_target_opponent(),
                    Effect::ForEach {
                        selector: Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature },
                        body: Box::new(copy(Selector::TriggerSource)),
                    },
                ])),
                else_: Box::new(copy(target_filtered(R::Creature.and(R::ControlledByOpponent)))),
            },
        )
    }
}

/// First Contact — {1}{G} instant. Mill four; you may put a permanent card
/// from among them into your hand. Gain 2 if it's your first spell this game.
pub fn first_contact() -> CardDefinition {
    spell(
        "First Contact",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::MillThenToHand { optional: true, amount: Value::Const(4), filter: R::PermanentCard, otherwise: None },
            Effect::If {
                cond: Predicate::ThisSpellWasYourFirstThisGame,
                then: Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(2) }),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Vulcan Mind-Meld — {U} sorcery. Target opponent exiles your top card face
/// down and may play it; you exile their top two and may play those. Mana of
/// any type pays for the spells.
pub fn vulcan_mind_meld() -> CardDefinition {
    let exile = |library: PlayerRef, grantee: PlayerRef| Effect::ExileTopFaceDownGrantPlay {
        library,
        grantee,
        spend: ExiledPlaySpend::AnyType,
        cast_only: false,
    };
    spell(
        "Vulcan Mind-Meld",
        cost(&[u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            declare_target_opponent(),
            exile(PlayerRef::You, PlayerRef::Target(0)),
            exile(PlayerRef::Target(0), PlayerRef::You),
            exile(PlayerRef::Target(0), PlayerRef::You),
        ]),
    )
}

/// Common Goal — {1}{G} sorcery. One or two target creatures you control each
/// deal damage equal to their power to target creature an opponent controls.
pub fn common_goal() -> CardDefinition {
    let mine = yours(R::Creature);
    spell(
        "Common Goal",
        cost(&[generic(1), g()]),
        CardType::Sorcery,
        Effect::OptionalTargets {
            min: 2,
            body: Box::new(Effect::Seq(vec![
                Effect::DealDamageEqualToPower {
                    source: Selector::TargetFiltered { slot: 1, filter: mine.clone() },
                    target: Selector::TargetFiltered { slot: 0, filter: R::Creature.and(R::ControlledByOpponent) },
                },
                Effect::DealDamageEqualToPower {
                    source: Selector::TargetFiltered { slot: 2, filter: mine.and(R::OtherThanTargetSlot(1)) },
                    target: Selector::Target(0),
                },
            ])),
        },
    )
}

/// Plasma Cascade — {2}{R} instant: 3 damage to any target, then you may
/// discard a card to draw a card.
pub fn plasma_cascade() -> CardDefinition {
    spell(
        "Plasma Cascade",
        cost(&[generic(2), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::DealDamage { to: target_any(), amount: Value::Const(3) },
            Effect::MayDiscard {
                description: "Discard a card to draw a card?".into(),
                count: Value::ONE,
                then: Box::new(draw_you(1)),
                else_: None,
            },
        ]),
    )
}

/// Pattern Buffer Preservation — {1}{B} sorcery. Of your top two cards, one to
/// hand and the other to the graveyard. Beam me up {1}{B}.
pub fn pattern_buffer_preservation() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(1), b()]))],
        flashback_additional_cost: vec![AdditionalCastCost::ReturnToHand {
            filter: yours(R::Creature),
            count: 1,
            count_x: false,
        }],
        ..spell(
            "Pattern Buffer Preservation",
            cost(&[generic(1), b()]),
            CardType::Sorcery,
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(2),
                rest_to_graveyard: true,
                ..Default::default()
            })),
        )
    }
}

/// Guidance Failure — {3}{U} instant, {1} less targeting an attacking
/// creature. Target creature or Spacecraft goes to the top or bottom of its
/// owner's library, their choice.
pub fn guidance_failure() -> CardDefinition {
    CardDefinition {
        self_cost_reduction_if_target: Some((R::Creature.and(R::IsAttacking), 1)),
        ..spell(
            "Guidance Failure",
            cost(&[generic(3), u()]),
            CardType::Instant,
            Effect::Move {
                what: target_filtered(
                    R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Spacecraft).and(R::Permanent)),
                ),
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::OwnerChoice },
            },
        )
    }
}

/// Direct Hit — {2}{R} sorcery: 5 damage to target creature.
pub fn direct_hit() -> CardDefinition {
    spell(
        "Direct Hit",
        cost(&[generic(2), r()]),
        CardType::Sorcery,
        Effect::DealDamage { to: target_filtered(R::Creature), amount: Value::Const(5) },
    )
}

// ── Enchantments ────────────────────────────────────────────────────────────

/// The City on the Edge of Forever — {3}{W}{B} Saga. I — artifacts and
/// creatures phase out; a 0/1 Human with "Permanents can't phase in." II — you
/// draw two and each player loses 2. III — sacrifice a creature token to gain 5.
pub fn the_city_on_the_edge_of_forever() -> CardDefinition {
    let human = TokenDefinition {
        static_abilities: vec![static_ab("Permanents can't phase in.", StaticEffect::PermanentsCantPhaseIn)],
        ..token("Human", vec![Color::White], CreatureType::Human, 0, 1)
    };
    saga(
        "The City on the Edge of Forever",
        cost(&[generic(3), w(), b()]),
        vec![
            (
                1,
                Effect::Seq(vec![
                    Effect::PhaseOut {
                        what: Selector::EachPermanent(R::Artifact.or(R::Creature)),
                        until_source_leaves: false,
                    },
                    mint(human),
                ]),
            ),
            (
                2,
                Effect::Seq(vec![
                    draw_you(2),
                    Effect::LoseLife { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::Const(2) },
                ]),
            ),
            (
                3,
                Effect::Seq(vec![
                    Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: R::Creature.and(R::IsToken) },
                    Effect::If {
                        cond: Predicate::ValueAtLeast(Value::SacrificedCount, Value::ONE),
                        then: Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(5) }),
                        else_: Box::new(Effect::Noop),
                    },
                ]),
            ),
        ],
    )
}

/// All Good Things... — {3}{G}{U} Saga. I, II, III — draw two, then exile a
/// card from your hand. IV — if the cards exiled with it share a card type
/// (none or one do, per its ruling), gain 10 life.
pub fn all_good_things() -> CardDefinition {
    let chapter = || {
        Effect::Seq(vec![draw_you(2), Effect::ExileFromHandLinked { who: Selector::You, amount: Value::ONE }])
    };
    saga(
        "All Good Things...",
        cost(&[generic(3), g(), u()]),
        vec![
            (1, chapter()),
            (2, chapter()),
            (3, chapter()),
            (
                4,
                Effect::If {
                    cond: Predicate::CardsExiledWithSourceShareCardType,
                    then: Box::new(Effect::GainLife { who: Selector::You, amount: Value::Const(10) }),
                    else_: Box::new(Effect::Noop),
                },
            ),
        ],
    )
}

/// De-evolve — {1}{B} Aura. Enchanted creature gets -4/-0, can't block, and is
/// a Salamander. Threshold — each upkeep, exile it.
pub fn de_evolve() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer)
                .with_filter(Predicate::ValueAtLeast(Value::GraveyardSizeOf(PlayerRef::You), Value::Const(7))),
            effect: Effect::Exile { what: Selector::AttachedTo(Arc::new(Selector::This)) },
        }],
        ..aura(
            "De-evolve",
            cost(&[generic(1), b()]),
            EquipBonus {
                power: -4,
                keywords: vec![Keyword::CantBlock],
                set_creature_types: Some(vec![CreatureType::Salamander]),
                ..Default::default()
            },
        )
    }
}

/// Captain's Tutelage — {1}{R} Aura with flash. +2/+0; first strike the turn
/// it enters.
pub fn captains_tutelage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(grant_eot(
            Selector::AttachedTo(Arc::new(Selector::This)),
            Keyword::FirstStrike,
        ))],
        ..aura("Captain's Tutelage", cost(&[generic(1), r()]), EquipBonus { power: 2, ..Default::default() })
    }
}

// ── Creatures ───────────────────────────────────────────────────────────────

/// Mugato — {3}{G}{G} 6/6 reach, vigilance, deathtouch.
pub fn mugato() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Vigilance, Keyword::Deathtouch],
        ..creature("Mugato", cost(&[generic(3), g(), g()]), vec![CreatureType::Ape, CreatureType::Beast], 6, 6)
    }
}

/// Moopsy — {G} 1/1 deathtouch. {2}: reach until end of turn.
pub fn moopsy() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            effect: grant_eot(Selector::This, Keyword::Reach),
            ..Default::default()
        }],
        ..creature("Moopsy", cost(&[g()]), vec![CreatureType::Beast], 1, 1)
    }
}

/// Gumato — {4}{G} 4/5 vigilance. {T}: Add {G}{G}{G}.
pub fn gumato() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![Color::Green, Color::Green, Color::Green]),
            },
            ..Default::default()
        }],
        ..creature("Gumato", cost(&[generic(4), g()]), vec![CreatureType::Ape, CreatureType::Beast], 4, 5)
    }
}

/// Emergency Holographic Crew — {3}{U} 3/4 artifact creature. ETB: return
/// target Spacecraft card from your graveyard to your hand, or surveil 2.
pub fn emergency_holographic_crew() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            Effect::Move {
                what: target_filtered(R::HasArtifactSubtype(ArtifactSubtype::Spacecraft).and(R::InYourGraveyard)),
                to: ZoneDest::Hand(PlayerRef::You),
            },
            surveil(2),
        ]))],
        ..artifact_creature(
            "Emergency Holographic Crew",
            cost(&[generic(3), u()]),
            vec![CreatureType::Illusion, CreatureType::Officer],
            3,
            4,
        )
    }
}

/// Cold-Blooded Crew — {4}{G}{G} 4/4. ETB: two +1/+1 counters on target
/// creature. Can't be blocked by power 2 or less. Basic landcycling {2}.
pub fn cold_blooded_crew() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2), basic_landcycling(cost(&[generic(2)]))],
        triggered_abilities: vec![etb(counters(target_filtered(R::Creature), 2))],
        ..creature(
            "Cold-Blooded Crew",
            cost(&[generic(4), g(), g()]),
            vec![CreatureType::Gorn, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Species 8472 — {4}{G}{G} 7/5. ETB: gain life equal to your differently
/// named lands. Artifact creatures can't block it, and opponents' artifact
/// abilities can't target it.
pub fn species_8472() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::CantBeBlockedBy(Arc::new(R::Artifact.and(R::Creature))),
            Keyword::CantBeTargetedByAbilitiesFromMatching(Arc::new(R::Artifact.and(R::ControlledByOpponent))),
        ],
        triggered_abilities: vec![etb(Effect::GainLife { who: Selector::You, amount: land_names() })],
        ..creature(
            "Species 8472",
            cost(&[generic(4), g(), g()]),
            vec![CreatureType::Insect, CreatureType::Beast],
            7,
            5,
        )
    }
}

/// Starfleet Crew — {1}{W} 2/3.
pub fn starfleet_crew() -> CardDefinition {
    creature("Starfleet Crew", cost(&[generic(1), w()]), vec![CreatureType::Officer], 2, 3)
}

/// Holo-Engineer — {2}{G}{G} 3/3. ETB: a 3/3 Illusion artifact creature token.
/// Every token you would create is one of those instead (CR 614.1a).
pub fn holo_engineer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(holo_token()))],
        static_abilities: vec![static_ab(
            "If one or more tokens would be created under your control, that many 3/3 colorless Illusion artifact creature tokens are created instead.",
            StaticEffect::TokensBecome { into: holo_token() },
        )],
        ..creature(
            "Holo-Engineer",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            3,
            3,
        )
    }
}

/// Temporal Conqueror — {2}{G} 2/3. ETB: mill three, then return a land card
/// from your graveyard to your hand, or make a Treasure if you can't.
pub fn temporal_conqueror() -> CardDefinition {
    let land = || R::Land.and(R::InYourGraveyard);
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Mill { who: Selector::You, amount: Value::Const(3) },
            Effect::If {
                cond: Predicate::ValueAtLeast(
                    Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: R::Land },
                    Value::ONE,
                ),
                then: Box::new(Effect::MoveChosen {
                    from: Selector::EachMatching {
                        zone: crate::effect::ZoneRef::Graveyard(PlayerRef::You),
                        filter: land(),
                    },
                    filter: None,
                    count: Value::ONE,
                    up_to: false,
                    to: ZoneDest::Hand(PlayerRef::You),
                }),
                else_: Box::new(mint_treasures(1)),
            },
        ]))],
        ..creature(
            "Temporal Conqueror",
            cost(&[generic(2), g()]),
            vec![CreatureType::Nakuhl, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// MACO Strike Team — {G} 2/1. Your creatures becoming the target of an
/// opponent's spell or ability make a tapped 1/1 red Officer.
pub fn maco_strike_team() -> CardDefinition {
    let officer = TokenDefinition { tapped: true, ..token("Officer", vec![Color::Red], CreatureType::Officer, 1, 1) };
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::YourCreatureTargeted)
                .caused_by(R::ControlledByOpponent),
            effect: mint(officer),
        }],
        ..creature("MACO Strike Team", cost(&[g()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 1)
    }
}

/// Shuttle Ace — {4}{W} 4/4. Flying during your turn. Becoming tapped gains 2.
pub fn shuttle_ace() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "During your turn, this creature has flying.",
            StaticEffect::WhileYourTurn {
                inner: Box::new(StaticEffect::GrantKeyword { applies_to: Selector::This, keyword: Keyword::Flying }),
            },
        )],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Tapped, EventScope::SelfSource),
            effect: Effect::GainLife { who: Selector::You, amount: Value::Const(2) },
        }],
        ..creature("Shuttle Ace", cost(&[generic(4), w()]), vec![CreatureType::Kelpien, CreatureType::Pilot], 4, 4)
    }
}

/// Cantankerous Captain — {2}{R} 2/3. Your combat: target creature you control
/// gets +1/+0, then menace if your creatures total power 8 or greater.
pub fn cantankerous_captain() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
            effect: Effect::Seq(vec![
                pump(target_filtered(yours(R::Creature)), 1, 0),
                Effect::If {
                    cond: Predicate::FormidableActive { who: PlayerRef::You },
                    then: Box::new(grant_eot(Selector::Target(0), Keyword::Menace)),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        }],
        ..creature(
            "Cantankerous Captain",
            cost(&[generic(2), r()]),
            vec![CreatureType::Tellarite, CreatureType::Officer],
            2,
            3,
        )
    }
}

/// Dominion Assault Force — {3}{G} 4/4 vigilance. ETB: exile target card from
/// a graveyard, or surveil 1.
pub fn dominion_assault_force() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            Effect::Move { what: target_filtered(R::InGraveyard), to: ZoneDest::Exile },
            surveil(1),
        ]))],
        ..creature(
            "Dominion Assault Force",
            cost(&[generic(3), g()]),
            vec![CreatureType::JemHadar, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Planetary Patrol — {1}{R} 2/2. Landfall: +1/+1 until end of turn.
pub fn planetary_patrol() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![landfall(pump(Selector::This, 1, 1))],
        ..creature("Planetary Patrol", cost(&[generic(1), r()]), vec![CreatureType::Scout], 2, 2)
    }
}

/// Astute Terraformer — {1}{G} 2/2. {6}, {1} less per differently named land,
/// once each turn: +2/+2 until end of turn.
pub fn astute_terraformer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(6)]),
            cost_reduction_value: Some(land_names()),
            once_per_turn: true,
            effect: pump(Selector::This, 2, 2),
            ..Default::default()
        }],
        ..creature(
            "Astute Terraformer",
            cost(&[generic(1), g()]),
            vec![CreatureType::Vulcan, CreatureType::Scientist],
            2,
            2,
        )
    }
}

/// Silicate Surveyor — {4}{R} 4/4 reach. ETB: exile your top card; you may
/// play it until the end of your next turn.
pub fn silicate_surveyor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![etb(Effect::ExileTopAndGrantMayPlay {
            who: PlayerRef::You,
            count: Value::ONE,
            duration: MayPlayDuration::EndOfControllersNextTurn,
            pay_any_color: false,
            max_mana_value: None,
            pay_own_cost: true,
            uncast_penalty: None,
        })],
        ..creature(
            "Silicate Surveyor",
            cost(&[generic(4), r()]),
            vec![CreatureType::Tholian, CreatureType::Scout],
            4,
            4,
        )
    }
}

/// Starfleet Spanner Jockey — {1}{U} 3/3 defender that can attack once you've
/// cast a noncreature spell this turn.
pub fn starfleet_spanner_jockey() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        static_abilities: vec![static_ab(
            "As long as you've cast a noncreature spell this turn, this creature can attack as though it didn't have defender.",
            StaticEffect::CanAttackIgnoringDefenderWhile {
                condition: Predicate::NoncreatureSpellsCastThisTurnAtLeast { who: PlayerRef::You, at_least: Value::ONE },
            },
        )],
        ..creature(
            "Starfleet Spanner Jockey",
            cost(&[generic(1), u()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            3,
            3,
        )
    }
}

/// Pet Sehlat — {2}{W} 4/3 that can't attack alone.
pub fn pet_sehlat() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantAttackAlone],
        ..creature("Pet Sehlat", cost(&[generic(2), w()]), vec![CreatureType::Bear], 4, 3)
    }
}

/// Ravenous Cosmozoan — {5}{R} 3/3 flying, haste. {1} less per noncreature,
/// nonland card in your graveyard.
pub fn ravenous_cosmozoan() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        static_abilities: vec![static_ab(
            "This spell costs {1} less to cast for each noncreature, nonland card in your graveyard.",
            StaticEffect::SelfCostReducedPerGraveyardCardMatching { filter: R::Creature.negate().and(R::Nonland), per: 1 },
        )],
        ..creature("Ravenous Cosmozoan", cost(&[generic(5), r()]), vec![CreatureType::Fish], 3, 3)
    }
}

/// Head of Security — {1}{W} 2/2 first strike.
pub fn head_of_security() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        ..creature(
            "Head of Security",
            cost(&[generic(1), w()]),
            vec![CreatureType::Andorian, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Talarian Hook Spider — {1}{G} 2/2 reach.
pub fn talarian_hook_spider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        ..creature("Talarian Hook Spider", cost(&[generic(1), g()]), vec![CreatureType::Spider], 2, 2)
    }
}

/// Tenacious Tosk — {3}{G} 4/4. Can't be blocked by more than one creature;
/// combat damage to a player puts a +1/+1 counter on it.
pub fn tenacious_tosk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByMoreThanOne],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: counters(Selector::This, 1),
        }],
        ..creature("Tenacious Tosk", cost(&[generic(3), g()]), vec![CreatureType::Tosk, CreatureType::Rogue], 4, 4)
    }
}

/// Andromedan Automatons — {2}{W} 3/1 artifact creature. ETB: you may fetch any
/// number of Andromedan Automatons to hand.
pub fn andromedan_automatons() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Search your library for any number of Andromedan Automatons?".into(),
            body: Box::new(Effect::SearchAnyNumber {
                who: PlayerRef::You,
                filter: R::HasName("Andromedan Automatons".into()),
                to: ZoneDest::Hand(PlayerRef::You),
            }),
        })],
        ..artifact_creature("Andromedan Automatons", cost(&[generic(2), w()]), vec![CreatureType::Android], 3, 1)
    }
}

/// Exocomp — {2}{U} 3/1 artifact creature with flying.
pub fn exocomp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        ..artifact_creature("Exocomp", cost(&[generic(2), u()]), vec![CreatureType::Construct], 3, 1)
    }
}

/// Kolinahr Priest — {2}{U} 3/2 flash.
pub fn kolinahr_priest() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..creature(
            "Kolinahr Priest",
            cost(&[generic(2), u()]),
            vec![CreatureType::Vulcan, CreatureType::Monk],
            3,
            2,
        )
    }
}

/// Gorn Captain — {3}{G} 4/3 trample.
pub fn gorn_captain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        ..creature("Gorn Captain", cost(&[generic(3), g()]), vec![CreatureType::Gorn, CreatureType::Soldier], 4, 3)
    }
}
