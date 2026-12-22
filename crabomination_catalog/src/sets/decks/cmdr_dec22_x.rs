//! EDHREC-ranked Commander cards no list had yet (ranks 26,180-27,690).
//! Tests in `tests/recent_b/cmdr_dec22_x.rs`.

use std::sync::Arc;

use crate::card::{ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, ConditionalEquipBonus, CounterType, CreatureType, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, MayPlayDuration, PlaneswalkerSubtype, SelectionRequirement as R, Selector, StaticAbility, Subtypes, TokenDefinition, TriggeredAbility};
use crate::effect::shortcut::{target_filtered, target_any, on_target_opponent, evoke, etb, intervening_if, on_attack, raid_value, on_dies, enrage, blocks, etb_loot, flurry, unearth, werewolf_day_transform, werewolf_night_transform, afflict, exploit, bolster, fabricate};
use crate::effect::{Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, phyrexian, r, u, w};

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

fn opposing(f: R) -> Selector {
    target_filtered(f.and(R::ControlledByOpponent))
}

fn enters_with(counter: CounterType, n: Value) -> Option<(CounterType, Value)> {
    Some((counter, n))
}

fn ab(description: &'static str, effect: StaticEffect) -> Vec<StaticAbility> {
    vec![static_ab(description, effect)]
}

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

fn may_pay(description: &str, mana_cost: ManaCost, body: Effect) -> Effect {
    Effect::MayPay { description: description.into(), mana_cost, body: Box::new(body), else_: None }
}

fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
}

fn instant_or_sorcery() -> R {
    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))
}

fn deals_damage(kind: EventKind, effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(kind, EventScope::SelfSource), effect }
}

fn from_graveyard(kind: EventKind, cond: Predicate, effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(kind, EventScope::FromYourGraveyard).with_filter(cond), effect }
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

fn opponents_discard() -> Effect {
    Effect::Discard { who: opponents(), amount: Value::ONE, random: false }
}

fn powerstone() -> Effect {
    mint(Value::ONE, TokenDefinition { tapped: true, ..crabomination_base::tokens::powerstone_token() })
}

fn put_into_graveyard(effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(EventKind::PermanentDied, EventScope::SelfSource), effect }
}

fn grows_if(description: &'static str, condition: Predicate, power: i32, toughness: i32) -> StaticAbility {
    static_ab(description, StaticEffect::PumpSelfIf { condition, power, toughness, keywords: vec![] })
}

fn library_or_graveyard(name: &'static str) -> Effect {
    crate::sets::search_library_and_or_graveyard(R::HasName(name.into()))
}

fn host_tapped(effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(EventKind::Tapped, EventScope::EnchantedBySource), effect }
}

fn host_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(enchanted()))
}

fn tap(effect: Effect) -> ActivatedAbility {
    ActivatedAbility { tap_cost: true, effect, ..Default::default() }
}

fn controls(f: R) -> Predicate {
    Predicate::SelectorExists(each(yours(f)))
}

fn pay_energy(amount: u32, prompt: &str, then: Effect) -> Effect {
    may(prompt, Effect::PayEnergy { amount, then: Box::new(then) })
}

/// "Kinship — At the beginning of your upkeep, you may look at the top card of your library. If it shares a
/// creature type with this creature, you may reveal it. If you do, …"
fn kinship(body: Effect) -> TriggeredAbility {
    step(
        TurnStep::Upkeep,
        EventScope::YourControl,
        when(
            Predicate::EntityMatches {
                what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::ONE },
                filter: R::SharesCreatureTypeWithSource,
            },
            may(
                "Reveal the top card of your library?",
                Effect::Seq(vec![Effect::RevealTopOfLibrary { who: PlayerRef::You }, body]),
            ),
        ),
    )
}

fn one_of_top_two(rest_to_graveyard: bool) -> Effect {
    Effect::LookPickToHand(Box::new(LookPick {
        who: PlayerRef::You,
        count: Value::Const(2),
        rest_to_graveyard,
        ..Default::default()
    }))
}

fn sorcery_transform(mana: ManaCost) -> ActivatedAbility {
    ActivatedAbility { sorcery_speed: true, ..act(mana, Effect::Transform { what: Selector::This }) }
}

fn zombies(n: i32) -> Effect {
    mint(Value::Const(n), token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie]))
}

/// Wandering Graybeard — {3}{W}{W} 4/4. Kinship — gain 4 life.
pub fn wandering_graybeard() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![kinship(gain(4))],
        ..creature("Wandering Graybeard", cost(&[generic(3), w(), w()]), vec![CreatureType::Giant, CreatureType::Wizard], 4, 4)
    }
}

/// Mudbutton Clanger — {R} 1/1. Kinship — +1/+1 this turn.
pub fn mudbutton_clanger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![kinship(pump(Selector::This, 1, 1))],
        ..creature("Mudbutton Clanger", cost(&[r()]), vec![CreatureType::Goblin, CreatureType::Warrior], 1, 1)
    }
}

/// Ink Dissolver — {1}{U} 2/1. Kinship — each opponent mills three.
pub fn ink_dissolver() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![kinship(Effect::Mill { who: opponents(), amount: Value::Const(3) })],
        ..creature("Ink Dissolver", cost(&[generic(1), u()]), vec![CreatureType::Merfolk, CreatureType::Wizard], 2, 1)
    }
}

/// Waterspout Weavers — {3}{U}{U} 3/3. Kinship — your creatures gain flying.
pub fn waterspout_weavers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![kinship(grant_eot(each(yours(R::Creature)), Keyword::Flying))],
        ..creature("Waterspout Weavers", cost(&[generic(3), u(), u()]), vec![CreatureType::Merfolk, CreatureType::Wizard], 3, 3)
    }
}

/// Drogskol Shieldmate — {2}{W} 2/3 flash. ETB: your other creatures get +0/+1.
pub fn drogskol_shieldmate() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(pump(each(yours(R::Creature.and(R::OtherThanSource))), 0, 1))],
        ..creature("Drogskol Shieldmate", cost(&[generic(2), w()]), vec![CreatureType::Spirit, CreatureType::Soldier], 2, 3)
    }
}

/// Goldmeadow Lookout — {3}{W} 2/2. {W}, {T}, discard a card: a 1/1 Goldmeadow Harrier with "{W}, {T}: Tap target creature."
pub fn goldmeadow_lookout() -> CardDefinition {
    let taxed = |ability| ActivatedAbility { mana_cost: cost(&[w()]), ..ability };
    let harrier = TokenDefinition {
        activated_abilities: vec![taxed(tap(Effect::Tap { what: target_filtered(R::Creature) }))],
        ..token(
            "Goldmeadow Harrier",
            1,
            1,
            vec![Color::White],
            vec![CreatureType::Kithkin, CreatureType::Soldier],
        )
    };
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            ..taxed(tap(mint(Value::ONE, harrier)))
        }],
        ..creature("Goldmeadow Lookout", cost(&[generic(3), w()]), vec![CreatureType::Kithkin, CreatureType::Spellshaper], 2, 2)
    }
}

/// Identity Crisis — {2}{W}{W}{B}{B} sorcery. Exile target player's hand and graveyard.
pub fn identity_crisis() -> CardDefinition {
    card(
        "Identity Crisis",
        cost(&[generic(2), w(), w(), b(), b()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::Seq(vec![
                Effect::ExileHand { who: PlayerRef::Target(0) },
                Effect::ExilePlayerGraveyard { who: PlayerRef::Target(0), filter: None },
            ])),
        },
    )
}

/// Infernal Pet — {2}{B} 2/2. Your second spell each turn: a +1/+1 counter and flying this turn.
pub fn infernal_pet() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![flurry(Effect::Seq(vec![
            counters(Selector::This, 1),
            grant_eot(Selector::This, Keyword::Flying),
        ]))],
        ..creature("Infernal Pet", cost(&[generic(2), b()]), vec![CreatureType::Imp], 2, 2)
    }
}

