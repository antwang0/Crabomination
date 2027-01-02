//! Puzzles without end: boards that the computer sets up, each to be won this turn and
//! each with a way to do it.
//!
//! A board is some creatures, a few tricks and too little mana on one side, and some
//! creatures to block with on the other, whose player has nothing else. [`Maker`] raises
//! their life until the obvious turn no longer wins, and keeps the board if another turn
//! still does, whatever they block with ([`Table::wins`] tries it all in the game itself).
//! Then it raises their life for as long as that is so.
//!
//! A puzzle has a number, and the same number is the same board for everyone: what is
//! tried is counted, and never timed. The first few hundred of each level come with the
//! game ([`listed`], written by `bot_puzzles --endless`), since a hard one takes a while;
//! the ones after them are made when they are wanted.
//!
//! The one who blocks is no bot that may block badly ([`Defender`]): it looks for a block
//! after which there is no way left, so that a win is a right answer.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{RngExt, SeedableRng};

use crate::board::{Board, Goal, Placed, Zone};
use crate::card::{CardId, CardInstance};
use crate::decision::{Decision, DecisionAnswer};
use crate::fxhash::FxHasher;
use crate::game::{GameAction, GameState, Target, TurnStep};

use super::bot::{Bot, EvalWeights, HeuristicBot, RF_TAP_PLAN, seat_fixes};
use super::decision_menu::{self, Keying, Kind, Menu};
use super::hint;
use super::say::{say, several};

/// Who is to win, and who blocks.
const US: usize = 0;
const THEM: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, serde::Serialize, serde::Deserialize)]
pub enum Level {
    #[default]
    Easy,
    Medium,
    Hard,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Easy, Level::Medium, Level::Hard];

    pub fn label(self) -> &'static str {
        match self {
            Level::Easy => "Easy",
            Level::Medium => "Medium",
            Level::Hard => "Hard",
        }
    }

    /// The turns that are too obvious: if one of them wins, it is no puzzle.
    fn obvious(self) -> &'static [Turns] {
        match self {
            Level::Easy => &[Turns::STRAIGHT, Turns::BURN],
            Level::Medium => &[Turns::STRAIGHT, Turns::BURN, Turns::TRICKS_LAST],
            Level::Hard => &[Turns::STRAIGHT, Turns::BURN, Turns::TRICKS_LAST, Turns::TRICKS_FIRST],
        }
    }

    /// How many things it takes at least, the attack one of them.
    fn plays(self) -> u32 {
        match self {
            Level::Easy => 2,
            Level::Medium => 3,
            Level::Hard => 4,
        }
    }

    /// Our creatures, our cards in hand, their creatures.
    fn sizes(self) -> [std::ops::RangeInclusive<usize>; 3] {
        match self {
            Level::Easy => [1..=2, 2..=2, 1..=2],
            Level::Medium => [2..=3, 2..=3, 1..=3],
            Level::Hard => [2..=3, 3..=4, 2..=3],
        }
    }
}

/// What may be done in a turn: all there is, or only what comes to mind first. What the
/// creatures themselves can do always may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Turns {
    attack: Attack,
    /// The cards in hand before the attack, and from the blocks on.
    first: bool,
    last: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attack {
    No,
    WithAll,
    WithSome,
}

impl Turns {
    const ALL: Turns = Turns { attack: Attack::WithSome, first: true, last: true };
    const BURN: Turns = Turns { attack: Attack::No, first: true, last: true };
    const STRAIGHT: Turns = Turns { attack: Attack::WithAll, first: false, last: false };
    const TRICKS_LAST: Turns = Turns { last: true, ..Self::STRAIGHT };
    const TRICKS_FIRST: Turns = Turns { first: true, ..Self::STRAIGHT };
}

// ── Every way to play the turn ───────────────────────────────────────────────

/// Everything that is played in search of a way to win.
pub struct Table {
    weights: EvalWeights,
    turns: Turns,
    /// The places that were seen, and whether they are won.
    known: HashMap<u64, bool>,
    /// How many things there are still to do in those that are, at least.
    plays: HashMap<u64, u32>,
    /// What settled it last, for us and for them: it may well again.
    settled: [Vec<GameAction>; 2],
    /// As many things as may yet be tried. With none left nothing more is found.
    left: u32,
}

impl Table {
    fn new(turns: Turns, most: u32) -> Table {
        let settled = [Vec::new(), Vec::new()];
        Table { weights: EvalWeights::default(), turns, known: HashMap::new(), plays: HashMap::new(), settled, left: most }
    }

    /// Whether we win this turn from `g`, whatever they do.
    fn wins(&mut self, mut g: GameState) -> bool {
        go_on(&mut g);
        if let Some(over) = over(&g) {
            return over;
        }
        let key = place(&g);
        if let Some(known) = self.known.get(&key) {
            return *known;
        }
        let Some(menu) = self.choices(&g) else { return false };
        let who = acting(&g);
        let mut settles = None;
        for action in menu.moves {
            let Some(next) = self.try_out(&g, &action) else { continue };
            if self.wins(next) == (who == US) {
                settles = Some(action);
                break;
            }
        }
        // For them all of it has to have been seen.
        let won = if who == US { settles.is_some() } else { settles.is_none() && !menu.truncated && self.left > 0 };
        if let Some(action) = settles {
            let settled = &mut self.settled[who];
            settled.retain(|one| *one != action);
            settled.truncate(15);
            settled.insert(0, action);
        }
        if self.left > 0 || won {
            self.known.insert(key, won);
        }
        won
    }

