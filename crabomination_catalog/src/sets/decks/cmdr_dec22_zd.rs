//! EDHREC-ranked Commander cards no list had yet (ranks 24,599-28,300).
//! Tests in `tests/recent_b/cmdr_dec22_zd.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    CumulativeUpkeepCost, EnchantmentSubtype, EquipBonus, Escalate, EventKind, EventScope, EventSpec, ExileReturnZone,
    Keyword, LandType, SelectionRequirement as R, Selector, StaticAbility, Subtypes, TokenDefinition, TriggeredAbility,
    WardCost,
};
use crate::effect::shortcut::{
    add_any_one_color, choose_one_then, control_enchanted, dash, etb, intervening_if, on_attack, on_dies, raid_etb,
    target_any, target_filtered,
};
use crate::effect::{
    Duration, Effect, LibraryPosition, PlayerRef, Predicate, StaticEffect, Value, ZoneDest, ZoneRef, exile_from,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};
use crate::sets::enters_tapped;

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

fn opposing(f: R) -> Selector {
    target_filtered(f.and(R::ControlledByOpponent))
}

fn ab(description: &'static str, effect: StaticEffect) -> Vec<StaticAbility> {
    vec![static_ab(description, effect)]
}

fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
}

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn discard(who: Selector, n: i32, random: bool) -> Effect {
    Effect::Discard {
        who,
        amount: Value::Const(n),
        random,
    }
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo {
        description: description.into(),
        body: Box::new(body),
    }
}

fn tapping(effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        tap_cost: true,
        effect,
        ..Default::default()
    }
}

fn kind(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

fn control(f: R) -> Predicate {
    Predicate::SelectorExists(each(yours(f)))
}

fn subject(filter: R) -> Predicate {
    Predicate::EntityMatches {
        what: Selector::TriggerSource,
        filter,
    }
}

fn on_event(event: EventKind, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(event, scope),
        effect,
    }
}

fn this_event(event: EventKind, effect: Effect) -> TriggeredAbility {
    on_event(event, EventScope::SelfSource, effect)
}

fn host_event(event: EventKind, effect: Effect) -> TriggeredAbility {
    on_event(event, EventScope::EnchantedBySource, effect)
}

fn pump_self_if(condition: Predicate, power: i32, toughness: i32, keywords: Vec<Keyword>) -> StaticEffect {
    StaticEffect::PumpSelfIf {
        condition,
        power,
        toughness,
        keywords,
    }
}

fn gain(n: i32) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn kithkin() -> TokenDefinition {
    token(
        "Kithkin Soldier",
        1,
        1,
        vec![Color::White],
        vec![CreatureType::Kithkin, CreatureType::Soldier],
    )
}

fn another_of_each_counter() -> Effect {
    Effect::AddCounterOfEachKindOn {
        what: target_filtered(R::Permanent.or(R::Player)),
    }
}

/// "Five or more mana values among cards in your graveyard."
fn five_mana_values() -> Predicate {
    Predicate::ValueAtLeast(Value::DistinctManaValuesInGraveyard(PlayerRef::You), Value::Const(5))
}

fn one_or_both(modes: Vec<Effect>) -> Effect {
    Effect::ChooseModesCast {
        modes,
        min: 1,
        max: 2,
        allow_repeats: false,
    }
}

/// "When this enters, if you control a Desert or there is a Desert card in your graveyard, …"
fn desert_etb(effect: Effect) -> TriggeredAbility {
    let desert = R::HasLandType(LandType::Desert);
    let buried = Value::CardsInGraveyardMatching {
        who: PlayerRef::You,
        filter: desert.clone(),
    };
    intervening_if(etb(when(
        Predicate::Any(vec![control(desert), Predicate::ValueAtLeast(buried, Value::ONE)]),
        effect,
    )))
}

/// Monstrous Step — {4}{G} sorcery. Target creature gets +7/+7 until end of turn. Up to one other target
/// creature blocks it this turn if able. Cycling {2}
pub fn monstrous_step() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Monstrous Step",
            cost(&[generic(4), g()]),
            CardType::Sorcery,
            Effect::OptionalTargets {
                min: 1,
                body: Box::new(Effect::Seq(vec![
                    pump(target_filtered(R::Creature), 7, 7),
                    Effect::MustBlockTarget {
                        blocker: Selector::TargetFiltered {
                            slot: 1,
                            filter: R::Creature.and(R::OtherThanTargetSlot(0)),
                        },
                        attacker: Selector::Target(0),
                    },
                ])),
            },
        )
    }
}

/// Sustaining Spirit — {1}{W} 0/3. Cumulative upkeep {1}{W} Damage that would reduce your life total to less
/// than 1 reduces it to 1 instead.
pub fn sustaining_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[
            generic(1),
            w(),
        ])))],
        static_abilities: ab(
            "Damage that would reduce your life total to less than 1 reduces it to 1 instead.",
            StaticEffect::DamageWontReduceControllerLifeBelowOne {
                requires_creature: false,
            },
        ),
        ..creature(
            "Sustaining Spirit",
            cost(&[generic(1), w()]),
            vec![CreatureType::Angel, CreatureType::Spirit],
            0,
            3,
        )
    }
}

/// Charge of the Forever-Beast — {2}{G} sorcery. As an additional cost to cast this spell, reveal a creature
/// card from your hand. Charge of the Forever-Beast deals damage to target creature or planeswalker equal to the
/// revealed card's power.
pub fn charge_of_the_forever_beast() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::RevealFromHand { filter: R::Creature }],
        ..card(
            "Charge of the Forever-Beast",
            cost(&[generic(2), g()]),
            CardType::Sorcery,
            deal(
                target_filtered(R::Creature.or(R::Planeswalker)),
                Value::RevealedForCostPower,
            ),
        )
    }
}

