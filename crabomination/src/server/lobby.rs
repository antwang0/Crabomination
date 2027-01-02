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
use std::borrow::Cow;
use std::cell::OnceCell;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Weak};
use std::thread;
use web_time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::bracket;
use crate::characters::{self, Character};
use crate::deck_odds::{self, duel_score};
use crate::turn_draft::DraftStyle;
use crate::format::CommanderKind;
use crate::fra_mode::SealedSet;
use crate::game::GameState;
use crate::is_universes_beyond;
use crate::jumpstart;
use crate::look::Look;
use crate::net::{
    BotKind, ClientMsg, CubeInfo, DraftStage, HeldSeat, LobbyBotInfo, LobbyFormat, LobbyInfo, Odds, SeatBracket,
    SeriesInfo, ServerMsg, SpectatableInfo, TableSettings,
};
use crate::own_cube::OwnCube;
use crate::pod::power::{MIDDLE, balanced_field_of};
use crate::series::{self, SavedSeries, Series};
use crate::sideboard;
use crate::stock_decks::{self, StockDeck};
use crate::variant::Variant;

use super::aside::{self, Aside, Keep, Shelf};
use super::draft_table::{self, Built, DROPPED_PICK, Limit, Opening, Picking, Saved, TableDraft};
use super::event::{self, Event, SavedEvent};
use super::handover;
use super::late::{Latecomer, Pulse};
use super::game_record::{self, Journal, SeatRecord, TableRecord};
use super::talk;
use super::{
    run_match_with, MatchOptions, MatchOutcome, MctsBot, MctsConfig, Resumed, SeatChannel, SeatOccupant,
    StandIn, Watcher, RECONNECT_GRACE, RESTART_GRACE,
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
/// - Commander: the rule bot with the duel bots' fixes ([`rule_bot`]), as in
///   a local game. The net's encoder is two-seat (`net_eval::net_for_state`),
///   and neither it nor the material-leaf search has been measured in a
///   Commander duel.
/// - Cube duels add the FRA fixes bundle
///   ([`super::EvalWeights::with_fra_fixes`], round 85, +3.3 / +4.1).
/// - Reality Fracture cards (`fra`, a Sealed game's) have a leaf net of their
///   own (`net_eval::SLOT_FRA`), where it is loaded.
/// - Cube, Modern, SOS and Sealed duels, when a policy-headed net is loaded into
///   the candidate slot (`nets/policy-champion.safetensors` /
///   `CRAB_POLICY_NET`), search main phases and combat over the complete
///   move list on its priors (`MctsConfig::menu_windows`, the client's pilot)
///   with the fixes bundle and the combat, search and hold-arm fixes
///   (`MctsConfig::with_combat_fix` / `with_search_fixes` / `with_hold_arm`;
///   Modern / SOS adopted 2026-11-12, +10 to +13 over the plain search).
///   Since 2026-12-25 the search checks a move before it overrules the rules
///   (`MctsConfig::with_overrule_check`; Modern not measured).
///   Without the policy net Modern and SOS keep the plain search on the
///   default weights.
/// - Sealed is the client's local pilot, which was measured in it
///   (`menu::bots::local_bot`): the fixes bundle with the search or without.
fn default_bot(seats: usize, fra: bool, format: LobbyFormat, budget: SearchBudget) -> Box<dyn super::Bot> {
    if seats > 2 || format == LobbyFormat::Commander {
        return rule_bot(format);
    }
    let weights = super::EvalWeights::net_on_default();
    let mut cfg = MctsConfig { iterations: 256, horizon_turns: 3, weights, ..MctsConfig::default() };
    if fra && super::net_eval::slot_loaded(super::net_eval::SLOT_FRA) {
        cfg.weights.net_slot = super::net_eval::SLOT_FRA;
    }
    let limited = matches!(format, LobbyFormat::Cube | LobbyFormat::Sealed);
    if limited {
        cfg.weights = cfg.weights.with_fra_fixes();
    }
    let slot = super::net_eval::SLOT_CANDIDATE;
    if super::net_eval::slot_has_policy(slot) {
        if !limited {
            // Modern and SOS measured the fixes bundle only with the search.
            cfg.weights = cfg.weights.with_fra_fixes();
        }
        cfg.menu_windows = super::mcts::MENU_MAIN | super::mcts::MENU_COMBAT;
        cfg.policy_slot = slot;
        // After the weights are final: the search fixes set one of them.
        cfg = cfg.with_combat_fix().with_search_fixes().with_hold_arm().with_audit_fixes().with_review_fixes();
        cfg = cfg.with_extra_slots().with_play_fixes().with_small_margin().with_overrule_check().with_evidence_redeal();
    }
    budget.apply(&mut cfg);
    Box::new(MctsBot::new(cfg))
}

/// The rule-based bot of a `format` table.
fn rule_bot(format: LobbyFormat) -> Box<dyn super::Bot> {
    Box::new(super::HeuristicBot::with_weights(rule_weights(format)))
}

fn rule_weights(format: LobbyFormat) -> super::EvalWeights {
    if format == LobbyFormat::Commander { super::EvalWeights::commander() } else { super::EvalWeights::default() }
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

/// The bot of `kind` for a seat of the `format` match that `state` is of: what
/// plays a bot seat, on the server or on the client that volunteered to run it
/// (`remote_bot`), so a seat plays the same wherever it runs — given the same
/// nets loaded there.
pub fn build_bot(kind: BotKind, state: &GameState, format: LobbyFormat) -> Box<dyn super::Bot> {
    build_bot_with(kind, state, format, SearchBudget::server())
}

/// [`build_bot`] with an explicit [`SearchBudget`]: a client volunteering a
/// seat (`bot_runner`) passes its own machine's.
pub fn build_bot_with(kind: BotKind, state: &GameState, format: LobbyFormat, budget: SearchBudget) -> Box<dyn super::Bot> {
    // The search knows neither what a Horde does nor what Momir makes.
    let kind = if state.horde.is_some() || format == LobbyFormat::Momir { BotKind::Heuristic } else { kind };
    bot_for(kind, state.players.len(), crate::fra_mode::is_fra_game(state), format, budget)
}

fn bot_for(kind: BotKind, seats: usize, fra: bool, format: LobbyFormat, budget: SearchBudget) -> Box<dyn super::Bot> {
    match kind {
        BotKind::Standard => default_bot(seats, fra, format, budget),
        BotKind::Heuristic => rule_bot(format),
        // `default_bot`'s search without the policy net's move list. The
        // net leaf reads only duels (`net_eval::net_for_state`), so a pod
        // searches on the material count.
        BotKind::Search => {
            let mut weights = super::EvalWeights::net_on_default();
            if matches!(format, LobbyFormat::Cube | LobbyFormat::Sealed | LobbyFormat::Commander) {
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
    spectate_tx: mpsc::Sender<Watcher>,
    /// Or in a bot's place.
    late_tx: mpsc::Sender<Latecomer>,
    reattach_tx: mpsc::Sender<(usize, SeatChannel)>,
    pulse: Arc<Pulse>,
    /// The guard of each seat's latest connection; `None` for a bot, or a
    /// player who hasn't come back since a server restart.
    seat_guards: Vec<Option<G>>,
    /// Which of those connections go on after the match ([`Driver::talking`]).
    seats_here: Vec<Weak<()>>,
    /// The guard of each spectator, with what is gone once they are.
    spectators: Vec<(Weak<()>, G)>,
    /// The listing advertised to browsers; a private table isn't listed.
    info: SpectatableInfo,
    private: bool,
    /// It was put aside before, and waits for whoever isn't back yet.
    kept: bool,
    /// Its record, and how it is told to go on elsewhere (`handover`).
    record: Option<PathBuf>,
    orders: mpsc::Sender<Option<Box<handover::Order>>>,
}

/// Sent by a finished match thread back to the driver ([`Finish`]).
struct MatchDone {
    match_id: u64,
    /// [`MatchOutcome::winner`].
    winner: Option<Option<usize>>,
    /// [`MatchOutcome::shown`].
    shown: Vec<series::Cards>,
    /// The match was put aside: its turn, and its record to keep.
    aside: Option<(u32, PathBuf)>,
    /// It goes on at another server, its table with it.
    moved: bool,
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

/// What someone who gave no name goes by.
const NOBODY: &str = "Player";

mod hall;
mod rest;

/// How many of those at no table a table hears of ([`ServerMsg::Around`]).
const MOST_AROUND: usize = 50;

/// The seats of a Commander table whose host hasn't said how many.
const USUAL_POD: usize = 4;

/// How many a table with these settings has ([`LobbyManager::tidy`]).
fn seats_of(settings: TableSettings) -> usize {
    match settings.seats {
        0 => 2,
        n => n.into(),
    }
}

/// What a table has for the players who bring no deck, and for its bots.
enum Stock {
    /// Nothing: the decks are yet to be drafted or built.
    None,
    /// The state it was built with has the decks.
    Dealt,
    /// By seat, from those of the format.
    Sixty(Vec<&'static StockDeck>),
    /// By seat, one power-balanced field.
    Pod(Vec<StockPod>),
    /// By seat, two packs of Jumpstart.
    Packs(Vec<[usize; 2]>),
}

/// A deck with commanders for a seat whose player brings none.
#[derive(Clone)]
struct StockPod {
    name: Cow<'static, str>,
    commanders: Cow<'static, [crate::cube::CardFactory]>,
    main: Cow<'static, [crate::cube::CardFactory]>,
}

impl From<crate::pod::PodDeck> for StockPod {
    fn from(deck: crate::pod::PodDeck) -> Self {
        let (commanders, main) = (Cow::Borrowed(deck.commanders), Cow::Borrowed(deck.main));
        Self { name: deck.name.into(), commanders, main }
    }
}

impl StockPod {
    /// One nobody has published, which goes by who leads it.
    fn made(deck: crate::decklist::CommanderList) -> Self {
        let name = first_name(crate::cube::card_def(deck.commanders[0]).name).into();
        Self { name, commanders: deck.commanders.into(), main: deck.main.into() }
    }
}

/// What a legend goes by for short.
fn first_name(name: &'static str) -> &'static str {
    name.split(',').next().unwrap_or(name)
}

impl Stock {
    fn sixty(&self, seat: usize) -> Option<&'static StockDeck> {
        match self {
            Stock::Sixty(decks) => decks.get(seat).copied(),
            _ => None,
        }
    }

    /// What everyone may know the deck of `seat` as.
    fn name(&self, seat: usize) -> Option<Cow<'_, str>> {
        match self {
            Stock::Pod(field) => field.get(seat).map(|deck| Cow::Borrowed(&*deck.name)),
            Stock::Packs(packs) => packs.get(seat).map(|two| jumpstart::name(*two).into()),
            _ => None,
        }
    }
}

/// A lobby's opening state and its stock decks. That of a draft, of Sealed and
/// of the formats that players bring a deck to is only there for its seats: the
/// decks go in as the game starts. The lobby's capacity is read from this
/// state's player count, so the two can never disagree. The decks for sixty
/// cards and the college ones have no Universes Beyond cards to leave out.
fn build_lobby_state(format: LobbyFormat, cube: Option<&OwnCube>, settings: TableSettings) -> (GameState, Stock) {
    use rand::RngExt;
    let seats = seats_of(settings);
    match format {
        LobbyFormat::Cube | LobbyFormat::Sos | LobbyFormat::Commander if settings.draft => (undealt(seats), Stock::None),
        LobbyFormat::Sealed => (undealt(seats), Stock::None),
        LobbyFormat::Constructed => {
            let decks = stock_decks::deal(stock_decks::of_pool(settings.cards), seats);
            (undealt(seats), Stock::Sixty(decks))
        }
        // The decks are dealt as it starts (`Lobby::event_decks`).
        LobbyFormat::Cube | LobbyFormat::Sos if settings.tournament && cube.is_none() => (undealt(seats), Stock::Dealt),
        LobbyFormat::Cube if let Some(cube) = cube => {
            let cube = playable(cube, settings).expect("a lobby has only cubes to play with");
            (cube.deal(seats), Stock::Dealt)
        }
        LobbyFormat::Cube if settings.no_universes_beyond => {
            (crate::cube::build_cube_state_without(seats, is_universes_beyond), Stock::Dealt)
        }
        LobbyFormat::Cube => (crate::cube::build_cube_state_for(seats), Stock::Dealt),
        LobbyFormat::Sos => (crate::sos_mode::build_sos_state_for(seats), Stock::Dealt),
        LobbyFormat::Momir => (crate::momir::deal(seats, !settings.no_universes_beyond), Stock::Dealt),
        LobbyFormat::Jumpstart => {
            (undealt(seats), Stock::Packs((0..seats).map(|_| jumpstart::any(&mut rand::rng())).collect()))
        }
        LobbyFormat::Commander if settings.kind != CommanderKind::Commander => {
            let mut rng = rand::rng();
            let mut deal = || loop {
                let deck = crate::command_decks::deck(settings.kind, &mut rng);
                let all = deck.commanders.iter().chain(&deck.main);
                if !settings.no_universes_beyond || beyond(all).is_empty() {
                    return StockPod::made(deck);
                }
            };
            (undealt(seats), Stock::Pod((0..seats).map(|_| deal()).collect()))
        }
        LobbyFormat::Commander => {
            let mut rng = rand::rng();
            let mut decks = crate::pod::target_decks();
            if settings.no_universes_beyond {
                decks.retain(|d| beyond(d.commanders.iter().chain(d.main.iter())).is_empty());
            }
            if settings.max_bracket > 0 {
                decks.retain(|d| bracket_of(d.commanders, d.main).bracket <= settings.max_bracket);
            }
            let field = balanced_field_of(decks, seats, MIDDLE, rng.random());
            (undealt(seats), Stock::Pod(field.into_iter().map(StockPod::from).collect()))
        }
    }
}

/// The part of `cube` that a table with these `settings` plays with, or why
/// there is none.
fn playable(cube: &OwnCube, settings: TableSettings) -> Result<Cow<'_, OwnCube>, String> {
    if !settings.no_universes_beyond {
        return Ok(Cow::Borrowed(cube));
    }
    let left = cube.without(is_universes_beyond).map(Cow::Owned);
    left.ok_or_else(|| format!("without Universes Beyond, there are too few cards in {}", cube.name))
}

/// The bracket of a Commander deck.
fn bracket_of(commanders: &[crate::cube::CardFactory], main: &[crate::cube::CardFactory]) -> bracket::Verdict {
    bracket::check(commanders.iter().chain(main).map(|f| crate::cube::card_def(*f).name))
}

/// Which of `cards` are Universes Beyond, each named once.
fn beyond<'a>(cards: impl IntoIterator<Item = &'a crate::cube::CardFactory>) -> Vec<&'static str> {
    let mut names: Vec<_> =
        cards.into_iter().map(|f| crate::cube::card_def(*f).name).filter(|n| is_universes_beyond(n)).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// So many seats, without decks.
fn undealt(seats: usize) -> GameState {
    crate::draft::deal_limited(vec![&[][..]; seats])
}

/// One seat in a lobby: a human connection (with its display name, captured
/// when seated) or a bot.
#[derive(Clone)]
enum Slot {
    /// `deck`: the list this player submitted (`ClientMsg::SetLobbyDeck`);
    /// `None` plays the seat's stock deck. `token`: how the server knows them
    /// ([`Regular::token`]) if their connection drops, at a table where
    /// something goes on ([`Lobby::goes_on`]).
    Human { conn: ConnId, name: String, deck: Option<LobbyDeck>, token: Option<String> },
    /// `runner`: the member whose client runs it; `None`: the server.
    /// `instead_of`: the player whose place in a draft it took, and who has it
    /// back when they are.
    Bot { kind: BotKind, runner: Option<ConnId>, instead_of: Option<Regular> },
    /// Kept `until` then for a player of the table's last match, who may come
    /// back to it (`ClientMsg::PlayAgain`). Nobody else can take it
    /// meanwhile, but starting gives it to a bot.
    Held { who: Regular, until: Instant },
}

/// A player of a table's last match, or of the draft at it.
#[derive(Clone)]
struct Regular {
    /// The token that match or draft gave them: how the server knows them.
    token: String,
    name: String,
    deck: Option<LobbyDeck>,
}

/// A validated list submitted for one lobby seat.
#[derive(Clone)]
struct LobbyDeck {
    /// Empty but in Commander.
    commanders: Vec<crate::cube::CardFactory>,
    main: Vec<crate::cube::CardFactory>,
    /// Empty in Commander.
    side: Vec<crate::cube::CardFactory>,
    /// The commander name(s), " + "-joined, which everyone in the lobby sees;
    /// or what its player calls it, which only they do.
    label: String,
    /// The two of Jumpstart that it is.
    packs: Option<[usize; 2]>,
}

impl LobbyDeck {
    /// Why a table with these `settings` doesn't take it, if it doesn't.
    fn banned(&self, settings: TableSettings) -> Option<String> {
        if settings.draft {
            return Some(DRAFTED_DECKS.into());
        }
        if !self.commanders.is_empty() {
            let [commanders, main] = [&self.commanders, &self.main].map(|cards| cards.iter().map(|f| f()).collect());
            let deck = crate::format::Deck { main, commanders, ..Default::default() };
            if let Err((generic, own)) = crate::format::validate_command_deck(&deck, settings.kind) {
                let errs: Vec<String> = own.iter().map(|e| e.to_string()).chain(generic.iter().map(|e| e.to_string())).collect();
                return Some(crate::format::error_summary(&errs, 3));
            }
        } else if self.packs.is_none() {
            let [main, sideboard] = [&self.main, &self.side].map(|cards| cards.iter().map(|f| f()).collect());
            let deck = crate::format::Deck { main, sideboard, ..Default::default() };
            if let Err(mut errs) = crate::format::validate_full_deck(&deck, settings.cards.format()) {
                // A companion the deck doesn't meet may be there as any other card.
                errs.retain(|e| !matches!(e, crate::format::DeckError::CompanionRestriction { .. }));
                if !errs.is_empty() {
                    return Some(crate::format::error_summary(&errs, 3));
                }
            }
        }
        if settings.no_universes_beyond {
            let cards = beyond(self.commanders.iter().chain(&self.main).chain(&self.side));
            if !cards.is_empty() {
                let cards = crate::format::error_summary(&cards, 3);
                return Some(format!("Universes Beyond is banned at this table, and your deck has {cards}"));
            }
        }
        (settings.max_bracket > 0).then(|| bracket_of(&self.commanders, &self.main).too_high(settings.max_bracket))?
    }

    /// As [`read_deck`] reads it.
    fn list(&self) -> String {
        let names = self.commanders.iter().map(|f| format!("1 {}\n", crate::cube::card_def(*f).name)).collect::<String>();
        let rest = series::Deck::new(&self.main, &self.side).list();
        if names.is_empty() { rest } else { format!("Commander\n{names}\n{rest}") }
    }
}

/// Why nobody brings a deck to a table that drafts them.
const DRAFTED_DECKS: &str = "everyone drafts their deck at this table: there's no bringing your own";

/// What a table for two calls a deck to the other player: its name would tell
/// them what to expect.
const THEIR_OWN_DECK: &str = "Their own deck";

/// A decklist as a `format` table with these `settings` takes it, or why it
/// doesn't: any problem with the list, in brief. No list is a stock deck.
/// `name`: what the player calls it.
fn read_deck(format: LobbyFormat, settings: TableSettings, text: &str, name: &str) -> Result<Option<LobbyDeck>, String> {
    if !matches!(format, LobbyFormat::Commander | LobbyFormat::Constructed | LobbyFormat::Jumpstart) {
        return Err(format!("a {} game deals everyone's decks: there's no bringing your own", format.label()));
    }
    if settings.draft && !text.trim().is_empty() {
        return Err(DRAFTED_DECKS.into());
    }
    if text.len() > MAX_DECKLIST_BYTES {
        return Err("decklist is too long".into());
    }
    if text.trim().is_empty() {
        return Ok(None);
    }
    let parsed = crate::decklist::parse_decklist(text);
    if !parsed.unknown.is_empty() {
        return Err(format!(
            "{} card(s) not in the catalog: {}",
            parsed.unknown.len(),
            crate::format::error_summary(&parsed.unknown, 4),
        ));
    }
    let deck = if format == LobbyFormat::Commander {
        let list = parsed.command_list(settings.kind).map_err(|errs| crate::format::error_summary(&errs, 3))?;
        let label = list.commanders.iter().map(|f| f().name).collect::<Vec<_>>().join(" + ");
        LobbyDeck { commanders: list.commanders, main: list.main, side: Vec::new(), label, packs: None }
    } else if format == LobbyFormat::Jumpstart {
        let packs = jumpstart::packs_of(&parsed.main).ok_or("a deck of Jumpstart is two of its packs, as they are")?;
        let (main, label) = (parsed.main, jumpstart::name(packs));
        LobbyDeck { commanders: Vec::new(), main, side: Vec::new(), label, packs: Some(packs) }
    } else {
        let label = super::sanitize_name(name, 40).unwrap_or_else(|| "your own deck".into());
        LobbyDeck { commanders: Vec::new(), main: parsed.main, side: parsed.sideboard, label, packs: None }
    };
    match deck.banned(settings) {
        Some(why) => Err(why),
        None => Ok(Some(deck)),
    }
}

/// Why a bot at a table with a draft, or with Sealed pools, can't be taken off
/// it.
fn bot_stays(settings: TableSettings) -> ServerMsg {
    let until = if settings.draft { "start a new draft" } else { "open new packs" };
    ServerMsg::LobbyError { message: format!("that bot has a deck to play: it can go once you {until}") }
}

/// The longest limit there is for building decks. More is no limit.
const MOST_BUILD_MINUTES: u8 = 60;

/// How long there is for a pick, if there is a limit.
fn pick_limit(settings: TableSettings) -> Option<Duration> {
    (settings.move_seconds > 0).then(|| Duration::from_secs(settings.move_seconds.into()))
}

/// How long there is to build the decks, if there is a limit.
fn build_limit(settings: TableSettings) -> Option<Duration> {
    (settings.build_minutes > 0).then(|| Duration::from_secs(60 * u64::from(settings.build_minutes)))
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
    /// Cube: the host's own, if they have brought one.
    cube: Option<Arc<OwnCube>>,
    /// What others join it with (`crate::invite`).
    code: String,
    /// Seats in order (the creator is seat 0), the open ones left out. The
    /// match can start when `seats.len() == capacity`.
    seats: Vec<Slot>,
    /// Players of the table's last match whose seat was held as long as it is
    /// ([`HOLD_SEAT_FOR`]): they can still have an open one.
    regulars: Vec<Regular>,
    /// Who the host took off the table: they don't get back in.
    removed: Vec<ConnId>,
    /// The match its seats are between two games of. It is over once one of
    /// them is someone else's, or open.
    between: Option<Between>,
    /// The draft at it, or its Sealed pools, from the start until the next. Its
    /// seats stay as they were at the start: a bot gets that of a player who is
    /// gone.
    draft: Option<TableDraft>,
    /// The tournament at it, from its start until the next. Its seats stay as they
    /// were at the start, as in a draft.
    event: Option<Event>,
    /// The tournament it is a duel of.
    duel_of: Option<DuelOf>,
    /// Pre-built game state; `capacity == state.players.len()`. Moved into
    /// the match when the lobby fills.
    state: GameState,
    /// Dealt when the lobby opens, and anew when its settings ask for others.
    stock: Stock,
    /// Who asked for each deck's chance to win ([`ClientMsg::WinOdds`]).
    odds_for: Vec<ConnId>,
    /// Whether to put it aside, while its players decide on that (`rest`).
    aside: Aside,
    /// It was put aside before.
    kept: bool,
    /// And waits for whoever hasn't been back since. Nobody's time runs.
    waits: bool,
    /// Since when nobody is at it, if it was `kept`.
    empty_since: Option<Instant>,
}

/// The table of a tournament, by its code, and which of the round's duels this is.
type DuelOf = (String, usize);

/// A best-of-three match between two of its games.
struct Between {
    series: Series,
    /// The players who are.
    ready: [bool; 2],
    /// What the one who chooses does with it.
    goes_first: bool,
}

impl Between {
    fn new(series: Series) -> Self {
        Self { series, ready: [false; 2], goes_first: true }
    }

    /// Who goes first in the next game.
    fn first(&self) -> usize {
        let chooses = self.series.standing.chooses;
        if self.goes_first { chooses } else { 1 - chooses }
    }
}

impl Lobby {
    fn capacity(&self) -> usize {
        self.state.players.len()
    }
    /// Whether its players are in the middle of something, which waits for one
    /// who drops: a match, a draft or a tournament.
    fn goes_on(&self) -> bool {
        self.between.is_some() || self.draft.is_some() || self.event_on()
    }
    /// Whether others see it, to join.
    fn is_listed(&self) -> bool {
        !self.settings.private && !self.seats_stay() && self.duel_of.is_none()
    }
    /// Whether a tournament is being played at it.
    fn event_on(&self) -> bool {
        self.event.as_ref().is_some_and(|e| !e.over())
    }
    /// Whether its seats are those of whoever began something: there is a deck to
    /// each.
    fn seats_stay(&self) -> bool {
        self.draft.is_some() || self.event_on()
    }
    /// Whether it is between two rounds of its tournament.
    fn between_rounds(&self) -> bool {
        self.event.as_ref().is_some_and(Event::between)
    }
    /// Whether a game starts at it once everyone is ready.
    fn readies(&self) -> bool {
        match self.event_on() {
            true => self.between_rounds(),
            false => self.between.is_some() || matches!(self.draft, Some(TableDraft::Built(_))),
        }
    }
    /// Whoever is in this seat isn't.
    fn not_ready(&mut self, seat: usize) {
        if let Some(between) = &mut self.between {
            between.ready[seat] = false;
        }
        if let Some(TableDraft::Built(built)) = &mut self.draft {
            built.ready[seat] = false;
        }
        if let Some(event) = &mut self.event {
            event.ready[seat] = false;
        }
    }
    /// Whether they are, for that game.
    fn all_ready(&self) -> bool {
        let ready: &[bool] = match (&self.event, &self.between, &self.draft) {
            (Some(event), ..) if event.between() => &event.ready,
            _ if self.event_on() => return false,
            (_, Some(between), _) => &between.ready,
            (_, None, Some(TableDraft::Built(built))) => &built.ready,
            _ => return false,
        };
        self.seats.iter().zip(ready).all(|(s, ready)| match s {
            Slot::Human { .. } => *ready,
            Slot::Bot { .. } => true,
            Slot::Held { .. } => false,
        })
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
                _ => None,
            })
            .collect()
    }
    /// The human members' display names, in seat order.
    fn member_names(&self) -> Vec<String> {
        self.seats
            .iter()
            .filter_map(|s| match s {
                Slot::Human { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    }
    /// Who a bot in a seat is. A table's code tells, so that it is the same one for
    /// as long as there is the table, wherever that is kept.
    fn bot_at(&self, seat: usize) -> &'static Character {
        let cast = characters::cast(self.code.bytes().fold(0, |seed, byte| seed.wrapping_mul(31).wrapping_add(byte.into())));
        cast[seat % cast.len()]
    }

    /// The lobby as `to` gets to see it: `None` for someone not in it.
    fn info(&self, policy: BotPolicy, looks: &HashMap<ConnId, Look>, to: Option<ConnId>) -> LobbyInfo {
        let member_names = self.member_names();
        let seat_of = |runner: ConnId| {
            self.seats.iter().position(|s| matches!(s, Slot::Human { conn, .. } if *conn == runner))
        };
        let bot_seats = self
            .seats
            .iter()
            .enumerate()
            .filter_map(|(slot, s)| match s {
                Slot::Bot { kind, runner, .. } => Some(LobbyBotInfo {
                    slot,
                    kind: *kind,
                    runner: runner.and_then(seat_of),
                    runner_name: runner.and_then(seat_of).and_then(|i| match &self.seats[i] {
                        Slot::Human { name, .. } => Some(name.clone()),
                        _ => None,
                    }),
                    name: self.bot_at(slot).name.into(),
                }),
                _ => None,
            })
            .collect();
        let held_seats = self
            .seats
            .iter()
            .enumerate()
            .filter_map(|(slot, s)| match s {
                Slot::Held { who, .. } => Some(HeldSeat { slot, name: who.name.clone() }),
                _ => None,
            })
            .collect();
        let deck_label = |conn: ConnId, deck: &LobbyDeck| {
            let public = matches!(self.format, LobbyFormat::Commander | LobbyFormat::Jumpstart) || to == Some(conn);
            if public { deck.label.clone() } else { THEIR_OWN_DECK.into() }
        };
        let host_name = member_names.first().cloned().unwrap_or_default();
        let series = self.between.as_ref().map(|b| SeriesInfo {
            standing: b.series.standing,
            first: b.first(),
            ready: b.ready,
            your_deck: to
                .and_then(seat_of)
                .map(|seat| &b.series.decks[seat])
                .filter(|deck| !deck.side.is_empty())
                .map(series::Deck::list)
                .unwrap_or_default(),
        });
        let draft = self.draft.as_ref().map(|draft| match draft {
            TableDraft::Picking(_) => DraftStage::Picking,
            TableDraft::Opening(_) => DraftStage::Opening,
            TableDraft::Built(built) => DraftStage::Built {
                ready: built.ready.clone(),
                your_deck: to.and_then(seat_of).map(|seat| built.decks[seat].list()).unwrap_or_default(),
                begun: to.and_then(seat_of).and_then(|seat| built.begun(seat)).unwrap_or_default(),
                seconds: built.seconds(Instant::now()),
            },
        });
        LobbyInfo {
            id: self.id,
            name: self.name.clone(),
            format: self.format,
            host_name,
            member_names,
            member_looks: self.members().iter().map(|conn| looks.get(conn).cloned().unwrap_or_default()).collect(),
            players: self.human_count(),
            bots: self.bot_count(),
            capacity: self.capacity(),
            member_decks: self
                .seats
                .iter()
                .filter_map(|s| match s {
                    Slot::Human { conn, deck, .. } => Some(deck.as_ref().map(|d| deck_label(*conn, d))),
                    _ => None,
                })
                .collect(),
            held_seats,
            bot_seats,
            server_bots: policy.server,
            volunteer_bots: policy.volunteers,
            settings: self.settings,
            code: self.code.clone(),
            series,
            draft,
            brackets: if to.is_some() { self.brackets(to) } else { Vec::new() },
            odds: match to {
                Some(to) if self.odds_for.contains(&to) => self.odds(),
                Some(_) if self.all_have_decks() => Odds::Ask,
                _ => Odds::None,
            },
            cube: self.cube.as_ref().map(|cube| CubeInfo { name: cube.name.clone(), cards: cube.cards.len() }),
            event: self.event.as_ref().map(|event| event.info(Instant::now())),
            waits: self.waits,
        }
    }

    /// Make it a table for these `settings`, if everyone at it still has a
    /// seat: a bot too many goes, then a held seat.
    fn resize(&mut self, settings: TableSettings) -> Result<(), String> {
        if let Some(cube) = &self.cube {
            playable(cube, settings)?;
        }
        let n = seats_of(settings);
        if self.human_count() > n {
            return Err(format!("there are {} players at the table: {n} seats are too few", self.human_count()));
        }
        while self.seats.len() > n {
            let last = |pick: fn(&Slot) -> bool| self.seats.iter().rposition(pick);
            let spare = last(|s| matches!(s, Slot::Bot { .. })).or_else(|| last(|s| matches!(s, Slot::Held { .. })));
            if let Slot::Held { who, .. } = self.seats.remove(spare.expect("more seats than players")) {
                self.regulars.push(who);
            }
        }
        (self.state, self.stock) = build_lobby_state(self.format, self.cube.as_deref(), settings);
        Ok(())
    }

    /// Play with the cube that `list` is, or without one if it is empty.
    fn set_cube(&mut self, name: &str, list: &str) -> Result<(), String> {
        if self.format != LobbyFormat::Cube {
            return Err(format!("a {} game isn't played with a cube", self.format.label()));
        }
        if self.goes_on() {
            return Err("the cards of the cube are dealt: another can only be for the next draft".into());
        }
        let cube = if list.trim().is_empty() {
            None
        } else {
            let name = super::sanitize_name(name, 40).unwrap_or_default();
            Some(Arc::new(OwnCube::read(&name, list)?.0))
        };
        let had = std::mem::replace(&mut self.cube, cube);
        self.resize(self.settings).inspect_err(|_| self.cube = had)
    }

    /// The bracket of the deck in each seat, as `to` gets to see it.
    fn brackets(&self, to: Option<ConnId>) -> Vec<Option<SeatBracket>> {
        let of_seat = |(seat, stock): (usize, &StockPod)| {
            let (own, theirs) = match self.seats.get(seat)? {
                Slot::Human { conn, deck, .. } => (deck.as_ref(), Some(*conn) == to),
                Slot::Bot { .. } => (None, false),
                Slot::Held { .. } => return None,
            };
            let verdict = match own {
                Some(deck) => bracket_of(&deck.commanders, &deck.main),
                None => bracket_of(&stock.commanders, &stock.main),
            };
            let why = verdict.reasons.iter().map(|r| if theirs { r.naming(3) } else { r.summary() });
            Some(SeatBracket { bracket: verdict.bracket, why: why.collect() })
        };
        let Stock::Pod(field) = &self.stock else { return Vec::new() };
        // The brackets are Commander's own.
        if self.settings.kind != CommanderKind::Commander {
            return Vec::new();
        }
        field.iter().enumerate().map(of_seat).collect()
    }

    /// Whether everyone does, so that [`Self::odds`] can tell.
    fn all_have_decks(&self) -> bool {
        match (&self.between, &self.draft) {
            (Some(_), _) => true,
            (None, Some(TableDraft::Built(built))) => built.decks.iter().all(|deck| !deck.main.is_empty()),
            (None, Some(_)) => false,
            (None, None) => !matches!(self.stock, Stock::None),
        }
    }

    /// How likely the deck in each seat is to win: before a match's later games
    /// the ones it began with, or the numbers would tell who has changed theirs.
    fn odds(&self) -> Odds {
        let of = |cards: &series::Cards| (!cards.is_empty()).then(|| duel_score(cards.iter().map(|c| &**c)));
        let scores: Option<Vec<f32>> = match (&self.between, &self.draft) {
            (Some(between), _) => between.series.began_with.iter().map(of).collect(),
            (None, Some(TableDraft::Built(built))) if built.led => {
                let of = |d: &series::Deck| deck_odds::pod_score(d.commanders.iter().map(|c| &**c), d.main.iter().map(|c| &**c));
                Some(built.decks.iter().map(of).collect())
            }
            (None, Some(TableDraft::Built(built))) => built.decks.iter().map(|d| of(&d.main)).collect(),
            (None, Some(_)) => None,
            (None, None) => (0..self.capacity()).map(|seat| self.score(seat)).collect(),
        };
        let Some(scores) = scores else { return Odds::None };
        Odds::Shown(deck_odds::odds(&scores).into_iter().map(|p| (p * 1000.0).round() as u16).collect())
    }

    /// What [`crate::deck_odds`] makes of the deck in `seat`, brought or dealt.
    /// `None` if it has none yet.
    fn score(&self, seat: usize) -> Option<f32> {
        let def = |f: &crate::cube::CardFactory| crate::cube::card_def(*f);
        let own = match self.seats.get(seat) {
            Some(Slot::Human { deck, .. }) => deck.as_ref(),
            Some(Slot::Held { who, .. }) => who.deck.as_ref(),
            Some(Slot::Bot { .. }) | None => None,
        };
        let pod = |commanders: &[_], main: &[_]| deck_odds::pod_score(commanders.iter().map(def), main.iter().map(def));
        match (own, &self.stock) {
            (Some(d), Stock::Pod(_)) => Some(pod(&d.commanders, &d.main)),
            (Some(d), _) => Some(duel_score(d.main.iter().map(def))),
            (None, Stock::Pod(field)) => field.get(seat).map(|d| pod(&d.commanders, &d.main)),
            (None, Stock::Sixty(decks)) => decks.get(seat).map(|d| duel_score(d.main.iter().map(def))),
            (None, Stock::Packs(packs)) => packs.get(seat).map(|two| duel_score(jumpstart::deck(*two).iter().map(def))),
            (None, Stock::Dealt) => {
                Some(duel_score(self.state.players.get(seat)?.library.iter().map(|c| &**c.definition)))
            }
            (None, Stock::None) => None,
        }
    }

    /// Take away the decks the table doesn't take with its settings, and say
    /// why to whoever is there.
    fn take_banned_decks(&mut self) -> Vec<(ConnId, String)> {
        let mut told = Vec::new();
        let regulars = self.regulars.iter_mut().map(|who| (None, &mut who.deck));
        let seats = self.seats.iter_mut().filter_map(|s| match s {
            Slot::Human { conn, deck, .. } => Some((Some(*conn), deck)),
            Slot::Held { who, .. } | Slot::Bot { instead_of: Some(who), .. } => Some((None, &mut who.deck)),
            Slot::Bot { instead_of: None, .. } => None,
        });
        for (conn, deck) in seats.chain(regulars) {
            if let Some(why) = deck.as_ref().and_then(|deck| deck.banned(self.settings)) {
                *deck = None;
                told.extend(conn.map(|conn| (conn, why)));
            }
        }
        told
    }

    /// The table to come back to after the match this lobby starts. The match
    /// has yet to give out the players' next tokens.
    fn table(&self) -> Table {
        let seat_of = |runner: ConnId| {
            self.seats.iter().position(|s| matches!(s, Slot::Human { conn, .. } if *conn == runner))
        };
        let seats = self
            .seats
            .iter()
            .map(|s| match s {
                Slot::Human { name, deck, token, .. } => TableSeat::Player(Regular {
                    token: token.clone().unwrap_or_default(),
                    name: name.clone(),
                    deck: deck.clone(),
                }),
                Slot::Bot { kind, runner, .. } => TableSeat::Bot { kind: *kind, runner: runner.and_then(seat_of) },
                Slot::Held { who, .. } => TableSeat::Player(who.clone()),
            })
            .collect();
        Table {
            name: self.name.clone(),
            code: self.code.clone(),
            format: self.format,
            settings: self.settings,
            cube: self.cube.clone(),
            seats,
            ended: None,
            series: None,
            draft: None,
            event: None,
            duel_of: self.duel_of.clone(),
            kept: self.kept,
            text: OnceCell::new(),
        }
    }

    /// The deck each seat brought, if it did.
    fn brought(&self) -> impl Iterator<Item = Option<&LobbyDeck>> {
        self.seats.iter().map(|s| match s {
            Slot::Human { deck, .. } => deck.as_ref(),
            _ => None,
        })
    }

    /// The sideboards that go with the seats' decks: those they `built`, if
    /// they drafted them.
    fn sides(&self, built: Option<&Built>) -> Vec<series::Cards> {
        if let Some(built) = built {
            // A Commander game has no sideboards.
            let side = |deck: &series::Deck| if built.led { Vec::new() } else { deck.side.clone() };
            return built.decks.iter().map(side).collect();
        }
        let side = |(seat, own): (usize, Option<&LobbyDeck>)| match (own, self.stock.sixty(seat)) {
            (Some(deck), _) => series::Deck::new(&[], &deck.side).side,
            (None, Some(stock)) => series::Deck::new(&[], &stock.side).side,
            (None, None) => Vec::new(),
        };
        self.brought().enumerate().map(side).collect()
    }

    /// The deck each seat of a tournament has throughout, and whether they are
    /// constructed. After a draft they are those it `built`.
    fn event_decks(&mut self, built: Option<&Built>) -> (Vec<series::Deck>, bool) {
        if let Some(built) = built {
            return (built.decks.to_vec(), false);
        }
        let sides = self.sides(None);
        let mut mains = match self.stock {
            // These have dealt none yet.
            Stock::Dealt if self.cube.is_none() => Vec::new(),
            _ => libraries(&self.take_state(None)),
        };
        while mains.len() < self.seats.len() {
            let dealt = TableSettings { tournament: false, ..self.settings };
            mains.extend(libraries(&build_lobby_state(self.format, None, dealt).0));
        }
        (mains.into_iter().zip(sides).map(|(main, side)| series::Deck { main, side, ..Default::default() }).collect(), true)
    }

    /// The state the match starts from: every seat with the deck it brought or,
    /// failing one, its stock deck. After a draft it has the one it `built`.
    fn take_state(&mut self, built: Option<&Built>) -> GameState {
        use rand::RngExt;
        if let Some(built) = built.filter(|built| built.led) {
            let decks: Vec<_> = built.decks.iter().map(|deck| [&deck.commanders, &deck.main].map(factories)).collect();
            let seats: Vec<_> = decks.iter().map(|[commanders, main]| crate::pod::SeatDeck { commanders, main }).collect();
            return crate::demo::build_commander_pod_seeded(&seats, self.settings.kind, rand::rng().random());
        }
        if let Some(built) = built {
            return crate::draft::deal_limited(built.decks.iter().map(|deck| &deck.main[..]));
        }
        match &self.stock {
            Stock::None | Stock::Dealt => std::mem::replace(&mut self.state, undealt(self.seats.len())),
            Stock::Sixty(decks) => {
                let main = |(own, stock): (Option<&LobbyDeck>, &&'static StockDeck)| {
                    series::Deck::new(own.map_or(&stock.main, |d| &d.main), &[]).main
                };
                let mains: Vec<series::Cards> = self.brought().zip(decks).map(main).collect();
                crate::draft::deal_limited(mains.iter().map(Vec::as_slice))
            }
            Stock::Packs(packs) => {
                let main = |(own, packs): (Option<&LobbyDeck>, &[usize; 2])| {
                    own.map_or_else(|| jumpstart::deck(*packs), |deck| deck.main.clone())
                };
                let mains: Vec<_> = self.brought().zip(packs).map(main).collect();
                jumpstart::deal(&mains)
            }
            Stock::Pod(field) => {
                let seats: Vec<crate::pod::SeatDeck<'_>> = self
                    .brought()
                    .zip(field)
                    .map(|(own, stock)| match own {
                        Some(d) => crate::pod::SeatDeck { commanders: &d.commanders, main: &d.main },
                        None => crate::pod::SeatDeck { commanders: &stock.commanders, main: &stock.main },
                    })
                    .collect();
                crate::demo::build_commander_pod_seeded(&seats, self.settings.kind, rand::rng().random())
            }
        }
    }
}

/// What makes each of these cards, which the catalog has.
fn factories(cards: &series::Cards) -> Vec<crate::cube::CardFactory> {
    cards.iter().filter_map(|card| crate::card_registry::factory_by_name(card.name)).collect()
}

/// What is in each player's library, in the order a list has it.
fn libraries(state: &GameState) -> Vec<series::Cards> {
    let cards = |p: &crate::player::Player| {
        let mut cards: series::Cards = p.library.iter().map(|c| Arc::clone(&c.definition)).collect();
        cards.sort_unstable_by_key(|c| c.name);
        cards
    };
    state.players.iter().map(cards).collect()
}

/// Each seat's in-game name: a human's display name, and a bot's
/// ([`Lobby::bot_at`]) — with its deck in a Commander pod ("Marn: Sigarda (GW)", the
/// local pod's labels), where a bot seat always plays the lobby's field deck for
/// that seat (`Lobby::take_state`, `Lobby::stock`), or the one it has drafted.
fn seat_names(lobby: &Lobby) -> Vec<String> {
    let drafted = |seat: usize| match &lobby.draft {
        Some(TableDraft::Built(built)) => built.decks[seat].commanders.first().map(|card| first_name(card.name).into()),
        _ => None,
    };
    lobby
        .seats
        .iter()
        .enumerate()
        .map(|(i, s)| match s {
            Slot::Human { name, .. } => name.clone(),
            // Starting gave the held ones to bots.
            Slot::Bot { .. } | Slot::Held { .. } => {
                let name = lobby.bot_at(i).name;
                lobby.stock.name(i).or_else(|| drafted(i)).map_or_else(|| name.into(), |deck| format!("{name}: {deck}"))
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
    /// One label per seat, in seat order: a human's display name or a bot's.
    /// Surfaced to spectators in [`crate::net::SpectatableInfo`].
    pub seat_labels: Vec<String>,
    /// Who may run bots: a remote bot whose runner drops falls back to its
    /// own kind on the server only if the server runs bots.
    pub bot_policy: BotPolicy,
    /// What to keep for its players to play again.
    table: Table,
    /// They keep the token they have, throughout a tournament; and whoever isn't
    /// there has to come back with it.
    keep_tokens: bool,
}

/// How long a table is kept after its match for the first of its players to
/// come back to ([`ClientMsg::PlayAgain`]).
const KEEP_TABLE_FOR: Duration = Duration::from_secs(10 * 60);
/// How long the first one back finds the others' seats held for them, and a
/// player who drops between two games of a match their own.
pub const HOLD_SEAT_FOR: Duration = Duration::from_secs(3 * 60);

/// A table whose match has started, as it was then.
struct Table {
    name: String,
    code: String,
    format: LobbyFormat,
    settings: TableSettings,
    cube: Option<Arc<OwnCube>>,
    seats: Vec<TableSeat>,
    /// When its match was over; `None` while it is being played.
    ended: Option<Instant>,
    /// The best-of-three match it is a game of, unless that is over too.
    series: Option<Series>,
    /// What its players drafted to play it, or are drafting still if it is of
    /// a server that went down ([`SavedTable`]).
    draft: Option<TableDraft>,
    /// The tournament at it, if it is of a server that went down.
    event: Option<Event>,
    /// The tournament it is a duel of. Its players go back to that after it.
    duel_of: Option<DuelOf>,
    /// It was put aside before (`rest`), and no game has begun at it since.
    kept: bool,
    /// While its match is being played, when nothing about it changes: what
    /// there is to write down.
    text: OnceCell<Option<String>>,
}

enum TableSeat {
    Player(Regular),
    /// `runner`: the seat of the player whose client ran it.
    Bot { kind: BotKind, runner: Option<usize> },
}

/// A [`Table`] with a match being played, or where something goes on: a match
/// between two games of it, a draft, or decks being built. As it is written down
/// for the server's next run ([`LobbyOptions::save_dir`]).
#[derive(Serialize, Deserialize)]
struct SavedTable {
    name: String,
    code: String,
    format: LobbyFormat,
    settings: TableSettings,
    /// Its own cube's name and list.
    #[serde(default)]
    cube: Option<(String, String)>,
    seats: Vec<SavedSeat>,
    /// Whether its match is being played: the one its players have the same
    /// tokens in (`game_record::Journal`).
    #[serde(default)]
    playing: bool,
    #[serde(default)]
    series: Option<SavedSeries>,
    draft: Option<Saved>,
    #[serde(default)]
    event: Option<SavedEvent>,
    #[serde(default)]
    duel_of: Option<DuelOf>,
    #[serde(default)]
    kept: bool,
}

#[derive(Serialize, Deserialize)]
enum SavedSeat {
    Player {
        token: String,
        name: String,
        /// The deck they brought and what it is called.
        #[serde(default)]
        deck: Option<(String, String)>,
    },
    Bot { kind: BotKind, runner: Option<usize> },
}

impl SavedTable {
    /// `None` if what was written before is to stay.
    fn new(
        table: &Table,
        series: Option<&Series>,
        draft: Option<&TableDraft>,
        event: Option<&Event>,
        now: Instant,
    ) -> Option<Self> {
        let seats = table.seats.iter().map(|s| match s {
            TableSeat::Player(who) => SavedSeat::Player {
                token: who.token.clone(),
                name: who.name.clone(),
                deck: who.deck.as_ref().map(|deck| (deck.list(), deck.label.clone())),
            },
            TableSeat::Bot { kind, runner } => SavedSeat::Bot { kind: *kind, runner: *runner },
        });
        let draft = match draft {
            Some(draft) => Some(draft.save(now, table.kept)?),
            None => None,
        };
        Some(Self {
            name: table.name.clone(),
            code: table.code.clone(),
            format: table.format,
            settings: table.settings,
            cube: table.cube.as_ref().map(|cube| (cube.name.clone(), cube.list())),
            seats: seats.collect(),
            playing: table.ended.is_none(),
            series: series.map(Series::save),
            draft,
            event: event.map(Event::save),
            duel_of: table.duel_of.clone(),
            kept: table.kept,
        })
    }

    /// The table, for the first of its players to come back to from `now` on,
    /// unless its match is being played.
    fn restore(self, now: Instant) -> Option<Table> {
        let cube = match &self.cube {
            Some((name, list)) => Some(Arc::new(OwnCube::read(name, list).ok()?.0)),
            None => None,
        };
        let draft = match &self.draft {
            Some(draft) => {
                Some(TableDraft::restore(draft, self.format, cube.as_deref(), self.settings, self.seats.len(), now)?)
            }
            None => None,
        };
        let series = match &self.series {
            Some(series) => Some(Series::restore(series).filter(|_| self.seats.len() == 2)?),
            None => None,
        };
        let event = match self.event {
            Some(event) => Some(Event::restore(event).filter(|e| e.names.len() == self.seats.len())?),
            None => None,
        };
        let seats = self.seats.into_iter().map(|s| match s {
            SavedSeat::Player { token, name, deck } => {
                let deck = deck.and_then(|(list, label)| read_deck(self.format, self.settings, &list, &label).ok().flatten());
                TableSeat::Player(Regular { token, name, deck })
            }
            SavedSeat::Bot { kind, runner } => TableSeat::Bot { kind, runner },
        });
        Some(Table {
            name: self.name,
            code: self.code,
            format: self.format,
            settings: self.settings,
            cube,
            seats: seats.collect(),
            ended: (!self.playing).then_some(now),
            series,
            draft,
            event,
            duel_of: self.duel_of,
            kept: self.kept,
            text: OnceCell::new(),
        })
    }
}

impl Table {
    fn knows(&self, token: &str) -> bool {
        self.seats.iter().any(|s| matches!(s, TableSeat::Player(who) if who.token == token))
    }

    /// What to keep of it ([`game_of`]).
    fn game(&self, turn: u32) -> Option<aside::Game> {
        game_of(self, self.series.as_ref(), self.draft.as_ref(), self.event.as_ref(), turn)
    }
}

/// Result of applying one command: messages to deliver, plus an optional match
/// to start. Kept data-only so [`LobbyManager`] stays I/O-free and testable.
#[derive(Default)]
pub struct LobbyOutcome {
    pub sends: Vec<(ConnId, ServerMsg)>,
    pub start: Option<StartMatch>,
    /// The duels of a tournament's round.
    pub duels: Vec<StartMatch>,
    /// The lobbies to put aside.
    rest: Vec<u64>,
}

impl LobbyOutcome {
    fn append(&mut self, other: Self) {
        self.sends.extend(other.sends);
        self.duels.extend(other.duels);
        self.rest.extend(other.rest);
        self.start = self.start.take().or(other.start);
    }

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
    /// Connection → its player's portrait, playmat and card backs, if they
    /// aren't the usual ones (`SetLook`).
    conn_look: HashMap<ConnId, Look>,
    /// Connection → recent command timestamps inside [`FLOOD_WINDOW`]
    /// (the sliding-window flood gate behind [`Self::note_command`]).
    conn_cmd_times: HashMap<ConnId, Vec<Instant>>,
    /// Connection → how much it has said at its table lately.
    conn_pace: HashMap<ConnId, talk::Pace>,
    next_id: u64,
    /// The tables of the matches being played or just over, by match.
    tables: HashMap<u64, Table>,
    /// Who plays an older version, by the protocol it speaks: there are tables
    /// it can't play at.
    older: HashMap<ConnId, u32>,
    /// Who someone waiting for players has last heard is around
    /// ([`ServerMsg::Around`]).
    around: HashMap<ConnId, Vec<String>>,
    /// The codes of the games that were put aside here.
    aside: Vec<String>,
    /// Whether there is somewhere to put them.
    keeps: bool,
    /// Who may run bot seats.
    pub bot_policy: BotPolicy,
    /// The server's own [`TableSettings::move_seconds`], for a host who
    /// doesn't set one; `0` for none.
    pub move_seconds: u16,
}

impl LobbyManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new connection arrived and is browsing. Greets it with the current
    /// lobby list.
    pub fn register(&mut self, conn: ConnId) -> LobbyOutcome {
        self.conns.insert(conn);
        self.conn_name.entry(conn).or_insert_with(|| NOBODY.to_string());
        let mut out = LobbyOutcome::default();
        out.send(conn, self.lobby_list_msg());
        out
    }

    /// Display name for `conn`, defaulting to "Player".
    fn name_of(&self, conn: ConnId) -> String {
        self.conn_name.get(&conn).cloned().unwrap_or_else(|| NOBODY.to_string())
    }

    /// Apply one client message from `conn`. Non-lobby messages (game actions
    /// while still browsing, etc.) are ignored.
    pub fn handle(&mut self, conn: ConnId, msg: ClientMsg) -> LobbyOutcome {
        let changes = matches!(
            msg,
            ClientMsg::AddBotToLobby
                | ClientMsg::RemoveBotFromLobby
                | ClientMsg::ConfigureBot { .. }
                | ClientMsg::SetLobbyDeck { .. }
                | ClientMsg::SetCube { .. }
                | ClientMsg::NewDraft
        );
        if let Some(why) = self.settled(conn).filter(|_| changes) {
            let mut out = LobbyOutcome::default();
            out.send(conn, why);
            return out;
        }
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
            ClientMsg::SetLook { look } => {
                match look.known() {
                    plain if plain.is_plain() => _ = self.conn_look.remove(&conn),
                    look => _ = self.conn_look.insert(conn, look),
                }
                let mut out = LobbyOutcome::default();
                if let Some(at) = self.conn_lobby.get(&conn) {
                    self.notify_members(*at, &mut out);
                }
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
            ClientMsg::RemoveFromLobby { slot, name } => self.remove_seat(conn, slot, name.as_deref()),
            ClientMsg::PlayAgain { token } => self.play_again(conn, &token, Instant::now()),
            ClientMsg::StartLobby => self.start_lobby(conn),
            ClientMsg::LeaveLobby => self.leave(conn),
            ClientMsg::SetLobbyDeck { decklist, name } => self.set_deck(conn, &decklist, &name),
            ClientMsg::NextGame { ready, go_first } => self.next_game(conn, ready, Some(go_first)),
            ClientMsg::Sideboard { decklist } => self.sideboard(conn, &decklist),
            ClientMsg::DeckSoFar { decklist } => self.deck_so_far(conn, &decklist),
            ClientMsg::DraftPick { pick, card, also } => self.draft_pick(conn, pick, card, also, Instant::now()),
            ClientMsg::NewDraft => self.new_draft(conn),
            ClientMsg::WinOdds { show } => self.show_odds(conn, show),
            ClientMsg::SetCube { name, list } => self.set_cube(conn, &name, &list),
            ClientMsg::ConfigureBot { slot, kind, run_here } => self.configure_bot(conn, slot, kind, run_here),
            // `Resume` / spectate commands are handled by the driver (they need
            // the channel + running-match registry, not lobby state); they
            // never reach the manager. Game traffic from a browsing connection
            // is ignored.
            // Lobby-phase chat: relayed to the sender's lobby-mates.
            ClientMsg::Chat { text } => self.chat(conn, &text),
            ClientMsg::Invite { name } => self.invite(conn, &name),
            ClientMsg::PutAside { yes } => self.ask_aside(conn, yes, Instant::now()),
            // The transport answers the connection's own messages.
            ClientMsg::Hello { .. }
            | ClientMsg::Pong { .. }
            | ClientMsg::Resume { .. }
            | ClientMsg::TakeUp { .. }
            | ClientMsg::BotDeals { .. }
            | ClientMsg::HandOver { .. }
            | ClientMsg::ListSpectatable
            | ClientMsg::SpectateMatch { .. }
            | ClientMsg::TakeSeat { .. }
            | ClientMsg::SubmitAction(_)
            | ClientMsg::SubmitAuto(_)
            | ClientMsg::RequestUndo { .. }
            | ClientMsg::RespondUndo { .. }
            | ClientMsg::VoteForBot { .. }
            | ClientMsg::Here
            | ClientMsg::Point { .. }
            | ClientMsg::OfferDeal { .. }
            | ClientMsg::AnswerDeal { .. }
            | ClientMsg::RequestHint
            | ClientMsg::CompareOptions
            | ClientMsg::AskWhy { .. }
            | ClientMsg::RepeatLoop { .. }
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
    /// needed) and forget it. In the middle of a match or a draft the seat is
    /// held.
    pub fn disconnect(&mut self, conn: ConnId) -> LobbyOutcome {
        self.conn_cmd_times.remove(&conn);
        self.conn_pace.remove(&conn);
        self.older.remove(&conn);
        self.around.remove(&conn);
        let mut out = match self.hold_seat(conn, Instant::now()) {
            Some(out) => out,
            None => self.remove_from_lobby(conn),
        };
        self.conns.remove(&conn);
        self.conn_name.remove(&conn);
        self.conn_look.remove(&conn);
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
        let settings = self.tidy(settings, format, 0);
        let seats = vec![Slot::Human { conn, name: self.name_of(conn), deck: None, token: None }];
        let id = self.open(name, format, None, settings, self.new_code(), seats);
        self.conn_lobby.insert(conn, id);
        self.notify_members(id, &mut out);
        // No auto-start: a lobby only begins when the host explicitly starts it
        // (`StartLobby`), even once it's full.
        self.push_browser_list(&mut out);
        out
    }

    /// Put up a lobby with these seats taken.
    fn open(
        &mut self,
        name: String,
        format: LobbyFormat,
        cube: Option<Arc<OwnCube>>,
        settings: TableSettings,
        code: String,
        seats: Vec<Slot>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let (state, stock) = build_lobby_state(format, cube.as_deref(), settings);
        let (regulars, removed) = (Vec::new(), Vec::new());
        self.lobbies.push(Lobby {
            id,
            name,
            format,
            settings,
            cube,
            code,
            seats,
            regulars,
            removed,
            between: None,
            draft: None,
            event: None,
            duel_of: None,
            state,
            stock,
            odds_for: Vec::new(),
            aside: Aside::default(),
            kept: false,
            waits: false,
            empty_since: None,
        });
        id
    }

    /// The settings a table of `format` gets when its host asks for `asked`.
    /// `had`: the seats it had to choose before, or 0.
    fn tidy(&self, asked: TableSettings, format: LobbyFormat, had: u8) -> TableSettings {
        let sealed = format == LobbyFormat::Sealed;
        let commander = format == LobbyFormat::Commander;
        let kind = if commander { asked.kind } else { CommanderKind::default() };
        // There is no other way to a deck for it, and no other kind has one.
        let drafts_pod = kind == CommanderKind::Draft;
        let draft = drafts_pod || asked.draft && draft_table::drafts(format);
        let style = if draft && !drafts_pod { asked.style } else { DraftStyle::default() };
        let momir = format == LobbyFormat::Momir;
        let tournament = asked.tournament && !commander && !momir;
        let fits = !tournament && (commander || asked.variant.for_limited());
        let limited = |variant: Variant| {
            let (all, drafting) = (variant.limited_seats(), style.seats());
            *all.start().max(drafting.start())..=*all.end().min(drafting.end())
        };
        // Some take more, or fewer, than can draft that way.
        let fits = fits && (!style.takes_turns() || !limited(asked.variant).is_empty());
        let variant = if fits { asked.variant } else { Variant::None };
        let sizes = match commander {
            true => variant.seats(),
            false if style.takes_turns() => limited(variant),
            false => variant.limited_seats(),
        };
        // Whoever is on their own against a Horde needs no table for it.
        let sizes = (*sizes.start()).max(2)..=*sizes.end();
        let usual = if commander { USUAL_POD.clamp(*sizes.start(), *sizes.end()) } else { *sizes.start() };
        let seats = match asked.seats.into() {
            // There are no other sizes, so the next one up.
            asked if tournament => {
                let asked = if asked == 0 { usize::from(had) } else { asked };
                event::SEATS.into_iter().find(|n| usize::from(*n) >= asked).unwrap_or(event::SEATS[2]).into()
            }
            0 if had == 0 => usual,
            0 => usize::from(had).clamp(*sizes.start(), *sizes.end()),
            n => n.clamp(*sizes.start(), *sizes.end()),
        } as u8;
        // More than can draft that way are in a pod.
        let style = if style.seats().contains(&seats.into()) { style } else { DraftStyle::default() };
        let lead = match variant {
            Variant::Archenemy if asked.lead <= seats => asked.lead,
            Variant::Emperor => asked.lead.clamp(1, seats),
            Variant::TwoHeadedGiant => asked.lead.clamp(2, seats),
            Variant::Horde if usize::from(asked.lead) <= variant.leads(0) => asked.lead,
            _ => 0,
        };
        // Under ten seconds nobody could read a card.
        let move_seconds = match asked.move_seconds {
            0 => self.move_seconds,
            n => n.clamp(10, 3600),
        };
        let duel = seats == 2 && !commander && !momir && variant != Variant::Horde;
        let best_of_three = asked.best_of_three && (tournament || duel);
        let set = match asked.set {
            set if drafts_pod => SealedSet::Printed(crate::command_draft::set(set.code())),
            _ if !sealed => Default::default(),
            SealedSet::Printed(code) if crate::boosters::of(code).is_none() => Default::default(),
            // An older version can't tell that they draft it.
            set if draft => SealedSet::Printed(set.code()),
            set => set,
        };
        let build_minutes = if draft || sealed { asked.build_minutes.min(MOST_BUILD_MINUTES) } else { 0 };
        let cards = if format == LobbyFormat::Constructed { asked.cards } else { Default::default() };
        // The other packs have none.
        let no_universes_beyond = asked.no_universes_beyond
            && !drafts_pod
            && matches!(format, LobbyFormat::Constructed | LobbyFormat::Commander | LobbyFormat::Cube | LobbyFormat::Momir);
        let max_bracket = match asked.max_bracket {
            _ if kind != CommanderKind::Commander || !commander => 0,
            1 => 2,
            n @ 2..bracket::HIGHEST => n,
            _ => 0,
        };
        TableSettings {
            seats,
            move_seconds,
            best_of_three,
            draft,
            set,
            build_minutes,
            no_universes_beyond,
            max_bracket,
            cards,
            variant,
            lead,
            tournament,
            kind,
            style,
            house: asked.house.tidy(kind.commander_damage().is_some() && commander),
            ..asked
        }
    }

    /// A lobby code no table has, open or being played at.
    fn new_code(&self) -> String {
        loop {
            let code = crate::invite::lobby_code(random_u64());
            let open = self.lobbies.iter().map(|l| &l.code);
            let mut taken = open.chain(self.tables.values().map(|t| &t.code)).chain(&self.aside);
            if !taken.any(|c| *c == code) {
                return code;
            }
        }
    }

    /// `ConfigureLobby`: the host changes the table's settings.
    fn configure(&mut self, conn: ConnId, settings: TableSettings) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let at = self.lobbies.iter().position(|l| l.id == lobby_id).expect("host_lobby names a live lobby");
        let was = self.lobbies[at].settings;
        // The seats of a draft that has begun are those it has, and so are the
        // cards. So are those of a match.
        let begun = self.lobbies[at].draft.is_some();
        let playing = begun || self.lobbies[at].between.is_some();
        // A tournament and its duels are what they began as.
        let settled = self.lobbies[at].event_on() || self.lobbies[at].duel_of.is_some();
        let TableSettings { allow_cheats, private, move_seconds, .. } = settings;
        let settings = if settled { TableSettings { allow_cheats, private, move_seconds, ..was } } else { settings };
        let settings = TableSettings {
            tournament: if begun { was.tournament } else { settings.tournament },
            seats: if begun { was.seats } else { settings.seats },
            draft: if begun { was.draft } else { settings.draft },
            set: if begun { was.set } else { settings.set },
            style: if begun { was.style } else { settings.style },
            kind: if playing { was.kind } else { settings.kind },
            no_universes_beyond: if playing { was.no_universes_beyond } else { settings.no_universes_beyond },
            cards: if playing { was.cards } else { settings.cards },
            ..settings
        };
        let settings = if settled { settings } else { self.tidy(settings, self.lobbies[at].format, was.seats) };
        let lobby = &mut self.lobbies[at];
        let bans = |s: TableSettings| (s.no_universes_beyond, s.max_bracket, s.cards, s.kind);
        let dealt = |s: TableSettings| (s.seats, s.draft, s.tournament, bans(s));
        if dealt(settings) != dealt(was)
            && let Err(message) = lobby.resize(settings)
        {
            out.send(conn, ServerMsg::LobbyError { message });
            return out;
        }
        lobby.settings = settings;
        if bans(settings) != bans(was) {
            for (theirs, why) in lobby.take_banned_decks() {
                let message = format!("{why}. Choose another, or play the one you are dealt");
                out.send(theirs, ServerMsg::LobbyError { message });
            }
        }
        if let Some(TableDraft::Built(built)) = &mut lobby.draft
            && settings.build_minutes != was.build_minutes
        {
            let now = Instant::now();
            built.limit(build_limit(settings), now);
            if lobby.waits {
                built.pause(now);
            }
        }
        if !settings.best_of_three {
            lobby.between = None;
        }
        if settings != was {
            self.notify_members(lobby_id, &mut out);
            self.push_browser_list(&mut out);
        }
        out
    }

    /// `SetCube`: the host brings a cube, or puts it away again.
    fn set_cube(&mut self, conn: ConnId, name: &str, list: &str) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).expect("host_lobby names a live lobby");
        if let Err(message) = lobby.set_cube(name, list) {
            out.send(conn, ServerMsg::LobbyError { message });
            return out;
        }
        self.notify_members(lobby_id, &mut out);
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
        lobby.seats.push(Slot::Bot { kind: BotKind::default(), runner, instead_of: None });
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
        if !self.conn_pace.entry(conn).or_default().allows(Instant::now()) {
            out.send(conn, ServerMsg::LobbyError { message: talk::TOO_FAST.into() });
            return out;
        }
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

    /// Who is on the server and at no table, by name, but for those who haven't
    /// given one.
    fn browsing(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .conns
            .iter()
            .filter(|c| !self.conn_lobby.contains_key(c))
            .filter(|c| self.older.get(c).is_none_or(|protocol| *protocol >= 12))
            .filter_map(|c| self.conn_name.get(c).filter(|name| *name != NOBODY).cloned())
            .collect();
        names.sort_unstable();
        names.dedup();
        names.truncate(MOST_AROUND);
        names
    }

    /// Tell everyone at a table with a free seat who could sit there, where that
    /// is news ([`ServerMsg::Around`]).
    fn tell_who_is_around(&mut self, out: &mut LobbyOutcome) {
        if self.conn_lobby.is_empty() {
            return;
        }
        let names = self.browsing();
        for lobby in &self.lobbies {
            let free = lobby.draft.is_none() && lobby.seats.len() < lobby.capacity();
            let names = if free { &names[..] } else { &[] };
            for conn in lobby.members() {
                let heard = self.around.entry(conn).or_default();
                if *heard != names {
                    *heard = names.to_vec();
                    out.send(conn, ServerMsg::Around { names: names.to_vec() });
                }
            }
        }
    }

    /// `Invite`: whoever goes by `name` and is at no table hears of the sender's.
    fn invite(&mut self, conn: ConnId, name: &str) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby) = self.conn_lobby.get(&conn).and_then(|id| self.lobbies.iter().find(|l| l.id == *id)) else {
            out.send(conn, ServerMsg::LobbyError { message: "not in a lobby".into() });
            return out;
        };
        if !self.conn_pace.entry(conn).or_default().allows(Instant::now()) {
            out.send(conn, ServerMsg::LobbyError { message: talk::TOO_FAST.into() });
            return out;
        }
        let guests: Vec<ConnId> = self
            .conns
            .iter()
            .copied()
            .filter(|c| !self.conn_lobby.contains_key(c) && self.conn_name.get(c).is_some_and(|n| n == name))
            .collect();
        if guests.is_empty() {
            let message = format!("{name} isn't looking for a game any more");
            out.send(conn, ServerMsg::LobbyError { message });
        }
        for guest in guests {
            let info = lobby.info(self.bot_policy, &self.conn_look, None);
            let (by, code) = (self.name_of(conn), lobby.code.clone());
            out.send(guest, ServerMsg::Invited { by, code, lobby: info });
        }
        out
    }

    /// Remove the most-recently-added bot seat (host-only).
    fn remove_bot(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).unwrap();
        if lobby.draft.is_some() {
            out.send(conn, bot_stays(lobby.settings));
            return out;
        }
        if let Some(pos) = lobby.seats.iter().rposition(|s| matches!(s, Slot::Bot { .. })) {
            lobby.seats.remove(pos);
            lobby.between = None;
            self.notify_members(lobby_id, &mut out);
            self.push_browser_list(&mut out);
        }
        out
    }

    /// `RemoveFromLobby`: the host takes whoever is in seat `slot` off the
    /// table, if that is still the player called `name` or, for `None`, a bot.
    fn remove_seat(&mut self, conn: ConnId, slot: usize, name: Option<&str>) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).expect("host_lobby names a live lobby");
        let there = match lobby.seats.get(slot) {
            Some(Slot::Human { name, .. }) => Some(Some(name.as_str())),
            Some(Slot::Held { who, .. }) => Some(Some(who.name.as_str())),
            Some(Slot::Bot { .. }) => Some(None),
            None => None,
        };
        if there != Some(name) {
            out.send(conn, ServerMsg::LobbyError { message: "the seats just changed: try again".into() });
            return out;
        }
        match lobby.seats[slot] {
            Slot::Human { conn: own, .. } if own == conn => {
                out.send(conn, ServerMsg::LobbyError { message: "that is your own seat: leave the table instead".into() });
            }
            Slot::Human { conn: gone, .. } => {
                lobby.removed.push(gone);
                out = self.remove_from_lobby(gone);
                self.push_browser_list(&mut out);
                // After the list, which is what puts them back among the games.
                out.send(gone, ServerMsg::LobbyError { message: "the host took you off the table".into() });
            }
            Slot::Bot { .. } | Slot::Held { .. } if lobby.duel_of.is_some() => {
                let message = "they lose the match if they aren't back in a few minutes".into();
                out.send(conn, ServerMsg::LobbyError { message });
            }
            Slot::Held { .. } if lobby.event.as_ref().is_some_and(|e| e.plays(slot)) => {
                out.send(conn, ServerMsg::LobbyError { message: "they are playing for the tournament".into() });
            }
            Slot::Bot { .. } if lobby.seats_stay() => {
                out.send(conn, bot_stays(lobby.settings));
            }
            Slot::Held { .. } if lobby.seats_stay() => {
                // It would have waited for them, so they may be back.
                let back = lobby.waits;
                self.give_to_bot(lobby_id, slot, back, &mut out);
                self.notify_members(lobby_id, &mut out);
            }
            Slot::Bot { .. } | Slot::Held { .. } => {
                lobby.seats.remove(slot);
                lobby.between = None;
                self.notify_members(lobby_id, &mut out);
                self.push_browser_list(&mut out);
            }
        }
        out
    }

    /// `PlayAgain`: `conn`, whose last match gave them `token`, goes back to
    /// its table: the seat held for them, or an open one if that took them
    /// too long. The first one back sets the table again.
    fn play_again(&mut self, conn: ConnId, token: &str, now: Instant) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let refuse = |out: &mut LobbyOutcome, message: &str| {
            out.send(conn, ServerMsg::LobbyError { message: message.into() });
        };
        if self.conn_lobby.contains_key(&conn) {
            refuse(&mut out, "already in a lobby");
            return out;
        }
        // Whoever comes back may do so before their last connection is missed.
        let last = self.lobbies.iter().flat_map(|l| &l.seats).find_map(|s| match s {
            Slot::Human { conn, token: Some(theirs), .. } if theirs == token => Some(*conn),
            _ => None,
        });
        if let Some(last) = last {
            self.hold_seat(last, now);
        }
        let name = self.name_of(conn);
        let held = |s: &Slot| {
            matches!(s, Slot::Held { who, .. } | Slot::Bot { instead_of: Some(who), .. } if who.token == token)
        };
        let known = Some(token.to_string());
        // Someone in a tournament has a seat in their duel and one at its table: the duel
        // is first.
        let seats = self.lobbies.iter().enumerate().filter_map(|(at, l)| Some((at, l.seats.iter().position(held)?)));
        let found = seats.max_by_key(|(at, _)| self.lobbies[*at].duel_of.is_some());
        let duel = self.tables.values().any(|t| t.duel_of.is_some() && t.knows(token));
        let lobby_id = if let Some((at, slot)) = found.filter(|_| !duel) {
            let lobby = &mut self.lobbies[at];
            if let Slot::Held { who, .. } | Slot::Bot { instead_of: Some(who), .. } = &mut lobby.seats[slot] {
                lobby.seats[slot] = Slot::Human { conn, name, deck: who.deck.take(), token: known };
            }
            if let (1, Some(draft)) = (lobby.human_count(), &mut lobby.draft) {
                draft.wait_for_player(now);
            }
            // The bot a dropped player ran is theirs still.
            let here = lobby.members();
            for s in &mut lobby.seats {
                if let Slot::Bot { runner: Some(runner), .. } = s
                    && !here.contains(runner)
                {
                    *runner = conn;
                }
            }
            lobby.id
        } else if let Some((lobby, i)) =
            self.lobbies.iter_mut().find_map(|l| l.regulars.iter().position(|r| r.token == token).map(|i| (l, i)))
        {
            if lobby.seats.len() >= lobby.capacity() {
                refuse(&mut out, "someone else has your seat at that table now");
                return out;
            }
            let who = lobby.regulars.remove(i);
            lobby.seats.push(Slot::Human { conn, name, deck: who.deck, token: known });
            lobby.id
        } else {
            let Some(match_id) = self.tables.iter().find(|(_, t)| t.knows(token)).map(|(id, _)| *id) else {
                refuse(&mut out, "that table is gone: the others left it or started without you");
                return out;
            };
            if self.tables[&match_id].ended.is_none() {
                refuse(&mut out, "that game is still being played");
                return out;
            }
            let mut table = self.tables.remove(&match_id).expect("just found");
            let between = table.series.take().map(Between::new);
            if let Some(draft) = &mut table.draft {
                draft.wait_for_player(now);
            }
            let mine = table.seats.iter().position(|s| matches!(s, TableSeat::Player(who) if who.token == token));
            let anyone = self.bot_policy.runner_for_new(conn).unwrap_or(None);
            let seats = table
                .seats
                .into_iter()
                .enumerate()
                .map(|(seat, s)| match s {
                    TableSeat::Player(who) if Some(seat) == mine => {
                        Slot::Human { conn, name: name.clone(), deck: who.deck, token: known.clone() }
                    }
                    TableSeat::Player(who) => Slot::Held { who, until: now + HOLD_SEAT_FOR },
                    TableSeat::Bot { kind, .. } if table.duel_of.is_some() => {
                        Slot::Bot { kind, runner: None, instead_of: None }
                    }
                    // One whose runner isn't back yet is the server's, or
                    // this player's.
                    TableSeat::Bot { kind, runner } => Slot::Bot {
                        kind,
                        runner: if runner.is_some() && runner == mine { Some(conn) } else { anyone },
                        instead_of: None,
                    },
                })
                .collect();
            let id = self.open(table.name, table.format, table.cube, table.settings, table.code, seats);
            let lobby = self.lobbies.last_mut().expect("just opened");
            (lobby.between, lobby.draft, lobby.duel_of) = (between, table.draft, table.duel_of);
            id
        };
        self.first_one_back(lobby_id, now);
        self.conn_lobby.insert(conn, lobby_id);
        self.notify_members(lobby_id, &mut out);
        if let Some(asked) = self.lobbies.iter().find(|l| l.id == lobby_id).and_then(|l| l.aside.stands()) {
            out.send(conn, ServerMsg::AsideAsked { asked: Some(asked) });
        }
        self.push_browser_list(&mut out);
        out
    }

    /// `conn` dropped at `now`: if something goes on at their table, keep their
    /// seat for them to come back to, as they do from a game.
    fn hold_seat(&mut self, conn: ConnId, now: Instant) -> Option<LobbyOutcome> {
        let lobby_id = *self.conn_lobby.get(&conn)?;
        let at = self.lobbies.iter().position(|l| l.id == lobby_id && l.goes_on())?;
        let until = now + self.patience(at);
        let lobby = &mut self.lobbies[at];
        let (seat, who) = lobby.seats.iter_mut().enumerate().find_map(|(seat, s)| match s {
            Slot::Human { conn: c, name, deck, token } if *c == conn => {
                Some((seat, Regular { token: token.clone()?, name: name.clone(), deck: deck.take() }))
            }
            _ => None,
        })?;
        lobby.seats[seat] = Slot::Held { who, until };
        lobby.not_ready(seat);
        self.conn_lobby.remove(&conn);
        let mut out = LobbyOutcome::default();
        self.notify_members(lobby_id, &mut out);
        Some(out)
    }

    /// A game ended at `now`, and its table can be played at again: for the
    /// next game, if it is one of a match that goes on. A `winner` of `None` is
    /// a game that broke off, which doesn't count.
    fn match_over(&mut self, match_id: u64, winner: Option<Option<usize>>, now: Instant) {
        let Some(table) = self.tables.get_mut(&match_id) else { return };
        table.ended = Some(now);
        if let (Some(series), Some(winner)) = (&mut table.series, winner) {
            series.standing = series.standing.after(winner);
        }
        table.series.take_if(|s| s.standing.winner().is_some());
    }

    /// The bots of a match that goes on trade cards for its next game, by what
    /// each seat's deck has `shown`.
    fn bots_sideboard(&mut self, match_id: u64, shown: &[series::Cards]) {
        let Some(Table { seats, series: Some(series), .. }) = self.tables.get_mut(&match_id) else { return };
        for (seat, s) in seats.iter().enumerate() {
            if let (TableSeat::Bot { .. }, Some(theirs)) = (s, shown.get(1 - seat)) {
                series.decks[seat] = sideboard::trade(&series.decks[seat], theirs);
            }
        }
    }

    /// `NextGame`: whether `conn` is ready for the next game at their table,
    /// which starts once everyone is.
    fn next_game(&mut self, conn: ConnId, ready: bool, go_first: Option<bool>) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some((lobby, seat)) = self.before_a_game(conn, &mut out) else { return out };
        if let Some(event) = lobby.event.as_mut().filter(|e| !e.over()) {
            event.ready[seat] = ready;
            let (lobby_id, all_ready) = (lobby.id, lobby.all_ready());
            if all_ready {
                self.maybe_start(lobby_id, &mut out);
            } else {
                self.notify_members(lobby_id, &mut out);
            }
            return out;
        }
        // Then everyone is, as soon as they have a deck.
        if matches!(&lobby.draft, Some(TableDraft::Built(built)) if built.time_is_up()) {
            return out;
        }
        if let Some(TableDraft::Built(built)) = &lobby.draft
            && !built.has_deck(seat)
        {
            out.send(conn, ServerMsg::LobbyError { message: "build a deck from your pool first".into() });
            return out;
        }
        if let Some(between) = &mut lobby.between {
            between.ready[seat] = ready;
            if let Some(go_first) = go_first.filter(|_| between.series.standing.chooses == seat) {
                between.goes_first = go_first;
            }
        } else if let Some(TableDraft::Built(built)) = &mut lobby.draft {
            built.ready[seat] = ready;
        }
        let (lobby_id, all_ready) = (lobby.id, lobby.all_ready());
        if all_ready {
            self.maybe_start(lobby_id, &mut out);
            self.push_browser_list(&mut out);
        } else {
            self.notify_members(lobby_id, &mut out);
        }
        out
    }

    /// `Sideboard`: `conn` plays on with the same cards, divided like this.
    fn sideboard(&mut self, conn: ConnId, text: &str) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some((lobby, seat)) = self.before_a_game(conn, &mut out) else { return out };
        let (id, format, settings) = (lobby.id, lobby.format, lobby.settings);
        if lobby.event_on() {
            out.sends.extend(self.settled(conn).map(|why| (conn, why)));
            return out;
        }
        let drafted = |series: &Series| !series.is_constructed();
        let changed = match (&mut lobby.between, &mut lobby.draft) {
            // What was built stays as it is for the match after this one.
            (Some(between), draft) if draft.is_some() || drafted(&between.series) => {
                let deck = &mut between.series.decks[seat];
                draft_table::rebuilt(deck, text, false).map(|new| *deck = new)
            }
            (Some(between), _) => {
                let deck = &mut between.series.decks[seat];
                let traded = read_deck(format, settings, text, "").and_then(|read| {
                    let new = read.map(|d| series::Deck::new(&d.main, &d.side));
                    new.filter(|new| new.same_cards(deck))
                        .ok_or("that isn't the deck and sideboard you began this match with".into())
                });
                traded.map(|new| *deck = new)
            }
            // It has what they had done of this one by then.
            (None, Some(TableDraft::Built(built))) if built.time_is_up() => Ok(()),
            (None, Some(TableDraft::Built(built))) => built.submit(seat, text),
            (None, _) => Ok(()),
        };
        match changed {
            Ok(()) => self.notify_members(id, &mut out),
            Err(message) => out.send(conn, ServerMsg::LobbyError { message }),
        }
        out
    }

    /// `DeckSoFar`: what `conn` has to come back to, and what to finish for
    /// them when time is up. Nobody is told.
    fn deck_so_far(&mut self, conn: ConnId, text: &str) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        // Sent as the host put the decks away, it is nobody's fault.
        let Some((lobby, seat)) = self.before_a_game(conn, &mut LobbyOutcome::default()) else { return out };
        if let (None, Some(TableDraft::Built(built))) = (&lobby.between, &mut lobby.draft)
            && let Err(message) = built.begin(seat, text)
        {
            out.send(conn, ServerMsg::LobbyError { message });
        }
        out
    }

    /// The lobby where `conn` is before a game that waits for everyone to be
    /// ready, and their seat; or say that they aren't.
    fn before_a_game(&mut self, conn: ConnId, out: &mut LobbyOutcome) -> Option<(&mut Lobby, usize)> {
        let at = self.conn_lobby.get(&conn).copied();
        let found = self.lobbies.iter_mut().filter(|l| Some(l.id) == at && l.readies()).find_map(|l| {
            let seat = l.seats.iter().position(|s| matches!(s, Slot::Human { conn: c, .. } if *c == conn))?;
            Some((l, seat))
        });
        if found.is_none() {
            out.send(conn, ServerMsg::LobbyError { message: "there is no match going on at your table".into() });
        }
        found
    }

    /// The match at `lobby_id`, if it is between two games of one, is over
    /// because of `why`: tell whoever is left.
    fn end_match(&mut self, lobby_id: u64, why: String, out: &mut LobbyOutcome) {
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else { return };
        if lobby.between.take().is_some() {
            for conn in lobby.members() {
                out.send(conn, ServerMsg::LobbyError { message: format!("{why}, so the match is over") });
            }
        }
    }

    /// Open the seats that were held long enough, or in a draft give them to
    /// bots, and forget the tables nobody came back to.
    fn expire(&mut self, now: Instant) -> LobbyOutcome {
        self.tables.retain(|_, t| t.duel_of.is_some() || t.ended.is_none_or(|ended| now < ended + KEEP_TABLE_FOR));
        let mut out = LobbyOutcome::default();
        let late = |s: &Slot| matches!(s, Slot::Held { until, .. } if *until <= now);
        let duels = self.lobbies.iter().filter(|l| l.duel_of.is_some());
        let gone: Vec<_> = duels.filter_map(|l| Some((l.id, l.seats.iter().position(late)?))).collect();
        for (id, slot) in gone {
            out.append(self.give_up(id, slot, "they didn't come back", now));
        }
        // A tournament waits for the first one back.
        let drafts = self.lobbies.iter().filter(|l| l.seats_stay() && !(l.event_on() && l.human_count() == 0));
        let gone: Vec<_> = drafts
            .flat_map(|l| l.seats.iter().enumerate().filter(|(_, s)| late(s)).map(|(slot, _)| (l.id, slot)))
            .collect();
        for &(id, slot) in &gone {
            self.give_to_bot(id, slot, true, &mut out);
            self.notify_members(id, &mut out);
        }
        if !gone.is_empty() {
            self.lobbies.retain(|l| l.seats.iter().any(|s| !matches!(s, Slot::Bot { .. })));
        }
        self.see_to_halls(now, &mut out);
        let mut opened = Vec::new();
        for lobby in self.lobbies.iter_mut().filter(|l| !l.event_on()) {
            while let Some(slot) = lobby.seats.iter().position(late) {
                if let Slot::Held { who, .. } = lobby.seats.remove(slot) {
                    opened.push((lobby.id, who.name.clone()));
                    lobby.regulars.push(who);
                }
            }
        }
        if !opened.is_empty() {
            for (id, name) in &opened {
                self.end_match(*id, format!("{name} didn't come back"), &mut out);
            }
            opened.dedup_by_key(|(id, _)| *id);
            for (id, _) in opened {
                self.notify_members(id, &mut out);
            }
            // Those everyone had dropped from.
            self.lobbies.retain(|l| l.seats.iter().any(|s| !matches!(s, Slot::Bot { .. })));
            self.push_browser_list(&mut out);
        }
        out
    }

    /// Host requests an immediate start, filling every empty seat with a bot,
    /// and those held for players who aren't back.
    fn start_lobby(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).unwrap();
        if lobby.readies() {
            // An older client's way of saying so.
            return self.next_game(conn, true, None);
        }
        if lobby.seats_stay() || lobby.duel_of.is_some() {
            return out;
        }
        let away = lobby.seats.iter().any(|s| matches!(s, Slot::Held { .. }));
        if away || lobby.seats.len() < lobby.capacity() {
            let runner = match self.bot_policy.runner_for_new(conn) {
                Ok(runner) => runner,
                Err(message) => {
                    out.send(conn, ServerMsg::LobbyError { message: format!("{message}: fill the seats with players") });
                    return out;
                }
            };
            let bot = Slot::Bot { kind: BotKind::default(), runner, instead_of: None };
            for slot in &mut lobby.seats {
                if matches!(slot, Slot::Held { .. }) {
                    *slot = bot.clone();
                }
            }
            lobby.seats.resize(lobby.capacity(), bot);
        }
        if lobby.settings.draft || lobby.format == LobbyFormat::Sealed {
            self.start_draft(lobby_id, Instant::now(), &mut out);
        } else {
            self.maybe_start(lobby_id, &mut out);
        }
        self.push_browser_list(&mut out);
        out
    }

    /// Open the packs at a table whose seats are all taken, to draft from or for
    /// everyone's own Sealed pool. It is no longer one to join.
    fn start_draft(&mut self, lobby_id: u64, now: Instant, out: &mut LobbyOutcome) {
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else { return };
        let seats = lobby.seats.len();
        let picking = || Picking::new(lobby.format, lobby.cube.as_deref(), lobby.settings, seats, now);
        let (what, begun) = match lobby.settings.draft.then(picking).flatten() {
            Some(draft) => ("draft", TableDraft::Picking(draft)),
            None => ("table", TableDraft::Opening(Opening::new(lobby.settings.set, seats))),
        };
        let old = lobby.seats.iter().find_map(|s| match s {
            Slot::Human { conn, name, .. } if self.older.get(conn).is_some_and(|p| *p < 5) => Some(name.clone()),
            _ => None,
        });
        if let Some(name) = old {
            let message = format!("{name}'s version of the game is from before there were drafts: they have to update it");
            lobby.members().into_iter().for_each(|m| out.send(m, ServerMsg::LobbyError { message: message.clone() }));
            // The bots that filled it up are at the table already.
            return self.notify_members(lobby_id, out);
        }
        eprintln!("lobby: starting a {} {what} ({} players)", lobby.format.label(), lobby.human_count());
        lobby.draft = Some(begun);
        for s in &mut lobby.seats {
            if let Slot::Human { conn, token, .. } = s {
                let new = new_token();
                out.send(*conn, ServerMsg::SeatToken { token: new.clone() });
                *token = Some(new);
            }
        }
        self.notify_members(lobby_id, out);
    }

    /// `DraftPick`: what `conn` takes from the pack in front of them.
    fn draft_pick(&mut self, conn: ConnId, pick: u32, card: usize, also: Option<usize>, now: Instant) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let at = self.conn_lobby.get(&conn).copied();
        let Some(lobby) = self.lobbies.iter_mut().find(|l| Some(l.id) == at) else { return out };
        let seat = lobby.seats.iter().position(|s| matches!(s, Slot::Human { conn: c, .. } if *c == conn));
        let (Some(TableDraft::Picking(draft)), Some(seat)) = (&mut lobby.draft, seat) else { return out };
        // One that came as the packs moved on is answered with the new one.
        draft.take(seat, pick, card, also);
        let id = lobby.id;
        if !self.move_draft(id, now, &mut out) {
            self.show_draft(id, now, &mut out);
        }
        out
    }

    /// Pass the packs on at `lobby_id`, if nobody is waited for, or give the
    /// players their decks after the last, and tell them: whether either was so.
    fn move_draft(&mut self, lobby_id: u64, now: Instant, out: &mut LobbyOutcome) -> bool {
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else { return false };
        // With nobody there, it waits for the first one back.
        if lobby.human_count() == 0 {
            return false;
        }
        let limit = pick_limit(lobby.settings);
        let built = match &mut lobby.draft {
            Some(TableDraft::Picking(draft)) => draft.built(),
            Some(TableDraft::Opening(packs)) => packs.built(),
            _ => return false,
        };
        if let Some(mut built) = built {
            eprintln!("lobby: a {} table has its decks to build", lobby.format.label());
            built.start_clock(build_limit(lobby.settings), now);
            if lobby.waits {
                built.pause(now);
            }
            lobby.draft = Some(TableDraft::Built(built));
            let minutes = lobby.settings.build_minutes;
            let unaware = |conn: &ConnId| self.older.get(conn).is_some_and(|protocol| *protocol < 7);
            for conn in lobby.members().into_iter().filter(|conn| minutes > 0 && unaware(conn)) {
                let message = format!("there are {minutes} minutes to build the decks, and then the game starts");
                out.send(conn, ServerMsg::LobbyError { message });
            }
            self.notify_members(lobby_id, out);
            return true;
        }
        let Some(TableDraft::Picking(draft)) = &mut lobby.draft else { return false };
        if draft.over() || lobby.waits {
            return false;
        }
        let late = |draft: &Picking| limit.is_some_and(|limit| now >= draft.due(limit));
        let waits = |draft: &Picking| {
            lobby.seats.iter().enumerate().any(|(seat, s)| draft.open(seat) && match s {
                Slot::Human { .. } => !late(draft),
                Slot::Held { until, .. } => !late(draft) && now + HOLD_SEAT_FOR < *until + DROPPED_PICK,
                Slot::Bot { .. } => false,
            })
        };
        if waits(draft) {
            return false;
        }
        draft.pass(now);
        self.show_draft(lobby_id, now, out);
        true
    }

    /// See to the time limit for the decks at `lobby_id`. When it runs out they
    /// are finished, and then everyone is ready, or a bot has their seat.
    fn time_decks(&mut self, lobby_id: u64, now: Instant, out: &mut LobbyOutcome) {
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else { return };
        // With nobody there, it waits for the first one back.
        if lobby.human_count() == 0 {
            return;
        }
        let Some(TableDraft::Built(built)) = &mut lobby.draft else { return };
        match built.keep_time(now) {
            Limit::Open | Limit::Finishing => {}
            Limit::Up => {
                eprintln!("lobby: time is up for the decks of a {} table", lobby.format.label());
                let message = "time is up: decks that aren't done are being finished, and then the game starts";
                for conn in lobby.members() {
                    out.send(conn, ServerMsg::LobbyError { message: message.into() });
                }
                self.notify_members(lobby_id, out);
            }
            Limit::Done => {
                built.ready.fill(true);
                self.notify_members(lobby_id, out);
            }
            Limit::Over => {
                // Whoever has just come back is, too.
                built.ready.fill(true);
                let late = |s: &Slot| matches!(s, Slot::Held { until, .. } if now + HOLD_SEAT_FOR >= *until + DROPPED_PICK);
                if let Some(slot) = lobby.seats.iter().position(late) {
                    self.give_to_bot(lobby_id, slot, true, out);
                    self.notify_members(lobby_id, out);
                }
            }
        }
    }

    /// Show each player at `lobby_id` the draft, if there is one going on.
    fn show_draft(&self, lobby_id: u64, now: Instant, out: &mut LobbyOutcome) {
        let Some(lobby) = self.lobbies.iter().find(|l| l.id == lobby_id) else { return };
        let Some(TableDraft::Picking(draft)) = &lobby.draft else { return };
        let due = pick_limit(lobby.settings).filter(|_| !lobby.waits).map(|limit| draft.due(limit));
        let waiting = |seat: &usize| draft.open(*seat) && !matches!(lobby.seats[*seat], Slot::Bot { .. });
        let waiting: Vec<_> = (0..lobby.seats.len()).filter(waiting).collect();
        for (seat, s) in lobby.seats.iter().enumerate() {
            if let Slot::Human { conn, .. } = s {
                out.send(*conn, ServerMsg::Draft(Box::new(draft.view(seat, waiting.clone(), due, now))));
            }
        }
    }

    /// `NewDraft`: put the decks away and be a table to join and start a draft
    /// at again.
    fn new_draft(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.host_lobby(conn, &mut out) else { return out };
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).expect("host_lobby names a live lobby");
        if let Some(TableDraft::Built(_)) = lobby.draft {
            (lobby.draft, lobby.between) = (None, None);
            self.notify_members(lobby_id, &mut out);
            self.push_browser_list(&mut out);
        }
        out
    }

    /// Seat a bot for the player who is gone from `slot` of a table with a
    /// draft, for good or until they are `back`, and tell the others. It has
    /// their picks and their deck. Without bots the draft is over.
    fn give_to_bot(&mut self, lobby_id: u64, slot: usize, back: bool, out: &mut LobbyOutcome) {
        let policy = self.bot_policy;
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id && l.seats_stay()) else { return };
        let (name, instead_of) = match &lobby.seats[slot] {
            Slot::Human { name, .. } => (name.clone(), None),
            Slot::Held { who, .. } => (who.name.clone(), back.then(|| who.clone())),
            Slot::Bot { .. } => return,
        };
        let gone = if back { "didn't come back" } else { "left" };
        lobby.seats[slot] = Slot::Bot { kind: BotKind::default(), runner: None, instead_of };
        let here = lobby.members();
        let was_match = lobby.between.take().is_some();
        // Those of a tournament are the server's, whatever else it has.
        let runner = |host: &ConnId| if lobby.event_on() { Ok(None) } else { policy.runner_for_new(*host) };
        let message = match here.first().map(runner) {
            // They come back to a table to start a draft at.
            Some(Err(_)) => {
                lobby.draft = None;
                lobby.seats.remove(slot);
                format!("{name} {gone}, and this server has no bots to go on with")
            }
            heir => {
                if let (Slot::Bot { runner, .. }, Some(Ok(heir))) = (&mut lobby.seats[slot], heir) {
                    *runner = heir;
                }
                let over = if was_match { ", so the match is over. A bot has their deck now" } else { ": a bot has their seat now" };
                format!("{name} {gone}{over}")
            }
        };
        here.into_iter().for_each(|m| out.send(m, ServerMsg::LobbyError { message: message.clone() }));
    }

    /// The tables to write down at `now`, by code: those whose match is being
    /// played, and those where something goes on ([`Lobby::goes_on`]). One
    /// without its text is to stay as it was written before.
    fn to_save(&self, now: Instant) -> HashMap<String, Option<String>> {
        let text = |table: &Table, series: Option<&Series>, draft: Option<&TableDraft>, event: Option<&Event>| {
            let saved = SavedTable::new(table, series, draft, event, now)?;
            Some(serde_json::to_string(&saved).expect("lists and names"))
        };
        let open = self.lobbies.iter().filter(|l| l.goes_on()).map(|l| {
            let table = l.as_left(now);
            (l.code.clone(), text(&table, l.between.as_ref().map(|b| &b.series), l.draft.as_ref(), l.event.as_ref()))
        });
        let left = self.tables.values().filter_map(|t| {
            let text = || text(t, t.series.as_ref(), t.draft.as_ref(), None);
            let text = match t.ended {
                None => t.text.get_or_init(text).clone(),
                Some(_) if t.series.is_some() || t.draft.is_some() => text(),
                Some(_) => return None,
            };
            Some((t.code.clone(), text))
        });
        open.chain(left).collect()
    }

    /// What there is to do as time goes by: see to the seats held for someone,
    /// and to the drafts and decks that waited for them or for a slow player.
    pub fn tick(&mut self, now: Instant) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        self.see_to_rests(now, &mut out);
        out.append(self.expire(now));
        let drafts = self.lobbies.iter().filter(|l| l.draft.is_some() && !l.event_on());
        let ids: Vec<u64> = drafts.map(|l| l.id).collect();
        for id in ids {
            self.move_draft(id, now, &mut out);
            self.time_decks(id, now, &mut out);
            // The one who wasn't ready is gone. One match at a time: the next
            // tick starts another.
            let ready = |l: &Lobby| l.id == id && l.human_count() > 0 && l.all_ready();
            if out.start.is_none() && self.lobbies.iter().any(ready) {
                self.maybe_start(id, &mut out);
            }
        }
        self.tell_who_is_around(&mut out);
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
        let Some(Slot::Bot { kind: seat_kind, runner, .. }) = lobby.seats.get_mut(slot) else {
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

    /// `WinOdds`: show `conn` the chances of the decks at their table, or not.
    fn show_odds(&mut self, conn: ConnId, show: bool) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let at = self.conn_lobby.get(&conn);
        let Some(lobby) = self.lobbies.iter_mut().find(|l| Some(&l.id) == at) else {
            out.send(conn, ServerMsg::LobbyError { message: "not in a lobby".into() });
            return out;
        };
        lobby.odds_for.retain(|c| *c != conn);
        if show {
            lobby.odds_for.push(conn);
        }
        let seat = lobby.seats.iter().position(|s| matches!(s, Slot::Human { conn: c, .. } if *c == conn));
        if let Some(your_slot) = seat {
            let lobby = lobby.info(self.bot_policy, &self.conn_look, Some(conn));
            out.send(conn, ServerMsg::LobbyJoined { lobby, your_slot });
        }
        out
    }

    /// `SetLobbyDeck`: check `text` as a deck for the lobby's format and seat
    /// it in `conn`'s slot (an empty text clears it back to the stock deck).
    fn set_deck(&mut self, conn: ConnId, text: &str, name: &str) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(&lobby_id) = self.conn_lobby.get(&conn) else {
            out.send(conn, ServerMsg::LobbyError { message: "not in a lobby".into() });
            return out;
        };
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else {
            return out;
        };
        if lobby.between.is_some() {
            let message = "you play the whole match with the deck you began it with".into();
            out.send(conn, ServerMsg::LobbyError { message });
            return out;
        }
        let read = match read_deck(lobby.format, lobby.settings, text, name) {
            Ok(read) => read,
            Err(message) => {
                out.send(conn, ServerMsg::LobbyError { message });
                return out;
            }
        };
        for slot in &mut lobby.seats {
            if let Slot::Human { conn: c, deck, .. } = slot
                && *c == conn
            {
                *deck = read;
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
        for (i, slot) in lobby.seats.iter().enumerate() {
            if let Slot::Human { conn, .. } = slot {
                let info = lobby.info(self.bot_policy, &self.conn_look, Some(*conn));
                out.send(*conn, ServerMsg::LobbyJoined { lobby: info, your_slot: i });
            }
        }
        // Whoever has just come back needs the pack in front of them.
        self.show_draft(lobby_id, Instant::now(), out);
    }

    /// `JoinByCode`: the only way into a private lobby.
    fn join_by_code(&mut self, conn: ConnId, typed: &str) -> LobbyOutcome {
        let code = crate::invite::normalize_lobby_code(typed);
        match self.lobbies.iter().find(|l| Some(&l.code) == code.as_ref()).map(|l| l.id) {
            Some(id) => self.seat_in(conn, id),
            None => {
                let message = match self.tables.values().find(|t| Some(&t.code) == code.as_ref()) {
                    Some(t) if t.ended.is_none() => "the game with that code has already started",
                    Some(_) => "the game with that code is over, and nobody has gone back to its table yet",
                    None if code.as_ref().is_some_and(|code| self.aside.contains(code)) => {
                        "that game was put aside, and only its players can go on with it"
                    }
                    None => "no open lobby has that code",
                };
                let mut out = LobbyOutcome::default();
                out.send(conn, ServerMsg::LobbyError { message: message.into() });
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
        let protocol = self.older.get(&conn).copied().unwrap_or(crate::net::PROTOCOL);
        let missing = if protocol < lobby.format.since() {
            Some(lobby.format.label().to_string())
        } else {
            (protocol < lobby.settings.since()).then(|| lobby.settings.newest())
        };
        if let Some(what) = missing {
            let message = format!("they play {what}, which your version of the game doesn't have: update it to join them");
            out.send(conn, ServerMsg::LobbyError { message });
            return out;
        }
        if lobby.removed.contains(&conn) {
            out.send(conn, ServerMsg::LobbyError { message: "the host took you off that table".into() });
            return out;
        }
        if lobby.seats.len() >= lobby.capacity() {
            let held = lobby.seats.iter().any(|s| matches!(s, Slot::Held { .. }));
            let message = match lobby.draft {
                _ if lobby.event_on() || lobby.duel_of.is_some() => {
                    "they are playing a tournament: ask them for a seat in the next one"
                }
                Some(_) if !lobby.settings.draft => {
                    "they have opened their packs already: ask them for a seat when they open new ones"
                }
                Some(TableDraft::Opening(_)) => "they are opening their packs already",
                Some(TableDraft::Picking(_)) => "they are drafting already: ask them for a seat in the next one",
                Some(TableDraft::Built(_)) => "they are playing the decks they drafted: ask them to draft again",
                None if held => "lobby is full: its open seats are for the last game's players",
                None => "lobby is full",
            };
            out.send(conn, ServerMsg::LobbyError { message: message.into() });
            return out;
        }
        let name = self.name_of(conn);
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id).unwrap();
        lobby.seats.push(Slot::Human { conn, name, deck: None, token: None });
        self.conn_lobby.insert(conn, lobby_id);
        // Tell the new member and everyone already waiting their current slot.
        self.notify_members(lobby_id, &mut out);
        self.push_browser_list(&mut out);
        out
    }

    fn leave(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = match self.leave_for_now(conn, Instant::now()) {
            Some(out) => out,
            None => self.remove_from_lobby(conn),
        };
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
        if self.lobbies[idx].settings.tournament && self.lobbies[idx].duel_of.is_none() {
            return self.go_on(lobby_id, out);
        }
        let mut lobby = self.lobbies.remove(idx);
        lobby.call_off(out);
        for m in lobby.members() {
            self.conn_lobby.remove(&m);
            // The members are leaving the lobby system for a match; the driver
            // moves their channels into the match, so drop them from browsing
            // and forget their flood window (they'll never `disconnect` here).
            self.conns.remove(&m);
            self.conn_cmd_times.remove(&m);
        }
        let mut seats: Vec<SeatSpec> = lobby
            .seats
            .iter()
            .map(|s| match s {
                Slot::Human { conn, .. } => SeatSpec::Human(*conn),
                Slot::Bot { kind, runner: None, .. } => SeatSpec::Bot(*kind),
                Slot::Bot { kind, runner: Some(runner), .. } => SeatSpec::RemoteBot { kind: *kind, runner: *runner },
                // `start_lobby` left none.
                Slot::Held { .. } => SeatSpec::Bot(BotKind::default()),
            })
            .collect();
        let mut table = Table { kept: false, ..lobby.table() };
        let mut seat_labels = seat_names(&lobby);
        let (format, settings) = (lobby.format, lobby.settings);
        let built = match lobby.draft.take() {
            Some(TableDraft::Built(built)) => Some(built.into_next_game()),
            _ => None,
        };
        // CR 100.4b: what else was drafted or opened, on top of what every deck
        // has.
        let constructed = built.is_none();
        let mut state = if let Some(between) = lobby.between.take() {
            let state = between.series.deal(between.first());
            table.series = Some(between.series);
            state
        } else {
            let sides = lobby.sides(built.as_ref());
            let mut state = lobby.take_state(built.as_ref());
            // The seat was the lobby's first, so its host always went first.
            state.roll_for_first_turn();
            if let (true, [a, b]) = (settings.best_of_three, &sides[..]) {
                table.series = Some(Series::new(&state, [a.clone(), b.clone()], constructed));
            }
            for (seat, side) in sides.iter().enumerate() {
                series::seat_sideboard(&mut state, seat, side, constructed);
            }
            state
        };
        // Not before the match has put its decks by: the planes aren't theirs.
        let lead = match usize::from(settings.lead) {
            0 => rand::RngExt::random_range(&mut rand::rng(), 0..settings.variant.leads(state.players.len())),
            lead => lead - 1,
        };
        settings.variant.set_up(&mut state, lead);
        // The Horde is nobody's at the table.
        for player in &state.players[seats.len()..] {
            seats.push(SeatSpec::Bot(BotKind::Heuristic));
            seat_labels.push(player.name.clone());
        }
        settings.house.set_up(&mut state);
        table.draft = built.map(TableDraft::Built);
        // The dealt state names its seats "Player N" (`demo::deal_pod`); the
        // HUD, the log and chat read these, so the lobby's names go in.
        for (p, name) in state.players.iter_mut().zip(&seat_labels) {
            p.name = name.clone();
        }
        for (p, seat) in state.players.iter_mut().zip(&seats) {
            match seat {
                SeatSpec::Human(conn) => {
                    if let Some(look) = self.conn_look.remove(conn) {
                        p.look = look;
                    }
                }
                _ => characters::dress(p),
            }
        }
        let keep_tokens = lobby.duel_of.is_some();
        let bot_policy = self.bot_policy;
        out.start = Some(StartMatch { format, settings, state, seats, seat_labels, bot_policy, table, keep_tokens });
    }

    /// Remove `conn` from whatever lobby it's in. Notifies the remaining human
    /// members, or drops the lobby entirely once no humans are left (a
    /// bot-only lobby can't start). In a draft a bot goes on for them.
    fn remove_from_lobby(&mut self, conn: ConnId) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby_id) = self.conn_lobby.remove(&conn) else { return out };
        let Some(idx) = self.lobbies.iter().position(|l| l.id == lobby_id) else { return out };
        let seat_of = |s: &Slot| matches!(s, Slot::Human { conn: c, .. } if *c == conn);
        if self.lobbies[idx].duel_of.is_some()
            && let Some(slot) = self.lobbies[idx].seats.iter().position(seat_of)
        {
            return self.give_up(lobby_id, slot, "they left", Instant::now());
        }
        if self.lobbies[idx].seats_stay()
            && let Some(slot) = self.lobbies[idx].seats.iter().position(seat_of)
        {
            self.give_to_bot(lobby_id, slot, false, &mut out);
        }
        let seats = &mut self.lobbies[idx].seats;
        if let Some(Slot::Human { name, .. }) = seats.iter().position(seat_of).map(|seat| seats.remove(seat)) {
            self.end_match(lobby_id, format!("{name} left"), &mut out);
        }
        if self.lobbies[idx].human_count() == 0 {
            // A tournament has others, who are in their duels.
            let others = self.lobbies[idx].seats.iter().any(|s| matches!(s, Slot::Held { .. }));
            if !(self.lobbies[idx].event_on() && others) {
                self.lobbies.remove(idx);
            }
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
                .filter(|l| l.is_listed() && l.human_count() > 0)
                .map(|l| l.info(self.bot_policy, &self.conn_look, None))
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
    /// players a reconnect rather than the game. The same goes for the tables
    /// they are played at, and those where something goes on: a best-of-three
    /// match between two games, a draft, or decks being built after one or from
    /// Sealed packs. `None`: all of it dies with the process. A directory another
    /// server is using is left alone, and this one then saves nothing.
    pub save_dir: Option<PathBuf>,
    pub activity: Arc<LobbyActivity>,
    /// For whoever runs the server to have its matches go on elsewhere.
    pub leaving: Arc<handover::Leaving>,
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
            leaving: Arc::default(),
            stop: Arc::default(),
        }
    }
}