    /// `g` after `action`; `None` if it can't be done, or there was enough of it.
    fn try_out(&mut self, g: &GameState, action: &GameAction) -> Option<GameState> {
        self.left = self.left.checked_sub(1)?;
        let mut next = g.clone();
        next.perform_action(action.clone()).ok()?;
        Some(next)
    }

    /// What whoever is to act can do, what is likely to settle it first.
    fn choices(&self, g: &GameState) -> Option<Menu> {
        let who = acting(g);
        let free = who == US && g.pending_decision.is_none() && !g.attack_owed_by(US);
        let cards = !free || if g.step == TurnStep::PreCombatMain { self.turns.first } else { self.turns.last };
        let keying = Keying { structural: true, state: true, side: true };
        let mut menu = decision_menu::menu_with(g, who, &self.weights, keying)?;
        match menu.kind {
            Kind::Attack => {
                menu.moves.retain(|a| !matches!(a, GameAction::PassPriority));
                let many = |a: &GameAction| if let GameAction::DeclareAttackers(with) = a { with.len() } else { 0 };
                menu.moves.sort_by_key(|a| std::cmp::Reverse(many(a)));
                match self.turns.attack {
                    Attack::No => menu.moves = vec![GameAction::DeclareAttackers(Vec::new())],
                    Attack::WithAll => menu.moves.truncate(1),
                    Attack::WithSome => {}
                }
            }
            // To pass is to block with nothing.
            Kind::Block => menu.moves.retain(|a| !matches!(a, GameAction::PassPriority)),
            Kind::Priority => menu.moves.retain(|a| (cards || !is_from_hand(g, a)) && is_sense(g, a)),
            Kind::Prompt(_) => {}
        }
        let settled = &self.settled[who];
        menu.moves.sort_by_key(|a| settled.iter().position(|one| one == a).unwrap_or(settled.len()));
        Some(menu)
    }

    /// How many things we still have to do in `g`, which is won, when we do as few as we
    /// can and they make us do as many as they can.
    fn plays(&mut self, mut g: GameState) -> u32 {
        go_on(&mut g);
        if over(&g).is_some() {
            return 0;
        }
        let key = place(&g);
        if let Some(known) = self.plays.get(&key) {
            return *known;
        }
        let all = self.won_by(&g).into_iter().map(|(_, plays)| plays);
        let plays = if acting(&g) == US { all.min() } else { all.max() }.unwrap_or(0);
        self.plays.insert(key, plays);
        plays
    }

    /// The moves in `g` after which it is won, and how many things there are to do then.
    fn won_by(&mut self, g: &GameState) -> Vec<(GameAction, u32)> {
        let mut won = Vec::new();
        let asked = g.pending_decision.is_some() || acting(g) == THEM;
        for action in self.choices(g).map(|menu| menu.moves).unwrap_or_default() {
            let Some(next) = self.try_out(g, &action) else { continue };
            if self.wins(next.clone()) {
                let plays = self.plays(next) + u32::from(!asked && !is_nothing(&action));
                won.push((action, plays));
            }
        }
        won
    }

    /// The block to make in `g`: one that we don't win after, or the one after which there
    /// is the most left to do for it.
    fn block(&mut self, g: &GameState) -> Option<GameAction> {
        let blocks = self.choices(g)?.moves;
        for action in &blocks {
            if self.try_out(g, action).is_some_and(|next| !self.wins(next)) {
                return Some(action.clone());
            }
        }
        self.left = self.left.max(MOST);
        self.won_by(g).into_iter().rev().max_by_key(|(_, plays)| *plays).map(|(action, _)| action)
    }

    /// What is done from `g` to the win, in words.
    fn way(&mut self, mut g: GameState) -> Vec<String> {
        g.players[THEM].name = "them".into();
        self.line(g).iter().filter(|(_, action)| !is_left_as_it_is(action)).map(|(g, action)| told(g, action)).collect()
    }

    /// What is done from `g` to the win, theirs too, each with the game it is done in.
    fn line(&mut self, mut g: GameState) -> Vec<(GameState, GameAction)> {
        let mut line = Vec::new();
        loop {
            go_on(&mut g);
            if over(&g).is_some() || line.len() > 60 {
                return line;
            }
            let moves = self.won_by(&g);
            let next = if acting(&g) == US {
                moves.into_iter().min_by_key(|(_, plays)| *plays)
            } else {
                moves.into_iter().rev().max_by_key(|(_, plays)| *plays)
            };
            let Some((action, _)) = next else { return line };
            let before = g.clone();
            if g.perform_action(action.clone()).is_err() {
                return line;
            }
            if !matches!(action, GameAction::PassPriority) {
                line.push((before, action));
            }
        }
    }
}

/// Whether the turn is over, and then whether it was won.
fn over(g: &GameState) -> Option<bool> {
    (g.is_game_over() || g.active_player_idx != US).then(|| g.game_over == Some(Some(US)))
}

