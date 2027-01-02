//! A game to look back at, step by step: what the client's replays play.
//!
//! There are two ways to one. [`develop`] plays a match's record
//! ([`super::game_record`]) again and keeps the [`GameState`] at every step,
//! so any hand can be shown and the game played on from anywhere. Where the
//! client has no record (the match ran on a server, or only bots played),
//! it keeps what it saw itself, a view at a time in a [`Reel`], and [`save`]s
//! it when the game is over.
//!
//! Either way a step is something worth stopping at. A game is some four
//! passes and mana taps to every spell, and stepping through those is
//! stepping through nothing: what happens in them goes with the next step.
//! What a player took back is not in it at all.

// A browser has no files to keep one in.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::game::GameState;
use crate::net::{ClientView, GameEventWire, wire_events};

use super::game_record::{self, Line, Recording};

/// The game after `events`, which happened since the step before.
#[derive(Clone, Serialize, Deserialize)]
pub struct Step<F> {
    pub events: Vec<GameEventWire>,
    pub frame: F,
}

/// Gathers a game into its steps.
#[derive(Clone)]
pub struct Reel<F> {
    pub steps: Vec<Step<F>>,
    /// Where it stood before each action that can still be taken back.
    marks: Vec<(u64, Place)>,
    /// What happened since the last step.
    since: Vec<GameEventWire>,
    /// How many spells and abilities were waiting then.
    stack: usize,
    /// A loop goes round again and again: nothing is a step until it is over.
    round: bool,
}

#[derive(Clone)]
struct Place {
    steps: usize,
    since: Vec<GameEventWire>,
    stack: usize,
}

impl<F> Default for Reel<F> {
    fn default() -> Self {
        Self { steps: Vec::new(), marks: Vec::new(), since: Vec::new(), stack: 0, round: false }
    }
}

impl<F> Reel<F> {
    /// The action about to happen can be taken back, by this `id`.
    pub fn mark(&mut self, id: u64) {
        self.marks.push((id, Place { steps: self.steps.len(), since: self.since.clone(), stack: self.stack }));
    }

    /// Everything from the action marked `id` on was taken back. Nothing
    /// happens if there is no such mark.
    pub fn take_back(&mut self, id: u64) {
        if let Some(at) = self.marks.iter().position(|(mark, _)| *mark == id) {
            self.marks.truncate(at + 1);
            let place = &self.marks[at].1;
            self.steps.truncate(place.steps);
            self.since.clone_from(&place.since);
            self.stack = place.stack;
            self.round = false;
        }
    }

    /// A loop that was played once is repeated from here on, or no more. All that comes
    /// of it is one step, and nobody has to hear each round of it.
    pub fn repeats(&mut self, on: bool, stack: usize, frame: impl FnOnce() -> F) {
        self.round = on;
        if !on {
            self.stack = stack;
            self.steps.push(Step { events: std::mem::take(&mut self.since), frame: frame() });
        }
    }

    /// `events` happened. What they led to is yet to be [seen](Self::see).
    pub fn hear(&mut self, events: impl IntoIterator<Item = GameEventWire>) {
        if !self.round {
            self.since.extend(events);
        }
    }

    /// The game is at `frame` now, where `stack` spells and abilities wait.
    /// The first frame is a step whatever led to it.
    pub fn see(&mut self, stack: usize, frame: impl FnOnce() -> F) {
        if self.round {
            return;
        }
        if self.steps.is_empty() || stack != self.stack || self.since.iter().any(worth_seeing) {
            self.stack = stack;
            self.steps.push(Step { events: std::mem::take(&mut self.since), frame: frame() });
        }
    }
}

/// Whether there is something to see in `event`, or it only leads up to
/// something.
pub fn worth_seeing(event: &GameEventWire) -> bool {
    use GameEventWire as E;
    !matches!(
        event,
        E::StepChanged(_)
            | E::PermanentTapped { .. }
            | E::PermanentUntapped { .. }
            | E::TappedForMana { .. }
            | E::ManaAdded { .. }
            | E::ColorlessManaAdded { .. }
            | E::CombatResolved
            | E::FirstStrikeDamageResolved
    )
}

// ── From a record ───────────────────────────────────────────────────────

