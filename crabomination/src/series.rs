//! Best of three: games between the same two decks until a side has won two.
//! In between, the loser of the last game says who goes first in the next, and
//! each player may trade cards of their deck for cards of its sideboard.
//!
//! The lobby (`server::lobby`) and the client's matches against a bot both
//! play one.

use std::sync::{Arc, Mutex, OnceLock};

use rand::seq::SliceRandom;
use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::card::CardDefinition;
use crate::cube::{CardFactory, card_arc};
use crate::game::GameState;

pub type Cards = Vec<Arc<CardDefinition>>;

/// Games it takes to win the match.
pub const TO_WIN: u8 = 2;

/// How a match stands before one of its games.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    /// The games each seat has won.
    pub wins: [u8; 2],
    /// All there have been, draws too.
    pub played: u8,
    /// The seat that says who goes first in this one.
    pub chooses: usize,
}

impl Standing {
    /// Before the first game, in which `first` goes first.
    pub fn new(first: usize) -> Self {
        Self { wins: [0, 0], played: 0, chooses: first }
    }

    /// After this game, which `winner` won, or nobody. CR 103.1: its loser
    /// says who goes first in the next, and after a draw whoever did for it.
    pub fn after(mut self, winner: Option<usize>) -> Self {
        self.played += 1;
        if let Some(seat @ (0 | 1)) = winner {
            self.wins[seat] += 1;
            self.chooses = 1 - seat;
        }
        self
    }

    /// Who has won the match, if someone has.
    pub fn winner(&self) -> Option<usize> {
        self.wins.iter().position(|wins| *wins >= TO_WIN)
    }
}

/// A deck and the cards its player can trade for some of it.
#[derive(Clone, Default)]
pub struct Deck {
    pub main: Cards,
    pub side: Cards,
}

impl Deck {
    pub fn new(main: &[CardFactory], side: &[CardFactory]) -> Self {
        let [main, side] = [main, side].map(|cards| cards.iter().map(|f| card_arc(*f)).collect());
        Self { main, side }
    }

    /// Whether `other` is the same cards, however they are divided.
    pub fn same_cards(&self, other: &Deck) -> bool {
        let [a, b] = [self, other].map(|deck| {
            let mut names: Vec<_> = deck.main.iter().chain(&deck.side).map(|c| c.name).collect();
            names.sort_unstable();
            names
        });
        a == b
    }

    /// As `decklist::parse_decklist` reads it.
    pub fn list(&self) -> String {
        let mut out = String::new();
        for (section, cards) in [("Deck", &self.main), ("Sideboard", &self.side)] {
            let mut counts: Vec<(&str, u32)> = Vec::new();
            for card in cards {
                match counts.iter_mut().find(|(name, n)| *name == card.name && *n < 99) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((card.name, 1)),
                }
            }
            if !counts.is_empty() {
                out += &format!("{section}\n");
                out.extend(counts.iter().map(|(name, n)| format!("{n} {name}\n")));
                out.push('\n');
            }
        }
        out
    }

    /// The deck that [`Self::list`] wrote. `None` if this version of the game
    /// doesn't have all of its cards.
    pub fn read(list: &str) -> Option<Self> {
        let read = crate::decklist::parse_decklist(list);
        read.unknown.is_empty().then(|| Self::new(&read.main, &read.sideboard))
    }
}

/// A match being played.
pub struct Series {
    /// The two seats before a game, but for what is in their decks. The lock
    /// is only there to share it: a `GameState` isn't `Sync`.
    seats: Mutex<GameState>,
    /// Those as they are written down. They stay the same.
    seats_text: OnceLock<String>,
    constructed: bool,
    /// The decks of the first game. What a side has made of its own since is
    /// for it alone to know.
    pub began_with: [Cards; 2],
    /// What each side plays the next game with.
    pub decks: [Deck; 2],
    pub standing: Standing,
}

impl Series {
    /// The match that `first`, not begun yet and without the players' own
    /// `sides`, is the first game of.
    pub fn new(first: &GameState, sides: [Cards; 2], constructed: bool) -> Self {
        // Libraries are shuffled already, and a player reads this as a list.
        let main = [0, 1].map(|seat: usize| -> Cards {
            let mut cards: Vec<_> = first.players[seat].library.iter().map(|c| Arc::clone(&c.definition)).collect();
            cards.sort_unstable_by_key(|c| c.name);
            cards
        });
        let [a, b] = sides;
        let mut seats = first.clone();
        for player in &mut seats.players {
            player.library.clear();
        }
        Self {
            seats: Mutex::new(seats),
            seats_text: OnceLock::new(),
            constructed,
            decks: [Deck { main: main[0].clone(), side: a }, Deck { main: main[1].clone(), side: b }],
            began_with: main,
            standing: Standing::new(first.starting_player),
        }
    }