fn is_nothing(action: &GameAction) -> bool {
    matches!(action, GameAction::PassPriority) || matches!(action, GameAction::DeclareAttackers(with) if with.is_empty())
}

/// An answer that changes nothing: the order things are in anyway, and what comes next from
/// a library that isn't drawn from.
fn is_left_as_it_is(action: &GameAction) -> bool {
    let GameAction::SubmitDecision(answer) = action else { return false };
    match answer {
        DecisionAnswer::DamageOrder(order) | DecisionAnswer::TriggerOrder(order) => order.is_empty(),
        DecisionAnswer::CombatDamageAssignment(parts) => parts.is_empty(),
        DecisionAnswer::ScryOrder { .. } => true,
        _ => false,
    }
}

fn is_from_hand(g: &GameState, action: &GameAction) -> bool {
    hint::action_card(action).is_some_and(|id| g.players[US].hand.iter().any(|card| card.id == id))
}

/// Whether `action` could be of use. What is left out may be a way all the same: then there
/// is one more than we know of.
fn is_sense(g: &GameState, action: &GameAction) -> bool {
    let at = |target: &Option<Target>, ours: bool| match target {
        Some(Target::Player(who)) => (*who == US) == ours,
        Some(Target::Permanent(id)) => g.battlefield_find(*id).is_none_or(|card| (card.controller == US) == ours),
        None => true,
    };
    match action {
        // Nothing is a target of the same spell twice.
        GameAction::CastSpell { target: Some(one), additional_targets, .. } if additional_targets.contains(one) => false,
        GameAction::CastSpell { card_id, target, .. } => {
            let name = g.players[US].hand.iter().find(|c| c.id == *card_id).map(|c| c.definition.name);
            match TRICKS.iter().find(|(_, _, one)| Some(*one) == name) {
                Some((_, whose, _)) => at(target, *whose == '+'),
                None => true,
            }
        }
        GameAction::ActivateAbility { target: Some(Target::Player(who)), .. } => *who != US,
        // That is for another turn.
        GameAction::Cycle { .. } | GameAction::Landcycle { .. } | GameAction::CastFaceDown { .. } => false,
        GameAction::Suspend { .. } | GameAction::Foretell { .. } | GameAction::Plot { .. } => false,
        _ => true,
    }
}

fn acting(g: &GameState) -> usize {
    match &g.pending_decision {
        Some(pending) => pending.acting_player(),
        None if g.block_declaration_due(THEM) => THEM,
        None => g.player_with_priority(),
    }
}

/// Whether somebody has something to decide in `g` that matters to who wins.
fn is_a_stop(g: &GameState) -> bool {
    if g.pending_decision.is_some() || g.attack_owed_by(US) || g.block_declaration_due(THEM) {
        return true;
    }
    let time = match g.step {
        TurnStep::PreCombatMain | TurnStep::PostCombatMain => true,
        TurnStep::DeclareBlockers => !g.attacking().is_empty(),
        _ => false,
    };
    time && g.stack.is_empty() && g.player_with_priority() == US && g.priority.consecutive_passes == 0
}

/// On to where there is something to decide, or the turn is over.
fn go_on(g: &mut GameState) {
    for _ in 0..200 {
        if g.is_game_over() || g.active_player_idx != US || is_a_stop(g) || g.perform_action(GameAction::PassPriority).is_err() {
            return;
        }
    }
}

/// All of `g` that can matter for the rest of the turn.
fn place(g: &GameState) -> u64 {
    let mut h = FxHasher::default();
    (g.step, g.players[THEM].life, g.players[THEM].poison_counters, g.players[US].life).hash(&mut h);
    (format!("{:?}", g.players[US].mana_pool), g.additional_combat_phases).hash(&mut h);
    if let Some(asked) = &g.pending_decision {
        // In the middle of something, and what is left of it matters: two triggers ask the
        // same question, and the first was answered or not.
        format!("{asked:?} {:?}", g.stack).hash(&mut h);
    }
    let mut hand: Vec<CardId> = g.players[US].hand.iter().map(|c| c.id).collect();
    hand.sort_unstable();
    hand.hash(&mut h);
    for p in &g.players {
        let mut gone: Vec<CardId> = p.graveyard.iter().map(|c| c.id).collect();
        gone.sort_unstable();
        gone.hash(&mut h);
    }
    for card in g.battlefield.iter() {
        (card.id, card.controller, card.tapped, card.damage, card.summoning_sick, card.attached_to).hash(&mut h);
        // The same ones, whatever order they came in.
        card.counters.iter().map(|one| hash_of(&one)).fold(0u64, u64::wrapping_add).hash(&mut h);
        if let Some(now) = g.computed_permanent(card.id) {
            (now.power, now.toughness).hash(&mut h);
            now.keywords().iter().map(hash_of).fold(0u64, u64::wrapping_add).hash(&mut h);
        }
    }
    for attack in g.attacking() {
        attack.attacker.hash(&mut h);
    }
    format!("{:?} {}", g.block_map, g.blockers_declared()).hash(&mut h);
    h.finish()
}

fn hash_of<T: Hash + ?Sized>(one: &T) -> u64 {
    let mut h = FxHasher::default();
    one.hash(&mut h);
    h.finish()
}

