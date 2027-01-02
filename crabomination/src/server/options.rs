//! The moves a player has now, beside each other: the best three, what the chances are
//! after each, and what the others then most likely do. Hint says one move
//! ([`super::hint`]); this shows what it was chosen over.
//!
//! Every move is played on from many times, each over the same deals of what the player
//! doesn't see, so that they differ by the move and not by the cards. Most are out after
//! a few. The chances that are told are read over other deals than the ones a move was
//! chosen by, since the best of many readings is good by luck too.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use web_time::Instant;

use crate::card::{CardId, CardType};
use crate::game::{AttackTarget, GameAction, GameState, StackItem};
use crate::net::{OptionView, ServerMsg};

use super::decision_menu::{self, Keying, Kind};
use super::hint::{self, HintJob};
use super::say::{name_of, say, several};
use super::{ENGINE_STACK_BYTES, MctsBot, MctsConfig};

/// As many are shown.
const SHOWN: usize = 3;
/// No more of these are about one card: the best target for a spell beside the next
/// best, but not the third.
const OF_ONE_CARD: usize = 2;
/// How many moves stay in, and how often each has then been played on.
const ROUNDS: [(usize, u64); 3] = [(usize::MAX, 4), (16, 16), (6, 40)];
/// How often those that are shown are, over deals of their own.
const TOLD: u64 = 240;
/// Where those deals begin.
const FRESH: u64 = 10_000;
/// So little is no difference.
const CLOSE: f64 = 0.01;
/// What the others do is told if they do it this often.
const OFTEN: f32 = 0.35;
/// And how often not any more.
const SURE: f32 = 0.95;

/// One of the moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Weighed {
    pub action: GameAction,
    /// The chance to win after it.
    pub win: f32,
    /// As good as the best, for all that can be told.
    pub close: bool,
    /// What the others most likely do then.
    pub then: Vec<String>,
}

/// Who plays on, and how much there is of it.
pub struct Scales<'a> {
    pub player: &'a (dyn Fn() -> MctsBot + Sync),
    pub threads: usize,
    pub time: Duration,
}

/// What was seen after one move in one deal.
#[derive(Clone, Debug, Default)]
struct Glimpse {
    /// What the first of the others did about it, before the next turn.
    answer: Option<Deed>,
    /// Whether the turn of another player was played, and who attacked us in it first.
    their_turn: Option<usize>,
    attack: Option<Deed>,
}

/// Somebody, and what they did: "blocks with Grizzly Bears".
type Deed = (usize, String);

struct Read {
    win: f64,
    saw: Glimpse,
}

struct Table<'a> {
    state: &'a GameState,
    seat: usize,
    moves: Vec<GameAction>,
    /// What was read of each of them, by deal.
    read: Vec<BTreeMap<u64, Read>>,
    scales: &'a Scales<'a>,
    began: Instant,
    stop: &'a AtomicBool,
}

/// The moves of `seat` in `state`, the best first. `hint` is what the bot would do, and
/// always among them. `going` hears of them while they are read: who leads, and then how
/// good each is. `None`: there is nothing to choose.
pub fn weigh(
    state: &GameState,
    seat: usize,
    hint: Option<&GameAction>,
    scales: &Scales,
    stop: &AtomicBool,
    going: &mut dyn FnMut(&[Weighed]),
) -> Option<Vec<Weighed>> {
    let moves = moves(state, seat, hint, scales);
    if moves.len() < 2 {
        return None;
    }
    let read = moves.iter().map(|_| BTreeMap::new()).collect();
    let mut table = Table { state, seat, moves, read, scales, began: Instant::now(), stop };
    let mut left: Vec<usize> = (0..table.moves.len()).collect();
    let mut from = 0;
    for (round, (stay, deals)) in ROUNDS.into_iter().enumerate() {
        left.truncate(stay);
        table.keep_hint(&mut left, hint);
        // A slow table spends a part of its time on each round, and so gets to the end.
        table.play(&left, from..deals, (round + 1) as f64 * 0.2, false);
        from = deals;
        left.retain(|&i| !table.read[i].is_empty());
        if left.len() < 2 || stop.load(Ordering::Relaxed) {
            return None;
        }
        table.rank(&mut left);
        if round > 0 {
            going(&table.told(&table.shown(&left, hint), false));
        }
    }
    let shown = table.shown(&left, hint);
    for part in 1..=4 {
        let deals = FRESH + TOLD * (part - 1) / 4..FRESH + TOLD * part / 4;
        table.play(&shown, deals, 0.6 + 0.1 * part as f64, true);
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        if part < 4 {
            going(&table.told(&shown, true));
        }
    }
    Some(table.told(&shown, true))
}

