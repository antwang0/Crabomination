//! EDHREC-ranked Commander cards no list had yet (ranks 28,281-29,300).
//! Tests in `tests/recent_b/cmdr_dec22_ze.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, PlaneswalkerSubtype, SelectionRequirement as R,
    Selector, SoulbondBonus, StaticAbility, Subtypes, TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{
    blocks, boast, bolster, cast_during_your_main, dash, etb, etb_explore, intervening_if, on_attack, on_dies,
    on_exert, on_target_opponent, support, target_filtered,
};
use crate::effect::{Duration, Effect, LibraryPosition, LookPick, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};
use crate::sets::ascend;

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

fn buried(filter: R) -> Predicate {
    Predicate::ValueAtLeast(
        Value::CardsInGraveyardMatching {
            who: PlayerRef::You,
            filter,
        },
        Value::ONE,
    )
}

/// "You control a Desert or there is a Desert card in your graveyard."
fn desert_near() -> Predicate {
    let desert = || R::HasLandType(LandType::Desert);
    Predicate::Any(vec![control(desert()), buried(desert())])
}

fn drew_two() -> Predicate {
    Predicate::ValueAtLeast(Value::CardsDrawnThisTurn(PlayerRef::You), Value::Const(2))
}

/// "At the beginning of the upkeep of enchanted permanent's controller, …"
fn host_upkeep(effect: Effect) -> TriggeredAbility {
    filtered(
        step(TurnStep::Upkeep, EventScope::AnyPlayer, effect),
        Predicate::IsTurnOf(PlayerRef::ControllerOf(Arc::new(enchanted()))),
    )
}

/// "This creature can't block unless you control another [filter]."
fn blocks_beside(filter: R) -> Keyword {
    Keyword::CantAttackOrBlockUnlessYouControlCount {
        filter: Arc::new(filter),
        min: 1,
        attack_only: false,
        block_only: true,
        exclude_self: true,
    }
}

/// "Each other creature that player controls", of target 0's controller.
fn others_of_its_controller() -> Selector {
    Selector::ControlledBy {
        who: PlayerRef::ControllerOf(Arc::new(Selector::Target(0))),
        filter: R::Creature.and(R::OtherThanTargetSlot(0)),
    }
}

fn crash() -> Effect {
    Effect::AtEndOfCombat {
        body: Box::new(Effect::SacrificeSource),
    }
}

/// Kithkin Zealot — {1}{W} 1/3. When it enters, you gain 1 life for each black and/or red permanent target
/// opponent controls.
pub fn kithkin_zealot() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(on_target_opponent(Effect::GainLife {
            who: Selector::You,
            amount: Value::PermanentCountControlledByMatching(
                PlayerRef::Target(0),
                R::HasColor(Color::Black).or(R::HasColor(Color::Red)),
            ),
        }))],
        ..creature(
            "Kithkin Zealot",
            cost(&[generic(1), w()]),
            vec![CreatureType::Kithkin, CreatureType::Cleric],
            1,
            3,
        )
    }
}

/// Gnarled Effigy — {4} artifact. {4}, {T}: Put a -1/-1 counter on target creature.
pub fn gnarled_effigy() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(4)]),
                Effect::AddCounter {
                    what: target_filtered(R::Creature),
                    kind: CounterType::MinusOneMinusOne,
                    amount: Value::ONE,
                },
            )
        }],
        ..card("Gnarled Effigy", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Sidewinder Naga — {2}{G} 3/2. As long as you control a Desert or there is a Desert card in your graveyard, it
/// gets +1/+0 and has trample.
pub fn sidewinder_naga() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you control a Desert or there is a Desert card in your graveyard, this creature gets +1/+0 and has trample.",
            pump_self_if(desert_near(), 1, 0, vec![Keyword::Trample]),
        ),
        ..creature(
            "Sidewinder Naga",
            cost(&[generic(2), g()]),
            vec![CreatureType::Snake, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Abomination of Gudul — {3}{B}{G}{U} 3/4. Flying Whenever it deals combat damage to a player, you may draw a
/// card. If you do, discard a card. Morph {2}{B}{G}{U}
pub fn abomination_of_gudul() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Morph(cost(&[generic(2), b(), g(), u()]))],
        triggered_abilities: vec![this_event(
            EventKind::DealsCombatDamageToPlayer,
            may(
                "Draw a card, then discard a card?",
                Effect::Seq(vec![draw(1), discard(Selector::You, 1, false)]),
            ),
        )],
        ..creature(
            "Abomination of Gudul",
            cost(&[generic(3), b(), g(), u()]),
            vec![CreatureType::Horror],
            3,
            4,
        )
    }
}

/// Tenacious Hunter — {2}{G}{G} 4/4. As long as a creature has a -1/-1 counter on it, it has vigilance and
/// deathtouch.
pub fn tenacious_hunter() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as a creature has a -1/-1 counter on it, this creature has vigilance and deathtouch.",
            pump_self_if(
                Predicate::SelectorExists(each(R::Creature.and(R::WithCounter(CounterType::MinusOneMinusOne)))),
                0,
                0,
                vec![Keyword::Vigilance, Keyword::Deathtouch],
            ),
        ),
        ..creature(
            "Tenacious Hunter",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Crocodile],
            4,
            4,
        )
    }
}

/// Nacatl Savage — {1}{G} 2/1. Protection from artifacts
pub fn nacatl_savage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::ProtectionFromMatching(Arc::new(R::Artifact))],
        ..creature(
            "Nacatl Savage",
            cost(&[generic(1), g()]),
            vec![CreatureType::Cat, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Beast Hunt — {3}{G} sorcery. Reveal the top three cards of your library. Put all creature cards revealed this
/// way into your hand and the rest into your graveyard.
pub fn beast_hunt() -> CardDefinition {
    card(
        "Beast Hunt",
        cost(&[generic(3), g()]),
        CardType::Sorcery,
        Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(3),
            rest_to_graveyard: true,
            pick_filter: Some(R::Creature),
            take: Some(Value::Const(3)),
            ..Default::default()
        })),
    )
}

/// Razorfin Abolisher — {2}{U} 2/2. {1}{U}, {T}: Return target creature with a counter on it to its owner's
/// hand.
pub fn razorfin_abolisher() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(1), u()]),
                Effect::Move {
                    what: target_filtered(R::Creature.and(R::WithAnyCounter)),
                    to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                },
            )
        }],
        ..creature(
            "Razorfin Abolisher",
            cost(&[generic(2), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Barrow Witches — {4}{B} 3/4. When it enters, return target Knight card from your graveyard to your hand.
pub fn barrow_witches() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Move {
            what: target_filtered(kind(CreatureType::Knight).and(R::InYourGraveyard)),
            to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
        })],
        ..creature(
            "Barrow Witches",
            cost(&[generic(4), b()]),
            vec![CreatureType::Human, CreatureType::Warlock],
            3,
            4,
        )
    }
}

/// Deranged Outcast — {1}{G} 2/1. {1}{G}, Sacrifice a Human: Put two +1/+1 counters on target creature.
pub fn deranged_outcast() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((kind(CreatureType::Human), 1)),
            sac_other_may_be_source: true,
            ..act(cost(&[generic(1), g()]), counters(target_filtered(R::Creature), 2))
        }],
        ..creature(
            "Deranged Outcast",
            cost(&[generic(1), g()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            1,
        )
    }
}

