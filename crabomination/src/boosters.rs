//! Boosters of the sets that were printed: which sets the catalog has enough
//! of to open packs of, and what is in one.
//!
//! What the boosters of a set have, and how rare each card is there, is in the
//! lists of [`crate::printings`]. A pack here is fifteen cards whatever the
//! set's were: a rare or, one time in eight, a mythic rare, three uncommons,
//! and commons. A set whose boosters had a card of a sheet of its own in every
//! pack ([`BONUS`]) has it here too, in place of a common. There are no basic
//! lands in them, nor foils: a drafter has all the basic lands they like.

use std::borrow::Cow;
use std::fmt;
use std::sync::LazyLock;

use rand::{Rng, RngExt};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::cube::CardFactory;
use crate::decklist::fold_name;
use crate::draft::PACK_SIZE;
use crate::fxhash::HashMap;
use crate::printings::{self, Rarity, Set};

/// A set is offered if so many of the cards in its boosters are in the catalog,
/// in percent. One that isn't there never turns up in a pack.
const ENOUGH: usize = 95;

/// The fewest cards, and commons, that make a set one to draft on its own:
/// those of the small sets that were sold in boosters of eight aren't.
const FEWEST: (usize, usize) = (140, 50);

/// One pack in so many has a mythic rare, where the set has them.
const MYTHIC_RATE: u32 = 8;

/// The sets with a card in each booster from a sheet with a code of its own.
const BONUS: [(&str, &str); 7] = [
    ("tsp", "tsb"),
    ("stx", "sta"),
    ("bro", "brr"),
    ("mom", "mul"),
    ("woe", "wot"),
    ("otj", "otp"),
    ("sos", "soa"),
];

/// Out of fifteen such cards, so many are uncommon, rare and mythic rare.
const BONUS_ODDS: [(Rarity, u32); 3] = [(Rarity::Uncommon, 10), (Rarity::Rare, 4), (Rarity::Mythic, 1)];

/// A set's code, as decklists have it, in lower case: `mh2`. It may be of one
/// this version of the game doesn't know.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SetCode([u8; 4]);

impl SetCode {
    /// `None` for what can't be one.
    pub fn new(code: &str) -> Option<Self> {
        let fits = (1..=4).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric());
        let mut bytes = [0; 4];
        for (to, from) in bytes.iter_mut().zip(code.bytes()).filter(|_| fits) {
            *to = from.to_ascii_lowercase();
        }
        fits.then_some(Self(bytes))
    }

    pub fn as_str(&self) -> &str {
        let end = self.0.iter().position(|b| *b == 0).unwrap_or(self.0.len());
        std::str::from_utf8(&self.0[..end]).unwrap_or_default()
    }

    /// The set's name, or its code if this version doesn't know it.
    pub fn title(self) -> Cow<'static, str> {
        match printings::set(self.as_str()) {
            Some(set) => set.name.into(),
            None => self.as_str().to_uppercase().into(),
        }
    }
}

impl fmt::Debug for SetCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for SetCode {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SetCode {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let code = String::deserialize(from)?;
        Self::new(&code).ok_or_else(|| serde::de::Error::custom(format!("{code:?} is no set's code")))
    }
}

/// The boosters of one set.
pub struct Boosters {
    pub set: &'static Set,
    /// Its cards that the catalog has, by their rarity.
    pub common: Vec<CardFactory>,
    pub uncommon: Vec<CardFactory>,
    pub rare: Vec<CardFactory>,
    pub mythic: Vec<CardFactory>,
    /// The sheet that one card of each pack is from, by rarity as [`BONUS_ODDS`].
    bonus: Option<[Vec<CardFactory>; 3]>,
    /// How many of its cards the catalog doesn't have.
    pub missing: usize,
}

impl Boosters {
    /// Whether its card of that name is one of the rarest, one to a pack.
    pub fn is_rare(&self, name: &str) -> bool {
        self.rare.iter().chain(&self.mythic).any(|card| crate::cube::card_def(*card).name == name)
    }

