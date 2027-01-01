//! The climb: a small deck, and nine opponents on the way up, each with a better deck
//! than the one before. After a win the deck gets new cards, or its player a rule of
//! their own, or some cards leave the deck ([`Reward`]). The first loss ends it, and the
//! next climb begins with a deck from scratch: nothing is carried over.
//!
//! Who waits on which floor and what there is to choose from comes of the climb's seed.
//! The client has its page and plays the matches.

use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::adventure::{STARTS, Skill, Twist, deck_of, is_in};
use crate::boosters::{self, Boosters, SetCode};
use crate::cube::{CardFactory, card_brief, card_def};
use crate::decklist;
use crate::draft::{basic_land_factory, suggest_basic_split};
use crate::game::GameState;
use crate::mana::{Color, ColorSet};

/// So many floors there are, with an opponent on each.
pub const FLOORS: u32 = 9;
/// The last of so many floors is a boss's, and the next ones have cards of another set.
pub const PART: u32 = 3;

/// What the deck to begin with has.
const SPELLS: usize = 14;
const LANDS: u32 = 10;

/// So many new cards are shown, and so many of them one may take. A land comes along
/// with that many.
pub const SHOWN: usize = 5;
pub const TAKEN: usize = 2;

/// What a player has from the start of each of their matches.
pub struct Boon {
    /// What a saved climb knows it by.
    pub id: &'static str,
    pub name: &'static str,
    pub rule: &'static str,
    /// It is this card, on the table.
    pub card: Option<&'static str>,
    twists: &'static [Twist],
    /// Only bosses leave one of these.
    strong: bool,
}

const fn of_a_card(id: &'static str, name: &'static str, rule: &'static str, card: &'static [&'static str; 1], twists: &'static [Twist], strong: bool) -> Boon {
    Boon { id, name, rule, card: Some(card[0]), twists, strong }
}

/// A [`Boon`] that is a card on the table.
macro_rules! on_the_table {
    ($id:literal, $name:literal, $rule:literal, $card:literal, $strong:literal) => {{
        const CARD: [&str; 1] = [$card];
        of_a_card($id, $name, $rule, &CARD, &[Twist::Begins(&CARD)], $strong)
    }};
}

pub static BOONS: [Boon; 20] = [
    Boon { id: "life", name: "Second Wind", rule: "You begin with 5 more life.", card: None, twists: &[Twist::Life(5)], strong: false },
    Boon { id: "hand", name: "Full Hands", rule: "You have one more card in your first hand.", card: None, twists: &[Twist::Cards(1)], strong: false },
    Boon { id: "land", name: "Head Start", rule: "You begin with a basic land on the table.", card: None, twists: &[Twist::Land], strong: false },
    on_the_table!("axe", "A Sharp Edge", "Two more power, for whoever carries it.", "Bonesplitter", false),
    on_the_table!("welcome", "A Warm Welcome", "You gain life as your creatures arrive.", "Ajani's Welcome", false),
    on_the_table!("drums", "War Drums", "One creature alone can't block yours.", "Goblin War Drums", false),
    on_the_table!("haste", "No Waiting", "Your creatures attack as soon as they are there.", "Fervor", false),
    on_the_table!("tremors", "Heavy Steps", "Each creature of yours hurts them as it arrives.", "Impact Tremors", false),
    on_the_table!("prison", "A High Wall", "To attack you costs them mana.", "Ghostly Prison", false),
    on_the_table!("stone", "A Spare Stone", "One more mana each turn, or a card.", "Mind Stone", false),
    on_the_table!("arena", "The Price of Knowledge", "A card more each turn, for 1 life.", "Phyrexian Arena", false),
    on_the_table!("bombs", "Nothing Is Wasted", "A creature that is lost anyway can do 1 damage.", "Goblin Bombardment", false),
    Boon { id: "heart", name: "Iron Heart", rule: "You begin with 10 more life.", card: None, twists: &[Twist::Life(10)], strong: true },
    Boon { id: "pockets", name: "Deep Pockets", rule: "You have two more cards in your first hand.", card: None, twists: &[Twist::Cards(2)], strong: true },
    on_the_table!("banner", "Under One Banner", "Your creatures are all larger.", "Glorious Anthem", true),
    on_the_table!("wings", "Wings for Everyone", "Your creatures all fly.", "Levitation", true),
    on_the_table!("ring", "The Ring", "Two more mana each turn.", "Sol Ring", true),
    on_the_table!("wake", "The Wake", "Your creatures are larger, and your lands give twice as much.", "Mirari's Wake", true),
    on_the_table!("loot", "Spoils", "A card each time one of your creatures hurts them.", "Coastal Piracy", true),
    on_the_table!("hammer", "The Hammer", "Three more power, trample and lifelink, for whoever carries it.", "Loxodon Warhammer", true),
];

pub fn boon(id: &str) -> Option<&'static Boon> {
    BOONS.iter().find(|boon| boon.id == id)
}

