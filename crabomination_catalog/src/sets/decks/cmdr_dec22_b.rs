//! EDHREC-ranked Commander cards no list had yet (ranks 13,000-18,000):
//! storage lands, Auras, planeswalkers and utility creatures. Tests in
//! `tests/recent_b/cmdr_dec22.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, SelectionRequirement as R, Selector,
    StaticAbility, Subtypes, TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{
    choose_one_then, chosen_one, etb, investigate, mint_treasures, on_attack, on_dies, target_any, target_filtered,
};
use crate::effect::{
    Duration, Effect, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};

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

fn vehicle(name: &'static str, mana: ManaCost, keywords: Vec<Keyword>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords,
        ..creature(name, mana, vec![], p, t)
    }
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

fn zombie() -> TokenDefinition {
    token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])
}

fn your_upkeep() -> EventSpec {
    EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl)
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter { what, kind: CounterType::PlusOnePlusOne, amount: Value::Const(n) }
}

// ── Artifacts and lands ─────────────────────────────────────────────────────

/// Secret Passage — land, enters tapped. {T}: {U} or {B}. {4}, {T}: investigate.
pub fn secret_passage() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![
            tap_for(vec![Color::Blue, Color::Black]),
            ActivatedAbility {
                mana_cost: cost(&[generic(4)]),
                tap_cost: true,
                effect: investigate(1),
                ..Default::default()
            },
        ],
        ..permanent("Secret Passage", ManaCost::default(), CardType::Land)
    }
}

/// Bottomless Vault — the black Fallen Empires storage land.
pub fn bottomless_vault() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MayChooseNotToUntap],
        static_abilities: vec![crate::sets::enters_tapped()],
        triggered_abilities: vec![TriggeredAbility {
            event: your_upkeep().with_filter(Predicate::EntityMatches { what: Selector::This, filter: R::Tapped }),
            effect: Effect::AddCounter { what: Selector::This, kind: CounterType::Storage, amount: Value::ONE },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            remove_counter_x: Some(CounterType::Storage),
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::OfColors(vec![Color::Black], Value::XFromCost),
            },
            ..Default::default()
        }],
        ..permanent("Bottomless Vault", ManaCost::default(), CardType::Land)
    }
}

/// Kjeldoran Outpost — land that enters only by sacrificing a Plains. {T}: {W}.
/// {1}{W}, {T}: a 1/1 white Soldier.
pub fn kjeldoran_outpost() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "If this land would enter, sacrifice a Plains instead. If you do, put this land onto the battlefield. If you don't, put it into its owner's graveyard.",
            StaticEffect::EntersOnlyIfPaid {
                cost: WardCost::SacrificeMatchingN(Arc::new(R::HasLandType(LandType::Plains).and(R::OtherThanSource)), 1),
                optional: false,
            },
        )],
        activated_abilities: vec![
            crate::sets::tap_add(Color::White),
            ActivatedAbility {
                mana_cost: cost(&[generic(1), w()]),
                tap_cost: true,
                effect: mint(Value::ONE, token("Soldier", 1, 1, vec![Color::White], vec![CreatureType::Soldier])),
                ..Default::default()
            },
        ],
        ..permanent("Kjeldoran Outpost", ManaCost::default(), CardType::Land)
    }
}

