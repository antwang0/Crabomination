//! EDHREC-ranked Commander cards no list had yet (ranks 19,700-21,000): commons
//! and planeswalkers that need no new mechanic. Tests in
//! `tests/recent_b/cmdr_dec22_i.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, AlternativeCost, ArtifactSubtype, CardDefinition, CardType,
    ConditionalEquipBonus, CounterType, CreatureType, EnchantmentSubtype, EquipBonus, EquipScale, EventKind,
    EventScope, EventSpec, Keyword, LevelBand, LoyaltyAbility, PlaneswalkerSubtype, SelectionRequirement as R,
    Selector, SplitCard, SplitHalf, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{
    blitz, blocks, cast_is_instant_or_sorcery, connive, emerge, etb, monstrosity, on_attack,
    on_cast, on_dies, on_other_dies, target_any, target_filtered, werewolf_day_transform, werewolf_night_transform,
};
use crate::effect::{
    AttackingTokenCleanup, Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate,
    RevealMissDest, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, snow_mana, u, w, x};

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

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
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

fn onto_battlefield(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Battlefield {
            controller: PlayerRef::You,
            tapped: false,
        },
    }
}

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

fn walker(
    name: &'static str,
    mana: ManaCost,
    subtype: PlaneswalkerSubtype,
    loyalty: u32,
    abilities: Vec<(i32, Effect)>,
) -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes {
            planeswalker_subtypes: vec![subtype],
            ..Default::default()
        },
        base_loyalty: loyalty,
        loyalty_abilities: abilities
            .into_iter()
            .map(|(loyalty_cost, effect)| LoyaltyAbility {
                loyalty_cost,
                effect,
                ..Default::default()
            })
            .collect(),
        ..permanent(name, mana, CardType::Planeswalker)
    }
}

fn back(name: &'static str, colors: Vec<Color>, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        color_indicator: colors,
        ..creature(name, ManaCost::default(), types, p, t)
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

fn vehicle(name: &'static str, mana: ManaCost, crew: u32, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        keywords: vec![Keyword::Crew(crew)],
        ..creature(name, mana, vec![], p, t)
    }
}

fn hits_player(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
        effect,
    }
}

fn you_cast(filter: R, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::EntityMatches {
            what: Selector::TriggerSource,
            filter,
        }),
        effect,
    }
}

fn creature_of(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

fn enters_attached(then: Option<Effect>) -> TriggeredAbility {
    let attach = Effect::Attach {
        what: Selector::This,
        to: target_filtered(yours(R::Creature)),
    };
    etb(Effect::Seq(std::iter::once(attach).chain(then).collect()))
}

fn zombie() -> TokenDefinition {
    token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])
}

fn saproling() -> TokenDefinition {
    token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling])
}

/// "When this token dies, it deals 1 damage to any target."
fn devil() -> TokenDefinition {
    TokenDefinition {
        triggered_abilities: vec![on_dies(deal(target_any(), Value::ONE))],
        ..token("Devil", 1, 1, vec![Color::Red], vec![CreatureType::Devil])
    }
}

fn attacking_devil() -> Effect {
    Effect::CreateTokenAttacking {
        who: PlayerRef::You,
        count: Value::ONE,
        definition: Arc::new(devil()),
        cleanup: AttackingTokenCleanup::None,
        defender: None,
    }
}

/// "At the beginning of your upkeep, put a spore counter on this" and "Remove
/// three spore counters: create a 1/1 green Saproling."
fn spore_cycle() -> (TriggeredAbility, ActivatedAbility) {
    (
        step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Spore,
                amount: Value::ONE,
            },
        ),
        ActivatedAbility {
            remove_counter_cost: Some((CounterType::Spore, 3)),
            ..act(ManaCost::default(), mint(Value::ONE, saproling()))
        },
    )
}

fn sacrifice_a_saproling(effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        sac_other_filter: Some((creature_of(CreatureType::Saproling), 1)),
        ..act(ManaCost::default(), effect)
    }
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

fn split(left: CardDefinition, mana: ManaCost, effect: Effect) -> CardDefinition {
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: mana,
                card_types: vec![CardType::Instant],
                effect,
            },
            fuse: false,
            aftermath: false,
        })),
        ..left
    }
}

/// Skymarch Bloodletter — {2}{B} 2/2 flier. ETB: drain target opponent for 1.
pub fn skymarch_bloodletter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(crate::effect::shortcut::drain_target_opponent(1))],
        ..creature(
            "Skymarch Bloodletter",
            cost(&[generic(2), b()]),
            vec![CreatureType::Vampire, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Shell Skulkin — {4} 3/2. {3}: target blue creature gains shroud.
pub fn shell_skulkin() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![act(
            cost(&[generic(3)]),
            grant_eot(target_filtered(R::Creature.and(R::HasColor(Color::Blue))), Keyword::Shroud),
        )],
        ..creature("Shell Skulkin", cost(&[generic(4)]), vec![CreatureType::Scarecrow], 3, 2)
    }
}

/// Vraska, Regal Gorgon — {5}{B}{G}, loyalty 5. +2: counter and menace. −3: destroy a creature. −10: a
/// counter on each creature you control per creature card in your graveyard.
pub fn vraska_regal_gorgon() -> CardDefinition {
    walker(
        "Vraska, Regal Gorgon",
        cost(&[generic(5), b(), g()]),
        PlaneswalkerSubtype::Vraska,
        5,
        vec![
            (
                2,
                up_to(
                    1,
                    R::Creature,
                    Effect::Seq(vec![
                        counters(Selector::Target(0), 1),
                        grant_eot(Selector::Target(0), Keyword::Menace),
                    ]),
                ),
            ),
            (-3, Effect::Destroy { what: target_filtered(R::Creature) }),
            (
                -10,
                Effect::AddCounter {
                    what: each(yours(R::Creature)),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::CardsInGraveyardMatching {
                        who: PlayerRef::You,
                        filter: R::Creature,
                    },
                },
            ),
        ],
    )
}

/// Into the Maw of Hell — {4}{R}{R}. Destroy target land; 13 damage to target creature.
pub fn into_the_maw_of_hell() -> CardDefinition {
    card(
        "Into the Maw of Hell",
        cost(&[generic(4), r(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy { what: target_filtered(R::Land) },
            deal(
                Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Creature,
                },
                Value::Const(13),
            ),
        ]),
    )
}

/// Sphinx Sovereign — {4}{W}{U}{U}{B} 6/6 flier. Your end step: untapped, gain 3; tapped, each opponent
/// loses 3.
pub fn sphinx_sovereign() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![step(
            TurnStep::End,
            EventScope::YourControl,
            Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::Untapped,
                },
                then: Box::new(gain(3)),
                else_: Box::new(Effect::LoseLife {
                    who: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::Const(3),
                }),
            },
        )],
        ..creature(
            "Sphinx Sovereign",
            cost(&[generic(4), w(), u(), u(), b()]),
            vec![CreatureType::Sphinx],
            6,
            6,
        )
    }
}

/// Tilling Treefolk — {2}{G} 1/3. ETB: return up to two target lands from your graveyard to hand.
pub fn tilling_treefolk() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(up_to(
            2,
            R::Land.and(R::InYourGraveyard),
            to_hand(Selector::Target(0)),
        ))],
        ..creature(
            "Tilling Treefolk",
            cost(&[generic(2), g()]),
            vec![CreatureType::Treefolk, CreatureType::Druid],
            1,
            3,
        )
    }
}

/// Null Profusion — {4}{B}{B}. Skip your draw step; draw whenever you play a card; maximum hand size two.
pub fn null_profusion() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            static_ab("Skip your draw step.", StaticEffect::ControllerSkipsDrawStep),
            static_ab("Your maximum hand size is two.", StaticEffect::ControllerMaxHandSize(2)),
        ],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                // Playing a copy of a card is not playing a card (ruling).
                .with_filter(crate::effect::Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: crate::card::SelectionRequirement::NotToken,
                }),
                effect: draw(1),
            },
            TriggeredAbility {
                // CR 305.1 — playing a land is playing a card; putting one in isn't.
                event: EventSpec::new(EventKind::LandPlayed, EventScope::YourControl)
                    .with_filter(crate::effect::shortcut::land_was_played()),
                effect: draw(1),
            },
        ],
        ..permanent("Null Profusion", cost(&[generic(4), b(), b()]), CardType::Enchantment)
    }
}

/// Candlelight Vigil — {3}{W} Aura. +3/+2 and vigilance.
pub fn candlelight_vigil() -> CardDefinition {
    aura(
        "Candlelight Vigil",
        cost(&[generic(3), w()]),
        R::Creature,
        EquipBonus {
            power: 3,
            toughness: 2,
            keywords: vec![Keyword::Vigilance],
            ..Default::default()
        },
    )
}

