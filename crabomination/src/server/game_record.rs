//! A replayable record of a whole match: the starting [`GameState`], the
//! game RNG's position, and every action the match applied, one JSON line
//! each, flushed as it is written (a client closed mid-game still leaves
//! the game up to its last action). [`load`] reads one back and [`replay`]
//! re-applies it, so a reported game can be stepped to any decision and
//! handed to a bot or a test.
//!
//! Off unless a directory is set: `CRAB_GAME_RECORD_DIR` (every match the
//! process runs) or [`record_games_in`] (matches with a human seat; the
//! client calls it at startup). Unset = zero overhead.
//!
//! Unlike [`super::replay`] (the *event* stream, for narrating a game),
//! this is the *input* stream: the events follow from it. It replays
//! exactly because the engine is deterministic given the state and its RNG
//! position, and the RNG is the one field a serialized state leaves out
//! (`GameState::rng` is `serde(skip)`), so every line carries the position
//! it was applied at. A take-back restores the state from before an
//! earlier action, so it is recorded as "back to before line k" and replays
//! by replaying the first k lines. A debug-console edit writes the whole
//! state instead — a lossy checkpoint: a mid-game state does not round-trip
//! through serde exactly (2026-12-14: one resumed at a turn-8 position drifted
//! by 2 life four turns later), so a replay past one may drift.
//!
//! A networked match's record is also what survives a server restart: the
//! lobby server keeps one per running match ([`Journal`]), with who sits where
//! ([`TableRecord`]), and on its next start replays each and seats the match
//! again ([`restore`]). A local match's record does the same for a player who
//! left it ([`pick_up`]).
//!
//! File shape (`<dir>/game-<unix-ts>-<pid>-<seq>.jsonl`):
//! - `{"start": {version, players, human_seats, rng, state}}`, with a
//!   `table` in a journal
//! - `{"action": {seat, rng, action, outcome}}` per `perform_action` call
//!   (`outcome`: `accepted`, `suspended` — a manual-tap stop, which taps
//!   sources — or `rejected`), including concessions
//! - `{"search": {seat, pick, arms: [[action, rollouts, value]]}}` before a
//!   bot's action, when a search on this thread made it: every move it
//!   weighed, with its own estimate of the seat's result (null if unplayed)
//! - `{"concede": {seat, rng}}` for a concession the actor imposes (chess
//!   clock, a seat gone past its grace)
//! - `{"rewind": {to, rng}}` after a take-back to before line `to` (lines
//!   count from 0 after the start line)
//! - `{"checkpoint": {why, rng, state}}` after a debug edit, or a take-back
//!   to a point the record doesn't know
//! - `{"turn": {...}}` a [`Fingerprint`] when a new turn starts, so a replay
//!   that drifts says where
//! - `{"seat": {seat, flags}}` when a bot sits down for a player who dropped
//!   ([`super::stand_in`]), and when they are back: it changes what an action
//!   does
//! - `{"clocks": {left_ms}}` the chess clocks, when one is handed over
//! - `{"restored": {}}` in a journal, where a server picked the match up

use std::cell::RefCell;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::game::{GameAction, GameError, GameEvent, GameState};
use crate::net::{BotKind, LobbyFormat, TableSettings};

use super::Resumed;
use super::stand_in::SeatFlags;

/// Bumped when a line's shape changes incompatibly.
pub const VERSION: u32 = 1;

/// The directory [`record_games_in`] set, and how many files to keep there.
static DIR: Mutex<Option<(PathBuf, usize)>> = Mutex::new(None);

/// Record every match with a human seat this process runs, under `dir`,
/// keeping the newest `keep` records (older ones are deleted as new games
/// start). `CRAB_GAME_RECORD_DIR`, when set, wins and keeps everything.
pub fn record_games_in(dir: PathBuf, keep: usize) {
    *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some((dir, keep.max(1)));
}

/// `(dir, keep, every match)`: the env var records bot-only matches too.
fn record_dir() -> Option<(PathBuf, usize, bool)> {
    #[cfg(test)]
    if let Some(d) = TEST_DIR.with(|t| t.borrow().clone()) {
        return Some((d, usize::MAX, true));
    }
    if let Some(d) = std::env::var_os("CRAB_GAME_RECORD_DIR") {
        return Some((PathBuf::from(d), usize::MAX, true));
    }
    DIR.lock().unwrap_or_else(|e| e.into_inner()).clone().map(|(d, k)| (d, k, false))
}

