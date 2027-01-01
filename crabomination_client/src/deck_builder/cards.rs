//! Every card a deck can have, ready to search: names, types, costs, colours
//! and printed rules text, read off the catalog once.
//!
//! That read builds some twenty thousand cards and takes a second or more, so
//! a thread does it ([`start`]) and the screen waits on [`ready`]. A browser
//! has no thread to give it; the screen says it is loading, and then stalls.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crabomination::card::{CardDefinition, CardType};
use crabomination::color_identity::color_identity;
use crabomination::cube::CardFactory;
use crabomination::decklist::fold_name;
use crabomination::format::{CommanderKind, is_legal_commander};
use crabomination::mana::ColorSet;
use crabomination::printings::{self, Printed, Rarity};

use crate::card::oracle;
use crate::menu::MatchFormat;

use super::query::Search;

/// What the type filter tells apart. A card can be several.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Creature,
    Planeswalker,
    Instant,
    Sorcery,
    Artifact,
    Enchantment,
    Battle,
    Land,
}

impl Kind {
    /// In the order a deck list has them. A card is listed under the first it
    /// is: an artifact creature with the creatures, a creature land too.
    pub(super) const ALL: [Kind; 8] = [
        Kind::Creature,
        Kind::Planeswalker,
        Kind::Instant,
        Kind::Sorcery,
        Kind::Artifact,
        Kind::Enchantment,
        Kind::Battle,
        Kind::Land,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Kind::Creature => "Creature",
            Kind::Planeswalker => "Planeswalker",
            Kind::Instant => "Instant",
            Kind::Sorcery => "Sorcery",
            Kind::Artifact => "Artifact",
            Kind::Enchantment => "Enchantment",
            Kind::Battle => "Battle",
            Kind::Land => "Land",
        }
    }

    pub(super) fn plural(self) -> &'static str {
        match self {
            Kind::Creature => "Creatures",
            Kind::Planeswalker => "Planeswalkers",
            Kind::Instant => "Instants",
            Kind::Sorcery => "Sorceries",
            Kind::Artifact => "Artifacts",
            Kind::Enchantment => "Enchantments",
            Kind::Battle => "Battles",
            Kind::Land => "Lands",
        }
    }

    pub(super) fn bit(self) -> u8 {
        1 << self as u8
    }

    fn of(t: &CardType) -> Option<Kind> {
        Some(match t {
            CardType::Creature => Kind::Creature,
            CardType::Planeswalker => Kind::Planeswalker,
            CardType::Instant => Kind::Instant,
            CardType::Sorcery => Kind::Sorcery,
            CardType::Artifact => Kind::Artifact,
            CardType::Enchantment => Kind::Enchantment,
            CardType::Battle => Kind::Battle,
            CardType::Land => Kind::Land,
            _ => return None,
        })
    }
}

/// The mana values the filter and the curve tell apart: 0 to 6, and the rest.
pub(super) const VALUES: usize = 8;

#[derive(Debug)]
pub(super) struct Card {
    pub(super) name: &'static str,
    pub(super) make: CardFactory,
    /// `{1}{R}`, both halves of a split card, nothing for a land.
    pub(super) cost: String,
    pub(super) value: u32,
    /// How much mana of each colour it costs.
    pub(super) pips: [u32; 5],
    pub(super) colors: ColorSet,
    /// CR 903.4.
    pub(super) identity: ColorSet,
    kinds: u8,
    pub(super) basic: bool,
    /// Can lead a Commander deck on its own.
    pub(super) leads: bool,
    /// Chooses a color before the game, if it leads one (CR 903.4b).
    pub(super) chooses: bool,
    /// [`Cards::find`] finds it. The rest are here for the lists that have
    /// them all the same.
    offered: bool,
    pub(super) legendary: bool,
    /// A creature's or a vehicle's power and toughness; a star is 0.
    pub(super) size: Option<(i32, i32)>,
    pub(super) loyalty: Option<i32>,
    printed: Option<Printed>,
    /// [`fold_name`]d, as are the rest.
    pub(super) key: String,
    /// The type lines of its faces.
    pub(super) types: String,
    pub(super) rules: String,
    /// Its faces' names and stats.
    other: String,
}

