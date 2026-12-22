//! EDHREC-ranked Commander cards no list had yet (ranks 16,900-26,900).
//! Tests in `tests/recent_b/cmdr_dec22_za.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, ConditionalEquipBonus,
    CounterType, CreatureType, CumulativeUpkeepCost, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec,
    Keyword, LandType, LevelBand, SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype,
    TokenDefinition, TriggeredAbility, Zone,
};
use crate::effect::shortcut::{
    choose_one_then, chosen_one, control_enchanted, etb, on_target_opponent, target_any, target_filtered,
};
use crate::effect::{
    Duration, Effect, PlayerRef, Predicate, StaticEffect, Value, ZoneDest, ZoneRef,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u};
use crate::sets::{enters_tapped, tap_add};

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        power: p,
        toughness: t,
        ..card(name, mana, CardType::Creature, Effect::Noop)
    }
}

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition { name, cost: mana, card_types: vec![kind], effect, ..Default::default() }
}

fn aura(name: &'static str, mana: ManaCost, enchant: R, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        equipped_bonus: Some(bonus),
        ..card(
            name,
            mana,
            CardType::Enchantment,
            Effect::Attach { what: Selector::This, to: target_filtered(enchant) },
        )
    }
}

fn act(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility { mana_cost: mana, effect, ..Default::default() }
}

fn tapping(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility { tap_cost: true, ..act(mana, effect) }
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

fn draw(n: i32) -> Effect {
    Effect::Draw { who: Selector::You, amount: Value::Const(n) }
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo { description: description.into(), body: Box::new(body) }
}

fn on(event: EventKind, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(event, scope), effect }
}

fn is(what: Selector, filter: R) -> Predicate {
    Predicate::EntityMatches { what, filter }
}

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If { cond, then: Box::new(then), else_: Box::new(Effect::Noop) }
}

fn to_battlefield(controller: PlayerRef) -> ZoneDest {
    ZoneDest::Battlefield { controller, tapped: false }
}

/// "Cast this spell only during the declare attackers step and only if you've
/// been attacked this step."
fn ambush(name: &'static str, mana: ManaCost, effect: Effect) -> CardDefinition {
    CardDefinition {
        cast_condition: Some(Predicate::All(vec![
            Predicate::CurrentStepIs(TurnStep::DeclareAttackers),
            Predicate::ValueAtLeast(Value::CreaturesAttackingPlayer(PlayerRef::You), Value::ONE),
        ])),
        ..card(name, mana, CardType::Instant, effect)
    }
}

/// `front`, castable from the graveyard as an Aura carrying `bonus` that is
/// exiled instead of going there again (CR 702.146).
fn disturb(mut front: CardDefinition, mana: ManaCost, back: &'static str, bonus: EquipBonus) -> CardDefinition {
    front.keywords.push(Keyword::Disturb(mana));
    front.back_face = Some(Box::new(CardDefinition {
        color_indicator: vec![Color::Blue],
        ..aura(back, ManaCost::default(), R::Creature, bonus)
    }));
    front
}

/// A Time Spiral Totem: a mana rock that becomes a creature.
fn totem(
    name: &'static str,
    color: Color,
    animate: ManaCost,
    kind: CreatureType,
    (power, toughness): (i32, i32),
) -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_add(color),
            act(
                animate,
                Effect::Seq(vec![
                    Effect::BecomeCreature {
                        what: Selector::This,
                        power: Value::Const(power),
                        toughness: Value::Const(toughness),
                        creature_types: vec![kind],
                        keywords: vec![Keyword::Trample],
                        duration: Duration::EndOfTurn,
                    },
                    Effect::BecomeColor {
                        what: Selector::This,
                        colors: vec![color],
                        duration: Duration::EndOfTurn,
                        additive: false,
                    },
                ]),
            ),
        ],
        ..card(name, cost(&[generic(3)]), CardType::Artifact, Effect::Noop)
    }
}

