//! EDHREC-ranked Commander cards no list had yet (ranks 10,000-19,000), third
//! batch: Slivers, Borderposts, Auras, removal and utility creatures. Tests in
//! `tests/recent_b/cmdr_dec22.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AlternativeCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, ExileReturnZone, Keyword,
    SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{
    blitz, blocks, enrage, etb, on_attack, on_dies, target_any, target_filtered,
};
use crate::effect::{Duration, Effect, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};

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

fn sliver() -> R {
    R::HasCreatureType(CreatureType::Sliver)
}

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn pump(what: Selector, power: Value, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power,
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

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn tap_for(colors: Vec<Color>) -> ActivatedAbility {
    ActivatedAbility {
        tap_cost: true,
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::OfColors(colors, Value::ONE),
        },
        ..Default::default()
    }
}

fn you_cast(filter: R) -> EventSpec {
    EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::EntityMatches {
        what: Selector::TriggerSource,
        filter,
    })
}

fn vehicle(name: &'static str, mana: ManaCost, keywords: Vec<Keyword>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        keywords,
        ..creature(name, mana, vec![], p, t)
    }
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

fn zombie() -> TokenDefinition {
    token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])
}

fn your_upkeep() -> EventSpec {
    EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl)
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

/// The Borderpost cycle: {1} and a basic land returned instead of the mana cost;
/// enters tapped.
fn borderpost(name: &'static str, mana: ManaCost, colors: [Color; 2]) -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(AlternativeCost {
            mana_cost: cost(&[generic(1)]),
            return_to_hand: Some((R::IsBasicLand, 1)),
            ..Default::default()
        }),
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: colors.map(crate::sets::tap_add).to_vec(),
        ..permanent(name, mana, CardType::Artifact)
    }
}

/// "All/Your Slivers have '[ability]'".
fn sliver_ability(applies_to: Selector, description: &'static str, ability: ActivatedAbility) -> Vec<StaticAbility> {
    vec![static_ab(
        description,
        StaticEffect::GrantActivatedAbility {
            applies_to,
            condition: None,
            ability,
        },
    )]
}

/// An Aura that gives its land "{T}: Add [mana]."
fn land_aura(name: &'static str, mana: ManaCost, description: &'static str, pool: ManaPayload) -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            description,
            StaticEffect::GrantActivatedAbility {
                applies_to: Selector::AttachedTo(Arc::new(Selector::This)),
                condition: None,
                ability: ActivatedAbility {
                    tap_cost: true,
                    effect: Effect::AddMana {
                        who: PlayerRef::You,
                        pool,
                    },
                    ..Default::default()
                },
            },
        )],
        ..aura(name, mana, R::Land, EquipBonus::default())
    }
}

fn may_rummage() -> Effect {
    Effect::MayDiscard {
        description: "Discard a card to draw a card?".into(),
        count: Value::ONE,
        then: Box::new(draw(1)),
        else_: None,
    }
}

/// "Ferocious — whenever this creature attacks, if you control a creature with
/// power 4 or greater, …"
fn ferocious_attack(n: i32) -> TriggeredAbility {
    let mut t = on_attack(pump(Selector::This, Value::Const(n), n));
    t.event = t.event.with_filter(Predicate::FerociousActive { who: PlayerRef::You });
    crate::effect::shortcut::recheck_filter(t)
}

fn next_upkeep_draw() -> Effect {
    Effect::AtNextTurnsUpkeep {
        body: Box::new(draw(1)),
    }
}

/// Fieldmist Borderpost — {1}{W}{U}. Taps for either color.
pub fn fieldmist_borderpost() -> CardDefinition {
    borderpost(
        "Fieldmist Borderpost",
        cost(&[generic(1), w(), u()]),
        [Color::White, Color::Blue],
    )
}

/// Firewild Borderpost — {1}{R}{G}. Taps for either color.
pub fn firewild_borderpost() -> CardDefinition {
    borderpost(
        "Firewild Borderpost",
        cost(&[generic(1), r(), g()]),
        [Color::Red, Color::Green],
    )
}

/// Wildfield Borderpost — {1}{G}{W}. Taps for either color.
pub fn wildfield_borderpost() -> CardDefinition {
    borderpost(
        "Wildfield Borderpost",
        cost(&[generic(1), g(), w()]),
        [Color::Green, Color::White],
    )
}

/// Sheltered Aerie — {2}{G} Aura on a land: "{T}: Add two mana of any one color."
pub fn sheltered_aerie() -> CardDefinition {
    land_aura(
        "Sheltered Aerie",
        cost(&[generic(2), g()]),
        "Enchanted land has \"{T}: Add two mana of any one color.\"",
        ManaPayload::AnyOneColor(Value::Const(2)),
    )
}

/// Urban Utopia — {1}{G} Aura on a land: "{T}: Add one mana of any color." ETB: draw a card.
pub fn urban_utopia() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draw(1))],
        ..land_aura(
            "Urban Utopia",
            cost(&[generic(1), g()]),
            "Enchanted land has \"{T}: Add one mana of any color.\"",
            ManaPayload::AnyOneColor(Value::ONE),
        )
    }
}

/// Screeching Sliver — {U} 1/1. All Slivers have "{T}: Target player mills a card."
pub fn screeching_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: sliver_ability(
            each(sliver()),
            "All Slivers have \"{T}: Target player mills a card.\"",
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Mill {
                    who: target_filtered(R::Player),
                    amount: Value::ONE,
                },
                ..Default::default()
            },
        ),
        ..creature("Screeching Sliver", cost(&[u()]), vec![CreatureType::Sliver], 1, 1)
    }
}

