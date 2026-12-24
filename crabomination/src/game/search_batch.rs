//! CR 701.23 — "search your library for up to N cards" is one search, run as
//! N picks (`Effect::SearchUpToN`), as are the picks of `Effect::OneSearch`.
//! The first pick is the search: its prohibitions, tax (Leonin Arbiter) and
//! `PlayerSearchedLibrary` event (Ob Nixilis Unshackled) stand for the batch,
//! as its shuffle does; later picks proceed silently, or find nothing if the
//! first was refused.

use super::GameState;
use super::types::GameEvent;

/// Where the running batch stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
enum Phase {
    /// No batch: each search is its own (the plain `Search` path).
    Idle,
    /// A batch whose first pick hasn't searched yet.
    First,
    /// The batch searched: later picks skip the gate.
    Searched,
    /// And shuffled: later picks announce no other shuffle.
    Shuffled,
    /// The first pick was refused (can't search, unpaid tax): so is the rest.
    Refused,
}

/// The running batch, and what a suspended pick leaves for its continuation:
/// the [`Phase`] in the low bits and four flags, one byte in `GameState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "Saved")]
pub(crate) struct SearchBatch(u8);

/// A batch as a saved game or a game record holds it: the byte, or what stood
/// there before 2026-12-24 (a phase's name, then a phase beside its flags).
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Saved {
    Byte(u8),
    Name(Phase),
    Parts { phase: Phase, one: bool, waiting: bool, up_to: bool, declined: bool },
}

impl From<Saved> for SearchBatch {
    fn from(saved: Saved) -> Self {
        match saved {
            Saved::Byte(b) => SearchBatch(b),
            Saved::Name(phase) => SearchBatch::new(phase, false),
            Saved::Parts { phase, one, waiting, up_to, declined } => {
                let mut b = SearchBatch::new(phase, one);
                b.set(WAITING, waiting);
                b.set(UP_TO, up_to);
                b.set(DECLINED, declined);
                b
            }
        }
    }
}

/// Inside a `OneSearch`: an "up to N" in its body joins it.
const ONE: u8 = 1 << 3;
/// A pick waits for its seat's answer; the continuation goes on from here.
const WAITING: u8 = 1 << 4;
/// That pick is an "up to N"'s, …
const UP_TO: u8 = 1 << 5;
/// … and its seat found nothing more, which ends it.
const DECLINED: u8 = 1 << 6;

impl SearchBatch {
    fn new(phase: Phase, one: bool) -> Self {
        let mut b = SearchBatch::default();
        b.set_phase(phase);
        b.set(ONE, one);
        b
    }

    fn phase(self) -> Phase {
        match self.0 & 7 {
            0 => Phase::Idle,
            1 => Phase::First,
            2 => Phase::Searched,
            3 => Phase::Shuffled,
            _ => Phase::Refused,
        }
    }

    fn set_phase(&mut self, phase: Phase) {
        self.0 = self.0 & !7 | phase as u8;
    }

    fn is(self, flag: u8) -> bool {
        self.0 & flag != 0
    }

    fn set(&mut self, flag: u8, on: bool) {
        self.0 = if on { self.0 | flag } else { self.0 & !flag };
    }

    /// Clear [`DECLINED`], returning it.
    fn take_declined(&mut self) -> bool {
        let declined = self.is(DECLINED);
        self.set(DECLINED, false);
        declined
    }

    /// The gate for one pick: `None` runs the usual checks (and then reports
    /// through [`SearchBatch::settle`]); `Some(go)` skips them, searching
    /// only when `go`.
    pub(crate) fn skip_gate(self) -> Option<bool> {
        match self.phase() {
            Phase::Idle | Phase::First => None,
            Phase::Searched | Phase::Shuffled => Some(true),
            Phase::Refused => Some(false),
        }
    }

    /// A gated pick searched (`ok`) or was refused.
    pub(crate) fn settle(&mut self, ok: bool) {
        if self.phase() == Phase::First {
            self.set_phase(if ok { Phase::Searched } else { Phase::Refused });
        }
    }
}

impl GameState {
    /// Open a batch, join the `OneSearch` around it, or go on with the one a
    /// suspended pick left. Returns the batch to put back when it closes
    /// (`None` when joined), and whether the seat asked last declined.
    pub(crate) fn open_search_batch(&mut self, one: bool) -> (Option<SearchBatch>, bool) {
        let b = &mut self.search_batch;
        if b.is(ONE) && !one {
            b.set(UP_TO, false);
            return (None, b.take_declined());
        }
        if b.is(WAITING) {
            b.set(WAITING, false);
            b.set(ONE, one);
            // A `OneSearch` leaves the answer for the "up to N" it wraps.
            let declined = !one && b.take_declined();
            if !one {
                b.set(UP_TO, false);
            }
            return (Some(SearchBatch::default()), declined);
        }
        let outer = std::mem::replace(b, SearchBatch::new(Phase::First, one));
        (Some(outer), false)
    }

    /// The running pick suspended: hold the batch for its continuation.
    pub(crate) fn hold_search_batch(&mut self, up_to: bool) {
        self.search_batch.set(WAITING, true);
        if up_to {
            self.search_batch.set(UP_TO, true);
        } else {
            self.search_batch.set(ONE, false);
        }
    }

    /// The seat a pick waited for found nothing.
    pub(crate) fn note_search_declined(&mut self) {
        let b = &mut self.search_batch;
        b.set(DECLINED, b.is(WAITING) && b.is(UP_TO));
    }

    /// CR 701.23 — a searched library is shuffled whether or not anything was
    /// found (declines included), once a search. `to_top`: "shuffle, then put
    /// them on top" (Goblin Recruiter) — a later pick's shuffle would bury the
    /// earlier ones.
    pub(crate) fn shuffle_searched_library(&mut self, seat: usize, to_top: bool, events: &mut Vec<GameEvent>) {
        match self.search_batch.phase() {
            Phase::Shuffled => {
                if !to_top {
                    self.shuffle_library_quietly(seat);
                }
                return;
            }
            Phase::Idle => {}
            _ => self.search_batch.set_phase(Phase::Shuffled),
        }
        self.shuffle_library(seat, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The byte, and both shapes it had in games saved before 2026-12-24.
    #[test]
    fn a_saved_batch_is_read_in_every_shape_it_had() {
        let read = |s: &str| serde_json::from_str::<SearchBatch>(s).unwrap();
        assert_eq!(read("0"), SearchBatch::default());
        assert_eq!(read(r#""Idle""#), SearchBatch::default());
        assert_eq!(read(r#""Refused""#), SearchBatch::new(Phase::Refused, false));
        let parts = read(r#"{"phase":"Searched","one":true,"waiting":true,"up_to":false,"declined":false}"#);
        assert_eq!((parts.phase(), parts.is(ONE), parts.is(WAITING), parts.is(UP_TO)), (Phase::Searched, true, true, false));
        assert_eq!(read(&serde_json::to_string(&parts).unwrap()), parts);
    }
}
