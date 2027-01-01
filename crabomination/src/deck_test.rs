//! A deck's test: bots play it many times against others, and what became of it is
//! kept ([`Report`]): how often it won and against whom, how often it was short of
//! lands or had nothing else, and which cards stayed in hand.

use crate::card::CardId;
use crate::decision::Decision;
use crate::fxhash::HashMap;
use crate::game::GameState;
use crate::recommend::{Pilot, wilson};
use crate::server::EvalWeights;

/// The turn of its own on which a deck should have at least [`ENOUGH_LANDS`].
pub const LANDS_BY: u32 = 4;
/// One with fewer by then is short of them: about one hand in six is.
pub const ENOUGH_LANDS: u32 = 3;
/// From this many of its turns on, a game tells whether a deck drew too many lands,
/// and how long a card has been in its hand.
const LONG_ENOUGH: u32 = 6;
/// That share of the cards it drew.
const TOO_MANY: f32 = 0.6;
/// A card that stays in hand for that many of its turns is stuck there.
pub const STUCK_FOR: u32 = 4;
/// What a bot may do in one game: enough for the longest there are.
const MOST_ACTIONS: usize = 8000;

/// How the deck did in one game.
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    /// `None`: nobody won.
    pub won: Option<bool>,
    /// How many turns it had.
    pub turns: u32,
    /// How often it drew a new hand.
    pub mulligans: usize,
    pub short_of_lands: bool,
    pub too_many_lands: bool,
    /// Every card it drew that isn't a land, and whether that got stuck.
    pub drawn: Vec<(&'static str, bool)>,
}

/// What there is to see of the deck in `seat`, noted between any two moves.
struct Notes {
    seat: usize,
    /// The turn of the game it is on, if that is one of its own, and what it had at
    /// the last look.
    turn: Option<u32>,
    turns: u32,
    lands: u32,
    short: bool,
    mulligans: usize,
    /// Each card it had in hand, in how many of its turns that was at the end.
    hand: Vec<CardId>,
    seen: HashMap<CardId, (&'static str, bool, u32)>,
}

impl Notes {
    fn of(seat: usize) -> Self {
        let seen = HashMap::default();
        Notes { seat, turn: None, turns: 0, lands: 0, short: false, mulligans: 0, hand: Vec::new(), seen }
    }

    fn look(&mut self, g: &GameState) {
        if let Some(pending) = &g.pending_decision
            && let Decision::Mulligan { player, mulligans_taken, .. } = &pending.decision
        {
            if *player == self.seat {
                self.mulligans = *mulligans_taken;
            }
            return;
        }
        let mine = (g.active_player_idx == self.seat).then_some(g.turn_number);
        if mine != self.turn {
            self.turn_over();
            self.turn = mine;
            self.turns += u32::from(mine.is_some());
        }
        self.hand.clear();
        for c in g.players[self.seat].hand.iter() {
            self.hand.push(c.id);
            self.seen.entry(c.id).or_insert((c.definition.name, c.definition.is_land(), 0));
        }
        self.lands = g.battlefield.iter().filter(|c| c.controller == self.seat && c.definition.is_land()).count() as u32;
    }

    /// The turn it was on is over, if that was one of its own.
    fn turn_over(&mut self) {
        if self.turn.take().is_none() {
            return;
        }
        self.short |= self.turns == LANDS_BY && self.lands < ENOUGH_LANDS;
        for id in &self.hand {
            if let Some((.., turns)) = self.seen.get_mut(id) {
                *turns += 1;
            }
        }
    }

    fn game(mut self, winner: Option<usize>) -> Game {
        self.turn_over();
        let lands = self.seen.values().filter(|(_, land, _)| *land).count();
        let spells = self.seen.values().filter(|(_, land, _)| !land);
        let mut drawn: Vec<_> = spells.map(|(name, _, turns)| (*name, *turns >= STUCK_FOR)).collect();
        drawn.sort_unstable();
        Game {
            won: winner.map(|seat| seat == self.seat),
            turns: self.turns,
            mulligans: self.mulligans,
            short_of_lands: self.short,
            too_many_lands: self.turns >= LONG_ENOUGH && lands as f32 >= TOO_MANY * self.seen.len() as f32,
            drawn,
        }
    }
}

/// Bots play the game `state`, which has been dealt, for every seat, and the deck to be
/// tested is in `seat`. Whoever goes first is drawn. The same `seed`, the same game.
pub fn play(mut state: GameState, seat: usize, seed: u64) -> Game {
    let seats = state.players.len();
    let weights = if seats > 2 { EvalWeights::commander() } else { EvalWeights::default().with_fra_fixes() };
    state.rng.reseed(seed.rotate_left(17));
    state.roll_for_first_turn();
    let mut notes = Notes::of(seat);
    let pilots = vec![Pilot::Scored(weights); seats];
    let mut look = |g: &GameState| notes.look(g);
    let outcome = crate::pod::play_pod_game_observed(&state, &pilots, MOST_ACTIONS, seed, None, None, Some(&mut look));
    notes.game(outcome.winner)
}

/// Games won, of how many.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Won {
    pub won: u32,
    pub of: u32,
}