/// Scuttling Sliver — {2}{U} 2/2. Sliver creatures you control have "{2}: Untap this creature."
pub fn scuttling_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: sliver_ability(
            each(yours(sliver().and(R::Creature))),
            "Sliver creatures you control have \"{2}: Untap this creature.\"",
            ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                effect: Effect::Untap {
                    what: Selector::This,
                    up_to: None,
                },
                ..Default::default()
            },
        ),
        ..creature(
            "Scuttling Sliver",
            cost(&[generic(2), u()]),
            vec![CreatureType::Sliver, CreatureType::Trilobite],
            2,
            2,
        )
    }
}

/// Poultice Sliver — {2}{W} 2/2. All Slivers have "{2}, {T}: Regenerate target Sliver."
pub fn poultice_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: sliver_ability(
            each(sliver()),
            "All Slivers have \"{2}, {T}: Regenerate target Sliver.\"",
            ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                tap_cost: true,
                effect: Effect::Regenerate {
                    what: target_filtered(sliver()),
                },
                ..Default::default()
            },
        ),
        ..creature(
            "Poultice Sliver",
            cost(&[generic(2), w()]),
            vec![CreatureType::Sliver],
            2,
            2,
        )
    }
}

/// Mindlash Sliver — {B} 1/1. All Slivers have "{1}, Sacrifice this permanent: Each player discards
/// a card."
pub fn mindlash_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: sliver_ability(
            each(sliver()),
            "All Slivers have \"{1}, Sacrifice this permanent: Each player discards a card.\"",
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                sac_cost: true,
                effect: Effect::Discard {
                    who: Selector::Player(PlayerRef::EachPlayer),
                    amount: Value::ONE,
                    random: false,
                },
                ..Default::default()
            },
        ),
        ..creature("Mindlash Sliver", cost(&[b()]), vec![CreatureType::Sliver], 1, 1)
    }
}

/// Battle Sliver — {4}{R} 3/3. Sliver creatures you control get +2/+0.
pub fn battle_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Sliver creatures you control get +2/+0.",
            StaticEffect::PumpPT {
                applies_to: each(yours(sliver().and(R::Creature))),
                power: 2,
                toughness: 0,
            },
        )],
        ..creature(
            "Battle Sliver",
            cost(&[generic(4), r()]),
            vec![CreatureType::Sliver],
            3,
            3,
        )
    }
}

/// Synchronous Sliver — {4}{U} 3/3. All Sliver creatures have vigilance.
pub fn synchronous_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "All Sliver creatures have vigilance.",
            StaticEffect::GrantKeyword {
                applies_to: each(sliver().and(R::Creature)),
                keyword: Keyword::Vigilance,
            },
        )],
        ..creature(
            "Synchronous Sliver",
            cost(&[generic(4), u()]),
            vec![CreatureType::Sliver],
            3,
            3,
        )
    }
}

/// Sultai Banner — {3} artifact. {T}: {B}, {G}, or {U}. {B}{G}{U}, {T}, sacrifice: draw a card.
pub fn sultai_banner() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_for(vec![Color::Black, Color::Green, Color::Blue]),
            ActivatedAbility {
                mana_cost: cost(&[b(), g(), u()]),
                tap_cost: true,
                sac_cost: true,
                effect: draw(1),
                ..Default::default()
            },
        ],
        ..permanent("Sultai Banner", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Obelisk of Naya — {3} artifact. {T}: {R}, {G}, or {W}.
pub fn obelisk_of_naya() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_for(vec![Color::Red, Color::Green, Color::White])],
        ..permanent("Obelisk of Naya", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Universal Solvent — {1} artifact. {7}, {T}, sacrifice: destroy target permanent.
pub fn universal_solvent() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(7)]),
            tap_cost: true,
            sac_cost: true,
            effect: Effect::Destroy {
                what: target_filtered(R::Permanent),
            },
            ..Default::default()
        }],
        ..permanent("Universal Solvent", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Barbed Sextant — {1} artifact. {1}, {T}, sacrifice: one mana of any color and a card next
/// upkeep.
pub fn barbed_sextant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            sac_cost: true,
            effect: Effect::Seq(vec![
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::AnyOneColor(Value::ONE),
                },
                next_upkeep_draw(),
            ]),
            ..Default::default()
        }],
        ..permanent("Barbed Sextant", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Immersturm Skullcairn — land. Enters tapped, taps for {B}. {1}{B}{R}{R}, {T}, sacrifice, as a
/// sorcery: 3 damage to target player, who discards.
pub fn immersturm_skullcairn() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![
            crate::sets::tap_add(Color::Black),
            ActivatedAbility {
                mana_cost: cost(&[generic(1), b(), r(), r()]),
                tap_cost: true,
                sac_cost: true,
                sorcery_speed: true,
                effect: Effect::Seq(vec![
                    Effect::DealDamage {
                        to: target_filtered(R::Player),
                        amount: Value::Const(3),
                    },
                    Effect::Discard {
                        who: Selector::Target(0),
                        amount: Value::ONE,
                        random: false,
                    },
                ]),
                ..Default::default()
            },
        ],
        ..permanent("Immersturm Skullcairn", ManaCost::default(), CardType::Land)
    }
}

/// Gnottvold Slumbermound — land. Enters tapped, taps for {R}. {3}{R}{G}{G}, {T}, sacrifice:
/// destroy target land and make a 4/4 trampling Troll Warrior.
pub fn gnottvold_slumbermound() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![
            crate::sets::tap_add(Color::Red),
            ActivatedAbility {
                mana_cost: cost(&[generic(3), r(), g(), g()]),
                tap_cost: true,
                sac_cost: true,
                effect: Effect::Seq(vec![
                    Effect::Destroy {
                        what: target_filtered(R::Land),
                    },
                    mint(
                        Value::ONE,
                        TokenDefinition {
                            keywords: vec![Keyword::Trample],
                            ..token(
                                "Troll Warrior",
                                4,
                                4,
                                vec![Color::Green],
                                vec![CreatureType::Troll, CreatureType::Warrior],
                            )
                        },
                    ),
                ]),
                ..Default::default()
            },
        ],
        ..permanent("Gnottvold Slumbermound", ManaCost::default(), CardType::Land)
    }
}