#[cfg(test)]
thread_local! {
    /// A per-thread directory for tests, so a test's match records without
    /// arming every other test's matches through the process-wide settings.
    static TEST_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Record the matches this thread runs under `dir` (tests).
#[cfg(test)]
pub(crate) fn record_this_thread_in(dir: PathBuf) {
    TEST_DIR.with(|t| *t.borrow_mut() = Some(dir));
}

/// What `perform_action` made of an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Accepted,
    /// `ManualTapRequired`: rejected, but the cost's forced sources were
    /// tapped first — a real state change.
    Suspended,
    Rejected,
}

impl Outcome {
    pub fn of<T>(r: &Result<T, GameError>) -> Self {
        match r {
            Ok(_) => Outcome::Accepted,
            Err(GameError::ManualTapRequired { .. }) => Outcome::Suspended,
            Err(_) => Outcome::Rejected,
        }
    }
}

/// A cheap summary of a position, written at each turn start: a replay
/// whose summary differs has drifted from the recorded game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub turn: u32,
    pub active: usize,
    pub life: Vec<i32>,
    pub hand: Vec<usize>,
    pub library: Vec<usize>,
    pub graveyard: Vec<usize>,
    pub battlefield: usize,
    pub stack: usize,
}

impl Fingerprint {
    pub fn of(state: &GameState) -> Self {
        let per = |f: &dyn Fn(&crate::player::Player) -> usize| state.players.iter().map(f).collect();
        Fingerprint {
            turn: state.turn_number,
            active: state.active_player_idx,
            life: state.players.iter().map(|p| p.life).collect(),
            hand: per(&|p| p.hand.len()),
            library: per(&|p| p.library.len()),
            graveyard: per(&|p| p.graveyard.len()),
            battlefield: state.battlefield.len(),
            stack: state.stack.len(),
        }
    }
}

// ── Writing ─────────────────────────────────────────────────────────────

struct Sink {
    /// Usually one: the record directory's file, the journal, or both.
    files: Vec<BufWriter<File>>,
    turn: u32,
    /// Lines written after the start line.
    written: usize,
    /// Undo point id -> the line its action was written at.
    points: Vec<(u64, usize)>,
}

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

fn active() -> bool {
    SINK.with(|s| s.borrow().is_some())
}

fn write_line(v: &serde_json::Value) {
    SINK.with(|s| {
        if let Some(sink) = s.borrow_mut().as_mut() {
            let line = v.to_string();
            for f in &mut sink.files {
                let _ = writeln!(f, "{line}");
                let _ = f.flush();
            }
            sink.written += 1;
        }
    });
}

/// Who sits where at a networked match: with the replayed state, enough to
/// run it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRecord {
    pub format: LobbyFormat,
    pub settings: TableSettings,
    pub seats: Vec<SeatRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatRecord {
    /// A player, and the token their client claims the seat with
    /// (`ClientMsg::Resume`).
    Human { token: String },
    /// A bot; `runner` is the seat of the player whose client runs it.
    Bot { kind: BotKind, runner: Option<usize> },
}

/// Where a match keeps the record it can be picked up from after a server
/// restart. The file is the match's: [`GameRecord`] writes it, and whoever
/// ran the match deletes it when the match is over.
pub struct Journal {
    path: PathBuf,
    start: JournalStart,
}

enum JournalStart {
    /// A new match: the start line holds this.
    New(TableRecord),
    /// Picked up from the file, whose first `lines` lines after the start
    /// line still stand.
    Continue { lines: usize },
    /// The same, of the match's one record ([`pick_up`]): the record directory
    /// gets no other.
    Record { lines: usize },
}

impl Journal {
    /// For a new match, at `path`.
    pub fn new(path: PathBuf, table: TableRecord) -> Self {
        Self { path, start: JournalStart::New(table) }
    }
}

/// RAII guard for one match's record, armed on the match thread like
/// [`super::replay::MatchReplay`]; dropping it disarms the sink.
pub(crate) struct GameRecord {
    active: bool,
    /// The record directory's file.
    pub(crate) path: Option<PathBuf>,
}