/// A recorded match, developed.
pub struct Film {
    pub steps: Vec<Step<GameState>>,
    /// The record goes on, but not here: this build plays it differently
    /// from the one that wrote it. What is said is for the log.
    pub cut: Option<String>,
}

/// Play `rec` again. `going` hears how many of its lines are done and how
/// many there are, and says whether to go on.
///
/// Where the replay parts from the record, the film ends at the last turn on
/// which the two agree: what came after may never have happened.
pub fn develop(rec: &Recording, mut going: impl FnMut(usize, usize) -> bool) -> Film {
    let took_back: Vec<usize> =
        rec.lines.iter().filter_map(|l| if let Line::Rewind { to, .. } = l { Some(*to) } else { None }).collect();
    let mut state = rec.start.clone();
    let mut before: Vec<(usize, GameState)> = Vec::new();
    let mut reel = Reel::default();
    reel.see(state.stack.len(), || state.clone());
    // The turns that began here as they did there.
    let mut agreed: Vec<usize> = Vec::new();
    let mut cut = None;
    for (i, line) in rec.lines.iter().enumerate() {
        if !going(i, rec.lines.len()) {
            break;
        }
        if took_back.contains(&i) || matches!(line, Line::Turn(_)) {
            reel.mark(i as u64);
        }
        if took_back.contains(&i) {
            before.push((i, state.clone()));
        }
        // As `game_record` replays one, without starting over.
        if let Line::Rewind { to, rng } = line
            && let Some(at) = before.iter().position(|(line, _)| line == to)
        {
            state.rewind_to(before[at].1.clone());
            state.rng.reseed(*rng);
            reel.take_back(*to as u64);
            before.truncate(at + 1);
            agreed.retain(|turn| turn < to);
            continue;
        }
        if let Line::Repeats(on) = line {
            reel.repeats(*on, state.stack.len(), || state.clone());
            continue;
        }
        match game_record::apply_line(rec, i, line, &mut state) {
            Ok(events) => {
                reel.hear(wire_events(&events));
                reel.see(state.stack.len(), || state.clone());
            }
            Err(why) => {
                // An action refused here says so at once; a turn that begins
                // otherwise went wrong somewhere in the one before.
                if matches!(line, Line::Turn(_))
                    && let Some(turn) = agreed.last()
                {
                    reel.take_back(*turn as u64);
                }
                cut = Some(why);
                break;
            }
        }
        if matches!(line, Line::Turn(_)) {
            agreed.push(i);
        }
    }
    // The game was over before the loop was.
    if reel.round {
        reel.repeats(false, state.stack.len(), || state.clone());
    }
    Film { steps: reel.steps, cut }
}

// ── What a client saw ───────────────────────────────────────────────────

/// A view to look back at, packed: some 50 KB of it as it was sent, and a
/// tenth of that here. A pod's game has hundreds.
#[derive(Clone)]
pub struct Packed(Box<[u8]>);

impl Packed {
    pub fn new(view: ClientView) -> Self {
        let json = serde_json::to_vec(&view.to_look_back_at()).unwrap_or_default();
        Self(ruzstd::encoding::compress_to_vec(&json[..], ruzstd::encoding::CompressionLevel::Fastest).into())
    }

    fn json(&self) -> Vec<u8> {
        use std::io::Read;
        let mut json = Vec::new();
        if let Ok(mut unpacked) = ruzstd::decoding::StreamingDecoder::new(&self.0[..]) {
            let _ = unpacked.read_to_end(&mut json);
        }
        json
    }

    pub fn view(&self) -> ClientView {
        serde_json::from_slice(&self.json()).unwrap_or_default()
    }
}

/// Bumped when a saved step's shape changes incompatibly.
const VERSION: u32 = 1;

const PREFIX: &str = "seen-";
const SUFFIX: &str = ".jsonl.zst";

/// What the name of a replay that somebody gives away ends in ([`write`]).
pub const SHARED: &str = ".crabreplay";

/// The first line of a file of steps.
#[derive(Serialize, Deserialize)]
struct Head {
    seen: u32,
    /// Everyone's hand lies open in it, and this seat's is the one that who
    /// played it here saw. Absent: what was hidden from them is hidden.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hands: Option<usize>,
}

/// A name for the file [`save`] keeps a game in.
pub fn new_file_name() -> String {
    game_record::new_name(PREFIX, SUFFIX)
}

