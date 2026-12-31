//! The learned sealed builder ([`crate::deck_policy`], [`crate::deck_value`])
//! as a second opinion for someone building a deck by hand: which card next,
//! the rest of the deck, one card for another, and how the deck would do.
//!
//! The nets were trained on six-pack pools of two sets and know no other
//! card, so there is a helper only for those ([`DeckHelper::for_cards`]). The
//! value compares builds of *one pool*: between decks of different pools its
//! numbers mean nothing (ML_NOTES "A deck net that builds decks", step 5).
//!
//! A deck that has to be done now is finished whatever its cards are
//! ([`finish_deck`]).

use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::cube::{CardFactory, card_def};
use crate::deck_policy::{Swap, best_swap};
use crate::deck_value::DeckValue;
use crate::draft::{basic_land_factory, colors_of_cost, suggest_basic_split, suggest_main_deck, top_two_colors};
use crate::fra_mode::{FraPacks, SealedSet};
use crate::mana::Color;
use crate::selfplay::{fra_deck_value, sealed_deck_policy, sealed_valued_opts, sos_deck_value};

/// How many decks it samples to finish one, besides
/// [`sealed_valued_opts`]'s: as the sealed opponent does.
const SAMPLES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeckHelper {
    pub set: SealedSet,
}

fn value_of(set: SealedSet) -> &'static DeckValue {
    match set {
        SealedSet::Sos => sos_deck_value(),
        SealedSet::Fra => fra_deck_value(),
        // Never a helper's, which is one of the two above.
        SealedSet::Printed(_) => sos_deck_value(),
    }
}

impl DeckHelper {
    /// The helper for a pool or a deck that is mostly of one of its sets.
    /// Lands say nothing of that.
    pub fn for_cards(cards: &[CardFactory]) -> Option<DeckHelper> {
        let spells: Vec<&str> = cards.iter().map(|f| card_def(*f)).filter(|d| !d.is_land()).map(|d| d.name).collect();
        let known = |set| spells.iter().filter(|name| value_of(set).knows(name)).count();
        let set = [SealedSet::Sos, SealedSet::Fra].into_iter().max_by_key(|&set| known(set))?;
        (!spells.is_empty() && known(set) * 2 >= spells.len()).then_some(DeckHelper { set })
    }

    /// Every card of the set, once: the pool of someone who hasn't one.
    pub fn every_card(self) -> Vec<CardFactory> {
        match self.set {
            SealedSet::Fra => FraPacks::get().all().collect(),
            SealedSet::Sos => crate::draft::sos_draft_pool_ref().to_vec(),
            SealedSet::Printed(_) => self.set.draft_pool().factories(),
        }
    }

    /// The cards of `pool` that aren't in `deck` yet, the one the policy
    /// would add next first. Lands, and cards it doesn't know, aren't in it.
    pub fn picks(self, pool: &[CardFactory], deck: &[CardFactory]) -> Vec<CardFactory> {
        let mut scored = sealed_deck_policy().step(pool, &spells(deck)).cards;
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored.into_iter().map(|(card, _)| card).collect()
    }

    /// Forty cards: every spell and nonbasic land of `deck`, the best the
    /// nets can make of the rest from `pool`, and the basics for it. It
    /// weighs some sixty decks: a fraction of a second optimized, five
    /// seconds not.
    pub fn finish(self, pool: &[CardFactory], deck: &[CardFactory], seed: u64) -> Vec<CardFactory> {
        let mut done = sealed_deck_policy().finish_valued_with(
            pool,
            &spells(deck),
            value_of(self.set),
            SAMPLES,
            &mut StdRng::seed_from_u64(seed),
            &sealed_valued_opts(),
        );
        // A land somebody chose stays too, in place of a basic there are
        // most of.
        let is_basic = |f: &CardFactory| card_def(*f).is_basic();
        let copies = |deck: &[CardFactory], f: CardFactory| deck.iter().filter(|g| card_def(**g).name == card_def(f).name).count();
        for &land in deck.iter().filter(|f| card_def(**f).is_land() && !is_basic(f)) {
            if copies(&done, land) < copies(deck, land)
                && let Some(i) = (0..done.len()).filter(|&i| is_basic(&done[i])).max_by_key(|&i| copies(&done, done[i]))
            {
                done[i] = land;
            }
        }
        done
    }

    /// The one swap that would help `deck` most, if any would.
    pub fn swap(self, pool: &[CardFactory], deck: &[CardFactory]) -> Option<Swap> {
        best_swap(pool, deck, value_of(self.set))
    }

