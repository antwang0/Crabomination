//! EDHREC-ranked Commander cards no list had yet (ranks 25,000-26,000).
//! Tests in `tests/recent_b/cmdr_dec22_v.rs`.

use std::sync::Arc;

use crate::card::{ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, ConditionalEquipBonus, CounterType, CreatureType, EnchantmentSubtype, EquipBonus, EquipScale, EventKind, EventScope, EventSpec, Keyword, LandType, LevelBand, PlaneswalkerSubtype, SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility};
use crate::effect::shortcut::{target_filtered, target_any, etb, intervening_if, recheck_filter, raid_etb, on_attack, revolt_etb, on_dies, on_cast, backup, flurry, afflict, enlist, bolster_value, fabricate, declare_target_opponent};
use crate::effect::{Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, ManaSymbol, b, cost, g, generic, hybrid, r, u, w, x};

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

fn spent(color: Color) -> Predicate {
    Predicate::ManaSpentOfColorAtLeast { color, at_least: 1 }
}

fn end_step_if(cond: Predicate, effect: Effect) -> TriggeredAbility {
    filtered(step(TurnStep::End, EventScope::YourControl, effect), cond)
}

fn grows_if(description: &'static str, condition: Predicate, power: i32, toughness: i32) -> StaticAbility {
    static_ab(description, StaticEffect::PumpSelfIf { condition, power, toughness, keywords: vec![] })
}

fn leveler(name: &'static str, mana: ManaCost, level: ManaCost, types: Vec<CreatureType>, pt: (i32, i32), bands: Vec<LevelBand>) -> CardDefinition {
    CardDefinition {
        level_bands: bands,
        activated_abilities: vec![level_up(level)],
        ..creature(name, mana, types, pt.0, pt.1)
    }
}

fn bounce_yours(filter: R, count: i32, up_to: bool) -> Effect {
    Effect::MoveChosen {
        from: each(yours(filter)),
        filter: None,
        count: Value::Const(count),
        up_to,
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
    }
}

fn runemark(name: &'static str, mana: ManaCost, keyword: Keyword, one: Color, two: Color) -> CardDefinition {
    aura(
        name,
        mana,
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 2,
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::Any,
                keywords: vec![keyword],
                condition: Some(controls_color(R::Permanent, one, two)),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

fn controls_color(kind: R, one: Color, two: Color) -> Predicate {
    Predicate::SelectorExists(each(yours(kind.and(R::HasColor(one).or(R::HasColor(two))))))
}

fn scarab(name: &'static str, color: Color) -> CardDefinition {
    aura(
        name,
        cost(&[w()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::CantBeBlockedBy(Arc::new(R::HasColor(color)))],
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::Any,
                power: 2,
                toughness: 2,
                condition: Some(Predicate::SelectorExists(each(
                    R::Permanent.and(R::HasColor(color)).and(R::ControlledByOpponent),
                ))),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

fn alara_blade(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, keyword: Keyword) -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you control another multicolored permanent, this creature gets +1/+1 and has the listed keyword.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::SelectorExists(each(yours(R::Multicolored.and(R::OtherThanSource)))),
                power: 1,
                toughness: 1,
                keywords: vec![keyword],
            },
        ),
        ..creature(name, mana, types, 2, 1)
    }
}

fn pays_energy_for_servo() -> TriggeredAbility {
    on_attack(may(
        "Pay {E}{E} for a Servo?",
        Effect::PayEnergy {
            amount: 2,
            then: Box::new(mint(
                Value::ONE,
                TokenDefinition {
                    card_types: vec![CardType::Artifact, CardType::Creature],
                    ..token("Servo", 1, 1, vec![], vec![CreatureType::Servo])
                },
            )),
        },
    ))
}

fn zombie(types: Vec<CreatureType>) -> TokenDefinition {
    token("Zombie", 2, 2, vec![Color::Black], types)
}

fn party() -> Value {
    Value::PartyCount
}

fn self_keywords_if(description: &'static str, condition: Predicate, keywords: Vec<Keyword>) -> Vec<StaticAbility> {
    ab(description, StaticEffect::PumpSelfIf { condition, power: 0, toughness: 0, keywords })
}

/// Zombie Musher — {3}{B} 2/3 snow landwalker. {S}: regenerate.
pub fn zombie_musher() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        keywords: vec![Keyword::LandwalkFiltered(Arc::new(R::Land.and(R::IsSnow)))],
        activated_abilities: vec![act(cost(&[ManaSymbol::Snow]), Effect::Regenerate { what: Selector::This })],
        ..creature("Zombie Musher", cost(&[generic(3), b()]), vec![CreatureType::Zombie], 2, 3)
    }
}

/// Sigiled Sentinel — {2}{W} 2/2 vigilance, backup 1.
pub fn sigiled_sentinel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![backup(1, vec![Keyword::Vigilance])],
        ..creature("Sigiled Sentinel", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Knight], 2, 2)
    }
}

/// Blitz Hellion — {3}{R}{G} 7/7 trample, haste. Each end step its owner shuffles it into their library.
pub fn blitz_hellion() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample, Keyword::Haste],
        triggered_abilities: vec![step(
            TurnStep::End,
            EventScope::AnyPlayer,
            Effect::Move {
                what: Selector::This,
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled },
            },
        )],
        ..creature("Blitz Hellion", cost(&[generic(3), r(), g()]), vec![CreatureType::Hellion], 7, 7)
    }
}

/// Exemplar of Strength — {1}{G} 4/4. ETB: three -1/-1 counters on your target creature. Attacks: remove one from it to gain 1 life.
pub fn exemplar_of_strength() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::AddCounter {
                what: target_filtered(yours(R::Creature)),
                kind: CounterType::MinusOneMinusOne,
                amount: Value::Const(3),
            }),
            on_attack(when(
                Predicate::SourceHasCountersAtLeast { counter: CounterType::MinusOneMinusOne, n: 1 },
                Effect::Seq(vec![
                    Effect::RemoveCounter {
                        what: Selector::This,
                        kind: CounterType::MinusOneMinusOne,
                        amount: Value::ONE,
                    },
                    gain(1),
                ]),
            )),
        ],
        ..creature("Exemplar of Strength", cost(&[generic(1), g()]), vec![CreatureType::Human, CreatureType::Warrior], 4, 4)
    }
}

/// Dawnfeather Eagle — {4}{W} 3/3 flier. ETB: your creatures get +1/+1 and vigilance.
pub fn dawnfeather_eagle() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            pump(each(yours(R::Creature)), 1, 1),
            grant_eot(each(yours(R::Creature)), Keyword::Vigilance),
        ]))],
        ..creature("Dawnfeather Eagle", cost(&[generic(4), w()]), vec![CreatureType::Bird], 3, 3)
    }
}

/// Wakedancer — {2}{B} 2/2. Morbid — ETB: a 2/2 Zombie.
pub fn wakedancer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(filtered(
            etb(mint(Value::ONE, zombie(vec![CreatureType::Zombie]))),
            Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::ONE },
        ))],
        ..creature("Wakedancer", cost(&[generic(2), b()]), vec![CreatureType::Human, CreatureType::Shaman], 2, 2)
    }
}

/// Vengeant Earth — {1}{G} instant. Your creature or land becomes a hasty 4/4 Elemental that must be blocked this turn.
pub fn vengeant_earth() -> CardDefinition {
    card(
        "Vengeant Earth",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::BecomeCreature {
                what: permanents(yours(R::Creature.or(R::Land))),
                power: Value::Const(4),
                toughness: Value::Const(4),
                creature_types: vec![CreatureType::Elemental],
                keywords: vec![Keyword::Haste],
                duration: Duration::EndOfTurn,
            },
            grant_eot(Selector::Target(0), Keyword::MustBeBlocked),
        ]),
    )
}

