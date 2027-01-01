//! The deck being built: its cards, the list they are saved as, and what can
//! be said of them.

use std::sync::Arc;

use crabomination::card::CardDefinition;
use crabomination::cube::CardFactory;
use crabomination::decklist::{CommanderList, UnknownCard, parse_decklist};
use crabomination::format::{self, CommanderKind};
use crabomination::mana::{Color, ColorSet};

use super::cards::{Card, Cards, Kind, VALUES};
use crate::deck_import::rules;
use crate::menu::MatchFormat;

/// A part of the deck.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(super) enum Part {
    Commander,
    Main,
    Side,
    /// CR 718.2. Kept for the lists that have one; there is nothing to do
    /// with it here.
    Attractions,
}

/// Cards and how many of each, in the order they came.
type Pile = Vec<(&'static str, u32)>;

#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Deck {
    commanders: Pile,
    main: Pile,
    side: Pile,
    attractions: Pile,
    /// The lines that name no card there is, as they were.
    pub(super) unknown: Vec<UnknownCard>,
}

fn pile(cards: &[CardFactory]) -> Pile {
    let mut pile = Pile::new();
    for make in cards {
        put(&mut pile, make().name, 1);
    }
    pile
}

fn put(pile: &mut Pile, name: &'static str, n: u32) {
    match pile.iter_mut().find(|(had, _)| *had == name) {
        Some((_, count)) => *count += n,
        None => pile.push((name, n)),
    }
}

fn count(pile: &Pile) -> usize {
    pile.iter().map(|(_, n)| *n as usize).sum()
}

const BASICS: [(Color, &str); 5] = [
    (Color::White, "Plains"),
    (Color::Blue, "Island"),
    (Color::Black, "Swamp"),
    (Color::Red, "Mountain"),
    (Color::Green, "Forest"),
];
/// The basic land of a deck with no colours.
const COLORLESS_BASIC: &str = "Wastes";

pub(super) fn basic(color: Color) -> &'static str {
    BASICS[color as usize].1
}

/// CR 100.4a: a constructed deck's sideboard has no more than these. A
/// limited one's is the rest of its pool (CR 100.4b).
pub(super) const SIDEBOARD: usize = 15;

pub(super) fn is_basic(name: &str) -> bool {
    BASICS.iter().any(|(_, basic)| *basic == name) || name == COLORLESS_BASIC
}

impl Deck {
    /// Nothing yet, and a pool of cards to build it from. Basics are free.
    pub(super) fn from_pool(pool: &[CardFactory]) -> Deck {
        let mut side = pile(pool);
        side.retain(|(name, _)| !is_basic(name));
        Deck { side, ..Deck::default() }
    }

    /// One built around a card.
    pub(super) fn made(made: &crabomination::deck_around::Made) -> Deck {
        Deck { commanders: pile(&made.commanders), main: pile(&made.main), ..Deck::default() }
    }

    /// The deck and sideboard of a match.
    pub(super) fn of_match(deck: &crabomination::series::Deck) -> Deck {
        let pile = |cards: &[Arc<CardDefinition>]| {
            let mut pile = Pile::new();
            cards.iter().for_each(|card| put(&mut pile, card.name, 1));
            pile
        };
        Deck { main: pile(&deck.main), side: pile(&deck.side), ..Deck::default() }
    }

    /// Whether it is being built from a pool of cards, which is in it and in
    /// its sideboard.
    pub(super) fn has_pool(&self, format: MatchFormat) -> bool {
        is_limited(format) && self.side_size() > SIDEBOARD
    }

