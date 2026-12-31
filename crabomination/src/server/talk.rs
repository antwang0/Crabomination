//! What the people at a table say to each other: the match relays each line to
//! everyone ([`ServerMsg::Chat`]), no faster than anyone can read ([`Pace`]).
//! A quick reaction is a line like any other, which the client writes for you.
//!
//! With [`MatchOptions::talk_after`](super::MatchOptions) the players can go
//! on once the match is over, for the "good game" after the last blow. The
//! match itself has ended by then: its outcome is out, and its players may be
//! back at their table.

use std::collections::VecDeque;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use web_time::Instant;

use crate::net::{ClientMsg, ServerMsg};

use super::{Inbox, sanitize_chat};

/// How long the players can talk after a match.
pub const TALK_FOR: Duration = Duration::from_secs(120);

/// No more lines than this from one player in [`PACE_OVER`].
const PACE: usize = 6;
const PACE_OVER: Duration = Duration::from_secs(10);

/// What someone hears whose line went nowhere.
pub(super) const TOO_FAST: &str = "That was too much at once, and nobody got it. Wait a few seconds.";

/// When one player last spoke.
#[derive(Default)]
pub(super) struct Pace(VecDeque<Instant>);

impl Pace {
    /// Whether they may say something `now`. A line that may not be said
    /// doesn't count, so waiting always helps.
    pub(super) fn allows(&mut self, now: Instant) -> bool {
        while self.0.front().is_some_and(|said| now.duration_since(*said) >= PACE_OVER) {
            self.0.pop_front();
        }
        let ok = self.0.len() < PACE;
        if ok {
            self.0.push_back(now);
        }
        ok
    }
}

/// Someone who watches a match.
pub(super) struct Watching {
    pub(super) id: u64,
    /// Empty for one in this process, who watches a game of bots.
    pub(super) name: String,
    pub(super) pace: Pace,
}

/// Talk after the match.
pub struct After {
    /// [`TALK_FOR`], but for tests.
    pub lasts: Duration,
    /// For each seat, dropped when its connection is: whoever holds the other
    /// ends knows who is still here.
    pub here: Vec<Arc<()>>,
}

/// A match's connections, which outlive it by as long as its players talk.
pub(super) struct Room {
    pub(super) names: Vec<String>,
    /// `None` for a bot.
    pub(super) seat_tx: Vec<Option<mpsc::Sender<ServerMsg>>>,
    /// Who watches, in `spectator_tx`'s order.
    pub(super) watchers: Vec<Watching>,
    pub(super) spectator_tx: Vec<mpsc::Sender<ServerMsg>>,
    pub(super) inbox: mpsc::Receiver<Inbox>,
    /// The generation of each seat's connection, one more with each reattach.
    pub(super) seat_epoch: Vec<u64>,
    /// Whether a player's connection is up. Never for a bot.
    pub(super) connected: Vec<bool>,
    pub(super) pace: Vec<Pace>,
}

impl Room {
    pub(super) fn new(names: Vec<String>, inbox: mpsc::Receiver<Inbox>) -> Self {
        let n = names.len();
        Self {
            names,
            seat_tx: Vec::with_capacity(n),
            watchers: Vec::new(),
            spectator_tx: Vec::new(),
            inbox,
            seat_epoch: vec![0; n],
            connected: vec![false; n],
            pace: (0..n).map(|_| Pace::default()).collect(),
        }
    }

    /// Go on with nothing but the talk, on a thread of its own, if there is
    /// anyone to talk to. Who only watched is let go.
    pub(super) fn go_on(mut self, after: After) {
        self.spectator_tx.clear();
        if self.people() > 1 {
            let _ = thread::Builder::new().name("crab-talk".into()).spawn(move || self.talk(after));
        }
    }

    fn people(&self) -> usize {
        self.connected.iter().filter(|here| **here).count()
    }