// ── Setting one up ───────────────────────────────────────────────────────────

/// A board to win on, and a way to.
#[derive(Debug, Clone)]
pub struct Puzzle {
    pub level: Level,
    pub number: u32,
    pub board: Board,
    /// One way to win against the best block, a line for each thing that is done.
    pub way: Vec<String>,
}

impl Puzzle {
    pub fn title(level: Level, number: u32) -> String {
        format!("{} {number}", level.label())
    }
}

/// The boards that come with the game, a line each ([`short`]), by level.
const LISTED: [&str; 3] = [
    include_str!("endless/easy.txt"),
    include_str!("endless/medium.txt"),
    include_str!("endless/hard.txt"),
];

/// How many of them there are of a level: the numbers from 1 on.
pub fn listed(level: Level) -> u32 {
    LISTED[level as usize].lines().count() as u32
}

/// Puzzle `number` of `level`, if it came with the game.
pub fn from_list(level: Level, number: u32) -> Option<Board> {
    let line = LISTED[level as usize].lines().nth(number.checked_sub(1)? as usize)?;
    Some(Board { title: Puzzle::title(level, number), ..from_short(line)? })
}

/// A board in a line: each side's life, and what it has; and our hand.
pub fn short(board: &Board) -> String {
    let names = |who: usize, zone: Zone| {
        let mut names: Vec<(&str, usize)> = Vec::new();
        for card in board.sides[who].zone(zone) {
            match names.iter_mut().find(|(name, _)| *name == card.name) {
                Some((_, many)) => *many += 1,
                None => names.push((&card.name, 1)),
            }
        }
        names.iter().map(|(name, many)| if *many > 1 { format!("{many} {name}") } else { name.to_string() }).collect::<Vec<_>>().join("; ")
    };
    let life = |who: usize| board.sides[who].life;
    let (ours, hand, theirs) = (names(US, Zone::Battlefield), names(US, Zone::Hand), names(THEM, Zone::Battlefield));
    format!("{} | {ours} | {hand} | {} | {theirs}", life(US), life(THEM))
}

fn from_short(line: &str) -> Option<Board> {
    let [life, ours, hand, their_life, theirs] = line.split(" | ").collect::<Vec<_>>().try_into().ok()?;
    let mut board = Board { goal: Goal::WinNow, ..Board::default() };
    (board.sides[US].life, board.sides[THEM].life) = (life.parse().ok()?, their_life.parse().ok()?);
    for (who, zone, names) in [(US, Zone::Battlefield, ours), (US, Zone::Hand, hand), (THEM, Zone::Battlefield, theirs)] {
        for one in names.split("; ") {
            let many = one.split_once(' ').and_then(|(many, name)| Some((many.parse::<usize>().ok()?, name)));
            let (many, name) = many.unwrap_or((1, one));
            board.sides[who].zone_mut(zone).extend((0..many).map(|_| Placed::new(name)));
        }
    }
    Some(board)
}

/// As many things are tried for a board before it is given up, and for a turn that is
/// too obvious.
const MOST: u32 = 6_000;
/// As many as [`Defender`] may take for one decision.
const MOST_IN_A_GAME: u32 = 60_000;

/// What keeps `board` from being a puzzle of `level`, if anything does. The lists are
/// checked by it (`bot_puzzles --endless hard --check`).
pub fn flaw(level: Level, board: &Board) -> Option<String> {
    let Some(g) = deal(board) else { return Some("it can't be dealt".into()) };
    let mut table = Table::new(Turns::ALL, MOST_IN_A_GAME);
    if !table.wins(g.clone()) {
        return Some("no way was found".into());
    }
    let plays = table.plays(g.clone());
    if plays < level.plays() {
        return Some(format!("it takes only {plays}"));
    }
    let too_easy = level.obvious().iter().find(|turns| Table::new(**turns, MOST).wins(g.clone()))?;
    Some(format!("{too_easy:?} wins"))
}

/// Sets up boards until one of them is a puzzle.
pub struct Maker {
    level: Level,
    number: u32,
    /// How many boards were set up, and how many things were tried on them.
    pub tried: u32,
    pub spent: u64,
}

impl Maker {
    pub fn new(level: Level, number: u32) -> Maker {
        Maker { level, number, tried: 0, spent: 0 }
    }

    /// One more board: the puzzle, if it is one.
    pub fn step(&mut self) -> Option<Puzzle> {
        self.tried += 1;
        self.attempt(self.tried)
    }

    /// The board that is set up as number `at`, if it is a puzzle.
    fn attempt(&mut self, at: u32) -> Option<Puzzle> {
        let seed = hash_of(&(self.number, self.level as u32, at));
        // In the order it has when it is read from a list: there can be less to find in another.
        let mut board = from_short(&short(&self.board(&mut StdRng::seed_from_u64(seed))))?;
        board.sides[THEM].life = self.life_to_win_at(&board)?;
        board.title = Puzzle::title(self.level, self.number);
        let g = deal(&board)?;
        let mut table = Table::new(Turns::ALL, MOST_IN_A_GAME);
        let plays = if table.wins(g.clone()) { table.plays(g.clone()) } else { 0 };
        let way = if plays < self.level.plays() { Vec::new() } else { table.way(g) };
        self.spent += u64::from(MOST_IN_A_GAME - table.left);
        if way.is_empty() || table.left == 0 {
            return None;
        }
        Some(Puzzle { level: self.level, number: self.number, board, way })
    }

