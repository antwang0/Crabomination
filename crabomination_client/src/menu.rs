//! The main menu: what it knows and starts. [`screen`] is how it looks.
//!
//! Starting a game writes [`PendingNetMode`] and transitions to
//! [`AppState::InGame`]; [`start_net_session_from_menu`] reads it on entry.
//! The online ways to play (join by an invite or an address, or host
//! ([`crate::online::Hosting`])) go through [`PendingLobbyServer`] and
//! [`AppState::Lobby`] instead.

pub(crate) mod bots;
pub(crate) use bots::*;
mod screen;
pub use screen::MenuPlugin;
pub(crate) use screen::*;

use std::borrow::Cow;
use std::sync::Mutex;

use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use crate::dealing::{Decks, Lead, name_seats};
use crate::local_match::{self, Bots, LocalMatch};
use crate::saved_decks::DeckName;
use crate::series::Series;
use crabomination::boosters::SetCode;
use crabomination::cube::build_cube_state;
use crabomination::draft::DraftNotes;
use crabomination::turn_draft::DraftStyle;
use crabomination::house::HouseRules;
use crate::systems::draft::Plan;
use crabomination::sos_mode::build_sos_state;
use crabomination::demo::{build_commander_state, build_demo_state};
use crabomination::format::{CardPool, CommanderKind};
use crabomination::game::GameState;
// Aliased: `bevy::prelude::Color` is the other `Color` in this file.
use crabomination::mana::{Color as MtgColor, ColorSet};
use crabomination::sos_mode::College;
use crabomination::horde::Army;
use crabomination::invite::{self, JoinTarget};
use crabomination::jumpstart;
use crabomination::net::{LobbyFormat, TableSettings};
use crabomination::variant::Variant;
use crabomination::server::game_record::Journal;
use crabomination::server::{
    ClientChannel, HeuristicBot, Resumed, SeatOccupant, run_match_full, seat_pair, SnapshotSink, SnapshotSinkState,
};

use crate::net_plugin::{NetInbox, NetOutbox};
use crate::online::{Hosting, LanGames};

// ── State + resources ────────────────────────────────────────────────────────

#[derive(States, Default, Debug, Clone, Eq, PartialEq, Hash)]
pub enum AppState {
    #[default]
    Menu,
    /// Audit-mode card picker. Selecting a card writes its name to
    /// `AuditTarget` and transitions into `InGame` with an
    /// audit-tailored state (see `crate::audit::build_audit_state`).
    Audit,
    /// A draft against bots, or at a table online. Owned by
    /// `crate::systems::draft::DraftPlugin`; `PendingDraft` says of what, and
    /// how. On completion it goes on in `Run`.
    Drafting,
    /// The seven opponents of a draft or a Sealed pool against bots, to be played one
    /// after another (`crate::runs`).
    Run,
    /// The adventure's road (`crate::adventure`).
    Adventure,
    /// The way up, floor by floor (`crate::climb`).
    Climb,
    /// Decks of past World Championships, to play against each other (`crate::famous`).
    Famous,
    /// Setting up a board (`crate::boards`).
    Board,
    /// What the player did wrong, to be tried again (`crate::mistakes`).
    #[cfg(not(target_arch = "wasm32"))]
    Mistakes,
    /// The Daily Draft, and how friends did with the same packs (`crate::daily`).
    Daily,
    /// Building a deck from every card there is (`crate::deck_builder`).
    /// `ToBuild` says which.
    DeckBuilder,
    /// Connected to a lobby server: browse, create (choosing a gamemode), or
    /// join a lobby. Owned by `crate::systems::lobby_ui`. Transitions to
    /// `InGame` once the server sends `MatchStarted` (the net session is
    /// already installed, so `start_net_session_from_menu` is a no-op then).
    Lobby,
    InGame,
}

/// The lobby server the user chose to connect to, plus the display name to
/// announce. Set by the menu's online actions and consumed by
/// `lobby_ui::connect_to_lobby_server` on entry to [`AppState::Lobby`].
#[derive(Resource, Default)]
pub struct PendingLobbyServer(pub Option<LobbyConnect>);

/// A queued lobby connection request.
#[derive(Clone)]
pub struct LobbyConnect {
    pub addr: String,
    pub name: String,
    pub then: Arrival,
    /// Whom to send the invite to the game, which is copied for that.
    pub whom: Option<String>,
}

/// What to do on a server once connected to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arrival {
    /// Look at its lobbies.
    Browse,
    /// Join the lobby with this code.
    Join(String),
    /// Join its open lobby if there is just the one, or else look at them:
    /// a server someone hosts from their menu has the game they invited you
    /// to, and nothing else to choose from.
    OnlyGame,
    /// Make a lobby of this format.
    Create(MatchFormat),
    /// Go back to the table of the match that gave out this token.
    PlayAgain(String),
    /// Go on with the game that was put aside, in the seat with this token
    /// (`crate::asides`).
    TakeUp(String),
}

/// Set by the menu when the player begins a draft against bots, for the draft's
/// screens to read.
#[derive(Resource, Clone)]
pub struct PendingDraft(pub Plan);

impl Default for PendingDraft {
    fn default() -> Self {
        Self(Plan::of(MatchFormat::Cube))
    }
}

/// The decks of a match whose decks are none of the menu's: a draft's, a Sealed pool's, or
/// of anything else there is in [`PartOf`]. When
/// present at the `OnEnter(AppState::InGame)` boundary,
/// `start_net_session_from_menu` builds a match from these decks
/// (`dealing::deal_drafted`) instead of rolling a fresh random one. The resource is taken (drained) on
/// consumption, so the next match from the menu is the format's own; a
/// rematch puts it back ([`MatchStart`]).
#[derive(Resource, Clone, Debug, Default)]
pub struct DraftedDecks {
    /// What the player's is called.
    pub name: String,
    /// Who leads it, in a Commander draft.
    pub commanders: Vec<crabomination::cube::CardFactory>,
    pub player_deck: Vec<crabomination::cube::CardFactory>,
    /// The cards the player drafted and left out of it.
    pub player_side: Vec<crabomination::cube::CardFactory>,
    /// CR 905.2b — what the player's cards noted in the draft, carried into the
    /// match.
    pub notes: DraftNotes,
    /// Whom they play: one, or several at once, each for themselves.
    pub others: Vec<DraftedSeat>,
    pub part_of: PartOf,
    /// The card whose picture the first seat has, if a bot sits there.
    pub face: String,
}

/// What a match is a part of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PartOf {
    #[default]
    Nothing,
    /// A draft's or a Sealed pool's matches (`runs::Run::id`), and at which of its tables:
    /// `None` for one that is for fun.
    Run(u64, Option<usize>),
    /// The adventure: who it is (`crabomination::adventure::Foe::id`), and of which one
    /// (`Journey::id`).
    Adventure(&'static str, u64),
    /// That climb (`crabomination::climb::Climb::id`), and that floor of it.
    Climb(u64, u32),
    /// Two famous decks (`crate::famous`).
    Famous,
    /// One against the World Champions (`crate::champions::Tour`), and which of them.
    Champion(u64, usize),
}

/// A bot's deck of a match that brings its own.
#[derive(Clone, Debug, Default)]
pub struct DraftedSeat {
    pub label: String,
    pub commanders: Vec<crabomination::cube::CardFactory>,
    pub deck: Vec<crabomination::cube::CardFactory>,
    pub side: Vec<crabomination::cube::CardFactory>,
    pub notes: DraftNotes,
    /// The card whose picture they have, if they aren't somebody
    /// (`crabomination::characters`).
    pub face: String,
}

/// Filled in by the menu when the user picks an option; drained by
/// [`crate::net_plugin::start_net_session`] when entering `InGame`.
/// Carries the chosen format alongside the network mode so the in-game
/// match builder can pick the right deck pool.
#[derive(Resource, Default)]
pub struct PendingNetMode(pub Option<(NetMode, MatchFormat)>);

/// Inserted at startup with the value of `--load-state <path>`. When
/// `Some`, the menu auto-loads that file and skips straight into
/// inspection mode; otherwise the menu behaves normally.
#[derive(Resource, Default, Debug)]
pub struct CliBootHint(pub Option<std::path::PathBuf>);

/// Inserted at startup with the value of `--play <format>`. When `Some`,
/// the menu boots a local-bot match of that format directly (used to verify
/// format-specific layouts, e.g. the 4-player Commander table).
#[derive(Resource, Default, Debug)]
pub struct CliBootFormat(pub Option<MatchFormat>);

