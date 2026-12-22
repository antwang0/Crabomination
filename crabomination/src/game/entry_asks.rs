//! CR 614.12a — the choices a permanent spell's as-enters replacements call for
//! (a named type or color, a Siege's mode, a read-ahead chapter) are its
//! controller's. They come up inside the battlefield hop, where nothing can
//! park, so a person's are gathered first: the resolution is run on a copy, the
//! first question it can't answer is posed with the spell still on the stack,
//! and once a copy runs through on the answers the real one follows. A pod's
//! bot, and an entry off the stack, keep the policy's answer (`ask_entering`).

use super::GameState;
use super::types::{PendingDecision, ResumeContext, StackItem};
use crate::decision::{Decision, DecisionAnswer};

impl GameState {
    /// Pose the next as-enters question of the spell about to resolve, if there
    /// is one left. The caller leaves the stack alone while it waits.
    pub(crate) fn pose_entry_ask(&mut self) -> bool {
        if self.entry_probe {
            return false;
        }
        let Some(StackItem::Spell { card, caster, .. }) = self.stack.last() else { return false };
        let (def, player) = (&card.definition, *caster);
        let asks = def.as_enters_effect.is_some()
            || def.enter_modes.is_some()
            || def.enters_as_choice.is_some()
            || !def.saga_chapters.is_empty();
        if !asks || !self.poses_to_person(player) || !self.seat_suspends(player) {
            return false;
        }
        let mut copy = self.clone();
        copy.entry_probe = true;
        let _ = copy.resolve_top_of_stack_inner();
        let Some(decision) = copy.entry_question.take() else { return false };
        self.pending_decision =
            Some(Box::new(PendingDecision { decision, resume: ResumeContext::SpellEntry { player } }));
        true
    }

    /// The answer `seat` gave to this as-enters question; a copy with none left
    /// notes the question instead.
    pub(crate) fn entry_answer(&mut self, seat: usize, decision: &Decision) -> Option<DecisionAnswer> {
        if !self.poses_to_person(seat) {
            return None;
        }
        if !self.entry_answers.is_empty() {
            return Some(self.entry_answers.remove(0));
        }
        if self.entry_probe && self.entry_question.is_none() {
            self.entry_question = Some(decision.clone());
        }
        None
    }
}