/// Queen's Agent — {5}{B} 3/3. Lifelink When it enters, it explores.
pub fn queens_agent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![etb_explore()],
        ..creature(
            "Queen's Agent",
            cost(&[generic(5), b()]),
            vec![CreatureType::Vampire, CreatureType::Scout],
            3,
            3,
        )
    }
}

/// Time of Heroes — {1}{W} enchantment. Each creature you control with a level counter on it gets +2/+2.
pub fn time_of_heroes() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Each creature you control with a level counter on it gets +2/+2.",
            StaticEffect::PumpPT {
                applies_to: each(yours(R::Creature.and(R::WithCounter(CounterType::Level)))),
                power: 2,
                toughness: 2,
            },
        ),
        ..card(
            "Time of Heroes",
            cost(&[generic(1), w()]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Drastic Revelation — {2}{U}{B}{R} sorcery. Discard your hand. Draw seven cards, then discard three cards at
/// random.
pub fn drastic_revelation() -> CardDefinition {
    card(
        "Drastic Revelation",
        cost(&[generic(2), u(), b(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            discard(Selector::You, 100, false),
            draw(7),
            discard(Selector::You, 3, true),
        ]),
    )
}

/// Encase in Ice — {1}{U} enchantment. Flash Enchant red or green creature When this Aura enters, tap enchanted
/// creature. Enchanted creature doesn't untap during its controller's untap step.
pub fn encase_in_ice() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(Effect::Tap { what: enchanted() })],
        static_abilities: ab(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap {
                applies_to: enchanted(),
            },
        ),
        ..aura(
            "Encase in Ice",
            cost(&[generic(1), u()]),
            R::Creature.and(R::HasColor(Color::Red).or(R::HasColor(Color::Green))),
            EquipBonus::default(),
        )
    }
}

/// Seething Pathblazer — {2}{R} 2/2. Sacrifice an Elemental: It gets +2/+0 and gains first strike until end of
/// turn.
pub fn seething_pathblazer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((kind(CreatureType::Elemental), 1)),
            sac_other_may_be_source: true,
            ..act(
                cost(&[]),
                Effect::Seq(vec![
                    pump(Selector::This, 2, 0),
                    grant_eot(Selector::This, Keyword::FirstStrike),
                ]),
            )
        }],
        ..creature(
            "Seething Pathblazer",
            cost(&[generic(2), r()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Pentagram of the Ages — {4} artifact. {4}, {T}: The next time a source of your choice would deal damage to
/// you this turn, prevent that damage.
pub fn pentagram_of_the_ages() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(4)]),
                Effect::PreventNextDamageFromChosenSource {
                    filter: R::Any,
                    reflect: false,
                    to: None,
                    gain_life: false,
                    redirect_to: None,
                    whole_turn: false,
                    exile_top_per_prevented: false,
                },
            )
        }],
        ..card(
            "Pentagram of the Ages",
            cost(&[generic(4)]),
            CardType::Artifact,
            Effect::Noop,
        )
    }
}

/// Forced Retreat — {2}{U} sorcery. Put target creature on top of its owner's library.
pub fn forced_retreat() -> CardDefinition {
    card(
        "Forced Retreat",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::Move {
            what: target_filtered(R::Creature),
            to: ZoneDest::Library {
                who: PlayerRef::OwnerOf(Arc::new(Selector::Target(0))),
                pos: LibraryPosition::Top,
            },
        },
    )
}

/// Soul Bleed — {2}{B} enchantment. Enchant creature At the beginning of the upkeep of enchanted creature's
/// controller, that player loses 1 life.
pub fn soul_bleed() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_upkeep(Effect::LoseLife {
            who: Selector::Player(PlayerRef::ActivePlayer),
            amount: Value::ONE,
        })],
        ..aura(
            "Soul Bleed",
            cost(&[generic(2), b()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Feedback — {2}{U} enchantment. Enchant enchantment At the beginning of the upkeep of enchanted enchantment's
/// controller, this Aura deals 1 damage to that player.
pub fn feedback() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_upkeep(deal(Selector::Player(PlayerRef::ActivePlayer), Value::ONE))],
        ..aura(
            "Feedback",
            cost(&[generic(2), u()]),
            R::Enchantment,
            EquipBonus::default(),
        )
    }
}

/// Renegade Firebrand — {2}{R} 3/2. As long as you control a Chandra planeswalker, it gets +1/+0 and has first
/// strike.
pub fn renegade_firebrand() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you control a Chandra planeswalker, this creature gets +1/+0 and has first strike.",
            pump_self_if(
                control(R::HasPlaneswalkerType(PlaneswalkerSubtype::Chandra)),
                1,
                0,
                vec![Keyword::FirstStrike],
            ),
        ),
        ..creature(
            "Renegade Firebrand",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Court Cleric — {W} 1/1. Lifelink It gets +1/+1 as long as you control an Ajani planeswalker.
pub fn court_cleric() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        static_abilities: ab(
            "This creature gets +1/+1 as long as you control an Ajani planeswalker.",
            pump_self_if(
                control(R::HasPlaneswalkerType(PlaneswalkerSubtype::Ajani)),
                1,
                1,
                vec![],
            ),
        ),
        ..creature(
            "Court Cleric",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Abzan Kin-Guard — {3}{G} 3/3. It has lifelink as long as you control a white or black permanent.
pub fn abzan_kin_guard() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature has lifelink as long as you control a white or black permanent.",
            pump_self_if(
                control(R::HasColor(Color::White).or(R::HasColor(Color::Black))),
                0,
                0,
                vec![Keyword::Lifelink],
            ),
        ),
        ..creature(
            "Abzan Kin-Guard",
            cost(&[generic(3), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Civil Servant — {G}{W} 2/3. Whenever it attacks, you may tap another untapped Citizen you control. If you do,
/// it gets +1/+0 and gains lifelink until end of turn.
pub fn civil_servant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::MayTap {
            description: "Tap another Citizen: +1/+0 and lifelink?".into(),
            filter: kind(CreatureType::Citizen).and(R::OtherThanSource),
            count: Value::ONE,
            then: Box::new(Effect::Seq(vec![
                pump(Selector::This, 1, 0),
                grant_eot(Selector::This, Keyword::Lifelink),
            ])),
            else_: None,
        })],
        ..creature(
            "Civil Servant",
            cost(&[g(), w()]),
            vec![CreatureType::Cat, CreatureType::Citizen],
            2,
            3,
        )
    }
}

/// Tyrannize — {3}{B/R}{B/R} sorcery. Target player discards their hand unless they pay 7 life.
pub fn tyrannize() -> CardDefinition {
    card(
        "Tyrannize",
        cost(&[
            generic(3),
            hybrid(Color::Black, Color::Red),
            hybrid(Color::Black, Color::Red),
        ]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::UnlessPlayerPays {
                who: PlayerRef::Target(0),
                cost: WardCost::Life(7),
                then: Box::new(discard(Selector::Target(0), 100, false)),
                if_paid: None,
            }),
        },
    )
}

/// Mind Ravel — {2}{B} sorcery. Target player discards a card. Draw a card at the beginning of the next turn's
/// upkeep.
pub fn mind_ravel() -> CardDefinition {
    card(
        "Mind Ravel",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            discard(target_filtered(R::Player), 1, false),
            Effect::AtNextTurnsUpkeep {
                body: Box::new(draw(1)),
            },
        ]),
    )
}