    /// The names of the cards of it and its sideboard, in order. `basics`
    /// too, where they aren't there for the taking.
    pub(super) fn pool(&self, basics: bool) -> Vec<&'static str> {
        let all = self.commanders.iter().chain(&self.main).chain(&self.side);
        let mut names: Vec<_> = all.map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        names.retain(|name| basics || !is_basic(name));
        names
    }

    /// All the cards it is built from, basic lands aside.
    pub(super) fn all_makes(&self, cards: &Cards) -> Vec<CardFactory> {
        let parts = [Part::Commander, Part::Main, Part::Side].map(|part| self.makes(part, cards));
        let mut all = parts.concat();
        all.retain(|make| !is_basic(make().name));
        all
    }

    /// Have these to lead it and for its main deck, of the pool it is built from.
    pub(super) fn rebuild_pod(&mut self, made: &CommanderList) {
        for name in std::mem::take(&mut self.commanders).into_iter().flat_map(|(name, n)| std::iter::repeat_n(name, n as usize)) {
            self.add(Part::Side, name);
        }
        self.rebuild(&made.main, true);
        for make in &made.commanders {
            self.remove(Part::Side, make().name);
        }
        self.commanders = pile(&made.commanders);
    }

    /// The cards of a part, to make.
    pub(super) fn makes(&self, part: Part, cards: &Cards) -> Vec<CardFactory> {
        let known = self.pile(part).iter().filter_map(|(name, n)| Some((cards.get(name)?.make, *n as usize)));
        known.flat_map(|(make, n)| std::iter::repeat_n(make, n)).collect()
    }

    /// Have these for a main deck. If they are from its pool, the rest of
    /// that is its sideboard.
    pub(super) fn rebuild(&mut self, main: &[CardFactory], pooled: bool) {
        if pooled {
            for (name, n) in std::mem::take(&mut self.main) {
                put(&mut self.side, name, n);
            }
            self.side.retain(|(name, _)| !is_basic(name));
            for make in main {
                self.remove(Part::Side, make().name);
            }
        }
        self.main = pile(main);
    }

    /// One card of the main deck for another, by way of the pool if it has
    /// one.
    pub(super) fn trade(&mut self, out: &'static str, into: &'static str, pooled: bool) {
        if self.remove(Part::Main, out) {
            self.add(Part::Main, into);
            if pooled {
                self.remove(Part::Side, into);
                self.add(Part::Side, out);
            }
        }
    }

    pub(super) fn read(list: &str) -> Deck {
        let mut parsed = parse_decklist(list);
        // The ways a list can have a commander, a sideboard of just them
        // among those, are the importer's to know.
        if let Ok(read) = parsed.commander_list() {
            (parsed.commanders, parsed.main) = (read.commanders, read.main);
            parsed.sideboard.clear();
        } else if !parsed.commanders.is_empty() && parsed.sideboard_is_implicit {
            parsed.main.append(&mut parsed.sideboard);
        }
        Deck {
            commanders: pile(&parsed.commanders),
            main: pile(&parsed.main),
            side: pile(&parsed.sideboard),
            attractions: pile(&parsed.attractions),
            unknown: parsed.unknown,
        }
    }

    /// The list as Arena, Moxfield and [`Deck::read`] take it.
    pub(super) fn list(&self) -> String {
        let mut out = String::new();
        let mut section = |title: &str, lines: &mut dyn Iterator<Item = (u32, &str)>| {
            let mut lines = lines.peekable();
            if lines.peek().is_none() {
                return;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(title);
            for (n, name) in lines {
                // A line counts to 99, and a deck can have more of a basic.
                let mut left = n;
                while left > 0 {
                    let some = left.min(99);
                    out.push_str(&format!("\n{some} {name}"));
                    left -= some;
                }
            }
            out.push('\n');
        };
        section("Commander", &mut self.commanders.iter().map(|(c, n)| (*n, *c)));
        section(
            "Deck",
            &mut self
                .main
                .iter()
                .chain(&self.attractions)
                .map(|(c, n)| (*n, *c))
                .chain(self.unknown.iter().map(|u| (u.count, u.name.as_str()))),
        );
        section("Sideboard", &mut self.side.iter().map(|(c, n)| (*n, *c)));
        out
    }

    fn pile_mut(&mut self, part: Part) -> &mut Pile {
        match part {
            Part::Commander => &mut self.commanders,
            Part::Main => &mut self.main,
            Part::Side => &mut self.side,
            Part::Attractions => &mut self.attractions,
        }
    }

    pub(super) fn pile(&self, part: Part) -> &Pile {
        match part {
            Part::Commander => &self.commanders,
            Part::Main => &self.main,
            Part::Side => &self.side,
            Part::Attractions => &self.attractions,
        }
    }

    /// What its commanders and its main deck are called.
    pub(super) fn names(&self) -> impl Iterator<Item = &'static str> {
        self.commanders.iter().chain(&self.main).map(|(name, _)| *name)
    }

    pub(super) fn is_empty(&self) -> bool {
        *self == Deck::default()
    }

    /// The same cards, whatever order they went in.
    pub(super) fn is_as(&self, other: &Deck) -> bool {
        let sorted = |pile: &Pile| {
            let mut pile = pile.clone();
            pile.sort_unstable();
            pile
        };
        let parts = [Part::Commander, Part::Main, Part::Side, Part::Attractions];
        parts.into_iter().all(|p| sorted(self.pile(p)) == sorted(other.pile(p))) && self.unknown == other.unknown
    }

    /// The deck itself, commanders and all, as its format counts it.
    pub(super) fn size(&self) -> usize {
        count(&self.main) + count(&self.commanders)
    }

    pub(super) fn side_size(&self) -> usize {
        count(&self.side)
    }

    /// How many of a card there are in a part.
    pub(super) fn copies(&self, part: Part, name: &str) -> u32 {
        self.pile(part).iter().find(|(had, _)| *had == name).map_or(0, |(_, n)| *n)
    }

    pub(super) fn copies_in_all(&self, name: &str) -> u32 {
        [Part::Commander, Part::Main, Part::Side].map(|p| self.copies(p, name)).iter().sum()
    }

    pub(super) fn add(&mut self, part: Part, name: &'static str) {
        put(self.pile_mut(part), name, 1);
    }

    /// Take one out. False if there is none.
    pub(super) fn remove(&mut self, part: Part, name: &str) -> bool {
        let pile = self.pile_mut(part);
        let Some(i) = pile.iter().position(|(had, _)| *had == name) else { return false };
        pile[i].1 -= 1;
        if pile[i].1 == 0 {
            pile.remove(i);
        }
        true
    }

    /// Put it in charge: beside the commander there is if the two can pair,
    /// and otherwise in its place. The one it replaces, and a copy of it in
    /// the deck, are gone; where there is a pool (`pooled`) that is where the one
    /// comes from, and the other goes.
    pub(super) fn lead_with(&mut self, card: &Card, cards: &Cards, kind: CommanderKind, pooled: bool) {
        if self.copies(Part::Commander, card.name) > 0 {
            return;
        }
        let pairs = match self.commanders.as_slice() {
            [(one, _)] => cards.get(one).is_some_and(|one| super::cards::may_partner(one, card, kind)),
            _ => false,
        };
        if pooled && !self.remove(Part::Side, card.name) && !self.remove(Part::Main, card.name) {
            return;
        }
        if !pairs {
            for (name, n) in std::mem::take(&mut self.commanders) {
                if pooled {
                    put(&mut self.side, name, n);
                }
            }
        }
        self.commanders.push((card.name, 1));
        while !pooled && self.remove(Part::Main, card.name) {}
    }

    /// CR 903.4: the colours a Commander deck may have, once it has someone
    /// to say. One who chooses a color has that of the cards (CR 903.4b), and
    /// may have any of them as long as those don't say.
    pub(super) fn identity(&self, cards: &Cards) -> Option<ColorSet> {
        let leaders: Vec<&Card> = self.commanders.iter().filter_map(|(name, _)| cards.get(name)).collect();
        if leaders.is_empty() {
            return None;
        }
        let printed = leaders.iter().fold(ColorSet::empty(), |all, c| all.union(c.identity));
        if !leaders.iter().any(|leader| leader.chooses) {
            return Some(printed);
        }
        let wanted = self.main.iter().filter_map(|(name, _)| cards.get(name));
        let wanted = wanted.fold(ColorSet::empty(), |all, c| all.union(c.identity));
        let chosen = Color::ALL.into_iter().filter(|c| wanted.contains(*c) && !printed.contains(*c)).count();
        Some(if chosen == 1 { printed.union(wanted) } else { Color::ALL.into_iter().collect() })
    }

    /// The colors of its spells.
    pub(super) fn colors(&self, cards: &Cards) -> ColorSet {
        let spells = self.main.iter().filter_map(|(name, _)| cards.get(name)).filter(|card| !card.is(Kind::Land));
        spells.fold(ColorSet::empty(), |all, card| all.union(card.identity))
    }

    /// Give it the basic lands it wants: enough for the usual share of lands,
    /// or as many as there is room for, split between the colours by how much
    /// mana of each its spells ask for.
    pub(super) fn suggest_lands(&mut self, cards: &Cards, format: MatchFormat) {
        let (size, lands) = usual(format);
        self.main.retain(|(name, _)| !is_basic(name));
        let has: usize = self
            .main
            .iter()
            .filter(|(name, _)| cards.get(name).is_some_and(|c| c.is(Kind::Land)))
            .map(|(_, n)| *n as usize)
            .sum();
        let spells = self.size() - has;
        let wants = lands.min(size.saturating_sub(spells)).saturating_sub(has) as u32;
        let mut asks = self.stats(cards).pips;
        if let Some(identity) = self.identity(cards).filter(|_| format.is_commander()) {
            // Its colours may be all there is to go by yet, if it has any.
            let chooses = self.commanders.iter().any(|(name, _)| cards.get(name).is_some_and(|c| c.chooses));
            for c in Color::ALL {
                asks[c as usize] *= u32::from(identity.contains(c));
                asks[c as usize] = asks[c as usize].max(u32::from(identity.contains(c) && !chooses));
            }
        }
        let all: u32 = asks.iter().sum();
        if all == 0 {
            if wants > 0 && self.size() > 0 {
                self.main.push((COLORLESS_BASIC, wants));
            }
            return;
        }
        // The largest remainders get what rounding down leaves over.
        let mut split = asks.map(|n| (n * wants / all, n * wants % all));
        let left = wants - split.iter().map(|(n, _)| n).sum::<u32>();
        for _ in 0..left {
            let most = (0..5).max_by_key(|i| (split[*i].1, std::cmp::Reverse(*i))).unwrap_or(0);
            split[most].0 += 1;
            split[most].1 = 0;
        }
        for (c, name) in BASICS {
            if split[c as usize].0 > 0 {
                self.main.push((name, split[c as usize].0));
            }
        }
    }

    pub(super) fn stats(&self, cards: &Cards) -> Stats {
        let mut stats = Stats::default();
        for (name, n) in self.commanders.iter().chain(&self.main) {
            let Some(card) = cards.get(name) else { continue };
            if card.is(Kind::Land) {
                stats.lands += n;
                continue;
            }
            stats.spells += n;
            stats.value += card.value * n;
            stats.curve[card.bucket()] += n;
            for (all, pips) in stats.pips.iter_mut().zip(card.pips) {
                *all += pips * n;
            }
        }
        stats
    }

    /// What `format` has against it, by the rules that importing it goes by.
    pub(super) fn ruling(&self, format: MatchFormat) -> Ruling {
        let mut ruling = Ruling::default();
        let mut known = self.clone();
        if !known.unknown.is_empty() {
            let lines = crate::ui_kit::count(known.unknown.len(), "line");
            ruling.wrong.push(format!("{lines} of the list can't be found."));
            known.unknown.clear();
        }
        let (size, whole) = (self.size(), usual(format).0);
        let to_go = whole.saturating_sub(size);
        let cards = crate::ui_kit::count(to_go, "card");
        if format.is_commander() && self.commanders.is_empty() {
            let leader = match format {
                MatchFormat::Commander(CommanderKind::Oathbreaker) => "a planeswalker to lead it",
                _ => "a commander",
            };
            ruling.missing = Some(match to_go {
                0 => format!("It needs {leader}."),
                _ => format!("{cards} to go, {leader} among them."),
            });
            return ruling;
        }
        let parsed = parse_decklist(&known.list());
        let defs = |cards: &[CardFactory]| cards.iter().map(|make| make()).collect::<Vec<_>>();
        let mut wrong: Vec<String> = match format {
            MatchFormat::Commander(kind) => parsed.command_list(kind).err().unwrap_or_default(),
            _ => {
                let mut deck = format::Deck { main: defs(&parsed.main), ..Default::default() };
                // What a limited deck leaves out is all of its pool.
                if format.is_constructed() {
                    deck.sideboard = defs(&parsed.sideboard);
                }
                let against = format::validate_full_deck(&deck, rules(format)).err().unwrap_or_default();
                against.iter().map(ToString::to_string).collect()
            }
        };
        // Being short isn't wrong yet.
        let short = format::DeckError::TooFewCards { found: size as u32, minimum: whole as u32 }.to_string();
        if let Some(i) = wrong.iter().position(|why| *why == short) {
            wrong.remove(i);
            ruling.missing = Some(format!("{cards} to go."));
        }
        ruling.wrong.append(&mut wrong);
        ruling
    }

    /// The deck in an order to draw it in.
    pub(super) fn shuffled(&self) -> Vec<&'static str> {
        use rand::seq::SliceRandom;
        let mut library: Vec<&'static str> =
            self.main.iter().flat_map(|(name, n)| std::iter::repeat_n(*name, *n as usize)).collect();
        library.shuffle(&mut rand::rng());
        library
    }
}