/// Pyramid of the Pantheon — {1}. {2}, {T}: one mana of any color and a brick
/// counter. {T}: three of one color, with three or more brick counters.
pub fn pyramid_of_the_pantheon() -> CardDefinition {
    let mana = |n: i32| Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::Const(n)) };
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                tap_cost: true,
                effect: Effect::Seq(vec![
                    mana(1),
                    Effect::AddCounter { what: Selector::This, kind: CounterType::Brick, amount: Value::ONE },
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                condition: Some(Predicate::SourceHasCountersAtLeast { counter: CounterType::Brick, n: 3 }),
                effect: mana(3),
                ..Default::default()
            },
        ],
        ..permanent("Pyramid of the Pantheon", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Savai Crystal — {3}. {T}: {R}, {W}, or {B}. Cycling {2}.
pub fn savai_crystal() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        activated_abilities: vec![tap_for(vec![Color::Red, Color::White, Color::Black])],
        ..permanent("Savai Crystal", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Wanderer's Twig — {1}. {1}, sacrifice: a basic land to hand.
pub fn wanderers_twig() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            sac_cost: true,
            effect: Effect::Search { who: PlayerRef::You, filter: R::IsBasicLand, to: ZoneDest::Hand(PlayerRef::You) },
            ..Default::default()
        }],
        ..permanent("Wanderer's Twig", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Scepter of Dominance — {1}{W}{W}. {W}, {T}: tap target permanent.
pub fn scepter_of_dominance() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w()]),
            tap_cost: true,
            effect: Effect::Tap { what: target_filtered(R::Permanent) },
            ..Default::default()
        }],
        ..permanent("Scepter of Dominance", cost(&[generic(1), w(), w()]), CardType::Artifact)
    }
}

/// Scroll of the Masters — {2}. Noncreature casts add a lore counter. {3}, {T}:
/// target creature you control gets +1/+1 per lore counter.
pub fn scroll_of_the_masters() -> CardDefinition {
    let lore = || Value::CountersOn { what: Arc::new(Selector::This), kind: CounterType::Lore };
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: Effect::AddCounter { what: Selector::This, kind: CounterType::Lore, amount: Value::ONE },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            tap_cost: true,
            effect: Effect::PumpPT {
                what: target_filtered(yours(R::Creature)),
                power: lore(),
                toughness: lore(),
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..permanent("Scroll of the Masters", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Galadhrim Bow — {2}{G} Equipment with flash, equip {2}: +1/+2 and reach. ETB:
/// attach it to target creature you control and untap that creature.
pub fn galadhrim_bow() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Flash, Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus {
            power: 1,
            toughness: 2,
            keywords: vec![Keyword::Reach],
            ..Default::default()
        }),
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Attach { what: Selector::This, to: target_filtered(yours(R::Creature)) },
            Effect::Untap { what: Selector::Target(0), up_to: None },
        ]))],
        ..permanent("Galadhrim Bow", cost(&[generic(2), g()]), CardType::Artifact)
    }
}

/// Aradara Express — {5} 8/6 menace Vehicle, crew 4.
pub fn aradara_express() -> CardDefinition {
    vehicle("Aradara Express", cost(&[generic(5)]), vec![Keyword::Menace, Keyword::Crew(4)], 8, 6)
}

/// Demolition Stomper — {6} 10/7 Vehicle, crew 5. Power 2 or less can't block it.
pub fn demolition_stomper() -> CardDefinition {
    vehicle(
        "Demolition Stomper",
        cost(&[generic(6)]),
        vec![Keyword::CantBeBlockedByPowerAtMost(2), Keyword::Crew(5)],
        10,
        7,
    )
}

/// Hivestone — {2}. Creatures you control are Slivers as well.
pub fn hivestone() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Creatures you control are Slivers in addition to their other creature types.",
            StaticEffect::AddCreatureTypeToMatching { applies_to: each(yours(R::Creature)), creature_type: CreatureType::Sliver },
        )],
        ..permanent("Hivestone", cost(&[generic(2)]), CardType::Artifact)
    }
}

// ── Sorceries and instants ──────────────────────────────────────────────────

/// Gisa's Bidding — {2}{B}{B} sorcery, madness {2}{B}: two 2/2 Zombies.
pub fn gisas_bidding() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Madness(cost(&[generic(2), b()]))],
        ..card("Gisa's Bidding", cost(&[generic(2), b(), b()]), CardType::Sorcery, mint(Value::Const(2), zombie()))
    }
}

/// Empty the Pits — {X}{X}{B}{B}{B}{B} instant, delve: X tapped 2/2 Zombies.
pub fn empty_the_pits() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Delve],
        ..card(
            "Empty the Pits",
            cost(&[x(), x(), b(), b(), b(), b()]),
            CardType::Instant,
            mint(Value::XFromCost, TokenDefinition { tapped: true, ..zombie() }),
        )
    }
}