/// What the bosses have, each of one of these.
const BOSSES: [&[&[Twist]]; 3] = [
    &[
        &[Twist::Begins(&["Bonesplitter"])],
        &[Twist::Begins(&["Overgrown Battlement"])],
        &[Twist::Cards(1)],
        &[Twist::Both("Howling Mine")],
    ],
    &[
        &[Twist::Begins(&["Glorious Anthem"])],
        &[Twist::Begins(&["Blood Artist"])],
        &[Twist::Planes],
        &[Twist::Both("Heartbeat of Spring")],
    ],
    &[
        &[Twist::Begins(&["Phyrexian Arena"])],
        &[Twist::Cards(1), Twist::Begins(&["Sol Ring"])],
        &[Twist::Begins(&["Glorious Anthem", "Impact Tremors"])],
    ],
];

/// How many packs the deck on each floor is from. A boss has rules on top of theirs.
const PACKS: [usize; FLOORS as usize] = [2, 2, 2, 3, 4, 4, 6, 7, 6];
/// And how much life there is.
const LIFE: [i32; FLOORS as usize] = [12, 14, 14, 15, 18, 18, 20, 22, 20];

/// Whoever waits on a floor.
pub struct Rival {
    /// The best creature of their deck, whose name and face they have.
    pub face: &'static str,
    pub deck: Vec<CardFactory>,
    pub colors: ColorSet,
    pub life: i32,
    pub skill: Skill,
    pub twists: &'static [Twist],
    pub boss: bool,
}

impl Rival {
    /// Make `game`, dealt and not begun, one with them at `seat`.
    pub fn sit_down(&self, game: &mut GameState, seat: usize) {
        let theirs = &mut game.players[seat];
        theirs.look.portrait = self.face.into();
        self.twists.iter().for_each(|twist| twist.set_up(game, seat));
        // The life of their floor, whatever a rule gives them.
        let theirs = &mut game.players[seat];
        (theirs.life, theirs.starting_life, theirs.life_at_turn_start) = (self.life, self.life, self.life);
    }
}

/// How well whoever waits on `floor`, from 1 on, plays.
pub fn skill(floor: u32) -> Skill {
    match floor {
        ..=2 => Skill::Easy,
        3..=5 => Skill::Medium,
        _ => Skill::Hard,
    }
}

/// After a win, one of these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reward {
    /// Up to [`TAKEN`] of the new cards, by their place in [`Offer::cards`].
    Cards(Vec<usize>),
    /// The rule.
    Boon,
    /// Up to [`Offer::cut`] cards, by name, leave the deck.
    Cut(Vec<String>),
    Nothing,
}

