//! Advice beside the builder. For decks of the two sets that the deck net knows
//! ([`DeckHelper`]): what it would add next, the rest of the deck, a better card
//! for one that is in it, and how the deck compares with the one it would have
//! built itself. For a whole deck of another kind, a better card for one that
//! is in it, by how bots do with such decks ([`deck_upgrade`]).
//!
//! Both take seconds in a debug build, so they think on a thread and [`think`]
//! takes up the answer.

use std::sync::{Arc, OnceLock};

use bevy::prelude::*;
use crabomination::cube::{CardFactory, card_def};
use crabomination::deck_helper::DeckHelper;
use crabomination::deck_upgrade::{self, Upgrade};
use crabomination::{bracket, deck_odds};
use crabomination::fra_mode::SealedSet;

use super::cards::{self, Cards};
use super::deck::{Deck, Part};
use super::{Bench, Order};
use crate::menu::MatchFormat;

/// The size of the decks it builds, and the only one it can judge.
const SIZE: usize = 40;
/// How many lands the decks had that it learned from, give or take.
const LANDS: std::ops::RangeInclusive<usize> = 14..=20;

/// How many play in the Commander games whose odds are told.
pub(super) const POD: usize = 4;

/// Who has advice for the deck.
#[derive(Clone, Debug)]
pub(super) enum Advisor {
    Net(Net),
    /// The odds model, for a deck that can be played in this format.
    Odds(MatchFormat),
}

impl Advisor {
    /// `None` for a deck there is no help with. `pooled`: it is built from what
    /// is in its sideboard. `whole`: it can be played as it is.
    pub(super) fn of(deck: &Deck, format: MatchFormat, pooled: bool, whole: bool, cards: &Cards) -> Option<Advisor> {
        match format {
            MatchFormat::Sealed | MatchFormat::Sos => Net::of(deck, format, pooled, cards).map(Advisor::Net),
            MatchFormat::COMMANDER | MatchFormat::Constructed(_) if whole && !pooled => Some(Advisor::Odds(format)),
            _ => None,
        }
    }

    pub(super) fn net(&self) -> Option<&Net> {
        match self {
            Advisor::Net(net) => Some(net),
            Advisor::Odds(_) => None,
        }
    }
}

/// The deck net, and what it is asked about: a deck, and the cards that could go
/// in it.
#[derive(Clone, Debug)]
pub(super) struct Net {
    helper: DeckHelper,
    pool: Vec<CardFactory>,
    /// The pool is the player's own, not every card of the set.
    opened: bool,
}

