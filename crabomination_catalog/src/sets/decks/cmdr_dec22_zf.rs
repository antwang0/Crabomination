//! EDHREC-ranked Commander cards no list had yet (ranks 29,300-30,700).
//! Tests in `tests/recent_b/cmdr_dec22_zf.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    CumulativeUpkeepCost, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType,
    PlaneswalkerSubtype, SelectionRequirement as R, Selector, SoulbondBonus, StaticAbility, Subtypes, TokenDefinition,
    TriggeredAbility,
};
use crate::effect::shortcut::{
    blocked_by_each, boast, bolster, choose_one_then, chosen_one, etb, exploit, intervening_if, on_attack, on_dies,
    on_exert, on_other_dies, target_any, target_filtered,
};
use crate::effect::{Duration, Effect, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};
use crate::sets::{ascend, enters_tapped};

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

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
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

fn flier() -> R {
    R::Creature.and(R::HasKeyword(Keyword::Flying))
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

fn zombie() -> TokenDefinition {
    token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])
}

/// "The number of cards named [name] in your graveyard."
fn buried_copies(name: &str) -> Value {
    Value::CardsInGraveyardMatching {
        who: PlayerRef::You,
        filter: R::HasName(name.into()),
    }
}

/// "Whenever a player casts a [color] spell, you may pay {1}. If you do, …"
fn initiate(color: Color, body: Effect) -> TriggeredAbility {
    let paid = Effect::MayPay {
        description: "Pay {1}?".into(),
        mana_cost: cost(&[generic(1)]),
        body: Box::new(body),
        else_: None,
    };
    filtered(
        on_event(EventKind::SpellCast, EventScope::AnyPlayer, paid),
        subject(R::HasColor(color)),
    )
}

fn stays_tapped() -> Vec<StaticAbility> {
    ab(
        "Enchanted creature doesn't untap during its controller's untap step.",
        StaticEffect::PreventUntap {
            applies_to: enchanted(),
        },
    )
}

/// "Each other creature you control named Timberpack Wolf."
fn packmates() -> Value {
    let wolves = yours(R::Creature.and(R::HasName("Timberpack Wolf".into())));
    Value::CountOf(Arc::new(each(wolves.and(R::OtherThanSource))))
}

fn minus_hand() -> Value {
    Value::Times(Arc::new(Value::HandSizeOf(PlayerRef::You)), Arc::new(Value::Const(-1)))
}

/// Hazardous Conditions — {2}{B}{G} sorcery. Creatures with no counters on them get -2/-2 until end of turn.
pub fn hazardous_conditions() -> CardDefinition {
    card(
        "Hazardous Conditions",
        cost(&[generic(2), b(), g()]),
        CardType::Sorcery,
        pump(each(R::Creature.and(R::WithAnyCounter.negate())), -2, -2),
    )
}

/// Springjack Knight — {2}{W} 2/1. Whenever it attacks, clash with an opponent. If you win, target creature
/// gains double strike until end of turn.
pub fn springjack_knight() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::Seq(vec![Effect::ClashWithOpponent {
            on_win: Box::new(grant_eot(target_filtered(R::Creature), Keyword::DoubleStrike)),
            on_lose: None,
            with: None,
        }]))],
        ..creature(
            "Springjack Knight",
            cost(&[generic(2), w()]),
            vec![CreatureType::Kithkin, CreatureType::Knight],
            2,
            1,
        )
    }
}

/// Nurturer Initiate — {G} 1/1. Whenever a player casts a green spell, you may pay {1}. If you do, target
/// creature gets +1/+1 until end of turn.
pub fn nurturer_initiate() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![initiate(Color::Green, pump(target_filtered(R::Creature), 1, 1))],
        ..creature(
            "Nurturer Initiate",
            cost(&[g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Smolder Initiate — {B} 1/1. Whenever a player casts a black spell, you may pay {1}. If you do, target player
/// loses 1 life.
pub fn smolder_initiate() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![initiate(
            Color::Black,
            Effect::LoseLife {
                who: target_filtered(R::Player),
                amount: Value::ONE,
            },
        )],
        ..creature(
            "Smolder Initiate",
            cost(&[b()]),
            vec![CreatureType::Elemental, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Saltblast — {3}{W}{W} sorcery. Destroy target nonwhite permanent.
pub fn saltblast() -> CardDefinition {
    card(
        "Saltblast",
        cost(&[generic(3), w(), w()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: target_filtered(R::Permanent.and(R::HasColor(Color::White).negate())),
        },
    )
}

/// Kithkin Daggerdare — {1}{G} 1/1. {G}, {T}: Target attacking creature gets +2/+2 until end of turn.
pub fn kithkin_daggerdare() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[g()]),
                pump(target_filtered(R::Creature.and(R::IsAttacking)), 2, 2),
            )
        }],
        ..creature(
            "Kithkin Daggerdare",
            cost(&[generic(1), g()]),
            vec![CreatureType::Kithkin, CreatureType::Soldier],
            1,
            1,
        )
    }
}

/// Kithkin Shielddare — {1}{W} 1/1. {W}, {T}: Target blocking creature gets +2/+2 until end of turn.
pub fn kithkin_shielddare() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[w()]),
                pump(target_filtered(R::Creature.and(R::IsBlocking)), 2, 2),
            )
        }],
        ..creature(
            "Kithkin Shielddare",
            cost(&[generic(1), w()]),
            vec![CreatureType::Kithkin, CreatureType::Soldier],
            1,
            1,
        )
    }
}

/// Hollowhenge Scavenger — {3}{G}{G} 4/5. Morbid — When it enters, if a creature died this turn, you gain 5
/// life.
pub fn hollowhenge_scavenger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(etb(when(
            Predicate::ValueAtLeast(Value::CreaturesDiedThisTurnTotal, Value::ONE),
            gain(5),
        )))],
        ..creature(
            "Hollowhenge Scavenger",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Elemental],
            4,
            5,
        )
    }
}

/// Reach of Shadows — {4}{B} instant. Destroy target creature that's one or more colors.
pub fn reach_of_shadows() -> CardDefinition {
    card(
        "Reach of Shadows",
        cost(&[generic(4), b()]),
        CardType::Instant,
        Effect::Destroy {
            what: target_filtered(R::Creature.and(R::Colorless.negate())),
        },
    )
}

/// Gristle Grinner — {4}{B} 3/3. Whenever a creature dies, it gets +2/+2 until end of turn.
pub fn gristle_grinner() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_event(
            EventKind::CreatureDied,
            EventScope::AnyPlayer,
            pump(Selector::This, 2, 2),
        )],
        ..creature(
            "Gristle Grinner",
            cost(&[generic(4), b()]),
            vec![CreatureType::Zombie],
            3,
            3,
        )
    }
}

/// Bloodcurdling Scream — {X}{B} sorcery. Target creature gets +X/+0 until end of turn.
pub fn bloodcurdling_scream() -> CardDefinition {
    card(
        "Bloodcurdling Scream",
        cost(&[x(), b()]),
        CardType::Sorcery,
        Effect::PumpPT {
            what: target_filtered(R::Creature),
            power: Value::XFromCost,
            toughness: Value::ZERO,
            duration: Duration::EndOfTurn,
        },
    )
}

