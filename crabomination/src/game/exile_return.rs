//! "Exile this, then return it to the battlefield" (the FIN Dominant flips,
//! Saga back faces, blink-in-place): the exile half is a real zone change.
//! Taking the card straight off the battlefield skipped the leave-the-
//! battlefield work — linked exiles coming back and control/static effects
//! ending (CR 610.3, `on_left_battlefield`), LTB triggers with LKI, combat
//! removal, The Ozolith — and re-placed a token that should have ceased to
//! exist (CR 111.8).

use super::GameState;
use super::types::GameEvent;
use crate::card::{CardId, CardInstance};

impl GameState {
    /// Exile battlefield permanent `id` through the full exile path, then lift
    /// it back out of exile for the caller to return. `None` when it isn't on
    /// the battlefield or didn't land in exile (a token, a replaced move).
    pub(crate) fn exile_and_take_back(&mut self, id: CardId, events: &mut Vec<GameEvent>) -> Option<CardInstance> {
        self.battlefield.find_by_id(id)?;
        self.remove_from_battlefield_to_exile(id);
        events.push(GameEvent::PermanentExiled { card_id: id });
        let pos = self.exile.iter().position(|c| c.id == id)?;
        Some(self.exile_remove_at(pos))
    }

    /// Lift card `id` out of exile. CR 400.7 — what leaves exile is a new
    /// object: an exiler's "until this leaves" return link (`exiled_by`) does
    /// not ride along into the next zone, or into a later exile. `exiled_with`
    /// stays for the cast paths that read it as the card leaves (Aminatou's
    /// Augury, Share the Spoils); `move_card_to` drops both.
    pub(crate) fn take_from_exile(&mut self, id: CardId) -> Option<CardInstance> {
        let pos = self.exile.iter().position(|c| c.id == id)?;
        Some(self.exile_remove_at(pos))
    }

    /// [`take_from_exile`](Self::take_from_exile) by position. CR 122.2 —
    /// counters an exiled card carried (suspend's time counters, Rayami's
    /// blood counters) don't follow it out, whichever caller places it next
    /// (Karn, the Great Creator's wish took one to hand with its blood
    /// counter, pod seed 59438 game 4); a Skullbriar keeps them (CR 122.2's
    /// exception is its own text).
    pub(crate) fn exile_remove_at(&mut self, pos: usize) -> CardInstance {
        let mut card = self.exile.remove(pos);
        card.exiled_by = None;
        if card.pile_left.is_some() {
            card.pile_left = None;
        }
        // CR 406.3 — a look at it lasts as long as it stays exiled.
        if self.face_down_revealed_to.iter().any(|(c, _)| *c == card.id) {
            self.face_down_revealed_to.retain(|(c, _)| *c != card.id);
        }
        // CR 400.7 — an ability the exiled card gained there is the old
        // object's (Q, Stacking the Deck's grant).
        if card.cold_any(|k| !k.granted_activated_abilities.is_empty()) {
            card.granted_activated_abilities.clear();
        }
        if !card.definition.keeps_counters_off_battlefield {
            if !card.counters.is_empty() {
                card.counters.clear();
            }
            if !card.keyword_counters.is_empty() {
                card.keyword_counters.clear();
            }
        }
        card
    }

    /// Write `f` onto the exiled card `id`, or onto every card of the merged permanent
    /// `id` was (CR 712.21c / 730.3c).
    pub(crate) fn stamp_exiled(&mut self, id: CardId, f: impl Fn(&mut CardInstance)) {
        for i in 0..self.exile.len() {
            if self.exile[i].id == id || self.exile[i].pile_left == Some(id) {
                f(&mut self.exile[i]);
            }
        }
    }

    /// The exiled cards that left as merged permanent `id`, taken off its record: whoever
    /// asks is about to move them. Empty for a card that was never in a pile.
    pub(crate) fn exiled_pile(&mut self, id: CardId) -> Vec<CardId> {
        let pile: Vec<CardId> = self.exile.iter().filter(|c| c.pile_left == Some(id)).map(|c| c.id).collect();
        for &part in &pile {
            if let Some(c) = self.exile.iter_mut().find(|c| c.id == part) {
                c.pile_left = None;
            }
        }
        pile
    }

    /// Whether `id` is an exiled card, or a merged permanent whose cards are.
    pub(crate) fn exiled_card_or_pile(&self, id: CardId) -> bool {
        self.exile.iter().any(|c| c.id == id || c.pile_left == Some(id))
    }
}
