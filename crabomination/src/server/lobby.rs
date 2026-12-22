//! Pre-match lobby system.
//!
//! The lobby layer sits between "connected" and "in a match": a connection
//! browses the open lobbies, then creates one (choosing a [`LobbyFormat`]) or
//! joins one; a lobby with the seat count its gamemode requires starts the
//! match for everyone in it.
//!
//! Two pieces:
//! - [`LobbyManager`] — a pure state machine over connection ids. It owns the
//!   open lobbies (each with a pre-built [`GameState`], so its capacity is
//!   exactly `state.players.len()`) and turns one client command into
//!   messages to send plus an optional "start this match now" directive. No
//!   threads, no I/O — directly unit-testable.
//! - [`serve_lobbies`] — the threaded driver. It owns the socket-backed
//!   [`SeatChannel`]s, polls them for lobby commands, applies each to the
//!   manager, ships the resulting messages, and hands a filled lobby's channels
//!   to [`run_match`].

use crate::fxhash::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use crate::game::GameState;
use crate::net::{
    BotKind, ClientMsg, LobbyBotInfo, LobbyFormat, LobbyInfo, ServerMsg, SpectatableInfo, TableSettings,
};

use super::game_record::{self, Journal, SeatRecord, TableRecord};
use super::{
    run_match_with, MatchOptions, MatchOutcome, MctsBot, MctsConfig, Resumed, SeatChannel, SeatOccupant,
    RECONNECT_GRACE, RESTART_GRACE,
};

/// The bot a lobby seat gets: the strongest adopted pilot. History and
/// ladder cells are in ML_NOTES (rounds 69, 74, 85 and the 2026-11 entries).
///
/// - Duels: the 256-iteration search with the champion value net as its
///   leaf (`EvalWeights::net_on_default`, ladder `mcts-net67-256`; adopted
///   round 74, 53.3 / 55.2). The net is a runtime input: the server boots
///   `nets/champion.safetensors` (or `CRAB_NET`) into `SLOT_BEST`, and
///   without the file `net_on_default` falls through to the material leaf
///   (the round-64 pilot `mcts-dflt-256`).
/// - Pods (more than two seats): the heuristic default. The net's encoder
///   is two-seat (`net_eval::net_for_state`), and the material-leaf search
///   has never been measured in a pod.
/// - Cube duels add the FRA fixes bundle
///   ([`super::EvalWeights::with_fra_fixes`], round 85, +3.3 / +4.1).
/// - Cube, Modern and SOS duels, when a policy-headed net is loaded into the
///   candidate slot (`nets/policy-champion.safetensors` /
///   `CRAB_POLICY_NET`), search main phases and combat over the complete
///   move list on its priors (`MctsConfig::menu_windows`, the client's pilot)
///   with the fixes bundle and the combat, search and hold-arm fixes
///   (`MctsConfig::with_combat_fix` / `with_search_fixes` / `with_hold_arm`;
///   Modern / SOS adopted 2026-11-12, +10 to +13 over the plain search).
///   Without the policy net Modern and SOS keep the plain search on the
///   default weights.
fn default_bot(seats: usize, format: crate::net::LobbyFormat, budget: SearchBudget) -> Box<dyn super::Bot> {
    if seats > 2 {
        return Box::new(super::HeuristicBot::new());
    }
    use crate::net::LobbyFormat;
    let weights = super::EvalWeights::net_on_default();
    let mut cfg = MctsConfig { iterations: 256, horizon_turns: 3, weights, ..MctsConfig::default() };
    let cube = format == LobbyFormat::Cube;
    if cube {
        cfg.weights = cfg.weights.with_fra_fixes();
    }
    let slot = super::net_eval::SLOT_CANDIDATE;
    if matches!(format, LobbyFormat::Cube | LobbyFormat::Modern | LobbyFormat::Sos) && super::net_eval::slot_has_policy(slot) {
        if !cube {
            // Modern and SOS measured the fixes bundle only with the search.
            cfg.weights = cfg.weights.with_fra_fixes();
        }
        cfg.menu_windows = super::mcts::MENU_MAIN | super::mcts::MENU_COMBAT;
        cfg.policy_slot = slot;
        // After the weights are final: the search fixes set one of them.
        cfg = cfg.with_combat_fix().with_search_fixes().with_hold_arm().with_audit_fixes().with_review_fixes().with_evidence_redeal();
    }
    budget.apply(&mut cfg);
    Box::new(MctsBot::new(cfg))
}

/// How much machine a bot seat's search may use: [`MctsConfig`]'s
/// `search_threads`, `menu_threads` and `deadline_ms`. None of them changes
/// what the search computes except the deadline, which only cuts a decision
/// that runs past it (the client's since 2026-12-01). Before 2026-12-12 a
/// lobby or volunteer bot searched serially with no cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchBudget {
    pub search_threads: usize,
    pub menu_threads: usize,
    pub deadline_ms: u32,
}

impl SearchBudget {
    /// The server's: it runs a thread per match, so a quarter of the
    /// machine for the menu rounds (1..=4) and a serial root search;
    /// `CRAB_SERVER_SEARCH_THREADS` / `CRAB_SERVER_MENU_THREADS` /
    /// `CRAB_SERVER_DEADLINE_MS` override.
    pub fn server() -> Self {
        let env = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok());
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        SearchBudget {
            search_threads: env("CRAB_SERVER_SEARCH_THREADS").unwrap_or(1).max(1),
            menu_threads: env("CRAB_SERVER_MENU_THREADS").unwrap_or((cores / 4).clamp(1, 4)),
            deadline_ms: env("CRAB_SERVER_DEADLINE_MS").map_or(2_000, |v| v as u32),
        }
    }

    fn apply(self, cfg: &mut MctsConfig) {
        cfg.search_threads = self.search_threads.max(1);
        cfg.menu_threads = self.menu_threads;
        cfg.deadline_ms = self.deadline_ms;
    }
}

/// The bot of `kind` for a seat of a `seats`-seat `format` match: what plays
/// a bot seat, on the server or on the client that volunteered to run it
/// (`remote_bot`), so a seat plays the same wherever it runs — given the same
/// nets loaded there.
pub fn build_bot(kind: BotKind, seats: usize, format: LobbyFormat) -> Box<dyn super::Bot> {
    build_bot_with(kind, seats, format, SearchBudget::server())
}

/// [`build_bot`] with an explicit [`SearchBudget`]: a client volunteering a
/// seat (`bot_runner`) passes its own machine's.
pub fn build_bot_with(kind: BotKind, seats: usize, format: LobbyFormat, budget: SearchBudget) -> Box<dyn super::Bot> {
    match kind {
        BotKind::Standard => default_bot(seats, format, budget),
        BotKind::Heuristic => Box::new(super::HeuristicBot::new()),
        // `default_bot`'s search without the policy net's move list. The
        // net leaf reads only duels (`net_eval::net_for_state`), so a pod
        // searches on the material count.
        BotKind::Search => {
            let mut weights = super::EvalWeights::net_on_default();
            if format == LobbyFormat::Cube {
                weights = weights.with_fra_fixes();
            }
            let mut cfg = MctsConfig { iterations: 256, horizon_turns: 3, weights, ..MctsConfig::default() };
            budget.apply(&mut cfg);
            Box::new(MctsBot::new(cfg))
        }
    }
}

/// Who may run a lobby's bot seats. Read from the environment by
/// [`serve_lobbies`]; [`LobbyManager::new`] allows both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotPolicy {
    /// The server runs bot seats itself (`CRAB_SERVER_BOTS`, default on).
    /// Off, every bot seat runs on a player's client: the host's unless
    /// another member volunteers.
    pub server: bool,
    /// Players may run bot seats on their own machines
    /// (`CRAB_VOLUNTEER_BOTS`, default on).
    pub volunteers: bool,
}

impl Default for BotPolicy {
    fn default() -> Self {
        Self { server: true, volunteers: true }
    }
}

impl BotPolicy {
    /// `CRAB_SERVER_BOTS=0` / `CRAB_VOLUNTEER_BOTS=0` turn either off. With
    /// both off a lobby can have no bot seats at all.
    pub fn from_env() -> Self {
        let on = |key: &str| std::env::var(key).map_or(true, |v| v.trim() != "0");
        Self { server: on("CRAB_SERVER_BOTS"), volunteers: on("CRAB_VOLUNTEER_BOTS") }
    }

    /// Who runs a new bot seat `host` adds: the server, or else the host.
    fn runner_for_new(self, host: ConnId) -> Result<Option<ConnId>, &'static str> {
        match (self.server, self.volunteers) {
            (true, _) => Ok(None),
            (false, true) => Ok(Some(host)),
            (false, false) => Err("this server runs no bots and doesn't let players run them"),
        }
    }
}

/// Callback invoked when a lobby-started match finishes, with its gamemode,
/// wall-clock duration, and outcome. Lets the server binary fold lobby matches
/// into its rolling match stats / logs — lobby mode is the default, so without
/// this the server would have no per-match observability at all.
pub type MatchEndHook = Arc<dyn Fn(LobbyFormat, Duration, MatchOutcome) + Send + Sync>;

/// Where a valid [`ClientMsg::Resume`] token routes a reconnecting connection:
/// the running match's reattach channel and the seat to re-claim. One entry
/// per human seat; the entries for a match share its `reattach_tx`.
struct ResumeTarget {
    reattach_tx: mpsc::Sender<(usize, SeatChannel)>,
    match_id: u64,
    seat: usize,
}

/// A live match as the driver keeps it: how to spectate it, and the
/// connection-slot guards of everyone in it, so the connection cap stays held
/// until the match ends.
struct RunningMatch<G> {
    /// Injects a `SeatChannel` into the match as a read-only spectator.
    spectate_tx: mpsc::Sender<SeatChannel>,
    /// The guard of each seat's latest connection; `None` for a bot, or a
    /// player who hasn't come back since a server restart.
    seat_guards: Vec<Option<G>>,
    spectator_guards: Vec<G>,
    /// The listing advertised to browsers; a private table isn't listed.
    info: SpectatableInfo,
    private: bool,
}

/// Sent by a finished match thread back to the driver ([`Finish`]).
struct MatchDone {
    match_id: u64,
}

/// Generate an unguessable resume token. Two freshly-seeded `RandomState`s
/// (seeded from the OS RNG for HashMap DoS-resistance) yield 128 bits of
/// effectively-random hex — enough that another player can't guess a token
/// and hijack a seat on a LAN game.
fn new_token() -> String {
    format!("{:016x}{:016x}", random_u64(), random_u64())
}

/// 64 bits from the OS RNG, by way of a fresh `RandomState`'s keys.
pub(super) fn random_u64() -> u64 {
    use std::hash::BuildHasher;
    std::collections::hash_map::RandomState::new().hash_one(0u8)
}

/// Identifier the driver assigns to each connection so the [`LobbyManager`]
/// can reason about membership without touching the channels themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnId(pub u64);

/// Build the opening [`GameState`] for a gamemode. The lobby's capacity is
/// read from this state's player count, so the two can never disagree.
pub fn build_state(format: LobbyFormat) -> GameState {
    match format {
        LobbyFormat::Modern => crate::demo::build_demo_state(),
        LobbyFormat::Cube => crate::cube::build_cube_state(),
        LobbyFormat::Sos => crate::sos_mode::build_sos_state(),
        LobbyFormat::Commander => crate::demo::build_commander_state(),
    }
}

/// A lobby's opening state and, for Commander, the field it was dealt from:
/// four power-balanced stock decks rather than the field's first four.
fn build_lobby_state(format: LobbyFormat) -> (GameState, Vec<crate::pod::PodDeck>) {
    use rand::RngExt;
    match format {
        LobbyFormat::Commander => {
            let mut rng = rand::rng();
            let field = crate::pod::power::balanced_field(4, crate::pod::power::MIDDLE, rng.random());
            let seats: Vec<crate::pod::SeatDeck<'_>> = field.iter().map(crate::pod::SeatDeck::from).collect();
            (crate::demo::build_commander_pod_seeded(&seats, rng.random()), field)
        }
        other => (build_state(other), Vec::new()),
    }
}

/// One seat in a lobby: a human connection (with its display name, captured
/// when seated) or a bot.
#[derive(Clone)]
enum Slot {
    /// `deck`: the Commander list this player submitted
    /// (`ClientMsg::SetLobbyDeck`); `None` plays the seat's stock pod deck.
    Human { conn: ConnId, name: String, deck: Option<LobbyDeck> },
    /// `runner`: the member whose client runs it; `None`: the server.
    Bot { kind: BotKind, runner: Option<ConnId> },
}

/// A validated Commander list submitted for one lobby seat.
#[derive(Clone)]
struct LobbyDeck {
    commanders: Vec<crate::cube::CardFactory>,
    main: Vec<crate::cube::CardFactory>,
    /// The commander name(s), " + "-joined — what the lobby shows.
    label: String,
}

/// Longest decklist `SetLobbyDeck` accepts. A 100-card list with set codes
/// and export tags is a few kilobytes; this only bounds a hostile message.
const MAX_DECKLIST_BYTES: usize = 64 * 1024;

