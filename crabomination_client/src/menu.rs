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

use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use crate::series::Series;
use crabomination::cube::{CardFactory, build_cube_state};
use crabomination::sos_mode::build_sos_state;
use crabomination::demo::{build_commander_state, build_demo_state};
use crabomination::game::GameState;
// Aliased: `bevy::prelude::Color` is the other `Color` in this file.
use crabomination::mana::{Color as MtgColor, ColorSet};
use crabomination::sos_mode::College;
use crabomination::invite::{self, JoinTarget};
use crabomination::net::LobbyFormat;
use crabomination::server::{
    Bot, ClientChannel, HeuristicBot, SeatOccupant, run_match_full, seat_pair,
    SnapshotSink, SnapshotSinkState,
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
    /// 8-seat booster draft against 7 bots. Owned by
    /// `crate::systems::draft::DraftPlugin`; cards are drawn from
    /// either the cube pool or the Secrets of Strixhaven pool
    /// depending on `PendingDraftFormat`. On completion the resulting
    /// `DraftedDecks` resource is consumed by `start_net_session` so
    /// the post-draft match plays out via the normal InGame path.
    Drafting,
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
}

/// Set by the menu when the player picks "Draft"; read by the draft
/// plugin to choose which card pool the booster packs sample from.
/// Defaults to `Cube` so older save/restore paths still work.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingDraftFormat(pub MatchFormat);

impl Default for PendingDraftFormat {
    fn default() -> Self {
        Self(MatchFormat::Cube)
    }
}

/// Decks produced by `AppState::Drafting`'s opponent-select step. When
/// present at the `OnEnter(AppState::InGame)` boundary,
/// `start_net_session_from_menu` builds a 2-player match from these
/// decks via `crabomination::draft::build_draft_match_state` instead
/// of rolling a fresh random match. The resource is taken (drained) on
/// consumption, so the next match from the menu is the format's own; a
/// rematch puts it back ([`MatchStart`]).
#[derive(Resource, Clone, Debug)]
pub struct DraftedDecks {
    pub player_deck: Vec<crabomination::cube::CardFactory>,
    /// The cards the player drafted and left out of it.
    pub player_side: Vec<crabomination::cube::CardFactory>,
    pub opponent_deck: Vec<crabomination::cube::CardFactory>,
    pub opponent_label: String,
    /// CR 905.2b — the two seats' draft notes, carried into the match.
    pub notes: [crabomination::draft::DraftNotes; 2],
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
    /// In-process server, HeuristicBot opponent.
    LocalBot,
    /// In-process server with two HeuristicBots; the local UI is a spectator.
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
    /// No match: a finished game shown again (`crate::replay`).
    Replay,
    /// A replay's game played on from a moment of it (`replay::PlayOn`).
    PlayOn,
    /// Menu → Puzzles: a local match from benchmark item `index`'s position
    /// (`server::blunder::items`), judged by `systems::puzzles`.
    Puzzle { index: usize },
    /// Menu → Learn to Play: the guided first game (`crate::lesson`).
    Lesson,
    /// Re-claim a seat in a still-running match after a crash/restart,
    /// using the resume token persisted under
    /// `net_plugin::RESUME_STORAGE_KEY`. No session is spawned here —
    /// `maybe_reconnect` drives the connection.
    Rejoin { addr: String, token: String },
}

/// Which deck pool the match draws from. Modern uses the BRG / Goryo's
/// demo decks (`demo::build_demo_state`). Cube rolls a fresh random
/// 2-color deck per seat from the curated cube pools (`cube::build_cube_state`).
/// SoS rolls a random Strixhaven college per seat and builds a 60-card
/// deck from that college's ✅-only Secrets of Strixhaven cards
/// (`sos_mode::build_sos_state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MatchFormat {
    #[default]
    Modern,
    Cube,
    Sos,
    /// Sealed: your hand-built 40 from `decks/sealed.txt` against a
    /// randomly generated sealed deck — the same pool generator and
    /// (repaired) builder the recommender races its candidates against,
    /// so a deck that tests well here is being tested against the same
    /// field the tool reports on.
    Sealed,
    /// Commander pod: 100-card singleton, 40 life, commanders seated in
    /// the command zone before the opening-hand draw. The menu's local
    /// matches seat a 2-4 player pod (`commander_pod_state`) with the
    /// human's imported deck or a stock one; a restart / spectate / hosted
    /// game is the stock 4-player `demo::build_commander_state`.
    Commander,
}

impl MatchFormat {
    /// Sealed and Cube: the 40-card formats the FRA fixes bundle was
    /// measured in under the client's pilot (see [`local_bot`]).
    pub(crate) fn is_limited(self) -> bool {
        matches!(self, MatchFormat::Sealed | MatchFormat::Cube)
    }

