//! Authoritative match server.
//!
//! A match owns a [`GameState`] and talks to N seats. Each seat is either a
//! network-style [`SeatChannel`] (human client on the other end, possibly
//! over TCP) or an in-process [`Bot`] that reads state directly. The actor
//! validates every action against the seat that sent it, forwards it to the
//! engine, then broadcasts a per-seat [`ClientView`] plus the generated
//! events to every human seat.
//!
//! The actor blocks on a merged receiver and runs on a single thread, or, where
//! there is none to spare, in steps ([`steps`]). Transports (in-process channel
//! bridge for singleplayer, TCP for networked play) wrap this with their own I/O.

use std::collections::VecDeque;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use web_time::Instant;

use crate::card::CardId;
use crate::game::types::StackItem;
use crate::game::{GameAction, GameState, TurnStep};
use crate::net::{
    AbsentSeat, ClientMsg, DebugAction, GameEventWire, HandOver, HandOverAnswer, LoopNews, LoopView, Mark, ServerMsg, TableSettings,
};
use crate::snapshot::GameSnapshot;

/// Shared snapshot sink: the actor stores the latest authoritative state
/// here after every accepted action, so an in-process client can grab it
/// for debug exports without borrowing `&mut GameState`.
///
/// Held behind an `Arc` so a publish is one refcounted clone, not a
/// per-action `serde_json::to_string`; the rare export derives its form on
/// demand:
///
/// - [`snapshot`](Self::snapshot) — structured, schema-stable `GameSnapshot`
///   (lossy on triggers) suitable for human inspection of saved files.
/// - [`full_state`](Self::full_state) — a full `GameState` clone for
///   bit-exact replay (preserves triggers, delayed triggers, continuous
///   effects, pending decisions).
#[derive(Default, Clone)]
pub struct SnapshotSinkState {
    /// Latest published authoritative state, or `None` before the first
    /// publish. Shared via `Arc`, so cloning the sink state is cheap.
    pub state: Option<Arc<GameState>>,
    /// The match's replayable record ([`game_record`]), if it is kept.
    pub record: Option<std::path::PathBuf>,
}

// `GameState` isn't `Debug`, so report only whether a state is present.
impl std::fmt::Debug for SnapshotSinkState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnapshotSinkState")
            .field("state", &self.state.as_ref().map(|_| "<GameState>"))
            .finish()
    }
}

impl SnapshotSinkState {
    /// Schema-stable snapshot of the latest published state, captured on
    /// demand. `None` before the first publish.
    pub fn snapshot(&self) -> Option<GameSnapshot> {
        self.state.as_ref().map(|s| GameSnapshot::capture(s))
    }

    /// An owned clone of the latest published `GameState` for bit-exact
    /// replay, on demand. `None` before the first publish.
    pub fn full_state(&self) -> Option<GameState> {
        self.state.as_ref().map(|s| s.as_ref().clone())
    }
}

pub type SnapshotSink = Arc<Mutex<SnapshotSinkState>>;

/// The stack every thread that resolves effects is built with.
///
/// Recursive trigger / copy / replacement chains overflow the default 8 MB
/// main (2 MB spawned) stack in an unoptimized build. `.cargo/config.toml`'s
/// `RUST_MIN_STACK` only reaches processes cargo started, so a thread the
/// tree spawns must state the size itself.
///
/// ⚠ A stack overflow is a `SIGSEGV` with no message. Every such thread
/// uses this one constant: `mcts`'s rollout workers, the lobby and its match
/// driver, and `crabomination_server`'s bot-match and pair-match threads.
/// Lazily committed on Linux, so an idle thread costs a page, not 32 MB.
pub const ENGINE_STACK_BYTES: usize = 32 * 1024 * 1024;

pub mod mcts;
pub mod aivat;
pub mod bot;
mod pod_attack;
mod heuristic_pt;
pub(crate) mod land_return_gate;
mod lethal_swing;
mod may_gate;
mod sim_answer;
mod combat_only;
mod sneak_pick;
mod suspend;
mod foretell;
mod room;
mod activation_cap;
pub(crate) mod loop_hazard;
mod mutate;
mod fog;
mod pact_guard;
mod trigger_copy;
mod voyage;
mod accept_offer;
mod evasion;
mod attraction_midway;
mod next_spell_copy;
mod manland;
mod selection_sink;
mod regenerate;
mod counter_sink;
mod leave_mint;
pub(crate) mod end_step_mint;
mod modal_wipe;
mod combat_grant;
mod cantrip_rock;
mod end_step_ping;
mod graveyard_hate;
mod pre_combat_tap;
#[cfg(test)]
mod ability_probe;
mod cycling;
mod channel;
mod grant_cast;
mod commander_guard;
mod declaration_repair;
mod command_zone;
mod keyword_shield;
mod lethal_pump;
mod defensive_ability;
mod team_combat;
mod goad_attach;
mod library_top;
mod spell_response;
mod damage_pick;
mod fight_pick;
mod retaliation;
mod aura_host;
pub(crate) mod trigger_order;
mod loyalty_pick;
mod life_draw;
mod life_swap;
mod transform_sink;
mod spell_discount;
mod x_counter_sink;
mod proliferate_sink;
mod x_self_harm;
mod modal_activation;
mod generic_sink;
mod copy_key;
mod team_attack;
mod tap_maker;
mod donate_draw;
pub mod aside;
pub mod handover;
pub mod late;
pub mod mistakes;
pub mod options;
pub mod loops;
pub mod why;
mod say;
mod deals;
mod draft_table;
mod event;
mod upkeep_recursion;
mod graveyard_to_top;
mod regrowth_sink;
mod put_from_hand;
mod in_character;
mod land_ramp;
mod loyalty_crew;
mod untap_ramp;
mod alt_answer;
mod graveyard_cast;
mod helper_cast;
mod hideaway;
mod renewal_guard;
mod copy_pick;
mod zone_picks;
mod divide_damage;
mod mode_life;
pub mod encode;
pub mod endless;
pub mod decision;
pub mod encode_table;
pub mod card_tokens;
pub mod vocab_snapshot;
pub mod decision_capture;
pub mod leaf_capture;
pub mod net_eval;
pub mod honest;
pub mod known;
pub mod positions;
pub mod posterior;
pub mod action_gap;
pub mod blunder;
pub mod decision_menu;
pub mod policy_pilot;
pub mod puzzle;
pub mod puzzle_corpus;
pub mod puzzle_fra;
pub mod lobby;
mod remote_bot;
pub mod steps;
pub mod stand_in;
pub mod talk;
mod decision_log;
pub mod game_record;
pub mod film;
mod replay;
pub mod undo;
pub mod hint;
#[cfg(not(target_arch = "wasm32"))]
pub mod tcp;
pub mod view;
#[cfg(not(target_arch = "wasm32"))]
pub mod discovery;
#[cfg(not(target_arch = "wasm32"))]
pub mod host;
#[cfg(not(target_arch = "wasm32"))]
pub mod port_map;
pub mod wire;
#[cfg(not(target_arch = "wasm32"))]
pub mod ws;

pub use bot::{Bot, EvalWeights, HeuristicBot};
pub use mcts::{MctsBot, MctsConfig};
pub use lobby::{serve_lobbies, serve_lobbies_with, spawn_lobbies, ConnId, LobbyManager, LobbyOptions};
pub use remote_bot::RemoteBot;
pub use stand_in::StandIn;
#[cfg(not(target_arch = "wasm32"))]
pub use tcp::{tcp_client, tcp_seat};
#[cfg(not(target_arch = "wasm32"))]
pub use ws::ws_seat;
pub use view::{project, project_spectator};

/// Safety limit on bot actions within one turn with no human input: the
/// loop polls bots to a fixed point, and if none arrives we'd rather panic
/// than spin. Per turn, not per call, since once every human is out one
/// call plays the rest of the game (`drive_bots`).
const BOT_TICK_BUDGET: usize = 10_000;

/// Wall-clock deadline for "no accepted action since the last progress
/// tick". In Spectate Bot vs Bot the only sender on `merged_rx` is the
/// spectator channel, so if every bot rejects on the next tick the actor
/// would block on `recv()` forever; polling with this timeout lets the
/// watchdog fire with a state dump + panic.
const BOT_DEADLOCK_TIMEOUT: Duration = Duration::from_secs(15);

/// Where the deadlock watchdog dumps the live `GameSnapshot` JSON: `debug/`
/// in the current folder, which for a match run from the repository is where
/// the client's own exports go too, unless [`set_dump_dir`] said otherwise.
fn dump_dir() -> &'static std::path::Path {
    DUMP_DIR.get().map_or(std::path::Path::new("debug"), |dir| dir)
}

static DUMP_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Have the deadlock watchdog write there: a downloaded game's current folder
/// can be anywhere, or not writable. The first call counts.
pub fn set_dump_dir(dir: std::path::PathBuf) {
    let _ = DUMP_DIR.set(dir);
}

/// How long a reconnectable match survives with every human seat
/// disconnected before ending; also how long one dropped seat has to return
/// while the table plays on before it concedes (CR 104.3a). Only with
/// reconnection enabled (the standalone server passes a reattach channel);
/// otherwise the match ends when its last human drops and a dropped seat
/// concedes at once. The client keeps trying for longer than this
/// (`net_plugin::RECONNECT_FOR`).
pub const RECONNECT_GRACE: Duration = Duration::from_secs(60);

/// The grace of a match picked up after a server restart
/// ([`MatchOptions::resumed`]): longer, since nobody at the table saw the
/// server go and some will have left for the menu.
pub const RESTART_GRACE: Duration = Duration::from_secs(300);

/// The rope of a player it ran out on twice in a row without a word from
/// them: they have gone, and the table shouldn't wait the whole of it for
/// every pass. Anything they do gets them the full length again.
const AWAY_ROPE: Duration = Duration::from_secs(3);

/// How long a player has for the next thing they must do, when the rope ran
/// out on them `ran_out` times in a row. One who is `here` only: a dropped
/// player has the reconnect grace instead.
fn rope_length(limit: Duration, ran_out: u8, here: bool) -> Duration {
    if ran_out >= 2 && here { limit.min(AWAY_ROPE) } else { limit }
}

/// Optional per-action timeout (the "rope"): when the seat expected to act
/// is a human and `CRAB_ACTION_TIMEOUT_SECS` is set (> 0), the match actor
/// waits at most this long for their action, then acts for them —
/// AutoDecider's answer for a pending decision, or a priority pass.
/// Unset / 0 → disabled (the pre-rope behavior: humans may think forever).
fn action_timeout_from_env() -> Option<Duration> {
    parse_action_timeout(std::env::var("CRAB_ACTION_TIMEOUT_SECS").ok().as_deref())
}

/// Pure parser for `CRAB_ACTION_TIMEOUT_SECS` (whitespace-trimmed). `None`/
/// empty/`0` → `None` (rope disabled). A non-numeric value warns loudly and
/// disables the rope rather than failing silently — a typo like `"30s"` should
/// not quietly leave human seats able to stall forever.
fn parse_action_timeout(raw: Option<&str>) -> Option<Duration> {
    match raw.map(str::trim) {
        None | Some("") => None,
        Some(s) => match s.parse::<u64>() {
            Ok(0) => None,
            Ok(secs) => Some(Duration::from_secs(secs)),
            Err(_) => {
                eprintln!(
                    "warning: CRAB_ACTION_TIMEOUT_SECS={s:?} not a non-negative integer — \
                     rope disabled (human seats may think forever)",
                );
                None
            }
        },
    }
}

/// Optional per-game chess clock: when `CRAB_CHESS_CLOCK_SECS` is set (> 0),
/// each human seat gets that much total thinking time for the whole match.
/// The clock runs only while the seat is the expected actor; a flag fall
/// concedes the seat (CR 104.3a). Unset / 0 → disabled. Bots are exempt.
fn chess_clock_from_env() -> Option<Duration> {
    parse_chess_clock(std::env::var("CRAB_CHESS_CLOCK_SECS").ok().as_deref())
}

/// Pure parser for `CRAB_CHESS_CLOCK_SECS` (whitespace-trimmed). Same
/// contract as [`parse_action_timeout`]: `None`/empty/`0` → disabled, and a
/// non-numeric value warns loudly rather than failing silently.
fn parse_chess_clock(raw: Option<&str>) -> Option<Duration> {
    match raw.map(str::trim) {
        None | Some("") => None,
        Some(s) => match s.parse::<u64>() {
            Ok(0) => None,
            Ok(secs) => Some(Duration::from_secs(secs)),
            Err(_) => {
                eprintln!(
                    "warning: CRAB_CHESS_CLOCK_SECS={s:?} not a non-negative integer — \
                     chess clock disabled",
                );
                None
            }
        },
    }
}

/// Messages the match actor multiplexes onto its single inbound channel.
/// Seat forwarders, the spectator drain, and (for reconnectable matches) the
/// reattach drain all feed this enum so the actor can `recv` one stream.
enum Inbox {
    /// A client message from `seat`, and when it came in.
    FromSeat(usize, ClientMsg, Instant),
    /// `seat`'s forwarder observed its client disconnect. `epoch` identifies
    /// which connection generation reported it, so a stale disconnect from a
    /// socket that was already replaced by a reconnect is ignored.
    Disconnected(usize, u64),
    /// A (re)connecting client has taken over `seat` with a fresh channel.
    /// Only produced for reconnectable matches.
    Attach(usize, SeatChannel),
    /// A new read-only spectator has attached to a live match with a fresh
    /// channel. Only produced for spectatable matches (those given a
    /// `spectate_rx`). The actor registers it like a start-time spectator:
    /// opening handshake + spectator view, and all it can do is talk.
    AddSpectator(Watcher),
    /// The spectator with this number says something.
    FromSpectator(u64, String),
    /// The spectator with this number has gone.
    SpectatorLeft(u64),
    /// Someone takes a bot's seat ([`MatchOptions::late_rx`]).
    Late(late::Latecomer),
    /// See [`MatchOptions::orders`].
    HandOver(Option<Box<handover::Order>>),
}

/// How many messages may wait for the actor. A forwarder past it blocks, then
/// the transport's own queue fills and the peer stops being read, so a client
/// that floods the match costs it no memory.
const INBOX: usize = 1024;

/// Spawn the per-seat forwarder: pump the seat's inbound `ClientMsg`s onto the
/// actor's merged channel tagged with `seat`, then — when the client's socket
/// closes — emit a single [`Inbox::Disconnected`] stamped with `epoch` so the
/// actor can distinguish a live disconnect from a stale one after a reconnect.
fn spawn_seat_forwarder(
    seat: usize,
    epoch: u64,
    rx: mpsc::Receiver<ClientMsg>,
    merged_tx: mpsc::SyncSender<Inbox>,
) {
    let gone_tx = merged_tx.clone();
    steps::forward(
        rx,
        move |msg| merged_tx.send(Inbox::FromSeat(seat, msg, Instant::now())).is_ok(),
        // Client gone — best-effort notify the actor (it may already have
        // returned, in which case the send simply fails).
        move || _ = gone_tx.send(Inbox::Disconnected(seat, epoch)),
    );
}

/// Pass on what spectator `id` says and discard the rest of what they send
/// (they only watch), and tell the actor when they have gone. Holding
/// `merged_tx` keeps the match's channel open for as long as someone watches.
fn spawn_spectator_drain(id: u64, rx: mpsc::Receiver<ClientMsg>, merged_tx: mpsc::SyncSender<Inbox>) {
    let gone_tx = merged_tx.clone();
    steps::forward(
        rx,
        move |msg| match msg {
            ClientMsg::Chat { text } => merged_tx.send(Inbox::FromSpectator(id, text)).is_ok(),
            _ => true,
        },
        move || _ = gone_tx.send(Inbox::SpectatorLeft(id)),
    );
}

/// The server-side end of a seat connection. The `tx` is where the server
/// sends [`ServerMsg`]s to this seat's client; `rx` is where the server
/// receives [`ClientMsg`]s from it.
pub struct SeatChannel {
    pub tx: mpsc::Sender<ServerMsg>,
    pub rx: mpsc::Receiver<ClientMsg>,
    /// The network connection behind it, for its round trip; `None` for a
    /// seat in this process.
    pub link: Option<Arc<wire::Link>>,
}

/// Someone who comes to watch a match that is being played
/// ([`MatchOptions::spectate_rx`]).
pub struct Watcher {
    /// What the table knows them by; empty for nothing.
    pub name: String,
    pub channel: SeatChannel,
}

impl From<SeatChannel> for Watcher {
    fn from(channel: SeatChannel) -> Self {
        Self { name: String::new(), channel }
    }
}

/// The client-side end of a seat connection. Mirror of [`SeatChannel`].
pub struct ClientChannel {
    pub tx: mpsc::Sender<ClientMsg>,
    pub rx: mpsc::Receiver<ServerMsg>,
}

/// Create a linked pair of channels — one end for the server (a seat), one
/// for the client that occupies that seat.
pub fn seat_pair() -> (SeatChannel, ClientChannel) {
    let (c_tx, s_rx) = mpsc::channel(); // client → server
    let (s_tx, c_rx) = mpsc::channel(); // server → client
    (
        SeatChannel { tx: s_tx, rx: s_rx, link: None },
        ClientChannel { tx: c_tx, rx: c_rx },
    )
}

/// How a seat is being driven for this match.
pub enum SeatOccupant {
    /// A remote (or in-process-wrapped) human client reached over a channel.
    Human(SeatChannel),
    /// An in-process bot that reads authoritative state directly.
    Bot(Box<dyn Bot>),
    /// A bot seat whose moves come from a player's client: the player in
    /// the bot's `runner_seat` volunteered to run it (`remote_bot`).
    RemoteBot(RemoteBot),
    /// A player who isn't here: their match was picked up after a server
    /// restart. The seat has [`MatchOptions::reconnect_grace`] to be claimed,
    /// like one that just dropped.
    Away,
}

/// Summary of a completed match returned by `run_match_full` and siblings,
/// for the binary's match-stats recorder. Each field is zero / `None` if the
/// match aborted before reaching that data point.
#[derive(Debug, Clone, Default)]
pub struct MatchOutcome {
    /// Final `turn_number` value observed at match end. Useful for
    /// "avg turns per match" operator metrics.
    pub final_turn: u32,
    /// `None` if the match aborted (channel disconnect, watchdog) before
    /// the game's `game_over` field was populated. `Some(None)` for a
    /// draw, `Some(Some(seat))` for the winning seat. Useful for
    /// win-rate metrics across bot-vs-bot ladders.
    pub winner: Option<Option<usize>>,
    /// Per-seat life total observed at match end. Same length as
    /// `state.players`. Useful for "how close was the loss" tracking
    /// and for differentiating decking-out (life 1+) from face-damage
    /// (life ≤ 0) victories. Empty if the match aborted before the
    /// game state was inspected.
    pub final_life_totals: Vec<i32>,
    /// Per-seat manner-of-loss, parallel to `final_life_totals`: `None` for
    /// seats not eliminated, so operator metrics can split losses into
    /// life-damage / poison / deck-out. Empty if the match aborted before
    /// the state was inspected.
    pub loss_reasons: Vec<Option<LossReason>>,
    /// Per-seat library size at match end, parallel to `final_life_totals`:
    /// how close each seat was to decking (the companion to
    /// `LossReason::Decked`). Empty if the match aborted before the state was
    /// inspected.
    pub final_library_sizes: Vec<usize>,
    pub final_graveyard_sizes: Vec<usize>,
    /// Per-seat count of permanents the seat controls on the battlefield
    /// at match end, parallel to `final_life_totals`. A "board development"
    /// proxy: pairs with `final_turn` to tell a fast face-damage win
    /// (small boards, low turn) apart from a grindy attrition game (wide
    /// boards, high turn). Empty if the match aborted before inspection.
    pub final_board_sizes: Vec<usize>,
    /// Per-seat cards of the seat's deck that were in the open at the end
    /// ([`crate::sideboard::shown_by`]), for a bot to trade by.
    pub shown: Vec<crate::series::Cards>,
    /// The match isn't over: it was put aside, to go on another day.
    pub aside: bool,
    /// Nor over because it goes on at another host's server (`handover`).
    pub moved: bool,
}

/// How an eliminated player lost, inferred from their final state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossReason {
    /// Life total fell to 0 or below (CR 104.3a / 704.5a).
    LifeDepleted,
    /// Ten or more poison counters (CR 104.3c / 704.5c).
    Poison,
    /// Tried to draw from an empty library (CR 104.3a / 704.5c).
    Decked,
    /// Took 21+ combat damage from a single commander (CR 903.10a).
    CommanderDamage,
    /// The player conceded (CR 104.3a).
    Conceded,
    /// Eliminated for some other reason (a "you lose the game" effect,
    /// etc.) not distinguishable from final state alone.
    Other,
}

/// Classify why `p` lost, or `None` if `p` is still in the game. The
/// checks are ordered most-specific-first: a player at ≤0 life is
/// reported as `LifeDepleted` even if their library also happens to be
/// empty, matching the order in which state-based actions would have
/// fired.
fn classify_loss(p: &crate::player::Player, took_commander_damage: bool) -> Option<LossReason> {
    if !p.eliminated {
        return None;
    }
    // Prefer the authoritative cause the engine stamped at elimination time —
    // it distinguishes a genuine deck-out from a "you lose the game" effect on
    // a seat that merely happens to have an empty library.
    if let Some(cause) = p.loss_cause {
        return Some(match cause {
            crate::player::LossCause::LifeDepleted => LossReason::LifeDepleted,
            crate::player::LossCause::Poison => LossReason::Poison,
            crate::player::LossCause::Decked => LossReason::Decked,
            crate::player::LossCause::CommanderDamage => LossReason::CommanderDamage,
            crate::player::LossCause::Conceded => LossReason::Conceded,
            crate::player::LossCause::Other | crate::player::LossCause::Team => LossReason::Other,
        });
    }
    // Fallback for snapshots predating `loss_cause`: infer from final state,
    // most-specific-first (a player at ≤0 life reads as `LifeDepleted` even if
    // their library is also empty, matching SBA order).
    if p.life <= 0 {
        Some(LossReason::LifeDepleted)
    } else if p.poison_counters >= 10 {
        Some(LossReason::Poison)
    } else if took_commander_damage {
        Some(LossReason::CommanderDamage)
    } else if p.library.is_empty() {
        Some(LossReason::Decked)
    } else {
        Some(LossReason::Other)
    }
}

/// Capture a MatchOutcome from the current GameState. Used at every
/// exit path of `run_match_full` so winner / life metrics are always
/// populated (even on watchdog / disconnect exits).
fn capture_outcome(state: &GameState) -> MatchOutcome {
    MatchOutcome {
        final_turn: state.turn_number,
        winner: state.game_over,
        final_life_totals: state.players.iter().map(|p| p.life).collect(),
        loss_reasons: state
            .players
            .iter()
            .enumerate()
            .map(|(seat, p)| {
                // CR 903.10a — did any single commander deal this seat too much?
                let took_cmd = state
                    .commander_damage
                    .iter()
                    .any(|(&(victim, _), &amt)| victim == seat && amt >= state.commander_damage_loses());
                classify_loss(p, took_cmd)
            })
            .collect(),
        final_library_sizes: state.players.iter().map(|p| p.library.len()).collect(),
        final_graveyard_sizes: state.players.iter().map(|p| p.graveyard.len()).collect(),
        final_board_sizes: (0..state.players.len())
            .map(|seat| state.battlefield.iter().filter(|c| c.controller == seat).count())
            .collect(),
        shown: (0..state.players.len()).map(|seat| crate::sideboard::shown_by(state, seat)).collect(),
        aside: false,
        moved: false,
    }
}

/// How to run a match, beyond its state and who sits at it. The default is a
/// local game: no reconnecting, no spectators joining late, the rope and the
/// chess clock as the environment says.
pub struct MatchOptions {
    /// The host's choices for a networked table, told to every seat and
    /// spectator. `None` for a local game: there is no host to ask, so the
    /// debug console just works and nothing is announced.
    pub table: Option<TableSettings>,
    /// The server keeps the table for its players when the match is over
    /// (`ClientMsg::PlayAgain`), and they are told so.
    pub play_again: bool,
    /// The match this is a game of, as it stands before it.
    pub series: Option<crate::series::Standing>,
    /// The actor stores the authoritative state here after every accepted
    /// action, for an in-process client's debug export.
    pub snapshot_sink: Option<SnapshotSink>,
    /// Players coming back. With it, a disconnected human seat doesn't tear
    /// the match down: a `(seat, channel)` that arrives here takes the seat
    /// over and gets the match as it stands. The match ends only once every
    /// human seat has been gone for `reconnect_grace`.
    pub reattach_rx: Option<mpsc::Receiver<(usize, SeatChannel)>>,
    /// Spectators joining after the start: each gets a spectator-safe view
    /// and every later broadcast.
    pub spectate_rx: Option<mpsc::Receiver<Watcher>>,
    /// Who takes a bot's seat after the start (`late`). Only with `reattach_rx`.
    pub late_rx: Option<mpsc::Receiver<late::Latecomer>>,
    /// Kept up to date with how the match stands.
    pub pulse: Option<Arc<late::Pulse>>,
    pub reconnect_grace: Duration,
    /// Bots for the seats of players who dropped, if the others want one
    /// (`stand_in`). Only with `reattach_rx`.
    pub stand_in: Option<StandIn>,
    /// Let the players go on talking once it is over (`talk`).
    pub talk_after: Option<talk::After>,
    /// The rope (`TableSettings::move_seconds`, or `CRAB_ACTION_TIMEOUT_SECS`).
    pub action_timeout: Option<Duration>,
    /// The chess clock (`CRAB_CHESS_CLOCK_SECS`).
    pub chess_clock: Option<Duration>,
    /// Where to keep the record this match can be picked up from
    /// (`game_record::Journal`).
    pub journal: Option<game_record::Journal>,
    /// The match is picked up where a record left it.
    pub resumed: Option<Resumed>,
    /// Its players can put it aside for another day (`aside`): whoever runs it
    /// then keeps its record. Only with a `journal`.
    pub keep: Option<aside::Keep>,
    /// Whoever runs it leaves: an order to go on elsewhere (`handover`), or
    /// `None` when they stay after all.
    pub orders: Option<mpsc::Receiver<Option<Box<handover::Order>>>>,
    /// What its table's lobby plays.
    pub format: Option<crate::net::LobbyFormat>,
}