impl GameRecord {
    /// Start recording from `state` (the match's state once seats are set
    /// up: manual-mana humans and bot seat flags change what an action
    /// does), in the record directory if one is set and in `journal`.
    pub(crate) fn begin(state: &GameState, human_seats: &[usize], journal: Option<Journal>) -> Self {
        let in_dir = record_dir().filter(|(_, _, every)| !human_seats.is_empty() || *every);
        if in_dir.is_none() && journal.is_none() {
            return Self { active: false, path: None };
        }
        let start_line = |table: Option<&TableRecord>| start_line(state, human_seats, table);
        let mut files = Vec::new();
        let mut written = 0;
        let mut path = None;
        let has_record = matches!(&journal, Some(Journal { start: JournalStart::Record { .. }, .. }));
        if let Some((dir, keep, _)) = in_dir.filter(|_| !has_record)
            && let Some((file, at)) = start_line(None).and_then(|line| create_in(&dir, keep, &line))
        {
            files.push(file);
            path = Some(at);
        }
        if let Some(Journal { path: at, start }) = journal {
            let file = match start {
                JournalStart::New(table) => start_line(Some(&table)).ok_or_else(|| "state doesn't serialize".into()).and_then(
                    |line| {
                        let mut f = private_file(&at).map_err(|e| e.to_string())?;
                        writeln!(f, "{line}").map_err(|e| e.to_string())?;
                        Ok(f)
                    },
                ),
                JournalStart::Continue { lines } | JournalStart::Record { lines } => {
                    written = lines;
                    keep_lines(&at, 1 + lines).map_err(|e| e.to_string())
                }
            };
            match file {
                Ok(f) => {
                    files.push(BufWriter::new(f));
                    path = path.or(has_record.then_some(at));
                }
                Err(e) => eprintln!("match journal {}: {e}; this match won't survive a server restart", at.display()),
            }
        }
        if files.is_empty() {
            return Self { active: false, path: None };
        }
        for f in &mut files {
            let _ = f.flush();
        }
        SINK.with(|s| {
            *s.borrow_mut() = Some(Sink { files, turn: state.turn_number, written, points: Vec::new() });
        });
        Self { active: true, path }
    }

    /// [`Self::begin`] into `path`, whatever the settings say: a caller that
    /// names its own files (`recommend::record_game`).
    pub(crate) fn begin_at(path: &Path, state: &GameState, human_seats: &[usize]) -> Self {
        let off = Self { active: false, path: None };
        let Some(line) = start_line(state, human_seats, None) else { return off };
        let Ok(file) = File::create(path) else { return off };
        let mut f = BufWriter::new(file);
        if writeln!(f, "{line}").and_then(|()| f.flush()).is_err() {
            return off;
        }
        SINK.with(|s| {
            *s.borrow_mut() =
                Some(Sink { files: vec![f], turn: state.turn_number, written: 0, points: Vec::new() });
        });
        Self { active: true, path: Some(path.to_path_buf()) }
    }
}

/// A record's first line: the state the match starts from and who plays it.
fn start_line(state: &GameState, human_seats: &[usize], table: Option<&TableRecord>) -> Option<String> {
    let mut start = serde_json::json!({
        "version": VERSION,
        "players": state.players.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        "human_seats": human_seats,
        "rng": state.rng.position(),
        "state": serde_json::to_value(state).ok()?,
    });
    if let Some(table) = table {
        start["table"] = serde_json::to_value(table).ok()?;
    }
    Some(serde_json::json!({ "start": start }).to_string())
}

/// A new `game-*.jsonl` in `dir` holding `start_line`, the newest `keep` of
/// them left standing.
fn create_in(dir: &Path, keep: usize, start_line: &str) -> Option<(BufWriter<File>, PathBuf)> {
    std::fs::create_dir_all(dir).ok()?;
    if keep != usize::MAX {
        prune(dir, keep - 1, "game-", ".jsonl");
    }
    let path = dir.join(new_name("game-", ".jsonl"));
    let mut f = BufWriter::new(File::create(&path).ok()?);
    writeln!(f, "{start_line}").ok()?;
    Some((f, path))
}

/// A file name nothing has had: names sort by the time they were given.
pub(super) fn new_name(prefix: &str, suffix: &str) -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}{ts}-{}-{seq}{suffix}", std::process::id())
}

/// Create (or empty) a file only this user can read: a journal holds every
/// hand and the tokens that claim its seats.
pub(super) fn private_file(path: &Path) -> std::io::Result<File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)
}

/// Cut `path` to its first `lines` lines and open it to write after them.
fn keep_lines(path: &Path, lines: usize) -> std::io::Result<File> {
    let mut kept = 0;
    let mut r = BufReader::new(File::open(path)?);
    let mut line = Vec::new();
    for _ in 0..lines {
        line.clear();
        let n = r.read_until(b'\n', &mut line)?;
        if line.last() != Some(&b'\n') {
            return Err(std::io::Error::other("shorter than its replay"));
        }
        kept += n as u64;
    }
    let mut f = std::fs::OpenOptions::new().write(true).open(path)?;
    f.set_len(kept)?;
    f.seek(std::io::SeekFrom::End(0))?;
    Ok(f)
}

impl Drop for GameRecord {
    fn drop(&mut self) {
        if self.active {
            SINK.with(|s| s.borrow_mut().take());
        }
    }
}

