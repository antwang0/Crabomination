//! EDHREC-ranked Commander cards no list had yet (ranks 8,700-14,000):
//! sweepers, sieges, Slivers, unearth and burn. Tests in
//! `tests/recent_b/cmdr_dec22.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, BattleSubtype, CardDefinition, CardType, CounterType,
    CreatureType, CumulativeUpkeepCost, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword,
    SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{
    declare_target_opponent, etb, investigate, on_attack, on_dies, target_any, target_filtered, unearth,
};
use crate::effect::{
    Duration, Effect, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};
use crate::sets::{etb_gain_one, tap_add_colorless};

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

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition { name, cost: mana, card_types: vec![kind], effect, ..Default::default() }
}

fn permanent(name: &'static str, mana: ManaCost, kind: CardType) -> CardDefinition {
    card(name, mana, kind, Effect::Noop)
}

fn siege(name: &'static str, mana: ManaCost, defense: u32, enters: Effect, back: CardDefinition) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { battle_subtypes: vec![BattleSubtype::Siege], ..Default::default() },
        defense,
        triggered_abilities: vec![etb(enters)],
        back_face: Some(Box::new(back)),
        ..permanent(name, mana, CardType::Battle)
    }
}

fn token(name: &str, p: i32, t: i32, colors: Vec<Color>, types: Vec<CreatureType>) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes { creature_types: types, ..Default::default() },
        ..Default::default()
    }
}

fn mint(count: Value, definition: TokenDefinition) -> Effect {
    Effect::CreateToken { who: PlayerRef::You, count, definition: Arc::new(definition) }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn sliver() -> R {
    R::HasCreatureType(CreatureType::Sliver)
}

fn draw(n: i32) -> Effect {
    Effect::Draw { who: Selector::You, amount: Value::Const(n) }
}

fn pump(what: Selector, power: Value, toughness: i32) -> Effect {
    Effect::PumpPT { what, power, toughness: Value::Const(toughness), duration: Duration::EndOfTurn }
}

fn grant_eot(what: Selector, keyword: Keyword) -> Effect {
    Effect::GrantKeyword { what, keyword, duration: Duration::EndOfTurn }
}

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn tap_for(colors: Vec<Color>) -> ActivatedAbility {
    ActivatedAbility {
        tap_cost: true,
        effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::OfColors(colors, Value::ONE) },
        ..Default::default()
    }
}

fn you_cast(filter: R) -> EventSpec {
    EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
        .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter })
}

fn target_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))
}

// ── Artifacts and lands ─────────────────────────────────────────────────────

/// Mardu Banner — {3}. {T}: {R}, {W}, or {B}. {R}{W}{B}, {T}, sacrifice: draw.
pub fn mardu_banner() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_for(vec![Color::Red, Color::White, Color::Black]),
            ActivatedAbility {
                mana_cost: cost(&[r(), w(), b()]),
                tap_cost: true,
                sac_cost: true,
                effect: draw(1),
                ..Default::default()
            },
        ],
        ..permanent("Mardu Banner", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Cobbled Wings — {2} Equipment, equip {1}: flying.
pub fn cobbled_wings() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        equipped_bonus: Some(EquipBonus { keywords: vec![Keyword::Flying], ..Default::default() }),
        ..permanent("Cobbled Wings", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Renegade Map — {1}, enters tapped. {T}, sacrifice: a basic land to hand.
pub fn renegade_map() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_cost: true,
            effect: Effect::Search { who: PlayerRef::You, filter: R::IsBasicLand, to: ZoneDest::Hand(PlayerRef::You) },
            ..Default::default()
        }],
        ..permanent("Renegade Map", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Crypt of the Eternals — land. ETB gain 1. {T}: {C}. {1}, {T}: {U}, {B} or {R}.
pub fn crypt_of_the_eternals() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_gain_one()],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                ..tap_for(vec![Color::Blue, Color::Black, Color::Red])
            },
        ],
        ..permanent("Crypt of the Eternals", ManaCost::default(), CardType::Land)
    }
}

/// Ballroom — land, enters tapped. {T}: {W} or {B}. {4}, {T}: investigate.
pub fn ballroom() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![
            tap_for(vec![Color::White, Color::Black]),
            ActivatedAbility {
                mana_cost: cost(&[generic(4)]),
                tap_cost: true,
                effect: investigate(1),
                ..Default::default()
            },
        ],
        ..permanent("Ballroom", ManaCost::default(), CardType::Land)
    }
}

