//! A loop, played once and then said how often (CR 732, "taking shortcuts").
//!
//! Whoever plays a combo by hand plays its first round like anything else. The match
//! notices that they are back where they began, with nothing used up and something to
//! show for it ([`Watch::look`]), and offers to do the same again as often as they say
//! ([`ServerMsg::Loop`], answered with [`ClientMsg::RepeatLoop`]). People at the table
//! have to agree first, as they have to a take-back. Bots are asked each time round
//! whether they do something about it, as they would be.
//!
//! A round is played again action by action, in the game itself ([`Again`]), so nothing
//! comes of it that wouldn't come of playing it by hand. What is new each time, such as a
//! token that is made and given up again, has another number each time: what was done to
//! the one is done to the next like it ([`Deed::now`]).
//!
//! [`ServerMsg::Loop`]: crate::net::ServerMsg::Loop
//! [`ClientMsg::RepeatLoop`]: crate::net::ClientMsg::RepeatLoop

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;
use web_time::Instant;

use crate::card::{CardId, CardInstance, CounterType};
use crate::game::{GameAction, GameState};
use crate::net::LoopView;

use super::bot::Bot;
use super::say::say;

/// As much is remembered of a turn.
const REMEMBERED: usize = 240;
/// A round has no more actions than this, those of the others not counted.
const LONGEST: usize = 40;
/// It can be repeated as often at once.
pub const MOST: u32 = 999;

/// Something a player did, and the game it was done in.
#[derive(Clone)]
struct Done {
    seat: usize,
    action: GameAction,
    before: GameState,
}

/// What has been done this turn, and what of it could be repeated.
#[derive(Default)]
pub struct Watch {
    turn: u32,
    done: Vec<Done>,
    found: Option<Loop>,
    /// What was found when it was repeated, by the undo point that has the game of then.
    repeated: Vec<(u64, Loop)>,
    /// Something was done since the last look.
    stirred: bool,
}

/// A round of a loop, as `seat` played it.
#[derive(Clone)]
pub struct Loop {
    pub seat: usize,
    deeds: Vec<Deed>,
    pub view: LoopView,
}

impl Watch {
    /// `seat` is about to do `action` in `state`: to be [forgotten](Self::forget) again if
    /// it can't.
    pub fn note(&mut self, state: &GameState, seat: usize, action: &GameAction) {
        if self.turn != state.turn_number {
            (self.turn, self.found) = (state.turn_number, None);
            self.done.clear();
            self.repeated.clear();
        }
        if self.done.len() == REMEMBERED {
            self.done.drain(..REMEMBERED / 4);
        }
        self.done.push(Done { seat, action: action.clone(), before: state.clone() });
        self.stirred = true;
    }

    /// It couldn't; and nothing was changed by it, if `rejected`.
    pub fn forget(&mut self, rejected: bool) {
        self.done.pop();
        self.stirred = !rejected;
    }

    /// A cheat: this isn't the game it was.
    pub fn start_over(&mut self) {
        self.done.clear();
        (self.found, self.stirred) = (None, false);
    }

    /// It was repeated, which can be taken back with `undo`, and this is how the game is
    /// now: it may go on, or not.
    pub fn repeated(&mut self, state: &GameState, undo: u64) {
        let found = self.found.take();
        self.start_over();
        self.repeated.extend(found.clone().map(|found| (undo, found)));
        self.found = found.and_then(|found| found.going_on(state));
    }

    /// The game is again as it was at `undo`. If that is where a loop was repeated, it can
    /// be repeated still: as often as was meant.
    pub fn taken_back(&mut self, undo: u64) {
        self.start_over();
        self.repeated.retain(|(at, _)| *at <= undo);
        self.found = self.repeated.pop_if(|(at, _)| *at == undo).map(|(_, found)| found);
    }

    pub fn found(&self) -> Option<&Loop> {
        self.found.as_ref()
    }