#[derive(Clone, Debug)]
pub enum NetMode {
    /// In-process server, against [`local_bot`]s.
    LocalBot,
    /// In-process server with a bot in every seat; the local UI is a spectator.
    SpectateBots,
    /// Load a `<repo>/debug/state-*.json` snapshot and run the client in
    /// inspection mode (no live server; the HUD is read-only). Used for
    /// reproducing reported bugs from a saved state.
    LoadDebugState { path: std::path::PathBuf },
    /// `--layout-fixture <seats>`: a local match from the layout harness's
    /// fixed busy board (`layout_harness::fixture_state`).
    LayoutFixture { seats: usize },
    /// The next game of the best-of-three match being played ([`Series`]).
    NextGame,
    /// A game left before it was over (`crate::unfinished`).
    Continue,
    /// No match: a finished game shown again (`crate::replay`).
    Replay,
    /// A board that somebody set up (`crate::boards`).
    Board(std::sync::Arc<crabomination::board::Board>),
    /// A board that the computer made (`systems::puzzles::endless`).
    Endless(std::sync::Arc<crate::systems::puzzles::endless::Made>),
    /// A choice of the player's own game to try again: its file (`crate::mistakes`).
    #[cfg(not(target_arch = "wasm32"))]
    Mistake(String),
    /// A replay's game played on from a moment of it (`replay::PlayOn`).
    PlayOn,
    /// Menu → Puzzles: a local match from benchmark item `index`'s position
    /// (`server::blunder::items`), judged by `systems::puzzles`.
    Puzzle { index: usize },
    /// Menu → Learn to Play: a game with a coach (`crate::lesson`).
    Lesson(crate::lesson::Kind),
    /// Re-claim a seat in a still-running match after a crash/restart,
    /// using the resume token persisted under
    /// `net_plugin::RESUME_STORAGE_KEY`. No session is spawned here —
    /// `maybe_reconnect` drives the connection.
    Rejoin { addr: String, token: String },
}

/// What is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchFormat {
    /// Decks of sixty cards from a pool.
    Constructed(CardPool),
    /// Two-color decks of forty from the built-in cube, or one of the player's
    /// (`crate::cubes`); or a draft of it.
    Cube,
    /// A Strixhaven college each (`sos_mode::build_sos_state`), or a draft.
    Sos,
    /// Sealed: your hand-built 40 from `decks/sealed.txt` against a
    /// randomly generated sealed deck — the same pool generator and
    /// (repaired) builder the recommender races its candidates against,
    /// so a deck that tests well here is being tested against the same
    /// field the tool reports on.
    Sealed,
    /// Decks that commanders lead, seated in the command zone before the
    /// opening-hand draw: Commander itself, or one of its kin.
    Commander(CommanderKind),
    /// Two themed packs each (`crabomination::jumpstart`).
    Jumpstart,
    /// Basic lands and random creatures (`crabomination::momir`).
    Momir,
}

impl Default for MatchFormat {
    fn default() -> Self {
        MatchFormat::Constructed(CardPool::Modern)
    }
}

impl MatchFormat {
    pub(crate) const COMMANDER: MatchFormat = MatchFormat::Commander(CommanderKind::Commander);

    /// Which of the games with commanders it is, if it is one.
    pub(crate) fn commander(self) -> Option<CommanderKind> {
        match self {
            MatchFormat::Commander(kind) => Some(kind),
            _ => None,
        }
    }

    /// The cards of Constructed.
    pub(crate) fn pool(self) -> Option<CardPool> {
        match self {
            MatchFormat::Constructed(pool) => Some(pool),
            _ => None,
        }
    }

    pub(crate) fn is_commander(self) -> bool {
        self.commander().is_some()
    }

    /// Sealed and Cube: the 40-card formats the FRA fixes bundle was
    /// measured in under the client's pilot (see [`local_bot`]).
    pub(crate) fn is_limited(self) -> bool {
        matches!(self, MatchFormat::Sealed | MatchFormat::Cube)
    }

    pub(crate) fn is_constructed(self) -> bool {
        matches!(self, MatchFormat::Constructed(_))
    }

    /// The same but for the pool of cards, or the kind of Commander.
    pub(crate) fn is_like(self, other: MatchFormat) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// A stock game of it, nobody named yet.
    pub(crate) fn build_state(self) -> GameState {
        match self {
            MatchFormat::Constructed(_) => build_demo_state(),
            MatchFormat::Cube => build_cube_state(),
            MatchFormat::Sos => build_sos_state(),
            MatchFormat::Sealed => build_sealed_state(),
            MatchFormat::Commander(_) => build_commander_state(),
            MatchFormat::Jumpstart => {
                let decks: Vec<_> = (0..2).map(|_| jumpstart::deck(jumpstart::any(&mut rand::rng()))).collect();
                jumpstart::deal(&decks)
            }
            MatchFormat::Momir => crabomination::momir::deal(2, true),
        }
    }

    /// Parse a `--play <format>` CLI argument. Case-insensitive; returns
    /// `None` for an unrecognised name so the launch falls through to the menu.
    pub fn from_cli(s: &str) -> Option<MatchFormat> {
        match s.to_ascii_lowercase().as_str() {
            "constructed" => Some(MatchFormat::default()),
            "cube" => Some(MatchFormat::Cube),
            "sos" => Some(MatchFormat::Sos),
            "sealed" => Some(MatchFormat::Sealed),
            "jumpstart" => Some(MatchFormat::Jumpstart),
            "momir" => Some(MatchFormat::Momir),
            "commander" | "edh" => Some(MatchFormat::COMMANDER),
            "brawl" => Some(MatchFormat::Commander(CommanderKind::Brawl)),
            "oathbreaker" => Some(MatchFormat::Commander(CommanderKind::Oathbreaker)),
            COMMANDER_DRAFT => Some(MatchFormat::Commander(CommanderKind::Draft)),
            PAUPER_COMMANDER | "pdh" => Some(MatchFormat::Commander(CommanderKind::Pauper)),
            pool => CardPool::named(pool).map(MatchFormat::Constructed),
        }
    }

    /// What to write it down as, for [`Self::from_cli`] to read.
    pub(crate) fn key(self) -> String {
        match self {
            MatchFormat::Constructed(pool) => format!("{pool:?}"),
            // There is a pool of that name.
            MatchFormat::Commander(CommanderKind::Pauper) => PAUPER_COMMANDER.into(),
            MatchFormat::Commander(CommanderKind::Draft) => COMMANDER_DRAFT.into(),
            MatchFormat::Commander(kind) => format!("{kind:?}"),
            format => format!("{format:?}"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MatchFormat::Constructed(pool) => pool.label(),
            MatchFormat::Cube => "Cube",
            MatchFormat::Sos => "SoS",
            MatchFormat::Sealed => "Sealed",
            MatchFormat::Commander(kind) => kind.label(),
            MatchFormat::Jumpstart => "Jumpstart",
            MatchFormat::Momir => "Momir",
        }
    }

    /// In the order the menu lists them, Constructed once for all its pools and
    /// Commander once for all its kinds.
    pub(crate) const ALL: [MatchFormat; 7] = [
        MatchFormat::Constructed(CardPool::Modern),
        MatchFormat::COMMANDER,
        MatchFormat::Sealed,
        MatchFormat::Cube,
        MatchFormat::Sos,
        MatchFormat::Jumpstart,
        MatchFormat::Momir,
    ];

    /// The name in full.
    pub(crate) fn title(self) -> &'static str {
        match self {
            MatchFormat::Sos => "Secrets of Strixhaven",
            _ => self.label(),
        }
    }

    /// The name in a list of [`Self::ALL`].
    pub(crate) fn kind(self) -> &'static str {
        match self {
            MatchFormat::Constructed(_) => "Constructed",
            MatchFormat::Commander(_) => "Commander",
            MatchFormat::Sealed => "Draft & Sealed",
            _ => self.title(),
        }
    }

    /// What tells it from the others, in a few words.
    fn tagline(self) -> &'static str {
        match self {
            MatchFormat::Constructed(_) => "Standard, Modern, Pauper…",
            MatchFormat::Commander(_) => "And Brawl, Pauper, or a draft",
            MatchFormat::Cube => "Powerful cards, or a draft",
            MatchFormat::Sos => "College decks, or a draft",
            MatchFormat::Sealed => "Open packs of any real set",
            MatchFormat::Jumpstart => "Pick two packs and play",
            MatchFormat::Momir => "Lands and random creatures",
        }
    }

    /// What pressing Play gets you.
    fn about(self) -> Cow<'static, str> {
        match self {
            MatchFormat::Constructed(pool) => format!(
                "Decks of sixty cards or more. {}. Pick a deck for each of you, or leave it to chance.",
                pool.about()
            )
            .into(),
            MatchFormat::Commander(kind @ CommanderKind::Draft) => format!(
                "{} Draft with seven bots, and then play them at tables of four. Play is for a single game at once, with \
                 decks that bots have drafted.",
                kind.about()
            )
            .into(),
            MatchFormat::Commander(kind) => {
                format!("{} Pick a deck for every seat, or leave it to chance.", kind.about()).into()
            }
            MatchFormat::Cube => {
                "Both of you get a random two-color deck from a cube: the built-in one of powerful cards, or \
                 your own. Or draft yours with seven bots, and then play them one after another."
                    .into()
            }
            MatchFormat::Sos => {
                "Both of you get a random deck from one of Strixhaven's five colleges. Or draft yours with seven \
                 bots, and then play them one after another."
                    .into()
            }
            MatchFormat::Sealed => {
                "Pick a set, and draft its packs with seven bots or open six of them for yourself. Build 40 cards from \
                 what you get, then play the others one after another. Play is for a single game at once, with decks \
                 that are made for you."
                    .into()
            }
            MatchFormat::Jumpstart => {
                "Nobody builds a deck. Pick two packs of twenty cards, each about one thing: goblins, dragons, wizards. \
                 They are shuffled together, and off you go."
                    .into()
            }
            MatchFormat::Momir => {
                "Nobody has a deck, only sixty basic lands each. Once in each of your turns, discard a card and pay as much \
                 mana as you like: you get a random creature that costs as much, out of all there are."
                    .into()
            }
        }
    }

    /// Draft a deck for it first, instead of being dealt one.
    fn has_draft(self) -> bool {
        self.has_styles() || self == MatchFormat::Commander(CommanderKind::Draft)
    }

    /// There are several ways to do that ([`DraftStyle`]).
    fn has_styles(self) -> bool {
        matches!(self, MatchFormat::Cube | MatchFormat::Sos | MatchFormat::Sealed)
    }

    /// The gamemode to ask a server for.
    pub(crate) fn to_lobby_format(self) -> LobbyFormat {
        match self {
            MatchFormat::Constructed(_) => LobbyFormat::Constructed,
            MatchFormat::Cube => LobbyFormat::Cube,
            MatchFormat::Sos => LobbyFormat::Sos,
            MatchFormat::Sealed => LobbyFormat::Sealed,
            MatchFormat::Commander(_) => LobbyFormat::Commander,
            MatchFormat::Jumpstart => LobbyFormat::Jumpstart,
            MatchFormat::Momir => LobbyFormat::Momir,
        }
    }

    /// Whether someone can play a deck of their own in it.
    pub(crate) fn takes_decks(self) -> bool {
        !matches!(self, MatchFormat::Jumpstart | MatchFormat::Momir | MatchFormat::Commander(CommanderKind::Draft))
    }

    /// What a table in a lobby plays, by its settings.
    pub(crate) fn at_table(format: LobbyFormat, settings: TableSettings) -> MatchFormat {
        match format {
            LobbyFormat::Constructed => MatchFormat::Constructed(settings.cards),
            LobbyFormat::Cube => MatchFormat::Cube,
            LobbyFormat::Sos => MatchFormat::Sos,
            LobbyFormat::Sealed => MatchFormat::Sealed,
            LobbyFormat::Commander => MatchFormat::Commander(settings.kind),
            LobbyFormat::Jumpstart => MatchFormat::Jumpstart,
            LobbyFormat::Momir => MatchFormat::Momir,
        }
    }
}