// ── Sorceries and instants ──────────────────────────────────────────────────

/// Savor the Moment — {1}{U}{U} sorcery. Take an extra turn after this one;
/// skip its untap step.
pub fn savor_the_moment() -> CardDefinition {
    card(
        "Savor the Moment",
        cost(&[generic(1), u(), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::TakeExtraTurn { who: PlayerRef::You, count: Value::ONE },
            Effect::SkipPlayerUntapStep { player: PlayerRef::You },
        ]),
    )
}

/// Increasing Ambition — {4}{B} sorcery. Tutor one card, or two if cast from a
/// graveyard. Flashback {7}{B}.
pub fn increasing_ambition() -> CardDefinition {
    let hand = || ZoneDest::Hand(PlayerRef::You);
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(7), b()]))],
        ..card(
            "Increasing Ambition",
            cost(&[generic(4), b()]),
            CardType::Sorcery,
            Effect::If {
                cond: Predicate::CastFromGraveyard,
                then: Box::new(Effect::SearchUpToN {
                    who: PlayerRef::You,
                    filter: R::Any,
                    to: hand(),
                    count: Value::Const(2),
                }),
                else_: Box::new(Effect::Search { who: PlayerRef::You, filter: R::Any, to: hand() }),
            },
        )
    }
}

/// Behold the Beyond — {5}{B}{B} sorcery. Discard your hand, then tutor three.
pub fn behold_the_beyond() -> CardDefinition {
    card(
        "Behold the Beyond",
        cost(&[generic(5), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false },
            Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::Any,
                to: ZoneDest::Hand(PlayerRef::You),
                count: Value::Const(3),
            },
        ]),
    )
}

/// Isildur's Fateful Strike — {2}{B}{B} legendary instant. Destroy target
/// creature; its controller exiles cards from hand down to four.
pub fn isildurs_fateful_strike() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        ..card(
            "Isildur's Fateful Strike",
            cost(&[generic(2), b(), b()]),
            CardType::Instant,
            Effect::Seq(vec![
                Effect::Destroy { what: target_filtered(R::Creature) },
                Effect::ExileFromHand {
                    who: Selector::Player(target_controller()),
                    amount: Value::NonNeg(Arc::new(Value::Diff(
                        Arc::new(Value::HandSizeOf(target_controller())),
                        Arc::new(Value::Const(4)),
                    ))),
                },
            ]),
        )
    }
}

/// Overwhelming Forces — {6}{B}{B} sorcery. Destroy all creatures target
/// opponent controls; draw a card for each.
pub fn overwhelming_forces() -> CardDefinition {
    card(
        "Overwhelming Forces",
        cost(&[generic(6), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            declare_target_opponent(),
            Effect::Destroy { what: Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature } },
            Effect::Draw {
                who: Selector::You,
                amount: Value::CreaturesDestroyedThisResolutionControlledBy(PlayerRef::Target(0)),
            },
        ]),
    )
}

/// Dire-Strain Rampage — {1}{R}{G} sorcery, flashback {3}{R}{G}. Destroy target
/// artifact, enchantment or land; its controller may fetch a tapped basic, or
/// two if a land was destroyed this way.
pub fn dire_strain_rampage() -> CardDefinition {
    let fetch = |n: i32| {
        Box::new(crate::effect::shortcut::may_search(Effect::SearchUpToN {
            who: target_controller(),
            filter: R::IsBasicLand,
            to: ZoneDest::Battlefield { controller: target_controller(), tapped: true },
            count: Value::Const(n),
        }))
    };
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(3), r(), g()]))],
        ..card(
            "Dire-Strain Rampage",
            cost(&[generic(1), r(), g()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::Destroy { what: target_filtered(R::Artifact.or(R::Enchantment).or(R::Land)) },
                Effect::If {
                    cond: Predicate::All(vec![
                        Predicate::EntityMatches { what: Selector::Target(0), filter: R::Land },
                        Predicate::ValueAtLeast(Value::PermanentsDestroyedThisResolution, Value::ONE),
                    ]),
                    then: fetch(2),
                    else_: fetch(1),
                },
            ]),
        )
    }
}