/// Tamanoa — {R}{G}{W} 2/4. Whenever a noncreature source you control deals damage, you gain that much life.
pub fn tamanoa() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_event(
                EventKind::DealsDamage,
                EventScope::YourControl,
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::TriggerEventAmount,
                },
            ),
            subject(R::Creature.negate()),
        )],
        ..creature("Tamanoa", cost(&[r(), g(), w()]), vec![CreatureType::Spirit], 2, 4)
    }
}

/// Survivor of the Unseen — {2}{U} 2/1. Cumulative upkeep {2} {T}: Draw two cards, then put a card from your
/// hand on top of your library.
pub fn survivor_of_the_unseen() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(
            2,
        )])))],
        activated_abilities: vec![tapping(Effect::Seq(vec![
            draw(2),
            Effect::PutOnLibraryFromHand {
                who: PlayerRef::You,
                count: Value::ONE,
            },
        ]))],
        ..creature(
            "Survivor of the Unseen",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Maulfist Revolutionary — {1}{G}{G} 3/3. Trample When it enters or dies, for each kind of counter on target
/// permanent or player, give that permanent or player another counter of that kind.
pub fn maulfist_revolutionary() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(another_of_each_counter()), on_dies(another_of_each_counter())],
        ..creature(
            "Maulfist Revolutionary",
            cost(&[generic(1), g(), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Bull-Rush Bruiser — {3}{R} 4/3. Whenever it attacks, if your team controls another Warrior, it gains first
/// strike until end of turn.
pub fn bull_rush_bruiser() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(filtered(
            this_event(EventKind::Attacks, grant_eot(Selector::This, Keyword::FirstStrike)),
            Predicate::SelectorExists(each(kind(CreatureType::Warrior).and(R::OtherThanSource).and(crate::sets::your_teams()))),
        ))],
        ..creature(
            "Bull-Rush Bruiser",
            cost(&[generic(3), r()]),
            vec![CreatureType::Minotaur, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Isleback Spawn — {5}{U}{U} 4/8. Shroud It gets +4/+8 as long as a library has twenty or fewer cards in it.
pub fn isleback_spawn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Shroud],
        static_abilities: ab(
            "This creature gets +4/+8 as long as a library has twenty or fewer cards in it.",
            pump_self_if(
                Predicate::ForAnyPlayer {
                    who: PlayerRef::EachPlayer,
                    pred: Box::new(Predicate::ValueAtMost(
                        Value::LibrarySizeOf(PlayerRef::Triggerer),
                        Value::Const(20),
                    )),
                },
                4,
                8,
                vec![],
            ),
        ),
        ..creature(
            "Isleback Spawn",
            cost(&[generic(5), u(), u()]),
            vec![CreatureType::Kraken],
            4,
            8,
        )
    }
}

/// Giant Trap Door Spider — {1}{R}{G} 2/3. {1}{R}{G}, {T}: Exile it and target creature without flying that's
/// attacking you.
pub fn giant_trap_door_spider() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(1), r(), g()]),
                Effect::Seq(vec![
                    when(Predicate::SourceOnBattlefield, Effect::Exile { what: Selector::This }),
                    Effect::Exile {
                        what: target_filtered(
                            R::Creature
                                .and(R::IsAttackingYou)
                                .and(R::HasKeyword(Keyword::Flying).negate()),
                        ),
                    },
                ]),
            )
        }],
        ..creature(
            "Giant Trap Door Spider",
            cost(&[generic(1), r(), g()]),
            vec![CreatureType::Spider],
            2,
            3,
        )
    }
}

/// Aggression — {2}{R} enchantment. Enchant non-Wall creature Enchanted creature has first strike and trample.
/// At the beginning of the end step of enchanted creature's controller, destroy that creature if it didn't
/// attack this turn.
pub fn aggression() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            step(
                TurnStep::End,
                EventScope::AnyPlayer,
                when(
                    Predicate::EntityMatches {
                        what: Selector::HostAsTriggered,
                        filter: R::AttackedThisTurn.negate(),
                    },
                    Effect::Destroy { what: Selector::HostAsTriggered },
                ),
            ),
            Predicate::IsTurnOf(PlayerRef::ControllerOf(Arc::new(enchanted()))),
        )],
        ..aura(
            "Aggression",
            cost(&[generic(2), r()]),
            R::Creature.and(kind(CreatureType::Wall).negate()),
            EquipBonus {
                keywords: vec![Keyword::FirstStrike, Keyword::Trample],
                ..Default::default()
            },
        )
    }
}

/// Heartlash Cinder — {1}{R} 1/1. Haste Chroma — When it enters, it gets +X/+0 until end of turn, where X is the
/// number of red mana symbols in the mana costs of permanents you control.
pub fn heartlash_cinder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![etb(Effect::PumpPT {
            what: Selector::This,
            power: Value::DevotionTo(vec![Color::Red]),
            toughness: Value::ZERO,
            duration: Duration::EndOfTurn,
        })],
        ..creature(
            "Heartlash Cinder",
            cost(&[generic(1), r()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Geothermal Kami — {3}{G} 4/3. When it enters, you may return an enchantment you control to its owner's hand.
/// If you do, you gain 3 life.
pub fn geothermal_kami() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Return an enchantment you control to its owner's hand?",
            Effect::Seq(vec![
                Effect::ReturnOneYouControl {
                    filter: R::Enchantment,
                    keep_best: false,
                },
                when(Predicate::SelectorExists(Selector::LastMoved), gain(3)),
            ]),
        ))],
        ..creature(
            "Geothermal Kami",
            cost(&[generic(3), g()]),
            vec![CreatureType::Spirit],
            4,
            3,
        )
    }
}