/// Draugr's Helm — {1}{B} Equipment: +2/+2, menace. ETB: pay {2}{B} for a Zombie Berserker wearing it. Equip {4}.
pub fn draugrs_helm() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may_pay(
            "Pay {2}{B} for a Zombie Berserker?",
            cost(&[generic(2), b()]),
            Effect::Seq(vec![
                mint(
                    Value::ONE,
                    TokenDefinition {
                        name: "Zombie Berserker".into(),
                        ..zombie(vec![CreatureType::Zombie, CreatureType::Berserker])
                    },
                ),
                Effect::Attach { what: Selector::This, to: Selector::LastCreatedToken },
            ]),
        ))],
        ..equipment(
            "Draugr's Helm",
            cost(&[generic(1), b()]),
            cost(&[generic(4)]),
            EquipBonus { power: 2, toughness: 2, keywords: vec![Keyword::Menace], ..Default::default() },
        )
    }
}

/// Cascade Seer — {3}{U} 3/3. ETB: scry X, the creatures in your party.
pub fn cascade_seer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Scry { who: PlayerRef::You, amount: party() })],
        ..creature("Cascade Seer", cost(&[generic(3), u()]), vec![CreatureType::Merfolk, CreatureType::Wizard], 3, 3)
    }
}

/// Aether Inspector — {3}{W} 2/3 vigilance. ETB: {E}{E}. Attacks: pay {E}{E} for a Servo.
pub fn aether_inspector() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![etb(Effect::AddEnergy(Value::Const(2))), pays_energy_for_servo()],
        ..creature("Aether Inspector", cost(&[generic(3), w()]), vec![CreatureType::Dwarf, CreatureType::Artificer], 2, 3)
    }
}

/// Aether Herder — {3}{G} 3/3. ETB: {E}{E}. Attacks: pay {E}{E} for a Servo.
pub fn aether_herder() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AddEnergy(Value::Const(2))), pays_energy_for_servo()],
        ..creature(
            "Aether Herder",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elf, CreatureType::Artificer, CreatureType::Druid],
            3,
            3,
        )
    }
}

/// Grotag Bug-Catcher — {1}{R} 1/2 trample. Attacks: +1/+0 per creature in your party.
pub fn grotag_bug_catcher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(Effect::PumpPT {
            what: Selector::This,
            power: party(),
            toughness: Value::ZERO,
            duration: Duration::EndOfTurn,
        })],
        ..creature("Grotag Bug-Catcher", cost(&[generic(1), r()]), vec![CreatureType::Goblin, CreatureType::Warrior], 1, 2)
    }
}

/// Drana's Silencer — {5}{B} 3/2. ETB: an opponent's creature gets -X/-X, X the creatures in your party.
pub fn dranas_silencer() -> CardDefinition {
    let less = || Value::Negate(Arc::new(party()));
    CardDefinition {
        triggered_abilities: vec![etb(Effect::PumpPT {
            what: opposing(R::Creature),
            power: less(),
            toughness: less(),
            duration: Duration::EndOfTurn,
        })],
        ..creature("Drana's Silencer", cost(&[generic(5), b()]), vec![CreatureType::Vampire, CreatureType::Rogue], 3, 2)
    }
}

/// Black Scarab — {W} Aura. Black creatures can't block it; +2/+2 while an opponent controls a black permanent.
pub fn black_scarab() -> CardDefinition {
    scarab("Black Scarab", Color::Black)
}

/// White Scarab — {W} Aura. White creatures can't block it; +2/+2 while an opponent controls a white permanent.
pub fn white_scarab() -> CardDefinition {
    scarab("White Scarab", Color::White)
}

/// Blue Scarab — {W} Aura. Blue creatures can't block it; +2/+2 while an opponent controls a blue permanent.
pub fn blue_scarab() -> CardDefinition {
    scarab("Blue Scarab", Color::Blue)
}

/// Sultai Runemark — {2}{B} Aura: +2/+2, deathtouch while you control a green or blue permanent.
pub fn sultai_runemark() -> CardDefinition {
    runemark("Sultai Runemark", cost(&[generic(2), b()]), Keyword::Deathtouch, Color::Green, Color::Blue)
}

/// Temur Runemark — {2}{G} Aura: +2/+2, trample while you control a blue or red permanent.
pub fn temur_runemark() -> CardDefinition {
    runemark("Temur Runemark", cost(&[generic(2), g()]), Keyword::Trample, Color::Blue, Color::Red)
}

/// Mardu Runemark — {2}{R} Aura: +2/+2, first strike while you control a white or black permanent.
pub fn mardu_runemark() -> CardDefinition {
    runemark("Mardu Runemark", cost(&[generic(2), r()]), Keyword::FirstStrike, Color::White, Color::Black)
}

/// Evangelize — {4}{W} sorcery, buyback {2}{W}{W}. Gain control of a creature an opponent picks from their own.
pub fn evangelize() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Buyback(cost(&[generic(2), w(), w()]))],
        ..card(
            "Evangelize",
            cost(&[generic(4), w()]),
            CardType::Sorcery,
            Effect::OpponentChoosesPermanentThen {
                filter: R::Creature,
                body: Box::new(Effect::GainControl {
                    what: Selector::Target(0),
                    to: None,
                    duration: Duration::Permanent,
                }),
                chooser: None,
                theirs: true,
                untargeted: false,
            },
        )
    }
}

/// Glint-Sleeve Artisan — {2}{W} 2/2 fabricate 1.
pub fn glint_sleeve_artisan() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![fabricate(1)],
        ..creature("Glint-Sleeve Artisan", cost(&[generic(2), w()]), vec![CreatureType::Dwarf, CreatureType::Artificer], 2, 2)
    }
}

/// Visionary Augmenter — {2}{W}{W} 2/1 fabricate 2.
pub fn visionary_augmenter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![fabricate(2)],
        ..creature("Visionary Augmenter", cost(&[generic(2), w(), w()]), vec![CreatureType::Dwarf, CreatureType::Artificer], 2, 1)
    }
}

/// Harmony of Nature — {2}{G} sorcery. Tap any number of your creatures; 4 life for each.
pub fn harmony_of_nature() -> CardDefinition {
    card(
        "Harmony of Nature",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        Effect::TapAnyNumberThen {
            filter: R::Creature,
            body: Box::new(Effect::GainLife {
                who: Selector::You,
                amount: Value::Times(Arc::new(Value::XFromCost), Arc::new(Value::Const(4))),
            }),
        },
    )
}

/// Dagger of the Worthy — {2} Equipment: +2/+0, afflict 1. Equip {2}.
pub fn dagger_of_the_worthy() -> CardDefinition {
    equipment(
        "Dagger of the Worthy",
        cost(&[generic(2)]),
        cost(&[generic(2)]),
        EquipBonus { power: 2, triggered_abilities: vec![afflict(1)], ..Default::default() },
    )
}

/// Locked in the Cemetery — {1}{U} Aura. ETB with five cards in your graveyard: tap the creature. It doesn't untap.
pub fn locked_in_the_cemetery() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(intervening_if(filtered(
            etb(Effect::Tap { what: enchanted() }),
            Predicate::ValueAtLeast(Value::GraveyardSizeOf(PlayerRef::You), Value::Const(5)),
        )))],
        static_abilities: ab(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap { applies_to: enchanted() },
        ),
        ..aura("Locked in the Cemetery", cost(&[generic(1), u()]), R::Creature, EquipBonus::default())
    }
}

/// Haunting Figment — {1}{U} 2/1 vigilance, unblockable once you've cast an instant or sorcery this turn.
pub fn haunting_figment() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        static_abilities: self_keywords_if(
            "This creature can't be blocked as long as you've cast an instant or sorcery spell this turn.",
            Predicate::InstantsOrSorceriesCastThisTurnAtLeast { who: PlayerRef::You, at_least: Value::ONE },
            vec![Keyword::Unblockable],
        ),
        ..creature("Haunting Figment", cost(&[generic(1), u()]), vec![CreatureType::Illusion], 2, 1)
    }
}