/// Wild Unraveling — {U}{U} instant, blight 2 or pay {1}: counter target spell.
pub fn wild_unraveling() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::BlightOrPay { n: 2, pay: 1 }],
        ..card(
            "Wild Unraveling",
            cost(&[u(), u()]),
            CardType::Instant,
            Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack) },
        )
    }
}

/// Clash of Wills — {X}{U} instant. Counter target spell unless its controller
/// pays {X}.
pub fn clash_of_wills() -> CardDefinition {
    card(
        "Clash of Wills",
        cost(&[x(), u()]),
        CardType::Instant,
        Effect::CounterUnlessPaid {
            what: target_filtered(R::IsSpellOnStack),
            mana_cost: ManaCost::default(),
            exile: false,
            extra_generic: Some(Value::XFromCost),
            if_paid: None,
        },
    )
}

/// Solemn Offering — {2}{W} sorcery. Destroy target artifact or enchantment;
/// gain 4 life.
pub fn solemn_offering() -> CardDefinition {
    card(
        "Solemn Offering",
        cost(&[generic(2), w()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy { what: target_filtered(R::Artifact.or(R::Enchantment)) },
            Effect::GainLife { who: Selector::You, amount: Value::Const(4) },
        ]),
    )
}

/// Sanguine Sacrament — {X}{W}{W} instant. Gain twice X life; it goes to the
/// bottom of its owner's library.
pub fn sanguine_sacrament() -> CardDefinition {
    card(
        "Sanguine Sacrament",
        cost(&[x(), w(), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Times(Arc::new(Value::XFromCost), Arc::new(Value::Const(2))),
            },
            Effect::PutResolvingSpellInLibraryFromTop(u32::MAX),
        ]),
    )
}

/// Burn from Within — {X}{R} sorcery. X damage to any target; a creature dealt
/// damage this way loses indestructible and is exiled if it would die.
pub fn burn_from_within() -> CardDefinition {
    let burned = || Selector::DamagedThisResolution { filter: R::Creature };
    card(
        "Burn from Within",
        cost(&[x(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DealDamage { to: target_any(), amount: Value::XFromCost },
            Effect::LoseKeyword { what: burned(), keyword: Keyword::Indestructible, duration: Duration::EndOfTurn },
            Effect::ExileIfWouldDieThisTurn { what: burned() },
        ]),
    )
}

/// Ignite Memories — {4}{R} sorcery, storm. Target player reveals a card at
/// random from hand and is dealt damage equal to its mana value.
pub fn ignite_memories() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Storm],
        ..card(
            "Ignite Memories",
            cost(&[generic(4), r()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::RevealRandomFromHand { who: target_filtered(R::Player) },
                Effect::DealDamage { to: Selector::Target(0), amount: Value::LastRevealedManaValue },
            ]),
        )
    }
}

/// Magic Missile — {1}{R}{R} sorcery. Can't be countered. 3 damage divided
/// among one, two or three targets.
pub fn magic_missile() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        ..card(
            "Magic Missile",
            cost(&[generic(1), r(), r()]),
            CardType::Sorcery,
            Effect::DealDamageDivided {
                retaliate_to_source: false,
                total: Value::Const(3),
                filter: R::any_target(),
                max_targets: 3,
            },
        )
    }
}

/// Storm the Seedcore — {2}{G}{G} sorcery. Four +1/+1 counters among up to four
/// of your creatures; your creatures gain vigilance and trample.
pub fn storm_the_seedcore() -> CardDefinition {
    card(
        "Storm the Seedcore",
        cost(&[generic(2), g(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::OptionalTargets {
                min: 0,
                body: Box::new(Effect::DistributeCounters {
                    total: Value::Const(4),
                    counter: CounterType::PlusOnePlusOne,
                    filter: yours(R::Creature),
                    max_targets: 4,
                }),
            },
            grant_eot(each(yours(R::Creature)), Keyword::Vigilance),
            grant_eot(each(yours(R::Creature)), Keyword::Trample),
        ]),
    )
}

/// Caravan Vigil — {G} sorcery. A basic land to hand. Morbid — or onto the
/// battlefield.
pub fn caravan_vigil() -> CardDefinition {
    let fetch = |to| Box::new(Effect::Search { who: PlayerRef::You, filter: R::IsBasicLand, to });
    let hand = || fetch(ZoneDest::Hand(PlayerRef::You));
    card(
        "Caravan Vigil",
        cost(&[g()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::ONE },
            then: Box::new(Effect::MayDoElse {
                description: "Put the basic land onto the battlefield instead of into your hand?".into(),
                body: fetch(ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false }),
                else_: hand(),
            }),
            else_: hand(),
        },
    )
}

