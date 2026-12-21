//! "Redistribute any number of players' life totals" (Reverse the Sands,
//! `Effect::RedistributeLifeTotals`). The controller hands each chosen player
//! one whole total back — a total is never split (rulings 2004-12-01) — and
//! each gains or loses the difference (CR 701.12c), so life triggers and
//! replacements see it. Every seat takes the engine's pick: the highest total
//! to the controller, the lowest totals to the opponents with the most life.

use crate::game::{GameEvent, GameState};

impl GameState {
    pub(super) fn redistribute_life_totals(&mut self, controller: usize, events: &mut Vec<GameEvent>) {
        // CR 119.7-8: a player who can't gain (or lose) life can't receive a
        // higher (lower) total, so such a player is left out of the choice.
        // CR 810.9f: at most one member of each team.
        let mut seats: Vec<usize> = Vec::new();
        for s in self.seats_in_turn_order_from(controller) {
            if self.player_cannot_gain_life_now(s)
                || self.player_cannot_lose_life_now(s)
                || seats.iter().any(|&t| self.same_team(s, t))
            {
                continue;
            }
            seats.push(s);
        }
        if seats.len() < 2 {
            return;
        }
        let old: Vec<i32> = seats.iter().map(|&s| self.effective_life(s)).collect();
        let mut totals = old.clone();
        totals.sort_unstable();
        let mut order: Vec<usize> = (0..seats.len()).collect();
        // The controller (first in turn order when it takes part) keeps the
        // highest total; the rest are ranked by life, most first (stable: ties
        // keep turn order), and take the remaining totals lowest first.
        let mine = (seats[0] == controller).then(|| order.remove(0));
        order.sort_by_key(|&i| std::cmp::Reverse(old[i]));
        let mut new = vec![0; seats.len()];
        if let Some(i) = mine {
            new[i] = totals.pop().unwrap_or(old[i]);
        }
        for (i, t) in order.into_iter().zip(totals) {
            new[i] = t;
        }
        for (i, &s) in seats.iter().enumerate() {
            self.adjust_life_emit(s, new[i] - old[i], events);
        }
        self.check_state_based_actions_mid_resolution(events);
    }
}