impl Card {
    /// Whether it can lead a deck of this kind, if it is legal there.
    pub(super) fn leads_in(&self, kind: CommanderKind) -> bool {
        match kind {
            CommanderKind::Commander | CommanderKind::Draft => self.leads,
            CommanderKind::Brawl => self.leads || self.legendary && self.is(Kind::Planeswalker),
            CommanderKind::Oathbreaker => self.is(Kind::Planeswalker),
            CommanderKind::Pauper => {
                self.is(Kind::Creature) && self.printings().any(|(_, rarity)| rarity == Rarity::Uncommon)
            }
        }
    }

    pub(super) fn is(&self, kind: Kind) -> bool {
        self.kinds & kind.bit() != 0
    }

    /// Whether `words` are in its name, types, rules text or stats.
    pub(super) fn says(&self, words: &str) -> bool {
        [&self.key, &self.types, &self.rules, &self.other].into_iter().any(|text| text.contains(words))
    }

    /// The sets it is in, by code, and how rare it is there.
    pub(super) fn printings(&self) -> impl Iterator<Item = (&'static str, Rarity)> {
        self.printed.into_iter().flat_map(Printed::sets)
    }

    /// Where a deck list has it.
    pub(super) fn section(&self) -> Kind {
        Kind::ALL.into_iter().find(|k| self.is(*k)).unwrap_or(Kind::Artifact)
    }

    /// Whether a deck of this format may have so many of it.
    pub(super) fn may_have(&self, copies: u32, format: MatchFormat) -> bool {
        use crabomination::format::{DeckError, validate_deck};
        let copies: Vec<_> = (0..copies).map(|_| (self.make)()).collect();
        let against = validate_deck(&copies, crate::deck_import::rules(format)).err().unwrap_or_default();
        !against.iter().any(|why| matches!(why, DeckError::TooManyCopies { .. } | DeckError::RestrictedCard { .. }))
    }

    /// Its place in [`VALUES`].
    pub(super) fn bucket(&self) -> usize {
        (self.value as usize).min(VALUES - 1)
    }

    fn read(make: CardFactory) -> Card {
        let def = make();
        let faces = oracle::printed(def.name).unwrap_or_default();
        let kinds = def.card_types.iter().filter_map(Kind::of).fold(0, |all, k| all | k.bit());
        let mut colors = def.printed_colors().into_iter().fold(ColorSet::empty(), |mut all, c| {
            all.insert(c);
            all
        });
        // A split card's or an adventure's other half is on the same side.
        for face in faces.iter().skip(1) {
            for c in crabomination::mana::Color::ALL {
                let letter = ["W", "U", "B", "R", "G"][c as usize];
                if face.cost.contains(letter) {
                    colors.insert(c);
                }
            }
        }
        let land = def.card_types.contains(&CardType::Land);
        let cost = if faces.is_empty() {
            if land { String::new() } else { def.cost.summary() }
        } else {
            faces.iter().map(|f| f.cost).filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" // ")
        };
        let lines = |of: fn(&oracle::OracleFace) -> Vec<&'static str>| {
            fold_name(&faces.iter().flat_map(of).collect::<Vec<_>>().join("\n"))
        };
        let mut types = lines(|f| vec![f.type_line]);
        if faces.is_empty() {
            types = fold_name(&def.card_types.iter().map(|t| format!("{t:?} ")).collect::<String>());
        }
        let sized = def.card_types.contains(&CardType::Creature) || types.contains("vehicle");
        Card {
            name: def.name,
            make,
            cost,
            value: def.cost.cmc(),
            pips: crabomination::mana::Color::ALL.map(|c| def.cost.pips_of(c)),
            colors,
            identity: color_identity(&def),
            kinds,
            basic: def.is_basic() && land,
            leads: is_legal_commander(&def),
            chooses: crabomination::format::chooses_color(&def),
            offered: goes_in_a_deck(&def),
            legendary: def.is_legendary(),
            size: sized.then_some((def.power, def.toughness)),
            loyalty: def.card_types.contains(&CardType::Planeswalker).then_some(def.base_loyalty as i32),
            printed: printings::printed(def.name),
            key: fold_name(def.name),
            types,
            rules: lines(|f| f.paragraphs().collect()),
            other: lines(|f| vec![f.name, f.stats]),
        }
    }
}