/// Whether [`write`] wrote the file of this name, or `game_record` did.
pub fn is_what_was_seen(file: &str) -> bool {
    file.starts_with(PREFIX) || file.ends_with(SHARED)
}

/// Keep `steps` as `name` in `dir`, and only the newest `keep` like it.
#[cfg(not(target_arch = "wasm32"))]
pub fn save(dir: &Path, name: &str, steps: &[Step<Packed>], keep: usize) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    game_record::prune(dir, keep.saturating_sub(1), PREFIX, SUFFIX);
    write(&dir.join(name), None, steps.iter().cloned())
}

/// Write `steps` to `path`. `hands`: as in [`load`].
#[cfg(not(target_arch = "wasm32"))]
pub fn write(path: &Path, hands: Option<usize>, steps: impl Iterator<Item = Step<Packed>>) -> std::io::Result<()> {
    use std::io::Write;
    // Whole or not at all: a game half written doesn't look like one.
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let mut out = zstd::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&part)?), 3)?;
    serde_json::to_writer(&mut out, &Head { seen: VERSION, hands })?;
    for step in steps {
        // A `Step<ClientView>`, whose view is JSON already.
        out.write_all(b"\n{\"events\":")?;
        serde_json::to_writer(&mut out, &step.events)?;
        out.write_all(b",\"frame\":")?;
        out.write_all(&step.frame.json())?;
        out.write_all(b"}")?;
    }
    out.finish()?.flush()?;
    std::fs::rename(part, path)
}

/// The most that is read out of a file, unpacked: a long pod is a tenth of it,
/// and somebody else may have made the file.
#[cfg(not(target_arch = "wasm32"))]
const MOST_BYTES: u64 = 2 << 30;