/// Frantic Confrontation — {X}{R} instant. Target creature you control gets
/// +X/+0, first strike and trample.
pub fn frantic_confrontation() -> CardDefinition {
    card(
        "Frantic Confrontation",
        cost(&[x(), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(yours(R::Creature)), Value::XFromCost, 0),
            grant_eot(Selector::Target(0), Keyword::FirstStrike),
            grant_eot(Selector::Target(0), Keyword::Trample),
        ]),
    )
}

// ── Enchantments and battles ────────────────────────────────────────────────

/// Illusions of Grandeur — {3}{U}, cumulative upkeep {2}. Entering gains 20
/// life; leaving loses 20.
pub fn illusions_of_grandeur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(2)])))],
        triggered_abilities: vec![
            etb(Effect::GainLife { who: Selector::You, amount: Value::Const(20) }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
                effect: Effect::LoseLife { who: Selector::You, amount: Value::Const(20) },
            },
        ],
        ..permanent("Illusions of Grandeur", cost(&[generic(3), u()]), CardType::Enchantment)
    }
}

/// Patient Rebuilding — {3}{U}{U}. Your upkeep: target opponent mills three;
/// draw a card for each land milled.
pub fn patient_rebuilding() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::Seq(vec![
                Effect::Mill { who: target_filtered(R::OpponentPlayer), amount: Value::Const(3) },
                Effect::Draw {
                    who: Selector::You,
                    amount: Value::CountOf(Arc::new(Selector::MatchingAmong {
                        inner: Arc::new(Selector::LastMoved),
                        filter: R::Land.and(R::InGraveyard),
                    })),
                },
            ]),
        }],
        ..permanent("Patient Rebuilding", cost(&[generic(3), u(), u()]), CardType::Enchantment)
    }
}

/// Blood Reckoning — {3}{B}. A creature attacking you or your planeswalker
/// costs its controller 1 life.
pub fn blood_reckoning() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::ControllerAttackedByOpponent),
            effect: Effect::LoseLife {
                who: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::TriggerSource))),
                amount: Value::ONE,
            },
        }],
        ..permanent("Blood Reckoning", cost(&[generic(3), b()]), CardType::Enchantment)
    }
}

/// Street Riot — {4}{R}. During your turn, your creatures get +1/+0 and trample.
pub fn street_riot() -> CardDefinition {
    let on_your_turn = |effect| StaticEffect::WhileYourTurn { inner: Box::new(effect) };
    CardDefinition {
        static_abilities: vec![
            static_ab(
                "During your turn, creatures you control get +1/+0.",
                on_your_turn(StaticEffect::PumpPT { applies_to: each(yours(R::Creature)), power: 1, toughness: 0 }),
            ),
            static_ab(
                "During your turn, creatures you control have trample.",
                on_your_turn(StaticEffect::GrantKeyword {
                    applies_to: each(yours(R::Creature)),
                    keyword: Keyword::Trample,
                }),
            ),
        ],
        ..permanent("Street Riot", cost(&[generic(4), r()]), CardType::Enchantment)
    }
}

/// Mammoth Umbra — {4}{W} Aura: +3/+3 and vigilance, umbra armor.
pub fn mammoth_umbra() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        keywords: vec![Keyword::UmbraArmor],
        equipped_bonus: Some(EquipBonus {
            power: 3,
            toughness: 3,
            keywords: vec![Keyword::Vigilance],
            ..Default::default()
        }),
        ..card(
            "Mammoth Umbra",
            cost(&[generic(4), w()]),
            CardType::Enchantment,
            Effect::Attach { what: Selector::This, to: target_filtered(R::Creature) },
        )
    }
}