    /// Whether `seat`, a player, has just been round a loop, in `state`. `bot`: whose
    /// choices are made for them.
    pub fn look(&mut self, state: &GameState, seat: usize, bot: impl Fn(usize) -> bool) {
        if !std::mem::take(&mut self.stirred) {
            return;
        }
        self.found = None;
        if !at_rest(state, seat) {
            return;
        }
        let mut ours = 0;
        for at in (0..self.done.len()).rev() {
            let one = &self.done[at];
            if one.seat != seat {
                // A player has to be asked each time what they want to do.
                if !is_nothing(&one.action) && !(bot(one.seat) && matches!(one.action, GameAction::SubmitDecision(_))) {
                    return;
                }
                continue;
            }
            ours += 1;
            if ours > LONGEST {
                return;
            }
            if matches!(one.action, GameAction::PassPriority | GameAction::SubmitDecision(_))
                || !at_rest(&one.before, seat)
                || !is_back(&one.before, state, seat)
            {
                continue;
            }
            self.found = Loop::of(&self.done[at..], state, seat);
            return;
        }
    }
}

/// Whether `action` is none: to pass, or not to block.
pub(super) fn is_nothing(action: &GameAction) -> bool {
    matches!(action, GameAction::PassPriority) || matches!(action, GameAction::DeclareBlockers(with) if with.is_empty())
}

/// Whether `seat` is free to begin something.
fn at_rest(state: &GameState, seat: usize) -> bool {
    !state.is_game_over()
        && state.pending_decision.is_none()
        && state.player_with_priority() == seat
        && state.acting_seat_for(seat) == seat
        && !state.attack_owed_by(seat)
        && !state.block_declaration_due(seat)
}

/// Whether `seat` has all in `now` that they had in `was`: the same time of the same
/// turn, and nothing tapped, spent or gone that wasn't.
fn is_back(was: &GameState, now: &GameState, seat: usize) -> bool {
    let (before, after) = (&was.players[seat], &now.players[seat]);
    let same_time = was.turn_number == now.turn_number
        && was.step == now.step
        && was.active_player_idx == now.active_player_idx
        && was.stack.len() == now.stack.len()
        && was.players.iter().zip(&now.players).all(|(a, b)| a.eliminated == b.eliminated);
    if !same_time || after.energy < before.energy || !has_mana(after, before) {
        return false;
    }
    let mut hand = names(after.hand.iter());
    if before.hand.iter().any(|card| !take(&mut hand, card.definition.name)) {
        return false;
    }
    let mine = |g: &GameState| -> Vec<CardInstance> { g.battlefield.iter().filter(|c| c.controller == seat).cloned().collect() };
    let (before, mut after) = (mine(was), mine(now));
    // Themselves first, and then whatever has come for what is gone.
    let missing: Vec<&CardInstance> = before
        .iter()
        .filter(|card| match after.iter().position(|one| one.id == card.id) {
            Some(at) if does_for(&after[at], card) => {
                after.remove(at);
                false
            }
            _ => true,
        })
        .collect();
    missing.into_iter().all(|card| {
        let other = after.iter().position(|one| one.definition.name == card.definition.name && does_for(one, card));
        other.map(|at| after.remove(at)).is_some()
    })
}

/// Whether `now` is as good to have as `was` was.
fn does_for(now: &CardInstance, was: &CardInstance) -> bool {
    let bad = [CounterType::MinusOneMinusOne];
    (was.tapped || !now.tapped)
        && was.counters.iter().all(|(kind, n)| bad.contains(kind) || now.counter_count(*kind) >= *n)
        && bad.iter().all(|kind| now.counter_count(*kind) <= was.counter_count(*kind))
}

fn has_mana(now: &crate::player::Player, was: &crate::player::Player) -> bool {
    use crate::mana::Color;
    let each = [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green];
    each.into_iter().all(|color| now.mana_pool.amount(color) >= was.mana_pool.amount(color))
        && now.mana_pool.total() >= was.mana_pool.total()
}

fn names<'a>(cards: impl Iterator<Item = &'a CardInstance>) -> BTreeMap<&'static str, usize> {
    let mut names = BTreeMap::new();
    for card in cards {
        *names.entry(card.definition.name).or_default() += 1;
    }
    names
}