/// Whether decks of it are built from a pool of cards, with as many copies of one
/// as there are.
pub(super) fn is_limited(format: MatchFormat) -> bool {
    matches!(rules(format), format::Format::Draft | format::Format::CommanderDraft)
}

/// How many cards a format's decks have, and how many of them are lands.
pub(super) fn usual(format: MatchFormat) -> (usize, usize) {
    match format {
        MatchFormat::Constructed(_) => (60, 24),
        MatchFormat::Commander(CommanderKind::Brawl) => (60, 25),
        MatchFormat::Commander(CommanderKind::Oathbreaker) => (60, 23),
        MatchFormat::Commander(CommanderKind::Draft) => (60, 24),
        MatchFormat::Commander(_) => (100, 37),
        _ => (40, 17),
    }
}

/// How a deck stands with a format.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Ruling {
    pub(super) wrong: Vec<String>,
    /// What there is still to do.
    pub(super) missing: Option<String>,
}

impl Ruling {
    pub(super) fn is_ready(&self) -> bool {
        *self == Ruling::default()
    }
}

/// The numbers about a deck.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) struct Stats {
    pub(super) lands: u32,
    pub(super) spells: u32,
    /// Of the spells together.
    value: u32,
    /// How many spells of each mana value.
    pub(super) curve: [u32; VALUES],
    /// How much mana of each colour they cost.
    pub(super) pips: [u32; 5],
}