/// Boggart Arsonists — {2}{R} 2/1. Plainswalk {2}{R}, Sacrifice it: Destroy target Scarecrow or Plains.
pub fn boggart_arsonists() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Plains)],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(
                cost(&[generic(2), r()]),
                Effect::Destroy {
                    what: target_filtered(kind(CreatureType::Scarecrow).or(R::HasLandType(LandType::Plains))),
                },
            )
        }],
        ..creature(
            "Boggart Arsonists",
            cost(&[generic(2), r()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            2,
            1,
        )
    }
}

/// Goblin Skycutter — {1}{R} 2/1. Sacrifice it: It deals 2 damage to target creature with flying. That creature
/// loses flying until end of turn.
pub fn goblin_skycutter() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(
                cost(&[]),
                Effect::Seq(vec![
                    deal(target_filtered(flier()), Value::Const(2)),
                    Effect::LoseKeyword {
                        what: Selector::Target(0),
                        keyword: Keyword::Flying,
                        duration: Duration::EndOfTurn,
                    },
                ]),
            )
        }],
        ..creature(
            "Goblin Skycutter",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Bane's Invoker — {1}{W} 2/2. Wind Walk — {8}: Up to two target creatures each get +2/+2 and gain flying until
/// end of turn.
pub fn banes_invoker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(8)]),
            up_to(
                2,
                R::Creature,
                Effect::Seq(vec![
                    pump(Selector::Target(0), 2, 2),
                    grant_eot(Selector::Target(0), Keyword::Flying),
                ]),
            ),
        )],
        ..creature(
            "Bane's Invoker",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Sandsteppe Scavenger — {4}{G} 2/2. When it enters, bolster 2.
pub fn sandsteppe_scavenger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(bolster(2))],
        ..creature(
            "Sandsteppe Scavenger",
            cost(&[generic(4), g()]),
            vec![CreatureType::Dog, CreatureType::Scout],
            2,
            2,
        )
    }
}

/// Sandcrafter Mage — {2}{W} 2/2. When it enters, bolster 1.
pub fn sandcrafter_mage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(bolster(1))],
        ..creature(
            "Sandcrafter Mage",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Pinion Feast — {4}{G} instant. Destroy target creature with flying. Bolster 2.
pub fn pinion_feast() -> CardDefinition {
    card(
        "Pinion Feast",
        cost(&[generic(4), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(flier()),
            },
            bolster(2),
        ]),
    )
}

/// Nacatl Hunt-Pride — {5}{W} 5/4. Vigilance {R}, {T}: Target creature can't block this turn. {G}, {T}: Target
/// creature blocks this turn if able.
pub fn nacatl_hunt_pride() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[r()]),
                    grant_eot(target_filtered(R::Creature), Keyword::CantBlock),
                )
            },
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[g()]),
                    grant_eot(target_filtered(R::Creature), Keyword::MustBlock),
                )
            },
        ],
        ..creature(
            "Nacatl Hunt-Pride",
            cost(&[generic(5), w()]),
            vec![CreatureType::Cat, CreatureType::Warrior],
            5,
            4,
        )
    }
}

/// Piston-Fist Cyclops — {1}{U/R}{U/R} 4/3. Defender As long as you've cast an instant or sorcery spell this
/// turn, it can attack as though it didn't have defender.
pub fn piston_fist_cyclops() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        static_abilities: ab(
            "As long as you've cast an instant or sorcery spell this turn, this creature can attack as though it didn't have defender.",
            StaticEffect::CanAttackIgnoringDefenderWhile {
                condition: Predicate::ValueAtLeast(Value::InstantsOrSorceriesCastThisTurn(PlayerRef::You), Value::ONE),
            },
        ),
        ..creature(
            "Piston-Fist Cyclops",
            cost(&[
                generic(1),
                hybrid(Color::Blue, Color::Red),
                hybrid(Color::Blue, Color::Red),
            ]),
            vec![CreatureType::Cyclops],
            4,
            3,
        )
    }
}

/// Warning — {W} instant. Prevent all combat damage that would be dealt by target attacking creature this turn.
pub fn warning() -> CardDefinition {
    card(
        "Warning",
        cost(&[w()]),
        CardType::Instant,
        Effect::PreventCombatDamageByTargetThisTurn {
            target: target_filtered(R::Creature.and(R::IsAttacking)),
        },
    )
}

/// Hunted Ghoul — {B} 1/2. It can't block Humans.
pub fn hunted_ghoul() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlockCreatureType(CreatureType::Human)],
        ..creature("Hunted Ghoul", cost(&[b()]), vec![CreatureType::Zombie], 1, 2)
    }
}

/// Urgent Exorcism — {1}{W} instant. Destroy target Spirit or enchantment.
pub fn urgent_exorcism() -> CardDefinition {
    card(
        "Urgent Exorcism",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Destroy {
            what: target_filtered(kind(CreatureType::Spirit).or(R::Enchantment)),
        },
    )
}

/// Silumgar Butcher — {4}{B} 3/3. Exploit When it exploits a creature, target creature gets -3/-3 until end of
/// turn.
pub fn silumgar_butcher() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![exploit(pump(target_filtered(R::Creature), -3, -3))],
        ..creature(
            "Silumgar Butcher",
            cost(&[generic(4), b()]),
            vec![CreatureType::Zombie, CreatureType::Djinn],
            3,
            3,
        )
    }
}

/// Trial of Zeal — {2}{R} enchantment. When this enchantment enters, it deals 3 damage to any target. When a
/// Cartouche you control enters, return this enchantment to its owner's hand.
pub fn trial_of_zeal() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(deal(target_any(), Value::Const(3))),
            filtered(
                on_event(
                    EventKind::EntersBattlefield,
                    EventScope::YourControl,
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                    },
                ),
                subject(R::HasEnchantmentSubtype(EnchantmentSubtype::Cartouche)),
            ),
        ],
        ..card(
            "Trial of Zeal",
            cost(&[generic(2), r()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Trained Condor — {2}{U} 2/1. Flying Whenever it attacks, another target creature you control gains flying
/// until end of turn.
pub fn trained_condor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(grant_eot(
            target_filtered(yours(R::Creature).and(R::OtherThanSource)),
            Keyword::Flying,
        ))],
        ..creature(
            "Trained Condor",
            cost(&[generic(2), u()]),
            vec![CreatureType::Bird],
            2,
            1,
        )
    }
}

/// Heavenly Qilin — {2}{W} 2/2. Flying Whenever it attacks, another target creature you control gains flying
/// until end of turn.
pub fn heavenly_qilin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(grant_eot(
            target_filtered(yours(R::Creature).and(R::OtherThanSource)),
            Keyword::Flying,
        ))],
        ..creature(
            "Heavenly Qilin",
            cost(&[generic(2), w()]),
            vec![CreatureType::Kirin],
            2,
            2,
        )
    }
}