/// Mystic Melting — {3}{G} instant. Destroy target artifact or enchantment. Draw a card at the beginning of the
/// next turn's upkeep.
pub fn mystic_melting() -> CardDefinition {
    card(
        "Mystic Melting",
        cost(&[generic(3), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Artifact.or(R::Enchantment)),
            },
            Effect::AtNextTurnsUpkeep {
                body: Box::new(draw(1)),
            },
        ]),
    )
}

/// Bleak Coven Vampires — {3}{B}{B} 4/3. Metalcraft — When it enters, if you control three or more artifacts,
/// target player loses 4 life and you gain 4 life.
pub fn bleak_coven_vampires() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(etb(when(
            Predicate::SelectorCountAtLeast {
                sel: each(yours(R::Artifact)),
                n: Value::Const(3),
            },
            Effect::Drain {
                from: target_filtered(R::Player),
                to: Selector::You,
                amount: Value::Const(4),
            },
        )))],
        ..creature(
            "Bleak Coven Vampires",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Vampire, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Essence Filter — {1}{G}{G} sorcery. Destroy all enchantments or all nonwhite enchantments.
pub fn essence_filter() -> CardDefinition {
    card(
        "Essence Filter",
        cost(&[generic(1), g(), g()]),
        CardType::Sorcery,
        crate::effect::shortcut::your_choice_of([
            ("All enchantments", Effect::Destroy {
                what: each(R::Enchantment),
            }),
            ("Nonwhite enchantments", Effect::Destroy {
                what: each(R::Enchantment.and(R::HasColor(Color::White).negate())),
            }),
        ]),
    )
}

/// Dromoka Dunecaster — {W} 0/2. {1}{W}, {T}: Tap target creature without flying.
pub fn dromoka_dunecaster() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(1), w()]),
                Effect::Tap {
                    what: target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying).negate())),
                },
            )
        }],
        ..creature(
            "Dromoka Dunecaster",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            0,
            2,
        )
    }
}

/// Battershield Warrior — {2}{W} 2/2. Boast — {1}{W}: Creatures you control get +1/+1 until end of turn.
pub fn battershield_warrior() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![boast(cost(&[generic(1), w()]), pump(each(yours(R::Creature)), 1, 1))],
        ..creature(
            "Battershield Warrior",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Gang of Devils — {5}{R} 3/3. When it dies, it deals 3 damage divided as you choose among one, two, or three
/// targets.
pub fn gang_of_devils() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::DealDamageDivided {
            retaliate_to_source: false,
            total: Value::Const(3),
            filter: R::any_target(),
            max_targets: 3,
        })],
        ..creature(
            "Gang of Devils",
            cost(&[generic(5), r()]),
            vec![CreatureType::Devil],
            3,
            3,
        )
    }
}

/// Vine Snare — {2}{G} instant. Prevent all combat damage that would be dealt this turn by creatures with power
/// 4 or less.
pub fn vine_snare() -> CardDefinition {
    card(
        "Vine Snare",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::PreventAllCombatDamageByMatchingThisTurn {
            filter: R::Creature.and(R::PowerAtMost(4)),
        },
    )
}

/// Stonewright — {R} 1/1. Soulbond As long as Stonewright is paired with another creature, each of those
/// creatures has "{R}: It gets +1/+0 until end of turn."
pub fn stonewright() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Soulbond],
        soulbond_bonus: Some(SoulbondBonus {
            activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 1, 0))],
            ..Default::default()
        }),
        ..creature(
            "Stonewright",
            cost(&[r()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Stern Mentor — {3}{U} 2/2. Soulbond As long as it is paired with another creature, each of those creatures
/// has "{T}: Target player mills two cards."
pub fn stern_mentor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Soulbond],
        soulbond_bonus: Some(SoulbondBonus {
            activated_abilities: vec![tapping(Effect::Mill {
                who: target_filtered(R::Player),
                amount: Value::Const(2),
            })],
            ..Default::default()
        }),
        ..creature(
            "Stern Mentor",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Spectral Gateguards — {4}{W} 2/5. Soulbond As long as it is paired with another creature, both creatures have
/// vigilance.
pub fn spectral_gateguards() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Soulbond],
        soulbond_bonus: Some(SoulbondBonus {
            keywords: vec![Keyword::Vigilance],
            ..Default::default()
        }),
        ..creature(
            "Spectral Gateguards",
            cost(&[generic(4), w()]),
            vec![CreatureType::Spirit, CreatureType::Soldier],
            2,
            5,
        )
    }
}

/// Defeat — {1}{B} sorcery. Destroy target creature with power 2 or less.
pub fn defeat() -> CardDefinition {
    card(
        "Defeat",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: target_filtered(R::Creature.and(R::PowerAtMost(2))),
        },
    )
}

/// Howlpack Wolf — {2}{R} 3/3. It can't block unless you control another Wolf or Werewolf.
pub fn howlpack_wolf() -> CardDefinition {
    CardDefinition {
        keywords: vec![blocks_beside(kind(CreatureType::Wolf).or(kind(CreatureType::Werewolf)))],
        ..creature(
            "Howlpack Wolf",
            cost(&[generic(2), r()]),
            vec![CreatureType::Wolf],
            3,
            3,
        )
    }
}

/// Marauding Boneslasher — {2}{B} 3/3. It can't block unless you control another Zombie.
pub fn marauding_boneslasher() -> CardDefinition {
    CardDefinition {
        keywords: vec![blocks_beside(kind(CreatureType::Zombie))],
        ..creature(
            "Marauding Boneslasher",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Minotaur],
            3,
            3,
        )
    }
}

/// Woolly Mammoths — {1}{G}{G} 3/2. It has trample as long as you control a snow land.
pub fn woolly_mammoths() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature has trample as long as you control a snow land.",
            pump_self_if(control(R::Land.and(R::IsSnow)), 0, 0, vec![Keyword::Trample]),
        ),
        ..creature(
            "Woolly Mammoths",
            cost(&[generic(1), g(), g()]),
            vec![CreatureType::Elephant],
            3,
            2,
        )
    }
}

/// Take Down — {G} sorcery. Choose one — • Take Down deals 4 damage to target creature with flying. • Take Down
/// deals 1 damage to each creature with flying.
pub fn take_down() -> CardDefinition {
    card(
        "Take Down",
        cost(&[g()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![
            deal(target_filtered(flier()), Value::Const(4)),
            deal(each(flier()), Value::ONE),
        ]),
    )
}

/// Burning-Yard Trainer — {4}{R} 3/3. Trample, haste When it enters, another target Knight you control gets
/// +2/+2 and gains trample and haste until end of turn.
pub fn burning_yard_trainer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample, Keyword::Haste],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            pump(
                target_filtered(yours(kind(CreatureType::Knight)).and(R::OtherThanSource)),
                2,
                2,
            ),
            grant_eot(Selector::Target(0), Keyword::Trample),
            grant_eot(Selector::Target(0), Keyword::Haste),
        ]))],
        ..creature(
            "Burning-Yard Trainer",
            cost(&[generic(4), r()]),
            vec![CreatureType::Human, CreatureType::Knight],
            3,
            3,
        )
    }
}

/// Extinguish — {1}{U} instant. Counter target sorcery spell.
pub fn extinguish() -> CardDefinition {
    card(
        "Extinguish",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::CounterSpell {
            what: target_filtered(R::IsSpellOnStack.and(R::HasCardType(CardType::Sorcery))),
        },
    )
}