/// What there is to choose from, the likeliest first.
fn moves(state: &GameState, seat: usize, hint: Option<&GameAction>, scales: &Scales) -> Vec<GameAction> {
    let bot = (scales.player)();
    let w = bot.weights();
    // Two alike are one, unless it matters which of them.
    let keying = Keying { structural: true, state: true, side: true };
    let Some(menu) = decision_menu::menu_with(state, seat, &w, keying) else { return Vec::new() };
    let likely: Vec<GameAction> = match menu.kind {
        Kind::Priority => super::bot::main_phase_candidates_for_mcts(state, seat, &w).into_iter().map(|(a, _)| a).collect(),
        Kind::Attack => super::bot::attack_candidates_for_mcts(state, seat, &w).into_iter().map(GameAction::DeclareAttackers).collect(),
        Kind::Block => super::bot::block_candidates_for_mcts(state, seat, &w).into_iter().map(GameAction::DeclareBlockers).collect(),
        Kind::Prompt(_) => Vec::new(),
    };
    let key = |a: &GameAction| decision_menu::key_with(state, seat, a, keying);
    let mut keys = Vec::new();
    let mut found = Vec::new();
    for action in hint.cloned().into_iter().chain(likely).chain(menu.moves) {
        // To pass is to declare nothing.
        if matches!(action, GameAction::PassPriority) && matches!(menu.kind, Kind::Attack | Kind::Block) {
            continue;
        }
        if state.pending_decision.is_none() && !super::mistakes::is_a_choice(state, &action) {
            continue;
        }
        let key = key(&action);
        if !keys.contains(&key) {
            keys.push(key);
            found.push(action);
        }
    }
    found
}