/// One open lobby. Holds the pre-built state that will become the match.
struct Lobby {
    id: u64,
    name: String,
    format: LobbyFormat,
    settings: TableSettings,
    /// What others join it with (`crate::invite`).
    code: String,
    /// Seats in order (the creator is seat 0). A mix of human connections and
    /// bots; the match starts when `seats.len() == capacity`.
    seats: Vec<Slot>,
    /// Pre-built game state; `capacity == state.players.len()`. Moved into
    /// the match when the lobby fills.
    state: GameState,
    /// A Commander lobby's stock decks, one per seat — what a bot (or a
    /// human who submitted no list) plays: a power-balanced field
    /// (`pod::power::balanced_field`), dealt when the lobby opens. Empty in
    /// the other formats.
    field: Vec<crate::pod::PodDeck>,
}

impl Lobby {
    fn capacity(&self) -> usize {
        self.state.players.len()
    }
    fn human_count(&self) -> usize {
        self.seats.iter().filter(|s| matches!(s, Slot::Human { .. })).count()
    }
    fn bot_count(&self) -> usize {
        self.seats.iter().filter(|s| matches!(s, Slot::Bot { .. })).count()
    }
    /// The human connections seated here, in seat order.
    fn members(&self) -> Vec<ConnId> {
        self.seats
            .iter()
            .filter_map(|s| match s {
                Slot::Human { conn, .. } => Some(*conn),
                Slot::Bot { .. } => None,
            })
            .collect()
    }
    /// The human members' display names, in seat order.
    fn member_names(&self) -> Vec<String> {
        self.seats
            .iter()
            .filter_map(|s| match s {
                Slot::Human { name, .. } => Some(name.clone()),
                Slot::Bot { .. } => None,
            })
            .collect()
    }
    fn info(&self, policy: BotPolicy) -> LobbyInfo {
        let member_names = self.member_names();
        let seat_of = |runner: ConnId| {
            self.seats.iter().position(|s| matches!(s, Slot::Human { conn, .. } if *conn == runner))
        };
        let bot_seats = self
            .seats
            .iter()
            .enumerate()
            .filter_map(|(slot, s)| match s {
                Slot::Bot { kind, runner } => Some(LobbyBotInfo {
                    slot,
                    kind: *kind,
                    runner: runner.and_then(seat_of),
                    runner_name: runner.and_then(seat_of).and_then(|i| match &self.seats[i] {
                        Slot::Human { name, .. } => Some(name.clone()),
                        Slot::Bot { .. } => None,
                    }),
                }),
                Slot::Human { .. } => None,
            })
            .collect();
        let host_name = member_names.first().cloned().unwrap_or_default();
        LobbyInfo {
            id: self.id,
            name: self.name.clone(),
            format: self.format,
            host_name,
            member_names,
            players: self.human_count(),
            bots: self.bot_count(),
            capacity: self.capacity(),
            member_decks: self
                .seats
                .iter()
                .filter_map(|s| match s {
                    Slot::Human { deck, .. } => Some(deck.as_ref().map(|d| d.label.clone())),
                    Slot::Bot { .. } => None,
                })
                .collect(),
            bot_seats,
            server_bots: policy.server,
            volunteer_bots: policy.volunteers,
            settings: self.settings,
            code: self.code.clone(),
        }
    }

    /// The state the match starts from. A pod where nobody submitted a list
    /// keeps the state built at creation; otherwise every seat is re-dealt
    /// from its submitted deck or, failing one, its stock pod deck.
    fn take_state(self) -> GameState {
        if !self.seats.iter().any(|s| matches!(s, Slot::Human { deck: Some(_), .. })) {
            return self.state;
        }
        let stock = &self.field;
        let seats: Vec<crate::pod::SeatDeck<'_>> = self
            .seats
            .iter()
            .zip(stock)
            .map(|(slot, stock)| match slot {
                Slot::Human { deck: Some(d), .. } => {
                    crate::pod::SeatDeck { commanders: &d.commanders, main: &d.main }
                }
                _ => crate::pod::SeatDeck { commanders: stock.commanders, main: stock.main },
            })
            .collect();
        use rand::RngExt;
        crate::demo::build_commander_pod_seeded(&seats, rand::rng().random())
    }
}

/// Each seat's in-game name: a human's display name, and "Bot N" for a
/// bot — with its deck in a Commander pod ("Bot 1: Sigarda (GW)", the local
/// pod's labels), where a bot seat always plays the lobby's field deck for
/// that seat (`Lobby::take_state`, `Lobby::field`).
fn seat_names(lobby: &Lobby) -> Vec<String> {
    let stock = (lobby.format == LobbyFormat::Commander).then_some(&lobby.field);
    let mut bots = 0;
    lobby
        .seats
        .iter()
        .enumerate()
        .map(|(i, s)| match s {
            Slot::Human { name, .. } => name.clone(),
            Slot::Bot { .. } => {
                bots += 1;
                match stock.as_ref().and_then(|d| d.get(i)) {
                    Some(deck) => format!("Bot {bots}: {}", deck.name),
                    None => format!("Bot {bots}"),
                }
            }
        })
        .collect()
}

/// A seat in a filled lobby, ready to become a match occupant.
pub enum SeatSpec {
    Human(ConnId),
    /// A bot the server runs.
    Bot(BotKind),
    /// A bot `runner`'s client runs (`remote_bot`); `runner` is a `Human`
    /// seat of the same match.
    RemoteBot { kind: BotKind, runner: ConnId },
}

/// A filled lobby ready to become a match: the gamemode, pre-built state, and
/// seats in order. The driver maps each `Human` seat back to its channel and
/// each `Bot` seat to a fresh `HeuristicBot`.
pub struct StartMatch {
    pub format: LobbyFormat,
    pub settings: TableSettings,
    pub state: GameState,
    pub seats: Vec<SeatSpec>,
    /// One label per seat, in seat order: a human's display name or "Bot".
    /// Surfaced to spectators in [`crate::net::SpectatableInfo`].
    pub seat_labels: Vec<String>,
    /// Who may run bots: a remote bot whose runner drops falls back to its
    /// own kind on the server only if the server runs bots.
    pub bot_policy: BotPolicy,
}

/// Result of applying one command: messages to deliver, plus an optional match
/// to start. Kept data-only so [`LobbyManager`] stays I/O-free and testable.
#[derive(Default)]
pub struct LobbyOutcome {
    pub sends: Vec<(ConnId, ServerMsg)>,
    pub start: Option<StartMatch>,
}

impl LobbyOutcome {
    fn send(&mut self, conn: ConnId, msg: ServerMsg) {
        self.sends.push((conn, msg));
    }
}

/// Flood gate: a connection may issue at most this many lobby commands per
/// [`FLOOD_WINDOW`]; exceeding it flags the connection for disconnection
/// (create/leave loops otherwise amplify into a LobbyList broadcast to every
/// browser per command).
const FLOOD_MAX: usize = 40;
const FLOOD_WINDOW: Duration = Duration::from_secs(5);

/// Pure lobby state machine. See the module docs.
#[derive(Default)]
pub struct LobbyManager {
    lobbies: Vec<Lobby>,
    /// Every live connection (browsing or in a lobby).
    conns: HashSet<ConnId>,
    /// Connection → the lobby id it currently sits in. Absent ⇒ browsing.
    conn_lobby: HashMap<ConnId, u64>,
    /// Connection → display name (from `JoinMatch`), captured into a seat's
    /// `Slot::Human` when the connection creates or joins a lobby.
    conn_name: HashMap<ConnId, String>,
    /// Connection → recent command timestamps inside [`FLOOD_WINDOW`]
    /// (the sliding-window flood gate behind [`Self::note_command`]).
    conn_cmd_times: HashMap<ConnId, Vec<Instant>>,
    next_id: u64,
    /// Who may run bot seats.
    pub bot_policy: BotPolicy,
}

