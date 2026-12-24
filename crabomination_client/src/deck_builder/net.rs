//! The deck net beside the builder: what it would add next, the rest of the
//! deck, a better card for one that is in it, and how the deck compares with
//! the one it would have built itself ([`DeckHelper`]).
//!
//! It knows the cards of two sets, and is offered for decks of those
//! ([`Advisor::of`]). Building a deck takes it seconds in a debug build, so
//! it thinks on a thread and [`think`] takes up the answer.

use std::sync::{Arc, OnceLock};

use bevy::prelude::*;
use crabomination::cube::{CardFactory, card_def};
use crabomination::deck_helper::DeckHelper;
use crabomination::deck_policy::Swap;
use crabomination::fra_mode::SealedSet;

use super::cards::{self, Cards};
use super::deck::{Deck, Part};
use super::{Bench, Order};
use crate::menu::MatchFormat;

/// The size of the decks it builds, and the only one it can judge.
const SIZE: usize = 40;
/// How many lands the decks had that it learned from, give or take.
const LANDS: std::ops::RangeInclusive<usize> = 14..=20;

/// What it is asked about: a deck, and the cards that could go in it.
#[derive(Clone, Debug)]
pub(super) struct Advisor {
    helper: DeckHelper,
    pool: Vec<CardFactory>,
    /// The pool is the player's own, not every card of the set.
    opened: bool,
}

impl Advisor {
    /// `None` for a deck it can't help with. `pooled`: it is built from what
    /// is in its sideboard.
    pub(super) fn of(deck: &Deck, format: MatchFormat, pooled: bool, cards: &Cards) -> Option<Advisor> {
        if !matches!(format, MatchFormat::Sealed | MatchFormat::Sos) {
            return None;
        }
        let main = deck.makes(Part::Main, cards);
        if pooled {
            let pool: Vec<_> = main.into_iter().chain(deck.makes(Part::Side, cards)).collect();
            return Some(Advisor { helper: DeckHelper::for_cards(&pool)?, pool, opened: true });
        }
        let helper = if main.iter().all(|make| card_def(*make).is_land()) {
            DeckHelper { set: if format == MatchFormat::Sos { SealedSet::Sos } else { SealedSet::current() } }
        } else {
            DeckHelper::for_cards(&main)?
        };
        let pool = helper.every_card().into_iter().chain(main).collect();
        Some(Advisor { helper, pool, opened: false })
    }

    /// The names of the cards it would add, best first.
    pub(super) fn picks(&self, deck: &Deck, cards: &Cards) -> Vec<&'static str> {
        let picks = self.helper.picks(&self.pool, &deck.makes(Part::Main, cards));
        picks.into_iter().map(|make| card_def(make).name).collect()
    }

    /// The pool, to tell it from another.
    fn key(&self) -> Vec<&'static str> {
        let mut key: Vec<_> = self.pool.iter().map(|make| card_def(*make)).filter(|d| !d.is_basic()).map(|d| d.name).collect();
        key.sort_unstable();
        key
    }
}

/// Something being worked out.
struct Thought<T>(Arc<OnceLock<T>>);

impl<T> Clone for Thought<T> {
    fn clone(&self) -> Self {
        Thought(self.0.clone())
    }
}

impl<T: Send + Sync + 'static> Thought<T> {
    fn about(what: impl FnOnce() -> T + Send + 'static) -> Thought<T> {
        let answer = Arc::new(OnceLock::new());
        let thinking = answer.clone();
        let work = move || _ = thinking.set(what());
        #[cfg(not(target_arch = "wasm32"))]
        crate::menu::spawn_match_thread(work);
        // A browser has no thread to spare, and stalls for it.
        #[cfg(target_arch = "wasm32")]
        work();
        Thought(answer)
    }

    fn answer(&self) -> Option<&T> {
        self.0.get()
    }
}

/// What a press of its button gets.
enum Doing {
    Finish(Thought<Vec<CardFactory>>),
    Improve(Thought<Option<Swap>>),
}

/// What it has thought of, and what it is thinking about.
#[derive(Resource, Default)]
pub(super) struct Net {
    /// Its own deck of a pool, the first thing it does with one.
    own: Option<(Vec<&'static str>, Thought<Vec<CardFactory>>)>,
    /// For the deck as it was then.
    doing: Option<(Deck, Doing)>,
}

/// How a deck does against the net's own of the same pool. In words: its
/// percentages are too sure of themselves ([`DeckHelper::wins`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Rating {
    Ahead,
    Level,
    Behind,
    FarBehind,
    /// It never saw a deck with so few, or so many.
    Lands { few: bool },
}

impl Rating {
    fn of(wins: f64) -> Rating {
        match wins {
            w if w >= 0.53 => Rating::Ahead,
            w if w >= 0.46 => Rating::Level,
            w if w >= 0.36 => Rating::Behind,
            _ => Rating::FarBehind,
        }
    }