fn take(names: &mut BTreeMap<&'static str, usize>, name: &str) -> bool {
    match names.get_mut(name) {
        Some(left) if *left > 0 => {
            *left -= 1;
            true
        }
        _ => false,
    }
}

// ── A round of it ────────────────────────────────────────────────────────────

/// One thing that is done in each round.
#[derive(Clone)]
struct Deed {
    /// The action, and where in it cards are named.
    action: Value,
    cards: Vec<(String, Mark)>,
    answer: bool,
}

/// A card as it was when something was done with it.
#[derive(Clone, PartialEq, Debug)]
struct Mark {
    id: CardId,
    /// `None`: it couldn't be seen anywhere.
    looks: Option<Looks>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Looks {
    name: &'static str,
    place: Place,
    whose: usize,
    tapped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Battlefield,
    Hand,
    Graveyard,
    Exile,
    Elsewhere,
}

fn looks(g: &GameState, id: CardId) -> Option<Looks> {
    everything(g).find(|(_, card)| card.id == id).map(|(place, card)| look_of(place, card))
}

fn look_of(place: Place, card: &CardInstance) -> Looks {
    let whose = if place == Place::Battlefield { card.controller } else { card.owner };
    Looks { name: card.definition.name, place, whose, tapped: place == Place::Battlefield && card.tapped }
}

fn everything(g: &GameState) -> impl Iterator<Item = (Place, &CardInstance)> {
    let zones = g.players.iter().flat_map(|p| {
        let (hand, gone) = (p.hand.iter().map(|c| (Place::Hand, c)), p.graveyard.iter().map(|c| (Place::Graveyard, c)));
        hand.chain(gone).chain(p.command.iter().chain(p.library.iter()).map(|c| (Place::Elsewhere, c)))
    });
    g.battlefield.iter().map(|c| (Place::Battlefield, c)).chain(zones).chain(g.exile.iter().map(|c| (Place::Exile, c)))
}

/// The cards an action is about, by where in it they are. Nothing in the text of an
/// action tells a card's number from another: each number is made one that no card has,
/// and the action says whether it is a card's now.
pub(super) fn cards_in(action: &GameAction) -> Vec<(String, CardId)> {
    const NO_CARD: u32 = 3_987_654_321;
    let Ok(json) = serde_json::to_value(action) else { return Vec::new() };
    let mut numbers = Vec::new();
    find_numbers(&json, String::new(), &mut numbers);
    let is_card = |path: &str| {
        let mut json = json.clone();
        if let Some(number) = json.pointer_mut(path) {
            *number = NO_CARD.into();
        }
        let sign = format!("CardId({NO_CARD})");
        serde_json::from_value::<GameAction>(json).is_ok_and(|action| format!("{action:?}").contains(&sign))
    };
    numbers.into_iter().filter(|(path, _)| is_card(path)).map(|(path, n)| (path, CardId(n))).collect()
}

fn find_numbers(json: &Value, path: String, found: &mut Vec<(String, u32)>) {
    match json {
        Value::Number(n) => found.extend(n.as_u64().and_then(|n| u32::try_from(n).ok()).map(|n| (path, n))),
        Value::Array(all) => all.iter().enumerate().for_each(|(i, one)| find_numbers(one, format!("{path}/{i}"), found)),
        Value::Object(all) => all.iter().for_each(|(key, one)| find_numbers(one, format!("{path}/{key}"), found)),
        _ => {}
    }
}

impl Deed {
    fn of(done: &Done) -> Option<Deed> {
        let cards = cards_in(&done.action).into_iter().map(|(path, id)| (path, Mark { id, looks: looks(&done.before, id) })).collect();
        let answer = matches!(done.action, GameAction::SubmitDecision(_));
        Some(Deed { action: serde_json::to_value(&done.action).ok()?, cards, answer })
    }

