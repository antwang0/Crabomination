//! The adventure: a small collection of cards, a road with people to play along it,
//! and packs to win from them. This is its road ([`PLACES`]) and how far somebody is
//! on it ([`Journey`]); the client has its page and plays the matches.
//!
//! Who is met has a name, a face (a card's art) and a deck of their own, which is the
//! same each time: built from so many packs of the place's set, in their colors, with
//! more of what they like. Farther on they have opened more packs, and play better.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::boosters::{self, Boosters, SetCode};
use crate::card::{CardDefinition, CardType, CreatureType, Keyword};
use crate::cube::{CardFactory, card_def};
use crate::decklist;
use crate::draft::{COPY_CAP, basic_land_factory, suggest_basic_split};
use crate::mana::Color::{self, Black, Blue, Green, Red, White};

/// What somebody has more of in their deck than others would.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Likes {
    Small,
    Big,
    Flying,
    Spells,
    /// Creatures of these types.
    Kin(&'static [CreatureType]),
}

impl Likes {
    fn has(self, card: &CardDefinition) -> bool {
        let creature = card.is_creature();
        match self {
            Likes::Small => creature && card.cost.cmc() <= 3,
            Likes::Big => creature && card.power >= 4,
            Likes::Flying => creature && card.keywords.contains(&Keyword::Flying),
            Likes::Spells => card.card_types.iter().any(|one| matches!(one, CardType::Instant | CardType::Sorcery)),
            Likes::Kin(types) => creature && card.subtypes.creature_types.iter().any(|one| types.contains(one)),
        }
    }
}

/// How well somebody plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skill {
    Easy,
    Medium,
    Hard,
}

/// Somebody to play.
pub struct Foe {
    /// What a saved adventure knows them by.
    pub id: &'static str,
    pub name: &'static str,
    /// The card whose art they look like.
    pub face: &'static str,
    pub colors: [Color; 2],
    pub likes: Likes,
    /// How they play.
    pub about: &'static str,
    /// What they say when they have lost, and when they have won.
    pub beaten: &'static str,
    pub winning: &'static str,
    /// How many packs their deck is from.
    packs: usize,
    pub life: i32,
    pub skill: Skill,
}

pub struct Place {
    pub name: &'static str,
    pub about: &'static str,
    /// Whose packs are played with and won there.
    set: &'static str,
    /// The last of them opens the road to the next place, and plays only who has
    /// beaten the others.
    pub foes: [Foe; 4],
}

impl Place {
    pub fn set(&self) -> SetCode {
        SetCode::new(self.set).expect("a place's set is one")
    }
}

const USUAL_LIFE: i32 = 20;

