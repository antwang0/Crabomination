//! A whole deck around one card: a commander's hundred at a bracket, or sixty
//! with four of it.
//!
//! What goes with a card is what people play with it. The game has over six
//! thousand Commander lists ([`target_decks`]): the official ones, and EDHREC's
//! average deck of nearly every card that can lead one. A commander's deck starts
//! from its own list and from those most like it; a card's that leads none,
//! from the lists that have it, under the commander of theirs that it is the most
//! at home with. What bots win with ([`crate::deck_odds`]) counts besides, for
//! more the higher the bracket is, and so do its Game Changers.
//!
//! Nobody wrote such lists for the sixty-card formats, but what makes a card
//! belong with another does not depend on the size of the deck: cards that are
//! far more common beside it than elsewhere ([`Kin::theme`]) are the deck, in the
//! colors where the best of them are.
//!
//! Each deck is checked by the rules of its format before it is given out.

use std::sync::OnceLock;

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::bracket;
use crate::card::CardDefinition;
use crate::color_identity::color_identity;
use crate::cube::CardFactory;
use crate::draft::basic_land_factory;
use crate::effect::{Effect, Selector};
use crate::format::{CardPool, CommanderKind, Deck, error_summary, validate_command_deck, validate_deck};
use crate::fxhash::{HashMap, HashSet};
use crate::mana::Color;
use crate::pod::target_decks;
use crate::printings::Legality;

/// What the deck is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Game {
    /// One led by a commander, of no higher bracket than that.
    Command(CommanderKind, u8),
    Sixty(CardPool),
}

/// What is wanted.
#[derive(Clone, Copy, Debug)]
pub struct Wish {
    pub around: CardFactory,
    pub game: Game,
    /// Cards from Universes Beyond may be in it. The one it is around may be one
    /// in any case.
    pub beyond: bool,
    /// Another number is another deck. That of `0` keeps closest to what people play.
    pub luck: u64,
}

pub struct Made {
    pub commanders: Vec<CardFactory>,
    pub main: Vec<CardFactory>,
    /// The cards that are there for this one more than for any deck, the most so first.
    pub stars: Vec<&'static str>,
}

/// The lowest bracket that a deck with the card can be for.
pub fn lowest_bracket(name: &str) -> u8 {
    bracket::check([name]).bracket
}

/// Whether there can be a deck with the card for this.
pub fn can_be_around(card: &CardDefinition, game: Game) -> Result<(), String> {
    let name = card.name;
    if card.is_basic() {
        return Err(format!("{name} goes in any deck. Pick another card"));
    }
    match game {
        Game::Command(kind, _) if !kind.leads(card) && !kind.allows(name) => {
            Err(format!("{name} can't be in a deck for {}", kind.label()))
        }
        Game::Command(CommanderKind::Commander, most) if lowest_bracket(name) > most.max(2) => {
            Err(format!("{name} is for bracket {} and up", lowest_bracket(name)))
        }
        Game::Sixty(pool) if !pool.format().legality(name).is_allowed() => {
            Err(format!("{name} isn't legal in {}", pool.label()))
        }
        _ => Ok(()),
    }
}

// ── The lists people play ────────────────────────────────────────────────────

type Row = u32;

/// Lists by their number, and how near each is to what is asked about.
type Near = Vec<(u32, f32)>;

/// At least so many cards of a kind.
type Need<'a, Of> = (usize, &'a dyn Fn(&Of) -> bool);

struct List {
    leads: Vec<Row>,
    /// What it has but for basic lands, those that lead it among them, and how
    /// many of each.
    cards: Vec<(Row, u16)>,
    colors: u8,
    lands: u16,
    size: u16,
}

struct Library {
    cards: Vec<Card>,
    row: HashMap<&'static str, Row>,
    lists: Vec<List>,
    /// Which lists have a card.
    holding: Vec<Vec<u32>>,
    /// How many lists could have a card of these colors.
    within: [f32; 32],
}

struct Card {
    make: CardFactory,
    name: &'static str,
    facts: OnceLock<Facts>,
}

/// What there is to know of a card, read when it is first asked for.
struct Facts {
    colors: u8,
    mana: u32,
    land: bool,
    creature: bool,
    legendary: bool,
    /// The colors a land makes.
    taps_for: u8,
    jobs: Jobs,
    /// It is nothing without a commander.
    command: bool,
    /// What a copy adds for the bots, in a pod and in a duel.
    worth: [f32; 2],
}

#[derive(Clone, Copy, Default)]
struct Jobs {
    /// It makes mana or finds lands, and is no land itself.
    mana: bool,
    draws: bool,
    /// It takes care of something of somebody else's.
    answers: bool,
}

fn mask(colors: crate::mana::ColorSet) -> u8 {
    colors.iter().fold(0, |all, c| all | 1 << c as u8)
}

/// Whether one of the card's effects, or an effect in those, is such a one.
fn does(card: &CardDefinition, what: &impl Fn(&Effect) -> bool) -> bool {
    let has = |effect: &Effect| effect.any_nested(what);
    has(&card.effect)
        || card.activated_abilities.iter().any(|a| has(&a.effect))
        || card.triggered_abilities.iter().any(|a| has(&a.effect))
        || card.loyalty_abilities.iter().any(|a| has(&a.effect))
        || card.adventure.as_ref().is_some_and(|half| has(&half.effect))
        || card.back_face.as_ref().is_some_and(|back| does(back, what))
}

