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
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use crate::game::GameState;
use crate::net::{BotKind, ClientMsg, LobbyBotInfo, LobbyFormat, LobbyInfo, ServerMsg, SpectatableInfo};

use super::{
    run_match_reconnectable_spectatable, MatchOutcome, MctsBot, MctsConfig,
    SeatChannel, SeatOccupant,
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
        cfg = cfg.with_combat_fix().with_search_fixes().with_hold_arm().with_audit_fixes().with_review_fixes();
        cfg = cfg.with_extra_slots().with_play_fixes().with_small_margin().with_evidence_redeal();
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
    seat: usize,
}

/// A live match registered for spectating. `spectate_tx` injects a
/// `SeatChannel` into the match as a read-only spectator;
/// `spectator_guards` hold each spectator's connection-slot guard for the
/// match's lifetime (so the connection cap stays held while watching).
/// `info` is the listing advertised to browsers.
struct RunningMatch<G> {
    spectate_tx: mpsc::Sender<SeatChannel>,
    spectator_guards: Vec<G>,
    info: crate::net::SpectatableInfo,
}

/// Sent by a finished match thread back to the driver so it can prune the
/// match's resume tokens *and* drop its spectator registry entry (releasing any
/// held spectator guards).
struct MatchDone {
    match_id: u64,
    tokens: Vec<String>,
}

