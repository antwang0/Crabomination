//! CR 122.1 — the counters a player has: energy, experience, rad and tickets.
//! Poison has its own funnel ([`GameState::add_poison`]).

use super::EffectContext;
use crate::effect::PlayerRef;
use crate::game::GameState;
use crate::game::types::{GameEvent, PlayerCounter};

impl GameState {
    /// The one way a player gets counters that aren't poison: nothing under a
    /// lock (CR 614.17), scaled by Winding Constrictor and Vorinclex (CR
    /// 614.16) and, for energy, by its own replacements. Returns how many.
    pub(crate) fn give_player_counters(
        &mut self,
        p: usize,
        kind: PlayerCounter,
        base: u32,
        placer: Option<usize>,
        events: &mut Vec<GameEvent>,
    ) -> u32 {
        // CR 800.4a — a seat that has left the game gets nothing.
        if base == 0 || self.players.get(p).is_none_or(|pl| !pl.is_alive()) || self.player_counters_locked(p) {
            return 0;
        }
        let mut n = self.scaled_player_counter_count(p, base);
        if kind == PlayerCounter::Energy && n > 0 {
            n = n.saturating_add(self.energy_gain_bonus_for(p));
            for _ in 0..self.energy_gain_doublers_for(p) {
                n = n.saturating_mul(2);
            }
        }
        if n == 0 {
            return 0;
        }
        let pl = &mut self.players[p];
        let had = match kind {
            PlayerCounter::Energy => &mut pl.energy,
            PlayerCounter::Experience => &mut pl.experience,
            PlayerCounter::Rad => &mut pl.rad_counters,
            PlayerCounter::Ticket => &mut pl.tickets,
        };
        *had = had.saturating_add(n);
        events.push(match kind {
            PlayerCounter::Energy => GameEvent::EnergyGained { player: p, amount: n },
            _ => GameEvent::PlayerCountersAdded { player: p, kind, amount: n, placer },
        });
        n
    }

    /// The kinds of counter `p` has, poison aside, with how many of each.
    fn player_counters_held(&self, p: usize) -> [(PlayerCounter, u32); 4] {
        let pl = &self.players[p];
        [
            (PlayerCounter::Rad, pl.rad_counters),
            (PlayerCounter::Experience, pl.experience),
            (PlayerCounter::Energy, pl.energy),
            (PlayerCounter::Ticket, pl.tickets),
        ]
    }

    /// One more of each kind of counter `p` has (CR 701.34a).
    pub(super) fn add_each_player_counter_held(&mut self, p: usize, poison: bool, placer: Option<usize>, events: &mut Vec<GameEvent>) {
        for (kind, had) in self.player_counters_held(p) {
            if had > 0 {
                self.give_player_counters(p, kind, 1, placer, events);
            }
        }
        // Melira's cap applies (CR 614.16).
        if poison && self.effective_poison(p) > 0 {
            self.add_poison(p, 1, placer, events);
        }
    }

    /// `Effect::DoublePlayerCounters` (Aetheric Amplifier): doubling a kind is
    /// getting that many more of it (CR 122.1, 701.10e).
    pub(super) fn double_player_counters(&mut self, who: &PlayerRef, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let Some(p) = self.resolve_player(who, ctx) else { return };
        let placer = self.resolution_causer;
        for (kind, had) in self.player_counters_held(p) {
            self.give_player_counters(p, kind, had, placer, events);
        }
        let poison = self.effective_poison(p);
        self.add_poison(p, poison, placer, events);
    }
}