/// Human Frailty — {B} instant. Destroy target Human creature.
pub fn human_frailty() -> CardDefinition {
    card(
        "Human Frailty",
        cost(&[b()]),
        CardType::Instant,
        Effect::Destroy {
            what: target_filtered(R::Creature.and(kind(CreatureType::Human))),
        },
    )
}

/// Errant Doomsayers — {1}{W} 1/1. {T}: Tap target creature with toughness 2 or less.
pub fn errant_doomsayers() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tapping(Effect::Tap {
            what: target_filtered(R::Creature.and(R::ToughnessAtMost(2))),
        })],
        ..creature(
            "Errant Doomsayers",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Rebel],
            1,
            1,
        )
    }
}

/// Giant Fly — {2}{B} 2/2. Flying Whenever you sacrifice another permanent, it gets +1/+0 until end of turn.
pub fn giant_fly() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![filtered(
            on_event(
                EventKind::PermanentSacrificed,
                EventScope::YourControl,
                pump(Selector::This, 1, 0),
            ),
            subject(R::OtherThanSource),
        )],
        ..creature("Giant Fly", cost(&[generic(2), b()]), vec![CreatureType::Insect], 2, 2)
    }
}

/// Sanity Gnawers — {1}{B}{R} 1/1. When it enters, target player discards a card at random.
pub fn sanity_gnawers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(discard(target_filtered(R::Player), 1, true))],
        ..creature(
            "Sanity Gnawers",
            cost(&[generic(1), b(), r()]),
            vec![CreatureType::Rat],
            1,
            1,
        )
    }
}

/// Disposal Mummy — {2}{W} 2/3. When it enters, exile target card from an opponent's graveyard.
pub fn disposal_mummy() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Exile {
            what: target_filtered(R::InOpponentGraveyard),
        })],
        ..creature(
            "Disposal Mummy",
            cost(&[generic(2), w()]),
            vec![CreatureType::Zombie, CreatureType::Jackal],
            2,
            3,
        )
    }
}

/// Thraben Heretic — {1}{W} 2/2. {T}: Exile target creature card from a graveyard.
pub fn thraben_heretic() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tapping(Effect::Exile {
            what: target_filtered(R::Creature.and(R::InGraveyard)),
        })],
        ..creature(
            "Thraben Heretic",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Geistcatcher's Rig — {6} 4/5. When it enters, you may have it deal 4 damage to target creature with flying.
pub fn geistcatchers_rig() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![etb(may(
            "Deal 4 damage to that creature?",
            deal(target_filtered(flier()), Value::Const(4)),
        ))],
        ..creature(
            "Geistcatcher's Rig",
            cost(&[generic(6)]),
            vec![CreatureType::Construct],
            4,
            5,
        )
    }
}

/// Emberwilde Augur — {1}{R} 2/1. Sacrifice it: It deals 3 damage to target player or planeswalker. Activate
/// only during your upkeep.
pub fn emberwilde_augur() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            condition: Some(Predicate::All(vec![
                Predicate::IsTurnOf(PlayerRef::You),
                Predicate::CurrentStepIs(TurnStep::Upkeep),
            ])),
            ..act(
                cost(&[]),
                deal(target_filtered(R::Player.or(R::Planeswalker)), Value::Const(3)),
            )
        }],
        ..creature(
            "Emberwilde Augur",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            2,
            1,
        )
    }
}

/// Haunting Hymn — {4}{B}{B} instant. Target player discards two cards. If you cast this spell during your main
/// phase, that player discards four cards instead.
pub fn haunting_hymn() -> CardDefinition {
    card(
        "Haunting Hymn",
        cost(&[generic(4), b(), b()]),
        CardType::Instant,
        Effect::If {
            cond: cast_during_your_main(),
            then: Box::new(discard(target_filtered(R::Player), 4, false)),
            else_: Box::new(discard(target_filtered(R::Player), 2, false)),
        },
    )
}

/// Emissary of Sunrise — {2}{W} 2/1. First strike When it enters, it explores.
pub fn emissary_of_sunrise() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![etb_explore()],
        ..creature(
            "Emissary of Sunrise",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            1,
        )
    }
}

/// Illusory Wrappings — {2}{U} enchantment. Enchant creature Enchanted creature has base power and toughness
/// 0/2.
pub fn illusory_wrappings() -> CardDefinition {
    aura(
        "Illusory Wrappings",
        cost(&[generic(2), u()]),
        R::Creature,
        EquipBonus {
            set_base_pt: Some((0, 2)),
            ..Default::default()
        },
    )
}

/// Reduce in Stature — {2}{U} enchantment. Enchant creature Enchanted creature has base power and toughness 0/2.
pub fn reduce_in_stature() -> CardDefinition {
    aura(
        "Reduce in Stature",
        cost(&[generic(2), u()]),
        R::Creature,
        EquipBonus {
            set_base_pt: Some((0, 2)),
            ..Default::default()
        },
    )
}

/// Weigh Down — {B} sorcery. As an additional cost to cast this spell, exile a creature card from your
/// graveyard. Target creature gets -3/-3 until end of turn.
pub fn weigh_down() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::ExileFromGraveyard {
            filter: R::Creature,
            count: 1,
        }],
        ..card(
            "Weigh Down",
            cost(&[b()]),
            CardType::Sorcery,
            pump(target_filtered(R::Creature), -3, -3),
        )
    }
}

/// Ebon Dragon — {5}{B}{B} 5/4. Flying When it enters, you may have target opponent discard a card.
pub fn ebon_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(may(
            "Have that opponent discard a card?",
            discard(target_filtered(R::OpponentPlayer), 1, false),
        ))],
        ..creature(
            "Ebon Dragon",
            cost(&[generic(5), b(), b()]),
            vec![CreatureType::Dragon],
            5,
            4,
        )
    }
}

/// Garrison Sergeant — {3}{R}{W} 3/3. It has double strike as long as you control a Gate.
pub fn garrison_sergeant() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature has double strike as long as you control a Gate.",
            pump_self_if(
                control(R::HasLandType(LandType::Gate)),
                0,
                0,
                vec![Keyword::DoubleStrike],
            ),
        ),
        ..creature(
            "Garrison Sergeant",
            cost(&[generic(3), r(), w()]),
            vec![CreatureType::Lizard, CreatureType::Soldier],
            3,
            3,
        )
    }
}

/// Heckling Fiends — {2}{R} 2/2. {2}{R}: Target creature attacks this turn if able.
pub fn heckling_fiends() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), r()]),
            grant_eot(target_filtered(R::Creature), Keyword::MustAttack),
        )],
        ..creature(
            "Heckling Fiends",
            cost(&[generic(2), r()]),
            vec![CreatureType::Devil],
            2,
            2,
        )
    }
}

/// Enduring Victory — {4}{W} instant. Destroy target attacking or blocking creature. Bolster 1.
pub fn enduring_victory() -> CardDefinition {
    card(
        "Enduring Victory",
        cost(&[generic(4), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))),
            },
            bolster(1),
        ]),
    )
}

/// Cached Defenses — {2}{G} sorcery. Bolster 3.
pub fn cached_defenses() -> CardDefinition {
    card(
        "Cached Defenses",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        bolster(3),
    )
}