impl Default for MatchOptions {
    fn default() -> Self {
        Self {
            table: None,
            play_again: false,
            series: None,
            snapshot_sink: None,
            reattach_rx: None,
            spectate_rx: None,
            late_rx: None,
            pulse: None,
            reconnect_grace: RECONNECT_GRACE,
            stand_in: None,
            talk_after: None,
            action_timeout: action_timeout_from_env(),
            chess_clock: chess_clock_from_env(),
            journal: None,
            resumed: None,
            keep: None,
            orders: None,
            format: None,
        }
    }
}

/// What a match picked up from its record carries over besides the state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resumed {
    /// Each seat's chess-clock time left, if the match had clocks.
    pub clock_left: Vec<Option<Duration>>,
    /// Undo points taken before the restart have lower ids than this: the
    /// clients' logs still hold those marks.
    pub undo_base: u64,
    /// What to tell each player as they come back.
    pub note: String,
    /// It was put aside: its players have as long as they need.
    pub no_hurry: bool,
}

/// Run a match to completion on the current thread. Returns when the game
/// ends or all human seat channels have been dropped.
pub fn run_match(state: GameState, occupants: Vec<SeatOccupant>) -> MatchOutcome {
    run_match_with(state, occupants, vec![], MatchOptions::default())
}

/// [`run_match`] that also broadcasts to read-only spectator channels
/// ([`view::project_spectator`] views; their `SubmitAction`s are dropped).
/// Used by the menu's "Spectate Bot Match". To attach spectators after the
/// start, see [`MatchOptions::spectate_rx`].
pub fn run_match_spectated(
    state: GameState,
    occupants: Vec<SeatOccupant>,
    spectators: Vec<SeatChannel>,
) -> MatchOutcome {
    run_match_with(state, occupants, spectators, MatchOptions::default())
}

/// Run a match with an optional snapshot sink. After every accepted
/// action, the actor stores a fresh `GameSnapshot` of the authoritative
/// state in the sink, so in-process clients can read it (under
/// `Mutex::lock`) for debug-export purposes.
pub fn run_match_full(
    state: GameState,
    occupants: Vec<SeatOccupant>,
    spectators: Vec<SeatChannel>,
    snapshot_sink: Option<SnapshotSink>,
) -> MatchOutcome {
    run_match_with(state, occupants, spectators, MatchOptions { snapshot_sink, ..MatchOptions::default() })
}

/// The match actor. See [`MatchOptions`] for what a networked match adds.
pub fn run_match_with(
    state: GameState,
    occupants: Vec<SeatOccupant>,
    spectators: Vec<SeatChannel>,
    options: MatchOptions,
) -> MatchOutcome {
    steps::run_here(run(state, occupants, spectators, options))
}

/// [`run_match_with`], wherever it runs ([`steps`]).
async fn run(
    state: GameState,
    occupants: Vec<SeatOccupant>,
    spectators: Vec<SeatChannel>,
    mut options: MatchOptions,
) -> MatchOutcome {
    let after = options.talk_after.take();
    let (inbox_tx, inbox) = mpsc::sync_channel(INBOX);
    let mut room = talk::Room::new(state.players.iter().map(|p| p.name.clone()).collect(), inbox);
    let outcome = play(state, occupants, spectators, options, inbox_tx, &mut room).await;
    if let Some(after) = after.filter(|_| outcome.winner.is_some()) {
        room.go_on(after);
    }
    outcome
}