/// [`serve_lobbies_with`] with the default options and this hook. Pass
/// `Arc::new(|_, _, _| {})` to ignore the outcomes.
pub fn serve_lobbies<G>(new_conns: mpsc::Receiver<(ConnId, SeatChannel, G)>, on_match_end: MatchEndHook) {
    serve_lobbies_with(new_conns, LobbyOptions { on_match_end, ..LobbyOptions::default() });
}

/// [`serve_lobbies_with`] on a thread of its own, with the engine's stack: it
/// deals a lobby its decks itself, and some cards need more than a thread's
/// usual 2 MB for that. Changing the seats of a Commander lobby could take
/// the whole server down until 2026-12-23.
pub fn spawn_lobbies<G: Send + 'static>(
    new_conns: mpsc::Receiver<(ConnId, SeatChannel, G)>,
    options: LobbyOptions,
) -> std::io::Result<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name("crab-lobby".into())
        .stack_size(crate::server::ENGINE_STACK_BYTES)
        .spawn(move || serve_lobbies_with(new_conns, options))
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
    let mut saved = Instant::now();
    while !driver.options.stop.load(Ordering::Relaxed) {
        driver.prune_finished();
        driver.see_to_early(Instant::now());
        let outcome = driver.mgr.tick(Instant::now());
        driver.apply(outcome);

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

        if let Some(wish) = driver.options.leaving.take() {
            driver.hand_over(&wish);
        }
        driver.note_activity();
        if saved.elapsed() >= SAVE_TABLES_EVERY {
            driver.save_tables();
            saved = Instant::now();
        }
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
    /// The guards of players who may still be talking after their match, each
    /// with what is gone once their connection is (`talk::After::here`).
    talking: Vec<(Weak<()>, G)>,
    next_match_id: u64,
    /// A finished match reports here so the driver can prune its resume tokens
    /// (otherwise a stale token would only be cleared on a failed resume) and
    /// drop its registry entry.
    done_tx: mpsc::Sender<MatchDone>,
    done_rx: mpsc::Receiver<MatchDone>,
    /// Who wants to go back to their table with which token, from a match that hasn't
    /// said yet that it is over, and until when that is waited for.
    early: Vec<(ConnId, String, Instant)>,
}

