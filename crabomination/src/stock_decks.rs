//! Decks for whoever comes without one: a few of sixty cards, with a
//! sideboard, for each [`CardPool`], and the famous ones
//! ([`crate::famous_decks`]) where any card will do.

use std::sync::LazyLock;

use crate::cube::{CardFactory, card_def};
use crate::famous_decks::FAMOUS_DECKS;
use crate::format::CardPool;

/// A deck to be dealt.
pub struct StockDeck {
    pub name: &'static str,
    /// The pool it was made for. A deck of one can also be played in the pools
    /// that hold all of its cards, but it isn't dealt there.
    pub pool: CardPool,
    /// It is of the World Championship of that year.
    pub of: Option<u16>,
    pub main: Vec<CardFactory>,
    pub side: Vec<CardFactory>,
}

impl StockDeck {
    /// Where it is from: "Modern", "World Championship 2000".
    pub fn detail(&self) -> String {
        match self.of {
            Some(year) => format!("World Championship {year}"),
            None => self.pool.label().into(),
        }
    }

    /// Whether any of its cards is a Universes Beyond one.
    pub fn is_beyond(&self) -> bool {
        self.main.iter().chain(&self.side).any(|f| crate::is_universes_beyond(card_def(*f).name))
    }
}

/// All of them, pool by pool, and then the famous ones.
pub static STOCK_DECKS: LazyLock<Vec<StockDeck>> = LazyLock::new(|| {
    let famous = FAMOUS_DECKS.iter().map(|deck| StockDeck {
        name: deck.title().leak(),
        pool: CardPool::Any,
        of: Some(deck.year),
        main: deck.main.clone(),
        side: deck.side.clone(),
    });
    read(include_str!("stock_decks/decks.txt")).into_iter().chain(famous).collect()
});

/// `# Pool | Name` and a decklist, as often as need be.
fn read(text: &'static str) -> Vec<StockDeck> {
    let deck = |text: &'static str| {
        let (head, list) = text.split_once('\n')?;
        let (pool, name) = head.split_once('|')?;
        let list = crate::decklist::parse_decklist(list);
        Some(StockDeck { name: name.trim(), pool: CardPool::named(pool)?, of: None, main: list.main, side: list.sideboard })
    };
    text.split("# ").filter_map(deck).collect()
}

/// Those for `pool`: every one there is where any card will do.
pub fn of_pool(pool: CardPool) -> Vec<&'static StockDeck> {
    STOCK_DECKS.iter().filter(|d| pool == CardPool::Any || d.pool == pool).collect()
}

/// The one by this name for `pool`, whatever its case.
pub fn named(pool: CardPool, name: &str) -> Option<&'static StockDeck> {
    of_pool(pool).into_iter().find(|d| d.name.eq_ignore_ascii_case(name))
}

/// A deck for each of `seats`, all different while there are enough.
pub fn deal(decks: Vec<&'static StockDeck>, seats: usize) -> Vec<&'static StockDeck> {
    use rand::seq::SliceRandom;
    let mut decks = decks;
    decks.shuffle(&mut rand::rng());
    decks.into_iter().cycle().take(seats).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{Deck, validate_full_deck};

    /// Every deck in the file is there, whole, and one its pool allows; and a
    /// table that bans Universes Beyond has them all too.
    #[test]
    fn every_stock_deck_is_legal() {
        let text = include_str!("stock_decks/decks.txt");
        let famous = FAMOUS_DECKS.len();
        assert_eq!(STOCK_DECKS.len() - famous, text.lines().filter(|l| l.starts_with('#')).count());
        assert!(STOCK_DECKS[STOCK_DECKS.len() - famous..].iter().all(|deck| deck.of.is_some() && !deck.is_beyond()));
        for deck in &STOCK_DECKS[..STOCK_DECKS.len() - famous] {
            let what = format!("{} ({})", deck.name, deck.pool.label());
            assert_eq!((deck.main.len(), deck.side.len()), (60, 15), "{what}");
            let [main, sideboard] = [&deck.main, &deck.side].map(|cards| cards.iter().map(|f| f()).collect());
            let cards = Deck { main, sideboard, ..Default::default() };
            assert_eq!(validate_full_deck(&cards, deck.pool.format()), Ok(()), "{what}");
            assert!(!deck.is_beyond(), "{what}");
        }
    }

    #[test]
    fn every_pool_has_two_decks_to_deal() {
        for pool in CardPool::ALL {
            let dealt = deal(of_pool(pool), 2);
            // By list, not name: Modern and Pauper each have a "Burn".
            assert!(!std::ptr::eq(dealt[0], dealt[1]), "{}", pool.label());
        }
        assert_eq!(named(CardPool::Pauper, "burn").unwrap().pool, CardPool::Pauper);
        assert!(named(CardPool::Standard, "Merfolk").is_none());
        assert_eq!(named(CardPool::Any, "jon finkel's tinker").unwrap().detail(), "World Championship 2000");
        assert!(named(CardPool::Vintage, "Jon Finkel's Tinker").is_none());
        assert_eq!(of_pool(CardPool::Any).len(), STOCK_DECKS.len());
    }
}
