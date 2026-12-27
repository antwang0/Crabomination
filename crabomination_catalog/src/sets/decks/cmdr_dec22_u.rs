//! Commander-legal cards the EDHREC-ranked passes had skipped (ranks 9,800-25,030).
//! Tests in `tests/recent_b/cmdr_dec22_u.rs`.

use std::sync::Arc;

use crate::card::{ActivatedAbility, Adventure, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, MayPlayDuration, Prototype, SelectionRequirement as R, Selector, SplitCard, SplitHalf, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility, WardCost, Zone};
use crate::effect::shortcut::{target_filtered, target_any, on_target_opponent, etb, intervening_if, recheck_filter, on_attack, on_you_attack, on_dies, blocks, chosen_one};
use crate::effect::{Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, SpendRestriction, b, cost, g, generic, mono_hybrid, r, u, w, x};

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

fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
    }
}

fn ab(description: &'static str, effect: StaticEffect) -> Vec<StaticAbility> {
    vec![static_ab(description, effect)]
}

fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
}

fn instant_or_sorcery() -> R {
    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))
}

fn gain(n: i32) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

fn back(name: &'static str, colors: Vec<Color>, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        color_indicator: colors,
        ..creature(name, ManaCost::default(), types, p, t)
    }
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

fn creature_of(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

fn permanents(f: R) -> Selector {
    target_filtered(R::Permanent.and(f))
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo { description: description.into(), body: Box::new(body) }
}

fn cast_trigger(filter: R, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
            .with_filter(Predicate::CastSpellMatches(filter)),
        effect,
    }
}

fn creature_or_walker() -> R {
    R::Creature.or(R::Planeswalker)
}

fn grows_if(description: &'static str, condition: Predicate, power: i32, toughness: i32) -> StaticAbility {
    static_ab(description, StaticEffect::PumpSelfIf { condition, power, toughness, keywords: vec![] })
}

fn library_or_graveyard(name: &'static str) -> Effect {
    crate::sets::search_library_and_or_graveyard(R::HasName(name.into()))
}

/// Drain Life — {X}{1}{B} sorcery, {B} only on X. X damage to any target; gain what was dealt, up to what it had left.
pub fn drain_life() -> CardDefinition {
    let dealt = || Arc::new(Value::DamageDealtThisResolution);
    let is = |filter| Box::new(Predicate::EntityMatches { what: Selector::Target(0), filter });
    let life_before = Value::Sum(vec![Value::LifeOf(PlayerRef::Target(0)), Value::DamageDealtThisResolution]);
    CardDefinition {
        x_mana_color: Some(Color::Black),
        ..card(
            "Drain Life",
            cost(&[x(), generic(1), b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                deal(target_any(), Value::XFromCost),
                Effect::GainLife {
                    who: Selector::You,
                    // "Before the damage was dealt", read after it: toughness hasn't moved, the
                    // loyalty is what wasn't excess, the life total is what's left plus the damage.
                    amount: Value::IfPred {
                        pred: is(R::Creature),
                        then: Arc::new(Value::Min(dealt(), Arc::new(Value::ToughnessOf(Arc::new(Selector::Target(0)))))),
                        else_: Arc::new(Value::IfPred {
                            pred: is(R::Planeswalker),
                            then: Arc::new(Value::Diff(dealt(), Arc::new(Value::ExcessDamageDealtThisResolution))),
                            else_: Arc::new(Value::Min(dealt(), Arc::new(Value::NonNeg(Arc::new(life_before))))),
                        }),
                    },
                },
            ]),
        )
    }
}

/// Diminishing Returns — {2}{U}{U} sorcery. Hands and graveyards shuffled away, your top ten exiled, up to seven new cards each.
pub fn diminishing_returns() -> CardDefinition {
    card(
        "Diminishing Returns",
        cost(&[generic(2), u(), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::ShuffleHandAndGraveyardIntoLibrary { who: PlayerRef::EachPlayer },
            Effect::Exile { what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::Const(10) } },
            Effect::EachPlayerDrawsUpToElseGainsLife { who: PlayerRef::EachPlayer, max: 7, life_per_card: 0 },
        ]),
    )
}

/// Sprout — {G} instant. A 1/1 Saproling.
pub fn sprout() -> CardDefinition {
    card(
        "Sprout",
        cost(&[g()]),
        CardType::Instant,
        mint(Value::ONE, token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling])),
    )
}

/// Torment of Venom — {2}{B}{B} instant. Three -1/-1 counters; its controller loses 3 life, sacrifices another nonland permanent or discards.
pub fn torment_of_venom() -> CardDefinition {
    card(
        "Torment of Venom",
        cost(&[generic(2), b(), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::AddCounter {
                what: target_filtered(R::Creature),
                kind: CounterType::MinusOneMinusOne,
                amount: Value::Const(3),
            },
            Effect::Punisher {
                chooser: Selector::Player(target_controller()),
                options: vec![
                    Effect::LoseLife { who: Selector::You, amount: Value::Const(3) },
                    Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                    Effect::Sacrifice {
                        who: Selector::You,
                        count: Value::ONE,
                        filter: R::Permanent.and(R::Nonland).and(R::OtherThanTargetSlot(0)),
                    },
                ],
                otherwise: Box::new(Effect::LoseLife {
                    who: Selector::Player(PlayerRef::Triggerer),
                    amount: Value::Const(3),
                }),
            },
        ]),
    )
}

/// Lithoform Blight — {1}{B} Aura on a land. ETB: draw. The land is only "{T}: Add {C}" and "{T}, Pay 1 life: Add one mana of any color."
pub fn lithoform_blight() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draw(1))],
        ..aura(
            "Lithoform Blight",
            cost(&[generic(1), b()]),
            R::Land,
            EquipBonus {
                remove_abilities: true,
                set_land_types: Some(vec![]),
                activated_abilities: vec![
                    crate::sets::tap_add_colorless(),
                    ActivatedAbility {
                        tap_cost: true,
                        life_cost: 1,
                        effect: Effect::AddMana {
                            who: PlayerRef::You,
                            pool: ManaPayload::AnyOneColor(Value::ONE),
                        },
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        )
    }
}

/// Wake to Slaughter — {3}{B}{R} sorcery, flashback {4}{B}{R}. Two of your dead creatures: an opponent picks the one for your hand, the other returns hasty until the end step.
pub fn wake_to_slaughter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(4), b(), r()]))],
        ..card(
            "Wake to Slaughter",
            cost(&[generic(3), b(), r()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                up_to(2, R::Creature.from_your_graveyard(), Effect::Noop),
                // "An opponent" is the caster's pick.
                Effect::ChooseOpponentLedBy { lead: PlayerRef::HostileOpponent, then: Box::new(Effect::ChooseOneAmong {
                    // `AllTargets` sees the battlefield only.
                    what: Selector::Both(Arc::new(Selector::Target(0)), Arc::new(Selector::Target(1))),
                    chooser: PlayerRef::ChosenPlayerOfSource,
                    chosen: Box::new(to_hand(chosen_one())),
                    other: Box::new(Effect::Seq(vec![
                        Effect::Move {
                            what: Selector::SeparatedPile { chosen: false },
                            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                        },
                        Effect::GrantKeyword {
                            what: Selector::LastMoved,
                            keyword: Keyword::Haste,
                            duration: Duration::Permanent,
                        },
                        Effect::ExileAtNextEndStep { what: Selector::LastMoved },
                    ])),
                }) },
            ]),
        )
    }
}

