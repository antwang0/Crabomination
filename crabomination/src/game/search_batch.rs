//! CR 701.23 — "search your library for up to N cards" is one search, run as
//! N picks (`Effect::SearchUpToN`), as are the picks of `Effect::OneSearch`.
//! The first pick is the search: its prohibitions, tax (Leonin Arbiter) and
//! `PlayerSearchedLibrary` event (Ob Nixilis Unshackled) stand for the batch,
//! as its shuffle does; later picks proceed silently, or find nothing if the
//! first was refused.

use super::GameState;
use super::types::GameEvent;

/// Where the running batch stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Phase {
    /// No batch: each search is its own (the plain `Search` path).
    #[default]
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

/// The running batch, and what a suspended pick leaves for its continuation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SearchBatch {
    phase: Phase,
    /// Inside a `OneSearch`: an "up to N" in its body joins it.
    one: bool,
    /// A pick waits for its seat's answer; the continuation goes on from here.
    waiting: bool,
    /// That pick is an "up to N"'s, …
    up_to: bool,
    /// … and its seat found nothing more, which ends it.
    declined: bool,
}

impl SearchBatch {
    /// The gate for one pick: `None` runs the usual checks (and then reports
    /// through [`SearchBatch::settle`]); `Some(go)` skips them, searching
    /// only when `go`.
    pub(crate) fn skip_gate(self) -> Option<bool> {
        match self.phase {
            Phase::Idle | Phase::First => None,
            Phase::Searched | Phase::Shuffled => Some(true),
            Phase::Refused => Some(false),
        }
    }

    /// A gated pick searched (`ok`) or was refused.
    pub(crate) fn settle(&mut self, ok: bool) {
        if self.phase == Phase::First {
            self.phase = if ok { Phase::Searched } else { Phase::Refused };
        }
    }
}

impl GameState {
    /// Open a batch, join the `OneSearch` around it, or go on with the one a
    /// suspended pick left. Returns the batch to put back when it closes
    /// (`None` when joined), and whether the seat asked last declined.
    pub(crate) fn open_search_batch(&mut self, one: bool) -> (Option<SearchBatch>, bool) {
        let b = &mut self.search_batch;
        if b.one && !one {
            b.up_to = false;
            return (None, std::mem::take(&mut b.declined));
        }
        if b.waiting {
            b.waiting = false;
            b.one = one;
            // A `OneSearch` leaves the answer for the "up to N" it wraps.
            let declined = !one && std::mem::take(&mut b.declined);
            b.up_to &= one;
            return (Some(SearchBatch::default()), declined);
        }
        let outer = std::mem::replace(b, SearchBatch { phase: Phase::First, one, ..SearchBatch::default() });
        (Some(outer), false)
    }

    /// The running pick suspended: hold the batch for its continuation.
    pub(crate) fn hold_search_batch(&mut self, up_to: bool) {
        self.search_batch.waiting = true;
        self.search_batch.up_to |= up_to;
        self.search_batch.one &= up_to;
    }

    /// The seat a pick waited for found nothing.
    pub(crate) fn note_search_declined(&mut self) {
        let b = &mut self.search_batch;
        b.declined = b.waiting && b.up_to;
    }

    /// CR 701.23 — a searched library is shuffled whether or not anything was
    /// found (declines included), once a search. `to_top`: "shuffle, then put
    /// them on top" (Goblin Recruiter) — a later pick's shuffle would bury the
    /// earlier ones.
    pub(crate) fn shuffle_searched_library(&mut self, seat: usize, to_top: bool, events: &mut Vec<GameEvent>) {
        match self.search_batch.phase {
            Phase::Shuffled => {
                if !to_top {
                    self.shuffle_library_quietly(seat);
                }
                return;
            }
            Phase::Idle => {}
            _ => self.search_batch.phase = Phase::Shuffled,
        }
        self.shuffle_library(seat, events);
    }
}