pub static PLACES: [Place; 5] = [
    Place {
        name: "The Road from Benalia",
        about: "Farms, watchtowers, and people with an evening to spare.",
        set: "dom",
        foes: [
            Foe {
                id: "marta",
                name: "Marta Fieldhand",
                face: "Benalish Honor Guard",
                colors: [Green, White],
                likes: Likes::Small,
                about: "Fills the table with small creatures.",
                beaten: "Well played! The harvest can wait for another game.",
                winning: "Many hands make light work.",
                packs: 3,
                life: USUAL_LIFE,
                skill: Skill::Easy,
            },
            Foe {
                id: "tobias",
                name: "Old Tobias",
                face: "Academy Journeymage",
                colors: [White, Blue],
                likes: Likes::Flying,
                about: "What Tobias plays can fly, more often than not.",
                beaten: "In my day you wouldn't have had an answer to that.",
                winning: "You forgot to look up.",
                packs: 3,
                life: USUAL_LIFE,
                skill: Skill::Easy,
            },
            Foe {
                id: "kessa",
                name: "Kessa Redhand",
                face: "Keldon Raider",
                colors: [Black, Red],
                likes: Likes::Small,
                about: "Attacks early, and again.",
                beaten: "Ha! You hit back. I like that.",
                winning: "Too slow!",
                packs: 4,
                life: USUAL_LIFE,
                skill: Skill::Easy,
            },
            Foe {
                id: "warden",
                name: "The Warden of the Pass",
                face: "Baird, Steward of Argive",
                colors: [Red, Green],
                likes: Likes::Big,
                about: "Nobody takes the road to the city without a match. Large creatures, and 25 life.",
                beaten: "The gate is open. Go on, before I ask for another.",
                winning: "The road will be here tomorrow, and so will I.",
                packs: 6,
                life: 25,
                skill: Skill::Medium,
            },
        ],
    },
    Place {
        name: "The Guild Gates",
        about: "A city with ten guilds, each of them sure that it is the best one.",
        set: "grn",
        foes: [
            Foe {
                id: "pim",
                name: "Pim Two-Coins",
                face: "Dimir Informant",
                colors: [Blue, Black],
                likes: Likes::Spells,
                about: "Has a spell for everything you play.",
                beaten: "You never saw me lose. We agree on that?",
                winning: "I knew your hand before you did.",
                packs: 5,
                life: USUAL_LIFE,
                skill: Skill::Medium,
            },
            Foe {
                id: "anselm",
                name: "Captain Anselm",
                face: "Boros Challenger",
                colors: [Red, White],
                likes: Likes::Kin(&[CreatureType::Soldier, CreatureType::Knight]),
                about: "Soldiers, who attack together.",
                beaten: "An orderly defeat. Dismissed.",
                winning: "Discipline wins.",
                packs: 5,
                life: USUAL_LIFE,
                skill: Skill::Easy,
            },
            Foe {
                id: "hagar",
                name: "Moss Hagar",
                face: "Golgari Findbroker",
                colors: [Black, Green],
                likes: Likes::Big,
                about: "Patient. Everything grows on what dies here.",
                beaten: "It all goes back to the soil. Even this.",
                winning: "You will make fine compost.",
                packs: 6,
                life: USUAL_LIFE,
                skill: Skill::Medium,
            },
            Foe {
                id: "ilvane",
                name: "Magister Ilvane",
                face: "League Guildmage",
                colors: [Blue, Red],
                likes: Likes::Spells,
                about: "Wagers that there is a spell left when you have no creature left. 25 life.",
                beaten: "Fascinating. I shall write down where that went wrong.",
                winning: "As I had calculated.",
                packs: 10,
                life: 25,
                skill: Skill::Medium,
            },
        ],
    },
    Place {
        name: "The Long Night",
        about: "The harvest moon is up, and doors are being locked.",
        set: "mid",
        foes: [
            Foe {
                id: "grete",
                name: "Grete the Candlemaker",
                face: "Candlegrove Witch",
                colors: [Green, White],
                likes: Likes::Kin(&[CreatureType::Human]),
                about: "The whole village is behind Grete.",
                beaten: "Take a candle with you. You'll want one.",
                winning: "Nobody stands alone here. Except you.",
                packs: 8,
                life: USUAL_LIFE,
                skill: Skill::Medium,
            },
            Foe {
                id: "falk",
                name: "The Falk Twins",
                face: "Tavern Ruffian",
                colors: [Red, Green],
                likes: Likes::Kin(&[CreatureType::Werewolf, CreatureType::Wolf]),
                about: "Friendly until the moon comes out.",
                beaten: "We were only playing. Weren't we?",
                winning: "Run along now. We'll count to ten.",
                packs: 9,
                life: USUAL_LIFE,
                skill: Skill::Medium,
            },
            Foe {
                id: "ambrose",
                name: "Doctor Ambrose",
                face: "Poppet Stitcher",
                colors: [Blue, Black],
                likes: Likes::Kin(&[CreatureType::Zombie]),
                about: "Doesn't think of a dead creature as gone.",
                beaten: "Would you leave me the parts?",
                winning: "Do sign here, for when you no longer need them.",
                packs: 9,
                life: USUAL_LIFE,
                skill: Skill::Medium,
            },
            Foe {
                id: "viorica",
                name: "Countess Viorica",
                face: "Florian, Voldaren Scion",
                colors: [Black, Red],
                likes: Likes::Kin(&[CreatureType::Vampire]),
                about: "Vampires, in very good taste. 25 life.",
                beaten: "How refreshing. You may leave through the front door.",
                winning: "Do stay for dinner.",
                packs: 15,
                life: 25,
                skill: Skill::Hard,
            },
        ],
    },
    Place {
        name: "The Edge of the Map",
        about: "The land moves here. Those who live on it have learned to be quick.",
        set: "znr",
        foes: [
            Foe {
                id: "dax",
                name: "Dax the Ropewalker",
                face: "Kor Blademaster",
                colors: [White, Red],
                likes: Likes::Small,
                about: "Armed to the teeth, and never waits.",
                beaten: "I've had worse falls.",
                winning: "Mind the gap!",
                packs: 12,
                life: USUAL_LIFE,
                skill: Skill::Medium,
            },
            Foe {
                id: "nettle",
                name: "Nettle",
                face: "Joraga Visionary",
                colors: [Green, Blue],
                likes: Likes::Big,
                about: "Plays lands, and then what they grow.",
                beaten: "Then this ground is yours, until it moves.",
                winning: "The land was on my side.",
                packs: 13,
                life: USUAL_LIFE,
                skill: Skill::Hard,
            },
            Foe {
                id: "quill",
                name: "Quill",
                face: "Nimana Skydancer",
                colors: [Blue, Black],
                likes: Likes::Kin(&[CreatureType::Rogue]),
                about: "Has their hand in your library, or in your pocket.",
                beaten: "Fine. You can have your purse back, too.",
                winning: "Yours? Not any more.",
                packs: 13,
                life: USUAL_LIFE,
                skill: Skill::Hard,
            },
            Foe {
                id: "akoum",
                name: "The Voice of Akoum",
                face: "Moraug, Fury of Akoum",
                colors: [Red, Green],
                likes: Likes::Big,
                about: "The mountain itself, more or less. 30 life.",
                beaten: "THE MOUNTAIN WILL REMEMBER YOU.",
                winning: "SMALL THING. GO HOME.",
                packs: 20,
                life: 30,
                skill: Skill::Hard,
            },
        ],
    },
    Place {
        name: "The City of Lanterns",
        about: "Where the road ends. Everyone here has won all the way to it.",
        set: "neo",
        foes: [
            Foe {
                id: "haru",
                name: "Haru, Off Duty",
                face: "Prosperous Thief",
                colors: [Blue, Black],
                likes: Likes::Kin(&[CreatureType::Ninja, CreatureType::Rogue]),
                about: "Ninjas. You won't see which creature is one.",
                beaten: "I was never here.",
                winning: "Behind you.",
                packs: 16,
                life: USUAL_LIFE,
                skill: Skill::Hard,
            },
            Foe {
                id: "emi",
                name: "General Emi",
                face: "Heiko Yamazaki, the General",
                colors: [Red, White],
                likes: Likes::Kin(&[CreatureType::Samurai, CreatureType::Warrior]),
                about: "Samurai, who would rather fight alone.",
                beaten: "It was an honor to lose to that.",
                winning: "One blade was enough.",
                packs: 17,
                life: USUAL_LIFE,
                skill: Skill::Hard,
            },
            Foe {
                id: "moriko",
                name: "Moriko of the Grove",
                face: "Jukai Trainee",
                colors: [Green, White],
                likes: Likes::Big,
                about: "The forest was here before the city, and has more to say.",
                beaten: "The grove bows. That is rare.",
                winning: "Trees are patient. So am I.",
                packs: 18,
                life: USUAL_LIFE,
                skill: Skill::Hard,
            },
            Foe {
                id: "lantern",
                name: "The Lantern Keeper",
                face: "Hinata, Dawn-Crowned",
                colors: [White, Blue],
                likes: Likes::Flying,
                about: "The best there is. 30 life, and everything can fly.",
                beaten: "Then the lantern is yours to keep. What a road you have come!",
                winning: "The light goes on. Come back to it.",
                packs: 30,
                life: 30,
                skill: Skill::Hard,
            },
        ],
    },
];