/// Generate an unguessable resume token. Two freshly-seeded `RandomState`s
/// (seeded from the OS RNG for HashMap DoS-resistance) yield 128 bits of
/// effectively-random hex — enough that another player can't guess a token
/// and hijack a seat on a LAN game.
fn new_token() -> String {
    use std::hash::BuildHasher;
    let a = std::collections::hash_map::RandomState::new().hash_one(0u8);
    let b = std::collections::hash_map::RandomState::new().hash_one(0u8);
    format!("{a:016x}{b:016x}")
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
            ClientMsg::CreateLobby { name, format } => self.create(conn, name, format),
            ClientMsg::JoinLobby { lobby_id } => self.join(conn, lobby_id),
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
            ClientMsg::Resume { .. }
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

    fn create(&mut self, conn: ConnId, name: String, format: LobbyFormat) -> LobbyOutcome {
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

    fn join(&mut self, conn: ConnId, lobby_id: u64) -> LobbyOutcome {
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
        let format = lobby.format;
        let mut state = lobby.take_state();
        // The dealt state names its seats "Player N" (`demo::deal_pod`); the
        // HUD, the log and chat read these, so the lobby's names go in.
        for (p, name) in state.players.iter_mut().zip(&seat_labels) {
            p.name = name.clone();
        }
        out.start = Some(StartMatch { format, state, seats, seat_labels, bot_policy: self.bot_policy });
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
            lobbies: self.lobbies.iter().map(|l| l.info(self.bot_policy)).collect(),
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

/// Threaded lobby driver. Owns the connections' [`SeatChannel`]s, feeds their
/// inbound lobby commands to a [`LobbyManager`], delivers the outgoing
/// messages, and spawns a match thread when a lobby fills.
///
/// Each connection carries an opaque guard `G` (e.g. a connection-slot RAII
/// token) that lives exactly as long as the connection and travels with the
/// channel into the match thread, so a cap held at accept time stays held
/// for the match. Tests pass `()`.
///
/// `new_conns` streams freshly-accepted connections. The loop polls
/// non-blockingly and returns when `new_conns` closes and no connections
/// remain. `on_match_end` is invoked when a lobby-started match finishes —
/// pass `Arc::new(|_, _, _| {})` to ignore it.
///
/// A filled lobby's match is registered for spectating: a browsing
/// connection can `ListSpectatable` and `SpectateMatch { match_id }` to
/// attach read-only (holding its connection guard for the watch). The entry
/// is dropped when the match ends.
pub fn serve_lobbies<G: Send + 'static>(
    new_conns: mpsc::Receiver<(ConnId, SeatChannel, G)>,
    on_match_end: MatchEndHook,
) {
    let mut mgr = LobbyManager::new();
    mgr.bot_policy = BotPolicy::from_env();
    let mut channels: HashMap<ConnId, (SeatChannel, G)> = HashMap::default();
    // Live resume tokens → the running match's reattach channel + seat.
    let mut registry: HashMap<String, ResumeTarget> = HashMap::default();
    // Live matches available to spectate, keyed by match id.
    let mut running: HashMap<u64, RunningMatch<G>> = HashMap::default();
    let mut next_match_id: u64 = 0;
    // A finished match sends a `MatchDone` here so the driver can prune its
    // resume tokens (otherwise a stale token would only be cleared on a failed
    // resume) and drop its spectator registry entry.
    let (done_tx, done_rx) = mpsc::channel::<MatchDone>();
    let mut accepting = true;

    loop {
        // Prune tokens + spectator registry of matches that have ended.
        while let Ok(done) = done_rx.try_recv() {
            for t in done.tokens {
                registry.remove(&t);
            }
            running.remove(&done.match_id);
        }

        // Intake newly-accepted connections.
        loop {
            match new_conns.try_recv() {
                Ok((id, ch, guard)) => {
                    eprintln!("lobby: conn {} connected ({} online)", id.0, channels.len() + 1);
                    let outcome = mgr.register(id);
                    channels.insert(id, (ch, guard));
                    apply(
                        &mut channels,
                        outcome,
                        &on_match_end,
                        &mut registry,
                        &mut running,
                        &mut next_match_id,
                        &done_tx,
                    );
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    accepting = false;
                    break;
                }
            }
        }

        // Drain each connection's pending lobby commands.
        let ids: Vec<ConnId> = channels.keys().copied().collect();
        for id in ids {
            loop {
                let recv = channels.get(&id).map(|(c, _)| c.rx.try_recv());
                if matches!(recv, Some(Ok(_))) && !mgr.note_command(id, Instant::now()) {
                    // Flooding the lobby — drop the connection (frees its slot).
                    channels.remove(&id);
                    eprintln!(
                        "lobby: conn {} dropped for command flooding ({} online)",
                        id.0,
                        channels.len()
                    );
                    let outcome = mgr.disconnect(id);
                    apply(
                        &mut channels,
                        outcome,
                        &on_match_end,
                        &mut registry,
                        &mut running,
                        &mut next_match_id,
                        &done_tx,
                    );
                    break;
                }
                match recv {
                    Some(Ok(ClientMsg::Resume { token })) => {
                        // Driver-level: route this connection back into a match.
                        resume_into_match(&mut channels, &mut registry, id, &token);
                        if !channels.contains_key(&id) {
                            break; // moved into the match
                        }
                    }
                    Some(Ok(ClientMsg::ListSpectatable)) => {
                        // Driver-level: reply from the running-match registry.
                        if let Some((ch, _)) = channels.get(&id) {
                            let matches = running.values().map(|r| r.info.clone()).collect();
                            let _ = ch.tx.send(ServerMsg::SpectatableList { matches });
                        }
                    }
                    Some(Ok(ClientMsg::SpectateMatch { match_id })) => {
                        // Driver-level: move this connection into the match as a
                        // read-only spectator.
                        spectate_into_match(&mut channels, &mut running, id, match_id);
                        if !channels.contains_key(&id) {
                            break; // moved into the match
                        }
                    }
                    Some(Ok(msg)) => {
                        let outcome = mgr.handle(id, msg);
                        apply(
                            &mut channels,
                            outcome,
                            &on_match_end,
                            &mut registry,
                            &mut running,
                            &mut next_match_id,
                            &done_tx,
                        );
                        // `apply` may have moved this connection into a match.
                        if !channels.contains_key(&id) {
                            break;
                        }
                    }
                    Some(Err(mpsc::TryRecvError::Empty)) => break,
                    Some(Err(mpsc::TryRecvError::Disconnected)) | None => {
                        channels.remove(&id); // drops the guard → frees the slot
                        eprintln!("lobby: conn {} disconnected ({} online)", id.0, channels.len());
                        let outcome = mgr.disconnect(id);
                        apply(
                            &mut channels,
                            outcome,
                            &on_match_end,
                            &mut registry,
                            &mut running,
                            &mut next_match_id,
                            &done_tx,
                        );
                        break;
                    }
                }
            }
        }

        if !accepting && channels.is_empty() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Route a reconnecting connection back into its match using a resume token.
/// On success the connection's channel is handed to the match's reattach
/// channel (and removed from the browsing pool); its transient slot guard is
/// dropped, since the match already holds the original seat's guard for the
/// connection cap.
fn resume_into_match<G>(
    channels: &mut HashMap<ConnId, (SeatChannel, G)>,
    registry: &mut HashMap<String, ResumeTarget>,
    id: ConnId,
    token: &str,
) {
    let Some((seat, reattach_tx)) = registry
        .get(token)
        .map(|t| (t.seat, t.reattach_tx.clone()))
    else {
        if let Some((ch, _)) = channels.get(&id) {
            let _ = ch.tx.send(ServerMsg::LobbyError {
                message: "invalid or expired resume token".into(),
            });
        }
        return;
    };
    let Some((ch, _guard)) = channels.remove(&id) else { return };
    match reattach_tx.send((seat, ch)) {
        Ok(()) => eprintln!("lobby: conn {} resumed into seat {seat}", id.0),
        Err(mpsc::SendError((_, ch))) => {
            // The match ended between issuing the token and this resume.
            registry.remove(token);
            let _ = ch.tx.send(ServerMsg::LobbyError {
                message: "match already ended".into(),
            });
        }
    }
}

/// Route a connection into a running match as a read-only spectator. On
/// success the connection's channel is handed to the match's `spectate_tx`
/// (and removed from the browsing pool) and its slot guard is parked in the
/// match's registry entry, so the connection cap stays held for the watch
/// session and is released when the match ends.
fn spectate_into_match<G>(
    channels: &mut HashMap<ConnId, (SeatChannel, G)>,
    running: &mut HashMap<u64, RunningMatch<G>>,
    id: ConnId,
    match_id: u64,
) {
    let Some(entry) = running.get(&match_id) else {
        if let Some((ch, _)) = channels.get(&id) {
            let _ = ch.tx.send(ServerMsg::LobbyError {
                message: "match no longer exists".into(),
            });
        }
        return;
    };
    let spectate_tx = entry.spectate_tx.clone();
    let Some((ch, guard)) = channels.remove(&id) else { return };
    match spectate_tx.send(ch) {
        Ok(()) => {
            eprintln!("lobby: conn {} spectating match {match_id}", id.0);
            // Hold the spectator's slot guard for the match's lifetime.
            if let Some(entry) = running.get_mut(&match_id) {
                entry.spectator_guards.push(guard);
            }
        }
        Err(mpsc::SendError(ch)) => {
            // The match ended between listing and this spectate request.
            running.remove(&match_id);
            let _ = ch.tx.send(ServerMsg::LobbyError {
                message: "match already ended".into(),
            });
        }
    }
}

/// Deliver an outcome's messages and, if a lobby filled, move its members'
/// channels (and their guards) out of the pool and spawn a *reconnectable*
/// match — issuing each human seat a resume token first.
#[allow(clippy::too_many_arguments)]
fn apply<G: Send + 'static>(
    channels: &mut HashMap<ConnId, (SeatChannel, G)>,
    outcome: LobbyOutcome,
    on_match_end: &MatchEndHook,
    registry: &mut HashMap<String, ResumeTarget>,
    running: &mut HashMap<u64, RunningMatch<G>>,
    next_match_id: &mut u64,
    done_tx: &mpsc::Sender<MatchDone>,
) {
    for (id, msg) in outcome.sends {
        if let Some((ch, _)) = channels.get(&id) {
            let _ = ch.tx.send(msg);
        }
    }
    if let Some(start) = outcome.start {
        // Abort the start if any human seat's channel vanished between fill and
        // spawn (their seat would just disconnect immediately otherwise).
        let all_present = start.seats.iter().all(|s| match s {
            SeatSpec::Human(id) => channels.contains_key(id),
            SeatSpec::Bot(_) | SeatSpec::RemoteBot { .. } => true,
        });
        if !all_present {
            return;
        }

        let (reattach_tx, reattach_rx) = mpsc::channel::<(usize, SeatChannel)>();
        let mut occupants: Vec<SeatOccupant> = Vec::with_capacity(start.seats.len());
        let mut guards: Vec<G> = Vec::new();
        let mut tokens: Vec<String> = Vec::new();
        let (mut humans, mut bots) = (0usize, 0usize);
        for (seat_idx, seat) in start.seats.iter().enumerate() {
            match seat {
                SeatSpec::Human(id) => {
                    let (ch, guard) = channels.remove(id).expect("checked all_present");
                    // Issue a per-seat resume token before the match begins; it
                    // arrives ahead of the actor's YourSeat/MatchStarted.
                    let token = new_token();
                    let _ = ch.tx.send(ServerMsg::ResumeToken { token: token.clone() });
                    registry.insert(token.clone(), ResumeTarget {
                        reattach_tx: reattach_tx.clone(),
                        seat: seat_idx,
                    });
                    tokens.push(token);
                    occupants.push(SeatOccupant::Human(ch));
                    guards.push(guard);
                    humans += 1;
                }
                SeatSpec::Bot(kind) => {
                    occupants.push(SeatOccupant::Bot(build_bot(*kind, start.seats.len(), start.format)));
                    bots += 1;
                }
                SeatSpec::RemoteBot { kind, runner } => {
                    let n = start.seats.len();
                    let runner_seat = start
                        .seats
                        .iter()
                        .position(|s| matches!(s, SeatSpec::Human(c) if c == runner))
                        .unwrap_or(usize::MAX);
                    // When the runner can't answer the server plays the seat:
                    // as the same bot if it runs bots, else the heuristic.
                    let (fallback, flags) = if start.bot_policy.server {
                        (build_bot(*kind, n, start.format), None)
                    } else {
                        let heuristic: Box<dyn super::Bot> = Box::new(super::HeuristicBot::new());
                        (heuristic, Some(build_bot(*kind, n, start.format)))
                    };
                    occupants.push(SeatOccupant::RemoteBot(super::RemoteBot::new(
                        *kind,
                        start.format,
                        runner_seat,
                        fallback,
                        flags,
                    )));
                    bots += 1;
                }
            }
        }

        let format = start.format;
        // Register the match for spectating: a `spectate_tx` to inject
        // read-only spectators mid-match, plus a listing for browsers. The id
        // is handed back to the driver on completion (via `MatchDone`) so the
        // entry — and any spectator guards it holds — is dropped.
        let match_id = *next_match_id;
        *next_match_id += 1;
        let (spectate_tx, spectate_rx) = mpsc::channel::<SeatChannel>();
        running.insert(match_id, RunningMatch {
            spectate_tx,
            spectator_guards: Vec::new(),
            info: SpectatableInfo {
                match_id,
                format,
                seat_labels: start.seat_labels.clone(),
                turn: start.state.turn_number,
            },
        });

        let hook = Arc::clone(on_match_end);
        let done = done_tx.clone();
        // Kept for the spawn-failure path below, where the closure that owns
        // `tokens` never runs and the driver would otherwise never prune them.
        let tokens_for_cleanup = tokens.clone();
        eprintln!("lobby: starting {} match ({humans} human, {bots} bot)", format.label());
        // **The engine's stack, like every other thread in the tree that
        // resolves effects** — this one ran a whole match on the 2 MB default
        // until 2026-09-15, and a stack overflow is a `SIGSEGV` with no
        // message rather than a panic. See `server::ENGINE_STACK_BYTES`.
        let spawned = thread::Builder::new()
            .name("crab-match".into())
            .stack_size(crate::server::ENGINE_STACK_BYTES)
            .spawn(move || {
                // Hold the per-connection guards for the match's lifetime so a
                // connection cap acquired at accept time isn't released early.
                let _guards = guards;
                let started = Instant::now();
                let outcome = run_match_reconnectable_spectatable(
                    start.state,
                    occupants,
                    vec![],
                    None,
                    Some(reattach_rx),
                    Some(spectate_rx),
                );
                // Match over — let the driver prune our resume tokens + registry.
                let _ = done.send(MatchDone { match_id, tokens });
                hook(format, started.elapsed(), outcome);
            });
        if spawned.is_err() {
            // Thread creation failed (fd or memory pressure). The closure never
            // ran, so nothing will ever send `MatchDone` for this match —
            // prune it here or the driver keeps its resume tokens for ever.
            eprintln!("lobby: could not spawn match thread; dropping match {match_id:?}");
            let _ = done_tx.send(MatchDone { match_id, tokens: tokens_for_cleanup });
        }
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
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "edh".into(), format: LobbyFormat::Commander });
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
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "edh".into(), format: LobbyFormat::Commander });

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
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "edh".into(), format: LobbyFormat::Commander });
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
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "edh".into(), format: LobbyFormat::Commander });
        let out = m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        assert_eq!(info_for(&out, ConnId(1)).bot_seats[0].runner, Some(0));
        let out = m.handle(ConnId(1), ClientMsg::ConfigureBot { slot: 1, kind: BotKind::Heuristic, run_here: false });
        assert_eq!(info_for(&out, ConnId(1)).bot_seats[0].runner, Some(0), "stays with the host");
        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("host start");
        assert!(start.seats[1..].iter().all(|s| matches!(s, SeatSpec::RemoteBot { runner: ConnId(1), .. })));

        let mut m = LobbyManager::new();
        m.bot_policy = BotPolicy { server: false, volunteers: false };
        m.register(ConnId(1));
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "duel".into(), format: LobbyFormat::Modern });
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
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "m".into(), format: LobbyFormat::Modern });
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
            ClientMsg::CreateLobby { name: "m".into(), format: LobbyFormat::Modern },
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
            ClientMsg::CreateLobby { name: "\u{7}\n\t".into(), format: LobbyFormat::Modern },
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
}