/// Split the Spoils — {2}{G} sorcery. Exile up to five permanent cards from your graveyard in two piles; an opponent gives you one and bins the other.
pub fn split_the_spoils() -> CardDefinition {
    card(
        "Split the Spoils",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            up_to(5, R::PermanentCard.from_your_graveyard(), Effect::Exile { what: Selector::Target(0) }),
            Effect::ChooseOpponentLedBy { lead: PlayerRef::HostileOpponent, then: Box::new(Effect::SeparateIntoPiles {
                what: Selector::ExiledThisResolution { filter: R::Any },
                splitter: PlayerRef::You,
                chooser: PlayerRef::ChosenPlayerOfSource,
                chosen: Box::new(to_hand(chosen_one())),
                other: Box::new(Effect::Move {
                    what: Selector::SeparatedPile { chosen: false },
                    to: ZoneDest::Graveyard,
                }),
            }) },
        ]),
    )
}

/// Flameblade Angel — {4}{R}{R} 4/4 flier. An opponent's source damaging you or your permanent: you may ping its controller.
pub fn flameblade_angel() -> CardDefinition {
    let ping = |kind, scope, dealer| TriggeredAbility {
        event: EventSpec::new(kind, scope),
        effect: may("Deal 1 damage to that source's controller?", deal(Selector::Player(dealer), Value::ONE)),
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            ping(
                EventKind::PlayerDamaged,
                EventScope::OpponentSourceDamagedYou,
                PlayerRef::ControllerOf(Arc::new(Selector::TriggerSource)),
            ),
            ping(EventKind::DealtDamage, EventScope::OpponentSourceDamagedYourPermanent, PlayerRef::TriggerEventPlayer),
        ],
        ..creature("Flameblade Angel", cost(&[generic(4), r(), r()]), vec![CreatureType::Angel], 4, 4)
    }
}

/// Beckoning Will-o'-Wisp — {2}{W} 1/3 flier. Each of your combats, choose an opponent; creatures attacking them get +1/+0.
pub fn beckoning_will_o_wisp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![step(
            TurnStep::BeginCombat,
            EventScope::YourControl,
            Effect::ChoosePlayerForSource { opponent: true },
        )],
        static_abilities: ab(
            "Creatures attacking the last chosen player get +1/+0.",
            StaticEffect::PumpPT {
                applies_to: each(R::Creature.and(R::IsAttackingChosenPlayerOfSource)),
                power: 1,
                toughness: 0,
            },
        ),
        ..creature("Beckoning Will-o'-Wisp", cost(&[generic(2), w()]), vec![CreatureType::Spirit], 1, 3)
    }
}

/// Ninja's Kunai — {1} Equipment lending "{1}, {T}, Sacrifice Ninja's Kunai: 3 damage to any target." Equip {1}.
pub fn ninjas_kunai() -> CardDefinition {
    equipment(
        "Ninja's Kunai",
        cost(&[generic(1)]),
        cost(&[generic(1)]),
        EquipBonus {
            activated_abilities: vec![ActivatedAbility {
                tap_cost: true,
                sac_attachment_cost: true,
                ..act(cost(&[generic(1)]), Effect::DealDamageFrom {
                    source: Selector::SacrificedCard,
                    to: target_any(),
                    amount: Value::Const(3),
                })
            }],
            ..Default::default()
        },
    )
}

/// Hezrou // Demonic Stench — {5}{B}{B} 6/6: your creatures becoming blocked shrinks every blocker. Adventure {B}: each creature that blocked this turn gets -1/-1.
pub fn hezrou() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecomesBlocked, EventScope::YourControl).once_per_batch(),
            effect: pump(each(R::Creature.and(R::IsBlocking)), -1, -1),
        }],
        adventure: Some(Box::new(Adventure {
            name: "Demonic Stench",
            cost: cost(&[b()]),
            card_types: vec![CardType::Instant],
            effect: pump(each(R::Creature.and(R::BlockedThisTurn)), -1, -1),
        })),
        ..creature(
            "Hezrou",
            cost(&[generic(5), b(), b()]),
            vec![CreatureType::Frog, CreatureType::Demon],
            6,
            6,
        )
    }
}

/// Wildcall — {X}{G}{G} sorcery. Manifest the top card, then X +1/+1 counters on it.
pub fn wildcall() -> CardDefinition {
    card(
        "Wildcall",
        cost(&[x(), g(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Manifest { who: PlayerRef::You, amount: Value::ONE },
            Effect::AddCounter {
                what: Selector::LastMoved,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::XFromCost,
            },
        ]),
    )
}

/// Seedpod Caretaker — {2}{W} 2/2. ETB, choose one: a +1/+1 counter on your artifact or creature, or transform your Incubator token.
pub fn seedpod_caretaker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            counters(permanents(yours(R::Artifact.or(R::Creature))), 1),
            Effect::Transform { what: permanents(yours(R::HasName("Incubator".into()).and(R::IsToken))) },
        ]))],
        ..creature("Seedpod Caretaker", cost(&[generic(2), w()]), vec![CreatureType::Phyrexian, CreatureType::Cleric], 2, 2)
    }
}

/// Devour Intellect — {B} sorcery. Target opponent discards; with Treasure mana spent you pick the nonland card instead.
pub fn devour_intellect() -> CardDefinition {
    card(
        "Devour Intellect",
        cost(&[b()]),
        CardType::Sorcery,
        on_target_opponent(Effect::If {
            cond: Predicate::ValueAtLeast(Value::TreasureManaSpentToCastSource, Value::ONE),
            then: Box::new(Effect::DiscardChosen {
                from: Selector::Player(PlayerRef::Target(0)),
                count: Value::ONE,
                filter: R::Nonland,
            }),
            else_: Box::new(Effect::Discard {
                who: Selector::Player(PlayerRef::Target(0)),
                amount: Value::ONE,
                random: false,
            }),
        }),
    )
}

/// Retched Wretch — {2}{B} 4/2. Dies with a -1/-1 counter on it: it returns under its owner's control without abilities.
pub fn retched_wretch() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_dies(Effect::Seq(vec![
                Effect::ReturnSelf,
                Effect::LoseAllAbilities { what: Selector::LastMoved, duration: Duration::Permanent },
            ])),
            Predicate::TriggerSourceHadCounter(CounterType::MinusOneMinusOne),
        )],
        ..creature("Retched Wretch", cost(&[generic(2), b()]), vec![CreatureType::Goblin], 4, 2)
    }
}