/// The foe with this id, and where: the places' number and theirs in it.
pub fn find(id: &str) -> Option<(usize, usize)> {
    let places = PLACES.iter().enumerate();
    places.flat_map(|(at, place)| place.foes.iter().enumerate().map(move |(i, foe)| (at, i, foe))).find(|(_, _, foe)| foe.id == id).map(|(at, i, _)| (at, i))
}

pub fn foe((place, at): (usize, usize)) -> &'static Foe {
    &PLACES[place].foes[at]
}

/// The two colors one can begin with, and what it is like.
pub const STARTS: [(&str, [Color; 2], &str); 5] = [
    ("Knights and Wings", [White, Blue], "Small creatures that hold the ground, and others that fly over it."),
    ("Tricks and Traps", [Blue, Black], "Answers to what the opponent does, and cards to find more of them."),
    ("Blades and Fire", [Black, Red], "Quick creatures, and spells to clear their way."),
    ("Tooth and Claw", [Red, Green], "Creatures that are larger than the opponent's."),
    ("Hearth and Grove", [Green, White], "Many creatures, who are better together."),
];

const SPELLS: usize = 23;
/// So many of what somebody likes are in what they build from, at least.
const LIKED: usize = 8;
const LANDS: u32 = 17;

fn booster(set: SetCode) -> &'static Boosters {
    boosters::of(set).expect("every place's set has packs")
}

