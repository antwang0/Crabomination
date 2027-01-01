//! Wizards' Commander Brackets: how strong a game a deck is for, from what is
//! in it. The rules are those of the update of December 14, 2026, which are
//! still a beta: `scripts/brackets.py` has the dates of the next ones, and
//! writes the lists.
//!
//! | | Game Changers | of them fast mana | two-card combos | extra turns | mass land denial |
//! |---|---|---|---|---|---|
//! | 1 Exhibition | none | none | no | one | no |
//! | 2 Battlecruiser | none | none | no | one | no |
//! | 3 Clash | 3 | none | no | one | no |
//! | 4 High-Power | 6 | 3 | yes | yes | no |
//! | 5 Unlimited | any | any | yes | yes | yes |
//!
//! A list can only say which brackets a deck is too strong for. What its
//! player means by it says the rest: 1 has the same rules as 2, and is for
//! decks that would rather have a theme than win; and one that keeps to the
//! rules of a bracket can still be too good for it.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// The highest there is: everything goes.
pub const HIGHEST: u8 = 5;

/// What Wizards calls bracket `n`.
pub fn name(n: u8) -> &'static str {
    match n {
        0 | 1 => "Exhibition",
        2 => "Battlecruiser",
        3 => "Clash",
        4 => "High-Power",
        _ => "Unlimited",
    }
}

/// What a deck in bracket `n` may have, in words.
pub fn allows(n: u8) -> &'static str {
    match n {
        0..=2 => "no Game Changers, two-card combos, or mass land denial",
        3 => "up to three Game Changers, none of them fast mana, and no two-card combos or mass land denial",
        4 => "up to six Game Changers, three of them fast mana, and no mass land denial",
        _ => "anything goes",
    }
}

/// What a deck has that the lower brackets don't.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// So many of them are Permanent Fast Mana.
    GameChangers { fast: usize },
    Combos,
    ExtraTurns,
    LandDenial,
}

/// One reason a deck isn't for a lower bracket.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reason {
    pub kind: Kind,
    /// The lowest bracket it is for.
    pub bracket: u8,
    /// All there are, by name; a combo is "A + B".
    pub cards: Vec<String>,
}

impl Reason {
    /// "4 Game Changers", without saying which.
    pub fn summary(&self) -> String {
        let n = self.cards.len();
        match self.kind {
            Kind::GameChangers { fast } => {
                let changers = if n == 1 { "1 Game Changer".into() } else { format!("{n} Game Changers") };
                match fast {
                    0 => changers,
                    _ if fast == n => format!("{changers} with fast mana"),
                    _ => format!("{changers}, {fast} with fast mana"),
                }
            }
            Kind::Combos if n == 1 => "a two-card combo".into(),
            Kind::Combos => format!("{n} two-card combos"),
            Kind::ExtraTurns => format!("{n} cards for extra turns"),
            Kind::LandDenial => "mass land denial".into(),
        }
    }

    /// [`Self::summary`], and which cards they are: at most so many of them.
    pub fn naming(&self, most: usize) -> String {
        let (named, rest) = self.cards.split_at(self.cards.len().min(most));
        let more = if rest.is_empty() { String::new() } else { format!(", and {} more", rest.len()) };
        format!("{}: {}{more}", self.summary(), named.join(", "))
    }
}

/// The lowest bracket a deck is for, from 2 up, and why it isn't for a lower
/// one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Verdict {
    pub bracket: u8,
    /// The heaviest first. One can be there that would leave it in a lower
    /// bracket than the others do.
    pub reasons: Vec<Reason>,
}

impl Verdict {
    /// Why a table for decks up to bracket `max` doesn't take it, if it
    /// doesn't.
    pub fn too_high(&self, max: u8) -> Option<String> {
        let why: Vec<_> = self.reasons.iter().filter(|r| r.bracket > max).map(|r| r.naming(3)).collect();
        (self.bracket > max).then(|| {
            format!(
                "this table is for decks up to bracket {max}, and yours is a {}: {}",
                self.bracket,
                crate::format::error_summary(&why, 2)
            )
        })
    }
}