/// A match tells its players that it is over before it tells the lobby server, and they
/// may be back sooner: how long they are taken at their word.
const EARLY: Duration = Duration::from_secs(5);

/// A match about to run: a filled lobby's, or one a previous server left.
struct Launch<G> {
    format: LobbyFormat,
    settings: TableSettings,
    state: GameState,
    occupants: Vec<SeatOccupant>,
    seat_labels: Vec<String>,
    /// The resume token of each human seat.
    tokens: Vec<(usize, String)>,
    /// What to keep for its players to play again. A match that a server from
    /// before 2026-12-24 left has nothing.
    table: Option<Table>,
    seat_guards: Vec<Option<G>>,
    reattach_tx: mpsc::Sender<(usize, SeatChannel)>,
    reattach_rx: mpsc::Receiver<(usize, SeatChannel)>,
    journal: Option<(PathBuf, Journal)>,
    resumed: Option<Resumed>,
}

impl<G> Driver<G> {
    fn new(options: LobbyOptions) -> Self {
        let (done_tx, done_rx) = mpsc::channel();
        let move_seconds = super::action_timeout_from_env().map_or(0, |d| d.as_secs().min(3600) as u16);
        let saves = options.save_dir.as_deref().and_then(SaveDir::open);
        Self {
            mgr: LobbyManager {
                bot_policy: options.bot_policy,
                move_seconds,
                keeps: saves.is_some(),
                ..LobbyManager::new()
            },
            saves,
            options,
            channels: HashMap::default(),
            registry: HashMap::default(),
            running: HashMap::default(),
            early: Vec::new(),
            talking: Vec::new(),
            next_match_id: 0,
            done_tx,
            done_rx,
        }
    }