fn is_in(card: &CardDefinition, colors: [Color; 2]) -> bool {
    !card.is_land() && crate::draft::colors_of_cost(&card.cost).iter().all(|c| colors.contains(&c))
}

/// The best deck of forty in `colors` from `cards`, basic lands included, with a
/// liking for some of them.
fn deck_of(cards: &[CardFactory], colors: [Color; 2], likes: Option<Likes>) -> Vec<CardFactory> {
    let worth = |card: CardFactory| {
        let brief = crate::cube::card_brief(card);
        let liked = likes.is_some_and(|likes| likes.has(card_def(card)));
        brief.base_score + brief.quality + if liked { 6 } else { 0 }
    };
    let mut fits: Vec<CardFactory> = cards.iter().copied().filter(|card| is_in(card_def(*card), colors)).collect();
    fits.sort_by_key(|card| (std::cmp::Reverse(worth(*card)), card_def(*card).name));
    // So many that cost five or more, and that aren't creatures.
    let (mut dear, mut other) = match likes {
        Some(Likes::Big) => (7, 8),
        Some(Likes::Spells) => (4, 13),
        _ => (5, 8),
    };
    let mut deck: Vec<CardFactory> = Vec::new();
    let mut aside = Vec::new();
    for card in fits {
        let def = card_def(card);
        let copies = deck.iter().filter(|one| card_def(**one).name == def.name).count();
        let (is_dear, is_other) = (def.cost.cmc() >= 5, !def.is_creature());
        if deck.len() < SPELLS && copies < COPY_CAP as usize && !(is_dear && dear == 0) && !(is_other && other == 0) {
            (dear, other) = (dear - usize::from(is_dear), other - usize::from(is_other));
            deck.push(card);
        } else if copies < COPY_CAP as usize {
            aside.push(card);
        }
    }
    let short = SPELLS.saturating_sub(deck.len());
    deck.extend(aside.into_iter().take(short));
    let lands = suggest_basic_split(&deck, colors, LANDS + (SPELLS - deck.len()) as u32);
    for color in Color::ALL {
        let n = lands.get(&color).copied().unwrap_or(0) as usize;
        deck.extend(std::iter::repeat_n(basic_land_factory(color), n));
    }
    deck
}