    fn build_state(self) -> GameState {
        match self {
            MatchFormat::Modern => build_demo_state(),
            MatchFormat::Cube => build_cube_state(),
            MatchFormat::Sos => build_sos_state(),
            MatchFormat::Sealed => build_sealed_state(),
            MatchFormat::Commander => build_commander_state(),
        }
    }

    fn of_lobby(format: crabomination::net::LobbyFormat) -> Self {
        use crabomination::net::LobbyFormat;
        match format {
            LobbyFormat::Modern => MatchFormat::Modern,
            LobbyFormat::Cube => MatchFormat::Cube,
            LobbyFormat::Sos => MatchFormat::Sos,
            LobbyFormat::Commander => MatchFormat::Commander,
        }
    }

    /// Parse a `--play <format>` CLI argument. Case-insensitive; returns
    /// `None` for an unrecognised name so the launch falls through to the menu.
    pub fn from_cli(s: &str) -> Option<MatchFormat> {
        match s.to_ascii_lowercase().as_str() {
            "modern" => Some(MatchFormat::Modern),
            "cube" => Some(MatchFormat::Cube),
            "sos" => Some(MatchFormat::Sos),
            "sealed" => Some(MatchFormat::Sealed),
            "commander" | "edh" => Some(MatchFormat::Commander),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MatchFormat::Modern => "Modern",
            MatchFormat::Cube => "Cube",
            MatchFormat::Sos => "SoS",
            MatchFormat::Sealed => "Sealed",
            MatchFormat::Commander => "Commander",
        }
    }

    /// In the order the menu lists them.
    pub(crate) const ALL: [MatchFormat; 5] = [
        MatchFormat::Modern,
        MatchFormat::Commander,
        MatchFormat::Cube,
        MatchFormat::Sos,
        MatchFormat::Sealed,
    ];

    /// The name in full.
    pub(crate) fn title(self) -> &'static str {
        match self {
            MatchFormat::Sos => "Secrets of Strixhaven",
            _ => self.label(),
        }
    }

    /// What tells it from the others, in a few words.
    fn tagline(self) -> &'static str {
        match self {
            MatchFormat::Modern => "Two tuned combo decks",
            MatchFormat::Commander => "2 to 4 players, 40 life",
            MatchFormat::Cube => "Powerful cards, or a draft",
            MatchFormat::Sos => "College decks, or a draft",
            MatchFormat::Sealed => "Forty from six packs",
        }
    }

    /// What pressing Play gets you.
    fn about(self) -> &'static str {
        match self {
            MatchFormat::Modern => {
                "You play a Black-Red-Green combo deck. The bot plays Goryo's Vengeance."
            }
            MatchFormat::Commander => {
                "Each player leads a 100-card deck with a commander of their own. Pick a deck for every seat, \
                 or leave it to chance."
            }
            MatchFormat::Cube => {
                "Both of you get a random two-color deck from a cube of powerful cards. You can also draft \
                 yours first, against seven bots."
            }
            MatchFormat::Sos => {
                "Both of you get a random deck from one of Strixhaven's five colleges. You can also draft yours \
                 first, against seven bots."
            }
            MatchFormat::Sealed => {
                "Open a pool of six packs and build 40 cards from it. Play plays the deck in decks/sealed.txt, \
                 or one made for you if it isn't there. The bot builds one from its own packs."
            }
        }
    }

    /// Draft a deck for it first, instead of being dealt one.
    fn has_draft(self) -> bool {
        matches!(self, MatchFormat::Cube | MatchFormat::Sos)
    }

    /// The format to play online: this one, unless a server can't deal it.
    /// Sealed is the deck file on this machine, which no server sees.
    pub(crate) fn online(self) -> MatchFormat {
        match self {
            MatchFormat::Sealed => MatchFormat::Modern,
            other => other,
        }
    }

    /// The gamemode to ask a server for.
    pub(crate) fn to_lobby_format(self) -> LobbyFormat {
        match self.online() {
            MatchFormat::Cube => LobbyFormat::Cube,
            MatchFormat::Sos => LobbyFormat::Sos,
            MatchFormat::Commander => LobbyFormat::Commander,
            MatchFormat::Modern | MatchFormat::Sealed => LobbyFormat::Modern,
        }
    }
}