/// Powerstone Engineer — {1}{W} 2/1. Dies: a tapped Powerstone.
pub fn powerstone_engineer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(powerstone())],
        ..creature("Powerstone Engineer", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Artificer], 2, 1)
    }
}

/// Koilos Roc — {4}{U} 3/3 flash flier. ETB: a tapped Powerstone.
pub fn koilos_roc() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![etb(powerstone())],
        ..creature("Koilos Roc", cost(&[generic(4), u()]), vec![CreatureType::Bird], 3, 3)
    }
}

/// Voracious Vampire — {2}{B} 2/2 menace. ETB: your Vampire gets +1/+1 and menace.
pub fn voracious_vampire() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            pump(target_filtered(yours(R::Creature.and(creature_of(CreatureType::Vampire)))), 1, 1),
            grant_eot(Selector::Target(0), Keyword::Menace),
        ]))],
        ..creature("Voracious Vampire", cost(&[generic(2), b()]), vec![CreatureType::Vampire, CreatureType::Knight], 2, 2)
    }
}

/// Aerial Volley — {G} instant. 3 damage divided among up to three fliers.
pub fn aerial_volley() -> CardDefinition {
    card(
        "Aerial Volley",
        cost(&[g()]),
        CardType::Instant,
        Effect::DealDamageDivided {
            total: Value::Const(3),
            filter: R::Creature.and(R::HasKeyword(Keyword::Flying)),
            max_targets: 3,
            retaliate_to_source: false,
        },
    )
}

/// Keldon Strike Team — {2}{R} 3/1, kicker {1}{W} for two 1/1 Soldiers. The turn it enters, your creatures have haste.
pub fn keldon_strike_team() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), w()]))],
        triggered_abilities: vec![intervening_if(filtered(
            etb(mint(Value::Const(2), token("Soldier", 1, 1, vec![Color::White], vec![CreatureType::Soldier]))),
            Predicate::SpellWasKicked,
        ))],
        static_abilities: ab(
            "As long as this creature entered this turn, creatures you control have haste.",
            StaticEffect::WhileCondition {
                condition: Predicate::EntityMatches { what: Selector::This, filter: R::EnteredThisTurn },
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: each(yours(R::Creature)),
                    keyword: Keyword::Haste,
                }),
            },
        ),
        ..creature("Keldon Strike Team", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Warrior], 3, 1)
    }
}

/// Courier's Briefcase — {1}{G} Treasure artifact. ETB: a 1/1 Citizen. {W}{U}{B}{R}{G}, {T}, sacrifice it: draw three.
pub fn couriers_briefcase() -> CardDefinition {
    let spent_on = |ability| ActivatedAbility { sac_cost: true, ..ability };
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Treasure], ..Default::default() },
        triggered_abilities: vec![etb(mint(
            Value::ONE,
            token("Citizen", 1, 1, vec![Color::Green, Color::White], vec![CreatureType::Citizen]),
        ))],
        activated_abilities: vec![
            spent_on(tap(Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::ONE) })),
            ActivatedAbility {
                mana_cost: cost(&[w(), u(), b(), r(), g()]),
                ..spent_on(tap(draw(3)))
            },
        ],
        ..permanent("Courier's Briefcase", cost(&[generic(1), g()]), CardType::Artifact)
    }
}

/// Bloodstone Goblin — {1}{R} 2/2. Casting a kicked spell: +1/+1 and menace.
pub fn bloodstone_goblin() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
                effect: Effect::Seq(vec![pump(Selector::This, 1, 1), grant_eot(Selector::This, Keyword::Menace)]),
            },
            Predicate::CastSpellWasKicked,
        )],
        ..creature("Bloodstone Goblin", cost(&[generic(1), r()]), vec![CreatureType::Goblin, CreatureType::Warrior], 2, 2)
    }
}

/// Reinforced Bulwark — {3} 0/4 defender. {T}: prevent the next 1 damage to you.
pub fn reinforced_bulwark() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![tap(Effect::PreventNextDamage { target: Selector::You, amount: Value::ONE })],
        ..creature("Reinforced Bulwark", cost(&[generic(3)]), vec![CreatureType::Wall], 0, 4)
    }
}

/// Goldmane Griffin — {3}{W}{W} 3/2 flying, vigilance. ETB: you may find Ajani, Inspiring Leader.
pub fn goldmane_griffin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        triggered_abilities: vec![etb(may(
            "Search for Ajani, Inspiring Leader?",
            library_or_graveyard("Ajani, Inspiring Leader"),
        ))],
        ..creature("Goldmane Griffin", cost(&[generic(3), w(), w()]), vec![CreatureType::Griffin], 3, 2)
    }
}

/// Garruk's Warsteed — {3}{G}{G} 3/5 vigilance. ETB: you may find Garruk, Savage Herald.
pub fn garruks_warsteed() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![etb(may(
            "Search for Garruk, Savage Herald?",
            library_or_graveyard("Garruk, Savage Herald"),
        ))],
        ..creature("Garruk's Warsteed", cost(&[generic(3), g(), g()]), vec![CreatureType::Rhino], 3, 5)
    }
}

/// Battlegate Mimic — {1}{R/W} 2/1. Casting a red and white spell: base 4/2 and first strike this turn.
pub fn battlegate_mimic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![cast_trigger(
            R::HasColor(Color::Red).and(R::HasColor(Color::White)),
            Effect::Seq(vec![
                Effect::SetBasePT {
                    what: Selector::This,
                    power: Value::Const(4),
                    toughness: Value::Const(2),
                    duration: Duration::EndOfTurn,
                },
                grant_eot(Selector::This, Keyword::FirstStrike),
            ]),
        )],
        ..creature(
            "Battlegate Mimic",
            cost(&[generic(1), hybrid(Color::Red, Color::White)]),
            vec![CreatureType::Shapeshifter],
            2,
            1,
        )
    }
}

/// Tomakul Scrapsmith — {2}{R} 2/1. ETB: mill three; an artifact card among them to hand, or a +1/+1 counter.
pub fn tomakul_scrapsmith() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MillThenToHand {
            amount: Value::Const(3),
            filter: R::Artifact,
            otherwise: Some(Box::new(counters(Selector::This, 1))),
            optional: true,
        })],
        ..creature("Tomakul Scrapsmith", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Artificer], 2, 1)
    }
}

/// Manticore Eternal — {3}{R}{R} 5/4 afflict 3 that attacks each combat.
pub fn manticore_eternal() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MustAttack],
        triggered_abilities: vec![afflict(3)],
        ..creature("Manticore Eternal", cost(&[generic(3), r(), r()]), vec![CreatureType::Zombie, CreatureType::Manticore], 5, 4)
    }
}

/// Towashi Songshaper — {1}{R} 2/2 artifact creature. Another artifact of yours entering: +1/+0.
pub fn towashi_songshaper() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnotherOfYours),
                effect: pump(Selector::This, 1, 0),
            },
            Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact },
        )],
        ..creature("Towashi Songshaper", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Artificer], 2, 2)
    }
}

/// Consul's Shieldguard — {3}{W} 3/4. ETB: {E}{E}. Attacks: pay {E} to make another attacker indestructible.
pub fn consuls_shieldguard() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::AddEnergy(Value::Const(2))),
            on_attack(pay_energy(
                1,
                "Pay {E}: indestructible?",
                grant_eot(
                    target_filtered(R::Creature.and(R::IsAttacking).and(R::OtherThanSource)),
                    Keyword::Indestructible,
                ),
            )),
        ],
        ..creature("Consul's Shieldguard", cost(&[generic(3), w()]), vec![CreatureType::Dwarf, CreatureType::Soldier], 3, 4)
    }
}