/// Aven Tactician — {4}{W} 2/3. Flying When it enters, bolster 1.
pub fn aven_tactician() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(bolster(1))],
        ..creature(
            "Aven Tactician",
            cost(&[generic(4), w()]),
            vec![CreatureType::Bird, CreatureType::Soldier],
            2,
            3,
        )
    }
}

/// Bloodfire Enforcers — {3}{R} 5/2. It has first strike and trample as long as an instant card and a sorcery
/// card are in your graveyard.
pub fn bloodfire_enforcers() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature has first strike and trample as long as an instant card and a sorcery card are in your graveyard.",
            pump_self_if(
                Predicate::All(vec![
                    buried(R::HasCardType(CardType::Instant)),
                    buried(R::HasCardType(CardType::Sorcery)),
                ]),
                0,
                0,
                vec![Keyword::FirstStrike, Keyword::Trample],
            ),
        ),
        ..creature(
            "Bloodfire Enforcers",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Monk],
            5,
            2,
        )
    }
}

/// Windwright Mage — {W}{U}{B} 2/2. Lifelink It has flying as long as an artifact card is in your graveyard.
pub fn windwright_mage() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Lifelink],
        static_abilities: ab(
            "This creature has flying as long as an artifact card is in your graveyard.",
            pump_self_if(buried(R::Artifact), 0, 0, vec![Keyword::Flying]),
        ),
        ..creature(
            "Windwright Mage",
            cost(&[w(), u(), b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Dapper Shieldmate — {3}{W} 2/2. It enters with a shield counter on it. During your turn, it gets +2/+0.
pub fn dapper_shieldmate() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::Shield, Value::ONE)),
        static_abilities: ab(
            "During your turn, this creature gets +2/+0.",
            pump_self_if(Predicate::IsTurnOf(PlayerRef::You), 2, 0, vec![]),
        ),
        ..creature(
            "Dapper Shieldmate",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Gilded Cerodon — {4}{R} 4/4. Whenever it attacks, if you control a Desert or there is a Desert card in your
/// graveyard, target creature can't block this turn.
pub fn gilded_cerodon() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(on_attack(when(
            desert_near(),
            grant_eot(target_filtered(R::Creature), Keyword::CantBlock),
        )))],
        ..creature(
            "Gilded Cerodon",
            cost(&[generic(4), r()]),
            vec![CreatureType::Beast],
            4,
            4,
        )
    }
}

/// Siren Reaver — {3}{U} 3/2. Raid — This spell costs {1} less to cast if you attacked this turn. Flying
pub fn siren_reaver() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: ab(
            "Raid — This spell costs {1} less to cast if you attacked this turn.",
            StaticEffect::SelfCostReducedIf {
                condition: Predicate::PlayerAttackedThisTurn { who: PlayerRef::You },
                amount: 1,
            },
        ),
        ..creature(
            "Siren Reaver",
            cost(&[generic(3), u()]),
            vec![CreatureType::Siren, CreatureType::Pirate],
            3,
            2,
        )
    }
}

/// Soldevi Sage — {1}{U} 1/1. {T}, Sacrifice two lands: Draw three cards, then discard one of them.
pub fn soldevi_sage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Land, 2)),
            ..act(cost(&[]), Effect::Seq(vec![draw(3), Effect::DiscardOneOfDrawn { count: Value::ONE }]))
        }],
        ..creature(
            "Soldevi Sage",
            cost(&[generic(1), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Voice of the Vermin — {3}{G} 2/2. It enters with a shield counter on it. Whenever it attacks, target creature
/// you control has base power and toughness 4/4 until end of turn.
pub fn voice_of_the_vermin() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::Shield, Value::ONE)),
        triggered_abilities: vec![on_attack(Effect::SetBasePT {
            what: target_filtered(yours(R::Creature)),
            power: Value::Const(4),
            toughness: Value::Const(4),
            duration: Duration::EndOfTurn,
        })],
        ..creature(
            "Voice of the Vermin",
            cost(&[generic(3), g()]),
            vec![CreatureType::Human, CreatureType::Citizen],
            2,
            2,
        )
    }
}

/// Sprinting Warbrute — {4}{R} 5/4. It attacks each combat if able. Dash {3}{R}
pub fn sprinting_warbrute() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MustAttack],
        alternative_cost: Some(dash(cost(&[generic(3), r()]))),
        ..creature(
            "Sprinting Warbrute",
            cost(&[generic(4), r()]),
            vec![CreatureType::Ogre, CreatureType::Berserker],
            5,
            4,
        )
    }
}

/// Elite Headhunter — {B/R}{B/R}{B/R}{B/R} 2/3. Menace {B/R}{B/R}{B/R}, Sacrifice another creature or an
/// artifact: It deals 2 damage to target creature or planeswalker.
pub fn elite_headhunter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Artifact.or(R::Creature.and(R::OtherThanSource)), 1)),
            sac_other_may_be_source: true,
            ..act(
                cost(&[
                    hybrid(Color::Black, Color::Red),
                    hybrid(Color::Black, Color::Red),
                    hybrid(Color::Black, Color::Red),
                ]),
                deal(target_filtered(R::Creature.or(R::Planeswalker)), Value::Const(2)),
            )
        }],
        ..creature(
            "Elite Headhunter",
            cost(&[
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
                hybrid(Color::Black, Color::Red),
            ]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            3,
        )
    }
}

/// Sultai Skullkeeper — {1}{U} 2/1. When it enters, mill two cards.
pub fn sultai_skullkeeper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Mill {
            who: Selector::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Sultai Skullkeeper",
            cost(&[generic(1), u()]),
            vec![CreatureType::Snake, CreatureType::Shaman],
            2,
            1,
        )
    }
}

/// Snow Hound — {2}{W} 1/1. {1}, {T}: Return it and target green or blue creature you control to their owner's
/// hand.
pub fn snow_hound() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(1)]),
                Effect::Seq(vec![
                    Effect::Move {
                        what: target_filtered(yours(
                            R::Creature.and(R::HasColor(Color::Green).or(R::HasColor(Color::Blue))),
                        )),
                        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                    },
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                    },
                ]),
            )
        }],
        ..creature("Snow Hound", cost(&[generic(2), w()]), vec![CreatureType::Dog], 1, 1)
    }
}

/// Emissary of the Sleepless — {4}{W} 2/4. Flying When it enters, if a creature died this turn, create a 1/1
/// white Spirit creature token with flying.
pub fn emissary_of_the_sleepless() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![intervening_if(etb(when(
            Predicate::ValueAtLeast(Value::CreaturesDiedThisTurnTotal, Value::ONE),
            mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Flying],
                    ..token("Spirit", 1, 1, vec![Color::White], vec![CreatureType::Spirit])
                },
            ),
        )))],
        ..creature(
            "Emissary of the Sleepless",
            cost(&[generic(4), w()]),
            vec![CreatureType::Spirit],
            2,
            4,
        )
    }
}

/// Spinehorn Minotaur — {2}{R} 2/3. As long as you've drawn two or more cards this turn, it has double strike.
pub fn spinehorn_minotaur() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you've drawn two or more cards this turn, this creature has double strike.",
            pump_self_if(drew_two(), 0, 0, vec![Keyword::DoubleStrike]),
        ),
        ..creature(
            "Spinehorn Minotaur",
            cost(&[generic(2), r()]),
            vec![CreatureType::Minotaur, CreatureType::Berserker],
            2,
            3,
        )
    }
}