/// What there is to choose from.
pub struct Offer {
    pub cards: Vec<CardFactory>,
    /// `None` once they have every one there is.
    pub boon: Option<&'static Boon>,
    pub cut: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stands {
    ToPlay,
    /// The last match was won, and there is a [`Reward`] to choose.
    ToChoose,
    Lost,
    /// At the top.
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Climb {
    seed: u64,
    /// What the deck is called.
    pub name: String,
    colors: [Color; 2],
    /// As a decklist.
    pub deck: String,
    /// By [`Boon::id`].
    boons: Vec<String>,
    /// So many floors are behind them.
    pub won: u32,
    pub stands: Stands,
}

impl Climb {
    /// Begin one with a deck of the colors of one of the [`STARTS`].
    pub fn begin(start: usize, seed: u64) -> Climb {
        let (name, colors, _) = STARTS[start];
        let mut climb = Climb { seed, name: name.into(), colors, deck: String::new(), boons: Vec::new(), won: 0, stands: Stands::ToPlay };
        let set = climb.booster(1);
        let mut rng = climb.rng("begin", 0);
        let mut cards = Vec::new();
        let mut draw = |sheet: &[CardFactory], many: usize| {
            let fits: Vec<CardFactory> = sheet.iter().copied().filter(|card| is_in(card_def(*card), colors)).collect();
            cards.extend((0..many).filter_map(|_| fits.choose(&mut rng)));
        };
        draw(&set.common, 18);
        draw(&set.uncommon, 4);
        climb.deck = decklist::as_text(&deck_of(&cards, colors, None, SPELLS, LANDS), &[]);
        climb
    }

    /// What tells it from another one.
    pub fn id(&self) -> u64 {
        self.seed
    }

    fn rng(&self, what: &str, at: u32) -> StdRng {
        StdRng::seed_from_u64(crate::adventure::seed_of(self.seed, what).wrapping_add(u64::from(at)))
    }

    /// Where they are to play next, or have lost: 1 is the first.
    pub fn floor(&self) -> u32 {
        (self.won + 1).min(FLOORS)
    }

    /// Whose cards there are on each part of the way.
    pub fn sets(&self) -> [SetCode; (FLOORS / PART) as usize] {
        let mut sets = its_sets();
        sets.shuffle(&mut self.rng("sets", 0));
        std::array::from_fn(|at| sets[at % sets.len()])
    }

    fn booster(&self, floor: u32) -> &'static Boosters {
        boosters::of(self.sets()[((floor - 1) / PART) as usize]).expect("a climb's sets have packs")
    }

    /// The deck's cards.
    pub fn cards(&self) -> Vec<CardFactory> {
        decklist::parse_decklist(&self.deck).main
    }

    pub fn boons(&self) -> impl Iterator<Item = &'static Boon> {
        self.boons.iter().filter_map(|id| boon(id))
    }

    /// Who waits on the floor they are to play next.
    pub fn rival(&self) -> Rival {
        self.rival_on(self.floor())
    }

    fn rival_on(&self, floor: u32) -> Rival {
        let (set, mut rng) = (self.booster(floor), self.rng("rival", floor));
        let boss = floor.is_multiple_of(PART);
        let mut colors = Color::ALL;
        colors.shuffle(&mut rng);
        let colors = [colors[0], colors[1]];
        let mut cards: Vec<CardFactory> = (0..PACKS[floor as usize - 1]).flat_map(|_| set.roll(&mut rng)).collect();
        // Few packs may not have a deck in two colors.
        while cards.iter().filter(|card| is_in(card_def(**card), colors)).count() < SPELLS + 3 {
            cards.push(set.common[rng.random_range(0..set.common.len())]);
        }
        // As large as the player's may be by then.
        let more = (floor as usize - 1) / 2;
        let deck = deck_of(&cards, colors, None, SPELLS + more, LANDS + (more as u32).div_ceil(2));
        let worth = |card: &&CardFactory| {
            let brief = card_brief(**card);
            (card_def(**card).is_legendary(), set.is_rare(card_def(**card).name), brief.base_score + brief.quality)
        };
        let creatures = deck.iter().filter(|card| card_def(**card).is_creature());
        let face = creatures.max_by_key(worth).or(deck.first()).map_or("Ornithopter", |card| card_def(*card).name);
        let part = (floor as usize - 1) / PART as usize;
        let twists: &[Twist] = if boss { BOSSES[part].choose(&mut rng).expect("every boss has some") } else { &[] };
        Rival {
            face,
            deck,
            colors: colors.into_iter().collect(),
            life: LIFE[floor as usize - 1],
            skill: skill(floor),
            twists,
            boss,
        }
    }

    /// Give whoever climbs, at `seat`, what they have.
    pub fn sit_down(&self, game: &mut GameState, seat: usize) {
        self.boons().flat_map(|boon| boon.twists).for_each(|twist| twist.set_up(game, seat));
    }

    /// The match on [`Self::floor`] is over.
    pub fn played(&mut self, won: bool) {
        if self.stands != Stands::ToPlay {
            return;
        }
        self.stands = match won {
            false => Stands::Lost,
            true if self.won + 1 == FLOORS => Stands::Done,
            true => Stands::ToChoose,
        };
        self.won += u32::from(won);
    }