    pub fn code(&self) -> SetCode {
        SetCode::new(self.set.code).expect("a set that has boosters has a code")
    }

    /// Every card there is in the packs, once.
    pub fn all(&self) -> impl Iterator<Item = CardFactory> + '_ {
        let bonus = self.bonus.iter().flatten().flatten();
        self.common.iter().chain(&self.uncommon).chain(&self.rare).chain(&self.mythic).chain(bonus).copied()
    }

    /// How many cards the set has.
    pub fn len(&self) -> usize {
        self.common.len() + self.uncommon.len() + self.rare.len() + self.mythic.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// One pack, the rarest card first.
    pub fn roll<R: Rng>(&self, rng: &mut R) -> Vec<CardFactory> {
        let mut pack = Vec::with_capacity(PACK_SIZE);
        let mythic = !self.mythic.is_empty() && rng.random_range(0..MYTHIC_RATE) == 0;
        draw(if mythic { &self.mythic } else { &self.rare }, 1, &mut pack, rng);
        if let Some(sheets) = &self.bonus {
            let mut at = rng.random_range(0..BONUS_ODDS.iter().map(|(_, odds)| odds).sum());
            let sheet = BONUS_ODDS.iter().position(|(_, odds)| {
                let here = at < *odds;
                at = at.saturating_sub(*odds);
                here
            });
            draw(&sheets[sheet.unwrap_or(0)], 1, &mut pack, rng);
        }
        draw(&self.uncommon, 3, &mut pack, rng);
        draw(&self.common, PACK_SIZE - pack.len(), &mut pack, rng);
        pack
    }
}

/// Adds `count` cards of `sheet` to `pack`, none that it has.
fn draw<R: Rng>(sheet: &[CardFactory], count: usize, pack: &mut Vec<CardFactory>, rng: &mut R) {
    let mut left: Vec<CardFactory> = sheet.iter().copied().filter(|card| !pack.contains(card)).collect();
    for _ in 0..count.min(left.len()) {
        pack.push(left.swap_remove(rng.random_range(0..left.len())));
    }
}

/// The sets there are boosters of, the newest first. The first call reads the
/// name of every card in the catalog.
pub fn sets() -> &'static [Boosters] {
    static SETS: LazyLock<Vec<Boosters>> = LazyLock::new(find);
    &SETS
}

/// The boosters of the set with this code, if there are any.
pub fn of(code: SetCode) -> Option<&'static Boosters> {
    sets().iter().find(|one| one.set.code == code.as_str())
}