impl LobbyManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new connection arrived and is browsing. Greets it with the current
    /// lobby list.
    pub fn register(&mut self, conn: ConnId) -> LobbyOutcome {
        self.conns.insert(conn);
        self.conn_name.entry(conn).or_insert_with(|| "Player".to_string());
        let mut out = LobbyOutcome::default();
        out.send(conn, self.lobby_list_msg());
        out
    }

    /// Display name for `conn`, defaulting to "Player".
    fn name_of(&self, conn: ConnId) -> String {
        self.conn_name.get(&conn).cloned().unwrap_or_else(|| "Player".to_string())
    }

    /// Apply one client message from `conn`. Non-lobby messages (game actions
    /// while still browsing, etc.) are ignored.
    pub fn handle(&mut self, conn: ConnId, msg: ClientMsg) -> LobbyOutcome {
        match msg {
            ClientMsg::JoinMatch { name } => {
                // Remember the announced name (used when this connection later
                // takes a seat); a connection already seated keeps the name it
                // was seated with.
                if let Some(clean) = super::sanitize_name(&name, 24) {
                    self.conn_name.insert(conn, clean);
                }
                let mut out = LobbyOutcome::default();
                out.send(conn, self.lobby_list_msg());
                out
            }
            ClientMsg::ListLobbies => {
                let mut out = LobbyOutcome::default();
                out.send(conn, self.lobby_list_msg());
                out
            }
            ClientMsg::CreateLobby { name, format, settings } => self.create(conn, name, format, settings),
            ClientMsg::ConfigureLobby { settings } => self.configure(conn, settings),
            ClientMsg::JoinLobby { lobby_id } => self.join(conn, lobby_id),
            ClientMsg::JoinByCode { code } => self.join_by_code(conn, &code),
            ClientMsg::AddBotToLobby => self.add_bot(conn),
            ClientMsg::RemoveBotFromLobby => self.remove_bot(conn),
            ClientMsg::StartLobby => self.start_lobby(conn),
            ClientMsg::LeaveLobby => self.leave(conn),
            ClientMsg::SetLobbyDeck { decklist } => self.set_deck(conn, &decklist),
            ClientMsg::ConfigureBot { slot, kind, run_here } => self.configure_bot(conn, slot, kind, run_here),
            // `Resume` / spectate commands are handled by the driver (they need
            // the channel + running-match registry, not lobby state); they
            // never reach the manager. Game traffic from a browsing connection
            // is ignored.
            // Lobby-phase chat: relayed to the sender's lobby-mates.
            ClientMsg::Chat { text } => self.chat(conn, &text),
            // The transport answers the connection's own messages.
            ClientMsg::Hello { .. }
            | ClientMsg::Pong { .. }
            | ClientMsg::Resume { .. }
            | ClientMsg::ListSpectatable
            | ClientMsg::SpectateMatch { .. }
            | ClientMsg::SubmitAction(_)
            | ClientMsg::SubmitAuto(_)
            | ClientMsg::RequestUndo { .. }
            | ClientMsg::RespondUndo { .. }
            | ClientMsg::RequestHint
            | ClientMsg::BotAnswer { .. }
            | ClientMsg::Debug(_) => LobbyOutcome::default(),
        }
    }

    /// Record one lobby command from `conn` at `now`; returns `false` once
    /// the connection exceeds the sliding-window flood budget ([`FLOOD_MAX`]
    /// per [`FLOOD_WINDOW`]) — the driver then drops it.
    pub fn note_command(&mut self, conn: ConnId, now: Instant) -> bool {
        let times = self.conn_cmd_times.entry(conn).or_default();
        times.retain(|t| now.duration_since(*t) < FLOOD_WINDOW);
        times.push(now);
        times.len() <= FLOOD_MAX
    }

    /// A connection dropped. Remove it from any lobby (tidying or notifying as
    /// needed) and forget it.
    pub fn disconnect(&mut self, conn: ConnId) -> LobbyOutcome {
        self.conn_cmd_times.remove(&conn);
        let mut out = self.remove_from_lobby(conn);
        self.conns.remove(&conn);
        self.conn_name.remove(&conn);
        self.push_browser_list(&mut out);
        out
    }

    fn create(
        &mut self,
        conn: ConnId,
        name: String,
        format: LobbyFormat,
        settings: TableSettings,
    ) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        if self.conn_lobby.contains_key(&conn) {
            out.send(conn, ServerMsg::LobbyError {
                message: "already in a lobby".into(),
            });
            return out;
        }
        // Lobby names are broadcast to every browsing connection, so they get
        // the same control-character/length clamp as display names and chat.
        let name = super::sanitize_name(&name, 48)
            .unwrap_or_else(|| format!("Lobby {}", self.next_id));
        let id = self.next_id;
        self.next_id += 1;
        let (state, field) = build_lobby_state(format);
        let lobby = Lobby {
            id,
            name,
            format,
            settings,
            code: self.new_code(),
            seats: vec![Slot::Human { conn, name: self.name_of(conn), deck: None }],
            state,
            field,
        };
        self.lobbies.push(lobby);
        self.conn_lobby.insert(conn, id);
        self.notify_members(id, &mut out);
        // No auto-start: a lobby only begins when the host explicitly starts it
        // (`StartLobby`), even once it's full.
        self.push_browser_list(&mut out);
        out
    }

    /// A lobby code no open lobby has.
    fn new_code(&self) -> String {
        loop {
            let code = crate::invite::lobby_code(random_u64());
            if !self.lobbies.iter().any(|l| l.code == code) {
                return code;
            }
        }
    }

    /// `ConfigureLobby`: the host changes the table's settings.
    fn configure(&mut self, conn: ConnId, settings: TableSettings) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).expect("host_lobby names a live lobby");
        if std::mem::replace(&mut lobby.settings, settings) != settings {
            self.notify_members(lobby_id, &mut out);
            self.push_browser_list(&mut out);
        }
        out
    }

    /// Is `conn` the host (seat 0 / first human) of `lobby_id`?
    fn is_host(&self, conn: ConnId, lobby_id: u64) -> bool {
        self.lobbies
            .iter()
            .find(|l| l.id == lobby_id)
            .and_then(|l| l.members().first().copied())
            == Some(conn)
    }

    /// Resolve `conn`'s lobby and confirm it's the host, or push the
    /// appropriate `LobbyError` and return `None`.
    fn host_lobby(&mut self, conn: ConnId, out: &mut LobbyOutcome) -> Option<u64> {
        let Some(&lobby_id) = self.conn_lobby.get(&conn) else {
            out.send(conn, ServerMsg::LobbyError { message: "not in a lobby".into() });
            return None;
        };
        if !self.is_host(conn, lobby_id) {
            out.send(conn, ServerMsg::LobbyError { message: "only the host can do that".into() });
            return None;
        }
        Some(lobby_id)
    }

    /// Add a bot seat to the lobby (host-only); errors if already full. Never
    /// starts the match — a full lobby waits for the host (`start_lobby`).
    fn add_bot(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).unwrap();
        if lobby.seats.len() >= lobby.capacity() {
            out.send(conn, ServerMsg::LobbyError { message: "lobby is full".into() });
            return out;
        }
        let runner = match self.bot_policy.runner_for_new(conn) {
            Ok(runner) => runner,
            Err(message) => {
                out.send(conn, ServerMsg::LobbyError { message: message.into() });
                return out;
            }
        };
        lobby.seats.push(Slot::Bot { kind: BotKind::default(), runner });
        self.notify_members(lobby_id, &mut out);
        self.push_browser_list(&mut out);
        out
    }

    /// In-lobby chat: sanitize and relay to every human member of the
    /// sender's lobby as `ServerMsg::Chat`, stamped with the sender's seat
    /// index + display name. Browsers not seated in a lobby are ignored.
    fn chat(&mut self, conn: ConnId, text: &str) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(&lobby_id) = self.conn_lobby.get(&conn) else {
            out.send(conn, ServerMsg::LobbyError { message: "not in a lobby".into() });
            return out;
        };
        let Some(text) = super::sanitize_chat(text) else { return out };
        let Some(lobby) = self.lobbies.iter().find(|l| l.id == lobby_id) else { return out };
        let Some((seat, name)) = lobby.seats.iter().enumerate().find_map(|(i, s)| match s {
            Slot::Human { conn: c, name, .. } if *c == conn => Some((i, name.clone())),
            _ => None,
        }) else {
            return out;
        };
        let msg = ServerMsg::Chat { seat, name, text };
        for s in &lobby.seats {
            if let Slot::Human { conn: c, .. } = s {
                out.send(*c, msg.clone());
            }
        }
        out
    }

    /// Remove the most-recently-added bot seat (host-only).
    fn remove_bot(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).unwrap();
        if let Some(pos) = lobby.seats.iter().rposition(|s| matches!(s, Slot::Bot { .. })) {
            lobby.seats.remove(pos);
            self.notify_members(lobby_id, &mut out);
            self.push_browser_list(&mut out);
        }
        out
    }

    /// Host requests an immediate start, filling every empty seat with a bot.
    fn start_lobby(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).unwrap();
        if lobby.seats.len() < lobby.capacity() {
            let runner = match self.bot_policy.runner_for_new(conn) {
                Ok(runner) => runner,
                Err(message) => {
                    out.send(conn, ServerMsg::LobbyError { message: format!("{message}: fill the seats with players") });
                    return out;
                }
            };
            while lobby.seats.len() < lobby.capacity() {
                lobby.seats.push(Slot::Bot { kind: BotKind::default(), runner });
            }
        }
        self.maybe_start(lobby_id, &mut out);
        self.push_browser_list(&mut out);
        out
    }

    /// `ConfigureBot`: set bot seat `slot`'s kind, and run it on `conn`'s
    /// machine (`run_here`) or the server's. The host may change any bot
    /// seat; another member only one the server runs or they run.
    fn configure_bot(&mut self, conn: ConnId, slot: usize, kind: BotKind, run_here: bool) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let error = |out: &mut LobbyOutcome, message: &str| {
            out.send(conn, ServerMsg::LobbyError { message: message.into() });
        };
        let Some(&lobby_id) = self.conn_lobby.get(&conn) else {
            error(&mut out, "not in a lobby");
            return out;
        };
        let host = self.is_host(conn, lobby_id);
        let policy = self.bot_policy;
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).expect("conn_lobby names a live lobby");
        let Some(Slot::Bot { kind: seat_kind, runner }) = lobby.seats.get_mut(slot) else {
            error(&mut out, "that seat is not a bot");
            return out;
        };
        if !host && runner.is_some_and(|r| r != conn) {
            error(&mut out, "another player runs that bot");
            return out;
        }
        let new_runner = if run_here {
            if !policy.volunteers {
                error(&mut out, "this server doesn't let players run bots");
                return out;
            }
            Some(conn)
        } else if policy.server {
            None
        } else if host {
            // Nobody else to hand it to: it stays with whoever runs it, or
            // comes to the host.
            Some(runner.unwrap_or(conn))
        } else {
            error(&mut out, "this server runs no bots: someone must run it");
            return out;
        };
        *seat_kind = kind;
        *runner = new_runner;
        self.notify_members(lobby_id, &mut out);
        self.push_browser_list(&mut out);
        out
    }

    /// `SetLobbyDeck`: validate `text` as a Commander list and seat it in
    /// `conn`'s slot (an empty text clears it back to the stock deck).
    fn set_deck(&mut self, conn: ConnId, text: &str) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let error = |out: &mut LobbyOutcome, message: String| {
            out.send(conn, ServerMsg::LobbyError { message });
        };
        let Some(&lobby_id) = self.conn_lobby.get(&conn) else {
            error(&mut out, "not in a lobby".into());
            return out;
        };
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else {
            return out;
        };
        if lobby.format != LobbyFormat::Commander {
            error(&mut out, "only a Commander lobby takes your own deck".into());
            return out;
        }
        if text.len() > MAX_DECKLIST_BYTES {
            error(&mut out, "decklist is too long".into());
            return out;
        }
        let deck = if text.trim().is_empty() {
            None
        } else {
            let parsed = crate::decklist::parse_decklist(text);
            if !parsed.unknown.is_empty() {
                error(
                    &mut out,
                    format!(
                        "{} card(s) not in the catalog: {}",
                        parsed.unknown.len(),
                        crate::format::error_summary(&parsed.unknown, 4),
                    ),
                );
                return out;
            }
            match parsed.commander_list() {
                Ok(list) => {
                    let label = list
                        .commanders
                        .iter()
                        .map(|f| f().name.to_string())
                        .collect::<Vec<_>>()
                        .join(" + ");
                    Some(LobbyDeck { commanders: list.commanders, main: list.main, label })
                }
                Err(errs) => {
                    error(&mut out, crate::format::error_summary(&errs, 3));
                    return out;
                }
            }
        };
        for slot in &mut lobby.seats {
            if let Slot::Human { conn: c, deck: d, .. } = slot
                && *c == conn
            {
                *d = deck;
                break;
            }
        }
        self.notify_members(lobby_id, &mut out);
        out
    }

    /// Send every human member of `lobby_id` a `LobbyJoined` with their
    /// *current* seat index, so each client's view of the lobby (and whether it
    /// is the host, slot 0) survives joins, leaves and bot add/remove.
    fn notify_members(&self, lobby_id: u64, out: &mut LobbyOutcome) {
        let Some(lobby) = self.lobbies.iter().find(|l| l.id == lobby_id) else { return };
        let info = lobby.info(self.bot_policy);
        for (i, slot) in lobby.seats.iter().enumerate() {
            if let Slot::Human { conn, .. } = slot {
                out.send(*conn, ServerMsg::LobbyJoined { lobby: info.clone(), your_slot: i });
            }
        }
    }

    /// `JoinByCode`: the only way into a private lobby.
    fn join_by_code(&mut self, conn: ConnId, typed: &str) -> LobbyOutcome {
        let code = crate::invite::normalize_lobby_code(typed);
        match self.lobbies.iter().find(|l| Some(&l.code) == code.as_ref()).map(|l| l.id) {
            Some(id) => self.seat_in(conn, id),
            None => {
                let mut out = LobbyOutcome::default();
                out.send(conn, ServerMsg::LobbyError { message: "no open lobby has that code".into() });
                out
            }
        }
    }

    fn join(&mut self, conn: ConnId, lobby_id: u64) -> LobbyOutcome {
        // Ids are handed out in order, so a private lobby's is easily guessed.
        if self.lobbies.iter().any(|l| l.id == lobby_id && l.settings.private) {
            let mut out = LobbyOutcome::default();
            out.send(conn, ServerMsg::LobbyError { message: "that lobby is private: join it by its code".into() });
            return out;
        }
        self.seat_in(conn, lobby_id)
    }

    fn seat_in(&mut self, conn: ConnId, lobby_id: u64) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        if self.conn_lobby.contains_key(&conn) {
            out.send(conn, ServerMsg::LobbyError {
                message: "already in a lobby".into(),
            });
            return out;
        }
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else {
            out.send(conn, ServerMsg::LobbyError {
                message: "lobby no longer exists".into(),
            });
            return out;
        };
        if lobby.seats.len() >= lobby.capacity() {
            out.send(conn, ServerMsg::LobbyError { message: "lobby is full".into() });
            return out;
        }
        let name = self.name_of(conn);
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).unwrap();
        lobby.seats.push(Slot::Human { conn, name, deck: None });
        self.conn_lobby.insert(conn, lobby_id);
        // Tell the new member and everyone already waiting their current slot.
        self.notify_members(lobby_id, &mut out);
        self.push_browser_list(&mut out);
        out
    }

    fn leave(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = self.remove_from_lobby(conn);
        // The leaver is browsing again — hand them a fresh list.
        if self.conns.contains(&conn) {
            out.send(conn, self.lobby_list_msg());
        }
        self.push_browser_list(&mut out);
        out
    }

    /// If `lobby_id` is now at capacity (humans + bots), pull it out and emit
    /// a `StartMatch` carrying the seats in order.
    fn maybe_start(&mut self, lobby_id: u64, out: &mut LobbyOutcome) {
        let Some(idx) = self.lobbies.iter().position(|l| l.id == lobby_id) else { return };
        if self.lobbies[idx].seats.len() < self.lobbies[idx].capacity() {
            return;
        }
        let lobby = self.lobbies.remove(idx);
        for m in lobby.members() {
            self.conn_lobby.remove(&m);
            // The members are leaving the lobby system for a match; the driver
            // moves their channels into the match, so drop them from browsing
            // and forget their flood window (they'll never `disconnect` here).
            self.conns.remove(&m);
            self.conn_cmd_times.remove(&m);
        }
        let seats = lobby
            .seats
            .iter()
            .map(|s| match s {
                Slot::Human { conn, .. } => SeatSpec::Human(*conn),
                Slot::Bot { kind, runner: None } => SeatSpec::Bot(*kind),
                Slot::Bot { kind, runner: Some(runner) } => SeatSpec::RemoteBot { kind: *kind, runner: *runner },
            })
            .collect();
        let seat_labels = seat_names(&lobby);
        let (format, settings) = (lobby.format, lobby.settings);
        let mut state = lobby.take_state();
        // The dealt state names its seats "Player N" (`demo::deal_pod`); the
        // HUD, the log and chat read these, so the lobby's names go in.
        for (p, name) in state.players.iter_mut().zip(&seat_labels) {
            p.name = name.clone();
        }
        out.start = Some(StartMatch { format, settings, state, seats, seat_labels, bot_policy: self.bot_policy });
    }

    /// Remove `conn` from whatever lobby it's in. Notifies the remaining human
    /// members, or drops the lobby entirely once no humans are left (a
    /// bot-only lobby can't start).
    fn remove_from_lobby(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.conn_lobby.remove(&conn) else { return out };
        let Some(idx) = self.lobbies.iter().position(|l| l.id == lobby_id) else { return out };
        self.lobbies[idx]
            .seats
            .retain(|s| !matches!(s, Slot::Human { conn: c, .. } if *c == conn));
        if self.lobbies[idx].human_count() == 0 {
            self.lobbies.remove(idx);
        } else {
            // The bots the leaver ran go to the server, or to the (new) host
            // when the server runs none.
            let heir = (!self.bot_policy.server).then(|| self.lobbies[idx].members()[0]);
            for s in &mut self.lobbies[idx].seats {
                if let Slot::Bot { runner, .. } = s
                    && *runner == Some(conn)
                {
                    *runner = heir;
                }
            }
            // Seats shifted — re-send each remaining member their new slot
            // (this also transfers the host to the new seat 0).
            self.notify_members(lobby_id, &mut out);
        }
        out
    }

    fn lobby_list_msg(&self) -> ServerMsg {
        ServerMsg::LobbyList {
            lobbies: self
                .lobbies
                .iter()
                .filter(|l| !l.settings.private)
                .map(|l| l.info(self.bot_policy))
                .collect(),
        }
    }

    /// Push a refreshed lobby list to every connection that is browsing (not
    /// currently inside a lobby), so open browsers update live.
    fn push_browser_list(&self, out: &mut LobbyOutcome) {
        let msg = self.lobby_list_msg();
        for &conn in &self.conns {
            if !self.conn_lobby.contains_key(&conn) {
                out.sends.push((conn, msg.clone()));
            }
        }
    }
}

