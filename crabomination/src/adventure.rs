//! The adventure: a small collection of cards, two roads with people to play along them,
//! and packs to win from them. This is its roads ([`ROADS`]) and whom somebody has beaten
//! on them ([`Journey`]); the client has its page and plays the matches.
//!
//! Who is met has a name, a face (a card's art) and a deck of their own, which is the
//! same each time: built from so many packs of the place's set, in their colors, with
//! more of what they like. Farther on they have opened more packs, and play better, and
//! many have a rule of their own ([`Twist`]). Anybody plays anyone at any time.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::boosters::{self, Boosters, SetCode};
use crate::card::{CardDefinition, CardType, CreatureType, Keyword};
use crate::cube::{CardFactory, card_def};
use crate::decklist;
use crate::draft::{COPY_CAP, basic_land_factory, suggest_basic_split};
use crate::game::GameState;
use crate::mana::Color::{self, Black, Blue, Green, Red, White};
use crate::variant::Variant;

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

/// What is different in a match with somebody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Twist {
    /// They begin with these on the table.
    Begins(&'static [&'static str]),
    /// So do both, with this one.
    Both(&'static str),
    /// They have so many more cards in the first hand.
    Cards(u32),
    /// They have so much more life.
    Life(i32),
    /// They begin with a basic land of their deck on the table.
    Land,
    /// It goes from plane to plane (CR 901).
    Planes,
    /// They have schemes (CR 904).
    Schemes,
}

impl Twist {
    /// What it means, of somebody who is called `name`.
    pub fn rule(self, name: &str) -> String {
        match self {
            Twist::Begins(cards) => format!("{name} begins with {} on the table.", cards.join(" and ")),
            Twist::Both(card) => format!("Each of you begins with {card} on the table."),
            Twist::Cards(1) => format!("{name} begins with one more card in hand."),
            Twist::Cards(more) => format!("{name} begins with {more} more cards in hand."),
            Twist::Life(more) => format!("{name} begins with {more} more life."),
            Twist::Land => format!("{name} begins with a basic land on the table."),
            Twist::Planes => "The match goes from plane to plane, and each plane has a rule of its own.".into(),
            Twist::Schemes => format!("{name} sets a scheme in motion each turn."),
        }
    }

    pub(crate) fn set_up(self, game: &mut GameState, seat: usize) {
        let begin = |game: &mut GameState, seat: usize, name: &str| {
            if let Some(card) = decklist::find_card(name) {
                game.add_card_to_battlefield(seat, card());
            }
        };
        match self {
            Twist::Begins(cards) => cards.iter().for_each(|card| begin(game, seat, card)),
            Twist::Both(card) => (0..game.players.len()).for_each(|seat| begin(game, seat, card)),
            Twist::Cards(more) => game.players[seat].starting_hand_bonus += more,
            Twist::Life(more) => {
                let theirs = &mut game.players[seat];
                theirs.life += more;
                theirs.starting_life += more;
                theirs.life_at_turn_start += more;
            }
            Twist::Land => {
                // The one their deck has most of.
                let count = |color: &Color| {
                    let land = card_def(basic_land_factory(*color)).name;
                    game.players[seat].library.iter().filter(|card| card.definition.name == land).count()
                };
                let most = Color::ALL.into_iter().max_by_key(count).unwrap_or(Green);
                begin(game, seat, card_def(basic_land_factory(most)).name);
            }
            Twist::Planes => Variant::Planechase.set_up(game, 0),
            Twist::Schemes => {
                use rand::seq::SliceRandom;
                let mut schemes = crate::catalog::schemes();
                schemes.shuffle(&mut rand::rng());
                game.seat_archenemy(seat, schemes);
            }
        }
    }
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
    pub twists: &'static [Twist],
}

impl Foe {
    /// Make `game`, dealt and not begun, one with them at `seat`.
    pub fn sit_down(&self, game: &mut GameState, seat: usize) {
        self.twists.iter().for_each(|twist| twist.set_up(game, seat));
        let theirs = &mut game.players[seat];
        theirs.look.portrait = self.face.into();
        (theirs.life, theirs.starting_life, theirs.life_at_turn_start) = (self.life, self.life, self.life);
    }
}

pub struct Place {
    pub name: &'static str,
    pub about: &'static str,
    /// Whose packs are played with and won there.
    set: &'static str,
    /// A match with the last of them is the best of three ([`is_boss`]).
    pub foes: [Foe; 4],
}

impl Place {
    pub fn set(&self) -> SetCode {
        SetCode::new(self.set).expect("a place's set is one")
    }
}

const USUAL_LIFE: i32 = 20;