impl Table<'_> {
    /// Play on after each of `which`, for each of `deals`, until `part` of the time is
    /// gone: each of the moves for one deal before the next deal.
    fn play(&mut self, which: &[usize], deals: std::ops::Range<u64>, part: f64, watch: bool) {
        let jobs: Vec<(usize, u64)> = deals.flat_map(|deal| which.iter().map(move |&i| (i, deal))).collect();
        let until = self.began + self.scales.time.mul_f64(part);
        let next = AtomicUsize::new(0);
        let done = Mutex::new(Vec::new());
        let (state, seat, moves) = (self.state, self.seat, &self.moves);
        let work = || {
            let player = (self.scales.player)();
            loop {
                let Some(&(i, deal)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
                if self.stop.load(Ordering::Relaxed) || Instant::now() > until {
                    return;
                }
                let mut saw = Glimpse::default();
                let mut look = |g: &GameState, who: usize, action: &GameAction| saw.see(state, seat, g, who, action);
                let win = player.chance_in(state, seat, &moves[i], deal, watch.then_some(&mut look));
                if let Some(win) = win {
                    done.lock().unwrap().push((i, deal, Read { win, saw }));
                }
            }
        };
        if self.scales.threads < 2 {
            work();
        } else {
            std::thread::scope(|scope| {
                let started = (0..self.scales.threads)
                    .filter(|_| {
                        let thread = std::thread::Builder::new().name("options".into()).stack_size(ENGINE_STACK_BYTES);
                        thread.spawn_scoped(scope, work).is_ok()
                    })
                    .count();
                if started == 0 {
                    work();
                }
            });
        }
        for (i, deal, read) in done.into_inner().unwrap() {
            self.read[i].insert(deal, read);
        }
    }

    fn is_hint(&self, i: usize, hint: Option<&GameAction>) -> bool {
        hint == Some(&self.moves[i])
    }

    fn keep_hint(&self, left: &mut Vec<usize>, hint: Option<&GameAction>) {
        if let Some(i) = (0..self.moves.len()).find(|&i| self.is_hint(i, hint))
            && !left.contains(&i)
        {
            left.push(i);
        }
    }

    /// The deals of `from` on that each of `which` was played in.
    fn shared(&self, which: &[usize], from: u64) -> Vec<u64> {
        let Some((&first, rest)) = which.split_first() else { return Vec::new() };
        let in_all = |deal: &u64| rest.iter().all(|&i| self.read[i].contains_key(deal));
        self.read[first].keys().copied().filter(|deal| *deal >= from && in_all(deal)).collect()
    }

    /// The mean of what was read of a move, in `deals` or, if there are none, in all.
    fn mean(&self, i: usize, deals: &[u64]) -> f64 {
        let of: Vec<f64> = deals.iter().filter_map(|deal| Some(self.read[i].get(deal)?.win)).collect();
        let of = if of.is_empty() { self.read[i].values().map(|read| read.win).collect() } else { of };
        of.iter().sum::<f64>() / of.len().max(1) as f64
    }

    fn rank(&self, which: &mut [usize]) {
        let deals = self.shared(which, 0);
        let means: BTreeMap<usize, f64> = which.iter().map(|&i| (i, self.mean(i, &deals))).collect();
        which.sort_by(|a, b| means[b].total_cmp(&means[a]));
    }

    /// The first of `ranked` that are worth showing, and the hint.
    fn shown(&self, ranked: &[usize], hint: Option<&GameAction>) -> Vec<usize> {
        let mut shown: Vec<usize> = Vec::new();
        for &i in ranked {
            let card = hint::action_card(&self.moves[i]);
            let alike = shown.iter().filter(|&&j| card.is_some() && hint::action_card(&self.moves[j]) == card).count();
            if shown.len() < SHOWN && alike < OF_ONE_CARD {
                shown.push(i);
            }
        }
        self.keep_hint(&mut shown, hint);
        shown
    }

    /// `which` as they are told, by the fresh deals if they were played in any.
    fn told(&self, which: &[usize], fresh: bool) -> Vec<Weighed> {
        let deals = self.shared(which, if fresh { FRESH } else { 0 });
        let mut told: Vec<(usize, f64)> = which.iter().map(|&i| (i, self.mean(i, &deals))).collect();
        told.sort_by(|a, b| b.1.total_cmp(&a.1));
        let Some(&(best, top)) = told.first() else { return Vec::new() };
        told.iter()
            .map(|&(i, win)| Weighed {
                action: self.moves[i].clone(),
                win: win as f32,
                close: i == best || top - win < CLOSE || top - win < 2.0 * self.doubt(best, i, &deals),
                then: self.then(i),
            })
            .collect()
    }

    /// How far off the difference between two moves could be: its standard error.
    fn doubt(&self, a: usize, b: usize, deals: &[u64]) -> f64 {
        let apart: Vec<f64> = deals.iter().map(|deal| self.read[a][deal].win - self.read[b][deal].win).collect();
        if apart.len() < 2 {
            return f64::INFINITY;
        }
        let n = apart.len() as f64;
        let mean = apart.iter().sum::<f64>() / n;
        (apart.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0) / n).sqrt()
    }

    /// What the others most likely do after a move: about it, and on their turn.
    fn then(&self, i: usize) -> Vec<String> {
        let saw: Vec<&Glimpse> = self.read[i].range(FRESH..).map(|(_, read)| &read.saw).collect();
        let line = |who: usize, does: &str, often: f32| {
            let often = if often < SURE { format!(" ({:.0}%)", often * 100.0) } else { String::new() };
            format!("{} {does}{often}", self.state.players[who].name)
        };
        let mut lines = Vec::new();
        let duel = self.state.players.len() == 2;
        let other = 1 - self.seat.min(1);

        let answers: Vec<&Deed> = saw.iter().filter_map(|s| s.answer.as_ref()).collect();
        let attacks = matches!(&self.moves[i], GameAction::DeclareAttackers(attacks) if !attacks.is_empty());
        let quiet = (attacks && duel && saw.len() > answers.len()).then(|| (saw.len() - answers.len(), other, "doesn't block"));
        let (times, who, does) = most(&answers).map_or((0, 0, ""), |(times, (who, does))| (times, *who, does.as_str()));
        let (times, who, does) = quiet.filter(|(more, ..)| *more > times).unwrap_or((times, who, does));
        let often = times as f32 / saw.len().max(1) as f32;
        if often >= OFTEN {
            lines.push(line(who, does, often));
        }

        // Of the games that went on as far.
        let turns = saw.iter().filter(|s| s.their_turn.is_some()).count();
        let attacks: Vec<&Deed> = saw.iter().filter_map(|s| s.attack.as_ref()).collect();
        if turns * 2 > saw.len() {
            let share = |times: usize| times as f32 / turns as f32;
            let (none, any) = (share(turns - attacks.len()), share(attacks.len()));
            match most(&attacks) {
                Some((times, (who, does))) if share(times) >= OFTEN => lines.push(line(*who, &format!("{does} on their turn"), share(times))),
                Some((_, (who, _))) if duel && any >= OFTEN => lines.push(line(*who, "attacks on their turn", any)),
                _ if duel && none > 0.5 => lines.push(line(other, "doesn't attack on their turn", none)),
                _ => {}
            }
        }
        lines
    }
}

