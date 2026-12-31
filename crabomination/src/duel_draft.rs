//! Drafts for two, who take turns rather than pass packs.
//!
//! *Winston*: ninety cards in a stack, and three piles that begin with one. On
//! your turn look at the first pile: take it, or put a card from the stack on it
//! and look at the next. Whoever takes none of them gets the top card unseen.
//!
//! *Grid*: nine cards at a time face up in three rows of three. One player takes
//! a row or a column, the other then what is left of another, and the rest is
//! gone. Who goes first alternates.
//!
//! What a player can do is numbered: in Winston [`TAKE`] or [`PASS`], in a grid
//! the rows from 0 and then the columns from 3.

use rand::Rng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use crate::cube::{CardFactory, card_def};
use crate::draft::{DraftPool, score_card_for_seat};

/// How a table drafts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum DraftStyle {
    /// Eight players, or bots, pass packs around.
    #[default]
    Booster,
    Winston,
    Grid,
}

impl DraftStyle {
    pub const ALL: [DraftStyle; 3] = [DraftStyle::Booster, DraftStyle::Winston, DraftStyle::Grid];

    pub fn label(self) -> &'static str {
        match self {
            DraftStyle::Booster => "Booster",
            DraftStyle::Winston => "Winston",
            DraftStyle::Grid => "Grid",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            DraftStyle::Booster => "Eight at the table pass packs around, and take a card from each.",
            DraftStyle::Winston => {
                "For two: three face-down piles that grow. Look at one and take it, or leave it and look at the next."
            }
            DraftStyle::Grid => "For two: nine cards face up at a time. Take a row or a column, then the other one does.",
        }
    }

    /// Whether it is one of those that two play by themselves.
    pub fn is_duel(self) -> bool {
        self != DraftStyle::Booster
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
}

pub struct DuelDraft {
    pub style: DraftStyle,
    /// The last is on top. In a grid draft the grids that are to come.
    stack: Vec<CardFactory>,
    piles: Vec<Vec<CardFactory>>,
    grid: Vec<Option<CardFactory>>,
    /// Whose turn it is; the pile they look at.
    turn: usize,
    at: usize,
    /// Grid: who took first from this one.
    first: usize,
    pub picks: [Vec<CardFactory>; 2],
    /// Counts the moves, from 1.
    step: u32,
    last: Option<LastMove>,
}

/// A [`DuelDraft`] by the names of its cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDuel {
    style: DraftStyle,
    stack: Vec<String>,
    piles: Vec<Vec<String>>,
    /// `""` where a card is gone.
    grid: Vec<String>,
    turn: usize,
    at: usize,
    first: usize,
    picks: [Vec<String>; 2],
    step: u32,
    last: Option<LastMove>,
}

impl SavedDuel {
    pub fn style(&self) -> DraftStyle {
        self.style
    }
}

/// It as one of the two sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuelView {
    pub style: DraftStyle,
    /// The viewer is to move.
    pub yours: bool,
    /// Winston: how many cards are in each pile, which is being looked at, and
    /// what is in it if the viewer does.
    pub piles: Vec<usize>,
    pub at: usize,
    pub cards: Vec<String>,
    /// How many are left in the stack, or grids after this one.
    pub left: usize,
    /// The nine cards, `""` where one is gone.
    pub grid: Vec<String>,
    /// How many cards the other one has, and which in a grid draft, where all is
    /// face up.
    pub their_count: usize,
    pub theirs: Vec<String>,
    /// From the viewer's side: seat 0 is them.
    pub last: Option<LastMove>,
}

fn names(cards: &[CardFactory]) -> Vec<String> {
    cards.iter().map(|make| card_def(*make).name.to_string()).collect()
}

impl DuelDraft {
    /// `pool`: the cards `kind` draws its packs from.
    pub fn new<R: Rng>(style: DraftStyle, kind: DraftPool, pool: &[CardFactory], rng: &mut R) -> Self {
        let many = if style == DraftStyle::Grid { GRIDS * GRID } else { STACK };
        let mut stack: Vec<CardFactory> = Vec::new();
        while stack.len() < many {
            let had = stack.len();
            match kind {
                DraftPool::Own => {
                    let dealt = stack.clone();
                    stack.extend(crate::own_cube::pile(pool, &dealt, many - had, rng));
                }
                _ => stack.extend(kind.generate_pack(pool, rng)),
            }
            if stack.len() == had {
                break;
            }
        }
        stack.shuffle(rng);
        stack.truncate(many);
        let turn = rand::RngExt::random_range(rng, 0..2);
        let mut draft = Self {
            style,
            stack,
            piles: Vec::new(),
            grid: Vec::new(),
            turn,
            at: 0,
            first: turn,
            picks: [Vec::new(), Vec::new()],
            step: 1,
            last: None,
        };
        match style {
            DraftStyle::Grid => draft.lay(),
            _ => draft.piles = (0..PILES).filter_map(|_| draft.stack.pop()).map(|card| vec![card]).collect(),
        }
        draft
    }

    /// The next nine cards.
    fn lay(&mut self) {
        self.grid = self.stack.split_off(self.stack.len().saturating_sub(GRID)).into_iter().map(Some).collect();
    }

    /// Whose turn it is. `None`: it is over.
    pub fn turn(&self) -> Option<usize> {
        let goes_on = match self.style {
            DraftStyle::Grid => !self.grid.is_empty(),
            _ => self.piles.iter().any(|pile| !pile.is_empty()) || !self.stack.is_empty(),
        };
        goes_on.then_some(self.turn)
    }

    /// Which move is next, from 1.
    pub fn step(&self) -> u32 {
        self.step
    }