    /// The most life they can have for us to win, if an obvious turn doesn't do it there.
    fn life_to_win_at(&mut self, board: &Board) -> Option<i32> {
        let mut g = deal(board)?;
        let mut wins = |turns: Turns, life: i32, most: u32| {
            g.players[THEM].life = life;
            let mut table = Table::new(turns, most);
            let won = table.wins(g.clone());
            self.spent += u64::from(most - table.left);
            (won, table.left > 0)
        };
        let mut life = 1;
        for turns in self.level.obvious() {
            loop {
                match wins(*turns, life, MOST) {
                    (true, _) if life < 40 => life += 1,
                    (false, true) => break,
                    // It may be as easy as that, for all we know.
                    _ => return None,
                }
            }
        }
        let mut most = None;
        while wins(Turns::ALL, life, MOST).0 {
            most = Some(life);
            life += 1;
        }
        most
    }

    fn board(&self, rng: &mut StdRng) -> Board {
        let [ours, hand, theirs] = self.level.sizes().map(|many| rng.random_range(many));
        let colors = *PAIRS.choose(rng).expect("there are some");
        let fighters: Vec<&str> = FIGHTERS.iter().filter(|(color, _)| colors.contains(*color)).map(|(_, name)| *name).collect();
        let mut board = Board { goal: Goal::WinNow, ..Board::default() };
        board.sides[US].life = rng.random_range(1..=6);
        for name in fighters.sample(rng, ours) {
            board.sides[US].zone_mut(Zone::Battlefield).push(Placed::new(*name));
        }
        if self.level != Level::Easy && rng.random_bool(0.25) {
            let gear = *GEAR.choose(rng).expect("there is some");
            board.sides[US].zone_mut(Zone::Battlefield).push(Placed::new(gear));
        }
        let mut cards: Vec<_> = TRICKS.iter().filter(|(color, ..)| colors.contains(*color)).collect();
        cards.shuffle(rng);
        cards.truncate(hand);
        for (.., name) in &cards {
            board.sides[US].zone_mut(Zone::Hand).push(Placed::new(*name));
        }
        // Mana for some of it, and not for all.
        let costs: Vec<u32> = cards.iter().map(|(.., name)| mana_value(name)).collect();
        let (all, dearest) = (costs.iter().sum::<u32>(), costs.iter().copied().max().unwrap_or(0));
        let most = all.max(dearest + 1);
        let lands = rng.random_range(dearest.max(1)..=most.min(6).max(dearest.max(1)));
        let mut needs: Vec<char> = cards.iter().map(|(color, ..)| *color).collect();
        needs.sort_unstable();
        needs.dedup();
        for at in 0..lands as usize {
            let color = match needs.get(at) {
                Some(color) => *color,
                None => colors.chars().nth(rng.random_range(0..colors.len())).unwrap_or('R'),
            };
            board.sides[US].zone_mut(Zone::Battlefield).push(Placed::new(land(color)));
        }
        for name in WALLS.sample(rng, theirs) {
            board.sides[THEM].zone_mut(Zone::Battlefield).push(Placed::new(*name));
        }
        board
    }
}

/// Puzzle `number` of `level`, with `threads` at it. `None` if it isn't wanted any more.
pub fn make(level: Level, number: u32, threads: usize, stop: &AtomicBool) -> Option<Puzzle> {
    let next = AtomicU32::new(1);
    // The first board that is a puzzle, whoever finds it: as if they were tried in turn.
    let found: Mutex<Option<(u32, Puzzle)>> = Mutex::new(None);
    let first = || found.lock().unwrap().as_ref().map_or(u32::MAX, |(at, _)| *at);
    let work = || {
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            if stop.load(Ordering::Relaxed) || at > first() {
                return;
            }
            if let Some(puzzle) = Maker::new(level, number).attempt(at) {
                let mut found = found.lock().unwrap();
                if found.as_ref().is_none_or(|(other, _)| at < *other) {
                    *found = Some((at, puzzle));
                }
                return;
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let thread = std::thread::Builder::new().name("puzzles".into()).stack_size(super::ENGINE_STACK_BYTES);
            let _ = thread.spawn_scoped(scope, work);
        }
    });
    found.into_inner().unwrap().map(|(_, puzzle)| puzzle)
}

/// The game of `board` as it is gone through.
fn deal(board: &Board) -> Option<GameState> {
    board.deal().ok().map(to_search)
}

/// `g` with our lands tapped for us: those that the next card doesn't need, whatever order
/// they lie in.
fn to_search(mut g: GameState) -> GameState {
    let us = &mut g.players[US];
    (us.manual_mana, us.smart_tap, us.rating_fixes) = (false, true, seat_fixes(RF_TAP_PLAN));
    g
}