/// Renewing Touch — {G} sorcery. Shuffle any number of target creature cards from your graveyard into your
/// library.
pub fn renewing_touch() -> CardDefinition {
    card(
        "Renewing Touch",
        cost(&[g()]),
        CardType::Sorcery,
        up_to(
            20,
            R::Creature.and(R::InYourGraveyard),
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Library {
                    who: PlayerRef::OwnerOfMoved,
                    pos: LibraryPosition::Shuffled,
                },
            },
        ),
    )
}

/// Borrowed Malevolence — {B} instant. Escalate {2} Choose one or both — • Target creature gets +1/+1 until end
/// of turn. • Target creature gets -1/-1 until end of turn.
pub fn borrowed_malevolence() -> CardDefinition {
    CardDefinition {
        escalate: Some(Escalate::Mana(cost(&[generic(2)]))),
        ..card(
            "Borrowed Malevolence",
            cost(&[b()]),
            CardType::Instant,
            one_or_both(vec![
                pump(target_filtered(R::Creature), 1, 1),
                pump(target_filtered(R::Creature), -1, -1),
            ]),
        )
    }
}

/// Borrowed Grace — {2}{W} instant. Escalate {1}{W} Choose one or both — • Creatures you control get +2/+0 until
/// end of turn. • Creatures you control get +0/+2 until end of turn.
pub fn borrowed_grace() -> CardDefinition {
    CardDefinition {
        escalate: Some(Escalate::Mana(cost(&[generic(1), w()]))),
        ..card(
            "Borrowed Grace",
            cost(&[generic(2), w()]),
            CardType::Instant,
            one_or_both(vec![
                pump(each(yours(R::Creature)), 2, 0),
                pump(each(yours(R::Creature)), 0, 2),
            ]),
        )
    }
}

/// Memoricide — {3}{B} sorcery. Choose a nonland card name. Search target player's graveyard, hand, and library
/// for any number of cards with that name and exile them. Then that player shuffles.
pub fn memoricide() -> CardDefinition {
    card(
        "Memoricide",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::NameCardExileMatchingAllZones,
    )
}

/// Rivals' Duel — {3}{R} sorcery. Choose two target creatures that share no creature types. Those creatures
/// fight each other.
pub fn rivals_duel() -> CardDefinition {
    card(
        "Rivals' Duel",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::Fight {
            attacker: Selector::TargetFiltered {
                slot: 0,
                filter: R::Creature,
            },
            defender: Selector::TargetFiltered {
                slot: 1,
                filter: R::Creature
                    .and(R::OtherThanTargetSlot(0))
                    .and(R::SharesNoCreatureTypeWithTargetSlot(0)),
            },
        },
    )
}

/// Endure — {3}{W}{W} instant. Prevent all damage that would be dealt to you and permanents you control this
/// turn.
pub fn endure() -> CardDefinition {
    card(
        "Endure",
        cost(&[generic(3), w(), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::PreventAllDamageThisTurn {
                target: Selector::Player(PlayerRef::You),
                redirect_to: None,
            },
            Effect::PreventAllDamageThisTurn {
                target: each(yours(R::Permanent)),
                redirect_to: None,
            },
        ]),
    )
}

/// Searing Barb — {2}{R} sorcery. Searing Barb deals 2 damage to any target. If it's a creature, it can't block
/// this turn. Incubate 1.
pub fn searing_barb() -> CardDefinition {
    card(
        "Searing Barb",
        cost(&[generic(2), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            deal(target_any(), Value::Const(2)),
            when(
                Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::Creature,
                },
                grant_eot(Selector::Target(0), Keyword::CantBlock),
            ),
            Effect::Incubate {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
        ]),
    )
}

/// Gorilla Pack — {2}{G} 3/3. It can't attack unless defending player controls a Forest. When you control no
/// Forests, sacrifice it.
pub fn gorilla_pack() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantAttackUnlessDefenderControlsLandType(LandType::Forest)],
        sacrifice_when_you_control_no_other: Some(R::HasLandType(LandType::Forest)),
        ..creature("Gorilla Pack", cost(&[generic(2), g()]), vec![CreatureType::Ape], 3, 3)
    }
}

/// Rally Maneuver — {2}{W} instant. Target creature gets +2/+0 and gains first strike until end of turn. Up to
/// one other target creature gets +0/+2 and gains lifelink until end of turn.
pub fn rally_maneuver() -> CardDefinition {
    card(
        "Rally Maneuver",
        cost(&[generic(2), w()]),
        CardType::Instant,
        Effect::OptionalTargets {
            min: 1,
            body: Box::new(Effect::Seq(vec![
                pump(target_filtered(R::Creature), 2, 0),
                grant_eot(Selector::Target(0), Keyword::FirstStrike),
                pump(
                    Selector::TargetFiltered {
                        slot: 1,
                        filter: R::Creature.and(R::OtherThanTargetSlot(0)),
                    },
                    0,
                    2,
                ),
                grant_eot(Selector::Target(1), Keyword::Lifelink),
            ])),
        },
    )
}

/// Nightsnare — {3}{B} sorcery. Target opponent reveals their hand. You may choose a nonland card from it. If
/// you do, that player discards that card. If you don't, that player discards two cards.
pub fn nightsnare() -> CardDefinition {
    card(
        "Nightsnare",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::MayPickFromHand {
                body: Box::new(Effect::DiscardChosen {
                    from: target_filtered(R::OpponentPlayer),
                    count: Value::ONE,
                    filter: R::Nonland,
                }),
            },
            Effect::If {
                cond: Predicate::ValueAtLeast(Value::CardsDiscardedThisEffect, Value::ONE),
                then: Box::new(Effect::Noop),
                else_: Box::new(discard(Selector::Target(0), 2, false)),
            },
        ]),
    )
}