/// Every set that has boosters worth drafting, with its cards.
fn find() -> Vec<Boosters> {
    type Named = (&'static str, CardFactory);
    let known: HashMap<String, Named> = crate::card_registry::names().map(|one| (fold_name(one.0), one)).collect();
    let mut sheets: HashMap<&'static str, [Vec<Named>; 5]> = HashMap::default();
    let mut missing: HashMap<&'static str, usize> = HashMap::default();
    for (name, card) in printings::cards() {
        for (code, rarity, opened) in card.printings() {
            if !opened && !BONUS.iter().any(|(_, sheet)| *sheet == code) {
                continue;
            }
            match known.get(name) {
                Some(one) => sheets.entry(code).or_default()[rarity as usize].push(*one),
                None => *missing.entry(code).or_default() += 1,
            }
        }
    }
    // The lists are maps, in no order, and a seed is to open the same packs
    // everywhere.
    let mut sorted = |code: &str| {
        Some(sheets.remove(code)?.map(|mut sheet| {
            sheet.sort_by_key(|(name, _)| *name);
            sheet.into_iter().map(|(_, make)| make).collect::<Vec<_>>()
        }))
    };
    let mut found = Vec::new();
    for set in printings::sets().iter().rev().filter(|set| set.drafted) {
        let Some([common, uncommon, rare, mythic, _]) = sorted(set.code) else { continue };
        let sheet = BONUS.iter().find(|(of, _)| *of == set.code).and_then(|(_, sheet)| sorted(sheet));
        let bonus = sheet.map(|[_, uncommon, rare, mythic, _]| [uncommon, rare, mythic]);
        let missing = missing.get(set.code).copied().unwrap_or(0);
        let one = Boosters { set, common, uncommon, rare, mythic, bonus: bonus.filter(|b| b.iter().all(|s| !s.is_empty())), missing };
        let whole = one.len() + missing;
        let there = one.len() * 100 >= whole * ENOUGH && !one.rare.is_empty();
        if there && one.len() >= FEWEST.0 && one.common.len() >= FEWEST.1 {
            found.push(one);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::cube::card_def;

    #[test]
    fn the_packs_of_a_set_have_its_cards_in_their_rarities() {
        assert!(sets().len() >= 80, "{} sets", sets().len());
        let mut rng = StdRng::seed_from_u64(4);
        for one in sets() {
            assert!(of(one.code()).is_some_and(|same| std::ptr::eq(same, one)));
            let bonus = usize::from(one.bonus.is_some());
            for _ in 0..8 {
                let pack = one.roll(&mut rng);
                let distinct: std::collections::HashSet<_> = pack.iter().map(|card| card_def(*card).name).collect();
                assert_eq!((pack.len(), distinct.len()), (PACK_SIZE, PACK_SIZE), "{}", one.set.name);
                let of = |sheet: &[CardFactory]| pack.iter().filter(|card| sheet.contains(card)).count();
                assert!(of(&one.common) >= 11 - bonus, "{}", one.set.name);
                assert!(of(&one.uncommon) >= 3 && of(&one.rare) + of(&one.mythic) >= 1, "{}", one.set.name);
            }
        }
    }

    #[test]
    fn what_a_set_has_is_what_its_boosters_had() {
        let names = |code| of(SetCode::new(code).unwrap()).map(|one| one.all().map(|card| card_def(card).name).collect::<Vec<_>>());
        let zendikar = names("ZEN").unwrap();
        assert!(zendikar.contains(&"Goblin Guide") && !zendikar.contains(&"Forest"));
        // Found in planeswalker decks only, not in boosters of the set.
        assert!(!names("war").unwrap().contains(&"Gideon, the Oathsworn"));
        // One card of each pack is from the Mystical Archive.
        assert!(names("stx").unwrap().contains(&"Lightning Bolt"));
        for not in ["arn", "plst", "abcd"] {
            assert!(names(not).is_none(), "{not}");
        }
        let counts = of(SetCode::new("fra").unwrap()).map(|one| {
            assert_eq!(one.missing, 0);
            [one.common.len(), one.uncommon.len(), one.rare.len(), one.mythic.len()]
        });
        let fra = crate::fra_mode::FraPacks::get();
        assert_eq!(counts, Some([fra.common.len(), fra.uncommon.len(), fra.rare.len(), fra.mythic.len()]));
    }

    #[test]
    fn a_seed_opens_the_same_packs() {
        let zen = of(SetCode::new("zen").unwrap()).unwrap();
        let names = || zen.roll(&mut StdRng::seed_from_u64(1)).iter().map(|card| card_def(*card).name).collect::<Vec<_>>();
        assert_eq!(names(), names());
        assert!(zen.common.windows(2).all(|two| card_def(two[0]).name < card_def(two[1]).name));
    }

    #[test]
    fn a_code_is_read_as_it_is_written() {
        let code = SetCode::new("MH2").unwrap();
        assert_eq!((code.as_str(), &*code.title()), ("mh2", "Modern Horizons 2"));
        assert_eq!(serde_json::to_string(&code).unwrap(), "\"mh2\"");
        assert_eq!(serde_json::from_str::<SetCode>("\"mh2\"").unwrap(), code);
        assert_eq!(&*serde_json::from_str::<SetCode>("\"zzz9\"").unwrap().title(), "ZZZ9");
        assert!(serde_json::from_str::<SetCode>("\"too long\"").is_err() && SetCode::new("").is_none());
    }
}