impl Jobs {
    fn of(card: &CardDefinition) -> Jobs {
        // Not its own side's, nor a card that isn't on the table.
        let others = |what: &Selector| match what {
            Selector::TargetFiltered { filter, .. } => !format!("{filter:?}").contains("InGraveyard"),
            Selector::EachPermanent(_) | Selector::Target(_) => true,
            _ => false,
        };
        let finds_land = |e: &Effect| {
            let Effect::Search { filter, .. } = e else { return false };
            format!("{filter:?}").contains("Land")
        };
        Jobs {
            mana: !card.is_land() && does(card, &|e| matches!(e, Effect::AddMana { .. }) || finds_land(e)),
            draws: does(card, &|e| matches!(e, Effect::Draw { .. } | Effect::LookPickToHand(_) | Effect::FactOrFiction { .. })),
            answers: !card.is_land()
                && does(card, &|e| match e {
                    Effect::Destroy { what } | Effect::DestroyNoRegen { what } | Effect::Exile { what } => others(what),
                    Effect::DealDamage { to, .. } => others(to) || matches!(to, Selector::EachPermanent(_)),
                    Effect::CounterSpell { .. } | Effect::CounterSpellToZone { .. } | Effect::Fight { .. } => true,
                    Effect::Move { what, .. } => others(what),
                    _ => false,
                }),
        }
    }
}

impl Facts {
    fn of(make: CardFactory) -> Facts {
        let card = make();
        let text = format!("{card:?}");
        Facts {
            colors: mask(color_identity(&card)),
            mana: card.cost.cmc(),
            land: card.is_land(),
            creature: card.is_creature(),
            legendary: card.is_legendary(),
            taps_for: if card.is_land() { mask(crate::recommend::land_produced_colors(&card)) } else { 0 },
            jobs: Jobs::of(&card),
            // Outside of a card's name.
            command: text.split('"').step_by(2).any(|rules| rules.contains("Commander")),
            worth: [false, true].map(|duel| crate::deck_odds::card_worth(duel, &card)),
        }
    }
}

impl Card {
    fn facts(&self) -> &Facts {
        self.facts.get_or_init(|| Facts::of(self.make))
    }
}

/// The colors a list says it has: "Krenko, Mob Boss (R)".
fn said_colors(name: &str) -> u8 {
    let said = name.rsplit_once('(').map_or("", |(_, said)| said);
    "WUBRG".chars().enumerate().filter(|(_, c)| said.contains(*c)).fold(0, |all, (i, _)| all | 1 << i)
}

impl Library {
    fn get() -> &'static Library {
        static LIBRARY: OnceLock<Library> = OnceLock::new();
        LIBRARY.get_or_init(Library::read)
    }

    fn read() -> Library {
        let mut all = Library {
            cards: Vec::new(),
            row: HashMap::default(),
            lists: Vec::new(),
            holding: Vec::new(),
            within: [0.0; 32],
        };
        // By the address of what makes them, for the names to be read once.
        let mut at: HashMap<usize, Option<(Row, bool)>> = HashMap::default();
        for deck in target_decks() {
            let n = all.lists.len() as u32;
            let mut list = List { leads: vec![], cards: vec![], colors: said_colors(deck.name), lands: 0, size: deck.card_count() as u16 };
            for (i, make) in deck.commanders.iter().chain(deck.main).enumerate() {
                let known = *at.entry(*make as usize).or_insert_with(|| {
                    let def = make();
                    (!def.is_basic()).then(|| (all.add(*make, def.name), def.is_land()))
                });
                let Some((row, land)) = known else {
                    list.lands += 1;
                    continue;
                };
                list.lands += u16::from(land);
                if i < deck.commanders.len() {
                    list.leads.push(row);
                }
                let held = &mut all.holding[row as usize];
                if held.last() == Some(&n) {
                    list.cards.iter_mut().filter(|(r, _)| *r == row).for_each(|(_, copies)| *copies += 1);
                } else {
                    held.push(n);
                    list.cards.push((row, 1));
                }
            }
            for (colors, lists) in all.within.iter_mut().enumerate() {
                *lists += f32::from(u8::from(colors as u8 & !list.colors == 0));
            }
            all.lists.push(list);
        }
        all
    }

    fn add(&mut self, make: CardFactory, name: &'static str) -> Row {
        *self.row.entry(name).or_insert_with(|| {
            self.cards.push(Card { make, name, facts: OnceLock::new() });
            self.holding.push(Vec::new());
            self.cards.len() as Row - 1
        })
    }

    fn facts(&self, row: Row) -> &Facts {
        self.cards[row as usize].facts()
    }

    /// How much a card says of a deck that has it: a rare one says more.
    fn tells(&self, row: Row) -> f32 {
        (self.lists.len() as f32 / self.holding[row as usize].len().max(1) as f32).ln()
    }

    /// The lists that have the most in common with `cards`, each as much as it
    /// counts for, the closest first.
    fn like(&self, cards: &[(Row, f32)]) -> Near {
        let mut common = vec![0f32; self.lists.len()];
        for &(row, much) in cards {
            let tells = self.tells(row);
            for list in &self.holding[row as usize] {
                common[*list as usize] += much * tells;
            }
        }
        let mut close: Near = common
            .iter()
            .enumerate()
            .filter(|(_, much)| **much > 0.0)
            .map(|(i, much)| (i as u32, much / (self.lists[i].cards.len() as f32).sqrt()))
            .collect();
        close.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        close
    }

    /// The share of `lists` that has each card, those that count for more more.
    fn shares(&self, lists: &[(u32, f32)]) -> HashMap<Row, f32> {
        let all: f32 = lists.iter().map(|(_, much)| much).sum();
        let mut shares: HashMap<Row, f32> = HashMap::default();
        for (list, much) in lists {
            for (row, _) in &self.lists[*list as usize].cards {
                *shares.entry(*row).or_default() += much / all;
            }
        }
        shares
    }

    /// The lists with the card: those it leads if there are any. Of one that is in
    /// none, those with the cards whose rules are the most like it.
    fn with(&self, card: &CardDefinition) -> Near {
        if let Some(row) = self.row.get(card.name) {
            let held = &self.holding[*row as usize];
            let led: Vec<u32> = held.iter().copied().filter(|i| self.lists[*i as usize].leads.contains(row)).collect();
            return if led.is_empty() { held } else { &led }.iter().map(|i| (*i, 1.0)).collect();
        }
        let words: HashSet<u16> = crate::deck_odds::words_of(card).iter().copied().collect();
        let mut alike: Vec<(usize, f32)> = (0..self.cards.len())
            .map(|i| {
                let theirs = crate::deck_odds::words_of(&(self.cards[i].make)());
                let both = theirs.iter().filter(|word| words.contains(word)).count() as f32;
                (i, both / ((theirs.len() * words.len()).max(1) as f32).sqrt())
            })
            .collect();
        alike.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut lists: HashMap<u32, f32> = HashMap::default();
        for (i, much) in alike.into_iter().take(12) {
            for list in &self.holding[i] {
                *lists.entry(*list).or_default() += much / self.holding[i].len() as f32;
            }
        }
        let mut lists: Near = lists.into_iter().collect();
        lists.sort_by_key(|(i, _)| *i);
        lists
    }
}

