//! EDHREC-ranked Commander cards no list had yet (ranks 22,000-23,100):
//! commons that need no new mechanic. Tests in
//! `tests/recent_b/cmdr_dec22_n.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LevelBand,
    SelectionRequirement as R, Selector, SoulbondBonus, StaticAbility, Subtypes, Supertype, TokenDefinition,
    TriggeredAbility, Zone,
};
use crate::effect::shortcut::{
    blocks, boast, control_enchanted, etb, exploit, magecraft_self_untap, on_attack, target_filtered,
};
use crate::effect::{
    Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, ManaSymbol, b, cost, g, generic, hybrid, phyrexian, r, u, w, x};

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

fn permanent(name: &'static str, mana: ManaCost, kind: CardType) -> CardDefinition {
    card(name, mana, kind, Effect::Noop)
}

fn token(name: &str, p: i32, t: i32, colors: Vec<Color>, types: Vec<CreatureType>) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn mint(count: Value, definition: TokenDefinition) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count,
        definition: Arc::new(definition),
    }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn gain(n: i32) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount: Value::Const(n),
    }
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
    Effect::GrantKeyword {
        what,
        keyword,
        duration: Duration::EndOfTurn,
    }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

fn act(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        mana_cost: mana,
        effect,
        ..Default::default()
    }
}

fn up_to(max: u8, filter: R, effect: Effect) -> Effect {
    Effect::ApplyToTargets {
        max_targets: max,
        min_targets: 0,
        filter,
        effect: Box::new(effect),
    }
}

fn to_hand(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
    }
}

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

fn back(name: &'static str, colors: Vec<Color>, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        color_indicator: colors,
        ..creature(name, ManaCost::default(), types, p, t)
    }
}

fn your_graveyard_count(filter: R) -> Value {
    Value::CardsInGraveyardMatching {
        who: PlayerRef::You,
        filter,
    }
}

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn aura(name: &'static str, mana: ManaCost, enchant: R, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        equipped_bonus: Some(bonus),
        ..card(
            name,
            mana,
            CardType::Enchantment,
            Effect::Attach {
                what: Selector::This,
                to: target_filtered(enchant),
            },
        )
    }
}

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

fn target_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))
}

fn equipment(name: &'static str, mana: ManaCost, equip: ManaCost, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(equip)],
        equipped_bonus: Some(bonus),
        ..permanent(name, mana, CardType::Artifact)
    }
}

fn hits_player(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
        effect,
    }
}

fn creature_of(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

fn saproling() -> TokenDefinition {
    token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling])
}

fn dig(count: i32, filter: R) -> LookPick {
    LookPick {
        who: PlayerRef::You,
        count: Value::Const(count),
        pick_filter: Some(filter),
        optional: true,
        rest_bottom_random: true,
        ..Default::default()
    }
}

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
    }
}

fn onto_battlefield(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Battlefield {
            controller: PlayerRef::You,
            tapped: false,
        },
    }
}

fn level_up(mana: ManaCost) -> ActivatedAbility {
    ActivatedAbility {
        sorcery_speed: true,
        ..act(
            mana,
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Level,
                amount: Value::ONE,
            },
        )
    }
}

fn opposing(f: R) -> Selector {
    target_filtered(f.and(R::ControlledByOpponent))
}

fn blocks_or_blocked(effect: Effect) -> Vec<TriggeredAbility> {
    [EventKind::Blocks, EventKind::BecomesBlocked]
        .into_iter()
        .map(|kind| TriggeredAbility {
            event: EventSpec::new(kind, EventScope::SelfSource),
            effect: effect.clone(),
        })
        .collect()
}

fn enters_with(counter: CounterType, n: Value) -> Option<(CounterType, Value)> {
    Some((counter, n))
}

fn mana_value_at_most(n: i32) -> Predicate {
    Predicate::ValueAtMost(Value::ManaValueOf(Arc::new(Selector::Target(0))), Value::Const(n))
}

fn wall_off() -> Vec<TriggeredAbility> {
    vec![etb(Effect::Tap { what: enchanted() })]
}

/// Elgaud Shieldmate — {3}{U} 2/3 soulbond. Paired: both have hexproof.
pub fn elgaud_shieldmate() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Soulbond],
        soulbond_bonus: Some(SoulbondBonus {
            keywords: vec![Keyword::Hexproof],
            ..Default::default()
        }),
        ..creature(
            "Elgaud Shieldmate",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            3,
        )
    }
}

/// Pathbreaker Wurm — {4}{G}{G} 6/4 soulbond. Paired: both have trample.
pub fn pathbreaker_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Soulbond],
        soulbond_bonus: Some(SoulbondBonus {
            keywords: vec![Keyword::Trample],
            ..Default::default()
        }),
        ..creature("Pathbreaker Wurm", cost(&[generic(4), g(), g()]), vec![CreatureType::Wurm], 6, 4)
    }
}

/// Chained Brute — {1}{R} 4/3 that doesn't untap. {1}, sacrifice another creature: untap it, on your turn.
pub fn chained_brute() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature doesn't untap during your untap step.",
            StaticEffect::PreventUntap {
                applies_to: Selector::This,
            },
        )],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            condition: Some(Predicate::IsTurnOf(PlayerRef::You)),
            ..act(
                cost(&[generic(1)]),
                Effect::Untap {
                    what: Selector::This,
                    up_to: None,
                },
            )
        }],
        ..creature("Chained Brute", cost(&[generic(1), r()]), vec![CreatureType::Devil], 4, 3)
    }
}

/// Animate Wall — {W} Aura. Enchanted Wall attacks as though it had no defender.
pub fn animate_wall() -> CardDefinition {
    aura(
        "Animate Wall",
        cost(&[w()]),
        R::Permanent.and(creature_of(CreatureType::Wall)),
        EquipBonus {
            keywords: vec![Keyword::AttacksAsThoughNoDefender],
            ..Default::default()
        },
    )
}

/// Eaten by Spiders — {2}{G}. Destroy target flier and all Equipment attached to it.
pub fn eaten_by_spiders() -> CardDefinition {
    let flier = || target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying)));
    card(
        "Eaten by Spiders",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: Selector::MatchingAmong {
                    inner: Arc::new(Selector::AttachedToMe(Arc::new(flier()))),
                    filter: R::HasArtifactSubtype(ArtifactSubtype::Equipment),
                },
            },
            Effect::Destroy { what: flier() },
        ]),
    )
}