/// What the lobby is doing, for a status line or a LAN announcement. Updated by
/// the driver every turn.
#[derive(Debug, Default)]
pub struct LobbyActivity {
    /// Lobbies in the list, waiting to start.
    pub open: AtomicUsize,
    /// Matches being played.
    pub playing: AtomicUsize,
    /// Connections browsing or waiting in a lobby.
    pub waiting: AtomicUsize,
}

/// How [`serve_lobbies_with`] runs.
pub struct LobbyOptions {
    /// Invoked when a lobby-started match finishes.
    pub on_match_end: MatchEndHook,
    pub bot_policy: BotPolicy,
    /// Keep every running match's record here, and pick up the ones a previous
    /// run left (`game_record::Journal`): a server restart then costs the
    /// players a reconnect rather than the game. `None`: matches die with the
    /// process. A directory another server is using is left alone, and this one
    /// then saves nothing.
    pub save_dir: Option<PathBuf>,
    pub activity: Arc<LobbyActivity>,
    /// Set to close every lobby and return. Matches being played go on, but
    /// nobody can come back to one or join it as a spectator.
    pub stop: Arc<AtomicBool>,
}

impl Default for LobbyOptions {
    fn default() -> Self {
        Self {
            on_match_end: Arc::new(|_, _, _| {}),
            bot_policy: BotPolicy::from_env(),
            save_dir: None,
            activity: Arc::default(),
            stop: Arc::default(),
        }
    }
}

/// [`serve_lobbies_with`] with the default options and this hook. Pass
/// `Arc::new(|_, _, _| {})` to ignore the outcomes.
pub fn serve_lobbies<G>(new_conns: mpsc::Receiver<(ConnId, SeatChannel, G)>, on_match_end: MatchEndHook) {
    serve_lobbies_with(new_conns, LobbyOptions { on_match_end, ..LobbyOptions::default() });
}

/// Threaded lobby driver. Owns the connections' [`SeatChannel`]s, feeds their
/// inbound lobby commands to a [`LobbyManager`], delivers the outgoing
/// messages, and spawns a match thread when a lobby fills.
///
/// Each connection carries an opaque guard `G` (e.g. a connection-slot RAII
/// token) that lives exactly as long as the connection, or as the match it
/// went into, so a cap held at accept time stays held for the match. Tests
/// pass `()`.
///
/// `new_conns` streams freshly-accepted connections. The loop polls
/// non-blockingly and returns when `new_conns` closes and no connections
/// remain, or on `options.stop`.
///
/// A filled lobby's match is registered for spectating, unless it is private:
/// a browsing connection can `ListSpectatable` and `SpectateMatch { match_id }`
/// to attach read-only (holding its connection guard for the watch). The
/// entry is dropped when the match ends.
pub fn serve_lobbies_with<G>(new_conns: mpsc::Receiver<(ConnId, SeatChannel, G)>, options: LobbyOptions) {
    let mut driver = Driver::new(options);
    driver.restore_saved();
    let mut accepting = true;
    while !driver.options.stop.load(Ordering::Relaxed) {
        driver.prune_finished();

        // Intake newly-accepted connections.
        loop {
            match new_conns.try_recv() {
                Ok((id, ch, guard)) => driver.connected(id, ch, guard),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    accepting = false;
                    break;
                }
            }
        }

        // Drain each connection's pending lobby commands.
        let ids: Vec<ConnId> = driver.channels.keys().copied().collect();
        for id in ids {
            // Until it has nothing more to say, or is gone: dropped, or moved
            // into a match.
            while driver.serve_one(id) {}
        }

        driver.note_activity();
        if !accepting && driver.channels.is_empty() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// [`serve_lobbies_with`]'s state between turns.
struct Driver<G> {
    mgr: LobbyManager,
    options: LobbyOptions,
    saves: Option<SaveDir>,
    /// Everyone not in a match.
    channels: HashMap<ConnId, (SeatChannel, G)>,
    /// Live resume tokens → the running match's reattach channel + seat.
    registry: HashMap<String, ResumeTarget>,
    /// Live matches, keyed by match id.
    running: HashMap<u64, RunningMatch<G>>,
    next_match_id: u64,
    /// A finished match reports here so the driver can prune its resume tokens
    /// (otherwise a stale token would only be cleared on a failed resume) and
    /// drop its registry entry.
    done_tx: mpsc::Sender<MatchDone>,
    done_rx: mpsc::Receiver<MatchDone>,
}

/// A match about to run: a filled lobby's, or one a previous server left.
struct Launch<G> {
    format: LobbyFormat,
    settings: TableSettings,
    state: GameState,
    occupants: Vec<SeatOccupant>,
    seat_labels: Vec<String>,
    /// The resume token of each human seat.
    tokens: Vec<(usize, String)>,
    seat_guards: Vec<Option<G>>,
    reattach_tx: mpsc::Sender<(usize, SeatChannel)>,
    reattach_rx: mpsc::Receiver<(usize, SeatChannel)>,
    journal: Option<(PathBuf, Journal)>,
    resumed: Option<Resumed>,
}

impl<G> Driver<G> {
    fn new(options: LobbyOptions) -> Self {
        let (done_tx, done_rx) = mpsc::channel();
        Self {
            mgr: LobbyManager { bot_policy: options.bot_policy, ..LobbyManager::new() },
            saves: options.save_dir.as_deref().and_then(SaveDir::open),
            options,
            channels: HashMap::default(),
            registry: HashMap::default(),
            running: HashMap::default(),
            next_match_id: 0,
            done_tx,
            done_rx,
        }
    }

    fn note_activity(&self) {
        let activity = &self.options.activity;
        activity.open.store(self.mgr.lobbies.iter().filter(|l| !l.settings.private).count(), Ordering::Relaxed);
        activity.playing.store(self.running.len(), Ordering::Relaxed);
        activity.waiting.store(self.channels.len(), Ordering::Relaxed);
    }

    /// Forget the matches that have ended: their tokens, and the slot guards
    /// of everyone who was in them.
    fn prune_finished(&mut self) {
        while let Ok(done) = self.done_rx.try_recv() {
            self.registry.retain(|_, target| target.match_id != done.match_id);
            self.running.remove(&done.match_id);
        }
    }

    fn connected(&mut self, id: ConnId, ch: SeatChannel, guard: G) {
        eprintln!("lobby: conn {} connected ({} online)", id.0, self.channels.len() + 1);
        let outcome = self.mgr.register(id);
        self.channels.insert(id, (ch, guard));
        self.apply(outcome);
    }

    /// Drop a connection (which frees its slot) and tidy its lobby.
    fn drop_conn(&mut self, id: ConnId, why: &str) {
        self.channels.remove(&id);
        eprintln!("lobby: conn {} {why} ({} online)", id.0, self.channels.len());
        let outcome = self.mgr.disconnect(id);
        self.apply(outcome);
    }

    fn tell(&self, id: ConnId, msg: ServerMsg) {
        if let Some((ch, _)) = self.channels.get(&id) {
            let _ = ch.tx.send(msg);
        }
    }

    /// Handle one pending command from `id`; whether there may be more.
    fn serve_one(&mut self, id: ConnId) -> bool {
        let Some((ch, _)) = self.channels.get(&id) else { return false };
        let msg = match ch.rx.try_recv() {
            Ok(msg) => msg,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.drop_conn(id, "disconnected");
                return false;
            }
        };
        if !self.mgr.note_command(id, Instant::now()) {
            self.drop_conn(id, "dropped for command flooding");
            return false;
        }
        // `Resume` and the spectating commands need the running matches, which
        // the manager doesn't know.
        match msg {
            ClientMsg::Resume { token } => self.resume(id, &token),
            ClientMsg::ListSpectatable => {
                let matches = self.running.values().filter(|r| !r.private).map(|r| r.info.clone()).collect();
                self.tell(id, ServerMsg::SpectatableList { matches });
            }
            ClientMsg::SpectateMatch { match_id } => self.spectate(id, match_id),
            msg => {
                let outcome = self.mgr.handle(id, msg);
                self.apply(outcome);
            }
        }
        true
    }

    /// Route a reconnecting connection back into its match using a resume
    /// token: its channel goes to the match, and its slot guard replaces the
    /// one its last connection held.
    fn resume(&mut self, id: ConnId, token: &str) {
        let Some(target) = self.registry.get(token) else {
            self.tell(id, ServerMsg::LobbyError { message: "that match is over".into() });
            return;
        };
        let (match_id, seat, reattach_tx) = (target.match_id, target.seat, target.reattach_tx.clone());
        let Some((ch, guard)) = self.channels.remove(&id) else { return };
        match reattach_tx.send((seat, ch)) {
            Ok(()) => {
                eprintln!("lobby: conn {} resumed into seat {seat}", id.0);
                self.forget(id);
                if let Some(slot) = self.running.get_mut(&match_id).and_then(|r| r.seat_guards.get_mut(seat)) {
                    *slot = Some(guard);
                }
            }
            // The match ended between issuing the token and this resume.
            Err(mpsc::SendError((_, ch))) => {
                self.registry.remove(token);
                let _ = ch.tx.send(ServerMsg::LobbyError { message: "that match is over".into() });
                self.channels.insert(id, (ch, guard));
            }
        }
    }

    /// Route a connection into a running match as a read-only spectator. Its
    /// slot guard is parked with the match, so the connection cap stays held
    /// for the watch.
    fn spectate(&mut self, id: ConnId, match_id: u64) {
        let Some(entry) = self.running.get_mut(&match_id).filter(|r| !r.private) else {
            self.tell(id, ServerMsg::LobbyError { message: "match no longer exists".into() });
            return;
        };
        let Some((ch, guard)) = self.channels.remove(&id) else { return };
        match entry.spectate_tx.send(ch) {
            Ok(()) => {
                eprintln!("lobby: conn {} spectating match {match_id}", id.0);
                entry.spectator_guards.push(guard);
                self.forget(id);
            }
            // The match ended between listing and this spectate request.
            Err(mpsc::SendError(ch)) => {
                self.running.remove(&match_id);
                let _ = ch.tx.send(ServerMsg::LobbyError { message: "match already ended".into() });
                self.channels.insert(id, (ch, guard));
            }
        }
    }

    /// `id` went into a match: the lobby is done with it.
    fn forget(&mut self, id: ConnId) {
        let outcome = self.mgr.disconnect(id);
        self.apply(outcome);
    }

    /// Deliver an outcome's messages and, if a lobby filled, start its match.
    fn apply(&mut self, outcome: LobbyOutcome) {
        for (id, msg) in outcome.sends {
            self.tell(id, msg);
        }
        if let Some(start) = outcome.start {
            self.start(start);
        }
    }

    /// Move a filled lobby's members (their channels and guards) out of the
    /// pool and start their match, each human seat issued a resume token
    /// first.
    fn start(&mut self, start: StartMatch) {
        // Abort the start if any human seat's channel vanished between fill and
        // spawn (their seat would just disconnect immediately otherwise).
        let all_present = start.seats.iter().all(|s| match s {
            SeatSpec::Human(id) => self.channels.contains_key(id),
            SeatSpec::Bot(_) | SeatSpec::RemoteBot { .. } => true,
        });
        if !all_present {
            return;
        }
        let n = start.seats.len();
        let runner_seat = |runner: ConnId| start.seats.iter().position(|s| matches!(s, SeatSpec::Human(c) if *c == runner));
        let mut occupants: Vec<SeatOccupant> = Vec::with_capacity(n);
        let mut seat_guards: Vec<Option<G>> = Vec::with_capacity(n);
        let mut tokens: Vec<(usize, String)> = Vec::new();
        let mut records: Vec<SeatRecord> = Vec::with_capacity(n);
        for (seat, spec) in start.seats.iter().enumerate() {
            let (kind, runner) = match spec {
                SeatSpec::Human(id) => {
                    let (ch, guard) = self.channels.remove(id).expect("checked all_present");
                    // It arrives ahead of the actor's YourSeat/MatchStarted.
                    let token = new_token();
                    let _ = ch.tx.send(ServerMsg::ResumeToken { token: token.clone() });
                    records.push(SeatRecord::Human { token: token.clone() });
                    tokens.push((seat, token));
                    occupants.push(SeatOccupant::Human(ch));
                    seat_guards.push(Some(guard));
                    continue;
                }
                SeatSpec::Bot(kind) => (*kind, None),
                SeatSpec::RemoteBot { kind, runner } => (*kind, runner_seat(*runner)),
            };
            records.push(SeatRecord::Bot { kind, runner });
            occupants.push(bot_occupant(kind, runner, n, start.format, start.bot_policy));
            seat_guards.push(None);
        }
        let journal = self.saves.as_ref().map(|dir| {
            dir.new_journal(TableRecord { format: start.format, settings: start.settings, seats: records })
        });
        let (reattach_tx, reattach_rx) = mpsc::channel();
        self.launch(Launch {
            format: start.format,
            settings: start.settings,
            state: start.state,
            occupants,
            seat_labels: start.seat_labels,
            tokens,
            seat_guards,
            reattach_tx,
            reattach_rx,
            journal,
            resumed: None,
        });
    }

    /// Pick up the matches a previous run of the server left in
    /// [`LobbyOptions::save_dir`]. Their players aren't here yet: each seat
    /// waits [`RESTART_GRACE`] for its token.
    fn restore_saved(&mut self) {
        let Some(Ok(files)) = self.saves.as_ref().map(|dir| std::fs::read_dir(&dir.path)) else { return };
        let mut paths: Vec<PathBuf> =
            files.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| is_journal(p)).collect();
        paths.sort();
        for path in paths {
            // The engine's stack: a replay resolves everything the match did.
            let at = path.clone();
            let restored = thread::Builder::new()
                .name("crab-restore".into())
                .stack_size(crate::server::ENGINE_STACK_BYTES)
                .spawn(move || game_record::restore(&at))
                .map_err(|e| e.to_string())
                .and_then(|t| t.join().unwrap_or_else(|_| Err("the replay panicked".into())));
            match restored {
                Ok(r) => self.launch_restored(path, r),
                Err(e) => {
                    eprintln!("lobby: can't pick up {}: {e}", path.display());
                    set_aside(&path);
                }
            }
        }
    }

    fn launch_restored(&mut self, path: PathBuf, r: game_record::Restored) {
        let n = r.table.seats.len();
        let mut tokens = Vec::new();
        let occupants = r
            .table
            .seats
            .iter()
            .enumerate()
            .map(|(seat, record)| match record {
                SeatRecord::Human { token } => {
                    tokens.push((seat, token.clone()));
                    SeatOccupant::Away
                }
                SeatRecord::Bot { kind, runner } => {
                    bot_occupant(*kind, *runner, n, r.table.format, self.options.bot_policy)
                }
            })
            .collect();
        let turn = r.state.turn_number;
        match &r.drifted {
            None => eprintln!("lobby: picked up {} at turn {turn}", path.display()),
            Some(e) => eprintln!("lobby: picked up {} at turn {turn}, short of its end: {e}", path.display()),
        }
        let note = match r.drifted {
            None => format!("The server restarted. The game goes on from turn {turn}."),
            Some(_) => format!("The server restarted as a new version, which could follow the game up to turn {turn}."),
        };
        let (reattach_tx, reattach_rx) = mpsc::channel();
        self.launch(Launch {
            format: r.table.format,
            settings: r.table.settings,
            state: r.state,
            occupants,
            seat_labels: r.players,
            tokens,
            seat_guards: (0..n).map(|_| None).collect(),
            reattach_tx,
            reattach_rx,
            journal: Some((path, r.journal)),
            resumed: Some(Resumed { note, ..r.resumed }),
        });
    }

    /// Register a match (its tokens, its spectating entry) and run it on a
    /// thread of its own.
    fn launch(&mut self, m: Launch<G>) {
        let match_id = self.next_match_id;
        self.next_match_id += 1;
        for (seat, token) in &m.tokens {
            let target = ResumeTarget { reattach_tx: m.reattach_tx.clone(), match_id, seat: *seat };
            self.registry.insert(token.clone(), target);
        }
        let (spectate_tx, spectate_rx) = mpsc::channel::<SeatChannel>();
        let (humans, seats) = (m.tokens.len(), m.occupants.len());
        self.running.insert(match_id, RunningMatch {
            spectate_tx,
            seat_guards: m.seat_guards,
            spectator_guards: Vec::new(),
            info: SpectatableInfo {
                match_id,
                format: m.format,
                seat_labels: m.seat_labels,
                turn: m.state.turn_number,
            },
            private: m.settings.private,
        });
        eprintln!("lobby: starting {} match ({humans} human, {} bot)", m.format.label(), seats - humans);

        let (path, journal) = m.journal.unzip();
        // Dropped however the match thread ends, or if it never starts.
        let journal_file = path.zip(self.saves.as_ref().map(|dir| Arc::clone(&dir.lock)));
        let finish = Finish { done_tx: self.done_tx.clone(), match_id, journal: journal_file };
        let options = MatchOptions {
            table: Some(m.settings),
            reattach_rx: Some(m.reattach_rx),
            spectate_rx: Some(spectate_rx),
            reconnect_grace: if m.resumed.is_some() { RESTART_GRACE } else { RECONNECT_GRACE },
            journal,
            resumed: m.resumed,
            ..MatchOptions::default()
        };
        let hook = Arc::clone(&self.options.on_match_end);
        let (format, state, occupants) = (m.format, m.state, m.occupants);
        // **The engine's stack, like every other thread in the tree that
        // resolves effects** — this one ran a whole match on the 2 MB default
        // until 2026-09-15, and a stack overflow is a `SIGSEGV` with no
        // message rather than a panic. See `server::ENGINE_STACK_BYTES`.
        let spawned = thread::Builder::new()
            .name("crab-match".into())
            .stack_size(crate::server::ENGINE_STACK_BYTES)
            .spawn(move || {
                let finish = finish;
                let started = Instant::now();
                let outcome = run_match_with(state, occupants, vec![], options);
                drop(finish);
                hook(format, started.elapsed(), outcome);
            });
        if spawned.is_err() {
            // Thread creation failed (fd or memory pressure).
            eprintln!("lobby: could not spawn match thread; dropping match {match_id}");
        }
    }
}