/// What is played beside a card.
struct Kin {
    lib: &'static Library,
    share: HashMap<Row, f32>,
    /// How many lands there are, and how many that aren't basic, each as a share of
    /// the deck.
    lands: f32,
    special: f32,
}

/// How many of the lists like it have a say in a commander's deck, and in one of
/// sixty, which most of their cards are no good for.
const LIKE_IT: usize = 40;
const FOR_SIXTY: usize = 200;

impl Kin {
    /// By `own`, the lists of the same deck, as much as by the `others` that are the most
    /// like `cards`; those with `card` count for three.
    fn of(lib: &'static Library, own: &[(u32, f32)], others: usize, cards: &[(Row, f32)], card: Option<Row>) -> Kin {
        let mut lists: Near = lib
            .like(cards)
            .into_iter()
            .filter(|(i, _)| !own.iter().any(|(o, _)| o == i))
            .take(others)
            .map(|(i, much)| {
                let has = card.is_some_and(|card| lib.holding[card as usize].binary_search(&i).is_ok());
                (i, much * much * if has { 3.0 } else { 1.0 })
            })
            .collect();
        let others: f32 = lists.iter().map(|(_, much)| much).sum::<f32>().max(1e-6);
        lists.extend(own.iter().map(|(i, _)| (*i, others / own.len() as f32)));
        let all: f32 = lists.iter().map(|(_, much)| much).sum();
        let mean = |of: &dyn Fn(&List) -> f32| lists.iter().map(|(i, much)| much * of(&lib.lists[*i as usize])).sum::<f32>() / all;
        let special = |list: &List| list.cards.iter().filter(|(row, _)| lib.facts(*row).land).count() as f32;
        Kin {
            lib,
            lands: mean(&|list| f32::from(list.lands) / f32::from(list.size)),
            special: mean(&|list| special(list) / f32::from(list.size)),
            share: lib.shares(&lists),
        }
    }

    fn share(&self, row: Row) -> f32 {
        self.share.get(&row).copied().unwrap_or(0.0)
    }

    /// How much a card is a part of what these decks are about: one that every deck of
    /// its colors has is no part of it, however common it is here.
    fn theme(&self, row: Row) -> f32 {
        let share = self.share(row);
        let usual = self.lib.holding[row as usize].len() as f32 / self.lib.within[self.lib.facts(row).colors as usize].max(1.0);
        share * ((share + 0.02) / (usual + 0.02)).ln().max(0.0)
    }

    /// Of those picked, the ones that the deck is the most about.
    fn stars(&self, picked: impl Iterator<Item = Row>) -> Vec<&'static str> {
        let mut picked: Vec<(f32, Row)> = picked.map(|row| (self.theme(row), row)).collect();
        picked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        picked.into_iter().take(10).map(|(_, row)| self.lib.cards[row as usize].name).collect()
    }
}

// ── Putting one together ─────────────────────────────────────────────────────

struct Luck(Option<StdRng>);

impl Luck {
    fn of(wish: &Wish, name: &str) -> Luck {
        let seed = name.bytes().fold(wish.luck, |all, b| all.wrapping_mul(0x0100_0000_01b3) ^ u64::from(b));
        Luck((wish.luck != 0).then(|| StdRng::seed_from_u64(seed)))
    }

    /// Something up to `most` either way.
    fn some(&mut self, most: f32) -> f32 {
        self.0.as_mut().map_or(0.0, |rng| rng.random_range(-most..=most))
    }

    fn below(&mut self, n: usize) -> usize {
        self.0.as_mut().map_or(0, |rng| rng.random_range(0..n))
    }
}