/// Leaden Fists — {2}{U} enchantment. Flash Enchant creature Enchanted creature gets +3/+3 and doesn't untap
/// during its controller's untap step.
pub fn leaden_fists() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        static_abilities: stays_tapped(),
        ..aura(
            "Leaden Fists",
            cost(&[generic(2), u()]),
            R::Creature,
            EquipBonus {
                power: 3,
                toughness: 3,
                ..Default::default()
            },
        )
    }
}

/// Entangling Vines — {3}{G} enchantment. Enchant tapped creature Enchanted creature doesn't untap during its
/// controller's untap step.
pub fn entangling_vines() -> CardDefinition {
    CardDefinition {
        static_abilities: stays_tapped(),
        ..aura(
            "Entangling Vines",
            cost(&[generic(3), g()]),
            R::Creature.and(R::Tapped),
            EquipBonus::default(),
        )
    }
}

/// Glimmerdust Nap — {2}{U} enchantment. Enchant tapped creature Enchanted creature doesn't untap during its
/// controller's untap step.
pub fn glimmerdust_nap() -> CardDefinition {
    CardDefinition {
        static_abilities: stays_tapped(),
        ..aura(
            "Glimmerdust Nap",
            cost(&[generic(2), u()]),
            R::Creature.and(R::Tapped),
            EquipBonus::default(),
        )
    }
}

/// Eternity Snare — {5}{U} enchantment. Enchant creature When this Aura enters, draw a card. Enchanted creature
/// doesn't untap during its controller's untap step.
pub fn eternity_snare() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draw(1))],
        static_abilities: stays_tapped(),
        ..aura(
            "Eternity Snare",
            cost(&[generic(5), u()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Hekma Sentinels — {2}{U} 2/3. Whenever you cycle or discard a card, it gets +1/+1 until end of turn.
pub fn hekma_sentinels() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_event(
            EventKind::CardDiscarded,
            EventScope::YourControl,
            pump(Selector::This, 1, 1),
        )],
        ..creature(
            "Hekma Sentinels",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Hound of the Farbogs — {4}{B} 5/3. Delirium — It has menace as long as there are four or more card types
/// among cards in your graveyard.
pub fn hound_of_the_farbogs() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Delirium — This creature has menace as long as there are four or more card types among cards in your graveyard.",
            pump_self_if(
                Predicate::DeliriumActive { who: PlayerRef::You },
                0,
                0,
                vec![Keyword::Menace],
            ),
        ),
        ..creature(
            "Hound of the Farbogs",
            cost(&[generic(4), b()]),
            vec![CreatureType::Zombie, CreatureType::Dog],
            5,
            3,
        )
    }
}

/// Dread Charge — {3}{B} sorcery. Black creatures you control can't be blocked this turn except by black
/// creatures.
pub fn dread_charge() -> CardDefinition {
    card(
        "Dread Charge",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        // CR 611.2c — a rule for the turn: later arrivals are covered too.
        Effect::GrantKeywordToMatchingThisTurn {
            filter: R::Creature.and(R::ControlledByYou).and(R::HasColor(Color::Black)),
            keyword: Keyword::CantBeBlockedExceptBy(Arc::new(R::HasColor(Color::Black))),
        },
    )
}

/// Headless Skaab — {2}{U} 3/6. As an additional cost to cast this spell, exile a creature card from your
/// graveyard. It enters tapped.
pub fn headless_skaab() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::ExileFromGraveyard {
            filter: R::Creature,
            count: 1,
        }],
        static_abilities: vec![enters_tapped()],
        ..creature(
            "Headless Skaab",
            cost(&[generic(2), u()]),
            vec![CreatureType::Zombie, CreatureType::Warrior],
            3,
            6,
        )
    }
}

/// Atarka Efreet — {3}{R} 5/1. Megamorph {2}{R} When it is turned face up, it deals 1 damage to any target.
pub fn atarka_efreet() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Megamorph(cost(&[generic(2), r()]))],
        triggered_abilities: vec![this_event(EventKind::TurnedFaceUp, deal(target_any(), Value::ONE))],
        ..creature(
            "Atarka Efreet",
            cost(&[generic(3), r()]),
            vec![CreatureType::Efreet, CreatureType::Shaman],
            5,
            1,
        )
    }
}

/// Carrion Thrash — {2}{B}{R}{G} 4/4. When it dies, you may pay {2}. If you do, return another target creature
/// card from your graveyard to your hand.
pub fn carrion_thrash() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::MayPay {
            description: "Pay {2} to return that creature card?".into(),
            mana_cost: cost(&[generic(2)]),
            body: Box::new(Effect::Move {
                what: target_filtered(R::Creature.and(R::InYourGraveyard).and(R::OtherThanSource)),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            }),
            else_: None,
        })],
        ..creature(
            "Carrion Thrash",
            cost(&[generic(2), b(), r(), g()]),
            vec![CreatureType::Lizard, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Tolarian Sentinel — {3}{U} 1/3. Flying {U}, {T}, Discard a card: Return target permanent you control to its
/// owner's hand.
pub fn tolarian_sentinel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            ..act(
                cost(&[u()]),
                Effect::Move {
                    what: target_filtered(yours(R::Permanent)),
                    to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                },
            )
        }],
        ..creature(
            "Tolarian Sentinel",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Spellshaper],
            1,
            3,
        )
    }
}

/// Drudge Sentinel — {2}{B} 2/1. {3}: Tap it. It gains indestructible until end of turn.
pub fn drudge_sentinel() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(3)]),
            Effect::Seq(vec![
                Effect::Tap { what: Selector::This },
                grant_eot(Selector::This, Keyword::Indestructible),
            ]),
        )],
        ..creature(
            "Drudge Sentinel",
            cost(&[generic(2), b()]),
            vec![CreatureType::Skeleton, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Stone Haven Pilgrim — {1}{W} 2/2. Whenever it attacks, if you control an artifact or enchantment, it gets
/// +1/+1 and gains lifelink until end of turn.
pub fn stone_haven_pilgrim() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(on_attack(when(
            control(R::Artifact.or(R::Enchantment)),
            Effect::Seq(vec![
                pump(Selector::This, 1, 1),
                grant_eot(Selector::This, Keyword::Lifelink),
            ]),
        )))],
        ..creature(
            "Stone Haven Pilgrim",
            cost(&[generic(1), w()]),
            vec![CreatureType::Kor, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Ring of Renewal — {5} artifact. {5}, {T}: Discard a card at random, then draw two cards.
pub fn ring_of_renewal() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(5)]),
                Effect::Seq(vec![discard(Selector::You, 1, true), draw(2)]),
            )
        }],
        ..card("Ring of Renewal", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}

/// Hagi Mob — {4}{R} 5/4. Boast — {1}{R}: It deals 1 damage to any target.
pub fn hagi_mob() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![boast(cost(&[generic(1), r()]), deal(target_any(), Value::ONE))],
        ..creature(
            "Hagi Mob",
            cost(&[generic(4), r()]),
            vec![CreatureType::Troll, CreatureType::Berserker],
            5,
            4,
        )
    }
}

