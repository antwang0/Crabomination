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
//! File shape (`<dir>/game-<unix-ts>-<pid>-<seq>.jsonl`):
//! - `{"start": {version, players, human_seats, rng, state}}`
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

use std::cell::RefCell;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::game::{GameAction, GameError, GameState};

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
    w: BufWriter<File>,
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
            let _ = writeln!(sink.w, "{v}");
            let _ = sink.w.flush();
            sink.written += 1;
        }
    });
}

/// RAII guard for one match's record, armed on the match thread like
/// [`super::replay::MatchReplay`]; dropping it disarms the sink.
pub(crate) struct GameRecord {
    active: bool,
}

impl GameRecord {
    /// Start recording from `state` (the match's state once seats are set
    /// up: manual-mana humans and bot seat flags change what an action
    /// does).
    pub(crate) fn begin(state: &GameState, human_seats: &[usize]) -> Self {
        let off = Self { active: false };
        let Some((dir, keep, every)) = record_dir() else { return off };
        if (human_seats.is_empty() && !every) || std::fs::create_dir_all(&dir).is_err() {
            return off;
        }
        if keep != usize::MAX {
            prune(&dir, keep - 1);
        }
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        Self::begin_at(&dir.join(format!("game-{ts}-{}-{seq}.jsonl", std::process::id())), state, human_seats)
    }

    /// [`Self::begin`] into `path`, whatever the settings say: a caller that
    /// names its own files (`recommend::record_game`).
    pub(crate) fn begin_at(path: &Path, state: &GameState, human_seats: &[usize]) -> Self {
        let off = Self { active: false };
        let Ok(file) = File::create(path) else { return off };
        let Ok(st) = serde_json::to_value(state) else { return off };
        SINK.with(|s| {
            *s.borrow_mut() =
                Some(Sink { w: BufWriter::new(file), turn: state.turn_number, written: 0, points: Vec::new() })
        });
        write_line(&serde_json::json!({ "start": {
            "version": VERSION,
            "players": state.players.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            "human_seats": human_seats,
            "rng": state.rng.position(),
            "state": st,
        }}));
        SINK.with(|s| {
            if let Some(sink) = s.borrow_mut().as_mut() {
                sink.written = 0;
            }
        });
        Self { active: true }
    }
}

impl Drop for GameRecord {
    fn drop(&mut self) {
        if self.active {
            SINK.with(|s| s.borrow_mut().take());
        }
    }
}

/// Keep the newest `keep` `game-*.jsonl` files in `dir` (names start with
/// the unix time, so name order is age order).
fn prune(dir: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("game-") && n.ends_with(".jsonl"))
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
}

#[derive(Deserialize)]
struct Start {
    version: u32,
    players: Vec<String>,
    human_seats: Vec<usize>,
    rng: u64,
    state: Box<GameState>,
}

/// A loaded record.
pub struct Recording {
    pub players: Vec<String>,
    pub human_seats: Vec<usize>,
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
    Ok(Recording { players: s.players, human_seats: s.human_seats, start, lines: out })
}

/// Re-apply `rec.lines[..upto]` to its start. `each` sees every line with
/// the state it applies to, before it applies. Fails at the first line whose
/// outcome or turn fingerprint differs from the record.
pub fn replay(
    rec: &Recording,
    upto: usize,
    mut each: impl FnMut(usize, &GameState, &Line),
) -> Result<GameState, String> {
    replay_dyn(rec, upto, &mut each)
}

/// [`replay`] behind a `dyn`: a rewind replays a prefix recursively.
fn replay_dyn(rec: &Recording, upto: usize, each: &mut dyn FnMut(usize, &GameState, &Line)) -> Result<GameState, String> {
    let mut state = rec.start.clone();
    for (i, line) in rec.lines.iter().take(upto).enumerate() {
        each(i, &state, line);
        match line {
            Line::Action { seat, rng, action, outcome } => {
                state.rng.reseed(*rng);
                let got = if matches!(action, GameAction::Concede) {
                    if state.concede(*seat).is_empty() { Outcome::Rejected } else { Outcome::Accepted }
                } else {
                    Outcome::of(&state.perform_action(action.clone()))
                };
                if got != *outcome {
                    return Err(format!("line {i}: seat {seat} {action:?} was {outcome:?}, replays {got:?}"));
                }
            }
            Line::Search { .. } => {}
            Line::Concede { seat, rng } => {
                state.rng.reseed(*rng);
                state.concede(*seat);
            }
            Line::Rewind { to, rng } => {
                if *to >= i {
                    return Err(format!("line {i}: rewinds forward to line {to}"));
                }
                // As the match did (`GameState::rewind_to`): the state from
                // before line `to`, the live decider kept.
                let back = replay_dyn(rec, *to, &mut |_, _, _| {})?;
                state.rewind_to(back);
                state.rng.reseed(*rng);
            }
            Line::Checkpoint { rng, state: cp, .. } => {
                state = (**cp).clone();
                state.rng.reseed(*rng);
            }
            Line::Turn(print) => {
                let got = Fingerprint::of(&state);
                if got != *print {
                    return Err(format!("line {i}: drifted at turn {}: recorded {print:?}, replay {got:?}", print.turn));
                }
            }
        }
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{HeuristicBot, SeatOccupant, run_match};

    /// A whole bot-vs-bot match, recorded, replays from its file to the
    /// same end: every action's outcome and every turn's fingerprint
    /// match, and so does the final position. Then the same game with a
    /// take-back spliced in (played on to line m, taken back to before line
    /// k, replayed from there) still reaches the same end.
    #[test]
    fn a_recorded_match_replays_to_the_same_end() {
        let dir = std::env::temp_dir().join(format!("crab-game-record-{}", std::process::id()));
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
        let actions = rec.lines.iter().filter(|l| matches!(l, Line::Action { .. })).count();
        let turns = rec.lines.iter().filter(|l| matches!(l, Line::Turn(_))).count();
        assert!(actions > 20 && turns > 3, "a real game: {actions} actions, {turns} turns");
        let end = replay(&rec, rec.lines.len(), |_, _, _| {}).unwrap();
        assert!(end.is_game_over(), "the replay reaches the recorded end");
        assert_eq!(Fingerprint::of(&end).library, final_print.0);
        assert_eq!(Fingerprint::of(&end).graveyard, final_print.1);

        let n = rec.lines.len();
        for (k, m) in [(n / 4, n / 2), (n / 2, n / 2 + 1), (n / 3, n * 3 / 4)] {
            let k = (k..n).find(|&i| matches!(rec.lines[i], Line::Action { .. })).unwrap();
            let Line::Action { rng, .. } = rec.lines[k] else { unreachable!() };
            let m = m.max(k + 1);
            let mut lines = rec.lines[..m].to_vec();
            lines.push(Line::Rewind { to: k, rng });
            lines.extend_from_slice(&rec.lines[k..]);
            let took_back = Recording { players: rec.players.clone(), human_seats: vec![], start: rec.start.clone(), lines };
            let end2 = replay(&took_back, took_back.lines.len(), |_, _, _| {})
                .unwrap_or_else(|e| panic!("taken back from {m} to {k}: {e}"));
            assert_eq!(Fingerprint::of(&end2), Fingerprint::of(&end), "taken back from {m} to {k}");
        }
        let _ = std::fs::remove_dir_all(&dir);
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
        prune(&dir, 1);
        let mut left: Vec<String> =
            std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["game-300-1-0.jsonl", "notes.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