/// Rogues' Gallery — {2}{B} sorcery. For each color, return up to one target creature card of that color from your
/// graveyard to your hand.
pub fn rogues_gallery() -> CardDefinition {
    let slot = |(i, color): (usize, Color)| Effect::Move {
        what: Selector::TargetFiltered {
            slot: i as u8,
            filter: R::Creature.and(R::InYourGraveyard).and(R::HasColor(color)),
        },
        to: ZoneDest::Hand(PlayerRef::You),
    };
    card(
        "Rogues' Gallery",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::OptionalTargets {
            min: 0,
            body: Box::new(Effect::Seq(Color::ALL.into_iter().enumerate().map(slot).collect())),
        },
    )
}

/// Collected Conjuring — {2}{U}{R} sorcery. Exile your top six; you may cast up to two sorceries with mana value 3 or
/// less from among them free. The rest go to the bottom in a random order.
pub fn collected_conjuring() -> CardDefinition {
    card(
        "Collected Conjuring",
        cost(&[generic(2), u(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::ExileLinked { what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::Const(6) } },
            Effect::CastAnyOrderWithoutPaying {
                what: Selector::CardExiledWithSource,
                source_zone: Zone::Exile,
                filter: Some(R::HasCardType(CardType::Sorcery).and(R::ManaValueAtMost(3))),
                cap: Some(Value::Const(2)),
                total_mana_value: None,
                exile_after: false,
            },
            Effect::BottomInRandomOrder {
                what: Selector::EachMatching { zone: ZoneRef::Exile, filter: R::ExiledWithSource },
            },
        ]),
    )
}

/// Howltooth Hollow — hideaway 4, enters tapped. {T}: Add {B}. {B}, {T}: play the exiled card free if each player has
/// no cards in hand.
pub fn howltooth_hollow() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![etb(Effect::Hideaway { count: Value::Const(4) })],
        activated_abilities: vec![
            tap_add(Color::Black),
            ActivatedAbility {
                condition: Some(Predicate::Not(Box::new(Predicate::ForAnyPlayer {
                    who: PlayerRef::EachPlayer,
                    pred: Box::new(Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::Triggerer), Value::ONE)),
                }))),
                ..tapping(
                    cost(&[b()]),
                    Effect::Seq(vec![
                        Effect::PlayLandAmongNow { what: Selector::CardExiledWithSource },
                        Effect::CastWithoutPayingImmediate {
                            what: Selector::CardExiledWithSource,
                            source_zone: Zone::Exile,
                            exile_after: false,
                            copy: false,
                            reduce_generic: 0,
                            pay_own_cost: false,
                        },
                    ]),
                )
            },
        ],
        ..card("Howltooth Hollow", ManaCost::default(), CardType::Land, Effect::Noop)
    }
}

/// Helvault — {3} legendary artifact. {1}, {T}: exile target creature you control. {7}, {T}: one you don't. When it's
/// put into a graveyard from the battlefield, return all cards exiled with it under their owners' control.
pub fn helvault() -> CardDefinition {
    let exile = |n: u32, whose: R| {
        tapping(
            cost(&[generic(n)]),
            Effect::ExileWithSource { what: target_filtered(R::Creature.and(whose)) },
        )
    };
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        activated_abilities: vec![
            exile(1, R::ControlledByYou),
            exile(7, R::Not(Arc::new(R::ControlledByYou))),
        ],
        triggered_abilities: vec![on(
            EventKind::PermanentDied,
            EventScope::SelfSource,
            Effect::Move {
                what: Selector::EachMatching { zone: ZoneRef::Exile, filter: R::ExiledWithSource },
                to: to_battlefield(PlayerRef::OwnerOfMoved),
            },
        )],
        ..card("Helvault", cost(&[generic(3)]), CardType::Artifact, Effect::Noop)
    }
}

/// Deep Wood — {1}{G} instant, only when you've been attacked this step. Prevent all damage attacking creatures would
/// deal to you this turn.
pub fn deep_wood() -> CardDefinition {
    ambush(
        "Deep Wood",
        cost(&[generic(1), g()]),
        Effect::PreventAllDamageBetweenThisTurn { from: each(R::Creature.and(R::IsAttacking)), to: Selector::You },
    )
}