/// Tower Geist — {3}{U} 2/2 flier. ETB: of your top two, one to hand and one to the graveyard.
pub fn tower_geist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(2),
            rest_to_graveyard: true,
            ..Default::default()
        })))],
        ..creature("Tower Geist", cost(&[generic(3), u()]), vec![CreatureType::Spirit], 2, 2)
    }
}

/// Sultai Soothsayer — {2}{B}{G}{U} 2/5. ETB: of your top four, one to hand and the rest to the graveyard.
pub fn sultai_soothsayer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(4),
            rest_to_graveyard: true,
            ..Default::default()
        })))],
        ..creature(
            "Sultai Soothsayer",
            cost(&[generic(2), b(), g(), u()]),
            vec![CreatureType::Snake, CreatureType::Shaman],
            2,
            5,
        )
    }
}

/// Bloodsky Berserker — {1}{B} 1/1. Your second spell each turn: two +1/+1 counters and menace this turn.
pub fn bloodsky_berserker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![flurry(Effect::Seq(vec![
            counters(Selector::This, 2),
            grant_eot(Selector::This, Keyword::Menace),
        ]))],
        ..creature("Bloodsky Berserker", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Berserker], 1, 1)
    }
}

/// Streetwise Negotiator — {1}{G} 0/2 that assigns combat damage by toughness, backup 1.
pub fn streetwise_negotiator() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::AssignsCombatDamageByToughness],
        triggered_abilities: vec![backup(1, vec![Keyword::AssignsCombatDamageByToughness])],
        ..creature("Streetwise Negotiator", cost(&[generic(1), g()]), vec![CreatureType::Cat, CreatureType::Citizen], 0, 2)
    }
}

/// Chomping Kavu — {3}{G} 3/3 that creatures with power 2 or less can't block, backup 1.
pub fn chomping_kavu() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2)],
        triggered_abilities: vec![backup(1, vec![Keyword::CantBeBlockedByPowerAtMost(2)])],
        ..creature("Chomping Kavu", cost(&[generic(3), g()]), vec![CreatureType::Kavu], 3, 3)
    }
}

/// Linebreaker Baloth — {3}{G}{G} 4/5 enlist that creatures with power 2 or less can't block.
pub fn linebreaker_baloth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2)],
        triggered_abilities: vec![enlist()],
        ..creature("Linebreaker Baloth", cost(&[generic(3), g(), g()]), vec![CreatureType::Beast], 4, 5)
    }
}

/// Veteran's Powerblade — {3} Equipment: +2/+0. Equip Soldier {W}, equip {2}.
pub fn veterans_powerblade() -> CardDefinition {
    CardDefinition {
        equip_filtered_cost: Some((creature_of(CreatureType::Soldier), cost(&[w()]))),
        ..equipment(
            "Veteran's Powerblade",
            cost(&[generic(3)]),
            cost(&[generic(2)]),
            EquipBonus { power: 2, ..Default::default() },
        )
    }
}

/// Mystic Skyfish — {2}{U} 3/1. Your second card each turn: flying this turn.
pub fn mystic_skyfish() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::NthCardDrawnThisTurn(2), EventScope::YourControl),
            effect: grant_eot(Selector::This, Keyword::Flying),
        }],
        ..creature("Mystic Skyfish", cost(&[generic(2), u()]), vec![CreatureType::Fish], 3, 1)
    }
}

/// In Oketra's Name — {1}{W} instant. Your Zombies get +2/+1, your other creatures +1/+1.
pub fn in_oketras_name() -> CardDefinition {
    let zombies = || creature_of(CreatureType::Zombie);
    card(
        "In Oketra's Name",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(each(yours(zombies())), 2, 1),
            pump(each(yours(R::Creature.and(zombies().negate()))), 1, 1),
        ]),
    )
}

/// River Heralds' Boon — {1}{G} instant. A +1/+1 counter on a creature, and one on up to one Merfolk.
pub fn river_heralds_boon() -> CardDefinition {
    card(
        "River Heralds' Boon",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::SlotGroups(vec![
            counters(target_filtered(R::Creature), 1),
            up_to(1, R::Permanent.and(creature_of(CreatureType::Merfolk)), counters(Selector::Target(0), 1)),
        ]),
    )
}

/// Heartmender — {2}{G/W}{G/W} 2/2 persist. Your upkeep: a -1/-1 counter off each creature you control.
pub fn heartmender() -> CardDefinition {
    let gw = || hybrid(Color::Green, Color::White);
    CardDefinition {
        keywords: vec![Keyword::Persist],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::RemoveCounter {
                what: each(yours(R::Creature)),
                kind: CounterType::MinusOneMinusOne,
                amount: Value::ONE,
            },
        )],
        ..creature("Heartmender", cost(&[generic(2), gw(), gw()]), vec![CreatureType::Elemental], 2, 2)
    }
}

/// Trigon of Corruption — {4} artifact with three charge counters. {B}{B}, {T}: add one. {2}, {T}, remove one: a -1/-1 counter.
pub fn trigon_of_corruption() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(CounterType::Charge, Value::Const(3)),
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[b(), b()]),
                    Effect::AddCounter { what: Selector::This, kind: CounterType::Charge, amount: Value::ONE },
                )
            },
            ActivatedAbility {
                tap_cost: true,
                remove_counter_cost: Some((CounterType::Charge, 1)),
                ..act(
                    cost(&[generic(2)]),
                    Effect::AddCounter {
                        what: target_filtered(R::Creature),
                        kind: CounterType::MinusOneMinusOne,
                        amount: Value::ONE,
                    },
                )
            },
        ],
        ..permanent("Trigon of Corruption", cost(&[generic(4)]), CardType::Artifact)
    }
}

/// Shrewd Negotiation — {4}{U} sorcery. Swap your artifact for an artifact or creature you don't control.
pub fn shrewd_negotiation() -> CardDefinition {
    card(
        "Shrewd Negotiation",
        cost(&[generic(4), u()]),
        CardType::Sorcery,
        Effect::ExchangeControl {
            a: Selector::TargetFiltered { slot: 0, filter: yours(R::Artifact) },
            b: Selector::TargetFiltered {
                slot: 1,
                filter: R::Artifact.or(R::Creature).and(R::ControlledByYou.negate()),
            },
        },
    )
}

/// Brown Ouphe — {G} 1/1. {1}{G}, {T}: counter target activated ability from an artifact source.
pub fn brown_ouphe() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(1), g()]),
                Effect::CounterAbility {
                    what: target_filtered(
                        R::Artifact.and(R::HasAbilityOnStack).and(R::HasTriggeredAbilityOnStack.negate()),
                    ),
                },
            )
        }],
        ..creature("Brown Ouphe", cost(&[g()]), vec![CreatureType::Ouphe], 1, 1)
    }
}

/// Protocol Knight — {3}{U} 3/4. ETB: tap an opponent's creature, with a stun counter if you control another Knight.
pub fn protocol_knight() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Tap { what: opposing(R::Creature) },
            when(
                Predicate::SelectorExists(each(yours(
                    R::Permanent.and(creature_of(CreatureType::Knight)).and(R::OtherThanSource),
                ))),
                Effect::AddCounter { what: Selector::Target(0), kind: CounterType::Stun, amount: Value::ONE },
            ),
        ]))],
        ..creature("Protocol Knight", cost(&[generic(3), u()]), vec![CreatureType::Human, CreatureType::Knight], 3, 4)
    }
}

/// Red Ward — {W} Aura. Protection from red, which doesn't remove the Aura.
pub fn red_ward() -> CardDefinition {
    aura(
        "Red Ward",
        cost(&[w()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::Protection(Color::Red)],
            protection_keeps_self: true,
            ..Default::default()
        },
    )
}

/// Dismal Failure — {2}{U}{U} instant. Counter target spell; its controller discards a card.
pub fn dismal_failure() -> CardDefinition {
    card(
        "Dismal Failure",
        cost(&[generic(2), u(), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack) },
            Effect::Discard {
                who: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0)))),
                amount: Value::ONE,
                random: false,
            },
        ]),
    )
}