/// A deck around a card, or why there is none.
pub fn build(wish: Wish) -> Result<Made, String> {
    let card = (wish.around)();
    can_be_around(&card, wish.game)?;
    let made = match wish.game {
        Game::Command(kind, most) => command(&wish, &card, kind, most)?,
        Game::Sixty(pool) => sixty(&wish, &card, pool)?,
    };
    let defs = |cards: &[CardFactory]| cards.iter().map(|make| make()).collect::<Vec<_>>();
    let deck = Deck { main: defs(&made.main), commanders: defs(&made.commanders), sideboard: vec![] };
    let wrong = match wish.game {
        Game::Command(kind, _) => validate_command_deck(&deck, kind)
            .err()
            .map(|(rules, leads)| [error_summary(&leads, 2), error_summary(&rules, 2)].join(" ")),
        Game::Sixty(pool) => validate_deck(&deck.main, pool.format()).err().map(|rules| error_summary(&rules, 2)),
    };
    debug_assert!(wrong.is_none(), "{}: {wrong:?}", card.name);
    match wrong {
        Some(why) => Err(format!("The deck around {} came out wrong: {}", card.name, why.trim())),
        None => Ok(made),
    }
}

/// How a bracket's decks are picked: what a theme, the bots' wins and each mana above
/// two count for, and how many Game Changers there are, if so many are at home in it.
struct Taste {
    theme: f32,
    wins: f32,
    mana: f32,
    changers: usize,
}

fn taste(bracket: u8) -> Taste {
    let of = |theme, wins, mana, changers| Taste { theme, wins, mana, changers };
    match bracket {
        // It is there to show off what it is about.
        0 | 1 => of(0.9, 0.0, 0.0, 0),
        2 => of(0.3, 1.5, 0.0, 0),
        3 => of(0.3, 2.5, 0.01, 3),
        4 => of(0.25, 3.5, 0.04, 6),
        _ => of(0.25, 4.0, 0.06, 10),
    }
}

/// The share of the lists of its colors that a Game Changer has to be in to go in a
/// deck that none of the lists like it has it in.
const USUAL_CHANGER: f32 = 0.02;