/// Garenbrig Paladin — {4}{G} 4/4. Adamant — If at least three green mana was spent to cast this spell, it
/// enters with a +1/+1 counter on it. It can't be blocked by creatures with power 2 or less.
pub fn garenbrig_paladin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2)],
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::OneIf(Box::new(Predicate::SourceCastWithColorSpent {
                color: Color::Green,
                at_least: 3,
            })),
        )),
        ..creature(
            "Garenbrig Paladin",
            cost(&[generic(4), g()]),
            vec![CreatureType::Giant, CreatureType::Knight],
            4,
            4,
        )
    }
}

/// Steadfast Armasaur — {3}{W} 2/3. Vigilance {1}{W}, {T}: It deals damage equal to its toughness to target
/// creature blocking or blocked by it.
pub fn steadfast_armasaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(1), w()]),
                deal(
                    target_filtered(R::Creature.and(R::InCombatWithSource)),
                    Value::ToughnessOf(Arc::new(Selector::This)),
                ),
            )
        }],
        ..creature(
            "Steadfast Armasaur",
            cost(&[generic(3), w()]),
            vec![CreatureType::Dinosaur],
            2,
            3,
        )
    }
}

/// Throwing Knife — {2} artifact. Equipped creature gets +2/+0. Whenever equipped creature attacks, you may
/// sacrifice this Equipment. If you do, this Equipment deals 2 damage to any target. Equip {2}
pub fn throwing_knife() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus {
            power: 2,
            // The Equipment's own trigger (CR 603.3a).
            triggers_on_equipment: true,
            triggered_abilities: vec![on_attack(Effect::MaySacrificeSource {
                description: "Sacrifice Throwing Knife?".into(),
                then: Box::new(deal(target_any(), Value::Const(2))),
                else_: None,
            })],
            ..Default::default()
        }),
        ..card("Throwing Knife", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Furious Spinesplitter — {2}{R/G}{R/G} 3/3. Trample At the beginning of your end step, put a +1/+1 counter on
/// it for each opponent who was dealt damage this turn.
pub fn furious_spinesplitter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![step(
            TurnStep::End,
            EventScope::YourControl,
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::OpponentsDealtDamageThisTurn,
            },
        )],
        ..creature(
            "Furious Spinesplitter",
            cost(&[
                generic(2),
                hybrid(Color::Red, Color::Green),
                hybrid(Color::Red, Color::Green),
            ]),
            vec![CreatureType::Ogre, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Creature Bond — {1}{U} enchantment. Enchant creature When enchanted creature dies, this Aura deals damage
/// equal to that creature's toughness to the creature's controller.
pub fn creature_bond() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_event(
            EventKind::CreatureDied,
            deal(
                Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::TriggerSource))),
                Value::ToughnessOf(Arc::new(Selector::TriggerSource)),
            ),
        )],
        ..aura(
            "Creature Bond",
            cost(&[generic(1), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Sand Strangler — {3}{R} 3/3. When it enters, if you control a Desert or there is a Desert card in your
/// graveyard, you may have it deal 3 damage to target creature.
pub fn sand_strangler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![desert_etb(may(
            "Deal 3 damage to that creature?",
            deal(target_filtered(R::Creature), Value::Const(3)),
        ))],
        ..creature(
            "Sand Strangler",
            cost(&[generic(3), r()]),
            vec![CreatureType::Beast],
            3,
            3,
        )
    }
}

/// Night Terrors — {2}{B} sorcery. Target player reveals their hand. You choose a nonland card from it. Exile
/// that card.
pub fn night_terrors() -> CardDefinition {
    card(
        "Night Terrors",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::ExileChosenFromHand {
            from: target_filtered(R::Player),
            count: Value::ONE,
            filter: R::Nonland,
            link_to_source: false,
            face_down: false,
        },
    )
}

/// Sewer Crocodile — {5}{U} 4/6. {3}{U}: It can't be blocked this turn. This ability costs {3} less to activate
/// if there are five or more mana values among cards in your graveyard.
pub fn sewer_crocodile() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            cost_reduction_if: Some((five_mana_values(), 3)),
            ..act(
                cost(&[generic(3), u()]),
                grant_eot(Selector::This, Keyword::Unblockable),
            )
        }],
        ..creature(
            "Sewer Crocodile",
            cost(&[generic(5), u()]),
            vec![CreatureType::Crocodile],
            4,
            6,
        )
    }
}

/// Frost Walker — {1}{U} 4/1. When it becomes the target of a spell or ability, sacrifice it.
pub fn frost_walker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(EventKind::BecameTarget, Effect::SacrificeSource)],
        ..creature(
            "Frost Walker",
            cost(&[generic(1), u()]),
            vec![CreatureType::Elemental],
            4,
            1,
        )
    }
}

/// Eye Spy — {U} sorcery. Look at the top card of target player's library. You may put that card into their
/// graveyard.
pub fn eye_spy() -> CardDefinition {
    card(
        "Eye Spy",
        cost(&[u()]),
        CardType::Sorcery,
        Effect::LookTopMayPayLifeToBin {
            who: PlayerRef::ControllerOf(Arc::new(target_filtered(R::Player))),
            filter: R::Any,
            life: 0,
        },
    )
}

/// Shed Weakness — {G} instant. Target creature gets +2/+2 until end of turn. You may remove a -1/-1 counter
/// from it.
pub fn shed_weakness() -> CardDefinition {
    card(
        "Shed Weakness",
        cost(&[g()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), 2, 2),
            when(
                Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::WithCounter(CounterType::MinusOneMinusOne),
                },
                may(
                    "Remove a -1/-1 counter from it?",
                    Effect::RemoveCounter {
                        what: Selector::Target(0),
                        kind: CounterType::MinusOneMinusOne,
                        amount: Value::ONE,
                    },
                ),
            ),
        ]),
    )
}