fn told(g: &GameState, action: &GameAction) -> String {
    let who = acting(g);
    let mut said = say(g, US, action);
    if let (Some(asked), Some(whom)) = (&g.pending_decision, said.strip_prefix("choose "))
        && let Decision::ChooseTarget { source_name, .. } = &asked.decision
    {
        said = format!("aim {source_name} at {whom}");
    }
    said.push_str(&paid_with(g, action).unwrap_or_default());
    // Too early, it may not be enough: what is sacrificed has dealt its damage then.
    let when = match g.step {
        TurnStep::FirstStrikeDamage => "after first-strike damage, ",
        TurnStep::CombatDamage | TurnStep::EndCombat | TurnStep::PostCombatMain | TurnStep::End => "after combat damage, ",
        _ => "",
    };
    match action {
        // One of its choices, just after it.
        GameAction::SubmitDecision(_) if who == US => said,
        _ if who == US => format!("{when}{said}"),
        GameAction::DeclareBlockers(with) if with.is_empty() => "they don't block".into(),
        _ => format!("they {said}"),
    }
}

/// ", sacrificing Goblin Piker": the cards of ours that `action` costs besides the one it is.
fn paid_with(g: &GameState, action: &GameAction) -> Option<String> {
    let it = hint::action_card(action)?;
    let mut after = g.clone();
    after.perform_action(action.clone()).ok()?;
    let gone = |cards: &mut dyn Iterator<Item = &CardInstance>| {
        let gone = |card: &&CardInstance| card.id != it && after.players[US].graveyard.iter().any(|one| one.id == card.id);
        several(&cards.filter(gone).map(|card| card.definition.name.to_string()).collect::<Vec<_>>())
    };
    let sacrificed = gone(&mut g.battlefield.iter().filter(|card| card.controller == US));
    let discarded = gone(&mut g.players[US].hand.iter());
    let each = [("sacrificing", sacrificed), ("discarding", discarded)];
    Some(each.iter().filter(|(_, what)| !what.is_empty()).map(|(how, what)| format!(", {how} {what}")).collect())
}

fn mana_value(name: &str) -> u32 {
    crate::decklist::find_card(name).map_or(0, |make| crate::cube::card_def(make).cost.cmc())
}

fn land(color: char) -> &'static str {
    match color {
        'W' => "Plains",
        'U' => "Island",
        'B' => "Swamp",
        'G' => "Forest",
        _ => "Mountain",
    }
}

const PAIRS: &[&str] = &["RG", "RG", "RW", "RW", "UR", "UR", "BR", "BR", "GW", "GU", "WU", "BG", "WB", "UB"];

/// Creatures to win with, by color.
const FIGHTERS: &[(char, &str)] = &[
    ('R', "Monastery Swiftspear"),
    ('R', "Kiln Fiend"),
    ('R', "Goblin Piker"),
    ('R', "Hill Giant"),
    ('R', "Ember Hauler"),
    ('R', "Mogg Fanatic"),
    ('R', "Goblin Fireslinger"),
    ('R', "Goblin Chieftain"),
    ('R', "Borderland Marauder"),
    ('R', "Dragon Hatchling"),
    ('R', "Furnace Whelp"),
    ('R', "Spikeshot Goblin"),
    ('G', "Charging Badger"),
    ('G', "Garruk's Companion"),
    ('G', "Grizzly Bears"),
    ('G', "Centaur Courser"),
    ('G', "Basking Rootwalla"),
    ('G', "Silhana Ledgewalker"),
    ('W', "Fencing Ace"),
    ('W', "Suntail Hawk"),
    ('W', "Elite Vanguard"),
    ('W', "White Knight"),
    ('W', "Goldmeadow Harrier"),
    ('W', "Leonin Skyhunter"),
    ('W', "Fabled Hero"),
    ('W', "Wingsteed Rider"),
    ('U', "Wind Drake"),
    ('U', "Phantom Warrior"),
    ('U', "Prodigal Sorcerer"),
    ('B', "Nantuko Husk"),
    ('B', "Vampire Aristocrat"),
    ('B', "Pulse Tracker"),
    ('B', "Blood Artist"),
    ('B', "Carrion Feeder"),
    ('R', "Raging Goblin"),
    ('R', "Soulbright Flamekin"),
    ('R', "Akroan Crusader"),
    ('R', "Satyr Hoplite"),
    ('G', "Young Wolf"),
    ('G', "Strangleroot Geist"),
    ('G', "Wild Mongrel"),
    ('G', "Llanowar Elves"),
    ('W', "Accorder Paladin"),
    ('W', "Seeker of the Way"),
    ('U', "Triton Shorestalker"),
    ('U', "Invisible Stalker"),
    ('U', "Aquamoeba"),
    ('B', "Bloodthrone Vampire"),
    ('B', "Zulaport Cutthroat"),
    ('B', "Tormented Soul"),
];

/// Things to give them.
const GEAR: &[&str] = &["Bonesplitter", "Vulshok Morningstar", "Loxodon Warhammer", "Swiftfoot Boots"];