impl From<&crabomination::net::LobbyInfo> for MatchFormat {
    fn from(info: &crabomination::net::LobbyInfo) -> Self {
        MatchFormat::at_table(info.format, info.settings)
    }
}

/// What Pauper Commander is written down as.
const PAUPER_COMMANDER: &str = "paupercommander";
/// And a Commander draft.
const COMMANDER_DRAFT: &str = "commanderdraft";

/// Where the Sealed mode reads your deck from: `$CRAB_SEALED_DECK` if
/// set, otherwise `<repo>/decks/sealed.txt`.
pub fn sealed_deck_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("CRAB_SEALED_DECK") {
        return resolve_deck_path(std::path::PathBuf::from(&p));
    }
    repo_root()
        .map(|r| r.join("decks").join("sealed.txt"))
        .unwrap_or_else(|| std::path::PathBuf::from("decks/sealed.txt"))
}

/// A relative path is resolved against the repo root as well as
/// the working directory. `cargo run` leaves the child's cwd
/// wherever the shell was, so `-p crabomination_client` from
/// inside the crate directory made `decks/foo.txt` point at
/// `crabomination_client/decks/foo.txt` — which does not exist,
/// and the seat quietly filled with a generated deck instead.
///
/// A leading `~` is the home directory: a shell expands it, a text field
/// doesn't, and the lobby's gave "No such file" for a path copied from one.
pub(crate) fn resolve_deck_path(given: std::path::PathBuf) -> std::path::PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    let given = match (given.strip_prefix("~"), dirs::home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => given,
    };
    if given.exists() || given.is_absolute() {
        return given;
    }
    if let Some(root) = repo_root() {
        let rooted = root.join(&given);
        if rooted.exists() {
            return rooted;
        }
    }
    given
}