    /// The cards of a row or column that are still there.
    fn left_in(&self, way: usize) -> Vec<CardFactory> {
        line(way).into_iter().filter_map(|at| *self.grid.get(at)?).collect()
    }

    /// Whether whoever's turn it is can do `choice`.
    pub fn can(&self, choice: usize) -> bool {
        self.turn().is_some()
            && match self.style {
                DraftStyle::Grid => choice < 6 && !self.left_in(choice).is_empty(),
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
        if self.style == DraftStyle::Grid {
            let cards = self.left_in(choice);
            self.last = Some(LastMove::Line { seat, way: choice, cards: names(&cards) });
            self.picks[seat].extend(cards);
            line(choice).into_iter().for_each(|at| self.grid[at] = None);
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
        let scores = worth(&self.piles[self.at]);
        let good = scores.iter().filter(|score| **score >= GOOD).count();
        // The later the pile, the less there is to hope for from the next.
        let enough = [2, 2, 1][self.at.min(2)];
        if good >= enough || scores.len() >= 4 && good >= 1 || !self.can(PASS) { TAKE } else { PASS }
    }

    pub fn view(&self, seat: usize) -> DuelView {
        let yours = self.turn() == Some(seat);
        let grid = self.style == DraftStyle::Grid;
        let theirs = &self.picks[1 - seat];
        let mut last = self.last.clone();
        if let Some(LastMove::Pile { seat: by, .. } | LastMove::Unseen { seat: by } | LastMove::Line { seat: by, .. }) =
            &mut last
        {
            *by = usize::from(*by != seat);
        }
        DuelView {
            style: self.style,
            yours,
            piles: self.piles.iter().map(Vec::len).collect(),
            at: self.at,
            cards: if yours && !grid { names(&self.piles[self.at]) } else { Vec::new() },
            left: if grid { self.stack.len() / GRID } else { self.stack.len() },
            grid: self.grid.iter().map(|card| card.map_or(String::new(), |make| card_def(make).name.into())).collect(),
            their_count: theirs.len(),
            theirs: if grid { names(theirs) } else { Vec::new() },
            last,
        }
    }

    pub fn save(&self) -> SavedDuel {
        SavedDuel {
            style: self.style,
            stack: names(&self.stack),
            piles: self.piles.iter().map(|pile| names(pile)).collect(),
            grid: self.view(0).grid,
            turn: self.turn,
            at: self.at,
            first: self.first,
            picks: [names(&self.picks[0]), names(&self.picks[1])],
            step: self.step,
            last: self.last.clone(),
        }
    }

    /// As it was `saved`. `None` if this version of the game doesn't have all of
    /// its cards, or it was no draft.
    pub fn restore(saved: &SavedDuel) -> Option<Self> {
        let one = |name: &String| crate::card_registry::factory_by_name(name);
        let cards = |names: &Vec<String>| names.iter().map(one).collect::<Option<Vec<_>>>();
        let grid = saved.grid.iter().map(|name| if name.is_empty() { Some(None) } else { one(name).map(Some) });
        let fits = match saved.style {
            DraftStyle::Booster => false,
            // Nobody looks at a pile once they are all gone.
            DraftStyle::Winston => {
                saved.piles.len() == PILES && (saved.at < PILES || saved.stack.is_empty() && saved.piles.iter().all(Vec::is_empty))
            }
            DraftStyle::Grid => matches!(saved.grid.len(), 0 | GRID),
        };
        if !fits || saved.turn > 1 || saved.first > 1 {
            return None;
        }
        Some(Self {
            style: saved.style,
            stack: cards(&saved.stack)?,
            piles: saved.piles.iter().map(cards).collect::<Option<_>>()?,
            grid: grid.collect::<Option<_>>()?,
            turn: saved.turn,
            at: saved.at,
            first: saved.first,
            picks: [cards(&saved.picks[0])?, cards(&saved.picks[1])?],
            step: saved.step,
            last: saved.last.clone(),
        })
    }
}

/// What a card scores that a bot is glad to have.
const GOOD: i32 = 8;

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn begun(style: DraftStyle, seed: u64) -> DuelDraft {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        DuelDraft::new(style, DraftPool::Cube, &DraftPool::Cube.factories(), &mut rng)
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
        assert_eq!((draft.view(me).grid.len(), draft.view(me).left), (9, 17));
        assert!(draft.act(1), "the middle row");
        assert!(!draft.can(1) && !draft.act(1), "it is gone");
        assert!(draft.act(3), "the first column has two left");
        assert_eq!([me, 1 - me].map(|seat| draft.picks[seat].len()), [3, 2]);
        assert_eq!((draft.turn(), draft.view(me).left), (Some(1 - me), 16), "the other one goes first now");
        assert_eq!(draft.view(me).theirs.len(), 2);
    }

    #[test]
    fn two_bots_draft_a_deck_each_and_a_saved_draft_goes_on_the_same() {
        for (style, seed) in [(DraftStyle::Winston, 3), (DraftStyle::Winston, 4), (DraftStyle::Grid, 5)] {
            let mut draft = begun(style, seed);
            let mut moves = 0;
            while draft.turn().is_some() {
                if moves == 20 {
                    let text = serde_json::to_string(&draft.save()).unwrap();
                    draft = DuelDraft::restore(&serde_json::from_str(&text).unwrap()).unwrap();
                }
                assert!(draft.act(draft.bot_choice()), "{style:?}");
                moves += 1;
                assert_eq!(draft.step(), moves + 1);
            }
            let counts = draft.picks.each_ref().map(Vec::len);
            assert!(counts.iter().all(|n| *n >= 30), "{style:?}: {counts:?}");
            if style == DraftStyle::Winston {
                assert_eq!(counts[0] + counts[1], STACK, "every card goes to one of them");
            }
        }
    }
}
