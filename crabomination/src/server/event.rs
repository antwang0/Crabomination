//! A tournament at a table: three rounds of duels between its four, six or eight
//! seats, people and bots, each with one deck throughout.
//!
//! The table ([`super::lobby`]) stays open while they are played, for those whose
//! duel is over. Every duel is a match of its own; what is here is who plays whom,
//! how it went, and what that makes of the standings.
//!
//! Points and tiebreakers are those of the Magic Tournament Rules (appendix C):
//! three for a win and one for a draw, then the opponents' share of the points they
//! could have had, one's own share of games, and the opponents'.

use std::time::{Duration, Instant};

use rand::RngExt;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use crate::net::{EventInfo, EventPairing, EventPlace};
use crate::series::Deck;

/// Three rounds are everyone against everyone with four, and leave one undefeated
/// with eight.
pub const ROUNDS: usize = 3;
/// The numbers of seats there are.
pub const SEATS: [u8; 3] = [4, 6, 8];
/// How long after a round the next one begins, whoever is ready.
pub(super) const BREAK: Duration = Duration::from_secs(3 * 60);
/// What an opponent's share counts as, at least.
const FLOOR: f64 = 0.33;

/// One of the duels of a round, by the seats at the tournament's table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Pairing {
    pub seats: [usize; 2],
    /// Games won.
    pub wins: [u8; 2],
    /// All there were, draws too.
    pub played: u8,
    pub done: bool,
    /// While it is played.
    #[serde(skip)]
    pub match_id: Option<u64>,
}

pub(super) struct Event {
    /// What each seat plays with.
    pub decks: Vec<Deck>,
    /// What it is called in its games.
    pub names: Vec<String>,
    /// Its sideboard is all it has outside the game (`series::seat_sideboard`).
    pub constructed: bool,
    /// The last one is the current one.
    pub rounds: Vec<Vec<Pairing>>,
    /// Who is, for the next round.
    pub ready: Vec<bool>,
    /// When that begins at the latest. Someone alone at it says when.
    pub next: Option<Instant>,
}

/// An [`Event`] as it is written down.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct SavedEvent {
    decks: Vec<String>,
    names: Vec<String>,
    constructed: bool,
    rounds: Vec<Vec<Pairing>>,
}

/// How a seat has done.
#[derive(Debug, Clone, Copy, Default)]
struct Record {
    won: u8,
    lost: u8,
    drawn: u8,
    games_won: u32,
    games_drawn: u32,
    games: u32,
}

impl Record {
    fn points(&self) -> u32 {
        3 * u32::from(self.won) + u32::from(self.drawn)
    }

    /// Of the points there were to have, but never less than a third.
    fn share(points: u32, of: u32) -> f64 {
        if of == 0 { FLOOR } else { (f64::from(points) / f64::from(3 * of)).max(FLOOR) }
    }

    fn matches(&self) -> f64 {
        Self::share(self.points(), (self.won + self.lost + self.drawn).into())
    }

    fn of_games(&self) -> f64 {
        Self::share(3 * self.games_won + self.games_drawn, self.games)
    }
}

impl Event {
    pub fn new(names: Vec<String>, decks: Vec<Deck>, constructed: bool) -> Self {
        let ready = vec![false; names.len()];
        Self { decks, names, constructed, rounds: Vec::new(), ready, next: None }
    }

    pub fn save(&self) -> SavedEvent {
        SavedEvent {
            decks: self.decks.iter().map(Deck::list).collect(),
            names: self.names.clone(),
            constructed: self.constructed,
            rounds: self.rounds.clone(),
        }
    }

    /// `None` if this version of the game doesn't have all of its cards.
    pub fn restore(saved: SavedEvent) -> Option<Self> {
        let decks = saved.decks.iter().map(|list| Deck::read(list)).collect::<Option<Vec<_>>>()?;
        let n = saved.names.len();
        let fits = decks.len() == n && saved.rounds.iter().flatten().flat_map(|p| p.seats).all(|seat| seat < n);
        fits.then_some(())?;
        Some(Self { rounds: saved.rounds, ..Self::new(saved.names, decks, saved.constructed) })
    }

