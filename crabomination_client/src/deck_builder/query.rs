//! What is typed into the card search: words to find in a card's name, types
//! and rules text, and terms that ask for one thing about it, such as
//! `t:goblin` or `pow>=3`. The terms are those of Scryfall's search, as many
//! of them as a deck builder has a use for. [`EXAMPLES`] shows them.

use crabomination::decklist::fold_name;
use crabomination::format::Format;
use crabomination::mana::{Color, ColorSet};
use crabomination::printings::{self, Rarity};

use super::cards::{Card, Kind};

/// A search, and what it finds, for the player to learn it by.
pub(super) const EXAMPLES: [(&str, &str); 10] = [
    ("goblin haste", "Words, in the name, types or rules text"),
    ("\"draw a card\" -t:creature", "Those words in a row, and no creatures"),
    ("t:goblin pow>=3", "Goblins with power 3 or more. Also tou, loy, and pow>tou"),
    ("o:flying mv<=2", "\"Flying\" in the rules text, for 2 mana or less"),
    ("c:rg", "Red and green. c=rg has no other colors, c:m is multicolored, c:c colorless"),
    ("id:azorius", "Fits a Commander deck of those colors"),
    ("s:mh2 r:mythic", "A mythic of that set, by its code. r>=rare works too"),
    ("f:pauper t:instant", "Legal in that format"),
    ("is:commander id:g", "Can lead a deck. Also is:legendary, is:basic, is:land"),
    ("t:elf or t:druid", "Either of them"),
];

/// How a term compares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum How {
    /// `:`, which each term takes in its own way.
    Has,
    Is,
    IsNot,
    Less,
    More,
    AtMost,
    AtLeast,
}

impl How {
    /// The longest first.
    const ALL: [(&str, How); 7] = [
        ("<=", How::AtMost),
        (">=", How::AtLeast),
        ("!=", How::IsNot),
        ("<", How::Less),
        (">", How::More),
        ("=", How::Is),
        (":", How::Has),
    ];

    fn holds<T: PartialOrd>(self, a: T, b: T) -> bool {
        match self {
            How::Has | How::Is => a == b,
            How::IsNot => a != b,
            How::Less => a < b,
            How::More => a > b,
            How::AtMost => a <= b,
            How::AtLeast => a >= b,
        }
    }