/// Keldon Megaliths — land. Enters tapped, taps for {R}. Hellbent — {1}{R}, {T}: 1 damage to any
/// target.
pub fn keldon_megaliths() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![
            crate::sets::tap_add(Color::Red),
            ActivatedAbility {
                mana_cost: cost(&[generic(1), r()]),
                tap_cost: true,
                condition: Some(Predicate::Not(Box::new(Predicate::ValueAtLeast(
                    Value::HandSizeOf(PlayerRef::You),
                    Value::ONE,
                )))),
                effect: Effect::DealDamage {
                    to: target_any(),
                    amount: Value::ONE,
                },
                ..Default::default()
            },
        ],
        ..permanent("Keldon Megaliths", ManaCost::default(), CardType::Land)
    }
}

/// Blight Sickle — {2} artifact. Equipment, equip {2}: +1/+0 and wither.
pub fn blight_sickle() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus {
            power: 1,
            keywords: vec![Keyword::Wither],
            ..Default::default()
        }),
        ..permanent("Blight Sickle", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Executioner's Hood — {2} artifact. Equipment, equip {2}: intimidate.
pub fn executioners_hood() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus {
            keywords: vec![Keyword::Intimidate],
            ..Default::default()
        }),
        ..permanent("Executioner's Hood", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Ovalchase Dragster — {4} 6/1 Vehicle, crew 1. Trample, haste.
pub fn ovalchase_dragster() -> CardDefinition {
    vehicle(
        "Ovalchase Dragster",
        cost(&[generic(4)]),
        vec![Keyword::Trample, Keyword::Haste, Keyword::Crew(1)],
        6,
        1,
    )
}

/// Brute Suit — {3} 4/3 Vehicle, crew 1. Vigilance.
pub fn brute_suit() -> CardDefinition {
    vehicle(
        "Brute Suit",
        cost(&[generic(3)]),
        vec![Keyword::Vigilance, Keyword::Crew(1)],
        4,
        3,
    )
}

/// Enchanted Carriage — {5} 4/4 Vehicle, crew 2. ETB: two 1/1 white Mice.
pub fn enchanted_carriage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(
            Value::Const(2),
            token("Mouse", 1, 1, vec![Color::White], vec![CreatureType::Mouse]),
        ))],
        ..vehicle("Enchanted Carriage", cost(&[generic(5)]), vec![Keyword::Crew(2)], 4, 4)
    }
}

/// Geistflame — {R} instant. 1 damage to any target. Flashback {3}{R}.
pub fn geistflame() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(3), r()]))],
        ..card(
            "Geistflame",
            cost(&[r()]),
            CardType::Instant,
            Effect::DealDamage {
                to: target_any(),
                amount: Value::ONE,
            },
        )
    }
}

/// Devastation — {5}{R}{R} sorcery. Destroy all creatures and lands.
pub fn devastation() -> CardDefinition {
    card(
        "Devastation",
        cost(&[generic(5), r(), r()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: each(R::Creature.or(R::Land)),
        },
    )
}

/// Death Wind — {X}{B} instant. Target creature gets -X/-X.
pub fn death_wind() -> CardDefinition {
    card(
        "Death Wind",
        cost(&[x(), b()]),
        CardType::Instant,
        Effect::PumpPT {
            what: target_filtered(R::Creature),
            power: Value::Diff(Arc::new(Value::ZERO), Arc::new(Value::XFromCost)),
            toughness: Value::Diff(Arc::new(Value::ZERO), Arc::new(Value::XFromCost)),
            duration: Duration::EndOfTurn,
        },
    )
}

/// Drag Under — {2}{U} sorcery. Bounce target creature and draw a card.
pub fn drag_under() -> CardDefinition {
    card(
        "Drag Under",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Move {
                what: target_filtered(R::Creature),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
            draw(1),
        ]),
    )
}

/// Thundering Rebuke — {1}{R} sorcery. 4 damage to target creature or planeswalker.
pub fn thundering_rebuke() -> CardDefinition {
    card(
        "Thundering Rebuke",
        cost(&[generic(1), r()]),
        CardType::Sorcery,
        Effect::DealDamage {
            to: target_filtered(R::Creature.or(R::Planeswalker)),
            amount: Value::Const(4),
        },
    )
}

/// Stonewood Invocation — {3}{G} instant. Split second. Target creature gets +5/+5 and shroud.
pub fn stonewood_invocation() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::SplitSecond],
        ..card(
            "Stonewood Invocation",
            cost(&[generic(3), g()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), Value::Const(5), 5),
                grant_eot(Selector::Target(0), Keyword::Shroud),
            ]),
        )
    }
}

/// Vile Rebirth — {B} instant. Exile target creature card from a graveyard; make a 2/2 Zombie.
pub fn vile_rebirth() -> CardDefinition {
    card(
        "Vile Rebirth",
        cost(&[b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Exile {
                what: target_filtered(R::Creature.and(R::InGraveyard)),
            },
            mint(Value::ONE, zombie()),
        ]),
    )
}