/// Spontaneous Artist — {3}{R} 3/3. ETB: {E}. Pay {E}: a creature gains haste.
pub fn spontaneous_artist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AddEnergy(Value::ONE))],
        activated_abilities: vec![ActivatedAbility {
            energy_cost: 1,
            ..act(ManaCost::default(), grant_eot(target_filtered(R::Creature), Keyword::Haste))
        }],
        ..creature("Spontaneous Artist", cost(&[generic(3), r()]), vec![CreatureType::Human, CreatureType::Rogue], 3, 3)
    }
}

/// Conversion — {2}{W}{W} enchantment. Your upkeep: {W}{W} or sacrifice it. All Mountains are Plains.
pub fn conversion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::SacrificeSourceUnlessPay { cost: cost(&[w(), w()]) },
        )],
        static_abilities: ab(
            "All Mountains are Plains.",
            StaticEffect::LandTypeChanger {
                applies_to: each(R::HasLandType(LandType::Mountain)),
                land_type: LandType::Plains,
                replace: true,
            },
        ),
        ..permanent("Conversion", cost(&[generic(2), w(), w()]), CardType::Enchantment)
    }
}

/// Jaddi Lifestrider — {4}{G} 2/8. ETB: tap any number of your creatures; 2 life for each.
pub fn jaddi_lifestrider() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::TapAnyNumberThen {
            filter: R::Creature,
            body: Box::new(Effect::GainLife {
                who: Selector::You,
                amount: Value::Times(Arc::new(Value::XFromCost), Arc::new(Value::Const(2))),
            }),
        })],
        ..creature("Jaddi Lifestrider", cost(&[generic(4), g()]), vec![CreatureType::Elemental], 2, 8)
    }
}

/// Grief Tyrant — {5}{B/R} 8/8 with four -1/-1 counters. Dies: that many -1/-1 counters on a creature.
pub fn grief_tyrant() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(CounterType::MinusOneMinusOne, Value::Const(4)),
        triggered_abilities: vec![on_dies(Effect::AddCounter {
            what: target_filtered(R::Creature),
            kind: CounterType::MinusOneMinusOne,
            amount: Value::CountersOn { what: Arc::new(Selector::This), kind: CounterType::MinusOneMinusOne },
        })],
        ..creature(
            "Grief Tyrant",
            cost(&[generic(5), hybrid(Color::Black, Color::Red)]),
            vec![CreatureType::Horror],
            8,
            8,
        )
    }
}

/// Glimpse the Future — {2}{U} sorcery. Of your top three, one to hand and the rest to the graveyard.
pub fn glimpse_the_future() -> CardDefinition {
    card(
        "Glimpse the Future",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(3),
            rest_to_graveyard: true,
            ..Default::default()
        })),
    )
}

/// Sight Beyond Sight — {3}{U} sorcery, rebound. Of your top two, one to hand and one to the bottom.
pub fn sight_beyond_sight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Rebound],
        ..card("Sight Beyond Sight", cost(&[generic(3), u()]), CardType::Sorcery, one_of_top_two(false))
    }
}

/// Talas Lookout — {2}{U}{U} 3/2 flier. Dies: of your top two, one to hand and one to the graveyard.
pub fn talas_lookout() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_dies(one_of_top_two(true))],
        ..creature("Talas Lookout", cost(&[generic(2), u(), u()]), vec![CreatureType::Human, CreatureType::Pirate], 3, 2)
    }
}

/// Run Out of Town — {3}{U} instant. A nonland permanent goes to its owner's choice of library top or bottom.
pub fn run_out_of_town() -> CardDefinition {
    card(
        "Run Out of Town",
        cost(&[generic(3), u()]),
        CardType::Instant,
        Effect::Move {
            what: permanents(R::Nonland),
            to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::OwnerChoice },
        },
    )
}

/// Red Scarab — {W} Aura. Red creatures can't block it; +2/+2 while an opponent controls a red permanent.
pub fn red_scarab() -> CardDefinition {
    aura(
        "Red Scarab",
        cost(&[w()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::CantBeBlockedBy(Arc::new(R::HasColor(Color::Red)))],
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::Any,
                power: 2,
                toughness: 2,
                condition: Some(Predicate::SelectorExists(each(
                    R::Permanent.and(R::HasColor(Color::Red)).and(R::ControlledByOpponent),
                ))),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

/// White Ward — {W} Aura. Protection from white, which doesn't remove the Aura.
pub fn white_ward() -> CardDefinition {
    aura(
        "White Ward",
        cost(&[w()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::Protection(Color::White)],
            protection_keeps_self: true,
            ..Default::default()
        },
    )
}

/// Failed Conversion — {4}{B} Aura: -4/-4. The creature dying: surveil 2.
pub fn failed_conversion() -> CardDefinition {
    aura(
        "Failed Conversion",
        cost(&[generic(4), b()]),
        R::Creature,
        EquipBonus {
            power: -4,
            toughness: -4,
            triggered_abilities: vec![on_dies(Effect::Surveil { who: PlayerRef::You, amount: Value::Const(2) })],
            triggers_on_equipment: true,
            ..Default::default()
        },
    )
}

/// Heavy Mattock — {3} Equipment: +1/+1, and another +1/+1 on a Human. Equip {2}.
pub fn heavy_mattock() -> CardDefinition {
    equipment(
        "Heavy Mattock",
        cost(&[generic(3)]),
        cost(&[generic(2)]),
        EquipBonus {
            power: 1,
            toughness: 1,
            conditional: vec![ConditionalEquipBonus {
                host_filter: creature_of(CreatureType::Human),
                power: 1,
                toughness: 1,
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

/// Pitiless Vizier — {3}{B} 4/2. Cycling or discarding a card: indestructible.
pub fn pitiless_vizier() -> CardDefinition {
    CardDefinition {
        // A cycled card is discarded (CR 702.29a), so the discard covers both halves.
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CardDiscarded, EventScope::YourControl),
            effect: grant_eot(Selector::This, Keyword::Indestructible),
        }],
        ..creature("Pitiless Vizier", cost(&[generic(3), b()]), vec![CreatureType::Minotaur, CreatureType::Cleric], 4, 2)
    }
}

/// Ghoulsteed — {4}{B} 4/4. {2}{B}, discard two cards: return it from your graveyard tapped.
pub fn ghoulsteed() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            discard_cost: Some((R::Any, 2)),
            ..act(cost(&[generic(2), b()]), Effect::ReturnSelfTapped)
        }],
        ..creature("Ghoulsteed", cost(&[generic(4), b()]), vec![CreatureType::Zombie, CreatureType::Horse], 4, 4)
    }
}

/// Deep-Slumber Titan — {2}{R}{R} 7/7 that enters tapped and doesn't untap, until damage wakes it.
pub fn deep_slumber_titan() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            crate::sets::enters_tapped(),
            static_ab(
                "This creature doesn't untap during your untap step.",
                StaticEffect::PreventUntap { applies_to: Selector::This },
            ),
        ],
        triggered_abilities: vec![enrage(Effect::Untap { what: Selector::This, up_to: None })],
        ..creature("Deep-Slumber Titan", cost(&[generic(2), r(), r()]), vec![CreatureType::Giant, CreatureType::Warrior], 7, 7)
    }
}

/// Warfire Javelineer — {3}{R} 2/3. ETB: an opponent's creature takes damage equal to your graveyard's instants and sorceries.
pub fn warfire_javelineer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(deal(
            opposing(R::Creature),
            Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: instant_or_sorcery() },
        ))],
        ..creature("Warfire Javelineer", cost(&[generic(3), r()]), vec![CreatureType::Minotaur, CreatureType::Warrior], 2, 3)
    }
}

/// Holy Armor — {W} Aura: +0/+2. {W}: +0/+1 this turn.
pub fn holy_armor() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[w()]), pump(enchanted(), 0, 1))],
        ..aura("Holy Armor", cost(&[w()]), R::Creature, EquipBonus { toughness: 2, ..Default::default() })
    }
}

