//! Where a match waits.
//!
//! A match has a thread to itself, and so has each connection that feeds it
//! ([`forward`]): it waits by blocking ([`next`]). A browser has no thread to
//! give away. There the same match is a [`SteppedMatch`]: it plays until it has
//! to wait, hands the thread back, and goes on when it is next asked to. What
//! would be the other threads are looked at each time it does.
//!
//! Hence the match is an `async fn`, with nothing else async about it: on a
//! thread of its own ([`run_here`]) none of its waits is ever pending.

use std::cell::RefCell;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use web_time::Instant;

use super::{MatchOptions, MatchOutcome, SeatChannel, SeatOccupant};
use crate::game::GameState;

/// Passes on what has come in; `false` when nothing more will.
type Pump = Box<dyn FnMut() -> bool>;

/// What a match that is played in steps leaves behind while it isn't.
#[derive(Default)]
struct Steps {
    pumps: Vec<Pump>,
    /// Why it handed the thread back.
    rest: Option<Rest>,
}

#[derive(Clone, Copy)]
enum Rest {
    /// Something happened, and it could go on at once.
    Moved,
    /// Nothing to do before a message comes, or this.
    Until(Option<Instant>),
}

thread_local! {
    /// The match this thread is playing a step of.
    static STEPS: RefCell<Option<Steps>> = const { RefCell::new(None) };
}

/// Whether the match on this thread is played in steps, and may not block.
pub(super) fn stepping() -> bool {
    STEPS.with_borrow(Option::is_some)
}

fn rest(rest: Rest) {
    STEPS.with_borrow_mut(|steps| {
        if let Some(steps) = steps {
            steps.rest = Some(rest);
        }
    });
}

