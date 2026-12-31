//! The host of a game leaves, and it goes on at the computer of one of its other
//! players.
//!
//! The match asks them who would have it ([`HandOver::Asked`]). Whoever says so
//! first starts a server, and the others see whether they reach it
//! ([`HandOver::Try`]); if someone doesn't, it is the next one's turn. Then the
//! new host gets what this server has about the game, as if it was put aside
//! ([`aside`]), and everyone comes back to it there ([`HandOver::Moved`]). Until
//! the new host has all of it, nothing has changed, and the game goes on here.
//!
//! [`aside`]: super::aside

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use web_time::Instant;

use super::aside::Game;
use crate::net::{HandOver, HandOverAnswer, ServerMsg};

/// How long the players have to say whether the game can go on at theirs. Then a
/// router may take its time.
const ASK_FOR: Duration = Duration::from_secs(75);
/// How long they have to reach the new host.
const TRY_FOR: Duration = Duration::from_secs(12);
/// How long the new host has to write the game down.
pub(super) const KEEP_FOR: Duration = Duration::from_secs(45);
/// How much of the record goes in a message, in bytes. A long game's is larger
/// than a message may be.
const PIECE: usize = 2 * 1024 * 1024;
/// How many addresses of a server are tried.
const MOST_ADDRESSES: usize = 4;

/// How it goes with a match, for the one who leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// Who could still have it.
    Asking(Vec<String>),
    /// This player may.
    Moving(String),
    Moved(String),
    /// It stays here.
    Failed(String),
    /// It was over before that.
    Over,
}

/// Written by the match, read by the one who leaves.
#[derive(Debug, Clone)]
pub struct Report(Arc<Mutex<Progress>>);

