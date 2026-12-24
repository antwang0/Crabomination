use crate::card::{CardDefinition, CardType, Effect, SelectionRequirement, Value};
use crate::effect::shortcut::target_filtered;
use crate::effect::{PlayerRef, Selector, ZoneDest};
use crate::mana::{b, cost};

/// Reanimate — {B} Sorcery. Put target creature card from a graveyard onto
/// the battlefield under your control. You lose life equal to that
/// creature's mana value.
///
/// The life loss follows the move (2025-09-19 rulings: Platinum Emperion
/// applies, and a lethal loss ends the game before the ETB triggers resolve),
/// but its amount is the graveyard card's mana value — read first by `WithX`,
/// so a reanimated Clone entering as a copy costs the Clone's.
pub fn reanimate() -> CardDefinition {
    CardDefinition {
        name: "Reanimate",
        cost: cost(&[b()]),
        card_types: vec![CardType::Sorcery],
        effect: Effect::WithX {
            x: Value::ManaValueOf(std::sync::Arc::new(Selector::Target(0))),
            body: Box::new(Effect::Seq(vec![
                Effect::Move {
                    // "from **a** graveyard" — either one, but never the
                    // battlefield and never exile.
                    what: target_filtered(SelectionRequirement::Creature.from_any_graveyard()),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
                Effect::LoseLife { who: Selector::You, amount: Value::XFromCost },
            ])),
        },
        ..Default::default()
    }
}
