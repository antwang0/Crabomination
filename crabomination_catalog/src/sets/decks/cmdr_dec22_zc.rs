//! Commander cards that waited on one engine piece each.
//! Tests in `tests/recent_b/cmdr_dec22_zc.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, Keyword, SelectionRequirement as R, Selector,
    StaticAbility, Subtypes,
};
use crate::effect::shortcut::target_filtered;
use crate::effect::{Duration, Effect, PlayerRef, Predicate, StaticEffect, Value};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, w};

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition { name, cost: mana, card_types: vec![kind], effect, ..Default::default() }
}

/// Terrifying Presence — {1}{G} instant. Prevent the combat damage of every creature but target creature.
pub fn terrifying_presence() -> CardDefinition {
    card(
        "Terrifying Presence",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::PreventCombatDamageExceptByTarget { target: target_filtered(R::Creature) },
    )
}

/// Grisly Sigil — {B} sorcery, casualty 1. 1 damage to target creature or planeswalker and you gain 1;
/// 3 and 3 if it was dealt noncombat damage this turn.
pub fn grisly_sigil() -> CardDefinition {
    let it = || target_filtered(R::Creature.or(R::Planeswalker));
    let hit = |n| {
        Box::new(Effect::Seq(vec![
            Effect::DealDamage { to: it(), amount: Value::Const(n) },
            Effect::GainLife { who: Selector::You, amount: Value::Const(n) },
        ]))
    };
    CardDefinition {
        keywords: vec![Keyword::Casualty(1)],
        ..card(
            "Grisly Sigil",
            cost(&[b()]),
            CardType::Sorcery,
            Effect::If {
                cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::DealtNoncombatDamageThisTurn },
                then: hit(3),
                else_: hit(1),
            },
        )
    }
}

/// Sundering Stroke — {6}{R} sorcery. 7 damage divided among up to three targets; 7 to each for seven red mana.
pub fn sundering_stroke() -> CardDefinition {
    card(
        "Sundering Stroke",
        cost(&[generic(6), r()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::ManaSpentOfColorAtLeast { color: Color::Red, at_least: 7 },
            then: Box::new(Effect::DealDamage { to: Selector::AllTargets, amount: Value::Const(7) }),
            else_: Box::new(Effect::DealDamageDivided {
                total: Value::Const(7),
                filter: R::any_target(),
                max_targets: 3,
                retaliate_to_source: false,
            }),
        },
    )
}

/// Sigardian Paladin — {2}{G}{W} 4/4 with trample and lifelink once you've put a +1/+1 counter on a creature
/// this turn. {1}{G}{W}: the same for a creature you control with one.
pub fn sigardian_paladin() -> CardDefinition {
    let while_counted = |keyword| StaticAbility {
        description: "As long as you've put one or more +1/+1 counters on a creature this turn, this has trample and lifelink.",
        effect: StaticEffect::WhileCondition {
            condition: Predicate::PlusOneCounterPutOnCreatureThisTurn,
            inner: Box::new(StaticEffect::GrantKeyword { applies_to: Selector::This, keyword }),
        },
    };
    let grant = |keyword| Effect::GrantKeyword {
        what: target_filtered(R::Creature.and(R::ControlledByYou).and(R::WithCounter(CounterType::PlusOnePlusOne))),
        keyword,
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        subtypes: Subtypes { creature_types: vec![CreatureType::Human, CreatureType::Knight], ..Default::default() },
        power: 4,
        toughness: 4,
        static_abilities: vec![while_counted(Keyword::Trample), while_counted(Keyword::Lifelink)],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), g(), w()]),
            effect: Effect::Seq(vec![grant(Keyword::Trample), grant(Keyword::Lifelink)]),
            ..Default::default()
        }],
        ..card("Sigardian Paladin", cost(&[generic(2), g(), w()]), CardType::Creature, Effect::Noop)
    }
}

/// Faith's Shield — {W} instant. Target permanent you control gains protection from a color; at 5 or less life,
/// you and each permanent you control do instead.
pub fn faiths_shield() -> CardDefinition {
    let shield = |what| Box::new(Effect::GrantProtectionFromChosenColor { what, duration: Duration::EndOfTurn });
    let mine = || R::Permanent.and(R::ControlledByYou);
    card(
        "Faith's Shield",
        cost(&[w()]),
        CardType::Instant,
        Effect::If {
            cond: Predicate::ValueAtMost(Value::LifeOf(PlayerRef::You), Value::Const(5)),
            then: shield(Selector::Both(Arc::new(Selector::You), Arc::new(Selector::EachPermanent(mine())))),
            else_: shield(target_filtered(mine())),
        },
    )
}