/// The match itself, played in `room`, whose inbox `merged_tx` leads to.
async fn play(
    mut state: GameState,
    occupants: Vec<SeatOccupant>,
    spectators: Vec<SeatChannel>,
    options: MatchOptions,
    merged_tx: mpsc::SyncSender<Inbox>,
    room: &mut talk::Room,
) -> MatchOutcome {
    let MatchOptions {
        table,
        play_again,
        series,
        snapshot_sink,
        reattach_rx,
        spectate_rx,
        late_rx,
        pulse,
        reconnect_grace,
        stand_in,
        talk_after: _,
        action_timeout,
        chess_clock,
        journal,
        resumed,
        keep,
        orders,
        format,
    } = options;
    let n = occupants.len();
    let keep = keep.filter(|_| journal.is_some());
    assert_eq!(n, state.players.len(), "occupant count must match player count");
    // Tell someone joining a networked table its rules, and a player whether
    // they can go back to it.
    let send_table = |tx: &mpsc::Sender<ServerMsg>, plays: bool| {
        if let Some(settings) = table {
            let code = keep.as_ref().filter(|_| plays).map(|keep| keep.code.clone());
            let _ = tx.send(ServerMsg::Table { settings, play_again: play_again && plays, series, code, format });
        }
    };

    // Optional replay log (CRAB_REPLAY_DIR): armed for this thread until the
    // guard drops on any return path below.
    let _replay = replay::MatchReplay::begin(
        &state.players.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
    );
    // What play shows each seat, for a take-back to name: the same shape.
    let _seen = undo::SeenJournal::arm();
    // Optional human-decision shadow log (CRAB_DECISION_LOG): same RAII
    // shape — each human action is logged beside what the heuristic bot
    // would have done from the same position.
    let human_seats: Vec<usize> = occupants
        .iter()
        .enumerate()
        .filter(|(_, o)| matches!(o, SeatOccupant::Human(_) | SeatOccupant::Away))
        .map(|(i, _)| i)
        .collect();
    let _decision_log = decision_log::DecisionShadowLog::begin(
        &state.players.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        &human_seats,
    );
    let record_seats = human_seats.clone();

    // Only run the pre-game mulligan when the state is genuinely at game
    // start (Untap of turn 1). Tests/fixtures that hand-craft a state mid-game
    // bypass this; otherwise PlayLand etc. would be rejected with
    // `DecisionPending` because the mulligan installs a pending decision.
    // A match picked up from its record is past that, whatever its step.
    if state.step == TurnStep::Untap && state.turn_number == 1 && resumed.is_none() {
        if table.is_some() {
            scramble_card_ids(&mut state);
        }
        state.start_mulligan_phase();
    }

    let reconnect_enabled = reattach_rx.is_some();
    let spectate_enabled = spectate_rx.is_some();
    let talk::Room { names, seat_tx, watchers, spectator_tx, inbox: merged_rx, seat_epoch, connected, pace } = room;
    let mut bots: Vec<Option<Box<dyn Bot>>> = Vec::with_capacity(n);
    // Bot seats a player's client runs: the actor routes their answers in.
    let mut remote: Vec<Option<remote_bot::RemoteBotHandle>> = vec![None; n];
    // The seats still in the game whose player dropped (reconnectable matches
    // only), and what the table last heard of them (`ServerMsg::Absent`).
    let mut chairs = stand_in::Chairs::new(n, stand_in);
    let mut absent_shown: Vec<AbsentSeat> = Vec::new();
    // Someone just got here, and has yet to hear it.
    let mut absent_untold = false;
    let mut human_seats = 0usize;
    // Each networked seat's connection, for its round trip, and when the
    // table next hears of them (`ServerMsg::Links`).
    let mut links: Vec<Option<Arc<wire::Link>>> = vec![None; n];
    let mut links_due = Instant::now();
    let mut links_shown: Vec<Option<u32>> = Vec::new();

    // What players point at (`ServerMsg::Pointed`), no faster than they talk.
    let mut pointing: Vec<talk::Pace> = (0..n).map(|_| talk::Pace::default()).collect();
    // Who would rather not hear of deals from the bots.
    let mut no_bot_deals = vec![false; n];
    // Who the game waits for, and since when they haven't done anything.
    let mut waited: Option<(usize, Instant)> = None;
    // What the players have promised each other. Beside the state, like the
    // undo history: the rules know nothing of it.
    let mut deals = deals::Deals::default();
    // Whether they want to go on with the game another day.
    let mut aside = aside::Aside::default();

    // Spectator channels get the Human broadcast stream (with a
    // spectator-safe view), and all they can do is talk. They keep an
    // all-bot match alive so a streamed bot run doesn't return early, but
    // never keep a human match alive past its humans.
    let mut next_spectator = 0;
    for spec in spectators {
        let _ = spec.tx.send(ServerMsg::YourSeat(crate::net::SPECTATOR_SEAT));
        let _ = spec.tx.send(ServerMsg::MatchStarted);
        send_table(&spec.tx, false);
        let _ = spec.tx.send(ServerMsg::View(Box::new(view::project_spectator(&state))));
        spawn_spectator_drain(next_spectator, spec.rx, merged_tx.clone());
        watchers.push(talk::Watching { id: next_spectator, name: String::new(), pace: talk::Pace::default() });
        next_spectator += 1;
        spectator_tx.push(spec.tx);
    }

    for (i, occ) in occupants.into_iter().enumerate() {
        match occ {
            SeatOccupant::Human(seat) => {
                // A real client taps its own lands (CR 601.2g). Bot seats
                // leave `manual_mana` false so the engine auto-taps for
                // them — see `Player::manual_mana`.
                if let Some(p) = state.players.get_mut(i) {
                    p.manual_mana = true;
                }
                let _ = seat.tx.send(ServerMsg::YourSeat(i));
                let _ = seat.tx.send(ServerMsg::MatchStarted);
                send_table(&seat.tx, true);
                let _ = seat.tx.send(ServerMsg::View(Box::new(view::project(&state, i))));
                spawn_seat_forwarder(i, seat_epoch[i], seat.rx, merged_tx.clone());
                seat_tx.push(Some(seat.tx));
                bots.push(None);
                links[i] = seat.link;
                connected[i] = true;
                human_seats += 1;
            }
            SeatOccupant::Away => {
                // Nobody at the other end, as after a drop: sends go nowhere.
                seat_tx.push(Some(mpsc::channel().0));
                bots.push(None);
                match resumed.as_ref().is_some_and(|r| r.no_hurry) {
                    true => chairs.expect(i),
                    false => chairs.leave(i, reconnect_grace),
                }
                chairs.came_from_record(i);
                human_seats += 1;
            }
            SeatOccupant::Bot(b) => {
                // The bot's profile flags the engine reads off the seat; a
                // client or lobby bot otherwise played without them (the
                // caster-first player slots round 67 fixed for the ladder).
                if let Some(p) = state.players.get_mut(i) {
                    b.push_seat_flags(p);
                }
                seat_tx.push(None);
                bots.push(Some(in_character::in_character(b, &state.players[i].name)));
            }
            SeatOccupant::RemoteBot(b) => {
                if let Some(p) = state.players.get_mut(i) {
                    b.push_seat_flags(p);
                }
                remote[i] = Some(b.handle());
                seat_tx.push(None);
                bots.push(Some(in_character::in_character(Box::new(b), &state.players[i].name)));
            }
        }
    }
    // Each remote bot talks to its runner's connection; a runner who is not
    // a seated human leaves the bot to the server.
    for handle in remote.iter().flatten().filter(|h| connected.get(h.runner_seat()) == Some(&true)) {
        if let Some(tx) = seat_tx.get(handle.runner_seat()).and_then(Option::as_ref) {
            handle.attach(tx.clone());
        }
    }
    let mut connected_humans = connected.iter().filter(|c| **c).count();
    // Optional replayable record (`game_record`): from here, once the seats
    // are set up, since manual mana and bot seat flags change what an
    // action does.
    let record = game_record::GameRecord::begin(&state, &record_seats, journal);
    if let Some(mut sink) = snapshot_sink.as_ref().and_then(|s| s.lock().ok()) {
        sink.record = record.path.clone();
    }
    // A record can end with a bot in a player's seat: it is theirs again.
    chairs.set_up(&mut state, &bots);

    // Reattach drain: forwards reconnecting `SeatChannel`s into the actor as
    // `Inbox::Attach`. Holding a `merged_tx` clone keeps the merged channel
    // alive across full human disconnects (so the actor can wait out the
    // grace window). Only spawned for reconnectable matches.
    if let Some(reattach_rx) = reattach_rx {
        let forward_tx = merged_tx.clone();
        steps::forward(reattach_rx, move |(seat, ch)| forward_tx.send(Inbox::Attach(seat, ch)).is_ok(), || {});
    }
    // Spectate drain: forwards mid-match spectator `SeatChannel`s into the
    // actor as `Inbox::AddSpectator`. Like the reattach drain, holding a
    // `merged_tx` clone keeps the merged channel alive so a spectatable match
    // (which always sets `spectate_rx`) doesn't return early when between
    // actions. Only spawned for spectatable matches.
    if let Some(spectate_rx) = spectate_rx {
        let forward_tx = merged_tx.clone();
        steps::forward(spectate_rx, move |watcher| forward_tx.send(Inbox::AddSpectator(watcher)).is_ok(), || {});
    }
    if let Some(late_rx) = late_rx {
        let forward_tx = merged_tx.clone();
        steps::forward(late_rx, move |late| forward_tx.send(Inbox::Late(late)).is_ok(), || {});
    }
    if let Some(orders) = orders {
        let forward_tx = merged_tx.clone();
        steps::forward(orders, move |order| forward_tx.send(Inbox::HandOver(order)).is_ok(), || {});
    }
    // A spare sender used to spawn forwarders for reattaching seats. Kept
    // only when reconnection is enabled; doubles as a keep-alive for the
    // merged channel. Non-reconnectable matches drop every `merged_tx` here
    // so the channel disconnects (and the actor returns) once all forwarders
    // exit, exactly as before.
    let attach_forward_tx = reconnect_enabled.then(|| merged_tx.clone());
    // Likewise for spawning inbound-drain forwarders for mid-match spectators.
    let spectate_forward_tx = spectate_enabled.then(|| merged_tx.clone());
    drop(merged_tx);

    // Initial snapshot so clients can read the authoritative state
    // before any action has been processed.
    publish_snapshot(&state, &snapshot_sink);

    // Watchdog: if `BOT_DEADLOCK_TIMEOUT` passes between accepted
    // actions in a no-human (Spectate Bot vs Bot) match, dump the
    // GameSnapshot and panic with a clear message instead of hanging
    // silently on `merged_rx.recv()`. Pure-human matches don't trip
    // this — humans can take their time deciding.
    let mut last_progress_at = Instant::now();
    // When the bots began their latest move. What a player sent before it
    // waited for them to finish, and can't be about where the game is now.
    let mut bots_moved: Option<Instant> = None;
    // For reconnectable matches: once *every* human has dropped, the instant
    // after which we stop waiting for a reattach and end the match. `None`
    // while at least one human is connected (or always, when reconnection is
    // disabled — those matches end immediately on full disconnect instead).
    let mut disconnect_deadline: Option<Instant> =
        (human_seats > 0 && connected_humans == 0).then(|| Instant::now() + reconnect_grace);
    // Rope: which human seat we're currently waiting on, and since when.
    // Reset whenever the expected actor changes or any action is accepted.
    let mut rope: Option<(usize, Instant)> = None;
    // How often in a row it ran out on each seat, without a word from its
    // player: the third time on, the table doesn't wait it out in full.
    let mut ran_out: Vec<u8> = vec![0; n];
    // Chess clock: per-human-seat match-wide time budget (None = exempt /
    // disabled) and the seat currently on the clock with its slice start.
    let mut clock_left: Vec<Option<Duration>> =
        (0..n).map(|i| chess_clock.filter(|_| bots[i].is_none())).collect();
    if let Some(r) = &resumed {
        // What each seat had left, where the match had clocks and still does.
        for (left, was) in clock_left.iter_mut().zip(&r.clock_left) {
            *left = left.map(|full| was.unwrap_or(full));
        }
    }
    let mut clock_since: Option<(usize, Instant)> = None;
    // Take-backs: an undo point before each deliberate human action
    // (`undo`). Kept here, beside the state, never inside it.
    let mut history = undo::UndoHistory::starting_after(resumed.as_ref().map_or(0, |r| r.undo_base));
    // Who has yet to hear that the server restarted.
    let mut unaware: Vec<bool> = vec![resumed.is_some(); n];
    // Seats paying for a cast that stopped for them to tap mana: their
    // taps belong to that cast's point (`undo`).
    let mut paying: Vec<bool> = vec![false; n];
    // A take-back waiting on the other players' answers (`undo::Asked`).
    // While it waits the match is paused: no actions, no bot moves, the rope
    // and the chess clock stopped.
    let mut asked: Option<undo::Asked> = None;
    // Hint searches per seat (`hint::HintJob`): prefetched when a human seat
    // comes to act, joined by its Hint key, cancelled once the game moves.
    let mut hint_jobs: Vec<Option<hint::HintJob>> = (0..n).map(|_| None).collect();
    // And the moves that are weighed for a seat that asked for them.
    let mut option_jobs: Vec<Option<options::Job>> = (0..n).map(|_| None).collect();
    // What a player can ask about, and what is being worked out for them.
    let mut notes = Notes::default();
    let mut why_jobs: Vec<Option<why::Asking>> = (0..n).map(|_| None).collect();
    // The loop that each seat was told it can repeat (`loops`), and the one that is
    // being repeated. Meanwhile nobody else does anything.
    let mut offered: Vec<Option<LoopView>> = vec![None; n];
    let mut again: Option<loops::Run> = None;

    // On its way to another host (`handover`), and what came in while that one
    // was given the game.
    let mut handing: Option<handover::Handover> = None;
    let mut held: VecDeque<Inbox> = VecDeque::new();

    loop {
        if let Some(pulse) = &pulse {
            pulse.note(&state);
        }
        if let Some(run) = &mut again {
            let going = run.go_on(&mut state, &mut bots);
            last_progress_at = Instant::now();
            if let loops::Going::Over(why) = going {
                let run = again.take().expect("looked at above");
                end_loop(&state, &run, why.as_deref(), &mut history, seat_tx, spectator_tx);
                notes.watch.repeated(&state, history.latest());
                publish_snapshot(&state, &snapshot_sink);
                if state.is_game_over() {
                    broadcast_match_over(&state, &mut bots, seat_tx, spectator_tx);
                    return capture_outcome(&state);
                }
            } else {
                if run.is_due(&state) {
                    let (by, done, times) = (run.again.of.seat, run.again.done, run.again.times);
                    broadcast_views(&state, seat_tx, spectator_tx);
                    send_to_all(ServerMsg::Loop(LoopNews::Going { by, done, times }), seat_tx, spectator_tx);
                }
                steps::breathe().await;
                if held.is_empty() {
                    match merged_rx.try_recv() {
                        Ok(msg) => held.push_back(msg),
                        Err(mpsc::TryRecvError::Empty) => continue,
                        Err(mpsc::TryRecvError::Disconnected) => return capture_outcome(&state),
                    }
                }
            }
        }
        hint::cancel_stale(&mut hint_jobs, &state);
        options::cancel_stale(&mut option_jobs, &state);
        // A bot is to act: its thinking is on nobody's clock. The slice ran
        // on until the bots were done, and billed the human for all of it.
        if bots.get(awaited_seat(&state)).is_some_and(|b| b.is_some()) {
            stop_clock(&mut clock_since, &mut clock_left, seat_tx);
        }
        tell_deals(&mut deals, &state, history.latest(), seat_tx, spectator_tx);
        if asked.is_none()
            && again.is_none()
            && drive_bots(
                &mut state,
                &mut bots,
                &mut notes,
                (&mut deals, history.latest()),
                seat_tx,
                spectator_tx,
                &snapshot_sink,
                &mut last_progress_at,
                &mut bots_moved,
                (merged_rx, &mut held),
            )
            .await
        {
            broadcast_match_over(&state, &mut bots, seat_tx, spectator_tx);
            return capture_outcome(&state);
        }
        // A bot that plays for someone leaves nobody waiting: not on a choice
        // the engine keeps for people, nor on a turn its player controls.
        // Unless they stopped for what has come in.
        if asked.is_none()
            && again.is_none()
            && held.is_empty()
            && let actor = awaited_seat(&state)
            && chairs.has_bot(actor)
        {
            let action = plainest_action(&state);
            let began = Instant::now();
            if handle_action(&mut state, actor, action, None, seat_tx, spectator_tx).accepted() {
                bots_moved = Some(began);
                last_progress_at = Instant::now();
                publish_snapshot(&state, &snapshot_sink);
                if state.is_game_over() {
                    broadcast_match_over(&state, &mut bots, seat_tx, spectator_tx);
                    return capture_outcome(&state);
                }
                continue;
            }
        }
        if asked.is_none() {
            let theirs: Vec<bool> = (0..n).map(|i| bots[i].is_some() && !chairs.has_bot(i)).collect();
            let knows = |i: usize| links[i].as_ref().is_none_or(|link| link.protocol() >= 12);
            let open: Vec<bool> =
                (0..n).map(|i| connected[i] && !chairs.is_away(i) && !no_bot_deals[i] && knows(i)).collect();
            if deals.bots_offer(&state, &theirs, &open).is_some() {
                tell_deals(&mut deals, &state, history.latest(), seat_tx, spectator_tx);
            }
        }
        // The bots' thinking is nobody's time: the seat on the clock was billed
        // up to its message, and runs again from here. Its client has been
        // counting down meanwhile, so tell it if that shows.
        let mut clocks_drifted = false;
        if let Some((_, since)) = clock_since.as_mut() {
            clocks_drifted = since.elapsed() >= Duration::from_secs(1);
            *since = Instant::now();
        }
        // The bots may have moved the game into a new turn: points older
        // than the one before it go.
        if history.evict_before(state.turn_number) {
            send_undo_points(&history, seat_tx);
        }

        if human_seats == 0 && watchers.is_empty() {
            return capture_outcome(&state);
        }
        // The bots are done: the position a human now waits on is settled.
        hint::cancel_stale(&mut hint_jobs, &state);
        if again.is_none() {
            hint::prefetch(&mut hint_jobs, &state, |s| bots[s].is_none(), seat_tx);
            // Whoever it is on may have gone round in a loop.
            let on = awaited_seat(&state);
            if connected[on] && bots[on].is_none() {
                notes.watch.look(&state, on, |seat| bots[seat].is_some());
            }
            for (seat, offered) in offered.iter_mut().enumerate() {
                let now = notes.watch.found().filter(|found| found.seat == seat && seat == on && asked.is_none()).map(|found| &found.view);
                if offered.as_ref() != now {
                    *offered = now.cloned();
                    send_to(seat, ServerMsg::Loop(LoopNews::Offer(offered.clone())), seat_tx);
                }
            }
        }

        // A seat whose reconnect grace ran out concedes, unless the players
        // still at it have had a bot sit down there. Not while every human is
        // gone — that is the whole-match grace below, which ends the match
        // rather than handing it to whoever dropped last.
        chairs.go_round(&state, connected, &bots, if reconnect_enabled { reconnect_grace } else { Duration::ZERO });
        // Someone the game waits for who does nothing at all may not be there.
        // Someone who plays an older version can't say that they are, and is
        // given longer.
        if asked.is_some() {
            waited = None;
        } else if waited.map(|(seat, _)| seat) != Some(awaited_seat(&state)) {
            waited = Some((awaited_seat(&state), Instant::now()));
        }
        let others_here = |seat: usize| (0..n).any(|i| i != seat && connected[i] && !state.players[i].eliminated);
        let idle_at: Vec<Option<Instant>> = (0..n)
            .map(|seat| {
                let there = connected[seat] && bots[seat].is_none() && !state.players[seat].eliminated;
                let after = chairs.idle_after().filter(|_| there && !chairs.is_away(seat) && others_here(seat))?;
                if ran_out[seat] >= 2 {
                    return Some(Instant::now());
                }
                let older = links[seat].as_ref().is_some_and(|link| link.protocol() < 12);
                let (_, since) = waited.filter(|(who, _)| *who == seat)?;
                Some(since + after * if older { 3 } else { 1 })
            })
            .collect();
        for (seat, _) in idle_at.iter().enumerate().filter(|(_, at)| at.is_some_and(|at| at <= Instant::now())) {
            chairs.idle(seat);
        }
        let voters: Vec<usize> =
            (0..n).filter(|&i| connected[i] && !state.players[i].eliminated && !chairs.is_away(i)).collect();
        if disconnect_deadline.is_none() {
            let now = Instant::now();
            if let Some((seat, bot)) = chairs.next_bot(&voters, state.turn_number, history.latest(), now) {
                bots[seat] = Some(bot);
                chairs.set_up(&mut state, &bots);
                decision_log::plays_themselves(seat, false);
                paying[seat] = false;
                ran_out[seat] = 0;
                let text = format!("A bot plays for {} until they're back", state.players[seat].name);
                broadcast_notice(&text, seat_tx, spectator_tx);
                continue;
            }
            if let Some(seat) = chairs.time_up(now) {
                if concede_dropped_seat(&mut state, seat, "didn't reconnect", seat_tx, spectator_tx) {
                    broadcast_match_over(&state, &mut bots, seat_tx, spectator_tx);
                    return capture_outcome(&state);
                }
                publish_snapshot(&state, &snapshot_sink);
                continue;
            }
            // Who is away, whenever that is news: how long they have left is
            // not.
            let absent = chairs.absent(&state, &voters, now);
            let news = |seats: &[AbsentSeat]| seats.iter().map(AbsentSeat::without_the_time).collect::<Vec<_>>();
            if std::mem::take(&mut absent_untold) || news(&absent) != news(&absent_shown) {
                send_to_all(ServerMsg::Absent { seats: absent.clone() }, seat_tx, spectator_tx);
                absent_shown = absent;
            }
        }
        if let Some(keep) = &keep {
            match aside.decided(&voters, Instant::now()) {
                Some(aside::Said::Agreed) => {
                    game_record::clocks(&clock_left);
                    return put_aside(&state, keep, seat_tx, spectator_tx);
                }
                Some(aside::Said::PlaysOn(why)) => broadcast_notice(&why, seat_tx, spectator_tx),
                None => {}
            }
            if let Some(asked) = aside.news(&voters) {
                send_to_all(ServerMsg::AsideAsked { asked }, seat_tx, spectator_tx);
            }
        }
        if let Some(mut h) = handing.take() {
            let to = |seat: usize, msg: ServerMsg| send_to(seat, msg, seat_tx);
            let people: Vec<usize> = (0..n).filter(|&i| connected[i]).collect();
            match h.go_on(&people, &voters, Instant::now(), &to) {
                handover::Now::Wait => handing = Some(h),
                handover::Now::Fail(why) => {
                    h.settle(&people, &to);
                    h.order.report.say(handover::Progress::Failed(why));
                }
                handover::Now::Give(host, at) => {
                    game_record::clocks(&clock_left);
                    game_record::checkpoint(&state, game_record::ASIDE);
                    let turn = state.turn_number;
                    match give(&h.order, host, turn, seat_tx, merged_rx, &mut held) {
                        Ok(()) => {
                            let moved = |at| {
                                let code = h.order.game.code.clone();
                                ServerMsg::HandOver { step: HandOver::Moved { host, at, code, turn } }
                            };
                            to(host, moved(String::new()));
                            at.into_iter().for_each(|(seat, at)| to(seat, moved(at)));
                            let name = state.players[host].name.clone();
                            send_to_all(
                                ServerMsg::Notice { text: format!("The game goes on at {name}'s computer") },
                                &[],
                                spectator_tx,
                            );
                            h.order.report.say(handover::Progress::Moved(name));
                            return MatchOutcome { moved: true, ..capture_outcome(&state) };
                        }
                        Err(why) => {
                            let why = format!("{}'s computer {why}", state.players[host].name);
                            h.not_there(why, Instant::now(), &to);
                            handing = Some(h);
                        }
                    }
                }
            }
        }
        let seat_deadline = chairs.wake_at(&voters);
        // How good each player's connection is, for the table to see.
        let networked = links.iter().any(Option::is_some);
        if networked && Instant::now() >= links_due {
            links_due = Instant::now() + wire::PING_EVERY;
            let rtt_ms: Vec<Option<u32>> = (0..n)
                .map(|i| links[i].as_ref().filter(|_| connected[i]).and_then(|l| l.rtt_ms()))
                .collect();
            if rtt_ms != links_shown {
                send_to_all(ServerMsg::Links { rtt_ms: rtt_ms.clone() }, seat_tx, spectator_tx);
                links_shown = rtt_ms;
            }
        }
        // Nobody answered in time: the take-back is declined.
        if asked.as_ref().is_some_and(|a| Instant::now() >= a.deadline) {
            decline_take_back(&mut asked, "no answer in time".into(), seat_tx, spectator_tx);
        }

        // Pick how long to block waiting for the next message:
        // - spectator-only (no human seats): poll on the deadlock watchdog.
        // - all humans gone within the reconnect grace window: poll until
        //   the deadline, then end the match if no one reattached.
        // - otherwise: wait indefinitely (humans deciding mustn't time out).
        let next: Option<Inbox> = if let Some(msg) = held.pop_front() {
            Some(msg)
        } else if human_seats == 0 {
            match steps::next(merged_rx, Some(BOT_DEADLOCK_TIMEOUT)).await {
                Ok(msg) => Some(msg),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if last_progress_at.elapsed() >= BOT_DEADLOCK_TIMEOUT {
                        report_deadlock(&state, last_progress_at.elapsed());
                    }
                    None
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return capture_outcome(&state),
            }
        } else if let Some(deadline) = disconnect_deadline {
            let now = Instant::now();
            if now >= deadline {
                // Grace expired with no reattach — give up on the match, unless
                // it has been left like this before.
                return match keep.as_ref().filter(|keep| keep.again) {
                    Some(keep) => put_aside(&state, keep, seat_tx, spectator_tx),
                    None => capture_outcome(&state),
                };
            }
            match steps::next(merged_rx, Some(deadline - now)).await {
                Ok(msg) => Some(msg),
                Err(mpsc::RecvTimeoutError::Timeout) => None, // loop re-checks the deadline
                Err(mpsc::RecvTimeoutError::Disconnected) => return capture_outcome(&state),
            }
        } else {
            // Chess clock: bill the elapsed slice to the seat that was on
            // the clock, concede on a flag fall, then aim the clock at the
            // current expected actor (telling a newly-clocked seat its
            // remaining time so the client can render a countdown).
            // Paused for a take-back request: nobody's clock runs.
            if chess_clock.is_some() && asked.is_none() {
                let now = Instant::now();
                let prev = clock_since.map(|(s, _)| s).filter(|_| !clocks_drifted);
                bill_clock(&mut clock_left, &mut clock_since);
                if let Some((seat, _)) = clock_since.take()
                    && clock_left[seat].is_some_and(|left| left.is_zero())
                {
                    report_error(seat, "chess clock expired — you concede", seat_tx);
                    let rng = state.rng.position();
                    let events = state.concede(seat);
                    game_record::concede(&state, seat, rng);
                    let wire: Vec<GameEventWire> = crate::net::wire_events(&events);
                    broadcast_update(&state, &wire, seat_tx, spectator_tx);
                    if state.is_game_over() {
                        broadcast_match_over(&state, &mut bots, seat_tx, spectator_tx);
                        return capture_outcome(&state);
                    }
                    continue;
                }
                let actor = awaited_seat(&state);
                if actor < n && clock_left[actor].is_some() && !chairs.no_hurry(actor) {
                    clock_since = Some((actor, now));
                    if prev != Some(actor) {
                        // Broadcast every seat's remaining time so clients
                        // can render both clocks (and see who's burning
                        // time), not just their own countdown.
                        send_clocks(&clock_left, Some(actor), seat_tx);
                        game_record::clocks(&clock_left);
                    }
                }
            }
            // Wake for a flag fall, a dropped seat's grace or a take-back's
            // deadline, whichever is first.
            // A remote bot's answer timing out, too: its seat then falls
            // back to the server's bot (`remote_bot`). And the next look at
            // the connections, at a player who does nothing, and at an offer
            // nobody has answered.
            let wake_at: Option<Instant> = clock_since
                .and_then(|(seat, since)| clock_left[seat].map(|left| since + left))
                .into_iter()
                .chain(seat_deadline)
                .chain(asked.as_ref().map(|a| a.deadline))
                .chain(remote.iter().flatten().filter_map(|h| h.deadline()))
                .chain(networked.then_some(links_due))
                .chain(idle_at.iter().flatten().copied())
                .chain(deals.wake_at())
                .chain(aside.wake_at())
                .chain(handing.as_ref().map(handover::Handover::wake_at))
                .min();
            // Optional rope: bound the wait when a human seat must act. Not
            // while a take-back waits, and it starts over after.
            if asked.is_some() {
                rope = None;
            }
            let rope_deadline = action_timeout.filter(|_| asked.is_none()).and_then(|t| {
                let actor = awaited_seat(&state);
                if actor < n && bots[actor].is_none() && !chairs.no_hurry(actor) {
                    let t = rope_length(t, ran_out[actor], connected[actor]);
                    if rope.map(|(s, _)| s) != Some(actor) {
                        rope = Some((actor, Instant::now()));
                        // Tell the seat its clock started so the client can
                        // render a countdown.
                        if let Some(tx) = seat_tx.get(actor).and_then(|s| s.as_ref()) {
                            let _ = tx.send(ServerMsg::Rope { seconds: t.as_secs() as u32 });
                        }
                    }
                    Some((actor, rope.expect("just set").1 + t))
                } else {
                    rope = None;
                    None
                }
            });
            match rope_deadline {
                // A running chess clock or a dropped seat's grace bounds
                // the wait even without a rope; on expiry the loop
                // re-enters and concedes the flagged or absent seat.
                None => {
                    let wait = wake_at.map(|d| d.saturating_duration_since(Instant::now()));
                    match steps::next(merged_rx, wait).await {
                        Ok(msg) => Some(msg),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return capture_outcome(&state),
                    }
                }
                Some((actor, deadline)) => {
                    let now = Instant::now();
                    if now >= deadline {
                        // Rope expired — act for the seat: AutoDecider's
                        // answer for a pending decision, else pass priority.
                        let action = plainest_action(&state);
                        report_error(
                            actor,
                            "action timeout — the server acted for you",
                            seat_tx,
                        );
                        let accepted =
                            handle_action(&mut state, actor, action, None, seat_tx, spectator_tx).accepted();
                        rope = None;
                        ran_out[actor] = ran_out[actor].saturating_add(1);
                        if accepted {
                            last_progress_at = Instant::now();
                            publish_snapshot(&state, &snapshot_sink);
                        }
                        if state.is_game_over() {
                            broadcast_match_over(&state, &mut bots, seat_tx, spectator_tx);
                            return capture_outcome(&state);
                        }
                        continue;
                    }
                    // The chess clock or a dropped seat's grace may run
                    // out before the rope does.
                    let wait_until = wake_at.map_or(deadline, |c| c.min(deadline));
                    match steps::next(merged_rx, Some(wait_until.saturating_duration_since(now))).await {
                        Ok(msg) => Some(msg),
                        Err(mpsc::RecvTimeoutError::Timeout) => None, // loop re-checks
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            return capture_outcome(&state)
                        }
                    }
                }
            }
        };
        bill_clock(&mut clock_left, &mut clock_since);
        let Some(inbox) = next else { continue };
        let inbox = match inbox {
            Inbox::Late(late::Latecomer { seat, name, look, token, channel }) => {
                let free = bots.get(seat).is_some_and(Option::is_some) && !chairs.has_bot(seat) && !state.players[seat].eliminated;
                if !free || state.is_game_over() {
                    let text = "Nobody can take that seat any more. You're watching the game.".to_string();
                    let _ = channel.tx.send(ServerMsg::Notice { text });
                    Inbox::AddSpectator(Watcher { name, channel })
                } else {
                    let _ = channel.tx.send(ServerMsg::ResumeToken { token });
                    let text = format!("{name} takes over for {}", state.players[seat].name);
                    broadcast_notice(&text, seat_tx, spectator_tx);
                    bots[seat] = None;
                    if let Some(handle) = remote[seat].take() {
                        handle.detach();
                    }
                    names[seat].clone_from(&name);
                    chairs.sit_down(seat, name, look);
                    chairs.set_up(&mut state, &bots);
                    decision_log::plays_themselves(seat, true);
                    human_seats += 1;
                    clock_left[seat] = chess_clock;
                    broadcast_views(&state, seat_tx, spectator_tx);
                    Inbox::Attach(seat, channel)
                }
            }
            inbox => inbox,
        };

        let (seat, msg, came_in) = match inbox {
            Inbox::Late(_) => unreachable!("seen to above"),
            Inbox::FromSeat(seat, msg, came_in) => (seat, msg, came_in),
            Inbox::Disconnected(seat, epoch) => {
                // Ignore a stale disconnect from a connection that was
                // already superseded by a reattach (epoch mismatch).
                if seat < n && connected[seat] && epoch == seat_epoch[seat] {
                    // A take-back it asked for or must answer can't wait.
                    if asked.as_ref().is_some_and(|a| a.by == seat || a.waiting.contains(&seat)) {
                        let reason = format!("{} left the table", state.players[seat].name);
                        decline_take_back(&mut asked, reason, seat_tx, spectator_tx);
                    }
                    connected[seat] = false;
                    connected_humans = connected_humans.saturating_sub(1);
                    // The bots it ran are the server's until it is back.
                    for handle in remote.iter().flatten().filter(|h| h.runner_seat() == seat) {
                        handle.detach();
                    }
                    // A seat still in the game gets the grace to come back,
                    // or — when it can't come back — concedes now, so the
                    // rest of the table never waits on an empty chair.
                    let in_game = !state.players[seat].eliminated && !state.is_game_over();
                    if in_game && chairs.has_bot(seat) {
                        let name = &state.players[seat].name;
                        let text = format!("{name} disconnected — the bot goes on for them");
                        broadcast_notice(&text, seat_tx, spectator_tx);
                    } else if in_game && reconnect_enabled {
                        chairs.leave(seat, reconnect_grace);
                        let name = &state.players[seat].name;
                        let secs = reconnect_grace.as_secs();
                        broadcast_notice(
                            &format!("{name} disconnected — {secs} s to reconnect before they concede"),
                            seat_tx,
                            spectator_tx,
                        );
                    } else if in_game && connected_humans > 0 {
                        if concede_dropped_seat(&mut state, seat, "disconnected", seat_tx, spectator_tx) {
                            broadcast_match_over(&state, &mut bots, seat_tx, spectator_tx);
                            return capture_outcome(&state);
                        }
                        publish_snapshot(&state, &snapshot_sink);
                    }
                    // Humans-gone shutdown keys on humans only: a lurking
                    // spectator must never keep an abandoned match alive (it
                    // has nobody to drive its turns). Reconnectable matches
                    // open the grace window; others end immediately.
                    if connected_humans == 0 {
                        if reconnect_enabled {
                            disconnect_deadline = Some(Instant::now() + reconnect_grace);
                        } else {
                            return capture_outcome(&state);
                        }
                    }
                }
                continue;
            }
            Inbox::Attach(seat, ch) => {
                if seat < n {
                    seat_epoch[seat] += 1;
                    let _ = ch.tx.send(ServerMsg::YourSeat(seat));
                    let _ = ch.tx.send(ServerMsg::MatchStarted);
                    send_table(&ch.tx, true);
                    let _ = ch.tx.send(ServerMsg::View(Box::new(view::project(&state, seat))));
                    // Its take-backs survive the drop, and it hears of one
                    // the table is deciding.
                    let _ = ch.tx.send(ServerMsg::UndoPoints(history.points_for(seat)));
                    if let Some(a) = &asked {
                        let _ = ch.tx.send(a.message());
                    }
                    if let Some(r) = resumed.as_ref().filter(|_| std::mem::take(&mut unaware[seat])) {
                        let _ = ch.tx.send(ServerMsg::Notice { text: r.note.clone() });
                    }
                    if let Some(fwd) = attach_forward_tx.as_ref() {
                        spawn_seat_forwarder(seat, seat_epoch[seat], ch.rx, fwd.clone());
                    }
                    for handle in remote.iter().flatten().filter(|h| h.runner_seat() == seat) {
                        handle.attach(ch.tx.clone());
                    }
                    seat_tx[seat] = Some(ch.tx);
                    links[seat] = ch.link;
                    links_shown.clear();
                    offered[seat] = None;
                    if !connected[seat] {
                        connected[seat] = true;
                        connected_humans += 1;
                    }
                    // Someone's back — cancel any pending grace expiry.
                    if let Some(deadline) = disconnect_deadline.take() {
                        let left = deadline.saturating_duration_since(Instant::now());
                        chairs.put_off(reconnect_grace.saturating_sub(left));
                    }
                    // Theirs again, wherever the bot has got to.
                    seat_again(&mut state, seat, &mut chairs, &mut bots, seat_tx, spectator_tx);
                    absent_untold |= !absent_shown.is_empty();
                    if let Some(tx) = seat_tx[seat].as_ref() {
                        tell_newcomer(tx, watchers, &deals);
                        if let Some(asked) = aside.stands() {
                            let _ = tx.send(ServerMsg::AsideAsked { asked: Some(asked) });
                        }
                    }
                }
                continue;
            }
            Inbox::AddSpectator(Watcher { name, channel: ch }) => {
                // Register a mid-match spectator exactly like a start-time one:
                // sentinel seat, opening handshake, and a hand-hiding view.
                let _ = ch.tx.send(ServerMsg::YourSeat(crate::net::SPECTATOR_SEAT));
                let _ = ch.tx.send(ServerMsg::MatchStarted);
                send_table(&ch.tx, false);
                let _ = ch.tx.send(ServerMsg::View(Box::new(view::project_spectator(&state))));
                if let Some(fwd) = spectate_forward_tx.as_ref() {
                    spawn_spectator_drain(next_spectator, ch.rx, fwd.clone());
                }
                absent_untold |= !absent_shown.is_empty();
                if !deals.views().is_empty() {
                    let _ = ch.tx.send(ServerMsg::Deals { deals: deals.views() });
                }
                let known = !name.is_empty();
                spectator_tx.push(ch.tx);
                watchers.push(talk::Watching { id: next_spectator, name, pace: talk::Pace::default() });
                next_spectator += 1;
                if known {
                    send_to_all(watchers_msg(watchers), seat_tx, spectator_tx);
                }
                continue;
            }
            Inbox::FromSpectator(id, text) => {
                if let Some(at) = watchers.iter().position(|w| w.id == id && !w.name.is_empty()) {
                    let talk::Watching { name, pace, .. } = &mut watchers[at];
                    let back = spectator_tx.get(at);
                    talk::say(crate::net::SPECTATOR_SEAT, name, &text, pace, back, seat_tx, spectator_tx);
                }
                continue;
            }
            Inbox::HandOver(order) => {
                let to = |seat: usize, msg: ServerMsg| send_to(seat, msg, seat_tx);
                if let Some(h) = handing.take() {
                    h.settle(&(0..n).collect::<Vec<_>>(), &to);
                }
                let Some(order) = order else { continue };
                let too_old = |&i: &usize| links[i].as_ref().is_some_and(|link| link.protocol() < 13);
                if let Some(old) = voters.iter().copied().find(too_old) {
                    let why = format!("{} has a version of the game that can't move with it", state.players[old].name);
                    order.report.say(handover::Progress::Failed(why));
                    continue;
                }
                let names = state.players.iter().map(|p| p.name.clone()).collect();
                handing = Some(handover::Handover::begin(*order, names, &voters, Instant::now(), &to));
                continue;
            }
            Inbox::SpectatorLeft(id) => {
                if let Some(at) = watchers.iter().position(|w| w.id == id) {
                    spectator_tx.remove(at);
                    if !watchers.remove(at).name.is_empty() {
                        send_to_all(watchers_msg(watchers), seat_tx, spectator_tx);
                    }
                }
                continue;
            }
        };

        // Someone is there; an auto-pass their client sends says nothing.
        if !matches!(msg, ClientMsg::SubmitAuto(_) | ClientMsg::BotAnswer { .. })
            && let Some(times) = ran_out.get_mut(seat)
        {
            if std::mem::take(times) >= 2 {
                rope = None;
            }
            chairs.stirred(seat);
            waited.take_if(|(who, _)| *who == seat);
        }
        // A bot has their seat, which is theirs again once they want to play.
        // What their client does by itself isn't that.
        if chairs.has_bot(seat) {
            match msg {
                ClientMsg::Here | ClientMsg::SubmitAction(_) | ClientMsg::RequestUndo { .. } => {
                    seat_again(&mut state, seat, &mut chairs, &mut bots, seat_tx, spectator_tx);
                }
                ClientMsg::SubmitAuto(_) => continue,
                _ => {}
            }
        }

        match msg {
            ClientMsg::JoinMatch { .. } => {}
            msg @ (ClientMsg::SubmitAction(_) | ClientMsg::SubmitAuto(_)) => {
                let (action, deliberate) = match msg {
                    ClientMsg::SubmitAction(action) => (action, true),
                    ClientMsg::SubmitAuto(action) => (action, false),
                    _ => unreachable!("matched above"),
                };
                // Next Turn pressed as the client passed by itself makes two
                // passes. The second waited while the bots moved, and then
                // was the player's own main phase gone.
                if matches!(action, GameAction::PassPriority | GameAction::SubmitDecision(_))
                    && bots_moved.is_some_and(|began| came_in < began)
                {
                    continue;
                }
                if again.is_some() && !matches!(action, GameAction::Concede) {
                    if deliberate {
                        report_error(seat, "a loop is being repeated", seat_tx);
                    }
                    continue;
                }
                // Paused for a take-back. A concession is legal at any time
                // (CR 104.3a), and ends the request.
                if let Some(a) = &asked {
                    if !matches!(action, GameAction::Concede) {
                        report_error(seat, &waits(a), seat_tx);
                        continue;
                    }
                    let reason = format!("{} conceded", state.players[seat].name);
                    decline_take_back(&mut asked, reason, seat_tx, spectator_tx);
                }
                // A human's deliberate action keeps an undo point: the state
                // just before it. Not a concession, which may end the game,
                // and not a tap paying for a cast that stopped for it.
                let tap = undo::is_mana_activation(&state, &action);
                let keeps_point = deliberate
                    && bots[seat].is_none()
                    && !matches!(action, GameAction::Concede)
                    && awaited_seat(&state) == seat
                    && !(tap && paying[seat]);
                let point =
                    keeps_point.then(|| history.record(seat, undo::action_label(&state, &action), state.clone()));
                if let Some(id) = point {
                    game_record::undo_point(id);
                }
                // Marked in every client's stream, ahead of what the action
                // sends: a take-back cuts each log and its stats back to here.
                let asked_before = (action_timeout.is_some() && matches!(action, GameAction::SubmitDecision(_)))
                    .then(|| state.clone())
                    .filter(|s| s.pending_decision.is_some());
                let mark = point.map(|id| ServerMsg::UndoMark { id });
                notes.watch.note(&state, seat, &action);
                let applied = handle_action(&mut state, seat, action, mark, seat_tx, spectator_tx);
                if !applied.accepted() {
                    notes.watch.forget(applied == Applied::Rejected);
                }
                // An answer the engine took by asking again (a short
                // mulligan bottoming) is no move, and buys no time.
                let same_move =
                    applied == Applied::Suspended || asked_before.is_some_and(|before| asks_again(&before, &state));
                match applied {
                    Applied::Suspended => paying[seat] = true,
                    Applied::Accepted if !tap => paying[seat] = false,
                    _ => {}
                }
                // The position it sent makes the client drop its countdown,
                // but it is the same move, on the same rope: say how much is
                // left.
                if same_move
                    && applied != Applied::Rejected
                    && let (Some((s, since)), Some(limit)) = (rope, action_timeout)
                    && s == seat
                    && let Some(tx) = seat_tx[seat].as_ref()
                {
                    let limit = rope_length(limit, ran_out[seat], connected[seat]);
                    let left = limit.saturating_sub(since.elapsed()).as_secs() as u32;
                    let _ = tx.send(ServerMsg::Rope { seconds: left });
                }
                // A rejected action changed nothing. A suspended cast tapped
                // its forced pips, so its point stays: it is how the player
                // gets those lands back.
                if let Some(id) = point {
                    if applied == Applied::Rejected {
                        history.discard(id);
                    } else {
                        history.evict_before(state.turn_number);
                        send_undo_points(&history, seat_tx);
                    }
                }
                if applied.accepted() {
                    last_progress_at = Instant::now();
                    if !same_move {
                        rope = None;
                    }
                    publish_snapshot(&state, &snapshot_sink);
                }
                if state.is_game_over() {
                    broadcast_match_over(&state, &mut bots, seat_tx, spectator_tx);
                    return capture_outcome(&state);
                }
            }
            ClientMsg::RequestUndo { to } => {
                if let Some(a) = &asked {
                    report_error(seat, &waits(a), seat_tx);
                    continue;
                }
                if again.is_some() {
                    report_error(seat, "a loop is being repeated", seat_tx);
                    continue;
                }
                let Some((point, before)) = history.peek(seat, to) else {
                    report_error(seat, "nothing to take back", seat_tx);
                    continue;
                };
                // The other people at the table must allow it; bots do. A
                // seat that dropped and may come back can't answer, so it
                // waits for them; a seat gone for good has no say.
                let others = (0..n).filter(|&i| i != seat && bots[i].is_none());
                if let Some(away) = others.clone().find(|&i| chairs.is_empty(i)) {
                    let name = &state.players[away].name;
                    report_error(seat, &format!("{name} is away — a take-back waits for everyone at the table"), seat_tx);
                    continue;
                }
                // Nor can one a bot plays for, who hasn't seen the bot's part
                // of the game: that much can go without them.
                if let Some(away) = chairs.whose_moves(point.id) {
                    let name = &state.players[away].name;
                    let why = format!("that is from before a bot played for {name} — it waits until they're back");
                    report_error(seat, &why, seat_tx);
                    continue;
                }
                let waiting: Vec<usize> = others.filter(|&i| connected[i]).collect();
                if waiting.is_empty() {
                    let to = point.id;
                    if take_back(&mut state, &mut history, &mut bots, seat, Some(to), seat_tx, spectator_tx) {
                        deals.rewound(&state, to);
                        notes.watch.taken_back(to);
                        chairs.set_up(&mut state, &bots);
                        paying.fill(false);
                        rope = None;
                        last_progress_at = Instant::now();
                        publish_snapshot(&state, &snapshot_sink);
                    }
                    continue;
                }
                let a = undo::Asked {
                    by: seat,
                    what: undo::For::TakeBack {
                        to: point.id,
                        label: point.label.clone(),
                        saw: undo::seen_since(point, before, &state),
                    },
                    waiting,
                    deadline: Instant::now() + undo::ASK_FOR,
                };
                send_to_all(a.message(), seat_tx, spectator_tx);
                asked = Some(a);
                rope = None;
                // Stop the chess clock: bill the running slice; nobody's runs.
                stop_clock(&mut clock_since, &mut clock_left, seat_tx);
            }
            ClientMsg::RespondUndo { accept } => {
                // A late answer, to a request already settled, is moot.
                let Some(a) = asked.as_mut() else { continue };
                let name = state.players[seat].name.clone();
                if seat == a.by {
                    if !accept {
                        decline_take_back(&mut asked, format!("{name} withdrew it"), seat_tx, spectator_tx);
                    }
                    continue;
                }
                if !a.waiting.contains(&seat) {
                    continue;
                }
                if !accept {
                    decline_take_back(&mut asked, format!("{name} declined"), seat_tx, spectator_tx);
                    continue;
                }
                a.waiting.retain(|&s| s != seat);
                if !a.waiting.is_empty() {
                    send_to_all(a.message(), seat_tx, spectator_tx);
                    continue;
                }
                // Everyone allowed it.
                let a = asked.take().expect("matched above");
                let to = match a.what {
                    undo::For::TakeBack { to, .. } => to,
                    undo::For::Repeat(of, times) => {
                        again = Some(begin_loop(&state, *of, times, &mut history, seat_tx, spectator_tx));
                        continue;
                    }
                };
                if take_back(&mut state, &mut history, &mut bots, a.by, Some(to), seat_tx, spectator_tx) {
                    deals.rewound(&state, to);
                    notes.watch.taken_back(to);
                    chairs.set_up(&mut state, &bots);
                    paying.fill(false);
                    last_progress_at = Instant::now();
                    publish_snapshot(&state, &snapshot_sink);
                }
            }
            // The host decides whether this table plays with cheats
            // (`TableSettings::allow_cheats`).
            ClientMsg::Debug(_) if table.is_some_and(|t| !t.allow_cheats) => {
                report_error(seat, "cheats are off at this table", seat_tx);
            }
            ClientMsg::Debug(_) if again.is_some() => report_error(seat, "a loop is being repeated", seat_tx),
            ClientMsg::Debug(_) if asked.is_some() => {
                report_error(seat, &waits(asked.as_ref().expect("looked at just now")), seat_tx);
            }
            ClientMsg::Debug(debug) => {
                let what = describe_debug(&debug);
                if apply_debug(&mut state, seat, debug, seat_tx, spectator_tx) {
                    notes.watch.start_over();
                    // Allowed, but not in secret.
                    if table.is_some() {
                        let text = format!("{} cheated: {what}", state.players[seat].name);
                        broadcast_notice(&text, seat_tx, spectator_tx);
                    }
                    last_progress_at = Instant::now();
                    publish_snapshot(&state, &snapshot_sink);
                }
            }
            ClientMsg::VoteForBot { seat: absent, yes } => {
                if connected[seat] && !state.players[seat].eliminated && !chairs.is_away(seat) {
                    chairs.vote(seat, absent, yes);
                }
            }
            ClientMsg::Here => {}
            ClientMsg::Point { at } => {
                if can_point_at(&state, at) && pointing[seat].allows(Instant::now()) {
                    send_to_all(ServerMsg::Pointed { by: seat, at }, seat_tx, spectator_tx);
                }
            }
            ClientMsg::OfferDeal { to, deal } => {
                let too_old = links.get(to).and_then(Option::as_ref).is_some_and(|link| link.protocol() < 12);
                let there = to < n && !chairs.is_away(to) && (connected[to] || bots[to].is_some());
                let offered = if !there {
                    Err("they aren't there to answer")
                } else if too_old {
                    Err("their version of the game doesn't know deals yet")
                } else if !pace[seat].allows(Instant::now()) {
                    Err(talk::TOO_FAST)
                } else {
                    deals.offer(&state, seat, to, deal)
                };
                match offered {
                    Err(why) => report_error(seat, why, seat_tx),
                    Ok(id) if bots[to].is_some() => {
                        let yes = deals.offered_to(to).is_some_and(|offer| deals::bot_agrees(&state, &offer));
                        if let Some(text) = deals.answer(&state, to, id, yes) {
                            broadcast_notice(&text, seat_tx, spectator_tx);
                        }
                    }
                    Ok(_) => {}
                }
            }
            ClientMsg::BotDeals { yes } => no_bot_deals[seat] = !yes,
            ClientMsg::AnswerDeal { id, accept } => {
                if let Some(text) = deals.answer(&state, seat, id, accept) {
                    broadcast_notice(&text, seat_tx, spectator_tx);
                }
            }
            ClientMsg::PutAside { yes } => {
                let too_old = |&i: &usize| links[i].as_ref().is_some_and(|link| link.protocol() < 13);
                let said = if keep.is_none() {
                    Err("this server doesn't keep games for another day".to_string())
                } else if !connected[seat] || state.players[seat].eliminated || chairs.is_away(seat) {
                    Err("only those still playing can put the game aside".to_string())
                } else if let Some(old) = voters.iter().copied().find(too_old) {
                    let name = &state.players[old].name;
                    Err(format!("{name}'s version of the game doesn't know how to put a game aside yet"))
                } else {
                    let names: Vec<String> = state.players.iter().map(|p| p.name.clone()).collect();
                    aside.say(seat, yes, &names, Instant::now()).map_err(String::from)
                };
                match said {
                    Err(why) => report_error(seat, &why, seat_tx),
                    Ok(Some(aside::Said::PlaysOn(why))) => broadcast_notice(&why, seat_tx, spectator_tx),
                    Ok(_) => {}
                }
            }
            ClientMsg::HandOver { answer } => {
                if let Some(h) = &mut handing {
                    h.answer(seat, answer);
                }
            }
            ClientMsg::RequestHint => hint::request(&mut hint_jobs, &state, seat, seat_tx),
            ClientMsg::CompareOptions => options::request(&mut option_jobs, &mut hint_jobs, &state, seat, seat_tx),
            ClientMsg::AskWhy { id } => {
                if let Some(tx) = &seat_tx[seat] {
                    notes.whys.ask(&mut why_jobs[seat], id, seat, tx);
                }
            }
            ClientMsg::RepeatLoop { times: 0 } => {
                if let Some(run) = again.take_if(|run| run.again.of.seat == seat) {
                    end_loop(&state, &run, Some("stopped"), &mut history, seat_tx, spectator_tx);
                    notes.watch.repeated(&state, history.latest());
                    publish_snapshot(&state, &snapshot_sink);
                }
            }
            ClientMsg::RepeatLoop { times } => {
                if let Some(a) = &asked {
                    report_error(seat, &waits(a), seat_tx);
                    continue;
                }
                let here = again.is_none() && awaited_seat(&state) == seat;
                let Some(of) = notes.watch.found().filter(|found| here && found.seat == seat).cloned() else {
                    report_error(seat, "there is no loop to repeat now", seat_tx);
                    continue;
                };
                // As for a take-back: the others have a say, and bots are asked each time
                // round.
                let others = (0..n).filter(|&i| i != seat && bots[i].is_none() && !state.players[i].eliminated);
                let too_old = |&i: &usize| links[i].as_ref().is_some_and(|link| link.protocol() < 13);
                if let Some(away) = others.clone().find(|&i| !connected[i]) {
                    let name = &state.players[away].name;
                    report_error(seat, &format!("{name} is away — repeating a loop waits for everyone at the table"), seat_tx);
                    continue;
                }
                if let Some(old) = others.clone().find(too_old) {
                    let name = &state.players[old].name;
                    report_error(seat, &format!("{name}'s version of the game can't be asked about loops yet"), seat_tx);
                    continue;
                }
                let waiting: Vec<usize> = others.collect();
                let times = times.min(of.view.most);
                rope = None;
                stop_clock(&mut clock_since, &mut clock_left, seat_tx);
                if waiting.is_empty() {
                    again = Some(begin_loop(&state, of, times, &mut history, seat_tx, spectator_tx));
                    continue;
                }
                let what = undo::For::Repeat(Box::new(of), times);
                let a = undo::Asked { by: seat, what, waiting, deadline: Instant::now() + undo::ASK_FOR };
                send_to_all(a.message(), seat_tx, spectator_tx);
                asked = Some(a);
            }
            ClientMsg::Chat { text } => {
                let (name, back) = (&state.players[seat].name, seat_tx[seat].as_ref());
                talk::say(seat, name, &text, &mut pace[seat], back, seat_tx, spectator_tx);
            }
            // Lobby messages are meaningless once a match is under way (the
            // lobby driver consumes them before the match begins), and the
            // transport answers the connection's own.
            ClientMsg::Hello { .. }
            | ClientMsg::Pong { .. }
            | ClientMsg::ConfigureLobby { .. }
            | ClientMsg::JoinByCode { .. }
            | ClientMsg::ListLobbies
            | ClientMsg::CreateLobby { .. }
            | ClientMsg::JoinLobby { .. }
            | ClientMsg::AddBotToLobby
            | ClientMsg::RemoveBotFromLobby
            | ClientMsg::RemoveFromLobby { .. }
            | ClientMsg::PlayAgain { .. }
            | ClientMsg::StartLobby
            | ClientMsg::Resume { .. }
            | ClientMsg::TakeUp { .. }
            | ClientMsg::LeaveLobby
            | ClientMsg::SetLobbyDeck { .. }
            | ClientMsg::NextGame { .. }
            | ClientMsg::Sideboard { .. }
            | ClientMsg::DeckSoFar { .. }
            | ClientMsg::DraftPick { .. }
            | ClientMsg::NewDraft
            | ClientMsg::WinOdds { .. }
            | ClientMsg::SetLook { .. }
            | ClientMsg::SetCube { .. }
            | ClientMsg::Invite { .. }
            | ClientMsg::ListSpectatable
            | ClientMsg::SpectateMatch { .. }
            | ClientMsg::TakeSeat { .. }
            | ClientMsg::ConfigureBot { .. } => {}
            // A volunteer's move for a bot seat it runs; the next poll of
            // that seat's `RemoteBot` plays it. From anyone else, ignored.
            ClientMsg::BotAnswer { seat: bot_seat, request, action } => {
                if let Some(handle) = remote.get(bot_seat).and_then(Option::as_ref)
                    && handle.runner_seat() == seat
                {
                    handle.deliver(request, action);
                }
            }
        }
    }
}