/// Whether a deck can have it: not a scheme, a plane, a conspiracy or an
/// Attraction, which go in decks of their own or the command zone.
fn goes_in_a_deck(def: &CardDefinition) -> bool {
    use CardType::{Conspiracy, Phenomenon, Plane, Scheme, Vanguard};
    let apart = |t: &CardType| matches!(t, Scheme | Vanguard | Conspiracy | Plane | Phenomenon);
    def.attraction_lights.is_empty() && !def.card_types.iter().any(apart)
}

/// What two cards meld into is printed on the backs of both, and is in the
/// catalog under a name of its own.
const MELDED: [&str; 6] = [
    "Brisela, Voice of Nightmares",
    "Hanweir, the Writhing Township",
    "Mishra, Lost to Phyrexia",
    "Ragnarok, Divine Deliverance",
    "Titania, Gaea Incarnate",
    "Urza, Planeswalker",
];

/// The catalog's Strixhaven has some thousands of cards nobody printed ("Fractal
/// Apex-Mage (b145)"), told from the real ones by having no printed text.
/// Another set's card with none is newer than the table of them.
fn made_up() -> HashSet<usize> {
    crabomination::catalog::sets::all_factories::per_set_card_factories()
        .iter()
        .filter(|(set, _)| *set == "stx")
        .flat_map(|(_, makes)| makes.iter())
        .filter(|make| oracle::printed(make().name).is_none())
        .map(|make| *make as usize)
        .collect()
}

pub(super) struct Cards {
    /// By name.
    list: Vec<Card>,
    by_name: HashMap<&'static str, usize>,
}

impl Cards {
    fn read() -> Cards {
        // A decklist's cards come from here too, so its index is worth having
        // built by the time one is opened.
        crabomination::decklist::parse_decklist("1 Island");
        // Of two cards with one name a decklist means the later.
        let mut makes: HashMap<&'static str, CardFactory> = HashMap::new();
        let mut not_cards: HashSet<&'static str> = MELDED.into_iter().collect();
        for make in crabomination::catalog::all_known_factories() {
            let def = make();
            makes.insert(def.name, make);
            if def.specialized {
                not_cards.insert(def.name);
            }
            not_cards.extend(def.back_face.map(|back| back.name));
        }
        let mut cards = Cards::of(&makes.into_values().collect::<Vec<_>>());
        let made_up = made_up();
        for card in &mut cards.list {
            card.offered &= !not_cards.contains(card.name) && !made_up.contains(&(card.make as usize));
        }
        cards
    }

    fn of(makes: &[CardFactory]) -> Cards {
        let mut list = read_all(makes);
        list.sort_by(|a, b| a.key.cmp(&b.key));
        let by_name = list.iter().enumerate().map(|(i, c)| (c.name, i)).collect();
        Cards { list, by_name }
    }

    /// Just these, for a test: reading them all takes seconds.
    #[cfg(test)]
    pub(super) fn named(names: &[&str]) -> Cards {
        let list = crabomination::decklist::parse_decklist(&names.join("\n"));
        assert_eq!(list.unknown, []);
        Cards::of(&list.main)
    }

    /// Those that go in decks.
    pub(super) fn offered(&self) -> impl Iterator<Item = &Card> {
        self.list.iter().filter(|card| card.offered)
    }

    /// Whether anyone may stand beside `leader`.
    pub(super) fn has_partner(&self, leader: &Card, kind: CommanderKind) -> bool {
        self.list.iter().any(|card| card.offered && may_partner(leader, card, kind))
    }

    /// The sets one looks for cards by, the newest first, each with how many
    /// cards of it there are.
    pub(super) fn sets(&self) -> Vec<(&'static printings::Set, usize)> {
        let mut has: HashMap<&'static str, usize> = HashMap::new();
        for (code, _) in self.list.iter().filter(|card| card.offered).flat_map(Card::printings) {
            *has.entry(code).or_default() += 1;
        }
        let main = printings::sets().iter().rev().filter(|set| set.main);
        main.filter_map(|set| Some((set, *has.get(set.code)?))).collect()
    }

    pub(super) fn get(&self, name: &str) -> Option<&Card> {
        self.by_name.get(name).map(|i| &self.list[*i])
    }