impl Report {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Progress::Asking(Vec::new()))))
    }

    pub(super) fn failed(why: &str) -> Self {
        Self(Arc::new(Mutex::new(Progress::Failed(why.into()))))
    }

    pub(super) fn say(&self, progress: Progress) {
        *self.0.lock().unwrap_or_else(|p| p.into_inner()) = progress;
    }

    pub fn read(&self) -> Progress {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

/// The wish of the one who runs a lobby server to leave, for the server to see
/// to.
#[derive(Debug, Default)]
pub struct Leaving {
    wish: Mutex<Option<Wish>>,
    company: Mutex<Vec<Player>>,
}

/// Someone who is playing here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Player {
    pub token: Option<String>,
    pub name: String,
    /// Whether that is in a tournament, which can't go on elsewhere.
    pub in_event: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Wish {
    /// Theirs, if they are playing too.
    pub token: Option<String>,
    pub by: String,
    /// See [`HandOver::Asked`].
    pub online: bool,
    /// `None`: they stay after all.
    pub reports: Option<Arc<Mutex<Option<Vec<Report>>>>>,
}

/// How it goes with every match on the server.
#[derive(Debug, Default)]
pub struct Handing(Arc<Mutex<Option<Vec<Report>>>>);

impl Handing {
    /// `None` until the server has begun.
    pub fn progress(&self) -> Option<Vec<Progress>> {
        let reports = self.0.lock().unwrap_or_else(|p| p.into_inner());
        reports.as_ref().map(|reports| reports.iter().map(Report::read).collect())
    }
}

impl Leaving {
    /// Have the games on this server go on elsewhere. `by` leaves, whose seat
    /// has this `token` if they are playing too.
    pub fn hand_over(&self, token: Option<String>, by: String, online: bool) -> Handing {
        let reports: Arc<Mutex<Option<Vec<Report>>>> = Arc::default();
        self.wish(Wish { token, by, online, reports: Some(Arc::clone(&reports)) });
        Handing(reports)
    }

    /// They stay after all.
    pub fn stay(&self) {
        self.wish(Wish { token: None, by: String::new(), online: false, reports: None });
    }

    fn wish(&self, wish: Wish) {
        *self.wish.lock().unwrap_or_else(|p| p.into_inner()) = Some(wish);
    }

    pub(super) fn take(&self) -> Option<Wish> {
        self.wish.lock().unwrap_or_else(|p| p.into_inner()).take()
    }

    pub(super) fn note_company(&self, now: Vec<Player>) {
        let mut company = self.company.lock().unwrap_or_else(|p| p.into_inner());
        if *company != now {
            *company = now;
        }
    }

    /// The names of the others who are playing here.
    pub fn company(&self, token: Option<&str>) -> Vec<String> {
        self.others(token, |_| true)
    }

    /// Of those, the ones who are in a tournament, which can't go on elsewhere.
    pub fn in_event(&self, token: Option<&str>) -> Vec<String> {
        self.others(token, |p| p.in_event)
    }

    fn others(&self, token: Option<&str>, which: impl Fn(&Player) -> bool) -> Vec<String> {
        let company = self.company.lock().unwrap_or_else(|p| p.into_inner());
        let others = company.iter().filter(|p| token.is_none() || p.token.as_deref() != token);
        others.filter(|p| which(p)).map(|p| p.name.clone()).collect()
    }
}

/// For a match: go on elsewhere.
pub struct Order {
    /// The seat of whoever leaves, if they play in it.
    pub leaving: Option<usize>,
    pub by: String,
    pub online: bool,
    /// What the new host gets, but for the turn.
    pub game: Game,
    /// The match's record.
    pub record: PathBuf,
    pub report: Report,
}

impl Order {
    pub(super) fn new(wish: &Wish, leaving: Option<usize>, game: Game, record: PathBuf) -> Self {
        Self { leaving, by: wish.by.clone(), online: wish.online, game, record, report: Report::new() }
    }

    /// All of it, in the pieces that go to the new host.
    pub(super) fn pieces(&self, turn: u32) -> std::io::Result<Vec<ServerMsg>> {
        let record = std::fs::read_to_string(&self.record)?;
        let game = serde_json::to_string(&Game { turn, ..self.game.clone() })?;
        let mut rest = record.as_str();
        let mut pieces = Vec::new();
        loop {
            let at = (0..=PIECE.min(rest.len())).rev().find(|&i| rest.is_char_boundary(i)).unwrap_or(0);
            let (piece, more) = rest.split_at(at);
            rest = more;
            let game = if rest.is_empty() { game.clone() } else { String::new() };
            let step = HandOver::Keep { game, record: piece.into(), last: rest.is_empty() };
            pieces.push(ServerMsg::HandOver { step });
            if rest.is_empty() {
                return Ok(pieces);
            }
        }
    }
}

impl Drop for Order {
    fn drop(&mut self) {
        if matches!(self.report.read(), Progress::Asking(_) | Progress::Moving(_)) {
            self.report.say(Progress::Over);
        }
    }
}

/// Someone who would have it, and who has reached them.
struct Try {
    host: usize,
    at: Vec<String>,
    reached: Vec<(usize, Option<usize>)>,
    until: Instant,
}

/// A match on its way to another host.
pub(super) struct Handover {
    pub order: Order,
    names: Vec<String>,
    /// Who has yet to say whether it can go on at theirs.
    asked: Vec<usize>,
    asked_until: Instant,
    /// Who has a server for it.
    offers: VecDeque<(usize, Vec<String>)>,
    trying: Option<Try>,
    /// Why not at someone's.
    why_not: Vec<String>,
}

/// What the match does now.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Now {
    Wait,
    /// Everyone reaches this seat's server: give it the game, then tell each
    /// seat its address.
    Give(usize, Vec<(usize, String)>),
    /// Nobody can have it.
    Fail(String),
}

type Tell<'a> = &'a dyn Fn(usize, ServerMsg);

fn tell(to: Tell, seat: usize, step: HandOver) {
    to(seat, ServerMsg::HandOver { step });
}

impl Handover {
    /// Ask `players`: the seats of those who are there and still in the game.
    pub fn begin(order: Order, names: Vec<String>, players: &[usize], now: Instant, to: Tell) -> Self {
        let asked: Vec<usize> = players.iter().copied().filter(|seat| Some(*seat) != order.leaving).collect();
        let me = Self {
            order,
            names,
            asked,
            asked_until: now + ASK_FOR,
            offers: VecDeque::new(),
            trying: None,
            why_not: Vec::new(),
        };
        me.ask(to);
        me
    }

    fn ask(&self, to: Tell) {
        for &seat in &self.asked {
            tell(to, seat, HandOver::Asked { by: self.order.by.clone(), online: self.order.online });
        }
        self.order.report.say(Progress::Asking(self.asked.iter().map(|&seat| self.names[seat].clone()).collect()));
    }

