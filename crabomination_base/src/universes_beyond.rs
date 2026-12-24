//! Which cards are Universes Beyond: those Magic only has with other people's
//! characters and worlds (Marvel, Final Fantasy, The Lord of the Rings, …).
//! A card that has been printed in Magic's own world too isn't one, whatever
//! some of its printings show; and Dungeons & Dragons isn't another world.
//!
//! The list is written by `scripts/universes_beyond.py`.

use std::collections::HashSet;
use std::sync::LazyLock;

static NAMES: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| include_str!("universes_beyond.txt").lines().collect());

/// Whether the card named `name` (its front face, or both halves of a split
/// card) is Universes Beyond.
pub fn is_universes_beyond(name: &str) -> bool {
    NAMES.contains(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_beyond_if_magic_has_no_other() {
        for name in [
            "The One Ring",
            "Optimus Prime, Hero",
            // Also as a promo.
            "Sazh's Chocobo",
            "Lórien Revealed",
            "Lorien Revealed",
            "Peter Parker",
            "Coward // Killer",
        ] {
            assert!(is_universes_beyond(name), "{name}");
        }
        // Reprinted there; the same card in Magic's own world, under its own
        // name or another; Dungeons & Dragons.
        for name in ["Lightning Bolt", "Forest", "City Pigeon", "Greymond, Avacyn's Stalwart", "Tiamat", "Xenk, Paladin Unbroken"] {
            assert!(!is_universes_beyond(name), "{name}");
        }
    }
}