    /// The share of games `deck` should win against `other`, both built from
    /// one pool. Good for which of the two is better, and too sure of how
    /// much: of worse builds against its own it said 32 %, and they won 41 %
    /// of 208 bot games (2026-12-23).
    pub fn wins(self, deck: &[CardFactory], other: &[CardFactory]) -> f64 {
        let value = value_of(self.set);
        1.0 / (1.0 + (value.value(other) - value.value(deck)).exp())
    }
}

fn spells(deck: &[CardFactory]) -> Vec<CardFactory> {
    deck.iter().copied().filter(|f| !card_def(*f).is_land()).collect()
}

/// The size of a limited deck.
const SIZE: usize = 40;
/// How many spells it usually has.
const SPELLS: usize = 23;
/// With more than this there is no room for the lands: they are what the deck
/// was to be picked from.
const MOST_SPELLS: usize = 26;

/// A deck of `pool` for someone who ran out of time over `begun`: that with
/// what it lacks, or if there are too many spells in it the best of them. The
/// nets do it if they know the cards, and otherwise a rule of thumb
/// ([`suggest_main_deck`]).
pub fn finish_deck(pool: &[CardFactory], begun: &[CardFactory], seed: u64) -> Vec<CardFactory> {
    let too_many = Some(spells(begun)).filter(|spells| spells.len() > MOST_SPELLS);
    match (DeckHelper::for_cards(pool), too_many) {
        (Some(helper), Some(theirs)) => {
            let mut best = spells(&helper.finish(&theirs, &[], seed));
            best.extend(begun.iter().filter(|f| card_def(**f).is_land()));
            helper.finish(pool, &best, seed)
        }
        (Some(helper), None) => helper.finish(pool, begun, seed),
        (None, Some(theirs)) => fill_up(pool, suggest_main_deck(&theirs, SPELLS).0, begun),
        (None, None) => fill_up(pool, spells(begun), begun),
    }
}