/// Shamble Back — {B} sorcery. Exile target creature card from a graveyard; make a 2/2 Zombie and
/// gain 2 life.
pub fn shamble_back() -> CardDefinition {
    card(
        "Shamble Back",
        cost(&[b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Exile {
                what: target_filtered(R::Creature.and(R::InGraveyard)),
            },
            mint(Value::ONE, zombie()),
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Ichor Slick — {2}{B} sorcery. Target creature gets -3/-3. Cycling {2}, madness {3}{B}.
pub fn ichor_slick() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Cycling(cost(&[generic(2)])),
            Keyword::Madness(cost(&[generic(3), b()])),
        ],
        ..card(
            "Ichor Slick",
            cost(&[generic(2), b()]),
            CardType::Sorcery,
            pump(target_filtered(R::Creature), Value::Const(-3), -3),
        )
    }
}

/// Demogorgon's Clutches — {2}{B} sorcery. Target opponent discards two cards, mills two and loses
/// 2 life.
pub fn demogorgons_clutches() -> CardDefinition {
    card(
        "Demogorgon's Clutches",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Discard {
                who: target_filtered(R::OpponentPlayer),
                amount: Value::Const(2),
                random: false,
            },
            Effect::Mill {
                who: Selector::Target(0),
                amount: Value::Const(2),
            },
            Effect::LoseLife {
                who: Selector::Target(0),
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Bitter Revelation — {3}{B} sorcery. Two of your top four cards to hand, the rest to the
/// graveyard; lose 2 life.
pub fn bitter_revelation() -> CardDefinition {
    card(
        "Bitter Revelation",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(4),
                take: Some(Value::Const(2)),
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

/// Dutiful Return — {3}{B} sorcery. Up to two target creature cards from your graveyard to hand.
pub fn dutiful_return() -> CardDefinition {
    card(
        "Dutiful Return",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 0,
            filter: R::Creature.from_your_graveyard(),
            effect: Box::new(Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Hand(PlayerRef::You),
            }),
        },
    )
}

/// Thoughtweft Charge — {1}{G} instant. Target creature gets +3/+3; draw a card if a creature
/// entered under your control this turn.
pub fn thoughtweft_charge() -> CardDefinition {
    card(
        "Thoughtweft Charge",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(3), 3),
            Effect::If {
                cond: Predicate::CreatureEnteredThisTurnMatching {
                    who: PlayerRef::You,
                    filter: R::Any,
                },
                then: Box::new(draw(1)),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Blessing of Belzenlok — {B} instant. Target creature gets +2/+1, and lifelink if it's legendary.
pub fn blessing_of_belzenlok() -> CardDefinition {
    card(
        "Blessing of Belzenlok",
        cost(&[b()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(2), 1),
            Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::HasSupertype(Supertype::Legendary),
                },
                then: Box::new(grant_eot(Selector::Target(0), Keyword::Lifelink)),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Moment of Heroism — {1}{W} instant. Target creature gets +2/+2 and lifelink.
pub fn moment_of_heroism() -> CardDefinition {
    card(
        "Moment of Heroism",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(2), 2),
            grant_eot(Selector::Target(0), Keyword::Lifelink),
        ]),
    )
}

/// Make Mischief — {2}{R} sorcery. 1 damage to any target; make a 1/1 Devil that pings as it dies.
pub fn make_mischief() -> CardDefinition {
    card(
        "Make Mischief",
        cost(&[generic(2), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_any(),
                amount: Value::ONE,
            },
            mint(
                Value::ONE,
                TokenDefinition {
                    triggered_abilities: vec![on_dies(Effect::DealDamage {
                        to: target_any(),
                        amount: Value::ONE,
                    })],
                    ..token("Devil", 1, 1, vec![Color::Red], vec![CreatureType::Devil])
                },
            ),
        ]),
    )
}

/// Rakshasa's Disdain — {2}{U} instant. Counter target spell unless its controller pays {1} per
/// card in your graveyard.
pub fn rakshasas_disdain() -> CardDefinition {
    card(
        "Rakshasa's Disdain",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::CounterUnlessPaid {
            what: target_filtered(R::IsSpellOnStack),
            mana_cost: ManaCost::default(),
            exile: false,
            extra_generic: Some(Value::GraveyardSizeOf(PlayerRef::You)),
            if_paid: None,
        },
    )
}

/// Burst of Speed — {R} sorcery. Creatures you control gain haste.
pub fn burst_of_speed() -> CardDefinition {
    card(
        "Burst of Speed",
        cost(&[r()]),
        CardType::Sorcery,
        grant_eot(each(yours(R::Creature)), Keyword::Haste),
    )
}

/// Strength of the Pack — {4}{G}{G} sorcery. Two +1/+1 counters on each creature you control.
pub fn strength_of_the_pack() -> CardDefinition {
    card(
        "Strength of the Pack",
        cost(&[generic(4), g(), g()]),
        CardType::Sorcery,
        counters(each(yours(R::Creature)), 2),
    )
}

/// Violent Ultimatum — {B}{B}{R}{R}{R}{G}{G} sorcery. Destroy three target permanents.
pub fn violent_ultimatum() -> CardDefinition {
    card(
        "Violent Ultimatum",
        cost(&[b(), b(), r(), r(), r(), g(), g()]),
        CardType::Sorcery,
        Effect::ApplyToTargets {
            max_targets: 3,
            min_targets: 3,
            filter: R::Permanent,
            effect: Box::new(Effect::Destroy {
                what: Selector::Target(0),
            }),
        },
    )
}

/// Tectonic Rift — {3}{R} sorcery. Destroy target land; nonflyers can't block this turn.
pub fn tectonic_rift() -> CardDefinition {
    card(
        "Tectonic Rift",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Land),
            },
            Effect::MatchingCantBlockThisTurn {
                filter: R::Creature.and(R::HasKeyword(Keyword::Flying).negate()),
                live: true,
            },
        ]),
    )
}

/// Liturgy of Blood — {3}{B}{B} sorcery. Destroy target creature and add {B}{B}{B}.
pub fn liturgy_of_blood() -> CardDefinition {
    card(
        "Liturgy of Blood",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature),
            },
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![Color::Black; 3]),
            },
        ]),
    )
}