    /// The same thing done in `g`.
    fn now(&self, g: &GameState) -> Option<GameAction> {
        let mut action = self.action.clone();
        let mut used: Vec<(CardId, CardId)> = Vec::new();
        for (path, mark) in &self.cards {
            let id = match used.iter().find(|(was, _)| *was == mark.id) {
                Some((_, now)) => *now,
                None => {
                    let now = mark.now(g, &used);
                    used.push((mark.id, now));
                    now
                }
            };
            *action.pointer_mut(path)? = id.0.into();
        }
        serde_json::from_value(action).ok()
    }
}

impl Mark {
    /// The card itself if it is as it was, and otherwise the newest like it.
    fn now(&self, g: &GameState, used: &[(CardId, CardId)]) -> CardId {
        let Some(looked) = self.looks else { return self.id };
        if looks(g, self.id) == Some(looked) {
            return self.id;
        }
        let free = |id: CardId| used.iter().all(|(_, now)| *now != id);
        let like = everything(g).filter(|(place, card)| look_of(*place, card) == looked && free(card.id));
        like.map(|(_, card)| card.id).max().unwrap_or(self.id)
    }
}

impl Loop {
    /// What was `done` since the game was as it is `now`, if doing it once more brings it
    /// there again, and it is good for something.
    fn of(done: &[Done], now: &GameState, seat: usize) -> Option<Loop> {
        let deeds: Vec<Deed> = done.iter().filter(|one| one.seat == seat).map(Deed::of).collect::<Option<_>>()?;
        let worth = |one: &&Done| one.seat == seat && !is_nothing(&one.action) && !matches!(one.action, GameAction::SubmitDecision(_));
        let plays: Vec<String> = done
            .iter()
            .filter(worth)
            .filter(|one| !super::undo::is_mana_activation(&one.before, &one.action) || done.len() < 4)
            .map(|one| say(&one.before, seat, &one.action))
            .collect();
        Loop { seat, deeds, view: LoopView { plays, each: Vec::new(), most: MOST } }.going_on(now)
    }

    /// The same from `now` on, as often as it can be, if it can. The first round may have
    /// been different: what the next one brings is what counts.
    fn going_on(mut self, now: &GameState) -> Option<Loop> {
        let (seat, mut next) = (self.seat, now.clone());
        if !at_rest(now, seat) {
            return None;
        }
        self.round(&mut next, &mut |g, _| super::plainest_action(g)).ok()?;
        if !at_rest(&next, seat) || !is_back(now, &next, seat) {
            return None;
        }
        (self.view.each, self.view.most) = (gains(now, &next, seat), most(now, &next, seat));
        (!self.view.each.is_empty() && self.view.most > 0).then_some(self)
    }

