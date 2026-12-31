//! "Draw N cards" as ONE instruction (CR 121.2): the replacements that read
//! the whole draw — Alms Collector's "an opponent would draw two or more"
//! (CR 614.1a) — see it once, then each card goes through the per-card draw
//! funnel (`draw_one_or_deck`: dredge, Notion Thief, the empty-library loss).
//! A site that wrote "draw that many" as a loop of single draws hid the
//! batch from Alms Collector (Windfall, Memory Jar, cumulative upkeep).

use super::types::GameEvent;
use super::{DrawOutcome, GameState};

impl GameState {
    /// `p` draws `n` cards as one instruction, each an individual draw (CR
    /// 121.2): one skipped or turned into something else (Notion Thief,
    /// Hullbreacher) leaves the rest to come. Returns false once the library
    /// ran out.
    pub(crate) fn draw_n(&mut self, p: usize, n: usize, events: &mut Vec<GameEvent>) -> bool {
        let n = if n > 0 { n + self.draw_plus_bonus(p) + self.one_more_from_spells(p, None) as usize } else { n };
        // CR 614.1a — Alms Collector: an opponent's draw of two or more
        // becomes one card each.
        let (n, alms) = match (n >= 2).then(|| self.alms_collector_for(p)).flatten() {
            Some(seat) => (1, Some(seat)),
            None => (n, None),
        };
        if let Some(seat) = alms {
            self.draw_one_or_deck(seat, events);
        }
        // CR 121.2b — a per-turn draw cap truncates the draw.
        let n = match self.draw_cap_for(p) {
            Some(cap) => {
                let remaining = (cap as usize).saturating_sub(self.players[p].cards_drawn_this_turn as usize);
                n.min(remaining)
            }
            None => n,
        };
        for _ in 0..n {
            if self.draw_one_outcome(p, events) == DrawOutcome::EmptyLibrary {
                self.lose_to_empty_draw(p, events);
                return false;
            }
        }
        true
    }

    /// CR 614.1a — "as long as you have one or fewer cards in hand, if you
    /// would draw one or more cards, you draw that many cards plus one
    /// instead" (Quantum Riddler): one extra card per such static `p` controls.
    pub(crate) fn draw_plus_bonus(&self, p: usize) -> usize {
        if !self.battlefield.has_draw_static() {
            return 0;
        }
        let hand = self.players[p].hand.len();
        self.battlefield
            .iter()
            .filter(|c| c.controller == p)
            .flat_map(|c| self.live_statics(c).iter())
            .filter(|sa| {
                matches!(sa.effect, crate::effect::StaticEffect::DrawsPlusOneWithHandAtMost { max } if hand <= max as usize)
            })
            .count()
    }
}