/// Hive Stirrings — {2}{W} sorcery: two 1/1 colorless Slivers.
pub fn hive_stirrings() -> CardDefinition {
    card(
        "Hive Stirrings",
        cost(&[generic(2), w()]),
        CardType::Sorcery,
        mint(Value::Const(2), token("Sliver", 1, 1, vec![], vec![CreatureType::Sliver])),
    )
}

/// Change the Equation — {1}{U} instant. Counter a spell of mana value 2 or
/// less, or a red or green one of 6 or less.
pub fn change_the_equation() -> CardDefinition {
    let counter = |f: R| Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack.and(f)) };
    card(
        "Change the Equation",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            counter(R::ManaValueAtMost(2)),
            counter(R::HasColor(Color::Red).or(R::HasColor(Color::Green)).and(R::ManaValueAtMost(6))),
        ]),
    )
}

/// Trap Essence — {G}{U}{R} instant. Counter target creature spell; two +1/+1
/// counters on up to one target creature.
pub fn trap_essence() -> CardDefinition {
    card(
        "Trap Essence",
        cost(&[g(), u(), r()]),
        CardType::Instant,
        Effect::OptionalTargets {
            min: 1,
            body: Box::new(Effect::Seq(vec![
                Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack.and(R::Creature)) },
                counters(Selector::TargetFiltered { slot: 1, filter: R::Creature }, 2),
            ])),
        },
    )
}

/// Silent Departure — {U} sorcery, flashback {4}{U}: bounce target creature.
pub fn silent_departure() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(4), u()]))],
        ..card(
            "Silent Departure",
            cost(&[u()]),
            CardType::Sorcery,
            Effect::Move { what: target_filtered(R::Creature), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        )
    }
}

/// Divest — {B} sorcery. Take an artifact or creature card from target player's
/// hand.
pub fn divest() -> CardDefinition {
    card(
        "Divest",
        cost(&[b()]),
        CardType::Sorcery,
        Effect::DiscardChosen {
            from: target_filtered(R::Player),
            count: Value::ONE,
            filter: R::Artifact.or(R::Creature),
        },
    )
}

/// Heartless Pillage — {2}{B} sorcery. Target opponent discards two. Raid — a
/// Treasure.
pub fn heartless_pillage() -> CardDefinition {
    card(
        "Heartless Pillage",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Discard { who: target_filtered(R::OpponentPlayer), amount: Value::Const(2), random: false },
            Effect::If {
                cond: Predicate::PlayerAttackedThisTurn { who: PlayerRef::You },
                then: Box::new(mint_treasures(1)),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Minions' Murmurs — {2}{B}{B} sorcery. Draw X and lose X life, X the creatures
/// you control.
pub fn minions_murmurs() -> CardDefinition {
    let count = || Value::CountOf(Arc::new(each(yours(R::Creature))));
    card(
        "Minions' Murmurs",
        cost(&[generic(2), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Draw { who: Selector::You, amount: count() },
            Effect::LoseLife { who: Selector::You, amount: count() },
        ]),
    )
}

/// Taigam's Scheming — {1}{U} sorcery: surveil 5.
pub fn taigams_scheming() -> CardDefinition {
    card(
        "Taigam's Scheming",
        cost(&[generic(1), u()]),
        CardType::Sorcery,
        Effect::Surveil { who: PlayerRef::You, amount: Value::Const(5) },
    )
}

/// Chilling Trap — {U} instant. Target creature gets -4/-0; draw a card if you
/// control a Wizard.
pub fn chilling_trap() -> CardDefinition {
    card(
        "Chilling Trap",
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

/// Feed the Serpent — {2}{B}{B} instant: exile target creature or planeswalker.
pub fn feed_the_serpent() -> CardDefinition {
    card(
        "Feed the Serpent",
        cost(&[generic(2), b(), b()]),
        CardType::Instant,
        Effect::Exile { what: target_filtered(R::Creature.or(R::Planeswalker)) },
    )
}

/// Without Weakness — {1}{B} instant, cycling {2}: target creature you control
/// gains indestructible.
pub fn without_weakness() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Without Weakness",
            cost(&[generic(1), b()]),
            CardType::Instant,
            grant_eot(target_filtered(yours(R::Creature)), Keyword::Indestructible),
        )
    }
}

/// Wander in Death — {2}{B} sorcery, cycling {2}: up to two target creature
/// cards from your graveyard to hand.
pub fn wander_in_death() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Wander in Death",
            cost(&[generic(2), b()]),
            CardType::Sorcery,
            Effect::ApplyToTargets {
                max_targets: 2,
                min_targets: 0,
                filter: R::Creature.from_your_graveyard(),
                effect: Box::new(Effect::Move { what: Selector::Target(0), to: ZoneDest::Hand(PlayerRef::You) }),
            },
        )
    }
}