/// Invasion of Shandalar — {3}{G}{G} Siege, 4 defense. ETB: up to three target
/// permanent cards from your graveyard to hand. Back: Leyline Surge.
pub fn invasion_of_shandalar() -> CardDefinition {
    let surge = CardDefinition {
        color_indicator: vec![Color::Green],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::PutFromHandOntoBattlefield {
                who: PlayerRef::You,
                filter: R::PermanentCard,
                count: Value::ONE,
                tapped: false,
                haste: false,
                sacrifice_eot: false,
                return_eot: false,
                then: None,
            },
        }],
        ..permanent("Leyline Surge", ManaCost::default(), CardType::Enchantment)
    };
    siege(
        "Invasion of Shandalar",
        cost(&[generic(3), g(), g()]),
        4,
        Effect::ApplyToTargets {
            max_targets: 3,
            min_targets: 0,
            filter: R::PermanentCard.from_your_graveyard(),
            effect: Box::new(Effect::Move { what: Selector::Target(0), to: ZoneDest::Hand(PlayerRef::You) }),
        },
        surge,
    )
}

/// Invasion of Innistrad — {2}{B}{B} Siege with flash, 5 defense. ETB: target
/// creature an opponent controls gets -13/-13. Back: Deluge of the Dead.
pub fn invasion_of_innistrad() -> CardDefinition {
    let zombie = || token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie]);
    let deluge = CardDefinition {
        color_indicator: vec![Color::Black],
        triggered_abilities: vec![etb(mint(Value::Const(2), zombie()))],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), b()]),
            effect: Effect::Seq(vec![
                Effect::Move { what: target_filtered(R::InGraveyard), to: ZoneDest::Exile },
                Effect::If {
                    cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::Creature },
                    then: Box::new(mint(Value::ONE, zombie())),
                    else_: Box::new(Effect::Noop),
                },
            ]),
            ..Default::default()
        }],
        ..permanent("Deluge of the Dead", ManaCost::default(), CardType::Enchantment)
    };
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..siege(
            "Invasion of Innistrad",
            cost(&[generic(2), b(), b()]),
            5,
            pump(target_filtered(R::Creature.and(R::ControlledByOpponent)), Value::Const(-13), -13),
            deluge,
        )
    }
}

/// Invasion of Mercadia — {1}{R} Siege, 4 defense. ETB: you may discard a card
/// to draw two. Back: Kyren Flamewright.
pub fn invasion_of_mercadia() -> CardDefinition {
    let kyren = CardDefinition {
        color_indicator: vec![Color::Red],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), r()]),
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            effect: Effect::Seq(vec![
                mint(
                    Value::Const(2),
                    token("Elemental", 1, 1, vec![Color::Blue, Color::Red], vec![CreatureType::Elemental]),
                ),
                pump(each(yours(R::Creature)), Value::ONE, 0),
                grant_eot(each(yours(R::Creature)), Keyword::Haste),
            ]),
            ..Default::default()
        }],
        ..creature(
            "Kyren Flamewright",
            ManaCost::default(),
            vec![CreatureType::Goblin, CreatureType::Spellshaper],
            3,
            3,
        )
    };
    siege(
        "Invasion of Mercadia",
        cost(&[generic(1), r()]),
        4,
        Effect::MayDiscard {
            description: "Discard a card to draw two cards?".into(),
            count: Value::ONE,
            then: Box::new(draw(2)),
            else_: None,
        },
        kyren,
    )
}

/// Invasion of Ixalan — {1}{G} Siege, 4 defense. ETB: a permanent card from
/// your top five to hand. Back: Belligerent Regisaur.
pub fn invasion_of_ixalan() -> CardDefinition {
    let regisaur = CardDefinition {
        color_indicator: vec![Color::Green],
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
            effect: grant_eot(Selector::This, Keyword::Indestructible),
        }],
        ..creature("Belligerent Regisaur", ManaCost::default(), vec![CreatureType::Dinosaur], 4, 3)
    };
    siege(
        "Invasion of Ixalan",
        cost(&[generic(1), g()]),
        4,
        Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(5),
            pick_filter: Some(R::PermanentCard),
            optional: true,
            rest_bottom_random: true,
            ..Default::default()
        })),
        regisaur,
    )
}

// ── Creatures ───────────────────────────────────────────────────────────────