/// Reports a match over, and disposes of its journal, when dropped: also when
/// its thread panics, which would otherwise leave the driver holding its
/// tokens and guards for ever.
struct Finish {
    done_tx: mpsc::Sender<MatchDone>,
    match_id: u64,
    /// With the directory's lock: a match that outlives its server
    /// ([`LobbyOptions::stop`]) still owns its file.
    journal: Option<(PathBuf, Arc<std::fs::File>)>,
}

impl Drop for Finish {
    fn drop(&mut self) {
        if let Some((path, _)) = &self.journal {
            if thread::panicking() {
                // Its last action is worth a look, and picking it up again
                // would only panic again.
                set_aside(path);
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
        let _ = self.done_tx.send(MatchDone { match_id: self.match_id });
    }
}

/// A bot of `kind` in a seat of an `n`-seat match, run by the player in seat
/// `runner` or, for `None`, by the server.
fn bot_occupant(kind: BotKind, runner: Option<usize>, n: usize, format: LobbyFormat, policy: BotPolicy) -> SeatOccupant {
    let Some(runner_seat) = runner else {
        return SeatOccupant::Bot(build_bot(kind, n, format));
    };
    // When the runner can't answer the server plays the seat: as the same bot
    // if it runs bots, else the heuristic.
    let (fallback, flags) = if policy.server {
        (build_bot(kind, n, format), None)
    } else {
        let heuristic: Box<dyn super::Bot> = Box::new(super::HeuristicBot::new());
        (heuristic, Some(build_bot(kind, n, format)))
    };
    SeatOccupant::RemoteBot(super::RemoteBot::new(kind, format, runner_seat, fallback, flags))
}

const JOURNAL_PREFIX: &str = "match-";

/// [`LobbyOptions::save_dir`], locked for this server: another one starting on
/// the same directory would pick up matches that are still being played here.
struct SaveDir {
    path: PathBuf,
    lock: Arc<std::fs::File>,
}

impl SaveDir {
    fn open(dir: &Path) -> Option<Self> {
        let locked = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::File::create(dir.join("lock")))
            .and_then(|f| f.try_lock().map(|()| f).map_err(std::io::Error::from));
        match locked {
            Ok(f) => Some(Self { path: dir.to_owned(), lock: Arc::new(f) }),
            Err(e) => {
                eprintln!("lobby: matches won't survive a restart, can't use {}: {e}", dir.display());
                None
            }
        }
    }

    /// Where a new match keeps its record.
    fn new_journal(&self, table: TableRecord) -> (PathBuf, Journal) {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let path = self.path.join(format!("{JOURNAL_PREFIX}{ts}-{:016x}.jsonl", random_u64()));
        (path.clone(), Journal::new(path, table))
    }
}

fn is_journal(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(JOURNAL_PREFIX) && n.ends_with(".jsonl"))
}