/// Call In a Professional — {2}{R} instant. No life gain and no damage
/// prevention this turn; 3 damage to any target.
pub fn call_in_a_professional() -> CardDefinition {
    card(
        "Call In a Professional",
        cost(&[generic(2), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::LifeGainLockThisTurn { who: Selector::Player(PlayerRef::EachPlayer) },
            Effect::DamageCantBePreventedThisTurn,
            Effect::DealDamage { to: target_any(), amount: Value::Const(3) },
        ]),
    )
}

/// Improvised Weaponry — {2}{R} sorcery: 2 damage to any target and a Treasure.
pub fn improvised_weaponry() -> CardDefinition {
    card(
        "Improvised Weaponry",
        cost(&[generic(2), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![Effect::DealDamage { to: target_any(), amount: Value::Const(2) }, mint_treasures(1)]),
    )
}

/// Assert Perfection — {1}{G} sorcery. Target creature you control gets +1/+0,
/// then hits up to one target creature an opponent controls for its power.
pub fn assert_perfection() -> CardDefinition {
    card(
        "Assert Perfection",
        cost(&[generic(1), g()]),
        CardType::Sorcery,
        Effect::OptionalTargets {
            min: 1,
            body: Box::new(Effect::Seq(vec![
                pump(target_filtered(yours(R::Creature)), Value::ONE, 0),
                Effect::DealDamageEqualToPower {
                    source: Selector::Target(0),
                    target: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByOpponent) },
                },
            ])),
        },
    )
}

/// Double Cleave — {1}{R/W} instant: target creature gains double strike.
pub fn double_cleave() -> CardDefinition {
    card(
        "Double Cleave",
        cost(&[generic(1), hybrid(Color::Red, Color::White)]),
        CardType::Instant,
        grant_eot(target_filtered(R::Creature), Keyword::DoubleStrike),
    )
}

/// Stave Off — {W} instant: target creature gains protection from the color of
/// your choice.
pub fn stave_off() -> CardDefinition {
    card(
        "Stave Off",
        cost(&[w()]),
        CardType::Instant,
        Effect::GrantProtectionFromChosenColor {
            what: target_filtered(R::Creature),
            duration: Duration::EndOfTurn,
        },
    )
}

/// Momo's Heist — {2}{R} sorcery. Steal target artifact, untap it, haste; it is
/// sacrificed at the next end step.
pub fn momos_heist() -> CardDefinition {
    card(
        "Momo's Heist",
        cost(&[generic(2), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::GainControl { what: target_filtered(R::Artifact), to: None, duration: Duration::Permanent },
            Effect::Untap { what: Selector::Target(0), up_to: None },
            Effect::GrantKeyword {
                what: Selector::Target(0),
                keyword: Keyword::Haste,
                duration: Duration::Permanent,
            },
            Effect::SacrificeAtNextEndStep { what: Selector::Target(0) },
        ]),
    )
}

/// You Meet in a Tavern — {2}{G}{G} sorcery. Any number of creature cards from
/// your top five to hand, or your creatures get +2/+2.
pub fn you_meet_in_a_tavern() -> CardDefinition {
    card(
        "You Meet in a Tavern",
        cost(&[generic(2), g(), g()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(5),
                pick_filter: Some(R::Creature),
                take: Some(Value::Const(5)),
                optional: true,
                rest_bottom_random: true,
                ..Default::default()
            })),
            pump(each(yours(R::Creature)), Value::Const(2), 2),
        ]),
    )
}