    /// Whether its decks are of a player's own cards, not drafted or opened.
    pub fn is_constructed(&self) -> bool {
        self.constructed
    }

    /// Deal the next game, in which `first` goes first.
    pub fn deal(&self, first: usize) -> GameState {
        let mut state = self.seats.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let mut rng = rand::rng();
        state.rng.reseed(rng.random());
        for (seat, deck) in self.decks.iter().enumerate() {
            for card in &deck.main {
                state.add_card_to_library(seat, card.clone());
            }
            state.players[seat].library.shuffle(&mut rng);
            if !state.players[seat].attraction_deck.is_empty() {
                state.players[seat].attraction_deck.shuffle(&mut rng);
            }
            if !state.players[seat].contraption_deck.is_empty() {
                state.players[seat].contraption_deck.shuffle(&mut rng);
            }
            seat_sideboard(&mut state, seat, &deck.side, self.constructed);
        }
        state.set_starting_player(first);
        state
    }

    /// To write down, for a server that goes on with it ([`Self::restore`]).
    pub fn save(&self) -> SavedSeries {
        let seats = self.seats_text.get_or_init(|| {
            serde_json::to_string(&*self.seats.lock().unwrap_or_else(|p| p.into_inner())).expect("a game can be written down")
        });
        let began_with = self.began_with.each_ref().map(|main| Deck { main: main.clone(), side: Cards::new() }.list());
        let decks = self.decks.each_ref().map(Deck::list);
        SavedSeries { seats: seats.clone(), constructed: self.constructed, began_with, decks, standing: self.standing }
    }

    /// The match as it was `saved`. `None` if this version of the game can't
    /// read it, or doesn't have all of its cards.
    pub fn restore(saved: &SavedSeries) -> Option<Self> {
        let ([first_a, first_b], [a, b]) = (&saved.began_with, &saved.decks);
        let seats: GameState = serde_json::from_str(&saved.seats).ok()?;
        (seats.players.len() == 2 && saved.standing.chooses < 2).then_some(())?;
        Some(Self {
            seats: Mutex::new(seats),
            seats_text: OnceLock::from(saved.seats.clone()),
            constructed: saved.constructed,
            began_with: [Deck::read(first_a)?.main, Deck::read(first_b)?.main],
            decks: [Deck::read(a)?, Deck::read(b)?],
            standing: saved.standing,
        })
    }
}

/// A [`Series`] as it is written down.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedSeries {
    seats: String,
    constructed: bool,
    began_with: [String; 2],
    decks: [String; 2],
    standing: Standing,
}

impl SavedSeries {
    pub fn standing(&self) -> Standing {
        self.standing
    }
}

/// CR 718.2 / 103.3a — a player's own Attraction deck (in place of the one a pod deals to a deck that opens them) and
/// Contraption deck, shuffled.
pub fn seat_supplementary(state: &mut GameState, seat: usize, attractions: &[CardFactory], contraptions: &[CardFactory]) {
    let mut rng = rand::rng();
    if !attractions.is_empty() {
        state.players[seat].attraction_deck.clear();
        state.seat_attraction_deck(seat, attractions.iter().map(|f| f()).collect());
        state.players[seat].attraction_deck.shuffle(&mut rng);
    }
    if !contraptions.is_empty() {
        state.seat_contraption_deck(seat, contraptions.iter().map(|f| f()).collect());
        state.players[seat].contraption_deck.shuffle(&mut rng);
    }
}