/// Phantom Carriage — {4}{U}{U} 4/4 flier. ETB: you may bin a flashback or disturb card from your library.
pub fn phantom_carriage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(may(
            "Search for a card with flashback or disturb?",
            Effect::Search {
                who: PlayerRef::You,
                filter: R::HasFlashback.or(R::HasDisturb),
                to: ZoneDest::Graveyard,
            },
        ))],
        ..creature("Phantom Carriage", cost(&[generic(4), u(), u()]), vec![CreatureType::Spirit], 4, 4)
    }
}

/// Evangel of Synthesis — {U}{B} 2/3. ETB: loot. +1/+0 and menace once you've drawn two cards this turn.
pub fn evangel_of_synthesis() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb_loot()],
        static_abilities: ab(
            "As long as you've drawn two or more cards this turn, this creature gets +1/+0 and has menace.",
            StaticEffect::PumpSelfIf {
                condition: drew_two(),
                power: 1,
                toughness: 0,
                keywords: vec![Keyword::Menace],
            },
        ),
        ..creature(
            "Evangel of Synthesis",
            cost(&[u(), b()]),
            vec![CreatureType::Phyrexian, CreatureType::Human, CreatureType::Cleric],
            2,
            3,
        )
    }
}

fn drew_two() -> Predicate {
    Predicate::PlayerDrewAtLeastThisTurn { who: PlayerRef::You, n: 2 }
}

/// Eyekite — {1}{U} 1/2 flier, +2/+0 once you've drawn two cards this turn.
pub fn eyekite() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![grows_if(
            "This creature gets +2/+0 as long as you've drawn two or more cards this turn.",
            drew_two(),
            2,
            0,
        )],
        ..creature("Eyekite", cost(&[generic(1), u()]), vec![CreatureType::Drake], 1, 2)
    }
}

/// Scuttling Butler — {3} 4/1 artifact creature. Your combats, with two multicolored permanents: double strike.
pub fn scuttling_butler() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![intervening_if(filtered(
            step(TurnStep::BeginCombat, EventScope::YourControl, grant_eot(Selector::This, Keyword::DoubleStrike)),
            Predicate::ValueAtLeast(
                Value::count(each(yours(R::Permanent.and(R::Multicolored)))),
                Value::Const(2),
            ),
        ))],
        ..creature("Scuttling Butler", cost(&[generic(3)]), vec![CreatureType::Construct], 4, 1)
    }
}

/// Captive Weird // Compleated Conjurer — {U} 1/3 defender; {3}{R/P} makes it a 3/3 that impulses a card until your next turn's end.
pub fn captive_weird() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![sorcery_transform(cost(&[generic(3), phyrexian(Color::Red)]))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
                effect: Effect::ExileTopAndGrantMayPlay {
                    who: PlayerRef::You,
                    count: Value::ONE,
                    duration: MayPlayDuration::EndOfControllersNextTurn,
                    pay_any_color: false,
                    max_mana_value: None,
                    pay_own_cost: true,
                    uncast_penalty: None,
                },
            }],
            ..back(
                "Compleated Conjurer",
                vec![Color::Blue, Color::Red],
                vec![CreatureType::Phyrexian, CreatureType::Weird],
                3,
                3,
            )
        })),
        ..creature("Captive Weird", cost(&[u()]), vec![CreatureType::Weird], 1, 3)
    }
}

/// Bonded Herdbeast // Plated Kilnbeast — {4}{G} 4/5; {4}{R/P} makes it a 7/5 with menace.
pub fn bonded_herdbeast() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sorcery_transform(cost(&[generic(4), phyrexian(Color::Red)]))],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Menace],
            ..back(
                "Plated Kilnbeast",
                vec![Color::Red, Color::Green],
                vec![CreatureType::Phyrexian, CreatureType::Beast],
                7,
                5,
            )
        })),
        ..creature("Bonded Herdbeast", cost(&[generic(4), g()]), vec![CreatureType::Beast], 4, 5)
    }
}

/// Herbology Instructor // Malady Invoker — {1}{G} 1/3, ETB 3 life; {6}{B/P} makes it a 3/3 that shrinks an opponent's creature by its power.
pub fn herbology_instructor() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(gain(3))],
        activated_abilities: vec![sorcery_transform(cost(&[generic(6), phyrexian(Color::Black)]))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
                effect: Effect::PumpPT {
                    what: opposing(R::Creature),
                    power: Value::ZERO,
                    toughness: Value::Negate(Arc::new(Value::PowerOf(Arc::new(Selector::This)))),
                    duration: Duration::EndOfTurn,
                },
            }],
            ..back(
                "Malady Invoker",
                vec![Color::Black, Color::Green],
                vec![CreatureType::Phyrexian, CreatureType::Treefolk],
                3,
                3,
            )
        })),
        ..creature("Herbology Instructor", cost(&[generic(1), g()]), vec![CreatureType::Treefolk, CreatureType::Druid], 1, 3)
    }
}

/// Makeshift Mauler — {3}{U} 4/5, exiling a creature card from your graveyard to cast.
pub fn makeshift_mauler() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::ExileFromGraveyard { filter: R::Creature, count: 1 }],
        ..creature("Makeshift Mauler", cost(&[generic(3), u()]), vec![CreatureType::Zombie, CreatureType::Horror], 4, 5)
    }
}

/// Withering Gaze — {2}{U} sorcery. Target opponent reveals their hand; draw per Forest and green card in it.
pub fn withering_gaze() -> CardDefinition {
    card(
        "Withering Gaze",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        on_target_opponent(Effect::Seq(vec![
            Effect::RevealHand { who: PlayerRef::Target(0) },
            Effect::Draw {
                who: Selector::You,
                amount: Value::CardsInHandMatching {
                    who: PlayerRef::Target(0),
                    filter: R::HasLandType(LandType::Forest).or(R::HasColor(Color::Green)),
                },
            },
        ])),
    )
}

/// Perilous Predicament — {4}{B} instant. Each opponent sacrifices an artifact creature and a nonartifact creature.
pub fn perilous_predicament() -> CardDefinition {
    let give = |filter| Effect::Sacrifice { who: opponents(), count: Value::ONE, filter };
    card(
        "Perilous Predicament",
        cost(&[generic(4), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            give(R::Creature.and(R::Artifact)),
            give(R::Creature.and(R::Artifact.negate())),
        ]),
    )
}

/// Unconventional Tactics — {2}{W} sorcery. +3/+3 and flying. A Zombie of yours entering: {W} returns this from your graveyard to hand.
pub fn unconventional_tactics() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![from_graveyard(
            EventKind::EntersBattlefield,
            Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: yours(creature_of(CreatureType::Zombie)),
            },
            may_pay("Pay {W} to return Unconventional Tactics to your hand?", cost(&[w()]), to_hand(Selector::This)),
        )],
        ..card(
            "Unconventional Tactics",
            cost(&[generic(2), w()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), 3, 3),
                grant_eot(Selector::Target(0), Keyword::Flying),
            ]),
        )
    }
}

/// Escaped Null — {3}{B} 1/2 lifelink. Blocks or becomes blocked: +5/+0.
pub fn escaped_null() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![
            blocks(pump(Selector::This, 5, 0)),
            TriggeredAbility {
                event: EventSpec::new(EventKind::BecomesBlocked, EventScope::SelfSource),
                effect: pump(Selector::This, 5, 0),
            },
        ],
        ..creature("Escaped Null", cost(&[generic(3), b()]), vec![CreatureType::Zombie, CreatureType::Berserker], 1, 2)
    }
}

/// Grixis Slavedriver — {5}{B} 4/4, unearth {3}{B}. Leaves the battlefield: a 2/2 Zombie.
pub fn grixis_slavedriver() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
            effect: zombies(1),
        }],
        activated_abilities: vec![unearth(cost(&[generic(3), b()]))],
        ..creature("Grixis Slavedriver", cost(&[generic(5), b()]), vec![CreatureType::Zombie, CreatureType::Giant], 4, 4)
    }
}

