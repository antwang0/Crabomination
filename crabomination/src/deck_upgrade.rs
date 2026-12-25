//! A better card for one of a deck's: the trade after which bots would win the
//! most games with it, by the model in [`crate::deck_odds`].
//!
//! The model adds a deck up card by card, so on its own it would trade the
//! cards that a deck is built around for good ones that do nothing there. What
//! a deck is about is taken from the words of its cards' rules
//! ([`definition_tokens`](crate::server::card_tokens::definition_tokens)) that
//! are far more common in it than elsewhere, a creature type or a mechanic,
//! and a card with those counts for more here ([`OF_THE_PLAN`]).
//!
//! Lands stay, and so does what makes mana: how much of that a deck wants is a
//! matter of the whole of it.

use std::cmp::Ordering;

use crate::cube::{CardFactory, card_def};
use crate::deck_odds::{self, duel_score, pod_score, words_of};
use crate::fxhash::{HashMap, HashSet};

/// What a card that is as much of the deck's plan as its others are is worth
/// more than one that isn't at all, in the model's units.
const OF_THE_PLAN: f32 = 0.06;
/// How many cards of a deck it takes to make a plan.
const A_PLAN: usize = 4;
/// How many of the deck's cards could go, and how many of each mana value could
/// come in, creatures and others, that are looked at together.
const OUT: usize = 16;
const IN: usize = 4;

/// Some copies of a card for as many of another.
#[derive(Debug, Clone, Copy)]
pub struct Upgrade {
    pub out: CardFactory,
    pub into: CardFactory,
    pub copies: usize,
    /// The deck's score before and after it.
    pub before: f32,
    pub after: f32,
}

/// The best trade of a spell of `main` for one of `offered`: cards that the
/// deck's colors allow. `room` is how many more copies of a card it may have,
/// and `may` has the last word. `None` if the deck wins as much without any.
pub fn best_upgrade(
    commanders: &[CardFactory],
    main: &[CardFactory],
    offered: &[CardFactory],
    room: impl Fn(CardFactory) -> usize,
    may: impl Fn(&Upgrade) -> bool,
) -> Option<Upgrade> {
    let name = |make: CardFactory| card_def(make).name;
    let mut copies: HashMap<&'static str, usize> = HashMap::default();
    let mut spells: Vec<CardFactory> = Vec::new();
    for &make in main.iter().filter(|make| !card_def(**make).is_land()) {
        let n = copies.entry(name(make)).or_default();
        *n += 1;
        if *n == 1 {
            spells.push(make);
        }
    }

    let duel = commanders.is_empty();
    let plan = Plan::of(&spells, offered);
    let worth = |make: &CardFactory| deck_odds::card_worth(duel, card_def(*make)) + OF_THE_PLAN * plan.has(*make);

    let mut out: Vec<(CardFactory, f32)> =
        spells.iter().filter(|make| !crate::sideboard::makes_mana(card_def(**make))).map(|make| (*make, worth(make))).collect();
    out.sort_by(|a, b| by_worth(a, b).reverse());
    out.truncate(OUT);
    let mut into: Vec<(CardFactory, f32)> = offered
        .iter()
        .filter(|make| {
            let def = card_def(**make);
            // Of one that bots never had the model has only its words to go by.
            !def.is_land() && deck_odds::is_known(duel, def.name)
        })
        .map(|make| (*make, worth(make)))
        .collect();
    into.sort_by(by_worth);
    let mut of_a_kind: HashMap<(u32, bool), usize> = HashMap::default();
    let mut seen: HashSet<&'static str> = HashSet::default();
    into.retain(|(make, _)| {
        let def = card_def(*make);
        let kind = of_a_kind.entry((def.cost.cmc().min(7), def.is_creature())).or_default();
        let good = *kind < IN && room(*make) > 0 && seen.insert(def.name);
        *kind += usize::from(good);
        good
    });

    let score = |main: &[CardFactory]| match duel {
        true => duel_score(main.iter().map(|make| card_def(*make))),
        false => pod_score(commanders.iter().map(|make| card_def(*make)), main.iter().map(|make| card_def(*make))),
    };
    let before = score(main);
    let mut found: Vec<(f32, Upgrade)> = Vec::new();
    for (out, _) in out {
        for &(into, _) in into.iter().filter(|(make, _)| name(*make) != name(out)) {
            let n = copies[name(out)].min(room(into));
            let mut left = n;
            let trade = |make: &CardFactory| {
                let this = left > 0 && name(*make) == name(out);
                left -= usize::from(this);
                if this { into } else { *make }
            };
            let after = score(&main.iter().map(trade).collect::<Vec<_>>());
            let gain = after - before;
            let value = gain + OF_THE_PLAN * n as f32 * (plan.has(into) - plan.has(out));
            if gain > 0.0 && value > 0.0 {
                found.push((value, Upgrade { out, into, copies: n, before, after }));
            }
        }
    }
    found.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    found.into_iter().map(|(_, upgrade)| upgrade).find(may)
}