/// Assassin's Blade — {1}{B} instant, only when you've been attacked this step. Destroy target nonblack attacker.
pub fn assassins_blade() -> CardDefinition {
    ambush(
        "Assassin's Blade",
        cost(&[generic(1), b()]),
        Effect::Destroy {
            what: target_filtered(R::Creature.and(R::IsAttacking).and(R::HasColor(Color::Black).negate())),
        },
    )
}

/// Omen of Fire — {3}{R}{R} instant. Return all Islands to their owners' hands. Each player sacrifices a Plains or a
/// white permanent for each white permanent they control.
pub fn omen_of_fire() -> CardDefinition {
    let white = || R::Permanent.and(R::HasColor(Color::White));
    card(
        "Omen of Fire",
        cost(&[generic(3), r(), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Move {
                what: each(R::HasLandType(LandType::Island)),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
            Effect::EachPlayerDoes {
                who: PlayerRef::EachPlayer,
                body: Box::new(Effect::Sacrifice {
                    who: Selector::You,
                    count: Value::count(each(white().and(R::ControlledByYou))),
                    filter: R::HasLandType(LandType::Plains).or(white()),
                }),
            },
        ]),
    )
}

/// Heretic's Punishment — {4}{R} enchantment. {3}{R}: choose any target, then mill three cards; it deals damage to
/// that target equal to the greatest mana value among them.
pub fn heretics_punishment() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(3), r()]),
            Effect::Seq(vec![
                Effect::Mill { who: Selector::You, amount: Value::Const(3) },
                deal(
                    target_any(),
                    Value::ManaValueOf(Arc::new(Selector::TakeGreatestManaValue {
                        inner: Arc::new(Selector::LastMoved),
                        count: Arc::new(Value::ONE),
                    })),
                ),
            ]),
        )],
        ..card("Heretic's Punishment", cost(&[generic(4), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Brimstone Mage — {2}{R} 2/2. Level up {3}{R}. 1-2: 2/3, {T}: 1 damage to any target. 3+: 2/4, {T}: 3 damage.
pub fn brimstone_mage() -> CardDefinition {
    let at_least = |n: u32| Predicate::SourceHasCountersAtLeast { counter: CounterType::Level, n };
    let zap = |n: i32, condition: Predicate| ActivatedAbility {
        condition: Some(condition),
        ..tapping(ManaCost::default(), deal(target_any(), Value::Const(n)))
    };
    let band = |min, max, toughness| LevelBand { min, max, power: 2, toughness, keywords: vec![] };
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                sorcery_speed: true,
                ..act(
                    cost(&[generic(3), r()]),
                    Effect::AddCounter { what: Selector::This, kind: CounterType::Level, amount: Value::ONE },
                )
            },
            zap(1, Predicate::All(vec![at_least(1), Predicate::Not(Box::new(at_least(3)))])),
            zap(3, at_least(3)),
        ],
        level_bands: vec![band(1, Some(2), 3), band(3, None, 4)],
        ..creature(
            "Brimstone Mage",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Polar Kraken — {8}{U}{U}{U} 11/11 trample, enters tapped. Cumulative upkeep—Sacrifice a land.
pub fn polar_kraken() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Trample,
            Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Sacrifice(Arc::new(R::Land.and(R::ControlledByYou)))),
        ],
        static_abilities: vec![enters_tapped()],
        ..creature(
            "Polar Kraken",
            cost(&[generic(8), u(), u(), u()]),
            vec![CreatureType::Kraken],
            11,
            11,
        )
    }
}

