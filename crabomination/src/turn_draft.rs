//! Drafts whose players take turns rather than pass packs.
//!
//! *Winston*, for two: ninety cards in a stack, and three piles that begin with one. On
//! your turn look at the first pile: take it, or put a card from the stack on it
//! and look at the next. Whoever takes none of them gets the top card unseen.
//!
//! *Grid*, for two: nine cards at a time face up in three rows of three. One player takes
//! a row or a column, the other then what is left of another, and the rest is
//! gone. Who goes first alternates.
//!
//! *Rochester*, for up to four: a pack at a time lies open, and they take a card
//! each, once around and back again, until it is gone. Each opens three.
//!
//! *Rotisserie*, for up to four: everything there is lies open from the start,
//! and they take a card each, around and back, until they have enough.
//!
//! What a player can do is numbered: in Winston [`TAKE`] or [`PASS`], in a grid
//! the rows from 0 and then the columns from 3, and otherwise the card's place.

use rand::Rng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use crate::cube::{CardFactory, card_def};
use crate::draft::{DraftPool, PACK_SIZE, score_card_for_seat};

/// How a table drafts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum DraftStyle {
    /// Eight players, or bots, pass packs around.
    #[default]
    Booster,
    Winston,
    Grid,
    Rochester,
    Rotisserie,
}

impl DraftStyle {
    pub const ALL: [DraftStyle; 5] =
        [DraftStyle::Booster, DraftStyle::Rochester, DraftStyle::Rotisserie, DraftStyle::Winston, DraftStyle::Grid];

    pub fn label(self) -> &'static str {
        match self {
            DraftStyle::Booster => "Booster",
            DraftStyle::Winston => "Winston",
            DraftStyle::Grid => "Grid",
            DraftStyle::Rochester => "Rochester",
            DraftStyle::Rotisserie => "Rotisserie",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            DraftStyle::Booster => "Eight at the table pass packs around, and take a card from each.",
            DraftStyle::Winston => {
                "For two: three face-down piles that grow. Look at one and take it, or leave it and look at the next."
            }
            DraftStyle::Grid => "For two: nine cards face up at a time. Take a row or a column, then the other one does.",
            DraftStyle::Rochester => {
                "For two to four: one open pack at a time. Take a card each in turn until it is gone, and see what the others take."
            }
            DraftStyle::Rotisserie => {
                "For two to four: every card lies face up from the start. Take one each in turn, around and back."
            }
        }
    }

    /// Whether its players take turns, and see everything.
    pub fn takes_turns(self) -> bool {
        self != DraftStyle::Booster
    }

    /// How many can draft that way. Bots fill up a [`Self::Booster`] draft.
    pub fn seats(self) -> std::ops::RangeInclusive<usize> {
        match self {
            DraftStyle::Booster => 2..=crate::draft::POD_SIZE,
            DraftStyle::Winston | DraftStyle::Grid => 2..=2,
            DraftStyle::Rochester | DraftStyle::Rotisserie => 2..=4,
        }
    }
}

pub const TAKE: usize = 0;
pub const PASS: usize = 1;

/// How many cards a Winston draft has, how many grids the other, and how many
/// cards there are in one.
const STACK: usize = 90;
const GRIDS: usize = 18;
const GRID: usize = 9;
const PILES: usize = 3;
/// How many packs each player of a Rochester draft opens.
const PACKS: usize = 3;
/// How many cards each player of a Rotisserie draft takes, and how many there are
/// for each.
const ENOUGH: usize = 45;
const CHOICE: usize = 60;

/// The places of a row or a column.
pub fn line(way: usize) -> [usize; 3] {
    if way < 3 { [0, 1, 2].map(|i| way * 3 + i) } else { [0, 1, 2].map(|i| i * 3 + way - 3) }
}

/// What the one who last moved did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LastMove {
    /// Winston: this pile, from 0, with so many cards.
    Pile { seat: usize, pile: usize, cards: usize },
    /// Winston: none of them, so the top card.
    Unseen { seat: usize },
    /// Grid.
    Line { seat: usize, way: usize, cards: Vec<String> },
    /// One that lay open.
    Card { seat: usize, card: String },
}

impl LastMove {
    fn seat(&mut self) -> &mut usize {
        let (Self::Pile { seat, .. } | Self::Unseen { seat } | Self::Line { seat, .. } | Self::Card { seat, .. }) = self;
        seat
    }
}