/// Kederekt Leviathan — {6}{U}{U} 5/5. ETB: return all other nonland permanents
/// to their owners' hands. Unearth {6}{U}.
pub fn kederekt_leviathan() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Move {
            what: each(R::Nonland.and(R::OtherThanSource)),
            to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
        })],
        activated_abilities: vec![unearth(cost(&[generic(6), u()]))],
        ..creature("Kederekt Leviathan", cost(&[generic(6), u(), u()]), vec![CreatureType::Leviathan], 5, 5)
    }
}

/// Dregscape Sliver — {1}{B} 2/2. Sliver creature cards in your graveyard have
/// unearth {2}; so does it.
pub fn dregscape_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Each Sliver creature card in your graveyard has unearth {2}.",
            StaticEffect::GraveyardCardsHaveUnearth { filter: R::Creature.and(sliver()), cost: cost(&[generic(2)]) },
        )],
        activated_abilities: vec![unearth(cost(&[generic(2)]))],
        ..creature("Dregscape Sliver", cost(&[generic(1), b()]), vec![CreatureType::Sliver], 2, 2)
    }
}

/// Battering Sliver — {5}{R} 4/4. All Sliver creatures have trample.
pub fn battering_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "All Sliver creatures have trample.",
            StaticEffect::GrantKeyword { applies_to: each(R::Creature.and(sliver())), keyword: Keyword::Trample },
        )],
        ..creature("Battering Sliver", cost(&[generic(5), r()]), vec![CreatureType::Sliver], 4, 4)
    }
}

/// Lancer Sliver — {2}{W} 2/2. Your Sliver creatures have first strike.
pub fn lancer_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Sliver creatures you control have first strike.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(R::Creature.and(sliver()))),
                keyword: Keyword::FirstStrike,
            },
        )],
        ..creature("Lancer Sliver", cost(&[generic(2), w()]), vec![CreatureType::Sliver], 2, 2)
    }
}

/// Anathemancer — {1}{B}{R} 2/2. ETB: damage to target player equal to their
/// nonbasic lands. Unearth {5}{B}{R}.
pub fn anathemancer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::DealDamage {
            to: target_filtered(R::Player),
            amount: Value::CountOf(Arc::new(Selector::ControlledBy {
                who: PlayerRef::Target(0),
                filter: R::Land.and(R::IsBasicLand.negate()),
            })),
        })],
        activated_abilities: vec![unearth(cost(&[generic(5), b(), r()]))],
        ..creature(
            "Anathemancer",
            cost(&[generic(1), b(), r()]),
            vec![CreatureType::Zombie, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Gristle Glutton — {1}{R} 1/3. {T}, blight 1: discard a card; if you do, draw.
pub fn gristle_glutton() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            blight_cost: 1,
            effect: Effect::Seq(vec![
                Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                Effect::If {
                    cond: Predicate::DiscardedThisEffect { who: PlayerRef::You },
                    then: Box::new(draw(1)),
                    else_: Box::new(Effect::Noop),
                },
            ]),
            ..Default::default()
        }],
        ..creature(
            "Gristle Glutton",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Scout],
            1,
            3,
        )
    }
}

/// Boneclub Berserker — {3}{R} 2/4 with +2/+0 for each other Goblin you control.
pub fn boneclub_berserker() -> CardDefinition {
    let others = Value::CountOf(Arc::new(each(yours(
        R::HasCreatureType(CreatureType::Goblin).and(R::OtherThanSource),
    ))));
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature gets +2/+0 for each other Goblin you control.",
            StaticEffect::PumpSelfByValue { amount: others, per_power: 2, per_toughness: 0 },
        )],
        ..creature(
            "Boneclub Berserker",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin, CreatureType::Berserker],
            2,
            4,
        )
    }
}