/// Keep the newest `keep` of `dir`'s files whose names start and end like
/// this ([`new_name`], so name order is age order).
pub(super) fn prune(dir: &Path, keep: usize, prefix: &str, suffix: &str) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(prefix) && n.ends_with(suffix))
        })
        .collect();
    files.sort();
    let over = files.len().saturating_sub(keep);
    for p in &files[..over] {
        let _ = std::fs::remove_file(p);
    }
}

/// Taken before `perform_action` consumes the action: its JSON and the RNG
/// position it is applied at. `None` (and free) when not recording.
pub(crate) fn before_action(state: &GameState, action: &GameAction) -> Option<(u64, serde_json::Value)> {
    if !active() {
        return None;
    }
    Some((state.rng.position(), serde_json::to_value(action).ok()?))
}

/// Write the action [`before_action`] took, with what it did; and a
/// [`Fingerprint`] if it started a new turn.
pub(crate) fn after_action(state: &GameState, seat: usize, pending: Option<(u64, serde_json::Value)>, outcome: Outcome) {
    let Some((rng, action)) = pending else { return };
    write_line(&serde_json::json!({ "action": { "seat": seat, "rng": rng, "action": action, "outcome": outcome } }));
    note_turn(state);
}

/// A search weighed `arms` for `seat` and settled on `arms[pick]`: each
/// move, its rollouts and their mean. Replays skip the line.
pub(crate) fn searched<'a>(seat: usize, pick: usize, arms: impl Iterator<Item = (&'a GameAction, u32, f64)>) {
    if active() {
        let arms: Vec<_> = arms.map(|(a, n, q)| (a, n, (q * 1e4).round() / 1e4)).collect();
        write_line(&serde_json::json!({ "search": { "seat": seat, "pick": pick, "arms": arms } }));
    }
}

/// A concession the match actor imposes (not a submitted action).
pub(crate) fn concede(state: &GameState, seat: usize, rng_before: u64) {
    if active() {
        write_line(&serde_json::json!({ "concede": { "seat": seat, "rng": rng_before } }));
        note_turn(state);
    }
}

/// An undo point `id` was just kept: the state before the action about to
/// be written.
pub(crate) fn undo_point(id: u64) {
    SINK.with(|s| {
        if let Some(sink) = s.borrow_mut().as_mut() {
            sink.points.push((id, sink.written));
            if sink.points.len() > 512 {
                sink.points.remove(0);
            }
        }
    });
}

/// The match was taken back to undo point `id`.
pub(crate) fn rewound(state: &GameState, id: u64) {
    let to = SINK.with(|s| s.borrow().as_ref().and_then(|sink| sink.points.iter().find(|p| p.0 == id).map(|p| p.1)));
    match to {
        Some(to) => {
            write_line(&serde_json::json!({ "rewind": { "to": to, "rng": state.rng.position() } }));
            SINK.with(|s| {
                if let Some(sink) = s.borrow_mut().as_mut() {
                    sink.turn = state.turn_number;
                }
            });
        }
        None => checkpoint(state, "rewind"),
    }
}

/// `seat` changed hands, and is set up like this from now on.
pub(crate) fn seat_flags(seat: usize, flags: &SeatFlags) {
    if active() {
        write_line(&serde_json::json!({ "seat": { "seat": seat, "flags": flags } }));
    }
}

/// The chess clocks as one is handed over (`None`: an unclocked bot), so a
/// restart doesn't refill them.
pub(crate) fn clocks(left: &[Option<std::time::Duration>]) {
    if active() {
        let left_ms: Vec<Option<u64>> = left.iter().map(|l| l.map(|d| d.as_millis() as u64)).collect();
        write_line(&serde_json::json!({ "clocks": { "left_ms": left_ms } }));
    }
}

/// The state changed outside `perform_action` and outside the record's
/// lines (a debug edit): record the whole of it.
pub(crate) fn checkpoint(state: &GameState, why: &str) {
    if !active() {
        return;
    }
    let Ok(st) = serde_json::to_value(state) else { return };
    write_line(&serde_json::json!({ "checkpoint": { "why": why, "rng": state.rng.position(), "state": st } }));
    SINK.with(|s| {
        if let Some(sink) = s.borrow_mut().as_mut() {
            sink.turn = state.turn_number;
        }
    });
}

fn note_turn(state: &GameState) {
    let new_turn = SINK.with(|s| {
        s.borrow_mut().as_mut().is_some_and(|sink| std::mem::replace(&mut sink.turn, state.turn_number) != state.turn_number)
    });
    if new_turn {
        write_line(&serde_json::json!({ "turn": Fingerprint::of(state) }));
    }
}

// ── Reading and replaying ───────────────────────────────────────────────