/// Salt Road Quartermasters — {2}{G} 1/1. It enters with two +1/+1 counters on it. {2}{G}, Remove a +1/+1
/// counter from it: Put a +1/+1 counter on target creature.
pub fn salt_road_quartermasters() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::Const(2))),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::PlusOnePlusOne, 1)),
            ..act(cost(&[generic(2), g()]), counters(target_filtered(R::Creature), 1))
        }],
        ..creature(
            "Salt Road Quartermasters",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            1,
            1,
        )
    }
}

/// Krovikan Fetish — {2}{B} enchantment. Enchant creature When this Aura enters, draw a card at the beginning of
/// the next turn's upkeep. Enchanted creature gets +1/+1.
pub fn krovikan_fetish() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AtNextTurnsUpkeep {
            body: Box::new(draw(1)),
        })],
        ..aura(
            "Krovikan Fetish",
            cost(&[generic(2), b()]),
            R::Creature,
            EquipBonus {
                power: 1,
                toughness: 1,
                ..Default::default()
            },
        )
    }
}

/// Erstwhile Trooper — {1}{B}{G} 2/2. Discard a creature card: It gets +2/+2 and gains trample until end of
/// turn. Activate only once each turn.
pub fn erstwhile_trooper() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Creature, 1)),
            once_per_turn: true,
            ..act(
                cost(&[]),
                Effect::Seq(vec![
                    pump(Selector::This, 2, 2),
                    grant_eot(Selector::This, Keyword::Trample),
                ]),
            )
        }],
        ..creature(
            "Erstwhile Trooper",
            cost(&[generic(1), b(), g()]),
            vec![CreatureType::Zombie, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Reap the Seagraf — {2}{B} sorcery. Create a 2/2 black Zombie creature token. Flashback {4}{U}
pub fn reap_the_seagraf() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(4), u()]))],
        ..card(
            "Reap the Seagraf",
            cost(&[generic(2), b()]),
            CardType::Sorcery,
            mint(Value::ONE, zombie()),
        )
    }
}

/// Undead Servant — {3}{B} 3/2. When it enters, create a 2/2 black Zombie creature token for each card named
/// Undead Servant in your graveyard.
pub fn undead_servant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(buried_copies("Undead Servant"), zombie()))],
        ..creature(
            "Undead Servant",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie],
            3,
            2,
        )
    }
}

/// Tilonalli's Knight — {1}{R} 2/2. Whenever it attacks, if you control a Dinosaur, it gets +1/+1 until end of
/// turn.
pub fn tilonallis_knight() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(on_attack(when(
            control(kind(CreatureType::Dinosaur)),
            pump(Selector::This, 1, 1),
        )))],
        ..creature(
            "Tilonalli's Knight",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Mesmeric Trance — {1}{U}{U} enchantment. Cumulative upkeep {1} {U}, Discard a card: Draw a card.
pub fn mesmeric_trance() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(
            1,
        )])))],
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            ..act(cost(&[u()]), draw(1))
        }],
        ..card(
            "Mesmeric Trance",
            cost(&[generic(1), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Shalai's Acolyte — {4}{W} 3/4. Kicker {1}{G} Flying If it was kicked, it enters with two +1/+1 counters on
/// it.
pub fn shalais_acolyte() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Kicker(cost(&[generic(1), g()]))],
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::IfPred {
                pred: Box::new(Predicate::SpellWasKicked),
                then: Arc::new(Value::Const(2)),
                else_: Arc::new(Value::ZERO),
            },
        )),
        ..creature(
            "Shalai's Acolyte",
            cost(&[generic(4), w()]),
            vec![CreatureType::Angel],
            3,
            4,
        )
    }
}

/// Imperial Edict — {1}{B} sorcery. Target opponent chooses a creature they control. Destroy that creature.
pub fn imperial_edict() -> CardDefinition {
    card(
        "Imperial Edict",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::OpponentPlayer,
            then: Box::new(choose_one_then(
                Selector::ControlledBy {
                    who: PlayerRef::Target(0),
                    filter: R::Creature,
                },
                PlayerRef::Target(0),
                Effect::Destroy { what: chosen_one() },
            )),
        },
    )
}

/// Kithkin Healer — {2}{W} 2/2. {T}: Prevent the next 1 damage that would be dealt to any target this turn.
pub fn kithkin_healer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tapping(Effect::PreventNextDamage {
            target: target_any(),
            amount: Value::ONE,
        })],
        ..creature(
            "Kithkin Healer",
            cost(&[generic(2), w()]),
            vec![CreatureType::Kithkin, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Swift Maneuver — {1}{W} instant. Prevent the next 2 damage that would be dealt to any target this turn. Draw
/// a card at the beginning of the next turn's upkeep.
pub fn swift_maneuver() -> CardDefinition {
    card(
        "Swift Maneuver",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::PreventNextDamage {
                target: target_any(),
                amount: Value::Const(2),
            },
            Effect::AtNextTurnsUpkeep {
                body: Box::new(draw(1)),
            },
        ]),
    )
}

/// Mausoleum Harpy — {4}{B} 3/3. Flying Ascend Whenever another creature you control dies, if you have the
/// city's blessing, put a +1/+1 counter on it.
pub fn mausoleum_harpy() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![ascend()],
        triggered_abilities: vec![intervening_if(on_other_dies(when(
            Predicate::HasCityBlessing { who: PlayerRef::You },
            counters(Selector::This, 1),
        )))],
        ..creature(
            "Mausoleum Harpy",
            cost(&[generic(4), b()]),
            vec![CreatureType::Harpy],
            3,
            3,
        )
    }
}

/// Stensia Innkeeper — {3}{R} 3/3. When it enters, tap target land an opponent controls. That land doesn't untap
/// during its controller's next untap step.
pub fn stensia_innkeeper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Tap {
                what: opposing(R::Land),
            },
            Effect::SkipNextUntap {
                what: Selector::Target(0),
            },
        ]))],
        ..creature(
            "Stensia Innkeeper",
            cost(&[generic(3), r()]),
            vec![CreatureType::Vampire],
            3,
            3,
        )
    }
}