/// The workspace root, found by walking up from this crate until a
/// `Cargo.lock` appears. `None` if the binary was moved somewhere with
/// no workspace above it, or downloaded.
fn repo_root() -> Option<std::path::PathBuf> {
    if crate::install::DOWNLOADED {
        return None;
    }
    let mut dir: &std::path::Path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    loop {
        if dir.join("Cargo.lock").exists() {
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
}

/// Sealed: your hand-built deck against a randomly generated one.
///
/// The opponent is drawn from the same generator the recommender's
/// gauntlet uses, so "how does my build do here" is the same question
/// the tool answers — just played by hand. A missing or unparseable deck
/// file is not fatal: the seat falls back to a generated build so the
/// mode always starts, with the reason on stderr.
fn build_sealed_state() -> GameState {
    use rand::RngExt;
    let mut rng = rand::rng();
    let seed: u64 = rng.random();
    let packs = opponent_pack_count();
    let colors = opponent_colors();
    // The opponent's seat: generated (the default) unless
    // `$CRAB_SEALED_OPP` names a decklist — set it to race two
    // constructed decks in the client. Naming a deck is always an
    // explicit request, so a deck that cannot be played is a hard
    // error, never a silent substitute (same rule as CRAB_SEALED_DECK
    // below); `--opponent-packs` and `--opponent-colors` describe a deck
    // to *generate*, so both are meaningless for a pinned deck and are
    // ignored — with a line saying so, because "only Lorehold" quietly
    // not applying is the failure this mode has to make visible.
    let (opponent, opp_label) = match std::env::var("CRAB_SEALED_OPP") {
        Ok(p) => {
            if !colors.is_empty() {
                eprintln!(
                    "sealed: CRAB_SEALED_OPP pins the opponent's deck — --opponent-colors ignored"
                );
            }
            let opp_path = resolve_deck_path(std::path::PathBuf::from(&p));
            let refuse_opp = |reason: &str| -> ! {
                eprintln!(
                    "\nsealed: cannot play opponent deck {} — {reason}.\n\
                     CRAB_SEALED_OPP named this deck, so no substitute is being made.\n\
                     Note relative paths resolve against the working directory or the repo root;\n\
                     `cargo run` keeps the shell's directory, so an absolute path is safest.\n",
                    opp_path.display()
                );
                std::process::exit(2)
            };
            let text = std::fs::read_to_string(&opp_path)
                .unwrap_or_else(|e| refuse_opp(&format!("{e}")));
            let parse = crabomination::decklist::parse_decklist(&text);
            for bad in &parse.unknown {
                eprintln!("sealed: opponent deck — skipping unrecognized line {bad}");
            }
            if parse.main.len() < 40 {
                refuse_opp(&format!(
                    "it has {} maindeck cards and a sealed deck needs 40",
                    parse.main.len()
                ));
            }
            let label = opp_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Opponent deck".into());
            (parse.main, label)
        }
        Err(_) => {
            let (deck, label) =
                crabomination::selfplay::random_sealed_opponent_in_colors(seed, packs, colors);
            // A restricted lattice can come back empty if the pool has no
            // playable card in the named colours at all. That is a 0-card
            // opponent, i.e. an unplayable match; say which knob caused it
            // rather than dealing the player an opening hand against nothing.
            if deck.len() < 40 {
                let what = if colors.is_empty() {
                    format!("a {packs}-pack pool")
                } else {
                    format!(
                        "the {} cards of a {packs}-pack pool",
                        crabomination::selfplay::color_identity_name(colors),
                    )
                };
                eprintln!(
                    "\nsealed: the generated opponent came out at {} cards — {what} cannot fill a\n\
                     40-card deck. Try more packs, or a different colour pair.\n",
                    deck.len(),
                );
                std::process::exit(2);
            }
            (deck, label)
        }
    };

    let path = sealed_deck_path();
    // Whether the player *asked* for this specific deck. Falling back to
    // a generated build is right for the default path (a bare checkout
    // should still be playable) and wrong for an explicit request: the
    // mode then plays a deck the user never chose, and the only notice
    // is one stderr line under Bevy's startup logs. Explicit requests
    // fail loudly instead.
    let explicit = std::env::var_os("CRAB_SEALED_DECK").is_some();
    let refuse = |reason: &str| -> ! {
        eprintln!(
            "\nsealed: cannot play {} — {reason}.\n\
             CRAB_SEALED_DECK named this deck, so no substitute is being made.\n\
             Note relative paths resolve against the working directory or the repo root;\n\
             `cargo run` keeps the shell's directory, so an absolute path is safest.\n",
            path.display()
        );
        std::process::exit(2)
    };
    let player = match std::fs::read_to_string(&path) {
        Ok(text) => {
            let parse = crabomination::decklist::parse_decklist(&text);
            for bad in &parse.unknown {
                eprintln!("sealed: skipping unrecognized line {bad}");
            }
            if parse.main.len() < 40 {
                if explicit {
                    refuse(&format!(
                        "it has {} maindeck cards and a sealed deck needs 40",
                        parse.main.len()
                    ));
                }
                eprintln!(
                    "sealed: {} has {} maindeck cards (want 40) — filling the seat with a generated deck",
                    path.display(),
                    parse.main.len()
                );
                crabomination::selfplay::random_sealed_opponent(seed ^ 0xF00D).0
            } else {
                eprintln!("sealed: playing {} ({} cards) vs {opp_label}", path.display(), parse.main.len());
                parse.main
            }
        }
        Err(e) => {
            if explicit {
                refuse(&format!("{e}"));
            }
            eprintln!("sealed: {} unreadable ({e}) — using a generated deck", path.display());
            crabomination::selfplay::random_sealed_opponent(seed ^ 0xF00D).0
        }
    };
    crabomination::draft::build_draft_match_state(player, opponent, "Player".into(), opp_label)
}

/// `--opponent-packs N` — how many boosters the bot's sealed pool is
/// opened from. Six is a standard pool; more cards means a better 40 out
/// of the same builder, which is the difficulty dial. Clamped to a sane
/// range so a typo can't spend a minute generating a pool.
fn opponent_pack_count() -> usize {
    opponent_pack_count_from(std::env::args().skip(1))
}

const MIN_OPPONENT_PACKS: usize = 1;
const MAX_OPPONENT_PACKS: usize = 60;

fn opponent_pack_count_from(args: impl Iterator<Item = String>) -> usize {
    args.collect::<Vec<_>>()
        .windows(2)
        .find_map(|w| (w[0] == "--opponent-packs").then(|| w[1].parse::<usize>().ok()))
        .flatten()
        .map(|n| {
            let clamped = n.clamp(MIN_OPPONENT_PACKS, MAX_OPPONENT_PACKS);
            if clamped != n {
                eprintln!("sealed: --opponent-packs {n} clamped to {clamped}");
            }
            clamped
        })
        .unwrap_or(crabomination::selfplay::SEALED_PACKS)
}

/// `--opponent-colors <spec>` — pin the generated sealed opponent to one
/// colour identity, so the seat across the table is always the same deck
/// archetype ("let me practise this build against Lorehold"). Absent, the
/// builder plays whichever colours its pool is deepest in.
///
/// A spec that doesn't parse **exits** rather than falling back to an
/// unrestricted opponent. `--opponent-packs` can degrade quietly because a
/// wrong pack count is visible in the game that follows; a wrong colour
/// spec is not — the player gets a deck of some other colour that looks
/// exactly like the one they asked for, and the whole point of the flag is
/// the guarantee. Same rule the pinned-deck paths above follow.
fn opponent_colors() -> ColorSet {
    match opponent_colors_from(std::env::args().skip(1)) {
        Ok(colors) => colors,
        Err(why) => {
            eprintln!("\nsealed: {why}\n");
            std::process::exit(2)
        }
    }
}

const OPPONENT_COLORS_ARG: &str = "--opponent-colors";

/// [`opponent_colors`] over an explicit argument list. `Ok(ColorSet::empty())`
/// when the flag is absent — the unrestricted default.
fn opponent_colors_from(args: impl Iterator<Item = String>) -> Result<ColorSet, String> {
    let args: Vec<String> = args.collect();
    let Some(at) = args.iter().position(|a| a == OPPONENT_COLORS_ARG) else {
        return Ok(ColorSet::empty());
    };
    let spec = args
        .get(at + 1)
        .filter(|s| !s.starts_with("--"))
        .ok_or_else(|| format!("{OPPONENT_COLORS_ARG} needs a value. {SPEC_HELP}"))?;
    parse_color_identity(spec)
}

const SPEC_HELP: &str = "Give a college (lorehold, prismari, quandrix, silverquill, \
                         witherbloom) or two-or-more WUBRG letters (rw, wubr).";

/// A colour-identity spec: a Strixhaven college name, or WUBRG letters with
/// `/`, `,`, `-` and spaces allowed as separators — so `lorehold`, `rw`,
/// `WR` and `r/w` are one set, and the sealed pool's five colleges are
/// nameable as themselves.
fn parse_color_identity(spec: &str) -> Result<ColorSet, String> {
    if let Some(college) = College::from_name(spec) {
        return Ok(college.colors().iter().collect());
    }
    let mut colors = ColorSet::empty();
    for ch in spec.chars().filter(|c| !"/,-_ \t".contains(*c)) {
        colors.insert(match ch.to_ascii_uppercase() {
            'W' => MtgColor::White,
            'U' => MtgColor::Blue,
            'B' => MtgColor::Black,
            'R' => MtgColor::Red,
            'G' => MtgColor::Green,
            _ => {
                return Err(format!(
                    "{OPPONENT_COLORS_ARG} {spec:?} is not a colour identity. {SPEC_HELP}"
                ));
            }
        });
    }
    // The sealed builder enumerates pairs and wider — it has no mono-colour
    // shape to offer — so one colour would silently produce no deck at all.
    if colors.len() < 2 {
        return Err(format!(
            "{OPPONENT_COLORS_ARG} {spec:?} names {} colour(s); the sealed builder only \
             builds two-or-more-colour decks. {SPEC_HELP}",
            colors.len(),
        ));
    }
    Ok(colors)
}

#[derive(Resource, Clone)]
pub(crate) struct MenuFields {
    pub(crate) player_name: String,
    /// Another player is at this computer, in the second seat, and called this.
    pub(crate) two_here: bool,
    pub(crate) second_name: String,
    pub(crate) host_port: String,
    /// Whether the router is asked to let players from the internet in.
    pub(crate) host_online: bool,
    pub(crate) join_addr: String,
    /// Path to a plain-text decklist (Arena / MTGO format) for the
    /// "Open File" button; a Commander lobby submits this list too.
    pub(crate) deck_path: String,
    pub(crate) format: MatchFormat,
    /// Play a two-player game against a bot as a match ([`Series`]).
    pub(crate) best_of_three: bool,
    /// How strong the bots of a game here play.
    pub(crate) bots: BotStrength,
    /// The pool of cards for Constructed, while another format is picked.
    pub(crate) pool: CardPool,
    /// Which Commander is played, while another format is picked.
    pub(crate) kind: CommanderKind,
    /// The seats of a game here, the player's included, where the variant
    /// doesn't settle it ([`Self::seats_in`]): in Commander, and in the others.
    pub(crate) pod_size: usize,
    pub(crate) table_size: usize,
    /// The set whose packs are drafted, or opened for Sealed.
    pub(crate) set: SetCode,
    /// The one of those for a Commander draft.
    pub(crate) pod_set: SetCode,
    /// How a deck is drafted.
    pub(crate) style: DraftStyle,
    /// The player's own rules, for every game here.
    pub(crate) house: HouseRules,
    /// What the deck picker has chosen for the seats of a Commander game, and
    /// for those of a duel with decks of sixty.
    pub(crate) pod_decks: Decks,
    pub(crate) duel_decks: Decks,
    pub(crate) variant: Variant,
    pub(crate) lead: Lead,
    /// Which Horde comes, or any.
    pub(crate) army: Option<Army>,
    /// The packs the player picked for Jumpstart, or any two.
    pub(crate) packs: Option<[usize; 2]>,
    /// One of the player's own cubes (`crate::cubes`), by its name, in place of
    /// the built-in one.
    pub(crate) cube: Option<DeckName>,
}

impl Default for MenuFields {
    fn default() -> Self {
        // Text fields persist across launches via the config file; empty
        // config values fall back to the out-of-the-box defaults.
        let saved = crate::config::load().gameplay;
        let player_name = if saved.player_name.trim().is_empty() {
            // Seeded from the OS username so it's meaningful out of the box.
            default_player_name()
        } else {
            saved.player_name.chars().take(MAX_PLAYER_NAME_LEN).collect()
        };
        let join_addr = if saved.join_addr.trim().is_empty() {
            default_join_addr()
        } else {
            saved.join_addr
        };
        let deck_path = if saved.deck_path.trim().is_empty() {
            "deck.txt".to_string()
        } else {
            saved.deck_path
        };
        Self {
            player_name,
            two_here: false,
            second_name: saved.second_name.chars().take(MAX_PLAYER_NAME_LEN).collect(),
            // Default to the same port the standalone `crabomination_server`
            // binary uses, so a remote client can run the standalone server
            // on the same port and these defaults work out-of-the-box.
            host_port: DEFAULT_HOST_PORT.to_string(),
            host_online: saved.host_online,
            join_addr,
            deck_path,
            format: MatchFormat::default(),
            best_of_three: saved.best_of_three,
            bots: saved.bot_strength,
            pool: CardPool::default(),
            kind: CommanderKind::default(),
            pod_size: 4,
            table_size: 2,
            set: crate::sets::last_picked(&saved.set),
            pod_set: crabomination::command_draft::newest(),
            style: DraftStyle::default(),
            house: HouseRules::default(),
            pod_decks: Decks::for_a_pod(),
            duel_decks: Decks::default(),
            variant: Variant::None,
            lead: Lead::You,
            army: None,
            packs: None,
            cube: None,
        }
    }
}

/// The port hosting listens on unless told otherwise.
const DEFAULT_HOST_PORT: &str = "7777";

/// Maximum length of a player's display name (clamped on input and trimmed
/// before it's sent to the lobby server).
const MAX_PLAYER_NAME_LEN: usize = 20;

/// Seed the player name from the OS username, falling back to "Player".
fn default_player_name() -> String {
    let raw = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "Player".to_string()
    } else {
        trimmed.chars().take(MAX_PLAYER_NAME_LEN).collect()
    }
}

/// The server a fresh install offers to join: `CRAB_SERVER`, if set. There is
/// none to guess at otherwise, and what was offered (this machine) hid that
/// the field wants an invite.
#[cfg(not(target_arch = "wasm32"))]
fn default_join_addr() -> String {
    std::env::var("CRAB_SERVER").unwrap_or_default()
}

/// The browser can only open a WebSocket, so it offers the server's WS port
/// (`CRAB_WS_BIND`'s default, 7778) on the host that served the page — the
/// usual deployment puts the bundle and the server on one machine. The TCP
/// port the native default names can never connect from here. A public website
/// has no server beside it.
#[cfg(target_arch = "wasm32")]
fn default_join_addr() -> String {
    if cfg!(feature = "site") {
        return String::new();
    }
    let host = web_sys::window()
        .and_then(|w| w.location().hostname().ok())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    format!("{host}:7778")
}

// ── What the menu shows and hands on ─────────────────────────────────────────

/// Goes with the menu when it closes: its page, and the overlays over it.
#[derive(Component)]
pub(crate) struct MenuRoot;

/// Current menu feedback message (import errors, validation results,
/// connection failures — also set from `lobby_ui` when a connect bounces
/// the player back to the menu).
#[derive(Resource, Default)]
pub struct MenuStatus(pub String);

/// A successfully imported deck, consumed by `spawn_inprocess_bot`
/// (it outranks the format's stock decks, like `DraftedDecks`).
/// `commanders` is filled only by a Commander-mode import, which seats the
/// deck in a pod instead of a two-player match.
#[derive(Resource, Clone, Default)]
pub struct ImportedDeck {
    /// What the player calls it; empty if they don't.
    pub name: String,
    pub main: Vec<crabomination::cube::CardFactory>,
    pub commanders: Vec<crabomination::cube::CardFactory>,
    /// Its sideboard: of a limited deck, the rest of its pool.
    pub side: Vec<crabomination::cube::CardFactory>,
}

/// Trim a display name and fall back to "Player" when it's blank, so the
/// server never receives an empty name.
pub(crate) fn sanitize_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "Player".to_string()
    } else {
        trimmed.to_string()
    }
}

