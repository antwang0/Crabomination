//! The paper cards every format bans or restricts, which kept them off the earlier lists. Tests in
//! `tests/recent_b/restricted.rs`.

use super::cmdr_kit::{card, creature, each, filtered, n, on, stat, tap_act, untap, you_cast, yours};
use crate::card::{ActivatedAbility, CardDefinition, CardType, CreatureType as C, EventKind, EventScope, Keyword, Predicate, SelectionRequirement as R, Supertype};
use crate::effect::shortcut::land_was_played;
use crate::effect::{Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value};
use crate::mana::{SpendRestriction, cost, g, generic, u, w};
use crate::sets::enters_tapped;

/// Balance — {1}{W} Sorcery. Every player levels down to the fewest lands, then cards in hand, then creatures.
pub fn balance() -> CardDefinition {
    card("Balance", cost(&[generic(1), w()]), CardType::Sorcery, Effect::Balance)
}

/// Fastbond — {G}. Any number of lands a turn, each after the first for 1 damage.
pub fn fastbond() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "You may play any number of lands on each of your turns.",
            StaticEffect::AnyNumberOfLandPlays,
        )],
        triggered_abilities: vec![filtered(
            on(
                EventKind::LandPlayed,
                EventScope::YourControl,
                Effect::DealDamage { to: Selector::You, amount: n(1) },
            ),
            Predicate::All(vec![
                land_was_played(),
                Predicate::ValueAtLeast(Value::LandsPlayedThisTurn(PlayerRef::You), n(2)),
            ]),
        )],
        ..card("Fastbond", cost(&[g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Paradox Engine — {5} legendary. You cast a spell: untap all nonland permanents you control.
pub fn paradox_engine() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![you_cast(R::Any, untap(each(yours(R::Permanent.and(R::Nonland)))))],
        ..card("Paradox Engine", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}

/// Time Vault — {2}. Enters tapped and stays so, but for a skipped turn (CR 614.10). {T}: an extra turn.
pub fn time_vault() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            enters_tapped(),
            stat(
                "This artifact doesn't untap during your untap step.",
                StaticEffect::PreventUntap { applies_to: Selector::This },
            ),
            stat(
                "If you would begin your turn while this artifact is tapped, you may skip that turn instead. If you do, untap this artifact.",
                StaticEffect::MaySkipTurnToUntap,
            ),
        ],
        activated_abilities: vec![tap_act(cost(&[]), Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) })],
        ..card("Time Vault", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Jeweled Lotus — {0}. {T}, sacrifice it: three mana of any one color, for your commander alone.
pub fn jeweled_lotus() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..tap_act(
                cost(&[]),
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Restricted(
                        Box::new(ManaPayload::AnyOneColor(n(3))),
                        SpendRestriction::CommanderSpellsOnly,
                    ),
                },
            )
        }],
        ..card("Jeweled Lotus", cost(&[generic(0)]), CardType::Artifact, Effect::Noop)
    }
}

/// Hullbreacher — {2}{U} 3/2 flash. An opponent's draws past the first of their draw step are your Treasures.
pub fn hullbreacher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        static_abilities: vec![stat(
            "If an opponent would draw a card except the first one they draw in each of their draw steps, instead you create a Treasure token.",
            StaticEffect::OpponentExtraDrawsBecomeTreasures,
        )],
        ..creature("Hullbreacher", cost(&[generic(2), u()]), vec![C::Merfolk, C::Pirate], 3, 2)
    }
}
