//! CR 603.2 / 603.6a — a resolution that puts permanents onto the battlefield
//! one pass at a time ("repeat this process": Primal Surge, Hypergenesis,
//! Thieves' Auction, Sin): a later pass's entrant wasn't on the battlefield
//! when an earlier pass's entered, so it doesn't hear that entry (Hypergenesis
//! ruling: "later ones may cause triggered abilities of earlier ones to
//! trigger, but not vice versa"). The dispatch reads the whole resolution's
//! events against the final board, so the order is recorded here.

use super::GameState;
use super::types::GameEvent;
use crate::card::CardId;

/// One sequential process's entrants, tagged by pass. Local to the resolver;
/// committed to `ResolutionScratch::entry_passes` only when two passes both
/// entered something, so a one-pass process never writes the CoW group.
#[derive(Default)]
pub(crate) struct EntryPasses {
    entrants: Vec<(CardId, u32)>,
    pass: u32,
}

impl EntryPasses {
    /// Close one pass: each `PermanentEntered` in `events` (that pass's slice)
    /// is its entrant. A card entering again keeps its latest pass.
    pub(crate) fn record(&mut self, events: &[GameEvent]) {
        self.pass += 1;
        for e in events {
            if let GameEvent::PermanentEntered { card_id } = e {
                match self.entrants.iter_mut().find(|(c, _)| c == card_id) {
                    Some(slot) => slot.1 = self.pass,
                    None => self.entrants.push((*card_id, self.pass)),
                }
            }
        }
    }

    /// Hand the passes to the dispatch, if their order can matter.
    pub(crate) fn commit(self, game: &mut GameState) {
        let mut passes = self.entrants.iter().map(|&(_, p)| p);
        let Some(first) = passes.next() else { return };
        if passes.all(|p| p == first) {
            return;
        }
        let list = &mut game.scratch.entry_passes;
        for (card, pass) in self.entrants {
            match list.binary_search_by_key(&card, |&(c, _)| c) {
                Ok(i) => list[i].1 = pass,
                Err(i) => list.insert(i, (card, pass)),
            }
        }
    }
}

impl GameState {
    /// Whether `listener` entered in a later pass than `entrant` of this
    /// resolution's sequential process (so it doesn't hear that entry).
    pub(crate) fn entered_after(&self, listener: CardId, entrant: CardId) -> bool {
        let list = &self.scratch.entry_passes;
        let pass = |c: CardId| list.binary_search_by_key(&c, |&(id, _)| id).ok().map(|i| list[i].1);
        matches!((pass(listener), pass(entrant)), (Some(l), Some(e)) if l > e)
    }
}