fn command(wish: &Wish, card: &CardDefinition, kind: CommanderKind, most: u8) -> Result<Made, String> {
    let lib = Library::get();
    let mut luck = Luck::of(wish, card.name);
    let may = |row: Row| {
        let name = lib.cards[row as usize].name;
        kind.allows(name) && (wish.beyond || !crate::is_universes_beyond(name))
    };
    let with = lib.with(card);
    let row = lib.row.get(card.name).copied();
    // Everybody is in bracket 5 where there are none.
    let most = if kind == CommanderKind::Commander { most } else { bracket::HIGHEST };
    // The first two have the same rules.
    let tidy = |names: &mut dyn Iterator<Item = &'static str>| bracket::check(names).bracket <= most.max(2);

    let (leads, own): (Vec<CardFactory>, Near) = if kind.leads(card) {
        let mut own: Near = with.iter().copied().filter(|(i, _)| row.is_some_and(|row| lib.lists[*i as usize].leads.contains(&row))).collect();
        // By itself if it can: with each that it could go with there is a list.
        let leads = |i: u32| &lib.lists[i as usize].leads;
        if own.iter().any(|(i, _)| leads(*i).len() == 1) {
            own.retain(|(i, _)| leads(*i).len() == 1);
        }
        let fine = |i: u32| leads(i).iter().all(|other| Some(*other) == row || may(*other)) && tidy(&mut leads(i).iter().map(|r| lib.cards[*r as usize].name));
        let paired: Near = own.iter().copied().filter(|(i, _)| fine(*i)).collect();
        match paired.get(luck.below(paired.len().max(1))) {
            Some((i, _)) if kind == CommanderKind::Commander => {
                (leads(*i).iter().map(|r| lib.cards[*r as usize].make).collect(), vec![(*i, 1.0)])
            }
            _ => (vec![wish.around], own),
        }
    } else {
        let (lead, own) = leader(lib, card, kind, &with, &may, &tidy, &mut luck)
            .ok_or_else(|| format!("There is no commander for {} among those that may be in it", card.name))?;
        (lead.into_iter().map(|r| lib.cards[r as usize].make).collect(), own)
    };
    let led: Vec<CardDefinition> = leads.iter().map(|make| make()).collect();
    let colors = led.iter().fold(0, |all, def| all | mask(color_identity(def)));

    // Its own lists tell which others are like it; without one, those that have it.
    let of = if own.is_empty() { &with } else { &own };
    let mut cards: Vec<(Row, f32)> = lib.shares(of).into_iter().collect();
    cards.sort_by_key(|(row, _)| *row);
    let kin = Kin::of(lib, &own, LIKE_IT, &cards, row.filter(|_| !kind.leads(card)));

    let taste = taste(if kind == CommanderKind::Commander { most } else { 3 });
    let value = |row: Row, luck: &mut Luck| {
        let facts = lib.facts(row);
        kin.share(row) + taste.theme * kin.theme(row) + taste.wins * facts.worth[0]
            - taste.mana * facts.mana.saturating_sub(2) as f32
            + luck.some(0.3)
    };
    let mut names: Vec<&'static str> = led.iter().map(|def| def.name).collect();
    let mut main: Vec<CardFactory> = Vec::new();
    if !names.contains(&card.name) {
        names.push(card.name);
        main.push(wish.around);
    }
    let mut rows: Vec<Row> = kin.share.keys().copied().collect();
    if most > 2 {
        let used = |row: &Row| lib.holding[*row as usize].len() as f32 > USUAL_CHANGER * lib.within[lib.facts(*row).colors as usize];
        rows.extend(bracket::changers().filter_map(|name| lib.row.get(name)).filter(|row| !kin.share.contains_key(row) && used(row)));
    }
    rows.sort_unstable();
    let fits = |row: &Row| lib.facts(*row).colors & !colors == 0 && may(*row) && !names.contains(&lib.cards[*row as usize].name);
    let mut offered: Vec<(f32, Row)> = rows.into_iter().filter(fits).map(|row| (value(row, &mut luck), row)).collect();
    offered.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let (land, spells): (Vec<_>, Vec<_>) = offered.into_iter().partition(|(_, row)| lib.facts(*row).land);

    // Oathbreaker's spell comes with the one that leads.
    let mut commanders = leads;
    if kind == CommanderKind::Oathbreaker {
        let signs = |row: Row| {
            let def = (lib.cards[row as usize].make)();
            kind.is_signature(&def) && lib.facts(row).mana <= 4
        };
        let own = (kind.is_signature(card) && !kind.leads(card)).then_some((wish.around, card.name));
        let spell = own.or_else(|| {
            let (_, row) = spells.iter().find(|(_, row)| signs(*row))?;
            Some((lib.cards[*row as usize].make, lib.cards[*row as usize].name))
        });
        let (make, name) = spell.ok_or("There is no spell for its commander")?;
        commanders.push(make);
        main.retain(|other| other().name != name);
        names.push(name);
    }
    let size = kind.deck_size() as usize - commanders.len();

    let hundred = kind.deck_size() == 100;
    let fewer = most.saturating_sub(3) as f32;
    let lands = match hundred {
        true => (kin.lands * 100.0 - fewer).round().clamp(33.0, 40.0) as usize,
        false => (kin.lands * 60.0).round().clamp(22.0, 26.0) as usize,
    };
    let mut picked: Vec<Row> = Vec::new();
    if most > 3 && hundred {
        picked = combos(&kin, &names, &spells, most);
        names.extend(picked.iter().map(|row| lib.cards[*row as usize].name));
    }
    let room = size - lands - usize::from(!main.is_empty() && !card.is_land());
    // Enough of what every deck needs comes first, the best of it, and then the best.
    let floors: [Need<Jobs>; 3] = [(9, &|j| j.mana), (8, &|j| j.draws), (8, &|j| j.answers)];
    let scale = |n: usize| if hundred { n } else { n * 60 / 100 };
    let take = |most_of: usize, only: &dyn Fn(Row) -> bool, picked: &mut Vec<Row>, names: &mut Vec<&'static str>| {
        for (_, row) in &spells {
            if picked.len() >= most_of {
                break;
            }
            let name = lib.cards[*row as usize].name;
            if only(*row) && !names.contains(&name) && tidy(&mut names.iter().copied().chain([name])) {
                picked.push(*row);
                names.push(name);
            }
        }
    };
    let changers = picked.iter().filter(|row| bracket::is_changer(lib.cards[**row as usize].name)).count();
    let until = picked.len() + taste.changers.saturating_sub(changers);
    take(until, &|row| bracket::is_changer(lib.cards[row as usize].name), &mut picked, &mut names);
    for (least, is) in floors {
        let has = picked.iter().filter(|row| is(&lib.facts(**row).jobs)).count();
        let more = scale(least).saturating_sub(has);
        let until = (picked.len() + more).min(room);
        take(until, &|row| is(&lib.facts(row).jobs), &mut picked, &mut names);
    }
    take(room, &|_| true, &mut picked, &mut names);
    main.extend(picked.iter().map(|row| lib.cards[*row as usize].make));

    // Lands: the special ones that go with it, and basic ones by what the spells ask for.
    let mut special = ((kin.special / kin.lands.max(0.01)) * lands as f32).round() as usize;
    for (_, row) in land {
        let name = lib.cards[row as usize].name;
        if special == 0 || main.len() >= size {
            break;
        }
        if kin.share(row) > 0.0 && tidy(&mut names.iter().copied().chain([name])) {
            names.push(name);
            main.push(lib.cards[row as usize].make);
            special -= 1;
        }
    }
    let left = size - main.len();
    main.extend(basics(colors, &main, left));
    Ok(Made { commanders, main, stars: kin.stars(picked.into_iter()) })
}

