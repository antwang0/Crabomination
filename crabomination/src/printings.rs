//! Which sets each card is in, how rare it is there, and which formats it is
//! legal in. The catalog doesn't say: the two lists are Scryfall's, written
//! down by `scripts/printings.py`, and as old as [`as_of`].
//!
//! A card nobody printed (the catalog has some thousands of them) is in
//! neither, and in no format.

use std::sync::LazyLock;

use crate::decklist::fold_name;
use crate::format::Format;
use crate::fxhash::HashMap;

/// Where a card may be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Legality {
    Legal,
    /// One copy.
    Restricted,
    Banned,
    /// Not among the format's cards.
    Out,
}

impl Legality {
    /// Whether a deck may have it at all.
    pub fn is_allowed(self) -> bool {
        matches!(self, Self::Legal | Self::Restricted)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Mythic,
    /// Time Spiral's purple cards, and the like.
    Special,
}

impl Rarity {
    pub const ALL: [Rarity; 5] = [Rarity::Common, Rarity::Uncommon, Rarity::Rare, Rarity::Mythic, Rarity::Special];

    pub fn label(self) -> &'static str {
        match self {
            Rarity::Common => "Common",
            Rarity::Uncommon => "Uncommon",
            Rarity::Rare => "Rare",
            Rarity::Mythic => "Mythic",
            Rarity::Special => "Special",
        }
    }

    fn of(letter: u8) -> Option<Rarity> {
        Some(match letter.to_ascii_lowercase() {
            b'c' => Rarity::Common,
            b'u' => Rarity::Uncommon,
            b'r' => Rarity::Rare,
            b'm' => Rarity::Mythic,
            b's' => Rarity::Special,
            _ => return None,
        })
    }
}

/// A set some card is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Set {
    /// As decklists have it, in lower case: `mh2`.
    pub code: &'static str,
    pub name: &'static str,
    /// `2021-06-18`.
    pub released: &'static str,
    /// One to look for cards by, rather than promos, a list of reprints, or a
    /// set only a computer has.
    pub main: bool,
    /// It has boosters to draft, or to build a deck of ([`crate::boosters`]).
    pub drafted: bool,
}

/// What is known of one card.
#[derive(Debug, Clone, Copy)]
pub struct Printed {
    legal: &'static str,
    sets: &'static str,
}

impl Printed {
    /// The sets it is in, the first first, by code, and its rarity there.
    pub fn sets(self) -> impl Iterator<Item = (&'static str, Rarity)> {
        self.printings().map(|(code, rarity, _)| (code, rarity))
    }

    /// The same, and whether the set's boosters have it.
    pub(crate) fn printings(self) -> impl Iterator<Item = (&'static str, Rarity, bool)> {
        self.sets.split(' ').filter_map(|one| {
            let (code, rarity) = one.split_at_checked(one.len().checked_sub(1)?)?;
            let letter = rarity.as_bytes()[0];
            Some((code, Rarity::of(letter)?, letter.is_ascii_uppercase()))
        })
    }

    /// Whether it is legal in `format`, one that has a list of its cards.
    pub fn legality(self, format: Format) -> Option<Legality> {
        let place = match format {
            Format::Standard => 0,
            Format::Pioneer => 1,
            Format::Modern => 2,
            Format::Legacy => 3,
            Format::Vintage => 4,
            Format::Pauper => 5,
            Format::Commander => 6,
            Format::Brawl => 7,
            Format::Oathbreaker => 8,
            Format::PauperCommander => 9,
            _ => return None,
        };
        Some(match self.legal.as_bytes().get(place) {
            Some(b'l') => Legality::Legal,
            Some(b'r') => Legality::Restricted,
            Some(b'b') => Legality::Banned,
            _ => Legality::Out,
        })
    }
}

static CARDS: LazyLock<HashMap<String, Printed>> = LazyLock::new(|| {
    include_str!("printings/cards.txt")
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let (name, legal, sets) = (parts.next()?, parts.next()?, parts.next()?);
            Some((fold_name(name), Printed { legal, sets }))
        })
        .collect()
});

/// The first line is the day, the rest are sets.
const SETS_TEXT: &str = include_str!("printings/sets.txt");

static SETS: LazyLock<Vec<Set>> = LazyLock::new(|| {
    let read = |line: &'static str| {
        let mut parts = line.split('\t');
        let (code, released) = (parts.next()?, parts.next()?);
        let marks = parts.next()?;
        Some(Set { code, name: parts.next()?, released, main: marks.starts_with('+'), drafted: marks.ends_with('b') })
    };
    SETS_TEXT.lines().skip(1).filter_map(read).collect()
});

/// What is known of the card named `name`, by its front face or, of a split
/// card, both halves.
pub fn printed(name: &str) -> Option<Printed> {
    CARDS.get(&fold_name(name)).copied()
}

/// Every card, by its name as [`fold_name`] has it.
pub(crate) fn cards() -> impl Iterator<Item = (&'static str, Printed)> {
    CARDS.iter().map(|(name, card)| (name.as_str(), *card))
}

/// Whether the card named `name` is legal in `format`, if that has a list of
/// its cards: a card nobody printed isn't in any.
pub fn legality(name: &str, format: Format) -> Option<Legality> {
    Printed { legal: "", sets: "" }.legality(format)?;
    Some(printed(name).and_then(|card| card.legality(format)).unwrap_or(Legality::Out))
}

/// Every set, the oldest first.
pub fn sets() -> &'static [Set] {
    &SETS
}

/// The set with this code, in any case.
pub fn set(code: &str) -> Option<&'static Set> {
    SETS.iter().find(|set| set.code.eq_ignore_ascii_case(code))
}

/// The day the lists are of: `2026-12-23`.
pub fn as_of() -> &'static str {
    SETS_TEXT.lines().next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_know_their_sets_and_formats() {
        let bolt = printed("Lightning Bolt").unwrap();
        assert_eq!(bolt.sets().next(), Some(("lea", Rarity::Common)));
        assert!(bolt.sets().any(|one| one == ("2x2", Rarity::Uncommon)));
        for (name, format, how) in [
            ("Lightning Bolt", Format::Modern, Legality::Legal),
            ("Lightning Bolt", Format::Pioneer, Legality::Out),
            ("Black Lotus", Format::Modern, Legality::Out),
            ("Black Lotus", Format::Legacy, Legality::Banned),
            ("Black Lotus", Format::Vintage, Legality::Restricted),
            ("Black Lotus", Format::Commander, Legality::Banned),
            ("Gush", Format::Pauper, Legality::Banned),
            ("Fire // Ice", Format::Modern, Legality::Legal),
            // By its front face, with or without its accents.
            ("Brazen Borrower", Format::Pioneer, Legality::Legal),
            ("Jotun Grunt", Format::Modern, Legality::Legal),
            ("Jötun Grunt", Format::Modern, Legality::Legal),
            ("Fractal Apex-Mage (b145)", Format::Vintage, Legality::Out),
        ] {
            assert_eq!(legality(name, format), Some(how), "{name} in {}", format.label());
        }
        assert_eq!(legality("Black Lotus", Format::Freeform), None, "it has no list");
    }

    #[test]
    fn sets_have_names() {
        assert_eq!(set("MH2").map(|set| (set.name, set.main)), Some(("Modern Horizons 2", true)));
        assert_eq!(sets()[0].code, "lea");
        assert!(sets().windows(2).all(|two| two[0].released <= two[1].released));
        assert!(CARDS.values().flat_map(|card| card.sets()).all(|(code, _)| set(code).is_some()));
        assert!(as_of() > "2026-12");
    }
}