/// Drag to the Bottom — {2}{B}{B}. Domain — each creature gets −X/−X, X one plus your basic land types.
pub fn drag_to_the_bottom() -> CardDefinition {
    let shrink = || {
        Value::Negate(Arc::new(Value::Sum(vec![
            Value::ONE,
            Value::DomainCount(PlayerRef::You),
        ])))
    };
    card(
        "Drag to the Bottom",
        cost(&[generic(2), b(), b()]),
        CardType::Sorcery,
        Effect::PumpPT {
            what: each(R::Creature),
            power: shrink(),
            toughness: shrink(),
            duration: Duration::EndOfTurn,
        },
    )
}

/// Insectoid Exterminator — {2}{B} 2/2 flier. Disappear — your end step: scry 1 if a permanent left you.
pub fn insectoid_exterminator() -> CardDefinition {
    let mut watch = step(
        TurnStep::End,
        EventScope::YourControl,
        Effect::Scry {
            who: PlayerRef::You,
            amount: Value::ONE,
        },
    );
    watch.event = watch.event.with_filter(Predicate::RevoltActive { who: PlayerRef::You });
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![watch],
        ..creature(
            "Insectoid Exterminator",
            cost(&[generic(2), b()]),
            vec![CreatureType::Insect, CreatureType::Mutant],
            2,
            2,
        )
    }
}

/// Shepherd of Heroes — {4}{W} 3/4 flier. ETB: 2 life for each creature in your party.
pub fn shepherd_of_heroes() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Times(Arc::new(Value::Const(2)), Arc::new(Value::PartyCount)),
        })],
        ..creature(
            "Shepherd of Heroes",
            cost(&[generic(4), w()]),
            vec![CreatureType::Angel, CreatureType::Cleric],
            3,
            4,
        )
    }
}

/// Metalspinner's Puzzleknot — {2}. ETB, and {2}{B} with a sacrifice: draw a card, lose 1 life.
pub fn metalspinners_puzzleknot() -> CardDefinition {
    let trade = || {
        Effect::Seq(vec![
            draw(1),
            Effect::LoseLife {
                who: Selector::You,
                amount: Value::ONE,
            },
        ])
    };
    CardDefinition {
        triggered_abilities: vec![etb(trade())],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(cost(&[generic(2), b()]), trade())
        }],
        ..permanent("Metalspinner's Puzzleknot", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Acid-Spewer Dragon — {5}{B} 3/3 flying, deathtouch, megamorph {5}{B}{B}. Turned up: +1/+1 counters on
/// your other Dragons.
pub fn acid_spewer_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::Deathtouch,
            Keyword::Megamorph(cost(&[generic(5), b(), b()])),
        ],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::TurnedFaceUp, EventScope::SelfSource),
            effect: counters(
                each(yours(
                    R::Creature
                        .and(creature_of(CreatureType::Dragon))
                        .and(R::OtherThanSource),
                )),
                1,
            ),
        }],
        ..creature("Acid-Spewer Dragon", cost(&[generic(5), b()]), vec![CreatureType::Dragon], 3, 3)
    }
}

/// Molder — {X}{G}. Destroy target artifact or enchantment with mana value X, no regeneration; gain X.
pub fn molder() -> CardDefinition {
    card(
        "Molder",
        cost(&[x(), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::DestroyNoRegen {
                what: target_filtered(R::Artifact.or(R::Enchantment).and(R::ManaValueExactlyXFromCost)),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::XFromCost,
            },
        ]),
    )
}

/// Hellion Eruption — {5}{R}. Sacrifice all your creatures; that many 4/4 Hellions.
pub fn hellion_eruption() -> CardDefinition {
    card(
        "Hellion Eruption",
        cost(&[generic(5), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::SacrificeAllMatching {
                who: Selector::You,
                filter: R::Creature,
            },
            mint(
                Value::SacrificedThisResolutionBy {
                    who: PlayerRef::You,
                    filter: R::Any,
                },
                hellion(),
            ),
        ]),
    )
}

fn hellion() -> TokenDefinition {
    token("Hellion", 4, 4, vec![Color::Red], vec![CreatureType::Hellion])
}

/// Jousting Lance — {2} Equipment, equip {3}. +2/+0; first strike on your turn.
pub fn jousting_lance() -> CardDefinition {
    equipment(
        "Jousting Lance",
        cost(&[generic(2)]),
        cost(&[generic(3)]),
        EquipBonus {
            power: 2,
            during_your_turn_keywords: vec![Keyword::FirstStrike],
            ..Default::default()
        },
    )
}

/// Blightreaper Thallid // Blightsower Thallid — {1}{B} 2/2. {3}{G/P}: transform, sorcery speed. Back: 3/3,
/// transforms into this or dies: a Phyrexian Saproling.
pub fn blightreaper_thallid() -> CardDefinition {
    let seed = || {
        mint(
            Value::ONE,
            token(
                "Phyrexian Saproling",
                1,
                1,
                vec![Color::Green],
                vec![CreatureType::Phyrexian, CreatureType::Saproling],
            ),
        )
    };
    let sower = CardDefinition {
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
                effect: seed(),
            },
            crate::effect::shortcut::on_dies(seed()),
        ],
        ..back(
            "Blightsower Thallid",
            vec![Color::Black, Color::Green],
            vec![CreatureType::Phyrexian, CreatureType::Fungus],
            3,
            3,
        )
    };
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(
                cost(&[generic(3), phyrexian(Color::Green)]),
                Effect::Transform { what: Selector::This },
            )
        }],
        back_face: Some(Box::new(sower)),
        ..creature("Blightreaper Thallid", cost(&[generic(1), b()]), vec![CreatureType::Fungus], 2, 2)
    }
}

/// Thraben Gargoyle // Stonewing Antagonizer — {1} 2/2 defender; {6}: transform. Back: 4/2 flier.
pub fn thraben_gargoyle() -> CardDefinition {
    let artifact = || vec![CardType::Artifact, CardType::Creature];
    let antagonizer = CardDefinition {
        card_types: artifact(),
        keywords: vec![Keyword::Flying],
        ..back(
            "Stonewing Antagonizer",
            vec![],
            vec![CreatureType::Gargoyle, CreatureType::Horror],
            4,
            2,
        )
    };
    CardDefinition {
        card_types: artifact(),
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![act(
            cost(&[generic(6)]),
            Effect::Transform { what: Selector::This },
        )],
        back_face: Some(Box::new(antagonizer)),
        ..creature("Thraben Gargoyle", cost(&[generic(1)]), vec![CreatureType::Gargoyle], 2, 2)
    }
}

/// Draugr Recruiter — {3}{B} 3/3. Boast — {3}{B}: return a creature card from your graveyard to hand.
pub fn draugr_recruiter() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![boast(
            cost(&[generic(3), b()]),
            to_hand(target_filtered(R::Creature.and(R::InYourGraveyard))),
        )],
        ..creature(
            "Draugr Recruiter",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie, CreatureType::Cleric],
            3,
            3,
        )
    }
}

