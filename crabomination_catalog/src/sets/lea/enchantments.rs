use crate::card::{
    CardDefinition, CardType, Effect, EventKind, EventScope, EventSpec, SelectionRequirement,
    StaticAbility, StaticEffect, TriggeredAbility,
};
use crate::effect::{PlayerRef, Selector, ZoneDest};
use crate::mana::{b, cost, generic, r, w};

/// Glorious Anthem — {1}{W}{W} Enchantment
/// Creatures you control get +1/+1.
pub fn glorious_anthem() -> CardDefinition {
    CardDefinition {
        name: "Glorious Anthem",
        cost: cost(&[generic(1), w(), w()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Creatures you control get +1/+1",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(
                    SelectionRequirement::Creature.and(SelectionRequirement::ControlledByYou),
                ),
                power: 1,
                toughness: 1,
            },
        }],
        ..Default::default()
    }
}

/// Smoke — {R}{R} Enchantment (LEA). "Players can't untap more than one
/// creature during their untap steps." (Oracle; the LEA printing's "creatures
/// don't untap" was errata'd.) `MaxOneUntapPerStep` over `Creature`, which
/// `do_untap` (CR 502.3) applies to every player.
pub fn smoke() -> CardDefinition {
    CardDefinition {
        name: "Smoke",
        cost: cost(&[r(), r()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Players can't untap more than one creature during their untap steps.",
            effect: StaticEffect::MaxOneUntapPerStep { filter: SelectionRequirement::Creature },
        }],
        ..Default::default()
    }
}

/// Stasis — {1}{U} Enchantment (LEA). Players skip their untap steps
/// (CR 614.10). At the beginning of your upkeep, sacrifice Stasis unless
/// you pay {U}.
pub fn stasis() -> CardDefinition {
    use crate::game::types::TurnStep;
    use crate::mana::u;
    CardDefinition {
        name: "Stasis",
        cost: cost(&[generic(1), u()]),
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Players skip their untap steps.",
            effect: StaticEffect::SkipStep {
                step: TurnStep::Untap,
                all_players: true,
            },
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::StepBegins(TurnStep::Upkeep),
                EventScope::YourControl,
            ),
            effect: Effect::PayManaOrElse {
                mana_cost: cost(&[u()]),
                otherwise: Box::new(Effect::SacrificeSource),
            },
        }],
        ..Default::default()
    }
}

/// Animate Dead — {1}{B} Aura that reanimates a creature, gives it -1/-0, and
/// takes it with it when it leaves.
pub fn animate_dead() -> CardDefinition {
    CardDefinition {
        name: "Animate Dead",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Enchantment],
        subtypes: crate::card::Subtypes {
            enchantment_subtypes: vec![crate::card::EnchantmentSubtype::Aura],
            ..Default::default()
        },
        equipped_bonus: Some(crate::card::EquipBonus { power: -1, ..Default::default() }),
        triggered_abilities: vec![
            // CR 603.4 — "if it's on the battlefield": gone in response, nothing
            // returns (2016-06-08 ruling).
            crate::effect::shortcut::intervening_if(TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
                effect: Effect::If {
                    cond: crate::card::Predicate::SourceOnBattlefield,
                    then: Box::new(Effect::Seq(vec![
                        Effect::Move {
                            what: Selector::TargetFiltered {
                                slot: 0,
                                // "Enchant creature card in **a** graveyard" —
                                // either one, and never a battlefield permanent.
                                filter: SelectionRequirement::Creature.from_any_graveyard(),
                            },
                            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                        },
                        Effect::Attach { what: Selector::This, to: Selector::LastMoved },
                    ])),
                    else_: Box::new(Effect::Noop),
                },
            }),
            TriggeredAbility {
                event: EventSpec::new(
                    EventKind::PermanentLeavesBattlefield,
                    EventScope::SelfSource,
                ),
                effect: Effect::SacrificeSelected {
                    what: Selector::AttachedTo(std::sync::Arc::new(Selector::This)),
                },
            },
        ],
        ..Default::default()
    }
}