pub struct TurnDraft {
    pub style: DraftStyle,
    /// The last is on top. In a grid draft the grids that are to come.
    stack: Vec<CardFactory>,
    /// Winston's three, or the packs of a Rochester draft that are to come.
    piles: Vec<Vec<CardFactory>>,
    /// What lies open.
    open: Vec<Option<CardFactory>>,
    /// Whose turn it is; the pile they look at.
    turn: usize,
    at: usize,
    /// Who took first from what lies open.
    first: usize,
    pub picks: Vec<Vec<CardFactory>>,
    /// Counts the moves, from 1.
    step: u32,
    last: Option<LastMove>,
}

/// A [`TurnDraft`] by the names of its cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTurns {
    style: DraftStyle,
    stack: Vec<String>,
    piles: Vec<Vec<String>>,
    /// `""` where a card is gone.
    open: Vec<String>,
    turn: usize,
    at: usize,
    first: usize,
    picks: Vec<Vec<String>>,
    step: u32,
    last: Option<LastMove>,
}

impl SavedTurns {
    pub fn style(&self) -> DraftStyle {
        self.style
    }
}

/// It as one of them sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnView {
    pub style: DraftStyle,
    /// The viewer is to move.
    pub yours: bool,
    /// Whose turn it is, by how far they sit after the viewer.
    pub turn: usize,
    /// Winston: how many cards are in each pile, which is being looked at, and
    /// what is in it if the viewer does.
    pub piles: Vec<usize>,
    pub at: usize,
    pub cards: Vec<String>,
    /// How many are left in the stack, or grids or packs after this one.
    pub left: usize,
    /// What lies open, `""` where a card is gone.
    pub open: Vec<String>,
    /// What the others have, from who sits after the viewer.
    pub others: Vec<Hand>,
    /// From the viewer's side: seat 0 is them.
    pub last: Option<LastMove>,
}

/// What another player has taken: how many cards and, where they lay open, which.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hand {
    pub count: usize,
    pub cards: Vec<String>,
}

fn names(cards: &[CardFactory]) -> Vec<String> {
    cards.iter().map(|make| card_def(*make).name.to_string()).collect()
}

impl TurnDraft {
    /// For so many `seats`. `pool`: the cards `kind` draws its packs from.
    pub fn new<R: Rng>(style: DraftStyle, seats: usize, kind: DraftPool, pool: &[CardFactory], rng: &mut R) -> Self {
        let turn = rand::RngExt::random_range(rng, 0..seats);
        let mut draft = Self {
            style,
            stack: Vec::new(),
            piles: Vec::new(),
            open: Vec::new(),
            turn,
            at: 0,
            first: turn,
            picks: vec![Vec::new(); seats],
            step: 1,
            last: None,
        };
        let all = |packs: Vec<Vec<CardFactory>>, many: usize, rng: &mut R| {
            let mut cards = packs.concat();
            cards.shuffle(rng);
            cards.truncate(many);
            cards
        };
        match style {
            DraftStyle::Grid => {
                draft.stack = all(packs(kind, pool, GRIDS * GRID, rng), GRIDS * GRID, rng);
                draft.lay();
            }
            DraftStyle::Rochester => {
                draft.piles = packs(kind, pool, PACKS * seats * PACK_SIZE, rng);
                draft.piles.truncate(PACKS * seats);
                draft.lay();
            }
            DraftStyle::Rotisserie => {
                let mut cards = different(kind, pool, CHOICE * seats, rng);
                cards.sort_by_cached_key(|card| place_of(card_def(*card)));
                draft.open = cards.into_iter().map(Some).collect();
            }
            DraftStyle::Winston | DraftStyle::Booster => {
                draft.stack = all(packs(kind, pool, STACK, rng), STACK, rng);
                draft.piles = (0..PILES).filter_map(|_| draft.stack.pop()).map(|card| vec![card]).collect();
            }
        }
        draft
    }

    /// The next nine cards, or the next pack.
    fn lay(&mut self) {
        let next = match self.style {
            DraftStyle::Rochester => self.piles.pop().unwrap_or_default(),
            _ => self.stack.split_off(self.stack.len().saturating_sub(GRID)),
        };
        self.open = next.into_iter().map(Some).collect();
    }