impl Net {
    fn of(deck: &Deck, format: MatchFormat, pooled: bool, cards: &Cards) -> Option<Net> {
        let main = deck.makes(Part::Main, cards);
        if pooled {
            let pool: Vec<_> = main.into_iter().chain(deck.makes(Part::Side, cards)).collect();
            return Some(Net { helper: DeckHelper::for_cards(&pool)?, pool, opened: true });
        }
        let helper = if main.iter().all(|make| card_def(*make).is_land()) {
            DeckHelper { set: if format == MatchFormat::Sos { SealedSet::Sos } else { SealedSet::current() } }
        } else {
            DeckHelper::for_cards(&main)?
        };
        let pool = helper.every_card().into_iter().chain(main).collect();
        Some(Net { helper, pool, opened: false })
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
pub(super) struct Thought<T>(Arc<OnceLock<T>>);

impl<T> Clone for Thought<T> {
    fn clone(&self) -> Self {
        Thought(self.0.clone())
    }
}

impl<T: Send + Sync + 'static> Thought<T> {
    pub(super) fn about(what: impl FnOnce() -> T + Send + 'static) -> Thought<T> {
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

    pub(super) fn answer(&self) -> Option<&T> {
        self.0.get()
    }
}

/// What a press of its button gets.
enum Doing {
    Finish(Thought<Vec<CardFactory>>),
    Improve(Thought<Option<Trade>>),
}

/// Copies of a card for as many of another, and what that is good for.
#[derive(Clone)]
struct Trade {
    out: &'static str,
    into: &'static str,
    copies: usize,
    why: String,
}

/// What has been thought of, and what is being thought about.
#[derive(Resource, Default)]
pub(super) struct Thoughts {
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
    /// A Commander deck's chance against stock decks, in percent.
    Wins(u8),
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

    pub(super) fn words(self) -> String {
        let words = match self {
            Rating::Wins(percent) => return format!("{percent}% in a game of four"),
            Rating::Ahead => "Better than its build",
            Rating::Level => "Level with its build",
            Rating::Behind => "A bit behind its build",
            Rating::FarBehind => "Well behind its build",
            Rating::Lands { few: true } => "Too few lands to rate",
            Rating::Lands { few: false } => "Too many lands to rate",
        };
        words.into()
    }
}

/// A deck's chance in a Commander game against stock decks.
pub(super) fn wins(deck: &Deck, cards: &Cards) -> f32 {
    let [commanders, main] = [Part::Commander, Part::Main].map(|part| deck.makes(part, cards));
    deck_odds::against_stock(score(&commanders, &main), POD)
}

pub(super) fn score(commanders: &[CardFactory], main: &[CardFactory]) -> f32 {
    let [commanders, main] = [commanders, main].map(|makes| makes.iter().map(|make| card_def(*make)));
    deck_odds::pod_score(commanders, main)
}

/// Whether there is a deck to improve on, rather than to finish. Of one that
/// isn't, only the net has something to say.
pub(super) fn is_whole(deck: &Deck) -> bool {
    deck.size() >= SIZE
}

/// Do what was asked of it, take up what it came to, and rate the deck.
pub(super) fn think(mut bench: ResMut<Bench>, mut net: ResMut<Thoughts>) {
    let Some(cards) = cards::ready() else { return };
    let asked = bench.is_changed();
    if let Some(advisor) = bench.net().filter(|a| asked && a.opened) {
        // One at a time: the pool can change while it thinks.
        let (key, idle) = (advisor.key(), net.own.as_ref().is_none_or(|(_, own)| own.answer().is_some()));
        if idle && net.own.as_ref().is_none_or(|(had, _)| *had != key) {
            let Net { helper, pool, .. } = advisor.clone();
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
                let pooled = bench.net().is_some_and(|a| a.opened);
                bench.change(|old| old.rebuild(deck, pooled));
                let lands = deck.iter().filter(|make| card_def(**make).is_land()).count();
                bench.said = format!("Finished, with {} spells and {lands} lands.", deck.len() - lands);
            }
            Some((_, Doing::Improve(swap))) => {
                let pooled = bench.net().is_some_and(|a| a.opened);
                bench.said = match swap.answer().expect("it is done") {
                    None => "It sees no better card for any of these.".into(),
                    Some(Trade { out, into, copies, why }) => {
                        bench.change(|deck| (0..*copies).for_each(|_| deck.trade(out, into, pooled)));
                        bench.tried.push(into);
                        match copies {
                            1 => format!("{into} is in for {out}{why}."),
                            n => format!("{n} {into} are in for {n} {out}{why}."),
                        }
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

fn begin(bench: &Bench, net: &Thoughts, cards: &'static Cards) -> Option<Doing> {
    let main = bench.deck.makes(Part::Main, cards);
    // What it brought in and the player took out again isn't wanted.
    let unwanted: Vec<_> = bench.tried.iter().copied().filter(|name| bench.deck.copies_in_all(name) == 0).collect();
    let advisor = match bench.advisor.as_ref()? {
        Advisor::Net(net) => net,
        Advisor::Odds(format) => {
            let (deck, format) = (bench.deck.clone(), *format);
            return Some(Doing::Improve(Thought::about(move || upgrade(&deck, format, &unwanted, cards))));
        }
    };
    let Net { helper, mut pool, opened } = advisor.clone();
    if is_whole(&bench.deck) {
        return Some(Doing::Improve(Thought::about(move || {
            let had = |make: &CardFactory| !main.iter().any(|own| card_def(*own).name == card_def(*make).name);
            pool.retain(|make| !(unwanted.contains(&card_def(*make).name) && had(make)));
            let swap = helper.swap(&pool, &main)?;
            let [out, into] = [swap.out, swap.into].map(|make| card_def(make).name);
            Some(Trade { out, into, copies: 1, why: String::new() })
        })));
    }
    // Of nothing it is its own deck, which it may have already.
    let own = net.own.as_ref().filter(|(key, _)| opened && *key == advisor.key());
    let nothing = main.iter().all(|make| card_def(*make).is_basic());
    Some(Doing::Finish(match own.filter(|_| nothing) {
        Some((_, own)) => own.clone(),
        None => Thought::about(move || helper.finish(&pool, &main, 1)),
    }))
}

/// The trade after which bots would win the most with `deck`.
fn upgrade(deck: &Deck, format: MatchFormat, unwanted: &[&str], cards: &Cards) -> Option<Trade> {
    let [commanders, main] = [Part::Commander, Part::Main].map(|part| deck.makes(part, cards));
    let colors = deck.identity(cards).unwrap_or_else(|| deck.colors(cards));
    let rules = crate::deck_import::rules(format);
    let offered: Vec<CardFactory> = cards
        .offered()
        .filter(|card| card.identity.is_subset_of(colors) && !unwanted.contains(&card.name))
        .filter(|card| rules.legality(card.name).is_allowed())
        .map(|card| card.make)
        .collect();
    let room = |make: CardFactory| {
        let Some(card) = cards.get(card_def(make).name) else { return 0 };
        let has = deck.copies_in_all(card.name);
        (1..=4).take_while(|more| card.may_have(has + more, format)).count()
    };
    // Better cards of the same bracket.
    let bracket = deck.identity(cards).map(|_| bracket::check(deck.names()).bracket);
    let may = |up: &Upgrade| {
        let [out, into] = [up.out, up.into].map(|make| card_def(make).name);
        let after = || deck.names().filter(|name| *name != out).chain([into]);
        bracket.is_none_or(|bracket| bracket::check(after()).bracket <= bracket)
    };
    let up = deck_upgrade::best_upgrade(&commanders, &main, &offered, room, may)?;
    let why = match commanders.is_empty() {
        true => {
            let wins = deck_odds::odds(&[up.after, up.before])[0];
            format!(": bots would win {:.0}% of games with it against the deck as it was", 100.0 * wins)
        }
        // The odds go up by three times what the bots' wins did, with cards
        // that the odds themselves picked (ML_NOTES "Deck odds").
        false => ": bots would win more games of four with it, but the win odds overstate how many".into(),
    };
    Some(Trade { out: card_def(up.out).name, into: card_def(up.into).name, copies: up.copies, why })
}

fn rate(bench: &Bench, net: &Thoughts, cards: &Cards) -> Option<Rating> {
    if let Some(Advisor::Odds(MatchFormat::COMMANDER)) = bench.advisor {
        return bench.wins(cards).map(|wins| Rating::Wins((100.0 * wins).round() as u8));
    }
    let advisor = bench.net().filter(|a| a.opened && bench.deck.size() == SIZE)?;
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
    let Some(advisor) = bench.net() else { return };
    let picks = advisor.picks(&bench.deck, cards);
    let place: std::collections::HashMap<_, _> = picks.iter().enumerate().map(|(i, name)| (*name, i)).collect();
    found.sort_by_key(|card| place.get(card.name).copied().unwrap_or(usize::MAX));
}