impl From<LobbyFormat> for MatchFormat {
    fn from(format: LobbyFormat) -> Self {
        match format {
            LobbyFormat::Modern => MatchFormat::Modern,
            LobbyFormat::Cube => MatchFormat::Cube,
            LobbyFormat::Sos => MatchFormat::Sos,
            LobbyFormat::Commander => MatchFormat::Commander,
        }
    }
}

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
/// no workspace above it.
fn repo_root() -> Option<std::path::PathBuf> {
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

#[derive(Resource)]
pub(crate) struct MenuFields {
    pub(crate) player_name: String,
    host_port: String,
    join_addr: String,
    /// Path to a plain-text decklist (Arena / MTGO format) for the
    /// "Open File" button; a Commander lobby submits this list too.
    pub(crate) deck_path: String,
    pub(crate) format: MatchFormat,
    /// Play a two-player game against a bot as a match ([`Series`]).
    pub(crate) best_of_three: bool,
    /// Commander only: seats in the local pod, human included (2-4).
    pub(crate) pod_size: usize,
    /// Commander only: each seat's stock deck (the deck picker's choices).
    pub(crate) pod_decks: PodDecks,
}

/// The Commander pod sizes the menu offers, human seat included.
const POD_SIZES: [usize; 3] = [2, 3, 4];

/// One seat's deck in a local Commander pod: a stock deck
/// ([`crabomination::pod::target_decks`]), one of your saved Commander lists
/// ([`crate::saved_decks`]), or one dealt at random.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(crate) enum DeckChoice {
    #[default]
    Random,
    Stock(usize),
    Saved(crate::saved_decks::DeckName),
}

impl DeckChoice {
    /// The deck's name, or "Random".
    pub(crate) fn label(&self) -> &str {
        match self {
            DeckChoice::Random => "Random",
            DeckChoice::Stock(i) => crate::deck_picker::deck_index().get(*i).map_or("?", |d| d.name),
            DeckChoice::Saved(name) => name,
        }
    }
}

/// A seat's deck once dealt: a stock deck, or one of yours.
#[derive(Clone, Debug)]
pub(crate) struct DealtDeck {
    pub(crate) name: String,
    pub(crate) commanders: Vec<crabomination::cube::CardFactory>,
    pub(crate) main: Vec<crabomination::cube::CardFactory>,
    /// A stock deck's power tier (`pod::power`, `UNRATED` when the table
    /// predates it) to deal Random bots near; `None` for one of yours, which
    /// has no measured power.
    pub(crate) tier: Option<u8>,
}

impl DealtDeck {
    fn stock(d: &crabomination::pod::PodDeck) -> Self {
        use crabomination::pod::power;
        DealtDeck {
            name: d.name.to_string(),
            commanders: d.commanders.to_vec(),
            main: d.main.to_vec(),
            tier: Some(power::tier(d.name).unwrap_or(power::UNRATED)),
        }
    }

    /// Your saved deck `name`, when it is still there and still a legal
    /// Commander list.
    fn saved(name: &str) -> Option<Self> {
        let deck = crate::saved_decks::find(name)?;
        let (commanders, main) = deck.commander_seat()?;
        Some(DealtDeck { name: deck.name, commanders, main, tier: None })
    }

    fn seat(&self) -> crabomination::pod::SeatDeck<'_> {
        crabomination::pod::SeatDeck { commanders: &self.commanders, main: &self.main }
    }
}

/// The decks of a local Commander pod: the human's (for "Play vs Bot"; an
/// imported list takes its place) and each bot seat's, bot 1 first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PodDecks {
    pub(crate) you: DeckChoice,
    pub(crate) bots: [DeckChoice; 3],
}

impl Default for PodDecks {
    /// A random middle-tier deck for the human and a random deck per bot
    /// (dealt near its power). The human's default used to be Sigarda —
    /// the first stock deck, and tier 1 under bot play — every launch.
    fn default() -> Self {
        Self { you: middle_tier_deck(&mut rand::rng()), bots: Default::default() }
    }
}

/// A stock deck drawn at random from the middle power tier
/// ([`crabomination::pod::power::MIDDLE`]); the first stock deck if the
/// table rates none there.
fn middle_tier_deck(rng: &mut impl rand::Rng) -> DeckChoice {
    use crabomination::pod::power;
    use rand::seq::IndexedRandom;
    let middle: Vec<usize> = crabomination::pod::target_decks()
        .iter()
        .enumerate()
        .filter(|(_, d)| power::tier(d.name) == Some(power::MIDDLE))
        .map(|(i, _)| i)
        .collect();
    DeckChoice::Stock(middle.choose(rng).copied().unwrap_or(0))
}

impl PodDecks {
    /// Seat `i`'s choice: 0 is the human, 1.. the bots.
    pub(crate) fn seat(&self, i: usize) -> DeckChoice {
        if i == 0 { self.you.clone() } else { self.bots[(i - 1).min(2)].clone() }
    }

    pub(crate) fn set_seat(&mut self, i: usize, choice: DeckChoice) {
        if i == 0 {
            self.you = choice;
        } else if let Some(b) = self.bots.get_mut(i - 1) {
            *b = choice;
        }
    }
}