    /// What `filter` lets through and `also` agrees to, best match first and
    /// then in the order asked for.
    pub(super) fn find(&self, filter: &Filter, also: impl Fn(&Card) -> bool) -> Vec<&Card> {
        let query = Search::read(&filter.text);
        let terms: Vec<&str> = query.words.split_whitespace().collect();
        let mut found: Vec<(u8, &Card)> = self
            .list
            .iter()
            .filter(|c| c.offered && filter.lets(c) && query.finds(c) && also(c))
            .map(|c| (closeness(c, &query.words, &terms), c))
            .collect();
        // Stable, over a list that is by name already.
        match filter.order {
            Order::Name => found.sort_by_key(|(close, _)| *close),
            Order::Value | Order::Net => found.sort_by_key(|(close, c)| (*close, c.is(Kind::Land), c.value)),
            Order::Color => found.sort_by_key(|(close, c)| (*close, color_place(c), c.value)),
        }
        found.into_iter().map(|(_, c)| c).collect()
    }
}

/// On as many threads as there are, since most of it is each card's colour
/// identity. The factories return their eight kilobytes by value and a debug
/// build is careless with the stack, so the threads get the engine's.
#[cfg(not(target_arch = "wasm32"))]
fn read_all(makes: &[CardFactory]) -> Vec<Card> {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    let share = makes.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        let parts: Vec<_> = makes
            .chunks(share)
            .map(|part| {
                std::thread::Builder::new()
                    .stack_size(crabomination::server::ENGINE_STACK_BYTES)
                    .spawn_scoped(s, move || part.iter().map(|make| Card::read(*make)).collect::<Vec<_>>())
                    .expect("a thread to read cards on")
            })
            .collect();
        parts.into_iter().flat_map(|part| part.join().expect("the cards read")).collect()
    })
}

#[cfg(target_arch = "wasm32")]
fn read_all(makes: &[CardFactory]) -> Vec<Card> {
    makes.iter().map(|make| Card::read(*make)).collect()
}

static CARDS: OnceLock<Cards> = OnceLock::new();

/// The cards, once they are read.
pub(super) fn ready() -> Option<&'static Cards> {
    CARDS.get()
}

/// Read them now, if nobody has.
pub(super) fn read_now() -> &'static Cards {
    CARDS.get_or_init(Cards::read)
}

/// Read them on a thread, if nobody has.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        crate::menu::spawn_match_thread(|| {
            read_now();
        });
    });
}

// ── Finding some ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Order {
    #[default]
    Value,
    Color,
    Name,
    /// What the deck net would add first ([`super::net::rank`]).
    Net,
}

impl Order {
    pub(super) const ALL: [Order; 4] = [Order::Value, Order::Color, Order::Name, Order::Net];

    pub(super) fn label(self) -> &'static str {
        match self {
            Order::Value => "Mana value",
            Order::Color => "Color",
            Order::Name => "Name",
            Order::Net => "Net's picks",
        }
    }
}

/// What to show. Nothing chosen of a kind of thing shows all of it.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Filter {
    pub(super) text: String,
    pub(super) colors: ColorSet,
    pub(super) colorless: bool,
    /// [`Kind::bit`]s.
    pub(super) kinds: u8,
    /// A bit for each of [`VALUES`].
    pub(super) values: u8,
    /// [`rarity_bit`]s.
    pub(super) rarities: u8,
    /// The code of the one it is in.
    pub(super) set: Option<&'static str>,
    pub(super) order: Order,
}

impl Filter {
    /// Nothing to undo.
    pub(super) fn is_empty(&self) -> bool {
        *self == Filter { order: self.order, ..Filter::default() }
    }

    fn lets(&self, card: &Card) -> bool {
        (self.kinds == 0 || self.kinds & card.kinds != 0)
            && (self.values == 0 || !card.is(Kind::Land) && self.values & 1 << card.bucket() != 0)
            && self.lets_colors(card)
            && self.lets_printings(card)
    }

    /// The set and the rarity are of one printing.
    fn lets_printings(&self, card: &Card) -> bool {
        let lets = |set, rarity| {
            self.set.is_none_or(|asked| asked == set) && (self.rarities == 0 || self.rarities & rarity_bit(rarity) != 0)
        };
        self.set.is_none() && self.rarities == 0 || card.printings().any(|(set, rarity)| lets(set, rarity))
    }

    /// The cards those colours can cast: red and green shows red cards, green
    /// ones and red-green ones. A land goes by the mana it is about.
    fn lets_colors(&self, card: &Card) -> bool {
        if self.colors.is_empty() && !self.colorless {
            return true;
        }
        let of = if card.is(Kind::Land) { card.identity } else { card.colors };
        if of.is_empty() { self.colorless } else { of.is_subset_of(self.colors) }
    }
}