/// Cards to win with, by color: `+` for a creature of ours, `-` for theirs or for them.
const TRICKS: &[(char, char, &str)] = &[
    ('R', '-', "Lightning Bolt"),
    ('R', '-', "Shock"),
    ('R', '-', "Lightning Strike"),
    ('R', '-', "Lava Spike"),
    ('R', '-', "Fling"),
    ('R', '+', "Brute Strength"),
    ('R', '+', "Brute Force"),
    ('R', '+', "Assault Strobe"),
    ('R', '+', "Temur Battle Rage"),
    ('R', '+', "Reckless Charge"),
    ('R', '-', "Act of Treason"),
    ('R', '-', "Falter"),
    ('R', '+', "Thud"),
    ('R', '+', "Trumpet Blast"),
    ('R', '+', "Madcap Skills"),
    ('R', '-', "Collateral Damage"),
    ('G', '+', "Giant Growth"),
    ('G', '+', "Berserk"),
    ('G', '+', "Rancor"),
    ('G', '+', "Prey Upon"),
    ('G', '+', "Rabid Bite"),
    ('G', '+', "Predator's Strike"),
    ('G', '+', "Larger Than Life"),
    ('G', '+', "Ranger's Guile"),
    ('G', '+', "Might of Old Krosa"),
    ('W', '+', "Rally the Peasants"),
    ('W', '+', "Mighty Leap"),
    ('W', '+', "Inspired Charge"),
    ('W', '-', "Swords to Plowshares"),
    ('U', '+', "Jump"),
    ('U', '-', "Unsummon"),
    ('U', '-', "Vapor Snag"),
    ('U', '+', "Artful Dodge"),
    ('U', '-', "Frost Breath"),
    ('B', '-', "Bone Splinters"),
    ('B', '-', "Tragic Slip"),
    ('B', '-', "Disfigure"),
    ('B', '-', "Doom Blade"),
    ('B', '-', "Bump in the Night"),
    ('R', '-', "Burst Lightning"),
    ('R', '-', "Fireblast"),
    ('R', '-', "Brimstone Volley"),
    ('R', '-', "Flame Slash"),
    ('R', '+', "Soul's Fire"),
    ('R', '+', "Infuriate"),
    ('R', '+', "Uncaged Fury"),
    ('G', '+', "Invigorate"),
    ('G', '+', "Groundswell"),
    ('G', '+', "Mutagenic Growth"),
    ('G', '+', "Vines of Vastwood"),
    ('G', '+', "Savage Swipe"),
    ('W', '+', "Gods Willing"),
    ('W', '+', "Holy Strength"),
    ('U', '+', "Distortion Strike"),
    ('U', '-', "Dream's Grip"),
    ('B', '+', "Unholy Strength"),
    ('B', '+', "Rite of Consumption"),
];

/// Creatures to block with, which do nothing that their player would have to choose.
const WALLS: &[&str] = &[
    "Grizzly Bears",
    "Silvercoat Lion",
    "Hill Giant",
    "Giant Spider",
    "Wind Drake",
    "Typhoid Rats",
    "White Knight",
    "Black Knight",
    "Wall of Stone",
    "Wall of Air",
    "Craw Wurm",
    "Fortress Crab",
    "Youthful Knight",
    "Canopy Spider",
    "Centaur Courser",
    "Serra Angel",
    "Fog Bank",
    "Coral Merfolk",
    "Air Elemental",
];

// ── The one who blocks ───────────────────────────────────────────────────────

/// Plays their side: it blocks so that there is no way left to win, if that can be, and
/// does nothing else.
#[derive(Default)]
pub struct Defender {
    /// For what comes up that no puzzle has.
    other: HeuristicBot,
    blocked: bool,
}

impl Bot for Defender {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        if state.active_player_idx == seat || state.pending_decision.is_some() || seat != THEM {
            return self.other.next_action(state, seat);
        }
        if state.block_declaration_due(seat) && !self.blocked {
            self.blocked = true;
            let mut table = Table::new(Turns::ALL, MOST_IN_A_GAME);
            let block = table.block(&to_search(state.clone())).filter(|block| state.would_accept(block.clone()));
            return Some(block.unwrap_or(GameAction::DeclareBlockers(Vec::new())));
        }
        self.blocked &= state.step == TurnStep::DeclareBlockers;
        (state.player_with_priority() == seat).then_some(GameAction::PassPriority)
    }

    fn rewound(&mut self) {
        self.blocked = false;
        self.other.rewound();
    }

    fn plays_to_win(&self) -> bool {
        false
    }
}