/// A one-line description of `action` in `state` ("cast Murder @ Hill
/// Giant", "attack with ..."), for listing a record.
pub fn describe(state: &GameState, action: &GameAction) -> String {
    super::decision_log::describe(state, action)
}

/// One line after the start.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Line {
    Action { seat: usize, rng: u64, action: GameAction, outcome: Outcome },
    Search { seat: usize, pick: usize, arms: Vec<(GameAction, u32, Option<f64>)> },
    Concede { seat: usize, rng: u64 },
    Rewind { to: usize, rng: u64 },
    Checkpoint { why: String, rng: u64, state: Box<GameState> },
    Turn(Fingerprint),
    Seat { seat: usize, flags: SeatFlags },
    Clocks { left_ms: Vec<Option<u64>> },
    Restored {},
}

#[derive(Deserialize)]
struct Start {
    version: u32,
    players: Vec<String>,
    human_seats: Vec<usize>,
    rng: u64,
    state: Box<GameState>,
    #[serde(default)]
    table: Option<TableRecord>,
}

/// A loaded record.
pub struct Recording {
    pub players: Vec<String>,
    pub human_seats: Vec<usize>,
    /// Who sat where; only in a networked match's [`Journal`].
    pub table: Option<TableRecord>,
    pub start: GameState,
    pub lines: Vec<Line>,
}

/// Read a record. A truncated last line (the client closed mid-write) is
/// dropped, not an error.
pub fn load(path: &Path) -> Result<Recording, String> {
    let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lines = BufReader::new(f).lines();
    let first = lines.next().ok_or("empty record")?.map_err(|e| e.to_string())?;
    #[derive(Deserialize)]
    struct Head {
        start: Start,
    }
    let head: Head = serde_json::from_str(&first).map_err(|e| format!("start line: {e}"))?;
    let s = head.start;
    if s.version != VERSION {
        return Err(format!("record version {} (this build reads {VERSION})", s.version));
    }
    let start = *s.state;
    start.rng.reseed(s.rng);
    let mut out = Vec::new();
    let mut raw: Vec<String> = lines.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    // Only the final line may be cut short.
    let last = raw.pop();
    for (i, l) in raw.iter().enumerate() {
        out.push(serde_json::from_str(l).map_err(|e| format!("line {}: {e}", i + 2))?);
    }
    if let Some(l) = last
        && let Ok(line) = serde_json::from_str(&l)
    {
        out.push(line);
    }
    Ok(Recording { players: s.players, human_seats: s.human_seats, table: s.table, start, lines: out })
}

/// Re-apply `rec.lines[..upto]` to its start. `each` sees every line with
/// the state it applies to, before it applies. Fails at the first line whose
/// outcome or turn fingerprint differs from the record.
pub fn replay(
    rec: &Recording,
    upto: usize,
    mut each: impl FnMut(usize, &GameState, &Line),
) -> Result<GameState, String> {
    let mut state = rec.start.clone();
    for (i, line) in rec.lines.iter().take(upto).enumerate() {
        each(i, &state, line);
        apply_line(rec, i, line, &mut state)?;
    }
    Ok(state)
}

/// Apply line `i` to `state`, the state it was recorded in. Returns what
/// happened in it.
pub(super) fn apply_line(rec: &Recording, i: usize, line: &Line, state: &mut GameState) -> Result<Vec<GameEvent>, String> {
    let mut events = Vec::new();
    match line {
        Line::Action { seat, rng, action, outcome } => {
            state.rng.reseed(*rng);
            let got = if matches!(action, GameAction::Concede) {
                events = state.concede(*seat);
                if events.is_empty() { Outcome::Rejected } else { Outcome::Accepted }
            } else {
                let result = state.perform_action(action.clone());
                let outcome = Outcome::of(&result);
                events = result.unwrap_or_default();
                outcome
            };
            if got != *outcome {
                return Err(format!("line {i}: seat {seat} {action:?} was {outcome:?}, replays {got:?}"));
            }
        }
        Line::Concede { seat, rng } => {
            state.rng.reseed(*rng);
            events = state.concede(*seat);
        }
        Line::Rewind { to, rng } => {
            if *to >= i {
                return Err(format!("line {i}: rewinds forward to line {to}"));
            }
            // As the match did (`GameState::rewind_to`): the state from
            // before line `to`, the live decider kept.
            let back = replay(rec, *to, |_, _, _| {})?;
            state.rewind_to(back);
            state.rng.reseed(*rng);
        }
        Line::Checkpoint { rng, state: cp, .. } => {
            *state = (**cp).clone();
            state.rng.reseed(*rng);
        }
        Line::Turn(print) => {
            let got = Fingerprint::of(state);
            if got != *print {
                return Err(format!("line {i}: drifted at turn {}: recorded {print:?}, replay {got:?}", print.turn));
            }
        }
        Line::Seat { seat, flags } => {
            let player = state.players.get_mut(*seat).ok_or_else(|| format!("line {i}: no seat {seat}"))?;
            flags.put(player);
        }
        Line::Search { .. } | Line::Clocks { .. } | Line::Restored {} => {}
    }
    Ok(events)
}