/// Read what [`write`] wrote, a step at a time. `Some`: everyone's hand lies
/// open in it, and this seat's is the one that who played it saw.
#[cfg(not(target_arch = "wasm32"))]
pub fn load(path: &Path, mut each: impl FnMut(Option<usize>, Step<ClientView>)) -> Result<(), String> {
    use std::io::{BufRead, Read};
    let mut read = || -> std::io::Result<()> {
        let unpacked = zstd::Decoder::new(std::fs::File::open(path)?)?.take(MOST_BYTES);
        let mut lines = std::io::BufReader::new(unpacked).lines();
        let head: Head = serde_json::from_str(&lines.next().unwrap_or_else(|| Ok(String::new()))?)?;
        if head.seen != VERSION {
            return Err(std::io::Error::other(format!("version {} (this build reads {VERSION})", head.seen)));
        }
        for line in lines {
            let step: Step<ClientView> = serde_json::from_str(&line?)?;
            let players = step.frame.players.len();
            let seats = [step.frame.active_player, step.frame.priority, head.hands.unwrap_or(0)];
            if seats.iter().any(|seat| *seat >= players.max(1)) {
                return Err(std::io::Error::other("a player who isn't there"));
            }
            each(head.hands, step);
        }
        Ok(())
    };
    read().map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::super::game_record::{Fingerprint, tests::a_recorded_match};
    use super::super::view::{project, project_look_back};
    use super::*;
    use crate::card::CardId;
    use crate::net::HandCardView;

    fn prints(film: &Film) -> Vec<Fingerprint> {
        film.steps.iter().map(|s| Fingerprint::of(&s.frame)).collect()
    }

    /// A game's film goes from its first position to its last by what there
    /// is to see, and has nothing of what was taken back. A record that says
    /// something else than this build plays ends where the two last agreed.
    #[test]
    fn a_film_is_the_game_as_it_was_played() {
        let (rec, _) = a_recorded_match("film");
        let mut heard = 0;
        let film = develop(&rec, |done, of| {
            assert_eq!((done, of), (heard, rec.lines.len()));
            heard += 1;
            true
        });
        assert_eq!(film.cut, None);
        let steps = &film.steps;
        assert!(steps.len() > 20 && steps.len() < rec.lines.len() / 2, "{} steps of {}", steps.len(), rec.lines.len());
        assert!(steps[0].events.is_empty() && steps.last().unwrap().frame.is_game_over());
        for (i, step) in steps.iter().enumerate().skip(1) {
            assert!(
                step.events.iter().any(worth_seeing) || step.frame.stack.len() != steps[i - 1].frame.stack.len(),
                "nothing to see at step {i}: {:?}",
                step.events
            );
        }

        let n = rec.lines.len();
        let film_of = |rec: &Recording| develop(rec, |_, _| true);
        for (k, m) in [(n / 4, n / 2), (n / 2, n / 2 + 1), (n / 3, n * 3 / 4)] {
            assert_eq!(prints(&film_of(&rec.taken_back(k, m))), prints(&film), "taken back from {m} to {k}");
        }

        let turns: Vec<usize> = (0..n).filter(|&i| matches!(rec.lines[i], Line::Turn(_))).collect();
        let mut other = rec.taken_back(0, 1);
        other.lines = rec.lines.clone();
        let Line::Turn(third) = &mut other.lines[turns[2]] else { unreachable!() };
        third.life[0] += 1;
        let cut = film_of(&other);
        assert!(cut.cut.is_some_and(|why| why.contains("drifted")));
        let Line::Turn(second) = &rec.lines[turns[1]] else { unreachable!() };
        assert_eq!(Fingerprint::of(&cut.steps.last().unwrap().frame), *second, "the turn after may be another than was played");
        assert_eq!(prints(&film)[..cut.steps.len()], prints(&Film { steps: cut.steps, cut: None }));
    }

    /// Looking back there is nothing to do, whatever could be done then; a
    /// hand is as it was seen, or open.
    #[test]
    fn a_position_to_look_back_at() {
        let (rec, _) = a_recorded_match("look-back");
        let film = develop(&rec, |_, _| true);
        let json = |view: &ClientView| serde_json::to_value(view).unwrap();
        for step in film.steps.iter().step_by(5) {
            let then = project(&step.frame, 0);
            assert_eq!(json(&then.clone().to_look_back_at()), json(&project_look_back(&step.frame, Some(0), false)));
            let open = project_look_back(&step.frame, Some(0), true);
            assert!(open.read_only && open.your_seat == 0);
            assert!(open.players.iter().flat_map(|p| &p.hand).all(|c| matches!(c, HandCardView::Known(_))));
            assert_eq!(open.players[1].hand.len(), then.players[1].hand.len());
        }
    }

    /// What a client saw is on disk as it saw it, the newest games of it.
    #[test]
    fn what_was_seen_is_kept() {
        let dir = std::env::temp_dir().join(format!("crab-seen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut reel = Reel::default();
        for turn in 0..3 {
            reel.hear([GameEventWire::TurnStarted { player: 0, turn }]);
            reel.see(0, || Packed::new(ClientView { turn, castable_hand: vec![CardId(1)], ..Default::default() }));
            // Nothing new to see.
            reel.hear([GameEventWire::CombatResolved]);
            reel.see(0, || unreachable!());
        }
        let names: Vec<String> = (0..3).map(|_| new_file_name()).collect();
        for name in &names {
            save(&dir, name, &reel.steps, 2).unwrap();
        }
        assert!(names.iter().all(|n| is_what_was_seen(n)) && !is_what_was_seen("game-1-2-3.jsonl"));
        assert!(load(&dir.join(&names[0]), |_, _| ()).is_err(), "the oldest made way");
        let mut steps = Vec::new();
        load(&dir.join(&names[2]), |hands, step| {
            assert_eq!(hands, None);
            assert!(step.frame.read_only && step.frame.castable_hand.is_empty());
            steps.push((step.frame.turn, step.events.len()));
        })
        .unwrap();
        assert_eq!(steps, [(0, 1), (1, 2), (2, 2)]);

        // One to give away says whose hand was seen, where all lie open.
        let shared = dir.join(format!("Ann vs Bob{SHARED}"));
        assert!(is_what_was_seen(shared.file_name().unwrap().to_str().unwrap()));
        write(&shared, Some(0), reel.steps.iter().cloned()).unwrap();
        load(&shared, |hands, _| assert_eq!(hands, Some(0))).unwrap();
        // It may come from anyone.
        write(&shared, Some(7), reel.steps.iter().cloned()).unwrap();
        assert!(load(&shared, |_, _| ()).unwrap_err().contains("isn't there"));
        std::fs::write(&shared, "no replay").unwrap();
        assert!(load(&shared, |_, _| ()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