/// Kinsbaile Balloonist — {3}{W} 2/2 flier. Attacks: you may give a creature flying.
pub fn kinsbaile_balloonist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(up_to(1, R::Creature, grant_eot(Selector::Target(0), Keyword::Flying)))],
        ..creature("Kinsbaile Balloonist", cost(&[generic(3), w()]), vec![CreatureType::Kithkin, CreatureType::Soldier], 2, 2)
    }
}

/// Hurly-Burly — {1}{R} sorcery. 1 damage to each creature without flying, or to each with it.
pub fn hurly_burly() -> CardDefinition {
    let flies = || R::HasKeyword(Keyword::Flying);
    card(
        "Hurly-Burly",
        cost(&[generic(1), r()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![
            deal(each(R::Creature.and(flies().negate())), Value::ONE),
            deal(each(R::Creature.and(flies())), Value::ONE),
        ]),
    )
}

/// Scour the Laboratory — {4}{U}{U} instant, {2} less under delirium. Draw three.
pub fn scour_the_laboratory() -> CardDefinition {
    CardDefinition {
        self_cost_reduction_if_delirium: Some(2),
        ..card("Scour the Laboratory", cost(&[generic(4), u(), u()]), CardType::Instant, draw(3))
    }
}

/// War-Name Aspirant — {1}{R} 2/1 that power 1 or less can't block. Raid — enters with a +1/+1 counter.
pub fn war_name_aspirant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerAtMost(1)],
        enters_with_counters: enters_with(CounterType::PlusOnePlusOne, raid_value(1)),
        ..creature("War-Name Aspirant", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Warrior], 2, 1)
    }
}

/// Plague Rats — {2}{B} */*, the creatures named Plague Rats on the battlefield.
pub fn plague_rats() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Plague Rats's power and toughness are each equal to the number of creatures named Plague Rats on the battlefield.",
            StaticEffect::PumpSelfByValue {
                amount: Value::count(each(R::Creature.and(R::HasName("Plague Rats".into())))),
                per_power: 1,
                per_toughness: 1,
            },
        ),
        ..creature("Plague Rats", cost(&[generic(2), b()]), vec![CreatureType::Rat], 0, 0)
    }
}

/// Deathless Ancient — {4}{B}{B} 4/4 flier. Tap three Vampires: return it from your graveyard to hand.
pub fn deathless_ancient() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            tap_n_filter: Some((R::Permanent.and(creature_of(CreatureType::Vampire)), 3)),
            ..act(ManaCost::default(), to_hand(Selector::This))
        }],
        ..creature("Deathless Ancient", cost(&[generic(4), b(), b()]), vec![CreatureType::Vampire, CreatureType::Knight], 4, 4)
    }
}

/// Inner-Flame Acolyte — {1}{R}{R} 2/2, evoke {R}. ETB: a creature gets +2/+0 and haste.
pub fn inner_flame_acolyte() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(evoke(cost(&[r()]))),
        triggered_abilities: vec![etb(Effect::Seq(vec![
            pump(target_filtered(R::Creature), 2, 0),
            grant_eot(Selector::Target(0), Keyword::Haste),
        ]))],
        ..creature("Inner-Flame Acolyte", cost(&[generic(1), r(), r()]), vec![CreatureType::Elemental, CreatureType::Shaman], 2, 2)
    }
}

/// Goblin Bird-Grabber — {1}{R} 2/1. {R}, with a flier: it gains flying.
pub fn goblin_bird_grabber() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            condition: Some(controls(R::Creature.and(R::HasKeyword(Keyword::Flying)))),
            ..act(cost(&[r()]), grant_eot(Selector::This, Keyword::Flying))
        }],
        ..creature("Goblin Bird-Grabber", cost(&[generic(1), r()]), vec![CreatureType::Goblin], 2, 1)
    }
}

/// Minister of Pain — {2}{B} 2/3 exploit. Exploiting gives your opponents' creatures -1/-1.
pub fn minister_of_pain() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![exploit(pump(each(R::Creature.and(R::ControlledByOpponent)), -1, -1))],
        ..creature("Minister of Pain", cost(&[generic(2), b()]), vec![CreatureType::Human, CreatureType::Shaman], 2, 3)
    }
}

/// Fire Dragon — {6}{R}{R}{R} 6/6 flier. ETB: a creature takes damage equal to your Mountains.
pub fn fire_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(deal(
            target_filtered(R::Creature),
            Value::count(each(yours(R::HasLandType(LandType::Mountain)))),
        ))],
        ..creature("Fire Dragon", cost(&[generic(6), r(), r(), r()]), vec![CreatureType::Dragon], 6, 6)
    }
}

/// Pooling Venom — {1}{B} Aura on a land. The land tapping costs its controller 2 life. {3}{B}: destroy it.
pub fn pooling_venom() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_tapped(Effect::LoseLife {
            who: Selector::Player(host_controller()),
            amount: Value::Const(2),
        })],
        activated_abilities: vec![act(cost(&[generic(3), b()]), Effect::Destroy { what: enchanted() })],
        ..aura("Pooling Venom", cost(&[generic(1), b()]), R::Land, EquipBonus::default())
    }
}

/// Vildin-Pack Outcast // Dronepack Kindred — {4}{R} 4/4 trample, {R}: +1/-1; {5}{R}{R} makes it a 5/7 trample with {1}: +1/+0.
pub fn vildin_pack_outcast() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        activated_abilities: vec![
            act(cost(&[r()]), pump(Selector::This, 1, -1)),
            act(cost(&[generic(5), r(), r()]), Effect::Transform { what: Selector::This }),
        ],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Trample],
            activated_abilities: vec![act(cost(&[generic(1)]), pump(Selector::This, 1, 0))],
            ..back("Dronepack Kindred", vec![], vec![CreatureType::Eldrazi, CreatureType::Werewolf], 5, 7)
        })),
        ..creature("Vildin-Pack Outcast", cost(&[generic(4), r()]), vec![CreatureType::Werewolf, CreatureType::Horror], 4, 4)
    }
}

/// Secure the Scene — {4}{W} sorcery. Exile a nonland permanent; its controller gets a 1/1 Soldier.
pub fn secure_the_scene() -> CardDefinition {
    card(
        "Secure the Scene",
        cost(&[generic(4), w()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Exile { what: permanents(R::Nonland) },
            Effect::CreateToken {
                who: target_controller(),
                count: Value::ONE,
                definition: Arc::new(token("Soldier", 1, 1, vec![Color::White], vec![CreatureType::Soldier])),
            },
        ]),
    )
}

/// Tezzeret's Simulacrum — {3} 2/3 artifact creature. {T}: target opponent loses 1 life, 3 beside a Tezzeret.
pub fn tezzerets_simulacrum() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![tap(Effect::LoseLife {
            who: target_filtered(R::OpponentPlayer),
            amount: Value::IfPred {
                pred: Box::new(controls(R::HasPlaneswalkerType(PlaneswalkerSubtype::Tezzeret))),
                then: Arc::new(Value::Const(3)),
                else_: Arc::new(Value::ONE),
            },
        })],
        ..creature("Tezzeret's Simulacrum", cost(&[generic(3)]), vec![CreatureType::Golem], 2, 3)
    }
}

/// Hollowhenge Spirit — {3}{W} 2/2 flash flier. ETB: remove an attacker or blocker from combat.
pub fn hollowhenge_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![etb(Effect::RemoveFromCombat {
            what: target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))),
        })],
        ..creature("Hollowhenge Spirit", cost(&[generic(3), w()]), vec![CreatureType::Spirit], 2, 2)
    }
}

/// Take to the Streets — {4}{G} sorcery. Your creatures get +2/+2; Citizens another +1/+1 and vigilance.
pub fn take_to_the_streets() -> CardDefinition {
    let citizens = || each(yours(creature_of(CreatureType::Citizen)));
    card(
        "Take to the Streets",
        cost(&[generic(4), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            pump(each(yours(R::Creature)), 2, 2),
            pump(citizens(), 1, 1),
            grant_eot(citizens(), Keyword::Vigilance),
        ]),
    )
}