/// Companion of the Trials — {2}{W} 2/2. Flying {1}{W}: Untap target creature. Activate only if you control a
/// Gideon planeswalker.
pub fn companion_of_the_trials() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            condition: Some(control(R::HasPlaneswalkerType(PlaneswalkerSubtype::Gideon))),
            ..act(
                cost(&[generic(1), w()]),
                Effect::Untap {
                    what: target_filtered(R::Creature),
                    up_to: None,
                },
            )
        }],
        ..creature(
            "Companion of the Trials",
            cost(&[generic(2), w()]),
            vec![CreatureType::Bird, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Growth Cycle — {1}{G} instant. Target creature gets +3/+3 until end of turn. It gets an additional +2/+2
/// until end of turn for each card named Growth Cycle in your graveyard.
pub fn growth_cycle() -> CardDefinition {
    card("Growth Cycle", cost(&[generic(1), g()]), CardType::Instant, {
        let grow = || {
            Value::Sum(vec![
                Value::Const(3),
                Value::Times(Arc::new(Value::Const(2)), Arc::new(buried_copies("Growth Cycle"))),
            ])
        };
        Effect::PumpPT {
            what: target_filtered(R::Creature),
            power: grow(),
            toughness: grow(),
            duration: Duration::EndOfTurn,
        }
    })
}

/// Frantic Inventory — {1}{U} instant. Draw a card, then draw cards equal to the number of cards named Frantic
/// Inventory in your graveyard.
pub fn frantic_inventory() -> CardDefinition {
    card(
        "Frantic Inventory",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::Draw {
            who: Selector::You,
            amount: Value::Sum(vec![Value::ONE, buried_copies("Frantic Inventory")]),
        },
    )
}

/// Galvanic Bombardment — {R} instant. Galvanic Bombardment deals X damage to target creature, where X is 2 plus
/// the number of cards named Galvanic Bombardment in your graveyard.
pub fn galvanic_bombardment() -> CardDefinition {
    card(
        "Galvanic Bombardment",
        cost(&[r()]),
        CardType::Instant,
        deal(
            target_filtered(R::Creature),
            Value::Sum(vec![Value::Const(2), buried_copies("Galvanic Bombardment")]),
        ),
    )
}

/// Slipstream Serpent — {7}{U} 6/6. It can't attack unless defending player controls an Island. When you control
/// no Islands, sacrifice it. Morph {5}{U}
pub fn slipstream_serpent() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::CantAttackUnlessDefenderControlsLandType(LandType::Island),
            Keyword::Morph(cost(&[generic(5), u()])),
        ],
        sacrifice_when_you_control_no_other: Some(R::HasLandType(LandType::Island)),
        ..creature(
            "Slipstream Serpent",
            cost(&[generic(7), u()]),
            vec![CreatureType::Serpent],
            6,
            6,
        )
    }
}

/// Armored Galleon — {4}{U} 5/4. It can't attack unless defending player controls an Island.
pub fn armored_galleon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantAttackUnlessDefenderControlsLandType(LandType::Island)],
        ..creature(
            "Armored Galleon",
            cost(&[generic(4), u()]),
            vec![CreatureType::Human, CreatureType::Pirate],
            5,
            4,
        )
    }
}

/// Huatli's Spurring — {R} instant. Target creature gets +2/+0 until end of turn. If you control a Huatli
/// planeswalker, that creature gets +4/+0 until end of turn instead.
pub fn huatlis_spurring() -> CardDefinition {
    card(
        "Huatli's Spurring",
        cost(&[r()]),
        CardType::Instant,
        Effect::If {
            cond: control(R::HasPlaneswalkerType(PlaneswalkerSubtype::Huatli)),
            then: Box::new(pump(target_filtered(R::Creature), 4, 0)),
            else_: Box::new(pump(target_filtered(R::Creature), 2, 0)),
        },
    )
}

/// Revelsong Horn — {2} artifact. {1}, {T}, Tap an untapped creature you control: Target creature gets +1/+1
/// until end of turn.
pub fn revelsong_horn() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            tap_other_filter: Some(yours(R::Creature)),
            ..act(cost(&[generic(1)]), pump(target_filtered(R::Creature), 1, 1))
        }],
        ..card("Revelsong Horn", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Midnight Entourage — {2}{B}{B} 3/3. Other Aetherborn you control get +1/+1. Whenever it or another Aetherborn
/// you control dies, you draw a card and you lose 1 life.
pub fn midnight_entourage() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Other Aetherborn you control get +1/+1.",
            StaticEffect::PumpPT {
                applies_to: each(yours(kind(CreatureType::Aetherborn)).and(R::OtherThanSource)),
                power: 1,
                toughness: 1,
            },
        ),
        triggered_abilities: vec![filtered(
            on_event(
                EventKind::CreatureDied,
                EventScope::YourControl,
                Effect::Seq(vec![
                    draw(1),
                    Effect::LoseLife {
                        who: Selector::You,
                        amount: Value::ONE,
                    },
                ]),
            ),
            subject(kind(CreatureType::Aetherborn)),
        )],
        ..creature(
            "Midnight Entourage",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Aetherborn, CreatureType::Rogue],
            3,
            3,
        )
    }
}

/// Juniper Order Rootweaver — {1}{W} 2/2. Kicker {G} When it enters, if it was kicked, put a +1/+1 counter on
/// target creature you control.
pub fn juniper_order_rootweaver() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[g()]))],
        triggered_abilities: vec![intervening_if(etb(when(
            Predicate::SpellWasKicked,
            counters(target_filtered(yours(R::Creature)), 1),
        )))],
        ..creature(
            "Juniper Order Rootweaver",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Druid],
            2,
            2,
        )
    }
}

/// Scorch Rider — {3}{R} 4/3. Kicker {1}{R} When it enters, if it was kicked, it gains haste until end of turn.
pub fn scorch_rider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), r()]))],
        triggered_abilities: vec![intervening_if(etb(when(
            Predicate::SpellWasKicked,
            grant_eot(Selector::This, Keyword::Haste),
        )))],
        ..creature(
            "Scorch Rider",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Fire at Will — {R/W}{R/W}{R/W} instant. Fire at Will deals 3 damage divided as you choose among one, two, or
/// three target attacking or blocking creatures.
pub fn fire_at_will() -> CardDefinition {
    card(
        "Fire at Will",
        cost(&[
            hybrid(Color::Red, Color::White),
            hybrid(Color::Red, Color::White),
            hybrid(Color::Red, Color::White),
        ]),
        CardType::Instant,
        Effect::DealDamageDivided {
            retaliate_to_source: false,
            total: Value::Const(3),
            filter: R::Creature.and(R::IsAttacking.or(R::IsBlocking)),
            max_targets: 3,
        },
    )
}

/// Pack Mastiff — {1}{R} 2/2. {1}{R}: Each creature you control named Pack Mastiff gets +1/+0 until end of turn.
pub fn pack_mastiff() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), r()]),
            pump(each(yours(R::Creature.and(R::HasName("Pack Mastiff".into())))), 1, 0),
        )],
        ..creature("Pack Mastiff", cost(&[generic(1), r()]), vec![CreatureType::Dog], 2, 2)
    }
}

/// Celestial Enforcer — {2}{W} 2/3. {1}{W}, {T}: Tap target creature. Activate only if you control a creature
/// with flying.
pub fn celestial_enforcer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            condition: Some(control(flier())),
            ..act(
                cost(&[generic(1), w()]),
                Effect::Tap {
                    what: target_filtered(R::Creature),
                },
            )
        }],
        ..creature(
            "Celestial Enforcer",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Rite of the Serpent — {4}{B}{B} sorcery. Destroy target creature. If that creature had a +1/+1 counter on it,
/// create a 1/1 green Snake creature token.
pub fn rite_of_the_serpent() -> CardDefinition {
    card(
        "Rite of the Serpent",
        cost(&[generic(4), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            when(
                Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::WithCounter(CounterType::PlusOnePlusOne),
                },
                mint(
                    Value::ONE,
                    token("Snake", 1, 1, vec![Color::Green], vec![CreatureType::Snake]),
                ),
            ),
            Effect::Destroy {
                what: target_filtered(R::Creature),
            },
        ]),
    )
}