/// Omen — {1}{U} sorcery. Rearrange your top three, you may shuffle, draw a card.
pub fn omen() -> CardDefinition {
    card(
        "Omen",
        cost(&[generic(1), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::RearrangeTop { who: PlayerRef::You, amount: Value::Const(3) },
            may("Shuffle your library?", Effect::ShuffleLibrary { who: PlayerRef::You }),
            draw(1),
        ]),
    )
}

/// Alluring Suitor // Deadly Dancer — {2}{R} 2/3; attacking with exactly two creatures transforms it into a 3/3 trampler that adds a kept {R}{R}.
pub fn alluring_suitor() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_you_attack(Effect::Transform { what: Selector::This }),
            Predicate::ValueEquals(Value::count(each(yours(R::Creature.and(R::IsAttacking)))), Value::Const(2)),
        )],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Trample],
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
                effect: Effect::AddManaKeptThisTurn { who: PlayerRef::You, colors: vec![Color::Red, Color::Red] },
            }],
            activated_abilities: vec![act(
                cost(&[r(), r()]),
                Effect::Seq(vec![
                    pump(Selector::This, 1, 0),
                    pump(target_filtered(R::Creature.and(R::OtherThanSource)), 1, 0),
                ]),
            )],
            ..back("Deadly Dancer", vec![Color::Red], vec![CreatureType::Vampire], 3, 3)
        })),
        ..creature("Alluring Suitor", cost(&[generic(2), r()]), vec![CreatureType::Vampire], 2, 3)
    }
}

/// Extirpate — {B} instant, split second. Exile every copy of a card in a graveyard from its owner's graveyard, hand and library.
pub fn extirpate() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::SplitSecond],
        ..card(
            "Extirpate",
            cost(&[b()]),
            CardType::Instant,
            Effect::ExileSameNameAsTarget {
                what: target_filtered(R::IsBasicLand.negate().from_any_graveyard()),
                draw_for_hand_exiles: false,
            },
        )
    }
}

/// Oath of Lim-Dûl — {3}{B} enchantment. Each 1 life you lose: sacrifice another permanent unless you discard a card. {B}{B}: draw.
pub fn oath_of_lim_dul() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LifeLost, EventScope::YourControl),
            effect: Effect::Repeat {
                count: Value::TriggerEventAmount,
                body: Box::new(Effect::UnlessPlayerPays {
                    who: PlayerRef::You,
                    cost: WardCost::Discard(1),
                    then: Box::new(Effect::Sacrifice {
                        who: Selector::You,
                        count: Value::ONE,
                        filter: R::Permanent.and(R::OtherThanSource),
                    }),
                    if_paid: None,
                }),
            },
        }],
        activated_abilities: vec![act(cost(&[b(), b()]), draw(1))],
        ..permanent("Oath of Lim-Dûl", cost(&[generic(3), b()]), CardType::Enchantment)
    }
}

/// Flame Discharge — {X}{R} instant. X damage to a creature or planeswalker, 2 more if you controlled a modified creature as you cast it.
pub fn flame_discharge() -> CardDefinition {
    CardDefinition {
        as_cast_condition: Some(Predicate::SelectorExists(each(yours(R::Creature.and(R::IsModified))))),
        ..card(
            "Flame Discharge",
            cost(&[x(), r()]),
            CardType::Instant,
            deal(
                target_filtered(creature_or_walker()),
                Value::IfPred {
                    pred: Box::new(Predicate::CastConditionHeld),
                    then: Arc::new(Value::Sum(vec![Value::XFromCost, Value::Const(2)])),
                    else_: Arc::new(Value::XFromCost),
                },
            ),
        )
    }
}

/// Warhost's Frenzy — {2}{R} instant, kicker {B}. Your creatures get +2/+0; kicked, each of yours that dies this turn draws a card.
pub fn warhosts_frenzy() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[b()]))],
        ..card(
            "Warhost's Frenzy",
            cost(&[generic(2), r()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(each(yours(R::Creature)), 2, 0),
                when(
                    Predicate::SpellWasKicked,
                    Effect::CreaturesYouControlDyingThisTurn { body: Box::new(draw(1)) },
                ),
            ]),
        )
    }
}

/// Fa'adiyah Seer — {1}{G} 1/1. {T}: draw a card and reveal it; discard it unless it's a land.
pub fn faadiyah_seer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                ManaCost::default(),
                Effect::Seq(vec![
                    draw(1),
                    when(
                        Predicate::All(vec![
                            Predicate::ValueAtLeast(Value::CardsDrawnThisEffect, Value::ONE),
                            Predicate::EntityMatches { what: Selector::LastCardYouDrew, filter: R::Nonland },
                        ]),
                        Effect::DiscardOneOfDrawn { count: Value::ONE },
                    ),
                ]),
            )
        }],
        ..creature("Fa'adiyah Seer", cost(&[generic(1), g()]), vec![CreatureType::Human, CreatureType::Shaman], 1, 1)
    }
}

/// Mul Daya Channelers — {1}{G}{G} 2/2, library top revealed. A creature on top: +3/+3. A land on top: "{T}: Add two mana of any one color."
pub fn mul_daya_channelers() -> CardDefinition {
    let on_top = |filter| Predicate::EntityMatches {
        what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE },
        filter,
    };
    CardDefinition {
        static_abilities: vec![
            static_ab("Play with the top card of your library revealed.", StaticEffect::TopOfLibraryRevealed),
            grows_if(
                "As long as the top card of your library is a creature card, this creature gets +3/+3.",
                on_top(R::Creature),
                3,
                3,
            ),
        ],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            condition: Some(on_top(R::Land)),
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::Const(2)) },
            ..Default::default()
        }],
        ..creature(
            "Mul Daya Channelers",
            cost(&[generic(1), g(), g()]),
            vec![CreatureType::Elf, CreatureType::Druid, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Goblin Snowman — {3}{R} 1/1. Blocks: no combat damage to or by it this turn. {T}: 1 damage to a creature it's blocking.
pub fn goblin_snowman() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![blocks(Effect::PreventAllCombatDamageInvolving { target: Selector::This, this_combat: false })],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: deal(target_filtered(R::Creature.and(R::BlockedBySourceNowOrAsItLeft)), Value::ONE),
            ..Default::default()
        }],
        ..creature("Goblin Snowman", cost(&[generic(3), r()]), vec![CreatureType::Goblin], 1, 1)
    }
}

/// Withering Wisps — {1}{B}{B} enchantment, sacrificed at an end step without creatures. {B}: 1 damage to everything, at most once per snow Swamp you control each turn.
pub fn withering_wisps() -> CardDefinition {
    let snow_swamps = yours(R::Land.and(R::HasLandType(LandType::Swamp)).and(R::IsSnow));
    CardDefinition {
        triggered_abilities: vec![intervening_if(filtered(
            step(TurnStep::End, EventScope::AnyPlayer, Effect::SacrificeSource),
            Predicate::Not(Box::new(Predicate::SelectorExists(each(R::Creature)))),
        ))],
        activated_abilities: vec![ActivatedAbility {
            // The cap is a count, so it is the condition; `u32::MAX` only records the uses.
            max_activations_per_turn: Some(u32::MAX),
            condition: Some(Predicate::ValueAtLeast(
                Value::count(each(snow_swamps)),
                Value::Sum(vec![Value::SourceActivationsThisTurn, Value::ONE]),
            )),
            ..act(
                cost(&[b()]),
                deal(
                    Selector::Both(
                        Arc::new(each(R::Creature)),
                        Arc::new(Selector::Player(PlayerRef::EachPlayer)),
                    ),
                    Value::ONE,
                ),
            )
        }],
        ..permanent("Withering Wisps", cost(&[generic(1), b(), b()]), CardType::Enchantment)
    }
}