/// Rename a journal nothing should pick up again, keeping it to look at.
fn set_aside(path: &Path) {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let _ = std::fs::rename(path, path.with_file_name(format!("broken-{name}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::seat_pair;
    use crate::server::ClientChannel;
    use std::time::Instant;

    fn drain<T>(rx: &mpsc::Receiver<T>) -> Vec<T> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn register_greets_with_empty_lobby_list() {
        let mut m = LobbyManager::new();
        let out = m.register(ConnId(1));
        assert_eq!(out.sends.len(), 1);
        assert!(matches!(
            &out.sends[0].1,
            ServerMsg::LobbyList { lobbies } if lobbies.is_empty()
        ));
    }

    #[test]
    fn lobby_chat_relays_to_members_only() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        m.register(ConnId(2));
        m.register(ConnId(3)); // a browser outside the lobby
        m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "chatty".into(),
            format: LobbyFormat::Modern,
            settings: TableSettings::default(),
        });
        let lobby_id = m.lobbies[0].id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let out = m.handle(ConnId(1), ClientMsg::Chat { text: "  gl\u{7} hf  ".into() });
        // Sanitized text relayed to both members, not the browser.
        let recipients: Vec<ConnId> = out.sends.iter().map(|(c, _)| *c).collect();
        assert!(recipients.contains(&ConnId(1)) && recipients.contains(&ConnId(2)));
        assert!(!recipients.contains(&ConnId(3)), "browsers outside the lobby hear nothing");
        assert!(out.sends.iter().all(|(_, msg)| matches!(
            msg,
            ServerMsg::Chat { seat: 0, text, .. } if text == "gl hf"
        )));
        // A browser not in any lobby is told why nothing was relayed.
        let out = m.handle(ConnId(3), ClientMsg::Chat { text: "hello?".into() });
        assert!(out.sends.iter().all(|(to, msg)| *to == ConnId(3)
            && matches!(msg, ServerMsg::LobbyError { .. })));
    }

    #[test]
    fn create_join_then_host_starts_a_two_seat_match() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        m.register(ConnId(2));

        // Seat 1 creates a Modern (2-seat) lobby.
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "alice's game".into(),
            format: LobbyFormat::Modern,
            settings: TableSettings::default(),
        });
        // Creator is told they joined as slot 0; not full yet, no match.
        assert!(out.start.is_none());
        let joined = out.sends.iter().find_map(|(c, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, your_slot } if *c == ConnId(1) => {
                Some((lobby.clone(), *your_slot))
            }
            _ => None,
        });
        let (info, slot) = joined.expect("creator gets LobbyJoined");
        assert_eq!(slot, 0);
        assert_eq!(info.capacity, 2);
        assert_eq!(info.players, 1);
        let lobby_id = info.id;

        // The other browser sees the new lobby in a pushed list.
        assert!(out.sends.iter().any(|(c, msg)| *c == ConnId(2)
            && matches!(msg, ServerMsg::LobbyList { lobbies } if lobbies.len() == 1)));

        // Seat 2 joins → lobby is full but does NOT auto-start.
        let out = m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        assert!(out.start.is_none(), "a full lobby waits for the host to start");
        // The host explicitly starts → the match begins with both members.
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        let start = out.start.expect("the host starting begins the match");
        assert_eq!(start.seats.len(), 2);
        assert!(matches!(start.seats[0], SeatSpec::Human(ConnId(1))));
        assert!(matches!(start.seats[1], SeatSpec::Human(ConnId(2))));
        assert_eq!(start.state.players.len(), 2);
        // The lobby is gone afterward, and both members left the browsing set.
        assert!(m.lobbies.is_empty());
        assert!(!m.conn_lobby.contains_key(&ConnId(1)));
        assert!(!m.conn_lobby.contains_key(&ConnId(2)));
    }

    #[test]
    fn full_lobby_does_not_auto_start_until_the_host_starts() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "vs bot".into(),
            format: LobbyFormat::Modern,
            settings: TableSettings::default(),
        });
        let info = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.clone()),
            _ => None,
        }).unwrap();
        assert_eq!((info.players, info.bots), (1, 0));

        // Adding a bot fills the 2-seat lobby but does NOT start it.
        let out = m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        assert!(out.start.is_none(), "filling the lobby must not auto-start it");
        assert_eq!(m.lobbies.len(), 1, "the lobby is still open, full, waiting");

        // The host starts → the (human + bot) match begins.
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        let start = out.start.expect("the host starting begins the match");
        assert_eq!(start.seats.len(), 2);
        assert!(matches!(start.seats[0], SeatSpec::Human(ConnId(1))));
        assert!(matches!(start.seats[1], SeatSpec::Bot(_)));
        assert!(m.lobbies.is_empty());
    }

    #[test]
    fn add_then_remove_bot_in_a_four_seat_lobby_tracks_counts() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "edh".into(),
            format: LobbyFormat::Commander, // 4 seats
            settings: TableSettings::default(),
        });
        let id = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.id),
            _ => None,
        }).unwrap();

        // Add two bots (1 human + 2 bots = 3/4, not yet full).
        let out = m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        assert!(out.start.is_none());
        let out = m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        assert!(out.start.is_none());
        let info = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.clone()),
            _ => None,
        }).unwrap();
        assert_eq!((info.players, info.bots), (1, 2));

        // Remove one bot → back to 1 human + 1 bot.
        let out = m.handle(ConnId(1), ClientMsg::RemoveBotFromLobby);
        let info = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.clone()),
            _ => None,
        }).unwrap();
        assert_eq!((info.players, info.bots), (1, 1));

        // Still has a human, so it survives; lobby remains open.
        let _ = id;
        assert_eq!(m.lobbies.len(), 1);
    }

    #[test]
    fn add_bot_while_browsing_errors() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let out = m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        assert!(out.sends.iter().any(|(_, msg)| matches!(msg, ServerMsg::LobbyError { .. })));
        assert!(out.start.is_none());
    }

    #[test]
    fn lobby_info_carries_host_and_member_names() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        m.register(ConnId(2));
        // Names announced via JoinMatch are captured when seated.
        m.handle(ConnId(1), ClientMsg::JoinMatch { name: "Alice".into() });
        m.handle(ConnId(2), ClientMsg::JoinMatch { name: "Bob".into() });

        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "g".into(),
            format: LobbyFormat::Commander, // 4 seats: won't fill on join
            settings: TableSettings::default(),
        });
        let info = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.clone()),
            _ => None,
        }).unwrap();
        assert_eq!(info.host_name, "Alice");
        assert_eq!(info.member_names, vec!["Alice".to_string()]);

        let lobby_id = info.id;
        let out = m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let info = out.sends.iter().find_map(|(c, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } if *c == ConnId(2) => Some(lobby.clone()),
            _ => None,
        }).unwrap();
        assert_eq!(info.host_name, "Alice", "host stays the creator");
        assert_eq!(info.member_names, vec!["Alice".to_string(), "Bob".to_string()]);
    }

    /// The started match carries the lobby's names: the HUD, log and chat
    /// read `Player::name`, which kept the deal's "Player N" before.
    #[test]
    fn a_started_match_names_its_seats_from_the_lobby() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        m.handle(ConnId(1), ClientMsg::JoinMatch { name: "Alice".into() });
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "edh".into(), format: LobbyFormat::Commander, settings: TableSettings::default() });
        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("host start");
        let names: Vec<&str> = start.state.players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names[0], "Alice");
        // Each bot is named for its deck ("Bot N: <deck>"), and the dealt
        // commanders are that deck's — the field is power-balanced and
        // random now, so the name is checked against what was dealt.
        for (seat, bot) in [(1, 1), (2, 2), (3, 3)] {
            let prefix = format!("Bot {bot}: ");
            let deck_name = names[seat].strip_prefix(prefix.as_str()).expect("a bot names its deck");
            let deck = crate::pod::target_decks().into_iter().find(|d| d.name == deck_name).expect("a stock deck");
            let dealt: Vec<&str> = start.state.players[seat].command.iter().map(|c| c.definition.name).collect();
            let named: Vec<&str> = deck.commanders.iter().map(|f| f().name).collect();
            assert_eq!(dealt, named, "seat {seat}");
        }
        assert_eq!(start.seat_labels, names);
    }

    #[test]
    fn join_missing_or_full_lobby_errors() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let out = m.handle(ConnId(1), ClientMsg::JoinLobby { lobby_id: 999 });
        assert!(out.sends.iter().any(|(_, msg)| matches!(msg, ServerMsg::LobbyError { .. })));
        assert!(out.start.is_none());
    }

    #[test]
    fn leaving_an_empty_lobby_removes_it() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "solo".into(),
            format: LobbyFormat::Modern,
            settings: TableSettings::default(),
        });
        let id = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.id),
            _ => None,
        }).unwrap();
        assert_eq!(m.lobbies.len(), 1);
        m.handle(ConnId(1), ClientMsg::LeaveLobby);
        assert!(m.lobbies.is_empty(), "empty lobby is cleaned up on leave");
        // Joining the now-gone lobby errors.
        let out = m.handle(ConnId(1), ClientMsg::JoinLobby { lobby_id: id });
        assert!(out.sends.iter().any(|(_, msg)| matches!(msg, ServerMsg::LobbyError { .. })));
    }

    #[test]
    fn disconnect_in_a_waiting_lobby_notifies_the_remaining_member() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        m.register(ConnId(2));
        // 4-seat Commander lobby so two members can wait without it filling.
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "edh".into(),
            format: LobbyFormat::Commander,
            settings: TableSettings::default(),
        });
        let id = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.id),
            _ => None,
        }).unwrap();
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: id });

        // Seat 1 (the host) drops; seat 2 is told the roster shrank AND that
        // it is now seat 0 (the new host).
        let out = m.disconnect(ConnId(1));
        let updated = out.sends.iter().find_map(|(c, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, your_slot } if *c == ConnId(2) => {
                Some((lobby.players, *your_slot))
            }
            _ => None,
        });
        assert_eq!(updated, Some((1, 0)), "remaining member becomes the host at slot 0");
    }

    /// A decklist text for a stock pod deck, in the `Commander` / `Deck`
    /// export shape.
    fn pod_decklist(deck: &crate::pod::PodDeck) -> String {
        let line = |f: &crate::cube::CardFactory| format!("1 {}", f().name);
        let mut text = String::from("Commander\n");
        text.extend(deck.commanders.iter().map(|f| line(f) + "\n"));
        text.push_str("\nDeck\n");
        text.extend(deck.main.iter().map(|f| line(f) + "\n"));
        text
    }

    fn lobby_error(out: &LobbyOutcome) -> Option<String> {
        out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyError { message } => Some(message.clone()),
            _ => None,
        })
    }

    #[test]
    fn commander_lobby_seats_a_submitted_deck_and_rejects_a_bad_one() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "edh".into(), format: LobbyFormat::Commander, settings: TableSettings::default() });

        // An illegal list is refused with the reason, and the seat stays stock.
        let bad = m.handle(ConnId(1), ClientMsg::SetLobbyDeck { decklist: "Commander\n1 Grizzly Bears\n".into() });
        assert!(lobby_error(&bad).is_some(), "a non-legendary commander is rejected");
        let unknown = m.handle(ConnId(1), ClientMsg::SetLobbyDeck { decklist: "1 Not A Real Card\n".into() });
        assert!(lobby_error(&unknown).unwrap().contains("not in the catalog"));

        // A legal list is accepted and shown to the lobby by commander.
        let krark = crate::pod::target_decks()[4];
        let ok = m.handle(ConnId(1), ClientMsg::SetLobbyDeck { decklist: pod_decklist(&krark) });
        assert_eq!(lobby_error(&ok), None);
        let info = ok.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.clone()),
            _ => None,
        }).expect("members are re-notified");
        let label = info.member_decks[0].clone().expect("seat 0 shows its deck");
        assert!(label.contains(" + "), "a partner pair names both: {label}");

        // The match deals it: seat 0's command zone holds the submitted pair.
        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("host start");
        let names: Vec<&str> = start.state.players[0].command.iter().map(|c| c.definition.name).collect();
        let want: Vec<&str> = krark.commanders.iter().map(|f| f().name).collect();
        assert_eq!(names, want);
        assert_eq!(start.state.players.len(), 4);
        assert!(start.state.players.iter().all(|p| p.life == 40 && p.library.len() >= 97));
    }

    /// The lobby as `conn` was last told it.
    fn info_for(out: &LobbyOutcome, conn: ConnId) -> LobbyInfo {
        out.sends
            .iter()
            .rev()
            .find_map(|(c, msg)| match msg {
                ServerMsg::LobbyJoined { lobby, .. } if *c == conn => Some(lobby.clone()),
                _ => None,
            })
            .expect("the member is re-notified")
    }

    /// A member may run a server bot or their own; the host any. A leaver's
    /// bots go back to the server, and a started match carries who runs
    /// which.
    #[test]
    fn bot_seats_run_where_their_members_put_them() {
        let mut m = LobbyManager::new();
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "edh".into(), format: LobbyFormat::Commander, settings: TableSettings::default() });
        m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        let joined = m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: 0 });
        let info = info_for(&joined, ConnId(2));
        assert!(info.server_bots && info.volunteer_bots);
        assert_eq!(info.bot_seats.iter().map(|b| (b.slot, b.runner)).collect::<Vec<_>>(), [(1, None), (2, None)]);

        // Member 2 (seat 3) runs seat 1 as the heuristic; the host keeps seat 2.
        let out = m.handle(ConnId(2), ClientMsg::ConfigureBot { slot: 1, kind: BotKind::Heuristic, run_here: true });
        let bot = info_for(&out, ConnId(1)).bot_seats[0].clone();
        assert_eq!((bot.kind, bot.runner, bot.runner_name.as_deref()), (BotKind::Heuristic, Some(3), Some("Player")));
        m.handle(ConnId(1), ClientMsg::ConfigureBot { slot: 2, kind: BotKind::Search, run_here: true });
        let theirs = m.handle(ConnId(2), ClientMsg::ConfigureBot { slot: 2, kind: BotKind::Standard, run_here: true });
        assert_eq!(lobby_error(&theirs).as_deref(), Some("another player runs that bot"));
        let human = m.handle(ConnId(2), ClientMsg::ConfigureBot { slot: 0, kind: BotKind::Standard, run_here: true });
        assert_eq!(lobby_error(&human).as_deref(), Some("that seat is not a bot"));

        // Member 2 leaves: seat 1 is the server's again.
        let left = m.handle(ConnId(2), ClientMsg::LeaveLobby);
        let seats = info_for(&left, ConnId(1)).bot_seats;
        assert_eq!(seats.iter().map(|b| (b.kind, b.runner)).collect::<Vec<_>>(), [(BotKind::Heuristic, None), (BotKind::Search, Some(0))]);

        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("host start");
        let specs: Vec<String> = start
            .seats
            .iter()
            .map(|s| match s {
                SeatSpec::Human(c) => format!("human {}", c.0),
                SeatSpec::Bot(kind) => format!("server {}", kind.label()),
                SeatSpec::RemoteBot { kind, runner } => format!("{} on {}", kind.label(), runner.0),
            })
            .collect();
        assert_eq!(specs, ["human 1", "server Heuristic", "Search on 1", "server Standard"]);
    }

    /// `CRAB_SERVER_BOTS=0`: every bot seat runs on a player's client — the
    /// host's when added or filled, and nobody can hand one to the server.
    /// With volunteering off too, there are no bot seats.
    #[test]
    fn a_server_without_bots_puts_them_on_the_host() {
        let mut m = LobbyManager::new();
        m.bot_policy = BotPolicy { server: false, volunteers: true };
        m.register(ConnId(1));
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "edh".into(), format: LobbyFormat::Commander, settings: TableSettings::default() });
        let out = m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        assert_eq!(info_for(&out, ConnId(1)).bot_seats[0].runner, Some(0));
        let out = m.handle(ConnId(1), ClientMsg::ConfigureBot { slot: 1, kind: BotKind::Heuristic, run_here: false });
        assert_eq!(info_for(&out, ConnId(1)).bot_seats[0].runner, Some(0), "stays with the host");
        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("host start");
        assert!(start.seats[1..].iter().all(|s| matches!(s, SeatSpec::RemoteBot { runner: ConnId(1), .. })));

        let mut m = LobbyManager::new();
        m.bot_policy = BotPolicy { server: false, volunteers: false };
        m.register(ConnId(1));
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "duel".into(), format: LobbyFormat::Modern, settings: TableSettings::default() });
        assert!(lobby_error(&m.handle(ConnId(1), ClientMsg::AddBotToLobby)).is_some());
        let start = m.handle(ConnId(1), ClientMsg::StartLobby);
        assert!(start.start.is_none() && lobby_error(&start).is_some());
    }

    #[test]
    fn only_a_commander_lobby_takes_a_submitted_deck() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let out = m.handle(ConnId(1), ClientMsg::SetLobbyDeck { decklist: "1 Island".into() });
        assert_eq!(lobby_error(&out).as_deref(), Some("not in a lobby"));
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "m".into(), format: LobbyFormat::Modern, settings: TableSettings::default() });
        let out = m.handle(ConnId(1), ClientMsg::SetLobbyDeck { decklist: "1 Island".into() });
        assert!(lobby_error(&out).unwrap().contains("Commander"));
    }

    #[test]
    fn host_start_fills_empty_seats_with_bots() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "edh".into(),
            format: LobbyFormat::Commander, // 4 seats
            settings: TableSettings::default(),
        });
        let id = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.id),
            _ => None,
        }).unwrap();

        // Host starts now → the other 3 seats fill with bots and the match
        // begins (1 human + 3 bots).
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        let start = out.start.expect("host start fills + starts");
        assert_eq!(start.seats.len(), 4);
        assert!(matches!(start.seats[0], SeatSpec::Human(ConnId(1))));
        assert!(start.seats[1..].iter().all(|s| matches!(s, SeatSpec::Bot(_))));
        let _ = id;
    }

    #[test]
    fn only_host_may_add_bots_or_start() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        m.register(ConnId(2));
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "edh".into(),
            format: LobbyFormat::Commander,
            settings: TableSettings::default(),
        });
        let id = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.id),
            _ => None,
        }).unwrap();
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: id });

        // Non-host seat 2 can't add bots or start.
        for cmd in [ClientMsg::AddBotToLobby, ClientMsg::RemoveBotFromLobby, ClientMsg::StartLobby] {
            let out = m.handle(ConnId(2), cmd);
            assert!(out.start.is_none());
            assert!(
                out.sends.iter().any(|(c, msg)|
                    *c == ConnId(2) && matches!(msg, ServerMsg::LobbyError { .. })),
                "non-host action must be refused",
            );
        }
        // Host (seat 1) can add a bot.
        let out = m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        assert!(out.sends.iter().any(|(_, msg)|
            matches!(msg, ServerMsg::LobbyJoined { lobby, .. } if lobby.bots == 1)));
    }

    /// End-to-end through the threaded driver: two in-process clients connect,
    /// create + join a Modern lobby, and the driver starts the match — both
    /// clients receive the opening `YourSeat` / `MatchStarted` handshake.
    #[test]
    fn serve_lobbies_drives_create_join_to_match_start() {
        let (new_tx, new_rx) = mpsc::channel();
        let driver = thread::spawn(move || serve_lobbies(new_rx, Arc::new(|_, _, _| {})));

        // Two connections, each a (server SeatChannel, client ClientChannel).
        let (s1, c1) = seat_pair();
        let (s2, c2) = seat_pair();
        new_tx.send((ConnId(1), s1, ())).unwrap();
        new_tx.send((ConnId(2), s2, ())).unwrap();

        // Each gets an initial LobbyList from `register`.
        let id = await_lobby_then_create(&c1);
        // Client 1 created a Modern lobby — wait for its id via LobbyJoined.
        let lobby_id = id;

        // Client 2 joins; the lobby is now full but waits for the host.
        c2.tx.send(ClientMsg::JoinLobby { lobby_id }).unwrap();
        // Once the host sees the joiner, it starts the match.
        await_player_count(&c1, 2);
        c1.tx.send(ClientMsg::StartLobby).unwrap();

        assert!(
            recv_match_started(&c1),
            "creator should enter the match",
        );
        assert!(
            recv_match_started(&c2),
            "joiner should enter the match",
        );

        // Dropping the clients ends the match + lets the driver wind down.
        drop(c1);
        drop(c2);
        drop(new_tx);
        let _ = driver.join();
    }

    /// Drain `c` until it observes a `LobbyJoined` showing at least `players`
    /// human seats.
    fn await_player_count(c: &ClientChannel, players: usize) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            for m in drain(&c.rx) {
                if let ServerMsg::LobbyJoined { lobby, .. } = m
                    && lobby.players >= players
                {
                    return;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("never observed {players} players in the lobby");
    }

    /// Send `CreateLobby` once the first `LobbyList` arrives, then return the
    /// created lobby's id from the `LobbyJoined` reply.
    fn await_lobby_then_create(c: &ClientChannel) -> u64 {
        let deadline = Instant::now() + Duration::from_secs(2);
        // Wait for the initial list.
        while Instant::now() < deadline {
            if drain(&c.rx).iter().any(|m| matches!(m, ServerMsg::LobbyList { .. })) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        c.tx.send(ClientMsg::CreateLobby {
            name: "auto".into(),
            format: LobbyFormat::Modern,
            settings: TableSettings::default(),
        }).unwrap();
        while Instant::now() < deadline {
            for m in drain(&c.rx) {
                if let ServerMsg::LobbyJoined { lobby, .. } = m {
                    return lobby.id;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("never received LobbyJoined for the created lobby");
    }

    fn recv_match_started(c: &ClientChannel) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            for m in drain(&c.rx) {
                if matches!(m, ServerMsg::MatchStarted) {
                    return true;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// End-to-end reconnect through the driver: a host creates a Modern lobby,
    /// fills it with a bot to start a (human + bot) match, drops its
    /// connection, then a fresh connection presents the resume token and is
    /// routed back into the match (receiving the replayed handshake).
    #[test]
    fn reconnect_via_resume_token_rejoins_a_lobby_match() {
        let (new_tx, new_rx) = mpsc::channel();
        let driver = thread::spawn(move || serve_lobbies(new_rx, Arc::new(|_, _, _| {})));

        let (s1, c1) = seat_pair();
        new_tx.send((ConnId(1), s1, ())).unwrap();

        // Create a Modern (2-seat) lobby, add a bot, then start the match.
        let _ = await_lobby_then_create(&c1);
        c1.tx.send(ClientMsg::AddBotToLobby).unwrap();
        c1.tx.send(ClientMsg::StartLobby).unwrap();

        // Collect the resume token and confirm we entered the match (without
        // discarding either — they arrive in the same burst).
        let mut token = None;
        let mut started = false;
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && !(token.is_some() && started) {
            for m in drain(&c1.rx) {
                match m {
                    ServerMsg::ResumeToken { token: t } => token = Some(t),
                    ServerMsg::MatchStarted => started = true,
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        let token = token.expect("a resume token is issued at match start");
        assert!(started, "creator enters the match");

        // The human drops out of the live match (the seat enters the grace
        // window — the match keeps running).
        drop(c1);
        thread::sleep(Duration::from_millis(100));

        // A fresh connection resumes with the token and is routed back in.
        let (s2, c2) = seat_pair();
        new_tx.send((ConnId(2), s2, ())).unwrap();
        thread::sleep(Duration::from_millis(100)); // let the driver register it
        c2.tx.send(ClientMsg::Resume { token }).unwrap();

        assert!(
            recv_match_started(&c2),
            "the reconnecting client re-enters the match",
        );

        drop(c2);
        drop(new_tx);
        let _ = driver.join();
    }

    /// An unknown / expired resume token is rejected with a LobbyError, and the
    /// connection stays browsing.
    #[test]
    fn resume_with_unknown_token_errors() {
        let (new_tx, new_rx) = mpsc::channel();
        let driver = thread::spawn(move || serve_lobbies(new_rx, Arc::new(|_, _, _| {})));

        let (s1, c1) = seat_pair();
        new_tx.send((ConnId(1), s1, ())).unwrap();
        c1.tx.send(ClientMsg::Resume { token: "bogus".into() }).unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut errored = false;
        while Instant::now() < deadline && !errored {
            for m in drain(&c1.rx) {
                if matches!(m, ServerMsg::LobbyError { .. }) {
                    errored = true;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(errored, "an unknown resume token is rejected");

        drop(c1);
        drop(new_tx);
        let _ = driver.join();
    }

    // ── Spectating (ListSpectatable / SpectateMatch) ─────────────────────────

    /// Poll `ListSpectatable` until at least one running match is advertised,
    /// returning the first match's id (and asserting the listing metadata).
    fn await_spectatable(c: &ClientChannel) -> u64 {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            c.tx.send(ClientMsg::ListSpectatable).unwrap();
            thread::sleep(Duration::from_millis(20));
            for m in drain(&c.rx) {
                if let ServerMsg::SpectatableList { matches } = m
                    && let Some(first) = matches.first()
                {
                    assert!(
                        !first.seat_labels.is_empty(),
                        "a listed match advertises its seat labels",
                    );
                    return first.match_id;
                }
            }
        }
        panic!("never observed a spectatable match");
    }

    /// End-to-end: a host starts a Modern match vs a bot; a second connection
    /// lists the running matches and attaches as a read-only spectator,
    /// receiving the spectator handshake (sentinel seat + a spectator view).
    #[test]
    fn spectate_a_running_lobby_match() {
        let (new_tx, new_rx) = mpsc::channel();
        let driver = thread::spawn(move || serve_lobbies(new_rx, Arc::new(|_, _, _| {})));

        // conn 1 hosts a (human + bot) Modern match.
        let (s1, c1) = seat_pair();
        new_tx.send((ConnId(1), s1, ())).unwrap();
        let _ = await_lobby_then_create(&c1);
        c1.tx.send(ClientMsg::AddBotToLobby).unwrap();
        c1.tx.send(ClientMsg::StartLobby).unwrap();
        assert!(recv_match_started(&c1), "host enters the match");

        // conn 2 connects, discovers the running match, and spectates it.
        let (s2, c2) = seat_pair();
        new_tx.send((ConnId(2), s2, ())).unwrap();
        let match_id = await_spectatable(&c2);
        c2.tx.send(ClientMsg::SpectateMatch { match_id }).unwrap();

        // The spectator gets the sentinel seat and a spectator-safe view.
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut saw_view = false;
        while Instant::now() < deadline && !saw_view {
            for m in drain(&c2.rx) {
                if let ServerMsg::View(v) = m
                    && v.your_seat == crate::net::SPECTATOR_SEAT
                {
                    saw_view = true;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(saw_view, "spectator receives a spectator-seat view");

        drop(c1);
        drop(c2);
        drop(new_tx);
        let _ = driver.join();
    }

    /// Spectating an unknown match id is rejected with a LobbyError, and the
    /// connection stays browsing.
    #[test]
    fn spectate_unknown_match_errors() {
        let (new_tx, new_rx) = mpsc::channel();
        let driver = thread::spawn(move || serve_lobbies(new_rx, Arc::new(|_, _, _| {})));

        let (s1, c1) = seat_pair();
        new_tx.send((ConnId(1), s1, ())).unwrap();
        c1.tx.send(ClientMsg::SpectateMatch { match_id: 999 }).unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut errored = false;
        while Instant::now() < deadline && !errored {
            for m in drain(&c1.rx) {
                if matches!(m, ServerMsg::LobbyError { .. }) {
                    errored = true;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(errored, "spectating an unknown match id is rejected");

        drop(c1);
        drop(new_tx);
        let _ = driver.join();
    }
}

#[cfg(test)]
mod flood_tests {
    use super::*;

    /// The flood gate admits a normal command rate and trips past FLOOD_MAX
    /// commands inside the window; an idle stretch resets the budget.
    #[test]
    fn note_command_trips_on_flood_and_recovers() {
        let mut mgr = LobbyManager::new();
        let c = ConnId(7);
        let t0 = Instant::now();
        for _ in 0..FLOOD_MAX {
            assert!(mgr.note_command(c, t0), "within budget");
        }
        assert!(!mgr.note_command(c, t0), "41st command in the window trips");
        // After the window slides past, the budget refills.
        let later = t0 + FLOOD_WINDOW + Duration::from_millis(1);
        assert!(mgr.note_command(c, later), "budget resets after the window");
        // Disconnect clears the bookkeeping.
        mgr.disconnect(c);
        assert!(!mgr.conn_cmd_times.contains_key(&c));
    }

    /// A connection that leaves for a match never calls `disconnect` here, so
    /// `maybe_start` has to forget its flood window itself.
    #[test]
    fn starting_a_match_forgets_the_flood_window() {
        let mut mgr = LobbyManager::new();
        let host = ConnId(1);
        mgr.register(host);
        mgr.note_command(host, Instant::now());
        mgr.handle(
            host,
            ClientMsg::CreateLobby { name: "m".into(), format: LobbyFormat::Modern, settings: TableSettings::default() },
        );
        mgr.handle(host, ClientMsg::AddBotToLobby);
        mgr.handle(host, ClientMsg::StartLobby);
        assert!(mgr.lobbies.is_empty(), "the match started");
        assert!(!mgr.conn_cmd_times.contains_key(&host), "flood window released");
    }

    /// Chatting while not seated in a lobby reports the error rather than
    /// silently dropping the message.
    #[test]
    fn chat_outside_a_lobby_errors() {
        let mut mgr = LobbyManager::new();
        let c = ConnId(3);
        mgr.register(c);
        let out = mgr.handle(c, ClientMsg::Chat { text: "hello".into() });
        assert!(out.sends.iter().any(|(to, msg)| *to == c
            && matches!(msg, ServerMsg::LobbyError { .. })));
    }

    /// Player-supplied names ride the lobby list to every browsing connection,
    /// so control characters are dropped and whitespace runs collapse.
    #[test]
    fn display_and_lobby_names_are_sanitized() {
        let mut mgr = LobbyManager::new();
        let c = ConnId(7);
        mgr.register(c);
        mgr.handle(c, ClientMsg::JoinMatch { name: "  ali\nce\t \r Q  ".into() });
        assert_eq!(mgr.name_of(c), "alice Q");
        mgr.handle(
            c,
            ClientMsg::CreateLobby {
                name: "\u{7}\n\t".into(),
                format: LobbyFormat::Modern,
                settings: TableSettings::default(),
            },
        );
        let lobby = mgr.lobbies.first().expect("lobby created");
        assert!(lobby.name.starts_with("Lobby "), "unprintable name fell back: {}", lobby.name);
        assert_eq!(lobby.member_names(), vec!["alice Q".to_string()]);
    }

    /// A name longer than the cap is truncated rather than rejected.
    #[test]
    fn long_names_are_truncated_not_dropped() {
        let mut mgr = LobbyManager::new();
        let c = ConnId(8);
        mgr.register(c);
        mgr.handle(c, ClientMsg::JoinMatch { name: "x".repeat(200) });
        assert_eq!(mgr.name_of(c).chars().count(), 24);
    }

    // ── Table settings and codes ────────────────────────────────────────

    fn joined(out: &LobbyOutcome, conn: ConnId) -> Option<LobbyInfo> {
        out.sends.iter().find_map(|(c, m)| match m {
            ServerMsg::LobbyJoined { lobby, .. } | ServerMsg::LobbyUpdated { lobby, .. } if *c == conn => {
                Some(lobby.clone())
            }
            _ => None,
        })
    }

    fn listed(m: &LobbyManager) -> Vec<u64> {
        match m.lobby_list_msg() {
            ServerMsg::LobbyList { lobbies } => lobbies.iter().map(|l| l.id).collect(),
            other => panic!("{other:?}"),
        }
    }

    fn refused(out: &LobbyOutcome) -> bool {
        matches!(&out.sends[..], [(_, ServerMsg::LobbyError { .. })])
    }

    /// The host decides about cheats and privacy, before or after making the
    /// lobby; everyone in it sees the choice, and nobody else can make it.
    #[test]
    fn only_the_host_configures_the_table() {
        let mut m = LobbyManager::new();
        for c in 1..=3 {
            m.register(ConnId(c));
        }
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "table".into(),
            format: LobbyFormat::Commander,
            settings: TableSettings::default(),
        });
        let made = joined(&out, ConnId(1)).expect("joined");
        assert!(!made.settings.allow_cheats, "off unless asked for");
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: made.id });

        let cheats = TableSettings { allow_cheats: true, private: false };
        assert!(refused(&m.handle(ConnId(2), ClientMsg::ConfigureLobby { settings: cheats })), "a guest");
        assert!(refused(&m.handle(ConnId(3), ClientMsg::ConfigureLobby { settings: cheats })), "an outsider");
        assert!(!m.lobbies[0].settings.allow_cheats);

        let out = m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: cheats });
        for c in [1, 2] {
            assert!(joined(&out, ConnId(c)).expect("told").settings.allow_cheats, "conn {c}");
        }
    }

    /// A private lobby is out of the list and out of reach by its id; its
    /// code gets in, however it is typed.
    #[test]
    fn a_private_lobby_is_joined_by_its_code_only() {
        let mut m = LobbyManager::new();
        for c in 1..=3 {
            m.register(ConnId(c));
        }
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby {
            name: "secret".into(),
            format: LobbyFormat::Commander,
            settings: TableSettings { private: true, allow_cheats: false },
        });
        let info = joined(&out, ConnId(1)).expect("joined");
        assert!(listed(&m).is_empty());
        assert!(refused(&m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: info.id })));
        assert!(refused(&m.handle(ConnId(2), ClientMsg::JoinByCode { code: "22222".into() })));
        let typed = format!(" {}-{} ", &info.code[..2].to_lowercase(), &info.code[2..]);
        let out = m.handle(ConnId(2), ClientMsg::JoinByCode { code: typed });
        assert_eq!(joined(&out, ConnId(2)).expect("in").players, 2);

        // Opened to everyone, it is in the list like any other.
        m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: TableSettings::default() });
        assert_eq!(listed(&m), [info.id]);
    }

    // ── A served match, end to end ──────────────────────────────────────

    /// A lobby server on a thread, and clients in this process.
    struct Served {
        conns: mpsc::Sender<(ConnId, SeatChannel, ())>,
        stop: Arc<AtomicBool>,
        next: u64,
    }

    impl Drop for Served {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    impl Served {
        fn start(save_dir: Option<PathBuf>) -> Self {
            let (conns, new_conns) = mpsc::channel();
            let stop: Arc<AtomicBool> = Arc::default();
            let options = LobbyOptions { save_dir, stop: Arc::clone(&stop), ..LobbyOptions::default() };
            thread::spawn(move || serve_lobbies_with(new_conns, options));
            Self { conns, stop, next: 0 }
        }

        fn connect(&mut self) -> crate::server::ClientChannel {
            let (seat, client) = crate::server::seat_pair();
            self.conns.send((ConnId(self.next), seat, ())).unwrap();
            self.next += 1;
            client
        }

        /// A Modern lobby with two players in it, and their resume tokens.
        fn duel(&mut self, settings: TableSettings) -> [(crate::server::ClientChannel, String); 2] {
            let (a, b) = (self.connect(), self.connect());
            a.tx.send(ClientMsg::CreateLobby { name: "duel".into(), format: LobbyFormat::Modern, settings }).unwrap();
            let id = wait_for(&a, |m| match m {
                ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.id),
                _ => None,
            });
            b.tx.send(ClientMsg::JoinLobby { lobby_id: id }).unwrap();
            wait_for(&a, |m| matches!(&m, ServerMsg::LobbyJoined { lobby, .. } if lobby.players == 2).then_some(()));
            a.tx.send(ClientMsg::StartLobby).unwrap();
            [a, b].map(|c| {
                let token = wait_for(&c, |m| match m {
                    ServerMsg::ResumeToken { token } => Some(token),
                    _ => None,
                });
                (c, token)
            })
        }
    }

    /// The first message `pick` takes, within twenty seconds.
    fn wait_for<T>(c: &crate::server::ClientChannel, mut pick: impl FnMut(ServerMsg) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if let Some(t) = pick(c.rx.recv_timeout(left).expect("still connected, and in time")) {
                return t;
            }
        }
    }

    fn view(m: ServerMsg) -> Option<crate::net::ClientView> {
        match m {
            ServerMsg::View(v) => Some(*v),
            ServerMsg::Update { view, .. } => Some(*view),
            _ => None,
        }
    }

    fn cheat(delta: i32) -> ClientMsg {
        ClientMsg::Debug(crate::net::DebugAction::AdjustLife { delta })
    }

    /// The bug this setting exists for: any player at a networked table could
    /// open the debug console and give themselves life or cards. Off, the
    /// cheat is refused and nothing changes; on, it works and the table is
    /// told.
    #[test]
    fn cheats_work_only_where_the_host_allows_them() {
        let mut server = Served::start(None);
        for allow_cheats in [false, true] {
            let [(a, _), (b, _)] = server.duel(TableSettings { allow_cheats, private: false });
            for c in [&a, &b] {
                let rules = wait_for(c, |m| match m {
                    ServerMsg::Table { settings } => Some(settings),
                    _ => None,
                });
                assert_eq!(rules.allow_cheats, allow_cheats);
            }
            // The guest, so this is about the table and not about the host.
            b.tx.send(cheat(980)).unwrap();
            if allow_cheats {
                wait_for(&b, |m| view(m).filter(|v| v.players[1].life == 1000));
                let told = wait_for(&a, |m| match m {
                    ServerMsg::Notice { text } if text.contains("cheated") => Some(text),
                    _ => None,
                });
                assert!(told.ends_with("changed their life by +980"), "{told}");
            } else {
                let why = wait_for(&b, |m| match m {
                    ServerMsg::ActionError(why) => Some(why),
                    ServerMsg::View(v) => {
                        assert_eq!(v.players[1].life, 20);
                        None
                    }
                    _ => None,
                });
                assert_eq!(why, "cheats are off at this table");
            }
        }
    }

    /// The server dies in the middle of a match. The next one started on the
    /// same directory has it: the players come back with the tokens they
    /// hold, each to their own seat, with the board and hands they left.
    #[test]
    fn a_match_survives_its_server() {
        let root = std::env::temp_dir().join(format!("crab-restart-{}-{:x}", std::process::id(), random_u64()));
        let (before, after) = (root.join("before"), root.join("after"));
        let mut old = Served::start(Some(before.clone()));
        let settings = TableSettings { allow_cheats: true, private: false };
        let [(a, a_token), (b, b_token)] = old.duel(settings);
        // Off the opening position, by actions of both players: each keeps
        // when asked, then changes a life total.
        let mut kept = 0;
        while kept < 2 {
            for c in [&a, &b] {
                let asked = |v: &crate::net::ClientView| {
                    v.pending_decision.as_ref().is_some_and(|d| d.acting_player == v.your_seat)
                };
                if c.rx.try_iter().filter_map(view).last().is_some_and(|v| asked(&v)) {
                    let keep = crate::decision::DecisionAnswer::Keep;
                    c.tx.send(ClientMsg::SubmitAction(crate::game::GameAction::SubmitDecision(keep))).unwrap();
                    kept += 1;
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        a.tx.send(cheat(7)).unwrap();
        b.tx.send(cheat(-3)).unwrap();
        let lives = |v: &crate::net::ClientView| (v.players[0].life, v.players[1].life);
        let hand = |v: &crate::net::ClientView, seat: usize| {
            v.players[seat].hand.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>()
        };
        let [a_left, b_left] = [&a, &b].map(|c| wait_for(c, |m| view(m).filter(|v| lives(v) == (27, 17))));

        // As a crash leaves it: the file, and nobody to tidy up.
        std::fs::create_dir_all(&after).unwrap();
        let journals: Vec<PathBuf> = std::fs::read_dir(&before)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| is_journal(p))
            .collect();
        let [journal] = &journals[..] else { panic!("one match, one journal: {journals:?}") };
        let copy = after.join(journal.file_name().unwrap());
        std::fs::copy(journal, &copy).unwrap();

        let mut new = Served::start(Some(after.clone()));
        // Seat 1 first: the token says who you are, not the order.
        for (token, seat, left) in [(&b_token, 1, &b_left), (&a_token, 0, &a_left)] {
            let c = new.connect();
            c.tx.send(ClientMsg::Resume { token: token.clone() }).unwrap();
            assert_eq!(wait_for(&c, |m| if let ServerMsg::YourSeat(s) = m { Some(s) } else { None }), seat);
            let back = wait_for(&c, view);
            assert_eq!(lives(&back), (27, 17));
            assert_eq!(back.turn, left.turn);
            assert_eq!(hand(&back, seat), hand(left, seat), "the hand it had");
            wait_for(&c, |m| match m {
                ServerMsg::Notice { text } if text.starts_with("The server restarted") => Some(()),
                _ => None,
            });
            // And the match is live, under the table's rules.
            c.tx.send(cheat(1)).unwrap();
            wait_for(&c, |m| view(m).filter(|v| lives(v) != (27, 17)));
            c.tx.send(cheat(-1)).unwrap();
            wait_for(&c, |m| view(m).filter(|v| lives(v) == (27, 17)));
            std::mem::forget(c);
        }

        // Someone who never heard of the match gets nowhere.
        let c = new.connect();
        c.tx.send(ClientMsg::Resume { token: "0".repeat(32) }).unwrap();
        wait_for(&c, |m| matches!(m, ServerMsg::LobbyError { .. }).then_some(()));

        // The file goes with the match.
        let quit = new.connect();
        quit.tx.send(ClientMsg::Resume { token: a_token }).unwrap();
        wait_for(&quit, view);
        quit.tx.send(ClientMsg::SubmitAction(crate::game::GameAction::Concede)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while copy.exists() {
            assert!(Instant::now() < deadline, "a finished match leaves its journal");
            thread::sleep(Duration::from_millis(20));
        }
        drop((old, new));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Two servers on one directory: the second keeps its hands off the
    /// first's matches.
    #[test]
    fn a_save_directory_belongs_to_one_server() {
        let dir = std::env::temp_dir().join(format!("crab-savelock-{}-{:x}", std::process::id(), random_u64()));
        let first = SaveDir::open(&dir).expect("free");
        assert!(SaveDir::open(&dir).is_none(), "in use");
        // A match still running after its server stopped keeps it.
        let running = Arc::clone(&first.lock);
        drop(first);
        assert!(SaveDir::open(&dir).is_none(), "a match is still writing");
        drop(running);
        assert!(SaveDir::open(&dir).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
