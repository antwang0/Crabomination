//! The combos in a deck, and those that it is one card short of: cards that together do
//! something over and over, or win the game there and then. They are those that
//! Commander Spellbook (<https://commanderspellbook.com>) knows and people play, listed by
//! `scripts/combos.py`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Cards that do something together.
#[derive(PartialEq, Eq, Debug)]
pub struct Combo {
    pub cards: Box<[&'static str]>,
    /// What comes of it, such as "Infinite damage": at most three things, the best first.
    pub results: Box<[&'static str]>,
    /// Which of the cards have to be commanders, a bit for each.
    leads: u8,
    /// Commander Spellbook's name for it.
    id: Box<str>,
}

impl Combo {
    /// Its page, which says how it works.
    pub fn page(&self) -> String {
        format!("https://commanderspellbook.com/combo/{}/", self.id)
    }

    /// The same for a program to read, as JSON.
    pub fn about(&self) -> String {
        format!("https://backend.commanderspellbook.com/variants/{}/", self.id)
    }

    /// The name of it there.
    pub fn id(&self) -> &str {
        &self.id
    }

    fn leads(&self, piece: usize) -> bool {
        self.leads >> piece & 1 == 1
    }
}

struct List {
    /// The most played first.
    combos: Vec<Combo>,
    /// Where each card is in them.
    of: HashMap<&'static str, Vec<(u32, u8)>>,
}

static LIST: LazyLock<List> = LazyLock::new(|| read(include_str!("combos/list.txt")));

fn read(text: &'static str) -> List {
    let mut lists = text.splitn(3, "\n\n");
    let mut lines = || lists.next().unwrap_or_default().lines();
    let results: Vec<&str> = lines().collect();
    let cards: Vec<(&str, &str)> = lines().filter_map(|line| line.split_once('\t')).collect();
    let (mut combos, mut of) = (Vec::new(), HashMap::<_, Vec<_>>::new());
    for (pieces, makes) in lines().filter_map(|line| line.split_once('\t')) {
        let (mut leads, mut names, mut ids) = (0, Vec::new(), Vec::new());
        for (i, piece) in pieces.split(' ').enumerate() {
            let number = piece.trim_start_matches('!');
            leads |= u8::from(number != piece) << i;
            let Some((name, id)) = number.parse().ok().and_then(|n: usize| cards.get(n)) else { continue };
            of.entry(*name).or_default().push((combos.len() as u32, i as u8));
            names.push(*name);
            ids.push(*id);
        }
        let makes = makes.split(' ').filter_map(|n| results.get(n.parse::<usize>().ok()?).copied());
        combos.push(Combo { cards: names.into(), results: makes.collect(), leads, id: ids.join("-").into() });
    }
    List { combos, of }
}

/// A card that a deck doesn't have, and the combos it would have with it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Missing {
    pub card: &'static str,
    pub combos: Vec<&'static Combo>,
}

/// The combos of a deck.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Found {
    /// It has all the cards of these, the most played first.
    pub whole: Vec<&'static Combo>,
    /// One card away from others.
    pub missing: Vec<Missing>,
}

impl Found {
    /// Those in a deck with the cards of these `names`, its `commanders` among them. It may
    /// have the cards that `fit`.
    pub fn of<'a>(
        names: impl IntoIterator<Item = &'a str>,
        commanders: &[&str],
        fit: impl Fn(&'static str) -> bool,
    ) -> Found {
        let list = &*LIST;
        // Which of its cards are there, a bit for each.
        let mut there: HashMap<u32, u8> = HashMap::new();
        for name in names.into_iter().collect::<HashSet<_>>() {
            for (combo, piece) in list.of.get(name).into_iter().flatten() {
                if !list.combos[*combo as usize].leads(*piece as usize) || commanders.contains(&name) {
                    *there.entry(*combo).or_default() |= 1 << piece;
                }
            }
        }
        let mut found: Vec<_> = there.into_iter().collect();
        found.sort_unstable();
        let (mut whole, mut missing) = (Vec::new(), Vec::<Missing>::new());
        let (mut place, mut unfit) = (HashMap::new(), HashSet::new());
        for (combo, there) in found {
            let combo = &list.combos[combo as usize];
            let absent = !there & ((1u16 << combo.cards.len()) - 1) as u8;
            match absent.count_ones() {
                0 => whole.push(combo),
                1 => {
                    let piece = absent.trailing_zeros() as usize;
                    let card = combo.cards[piece];
                    if combo.leads(piece) || unfit.contains(card) {
                        continue;
                    }
                    let at = match place.get(card) {
                        Some(at) => *at,
                        None if !fit(card) => {
                            unfit.insert(card);
                            continue;
                        }
                        None => {
                            place.insert(card, missing.len());
                            missing.push(Missing { card, combos: Vec::new() });
                            missing.len() - 1
                        }
                    };
                    missing[at].combos.push(combo);
                }
                _ => {}
            }
        }
        Found { whole, missing }
    }

    pub fn is_empty(&self) -> bool {
        self.whole.is_empty() && self.missing.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_of_the_combos_is_the_games() {
        let list = &*LIST;
        assert!(list.combos.len() > 30_000, "{}", list.combos.len());
        let unknown: Vec<_> = list.of.keys().filter(|name| crate::catalog::lookup_by_name(name).is_none()).collect();
        assert!(unknown.is_empty(), "{unknown:?}");
        for combo in &list.combos {
            let n = combo.cards.len();
            assert!((2..=5).contains(&n) && (1..=3).contains(&combo.results.len()), "{combo:?}");
            assert_eq!(combo.id.split('-').count(), n, "{combo:?}");
            let ids: Vec<u32> = combo.id.split('-').map(|id| id.parse().unwrap()).collect();
            assert!(ids.is_sorted(), "{combo:?}");
        }
    }

    #[test]
    fn a_deck_has_combos_and_is_a_card_away_from_others() {
        let has = |combos: &[&Combo], cards: [&str; 2]| {
            combos.iter().any(|c| c.cards.len() == 2 && cards.iter().all(|card| c.cards.contains(card)))
        };
        let found = Found::of(["Thassa's Oracle", "Demonic Consultation", "Island"], &[], |_| true);
        assert!(has(&found.whole, ["Thassa's Oracle", "Demonic Consultation"]), "{:?}", found.whole);
        assert!(found.whole[0].results.iter().any(|what| what.contains("Win the game")), "{:?}", found.whole[0]);
        let pact = found.missing.iter().find(|m| m.card == "Tainted Pact").expect("the other way to the same");
        assert!(has(&pact.combos, ["Thassa's Oracle", "Tainted Pact"]), "{pact:?}");

        // Nor one that it can't have.
        let found = Found::of(["Thassa's Oracle", "Island"], &[], |card| card != "Tainted Pact");
        assert!(found.whole.is_empty());
        assert!(found.missing.iter().all(|m| m.card != "Tainted Pact"));
        assert!(found.missing.iter().any(|m| m.card == "Demonic Consultation"));
    }

    #[test]
    fn some_need_a_certain_commander() {
        let combo = LIST.combos.iter().find(|combo| combo.leads == 1).expect("there are some");
        let of = |commanders: &[&str]| Found::of(combo.cards.iter().copied(), commanders, |_| true);
        assert!(!of(&[]).whole.contains(&combo), "{combo:?}");
        assert!(of(&combo.cards[..1]).whole.contains(&combo), "{combo:?}");
        // It isn't a card to put in.
        let without = Found::of(combo.cards[1..].iter().copied(), &[], |_| true);
        assert!(!without.missing.iter().any(|m| m.combos.contains(&combo)), "{combo:?}");
    }
}