    /// Whose turn it is. `None`: it is over.
    pub fn turn(&self) -> Option<usize> {
        let goes_on = match self.style {
            DraftStyle::Grid => !self.open.is_empty(),
            DraftStyle::Rochester => self.lie_open() > 0,
            DraftStyle::Rotisserie => self.lie_open() > 0 && self.picks[self.turn].len() < ENOUGH,
            _ => self.piles.iter().any(|pile| !pile.is_empty()) || !self.stack.is_empty(),
        };
        goes_on.then_some(self.turn)
    }

    fn lie_open(&self) -> usize {
        self.open.iter().flatten().count()
    }

    /// Who takes a card after so many have been taken from what lies open: they go
    /// around and back again.
    fn after(&self, taken: usize) -> usize {
        let seats = self.picks.len();
        let (round, place) = (taken / seats, taken % seats);
        let place = if round.is_multiple_of(2) { place } else { seats - 1 - place };
        (self.first + place) % seats
    }

    /// Which move is next, from 1.
    pub fn step(&self) -> u32 {
        self.step
    }

    /// The cards of a row or column that are still there.
    fn left_in(&self, way: usize) -> Vec<CardFactory> {
        line(way).into_iter().filter_map(|at| *self.open.get(at)?).collect()
    }

    /// Whether whoever's turn it is can do `choice`.
    pub fn can(&self, choice: usize) -> bool {
        self.turn().is_some()
            && match self.style {
                DraftStyle::Grid => choice < 6 && !self.left_in(choice).is_empty(),
                DraftStyle::Rochester | DraftStyle::Rotisserie => self.open.get(choice).is_some_and(Option::is_some),
                _ => choice == TAKE || choice == PASS && (!self.stack.is_empty() || self.piles[self.at + 1..].iter().any(|p| !p.is_empty())),
            }
    }

    /// Whoever's turn it is does `choice`. Not if they can't.
    pub fn act(&mut self, choice: usize) -> bool {
        if !self.can(choice) {
            return false;
        }
        self.step += 1;
        let seat = self.turn;
        if matches!(self.style, DraftStyle::Rochester | DraftStyle::Rotisserie) {
            let card = self.open[choice].take().expect("it can be taken");
            self.last = Some(LastMove::Card { seat, card: card_def(card).name.into() });
            self.picks[seat].push(card);
            self.turn = self.after(self.open.len() - self.lie_open());
            if self.style == DraftStyle::Rotisserie {
                return true;
            }
            match self.lie_open() {
                0 => {
                    self.first = (self.first + 1) % self.picks.len();
                    self.turn = self.first;
                    self.lay();
                }
                // The last card of a pack is nobody's choice.
                1 => return self.act(self.open.iter().position(Option::is_some).unwrap_or(0)),
                _ => {}
            }
            return true;
        }
        if self.style == DraftStyle::Grid {
            let cards = self.left_in(choice);
            self.last = Some(LastMove::Line { seat, way: choice, cards: names(&cards) });
            self.picks[seat].extend(cards);
            line(choice).into_iter().for_each(|at| self.open[at] = None);
            if seat == self.first {
                self.turn = 1 - seat;
                // Two rows or columns can't have it all, so there is one for them.
            } else {
                self.first = 1 - self.first;
                self.turn = self.first;
                self.lay();
            }
            return true;
        }
        if choice == TAKE {
            let new: Vec<CardFactory> = self.stack.pop().into_iter().collect();
            let cards = std::mem::replace(&mut self.piles[self.at], new);
            self.last = Some(LastMove::Pile { seat, pile: self.at, cards: cards.len() });
            self.picks[seat].extend(cards);
            self.pass_turn();
            return true;
        }
        let next = self.stack.pop();
        self.piles[self.at].extend(next);
        self.at += 1;
        self.skip_empty();
        if self.at >= PILES {
            self.last = Some(LastMove::Unseen { seat });
            let unseen = self.stack.pop();
            self.picks[seat].extend(unseen);
            self.pass_turn();
        }
        true
    }

    /// A pile that is gone for good isn't there to look at.
    fn skip_empty(&mut self) {
        while self.piles.get(self.at).is_some_and(Vec::is_empty) {
            self.at += 1;
        }
    }

    fn pass_turn(&mut self) {
        self.turn = 1 - self.turn;
        self.at = 0;
        self.skip_empty();
    }