    /// Play it once more in `g`, without a word to anyone. `others` says what they do who
    /// aren't the player.
    fn round(&self, g: &mut GameState, others: &mut dyn FnMut(&GameState, usize) -> GameAction) -> Result<(), String> {
        let mut again = Again::new(self.clone(), 1);
        for _ in 0..2_000 {
            let action = match again.next(g) {
                Next::Play(action) => action,
                Next::Wait(who) => others(g, who),
                Next::Over => return Ok(()),
                Next::Stop(why) => return Err(why),
            };
            g.perform_action(action).map_err(|why| format!("{why:?}"))?;
        }
        Err("it doesn't end".into())
    }
}

/// What there is more of in `b` than in `a`, in words for `seat`.
fn gains(a: &GameState, b: &GameState, seat: usize) -> Vec<String> {
    let mut said = Vec::new();
    let named = |who: usize| if who == seat { "you".to_string() } else { a.players[who].name.clone() };
    let verb = |who: usize, one: &str| if who == seat { one.to_string() } else { format!("{one}s") };
    for (who, (was, now)) in a.players.iter().zip(&b.players).enumerate() {
        let life = now.life - was.life;
        if life != 0 {
            said.push(format!("{} {} {} life", named(who), verb(who, if life > 0 { "gain" } else { "lose" }), life.abs()));
        }
        let poison = now.poison_counters.saturating_sub(was.poison_counters);
        if poison > 0 {
            said.push(format!("{} {} {poison} poison", named(who), verb(who, "get")));
        }
        let (drawn, milled) = (now.hand.len().saturating_sub(was.hand.len()), was.library.len().saturating_sub(now.library.len()));
        if drawn > 0 {
            said.push(format!("{} {} {}", named(who), verb(who, "draw"), cards(drawn)));
        } else if milled > 0 {
            said.push(format!("{} {} {} from the library", named(who), if who == seat { "lose" } else { "loses" }, cards(milled)));
        }
    }
    let (was, now) = (&a.players[seat], &b.players[seat]);
    let mana = now.mana_pool.total().saturating_sub(was.mana_pool.total());
    if mana > 0 {
        said.push(format!("{mana} more mana"));
    }
    if now.energy > was.energy {
        said.push(format!("{} more energy", now.energy - was.energy));
    }
    for who in 0..a.players.len() {
        let of = |g: &GameState| names(g.battlefield.iter().filter(|c| c.controller == who));
        let (had, has) = (of(a), of(b));
        for (name, many) in &has {
            let more = many.saturating_sub(had.get(name).copied().unwrap_or(0));
            if more > 0 {
                let whose = if who == seat { String::new() } else { format!(" for {}", a.players[who].name) };
                said.push(format!("{more} more {name}{whose}"));
            }
        }
        for (name, many) in &had {
            let fewer = many.saturating_sub(has.get(name).copied().unwrap_or(0));
            if fewer > 0 && who != seat {
                said.push(format!("{} has {fewer} {name} less", a.players[who].name));
            }
        }
    }
    for card in b.battlefield.iter().filter(|c| c.controller == seat) {
        let Some(old) = a.battlefield_find(card.id) else { continue };
        let more = card.counters.iter().filter_map(|(kind, n)| {
            let more = n.saturating_sub(old.counter_count(*kind));
            (more > 0).then(|| format!("{more} more {} on {}", kind.label(), card.definition.name))
        });
        let (grown, before) = (said.len(), old.counters.iter().map(|(_, n)| *n).sum::<u32>());
        said.extend(more);
        // What a pump adds, where it isn't a counter.
        if said.len() == grown
            && card.counters.iter().map(|(_, n)| *n).sum::<u32>() == before
            && let (Some(was), Some(now)) = (a.computed_permanent(card.id), b.computed_permanent(card.id))
            && (now.power > was.power || now.toughness > was.toughness)
        {
            said.push(format!("{} gets {:+}/{:+}", card.definition.name, now.power - was.power, now.toughness - was.toughness));
        }
    }
    let storm = b.spells_cast_this_turn.saturating_sub(a.spells_cast_this_turn);
    if said.is_empty() && storm > 0 {
        said.push(format!("{storm} more spell{} cast this turn", if storm == 1 { "" } else { "s" }));
    }
    said
}

fn cards(n: usize) -> String {
    if n == 1 { "1 card".into() } else { format!("{n} cards") }
}

/// As often it can be done before it is the end of who does it.
fn most(a: &GameState, b: &GameState, seat: usize) -> u32 {
    let (was, now) = (&a.players[seat], &b.players[seat]);
    let mut most = MOST;
    if now.life < was.life {
        most = most.min(((now.life - 1).max(0) / (was.life - now.life)) as u32 + 1);
    }
    if now.library.len() < was.library.len() {
        most = most.min((was.library.len() / (was.library.len() - now.library.len())) as u32);
    }
    most
}

// ── Once more, and once more ─────────────────────────────────────────────────

/// A loop being repeated.
pub struct Again {
    pub of: Loop,
    /// As often it was to be done, and was.
    pub times: u32,
    pub done: u32,
    /// What comes next in this round.
    at: usize,
}

/// What is to happen next.
pub enum Next {
    /// The player does this.
    Play(GameAction),
    /// This seat is to say what it does.
    Wait(usize),
    /// It was done as often as was said.
    Over,
    /// It can't go on, and why.
    Stop(String),
}

impl Again {
    pub fn new(of: Loop, times: u32) -> Again {
        Again { of, times, done: 0, at: 0 }
    }

    /// Whether a round was just finished, which is counted then, or none begun.
    fn is_between_rounds(&mut self, g: &GameState) -> bool {
        if self.at == self.of.deeds.len() && at_rest(g, self.of.seat) {
            self.done += 1;
            self.at = 0;
        }
        self.at == 0
    }