// ── Enchantments ────────────────────────────────────────────────────────────

/// Into the Wilds — {3}{G}. Your upkeep: look at your top card; a land may go
/// onto the battlefield.
pub fn into_the_wilds() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: your_upkeep(),
            effect: Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::ONE,
                pick_filter: Some(R::Land),
                optional: true,
                to_battlefield: true,
                rest_on_top: true,
                ..Default::default()
            })),
        }],
        ..permanent("Into the Wilds", cost(&[generic(3), g()]), CardType::Enchantment)
    }
}

/// Demotion — {W} Aura: enchanted creature can't block and its activated
/// abilities can't be activated.
pub fn demotion() -> CardDefinition {
    aura(
        "Demotion",
        cost(&[w()]),
        R::Creature,
        EquipBonus { keywords: vec![Keyword::CantBlock, Keyword::CantActivateAbilities], ..Default::default() },
    )
}

/// Cartouche of Zeal — {R} Aura Cartouche on your creature: +1/+1 and haste.
/// ETB: target creature can't block this turn.
pub fn cartouche_of_zeal() -> CardDefinition {
    let mut c = aura(
        "Cartouche of Zeal",
        cost(&[r()]),
        yours(R::Creature),
        EquipBonus { power: 1, toughness: 1, keywords: vec![Keyword::Haste], ..Default::default() },
    );
    c.subtypes.enchantment_subtypes.push(EnchantmentSubtype::Cartouche);
    c.triggered_abilities = vec![etb(grant_eot(target_filtered(R::Creature), Keyword::CantBlock))];
    c
}

// ── Creatures ───────────────────────────────────────────────────────────────

/// Vampire Scrivener — {4}{B} 2/2 flying. Gaining or losing life during your
/// turn puts a +1/+1 counter on it.
pub fn vampire_scrivener() -> CardDefinition {
    let on = |kind| TriggeredAbility {
        event: EventSpec::new(kind, EventScope::YourControl).with_filter(Predicate::IsTurnOf(PlayerRef::You)),
        effect: counters(Selector::This, 1),
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on(EventKind::LifeGained), on(EventKind::LifeLost)],
        ..creature(
            "Vampire Scrivener",
            cost(&[generic(4), b()]),
            vec![CreatureType::Vampire, CreatureType::Warlock],
            2,
            2,
        )
    }
}

/// Pale Bears — {2}{G} 2/2 islandwalk.
pub fn pale_bears() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Island)],
        ..creature("Pale Bears", cost(&[generic(2), g()]), vec![CreatureType::Bear], 2, 2)
    }
}

/// Golden Bear — {3}{G} 4/3.
pub fn golden_bear() -> CardDefinition {
    creature("Golden Bear", cost(&[generic(3), g()]), vec![CreatureType::Bear], 4, 3)
}

/// Emancipation Angel — {1}{W}{W} 3/3 flying. ETB: return a permanent you
/// control to its owner's hand.
pub fn emancipation_angel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(choose_one_then(
            each(yours(R::Permanent)),
            PlayerRef::You,
            Effect::Move { what: chosen_one(), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        ))],
        ..creature("Emancipation Angel", cost(&[generic(1), w(), w()]), vec![CreatureType::Angel], 3, 3)
    }
}

/// Darkheart Sliver — {B}{G} 2/2. All Slivers have "Sacrifice this permanent:
/// You gain 3 life."
pub fn darkheart_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "All Slivers have \"Sacrifice this permanent: You gain 3 life.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(sliver()),
                condition: None,
                ability: ActivatedAbility {
                    sac_cost: true,
                    effect: Effect::GainLife { who: Selector::You, amount: Value::Const(3) },
                    ..Default::default()
                },
            },
        )],
        ..creature("Darkheart Sliver", cost(&[b(), g()]), vec![CreatureType::Sliver], 2, 2)
    }
}