/// Devouring Sugarmaw // Have for Dinner — {2}{B}{B} 6/6 menace, trample; your upkeep taps it unless you sacrifice an artifact, enchantment or token. Adventure {1}{W}: a Human and a Food.
pub fn devouring_sugarmaw() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Trample],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::MaySacrifice {
                description: "Sacrifice an artifact, enchantment or token?".into(),
                filter: R::Artifact.or(R::Enchantment).or(R::IsToken),
                count: Value::ONE,
                then: Box::new(Effect::Noop),
                else_: Some(Box::new(Effect::Tap { what: Selector::This })),
            },
        )],
        adventure: Some(Box::new(Adventure {
            name: "Have for Dinner",
            cost: cost(&[generic(1), w()]),
            card_types: vec![CardType::Instant],
            effect: Effect::Seq(vec![
                mint(Value::ONE, token("Human", 1, 1, vec![Color::White], vec![CreatureType::Human])),
                mint(Value::ONE, crabomination_base::tokens::food_token()),
            ]),
        })),
        ..creature("Devouring Sugarmaw", cost(&[generic(2), b(), b()]), vec![CreatureType::Horror], 6, 6)
    }
}

/// Failure // Comply — {1}{U} instant: target spell to its owner's hand. Comply {W}, aftermath: name a card your opponents can't cast until your next turn.
pub fn failure_comply() -> CardDefinition {
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[w()]),
                card_types: vec![CardType::Sorcery],
                effect: Effect::NameOpponentCastLock,
            },
            fuse: false,
            aftermath: true,
        })),
        ..card(
            "Failure // Comply",
            cost(&[generic(1), u()]),
            CardType::Instant,
            to_hand(target_filtered(R::IsSpellOnStack)),
        )
    }
}

/// Bog Hoodlums — {5}{B} 4/1 that can't block. ETB: clash; a win is a +1/+1 counter.
pub fn bog_hoodlums() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        triggered_abilities: vec![etb(Effect::ClashWithOpponent {
            on_win: Box::new(counters(Selector::This, 1)),
            on_lose: None,
            with: None,
        })],
        ..creature("Bog Hoodlums", cost(&[generic(5), b()]), vec![CreatureType::Goblin, CreatureType::Warrior], 4, 1)
    }
}

/// Countryside Crusher — {1}{R}{R} 3/3. Your upkeep: bin lands off the top until a nonland. A land reaching your graveyard grows it.
pub fn countryside_crusher() -> CardDefinition {
    let top = || Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE };
    CardDefinition {
        triggered_abilities: vec![
            step(
                TurnStep::Upkeep,
                EventScope::YourControl,
                // The next reveal happens exactly while the top card is a land.
                Effect::Seq(vec![
                    Effect::RevealTopOfLibrary { who: PlayerRef::You },
                    when(
                        Predicate::EntityMatches { what: top(), filter: R::Land },
                        Effect::RepeatWhile {
                            body: Box::new(Effect::Seq(vec![
                                Effect::Move { what: top(), to: ZoneDest::Graveyard },
                                Effect::RevealTopOfLibrary { who: PlayerRef::You },
                            ])),
                            again: Predicate::EntityMatches { what: top(), filter: R::Land },
                            max: u32::MAX,
                        },
                    ),
                ]),
            ),
            TriggeredAbility {
                event: EventSpec::new(EventKind::LandPutIntoGraveyard, EventScope::YourControl),
                effect: counters(Selector::This, 1),
            },
        ],
        ..creature("Countryside Crusher", cost(&[generic(1), r(), r()]), vec![CreatureType::Giant, CreatureType::Warrior], 3, 3)
    }
}

/// Begin the Invasion — {X}{W}{U}{B}{R}{G} sorcery. Up to X differently named battles from your library to the battlefield.
pub fn begin_the_invasion() -> CardDefinition {
    card(
        "Begin the Invasion",
        cost(&[x(), w(), u(), b(), r(), g()]),
        CardType::Sorcery,
        Effect::SearchUpToN {
            who: PlayerRef::You,
            filter: R::HasCardType(CardType::Battle).and(R::NameDiffersFromLastMoved),
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
            count: Value::XFromCost,
        },
    )
}

/// Chainflail Centipede — {2}{B} 2/2 Equipment creature, reconfigure {2}. It or the equipped creature attacking gets +2/+0.
pub fn chainflail_centipede() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Insect],
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Reconfigure(cost(&[generic(2)]))],
        triggered_abilities: vec![on_attack(pump(Selector::This, 2, 0))],
        equipped_bonus: Some(EquipBonus {
            triggers_on_equipment: true,
            triggered_abilities: vec![on_attack(pump(Selector::TriggerSource, 2, 0))],
            ..Default::default()
        }),
        ..creature("Chainflail Centipede", cost(&[generic(2), b()]), vec![], 2, 2)
    }
}

/// Watchers of the Dead — {2} 2/2. Exile it: each opponent keeps two cards of their choice in their graveyard and exiles the rest.
pub fn watchers_of_the_dead() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![ActivatedAbility {
            exile_self_cost: true,
            ..act(
                ManaCost::default(),
                Effect::EachPlayerDoes {
                    who: PlayerRef::EachOpponent,
                    body: Box::new(Effect::ChooseSomeAmong {
                        what: Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: R::Any },
                        chooser: PlayerRef::You,
                        count: Value::Const(2),
                        up_to: false,
                        chosen: Box::new(Effect::Noop),
                        other: Box::new(Effect::Exile { what: Selector::SeparatedPile { chosen: false } }),
                    }),
                },
            )
        }],
        ..creature("Watchers of the Dead", cost(&[generic(2)]), vec![CreatureType::Cat], 2, 2)
    }
}

/// Guardian of the Ages — {7} 7/7 defender. A creature attacking you or your planeswalker while it has defender trades that for trample.
pub fn guardian_of_the_ages() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Defender],
        triggered_abilities: vec![recheck_filter(filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::ControllerAttackedByOpponent),
                effect: Effect::Seq(vec![
                    Effect::LoseKeyword {
                        what: Selector::This,
                        keyword: Keyword::Defender,
                        duration: Duration::Permanent,
                    },
                    Effect::GrantKeyword {
                        what: Selector::This,
                        keyword: Keyword::Trample,
                        duration: Duration::Permanent,
                    },
                ]),
            },
            Predicate::EntityMatches { what: Selector::This, filter: R::HasKeyword(Keyword::Defender) },
        ))],
        ..creature("Guardian of the Ages", cost(&[generic(7)]), vec![CreatureType::Golem], 7, 7)
    }
}