/// Infuse — {2}{U} instant. Untap target artifact, creature, or land; draw a card next upkeep.
pub fn infuse() -> CardDefinition {
    card(
        "Infuse",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Untap {
                what: target_filtered(R::Artifact.or(R::Creature).or(R::Land)),
                up_to: None,
            },
            next_upkeep_draw(),
        ]),
    )
}

/// Crater's Claws — {X}{R} sorcery. X damage to any target. Ferocious — X plus 2 instead.
pub fn craters_claws() -> CardDefinition {
    card(
        "Crater's Claws",
        cost(&[x(), r()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::FerociousActive { who: PlayerRef::You },
            then: Box::new(Effect::DealDamage {
                to: target_any(),
                amount: Value::Sum(vec![Value::XFromCost, Value::Const(2)]),
            }),
            else_: Box::new(Effect::DealDamage {
                to: target_any(),
                amount: Value::XFromCost,
            }),
        },
    )
}

/// Stream of Unconsciousness — {U} instant. Kindred — Wizard. Target creature gets -4/-0; draw a
/// card if you control a Wizard.
pub fn stream_of_unconsciousness() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Instant],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Wizard],
            ..Default::default()
        },
        ..card(
            "Stream of Unconsciousness",
            cost(&[u()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), Value::Const(-4), 0),
                Effect::If {
                    cond: Predicate::SelectorExists(each(yours(R::HasCreatureType(CreatureType::Wizard)))),
                    then: Box::new(draw(1)),
                    else_: Box::new(Effect::Noop),
                },
            ]),
        )
    }
}

/// Tricks of the Trade — {3}{U} Aura. +2/+0 and unblockable.
pub fn tricks_of_the_trade() -> CardDefinition {
    aura(
        "Tricks of the Trade",
        cost(&[generic(3), u()]),
        R::Creature,
        EquipBonus {
            power: 2,
            keywords: vec![Keyword::Unblockable],
            ..Default::default()
        },
    )
}

/// Lofty Dreams — {3}{U}{U} Aura. Convoke. +2/+2 and flying. ETB: draw a card.
pub fn lofty_dreams() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke],
        triggered_abilities: vec![etb(draw(1))],
        ..aura(
            "Lofty Dreams",
            cost(&[generic(3), u(), u()]),
            R::Creature,
            EquipBonus {
                power: 2,
                toughness: 2,
                keywords: vec![Keyword::Flying],
                ..Default::default()
            },
        )
    }
}

/// Dub — {2}{W} Aura. +2/+2, first strike, and a Knight as well.
pub fn dub() -> CardDefinition {
    aura(
        "Dub",
        cost(&[generic(2), w()]),
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 2,
            keywords: vec![Keyword::FirstStrike],
            add_creature_types: vec![CreatureType::Knight],
            ..Default::default()
        },
    )
}

/// Commander's Authority — {4}{W} Aura. "At the beginning of your upkeep, create a 1/1 white Human
/// creature token."
pub fn commanders_authority() -> CardDefinition {
    aura(
        "Commander's Authority",
        cost(&[generic(4), w()]),
        R::Creature,
        EquipBonus {
            triggered_abilities: vec![TriggeredAbility {
                event: your_upkeep(),
                effect: mint(
                    Value::ONE,
                    token("Human", 1, 1, vec![Color::White], vec![CreatureType::Human]),
                ),
            }],
            ..Default::default()
        },
    )
}

/// Temporary Lockdown — {1}{W}{W} enchantment. ETB: exile each nonland permanent of mana value 2 or
/// less until it leaves.
pub fn temporary_lockdown() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ExileUntilSourceLeaves {
            what: each(R::Nonland.and(R::ManaValueAtMost(2))),
            return_to: ExileReturnZone::Battlefield,
        })],
        ..permanent(
            "Temporary Lockdown",
            cost(&[generic(1), w(), w()]),
            CardType::Enchantment,
        )
    }
}

/// Quiet Contemplation — {2}{U} enchantment. A noncreature cast may pay {1} to tap an opponent's
/// creature, which stays tapped.
pub fn quiet_contemplation() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: Effect::MayPay {
                description: "Pay {1} to tap target creature?".into(),
                mana_cost: cost(&[generic(1)]),
                body: Box::new(Effect::Seq(vec![
                    Effect::Tap {
                        what: target_filtered(R::Creature.and(R::ControlledByOpponent)),
                    },
                    Effect::SkipNextUntap {
                        what: Selector::Target(0),
                    },
                ])),
                else_: None,
            },
        }],
        ..permanent("Quiet Contemplation", cost(&[generic(2), u()]), CardType::Enchantment)
    }
}

/// Feral Prowler — {1}{G} 1/3. Dies: draw a card.
pub fn feral_prowler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(draw(1))],
        ..creature("Feral Prowler", cost(&[generic(1), g()]), vec![CreatureType::Cat], 1, 3)
    }
}

/// Bloodhunter Bat — {3}{B} 2/2. Flying. ETB: target player loses 2 life and you gain 2.
pub fn bloodhunter_bat() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::LoseLife {
                who: target_filtered(R::Player),
                amount: Value::Const(2),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        ]))],
        ..creature(
            "Bloodhunter Bat",
            cost(&[generic(3), b()]),
            vec![CreatureType::Bat],
            2,
            2,
        )
    }
}

/// Thirsting Bloodlord — {2}{B}{B} 3/3. Other Vampires you control get +1/+1.
pub fn thirsting_bloodlord() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Other Vampires you control get +1/+1.",
            StaticEffect::PumpPT {
                applies_to: each(yours(
                    R::HasCreatureType(CreatureType::Vampire)
                        .and(R::Creature)
                        .and(R::OtherThanSource),
                )),
                power: 1,
                toughness: 1,
            },
        )],
        ..creature(
            "Thirsting Bloodlord",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Vampire],
            3,
            3,
        )
    }
}