    /// What a bot does whose turn it is.
    pub fn bot_choice(&self) -> usize {
        let own = &self.picks[self.turn];
        let worth = |cards: &[CardFactory]| cards.iter().map(|card| score_card_for_seat(*card, own)).collect::<Vec<i32>>();
        if self.style == DraftStyle::Grid {
            // Each card more is worth having, even one it won't play.
            let value = |way: &usize| worth(&self.left_in(*way)).into_iter().map(|score| score.max(0) + 3).sum::<i32>();
            return (0..6).filter(|way| self.can(*way)).max_by_key(|way| (value(way), std::cmp::Reverse(*way))).unwrap_or(0);
        }
        if matches!(self.style, DraftStyle::Rochester | DraftStyle::Rotisserie) {
            let there = self.open.iter().enumerate().filter_map(|(at, card)| Some((at, (*card)?)));
            let best = there.max_by_key(|(at, card)| (score_card_for_seat(*card, own), std::cmp::Reverse(*at)));
            return best.map_or(0, |(at, _)| at);
        }
        let scores = worth(&self.piles[self.at]);
        let good = scores.iter().filter(|score| **score >= GOOD).count();
        // The later the pile, the less there is to hope for from the next.
        let enough = [2, 2, 1][self.at.min(2)];
        if good >= enough || scores.len() >= 4 && good >= 1 || !self.can(PASS) { TAKE } else { PASS }
    }

    pub fn view(&self, seat: usize) -> TurnView {
        let yours = self.turn() == Some(seat);
        let winston = self.style == DraftStyle::Winston;
        let seats = self.picks.len();
        let from_here = |other: usize| (other + seats - seat) % seats;
        let mut last = self.last.clone();
        if let Some(last) = &mut last {
            *last.seat() = from_here(*last.seat());
        }
        let hand = |cards: &Vec<CardFactory>| Hand { count: cards.len(), cards: if winston { Vec::new() } else { names(cards) } };
        TurnView {
            style: self.style,
            yours,
            turn: from_here(self.turn),
            piles: if winston { self.piles.iter().map(Vec::len).collect() } else { Vec::new() },
            at: self.at,
            cards: if yours && winston { names(&self.piles[self.at]) } else { Vec::new() },
            left: match self.style {
                DraftStyle::Grid => self.stack.len() / GRID,
                DraftStyle::Rochester => self.piles.len(),
                _ => self.stack.len(),
            },
            open: self.names_open(),
            others: (1..seats).map(|after| hand(&self.picks[(seat + after) % seats])).collect(),
            last,
        }
    }

    fn names_open(&self) -> Vec<String> {
        self.open.iter().map(|card| card.map_or(String::new(), |make| card_def(make).name.into())).collect()
    }

    pub fn save(&self) -> SavedTurns {
        SavedTurns {
            style: self.style,
            stack: names(&self.stack),
            piles: self.piles.iter().map(|pile| names(pile)).collect(),
            open: self.names_open(),
            turn: self.turn,
            at: self.at,
            first: self.first,
            picks: self.picks.iter().map(|cards| names(cards)).collect(),
            step: self.step,
            last: self.last.clone(),
        }
    }

    /// As it was `saved`. `None` if this version of the game doesn't have all of
    /// its cards, or it was no draft.
    pub fn restore(saved: &SavedTurns) -> Option<Self> {
        let one = |name: &String| crate::card_registry::factory_by_name(name);
        let cards = |names: &Vec<String>| names.iter().map(one).collect::<Option<Vec<_>>>();
        let open = saved.open.iter().map(|name| if name.is_empty() { Some(None) } else { one(name).map(Some) });
        let fits = match saved.style {
            DraftStyle::Booster => false,
            // Nobody looks at a pile once they are all gone.
            DraftStyle::Winston => {
                saved.piles.len() == PILES && (saved.at < PILES || saved.stack.is_empty() && saved.piles.iter().all(Vec::is_empty))
            }
            DraftStyle::Grid => matches!(saved.open.len(), 0 | GRID),
            DraftStyle::Rochester | DraftStyle::Rotisserie => true,
        };
        let seats = saved.picks.len();
        if !fits || !saved.style.seats().contains(&seats) || saved.turn >= seats || saved.first >= seats {
            return None;
        }
        Some(Self {
            style: saved.style,
            stack: cards(&saved.stack)?,
            piles: saved.piles.iter().map(cards).collect::<Option<_>>()?,
            open: open.collect::<Option<_>>()?,
            turn: saved.turn,
            at: saved.at,
            first: saved.first,
            picks: saved.picks.iter().map(cards).collect::<Option<_>>()?,
            step: saved.step,
            last: saved.last.clone(),
        })
    }
}

