//! CR 123.7 — what each of Unfinity's 96 ability stickers grants, written into
//! the stickered object's definition (`sticker::print_sticker`). The text and
//! the ticket cost are on the sheet (`sticker::DEFAULT_STICKER_SHEETS`).

use crate::card::{
    ActivatedAbility, AdditionalCastCost, CardDefinition, CounterType, CreatureType, Keyword, Predicate,
    SelectionRequirement as R, StaticAbility, Subtypes, TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::*;
use crate::effect::{
    Duration, Effect, EventKind, EventScope, EventSpec, ManaPayload, PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::mana::{Color, ManaCost, SpendRestriction, cost, generic};
use crate::sticker::{STICKERS_PER_SHEET, StickerId};
use crate::turn_step::TurnStep;
use std::sync::Arc;

/// Give `def` the ability on ability sticker `id`; any other sticker is a no-op.
pub fn print_ability(def: &mut CardDefinition, id: StickerId) {
    let slot = id as usize % STICKERS_PER_SHEET;
    if !(6..=7).contains(&slot) {
        return;
    }
    // By sheet, 1-based as the inserts are numbered.
    let sheet = id as usize / STICKERS_PER_SHEET + 1;
    let kw = |def: &mut CardDefinition, ks: &[Keyword]| ks.iter().for_each(|k| def.keywords.push(k.clone()));
    let trig = |def: &mut CardDefinition, t: TriggeredAbility| def.triggered_abilities.push(t);
    let act = |def: &mut CardDefinition, a: ActivatedAbility| def.activated_abilities.push(a);
    match (sheet, slot - 6) {
        (1, 0) => kw(def, &[Keyword::Haste]),
        (1, _) => stat(
            def,
            "You may cast this card from your graveyard by paying 2 life in addition to paying its other costs.",
            StaticEffect::CastSelfFromGraveyardWithCost(AdditionalCastCost::PayLife { amount: 2 }),
        ),
        (2, 0) => kw(def, &[Keyword::Deathtouch]),
        (2, _) => trig(def, connects(Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::TriggerEventAmount,
            definition: Arc::new(squirrel()),
        })),
        (3, 0) => kw(def, &[Keyword::Menace]),
        (3, _) => kw(def, &[Keyword::Persist]),
        (4, 0) => (0..2).for_each(|_| trig(def, exalted())),
        (4, _) => kw(def, &[Keyword::Shadow]),
        (5, 0) => {
            let x = Value::GenericManaIn(Arc::new(Selector::TriggerSource));
            trig(def, TriggeredAbility {
                event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
                effect: pump_by(Selector::This, x.clone(), x),
            });
        }
        (5, _) => kw(def, &[Keyword::Hexproof]),
        (6, 0) => kw(def, &[Keyword::FirstStrike]),
        (6, _) => trig(def, connects(Effect::Draw { who: Selector::You, amount: Value::TriggerEventAmount })),
        (7, 0) => act(def, ActivatedAbility { sac_cost: true, effect: draw(2), ..Default::default() }),
        (7, _) => trig(def, on_attack(Effect::Proliferate)),
        (8, 0) => act(def, tap_for_two(SpendRestriction::NoncreatureSpellsOnly)),
        (8, _) => kw(def, &[Keyword::Infect]),
        (9, 0) => kw(def, &[Keyword::Bushido(2)]),
        (9, _) => kw(def, &[Keyword::DoubleStrike]),
        (10, 0) => kw(def, &[Keyword::Vigilance]),
        (10, _) => act(def, ActivatedAbility {
            tap_cost: true,
            ..paid(1, Effect::Tap { what: target_filtered(R::Creature) })
        }),
        (11, 0) => kw(def, &[Keyword::Lifelink]),
        (11, _) => {
            kw(def, &[Keyword::MustBeBlocked]);
            let blockers = Value::BlockersOf(Arc::new(Selector::This));
            trig(def, TriggeredAbility {
                event: EventSpec::new(EventKind::BecomesBlocked, EventScope::SelfSource),
                effect: pump_by(Selector::This, blockers.clone(), blockers),
            });
        }
        (12, 0) => trig(def, on_attack(gain_life(2))),
        (12, _) => kw(def, &[Keyword::Vigilance, Keyword::Reach]),
        (13, 0) => trig(def, on_attack(bolster(1))),
        (13, _) => kw(def, &[Keyword::Indestructible]),
        (14, 0) => trig(def, on_attack(Effect::Scry { who: PlayerRef::You, amount: Value::ONE })),
        (14, _) => trig(def, leaves(may(
            "Destroy target artifact or enchantment?",
            Effect::Destroy { what: target_filtered(R::Artifact.or(R::Enchantment)) },
        ))),
        (15, 0) => act(def, tapped(Effect::GrantKeyword {
            what: target_filtered(R::Creature),
            keyword: Keyword::Haste,
            duration: Duration::EndOfTurn,
        })),
        (15, _) => kw(def, &[Keyword::Deathtouch, Keyword::Lifelink]),
        (16, 0) => trig(def, dies(may(
            "Return target creature to its owner's hand?",
            return_target_creature_to_hand(),
        ))),
        (16, _) => trig(def, on_attack(pump(yours(), 1, 1))),
        (17, 0) => trig(def, mentor()),
        (17, _) => trig(def, leaves(may(
            "Destroy target creature with power 4 or greater?",
            Effect::Destroy { what: target_filtered(R::Creature.and(R::PowerAtLeast(4))) },
        ))),
        (18, 0) => trig(def, on_attack(Effect::GainTickets { who: PlayerRef::You, amount: 1 })),
        (18, _) => kw(def, &[Keyword::Undying]),
        (19, 0) => trig(def, connects(Effect::ExileAndReturnToOwner {
            what: target_filtered(R::Creature.and(R::ControlledByYou)),
        })),
        (19, _) => act(def, tapped(Effect::Untap {
            what: target_filtered(R::Permanent.and(R::OtherThanSource)),
            up_to: None,
        })),
        (20, 0) => kw(def, &[Keyword::Trample]),
        (20, _) => act(def, monstrosity(cost(&[generic(3)]), 3)),
        (21, 0) => act(def, outlast(cost(&[generic(1)]))),
        (21, _) => trig(def, dies(Effect::GainTickets { who: PlayerRef::You, amount: 7 })),
        (22, 0) => (0..2).for_each(|_| trig(def, prowess_trigger())),
        (22, _) => act(def, ActivatedAbility { tap_cost: true, ..paid(2, deal(2, target_any())) }),
        (23, 0) => trig(def, afflict(2)),
        (23, _) => kw(def, &[Keyword::Flying]),
        (24, 0) => trig(def, on_attack(Effect::Untap { what: target_filtered(R::Permanent), up_to: None })),
        (24, _) => trig(def, creature_enters(pump(yours(), 1, 1))),
        (25, 0) => trig(def, leaves(mint_token(crate::tokens::food_token(), 2))),
        (25, _) => trig(def, dies(Effect::Destroy { what: target_filtered(R::Permanent.and(R::Nonland)) })),
        (26, 0) => act(def, paid(1, Effect::GainAllCreatureTypes {
            what: target_filtered(R::Creature),
            duration: Duration::EndOfTurn,
        })),
        (26, _) => trig(def, with_copies(magecraft(draw(1)))),
        (27, 0) => act(def, tapped(Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::NextRollExtraDieThisTurn { who: PlayerRef::Target(0) }),
        })),
        (27, _) => kw(def, &[Keyword::ProtectionFromManaValueParity { odd: true }]),
        (28, 0) => trig(def, leaves(draw(1))),
        (28, _) => trig(def, creature_enters(Effect::BecomeCreature {
            what: Selector::This,
            power: Value::Const(13),
            toughness: Value::Const(13),
            creature_types: vec![CreatureType::Eldrazi],
            keywords: vec![],
            duration: Duration::EndOfTurn,
        })),
        (29, 0) => kw(def, &[Keyword::Skulk]),
        (29, _) => trig(def, battle_cry(1)),
        (30, 0) => act(def, tapped(Effect::Seq(vec![draw(1), discard(Selector::You, 1, false)]))),
        (30, _) => trig(def, on_attack(Effect::Seq(vec![gain_life(3), draw(1)]))),
        (31, 0) => act(def, paid(1, Effect::CantBlockSourceThisTurn { target: target_filtered(R::Creature) })),
        (31, _) => trig(def, TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer).with_filter(
                Predicate::All(vec![
                    Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::ONE },
                    Predicate::SourceIsCreature,
                ]),
            ),
            effect: Effect::Seq(vec![
                Effect::AddCounter { what: Selector::This, kind: CounterType::MinusOneMinusOne, amount: Value::ONE },
                draw(1),
            ]),
        }),
        (32, 0) => act(def, paid(2, pump(Selector::This, 2, 0))),
        (32, _) => trig(def, creature_enters(deal(2, target_filtered(R::Player)))),
        (33, 0) => act(def, paid(1, pump(Selector::This, 1, -1))),
        (33, _) => trig(def, on_dies(may("Put X +1/+1 counters on target creature?", Effect::AddCounter {
            what: target_filtered(R::Creature),
            kind: CounterType::PlusOnePlusOne,
            amount: Value::PowerOf(Arc::new(Selector::TriggerSource)),
        }))),
        (34, 0) => trig(def, on_attack(mint_treasures(1))),
        (34, _) => act(def, paid(3, Effect::GrantKeyword {
            what: target_filtered(R::Creature),
            keyword: Keyword::Flying,
            duration: Duration::EndOfTurn,
        })),
        (35, 0) => trig(def, leaves(discard(target_filtered(R::Player), 1, false))),
        (35, _) => trig(def, leaves(mint_token(crate::tokens::clown_robot_token(), 5))),
        (36, 0) => trig(def, dies(Effect::Move {
            what: target_filtered(R::Noncreature.and(R::Nonland).from_your_graveyard()),
            to: ZoneDest::Hand(PlayerRef::You),
        })),
        (36, _) => trig(def, connects(Effect::Mill {
            who: Selector::Player(PlayerRef::DefendingPlayer),
            amount: Value::Times(Arc::new(Value::Const(2)), Arc::new(Value::TriggerEventAmount)),
        })),
        (37, 0) => kw(def, &[Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))]),
        (37, _) => trig(def, provoke()),
        (38, 0) => act(def, tapped(add_any_one_color(1))),
        (38, _) => trig(def, TriggeredAbility {
            event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource).with_filter(Predicate::EntityMatches {
                what: Selector::This,
                filter: R::HasCreatureType(CreatureType::Brushwagg).negate(),
            }),
            effect: pump_by(Selector::This, Value::TypeLineWords(Arc::new(Selector::This)), Value::ZERO),
        }),
        (39, 0) => act(def, tapped(gain_life(1))),
        (39, _) => trig(def, on_attack(Effect::Tap {
            what: Selector::EachPermanent(R::Creature.and(R::ControlledByOpponent).and(R::PowerOrToughnessOfSource)),
        })),
        (40, 0) => trig(def, on_attack(grow(1))),
        (40, _) => stat(
            def,
            "Metalcraft — This permanent has protection from noncreature permanents as long as you control three or more artifacts.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::MetalcraftActive { who: PlayerRef::You },
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::ProtectionFromMatching(Arc::new(R::Permanent.and(R::Noncreature)))],
            },
        ),
        (41, 0) => act(def, paid(5, pump(yours(), 1, 1))),
        (41, _) => kw(def, &[Keyword::ProtectionFromMatching(Arc::new(R::Creature.and(R::CreatureTypesAtLeast(2))))]),
        (42, 0) => trig(def, heroic(grow(2))),
        (42, _) => kw(def, &[Keyword::ProtectionFromManaValueParity { odd: false }]),
        (43, 0) => stat(
            def,
            "Hellbent — This creature gets +3/+3 as long as you have no cards in hand.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::HellbentActive { who: PlayerRef::You },
                power: 3,
                toughness: 3,
                keywords: vec![],
            },
        ),
        (43, _) => act(def, ActivatedAbility {
            sac_cost: true,
            ..paid(2, Effect::DealDamageDivided {
                total: Value::SacrificedPower,
                filter: R::Creature,
                max_targets: 20,
                retaliate_to_source: false,
            })
        }),
        (44, 0) => act(def, tapped(Effect::Move {
            what: target_filtered(R::Any.from_any_graveyard()),
            to: ZoneDest::Exile,
        })),
        (44, _) => stat(
            def,
            "Threshold — As long as seven or more cards are in your graveyard, this creature gets +4/+0 and has trample.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::ThresholdActive { who: PlayerRef::You },
                power: 4,
                toughness: 0,
                keywords: vec![Keyword::Trample],
            },
        ),
        (45, 0) => act(def, tap_for_two(SpendRestriction::CreatureOnly)),
        (45, _) => trig(def, TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl),
            effect: Effect::BecomeCreature {
                what: target_filtered(R::Artifact.and(R::Noncreature).and(R::ControlledByYou)),
                power: Value::Const(4),
                toughness: Value::Const(4),
                creature_types: vec![],
                keywords: vec![Keyword::Flying],
                duration: Duration::EndOfTurn,
            },
        }),
        (46, 0) => act(def, ActivatedAbility {
            exile_self_cost: true,
            effect: Effect::GrantMayPlay {
                what: target_filtered(R::Nonland.from_your_graveyard()),
                duration: crate::card::MayPlayDuration::EndOfThisTurn,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            },
            ..Default::default()
        }),
        (46, _) => trig(def, TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::YourControl),
            effect: drain(1),
        }),
        (47, 0) => act(def, paid(1, Effect::SwitchPT { what: Selector::This, duration: Duration::EndOfTurn })),
        (47, _) => trig(def, on_attack(pump(Selector::This, 5, 5))),
        (48, 0) => trig(def, landfall(grow(1))),
        (48, _) => trig(def, blocked_by_each(R::Creature, pump(Selector::TriggerSource, -4, -4))),
        _ => {}
    }
}