/// Prickleboar — {4}{R} 3/3. During your turn, it gets +2/+0 and has first strike.
pub fn prickleboar() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "During your turn, this creature gets +2/+0 and has first strike.",
            pump_self_if(Predicate::IsTurnOf(PlayerRef::You), 2, 0, vec![Keyword::FirstStrike]),
        ),
        ..creature("Prickleboar", cost(&[generic(4), r()]), vec![CreatureType::Boar], 3, 3)
    }
}

/// Ogre Siegebreaker — {2}{B}{R} 4/3. {2}{B}{R}: Destroy target creature that was dealt damage this turn.
pub fn ogre_siegebreaker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), b(), r()]),
            Effect::Destroy {
                what: target_filtered(R::Creature.and(R::DealtDamageThisTurn)),
            },
        )],
        ..creature(
            "Ogre Siegebreaker",
            cost(&[generic(2), b(), r()]),
            vec![CreatureType::Ogre, CreatureType::Berserker],
            4,
            3,
        )
    }
}

/// Audacious Infiltrator — {1}{W} 3/1. It can't be blocked by artifact creatures.
pub fn audacious_infiltrator() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedBy(Arc::new(R::Artifact.and(R::Creature)))],
        ..creature(
            "Audacious Infiltrator",
            cost(&[generic(1), w()]),
            vec![CreatureType::Dwarf, CreatureType::Rogue],
            3,
            1,
        )
    }
}

/// Fen Hauler — {6}{B} 5/5. Improvise It can't be blocked by artifact creatures.
pub fn fen_hauler() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Improvise,
            Keyword::CantBeBlockedBy(Arc::new(R::Artifact.and(R::Creature))),
        ],
        ..creature("Fen Hauler", cost(&[generic(6), b()]), vec![CreatureType::Insect], 5, 5)
    }
}

/// Noggle Bandit — {1}{U/R}{U/R} 2/2. It can't be blocked except by creatures with defender.
pub fn noggle_bandit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedExceptBy(Arc::new(R::HasKeyword(
            Keyword::Defender,
        )))],
        ..creature(
            "Noggle Bandit",
            cost(&[
                generic(1),
                hybrid(Color::Blue, Color::Red),
                hybrid(Color::Blue, Color::Red),
            ]),
            vec![CreatureType::Noggle, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Havengul Skaab — {5}{U} 4/5. Whenever it attacks, return another creature you control to its owner's hand.
pub fn havengul_skaab() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::ReturnOneYouControl {
            filter: R::Creature.and(R::OtherThanSource),
            keep_best: false,
        })],
        ..creature(
            "Havengul Skaab",
            cost(&[generic(5), u()]),
            vec![CreatureType::Zombie, CreatureType::Horror],
            4,
            5,
        )
    }
}

/// Yarok's Wavecrasher — {3}{U} 4/4. When it enters, return another creature you control to its owner's hand.
pub fn yaroks_wavecrasher() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ReturnOneYouControl {
            filter: R::Creature.and(R::OtherThanSource),
            keep_best: false,
        })],
        ..creature(
            "Yarok's Wavecrasher",
            cost(&[generic(3), u()]),
            vec![CreatureType::Elemental],
            4,
            4,
        )
    }
}

/// Timberpack Wolf — {1}{G} 2/2. It gets +1/+1 for each other creature you control named Timberpack Wolf.
pub fn timberpack_wolf() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature gets +1/+1 for each other creature you control named Timberpack Wolf.",
            StaticEffect::PumpPTByValue {
                applies_to: Selector::This,
                power: packmates(),
                toughness: packmates(),
            },
        ),
        ..creature(
            "Timberpack Wolf",
            cost(&[generic(1), g()]),
            vec![CreatureType::Wolf],
            2,
            2,
        )
    }
}

/// Grounded — {1}{G} enchantment. Enchant creature Enchanted creature loses flying.
pub fn grounded() -> CardDefinition {
    aura(
        "Grounded",
        cost(&[generic(1), g()]),
        R::Creature,
        EquipBonus {
            remove_keywords: vec![Keyword::Flying],
            ..Default::default()
        },
    )
}

/// Godtracker of Jund — {1}{R}{G} 2/2. Whenever a creature you control with power 5 or greater enters, you may
/// put a +1/+1 counter on it.
pub fn godtracker_of_jund() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_event(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                may(
                    "Put a +1/+1 counter on Godtracker of Jund?",
                    counters(Selector::This, 1),
                ),
            ),
            subject(R::Creature.and(R::PowerAtLeast(5))),
        )],
        ..creature(
            "Godtracker of Jund",
            cost(&[generic(1), r(), g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Press the Advantage — {2}{G}{G} instant. Up to two target creatures each get +2/+2 and gain trample until end
/// of turn.
pub fn press_the_advantage() -> CardDefinition {
    card(
        "Press the Advantage",
        cost(&[generic(2), g(), g()]),
        CardType::Instant,
        up_to(
            2,
            R::Creature,
            Effect::Seq(vec![
                pump(Selector::Target(0), 2, 2),
                grant_eot(Selector::Target(0), Keyword::Trample),
            ]),
        ),
    )
}

/// Waterwhirl — {4}{U}{U} instant. Return up to two target creatures to their owners' hands.
pub fn waterwhirl() -> CardDefinition {
    card(
        "Waterwhirl",
        cost(&[generic(4), u(), u()]),
        CardType::Instant,
        up_to(
            2,
            R::Creature,
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
        ),
    )
}

/// Intrusive Packbeast — {4}{W} 3/3. Vigilance When it enters, tap up to two target creatures your opponents
/// control.
pub fn intrusive_packbeast() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![etb(up_to(
            2,
            R::Creature.and(R::ControlledByOpponent),
            Effect::Tap {
                what: Selector::Target(0),
            },
        ))],
        ..creature(
            "Intrusive Packbeast",
            cost(&[generic(4), w()]),
            vec![CreatureType::Beast],
            3,
            3,
        )
    }
}

/// Diregraf Escort — {G} 1/1. Soulbond As long as it is paired with another creature, both creatures have
/// protection from Zombies.
pub fn diregraf_escort() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Soulbond],
        soulbond_bonus: Some(SoulbondBonus {
            keywords: vec![Keyword::ProtectionFromCreatureType(CreatureType::Zombie)],
            ..Default::default()
        }),
        ..creature(
            "Diregraf Escort",
            cost(&[g()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Dwarven Demolition Team — {2}{R} 1/1. {T}: Destroy target Wall.
pub fn dwarven_demolition_team() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tapping(Effect::Destroy {
            what: target_filtered(kind(CreatureType::Wall)),
        })],
        ..creature(
            "Dwarven Demolition Team",
            cost(&[generic(2), r()]),
            vec![CreatureType::Dwarf],
            1,
            1,
        )
    }
}

/// Guardian of the Great Conduit — {3}{G} 2/4. Reach As long as you control a Nissa planeswalker, it gets +2/+0
/// and has vigilance.
pub fn guardian_of_the_great_conduit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        static_abilities: ab(
            "As long as you control a Nissa planeswalker, this creature gets +2/+0 and has vigilance.",
            pump_self_if(
                control(R::HasPlaneswalkerType(PlaneswalkerSubtype::Nissa)),
                2,
                0,
                vec![Keyword::Vigilance],
            ),
        ),
        ..creature(
            "Guardian of the Great Conduit",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elemental],
            2,
            4,
        )
    }
}

