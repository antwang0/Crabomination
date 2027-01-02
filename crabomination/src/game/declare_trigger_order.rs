//! CR 603.3b — a prompting attacker orders the triggered abilities its attack
//! declaration put on the stack. The declaration walk (`combat.rs`) pushes them
//! as it finds them; nobody receives priority before they are all placed, so the
//! ask permutes that block in place once its last target pick is answered.
//! 🟡 Commander / Brawl only (`commander_game()`): the simulator's duel seats
//! prompt too, and the frozen 2-player pools keep the walk's order until a net
//! retrain. AutoDecider seats are never asked.

use super::GameState;
use crate::card::CardId;
use crate::decision::DecisionAnswer;
use crate::game::types::{PendingDecision, ResumeContext, StackItem};

impl GameState {
    /// Stack positions at or above `base` holding a triggered (not activated)
    /// ability `player` controls, bottom first.
    fn own_trigger_slots_from(&self, player: usize, base: usize) -> Vec<usize> {
        (base..self.stack.len())
            .filter(|&i| {
                matches!(&self.stack[i], StackItem::Trigger { controller, activated: false, .. } if *controller == player)
            })
            .collect()
    }

    /// Which ability each trigger of a pending CR 603.3b ask is, parallel to
    /// its list: equal numbers for equal abilities.
    pub(crate) fn trigger_kinds(&self, resume: &ResumeContext) -> Vec<u64> {
        use std::hash::{Hash, Hasher};
        let kind = |effect: &crate::effect::Effect| {
            let mut hasher = crate::fxhash::FxHasher::default();
            format!("{effect:?}").hash(&mut hasher);
            hasher.finish()
        };
        match resume {
            ResumeContext::TriggerOrder { run, .. } => run.iter().map(|t| kind(&t.effect)).collect(),
            ResumeContext::StackTriggerOrder { player, base } => self
                .own_trigger_slots_from(*player, *base)
                .into_iter()
                .filter_map(|i| match &self.stack[i] {
                    StackItem::Trigger { effect, .. } => Some(kind(effect)),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The declaration walk's tail: hold an order ask for `player`'s triggers
    /// pushed above `base`, posed now or once its target picks settle.
    pub(crate) fn hold_declaration_trigger_order(&mut self, player: usize, base: usize) {
        if !self.seat_prompts(player) || !self.commander_game() {
            return;
        }
        let held = self.own_trigger_slots_from(player, base).len() >= 2
            || self.triggers_held()
            || self.pending_decision.is_some();
        if held {
            self.scratch.held_trigger_order = Some((player, base));
            self.pose_held_trigger_order();
        }
    }

    /// Pose the held CR 603.3b ask once nothing else is open: no decision, no
    /// backlogged target pick, no resolution. Called by the declaration and by
    /// the state-based sweep that drains the backlog. Fewer than two triggers
    /// left to order drops it.
    pub(crate) fn pose_held_trigger_order(&mut self) {
        let Some((player, base)) = self.scratch.held_trigger_order else { return };
        if self.pending_decision.is_some()
            || self.triggers_held()
            || self.resolution_depth != 0
        {
            return;
        }
        self.scratch.held_trigger_order = None;
        let slots = self.own_trigger_slots_from(player, base);
        if slots.len() < 2 || !self.seat_prompts(player) {
            return;
        }
        let triggers: Vec<(CardId, String)> = slots
            .iter()
            .filter_map(|&i| match &self.stack[i] {
                StackItem::Trigger { source, .. } => Some(*source),
                _ => None,
            })
            .map(|source| {
                let name = self
                    .find_card_anywhere(source)
                    .map(|c| c.definition.name.to_string())
                    .unwrap_or_else(|| "Triggered ability".to_string());
                (source, name)
            })
            .collect();
        self.pending_decision = Some(Box::new(PendingDecision {
            decision: crate::decision::Decision::OrderTriggers { player, triggers },
            resume: ResumeContext::StackTriggerOrder { player, base },
        }));
    }

    /// Apply a trigger-order answer to the held block: the push order
    /// (LIFO, the last listed resolves first), unnamed entries after in their
    /// old order, other seats' items left where they are.
    pub(crate) fn apply_stack_trigger_order(&mut self, player: usize, base: usize, answer: &DecisionAnswer) {
        let slots = self.own_trigger_slots_from(player, base);
        if slots.len() < 2 {
            return;
        }
        let mut items: Vec<Option<StackItem>> = slots.iter().map(|&i| Some(self.stack[i].clone())).collect();
        let source_of = |it: &StackItem| match it {
            StackItem::Trigger { source, .. } => *source,
            _ => CardId(0),
        };
        let sources: Vec<CardId> = items.iter().flatten().map(source_of).collect();
        let ordered: Vec<StackItem> =
            answered_order(&sources, answer).into_iter().filter_map(|i| items[i].take()).collect();
        for (&i, item) in slots.iter().zip(ordered) {
            self.stack[i] = item;
        }
    }
}

/// The places of `sources`' triggers in the order an answer gives them, each once: by id, a source named twice taking
/// its triggers as they came, or by place. Those left out follow in their old order, so a partial answer is legal.
pub(crate) fn answered_order(sources: &[CardId], answer: &DecisionAnswer) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(sources.len());
    match answer {
        DecisionAnswer::TriggerOrder(ids) => {
            for id in ids {
                if let Some(i) = (0..sources.len()).find(|i| sources[*i] == *id && !out.contains(i)) {
                    out.push(i);
                }
            }
        }
        DecisionAnswer::TriggerOrderAt(at) => {
            for i in at.iter().map(|&i| i as usize) {
                if i < sources.len() && !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        _ => {}
    }
    let rest: Vec<usize> = (0..sources.len()).filter(|i| !out.contains(i)).collect();
    out.extend(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CR 603.3b — a controller puts two triggers of one source in either order; what an answer leaves out follows.
    #[test]
    fn cr_603_3b_two_triggers_of_one_source() {
        let sources = [CardId(5), CardId(5), CardId(6)];
        let at = |v: &[u32]| answered_order(&sources, &DecisionAnswer::TriggerOrderAt(v.to_vec()));
        assert_eq!(at(&[1, 2, 0]), [1, 2, 0]);
        assert_eq!(at(&[1, 1, 9]), [1, 0, 2]);
        assert_eq!(answered_order(&sources, &DecisionAnswer::TriggerOrder(vec![CardId(6), CardId(5)])), [2, 0, 1]);
    }
}