/// Extinguish the Light — {2}{B}{B}. Destroy target creature or planeswalker; gain 3 if its mana value was
/// 3 or less.
pub fn extinguish_the_light() -> CardDefinition {
    card(
        "Extinguish the Light",
        cost(&[generic(2), b(), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature.or(R::Planeswalker)),
            },
            when(mana_value_at_most(3), gain(3)),
        ]),
    )
}

/// Radha's Firebrand — {1}{R} 3/1. Attacks: a weaker defending creature can't block. Domain — {5}{R}: +2/+2,
/// {1} less per basic land type, once a turn.
pub fn radhas_firebrand() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(grant_eot(
            target_filtered(
                R::Creature
                    .and(R::ControlledByDefendingPlayer)
                    .and(R::PowerLessThanSource),
            ),
            Keyword::CantBlock,
        ))],
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            cost_reduction_value: Some(Value::DomainCount(PlayerRef::You)),
            ..act(cost(&[generic(5), r()]), pump(Selector::This, 2, 2))
        }],
        ..creature(
            "Radha's Firebrand",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            1,
        )
    }
}

/// Thrull Retainer — {B} Aura. +1/+1; sacrifice it: regenerate enchanted creature.
pub fn thrull_retainer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(ManaCost::default(), Effect::Regenerate { what: enchanted() })
        }],
        ..aura(
            "Thrull Retainer",
            cost(&[b()]),
            R::Creature,
            EquipBonus {
                power: 1,
                toughness: 1,
                ..Default::default()
            },
        )
    }
}

/// Hellion Crucible — land. {T}: {C}. {1}{R}, {T}: a pressure counter; with two and a sacrifice, a hasty 4/4.
pub fn hellion_crucible() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    ManaCost::default(),
                    Effect::AddMana {
                        who: PlayerRef::You,
                        pool: ManaPayload::Colorless(Value::ONE),
                    },
                )
            },
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[generic(1), r()]),
                    Effect::AddCounter {
                        what: Selector::This,
                        kind: CounterType::Pressure,
                        amount: Value::ONE,
                    },
                )
            },
            ActivatedAbility {
                tap_cost: true,
                sac_cost: true,
                remove_counter_cost: Some((CounterType::Pressure, 2)),
                ..act(
                    cost(&[generic(1), r()]),
                    mint(
                        Value::ONE,
                        TokenDefinition {
                            keywords: vec![Keyword::Haste],
                            ..hellion()
                        },
                    ),
                )
            },
        ],
        ..permanent("Hellion Crucible", ManaCost::default(), CardType::Land)
    }
}

/// Junkyard Genius — {1}{B}{R} 2/2. ETB: a tapped Powerstone. {1}{B}{R}, sacrifice another creature or
/// artifact: your other creatures get +1/+0, menace and haste.
pub fn junkyard_genius() -> CardDefinition {
    let others = || each(yours(R::Creature.and(R::OtherThanSource)));
    CardDefinition {
        triggered_abilities: vec![etb(mint(
            Value::ONE,
            TokenDefinition {
                tapped: true,
                ..crabomination_base::tokens::powerstone_token()
            },
        ))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature.or(R::Artifact), 1)),
            ..act(
                cost(&[generic(1), b(), r()]),
                Effect::Seq(vec![
                    pump(others(), 1, 0),
                    grant_eot(others(), Keyword::Menace),
                    grant_eot(others(), Keyword::Haste),
                ]),
            )
        }],
        ..creature(
            "Junkyard Genius",
            cost(&[generic(1), b(), r()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            2,
            2,
        )
    }
}

/// Volition Reins — {3}{U}{U}{U} Aura on a permanent. ETB: untap it if tapped. You control it.
pub fn volition_reins() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![control_enchanted()],
        triggered_abilities: vec![crate::effect::shortcut::recheck_filter(TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource)
                .with_filter(Predicate::EntityMatches { what: enchanted(), filter: R::Tapped }),
            effect: Effect::Untap { what: enchanted(), up_to: None },
        })],
        ..aura(
            "Volition Reins",
            cost(&[generic(3), u(), u(), u()]),
            R::Permanent,
            EquipBonus::default(),
        )
    }
}

/// Arm the Cathars — {1}{W}{W}. +3/+3, up to one other +2/+2, up to one other +1/+1; all gain vigilance.
pub fn arm_the_cathars() -> CardDefinition {
    let arm = |slot: u8, n: i32| {
        let mut filter = R::Creature;
        for other in 0..slot {
            filter = filter.and(R::OtherThanTargetSlot(other));
        }
        Effect::Seq(vec![
            pump(Selector::TargetFiltered { slot, filter }, n, n),
            grant_eot(Selector::Target(slot), Keyword::Vigilance),
        ])
    };
    card(
        "Arm the Cathars",
        cost(&[generic(1), w(), w()]),
        CardType::Sorcery,
        Effect::OptionalTargets {
            min: 1,
            body: Box::new(Effect::Seq(vec![arm(0, 3), arm(1, 2), arm(2, 1)])),
        },
    )
}

/// Ooze Garden — {1}{G}. {1}{G}, sacrifice a non-Ooze creature: an X/X Ooze, X its power, sorcery speed.
pub fn ooze_garden() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Creature.and(creature_of(CreatureType::Ooze).negate()), 1)),
            ..act(
                cost(&[generic(1), g()]),
                mint(
                    Value::ONE,
                    TokenDefinition {
                        dynamic_pt: Some((Value::SacrificedPower, Value::SacrificedPower)),
                        ..token("Ooze", 0, 0, vec![Color::Green], vec![CreatureType::Ooze])
                    },
                ),
            )
        }],
        ..permanent("Ooze Garden", cost(&[generic(1), g()]), CardType::Enchantment)
    }
}

/// Expendable Lackey — {U} 1/1. {1}{U}, exile from graveyard: an unblockable 1/1 Fish, sorcery speed.
pub fn expendable_lackey() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_self_cost: true,
            sorcery_speed: true,
            ..act(
                cost(&[generic(1), u()]),
                mint(
                    Value::ONE,
                    TokenDefinition {
                        keywords: vec![Keyword::Unblockable],
                        ..token("Fish", 1, 1, vec![Color::Blue], vec![CreatureType::Fish])
                    },
                ),
            )
        }],
        ..creature(
            "Expendable Lackey",
            cost(&[u()]),
            vec![CreatureType::Human, CreatureType::Citizen],
            1,
            1,
        )
    }
}