/// What there is the most of, and how often.
fn most<'a>(deeds: &[&'a Deed]) -> Option<(usize, &'a Deed)> {
    let mut times: BTreeMap<&Deed, usize> = BTreeMap::new();
    for deed in deeds {
        *times.entry(deed).or_default() += 1;
    }
    times.into_iter().map(|(deed, n)| (n, deed)).max_by_key(|(n, deed)| (*n, std::cmp::Reverse(*deed)))
}

impl Glimpse {
    /// `who` does `action` in `g`, a game that is played on from `start`. What `seat`
    /// can't know of is told by its kind: these are the cards of one deal of many.
    fn see(&mut self, start: &GameState, seat: usize, g: &GameState, who: usize, action: &GameAction) {
        if g.same_team(who, seat) {
            return;
        }
        let known = |id: CardId| -> bool {
            start.battlefield_find(id).is_some()
                || start.stack.iter().any(|item| matches!(item, StackItem::Spell { card, .. } if card.id == id))
                || start.exile.iter().any(|card| card.id == id && !card.face_down)
                || start.players.iter().any(|p| p.graveyard.iter().chain(&p.command).any(|card| card.id == id))
        };
        let named = |id: CardId| if known(id) { name_of(start, seat, id) } else { "something new".to_string() };
        if g.turn_number == start.turn_number {
            if self.answer.is_some() {
                return;
            }
            self.answer = match action {
                GameAction::DeclareBlockers(blocks) if !blocks.is_empty() => {
                    let mut with: Vec<String> = blocks.iter().map(|(blocker, _)| named(*blocker)).collect();
                    with.sort();
                    Some(format!("blocks with {}", several(&with)))
                }
                _ if action.is_cast() => hint::action_card(action).map(|id| {
                    let kind = g.find_card_anywhere(id).map_or("a spell", |card| kind(&card.definition.card_types));
                    format!("answers with {}", if known(id) { name_of(start, seat, id) } else { kind.into() })
                }),
                _ => None,
            }
            .map(|does| (who, does));
            return;
        }
        if g.active_player_idx == seat || self.attack.is_some() {
            return;
        }
        self.their_turn.get_or_insert(g.active_player_idx);
        if let GameAction::DeclareAttackers(attacks) = action {
            let at_us = |target: &AttackTarget| match target {
                AttackTarget::Player(player) => g.same_team(*player, seat),
                AttackTarget::Planeswalker(id) => g.battlefield_find(*id).is_some_and(|card| g.same_team(card.controller, seat)),
                AttackTarget::Battle(_) => false,
            };
            let mut with: Vec<String> = attacks.iter().filter(|a| at_us(&a.target)).map(|a| named(a.attacker)).collect();
            if !with.is_empty() {
                with.sort();
                self.attack = Some((who, format!("attacks with {}", several(&with))));
            }
        }
    }
}

fn kind(types: &[CardType]) -> &'static str {
    [
        (CardType::Creature, "a creature"),
        (CardType::Instant, "an instant"),
        (CardType::Sorcery, "a sorcery"),
        (CardType::Planeswalker, "a planeswalker"),
        (CardType::Enchantment, "an enchantment"),
        (CardType::Artifact, "an artifact"),
    ]
    .into_iter()
    .find_map(|(one, said)| types.contains(&one).then_some(said))
    .unwrap_or("a spell")
}

// ── Asked for in a match ─────────────────────────────────────────────────────

/// Builds who plays on from a position, for [`Scales::player`].
pub type PlayerFactory = fn(&GameState) -> MctsBot;