/// Resolve seat choices against the stock field: a fixed pick as chosen,
/// and each Random seat a deck no other seat plays while the field has one
/// to spare — drawn off `seed`. With an `anchor` tier (your deck's power,
/// `pod::power`), a Random seat is dealt a deck within one tier of it while
/// there is one, then within two, and so on; without one (an imported list
/// has no measured power) from the whole field. A saved deck is read off
/// disk now; one deleted since, or no longer a legal Commander list, is
/// dealt as Random.
fn resolve_pod_decks(choices: &[DeckChoice], seed: u64, anchor: Option<u8>) -> Vec<DealtDeck> {
    use crabomination::pod::power;
    use rand::SeedableRng;
    use rand::seq::SliceRandom;
    let field = crabomination::pod::target_decks();
    let fixed = |c: &DeckChoice| match c {
        DeckChoice::Stock(i) if *i < field.len() => Some(*i),
        _ => None,
    };
    let taken: Vec<usize> = choices.iter().filter_map(fixed).collect();
    let mut spare: Vec<usize> = (0..field.len()).filter(|i| !taken.contains(i)).collect();
    spare.shuffle(&mut rand::rngs::StdRng::seed_from_u64(seed));
    if let Some(anchor) = anchor {
        // A stable sort keeps the shuffle inside each band.
        let band = |i: &usize| {
            let t = power::tier(field[*i].name).unwrap_or(power::UNRATED);
            t.abs_diff(anchor).saturating_sub(1)
        };
        spare.sort_by_key(band);
    }
    let mut spare = spare.into_iter().cycle();
    choices
        .iter()
        .map(|c| {
            let saved = match c {
                DeckChoice::Saved(name) => DealtDeck::saved(name),
                _ => None,
            };
            saved.unwrap_or_else(|| DealtDeck::stock(&field[fixed(c).or_else(|| spare.next()).unwrap_or(0)]))
        })
        .collect()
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
            // Default to the same port the standalone `crabomination_server`
            // binary uses, so a remote client can run the standalone server
            // on the same port and these defaults work out-of-the-box.
            host_port: DEFAULT_HOST_PORT.to_string(),
            join_addr,
            deck_path,
            format: MatchFormat::default(),
            best_of_three: saved.best_of_three,
            pod_size: 4,
            pod_decks: PodDecks::default(),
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
/// port the native default names can never connect from here.
#[cfg(target_arch = "wasm32")]
fn default_join_addr() -> String {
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
#[derive(Resource, Clone)]
pub struct ImportedDeck {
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
        .unwrap_or((NetMode::LocalBot, MatchFormat::Modern));
    // A lobby's match is of the lobby's format; nothing in the menu chose it,
    // and it was filed as Modern.
    let format = world
        .get_resource::<crate::net_plugin::LobbyState>()
        .filter(|_| already_connected)
        .and_then(|lobby| Some(MatchFormat::of_lobby(lobby.joined.as_ref()?.0.format)))
        .unwrap_or(format);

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
    // A match is started again from its first game.
    if !matches!(mode, NetMode::NextGame) {
        world.remove_resource::<Series>();
        let start = MatchStart {
            mode: mode.clone(),
            format,
            imported: world.get_resource::<ImportedDeck>().cloned(),
            drafted: world.get_resource::<DraftedDecks>().cloned(),
        };
        world.insert_resource(start);
    }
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
            Some(state) => spawn_bot_match(world, format, state),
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
            let items = crabomination::server::blunder::items();
            let Some(item) = items.get(index) else { return spawn_inprocess_bot(world, format) };
            let (run, mut state) = crate::systems::puzzles::ActivePuzzle::new(item);
            // The benchmark builds its positions with the engine's "P0" /
            // "P1", which the HUD and log printed as the seats' names.
            name_seats(&mut state, &menu_player_name(world), "Bot");
            world.insert_resource(crate::systems::puzzles::PuzzleRun { active: Some(run) });
            spawn_restored_state(world, state, 0);
        }
        NetMode::Lesson => {
            let state = crate::lesson::table::deal(&menu_player_name(world));
            world.insert_resource(crate::lesson::Lesson::begin());
            spawn_against(world, state, 0, || Box::new(crate::lesson::table::PracticeBot::at_a_pace()));
        }
        NetMode::LoadDebugState { path } => match spawn_loaded_debug_state(world, &path) {
            Ok(()) => eprintln!("net: loaded debug state from {}", path.display()),
            Err(e) => {
                eprintln!("net: load {} failed ({e}); falling back to local bot",
                    path.display());
                spawn_inprocess_bot(world, format);
            }
        },
        // No session to spawn — arm the reconnect loop with the persisted
        // token and let `maybe_reconnect` claim the seat.
        NetMode::Rejoin { addr, token } => {
            let player = sanitize_name(&world.resource::<MenuFields>().player_name);
            world.resource_mut::<Hosting>().host_again(&addr, &player);
            let mut resume = world.resource_mut::<crate::net_plugin::ResumeInfo>();
            resume.server_addr = Some(addr);
            resume.token = Some(token);
            resume.down = Some(Default::default());
            eprintln!("net: rejoining previous match…");
        }
    }
}

