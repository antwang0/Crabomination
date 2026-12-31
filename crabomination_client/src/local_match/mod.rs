//! A match this program runs itself: against bots, or watched.
//!
//! It is a [`LocalMatch`], which says everything about it, and [`start`] seats
//! the player at it. Here it has a thread to itself. A browser has none, and
//! has it played in a worker ([`browser`]), which is told the same.

use bevy::prelude::*;
use crabomination::game::GameState;
use crabomination::server::Bot;
#[cfg(not(target_arch = "wasm32"))]
use crabomination::server::Resumed;
#[cfg(not(target_arch = "wasm32"))]
use crabomination::server::game_record::Journal;
use serde::{Deserialize, Serialize};

use crate::lesson::table::PracticeBot;
use crate::menu::{BotStrength, local_bot};

pub(crate) mod broken;
#[cfg(target_arch = "wasm32")]
pub(crate) mod browser;

/// What is played, and by whom.
#[derive(Serialize, Deserialize)]
pub(crate) struct LocalMatch {
    pub(crate) state: GameState,
    /// The player's; all the others are the bots'. `None` to watch.
    pub(crate) seat: Option<usize>,
    pub(crate) bots: Bots,
}

/// Which bots play.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Bots {
    /// Those of the menu ([`local_bot`]).
    Local { fra: bool, limited: bool, strength: BotStrength },
    /// A lesson's.
    Practice(crate::lesson::Kind),
}

impl Bots {
    /// The menu's, for a game that is `limited` or not.
    pub(crate) fn local(state: &GameState, limited: bool, strength: BotStrength) -> Self {
        Bots::Local { fra: crabomination::fra_mode::is_fra_game(state), limited, strength }
    }

    /// The menu's, for a game picked up in the middle (a saved state, a replay
    /// played on). Its format isn't known: as for a Hint, only the cards tell.
    pub(crate) fn resumed(state: &GameState, strength: BotStrength) -> Self {
        let fra = crabomination::fra_mode::is_fra_game(state);
        Bots::Local { fra, limited: fra, strength }
    }

    /// One of them, at a table for `seats`.
    fn bot(self, seats: usize) -> Box<dyn Bot> {
        match self {
            Bots::Local { fra, limited, strength } => local_bot(seats, fra, limited, strength),
            #[cfg(not(target_arch = "wasm32"))]
            Bots::Practice(kind) => Box::new(PracticeBot::at_a_pace(kind)),
            // The worker sees to the pace, which can't sleep.
            #[cfg(target_arch = "wasm32")]
            Bots::Practice(kind) => Box::new(PracticeBot::new(kind, std::time::Duration::ZERO)),
        }
    }
}

/// What a game that can be continued another day has with it.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct Kept {
    pub(crate) journal: Option<(crate::unfinished::Entry, Journal)>,
    pub(crate) resumed: Option<Resumed>,
}

/// Start `game`, with the player at the table.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn start(world: &mut World, game: LocalMatch, kept: Kept) {
    use std::sync::{Arc, Mutex};

    use crabomination::server::{ClientChannel, MatchOptions, SeatOccupant, SnapshotSink, run_match_with, seat_pair};

    use crate::net_plugin::{NetInbox, NetOutbox};

    let LocalMatch { state, seat, bots } = game;
    crate::scryfall::want_match_art(&state);
    let (server_seat, ClientChannel { tx, rx }) = seat_pair();
    let sink = SnapshotSink::default();
    let seats = state.players.len();
    let (occupants, watching) = match seat {
        Some(seat) => {
            let mut human = Some(server_seat);
            let sit = |i: usize| match human.take_if(|_| i == seat) {
                Some(human) => SeatOccupant::Human(human),
                None => SeatOccupant::Bot(bots.bot(seats)),
            };
            ((0..seats).map(sit).collect(), vec![])
        }
        None => {
            let pace = crate::systems::watching::WatchPace::default();
            let occupants = pace.bots(seats, || bots.bot(seats));
            world.insert_resource(pace);
            (occupants, vec![server_seat])
        }
    };
    let (entry, journal) = kept.journal.unzip();
    let options = MatchOptions {
        snapshot_sink: Some(Arc::clone(&sink)),
        journal,
        resumed: kept.resumed,
        chess_clock: state.house.clock(),
        ..Default::default()
    };
    crate::menu::spawn_match_thread(move || {
        let outcome = run_match_with(state, occupants, watching, options);
        if let Some(entry) = entry {
            entry.close(&outcome);
        }
    });
    world.insert_resource(NetOutbox::new(tx));
    world.insert_resource(NetInbox(Mutex::new(rx)));
    world.insert_resource(crate::menu::LatestSnapshot(sink));
}

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::start;

/// The net files its bots play with, to be fetched where there is no disk
/// they are on: what [`local_bot`] would load.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn nets(seats: usize, bots: Bots) -> Vec<&'static str> {
    use crabomination::server::net_eval::{CHAMPION_NET, FRA_NET, POLICY_NET};
    let Bots::Local { fra, limited, .. } = bots else { return Vec::new() };
    if seats > 2 {
        return Vec::new();
    }
    let mut nets = vec![CHAMPION_NET];
    if fra {
        nets.extend(FRA_NET.split(','));
    }
    // Whatever plays, a Hint searches.
    if fra || limited {
        nets.push(POLICY_NET);
    }
    nets
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worker is told of a match in words, and has to play the same one.
    /// Every net it asks for is one there is.
    #[test]
    fn a_match_can_be_told_to_another_program() {
        let state = crabomination::demo::build_demo_state_seeded(7);
        let bots = Bots::local(&state, true, BotStrength::Medium);
        let said = serde_json::to_string(&LocalMatch { state: state.clone(), seat: Some(0), bots }).unwrap();
        let game: LocalMatch = serde_json::from_str(&said).unwrap();
        assert_eq!((game.seat, game.bots), (Some(0), bots));
        assert_eq!(serde_json::to_value(&game.state).unwrap(), serde_json::to_value(&state).unwrap());

        let all = Bots::Local { fra: true, limited: true, strength: BotStrength::Hard };
        let nets = nets(2, all);
        assert_eq!(nets.len(), 6);
        for net in nets {
            assert!(std::path::Path::new("..").join(net).is_file(), "{net}");
        }
        assert!(super::nets(4, all).is_empty(), "no net reads a pod");
    }
}