/// Brainbite — {2}{U}{B} sorcery. Target opponent reveals their hand. You choose a card from it. That player
/// discards that card. Draw a card.
pub fn brainbite() -> CardDefinition {
    card(
        "Brainbite",
        cost(&[generic(2), u(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DiscardChosen {
                from: target_filtered(R::OpponentPlayer),
                count: Value::ONE,
                filter: R::Any,
            },
            draw(1),
        ]),
    )
}

/// Spreading Flames — {6}{R} instant. Spreading Flames deals 6 damage divided as you choose among any number of
/// target creatures.
pub fn spreading_flames() -> CardDefinition {
    card(
        "Spreading Flames",
        cost(&[generic(6), r()]),
        CardType::Instant,
        Effect::DealDamageDivided {
            total: Value::Const(6),
            filter: R::Creature,
            max_targets: 6,
            retaliate_to_source: false,
        },
    )
}

/// Release the Ants — {1}{R} instant. Release the Ants deals 1 damage to any target. Clash with an opponent. If
/// you win, return Release the Ants to its owner's hand.
pub fn release_the_ants() -> CardDefinition {
    card(
        "Release the Ants",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            deal(target_any(), Value::ONE),
            Effect::ClashWithOpponent {
                on_win: Box::new(Effect::ReturnResolvingSpellToHand),
                on_lose: None,
                with: None,
            },
        ]),
    )
}

/// Strip Bare — {W} instant. Destroy all Auras and Equipment attached to target creature.
pub fn strip_bare() -> CardDefinition {
    card(
        "Strip Bare",
        cost(&[w()]),
        CardType::Instant,
        Effect::Destroy {
            what: Selector::AttachedToMe(Arc::new(target_filtered(R::Creature))),
        },
    )
}

/// Force of Nature — {2}{G}{G}{G}{G} 8/8. Trample At the beginning of your upkeep, it deals 8 damage to you
/// unless you pay {G}{G}{G}{G}.
pub fn force_of_nature() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::UnlessPlayerPays {
                who: PlayerRef::You,
                cost: WardCost::Mana(cost(&[g(), g(), g(), g()])),
                then: Box::new(deal(Selector::You, Value::Const(8))),
                if_paid: None,
            },
        )],
        ..creature(
            "Force of Nature",
            cost(&[generic(2), g(), g(), g(), g()]),
            vec![CreatureType::Elemental],
            8,
            8,
        )
    }
}

/// Silkwrap — {1}{W} enchantment. When this enchantment enters, exile target creature with mana value 3 or less
/// an opponent controls until this enchantment leaves the battlefield.
pub fn silkwrap() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ExileUntilSourceLeaves {
            what: opposing(R::Creature.and(R::ManaValueAtMost(3))),
            return_to: ExileReturnZone::Battlefield,
        })],
        ..card(
            "Silkwrap",
            cost(&[generic(1), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Furious Reprisal — {3}{R} sorcery. Furious Reprisal deals 2 damage to each of two targets.
pub fn furious_reprisal() -> CardDefinition {
    card(
        "Furious Reprisal",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            deal(
                Selector::TargetFiltered {
                    slot: 0,
                    filter: R::any_target(),
                },
                Value::Const(2),
            ),
            deal(
                Selector::TargetFiltered {
                    slot: 1,
                    filter: R::any_target().and(R::OtherThanTargetSlot(0)),
                },
                Value::Const(2),
            ),
        ]),
    )
}

/// Hearthcage Giant — {6}{R}{R} 5/5. When it enters, create two 3/1 red Elemental Shaman creature tokens.
/// Sacrifice an Elemental: Target Giant creature gets +3/+1 until end of turn.
pub fn hearthcage_giant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(
            Value::Const(2),
            token(
                "Elemental Shaman",
                3,
                1,
                vec![Color::Red],
                vec![CreatureType::Elemental, CreatureType::Shaman],
            ),
        ))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_may_be_source: true,
            sac_other_filter: Some((kind(CreatureType::Elemental), 1)),
            ..act(
                cost(&[]),
                pump(target_filtered(R::Creature.and(kind(CreatureType::Giant))), 3, 1),
            )
        }],
        ..creature(
            "Hearthcage Giant",
            cost(&[generic(6), r(), r()]),
            vec![CreatureType::Giant, CreatureType::Warrior],
            5,
            5,
        )
    }
}

/// Repel Intruders — {3}{W/U} instant. Create two 1/1 white Kithkin Soldier creature tokens if {W} was spent to
/// cast this spell. Counter up to one target creature spell if {U} was spent to cast this spell.
pub fn repel_intruders() -> CardDefinition {
    card(
        "Repel Intruders",
        cost(&[generic(3), hybrid(Color::White, Color::Blue)]),
        CardType::Instant,
        Effect::OptionalTargets {
            min: 0,
            body: Box::new(Effect::Seq(vec![
                when(
                    Predicate::ManaSpentOfColorAtLeast {
                        color: Color::White,
                        at_least: 1,
                    },
                    mint(Value::Const(2), kithkin()),
                ),
                when(
                    Predicate::ManaSpentOfColorAtLeast {
                        color: Color::Blue,
                        at_least: 1,
                    },
                    Effect::CounterSpell {
                        what: target_filtered(R::IsSpellOnStack.and(R::Creature)),
                    },
                ),
            ])),
        },
    )
}

/// Lightning Blow — {1}{W} instant. Target creature gains first strike until end of turn. Draw a card at the
/// beginning of the next turn's upkeep.
pub fn lightning_blow() -> CardDefinition {
    card(
        "Lightning Blow",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            grant_eot(target_filtered(R::Creature), Keyword::FirstStrike),
            Effect::AtNextTurnsUpkeep {
                body: Box::new(draw(1)),
            },
        ]),
    )
}