/// Trench Stalker — {4}{B} 4/5. As long as you've drawn two or more cards this turn, it has deathtouch and
/// lifelink.
pub fn trench_stalker() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you've drawn two or more cards this turn, this creature has deathtouch and lifelink.",
            pump_self_if(drew_two(), 0, 0, vec![Keyword::Deathtouch, Keyword::Lifelink]),
        ),
        ..creature(
            "Trench Stalker",
            cost(&[generic(4), b()]),
            vec![CreatureType::Beast, CreatureType::Horror],
            4,
            5,
        )
    }
}

/// Deeproot Warrior — {1}{G} 2/2. Whenever it becomes blocked, it gets +1/+1 until end of turn.
pub fn deeproot_warrior() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(EventKind::BecomesBlocked, pump(Selector::This, 1, 1))],
        ..creature(
            "Deeproot Warrior",
            cost(&[generic(1), g()]),
            vec![CreatureType::Merfolk, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Lair Delve — {2}{G} sorcery. Reveal the top two cards of your library. Put all creature and land cards
/// revealed this way into your hand and the rest on the bottom of your library in any order.
pub fn lair_delve() -> CardDefinition {
    card(
        "Lair Delve",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        Effect::RevealTopTakeMatchingToHand {
            may: false,
            who: PlayerRef::You,
            count: Value::Const(2),
            filter: R::Creature.or(R::Land),
            distinct_powers: false,
        },
    )
}

/// Fiend Binder — {3}{W} 3/2. Whenever it attacks, tap target creature defending player controls.
pub fn fiend_binder() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::Tap {
            what: target_filtered(R::Creature.and(R::ControlledByDefendingPlayer)),
        })],
        ..creature(
            "Fiend Binder",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Dune Diviner — {2}{G} 2/3. {1}, Tap an untapped Desert you control: You gain 1 life.
pub fn dune_diviner() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(yours(R::HasLandType(LandType::Desert))),
            ..act(cost(&[generic(1)]), gain(1))
        }],
        ..creature(
            "Dune Diviner",
            cost(&[generic(2), g()]),
            vec![CreatureType::Snake, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Keeper of the Cadence — {4}{U} 2/5. {3}: Put target artifact, instant, or sorcery card from a graveyard on
/// the bottom of its owner's library.
pub fn keeper_of_the_cadence() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(3)]),
            Effect::Move {
                what: target_filtered(
                    R::Artifact
                        .or(R::HasCardType(CardType::Instant))
                        .or(R::HasCardType(CardType::Sorcery))
                        .and(R::InGraveyard),
                ),
                to: ZoneDest::Library {
                    who: PlayerRef::OwnerOfMoved,
                    pos: LibraryPosition::Bottom,
                },
            },
        )],
        ..creature(
            "Keeper of the Cadence",
            cost(&[generic(4), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            5,
        )
    }
}

/// Desiccated Naga — {2}{B} 3/2. {3}{B}: Target opponent loses 2 life and you gain 2 life. Activate only if you
/// control a Liliana planeswalker.
pub fn desiccated_naga() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            condition: Some(control(R::HasPlaneswalkerType(PlaneswalkerSubtype::Liliana))),
            ..act(
                cost(&[generic(3), b()]),
                Effect::Drain {
                    from: target_filtered(R::OpponentPlayer),
                    to: Selector::You,
                    amount: Value::Const(2),
                },
            )
        }],
        ..creature(
            "Desiccated Naga",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Snake],
            3,
            2,
        )
    }
}

/// Vraska's Conquistador — {1}{B} 2/1. Whenever it attacks or blocks, if you control a Vraska planeswalker,
/// target opponent loses 2 life and you gain 2 life.
pub fn vraskas_conquistador() -> CardDefinition {
    CardDefinition {
        triggered_abilities: {
            let siphon = || {
                when(
                    control(R::HasPlaneswalkerType(PlaneswalkerSubtype::Vraska)),
                    Effect::Drain {
                        from: target_filtered(R::OpponentPlayer),
                        to: Selector::You,
                        amount: Value::Const(2),
                    },
                )
            };
            vec![intervening_if(on_attack(siphon())), intervening_if(blocks(siphon()))]
        },
        ..creature(
            "Vraska's Conquistador",
            cost(&[generic(1), b()]),
            vec![CreatureType::Vampire, CreatureType::Soldier],
            2,
            1,
        )
    }
}

/// Force Void — {2}{U} instant. Counter target spell unless its controller pays {1}. Draw a card at the
/// beginning of the next turn's upkeep.
pub fn force_void() -> CardDefinition {
    card(
        "Force Void",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterUnlessPaid {
                what: target_filtered(R::IsSpellOnStack),
                mana_cost: cost(&[generic(1)]),
                exile: false,
                extra_generic: None,
                if_paid: None,
            },
            Effect::AtNextTurnsUpkeep {
                body: Box::new(draw(1)),
            },
        ]),
    )
}

/// Jubilant Mascot — {2}{W} 1/1. At the beginning of combat on your turn, you may pay {3}{W}. If you do, support
/// 2.
pub fn jubilant_mascot() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::BeginCombat,
            EventScope::YourControl,
            Effect::MayPay {
                description: "Pay {3}{W} to support 2?".into(),
                mana_cost: cost(&[generic(3), w()]),
                body: Box::new(support(2)),
                else_: None,
            },
        )],
        ..creature(
            "Jubilant Mascot",
            cost(&[generic(2), w()]),
            vec![CreatureType::Homunculus],
            1,
            1,
        )
    }
}

/// Public Execution — {5}{B} instant. Destroy target creature an opponent controls. Each other creature that
/// player controls gets -2/-0 until end of turn.
pub fn public_execution() -> CardDefinition {
    card(
        "Public Execution",
        cost(&[generic(5), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(others_of_its_controller(), -2, 0),
            Effect::Destroy {
                what: opposing(R::Creature),
            },
        ]),
    )
}

/// Corpulent Corpse — {5}{B} 3/3. Fear Suspend 5—{B}
pub fn corpulent_corpse() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Fear, Keyword::Suspend(5, cost(&[b()]))],
        ..creature(
            "Corpulent Corpse",
            cost(&[generic(5), b()]),
            vec![CreatureType::Zombie],
            3,
            3,
        )
    }
}

/// Nacre Talisman — {2} artifact. Whenever a player casts a white spell, you may pay {3}. If you do, untap
/// target permanent.
pub fn nacre_talisman() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on_event(
                EventKind::SpellCast,
                EventScope::AnyPlayer,
                Effect::MayPay {
                    description: "Pay {3} to untap it?".into(),
                    mana_cost: cost(&[generic(3)]),
                    body: Box::new(Effect::Untap {
                        what: target_filtered(R::Permanent),
                        up_to: None,
                    }),
                    else_: None,
                },
            ),
            subject(R::HasColor(Color::White)),
        )],
        ..card("Nacre Talisman", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Induce Despair — {2}{B} instant. As an additional cost to cast this spell, reveal a creature card from your
/// hand. Target creature gets -X/-X until end of turn, where X is the revealed card's mana value.
pub fn induce_despair() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::RevealFromHand { filter: R::Creature }],
        ..card("Induce Despair", cost(&[generic(2), b()]), CardType::Instant, {
            let less = || Value::Times(Arc::new(Value::RevealedForCostManaValue), Arc::new(Value::Const(-1)));
            Effect::PumpPT {
                what: target_filtered(R::Creature),
                power: less(),
                toughness: less(),
                duration: Duration::EndOfTurn,
            }
        })
    }
}