/// Hand each message of `rx` to `pass` until that says `false`; if `rx` is
/// closed first, call `gone`. Beside the match: on a thread, or in its steps.
pub(super) fn forward<T: Send + 'static>(
    rx: Receiver<T>,
    mut pass: impl FnMut(T) -> bool + Send + 'static,
    gone: impl FnOnce() + Send + 'static,
) {
    if !stepping() {
        std::thread::spawn(move || {
            while let Ok(msg) = rx.recv() {
                if !pass(msg) {
                    return;
                }
            }
            gone();
        });
        return;
    }
    let mut gone = Some(gone);
    let pump: Pump = Box::new(move || {
        loop {
            match rx.try_recv() {
                Ok(msg) => {
                    if !pass(msg) {
                        return false;
                    }
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {
                    if let Some(gone) = gone.take() {
                        gone();
                    }
                    return false;
                }
            }
        }
    });
    STEPS.with_borrow_mut(|steps| steps.as_mut().expect("it is stepping").pumps.push(pump));
}

fn pump() {
    let take = |steps: &mut Option<Steps>| steps.as_mut().map(|s| std::mem::take(&mut s.pumps));
    let mut pumps = STEPS.with_borrow_mut(take).unwrap_or_default();
    pumps.retain_mut(|pump| pump());
    STEPS.with_borrow_mut(|steps| {
        if let Some(steps) = steps {
            pumps.append(&mut steps.pumps);
            steps.pumps = pumps;
        }
    });
}

/// The next message, or why there is none: `wait` has passed (never, without
/// one), or nobody is left to send any.
pub(super) async fn next<T>(rx: &Receiver<T>, wait: Option<Duration>) -> Result<T, RecvTimeoutError> {
    if !stepping() {
        return match wait {
            Some(wait) => rx.recv_timeout(wait),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
    }
    let until = wait.map(|wait| Instant::now() + wait);
    poll_fn(|_| {
        pump();
        match rx.try_recv() {
            Ok(msg) => Poll::Ready(Ok(msg)),
            Err(TryRecvError::Disconnected) => Poll::Ready(Err(RecvTimeoutError::Disconnected)),
            Err(TryRecvError::Empty) if until.is_some_and(|at| Instant::now() >= at) => {
                Poll::Ready(Err(RecvTimeoutError::Timeout))
            }
            Err(TryRecvError::Empty) => {
                rest(Rest::Until(until));
                Poll::Pending
            }
        }
    })
    .await
}

/// Between two things a match does by itself: in steps, the thread goes back
/// for a moment, so that what the match says is seen before it is through, and
/// what a player says meanwhile counts as said now.
pub(super) async fn breathe() {
    let mut rested = !stepping();
    poll_fn(|_| {
        if rested {
            return Poll::Ready(());
        }
        rested = true;
        rest(Rest::Moved);
        Poll::Pending
    })
    .await;
    if stepping() {
        pump();
    }
}

/// Play `game` to its end on this thread, which it may block.
pub(super) fn run_here<T>(game: impl Future<Output = T>) -> T {
    match std::pin::pin!(game).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(outcome) => outcome,
        Poll::Pending => unreachable!("a match with a thread to itself blocks it"),
    }
}

/// What came of a [`SteppedMatch::step`].
#[derive(Debug)]
pub enum Step {
    Over(MatchOutcome),
    /// Something happened, and there is more to come.
    Moved,
    /// It has nothing to do until a message comes, or for this long.
    Waits(Option<Duration>),
}

/// A match played a step at a time, by a thread that has other things to do.
/// There is a browser's worker behind it, or a test.
pub struct SteppedMatch {
    game: Pin<Box<dyn Future<Output = MatchOutcome>>>,
    steps: Steps,
}

impl SteppedMatch {
    /// See [`super::run_match_with`].
    pub fn new(state: GameState, occupants: Vec<SeatOccupant>, spectators: Vec<SeatChannel>, options: MatchOptions) -> Self {
        Self { game: Box::pin(super::run(state, occupants, spectators, options)), steps: Steps::default() }
    }

    /// Go on until there is something to wait for or to see. Not after
    /// [`Step::Over`].
    pub fn step(&mut self) -> Step {
        STEPS.set(Some(std::mem::take(&mut self.steps)));
        let polled = self.game.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        self.steps = STEPS.take().unwrap_or_default();
        match (polled, self.steps.rest.take()) {
            (Poll::Ready(outcome), _) => Step::Over(outcome),
            (Poll::Pending, Some(Rest::Until(at))) => {
                Step::Waits(at.map(|at| at.saturating_duration_since(Instant::now())))
            }
            (Poll::Pending, _) => Step::Moved,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::cube::{CardFactory, card_arc};
    use crate::game::GameAction;
    use crate::net::{ClientMsg, ServerMsg};
    use crate::player::Player;
    use crate::server::{ClientChannel, HeuristicBot, seat_pair};

    /// Played in steps on one thread, a game with a bot is a whole game: the
    /// player hears of each thing as it happens and is waited for, and the
    /// match ends when they leave.
    #[test]
    fn a_match_can_be_played_on_a_thread_that_may_not_block() {
        let (seat, ClientChannel { tx, rx }) = seat_pair();
        let occupants = vec![SeatOccupant::Human(seat), SeatOccupant::Bot(Box::new(HeuristicBot::new()))];
        // Decks that ask nothing of a player but whether to keep: until its second
        // turn, after which it would have to discard.
        let mut state = GameState::new(vec![Player::new(0, "A"), Player::new(1, "B")]);
        for i in 0..120 {
            let card: CardFactory = if i / 2 % 2 == 0 { catalog::forest } else { catalog::grizzly_bears };
            state.add_card_to_library(i % 2, card_arc(card));
        }
        let mut game = SteppedMatch::new(state, occupants, vec![], MatchOptions::default());
        let (mut moves, mut asked, mut turn) = (0, 0, 0);
        // The last thing seen, until it is answered.
        let mut view = None;
        for _ in 0..20_000 {
            let step = game.step();
            let mut seen = false;
            while let Ok(msg) = rx.try_recv() {
                if let ServerMsg::View(v) | ServerMsg::Update { view: v, .. } = msg {
                    (view, seen) = (Some(v), true);
                }
            }
            match step {
                Step::Over(outcome) => panic!("over while its player is here: {outcome:?}"),
                Step::Moved => {
                    moves += 1;
                    assert!(seen, "a move is seen before the next one is made");
                }
                Step::Waits(_) => {
                    asked += 1;
                    let state = view.take().map(|v| (v.turn, v.pending_decision.is_some()));
                    let Some((at, decision)) = state else { continue };
                    turn = at;
                    if turn >= 3 {
                        break;
                    }
                    let action = if decision {
                        GameAction::SubmitDecision(crate::decision::DecisionAnswer::Keep)
                    } else {
                        GameAction::PassPriority
                    };
                    tx.send(ClientMsg::SubmitAction(action)).unwrap();
                }
            }
        }
        assert!(turn >= 3 && moves > 3 && asked > 3, "turn {turn}, {moves} moves, asked {asked} times");
        drop((tx, rx));
        let left = (0..100).find_map(|_| match game.step() {
            Step::Over(outcome) => Some(outcome),
            _ => None,
        });
        assert!(left.is_some(), "nobody is left to play");
        assert!(!stepping(), "and the thread is as it was");
    }
}