    /// Of sets of colours, "less" being some of them.
    fn holds_colors(self, a: ColorSet, b: ColorSet) -> bool {
        match self {
            How::Is => a == b,
            How::IsNot => a != b,
            How::Less => a != b && a.is_subset_of(b),
            How::More => a != b && b.is_subset_of(a),
            How::AtMost => a.is_subset_of(b),
            How::Has | How::AtLeast => b.is_subset_of(a),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stat {
    Power,
    Toughness,
    Loyalty,
    Value,
}

impl Stat {
    fn named(name: &str) -> Option<Stat> {
        Some(match name {
            "pow" | "power" => Stat::Power,
            "tou" | "toughness" => Stat::Toughness,
            "loy" | "loyalty" => Stat::Loyalty,
            "mv" | "cmc" | "manavalue" => Stat::Value,
            _ => return None,
        })
    }

    /// `None` for a card that has no such thing.
    fn of(self, card: &Card) -> Option<i32> {
        match self {
            Stat::Power => card.size.map(|(power, _)| power),
            Stat::Toughness => card.size.map(|(_, toughness)| toughness),
            Stat::Loyalty => card.loyalty,
            Stat::Value => Some(card.value as i32),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Trait {
    Commander,
    Legendary,
    Basic,
    Land,
    Permanent,
    Spell,
}

#[derive(Clone, PartialEq, Debug)]
enum What {
    /// In the name, the types or the rules text.
    Words(String),
    Name(String),
    Type(String),
    Rules(String),
    Colors(How, ColorSet),
    /// So many colours.
    ManyColors(How, usize),
    Identity(How, ColorSet),
    Number(Stat, How, i32),
    /// One of its numbers against another.
    Numbers(Stat, How, Stat),
    Set(How, &'static str),
    Rarity(How, Rarity),
    Legal(Format),
    Is(Trait),
}

#[derive(Clone, PartialEq, Debug)]
struct Term {
    what: What,
    not: bool,
}

/// A search that has been read.
#[derive(Default, Debug)]
pub(super) struct Search {
    /// Any of these, all of whose terms hold.
    either: Vec<Vec<Term>>,
    /// The words that aren't part of a term, as typed: how close a card's name
    /// is to them says how high up it goes.
    pub(super) words: String,
    /// What is wrong with it, for whoever typed it.
    pub(super) problem: Option<String>,
}

impl Search {
    pub(super) fn read(typed: &str) -> Search {
        let mut query = Search::default();
        let mut all = Vec::new();
        for part in split(&fold_name(typed)) {
            if part == "or" && !all.is_empty() {
                query.either.push(std::mem::take(&mut all));
                continue;
            }
            // A minus on its own is still being typed.
            let (not, asked) = match part.strip_prefix('-') {
                Some("") => continue,
                Some(rest) => (true, rest),
                None => (false, part.as_str()),
            };
            match read_term(asked) {
                Ok(what) => {
                    if let (What::Words(words), false) = (&what, not) {
                        query.words.push_str(if query.words.is_empty() { "" } else { " " });
                        query.words.push_str(words);
                    }
                    all.push(Term { what, not });
                }
                Err(why) => query.problem = Some(why),
            }
        }
        // After an "or" there is still something to come.
        if !all.is_empty() || query.either.is_empty() {
            query.either.push(all);
        }
        query
    }

    /// Whether `card` is what it asks for.
    pub(super) fn finds(&self, card: &Card) -> bool {
        self.either.iter().any(|all| {
            // A set and a rarity are of one printing.
            let (together, alone): (Vec<_>, Vec<_>) =
                all.iter().partition(|term| !term.not && matches!(term.what, What::Set(..) | What::Rarity(..)));
            let printed = |set, rarity| together.iter().all(|term| term.what.is_of_printing(set, rarity));
            alone.iter().all(|term| term.what.is_of(card) != term.not)
                && (together.is_empty() || card.printings().any(|(set, rarity)| printed(set, rarity)))
        })
    }
}

impl What {
    fn is_of(&self, card: &Card) -> bool {
        match self {
            What::Words(words) => card.says(words),
            What::Name(name) => card.key.contains(name.as_str()),
            What::Type(kind) => card.types.contains(kind.as_str()),
            What::Rules(words) => card.rules.contains(words.as_str()),
            What::Colors(how, colors) => how.holds_colors(card.colors, *colors),
            What::ManyColors(how, n) => how.holds(card.colors.to_vec().len(), *n),
            // A deck of those colours can have it.
            What::Identity(How::Has, colors) => card.identity.is_subset_of(*colors),
            What::Identity(how, colors) => how.holds_colors(card.identity, *colors),
            What::Number(stat, how, n) => stat.of(card).is_some_and(|has| how.holds(has, *n)),
            What::Numbers(a, how, b) => a.of(card).zip(b.of(card)).is_some_and(|(a, b)| how.holds(a, b)),
            What::Legal(format) => printings::legality(card.name, *format).is_none_or(|l| l.is_allowed()),
            What::Is(what) => card.is_a(*what),
            What::Set(..) | What::Rarity(..) => card.printings().any(|(set, rarity)| self.is_of_printing(set, rarity)),
        }
    }

    fn is_of_printing(&self, set: &str, rarity: Rarity) -> bool {
        match self {
            What::Set(How::IsNot, code) => set != *code,
            What::Set(_, code) => set == *code,
            What::Rarity(how, asked) => how.holds(rarity, *asked),
            _ => false,
        }
    }
}

impl Card {
    fn is_a(&self, what: Trait) -> bool {
        match what {
            Trait::Commander => self.leads,
            Trait::Legendary => self.legendary,
            Trait::Basic => self.basic,
            Trait::Land => self.is(Kind::Land),
            // An adventure's creature is one.
            Trait::Permanent => Kind::ALL.into_iter().any(|kind| self.is(kind) && !SPELLS.contains(&kind)),
            Trait::Spell => SPELLS.into_iter().any(|kind| self.is(kind)),
        }
    }
}

/// What doesn't stay on the battlefield.
const SPELLS: [Kind; 2] = [Kind::Instant, Kind::Sorcery];

/// The parts of a search: those in quotes are one, with what stands before it.
fn split(typed: &str) -> Vec<String> {
    let (mut parts, mut part, mut quoted) = (Vec::new(), String::new(), false);
    for c in typed.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => parts.push(std::mem::take(&mut part)),
            c => part.push(c),
        }
    }
    parts.push(part);
    parts.retain(|part| !part.trim().is_empty());
    parts
}

fn read_term(asked: &str) -> Result<What, String> {
    let words = || Ok(What::Words(asked.to_string()));
    // The first sign there is, and of two that begin there the longer.
    let Some((at, sign, how)) = How::ALL
        .iter()
        .filter_map(|(sign, how)| Some((asked.find(sign)?, *sign, *how)))
        .min_by_key(|(at, sign, _)| (*at, std::cmp::Reverse(sign.len())))
    else {
        return words();
    };
    let (key, value) = (&asked[..at], asked[at + sign.len()..].trim());
    let bad = |what: &str| Err(format!("\"{value}\" isn't {what}"));
    // Still being typed, unless it is a card with a colon in its name.
    let unfinished = || Err(format!("{key}{sign} needs something after it"));
    match key {
        "name" | "n" if value.is_empty() => unfinished(),
        "name" | "n" => Ok(What::Name(value.into())),
        "t" | "type" if value.is_empty() => unfinished(),
        "t" | "type" => Ok(What::Type(value.into())),
        "o" | "oracle" | "text" if value.is_empty() => unfinished(),
        "o" | "oracle" | "text" => Ok(What::Rules(value.into())),
        "c" | "color" | "colors" | "id" | "identity" | "ci" if value.is_empty() => unfinished(),
        "c" | "color" | "colors" => match value {
            "m" | "multicolor" | "multi" => Ok(What::ManyColors(How::AtLeast, 2)),
            _ => match (value.parse(), colors(value)) {
                (Ok(n), _) => Ok(What::ManyColors(how, n)),
                // Every card has no colours and maybe more, which nobody asks.
                (_, Some(none)) if none.is_empty() && how == How::Has => Ok(What::Colors(How::Is, none)),
                (_, Some(colors)) => Ok(What::Colors(how, colors)),
                _ => bad("a color. Try c:rg, c:red or c:gruul"),
            },
        },
        "id" | "identity" | "ci" => match colors(value) {
            Some(colors) => Ok(What::Identity(how, colors)),
            None => bad("a color. Try id:rg, id:red or id:gruul"),
        },
        "s" | "set" | "e" | "edition" if value.is_empty() => unfinished(),
        "s" | "set" | "e" | "edition" => match printings::set(value).or_else(|| set_named(value)) {
            Some(set) => Ok(What::Set(how, set.code)),
            None => bad("a set. Choose one with Set, or give its code"),
        },
        "r" | "rarity" if value.is_empty() => unfinished(),
        "r" | "rarity" => {
            // By as much of its name as it takes.
            match Rarity::ALL.into_iter().find(|rarity| rarity.label().to_lowercase().starts_with(value)) {
                Some(rarity) => Ok(What::Rarity(how, rarity)),
                None => bad("a rarity"),
            }
        }
        "f" | "format" | "legal" if value.is_empty() => unfinished(),
        "f" | "format" | "legal" => match value {
            "standard" => Ok(What::Legal(Format::Standard)),
            "pioneer" => Ok(What::Legal(Format::Pioneer)),
            "modern" => Ok(What::Legal(Format::Modern)),
            "legacy" => Ok(What::Legal(Format::Legacy)),
            "vintage" => Ok(What::Legal(Format::Vintage)),
            "pauper" => Ok(What::Legal(Format::Pauper)),
            "commander" | "edh" => Ok(What::Legal(Format::Commander)),
            _ => bad("a format with a list of cards"),
        },
        "is" if value.is_empty() => unfinished(),
        "is" => match value {
            "commander" => Ok(What::Is(Trait::Commander)),
            "legendary" => Ok(What::Is(Trait::Legendary)),
            "basic" => Ok(What::Is(Trait::Basic)),
            "land" => Ok(What::Is(Trait::Land)),
            "permanent" => Ok(What::Is(Trait::Permanent)),
            "spell" => Ok(What::Is(Trait::Spell)),
            _ => bad("something is: knows. Try commander, legendary, basic, land, permanent or spell"),
        },
        _ => match Stat::named(key) {
            None => words(),
            Some(_) if value.is_empty() => unfinished(),
            Some(stat) => match (value.parse(), Stat::named(value)) {
                (Ok(n), _) => Ok(What::Number(stat, how, n)),
                (_, Some(other)) => Ok(What::Numbers(stat, how, other)),
                _ => bad("a number"),
            },
        },
    }
}

/// The newest set whose name has `words` in it, for those who don't know its
/// code.
fn set_named(words: &str) -> Option<&'static printings::Set> {
    let by = |is: fn(&str, &str) -> bool| {
        printings::sets().iter().rev().filter(|set| set.main).find(|set| is(&fold_name(set.name), words))
    };
    by(|name, words| name == words).or_else(|| by(|name, words| name.contains(words)))
}

/// Colours as `rg`, `red` or `gruul`.
fn colors(text: &str) -> Option<ColorSet> {
    let letters = match text {
        "colorless" | "c" => "",
        "white" => "w",
        "blue" => "u",
        "black" => "b",
        "red" => "r",
        "green" => "g",
        "azorius" => "wu",
        "dimir" => "ub",
        "rakdos" => "br",
        "gruul" => "rg",
        "selesnya" => "gw",
        "orzhov" | "silverquill" => "wb",
        "izzet" | "prismari" => "ur",
        "golgari" | "witherbloom" => "bg",
        "boros" | "lorehold" => "rw",
        "simic" | "quandrix" => "gu",
        "bant" => "gwu",
        "esper" => "wub",
        "grixis" => "ubr",
        "jund" => "brg",
        "naya" => "rgw",
        "abzan" => "wbg",
        "jeskai" => "urw",
        "sultai" => "bgu",
        "mardu" => "rwb",
        "temur" => "gur",
        letters => letters,
    };
    let mut colors = ColorSet::empty();
    for letter in letters.chars() {
        colors.insert(Color::ALL["wubrg".find(letter)?]);
    }
    Some(colors)
}

#[cfg(test)]
mod tests {
    use super::super::cards::{Cards, Filter};
    use super::*;

    fn some() -> Cards {
        Cards::named(&[
            "Atraxa, Praetors' Voice", "Circle of Protection: Red", "Counterspell", "Fury", "Goblin Guide",
            "Jace, the Mind Sculptor", "Lightning Bolt", "Lightning Helix", "Llanowar Elves", "Mountain", "Sol Ring",
            "Steam Vents", "Tarmogoyf", "Wall of Omens",
        ])
    }

    /// What each term finds, in the order of the cards' names.
    #[test]
    fn terms_ask_for_one_thing_each() {
        let cards = some();
        for (typed, found) in [
            ("t:goblin", vec!["Goblin Guide"]),
            ("t:creature pow>=3", vec!["Atraxa, Praetors' Voice", "Fury"]),
            ("pow<tou", vec!["Tarmogoyf", "Wall of Omens"]),
            ("tou=4", vec!["Atraxa, Praetors' Voice", "Wall of Omens"]),
            ("loy:3", vec!["Jace, the Mind Sculptor"]),
            ("mv<=1 -t:land c:c", vec!["Sol Ring"]),
            ("o:\"any target\"", vec!["Lightning Bolt", "Lightning Helix"]),
            ("\"any target\" -c:w", vec!["Lightning Bolt"]),
            ("c:m", vec!["Atraxa, Praetors' Voice", "Lightning Helix"]),
            ("c>=wr", vec!["Lightning Helix"]),
            ("c=4", vec!["Atraxa, Praetors' Voice"]),
            ("id:izzet -c:r -c:u", vec!["Mountain", "Sol Ring", "Steam Vents"]),
            ("id=izzet", vec!["Steam Vents"]),
            ("is:commander", vec!["Atraxa, Praetors' Voice"]),
            ("s:mh2 r:m", vec!["Fury"]),
            ("s:\"modern horizons 2\" -t:land", vec!["Counterspell", "Fury"]),
            ("f:pauper t:instant", vec!["Counterspell", "Lightning Bolt"]),
            ("t:wall or loyalty>2", vec!["Jace, the Mind Sculptor", "Wall of Omens"]),
            // A colon that isn't a term's.
            ("circle protection: red", vec!["Circle of Protection: Red"]),
            // Half typed, it narrows nothing down yet.
            ("t:goblin or", vec!["Goblin Guide"]),
            ("t:goblin -", vec!["Goblin Guide"]),
            ("t:goblin pow>", vec!["Goblin Guide"]),
        ] {
            let filter = Filter { text: typed.into(), ..Filter::default() };
            let mut names: Vec<_> = cards.find(&filter, |_| true).into_iter().map(|card| card.name).collect();
            names.sort();
            assert_eq!(names, found, "{typed}");
        }
    }

    #[test]
    fn a_set_and_a_rarity_are_of_the_same_printing() {
        let cards = some();
        let found = |typed: &str| Search::read(typed).finds(cards.get("Counterspell").unwrap());
        // Common once, but an uncommon in Alpha.
        assert!(found("s:lea r:uncommon") && found("r:common"));
        assert!(!found("s:lea r:common"));
        assert!(!found("-s:lea") && found("-s:mh3"));
    }

    #[test]
    fn it_says_what_it_does_not_understand() {
        for (typed, why) in [
            ("c:purple", "\"purple\" isn't a color. Try c:rg, c:red or c:gruul"),
            ("pow>big", "\"big\" isn't a number"),
            ("s:nowhere", "\"nowhere\" isn't a set. Choose one with Set, or give its code"),
            ("pow>", "pow> needs something after it"),
        ] {
            assert_eq!(Search::read(typed).problem.as_deref(), Some(why), "{typed}");
        }
        for (example, _) in EXAMPLES {
            let query = Search::read(example);
            assert_eq!(query.problem, None, "{example}");
        }
    }
}