// ── After a server restart ──────────────────────────────────────────────

/// A match read back from its [`Journal`], ready to run again.
pub struct Restored {
    pub state: GameState,
    pub table: TableRecord,
    pub players: Vec<String>,
    /// For `MatchOptions::resumed`.
    pub resumed: Resumed,
    /// Goes on writing the same file.
    pub journal: Journal,
    /// The record didn't replay to its end: this build plays some action
    /// differently from the one that wrote it. The match stands at its last
    /// action the two agree on, and this says where they part.
    pub drifted: Option<String>,
}

/// How often a match is picked up without a single action played before it
/// is given up: one that crashes the server as it resumes must not keep the
/// server from starting.
const MAX_IDLE_RESTORES: usize = 3;

/// Read the journal at `path` and replay it. `Err` for one that isn't a
/// journal, can't be read, is over, or keeps being picked up without getting
/// anywhere ([`MAX_IDLE_RESTORES`]).
pub fn restore(path: &Path) -> Result<Restored, String> {
    let mut rec = load(path)?;
    let table = rec.table.take().ok_or("not a journal: no table")?;
    if table.seats.len() != rec.start.players.len() {
        return Err(format!("{} seats for {} players", table.seats.len(), rec.start.players.len()));
    }
    let idle = rec
        .lines
        .iter()
        .rev()
        .take_while(|l| !matches!(l, Line::Action { .. }))
        .filter(|l| matches!(l, Line::Restored {}))
        .count();
    if idle >= MAX_IDLE_RESTORES {
        return Err(format!("picked up {idle} times without an action since"));
    }
    // Noted before the replay, which may be what takes the server down (an
    // optimized build aborts on a panic).
    let note = |lines: usize| -> Result<(), String> {
        let mut f = keep_lines(path, 1 + lines).map_err(|e| e.to_string())?;
        writeln!(f, "{}", serde_json::json!({ "restored": {} })).map_err(|e| e.to_string())
    };
    note(rec.lines.len())?;
    let Stands { state, mut lines, resumed, drifted } = as_it_stands(&rec);
    if state.is_game_over() {
        return Err("the game is over".into());
    }
    // The record goes on from where the match stands.
    note(lines)?;
    lines += 1;
    Ok(Restored {
        state,
        table,
        players: rec.players,
        resumed,
        journal: Journal { path: path.to_owned(), start: JournalStart::Continue { lines } },
        drifted,
    })
}

/// A match as far as its record replays.
struct Stands {
    state: GameState,
    /// How many of its lines that is.
    lines: usize,
    resumed: Resumed,
    /// As in [`Restored`].
    drifted: Option<String>,
}

fn as_it_stands(rec: &Recording) -> Stands {
    let mut state = rec.start.clone();
    let mut drifted = None;
    let mut lines = 0;
    for (i, line) in rec.lines.iter().enumerate() {
        let before = state.clone();
        if let Err(e) = apply_line(rec, i, line, &mut state) {
            state = before;
            drifted = Some(e);
            break;
        }
        lines = i + 1;
    }
    let clock_left = rec.lines[..lines]
        .iter()
        .rev()
        .find_map(|l| match l {
            Line::Clocks { left_ms } => {
                Some(left_ms.iter().map(|ms| ms.map(std::time::Duration::from_millis)).collect())
            }
            _ => None,
        })
        .unwrap_or_default();
    // An undo point's id is at most the number of actions written.
    let resumed = Resumed { clock_left, undo_base: rec.lines.len() as u64, note: String::new() };
    Stands { state, lines, resumed, drifted }
}

// ── After its player left ───────────────────────────────────────────────

/// A local match read back from its record, ready to run again.
pub struct PickedUp {
    pub state: GameState,
    /// For `MatchOptions::resumed`.
    pub resumed: Resumed,
    /// Goes on writing the record.
    pub journal: Journal,
    /// As in [`Restored`].
    pub drifted: Option<String>,
}