/// Phantasmal Form — {2}{U} instant. Up to two creatures become 3/3 fliers, blue Illusions too, this turn; draw a card.
pub fn phantasmal_form() -> CardDefinition {
    card(
        "Phantasmal Form",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            up_to(
                2,
                R::Creature,
                Effect::Seq(vec![
                    Effect::SetBasePT {
                        what: Selector::Target(0),
                        power: Value::Const(3),
                        toughness: Value::Const(3),
                        duration: Duration::EndOfTurn,
                    },
                    grant_eot(Selector::Target(0), Keyword::Flying),
                    Effect::BecomeColor {
                        what: Selector::Target(0),
                        colors: vec![Color::Blue],
                        duration: Duration::EndOfTurn,
                        additive: true,
                    },
                    Effect::AddCreatureTypes {
                        what: Selector::Target(0),
                        creature_types: vec![CreatureType::Illusion],
                        duration: Duration::EndOfTurn,
                    },
                ]),
            ),
            draw(1),
        ]),
    )
}

/// Rite of Undoing — {4}{U} instant, delve. Bounce your nonland permanent and one you don't control.
pub fn rite_of_undoing() -> CardDefinition {
    let slot = |slot, side: R| Selector::TargetFiltered { slot, filter: R::Permanent.and(R::Nonland).and(side) };
    CardDefinition {
        keywords: vec![Keyword::Delve],
        ..card(
            "Rite of Undoing",
            cost(&[generic(4), u()]),
            CardType::Instant,
            Effect::Seq(vec![to_hand(slot(0, R::ControlledByYou)), to_hand(slot(1, R::ControlledByYou.negate()))]),
        )
    }
}

/// Panicked Bystander // Cackling Culprit — {1}{W} 2/2. Your creatures dying gain 1 life; an end step after gaining 3 flips it to a 3/5 with {1}{B}: deathtouch.
pub fn panicked_bystander() -> CardDefinition {
    let mourns = || TriggeredAbility {
        event: EventSpec::new(EventKind::CreatureDied, EventScope::YourControl),
        effect: gain(1),
    };
    CardDefinition {
        triggered_abilities: vec![
            mourns(),
            intervening_if(end_step_if(
                Predicate::LifeGainedThisTurnAtLeast { who: PlayerRef::You, at_least: Value::Const(3) },
                Effect::Transform { what: Selector::This },
            )),
        ],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![mourns()],
            activated_abilities: vec![act(cost(&[generic(1), b()]), grant_eot(Selector::This, Keyword::Deathtouch))],
            ..back("Cackling Culprit", vec![Color::Black], vec![CreatureType::Human, CreatureType::Rogue], 3, 5)
        })),
        ..creature("Panicked Bystander", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Peasant], 2, 2)
    }
}

/// Vengeful Warchief — {4}{B} 4/4. The first time you lose life each turn: a +1/+1 counter.
pub fn vengeful_warchief() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LifeLost, EventScope::YourControl)
                .with_filter(Predicate::FirstBatchThisTurn {
                    who: PlayerRef::You,
                    kind: crate::effect::FirstBatchKind::LifeLost,
                })
                .once_per_turn(),
            effect: counters(Selector::This, 1),
        }],
        ..creature("Vengeful Warchief", cost(&[generic(4), b()]), vec![CreatureType::Orc, CreatureType::Warrior], 4, 4)
    }
}

/// Stormwing Dragon — {5}{R} 3/3 flying, first strike, megamorph {5}{R}{R}. Turned face up: a +1/+1 counter on each other Dragon you control.
pub fn stormwing_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::FirstStrike, Keyword::Megamorph(cost(&[generic(5), r(), r()]))],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::TurnedFaceUp, EventScope::SelfSource),
            effect: counters(
                each(yours(R::Creature.and(creature_of(CreatureType::Dragon)).and(R::OtherThanSource))),
                1,
            ),
        }],
        ..creature("Stormwing Dragon", cost(&[generic(5), r()]), vec![CreatureType::Dragon], 3, 3)
    }
}

/// Kulrath Mystic — {2}{U} 2/4. Casting a spell of mana value 4 or greater: +2/+0 and vigilance.
pub fn kulrath_mystic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![cast_trigger(
            R::ManaValueAtLeast(4),
            Effect::Seq(vec![pump(Selector::This, 2, 0), grant_eot(Selector::This, Keyword::Vigilance)]),
        )],
        ..creature("Kulrath Mystic", cost(&[generic(2), u()]), vec![CreatureType::Elemental, CreatureType::Wizard], 2, 4)
    }
}

/// Expedition Lookout — {1}{U} 2/3 defender. While an opponent has eight cards in their graveyard it can attack and can't be blocked.
pub fn expedition_lookout() -> CardDefinition {
    let deep = || {
        Predicate::ValueAtLeast(Value::GreatestGraveyardSizeAmong(PlayerRef::EachOpponent), Value::Const(8))
    };
    CardDefinition {
        keywords: vec![Keyword::Defender],
        static_abilities: vec![
            static_ab(
                "As long as an opponent has eight or more cards in their graveyard, this creature can attack as though it didn't have defender.",
                StaticEffect::CanAttackIgnoringDefenderWhile { condition: deep() },
            ),
            static_ab(
                "As long as an opponent has eight or more cards in their graveyard, this creature can't be blocked.",
                StaticEffect::SelfHasKeywordWhilePredicate { keyword: Keyword::Unblockable, condition: deep() },
            ),
        ],
        ..creature("Expedition Lookout", cost(&[generic(1), u()]), vec![CreatureType::Merfolk, CreatureType::Rogue], 2, 3)
    }
}

/// Artful Takedown — {2}{U}{B} instant. One or both: tap a creature; a creature gets -2/-4.
pub fn artful_takedown() -> CardDefinition {
    card(
        "Artful Takedown",
        cost(&[generic(2), u(), b()]),
        CardType::Instant,
        one_or_both(
            Effect::Tap { what: target_filtered(R::Creature) },
            pump(target_filtered(R::Creature), -2, -4),
        ),
    )
}

fn one_or_both(a: Effect, b: Effect) -> Effect {
    Effect::ChooseModesCast { modes: vec![a, b], min: 1, max: 2, allow_repeats: false }
}

/// Branching Bolt — {1}{R}{G} instant. One or both: 3 damage to a flier; 3 damage to a nonflier.
pub fn branching_bolt() -> CardDefinition {
    let flies = || R::HasKeyword(Keyword::Flying);
    card(
        "Branching Bolt",
        cost(&[generic(1), r(), g()]),
        CardType::Instant,
        one_or_both(
            deal(target_filtered(R::Creature.and(flies())), Value::Const(3)),
            deal(target_filtered(R::Creature.and(flies().negate())), Value::Const(3)),
        ),
    )
}

/// Obscura Ascendancy — {W}{U}{B} enchantment. Casting a spell one above its soul counters adds one and a flying 2/2 Spirit; at five, your Spirits get +3/+3.
pub fn obscura_ascendancy() -> CardDefinition {
    let souls = || Value::CountersOn { what: Arc::new(Selector::This), kind: CounterType::Soul };
    CardDefinition {
        triggered_abilities: vec![recheck_filter(filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
                effect: Effect::Seq(vec![
                    Effect::AddCounter { what: Selector::This, kind: CounterType::Soul, amount: Value::ONE },
                    mint(
                        Value::ONE,
                        TokenDefinition {
                            keywords: vec![Keyword::Flying],
                            ..token("Spirit", 2, 2, vec![Color::White], vec![CreatureType::Spirit])
                        },
                    ),
                ]),
            },
            Predicate::ValueEquals(
                Value::ManaValueOf(Arc::new(Selector::TriggerSource)),
                Value::Sum(vec![souls(), Value::ONE]),
            ),
        ))],
        static_abilities: ab(
            "As long as there are five or more soul counters on this enchantment, Spirits you control get +3/+3.",
            StaticEffect::WhileCountersAtLeast {
                kind: CounterType::Soul,
                n: 5,
                inner: Box::new(StaticEffect::PumpPT {
                    applies_to: each(yours(R::Creature.and(creature_of(CreatureType::Spirit)))),
                    power: 3,
                    toughness: 3,
                }),
            },
        ),
        ..permanent("Obscura Ascendancy", cost(&[w(), u(), b()]), CardType::Enchantment)
    }
}

