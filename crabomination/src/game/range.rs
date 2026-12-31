//! CR 801 — what a limited range of influence does to a static ability, to "you win the game", to a draw and to the
//! world rule. Targets, attacks and the reach of a resolving effect are asked where each of those is.

use super::layers::{AffectedPermanents, ContinuousEffect};
use super::{GameEvent, GameState};
use crate::card::{CardId, SelectionRequirement, Supertype};
use smallvec::SmallVec;

impl GameState {
    /// A static of `holder`'s that says "your opponents" speaks of `seat`: not of its team, and in range (CR 801.10).
    #[inline]
    pub(crate) fn reaches_foe(&self, holder: usize, seat: usize) -> bool {
        // The matrix is empty without the option.
        !self.same_team(holder, seat) && (self.range_matrix.is_empty() || self.player_in_range_of(holder, seat))
    }

    /// One that says "players" or "each player" speaks of `seat`: in range (CR 801.10).
    #[inline]
    pub(crate) fn reaches(&self, holder: usize, seat: usize) -> bool {
        self.range_matrix.is_empty() || self.player_in_range_of(holder, seat)
    }

    /// CR 801.10 — each effect of `out` reaches only what is in range of its source's controller.
    pub(super) fn confine_to_ranges(&self, out: &mut Vec<ContinuousEffect>) {
        for i in 0..out.len() {
            let Some(who) = self.battlefield.find_by_id(out[i].source).map(|c| c.controller) else { continue };
            let far: SmallVec<[usize; 8]> = (0..self.players.len()).filter(|&q| !self.player_in_range_of(who, q)).collect();
            if far.is_empty() {
                continue;
            }
            match &mut out[i].affected {
                AffectedPermanents::AllOpponents { friendly_seats, source_controller, .. } => {
                    if friendly_seats.is_empty() {
                        friendly_seats.push(*source_controller);
                    }
                    friendly_seats.extend(far);
                }
                AffectedPermanents::CardMatch { requirement, .. } | AffectedPermanents::CardMatchPowerGated { requirement, .. } => {
                    let near = |req: SelectionRequirement, q: &usize| req.and(SelectionRequirement::ControlledBySeat(*q as u8).negate());
                    *requirement = std::sync::Arc::new(far.iter().fold((**requirement).clone(), near));
                }
                // Everyone's: one for each player in range.
                AffectedPermanents::All { controller, .. }
                | AffectedPermanents::AllWithCreatureType { controller, .. }
                | AffectedPermanents::AllWithCounter { controller, .. }
                    if controller.is_none() =>
                {
                    *controller = Some(who);
                    for q in (0..self.players.len()).filter(|q| *q != who && !far.contains(q)) {
                        let mut theirs = out[i].clone();
                        if let AffectedPermanents::All { controller, .. }
                        | AffectedPermanents::AllWithCreatureType { controller, .. }
                        | AffectedPermanents::AllWithCounter { controller, .. } = &mut theirs.affected
                        {
                            *controller = Some(q);
                        }
                        out.push(theirs);
                    }
                }
                _ => {}
            }
        }
    }

    /// CR 801.15 — the game is a draw for `seat` and everyone in its range: they leave. For the whole table, it is over.
    pub(crate) fn draw_the_game(&mut self, seat: usize, events: &mut Vec<GameEvent>) {
        let out: SmallVec<[usize; 8]> = (0..self.players.len()).filter(|&q| self.players[q].is_alive() && self.player_in_range_of(seat, q)).collect();
        if out.len() == self.living_seats().count() {
            self.game_over = Some(None);
            events.push(GameEvent::GameOver { winner: None });
            return;
        }
        for q in out {
            self.players[q].eliminated = true;
            self.players[q].loss_cause.get_or_insert(crate::player::LossCause::Other);
        }
        self.settle_then_sweep_mid_resolution(events);
    }

    /// CR 704.5k, 801.12 — the world permanents the newest one in their controller's range sends away; on a tie, each of them.
    pub(super) fn world_rule_victims(&self) -> Vec<CardId> {
        let worlds: Vec<(CardId, usize, u64)> = self
            .battlefield
            .iter()
            .filter(|c| c.definition.supertypes.contains(&Supertype::World))
            .map(|c| (c.id, c.controller, c.battlefield_timestamp))
            .collect();
        let sent = |&(id, seat, ts): &(CardId, usize, u64)| {
            worlds.iter().any(|&(other, q, its)| other != id && its >= ts && self.player_in_range_of(seat, q))
        };
        worlds.iter().filter(|w| sent(w)).map(|w| w.0).collect()
    }
}