    fn round(&self) -> &[Pairing] {
        self.rounds.last().map_or(&[], Vec::as_slice)
    }

    fn round_over(&self) -> bool {
        self.round().iter().all(|p| p.done)
    }

    /// Whether the next round can begin.
    pub fn between(&self) -> bool {
        !self.rounds.is_empty() && self.round_over() && !self.over()
    }

    pub fn over(&self) -> bool {
        self.rounds.len() >= ROUNDS && self.round_over()
    }

    /// Whether this seat has a duel to play in the current round.
    pub fn plays(&self, seat: usize) -> bool {
        self.round().iter().any(|p| !p.done && p.seats.contains(&seat))
    }

    /// Pair the next round.
    pub fn begin_round(&mut self) -> &mut [Pairing] {
        let pairs = self.pair(&mut rand::rng());
        let pairing = |seats| Pairing { seats, wins: [0; 2], played: 0, done: false, match_id: None };
        self.rounds.push(pairs.into_iter().map(pairing).collect());
        self.ready.fill(false);
        self.next = None;
        self.rounds.last_mut().expect("just pushed")
    }

    /// Those with as many points as each other play, and nobody twice as long as
    /// that can be. The first round is by where they sit, as it is after a draft:
    /// across the table.
    fn pair(&self, rng: &mut impl rand::Rng) -> Vec<[usize; 2]> {
        let n = self.names.len();
        if self.rounds.is_empty() {
            return (0..n / 2).map(|a| [a, a + n / 2]).collect();
        }
        let points: Vec<u32> = self.records().iter().map(Record::points).collect();
        let met = |a: usize, b: usize| self.rounds.iter().flatten().any(|p| p.seats.contains(&a) && p.seats.contains(&b));
        let apart = |[a, b]: [usize; 2]| {
            let difference = points[a].abs_diff(points[b]);
            difference * difference + if met(a, b) { 10_000 } else { 0 }
        };
        let mut seats: Vec<usize> = (0..n).collect();
        seats.shuffle(rng);
        let mut best = (u32::MAX, Vec::new());
        pairings(&seats, &mut Vec::new(), &mut |pairs| {
            let far = pairs.iter().map(|pair| apart(*pair)).sum::<u32>();
            if far < best.0 {
                best = (far, pairs.to_vec());
            }
        });
        // Whoever comes first in a pair goes first as often as not.
        best.1.iter_mut().filter(|_| rng.random()).for_each(|pair| pair.reverse());
        best.1
    }

    /// The duel `at` of the current round stands like this. If it was the last one, the
    /// next round begins at `next` at the latest.
    pub fn report(&mut self, at: usize, stands: Pairing, next: Option<Instant>) {
        let Some(pairing) = self.rounds.last_mut().and_then(|round| round.get_mut(at)) else { return };
        *pairing = stands;
        if self.between() {
            self.next = next;
        }
    }

    fn records(&self) -> Vec<Record> {
        let mut records = vec![Record::default(); self.names.len()];
        for p in self.rounds.iter().flatten().filter(|p| p.done) {
            let drawn = u32::from(p.played.saturating_sub(p.wins[0] + p.wins[1]));
            for (side, seat) in p.seats.into_iter().enumerate() {
                let (mine, theirs) = (p.wins[side], p.wins[1 - side]);
                let r = &mut records[seat];
                match mine.cmp(&theirs) {
                    std::cmp::Ordering::Greater => r.won += 1,
                    std::cmp::Ordering::Less => r.lost += 1,
                    std::cmp::Ordering::Equal => r.drawn += 1,
                }
                r.games_won += u32::from(mine);
                r.games_drawn += drawn;
                r.games += u32::from(p.played.max(mine + theirs));
            }
        }
        records
    }