/// Scion of the Swarm — {3}{B}{B} 3/3. Flying. Gaining life: a +1/+1 counter.
pub fn scion_of_the_swarm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LifeGained, EventScope::YourControl),
            effect: counters(Selector::This, 1),
        }],
        ..creature(
            "Scion of the Swarm",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Vampire, CreatureType::Cleric],
            3,
            3,
        )
    }
}

/// Heir of the Wilds — {1}{G} 2/2. Deathtouch. Ferocious — attacks: +1/+1.
pub fn heir_of_the_wilds() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![ferocious_attack(1)],
        ..creature(
            "Heir of the Wilds",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Ornery Dilophosaur — {3}{G} 2/2. Deathtouch. Attacks beside power 4 or greater: +2/+2.
pub fn ornery_dilophosaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![ferocious_attack(2)],
        ..creature(
            "Ornery Dilophosaur",
            cost(&[generic(3), g()]),
            vec![CreatureType::Dinosaur],
            2,
            2,
        )
    }
}

/// Pride Guardian — {W} 0/3. Defender. Blocks: gain 3 life.
pub fn pride_guardian() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        triggered_abilities: vec![blocks(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(3),
        })],
        ..creature(
            "Pride Guardian",
            cost(&[w()]),
            vec![CreatureType::Cat, CreatureType::Monk],
            0,
            3,
        )
    }
}

/// Fissure Wizard — {1}{R} 2/1. ETB: you may discard a card to draw one.
pub fn fissure_wizard() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may_rummage())],
        ..creature(
            "Fissure Wizard",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Immersturm Raider — {1}{R} 2/1. ETB: you may discard a card to draw one.
pub fn immersturm_raider() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may_rummage())],
        ..creature(
            "Immersturm Raider",
            cost(&[generic(1), r()]),
            vec![CreatureType::Demon, CreatureType::Berserker],
            2,
            1,
        )
    }
}

/// Bishop of the Bloodstained — {3}{B}{B} 3/3. ETB: target opponent loses 1 life per Vampire you
/// control.
pub fn bishop_of_the_bloodstained() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::LoseLife {
            who: target_filtered(R::OpponentPlayer),
            amount: Value::CountOf(Arc::new(each(yours(R::HasCreatureType(CreatureType::Vampire))))),
        })],
        ..creature(
            "Bishop of the Bloodstained",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Vampire, CreatureType::Cleric],
            3,
            3,
        )
    }
}

/// Placid Rottentail — {G} 1/1. Vigilance. {2}{G}, exile from your graveyard, as a sorcery: two
/// +1/+1 counters on target creature.
pub fn placid_rottentail() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), g()]),
            from_graveyard: true,
            exile_self_cost: true,
            sorcery_speed: true,
            effect: counters(target_filtered(R::Creature), 2),
            ..Default::default()
        }],
        ..creature(
            "Placid Rottentail",
            cost(&[g()]),
            vec![CreatureType::Fungus, CreatureType::Rabbit],
            1,
            1,
        )
    }
}

/// Blade-Blizzard Kitsune — {2}{W} 2/2. Ninjutsu {3}{W}, double strike.
pub fn blade_blizzard_kitsune() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ninjutsu(cost(&[generic(3), w()])), Keyword::DoubleStrike],
        ..creature(
            "Blade-Blizzard Kitsune",
            cost(&[generic(2), w()]),
            vec![CreatureType::Fox, CreatureType::Ninja],
            2,
            2,
        )
    }
}

/// Sarcomite Myr — {2}{U} 2/1. {2}: flying. {2}, sacrifice: draw a card.
pub fn sarcomite_myr() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                effect: grant_eot(Selector::This, Keyword::Flying),
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                sac_cost: true,
                effect: draw(1),
                ..Default::default()
            },
        ],
        ..creature(
            "Sarcomite Myr",
            cost(&[generic(2), u()]),
            vec![CreatureType::Phyrexian, CreatureType::Myr],
            2,
            1,
        )
    }
}

/// Restless Apparition — {W/B}{W/B}{W/B} 2/2. {W/B}{W/B}{W/B}: +3/+3. Persist.
pub fn restless_apparition() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Persist],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[
                hybrid(Color::White, Color::Black),
                hybrid(Color::White, Color::Black),
                hybrid(Color::White, Color::Black),
            ]),
            effect: pump(Selector::This, Value::Const(3), 3),
            ..Default::default()
        }],
        ..creature(
            "Restless Apparition",
            cost(&[
                hybrid(Color::White, Color::Black),
                hybrid(Color::White, Color::Black),
                hybrid(Color::White, Color::Black),
            ]),
            vec![CreatureType::Spirit],
            2,
            2,
        )
    }
}

/// Ravenous Daggertooth — {2}{G} 3/2. Enrage — gain 2 life.
pub fn ravenous_daggertooth() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enrage(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Ravenous Daggertooth",
            cost(&[generic(2), g()]),
            vec![CreatureType::Dinosaur],
            3,
            2,
        )
    }
}

/// Imperial Ceratops — {4}{W} 3/5. Enrage — gain 2 life.
pub fn imperial_ceratops() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enrage(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Imperial Ceratops",
            cost(&[generic(4), w()]),
            vec![CreatureType::Dinosaur],
            3,
            5,
        )
    }
}

/// Blight Keeper — {B} 1/1. Flying. {7}{B}, {T}, sacrifice: target opponent loses 4 life and you
/// gain 4.
pub fn blight_keeper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(7), b()]),
            tap_cost: true,
            sac_cost: true,
            effect: Effect::Seq(vec![
                Effect::LoseLife {
                    who: target_filtered(R::OpponentPlayer),
                    amount: Value::Const(4),
                },
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::Const(4),
                },
            ]),
            ..Default::default()
        }],
        ..creature(
            "Blight Keeper",
            cost(&[b()]),
            vec![CreatureType::Bat, CreatureType::Imp],
            1,
            1,
        )
    }
}

