//! A board set up by hand, to be played from: what each side has where, whose turn
//! it is, and what there is to do. As text ([`Board::text`]) it looks like a
//! decklist, so it can be sent in a message, changed there, and read again
//! ([`Board::read`]):
//!
//! ```text
//! Puzzle: The last point
//! Goal: Win this turn
//! Turn: Yours
//!
//! You: 3 life
//! Battlefield
//! 2 Mountain
//! 1 Mountain [tapped]
//! 1 Goblin Guide [new, 2 +1/+1]
//! 1 Rancor [on Goblin Guide]
//! Hand
//! 1 Lightning Bolt
//!
//! Opponent: 7 life
//! ```

use std::fmt::Write;

use rand::SeedableRng;
use rand::seq::SliceRandom;

use crate::card::{CardId, CounterType};
use crate::cube::{CardFactory, card_def};
use crate::decklist;
use crate::game::{GameState, StackItem, TurnStep};
use crate::player::Player;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Goal {
    /// None: play on from here.
    #[default]
    Play,
    WinNow,
    WinNextTurn,
    Survive,
}

impl Goal {
    pub const ALL: [Goal; 4] = [Goal::Play, Goal::WinNow, Goal::WinNextTurn, Goal::Survive];

    pub fn label(self) -> &'static str {
        match self {
            Goal::Play => "Just play",
            Goal::WinNow => "Win this turn",
            Goal::WinNextTurn => "Win by your next turn",
            Goal::Survive => "Survive the opponent's turn",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Battlefield,
    Hand,
    Graveyard,
    Exile,
    /// Its top card first.
    Library,
}

impl Zone {
    pub const ALL: [Zone; 5] = [Zone::Battlefield, Zone::Hand, Zone::Graveyard, Zone::Exile, Zone::Library];

    pub fn label(self) -> &'static str {
        match self {
            Zone::Battlefield => "Battlefield",
            Zone::Hand => "Hand",
            Zone::Graveyard => "Graveyard",
            Zone::Exile => "Exile",
            Zone::Library => "Library",
        }
    }
}

/// The counters a card can be given.
pub const COUNTERS: [CounterType; 14] = [
    CounterType::PlusOnePlusOne,
    CounterType::MinusOneMinusOne,
    CounterType::Loyalty,
    CounterType::Charge,
    CounterType::Stun,
    CounterType::Shield,
    CounterType::Time,
    CounterType::Lore,
    CounterType::Oil,
    CounterType::Level,
    CounterType::Age,
    CounterType::Quest,
    CounterType::Defense,
    CounterType::Finality,
];

/// A card somewhere. All but its name is for the battlefield.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Placed {
    pub name: String,
    pub tapped: bool,
    /// It came this turn, and can't attack yet.
    pub new: bool,
    /// Instead of those it comes with, for each kind.
    pub counters: Vec<(CounterType, u32)>,
    /// What an Aura or Equipment is on: whose side, and which card there.
    pub on: Option<(usize, usize)>,
}

impl Placed {
    pub fn new(name: impl Into<String>) -> Self {
        Placed { name: name.into(), ..Default::default() }
    }

    pub fn count(&self, kind: CounterType) -> u32 {
        self.counters.iter().find(|(one, _)| *one == kind).map_or(0, |(_, n)| *n)
    }