/// Hollowborn Barghest — {5}{B}{B} 7/6. Your upkeep, hellbent: each opponent loses 2. Each opponent's upkeep, if they're hellbent: they lose 2.
pub fn hollowborn_barghest() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            intervening_if(filtered(
                step(
                    TurnStep::Upkeep,
                    EventScope::YourControl,
                    Effect::LoseLife { who: opponents(), amount: Value::Const(2) },
                ),
                Predicate::HellbentActive { who: PlayerRef::You },
            )),
            intervening_if(filtered(
                step(
                    TurnStep::Upkeep,
                    EventScope::OpponentControl,
                    Effect::LoseLife {
                        who: Selector::Player(PlayerRef::ActivePlayer),
                        amount: Value::Const(2),
                    },
                ),
                Predicate::HellbentActive { who: PlayerRef::ActivePlayer },
            )),
        ],
        ..creature("Hollowborn Barghest", cost(&[generic(5), b(), b()]), vec![CreatureType::Demon, CreatureType::Dog], 7, 6)
    }
}

/// Mycoid Shepherd — {1}{G}{G}{W} 5/4. It, or another creature of yours with power 5 or greater, dying: you may gain 5 life.
pub fn mycoid_shepherd() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::CreatureDied, EventScope::YourControl),
                effect: may("Gain 5 life?", gain(5)),
            },
            Predicate::Any(vec![
                Predicate::TriggerSourceIsSelf,
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::PowerAtLeast(5) },
            ]),
        )],
        ..creature("Mycoid Shepherd", cost(&[generic(1), g(), g(), w()]), vec![CreatureType::Fungus], 5, 4)
    }
}

/// Garrison Griffin — {2}{W} 2/2 flier. Attacks: your Knight gains flying.
pub fn garrison_griffin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(grant_eot(
            target_filtered(yours(R::Permanent.and(creature_of(CreatureType::Knight)))),
            Keyword::Flying,
        ))],
        ..creature("Garrison Griffin", cost(&[generic(2), w()]), vec![CreatureType::Griffin], 2, 2)
    }
}

/// Malfunction — {3}{U} Aura for an artifact or creature. ETB: tap it. It doesn't untap.
pub fn malfunction() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Tap { what: enchanted() })],
        static_abilities: ab(
            "Enchanted permanent doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap { applies_to: enchanted() },
        ),
        ..aura("Malfunction", cost(&[generic(3), u()]), R::Artifact.or(R::Creature), EquipBonus::default())
    }
}

/// Ulvenwald Mystics // Ulvenwald Primordials — {2}{G}{G} 3/3, the old Werewolf clock to a 5/5 with {G}: regenerate.
pub fn ulvenwald_mystics() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![werewolf_day_transform()],
        back_face: Some(Box::new(CardDefinition {
            activated_abilities: vec![act(cost(&[g()]), Effect::Regenerate { what: Selector::This })],
            triggered_abilities: vec![werewolf_night_transform()],
            ..back("Ulvenwald Primordials", vec![Color::Green], vec![CreatureType::Werewolf], 5, 5)
        })),
        ..creature(
            "Ulvenwald Mystics",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Human, CreatureType::Shaman, CreatureType::Werewolf],
            3,
            3,
        )
    }
}

/// Goblin Boom Keg — {4} artifact. Your upkeep: sacrifice it. Put into a graveyard from play: 3 damage to any target.
pub fn goblin_boom_keg() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            step(TurnStep::Upkeep, EventScope::YourControl, Effect::SacrificeSource),
            put_into_graveyard(deal(target_any(), Value::Const(3))),
        ],
        ..permanent("Goblin Boom Keg", cost(&[generic(4)]), CardType::Artifact)
    }
}

/// Weed-Pruner Poplar — {4}{B} 3/3. Your upkeep: another creature gets -1/-1.
pub fn weed_pruner_poplar() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            pump(target_filtered(R::Creature.and(R::OtherThanSource)), -1, -1),
        )],
        ..creature("Weed-Pruner Poplar", cost(&[generic(4), b()]), vec![CreatureType::Treefolk, CreatureType::Assassin], 3, 3)
    }
}

/// Fathom Trawl — {3}{U}{U} sorcery. Reveal until three nonland cards; they're yours, the rest go to the bottom.
pub fn fathom_trawl() -> CardDefinition {
    card(
        "Fathom Trawl",
        cost(&[generic(3), u(), u()]),
        CardType::Sorcery,
        Effect::RevealUntilNFound {
            who: PlayerRef::You,
            find: R::Nonland,
            count: Value::Const(3),
            to: ZoneDest::Hand(PlayerRef::You),
        },
    )
}

/// Adder-Staff Boggart — {1}{R} 2/1. ETB: clash; a win is a +1/+1 counter.
pub fn adder_staff_boggart() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ClashWithOpponent {
            on_win: Box::new(counters(Selector::This, 1)),
            on_lose: None,
            with: None,
        })],
        ..creature("Adder-Staff Boggart", cost(&[generic(1), r()]), vec![CreatureType::Goblin, CreatureType::Warrior], 2, 1)
    }
}

/// Locthwain Paladin — {3}{B} 3/2 menace. Adamant — enters with a +1/+1 counter.
pub fn locthwain_paladin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        enters_with_counters: enters_with(
            CounterType::PlusOnePlusOne,
            Value::OneIf(Box::new(Predicate::SourceCastWithColorSpent { color: Color::Black, at_least: 3 })),
        ),
        ..creature("Locthwain Paladin", cost(&[generic(3), b()]), vec![CreatureType::Human, CreatureType::Knight], 3, 2)
    }
}

/// Shatterskull Minotaur — {4}{R}{R} 5/4 haste, {1} less per party member.
pub fn shatterskull_minotaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        self_cost_reduction_per: Some((Value::PartyCount, 1)),
        ..creature("Shatterskull Minotaur", cost(&[generic(4), r(), r()]), vec![CreatureType::Minotaur, CreatureType::Warrior], 5, 4)
    }
}

/// Atarka Pummeler — {4}{R} 4/5. Formidable — {3}{R}{R}: your creatures gain menace.
pub fn atarka_pummeler() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            condition: Some(Predicate::FormidableActive { who: PlayerRef::You }),
            ..act(cost(&[generic(3), r(), r()]), grant_eot(each(yours(R::Creature)), Keyword::Menace))
        }],
        ..creature("Atarka Pummeler", cost(&[generic(4), r()]), vec![CreatureType::Ogre, CreatureType::Warrior], 4, 5)
    }
}

/// Sorin's Guide — {3}{B}{B} 4/2. ETB: you may find Sorin, Vampire Lord.
pub fn sorins_guide() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Search for Sorin, Vampire Lord?",
            library_or_graveyard("Sorin, Vampire Lord"),
        ))],
        ..creature("Sorin's Guide", cost(&[generic(3), b(), b()]), vec![CreatureType::Vampire], 4, 2)
    }
}

/// Roc Charger — {2}{W} 1/3 flier. Attacks: an attacker without flying gains it.
pub fn roc_charger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(grant_eot(
            target_filtered(R::Creature.and(R::IsAttacking).and(R::HasKeyword(Keyword::Flying).negate())),
            Keyword::Flying,
        ))],
        ..creature("Roc Charger", cost(&[generic(2), w()]), vec![CreatureType::Bird], 1, 3)
    }
}

/// Counterbore — {3}{U}{U} instant. Counter target spell and exile its namesakes from its controller's graveyard, hand and library.
pub fn counterbore() -> CardDefinition {
    card(
        "Counterbore",
        cost(&[generic(3), u(), u()]),
        CardType::Instant,
        Effect::CounterSpellExileSameNamed { what: target_filtered(R::IsSpellOnStack) },
    )
}