/// Plated Pegasus — {2}{W} 1/2 flash flier. Every spell deals 1 less damage to each permanent or player.
pub fn plated_pegasus() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        static_abilities: ab(
            "If a spell would deal damage to a permanent or player, prevent 1 damage that spell would deal to that permanent or player.",
            StaticEffect::ReduceSpellDamageBy { amount: 1 },
        ),
        ..creature("Plated Pegasus", cost(&[generic(2), w()]), vec![CreatureType::Pegasus], 1, 2)
    }
}

/// Soldevi Digger — {2} artifact. {2}: the top card of your graveyard goes to the bottom of your library.
pub fn soldevi_digger() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2)]),
            Effect::Move {
                what: Selector::TakeLast {
                    inner: Arc::new(Selector::CardsInZone {
                        who: PlayerRef::You,
                        zone: Zone::Graveyard,
                        filter: R::Any,
                    }),
                    count: Arc::new(Value::ONE),
                },
                to: ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Bottom },
            },
        )],
        ..permanent("Soldevi Digger", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Initiates of the Ebon Hand — {B} 1/1. {1}: add {B}; the fourth use in a turn sacrifices it at the next end step.
pub fn initiates_of_the_ebon_hand() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            max_activations_per_turn: Some(u32::MAX),
            ..act(
                cost(&[generic(1)]),
                Effect::Seq(vec![
                    Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Black]) },
                    when(
                        Predicate::ValueAtLeast(Value::SourceActivationsThisTurn, Value::Const(4)),
                        Effect::SacrificeAtNextEndStep { what: Selector::This },
                    ),
                ]),
            )
        }],
        ..creature("Initiates of the Ebon Hand", cost(&[b()]), vec![CreatureType::Cleric], 1, 1)
    }
}

/// Flame Channeler // Embodiment of Flame — {1}{R} 2/2 that transforms when your spell deals damage; the 3/3 banks flame counters to impulse with {1}.
pub fn flame_channeler() -> CardDefinition {
    let burns = |effect| TriggeredAbility {
        event: EventSpec::new(EventKind::YourInstantOrSorceryDealtDamage, EventScope::YourControl),
        effect,
    };
    CardDefinition {
        triggered_abilities: vec![burns(Effect::Transform { what: Selector::This })],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![burns(Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Flame,
                amount: Value::ONE,
            })],
            activated_abilities: vec![ActivatedAbility {
                remove_counter_cost: Some((CounterType::Flame, 1)),
                ..act(
                    cost(&[generic(1)]),
                    Effect::ExileTopAndGrantMayPlay {
                        who: PlayerRef::You,
                        count: Value::ONE,
                        duration: MayPlayDuration::EndOfThisTurn,
                        pay_any_color: false,
                        max_mana_value: None,
                        pay_own_cost: true,
                        uncast_penalty: None,
                    },
                )
            }],
            ..back("Embodiment of Flame", vec![Color::Red], vec![CreatureType::Elemental, CreatureType::Wizard], 3, 3)
        })),
        ..creature("Flame Channeler", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 2)
    }
}

/// Advice from the Fae — {2/U}×3 sorcery. One of your top five to hand, two if you control the most creatures.
pub fn advice_from_the_fae() -> CardDefinition {
    let pip = || mono_hybrid(2, Color::Blue);
    card(
        "Advice from the Fae",
        cost(&[pip(), pip(), pip()]),
        CardType::Sorcery,
        Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(5),
            take: Some(Value::IfPred {
                pred: Box::new(Predicate::PlayerControlsMostOf { who: PlayerRef::You, filter: R::Creature }),
                then: Arc::new(Value::Const(2)),
                else_: Arc::new(Value::ONE),
            }),
            ..Default::default()
        })),
    )
}

/// Edifice of Authority — {3} artifact. {1}, {T}: a creature can't attack this turn, and a brick counter. With three bricks, {1}, {T}: a creature is shut off until your next turn.
pub fn edifice_of_authority() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[generic(1)]),
                    Effect::Seq(vec![
                        Effect::CantAttackThisTurn { what: target_filtered(R::Creature) },
                        Effect::AddCounter { what: Selector::This, kind: CounterType::Brick, amount: Value::ONE },
                    ]),
                )
            },
            ActivatedAbility {
                tap_cost: true,
                condition: Some(Predicate::SourceHasCountersAtLeast { counter: CounterType::Brick, n: 3 }),
                ..act(
                    cost(&[generic(1)]),
                    Effect::GrantKeywords {
                        what: target_filtered(R::Creature),
                        keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
                        duration: Duration::UntilNextTurn,
                    },
                )
            },
        ],
        ..permanent("Edifice of Authority", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Healing Grace — {W} instant. Prevent the next 3 damage a source of your choice would deal to any target this turn; gain 3 life.
pub fn healing_grace() -> CardDefinition {
    card(
        "Healing Grace",
        cost(&[w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::PreventNextFromChosenSourceTo {
                what: target_any(),
                amount: Some(Value::Const(3)),
                reflect_color: None,
            },
            gain(3),
        ]),
    )
}

/// Orcish Captain — {R} 1/1. {1}: flip a coin; target Orc creature gets +2/+0, or -0/-2 on a loss.
pub fn orcish_captain() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1)]),
            Effect::FlipCoin {
                count: Value::ONE,
                on_heads: Box::new(pump(target_filtered(R::Creature.and(creature_of(CreatureType::Orc))), 2, 0)),
                on_tails: Box::new(pump(Selector::Target(0), 0, -2)),
            },
        )],
        ..creature("Orcish Captain", cost(&[r()]), vec![CreatureType::Orc, CreatureType::Warrior], 1, 1)
    }
}

/// Oasis Ritualist — {3}{G} 2/4. {T}: one mana of any color. {T}, exert it: two mana of any one color.
pub fn oasis_ritualist() -> CardDefinition {
    let tap = |n| ActivatedAbility {
        tap_cost: true,
        effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::Const(n)) },
        ..Default::default()
    };
    CardDefinition {
        activated_abilities: vec![tap(1), ActivatedAbility { exert_cost: true, ..tap(2) }],
        ..creature("Oasis Ritualist", cost(&[generic(3), g()]), vec![CreatureType::Snake, CreatureType::Druid], 2, 4)
    }
}

/// Tundra Fumarole — {1}{R}{R} snow sorcery. 4 damage to a creature or planeswalker; a kept {C} for each {S} spent.
pub fn tundra_fumarole() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        ..card(
            "Tundra Fumarole",
            cost(&[generic(1), r(), r()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                deal(target_filtered(creature_or_walker()), Value::Const(4)),
                Effect::AddColorlessKeptThisTurn {
                    who: PlayerRef::You,
                    amount: Value::SnowManaSpentToCastSource,
                    restriction: None,
                },
            ]),
        )
    }
}

/// Malicious Malfunction — {1}{B}{B} sorcery. All creatures get -2/-2; creatures that would die this turn are exiled.
pub fn malicious_malfunction() -> CardDefinition {
    card(
        "Malicious Malfunction",
        cost(&[generic(1), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            pump(each(R::Creature), -2, -2),
            Effect::ExileDyingCreaturesThisTurn { filter: crate::card::SelectionRequirement::Creature },
        ]),
    )
}