/// Sea Drake — {2}{U} 4/3. Flying When it enters, return two target lands you control to their owner's hand.
pub fn sea_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Move {
                what: Selector::TargetFiltered {
                    slot: 0,
                    filter: yours(R::Land),
                },
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
            Effect::Move {
                what: Selector::TargetFiltered {
                    slot: 1,
                    filter: yours(R::Land).and(R::OtherThanTargetSlot(0)),
                },
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
        ]))],
        ..creature("Sea Drake", cost(&[generic(2), u()]), vec![CreatureType::Drake], 4, 3)
    }
}

/// Gossamer Phantasm — {1}{U} 2/1. Flying When it becomes the target of a spell or ability, sacrifice it.
pub fn gossamer_phantasm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![this_event(EventKind::BecameTarget, Effect::SacrificeSource)],
        ..creature(
            "Gossamer Phantasm",
            cost(&[generic(1), u()]),
            vec![CreatureType::Illusion],
            2,
            1,
        )
    }
}

/// Harbor Bandit — {2}{B} 2/2. It gets +1/+1 as long as you control an Island. {1}{U}: It can't be blocked this
/// turn.
pub fn harbor_bandit() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature gets +1/+1 as long as you control an Island.",
            pump_self_if(control(R::HasLandType(LandType::Island)), 1, 1, vec![]),
        ),
        activated_abilities: vec![act(
            cost(&[generic(1), u()]),
            grant_eot(Selector::This, Keyword::Unblockable),
        )],
        ..creature(
            "Harbor Bandit",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Lava Flow — {3}{R}{R} sorcery. Destroy target creature or land.
pub fn lava_flow() -> CardDefinition {
    card(
        "Lava Flow",
        cost(&[generic(3), r(), r()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: target_filtered(R::Creature.or(R::Land)),
        },
    )
}

/// Veteran Cathar — {1}{G} 2/2. {3}{W}: Target Human gains double strike until end of turn.
pub fn veteran_cathar() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(3), w()]),
            grant_eot(target_filtered(kind(CreatureType::Human)), Keyword::DoubleStrike),
        )],
        ..creature(
            "Veteran Cathar",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Bellowing Saddlebrute — {3}{B} 4/5. Raid — When it enters, you lose 4 life unless you attacked this turn.
pub fn bellowing_saddlebrute() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(etb(when(
            Predicate::Not(Box::new(Predicate::PlayerAttackedThisTurn { who: PlayerRef::You })),
            Effect::LoseLife {
                who: Selector::You,
                amount: Value::Const(4),
            },
        )))],
        ..creature(
            "Bellowing Saddlebrute",
            cost(&[generic(3), b()]),
            vec![CreatureType::Orc, CreatureType::Warrior],
            4,
            5,
        )
    }
}

/// Undead Executioner — {3}{B} 2/2. When it dies, you may have target creature get -2/-2 until end of turn.
pub fn undead_executioner() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(may(
            "Give that creature -2/-2?",
            pump(target_filtered(R::Creature), -2, -2),
        ))],
        ..creature(
            "Undead Executioner",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie],
            2,
            2,
        )
    }
}

/// Grim Strider — {3}{B} 6/6. It gets -1/-1 for each card in your hand.
pub fn grim_strider() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature gets -1/-1 for each card in your hand.",
            StaticEffect::PumpPTByValue {
                applies_to: Selector::This,
                power: minus_hand(),
                toughness: minus_hand(),
            },
        ),
        ..creature(
            "Grim Strider",
            cost(&[generic(3), b()]),
            vec![CreatureType::Horror],
            6,
            6,
        )
    }
}

/// Freyalise's Charm — {G}{G} enchantment. Whenever an opponent casts a black spell, you may pay {G}{G}. If you
/// do, you draw a card. {G}{G}: Return this enchantment to its owner's hand.
pub fn freyalises_charm() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_event(
                EventKind::SpellCast,
                EventScope::OpponentControl,
                Effect::MayPay {
                    description: "Pay {G}{G} to draw a card?".into(),
                    mana_cost: cost(&[g(), g()]),
                    body: Box::new(draw(1)),
                    else_: None,
                },
            ),
            subject(R::HasColor(Color::Black)),
        )],
        activated_abilities: vec![act(
            cost(&[g(), g()]),
            Effect::Move {
                what: Selector::This,
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
        )],
        ..card(
            "Freyalise's Charm",
            cost(&[g(), g()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Steadfast Cathar — {1}{W} 2/1. Whenever it attacks, it gets +0/+2 until end of turn.
pub fn steadfast_cathar() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(pump(Selector::This, 0, 2))],
        ..creature(
            "Steadfast Cathar",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            1,
        )
    }
}

/// Hewed Stone Retainers — {3} 4/4. Cast this spell only if you've cast another spell this turn.
pub fn hewed_stone_retainers() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        cast_condition: Some(Predicate::ValueAtLeast(
            Value::SpellsCastThisTurn(PlayerRef::You),
            Value::ONE,
        )),
        ..creature(
            "Hewed Stone Retainers",
            cost(&[generic(3)]),
            vec![CreatureType::Golem],
            4,
            4,
        )
    }
}

/// Rhox Meditant — {3}{W} 2/4. When it enters, if you control a green permanent, draw a card.
pub fn rhox_meditant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(etb(when(
            control(R::Permanent.and(R::HasColor(Color::Green))),
            draw(1),
        )))],
        ..creature(
            "Rhox Meditant",
            cost(&[generic(3), w()]),
            vec![CreatureType::Rhino, CreatureType::Monk],
            2,
            4,
        )
    }
}

/// Mists of Littjara — {1}{U} enchantment. Flash Enchant creature or Vehicle Enchanted creature gets -3/-0.
pub fn mists_of_littjara() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..aura(
            "Mists of Littjara",
            cost(&[generic(1), u()]),
            R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)),
            EquipBonus {
                power: -3,
                ..Default::default()
            },
        )
    }
}

/// Aegis of the Meek — {3} artifact. {1}, {T}: Target 1/1 creature gets +1/+2 until end of turn.
pub fn aegis_of_the_meek() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(1)]),
                pump(
                    target_filtered(
                        R::Creature
                            .and(R::PowerAtMost(1))
                            .and(R::PowerAtLeast(1))
                            .and(R::ToughnessAtMost(1))
                            .and(R::ToughnessAtLeast(1)),
                    ),
                    1,
                    2,
                ),
            )
        }],
        ..card(
            "Aegis of the Meek",
            cost(&[generic(3)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Ornery Kudu — {2}{G} 3/4. When it enters, put a -1/-1 counter on target creature you control.
pub fn ornery_kudu() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AddCounter {
            what: target_filtered(yours(R::Creature)),
            kind: CounterType::MinusOneMinusOne,
            amount: Value::ONE,
        })],
        ..creature(
            "Ornery Kudu",
            cost(&[generic(2), g()]),
            vec![CreatureType::Antelope],
            3,
            4,
        )
    }
}