impl Stats {
    pub(super) fn average_value(&self) -> f32 {
        if self.spells == 0 { 0.0 } else { self.value as f32 / self.spells as f32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BURN: &str = "Deck\n20 Mountain\n4 Lightning Bolt\n4 Lava Spike\n4 Goblin Guide\n\nSideboard\n2 Abrade\n";

    fn has(deck: &Deck, name: &str) -> u32 {
        deck.copies(Part::Main, name)
    }

    /// Opening a deck and saving it gives the same list, what isn't in the
    /// catalog included.
    #[test]
    fn a_list_is_read_and_written_back() {
        assert_eq!(Deck::read(BURN).list(), BURN);
        let pod = "Commander\n1 Tymna the Weaver\n1 Thrasios, Triton Hero\n\nDeck\n120 Forest\n3 Madeup Card\n";
        let deck = Deck::read(&pod.replace("120 Forest", "99 Forest\n21 Forest"));
        assert_eq!((deck.copies(Part::Commander, "Tymna the Weaver"), has(&deck, "Forest")), (1, 120));
        assert_eq!(deck.unknown.len(), 1);
        assert!(Deck::read(&deck.list()).is_as(&deck), "{}", deck.list());
        assert_eq!(Deck::default().list(), "");
    }

    #[test]
    fn cards_go_in_and_come_out() {
        let mut deck = Deck::read(BURN);
        deck.add(Part::Main, "Abrade");
        assert_eq!((has(&deck, "Abrade"), deck.copies_in_all("Abrade"), deck.size()), (1, 3, 33));
        assert!(deck.remove(Part::Main, "Abrade") && !deck.remove(Part::Main, "Abrade"));
        let mut other = Deck::read(BURN);
        other.remove(Part::Main, "Mountain");
        assert!(!other.is_as(&deck));
        other.add(Part::Main, "Mountain");
        assert!(other.is_as(&deck));
    }

    /// A second commander stands beside the first only if they can pair.
    #[test]
    fn a_new_commander_pairs_or_takes_over() {
        let cards = Cards::named(&["Thrasios, Triton Hero", "Tymna the Weaver", "Krenko, Mob Boss"]);
        let mut deck = Deck::read("1 Thrasios, Triton Hero\n");
        let lead = |deck: &mut Deck, name: &str| {
            deck.lead_with(cards.get(name).unwrap(), &cards, CommanderKind::Commander, false);
            deck.pile(Part::Commander).iter().map(|(c, _)| *c).collect::<Vec<_>>()
        };
        assert_eq!(lead(&mut deck, "Tymna the Weaver"), ["Tymna the Weaver"]);
        assert_eq!(lead(&mut deck, "Thrasios, Triton Hero"), ["Tymna the Weaver", "Thrasios, Triton Hero"]);
        assert_eq!(has(&deck, "Thrasios, Triton Hero"), 0, "not also in the 99");
        assert_eq!(deck.identity(&cards).unwrap().to_vec().len(), 4);
        assert_eq!(lead(&mut deck, "Krenko, Mob Boss"), ["Krenko, Mob Boss"]);
    }

    #[test]
    fn lands_fill_the_room_there_is_by_color() {
        let cards = &Cards::named(&[
            "Counterspell", "Forest", "Island", "Krenko, Mob Boss", "Lightning Bolt", "Mountain", "Shock", "Sol Ring",
            "Steam Vents",
        ]);
        let mut deck = Deck::read("30 Lightning Bolt\n6 Counterspell\n3 Forest\n");
        deck.suggest_lands(cards, MatchFormat::default());
        // 30 red to 12 blue, of 24.
        assert_eq!((has(&deck, "Mountain"), has(&deck, "Island"), has(&deck, "Forest")), (17, 7, 0));
        assert_eq!(deck.size(), 60);
        // Lands of its own come off that, and a full deck has no room.
        deck.main.push(("Steam Vents", 4));
        deck.suggest_lands(cards, MatchFormat::default());
        assert_eq!(deck.stats(cards).lands, 24);
        deck.main.push(("Shock", 60));
        deck.suggest_lands(cards, MatchFormat::default());
        assert_eq!(has(&deck, "Mountain"), 0);

        let mut deck = Deck::default();
        deck.lead_with(cards.get("Krenko, Mob Boss").unwrap(), cards, CommanderKind::Commander, false);
        deck.add(Part::Main, "Counterspell");
        deck.suggest_lands(cards, MatchFormat::COMMANDER);
        assert_eq!((has(&deck, "Mountain"), has(&deck, "Island")), (37, 0), "only its commander's colors");

        let mut deck = Deck::read("4 Sol Ring\n");
        deck.suggest_lands(cards, MatchFormat::Cube);
        assert_eq!(has(&deck, "Wastes"), 17);
        assert_eq!(deck.ruling(MatchFormat::Cube).missing.unwrap(), "19 cards to go.");
    }

    /// What is wrong with it is told from what it only hasn't got yet.
    #[test]
    fn it_says_how_the_deck_stands() {
        let missing = |deck: &Deck, format| {
            let ruling = deck.ruling(format);
            assert_eq!(ruling.wrong, [""; 0]);
            ruling.missing.unwrap()
        };
        assert_eq!(missing(&Deck::default(), MatchFormat::default()), "60 cards to go.");
        let mut deck = Deck::read(BURN);
        assert_eq!(missing(&deck, MatchFormat::default()), "28 cards to go.");
        assert_eq!(missing(&deck, MatchFormat::COMMANDER), "68 cards to go, a commander among them.");
        for _ in 0..28 {
            deck.add(Part::Main, "Mountain");
        }
        assert!(deck.ruling(MatchFormat::default()).is_ready());
        // Four of a card, with those in the sideboard.
        deck.add(Part::Side, "Lightning Bolt");
        let wrong = deck.ruling(MatchFormat::default()).wrong;
        assert!(wrong.len() == 1 && wrong[0].contains("Lightning Bolt"), "{wrong:?}");
        assert!(deck.ruling(MatchFormat::Sealed).is_ready());
        deck.unknown = Deck::read("2 Madeup Card\n").unknown;
        assert_eq!(deck.ruling(MatchFormat::Sealed).wrong, ["1 line of the list can't be found."]);

        let pod = Deck::read("Commander\n1 Krenko, Mob Boss\n\nDeck\n1 Counterspell\n");
        let ruling = pod.ruling(MatchFormat::COMMANDER);
        assert_eq!(ruling.missing.unwrap(), "98 cards to go.");
        assert!(ruling.wrong.len() == 1 && ruling.wrong[0].contains("Counterspell"), "{:?}", ruling.wrong);
    }

    #[test]
    fn the_numbers_leave_lands_out_of_the_curve() {
        let cards = Cards::named(&["Counterspell", "Emrakul, the Aeons Torn", "Island", "Lightning Bolt"]);
        let deck = Deck::read("10 Island\n4 Lightning Bolt\n2 Counterspell\n1 Emrakul, the Aeons Torn\n");
        let stats = deck.stats(&cards);
        assert_eq!((stats.lands, stats.spells), (10, 7));
        assert_eq!(stats.curve, [0, 4, 2, 0, 0, 0, 0, 1]);
        assert_eq!(stats.pips, [0, 4, 0, 4, 0]);
        assert!((stats.average_value() - 23.0 / 7.0).abs() < 0.01);
    }
}
