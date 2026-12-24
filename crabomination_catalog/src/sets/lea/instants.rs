use crate::card::{CardDefinition, CardType, SelectionRequirement, Selector, Value};
use crate::effect::Effect;
use crate::effect::shortcut::{
    add_mana, counter_target_spell, deal, pump_target, target_filtered,
};
use crate::mana::{Color, b, cost, g, generic, r, u, w};

/// Swords to Plowshares — {W}: exile target creature; its controller
/// gains life equal to its power. Oracle order: the exile comes first, so a
/// "players can't gain life" or lifegain trigger on the exiled creature no
/// longer sees the gain, and the power is the last-known one (the 2022-12-08
/// ruling; CR 608.2h `target_lki`).
pub fn swords_to_plowshares() -> CardDefinition {
    use crate::effect::PlayerRef;
    CardDefinition {
        name: "Swords to Plowshares",
        cost: cost(&[w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Seq(vec![
            Effect::Exile { what: target_filtered(SelectionRequirement::Creature) },
            Effect::GainLife {
                who: Selector::Player(PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0)))),
                amount: Value::PowerOf(std::sync::Arc::new(Selector::Target(0))),
            },
        ]),
        ..Default::default()
    }
}

/// Counterspell — {U}{U}: counter target spell
pub fn counterspell() -> CardDefinition {
    CardDefinition {
        name: "Counterspell",
        cost: cost(&[u(), u()]),
        card_types: vec![CardType::Instant],
        effect: counter_target_spell(),
        ..Default::default()
    }
}

/// Ancestral Recall — {U}: draw 3 cards
pub fn ancestral_recall() -> CardDefinition {
    CardDefinition {
        name: "Ancestral Recall",
        cost: cost(&[u()]),
        card_types: vec![CardType::Instant],
        // "Target player draws three cards" — the caster picks any player
        // (themselves or an opponent), so the draw resolves on the chosen
        // target rather than always the caster.
        effect: Effect::Draw {
            who: target_filtered(SelectionRequirement::Player),
            amount: crate::effect::Value::Const(3),
        },
        ..Default::default()
    }
}

/// Dark Ritual — {B}: add {B}{B}{B} to your mana pool
pub fn dark_ritual() -> CardDefinition {
    CardDefinition {
        name: "Dark Ritual",
        cost: cost(&[b()]),
        card_types: vec![CardType::Instant],
        effect: add_mana(vec![Color::Black, Color::Black, Color::Black]),
        ..Default::default()
    }
}

/// Terror — {1}{B}: destroy target nonartifact, nonblack creature. It
/// can't be regenerated.
pub fn terror() -> CardDefinition {
    let filter = SelectionRequirement::Creature
        .and(SelectionRequirement::HasColor(Color::Black).negate())
        .and(SelectionRequirement::HasCardType(CardType::Artifact).negate());
    CardDefinition {
        name: "Terror",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::DestroyNoRegen {
            what: target_filtered(filter),
        },
        ..Default::default()
    }
}

/// Lightning Bolt — {R}: deal 3 damage to any target
pub fn lightning_bolt() -> CardDefinition {
    CardDefinition {
        name: "Lightning Bolt",
        cost: cost(&[r()]),
        card_types: vec![CardType::Instant],
        effect: deal(3, crate::effect::shortcut::target_any()),
        ..Default::default()
    }
}

/// Giant Growth — {G}: target creature gets +3/+3 until end of turn
pub fn giant_growth() -> CardDefinition {
    CardDefinition {
        name: "Giant Growth",
        cost: cost(&[g()]),
        card_types: vec![CardType::Instant],
        effect: pump_target(3, 3),
        ..Default::default()
    }
}

/// Fog — {G} Instant. "Prevent all combat damage that would be dealt this
/// turn." (CR 615.1)
pub fn fog() -> CardDefinition {
    CardDefinition {
        name: "Fog",
        cost: cost(&[g()]),
        card_types: vec![CardType::Instant],
        effect: Effect::PreventAllCombatDamageThisTurn,
        ..Default::default()
    }
}

/// Holy Day — {W} Instant. "Prevent all combat damage that would be dealt
/// this turn." (White Fog.)
pub fn holy_day() -> CardDefinition {
    CardDefinition {
        name: "Holy Day",
        cost: cost(&[w()]),
        card_types: vec![CardType::Instant],
        effect: Effect::PreventAllCombatDamageThisTurn,
        ..Default::default()
    }
}

/// Darkness — {B} Instant. "Prevent all combat damage that would be dealt
/// this turn." (Black Fog.)
pub fn darkness() -> CardDefinition {
    CardDefinition {
        name: "Darkness",
        cost: cost(&[b()]),
        card_types: vec![CardType::Instant],
        effect: Effect::PreventAllCombatDamageThisTurn,
        ..Default::default()
    }
}

/// Essence Scatter — {1}{U} Instant. "Counter target creature spell."
pub fn essence_scatter() -> CardDefinition {
    CardDefinition {
        name: "Essence Scatter",
        cost: cost(&[generic(1), u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::CounterSpell {
            what: target_filtered(
                SelectionRequirement::IsSpellOnStack
                    .and(SelectionRequirement::HasCardType(CardType::Creature)),
            ),
        },
        ..Default::default()
    }
}