/// Resplendent Mentor — {4}{W} 2/2. White creatures you control have "{T}: You
/// gain 1 life."
pub fn resplendent_mentor() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "White creatures you control have \"{T}: You gain 1 life.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(yours(R::Creature.and(R::HasColor(Color::White)))),
                condition: None,
                ability: ActivatedAbility {
                    tap_cost: true,
                    effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
                    ..Default::default()
                },
            },
        )],
        ..creature(
            "Resplendent Mentor",
            cost(&[generic(4), w()]),
            vec![CreatureType::Kithkin, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Sanguine Spy — {2}{B} 2/3 menace, lifelink. {1}, sacrifice another creature:
/// surveil 1. Your end step, with five or more mana values in your graveyard:
/// you may pay 2 life to draw.
pub fn sanguine_spy() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Lifelink],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            sac_other_filter: Some((R::Creature, 1)),
            effect: Effect::Surveil { who: PlayerRef::You, amount: Value::ONE },
            ..Default::default()
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl).with_filter(
                Predicate::ValueAtLeast(Value::DistinctManaValuesInGraveyard(PlayerRef::You), Value::Const(5)),
            ),
            effect: Effect::MayPayLife {
                description: "Pay 2 life to draw a card?".into(),
                amount: Value::Const(2),
                body: Box::new(draw(1)),
                else_: None,
            },
        }],
        ..creature(
            "Sanguine Spy",
            cost(&[generic(2), b()]),
            vec![CreatureType::Vampire, CreatureType::Rogue],
            2,
            3,
        )
    }
}

/// Tyrant of Kher Ridges — {4}{R}{R} 4/5 flying. ETB: 4 damage to any target.
/// {R}: +1/+0.
pub fn tyrant_of_kher_ridges() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::DealDamage { to: target_any(), amount: Value::Const(4) })],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r()]),
            effect: pump(Selector::This, Value::ONE, 0),
            ..Default::default()
        }],
        ..creature("Tyrant of Kher Ridges", cost(&[generic(4), r(), r()]), vec![CreatureType::Dragon], 4, 5)
    }
}

/// Lys Alana Informant — {1}{G} 3/1. Enters or dies: surveil 1.
pub fn lys_alana_informant() -> CardDefinition {
    let look = || Effect::Surveil { who: PlayerRef::You, amount: Value::ONE };
    CardDefinition {
        triggered_abilities: vec![etb(look()), on_dies(look())],
        ..creature("Lys Alana Informant", cost(&[generic(1), g()]), vec![CreatureType::Elf, CreatureType::Scout], 3, 1)
    }
}

/// Gangly Stompling — {2}{R/G} 4/2 changeling, trample.
pub fn gangly_stompling() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Changeling, Keyword::Trample],
        ..creature(
            "Gangly Stompling",
            cost(&[generic(2), hybrid(Color::Red, Color::Green)]),
            vec![CreatureType::Shapeshifter],
            4,
            2,
        )
    }
}

/// Goblin Picker — {1}{R} 2/2. {R}, {T}, discard a card: draw a card.
pub fn goblin_picker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r()]),
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            effect: draw(1),
            ..Default::default()
        }],
        ..creature("Goblin Picker", cost(&[generic(1), r()]), vec![CreatureType::Goblin], 2, 2)
    }
}

/// Greenseeker — {G} 1/1. {G}, {T}, discard a card: a basic land to hand.
pub fn greenseeker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[g()]),
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            effect: Effect::Search { who: PlayerRef::You, filter: R::IsBasicLand, to: ZoneDest::Hand(PlayerRef::You) },
            ..Default::default()
        }],
        ..creature("Greenseeker", cost(&[g()]), vec![CreatureType::Elf, CreatureType::Spellshaper], 1, 1)
    }
}

/// Olivia's Dragoon — {1}{B} 2/2. Discard a card: flying until end of turn.
pub fn olivias_dragoon() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            effect: grant_eot(Selector::This, Keyword::Flying),
            ..Default::default()
        }],
        ..creature(
            "Olivia's Dragoon",
            cost(&[generic(1), b()]),
            vec![CreatureType::Vampire, CreatureType::Berserker],
            2,
            2,
        )
    }
}