/// Monstrous War-Leech — {3}{B}, kicker {U}. As it enters, if it was kicked, mill four cards. Its power and toughness
/// are each the greatest mana value among cards in your graveyard.
pub fn monstrous_war_leech() -> CardDefinition {
    let size = || Value::GreatestManaValueInGraveyard(PlayerRef::You);
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[u()]))],
        as_enters_effect: Some(when(
            Predicate::SpellWasKicked,
            Effect::Mill { who: Selector::You, amount: Value::Const(4) },
        )),
        static_abilities: vec![StaticAbility {
            description: "Power and toughness are each equal to the greatest mana value among cards in your graveyard.",
            effect: StaticEffect::SelfBasePtFromValue { power: size(), toughness: size() },
        }],
        ..creature(
            "Monstrous War-Leech",
            cost(&[generic(3), b()]),
            vec![CreatureType::Leech, CreatureType::Horror],
            0,
            0,
        )
    }
}

/// Gaea's Liege — {3}{G}{G}{G}. Its power and toughness are each the number of Forests you control, or the defending
/// player's while it's attacking. {T}: target land becomes a Forest until this leaves the battlefield.
pub fn gaeas_liege() -> CardDefinition {
    let forests = |who| Value::count(Selector::ControlledBy { who, filter: R::HasLandType(LandType::Forest) });
    let size = || Value::IfPred {
        pred: Box::new(is(Selector::This, R::IsAttacking)),
        then: Arc::new(forests(PlayerRef::DefendingPlayer)),
        else_: Arc::new(forests(PlayerRef::You)),
    };
    CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "Power and toughness are each equal to the number of Forests you control, or the defending \
                          player controls while this is attacking.",
            effect: StaticEffect::SelfBasePtFromValue { power: size(), toughness: size() },
        }],
        activated_abilities: vec![tapping(
            ManaCost::default(),
            Effect::BecomeBasicLand {
                what: target_filtered(R::Land),
                land_type: LandType::Forest,
                duration: Duration::WhileSourceOnBattlefield,
            },
        )],
        ..creature("Gaea's Liege", cost(&[generic(3), g(), g(), g()]), vec![CreatureType::Avatar], 0, 0)
    }
}

/// Thoughtleech — {G}{G} enchantment. Whenever an Island an opponent controls becomes tapped, you may gain 1 life.
pub fn thoughtleech() -> CardDefinition {
    let mut trigger = on(
        EventKind::Tapped,
        EventScope::OpponentControl,
        may("Gain 1 life?", Effect::GainLife { who: Selector::You, amount: Value::ONE }),
    );
    trigger.event = trigger.event.with_filter(is(Selector::TriggerSource, R::HasLandType(LandType::Island)));
    CardDefinition {
        triggered_abilities: vec![trigger],
        ..card("Thoughtleech", cost(&[g(), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Wild Swing — {3}{R} sorcery. Choose three target nonenchantment permanents. Destroy one of them at random.
pub fn wild_swing() -> CardDefinition {
    let slot = |slot: u8| {
        let mut filter = R::Permanent.and(R::Enchantment.negate());
        for other in 0..slot {
            filter = filter.and(R::OtherThanTargetSlot(other));
        }
        Arc::new(Selector::TargetFiltered { slot, filter })
    };
    card(
        "Wild Swing",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: Selector::TakeRandom {
                inner: Arc::new(Selector::Both(slot(0), Arc::new(Selector::Both(slot(1), slot(2))))),
                count: Arc::new(Value::ONE),
            },
        },
    )
}

/// Scarscale Ritual — {1}{U/B} sorcery. As an additional cost, put a -1/-1 counter on a creature you control. Draw two
/// cards.
pub fn scarscale_ritual() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::Blight { n: 1 }],
        ..card(
            "Scarscale Ritual",
            cost(&[generic(1), hybrid(Color::Blue, Color::Black)]),
            CardType::Sorcery,
            draw(2),
        )
    }
}

/// Weatherseed Totem — {3}. {T}: Add {G}. {2}{G}{G}{G}: a 5/3 green Treefolk with trample until end of turn. Put into
/// a graveyard as a creature, it returns to its owner's hand.
pub fn weatherseed_totem() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::CreatureDied,
            EventScope::SelfSource,
            Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        )],
        ..totem(
            "Weatherseed Totem",
            Color::Green,
            cost(&[generic(2), g(), g(), g()]),
            CreatureType::Treefolk,
            (5, 3),
        )
    }
}

