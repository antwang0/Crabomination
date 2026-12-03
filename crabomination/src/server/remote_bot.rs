//! A bot seat run on a player's machine instead of the server's.
//!
//! The lobby lets a member volunteer to run a bot seat
//! (`ClientMsg::ConfigureBot { run_here: true }`). In the match that seat is
//! a [`RemoteBot`]: a [`Bot`] the actor polls like any other, which, when
//! its seat must act, sends the volunteer a [`ServerMsg::BotTurn`] and
//! answers `None` ("nothing yet") until the volunteer's
//! `ClientMsg::BotAnswer` arrives. The answer comes in through the match's
//! own inbox, so the actor never blocks on a volunteer: it hands the answer
//! to the seat's [`RemoteBotHandle`] and the next poll returns it.
//!
//! What the volunteer sees: the state redealt by
//! [`determinize_hidden`](super::bot::determinize_hidden) from the bot
//! seat's side, which is what a search on the server starts from anyway.
//! Every other seat's hand is mixed back into its library and redealt, and
//! the bot's own library is shuffled, so the volunteer learns the bot's hand
//! and the other seats' unseen card pools (as the bot does), never another
//! player's hand or anyone's library order. Running a bot is trusted: the
//! volunteer can see the bot's hand and could answer for it however they
//! like. `CRAB_VOLUNTEER_BOTS=0` turns volunteering off on a server.
//!
//! The server plays the seat itself ([`RemoteBot::fallback`]) when:
//! - the volunteer has left the match (until they reconnect);
//! - an answer takes longer than `CRAB_REMOTE_BOT_TIMEOUT_SECS` (default
//!   60): that decision only, and a late answer is dropped;
//! - the volunteer's bot had no move (`action: None`);
//! - an answer did not change the game (rejected as illegal, e.g. one that
//!   named a hidden card the redeal moved): asked the same position again,
//!   the server decides it rather than asking forever.

use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crate::game::{GameAction, GameState};
use crate::net::{BotKind, LobbyFormat, ServerMsg};

use super::Bot;

/// How long a volunteer may think about one move: `CRAB_REMOTE_BOT_TIMEOUT_SECS`
/// (default 60, at least 1). Generous because a debug-built client searches
/// far slower than the README's half a second.
fn answer_timeout() -> Duration {
    let secs = std::env::var("CRAB_REMOTE_BOT_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(60)
        .max(1);
    Duration::from_secs(secs)
}

/// What the actor and the bot share.
#[derive(Default)]
struct Shared {
    /// The volunteer's connection; `None` while they are out of the match.
    tx: Option<mpsc::Sender<ServerMsg>>,
    /// The latest answer delivered, `(request, action)`.
    answer: Option<(u64, Option<GameAction>)>,
    /// When the request out gives up, for the actor's wait.
    deadline: Option<Instant>,
}

/// The actor's side of a [`RemoteBot`]: routes the volunteer's answers in
/// and their comings and goings, and says when to wake for a timeout.
#[derive(Clone)]
pub(crate) struct RemoteBotHandle {
    shared: Arc<Mutex<Shared>>,
    runner_seat: usize,
}

impl RemoteBotHandle {
    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The match seat of the player running this bot.
    pub(crate) fn runner_seat(&self) -> usize {
        self.runner_seat
    }

    /// The volunteer is (back) in the match on `tx`.
    pub(crate) fn attach(&self, tx: mpsc::Sender<ServerMsg>) {
        self.lock().tx = Some(tx);
    }

    /// The volunteer left: the server plays the seat until they return.
    pub(crate) fn detach(&self) {
        let mut shared = self.lock();
        shared.tx = None;
        shared.deadline = None;
    }

    /// The volunteer's answer to `request`.
    pub(crate) fn deliver(&self, request: u64, action: Option<GameAction>) {
        self.lock().answer = Some((request, action));
    }

    /// When the request out times out, if one is out.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.lock().deadline
    }
}

/// The request out: its id, the hash of the state it carried, and when it
/// gives up.
struct Outstanding {
    id: u64,
    hash: u64,
    deadline: Instant,
}

/// A bot seat whose moves come from a volunteer's client. See the module
/// docs.
pub struct RemoteBot {
    kind: BotKind,
    format: LobbyFormat,
    shared: Arc<Mutex<Shared>>,
    runner_seat: usize,
    /// Plays the seat whenever the volunteer can't (module docs).
    fallback: Box<dyn Bot>,
    /// A bot of `kind`, for the seat flags the engine reads
    /// ([`Bot::push_seat_flags`]) when `fallback` is not one.
    flags: Option<Box<dyn Bot>>,
    next_request: u64,
    outstanding: Option<Outstanding>,
    /// The state hash of the request whose answer was handed out last.
    answered: Option<u64>,
    /// A take-back happened since the last request.
    rewound: bool,
    timeout: Duration,
}