/// Phalanx Vanguard — {1}{W} 2/2. Vigilance Whenever an artifact you control enters, it gets +1/+0 until end of
/// turn.
pub fn phalanx_vanguard() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![filtered(
            on_event(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                pump(Selector::This, 1, 0),
            ),
            subject(R::Artifact),
        )],
        ..creature(
            "Phalanx Vanguard",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Aven Augur — {3}{U} 2/2. Flying Sacrifice it: Return up to two target creatures to their owners' hands.
/// Activate only during your upkeep.
pub fn aven_augur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            condition: Some(Predicate::All(vec![
                Predicate::IsTurnOf(PlayerRef::You),
                Predicate::CurrentStepIs(TurnStep::Upkeep),
            ])),
            ..act(
                cost(&[]),
                up_to(
                    2,
                    R::Creature,
                    Effect::Move {
                        what: Selector::Target(0),
                        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                    },
                ),
            )
        }],
        ..creature(
            "Aven Augur",
            cost(&[generic(3), u()]),
            vec![CreatureType::Bird, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Soulquake — {3}{U}{U}{B}{B} sorcery. Return all creatures on the battlefield and all creature cards in
/// graveyards to their owners' hands.
pub fn soulquake() -> CardDefinition {
    card(
        "Soulquake",
        cost(&[generic(3), u(), u(), b(), b()]),
        CardType::Sorcery,
        Effect::Move {
            what: Selector::Both(
                Arc::new(each(R::Creature)),
                Arc::new(Selector::EachMatching {
                    zone: ZoneRef::Graveyard(PlayerRef::EachPlayer),
                    filter: R::Creature,
                }),
            ),
            to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
        },
    )
}

/// Timely Hordemate — {3}{W} 3/2. Raid — When it enters, if you attacked this turn, return target creature card
/// with mana value 2 or less from your graveyard to the battlefield.
pub fn timely_hordemate() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![raid_etb(Effect::Move {
            what: target_filtered(R::Creature.and(R::ManaValueAtMost(2)).and(R::InYourGraveyard)),
            to: ZoneDest::Battlefield {
                controller: PlayerRef::You,
                tapped: false,
            },
        })],
        ..creature(
            "Timely Hordemate",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Rhonas's Last Stand — {G}{G} sorcery. Create a 5/4 green Snake creature token. Lands you control don't untap
/// during your next untap step.
pub fn rhonass_last_stand() -> CardDefinition {
    card(
        "Rhonas's Last Stand",
        cost(&[g(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            mint(
                Value::ONE,
                token("Snake", 5, 4, vec![Color::Green], vec![CreatureType::Snake]),
            ),
            Effect::LandsDontUntapNextUntapStep { who: Selector::You },
        ]),
    )
}

/// Ugin's Construct — {4} 4/5. When it enters, sacrifice a permanent that's one or more colors.
pub fn ugins_construct() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![etb(Effect::Sacrifice {
            who: Selector::You,
            count: Value::ONE,
            filter: R::Permanent.and(R::Colorless.negate()),
        })],
        ..creature(
            "Ugin's Construct",
            cost(&[generic(4)]),
            vec![CreatureType::Construct],
            4,
            5,
        )
    }
}

/// Guardian of Cloverdell — {5}{G}{G} 4/5. When it enters, create three 1/1 white Kithkin Soldier creature
/// tokens. {G}, Sacrifice a Kithkin: You gain 1 life.
pub fn guardian_of_cloverdell() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(Value::Const(3), kithkin()))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_may_be_source: true,
            sac_other_filter: Some((kind(CreatureType::Kithkin), 1)),
            ..act(cost(&[g()]), gain(1))
        }],
        ..creature(
            "Guardian of Cloverdell",
            cost(&[generic(5), g(), g()]),
            vec![CreatureType::Treefolk, CreatureType::Shaman],
            4,
            5,
        )
    }
}

/// Voidstone Gargoyle — {3}{W}{W} 3/3. Flying As it enters, choose a nonland card name. Spells with the chosen
/// name can't be cast. Activated abilities of sources with the chosen name can't be activated.
pub fn voidstone_gargoyle() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        as_enters_effect: Some(Effect::NameCard {
            what: Selector::This,
            restrict_to: Some(R::Land.negate()),
        }),
        static_abilities: vec![
            static_ab(
                "Spells with the chosen name can't be cast.",
                StaticEffect::NamedSpellCantBeCast,
            ),
            static_ab(
                "Activated abilities of sources with the chosen name can't be activated.",
                StaticEffect::NamedSourcesAbilitiesCantBeActivatedInclMana,
            ),
        ],
        ..creature(
            "Voidstone Gargoyle",
            cost(&[generic(3), w(), w()]),
            vec![CreatureType::Gargoyle],
            3,
            3,
        )
    }
}

/// Roaming Ghostlight — {3}{U}{U} 3/2. Flying When it enters, return up to one target non-Spirit creature to its
/// owner's hand.
pub fn roaming_ghostlight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(up_to(
            1,
            R::Creature.and(kind(CreatureType::Spirit).negate()),
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
        ))],
        ..creature(
            "Roaming Ghostlight",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Spirit],
            3,
            2,
        )
    }
}

/// Syndicate Infiltrator — {2}{U}{B} 3/3. Flying As long as there are five or more mana values among cards in
/// your graveyard, it gets +2/+2.
pub fn syndicate_infiltrator() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: ab(
            "As long as there are five or more mana values among cards in your graveyard, this creature gets +2/+2.",
            pump_self_if(five_mana_values(), 2, 2, vec![]),
        ),
        ..creature(
            "Syndicate Infiltrator",
            cost(&[generic(2), u(), b()]),
            vec![CreatureType::Vampire, CreatureType::Wizard],
            3,
            3,
        )
    }
}