/// To the Slaughter — {2}{B} instant. Target player sacrifices a creature or planeswalker; delirium: one of each.
pub fn to_the_slaughter() -> CardDefinition {
    let give = |filter| Effect::Sacrifice { who: Selector::Player(PlayerRef::Target(0)), count: Value::ONE, filter };
    card(
        "To the Slaughter",
        cost(&[generic(2), b()]),
        CardType::Instant,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::If {
                cond: Predicate::DeliriumActive { who: PlayerRef::You },
                then: Box::new(Effect::SacrificeOneOfEach {
                    who: Selector::Player(PlayerRef::Target(0)),
                    filters: vec![R::Creature, R::Planeswalker],
                }),
                else_: Box::new(give(creature_or_walker())),
            }),
        },
    )
}

/// Brightling — {1}{W}{W} 3/3. {W}: vigilance; {W}: lifelink; {W}: back to hand; {1}: +1/-1 or -1/+1.
pub fn brightling() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[w()]), grant_eot(Selector::This, Keyword::Vigilance)),
            act(cost(&[w()]), grant_eot(Selector::This, Keyword::Lifelink)),
            act(cost(&[w()]), to_hand(Selector::This)),
            act(
                cost(&[generic(1)]),
                crate::effect::shortcut::your_choice_of([
                    ("+1/-1", pump(Selector::This, 1, -1)),
                    ("-1/+1", pump(Selector::This, -1, 1)),
                ]),
            ),
        ],
        ..creature("Brightling", cost(&[generic(1), w(), w()]), vec![CreatureType::Shapeshifter], 3, 3)
    }
}

/// Sun-Blessed Mount — {3}{R}{W} 4/4. ETB: you may find Huatli, Dinosaur Knight.
pub fn sun_blessed_mount() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Search for Huatli, Dinosaur Knight?",
            library_or_graveyard("Huatli, Dinosaur Knight"),
        ))],
        ..creature("Sun-Blessed Mount", cost(&[generic(3), r(), w()]), vec![CreatureType::Dinosaur], 4, 4)
    }
}

/// Kefnet's Last Word — {2}{U}{U} sorcery. Gain control of an artifact, creature or enchantment; your lands skip their next untap.
pub fn kefnets_last_word() -> CardDefinition {
    card(
        "Kefnet's Last Word",
        cost(&[generic(2), u(), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::GainControl {
                what: permanents(R::Artifact.or(R::Creature).or(R::Enchantment)),
                to: None,
                duration: Duration::Permanent,
            },
            Effect::LandsDontUntapNextUntapStep { who: Selector::You },
        ]),
    )
}

/// Jodah's Avenger — {5}{U} 4/4. {0}: -1/-1 and your choice of double strike, protection from red, vigilance or shadow this turn.
pub fn jodahs_avenger() -> CardDefinition {
    let grant = |k| grant_eot(Selector::This, k);
    CardDefinition {
        activated_abilities: vec![act(
            ManaCost::default(),
            Effect::Seq(vec![
                pump(Selector::This, -1, -1),
                crate::effect::shortcut::your_choice_of([
                    ("Double strike", grant(Keyword::DoubleStrike)),
                    ("Protection", grant(Keyword::Protection(Color::Red))),
                    ("Vigilance", grant(Keyword::Vigilance)),
                    ("Shadow", grant(Keyword::Shadow)),
                ]),
            ]),
        )],
        ..creature("Jodah's Avenger", cost(&[generic(5), u()]), vec![CreatureType::Shapeshifter], 4, 4)
    }
}

/// Aggravate — {3}{R}{R} instant. 1 damage to each creature target player controls; those attack this turn if able.
pub fn aggravate() -> CardDefinition {
    card(
        "Aggravate",
        cost(&[generic(3), r(), r()]),
        CardType::Instant,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::Seq(vec![
                deal(Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature }, Value::ONE),
                grant_eot(Selector::DamagedThisResolution { filter: R::Creature }, Keyword::MustAttack),
            ])),
        },
    )
}

/// Cerebral Eruption — {2}{R}{R} sorcery. Target opponent's top card: its mana value in damage to them and their creatures; a land returns this to hand.
pub fn cerebral_eruption() -> CardDefinition {
    let top = || Selector::TopOfLibrary { who: PlayerRef::Target(0), count: Value::ONE };
    card(
        "Cerebral Eruption",
        cost(&[generic(2), r(), r()]),
        CardType::Sorcery,
        on_target_opponent(Effect::Seq(vec![
            Effect::RevealTopOfLibrary { who: PlayerRef::Target(0) },
            deal(
                Selector::Both(
                    Arc::new(Selector::Player(PlayerRef::Target(0))),
                    Arc::new(Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature }),
                ),
                Value::ManaValueOf(Arc::new(top())),
            ),
            when(Predicate::EntityMatches { what: top(), filter: R::Land }, Effect::ReturnResolvingSpellToHand),
        ])),
    )
}

/// Corpseweft — {2}{B} enchantment. {1}{B}, exile one or more creature cards from your graveyard: a tapped Zombie Horror twice as big as that many.
pub fn corpseweft() -> CardDefinition {
    let size = || Value::Times(Arc::new(Value::XFromCost), Arc::new(Value::Const(2)));
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            exile_other_filter: Some((R::Creature, 1)),
            exile_other_x: true,
            x_nonzero: true,
            ..act(
                cost(&[generic(1), b()]),
                mint(
                    Value::ONE,
                    TokenDefinition {
                        tapped: true,
                        dynamic_pt: Some((size(), size())),
                        ..token(
                            "Zombie Horror",
                            0,
                            0,
                            vec![Color::Black],
                            vec![CreatureType::Zombie, CreatureType::Horror],
                        )
                    },
                ),
            )
        }],
        ..permanent("Corpseweft", cost(&[generic(2), b()]), CardType::Enchantment)
    }
}

/// Imaginary Threats — {2}{U}{U} instant, cycling {2}. Target opponent's creatures attack this turn if able and skip that player's next untap.
pub fn imaginary_threats() -> CardDefinition {
    let them = || Selector::Player(PlayerRef::Target(0));
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Imaginary Threats",
            cost(&[generic(2), u(), u()]),
            CardType::Instant,
            on_target_opponent(Effect::Seq(vec![
                Effect::AttackIfAbleThisTurn { who: them() },
                Effect::CreaturesDontUntapNextUntapStep { who: them() },
            ])),
        )
    }
}

/// Qarsi Deceiver — {1}{U} 0/4. {T}: {C} for face-down creature spells and turning creatures face up.
pub fn qarsi_deceiver() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::Colorless(Value::ONE)),
                    SpendRestriction::FaceDownSpellsOrTurnFaceUp,
                ),
            },
            ..Default::default()
        }],
        ..creature("Qarsi Deceiver", cost(&[generic(1), u()]), vec![CreatureType::Snake, CreatureType::Wizard], 0, 4)
    }
}