/// Dragon Appeasement — {3}{B}{R}{G} enchantment. Skip your draw step. Sacrificing a creature may draw a card.
pub fn dragon_appeasement() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Skip your draw step.",
            StaticEffect::SkipStep { step: TurnStep::Draw, all_players: false },
        ),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureSacrificed, EventScope::YourControl),
            effect: may("Draw a card?", draw(1)),
        }],
        ..permanent("Dragon Appeasement", cost(&[generic(3), b(), r(), g()]), CardType::Enchantment)
    }
}

/// Saltwater Stalwart — {3}{U} 2/4. Damaging an opponent: target player draws a card.
pub fn saltwater_stalwart() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            deals_damage(
                EventKind::DealsDamageToPlayer,
                Effect::Draw { who: target_filtered(R::Player), amount: Value::ONE },
            ),
            Predicate::PlayerIsOpponent { who: PlayerRef::TriggerEventPlayer },
        )],
        ..creature("Saltwater Stalwart", cost(&[generic(3), u()]), vec![CreatureType::Merfolk, CreatureType::Warrior], 2, 4)
    }
}

/// Squeaking Pie Grubfellows — {3}{B} 3/2. Kinship — each opponent discards a card.
pub fn squeaking_pie_grubfellows() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![kinship(opponents_discard())],
        ..creature("Squeaking Pie Grubfellows", cost(&[generic(3), b()]), vec![CreatureType::Goblin, CreatureType::Shaman], 3, 2)
    }
}

/// Winnower Patrol — {2}{G} 3/2. Kinship — a +1/+1 counter.
pub fn winnower_patrol() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![kinship(counters(Selector::This, 1))],
        ..creature("Winnower Patrol", cost(&[generic(2), g()]), vec![CreatureType::Elf, CreatureType::Warrior], 3, 2)
    }
}

/// Order of the Ebon Hand — {B}{B} 2/1 protection from white. {B}: first strike. {B}{B}: +1/+0.
pub fn order_of_the_ebon_hand() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Protection(Color::White)],
        activated_abilities: vec![
            act(cost(&[b()]), grant_eot(Selector::This, Keyword::FirstStrike)),
            act(cost(&[b(), b()]), pump(Selector::This, 1, 0)),
        ],
        ..creature("Order of the Ebon Hand", cost(&[b(), b()]), vec![CreatureType::Cleric, CreatureType::Knight], 2, 1)
    }
}

/// Jund Hackblade — {B/G}{R} 2/1; +1/+1 and haste beside another multicolored permanent.
pub fn jund_hackblade() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you control another multicolored permanent, this creature gets +1/+1 and has haste.",
            StaticEffect::PumpSelfIf {
                condition: controls(R::Multicolored.and(R::OtherThanSource)),
                power: 1,
                toughness: 1,
                keywords: vec![Keyword::Haste],
            },
        ),
        ..creature(
            "Jund Hackblade",
            cost(&[hybrid(Color::Black, Color::Green), r()]),
            vec![CreatureType::Goblin, CreatureType::Berserker],
            2,
            1,
        )
    }
}

/// Highspire Artisan — {2}{G} 0/3 reach, fabricate 1.
pub fn highspire_artisan() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![fabricate(1)],
        ..creature("Highspire Artisan", cost(&[generic(2), g()]), vec![CreatureType::Elf, CreatureType::Artificer], 0, 3)
    }
}

/// Tribute to Urborg — {1}{B} instant, kicker {1}{U}. -2/-2, and kicked another -1/-1 per instant and sorcery in your graveyard.
pub fn tribute_to_urborg() -> CardDefinition {
    let less = || {
        Value::Negate(Arc::new(Value::CardsInGraveyardMatching {
            who: PlayerRef::You,
            filter: instant_or_sorcery(),
        }))
    };
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), u()]))],
        ..card(
            "Tribute to Urborg",
            cost(&[generic(1), b()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), -2, -2),
                when(
                    Predicate::SpellWasKicked,
                    Effect::PumpPT {
                        what: Selector::Target(0),
                        power: less(),
                        toughness: less(),
                        duration: Duration::EndOfTurn,
                    },
                ),
            ]),
        )
    }
}

/// Formless Nurturing — {3}{G} sorcery. Manifest your top card with a +1/+1 counter.
pub fn formless_nurturing() -> CardDefinition {
    card(
        "Formless Nurturing",
        cost(&[generic(3), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Manifest { who: PlayerRef::You, amount: Value::ONE },
            counters(Selector::LastMoved, 1),
        ]),
    )
}

/// Siegebreaker Giant — {3}{R}{R} 6/3 trample. {3}{R}: a creature can't block this turn.
pub fn siegebreaker_giant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        activated_abilities: vec![act(
            cost(&[generic(3), r()]),
            grant_eot(target_filtered(R::Creature), Keyword::CantBlock),
        )],
        ..creature("Siegebreaker Giant", cost(&[generic(3), r(), r()]), vec![CreatureType::Giant, CreatureType::Warrior], 6, 3)
    }
}

/// Cunning Geysermage — {2}{U} 3/2, kicker {2}{U}. Kicked: return up to one other creature to hand.
pub fn cunning_geysermage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(2), u()]))],
        triggered_abilities: vec![intervening_if(filtered(
            etb(up_to(1, R::Creature.and(R::OtherThanSource), to_hand(Selector::Target(0)))),
            Predicate::SpellWasKicked,
        ))],
        ..creature("Cunning Geysermage", cost(&[generic(2), u()]), vec![CreatureType::Human, CreatureType::Wizard], 3, 2)
    }
}

/// Scourge Devil — {4}{R} 3/3, unearth {2}{R}. ETB: your creatures get +1/+0.
pub fn scourge_devil() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(pump(each(yours(R::Creature)), 1, 0))],
        activated_abilities: vec![unearth(cost(&[generic(2), r()]))],
        ..creature("Scourge Devil", cost(&[generic(4), r()]), vec![CreatureType::Devil], 3, 3)
    }
}

/// Wall of Granite — {2}{R} 0/7 defender.
pub fn wall_of_granite() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        ..creature("Wall of Granite", cost(&[generic(2), r()]), vec![CreatureType::Wall], 0, 7)
    }
}

/// Gruesome Discovery — {2}{B}{B} sorcery. Target player discards two; morbid: you choose them.
pub fn gruesome_discovery() -> CardDefinition {
    let them = || Selector::Player(PlayerRef::Target(0));
    card(
        "Gruesome Discovery",
        cost(&[generic(2), b(), b()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::If {
                cond: Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::ONE },
                then: Box::new(Effect::DiscardChosen { from: them(), count: Value::Const(2), filter: R::Any }),
                else_: Box::new(Effect::Discard { who: them(), amount: Value::Const(2), random: false }),
            }),
        },
    )
}

/// Stronghold Confessor — {B} 1/1 menace, kicker {3}: two +1/+1 counters.
pub fn stronghold_confessor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(3)])), Keyword::Menace],
        enters_with_counters: crate::sets::kicked_counters(2),
        ..creature("Stronghold Confessor", cost(&[b()]), vec![CreatureType::Human, CreatureType::Cleric], 1, 1)
    }
}

/// Supply Drop — {3} flash artifact. ETB: your creature gets +2/+2. {4}, {T}, sacrifice: draw.
pub fn supply_drop() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(pump(target_filtered(yours(R::Creature)), 2, 2))],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            mana_cost: cost(&[generic(4)]),
            ..tap(draw(1))
        }],
        ..permanent("Supply Drop", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Witch's Mist — {2}{B} enchantment. {2}{B}, {T}: destroy a creature dealt damage this turn.
pub fn witchs_mist() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), b()]),
            ..tap(Effect::Destroy { what: target_filtered(R::Creature.and(R::DealtDamageThisTurn)) })
        }],
        ..permanent("Witch's Mist", cost(&[generic(2), b()]), CardType::Enchantment)
    }
}