static PLAYER: OnceLock<PlayerFactory> = OnceLock::new();

/// Register who plays on. Without one it is the plain search's own.
pub fn set_player(factory: PlayerFactory) {
    let _ = PLAYER.set(factory);
}

pub(super) fn player(state: &GameState) -> MctsBot {
    match PLAYER.get() {
        Some(factory) => factory(state),
        None if state.players.len() > 2 => MctsBot::new(MctsConfig::for_pod(256)),
        None => MctsBot::new(MctsConfig::default()),
    }
}

/// As long as it may take, beside the hint.
const TIME: Duration = Duration::from_secs(6);

/// The moves being weighed for a seat.
pub struct Job {
    stamp: u64,
    stop: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Stop what is about a position that has gone by.
pub fn cancel_stale(jobs: &mut [Option<Job>], state: &GameState) {
    if jobs.iter().any(Option::is_some) {
        let now = hint::state_stamp(state);
        jobs.iter_mut().for_each(|job| drop(job.take_if(|job| job.stamp != now)));
    }
}

fn nothing(note: &str) -> ServerMsg {
    ServerMsg::Options { options: Vec::new(), done: true, note: note.into() }
}

/// `seat` asked for its moves: they come as [`ServerMsg::Options`], a few times over as
/// more is known.
pub fn request(
    jobs: &mut [Option<Job>],
    hints: &mut [Option<HintJob>],
    state: &GameState,
    seat: usize,
    seat_tx: &[Option<std::sync::mpsc::Sender<ServerMsg>>],
) {
    let Some(tx) = seat_tx.get(seat).and_then(Option::as_ref).cloned() else { return };
    let advice = match hint::quietly(hints, state, seat, seat_tx) {
        Ok(advice) => advice,
        Err(note) => {
            let _ = tx.send(nothing(note));
            return;
        }
    };
    let stamp = hint::state_stamp(state);
    if jobs[seat].as_ref().is_some_and(|job| job.stamp == stamp && Arc::strong_count(&job.stop) > 1) {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    jobs[seat] = Some(Job { stamp, stop: stop.clone() });
    let state = state.clone();
    aside(move |threads, time| {
        let hint = advice.wait(&stop);
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let tell = |options: &[Weighed], done: bool| {
            let view = |one: &Weighed| OptionView {
                label: say(&state, seat, &one.action),
                card: hint::action_card(&one.action),
                win: one.win,
                close: one.close,
                hint: hint.as_ref() == Some(&one.action),
                then: one.then.clone(),
            };
            let _ = tx.send(ServerMsg::Options { options: options.iter().map(view).collect(), done, note: String::new() });
        };
        let scales = Scales { player: &|| player(&state), threads, time };
        match weigh(&state, seat, hint.as_ref(), &scales, &stop, &mut |options| tell(options, false)) {
            Some(options) => tell(&options, true),
            None if stop.load(Ordering::Relaxed) => {}
            None => drop(tx.send(nothing("there is only one thing to do"))),
        }
    });
}

/// Do `work` beside the match, with as many threads and as much time as it may take; where
/// there is only the one thread, at once.
pub(super) fn aside(work: impl FnOnce(usize, Duration) + Send + 'static) {
    if super::steps::stepping() {
        work(1, TIME);
        return;
    }
    // Half of the machine, and the rest is for what is on the screen.
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4));
    let thread = std::thread::Builder::new().name("options".into()).stack_size(ENGINE_STACK_BYTES);
    let _ = thread.spawn(move || work(threads, TIME));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::game::Target;
    use crate::server::{Bot, HeuristicBot};

    fn board(text: &str) -> GameState {
        let mut state = Board::read(text).unwrap().deal().unwrap();
        state.players[1].name = "Bob".into();
        state
    }

    fn weighed(state: &GameState, hint: Option<&GameAction>) -> Option<Vec<Weighed>> {
        let player = || MctsBot::new(MctsConfig { horizon_turns: 3, search_threads: 1, ..MctsConfig::default() });
        let scales = Scales { player: &player, threads: 2, time: Duration::from_secs(20) };
        weigh(state, 0, hint, &scales, &AtomicBool::new(false), &mut |_| {})
    }