/// The match goes on another day: everyone hears where it is kept, and it ends
/// without a winner. Its record gets the whole state, in case the server is
/// another version of the game by then that plays it differently.
fn put_aside(
    state: &GameState,
    keep: &aside::Keep,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) -> MatchOutcome {
    game_record::checkpoint(state, game_record::ASIDE);
    let msg = ServerMsg::PutAside { code: keep.code.clone(), turn: state.turn_number };
    send_to_all(msg, seat_tx, spectator_tx);
    MatchOutcome { aside: true, ..capture_outcome(state) }
}

/// Give the game to seat `host`'s computer, and wait until it has it. Nothing
/// else happens meanwhile: what comes in is `held` for later. An error says what
/// the computer did.
fn give(
    order: &handover::Order,
    host: usize,
    turn: u32,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    inbox: &mpsc::Receiver<Inbox>,
    held: &mut VecDeque<Inbox>,
) -> Result<(), String> {
    let pieces = order.pieces(turn).map_err(|e| {
        eprintln!("match: can't read {}: {e}", order.record.display());
        "couldn't be given the game".to_string()
    })?;
    let tx = seat_tx[host].as_ref().ok_or("is gone")?;
    if !pieces.into_iter().all(|piece| tx.send(piece).is_ok()) {
        return Err("is gone".into());
    }
    let until = Instant::now() + handover::KEEP_FOR;
    loop {
        let msg = inbox.recv_timeout(until.saturating_duration_since(Instant::now())).map_err(|_| "didn't answer")?;
        match msg {
            Inbox::FromSeat(seat, ClientMsg::HandOver { answer: HandOverAnswer::Kept { ok } }, _) if seat == host => {
                return if ok { Ok(()) } else { Err("couldn't keep the game".into()) };
            }
            msg => {
                let gone = matches!(msg, Inbox::Disconnected(seat, _) if seat == host);
                held.push_back(msg);
                if gone {
                    return Err("is gone".into());
                }
            }
        }
    }
}

/// What is news about the deals: what someone broke, and how they stand now.
/// `point` is the latest undo point.
fn tell_deals(
    deals: &mut deals::Deals,
    state: &GameState,
    point: u64,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    for text in deals.look(state, point) {
        broadcast_notice(&text, seat_tx, spectator_tx);
    }
    deals.time_up(state, Instant::now());
    if let Some(deals) = deals.news() {
        send_to_all(ServerMsg::Deals { deals }, seat_tx, spectator_tx);
    }
}

/// Who watches, as the table is told.
fn watchers_msg(watchers: &[talk::Watching]) -> ServerMsg {
    ServerMsg::Watchers { names: watchers.iter().filter(|w| !w.name.is_empty()).map(|w| w.name.clone()).collect() }
}

/// What someone who has just come back would have heard, had they been here.
fn tell_newcomer(tx: &mpsc::Sender<ServerMsg>, watchers: &[talk::Watching], deals: &deals::Deals) {
    if watchers.iter().any(|w| !w.name.is_empty()) {
        let _ = tx.send(watchers_msg(watchers));
    }
    if !deals.views().is_empty() {
        let _ = tx.send(ServerMsg::Deals { deals: deals.views() });
    }
}