/// Sheoldred's Restoration — {3}{B}, kicker {2}{W}. Reanimate from your graveyard; gain its mana value if
/// kicked, else lose that much. Exiles itself.
pub fn sheoldreds_restoration() -> CardDefinition {
    let price = || Value::ManaValueOf(Arc::new(Selector::Target(0)));
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(2), w()]))],
        exile_on_resolve: true,
        ..card(
            "Sheoldred's Restoration",
            cost(&[generic(3), b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                onto_battlefield(target_filtered(R::Creature.and(R::InYourGraveyard))),
                Effect::If {
                    cond: Predicate::SpellWasKicked,
                    then: Box::new(Effect::GainLife {
                        who: Selector::You,
                        amount: price(),
                    }),
                    else_: Box::new(Effect::LoseLife {
                        who: Selector::You,
                        amount: price(),
                    }),
                },
            ]),
        )
    }
}

/// Hovel Hurler — {3}{R/W}{R/W} 6/7 with two −1/−1 counters. {R/W}{R/W}, remove a counter: another of your
/// creatures gets +1/+0 and flying, sorcery speed.
pub fn hovel_hurler() -> CardDefinition {
    let rw = || hybrid(Color::Red, Color::White);
    CardDefinition {
        enters_with_counters: enters_with(CounterType::MinusOneMinusOne, Value::Const(2)),
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            remove_counter_among_filter: Some((None, 1, R::IsSource)),
            ..act(
                cost(&[rw(), rw()]),
                Effect::Seq(vec![
                    pump(target_filtered(yours(R::Creature.and(R::OtherThanSource))), 1, 0),
                    grant_eot(Selector::Target(0), Keyword::Flying),
                ]),
            )
        }],
        ..creature(
            "Hovel Hurler",
            cost(&[generic(3), rw(), rw()]),
            vec![CreatureType::Giant, CreatureType::Warrior],
            6,
            7,
        )
    }
}

/// Stampeding Elk Herd — {3}{G}{G} 5/5. Formidable — attacks: your creatures gain trample.
pub fn stampeding_elk_herd() -> CardDefinition {
    let mut stampede = on_attack(grant_eot(each(yours(R::Creature)), Keyword::Trample));
    stampede.event = stampede.event.with_filter(Predicate::FormidableActive { who: PlayerRef::You });
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(crate::effect::shortcut::intervening_if(stampede))],
        ..creature(
            "Stampeding Elk Herd",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Elk],
            5,
            5,
        )
    }
}

/// Golgari Raiders — {3}{G} 0/0 haste. Undergrowth — a +1/+1 counter per creature card in your graveyard.
pub fn golgari_raiders() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        enters_with_counters: enters_with(CounterType::PlusOnePlusOne, your_graveyard_count(R::Creature)),
        ..creature(
            "Golgari Raiders",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elf, CreatureType::Warrior],
            0,
            0,
        )
    }
}

/// Goblin Barrage — {3}{R}, kicker sacrifice an artifact or Goblin. 4 to a creature; kicked, 4 to a player
/// or planeswalker too.
pub fn goblin_barrage() -> CardDefinition {
    let volley = || deal(target_filtered(R::Creature), Value::Const(4));
    CardDefinition {
        kicker_action_cost: Some(AdditionalCastCost::SacrificePermanent {
            filter: R::Artifact.or(creature_of(CreatureType::Goblin)),
            count: 1,
        }),
        ..card(
            "Goblin Barrage",
            cost(&[generic(3), r()]),
            CardType::Sorcery,
            Effect::If {
                cond: Predicate::SpellWasKicked,
                then: Box::new(Effect::Seq(vec![
                    volley(),
                    deal(
                        Selector::TargetFiltered {
                            slot: 1,
                            filter: R::Player.or(R::Planeswalker),
                        },
                        Value::Const(4),
                    ),
                ])),
                else_: Box::new(volley()),
            },
        )
    }
}

/// Warm Welcome — {2}{G}. Dig five for a creature card; a 1/1 green and white Citizen.
pub fn warm_welcome() -> CardDefinition {
    card(
        "Warm Welcome",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::LookPickToHand(Box::new(dig(5, R::Creature))),
            mint(
                Value::ONE,
                token(
                    "Citizen",
                    1,
                    1,
                    vec![Color::Green, Color::White],
                    vec![CreatureType::Citizen],
                ),
            ),
        ]),
    )
}

/// Skywise Teachings — {3}{U}. You cast a noncreature spell: may pay {1}{U} for a 2/2 flying Djinn Monk.
pub fn skywise_teachings() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::on_cast_noncreature(Effect::MayPay {
            description: "Pay {1}{U} for a 2/2 flying Djinn Monk?".into(),
            mana_cost: cost(&[generic(1), u()]),
            body: Box::new(mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Flying],
                    ..token(
                        "Djinn Monk",
                        2,
                        2,
                        vec![Color::Blue],
                        vec![CreatureType::Djinn, CreatureType::Monk],
                    )
                },
            )),
            else_: None,
        })],
        ..permanent("Skywise Teachings", cost(&[generic(3), u()]), CardType::Enchantment)
    }
}

/// Possessed Skaab — {3}{U}{B} 3/2. ETB: return an instant, sorcery or creature card to hand. Dies: exiled.
pub fn possessed_skaab() -> CardDefinition {
    CardDefinition {
        dies_to_exile: true,
        triggered_abilities: vec![etb(to_hand(target_filtered(
            R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)).or(R::Creature).and(R::InYourGraveyard),
        )))],
        ..creature("Possessed Skaab", cost(&[generic(3), u(), b()]), vec![CreatureType::Zombie], 3, 2)
    }
}

/// Spined Tyrranax — {4}{G} 5/5. Your combat: may pay {2}{G}; when you do, a +1/+1 counter and trample.
pub fn spined_tyrranax() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::BeginCombat,
            EventScope::YourControl,
            Effect::MayPay {
                description: "Pay {2}{G} for a +1/+1 counter and trample?".into(),
                mana_cost: cost(&[generic(2), g()]),
                body: Box::new(Effect::ReflexiveTrigger {
                    body: Box::new(Effect::Seq(vec![
                        counters(target_filtered(R::Creature), 1),
                        grant_eot(Selector::Target(0), Keyword::Trample),
                    ])),
                }),
                else_: None,
            },
        )],
        ..creature(
            "Spined Tyrranax",
            cost(&[generic(4), g()]),
            vec![CreatureType::Dinosaur, CreatureType::Beast],
            5,
            5,
        )
    }
}

/// Thorn Lieutenant — {1}{G} 2/3. Targeted by an opponent: a 1/1 Elf Warrior. {5}{G}: +4/+4.
pub fn thorn_lieutenant() -> CardDefinition {
    let kin = || vec![CreatureType::Elf, CreatureType::Warrior];
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::SelfSource).caused_by(R::ControlledByOpponent),
            effect: mint(Value::ONE, token("Elf Warrior", 1, 1, vec![Color::Green], kin())),
        }],
        activated_abilities: vec![act(cost(&[generic(5), g()]), pump(Selector::This, 4, 4))],
        ..creature("Thorn Lieutenant", cost(&[generic(1), g()]), kin(), 2, 3)
    }
}