/// Foriysian Totem — {3}. {T}: Add {R}. {4}{R}: a 4/4 red Giant with trample until end of turn. As a creature it can
/// block an additional creature each combat.
pub fn foriysian_totem() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CanBlockAdditional(1)],
        ..totem("Foriysian Totem", Color::Red, cost(&[generic(4), r()]), CreatureType::Giant, (4, 4))
    }
}

/// Murderer's Axe — {4} Equipment, +2/+2. Equip—Discard a card.
pub fn murderers_axe() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        equipped_bonus: Some(EquipBonus { power: 2, toughness: 2, ..Default::default() }),
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            discard_cost: Some((R::Any, 1)),
            ..act(
                ManaCost::default(),
                Effect::Attach { what: Selector::This, to: target_filtered(R::Creature.and(R::ControlledByYou)) },
            )
        }],
        ..card("Murderer's Axe", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Dewdrop Spy — {1}{U}{U} 2/2 flash flier. When it enters, look at the top card of target player's library.
pub fn dewdrop_spy() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![etb(Effect::LookAtTop { who: PlayerRef::Target(0), amount: Value::ONE })],
        ..creature(
            "Dewdrop Spy",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Faerie, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Draugr Thought-Thief — {2}{U} 3/2. When it enters, look at the top card of target player's library; you may put it
/// into their graveyard.
pub fn draugr_thought_thief() -> CardDefinition {
    CardDefinition {
        // The look-then-choose primitive at a life cost of 0, as Mohiam.
        triggered_abilities: vec![etb(Effect::LookTopMayPayLifeToBin {
            who: PlayerRef::ControllerOf(Arc::new(target_filtered(R::Player))),
            filter: R::Any,
            life: 0,
        })],
        ..creature(
            "Draugr Thought-Thief",
            cost(&[generic(2), u()]),
            vec![CreatureType::Zombie, CreatureType::Rogue],
            3,
            2,
        )
    }
}

/// Reckoner Shakedown — {2}{B} sorcery. Target opponent reveals their hand; you may have them discard a nonland card
/// from it. If you don't, put two +1/+1 counters on a creature or Vehicle you control.
pub fn reckoner_shakedown() -> CardDefinition {
    let mine = R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)).and(R::ControlledByYou);
    card(
        "Reckoner Shakedown",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            may(
                "Choose a nonland card for them to discard (else two +1/+1 counters)?",
                Effect::DiscardChosen {
                    from: target_filtered(R::OpponentPlayer),
                    count: Value::ONE,
                    filter: R::Nonland,
                },
            ),
            Effect::If {
                cond: Predicate::ValueAtLeast(Value::CardsDiscardedThisEffect, Value::ONE),
                then: Box::new(Effect::Noop),
                else_: Box::new(choose_one_then(
                    each(mine),
                    PlayerRef::You,
                    Effect::AddCounter {
                        what: chosen_one(),
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::Const(2),
                    },
                )),
            },
        ]),
    )
}

/// Demonic Hordes — {3}{B}{B}{B} 5/5. {T}: destroy target land. Your upkeep: unless you pay {B}{B}{B}, tap it and
/// sacrifice a land of an opponent's choice.
pub fn demonic_hordes() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tapping(
            ManaCost::default(),
            Effect::Destroy { what: target_filtered(R::Land) },
        )],
        triggered_abilities: vec![on(
            EventKind::StepBegins(TurnStep::Upkeep),
            EventScope::YourControl,
            Effect::MayPay {
                description: "Pay {B}{B}{B}, or tap Demonic Hordes and sacrifice a land?".into(),
                mana_cost: cost(&[b(), b(), b()]),
                body: Box::new(Effect::Noop),
                else_: Some(Box::new(Effect::Seq(vec![
                    Effect::Tap { what: Selector::This },
                    Effect::OpponentChoosesPermanentThen {
                        filter: R::Land.and(R::ControlledByYou),
                        body: Box::new(Effect::SacrificePermanent { what: Selector::Target(0) }),
                        chooser: None,
                        theirs: false,
                        untargeted: true,
                    },
                ]))),
            },
        )],
        ..creature("Demonic Hordes", cost(&[generic(3), b(), b(), b()]), vec![CreatureType::Demon], 5, 5)
    }
}