/// The rarities a card is looked for by.
pub(super) const RARITIES: [Rarity; 4] = [Rarity::Common, Rarity::Uncommon, Rarity::Rare, Rarity::Mythic];

pub(super) fn rarity_bit(rarity: Rarity) -> u8 {
    1 << rarity as u8
}

/// How well the words searched for, which are those `terms`, describe a card
/// they were found on: 0 the best.
fn closeness(card: &Card, text: &str, terms: &[&str]) -> u8 {
    if terms.is_empty() {
        return 0;
    }
    let in_name = |t: &&str| card.key.contains(*t);
    // "Krenko" is Krenko, Mob Boss before he is Krenko's Command.
    let named = card.key.strip_prefix(text).is_some_and(|rest| rest.is_empty() || rest.starts_with(','));
    if named {
        0
    } else if card.key.starts_with(text) {
        1
    } else if terms.iter().all(|t| card.key.split(' ').any(|word| word.starts_with(t))) {
        2
    } else if terms.iter().all(in_name) {
        3
    } else if terms.iter().any(in_name) {
        4
    } else {
        5
    }
}

/// White to green, then gold, colourless, and lands.
fn color_place(card: &Card) -> u8 {
    if card.is(Kind::Land) {
        return 7;
    }
    match card.colors.to_vec().as_slice() {
        [] => 6,
        [one] => *one as u8,
        _ => 5,
    }
}