/// Dross Hopper — {1}{B} 2/1. Sacrifice a creature: flying until end of turn.
pub fn dross_hopper() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            sac_other_may_be_source: true,
            effect: grant_eot(Selector::This, Keyword::Flying),
            ..Default::default()
        }],
        ..creature(
            "Dross Hopper",
            cost(&[generic(1), b()]),
            vec![CreatureType::Phyrexian, CreatureType::Insect, CreatureType::Horror],
            2,
            1,
        )
    }
}

/// Dutiful Attendant — {2}{B} 1/2. Dies: return another target creature card
/// from your graveyard to your hand.
pub fn dutiful_attendant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::Move {
            what: target_filtered(R::Creature.and(R::OtherThanSource).from_your_graveyard()),
            to: ZoneDest::Hand(PlayerRef::You),
        })],
        ..creature(
            "Dutiful Attendant",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            1,
            2,
        )
    }
}

/// Kolaghan Warmonger — {2}{R} 3/2 haste. Attacks: a Dragon card from your top
/// six to hand.
pub fn kolaghan_warmonger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![on_attack(Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(6),
            pick_filter: Some(R::HasCreatureType(CreatureType::Dragon)),
            optional: true,
            rest_bottom_random: true,
            ..Default::default()
        })))],
        ..creature(
            "Kolaghan Warmonger",
            cost(&[generic(2), r()]),
            vec![CreatureType::Ogre, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Portcullis Vine — {G} 0/3 defender. {2}, {T}, sacrifice a creature with
/// defender: draw a card.
pub fn portcullis_vine() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            tap_cost: true,
            sac_other_filter: Some((R::Creature.and(R::HasKeyword(Keyword::Defender)), 1)),
            sac_other_may_be_source: true,
            effect: draw(1),
            ..Default::default()
        }],
        ..creature("Portcullis Vine", cost(&[g()]), vec![CreatureType::Plant, CreatureType::Wall], 0, 3)
    }
}

/// Inkfathom Infiltrator — {U/B}{U/B} 2/1 that can't block and can't be blocked.
pub fn inkfathom_infiltrator() -> CardDefinition {
    let ub = || hybrid(Color::Blue, Color::Black);
    CardDefinition {
        keywords: vec![Keyword::CantBlock, Keyword::Unblockable],
        ..creature("Inkfathom Infiltrator", cost(&[ub(), ub()]), vec![CreatureType::Merfolk, CreatureType::Rogue], 2, 1)
    }
}

/// Black Dragon — {5}{B}{B} 4/4 flying. ETB: target creature an opponent
/// controls gets -3/-3.
pub fn black_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(pump(
            target_filtered(R::Creature.and(R::ControlledByOpponent)),
            Value::Const(-3),
            -3,
        ))],
        ..creature("Black Dragon", cost(&[generic(5), b(), b()]), vec![CreatureType::Dragon], 4, 4)
    }
}

/// Lockjaw Snapper — {4} 2/2 wither artifact creature. Dies: a -1/-1 counter on
/// each creature with a -1/-1 counter.
pub fn lockjaw_snapper() -> CardDefinition {
    let mut c = CardDefinition {
        keywords: vec![Keyword::Wither],
        triggered_abilities: vec![on_dies(Effect::AddCounter {
            what: each(R::Creature.and(R::WithCounter(CounterType::MinusOneMinusOne))),
            kind: CounterType::MinusOneMinusOne,
            amount: Value::ONE,
        })],
        ..creature("Lockjaw Snapper", cost(&[generic(4)]), vec![CreatureType::Scarecrow], 2, 2)
    };
    c.card_types.insert(0, CardType::Artifact);
    c
}

/// Tome Raider — {2}{U} 1/1 flying. ETB: draw a card.
pub fn tome_raider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(draw(1))],
        ..creature("Tome Raider", cost(&[generic(2), u()]), vec![CreatureType::Faerie], 1, 1)
    }
}

/// Deathbloom Thallid — {2}{B} 3/2. Dies: a 1/1 green Saproling.
pub fn deathbloom_thallid() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(mint(
            Value::ONE,
            token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling]),
        ))],
        ..creature("Deathbloom Thallid", cost(&[generic(2), b()]), vec![CreatureType::Fungus], 3, 2)
    }
}