/// Mightstone's Animation — {3}{U} Aura on an artifact. ETB: draw. It's also a 4/4 creature.
pub fn mightstones_animation() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draw(1))],
        ..aura(
            "Mightstone's Animation",
            cost(&[generic(3), u()]),
            R::Artifact,
            EquipBonus {
                set_base_pt: Some((4, 4)),
                add_card_types: vec![CardType::Creature],
                ..Default::default()
            },
        )
    }
}

/// Waterknot — {1}{U}{U} Aura. ETB: tap enchanted creature. It doesn't untap in its controller's untap step.
pub fn waterknot() -> CardDefinition {
    CardDefinition {
        triggered_abilities: wall_off(),
        static_abilities: vec![static_ab(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap { applies_to: enchanted() },
        )],
        ..aura(
            "Waterknot",
            cost(&[generic(1), u(), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Trial of Knowledge — {3}{U}. ETB: draw three, discard one. A Cartouche of yours enters: back to hand.
pub fn trial_of_knowledge() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Seq(vec![
                draw(3),
                Effect::Discard {
                    who: Selector::You,
                    amount: Value::ONE,
                    random: false,
                },
            ])),
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                    Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Cartouche),
                    },
                ),
                effect: to_hand(Selector::This),
            },
        ],
        ..permanent("Trial of Knowledge", cost(&[generic(3), u()]), CardType::Enchantment)
    }
}

/// Allied Assault — {2}{W}. Up to two creatures each get +X/+X, X your party.
pub fn allied_assault() -> CardDefinition {
    card(
        "Allied Assault",
        cost(&[generic(2), w()]),
        CardType::Instant,
        up_to(
            2,
            R::Creature,
            Effect::PumpPT {
                what: Selector::Target(0),
                power: Value::PartyCount,
                toughness: Value::PartyCount,
                duration: Duration::EndOfTurn,
            },
        ),
    )
}

/// Celestial Regulator — {1}{W}{U} 2/3 flier. ETB: tap a creature you don't control; with a counter among
/// your creatures, it stays tapped.
pub fn celestial_regulator() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Tap {
                what: target_filtered(R::Creature.and(R::ControlledByYou.negate())),
            },
            when(
                Predicate::SelectorExists(each(yours(R::Creature.and(R::HasNoCounters.negate())))),
                Effect::SkipNextUntap {
                    what: Selector::Target(0),
                },
            ),
        ]))],
        ..creature(
            "Celestial Regulator",
            cost(&[generic(1), w(), u()]),
            vec![CreatureType::Angel, CreatureType::Advisor],
            2,
            3,
        )
    }
}

/// Shockmaw Dragon — {4}{R}{R} 4/4 flier. Connects: 1 damage to each creature that player controls.
pub fn shockmaw_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![hits_player(deal(
            Selector::ControlledBy {
                who: PlayerRef::Target(0),
                filter: R::Creature,
            },
            Value::ONE,
        ))],
        ..creature(
            "Shockmaw Dragon",
            cost(&[generic(4), r(), r()]),
            vec![CreatureType::Dragon],
            4,
            4,
        )
    }
}

/// Chub Toad — {2}{G} 1/1. Blocks or becomes blocked: +2/+2.
pub fn chub_toad() -> CardDefinition {
    CardDefinition {
        triggered_abilities: blocks_or_blocked(pump(Selector::This, 2, 2)),
        ..creature("Chub Toad", cost(&[generic(2), g()]), vec![CreatureType::Frog], 1, 1)
    }
}

/// Witch's Vengeance — {1}{B}{B}. Creatures of a chosen type get −3/−3.
pub fn witchs_vengeance() -> CardDefinition {
    card(
        "Witch's Vengeance",
        cost(&[generic(1), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::NameCreatureType { what: Selector::This },
            pump(each(R::Creature.and(R::IsSourceChosenCreatureType)), -3, -3),
        ]),
    )
}

/// Taunting Challenge — {1}{G}{G}. Everything able to block target creature this turn does.
pub fn taunting_challenge() -> CardDefinition {
    card(
        "Taunting Challenge",
        cost(&[generic(1), g(), g()]),
        CardType::Sorcery,
        grant_eot(target_filtered(R::Creature), Keyword::AllMustBlock),
    )
}

/// Baffling End — {1}{W}. ETB: exile an opponent's creature with mana value 3 or less. Leaves: target
/// opponent gets a 3/3 trampling Dinosaur.
pub fn baffling_end() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Exile {
                what: opposing(R::Creature.and(R::ManaValueAtMost(3))),
            }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
                effect: Effect::TargetPlayerThen {
                    filter: R::OpponentPlayer,
                    then: Box::new(Effect::CreateToken {
                        who: PlayerRef::Target(0),
                        count: Value::ONE,
                        definition: Arc::new(TokenDefinition {
                            keywords: vec![Keyword::Trample],
                            ..token("Dinosaur", 3, 3, vec![Color::Green], vec![CreatureType::Dinosaur])
                        }),
                    }),
                },
            },
        ],
        ..permanent("Baffling End", cost(&[generic(1), w()]), CardType::Enchantment)
    }
}

/// Meglonoth — {3}{R}{G}{W} 6/6 vigilance, trample. Blocks a creature: its power to that creature's
/// controller.
pub fn meglonoth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance, Keyword::Trample],
        triggered_abilities: vec![blocks(Effect::ForEach {
            // Once for each creature it blocks (ruling).
            selector: Selector::BlockedAttacker,
            body: Box::new(deal(
                Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::TriggerSource))),
                Value::PowerOf(Arc::new(Selector::This)),
            )),
        })],
        ..creature(
            "Meglonoth",
            cost(&[generic(3), r(), g(), w()]),
            vec![CreatureType::Beast],
            6,
            6,
        )
    }
}

/// Vigorspore Wurm — {5}{G} 6/4, at most one blocker. Undergrowth — ETB: vigilance and +X/+X, X your
/// graveyard's creature cards.
pub fn vigorspore_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByMoreThanOne],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            grant_eot(target_filtered(R::Creature), Keyword::Vigilance),
            Effect::PumpPT {
                what: Selector::Target(0),
                power: your_graveyard_count(R::Creature),
                toughness: your_graveyard_count(R::Creature),
                duration: Duration::EndOfTurn,
            },
        ]))],
        ..creature("Vigorspore Wurm", cost(&[generic(5), g()]), vec![CreatureType::Wurm], 6, 4)
    }
}