fn stat(def: &mut CardDefinition, description: &'static str, effect: StaticEffect) {
    def.static_abilities.push(StaticAbility { description, effect });
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo { description: description.into(), body: Box::new(body) }
}

fn yours() -> Selector {
    Selector::EachPermanent(R::Creature.and(R::ControlledByYou))
}

fn pump_by(what: Selector, power: Value, toughness: Value) -> Effect {
    Effect::PumpPT { what, power, toughness, duration: Duration::EndOfTurn }
}

fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    pump_by(what, Value::Const(power), Value::Const(toughness))
}

fn grow(n: i32) -> Effect {
    Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::Const(n) }
}

fn tapped(effect: Effect) -> ActivatedAbility {
    ActivatedAbility { tap_cost: true, effect, ..Default::default() }
}

fn paid(n: u32, effect: Effect) -> ActivatedAbility {
    ActivatedAbility { mana_cost: mana(n), effect, ..Default::default() }
}

fn mana(n: u32) -> ManaCost {
    cost(&[generic(n)])
}

fn tap_for_two(only: SpendRestriction) -> ActivatedAbility {
    tapped(Effect::AddMana {
        who: PlayerRef::You,
        pool: ManaPayload::Restricted(Box::new(ManaPayload::Colorless(Value::Const(2))), only),
    })
}

/// "Whenever this creature deals combat damage to a player".
fn connects(effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource), effect }
}

/// "When this permanent leaves the battlefield".
fn leaves(effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource), effect }
}

/// "When this permanent dies" — any permanent, not a creature alone (CR 700.4).
fn dies(effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(EventKind::PermanentDied, EventScope::SelfSource), effect }
}

/// "Whenever a creature enters under your control".
fn creature_enters(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl)
            .with_filter(Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature }),
        effect,
    }
}

fn squirrel() -> TokenDefinition {
    TokenDefinition {
        name: "Squirrel".into(),
        power: 1,
        toughness: 1,
        colors: vec![Color::Green],
        card_types: vec![crate::card::CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Squirrel], ..Default::default() },
        ..Default::default()
    }
}