/// So many places have a road of their own, one after the other in [`PLACES`].
pub struct Road {
    pub name: &'static str,
    pub about: &'static str,
    pub places: std::ops::Range<usize>,
}

pub static ROADS: [Road; 2] = [
    Road { name: "The Lantern Road", about: "From the farms to the city. Those you meet have better decks the farther you go.", places: 0..5 },
    Road { name: "The Far Road", about: "Much harder. Everyone there has a rule of their own, and more to win.", places: 5..10 },
];

/// The road that a place is on.
pub fn road_of(place: usize) -> usize {
    ROADS.iter().position(|road| road.places.contains(&place)).unwrap_or(0)
}

/// Whether that is the last one of a place, who plays the best of three.
pub fn is_boss((place, at): (usize, usize)) -> bool {
    at + 1 == PLACES[place].foes.len()
}

pub static PLACES: [Place; 10] = [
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
                twists: &[],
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
                twists: &[],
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
                twists: &[],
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
                twists: &[Twist::Begins(&["Overgrown Battlement"])],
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
                twists: &[Twist::Cards(1)],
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
                twists: &[],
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
                twists: &[],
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
                twists: &[Twist::Both("Howling Mine")],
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
                twists: &[],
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
                twists: &[],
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
                twists: &[],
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
                twists: &[Twist::Begins(&["Blood Artist"])],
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
                twists: &[Twist::Begins(&["Bonesplitter"])],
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
                twists: &[Twist::Both("Heartbeat of Spring")],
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
                twists: &[],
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
                twists: &[Twist::Both("Concordant Crossroads")],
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
                twists: &[],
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
                twists: &[],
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
                twists: &[],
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
                twists: &[Twist::Begins(&["Levitation"])],
            },
        ],
    },
    Place {
        name: "The Hedge Country",
        about: "Past the lanterns the stories are true, and they have read about you.",
        set: "eld",
        foes: [
            Foe {
                id: "thistle",
                name: "Goody Thistle",
                face: "Tempting Witch",
                colors: [Black, Green],
                likes: Likes::Big,
                about: "There has been something in the oven since this morning.",
                beaten: "You'll leave a crumb, at least?",
                winning: "Delicious.",
                packs: 24,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Witch's Oven"])],
            },
            Foe {
                id: "halder",
                name: "Sir Halder the Late",
                face: "Smitten Swordmaster",
                colors: [White, Red],
                likes: Likes::Kin(&[CreatureType::Knight]),
                about: "Knights, who are very sorry to have kept you waiting.",
                beaten: "I yield! Also, I am expected elsewhere.",
                winning: "For once I was on time.",
                packs: 24,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Cards(1)],
            },
            Foe {
                id: "wisp",
                name: "Wisp",
                face: "Hypnotic Sprite",
                colors: [Blue, Black],
                likes: Likes::Kin(&[CreatureType::Faerie]),
                about: "Faeries, and more of everything than is good for anybody.",
                beaten: "Again! Again! Again!",
                winning: "You blinked.",
                packs: 25,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Both("Howling Mine")],
            },
            Foe {
                id: "huntsman",
                name: "The Huntsman of the Hedge",
                face: "Yorvo, Lord of Garenbrig",
                colors: [Red, Green],
                likes: Likes::Big,
                about: "Whatever is large and has a skull is on the wall. 30 life.",
                beaten: "Well shot. I'll keep a place on the wall for this day.",
                winning: "Hold still for the painter.",
                packs: 32,
                life: 30,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Fires of Yavimaya"])],
            },
        ],
    },
    Place {
        name: "The River of Souls",
        about: "There is a ferry. The ferryman would like to see how you play first.",
        set: "thb",
        foes: [
            Foe {
                id: "ferryman",
                name: "The Ferryman",
                face: "Tymaret, Chosen from Death",
                colors: [Blue, Black],
                likes: Likes::Spells,
                about: "Two coins for the crossing, and a little more for every card.",
                beaten: "Then I row you back. It's been a long time since I did.",
                winning: "Everyone crosses.",
                packs: 26,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Underworld Dreams"])],
            },
            Foe {
                id: "leto",
                name: "Leto of the Vineyard",
                face: "Gallia of the Endless Dance",
                colors: [Red, Green],
                likes: Likes::Small,
                about: "There is enough for everyone, and then for everyone again.",
                beaten: "Sit! Eat! You've earned it.",
                winning: "Did it go to your head?",
                packs: 26,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Both("Heartbeat of Spring")],
            },
            Foe {
                id: "hespera",
                name: "Hespera the Oracle",
                face: "Naiad of Hidden Coves",
                colors: [White, Blue],
                likes: Likes::Flying,
                about: "Has seen this match before.",
                beaten: "I saw that, too. I had hoped to be wrong.",
                winning: "As it was told.",
                packs: 27,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Cards(2)],
            },
            Foe {
                id: "herakt",
                name: "Herakt the Undefeated",
                face: "Haktos the Unscarred",
                colors: [White, Red],
                likes: Likes::Small,
                about: "The name is a fact, so far. 35 life.",
                beaten: "So that's what it's like.",
                winning: "Undefeated!",
                packs: 34,
                life: 35,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Glorious Anthem"])],
            },
        ],
    },
    Place {
        name: "The Hall at World's End",
        about: "The feast lasts until somebody loses.",
        set: "khm",
        foes: [
            Foe {
                id: "skarn",
                name: "Skarn Snowbeard",
                face: "Axgard Cavalry",
                colors: [White, Red],
                likes: Likes::Small,
                about: "Dwarves with axes, and everybody else with an axe.",
                beaten: "A round for the winner!",
                winning: "Hah! Hold my mug.",
                packs: 28,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Honor of the Pure"])],
            },
            Foe {
                id: "ysolde",
                name: "Ysolde of the Elves",
                face: "Elderleaf Mentor",
                colors: [Black, Green],
                likes: Likes::Kin(&[CreatureType::Elf]),
                about: "Elves, and what they bring with them.",
                beaten: "The woods will be quiet about this.",
                winning: "We were already behind you.",
                packs: 28,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Elemental Bond"])],
            },
            Foe {
                id: "jarl",
                name: "The Drowned Jarl",
                face: "Draugr Necromancer",
                colors: [Blue, Black],
                likes: Likes::Kin(&[CreatureType::Zombie]),
                about: "Was buried with an army, and has woken up with it.",
                beaten: "Back... to bed.",
                winning: "The sea gives back.",
                packs: 29,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Endless Ranks of the Dead"])],
            },
            Foe {
                id: "giantking",
                name: "The King of the Giants",
                face: "Quakebringer",
                colors: [Blue, Red],
                likes: Likes::Kin(&[CreatureType::Giant]),
                about: "The hall stands on all the worlds at once, and so does the king. 40 life.",
                beaten: "HA! The whole hall felt that one. Drink with me!",
                winning: "Sweep that up, somebody.",
                packs: 36,
                life: 40,
                skill: Skill::Hard,
                twists: &[Twist::Planes],
            },
        ],
    },
    Place {
        name: "The City at War",
        about: "You came through these gates once. There are no gates now.",
        set: "war",
        foes: [
            Foe {
                id: "zeph",
                name: "Corporal Zeph",
                face: "Tenth District Legionnaire",
                colors: [White, Red],
                likes: Likes::Small,
                about: "Was told to hold this street, and does.",
                beaten: "Retreat! In good order, please.",
                winning: "The street is held.",
                packs: 30,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Cards(1)],
            },
            Foe {
                id: "mira",
                name: "Mira Quickhand",
                face: "Law-Rune Enforcer",
                colors: [White, Blue],
                likes: Likes::Flying,
                about: "Has closed the bridges. Crossing costs extra.",
                beaten: "All right, all right. Pass.",
                winning: "Papers, please.",
                packs: 30,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Ghostly Prison"])],
            },
            Foe {
                id: "hilda",
                name: "Moss Hilda",
                face: "Kraul Stinger",
                colors: [Black, Green],
                likes: Likes::Big,
                about: "Moss Hagar's sister, and has heard about you.",
                beaten: "Hagar said that you'd do that.",
                winning: "That was for Hagar.",
                packs: 31,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Awakening Zone"])],
            },
            Foe {
                id: "general",
                name: "The Dread General",
                face: "Dreadhorde Butcher",
                colors: [Black, Red],
                likes: Likes::Kin(&[CreatureType::Zombie]),
                about: "Has a plan for every turn, and an army for every plan. 40 life.",
                beaten: "This was not in the plan.",
                winning: "All according to plan.",
                packs: 38,
                life: 40,
                skill: Skill::Hard,
                twists: &[Twist::Schemes],
            },
        ],
    },
    Place {
        name: "The Machine Below",
        about: "The road ends here. So has everybody who took it.",
        set: "one",
        foes: [
            Foe {
                id: "cog",
                name: "Cog",
                face: "Myr Convert",
                colors: [White, Blue],
                likes: Likes::Kin(&[CreatureType::Myr]),
                about: "Runs very well, thank you.",
                beaten: "Error. Error. Well played.",
                winning: "Task complete.",
                packs: 34,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Sol Ring"])],
            },
            Foe {
                id: "needle",
                name: "Sister Needle",
                face: "Flensing Raptor",
                colors: [White, Black],
                likes: Likes::Small,
                about: "Would like to improve you.",
                beaten: "You are... already perfect?",
                winning: "Hold still. This makes you better.",
                packs: 34,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Phyrexian Arena"])],
            },
            Foe {
                id: "rust",
                name: "The Rust Choir",
                face: "Chimney Rabble",
                colors: [Red, Green],
                likes: Likes::Big,
                about: "Every one of them that arrives is heard.",
                beaten: "The song ends.",
                winning: "Louder!",
                packs: 35,
                life: USUAL_LIFE,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Warstorm Surge"])],
            },
            Foe {
                id: "engine",
                name: "The Engine",
                face: "Graaz, Unstoppable Juggernaut",
                colors: [Black, Green],
                likes: Likes::Big,
                about: "The hardest match there is. 40 life, a machine that is already running, and a full hand.",
                beaten: "It stops. Listen: you can hear the road again.",
                winning: "It doesn't stop.",
                packs: 45,
                life: 40,
                skill: Skill::Hard,
                twists: &[Twist::Begins(&["Sol Ring"]), Twist::Cards(2)],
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

pub(crate) const SPELLS: usize = 23;
/// So many of what somebody likes are in what they build from, at least.
const LIKED: usize = 8;
const LANDS: u32 = 17;

fn booster(set: SetCode) -> &'static Boosters {
    boosters::of(set).expect("every place's set has packs")
}

pub(crate) fn is_in(card: &CardDefinition, colors: [Color; 2]) -> bool {
    !card.is_land() && crate::draft::colors_of_cost(&card.cost).iter().all(|c| colors.contains(&c))
}

/// The best deck in `colors` from `cards`, of so many `spells` and so many basic
/// `lands`, with a liking for some of them.
pub(crate) fn deck_of(cards: &[CardFactory], colors: [Color; 2], likes: Option<Likes>, spells: usize, lands: u32) -> Vec<CardFactory> {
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
    (dear, other) = ((dear * spells).div_ceil(SPELLS), (other * spells).div_ceil(SPELLS));
    let mut deck: Vec<CardFactory> = Vec::new();
    let mut aside = Vec::new();
    for card in fits {
        let def = card_def(card);
        let copies = deck.iter().filter(|one| card_def(**one).name == def.name).count();
        let (is_dear, is_other) = (def.cost.cmc() >= 5, !def.is_creature());
        if deck.len() < spells && copies < COPY_CAP as usize && !(is_dear && dear == 0) && !(is_other && other == 0) {
            (dear, other) = (dear - usize::from(is_dear), other - usize::from(is_other));
            deck.push(card);
        } else if copies < COPY_CAP as usize {
            aside.push(card);
        }
    }
    let short = spells.saturating_sub(deck.len());
    deck.extend(aside.into_iter().take(short));
    let lands = suggest_basic_split(&deck, colors, lands + (spells - deck.len()) as u32);
    for color in Color::ALL {
        let n = lands.get(&color).copied().unwrap_or(0) as usize;
        deck.extend(std::iter::repeat_n(basic_land_factory(color), n));
    }
    deck
}

/// So a foe's deck isn't the same in each adventure.
pub(crate) fn seed_of(seed: u64, id: &str) -> u64 {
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
    /// Where the last match was.
    #[serde(default)]
    last: usize,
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
        let mut journey = Journey { seed, name: name.into(), deck: String::new(), beaten: Vec::new(), packs: Vec::new(), opened: 0, won: 0, lost: 0, last: 0 };
        let main = deck_of(&cards, colors, None, SPELLS, LANDS);
        for card in &main {
            if let Some(at) = cards.iter().position(|one| card_def(*one).name == card_def(*card).name) {
                cards.swap_remove(at);
            }
        }
        journey.deck = decklist::as_text(&main, &cards);
        journey
    }

    /// What tells it from another one.
    pub fn id(&self) -> u64 {
        self.seed
    }

    /// How many people there are on both roads, and how many of them they have beaten.
    pub fn progress(&self) -> (usize, usize) {
        ((0..PLACES.len()).map(|place| self.beaten_in(place)).sum(), PLACES.iter().map(|place| place.foes.len()).sum())
    }

    pub fn has_beaten(&self, foe: &Foe) -> bool {
        self.beaten.iter().any(|id| id == foe.id)
    }

    /// How many of the people of a place they have beaten.
    pub fn beaten_in(&self, place: usize) -> usize {
        PLACES[place].foes.iter().filter(|foe| self.has_beaten(foe)).count()
    }

    /// Who comes next: at the place of the last match, or the first one that has
    /// somebody whom they haven't beaten.
    pub fn next(&self) -> (usize, usize) {
        let left = |place: usize| Some((place, PLACES[place].foes.iter().position(|foe| !self.has_beaten(foe))?));
        std::iter::once(self.last).chain(0..PLACES.len()).filter(|place| *place < PLACES.len()).find_map(left).unwrap_or((self.last, 0))
    }

    /// Whether they have beaten everybody on that road.
    pub fn is_over(&self, road: usize) -> bool {
        PLACES[ROADS[road].places.clone()].iter().flat_map(|place| &place.foes).all(|foe| self.has_beaten(foe))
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
        deck_of(&cards, foe.colors, Some(foe.likes), SPELLS, LANDS)
    }

    /// Beating that one brings so many packs. The first time it is more.
    pub fn prize(&self, at: (usize, usize)) -> usize {
        let far = road_of(at.0);
        match (self.has_beaten(foe(at)), is_boss(at)) {
            (true, _) => 1,
            (false, false) => 2 + far,
            (false, true) => 4 + 2 * far,
        }
    }

    /// They have beaten that one, or have lost to them.
    pub fn played(&mut self, at: (usize, usize), won: bool) {
        self.last = at.0;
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
                assert!(at < 5 || !foe.twists.is_empty(), "everyone on the far road has a rule");
            }
        }
    }

    /// A match with each of them has their life, their face and their rules.
    #[test]
    fn everyone_brings_their_own_rules() {
        for (at, foe) in PLACES.iter().enumerate().flat_map(|(at, place)| place.foes.iter().map(move |foe| (at, foe))) {
            let mut game = crate::game::two_player_game();
            for _ in 0..2 * 40 {
                (0..2).for_each(|seat| _ = game.add_card_to_library(seat, crate::catalog::forest()));
            }
            foe.sit_down(&mut game, 1);
            let lives = [0, 1].map(|seat| game.effective_life(seat));
            assert_eq!((lives, game.players[1].look.portrait.as_str()), ([20, foe.life], foe.face), "{}", foe.name);
            let on_table = |game: &GameState, seat: usize| -> Vec<&'static str> {
                game.battlefield.iter().filter(|card| card.controller == seat).map(|card| card.definition.name).collect()
            };
            let hand = |game: &GameState, seat: usize| game.starting_hand_size(seat) as usize;
            let mut theirs: Vec<&str> = Vec::new();
            let (mut mine, mut cards) = (Vec::new(), 7);
            for twist in foe.twists {
                assert!(twist.rule(foe.name).ends_with('.'));
                match twist {
                    Twist::Begins(names) => theirs.extend(*names),
                    Twist::Both(name) => [&mut theirs, &mut mine].into_iter().for_each(|side| side.push(*name)),
                    Twist::Cards(more) => cards += *more as usize,
                    Twist::Life(_) | Twist::Land => unreachable!("nobody on the road has it"),
                    Twist::Planes => assert_eq!(game.face_up_planes().len(), 1),
                    Twist::Schemes => assert!(game.archenemy == Some(1) && game.players[1].scheme_deck.len() > 10 && !game.same_team(0, 1)),
                }
            }
            assert_eq!((on_table(&game, 1), on_table(&game, 0)), (theirs, mine), "{} at {at}", foe.name);
            assert_eq!((hand(&game, 1), hand(&game, 0)), (cards, 7), "{}", foe.name);
            let kept: GameState = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
            assert_eq!(hand(&kept, 1), cards);
            game.start_mulligan_phase();
            assert_eq!([0, 1].map(|seat| game.players[seat].hand.len()), [7, cards], "{}", foe.name);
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
        assert_eq!((journey.collection(), journey.next(), journey.prize((0, 3)), journey.prize((9, 3))), (35, (0, 0), 4, 6));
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
        // Anywhere, in any order: it goes on where the last match was.
        journey.played((7, 3), true);
        assert_eq!((journey.next(), journey.packs.len()), ((7, 0), 7));
        for (road, its) in ROADS.iter().enumerate() {
            assert!(!journey.is_over(road));
            for place in its.places.clone() {
                assert_eq!(road_of(place), road);
                (0..4).for_each(|at| journey.played((place, at), true));
            }
            assert!(journey.is_over(road));
        }
        assert_eq!(journey.next(), (9, 0));
        let kept: Journey = serde_json::from_str(&serde_json::to_string(&journey).unwrap()).unwrap();
        assert_eq!(kept, journey);
    }
}