    pub fn answer(&mut self, seat: usize, answer: HandOverAnswer) {
        match answer {
            HandOverAnswer::Host { mut at } => {
                at.retain(|a| !a.is_empty() && a.len() <= 100 && !a.contains(char::is_whitespace));
                at.truncate(MOST_ADDRESSES);
                if self.asked.contains(&seat) {
                    self.asked.retain(|s| *s != seat);
                    self.offers.push_back((seat, at));
                }
            }
            HandOverAnswer::No => self.asked.retain(|s| *s != seat),
            HandOverAnswer::Reached { host, nth } => {
                if let Some(t) = &mut self.trying
                    && t.host == host
                    && !t.reached.iter().any(|(s, _)| *s == seat)
                {
                    t.reached.push((seat, nth.filter(|n| *n < t.at.len())));
                }
            }
            // The match waits for it (`Now::Give`).
            HandOverAnswer::Kept { .. } => {}
        }
    }

    /// `seat` won't have it after all: `why`.
    pub fn not_there(&mut self, why: String, now: Instant, to: Tell) {
        self.trying = None;
        self.why_not.push(why);
        self.asked_until = self.asked_until.max(now + ASK_FOR / 2);
        self.ask(to);
    }

    pub fn wake_at(&self) -> Instant {
        self.trying.as_ref().map_or(self.asked_until, |t| t.until)
    }

    /// Nothing more is asked of anyone.
    pub fn settle(&self, people: &[usize], to: Tell) {
        for &seat in people {
            tell(to, seat, HandOver::Settled);
        }
    }