/// Historian's Wisdom — {2}{G} Aura on an artifact or creature. When it enters, draw a card if the host is a creature
/// with the greatest power on the battlefield. A creature host gets +2/+1.
pub fn historians_wisdom() -> CardDefinition {
    let mut enters = etb(draw(1));
    let host = || Selector::attached_to(Selector::This);
    enters.event = enters.event.with_filter(is(host(), R::Creature.and(R::HasGreatestPowerAmongAllCreatures)));
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_filter(enters)],
        ..aura(
            "Historian's Wisdom",
            cost(&[generic(2), g()]),
            R::Artifact.or(R::Creature),
            EquipBonus { power: 2, toughness: 1, ..Default::default() },
        )
    }
}

/// Warden of the First Tree — {G} 1/1 Human. {1}{W/B}: a 3/3 Human Warrior. {2}{W/B}{W/B}: a Warrior becomes a Human
/// Spirit Warrior with trample and lifelink. {3}{W/B}{W/B}{W/B}: a Spirit gets five +1/+1 counters.
pub fn warden_of_the_first_tree() -> CardDefinition {
    use CreatureType::{Human, Spirit, Warrior};
    let mana = |n: u32| {
        let mut pips = vec![generic(n)];
        pips.extend((0..n).map(|_| hybrid(Color::White, Color::Black)));
        cost(&pips)
    };
    let becomes = |creature_types| Effect::BecomeCreatureType {
        what: Selector::This,
        creature_types,
        duration: Duration::Permanent,
    };
    let gains = |keyword| Effect::GrantKeyword { what: Selector::This, keyword, duration: Duration::Permanent };
    let a = |t| is(Selector::This, R::HasCreatureType(t));
    CardDefinition {
        activated_abilities: vec![
            act(
                mana(1),
                Effect::Seq(vec![
                    becomes(vec![Human, Warrior]),
                    Effect::SetBasePT {
                        what: Selector::This,
                        power: Value::Const(3),
                        toughness: Value::Const(3),
                        duration: Duration::Permanent,
                    },
                ]),
            ),
            act(
                mana(2),
                when(
                    a(Warrior),
                    Effect::Seq(vec![
                        becomes(vec![Human, Spirit, Warrior]),
                        gains(Keyword::Trample),
                        gains(Keyword::Lifelink),
                    ]),
                ),
            ),
            act(
                mana(3),
                when(
                    a(Spirit),
                    Effect::AddCounter {
                        what: Selector::This,
                        kind: CounterType::PlusOnePlusOne,
                        amount: Value::Const(5),
                    },
                ),
            ),
        ],
        ..creature("Warden of the First Tree", cost(&[g()]), vec![Human], 1, 1)
    }
}