/// Redeem the Lost — {1}{W} instant. Your creature gains protection from a color; clash, and a win returns this to hand.
pub fn redeem_the_lost() -> CardDefinition {
    card(
        "Redeem the Lost",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::GrantProtectionFromChosenColor {
                what: target_filtered(yours(R::Creature)),
                duration: Duration::EndOfTurn,
            },
            Effect::ClashWithOpponent {
                on_win: Box::new(Effect::ReturnResolvingSpellToHand),
                on_lose: None,
                with: None,
            },
        ]),
    )
}

/// Silkweaver Elite — {2}{G} 2/2 reach. Revolt — ETB: draw a card.
pub fn silkweaver_elite() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![intervening_if(revolt_etb(draw(1)))],
        ..creature("Silkweaver Elite", cost(&[generic(2), g()]), vec![CreatureType::Elf, CreatureType::Archer], 2, 2)
    }
}

/// Mardu Hordechief — {2}{W} 2/3. Raid — ETB: a 1/1 Warrior.
pub fn mardu_hordechief() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(raid_etb(mint(
            Value::ONE,
            token("Warrior", 1, 1, vec![Color::White], vec![CreatureType::Warrior]),
        )))],
        ..creature("Mardu Hordechief", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Warrior], 2, 3)
    }
}

/// Autumnal Gloom // Ancient of the Equinox — {2}{G} enchantment. {B}: mill a card. Delirium at your end step makes it a 4/4 trample, hexproof Treefolk.
pub fn autumnal_gloom() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[b()]), Effect::Mill { who: Selector::You, amount: Value::ONE })],
        triggered_abilities: vec![intervening_if(end_step_if(
            Predicate::DeliriumActive { who: PlayerRef::You },
            Effect::Transform { what: Selector::This },
        ))],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Trample, Keyword::Hexproof],
            ..back("Ancient of the Equinox", vec![Color::Green], vec![CreatureType::Treefolk], 4, 4)
        })),
        ..permanent("Autumnal Gloom", cost(&[generic(2), g()]), CardType::Enchantment)
    }
}

/// Cunning Breezedancer — {4}{W}{U} 4/4 flier. Casting a noncreature spell: +2/+2.
pub fn cunning_breezedancer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![cast_trigger(R::Noncreature, pump(Selector::This, 2, 2))],
        ..creature("Cunning Breezedancer", cost(&[generic(4), w(), u()]), vec![CreatureType::Dragon], 4, 4)
    }
}

/// Kaleidostone — {2} artifact. ETB: draw. {5}, {T}, sacrifice: {W}{U}{B}{R}{G}.
pub fn kaleidostone() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draw(1))],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_cost: true,
            ..act(
                cost(&[generic(5)]),
                Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(Color::ALL.to_vec()) },
            )
        }],
        ..permanent("Kaleidostone", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Filigree Fracture — {2}{G} instant. Destroy an artifact or enchantment; draw if it was blue or black.
pub fn filigree_fracture() -> CardDefinition {
    card(
        "Filigree Fracture",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy { what: permanents(R::Artifact.or(R::Enchantment)) },
            when(
                Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::HasColor(Color::Blue).or(R::HasColor(Color::Black)),
                },
                draw(1),
            ),
        ]),
    )
}

/// Supernatural Rescue — {3}{W} Aura, flash beside a Spirit. Cast: tap up to two creatures you don't control. +1/+2 on your creature.
pub fn supernatural_rescue() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This spell has flash as long as you control a Spirit.",
            StaticEffect::SelfFlashIf {
                condition: Predicate::SelectorExists(each(yours(
                    R::Permanent.and(creature_of(CreatureType::Spirit)),
                ))),
            },
        ),
        triggered_abilities: vec![on_cast(up_to(
            2,
            R::Creature.and(R::ControlledByYou.negate()),
            Effect::Tap { what: Selector::Target(0) },
        ))],
        ..aura(
            "Supernatural Rescue",
            cost(&[generic(3), w()]),
            yours(R::Creature),
            EquipBonus { power: 1, toughness: 2, ..Default::default() },
        )
    }
}

/// Ruthless Instincts — {2}{G} instant. A nonattacker gains reach and deathtouch and untaps, or an attacker gets +2/+2 and trample.
pub fn ruthless_instincts() -> CardDefinition {
    let gains = |keywords| Effect::GrantKeywords { what: Selector::Target(0), keywords, duration: Duration::EndOfTurn };
    card(
        "Ruthless Instincts",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            Effect::Seq(vec![
                Effect::Untap { what: target_filtered(R::Creature.and(R::IsAttacking.negate())), up_to: None },
                gains(vec![Keyword::Reach, Keyword::Deathtouch]),
            ]),
            Effect::Seq(vec![
                pump(target_filtered(R::Creature.and(R::IsAttacking)), 2, 2),
                gains(vec![Keyword::Trample]),
            ]),
        ]),
    )
}

/// Triumph of Cruelty — {2}{B} enchantment. Your upkeep: target opponent discards if you control the greatest power.
pub fn triumph_of_cruelty() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::Seq(vec![
                declare_target_opponent(),
                when(
                    Predicate::ControlsGreatestPowerCreature { who: PlayerRef::You },
                    Effect::Discard {
                        who: Selector::Player(PlayerRef::Target(0)),
                        amount: Value::ONE,
                        random: false,
                    },
                ),
            ]),
        )],
        ..permanent("Triumph of Cruelty", cost(&[generic(2), b()]), CardType::Enchantment)
    }
}

/// Elder Mastery — {3}{U}{B}{R} Aura: +3/+3, flying; the creature damaging a player makes them discard two.
pub fn elder_mastery() -> CardDefinition {
    CardDefinition {
        ..aura(
            "Elder Mastery",
            cost(&[generic(3), u(), b(), r()]),
            R::Creature,
            EquipBonus {
                power: 3,
                toughness: 3,
                keywords: vec![Keyword::Flying],
                triggered_abilities: vec![TriggeredAbility {
                    event: EventSpec::new(EventKind::DealsDamageToPlayer, EventScope::SelfSource),
                    effect: Effect::Discard {
                        who: Selector::Player(PlayerRef::TriggerEventPlayer),
                        amount: Value::Const(2),
                        random: false,
                    },
                }],
                triggers_on_equipment: true,
                ..Default::default()
            },
        )
    }
}

/// Ghirapur Guide — {2}{G} 3/2. {2}{G}: creatures with power 2 or less can't block your target creature this turn.
pub fn ghirapur_guide() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), g()]),
            grant_eot(target_filtered(yours(R::Creature)), Keyword::CantBeBlockedByPowerAtMost(2)),
        )],
        ..creature("Ghirapur Guide", cost(&[generic(2), g()]), vec![CreatureType::Elf, CreatureType::Scout], 3, 2)
    }
}

/// Unleash Shell — {3}{R}{R} instant. 5 damage to a creature or planeswalker, 2 to its controller.
pub fn unleash_shell() -> CardDefinition {
    card(
        "Unleash Shell",
        cost(&[generic(3), r(), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            deal(target_filtered(creature_or_walker()), Value::Const(5)),
            deal(Selector::Player(target_controller()), Value::Const(2)),
        ]),
    )
}

/// Feral Thallid — {3}{G}{G}{G} 6/3. Your upkeep: a spore counter. Remove three: regenerate.
pub fn feral_thallid() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::AddCounter { what: Selector::This, kind: CounterType::Spore, amount: Value::ONE },
        )],
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Spore, 3)),
            ..act(ManaCost::default(), Effect::Regenerate { what: Selector::This })
        }],
        ..creature("Feral Thallid", cost(&[generic(3), g(), g(), g()]), vec![CreatureType::Fungus], 6, 3)
    }
}