    fn talk(mut self, after: After) {
        let until = Instant::now() + after.lasts;
        let mut here: Vec<Option<Arc<()>>> = after.here.into_iter().map(Some).collect();
        while self.people() > 1 {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            match self.inbox.recv_timeout(left) {
                Ok(Inbox::FromSeat(seat, ClientMsg::Chat { text }, _)) => {
                    if let (Some(name), Some(pace)) = (self.names.get(seat), self.pace.get_mut(seat)) {
                        let back = self.seat_tx[seat].as_ref();
                        say(seat, name, &text, pace, back, &self.seat_tx, &[]);
                    }
                }
                Ok(Inbox::Disconnected(seat, epoch)) if self.seat_epoch.get(seat) == Some(&epoch) => {
                    self.connected[seat] = false;
                    self.seat_tx[seat] = None;
                    if let Some(here) = here.get_mut(seat) {
                        *here = None;
                    }
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }
}

/// `seat` says `text`, or someone who watches
/// ([`SPECTATOR_SEAT`](crate::net::SPECTATOR_SEAT)): everyone gets it, cleaned
/// up. `back` leads to whoever it is.
pub(super) fn say(
    seat: usize,
    name: &str,
    text: &str,
    pace: &mut Pace,
    back: Option<&mpsc::Sender<ServerMsg>>,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    let Some(text) = sanitize_chat(text) else { return };
    if !pace.allows(Instant::now()) {
        if let Some(tx) = back {
            let _ = tx.send(ServerMsg::Notice { text: TOO_FAST.into() });
        }
        return;
    }
    let msg = ServerMsg::Chat { seat, name: name.to_string(), text };
    for tx in seat_tx.iter().flatten().chain(spectator_tx) {
        let _ = tx.send(msg.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GameAction;
    use crate::server::tests::{next_where, two_player_game};
    use crate::server::{ClientChannel, MatchOptions, SeatOccupant, run_match_with, seat_pair};

    #[test]
    fn a_flood_stops_and_waiting_helps() {
        let mut pace = Pace::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert!((0..PACE as u64).all(|i| pace.allows(at(i * 100))));
        assert!((0..50).all(|i| !pace.allows(at(1_000 + i * 100))), "one too many, however often it is tried");
        assert!(pace.allows(at(10_000)), "the first line is old enough");
        assert!(!pace.allows(at(10_050)), "the second isn't");
        assert!(pace.allows(at(10_100)));
    }

    fn chat(c: &ClientChannel, text: &str) {
        c.tx.send(ClientMsg::Chat { text: text.into() }).unwrap();
    }

    fn hears(c: &ClientChannel) -> (usize, String) {
        match next_where(c, |m| matches!(m, ServerMsg::Chat { .. })) {
            ServerMsg::Chat { seat, text, .. } => (seat, text),
            _ => unreachable!(),
        }
    }

    /// A duel that `lasts` a while longer, just after seat 0 conceded it, and
    /// what tells who is still here.
    fn conceded(lasts: Duration) -> (Vec<ClientChannel>, Vec<std::sync::Weak<()>>) {
        let (occupants, clients): (Vec<_>, Vec<_>) =
            (0..2).map(|_| seat_pair()).map(|(s, c)| (SeatOccupant::Human(s), c)).unzip();
        let here = vec![Arc::new(()), Arc::new(())];
        let weak = here.iter().map(Arc::downgrade).collect();
        let options = MatchOptions { talk_after: Some(After { lasts, here }), ..MatchOptions::default() };
        let game = thread::spawn(move || run_match_with(two_player_game(), occupants, vec![], options));
        clients[0].tx.send(ClientMsg::SubmitAction(GameAction::Concede)).unwrap();
        for c in &clients {
            next_where(c, |m| matches!(m, ServerMsg::MatchOver { .. }));
        }
        assert_eq!(game.join().unwrap().winner, Some(Some(1)), "the outcome doesn't wait for the talk");
        (clients, weak)
    }

    /// Losing by conceding left no way to say "good game": the match closed
    /// everyone's connection the moment it was over.
    #[test]
    fn the_players_can_talk_after_the_match() {
        let (mut clients, here) = conceded(Duration::from_secs(60));
        // One after the other: two connections have no order between them.
        for (seat, text) in ["Good game!", "Thanks!"].into_iter().enumerate() {
            chat(&clients[seat], text);
            for c in &clients {
                assert_eq!(hears(c), (seat, text.to_string()));
            }
        }
        assert!(here.iter().all(|h| h.strong_count() == 1), "both still count as connected");
        // With one of them gone there is nobody to talk to.
        clients.remove(0);
        assert!(clients[0].rx.recv_timeout(Duration::from_secs(10)).is_err_and(|e| e == mpsc::RecvTimeoutError::Disconnected));
        assert!(here.iter().all(|h| h.strong_count() == 0));
    }

    #[test]
    fn the_talk_comes_to_an_end() {
        let (clients, _) = conceded(Duration::from_millis(50));
        for c in &clients {
            assert!(c.rx.recv_timeout(Duration::from_secs(10)).is_err_and(|e| e == mpsc::RecvTimeoutError::Disconnected));
        }
    }

    #[test]
    fn a_flood_in_a_match_reaches_nobody_else() {
        let (occupants, clients): (Vec<_>, Vec<_>) =
            (0..2).map(|_| seat_pair()).map(|(s, c)| (SeatOccupant::Human(s), c)).unzip();
        let game = thread::spawn(move || run_match_with(two_player_game(), occupants, vec![], MatchOptions::default()));
        for i in 0..PACE + 3 {
            chat(&clients[0], &format!("line {i}"));
        }
        next_where(&clients[0], |m| matches!(m, ServerMsg::Notice { text } if text == TOO_FAST));
        chat(&clients[1], "Shh");
        let heard: Vec<_> = std::iter::from_fn(|| Some(hears(&clients[1]))).take_while(|(seat, _)| *seat == 0).collect();
        assert_eq!(heard.len(), PACE);
        drop(clients);
        game.join().unwrap();
    }
}
