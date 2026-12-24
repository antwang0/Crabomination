//! A cube of the players' own: a list of cards to draft from
//! ([`DraftPool::Own`](crate::draft::DraftPool::Own)), or to be dealt decks of.
//! Every card is in it as often as the list says, and no more: packs are dealt
//! from the pile, not rolled.

use rand::Rng;
use rand::seq::SliceRandom;

use crate::cube::{CardFactory, card_def};
use crate::decklist::UnknownCard;
use crate::draft::{PACK_SIZE, PACKS_PER_SEAT, is_free_land};
use crate::game::GameState;

/// What one player picks in a draft, and so what a deck is built of.
const PILE: usize = PACK_SIZE * PACKS_PER_SEAT as usize;
/// The fewest cards that make a cube: what two players pick. A draft of eight
/// goes through four times that, and sees the cards of a small one again.
pub const FEWEST: usize = 2 * PILE;
/// The most it has room for.
pub const MOST: usize = 5000;
/// How long its list may be, in bytes.
pub const LONGEST_LIST: usize = 256 * 1024;

/// A cube by its list.
#[derive(Clone)]
pub struct OwnCube {
    pub name: String,
    pub cards: Vec<CardFactory>,
}

impl OwnCube {
    /// The cube that `text` lists, a card a line, and the names in it that the
    /// game has no card for: they are left out. Or why it isn't one. Basic lands
    /// are left out too, as everyone has as many as they like.
    pub fn read(name: &str, text: &str) -> Result<(Self, Vec<UnknownCard>), String> {
        if text.len() > LONGEST_LIST {
            return Err("that list is too long for a cube".into());
        }
        let read = crate::decklist::parse_decklist(text);
        let mut cards = read.commanders;
        cards.extend(read.main);
        cards.extend(read.sideboard);
        cards.retain(|f| !is_free_land(card_def(*f).name));
        if cards.len() > MOST {
            return Err(format!("a cube has at most {MOST} cards, and this one {}", cards.len()));
        }
        if cards.len() < FEWEST {
            let known = if read.unknown.is_empty() { "" } else { " that this game has" };
            return Err(format!("a cube needs at least {FEWEST} cards{known}, and this list has {}", cards.len()));
        }
        let name = name.trim();
        let name = if name.is_empty() { "Your cube" } else { name };
        Ok((Self { name: name.into(), cards }, read.unknown))
    }

    /// As [`Self::read`] reads it.
    pub fn list(&self) -> String {
        let mut counts: Vec<(&str, usize)> = Vec::new();
        let mut at = crate::fxhash::HashMap::default();
        for f in &self.cards {
            let name = card_def(*f).name;
            let i = *at.entry(name).or_insert(counts.len());
            if i == counts.len() {
                counts.push((name, 0));
            }
            counts[i].1 += 1;
        }
        counts.into_iter().map(|(name, n)| format!("{n} {name}\n")).collect()
    }

    /// Without the cards that `banned` says, if a cube is left.
    pub fn without(&self, banned: impl Fn(&str) -> bool) -> Option<Self> {
        let cards: Vec<_> = self.cards.iter().copied().filter(|f| !banned(card_def(*f).name)).collect();
        (cards.len() >= FEWEST).then(|| Self { name: self.name.clone(), cards })
    }

    /// A game for `seats`, each with a deck of the best that there is in as many
    /// cards as a player drafts.
    pub fn deal(&self, seats: usize) -> GameState {
        let mut rng = rand::rng();
        let mut dealt: Vec<CardFactory> = Vec::new();
        let decks: Vec<Vec<_>> = (0..seats)
            .map(|_| {
                let pile = pile(&self.cards, &dealt, PILE, &mut rng);
                dealt.extend(&pile);
                let deck = crate::selfplay::draft_deck_build(&pile, rand::RngExt::random(&mut rng)).deck();
                deck.into_iter().map(crate::cube::card_arc).collect()
            })
            .collect();
        crate::draft::deal_limited(decks.iter().map(Vec::as_slice))
    }
}