/// Wanderer's Intervention — {1}{W}. 4 damage to target attacking or blocking creature.
pub fn wanderers_intervention() -> CardDefinition {
    card(
        "Wanderer's Intervention",
        cost(&[generic(1), w()]),
        CardType::Instant,
        deal(
            target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))),
            Value::Const(4),
        ),
    )
}

/// Benefaction of Rhonas — {2}{G}. Reveal your top five; take a creature and/or an enchantment, the rest
/// to the graveyard.
pub fn benefaction_of_rhonas() -> CardDefinition {
    card(
        "Benefaction of Rhonas",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(5),
            pick_filter: Some(R::Creature.or(R::Enchantment)),
            take: Some(Value::Const(2)),
            optional: true,
            one_each: vec![R::Creature, R::Enchantment],
            rest_to_graveyard: true,
            ..Default::default()
        })),
    )
}

/// Mind Shatter — {X}{B}{B}. Target player discards X cards at random.
pub fn mind_shatter() -> CardDefinition {
    card(
        "Mind Shatter",
        cost(&[x(), b(), b()]),
        CardType::Sorcery,
        Effect::Discard {
            who: target_filtered(R::Player),
            amount: Value::XFromCost,
            random: true,
        },
    )
}

/// Skyclaw Thrash — {3}{U}{R} 4/4. Attacks: flip a coin; win for +1/+1 and flying.
pub fn skyclaw_thrash() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![on_attack(Effect::FlipCoin {
            count: Value::ONE,
            on_heads: Box::new(Effect::Seq(vec![
                pump(Selector::This, 1, 1),
                grant_eot(Selector::This, Keyword::Flying),
            ])),
            on_tails: Box::new(Effect::Noop),
        })],
        ..creature(
            "Skyclaw Thrash",
            cost(&[generic(3), u(), r()]),
            vec![CreatureType::Lizard, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Gift of Wrath — {3}{R} Aura on an artifact or creature. +2/+2 and menace; leaves a 2/2 menacing Spirit.
pub fn gift_of_wrath() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
            effect: mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Menace],
                    ..token("Spirit", 2, 2, vec![Color::Red], vec![CreatureType::Spirit])
                },
            ),
        }],
        ..aura(
            "Gift of Wrath",
            cost(&[generic(3), r()]),
            R::Artifact.or(R::Creature),
            EquipBonus {
                conditional: vec![ConditionalEquipBonus {
                    host_filter: R::Creature,
                    power: 2,
                    toughness: 2,
                    keywords: vec![Keyword::Menace],
                    ..Default::default()
                }],
                ..Default::default()
            },
        )
    }
}

/// Necromaster Dragon — {3}{U}{B} 4/4 flier. Connects: pay {2} for a Zombie and each opponent mills two.
pub fn necromaster_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![hits_player(Effect::MayPay {
            description: "Pay {2} for a Zombie and each opponent mills two?".into(),
            mana_cost: cost(&[generic(2)]),
            body: Box::new(Effect::Seq(vec![
                mint(Value::ONE, zombie()),
                Effect::Mill {
                    who: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::Const(2),
                },
            ])),
            else_: None,
        })],
        ..creature(
            "Necromaster Dragon",
            cost(&[generic(3), u(), b()]),
            vec![CreatureType::Dragon],
            4,
            4,
        )
    }
}

/// Overgrowth Elemental — {2}{G} 3/2. ETB: a counter on another Elemental of yours. Your other
/// creatures dying gain 1; an Elemental also grows it.
pub fn overgrowth_elemental() -> CardDefinition {
    let elemental = || creature_of(CreatureType::Elemental);
    CardDefinition {
        triggered_abilities: vec![
            etb(counters(target_filtered(yours(elemental().and(R::OtherThanSource))), 1)),
            on_other_dies(Effect::Seq(vec![
                gain(1),
                when(
                    Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: elemental(),
                    },
                    counters(Selector::This, 1),
                ),
            ])),
        ],
        ..creature(
            "Overgrowth Elemental",
            cost(&[generic(2), g()]),
            vec![CreatureType::Elemental],
            3,
            2,
        )
    }
}

/// Rage Thrower — {5}{R} 4/2. Another creature dies: 2 damage to target player or planeswalker.
pub fn rage_thrower() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::OtherThanSource,
                },
            ),
            effect: deal(target_filtered(R::Player.or(R::Planeswalker)), Value::Const(2)),
        }],
        ..creature(
            "Rage Thrower",
            cost(&[generic(5), r()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            4,
            2,
        )
    }
}

/// Obscura Interceptor — {1}{W}{U}{B} 3/1 flash, lifelink. ETB: connives; when it does, return up to
/// one target spell to its owner's hand.
pub fn obscura_interceptor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Lifelink],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            connive(1),
            Effect::ReflexiveTrigger {
                body: Box::new(up_to(1, R::IsSpellOnStack, to_hand(Selector::Target(0)))),
            },
        ]))],
        ..creature(
            "Obscura Interceptor",
            cost(&[generic(1), w(), u(), b()]),
            vec![CreatureType::Octopus, CreatureType::Wizard],
            3,
            1,
        )
    }
}

/// Futurist Sentinel — {3}{U} 6/6 Vehicle, crew 3.
pub fn futurist_sentinel() -> CardDefinition {
    vehicle("Futurist Sentinel", cost(&[generic(3), u()]), 3, 6, 6)
}

/// Furor of the Bitten — {R} Aura. +2/+2 and attacks each combat if able.
pub fn furor_of_the_bitten() -> CardDefinition {
    aura(
        "Furor of the Bitten",
        cost(&[r()]),
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 2,
            keywords: vec![Keyword::MustAttack],
            ..Default::default()
        },
    )
}

/// Shielded Aether Thief — {1}{U} 0/4 flash. Blocks: get {E}. {T}, pay {E}{E}{E}: draw a card.
pub fn shielded_aether_thief() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![blocks(energy(1))],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            energy_cost: 3,
            ..act(ManaCost::default(), draw(1))
        }],
        ..creature(
            "Shielded Aether Thief",
            cost(&[generic(1), u()]),
            vec![CreatureType::Vedalken, CreatureType::Rogue],
            0,
            4,
        )
    }
}

fn energy(n: i32) -> Effect {
    Effect::AddEnergy(Value::Const(n))
}

/// Pallid Mycoderm — {3}{W} 2/4. Spore cycle; sacrifice a Saproling: your Fungi and Saprolings get +1/+1.
pub fn pallid_mycoderm() -> CardDefinition {
    let (grow, sprout) = spore_cycle();
    CardDefinition {
        triggered_abilities: vec![grow],
        activated_abilities: vec![
            sprout,
            sacrifice_a_saproling(pump(
                each(yours(
                    R::Creature.and(creature_of(CreatureType::Fungus).or(creature_of(CreatureType::Saproling))),
                )),
                1,
                1,
            )),
        ],
        ..creature("Pallid Mycoderm", cost(&[generic(3), w()]), vec![CreatureType::Fungus], 2, 4)
    }
}

/// Mycologist — {1}{W} 0/2. Spore cycle; sacrifice a Saproling: gain 2 life.
pub fn mycologist() -> CardDefinition {
    let (grow, sprout) = spore_cycle();
    CardDefinition {
        triggered_abilities: vec![grow],
        activated_abilities: vec![sprout, sacrifice_a_saproling(gain(2))],
        ..creature(
            "Mycologist",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Druid],
            0,
            2,
        )
    }
}

/// Carnage Wurm — {6}{G} 6/6 trample, bloodthirst 3.
pub fn carnage_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Bloodthirst(3), Keyword::Trample],
        ..creature("Carnage Wurm", cost(&[generic(6), g()]), vec![CreatureType::Wurm], 6, 6)
    }
}

/// Contradict — {3}{U}{U}. Counter target spell; draw a card.
pub fn contradict() -> CardDefinition {
    card(
        "Contradict",
        cost(&[generic(3), u(), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterSpell {
                what: target_filtered(R::IsSpellOnStack),
            },
            draw(1),
        ]),
    )
}

/// Relic Axe — {2} Equipment, equip {2}. Enters attached. +1/+1, or +2/+1 on a Warrior.
pub fn relic_axe() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enters_attached(None)],
        ..equipment(
            "Relic Axe",
            cost(&[generic(2)]),
            cost(&[generic(2)]),
            EquipBonus {
                power: 1,
                toughness: 1,
                conditional: vec![ConditionalEquipBonus {
                    host_filter: creature_of(CreatureType::Warrior),
                    power: 1,
                    ..Default::default()
                }],
                ..Default::default()
            },
        )
    }
}