/// So a foe's deck isn't the same in each adventure.
fn seed_of(seed: u64, id: &str) -> u64 {
    id.bytes().fold(seed ^ 0xcbf2_9ce4_8422_2325, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

// ── How far somebody is ──────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Journey {
    seed: u64,
    /// What the deck is called.
    pub name: String,
    /// The deck, and the rest of the collection for a sideboard, as a decklist.
    pub deck: String,
    /// Whom they have beaten, by [`Foe::id`].
    beaten: Vec<String>,
    /// Packs won and not opened.
    pub packs: Vec<SetCode>,
    /// How many were opened, which is what the next one is rolled with.
    opened: u32,
    pub won: u32,
    pub lost: u32,
}

/// A card out of a pack.
pub struct Found {
    pub card: CardFactory,
    /// There wasn't one in the collection.
    pub new: bool,
}

impl Journey {
    /// Set out with one of the [`STARTS`].
    pub fn begin(start: usize, seed: u64) -> Journey {
        let (name, colors, _) = STARTS[start];
        let set = booster(PLACES[0].set());
        let mut rng = StdRng::seed_from_u64(seed);
        let mut cards = Vec::new();
        let mut draw = |sheet: &[CardFactory], many: usize| {
            let fits: Vec<CardFactory> = sheet.iter().copied().filter(|card| is_in(card_def(*card), colors)).collect();
            cards.extend((0..many).map(|_| fits[rng.random_range(0..fits.len())]));
        };
        draw(&set.common, 26);
        draw(&set.uncommon, 8);
        draw(&set.rare, 1);
        let mut journey = Journey { seed, name: name.into(), deck: String::new(), beaten: Vec::new(), packs: Vec::new(), opened: 0, won: 0, lost: 0 };
        let main = deck_of(&cards, colors, None);
        for card in &main {
            if let Some(at) = cards.iter().position(|one| card_def(*one).name == card_def(*card).name) {
                cards.swap_remove(at);
            }
        }
        journey.deck = decklist::as_text(&main, &cards);
        journey
    }

    pub fn has_beaten(&self, foe: &Foe) -> bool {
        self.beaten.iter().any(|id| id == foe.id)
    }

    /// How many of the people of a place they have beaten.
    pub fn beaten_in(&self, place: usize) -> usize {
        PLACES[place].foes.iter().filter(|foe| self.has_beaten(foe)).count()
    }

    pub fn is_reached(&self, place: usize) -> bool {
        place == 0 || self.has_beaten(PLACES[place - 1].foes.last().expect("a place has foes"))
    }

    /// Whether that one plays them. The last one of a place wants to see that the
    /// others were beaten.
    pub fn is_met(&self, (place, at): (usize, usize)) -> bool {
        let foes = &PLACES[place].foes;
        self.is_reached(place) && (at + 1 < foes.len() || foes[..at].iter().all(|foe| self.has_beaten(foe)))
    }

    /// The farthest place they have reached.
    pub fn place(&self) -> usize {
        (0..PLACES.len()).rev().find(|place| self.is_reached(*place)).unwrap_or(0)
    }

    pub fn is_over(&self) -> bool {
        PLACES.iter().flat_map(|place| &place.foes).all(|foe| self.has_beaten(foe))
    }

    /// Their deck, which is the same each time.
    pub fn deck_of(&self, at: (usize, usize)) -> Vec<CardFactory> {
        let foe = foe(at);
        let set = booster(PLACES[at.0].set());
        let mut rng = StdRng::seed_from_u64(seed_of(self.seed, foe.id));
        let mut cards: Vec<CardFactory> = (0..foe.packs).flat_map(|_| set.roll(&mut rng)).collect();
        // They have traded for what they like, and few packs may not have a deck in two
        // colors.
        let fits = |card: &CardFactory| is_in(card_def(*card), foe.colors);
        let likes = |card: &CardFactory| fits(card) && foe.likes.has(card_def(*card));
        let liked: Vec<CardFactory> = set.common.iter().chain(&set.uncommon).copied().filter(likes).collect();
        while !liked.is_empty() && cards.iter().filter(|card| likes(card)).count() < LIKED {
            cards.push(liked[rng.random_range(0..liked.len())]);
        }
        while cards.iter().filter(|card| fits(card)).count() < SPELLS + 3 {
            cards.push(set.common[rng.random_range(0..set.common.len())]);
        }
        deck_of(&cards, foe.colors, Some(foe.likes))
    }

    /// Beating that one brings so many packs. The first time it is more.
    pub fn prize(&self, at: (usize, usize)) -> usize {
        match (self.has_beaten(foe(at)), at.1 + 1 == PLACES[at.0].foes.len()) {
            (true, _) => 1,
            (false, false) => 2,
            (false, true) => 4,
        }
    }

    /// They have beaten that one, or have lost to them.
    pub fn played(&mut self, at: (usize, usize), won: bool) {
        if !won {
            self.lost += 1;
            return;
        }
        self.won += 1;
        self.packs.extend(std::iter::repeat_n(PLACES[at.0].set(), self.prize(at)));
        if !self.has_beaten(foe(at)) {
            self.beaten.push(foe(at).id.into());
        }
    }

    /// Open a pack, the first one won. Its cards go to the collection.
    pub fn open_pack(&mut self) -> Option<(SetCode, Vec<Found>)> {
        if self.packs.is_empty() {
            return None;
        }
        let set = self.packs.remove(0);
        let mut rng = StdRng::seed_from_u64(seed_of(self.seed, "pack").wrapping_add(u64::from(self.opened)));
        self.opened += 1;
        let cards = boosters::of(set).map(|set| set.roll(&mut rng)).unwrap_or_default();
        let had = decklist::parse_decklist(&self.deck);
        let has = |card: CardFactory| had.main.iter().chain(&had.sideboard).any(|one| card_def(*one).name == card_def(card).name);
        let found = cards.iter().map(|card| Found { card: *card, new: !has(*card) }).collect();
        let side: Vec<CardFactory> = had.sideboard.iter().copied().chain(cards).collect();
        self.deck = decklist::as_text(&had.main, &side);
        Some((set, found))
    }

    /// How many cards they have, basic lands aside.
    pub fn collection(&self) -> usize {
        let had = decklist::parse_decklist(&self.deck);
        had.main.iter().chain(&had.sideboard).filter(|card| !card_def(**card).is_basic()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(cards: &[CardFactory]) -> Vec<&'static str> {
        cards.iter().map(|card| card_def(*card).name).collect()
    }

    #[test]
    fn everyone_has_a_deck_a_face_and_an_id() {
        let journey = Journey::begin(0, 7);
        let mut ids = std::collections::BTreeSet::new();
        for (at, place) in PLACES.iter().enumerate() {
            for (i, foe) in place.foes.iter().enumerate() {
                assert!(ids.insert(foe.id), "{}", foe.id);
                assert_eq!(find(foe.id), Some((at, i)));
                assert!(decklist::find_card(foe.face).is_some(), "{}'s face, {}", foe.name, foe.face);
                let deck = journey.deck_of((at, i));
                assert_eq!(names(&deck), names(&journey.deck_of((at, i))), "{} brings the same deck", foe.name);
                let lands = deck.iter().filter(|card| card_def(**card).is_basic()).count();
                assert_eq!((deck.len(), lands), (40, LANDS as usize), "{}", foe.name);
                assert!(deck.iter().filter(|card| !card_def(**card).is_land()).all(|card| is_in(card_def(*card), foe.colors)));
                let liked = deck.iter().filter(|card| foe.likes.has(card_def(**card))).count();
                assert!(liked >= 6, "{} has {liked} of what they like: {:?}", foe.name, names(&deck));
            }
        }
    }

    /// From the first match to the end of the road, with a pack opened now and then.
    #[test]
    fn a_road_is_walked() {
        for (start, (name, colors, _)) in STARTS.iter().enumerate() {
            let journey = Journey::begin(start, 3);
            let deck = decklist::parse_decklist(&journey.deck);
            assert_eq!((deck.main.len(), deck.sideboard.len(), deck.unknown.len()), (40, 12, 0), "{name}");
            assert!(deck.main.iter().chain(&deck.sideboard).all(|card| card_def(*card).is_land() || is_in(card_def(*card), *colors)), "{name}");
        }
        let mut journey = Journey::begin(2, 3);
        assert_eq!((journey.collection(), journey.is_met((0, 2)), journey.is_met((0, 3)), journey.is_met((1, 0))), (35, true, false, false));
        journey.played((0, 0), false);
        assert_eq!((journey.lost, journey.packs.len()), (1, 0));
        journey.played((0, 0), true);
        journey.played((0, 0), true);
        assert_eq!((journey.won, journey.packs.len(), journey.beaten_in(0)), (2, 3, 1), "again for one pack");
        journey.packs.truncate(2);
        let (set, found) = journey.open_pack().unwrap();
        assert_eq!((set, found.len(), journey.collection(), journey.packs.len()), (PLACES[0].set(), 15, 50, 1));
        let second = journey.clone().open_pack().unwrap().1;
        assert_ne!(names(&found.iter().map(|one| one.card).collect::<Vec<_>>()), names(&second.iter().map(|one| one.card).collect::<Vec<_>>()));
        for place in 0..PLACES.len() {
            assert!(journey.is_reached(place) && !journey.is_met((place, 3)) && !journey.is_over());
            (0..4).for_each(|at| journey.played((place, at), true));
            assert_eq!(journey.place(), (place + 1).min(PLACES.len() - 1));
        }
        assert!(journey.is_over());
        let kept: Journey = serde_json::from_str(&serde_json::to_string(&journey).unwrap()).unwrap();
        assert_eq!(kept, journey);
    }
}