/// Binding Geist // Spectral Binding — {2}{U} 3/1. Attacking, target creature an opponent controls gets -2/-0 until
/// end of turn. Disturb {1}{U} into an Aura giving -2/-0.
pub fn binding_geist() -> CardDefinition {
    let front = CardDefinition {
        triggered_abilities: vec![on(
            EventKind::Attacks,
            EventScope::SelfSource,
            Effect::PumpPT {
                what: target_filtered(R::Creature.and(R::ControlledByOpponent)),
                power: Value::Const(-2),
                toughness: Value::Const(0),
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature("Binding Geist", cost(&[generic(2), u()]), vec![CreatureType::Spirit], 3, 1)
    };
    let bonus = EquipBonus { power: -2, ..Default::default() };
    disturb(front, cost(&[generic(1), u()]), "Spectral Binding", bonus)
}

/// Gutter Skulker // Gutter Shortcut — {3}{U} 3/3, unblockable while attacking alone. Disturb {3}{U} into an Aura that
/// says the same of its host.
pub fn gutter_skulker() -> CardDefinition {
    let front = CardDefinition {
        static_abilities: vec![StaticAbility {
            description: "This creature can't be blocked as long as it's attacking alone.",
            effect: StaticEffect::SelfHasKeywordWhile {
                keyword: Keyword::Unblockable,
                condition: R::IsAttackingAlone,
            },
        }],
        ..creature("Gutter Skulker", cost(&[generic(3), u()]), vec![CreatureType::Spirit], 3, 3)
    };
    let bonus = EquipBonus {
        conditional: vec![ConditionalEquipBonus {
            host_filter: R::IsAttackingAlone,
            keywords: vec![Keyword::Unblockable],
            ..Default::default()
        }],
        ..Default::default()
    };
    disturb(front, cost(&[generic(3), u()]), "Gutter Shortcut", bonus)
}

/// Verdant Crescendo — {3}{G} sorcery. Search for a basic land, onto the battlefield tapped, and your library and
/// graveyard for a Nissa, Nature's Artisan, into your hand.
pub fn verdant_crescendo() -> CardDefinition {
    card(
        "Verdant Crescendo",
        cost(&[generic(3), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Search {
                who: PlayerRef::You,
                filter: R::Land.and(R::IsBasicLand),
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
            },
            Effect::SearchZones {
                who: PlayerRef::You,
                zones: vec![Zone::Library, Zone::Graveyard],
                library_optional: false,
                filter: R::HasName("Nissa, Nature's Artisan".into()),
                to: ZoneDest::Hand(PlayerRef::You),
            },
        ]),
    )
}

/// Swift Warkite — {4}{B}{R} 4/4 flier. When it enters, you may put a creature card with mana value 3 or less from
/// your hand or graveyard onto the battlefield; it gains haste and returns to your hand at the next end step.
pub fn swift_warkite() -> CardDefinition {
    let cards = |zone| {
        Arc::new(Selector::CardsInZone {
            who: PlayerRef::You,
            zone,
            filter: R::Creature.and(R::ManaValueAtMost(3)),
        })
    };
    let pool = || Selector::Both(cards(Zone::Hand), cards(Zone::Graveyard));
    let put = choose_one_then(
        pool(),
        PlayerRef::You,
        Effect::Seq(vec![
            Effect::Move { what: chosen_one(), to: to_battlefield(PlayerRef::You) },
            Effect::GrantKeyword {
                what: Selector::LastMoved,
                keyword: Keyword::Haste,
                duration: Duration::Permanent,
            },
            Effect::DelayUntilWithCapture {
                kind: crate::effect::DelayedTriggerKind::NextEndStep,
                capture: Selector::LastMoved,
                // CR 400.7 — gone from the battlefield, it's a new object.
                body: Box::new(when(
                    is(Selector::Target(0), R::OnBattlefield),
                    Effect::Move { what: Selector::Target(0), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
                )),
            },
        ]),
    );
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(when(
            Predicate::SelectorExists(pool()),
            may("Put a creature card from your hand or graveyard onto the battlefield?", put),
        ))],
        ..creature("Swift Warkite", cost(&[generic(4), b(), r()]), vec![CreatureType::Dragon], 4, 4)
    }
}

/// Soul Seizer // Ghastly Haunting — {3}{U}{U} 1/3 flier. On combat damage to a player, you may transform it and attach
/// it to target creature that player controls: an Aura that controls its host.
pub fn soul_seizer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on(
            EventKind::DealsCombatDamageToPlayer,
            EventScope::SelfSource,
            may(
                "Transform Soul Seizer and attach it to that creature?",
                Effect::Seq(vec![
                    Effect::Transform { what: Selector::This },
                    Effect::Attach {
                        what: Selector::This,
                        to: target_filtered(R::Creature.and(R::ControlledByTriggerPlayer)),
                    },
                ]),
            ),
        )],
        back_face: Some(Box::new(CardDefinition {
            color_indicator: vec![Color::Blue],
            static_abilities: vec![control_enchanted()],
            ..aura("Ghastly Haunting", ManaCost::default(), R::Creature, EquipBonus::default())
        })),
        ..creature("Soul Seizer", cost(&[generic(3), u(), u()]), vec![CreatureType::Spirit], 1, 3)
    }
}