/// Replay the record at `path`, of a match against bots that its player left:
/// it goes on from its last action. `None` if it is over.
///
/// It goes on in a copy of the file, beside it. The match that was left may
/// still be writing the old one, if a bot was thinking, and nothing says when
/// it stops.
pub fn pick_up(path: &Path) -> Result<Option<PickedUp>, String> {
    let rec = load(path)?;
    let Stands { state, lines, resumed, drifted } = as_it_stands(&rec);
    let out = |seat: &usize| state.players.get(*seat).is_none_or(|p| p.eliminated);
    if state.is_game_over() || (!rec.human_seats.is_empty() && rec.human_seats.iter().all(out)) {
        return Ok(None);
    }
    let copy = path.with_file_name(new_name("game-", ".jsonl"));
    copy_lines(path, &copy, 1 + lines).map_err(|e| format!("{}: {e}", copy.display()))?;
    let journal = Journal { path: copy, start: JournalStart::Record { lines } };
    Ok(Some(PickedUp { state, resumed, journal, drifted }))
}

/// The first `lines` lines of `from`, in a new file.
fn copy_lines(from: &Path, to: &Path, lines: usize) -> std::io::Result<()> {
    let mut from = BufReader::new(File::open(from)?);
    let mut to = BufWriter::new(File::create(to)?);
    let mut line = Vec::new();
    for _ in 0..lines {
        line.clear();
        from.read_until(b'\n', &mut line)?;
        // The last one there is may lack its end.
        if line.last() != Some(&b'\n') {
            line.push(b'\n');
        }
        to.write_all(&line)?;
    }
    to.flush()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::card::CardId;
    use crate::server::{HeuristicBot, SeatOccupant, run_match};

    /// A whole bot-vs-bot match as its file has it, and the sizes of the
    /// libraries and graveyards it ended with.
    pub(crate) fn a_recorded_match(name: &str) -> (Recording, (Vec<usize>, Vec<usize>)) {
        let dir = std::env::temp_dir().join(format!("crab-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d2 = dir.clone();
        let final_print = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                record_this_thread_in(d2);
                crate::server::bot::set_jitter_seed(Some(7));
                let state = crate::cube::build_cube_state_seeded(3);
                let out = run_match(
                    state,
                    vec![
                        SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                        SeatOccupant::Bot(Box::new(HeuristicBot::new())),
                    ],
                );
                (out.final_library_sizes, out.final_graveyard_sizes)
            })
            .unwrap()
            .join()
            .unwrap();
        let file = std::fs::read_dir(&dir).unwrap().next().expect("a record").unwrap().path();
        let rec = load(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let actions = rec.lines.iter().filter(|l| matches!(l, Line::Action { .. })).count();
        let turns = rec.lines.iter().filter(|l| matches!(l, Line::Turn(_))).count();
        assert!(actions > 20 && turns > 3, "a real game: {actions} actions, {turns} turns");
        (rec, final_print)
    }

    impl Recording {
        /// The same game, had it been played on to line `m`, taken back to
        /// before the first action from line `k` on, and played again.
        pub(crate) fn taken_back(&self, k: usize, m: usize) -> Recording {
            let k = (k..self.lines.len()).find(|&i| matches!(self.lines[i], Line::Action { .. })).unwrap();
            let Line::Action { rng, .. } = self.lines[k] else { unreachable!() };
            let mut lines = self.lines[..m.max(k + 1)].to_vec();
            lines.push(Line::Rewind { to: k, rng });
            lines.extend_from_slice(&self.lines[k..]);
            Recording {
                players: self.players.clone(),
                human_seats: vec![],
                table: None,
                start: self.start.clone(),
                lines,
            }
        }
    }

    /// A match replays from its file to the same end: every action's outcome
    /// and every turn's fingerprint match, and so does the final position.
    /// So does the same game with a take-back in it.
    #[test]
    fn a_recorded_match_replays_to_the_same_end() {
        let (rec, final_print) = a_recorded_match("game-record");
        let end = replay(&rec, rec.lines.len(), |_, _, _| {}).unwrap();
        assert!(end.is_game_over(), "the replay reaches the recorded end");
        assert_eq!(Fingerprint::of(&end).library, final_print.0);
        assert_eq!(Fingerprint::of(&end).graveyard, final_print.1);

        let n = rec.lines.len();
        for (k, m) in [(n / 4, n / 2), (n / 2, n / 2 + 1), (n / 3, n * 3 / 4)] {
            let took_back = rec.taken_back(k, m);
            let end2 = replay(&took_back, took_back.lines.len(), |_, _, _| {})
                .unwrap_or_else(|e| panic!("taken back from {m} to {k}: {e}"));
            assert_eq!(Fingerprint::of(&end2), Fingerprint::of(&end), "taken back from {m} to {k}");
        }
    }

    /// A match its player left goes on from its last action, in one record
    /// that has the whole of it; one that is over doesn't go on.
    #[test]
    fn a_match_that_was_left_is_picked_up_from_its_record() {
        use crate::server::{MatchOptions, run_match_with};
        let dir = std::env::temp_dir().join(format!("crab-pick-up-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let on_match_thread = |body: Box<dyn FnOnce() + Send>| {
            std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(body).unwrap().join().unwrap();
        };
        let bots = || (0..2).map(|_| SeatOccupant::Bot(Box::new(HeuristicBot::new()))).collect::<Vec<_>>();
        let d2 = dir.clone();
        on_match_thread(Box::new(move || {
            record_this_thread_in(d2);
            crate::server::bot::set_jitter_seed(Some(7));
            run_match(crate::cube::build_cube_state_seeded(3), bots());
        }));
        let whole = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let text = std::fs::read_to_string(&whole).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(pick_up(&whole).unwrap().is_none(), "it is over");

        // Closed halfway, in the middle of writing a line.
        let half = lines.len() / 2;
        let left = dir.join("game-1-1-1.jsonl");
        std::fs::write(&left, format!("{}\n{}", lines[..half].join("\n"), &lines[half][..20])).unwrap();
        let rec = load(&left).unwrap();
        let there = Fingerprint::of(&replay(&rec, rec.lines.len(), |_, _, _| {}).unwrap());
        let picked = pick_up(&left).unwrap().expect("it goes on");
        assert_eq!(Fingerprint::of(&picked.state), there);
        assert!(picked.drifted.is_none());
        let goes_on_in = picked.journal.path.clone();
        assert!(goes_on_in != left && goes_on_in.parent() == Some(&*dir));

        let before = std::fs::read_dir(&dir).unwrap().count();
        let d2 = dir.clone();
        let sink = crate::server::SnapshotSink::default();
        let told = sink.clone();
        on_match_thread(Box::new(move || {
            record_this_thread_in(d2);
            let options = MatchOptions {
                snapshot_sink: Some(told),
                journal: Some(picked.journal),
                resumed: Some(picked.resumed),
                ..MatchOptions::default()
            };
            run_match_with(picked.state, bots(), vec![], options);
        }));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before, "no second record");
        assert_eq!(sink.lock().unwrap().record.as_deref(), Some(&*goes_on_in));
        let rec = load(&goes_on_in).unwrap();
        assert!(rec.lines.len() > half + 10, "it went on");
        let end = replay(&rec, rec.lines.len(), |_, _, _| {}).unwrap();
        assert!(end.is_game_over(), "one record of all of it");
        assert_eq!(std::fs::read_to_string(&left).unwrap().lines().count(), half + 1, "the old one is as it was");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A record from an earlier build still loads. On 2026-12-24 one field of
    /// `GameState` changed from a name to a number, and every game recorded or
    /// saved until then was refused. The file is the first line of one, its
    /// libraries and hands cut short: a field that is added needs a default,
    /// and one that changes shape has to read its old shape too.
    #[test]
    fn a_record_from_an_earlier_build_loads() {
        let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/server/game_record/start_2026_12_22.jsonl");
        let rec = load(&old).unwrap_or_else(|e| panic!("{e}"));
        let cards: Vec<usize> = rec.start.players.iter().map(|p| p.library.len() + p.hand.len()).collect();
        assert_eq!(cards, [3, 3]);
        let again: GameState = serde_json::from_str(&serde_json::to_string(&rec.start).unwrap()).unwrap();
        assert_eq!(Fingerprint::of(&again), Fingerprint::of(&rec.start));

        // October's: this list was an `Option`.
        let text = std::fs::read_to_string(&old).unwrap();
        let start = |held: &str| {
            let october = text.replacen("\"copier_repeat\":[]", &format!("\"copier_repeat\":{held}"), 1);
            assert_ne!(october, text);
            let head: serde_json::Value = serde_json::from_str(&october).unwrap();
            serde_json::from_value::<GameState>(head["start"]["state"].clone()).unwrap().copier_repeat.clone()
        };
        assert_eq!(start("null"), []);
        assert_eq!(start("[3,7,9,2]"), [(3, CardId(7), CardId(9), 2)]);
    }

    /// Records are pruned to the newest `keep`, oldest names first.
    #[test]
    fn prune_keeps_the_newest() {
        let dir = std::env::temp_dir().join(format!("crab-game-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for ts in [100, 300, 200] {
            std::fs::write(dir.join(format!("game-{ts}-1-0.jsonl")), "").unwrap();
        }
        std::fs::write(dir.join("notes.txt"), "").unwrap();
        prune(&dir, 1, "game-", ".jsonl");
        let mut left: Vec<String> =
            std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["game-300-1-0.jsonl", "notes.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