/// What the lists have a card down as.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Listed {
    GameChanger,
    /// A Game Changer too.
    FastMana,
    ExtraTurn,
    LandDenial,
}

struct Lists {
    cards: HashMap<&'static str, Listed>,
    /// What each card of a two-card combo makes one with.
    combos: HashMap<&'static str, Vec<&'static str>>,
}

static LISTS: LazyLock<Lists> = LazyLock::new(|| {
    let pairs = |list: &'static str| list.lines().filter_map(|line| line.split_once('\t'));
    let cards = pairs(include_str!("bracket/cards.txt")).map(|(kind, card)| {
        let kind = match kind {
            "fast" => Listed::FastMana,
            "changer" => Listed::GameChanger,
            "turn" => Listed::ExtraTurn,
            _ => Listed::LandDenial,
        };
        (card, kind)
    });
    let mut combos: HashMap<_, Vec<_>> = HashMap::new();
    for (a, b) in pairs(include_str!("bracket/combos.txt")) {
        combos.entry(a).or_default().push(b);
        combos.entry(b).or_default().push(a);
    }
    Lists { cards: cards.collect(), combos }
});

/// Whether the card is a Game Changer.
pub(crate) fn is_changer(name: &str) -> bool {
    LISTS.cards.get(name).is_some_and(|kind| matches!(kind, Listed::GameChanger | Listed::FastMana))
}

/// Every Game Changer.
pub(crate) fn changers() -> impl Iterator<Item = &'static str> {
    LISTS.cards.keys().copied().filter(|name| is_changer(name))
}

/// What the card makes a two-card combo with.
pub(crate) fn makes_combos_with(name: &str) -> &'static [&'static str] {
    LISTS.combos.get(name).map_or(&[], Vec::as_slice)
}