/// Veteran's Sidearm — {2} Equipment: +1/+1. Equip {1}.
pub fn veterans_sidearm() -> CardDefinition {
    equipment(
        "Veteran's Sidearm",
        cost(&[generic(2)]),
        cost(&[generic(1)]),
        EquipBonus { power: 1, toughness: 1, ..Default::default() },
    )
}

/// Bring Down — {3}{W} sorcery, assist. Destroy a creature with power 4 or greater.
pub fn bring_down() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist],
        ..card(
            "Bring Down",
            cost(&[generic(3), w()]),
            CardType::Sorcery,
            Effect::Destroy { what: target_filtered(R::Creature.and(R::PowerAtLeast(4))) },
        )
    }
}

/// Sigardian Priest — {1}{W} 1/2. {1}, {T}: tap a non-Human creature.
pub fn sigardian_priest() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            ..tap(Effect::Tap {
                what: target_filtered(R::Creature.and(creature_of(CreatureType::Human).negate())),
            })
        }],
        ..creature("Sigardian Priest", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Cleric], 1, 2)
    }
}

/// Resolute Rider — {W/B}×4 4/2. {W/B}{W/B}: lifelink. {W/B}{W/B}{W/B}: indestructible.
pub fn resolute_rider() -> CardDefinition {
    let wb = || hybrid(Color::White, Color::Black);
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[wb(), wb()]), grant_eot(Selector::This, Keyword::Lifelink)),
            act(cost(&[wb(), wb(), wb()]), grant_eot(Selector::This, Keyword::Indestructible)),
        ],
        ..creature(
            "Resolute Rider",
            cost(&[wb(), wb(), wb(), wb()]),
            vec![CreatureType::Human, CreatureType::Knight],
            4,
            2,
        )
    }
}

/// Gatstaf Arsonists // Gatstaf Ravagers — {4}{R} 5/4, the old Werewolf clock to a 6/5 with menace.
pub fn gatstaf_arsonists() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![werewolf_day_transform()],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Menace],
            triggered_abilities: vec![werewolf_night_transform()],
            ..back("Gatstaf Ravagers", vec![Color::Red], vec![CreatureType::Werewolf], 6, 5)
        })),
        ..creature("Gatstaf Arsonists", cost(&[generic(4), r()]), vec![CreatureType::Human, CreatureType::Werewolf], 5, 4)
    }
}

/// Will of the Naga — {4}{U}{U} instant, delve. Tap up to two creatures; they skip their next untap.
pub fn will_of_the_naga() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Delve],
        ..card(
            "Will of the Naga",
            cost(&[generic(4), u(), u()]),
            CardType::Instant,
            up_to(
                2,
                R::Creature,
                Effect::Seq(vec![
                    Effect::Tap { what: Selector::Target(0) },
                    Effect::SkipNextUntap { what: Selector::Target(0) },
                ]),
            ),
        )
    }
}

/// School of the Unseen — a land. {T}: {C}. {2}, {T}: one mana of any color.
pub fn school_of_the_unseen() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            crate::sets::tap_add_colorless(),
            ActivatedAbility {
                mana_cost: cost(&[generic(2)]),
                ..tap(Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::ONE) })
            },
        ],
        ..permanent("School of the Unseen", ManaCost::default(), CardType::Land)
    }
}

/// Ghostfire — {2}{R} colorless instant. 3 damage to any target.
pub fn ghostfire() -> CardDefinition {
    CardDefinition {
        color_override: Some(vec![]),
        ..card("Ghostfire", cost(&[generic(2), r()]), CardType::Instant, deal(target_any(), Value::Const(3)))
    }
}

/// Tome Anima — {3}{U} 3/3, unblockable once you've drawn two cards this turn.
pub fn tome_anima() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature can't be blocked as long as you've drawn two or more cards this turn.",
            StaticEffect::SelfHasKeywordIf { keyword: Keyword::Unblockable, condition: drew_two() },
        ),
        ..creature("Tome Anima", cost(&[generic(3), u()]), vec![CreatureType::Spirit], 3, 3)
    }
}

/// Skystreamer — {4}{W} 3/2 assist flier. ETB: target player gains 4 life.
pub fn skystreamer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist, Keyword::Flying],
        triggered_abilities: vec![etb(Effect::GainLife {
            who: target_filtered(R::Player),
            amount: Value::Const(4),
        })],
        ..creature("Skystreamer", cost(&[generic(4), w()]), vec![CreatureType::Griffin], 3, 2)
    }
}

/// Bloodthorn Taunter — {1}{R} 1/1 haste. {T}: a creature with power 5 or greater gains haste.
pub fn bloodthorn_taunter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        activated_abilities: vec![tap(grant_eot(
            target_filtered(R::Creature.and(R::PowerAtLeast(5))),
            Keyword::Haste,
        ))],
        ..creature("Bloodthorn Taunter", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Scout], 1, 1)
    }
}

/// Somberwald Dryad — {1}{G} 2/2 forestwalk.
pub fn somberwald_dryad() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Forest)],
        ..creature("Somberwald Dryad", cost(&[generic(1), g()]), vec![CreatureType::Dryad], 2, 2)
    }
}

/// Echoes of the Kin Tree — {1}{W} enchantment. {2}{W}: bolster 1.
pub fn echoes_of_the_kin_tree() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(2), w()]), bolster(1))],
        ..permanent("Echoes of the Kin Tree", cost(&[generic(1), w()]), CardType::Enchantment)
    }
}

/// Unyaro Bees — {G}{G}{G} 0/1 flier. {G}: +1/+1. {3}{G}, sacrifice it: 2 damage to any target.
pub fn unyaro_bees() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![
            act(cost(&[g()]), pump(Selector::This, 1, 1)),
            ActivatedAbility {
                sac_cost: true,
                ..act(cost(&[generic(3), g()]), deal(target_any(), Value::Const(2)))
            },
        ],
        ..creature("Unyaro Bees", cost(&[g(), g(), g()]), vec![CreatureType::Insect], 0, 1)
    }
}

/// Dai Li Censor — {1}{B} 2/1. {1}, sacrifice another creature, once a turn: +2/+2.
pub fn dai_li_censor() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            sac_other_filter: Some((R::Creature, 1)),
            ..act(cost(&[generic(1)]), pump(Selector::This, 2, 2))
        }],
        ..creature(
            "Dai Li Censor",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Soldier, CreatureType::Advisor],
            2,
            1,
        )
    }
}

/// Ojutai's Summons — {3}{U}{U} sorcery, rebound. A flying 2/2 Djinn Monk.
pub fn ojutais_summons() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Rebound],
        ..card(
            "Ojutai's Summons",
            cost(&[generic(3), u(), u()]),
            CardType::Sorcery,
            mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Flying],
                    ..token("Djinn Monk", 2, 2, vec![Color::Blue], vec![CreatureType::Djinn, CreatureType::Monk])
                },
            ),
        )
    }
}

/// Jund Battlemage — {2}{R} 2/2. {B}, {T}: target player loses 1 life. {G}, {T}: a 1/1 Saproling.
pub fn jund_battlemage() -> CardDefinition {
    let pays = |pip, effect| ActivatedAbility { mana_cost: cost(&[pip]), ..tap(effect) };
    CardDefinition {
        activated_abilities: vec![
            pays(b(), Effect::LoseLife { who: target_filtered(R::Player), amount: Value::ONE }),
            pays(
                g(),
                mint(Value::ONE, token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling])),
            ),
        ],
        ..creature("Jund Battlemage", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Shaman], 2, 2)
    }
}

/// Havenwood Wurm — {6}{G} 5/6 flash, trample.
pub fn havenwood_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Trample],
        ..creature("Havenwood Wurm", cost(&[generic(6), g()]), vec![CreatureType::Wurm], 5, 6)
    }
}