/// Papercraft Decoy — {2} 2/1 artifact creature. Leaves: you may pay {2} to draw.
pub fn papercraft_decoy() -> CardDefinition {
    let mut c = CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
            effect: Effect::MayPay {
                description: "Pay {2} to draw a card?".into(),
                mana_cost: cost(&[generic(2)]),
                body: Box::new(draw(1)),
                else_: None,
            },
        }],
        ..creature("Papercraft Decoy", cost(&[generic(2)]), vec![CreatureType::Frog], 2, 1)
    };
    c.card_types.insert(0, CardType::Artifact);
    c
}

/// Caterwauling Boggart — {3}{R} 2/2. Your Goblins and Elementals have menace.
pub fn caterwauling_boggart() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Goblins you control and Elementals you control have menace.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(
                    R::HasCreatureType(CreatureType::Goblin).or(R::HasCreatureType(CreatureType::Elemental)),
                )),
                keyword: Keyword::Menace,
            },
        )],
        ..creature(
            "Caterwauling Boggart",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Shadowborn Demon — {3}{B}{B} 5/6 flying. ETB: destroy target non-Demon
/// creature. Your upkeep with fewer than six creature cards in your graveyard:
/// sacrifice a creature.
pub fn shadowborn_demon() -> CardDefinition {
    let bodies = Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: R::Creature };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(Effect::Destroy {
                what: target_filtered(R::Creature.and(R::HasCreatureType(CreatureType::Demon).negate())),
            }),
            TriggeredAbility {
                event: your_upkeep()
                    .with_filter(Predicate::Not(Box::new(Predicate::ValueAtLeast(bodies, Value::Const(6))))),
                effect: Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: R::Creature },
            },
        ],
        ..creature("Shadowborn Demon", cost(&[generic(3), b(), b()]), vec![CreatureType::Demon], 5, 6)
    }
}

/// Ramunap Hydra — {3}{G} 3/3 reach, vigilance, trample. +1/+1 with a Desert on
/// your side, +1/+1 with one in your graveyard.
pub fn ramunap_hydra() -> CardDefinition {
    let desert = || R::HasLandType(LandType::Desert);
    let bigger = |description, condition| {
        static_ab(
            description,
            StaticEffect::WhileCondition {
                condition,
                inner: Box::new(StaticEffect::PumpPT { applies_to: Selector::This, power: 1, toughness: 1 }),
            },
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Vigilance, Keyword::Trample],
        static_abilities: vec![
            bigger(
                "This creature gets +1/+1 as long as you control a Desert.",
                Predicate::SelectorExists(each(yours(desert()))),
            ),
            bigger(
                "This creature gets +1/+1 as long as there is a Desert card in your graveyard.",
                Predicate::ValueAtLeast(
                    Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: desert() },
                    Value::ONE,
                ),
            ),
        ],
        ..creature("Ramunap Hydra", cost(&[generic(3), g()]), vec![CreatureType::Snake, CreatureType::Hydra], 3, 3)
    }
}

/// Sludge Titan — {4}{B/G}{B/G} 6/6 trample. Enters or attacks: mill five, then
/// a creature card and/or a land card from among them to hand.
pub fn sludge_titan() -> CardDefinition {
    let bg = || hybrid(Color::Black, Color::Green);
    let pick = |filter| Effect::MoveChosen {
        from: Selector::MatchingAmong { inner: Arc::new(Selector::LastMoved), filter: R::InYourGraveyard.or(R::InExile) },
        filter: Some(filter),
        count: Value::ONE,
        up_to: true,
        to: ZoneDest::Hand(PlayerRef::You),
    };
    let dig = || {
        Effect::Seq(vec![
            Effect::Mill { who: Selector::You, amount: Value::Const(5) },
            pick(R::Creature),
            pick(R::Land),
        ])
    };
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(dig()), on_attack(dig())],
        ..creature(
            "Sludge Titan",
            cost(&[generic(4), bg(), bg()]),
            vec![CreatureType::Zombie, CreatureType::Giant],
            6,
            6,
        )
    }
}