    /// The seats from the first place to the last, and what puts them there.
    fn places(&self) -> Vec<EventPlace> {
        let records = self.records();
        let done = || self.rounds.iter().flatten().filter(|p| p.done);
        let of_opponents = |seat: usize, share: fn(&Record) -> f64| {
            let met: Vec<f64> = done()
                .filter_map(|p| p.seats.iter().position(|s| *s == seat).map(|side| p.seats[1 - side]))
                .map(|other| share(&records[other]))
                .collect();
            met.iter().sum::<f64>() / met.len().max(1) as f64
        };
        let mut order: Vec<_> = (0..records.len())
            .map(|seat| {
                let r = &records[seat];
                let opponents = of_opponents(seat, Record::matches);
                (r.points(), opponents, r.of_games(), of_opponents(seat, Record::of_games), seat)
            })
            .collect();
        order.sort_by(|a, b| {
            let by = b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)).then(b.2.total_cmp(&a.2)).then(b.3.total_cmp(&a.3));
            by.then(a.4.cmp(&b.4))
        });
        let mut places: Vec<EventPlace> = Vec::with_capacity(order.len());
        for (i, (points, opponents, games, theirs, seat)) in order.iter().enumerate() {
            let same = i > 0 && {
                let before = &order[i - 1];
                (before.0, before.1, before.2, before.3) == (*points, *opponents, *games, *theirs)
            };
            let place = if same { places[i - 1].place } else { i as u8 + 1 };
            let r = &records[*seat];
            places.push(EventPlace {
                seat: *seat,
                place,
                points: *points as u8,
                won: r.won,
                lost: r.lost,
                drawn: r.drawn,
                opponents: (100.0 * opponents).round() as u8,
            });
        }
        places
    }

    pub fn info(&self, now: Instant) -> EventInfo {
        EventInfo {
            round: self.rounds.len() as u8,
            rounds: ROUNDS as u8,
            names: self.names.clone(),
            pairings: self
                .round()
                .iter()
                .map(|p| EventPairing { seats: p.seats, wins: p.wins, done: p.done, match_id: p.match_id })
                .collect(),
            places: self.places(),
            ready: self.ready.clone(),
            next_in: self.next.map(|next| next.saturating_duration_since(now).as_secs() as u32),
            over: self.over(),
        }
    }
}