/// Lightning Shrieker — {4}{R} 5/5 flying, trample, haste. End step: its owner shuffles it in.
pub fn lightning_shrieker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample, Keyword::Haste],
        triggered_abilities: vec![step(
            TurnStep::End,
            EventScope::AnyPlayer,
            Effect::Move {
                what: Selector::This,
                to: ZoneDest::Library {
                    who: PlayerRef::OwnerOfMoved,
                    pos: LibraryPosition::Shuffled,
                },
            },
        )],
        ..creature("Lightning Shrieker", cost(&[generic(4), r()]), vec![CreatureType::Dragon], 5, 5)
    }
}

/// Wall of One Thousand Cuts — {3}{W}{W} 3/5 defender, flying. {W}: may attack this turn.
pub fn wall_of_one_thousand_cuts() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Flying],
        activated_abilities: vec![act(
            cost(&[w()]),
            grant_eot(Selector::This, Keyword::AttacksAsThoughNoDefender),
        )],
        ..creature(
            "Wall of One Thousand Cuts",
            cost(&[generic(3), w(), w()]),
            vec![CreatureType::Wall],
            3,
            5,
        )
    }
}

/// Vulturous Aven — {3}{B} 2/3 flier, exploit. Exploits: draw two, lose 2.
pub fn vulturous_aven() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![exploit(Effect::Seq(vec![
            draw(2),
            Effect::LoseLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        ]))],
        ..creature(
            "Vulturous Aven",
            cost(&[generic(3), b()]),
            vec![CreatureType::Bird, CreatureType::Shaman],
            2,
            3,
        )
    }
}

/// Kheru Bloodsucker — {2}{B} 2/2. Your toughness-4 creatures dying drain each opponent for 2, you gain 2.
/// {2}{B}, sacrifice another creature: a +1/+1 counter.
pub fn kheru_bloodsucker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::ToughnessAtLeast(4),
                },
            ),
            effect: Effect::Seq(vec![
                Effect::LoseLife {
                    who: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::Const(2),
                },
                gain(2),
            ]),
        }],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            ..act(cost(&[generic(2), b()]), counters(Selector::This, 1))
        }],
        ..creature("Kheru Bloodsucker", cost(&[generic(2), b()]), vec![CreatureType::Vampire], 2, 2)
    }
}

/// Luminous Wake — {2}{W} Aura. Enchanted creature attacks or blocks: gain 4.
pub fn luminous_wake() -> CardDefinition {
    CardDefinition {
        triggered_abilities: [EventKind::Attacks, EventKind::Blocks]
            .into_iter()
            .map(|kind| TriggeredAbility {
                event: EventSpec::new(kind, EventScope::EnchantedBySource),
                effect: gain(4),
            })
            .collect(),
        ..aura(
            "Luminous Wake",
            cost(&[generic(2), w()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Jarl of the Forsaken — {3}{B} 3/2 flash, foretell {1}{B}. ETB: destroy an opposing creature or
/// planeswalker dealt damage this turn.
pub fn jarl_of_the_forsaken() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        foretell_cost: Some(cost(&[generic(1), b()])),
        triggered_abilities: vec![etb(Effect::Destroy {
            what: opposing(R::Creature.or(R::Planeswalker).and(R::DealtDamageThisTurn)),
        })],
        ..creature(
            "Jarl of the Forsaken",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie, CreatureType::Cleric],
            3,
            2,
        )
    }
}

/// Breeding Pit — {3}{B}. Upkeep: {B}{B} or sacrifice. End step: a 0/1 Thrull.
pub fn breeding_pit() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            step(
                TurnStep::Upkeep,
                EventScope::YourControl,
                Effect::SacrificeSourceUnlessPay {
                    cost: cost(&[b(), b()]),
                },
            ),
            step(
                TurnStep::End,
                EventScope::YourControl,
                mint(
                    Value::ONE,
                    token("Thrull", 0, 1, vec![Color::Black], vec![CreatureType::Thrull]),
                ),
            ),
        ],
        ..permanent("Breeding Pit", cost(&[generic(3), b()]), CardType::Enchantment)
    }
}

/// Iceberg — {X}{U}{U} with X ice counters. {3}: another. Remove one: {C}.
pub fn iceberg() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(CounterType::Ice, Value::XFromCost),
        activated_abilities: vec![
            act(
                cost(&[generic(3)]),
                Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::Ice,
                    amount: Value::ONE,
                },
            ),
            ActivatedAbility {
                remove_counter_cost: Some((CounterType::Ice, 1)),
                ..act(
                    ManaCost::default(),
                    Effect::AddMana {
                        who: PlayerRef::You,
                        pool: ManaPayload::Colorless(Value::ONE),
                    },
                )
            },
        ],
        ..permanent("Iceberg", cost(&[x(), u(), u()]), CardType::Enchantment)
    }
}

/// Ghostly Possession — {2}{W} Aura. Flying; no combat damage to or from enchanted creature.
pub fn ghostly_possession() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Prevent all combat damage that would be dealt to and dealt by enchanted creature.",
            StaticEffect::PreventAllCombatDamageToAndFromEnchanted,
        )],
        ..aura(
            "Ghostly Possession",
            cost(&[generic(2), w()]),
            R::Creature,
            EquipBonus {
                keywords: vec![Keyword::Flying],
                ..Default::default()
            },
        )
    }
}