/// Packs with so many cards in all, or as many as there are.
fn packs<R: Rng>(kind: DraftPool, pool: &[CardFactory], many: usize, rng: &mut R) -> Vec<Vec<CardFactory>> {
    let mut packs: Vec<Vec<CardFactory>> = Vec::new();
    let mut had = 0;
    while had < many {
        let pack = match kind {
            DraftPool::Own => crate::own_cube::pile(pool, &packs.concat(), PACK_SIZE.min(many - had), rng),
            _ => kind.generate_pack(pool, rng),
        };
        if pack.is_empty() {
            break;
        }
        had += pack.len();
        packs.push(pack);
    }
    packs
}

/// So many cards, as rare as they are in packs: one of each, and more of them only if
/// there aren't as many.
fn different<R: Rng>(kind: DraftPool, pool: &[CardFactory], many: usize, rng: &mut R) -> Vec<CardFactory> {
    let mut cards: Vec<CardFactory> = Vec::new();
    let mut had = crate::fxhash::HashMap::default();
    let (mut copies, mut in_vain) = (1, 0);
    // An own cube has each card as often as it has it.
    if kind == DraftPool::Own {
        return packs(kind, pool, many, rng).concat();
    }
    while cards.len() < many {
        let before = cards.len();
        for card in kind.generate_pack(pool, rng) {
            let of_it: &mut usize = had.entry(card_def(card).name).or_default();
            if *of_it < copies && cards.len() < many {
                *of_it += 1;
                cards.push(card);
            }
        }
        in_vain = if cards.len() > before { 0 } else { in_vain + 1 };
        if in_vain > 20 {
            (copies, in_vain) = (copies + 1, 0);
        }
        if copies > many {
            break;
        }
    }
    cards
}

/// Where a card lies among all: by its colors, then what it costs.
fn place_of(def: &crate::card::CardDefinition) -> (usize, u32, &'static str) {
    // Not its color identity, which goes through all of its text: that took more of the
    // stack than a thread of the client has.
    let colors = def.printed_colors();
    let color = match colors[..] {
        [] if def.is_land() => 7,
        [] => 6,
        [one] if !def.is_land() => crate::mana::Color::ALL.iter().position(|color| *color == one).unwrap_or(0),
        _ if def.is_land() => 7,
        _ => 5,
    };
    (color, def.cost.cmc(), def.name)
}