/// Enormous Energy Blade — {2}{B} Equipment: +4/+0, and it taps what it's put on. Equip {2}.
pub fn enormous_energy_blade() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameAttached, EventScope::SelfSource),
            effect: Effect::Tap { what: enchanted() },
        }],
        ..equipment(
            "Enormous Energy Blade",
            cost(&[generic(2), b()]),
            cost(&[generic(2)]),
            EquipBonus { power: 4, ..Default::default() },
        )
    }
}

/// Serra Disciple — {1}{W} 1/1 flying, first strike. Casting a historic spell: +1/+1 this turn.
pub fn serra_disciple() -> CardDefinition {
    let saga = R::HasEnchantmentSubtype(EnchantmentSubtype::Saga);
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::FirstStrike],
        triggered_abilities: vec![cast_trigger(
            R::Artifact.or(R::HasSupertype(Supertype::Legendary)).or(saga),
            pump(Selector::This, 1, 1),
        )],
        ..creature("Serra Disciple", cost(&[generic(1), w()]), vec![CreatureType::Bird, CreatureType::Cleric], 1, 1)
    }
}

/// Tower Above — {2/G}×3 sorcery. +4/+4, trample, wither, and "when this creature attacks, target creature blocks it this turn if able."
pub fn tower_above() -> CardDefinition {
    let pip = || mono_hybrid(2, Color::Green);
    card(
        "Tower Above",
        cost(&[pip(), pip(), pip()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), 4, 4),
            Effect::GrantKeywords {
                what: Selector::Target(0),
                keywords: vec![Keyword::Trample, Keyword::Wither],
                duration: Duration::EndOfTurn,
            },
            Effect::GrantTriggeredAbility {
                what: Selector::Target(0),
                trigger: Box::new(on_attack(Effect::MustBlockTarget {
                    blocker: target_filtered(R::Creature),
                    attacker: Selector::This,
                })),
                duration: Duration::EndOfTurn,
            },
        ]),
    )
}

/// Saiba Trespassers — {4}{U} 3/5. Channel {3}{U}: tap up to two creatures you don't control; they skip their next untap.
pub fn saiba_trespassers() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![ActivatedAbility {
            from_hand: true,
            discard_self_cost: true,
            ..act(
                cost(&[generic(3), u()]),
                up_to(
                    2,
                    R::Creature.and(R::ControlledByYou.negate()),
                    Effect::Seq(vec![
                        Effect::Tap { what: Selector::Target(0) },
                        Effect::SkipNextUntap { what: Selector::Target(0) },
                    ]),
                ),
            )
        }],
        ..creature("Saiba Trespassers", cost(&[generic(4), u()]), vec![CreatureType::Moonfolk, CreatureType::Rogue], 3, 5)
    }
}

/// Hellkite Hatchling — {2}{R}{G} 2/2 devour 1, with flying and trample if it devoured a creature.
pub fn hellkite_hatchling() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Devour(1)],
        static_abilities: ab(
            "This creature has flying and trample if it devoured a creature.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::ValueAtLeast(Value::DevouredMatching(R::Any), Value::ONE),
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::Flying, Keyword::Trample],
            },
        ),
        ..creature("Hellkite Hatchling", cost(&[generic(2), r(), g()]), vec![CreatureType::Dragon], 2, 2)
    }
}

/// Tawnos's Tinkering — {3}{G} instant. Two +1/+1 counters on your artifact, creature or land and untap it; a noncreature becomes a 0/0 creature too.
pub fn tawnoss_tinkering() -> CardDefinition {
    card(
        "Tawnos's Tinkering",
        cost(&[generic(3), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            counters(permanents(yours(R::Artifact.or(R::Creature).or(R::Land))), 2),
            Effect::Untap { what: Selector::Target(0), up_to: None },
            when(
                Predicate::EntityMatches { what: Selector::Target(0), filter: R::Noncreature },
                Effect::BecomeCreature {
                    what: Selector::Target(0),
                    power: Value::ZERO,
                    toughness: Value::ZERO,
                    creature_types: vec![],
                    keywords: vec![],
                    duration: Duration::Permanent,
                },
            ),
        ]),
    )
}

/// Invasive Surgery — {U} instant. Counter target sorcery spell; delirium strips its namesakes from the controller's graveyard, hand and library.
pub fn invasive_surgery() -> CardDefinition {
    let sorcery = || target_filtered(R::IsSpellOnStack.and(R::HasCardType(CardType::Sorcery)));
    card(
        "Invasive Surgery",
        cost(&[u()]),
        CardType::Instant,
        // Delirium is asked once the spell is countered (ruling): a sorcery of
        // your own in your graveyard counts.
        Effect::Seq(vec![
            Effect::CounterSpell { what: sorcery() },
            Effect::If {
                cond: Predicate::DeliriumActive { who: PlayerRef::You },
                then: Box::new(Effect::ExileSameNameAsTarget { what: Selector::Target(0), draw_for_hand_exiles: false }),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Nullhide Ferox — {2}{G}{G} 6/6 hexproof; you can't cast noncreature spells. {2}, any player: it loses all abilities this turn. An opponent's discard puts it onto the battlefield.
pub fn nullhide_ferox() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Hexproof],
        static_abilities: ab("You can't cast noncreature spells.", StaticEffect::ControllerCantCastNoncreatureSpells),
        opponent_discard_deploys: Some((CounterType::PlusOnePlusOne, 0)),
        activated_abilities: vec![ActivatedAbility {
            any_player: true,
            ..act(
                cost(&[generic(2)]),
                Effect::LoseAllAbilities { what: Selector::This, duration: Duration::EndOfTurn },
            )
        }],
        ..creature("Nullhide Ferox", cost(&[generic(2), g(), g()]), vec![CreatureType::Beast], 6, 6)
    }
}

/// Etched Host Doombringer — {4}{B} 3/5. ETB, choose one: drain target opponent for 2, or swing target battle's defense by three.
pub fn etched_host_doombringer() -> CardDefinition {
    let battle = || target_filtered(R::HasCardType(CardType::Battle));
    let defense = CounterType::Defense;
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            Effect::Drain { from: target_filtered(R::OpponentPlayer), to: Selector::You, amount: Value::Const(2) },
            Effect::If {
                cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::ProtectedByOpponent },
                then: Box::new(Effect::RemoveCounter {
                    what: battle(),
                    kind: defense,
                    amount: Value::Const(3),
                }),
                else_: Box::new(Effect::AddCounter { what: battle(), kind: defense, amount: Value::Const(3) }),
            },
        ]))],
        ..creature("Etched Host Doombringer", cost(&[generic(4), b()]), vec![CreatureType::Phyrexian, CreatureType::Demon], 3, 5)
    }
}

/// Ice Cage — {1}{U} Aura. The creature can't attack, block or activate abilities; targeting it destroys the Cage.
pub fn ice_cage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::AnyPlayer)
                .with_filter(Predicate::TriggerSourceIsSourceHost),
            effect: Effect::Destroy { what: Selector::This },
        }],
        ..aura(
            "Ice Cage",
            cost(&[generic(1), u()]),
            R::Creature,
            EquipBonus {
                keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
                ..Default::default()
            },
        )
    }
}