/// Crystal Slipper — {1}{R} Equipment, equip {1}. +1/+0 and haste.
pub fn crystal_slipper() -> CardDefinition {
    equipment(
        "Crystal Slipper",
        cost(&[generic(1), r()]),
        cost(&[generic(1)]),
        EquipBonus {
            power: 1,
            keywords: vec![Keyword::Haste],
            ..Default::default()
        },
    )
}

/// Quick-Draw Dagger — {3} flash Equipment, equip {1}. Enters attached with first strike; +1/+1.
pub fn quick_draw_dagger() -> CardDefinition {
    let mut dagger = CardDefinition {
        triggered_abilities: vec![enters_attached(Some(grant_eot(
            Selector::Target(0),
            Keyword::FirstStrike,
        )))],
        ..equipment(
            "Quick-Draw Dagger",
            cost(&[generic(3)]),
            cost(&[generic(1)]),
            EquipBonus {
                power: 1,
                toughness: 1,
                ..Default::default()
            },
        )
    };
    dagger.keywords.push(Keyword::Flash);
    dagger
}

/// Illusion Spinners — {4}{U} 4/3 flier. Flash if you control a Faerie; hexproof while untapped.
pub fn illusion_spinners() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![
            static_ab(
                "You may cast this spell as though it had flash if you control a Faerie.",
                StaticEffect::SelfFlashIf {
                    condition: Predicate::SelectorExists(each(yours(creature_of(CreatureType::Faerie)))),
                },
            ),
            static_ab(
                "This creature has hexproof as long as it's untapped.",
                StaticEffect::SelfHasKeywordWhilePredicate {
                    keyword: Keyword::Hexproof,
                    condition: Predicate::EntityMatches {
                        what: Selector::This,
                        filter: R::Untapped,
                    },
                },
            ),
        ],
        ..creature(
            "Illusion Spinners",
            cost(&[generic(4), u()]),
            vec![CreatureType::Faerie, CreatureType::Wizard],
            4,
            3,
        )
    }
}

/// Scar — {B/R}. A −1/−1 counter on target creature.
pub fn scar() -> CardDefinition {
    card(
        "Scar",
        cost(&[hybrid(Color::Black, Color::Red)]),
        CardType::Instant,
        Effect::AddCounter {
            what: target_filtered(R::Creature),
            kind: CounterType::MinusOneMinusOne,
            amount: Value::ONE,
        },
    )
}

/// Fierce Witchstalker — {2}{G}{G} 4/4 trample. ETB: a Food.
pub fn fierce_witchstalker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(mint(Value::ONE, crabomination_base::tokens::food_token()))],
        ..creature(
            "Fierce Witchstalker",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Wolf],
            4,
            4,
        )
    }
}

/// Olivia's Bloodsworn — {1}{B} 2/1 flier, can't block. {R}: target Vampire gains haste.
pub fn olivias_bloodsworn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CantBlock],
        activated_abilities: vec![act(
            cost(&[r()]),
            grant_eot(target_filtered(creature_of(CreatureType::Vampire)), Keyword::Haste),
        )],
        ..creature(
            "Olivia's Bloodsworn",
            cost(&[generic(1), b()]),
            vec![CreatureType::Vampire, CreatureType::Soldier],
            2,
            1,
        )
    }
}

/// Leapfrog — {2}{U} 3/1. Flying once you've cast an instant or sorcery this turn.
pub fn leapfrog() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature has flying as long as you've cast an instant or sorcery spell this turn.",
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword: Keyword::Flying,
                condition: Predicate::InstantsOrSorceriesCastThisTurnAtLeast {
                    who: PlayerRef::You,
                    at_least: Value::ONE,
                },
            },
        )],
        ..creature("Leapfrog", cost(&[generic(2), u()]), vec![CreatureType::Frog], 3, 1)
    }
}

/// Drownyard Behemoth — {9} 5/7 flash, emerge {7}{U}. Hexproof the turn it entered.
pub fn drownyard_behemoth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        alternative_cost: Some(emerge(cost(&[generic(7), u()]))),
        static_abilities: vec![static_ab(
            "This creature has hexproof as long as it entered this turn.",
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword: Keyword::Hexproof,
                condition: Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::EnteredThisTurn,
                },
            },
        )],
        ..creature(
            "Drownyard Behemoth",
            cost(&[generic(9)]),
            vec![CreatureType::Eldrazi, CreatureType::Crab],
            5,
            7,
        )
    }
}

/// Mockery of Nature — {9} 6/5, emerge {7}{G}. Cast: you may destroy target artifact or enchantment.
pub fn mockery_of_nature() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(emerge(cost(&[generic(7), g()]))),
        triggered_abilities: vec![on_cast(Effect::MayDo {
            description: "Destroy that artifact or enchantment?".into(),
            body: Box::new(Effect::Destroy {
                what: target_filtered(R::Artifact.or(R::Enchantment)),
            }),
        })],
        ..creature(
            "Mockery of Nature",
            cost(&[generic(9)]),
            vec![CreatureType::Eldrazi, CreatureType::Beast],
            6,
            5,
        )
    }
}

/// Radiant Purge — {1}{W}. Exile target multicolored creature or enchantment.
pub fn radiant_purge() -> CardDefinition {
    card(
        "Radiant Purge",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Exile {
            what: target_filtered(R::Creature.or(R::Enchantment).and(R::Multicolored)),
        },
    )
}

/// Colossapede — {4}{G} 5/5.
pub fn colossapede() -> CardDefinition {
    creature("Colossapede", cost(&[generic(4), g()]), vec![CreatureType::Insect], 5, 5)
}

/// Doomgape — {4}{B/G}{B/G}{B/G} 10/10 trample. Your upkeep: sacrifice a creature, gain its toughness.
pub fn doomgape() -> CardDefinition {
    let bg = || hybrid(Color::Black, Color::Green);
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::Seq(vec![
                Effect::SacrificeAndRemember {
                    who: PlayerRef::You,
                    filter: R::Creature,
                },
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::SacrificedToughness,
                },
            ]),
        )],
        ..creature(
            "Doomgape",
            cost(&[generic(4), bg(), bg(), bg()]),
            vec![CreatureType::Elemental],
            10,
            10,
        )
    }
}

/// Ghoulcaller's Harvest — {B}{G}. X decayed Zombies, X half your graveyard's creature cards rounded up.
/// Flashback {3}{B}{G}.
pub fn ghoulcallers_harvest() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(3), b(), g()]))],
        ..card(
            "Ghoulcaller's Harvest",
            cost(&[b(), g()]),
            CardType::Sorcery,
            mint(
                Value::HalvedRoundUp(Arc::new(Value::CardsInGraveyardMatching {
                    who: PlayerRef::You,
                    filter: R::Creature,
                })),
                TokenDefinition {
                    keywords: vec![Keyword::Decayed],
                    ..zombie()
                },
            ),
        )
    }
}