/// Put a player's own sideboard outside the game, for their companion and what
/// they wish for. A constructed deck's is all it has; a limited one's comes on
/// top of the Lessons every deck gets.
pub fn seat_sideboard(state: &mut GameState, seat: usize, side: &[Arc<CardDefinition>], constructed: bool) {
    if side.is_empty() {
        return;
    }
    if constructed {
        state.players[seat].sideboard.clear();
    }
    for card in side {
        state.add_card_to_sideboard(seat, (**card).clone());
    }
    // CR 702.139a — which of them this deck may have for a companion.
    if side.iter().any(|c| c.companion.is_some()) {
        let p = &state.players[seat];
        let deck: Vec<CardDefinition> =
            p.library.iter().chain(p.hand.iter()).chain(p.command.iter()).map(|c| CardDefinition::clone(&c.definition)).collect();
        let least = if !p.commanders.is_empty() { 100 } else if constructed { 60 } else { 40 };
        let fits = |c: &&crate::card::CardInstance| {
            c.definition.companion.is_some() && crate::format::companion_restriction_met(&c.definition, &deck, least).is_ok()
        };
        let ids = p.sideboard.iter().filter(fits).map(|c| c.id).collect();
        state.players[seat].companions = Some(ids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CR 103.1: the loser says who goes first in the next game, and after a
    /// draw whoever said it for that one. Two wins are the match.
    #[test]
    fn a_match_goes_to_two_wins_and_the_loser_chooses() {
        let first = Standing::new(1);
        assert_eq!((first.winner(), first.chooses), (None, 1));
        let lost = first.after(Some(1));
        assert_eq!(lost, Standing { wins: [0, 1], played: 1, chooses: 0 });
        let drawn = lost.after(None);
        assert_eq!(drawn, Standing { wins: [0, 1], played: 2, chooses: 0 });
        assert_eq!((drawn.after(Some(0)).winner(), drawn.after(Some(0)).chooses), (None, 1));
        assert_eq!(drawn.after(Some(1)).winner(), Some(1));
    }

    /// Each game is a new deal of the same decks, but for what was traded.
    #[test]
    fn the_decks_stay_and_the_sideboard_goes_in() {
        let mut first = crate::demo::build_demo_state_seeded(3);
        first.set_starting_player(1);
        let names = |state: &GameState, seat: usize| {
            let order: Vec<_> = state.players[seat].library.iter().map(|c| c.definition.name).collect();
            let mut sorted = order.clone();
            sorted.sort_unstable();
            (sorted, order)
        };
        let mut m = Series::new(&first, [vec![card_arc(crate::catalog::shock)], vec![]], true);
        let second = m.deal(0);
        assert_eq!(second.starting_player, 0);
        assert_eq!(second.players[0].sideboard.len(), 1, "its own, and not the stock Lessons");
        assert_eq!(second.players[1].sideboard.len(), first.players[1].sideboard.len(), "as it was");

        let whole = m.decks[0].clone();
        let Deck { main, side } = &mut m.decks[0];
        std::mem::swap(&mut main[0], &mut side[0]);
        let out = side[0].name;
        assert!(whole.same_cards(&m.decks[0]) && !whole.same_cards(&m.decks[1]));
        let third = m.deal(1);
        assert_eq!(names(&third, 1).0, names(&second, 1).0);
        assert_ne!(names(&third, 1).1, names(&second, 1).1, "shuffled");
        assert_eq!((names(&third, 0).0.len(), names(&third, 0).0.contains(&"Shock")), (60, true));
        assert_eq!(third.players[0].sideboard[0].definition.name, out);

        let again = Deck::read(&m.decks[0].list()).unwrap();
        assert_eq!((again.main.len(), again.side.len()), (60, 1));
        assert!(again.same_cards(&whole) && again.side[0].name == out);
        assert!(Deck::read("4 Shock\n1 No Such Card").is_none());
    }

    /// Written down and read again it is the same match: the score, who goes
    /// first, and the cards each side has, in the deck or beside it.
    #[test]
    fn a_match_is_the_same_once_it_is_read_again() {
        let first = crate::cube::build_cube_state_seeded(5);
        let mut m = Series::new(&first, [vec![card_arc(crate::catalog::shock)], vec![]], false);
        m.standing = m.standing.after(Some(1));
        let saved = serde_json::to_string(&m.save()).unwrap();
        let back = Series::restore(&serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(serde_json::to_string(&back.save()).unwrap(), saved);
        assert_eq!((back.standing, back.standing.wins), (m.standing, [0, 1]));
        let cards = |state: &GameState| {
            let names = |player: &crate::player::Player| {
                let mut names: Vec<_> = player.library.iter().map(|c| c.definition.name).collect();
                names.sort_unstable();
                let side: Vec<_> = player.sideboard.iter().map(|c| c.definition.name).collect();
                (player.name.clone(), player.life, player.wants_ui, names, side)
            };
            (state.starting_player, state.players.iter().map(names).collect::<Vec<_>>())
        };
        assert_eq!(cards(&m.deal(1)), cards(&back.deal(1)));
        let broken = saved.replacen("Shock", "Shook", 1);
        assert!(Series::restore(&serde_json::from_str(&broken).unwrap()).is_none(), "a card nobody knows");
    }
}