impl Won {
    pub fn add(&mut self, won: bool) {
        self.won += u32::from(won);
        self.of += 1;
    }

    pub fn share(self) -> f64 {
        f64::from(self.won) / f64::from(self.of.max(1))
    }
}

/// How all its games went.
#[derive(Debug, Clone, Default)]
pub struct Report {
    seats: usize,
    all: Won,
    undecided: u32,
    turns: u32,
    mulligans: usize,
    /// Those in which it was short of lands, and in which it drew too many.
    short: Won,
    flooded: Won,
    /// Against, or with, each of the other decks.
    against: Vec<(String, Won)>,
    /// How often each card was drawn, and how often it got stuck.
    cards: HashMap<&'static str, (u32, u32)>,
}

impl Report {
    /// Of games for so many.
    pub fn new(seats: usize) -> Self {
        Report { seats, ..Self::default() }
    }

    /// Another game, against these.
    pub fn add(&mut self, others: &[String], game: &Game) {
        for (name, stuck) in &game.drawn {
            let (drawn, times) = self.cards.entry(name).or_default();
            *drawn += 1;
            *times += u32::from(*stuck);
        }
        self.turns += game.turns;
        self.mulligans += game.mulligans;
        let Some(won) = game.won else {
            self.undecided += 1;
            return;
        };
        self.all.add(won);
        if game.short_of_lands {
            self.short.add(won);
        }
        if game.too_many_lands {
            self.flooded.add(won);
        }
        for name in others {
            match self.against.iter_mut().find(|(of, _)| of == name) {
                Some((_, record)) => record.add(won),
                None => {
                    let mut record = Won::default();
                    record.add(won);
                    self.against.push((name.clone(), record));
                }
            }
        }
    }

    /// All of them, with those that nobody won.
    pub fn games(&self) -> u32 {
        self.all.of + self.undecided
    }

    pub fn undecided(&self) -> u32 {
        self.undecided
    }

    /// Those that someone won.
    pub fn wins(&self) -> Won {
        self.all
    }

    /// Between what its true share of wins is, 19 times out of 20.
    pub fn range(&self) -> (f64, f64) {
        wilson(self.all.won, self.all.of, 1.96)
    }

    /// The share that every deck at such a table would win if all were as good.
    pub fn even(&self) -> f64 {
        1.0 / self.seats.max(1) as f64
    }

    pub fn mean_turns(&self) -> f64 {
        f64::from(self.turns) / f64::from(self.games().max(1))
    }

    /// How many new hands it drew, a game.
    pub fn mean_mulligans(&self) -> f64 {
        self.mulligans as f64 / f64::from(self.games().max(1))
    }

    /// The games in which it was short of lands on its turn [`LANDS_BY`].
    pub fn short_of_lands(&self) -> Won {
        self.short
    }

    /// The games in which it drew little else.
    pub fn too_many_lands(&self) -> Won {
        self.flooded
    }

    /// How it did in the games with each other deck, the worst first. Two with the same
    /// share stand by how sure that is.
    pub fn matchups(&self) -> Vec<(&str, Won)> {
        let mut all: Vec<_> = self.against.iter().map(|(name, won)| (name.as_str(), *won)).collect();
        all.sort_by(|a, b| a.1.share().total_cmp(&b.1.share()).then(b.1.of.cmp(&a.1.of)).then(a.0.cmp(b.0)));
        all
    }