    fn note_activity(&self) {
        let activity = &self.options.activity;
        let open = self.mgr.lobbies.iter().filter(|l| l.is_listed());
        activity.open.store(open.count(), Ordering::Relaxed);
        activity.playing.store(self.running.len(), Ordering::Relaxed);
        activity.waiting.store(self.channels.len(), Ordering::Relaxed);
        let playing = self.running.keys().flat_map(|id| {
            let in_event = self.mgr.tables.get(id).is_some_and(|t| t.duel_of.is_some());
            self.people(*id).into_iter().map(move |(token, name)| handover::Player { token: Some(token), name, in_event })
        });
        self.options.leaving.note_company(playing.chain(self.mgr.in_halls()).collect());
    }

    /// The token and the name of everyone who plays in this match, but for those
    /// who never came.
    fn people(&self, match_id: u64) -> Vec<(String, String)> {
        let (Some(table), Some(running)) = (self.mgr.tables.get(&match_id), self.running.get(&match_id)) else {
            return Vec::new();
        };
        let theirs = table.seats.iter().zip(&running.seat_guards).filter_map(|(seat, guard)| match seat {
            TableSeat::Player(who) if guard.is_some() => Some((who.token.clone(), who.name.clone())),
            _ => None,
        });
        theirs.collect()
    }

    /// Whoever runs this server leaves, or stays after all: tell the matches that
    /// others play in.
    fn hand_over(&self, wish: &handover::Wish) {
        let Some(reports) = &wish.reports else {
            for r in self.running.values() {
                let _ = r.orders.send(None);
            }
            return;
        };
        let mut all = Vec::new();
        for (id, r) in &self.running {
            if !self.people(*id).iter().any(|(token, _)| Some(token) != wish.token.as_ref()) {
                continue;
            }
            let Some(table) = self.mgr.tables.get(id) else { continue };
            let leaving = table.seats.iter().position(|s| match s {
                TableSeat::Player(who) => Some(&who.token) == wish.token.as_ref(),
                TableSeat::Bot { .. } => false,
            });
            if table.duel_of.is_some() {
                all.push(handover::Report::failed("a tournament can't go on at another computer"));
                continue;
            }
            let (Some(game), Some(record)) = (table.game(0), r.record.clone()) else {
                all.push(handover::Report::failed("it isn't written down here"));
                continue;
            };
            let order = handover::Order::new(wish, leaving, game, record);
            all.push(order.report.clone());
            let _ = r.orders.send(Some(Box::new(order)));
        }
        eprintln!("lobby: {} leaves; {} matches to hand over", wish.by, all.len());
        *reports.lock().unwrap_or_else(|p| p.into_inner()) = Some(all);
    }

    /// Forget the matches that have ended: their tokens, and the slot guards
    /// of everyone who was in them and has left.
    fn prune_finished(&mut self) {
        while let Ok(done) = self.done_rx.try_recv() {
            self.registry.retain(|_, target| target.match_id != done.match_id);
            if let Some(was) = self.running.remove(&done.match_id) {
                let guards = was.seats_here.into_iter().zip(was.seat_guards);
                self.talking.extend(guards.filter_map(|(here, guard)| Some((here, guard?))));
            }
            if done.moved {
                self.mgr.tables.remove(&done.match_id);
                self.save_tables();
                continue;
            }
            if let Some((turn, record)) = done.aside {
                self.put_aside(done.match_id, turn, &record);
                continue;
            }
            self.mgr.match_over(done.match_id, done.winner, Instant::now());
            self.mgr.bots_sideboard(done.match_id, &done.shown);
            let outcome = self.mgr.duel_over(done.match_id, done.winner, Instant::now());
            self.apply(outcome);
        }
        self.talking.retain(|(here, _)| here.strong_count() > 0);
        for r in self.running.values_mut() {
            r.spectators.retain(|(here, _)| here.strong_count() > 0);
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
        // Known since it said hello. One in this process has no link, and is
        // this version.
        if let Some(protocol) = ch.link.as_ref().map(|link| link.protocol()).filter(|p| *p < crate::net::PROTOCOL) {
            self.mgr.older.insert(id, protocol);
        }
        if !self.mgr.note_command(id, Instant::now()) {
            self.drop_conn(id, "dropped for command flooding");
            return false;
        }
        // `Resume` and the spectating commands need the running matches, which
        // the manager doesn't know.
        match msg {
            ClientMsg::Resume { token } => self.resume(id, &token),
            ClientMsg::TakeUp { token } => self.take_up(id, &token),
            ClientMsg::JoinByCode { code } => match self.seat_kept_for(id, &code) {
                Some(token) => self.take_up(id, &token),
                None => match self.bot_seat_at(&code) {
                    Some((match_id, seat)) => self.take_seat(id, match_id, seat, true),
                    None => {
                        let outcome = self.mgr.handle(id, ClientMsg::JoinByCode { code });
                        self.apply(outcome);
                    }
                },
            },
            ClientMsg::ListSpectatable => {
                let listed = self.running.iter().filter(|(_, r)| !r.private);
                let matches = listed.map(|(id, r)| SpectatableInfo {
                    turn: r.pulse.turn().max(r.info.turn),
                    open: self.open_seats(*id),
                    ..r.info.clone()
                });
                self.tell(id, ServerMsg::SpectatableList { matches: matches.collect() });
            }
            ClientMsg::TakeSeat { match_id, seat } => self.take_seat(id, match_id, seat, false),
            ClientMsg::SpectateMatch { match_id } => self.spectate(id, match_id),
            ClientMsg::PlayAgain { token } => {
                // Its match may have ended since this turn began, or be about to.
                self.prune_finished();
                self.early.retain(|(conn, ..)| *conn != id);
                self.early.push((id, token, Instant::now() + EARLY));
                self.see_to_early(Instant::now());
            }
            msg => {
                let outcome = self.mgr.handle(id, msg);
                self.apply(outcome);
            }
        }
        true
    }

    /// Those who want to go back to their table can, once its match is over.
    fn see_to_early(&mut self, now: Instant) {
        let playing = |token: &str| self.mgr.tables.values().any(|t| t.ended.is_none() && t.knows(token));
        let due: Vec<_> = self.early.extract_if(.., |(_, token, until)| *until <= now || !playing(token)).collect();
        for (id, token, _) in due {
            if !self.channels.contains_key(&id) {
                continue;
            }
            // It may have been put aside while they were gone.
            let aside = if self.mgr.knows(&token) { None } else { self.shelf().and_then(|shelf| shelf.find(&token)) };
            match aside {
                Some(game) => self.tell_aside(id, game),
                None => {
                    let outcome = self.mgr.handle(id, ClientMsg::PlayAgain { token });
                    self.apply(outcome);
                }
            }
        }
    }

    /// Route a reconnecting connection back into its match using a resume
    /// token: its channel goes to the match, and its slot guard replaces the
    /// one its last connection held.
    fn resume(&mut self, id: ConnId, token: &str) {
        let Some(target) = self.registry.get(token) else {
            // It may have been put aside while they were gone.
            match self.shelf().and_then(|shelf| shelf.find(token)) {
                Some(game) => self.tell_aside(id, game),
                None => self.tell(id, ServerMsg::LobbyError { message: "that match is over".into() }),
            }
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

    /// `game`, which `id` has come back for, was put aside while they were gone.
    fn tell_aside(&self, id: ConnId, game: aside::Game) {
        let msg = if self.mgr.older.get(&id).is_some_and(|p| *p < 13) {
            let message = "that match was put aside for another day, and only a newer version of the game can go on with it";
            ServerMsg::LobbyError { message: message.into() }
        } else {
            ServerMsg::PutAside { code: game.code, turn: game.turn }
        };
        self.tell(id, msg);
    }

    /// The games put aside here.
    fn shelf(&self) -> Option<Shelf> {
        self.saves.as_ref().map(|dir| Shelf::new(&dir.path))
    }

    /// The match is put aside: its record at `record` and its table go on the
    /// shelf.
    fn put_aside(&mut self, match_id: u64, turn: u32, record: &Path) {
        let kept = self.shelf().zip(self.mgr.tables.remove(&match_id)).and_then(|(shelf, table)| {
            let game = table.game(turn)?;
            shelf.put(&game, Some(record)).inspect_err(|e| eprintln!("lobby: can't put {} aside: {e}", game.code)).ok()?;
            eprintln!("lobby: game {} is put aside at turn {turn}", game.code);
            Some(game.code)
        });
        match kept {
            Some(code) => self.mgr.aside.push(code),
            None => set_aside(record),
        }
    }

    /// The players of this table want to go on another day, or have all gone.
    fn rest(&mut self, lobby_id: u64) {
        let now = Instant::now();
        let kept = self.mgr.write_down(lobby_id, now).is_some_and(|game| self.shelve(&game));
        let outcome = if kept { self.mgr.put_aside(lobby_id) } else { self.mgr.stays(lobby_id, now) };
        self.apply(outcome);
        self.save_tables();
    }

    /// Put a table without a game on the shelf: whether that worked.
    fn shelve(&self, game: &aside::Game) -> bool {
        let Some(shelf) = self.shelf() else { return false };
        let put = shelf.put(game, None);
        match &put {
            Ok(()) => eprintln!("lobby: table {} is put aside", game.code),
            Err(e) => eprintln!("lobby: can't put {} aside: {e}", game.code),
        }
        put.is_ok()
    }

    /// The token of the player who goes by `id`'s name in the game with this
    /// code, if it was put aside and they aren't back at it: how someone comes
    /// back who has it no longer, or is at another computer.
    fn seat_kept_for(&self, id: ConnId, code: &str) -> Option<String> {
        let code = crate::invite::normalize_lobby_code(code)?;
        let name = self.mgr.name_of(id);
        if name == NOBODY {
            return None;
        }
        if let Some(game) = self.shelf()?.games().iter().find(|game| game.code == code) {
            return game.token_of(&name).map(String::from);
        }
        if let Some(token) = self.mgr.waited_for(&code, &name) {
            return Some(token);
        }
        let (match_id, table) = self.mgr.tables.iter().find(|(_, t)| t.code == code && t.ended.is_none())?;
        let running = self.running.get(match_id).filter(|r| r.kept)?;
        let mut theirs = table.seats.iter().zip(&running.seat_guards).filter_map(|(seat, guard)| match seat {
            TableSeat::Player(who) if who.name == name && guard.is_none() => Some(who.token.clone()),
            _ => None,
        });
        theirs.next().filter(|_| theirs.next().is_none())
    }

    /// `ClientMsg::TakeUp`: into the seat with `token`, of a match that goes
    /// on from where it was put aside unless someone else has seen to that.
    fn take_up(&mut self, id: ConnId, token: &str) {
        // What gets the seat back if they lose the connection.
        let theirs = ServerMsg::ResumeToken { token: token.into() };
        if self.registry.contains_key(token) {
            self.tell(id, theirs);
            return self.resume(id, token);
        }
        // It may be put aside right now.
        self.prune_finished();
        // Or was a table without a game, and is open again.
        if self.mgr.knows(token) {
            return self.back_at_table(id, token);
        }
        let Some((shelf, game)) = self.shelf().and_then(|shelf| shelf.find(token).map(|game| (shelf, game))) else {
            let message = "that game is no longer kept here".into();
            return self.tell(id, ServerMsg::LobbyError { message });
        };
        if !shelf.has_record(&game.code) {
            let table = serde_json::from_value::<SavedTable>(game.table).ok().and_then(|t| t.restore(Instant::now()));
            let Some(table) = table else {
                let message = "this server is another version of the game by now, which can't set that table up again".into();
                return self.tell(id, ServerMsg::LobbyError { message });
            };
            self.mgr.reopen(table, Instant::now());
            self.back_at_table(id, token);
            // In this order there is always one of them.
            self.save_tables();
            return shelf.forget(&game.code);
        }
        let taken = || -> Result<_, String> {
            let table = serde_json::from_value::<SavedTable>(game.table.clone()).map_err(|e| e.to_string())?;
            let table = table.restore(Instant::now()).ok_or("its table can't be set up again")?;
            let dir = self.saves.as_ref().ok_or("nothing is kept here")?;
            let path = dir.new_path();
            shelf.take(&game.code, &path).map_err(|e| e.to_string())?;
            Ok((table, path))
        };
        let restored = taken().and_then(|(table, path)| match restore_journal(&path) {
            Ok(r) => Ok((table, path, r)),
            Err(e) => {
                set_aside(&path);
                Err(e)
            }
        });
        self.mgr.aside.retain(|code| *code != game.code);
        match restored {
            Ok((mut table, path, r)) => {
                table.ended = None;
                self.launch_restored(path, r, Some(table));
                self.save_tables();
                self.tell(id, theirs);
                self.resume(id, token);
            }
            Err(e) => {
                eprintln!("lobby: can't take up {}: {e}", game.code);
                let message = format!("that game can't be taken up again: {e}");
                self.tell(id, ServerMsg::LobbyError { message });
            }
        }
    }

    /// To the table where `token` has a seat, by which they are known there if they lose
    /// the connection.
    fn back_at_table(&mut self, id: ConnId, token: &str) {
        self.tell(id, ServerMsg::SeatToken { token: token.into() });
        let outcome = self.mgr.handle(id, ClientMsg::PlayAgain { token: token.into() });
        self.apply(outcome);
    }

    /// Route a connection into a running match as a read-only spectator. Its
    /// slot guard is parked with the match, so the connection cap stays held
    /// for the watch and no longer.
    fn spectate(&mut self, id: ConnId, match_id: u64) {
        let hall = self.mgr.hall_of(id, match_id);
        let Some(entry) = self.running.get_mut(&match_id).filter(|r| !r.private || hall.is_some()) else {
            self.tell(id, ServerMsg::LobbyError { message: "match no longer exists".into() });
            return;
        };
        let Some((ch, guard)) = self.channels.remove(&id) else { return };
        let (channel, here) = watched(ch);
        match entry.spectate_tx.send(Watcher { name: self.mgr.name_of(id), channel }) {
            Ok(()) => {
                eprintln!("lobby: conn {} spectating match {match_id}", id.0);
                entry.spectators.push((here, guard));
                self.forget(id);
                if let Some(seat) = hall {
                    self.mgr.watches(seat, Instant::now());
                }
            }
            // The match ended between listing and this spectate request.
            Err(mpsc::SendError(Watcher { channel: ch, .. })) => {
                self.running.remove(&match_id);
                let _ = ch.tx.send(ServerMsg::LobbyError { message: "match already ended".into() });
                self.channels.insert(id, (ch, guard));
            }
        }
    }

    /// The bots' seats in this match that someone can take. Not in a duel of a
    /// tournament, whose standings are the bot's.
    fn open_seats(&self, match_id: u64) -> Vec<usize> {
        let (Some(running), Some(table)) = (self.running.get(&match_id), self.mgr.tables.get(&match_id)) else {
            return Vec::new();
        };
        if table.settings.no_latecomers || table.duel_of.is_some() || table.ended.is_some() {
            return Vec::new();
        }
        let bots = table.seats.iter().enumerate().filter(|(_, s)| matches!(s, TableSeat::Bot { .. }));
        bots.map(|(seat, _)| seat).filter(|seat| !running.pulse.is_out(*seat)).collect()
    }

    /// The first such seat at the table with this `code`.
    fn bot_seat_at(&self, code: &str) -> Option<(u64, usize)> {
        let code = crate::invite::normalize_lobby_code(code)?;
        let (match_id, _) = self.mgr.tables.iter().find(|(_, t)| t.code == code && t.ended.is_none())?;
        Some((*match_id, *self.open_seats(*match_id).first()?))
    }

    /// `id` plays on for the bot in `seat`.
    fn take_seat(&mut self, id: ConnId, match_id: u64, seat: usize, by_code: bool) {
        let refuse = |driver: &Self, message: &str| driver.tell(id, ServerMsg::LobbyError { message: message.into() });
        let Some(running) = self.running.get(&match_id).filter(|r| !r.private || by_code) else {
            return refuse(self, "that game is over");
        };
        if !self.open_seats(match_id).contains(&seat) {
            return refuse(self, "nobody can take that seat any more");
        }
        let settings = self.mgr.tables[&match_id].settings;
        if self.mgr.older.get(&id).is_some_and(|p| *p < settings.since().max(running.info.format.since())) {
            return refuse(self, &format!("that is a game {}, which your version doesn't have", settings.newest()));
        }
        let (name, token) = (self.mgr.name_of(id), new_token());
        let Some((channel, guard)) = self.channels.remove(&id) else { return };
        let look = self.mgr.conn_look.get(&id).cloned().unwrap_or_default();
        let late = Latecomer { seat, name: name.clone(), look, token: token.clone(), channel };
        if let Err(mpsc::SendError(late)) = running.late_tx.send(late) {
            self.channels.insert(id, (late.channel, guard));
            return refuse(self, "that game is over");
        }
        eprintln!("lobby: conn {} takes seat {seat} of match {match_id}", id.0);
        let running = self.running.get_mut(&match_id).expect("just found");
        running.seat_guards[seat] = Some(guard);
        if let Some(label) = running.info.seat_labels.get_mut(seat) {
            label.clone_from(&name);
        }
        let target = ResumeTarget { reattach_tx: running.reattach_tx.clone(), match_id, seat };
        self.registry.insert(token.clone(), target);
        if let Some(table) = self.mgr.tables.get_mut(&match_id) {
            table.seats[seat] = TableSeat::Player(Regular { token, name, deck: None });
            table.text = OnceCell::new();
        }
        self.forget(id);
        self.save_tables();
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
        for start in outcome.start.into_iter().chain(outcome.duels) {
            self.start(start);
        }
        for lobby_id in outcome.rest {
            self.rest(lobby_id);
        }
    }

    /// Move a filled lobby's members (their channels and guards) out of the
    /// pool and start their match, each human seat issued a resume token
    /// first.
    fn start(&mut self, mut start: StartMatch) {
        // Abort the start if any human seat's channel vanished between fill and
        // spawn (their seat would just disconnect immediately otherwise).
        let all_present = start.seats.iter().all(|s| match s {
            SeatSpec::Human(id) => self.channels.contains_key(id),
            SeatSpec::Bot(_) | SeatSpec::RemoteBot { .. } => true,
        });
        if !all_present && !start.keep_tokens {
            // The rest are out of the lobby already: back to the browser.
            for spec in &start.seats {
                if let SeatSpec::Human(id) = spec
                    && self.channels.contains_key(id)
                {
                    let outcome = self.mgr.register(*id);
                    self.apply(outcome);
                    let message = "someone left as the game was starting".into();
                    self.tell(*id, ServerMsg::LobbyError { message });
                }
            }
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
                    let mut token = new_token();
                    if let Some(TableSeat::Player(who)) = start.table.seats.get_mut(seat) {
                        if start.keep_tokens {
                            token = who.token.clone();
                        }
                        who.token = token.clone();
                    }
                    records.push(SeatRecord::Human { token: token.clone() });
                    tokens.push((seat, token.clone()));
                    let (occupant, guard) = match self.channels.remove(id) {
                        Some((ch, guard)) => {
                            // It arrives ahead of the actor's YourSeat/MatchStarted.
                            let _ = ch.tx.send(ServerMsg::ResumeToken { token });
                            (SeatOccupant::Human(ch), Some(guard))
                        }
                        None => (SeatOccupant::Away, None),
                    };
                    occupants.push(occupant);
                    seat_guards.push(guard);
                    continue;
                }
                SeatSpec::Bot(kind) => (*kind, None),
                SeatSpec::RemoteBot { kind, runner } => (*kind, runner_seat(*runner)),
            };
            records.push(SeatRecord::Bot { kind, runner });
            occupants.push(bot_occupant(kind, runner, &start.state, start.format, start.bot_policy));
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
            table: Some(start.table),
            seat_guards,
            reattach_tx,
            reattach_rx,
            journal,
            resumed: None,
        });
        // Its players have new tokens.
        self.save_tables();
    }

    /// Pick up the matches a previous run of the server left in
    /// [`LobbyOptions::save_dir`]. Their players aren't here yet: each seat
    /// waits [`RESTART_GRACE`] for its token.
    ///
    /// And the tables: that of each match goes back to it, and the others wait
    /// for whoever comes back to one.
    fn restore_saved(&mut self) {
        let mut tables = self.saves.as_mut().map(SaveDir::tables).unwrap_or_default();
        // One that was put aside before is again. The server may have gone down as it did
        // so, or as it opened it.
        let shelved: Vec<String> = self.shelf().map(|shelf| shelf.games()).unwrap_or_default().into_iter().map(|g| g.code).collect();
        tables.retain(|t| {
            !(shelved.contains(&t.code) || t.kept && t.game(0).is_some_and(|game| self.shelve(&game)))
        });
        let (halls, mut tables): (Vec<_>, Vec<_>) = tables.into_iter().partition(|t| t.event.is_some());
        let now = Instant::now();
        halls.into_iter().for_each(|hall| self.mgr.reopen_hall(hall, now));
        self.mgr.aside = self.shelf().map(|shelf| shelf.games()).unwrap_or_default().into_iter().map(|g| g.code).collect();
        let Some(Ok(files)) = self.saves.as_ref().map(|dir| std::fs::read_dir(&dir.path)) else { return };
        let mut paths: Vec<PathBuf> =
            files.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| is_journal(p)).collect();
        paths.sort();
        for path in paths {
            match restore_journal(&path) {
                Ok(r) => {
                    let token = r.table.seats.iter().find_map(|s| match s {
                        SeatRecord::Human { token } => Some(token),
                        SeatRecord::Bot { .. } => None,
                    });
                    let of_it = |t: &Table| t.ended.is_none() && token.is_some_and(|token| t.knows(token));
                    let table = tables.iter().position(of_it).map(|at| tables.swap_remove(at));
                    self.launch_restored(path, r, table);
                }
                Err(e) => {
                    eprintln!("lobby: can't pick up {}: {e}", path.display());
                    set_aside(&path);
                }
            }
        }
        for mut table in tables {
            // One whose match couldn't be picked up is at the game after it.
            table.ended = Some(Instant::now());
            if table.series.is_some() || table.draft.is_some() {
                eprintln!("lobby: a {} table waits for its players", table.format.label());
                self.mgr.tables.insert(self.next_match_id, table);
                self.next_match_id += 1;
            }
        }
        let outcome = self.mgr.settle_lost_duels(now);
        self.apply(outcome);
    }

    fn save_tables(&mut self) {
        if let Some(dir) = &mut self.saves {
            dir.keep_tables(self.mgr.to_save(Instant::now()));
        }
    }

    fn launch_restored(&mut self, path: PathBuf, r: game_record::Restored, table: Option<Table>) {
        let n = r.table.seats.len();
        let mut tokens = Vec::new();
        // The record knows who began it, and the table who came later (`late`).
        let late = |seat: usize| match table.as_ref()?.seats.get(seat)? {
            TableSeat::Player(who) => Some(who.token.clone()),
            TableSeat::Bot { .. } => None,
        };
        let occupants = r
            .table
            .seats
            .iter()
            .enumerate()
            .map(|(seat, record)| match record {
                SeatRecord::Bot { .. } if let Some(token) = late(seat) => {
                    tokens.push((seat, token));
                    SeatOccupant::Away
                }
                SeatRecord::Human { token } => {
                    tokens.push((seat, token.clone()));
                    SeatOccupant::Away
                }
                SeatRecord::Bot { kind, runner } => {
                    bot_occupant(*kind, *runner, &r.state, r.table.format, self.options.bot_policy)
                }
            })
            .collect();
        let turn = r.state.turn_number;
        match &r.drifted {
            None => eprintln!("lobby: picked up {} at turn {turn}", path.display()),
            Some(e) => eprintln!("lobby: picked up {} at turn {turn}, short of its end: {e}", path.display()),
        }
        let note = match r.drifted {
            None if r.resumed.no_hurry => format!("The game goes on from turn {turn}."),
            None => format!("The server restarted. The game goes on from turn {turn}."),
            Some(_) => format!("The server restarted as a new version, which could follow the game up to turn {turn}."),
        };
        let (reattach_tx, reattach_rx) = mpsc::channel();
        self.launch(Launch {
            format: r.table.format,
            settings: r.table.settings,
            seat_labels: r.state.players.iter().map(|p| p.name.clone()).collect(),
            state: r.state,
            occupants,
            tokens,
            table,
            seat_guards: (0..n).map(|_| None).collect(),
            reattach_tx,
            reattach_rx,
            journal: Some((path, r.journal)),
            resumed: Some(Resumed { note, ..r.resumed }),
        });
    }

    /// The bots for players who drop. The server's own, whoever runs the
    /// others: one on a player's machine would show them the hand.
    fn stand_in(&self, format: LobbyFormat, state: &GameState) -> StandIn {
        let kind = if self.options.bot_policy.server { BotKind::Standard } else { BotKind::Heuristic };
        let (seats, fra) = (state.players.len(), crate::fra_mode::is_fra_game(state));
        StandIn::new(move || bot_for(kind, seats, fra, format, SearchBudget::server()))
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
        let (spectate_tx, spectate_rx) = mpsc::channel::<Watcher>();
        let (late_tx, late_rx) = mpsc::channel();
        let pulse = Arc::new(Pulse::default());
        let (orders_tx, orders_rx) = mpsc::channel();
        let (humans, seats) = (m.tokens.len(), m.occupants.len());
        let here: Vec<Arc<()>> = (0..seats).map(|_| Arc::default()).collect();
        self.running.insert(match_id, RunningMatch {
            spectate_tx,
            late_tx,
            reattach_tx: m.reattach_tx,
            pulse: Arc::clone(&pulse),
            seat_guards: m.seat_guards,
            seats_here: here.iter().map(Arc::downgrade).collect(),
            spectators: Vec::new(),
            info: SpectatableInfo {
                match_id,
                format: m.format,
                settings: m.settings,
                seat_labels: m.seat_labels,
                turn: m.state.turn_number,
                open: Vec::new(),
            },
            private: m.settings.private,
            kept: m.resumed.as_ref().is_some_and(|r| r.no_hurry),
            record: m.journal.as_ref().map(|(path, _)| path.clone()),
            orders: orders_tx,
        });
        eprintln!("lobby: starting {} match ({humans} human, {} bot)", m.format.label(), seats - humans);

        let (path, journal) = m.journal.unzip();
        // Dropped however the match thread ends, or if it never starts.
        let journal_file = path.zip(self.saves.as_ref().map(|dir| Arc::clone(&dir.lock)));
        let finish = Finish { done_tx: self.done_tx.clone(), match_id, winner: None, shown: Vec::new(), aside: None, moved: false, journal: journal_file };
        let play_again = m.table.is_some();
        // Its players had it kept before, or a server went down with it.
        let again = m.resumed.is_some();
        let keep = m.table.as_ref().filter(|t| t.duel_of.is_none()).map(|t| Keep { code: t.code.clone(), again });
        let series = m.table.as_ref().and_then(|t| t.series.as_ref()).map(|s| s.standing);
        self.mgr.tables.extend(m.table.map(|table| (match_id, table)));
        let outcome = self.mgr.duel_runs(match_id);
        self.apply(outcome);
        let options = MatchOptions {
            table: Some(m.settings),
            play_again,
            series,
            chess_clock: m.settings.house.clock().or_else(super::chess_clock_from_env),
            action_timeout: match m.settings.move_seconds {
                0 => super::action_timeout_from_env(),
                n => Some(Duration::from_secs(n.into())),
            },
            reattach_rx: Some(m.reattach_rx),
            spectate_rx: Some(spectate_rx),
            late_rx: Some(late_rx),
            pulse: Some(pulse),
            // One that was put aside has no restart to catch up with, and its
            // players no hurry.
            reconnect_grace: match &m.resumed {
                Some(r) if !r.no_hurry => RESTART_GRACE,
                _ => RECONNECT_GRACE,
            },
            keep,
            orders: Some(orders_rx),
            format: Some(m.format),
            stand_in: Some(self.stand_in(m.format, &m.state)),
            talk_after: Some(talk::After { lasts: talk::TALK_FOR, here }),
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
                let mut finish = finish;
                let started = Instant::now();
                let mut outcome = run_match_with(state, occupants, vec![], options);
                finish.winner = outcome.winner;
                finish.shown = std::mem::take(&mut outcome.shown);
                finish.aside = outcome.aside.then_some(outcome.final_turn);
                finish.moved = outcome.moved;
                drop(finish);
                hook(format, started.elapsed(), outcome);
            });
        if spawned.is_err() {
            // Thread creation failed (fd or memory pressure).
            eprintln!("lobby: could not spawn match thread; dropping match {match_id}");
        }
    }
}

/// What is written down of the game at `table` when it goes on another day, or at
/// another server.
fn game_of(
    table: &Table,
    series: Option<&Series>,
    draft: Option<&TableDraft>,
    event: Option<&Event>,
    turn: u32,
) -> Option<aside::Game> {
    let saved = SavedTable::new(table, series, draft, event, Instant::now())?;
    let players = table.seats.iter().enumerate().filter_map(|(seat, s)| match s {
        TableSeat::Player(who) => Some((seat, who.name.clone(), who.token.clone())),
        TableSeat::Bot { .. } => None,
    });
    Some(aside::Game {
        code: table.code.clone(),
        players: players.collect(),
        turn,
        table: serde_json::to_value(saved).ok()?,
    })
}

/// `ch`, and what is gone once its connection is.
fn watched(ch: SeatChannel) -> (SeatChannel, Weak<()>) {
    let here = Arc::new(());
    let gone = Arc::downgrade(&here);
    let (tx, rx) = mpsc::channel();
    let from = ch.rx;
    thread::spawn(move || {
        while from.recv().is_ok_and(|msg| tx.send(msg).is_ok()) {}
        drop(here);
    });
    (SeatChannel { rx, ..ch }, gone)
}

/// Reports a match over, and disposes of its journal, when dropped: also when
/// its thread panics, which would otherwise leave the driver holding its
/// tokens and guards for ever.
struct Finish {
    done_tx: mpsc::Sender<MatchDone>,
    match_id: u64,
    /// Once the match has come to its end.
    winner: Option<Option<usize>>,
    shown: Vec<series::Cards>,
    /// The turn it was put aside in, if it was: the driver sees to its journal.
    aside: Option<u32>,
    moved: bool,
    /// With the directory's lock: a match that outlives its server
    /// ([`LobbyOptions::stop`]) still owns its file.
    journal: Option<(PathBuf, Arc<std::fs::File>)>,
}