/// Grave Bramble — {1}{G}{G} 3/4. Defender, protection from Zombies
pub fn grave_bramble() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Defender,
            Keyword::ProtectionFromCreatureType(CreatureType::Zombie),
        ],
        ..creature(
            "Grave Bramble",
            cost(&[generic(1), g(), g()]),
            vec![CreatureType::Plant],
            3,
            4,
        )
    }
}

/// Nearheath Chaplain — {3}{W} 3/1. Lifelink {2}{W}, Exile this card from your graveyard: Create two 1/1 white
/// Spirit creature tokens with flying. Activate only as a sorcery.
pub fn nearheath_chaplain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_self_cost: true,
            sorcery_speed: true,
            ..act(
                cost(&[generic(2), w()]),
                mint(
                    Value::Const(2),
                    TokenDefinition {
                        keywords: vec![Keyword::Flying],
                        ..token("Spirit", 1, 1, vec![Color::White], vec![CreatureType::Spirit])
                    },
                ),
            )
        }],
        ..creature(
            "Nearheath Chaplain",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            3,
            1,
        )
    }
}

/// Dissension in the Ranks — {3}{R}{R} instant. Target blocking creature fights another target blocking
/// creature.
pub fn dissension_in_the_ranks() -> CardDefinition {
    card(
        "Dissension in the Ranks",
        cost(&[generic(3), r(), r()]),
        CardType::Instant,
        Effect::Fight {
            attacker: Selector::TargetFiltered {
                slot: 0,
                filter: R::Creature.and(R::IsBlocking),
            },
            defender: Selector::TargetFiltered {
                slot: 1,
                filter: R::Creature.and(R::IsBlocking).and(R::OtherThanTargetSlot(0)),
            },
        },
    )
}

/// Puncturing Blow — {2}{R}{R} sorcery. Puncturing Blow deals 5 damage to target creature. If that creature
/// would die this turn, exile it instead.
pub fn puncturing_blow() -> CardDefinition {
    card(
        "Puncturing Blow",
        cost(&[generic(2), r(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::ExileIfWouldDieThisTurn {
                what: target_filtered(R::Creature),
            },
            deal(Selector::Target(0), Value::Const(5)),
        ]),
    )
}

/// Synchronized Spellcraft — {4}{R} instant. Synchronized Spellcraft deals 4 damage to target creature and X
/// damage to that creature's controller, where X is the number of creatures in your party.
pub fn synchronized_spellcraft() -> CardDefinition {
    card(
        "Synchronized Spellcraft",
        cost(&[generic(4), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            deal(target_filtered(R::Creature), Value::Const(4)),
            deal(
                Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))),
                Value::PartyCount,
            ),
        ]),
    )
}

/// Stingmoggie — {3}{R} 0/0. It enters with two +1/+1 counters on it. {3}{R}, Remove a +1/+1 counter from it:
/// Destroy target artifact or land.
pub fn stingmoggie() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::Const(2))),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::PlusOnePlusOne, 1)),
            ..act(
                cost(&[generic(3), r()]),
                Effect::Destroy {
                    what: target_filtered(R::Artifact.or(R::Land)),
                },
            )
        }],
        ..creature(
            "Stingmoggie",
            cost(&[generic(3), r()]),
            vec![CreatureType::Elemental],
            0,
            0,
        )
    }
}

/// Temporal Machinations — {2}{U} sorcery. Return target creature to its owner's hand. If you control an
/// artifact, draw a card.
pub fn temporal_machinations() -> CardDefinition {
    card(
        "Temporal Machinations",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Move {
                what: target_filtered(R::Creature),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
            when(control(R::Artifact), draw(1)),
        ]),
    )
}

/// Attendant of Vraska — {1}{B}{G} 3/3. When it dies, if you control a Vraska planeswalker, you gain life equal
/// to it's power.
pub fn attendant_of_vraska() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(on_dies(when(
            control(R::HasPlaneswalkerType(PlaneswalkerSubtype::Vraska)),
            Effect::GainLife {
                who: Selector::You,
                amount: Value::PowerOf(Arc::new(Selector::This)),
            },
        )))],
        ..creature(
            "Attendant of Vraska",
            cost(&[generic(1), b(), g()]),
            vec![CreatureType::Zombie, CreatureType::Soldier],
            3,
            3,
        )
    }
}

/// Defiant Ogre — {5}{R} 3/5. When it enters, choose one — • Put a +1/+1 counter on it. • Destroy target
/// artifact.
pub fn defiant_ogre() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            counters(Selector::This, 1),
            Effect::Destroy {
                what: target_filtered(R::Artifact),
            },
        ]))],
        ..creature(
            "Defiant Ogre",
            cost(&[generic(5), r()]),
            vec![CreatureType::Ogre, CreatureType::Warrior],
            3,
            5,
        )
    }
}

/// Rookie Mistake — {U} instant. Until end of turn, target creature gets +0/+2 and another target creature gets
/// -2/-0.
pub fn rookie_mistake() -> CardDefinition {
    card(
        "Rookie Mistake",
        cost(&[u()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(
                Selector::TargetFiltered {
                    slot: 0,
                    filter: R::Creature,
                },
                0,
                2,
            ),
            pump(
                Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Creature.and(R::OtherThanTargetSlot(0)),
                },
                -2,
                0,
            ),
        ]),
    )
}

/// Nef-Crop Entangler — {1}{R} 2/1. Trample You may exert it as it attacks. When you do, it gets +1/+2 until end
/// of turn.
pub fn nef_crop_entangler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample, Keyword::Exert],
        triggered_abilities: vec![on_exert(pump(Selector::This, 1, 2))],
        ..creature(
            "Nef-Crop Entangler",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Relentless Skaabs — {3}{U}{U} 4/4. As an additional cost to cast this spell, exile a creature card from your
/// graveyard. Undying
pub fn relentless_skaabs() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Undying],
        additional_cast_cost: vec![AdditionalCastCost::ExileFromGraveyard {
            filter: R::Creature,
            count: 1,
        }],
        ..creature(
            "Relentless Skaabs",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Zombie],
            4,
            4,
        )
    }
}

/// Touch of Death — {2}{B} sorcery. Touch of Death deals 1 damage to target player or planeswalker. You gain 1
/// life. Draw a card at the beginning of the next turn's upkeep.
pub fn touch_of_death() -> CardDefinition {
    card(
        "Touch of Death",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            deal(target_filtered(R::Player.or(R::Planeswalker)), Value::ONE),
            gain(1),
            Effect::AtNextTurnsUpkeep {
                body: Box::new(draw(1)),
            },
        ]),
    )
}