/// The bracket of a deck with the cards of these `names`, its commanders among
/// them.
pub fn check<'a>(names: impl IntoIterator<Item = &'a str>) -> Verdict {
    let lists = &*LISTS;
    let mut deck: Vec<&str> = names.into_iter().collect();
    deck.sort_unstable();
    deck.dedup();
    let all = |as_one_of: &[Listed]| -> Vec<String> {
        let is_one = |card: &&&str| lists.cards.get(**card).is_some_and(|kind| as_one_of.contains(kind));
        deck.iter().filter(is_one).map(|card| card.to_string()).collect()
    };
    let mut reasons = Vec::new();
    let mut reason = |kind, bracket, cards: Vec<String>| {
        if bracket > 2 && !cards.is_empty() {
            reasons.push(Reason { kind, bracket, cards });
        }
    };
    reason(Kind::LandDenial, 5, all(&[Listed::LandDenial]));
    let fast = all(&[Listed::FastMana]).len();
    let changers = all(&[Listed::GameChanger, Listed::FastMana]);
    let bracket = match (changers.len(), fast) {
        (0, _) => 2,
        (1..=3, 0) => 3,
        (1..=6, 0..=3) => 4,
        _ => 5,
    };
    reason(Kind::GameChangers { fast }, bracket, changers);
    let has: HashSet<&str> = deck.iter().copied().collect();
    let combos = deck.iter().flat_map(|card| {
        let with = lists.combos.get(card).into_iter().flatten();
        with.filter(|with| *card < **with && has.contains(**with)).map(move |with| format!("{card} + {with}"))
    });
    reason(Kind::Combos, 4, combos.collect());
    let turns = all(&[Listed::ExtraTurn]);
    reason(Kind::ExtraTurns, if turns.len() > 1 { 4 } else { 2 }, turns);
    reasons.sort_by_key(|r| std::cmp::Reverse(r.bracket));
    Verdict { bracket: reasons.first().map_or(2, |r| r.bracket), reasons }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table at the top, one row at a time.
    #[test]
    fn a_deck_is_in_the_lowest_bracket_whose_rules_it_keeps_to() {
        let changers = ["Rhystic Study", "Cyclonic Rift", "Smothering Tithe", "Demonic Tutor", "The One Ring", "Farewell"];
        let fast = ["Chrome Mox", "Mana Vault", "Ancient Tomb", "Mox Diamond"];
        let of = |names: &[&str]| check(names.iter().copied());
        assert_eq!(of(&["Forest", "Sol Ring", "Llanowar Elves"]), Verdict { bracket: 2, reasons: vec![] });
        for (n, bracket) in [(1, 3), (3, 3), (4, 4), (6, 4)] {
            let deck = of(&changers[..n]);
            assert_eq!((deck.bracket, deck.reasons.len(), deck.reasons[0].cards.len()), (bracket, 1, n));
        }
        assert_eq!(of(&[&changers[..], &fast[..1]].concat()).bracket, 5, "a seventh");
        // Of them three may have fast mana, and none in Clash.
        for (n, bracket) in [(1, 4), (3, 4), (4, 5)] {
            assert_eq!(of(&fast[..n]).bracket, bracket, "{n} with fast mana");
        }
        assert_eq!(of(&["Armageddon", "Forest"]).bracket, 5);
        assert_eq!(of(&["Time Warp"]).bracket, 2, "one is fine");
        assert_eq!(of(&["Time Warp", "Temporal Mastery"]).bracket, 4);
        // Four copies of a card are still one.
        assert_eq!(of(&["Time Warp", "Time Warp"]).bracket, 2);
    }

    #[test]
    fn a_two_card_combo_is_one_with_both_cards() {
        let half = check(["Sanguine Bond", "Swamp"]);
        assert_eq!(half.bracket, 2);
        let both = check(["Sanguine Bond", "Swamp", "Exquisite Blood"]);
        assert_eq!(both.bracket, 4);
        assert_eq!(both.reasons, [Reason {
            kind: Kind::Combos,
            bracket: 4,
            cards: vec!["Exquisite Blood + Sanguine Bond".into()],
        }]);
        assert_eq!(both.reasons[0].summary(), "a two-card combo");
    }

    /// However much there is, it is a line for each kind.
    #[test]
    fn a_reason_is_one_line() {
        let of = |names: &[&str]| check(names.iter().copied()).reasons.iter().map(|r| r.naming(2)).collect::<Vec<_>>();
        assert_eq!(of(&["Mana Vault"]), ["1 Game Changer with fast mana: Mana Vault"]);
        assert_eq!(of(&["Mana Vault", "Ruination", "Gamble", "Cyclonic Rift"]), [
            "mass land denial: Ruination",
            "3 Game Changers, 1 with fast mana: Cyclonic Rift, Gamble, and 1 more",
        ]);
        let vampires = ["Exquisite Blood", "Sanguine Bond", "Vito, Thorn of the Dusk Rose", "Enduring Tenacity"];
        assert_eq!(of(&vampires), [
            "3 two-card combos: Enduring Tenacity + Exquisite Blood, Exquisite Blood + Sanguine Bond, and 1 more",
        ]);
    }

    /// Every list is there, and the cards are called what the game calls them.
    #[test]
    fn the_lists_name_the_games_cards() {
        let lists = &*LISTS;
        let count = |kind| lists.cards.values().filter(|k| **k == kind).count();
        assert_eq!(count(Listed::FastMana), 12);
        assert!(count(Listed::GameChanger) >= 47 && count(Listed::LandDenial) > 50 && count(Listed::ExtraTurn) > 30);
        let known = |name: &&&str| crate::card_registry::lookup_arc_by_name(name).is_some();
        assert!(lists.cards.keys().filter(known).count() > 60);
        assert!(lists.combos.keys().filter(known).count() > 100);
    }
}