    /// What the floor that they have just won on has for them: after a boss it is rare
    /// cards, a strong rule, and a card more to leave behind.
    pub fn offer(&self) -> Offer {
        let boss = self.won.is_multiple_of(PART);
        let (set, mut rng) = (self.booster(self.won.max(1)), self.rng("offer", self.won));
        let sheets: [&[CardFactory]; SHOWN] = match boss {
            true => [&set.rare; SHOWN],
            false => [&set.rare, &set.uncommon, &set.uncommon, &set.common, &set.common],
        };
        let mut cards: Vec<CardFactory> = Vec::new();
        for sheet in sheets {
            let fits = |card: &&CardFactory| is_in(card_def(**card), self.colors) && !cards.contains(card);
            let fits: Vec<&CardFactory> = sheet.iter().filter(fits).collect();
            // The better of two.
            let two = fits.sample(&mut rng, 2).copied().copied();
            cards.extend(two.max_by_key(|card| card_brief(*card).base_score + card_brief(*card).quality));
        }
        let new = |boon: &&Boon| !self.boons.iter().any(|id| id == boon.id);
        let of = |strong: bool| BOONS.iter().filter(new).filter(|boon| boon.strong == strong).collect::<Vec<_>>();
        let boons = Some(of(boss)).filter(|boons| !boons.is_empty()).unwrap_or_else(|| of(!boss));
        let boon = boons.choose(&mut rng).copied();
        Offer { cards, boon, cut: if boss { 3 } else { 2 } }
    }

    /// Take a reward, and go on. Whether it is one of those that are offered.
    pub fn take(&mut self, reward: &Reward) -> bool {
        if self.stands != Stands::ToChoose {
            return false;
        }
        let offer = self.offer();
        let mut deck = self.cards();
        match reward {
            Reward::Cards(at) => {
                let new: Vec<CardFactory> = at.iter().filter_map(|at| offer.cards.get(*at).copied()).collect();
                if new.is_empty() || new.len() != at.len() || new.len() > TAKEN || (1..at.len()).any(|i| at[..i].contains(&at[i])) {
                    return false;
                }
                let land = (new.len() == TAKEN).then(|| self.land_for(&deck, &new));
                // The new ones after the old ones, and the lands last.
                let first_land = deck.iter().position(|card| card_def(*card).is_basic()).unwrap_or(deck.len());
                deck.splice(first_land..first_land, new);
                deck.extend(land);
            }
            Reward::Boon => match offer.boon {
                Some(boon) => self.boons.push(boon.id.into()),
                None => return false,
            },
            Reward::Cut(names) => {
                if names.is_empty() || names.len() > offer.cut {
                    return false;
                }
                for name in names {
                    let Some(at) = deck.iter().position(|card| card_def(*card).name == name) else { return false };
                    deck.remove(at);
                }
            }
            Reward::Nothing => {}
        }
        self.deck = decklist::as_text(&deck, &[]);
        self.stands = Stands::ToPlay;
        true
    }

    /// The basic land that `deck` is shortest of with the `new` cards in it.
    fn land_for(&self, deck: &[CardFactory], new: &[CardFactory]) -> CardFactory {
        let all: Vec<CardFactory> = deck.iter().chain(new).copied().collect();
        let has = |color: Color| {
            let land = card_def(basic_land_factory(color)).name;
            deck.iter().filter(|card| card_def(**card).name == land).count() as i64
        };
        let lands = self.colors.iter().map(|color| has(*color)).sum::<i64>() as u32 + 1;
        let ideal = suggest_basic_split(&all, self.colors, lands);
        let short = |color: &Color| i64::from(ideal.get(color).copied().unwrap_or(0)) - has(*color);
        basic_land_factory(self.colors.into_iter().max_by_key(short).expect("two colors"))
    }
}