/// Valakut Fireboar — {4}{R} 1/7. Whenever it attacks, switch its power and toughness until end of turn.
pub fn valakut_fireboar() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(
            EventKind::Attacks,
            Effect::SwitchPT {
                what: Selector::This,
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature(
            "Valakut Fireboar",
            cost(&[generic(4), r()]),
            vec![CreatureType::Elemental, CreatureType::Boar],
            1,
            7,
        )
    }
}

/// Synchronized Strike — {2}{G} instant. Untap up to two target creatures. They each get +2/+2 until end of
/// turn.
pub fn synchronized_strike() -> CardDefinition {
    card(
        "Synchronized Strike",
        cost(&[generic(2), g()]),
        CardType::Instant,
        up_to(
            2,
            R::Creature,
            Effect::Seq(vec![
                Effect::Untap {
                    what: Selector::Target(0),
                    up_to: None,
                },
                pump(Selector::Target(0), 2, 2),
            ]),
        ),
    )
}

/// Dark Temper — {2}{R} instant. Dark Temper deals 2 damage to target creature. If you control a black
/// permanent, destroy the creature instead.
pub fn dark_temper() -> CardDefinition {
    card(
        "Dark Temper",
        cost(&[generic(2), r()]),
        CardType::Instant,
        Effect::If {
            cond: control(R::Permanent.and(R::HasColor(Color::Black))),
            then: Box::new(Effect::Destroy {
                what: target_filtered(R::Creature),
            }),
            else_: Box::new(deal(target_filtered(R::Creature), Value::Const(2))),
        },
    )
}

/// Combo Attack — {2}{G} sorcery. Two target creatures your team controls each deal damage equal to their power
/// to target creature.
pub fn combo_attack() -> CardDefinition {
    card(
        "Combo Attack",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DealDamageEqualToPower {
                source: Selector::TargetFiltered {
                    slot: 0,
                    filter: R::Creature.and(crate::sets::your_teams()),
                },
                target: Selector::TargetFiltered {
                    slot: 2,
                    filter: R::Creature,
                },
            },
            Effect::DealDamageEqualToPower {
                source: Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Creature.and(crate::sets::your_teams()).and(R::OtherThanTargetSlot(0)),
                },
                target: Selector::TargetFiltered {
                    slot: 2,
                    filter: R::Creature,
                },
            },
        ]),
    )
}

/// Whack — {3}{B} sorcery. This spell costs {3} less to cast if it targets a white creature. Target creature
/// gets -4/-4 until end of turn.
pub fn whack() -> CardDefinition {
    CardDefinition {
        self_cost_reduction_if_target: Some((R::Creature.and(R::HasColor(Color::White)), 3)),
        ..card(
            "Whack",
            cost(&[generic(3), b()]),
            CardType::Sorcery,
            pump(target_filtered(R::Creature), -4, -4),
        )
    }
}

/// Illusionary Armor — {4}{U} enchantment. Enchant creature Enchanted creature gets +4/+4. When enchanted
/// creature becomes the target of a spell or ability, sacrifice this Aura.
pub fn illusionary_armor() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_event(EventKind::BecameTarget, Effect::SacrificeSource)],
        ..aura(
            "Illusionary Armor",
            cost(&[generic(4), u()]),
            R::Creature,
            EquipBonus {
                power: 4,
                toughness: 4,
                ..Default::default()
            },
        )
    }
}

/// Benthicore — {6}{U} 5/5. When it enters, create two 1/1 blue Merfolk Wizard creature tokens. Tap two untapped
/// Merfolk you control: Untap it. It gains shroud until end of turn.
pub fn benthicore() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(
            Value::Const(2),
            token(
                "Merfolk Wizard",
                1,
                1,
                vec![Color::Blue],
                vec![CreatureType::Merfolk, CreatureType::Wizard],
            ),
        ))],
        activated_abilities: vec![ActivatedAbility {
            tap_n_filter: Some((R::Creature.and(kind(CreatureType::Merfolk)), 2)),
            ..act(
                cost(&[]),
                Effect::Seq(vec![
                    Effect::Untap {
                        what: Selector::This,
                        up_to: None,
                    },
                    grant_eot(Selector::This, Keyword::Shroud),
                ]),
            )
        }],
        ..creature(
            "Benthicore",
            cost(&[generic(6), u()]),
            vec![CreatureType::Elemental],
            5,
            5,
        )
    }
}

/// Abyssal Nightstalker — {3}{B} 2/2. Whenever it attacks and isn't blocked, defending player discards a card.
pub fn abyssal_nightstalker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(
            EventKind::AttacksAndIsntBlocked,
            discard(Selector::Player(PlayerRef::DefendingPlayer), 1, false),
        )],
        ..creature(
            "Abyssal Nightstalker",
            cost(&[generic(3), b()]),
            vec![CreatureType::Nightstalker],
            2,
            2,
        )
    }
}

/// Binding Grasp — {3}{U} enchantment. Enchant creature At the beginning of your upkeep, sacrifice this Aura
/// unless you pay {1}{U}. You control enchanted creature. Enchanted creature gets +0/+1.
pub fn binding_grasp() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![control_enchanted()],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::SacrificeSourceUnlessPay {
                cost: cost(&[generic(1), u()]),
            },
        )],
        ..aura(
            "Binding Grasp",
            cost(&[generic(3), u()]),
            R::Creature,
            EquipBonus {
                toughness: 1,
                ..Default::default()
            },
        )
    }
}

/// Dread Warlock — {1}{B}{B} 2/2. It can't be blocked except by black creatures.
pub fn dread_warlock() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedExceptBy(Arc::new(R::HasColor(Color::Black)))],
        ..creature(
            "Dread Warlock",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Human, CreatureType::Wizard, CreatureType::Warlock],
            2,
            2,
        )
    }
}