/// Who leads a deck for a card that can't, out of the lists `with` it, and their lists.
fn leader(
    lib: &'static Library,
    card: &CardDefinition,
    kind: CommanderKind,
    with: &[(u32, f32)],
    may: &dyn Fn(Row) -> bool,
    tidy: &dyn Fn(&mut dyn Iterator<Item = &'static str>) -> bool,
    luck: &mut Luck,
) -> Option<(Vec<Row>, Near)> {
    let colors = mask(color_identity(card));
    let had: HashSet<u32> = with.iter().map(|(i, _)| *i).collect();
    // The deck that is the most about what those with the card are about.
    let middle = lib.shares(with);
    let usual = |row: Row| lib.holding[row as usize].len() as f32 / lib.lists.len() as f32;
    let mut about: Vec<(Row, f32)> = middle.iter().map(|(row, share)| (*row, share * ((share + 0.01) / (usual(*row) + 0.01)).ln().max(0.0))).collect();
    about.sort_by_key(|(row, _)| *row);
    let close: Near = lib.like(&about).into_iter().filter(|(i, _)| had.contains(i)).collect();
    if kind == CommanderKind::Commander {
        let fine = |list: &List| {
            let leads = || list.leads.iter().map(|row| lib.cards[*row as usize].name);
            colors & !list.colors == 0 && list.leads.iter().all(|row| may(*row)) && tidy(&mut leads().chain([card.name]))
        };
        let mut some: Vec<u32> = Vec::new();
        let mut seen: HashSet<Row> = HashSet::default();
        // Those alone first, and nobody twice.
        for alone in [true, false] {
            for (i, _) in &close {
                let list = &lib.lists[*i as usize];
                if some.len() < 12 && (list.leads.len() == 1) == alone && fine(list) && !list.leads.iter().any(|row| seen.contains(row)) {
                    seen.extend(&list.leads);
                    some.push(*i);
                }
            }
        }
        let i = *some.get(luck.below(some.len().max(1)))?;
        return Some((lib.lists[i as usize].leads.clone(), vec![(i, 1.0)]));
    }
    // Of another kind it is a card of those lists that can.
    let near: Near = close.into_iter().take(200).collect();
    let mut some: Vec<(f32, Row)> = lib
        .shares(&near)
        .into_iter()
        .filter(|(row, _)| may(*row))
        .map(|(row, share)| (share * ((share + 0.005) / (usual(row) + 0.005)).ln(), row))
        .collect();
    some.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let leads = |row: Row| {
        let facts = lib.facts(row);
        colors & !facts.colors == 0 && facts.mana > 0 && kind.leads(&(lib.cards[row as usize].make)())
    };
    let some: Vec<Row> = some.into_iter().map(|(_, row)| row).filter(|row| leads(*row)).take(12).collect();
    let row = *some.get(luck.below(some.len().max(1)))?;
    let led = lib.with(&(lib.cards[row as usize].make)());
    Some((vec![row], led.into_iter().filter(|(i, _)| lib.lists[*i as usize].leads.contains(&row)).collect()))
}

/// The cards of up to two combos of two that are at home in the deck, with what is
/// in it already or with each other.
fn combos(kin: &Kin, has: &[&'static str], spells: &[(f32, Row)], most: u8) -> Vec<Row> {
    let lib = kin.lib;
    let fits: HashMap<&'static str, Row> = spells.iter().map(|(_, row)| (lib.cards[*row as usize].name, *row)).collect();
    let mut found: Vec<(f32, Vec<Row>)> = Vec::new();
    for (name, row) in fits.iter().map(|(name, row)| (*name, Some(*row))).chain(has.iter().map(|name| (*name, None))) {
        for with in bracket::makes_combos_with(name) {
            let Some(other) = fits.get(with).filter(|_| row.is_none() || name < *with) else { continue };
            let rows: Vec<Row> = row.into_iter().chain([*other]).collect();
            // One that needs only a card more counts for more.
            let at_home = rows.iter().map(|row| kin.share(*row)).sum::<f32>() + if row.is_none() { 0.4 } else { 0.0 };
            found.push((at_home, rows));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut out: Vec<Row> = Vec::new();
    for (at_home, rows) in found.into_iter().take(2) {
        let new: Vec<Row> = rows.into_iter().filter(|row| !out.contains(row)).collect();
        let names = has.iter().copied().chain(out.iter().chain(&new).map(|row| lib.cards[*row as usize].name));
        if at_home >= 0.15 && bracket::check(names).bracket <= most {
            out.extend(new);
        }
    }
    out
}

/// So many basic lands, by how often the cards of `main` ask for each color.
fn basics(colors: u8, main: &[CardFactory], many: usize) -> Vec<CardFactory> {
    let own: Vec<Color> = Color::ALL.into_iter().filter(|c| colors >> *c as u8 & 1 == 1).collect();
    if own.is_empty() {
        return vec![crate::catalog::wastes as CardFactory; many];
    }
    let mut asked = vec![1.0f32; own.len()];
    for make in main {
        for color in make().cost.colored_symbols() {
            if let Some(i) = own.iter().position(|c| *c == color) {
                asked[i] += 1.0;
            }
        }
    }
    let mut given = vec![0usize; own.len()];
    for _ in 0..many {
        let due = |i: &usize| asked[*i] / (given[*i] + 1) as f32;
        let next = (0..own.len()).max_by(|a, b| due(a).total_cmp(&due(b))).expect("a color");
        given[next] += 1;
    }
    own.iter().zip(given).flat_map(|(color, n)| vec![basic_land_factory(*color); n]).collect()
}

fn sixty(wish: &Wish, card: &CardDefinition, pool: CardPool) -> Result<Made, String> {
    const SIZE: usize = 60;
    let lib = Library::get();
    let mut luck = Luck::of(wish, card.name);
    let format = pool.format();
    let with = lib.with(card);
    let mut cards: Vec<(Row, f32)> = lib.shares(&with).into_iter().collect();
    cards.sort_by_key(|(row, _)| *row);
    let kin = Kin::of(lib, &[], FOR_SIXTY, &cards, lib.row.get(card.name).copied());
    let may = |row: Row| {
        let card = &lib.cards[row as usize];
        format.legality(card.name).is_allowed() && !card.facts().command && (wish.beyond || !crate::is_universes_beyond(card.name))
    };
    let own = mask(color_identity(card));
    let mut known: Vec<(f32, Row)> = kin
        .share
        .keys()
        .copied()
        .filter(|row| lib.cards[*row as usize].name != card.name && may(*row))
        .map(|row| {
            let facts = lib.facts(row);
            let value = 1.2 * kin.theme(row) + 0.4 * kin.share(row) + 5.0 * facts.worth[1] - 0.1 * facts.mana.saturating_sub(3) as f32;
            (value, row)
        })
        .collect();
    known.sort_by_key(|(_, row)| *row);
    known.iter_mut().for_each(|(value, _)| *value = *value * (1.0 + luck.some(0.4)) + luck.some(0.1));
    known.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let (land, spells): (Vec<_>, Vec<_>) = known.into_iter().partition(|(_, row)| lib.facts(*row).land);

    // The colors with the best nine beside it; another has to be worth its lands.
    let sets = (0u8..32).filter(|set| own & !set == 0 && set.count_ones() <= own.count_ones().max(2) && *set != 0);
    let good = |set: u8| {
        let castable = |row: Row| lib.facts(row).colors & !set == 0;
        let best: f32 = spells.iter().filter(|(_, row)| castable(*row)).take(9).map(|(value, _)| value).sum();
        best - 0.5 * set.count_ones() as f32
    };
    let colors = sets.map(|set| (good(set) + luck.some(0.3), set)).max_by(|a, b| a.0.total_cmp(&b.0)).expect("of 32 sets one").1;
    let spells: Vec<&(f32, Row)> = spells.iter().filter(|(_, row)| lib.facts(*row).colors & !colors == 0).collect();

    let copies = |name: &str| if format.legality(name) == Legality::Restricted { 1 } else { 4 };
    let mut main: Vec<CardFactory> = vec![wish.around; copies(card.name)];
    let wanted = SIZE - 24 - if card.is_land() { 0 } else { main.len() };
    let mut picked: Vec<(Row, usize)> = Vec::new();
    // Of what costs five and more few, of what costs four some.
    let mut room = [usize::MAX, 9, 6];
    let tier = |mana: u32| match mana {
        0..=3 => 0,
        4 => 1,
        _ => 2,
    };
    let has = |picked: &[(Row, usize)], is: &dyn Fn(&Facts) -> bool| picked.iter().filter(|(row, _)| is(lib.facts(*row))).map(|(_, n)| n).sum::<usize>();
    let creatures = spells.iter().take(40).filter(|(_, row)| lib.facts(*row).creature).count();
    let own_creature = if card.is_creature() { main.len() } else { 0 };
    // A deck of spells is none of creatures.
    let of_creatures = if creatures < 10 { 0 } else { 14usize.saturating_sub(own_creature) };
    let needs: [Need<Facts>; 3] =
        [(6, &|facts| facts.jobs.answers), (of_creatures, &|facts| facts.creature), (usize::MAX, &|_| true)];
    for (least, is) in needs {
        for (_, row) in &spells {
            let all: usize = picked.iter().map(|(_, n)| n).sum();
            if all >= wanted || has(&picked, is) >= least {
                break;
            }
            let (facts, name) = (lib.facts(*row), lib.cards[*row as usize].name);
            if !is(facts) || picked.iter().any(|(r, _)| r == row) {
                continue;
            }
            let usual = if facts.legendary || facts.mana > 5 { 2 } else { 4 };
            let tier = tier(facts.mana);
            let n = copies(name).min(usual).min(wanted - all).min(room[tier]);
            room[tier] -= n;
            if n > 0 {
                picked.push((*row, n));
            }
        }
    }
    let spells: usize = picked.iter().map(|(_, n)| n).sum();
    if spells + 4 < wanted {
        return Err(format!("There is too little in {} that goes with {}", pool.label(), card.name));
    }
    main.extend(picked.iter().flat_map(|(row, n)| vec![lib.cards[*row as usize].make; *n]));
    let mut special = [0, 0, 8, 12][colors.count_ones().min(3) as usize];
    for (_, row) in land {
        let (facts, name) = (lib.facts(row), lib.cards[row as usize].name);
        if special == 0 {
            break;
        }
        if (facts.taps_for & colors).count_ones() > 1 && facts.colors & !colors == 0 {
            let n = copies(name).min(special).min(SIZE - main.len());
            main.extend(vec![lib.cards[row as usize].make; n]);
            special -= n;
        }
    }
    let left = SIZE - main.len();
    main.extend(basics(colors, &main, left));
    Ok(Made { commanders: vec![], main, stars: kin.stars(picked.into_iter().map(|(row, _)| row)) })
}

// ── Telling of it ────────────────────────────────────────────────────────────

/// What a deck is made of, in a few words each: how many, and what of.
pub fn made_of(made: &Made) -> Vec<(usize, String)> {
    let defs: Vec<CardDefinition> = made.commanders.iter().chain(&made.main).map(|make| make()).collect();
    let count = |is: &dyn Fn(&CardDefinition) -> bool| defs.iter().filter(|def| is(def)).count();
    let lands = count(&|def| def.is_land());
    let jobs: Vec<Jobs> = defs.iter().map(Jobs::of).collect();
    let doing = |is: fn(&Jobs) -> bool| jobs.iter().filter(|j| is(j)).count();
    let mut out = vec![
        (lands, "lands".to_string()),
        (doing(|j| j.mana), "more that make mana or find lands".into()),
        (doing(|j| j.draws), "that draw or find cards".into()),
        (doing(|j| j.answers), "that deal with something of theirs".into()),
        (count(&|def| def.is_creature()), "creatures".into()),
    ];
    let mut types: HashMap<crate::card::CreatureType, usize> = HashMap::default();
    for def in &defs {
        for kind in &def.subtypes.creature_types {
            *types.entry(*kind).or_default() += 1;
        }
    }
    let most = types.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| format!("{:?}", b.0).cmp(&format!("{:?}", a.0))));
    if let Some((kind, n)) = most.filter(|(_, n)| *n * 2 >= out[4].0 && *n >= 12) {
        out[4].1 = format!("creatures, {n} of them {kind:?}");
    }
    out.retain(|(n, _)| *n > 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card_registry::factory_by_name;

    fn wish(name: &str, game: Game) -> Wish {
        Wish { around: factory_by_name(name).unwrap_or_else(|| panic!("{name}")), game, beyond: true, luck: 0 }
    }

    fn made(name: &str, game: Game) -> Made {
        build(wish(name, game)).unwrap_or_else(|why| panic!("{why}"))
    }

    fn defs(cards: &[CardFactory]) -> Vec<CardDefinition> {
        cards.iter().map(|make| make()).collect()
    }

    const COMMANDER: Game = Game::Command(CommanderKind::Commander, 2);

    /// A commander's deck is what it is about. ([`build`] has each checked by the rules.)
    #[test]
    fn a_commanders_deck_is_its_own_kind() {
        use crate::card::CreatureType as T;
        let of = |t: T| move |c: &CardDefinition| c.subtypes.creature_types.contains(&t);
        let goblin = of(T::Goblin);
        let elf = of(T::Elf);
        let spell = |c: &CardDefinition| c.is_instant() || c.is_sorcery();
        let enchantment = |c: &CardDefinition| c.card_types.contains(&crate::card::CardType::Enchantment);
        type Is<'a> = &'a dyn Fn(&CardDefinition) -> bool;
        let cases: [(&str, usize, Is); 4] = [
            ("Krenko, Mob Boss", 20, &goblin),
            ("Lathril, Blade of the Elves", 20, &elf),
            ("Talrand, Sky Summoner", 30, &spell),
            ("Sythis, Harvest's Hand", 25, &enchantment),
        ];
        for (name, least, is) in cases {
            let made = made(name, COMMANDER);
            assert_eq!(defs(&made.commanders)[0].name, name);
            let main = defs(&made.main);
            let n = main.iter().filter(|card| is(card)).count();
            assert!(n >= least, "{name}: {n}: {:?}", main.iter().map(|c| c.name).collect::<Vec<_>>());
        }
    }

    /// A card that can't lead a deck gets a commander, and is in the deck.
    #[test]
    fn another_card_gets_a_commander() {
        for name in ["Doubling Season", "Blood Artist", "Gaea's Cradle", "Lightning Bolt", "Sol Ring"] {
            let bracket = lowest_bracket(name).max(2);
            let made = made(name, Game::Command(CommanderKind::Commander, bracket));
            assert!(defs(&made.main).iter().any(|card| card.name == name), "{name}");
        }
    }

    /// A deck is for the bracket asked for, and has its Game Changers from three on.
    #[test]
    fn the_bracket_is_kept_to() {
        for name in ["Atraxa, Praetors' Voice", "Meren of Clan Nel Toth", "Krenko, Mob Boss"] {
            for most in 1..=5 {
                let made = made(name, Game::Command(CommanderKind::Commander, most));
                let names: Vec<&str> = defs(&made.commanders).iter().chain(&defs(&made.main)).map(|c| c.name).collect();
                let is = bracket::check(names.iter().copied());
                assert!(is.bracket <= most.max(2), "{name} for {most}: {is:?}");
                assert!(is.bracket >= most.clamp(2, 4), "{name} for {most}: {is:?}");
            }
        }
        let ring = can_be_around(&(factory_by_name("The One Ring").unwrap())(), COMMANDER);
        assert_eq!(ring, Err("The One Ring is for bracket 3 and up".into()));
    }

    /// Every format of sixty and every kind of commander has decks, each another with
    /// other luck.
    #[test]
    fn there_is_one_for_every_format() {
        let sixty = |pool| Game::Sixty(pool);
        let cases = [
            ("Goblin Guide", sixty(CardPool::Modern)),
            ("Counterspell", sixty(CardPool::Pauper)),
            ("Llanowar Elves", sixty(CardPool::Standard)),
            ("Thoughtseize", sixty(CardPool::Pioneer)),
            ("Brainstorm", sixty(CardPool::Vintage)),
            ("Krenko, Mob Boss", Game::Command(CommanderKind::Brawl, 2)),
            ("Lightning Bolt", Game::Command(CommanderKind::Oathbreaker, 2)),
            ("Crypt Rats", Game::Command(CommanderKind::Pauper, 2)),
        ];
        for (name, game) in cases {
            let names = |luck| {
                let made = build(Wish { luck, ..wish(name, game) }).unwrap_or_else(|why| panic!("{name}, {game:?}: {why}"));
                let all = defs(&made.commanders).into_iter().chain(defs(&made.main));
                let mut names: Vec<&str> = all.map(|card| card.name).collect();
                names.sort_unstable();
                names
            };
            let first = names(0);
            assert!(first.contains(&name), "{name}: {first:?}");
            assert_eq!(first, names(0), "the same again");
            assert_ne!(first, names(7), "{name}");
        }
        let guide = factory_by_name("Goblin Guide").unwrap();
        assert!(can_be_around(&guide(), sixty(CardPool::Standard)).is_err());
        assert!(can_be_around(&(factory_by_name("Forest").unwrap())(), COMMANDER).is_err());
    }

    /// Without Universes Beyond there is none of it, but for the card itself.
    #[test]
    fn universes_beyond_stays_out() {
        for name in ["Krenko, Mob Boss", "The One Ring"] {
            let game = Game::Command(CommanderKind::Commander, 4);
            let made = build(Wish { beyond: false, ..wish(name, game) }).unwrap();
            let all = defs(&made.commanders).into_iter().chain(defs(&made.main));
            let beyond: Vec<&str> = all.map(|card| card.name).filter(|card| crate::is_universes_beyond(card) && *card != name).collect();
            assert_eq!(beyond, [""; 0], "{name}");
        }
    }
}