/// `spells`, the lands of `begun`, and the best of `pool` in the same two
/// colors, up to [`SPELLS`] of them. Then basics.
fn fill_up(pool: &[CardFactory], spells: Vec<CardFactory>, begun: &[CardFactory]) -> Vec<CardFactory> {
    let (mut deck, mut rest) = (spells, self::spells(pool));
    for card in &deck {
        if let Some(at) = rest.iter().position(|f| card_def(*f).name == card_def(*card).name) {
            rest.swap_remove(at);
        }
    }
    let colors = top_two_colors(if deck.is_empty() { &rest } else { &deck });
    rest.retain(|f| colors_of_cost(&card_def(*f).cost).iter().all(|c| colors.contains(&c)));
    let lands: Vec<_> = begun.iter().copied().filter(|f| card_def(*f).is_land()).collect();
    let room = SIZE.saturating_sub(deck.len() + lands.len());
    let more = suggest_main_deck(&rest, room.min(SPELLS.saturating_sub(deck.len()))).0;
    deck.extend(more);
    let missing = SIZE.saturating_sub(deck.len() + lands.len());
    let split = suggest_basic_split(&deck, colors, missing as u32);
    let basics = Color::ALL.into_iter().flat_map(|c| {
        std::iter::repeat_n(basic_land_factory(c), split.get(&c).copied().unwrap_or(0) as usize)
    });
    let basics: Vec<_> = basics.take(missing).collect();
    deck.into_iter().chain(lands).chain(basics).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfplay::{SEALED_PACKS, sealed_opponent_build, sealed_pool_of};

    fn names(deck: &[CardFactory]) -> Vec<&'static str> {
        let mut names: Vec<_> = deck.iter().map(|f| card_def(*f).name).collect();
        names.sort_unstable();
        names
    }

    /// What `pool` can't spare of `deck`, basics aside.
    fn beyond(deck: &[CardFactory], pool: &[CardFactory]) -> Vec<&'static str> {
        let mut left = names(pool);
        let spare = |name: &&str| left.iter().position(|had| had == name).map(|i| left.swap_remove(i)).is_none();
        let bought: Vec<_> = deck.iter().copied().filter(|f| !card_def(*f).is_basic()).collect();
        names(&bought).into_iter().filter(spare).collect()
    }

    /// It finishes what somebody began: their cards stay, off-colour ones
    /// and lands too, and the rest is the pool's.
    #[test]
    fn a_deck_is_finished_around_the_cards_that_are_in_it() {
        for set in [SealedSet::Sos, SealedSet::Fra] {
            let pool = sealed_pool_of(set, 5, SEALED_PACKS);
            let helper = DeckHelper::for_cards(&pool).expect("its own set");
            assert_eq!(helper.set, set);
            // The five it would add last, which it would never play itself.
            let picks = helper.picks(&pool, &[]);
            let mut begun: Vec<_> = picks.iter().rev().take(5).copied().collect();
            begun.extend(pool.iter().find(|f| card_def(**f).is_land()));
            let deck = helper.finish(&pool, &begun, 1);
            assert_eq!(deck.len(), 40);
            assert_eq!(beyond(&begun, &deck), Vec::<&str>::new(), "{set:?}: all there");
            assert_eq!(beyond(&deck, &pool), Vec::<&str>::new(), "{set:?}: from the pool");
        }
    }

    /// When the time is up there is a deck of whatever was begun: nothing, a
    /// few cards with a land or two, or all that might have gone in. In a cube
    /// too, which the nets don't know.
    #[test]
    fn a_deck_that_ran_out_of_time_is_still_one() {
        use crate::catalog::plains;
        let mut cube = crate::draft::DraftPod::new(crate::draft::DraftPool::Cube).pool.clone();
        cube.retain(|f| !card_def(*f).is_land());
        cube.truncate(120);
        assert_eq!(DeckHelper::for_cards(&cube), None);
        for pool in [sealed_pool_of(SealedSet::Sos, 5, SEALED_PACKS), cube] {
            // Of two colors first, as somebody would.
            let mut theirs = spells(&pool);
            let colors = top_two_colors(&theirs);
            theirs.sort_by_key(|f| !colors_of_cost(&card_def(*f).cost).iter().all(|c| colors.contains(&c)));
            let some: Vec<_> = theirs.iter().copied().take(6).chain([plains as CardFactory; 2]).collect();
            let mut all = vec![some, theirs[..30].to_vec()];
            if DeckHelper::for_cards(&pool).is_none() {
                // The nets take seconds, and have tests of their own.
                all.extend([vec![], theirs[..24].to_vec(), theirs[..40].to_vec()]);
            }
            for begun in all {
                let deck = finish_deck(&pool, &begun, 1);
                assert_eq!(deck.len(), 40, "{} begun", begun.len());
                assert_eq!(beyond(&deck, &pool), Vec::<&str>::new());
                let lands = deck.len() - spells(&deck).len();
                assert!((14..=22).contains(&lands), "{} begun: {lands} lands", begun.len());
                if begun.len() <= 26 {
                    assert_eq!(beyond(&begun, &deck), Vec::<&str>::new(), "all there");
                } else {
                    let own = beyond(&spells(&deck), &begun);
                    assert!(own.len() * 4 < spells(&deck).len(), "not theirs: {own:?}");
                }
            }
        }
    }

    /// With nothing begun it is the sealed opponent's deck, and a swap it
    /// offers is one that it thinks helps.
    #[test]
    fn it_builds_as_the_sealed_opponent_does() {
        let pool = sealed_pool_of(SealedSet::Fra, 3, SEALED_PACKS);
        let helper = DeckHelper::for_cards(&pool).unwrap();
        let best = helper.finish(&pool, &[], 9 ^ 3);
        assert_eq!(names(&best), names(&sealed_opponent_build(&pool, SAMPLES, 9, Default::default())));
        assert!((helper.wins(&best, &best) - 0.5).abs() < 1e-9);

        let mut worse = best.clone();
        let i = worse.iter().position(|f| !card_def(*f).is_land()).unwrap();
        worse[i] = *helper.picks(&pool, &best).last().unwrap();
        let swap = helper.swap(&pool, &worse).expect("there is one to undo");
        let i = worse.iter().position(|f| *f as usize == swap.out as usize).unwrap();
        let mut better = worse.clone();
        better[i] = swap.into;
        assert!(helper.wins(&better, &worse) > 0.5);
    }

    #[test]
    fn it_has_nothing_to_say_of_other_sets() {
        use crate::catalog::{grizzly_bears, island, lightning_bolt};
        assert_eq!(DeckHelper::for_cards(&[grizzly_bears, lightning_bolt]), None);
        assert_eq!(DeckHelper::for_cards(&[]), None);
        let mut deck = sealed_pool_of(SealedSet::Sos, 1, 1);
        deck.extend([grizzly_bears as CardFactory, island]);
        assert_eq!(DeckHelper::for_cards(&deck).map(|h| h.set), Some(SealedSet::Sos));
    }

    /// Without a pool there is the whole set to pick from.
    #[test]
    fn every_card_is_the_whole_set_once() {
        for (set, at_least) in [(SealedSet::Sos, 160), (SealedSet::Fra, 280)] {
            let helper = DeckHelper { set };
            let all = helper.every_card();
            let mut distinct = names(&all);
            distinct.dedup();
            assert!(all.len() >= at_least && distinct.len() == all.len(), "{set:?}: {} of {}", distinct.len(), all.len());
            assert!(helper.picks(&all, &[]).len() * 10 >= all.len() * 9, "it knows them");
        }
    }
}