/// Every way to put `seats` in pairs: 105 for eight of them.
fn pairings(seats: &[usize], so_far: &mut Vec<[usize; 2]>, each: &mut impl FnMut(&[[usize; 2]])) {
    let Some((&first, rest)) = seats.split_first() else { return each(so_far) };
    for i in 0..rest.len() {
        let mut left = rest.to_vec();
        so_far.push([first, left.remove(i)]);
        pairings(&left, so_far, each);
        so_far.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(n: usize) -> Event {
        Event::new((0..n).map(|i| format!("P{i}")).collect(), vec![Deck::default(); n], true)
    }

    fn met(event: &Event) -> Vec<[usize; 2]> {
        let mut met: Vec<[usize; 2]> = event.rounds.iter().flatten().map(|p| p.seats).collect();
        met.iter_mut().for_each(|p| p.sort_unstable());
        met.sort_unstable();
        met
    }

    /// Whoever sits further up wins: with four everybody meets everybody, and with
    /// six and eight nobody meets twice and one player wins them all.
    #[test]
    fn three_rounds_and_nobody_meets_twice() {
        for n in [4, 6, 8] {
            for _ in 0..20 {
                let mut event = event(n);
                let now = Instant::now();
                for round in 1..=ROUNDS {
                    assert!(event.round_over() && !event.over());
                    let pairs: Vec<_> = event.begin_round().iter().map(|p| p.seats).collect();
                    assert_eq!(pairs.len(), n / 2);
                    let before = event.records();
                    for (at, [a, b]) in pairs.into_iter().enumerate() {
                        assert!(event.plays(a) && event.plays(b));
                        if n == 8 {
                            assert_eq!(before[a].points(), before[b].points(), "round {round}");
                        }
                        let wins = if a < b { [2, 0] } else { [1, 2] };
                        event.report(at, Pairing { wins, played: 3, done: true, ..event.round()[at].clone() }, Some(now));
                        assert!(!event.plays(a));
                    }
                    assert_eq!((event.between(), event.next.is_some()), (round < ROUNDS, round < ROUNDS));
                }
                assert!(event.over());
                let all = met(&event);
                let mut once = all.clone();
                once.dedup();
                assert_eq!(all, once);
                let places = event.info(now).places;
                assert_eq!((places[0].seat, places[0].place, places[0].points, places[0].won), (0, 1, 9, 3));
                assert_eq!(places.iter().filter(|p| p.won == 3).count(), 1);
            }
        }
    }

    /// Three points for a win and one for a draw, of three a round; less than 0.33
    /// counts as that (Magic Tournament Rules, appendix C).
    #[test]
    fn shares_are_those_of_the_tournament_rules() {
        let of = |won, lost, drawn| Record { won, lost, drawn, ..Record::default() }.matches();
        assert!((of(5, 2, 1) - 16.0 / 24.0).abs() < 1e-9);
        assert_eq!(of(1, 7, 0), FLOOR);
        assert_eq!(of(0, 0, 0), FLOOR);
    }

    /// Two are level on points: whoever's opponents did better is ahead. And two
    /// with nothing between them share a place.
    #[test]
    fn opponents_break_a_tie() {
        let now = Instant::now();
        let mut event = event(4);
        let round = |pairs: [([usize; 2], [u8; 2]); 2]| -> Vec<Pairing> {
            let done = |(seats, wins): ([usize; 2], [u8; 2])| Pairing { seats, wins, played: wins[0] + wins[1], done: true, match_id: None };
            pairs.map(done).to_vec()
        };
        event.rounds.push(round([([0, 1], [2, 0]), ([2, 3], [2, 0])]));
        let level = event.info(now).places;
        assert_eq!(level.iter().map(|p| (p.seat, p.place)).collect::<Vec<_>>(), [(0, 1), (2, 1), (1, 3), (3, 3)]);
        // 0 beats 2; 3 beats 1. Then 2 and 3 have a win each, and 2 has met the leader.
        event.rounds.push(round([([0, 2], [2, 0]), ([1, 3], [0, 2])]));
        let places = event.info(now).places;
        assert_eq!(places.iter().map(|p| p.seat).collect::<Vec<_>>(), [0, 2, 3, 1]);
        assert_eq!(places[1].points, places[2].points);
        // A draw is a point each.
        event.rounds.push(round([([0, 3], [1, 1]), ([1, 2], [0, 0])]));
        let drawn: Vec<_> = event.info(now).places.iter().map(|p| (p.seat, p.points, p.drawn)).collect();
        assert_eq!(drawn[0], (0, 7, 1));
        assert!(drawn.contains(&(1, 1, 1)));
        assert!(event.over());
    }

    #[test]
    fn it_is_written_down_and_read_again() {
        let now = Instant::now();
        let mut event = event(4);
        event.begin_round();
        let won = |event: &Event, at: usize, wins| Pairing { wins, played: 1, done: true, ..event.round()[at].clone() };
        event.report(0, won(&event, 0, [1, 0]), None);
        let text = serde_json::to_string(&event.save()).unwrap();
        let read = |text: &str| Event::restore(serde_json::from_str(text).unwrap());
        let mut back = read(&text).unwrap();
        assert_eq!(back.info(now), event.info(now));
        assert!(!back.between(), "a duel is still played");
        back.report(1, won(&back, 1, [0, 1]), None);
        assert!(read(&serde_json::to_string(&back.save()).unwrap()).unwrap().between());
    }
}