/// The sets whose cards there can be: of the last fifteen years or so, whose commons
/// are about as strong as each other's.
fn its_sets() -> Vec<SetCode> {
    let own = |one: &&Boosters| one.all().all(|card| !crate::is_universes_beyond(card_def(card).name));
    boosters::sets().iter().filter(|one| one.set.released >= "2010").filter(own).map(Boosters::code).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(cards: &[CardFactory]) -> Vec<&'static str> {
        cards.iter().map(|card| card_def(*card).name).collect()
    }

    fn lands(cards: &[CardFactory]) -> usize {
        cards.iter().filter(|card| card_def(**card).is_basic()).count()
    }

    /// Dealt, and not begun.
    fn dealt(yours: &[CardFactory], theirs: &[CardFactory]) -> GameState {
        let arcs = |cards: &[CardFactory]| cards.iter().map(|card| crate::cube::card_arc(*card)).collect::<Vec<_>>();
        crate::draft::deal_limited([arcs(yours), arcs(theirs)].iter().map(Vec::as_slice))
    }

    #[test]
    fn somebody_waits_on_every_floor() {
        for (start, (name, colors, _)) in STARTS.iter().enumerate() {
            let climb = Climb::begin(start, 11 + start as u64);
            let deck = climb.cards();
            assert_eq!((deck.len(), lands(&deck)), (24, 10), "{name}");
            assert!(deck.iter().all(|card| card_def(*card).is_land() || is_in(card_def(*card), *colors)), "{name}");
            let sets = climb.sets();
            assert!(sets[0] != sets[1] && sets[1] != sets[2] && sets[0] != sets[2]);
            for floor in 1..=FLOORS {
                let rival = climb.rival_on(floor);
                assert_eq!(names(&rival.deck), names(&climb.rival_on(floor).deck), "the same each time");
                assert!(card_def(decklist::find_card(rival.face).unwrap()).is_creature(), "{}", rival.face);
                let lands = lands(&rival.deck);
                assert!((24..=30).contains(&rival.deck.len()) && (10..=12).contains(&lands), "{} with {lands}", rival.deck.len());
                assert_eq!((rival.boss, rival.twists.is_empty()), (floor % 3 == 0, floor % 3 != 0));
                let mut game = dealt(&deck, &rival.deck);
                rival.sit_down(&mut game, 1);
                assert_eq!((game.players[1].life, game.players[1].look.portrait.as_str()), (rival.life, rival.face));
            }
        }
    }

    /// To the top: cards one time, a rule the next, and then fewer cards.
    #[test]
    fn a_climb_goes_to_the_top() {
        let mut climb = Climb::begin(3, 5);
        assert!(!climb.take(&Reward::Nothing), "nothing was won yet");
        for floor in 1..=FLOORS {
            assert_eq!((climb.floor(), climb.stands), (floor, Stands::ToPlay));
            let (had, boons) = (climb.cards(), climb.boons().count());
            climb.played(true);
            climb.played(false);
            assert_eq!(climb.won, floor, "a match counts once");
            if floor == FLOORS {
                break;
            }
            let offer = climb.offer();
            let boss = floor.is_multiple_of(PART);
            assert_eq!((offer.cards.len(), offer.cut), (SHOWN, if boss { 3 } else { 2 }));
            assert!(offer.cards.iter().all(|card| is_in(card_def(*card), climb.colors)));
            assert_eq!(names(&offer.cards), names(&climb.offer().cards), "the same each time");
            match floor % 3 {
                1 => {
                    for not in [vec![], vec![0, 0], vec![0, 1, 2], vec![9]] {
                        assert!(!climb.take(&Reward::Cards(not)));
                    }
                    assert!(climb.take(&Reward::Cards(vec![0, 3])));
                    let deck = climb.cards();
                    assert_eq!((deck.len(), lands(&deck)), (had.len() + 3, lands(&had) + 1));
                    assert!([0, 3].iter().all(|at| names(&deck).contains(&card_def(offer.cards[*at]).name)));
                }
                2 => {
                    let boon = offer.boon.unwrap();
                    assert!(!boon.strong && climb.take(&Reward::Boon));
                    assert_eq!((climb.boons().count(), climb.boons().last().unwrap().id), (boons + 1, boon.id));
                }
                _ => {
                    assert!(offer.boon.unwrap().strong);
                    let gone = |n: usize| had[..n].iter().map(|card| card_def(*card).name.to_string()).collect::<Vec<_>>();
                    for not in [vec![], gone(4), vec!["Black Lotus".to_string()]] {
                        assert!(!climb.take(&Reward::Cut(not)));
                    }
                    assert!(climb.take(&Reward::Cut(gone(3))));
                    assert_eq!(climb.cards().len(), had.len() - 3);
                }
            }
            let kept: Climb = serde_json::from_str(&serde_json::to_string(&climb).unwrap()).unwrap();
            assert_eq!(kept, climb);
        }
        assert_eq!((climb.stands, climb.floor()), (Stands::Done, FLOORS));
        let mut other = Climb::begin(3, 5);
        other.played(true);
        assert!(other.take(&Reward::Cards(vec![2])) && other.cards().len() == 25, "one card brings no land");
        other.played(false);
        assert_eq!((other.stands, other.won, other.floor()), (Stands::Lost, 1, 2));
    }

    /// Every rule does what it says, and none is offered twice.
    #[test]
    fn a_rule_is_there_from_the_start() {
        let mut climb = Climb::begin(0, 9);
        let rival = climb.rival();
        for boon in &BOONS {
            climb.boons = vec![boon.id.into()];
            let mut game = dealt(&climb.cards(), &rival.deck);
            climb.sit_down(&mut game, 0);
            let on_table: Vec<&str> = game.battlefield.iter().map(|card| card.definition.name).collect();
            match (boon.card, boon.twists) {
                (Some(card), _) => assert_eq!(on_table, [card]),
                (None, [Twist::Life(more)]) => assert_eq!(game.players[0].life, 20 + more),
                (None, [Twist::Cards(more)]) => assert_eq!(game.starting_hand_size(0), 7 + more),
                (None, [Twist::Land]) => assert!(["Plains", "Island"].contains(&on_table[0])),
                _ => panic!("{} does nothing", boon.id),
            }
            assert!(boon.rule.ends_with('.') && game.battlefield.iter().all(|card| card.controller == 0), "{}", boon.id);
        }
        let all: Vec<String> = BOONS.iter().map(|boon| boon.id.to_string()).collect();
        climb.played(true);
        climb.boons = all[1..].to_vec();
        assert_eq!(climb.offer().boon.unwrap().id, all[0]);
        climb.boons = all;
        assert!(climb.offer().boon.is_none() && !climb.take(&Reward::Boon) && climb.take(&Reward::Nothing));
    }

    /// `cargo test -p crabomination --lib climb -- --ignored --nocapture`: how far bots get
    /// that take any reward, to see how steep it is.
    #[test]
    #[ignore = "a minute of games, for a look"]
    fn how_far_bots_get() {
        use crate::recommend::Pilot;
        use crate::server::{EvalWeights, bot::play_fixes::ADOPTED};
        let medium = EvalWeights::default().with_fra_fixes().with_play_fixes(ADOPTED);
        let games = std::env::var("CLIMBS").ok().and_then(|n| n.parse().ok()).unwrap_or(40u64);
        let played = std::sync::Mutex::new(vec![(0u32, 0u32); FLOORS as usize]);
        // `BOSSES=1`: only their floors, and how each of their rules does.
        let only_bosses = std::env::var_os("BOSSES").is_some();
        let rules = std::sync::Mutex::new(std::collections::BTreeMap::new());
        let next = std::sync::atomic::AtomicU64::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                let work = || {
                    loop {
                        let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if seed >= games {
                            return;
                        }
                        let mut climb = Climb::begin(seed as usize % STARTS.len(), seed * 7919);
                        // Every floor is played, whatever became of the one before.
                        for floor in 1..=FLOORS {
                            let rival = climb.rival();
                            if only_bosses && !rival.boss {
                                climb.played(true);
                                climb.take(&if floor % 2 == 0 { Reward::Boon } else { Reward::Cards(vec![0, 1]) });
                                continue;
                            }
                            let mut game = dealt(&climb.cards(), &rival.deck);
                            rival.sit_down(&mut game, 1);
                            climb.sit_down(&mut game, 0);
                            game.rng.reseed(seed * 100 + u64::from(floor));
                            game.roll_for_first_turn();
                            let theirs = if rival.skill == Skill::Easy { EvalWeights::baseline() } else { medium };
                            let pilots = [Pilot::Scored(medium), Pilot::Scored(theirs)];
                            let end = crate::pod::play_pod_game_observed(&game, &pilots, 8000, seed, None, None, None);
                            let won = end.winner == Some(0);
                            {
                                let mut played = played.lock().unwrap();
                                let at = &mut played[floor as usize - 1];
                                (at.0, at.1) = (at.0 + u32::from(won), at.1 + 1);
                            }
                            if rival.boss {
                                let mut rules = rules.lock().unwrap();
                                let at: &mut (u32, u32) = rules.entry((floor, format!("{:?}", rival.twists))).or_default();
                                (at.0, at.1) = (at.0 + u32::from(won), at.1 + 1);
                            }
                            climb.played(true);
                            match (seed + u64::from(floor)) % 3 {
                                0 => climb.take(&Reward::Boon),
                                _ => climb.take(&Reward::Cards(vec![0, 1])),
                            };
                        }
                    }
                };
                std::thread::Builder::new().stack_size(crate::server::ENGINE_STACK_BYTES).spawn_scoped(scope, work).unwrap();
            }
        });
        let mut all = 1.0;
        for (floor, (won, of)) in played.lock().unwrap().iter().enumerate() {
            if *of == 0 {
                continue;
            }
            let share = f64::from(*won) / f64::from(*of);
            all *= share;
            println!("floor {}: {won} of {of} won ({:.0}%), {:.1}% get past it", floor + 1, share * 100.0, all * 100.0);
        }
        for ((floor, rule), (won, of)) in rules.lock().unwrap().iter() {
            println!("floor {floor}, {rule}: {won} of {of}");
        }
    }
}