/// Sleep with the Fishes — {2}{U}{U} Aura. ETB: tap the host, make an unblockable Fish. It stays tapped.
pub fn sleep_with_the_fishes() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap { applies_to: enchanted() },
        )],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Tap { what: enchanted() },
            mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Unblockable],
                    ..token("Fish", 1, 1, vec![Color::Blue], vec![CreatureType::Fish])
                },
            ),
        ]))],
        ..aura(
            "Sleep with the Fishes",
            cost(&[generic(2), u(), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Paralyze — {B} Aura. ETB: tap the host. It doesn't untap; its controller may pay {4} each upkeep to
/// untap it.
pub fn paralyze() -> CardDefinition {
    let host_controller = || PlayerRef::ControllerOf(Arc::new(enchanted()));
    CardDefinition {
        static_abilities: vec![static_ab(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap { applies_to: enchanted() },
        )],
        triggered_abilities: vec![
            etb(Effect::Tap { what: enchanted() }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer)
                    .with_filter(Predicate::IsTurnOf(host_controller())),
                effect: Effect::UnlessPlayerPays {
                    who: host_controller(),
                    cost: WardCost::Mana(cost(&[generic(4)])),
                    then: Box::new(Effect::Noop),
                    if_paid: Some(Box::new(Effect::Untap {
                        what: enchanted(),
                        up_to: None,
                    })),
                },
            },
        ],
        ..aura("Paralyze", cost(&[b()]), R::Creature, EquipBonus::default())
    }
}

/// Deny Existence — {2}{U}. Counter target creature spell; exile it.
pub fn deny_existence() -> CardDefinition {
    card(
        "Deny Existence",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::CounterSpellToZone {
            what: target_filtered(R::IsSpellOnStack.and(R::Creature)),
            zone: crate::effect::CounteredSpellZone::Exile,
        },
    )
}

/// Integrity // Intervention — {R/W} // {2}{R}{W}. +2/+2; 3 damage and 3 life.
pub fn integrity_intervention() -> CardDefinition {
    split(
        card(
            "Integrity // Intervention",
            cost(&[hybrid(Color::Red, Color::White)]),
            CardType::Instant,
            pump(target_filtered(R::Creature), 2, 2),
        ),
        cost(&[generic(2), r(), w()]),
        Effect::Seq(vec![deal(target_any(), Value::Const(3)), gain(3)]),
    )
}

/// Assure // Assemble — {G/W}{G/W} // {4}{G}{W}. A counter and indestructible; three vigilant Elf Knights.
pub fn assure_assemble() -> CardDefinition {
    let gw = || hybrid(Color::Green, Color::White);
    split(
        card(
            "Assure // Assemble",
            cost(&[gw(), gw()]),
            CardType::Instant,
            Effect::Seq(vec![
                counters(target_filtered(R::Creature), 1),
                grant_eot(Selector::Target(0), Keyword::Indestructible),
            ]),
        ),
        cost(&[generic(4), g(), w()]),
        mint(
            Value::Const(3),
            TokenDefinition {
                keywords: vec![Keyword::Vigilance],
                ..token(
                    "Elf Knight",
                    2,
                    2,
                    vec![Color::Green, Color::White],
                    vec![CreatureType::Elf, CreatureType::Knight],
                )
            },
        ),
    )
}

/// Bloodsoaked Altar — {4}{B}{B}. {T}, 2 life, discard a card, sacrifice a creature: a 5/5 flying Demon.
pub fn bloodsoaked_altar() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            life_cost: 2,
            discard_cost: Some((R::Any, 1)),
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Creature, 1)),
            sorcery_speed: true,
            ..act(
                ManaCost::default(),
                mint(
                    Value::ONE,
                    TokenDefinition {
                        keywords: vec![Keyword::Flying],
                        ..token("Demon", 5, 5, vec![Color::Black], vec![CreatureType::Demon])
                    },
                ),
            )
        }],
        ..permanent("Bloodsoaked Altar", cost(&[generic(4), b(), b()]), CardType::Artifact)
    }
}

/// Vivien, Nature's Avenger — {4}{G}{G}, loyalty 3. +1: three counters. −1: dig for a creature card.
/// −6: +10/+10 and trample.
pub fn vivien_natures_avenger() -> CardDefinition {
    walker(
        "Vivien, Nature's Avenger",
        cost(&[generic(4), g(), g()]),
        PlaneswalkerSubtype::Vivien,
        3,
        vec![
            (1, up_to(1, R::Creature, counters(Selector::Target(0), 3))),
            (
                -1,
                Effect::RevealUntilFind {
                    who: PlayerRef::You,
                    find: R::Creature,
                    to: ZoneDest::Hand(PlayerRef::You),
                    cap: Value::Const(1000),
                    life_per_revealed: 0,
                    miss_dest: RevealMissDest::BottomRandom,
                },
            ),
            (
                -6,
                Effect::Seq(vec![
                    pump(target_filtered(R::Creature), 10, 10),
                    grant_eot(Selector::Target(0), Keyword::Trample),
                ]),
            ),
        ],
    )
}

/// Cinderheart Giant — {5}{R}{R} 7/6 trample. Dies: 7 damage to a random opposing creature.
pub fn cinderheart_giant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_dies(deal(
            Selector::RandomAmong(R::Creature.and(R::ControlledByOpponent)),
            Value::Const(7),
        ))],
        ..creature(
            "Cinderheart Giant",
            cost(&[generic(5), r(), r()]),
            vec![CreatureType::Giant, CreatureType::Berserker],
            7,
            6,
        )
    }
}

/// Pugnacious Pugilist — {3}{R}{R} 4/4, blitz {3}{R}. Attacks: a tapped and attacking Devil.
pub fn pugnacious_pugilist() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(blitz(cost(&[generic(3), r()]))),
        triggered_abilities: vec![on_attack(attacking_devil())],
        ..creature(
            "Pugnacious Pugilist",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Ogre, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Maestros Diabolist — {U}{B}{R} 1/4 deathtouch, haste. Attacks without a Devil token: make one attacking.
pub fn maestros_diabolist() -> CardDefinition {
    let mut summon = on_attack(attacking_devil());
    summon.event = summon.event.with_filter(Predicate::Not(Box::new(Predicate::SelectorExists(each(yours(
        creature_of(CreatureType::Devil).and(R::IsToken),
    ))))));
    CardDefinition {
        keywords: vec![Keyword::Deathtouch, Keyword::Haste],
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(crate::effect::shortcut::intervening_if(summon))],
        ..creature(
            "Maestros Diabolist",
            cost(&[u(), b(), r()]),
            vec![CreatureType::Vampire, CreatureType::Warrior],
            1,
            4,
        )
    }
}

/// Pious Evangel // Wayward Disciple — {2}{W} 2/2: your creatures entering gain 1; {2}, {T}, sacrifice
/// another permanent: transform. Back: 2/4, your creatures dying drain target opponent for 1.
pub fn pious_evangel() -> CardDefinition {
    let types = || vec![CreatureType::Human, CreatureType::Cleric];
    let disciple = CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::YourControl),
            effect: crate::effect::shortcut::drain_target_opponent(1),
        }],
        ..back("Wayward Disciple", vec![Color::Black], types(), 2, 4)
    };
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature,
                },
            ),
            effect: gain(1),
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_other_filter: Some((R::Permanent, 1)),
            ..act(cost(&[generic(2)]), Effect::Transform { what: Selector::This })
        }],
        back_face: Some(Box::new(disciple)),
        ..creature("Pious Evangel", cost(&[generic(2), w()]), types(), 2, 2)
    }
}

/// Garruk, Savage Herald — {4}{G}{G}, loyalty 5. +1: reveal the top card, a creature goes to hand. −2:
/// bite. −7: your creatures may assign damage as though unblocked.
pub fn garruk_savage_herald() -> CardDefinition {
    walker(
        "Garruk, Savage Herald",
        cost(&[generic(4), g(), g()]),
        PlaneswalkerSubtype::Garruk,
        5,
        vec![
            (
                1,
                Effect::LookPickToHand(Box::new(LookPick {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    pick_filter: Some(R::Creature),
                    ..Default::default()
                })),
            ),
            (
                -2,
                Effect::DealDamageEqualToPower {
                    source: target_filtered(yours(R::Creature)),
                    target: Selector::TargetFiltered {
                        slot: 1,
                        filter: R::Creature.and(R::OtherThanTargetSlot(0)),
                    },
                },
            ),
            (
                -7,
                grant_eot(each(yours(R::Creature)), Keyword::AssignsDamageAsThoughUnblocked),
            ),
        ],
    )
}

/// Graveyard Shift — {4}{B}. Flash with five mana values in your graveyard. Reanimate your creature.
pub fn graveyard_shift() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This spell has flash as long as there are five or more mana values among cards in your graveyard.",
            StaticEffect::SelfFlashIf {
                condition: Predicate::ValueAtLeast(
                    Value::DistinctManaValuesInGraveyard(PlayerRef::You),
                    Value::Const(5),
                ),
            },
        )],
        ..card(
            "Graveyard Shift",
            cost(&[generic(4), b()]),
            CardType::Sorcery,
            onto_battlefield(target_filtered(R::Creature.and(R::InYourGraveyard))),
        )
    }
}

/// Everdream — {1}{U}. Draw a card. Splice onto instant or sorcery {2}{U}.
pub fn everdream() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::SpliceOntoInstantOrSorcery(cost(&[generic(2), u()]))],
        ..card("Everdream", cost(&[generic(1), u()]), CardType::Instant, draw(1))
    }
}

/// Stalwart Valkyrie — {3}{W} 3/2 flier, or {1}{W} and a creature card exiled from your graveyard.
pub fn stalwart_valkyrie() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        alternative_cost: Some(AlternativeCost {
            mana_cost: cost(&[generic(1), w()]),
            exile_from_graveyard_count: 1,
            exile_from_graveyard_filter: Some(R::Creature),
            ..Default::default()
        }),
        ..creature(
            "Stalwart Valkyrie",
            cost(&[generic(3), w()]),
            vec![CreatureType::Angel, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Daring Archaeologist — {3}{W} 3/3. ETB: may return an artifact card to hand. Historic spells grow it.
pub fn daring_archaeologist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::MayDo {
                description: "Return that artifact card to your hand?".into(),
                body: Box::new(to_hand(target_filtered(R::Artifact.and(R::InYourGraveyard)))),
            }),
            you_cast(R::historic(), counters(Selector::This, 1)),
        ],
        ..creature(
            "Daring Archaeologist",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            3,
            3,
        )
    }
}