/// Watertrap Weaver — {2}{U} 2/2. ETB: tap an opponent's creature; it stays tapped through its next untap.
pub fn watertrap_weaver() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Tap {
                what: opposing(R::Creature),
            },
            Effect::SkipNextUntap {
                what: Selector::Target(0),
            },
        ]))],
        ..creature(
            "Watertrap Weaver",
            cost(&[generic(2), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Ornery Goblin — {1}{R} 2/1. Blocks or becomes blocked by a creature: 1 damage to it.
pub fn ornery_goblin() -> CardDefinition {
    CardDefinition {
        triggered_abilities: blocks_or_blocked(deal(
            Selector::CreaturesInCombatWith(Arc::new(Selector::This)),
            Value::ONE,
        )),
        ..creature(
            "Ornery Goblin",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Horizon Seeker — {2}{G} 3/2. Boast — {1}{G}: fetch a basic land to hand.
pub fn horizon_seeker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![boast(
            cost(&[generic(1), g()]),
            Effect::Search {
                who: PlayerRef::You,
                filter: R::IsBasicLand,
                to: ZoneDest::Hand(PlayerRef::You),
            },
        )],
        ..creature(
            "Horizon Seeker",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Turn into a Pumpkin — {3}{U}. Bounce a nonland permanent, draw. Adamant (blue) — a Food.
pub fn turn_into_a_pumpkin() -> CardDefinition {
    card(
        "Turn into a Pumpkin",
        cost(&[generic(3), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            to_hand(target_filtered(R::Nonland)),
            draw(1),
            when(
                Predicate::ManaSpentOfColorAtLeast {
                    color: Color::Blue,
                    at_least: 3,
                },
                mint(Value::ONE, crabomination_base::tokens::food_token()),
            ),
        ]),
    )
}

/// Frostwalla — {2}{G} snow 2/2. {S}: +2/+2, once a turn.
pub fn frostwalla() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..act(cost(&[ManaSymbol::Snow]), pump(Selector::This, 2, 2))
        }],
        ..creature("Frostwalla", cost(&[generic(2), g()]), vec![CreatureType::Lizard], 2, 2)
    }
}

/// Kami's Flare — {1}{R}. 3 to a creature or planeswalker; 2 to its controller with a modified creature.
pub fn kamis_flare() -> CardDefinition {
    card(
        "Kami's Flare",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            deal(target_filtered(R::Creature.or(R::Planeswalker)), Value::Const(3)),
            when(
                Predicate::SelectorExists(each(yours(R::Creature.and(R::IsModified)))),
                deal(Selector::Player(target_controller()), Value::Const(2)),
            ),
        ]),
    )
}

/// Mighty Emergence — {2}{G}. Your power-5 creatures entering may take two +1/+1 counters.
pub fn mighty_emergence() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature.and(R::PowerAtLeast(5)),
                },
            ),
            effect: Effect::MayDo {
                description: "Put two +1/+1 counters on it?".into(),
                body: Box::new(counters(Selector::TriggerSource, 2)),
            },
        }],
        ..permanent("Mighty Emergence", cost(&[generic(2), g()]), CardType::Enchantment)
    }
}

/// Zulaport Duelist — {U} 1/1 flash. ETB: up to one creature gets −2/−0 and its controller mills two.
pub fn zulaport_duelist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(up_to(
            1,
            R::Creature,
            Effect::Seq(vec![
                pump(Selector::Target(0), -2, 0),
                Effect::Mill {
                    who: Selector::Player(target_controller()),
                    amount: Value::Const(2),
                },
            ]),
        ))],
        ..creature(
            "Zulaport Duelist",
            cost(&[u()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Phyrexian Etchings — {B}{B}{B}, cumulative upkeep {B}. End step: draw per age counter. Hits the
/// graveyard: lose 2 per age counter.
pub fn phyrexian_etchings() -> CardDefinition {
    let ages = || Value::CountersOn {
        what: Arc::new(Selector::This),
        kind: CounterType::Age,
    };
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(crate::card::CumulativeUpkeepCost::Mana(cost(&[
            b(),
        ])))],
        triggered_abilities: vec![
            step(
                TurnStep::End,
                EventScope::YourControl,
                Effect::Draw {
                    who: Selector::You,
                    amount: ages(),
                },
            ),
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentDied, EventScope::SelfSource),
                effect: Effect::LoseLife {
                    who: Selector::You,
                    amount: Value::Times(Arc::new(Value::Const(2)), Arc::new(ages())),
                },
            },
        ],
        ..permanent("Phyrexian Etchings", cost(&[b(), b(), b()]), CardType::Enchantment)
    }
}

/// Banewasp Affliction — {1}{B} Aura. Enchanted creature dies: its controller loses its toughness.
pub fn banewasp_affliction() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::EnchantedBySource),
            effect: Effect::LoseLife {
                who: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::TriggerSource))),
                amount: Value::ToughnessOf(Arc::new(Selector::TriggerSource)),
            },
        }],
        ..aura(
            "Banewasp Affliction",
            cost(&[generic(1), b()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Nirkana Cutthroat — {2}{B} 3/2, level up {2}{B}. 1-2: 4/3 deathtouch. 3+: 5/4 first strike, deathtouch.
pub fn nirkana_cutthroat() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![level_up(cost(&[generic(2), b()]))],
        level_bands: vec![
            LevelBand {
                min: 1,
                max: Some(2),
                power: 4,
                toughness: 3,
                keywords: vec![Keyword::Deathtouch],
            },
            LevelBand {
                min: 3,
                max: None,
                power: 5,
                toughness: 4,
                keywords: vec![Keyword::FirstStrike, Keyword::Deathtouch],
            },
        ],
        ..creature(
            "Nirkana Cutthroat",
            cost(&[generic(2), b()]),
            vec![CreatureType::Vampire, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Raze to the Ground — {2}{R}, uncounterable. Destroy an artifact; draw if its mana value was 1 or less.
pub fn raze_to_the_ground() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        ..card(
            "Raze to the Ground",
            cost(&[generic(2), r()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::Destroy {
                    what: target_filtered(R::Artifact),
                },
                when(mana_value_at_most(1), draw(1)),
            ]),
        )
    }
}

/// Spiteful Shadows — {1}{B} Aura. Enchanted creature is dealt damage: it deals that much to its controller.
pub fn spiteful_shadows() -> CardDefinition {
    aura(
        "Spiteful Shadows",
        cost(&[generic(1), b()]),
        R::Creature,
        EquipBonus {
            triggers_on_equipment: true,
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::DealtDamage, EventScope::SelfSource),
                effect: Effect::DealDamageFrom {
                    source: Selector::TriggerSource,
                    to: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::TriggerSource))),
                    amount: Value::TriggerEventAmount,
                },
            }],
            ..Default::default()
        },
    )
}

/// Spellweaver Eternal — {1}{U} 2/1 prowess, afflict 2.
pub fn spellweaver_eternal() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecomesBlocked, EventScope::SelfSource),
            effect: Effect::LoseLife {
                who: Selector::Player(PlayerRef::DefendingPlayer),
                amount: Value::Const(2),
            },
        }],
        ..creature(
            "Spellweaver Eternal",
            cost(&[generic(1), u()]),
            vec![CreatureType::Zombie, CreatureType::Snake, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Tel-Jilad Fallen — {2}{G}{G} 3/1 protection from artifacts, infect.
pub fn tel_jilad_fallen() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::ProtectionFromCardType(CardType::Artifact), Keyword::Infect],
        ..creature(
            "Tel-Jilad Fallen",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Phyrexian, CreatureType::Elf, CreatureType::Warrior],
            3,
            1,
        )
    }
}

