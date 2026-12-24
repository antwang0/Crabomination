//! Camouflage (CR 509): for the rest of the turn a defending player's block declaration is a set of
//! piles, one for each attacker coming at them. The declaration names an attacker for each pile as
//! usual; which attacker the pile really meets is drawn, and only the creatures able to block that
//! one do.

use super::GameState;
use super::types::{GameError, GameEvent};
use crate::card::CardId;

impl GameState {
    /// `declare_blockers` under `Effect::BlocksInRandomPiles`.
    pub(super) fn declare_block_piles(
        &mut self,
        assignments: Vec<(CardId, CardId)>,
    ) -> Result<Vec<GameEvent>, GameError> {
        use rand::seq::SliceRandom;
        // Each defending player's piles go among the attackers coming at that player.
        let mut seats: Vec<usize> = Vec::new();
        let mut lanes: Vec<(usize, CardId)> = Vec::new();
        for a in self.attacking.iter() {
            let Some(seat) = self.defender_for(a.target) else { continue };
            if !seats.contains(&seat) {
                seats.push(seat);
            }
            lanes.push((seat, a.attacker));
        }
        let mut dealt: Vec<(CardId, CardId)> = Vec::new();
        for seat in seats {
            let named: Vec<CardId> = lanes.iter().filter(|(s, _)| *s == seat).map(|(_, a)| *a).collect();
            let mut met = named.clone();
            met.shuffle(&mut self.rng.draw());
            for (label, real) in named.iter().zip(met) {
                dealt.extend(assignments.iter().filter(|(_, a)| a == label).map(|(b, _)| (*b, real)));
            }
        }
        // CR 509.1b — each creature that can block the one it met does. A pile is tried whole first (menace), then
        // creature by creature.
        let mut blocks: Vec<(CardId, CardId)> = Vec::new();
        for &(_, attacker) in &lanes {
            let pile: Vec<(CardId, CardId)> = dealt.iter().copied().filter(|(_, a)| *a == attacker).collect();
            if pile.is_empty() {
                continue;
            }
            let fits = |g: &Self, extra: &[(CardId, CardId)]| {
                let all: Vec<_> = blocks.iter().chain(extra).copied().collect();
                g.clone().declare_blockers_checked(all, false).is_ok()
            };
            if fits(self, &pile) {
                blocks.extend(pile);
                continue;
            }
            let mut able: Vec<(CardId, CardId)> =
                pile.into_iter().filter(|(b, a)| self.blocker_can_block_attacker(*b, *a)).collect();
            while !able.is_empty() && !fits(self, &able) {
                able.pop();
            }
            blocks.extend(able);
        }
        self.declare_blockers_checked(blocks, false)
    }
}
