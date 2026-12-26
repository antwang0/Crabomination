//! CR 704.5j — "If a player controls two or more legendary permanents with the
//! same name, that player chooses one of them, and the rest are put into their
//! owners' graveyards."
//!
//! A prompting controller's group is left in place and queued
//! (`GameState::deferred_legend_choices`); the oldest live group is posed
//! once the action settles ([`GameState::pose_legend_choice`]) and the resume
//! finishes the sweep. Other seats are answered inside the sweep. Queued
//! rather than rescanned (unlike `commander_return.rs`) because finding the
//! group needs the sweep's grouping and exemptions.

use super::GameState;
use super::types::{GameError, GameEvent, PendingDecision, ResumeContext};
use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer};

impl GameState {
    /// Queue `player`'s same-name group for a prompting seat, once: a group
    /// already waiting takes the current duplicates (a third copy joins it).
    pub(super) fn defer_legend_choice(&mut self, player: usize, name: String, duplicates: Vec<(CardId, String)>) {
        if let Some(at) = self.deferred_legend_choices.iter().position(|(p, n, _)| *p == player && *n == name) {
            if self.deferred_legend_choices[at].2 != duplicates {
                self.deferred_legend_choices[at].2 = duplicates;
            }
            return;
        }
        self.deferred_legend_choices.push((player, name, duplicates));
    }

    /// Pose the oldest queued group that still has two or more members under
    /// its player. Cheap when the queue is empty, which it always is for a
    /// headless game.
    pub(crate) fn pose_legend_choice(&mut self) {
        if self.deferred_legend_choices.is_empty()
            || self.pending_decision.is_some()
            || self.suspend_signal.is_some()
            || self.is_game_over()
        {
            return;
        }
        while !self.deferred_legend_choices.is_empty() {
            let (player, name, duplicates) = self.deferred_legend_choices.remove(0);
            let live = self.live_legend_duplicates(player, &duplicates);
            if live.len() > 1 && self.players.get(player).is_some_and(|p| p.is_alive()) {
                self.pending_decision = Some(Box::new(PendingDecision {
                    decision: Decision::ChooseLegendToKeep { player, name: name.clone(), duplicates: live.clone() },
                    resume: ResumeContext::LegendRule { player, name, duplicates: live },
                }));
                return;
            }
        }
    }

    /// The queued duplicates still on the battlefield under `player`.
    fn live_legend_duplicates(&self, player: usize, duplicates: &[(CardId, String)]) -> Vec<(CardId, String)> {
        duplicates
            .iter()
            .filter(|(id, _)| self.battlefield_find(*id).is_some_and(|c| c.controller == player))
            .cloned()
            .collect()
    }

    /// Apply the controller's answer to a posed CR 704.5j choice, then finish
    /// the sweep it was part of. An answer outside the live group keeps the
    /// headless default.
    pub(crate) fn resume_legend_choice(
        &mut self,
        player: usize,
        duplicates: Vec<(CardId, String)>,
        answer: &DecisionAnswer,
    ) -> Result<Vec<GameEvent>, GameError> {
        let DecisionAnswer::KeptLegend(kept) = *answer else {
            return Err(GameError::DecisionAnswerMismatch);
        };
        let live = self.live_legend_duplicates(player, &duplicates);
        let kept = if live.iter().any(|(id, _)| *id == kept) { kept } else { self.legend_keep_default(&live) };
        let mut evs = Vec::new();
        let victims: Vec<CardId> = live.iter().map(|(id, _)| *id).filter(|id| *id != kept).collect();
        self.put_legend_rule_victims(victims, &mut evs);
        self.check_state_based_actions_into(&mut evs);
        if self.pending_decision.is_none() {
            self.dispatch_triggers_for_events(&evs);
        }
        Ok(evs)
    }

    /// The headless keep: the copy carrying the most accumulated board state
    /// (counters + attachments), newest on a tie — "keep newest" alone
    /// sacrificed the aura'd or countered copy to a fresh vanilla one.
    /// Cards exiled "until it leaves" count too (keeping a fresh copy returned
    /// everything an Abdel Adrian held), and in a Commander game a tie keeps
    /// the card over a token copy: keeping Preston, the Vanisher's 0/1 Abdel
    /// copy sent the card to the graveyard for Karmic Guide to return and
    /// Preston to copy again, a 6,000-play loop (pod seed 32201, 6 seats, game
    /// 581). Duels keep newest (Quandrix, the Proof's copies in the frozen SOS
    /// pools) until the next retrain.
    pub(crate) fn legend_keep_default(&self, duplicates: &[(CardId, String)]) -> CardId {
        let commander = self.commander_game();
        duplicates
            .iter()
            .map(|(id, _)| {
                // Counters that hold a state trigger back (Dark Depths' ice) are no reason to keep it.
                let counters = self.battlefield_find(*id).map_or(0, |c| {
                    let sum = i64::from(c.counter_sum());
                    if c.definition.state_trigger.is_some() { -sum } else { sum }
                });
                let attached = self.battlefield.iter().filter(|c| c.attached_to == Some(*id)).count() as u32;
                let held = self.exile.iter().filter(|c| c.exiled_by.as_ref().is_some_and(|l| l.source == *id)).count() as u32;
                let card = commander && self.battlefield_find(*id).is_some_and(|c| !c.is_token);
                (counters + i64::from(attached + held), card, id.0, *id)
            })
            .max()
            .map(|(_, _, _, id)| id)
            .unwrap_or(CardId(0))
    }

    /// The legends not kept go to their owners' graveyards. Only a creature
    /// dies (CR 700.4); the snapshot lets "another of yours" death triggers
    /// read the card.
    pub(super) fn put_legend_rule_victims(&mut self, victims: Vec<CardId>, events: &mut Vec<GameEvent>) {
        for id in victims {
            if let Some(c) = self.battlefield.find_by_id(id) {
                if self.computed_is_creature(c) {
                    events.push(GameEvent::CreatureDied { card_id: id });
                }
                self.died_card_snapshots.insert(id, self.lki_clone(c));
            }
            events.append(&mut self.remove_to_graveyard_with_triggers(id));
        }
    }
}