/// Breakneck Berserker — {2}{R} 3/2. Haste.
pub fn breakneck_berserker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        ..creature(
            "Breakneck Berserker",
            cost(&[generic(2), r()]),
            vec![CreatureType::Dwarf, CreatureType::Berserker],
            3,
            2,
        )
    }
}

/// Gibbering Barricade — {2}{B} 2/4. Defender. {2}{B}, sacrifice a creature: gain 1 life and draw a
/// card.
pub fn gibbering_barricade() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), b()]),
            sac_other_filter: Some((R::Creature, 1)),
            sac_other_may_be_source: true,
            effect: Effect::Seq(vec![
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::ONE,
                },
                draw(1),
            ]),
            ..Default::default()
        }],
        ..creature(
            "Gibbering Barricade",
            cost(&[generic(2), b()]),
            vec![CreatureType::Nightmare, CreatureType::Wall],
            2,
            4,
        )
    }
}

/// Field Creeper — {2} 2/1.
pub fn field_creeper() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],

        ..creature(
            "Field Creeper",
            cost(&[generic(2)]),
            vec![CreatureType::Scarecrow],
            2,
            1,
        )
    }
}

/// Halo Hopper — {3} 3/2. Convoke.
pub fn halo_hopper() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Convoke],
        ..creature("Halo Hopper", cost(&[generic(3)]), vec![CreatureType::Frog], 3, 2)
    }
}

/// Liliana's Steward — {B} 1/2. {T}, sacrifice, as a sorcery: target opponent discards a card.
pub fn lilianas_steward() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_cost: true,
            sorcery_speed: true,
            effect: Effect::Discard {
                who: target_filtered(R::OpponentPlayer),
                amount: Value::ONE,
                random: false,
            },
            ..Default::default()
        }],
        ..creature("Liliana's Steward", cost(&[b()]), vec![CreatureType::Zombie], 1, 2)
    }
}

/// Eel-Hounds — {3}{G} 4/2. Trample. Attacks: another target creature you control gets +2/+2 and
/// trample.
pub fn eel_hounds() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(Effect::Seq(vec![
            pump(
                target_filtered(yours(R::Creature.and(R::OtherThanSource))),
                Value::Const(2),
                2,
            ),
            grant_eot(Selector::Target(0), Keyword::Trample),
        ]))],
        ..creature(
            "Eel-Hounds",
            cost(&[generic(3), g()]),
            vec![CreatureType::Fish, CreatureType::Dog],
            4,
            2,
        )
    }
}

/// Gilacorn — {B} 1/1. Deathtouch.
pub fn gilacorn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        ..creature("Gilacorn", cost(&[b()]), vec![CreatureType::Lizard], 1, 1)
    }
}

/// Daggerback Basilisk — {2}{G} 2/2. Deathtouch.
pub fn daggerback_basilisk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        ..creature(
            "Daggerback Basilisk",
            cost(&[generic(2), g()]),
            vec![CreatureType::Basilisk],
            2,
            2,
        )
    }
}

/// Nightshade Stinger — {B} 1/1. Flying, can't block.
pub fn nightshade_stinger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CantBlock],
        ..creature(
            "Nightshade Stinger",
            cost(&[b()]),
            vec![CreatureType::Faerie, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Hellkite Overlord — {4}{B}{R}{R}{G} 8/8. Flying, trample, haste. {R}: +1/+0. {B}{G}: regenerate.
pub fn hellkite_overlord() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample, Keyword::Haste],
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[r()]),
                effect: pump(Selector::This, Value::ONE, 0),
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[b(), g()]),
                effect: Effect::Regenerate { what: Selector::This },
                ..Default::default()
            },
        ],
        ..creature(
            "Hellkite Overlord",
            cost(&[generic(4), b(), r(), r(), g()]),
            vec![CreatureType::Dragon],
            8,
            8,
        )
    }
}

/// Deathless Angel — {4}{W}{W} 5/7. Flying. {W}{W}: target creature gains indestructible.
pub fn deathless_angel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w(), w()]),
            effect: grant_eot(target_filtered(R::Creature), Keyword::Indestructible),
            ..Default::default()
        }],
        ..creature(
            "Deathless Angel",
            cost(&[generic(4), w(), w()]),
            vec![CreatureType::Angel],
            5,
            7,
        )
    }
}

/// Kraul Foragers — {4}{G} 4/4. Undergrowth — ETB: gain 1 life per creature card in your graveyard.
pub fn kraul_foragers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::CardsInGraveyardMatching {
                who: PlayerRef::You,
                filter: R::Creature,
            },
        })],
        ..creature(
            "Kraul Foragers",
            cost(&[generic(4), g()]),
            vec![CreatureType::Insect, CreatureType::Scout],
            4,
            4,
        )
    }
}

/// Octoprophet — {3}{U} 3/3. ETB: scry 2.
pub fn octoprophet() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Scry {
            who: PlayerRef::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Octoprophet",
            cost(&[generic(3), u()]),
            vec![CreatureType::Octopus],
            3,
            3,
        )
    }
}

/// Archers' Parapet — {1}{G} 0/5. Defender. {1}{B}, {T}: each opponent loses 1 life.
pub fn archers_parapet() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            tap_cost: true,
            effect: Effect::LoseLife {
                who: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Archers' Parapet",
            cost(&[generic(1), g()]),
            vec![CreatureType::Wall],
            0,
            5,
        )
    }
}

/// Crested Herdcaller — {3}{G}{G} 3/3. Trample. ETB: a 3/3 trampling Dinosaur.
pub fn crested_herdcaller() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(mint(
            Value::ONE,
            TokenDefinition {
                keywords: vec![Keyword::Trample],
                ..token("Dinosaur", 3, 3, vec![Color::Green], vec![CreatureType::Dinosaur])
            },
        ))],
        ..creature(
            "Crested Herdcaller",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Dinosaur],
            3,
            3,
        )
    }
}