/// Warren Torchmaster — {1}{R} 2/2. Your combat: you may blight 1; when you do,
/// target creature gains haste.
pub fn warren_torchmaster() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
            effect: Effect::MayDo {
                description: "Blight 1 to give a creature haste?".into(),
                body: Box::new(Effect::Seq(vec![
                    Effect::Blight { n: Value::ONE },
                    Effect::Reflexive { body: Box::new(grant_eot(target_filtered(R::Creature), Keyword::Haste)) },
                ])),
            },
        }],
        ..creature(
            "Warren Torchmaster",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Deeproot Wayfinder — {1}{G} 2/3. Combat damage to a player or battle:
/// surveil 1, then you may return a land from your graveyard tapped.
pub fn deeproot_wayfinder() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource).or_battle(),
            effect: Effect::Seq(vec![
                Effect::Surveil { who: PlayerRef::You, amount: Value::ONE },
                Effect::MoveChosen {
                    from: Selector::EachMatching {
                        zone: crate::effect::ZoneRef::Graveyard(PlayerRef::You),
                        filter: R::Land,
                    },
                    filter: None,
                    count: Value::ONE,
                    up_to: true,
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                },
            ]),
        }],
        ..creature(
            "Deeproot Wayfinder",
            cost(&[generic(1), g()]),
            vec![CreatureType::Merfolk, CreatureType::Scout],
            2,
            3,
        )
    }
}

/// Rockslide Sorcerer — {3}{R} 3/3. Casting an instant, sorcery or Wizard spell
/// deals 1 damage to any target.
pub fn rockslide_sorcerer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(
                R::HasCardType(CardType::Instant)
                    .or(R::HasCardType(CardType::Sorcery))
                    .or(R::HasCreatureType(CreatureType::Wizard)),
            ),
            effect: Effect::DealDamage { to: target_any(), amount: Value::ONE },
        }],
        ..creature(
            "Rockslide Sorcerer",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Wizard, CreatureType::Sorcerer],
            3,
            3,
        )
    }
}

/// Nightmare Sower — {3}{B} 2/3 flying, lifelink. Casting a spell during an
/// opponent's turn puts a -1/-1 counter on up to one target creature.
pub fn nightmare_sower() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
                .with_filter(Predicate::Not(Box::new(Predicate::IsTurnOf(PlayerRef::You)))),
            effect: Effect::OptionalTargets {
                min: 0,
                body: Box::new(Effect::AddCounter {
                    what: target_filtered(R::Creature),
                    kind: CounterType::MinusOneMinusOne,
                    amount: Value::ONE,
                }),
            },
        }],
        ..creature(
            "Nightmare Sower",
            cost(&[generic(3), b()]),
            vec![CreatureType::Faerie, CreatureType::Assassin],
            2,
            3,
        )
    }
}

/// Quillspike — {2}{B/G} 1/1. {B/G}, remove a -1/-1 counter from a creature you
/// control: +3/+3 until end of turn.
pub fn quillspike() -> CardDefinition {
    let bg = || hybrid(Color::Black, Color::Green);
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[bg()]),
            remove_counter_among_filter: Some((Some(CounterType::MinusOneMinusOne), 1, R::Creature)),
            effect: pump(Selector::This, Value::Const(3), 3),
            ..Default::default()
        }],
        ..creature("Quillspike", cost(&[generic(2), bg()]), vec![CreatureType::Beast], 1, 1)
    }
}

/// Ruin Rat — {1}{B} 1/1 deathtouch. Dies: exile target card from an opponent's
/// graveyard.
pub fn ruin_rat() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![on_dies(Effect::Move {
            what: target_filtered(R::InOpponentGraveyard),
            to: ZoneDest::Exile,
        })],
        ..creature("Ruin Rat", cost(&[generic(1), b()]), vec![CreatureType::Rat], 1, 1)
    }
}

/// Triceraton Commander — {X}{X}{W}{W} 2/2 flying. ETB: X 2/2 Dinosaur
/// Soldiers. Attacks: your other Dinosaurs get +1/+1 and flying.
pub fn triceraton_commander() -> CardDefinition {
    let others = || each(yours(R::HasCreatureType(CreatureType::Dinosaur).and(R::OtherThanSource)));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(mint(
                Value::XFromCost,
                token(
                    "Dinosaur Soldier",
                    2,
                    2,
                    vec![Color::White],
                    vec![CreatureType::Dinosaur, CreatureType::Soldier],
                ),
            )),
            on_attack(Effect::Seq(vec![pump(others(), Value::ONE, 1), grant_eot(others(), Keyword::Flying)])),
        ],
        ..creature(
            "Triceraton Commander",
            cost(&[x(), x(), w(), w()]),
            vec![CreatureType::Dinosaur, CreatureType::Soldier],
            2,
            2,
        )
    }
}