/// Inspired Sprite — {3}{U} 2/2 flash, flying. Your Wizard spells may untap it. {T}: loot.
pub fn inspired_sprite() -> CardDefinition {
    let mut study = magecraft_self_untap();
    study.event = EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::EntityMatches {
        what: Selector::TriggerSource,
        filter: creature_of(CreatureType::Wizard),
    });
    study.effect = Effect::MayDo {
        description: "Untap Inspired Sprite?".into(),
        body: Box::new(Effect::Untap {
            what: Selector::This,
            up_to: None,
        }),
    };
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![study],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                ManaCost::default(),
                Effect::Seq(vec![
                    draw(1),
                    Effect::Discard {
                        who: Selector::You,
                        amount: Value::ONE,
                        random: false,
                    },
                ]),
            )
        }],
        ..creature(
            "Inspired Sprite",
            cost(&[generic(3), u()]),
            vec![CreatureType::Faerie, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Skull Raid — {3}{B}, foretell {1}{B}. Target opponent discards two; draw for each card short.
pub fn skull_raid() -> CardDefinition {
    CardDefinition {
        foretell_cost: Some(cost(&[generic(1), b()])),
        ..card(
            "Skull Raid",
            cost(&[generic(3), b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::Discard {
                    who: target_filtered(R::OpponentPlayer),
                    amount: Value::Const(2),
                    random: false,
                },
                Effect::Draw {
                    who: Selector::You,
                    amount: Value::NonNeg(Arc::new(Value::Diff(
                        Arc::new(Value::Const(2)),
                        Arc::new(Value::CardsDiscardedThisEffect),
                    ))),
                },
            ]),
        )
    }
}

/// Gravetiller Wurm — {5}{G} 4/4 trample. Morbid — four +1/+1 counters if a creature died this turn.
pub fn gravetiller_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        enters_with_counters: enters_with(
            CounterType::PlusOnePlusOne,
            Value::IfPred {
                pred: Box::new(Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::ONE }),
                then: Arc::new(Value::Const(4)),
                else_: Arc::new(Value::ZERO),
            },
        ),
        ..creature("Gravetiller Wurm", cost(&[generic(5), g()]), vec![CreatureType::Wurm], 4, 4)
    }
}

/// Retaliator Griffin — {1}{R}{G}{W} 2/2 flier. An opponent's source damages you: may take that many +1/+1
/// counters.
pub fn retaliator_griffin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PlayerDamaged, EventScope::OpponentSourceDamagedYou),
            effect: Effect::MayDo {
                description: "Put that many +1/+1 counters on Retaliator Griffin?".into(),
                body: Box::new(Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::TriggerEventAmount,
                }),
            },
        }],
        ..creature(
            "Retaliator Griffin",
            cost(&[generic(1), r(), g(), w()]),
            vec![CreatureType::Griffin],
            2,
            2,
        )
    }
}

/// Rampaging Geoderm — {2}{R}{G} 3/3 trample, haste. You attack: an attacker gets +1/+1, or a counter if
/// it's attacking a battle.
pub fn rampaging_geoderm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample, Keyword::Haste],
        triggered_abilities: vec![crate::effect::shortcut::on_you_attack(Effect::If {
            cond: Predicate::EntityMatches {
                what: target_filtered(R::Creature.and(R::IsAttacking)),
                filter: R::IsAttackingBattle,
            },
            then: Box::new(counters(target_filtered(R::Creature.and(R::IsAttacking)), 1)),
            else_: Box::new(pump(target_filtered(R::Creature.and(R::IsAttacking)), 1, 1)),
        })],
        ..creature(
            "Rampaging Geoderm",
            cost(&[generic(2), r(), g()]),
            vec![CreatureType::Dinosaur, CreatureType::Beast],
            3,
            3,
        )
    }
}

/// Tribune of Rot — {1}{B/G}{B/G} 3/3. Attacks: mill two; a Saproling per creature card milled.
pub fn tribune_of_rot() -> CardDefinition {
    let bg = || hybrid(Color::Black, Color::Green);
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::Seq(vec![
            Effect::Mill {
                who: Selector::You,
                amount: Value::Const(2),
            },
            mint(Value::CreatureCardsMilledThisEffect, saproling()),
        ]))],
        ..creature(
            "Tribune of Rot",
            cost(&[generic(1), bg(), bg()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            3,
            3,
        )
    }
}

/// Mantle of Tides — {U} Equipment, equip {3}. +1/+2. Your second draw each turn attaches it.
pub fn mantle_of_tides() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::NthCardDrawnThisTurn(2), EventScope::YourControl),
            effect: Effect::Attach {
                what: Selector::This,
                to: target_filtered(yours(R::Creature)),
            },
        }],
        ..equipment(
            "Mantle of Tides",
            cost(&[u()]),
            cost(&[generic(3)]),
            EquipBonus {
                power: 1,
                toughness: 2,
                ..Default::default()
            },
        )
    }
}

/// Demonspine Whip — {B}{R} Equipment, equip {1}. {X}: equipped creature gets +X/+0.
pub fn demonspine_whip() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[x()]),
            Effect::PumpPT {
                what: enchanted(),
                power: Value::XFromCost,
                toughness: Value::ZERO,
                duration: Duration::EndOfTurn,
            },
        )],
        ..equipment(
            "Demonspine Whip",
            cost(&[b(), r()]),
            cost(&[generic(1)]),
            EquipBonus::default(),
        )
    }
}

/// Overgrown Pest — {2}{G} 2/2. ETB: dig five for a land or double-faced card.
pub fn overgrown_pest() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::LookPickToHand(Box::new(dig(
            5,
            R::Land.or(R::HasBackFace),
        ))))],
        ..creature("Overgrown Pest", cost(&[generic(2), g()]), vec![CreatureType::Pest], 2, 2)
    }
}

/// Daily Regimen — {W} Aura. {1}{W}: a +1/+1 counter on enchanted creature.
pub fn daily_regimen() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(1), w()]), counters(enchanted(), 1))],
        ..aura("Daily Regimen", cost(&[w()]), R::Creature, EquipBonus::default())
    }
}

/// Liliana's Scorn — {3}{B}{B}. Destroy target creature; may fetch Liliana, Death Mage from library and/or
/// graveyard.
pub fn lilianas_scorn() -> CardDefinition {
    card(
        "Liliana's Scorn",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature),
            },
            Effect::SearchZones {
                who: PlayerRef::You,
                zones: vec![Zone::Library, Zone::Graveyard],
                library_optional: true,
                filter: R::HasName("Liliana, Death Mage".into()),
                to: ZoneDest::Hand(PlayerRef::You),
            },
        ]),
    )
}

/// Steel Exemplar — {5} 4/4 trample. Two +1/+1 counters unless two or more colors were spent on it.
pub fn steel_exemplar() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Trample],
        enters_with_counters: enters_with(
            CounterType::PlusOnePlusOne,
            Value::IfPred {
                pred: Box::new(Predicate::ValueAtLeast(Value::ConvergedValue, Value::Const(2))),
                then: Arc::new(Value::ZERO),
                else_: Arc::new(Value::Const(2)),
            },
        ),
        ..creature("Steel Exemplar", cost(&[generic(5)]), vec![CreatureType::Wizard], 4, 4)
    }
}