    pub(super) fn words(self) -> &'static str {
        match self {
            Rating::Ahead => "Better than its build",
            Rating::Level => "Level with its build",
            Rating::Behind => "A bit behind its build",
            Rating::FarBehind => "Well behind its build",
            Rating::Lands { few: true } => "Too few lands to rate",
            Rating::Lands { few: false } => "Too many lands to rate",
        }
    }
}

/// Whether there is a deck to improve on, rather than to finish.
pub(super) fn is_whole(deck: &Deck) -> bool {
    deck.size() >= SIZE
}

/// Do what was asked of it, take up what it came to, and rate the deck.
pub(super) fn think(mut bench: ResMut<Bench>, mut net: ResMut<Net>) {
    let Some(cards) = cards::ready() else { return };
    let asked = bench.is_changed();
    if let Some(advisor) = bench.advisor.as_ref().filter(|a| asked && a.opened) {
        // One at a time: the pool can change while it thinks.
        let (key, idle) = (advisor.key(), net.own.as_ref().is_none_or(|(_, own)| own.answer().is_some()));
        if idle && net.own.as_ref().is_none_or(|(had, _)| *had != key) {
            let Advisor { helper, pool, .. } = advisor.clone();
            net.own = Some((key, Thought::about(move || helper.finish(&pool, &[], 1))));
        }
    }
    if asked && bench.help {
        bench.help = false;
        net.doing = begin(&bench, &net, cards).map(|doing| (bench.deck.clone(), doing));
        bench.thinking = net.doing.is_some();
    }
    if net.doing.as_ref().is_some_and(|(deck, doing)| {
        *deck != bench.deck || match doing {
            Doing::Finish(deck) => deck.answer().is_some(),
            Doing::Improve(swap) => swap.answer().is_some(),
        }
    }) {
        bench.thinking = false;
        // Of another deck by now, it isn't wanted.
        match net.doing.take().filter(|(deck, _)| *deck == bench.deck) {
            Some((_, Doing::Finish(deck))) => {
                let deck = deck.answer().expect("it is done");
                let pooled = bench.advisor.as_ref().is_some_and(|a| a.opened);
                bench.change(|old| old.rebuild(deck, pooled));
                let lands = deck.iter().filter(|make| card_def(**make).is_land()).count();
                bench.said = format!("Finished, with {} spells and {lands} lands.", deck.len() - lands);
            }
            Some((_, Doing::Improve(swap))) => {
                let pooled = bench.advisor.as_ref().is_some_and(|a| a.opened);
                bench.said = match swap.answer().expect("it is done") {
                    None => "It sees no better card for any of these.".into(),
                    Some(swap) => {
                        let (out, into) = (card_def(swap.out).name, card_def(swap.into).name);
                        bench.change(|deck| deck.trade(out, into, pooled));
                        format!("{into} is in for {out}.")
                    }
                };
            }
            None => {}
        }
    }
    let rating = rate(&bench, &net, cards);
    if bench.rating != rating {
        bench.rating = rating;
    }
}

fn begin(bench: &Bench, net: &Net, cards: &Cards) -> Option<Doing> {
    let advisor = bench.advisor.as_ref()?;
    let main = bench.deck.makes(Part::Main, cards);
    let Advisor { helper, pool, opened } = advisor.clone();
    if is_whole(&bench.deck) {
        return Some(Doing::Improve(Thought::about(move || helper.swap(&pool, &main))));
    }
    // Of nothing it is its own deck, which it may have already.
    let own = net.own.as_ref().filter(|(key, _)| opened && *key == advisor.key());
    let nothing = main.iter().all(|make| card_def(*make).is_basic());
    Some(Doing::Finish(match own.filter(|_| nothing) {
        Some((_, own)) => own.clone(),
        None => Thought::about(move || helper.finish(&pool, &main, 1)),
    }))
}

fn rate(bench: &Bench, net: &Net, cards: &Cards) -> Option<Rating> {
    let advisor = bench.advisor.as_ref().filter(|a| a.opened && bench.deck.size() == SIZE)?;
    let main = bench.deck.makes(Part::Main, cards);
    let lands = main.iter().filter(|make| card_def(**make).is_land()).count();
    if !LANDS.contains(&lands) {
        return Some(Rating::Lands { few: lands < *LANDS.start() });
    }
    let (key, own) = net.own.as_ref()?;
    let own = own.answer().filter(|_| *key == advisor.key())?;
    Some(Rating::of(advisor.helper.wins(&main, own)))
}

/// The cards found, in the order it would add them; those it wouldn't, or
/// doesn't know, after them as they were.
pub(super) fn rank(bench: &Bench, cards: &Cards, found: &mut [&'static cards::Card]) {
    if bench.filter.order != Order::Net {
        return;
    }
    let Some(advisor) = &bench.advisor else { return };
    let picks = advisor.picks(&bench.deck, cards);
    let place: std::collections::HashMap<_, _> = picks.iter().enumerate().map(|(i, name)| (*name, i)).collect();
    found.sort_by_key(|card| place.get(card.name).copied().unwrap_or(usize::MAX));
}