/// The most first, and by name between two alike: the order they come in is
/// the catalog's.
fn by_worth((a, x): &(CardFactory, f32), (b, y): &(CardFactory, f32)) -> Ordering {
    y.total_cmp(x).then_with(|| card_def(*a).name.cmp(card_def(*b).name))
}

/// The words of a deck's plan, each with how much it says of a card that it is
/// a part of it.
struct Plan {
    words: HashMap<u16, f32>,
    /// What the deck's cards have of it, one like another.
    usual: f32,
}

impl Plan {
    fn of(spells: &[CardFactory], others: &[CardFactory]) -> Plan {
        let count = |cards: &[CardFactory]| {
            let mut n: HashMap<u16, usize> = HashMap::default();
            for make in cards {
                for word in words_of(card_def(*make)).iter() {
                    *n.entry(*word).or_default() += 1;
                }
            }
            n
        };
        let (here, there) = (count(spells), count(others));
        let words = here
            .into_iter()
            .filter(|(_, n)| *n >= A_PLAN)
            .map(|(word, n)| {
                let share = n as f32 / spells.len() as f32;
                let usual = there.get(&word).map_or(0.0, |n| *n as f32 / others.len() as f32);
                (word, share * (share / (usual + 0.01)).ln().max(0.0))
            })
            .collect();
        let mut plan = Plan { words, usual: 1.0 };
        let all: f32 = spells.iter().map(|make| plan.has(*make)).sum();
        plan.usual = Some(all / spells.len() as f32).filter(|usual| *usual > 0.0).unwrap_or(1.0);
        plan
    }

    /// How much of it a card has: 1 is as much as the deck's own do. A long
    /// text has more words of any kind.
    fn has(&self, make: CardFactory) -> f32 {
        let words = words_of(card_def(make));
        let sum: f32 = words.iter().filter_map(|word| self.words.get(word)).sum();
        (sum / (words.len() as f32).max(1.0).sqrt() / self.usual).min(2.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card_registry::factory_by_name;

    fn cards(list: &[(&str, usize)]) -> Vec<CardFactory> {
        let copies = |(name, n): &(&str, usize)| vec![factory_by_name(name).unwrap_or_else(|| panic!("{name}")); *n];
        list.iter().flat_map(copies).collect()
    }

    fn names(upgrade: Upgrade) -> (&'static str, &'static str, usize) {
        (card_def(upgrade.out).name, card_def(upgrade.into).name, upgrade.copies)
    }

    const GOBLINS: [(&str, usize); 10] = [
        ("Goblin Guide", 4), ("Goblin King", 4), ("Goblin Chieftain", 4), ("Goblin Warchief", 4),
        ("Goblin Matron", 4), ("Goblin Piledriver", 4), ("Mogg Fanatic", 4), ("Goblin Ringleader", 4),
        ("Razortooth Rats", 4), ("Mountain", 24),
    ];

    /// The one card that isn't a part of the deck goes, for one of the same
    /// kind, and the lands stay.
    #[test]
    fn what_is_not_of_the_plan_goes_first() {
        let main = cards(&GOBLINS);
        let offered = cards(&[("Lightning Bolt", 1), ("Mountain", 1), ("Goblin Lackey", 1)]);
        let upgrade = best_upgrade(&[], &main, &offered, |_| 4, |_| true).expect("rats are no goblins");
        let (out, into, n) = names(upgrade);
        assert_eq!((out, n), ("Razortooth Rats", 4));
        assert!(["Lightning Bolt", "Goblin Lackey"].contains(&into), "{into}");
        assert!(upgrade.after > upgrade.before);
    }

    /// No more of a card than there may be, none that may not be, and none if
    /// there is nothing better.
    #[test]
    fn it_keeps_to_what_it_is_told() {
        let main = cards(&GOBLINS);
        let offered = cards(&[("Lightning Bolt", 1), ("Goblin Lackey", 1)]);
        let one = best_upgrade(&[], &main, &offered, |_| 1, |_| true).unwrap();
        assert_eq!(one.copies, 1);
        let first = names(one).1;
        let other = best_upgrade(&[], &main, &offered, |_| 1, |u| card_def(u.into).name != first);
        assert!(other.is_none_or(|u| names(u).1 != first));
        assert!(best_upgrade(&[], &main, &offered, |_| 0, |_| true).is_none());
        assert!(best_upgrade(&[], &main, &cards(&[("Razortooth Rats", 1)]), |_| 4, |_| true).is_none());
    }
}
