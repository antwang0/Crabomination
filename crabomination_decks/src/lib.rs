//! The Commander pod's decks (`crabomination::pod` re-exports them).

use crabomination_base::card::CardDefinition;
// `crate::catalog::*` inside the lists.
use crabomination_catalog as catalog;

/// `crate::cube::CardFactory` inside the lists.
mod cube {
    pub type CardFactory = fn() -> super::CardDefinition;
}
use cube::CardFactory;

#[path = "../../crabomination/src/pod/decks.rs"]
pub mod decks;
#[path = "../../crabomination/src/pod/seats.rs"]
mod seats;
pub use seats::target_decks;

/// One Commander deck: the commander(s) that start in the command zone plus
/// the rest of the 99. Kept as factories so a pod template is built once and
/// cloned per game, the way `crabomination::recommend::build_match_template` is.
#[derive(Clone, Copy)]
pub struct PodDeck {
    pub name: &'static str,
    /// One commander, or two under Partner / Background (CR 702.124).
    pub commanders: &'static [CardFactory],
    /// The rest of the deck — `commanders.len() + main.len()` must be 100.
    pub main: &'static [CardFactory],
}

impl PodDeck {
    /// CR 903.5a — the deck's cards, commanders included (exactly 100 unless
    /// [`no_max_deck_size`](Self::no_max_deck_size)).
    pub fn card_count(&self) -> usize {
        self.commanders.len() + self.main.len()
    }

    /// A commander's Rulebreaker lifts the 100-card maximum (Whtz).
    pub fn no_max_deck_size(&self) -> bool {
        self.commanders.iter().any(|f| {
            f().static_abilities.iter().any(|sa| matches!(sa.effect, crabomination_base::effect::StaticEffect::RulebreakerNoMaxDeckSize))
        })
    }
}