/// Fierce Invocation — {4}{R} sorcery. Manifest the top card of your library, then put two +1/+1 counters on it.
pub fn fierce_invocation() -> CardDefinition {
    card(
        "Fierce Invocation",
        cost(&[generic(4), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Manifest {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
            counters(Selector::LastMoved, 2),
        ]),
    )
}

/// Spire Patrol — {2}{W}{U} 3/2. Flying When it enters, tap target creature an opponent controls. That creature
/// doesn't untap during its controller's next untap step.
pub fn spire_patrol() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Tap {
                what: opposing(R::Creature),
            },
            Effect::SkipNextUntap {
                what: Selector::Target(0),
            },
        ]))],
        ..creature(
            "Spire Patrol",
            cost(&[generic(2), w(), u()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Goatnapper — {2}{R} 2/2. When it enters, untap target Goat and gain control of it until end of turn. It gains
/// haste until end of turn.
pub fn goatnapper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::GainControl {
                what: target_filtered(kind(CreatureType::Goat)),
                to: None,
                duration: Duration::EndOfTurn,
            },
            Effect::Untap {
                what: Selector::Target(0),
                up_to: None,
            },
            grant_eot(Selector::Target(0), Keyword::Haste),
        ]))],
        ..creature(
            "Goatnapper",
            cost(&[generic(2), r()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Runaway Carriage — {4} 5/6. Trample When it attacks or blocks, sacrifice it at end of combat.
pub fn runaway_carriage() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(crash()), blocks(crash())],
        ..creature(
            "Runaway Carriage",
            cost(&[generic(4)]),
            vec![CreatureType::Construct],
            5,
            6,
        )
    }
}

/// Resplendent Griffin — {1}{W}{U} 2/2. Flying Ascend Whenever it attacks, if you have the city's blessing, put
/// a +1/+1 counter on it.
pub fn resplendent_griffin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![ascend()],
        triggered_abilities: vec![intervening_if(on_attack(when(
            Predicate::HasCityBlessing { who: PlayerRef::You },
            counters(Selector::This, 1),
        )))],
        ..creature(
            "Resplendent Griffin",
            cost(&[generic(1), w(), u()]),
            vec![CreatureType::Griffin],
            2,
            2,
        )
    }
}

/// Thraben Foulbloods — {2}{B} 3/2. Delirium — It gets +1/+1 and has menace as long as there are four or more
/// card types among cards in your graveyard.
pub fn thraben_foulbloods() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Delirium — This creature gets +1/+1 and has menace as long as there are four or more card types among cards in your graveyard.",
            pump_self_if(
                Predicate::DeliriumActive { who: PlayerRef::You },
                1,
                1,
                vec![Keyword::Menace],
            ),
        ),
        ..creature(
            "Thraben Foulbloods",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Dog],
            3,
            2,
        )
    }
}

/// Halt Order — {2}{U} instant. Counter target artifact spell. Draw a card.
pub fn halt_order() -> CardDefinition {
    card(
        "Halt Order",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterSpell {
                what: target_filtered(R::IsSpellOnStack.and(R::Artifact)),
            },
            draw(1),
        ]),
    )
}

/// Mystic Denial — {1}{U}{U} instant. Counter target creature or sorcery spell.
pub fn mystic_denial() -> CardDefinition {
    card(
        "Mystic Denial",
        cost(&[generic(1), u(), u()]),
        CardType::Instant,
        Effect::CounterSpell {
            what: target_filtered(R::IsSpellOnStack.and(R::Creature.or(R::HasCardType(CardType::Sorcery)))),
        },
    )
}

/// Fatal Attraction — {2}{R} enchantment. Enchant creature When this Aura enters, it deals 2 damage to enchanted
/// creature. At the beginning of your upkeep, this Aura deals 4 damage to enchanted creature.
pub fn fatal_attraction() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(deal(enchanted(), Value::Const(2))),
            step(
                TurnStep::Upkeep,
                EventScope::YourControl,
                deal(enchanted(), Value::Const(4)),
            ),
        ],
        ..aura(
            "Fatal Attraction",
            cost(&[generic(2), r()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

/// Fire Juggler — {2}{R} 2/2. Whenever it becomes blocked, clash with an opponent. If you win, it deals 4 damage
/// to each creature blocking it.
pub fn fire_juggler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(
            EventKind::BecomesBlocked,
            Effect::ClashWithOpponent {
                on_win: Box::new(deal(
                    each(R::Creature.and(R::BlockingOrBlockedBySource)),
                    Value::Const(4),
                )),
                on_lose: None,
                with: None,
            },
        )],
        ..creature(
            "Fire Juggler",
            cost(&[generic(2), r()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Oaken Brawler — {3}{W} 2/4. When it enters, clash with an opponent. If you win, put a +1/+1 counter on it.
pub fn oaken_brawler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ClashWithOpponent {
            on_win: Box::new(counters(Selector::This, 1)),
            on_lose: None,
            with: None,
        })],
        ..creature(
            "Oaken Brawler",
            cost(&[generic(3), w()]),
            vec![CreatureType::Treefolk, CreatureType::Warrior],
            2,
            4,
        )
    }
}

/// Fistful of Force — {1}{G} instant. Target creature gets +2/+2 until end of turn. Clash with an opponent. If
/// you win, that creature gets an additional +2/+2 and gains trample until end of turn.
pub fn fistful_of_force() -> CardDefinition {
    card(
        "Fistful of Force",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), 2, 2),
            Effect::ClashWithOpponent {
                on_win: Box::new(Effect::Seq(vec![
                    pump(Selector::Target(0), 2, 2),
                    grant_eot(Selector::Target(0), Keyword::Trample),
                ])),
                on_lose: None,
                with: None,
            },
        ]),
    )
}

/// Hungry Spriggan — {2}{G} 1/1. Trample Whenever it attacks, it gets +3/+3 until end of turn.
pub fn hungry_spriggan() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(pump(Selector::This, 3, 3))],
        ..creature(
            "Hungry Spriggan",
            cost(&[generic(2), g()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Molten Frame — {1}{R} instant. Destroy target artifact creature. Cycling {2}
pub fn molten_frame() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Molten Frame",
            cost(&[generic(1), r()]),
            CardType::Instant,
            Effect::Destroy {
                what: target_filtered(R::Artifact.and(R::Creature)),
            },
        )
    }
}

/// Vengeful Rebel — {2}{B} 3/2. Revolt — When it enters, if a permanent left the battlefield under your control
/// this turn, target creature an opponent controls gets -3/-3 until end of turn.
pub fn vengeful_rebel() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(etb(when(
            Predicate::RevoltActive { who: PlayerRef::You },
            pump(opposing(R::Creature), -3, -3),
        )))],
        ..creature(
            "Vengeful Rebel",
            cost(&[generic(2), b()]),
            vec![CreatureType::Aetherborn, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Fan Favorite — {3}{B} 2/2. Assist {2}: It gets +1/+1 until end of turn. Any player may activate this ability.
pub fn fan_favorite() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist],
        activated_abilities: vec![ActivatedAbility {
            any_player: true,
            ..act(cost(&[generic(2)]), pump(Selector::This, 1, 1))
        }],
        ..creature(
            "Fan Favorite",
            cost(&[generic(3), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Plague Sliver — {2}{B}{B} 5/5. All Slivers have "At the beginning of your upkeep, this permanent deals 1
/// damage to you."
pub fn plague_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "All Slivers have \"At the beginning of your upkeep, this permanent deals 1 damage to you.\"",
            StaticEffect::GrantTriggeredAbility {
                filter: kind(CreatureType::Sliver),
                ability: Box::new(step(
                    TurnStep::Upkeep,
                    EventScope::YourControl,
                    deal(Selector::You, Value::ONE),
                )),
            },
        ),
        ..creature(
            "Plague Sliver",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Sliver],
            5,
            5,
        )
    }
}