/// Ghostflame Sliver — {B}{R} 2/2. All Slivers are colorless.
pub fn ghostflame_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "All Slivers are colorless.",
            StaticEffect::GrantColorless {
                applies_to: each(creature_of(CreatureType::Sliver)),
            },
        )],
        ..creature("Ghostflame Sliver", cost(&[b(), r()]), vec![CreatureType::Sliver], 2, 2)
    }
}

/// Fallaji Vanguard — {2}{R}{W} 2/3 first strike. Your creatures entering give a creature +2/+0.
pub fn fallaji_vanguard() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature,
                },
            ),
            effect: pump(target_filtered(R::Creature), 2, 0),
        }],
        ..creature(
            "Fallaji Vanguard",
            cost(&[generic(2), r(), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            3,
        )
    }
}

/// Regent's Authority — {W}. +2/+2; an enchantment or legendary creature gets a counter and +1/+1 instead.
pub fn regents_authority() -> CardDefinition {
    card(
        "Regent's Authority",
        cost(&[w()]),
        CardType::Instant,
        Effect::If {
            cond: Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: R::Enchantment.or(R::HasSupertype(Supertype::Legendary)),
            },
            then: Box::new(Effect::Seq(vec![
                counters(target_filtered(R::Creature), 1),
                pump(Selector::Target(0), 1, 1),
            ])),
            else_: Box::new(pump(target_filtered(R::Creature), 2, 2)),
        },
    )
}

/// Kessig Forgemaster // Flameheart Werewolf — {1}{R} 2/1 // 3/2. Combat partners take 1 // 2.
pub fn kessig_forgemaster() -> CardDefinition {
    let scorch = |n| {
        vec![
            blocks(deal(Selector::BlockedAttacker, Value::Const(n))),
            TriggeredAbility {
                event: EventSpec::new(EventKind::BecomesBlocked, EventScope::SelfSource),
                effect: deal(
                    Selector::CreaturesInCombatWith(Arc::new(Selector::This)),
                    Value::Const(n),
                ),
            },
        ]
    };
    let mut day = scorch(1);
    day.push(werewolf_day_transform());
    let mut night = scorch(2);
    night.push(werewolf_night_transform());
    CardDefinition {
        triggered_abilities: day,
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: night,
            ..back("Flameheart Werewolf", vec![Color::Red], vec![CreatureType::Werewolf], 3, 2)
        })),
        ..creature(
            "Kessig Forgemaster",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Shaman, CreatureType::Werewolf],
            2,
            1,
        )
    }
}

/// Icatian Store — enters tapped, may stay tapped banking storage counters; {T}, remove any: that much {W}.
pub fn icatian_store() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MayChooseNotToUntap],
        static_abilities: vec![crate::sets::enters_tapped()],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::Tapped,
                },
            ),
            effect: Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Storage,
                amount: Value::ONE,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            remove_counter_x: Some(CounterType::Storage),
            ..act(
                ManaCost::default(),
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::OfColors(vec![Color::White], Value::XFromCost),
                },
            )
        }],
        ..permanent("Icatian Store", ManaCost::default(), CardType::Land)
    }
}

/// Sorin, Vampire Lord — {4}{B}{B}, loyalty 4. +1: +2/+0. −2: 4 damage, gain 4. −8: your Vampires gain
/// "{T}: Gain control of target creature."
pub fn sorin_vampire_lord() -> CardDefinition {
    walker(
        "Sorin, Vampire Lord",
        cost(&[generic(4), b(), b()]),
        PlaneswalkerSubtype::Sorin,
        4,
        vec![
            (1, up_to(1, R::Creature, pump(Selector::Target(0), 2, 0))),
            (-2, Effect::Seq(vec![deal(target_any(), Value::Const(4)), gain(4)])),
            (
                -8,
                Effect::GainActivatedAbility {
                    what: each(yours(creature_of(CreatureType::Vampire))),
                    ability: Box::new(ActivatedAbility {
                        tap_cost: true,
                        ..act(
                            ManaCost::default(),
                            Effect::GainControl {
                                what: target_filtered(R::Creature),
                                to: None,
                                duration: Duration::Permanent,
                            },
                        )
                    }),
                    duration: Duration::EndOfTurn,
                },
            ),
        ],
    )
}

/// Vivien's Talent — {1}{G}{G} Aura on a planeswalker, granting "[+1]: dig four for a creature or land."
/// Your nontoken creatures entering add a loyalty counter.
pub fn viviens_talent() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Enchanted planeswalker has \"[+1]: Look at the top four cards of your library. You may reveal a creature \
             or land card from among them and put it into your hand. Put the rest on the bottom of your library in a \
             random order.\"",
            StaticEffect::AttachedPlaneswalkerHasLoyaltyAbilities {
                abilities: vec![LoyaltyAbility {
                    loyalty_cost: 1,
                    effect: Effect::LookPickToHand(Box::new(dig(4, R::Creature.or(R::Land)))),
                    ..Default::default()
                }],
            },
        )],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature.and(R::NotToken),
                },
            ),
            effect: Effect::AddCounter {
                what: enchanted(),
                kind: CounterType::Loyalty,
                amount: Value::ONE,
            },
        }],
        ..aura(
            "Vivien's Talent",
            cost(&[generic(1), g(), g()]),
            R::Planeswalker,
            EquipBonus::default(),
        )
    }
}

/// Sudden Disappearance — {5}{W}. Exile target player's nonland permanents until the next end step.
pub fn sudden_disappearance() -> CardDefinition {
    card(
        "Sudden Disappearance",
        cost(&[generic(5), w()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::ExileReturnToOwnerNextEndStep {
                what: Selector::ControlledBy {
                    who: PlayerRef::Target(0),
                    filter: R::Nonland,
                },
                tapped: false,
            }),
        },
    )
}

/// Giant Ladybug — {2}{G} 4/1 reach. ETB: may put a basic land from your library on top.
pub fn giant_ladybug() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Search for a basic land to put on top?".into(),
            body: Box::new(Effect::Search {
                who: PlayerRef::You,
                filter: R::IsBasicLand,
                to: ZoneDest::Library {
                    who: PlayerRef::You,
                    pos: LibraryPosition::Top,
                },
            }),
        })],
        ..creature("Giant Ladybug", cost(&[generic(2), g()]), vec![CreatureType::Insect], 4, 1)
    }
}

/// Din of the Fireherd — {5}{B/R}{B/R}{B/R}. A 5/5 black and red Elemental; target opponent sacrifices a
/// creature per black creature you control, then a land per red one.
pub fn din_of_the_fireherd() -> CardDefinition {
    let br = || hybrid(Color::Black, Color::Red);
    let sacrifice = |color, filter| Effect::Sacrifice {
        who: Selector::Target(0),
        count: Value::CountOf(Arc::new(each(yours(R::Creature.and(R::HasColor(color)))))),
        filter,
    };
    card(
        "Din of the Fireherd",
        cost(&[generic(5), br(), br(), br()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::OpponentPlayer,
            then: Box::new(Effect::Seq(vec![
                mint(
                    Value::ONE,
                    token(
                        "Elemental",
                        5,
                        5,
                        vec![Color::Black, Color::Red],
                        vec![CreatureType::Elemental],
                    ),
                ),
                sacrifice(Color::Black, R::Creature),
                sacrifice(Color::Red, R::Land),
            ])),
        },
    )
}

/// Torch Breath — {X}{R}, can't be countered. X damage to a creature or planeswalker; {2} less at a blue one.
pub fn torch_breath() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        self_cost_reduction_if_target: Some((R::HasColor(Color::Blue), 2)),
        ..card(
            "Torch Breath",
            cost(&[x(), r()]),
            CardType::Instant,
            deal(target_filtered(R::Creature.or(R::Planeswalker)), Value::XFromCost),
        )
    }
}

/// Feudkiller's Verdict — {4}{W}{W}. Gain 10; then with more life than an opponent, a 5/5 Giant Warrior.
pub fn feudkillers_verdict() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Sorcery],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Giant],
            ..Default::default()
        },
        ..card(
            "Feudkiller's Verdict",
            cost(&[generic(4), w(), w()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                gain(10),
                when(
                    Predicate::ValueAtLeast(
                        Value::LifeOf(PlayerRef::You),
                        Value::Sum(vec![Value::LowestOpponentLife, Value::ONE]),
                    ),
                    mint(
                        Value::ONE,
                        token(
                            "Giant Warrior",
                            5,
                            5,
                            vec![Color::White],
                            vec![CreatureType::Giant, CreatureType::Warrior],
                        ),
                    ),
                ),
            ]),
        )
    }
}