    pub fn set_count(&mut self, kind: CounterType, n: u32) {
        self.counters.retain(|(one, _)| *one != kind);
        if n > 0 {
            self.counters.push((kind, n));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Side {
    pub life: i32,
    pub poison: u32,
    zones: [Vec<Placed>; 5],
}

impl Default for Side {
    fn default() -> Self {
        Side { life: 20, poison: 0, zones: Default::default() }
    }
}

impl Side {
    pub fn zone(&self, zone: Zone) -> &[Placed] {
        &self.zones[zone as usize]
    }

    pub fn zone_mut(&mut self, zone: Zone) -> &mut Vec<Placed> {
        &mut self.zones[zone as usize]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Board {
    pub title: String,
    pub goal: Goal,
    /// It is the opponent's turn. Either way it is the first main phase.
    pub theirs: bool,
    /// The player who has it before them, and the opponent.
    pub sides: [Side; 2],
}

/// More cards than this in a library are a library, and no longer cards put on top.
const STACKED: usize = 10;

/// As many cards as a library has at least, or whoever draws would lose.
const LIBRARY: usize = 30;
const LONGEST_TITLE: usize = 60;
/// As many as there can be of cards and life, so that nobody sends a board that
/// stops the game.
const MOST_CARDS: usize = 400;
const MOST_LIFE: i32 = 1_000_000;

impl Board {
    pub fn is_empty(&self) -> bool {
        self.sides.iter().all(|side| side.zones.iter().all(Vec::is_empty))
    }

    /// The game stops after so many more turns, to see whether the goal was met.
    pub fn horizon(&self) -> Option<u32> {
        match self.goal {
            Goal::Play => None,
            Goal::WinNow => Some(0),
            Goal::WinNextTurn | Goal::Survive if self.theirs => Some(u32::from(self.goal == Goal::WinNextTurn)),
            Goal::WinNextTurn => Some(2),
            Goal::Survive => Some(1),
        }
    }

    /// Take a card away, and what was on it stays without it.
    pub fn remove(&mut self, side: usize, zone: Zone, at: usize) -> Placed {
        if zone == Zone::Battlefield {
            for other in self.sides.iter_mut().flat_map(|side| side.zone_mut(Zone::Battlefield)) {
                match &mut other.on {
                    Some((s, i)) if *s == side && *i > at => *i -= 1,
                    on if *on == Some((side, at)) => *on = None,
                    _ => {}
                }
            }
        }
        self.sides[side].zone_mut(zone).remove(at)
    }

    /// What to call the card that something is on, from the side of `from`.
    pub fn host_name(&self, from: usize, (side, at): (usize, usize)) -> String {
        let cards = self.sides[side].zone(Zone::Battlefield);
        let Some(host) = cards.get(at) else { return String::new() };
        let whose = if side == from { "" } else { "their " };
        let which = cards[..at].iter().filter(|one| one.name == host.name).count();
        let which = if which == 0 { String::new() } else { format!(" #{}", which + 1) };
        format!("{whose}{}{which}", host.name)
    }

    fn host(&self, from: usize, name: &str) -> Option<(usize, usize)> {
        (0..2).flat_map(|side| (0..self.sides[side].zone(Zone::Battlefield).len()).map(move |at| (side, at)))
            .find(|at| self.host_name(from, *at).eq_ignore_ascii_case(name))
    }

    /// "tapped, new, 2 +1/+1, on Goblin Guide".
    pub fn marks(&self, side: usize, card: &Placed) -> String {
        let flags = [("tapped", card.tapped), ("new", card.new)];
        let flags = flags.into_iter().filter(|(_, on)| *on).map(|(name, _)| name.to_string());
        let counters = card.counters.iter().map(|(kind, n)| format!("{n} {}", kind.label()));
        // Last: a name can have a comma in it.
        let on = card.on.map(|at| format!("on {}", self.host_name(side, at)));
        flags.chain(counters).chain(on).collect::<Vec<_>>().join(", ")
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        if !self.title.is_empty() {
            let _ = writeln!(out, "Puzzle: {}", self.title);
        }
        let _ = writeln!(out, "Goal: {}\nTurn: {}", self.goal.label(), if self.theirs { "Opponent's" } else { "Yours" });
        for (at, side) in self.sides.iter().enumerate() {
            let _ = write!(out, "\n{}: {} life", WHO[at], side.life);
            if side.poison > 0 {
                let _ = write!(out, ", {} poison", side.poison);
            }
            out.push('\n');
            for zone in Zone::ALL {
                let cards = side.zone(zone);
                if cards.is_empty() {
                    continue;
                }
                let _ = writeln!(out, "{}", zone.label());
                for same in cards.chunk_by(|a, b| a == b) {
                    let marks = self.marks(at, &same[0]);
                    let marks = if marks.is_empty() { marks } else { format!(" [{marks}]") };
                    let _ = writeln!(out, "{} {}{marks}", same.len(), same[0].name);
                }
            }
        }
        out
    }

    /// `Err`: which line can't be read, and why.
    pub fn read(text: &str) -> Result<Board, String> {
        let mut board = Board::default();
        let (mut side, mut zone) = (None, Zone::Battlefield);
        let mut on = Vec::new();
        let mut cards = 0;
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let odd = |why: &str| format!("\"{}\": {why}", line.chars().take(60).collect::<String>());
            if let Some((what, rest)) = line.split_once(':') {
                let (what, rest) = (what.trim(), rest.trim());
                let is = |word: &str| what.eq_ignore_ascii_case(word);
                let who = WHO.iter().position(|who| is(who));
                match () {
                    _ if is("puzzle") => board.title = rest.chars().filter(|c| !c.is_control()).take(LONGEST_TITLE).collect(),
                    _ if is("goal") => {
                        let goal = Goal::ALL.into_iter().find(|goal| goal.label().eq_ignore_ascii_case(rest));
                        board.goal = goal.ok_or_else(|| odd("there is no such goal"))?;
                    }
                    _ if is("turn") => board.theirs = rest.to_ascii_lowercase().starts_with("opponent"),
                    _ if who.is_some() => {
                        side = who;
                        zone = Zone::Battlefield;
                        for part in rest.split(',').map(str::trim) {
                            let (n, what) = part.split_once(' ').unwrap_or((part, "life"));
                            let n: i32 = n.parse().ok().filter(|n| (-MOST_LIFE..=MOST_LIFE).contains(n)).ok_or_else(|| odd("how much life?"))?;
                            let side = &mut board.sides[who.unwrap_or(0)];
                            match what.trim() {
                                "poison" => side.poison = n.max(0) as u32,
                                _ => side.life = n,
                            }
                        }
                    }
                    _ => {}
                }
                // "Circle of Protection: Red" is a card.
                if ["puzzle", "goal", "turn"].iter().any(|word| is(word)) || who.is_some() {
                    continue;
                }
            }
            if let Some(next) = Zone::ALL.into_iter().find(|zone| zone.label().eq_ignore_ascii_case(line)) {
                zone = next;
                continue;
            }
            let Some(side) = side else { return Err(odd("whose is it? Put \"You: 20 life\" or \"Opponent: 20 life\" before it")) };
            let (cut, marks) = match line.split_once('[') {
                Some((name, marks)) => (name.trim(), marks.trim_end_matches(']').trim()),
                None => (line, ""),
            };
            let (n, name) = decklist::split_count(cut);
            let card = decklist::find_card(name).ok_or_else(|| odd("there is no such card in the game"))?;
            let mut placed = Placed::new(card_def(card).name);
            let mut left = marks;
            while !left.is_empty() {
                let host = left.get(..3).is_some_and(|word| word.eq_ignore_ascii_case("on ")).then(|| left[3..].trim());
                let (mark, rest) = if host.is_some() { (left, "") } else { left.split_once(',').unwrap_or((left, "")) };
                let (mark, rest) = (mark.trim(), rest.trim());
                left = rest;
                if let Some(host) = host {
                    let at = board.sides[side].zone(zone).len();
                    on.extend((0..n as usize).map(|i| ((side, at + i), host.to_string(), odd("what it is on isn't there"))));
                } else if mark.eq_ignore_ascii_case("tapped") {
                    placed.tapped = true;
                } else if mark.eq_ignore_ascii_case("new") {
                    placed.new = true;
                } else {
                    let counter = mark.split_once(' ').and_then(|(n, kind)| {
                        let kind = COUNTERS.into_iter().find(|one| one.label().eq_ignore_ascii_case(kind.trim()))?;
                        Some((kind, n.parse::<u32>().ok()?.min(1000)))
                    });
                    let (kind, n) = counter.ok_or_else(|| odd(&format!("what is \"{mark}\"?")))?;
                    placed.set_count(kind, n);
                }
            }
            cards += n as usize;
            if cards > MOST_CARDS {
                return Err(format!("there are more than {MOST_CARDS} cards in it"));
            }
            board.sides[side].zone_mut(zone).extend(std::iter::repeat_n(placed, n as usize));
        }
        for ((side, at), host, why) in on {
            let host = board.host(side, &host).filter(|host| *host != (side, at)).ok_or(why)?;
            board.sides[side].zone_mut(Zone::Battlefield)[at].on = Some(host);
        }
        if board.is_empty() { Err("there are no cards in it".into()) } else { Ok(board) }
    }

    /// The game as it stands. It is the same each time, down to what will be drawn.
    /// `Err`: it can't be played, and why.
    pub fn deal(&self) -> Result<GameState, String> {
        let mut g = GameState::new(vec![Player::new(0, "P0"), Player::new(1, "P1")]);
        let find = |card: &Placed| decklist::find_card(&card.name).ok_or_else(|| format!("{} isn't in this version of the game", card.name));
        let mut ids = [Vec::new(), Vec::new()];
        for (seat, side) in self.sides.iter().enumerate() {
            if side.life <= 0 || side.poison >= 10 {
                return Err(format!("{} already lost", ["you have", "the opponent has"][seat]));
            }
            g.players[seat].life = side.life;
            g.players[seat].poison_counters = side.poison;
            // They are asked what there is to choose, as in any game.
            g.players[seat].wants_ui = true;
            for card in side.zone(Zone::Battlefield) {
                let def = card_def(find(card)?);
                if !def.is_permanent() {
                    return Err(format!("{} can't be on the battlefield", card.name));
                }
                let id = g.add_card_to_battlefield_with_counters(seat, def.clone());
                g.apply_as_enters_replacements(id);
                if let Some(here) = g.battlefield_find_mut(id) {
                    here.tapped = card.tapped;
                    here.summoning_sick = card.new;
                    for (kind, n) in &card.counters {
                        here.counters.insert(*kind, *n);
                    }
                }
                ids[seat].push(id);
            }
            for card in side.zone(Zone::Hand) {
                g.add_card_to_hand(seat, card_def(find(card)?).clone());
            }
            for card in side.zone(Zone::Graveyard) {
                g.add_card_to_graveyard(seat, card_def(find(card)?).clone());
            }
            for card in side.zone(Zone::Exile) {
                g.add_card_to_exile(seat, card_def(find(card)?).clone());
            }
            let mut library: Vec<CardFactory> = side.zone(Zone::Library).iter().map(find).collect::<Result<_, _>>()?;
            library.extend(self.filler(seat, LIBRARY.saturating_sub(library.len())));
            for card in library {
                g.add_card_to_library(seat, card_def(card).clone());
            }
            // A few cards were put on top for whoever plays to go by. A game that was
            // carried on from has its whole library here, which nobody had seen.
            let seen = side.zone(Zone::Library).len();
            for card in g.players[seat].library.iter_mut().skip(if seen <= STACKED { seen } else { 0 }) {
                card.known_to = 0;
            }
        }
        for (seat, side) in self.sides.iter().enumerate() {
            for (at, card) in side.zone(Zone::Battlefield).iter().enumerate() {
                let host: Option<CardId> = card.on.and_then(|(side, at)| ids[side].get(at).copied());
                if let (Some(host), Some(here)) = (host, g.battlefield_find_mut(ids[seat][at])) {
                    here.attached_to = Some(host);
                }
            }
        }
        g.active_player_idx = usize::from(self.theirs);
        g.priority.player_with_priority = usize::from(self.theirs);
        g.step = TurnStep::PreCombatMain;
        g.rng.reseed(1);
        Ok(g)
    }

    /// The rest of a library: more of what that side has, shuffled.
    fn filler(&self, seat: usize, many: usize) -> Vec<CardFactory> {
        let has = Zone::ALL.into_iter().filter(|zone| *zone != Zone::Library).flat_map(|zone| self.sides[seat].zone(zone));
        let mut has: Vec<CardFactory> = has.filter_map(|card| decklist::find_card(&card.name)).collect();
        // So that there are lands and spells, whatever it has.
        has.extend([crate::catalog::plains, crate::catalog::island, crate::catalog::swamp, crate::catalog::mountain, crate::catalog::forest].map(|land| land as CardFactory));
        let mut rng = rand::rngs::StdRng::seed_from_u64(seat as u64);
        let mut cards: Vec<CardFactory> = has.iter().copied().cycle().take(many.next_multiple_of(has.len())).collect();
        cards.shuffle(&mut rng);
        cards.truncate(many);
        cards
    }

    /// The table that `state` is, from the seat of `you`, against the one that is
    /// left of the others: and what couldn't be taken from it, by name.
    pub fn of(state: &GameState, you: usize) -> (Board, Vec<String>) {
        let mut left_out = Vec::new();
        let them = (0..state.players.len()).find(|seat| *seat != you && state.players[*seat].is_alive()).unwrap_or(usize::from(you == 0));
        let mut board = Board { theirs: state.active_player_idx != you, ..Default::default() };
        let mut placed: Vec<(CardId, Option<CardId>, (usize, usize))> = Vec::new();
        for (at, seat) in [you, them].into_iter().enumerate() {
            let player = &state.players[seat];
            (board.sides[at].life, board.sides[at].poison) = (player.life.max(1), player.poison_counters.min(9));
            for card in state.battlefield.iter().filter(|card| card.controller == seat) {
                let name = card.front_face.as_ref().map_or(card.definition.name, |front| front.name);
                if card.is_token || decklist::find_card(name).is_none() {
                    left_out.push(name.to_string());
                    continue;
                }
                let counters = COUNTERS.into_iter().filter_map(|kind| {
                    let n = card.counters.get(&kind).copied().unwrap_or(0);
                    (n > 0).then_some((kind, n))
                });
                let side = &mut board.sides[at];
                placed.push((card.id, card.attached_to, (at, side.zone(Zone::Battlefield).len())));
                side.zone_mut(Zone::Battlefield).push(Placed {
                    name: name.into(),
                    tapped: card.tapped,
                    new: card.summoning_sick && card.definition.is_creature(),
                    counters: counters.collect(),
                    on: None,
                });
            }
            let owned = state.exile.iter().filter(|card| card.owner == seat);
            let names = |cards: &mut dyn Iterator<Item = &crate::card::CardInstance>| -> Vec<Placed> {
                cards.map(|card| Placed::new(card.definition.name)).filter(|card| decklist::find_card(&card.name).is_some()).collect()
            };
            let zones = [
                (Zone::Hand, names(&mut player.hand.iter())),
                (Zone::Graveyard, names(&mut player.graveyard.iter())),
                (Zone::Exile, names(&mut owned.into_iter())),
                (Zone::Library, names(&mut player.library.iter())),
            ];
            for (zone, cards) in zones {
                *board.sides[at].zone_mut(zone) = cards;
            }
        }
        for (_, host, (side, at)) in &placed {
            let host = host.and_then(|host| placed.iter().find(|(id, ..)| *id == host));
            board.sides[*side].zone_mut(Zone::Battlefield)[*at].on = host.map(|(_, _, at)| *at);
        }
        // A board begins with nothing on the stack.
        left_out.extend(state.stack.iter().filter_map(|item| match item {
            StackItem::Spell { card, .. } => Some(card.definition.name.to_string()),
            _ => None,
        }));
        (board, left_out)
    }
}

const WHO: [&str; 2] = ["You", "Opponent"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GameAction;

    const LAST_POINT: &str = "Puzzle: The last point
Goal: Win this turn
Turn: Yours

You: 3 life
Battlefield
2 Mountain
1 Mountain [tapped]
1 Goblin Guide [new, 2 +1/+1]
1 Goblin Guide
1 Rancor [on Goblin Guide #2]
1 Krenko, Mob Boss
1 Bonesplitter [on Krenko, Mob Boss]
1 Jace Beleren [2 Loyalty]
Hand
1 Lightning Bolt
Library
1 Shock

Opponent: 7 life, 2 poison
Battlefield
1 Pacifism [on their Krenko, Mob Boss]
1 Circle of Protection: Red
";

    #[test]
    fn a_board_is_text_and_back_and_a_game() {
        let board = Board::read(LAST_POINT).unwrap();
        assert_eq!(board.text(), LAST_POINT);
        // As somebody types it.
        let typed = LAST_POINT.to_lowercase().replace("puzzle: the last point\n", "Puzzle: The last point\n\n");
        assert_eq!(Board::read(&typed).unwrap(), board);
        let g = board.deal().unwrap();
        let named = |name: &str| g.battlefield.iter().filter(|c| c.definition.name == name).collect::<Vec<_>>();
        let guides = named("Goblin Guide");
        assert_eq!((guides[0].power(), guides[0].summoning_sick, guides[1].summoning_sick), (4, true, false));
        assert_eq!(named("Rancor")[0].attached_to, Some(guides[1].id));
        let krenko = named("Krenko, Mob Boss")[0].id;
        assert_eq!(["Bonesplitter", "Pacifism"].map(|name| named(name)[0].attached_to), [Some(krenko); 2]);
        assert_eq!(named("Jace Beleren")[0].counters.get(&CounterType::Loyalty), Some(&2));
        assert_eq!((g.players[1].life, g.players[1].poison_counters, g.players[0].hand.len()), (7, 2, 1));
        assert_eq!((g.players[0].library.len(), g.players[0].library[0].definition.name), (LIBRARY, "Shock"));
        // The card put on top is known, and the ones that fill the library aren't.
        let known = |g: &GameState| g.players[0].library.iter().filter(|card| card.known_to != 0).count();
        assert_eq!(known(&g), 1);
        // The game sees it as we do, and it is ours again.
        let (again, left_out) = Board::of(&g, 0);
        assert!(left_out.is_empty());
        let mut same = Board { title: board.title.clone(), goal: board.goal, ..again };
        assert_eq!(same.sides[0].zone(Zone::Library).len(), LIBRARY);
        assert_eq!(known(&same.deal().unwrap()), 0, "a whole library is as unknown as it was");
        // A spell on its way isn't on a board, and that is said.
        let mut casting = g.clone();
        let bolt = casting.players[0].hand[0].id;
        let at = Some(crate::game::Target::Player(1));
        casting.perform_action(GameAction::CastSpell { card_id: bolt, target: at, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        assert_eq!(Board::of(&casting, 0).1, ["Lightning Bolt"]);
        same.sides[0].zone_mut(Zone::Library).truncate(1);
        same.sides[1].zone_mut(Zone::Library).clear();
        assert_eq!(same, board);
    }

    #[test]
    fn a_line_that_cannot_be_read_is_named() {
        for (text, why) in [
            ("1 Lightning Bolt", "whose is it?"),
            ("You: 20 life\nHand\n1 Lightning Blot", "there is no such card"),
            ("You: many life", "how much life?"),
            ("You: 20 life\n1 Rancor [on Grizzly Bears]", "what it is on isn't there"),
            ("You: 20 life\n1 Grizzly Bears [asleep]", "what is \"asleep\"?"),
            ("Goal: Have fun", "there is no such goal"),
            ("You: 20 life", "there are no cards in it"),
        ] {
            let said = Board::read(text).unwrap_err();
            assert!(said.contains(why), "{text}: {said}");
        }
        let board = |text: &str| Board::read(text).unwrap().deal().err().unwrap();
        assert_eq!(board("You: 0 life\n1 Forest"), "you have already lost");
        assert_eq!(board("You: 1 life\n1 Shock"), "Shock can't be on the battlefield");
    }

    /// What was on a card that goes is on nothing, and the rest stays where it is.
    #[test]
    fn a_card_is_taken_away() {
        let mut board = Board::read(LAST_POINT).unwrap();
        board.remove(0, Zone::Battlefield, 0);
        assert!(board.text().contains("1 Rancor [on Goblin Guide #2]"));
        let krenko = board.sides[0].zone(Zone::Battlefield).iter().position(|card| card.name.starts_with("Krenko")).unwrap();
        board.remove(0, Zone::Battlefield, krenko);
        assert!(board.text().contains("1 Bonesplitter\n") && board.text().contains("1 Pacifism\n"), "{}", board.text());
    }

    /// A board that was dealt chose for its players: the creature that Pestermite taps, and
    /// whether it does.
    #[test]
    fn its_players_are_asked() {
        let text = "You: 20 life\nBattlefield\n3 Island\nHand\n1 Pestermite\nOpponent: 20 life\nBattlefield\n2 Grizzly Bears";
        let mut g = Board::read(text).unwrap().deal().unwrap();
        g.players[0].smart_tap = true;
        let card_id = g.players[0].hand[0].id;
        g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        for _ in 0..4 {
            if g.pending_decision.is_none() {
                g.perform_action(GameAction::PassPriority).unwrap();
            }
        }
        assert_eq!(g.pending_decision.as_ref().map(|asked| asked.acting_player()), Some(0));
    }

    /// The opponent plays their turn from it, and ours begins with a card to draw.
    #[test]
    fn a_board_plays_on() {
        let board = Board::read("Turn: Opponent's\nGoal: Survive the opponent's turn\nYou: 5 life\n1 Forest\nOpponent: 5 life\n1 Island").unwrap();
        assert_eq!((board.theirs, board.horizon()), (true, Some(0)));
        let mut g = board.deal().unwrap();
        for _ in 0..60 {
            if g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain {
                break;
            }
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!((g.players[0].hand.len(), g.is_game_over()), (1, false));
    }
}