    /// What is next in `g`.
    pub fn next(&mut self, g: &GameState) -> Next {
        if g.is_game_over() {
            return Next::Over;
        }
        let who = super::expected_actor(g, &GameAction::PassPriority);
        self.is_between_rounds(g);
        if self.done >= self.times {
            return Next::Over;
        }
        if who != self.of.seat {
            return Next::Wait(who);
        }
        let Some(deed) = self.of.deeds.get(self.at) else {
            return Next::Stop("it went differently this time".into());
        };
        if deed.answer != g.pending_decision.is_some() {
            return Next::Stop("it went differently this time".into());
        }
        self.at += 1;
        match deed.now(g) {
            Some(action) => Next::Play(action),
            None => Next::Stop("it went differently this time".into()),
        }
    }
}

/// As long as the bots may think about it, all together. After that they let it happen.
const THINKING: Duration = Duration::from_secs(3);
/// It goes on for so long before anything else is seen to.
const AT_ONCE: Duration = Duration::from_millis(50);

/// A loop that is being repeated in a match.
pub struct Run {
    pub again: Again,
    /// What the bots may still think about it.
    thinking: Duration,
    /// When the table last saw how it goes.
    shown: Instant,
}

/// How far that is.
pub enum Going {
    On,
    /// It was done as often as was said, or the game is over; or it couldn't go on, and why.
    Over(Option<String>),
}

impl Run {
    pub fn new(of: Loop, times: u32) -> Run {
        Run { again: Again::new(of, times.clamp(1, MOST)), thinking: THINKING, shown: Instant::now() }
    }

    /// Whether the table should see how it goes again: between two rounds, for what is asked
    /// in the middle of one is answered already.
    pub fn is_due(&mut self, state: &GameState) -> bool {
        let due = self.again.is_between_rounds(state) && self.shown.elapsed() >= Duration::from_millis(250);
        if due {
            self.shown = Instant::now();
        }
        due
    }

    /// Go on for a moment, and to the end of a round unless that takes long.
    pub fn go_on(&mut self, state: &mut GameState, bots: &mut [Option<Box<dyn Bot>>]) -> Going {
        let began = Instant::now();
        loop {
            let enough = if self.again.is_between_rounds(state) { AT_ONCE } else { AT_ONCE * 4 };
            if began.elapsed() >= enough {
                return Going::On;
            }
            let (seat, action) = match self.again.next(state) {
                Next::Over => return Going::Over(None),
                Next::Stop(why) => return Going::Over(Some(why)),
                Next::Play(action) => (self.again.of.seat, action),
                Next::Wait(who) => match self.what_about(state, who, bots) {
                    Ok(action) => (super::awaited_seat(state), action),
                    Err(why) => return Going::Over(Some(why)),
                },
            };
            if let Err(why) = super::quiet_action(state, seat, action) {
                return Going::Over(Some(why));
            }
        }
    }