/// Pride of Lions — {3}{G}{G} 4/4 that may assign its combat damage as though unblocked.
pub fn pride_of_lions() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::AssignsDamageAsThoughUnblocked],
        ..creature("Pride of Lions", cost(&[generic(3), g(), g()]), vec![CreatureType::Cat], 4, 4)
    }
}

/// Everdawn Champion — {1}{W}{W} 2/2 that combat damage can't touch.
pub fn everdawn_champion() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Prevent all combat damage that would be dealt to this creature.",
            StaticEffect::PreventAllCombatDamageToThis,
        ),
        ..creature("Everdawn Champion", cost(&[generic(1), w(), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 2)
    }
}

/// Anointed Deacon — {4}{B} 3/3. Each of your combats: you may give a Vampire +2/+0.
pub fn anointed_deacon() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::BeginCombat,
            EventScope::YourControl,
            up_to(1, R::Creature.and(creature_of(CreatureType::Vampire)), pump(Selector::Target(0), 2, 0)),
        )],
        ..creature("Anointed Deacon", cost(&[generic(4), b()]), vec![CreatureType::Vampire, CreatureType::Cleric], 3, 3)
    }
}

/// Militant Angel — {3}{W}{W} 3/4 flying, lifelink. ETB: a vigilant 2/2 Knight per opponent you attacked this turn.
pub fn militant_angel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        triggered_abilities: vec![etb(mint(
            Value::OpponentsAttackedThisTurn,
            TokenDefinition {
                keywords: vec![Keyword::Vigilance],
                ..token("Knight", 2, 2, vec![Color::White], vec![CreatureType::Knight])
            },
        ))],
        ..creature("Militant Angel", cost(&[generic(3), w(), w()]), vec![CreatureType::Angel], 3, 4)
    }
}

/// Abuna Acolyte — {1}{W} 1/1. {T}: prevent the next 1 damage to any target, or the next 2 to an artifact creature.
pub fn abuna_acolyte() -> CardDefinition {
    let shield = |target, n| ActivatedAbility {
        tap_cost: true,
        effect: Effect::PreventNextDamage { target, amount: Value::Const(n) },
        ..Default::default()
    };
    CardDefinition {
        activated_abilities: vec![
            shield(target_any(), 1),
            shield(target_filtered(R::Artifact.and(R::Creature)), 2),
        ],
        ..creature("Abuna Acolyte", cost(&[generic(1), w()]), vec![CreatureType::Cat, CreatureType::Cleric], 1, 1)
    }
}

/// Harmless Assault — {2}{W}{W} instant. Attacking creatures deal no combat damage this turn.
pub fn harmless_assault() -> CardDefinition {
    card(
        "Harmless Assault",
        cost(&[generic(2), w(), w()]),
        CardType::Instant,
        Effect::PreventAllCombatDamageByMatchingThisTurn { filter: R::Creature.and(R::IsAttacking) },
    )
}

/// Warden of the Wall — {3} artifact, enters tapped. {T}: {C}. Off your turn it's a 2/3 flying Gargoyle.
pub fn warden_of_the_wall() -> CardDefinition {
    let off_turn = || Predicate::Not(Box::new(Predicate::IsTurnOf(PlayerRef::You)));
    CardDefinition {
        static_abilities: vec![
            crate::sets::enters_tapped(),
            static_ab(
                "During turns other than yours, this artifact is a 2/3 Gargoyle artifact creature with flying.",
                StaticEffect::SelfIsCreatureIf { sheds_planeswalker: false, condition: off_turn(), creature_types: vec![CreatureType::Gargoyle] },
            ),
            static_ab(
                "During turns other than yours, this artifact is 2/3.",
                StaticEffect::SetBasePtIf { condition: off_turn(), power: 2, toughness: 3 },
            ),
            static_ab(
                "During turns other than yours, this artifact has flying.",
                StaticEffect::SelfHasKeywordWhilePredicate { keyword: Keyword::Flying, condition: off_turn() },
            ),
        ],
        activated_abilities: vec![crate::sets::tap_add_colorless()],
        ..permanent("Warden of the Wall", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Ikiral Outrider — {1}{W} 1/2, level up {4}. 1-3: 2/6 vigilance. 4+: 3/10 vigilance.
pub fn ikiral_outrider() -> CardDefinition {
    leveler(
        "Ikiral Outrider",
        cost(&[generic(1), w()]),
        cost(&[generic(4)]),
        vec![CreatureType::Human, CreatureType::Soldier],
        (1, 2),
        vec![
            LevelBand { min: 1, max: Some(3), power: 2, toughness: 6, keywords: vec![Keyword::Vigilance] },
            LevelBand { min: 4, max: None, power: 3, toughness: 10, keywords: vec![Keyword::Vigilance] },
        ],
    )
}

/// Zulaport Enforcer — {B} 1/1, level up {4}. 1-2: 3/3. 3+: 5/5 only black creatures can block.
pub fn zulaport_enforcer() -> CardDefinition {
    leveler(
        "Zulaport Enforcer",
        cost(&[b()]),
        cost(&[generic(4)]),
        vec![CreatureType::Human, CreatureType::Warrior],
        (1, 1),
        vec![
            LevelBand { min: 1, max: Some(2), power: 3, toughness: 3, keywords: vec![] },
            LevelBand {
                min: 3,
                max: None,
                power: 5,
                toughness: 5,
                keywords: vec![Keyword::CantBeBlockedExceptBy(Arc::new(R::HasColor(Color::Black)))],
            },
        ],
    )
}

/// Sunbringer's Touch — {2}{G}{G} sorcery. Bolster X, your hand size; your creatures with +1/+1 counters gain trample.
pub fn sunbringers_touch() -> CardDefinition {
    card(
        "Sunbringer's Touch",
        cost(&[generic(2), g(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            bolster_value(Value::HandSizeOf(PlayerRef::You)),
            grant_eot(
                each(yours(R::Creature.and(R::WithCounter(CounterType::PlusOnePlusOne)))),
                Keyword::Trample,
            ),
        ]),
    )
}

/// Naya Hushblade — {R/W}{G} 2/1; +1/+1 and shroud beside another multicolored permanent.
pub fn naya_hushblade() -> CardDefinition {
    alara_blade(
        "Naya Hushblade",
        cost(&[hybrid(Color::Red, Color::White), g()]),
        vec![CreatureType::Elf, CreatureType::Rogue],
        Keyword::Shroud,
    )
}

/// Esper Stormblade — {W/B}{U} 2/1 artifact creature; +1/+1 and flying beside another multicolored permanent.
pub fn esper_stormblade() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..alara_blade(
            "Esper Stormblade",
            cost(&[hybrid(Color::White, Color::Black), u()]),
            vec![CreatureType::Vedalken, CreatureType::Wizard],
            Keyword::Flying,
        )
    }
}

/// Dark Inquiry — {2}{B} sorcery. Take a nonland card from target opponent's hand.
pub fn dark_inquiry() -> CardDefinition {
    card(
        "Dark Inquiry",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::DiscardChosen {
            from: target_filtered(R::OpponentPlayer),
            count: Value::ONE,
            filter: R::Nonland,
        },
    )
}

/// Trial of Ambition — {1}{B} enchantment. ETB: target opponent sacrifices a creature. A Cartouche of yours returns it to hand.
pub fn trial_of_ambition() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Sacrifice {
                who: target_filtered(R::OpponentPlayer),
                count: Value::ONE,
                filter: R::Creature,
            }),
            filtered(
                TriggeredAbility {
                    event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl),
                    effect: to_hand(Selector::This),
                },
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Cartouche),
                },
            ),
        ],
        ..permanent("Trial of Ambition", cost(&[generic(1), b()]), CardType::Enchantment)
    }
}