/// Soul Kiss — {2}{B} enchantment. Enchant creature {B}, Pay 1 life: Enchanted creature gets +2/+2 until end of
/// turn. Activate no more than three times each turn.
pub fn soul_kiss() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            life_cost: 1,
            max_activations_per_turn: Some(3),
            ..act(cost(&[b()]), pump(enchanted(), 2, 2))
        }],
        ..aura(
            "Soul Kiss",
            cost(&[generic(2), b()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Implements of Sacrifice — {2} artifact. {1}, {T}, Sacrifice this artifact: Add two mana of any one color.
pub fn implements_of_sacrifice() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_cost: true,
            ..act(cost(&[generic(1)]), add_any_one_color(2))
        }],
        ..card(
            "Implements of Sacrifice",
            cost(&[generic(2)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Scholar of Stars — {3}{U} 3/2. When it enters, if you control an artifact, draw a card.
pub fn scholar_of_stars() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(etb(when(control(R::Artifact), draw(1))))],
        ..creature(
            "Scholar of Stars",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            3,
            2,
        )
    }
}

/// Gnarled Sage — {3}{G}{G} 4/4. Reach As long as you've drawn two or more cards this turn, it gets +0/+2 and
/// has vigilance.
pub fn gnarled_sage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        static_abilities: ab(
            "As long as you've drawn two or more cards this turn, this creature gets +0/+2 and has vigilance.",
            pump_self_if(
                Predicate::ValueAtLeast(Value::CardsDrawnThisTurn(PlayerRef::You), Value::Const(2)),
                0,
                2,
                vec![Keyword::Vigilance],
            ),
        ),
        ..creature(
            "Gnarled Sage",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Treefolk, CreatureType::Druid],
            4,
            4,
        )
    }
}

/// Rakshasa Vizier — {2}{B}{G}{U} 4/4. Whenever one or more cards are put into exile from your graveyard, put
/// that many +1/+1 counters on it.
pub fn rakshasa_vizier() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::CardExiledFrom(exile_from::GRAVEYARD),
                EventScope::YourControl,
            )
            .once_per_batch(),
            effect: Effect::WithTriggerBatch {
                ids: vec![],
                body: Box::new(Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::CountOf(Arc::new(Selector::BoundTriggerBatch)),
                }),
            },
        }],
        ..creature(
            "Rakshasa Vizier",
            cost(&[generic(2), b(), g(), u()]),
            vec![CreatureType::Demon],
            4,
            4,
        )
    }
}

/// Mardu Skullhunter — {1}{B} 2/1. It enters tapped. Raid — When it enters, if you attacked this turn, target
/// opponent discards a card.
pub fn mardu_skullhunter() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![raid_etb(Effect::Discard {
            who: target_filtered(R::OpponentPlayer),
            amount: Value::ONE,
            random: false,
        })],
        ..creature(
            "Mardu Skullhunter",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Alesha's Vanguard — {3}{B} 3/3. Dash {2}{B}
pub fn aleshas_vanguard() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(dash(cost(&[generic(2), b()]))),
        ..creature(
            "Alesha's Vanguard",
            cost(&[generic(3), b()]),
            vec![CreatureType::Orc, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Arashin War Beast — {5}{G}{G} 6/6. Whenever it deals combat damage to one or more blocking creatures,
/// manifest the top card of your library.
pub fn arashin_war_beast() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToCreature, EventScope::SelfSource).once_per_batch().with_filter(
                // "Blocking creatures": only while it is the attacker.
                Predicate::EntityMatches { what: Selector::This, filter: R::IsAttacking },
            ),
            effect: Effect::Manifest {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
        }],
        ..creature(
            "Arashin War Beast",
            cost(&[generic(5), g(), g()]),
            vec![CreatureType::Beast],
            6,
            6,
        )
    }
}

/// Monsoon — {2}{R}{G} enchantment. At the beginning of each player's end step, tap all untapped Islands that
/// player controls and this enchantment deals X damage to the player, where X is the number of Islands tapped
/// this way.
pub fn monsoon() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::End,
            EventScope::AnyPlayer,
            Effect::Seq(vec![
                Effect::Tap {
                    what: Selector::ControlledBy {
                        who: PlayerRef::ActivePlayer,
                        filter: R::HasLandType(LandType::Island).and(R::Untapped),
                    },
                },
                deal(
                    Selector::Player(PlayerRef::ActivePlayer),
                    Value::PermanentsTappedThisEffect,
                ),
            ]),
        )],
        ..card(
            "Monsoon",
            cost(&[generic(2), r(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Pyroclastic Hellion — {4}{R} 4/5. When it enters, you may return a land you control to its owner's hand. When
/// you do, it deals 2 damage to each opponent.
pub fn pyroclastic_hellion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Return a land you control to its owner's hand?",
            Effect::Seq(vec![
                Effect::ReturnOneYouControl {
                    filter: R::Land,
                    keep_best: false,
                },
                when(
                    Predicate::SelectorExists(Selector::LastMoved),
                    Effect::ReflexiveTrigger {
                        body: Box::new(deal(Selector::Player(PlayerRef::EachOpponent), Value::Const(2))),
                    },
                ),
            ]),
        ))],
        ..creature(
            "Pyroclastic Hellion",
            cost(&[generic(4), r()]),
            vec![CreatureType::Hellion],
            4,
            5,
        )
    }
}

/// Goblin War Cry — {2}{R} sorcery. Target opponent chooses a creature they control. Other creatures they
/// control can't block this turn.
pub fn goblin_war_cry() -> CardDefinition {
    card(
        "Goblin War Cry",
        cost(&[generic(2), r()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::OpponentPlayer,
            then: Box::new(choose_one_then(
                Selector::ControlledBy {
                    who: PlayerRef::Target(0),
                    filter: R::Creature,
                },
                PlayerRef::Target(0),
                grant_eot(Selector::SeparatedPile { chosen: false }, Keyword::CantBlock),
            )),
        },
    )
}