/// How to go on from `state`, in the middle of it, to win this turn. `None`: there is no
/// way any more, or none that was found.
pub fn way_from(state: &GameState) -> Option<Vec<String>> {
    let g = to_search(state.clone());
    let mut table = Table::new(Turns::ALL, MOST_IN_A_GAME);
    table.wins(g.clone()).then(|| table.way(g))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: [Level; 3] = Level::ALL;

    /// Every card there is to choose from is in the game, and does what its place in the
    /// list says: creatures fight, and nobody has to draw.
    #[test]
    fn the_cards_are_there() {
        let names = FIGHTERS.iter().map(|(_, name)| *name).chain(TRICKS.iter().map(|(.., name)| *name));
        for name in names.chain(GEAR.iter().copied()).chain(WALLS.iter().copied()) {
            assert!(crate::decklist::find_card(name).is_some(), "no {name}");
        }
        for name in FIGHTERS.iter().map(|(_, name)| *name).chain(WALLS.iter().copied()) {
            let def = crate::cube::card_def(crate::decklist::find_card(name).unwrap());
            assert!(def.is_creature(), "{name}");
        }
    }

    /// The same number is the same board, whoever makes it, and it can be won: but not by
    /// attacking with everything.
    #[test]
    fn a_number_is_a_board_that_can_be_won() {
        let never = AtomicBool::new(false);
        for number in 1_001..1_004 {
            let puzzle = make(Level::Easy, number, 2, &never).unwrap();
            let mut maker = Maker::new(Level::Easy, number);
            let same = std::iter::repeat_with(|| maker.step()).flatten().next().unwrap();
            assert_eq!((&puzzle.board, &puzzle.way), (&same.board, &same.way));
            assert_eq!(puzzle.board.title, format!("Easy {number}"));
            let g = deal(&puzzle.board).unwrap();
            assert!(Table::new(Turns::ALL, MOST_IN_A_GAME).wins(g.clone()));
            for turns in Level::Easy.obvious() {
                assert!(!Table::new(*turns, MOST).wins(g.clone()), "{turns:?} wins\n{}", puzzle.board.text());
            }
            assert!(puzzle.way.len() >= 2, "{:?}", puzzle.way);
            let again = Board { title: puzzle.board.title.clone(), ..from_short(&short(&puzzle.board)).unwrap() };
            assert_eq!(again.text(), puzzle.board.text());
        }
    }

    /// Those that come with the game still can be won the way they could when they were
    /// written down: a few of each, and all of them can be dealt.
    #[test]
    fn the_list_holds() {
        for level in STEP {
            let many = listed(level);
            assert!(many >= 100, "{level:?}: {many}");
            for number in 1..=many {
                let board = from_list(level, number).unwrap_or_else(|| panic!("{level:?} {number}"));
                assert!(deal(&board).is_some(), "{level:?} {number}");
            }
            assert!(from_list(level, 0).is_none() && from_list(level, many + 1).is_none());
        }
        for (level, number) in [(Level::Easy, 1), (Level::Easy, 222), (Level::Easy, 300), (Level::Medium, 1)] {
            let board = from_list(level, number).unwrap();
            assert_eq!(flaw(level, &board), None, "{}", board.text());
            let way = way_from(&board.deal().unwrap());
            assert!(way.is_some_and(|way| way.len() as u32 >= level.plays()), "{}", board.text());
        }
    }

    /// The way says when something has to wait for the damage: the Wolf deals its own, and
    /// then it is flung.
    #[test]
    fn the_way_says_to_wait_for_the_damage() {
        let board = from_list(Level::Medium, 8).unwrap();
        let way = way_from(&board.deal().unwrap()).unwrap();
        assert!(way.last().is_some_and(|last| last.starts_with("after combat damage, cast Fling")), "{way:?}\n{}", board.text());
        assert!(!way[0].starts_with("after"), "{way:?}");
    }

    /// Whoever blocks finds the block that is wrong to attack into, and the right line
    /// wins all the same.
    #[test]
    fn it_blocks_so_that_only_the_right_line_wins() {
        // Giant Growth first gives it away: then it is blocked. Attacking first wins,
        // for a Bear that isn't blocked grows, and one that is ... is not enough.
        let text = "Goal: Win this turn\nYou: 5 life\nBattlefield\n1 Grizzly Bears\n1 Elite Vanguard\n1 Forest\nHand\n1 Giant Growth\nOpponent: 5 life\nBattlefield\n1 Wall of Stone";
        let mut g = Board::read(text).unwrap().deal().unwrap();
        assert!(Table::new(Turns::TRICKS_LAST, MOST).wins(deal(&Board::read(text).unwrap()).unwrap()));
        assert!(way_from(&g).is_some());
        let growth = g.players[0].hand[0].id;
        let bears = g.battlefield.iter().find(|c| c.definition.name == "Grizzly Bears").unwrap().id;
        let cast = GameAction::CastSpell { card_id: growth, target: Some(Target::Permanent(bears)), additional_targets: vec![], mode: None, x_value: None };
        g.players[0].smart_tap = true;
        g.perform_action(cast).unwrap();
        go_on(&mut g);
        assert!(way_from(&g).is_none(), "the Bear is blocked now");
        while !g.attack_owed_by(0) {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let vanguard = g.battlefield.iter().find(|c| c.definition.name == "Elite Vanguard").unwrap().id;
        let at = |attacker: CardId| crate::game::Attack { attacker, target: crate::game::AttackTarget::Player(1) };
        g.perform_action(GameAction::DeclareAttackers(vec![at(bears), at(vanguard)])).unwrap();
        while !g.block_declaration_due(1) {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let wall = g.battlefield.iter().find(|c| c.definition.name == "Wall of Stone").unwrap().id;
        let block = Defender::default().next_action(&g, 1).unwrap();
        assert_eq!(block, GameAction::DeclareBlockers(vec![(wall, bears)]));
        g.perform_action(block).unwrap();
        let mut bot = Defender::default();
        while g.active_player_idx == 0 {
            let action = if g.player_with_priority() == 1 { bot.next_action(&g, 1).unwrap() } else { GameAction::PassPriority };
            g.perform_action(action).unwrap();
        }
        assert!(!g.is_game_over(), "and so they live");
    }
}