    /// The spell that wins is first, by far, and never thrice; what the hint says is
    /// there whatever it is worth.
    #[test]
    fn the_last_points_come_first() {
        let state = board("You: 2 life\n3 Mountain\nHand\n1 Lightning Bolt\nOpponent: 3 life\n3 Forest\n3 Grizzly Bears\n1 Craw Wurm");
        let pass = GameAction::PassPriority;
        let options = weighed(&state, Some(&pass)).unwrap();
        let said: Vec<String> = options.iter().map(|one| say(&state, 0, &one.action)).collect();
        assert_eq!(said[0], "cast Lightning Bolt on Bob", "{options:?}");
        assert!(options[0].win > 0.95 && options[0].close);
        assert!(options[1].win < options[0].win - 0.2 && !options[1].close, "{options:?}");
        assert!(options.iter().any(|one| one.action == pass), "{said:?}");
        let bolts = said.iter().filter(|s| s.contains("Lightning Bolt")).count();
        assert_eq!(bolts, OF_ONE_CARD, "{said:?}");
        assert!(weighed(&board("You: 20 life\n1 Forest\nOpponent: 20 life\n1 Forest"), None).is_none(), "nothing to choose");
    }

    /// An attack tells who blocks, and staying home who comes.
    #[test]
    fn what_the_others_do_is_told() {
        let mut state = board("You: 20 life\n3 Forest\n1 Craw Wurm\nOpponent: 3 life\n6 Forest\n1 Grizzly Bears");
        while state.step != crate::game::TurnStep::DeclareAttackers {
            state.perform_action(GameAction::PassPriority).unwrap();
        }
        let options = weighed(&state, None).unwrap();
        let said: Vec<(String, Vec<String>)> = options.iter().map(|one| (say(&state, 0, &one.action), one.then.clone())).collect();
        assert_eq!(said[0].0, "attack with Craw Wurm", "{said:?}");
        // Each time, so it isn't said how often.
        assert!(said[0].1.iter().any(|line| line == "Bob blocks with Grizzly Bears"), "{said:?}");
        assert!(said.iter().any(|(what, _)| what == "not attack"), "{said:?}");
    }

    /// A card out of a hand is told by its kind, since it is from one deal of many.
    #[test]
    fn what_cant_be_known_is_not_named() {
        let mut start = board("You: 20 life\n3 Forest\nHand\n1 Grizzly Bears\nOpponent: 20 life\n6 Island\n1 Snapcaster Mage");
        let hidden = start.add_card_to_hand(1, crate::catalog::counterspell());
        let cast = GameAction::CastSpell { card_id: hidden, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
        let mut saw = Glimpse::default();
        saw.see(&start, 0, &start, 0, &cast);
        assert!(saw.answer.is_none(), "our own move is no answer");
        saw.see(&start, 0, &start, 1, &cast);
        assert_eq!(saw.answer, Some((1, "answers with an instant".into())));

        let mage = start.battlefield.iter().find(|c| c.definition.name == "Snapcaster Mage").unwrap().id;
        let mut later = start.clone();
        later.turn_number += 1;
        later.active_player_idx = 1;
        let new = later.add_card_to_battlefield(1, crate::catalog::serra_angel());
        let attack = |ids: &[CardId]| {
            let at = |attacker: &CardId| crate::game::Attack { attacker: *attacker, target: AttackTarget::Player(0) };
            GameAction::DeclareAttackers(ids.iter().map(at).collect())
        };
        saw.see(&start, 0, &later, 1, &attack(&[mage, new]));
        assert_eq!(saw.attack, Some((1, "attacks with Snapcaster Mage and something new".into())));
        assert_eq!(saw.their_turn, Some(1));
    }

    /// The hint is one of them, for a bot that has one.
    #[test]
    fn the_hint_is_among_them() {
        let state = board("You: 20 life\n4 Forest\nHand\n1 Grizzly Bears\n1 Craw Wurm\n1 Forest\nOpponent: 20 life\n3 Forest\n1 Grizzly Bears");
        let hint = HeuristicBot::new().next_action(&state, 0).unwrap();
        let options = weighed(&state, Some(&hint)).unwrap();
        assert!(options.len() > 1 && options.len() <= SHOWN + 1);
        assert!(options.iter().any(|one| one.action == hint));
        assert!(options.windows(2).all(|two| two[0].win >= two[1].win), "{options:?}");
    }
}