/// Keldon Overseer — {2}{R} 3/1 haste, kicker {3}{R}. Kicked: steal a creature for the turn.
pub fn keldon_overseer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(3), r()])), Keyword::Haste],
        triggered_abilities: vec![intervening_if(filtered(
            etb(Effect::Seq(vec![
                Effect::GainControl {
                    what: target_filtered(R::Creature),
                    to: None,
                    duration: Duration::EndOfTurn,
                },
                Effect::Untap { what: Selector::Target(0), up_to: None },
                grant_eot(Selector::Target(0), Keyword::Haste),
            ])),
            Predicate::SpellWasKicked,
        ))],
        ..creature("Keldon Overseer", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Warrior], 3, 1)
    }
}

/// Meria's Outrider — {4}{R} 4/4 reach. Domain — ETB: damage to each opponent per basic land type.
pub fn merias_outrider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![etb(deal(opponents(), Value::DomainCount(PlayerRef::You)))],
        ..creature("Meria's Outrider", cost(&[generic(4), r()]), vec![CreatureType::Elf, CreatureType::Archer], 4, 4)
    }
}

/// Screeching Bat // Stalking Vampire — {2}{B} 2/2 flier or 5/5. Your upkeep: {2}{B}{B} flips it.
pub fn screeching_bat() -> CardDefinition {
    let flips = || {
        step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            may_pay(
                "Transform it?",
                cost(&[generic(2), b(), b()]),
                Effect::Transform { what: Selector::This },
            ),
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![flips()],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![flips()],
            ..back("Stalking Vampire", vec![Color::Black], vec![CreatureType::Vampire], 5, 5)
        })),
        ..creature("Screeching Bat", cost(&[generic(2), b()]), vec![CreatureType::Bat], 2, 2)
    }
}

/// Soul-Strike Technique — {1}{W} Aura: +1/+1, vigilance; the creature dying manifests your top card.
pub fn soul_strike_technique() -> CardDefinition {
    aura(
        "Soul-Strike Technique",
        cost(&[generic(1), w()]),
        R::Creature,
        EquipBonus {
            power: 1,
            toughness: 1,
            keywords: vec![Keyword::Vigilance],
            triggered_abilities: vec![on_dies(Effect::Manifest { who: PlayerRef::You, amount: Value::ONE })],
            triggers_on_equipment: true,
            ..Default::default()
        },
    )
}

/// Battle Brawler — {1}{B} 2/2; +1/+0 and first strike while you control a red or white permanent.
pub fn battle_brawler() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you control a red or white permanent, this creature gets +1/+0 and has first strike.",
            StaticEffect::PumpSelfIf {
                condition: controls_color(R::Permanent, Color::Red, Color::White),
                power: 1,
                toughness: 0,
                keywords: vec![Keyword::FirstStrike],
            },
        ),
        ..creature("Battle Brawler", cost(&[generic(1), b()]), vec![CreatureType::Orc, CreatureType::Warrior], 2, 2)
    }
}

/// Geist-Fueled Scarecrow — {4} 4/4. Your creature spells cost {1} more.
pub fn geist_fueled_scarecrow() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        static_abilities: ab(
            "Creature spells you cast cost {1} more to cast.",
            StaticEffect::ColoredSpellTax { filter: R::Creature, more: cost(&[generic(1)]) },
        ),
        ..creature("Geist-Fueled Scarecrow", cost(&[generic(4)]), vec![CreatureType::Scarecrow], 4, 4)
    }
}

/// Yavimaya Sojourner — {7}{G} 4/6. Domain — costs {1} less per basic land type among your lands.
pub fn yavimaya_sojourner() -> CardDefinition {
    CardDefinition {
        self_cost_reduction_per: Some((Value::DomainCount(PlayerRef::You), 1)),
        ..creature("Yavimaya Sojourner", cost(&[generic(7), g()]), vec![CreatureType::Treefolk], 4, 6)
    }
}

/// Song of Stupefaction — {1}{U} Aura for a creature or Vehicle. ETB: you may mill two. -X/-0, X the permanent cards in your graveyard.
pub fn song_of_stupefaction() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(may(
            "Mill two cards?",
            Effect::Mill { who: Selector::You, amount: Value::Const(2) },
        ))],
        ..aura(
            "Song of Stupefaction",
            cost(&[generic(1), u()]),
            R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)),
            EquipBonus {
                scale: Some(EquipScale {
                    per_power: -1,
                    count_graveyard: Some(R::PermanentCard),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
    }
}

/// Tar Fiend — {5}{B} 4/4 devour 2. ETB: target player discards a card per creature devoured.
pub fn tar_fiend() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Devour(2)],
        triggered_abilities: vec![etb(Effect::Discard {
            who: target_filtered(R::Player),
            amount: Value::DevouredMatching(R::Any),
            random: false,
        })],
        ..creature("Tar Fiend", cost(&[generic(5), b()]), vec![CreatureType::Elemental], 4, 4)
    }
}

/// Dukhara Scavenger — {5}{B} 4/6. ETB: you may put an artifact or creature card from your graveyard on your library.
pub fn dukhara_scavenger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(up_to(
            1,
            R::Artifact.or(R::Creature).from_your_graveyard(),
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Top },
            },
        ))],
        ..creature("Dukhara Scavenger", cost(&[generic(5), b()]), vec![CreatureType::Crocodile], 4, 6)
    }
}

/// Yoke of the Damned — {1}{B} Aura. A creature dying destroys the enchanted creature.
pub fn yoke_of_the_damned() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer),
            effect: Effect::Destroy { what: enchanted() },
        }],
        ..aura("Yoke of the Damned", cost(&[generic(1), b()]), R::Creature, EquipBonus::default())
    }
}

/// Ambush Krotiq — {5}{G} 5/5 trample. ETB: return another creature you control to hand.
pub fn ambush_krotiq() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(bounce_yours(R::Creature.and(R::OtherThanSource), 1, false))],
        ..creature("Ambush Krotiq", cost(&[generic(5), g()]), vec![CreatureType::Insect], 5, 5)
    }
}

/// Grave Exchange — {4}{B}{B} sorcery. Your dead creature to hand; target player sacrifices a creature.
pub fn grave_exchange() -> CardDefinition {
    card(
        "Grave Exchange",
        cost(&[generic(4), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            to_hand(Selector::TargetFiltered { slot: 0, filter: R::Creature.from_your_graveyard() }),
            Effect::Sacrifice {
                who: Selector::TargetFiltered { slot: 1, filter: R::Player },
                count: Value::ONE,
                filter: R::Creature,
            },
        ]),
    )
}

/// Rhox Pummeler — {5}{G} 6/3 with a shield counter, and trample while it has one.
pub fn rhox_pummeler() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(CounterType::Shield, Value::ONE),
        static_abilities: self_keywords_if(
            "This creature has trample as long as it has a shield counter on it.",
            Predicate::SourceHasCountersAtLeast { counter: CounterType::Shield, n: 1 },
            vec![Keyword::Trample],
        ),
        ..creature("Rhox Pummeler", cost(&[generic(5), g()]), vec![CreatureType::Rhino, CreatureType::Soldier], 6, 3)
    }
}

/// Warden of the Eye — {2}{U}{R}{W} 3/3. ETB: return a noncreature, nonland card from your graveyard to hand.
pub fn warden_of_the_eye() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(to_hand(target_filtered(
            R::Noncreature.and(R::Nonland).from_your_graveyard(),
        )))],
        ..creature(
            "Warden of the Eye",
            cost(&[generic(2), u(), r(), w()]),
            vec![CreatureType::Djinn, CreatureType::Wizard],
            3,
            3,
        )
    }
}

/// Updraft — {1}{U} instant. A creature gains flying; draw at the next turn's upkeep.
pub fn updraft() -> CardDefinition {
    card(
        "Updraft",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            grant_eot(target_filtered(R::Creature), Keyword::Flying),
            Effect::AtNextTurnsUpkeep { body: Box::new(draw(1)) },
        ]),
    )
}