/// What a card scores that a bot is glad to have.
const GOOD: i32 = 8;

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn begun(style: DraftStyle, seed: u64) -> TurnDraft {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        let seats = *style.seats().end();
        TurnDraft::new(style, seats, DraftPool::Cube, &DraftPool::Cube.factories(), &mut rng)
    }

    #[test]
    fn a_winston_draft_goes_as_its_rules_say() {
        let mut draft = begun(DraftStyle::Winston, 1);
        let me = draft.turn().unwrap();
        let view = draft.view(me);
        assert_eq!((view.yours, &view.piles[..], view.cards.len(), view.left), (true, &[1, 1, 1][..], 1, 87));
        assert!(draft.view(1 - me).cards.is_empty(), "nobody else sees what is in it");
        assert!(draft.act(PASS) && draft.act(PASS));
        assert_eq!((draft.turn(), draft.view(me).piles, draft.view(me).at), (Some(me), vec![2, 2, 1], 2));
        assert!(draft.act(PASS), "the top card, unseen");
        assert_eq!((draft.turn(), draft.picks[me].len(), draft.view(me).piles), (Some(1 - me), 1, vec![2, 2, 2]));
        assert_eq!(draft.view(1 - me).last, Some(LastMove::Unseen { seat: 1 }));
        assert!(draft.act(TAKE));
        assert_eq!((draft.picks[1 - me].len(), draft.view(me).piles), (2, vec![1, 2, 2]));
        assert_eq!(draft.view(me).last, Some(LastMove::Pile { seat: 1, pile: 0, cards: 2 }));
    }

    #[test]
    fn a_grid_is_shared_by_rows_and_columns() {
        let mut draft = begun(DraftStyle::Grid, 2);
        let me = draft.turn().unwrap();
        assert_eq!((draft.view(me).open.len(), draft.view(me).left), (9, 17));
        assert!(draft.act(1), "the middle row");
        assert!(!draft.can(1) && !draft.act(1), "it is gone");
        assert!(draft.act(3), "the first column has two left");
        assert_eq!([me, 1 - me].map(|seat| draft.picks[seat].len()), [3, 2]);
        assert_eq!((draft.turn(), draft.view(me).left), (Some(1 - me), 16), "the other one goes first now");
        assert_eq!(draft.view(me).others[0].cards.len(), 2);
    }

    #[test]
    fn a_pack_goes_around_and_back_and_everyone_sees_who_takes_what() {
        let mut draft = begun(DraftStyle::Rochester, 6);
        let first = draft.turn().unwrap();
        assert_eq!((draft.view(first).open.len(), draft.view(first).left), (15, 11), "three packs each");
        let mut order = Vec::new();
        for card in 0..14 {
            order.push((draft.turn().unwrap() + 4 - first) % 4);
            assert!(draft.act(card));
            // A new pack lies there after the last one.
            assert!(card == 13 || !draft.can(card), "it is gone");
        }
        assert_eq!(order, [0, 1, 2, 3, 3, 2, 1, 0, 0, 1, 2, 3, 3, 2]);
        // The last one is nobody's choice, and the next pack is another's to begin.
        assert_eq!((draft.turn(), draft.view(first).left), (Some((first + 1) % 4), 10));
        let view = draft.view(first);
        assert_eq!((view.yours, view.turn), (false, 1));
        assert_eq!(view.others.iter().map(|other| (other.count, other.cards.len())).collect::<Vec<_>>(), [(4, 4); 3]);
        assert_eq!(draft.picks[first].len(), 3);
        assert!(matches!(view.last, Some(LastMove::Card { seat: 1, .. })));
    }

    #[test]
    fn everything_lies_open_from_the_start() {
        let mut draft = begun(DraftStyle::Rotisserie, 7);
        let view = draft.view(0);
        let names: std::collections::HashSet<_> = view.open.iter().collect();
        assert_eq!((view.open.len(), names.len(), view.left), (240, 240, 0));
        while draft.turn().is_some() {
            assert!(draft.act(draft.bot_choice()));
        }
        assert!(draft.picks.iter().all(|cards| cards.len() == ENOUGH));
        assert!(!draft.can(0), "it is over");
    }

    /// Where a thread has two megabytes of stack, as the client's have. A set's cards were
    /// put in order by their color identity once, and the game was gone.
    #[test]
    fn a_table_is_laid_on_a_small_stack() {
        let lay = || {
            for style in [DraftStyle::Winston, DraftStyle::Grid, DraftStyle::Rochester, DraftStyle::Rotisserie] {
                let kind = DraftPool::Set(crate::boosters::SetCode::new("inr").unwrap());
                let mut rng = rand::rngs::StdRng::seed_from_u64(9);
                let draft = TurnDraft::new(style, 2, kind, &kind.factories(), &mut rng);
                assert!(draft.turn().is_some() && draft.can(draft.bot_choice()), "{style:?}");
            }
        };
        std::thread::Builder::new().stack_size(2 << 20).spawn(lay).unwrap().join().unwrap();
    }

    #[test]
    fn bots_draft_a_deck_each_and_a_saved_draft_goes_on_the_same() {
        let styles = [DraftStyle::Winston, DraftStyle::Winston, DraftStyle::Grid, DraftStyle::Rochester, DraftStyle::Rotisserie];
        for (style, seed) in styles.into_iter().zip(3..) {
            let mut draft = begun(style, seed);
            let mut moves = 0;
            while draft.turn().is_some() {
                if moves == 20 {
                    let text = serde_json::to_string(&draft.save()).unwrap();
                    draft = TurnDraft::restore(&serde_json::from_str(&text).unwrap()).unwrap();
                }
                assert!(draft.act(draft.bot_choice()), "{style:?}");
                moves += 1;
                assert!(style == DraftStyle::Rochester || draft.step() == moves + 1);
            }
            let counts: Vec<usize> = draft.picks.iter().map(Vec::len).collect();
            assert!(counts.iter().all(|n| *n >= 30), "{style:?}: {counts:?}");
            if style == DraftStyle::Winston {
                assert_eq!(counts[0] + counts[1], STACK, "every card goes to one of them");
            }
        }
    }
}