/// Seismic Wave — {2}{R}. 2 damage to any target and 1 to each nonartifact creature target opponent has.
pub fn seismic_wave() -> CardDefinition {
    card(
        "Seismic Wave",
        cost(&[generic(2), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            deal(target_any(), Value::Const(2)),
            crate::effect::shortcut::declare_target_opponent_slot(1),
            deal(
                Selector::ControlledBy {
                    who: PlayerRef::Target(1),
                    filter: R::Creature.and(R::Artifact.negate()),
                },
                Value::ONE,
            ),
        ]),
    )
}

/// Hope Against Hope — {2}{W} Aura. +1/+1 per creature you control; a Human host has first strike.
pub fn hope_against_hope() -> CardDefinition {
    aura(
        "Hope Against Hope",
        cost(&[generic(2), w()]),
        R::Creature,
        EquipBonus {
            scale: Some(EquipScale {
                filter: R::Creature,
                per_power: 1,
                per_toughness: 1,
                ..Default::default()
            }),
            conditional: vec![ConditionalEquipBonus {
                host_filter: creature_of(CreatureType::Human),
                keywords: vec![Keyword::FirstStrike],
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

/// Ragefire Hellkite — {4}{R}{R} 5/3 flier. Attacks: may sacrifice another creature for double strike.
pub fn ragefire_hellkite() -> CardDefinition {
    let fodder = || R::Creature.and(R::OtherThanSource);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(when(
            Predicate::SelectorExists(each(yours(fodder()))),
            Effect::MayDo {
                description: "Sacrifice another creature for double strike?".into(),
                body: Box::new(Effect::Seq(vec![
                    Effect::Sacrifice {
                        who: Selector::You,
                        count: Value::ONE,
                        filter: fodder(),
                    },
                    grant_eot(Selector::This, Keyword::DoubleStrike),
                ])),
            },
        ))],
        ..creature(
            "Ragefire Hellkite",
            cost(&[generic(4), r(), r()]),
            vec![CreatureType::Dragon],
            5,
            3,
        )
    }
}

/// Soul of Emancipation — {4}{G}{W}{U} 5/7. ETB: destroy up to three other nonland permanents; each
/// one's controller gets a 3/3 flying Angel.
pub fn soul_of_emancipation() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(up_to(
            3,
            R::Nonland.and(R::OtherThanSource),
            Effect::Seq(vec![
                Effect::Destroy {
                    what: Selector::Target(0),
                },
                Effect::CreateToken {
                    who: target_controller(),
                    count: Value::ONE,
                    definition: Arc::new(TokenDefinition {
                        keywords: vec![Keyword::Flying],
                        ..token("Angel", 3, 3, vec![Color::White], vec![CreatureType::Angel])
                    }),
                },
            ]),
        ))],
        ..creature(
            "Soul of Emancipation",
            cost(&[generic(4), g(), w(), u()]),
            vec![CreatureType::Avatar],
            5,
            7,
        )
    }
}

/// Aerial Modification — {4}{W} Aura on a creature or Vehicle: a Vehicle becomes a creature; +2/+2, flying.
pub fn aerial_modification() -> CardDefinition {
    aura(
        "Aerial Modification",
        cost(&[generic(4), w()]),
        R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)),
        EquipBonus {
            power: 2,
            toughness: 2,
            keywords: vec![Keyword::Flying],
            add_card_types: vec![CardType::Creature],
            ..Default::default()
        },
    )
}

/// Mysterious Tome // Chilling Chronicle — {2}{U}. {2}, {T}: draw and transform. Back — {1}, {T}: tap a
/// nonland permanent and transform.
pub fn mysterious_tome() -> CardDefinition {
    let turn = |mana, effect| ActivatedAbility {
        tap_cost: true,
        ..act(
            mana,
            Effect::Seq(vec![effect, Effect::Transform { what: Selector::This }]),
        )
    };
    let book = || Subtypes {
        artifact_subtypes: vec![ArtifactSubtype::Book],
        ..Default::default()
    };
    let chronicle = CardDefinition {
        color_indicator: vec![Color::Blue],
        subtypes: book(),
        activated_abilities: vec![turn(
            cost(&[generic(1)]),
            Effect::Tap {
                what: target_filtered(R::Nonland),
            },
        )],
        ..permanent("Chilling Chronicle", ManaCost::default(), CardType::Artifact)
    };
    CardDefinition {
        subtypes: book(),
        activated_abilities: vec![turn(cost(&[generic(2)]), draw(1))],
        back_face: Some(Box::new(chronicle)),
        ..permanent("Mysterious Tome", cost(&[generic(2), u()]), CardType::Artifact)
    }
}

/// Chainer's Torment — {3}{B} Saga. I, II: 2 damage to each opponent, gain 2. III: an X/X Nightmare
/// Horror that deals X to you, X half your life rounded up.
pub fn chainers_torment() -> CardDefinition {
    let torment = || {
        Effect::Seq(vec![
            deal(Selector::Player(PlayerRef::EachOpponent), Value::Const(2)),
            gain(2),
        ])
    };
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Saga],
            ..Default::default()
        },
        saga_chapters: vec![
            (1, torment()),
            (2, torment()),
            (
                3,
                Effect::WithX {
                    x: Value::HalfLifeRoundedUp(PlayerRef::You),
                    body: Box::new(Effect::Seq(vec![
                        mint(
                            Value::ONE,
                            TokenDefinition {
                                dynamic_pt: Some((Value::XFromCost, Value::XFromCost)),
                                ..token(
                                    "Nightmare Horror",
                                    0,
                                    0,
                                    vec![Color::Black],
                                    vec![CreatureType::Nightmare, CreatureType::Horror],
                                )
                            },
                        ),
                        Effect::ForEach {
                            selector: Selector::LastCreatedToken,
                            body: Box::new(Effect::DealDamageFrom {
                                source: Selector::TriggerSource,
                                to: Selector::You,
                                amount: Value::XFromCost,
                            }),
                        },
                    ])),
                },
            ),
        ],
        ..permanent("Chainer's Torment", cost(&[generic(3), b()]), CardType::Enchantment)
    }
}

/// Tresserhorn Sinks — snow land, enters tapped. {T}: add {B} or {R}.
pub fn tresserhorn_sinks() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        static_abilities: vec![crate::sets::enters_tapped()],
        ..crate::sets::dual_land_untyped("Tresserhorn Sinks", Color::Black, Color::Red, vec![])
    }
}

/// Noxious Hatchling — {3}{B/G} 6/6 wither with four −1/−1 counters; black and green spells peel them off.
pub fn noxious_hatchling() -> CardDefinition {
    let shed = |color| {
        you_cast(
            R::HasColor(color),
            Effect::RemoveCounter {
                what: Selector::This,
                kind: CounterType::MinusOneMinusOne,
                amount: Value::ONE,
            },
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Wither],
        enters_with_counters: Some((CounterType::MinusOneMinusOne, Value::Const(4))),
        triggered_abilities: vec![shed(Color::Black), shed(Color::Green)],
        ..creature(
            "Noxious Hatchling",
            cost(&[generic(3), hybrid(Color::Black, Color::Green)]),
            vec![CreatureType::Elemental],
            6,
            6,
        )
    }
}

/// Spare from Evil — {1}{W}. Creatures you control gain protection from non-Human creatures.
pub fn spare_from_evil() -> CardDefinition {
    card(
        "Spare from Evil",
        cost(&[generic(1), w()]),
        CardType::Instant,
        grant_eot(
            each(yours(R::Creature)),
            Keyword::ProtectionFromMatching(Arc::new(
                R::Creature.and(creature_of(CreatureType::Human).negate()),
            )),
        ),
    )
}

/// Chillerpillar — {3}{U} snow 3/3. {4}{S}{S}: monstrosity 2; flying while monstrous.
pub fn chillerpillar() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        activated_abilities: vec![monstrosity(cost(&[generic(4), snow_mana(), snow_mana()]), 2)],
        static_abilities: vec![static_ab(
            "As long as this creature is monstrous, it has flying.",
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword: Keyword::Flying,
                condition: Predicate::SourceIsMonstrous,
            },
        )],
        ..creature("Chillerpillar", cost(&[generic(3), u()]), vec![CreatureType::Insect], 3, 3)
    }
}