// ── Network setup invoked by `OnEnter(InGame)` ───────────────────────────────

/// Read the queued `PendingNetMode` and install `NetOutbox`/`NetInbox`. Falls
/// back to a local Modern bot match if no choice was queued (e.g. tests
/// bypass the menu).
pub fn start_net_session_from_menu(world: &mut World) {
    // On the lobby path the net session is already installed (we connected to
    // the lobby server) and the match is running server-side; below we still
    // set up the in-game meta resources but skip re-spawning a session.
    let already_connected = world.contains_resource::<NetOutbox>();

    // Lines the menu and the lobby put in the log aren't this game's. (The
    // last match's went with it: `systems::fresh_match`.)
    if let Some(mut log) = world.get_resource_mut::<crate::game::GameLog>() {
        log.entries.clear();
    }

    let (mode, format) = world
        .get_resource_mut::<PendingNetMode>()
        .and_then(|mut r| r.0.take())
        .unwrap_or((NetMode::LocalBot, MatchFormat::default()));
    // A server's match is of the format that says, or its lobby's; nothing in
    // the menu chose it, and it was filed as Modern.
    let said = |world: &World| {
        let link = world.get_resource::<crate::net_plugin::ServerLink>().and_then(|link| link.format);
        let lobby = || Some((&world.get_resource::<crate::net_plugin::LobbyState>()?.joined.as_ref()?.0).into());
        link.or_else(lobby).filter(|_| already_connected)
    };
    let format = said(world).unwrap_or(format);

    // Stash the chosen format + mode kind so the game-over modal can
    // (a) launch an equivalent rematch without revisiting the menu,
    // and (b) decide whether to show the auto-rematch counter
    // (Spectate Bot vs Bot only — Human vs Bot would be jarring).
    //
    // These must be inserted even on the lobby path (already_connected): the
    // in-game game-over systems read `ActiveMatchFormat` as a required
    // resource every frame, so skipping them used to crash the moment a lobby
    // match started.
    world.insert_resource(crate::systems::game_over::ActiveMatchFormat(format));
    // A match is started again from its first game. One that goes on has all of
    // this from before.
    if !matches!(mode, NetMode::NextGame | NetMode::Continue) {
        world.remove_resource::<Series>();
        world.remove_resource::<crate::unfinished::Playing>();
        let deck = crate::systems::lobby_ui::played_deck(world).filter(|_| already_connected);
        world.insert_resource(deck.unwrap_or_default());
        let start = MatchStart {
            mode: mode.clone(),
            format,
            imported: world.get_resource::<ImportedDeck>().cloned(),
            drafted: world.get_resource::<DraftedDecks>().cloned(),
        };
        world.insert_resource(start);
    }
    crate::runs::sit_down(world);
    crate::adventure::sit_down(world);
    crate::climb::sit_down(world);
    crate::champions::sit_down(world);
    let kind = match &mode {
        NetMode::SpectateBots => crate::systems::game_over::ActiveMatchKind::SpectateBotVsBot,
        _ => crate::systems::game_over::ActiveMatchKind::HumanVsBot,
    };
    world.insert_resource(kind);

    // Lobby flow: the net session was already installed when we connected to
    // the lobby server, and the match is already running server-side — just
    // consume it. Re-running the spawn below would clobber the live connection.
    if already_connected {
        return;
    }

    match mode {
        NetMode::LocalBot => spawn_inprocess_bot(world, format),
        NetMode::NextGame => match world.get_resource_mut::<Series>().map(|mut series| series.next_game()) {
            Some(mut state) => {
                match world.get_resource::<MatchStart>().map(MatchStart::part_of).unwrap_or_default() {
                    PartOf::Adventure(id, _) => {
                        if let Some(foe) = crate::adventure::foe_of(id) {
                            foe.sit_down(&mut state, 1);
                        }
                    }
                    PartOf::Climb(..) | PartOf::Famous | PartOf::Champion(..) => {}
                    PartOf::Nothing | PartOf::Run(..) => {
                        if let Some(fields) = world.get_resource::<MenuFields>() {
                            fields.set_up(format, &mut state);
                        }
                    }
                }
                spawn_kept_match(world, format, state);
            }
            None => spawn_inprocess_bot(world, format),
        },
        NetMode::Continue => match crate::unfinished::resuming(world) {
            Some((entry, game)) => {
                spawn_bot_match(world, format, game.state, Some((entry, game.journal)), Some(game.resumed));
            }
            None => spawn_inprocess_bot(world, format),
        },
        NetMode::Replay => {
            if let Some(replay) = world.resource_mut::<crate::replay::Opening>().begin() {
                world.insert_resource(replay);
            }
        }
        NetMode::PlayOn => {
            if let Some(from) = world.get_resource::<crate::replay::PlayOn>().cloned() {
                spawn_restored_state(world, from.state, from.seat);
            }
        }
        NetMode::SpectateBots => spawn_spectate_bots(world, format),
        NetMode::LayoutFixture { seats } => spawn_layout_fixture(world, seats),
        NetMode::Puzzle { index } => {
            let items = crate::systems::puzzles::puzzles();
            let Some(item) = items.get(index) else { return spawn_inprocess_bot(world, format) };
            let (run, mut state) = crate::systems::puzzles::ActivePuzzle::new(item);
            // The benchmark builds its positions with the engine's "P0" /
            // "P1", which the HUD and log printed as the seats' names.
            name_seats(&mut state, Some(&menu_player_name(world)), "Bot");
            world.insert_resource(crate::systems::puzzles::PuzzleRun { active: Some(run) });
            // Its answers don't count, so they come at once: no search.
            let bots = Bots::resumed(&state, BotStrength::Medium);
            play(world, LocalMatch { state, seat: Some(0), second: None, bots });
        }
        NetMode::Board(board) => {
            let Ok(mut state) = board.deal() else { return crate::net_plugin::leave_match(world, "That board can't be played.".into()) };
            name_seats(&mut state, Some(&menu_player_name(world)), "Bot");
            let active = crate::systems::puzzles::ActivePuzzle::of_board(&board, &state);
            world.insert_resource(crate::systems::puzzles::PuzzleRun { active });
            let bots = Bots::resumed(&state, bot_strength(world));
            play(world, LocalMatch { state, seat: Some(0), second: None, bots });
        }
        NetMode::Endless(made) => {
            let Ok(mut state) = made.board.deal() else { return crate::net_plugin::leave_match(world, "That board can't be played.".into()) };
            name_seats(&mut state, Some(&menu_player_name(world)), "Bot");
            // It starts at this much: "2 −18" and the red edge of low life would
            // tell of something that didn't happen.
            state.players.iter_mut().for_each(|p| p.starting_life = p.life);
            let active = Some(crate::systems::puzzles::ActivePuzzle::endless(made, &state));
            world.insert_resource(crate::systems::puzzles::PuzzleRun { active });
            play(world, LocalMatch { state, seat: Some(0), second: None, bots: Bots::Blocker });
        }
        #[cfg(not(target_arch = "wasm32"))]
        NetMode::Mistake(file) => {
            let Some(trial) = crate::mistakes::begin(&file) else {
                return crate::net_plugin::leave_match(world, "That board can't be read by this version of the game.".into());
            };
            let (state, seat) = ((*trial.mistake.state).clone(), trial.mistake.seat);
            let active = Some(crate::systems::puzzles::ActivePuzzle::of_mistake(trial));
            world.insert_resource(crate::systems::puzzles::PuzzleRun { active });
            let bots = Bots::resumed(&state, BotStrength::Medium);
            play(world, LocalMatch { state, seat: Some(seat), second: None, bots });
            if let Some(outbox) = world.get_resource::<NetOutbox>() {
                outbox.listen();
            }
            // To pass here may have been the mistake: that is for the player to do.
            world.insert_resource(crate::systems::takeback::RewindHold::until_they_act());
        }
        NetMode::Lesson(kind) => {
            let state = crate::lesson::table::deal(kind, &menu_player_name(world));
            world.insert_resource(crate::lesson::Lesson::begin(kind));
            play(world, LocalMatch { state, seat: Some(0), second: None, bots: Bots::Practice(kind) });
        }
        NetMode::LoadDebugState { path } => match spawn_loaded_debug_state(world, &path) {
            Ok(()) => eprintln!("net: loaded debug state from {}", path.display()),
            Err(e) => {
                eprintln!("net: load {} failed ({e})", path.display());
                crate::net_plugin::leave_match(world, not_loaded(&path));
            }
        },
        // No session to spawn — arm the reconnect loop with the persisted
        // token and let `maybe_reconnect` claim the seat.
        NetMode::Rejoin { addr, token } => {
            let fields = world.resource::<MenuFields>();
            let (player, online) = (sanitize_name(&fields.player_name), fields.host_online);
            world.resource_mut::<Hosting>().host_again(&addr, &player, online);
            let mut resume = world.resource_mut::<crate::net_plugin::ResumeInfo>();
            resume.server_addr = Some(addr);
            resume.token = Some(token);
            resume.down = Some(Default::default());
            eprintln!("net: rejoining previous match…");
        }
    }
}