impl Drop for Finish {
    fn drop(&mut self) {
        let aside = self.aside.zip(self.journal.as_ref()).map(|(turn, (path, _))| (turn, path.clone()));
        if let Some((path, _)) = self.journal.as_ref().filter(|_| aside.is_none()) {
            if thread::panicking() {
                // Its last action is worth a look, and picking it up again
                // would only panic again.
                set_aside(path);
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
        let shown = std::mem::take(&mut self.shown);
        let _ = self.done_tx.send(MatchDone {
            match_id: self.match_id,
            winner: self.winner,
            shown,
            aside,
            moved: self.moved,
        });
    }
}

/// A bot of `kind` in a seat of the match that `state` is of, run by the player
/// in seat `runner` or, for `None`, by the server.
fn bot_occupant(
    kind: BotKind,
    runner: Option<usize>,
    state: &GameState,
    format: LobbyFormat,
    policy: BotPolicy,
) -> SeatOccupant {
    let Some(runner_seat) = runner else {
        return SeatOccupant::Bot(build_bot(kind, state, format));
    };
    // When the runner can't answer the server plays the seat: as the same bot
    // if it runs bots, else the heuristic.
    let (fallback, flags) = if policy.server {
        (build_bot(kind, state, format), None)
    } else {
        (rule_bot(format), Some(build_bot(kind, state, format)))
    };
    SeatOccupant::RemoteBot(super::RemoteBot::new(kind, format, runner_seat, fallback, flags))
}

const JOURNAL_PREFIX: &str = "match-";
const TABLE_PREFIX: &str = "table-";
/// How long after a pick, or a change to a deck, it is written down at most.
const SAVE_TABLES_EVERY: Duration = Duration::from_millis(250);

/// [`LobbyOptions::save_dir`], locked for this server: another one starting on
/// the same directory would pick up matches that are still being played here.
struct SaveDir {
    path: PathBuf,
    lock: Arc<std::fs::File>,
    /// The tables written down in it, by code.
    tables: HashMap<String, String>,
}

impl SaveDir {
    fn open(dir: &Path) -> Option<Self> {
        let locked = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::File::create(dir.join("lock")))
            .and_then(|f| f.try_lock().map(|()| f).map_err(std::io::Error::from));
        match locked {
            Ok(f) => Some(Self { path: dir.to_owned(), lock: Arc::new(f), tables: HashMap::default() }),
            Err(e) => {
                eprintln!("lobby: matches won't survive a restart, can't use {}: {e}", dir.display());
                None
            }
        }
    }

    /// Where a new match keeps its record.
    fn new_journal(&self, table: TableRecord) -> (PathBuf, Journal) {
        let path = self.new_path();
        (path.clone(), Journal::new(path, table))
    }

    fn new_path(&self) -> PathBuf {
        let ts = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.path.join(format!("{JOURNAL_PREFIX}{ts}-{:016x}.jsonl", random_u64()))
    }

    fn table_file(&self, code: &str) -> PathBuf {
        self.path.join(format!("{TABLE_PREFIX}{code}.json"))
    }

    /// The tables that a previous run of the server left here.
    fn tables(&mut self) -> Vec<Table> {
        let files = std::fs::read_dir(&self.path).into_iter().flatten().flatten().map(|f| f.path());
        let mut tables = Vec::new();
        for path in files.filter(|p| is_table(p)) {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let table = serde_json::from_str(&text).ok().and_then(|saved: SavedTable| saved.restore(Instant::now()));
            match table {
                Some(table) if self.table_file(&table.code) == path => {
                    self.tables.insert(table.code.clone(), text);
                    tables.push(table);
                }
                _ => {
                    eprintln!("lobby: can't read {}", path.display());
                    set_aside(&path);
                }
            }
        }
        tables
    }

    /// Have these tables here, and no others ([`LobbyManager::to_save`]).
    fn keep_tables(&mut self, now: HashMap<String, Option<String>>) {
        let gone: Vec<_> = self.tables.keys().filter(|code| !now.contains_key(*code)).cloned().collect();
        for code in gone {
            let _ = std::fs::remove_file(self.table_file(&code));
            self.tables.remove(&code);
        }
        for (code, text) in now {
            let Some(text) = text.filter(|text| self.tables.get(&code) != Some(text)) else { continue };
            // Whole, or not at all.
            let (new, path) = (self.path.join("table.new"), self.table_file(&code));
            let written = game_record::private_file(&new)
                .and_then(|mut f| f.write_all(text.as_bytes()))
                .and_then(|()| std::fs::rename(&new, &path));
            if let Err(e) = written {
                eprintln!("lobby: can't write {}: {e}", path.display());
            }
            // Not again every time if it fails.
            self.tables.insert(code, text);
        }
    }
}

/// Whether a server that saved its games in `dir` left any, or a table where
/// something goes on.
pub fn left_a_game(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|files| files.flatten().any(|f| is_journal(&f.path()) || is_table(&f.path())))
}

fn is_journal(path: &Path) -> bool {
    is_file(path, JOURNAL_PREFIX, ".jsonl")
}

fn is_table(path: &Path) -> bool {
    is_file(path, TABLE_PREFIX, ".json")
}

fn is_file(path: &Path, start: &str, end: &str) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(start) && n.ends_with(end))
}