impl RemoteBot {
    /// A `kind` bot for a `format` match, run by the player in match seat
    /// `runner_seat`. `fallback` plays when they can't; `flags`, when
    /// `fallback` is not a `kind` bot, supplies the seat flags.
    pub fn new(
        kind: BotKind,
        format: LobbyFormat,
        runner_seat: usize,
        fallback: Box<dyn Bot>,
        flags: Option<Box<dyn Bot>>,
    ) -> Self {
        Self {
            kind,
            format,
            shared: Arc::default(),
            runner_seat,
            fallback,
            flags,
            next_request: 0,
            outstanding: None,
            answered: None,
            rewound: false,
            timeout: answer_timeout(),
        }
    }

    /// How long the runner may think about one move.
    #[cfg(test)]
    pub(crate) fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub(crate) fn handle(&self) -> RemoteBotHandle {
        RemoteBotHandle { shared: Arc::clone(&self.shared), runner_seat: self.runner_seat }
    }

    /// Give this decision to the fallback, forgetting any request out.
    fn fall_back(&mut self, shared: &mut Shared, state: &GameState, seat: usize) -> Option<GameAction> {
        self.outstanding = None;
        self.answered = None;
        shared.deadline = None;
        self.fallback.next_action(state, seat)
    }
}

/// The state `seat` may know, as JSON, with its hash.
fn redacted_json(state: &GameState, seat: usize) -> Option<(String, u64)> {
    use std::hash::{Hash, Hasher};
    let mut view = state.clone();
    // A fixed salt: the same position redeals the same way, so asking it
    // again is recognisable by hash.
    super::bot::determinize_hidden(&mut view, seat, 0);
    let json = serde_json::to_string(&view)
        .inspect_err(|e| eprintln!("remote bot: can't send seat {seat}'s position ({e}); the server plays it"))
        .ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    json.hash(&mut hasher);
    Some((json, hasher.finish()))
}

impl Bot for RemoteBot {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        let shared = Arc::clone(&self.shared);
        let mut shared = shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.is_game_over() || super::expected_actor(state, &GameAction::PassPriority) != seat {
            // The last answer was played and the turn moved on: stop the
            // actor's re-poll (below).
            if self.answered.take().is_some() {
                shared.deadline = None;
            }
            return None;
        }
        let Some(tx) = shared.tx.clone() else {
            return self.fall_back(&mut shared, state, seat);
        };
        if let Some(out) = &self.outstanding {
            let (id, hash, deadline) = (out.id, out.hash, out.deadline);
            if let Some((_, action)) = shared.answer.take_if(|(request, _)| *request == id) {
                self.outstanding = None;
                shared.deadline = None;
                match action {
                    Some(action) => {
                        // Wake the actor at once to poll again: a rejected
                        // answer leaves nothing else to wake it, and the
                        // re-poll sees the same position and falls back.
                        self.answered = Some(hash);
                        shared.deadline = Some(Instant::now());
                        return Some(action);
                    }
                    None => return self.fall_back(&mut shared, state, seat),
                }
            }
            if Instant::now() < deadline {
                return None;
            }
            eprintln!(
                "remote bot: seat {seat}'s runner took over {}s; the server decides this move",
                self.timeout.as_secs()
            );
            return self.fall_back(&mut shared, state, seat);
        }
        let Some((json, hash)) = redacted_json(state, seat) else {
            return self.fall_back(&mut shared, state, seat);
        };
        // The last answer left the position as it was: it was rejected.
        if self.answered.take() == Some(hash) {
            return self.fall_back(&mut shared, state, seat);
        }
        let id = self.next_request;
        self.next_request += 1;
        let msg = ServerMsg::BotTurn {
            seat,
            request: id,
            kind: self.kind,
            format: self.format,
            rewound: std::mem::take(&mut self.rewound),
            state: json,
        };
        if tx.send(msg).is_err() {
            shared.tx = None;
            return self.fall_back(&mut shared, state, seat);
        }
        let deadline = Instant::now() + self.timeout;
        self.outstanding = Some(Outstanding { id, hash, deadline });
        shared.deadline = Some(deadline);
        None
    }

    fn push_seat_flags(&self, player: &mut crate::player::Player) {
        self.flags.as_ref().unwrap_or(&self.fallback).push_seat_flags(player);
    }

    fn rewound(&mut self) {
        let mut shared = self.shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        shared.answer = None;
        shared.deadline = None;
        drop(shared);
        self.outstanding = None;
        self.answered = None;
        self.rewound = true;
        self.fallback.rewound();
    }
}