/// Hazoret's Undying Fury — {4}{R}{R} sorcery. Shuffle, exile four, cast any of mana value 5 or less for free; your lands skip their next untap.
pub fn hazorets_undying_fury() -> CardDefinition {
    card(
        "Hazoret's Undying Fury",
        cost(&[generic(4), r(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::ShuffleLibrary { who: PlayerRef::You },
            Effect::Exile { what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::Const(4) } },
            // Before the casts: a suspended cast resumes past it either way, and the lock is on you, not the lands.
            Effect::LandsDontUntapNextUntapStep { who: Selector::You },
            Effect::CastAnyOrderWithoutPaying {
                what: Selector::ExiledThisResolution { filter: R::Nonland },
                source_zone: Zone::Exile,
                filter: Some(R::ManaValueAtMost(5)),
                cap: None,
                total_mana_value: None,
                exile_after: false,
            },
        ]),
    )
}

/// Sage-Eye Avengers — {4}{U}{U} 4/5 prowess. Attacks: you may bounce a creature with less power than it.
pub fn sage_eye_avengers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![on_attack(may(
            "Return the creature to its owner's hand?",
            // "If its power is less": the target is any creature, the comparison waits for resolution.
            when(
                Predicate::EntityMatches { what: Selector::Target(0), filter: R::PowerLessThanSource },
                to_hand(target_filtered(R::Creature)),
            ),
        ))],
        ..creature("Sage-Eye Avengers", cost(&[generic(4), u(), u()]), vec![CreatureType::Djinn, CreatureType::Monk], 4, 5)
    }
}

/// Desynchronize — {4}{U} instant. Target nonland permanent goes to its owner's choice of library top or bottom; scry 2.
pub fn desynchronize() -> CardDefinition {
    card(
        "Desynchronize",
        cost(&[generic(4), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Move {
                what: permanents(R::Nonland),
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::OwnerChoice },
            },
            Effect::Scry { who: PlayerRef::You, amount: Value::Const(2) },
        ]),
    )
}

/// Heart of Yavimaya — a land that eats a Forest on the way in. {T}: {G}. {T}: target creature gets +1/+1.
pub fn heart_of_yavimaya() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "If this land would enter, sacrifice a Forest instead. If you do, put this land onto the battlefield. If you don't, put it into its owner's graveyard.",
            StaticEffect::EntersOnlyIfPaid {
                cost: WardCost::SacrificeMatchingN(
                    Arc::new(R::HasLandType(LandType::Forest).and(R::OtherThanSource)),
                    1,
                ),
                optional: false,
            },
        ),
        activated_abilities: vec![
            crate::sets::tap_add(Color::Green),
            ActivatedAbility { tap_cost: true, effect: pump(target_filtered(R::Creature), 1, 1), ..Default::default() },
        ],
        ..permanent("Heart of Yavimaya", ManaCost::default(), CardType::Land)
    }
}

/// Sandstalker Moloch — {1}{G}{G} 4/2 flash. ETB, if an opponent cast a blue or black spell this turn: a permanent card from your top four.
pub fn sandstalker_moloch() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![intervening_if(filtered(
            etb(Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(4),
                pick_filter: Some(R::PermanentCard),
                optional: true,
                rest_bottom_random: true,
                ..Default::default()
            }))),
            Predicate::ForAnyPlayer {
                who: PlayerRef::EachOpponent,
                pred: Box::new(Predicate::CastBlueOrBlackThisTurn { who: PlayerRef::You }),
            },
        ))],
        ..creature("Sandstalker Moloch", cost(&[generic(1), g(), g()]), vec![CreatureType::Lizard], 4, 2)
    }
}

/// Firefright Mage — {R} 1/1 Spellshaper. {1}{R}, {T}, discard a card: only artifact and red creatures can block target creature this turn.
pub fn firefright_mage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            ..act(
                cost(&[generic(1), r()]),
                grant_eot(
                    target_filtered(R::Creature),
                    Keyword::CantBeBlockedExceptBy(Arc::new(
                        R::Creature.and(R::Artifact.or(R::HasColor(Color::Red))),
                    )),
                ),
            )
        }],
        ..creature("Firefright Mage", cost(&[r()]), vec![CreatureType::Goblin, CreatureType::Spellshaper], 1, 1)
    }
}

/// Woodcaller Automaton — {10} 8/8, prototype {2}{G}{G} 3/3. ETB, if cast: untap your target land; it becomes a hasty Treefolk as big as this.
pub fn woodcaller_automaton() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        prototype: Some(Box::new(Prototype { cost: cost(&[generic(2), g(), g()]), power: 3, toughness: 3 })),
        triggered_abilities: vec![intervening_if(filtered(
            etb(Effect::Seq(vec![
                Effect::Untap { what: target_filtered(yours(R::Land)), up_to: None },
                Effect::BecomeCreature {
                    what: Selector::Target(0),
                    power: Value::PowerOf(Arc::new(Selector::This)),
                    toughness: Value::ToughnessOf(Arc::new(Selector::This)),
                    creature_types: vec![CreatureType::Treefolk],
                    keywords: vec![Keyword::Haste],
                    duration: Duration::Permanent,
                },
            ])),
            Predicate::SourceWasCast,
        ))],
        ..creature("Woodcaller Automaton", cost(&[generic(10)]), vec![CreatureType::Construct], 8, 8)
    }
}

/// Lost in the Woods — {3}{G}{G} enchantment. Each creature attacking you or your planeswalker: a Forest off the top pulls it out of combat; the card goes to the bottom.
pub fn lost_in_the_woods() -> CardDefinition {
    let top = || Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE };
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::ControllerAttackedByOpponent),
            effect: Effect::Seq(vec![
                Effect::RevealTopOfLibrary { who: PlayerRef::You },
                when(
                    Predicate::EntityMatches { what: top(), filter: R::HasLandType(LandType::Forest) },
                    Effect::RemoveFromCombat { what: Selector::TriggerSource },
                ),
                Effect::Move {
                    what: top(),
                    to: ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Bottom },
                },
            ]),
        }],
        ..permanent("Lost in the Woods", cost(&[generic(3), g(), g()]), CardType::Enchantment)
    }
}

/// Maestros Ascendancy — {U}{B}{R} enchantment. Once each of your turns, cast an instant or sorcery from your graveyard by also sacrificing a creature; it's exiled after.
pub fn maestros_ascendancy() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Once during each of your turns, you may cast an instant or sorcery spell from your graveyard by sacrificing a creature in addition to paying its other costs. If a spell cast this way would be put into your graveyard, exile it instead.",
            StaticEffect::GraveyardCastBySacrificingOncePerTurn {
                filter: instant_or_sorcery(),
                sacrifice: R::Creature,
                exile_after: true,
            },
        ),
        ..permanent("Maestros Ascendancy", cost(&[u(), b(), r()]), CardType::Enchantment)
    }
}