/// Rowan, Fearless Sparkmage — {3}{R}{R}, loyalty 5. +1: +3/+0 and first strike. −2: 1 damage to each of
/// up to two creatures, which can't block. −9: borrow every creature.
pub fn rowan_fearless_sparkmage() -> CardDefinition {
    let all = || each(R::Creature);
    walker(
        "Rowan, Fearless Sparkmage",
        cost(&[generic(3), r(), r()]),
        PlaneswalkerSubtype::Rowan,
        5,
        vec![
            (
                1,
                up_to(
                    1,
                    R::Creature,
                    Effect::Seq(vec![
                        pump(Selector::Target(0), 3, 0),
                        grant_eot(Selector::Target(0), Keyword::FirstStrike),
                    ]),
                ),
            ),
            (
                -2,
                up_to(
                    2,
                    R::Creature,
                    Effect::Seq(vec![
                        deal(Selector::Target(0), Value::ONE),
                        grant_eot(Selector::Target(0), Keyword::CantBlock),
                    ]),
                ),
            ),
            (
                -9,
                Effect::Seq(vec![
                    Effect::GainControl {
                        what: all(),
                        to: None,
                        duration: Duration::EndOfTurn,
                    },
                    Effect::Untap { what: all(), up_to: None },
                    grant_eot(all(), Keyword::Haste),
                ]),
            ),
        ],
    )
}

/// Gallant Fowlknight — {3}{W} 3/4. ETB: your creatures get +1/+0; your Kithkin also first strike.
pub fn gallant_fowlknight() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            pump(each(yours(R::Creature)), 1, 0),
            grant_eot(
                each(yours(R::Creature.and(creature_of(CreatureType::Kithkin)))),
                Keyword::FirstStrike,
            ),
        ]))],
        ..creature(
            "Gallant Fowlknight",
            cost(&[generic(3), w()]),
            vec![CreatureType::Kithkin, CreatureType::Knight],
            3,
            4,
        )
    }
}

/// Render Inert — {2}{B}. Remove up to five counters from target permanent; draw a card.
pub fn render_inert() -> CardDefinition {
    card(
        "Render Inert",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::RemoveCountersUpTo {
                what: target_filtered(R::Permanent),
                amount: Value::Const(5),
                only_helpful: true,
            },
            draw(1),
        ]),
    )
}

/// Aetherblade Agent // Gitaxian Mindstinger — {1}{B} 1/1 deathtouch. {4}{U/P}: transform. Back: 3/3
/// deathtouch, draws on connecting with a player or battle.
pub fn aetherblade_agent() -> CardDefinition {
    let mindstinger = CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource).or_battle(),
            effect: draw(1),
        }],
        ..back(
            "Gitaxian Mindstinger",
            vec![Color::Blue, Color::Black],
            vec![CreatureType::Phyrexian, CreatureType::Rogue],
            3,
            3,
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(
                cost(&[generic(4), crate::mana::phyrexian(Color::Blue)]),
                Effect::Transform { what: Selector::This },
            )
        }],
        back_face: Some(Box::new(mindstinger)),
        ..creature(
            "Aetherblade Agent",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Stall for Time — {2}{W}, kicker {1}{U}. Tap up to two creatures, stunned if kicked; draw a card.
pub fn stall_for_time() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), u()]))],
        ..card(
            "Stall for Time",
            cost(&[generic(2), w()]),
            CardType::Instant,
            Effect::Seq(vec![
                up_to(
                    2,
                    R::Creature,
                    Effect::Seq(vec![
                        Effect::Tap {
                            what: Selector::Target(0),
                        },
                        when(
                            Predicate::SpellWasKicked,
                            Effect::AddCounter {
                                what: Selector::Target(0),
                                kind: CounterType::Stun,
                                amount: Value::ONE,
                            },
                        ),
                    ]),
                ),
                draw(1),
            ]),
        )
    }
}

/// Master of Winds — {2}{U}{U} 1/4 flier. ETB: draw two, discard one. Your instants, sorceries and Wizard
/// spells may turn it 4/1 or 1/4.
pub fn master_of_winds() -> CardDefinition {
    let shape = |power, toughness| Effect::SetBasePT {
        what: Selector::This,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(Effect::Seq(vec![
                draw(2),
                Effect::Discard {
                    who: Selector::You,
                    amount: Value::ONE,
                    random: false,
                },
            ])),
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::Any(
                    vec![
                        cast_is_instant_or_sorcery(),
                        Predicate::EntityMatches {
                            what: Selector::TriggerSource,
                            filter: creature_of(CreatureType::Wizard),
                        },
                    ],
                )),
                effect: Effect::MayDo {
                    description: "Change Master of Winds' base power and toughness?".into(),
                    body: Box::new(Effect::ChooseMode(vec![shape(4, 1), shape(1, 4)])),
                },
            },
        ],
        ..creature(
            "Master of Winds",
            cost(&[generic(2), u(), u()]),
            vec![CreatureType::Sphinx, CreatureType::Wizard],
            1,
            4,
        )
    }
}

/// Slimy Piper — {1}{G} 2/1. Attacks: +1/+1; with four creatures, +2/+2 and indestructible instead.
pub fn slimy_piper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::If {
            cond: Predicate::SelectorCountAtLeast {
                sel: each(yours(R::Creature)),
                n: Value::Const(4),
            },
            then: Box::new(Effect::Seq(vec![
                pump(Selector::This, 2, 2),
                grant_eot(Selector::This, Keyword::Indestructible),
            ])),
            else_: Box::new(pump(Selector::This, 1, 1)),
        })],
        ..creature(
            "Slimy Piper",
            cost(&[generic(1), g()]),
            vec![CreatureType::Fungus, CreatureType::Bard],
            2,
            1,
        )
    }
}

/// Blossom Prancer — {3}{G}{G} 4/4 reach. ETB: dig five for a creature or enchantment; on a miss gain 4.
pub fn blossom_prancer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![etb(Effect::LookPickToHand(Box::new(LookPick {
            then_if_not_picked: Some(Box::new(gain(4))),
            ..dig(5, R::Creature.or(R::Enchantment))
        })))],
        ..creature(
            "Blossom Prancer",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Spirit],
            4,
            4,
        )
    }
}

/// Faerie Mechanist — {3}{U} 2/2 flier. ETB: dig three for an artifact, the rest to the bottom in any order.
pub fn faerie_mechanist() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::LookPickToHand(Box::new(LookPick {
            rest_bottom_random: false,
            ..dig(3, R::Artifact)
        })))],
        ..creature(
            "Faerie Mechanist",
            cost(&[generic(3), u()]),
            vec![CreatureType::Faerie, CreatureType::Artificer],
            2,
            2,
        )
    }
}

/// Kargan Dragonlord — {R}{R} 2/2. Level up {R}. 4-7: 4/4 flying. 8+: 8/8 flying, trample and "{R}: +1/+0."
pub fn kargan_dragonlord() -> CardDefinition {
    CardDefinition {
        level_bands: vec![
            LevelBand { min: 4, max: Some(7), power: 4, toughness: 4, keywords: vec![Keyword::Flying] },
            LevelBand {
                min: 8,
                max: None,
                power: 8,
                toughness: 8,
                keywords: vec![Keyword::Flying, Keyword::Trample],
            },
        ],
        activated_abilities: vec![
            ActivatedAbility {
                sorcery_speed: true,
                ..act(
                    cost(&[r()]),
                    Effect::AddCounter {
                        what: Selector::This,
                        kind: CounterType::Level,
                        amount: Value::ONE,
                    },
                )
            },
            ActivatedAbility {
                condition: Some(Predicate::ValueAtLeast(
                    Value::CountersOn {
                        what: Arc::new(Selector::This),
                        kind: CounterType::Level,
                    },
                    Value::Const(8),
                )),
                ..act(cost(&[r()]), pump(Selector::This, 1, 0))
            },
        ],
        ..creature(
            "Kargan Dragonlord",
            cost(&[r(), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Paraselene — {2}{W}. Destroy all enchantments; gain 1 life for each.
pub fn paraselene() -> CardDefinition {
    card(
        "Paraselene",
        cost(&[generic(2), w()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: each(R::Enchantment),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::PermanentsDestroyedThisResolution,
            },
        ]),
    )
}

/// Shadow Prophecy — {2}{B}. Domain — look that deep, take up to two, the rest to the graveyard; lose 2.
pub fn shadow_prophecy() -> CardDefinition {
    card(
        "Shadow Prophecy",
        cost(&[generic(2), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::DomainCount(PlayerRef::You),
                take: Some(Value::Const(2)),
                optional: true,
                rest_to_graveyard: true,
                ..Default::default()
            })),
            Effect::LoseLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Artificer's Hex — {B} Aura on an Equipment. Your upkeep: destroy the creature it's attached to.
pub fn artificers_hex() -> CardDefinition {
    let wearer = || Selector::attached_to(enchanted());
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl)
                .with_filter(Predicate::SelectorExists(wearer())),
            effect: Effect::Destroy { what: wearer() },
        }],
        ..aura(
            "Artificer's Hex",
            cost(&[b()]),
            R::HasArtifactSubtype(ArtifactSubtype::Equipment),
            EquipBonus::default(),
        )
    }
}

/// Blazethorn Scarecrow — {5} 3/3. Haste with a red creature, wither with a green one.
pub fn blazethorn_scarecrow() -> CardDefinition {
    let while_you_have = |description, color, keyword| {
        static_ab(
            description,
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword,
                condition: Predicate::SelectorExists(each(yours(R::Creature.and(R::HasColor(color))))),
            },
        )
    };
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        static_abilities: vec![
            while_you_have(
                "This creature has haste as long as you control a red creature.",
                Color::Red,
                Keyword::Haste,
            ),
            while_you_have(
                "This creature has wither as long as you control a green creature.",
                Color::Green,
                Keyword::Wither,
            ),
        ],
        ..creature(
            "Blazethorn Scarecrow",
            cost(&[generic(5)]),
            vec![CreatureType::Scarecrow],
            3,
            3,
        )
    }
}