/// What the menu says of a debug state it can't load. It used to start a game
/// against a bot instead, which looked like the saved board was wrong.
fn not_loaded(path: &std::path::Path) -> String {
    let name = path.file_name().map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy());
    if path.exists() {
        format!("Can't load {name}: it is damaged, or from another version of the game.")
    } else {
        format!("Can't load {name}: there's no such file.")
    }
}

/// The menu's display name (trimmed), falling back to "Player".
pub(crate) fn menu_player_name(world: &World) -> String {
    world
        .get_resource::<MenuFields>()
        .map(|f| f.player_name.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Player".to_string())
}

fn spawn_inprocess_bot(world: &mut World, format: MatchFormat) {
    let player = menu_player_name(world);
    let mut fields = world.get_resource::<MenuFields>().cloned().unwrap_or_default();
    // A deck the player brings comes before one they drafted, and that before
    // a card on test, which comes before the decks they picked. Taken, so that
    // the next game from the menu is what the menu says.
    let imported = world.remove_resource::<ImportedDeck>();
    let drafted = world.remove_resource::<DraftedDecks>();
    let on_test = world.get_resource::<crate::audit::AuditTarget>().and_then(|t| t.0.clone());
    if let (None, None, Some(card)) = (&imported, &drafted, &on_test) {
        let mut state = crate::audit::build_audit_state(card).unwrap_or_else(|| {
            eprintln!("audit: unknown card '{card}', falling back to {format:?}");
            format.build_state()
        });
        name_seats(&mut state, Some(&player), "Bot");
        // It is the player's to play first.
        return spawn_bot_match(world, format, state, None, None);
    }
    let part_of = drafted.as_ref().map(|decks| decks.part_of).unwrap_or_default();
    if let Some(decks) = &drafted {
        fields.sit_down_with(decks);
    }
    let second = fields.two_here;
    let mut dealt = match (imported, drafted) {
        (None, Some(decks)) => crate::dealing::deal_drafted(decks, &player),
        (imported, _) => crate::dealing::deal(&fields, format, imported, Some(&player)),
    };
    seat_bots(&mut dealt.state, 1 + usize::from(second));
    dealt.state.roll_for_first_turn();
    world.insert_resource(crate::systems::match_history::PlayedDeck::dealt(dealt.name.clone(), &dealt.state));
    if dealt.state.players.len() == 2 && fields.best_of_three && fields.can_be_a_match(format) {
        world.insert_resource(Series::new(format, &dealt.state, &dealt.sides));
    }
    fields.set_up(format, &mut dealt.state);
    match part_of {
        PartOf::Adventure(id, _) => {
            if let Some(foe) = crate::adventure::foe_of(id) {
                foe.sit_down(&mut dealt.state, 1);
            }
        }
        PartOf::Climb(..) => crate::climb::set_up(world, &mut dealt.state),
        PartOf::Nothing | PartOf::Run(..) | PartOf::Famous | PartOf::Champion(..) => {}
    }
    dealt.seat_sideboards(format);
    if second {
        dealt.state.players[1].name = sanitize_name(&fields.second_name);
        crate::looks::dress(world, &mut dealt.state);
        return spawn_match(world, format, dealt.state, Some(1), None, None);
    }
    spawn_kept_match(world, format, dealt.state);
}

/// Have the bots, who sit from seat `from` on, be somebody (`crabomination::characters`).
/// Against the same decks it is the same ones: in the next game of a match, and in a rematch.
fn seat_bots(state: &mut GameState, from: usize) {
    use crabomination::characters::{cast, seed_of, sit_down};
    let cast = cast(seed_of(state));
    sit_down(state, from..state.players.len(), &cast);
}

/// [`spawn_bot_match`], to go on with if it is left.
fn spawn_kept_match(world: &mut World, format: MatchFormat, mut state: GameState) {
    crate::looks::dress(world, &mut state);
    let kept = crate::unfinished::keep(world, format, &state);
    spawn_bot_match(world, format, state, kept, None);
}

/// Seat the player and the bots at `state`, and start it. It is written down
/// where it is `kept`, if it is, and goes on if it is `resumed`.
fn spawn_bot_match(
    world: &mut World,
    format: MatchFormat,
    state: GameState,
    kept: Option<(crate::unfinished::Entry, Journal)>,
    resumed: Option<Resumed>,
) {
    spawn_match(world, format, state, None, kept, resumed);
}

/// [`spawn_bot_match`], with another player at this computer in seat `second`.
fn spawn_match(
    world: &mut World,
    format: MatchFormat,
    state: GameState,
    second: Option<usize>,
    kept: Option<(crate::unfinished::Entry, Journal)>,
    resumed: Option<Resumed>,
) {
    honest_for(format, &state);
    let strength = bot_strength(world);
    let bots = Bots::local(&state, format.is_limited(), strength);
    #[cfg(not(target_arch = "wasm32"))]
    local_match::start(world, LocalMatch { state, seat: Some(0), second, bots }, local_match::Kept { journal: kept, resumed });
    // A browser keeps nothing to go on with.
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (kept, resumed);
        local_match::start(world, LocalMatch { state, seat: Some(0), second, bots });
    }
}

/// How well the menu has the bots play, or who it is plays.
fn bot_strength(world: &World) -> BotStrength {
    let skill = match world.get_resource::<MatchStart>().map(MatchStart::part_of) {
        Some(PartOf::Adventure(id, _)) => crate::adventure::foe_of(id).map(|foe| foe.skill),
        Some(PartOf::Climb(_, floor)) => Some(crabomination::climb::skill(floor)),
        _ => None,
    };
    let of_the_menu = || world.get_resource::<MenuFields>().map_or(BotStrength::default(), |fields| fields.bots);
    skill.map_or_else(of_the_menu, crate::adventure::strength)
}

/// Start `game`, which is not one to go on with another day.
fn play(world: &mut World, game: LocalMatch) {
    #[cfg(not(target_arch = "wasm32"))]
    local_match::start(world, game, local_match::Kept::default());
    #[cfg(target_arch = "wasm32")]
    local_match::start(world, game);
}

/// Start the thread that drives a local match (or waits for a LAN peer and
/// then drives one). It resolves effects, so it gets the engine's stack
/// ([`crabomination::server::ENGINE_STACK_BYTES`]): a plain
/// `std::thread::spawn` is 2 MB, which a debug build's resolution overflows
/// (`--layout-fixture 4 --viewer-out` aborted 3/3 launched directly;
/// `cargo run` hid it, as `.cargo/config.toml`'s `RUST_MIN_STACK` only
/// reaches processes cargo starts).
pub(crate) fn spawn_match_thread(body: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new()
        .name("crab-match".into())
        .stack_size(crabomination::server::ENGINE_STACK_BYTES)
        .spawn(body)
    {
        eprintln!("could not start the match thread: {e}");
    }
}

/// What the match on the table was started as, so a rematch can start it
/// again: the same puzzle from its position, the drafted decks, the imported
/// list. A rematch used to know only "against a bot" or "watching bots" and
/// a format, so one after a puzzle dealt a Modern game under the old verdict,
/// and one after a draft dealt whatever the menu's format was.
#[derive(Resource, Clone)]
pub struct MatchStart {
    mode: NetMode,
    format: MatchFormat,
    imported: Option<ImportedDeck>,
    drafted: Option<DraftedDecks>,
}

impl MatchStart {
    pub(crate) fn new(
        mode: NetMode,
        format: MatchFormat,
        imported: Option<ImportedDeck>,
        drafted: Option<DraftedDecks>,
    ) -> Self {
        Self { mode, format, imported, drafted }
    }

    /// The decks it was started with that aren't the menu's.
    pub(crate) fn decks(&self) -> (Option<ImportedDeck>, Option<DraftedDecks>) {
        (self.imported.clone(), self.drafted.clone())
    }

    pub(crate) fn part_of(&self) -> PartOf {
        self.drafted.as_ref().map(|decks| decks.part_of).unwrap_or_default()
    }

    /// Whether the match is a real game, for the player's record: not a
    /// puzzle, a saved board being looked at or a card on test.
    pub fn is_a_game(&self) -> bool {
        matches!(self.mode, NetMode::LocalBot | NetMode::SpectateBots | NetMode::Rejoin { .. })
    }

    /// Whether it is played from a board of the player's (`crate::boards`).
    pub(crate) fn is_a_board(&self) -> bool {
        matches!(self.mode, NetMode::Board(_))
    }