    /// What `who` does about it: nothing, or else it ends here and they do it then.
    fn what_about(&mut self, state: &GameState, who: usize, bots: &mut [Option<Box<dyn Bot>>]) -> Result<GameAction, String> {
        let seat = super::awaited_seat(state);
        let name = &state.players[who].name;
        let Some(bot) = bots[seat].as_mut().filter(|_| seat == who) else {
            return match state.pending_decision {
                Some(_) => Err(format!("{name} has something to choose")),
                None => Ok(GameAction::PassPriority),
            };
        };
        if self.thinking.is_zero() {
            return Ok(super::plainest_action(state));
        }
        let began = Instant::now();
        let pinned = super::undo::pin_bot(state, seat);
        let seen = state.as_seen_by(seat);
        let action = bot.next_action(seen.as_ref().unwrap_or(state), seat);
        drop(pinned);
        self.thinking = self.thinking.saturating_sub(began.elapsed());
        match action {
            None => Ok(super::plainest_action(state)),
            Some(action) if is_nothing(&action) || matches!(action, GameAction::SubmitDecision(_)) => Ok(action),
            Some(_) => Err(format!("{name} does something about it")),
        }
    }
}

/// "once", "50 times".
pub fn so_often(times: u32) -> String {
    if times == 1 { "once".into() } else { format!("{times} times") }
}

/// What the table hears when it is over: "Robin repeated it 50 times", and what came of it.
pub fn summed_up(name: &str, run: &Again, why: Option<&str>) -> String {
    let times = so_often(run.done);
    let plays = run.of.view.plays.join(", ");
    match why {
        None => format!("{name} repeated it {times}: {plays}"),
        Some(why) if run.done == 0 => format!("{name} can't repeat it: {why}"),
        Some(why) => format!("{name} repeated it {times} ({plays}), then {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDefinition;
    use crate::game::{Target, TurnStep};
    use crate::player::Player;
    use crate::{catalog, decklist};

    fn game() -> GameState {
        let mut g = GameState::new(vec![Player::new(0, "Robin"), Player::new(1, "Bob")]);
        g.step = TurnStep::PreCombatMain;
        for seat in 0..2 {
            for _ in 0..30 {
                g.add_card_to_library(seat, catalog::forest());
            }
        }
        g
    }

    fn card(name: &str) -> CardDefinition {
        crate::cube::card_def(decklist::find_card(name).unwrap_or_else(|| panic!("no {name}"))).clone()
    }

    fn have(g: &mut GameState, name: &str) -> CardId {
        let id = g.add_card_to_battlefield(0, card(name));
        g.clear_sickness(id);
        id
    }

    /// `seat` does `action`, as in a match.
    fn act(g: &mut GameState, watch: &mut Watch, seat: usize, action: GameAction) {
        watch.note(g, seat, &action);
        g.perform_action(action).unwrap();
    }

    /// Everyone passes until the stack is empty.
    fn settle(g: &mut GameState, watch: &mut Watch, answer: impl Fn(&GameState) -> GameAction) {
        for _ in 0..60 {
            if g.pending_decision.is_some() {
                let action = answer(g);
                let seat = super::super::expected_actor(g, &action);
                act(g, watch, seat, action);
            } else if g.stack.is_empty() {
                return;
            } else {
                let seat = g.player_with_priority();
                act(g, watch, seat, GameAction::PassPriority);
            }
        }
        panic!("it doesn't settle");
    }

    fn use_ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
        GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
    }

    fn repeat(g: &mut GameState, watch: &Watch, times: u32) -> (u32, Option<String>) {
        let mut run = Run::new(watch.found().expect("there is a loop").clone(), times);
        let mut bots: Vec<Option<Box<dyn Bot>>> = vec![None, Some(Box::new(super::super::HeuristicBot::new()))];
        loop {
            if let Going::Over(why) = run.go_on(g, &mut bots) {
                return (run.again.done, why);
            }
        }
    }

    /// Kiki-Jiki copies the Pestermite, which untaps him: once by hand, then forty times.
    /// Every copy is another card than the one before.
    #[test]
    fn kiki_jiki_and_pestermite() {
        let (mut g, mut watch) = (game(), Watch::default());
        let (kiki, mite) = (have(&mut g, "Kiki-Jiki, Mirror Breaker"), have(&mut g, "Pestermite"));
        watch.look(&g, 0, |seat| seat == 1);
        assert!(watch.found().is_none(), "nothing was done yet");
        act(&mut g, &mut watch, 0, use_ability(kiki, 0, Some(Target::Permanent(mite))));
        watch.look(&g, 0, |seat| seat == 1);
        assert!(watch.found().is_none(), "he is tapped");
        let untap = |g: &GameState| match &g.pending_decision.as_ref().unwrap().decision {
            crate::decision::Decision::ChooseTarget { .. } => GameAction::SubmitDecision(crate::decision::DecisionAnswer::Target(Target::Permanent(kiki))),
            crate::decision::Decision::OptionalTrigger { .. } => GameAction::SubmitDecision(crate::decision::DecisionAnswer::Bool(true)),
            // To untap him.
            _ => GameAction::SubmitDecision(crate::decision::DecisionAnswer::Amount(0)),
        };
        g.players[0].wants_ui = true;
        settle(&mut g, &mut watch, untap);
        assert!(!g.battlefield_find(kiki).unwrap().tapped, "the copy untapped him");
        watch.look(&g, 0, |seat| seat == 1);
        let found = watch.found().expect("there is a loop").view.clone();
        assert_eq!(found.plays.len(), 1, "{found:?}");
        assert!(found.plays[0].contains("Kiki-Jiki") && found.each == ["1 more Pestermite"], "{found:?}");
        assert_eq!(found.most, MOST);
        assert_eq!(repeat(&mut g, &watch, 40), (40, None));
        let mites = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Pestermite").count();
        assert_eq!(mites, 42);
        // And as often again.
        watch.look(&g, 0, |seat| seat == 1);
        assert_eq!(repeat(&mut g, &watch, 3), (3, None));
    }

    /// A Ballista that gets its counter back: each time a point of damage, until the last.
    #[test]
    fn heliod_and_walking_ballista_end_the_game() {
        let (mut g, mut watch) = (game(), Watch::default());
        have(&mut g, "Heliod, Sun-Crowned");
        let ballista = have(&mut g, "Walking Ballista");
        g.battlefield_find_mut(ballista).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
        std::sync::Arc::make_mut(g.battlefield_find_mut(ballista).unwrap().definition_mut()).keywords.push(crate::card::Keyword::Lifelink);
        let ping = card("Walking Ballista").activated_abilities.iter().position(|a| a.mana_cost.cmc() == 0).unwrap();
        g.players[1].life = 12;
        act(&mut g, &mut watch, 0, use_ability(ballista, ping, Some(Target::Player(1))));
        settle(&mut g, &mut watch, super::super::plainest_action);
        assert_eq!((g.players[0].life, g.players[1].life), (21, 11));
        watch.look(&g, 0, |seat| seat == 1);
        let found = watch.found().expect("there is a loop").view.clone();
        assert!(["you gain 1 life", "Bob loses 1 life"].iter().all(|what| found.each.iter().any(|one| one == what)), "{found:?}");
        let (times, why) = repeat(&mut g, &watch, 500);
        assert!(times <= 11 && why.is_none());
        assert_eq!(g.game_over, Some(Some(0)));
    }

    /// What uses something up is no loop, and nor is what somebody else had a say in.
    #[test]
    fn what_cant_go_on_is_not_offered() {
        let (mut g, mut watch) = (game(), Watch::default());
        let feeder = have(&mut g, "Carrion Feeder");
        let bear = have(&mut g, "Grizzly Bears");
        let elf = have(&mut g, "Llanowar Elves");
        act(&mut g, &mut watch, 0, use_ability(elf, 0, None));
        watch.look(&g, 0, |seat| seat == 1);
        assert!(watch.found().is_none(), "the Elves are tapped");
        g.players[0].wants_ui = false;
        act(&mut g, &mut watch, 0, use_ability(feeder, 0, None));
        settle(&mut g, &mut watch, super::super::plainest_action);
        watch.look(&g, 0, |seat| seat == 1);
        assert!(watch.found().is_none(), "one of them is gone");
        assert!(g.battlefield_find(bear).is_none() || g.battlefield_find(elf).is_none());
    }

    /// Every card an action names is found in it, and no other number.
    #[test]
    fn the_cards_in_an_action() {
        let cast = GameAction::CastSpell {
            card_id: CardId(7),
            target: Some(Target::Permanent(CardId(3))),
            additional_targets: vec![Target::Player(1), Target::Permanent(CardId(7))],
            mode: Some(2),
            x_value: Some(5),
        };
        let ids = |action: &GameAction| cards_in(action).into_iter().map(|(_, id)| id.0).collect::<Vec<_>>();
        let mut found = ids(&cast);
        found.sort_unstable();
        assert_eq!(found, [3, 7, 7]);
        assert_eq!(ids(&use_ability(CardId(12), 1, None)), [12]);
        assert!(ids(&GameAction::PassPriority).is_empty());
        let scry = crate::decision::DecisionAnswer::ScryOrder { kept_top: vec![CardId(4)], bottom: vec![CardId(9)] };
        let mut found = ids(&GameAction::SubmitDecision(scry));
        found.sort_unstable();
        assert_eq!(found, [4, 9]);
    }
}