/// Skin Invasion // Skin Shedder — {R} Aura: its host attacks each combat if able. When the host dies, this returns
/// transformed under your control, a 3/4 Insect Horror.
pub fn skin_invasion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::CreatureDied,
            EventScope::EnchantedBySource,
            Effect::ExileSelfReturnTransformed,
        )],
        back_face: Some(Box::new(CardDefinition {
            color_indicator: vec![Color::Red],
            ..creature(
                "Skin Shedder",
                ManaCost::default(),
                vec![CreatureType::Insect, CreatureType::Horror],
                3,
                4,
            )
        })),
        ..aura(
            "Skin Invasion",
            cost(&[r()]),
            R::Creature,
            EquipBonus { keywords: vec![Keyword::MustAttack], ..Default::default() },
        )
    }
}

/// "Choose a [`filter`] card name. Search [`who`]'s graveyard, hand, and library for up to `count` cards with that
/// name and exile them. That player shuffles, then [`theirs`]" — X the cards exiled from their hand this way.
fn extract(who: PlayerRef, count: u32, filter: R, theirs: Effect) -> Effect {
    Effect::NameCardThenExileFromZones { who, count, filter, per_hand_card: Box::new(theirs) }
}

fn draw_x() -> Effect {
    Effect::Draw { who: Selector::You, amount: Value::XFromCost }
}

/// Necromentia — {1}{B}{B} sorcery. Name a card other than a basic land; exile every one from target opponent's
/// graveyard, hand and library. They create a 2/2 black Zombie for each exiled from their hand.
pub fn necromentia() -> CardDefinition {
    let zombie = TokenDefinition {
        name: "Zombie".into(),
        power: 2,
        toughness: 2,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Black],
        subtypes: Subtypes { creature_types: vec![CreatureType::Zombie], ..Default::default() },
        ..Default::default()
    };
    let raise = Effect::CreateToken { who: PlayerRef::You, count: Value::XFromCost, definition: Arc::new(zombie) };
    card(
        "Necromentia",
        cost(&[generic(1), b(), b()]),
        CardType::Sorcery,
        on_target_opponent(extract(PlayerRef::Target(0), u32::MAX, R::IsBasicLand.negate(), raise)),
    )
}

/// Lost Legacy — {1}{B}{B} sorcery. Name a nonartifact, nonland card; exile every one from target player's graveyard,
/// hand and library. They draw a card for each exiled from their hand.
pub fn lost_legacy() -> CardDefinition {
    let who = PlayerRef::ControllerOf(Arc::new(target_filtered(R::Player)));
    card(
        "Lost Legacy",
        cost(&[generic(1), b(), b()]),
        CardType::Sorcery,
        extract(who, u32::MAX, R::Nonland.and(R::Artifact.negate()), draw_x()),
    )
}

/// The Stone Brain — {2} legendary artifact. {2}, {T}, exile it: name a card; exile up to four from target opponent's
/// graveyard, hand and library. They draw a card for each exiled from their hand. Sorcery speed.
pub fn the_stone_brain() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        activated_abilities: vec![ActivatedAbility {
            exile_self_cost: true,
            sorcery_speed: true,
            ..tapping(
                cost(&[generic(2)]),
                on_target_opponent(extract(PlayerRef::Target(0), 4, R::Any, draw_x())),
            )
        }],
        ..card("The Stone Brain", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Illicit Auction — {3}{R}{R} sorcery. The players bid life, from your 0, for control of target creature.
pub fn illicit_auction() -> CardDefinition {
    card(
        "Illicit Auction",
        cost(&[generic(3), r(), r()]),
        CardType::Sorcery,
        Effect::LifeBidding {
            then: Box::new(Effect::GainControl {
                what: target_filtered(R::Creature),
                to: None,
                duration: Duration::Permanent,
            }),
            opens_at_zero: true,
        },
    )
}