/// Furyblade Vampire — {1}{R} 1/2 trample. Your combat: may discard a card for +3/+0.
pub fn furyblade_vampire() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![step(
            TurnStep::BeginCombat,
            EventScope::YourControl,
            Effect::MayDiscard {
                description: "Discard a card for +3/+0?".into(),
                count: Value::ONE,
                then: Box::new(pump(Selector::This, 3, 0)),
                else_: None,
            },
        )],
        ..creature(
            "Furyblade Vampire",
            cost(&[generic(1), r()]),
            vec![CreatureType::Vampire, CreatureType::Berserker],
            1,
            2,
        )
    }
}

/// Durable Handicraft — {1}{G}. Pay {1} to put a counter on your entering creature. {5}{G}, sacrifice: one
/// on each creature you control.
pub fn durable_handicraft() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature,
                },
            ),
            effect: Effect::MayPay {
                description: "Pay {1} to put a +1/+1 counter on that creature?".into(),
                mana_cost: cost(&[generic(1)]),
                body: Box::new(counters(Selector::TriggerSource, 1)),
                else_: None,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(cost(&[generic(5), g()]), counters(each(yours(R::Creature)), 1))
        }],
        ..permanent("Durable Handicraft", cost(&[generic(1), g()]), CardType::Enchantment)
    }
}

/// Jiang Yanggu — {4}{G}, loyalty 4. +1: +2/+2. −1: Mowu, unless you have him. −5: trample and +X/+X, X
/// your lands.
pub fn jiang_yanggu() -> CardDefinition {
    let mowu = TokenDefinition {
        supertypes: vec![Supertype::Legendary],
        ..token("Mowu", 3, 3, vec![Color::Green], vec![CreatureType::Dog])
    };
    let lands = || Value::PermanentCountControlledByMatching(PlayerRef::You, R::Land);
    walker(
        "Jiang Yanggu",
        cost(&[generic(4), g()]),
        PlaneswalkerSubtype::Yanggu,
        4,
        vec![
            (1, pump(target_filtered(R::Creature), 2, 2)),
            (
                -1,
                Effect::If {
                    cond: Predicate::SelectorExists(each(yours(R::Creature.and(R::HasName("Mowu".into()))))),
                    then: Box::new(Effect::Noop),
                    else_: Box::new(mint(Value::ONE, mowu)),
                },
            ),
            (
                -5,
                Effect::Seq(vec![
                    grant_eot(target_filtered(R::Creature), Keyword::Trample),
                    Effect::PumpPT {
                        what: Selector::Target(0),
                        power: lands(),
                        toughness: lands(),
                        duration: Duration::EndOfTurn,
                    },
                ]),
            ),
        ],
    )
}

/// Tandem Takedown — {1}{G}{G}. Up to two of your creatures get +1/+0 and bite another creature,
/// planeswalker or battle.
pub fn tandem_takedown() -> CardDefinition {
    let biter = |slot, filter: R| Selector::TargetFiltered { slot, filter };
    let bite = |slot| Effect::DealDamageEqualToPower {
        source: Selector::Target(slot),
        target: Selector::Target(0),
    };
    let victim = R::Creature.or(R::Planeswalker).or(R::HasCardType(CardType::Battle));
    card(
        "Tandem Takedown",
        cost(&[generic(1), g(), g()]),
        CardType::Instant,
        Effect::OptionalTargets {
            min: 1,
            body: Box::new(Effect::Seq(vec![
                Effect::PumpPT {
                    what: Selector::Both(
                        Arc::new(biter(1, yours(R::Creature).and(R::OtherThanTargetSlot(0)))),
                        Arc::new(biter(
                            2,
                            yours(R::Creature)
                                .and(R::OtherThanTargetSlot(0))
                                .and(R::OtherThanTargetSlot(1)),
                        )),
                    ),
                    power: Value::ONE,
                    toughness: Value::ZERO,
                    duration: Duration::EndOfTurn,
                },
                Effect::DealDamageEqualToPower {
                    source: Selector::Target(1),
                    target: target_filtered(victim),
                },
                bite(2),
            ])),
        },
    )
}

/// Corpse Cobble — {U}{B}, sacrifice any number of creatures: a menacing X/X Zombie, X their total power.
/// Flashback {3}{U}{B} with the same cost.
pub fn corpse_cobble() -> CardDefinition {
    let fodder = || AdditionalCastCost::SacrificeAnyNumber { filter: R::Creature };
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(3), u(), b()]))],
        additional_cast_cost: vec![fodder()],
        flashback_additional_cost: vec![fodder()],
        ..card(
            "Corpse Cobble",
            cost(&[u(), b()]),
            CardType::Instant,
            mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Menace],
                    dynamic_pt: Some((Value::SacrificedTotalPower, Value::SacrificedTotalPower)),
                    ..token(
                        "Zombie",
                        0,
                        0,
                        vec![Color::Blue, Color::Black],
                        vec![CreatureType::Zombie],
                    )
                },
            ),
        )
    }
}

/// Kin-Tree Invocation — {B}{G}. An X/X black and green Spirit Warrior, X your greatest toughness.
pub fn kin_tree_invocation() -> CardDefinition {
    let size = || Value::ToughnessOf(Arc::new(Selector::GreatestToughnessYouControl));
    card(
        "Kin-Tree Invocation",
        cost(&[b(), g()]),
        CardType::Sorcery,
        mint(
            Value::ONE,
            TokenDefinition {
                dynamic_pt: Some((size(), size())),
                ..token(
                    "Spirit Warrior",
                    0,
                    0,
                    vec![Color::Black, Color::Green],
                    vec![CreatureType::Spirit, CreatureType::Warrior],
                )
            },
        ),
    )
}

/// Dread Slaver — {3}{B}{B} 3/5. A creature it damaged this turn dies: it's yours, a black Zombie too.
pub fn dread_slaver() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::DamagedBySourceThisTurn,
                },
            ),
            effect: Effect::Seq(vec![
                onto_battlefield(Selector::TriggerSource),
                Effect::BecomeColor {
                    what: Selector::LastMoved,
                    colors: vec![Color::Black],
                    duration: Duration::Permanent,
                    additive: true,
                },
                Effect::AddCreatureTypes {
                    what: Selector::LastMoved,
                    creature_types: vec![CreatureType::Zombie],
                    duration: Duration::Permanent,
                },
            ]),
        }],
        ..creature(
            "Dread Slaver",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Zombie, CreatureType::Horror],
            3,
            5,
        )
    }
}

/// Eddytrail Hawk — {1}{W} 1/2 flier. ETB: {E}{E}. Attacks: pay {E} to give another attacker flying.
pub fn eddytrail_hawk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(energy(2)),
            on_attack(Effect::MayDo {
                description: "Pay {E} to give another attacker flying?".into(),
                body: Box::new(Effect::PayEnergy {
                    amount: 1,
                    then: Box::new(grant_eot(
                        target_filtered(R::Creature.and(R::IsAttacking).and(R::OtherThanSource)),
                        Keyword::Flying,
                    )),
                }),
            }),
        ],
        ..creature("Eddytrail Hawk", cost(&[generic(1), w()]), vec![CreatureType::Bird], 1, 2)
    }
}