/// Sightless Ghoul — {3}{B} 2/2. Can't block. Undying.
pub fn sightless_ghoul() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock, Keyword::Undying],
        ..creature(
            "Sightless Ghoul",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Infected Defector — {4}{W} 4/3. Dies: incubate 3.
pub fn infected_defector() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::Incubate {
            who: PlayerRef::You,
            amount: Value::Const(3),
        })],
        ..creature(
            "Infected Defector",
            cost(&[generic(4), w()]),
            vec![CreatureType::Phyrexian, CreatureType::Knight],
            4,
            3,
        )
    }
}

/// Kor Blademaster — {1}{W} 1/1. Double strike. Equipped Warriors you control have double strike.
pub fn kor_blademaster() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        static_abilities: vec![static_ab(
            "Equipped Warriors you control have double strike.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(R::HasCreatureType(CreatureType::Warrior).and(R::IsEquipped))),
                keyword: Keyword::DoubleStrike,
            },
        )],
        ..creature(
            "Kor Blademaster",
            cost(&[generic(1), w()]),
            vec![CreatureType::Kor, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Niblis of the Breath — {2}{U} 2/1. Flying. {U}, {T}: you may tap or untap target creature.
pub fn niblis_of_the_breath() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            tap_cost: true,
            effect: Effect::TapOrUntap {
                what: target_filtered(R::Creature),
            },
            ..Default::default()
        }],
        ..creature(
            "Niblis of the Breath",
            cost(&[generic(2), u()]),
            vec![CreatureType::Spirit],
            2,
            1,
        )
    }
}

/// Ashenmoor Liege — {1}{B/R}{B/R}{B/R} 4/1. Other black, and other red, creatures you control get
/// +1/+1. Targeted by an opponent: they lose 4 life.
pub fn ashenmoor_liege() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            static_ab(
                "Other black creatures you control get +1/+1.",
                StaticEffect::PumpPT {
                    applies_to: each(yours(
                        R::HasColor(Color::Black).and(R::Creature).and(R::OtherThanSource),
                    )),
                    power: 1,
                    toughness: 1,
                },
            ),
            static_ab(
                "Other red creatures you control get +1/+1.",
                StaticEffect::PumpPT {
                    applies_to: each(yours(R::HasColor(Color::Red).and(R::Creature).and(R::OtherThanSource))),
                    power: 1,
                    toughness: 1,
                },
            ),
        ],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::YourPermanentTargetedByOpponent)
                .with_filter(Predicate::TriggerSourceIsSelf),
            effect: Effect::LoseLife {
                who: Selector::Player(PlayerRef::TriggerEventPlayer),
                amount: Value::Const(4),
            },
        }],
        ..creature(
            "Ashenmoor Liege",
            cost(&[
                generic(1),
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
            ]),
            vec![CreatureType::Elemental, CreatureType::Knight],
            4,
            1,
        )
    }
}

/// Sting-Slinger — {2}{R} 3/3. {1}{R}, {T}, blight 1: 2 damage to each opponent.
pub fn sting_slinger() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), r()]),
            tap_cost: true,
            blight_cost: 1,
            effect: Effect::DealDamage {
                to: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..creature(
            "Sting-Slinger",
            cost(&[generic(2), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Chainbreaker — {2} 3/3. Enters with two -1/-1 counters. {3}, {T}: remove a -1/-1 counter from
/// target creature.
pub fn chainbreaker() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        enters_with_counters: Some((CounterType::MinusOneMinusOne, Value::Const(2))),
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            tap_cost: true,
            effect: Effect::RemoveCounter {
                what: target_filtered(R::Creature),
                kind: CounterType::MinusOneMinusOne,
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature("Chainbreaker", cost(&[generic(2)]), vec![CreatureType::Scarecrow], 3, 3)
    }
}

/// Aven Sunstriker — {1}{W}{W} 1/1. Flying, double strike. Megamorph {4}{W}.
pub fn aven_sunstriker() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::DoubleStrike,
            Keyword::Megamorph(cost(&[generic(4), w()])),
        ],
        ..creature(
            "Aven Sunstriker",
            cost(&[generic(1), w(), w()]),
            vec![CreatureType::Bird, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Mayhem Patrol — {1}{R} 1/2. Menace. Attacks: target creature gets +1/+0. Blitz {1}{R}.
pub fn mayhem_patrol() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        alternative_cost: Some(blitz(cost(&[generic(1), r()]))),
        triggered_abilities: vec![on_attack(pump(target_filtered(R::Creature), Value::ONE, 0))],
        ..creature(
            "Mayhem Patrol",
            cost(&[generic(1), r()]),
            vec![CreatureType::Devil, CreatureType::Warrior],
            1,
            2,
        )
    }
}

/// Mold Folk — {1}{B} 1/1. Lifelink. {1}, sacrifice another creature or an artifact: a +1/+1
/// counter.
pub fn mold_folk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            sac_other_filter: Some((R::Creature.or(R::Artifact).and(R::OtherThanSource), 1)),
            effect: counters(Selector::This, 1),
            ..Default::default()
        }],
        ..creature(
            "Mold Folk",
            cost(&[generic(1), b()]),
            vec![CreatureType::Fungus, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Empyreal Voyager — {1}{G}{U} 2/3. Flying, trample. Combat damage to a player: that much {E}.
pub fn empyreal_voyager() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::AddEnergy(Value::TriggerEventAmount),
        }],
        ..creature(
            "Empyreal Voyager",
            cost(&[generic(1), g(), u()]),
            vec![CreatureType::Vedalken, CreatureType::Scout],
            2,
            3,
        )
    }
}
