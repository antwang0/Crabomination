//! Heroes of the Realm, holiday and oversized cards that need nothing but rules. Tests in `tests/recent_b/playtest_za.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType as C, EnchantmentSubtype, EventKind, EventScope, EventSpec, Keyword, LoyaltyAbility,
    PlaneswalkerSubtype, Predicate, SelectionRequirement as R, StaticAbility, Subtypes, Supertype, TriggeredAbility,
};
use crate::effect::shortcut::{etb, evoke, token_copy_of};
use crate::effect::{DelayedTriggerKind, Duration, Effect, PlayerRef, Selector, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, b, cost, g, generic, r, u, w, x};

/// Garruk the Slayer — the oversized planeswalker, loyalty 20. 0: a 2/2 green Wolf. +4: target Wolf gets +1/+0 and deathtouch this turn.
/// −10: destroy target creature; its toughness in loyalty. −25: destroy all creatures you don't control.
pub fn garruk_the_slayer() -> CardDefinition {
    let act = |loyalty_cost, effect| LoyaltyAbility { loyalty_cost, effect, ..Default::default() };
    let wolf = || tgt(kind(C::Wolf).and(R::Creature));
    let toughness = Value::ToughnessOf(arc(Selector::Target(0)));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Garruk], ..Default::default() },
        color_indicator: vec![Color::Black, Color::Green],
        base_loyalty: 20,
        loyalty_abilities: vec![
            act(0, mint(n(1), token("Wolf", 2, 2, vec![Color::Green], vec![C::Wolf]))),
            act(4, seq(vec![pump(wolf(), 1, 0), grant_eot(Selector::Target(0), Keyword::Deathtouch)])),
            act(
                -10,
                seq(vec![
                    Effect::Destroy { what: tgt(R::Creature) },
                    Effect::AddCounter { what: Selector::This, kind: CounterType::Loyalty, amount: toughness },
                ]),
            ),
            act(-25, Effect::Destroy { what: each(R::Creature.and(R::ControlledByYou.negate())) }),
        ],
        ..card("Garruk the Slayer", cost(&[]), CardType::Planeswalker, Effect::Noop)
    }
}

/// Cheer — {3}{R}{W} 4/4 Elemental Incarnation, lifelink, haste. Enters: two copies of target token. Evoke costs celebrating an opponent,
/// which takes a person and no mana.
pub fn cheer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink, Keyword::Haste],
        triggered_abilities: vec![etb(token_copy_of(PlayerRef::You, n(2), tgt(R::IsToken)))],
        alternative_cost: Some(evoke(cost(&[]))),
        ..creature("Cheer", cost(&[generic(3), r(), w()]), vec![C::Elemental, C::Incarnation], 4, 4)
    }
}

/// Wizard from Beyond — {W}{U}{B}{R}{G} Background. Your commander creatures are Clerics, Rogues, Warriors and Wizards too. With a full
/// party, an ability of a creature you control that triggers triggers once more.
pub fn wizard_from_beyond() -> CardDefinition {
    let mut statics: Vec<StaticAbility> = [C::Cleric, C::Rogue, C::Warrior, C::Wizard]
        .into_iter()
        .map(|creature_type| {
            stat(
                "Commander creatures you own are Clerics, Rogues, Warriors, and Wizards in addition to their other types.",
                StaticEffect::AddCreatureTypeToMatching { applies_to: each(R::Creature.and(R::IsCommander).and(R::OwnedByYou)), creature_type },
            )
        })
        .collect();
    statics.push(stat(
        "As long as you have a full party, if an ability of a creature you control triggers, that ability triggers an additional time.",
        StaticEffect::WhileCondition {
            condition: Predicate::ValueAtLeast(Value::PartyCount, n(4)),
            inner: Box::new(StaticEffect::DoubleControllerTriggersMatching { filter: R::Creature, include_spells: false }),
        },
    ));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Background], ..Default::default() },
        static_abilities: statics,
        ..card("Wizard from Beyond", cost(&[w(), u(), b(), r(), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// In Residence — {X}{R}{G} enchantment. Enters: exile a legendary creature card of mana value X or less from your library. At your first
/// main phase you may introduce it: it enters with haste, and is exiled again at the next end step.
pub fn in_residence() -> CardDefinition {
    let guest = || Selector::CardExiledWithSource;
    let leave = Effect::Move { what: Selector::Target(0), to: ZoneDest::ExileWithSourceStamp };
    let introduce = Effect::MayDo {
        description: "Introduce the exiled card?".into(),
        body: Box::new(seq(vec![
            Effect::Move { what: guest(), to: onto_yours(false) },
            Effect::GrantKeyword { what: Selector::LastMoved, keyword: Keyword::Haste, duration: Duration::Permanent },
            Effect::DelayUntilWithCapture { kind: DelayedTriggerKind::NextEndStep, capture: Selector::LastMoved, body: Box::new(leave) },
        ])),
    };
    let wanted = R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::ManaValueAtMostXFromCost);
    CardDefinition {
        triggered_abilities: vec![
            etb(tutor(wanted, ZoneDest::ExileWithSourceStamp)),
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::PreCombatMain), EventScope::YourControl)
                    .with_filter(Predicate::SelectorExists(guest())),
                effect: introduce,
            },
        ],
        ..card("In Residence", cost(&[x(), r(), g()]), CardType::Enchantment, Effect::Noop)
    }
}