    /// `people` are there. All of `players`, who are among them, have to be able
    /// to come along; someone who is out of the game does if they can.
    pub fn go_on(&mut self, people: &[usize], players: &[usize], now: Instant, to: Tell) -> Now {
        let here = |seat: &usize| players.contains(seat);
        self.asked.retain(here);
        self.offers.retain(|(seat, _)| here(seat));
        if self.trying.as_ref().is_some_and(|t| !here(&t.host)) {
            let t = self.trying.take().expect("just seen");
            self.not_there(format!("{} is gone", self.names[t.host]), now, to);
        }
        if let Some(t) = &self.trying {
            // The one who leaves may come back to it, or not.
            let answer = |seat: usize| t.reached.iter().find(|(s, _)| *s == seat).map(|(_, nth)| *nth);
            let others = || people.iter().copied().filter(|seat| *seat != t.host);
            let needed = || others().filter(|seat| players.contains(seat) && Some(*seat) != self.order.leaving);
            if now < t.until && others().any(|seat| answer(seat).is_none()) {
                return Now::Wait;
            }
            if let Some(cut_off) = needed().find(|&seat| answer(seat).flatten().is_none()) {
                let why = format!("{} can't reach {}'s computer", self.names[cut_off], self.names[t.host]);
                self.not_there(why, now, to);
            } else {
                let best = || t.at.first().cloned().unwrap_or_default();
                let at = |seat| answer(seat).flatten().map_or_else(best, |nth| t.at[nth].clone());
                return Now::Give(t.host, others().map(|seat| (seat, at(seat))).collect());
            }
        }
        if let Some((host, at)) = self.offers.pop_front() {
            self.order.report.say(Progress::Moving(self.names[host].clone()));
            for &seat in people.iter().filter(|seat| **seat != host) {
                tell(to, seat, HandOver::Try { host, at: at.clone() });
            }
            self.trying = Some(Try { host, at, reached: Vec::new(), until: now + TRY_FOR });
            return self.go_on(people, players, now, to);
        }
        if self.asked.is_empty() || now >= self.asked_until {
            let why = match self.why_not.last() {
                Some(why) => why.clone(),
                None if players.iter().all(|seat| Some(*seat) == self.order.leaving) => "nobody else is there".into(),
                None => "nobody can have it on their computer".into(),
            };
            return Now::Fail(why);
        }
        Now::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn order(leaving: Option<usize>) -> Order {
        let game = Game { code: "K7QF2".into(), players: vec![], turn: 0, table: serde_json::Value::Null };
        Order { leaving, by: "Ann".into(), online: true, game, record: PathBuf::new(), report: Report::new() }
    }

    #[test]
    fn the_first_one_everybody_reaches_has_it() {
        let names: Vec<String> = ["Ann", "Bob", "Cid", "Dee"].map(String::from).to_vec();
        let told = RefCell::new(Vec::new());
        let to = |seat: usize, msg: ServerMsg| match msg {
            ServerMsg::HandOver { step } => told.borrow_mut().push((seat, step)),
            _ => unreachable!(),
        };
        let heard = || told.take();
        let (now, all) = (Instant::now(), [0, 1, 2, 3]);
        let mut it = Handover::begin(order(Some(0)), names, &all, now, &to);
        let report = it.order.report.clone();
        assert_eq!(heard().iter().map(|(seat, _)| *seat).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(report.read(), Progress::Asking(vec!["Bob".into(), "Cid".into(), "Dee".into()]));
        assert_eq!(it.go_on(&all, &all, now, &to), Now::Wait);

        // Dee, by IPv6, doesn't reach Bob's: Cid is next.
        let at = |a: &str| HandOverAnswer::Host { at: vec![a.into(), "a b".into(), "1.2.3.4:7777".into()] };
        it.answer(1, at("192.168.0.2:7777"));
        assert_eq!(it.go_on(&all, &all, now, &to), Now::Wait);
        let tries = heard();
        assert_eq!(tries.iter().map(|(seat, _)| *seat).collect::<Vec<_>>(), [0, 2, 3]);
        assert!(matches!(&tries[0].1, HandOver::Try { host: 1, at } if at.len() == 2));
        it.answer(2, HandOverAnswer::Reached { host: 1, nth: Some(0) });
        it.answer(0, HandOverAnswer::Reached { host: 1, nth: None });
        it.answer(3, HandOverAnswer::Reached { host: 1, nth: Some(2) });
        assert_eq!(it.go_on(&all, &all, now, &to), Now::Wait);
        assert_eq!(report.read(), Progress::Asking(vec!["Cid".into(), "Dee".into()]));
        assert_eq!(heard().len(), 2, "asked again");
        it.answer(1, at("late"));
        it.answer(2, at("192.168.0.3:7777"));
        assert_eq!(it.go_on(&all, &all, now, &to), Now::Wait);
        assert_eq!(report.read(), Progress::Moving("Cid".into()));
        it.answer(1, HandOverAnswer::Reached { host: 2, nth: Some(1) });
        it.answer(3, HandOverAnswer::Reached { host: 2, nth: Some(0) });
        assert_eq!(it.go_on(&all, &all, now, &to), Now::Wait, "Ann might");
        // Ann doesn't have to.
        let later = now + TRY_FOR;
        let at = |seat, a: &str| (seat, a.to_string());
        let give = Now::Give(2, vec![at(0, "192.168.0.3:7777"), at(1, "1.2.3.4:7777"), at(3, "192.168.0.3:7777")]);
        assert_eq!(it.go_on(&all, &all, later, &to), give);

        // Cid couldn't write it down, and Dee won't have it.
        it.not_there("Cid's disk is full".into(), later, &to);
        assert_eq!(it.go_on(&all, &all, later, &to), Now::Wait);
        it.answer(3, HandOverAnswer::No);
        assert_eq!(it.go_on(&all, &all, later, &to), Now::Fail("Cid's disk is full".into()));

        // Someone who leaves while they are asked has no say.
        let mut it = Handover::begin(order(None), it.names, &[1], now, &to);
        assert_eq!(it.go_on(&[], &[], now, &to), Now::Fail("nobody else is there".into()));
        // Nor does someone who is out of the game: they come along or don't.
        let mut it = Handover::begin(order(Some(0)), it.names.clone(), &[0, 1], now, &to);
        it.answer(1, HandOverAnswer::Host { at: vec!["10.0.0.7:7777".into()] });
        assert_eq!(it.go_on(&[0, 1, 2], &[0, 1], now, &to), Now::Wait);
        let give = Now::Give(1, vec![(0, "10.0.0.7:7777".into()), (2, "10.0.0.7:7777".into())]);
        assert_eq!(it.go_on(&[0, 1, 2], &[0, 1], now + TRY_FOR, &to), give);
        let report = it.order.report.clone();
        drop(it);
        assert_eq!(report.read(), Progress::Over);
    }

    #[test]
    fn a_long_record_goes_in_pieces() {
        let path = std::env::temp_dir().join(format!("crab-pieces-{}", std::process::id()));
        let text = "é".repeat(PIECE + 7);
        std::fs::write(&path, &text).unwrap();
        let mut order = order(None);
        order.record.clone_from(&path);
        let pieces = order.pieces(9).unwrap();
        let _ = std::fs::remove_file(path);
        assert_eq!(pieces.len(), 3);
        let mut whole = String::new();
        for (i, piece) in pieces.into_iter().enumerate() {
            let ServerMsg::HandOver { step: HandOver::Keep { game, record, last } } = piece else { panic!() };
            assert_eq!((last, game.is_empty()), (i == 2, i != 2));
            whole.push_str(&record);
        }
        assert!(whole == text);
    }
}