/// Stamp display names onto a freshly built local match state so the HUD
/// and log read "Alice" / "Bot" instead of the engine's "P0" / "P1"
/// placeholders. Seat 0 gets `seat0`; other seats get `other` (numbered
/// when there are several, e.g. Commander's three bots).
pub(crate) fn name_seats(state: &mut GameState, seat0: &str, other: &str) {
    let many_others = state.players.len() > 2;
    for (i, p) in state.players.iter_mut().enumerate() {
        p.name = if i == 0 {
            seat0.to_string()
        } else if many_others {
            format!("{other} {i}")
        } else {
            other.to_string()
        };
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
    // Build the state first so we can size the occupant list to its
    // seat count. Two-player formats (Modern / Cube / SoS) end up with
    // [Human, Bot]; four-player formats (Commander) get
    // [Human, Bot, Bot, Bot]. Pre-fix this was hardcoded to two and
    // panicked when a Commander match brought 4 seats.
    //
    // Audit override: if the menu wrote a card name into `AuditTarget`
    // before entering InGame, build a tailored two-seat audit state
    // around that card instead of the chosen format.
    //
    // Draft override: if the user just finished an 8-seat draft, the
    // draft plugin will have written a `DraftedDecks` resource. Take
    // and consume it so a follow-up rematch falls back to the format's
    // random path. Drafted decks beat the audit + format paths.
    let audit_card: Option<String> = world
        .get_resource::<crate::audit::AuditTarget>()
        .and_then(|t| t.0.clone());
    let drafted: Option<DraftedDecks> = world
        .get_resource_mut::<DraftedDecks>()
        .map(|r| (*r).clone());
    if drafted.is_some() {
        world.remove_resource::<DraftedDecks>();
    }
    let human_name = menu_player_name(world);
    let imported: Option<ImportedDeck> = world.remove_resource::<ImportedDeck>();
    let (pod_size, pod_decks) = world
        .get_resource::<MenuFields>()
        .map_or((4, PodDecks::default()), |f| (f.pod_size, f.pod_decks.clone()));
    // An imported deck outranks a draft and an audit, which outrank the
    // format's stock decks.
    let audited = imported.is_none() && drafted.is_none() && audit_card.is_some();
    let side = match (&imported, &drafted) {
        (Some(deck), _) => deck.side.as_slice(),
        (None, Some(decks)) => &decks.player_side,
        _ => &[],
    };
    let side: Vec<_> = side.iter().map(|make| crabomination::cube::card_arc(*make)).collect();
    let mut state = if imported.is_some() || (drafted.is_none() && audit_card.is_none()) {
        build_local_match_state(format, imported, pod_size, pod_decks, &human_name)
    } else if let Some(decks) = drafted {
        let mut state = crabomination::draft::build_draft_match_state(
            decks.player_deck,
            decks.opponent_deck,
            human_name,
            decks.opponent_label,
        );
        for (seat, notes) in decks.notes.into_iter().enumerate() {
            state.players[seat].draft_notes = notes;
        }
        state
    } else {
        let name = audit_card.as_deref().unwrap_or_default();
        let mut state = crate::audit::build_audit_state(name).unwrap_or_else(|| {
            eprintln!("audit: unknown card '{name}', falling back to {:?}", format);
            format.build_state()
        });
        name_seats(&mut state, &human_name, "Bot");
        state
    };
    // A card on test is the player's to play first.
    if !audited {
        state.roll_for_first_turn();
        if state.players.len() == 2 && world.get_resource::<MenuFields>().is_some_and(|f| f.best_of_three) {
            world.insert_resource(Series::new(format, &state, side.clone()));
        }
        crabomination::series::seat_sideboard(&mut state, 0, &side, crate::series::is_constructed(format));
    }
    spawn_bot_match(world, format, state);
}

/// Seat the player and the bots at `state`, and start it.
fn spawn_bot_match(world: &mut World, format: MatchFormat, state: GameState) {
    let (server_seat, ClientChannel { tx, rx }) = seat_pair();
    let sink: SnapshotSink = Arc::new(Mutex::new(SnapshotSinkState::default()));
    let sink_for_match = Arc::clone(&sink);
    honest_for(format, &state);
    crate::scryfall::want_match_art(&state);
    let occupants = local_occupants(server_seat, &state, format.is_limited());
    spawn_match_thread(move || {
        run_match_full(state, occupants, vec![], Some(sink_for_match));
    });
    world.insert_resource(NetOutbox::new(tx));
    world.insert_resource(NetInbox(Mutex::new(rx)));
    world.insert_resource(LatestSnapshot(sink));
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

/// The human's seat 0 plus one local bot for every other seat of the state.
/// `limited`: the menu's Sealed or Cube format (see [`local_bot`]).
pub(crate) fn local_occupants(
    human: crabomination::server::SeatChannel,
    state: &GameState,
    limited: bool,
) -> Vec<SeatOccupant> {
    let n_seats = state.players.len();
    let fra = crabomination::fra_mode::is_fra_game(state);
    std::iter::once(SeatOccupant::Human(human))
        .chain((1..n_seats).map(|_| SeatOccupant::Bot(local_bot(n_seats, fra, limited))))
        .collect()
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
    /// Whether the match is a real game, for the player's record: not a
    /// puzzle, a saved board being looked at or a card on test.
    pub fn is_a_game(&self) -> bool {
        matches!(self.mode, NetMode::LocalBot | NetMode::SpectateBots | NetMode::Rejoin { .. })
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

/// The deck a decklist of `format` meets, and its name: a forty of the same
/// kind for a limited one, from packs of its own set if it is of one that has
/// them, and else the stock Modern deck, which was what every list but a
/// Sealed one met.
fn opponent_of(format: MatchFormat, main: &[CardFactory], seed: u64) -> (Vec<CardFactory>, String) {
    use crabomination::fra_mode::SealedSet;
    use rand::SeedableRng;
    use rand::seq::SliceRandom;
    let set = crabomination::deck_helper::DeckHelper::for_cards(main).map(|helper| helper.set);
    let sealed = |set| crabomination::selfplay::random_sealed_opponent_of(set, seed);
    match format {
        MatchFormat::Sealed => sealed(set.unwrap_or_else(SealedSet::current)),
        MatchFormat::Sos => sealed(set.unwrap_or(SealedSet::Sos)),
        MatchFormat::Cube => {
            // Six packs of the cube.
            let mut packs = crabomination::draft::DraftPool::Cube.factories();
            packs.shuffle(&mut rand::rngs::StdRng::seed_from_u64(seed));
            packs.truncate(6 * 15);
            (crabomination::selfplay::draft_deck_build(&packs, seed).deck(), "Bot".into())
        }
        _ => (crabomination::demo::brg_combo_deck().to_vec(), "Bot".into()),
    }
}

/// A human-vs-bots state for `format`: an imported deck (a Commander list
/// seats a 2-4 player pod; any other list meets [`opponent_of`] it), or the
/// format's stock decks.
fn build_local_match_state(
    format: MatchFormat,
    imported: Option<ImportedDeck>,
    pod_size: usize,
    pod_decks: PodDecks,
    human_name: &str,
) -> GameState {
    // Commander seats the human's deck — imported, or the deck picker's
    // choice for "Play vs Bot" — in seat 0 of a 2-4 player pod.
    let commander_deck = match (&imported, format) {
        (Some(deck), _) if !deck.commanders.is_empty() => {
            Some((deck.commanders.clone(), deck.main.clone(), None))
        }
        (None, MatchFormat::Commander) => {
            use rand::RngExt;
            let you = resolve_pod_decks(std::slice::from_ref(&pod_decks.you), rand::rng().random(), None).remove(0);
            Some((you.commanders, you.main, you.tier))
        }
        _ => None,
    };
    if let Some((commanders, main, anchor)) = commander_deck {
        return commander_pod_state(&commanders, &main, pod_size, &pod_decks, anchor, human_name);
    }
    if let Some(deck) = imported {
        use rand::RngExt;
        let (opp_deck, opp_label) = opponent_of(format, &deck.main, rand::rng().random_range(0..100_000));
        return crabomination::draft::build_draft_match_state(
            deck.main,
            opp_deck,
            human_name.to_string(),
            opp_label,
        );
    }
    let mut state = format.build_state();
    name_seats(&mut state, human_name, "Bot");
    state
}

/// A local Commander pod: `commanders` + `main` in the human's seat 0 and
/// `pod_size - 1` bots on the stock decks `decks` chooses for them, named
/// after the deck they play — a Random bot near `anchor`, the human deck's
/// power tier, when it has one. The deal is seeded off the state's own
/// stream, as `build_commander_state` is.
fn commander_pod_state(
    commanders: &[crabomination::cube::CardFactory],
    main: &[crabomination::cube::CardFactory],
    pod_size: usize,
    decks: &PodDecks,
    anchor: Option<u8>,
    human_name: &str,
) -> GameState {
    use rand::RngExt;
    let seed: u64 = rand::rng().random();
    let n_bots = pod_size.clamp(2, 4) - 1;
    let bots = resolve_pod_decks(&decks.bots[..n_bots], seed.rotate_left(32), anchor);
    let seats: Vec<crabomination::pod::SeatDeck<'_>> = std::iter::once(crabomination::pod::SeatDeck { commanders, main })
        .chain(bots.iter().map(DealtDeck::seat))
        .collect();
    let mut state = crabomination::demo::build_commander_pod_seeded(&seats, seed);
    state.players[0].name = human_name.to_string();
    for (i, deck) in bots.iter().enumerate() {
        state.players[i + 1].name = format!("Bot {}: {}", i + 1, deck.name);
    }
    state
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

/// Spectate-only mode: both seats are HeuristicBots, the local UI hooks
/// up a spectator channel that mirrors seat 0's projection. Any actions
/// the local UI submits are silently dropped server-side.
fn spawn_spectate_bots(world: &mut World, format: MatchFormat) {
    let (server_seat, ClientChannel { tx, rx }) = seat_pair();
    let sink: SnapshotSink = Arc::new(Mutex::new(SnapshotSinkState::default()));
    let sink_for_match = Arc::clone(&sink);
    // Size the bot list to the format's seat count — Commander brings
    // 4 seats, the other formats bring 2.
    let mut state = format.build_state();
    for (i, p) in state.players.iter_mut().enumerate() {
        p.name = format!("Bot {}", i + 1);
    }
    state.roll_for_first_turn();
    crate::scryfall::want_match_art(&state);
    let pace = crate::systems::watching::WatchPace::default();
    let occupants = pace.bots(state.players.len());
    world.insert_resource(pace);
    spawn_match_thread(move || {
        run_match_full(state, occupants, vec![server_seat], Some(sink_for_match));
    });
    world.insert_resource(NetOutbox::new(tx));
    world.insert_resource(NetInbox(Mutex::new(rx)));
    world.insert_resource(LatestSnapshot(sink));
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
/// HeuristicBot in every other seat (a restored pod keeps all its seats).
fn spawn_restored_state(world: &mut World, state: GameState, viewer_seat: usize) {
    spawn_against(world, state, viewer_seat, || Box::new(HeuristicBot::new()));
}

/// [`spawn_restored_state`], against bots of the caller's making.
fn spawn_against(world: &mut World, state: GameState, viewer_seat: usize, bot: impl Fn() -> Box<dyn Bot>) {
    crate::scryfall::want_match_art(&state);
    let (server_seat, ClientChannel { tx, rx }) = seat_pair();
    let sink: SnapshotSink = Arc::new(Mutex::new(SnapshotSinkState::default()));
    let sink_for_match = Arc::clone(&sink);
    let mut human = Some(server_seat);
    let occupants: Vec<SeatOccupant> = (0..state.players.len())
        .map(|seat| match human.take_if(|_| seat == viewer_seat) {
            Some(h) => SeatOccupant::Human(h),
            None => SeatOccupant::Bot(bot()),
        })
        .collect();
    spawn_match_thread(move || {
        run_match_full(state, occupants, vec![], Some(sink_for_match));
    });
    world.insert_resource(NetOutbox::new(tx));
    world.insert_resource(NetInbox(Mutex::new(rx)));
    world.insert_resource(LatestSnapshot(sink));
}

/// Load a previously exported debug state file. If the export carries a
/// full `GameSnapshot` (the new format), the snapshot is restored into a
/// real `GameState` and run as an in-process match against a `HeuristicBot`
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

    /// A forty meets a forty of its own kind: a Reality Fracture list met
    /// Strixhaven decks, and a Strixhaven or cube one the Modern combo deck.
    #[test]
    fn a_decklist_meets_a_deck_like_it() {
        use crabomination::deck_helper::DeckHelper;
        use crabomination::fra_mode::SealedSet;
        let pool = |set| crabomination::selfplay::sealed_pool_of(set, 4, 2);
        for (format, main, set) in [
            (MatchFormat::Sealed, pool(SealedSet::Fra), Some(SealedSet::Fra)),
            (MatchFormat::Sos, pool(SealedSet::Sos), Some(SealedSet::Sos)),
            (MatchFormat::Cube, pool(SealedSet::Sos), None),
        ] {
            let (deck, _) = opponent_of(format, &main, 8);
            assert_eq!(deck.len(), 40, "{format:?}");
            assert_eq!(DeckHelper::for_cards(&deck).map(|h| h.set), set, "{format:?}");
        }
        assert_eq!(opponent_of(MatchFormat::Modern, &pool(SealedSet::Sos), 8).0.len(), 60);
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

    /// A fixed pick is dealt as chosen; the Random seats get decks nobody
    /// else at the table plays, the same ones for the same seed.
    #[test]
    fn pod_decks_resolve_fixed_picks_and_distinct_random_ones() {
        let names = |v: Vec<DealtDeck>| v.into_iter().map(|d| d.name).collect::<Vec<_>>();
        let choices = [DeckChoice::Stock(2), DeckChoice::Random, DeckChoice::Random, DeckChoice::Stock(1)];
        let dealt = names(resolve_pod_decks(&choices, 11, None));
        assert_eq!((dealt[0].as_str(), dealt[3].as_str()), ("Hanna (UW)", "Judith (BR)"));
        let mut dedup = dealt.clone();
        dedup.sort_unstable();
        dedup.dedup();
        assert_eq!(dedup.len(), 4, "{dealt:?}");
        assert_eq!(dealt, names(resolve_pod_decks(&choices, 11, None)));
        // The same fixed deck twice is allowed — a mirror is a choice.
        assert_eq!(names(resolve_pod_decks(&[DeckChoice::Stock(2), DeckChoice::Stock(2)], 11, None)), ["Hanna (UW)"; 2]);
        // A saved deck that isn't there any more is dealt as Random.
        let gone = names(resolve_pod_decks(&[DeckChoice::Saved("no such deck, surely".into())], 11, None));
        assert!(crabomination::pod::target_decks().iter().any(|d| d.name == gone[0]), "{gone:?}");
    }

    /// The human's default deck is a middle-tier one, and not always the
    /// same one.
    #[test]
    fn the_default_human_deck_is_a_random_middle_tier_deck() {
        use crabomination::pod::power;
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let field = crabomination::pod::target_decks();
        let picks: Vec<usize> = (0..20)
            .map(|_| match middle_tier_deck(&mut rng) {
                DeckChoice::Stock(i) => i,
                other => panic!("a stock pick, not {other:?}"),
            })
            .collect();
        for &i in &picks {
            assert_eq!(power::tier(field[i].name), Some(power::MIDDLE), "{}", field[i].name);
        }
        assert!(picks.iter().any(|&i| i != picks[0]), "one deck every time: {picks:?}");
    }

    /// With your deck's power as the anchor, every Random bot is dealt a
    /// deck within one tier of it (each band holds far more decks than a
    /// pod has seats), and a fixed pick is still dealt as chosen.
    #[test]
    fn random_pod_decks_are_dealt_near_the_anchor_power() {
        use crabomination::pod::power;
        let tier = |d: &DealtDeck| d.tier.expect("a stock deck");
        let choices = [DeckChoice::Random, DeckChoice::Random, DeckChoice::Stock(2)];
        for anchor in 1..=power::TIERS {
            for seed in 0..20 {
                let dealt = resolve_pod_decks(&choices, seed, Some(anchor));
                assert_eq!(dealt[2].name, "Hanna (UW)");
                for d in &dealt[..2] {
                    assert!(tier(d).abs_diff(anchor) <= 1, "{} is tier {} for anchor {anchor}", d.name, tier(d));
                }
            }
        }
    }

    /// The game-over "New Game" rebuilds through `build_local_match_state`
    /// with the remembered deck: an imported Commander list comes back in
    /// seat 0 of a pod of the chosen size, and every seat gets an occupant.
    /// Before, a rematch dealt the stock pod and seated only two occupants.
    #[test]
    fn rematch_state_redeals_the_imported_commander_deck() {
        let stock = crabomination::pod::target_decks()[4];
        let deck = ImportedDeck { main: stock.main.to_vec(), commanders: stock.commanders.to_vec(), side: Vec::new() };
        let state = build_local_match_state(MatchFormat::Commander, Some(deck), 3, PodDecks::default(), "Ann");
        assert_eq!(state.players.len(), 3);
        assert_eq!(state.players[0].name, "Ann");
        assert_eq!(state.players[0].command.len(), 2, "Krark + Rograkh come back");
        let (seat, _client) = crabomination::server::seat_pair();
        assert_eq!(local_occupants(seat, &state, false).len(), 3);
        // No deck: the stock Commander pod, still sized by the menu option.
        let stock_pod = build_local_match_state(MatchFormat::Commander, None, 2, PodDecks::default(), "Ann");
        assert_eq!(stock_pod.players.len(), 2);
    }

    /// "Play vs Bot" deals the picker's choices: the human's deck in seat 0
    /// and each bot's in its seat, named after it.
    #[test]
    fn play_vs_bot_deals_the_picked_decks() {
        let decks = PodDecks {
            you: DeckChoice::Stock(4),
            bots: [DeckChoice::Stock(1), DeckChoice::Random, DeckChoice::Stock(3)],
        };
        let state = build_local_match_state(MatchFormat::Commander, None, 4, decks, "Ann");
        let commanders: Vec<&str> = state.players[0].command.iter().map(|c| c.definition.name).collect();
        let krark: Vec<&str> = crabomination::pod::target_decks()[4].commanders.iter().map(|f| f().name).collect();
        assert_eq!(commanders, krark);
        assert_eq!(state.players[1].name, "Bot 1: Judith (BR)");
        assert_eq!(state.players[3].name, "Bot 3: Tatyova (GU)");
    }

    /// The human sits in seat 0 with their own commander, the bots are named
    /// after their decks, and the pod size is honoured.
    #[test]
    fn commander_pod_state_seats_the_human_first() {
        let stock = crabomination::pod::target_decks()[4];
        let decks = PodDecks { bots: std::array::from_fn(|_| DeckChoice::Stock(0)), ..PodDecks::default() };
        let state = commander_pod_state(stock.commanders, stock.main, 3, &decks, None, "Ann");
        assert_eq!(state.players.len(), 3);
        assert_eq!(state.players[0].name, "Ann");
        assert_eq!(state.players[0].command.len(), 2, "Krark + Rograkh");
        assert_eq!(state.players[1].name, "Bot 1: Sigarda (GW)");
        assert!(state.players.iter().all(|p| p.life == 40));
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