/// Whether a card may stand beside `leader` as the deck's second commander, or
/// as an Oathbreaker's spell.
pub(super) fn may_partner(leader: &Card, card: &Card, kind: CommanderKind) -> bool {
    if kind == CommanderKind::Oathbreaker {
        let spell = card.is(Kind::Instant) || card.is(Kind::Sorcery);
        return spell && card.identity.is_subset_of(leader.identity);
    }
    if !leader.legendary || !card.legendary || leader.name == card.name {
        return false;
    }
    let (a, b) = ((leader.make)(), (card.make)());
    kind.may_pair(&a, &b) || kind.may_pair(&b, &a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::mana::Color::{Blue, Green, Red, White};

    fn some() -> Cards {
        Cards::named(&[
            "Atraxa's Fall", "Atraxa, Praetors' Voice", "Counterspell", "Emrakul, the Aeons Torn", "Fanatical Firebrand",
            "Forest",
            "Goblin Guide", "Jotun Grunt", "Lightning Bolt", "Lightning Helix", "Mountain", "Sol Ring",
            "Steam Vents", "Stomping Ground", "Thrasios, Triton Hero", "Tymna the Weaver", "Ulamog, the Ceaseless Hunger",
        ])
    }

    fn found(cards: &Cards, filter: Filter) -> Vec<&'static str> {
        cards.find(&filter, |_| true).into_iter().map(|c| c.name).collect()
    }

    /// The name searched for comes first, whatever else mentions it, and a
    /// search can be by type and rules text as well.
    #[test]
    fn a_search_reads_names_types_and_rules_text() {
        let cards = some();
        let search = |text: &str| found(&cards, Filter { text: text.into(), ..Filter::default() });
        assert_eq!(search("atraxa"), ["Atraxa, Praetors' Voice", "Atraxa's Fall"]);
        assert_eq!(search("jotun"), ["Jötun Grunt"]);
        assert_eq!(search("goblin haste"), ["Goblin Guide", "Fanatical Firebrand"], "a goblin by name, and by type");
        assert_eq!(search("damage any target"), ["Fanatical Firebrand", "Lightning Bolt", "Lightning Helix"]);
        assert_eq!(search("no card says this"), [""; 0]);
    }

    /// Red shows red cards and what makes red mana; red and white, gold cards
    /// too.
    #[test]
    fn colors_types_and_mana_values_narrow_it_down() {
        let cards = some();
        let colors = |colors: &[_]| {
            let mut filter = Filter::default();
            colors.iter().for_each(|c| filter.colors.insert(*c));
            filter
        };
        assert_eq!(found(&cards, colors(&[Red])), ["Fanatical Firebrand", "Goblin Guide", "Lightning Bolt", "Mountain"]);
        assert!(found(&cards, colors(&[Red, White])).contains(&"Lightning Helix"));
        let lands = Filter { kinds: Kind::Land.bit(), ..colors(&[Red, Green]) };
        assert_eq!(found(&cards, lands), ["Forest", "Mountain", "Stomping Ground"]);
        assert_eq!(found(&cards, Filter { colorless: true, values: 2, ..Filter::default() }), ["Sol Ring"]);
        let instants = Filter { kinds: Kind::Instant.bit(), order: Order::Color, ..Filter::default() };
        assert_eq!(found(&cards, instants), ["Counterspell", "Lightning Bolt", "Lightning Helix"]);
        // Seven and up, however far.
        let big = Filter { values: 1 << 7, order: Order::Name, ..Filter::default() };
        assert_eq!(found(&cards, big), ["Emrakul, the Aeons Torn", "Ulamog, the Ceaseless Hunger"]);
        assert!(found(&cards, Filter { colorless: true, ..colors(&[Blue]) }).contains(&"Counterspell"));
    }

    /// Rare and in that set means a rare of that set.
    #[test]
    fn a_set_and_rarities_narrow_it_down() {
        let cards = some();
        let of = |set, rarities: &[Rarity]| {
            let rarities = rarities.iter().fold(0, |all, one| all | rarity_bit(*one));
            found(&cards, Filter { set, rarities, order: Order::Name, ..Filter::default() })
        };
        assert_eq!(of(Some("rav"), &[]), ["Forest", "Lightning Helix", "Mountain"]);
        assert_eq!(of(Some("rav"), &[Rarity::Rare]), [""; 0]);
        assert_eq!(of(Some("zen"), &[Rarity::Rare, Rarity::Mythic]), ["Goblin Guide"]);
        assert!(of(None, &[Rarity::Mythic]).contains(&"Emrakul, the Aeons Torn"));
        let sets = cards.sets();
        assert!(sets.iter().any(|(set, n)| (set.code, *n) == ("rav", 3)), "{sets:?}");
        assert!(sets[0].0.released > sets.last().unwrap().0.released);
    }

    #[test]
    fn a_format_says_how_many_of_a_card() {
        let cards = Cards::named(&["Forest", "Lightning Bolt", "Relentless Rats"]);
        let may = |name: &str, n, format| cards.get(name).unwrap().may_have(n, format);
        assert!(may("Lightning Bolt", 4, MatchFormat::default()) && !may("Lightning Bolt", 5, MatchFormat::default()));
        assert!(may("Lightning Bolt", 1, MatchFormat::COMMANDER) && !may("Lightning Bolt", 2, MatchFormat::COMMANDER));
        assert!(may("Lightning Bolt", 9, MatchFormat::Sealed));
        assert!(may("Forest", 30, MatchFormat::COMMANDER) && may("Relentless Rats", 30, MatchFormat::COMMANDER));
    }

    #[test]
    fn partners_are_those_that_may_pair() {
        let cards = some();
        let with = |name: &str| {
            let leader = cards.get(name).unwrap();
            cards.find(&Filter::default(), |c| may_partner(leader, c, CommanderKind::Commander)).into_iter().map(|c| c.name).collect::<Vec<_>>()
        };
        assert_eq!(with("Tymna the Weaver"), ["Thrasios, Triton Hero"]);
        assert_eq!(with("Atraxa, Praetors' Voice"), [""; 0]);
    }

    /// Of the whole catalog, only cards that go in a deck are offered: no
    /// planes or conspiracies, nothing nobody printed, no backs of cards. And
    /// each of them can be saved: its name reads back as that card.
    #[test]
    fn only_real_cards_are_offered_and_each_survives_a_list() {
        let cards = read_now();
        let offered = found(cards, Filter::default());
        for not in ["Fractal Apex-Mage (b145)", "Urza, Planeswalker", "Reflection of Kiki-Jiki", "Backup Plan"] {
            assert!(!offered.contains(&not), "{not}");
            assert!(cards.get(not).is_some(), "{not}: a list can have it");
        }
        assert!(offered.len() > 25_000, "{}", offered.len());
        let list = crabomination::decklist::parse_decklist(&offered.join("\n"));
        assert_eq!(list.unknown, []);
        let lost: Vec<_> = offered.iter().zip(&list.main).filter(|(name, make)| make().name != **name).collect();
        assert!(lost.is_empty(), "{lost:?}");
    }
}