/// `count` cards of `cube` that aren't among those `dealt`. When it has no more
/// of them, whatever else there is: a small cube goes round again.
pub fn pile<R: Rng>(cube: &[CardFactory], dealt: &[CardFactory], count: usize, rng: &mut R) -> Vec<CardFactory> {
    // How many of each are gone; as often as the cube has them all, nothing is.
    let mut gone: crate::fxhash::HashMap<usize, usize> = Default::default();
    for f in dealt {
        *gone.entry(*f as usize).or_default() += 1;
    }
    let mut left: Vec<CardFactory> = Vec::new();
    for f in cube {
        match gone.get_mut(&(*f as usize)) {
            Some(n) if *n > 0 => *n -= 1,
            _ => left.push(*f),
        }
    }
    left.shuffle(rng);
    left.truncate(count);
    if left.len() < count {
        let mut again = cube.to_vec();
        again.shuffle(rng);
        again.truncate(count - left.len());
        left.extend(again);
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::{DraftPod, DraftPool, PickAction};

    /// A list of so many different cards.
    fn list(cards: usize) -> String {
        let mut names: Vec<_> = crate::draft::draft_pool().iter().map(|f| card_def(*f).name).collect();
        names.sort_unstable();
        names.dedup();
        names.retain(|name| !is_free_land(name));
        assert!(names.len() >= cards);
        names[..cards].join("\n")
    }

    /// One a line, as sites for cubes write them down, with or without how many.
    #[test]
    fn a_cube_is_read_from_a_list_of_names() {
        let text = format!("{}\n2 Forest\nNo Such Card", list(100));
        let (cube, missing) = OwnCube::read(" Ours ", &text).unwrap();
        assert_eq!((cube.name.as_str(), cube.cards.len()), ("Ours", 100));
        assert_eq!(missing.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["No Such Card"]);
        let again = OwnCube::read(&cube.name, &cube.list()).unwrap().0;
        assert!(again.cards.len() == 100 && again.list() == cube.list());
        let few = OwnCube::read("", &list(FEWEST - 1)).map(|_| ()).unwrap_err();
        assert_eq!(few, "a cube needs at least 90 cards, and this list has 89");
    }

    /// Nobody sees a card twice in a draft of a cube that has enough of them,
    /// not after the table was written down and read either.
    #[test]
    fn a_draft_of_a_cube_deals_each_card_once() {
        let (cube, _) = OwnCube::read("", &list(400)).unwrap();
        let mut pod = DraftPod::with_pool(DraftPool::Own, cube.cards.clone());
        let mut seen: Vec<&str> = Vec::new();
        for round in 0..PACKS_PER_SEAT {
            seen.extend(pod.packs.iter().flatten().flatten().map(|f| card_def(*f).name));
            pod = DraftPod::restore(DraftPool::Own, cube.cards.clone(), &pod.save()).unwrap();
            let goes_on = (0..PACK_SIZE).fold(true, |_, _| pod.advance(0, PickAction::Take(0)));
            assert_eq!(goes_on, round + 1 < PACKS_PER_SEAT);
        }
        assert_eq!(seen.len(), 360);
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 360);
    }

    /// A small one goes round again rather than run out.
    #[test]
    fn a_small_cube_fills_every_pack() {
        let (cube, _) = OwnCube::read("", &list(FEWEST)).unwrap();
        let mut pod = DraftPod::with_pool(DraftPool::Own, cube.cards.clone());
        while pod.advance(0, PickAction::Take(0)) {}
        assert!(pod.picks.iter().all(|picks| picks.len() == PILE));
    }

    /// Dealt decks are of forty cards, all but the lands from the cube.
    #[test]
    fn a_cube_deals_decks() {
        let (cube, _) = OwnCube::read("", &list(200)).unwrap();
        let game = cube.deal(2);
        for player in &game.players {
            assert!(player.library.len() >= 40, "{}", player.library.len());
            let ours = |name| is_free_land(name) || cube.cards.iter().any(|f| card_def(*f).name == name);
            assert!(player.library.iter().all(|c| ours(c.definition.name)));
        }
    }
}