    /// The cards that got stuck in hand most, of those that were drawn often enough to
    /// say so: the name, how often that was, and out of how many times. At least one in
    /// three times.
    pub fn stuck(&self) -> Vec<(&'static str, u32, u32)> {
        let enough = (self.games() / 20).max(4);
        let mut all: Vec<_> = self
            .cards
            .iter()
            .filter(|(_, (drawn, stuck))| *drawn >= enough && stuck * 3 >= *drawn)
            .map(|(name, (drawn, stuck))| (*name, *stuck, *drawn))
            .collect();
        let share = |(_, stuck, drawn): &(&str, u32, u32)| f64::from(*stuck) / f64::from(*drawn);
        all.sort_by(|a, b| share(b).total_cmp(&share(a)).then(b.2.cmp(&a.2)).then(a.0.cmp(b.0)));
        all
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::seq::SliceRandom;

    use super::*;
    use crate::catalog;
    use crate::cube::{CardFactory, card_arc};
    use crate::player::Player;

    /// The same `seed`, the same shuffles: what is made of the games depends on them.
    fn deal(decks: [&[(CardFactory, usize)]; 2], seed: u64) -> GameState {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        let mut state = GameState::new(vec![Player::new(0, "A"), Player::new(1, "B")]);
        for (seat, deck) in decks.into_iter().enumerate() {
            let mut cards: Vec<_> = deck.iter().flat_map(|(f, n)| std::iter::repeat_n(card_arc(*f), *n)).collect();
            cards.shuffle(&mut rng);
            for card in cards {
                state.add_card_to_library(seat, card);
            }
        }
        state
    }

    /// Bears beat a deck that can't cast anything, which is short of lands every time,
    /// has its cards stuck, and with the same seed the same thing happens again.
    #[test]
    fn a_deck_is_tested() {
        let bears: &[(CardFactory, usize)] = &[(catalog::forest, 24), (catalog::grizzly_bears, 36)];
        let landless: &[(CardFactory, usize)] = &[(catalog::forest, 1), (catalog::serra_angel, 59)];
        let (mut good, mut bad) = (Report::new(2), Report::new(2));
        for seed in 0..6 {
            let dealt = deal([bears, landless], seed);
            let game = play(dealt.clone(), 0, seed);
            assert_eq!(game, play(dealt, 0, seed));
            good.add(&["Angels".into()], &game);
            bad.add(&["Bears".into()], &play(deal([bears, landless], seed), 1, seed));
        }
        assert_eq!((good.wins(), bad.wins()), (Won { won: 6, of: 6 }, Won { won: 0, of: 6 }));
        assert_eq!(good.matchups(), [("Angels", Won { won: 6, of: 6 })]);
        assert!(good.range().0 > 0.5 && good.range().1 > 0.999, "{:?}", good.range());
        assert_eq!(bad.short_of_lands(), Won { won: 0, of: 6 });
        assert!(good.mean_turns() > 3.0);
        let stuck = bad.stuck();
        assert_eq!((stuck.len(), stuck[0].0), (1, "Serra Angel"), "{stuck:?}");
        assert!(stuck[0].1 * 2 > stuck[0].2, "{stuck:?}");
        assert!(good.stuck().is_empty(), "{:?}", good.stuck());
    }

    #[test]
    fn a_report_puts_the_worst_first() {
        let mut report = Report::new(4);
        let game = |won| Game {
            won,
            turns: 8,
            mulligans: 1,
            short_of_lands: won == Some(false),
            too_many_lands: false,
            drawn: vec![("Shock", won.is_none()), ("Counterspell", true)],
        };
        let others = |names: [&str; 3]| names.map(String::from).to_vec();
        report.add(&others(["A", "B", "C"]), &game(Some(true)));
        report.add(&others(["A", "B", "D"]), &game(Some(false)));
        report.add(&others(["A", "D", "C"]), &game(Some(false)));
        report.add(&others(["A", "D", "C"]), &game(None));
        assert_eq!((report.games(), report.undecided(), report.wins()), (4, 1, Won { won: 1, of: 3 }));
        let worst: Vec<_> = report.matchups().into_iter().map(|(name, won)| (name, won.won, won.of)).collect();
        assert_eq!(worst, [("D", 0, 2), ("A", 1, 3), ("B", 1, 2), ("C", 1, 2)]);
        assert_eq!(report.short_of_lands(), Won { won: 0, of: 2 });
        assert_eq!(report.stuck(), [("Counterspell", 4, 4)]);
        assert_eq!((report.even(), report.mean_mulligans()), (0.25, 1.0));
    }
}
