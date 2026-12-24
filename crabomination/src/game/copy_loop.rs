//! CR 733.2a — an optional loop a copier runs by re-aiming a copy at itself.
//! Naru Meha copying a Displace / Ghostly Flicker that is still on the stack
//! blinks Naru, whose new ETB copies the original again: real rules let the
//! copy's controller stop by keeping the original targets, which CR 400.7 made
//! illegal, so that copy does nothing. A blink keeps its `CardId` here (the
//! FEATURE_ROADMAP CR 400.7 row), so the kept targets would still be legal and
//! the loop never ended (pod seed 924424, 77002 g2: 52,838 actions to the cap).

use super::GameState;
use crate::card::CardId;

/// Copies one trigger source (or all token sources together) may make of one
/// original spell in a turn. Each one needs a fresh trigger of the same
/// source, so a finite turn never comes near it.
pub const COPIER_REPEATS_PER_TURN: u32 = 8;

impl GameState {
    /// Count a copy `copier` makes of `original`; `false` once that pair is
    /// past [`COPIER_REPEATS_PER_TURN`] this turn — the controller stops the
    /// loop and the copy is not made.
    pub(crate) fn admit_copier_repeat(&mut self, copier: CardId, original: CardId) -> bool {
        // Token copiers count together: each is a new object (CR 111.1), so a
        // Replication Technique copy aimed at Naru Meha made a fresh Naru
        // token whose ETB copied the original again, the legend rule taking
        // the token (7 seats 32213 game 592: 105,523 actions to the cap).
        let copier = match self.find_card_anywhere(copier) {
            Some(c) if !c.is_token => copier,
            _ => CardId(0),
        };
        let turn = self.turn_number;
        let tally = &mut self.cold.copier_repeat;
        // Per pair: a copier alternating among several originals on the stack
        // (Dualcaster Mage over three Ephemerates) reset a single-pair count.
        tally.retain(|&(t, ..)| t == turn);
        let n = match tally.iter_mut().find(|(_, c, o, _)| *c == copier && *o == original) {
            Some(e) => {
                e.3 += 1;
                e.3
            }
            None => {
                tally.push((turn, copier, original, 1));
                1
            }
        };
        n <= COPIER_REPEATS_PER_TURN
    }
}