    /// Queue this start again and re-enter the match: leaving the old one
    /// tears it down whole, and entering starts it as the menu would.
    pub fn again(
        &self,
        commands: &mut Commands,
        pending: &mut PendingNetMode,
        next_state: &mut NextState<AppState>,
    ) {
        if let Some(deck) = &self.imported {
            commands.insert_resource(deck.clone());
        }
        if let Some(decks) = &self.drafted {
            commands.insert_resource(decks.clone());
        }
        pending.0 = Some((self.mode.clone(), self.format));
        next_state.set(AppState::InGame);
    }
}

/// Shared handle to the authoritative engine state for the running
/// in-process match. Read-locked by the export prompt to embed both a
/// structured `GameSnapshot` and the full `GameState` JSON in saved
/// debug exports. `None`/empty when no in-process match is running, or
/// when the local client is connected to a remote (TCP) match — in
/// those cases the engine state lives on a different machine.
#[derive(Resource, Default, Clone)]
pub struct LatestSnapshot(pub SnapshotSink);

impl LatestSnapshot {
    pub fn read(&self) -> SnapshotSinkState {
        self.0.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

/// Spectate-only mode: every seat is a bot of the menu's strength, the local UI hooks
/// up a spectator channel that mirrors seat 0's projection. Any actions
/// the local UI submits are silently dropped server-side.
fn spawn_spectate_bots(world: &mut World, format: MatchFormat) {
    let mut fields = world.get_resource::<MenuFields>().cloned().unwrap_or_default();
    let mut dealt = match world.remove_resource::<DraftedDecks>() {
        Some(decks) => {
            fields.sit_down_with(&decks);
            let name = decks.name.clone();
            crate::dealing::deal_drafted(decks, &name)
        }
        None => crate::dealing::deal(&fields, format, None, None),
    };
    seat_bots(&mut dealt.state, 0);
    dealt.state.roll_for_first_turn();
    fields.set_up(format, &mut dealt.state);
    dealt.seat_sideboards(format);
    let state = dealt.state;
    honest_for(format, &state);
    let bots = Bots::local(&state, format.is_limited(), fields.bots);
    play(world, LocalMatch { state, seat: None, second: None, bots });
}

/// The layout harness's fixture board, with its `--viewer-out` /
/// `--hold-seat` variations applied.
fn spawn_layout_fixture(world: &mut World, seats: usize) {
    let args = world.get_resource::<crate::layout_harness::HarnessArgs>().cloned().unwrap_or_default();
    // A duel's view carries the value net's win chance; load it as a real
    // match's bot would, so the fixture shows the meter.
    if seats == 2 {
        load_champion_once();
    }
    let mut state = crate::layout_harness::fixture_state(seats, args.partners, args.hand);
    if let Some(depth) = args.stack {
        crate::layout_harness::put_spells_on_stack(&mut state, depth);
    }
    if args.tokens {
        crate::layout_harness::add_token_piles(&mut state);
    }
    if args.looks {
        for (seat, player) in state.players.iter_mut().enumerate() {
            player.look = crate::layout_harness::sample_look(seat);
        }
    }
    if args.heads {
        Variant::TwoHeadedGiant.set_up(&mut state, 1);
        (state.active_player_idx, state.priority.player_with_priority) = (0, 0);
    }
    if args.viewer_out {
        crate::layout_harness::knock_out_viewer(&mut state);
    }
    // `--hover-card` naming a card the fixture doesn't hold deals it into
    // the viewer's hand, so any card's preview can be captured (a split
    // card's, a battle's).
    if let Some(name) = &args.hover_card {
        let held = |p: &crabomination::player::Player| p.hand.iter().any(|c| c.definition.name == name.as_str());
        let on_board = state.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == name.as_str());
        if !on_board
            && !held(&state.players[0])
            && let Some(def) = crabomination::catalog::lookup_by_name(name)
        {
            state.add_card_to_hand(0, def);
        }
    }
    let Some(held) = args.hold_seat.filter(|s| *s != 0 && *s < state.players.len()) else {
        spawn_restored_state(world, state, 0);
        return;
    };
    let (server_seat, ClientChannel { tx, rx }) = seat_pair();
    let (held_seat, held_client) = seat_pair();
    // The held player's end stays open and silent for the whole run.
    std::mem::forget(held_client);
    let mut held_seat = Some(held_seat);
    let mut human = Some(server_seat);
    let occupants: Vec<SeatOccupant> = (0..state.players.len())
        .map(|seat| match seat {
            0 => SeatOccupant::Human(human.take().expect("seat 0 once")),
            s if s == held => SeatOccupant::Human(held_seat.take().expect("held seat once")),
            _ => SeatOccupant::Bot(Box::new(HeuristicBot::new())),
        })
        .collect();
    spawn_match_thread(move || {
        run_match_full(state, occupants, vec![], None);
    });
    world.insert_resource(NetOutbox::new(tx));
    world.insert_resource(NetInbox(Mutex::new(rx)));
}

/// Run `state` as a live local match with the human in `viewer_seat` and a
/// bot of the menu's strength in every other seat (a restored pod keeps all
/// its seats).
fn spawn_restored_state(world: &mut World, state: GameState, viewer_seat: usize) {
    let bots = Bots::resumed(&state, bot_strength(world));
    play(world, LocalMatch { state, seat: Some(viewer_seat), second: None, bots });
}

/// Load a previously exported debug state file. If the export carries a
/// full `GameSnapshot` (the new format), the snapshot is restored into a
/// real `GameState` and run as an in-process match against bots
/// — meaning the user can keep playing from the saved board, which is
/// the whole point of this debug workflow.
///
/// Older view-only exports fall back to read-only inspection: the
/// `ClientView` is seeded into `CurrentView` directly, no `NetOutbox` is
/// installed (so the input handler bails out), and the player can poke
/// around the board but not advance it.
fn spawn_loaded_debug_state(world: &mut World, path: &std::path::Path) -> std::io::Result<()> {
    let export = crate::debug_export::load_debug_export(path)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let log_prefix = format!(
        "Loaded debug state from {}",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("?")
    );
    let bug_note = (!export.message.is_empty())
        .then(|| format!("  bug note: {}", export.message));

    // Prefer the bit-exact full GameState when present; fall back to
    // the schema-stable GameSnapshot (with the trigger-stack caveat);
    // fall back again to view-only inspection for legacy exports.
    let restored_with_dropped: Option<(GameState, usize, &'static str)> =
        if let Some(full) = export.full_state {
            Some((full, 0, "full GameState"))
        } else if let Some(snap) = export.snapshot.clone() {
            let dropped = snap.dropped_triggers;
            match snap.restore() {
                Ok(state) => Some((state, dropped, "snapshot")),
                Err(e) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("restore snapshot: {e}"),
                    ));
                }
            }
        } else {
            None
        };

    if let Some((restored, dropped_triggers, source_label)) = restored_with_dropped {
        spawn_restored_state(world, restored, export.view.your_seat);
        if let Some(mut log) = world.get_resource_mut::<crate::game::GameLog>() {
            log.push(log_prefix);
            if let Some(note) = bug_note {
                log.push(note);
            }
            log.push(format!(
                "Restored from {source_label} — playable from this state"
            ));
            if dropped_triggers > 0 {
                log.push(format!(
                    "  warning: {dropped_triggers} trigger(s) on the original stack were dropped"
                ));
            }
        }
        Ok(())
    } else {
        // Legacy view-only export: read-only inspection mode.
        if let Some(mut cv) = world.get_resource_mut::<crate::net_plugin::CurrentView>() {
            cv.0 = Some(export.view.clone());
        }
        if let Some(mut seat) = world.get_resource_mut::<crate::net_plugin::OurSeat>() {
            seat.0 = export.view.your_seat;
        }
        if let Some(mut log) = world.get_resource_mut::<crate::game::GameLog>() {
            log.push(log_prefix);
            if let Some(note) = bug_note {
                log.push(note);
            }
            log.push("View-only inspection (no full snapshot in this file)");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    /// A debug state that doesn't load goes back to the menu, which says so.
    /// It used to deal a game against a bot.
    #[test]
    fn a_debug_state_that_does_not_load_says_so() {
        let dir = std::env::temp_dir().join(format!("crab-debug-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let damaged = dir.join("state-t3-main-1.json");
        std::fs::write(&damaged, "{\"message\": \"cut sh").unwrap();
        for (path, why) in [(damaged, "it is damaged"), (dir.join("gone.json"), "there's no such file")] {
            let mut world = World::new();
            world.init_resource::<MenuFields>();
            world.init_resource::<MenuStatus>();
            world.init_resource::<NextState<AppState>>();
            world.insert_resource(PendingNetMode(Some((
                NetMode::LoadDebugState { path: path.clone() },
                MatchFormat::default(),
            ))));
            start_net_session_from_menu(&mut world);
            assert!(!world.contains_resource::<NetOutbox>(), "no game was started");
            assert!(matches!(world.resource::<NextState<AppState>>(), NextState::Pending(AppState::Menu)));
            let said = &world.resource::<MenuStatus>().0;
            assert!(said.contains(why) && said.contains(path.file_name().unwrap().to_str().unwrap()), "{said}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn opponent_packs_arg_parses_and_clamps() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Absent: a standard six-pack sealed pool.
        assert_eq!(
            opponent_pack_count_from(args(&["--play", "sealed"]).into_iter()),
            crabomination::selfplay::SEALED_PACKS,
        );
        assert_eq!(
            opponent_pack_count_from(args(&["--play", "sealed", "--opponent-packs", "12"]).into_iter()),
            12,
        );
        // Garbage and out-of-range values must not take the mode down.
        assert_eq!(
            opponent_pack_count_from(args(&["--opponent-packs", "banana"]).into_iter()),
            crabomination::selfplay::SEALED_PACKS,
        );
        assert_eq!(opponent_pack_count_from(args(&["--opponent-packs", "0"]).into_iter()), 1);
        assert_eq!(
            opponent_pack_count_from(args(&["--opponent-packs", "9999"]).into_iter()),
            MAX_OPPONENT_PACKS,
        );
        // A trailing flag with no value is ignored rather than panicking.
        assert_eq!(
            opponent_pack_count_from(args(&["--opponent-packs"]).into_iter()),
            crabomination::selfplay::SEALED_PACKS,
        );
    }

    /// The search-worker count is a *latency* knob on a shared box: it has
    /// to leave Bevy's pools room on a big machine and must never ask for
    /// zero threads on a small one (`MctsConfig::search_threads` is a
    /// count, and 0 would mean "no rollouts at all" to `parallel_spend`).
    #[test]
    fn bot_search_threads_leaves_the_box_room_and_never_returns_zero() {
        let n = bot_search_threads();
        assert!((1..=4).contains(&n), "search workers out of range: {n}");
        let cores = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(1);
        assert!(n <= cores.max(1), "asked for {n} workers on {cores} cores");
    }

    #[test]
    fn opponent_colors_arg_takes_a_college_or_its_letters() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let colors = |v: &[&str]| opponent_colors_from(args(v).into_iter());
        // Absent: no restriction, the builder picks its own colours.
        assert!(colors(&["--play", "sealed"]).unwrap().is_empty());

        let lorehold: ColorSet = [MtgColor::Red, MtgColor::White].iter().collect();
        for spec in ["lorehold", "Lorehold", " LOREHOLD ", "rw", "WR", "r/w", "r,w"] {
            assert_eq!(
                colors(&["--play", "sealed", "--opponent-colors", spec]).unwrap(),
                lorehold,
                "--opponent-colors {spec}",
            );
        }
        assert_eq!(colors(&["--opponent-colors", "wubr"]).unwrap().len(), 4);

        // Every rejection below would otherwise deal the player an opponent
        // in colours they did not ask for — the one outcome the flag exists
        // to rule out. A typo, a colour the game doesn't have, ...
        assert!(colors(&["--opponent-colors", "banana"]).is_err());
        assert!(colors(&["--opponent-colors", "rx"]).is_err());
        // ... a single colour (the builder has no mono-colour shape), ...
        assert!(colors(&["--opponent-colors", "r"]).is_err());
        assert!(colors(&["--opponent-colors", ""]).is_err());
        // ... and a flag whose value is missing or is the next flag. The
        // `--` test is what stops `--opponent-colors --bug` reading as
        // {Black, Blue, Green}: strip its dashes and it is a colour spec.
        assert!(colors(&["--opponent-colors"]).is_err());
        assert!(colors(&["--opponent-colors", "--play", "sealed"]).is_err());
        assert!(colors(&["--opponent-colors", "--bug"]).is_err());
    }
    use super::*;
    use crate::systems::game_over::ActiveMatchFormat;

    /// Regression: on the lobby path the net session is already installed
    /// (`NetOutbox` present), so `start_net_session_from_menu` skips re-spawning
    /// — but it must STILL insert `ActiveMatchFormat`, which the in-game
    /// game-over systems read as a required resource every frame. Skipping it
    /// used to crash the instant a lobby match started (e.g. on "Add Bot").
    #[test]
    fn lobby_path_still_inserts_active_match_format() {
        let mut world = World::new();
        // Simulate the lobby flow: a live connection is already installed.
        let (tx, _rx) = std::sync::mpsc::channel();
        world.insert_resource(NetOutbox::new(tx));

        start_net_session_from_menu(&mut world);

        assert!(
            world.contains_resource::<ActiveMatchFormat>(),
            "ActiveMatchFormat must be present on the lobby path or the \
             game-over systems panic on the first in-game frame",
        );
        assert!(
            world.contains_resource::<crate::systems::game_over::ActiveMatchKind>(),
        );
        // The live session must be left untouched (not clobbered by a respawn).
        assert!(world.contains_resource::<NetOutbox>());
    }

    /// Sealed reads the env override when set, and otherwise resolves a
    /// path inside the repo.
    ///
    /// The relative-path case is the one that bit in practice:
    /// `cargo run -p crabomination_client` leaves the child's working
    /// directory wherever the shell was, so running from inside the
    /// crate made `decks/foo.txt` resolve to
    /// `crabomination_client/decks/foo.txt` — nonexistent — and the mode
    /// quietly played a generated deck instead of the requested one.
    #[test]
    fn sealed_deck_path_follows_the_env_override() {
        // SAFETY: single-threaded within this test, and the value is
        // restored before returning.
        let prev = std::env::var("CRAB_SEALED_DECK").ok();
        unsafe { std::env::set_var("CRAB_SEALED_DECK", "/tmp/crab-sealed-test.txt") };
        assert_eq!(sealed_deck_path(), std::path::PathBuf::from("/tmp/crab-sealed-test.txt"));

        // A relative path that exists under the repo root resolves
        // there, whatever the working directory is.
        unsafe { std::env::set_var("CRAB_SEALED_DECK", "decks/sealed.txt") };
        let rooted = sealed_deck_path();
        assert!(
            rooted.is_absolute() && rooted.exists(),
            "a repo-relative deck must resolve against the repo root, got {}",
            rooted.display()
        );

        // A path that exists nowhere is returned as given, so the error
        // message names what the user actually typed.
        unsafe { std::env::set_var("CRAB_SEALED_DECK", "decks/no-such-deck-xyz.txt") };
        assert_eq!(
            sealed_deck_path(),
            std::path::PathBuf::from("decks/no-such-deck-xyz.txt")
        );

        unsafe { std::env::remove_var("CRAB_SEALED_DECK") };
        let fallback = sealed_deck_path();
        assert!(
            fallback.ends_with("decks/sealed.txt"),
            "default sealed path should live in the repo, got {}",
            fallback.display()
        );
        if let Some(v) = prev {
            unsafe { std::env::set_var("CRAB_SEALED_DECK", v) }
        }
    }

    /// Best of three keeps both decks for the next game and forgets the match
    /// when another is started; and the player isn't always on the play.
    #[test]
    fn a_match_is_played_with_the_same_decks() {
        let mut world = World::new();
        world.insert_resource(MenuFields { best_of_three: true, ..default() });
        world.init_resource::<PendingNetMode>();
        let mut start = |mode| {
            world.remove_resource::<NetOutbox>();
            world.resource_mut::<PendingNetMode>().0 = Some((mode, MatchFormat::Cube));
            start_net_session_from_menu(&mut world);
            let series = world.resource::<Series>();
            let mut deck: Vec<_> = series.yours().main.iter().map(|card| card.name).collect();
            deck.sort_unstable();
            (deck, series.coming())
        };
        let (deck, game) = start(NetMode::LocalBot);
        assert_eq!((deck.is_empty(), game.as_str()), (false, "Game 1 · Best of three"));
        assert_eq!(start(NetMode::NextGame), (deck.clone(), game), "the first never ended");
        assert_ne!(start(NetMode::LocalBot).0, deck, "another match");
        world.resource_mut::<MenuFields>().best_of_three = false;
        world.remove_resource::<NetOutbox>();
        world.resource_mut::<PendingNetMode>().0 = Some((NetMode::LocalBot, MatchFormat::Cube));
        start_net_session_from_menu(&mut world);
        assert!(!world.contains_resource::<Series>());
    }

    /// The random sealed opponent is a real, legal-sized limited deck —
    /// this is what the menu's Sealed branch hands the bot seat.
    #[test]
    fn random_sealed_opponent_builds_a_playable_deck() {
        let (deck, label) = crabomination::selfplay::random_sealed_opponent(12_345);
        assert_eq!(deck.len(), 40, "sealed builds are 40 cards");
        assert!(label.starts_with("Sealed #"), "opponent label: {label}");
        // A different seed gives a different build, or "random sealed
        // opponent" is a fixed matchup wearing a seed.
        let (other, _) = crabomination::selfplay::random_sealed_opponent(999);
        let names = |d: &[crabomination::cube::CardFactory]| {
            d.iter().map(|f| f().name).collect::<Vec<_>>()
        };
        assert_ne!(names(&deck), names(&other));
    }

    /// The join field takes an invite, or a server's address; a lobby code
    /// alone names no server, and says so.
    #[test]
    fn the_join_field_takes_an_invite_or_an_address() {
        let invite = invite::invite("192.168.1.20:7777", "K7QF2");
        let on_server = Arrival::Join("K7QF2".into());
        assert_eq!(join_target(&invite), Ok(("192.168.1.20:7777".into(), on_server.clone())));
        // As it is read out and typed: every character gets into the field.
        let typed = invite.to_lowercase().replace('-', " ");
        assert!(typed.chars().all(accepts_in_address));
        assert_eq!(join_target(&typed), Ok(("192.168.1.20:7777".into(), on_server)));
        assert_eq!(join_target("play.example.com:7777"), Ok(("play.example.com:7777".into(), Arrival::Browse)));
        assert!(join_target("K7QF2").unwrap_err().contains("whole invite"));
        assert!(join_target("  ").is_err());
        let named = invite::invite("[2001:db8::1]:7777", "K7QF2");
        assert!(named.chars().all(accepts_in_address), "{named}");
    }
}
