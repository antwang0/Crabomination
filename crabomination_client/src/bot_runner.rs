//! Running bot seats for a lobby server: a player who volunteered for a bot
//! seat (`ClientMsg::ConfigureBot { run_here: true }`) gets that seat's
//! decisions as `ServerMsg::BotTurn`s, and this module answers them with
//! `ClientMsg::BotAnswer`s.
//!
//! The bots run on one background thread (on the engine's stack size), so
//! a slow search never stalls the frame. It keeps one bot per seat for the
//! match, since a bot remembers what it declared earlier in the turn, and
//! makes a fresh one when a match starts (request 0) or the kind changes.
//! A request superseded before the thread reached it is skipped: the
//! server has moved on.
//!
//! A seat's bot is `server::lobby::build_bot`, as on the server, on this
//! process's nets (`CRAB_NET` / `CRAB_POLICY_NET`, the files the local bot
//! loads): without them a Standard bot searches on the material count, so
//! it plays weaker here than on a server that has them. The browser build
//! runs no bots and answers `None`, which the server plays for itself.

use std::sync::mpsc;

use crabomination::net::{BotKind, ClientMsg, LobbyFormat};

/// One `ServerMsg::BotTurn`, and where to answer it.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct BotTurn {
    pub seat: usize,
    pub request: u64,
    pub kind: BotKind,
    pub format: LobbyFormat,
    pub rewound: bool,
    pub state: String,
    pub reply: mpsc::Sender<ClientMsg>,
}

/// Queue `turn` for the bot thread.
#[cfg(not(target_arch = "wasm32"))]
pub fn submit(turn: BotTurn) {
    use std::sync::{Mutex, OnceLock};
    static WORKER: OnceLock<Mutex<mpsc::Sender<BotTurn>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("crab-bot-runner".into())
            .stack_size(crabomination::server::ENGINE_STACK_BYTES)
            .spawn(move || run(rx));
        if let Err(e) = spawned {
            eprintln!("bot runner: could not start its thread ({e}); the server plays the bot seats");
        }
        Mutex::new(tx)
    });
    let sender = worker.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    if let Err(mpsc::SendError(turn)) = sender.send(turn) {
        decline(&turn);
    }
}

/// The browser has no thread to search on: the server decides.
#[cfg(target_arch = "wasm32")]
pub fn submit(turn: BotTurn) {
    decline(&turn);
}

/// Answer "no move", so the server plays this decision itself.
fn decline(turn: &BotTurn) {
    let _ = turn.reply.send(ClientMsg::BotAnswer { seat: turn.seat, request: turn.request, action: None });
}

#[cfg(not(target_arch = "wasm32"))]
fn run(rx: mpsc::Receiver<BotTurn>) {
    use std::collections::HashMap;
    crate::menu::load_champion_once();
    crate::menu::load_policy_net_once();
    crate::menu::load_fra_net_once();
    let mut bots: HashMap<usize, (BotKind, Box<dyn crabomination::server::Bot>)> = HashMap::new();
    while let Ok(first) = rx.recv() {
        // The newest request per seat. A skipped request's take-back still
        // counts, and so does a skipped request 0: a new match.
        let mut latest: Vec<BotTurn> = vec![first];
        while let Ok(turn) = rx.try_recv() {
            match latest.iter_mut().find(|t| t.seat == turn.seat) {
                Some(older) => {
                    if older.request == 0 {
                        bots.remove(&older.seat);
                    }
                    let rewound = older.rewound || turn.rewound;
                    *older = BotTurn { rewound, ..turn };
                }
                None => latest.push(turn),
            }
        }
        for turn in latest {
            let action = play(&mut bots, &turn);
            let _ = turn.reply.send(ClientMsg::BotAnswer { seat: turn.seat, request: turn.request, action });
        }
    }
}

/// The move `turn`'s seat makes, on that seat's bot.
#[cfg(not(target_arch = "wasm32"))]
fn play(
    bots: &mut std::collections::HashMap<usize, (BotKind, Box<dyn crabomination::server::Bot>)>,
    turn: &BotTurn,
) -> Option<crabomination::game::GameAction> {
    let state: crabomination::game::GameState = match serde_json::from_str(&turn.state) {
        Ok(state) => state,
        Err(e) => {
            eprintln!("bot runner: unreadable state for seat {} ({e}); the server decides", turn.seat);
            return None;
        }
    };
    // A missing bot: a new match (request 0, or a skipped 0 removed it) or
    // a new seat; a different kind: the lobby changed it.
    let fresh = turn.request == 0 || bots.get(&turn.seat).is_none_or(|(kind, _)| *kind != turn.kind);
    if fresh {
        eprintln!("bot runner: running seat {} as the {} bot", turn.seat, turn.kind.label());
        // This machine's budget, as the client's own bot (`menu::bots`):
        // the lobby's default is sized for a server running many matches.
        let budget = crabomination::server::lobby::SearchBudget {
            search_threads: crate::menu::bots::bot_search_threads(),
            menu_threads: crate::menu::bots::bot_menu_threads(),
            deadline_ms: crate::menu::bots::bot_deadline_ms(),
        };
        let bot = crabomination::server::lobby::build_bot_with(turn.kind, &state, turn.format, budget);
        bots.insert(turn.seat, (turn.kind, bot));
    }
    let (_, bot) = bots.get_mut(&turn.seat).expect("inserted above");
    if turn.rewound && !fresh {
        bot.rewound();
    }
    bot.next_action(&state, turn.seat)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// A turn is read from the wire form the server sends and answered by a
    /// bot of the requested kind, which keeps its bot for the match.
    #[test]
    fn a_bot_turn_is_answered_from_its_json_state() {
        let mut state = crabomination::demo::build_demo_state();
        state.step = crabomination::game::TurnStep::PreCombatMain;
        let seat = state.player_with_priority();
        let (reply, _rx) = mpsc::channel();
        let turn = BotTurn {
            seat,
            request: 0,
            kind: BotKind::Heuristic,
            format: LobbyFormat::Constructed,
            rewound: false,
            state: serde_json::to_string(&state).unwrap(),
            reply,
        };
        let mut bots = std::collections::HashMap::new();
        assert!(play(&mut bots, &turn).is_some(), "the priority holder's bot has a move");
        assert_eq!(bots.get(&seat).map(|(kind, _)| *kind), Some(BotKind::Heuristic));
        let unreadable = BotTurn { state: "{".into(), request: 1, ..turn };
        assert!(play(&mut bots, &unreadable).is_none(), "a state that does not parse is left to the server");
    }
}
