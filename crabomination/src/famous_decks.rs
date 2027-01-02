//! Decks that made history: four of each World Championship from 1997 to 2004,
//! its winner's among them.
//!
//! They are as Wizards of the Coast printed them in its World Championship Decks,
//! each of which had a card with the list of the deck. `stock_decks/famous.txt` has
//! those, and they are dealt like the others of [`crate::stock_decks`] where any
//! card can be played.

use std::sync::LazyLock;

use crate::cube::CardFactory;

pub struct FamousDeck {
    pub year: u16,
    /// Who played it there.
    pub player: &'static str,
    /// What it is called. Those of before 2000 had no name on them.
    pub name: &'static str,
    /// It won.
    pub champion: bool,
    /// What it does.
    pub about: &'static str,
    /// One of them has 61 cards.
    pub main: Vec<CardFactory>,
    pub side: Vec<CardFactory>,
}

impl FamousDeck {
    /// "Jon Finkel's Tinker".
    pub fn title(&self) -> String {
        format!("{}'s {}", self.player, self.name)
    }
}

/// All of them: year by year, and in each the winner's first.
pub static FAMOUS_DECKS: LazyLock<Vec<FamousDeck>> = LazyLock::new(|| read(include_str!("stock_decks/famous.txt")));

/// `# year | player | name | champion or nothing | what it does` and a decklist, as
/// often as need be.
fn read(text: &'static str) -> Vec<FamousDeck> {
    let deck = |text: &'static str| {
        let (head, list) = text.split_once('\n')?;
        let mut head = head.split('|').map(str::trim);
        let mut next = || head.next();
        let (year, player, name) = (next()?.parse().ok()?, next()?, next()?);
        let (champion, about) = (next()? == "champion", next()?);
        let list = crate::decklist::parse_decklist(list);
        Some(FamousDeck { year, player, name, champion, about, main: list.main, side: list.sideboard })
    };
    text.split("# ").filter_map(deck).collect()
}

/// The places in [`FAMOUS_DECKS`] of those that won, the earliest first.
pub fn champions() -> impl Iterator<Item = usize> {
    FAMOUS_DECKS.iter().enumerate().filter(|(_, deck)| deck.champion).map(|(at, _)| at)
}

/// The years there are decks of.
pub fn years() -> Vec<u16> {
    let mut years: Vec<u16> = FAMOUS_DECKS.iter().map(|deck| deck.year).collect();
    years.dedup();
    years
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cube::card_def;
    use crate::decklist::parse_decklist;
    use crate::format::{CardPool, Deck, validate_full_deck};

    /// Every deck of the file is there, with every card of its list.
    #[test]
    fn the_decks_are_whole() {
        let text = include_str!("stock_decks/famous.txt");
        assert_eq!(FAMOUS_DECKS.len(), text.lines().filter(|line| line.starts_with('#')).count());
        for list in text.split("# ").skip(1) {
            assert_eq!(parse_decklist(list.split_once('\n').unwrap().1).unknown, []);
        }
        for deck in FAMOUS_DECKS.iter() {
            // The printed list of that one is of 61.
            let main = if (deck.year, deck.player) == (1997, "Jakub Šlemr") { 61 } else { 60 };
            assert_eq!((deck.main.len(), deck.side.len()), (main, 15), "{}", deck.title());
            let [main, sideboard] = [&deck.main, &deck.side].map(|cards| cards.iter().map(|card| card()).collect());
            let cards = Deck { main, sideboard, ..Default::default() };
            assert_eq!(validate_full_deck(&cards, CardPool::Any.format()), Ok(()), "{}", deck.title());
            assert!(deck.about.ends_with('.') && deck.about.len() < 140, "{}", deck.title());
        }
    }

    #[test]
    fn every_year_has_its_winner_and_three_more() {
        assert_eq!(years(), (1997..=2004).collect::<Vec<_>>());
        for year in years() {
            let of: Vec<&FamousDeck> = FAMOUS_DECKS.iter().filter(|deck| deck.year == year).collect();
            assert_eq!(of.iter().map(|deck| deck.champion).collect::<Vec<_>>(), [true, false, false, false], "{year}");
        }
        let finkel = FAMOUS_DECKS.iter().find(|deck| deck.player == "Jon Finkel").unwrap();
        assert_eq!((finkel.title().as_str(), finkel.year, finkel.champion), ("Jon Finkel's Tinker", 2000, true));
        assert_eq!(finkel.main.iter().filter(|card| card_def(**card).name == "Masticore").count(), 4);
    }

    /// `cargo test -p crabomination --lib famous -- --ignored --nocapture`: bots play every
    /// deck against the others of its year, and who wins.
    #[test]
    #[ignore = "a minute of games, for a look"]
    fn bots_play_them() {
        use crate::recommend::Pilot;
        use crate::server::EvalWeights;
        let pairs: Vec<(usize, usize)> =
            (0..FAMOUS_DECKS.len()).flat_map(|a| (a / 4 * 4..a / 4 * 4 + 4).filter(move |b| *b != a).map(move |b| (a, b))).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let won = std::sync::Mutex::new(vec![0; FAMOUS_DECKS.len()]);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                let work = || {
                    while let Some((a, b)) = pairs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let main = |at: usize| FAMOUS_DECKS[at].main.iter().map(|card| crate::cube::card_arc(*card)).collect::<Vec<_>>();
                        let mut game = crate::draft::deal_limited([main(*a), main(*b)].iter().map(Vec::as_slice));
                        let seed = (a * 100 + b) as u64;
                        game.rng.reseed(seed);
                        game.roll_for_first_turn();
                        let pilot = Pilot::Scored(EvalWeights::default().with_fra_fixes());
                        let began = std::time::Instant::now();
                        let end = crate::pod::play_pod_game_observed(&game, &[pilot, pilot], 8000, seed, None, None, None);
                        let names = [FAMOUS_DECKS[*a].title(), FAMOUS_DECKS[*b].title()];
                        println!("{names:?}: {:?} in {} turns, {:.1?}", end.winner.map(|at| &names[at]), end.turns, began.elapsed());
                        if let Some(winner) = end.winner {
                            won.lock().unwrap()[[*a, *b][winner]] += 1;
                        }
                    }
                };
                std::thread::Builder::new().stack_size(crate::server::ENGINE_STACK_BYTES).spawn_scoped(scope, work).unwrap();
            }
        });
        for (deck, won) in FAMOUS_DECKS.iter().zip(won.lock().unwrap().iter()) {
            println!("{}: {won} of 6", deck.title());
        }
    }
}