/// Vampiric Touch — {2}{B} sorcery. Vampiric Touch deals 2 damage to target opponent or planeswalker and you
/// gain 2 life.
pub fn vampiric_touch() -> CardDefinition {
    card(
        "Vampiric Touch",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            deal(target_filtered(R::OpponentPlayer.or(R::Planeswalker)), Value::Const(2)),
            gain(2),
        ]),
    )
}

/// Brawl-Bash Ogre — {2}{B}{R} 3/3. Menace Whenever it attacks, you may sacrifice another creature. If you do,
/// it gets +2/+2 until end of turn.
pub fn brawl_bash_ogre() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![on_attack(Effect::MaySacrifice {
            description: "Sacrifice another creature: +2/+2?".into(),
            filter: R::Creature.and(R::OtherThanSource),
            count: Value::ONE,
            then: Box::new(pump(Selector::This, 2, 2)),
            else_: None,
        })],
        ..creature(
            "Brawl-Bash Ogre",
            cost(&[generic(2), b(), r()]),
            vec![CreatureType::Ogre, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Jungle Creeper — {1}{B}{G} 3/3. {3}{B}{G}: Return this card from your graveyard to your hand.
pub fn jungle_creeper() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            ..act(
                cost(&[generic(3), b(), g()]),
                Effect::Move {
                    what: Selector::This,
                    to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                },
            )
        }],
        ..creature(
            "Jungle Creeper",
            cost(&[generic(1), b(), g()]),
            vec![CreatureType::Elemental],
            3,
            3,
        )
    }
}

/// Kolaghan Aspirant — {1}{R} 2/1. Whenever it becomes blocked by a creature, it deals 1 damage to that
/// creature.
pub fn kolaghan_aspirant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![blocked_by_each(R::Creature, deal(Selector::TriggerSource, Value::ONE))],
        ..creature(
            "Kolaghan Aspirant",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Norwood Warrior — {2}{G} 2/2. Whenever it becomes blocked, it gets +1/+1 until end of turn.
pub fn norwood_warrior() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(EventKind::BecomesBlocked, pump(Selector::This, 1, 1))],
        ..creature(
            "Norwood Warrior",
            cost(&[generic(2), g()]),
            vec![CreatureType::Elf, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Vibrating Sphere — {4} artifact. During your turn, creatures you control get +2/+0. During turns other than
/// yours, creatures you control get -0/-2.
pub fn vibrating_sphere() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            static_ab(
                "During your turn, creatures you control get +2/+0.",
                StaticEffect::WhileYourTurn {
                    inner: Box::new(StaticEffect::PumpPT {
                        applies_to: each(yours(R::Creature)),
                        power: 2,
                        toughness: 0,
                    }),
                },
            ),
            static_ab(
                "During turns other than yours, creatures you control get -0/-2.",
                StaticEffect::WhileNotYourTurn {
                    inner: Box::new(StaticEffect::PumpPT {
                        applies_to: each(yours(R::Creature)),
                        power: 0,
                        toughness: -2,
                    }),
                },
            ),
        ],
        ..card(
            "Vibrating Sphere",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Ghalma's Warden — {3}{W} 2/4. Metalcraft — It gets +2/+2 as long as you control three or more artifacts.
pub fn ghalmas_warden() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Metalcraft — This creature gets +2/+2 as long as you control three or more artifacts.",
            pump_self_if(
                Predicate::SelectorCountAtLeast {
                    sel: each(yours(R::Artifact)),
                    n: Value::Const(3),
                },
                2,
                2,
                vec![],
            ),
        ),
        ..creature(
            "Ghalma's Warden",
            cost(&[generic(3), w()]),
            vec![CreatureType::Elephant, CreatureType::Soldier],
            2,
            4,
        )
    }
}

/// Arnjlot's Ascent — {1}{U}{U} enchantment. Cumulative upkeep {U} {1}: Target creature gains flying until end
/// of turn.
pub fn arnjlots_ascent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[u()])))],
        activated_abilities: vec![act(
            cost(&[generic(1)]),
            grant_eot(target_filtered(R::Creature), Keyword::Flying),
        )],
        ..card(
            "Arnjlot's Ascent",
            cost(&[generic(1), u(), u()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Reaver Ambush — {2}{B} instant. Exile target creature with power 3 or less.
pub fn reaver_ambush() -> CardDefinition {
    card(
        "Reaver Ambush",
        cost(&[generic(2), b()]),
        CardType::Instant,
        Effect::Exile {
            what: target_filtered(R::Creature.and(R::PowerAtMost(3))),
        },
    )
}

/// Necrogen Censer — {3} artifact. This artifact enters with two charge counters on it. {T}, Remove a charge
/// counter from this artifact: Target player loses 2 life.
pub fn necrogen_censer() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::Charge, Value::Const(2))),
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            remove_counter_cost: Some((CounterType::Charge, 1)),
            ..act(
                cost(&[]),
                Effect::LoseLife {
                    who: target_filtered(R::Player),
                    amount: Value::Const(2),
                },
            )
        }],
        ..card("Necrogen Censer", cost(&[generic(3)]), CardType::Artifact, Effect::Noop)
    }
}

/// Rhet-Crop Spearmaster — {2}{W} 3/1. You may exert it as it attacks. When you do, it gets +1/+0 and gains
/// first strike until end of turn.
pub fn rhet_crop_spearmaster() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Exert],
        triggered_abilities: vec![on_exert(Effect::Seq(vec![
            pump(Selector::This, 1, 0),
            grant_eot(Selector::This, Keyword::FirstStrike),
        ]))],
        ..creature(
            "Rhet-Crop Spearmaster",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            1,
        )
    }
}

/// Ironclad Revolutionary — {4}{B}{B} 4/4. When it enters, you may sacrifice an artifact. If you do, put two
/// +1/+1 counters on it and each opponent loses 2 life.
pub fn ironclad_revolutionary() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MaySacrifice {
            description: "Sacrifice an artifact?".into(),
            filter: R::Artifact,
            count: Value::ONE,
            then: Box::new(Effect::Seq(vec![
                counters(Selector::This, 2),
                Effect::LoseLife {
                    who: Selector::Player(PlayerRef::EachOpponent),
                    amount: Value::Const(2),
                },
            ])),
            else_: None,
        })],
        ..creature(
            "Ironclad Revolutionary",
            cost(&[generic(4), b(), b()]),
            vec![CreatureType::Aetherborn, CreatureType::Artificer],
            4,
            4,
        )
    }
}

/// Undead Slayer — {2}{W} 2/2. {W}, {T}: Exile target Skeleton, Vampire, or Zombie.
pub fn undead_slayer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[w()]),
                Effect::Exile {
                    what: target_filtered(
                        kind(CreatureType::Skeleton)
                            .or(kind(CreatureType::Vampire))
                            .or(kind(CreatureType::Zombie)),
                    ),
                },
            )
        }],
        ..creature(
            "Undead Slayer",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            2,
        )
    }
}