/// [`game_record::restore`], with the engine's stack: a replay resolves
/// everything the match did.
fn restore_journal(path: &Path) -> Result<game_record::Restored, String> {
    let at = path.to_owned();
    thread::Builder::new()
        .name("crab-restore".into())
        .stack_size(crate::server::ENGINE_STACK_BYTES)
        .spawn(move || game_record::restore(&at, game_record::MAX_IDLE_RESTORES, |_, _| {}))
        .map_err(|e| e.to_string())
        .and_then(|t| t.join().unwrap_or_else(|_| Err("the replay panicked".into())))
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
    use crate::format::CardPool;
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
            format: LobbyFormat::Constructed,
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
            format: LobbyFormat::Constructed,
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
            format: LobbyFormat::Constructed,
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
        // Each bot is someone else, with their face, and named for its deck too
        // ("Marn: <deck>"), and the dealt
        // commanders are that deck's — the field is power-balanced and
        // random now, so the name is checked against what was dealt.
        for seat in 1..4 {
            let (bot, deck_name) = names[seat].split_once(": ").expect("a bot names its deck");
            assert_eq!(start.state.players[seat].look.portrait, characters::by_label(names[seat]).expect("someone").face);
            assert!(names[..seat].iter().all(|other| !other.starts_with(bot)), "{names:?}");
            let deck = crate::pod::target_decks().into_iter().find(|d| d.name == deck_name).expect("a stock deck");
            let dealt: Vec<&str> = start.state.players[seat].command.iter().map(|c| c.definition.name).collect();
            let named: Vec<&str> = deck.commanders.iter().map(|f| f().name).collect();
            assert_eq!(dealt, named, "seat {seat}");
        }
        assert_eq!(start.seat_labels, names);
    }

    /// What a player has for a portrait, a playmat and card backs goes to
    /// everyone at the table, as soon as it changes, and from there into the
    /// match. A name that is no card goes nowhere.
    #[test]
    fn a_players_look_goes_along() {
        let mut m = LobbyManager::new();
        for (c, name) in [(1, "Ann"), (2, "Bob")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        let look = |portrait: &str, mat: &str| Look { portrait: portrait.into(), mat: mat.into(), back: String::new() };
        m.handle(ConnId(2), ClientMsg::SetLook { look: look("Goblin Guide", "My Own Picture") });
        let settings = TableSettings::default();
        let out = m.handle(ConnId(1), ClientMsg::CreateLobby { name: String::new(), format: LobbyFormat::Constructed, settings });
        let lobby_id = info_for(&out, ConnId(1)).id;
        let out = m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let of = |out: &LobbyOutcome| info_for(out, ConnId(1)).member_looks;
        assert_eq!(of(&out), [Look::default(), look("Goblin Guide", "")]);
        let out = m.handle(ConnId(1), ClientMsg::SetLook { look: look("", "Forest") });
        assert_eq!(of(&out), [look("", "Forest"), look("Goblin Guide", "")]);

        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("the match");
        let shown = crate::server::view::project(&start.state, 0);
        let looks: Vec<Look> = shown.players.into_iter().map(|p| p.look).collect();
        assert_eq!(looks, [look("", "Forest"), look("Goblin Guide", "")]);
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
            format: LobbyFormat::Constructed,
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

    pub(super) fn lobby_error(out: &LobbyOutcome) -> Option<String> {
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
        let bad = m.handle(ConnId(1), ClientMsg::SetLobbyDeck { decklist: "Commander\n1 Grizzly Bears\n".into(), name: String::new() });
        assert!(lobby_error(&bad).is_some(), "a non-legendary commander is rejected");
        let unknown = m.handle(ConnId(1), ClientMsg::SetLobbyDeck { decklist: "1 Not A Real Card\n".into(), name: String::new() });
        assert!(lobby_error(&unknown).unwrap().contains("not in the catalog"));

        // A legal list is accepted and shown to the lobby by commander.
        let krark = crate::pod::target_decks()[4];
        let ok = m.handle(ConnId(1), ClientMsg::SetLobbyDeck { decklist: pod_decklist(&krark), name: String::new() });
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
    pub(super) fn info_for(out: &LobbyOutcome, conn: ConnId) -> LobbyInfo {
        out.sends
            .iter()
            .rev()
            .find_map(|(c, msg)| match msg {
                ServerMsg::LobbyJoined { lobby, .. } if *c == conn => Some(lobby.clone()),
                _ => None,
            })
            .expect("the member is re-notified")
    }

    /// Commander's rule bot has the duel bots' fixes (x78, 2026-12-25), and no
    /// other table's.
    #[test]
    fn a_commander_tables_rule_bot_has_the_fixes() {
        use crate::server::EvalWeights;
        assert_eq!(rule_weights(LobbyFormat::Commander), EvalWeights::default().with_fra_fixes());
        for format in [LobbyFormat::Constructed, LobbyFormat::Cube, LobbyFormat::Sos, LobbyFormat::Sealed] {
            assert_eq!(rule_weights(format), EvalWeights::default(), "{format:?}");
        }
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
        m.handle(ConnId(1), ClientMsg::CreateLobby { name: "duel".into(), format: LobbyFormat::Constructed, settings: TableSettings::default() });
        assert!(lobby_error(&m.handle(ConnId(1), ClientMsg::AddBotToLobby)).is_some());
        let start = m.handle(ConnId(1), ClientMsg::StartLobby);
        assert!(start.start.is_none() && lobby_error(&start).is_some());
    }

    fn refused(out: &LobbyOutcome) -> bool {
        lobby_error(out).is_some()
    }

    /// A table for decks of sixty takes a legal list too, and keeps its name
    /// between it and its player; the formats that deal the decks take none.
    #[test]
    fn a_constructed_lobby_takes_your_own_deck_and_a_cube_none() {
        let mut m = LobbyManager::new();
        let set = |m: &mut LobbyManager, conn, decklist: &str, name: &str| {
            m.handle(ConnId(conn), ClientMsg::SetLobbyDeck { decklist: decklist.into(), name: name.into() })
        };
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        assert_eq!(lobby_error(&set(&mut m, 1, "1 Island", "")).as_deref(), Some("not in a lobby"));

        create(&mut m, 1, LobbyFormat::Cube, TableSettings::default());
        assert!(lobby_error(&set(&mut m, 1, "60 Island", "")).unwrap().contains("Cube"));
        m.handle(ConnId(1), ClientMsg::LeaveLobby);

        let lobby_id = create(&mut m, 1, LobbyFormat::Constructed, TableSettings::default()).id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        assert!(lobby_error(&set(&mut m, 1, "1 Island", "")).is_some(), "too few cards");
        assert!(lobby_error(&set(&mut m, 1, "55 Island\n5 Grizzly Bears", "")).is_some(), "five copies");
        let out = set(&mut m, 1, "56 Island\n4 Grizzly Bears", "Bears");
        assert_eq!(info_for(&out, ConnId(1)).member_decks, [Some("Bears".into()), None]);
        assert_eq!(info_for(&out, ConnId(2)).member_decks, [Some(THEIR_OWN_DECK.into()), None]);

        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("host start");
        let bears = |seat: usize| {
            let p = &start.state.players[seat];
            p.library.iter().chain(&p.hand).filter(|c| c.definition.name == "Grizzly Bears").count()
        };
        assert_eq!((bears(0), bears(1)), (4, 0));
        let stock = start.state.players[1].library.iter().map(|c| c.definition.name).collect::<Vec<_>>();
        let is = |d: &&StockDeck| {
            let mut cards: Vec<_> = d.main.iter().map(|f| crate::cube::card_def(*f).name).collect();
            let mut stock = stock.clone();
            cards.sort_unstable();
            stock.sort_unstable();
            cards == stock
        };
        let modern = stock_decks::of_pool(CardPool::Modern);
        let theirs = modern.into_iter().find(is).expect("a stock deck of the table's pool");
        assert_eq!(start.state.players[1].sideboard.len(), theirs.side.len(), "and its sideboard");
    }

    /// The host says which cards the decks may have. Whoever's no longer will
    /// do is told so, and the stock decks change with it.
    #[test]
    fn a_host_picks_the_card_pool() {
        let mut m = LobbyManager::new();
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        let of = |cards| TableSettings { cards, ..Default::default() };
        let info = create(&mut m, 1, LobbyFormat::Constructed, of(CardPool::Pauper));
        assert_eq!(info.settings.cards, CardPool::Pauper);
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: info.id });
        let dealt = |m: &LobbyManager| {
            let Stock::Sixty(decks) = &m.lobbies[0].stock else { panic!() };
            assert_ne!(decks[0].name, decks[1].name);
            decks.iter().map(|d| d.pool).collect::<Vec<_>>()
        };
        assert_eq!(dealt(&m), [CardPool::Pauper; 2]);
        let set = |m: &mut LobbyManager, conn, decklist: &str| {
            m.handle(ConnId(conn), ClientMsg::SetLobbyDeck { decklist: decklist.into(), name: "Mine".into() })
        };
        let lotus = "59 Swamp\n1 Black Lotus\n";
        assert!(lobby_error(&set(&mut m, 2, lotus)).unwrap().contains("Black Lotus isn't legal in Pauper"));
        assert!(!refused(&set(&mut m, 1, "56 Mountain\n4 Lightning Bolt\n")));
        let configure = |m: &mut LobbyManager, cards| m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: of(cards) });
        let out = configure(&mut m, CardPool::Vintage);
        assert!(!refused(&out));
        assert_eq!(info_for(&out, ConnId(1)).member_decks, [Some("Mine".into()), None]);
        assert_eq!(dealt(&m), [CardPool::Vintage; 2]);
        assert!(!refused(&set(&mut m, 2, lotus)));
        assert!(refused(&set(&mut m, 2, "58 Swamp\n1 Black Lotus\n\nSideboard\n1 Black Lotus\n")), "restricted");
        let out = configure(&mut m, CardPool::Pioneer);
        assert_eq!(out.sends.iter().filter(|(_, m)| matches!(m, ServerMsg::LobbyError { .. })).count(), 2, "both decks go");
        assert_eq!(info_for(&out, ConnId(2)).member_decks, [None, None]);
        // The other formats have no such choice.
        m.handle(ConnId(2), ClientMsg::LeaveLobby);
        m.handle(ConnId(1), ClientMsg::LeaveLobby);
        assert_eq!(create(&mut m, 1, LobbyFormat::Cube, of(CardPool::Pauper)).settings.cards, CardPool::default());
    }

    /// A host bans Universes Beyond: no stock deck, dealt deck or pack has any,
    /// nobody can bring one, and those who had are told.
    #[test]
    fn a_table_can_ban_universes_beyond() {
        let old = TableSettings { cards: CardPool::Legacy, seats: 2, ..Default::default() };
        let ban = TableSettings { no_universes_beyond: true, ..old };
        let in_game = |state: &GameState| {
            let cards = state.players.iter().flat_map(|p| p.library.iter().chain(&p.hand).chain(&p.command).chain(&p.sideboard));
            cards.map(|c| c.definition.name).filter(|n| is_universes_beyond(n)).collect::<Vec<_>>()
        };
        // Where it isn't a choice, there are none.
        let sets = crate::fra_mode::FRA_SHEET.iter().map(|(name, _)| *name);
        let sets = sets.chain(crate::sos_mode::all_sos_cards().into_iter().map(|f| crate::cube::card_def(f).name));
        assert_eq!(sets.filter(|n| is_universes_beyond(n)).count(), 0);
        // Where it is, there are some, and enough is left without.
        assert!(!beyond(&crate::draft::draft_pool()).is_empty());
        let mut draft = Picking::new(LobbyFormat::Cube, None, ban, 2, Instant::now()).unwrap();
        for _ in 0..10 {
            assert_eq!(in_game(&build_lobby_state(LobbyFormat::Cube, None, ban).0), [""; 0]);
            let Stock::Pod(field) = build_lobby_state(LobbyFormat::Commander, None, TableSettings { seats: 4, ..ban }).1 else { panic!() };
            assert_eq!(field.iter().flat_map(|d| beyond(d.commanders.iter().chain(d.main.iter()))).count(), 0);
        }
        while !draft.over() {
            let view = draft.view(0, Vec::new(), None, Instant::now());
            assert!(!view.pack.is_empty() && !view.pack.iter().any(|n| is_universes_beyond(n)), "{:?}", view.pack);
            draft.pass(Instant::now());
        }
        let mut m = LobbyManager::new();
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        assert!(!create(&mut m, 1, LobbyFormat::Sealed, ban).settings.no_universes_beyond, "nothing to ban");
        m.handle(ConnId(1), ClientMsg::LeaveLobby);
        let lobby_id = create(&mut m, 1, LobbyFormat::Constructed, old).id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let deck = |m: &mut LobbyManager, conn, text: &str| {
            m.handle(ConnId(conn), ClientMsg::SetLobbyDeck { decklist: text.into(), name: "Mine".into() })
        };
        let ringed = "56 Swamp\n1 Delighted Halfling\n3 Orcish Bowmasters\n\nSideboard\n3 Duress\n";
        assert!(!refused(&deck(&mut m, 1, BURN)));
        assert!(!refused(&deck(&mut m, 2, ringed)));
        let out = m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: ban });
        let told: Vec<_> = out.sends.iter().filter(|(_, m)| matches!(m, ServerMsg::LobbyError { .. })).map(|(c, _)| *c).collect();
        assert_eq!(told, [ConnId(2)]);
        assert!(lobby_error(&out).unwrap().contains("Delighted Halfling; Orcish Bowmasters"), "{:?}", lobby_error(&out));
        let info = info_for(&out, ConnId(1));
        assert_eq!((info.settings, info.member_decks), (ban, vec![Some("Mine".into()), None]));
        assert!(refused(&deck(&mut m, 2, ringed)));
        assert!(refused(&deck(&mut m, 2, &BURN.replace("Duress", "Orcish Bowmasters"))), "nor in the sideboard");
        assert!(!refused(&deck(&mut m, 2, BURN)));
        // A draft goes on with the cards it began with.
        m.handle(ConnId(2), ClientMsg::LeaveLobby);
        m.handle(ConnId(1), ClientMsg::LeaveLobby);
        create(&mut m, 1, LobbyFormat::Cube, TableSettings { draft: true, ..ban });
        m.handle(ConnId(1), ClientMsg::StartLobby);
        let settings = TableSettings { allow_cheats: true, ..Default::default() };
        let settings = info_for(&m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings }), ConnId(1)).settings;
        assert!(settings.no_universes_beyond && settings.allow_cheats);
    }

    /// Everyone sees each Commander deck's bracket, and only its player which
    /// cards make it. A host can have a highest one, for the stock decks too.
    #[test]
    fn a_table_can_have_a_highest_bracket() {
        let four = TableSettings { seats: 4, max_bracket: 3, ..Default::default() };
        for _ in 0..5 {
            let Stock::Pod(field) = build_lobby_state(LobbyFormat::Commander, None, four).1 else { panic!() };
            assert!(field.iter().all(|d| bracket_of(&d.commanders, &d.main).bracket <= 3));
        }
        let mut m = LobbyManager::new();
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        assert_eq!(create(&mut m, 1, LobbyFormat::Constructed, four).settings.max_bracket, 0, "no brackets there");
        assert_eq!(m.lobbies[0].info(m.bot_policy, &m.conn_look, Some(ConnId(1))).brackets, []);
        m.handle(ConnId(1), ClientMsg::LeaveLobby);
        let lobby_id = create(&mut m, 1, LobbyFormat::Commander, TableSettings::default()).id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let armed = "Commander\n1 Grand Arbiter Augustin IV\n\nDeck\n1 Armageddon\n1 Rhystic Study\n48 Plains\n49 Island\n";
        let deck = |m: &mut LobbyManager, conn, text: &str| {
            m.handle(ConnId(conn), ClientMsg::SetLobbyDeck { decklist: text.into(), name: String::new() })
        };
        let out = deck(&mut m, 2, armed);
        assert!(!refused(&out), "{:?}", lobby_error(&out));
        let seen = |out: &LobbyOutcome, conn| info_for(out, ConnId(conn)).brackets;
        let (anns, bobs) = (seen(&out, 1), seen(&out, 2));
        assert_eq!((anns.len(), anns[2..].to_vec()), (4, vec![None, None]), "nobody is there yet");
        assert_eq!(anns[1].as_ref().unwrap(), &SeatBracket {
            bracket: 5,
            why: vec!["mass land denial".into(), "2 Game Changers".into()],
        });
        assert_eq!(bobs[1].as_ref().unwrap().why, [
            "mass land denial: Armageddon",
            "2 Game Changers: Grand Arbiter Augustin IV, Rhystic Study",
        ]);
        // The host's rule comes later than the deck.
        let settings = TableSettings { max_bracket: 3, ..Default::default() };
        let out = m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings });
        assert_eq!(info_for(&out, ConnId(1)).settings.max_bracket, 3);
        let why = lobby_error(&out).expect("Bob is told");
        assert!(why.starts_with("this table is for decks up to bracket 3, and yours is a 5: mass land denial"), "{why}");
        assert!(seen(&out, 1).iter().flatten().all(|deck| deck.bracket <= 3));
        assert!(refused(&deck(&mut m, 2, armed)));
        assert!(!refused(&deck(&mut m, 2, &armed.replace("Armageddon", "Wrath of God"))));
    }

    /// Whoever asks is shown how likely each deck is to win, as they change,
    /// from the first moment there are decks.
    #[test]
    fn a_player_can_ask_for_each_decks_chance() {
        let mut m = LobbyManager::new();
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        let ask = |m: &mut LobbyManager, show| info_for(&m.handle(ConnId(1), ClientMsg::WinOdds { show }), ConnId(1)).odds;
        for (format, seats) in [
            (LobbyFormat::Constructed, 2),
            (LobbyFormat::Cube, 2),
            (LobbyFormat::Sos, 2),
            (LobbyFormat::Commander, 4),
        ] {
            assert_eq!(create(&mut m, 1, format, TableSettings::default()).odds, Odds::Ask);
            let Odds::Shown(odds) = ask(&mut m, true) else { panic!("{format:?}") };
            assert_eq!(odds.len(), seats);
            assert!(odds.iter().all(|p| *p > 0) && odds.iter().sum::<u16>().abs_diff(1000) < 4, "{odds:?}");
            assert_eq!(ask(&mut m, false), Odds::Ask);
            m.handle(ConnId(1), ClientMsg::LeaveLobby);
        }
        // Not before there are decks.
        let draft = TableSettings { draft: true, ..Default::default() };
        for (format, settings) in [(LobbyFormat::Sealed, TableSettings::default()), (LobbyFormat::Cube, draft)] {
            assert_eq!(create(&mut m, 1, format, settings).odds, Odds::None);
            assert_eq!(ask(&mut m, true), Odds::None);
            m.handle(ConnId(1), ClientMsg::LeaveLobby);
        }
        // They change with the decks, for the one who asked.
        let lobby_id = create(&mut m, 1, LobbyFormat::Constructed, TableSettings::default()).id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let before = ask(&mut m, true);
        let lands = ClientMsg::SetLobbyDeck { decklist: "60 Mountain\n".into(), name: String::new() };
        let out = m.handle(ConnId(2), lands);
        let Odds::Shown(after) = info_for(&out, ConnId(1)).odds else { panic!() };
        assert!(after[0] > 900 && Odds::Shown(after) != before, "nothing but lands doesn't win");
        assert_eq!(info_for(&out, ConnId(2)).odds, Odds::Ask);
    }

    /// `conn` opens a lobby: how it looks to them.
    fn create(m: &mut LobbyManager, conn: u64, format: LobbyFormat, settings: TableSettings) -> LobbyInfo {
        let out = m.handle(ConnId(conn), ClientMsg::CreateLobby { name: "game".into(), format, settings });
        info_for(&out, ConnId(conn))
    }

    /// Planes go with every format; the archenemy and the emperors only with
    /// Commander, whose table is as large as they need.
    #[test]
    fn a_host_picks_a_variant() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let of = |variant| TableSettings { variant, ..Default::default() };
        let game = |m: &mut LobbyManager, format, settings| {
            let info = create(m, 1, format, settings);
            let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("bots fill the seats");
            m.register(ConnId(1));
            assert_eq!(start.state.players.len(), info.capacity);
            (info.settings, start.state)
        };
        for format in [LobbyFormat::Constructed, LobbyFormat::Sos, LobbyFormat::Commander] {
            let (settings, state) = game(&mut m, format, of(Variant::Planechase));
            assert_eq!(settings.variant, Variant::Planechase);
            assert_eq!(state.face_up_planes().len(), 1, "{format:?}");
        }
        // The Horde sits at the end, and nobody at the table is it.
        for (lead, seats, commander) in [(2, 1, false), (9, 3, true)] {
            let settings = TableSettings { lead, seats, best_of_three: true, ..of(Variant::Horde) };
            let format = if commander { LobbyFormat::Commander } else { LobbyFormat::Jumpstart };
            let info = create(&mut m, 1, format, settings);
            assert_eq!((info.capacity, info.settings.best_of_three), (usize::from(seats).max(2), false));
            let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("bots fill the seats");
            m.register(ConnId(1));
            let horde = start.state.horde.as_ref().unwrap();
            assert!(lead > 5 || horde.army == crate::horde::Army::Goblins);
            assert_eq!((horde.seat, start.seats.len(), start.table.seats.len()), (info.capacity, info.capacity + 1, info.capacity));
            assert_eq!(start.seat_labels.last().unwrap(), "The Horde");
        }
        for variant in [Variant::Archenemy, Variant::Emperor] {
            assert_eq!(game(&mut m, LobbyFormat::Constructed, of(variant)).0.variant, Variant::None);
        }
        // Two against two: the host's partner is the seat they say, or the next.
        for (lead, partner) in [(0, 1), (2, 1), (4, 3), (9, 3)] {
            let settings = TableSettings { lead, seats: 2, ..of(Variant::TwoHeadedGiant) };
            let (settings, state) = game(&mut m, LobbyFormat::Commander, settings);
            assert_eq!((settings.seats, usize::from(settings.lead)), (4, partner + 1));
            assert!(state.same_team(0, partner) && state.teams.len() == 2);
            assert_eq!(state.effective_life(0), 60);
        }
        for (format, draft) in [(LobbyFormat::Sealed, false), (LobbyFormat::Cube, true), (LobbyFormat::Constructed, false)] {
            let info = create(&mut m, 1, format, TableSettings { draft, ..of(Variant::TwoHeadedGiant) });
            assert_eq!((info.settings.variant, info.capacity), (Variant::TwoHeadedGiant, 4), "{format:?}");
            m.handle(ConnId(1), ClientMsg::LeaveLobby);
        }
        let (settings, state) = game(&mut m, LobbyFormat::Commander, of(Variant::Emperor));
        assert_eq!((settings.seats, state.teams.len()), (6, 2));
        assert!(settings.lead == 1 && state.players[0].is_emperor && state.players[3].is_emperor);
        let third = TableSettings { lead: 3, seats: 2, ..of(Variant::Archenemy) };
        let (settings, state) = game(&mut m, LobbyFormat::Commander, third);
        assert_eq!((settings.seats, settings.lead), (3, 3), "two against one, at least");
        assert_eq!((state.archenemy, state.active_player_idx), (Some(2), 2));
        // Without it the table keeps the seats it has.
        create(&mut m, 1, LobbyFormat::Commander, of(Variant::Emperor));
        let info = info_for(&m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: of(Variant::None) }), ConnId(1));
        assert_eq!((info.capacity, info.settings.seats), (6, 6));
    }

    /// Two packs make a deck of Jumpstart, which everyone may know; Momir takes none.
    #[test]
    fn packs_are_picked_and_momir_needs_no_deck() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let deck = |decklist: String| ClientMsg::SetLobbyDeck { decklist, name: "Mine".into() };
        create(&mut m, 1, LobbyFormat::Jumpstart, TableSettings::default());
        assert!(refused(&m.handle(ConnId(1), deck("40 Mountain".into()))));
        let info = info_for(&m.handle(ConnId(1), deck(jumpstart::list([0, 18]))), ConnId(1));
        assert_eq!(info.member_decks, [Some("Angels and Goblins".to_string())]);
        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.unwrap();
        assert!(characters::by_label(&start.seat_labels[1]).is_some() && start.seat_labels[1].contains(" and "));
        let cards = |seat: usize| start.state.players[seat].library.iter().map(|c| c.definition.name).collect::<Vec<_>>();
        assert!(cards(0).contains(&"Serra Angel") && cards(0).contains(&"Goblin Chieftain") && cards(1).len() == 40);

        m.register(ConnId(1));
        let info = create(&mut m, 1, LobbyFormat::Momir, TableSettings { best_of_three: true, seats: 3, ..Default::default() });
        assert!(info.capacity == 3 && !info.settings.best_of_three);
        assert!(refused(&m.handle(ConnId(1), deck("60 Mountain".into()))));
        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.unwrap();
        assert!(start.state.players.iter().all(|p| p.command.len() == 1 && p.library.len() == 60));
    }

    /// The other games with commanders are dealt their own decks and life, the
    /// house's rules go on top, and only one of the roles is known.
    #[test]
    fn a_host_picks_the_kind_of_commander_and_the_rules_of_the_house() {
        use crate::house::HouseRules;
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let game = |m: &mut LobbyManager, format, settings| {
            let info = create(m, 1, format, settings);
            let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("bots fill the seats");
            m.register(ConnId(1));
            (info.settings, start.state)
        };
        for (kind, life, cards) in
            [(CommanderKind::Brawl, 30, 60), (CommanderKind::Oathbreaker, 20, 60), (CommanderKind::Pauper, 30, 100)]
        {
            let settings = TableSettings { kind, seats: 3, max_bracket: 2, ..Default::default() };
            let (settings, state) = game(&mut m, LobbyFormat::Commander, settings);
            assert_eq!((settings.kind, settings.max_bracket), (kind, 0), "brackets are Commander's");
            for p in &state.players {
                assert_eq!((p.life, p.library.len() + p.hand.len() + p.command.len()), (life, cards), "{kind:?}");
            }
        }
        let house = HouseRules { life: 55, free_mulligan: true, no_commander_damage: true, clock_minutes: 20 };
        let (settings, state) = game(&mut m, LobbyFormat::Commander, TableSettings { house, ..Default::default() });
        assert_eq!((settings.house, state.house), (house, house));
        assert!(state.players.iter().all(|p| p.life == 55));
        // There is no damage of commanders where there are none.
        let elsewhere = TableSettings { house, kind: CommanderKind::Brawl, ..Default::default() };
        let (settings, state) = game(&mut m, LobbyFormat::Cube, elsewhere);
        assert_eq!((settings.kind, settings.house.no_commander_damage), (CommanderKind::Commander, false));
        assert_eq!((state.players.len(), state.players[0].life), (2, 55));
        let kingdoms = TableSettings { variant: Variant::Kingdoms, seats: 2, ..Default::default() };
        let (settings, state) = game(&mut m, LobbyFormat::Commander, kingdoms);
        assert_eq!((settings.seats, state.kingdom.is_some()), (4, true));
    }

    /// Two friends and two bots draft Commander decks, two cards at a time, and play them
    /// at one table, as often as they like.
    #[test]
    fn friends_draft_commander_decks() {
        use crate::fra_mode::SealedSet;
        let mut m = LobbyManager::new();
        for (c, name) in [(1, "Ann"), (2, "Bob")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        let set = SealedSet::Printed(crate::boosters::SetCode::new("cmr").unwrap());
        let asked = TableSettings { kind: CommanderKind::Draft, set, max_bracket: 2, no_universes_beyond: true, ..Default::default() };
        let info = create(&mut m, 1, LobbyFormat::Commander, asked);
        assert_eq!(info.settings, TableSettings { seats: 4, draft: true, kind: CommanderKind::Draft, set, ..Default::default() });
        // One that has no such packs is as good as none, and another kind isn't drafted.
        let ask = |m: &mut LobbyManager, settings| info_for(&m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings }), ConnId(1));
        let other = ask(&mut m, TableSettings { set: SealedSet::Sos, ..info.settings }).settings.set;
        assert_eq!(other, SealedSet::Printed(crate::command_draft::newest()));
        let brawl = ask(&mut m, TableSettings { kind: CommanderKind::Brawl, ..info.settings });
        assert_eq!((brawl.settings.draft, brawl.settings.set), (false, SealedSet::default()));
        assert!(m.lobbies[0].all_have_decks());
        assert_eq!(ask(&mut m, info.settings).settings, info.settings);

        let burn = ClientMsg::SetLobbyDeck { decklist: "Commander\n1 Krenko, Mob Boss\n\nDeck\n59 Mountain".into(), name: String::new() };
        assert!(lobby_error(&m.handle(ConnId(1), burn)).is_some_and(|why| why.contains("drafts their deck")));
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: info.id });
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        let [ann, bob] = [1, 2].map(|c| draft_view(&out, c).expect("a pack"));
        assert_eq!((ann.pick, ann.pack.len(), &ann.waiting[..]), (1, 20, &[0, 1][..]), "the bots are quick");
        // One card alone isn't a pick.
        let out = m.handle(ConnId(1), ClientMsg::DraftPick { pick: 1, card: 4, also: None });
        assert_eq!((draft_view(&out, 1).unwrap().taking, draft_view(&out, 2).unwrap().waiting), (None, vec![0, 1]));
        let out = m.handle(ConnId(1), ClientMsg::DraftPick { pick: 1, card: 4, also: Some(2) });
        let seen = draft_view(&out, 1).unwrap();
        assert_eq!((seen.taking, seen.also, &draft_view(&out, 2).unwrap().waiting[..]), (Some(4), Some(2), &[1][..]));
        let out = m.handle(ConnId(2), ClientMsg::DraftPick { pick: 1, card: 0, also: Some(1) });
        let [anns, bobs] = [1, 2].map(|c| draft_view(&out, c).unwrap());
        assert_eq!((anns.pick, anns.pack.len(), anns.picks.len()), (2, 18, 2));
        assert!([4, 2].iter().all(|at| anns.picks.contains(&ann.pack[*at])) && bobs.picks.contains(&bob.pack[1]));

        let mut pick = 2;
        let out = loop {
            let mut out = LobbyOutcome::default();
            for c in [1, 2] {
                out = m.handle(ConnId(c), ClientMsg::DraftPick { pick, card: 0, also: Some(1) });
            }
            match draft_view(&out, 1) {
                Some(view) if view.pick > pick => pick = view.pick,
                _ => break out,
            }
        };
        assert!(out.sends.is_empty() || draft_view(&out, 1).is_some(), "there is no more to pick");
        let out = loop {
            let out = m.tick(Instant::now());
            if !out.sends.is_empty() {
                break out;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        let info = info_for(&out, ConnId(1));
        let (_, deck) = built(&info);
        assert!(!deck.commanders.is_empty() && deck.commanders.len() + deck.main.len() == 60, "{:?}", info.draft);
        assert_eq!((info.odds, info.brackets.len()), (Odds::Ask, 0));
        let Odds::Shown(odds) = m.lobbies[0].odds() else { panic!("there are four decks") };
        assert!(odds.len() == 4 && odds.iter().all(|n| *n > 0));

        // Nobody plays without a commander.
        let Some(DraftStage::Built { your_deck, .. }) = &info.draft else { panic!("no decks") };
        let (commander, rest) = your_deck.split_once("\n\n").unwrap();
        let rest = rest.replace("Sideboard\n", &format!("Sideboard\n{}\n", commander.strip_prefix("Commander\n").unwrap()));
        let why = lobby_error(&m.handle(ConnId(1), ClientMsg::Sideboard { decklist: rest.clone() })).unwrap();
        assert!(why.contains("commander"), "{why}");
        m.handle(ConnId(1), ClientMsg::DeckSoFar { decklist: rest.clone() });
        let begun = m.lobbies[0].draft.as_ref().map(|draft| matches!(draft, TableDraft::Built(built) if built.begun(0).is_some()));
        assert_eq!(begun, Some(true));
        let fewer = your_deck.clone();
        assert_eq!(lobby_error(&m.handle(ConnId(1), ClientMsg::Sideboard { decklist: fewer })), None);

        m.handle(ConnId(1), ClientMsg::NextGame { ready: true, go_first: true });
        let start = m.handle(ConnId(2), ClientMsg::NextGame { ready: true, go_first: true }).start;
        let state = begin(&mut m, start, 5);
        assert_eq!(state.players.len(), 4);
        for player in &state.players {
            assert_eq!((player.life, player.library.len() + player.command.len()), (40, 60), "{}", player.name);
            assert!(!player.command.is_empty() && player.sideboard.is_empty());
        }
        assert_eq!((state.players[0].name.as_str(), state.players[1].name.as_str()), ("Ann", "Bob"));
        assert!(state.players[2].name.contains(": "), "{} has a deck that is led", state.players[2].name);
        // And again, with the same decks.
        m.match_over(5, Some(Some(0)), Instant::now());
        let [ann, _] = both_back(&mut m, [11, 12], Instant::now());
        assert!(matches!(ann.draft, Some(DraftStage::Built { your_deck: now, .. }) if now == *your_deck));
    }

    /// Packs of any set there is enough of: opened for a deck each, or drafted.
    #[test]
    fn a_host_picks_a_real_set() {
        use crate::fra_mode::SealedSet;
        let code = crate::boosters::SetCode::new("zen").unwrap();
        let zendikar: Vec<_> = crate::boosters::of(code).unwrap().all().map(|f| crate::cube::card_def(f).name).collect();
        let settings = TableSettings { set: SealedSet::Printed(code), ..Default::default() };
        let mut m = LobbyManager::new();
        let out = sealed_pools(&mut m, settings);
        let (_, deck) = built(&info_for(&out, ConnId(1)));
        assert!(deck.sideboard.len() > 70 && names_of(&deck.sideboard).iter().all(|n| zendikar.contains(n)));

        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let drafted = create(&mut m, 1, LobbyFormat::Sealed, TableSettings { draft: true, seats: 3, ..settings });
        assert_eq!((drafted.settings.set, drafted.settings.seats), (settings.set, 3));
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        let pack = out.sends.iter().find_map(|(_, msg)| match msg {
            ServerMsg::Draft(view) => Some(view.pack.clone()),
            _ => None,
        });
        assert!(pack.unwrap().iter().all(|n| zendikar.contains(&&**n)));
        // One that nobody has the cards of is as good as none.
        let gone = SealedSet::Printed(crate::boosters::SetCode::new("abcd").unwrap());
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        assert_eq!(create(&mut m, 1, LobbyFormat::Sealed, TableSettings { set: gone, ..settings }).settings.set, SealedSet::default());
    }

    /// The host brings a cube of their own: it is what the decks are dealt from,
    /// or what is drafted, and it stays with the table.
    #[test]
    fn a_host_brings_a_cube() {
        let mut names: Vec<_> = crate::draft::draft_pool().iter().map(|f| crate::cube::card_def(*f).name).collect();
        names.sort_unstable();
        names.dedup();
        names.retain(|name| !crate::draft::is_free_land(name));
        let list = names[..400].join("\n");
        let ours = |state: &GameState| {
            let mut cards = state.players.iter().flat_map(|p| p.library.iter()).map(|c| c.definition.name);
            cards.all(|name| crate::draft::is_free_land(name) || names[..400].contains(&name))
        };
        let mut m = LobbyManager::new();
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        let bring = |m: &mut LobbyManager, conn, list: &str| {
            m.handle(ConnId(conn), ClientMsg::SetCube { name: "Ours".into(), list: list.into() })
        };
        create(&mut m, 1, LobbyFormat::Sos, TableSettings::default());
        assert!(refused(&bring(&mut m, 1, &list)), "not a cube game");
        m.handle(ConnId(1), ClientMsg::LeaveLobby);
        let lobby_id = create(&mut m, 1, LobbyFormat::Cube, TableSettings::default()).id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        assert!(refused(&bring(&mut m, 2, &list)), "a guest");
        assert!(refused(&bring(&mut m, 1, "1 Grizzly Bears")), "too few");
        let cube = Some(CubeInfo { name: "Ours".into(), cards: 400 });
        assert_eq!(info_for(&bring(&mut m, 1, &list), ConnId(2)).cube, cube);
        assert!(ours(&m.lobbies[0].state));
        assert_eq!(info_for(&bring(&mut m, 1, ""), ConnId(2)).cube, None);

        // All of it Universes Beyond: nothing is left at a table without.
        let beyond: Vec<_> = crate::card_registry::all_known_factories().iter().map(|f| crate::cube::card_def(*f).name).collect();
        let beyond: Vec<_> = beyond.into_iter().filter(|n| is_universes_beyond(n)).take(100).collect();
        assert!(!refused(&bring(&mut m, 1, &beyond.join("\n"))));
        let ban = TableSettings { no_universes_beyond: true, draft: true, ..Default::default() };
        assert!(refused(&m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: ban })));

        // A draft of it, and the table as it is written down.
        bring(&mut m, 1, &list);
        m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: ban });
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        let packs = out.sends.iter().filter_map(|(_, msg)| match msg {
            ServerMsg::Draft(view) => Some(&view.pack),
            _ => None,
        });
        assert!(packs.flatten().all(|name| names[..400].contains(&name.as_str()) && !is_universes_beyond(name)));
        assert!(refused(&bring(&mut m, 1, "")), "it is dealt");
        let lobby = &m.lobbies[0];
        let saved = SavedTable::new(&lobby.table(), None, lobby.draft.as_ref(), None, Instant::now()).unwrap();
        let again: SavedTable = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        let table = again.restore(Instant::now()).expect("it has all of its cards");
        assert_eq!(table.cube.map(|cube| (cube.name.clone(), cube.cards.len())), Some(("Ours".into(), 400)));
        assert!(matches!(table.draft, Some(TableDraft::Picking(_))));
    }

    /// Two to four seats at a Commander table, never fewer than its players.
    #[test]
    fn a_commander_host_picks_the_number_of_seats() {
        let mut m = LobbyManager::new();
        for c in 1..=3 {
            m.register(ConnId(c));
        }
        let seats = |seats| TableSettings { seats, ..Default::default() };
        let info = create(&mut m, 1, LobbyFormat::Commander, seats(0));
        assert_eq!((info.capacity, info.settings.seats), (4, 4), "four unless they say");
        m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: info.id });
        let set = |m: &mut LobbyManager, s| m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: s });

        // The bot makes room for the two of them.
        let info = info_for(&set(&mut m, seats(2)), ConnId(2));
        assert_eq!((info.capacity, info.players, info.bots), (2, 2, 0));
        let info = info_for(&set(&mut m, seats(3)), ConnId(2));
        assert_eq!((info.capacity, info.settings.seats), (3, 3));
        // An older client's settings don't say.
        let info = info_for(&set(&mut m, TableSettings { private: true, ..seats(0) }), ConnId(1));
        assert_eq!((info.capacity, info.settings.private), (3, true));
        let info = info_for(&set(&mut m, seats(9)), ConnId(1));
        assert_eq!((info.capacity, info.settings.seats, info.brackets.len()), (6, 6, 6), "six at most");
        let info = info_for(&set(&mut m, seats(3)), ConnId(1));
        m.handle(ConnId(3), ClientMsg::JoinByCode { code: info.code });
        assert!(lobby_error(&set(&mut m, seats(2))).is_some(), "three players, two seats");

        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("host start");
        assert_eq!((start.seats.len(), start.state.players.len()), (3, 3));
        assert!(start.state.players.iter().all(|p| p.life == 40));

        // The other formats are for two unless they say.
        for (asked, has) in [(0, 2), (4, 4), (9, 6)] {
            assert_eq!(create(&mut m, 1, LobbyFormat::Constructed, seats(asked)).settings.seats, has);
            let start = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("bots fill the seats");
            assert_eq!(start.state.players.len(), usize::from(has));
            assert!(start.state.players.iter().all(|p| p.life == 20 && p.command.is_empty()));
            m.register(ConnId(1));
        }
    }

    #[test]
    fn the_move_timer_is_long_enough_to_read_a_card() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let timer = |m: &mut LobbyManager, move_seconds| {
            m.handle(ConnId(1), ClientMsg::LeaveLobby);
            create(m, 1, LobbyFormat::Cube, TableSettings { move_seconds, ..Default::default() }).settings.move_seconds
        };
        assert_eq!([0, 1, 60].map(|s| timer(&mut m, s)), [0, 10, 60]);
        m.move_seconds = 45;
        assert_eq!([0, 60].map(|s| timer(&mut m, s)), [45, 60], "the server's own, unless the host sets one");
    }

    /// The host can free any seat but their own. The player who had it is told,
    /// is among the open lobbies again, and doesn't get back in.
    #[test]
    fn the_host_can_take_someone_off_the_table() {
        let mut m = LobbyManager::new();
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        m.handle(ConnId(2), ClientMsg::JoinMatch { name: "Bob".into() });
        let lobby_id = create(&mut m, 1, LobbyFormat::Commander, TableSettings::default()).id;
        m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let remove = |m: &mut LobbyManager, conn, slot, name: Option<&str>| {
            m.handle(ConnId(conn), ClientMsg::RemoveFromLobby { slot, name: name.map(String::from) })
        };

        assert!(refused(&remove(&mut m, 2, 1, None)), "not the host");
        assert!(refused(&remove(&mut m, 1, 0, Some("Player"))), "their own seat");
        assert!(refused(&remove(&mut m, 1, 1, Some("Bob"))), "Bob isn't in that one any more");
        assert!(refused(&remove(&mut m, 1, 3, None)), "a player, not a bot");
        // The first of the two bots.
        let info = info_for(&remove(&mut m, 1, 1, None), ConnId(1));
        assert_eq!((info.players, info.bots), (2, 1));

        let out = remove(&mut m, 1, 2, Some("Bob"));
        assert_eq!(info_for(&out, ConnId(1)).players, 1);
        let told: Vec<_> = out.sends.iter().filter(|(c, _)| *c == ConnId(2)).map(|(_, m)| m).collect();
        assert!(matches!(told[..], [ServerMsg::LobbyList { .. }, ServerMsg::LobbyError { .. }]), "{told:?}");
        assert!(refused(&m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id })));
    }

    /// Start this match as the driver would: seat `i`'s token is `token i`.
    fn begin(m: &mut LobbyManager, start: Option<StartMatch>, match_id: u64) -> GameState {
        let StartMatch { mut table, state, .. } = start.expect("a match starts");
        for (i, seat) in table.seats.iter_mut().enumerate() {
            if let TableSeat::Player(who) = seat {
                who.token = format!("token {i}");
            }
        }
        m.tables.insert(match_id, table);
        state
    }

    /// Start the lobby `host` is in and play it to the end.
    pub(super) fn play_out(m: &mut LobbyManager, host: u64, match_id: u64, ended: Instant) {
        let start = m.handle(ConnId(host), ClientMsg::StartLobby).start;
        begin(m, start, match_id);
        m.match_over(match_id, Some(Some(0)), ended);
    }

    /// The players of a match hear that it is over before the lobby server does. One who
    /// was back that soon was told that the game is still being played.
    #[test]
    fn back_at_the_table_before_its_match_is_known_to_be_over() {
        let mut server = Driver::<()>::new(LobbyOptions::default());
        let lobby_id = create(&mut server.mgr, 1, LobbyFormat::Constructed, TableSettings::default()).id;
        server.mgr.register(ConnId(2));
        server.mgr.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let start = server.mgr.handle(ConnId(1), ClientMsg::StartLobby).start;
        begin(&mut server.mgr, start, 7);
        // Whoever has the token wants to go back.
        let back = |server: &mut Driver<()>, id: u64, token: &str| {
            let (seat, client) = crate::server::seat_pair();
            server.connected(ConnId(id), seat, ());
            client.tx.send(ClientMsg::PlayAgain { token: token.into() }).unwrap();
            server.serve_one(ConnId(id));
            client
        };
        // What they are told: the table, or that they can't.
        let heard = |c: &crate::server::ClientChannel| {
            c.rx.try_iter().find_map(|m| match m {
                ServerMsg::LobbyJoined { .. } => Some(true),
                ServerMsg::LobbyError { .. } => Some(false),
                _ => None,
            })
        };
        let now = Instant::now();
        let (ann, bob) = (back(&mut server, 3, "token 0"), back(&mut server, 4, "token 1"));
        server.see_to_early(now);
        assert_eq!((heard(&ann), heard(&bob)), (None, None), "the match may be about to say so");
        server.see_to_early(now + 2 * EARLY);
        assert_eq!((heard(&ann), heard(&bob)), (Some(false), Some(false)), "it isn't");
        let ann = back(&mut server, 5, "token 0");
        server.mgr.match_over(7, Some(Some(0)), now);
        server.see_to_early(now);
        assert_eq!(heard(&ann), Some(true));
    }

    const BURN: &str = "Deck\n56 Mountain\n4 Shock\n\nSideboard\n3 Duress\n";

    /// Ann and Bob, on connections 1 and 2, at a table for a match, Bob with
    /// a deck and a sideboard of his own.
    pub(super) fn a_match(m: &mut LobbyManager) -> LobbyInfo {
        for (c, name) in [(1, "Ann"), (2, "Bob")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        let settings = TableSettings { best_of_three: true, ..Default::default() };
        let lobby_id = create(m, 1, LobbyFormat::Constructed, settings).id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let out = m.handle(ConnId(2), ClientMsg::SetLobbyDeck { decklist: BURN.into(), name: "Burn".into() });
        info_for(&out, ConnId(2))
    }

    /// Ann and Bob go back to the table on new connections: how it looks to
    /// each.
    pub(super) fn both_back(m: &mut LobbyManager, conns: [u64; 2], now: Instant) -> [LobbyInfo; 2] {
        let mut out = LobbyOutcome::default();
        for (seat, (c, name)) in conns.into_iter().zip(["Ann", "Bob"]).enumerate() {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
            out = m.play_again(ConnId(c), &format!("token {seat}"), now);
        }
        conns.map(|c| info_for(&out, ConnId(c)))
    }

    /// The table keeps the match: who has won what, who goes first, and the
    /// decks, which only their player changes. It starts the next game once
    /// both are ready, and after the last is a table like any other.
    #[test]
    fn a_match_is_played_at_one_table() {
        let mut m = LobbyManager::new();
        let info = a_match(&mut m);
        assert_eq!((info.settings.best_of_three, info.series), (true, None), "not begun");
        let start = m.handle(ConnId(1), ClientMsg::StartLobby).start;
        let first = begin(&mut m, start, 7);
        let side = |state: &GameState, seat: usize| -> Vec<_> {
            state.players[seat].sideboard.iter().map(|c| c.definition.name).collect()
        };
        assert_eq!(side(&first, 1), ["Duress"; 3]);
        let now = Instant::now();
        m.match_over(7, Some(Some(0)), now);

        let [anns, bobs] = both_back(&mut m, [11, 12], now).map(|info| info.series.expect("it goes on"));
        assert_eq!(anns.standing, crate::series::Standing { wins: [1, 0], played: 1, chooses: 1 });
        assert_eq!((anns.first, anns.ready), (1, [false, false]));
        let dealt = series::Deck::read(&anns.your_deck).unwrap();
        assert_eq!((dealt.main.len(), dealt.side.len()), (60, 15), "a stock deck has a sideboard too");
        assert_eq!(bobs.your_deck.trim(), BURN.trim());

        let say = |m: &mut LobbyManager, conn, ready, go_first| {
            m.handle(ConnId(conn), ClientMsg::NextGame { ready, go_first })
        };
        let out = say(&mut m, 11, true, false);
        let now_so = info_for(&out, ConnId(12)).series.unwrap();
        assert_eq!((now_so.first, now_so.ready), (1, [true, false]), "that isn't hers to say");
        let trade = |m: &mut LobbyManager, conn, list: &str| {
            m.handle(ConnId(conn), ClientMsg::Sideboard { decklist: list.into() })
        };
        assert!(refused(&trade(&mut m, 12, "Deck\n56 Mountain\n4 Lava Spike\n\nSideboard\n3 Duress")), "other cards");
        assert!(refused(&trade(&mut m, 12, "Deck\n56 Mountain\n\nSideboard\n3 Duress\n4 Shock")), "too few");
        assert!(refused(&m.handle(ConnId(12), ClientMsg::SetLobbyDeck { decklist: String::new(), name: String::new() })));
        let traded = "Deck\n56 Mountain\n1 Shock\n3 Duress\n\nSideboard\n3 Shock";
        let odds = info_for(&m.handle(ConnId(11), ClientMsg::WinOdds { show: true }), ConnId(11)).odds;
        let out = trade(&mut m, 12, traded);
        assert_eq!(info_for(&out, ConnId(12)).series.unwrap().your_deck.trim(), traded);
        assert!(matches!(odds, Odds::Shown(_)));
        assert_eq!(info_for(&out, ConnId(11)).odds, odds, "nothing tells her");
        let start = say(&mut m, 12, true, false).start;
        let second = begin(&mut m, start, 8);
        assert_eq!((second.starting_player, side(&second, 1)), (0, vec!["Shock"; 3]));
        assert_eq!(second.players[1].library.iter().filter(|c| c.definition.name == "Duress").count(), 3);
        assert_eq!((second.players[0].name.as_str(), second.players[1].name.as_str()), ("Ann", "Bob"));

        // A game that broke off doesn't count, and a draw is nobody's.
        for (match_id, winner, played) in [(8, None, 1), (9, Some(None), 2)] {
            m.match_over(match_id, winner, now);
            let [info, _] = both_back(&mut m, [21, 22], now);
            let standing = info.series.unwrap().standing;
            assert_eq!((standing.wins, standing.played, standing.chooses), ([1, 0], played, 1));
            say(&mut m, 21, true, true);
            let start = say(&mut m, 22, true, true).start;
            assert_eq!(begin(&mut m, start, match_id + 1).starting_player, 1);
        }
        m.match_over(10, Some(Some(0)), now);
        let [info, _] = both_back(&mut m, [31, 32], now);
        assert_eq!((info.series, info.settings.best_of_three), (None, true));
        assert!(refused(&say(&mut m, 31, true, true)));
        // Another begins with the decks they brought.
        let start = m.handle(ConnId(31), ClientMsg::StartLobby).start;
        assert_eq!(side(&begin(&mut m, start, 11), 1), ["Duress"; 3]);
        assert_eq!(m.tables[&11].series.as_ref().map(|s| s.standing.played), Some(0));
    }

    /// It takes the two who began it: once one of them is gone the other is at
    /// a table with an open seat, and told why.
    #[test]
    fn a_match_is_over_once_a_player_is_gone() {
        type Going = fn(&mut LobbyManager, Instant) -> LobbyOutcome;
        let ways: [(&str, Going, Option<&str>); 4] = [
            ("leaves", |m, _| m.handle(ConnId(12), ClientMsg::LeaveLobby), Some("Bob left")),
            ("drops for good", |m, _| {
                let held = info_for(&m.disconnect(ConnId(12)), ConnId(11));
                assert_eq!((held.series.is_some(), held.held_seats.len()), (true, 1), "he may be back in a moment");
                m.expire(Instant::now() + HOLD_SEAT_FOR)
            }, Some("Bob didn't come back")),
            ("stays away", |m, now| m.expire(now + HOLD_SEAT_FOR), Some("Bob didn't come back")),
            ("isn't waited for", |m, _| {
                m.handle(ConnId(11), ClientMsg::RemoveFromLobby { slot: 1, name: Some("Bob".into()) })
            }, None),
        ];
        for (how, go, why) in ways {
            let mut m = LobbyManager::new();
            a_match(&mut m);
            let now = Instant::now();
            play_out(&mut m, 1, 7, now);
            m.register(ConnId(11));
            m.play_again(ConnId(11), "token 0", now);
            if how == "leaves" || how == "drops for good" {
                m.register(ConnId(12));
                m.handle(ConnId(12), ClientMsg::JoinMatch { name: "Bob".into() });
                let back = m.play_again(ConnId(12), "token 1", now);
                assert!(info_for(&back, ConnId(11)).series.is_some());
            } else {
                let alone = m.handle(ConnId(11), ClientMsg::NextGame { ready: true, go_first: true });
                assert!(alone.start.is_none(), "Bob isn't here");
            }
            let out = go(&mut m, now);
            let info = info_for(&out, ConnId(11));
            assert_eq!((info.series, info.players, info.held_seats.len()), (None, 1, 0), "Bob {how}");
            let told = why.map(|why| format!("{why}, so the match is over"));
            assert_eq!(lobby_error(&out), told, "Bob {how}");
        }
    }

    /// A connection that drops between two games costs nobody the match: the
    /// seat waits, and the deck, and whoever is alone at the table can drop too.
    #[test]
    fn a_match_outlasts_a_dropped_connection() {
        let mut m = LobbyManager::new();
        a_match(&mut m);
        let now = Instant::now();
        play_out(&mut m, 1, 7, now);
        both_back(&mut m, [11, 12], now);
        let traded = "Deck\n56 Mountain\n1 Shock\n3 Duress\n\nSideboard\n3 Shock";
        m.handle(ConnId(12), ClientMsg::Sideboard { decklist: traded.into() });
        m.handle(ConnId(12), ClientMsg::NextGame { ready: true, go_first: true });

        m.disconnect(ConnId(12));
        let alone = m.handle(ConnId(11), ClientMsg::NextGame { ready: true, go_first: true });
        assert!(alone.start.is_none(), "nobody is there to play");
        m.disconnect(ConnId(11));
        assert!(matches!(m.lobby_list_msg(), ServerMsg::LobbyList { lobbies } if lobbies.is_empty()));
        let [anns, bobs] = both_back(&mut m, [21, 22], now).map(|info| info.series.expect("it goes on"));
        assert_eq!((anns.standing.wins, anns.ready, bobs.your_deck.trim()), ([1, 0], [false, false], traded));

        // Back before anyone missed them: the old connection isn't at the
        // table any more, and doesn't take the seat with it when it goes.
        m.register(ConnId(32));
        let info = info_for(&m.play_again(ConnId(32), "token 1", now), ConnId(32));
        assert_eq!((info.players, info.held_seats.len()), (2, 0));
        m.disconnect(ConnId(22));
        m.handle(ConnId(21), ClientMsg::NextGame { ready: true, go_first: true });
        let start = m.handle(ConnId(32), ClientMsg::NextGame { ready: true, go_first: false }).start;
        assert_eq!(begin(&mut m, start, 8).starting_player, 0);

        // Nobody comes back at all.
        m.match_over(8, Some(None), now);
        both_back(&mut m, [41, 42], now);
        m.disconnect(ConnId(41));
        m.disconnect(ConnId(42));
        m.expire(Instant::now() + HOLD_SEAT_FOR);
        assert!(m.lobbies.is_empty());
    }

    pub(super) fn draft_view(out: &LobbyOutcome, conn: u64) -> Option<crate::net::DraftView> {
        out.sends.iter().rev().find_map(|(c, msg)| match msg {
            ServerMsg::Draft(view) if *c == ConnId(conn) => Some((**view).clone()),
            _ => None,
        })
    }

    pub(super) fn seat_token(out: &LobbyOutcome, conn: u64) -> Option<String> {
        out.sends.iter().find_map(|(c, msg)| match msg {
            ServerMsg::SeatToken { token } if *c == ConnId(conn) => Some(token.clone()),
            _ => None,
        })
    }

    /// Ann and Bob, on connections 1 and 2, at a table that drafts with
    /// `settings`, and what starting it told them.
    pub(super) fn a_draft(m: &mut LobbyManager, settings: TableSettings) -> LobbyOutcome {
        for (c, name) in [(1, "Ann"), (2, "Bob")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        let lobby_id = create(m, 1, LobbyFormat::Cube, TableSettings { draft: true, ..settings }).id;
        let joined = m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        assert!(joined.start.is_none(), "a full table waits for its host: there is a draft first");
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        assert!(out.start.is_none());
        out
    }

    /// Everyone in `conns` takes the first card until the draft is over: what
    /// the last pick told them.
    pub(super) fn draft_all(m: &mut LobbyManager, conns: &[u64]) -> LobbyOutcome {
        loop {
            let mut out = LobbyOutcome::default();
            for &c in conns {
                let at = m.conn_lobby[&ConnId(c)];
                let lobby = m.lobbies.iter().find(|l| l.id == at).unwrap();
                let Some(TableDraft::Picking(draft)) = &lobby.draft else { panic!("it is over for {c} only") };
                let pick = draft.view(0, vec![], None, Instant::now()).pick;
                out = m.handle(ConnId(c), ClientMsg::DraftPick { pick, card: 0, also: None });
            }
            let at = m.conn_lobby[&ConnId(conns[0])];
            while m.lobbies.iter().any(|l| l.id == at && matches!(&l.draft, Some(TableDraft::Picking(d)) if d.over())) {
                std::thread::sleep(Duration::from_millis(1));
                out = m.tick(Instant::now());
            }
            if m.lobbies.iter().any(|l| l.id == at && matches!(l.draft, Some(TableDraft::Built(_)))) {
                return out;
            }
        }
    }

    /// Everyone picks at once, builds, and plays what they built: then again,
    /// or drafts anew.
    #[test]
    fn a_table_drafts_and_then_plays() {
        let mut m = LobbyManager::new();
        let settings = TableSettings { best_of_three: true, ..Default::default() };
        let out = a_draft(&mut m, settings);
        let info = info_for(&out, ConnId(2));
        assert_eq!((info.settings.seats, info.settings.best_of_three), (2, true));
        assert_eq!(info.draft, Some(DraftStage::Picking));
        assert!(matches!(m.lobby_list_msg(), ServerMsg::LobbyList { lobbies } if lobbies.is_empty()));
        let [ann, bob] = [1, 2].map(|c| draft_view(&out, c).expect("a pack"));
        assert_eq!((ann.pick, ann.pack.len(), &ann.waiting[..], ann.seconds), (1, 15, &[0, 1][..], None));
        assert!(seat_token(&out, 1).is_some() && seat_token(&out, 1) != seat_token(&out, 2));

        // Ann has picked, and thinks again: the packs wait for Bob.
        m.handle(ConnId(1), ClientMsg::DraftPick { pick: 1, card: 3, also: None });
        let out = m.handle(ConnId(1), ClientMsg::DraftPick { pick: 1, card: 5, also: None });
        assert_eq!(draft_view(&out, 1).unwrap().taking, Some(5));
        assert_eq!(draft_view(&out, 2).unwrap().waiting, [1]);
        let out = m.handle(ConnId(2), ClientMsg::DraftPick { pick: 1, card: 0, also: None });
        let next = draft_view(&out, 1).unwrap();
        assert_eq!((next.pick, next.pack.len(), next.taking), (2, 14, None));
        assert_eq!((&next.picks[0], &draft_view(&out, 2).unwrap().picks[0]), (&ann.pack[5], &bob.pack[0]));
        // A click from before they moved on takes nothing.
        let out = m.handle(ConnId(2), ClientMsg::DraftPick { pick: 1, card: 0, also: None });
        assert_eq!(draft_view(&out, 2).unwrap().taking, None);
        for early in [ClientMsg::NextGame { ready: true, go_first: true }, ClientMsg::Sideboard { decklist: "".into() }] {
            assert!(lobby_error(&m.handle(ConnId(1), early)).is_some());
        }

        // The table's seats and its draft are settled; the clock isn't.
        let asked = TableSettings { seats: 4, draft: false, move_seconds: 120, best_of_three: true, ..Default::default() };
        let info = info_for(&m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: asked }), ConnId(1));
        assert_eq!((info.settings.seats, info.settings.draft, info.settings.move_seconds), (2, true, 120));

        let out = draft_all(&mut m, &[1, 2]);
        let Some(DraftStage::Built { ready, your_deck, .. }) = info_for(&out, ConnId(1)).draft else { panic!("no decks") };
        assert_eq!(ready, [false, false]);
        assert!(your_deck.contains("Sideboard"));
        // Only Forests, from now on.
        let read = crate::decklist::parse_decklist(&your_deck);
        let picks: Vec<_> = read.main.iter().chain(&read.sideboard).map(|f| crate::cube::card_def(*f).name).collect();
        let picks: Vec<_> = picks.into_iter().filter(|name| !crate::draft::is_free_land(name)).collect();
        let list = format!("Deck\n40 Forest\n\nSideboard\n1 {}\n", picks.join("\n1 "));
        let wrong = m.handle(ConnId(1), ClientMsg::Sideboard { decklist: "40 Forest".into() });
        assert!(lobby_error(&wrong).unwrap().contains("cards you have"));
        let out = m.handle(ConnId(1), ClientMsg::Sideboard { decklist: list });
        assert_eq!(lobby_error(&out), None);

        m.handle(ConnId(1), ClientMsg::NextGame { ready: true, go_first: true });
        let start = m.handle(ConnId(2), ClientMsg::NextGame { ready: true, go_first: true }).start;
        let state = begin(&mut m, start, 5);
        assert!(state.players[0].library.iter().all(|c| c.definition.name == "Forest"));
        assert_eq!(state.players[0].library.len(), 40);
        let outside = state.players[0].sideboard.len();
        assert_eq!(outside, picks.len() + crate::cube::lessons_sideboard().len());

        // The second game of the match, with the same decks.
        let now = Instant::now();
        m.match_over(5, Some(Some(0)), now);
        let [ann, _] = both_back(&mut m, [11, 12], now);
        assert_eq!(ann.series.as_ref().map(|s| s.standing.wins), Some([1, 0]));
        assert!(ann.series.unwrap().your_deck.contains("40 Forest"));
        let islands = format!("Deck\n41 Island\n\nSideboard\n1 {}\n", picks.join("\n1 "));
        let out = m.handle(ConnId(11), ClientMsg::Sideboard { decklist: islands });
        assert_eq!(lobby_error(&out), None);
        m.handle(ConnId(11), ClientMsg::NextGame { ready: true, go_first: true });
        let start = m.handle(ConnId(12), ClientMsg::NextGame { ready: true, go_first: true }).start;
        let state = begin(&mut m, start, 6);
        assert!(state.players[0].library.iter().all(|c| c.definition.name == "Island"));
        m.match_over(6, Some(Some(0)), now);

        // The match is over. The decks they built are there for another.
        let [ann, _] = both_back(&mut m, [21, 22], now);
        assert_eq!(ann.series, None);
        let Some(DraftStage::Built { ready, your_deck, .. }) = ann.draft else { panic!("no decks") };
        assert!(ready == [false, false] && your_deck.contains("40 Forest"));
        assert!(lobby_error(&m.handle(ConnId(22), ClientMsg::NewDraft)).is_some(), "not the host");
        let info = info_for(&m.handle(ConnId(21), ClientMsg::NewDraft), ConnId(22));
        assert_eq!((info.draft, info.players), (None, 2));
        let out = m.handle(ConnId(21), ClientMsg::StartLobby);
        assert_eq!(draft_view(&out, 22).unwrap().pick, 1);
    }

    /// A pick that takes too long is made for its player, and a seat whose
    /// player is gone goes on as a bot's: theirs again if they come back.
    #[test]
    fn a_draft_goes_on_without_whoever_is_gone() {
        let mut m = LobbyManager::new();
        let out = a_draft(&mut m, TableSettings { seats: 4, move_seconds: 60, best_of_three: true, ..Default::default() });
        let info = info_for(&out, ConnId(1));
        assert_eq!((info.players, info.bots, info.settings.best_of_three), (2, 2, false), "bots fill it up, and four play one game");
        assert_eq!(draft_view(&out, 1).unwrap().waiting, [0, 1]);
        let bobs = seat_token(&out, 2).unwrap();
        let begun = Instant::now();
        assert!(draft_view(&m.tick(begun + Duration::from_secs(50)), 1).is_none());
        let out = m.tick(begun + Duration::from_secs(60));
        let view = draft_view(&out, 1).unwrap();
        assert_eq!((view.pick, view.picks.len()), (2, 1));
        assert!((59..=60).contains(&view.seconds.unwrap()) || view.seconds == Some(60));

        // Without a limit they are waited for, but not for long.
        let settings = TableSettings { seats: 4, move_seconds: 0, ..Default::default() };
        m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings });
        m.handle(ConnId(1), ClientMsg::DraftPick { pick: 2, card: 0, also: None });
        m.disconnect(ConnId(2));
        let dropped = Instant::now();
        assert!(draft_view(&m.tick(dropped + Duration::from_secs(20)), 1).is_none());
        assert_eq!(draft_view(&m.tick(dropped + DROPPED_PICK), 1).unwrap().pick, 3);
        // Nor for the picks after it.
        let out = m.draft_pick(ConnId(1), 3, 0, None, dropped + DROPPED_PICK);
        assert_eq!(draft_view(&out, 1).unwrap().pick, 4);
        // A bot sits there in the end.
        let out = m.tick(dropped + HOLD_SEAT_FOR + Duration::from_secs(1));
        let info = info_for(&out, ConnId(1));
        assert_eq!((info.held_seats.len(), info.bots), (0, 3));
        assert!(lobby_error(&out).unwrap().contains("Bob didn't come back"));
        for no in [ClientMsg::RemoveBotFromLobby, ClientMsg::RemoveFromLobby { slot: 1, name: None }] {
            assert!(lobby_error(&m.handle(ConnId(1), no)).unwrap().contains("has a deck to play"));
        }

        m.register(ConnId(12));
        m.handle(ConnId(12), ClientMsg::JoinMatch { name: "Bob".into() });
        let out = m.handle(ConnId(12), ClientMsg::PlayAgain { token: bobs });
        let view = draft_view(&out, 12).expect("the pack is theirs again");
        assert_eq!((view.pick, view.picks.len()), (4, 3));
        assert_eq!(info_for(&out, ConnId(1)).bots, 2);

        // Whoever leaves is gone, and the others play on.
        let out = m.handle(ConnId(12), ClientMsg::LeaveLobby);
        assert!(lobby_error(&out).unwrap().contains("Bob left"));
        assert_eq!(info_for(&out, ConnId(1)).bots, 3);
        let out = draft_all(&mut m, &[1]);
        assert!(matches!(info_for(&out, ConnId(1)).draft, Some(DraftStage::Built { .. })));
        let start = m.handle(ConnId(1), ClientMsg::NextGame { ready: true, go_first: true }).start;
        let state = begin(&mut m, start, 5);
        assert_eq!(state.players.len(), 4);
        assert!(state.players.iter().all(|p| p.library.len() >= 40));
        assert!(m.lobbies.is_empty());
    }

    /// The last one to leave takes the draft with them, and one that nobody
    /// is at ends too.
    #[test]
    fn a_draft_nobody_is_at_is_over() {
        let mut m = LobbyManager::new();
        a_draft(&mut m, TableSettings::default());
        m.handle(ConnId(1), ClientMsg::LeaveLobby);
        m.handle(ConnId(2), ClientMsg::LeaveLobby);
        assert!(m.lobbies.is_empty());

        let mut m = LobbyManager::new();
        let out = a_draft(&mut m, TableSettings { move_seconds: 60, ..Default::default() });
        let anns = seat_token(&out, 1).unwrap();
        m.disconnect(ConnId(1));
        m.disconnect(ConnId(2));
        let gone = Instant::now();
        let out = m.tick(gone + Duration::from_secs(100));
        assert!(out.sends.is_empty() && matches!(&m.lobbies[0].draft, Some(TableDraft::Picking(d)) if d.open(0)));
        // The first one back has as long for their pick as ever.
        m.register(ConnId(3));
        let out = m.play_again(ConnId(3), &anns, gone + Duration::from_secs(100));
        assert_eq!(draft_view(&out, 3).unwrap().pick, 1);
        assert!(draft_view(&m.tick(gone + Duration::from_secs(120)), 3).is_none());
        m.disconnect(ConnId(3));
        m.tick(gone + 2 * HOLD_SEAT_FOR);
        assert!(m.lobbies.is_empty());
    }

    /// The one everyone waited for is gone: a bot has their deck, and the
    /// game starts.
    #[test]
    fn a_drafted_game_starts_without_whoever_is_gone() {
        for leaves in [true, false] {
            let mut m = LobbyManager::new();
            a_draft(&mut m, TableSettings::default());
            draft_all(&mut m, &[1, 2]);
            m.handle(ConnId(1), ClientMsg::NextGame { ready: true, go_first: true });
            if leaves {
                m.handle(ConnId(2), ClientMsg::LeaveLobby);
            } else {
                m.disconnect(ConnId(2));
            }
            let now = Instant::now();
            let start = m.tick(now).start;
            assert_eq!(start.is_some(), leaves);
            let start = start.or_else(|| m.tick(now + HOLD_SEAT_FOR + Duration::from_secs(1)).start).expect("it starts");
            let bots = start.seats.iter().filter(|s| matches!(s, SeatSpec::Bot(_))).count();
            assert_eq!((start.seats.len(), bots), (2, 1));
        }
    }

    /// Someone who couldn't see the packs holds the draft up before it
    /// starts, not in it.
    #[test]
    fn an_old_version_is_told_before_a_draft() {
        let mut m = LobbyManager::new();
        for (c, name) in [(1, "Ann"), (2, "Bob")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        let lobby_id = create(&mut m, 1, LobbyFormat::Sos, TableSettings { draft: true, ..Default::default() }).id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        m.older.insert(ConnId(2), 4);
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        assert!(lobby_error(&out).unwrap().contains("Bob's version"));
        assert_eq!(info_for(&out, ConnId(1)).draft, None);
    }

    /// Ann and Bob, on connections 1 and 2, at a Sealed table with their packs
    /// open: what they were told.
    fn sealed_pools(m: &mut LobbyManager, settings: TableSettings) -> LobbyOutcome {
        for (c, name) in [(1, "Ann"), (2, "Bob")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        let lobby_id = create(m, 1, LobbyFormat::Sealed, settings).id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        assert_eq!(info_for(&out, ConnId(2)).draft, Some(DraftStage::Opening));
        assert!(out.start.is_none() && [1, 2].iter().all(|c| seat_token(&out, *c).is_some()));
        LobbyOutcome { sends: [out.sends, opened(m).sends].concat(), ..Default::default() }
    }

    /// Wait for the packs: what the players are told then.
    fn opened(m: &mut LobbyManager) -> LobbyOutcome {
        while m.lobbies.iter().any(|l| matches!(l.draft, Some(TableDraft::Opening(_)))) {
            let out = m.tick(Instant::now());
            if !out.sends.is_empty() {
                return out;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("no packs were being opened");
    }

    fn built(info: &LobbyInfo) -> (&[bool], crate::decklist::DecklistParse) {
        let Some(DraftStage::Built { ready, your_deck, .. }) = &info.draft else { panic!("no pool: {:?}", info.draft) };
        (ready, crate::decklist::parse_decklist(your_deck))
    }

    /// A deck of this pool: its first `spells` cards and Swamps.
    pub(super) fn swamps(pool: &[crate::cube::CardFactory], spells: usize) -> ClientMsg {
        let names: Vec<_> = pool.iter().map(|f| crate::cube::card_def(*f).name).collect();
        let (main, side) = names.split_at(spells);
        let decklist = format!("Deck\n{} Swamp\n1 {}\n\nSideboard\n1 {}\n", 40 - spells, main.join("\n1 "), side.join("\n1 "));
        ClientMsg::Sideboard { decklist }
    }

    /// Each opens six packs and builds a deck of them, and nobody plays before
    /// they have. After the game it is the same decks, or new packs.
    #[test]
    fn a_sealed_table_opens_packs_builds_and_plays() {
        use crate::fra_mode::SealedSet;
        let mut m = LobbyManager::new();
        let settings = TableSettings { best_of_three: true, set: SealedSet::Fra, ..Default::default() };
        let out = sealed_pools(&mut m, settings);
        let info = info_for(&out, ConnId(1));
        assert_eq!(info.settings, TableSettings { seats: 2, ..settings });
        assert!(matches!(m.lobby_list_msg(), ServerMsg::LobbyList { lobbies } if lobbies.is_empty()));
        let [(ready, anns), (_, bobs)] = [1, 2].map(|c| {
            let info = info_for(&out, ConnId(c));
            let (ready, pool) = built(&info);
            (ready.to_vec(), pool)
        });
        assert_eq!((ready, anns.main.len(), bobs.main.len()), (vec![false, false], 0, 0));
        let pool = anns.sideboard;
        assert!(pool.len() > 70 && names_of(&pool) != names_of(&bobs.sideboard));

        let ready = ClientMsg::NextGame { ready: true, go_first: true };
        assert!(lobby_error(&m.handle(ConnId(1), ready.clone())).unwrap().contains("build a deck"));
        for wrong in [swamps(&bobs.sideboard, 20), swamps(&pool[1..], 20), ClientMsg::Sideboard { decklist: "Deck\n40 Swamp".into() }] {
            assert!(lobby_error(&m.handle(ConnId(1), wrong)).unwrap().contains("cards you have"));
        }
        // What everyone opens is settled.
        let other = TableSettings { set: SealedSet::Sos, best_of_three: true, ..Default::default() };
        let out = m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: other });
        assert!(out.sends.is_empty(), "nothing changed");
        m.register(ConnId(3));
        let id = info.id;
        let late = lobby_error(&m.handle(ConnId(3), ClientMsg::JoinLobby { lobby_id: id })).unwrap();
        assert!(late.contains("opened their packs already"), "{late}");

        let out = m.handle(ConnId(1), swamps(&pool, 20));
        let info = info_for(&out, ConnId(1));
        assert_eq!(built(&info).1.main.len(), 40);
        m.handle(ConnId(1), ready.clone());
        assert!(refused(&m.handle(ConnId(2), ready.clone())), "Bob has built nothing");
        m.handle(ConnId(2), swamps(&bobs.sideboard, 23));
        let start = m.handle(ConnId(2), ready.clone()).start;
        assert_eq!(start.as_ref().map(|s| s.format), Some(LobbyFormat::Sealed));
        let state = begin(&mut m, start, 5);
        let count = |seat: usize| state.players[seat].library.iter().filter(|c| c.definition.name == "Swamp").count();
        assert_eq!([count(0), count(1)], [20, 17]);
        assert_eq!(state.players[0].sideboard.len(), pool.len() - 20 + crate::cube::lessons_sideboard().len());

        let now = Instant::now();
        m.match_over(5, Some(Some(0)), now);
        let [ann, _] = both_back(&mut m, [11, 12], now);
        assert_eq!(ann.series.as_ref().map(|s| s.standing.wins), Some([1, 0]));
        m.handle(ConnId(11), ready.clone());
        let start = m.handle(ConnId(12), ready).start;
        begin(&mut m, start, 6);
        m.match_over(6, Some(Some(0)), now);
        let [ann, _] = both_back(&mut m, [21, 22], now);
        assert_eq!((ann.series.is_none(), built(&ann).1.main.len()), (true, 40), "the deck is there to play again");

        // New packs, of another set.
        m.handle(ConnId(21), ClientMsg::NewDraft);
        let info = info_for(&m.handle(ConnId(21), ClientMsg::ConfigureLobby { settings: other }), ConnId(22));
        assert_eq!((info.draft, info.settings.set), (None, SealedSet::Sos));
        m.handle(ConnId(21), ClientMsg::StartLobby);
        let info = info_for(&opened(&mut m), ConnId(21));
        let new = built(&info).1;
        assert!(new.main.is_empty() && crate::card_ratings::sos_pool(&new.sideboard));
    }

    impl Lobby {
        fn all_but_held_are_ready(&self) -> bool {
            matches!(&self.draft, Some(TableDraft::Built(built)) if built.ready.iter().all(|ready| *ready))
        }
    }

    pub(super) fn names_of(cards: &[crate::cube::CardFactory]) -> Vec<&'static str> {
        cards.iter().map(|f| crate::cube::card_def(*f).name).collect()
    }

    /// A bot builds a deck for whoever is gone before they have.
    #[test]
    fn a_pool_nobody_built_from_is_a_bots() {
        let mut m = LobbyManager::new();
        let out = sealed_pools(&mut m, TableSettings { seats: 3, best_of_three: true, ..Default::default() });
        let info = info_for(&out, ConnId(1));
        assert_eq!((info.capacity, info.bots, info.settings.best_of_three), (3, 1, false));
        assert!(lobby_error(&m.handle(ConnId(1), ClientMsg::RemoveBotFromLobby)).unwrap().contains("open new packs"));
        let (_, pool) = built(&info);
        m.handle(ConnId(1), swamps(&pool.sideboard, 20));
        // Bob drops and comes back to the same pool and as much of a deck as he
        // had, and then is gone.
        let bobs = seat_token(&out, 2).unwrap();
        let pool = built(&info_for(&out, ConnId(2))).1.sideboard;
        let theirs = names_of(&pool);
        let ClientMsg::Sideboard { decklist } = swamps(&pool, 9) else { unreachable!() };
        let decklist = decklist.replace("31 Swamp", "3 Swamp");
        assert!(m.handle(ConnId(2), ClientMsg::DeckSoFar { decklist }).sends.is_empty());
        let begun = |out: &LobbyOutcome, c: u64| match info_for(out, ConnId(c)).draft {
            Some(DraftStage::Built { begun, .. }) => crate::decklist::parse_decklist(&begun).main.len(),
            other => panic!("no pool: {other:?}"),
        };
        let out = m.disconnect(ConnId(2));
        assert_eq!(begun(&out, 1), 0, "what Bob has begun is his own business");
        m.register(ConnId(12));
        let out = m.handle(ConnId(12), ClientMsg::PlayAgain { token: bobs });
        assert_eq!(names_of(&built(&info_for(&out, ConnId(12))).1.sideboard), theirs);
        assert_eq!((begun(&out, 12), begun(&out, 1)), (12, 0));
        assert!(m.handle(ConnId(1), ClientMsg::NextGame { ready: true, go_first: true }).start.is_none());
        m.handle(ConnId(12), ClientMsg::LeaveLobby);
        let start = m.tick(Instant::now()).start;
        let state = begin(&mut m, start, 5);
        let decks: Vec<_> = state.players.iter().map(|p| p.library.len()).collect();
        assert_eq!(decks, [40, 40, 40]);
        let bots: Vec<_> = state.players[1].library.iter().map(|c| c.definition.name).collect();
        let own = bots.iter().filter(|name| !crate::draft::is_free_land(name));
        assert!(own.clone().count() >= 20 && own.clone().all(|name| theirs.contains(name)), "{bots:?}");
    }

    /// When the host's limit runs out, what a player has begun is made a deck,
    /// and the game starts without another word from anyone. Someone who dropped
    /// has half a minute more to be there for it.
    #[test]
    fn a_table_waits_only_so_long_for_a_deck() {
        let mut m = LobbyManager::new();
        let start = Instant::now();
        m.older.insert(ConnId(2), 6);
        let settings = TableSettings { seats: 3, build_minutes: 200, ..Default::default() };
        let out = sealed_pools(&mut m, settings);
        let left = |info: &LobbyInfo| match info.draft {
            Some(DraftStage::Built { seconds, .. }) => seconds,
            _ => panic!("no pool: {:?}", info.draft),
        };
        let info = info_for(&out, ConnId(1));
        assert_eq!((info.settings.build_minutes, left(&info)), (60, Some(3600)));
        assert!(lobby_error(&out).unwrap().contains("60 minutes to build"), "Bob's version doesn't show it");
        let settings = TableSettings { build_minutes: 5, ..info.settings };
        let out = m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings });
        assert!(left(&info_for(&out, ConnId(2))).is_some_and(|secs| (290..=300).contains(&secs)));

        let [anns, bobs] = [1, 2].map(|c| built(&info_for(&out, ConnId(c))).1.sideboard);
        let so_far = |pool: &[_]| match swamps(pool, 6) {
            ClientMsg::Sideboard { decklist } => ClientMsg::DeckSoFar { decklist: decklist.replace("34 Swamp", "2 Swamp") },
            _ => unreachable!(),
        };
        assert!(refused(&m.handle(ConnId(1), so_far(&bobs))));
        assert!(m.handle(ConnId(1), so_far(&anns)).sends.is_empty(), "nobody else's business");
        m.handle(ConnId(2), swamps(&bobs, 20));
        m.handle(ConnId(2), ClientMsg::NextGame { ready: true, go_first: true });
        m.disconnect(ConnId(2));
        // Its hold is over long before that, so Bob drops as time runs out.
        let up = Instant::now() + Duration::from_secs(302);
        for s in m.lobbies.iter_mut().flat_map(|l| &mut l.seats) {
            if let Slot::Held { until, .. } = s {
                *until = up + HOLD_SEAT_FOR;
            }
        }
        assert!(m.tick(start + Duration::from_secs(299)).sends.is_empty());
        let out = m.tick(up);
        assert!(lobby_error(&out).unwrap().contains("time is up"));
        assert_eq!(left(&info_for(&out, ConnId(1))), Some(0));
        // It is out of their hands now.
        for late in [ClientMsg::NextGame { ready: false, go_first: true }, swamps(&anns, 20), so_far(&anns)] {
            let out = m.handle(ConnId(1), late);
            assert!(!refused(&out) && out.start.is_none());
        }
        while m.lobbies.iter().any(|l| !l.all_but_held_are_ready()) {
            assert!(m.tick(up).start.is_none());
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(m.tick(up + Duration::from_secs(29)).start.is_none());
        let start = m.tick(up + DROPPED_PICK).start;
        assert!(matches!(start.as_ref().unwrap().seats[1], SeatSpec::Bot(_)));
        let state = begin(&mut m, start, 5);
        let deck = |seat: usize| state.players[seat].library.iter().map(|c| c.definition.name).collect::<Vec<_>>();
        assert!([0, 1, 2].iter().all(|seat| deck(*seat).len() == 40));
        assert!(names_of(&anns)[..6].iter().all(|name| deck(0).contains(name)), "what Ann had begun");
        assert_eq!(deck(1).iter().filter(|name| **name == "Swamp").count(), 20, "Bob's own deck");
    }

    /// Someone whose version is from before Sealed isn't shown its tables, and
    /// can't get into one.
    #[test]
    fn an_old_version_stays_away_from_sealed() {
        let mut m = LobbyManager::new();
        for c in 1..=3 {
            m.register(ConnId(c));
        }
        m.older.insert(ConnId(3), 5);
        let cube = create(&mut m, 1, LobbyFormat::Cube, Default::default());
        let sealed = create(&mut m, 2, LobbyFormat::Sealed, Default::default());
        let list = m.lobby_list_msg();
        let formats = |msg: &ServerMsg| match msg {
            ServerMsg::LobbyList { lobbies } => lobbies.iter().map(|l| l.format).collect::<Vec<_>>(),
            _ => panic!("a list"),
        };
        assert_eq!(formats(&list), [LobbyFormat::Cube, LobbyFormat::Sealed]);
        assert!(list.cut_for(6).is_none());
        assert_eq!(formats(&list.cut_for(5).expect("a shorter one")), [LobbyFormat::Cube]);
        for way in [ClientMsg::JoinLobby { lobby_id: sealed.id }, ClientMsg::JoinByCode { code: sealed.code }] {
            assert!(lobby_error(&m.handle(ConnId(3), way)).unwrap().contains("update it"));
        }
        assert_eq!(lobby_error(&m.handle(ConnId(3), ClientMsg::JoinLobby { lobby_id: cube.id })), None);
    }

    /// The same for a Two-Headed Giant, which is a way to play a format it has.
    #[test]
    fn an_old_version_stays_away_from_two_heads() {
        let mut m = LobbyManager::new();
        for c in 1..=2 {
            m.register(ConnId(c));
        }
        m.older.insert(ConnId(2), 11);
        let settings = TableSettings { variant: Variant::TwoHeadedGiant, ..Default::default() };
        let info = create(&mut m, 1, LobbyFormat::Commander, settings);
        let list = m.lobby_list_msg();
        assert!(list.cut_for(12).is_none());
        assert!(matches!(list.cut_for(11), Some(ServerMsg::LobbyList { lobbies }) if lobbies.is_empty()));
        let why = lobby_error(&m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: info.id })).unwrap();
        assert!(why.contains("Two-Headed Giant") && why.contains("update it"), "{why}");
        let table = ServerMsg::Table { settings, play_again: true, series: None, code: None, format: None };
        assert!(matches!(table.cut_for(11), Some(ServerMsg::Table { settings, .. }) if settings.variant == Variant::None));
    }

    /// Someone who waits for players sees who else is on the server, and can
    /// ask them over, to a private table too.
    #[test]
    fn a_host_invites_someone_who_is_around() {
        let mut m = LobbyManager::new();
        for (c, name) in [(1, "Ann"), (2, "Bob"), (3, "Cid"), (4, "")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        let around = |m: &mut LobbyManager| {
            let sends = m.tick(Instant::now()).sends;
            sends.into_iter().find_map(|(to, msg)| match msg {
                ServerMsg::Around { names } => Some((to.0, names)),
                _ => None,
            })
        };
        assert_eq!(around(&mut m), None);
        let info = create(&mut m, 1, LobbyFormat::Constructed, TableSettings { private: true, ..Default::default() });
        assert_eq!(around(&mut m), Some((1, vec!["Bob".to_string(), "Cid".to_string()])));
        assert_eq!(around(&mut m), None, "once");
        let invite = |m: &mut LobbyManager, by: u64, name: &str| m.handle(ConnId(by), ClientMsg::Invite { name: name.into() });
        let out = invite(&mut m, 1, "Bob");
        let [(ConnId(2), ServerMsg::Invited { by, code, lobby })] = out.sends.as_slice() else { panic!("{:?}", out.sends) };
        assert_eq!((by.as_str(), code, lobby.id), ("Ann", &info.code, info.id));
        assert!(refused(&invite(&mut m, 1, "Dora")) && refused(&invite(&mut m, 2, "Ann")));
        m.handle(ConnId(2), ClientMsg::JoinByCode { code: info.code });
        let told = m.tick(Instant::now()).sends;
        assert!(told.iter().any(|(to, msg)| *to == ConnId(1) && matches!(msg, ServerMsg::Around { names } if names.is_empty())), "it is full");
        m.handle(ConnId(2), ClientMsg::LeaveLobby);
        assert_eq!(around(&mut m), Some((1, vec!["Bob".to_string(), "Cid".to_string()])));
        assert!((0..10).any(|_| refused(&invite(&mut m, 1, "Bob"))), "no faster than anyone talks");
    }

    /// Only the formats with packs draft, and its seats are its own choice.
    #[test]
    fn a_host_picks_a_draft_and_its_seats() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        m.register(ConnId(2));
        let draft = TableSettings { draft: true, best_of_three: true, ..Default::default() };
        for (format, seats) in [(LobbyFormat::Commander, 4), (LobbyFormat::Constructed, 2)] {
            let made = create(&mut m, 1, format, draft).settings;
            assert_eq!((made.draft, made.seats), (false, seats));
            m.handle(ConnId(1), ClientMsg::LeaveLobby);
        }
        let info = create(&mut m, 1, LobbyFormat::Cube, TableSettings::default());
        assert_eq!((info.capacity, info.settings.seats), (2, 2));
        let mut set = |settings| m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings });
        let info = info_for(&set(draft), ConnId(1));
        assert_eq!((info.capacity, info.settings), (2, TableSettings { seats: 2, ..draft }));
        let info = info_for(&set(TableSettings { seats: 3, ..draft }), ConnId(1));
        assert_eq!((info.capacity, info.settings.best_of_three), (3, false));
        for _ in 0..2 {
            m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        }
        // Back to dealt decks, for two: a bot goes.
        let two = TableSettings { seats: 2, ..Default::default() };
        let info = info_for(&m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: two }), ConnId(1));
        assert_eq!((info.capacity, info.players, info.bots, info.settings.seats), (2, 1, 1, 2));
    }

    /// A bot is always ready, and goes first when it may. Nobody plays a match
    /// at a Commander table.
    #[test]
    fn a_match_against_a_bot_waits_for_the_player() {
        let mut m = LobbyManager::new();
        m.register(ConnId(1));
        let settings = TableSettings { best_of_three: true, ..Default::default() };
        assert!(!create(&mut m, 1, LobbyFormat::Commander, settings).settings.best_of_three);
        m.handle(ConnId(1), ClientMsg::LeaveLobby);
        create(&mut m, 1, LobbyFormat::Cube, settings);
        let now = Instant::now();
        play_out(&mut m, 1, 7, now);
        m.register(ConnId(11));
        let info = info_for(&m.play_again(ConnId(11), "token 0", now), ConnId(11));
        assert_eq!(info.series.map(|s| (s.standing.wins, s.first)), Some(([1, 0], 1)));
        // As an older client says it.
        let start = m.handle(ConnId(11), ClientMsg::StartLobby).start;
        assert_eq!(begin(&mut m, start, 8).starting_player, 1);
    }

    /// Whoever goes back to the table first finds it as it was, the others'
    /// seats held for them for a while.
    #[test]
    fn a_table_can_be_played_at_again() {
        let mut m = LobbyManager::new();
        for (c, name) in [(1, "Ann"), (2, "Bob"), (3, "Cleo")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        let settings = TableSettings { move_seconds: 60, seats: 4, ..Default::default() };
        let info = create(&mut m, 1, LobbyFormat::Commander, settings);
        m.handle(ConnId(1), ClientMsg::AddBotToLobby);
        for c in [2, 3] {
            m.handle(ConnId(c), ClientMsg::JoinLobby { lobby_id: info.id });
        }
        let krark = crate::pod::target_decks()[4];
        m.handle(ConnId(2), ClientMsg::SetLobbyDeck { decklist: pod_decklist(&krark), name: String::new() });
        let now = Instant::now();
        play_out(&mut m, 1, 7, now);

        // Each comes back on a new connection. Bob is first, and hosts.
        for (c, name) in [(11, "Ann"), (12, "Bob"), (13, "Cleo"), (14, "Dan")] {
            m.register(ConnId(c));
            m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.into() });
        }
        assert!(refused(&m.play_again(ConnId(12), "token 1", now)), "that was the bot's seat");
        let back = info_for(&m.play_again(ConnId(12), "token 2", now), ConnId(12));
        assert_eq!((back.code, back.settings, back.capacity), (info.code.clone(), settings, 4));
        assert_eq!((back.member_names, back.bot_seats[0].slot), (vec!["Bob".to_string()], 1));
        assert!(back.member_decks[0].as_ref().is_some_and(|d| d.contains(" + ")), "with the deck they brought");
        assert_eq!(back.held_seats, [
            HeldSeat { slot: 0, name: "Ann".into() },
            HeldSeat { slot: 3, name: "Cleo".into() },
        ]);
        assert!(refused(&m.handle(ConnId(14), ClientMsg::JoinByCode { code: info.code.clone() })), "held seats aren't open");

        // Ann is in her own seat again, and so the host again.
        let out = m.play_again(ConnId(11), "token 0", now);
        assert_eq!(info_for(&out, ConnId(12)).member_names, ["Ann", "Bob"]);
        assert!(m.is_host(ConnId(11), back.id));

        // Cleo takes too long: her seat opens, and is hers only until someone
        // else has it.
        assert!(m.expire(now + HOLD_SEAT_FOR / 2).sends.is_empty());
        let out = m.expire(now + HOLD_SEAT_FOR);
        assert!(info_for(&out, ConnId(11)).held_seats.is_empty());
        let out = m.play_again(ConnId(13), "token 3", now + HOLD_SEAT_FOR);
        assert_eq!(info_for(&out, ConnId(13)).member_names, ["Ann", "Bob", "Cleo"]);
        m.handle(ConnId(13), ClientMsg::LeaveLobby);
        m.handle(ConnId(14), ClientMsg::JoinByCode { code: info.code });
        assert!(refused(&m.play_again(ConnId(13), "token 3", now)));

        // And starting works as ever.
        let start = m.handle(ConnId(11), ClientMsg::StartLobby).start.expect("host start");
        assert_eq!(start.seat_labels.iter().filter(|l| characters::by_label(l).is_some()).count(), 1);
    }

    /// Nobody has to wait for a player who doesn't come back, or gets into a
    /// game that is still going.
    #[test]
    fn a_held_seat_goes_to_a_bot_and_a_table_nobody_wants_goes() {
        let mut m = LobbyManager::new();
        for c in 1..=4 {
            m.register(ConnId(c));
        }
        let info = create(&mut m, 1, LobbyFormat::Constructed, TableSettings::default());
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: info.id });
        let now = Instant::now();
        play_out(&mut m, 1, 0, now);
        m.tables.get_mut(&0).unwrap().ended = None;
        assert!(refused(&m.play_again(ConnId(3), "token 0", now)), "still being played");
        assert!(refused(&m.handle(ConnId(4), ClientMsg::JoinByCode { code: info.code.clone() })));
        m.tables.get_mut(&0).unwrap().ended = Some(now);

        m.play_again(ConnId(3), "token 0", now);
        let start = m.handle(ConnId(3), ClientMsg::StartLobby).start.expect("host start");
        assert!(matches!(start.seats[..], [SeatSpec::Human(ConnId(3)), SeatSpec::Bot(_)]));
        assert!(refused(&m.play_again(ConnId(4), "token 1", now)), "started without them");

        create(&mut m, 4, LobbyFormat::Constructed, TableSettings::default());
        play_out(&mut m, 4, 1, now);
        m.expire(now + KEEP_TABLE_FOR / 2);
        assert_eq!(m.tables.len(), 1);
        m.expire(now + KEEP_TABLE_FOR);
        assert!(m.tables.is_empty());
    }

    /// CR 103.1: chance says who goes first. The first seat always did, and
    /// that is the host's.
    #[test]
    fn the_host_does_not_always_go_first() {
        let mut hosts = [false; 2];
        for _ in 0..64 {
            let mut m = LobbyManager::new();
            m.register(ConnId(1));
            create(&mut m, 1, LobbyFormat::Constructed, TableSettings::default());
            let state = m.handle(ConnId(1), ClientMsg::StartLobby).start.expect("host start").state;
            assert_eq!(state.active_player_idx, state.starting_player);
            hosts[state.starting_player] = true;
            if hosts == [true; 2] {
                return;
            }
        }
        panic!("64 games began with the same seat: {hosts:?}");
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
        let deadline = Instant::now() + Duration::from_secs(30);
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
        let deadline = Instant::now() + Duration::from_secs(30);
        // Wait for the initial list.
        while Instant::now() < deadline {
            if drain(&c.rx).iter().any(|m| matches!(m, ServerMsg::LobbyList { .. })) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        c.tx.send(ClientMsg::CreateLobby {
            name: "auto".into(),
            format: LobbyFormat::Constructed,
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

        let deadline = Instant::now() + Duration::from_secs(30);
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

    /// Someone takes a bot's seat in a match that is being played, and it is
    /// theirs: they come back to it after a drop, and its table knows them. Not
    /// where the host doesn't want that.
    #[test]
    fn a_latecomer_plays_on_for_a_bot() {
        let (new_tx, new_rx) = mpsc::channel();
        let driver = thread::spawn(move || serve_lobbies(new_rx, Arc::new(|_, _, _| {})));
        let guest = |id, name: &str| {
            let (seat, c) = seat_pair();
            new_tx.send((ConnId(id), seat, ())).unwrap();
            c.tx.send(ClientMsg::JoinMatch { name: name.into() }).unwrap();
            c
        };
        let find = |c: &ClientChannel, wanted: &mut dyn FnMut(&ServerMsg) -> bool| {
            let until = Instant::now() + Duration::from_secs(30);
            while let Ok(msg) = c.rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                if wanted(&msg) {
                    return msg;
                }
            }
            panic!("it never came");
        };
        let hosts = |id, name: &str, no_latecomers| {
            let c = guest(id, name);
            let settings = TableSettings { no_latecomers, private: no_latecomers, ..Default::default() };
            c.tx.send(ClientMsg::CreateLobby { name: name.into(), format: LobbyFormat::Constructed, settings }).unwrap();
            let ServerMsg::LobbyJoined { lobby, .. } = find(&c, &mut |m| matches!(m, ServerMsg::LobbyJoined { .. })) else {
                unreachable!()
            };
            c.tx.send(ClientMsg::AddBotToLobby).unwrap();
            c.tx.send(ClientMsg::StartLobby).unwrap();
            find(&c, &mut |m| matches!(m, ServerMsg::MatchStarted));
            (c, lobby.code)
        };
        let (c1, code) = hosts(1, "Ann", false);
        let (shut, shut_code) = hosts(2, "Eve", true);

        let c2 = guest(3, "Bob");
        let his = Look { back: "Forest".into(), ..Default::default() };
        c2.tx.send(ClientMsg::SetLook { look: his.clone() }).unwrap();
        c2.tx.send(ClientMsg::JoinByCode { code: shut_code }).unwrap();
        let said = |c: &ClientChannel, what: &str| {
            find(c, &mut |m| matches!(m, ServerMsg::LobbyError { message } if message.contains(what)));
        };
        said(&c2, "already started");
        let match_id = await_spectatable(&c2);
        c2.tx.send(ClientMsg::TakeSeat { match_id, seat: 0 }).unwrap();
        said(&c2, "nobody can take that seat");
        c2.tx.send(ClientMsg::ListSpectatable).unwrap();
        find(&c2, &mut |m| matches!(m, ServerMsg::SpectatableList { matches } if matches[0].open == [1]));
        c2.tx.send(ClientMsg::TakeSeat { match_id, seat: 1 }).unwrap();
        let ServerMsg::ResumeToken { token } = find(&c2, &mut |m| matches!(m, ServerMsg::ResumeToken { .. })) else {
            unreachable!()
        };
        find(&c2, &mut |m| matches!(m, ServerMsg::YourSeat(1)));
        let named = |c: &ClientChannel| {
            find(c, &mut |m| matches!(m, ServerMsg::View(v) if v.players[1].name == "Bob" && v.players[1].look == his));
        };
        named(&c2);
        find(&c1, &mut |m| matches!(m, ServerMsg::Notice { text } if text.starts_with("Bob takes over for ")));
        named(&c1);

        // Nobody else can, by its code either.
        let c3 = guest(4, "Cid");
        c3.tx.send(ClientMsg::JoinByCode { code }).unwrap();
        said(&c3, "already started");

        // The seat is theirs to come back to.
        drop(c2);
        find(&c1, &mut |m| matches!(m, ServerMsg::Notice { text } if text.starts_with("Bob disconnected")));
        let back = guest(5, "Bob");
        back.tx.send(ClientMsg::Resume { token: token.clone() }).unwrap();
        find(&back, &mut |m| matches!(m, ServerMsg::YourSeat(1)));
        named(&back);

        // And when it is over, they play again at the table.
        back.tx.send(ClientMsg::SubmitAction(crate::game::GameAction::Concede)).unwrap();
        find(&back, &mut |m| matches!(m, ServerMsg::MatchOver { .. }));
        let again = guest(6, "Bob");
        again.tx.send(ClientMsg::PlayAgain { token }).unwrap();
        find(&again, &mut |m| matches!(m, ServerMsg::LobbyJoined { lobby, your_slot: 1 } if lobby.held_seats.len() == 1));

        drop((c1, shut, c3, back, again));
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

        let deadline = Instant::now() + Duration::from_secs(30);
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
    use crate::net::{HandOver, HandOverAnswer};
    use super::tests::{names_of, swamps};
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
            ClientMsg::CreateLobby { name: "m".into(), format: LobbyFormat::Constructed, settings: TableSettings::default() },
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
                format: LobbyFormat::Constructed,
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

        let cheats = TableSettings { allow_cheats: true, ..Default::default() };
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
            settings: TableSettings { private: true, ..Default::default() },
        });
        let info = joined(&out, ConnId(1)).expect("joined");
        assert!(listed(&m).is_empty());
        assert!(refused(&m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id: info.id })));
        assert!(refused(&m.handle(ConnId(2), ClientMsg::JoinByCode { code: "22222".into() })));
        let typed = format!(" {}-{} ", info.code[..2].to_lowercase(), &info.code[2..]);
        let out = m.handle(ConnId(2), ClientMsg::JoinByCode { code: typed });
        assert_eq!(joined(&out, ConnId(2)).expect("in").players, 2);

        // Opened to everyone, it is in the list like any other.
        m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings: TableSettings::default() });
        assert_eq!(listed(&m), [info.id]);
    }

    // ── A served match, end to end ──────────────────────────────────────

    /// A lobby server on a thread, and clients in this process.
    struct Served {
        conns: mpsc::Sender<(ConnId, SeatChannel, Arc<()>)>,
        /// Every connection's guard is one more of this.
        guard: Arc<()>,
        stop: Arc<AtomicBool>,
        leaving: Arc<handover::Leaving>,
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
            let leaving: Arc<handover::Leaving> = Arc::default();
            let options =
                LobbyOptions { save_dir, stop: Arc::clone(&stop), leaving: Arc::clone(&leaving), ..LobbyOptions::default() };
            thread::spawn(move || serve_lobbies_with(new_conns, options));
            Self { conns, guard: Arc::default(), stop, leaving, next: 0 }
        }

        fn connect(&mut self) -> crate::server::ClientChannel {
            let (seat, client) = crate::server::seat_pair();
            self.conns.send((ConnId(self.next), seat, Arc::clone(&self.guard))).unwrap();
            self.next += 1;
            client
        }

        /// Wait until the server counts `n` connections.
        fn holds(&self, n: usize) {
            let deadline = Instant::now() + HANGS;
            while Arc::strong_count(&self.guard) - 1 != n {
                assert!(Instant::now() < deadline, "{} connections, not {n}", Arc::strong_count(&self.guard) - 1);
                thread::sleep(Duration::from_millis(5));
            }
        }

        /// A Modern lobby with two players in it, and their resume tokens.
        fn duel(&mut self, settings: TableSettings) -> [(crate::server::ClientChannel, String); 2] {
            let (a, b) = (self.connect(), self.connect());
            a.tx.send(ClientMsg::CreateLobby { name: "duel".into(), format: LobbyFormat::Constructed, settings }).unwrap();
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

    /// How long a test waits for the server before it takes it to hang. Opening
    /// the packs of a Sealed table takes a debug build ten seconds on a busy
    /// computer.
    const HANGS: Duration = Duration::from_secs(120);

    /// The first message `pick` takes.
    fn wait_for<T>(c: &crate::server::ClientChannel, mut pick: impl FnMut(ServerMsg) -> Option<T>) -> T {
        let deadline = Instant::now() + HANGS;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if let Some(t) = pick(c.rx.recv_timeout(left).expect("still connected, and in time")) {
                return t;
            }
        }
    }

    /// Ann hosts and leaves; the game goes on at Cid's, whom Bob can reach, with
    /// everybody's seat. Ann could come back to it.
    #[test]
    fn a_game_moves_to_another_host() {
        let dirs = ["old", "new"].map(|which| {
            std::env::temp_dir().join(format!("crab-move-{which}-{}-{:x}", std::process::id(), random_u64()))
        });
        let mut server = Served::start(Some(dirs[0].clone()));
        let named = |server: &mut Served, name: &str| {
            let c = server.connect();
            c.tx.send(ClientMsg::JoinMatch { name: name.into() }).unwrap();
            c
        };
        let all = ["Ann", "Bob", "Cid"].map(|name| named(&mut server, name));
        let settings = TableSettings { allow_cheats: true, seats: 3, ..Default::default() };
        all[0].tx.send(ClientMsg::CreateLobby { name: "pod".into(), format: LobbyFormat::Commander, settings }).unwrap();
        let code = wait_for(&all[0], |m| if let ServerMsg::LobbyJoined { lobby, .. } = m { Some(lobby.code) } else { None });
        for c in &all[1..] {
            c.tx.send(ClientMsg::JoinByCode { code: code.clone() }).unwrap();
        }
        wait_for(&all[0], |m| matches!(&m, ServerMsg::LobbyJoined { lobby, .. } if lobby.players == 3).then_some(()));
        all[0].tx.send(ClientMsg::StartLobby).unwrap();
        let tokens = all.each_ref().map(|c| {
            wait_for(c, |m| if let ServerMsg::ResumeToken { token } = m { Some(token) } else { None })
        });
        all[1].tx.send(cheat(5)).unwrap();
        let life = |m| view(m).and_then(|v| v.players.iter().find(|p| p.life == 45).map(|p| p.name.clone()));
        assert_eq!(wait_for(&all[0], life), "Bob");
        assert_eq!(server.leaving.company(Some(&tokens[0])).len(), 2);

        let step = |m| if let ServerMsg::HandOver { step } = m { Some(step) } else { None };
        let answer = |c: &crate::server::ClientChannel, answer| c.tx.send(ClientMsg::HandOver { answer }).unwrap();
        // Ann changes their mind once.
        let handing = server.leaving.hand_over(Some(tokens[0].clone()), "Ann".into(), false);
        let asked = HandOver::Asked { by: "Ann".into(), online: false };
        for c in &all[1..] {
            assert_eq!(wait_for(c, step), asked);
        }
        server.leaving.stay();
        for c in &all {
            assert_eq!(wait_for(c, step), HandOver::Settled);
        }
        let deadline = Instant::now() + HANGS;
        while handing.progress() != Some(vec![handover::Progress::Over]) {
            assert!(Instant::now() < deadline, "{:?}", handing.progress());
            thread::sleep(Duration::from_millis(20));
        }
        let handing = server.leaving.hand_over(Some(tokens[0].clone()), "Ann".into(), false);
        for c in &all[1..] {
            assert_eq!(wait_for(c, step), asked);
        }
        answer(&all[1], HandOverAnswer::No);
        answer(&all[2], HandOverAnswer::Host { at: vec!["nowhere:1".into(), "192.0.2.9:7777".into()] });
        let seat_of = |c| wait_for(c, step);
        let HandOver::Try { host, .. } = seat_of(&all[0]) else { panic!("to be tried") };
        assert!(matches!(seat_of(&all[1]), HandOver::Try { .. }));
        answer(&all[0], HandOverAnswer::Reached { host, nth: None });
        answer(&all[1], HandOverAnswer::Reached { host, nth: Some(1) });
        let (mut record, mut game) = (String::new(), String::new());
        while game.is_empty() {
            let step = seat_of(&all[2]);
            let HandOver::Keep { game: whose, record: piece, last } = step else { panic!("the game, not {step:?}") };
            assert_eq!(last, !whose.is_empty());
            (record, game) = (record + &piece, whose);
        }
        assert!(!record.is_empty());
        // What someone does now is for later.
        all[1].tx.send(ClientMsg::Chat { text: "Bye, Ann".into() }).unwrap();
        let shelf = Shelf::new(&dirs[1]);
        assert_eq!(shelf.receive(&game, &record).unwrap().code, code);
        answer(&all[2], HandOverAnswer::Kept { ok: true });
        for (c, at) in all.iter().zip(["nowhere:1", "192.0.2.9:7777", ""]) {
            assert_eq!(wait_for(c, step), HandOver::Moved { host, at: at.into(), code: code.clone(), turn: 1 });
        }
        let moved = Some(vec![handover::Progress::Moved("Cid".into())]);
        while handing.progress() != moved || left_a_game(&dirs[0]) || !server.leaving.company(None).is_empty() {
            assert!(Instant::now() < deadline, "nothing is left at Ann's");
            thread::sleep(Duration::from_millis(20));
        }
        assert!(Shelf::new(&dirs[0]).games().is_empty());
        drop((all, server));

        let mut server = Served::start(Some(dirs[1].clone()));
        let c = named(&mut server, "Cid");
        c.tx.send(ClientMsg::TakeUp { token: tokens[2].clone() }).unwrap();
        let there = wait_for(&c, view);
        assert_eq!((there.your_seat, there.players.iter().filter(|p| p.life == 45).count()), (host, 1));
        let b = named(&mut server, "Bob");
        b.tx.send(ClientMsg::TakeUp { token: tokens[1].clone() }).unwrap();
        wait_for(&b, view);
        let gone = wait_for(&c, |m| match m {
            ServerMsg::Absent { seats } if seats.len() == 1 => Some(seats[0].absence.clone()),
            _ => None,
        });
        assert!(matches!(gone, crate::net::Absence::Gone { seconds: crate::net::NO_HURRY, .. }), "Ann may come");
        for dir in &dirs {
            let _ = std::fs::remove_dir_all(dir);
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

    /// A spectator's connection counts until they leave, not until the match
    /// they watched is over.
    #[test]
    fn a_spectator_who_leaves_frees_their_place() {
        let mut server = Served::start(None);
        let [_a, _b] = server.duel(TableSettings::default());
        let c = server.connect();
        c.tx.send(ClientMsg::ListSpectatable).unwrap();
        let match_id = wait_for(&c, |m| match m {
            ServerMsg::SpectatableList { matches } => Some(matches.first().expect("the duel").match_id),
            _ => None,
        });
        c.tx.send(ClientMsg::SpectateMatch { match_id }).unwrap();
        wait_for(&c, |m| view(m).map(|_| ()));
        server.holds(3);
        drop(c);
        server.holds(2);
    }

    /// The bug this setting exists for: any player at a networked table could
    /// open the debug console and give themselves life or cards. Off, the
    /// cheat is refused and nothing changes; on, it works and the table is
    /// told.
    #[test]
    fn cheats_work_only_where_the_host_allows_them() {
        let mut server = Served::start(None);
        for allow_cheats in [false, true] {
            let [(a, _), (b, _)] = server.duel(TableSettings { allow_cheats, ..Default::default() });
            for c in [&a, &b] {
                let rules = wait_for(c, |m| match m {
                    ServerMsg::Table { settings, .. } => Some(settings),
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

    /// Whoever stays to talk after a match keeps their place among the
    /// server's connections, and is no longer counted once they are gone.
    #[test]
    fn talking_after_a_match_still_counts_as_connected() {
        let mut server = Served::start(None);
        let [(a, _), (b, b_token)] = server.duel(TableSettings::default());
        a.tx.send(ClientMsg::SubmitAction(crate::game::GameAction::Concede)).unwrap();
        for c in [&a, &b] {
            wait_for(c, |m| matches!(m, ServerMsg::MatchOver { .. }).then_some(()));
        }
        // The server knows that it is over: the seat's token is worth a table.
        let again = server.connect();
        loop {
            again.tx.send(ClientMsg::PlayAgain { token: b_token.clone() }).unwrap();
            let back = wait_for(&again, |m| match m {
                ServerMsg::LobbyJoined { .. } => Some(true),
                ServerMsg::LobbyError { .. } => Some(false),
                _ => None,
            });
            if back {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        server.holds(3);
        a.tx.send(ClientMsg::Chat { text: "Good game!".into() }).unwrap();
        let said = wait_for(&b, |m| if let ServerMsg::Chat { seat, text, .. } = m { Some((seat, text)) } else { None });
        assert_eq!(said, (0, "Good game!".into()));
        drop(a);
        server.holds(1);
    }

    /// Both agree to put their game aside. The server goes down, and another day
    /// one of them has it taken up again: it stands where it stood, and waits for
    /// the other, who comes back by its code.
    #[test]
    fn a_game_goes_on_another_day() {
        let dir = std::env::temp_dir().join(format!("crab-aside-{}-{:x}", std::process::id(), random_u64()));
        let mut server = Served::start(Some(dir.clone()));
        let named = |server: &mut Served, name: &str| {
            let c = server.connect();
            c.tx.send(ClientMsg::JoinMatch { name: name.into() }).unwrap();
            c
        };
        let [a, b] = ["Ann", "Bob"].map(|name| named(&mut server, name));
        let settings = TableSettings { allow_cheats: true, ..Default::default() };
        a.tx.send(ClientMsg::CreateLobby { name: "duel".into(), format: LobbyFormat::Constructed, settings }).unwrap();
        let code = wait_for(&a, |m| if let ServerMsg::LobbyJoined { lobby, .. } = m { Some(lobby.code) } else { None });
        b.tx.send(ClientMsg::JoinByCode { code: code.clone() }).unwrap();
        wait_for(&a, |m| matches!(&m, ServerMsg::LobbyJoined { lobby, .. } if lobby.players == 2).then_some(()));
        a.tx.send(ClientMsg::StartLobby).unwrap();
        let token = |c: &crate::server::ClientChannel| {
            wait_for(c, |m| if let ServerMsg::ResumeToken { token } = m { Some(token) } else { None })
        };
        let [a_token, b_token] = [&a, &b].map(token);
        let kept_as = |m| if let ServerMsg::Table { code, .. } = m { Some(code) } else { None };
        assert_eq!(wait_for(&a, kept_as), Some(code.clone()));
        b.tx.send(cheat(5)).unwrap();
        wait_for(&a, |m| view(m).filter(|v| v.players[1].life == 25));

        a.tx.send(ClientMsg::PutAside { yes: true }).unwrap();
        let asked = |m| if let ServerMsg::AsideAsked { asked } = m { Some(asked) } else { None };
        assert_eq!(wait_for(&b, asked), Some(crate::net::AsideAsked { by: 0, waiting: vec![1] }));
        b.tx.send(ClientMsg::PutAside { yes: true }).unwrap();
        let aside = |m| if let ServerMsg::PutAside { code, turn } = m { Some((code, turn)) } else { None };
        for c in [&a, &b] {
            assert_eq!(wait_for(c, aside), (code.clone(), 1));
        }
        let shelf = Shelf::new(&dir);
        let deadline = Instant::now() + HANGS;
        while shelf.games().is_empty() || left_a_game(&dir) {
            assert!(Instant::now() < deadline, "it is on the shelf, and nowhere else");
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(shelf.find(&b_token).unwrap().players.len(), 2);
        drop((a, b, server));

        // The old server lets go of the directory.
        while !std::fs::File::open(dir.join("lock")).is_ok_and(|f| f.try_lock().is_ok()) {
            assert!(Instant::now() < deadline, "the server is down");
            thread::sleep(Duration::from_millis(20));
        }
        let mut server = Served::start(Some(dir.clone()));
        // A client that was gone meanwhile looks for its match, and is told. That
        // doesn't start it.
        let a = named(&mut server, "Ann");
        a.tx.send(ClientMsg::Resume { token: a_token.clone() }).unwrap();
        assert_eq!(wait_for(&a, aside), (code.clone(), 1));
        // Nor does someone who only knows the code.
        let error = |m| if let ServerMsg::LobbyError { message } = m { Some(message) } else { None };
        let eve = named(&mut server, "Eve");
        eve.tx.send(ClientMsg::JoinByCode { code: code.clone() }).unwrap();
        assert!(wait_for(&eve, error).contains("only its players"));
        assert!(!shelf.games().is_empty());

        a.tx.send(ClientMsg::TakeUp { token: a_token }).unwrap();
        let back = wait_for(&a, view);
        assert_eq!((back.your_seat, back.players[1].life), (0, 25));
        let waited = wait_for(&a, |m| match m {
            ServerMsg::Absent { seats } => seats.into_iter().find(|s| s.seat == 1).map(|s| s.absence),
            _ => None,
        });
        assert!(matches!(waited, crate::net::Absence::Gone { seconds: crate::net::NO_HURRY, .. }), "{waited:?}");
        assert!(shelf.games().is_empty() && left_a_game(&dir), "it is being played");

        let b = named(&mut server, "Bob");
        b.tx.send(ClientMsg::JoinByCode { code: code.clone() }).unwrap();
        assert_eq!(token(&b), b_token);
        assert_eq!(wait_for(&b, view).your_seat, 1);
        assert_eq!(wait_for(&a, |m| if let ServerMsg::Absent { seats } = m { Some(seats) } else { None }), []);
        // Both are there: nobody else is let in for having their name.
        let other = named(&mut server, "Bob");
        other.tx.send(ClientMsg::JoinByCode { code }).unwrap();
        assert!(wait_for(&other, error).contains("already started"));
        b.tx.send(ClientMsg::SubmitAction(crate::game::GameAction::Concede)).unwrap();
        for c in [&a, &b] {
            wait_for(c, |m| matches!(m, ServerMsg::MatchOver { .. }).then_some(()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same in the middle of a draft: there is no game then, but the table and its
    /// packs. Whoever comes back to it after that is told that it was put aside.
    #[test]
    fn a_table_goes_on_another_day() {
        let dir = std::env::temp_dir().join(format!("crab-rest-{}-{:x}", std::process::id(), random_u64()));
        let mut server = Served::start(Some(dir.clone()));
        let named = |server: &mut Served, name: &str| {
            let c = server.connect();
            c.tx.send(ClientMsg::JoinMatch { name: name.into() }).unwrap();
            c
        };
        let [a, b] = ["Ann", "Bob"].map(|name| named(&mut server, name));
        let settings = TableSettings { draft: true, ..Default::default() };
        a.tx.send(ClientMsg::CreateLobby { name: "draft".into(), format: LobbyFormat::Cube, settings }).unwrap();
        let at_table = |m| if let ServerMsg::LobbyJoined { lobby, .. } = m { Some(lobby) } else { None };
        let code = wait_for(&a, at_table).code;
        b.tx.send(ClientMsg::JoinByCode { code: code.clone() }).unwrap();
        wait_for(&a, |m| at_table(m).filter(|l| l.players == 2));
        a.tx.send(ClientMsg::StartLobby).unwrap();
        let token = |c: &crate::server::ClientChannel| {
            wait_for(c, |m| if let ServerMsg::SeatToken { token } = m { Some(token) } else { None })
        };
        let [a_token, b_token] = [&a, &b].map(token);
        let pack = |m| if let ServerMsg::Draft(view) = m { Some(view) } else { None };
        let was = wait_for(&b, pack);
        a.tx.send(ClientMsg::PutAside { yes: true }).unwrap();
        wait_for(&b, |m| matches!(m, ServerMsg::AsideAsked { asked: Some(_) }).then_some(()));
        b.tx.send(ClientMsg::PutAside { yes: true }).unwrap();
        let aside = |m| if let ServerMsg::PutAside { code, turn } = m { Some((code, turn)) } else { None };
        for c in [&a, &b] {
            assert_eq!(wait_for(c, aside), (code.clone(), 0));
        }
        let shelf = Shelf::new(&dir);
        let deadline = Instant::now() + HANGS;
        while left_a_game(&dir) {
            assert!(Instant::now() < deadline, "it is on the shelf, and nowhere else");
            thread::sleep(Duration::from_millis(20));
        }
        assert!(shelf.find(&b_token).is_some_and(|game| !shelf.has_record(&game.code)));
        drop((a, b, server));

        while !std::fs::File::open(dir.join("lock")).is_ok_and(|f| f.try_lock().is_ok()) {
            assert!(Instant::now() < deadline, "the server is down");
            thread::sleep(Duration::from_millis(20));
        }
        let mut server = Served::start(Some(dir.clone()));
        let b = named(&mut server, "Bob");
        b.tx.send(ClientMsg::PlayAgain { token: b_token.clone() }).unwrap();
        assert_eq!(wait_for(&b, aside), (code.clone(), 0));
        let a = named(&mut server, "Ann");
        a.tx.send(ClientMsg::TakeUp { token: a_token.clone() }).unwrap();
        assert_eq!(token(&a), a_token);
        let table = wait_for(&a, at_table);
        assert_eq!((table.waits, table.held_seats.len(), table.code), (true, 1, code.clone()));
        while !left_a_game(&dir) || !shelf.games().is_empty() {
            assert!(Instant::now() < deadline, "it is a table again");
            thread::sleep(Duration::from_millis(20));
        }
        // The same with the token would do.
        b.tx.send(ClientMsg::JoinByCode { code: code.clone() }).unwrap();
        assert_eq!(token(&b), b_token);
        assert_eq!(wait_for(&b, pack).pack, was.pack);
        wait_for(&a, |m| at_table(m).filter(|l| !l.waits && l.players == 2));
        // It goes down with it, and has it aside again.
        drop((a, b, server));
        while !std::fs::File::open(dir.join("lock")).is_ok_and(|f| f.try_lock().is_ok()) {
            assert!(Instant::now() < deadline, "the server is down");
            thread::sleep(Duration::from_millis(20));
        }
        let _server = Served::start(Some(dir.clone()));
        while left_a_game(&dir) || shelf.find(&a_token).is_none() {
            assert!(Instant::now() < deadline, "it is on the shelf again");
            thread::sleep(Duration::from_millis(20));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The match is over: both players go back to their table on new
    /// connections, and play another under the same rules.
    #[test]
    fn players_go_back_to_their_table() {
        let mut server = Served::start(None);
        let settings = TableSettings { move_seconds: 60, seats: 2, ..Default::default() };
        let [(a, a_token), (b, b_token)] = server.duel(settings);
        let mut first = None;
        while first.is_none() {
            // Whoever has to act is told how long they have.
            first = [&a, &b].iter().find_map(|c| {
                c.rx.try_iter().find_map(|m| if let ServerMsg::Rope { seconds } = m { Some(seconds) } else { None })
            });
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(first, Some(60));
        a.tx.send(ClientMsg::SubmitAction(crate::game::GameAction::Concede)).unwrap();
        for c in [&a, &b] {
            wait_for(c, |m| matches!(m, ServerMsg::MatchOver { .. }).then_some(()));
        }
        drop((a, b));

        let b = server.connect();
        // The server hears of the end a moment after the players do.
        let info = loop {
            b.tx.send(ClientMsg::PlayAgain { token: b_token.clone() }).unwrap();
            let answer = wait_for(&b, |m| match m {
                ServerMsg::LobbyJoined { lobby, .. } => Some(Some(lobby)),
                ServerMsg::LobbyError { .. } => Some(None),
                _ => None,
            });
            if let Some(info) = answer {
                break info;
            }
            thread::sleep(Duration::from_millis(100));
        };
        assert_eq!((info.settings, info.held_seats.len()), (settings, 1));
        let a = server.connect();
        a.tx.send(ClientMsg::PlayAgain { token: a_token }).unwrap();
        let slot = wait_for(&a, |m| if let ServerMsg::LobbyJoined { your_slot, .. } = m { Some(your_slot) } else { None });
        assert_eq!(slot, 0, "their own seat");
        a.tx.send(ClientMsg::StartLobby).unwrap();
        for c in [&a, &b] {
            wait_for(c, |m| matches!(m, ServerMsg::Table { play_again: true, .. }).then_some(()));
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
        let settings = TableSettings { allow_cheats: true, ..Default::default() };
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

    /// The server goes down while decks are being built, as it does when its
    /// host closes the game. The next one has the table, its packs, and what
    /// there was of a deck.
    #[test]
    fn a_deck_being_built_survives_its_server() {
        let dir = std::env::temp_dir().join(format!("crab-table-{}-{:x}", std::process::id(), random_u64()));
        let sits = |m: ServerMsg| match m {
            ServerMsg::LobbyJoined { lobby, .. } | ServerMsg::LobbyUpdated { lobby } => match lobby.draft.clone() {
                Some(DraftStage::Built { your_deck, begun, .. }) => Some((lobby, your_deck, begun)),
                _ => None,
            },
            _ => None,
        };
        let mut old = Served::start(Some(dir.clone()));
        let a = old.connect();
        let settings = TableSettings { build_minutes: 10, ..Default::default() };
        a.tx.send(ClientMsg::JoinMatch { name: "Ann".into() }).unwrap();
        a.tx.send(ClientMsg::CreateLobby { name: "packs".into(), format: LobbyFormat::Sealed, settings }).unwrap();
        a.tx.send(ClientMsg::StartLobby).unwrap();
        let token = wait_for(&a, |m| if let ServerMsg::SeatToken { token } = m { Some(token) } else { None });
        let (table, pool, begun) = wait_for(&a, sits);
        assert!(begun.is_empty());
        let deck = crate::decklist::parse_decklist(&pool).sideboard;
        let ClientMsg::Sideboard { decklist } = swamps(&deck, 7) else { unreachable!() };
        let decklist = decklist.replace("33 Swamp", "1 Swamp");
        a.tx.send(ClientMsg::DeckSoFar { decklist }).unwrap();
        let file = until_saved(&dir, &table.code, r#""begun":["Deck"#);
        assert!(left_a_game(&dir) && file.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = file.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "the players' tokens are in it");
        }
        drop((old, a));
        until_free(&dir);

        let mut new = Served::start(Some(dir.clone()));
        let a = new.connect();
        a.tx.send(ClientMsg::JoinMatch { name: "Ann".into() }).unwrap();
        a.tx.send(ClientMsg::PlayAgain { token }).unwrap();
        let (back, again, begun) = wait_for(&a, sits);
        assert_eq!((back.code, back.settings, back.bots, again), (table.code, table.settings, 1, pool));
        assert!(matches!(back.draft, Some(DraftStage::Built { seconds: Some(1..=600), .. })));
        let begun = crate::decklist::parse_decklist(&begun);
        assert!(names_of(&deck)[..7].iter().all(|name| names_of(&begun.main).contains(name)));
        assert_eq!((begun.main.len(), begun.sideboard.len()), (8, deck.len() - 7));

        // It goes with the table.
        a.tx.send(ClientMsg::LeaveLobby).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while left_a_game(&dir) {
            assert!(Instant::now() < deadline, "a table nobody is at leaves its file");
            thread::sleep(Duration::from_millis(20));
        }
        drop(new);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A best-of-three match goes on after its server went down in the middle of
    /// a game, and again after it did between two: the score, who goes first, and
    /// the decks as they were traded.
    #[test]
    fn a_best_of_three_survives_its_server() {
        let root = std::env::temp_dir().join(format!("crab-series-{}-{:x}", std::process::id(), random_u64()));
        let (first, second) = (root.join("first"), root.join("second"));
        let resume = |m: ServerMsg| if let ServerMsg::ResumeToken { token } = m { Some(token) } else { None };
        let standing = |m: ServerMsg| if let ServerMsg::Table { series, .. } = m { series } else { None };
        let series = |m: ServerMsg| match m {
            ServerMsg::LobbyJoined { lobby, .. } => lobby.series.map(|s| (s, lobby.held_seats.len(), lobby.member_decks)),
            _ => None,
        };
        let mut old = Served::start(Some(first.clone()));
        let (a, b) = (old.connect(), old.connect());
        let settings = TableSettings { best_of_three: true, ..Default::default() };
        a.tx.send(ClientMsg::CreateLobby { name: "match".into(), format: LobbyFormat::Constructed, settings }).unwrap();
        let table = wait_for(&a, |m| if let ServerMsg::LobbyJoined { lobby, .. } = m { Some(lobby) } else { None });
        let decklist = "4 Shock\n56 Mountain\n\nSideboard\n2 Duress".to_string();
        a.tx.send(ClientMsg::SetLobbyDeck { decklist, name: "Burn".into() }).unwrap();
        b.tx.send(ClientMsg::JoinLobby { lobby_id: table.id }).unwrap();
        wait_for(&a, |m| matches!(&m, ServerMsg::LobbyJoined { lobby, .. } if lobby.players == 2).then_some(()));
        a.tx.send(ClientMsg::StartLobby).unwrap();
        let tokens = [&a, &b].map(|c| wait_for(c, resume));
        wait_for(&a, view);

        // In the middle of the first game, as a crash leaves it.
        until_saved(&first, &table.code, r#""playing":true"#);
        let saved = || {
            let files = std::fs::read_dir(&first).unwrap().map(|f| f.unwrap().path());
            files.filter(|f| is_journal(f) || is_table(f)).collect::<Vec<_>>()
        };
        // Its record is there a little after the first view of it.
        let begun = |f: &PathBuf| is_journal(f) && std::fs::read_to_string(f).is_ok_and(|text| text.contains('\n'));
        let deadline = Instant::now() + HANGS;
        while !saved().iter().any(begun) {
            assert!(Instant::now() < deadline, "the match isn't written down");
            thread::sleep(Duration::from_millis(20));
        }
        std::fs::create_dir_all(&second).unwrap();
        for file in saved() {
            std::fs::copy(&file, second.join(file.file_name().unwrap())).unwrap();
        }
        let mut new = Served::start(Some(second.clone()));
        let [a, b] = [(&tokens[0], 0), (&tokens[1], 1)].map(|(token, _)| {
            let c = new.connect();
            c.tx.send(ClientMsg::Resume { token: token.clone() }).unwrap();
            assert_eq!(wait_for(&c, standing).played, 0);
            wait_for(&c, view);
            c
        });
        a.tx.send(ClientMsg::SubmitAction(crate::game::GameAction::Concede)).unwrap();
        for c in [&a, &b] {
            wait_for(c, |m| matches!(m, ServerMsg::MatchOver { winner: Some(1) }).then_some(()));
        }

        // Ann is back at the table, and trades a card before it goes down again.
        let ann = new.connect();
        ann.tx.send(ClientMsg::PlayAgain { token: tokens[0].clone() }).unwrap();
        let (info, held, decks) = wait_for(&ann, series);
        assert_eq!((info.standing.wins, info.standing.chooses, info.first, held), ([0, 1], 0, 0, 1));
        assert_eq!(decks, [Some("Burn".to_string())]);
        let traded = "3 Shock\n1 Duress\n56 Mountain\n\nSideboard\n1 Shock\n1 Duress";
        ann.tx.send(ClientMsg::Sideboard { decklist: traded.into() }).unwrap();
        until_saved(&second, &table.code, "3 Shock");
        drop((new, a, b, ann));
        until_free(&second);

        let mut new = Served::start(Some(second.clone()));
        let [(a, _), (b, ann)] = [&tokens[1], &tokens[0]].map(|token| {
            let c = new.connect();
            c.tx.send(ClientMsg::PlayAgain { token: token.clone() }).unwrap();
            let (info, ..) = wait_for(&c, series);
            assert_eq!((info.standing.wins, info.ready), ([0, 1], [false; 2]));
            (c, info)
        });
        let hers = series::Deck::read(&ann.your_deck).unwrap();
        assert!(hers.same_cards(&series::Deck::read(traded).unwrap()));
        assert_eq!((hers.main.iter().filter(|c| c.name == "Shock").count(), hers.side.len()), (3, 2));
        for c in [&a, &b] {
            c.tx.send(ClientMsg::NextGame { ready: true, go_first: false }).unwrap();
        }
        for c in [&a, &b] {
            assert_eq!(wait_for(c, standing).wins, [0, 1]);
        }
        let first = wait_for(&b, view);
        assert_eq!(first.active_player, 1, "the loser let the other go first");
        drop((old, new));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Four players at a tournament: a duel is over once someone gives up, everyone goes
    /// back to the table with the token they had, and the next round begins when they
    /// are ready. Between two duels the server goes down, and it goes on after that.
    #[test]
    fn a_tournament_is_played_and_survives_its_server() {
        let root = std::env::temp_dir().join(format!("crab-event-{}-{:x}", std::process::id(), random_u64()));
        let (first, second) = (root.join("first"), root.join("second"));
        let lobby = |m: ServerMsg| if let ServerMsg::LobbyJoined { lobby, .. } = m { Some(lobby) } else { None };
        let mut server = Served::start(Some(first.clone()));
        let players: Vec<_> = (0..4).map(|_| server.connect()).collect();
        let settings = TableSettings { tournament: true, private: true, ..Default::default() };
        let create = ClientMsg::CreateLobby { name: "cup".into(), format: LobbyFormat::Constructed, settings };
        players[0].tx.send(create).unwrap();
        let table = wait_for(&players[0], lobby);
        assert_eq!((table.capacity, table.settings.seats, table.event), (4, 4, None));
        // One after the other, for each to have the seat of their number.
        for (seat, p) in players.iter().enumerate().skip(1) {
            p.tx.send(ClientMsg::JoinByCode { code: table.code.clone() }).unwrap();
            wait_for(p, |m| lobby(m).filter(|l| l.players == seat + 1));
        }
        players[0].tx.send(ClientMsg::StartLobby).unwrap();
        let mut tokens = vec![String::new(); 4];
        let resume = |m: ServerMsg| if let ServerMsg::ResumeToken { token } = m { Some(token) } else { None };
        // Seat 0 meets seat 2, and seat 1 seat 3.
        let mut there = players;
        for round in 1..=3 {
            for (seat, p) in there.iter().enumerate() {
                let token = wait_for(p, resume);
                assert!(round == 1 || token == tokens[seat], "the same throughout");
                tokens[seat] = token;
                wait_for(p, |m| match m {
                    ServerMsg::Table { settings, play_again, code, .. } => {
                        assert_eq!((settings.tournament, settings.seats, play_again, code), (true, 2, true, None));
                        Some(())
                    }
                    _ => None,
                });
                wait_for(p, view);
            }
            // The one who sits further up is still in it every time, as nobody there is
            // against them; so whoever has the higher seat of a pair gives up.
            for p in &there[2..] {
                p.tx.send(ClientMsg::SubmitAction(crate::game::GameAction::Concede)).unwrap();
            }
            if round > 1 {
                there[1].tx.send(ClientMsg::SubmitAction(crate::game::GameAction::Concede)).unwrap();
            }
            for p in &there {
                wait_for(p, |m| matches!(m, ServerMsg::MatchOver { .. }).then_some(()));
            }
            if round == 2 {
                // All four duels of the two rounds.
                let (file, deadline) = (until_saved(&first, &table.code, r#""rounds":[["#), Instant::now() + HANGS);
                while !std::fs::read_to_string(&file).is_ok_and(|saved| saved.matches(r#""done":true"#).count() == 4) {
                    assert!(Instant::now() < deadline, "how it stands isn't written down");
                    thread::sleep(Duration::from_millis(20));
                }
                drop(server);
                until_free(&first);
                std::fs::rename(&first, &second).unwrap();
                server = Served::start(Some(second.clone()));
            }
            there = (0..4).map(|_| server.connect()).collect();
            for (p, token) in there.iter().zip(&tokens) {
                p.tx.send(ClientMsg::PlayAgain { token: token.clone() }).unwrap();
            }
            for p in &there {
                let event = wait_for(p, |m| lobby(m)?.event.filter(|e| e.pairings.iter().all(|p| p.done)));
                assert_eq!((event.round, event.rounds, event.over), (round, 3, round == 3));
                assert_eq!(event.places.iter().map(|p| p.won).sum::<u8>(), 2 * round);
                p.tx.send(ClientMsg::NextGame { ready: true, go_first: true }).unwrap();
            }
            // For whoever would stop the server.
            let deadline = Instant::now() + HANGS;
            while round == 1 && server.leaving.in_event(Some(&tokens[0])).len() != 3 {
                assert!(Instant::now() < deadline, "{:?}", server.leaving.company(None));
                thread::sleep(Duration::from_millis(5));
            }
        }
        drop((there, server));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Wait for the next server to be able to have `dir`.
    fn until_free(dir: &Path) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while SaveDir::open(dir).is_none() {
            assert!(Instant::now() < deadline, "the server is still there");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Wait for the table with this `code` to be written down in `dir` with
    /// `text` in it.
    fn until_saved(dir: &Path, code: &str, text: &str) -> PathBuf {
        let deadline = Instant::now() + Duration::from_secs(10);
        let file = dir.join(format!("table-{code}.json"));
        while !std::fs::read_to_string(&file).is_ok_and(|saved| saved.contains(text)) {
            assert!(Instant::now() < deadline, "it isn't written down");
            thread::sleep(Duration::from_millis(20));
        }
        file
    }

    /// The server goes down in the middle of a draft: both players are back at
    /// the pick they were at, and it goes on once they have made it.
    #[test]
    fn a_draft_survives_its_server() {
        let dir = std::env::temp_dir().join(format!("crab-draft-{}-{:x}", std::process::id(), random_u64()));
        let pack = |m: ServerMsg| if let ServerMsg::Draft(view) = m { Some(*view) } else { None };
        let pick_of = |c: &crate::server::ClientChannel, pick| wait_for(c, |m| pack(m).filter(|v| v.pick == pick));
        let mut old = Served::start(Some(dir.clone()));
        let (a, b) = (old.connect(), old.connect());
        let settings = TableSettings { draft: true, ..Default::default() };
        a.tx.send(ClientMsg::CreateLobby { name: "draft".into(), format: LobbyFormat::Cube, settings }).unwrap();
        let joined = |m: ServerMsg| if let ServerMsg::LobbyJoined { lobby, .. } = m { Some(lobby) } else { None };
        let table = wait_for(&a, joined);
        b.tx.send(ClientMsg::JoinLobby { lobby_id: table.id }).unwrap();
        wait_for(&a, |m| joined(m).filter(|l| l.players == 2));
        a.tx.send(ClientMsg::StartLobby).unwrap();
        let tokens = [&a, &b].map(|c| wait_for(c, |m| if let ServerMsg::SeatToken { token } = m { Some(token) } else { None }));
        let first = pick_of(&a, 1);
        for (c, card) in [(&a, 2), (&b, 0)] {
            c.tx.send(ClientMsg::DraftPick { pick: 1, card, also: None }).unwrap();
        }
        let was = [&a, &b].map(|c| pick_of(c, 2));
        a.tx.send(ClientMsg::DraftPick { pick: 2, card: 3, also: None }).unwrap();
        until_saved(&dir, &table.code, r#""taking":[3,null]"#);
        drop((old, a, b));
        until_free(&dir);

        let mut new = Served::start(Some(dir.clone()));
        let [a, b] = [(0, "Ann"), (1, "Bob")].map(|(seat, name): (usize, &str)| {
            let c = new.connect();
            c.tx.send(ClientMsg::JoinMatch { name: name.into() }).unwrap();
            c.tx.send(ClientMsg::PlayAgain { token: tokens[seat].clone() }).unwrap();
            let lobby = wait_for(&c, joined);
            assert_eq!((lobby.code, lobby.draft, lobby.players), (table.code.clone(), Some(DraftStage::Picking), seat + 1));
            let now = pick_of(&c, 2);
            assert_eq!((&now.pack, &now.picks), (&was[seat].pack, &was[seat].picks));
            assert_eq!(now.taking, [Some(3), None][seat]);
            c
        });
        assert_eq!(was[0].picks, [first.pack[2].clone()]);
        b.tx.send(ClientMsg::DraftPick { pick: 2, card: 1, also: None }).unwrap();
        for (seat, c, card) in [(0, &a, 3), (1, &b, 1)] {
            assert_eq!(pick_of(c, 3).picks.last(), Some(&was[seat].pack[card]));
        }
        drop(new);
        until_free(&dir);
        let _ = std::fs::remove_dir_all(&dir);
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