/// Storm Entity — {1}{R} 1/1 haste, entering with a +1/+1 counter per other spell cast this turn.
pub fn storm_entity() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        // Its own cast is in the tally; entering without being cast counts every spell.
        enters_with_counters: enters_with(
            CounterType::PlusOnePlusOne,
            Value::Diff(
                Arc::new(Value::SpellsCastThisTurnTotal),
                Arc::new(Value::OneIf(Box::new(Predicate::SourceWasCast))),
            ),
        ),
        ..creature("Storm Entity", cost(&[generic(1), r()]), vec![CreatureType::Elemental], 1, 1)
    }
}

/// Tolarian Geyser — {2}{U} sorcery, kicker {W}. Bounce a creature, draw; kicked, gain 3.
pub fn tolarian_geyser() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[w()]))],
        ..card(
            "Tolarian Geyser",
            cost(&[generic(2), u()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                to_hand(target_filtered(R::Creature)),
                draw(1),
                when(Predicate::SpellWasKicked, gain(3)),
            ]),
        )
    }
}

/// Arctic Aven — {2}{U} 2/1 flier, +1/+1 beside a Plains. {W}: lifelink.
pub fn arctic_aven() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![grows_if(
            "This creature gets +1/+1 as long as you control a Plains.",
            Predicate::SelectorExists(each(yours(R::HasLandType(LandType::Plains)))),
            1,
            1,
        )],
        activated_abilities: vec![act(cost(&[w()]), grant_eot(Selector::This, Keyword::Lifelink))],
        ..creature("Arctic Aven", cost(&[generic(2), u()]), vec![CreatureType::Bird, CreatureType::Wizard], 2, 1)
    }
}

/// Invert the Skies — {3}{G/U} instant. With {G} spent, opponents' creatures lose flying; with {U}, yours gain it.
pub fn invert_the_skies() -> CardDefinition {
    card(
        "Invert the Skies",
        cost(&[generic(3), hybrid(Color::Green, Color::Blue)]),
        CardType::Instant,
        Effect::Seq(vec![
            when(
                spent(Color::Green),
                Effect::LoseKeyword {
                    what: each(R::Creature.and(R::ControlledByOpponent)),
                    keyword: Keyword::Flying,
                    duration: Duration::EndOfTurn,
                },
            ),
            when(spent(Color::Blue), grant_eot(each(yours(R::Creature)), Keyword::Flying)),
        ]),
    )
}

/// Lumithread Field — {1}{W} enchantment, morph {1}{W}. Your creatures get +0/+1.
pub fn lumithread_field() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Morph(cost(&[generic(1), w()]))],
        static_abilities: ab(
            "Creatures you control get +0/+1.",
            StaticEffect::PumpPT { applies_to: each(yours(R::Creature)), power: 0, toughness: 1 },
        ),
        ..permanent("Lumithread Field", cost(&[generic(1), w()]), CardType::Enchantment)
    }
}

/// Bloodshot Trainee — {3}{R} 2/3. {T}, with power 4 or greater: 4 damage to a creature.
pub fn bloodshot_trainee() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            condition: Some(Predicate::EntityMatches { what: Selector::This, filter: R::PowerAtLeast(4) }),
            effect: deal(target_filtered(R::Creature), Value::Const(4)),
            ..Default::default()
        }],
        ..creature("Bloodshot Trainee", cost(&[generic(3), r()]), vec![CreatureType::Goblin, CreatureType::Warrior], 2, 3)
    }
}

/// Demonic Rising — {3}{B}{B} enchantment. Your end step with exactly one creature: a 5/5 flying Demon.
pub fn demonic_rising() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(end_step_if(
            Predicate::ValueEquals(Value::count(each(yours(R::Creature))), Value::ONE),
            mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Flying],
                    ..token("Demon", 5, 5, vec![Color::Black], vec![CreatureType::Demon])
                },
            ),
        ))],
        ..permanent("Demonic Rising", cost(&[generic(3), b(), b()]), CardType::Enchantment)
    }
}

/// Reclusive Artificer — {2}{U}{R} 2/3 haste. ETB: you may deal a creature damage equal to your artifact count.
pub fn reclusive_artificer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![etb(may(
            "Deal damage equal to the number of artifacts you control?",
            deal(target_filtered(R::Creature), Value::count(each(yours(R::Artifact)))),
        ))],
        ..creature("Reclusive Artificer", cost(&[generic(2), u(), r()]), vec![CreatureType::Human, CreatureType::Artificer], 2, 3)
    }
}

/// Favor of the Woods — {2}{G} Aura. The creature blocking gains you 3 life.
pub fn favor_of_the_woods() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Blocks, EventScope::EnchantedBySource),
            effect: gain(3),
        }],
        ..aura("Favor of the Woods", cost(&[generic(2), g()]), R::Creature, EquipBonus::default())
    }
}

/// Karplusan Hound — {3}{R} 3/3. Attacks beside your Chandra: 2 damage to any target.
pub fn karplusan_hound() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(intervening_if(filtered(
            on_attack(deal(target_any(), Value::Const(2))),
            Predicate::SelectorExists(each(yours(R::HasPlaneswalkerType(PlaneswalkerSubtype::Chandra)))),
        )))],
        ..creature("Karplusan Hound", cost(&[generic(3), r()]), vec![CreatureType::Dog], 3, 3)
    }
}

/// Rage Forger — {2}{R} 2/2. ETB: a +1/+1 counter on each other Shaman of yours. Your countered attackers may ping a player or planeswalker.
pub fn rage_forger() -> CardDefinition {
    let shaman = || R::Creature.and(creature_of(CreatureType::Shaman));
    CardDefinition {
        triggered_abilities: vec![
            etb(counters(each(yours(shaman().and(R::OtherThanSource))), 1)),
            filtered(
                TriggeredAbility {
                    event: EventSpec::new(EventKind::Attacks, EventScope::YourControl),
                    effect: may(
                        "Have that creature deal 1 damage?",
                        Effect::DealDamageFrom {
                            source: Selector::TriggerSource,
                            to: target_filtered(R::Player.or(R::Planeswalker)),
                            amount: Value::ONE,
                        },
                    ),
                },
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::WithCounter(CounterType::PlusOnePlusOne),
                },
            ),
        ],
        ..creature("Rage Forger", cost(&[generic(2), r()]), vec![CreatureType::Elemental, CreatureType::Shaman], 2, 2)
    }
}

/// Thoughtlace — {U} instant. Target spell or permanent becomes blue.
pub fn thoughtlace() -> CardDefinition {
    card(
        "Thoughtlace",
        cost(&[u()]),
        CardType::Instant,
        Effect::BecomeColor {
            what: target_filtered(R::Permanent.or(R::IsSpellOnStack)),
            colors: vec![Color::Blue],
            duration: Duration::Permanent,
            additive: false,
        },
    )
}

/// Meteor Shower — {X}{X}{R} sorcery. X plus 1 damage divided among any number of targets.
pub fn meteor_shower() -> CardDefinition {
    card(
        "Meteor Shower",
        cost(&[x(), x(), r()]),
        CardType::Sorcery,
        Effect::DealDamageDivided {
            total: Value::Sum(vec![Value::XFromCost, Value::ONE]),
            filter: R::Creature.or(R::Planeswalker).or(R::Player).or(R::HasCardType(CardType::Battle)),
            max_targets: 20,
            retaliate_to_source: false,
        },
    )
}

/// Predator's Gambit — {B} Aura: +2/+1, intimidate while it's its controller's only creature.
pub fn predators_gambit() -> CardDefinition {
    aura(
        "Predator's Gambit",
        cost(&[b()]),
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 1,
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::Any,
                keywords: vec![Keyword::Intimidate],
                condition: Some(Predicate::Not(Box::new(Predicate::SelectorExists(Selector::ControlledBy {
                    who: PlayerRef::ControllerOf(Arc::new(enchanted())),
                    filter: R::Creature.and(R::IsHostOfSource.negate()),
                })))),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}