/// `seat`'s player is back in it, wherever the bot has got to that played for
/// them, if one did.
fn seat_again(
    state: &mut GameState,
    seat: usize,
    chairs: &mut stand_in::Chairs,
    bots: &mut [Option<Box<dyn Bot>>],
    seat_tx: &mut [Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    if bots[seat].take().is_some() {
        chairs.set_up(state, bots);
        decision_log::plays_themselves(seat, true);
    }
    let name = &state.players[seat].name;
    match chairs.come_back(seat) {
        Some(stand_in::Back::InTime) => broadcast_notice(&format!("{name} reconnected"), seat_tx, spectator_tx),
        Some(stand_in::Back::AfterBot(turn)) => {
            // It has more to say to them than to the others.
            let them = seat_tx[seat].take();
            broadcast_notice(&format!("{name} is back"), seat_tx, spectator_tx);
            seat_tx[seat] = them;
            let text = format!("You're back. A bot has played for you since turn {turn}.");
            broadcast_notice(&text, &seat_tx[seat..=seat], &[]);
        }
        None => {}
    }
}

/// Whether everyone at the table can see `at`: a card in someone's hand or
/// library is nothing to point at, and its id nobody else's business.
fn can_point_at(state: &GameState, at: Mark) -> bool {
    let id = match at {
        Mark::Player(seat) => return seat < state.players.len(),
        Mark::Card(id) => id,
    };
    state.battlefield_find(id).is_some()
        || state.exile.iter().any(|c| c.id == id)
        || state.players.iter().any(|p| p.graveyard.iter().chain(p.command.iter()).any(|c| c.id == id))
        || state.stack.iter().any(|item| match item {
            StackItem::Spell { card, .. } => card.id == id,
            StackItem::Trigger { source, .. } => *source == id,
        })
}

/// Deal each player's library and hand their own card ids in random order.
/// The view gives a hidden card's id, and a deck's cards are numbered in list
/// order, so the ids said which cards an opponent held. Before the first
/// action, when nothing else refers to those cards yet.
fn scramble_card_ids(state: &mut GameState) {
    use rand::seq::SliceRandom;
    for p in &mut state.players {
        let p: &mut crate::player::PlayerData = p;
        let mut ids: Vec<CardId> = p.library.iter().chain(p.hand.iter()).map(|c| c.id).collect();
        ids.shuffle(&mut rand::rng());
        for (card, id) in p.library.iter_mut().chain(p.hand.iter_mut()).zip(ids) {
            card.id = id;
        }
    }
}

/// Clamp a player-supplied display name (seat or lobby name) to something
/// safe to broadcast: control characters dropped, whitespace collapsed,
/// truncated to `max` characters, trimmed. `None` once nothing printable is
/// left, so callers can fall back to a generated name. Both ride the lobby
/// list to every browsing connection, so they get chat's treatment.
pub(crate) fn sanitize_name(raw: &str, max: usize) -> Option<String> {
    let mut out = String::new();
    let mut pending_space = false;
    for c in raw.chars() {
        if c.is_control() {
            continue;
        }
        if c.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if pending_space && out.chars().count() < max {
            out.push(' ');
            pending_space = false;
        }
        if out.chars().count() >= max {
            break;
        }
        out.push(c);
    }
    let trimmed = out.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

/// Sanitize an inbound chat line: strip control characters, trim, and
/// clamp to 200 chars (on a char boundary). `None` for an empty result.
pub(crate) fn sanitize_chat(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

fn publish_snapshot(state: &GameState, sink: &Option<SnapshotSink>) {
    let Some(sink) = sink else { return };
    // One refcounted clone of the live state. The `GameSnapshot` capture and
    // the JSON serialization that the export consumer needs are deferred to
    // `SnapshotSinkState::snapshot` / `full_state`, since the vast majority
    // of publishes are overwritten by the next action before anyone reads
    // them.
    let shared = Arc::new(state.clone());
    if let Ok(mut guard) = sink.lock() {
        guard.state = Some(shared);
    }
}

/// Poll every bot seat to a fixed point (repeat until a full pass produces
/// no actions). Returns `true` if the game ended. The bots keep the `deals`
/// they made, which come with the latest undo point. Updates
/// `last_progress_at` on each accepted bot action so the watchdog can tell
/// "thinking forever" from "ended the game", and `moved` to when the latest
/// began.
///
/// Where nobody in the game is a person any more, its turns don't come back to
/// one: what has come in to the `inbox` is then seen to between two moves, and
/// goes to the end of what is `held`. Without that, a player who was out and left
/// had the bots play on to the end, for nobody.
#[allow(clippy::too_many_arguments)]
async fn drive_bots(
    state: &mut GameState,
    bots: &mut [Option<Box<dyn Bot>>],
    notes: &mut Notes,
    (deals, point): (&mut deals::Deals, u64),
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
    snapshot_sink: &Option<SnapshotSink>,
    last_progress_at: &mut Instant,
    moved: &mut Option<Instant>,
    (inbox, held): (&mpsc::Receiver<Inbox>, &mut VecDeque<Inbox>),
) -> bool {
    let mut budget: usize = BOT_TICK_BUDGET;
    let mut budget_turn = state.turn_number;
    let_bots_talk(state, bots, seat_tx, spectator_tx);
    // Whether somebody is there who could ask about it.
    let people = seat_tx.iter().any(Option::is_some);
    let may_ask = people && hint::hints_enabled();
    loop {
        let mut any_acted = false;
        for seat in 0..bots.len() {
            let Some(bot) = bots[seat].as_mut() else { continue };
            // The same position gets the same reply: a take-back can't
            // fish for a better one (`undo::pin_bot`).
            let pinned = undo::pin_bot(state, seat);
            // CR 724.5: a controlled player's moves are their controller's.
            // A bot knows only its own seat, so it plays the other one as
            // plainly as it can; without it the match stood still.
            let (actor, awaited) = (expected_actor(state, &GameAction::PassPriority), awaited_seat(state));
            let may_ask = may_ask && bot.plays_to_win();
            if may_ask {
                why::listen();
            }
            let next = if awaited == actor {
                let seen = state.as_seen_by(seat);
                bot.next_action(seen.as_ref().unwrap_or(state), seat)
            } else {
                (awaited == seat).then(|| controlled_move(state, actor))
            };
            drop(pinned);
            let found = why::heard();
            let Some(action) = next else {
                continue;
            };
            let action = deals.keep(state, seat, action);
            let id = if may_ask { notes.whys.note(state, seat, &action, found) } else { None };
            let watched = people && !loops::is_nothing(&action);
            if watched {
                notes.watch.note(state, seat, &action);
            }
            // Only count the action if it actually changed state. A rejected
            // action (wrong priority, illegal move, etc.) must not count as
            // progress — otherwise the loop burns the entire budget retrying
            // the same failing action.
            let began = Instant::now();
            let mark = id.map(|id| ServerMsg::BotMove { id, seat });
            let applied = handle_action(state, seat, action, mark, seat_tx, spectator_tx);
            if !applied.accepted() {
                id.into_iter().for_each(|id| notes.whys.strike(id));
                if watched {
                    notes.watch.forget(applied == Applied::Rejected);
                }
            }
            if applied.accepted() {
                *moved = Some(began);
                tell_deals(deals, state, point, seat_tx, spectator_tx);
                publish_snapshot(state, snapshot_sink);
                *last_progress_at = Instant::now();
                if state.is_game_over() {
                    return true;
                }
                let_bots_talk(state, bots, seat_tx, spectator_tx);
                any_acted = true;
                steps::breathe().await;
                let among_bots = bots.iter().zip(&state.players).all(|(bot, p)| bot.is_some() || p.eliminated);
                if among_bots && let Ok(came) = inbox.try_recv() {
                    held.push_back(came);
                    return false;
                }
            }
        }
        if !any_acted {
            return false;
        }
        // Progress every tick but no game end (priority ping-pong, infinite
        // trigger chain): dump the state before panicking. A new turn is
        // progress; the budget catches a loop inside one.
        if state.turn_number != budget_turn {
            budget_turn = state.turn_number;
            budget = BOT_TICK_BUDGET;
        }
        if budget == 0 {
            report_deadlock(state, Duration::from_secs(0));
        }
        budget -= 1;
    }
}

/// Dump the live `GameSnapshot` (plus diagnostic metadata) to
/// `deadlock-t<turn>-<unix>.json` in [`dump_dir`]. Returns
/// the file path on success, `None` if dir-create / serialize / write
/// failed. Pure I/O — no panic, no logging — so tests can invoke it
/// directly to verify the output schema.
pub fn dump_deadlock_state(state: &GameState, elapsed: Duration) -> Option<std::path::PathBuf> {
    use std::fs;
    use web_time::{SystemTime, UNIX_EPOCH};

    let dir = dump_dir();
    fs::create_dir_all(dir).ok()?;
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let path = dir.join(format!(
        "deadlock-t{}-{unix}-{nanos:09}.json",
        state.turn_number
    ));

    let snapshot = GameSnapshot::capture(state);
    // Best-effort full-state dump: the bit-exact `GameState` includes
    // pending_decision, suspend_signal, delayed_triggers and
    // continuous_effects, which the snapshot omits. A serialization failure
    // falls through to `null` and ships just the snapshot.
    let full_state = serde_json::to_value(state).unwrap_or(serde_json::Value::Null);
    let json = serde_json::to_string_pretty(&serde_json::json!({
        "kind": "bot_deadlock",
        "elapsed_secs": elapsed.as_secs(),
        "turn": state.turn_number,
        "step": format!("{:?}", state.step),
        "active_player": state.active_player_idx,
        "priority": state.player_with_priority(),
        "stack_len": state.stack.len(),
        "pending_decision": state.pending_decision.is_some(),
        "snapshot": snapshot,
        "full_state": full_state,
    }))
    .ok()?;
    fs::write(&path, json).ok()?;
    Some(path)
}

/// Watchdog tripwire: dump the state and panic. Called by both the
/// wall-clock deadlock detector (`merged_rx.recv_timeout` exhaustion in
/// `run_match_full`) and the per-tick budget detector
/// (`BOT_TICK_BUDGET` exhaustion in `drive_bots`).
fn report_deadlock(state: &GameState, elapsed: Duration) -> ! {
    let written = dump_deadlock_state(state, elapsed);
    eprintln!(
        "BOT DEADLOCK detected after {elapsed:?} idle on turn {} {:?} \
         (active={}, priority={}, stack={}).",
        state.turn_number,
        state.step,
        state.active_player_idx,
        state.player_with_priority(),
        state.stack.len(),
    );
    if let Some(p) = written.as_ref() {
        eprintln!("  state dumped → {}", p.display());
    } else {
        eprintln!("  (state dump failed; check the permissions of {})", dump_dir().display());
    }
    panic!(
        "bot deadlock — no accepted action for {:?}; see {}/deadlock-*.json",
        elapsed,
        dump_dir().display(),
    );
}

/// Whatever the bots have to say about what just happened (`in_character`).
fn let_bots_talk(
    state: &GameState,
    bots: &mut [Option<Box<dyn Bot>>],
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    for (seat, bot) in bots.iter_mut().enumerate() {
        if let Some(text) = bot.as_mut().and_then(|bot| bot.says(state, seat)) {
            let name = state.players[seat].name.clone();
            send_to_all(ServerMsg::Chat { seat, name, text: text.into() }, seat_tx, spectator_tx);
        }
    }
}

fn broadcast_match_over(
    state: &GameState,
    bots: &mut [Option<Box<dyn Bot>>],
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    let_bots_talk(state, bots, seat_tx, spectator_tx);
    send_to_all(ServerMsg::MatchOver { winner: state.game_over.unwrap_or(None) }, seat_tx, spectator_tx);
}

/// A line of table news (a seat dropped, came back) for every human seat and
/// spectator's game log.
fn broadcast_notice(
    text: &str,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    let msg = ServerMsg::Notice { text: text.to_string() };
    for tx in seat_tx.iter().flatten().chain(spectator_tx) {
        let _ = tx.send(msg.clone());
    }
}

/// Concede for `seat`, which dropped and can't or didn't come back (CR
/// 104.3a), telling the table why. Returns `true` if that ended the game.
fn concede_dropped_seat(
    state: &mut GameState,
    seat: usize,
    why: &str,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) -> bool {
    // Out some other way while it was gone: nothing left to concede.
    if state.players[seat].eliminated || state.is_game_over() {
        return false;
    }
    broadcast_notice(&format!("{} {why}", state.players[seat].name), seat_tx, spectator_tx);
    let rng = state.rng.position();
    let events = state.concede(seat);
    game_record::concede(state, seat, rng);
    let wire: Vec<GameEventWire> = crate::net::wire_events(&events);
    broadcast_update(state, &wire, seat_tx, spectator_tx);
    state.is_game_over()
}

/// What the server does for a seat nobody plays right now: the engine's own
/// answer to what it was asked, or a pass.
fn plainest_action(state: &GameState) -> GameAction {
    use crate::decision::Decider;
    match &state.pending_decision {
        Some(pd) => GameAction::SubmitDecision(crate::decision::AutoDecider.decide(&pd.decision)),
        None => GameAction::PassPriority,
    }
}

/// A bot's move for `seat`, a player it controls: [`plainest_action`], or
/// where a rule refuses that (an attack requirement), what a bot in that seat
/// would do.
fn controlled_move(state: &GameState, seat: usize) -> GameAction {
    let plain = plainest_action(state);
    if state.would_accept(plain.clone()) {
        return plain;
    }
    HeuristicBot::new().next_action(state, seat).unwrap_or(plain)
}

/// Broadcast a single combined `Update` (events + post-action view) to every
/// seat and spectator — one length-prefixed write/flush per recipient instead
/// of a back-to-back `Events` + `View` pair. Spectators always get seat 0's
/// projection for a stable POV.
fn broadcast_update(
    state: &GameState,
    wire_events: &[GameEventWire],
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    replay::log_events(state, wire_events);
    undo::note_seen(state, wire_events);
    for (i, maybe_tx) in seat_tx.iter().enumerate() {
        if let Some(tx) = maybe_tx {
            let view = Box::new(view::project(state, i));
            let _ = tx.send(ServerMsg::Update { events: events_seen_in(&view, wire_events), view });
        }
    }
    for tx in spectator_tx {
        let view = Box::new(view::project_spectator(state));
        let _ = tx.send(ServerMsg::Update { events: events_seen_in(&view, wire_events), view });
    }
}

/// `events` as whoever gets `view` hears of them: a card someone else drew,
/// unless `view` shows it in their hand, goes by no card's id. A client knows
/// the names of the cards it has seen by their ids, so one that went back to
/// a library was named when it was drawn.
fn events_seen_in(view: &crate::net::ClientView, events: &[GameEventWire]) -> Vec<GameEventWire> {
    use crate::net::HandCardView;
    let mut events = events.to_vec();
    for ev in &mut events {
        if let GameEventWire::CardDrawn { player, card_id } = ev
            && *player != view.your_seat
            && !view.players.get(*player).is_some_and(|p| {
                p.hand.iter().any(|c| matches!(c, HandCardView::Known(k) if k.id == *card_id))
            })
        {
            *card_id = NO_CARD;
        }
    }
    events
}

/// The id of no card.
const NO_CARD: CardId = CardId(u32::MAX);

/// Whether `now` asks what `before` asked with nothing else changed.
fn asks_again(before: &GameState, now: &GameState) -> bool {
    let question = |s: &GameState| s.pending_decision.as_ref().map(|p| format!("{:?}", p.decision));
    let whole = |s: &GameState| serde_json::to_string(s).ok();
    question(before) == question(now) && whole(before) == whole(now)
}

/// What became of an action `handle_action` applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Applied {
    Accepted,
    /// `ManualTapRequired`: the cast stopped for the player to tap mana, with
    /// its forced pips already tapped — rejected, but the state changed.
    Suspended,
    Rejected,
}

impl Applied {
    fn accepted(self) -> bool {
        self == Applied::Accepted
    }
}

/// Apply one action and broadcast results.
///
/// `mark`: what every stream says ahead of what the action sends, such as
/// the undo point kept for it (`ServerMsg::UndoMark`) — when it changes the
/// state, so a rejected action leaves no mark.
fn handle_action(
    state: &mut GameState,
    seat: usize,
    action: GameAction,
    mut mark: Option<ServerMsg>,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) -> Applied {
    let mut send_mark = || {
        if let Some(mark) = mark.take() {
            send_to_all(mark, seat_tx, spectator_tx);
        }
    };
    // CR 104.3a — a concession is legal at any time, by the conceding seat,
    // regardless of whose priority it is. Route it straight to the *sending*
    // seat (so a client can't concede on another's behalf) instead of through
    // the priority-gated `perform_action` path.
    if matches!(action, GameAction::Concede) {
        let rec = game_record::before_action(state, &action);
        let events = state.concede(seat);
        let outcome = if events.is_empty() { game_record::Outcome::Rejected } else { game_record::Outcome::Accepted };
        game_record::after_action(state, seat, rec, outcome);
        if events.is_empty() {
            return Applied::Rejected; // already eliminated / game already over
        }
        let wire_events: Vec<GameEventWire> = crate::net::wire_events(&events);
        broadcast_update(state, &wire_events, seat_tx, spectator_tx);
        return Applied::Accepted;
    }

    // CR 724.5 — while a player is controlled, their controller makes every
    // choice for them, so the controller's connection may send the action.
    let expected = awaited_seat(state);
    if seat != expected {
        let err = format!("It's {}'s turn to act", state.players[expected].name);
        report_error(seat, &err, seat_tx);
        return Applied::Rejected;
    }
    // Prepared against the pre-action state (the shadow bot needs the
    // position the human decided in), committed only if the action
    // applies — a rejected action was never a decision.
    let shadow_line = decision_log::prepare(state, seat, &action);
    let answering = matches!(action, GameAction::SubmitDecision(_)) && state.pending_decision.is_some();
    let rec = game_record::before_action(state, &action);
    let result = state.perform_action(action);
    game_record::after_action(state, seat, rec, game_record::Outcome::of(&result));
    match result {
        Ok(events) => {
            decision_log::commit(shadow_line);
            let wire_events: Vec<GameEventWire> = crate::net::wire_events(&events);
            undo::note_exiled(state, &events);
            send_mark();
            broadcast_update(state, &wire_events, seat_tx, spectator_tx);
            Applied::Accepted
        }
        Err(e) => {
            // `ManualTapRequired` tapped the cost's forced colored sources
            // before stopping for the player's generic choice — that's a
            // real state change, so push an updated view (the normal error
            // path sends none) so the client sees the tapped sources.
            let suspended = matches!(e, crate::game::GameError::ManualTapRequired { .. });
            // A refused answer to a replay ask (an activation's exile pick
            // whose mana then fell short) drops the ask: the engine never
            // re-poses it. Without a fresh view the client kept the modal
            // open over nothing, with no way to close it (Gallia, Tragic Host).
            let dropped = answering && state.pending_decision.is_none();
            if suspended || dropped {
                send_mark();
                for (i, maybe_tx) in seat_tx.iter().enumerate() {
                    if let Some(tx) = maybe_tx {
                        let _ = tx.send(ServerMsg::View(Box::new(view::project(state, i))));
                    }
                }
                for tx in spectator_tx {
                    let _ = tx.send(ServerMsg::View(Box::new(view::project_spectator(state))));
                }
            }
            report_error(seat, &player_facing_error(state, seat, &e), seat_tx);
            if suspended { Applied::Suspended } else { Applied::Rejected }
        }
    }
}

/// Send `msg` to every seat and spectator.
fn send_to_all(msg: ServerMsg, seat_tx: &[Option<mpsc::Sender<ServerMsg>>], spectator_tx: &[mpsc::Sender<ServerMsg>]) {
    for tx in seat_tx.iter().flatten().chain(spectator_tx) {
        let _ = tx.send(msg.clone());
    }
}

/// Tell one seat, if a person sits there.
fn send_to(seat: usize, msg: ServerMsg, seat_tx: &[Option<mpsc::Sender<ServerMsg>>]) {
    if let Some(tx) = &seat_tx[seat] {
        let _ = tx.send(msg);
    }
}

/// Bill the running slice to the seat on the clock; its next one starts now.
fn bill_clock(clock_left: &mut [Option<Duration>], clock_since: &mut Option<(usize, Instant)>) {
    let Some((seat, since)) = clock_since else { return };
    let now = Instant::now();
    if let Some(left) = clock_left[*seat].as_mut() {
        *left = left.saturating_sub(now - *since);
    }
    *since = now;
}

/// Every seat's remaining chess-clock time, and whose is `running` (`None`:
/// nobody's, while a take-back request waits).
fn send_clocks(clock_left: &[Option<Duration>], running: Option<usize>, seat_tx: &[Option<mpsc::Sender<ServerMsg>>]) {
    let seats: Vec<Option<u32>> = clock_left.iter().map(|l| l.map(|d| d.as_secs() as u32)).collect();
    for (i, tx) in seat_tx.iter().enumerate() {
        if let Some(tx) = tx.as_ref() {
            let _ = tx.send(ServerMsg::Clock {
                seconds: clock_left.get(i).copied().flatten().unwrap_or_default().as_secs() as u32,
                seats: seats.clone(),
                running,
            });
        }
    }
}

/// Stop the running clock, if any: bill its seat up to now and tell the table
/// nobody's runs. A seat left with nothing concedes when the clock next comes
/// back to it.
fn stop_clock(
    clock_since: &mut Option<(usize, Instant)>,
    clock_left: &mut [Option<Duration>],
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
) {
    bill_clock(clock_left, clock_since);
    if clock_since.take().is_some() {
        send_clocks(clock_left, None, seat_tx);
    }
}

/// Rewind the match to `seat`'s undo point `to` (its latest for `None`) and
/// tell the table; whether there was one.
#[allow(clippy::too_many_arguments)]
fn take_back(
    state: &mut GameState,
    history: &mut undo::UndoHistory,
    bots: &mut [Option<Box<dyn Bot>>],
    seat: usize,
    to: Option<u64>,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) -> bool {
    let Some(saw) = history.peek(seat, to).map(|(point, before)| undo::seen_since(point, before, state)) else {
        return false;
    };
    let Some((point, before)) = history.take(seat, to) else { return false };
    state.rewind_to(before);
    for bot in bots.iter_mut().flatten() {
        bot.rewound();
    }
    broadcast_rewind(state, &point, saw, seat_tx, spectator_tx);
    send_undo_points(history, seat_tx);
    true
}

/// End the pending take-back request without a rewind, for `reason`.
fn decline_take_back(
    asked: &mut Option<undo::Asked>,
    reason: String,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    if let Some(a) = asked.take() {
        send_to_all(a.declined(reason), seat_tx, spectator_tx);
    }
}

/// Why nothing can be done now, while the table is asked something.
fn waits(asked: &undo::Asked) -> String {
    format!("{} is waiting for an answer", asked.what.name())
}

/// What is kept of a match for its players to ask about: why the bots did what they did,
/// and whether somebody goes round in a loop.
#[derive(Default)]
struct Notes {
    whys: why::Notebook,
    watch: loops::Watch,
}

/// What is taken back with it.
fn repeated(times: u32) -> String {
    format!("repeated a loop {}", loops::so_often(times))
}

/// `of` is repeated from `state` on. The whole of it is one thing to take back.
fn begin_loop(
    state: &GameState,
    of: loops::Loop,
    times: u32,
    history: &mut undo::UndoHistory,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) -> loops::Run {
    let id = history.record(of.seat, repeated(times), state.clone());
    game_record::undo_point(id);
    game_record::repeats(true);
    send_to_all(ServerMsg::UndoMark { id }, seat_tx, spectator_tx);
    loops::Run::new(of, times)
}

/// That is over, and the table sees what came of it. `why`: what kept it from going on.
fn end_loop(
    state: &GameState,
    run: &loops::Run,
    why: Option<&str>,
    history: &mut undo::UndoHistory,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    let (by, done) = (run.again.of.seat, run.again.done);
    let said = loops::summed_up(&state.players[by].name, &run.again, why);
    if why.is_some() {
        history.relabel(history.latest(), if done > 0 { repeated(done) } else { "began a loop again".into() });
    }
    game_record::repeats(false);
    broadcast_views(state, seat_tx, spectator_tx);
    send_to_all(ServerMsg::Loop(LoopNews::Over { by, said }), seat_tx, spectator_tx);
    send_undo_points(history, seat_tx);
}

/// Play `action` with nobody hearing of it: one of very many, whose sum they see.
fn quiet_action(state: &mut GameState, seat: usize, action: GameAction) -> Result<(), String> {
    let rec = game_record::before_action(state, &action);
    let result = state.perform_action(action);
    game_record::after_action(state, seat, rec, game_record::Outcome::of(&result));
    let Ok(events) = result else { return Err("it couldn't go on".into()) };
    let wire = crate::net::wire_events(&events);
    replay::log_events(state, &wire);
    undo::note_seen(state, &wire);
    undo::note_exiled(state, &events);
    Ok(())
}

/// Send each human seat its undo points.
fn send_undo_points(history: &undo::UndoHistory, seat_tx: &[Option<mpsc::Sender<ServerMsg>>]) {
    for (seat, tx) in seat_tx.iter().enumerate() {
        if let Some(tx) = tx {
            let _ = tx.send(ServerMsg::UndoPoints(history.points_for(seat)));
        }
    }
}

/// Tell every seat and spectator the match was rewound — `point`'s seat
/// took it back, having seen `saw` since — and send each the view of the
/// restored state.
fn broadcast_rewind(
    state: &GameState,
    point: &undo::UndoPoint,
    saw: Vec<String>,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    replay::log_rewind(point.seat, &point.label, &saw);
    game_record::rewound(state, point.id);
    let rewound = ServerMsg::Rewound { by: point.seat, label: point.label.clone(), to: point.id, saw };
    for (i, maybe_tx) in seat_tx.iter().enumerate() {
        if let Some(tx) = maybe_tx {
            let _ = tx.send(rewound.clone());
            let _ = tx.send(ServerMsg::View(Box::new(view::project(state, i))));
        }
    }
    for tx in spectator_tx {
        let _ = tx.send(rewound.clone());
        let _ = tx.send(ServerMsg::View(Box::new(view::project_spectator(state))));
    }
}

/// Look up a card by name for the debug console, tolerant of casing.
/// Tries an exact match first (cheap), then falls back to a linear
/// case-insensitive scan over every known factory so users can type
/// `ghor-clan rampager` instead of `Ghor-Clan Rampager`.
fn lookup_debug_card(name: &str) -> Option<crate::card::CardDefinition> {
    if let Some(def) = crate::catalog::lookup_by_name(name) {
        return Some(def);
    }
    let target = name.trim().to_ascii_lowercase();
    for factory in crate::catalog::all_known_factories() {
        let def = factory();
        if def.name.eq_ignore_ascii_case(&target) {
            return Some(def);
        }
        if let Some(back) = def.back_face.as_ref()
            && back.name.eq_ignore_ascii_case(&target)
        {
            return Some(def);
        }
    }
    None
}

/// What a cheat did, for the table's log: "added 3 red mana".
fn describe_debug(debug: &DebugAction) -> String {
    match debug {
        DebugAction::AddMana { color, amount } => match color {
            Some(c) => format!("added {amount} {} mana", format!("{c:?}").to_lowercase()),
            None => format!("added {amount} colorless mana"),
        },
        DebugAction::AddCardToHand { name } => format!("put {name} into their hand"),
        DebugAction::AdjustLife { delta } => format!("changed their life by {delta:+}"),
    }
}

/// Apply a debug-console cheat directly to the authoritative state and
/// broadcast a fresh view to every seat (no events: these bypass the rules).
/// Returns `true` on success. Out-of-range seats and unknown card names are
/// silently dropped; it's a developer tool.
fn apply_debug(
    state: &mut GameState,
    seat: usize,
    debug: DebugAction,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) -> bool {
    if seat >= state.players.len() {
        return false;
    }
    let changed = match debug {
        DebugAction::AddMana { color, amount } => {
            if amount == 0 {
                return false;
            }
            match color {
                Some(c) => state.players[seat].mana_pool.add(c, amount),
                None => state.players[seat].mana_pool.add_colorless(amount),
            }
            true
        }
        DebugAction::AddCardToHand { name } => {
            match lookup_debug_card(&name) {
                Some(def) => {
                    state.add_card_to_hand(seat, def);
                    true
                }
                None => {
                    report_error(seat, &format!("debug: unknown card '{name}'"), seat_tx);
                    false
                }
            }
        }
        DebugAction::AdjustLife { delta } => {
            if delta == 0 {
                return false;
            }
            // Routes through the team-aware helper so that in 2HG the
            // shared pool is the one nudged, not the individual seat's
            // dormant `life` field.
            state.adjust_life(seat, delta);
            true
        }
    };
    if !changed {
        return false;
    }
    // Before anyone sees it, as with an action: a server that dies here
    // brings back the board its players last saw.
    game_record::checkpoint(state, "debug");
    broadcast_views(state, seat_tx, spectator_tx);
    true
}

/// Show everyone the game as it stands, where that isn't what came of an action.
fn broadcast_views(
    state: &GameState,
    seat_tx: &[Option<mpsc::Sender<ServerMsg>>],
    spectator_tx: &[mpsc::Sender<ServerMsg>],
) {
    for (i, maybe_tx) in seat_tx.iter().enumerate() {
        if let Some(tx) = maybe_tx {
            let _ = tx.send(ServerMsg::View(Box::new(view::project(state, i))));
        }
    }
    for tx in spectator_tx {
        let _ = tx.send(ServerMsg::View(Box::new(view::project_spectator(state))));
    }
}

/// An engine rejection as `seat` reads it in the log. The `GameError`
/// messages are written with `Debug` fields, so "Card CardId(42) is tapped"
/// and "(currently PreCombatMain)" reached the screen. Card ids become the
/// card's name where `seat` may see it (the battlefield face up, a
/// graveyard, exile face up, the stack, its own hand) and "that card"
/// otherwise, so a probe can't read a hidden card's name; steps read as
/// `TurnStep::label`.
pub fn player_facing_error(state: &GameState, seat: usize, e: &crate::game::GameError) -> String {
    let msg = match e {
        crate::game::GameError::WrongStep { actual } => {
            format!("Wrong step for this action (currently {})", actual.label().to_lowercase())
        }
        _ => e.to_string(),
    };
    let name_of = |id: CardId| -> String {
        let hidden = state.players.iter().enumerate().any(|(i, p)| {
            (i != seat && p.hand.iter().any(|c| c.id == id)) || p.library.iter().any(|c| c.id == id)
        });
        match state.find_card_anywhere(id).or_else(|| state.exile.iter().find(|c| c.id == id)) {
            Some(c) if !hidden && !c.face_down => c.definition.name.to_string(),
            _ => "that card".to_string(),
        }
    };
    let mut out = String::with_capacity(msg.len());
    let mut rest = msg.as_str();
    while let Some(at) = rest.find("CardId(") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + "CardId(".len()..];
        let digits = tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len());
        match (tail[..digits].parse::<u32>(), tail[digits..].starts_with(')')) {
            (Ok(n), true) => {
                out.push_str(&name_of(CardId(n)));
                rest = &tail[digits + 1..];
            }
            _ => {
                out.push_str("CardId(");
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

fn report_error(seat: usize, err: &str, seat_tx: &[Option<mpsc::Sender<ServerMsg>>]) {
    if let Some(tx) = seat_tx[seat].as_ref() {
        let _ = tx.send(ServerMsg::ActionError(err.to_string()));
    } else {
        // Bot seat — no channel. Surface for debugging; bots shouldn't be
        // submitting illegal actions in normal play.
        BOT_REJECTIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        eprintln!("server: bot seat {seat} action rejected: {err}");
    }
}

/// Illegal actions submitted by bot seats since the process started: the
/// live-match twin of `CRAB_SIM_REJECTS` (PERF's "How to measure"). A bot
/// rejection is always a bug, since `drive_bots` counts only accepted actions
/// as progress. `bot_ladder` and the training actors don't run `run_match`,
/// so this path (the client's bot-vs-bot mode and the smoke test) needed its
/// own counter. One relaxed increment on an error path.
static BOT_REJECTIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Read [`BOT_REJECTIONS`]. Process-wide and monotonic — take a difference
/// around the matches you care about.
pub fn bot_rejection_count() -> u64 {
    BOT_REJECTIONS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Which seat the engine will attribute the next action to. Used by the
/// server to reject actions submitted by the wrong client.
pub(crate) fn expected_actor(state: &GameState, _action: &GameAction) -> usize {
    if let Some(pd) = &state.pending_decision {
        return pd.acting_player();
    }
    // The actor is whoever currently holds priority (including each
    // defender's separate window during DeclareBlockers in multiplayer).
    state.player_with_priority()
}

/// The seat whose player sends the next action: [`expected_actor`], or who
/// controls them (CR 724.5).
pub(crate) fn awaited_seat(state: &GameState) -> usize {
    state.acting_seat_for(expected_actor(state, &GameAction::PassPriority))
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;
    use crate::card::CardId;
    use crate::catalog;
    use crate::game::{GameAction, TurnStep};
    use crate::net::{ClientMsg, GameEventWire, ServerMsg};
    use crate::player::Player;
    use crate::server::bot::HeuristicBot;

    pub(super) fn two_player_game() -> GameState {
        let mut state = GameState::new(vec![Player::new(0, "P0"), Player::new(1, "P1")]);
        // Start in main phase so PlayLand is legal.
        state.step = TurnStep::PreCombatMain;
        state
    }

    /// End to end: a real bot-vs-bot match through `run_match` writes a
    /// v2 replay — header, first-appearance card names, footer — the
    /// shape `scripts/replay_scan.py` reads (and the retired `replay_view`
    /// narrated). This pins the recorder against a full live match rather
    /// than hand-fed events.
    #[test]
    fn bot_match_records_a_narratable_replay() {
        let _env = crate::server::replay::env_lock();
        let dir = std::env::temp_dir().join(format!("crab-replay-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: env mutation serialized by `replay::env_lock` — the
        // other replay test's `remove_var` raced this test's `begin`.
        unsafe { std::env::set_var("CRAB_REPLAY_DIR", &dir) };
        let pool = crate::selfplay::sealed_pool(0xE2E);
        let deck = crate::selfplay::heuristic_sealed_build(&pool, 1);
        let state = crate::draft::build_draft_match_state(
            deck.clone(),
            deck,
            "ReplayE2E-A".into(),
            "ReplayE2E-B".into(),
        );
        run_match(
            state,
            vec![
                SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                SeatOccupant::Bot(Box::new(HeuristicBot::new())),
            ],
        );
        unsafe { std::env::remove_var("CRAB_REPLAY_DIR") };
        let text = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| std::fs::read_to_string(e.unwrap().path()).ok())
            .find(|t| t.contains("ReplayE2E-A"))
            .expect("the match's replay file");
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].contains("\"replay\":2"));
        assert!(
            lines.iter().any(|l| l.contains("\"n\":")),
            "some batch carries a card-name table"
        );
        assert!(
            lines.iter().any(|l| l.contains("SpellCast") || l.contains("LandPlayed")),
            "a real game casts or plays something"
        );
        assert!(lines.last().unwrap().contains("\"end\":true"), "footer closes the file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn classify_loss_distinguishes_manner_of_elimination() {
        // Not eliminated → None regardless of life.
        let mut p = Player::new(0, "P0");
        p.life = 5;
        assert_eq!(classify_loss(&p, false), None);

        // Life depleted takes priority.
        p.eliminated = true;
        p.life = 0;
        assert_eq!(classify_loss(&p, false), Some(LossReason::LifeDepleted));

        // Poison while still at positive life.
        p.life = 7;
        p.poison_counters = 10;
        assert_eq!(classify_loss(&p, false), Some(LossReason::Poison));

        // Deck-out: alive, un-poisoned, empty library.
        p.poison_counters = 0;
        assert!(p.library.is_empty());
        assert_eq!(classify_loss(&p, false), Some(LossReason::Decked));

        // Otherwise: a non-empty library with no other lethal condition.
        p.library.push(crate::card::CardInstance::new(
            CardId(999),
            catalog::grizzly_bears(),
            0,
        ));
        assert_eq!(classify_loss(&p, false), Some(LossReason::Other));

        // 21+ commander damage at positive life → CommanderDamage, even with
        // an empty library (classified ahead of Decked).
        let mut q = Player::new(1, "P1");
        q.eliminated = true;
        q.life = 14;
        assert_eq!(classify_loss(&q, true), Some(LossReason::CommanderDamage));
    }

    /// `capture_outcome` reads the commander-damage map to tag a seat killed
    /// by 21+ commander damage (CR 903.10a) rather than the generic `Other`.
    #[test]
    fn capture_outcome_tags_commander_damage_elimination() {
        let mut state = two_player_game();
        let cmd = CardId(4242);
        state.players[1].eliminated = true;
        state.players[1].life = 9; // positive — not a life-depletion loss
        state.commander_damage.insert((1, cmd), 21);
        let outcome = capture_outcome(&state);
        assert_eq!(outcome.loss_reasons[1], Some(LossReason::CommanderDamage));
    }

    #[test]
    fn capture_outcome_reports_loss_reasons_parallel_to_seats() {
        let mut state = two_player_game();
        state.players[1].eliminated = true;
        state.players[1].life = -3;
        let outcome = capture_outcome(&state);
        assert_eq!(outcome.loss_reasons.len(), state.players.len());
        assert_eq!(outcome.loss_reasons[0], None, "winner has no loss reason");
        assert_eq!(outcome.loss_reasons[1], Some(LossReason::LifeDepleted));
        // Library sizes are captured parallel to the seats.
        assert_eq!(outcome.final_library_sizes.len(), state.players.len());
        assert_eq!(
            outcome.final_library_sizes[0],
            state.players[0].library.len()
        );
        // Graveyard sizes are captured parallel to the seats too.
        assert_eq!(outcome.final_graveyard_sizes.len(), state.players.len());
        assert_eq!(
            outcome.final_graveyard_sizes[0],
            state.players[0].graveyard.len()
        );
        // Board sizes count the permanents each seat controls.
        let bear = state.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let _ = bear;
        let outcome2 = capture_outcome(&state);
        assert_eq!(outcome2.final_board_sizes.len(), state.players.len());
        assert_eq!(outcome2.final_board_sizes[0], 1, "seat 0 controls one permanent");
        assert_eq!(outcome2.final_board_sizes[1], 0);
    }

    pub(super) fn drain_initial(seat: &ClientChannel) {
        // Discard YourSeat, MatchStarted, and initial View.
        for _ in 0..3 {
            let _ = seat.rx.recv();
        }
    }

    /// The next message `f` picks, skipping the rest; a few seconds at most.
    pub(super) fn next_where(c: &ClientChannel, f: impl Fn(&ServerMsg) -> bool) -> ServerMsg {
        loop {
            let msg = c.rx.recv_timeout(Duration::from_secs(5)).expect("the server answers");
            if f(&msg) {
                return msg;
            }
        }
    }

    fn undo_labels(c: &ClientChannel) -> Vec<String> {
        match next_where(c, |m| matches!(m, ServerMsg::UndoPoints(_))) {
            ServerMsg::UndoPoints(points) => points.into_iter().map(|p| p.label).collect(),
            _ => unreachable!(),
        }
    }

    fn rewound_view(c: &ClientChannel) -> (String, crate::net::ClientView) {
        let label = match next_where(c, |m| matches!(m, ServerMsg::Rewound { .. })) {
            ServerMsg::Rewound { by: 0, label, .. } => label,
            other => panic!("expected seat 0's take-back, got {other:?}"),
        };
        match next_where(c, |m| matches!(m, ServerMsg::View(_))) {
            ServerMsg::View(v) => (label, *v),
            _ => unreachable!(),
        }
    }

    /// End to end: a Hint on the asker's move names what the registered hint
    /// bot would do (here, play the one land in hand), and the card.
    #[test]
    fn a_hint_names_the_bots_move_for_the_asker() {
        hint::set_hint_bot(|_| Box::new(HeuristicBot::new()));
        let mut state = two_player_game();
        let forest = state.add_card_to_hand(0, catalog::forest());
        let (s0, c0) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(HeuristicBot::new()))])
        });
        drain_initial(&c0);
        c0.tx.send(ClientMsg::RequestHint).unwrap();
        match next_where(&c0, |m| matches!(m, ServerMsg::Hint { .. })) {
            ServerMsg::Hint { label, card, .. } => {
                assert_eq!(label.as_deref(), Some("play Forest"));
                assert_eq!(card, Some(forest));
            }
            _ => unreachable!(),
        }
        // And beside it what else there is, in the end.
        c0.tx.send(ClientMsg::CompareOptions).unwrap();
        match next_where(&c0, |m| matches!(m, ServerMsg::Options { done: true, .. })) {
            ServerMsg::Options { options, .. } => {
                let said: Vec<&str> = options.iter().map(|one| one.label.as_str()).collect();
                assert!(said.contains(&"play Forest") && said.contains(&"play nothing yet"), "{said:?}");
                let hints: Vec<&str> = options.iter().filter(|one| one.hint).map(|one| one.label.as_str()).collect();
                assert_eq!(hints, ["play Forest"]);
            }
            _ => unreachable!(),
        }
        drop(c0);
        handle.join().unwrap();
    }

    /// End to end against a bot: a deliberate action keeps an undo point, a
    /// take-back rewinds the match to before it and says so, and an
    /// automatic action (`SubmitAuto`) keeps none.
    #[test]
    fn a_take_back_against_a_bot_rewinds_the_match() {
        let mut state = two_player_game();
        let forest = state.add_card_to_hand(0, catalog::forest());
        let mountain = state.add_card_to_hand(0, catalog::mountain());
        let (s0, c0) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(HeuristicBot::new()))])
        });
        drain_initial(&c0);

        c0.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(forest))).unwrap();
        assert_eq!(undo_labels(&c0), ["played Forest"]);
        c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
        let (label, view) = rewound_view(&c0);
        assert_eq!(label, "played Forest");
        assert!(view.players[0].hand.iter().any(|h| h.id() == forest), "the Forest is back in hand");
        assert!(view.battlefield.is_empty());
        assert!(undo_labels(&c0).is_empty(), "the point went with the take-back");

        c0.tx.send(ClientMsg::SubmitAuto(GameAction::PlayLand(mountain))).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::Update { .. }));
        c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
        match next_where(&c0, |m| matches!(m, ServerMsg::ActionError(_))) {
            ServerMsg::ActionError(e) => assert_eq!(e, "nothing to take back", "an automatic action keeps no point"),
            _ => unreachable!(),
        }
        drop(c0);
        handle.join().unwrap();
    }

    /// A human's take-back is in the game record as a rewind to the line
    /// of the action it took back, and the record replays through it: the
    /// Forest played and taken back is in hand, the Mountain played after
    /// is on the battlefield.
    #[test]
    fn a_take_back_replays_from_the_game_record() {
        let mut state = two_player_game();
        let forest = state.add_card_to_hand(0, catalog::forest());
        let mountain = state.add_card_to_hand(0, catalog::mountain());
        let dir = std::env::temp_dir().join(format!("crab-record-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d2 = dir.clone();
        let (s0, c0) = seat_pair();
        let handle = thread::spawn(move || {
            game_record::record_this_thread_in(d2);
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(HeuristicBot::new()))])
        });
        drain_initial(&c0);
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(forest))).unwrap();
        assert_eq!(undo_labels(&c0), ["played Forest"]);
        c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
        rewound_view(&c0);
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(mountain))).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::Update { .. }));
        drop(c0);
        handle.join().unwrap();

        let file = std::fs::read_dir(&dir).unwrap().next().expect("a record").unwrap().path();
        let rec = game_record::load(&file).unwrap();
        assert_eq!(rec.human_seats, [0]);
        let played = |id| {
            rec.lines.iter().position(|l| {
                matches!(l, game_record::Line::Action { action: GameAction::PlayLand(c), .. } if *c == id)
            })
        };
        let at = played(forest).expect("the Forest is recorded");
        let rewinds: Vec<usize> = rec
            .lines
            .iter()
            .filter_map(|l| match l {
                game_record::Line::Rewind { to, .. } => Some(*to),
                _ => None,
            })
            .collect();
        assert_eq!(rewinds, [at], "the take-back goes back to the Forest's line");
        assert!(played(mountain).is_some_and(|m| m > at));
        let end = game_record::replay(&rec, rec.lines.len(), |_, _, _| {}).unwrap();
        assert!(end.players[0].hand.iter().any(|c| c.id == forest), "the Forest is back in hand");
        assert!(end.battlefield.iter().any(|c| c.id == mountain), "the Mountain is in play");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cast stopped for the player to tap mana (`ManualTapRequired`) has
    /// tapped its forced sources: it keeps its point, the player's taps
    /// paying for it keep none, and one take-back untaps them all — the
    /// half-paid cast Esc used to leave behind.
    #[test]
    fn a_half_paid_cast_can_be_taken_back() {
        let mut state = two_player_game();
        let forests = [state.add_card_to_battlefield(0, catalog::forest()), state.add_card_to_battlefield(0, catalog::forest())];
        let mountain = state.add_card_to_battlefield(0, catalog::mountain());
        for _ in 0..3 {
            state.add_card_to_battlefield(0, catalog::mountain());
        }
        state.add_card_to_battlefield(0, catalog::island());
        let wurm = state.add_card_to_hand(0, catalog::craw_wurm());
        let (s0, c0) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(HeuristicBot::new()))])
        });
        drain_initial(&c0);

        let cast = GameAction::CastSpell { card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None };
        c0.tx.send(ClientMsg::SubmitAction(cast)).unwrap();
        assert_eq!(undo_labels(&c0), ["cast Craw Wurm"], "the stopped cast keeps its point");
        // A tap paying for it is part of the cast: no point of its own.
        let tap = GameAction::ActivateAbility {
            card_id: mountain, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
        };
        c0.tx.send(ClientMsg::SubmitAction(tap)).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::Update { .. }));
        c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
        let (label, view) = rewound_view(&c0);
        assert_eq!(label, "cast Craw Wurm", "one take-back undoes the cast and its taps");
        for land in forests.into_iter().chain([mountain]) {
            assert!(!view.battlefield.iter().find(|p| p.id == land).unwrap().tapped, "the lands untap");
        }
        assert_eq!(view.players[0].mana_pool.total(), 0, "and no mana floats");
        drop(c0);
        handle.join().unwrap();
    }

    /// Send `msgs`, each once the bots have moved, and gather every update's
    /// events: what the server made of them, the bots' replies included. The
    /// refusal of a take-back there is no point for comes when they have
    /// (bots move before the server reads its next message).
    fn play_through(c: &ClientChannel, msgs: &[ClientMsg]) -> Vec<String> {
        let mut trace = Vec::new();
        let mut settle = || {
            c.tx.send(ClientMsg::RequestUndo { to: Some(u64::MAX) }).unwrap();
            loop {
                match c.rx.recv_timeout(Duration::from_secs(120)).expect("the server answers") {
                    ServerMsg::Update { events, .. } => trace.extend(events.iter().map(|e| format!("{e:?}"))),
                    ServerMsg::ActionError(e) if e == "nothing to take back" => return,
                    ServerMsg::ActionError(e) => panic!("{e}"),
                    _ => {}
                }
            }
        };
        settle();
        for m in msgs {
            c.tx.send(m.clone()).unwrap();
            settle();
        }
        trace
    }

    /// No fishing, end to end (TODO's step 2): take an action back, replay
    /// the same moves, and the bot answers the same way, event for event —
    /// against the uniform-random bot and a two-thread search bot. The point
    /// is marked in the stream ahead of its action and the take-back names it.
    #[test]
    fn a_redo_meets_the_same_bot_reply() {
        use crate::server::mcts::{MctsBot, MctsConfig};
        let search = MctsConfig { iterations: 16, search_threads: 2, search_combat: true, ..MctsConfig::default() };
        let bots: [Box<dyn Bot>; 2] = [Box::new(HeuristicBot::uniform_baseline()), Box::new(MctsBot::new(search))];
        for bot in bots {
            let mut state = two_player_game();
            for _ in 0..3 {
                state.add_card_to_battlefield(1, catalog::forest());
            }
            state.add_card_to_hand(1, catalog::forest());
            for _ in 0..3 {
                state.add_card_to_hand(1, catalog::grizzly_bears());
            }
            for _ in 0..8 {
                state.add_card_to_library(1, catalog::grizzly_bears());
                state.add_card_to_library(0, catalog::island());
            }
            let (s0, c0) = seat_pair();
            let handle = thread::spawn(move || run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Bot(bot)]));
            drain_initial(&c0);

            // One deliberate pass, then automatic ones into the bot's turn —
            // not through it: points are kept for this turn and the next.
            let moves: Vec<ClientMsg> = std::iter::once(ClientMsg::SubmitAction(GameAction::PassPriority))
                .chain(std::iter::repeat_n(ClientMsg::SubmitAuto(GameAction::PassPriority), 12))
                .collect();
            c0.tx.send(moves[0].clone()).unwrap();
            let mark = match next_where(&c0, |m| matches!(m, ServerMsg::UndoMark { .. } | ServerMsg::Update { .. })) {
                ServerMsg::UndoMark { id } => id,
                other => panic!("the point is marked ahead of its action's update, got {other:?}"),
            };
            let first = play_through(&c0, &moves[1..]);
            assert!(first.iter().any(|e| e.contains("TurnStarted { player: 1")), "into the bot's turn: {first:#?}");

            c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
            match next_where(&c0, |m| matches!(m, ServerMsg::Rewound { .. })) {
                ServerMsg::Rewound { by: 0, label, to, .. } => {
                    assert_eq!((label.as_str(), to), ("passed priority", mark));
                }
                other => panic!("expected seat 0's take-back, got {other:?}"),
            }
            // Both traces start at the deliberate pass: the first one's
            // update was still queued behind its mark.
            assert_eq!(play_through(&c0, &moves), first, "the same reply, event for event");
            drop(c0);
            handle.join().unwrap();
        }
    }

    /// Kiki-Jiki and a Pestermite, whose copy untaps him, in front of seat 0.
    fn with_a_combo() -> (GameState, CardId, CardId) {
        let mut state = two_player_game();
        for seat in 0..2 {
            for _ in 0..10 {
                state.add_card_to_library(seat, catalog::forest());
            }
        }
        let card = |name: &str| crate::cube::card_def(crate::decklist::find_card(name).expect("it is there")).clone();
        let kiki = state.add_card_to_battlefield(0, card("Kiki-Jiki, Mirror Breaker"));
        let mite = state.add_card_to_battlefield(0, card("Pestermite"));
        state.clear_sickness(kiki);
        // They choose for themselves what it is that the copy untaps.
        state.players[0].wants_ui = true;
        (state, kiki, mite)
    }

    /// Seat 0 goes round once, by hand, and is offered to do it again.
    fn once_round(c: &ClientChannel, others: &[&ClientChannel], kiki: CardId, mite: CardId) -> crate::net::LoopView {
        let pass = || ClientMsg::SubmitAuto(GameAction::PassPriority);
        c.tx.send(ClientMsg::SubmitAction(GameAction::ActivateAbility {
            card_id: kiki,
            ability_index: 0,
            target: Some(crate::game::Target::Permanent(mite)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        }))
        .unwrap();
        loop {
            match c.rx.recv_timeout(Duration::from_secs(20)).expect("the match goes on") {
                ServerMsg::Loop(LoopNews::Offer(Some(offer))) => return offer,
                ServerMsg::View(view) | ServerMsg::Update { view, .. } => {
                    if let Some(asked) = view.pending_decision.as_ref().filter(|d| d.acting_player == 0) {
                        use crate::decision::DecisionAnswer;
                        let answer = match &asked.decision {
                            Some(crate::net::DecisionWire::ChooseTarget { .. }) => DecisionAnswer::Target(crate::game::Target::Permanent(kiki)),
                            Some(crate::net::DecisionWire::OptionalTrigger { .. }) => DecisionAnswer::Bool(true),
                            _ => DecisionAnswer::Amount(0),
                        };
                        c.tx.send(ClientMsg::SubmitAction(GameAction::SubmitDecision(answer))).unwrap();
                    } else if view.pending_decision.is_none() && !view.stack.is_empty() {
                        match view.priority {
                            0 => c.tx.send(pass()).unwrap(),
                            other => others.get(other - 1).into_iter().for_each(|other| other.tx.send(pass()).unwrap()),
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn mites(view: &crate::net::ClientView) -> usize {
        view.battlefield.iter().filter(|card| card.name == "Pestermite").count()
    }

    /// The view after the loop, and what was said of it.
    fn it_is_over(c: &ClientChannel) -> (crate::net::ClientView, String) {
        let mut last = None;
        loop {
            match c.rx.recv_timeout(Duration::from_secs(60)).expect("the loop ends") {
                ServerMsg::View(view) | ServerMsg::Update { view, .. } => last = Some(*view),
                ServerMsg::Loop(LoopNews::Over { by: 0, said }) => return (last.expect("it is shown"), said),
                _ => {}
            }
        }
    }

    /// A combo is played once and then said how often. The whole of it is one thing to
    /// take back, and one step of the game's film.
    #[test]
    fn a_loop_is_repeated_as_often_as_was_said() {
        let dir = std::env::temp_dir().join(format!("crab-loop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (state, kiki, mite) = with_a_combo();
        let (s0, c0) = seat_pair();
        let records = dir.clone();
        let game = move || {
            game_record::record_this_thread_in(records);
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(HeuristicBot::new()))])
        };
        let handle = thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(game).unwrap();
        drain_initial(&c0);
        c0.tx.send(ClientMsg::RepeatLoop { times: 5 }).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::ActionError(why) if why.contains("no loop")));
        let offer = once_round(&c0, &[], kiki, mite);
        assert_eq!(offer.each, ["1 more Pestermite"]);
        c0.tx.send(ClientMsg::RepeatLoop { times: 30 }).unwrap();
        let (view, said) = it_is_over(&c0);
        assert_eq!(mites(&view), 32);
        assert!(said.starts_with("P0 repeated it 30 times"), "{said}");
        // It can be done again, and still when it was taken back, for that is how a wrong
        // number is put right.
        c0.tx.send(ClientMsg::RepeatLoop { times: 1 }).unwrap();
        assert_eq!(mites(&it_is_over(&c0).0), 33);
        for (what, left) in [("repeated a loop once", 32), ("repeated a loop 30 times", 2)] {
            c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
            let (label, view) = rewound_view(&c0);
            assert_eq!((label.as_str(), mites(&view)), (what, left));
        }
        c0.tx.send(ClientMsg::RepeatLoop { times: 5 }).unwrap();
        assert_eq!(mites(&it_is_over(&c0).0), 7);
        // Without the round that was played there is nothing to repeat.
        let undone = || {
            c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
            mites(&rewound_view(&c0).1)
        };
        while undone() > 1 {}
        c0.tx.send(ClientMsg::RepeatLoop { times: 5 }).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::ActionError(why) if why.contains("no loop")));
        c0.tx.send(ClientMsg::SubmitAction(GameAction::Concede)).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::MatchOver { .. }));
        drop(c0);
        handle.join().unwrap();

        let file = std::fs::read_dir(&dir).unwrap().next().expect("a record").unwrap().path();
        let mut rec = game_record::load(&file).unwrap();
        let rewind = rec.lines.iter().position(|line| matches!(line, game_record::Line::Rewind { .. })).unwrap();
        let film = film::develop(&rec, |_, _| true);
        assert!(film.cut.is_none(), "{:?}", film.cut);
        let most = |film: &film::Film| film.steps.iter().map(|step| step.frame.battlefield.len()).max();
        assert_eq!(most(&film), Some(2), "what was taken back is not in it");
        rec.lines.truncate(rewind);
        let film = film::develop(&rec, |_, _| true);
        assert!(film.cut.is_none() && most(&film) == Some(34), "{:?}", film.cut);
        assert!(film.steps.len() < 12, "{} steps", film.steps.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The others at the table have a say: until they allow it nothing happens.
    #[test]
    fn a_loop_with_another_player_asks_them() {
        let (state, kiki, mite) = with_a_combo();
        let ((s0, c0), (s1, c1)) = (seat_pair(), seat_pair());
        let game = move || run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)]);
        let handle = thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(game).unwrap();
        drain_initial(&c0);
        drain_initial(&c1);
        once_round(&c0, &[&c1], kiki, mite);
        for accept in [false, true] {
            c0.tx.send(ClientMsg::RepeatLoop { times: 4 }).unwrap();
            match next_where(&c1, |m| matches!(m, ServerMsg::Loop(LoopNews::Asked { .. }))) {
                ServerMsg::Loop(LoopNews::Asked { by: 0, times: 4, what, waiting, .. }) => {
                    assert_eq!((waiting, what.plays.len()), (vec![1], 1));
                }
                other => panic!("{other:?}"),
            }
            c1.tx.send(ClientMsg::SubmitAction(GameAction::PassPriority)).unwrap();
            next_where(&c1, |m| matches!(m, ServerMsg::ActionError(why) if why == "a loop is waiting for an answer"));
            c1.tx.send(ClientMsg::RespondUndo { accept }).unwrap();
            let said = match next_where(&c1, |m| matches!(m, ServerMsg::Loop(LoopNews::Over { .. }))) {
                ServerMsg::Loop(LoopNews::Over { said, .. }) => said,
                _ => unreachable!(),
            };
            assert_eq!(said.contains("P1 declined"), !accept, "{said}");
            assert_eq!(said.contains("repeated it 4 times"), accept, "{said}");
        }
        drop((c0, c1));
        handle.join().unwrap();
    }

    /// A bot's move comes with a number, and that is what it can be asked about by.
    #[test]
    fn a_bot_says_why() {
        hint::set_hint_bot(|_| Box::new(HeuristicBot::new()));
        let mut state = two_player_game();
        (state.active_player_idx, state.priority.player_with_priority) = (1, 1);
        state.players[0].life = 2;
        for _ in 0..3 {
            state.add_card_to_battlefield(1, catalog::mountain());
        }
        state.add_card_to_hand(1, catalog::shock());
        state.add_card_to_hand(1, catalog::gray_ogre());
        let (s0, c0) = seat_pair();
        let bot = MctsBot::new(MctsConfig { iterations: 64, ..MctsConfig::default() });
        let game = move || run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(bot))]);
        let handle = thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(game).unwrap();
        let ServerMsg::BotMove { id, seat: 1 } = next_where(&c0, |m| matches!(m, ServerMsg::BotMove { .. })) else { panic!("seat 1") };
        c0.tx.send(ClientMsg::AskWhy { id }).unwrap();
        match next_where(&c0, |m| matches!(m, ServerMsg::Why(_))) {
            ServerMsg::Why(why) => {
                assert!(why.done && why.id == id && why.options.iter().filter(|one| one.hint).count() == 1, "{why:?}");
                assert!(why.options.len() > 1, "{why:?}");
            }
            _ => unreachable!(),
        }
        c0.tx.send(ClientMsg::AskWhy { id: 9_999 }).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::Why(why) if why.note.contains("too long ago")));
        drop(c0);
        handle.join().unwrap();
    }

    /// Two people at a table, seat 0 having played a Forest and asked for
    /// it back: both channels, the request heard by both.
    fn asked_table() -> (ClientChannel, ClientChannel, thread::JoinHandle<MatchOutcome>, CardId) {
        let mut state = two_player_game();
        let forest = state.add_card_to_hand(0, catalog::forest());
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)]));
        drain_initial(&c0);
        drain_initial(&c1);
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(forest))).unwrap();
        assert_eq!(undo_labels(&c0), ["played Forest"]);
        c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
        for c in [&c0, &c1] {
            match next_where(c, |m| matches!(m, ServerMsg::UndoRequested { .. })) {
                ServerMsg::UndoRequested { by: 0, label, waiting, seconds, .. } => {
                    assert_eq!((label.as_str(), waiting.as_slice()), ("played Forest", &[1][..]));
                    assert!(seconds > 0);
                }
                other => panic!("expected seat 0's request, got {other:?}"),
            }
        }
        (c0, c1, handle, forest)
    }

    fn declined(c: &ClientChannel) -> String {
        match next_where(c, |m| matches!(m, ServerMsg::UndoDeclined { .. })) {
            ServerMsg::UndoDeclined { by: 0, reason } => reason,
            other => panic!("expected seat 0's request declined, got {other:?}"),
        }
    }

    /// With another person at the table a take-back is a request (TODO's
    /// step 4). The match pauses — an action from either seat is refused —
    /// until they allow it, and then it rewinds for both.
    #[test]
    fn a_take_back_with_another_player_asks_them() {
        let (c0, c1, handle, forest) = asked_table();
        for c in [&c0, &c1] {
            c.tx.send(ClientMsg::SubmitAction(GameAction::PassPriority)).unwrap();
            match next_where(c, |m| matches!(m, ServerMsg::ActionError(_) | ServerMsg::Update { .. })) {
                ServerMsg::ActionError(e) => assert!(e.contains("waiting for an answer"), "{e}"),
                other => panic!("the match is paused, got {other:?}"),
            }
        }
        c1.tx.send(ClientMsg::RespondUndo { accept: true }).unwrap();
        let (label, view) = rewound_view(&c0);
        assert_eq!(label, "played Forest");
        assert!(view.players[0].hand.iter().any(|h| h.id() == forest), "the Forest is back in hand");
        let (_, theirs) = rewound_view(&c1);
        assert!(theirs.battlefield.is_empty(), "for both seats");
        drop(c0);
        drop(c1);
        handle.join().unwrap();
    }

    /// A declined take-back changes nothing, and play goes on: the Forest
    /// stays, its point stays, and the next action is taken.
    #[test]
    fn a_declined_take_back_keeps_the_game() {
        let (c0, c1, handle, _) = asked_table();
        c1.tx.send(ClientMsg::RespondUndo { accept: false }).unwrap();
        assert_eq!(declined(&c0), "P1 declined");
        assert_eq!(declined(&c1), "P1 declined");
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PassPriority)).unwrap();
        match next_where(&c0, |m| matches!(m, ServerMsg::ActionError(_) | ServerMsg::Update { .. })) {
            ServerMsg::Update { view, .. } => assert_eq!(view.battlefield.len(), 1, "the Forest stayed"),
            other => panic!("play goes on, got {other:?}"),
        }
        assert_eq!(undo_labels(&c0), ["played Forest", "passed priority"], "and so did its point");
        drop(c0);
        drop(c1);
        handle.join().unwrap();
    }

    /// Unanswered, a take-back is declined at the deadline; asked of a
    /// player who then leaves, it is declined at once.
    #[test]
    fn an_unanswered_take_back_is_declined() {
        let (c0, c1, handle, _) = asked_table();
        let asked_at = Instant::now();
        assert_eq!(declined(&c0), "no answer in time");
        assert!(asked_at.elapsed() >= undo::ASK_FOR / 2, "not before the deadline");
        c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::UndoRequested { .. }));
        drop(c1);
        assert_eq!(declined(&c0), "P1 left the table");
        drop(c0);
        let _ = handle.join();
    }

    /// The rope stops while a take-back waits for an answer, and starts over
    /// once it is settled.
    #[test]
    fn the_rope_waits_for_a_take_back() {
        let mut state = two_player_game();
        let forest = state.add_card_to_hand(0, catalog::forest());
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions {
                    action_timeout: Some(Duration::from_millis(400)),
                    chess_clock: None,
                    ..MatchOptions::default()
                },
            )
        });
        drain_initial(&c0);
        drain_initial(&c1);
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(forest))).unwrap();
        assert_eq!(undo_labels(&c0), ["played Forest"]);
        c0.tx.send(ClientMsg::RequestUndo { to: None }).unwrap();
        next_where(&c0, |m| matches!(m, ServerMsg::UndoRequested { .. }));
        // Five ropes' worth of waiting, and none of them fires.
        loop {
            match c0.rx.recv_timeout(Duration::from_secs(5)).expect("the request ends") {
                ServerMsg::ActionError(e) => panic!("nothing runs out while the table decides: {e}"),
                ServerMsg::UndoDeclined { reason, .. } => {
                    assert_eq!(reason, "no answer in time");
                    break;
                }
                _ => {}
            }
        }
        match next_where(&c0, |m| matches!(m, ServerMsg::ActionError(_))) {
            ServerMsg::ActionError(e) => assert!(e.contains("action timeout"), "the rope runs again: {e}"),
            _ => unreachable!(),
        }
        drop(c0);
        drop(c1);
        let _ = handle.join();
    }

    #[test]
    fn chat_relays_to_both_seats_sanitized() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)])
        });
        drain_initial(&c0);
        drain_initial(&c1);

        c0.tx.send(ClientMsg::Chat { text: "  gg\u{7} well played  ".into() }).unwrap();
        for seat in [&c0, &c1] {
            match seat.rx.recv().unwrap() {
                ServerMsg::Chat { seat: 0, text, .. } => {
                    assert_eq!(text, "gg well played", "trimmed + control chars stripped");
                }
                other => panic!("expected Chat, got {other:?}"),
            }
        }
        // Whitespace-only chat is dropped (no message arrives; the next
        // real chat is the next thing both seats see).
        c1.tx.send(ClientMsg::Chat { text: "   ".into() }).unwrap();
        c1.tx.send(ClientMsg::Chat { text: "hi".into() }).unwrap();
        match c0.rx.recv().unwrap() {
            ServerMsg::Chat { seat: 1, text, .. } => assert_eq!(text, "hi"),
            other => panic!("expected the second chat, got {other:?}"),
        }
        drop(c0);
        drop(c1);
        handle.join().unwrap();
    }

    /// CR 724.5: a bot that controls a player's turn (Mindslaver) plays it,
    /// plainly, and the game goes on. It stood still: the bot didn't act for
    /// another seat, and the player wasn't allowed to.
    #[test]
    fn a_bot_plays_the_turn_of_the_player_it_controls() {
        for controlled in [0, 1] {
            let mut state = two_player_game();
            for seat in 0..2 {
                for _ in 0..10 {
                    state.add_card_to_library(seat, catalog::island());
                }
            }
            state.active_player_idx = controlled;
            state.priority.player_with_priority = controlled;
            let forest = state.add_card_to_hand(controlled, catalog::forest());
            state.set_player_controller(controlled, Some(1 - controlled));
            let turn = state.turn_number;
            let (s0, c0) = seat_pair();
            let handle = thread::spawn(move || {
                run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(HeuristicBot::new()))])
            });
            if controlled == 1 {
                // The other way round: the bot's seat waits for the player.
                drain_initial(&c0);
                c0.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(forest))).unwrap();
                let played = next_where(&c0, |m| matches!(m, ServerMsg::Update { .. } | ServerMsg::ActionError(_)));
                let ServerMsg::Update { view, .. } = played else { panic!("refused: {played:?}") };
                assert!(view.battlefield.iter().any(|p| p.id == forest && p.controller == 1));
            } else {
                let next = next_where(&c0, |m| {
                    matches!(m, ServerMsg::Update { view, .. } if view.turn > turn || view.priority == 0 && view.active_player == 1)
                });
                let ServerMsg::Update { view, .. } = next else { unreachable!() };
                assert!(view.battlefield.is_empty(), "it played nothing for them");
            }
            drop(c0);
            handle.join().unwrap();
        }
    }

    /// An opponent's draw doesn't say which card it was, one seen before
    /// included; your own does, and one you may see does.
    #[test]
    fn a_drawn_card_is_named_only_to_who_may_see_it() {
        let mut state = two_player_game();
        let card = state.add_card_to_hand(1, catalog::grizzly_bears());
        let events = [GameEventWire::CardDrawn { player: 1, card_id: card }, GameEventWire::LifeLost { player: 1, amount: 1 }];
        let drawn = |view: &crate::net::ClientView| match &events_seen_in(view, &events)[..] {
            [GameEventWire::CardDrawn { player: 1, card_id }, GameEventWire::LifeLost { .. }] => *card_id,
            other => panic!("{other:?}"),
        };
        assert_eq!(drawn(&view::project(&state, 0)), NO_CARD);
        assert_eq!(drawn(&view::project_spectator(&state)), NO_CARD);
        assert_eq!(drawn(&view::project(&state, 1)), card);
        state.add_card_to_battlefield(0, catalog::telepathy());
        assert_eq!(drawn(&view::project(&state, 0)), card);
    }

    /// The ids a networked match deals with don't follow the decklist, and are
    /// still one apiece.
    #[test]
    fn scrambled_ids_are_the_same_ids_in_another_order() {
        let mut state = two_player_game();
        let before: Vec<CardId> = (0..40).map(|_| state.add_card_to_library(0, catalog::island())).collect();
        scramble_card_ids(&mut state);
        let after: Vec<CardId> = state.players[0].library.iter().map(|c| c.id).collect();
        assert_ne!(after, before);
        assert_ne!(after, before.iter().rev().copied().collect::<Vec<_>>());
        let sorted = |mut v: Vec<CardId>| {
            v.sort_unstable();
            v
        };
        assert_eq!(sorted(after), sorted(before));
    }

    /// A mulligan bottoming answered with nothing is asked again, on the
    /// same rope.
    #[test]
    fn an_empty_answer_buys_no_time() {
        use crate::decision::{Decision, DecisionAnswer};
        let mut state = two_player_game();
        for seat in 0..2 {
            for _ in 0..14 {
                state.add_card_to_library(seat, catalog::forest());
            }
        }
        state.start_mulligan_phase();
        for answer in [DecisionAnswer::TakeMulligan, DecisionAnswer::Keep] {
            state.perform_action(GameAction::SubmitDecision(answer)).unwrap();
        }
        assert!(matches!(
            state.pending_decision.as_ref().map(|p| &p.decision),
            Some(Decision::PutOnLibrary { player: 0, .. })
        ));
        let (s0, c0) = seat_pair();
        let (s1, _c1) = seat_pair();
        let options = MatchOptions { action_timeout: Some(Duration::from_millis(600)), ..MatchOptions::default() };
        let handle = thread::spawn(move || {
            run_match_with(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)], vec![], options)
        });
        // Empty answers, faster than the rope runs out.
        let deadline = Instant::now() + Duration::from_secs(10);
        let ran_out = loop {
            assert!(Instant::now() < deadline, "the rope never ran out");
            c0.tx.send(ClientMsg::SubmitAction(GameAction::SubmitDecision(DecisionAnswer::PutOnLibrary(vec![])))).unwrap();
            thread::sleep(Duration::from_millis(100));
            if c0.rx.try_iter().any(|m| matches!(m, ServerMsg::ActionError(e) if e.contains("action timeout"))) {
                break true;
            }
        };
        assert!(ran_out);
        drop(c0);
        drop(_c1);
        let _ = handle.join();
    }

    #[test]
    fn wrong_seat_action_rejected() {
        let mut state = two_player_game();
        let card_id = state.add_card_to_hand(0, catalog::plains());

        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)])
        });

        drain_initial(&c0);
        drain_initial(&c1);

        // Seat 1 tries to play seat 0's land — must be rejected.
        c1.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(card_id)))
            .unwrap();

        // Give the actor a moment, then expect an ActionError back on c1.
        let reply = c1.rx.recv().unwrap();
        match reply {
            ServerMsg::ActionError(_) => {}
            other => panic!("expected ActionError, got {:?}", other),
        }

        // Drop channels to end the match.
        drop(c0);
        drop(c1);
        handle.join().unwrap();
    }

    #[test]
    fn correct_seat_action_broadcasts_view() {
        let mut state = two_player_game();
        let card_id = state.add_card_to_hand(0, catalog::plains());

        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)])
        });

        drain_initial(&c0);
        drain_initial(&c1);

        c0.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(card_id)))
            .unwrap();

        // The land's undo point is marked in both streams first. Then each
        // seat receives a single combined Update frame (not a separate
        // Events then View), carrying both the action's events and the
        // post-action view.
        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::UndoMark { .. }));
        assert!(matches!(c1.rx.recv().unwrap(), ServerMsg::UndoMark { .. }));
        match c0.rx.recv().unwrap() {
            ServerMsg::Update { events, view } => {
                assert!(
                    events.iter().any(|e| matches!(e, GameEventWire::LandPlayed { .. })),
                    "Update must carry the action's events: {events:?}",
                );
                assert!(
                    view.battlefield.iter().any(|p| p.id == card_id),
                    "Update's view must reflect the played land",
                );
            }
            other => panic!("expected combined Update, got {other:?}"),
        }
        assert!(matches!(c1.rx.recv().unwrap(), ServerMsg::Update { .. }));

        drop(c0);
        drop(c1);
        handle.join().unwrap();
    }

    #[test]
    fn unknown_card_error_surfaces_as_action_error() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)])
        });

        drain_initial(&c0);
        drain_initial(&c1);

        // Reference a card that doesn't exist.
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PlayLand(CardId(999))))
            .unwrap();

        match c0.rx.recv().unwrap() {
            ServerMsg::ActionError(_) => {}
            other => panic!("expected ActionError, got {:?}", other),
        }

        drop(c0);
        drop(c1);
        handle.join().unwrap();
    }

    #[test]
    fn human_vs_bot_initial_handshake() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(
                state,
                vec![
                    SeatOccupant::Human(s0),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                ],
            )
        });

        // Human (seat 0) receives the standard three opening messages.
        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::YourSeat(0)));
        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::MatchStarted));
        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::View(_)));

        // Dropping the human channel terminates the match cleanly.
        drop(c0);
        handle.join().unwrap();
    }

    #[test]
    fn human_vs_bot_action_broadcasts_to_human() {
        let mut state = two_player_game();
        let card_id = state.add_card_to_hand(0, catalog::plains());

        let (s0, c0) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(
                state,
                vec![
                    SeatOccupant::Human(s0),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                ],
            )
        });

        drain_initial(&c0);

        // Human plays a land — the human seat should still receive a
        // combined Events+View Update, behind the land's undo point's mark.
        c0.tx
            .send(ClientMsg::SubmitAction(GameAction::PlayLand(card_id)))
            .unwrap();

        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::UndoMark { .. }));
        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::Update { .. }));

        drop(c0);
        handle.join().unwrap();
    }

    // ── Remote bots (a bot seat a player's client runs) ──────────────────────

    /// Seat 0 a human who runs seat 1's bot; seat 1 holds a Forest.
    fn remote_bot_match(timeout: Duration) -> (ClientChannel, thread::JoinHandle<MatchOutcome>) {
        let mut state = two_player_game();
        state.add_card_to_hand(1, catalog::forest());
        let bot = RemoteBot::new(
            crate::net::BotKind::Heuristic,
            crate::net::LobbyFormat::Constructed,
            0,
            Box::new(HeuristicBot::new()),
            None,
        )
        .with_timeout(timeout);
        let (s0, c0) = seat_pair();
        let handle =
            thread::spawn(move || run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::RemoteBot(bot)]));
        drain_initial(&c0);
        // Seat 0 passes: the bot seat is to act.
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PassPriority)).unwrap();
        (c0, handle)
    }

    /// The bot seat's turn: `(request, state)` from the next `BotTurn`.
    fn bot_turn(c: &ClientChannel) -> (u64, GameState) {
        match next_where(c, |m| matches!(m, ServerMsg::BotTurn { .. })) {
            ServerMsg::BotTurn { seat: 1, request, state, .. } => {
                (request, serde_json::from_str(&state).expect("a BotTurn carries a readable GameState"))
            }
            other => panic!("expected seat 1's BotTurn, got {other:?}"),
        }
    }

    /// End to end: the runner gets the bot seat's position (its own hand
    /// readable), and its answer is played as the seat's move.
    #[test]
    fn a_volunteer_plays_a_remote_bot_seat() {
        let (c0, handle) = remote_bot_match(Duration::from_secs(60));
        let (request, g) = bot_turn(&c0);
        assert_eq!(request, 0);
        assert!(g.players[1].hand.iter().any(|c| c.definition.name == "Forest"), "the bot sees its hand");
        // Seat 0's main phase: the bot passes back, which ends the step.
        let step = g.step;
        c0.tx.send(ClientMsg::BotAnswer { seat: 1, request, action: Some(GameAction::PassPriority) }).unwrap();
        match next_where(&c0, |m| matches!(m, ServerMsg::Update { .. })) {
            ServerMsg::Update { view, .. } => assert_ne!(view.step, step, "the runner's pass was played"),
            _ => unreachable!(),
        }
        drop(c0);
        handle.join().unwrap();
    }

    /// An answer the game rejects isn't asked for again: the server's
    /// fallback plays that position. So does an unanswered request once it
    /// times out, and a late answer to it is dropped.
    #[test]
    fn a_rejected_or_missing_answer_falls_back_to_the_server() {
        let (c0, handle) = remote_bot_match(Duration::from_secs(60));
        let (request, _) = bot_turn(&c0);
        c0.tx
            .send(ClientMsg::BotAnswer { seat: 1, request, action: Some(GameAction::PlayLand(CardId(999_999))) })
            .unwrap();
        // The fallback heuristic decides (a pass: it is seat 0's turn); no
        // second request for the position the bad answer left alone.
        let msg = next_where(&c0, |m| matches!(m, ServerMsg::Update { .. } | ServerMsg::BotTurn { .. }));
        assert!(matches!(msg, ServerMsg::Update { .. }), "fell back instead of asking again, got {msg:?}");
        drop(c0);
        handle.join().unwrap();

        let (c0, handle) = remote_bot_match(Duration::from_millis(200));
        let (request, _) = bot_turn(&c0);
        let msg = next_where(&c0, |m| matches!(m, ServerMsg::Update { .. }));
        assert!(matches!(msg, ServerMsg::Update { .. }), "timed out and fell back");
        c0.tx.send(ClientMsg::BotAnswer { seat: 1, request, action: Some(GameAction::PassPriority) }).unwrap();
        drop(c0);
        handle.join().unwrap();
    }

    // ── Concurrency ──────────────────────────────────────────────────────────

    use std::time::{Duration, Instant};

    /// Drain up to `cap` messages from `rx` within `timeout`. Returns whatever
    /// arrived; useful when the order between two concurrent senders is
    /// non-deterministic but we want to assert on the multiset of outcomes.
    fn drain_within(
        rx: &mpsc::Receiver<ServerMsg>,
        cap: usize,
        timeout: Duration,
    ) -> Vec<ServerMsg> {
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        while out.len() < cap {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            match rx.recv_timeout(deadline - now) {
                Ok(m) => out.push(m),
                Err(_) => break,
            }
        }
        out
    }

    /// Two human seats fire `PlayLand` from independent threads. The actor
    /// processes them serially: seat 0 holds priority and is accepted, seat 1
    /// gets an `ActionError`. Confirms concurrent submissions don't deadlock
    /// or interleave: each accepted action emits one combined `Update`
    /// (events + view) to every seat, in order.
    #[test]
    fn concurrent_submissions_processed_serially() {
        let mut state = two_player_game();
        let s0_card = state.add_card_to_hand(0, catalog::plains());
        let s1_card = state.add_card_to_hand(1, catalog::plains());

        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)])
        });

        drain_initial(&c0);
        drain_initial(&c1);

        // Two independent threads submit at roughly the same moment.
        let t0 = c0.tx.clone();
        let t1 = c1.tx.clone();
        let h0 = thread::spawn(move || {
            t0.send(ClientMsg::SubmitAction(GameAction::PlayLand(s0_card)))
                .unwrap();
        });
        let h1 = thread::spawn(move || {
            t1.send(ClientMsg::SubmitAction(GameAction::PlayLand(s1_card)))
                .unwrap();
        });
        h0.join().unwrap();
        h1.join().unwrap();

        let m0 = drain_within(&c0.rx, 6, Duration::from_secs(2));
        let m1 = drain_within(&c1.rx, 6, Duration::from_secs(2));

        let updates0 = m0.iter().filter(|m| matches!(m, ServerMsg::Update { .. })).count();
        let errs1 = m1.iter().filter(|m| matches!(m, ServerMsg::ActionError(_))).count();
        let updates1 = m1.iter().filter(|m| matches!(m, ServerMsg::Update { .. })).count();

        assert_eq!(updates0, 1, "c0 should see exactly one Update broadcast: {m0:?}");
        assert_eq!(errs1, 1, "c1 should see exactly one ActionError: {m1:?}");
        assert_eq!(updates1, 1, "c1 should see exactly one Update broadcast: {m1:?}");

        drop(c0);
        drop(c1);
        handle.join().unwrap();
    }

    /// One human dropping their channel mid-match must not crash the actor
    /// or stop it servicing the rest (`let _ = tx.send(...)` swallows the
    /// dead seat's error). A match that can't take the seat back concedes it
    /// at once (CR 104.3a), or the table would wait on it forever.
    #[test]
    fn human_disconnect_mid_match_does_not_crash_actor() {
        let mut state = crate::game::multi_player_game(3);
        state.step = TurnStep::PreCombatMain;
        let card_id = state.add_card_to_hand(0, catalog::plains());

        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (s2, c2) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1), SeatOccupant::Human(s2)],
            )
        });

        drain_initial(&c0);
        drain_initial(&c1);
        drain_initial(&c2);

        // Seat 2 disconnects before doing anything: the table hears why, then
        // sees it concede.
        drop(c2);
        match c0.rx.recv_timeout(Duration::from_secs(2)).unwrap() {
            ServerMsg::Notice { text } => assert_eq!(text, "P2 disconnected"),
            other => panic!("expected the drop notice, got {other:?}"),
        }
        match c0.rx.recv_timeout(Duration::from_secs(2)).unwrap() {
            ServerMsg::Update { events, .. } => assert!(
                events.iter().any(|e| matches!(e, GameEventWire::PlayerConceded { player: 2 })),
                "{events:?}",
            ),
            other => panic!("expected the concession, got {other:?}"),
        }

        // Seat 0 keeps playing — this must succeed and produce a normal
        // combined Update on c0, no panic on the broadcast to the
        // already-dead seat 2.
        c0.tx
            .send(ClientMsg::SubmitAction(GameAction::PlayLand(card_id)))
            .unwrap();

        let m0 = drain_within(&c0.rx, 2, Duration::from_secs(2));
        assert!(
            m0.iter().any(|m| matches!(m, ServerMsg::Update { .. })),
            "c0 missing Update after peer disconnect: {m0:?}"
        );

        drop(c0);
        drop(c1);
        handle.join().unwrap();
    }

    /// The pod stall: the seat the table is waiting on drops and never comes
    /// back. It gets the reconnect grace, then concedes (CR 104.3a), and the
    /// rest of the table plays on — nobody is left waiting on an empty chair.
    #[test]
    fn a_dropped_seat_the_table_waits_on_concedes_when_its_grace_runs_out() {
        let mut state = crate::game::multi_player_game(3);
        state.step = TurnStep::PreCombatMain;
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (s2, c2) = seat_pair();
        let (_reattach_tx, reattach_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1), SeatOccupant::Human(s2)],
                vec![],
                MatchOptions {
                    reattach_rx: Some(reattach_rx),
                    reconnect_grace: Duration::from_millis(150),
                    action_timeout: None,
                    chess_clock: None,
                    ..MatchOptions::default()
                },
            )
        });
        drain_initial(&c0);
        drain_initial(&c1);
        drain_initial(&c2);

        // Seat 0 is active and holds priority — the seat everyone waits on.
        drop(c0);
        let msgs = drain_within(&c1.rx, 3, Duration::from_secs(3));
        let notices: Vec<&str> = msgs
            .iter()
            .filter_map(|m| match m {
                ServerMsg::Notice { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            notices,
            ["P0 disconnected — 0 s to reconnect before they concede", "P0 didn't reconnect"],
        );
        let Some(ServerMsg::Update { events, view }) = msgs.last() else {
            panic!("expected the concession after the notices: {msgs:?}");
        };
        assert!(
            events.iter().any(|e| matches!(e, GameEventWire::PlayerConceded { player: 0 })),
            "{events:?}",
        );

        // Whoever the game waits on now is still at the table, and can act.
        let actor = view.priority;
        assert_ne!(actor, 0, "the game still waits on the seat that left");
        let tx = if actor == 1 { &c1 } else { &c2 };
        tx.tx.send(ClientMsg::SubmitAction(GameAction::PassPriority)).unwrap();
        let after = drain_within(&tx.rx, 2, Duration::from_secs(2));
        assert!(
            matches!(after.as_slice(), [ServerMsg::UndoMark { .. }, ServerMsg::Update { .. }, ..]),
            "the pass's mark, then its update: {after:?}"
        );

        drop(c1);
        drop(c2);
        let outcome = handle.join().unwrap();
        assert_eq!(outcome.winner, None, "the match ended with no winner when the table emptied");
    }

    /// When every human seat drops, the match thread must terminate cleanly
    /// — the merged receive on the actor side errors out (all forwarder
    /// threads have exited and dropped their `merged_tx` clones), and
    /// `run_match` returns rather than spinning.
    #[test]
    fn all_humans_disconnect_terminates_match() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)])
        });

        drop(c0);
        drop(c1);

        // The match must end on its own within a reasonable window; we
        // wrap join in a timeout via a signaling channel.
        let (done_tx, done_rx) = mpsc::channel();
        let watcher = thread::spawn(move || {
            handle.join().unwrap();
            let _ = done_tx.send(());
        });
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("run_match should terminate after all humans disconnect");
        watcher.join().unwrap();
    }

    /// A `Concede` is accepted from a seat that does *not* hold priority
    /// (CR 104.3a) — the server intercepts it, eliminates the sender, and the
    /// match ends with the opponent as winner.
    #[test]
    fn concede_off_priority_ends_match() {
        // Seat 0 holds priority at game start; seat 1 concedes anyway.
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match(state, vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)])
        });

        drain_initial(&c0);
        drain_initial(&c1);

        c1.tx
            .send(ClientMsg::SubmitAction(GameAction::Concede))
            .unwrap();

        // Seat 0 wins; both seats should see a MatchOver to that effect.
        let msgs = drain_within(&c0.rx, 10, Duration::from_secs(2));
        assert!(
            msgs.iter()
                .any(|m| matches!(m, ServerMsg::MatchOver { winner: Some(0) })),
            "seat 0 must win after seat 1 concedes off-priority: {:?}",
            msgs.iter().map(std::mem::discriminant).collect::<Vec<_>>(),
        );

        let outcome = handle.join().unwrap();
        assert_eq!(outcome.winner, Some(Some(0)));
        drop(c0);
        drop(c1);
    }

    // ── Reconnection (MatchOptions::reattach_rx) ─────────────────────────────

    /// With reconnection enabled, one seat dropping doesn't end the match
    /// (the other human plays on), and reattaching that seat with a fresh
    /// channel replays YourSeat/MatchStarted/View reflecting the *current*
    /// mid-match state, after which the seat is live again.
    #[test]
    fn reconnect_reattach_replays_state_and_resumes() {
        let mut state = two_player_game();
        let card0 = state.add_card_to_hand(0, catalog::plains());

        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (reattach_tx, reattach_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions {
                    reattach_rx: Some(reattach_rx),
                    reconnect_grace: Duration::from_millis(200),
                    action_timeout: None,
                    chess_clock: None,
                    ..MatchOptions::default()
                },
            )
        });

        drain_initial(&c0);
        drain_initial(&c1);

        // Seat 1 disconnects; seat 0 is still connected so the match lives.
        drop(c1);
        thread::sleep(Duration::from_millis(30));

        // Seat 0 hears about it, then plays its land — proves the match is
        // still running.
        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::Notice { .. }));
        c0.tx
            .send(ClientMsg::SubmitAction(GameAction::PlayLand(card0)))
            .unwrap();
        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::UndoMark { .. }), "the land's undo point, marked");
        assert!(
            matches!(c0.rx.recv().unwrap(), ServerMsg::Update { .. }),
            "match still live for seat 0 after seat 1 dropped",
        );
        assert!(matches!(c0.rx.recv().unwrap(), ServerMsg::UndoPoints(_)), "and the land's undo point");

        // Reconnect seat 1 with a brand-new channel.
        let (s1b, c1b) = seat_pair();
        reattach_tx.send((1, s1b)).unwrap();

        // The reconnected client gets the standard handshake plus a view that
        // reflects seat 0's already-played land.
        assert!(matches!(c1b.rx.recv().unwrap(), ServerMsg::YourSeat(1)));
        assert!(matches!(c1b.rx.recv().unwrap(), ServerMsg::MatchStarted));
        match c1b.rx.recv().unwrap() {
            ServerMsg::View(v) => assert!(
                v.battlefield.iter().any(|p| p.id == card0),
                "reattach view must reflect the mid-match state",
            ),
            other => panic!("expected replayed View, got {other:?}"),
        }

        // Back inside the grace: the table hears it, and the seat does not
        // concede when the grace would have run out.
        match c0.rx.recv_timeout(Duration::from_secs(2)).unwrap() {
            ServerMsg::Notice { text } => assert_eq!(text, "P1 reconnected"),
            other => panic!("expected the reconnect notice, got {other:?}"),
        }
        let later = drain_within(&c0.rx, 4, Duration::from_millis(400));
        assert!(later.is_empty(), "a seat that came back must not concede: {later:?}");

        drop(c0);
        drop(c1b);
        drop(reattach_tx);
        let _ = handle.join();
    }

    /// With reconnection enabled, all humans dropping starts a grace window;
    /// if no one reattaches before it elapses, the match ends.
    #[test]
    fn reconnect_grace_expiry_ends_match() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (reattach_tx, reattach_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let outcome = run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions {
                    reattach_rx: Some(reattach_rx),
                    reconnect_grace: Duration::from_millis(200),
                    action_timeout: None,
                    chess_clock: None,
                    ..MatchOptions::default()
                },
            );
            let _ = done_tx.send(());
            outcome
        });

        drain_initial(&c0);
        drain_initial(&c1);

        // Both gone, nobody reattaches → match ends ~200ms later.
        drop(c0);
        drop(c1);
        done_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("match must end after the reconnect grace expires");
        drop(reattach_tx);
        let _ = handle.join();
    }

    /// A reattach inside the grace window cancels the pending expiry and keeps
    /// the match alive — as long as every dropped seat comes back; one that
    /// stays away concedes (`a_seat_that_stays_away_concedes_to_the_one_that_came_back`).
    #[test]
    fn reconnect_within_grace_keeps_match_alive() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (reattach_tx, reattach_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let outcome = run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions {
                    reattach_rx: Some(reattach_rx),
                    reconnect_grace: Duration::from_millis(1500),
                    action_timeout: None,
                    chess_clock: None,
                    ..MatchOptions::default()
                },
            );
            let _ = done_tx.send(());
            outcome
        });

        drain_initial(&c0);
        drain_initial(&c1);

        // Both drop, then seat 0 reconnects well within the grace (1.5 s: a 400 ms one
        // elapsed under full-suite load on a 4-core box).
        drop(c0);
        drop(c1);
        thread::sleep(Duration::from_millis(50));
        let (s0b, c0b) = seat_pair();
        reattach_tx.send((0, s0b)).unwrap();
        assert!(matches!(c0b.rx.recv().unwrap(), ServerMsg::YourSeat(0)));
        assert!(matches!(c0b.rx.recv().unwrap(), ServerMsg::MatchStarted));
        assert!(matches!(c0b.rx.recv().unwrap(), ServerMsg::View(_)));
        thread::sleep(Duration::from_millis(100));
        let (s1b, c1b) = seat_pair();
        reattach_tx.send((1, s1b)).unwrap();
        assert!(matches!(c1b.rx.recv().unwrap(), ServerMsg::YourSeat(1)));

        // With seat 0 reconnected the deadline is cleared, so the match must
        // NOT end even after the original grace would have elapsed.
        assert!(
            done_rx.recv_timeout(Duration::from_millis(1800)).is_err(),
            "a within-grace reattach must keep the match running",
        );

        // Tear down: drop the reconnected seats; with all humans gone again and
        // no further reattach, the match ends after the grace window.
        drop(c0b);
        drop(c1b);
        drop(reattach_tx);
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("match ends after the final grace window");
        let outcome = handle.join().unwrap();
        assert_eq!(outcome.winner, None, "an emptied table has no winner");
    }

    /// Both seats drop and only seat 0 comes back: the whole-match grace is
    /// off, and seat 1's own grace runs out — it concedes (CR 104.3a), and the
    /// seat that came back wins rather than waiting on it forever.
    #[test]
    fn a_seat_that_stays_away_concedes_to_the_one_that_came_back() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (reattach_tx, reattach_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions {
                    reattach_rx: Some(reattach_rx),
                    reconnect_grace: Duration::from_millis(200),
                    action_timeout: None,
                    chess_clock: None,
                    ..MatchOptions::default()
                },
            )
        });
        drain_initial(&c0);
        drain_initial(&c1);

        drop(c0);
        drop(c1);
        thread::sleep(Duration::from_millis(50));
        let (s0b, c0b) = seat_pair();
        reattach_tx.send((0, s0b)).unwrap();
        let msgs = drain_within(&c0b.rx, 8, Duration::from_secs(3));
        assert!(
            msgs.iter().any(|m| matches!(m, ServerMsg::Notice { text } if text == "P1 didn't reconnect")),
            "{msgs:?}",
        );
        assert!(msgs.iter().any(|m| matches!(m, ServerMsg::MatchOver { winner: Some(0) })), "{msgs:?}");
        assert_eq!(handle.join().unwrap().winner, Some(Some(0)));
        drop(reattach_tx);
    }

    // ── Mid-match spectators (MatchOptions::spectate_rx) ─────────────────────

    /// A spectator attaching to a live match via `spectate_rx` gets the
    /// opening handshake (with the spectator sentinel seat), a hand-hiding
    /// view, and every subsequent action's `Update` — also hand-hiding.
    #[test]
    fn mid_match_spectator_attaches_and_sees_hidden_hands() {
        let mut state = two_player_game();
        let card0 = state.add_card_to_hand(0, catalog::plains());
        state.add_card_to_hand(1, catalog::plains());

        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (spectate_tx, spectate_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions { spectate_rx: Some(spectate_rx), ..MatchOptions::default() },
            )
        });

        drain_initial(&c0);
        drain_initial(&c1);

        // A fresh connection attaches as a spectator mid-match.
        let (s_spec, c_spec) = seat_pair();
        spectate_tx.send(s_spec.into()).unwrap();

        // Handshake: sentinel seat, MatchStarted, then a spectator view.
        match c_spec.rx.recv().unwrap() {
            ServerMsg::YourSeat(s) => assert_eq!(s, crate::net::SPECTATOR_SEAT),
            other => panic!("expected YourSeat(SPECTATOR_SEAT), got {other:?}"),
        }
        assert!(matches!(c_spec.rx.recv().unwrap(), ServerMsg::MatchStarted));
        match c_spec.rx.recv().unwrap() {
            ServerMsg::View(v) => {
                assert_eq!(v.your_seat, crate::net::SPECTATOR_SEAT);
                assert!(
                    v.players.iter().all(|p| p
                        .hand
                        .iter()
                        .all(|c| matches!(c, crate::net::HandCardView::Hidden { .. }))),
                    "spectator's initial view must hide every hand",
                );
            }
            other => panic!("expected spectator View, got {other:?}"),
        }

        // Seat 0 plays a land — the spectator receives the Update, hands hidden.
        c0.tx
            .send(ClientMsg::SubmitAction(GameAction::PlayLand(card0)))
            .unwrap();
        let msgs = drain_within(&c_spec.rx, 4, Duration::from_secs(2));
        let update = msgs
            .iter()
            .find_map(|m| match m {
                ServerMsg::Update { events, view } => Some((events, view)),
                _ => None,
            })
            .expect("spectator should receive the action's Update");
        let (events, view) = update;
        assert!(
            events.iter().any(|e| matches!(e, GameEventWire::LandPlayed { .. })),
            "spectator Update must carry the land-played event",
        );
        assert!(
            view.players.iter().all(|p| p
                .hand
                .iter()
                .all(|c| matches!(c, crate::net::HandCardView::Hidden { .. }))),
            "spectator Update view must keep hands hidden",
        );

        drop(c0);
        drop(c1);
        drop(c_spec);
        handle.join().unwrap();
    }

    /// A spectator's submitted action is silently dropped (seat == usize::MAX)
    /// — it must not mutate state or crash the actor, and the seated players
    /// keep playing.
    #[test]
    fn mid_match_spectator_actions_are_ignored() {
        let mut state = two_player_game();
        let card0 = state.add_card_to_hand(0, catalog::plains());

        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (spectate_tx, spectate_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions { spectate_rx: Some(spectate_rx), ..MatchOptions::default() },
            )
        });

        drain_initial(&c0);
        drain_initial(&c1);

        let (s_spec, c_spec) = seat_pair();
        spectate_tx.send(s_spec.into()).unwrap();
        // Drain the spectator handshake.
        let _ = drain_within(&c_spec.rx, 3, Duration::from_secs(1));

        // The spectator tries to play seat 0's land — must be dropped (no
        // ActionError, no state change).
        c_spec
            .tx
            .send(ClientMsg::SubmitAction(GameAction::PlayLand(card0)))
            .unwrap();
        thread::sleep(Duration::from_millis(30));

        // Seat 0 can still legally play that very land — proving the
        // spectator's attempt did nothing.
        c0.tx
            .send(ClientMsg::SubmitAction(GameAction::PlayLand(card0)))
            .unwrap();
        let m0 = drain_within(&c0.rx, 2, Duration::from_secs(2));
        assert!(
            m0.iter().any(|m| matches!(m, ServerMsg::Update { .. })),
            "seat 0's land play must still succeed after the spectator's no-op: {m0:?}",
        );

        drop(c0);
        drop(c1);
        drop(c_spec);
        handle.join().unwrap();
    }

    /// A lurking spectator must NOT keep an abandoned reconnectable match
    /// alive: once every human drops, the grace window still expires and the
    /// match ends even though a spectator is still attached.
    #[test]
    fn lurking_spectator_does_not_keep_abandoned_match_alive() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let (reattach_tx, reattach_rx) = mpsc::channel();
        let (spectate_tx, spectate_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let outcome = run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions {
                    reattach_rx: Some(reattach_rx),
                    spectate_rx: Some(spectate_rx),
                    reconnect_grace: Duration::from_millis(200),
                    action_timeout: None,
                    chess_clock: None,
                    ..MatchOptions::default()
                },
            );
            let _ = done_tx.send(());
            outcome
        });

        drain_initial(&c0);
        drain_initial(&c1);

        // A spectator is watching.
        let (s_spec, c_spec) = seat_pair();
        spectate_tx.send(s_spec.into()).unwrap();
        let _ = drain_within(&c_spec.rx, 3, Duration::from_secs(1));

        // Both humans leave; nobody reattaches. The match must still end after
        // the grace window despite the spectator hanging around.
        drop(c0);
        drop(c1);
        done_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("a lurking spectator must not keep an abandoned match alive");

        drop(reattach_tx);
        drop(spectate_tx);
        drop(c_spec);
        let _ = handle.join();
    }

    /// A bot-only match has no merged_rx blocking step: the actor pumps
    /// `drive_bots` until the game ends. With both players at 1 life and a
    /// hasted attacker, combat damage in turn 1 wins the game — exercising
    /// the no-humans branch end-to-end.
    #[test]
    fn bot_vs_bot_runs_to_completion() {
        let mut state = two_player_game();
        state.players[0].life = 1;
        state.players[1].life = 1;
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        state.clear_sickness(bear);

        let (done_tx, done_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_match(
                state,
                vec![
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                ],
            );
            let _ = done_tx.send(());
        });

        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("bot-vs-bot match should reach game over within 10s");
        handle.join().unwrap();
    }

    /// MatchOutcome should capture winner + life totals at game end —
    /// not just the turn count. Pins the new fields (`winner`,
    /// `final_life_totals`) against a deterministic 1-life-vs-1-life
    /// bot-vs-bot match.
    #[test]
    fn match_outcome_captures_winner_and_life_totals() {
        let mut state = two_player_game();
        state.players[0].life = 1;
        state.players[1].life = 1;
        // Seat 0 has a 2/2 attacker, seat 1 has nothing. Seat 0 should
        // win once it untaps (haste not required since end-of-step) /
        // attacks.
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        state.clear_sickness(bear);
        let handle = thread::spawn(move || {
            run_match(
                state,
                vec![
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                ],
            )
        });
        let outcome = handle.join().expect("match thread finishes");
        assert_eq!(outcome.final_life_totals.len(), 2, "two seats");
        // Winner is populated (either side could win depending on bot
        // dice, but the field must not be None given the game ended).
        assert!(outcome.winner.is_some(), "winner field populated post-game-over");
    }

    /// Bot-vs-bot smoke test on the Cube format: five fixed two-colour
    /// pairings must reach game over within the timeout, catching
    /// target-selection freezes (Vandalblast → lone artifact, Counterspell →
    /// lone creature) that only show up under specific card combinations.
    ///
    /// Seeded on purpose: an entropy-seeded version once timed out with the
    /// hanging pairing unrecoverable, and a gate whose failure can't be
    /// reproduced can't be acted on. Random exploration belongs to the
    /// `overflow` ladder sweep. The budget guards a *freeze*, so it sits far
    /// above a healthy trial (~1 s for all five solo).
    #[test]
    fn bot_vs_bot_random_cube_decks_terminate() {
        let rejections_before = bot_rejection_count();
        // 0..5 are the smoke trials; the five named seeds are regressions.
        // 2113 / 2719 / 3789 posed a `ChooseCards` target modal over cards in
        // *exile* for a board-shaped filter (Tester of the Tangential,
        // Nekrataal, Kor Sanctifiers), which the bot could only answer with no
        // cards and the engine then rejected. 3637 is a Juggernaut behind an
        // unpayable CR 508.1g attack tax: required to attack by CR 508.1d and
        // rejected for attacking by the tax gate. 62 is Timeless Witness, and
        // it guards the *other* direction — widening the off-board gate to
        // `prefers_graveyard_target` poses that modal over every card in every
        // graveyard and in exile, which the bot answers with none.
        //
        // The whole seed range is a sweep: set the loop to `0..4000u64`, add
        // an `eprintln!` of the seed and run it `--no-capture`. Last run clean
        // at the ninety-seventh pass (`527f872f`, 4,000 pairings, ~980 s
        // debug, `bot_rejection_count()` unmoved).
        for seed in [0u64, 1, 2, 3, 4, 62, 2113, 2719, 3637, 3789] {
            let state = crate::cube::build_cube_state_seeded(seed);
            let (done_tx, done_rx) = mpsc::channel();
            let handle = thread::spawn(move || {
                // Per-thread, so it has to be installed inside the match
                // thread; with it the whole trial replays exactly.
                crate::server::bot::set_jitter_seed(Some(seed));
                run_match(
                    state,
                    vec![
                        SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                        SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    ],
                );
                let _ = done_tx.send(());
            });
            done_rx
                .recv_timeout(Duration::from_secs(180))
                .unwrap_or_else(|_| panic!("cube bot-vs-bot seed {seed} did not terminate"));
            handle.join().unwrap();
        }
        // A bot seat submitting an illegal action is always a bug:
        // `drive_bots` counts only accepted actions as progress, so a seat
        // that can only propose illegal ones ends the match where it stands.
        assert_eq!(
            bot_rejection_count(),
            rejections_before,
            "a bot seat submitted an illegal action (the `server:` line above names it)",
        );
    }

    /// A spectator channel attached to a 2-bot match must receive
    /// MatchStarted/View on hookup and MatchOver when the game ends. Any
    /// action the spectator submits is silently dropped (no ActionError
    /// surfaces, the match keeps running).
    #[test]
    fn spectator_receives_broadcasts_and_match_over() {
        let mut state = two_player_game();
        state.players[0].life = 1;
        state.players[1].life = 1;
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        state.clear_sickness(bear);

        let (spec_seat, spec_client) = seat_pair();
        let handle = thread::spawn(move || {
            run_match_spectated(
                state,
                vec![
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                ],
                vec![spec_seat],
            );
        });

        // Initial handshake — a spectator gets the sentinel seat (not seat 0).
        match spec_client.rx.recv().unwrap() {
            ServerMsg::YourSeat(s) => assert_eq!(s, crate::net::SPECTATOR_SEAT),
            other => panic!("expected YourSeat(SPECTATOR_SEAT), got {other:?}"),
        }
        assert!(matches!(spec_client.rx.recv().unwrap(), ServerMsg::MatchStarted));
        assert!(matches!(spec_client.rx.recv().unwrap(), ServerMsg::View(_)));

        // The spectator should eventually see MatchOver. Drain everything
        // and assert at least one MatchOver arrived.
        let drained = drain_within(&spec_client.rx, 200, Duration::from_secs(10));
        assert!(
            drained.iter().any(|m| matches!(m, ServerMsg::MatchOver { .. })),
            "spectator must receive MatchOver: {:?}",
            drained.iter().map(std::mem::discriminant).collect::<Vec<_>>(),
        );

        drop(spec_client);
        handle.join().unwrap();
    }

    /// Bot-vs-bot on the Modern demo decks (BRG / Goryo's). Same shape as
    /// the cube test but uses the curated demo decks; both regress the
    /// match-driver against bot loop deadlocks.
    #[test]
    fn bot_vs_bot_modern_demo_decks_terminate() {
        use crate::demo::build_demo_state_seeded;
        let state = build_demo_state_seeded(0xDECAF);
        let (done_tx, done_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            // Both halves of the match's randomness pinned: the deal by the
            // seeded builder, the bot's tie-breaks by the jitter stream. The
            // assertion is termination, and a reproducible match is one whose
            // failure can be re-run.
            crate::server::bot::set_jitter_seed(Some(0xDECAF));
            run_match(
                state,
                vec![
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                ],
            );
            let _ = done_tx.send(());
        });
        done_rx
            .recv_timeout(Duration::from_secs(30))
            .expect("modern demo bot-vs-bot match must terminate");
        handle.join().unwrap();
    }

    /// 4-player bot FFA on the Commander demo deck (Rofellos mono-green
    /// mirror), end to end: command zone set up for all seats, commanders
    /// bounced back by the replacement, cast-from-CZ + tax through
    /// `HeuristicBot`, 21-commander-damage SBA ending the game, plus 4-seat
    /// rotation, APNAP ordering and team-aware combat validation as FFA.
    #[test]
    fn bot_vs_bot_commander_demo_terminates() {
        use crate::demo::build_commander_state_seeded;
        let state = build_commander_state_seeded(0xC0FFEE);
        let (done_tx, done_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            crate::server::bot::set_jitter_seed(Some(0xC0FFEE));
            run_match(
                state,
                vec![
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                ],
            );
            let _ = done_tx.send(());
        });
        // Both the deal and the bot's tie-breaks are pinned above, so this is
        // one fixed game rather than a draw from a distribution whose tail ran
        // to 15 s. The ceiling is only there to end a real hang: the game is
        // 23 s alone, 54 CPU-seconds in the routine container, and 120 s ran
        // out twice beside other jobs (2026-12-23).
        done_rx
            .recv_timeout(Duration::from_secs(600))
            .expect("commander 4-player FFA bot match must terminate");
        handle.join().unwrap();
    }

    /// `dump_deadlock_state` writes a self-describing JSON file under
    /// `debug/` with `kind: "bot_deadlock"` plus the live snapshot.
    /// The watchdog (`report_deadlock`) wraps this with a panic; the
    /// test exercises the I/O path without tripping the panic so we
    /// can assert on the output schema.
    #[test]
    fn dump_deadlock_state_writes_self_describing_json() {
        use serde_json::Value;
        use std::fs;
        let mut state = two_player_game();
        state.players[0].life = 13;
        state.add_card_to_battlefield(0, catalog::tireless_tracker());

        let path = dump_deadlock_state(&state, Duration::from_secs(7))
            .expect("dump_deadlock_state should succeed");
        let body = fs::read_to_string(&path).expect("read back");
        let parsed: Value = serde_json::from_str(&body).expect("valid JSON");
        assert_eq!(parsed["kind"], "bot_deadlock");
        assert_eq!(parsed["elapsed_secs"], 7);
        assert_eq!(parsed["turn"], state.turn_number);
        assert_eq!(parsed["snapshot"]["players"][0]["life"], 13);
        assert!(
            parsed["snapshot"]["battlefield"]
                .as_array()
                .is_some_and(|a| a.iter().any(|c| c["name"] == "Tireless Tracker")),
            "deadlock dump should include battlefield contents: {body}",
        );
        // Full-state dump enables bit-exact replay (preserves
        // pending_decision, delayed triggers, etc. that the
        // snapshot omits). Smoke-check that it's present and
        // round-trips player life through the engine's Serialize
        // impl.
        assert_eq!(
            parsed["full_state"]["players"][0]["life"], 13,
            "deadlock dump should embed the full GameState",
        );
        let _ = fs::remove_file(&path);
    }

    /// `LatestSnapshot` (the spectator's read-port for the in-game
    /// debug exporter) must be populated with the *initial* state
    /// before any action is processed. Otherwise a match that
    /// deadlocks immediately would leave the export prompt with
    /// nothing to capture beyond the seat-projected `ClientView`.
    #[test]
    fn snapshot_sink_is_populated_before_first_action() {
        let mut state = two_player_game();
        // Seed something distinctive so the test can verify the
        // snapshot really came from this state and not the default.
        state.players[0].life = 7;
        state.add_card_to_battlefield(0, catalog::grizzly_bears());

        let sink: SnapshotSink = Arc::new(Mutex::new(SnapshotSinkState::default()));
        let sink_for_match = Arc::clone(&sink);

        let (done_tx, done_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_match_full(
                state,
                vec![
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                ],
                vec![],
                Some(sink_for_match),
            );
            let _ = done_tx.send(());
        });

        // Poll the sink until populated or until the match ends —
        // even with no input the actor publishes the initial state
        // before entering its loop.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(guard) = sink.lock()
                && let Some(snap) = guard.snapshot()
            {
                assert_eq!(
                    snap.players[0].life, 7,
                    "initial snapshot must reflect the seeded state",
                );
                assert!(
                    snap.battlefield.iter().any(|c| c.name == "Grizzly Bears"),
                    "initial snapshot must include the seeded battlefield",
                );
                break;
            }
            if Instant::now() >= deadline {
                panic!("snapshot sink was never populated within 5s");
            }
            thread::sleep(Duration::from_millis(20));
        }

        // Don't care whether the match ends — just don't leak the
        // thread on a slow CI runner.
        let _ = done_rx.recv_timeout(Duration::from_secs(30));
        let _ = handle.join();
    }
    #[test]
    fn parse_chess_clock_handles_edge_cases() {
        assert_eq!(parse_chess_clock(None), None, "unset → disabled");
        assert_eq!(parse_chess_clock(Some("0")), None, "0 → disabled");
        assert_eq!(parse_chess_clock(Some(" 300 ")), Some(Duration::from_secs(300)));
        assert_eq!(parse_chess_clock(Some("5m")), None, "garbage → disabled");
    }

    /// A move is billed up to when it arrived; the next slice starts then, and
    /// a clock nobody is on bills no one.
    #[test]
    fn the_chess_clock_bills_the_seat_on_it() {
        let ten = Duration::from_secs(10);
        let mut left = vec![Some(ten), Some(ten)];
        let mut since = Some((1, Instant::now() - Duration::from_secs(4)));
        bill_clock(&mut left, &mut since);
        assert_eq!(left[0], Some(ten));
        assert!(left[1].is_some_and(|l| l > Duration::from_secs(5) && l <= Duration::from_secs(6)));
        bill_clock(&mut left, &mut since);
        assert!(left[1].is_some_and(|l| l > Duration::from_secs(5)), "not billed twice");
        let before = left.clone();
        bill_clock(&mut left, &mut None);
        assert_eq!(left, before);
    }

    /// With a chess clock set, a stalled human seat's flag falls and the
    /// server concedes for it, ending the 1v1 match.
    #[test]
    fn chess_clock_flag_fall_concedes_stalled_seat() {
        let state = two_player_game();
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions {
                    action_timeout: None,
                    chess_clock: Some(Duration::from_millis(50)),
                    ..MatchOptions::default()
                },
            )
        });
        drain_initial(&c0);
        drain_initial(&c1);
        // Neither client acts; whoever is on the clock flags. In 1v1 the
        // other seat wins and the match ends.
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut over = false;
        let mut clock_notices = 0u32;
        'outer: while Instant::now() < deadline {
            for ch in [&c0, &c1] {
                while let Ok(msg) = ch.rx.try_recv() {
                    match msg {
                        ServerMsg::Clock { .. } => clock_notices += 1,
                        ServerMsg::MatchOver { .. } => {
                            over = true;
                            break 'outer;
                        }
                        _ => {}
                    }
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(over, "flag fall never ended the match");
        assert!(clock_notices > 0, "no seat was told it was on the clock");
        drop(c0);
        drop(c1);
        let outcome = handle.join().unwrap();
        assert!(outcome.winner.is_some(), "the non-flagged seat won");
    }

    /// Passes, after 700 ms of thought the first time.
    struct SlowBot(bool);
    impl Bot for SlowBot {
        fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
            if expected_actor(state, &GameAction::PassPriority) != seat || state.pending_decision.is_some() {
                return None;
            }
            if !std::mem::replace(&mut self.0, true) {
                thread::sleep(Duration::from_millis(700));
            }
            Some(GameAction::PassPriority)
        }
    }

    /// Who is out of a game with bots and leaves has it end there. The bots
    /// played on to the end, for nobody, and until then it was a game to go on
    /// with.
    #[test]
    fn bots_stop_once_the_player_who_is_out_has_left() {
        /// Passes, a hundred times a second.
        struct SteadyBot;
        impl Bot for SteadyBot {
            fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
                let acts = expected_actor(state, &GameAction::PassPriority) == seat && state.pending_decision.is_none();
                acts.then(|| {
                    thread::sleep(Duration::from_millis(10));
                    GameAction::PassPriority
                })
            }
        }
        let mut state = crate::game::multi_player_game(4);
        state.step = TurnStep::PreCombatMain;
        for seat in 0..4 {
            (0..40).for_each(|_| _ = state.add_card_to_library(seat, catalog::forest()));
        }
        let (s0, c0) = seat_pair();
        let (over_tx, over) = mpsc::channel();
        thread::spawn(move || {
            let bots = (1..4).map(|_| SeatOccupant::Bot(Box::new(SteadyBot)));
            let seats = std::iter::once(SeatOccupant::Human(s0)).chain(bots).collect();
            _ = over_tx.send(run_match_with(state, seats, vec![], MatchOptions::default()));
        });
        drain_initial(&c0);
        c0.tx.send(ClientMsg::SubmitAction(GameAction::Concede)).unwrap();
        // It goes on without them, and they may watch.
        let seen = drain_within(&c0.rx, 30, Duration::from_secs(5));
        let out = |m: &ServerMsg| matches!(m, ServerMsg::Update { view, .. } if view.players[0].eliminated);
        assert!(seen.iter().filter(|m| out(m)).count() > 5, "{}", seen.len());
        drop(c0);
        let outcome = over.recv_timeout(Duration::from_secs(5)).expect("the bots stop");
        assert_eq!(outcome.winner, None, "nobody has won it");
        assert!(outcome.loss_reasons[0].is_some());
    }

    /// One pass is for one window. Two, sent in the same moment, took the
    /// player past the next one too: the second waited for the bot.
    #[test]
    fn a_pass_sent_before_the_bot_moved_is_not_for_the_window_after() {
        let (s0, c0) = seat_pair();
        let handle = thread::spawn(move || {
            let seats = vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(SlowBot(false)))];
            run_match_with(two_player_game(), seats, vec![], MatchOptions::default())
        });
        drain_initial(&c0);
        c0.tx.send(ClientMsg::SubmitAuto(GameAction::PassPriority)).unwrap();
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PassPriority)).unwrap();
        let mut priority = Vec::new();
        while let Ok(msg) = c0.rx.recv_timeout(Duration::from_secs(if priority.len() < 2 { 20 } else { 1 })) {
            if let ServerMsg::Update { view, .. } = msg {
                priority.push(view.priority);
            }
        }
        assert_eq!(priority, [1, 0], "the bot's, then the player's to use");
        // What it is sent after that counts.
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PassPriority)).unwrap();
        let next = std::iter::from_fn(|| c0.rx.recv_timeout(Duration::from_secs(20)).ok())
            .find_map(|msg| if let ServerMsg::Update { view, .. } = msg { Some(view.priority) } else { None });
        assert_eq!(next, Some(1));
        drop(c0);
        handle.join().unwrap();
    }

    /// A bot's thinking isn't on the human's chess clock. The slice ran on
    /// until the bots were done, so a slow bot could flag its opponent.
    #[test]
    fn chess_clock_does_not_bill_a_human_for_the_bots_thinking() {
        let (s0, c0) = seat_pair();
        let handle = thread::spawn(move || {
            run_match_with(
                two_player_game(),
                vec![SeatOccupant::Human(s0), SeatOccupant::Bot(Box::new(SlowBot(false)))],
                vec![],
                MatchOptions { chess_clock: Some(Duration::from_millis(600)), ..MatchOptions::default() },
            )
        });
        drain_initial(&c0);
        // The human passes at once; the bot then thinks for longer than the
        // human's whole budget.
        c0.tx.send(ClientMsg::SubmitAction(GameAction::PassPriority)).unwrap();
        let mut running = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            match c0.rx.recv_timeout(Duration::from_millis(100)) {
                // The human's clock, the bot's think, the human's clock again.
                Ok(ServerMsg::Clock { running: r, .. }) => {
                    running.push(r);
                    if running.len() == 3 {
                        break;
                    }
                }
                Ok(ServerMsg::MatchOver { .. }) => panic!("flagged by the bot's think"),
                _ => {}
            }
        }
        assert_eq!(running, vec![Some(0), None, Some(0)]);
        drop(c0);
        handle.join().unwrap();
    }

    #[test]
    fn parse_action_timeout_handles_edge_cases() {
        assert_eq!(parse_action_timeout(None), None, "unset → disabled");
        assert_eq!(parse_action_timeout(Some("")), None, "empty → disabled");
        assert_eq!(parse_action_timeout(Some("0")), None, "0 → disabled");
        assert_eq!(parse_action_timeout(Some(" 45 ")), Some(Duration::from_secs(45)),
            "whitespace is trimmed");
        // A typo (non-numeric) warns and disables rather than panicking.
        assert_eq!(parse_action_timeout(Some("30s")), None, "garbage → disabled");
    }

    /// A table doesn't wait out the whole rope at every pass of someone who
    /// has gone.
    #[test]
    fn the_rope_is_short_for_a_player_who_left_their_seat() {
        let limit = Duration::from_secs(60);
        assert_eq!([0, 1, 2, 9].map(|n| rope_length(limit, n, true)), [limit, limit, AWAY_ROPE, AWAY_ROPE]);
        assert_eq!(rope_length(limit, 5, false), limit, "dropped, and may be reconnecting");
        assert_eq!(rope_length(Duration::from_secs(1), 2, true), Duration::from_secs(1));
    }

    /// With an action timeout set, a stalled human seat is auto-passed:
    /// the turn advances without the client ever submitting an action.
    #[test]
    fn action_timeout_auto_passes_stalled_seat() {
        let state = two_player_game();
        let turn0 = state.turn_number;
        let (s0, c0) = seat_pair();
        let (s1, c1) = seat_pair();
        let handle = thread::spawn(move || {
            run_match_with(
                state,
                vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1)],
                vec![],
                MatchOptions {
                    action_timeout: Some(Duration::from_millis(30)),
                    chess_clock: None,
                    ..MatchOptions::default()
                },
            )
        });
        drain_initial(&c0);
        drain_initial(&c1);
        // Neither client acts; the rope should pass priority through whole
        // turns. Wait for a view whose turn number advanced, and check the
        // seats were told their clock started (`ServerMsg::Rope`).
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut advanced = false;
        let mut rope_notices = 0u32;
        'outer: while Instant::now() < deadline {
            for ch in [&c0, &c1] {
                while let Ok(msg) = ch.rx.try_recv() {
                    let view = match msg {
                        ServerMsg::View(v) => Some(v),
                        ServerMsg::Update { view, .. } => Some(view),
                        ServerMsg::Rope { .. } => {
                            rope_notices += 1;
                            None
                        }
                        _ => None,
                    };
                    if view.is_some_and(|v| v.turn > turn0) {
                        advanced = true;
                        break 'outer;
                    }
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(advanced, "rope never advanced the turn");
        assert!(rope_notices > 0, "seats were never told the rope armed");
        drop(c0);
        drop(c1);
        let _ = handle.join();
    }
}
