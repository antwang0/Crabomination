//! CR 700.2b / 603.3c — a triggered ability's "choose two" / "choose one or
//! more" / "choose up to N" modes (`Effect::ChooseN`, `Effect::ChooseUpToN` at
//! the top of a trigger) are chosen as it goes on the stack, before its
//! targets: a mode whose targets can't be chosen can't be chosen, and with no
//! mode chosen the ability is removed from the stack.
//!
//! [`GameState::settle_multimode_trigger`] runs in `drain_trigger_queue_from`
//! ahead of target selection: a headless seat's decider answers in place, a
//! prompting seat suspends on `ResumeContext::TriggerModePick`. Settling
//! rewrites the trigger to exactly its chosen modes and stamps
//! [`MODES_SETTLED`] on its mode, so the resolution arm runs them unasked
//! (a copy keeps them, CR 700.2g). An activation still picks as it resolves.

use super::GameState;
use super::effects::EffectContext;
use super::types::{PendingTriggerPush, Target};
use crate::decision::{Decision, DecisionAnswer};
use crate::effect::{Effect, Value};

/// Sentinel trigger mode: the trigger's `ChooseN` / `ChooseUpToN` modes were
/// chosen as it went on the stack; the effect holds exactly those.
pub(crate) const MODES_SETTLED: usize = usize::MAX - 1;

/// Whether `effect` is a multi-mode modal this module settles as it goes on
/// the stack.
pub(crate) fn is_multimode_trigger(effect: &Effect) -> bool {
    matches!(effect, Effect::ChooseN { .. } | Effect::ChooseUpToN { .. })
}

/// What a settled pick leaves of `effect`: only the chosen modes, in printed
/// order (so an unchosen mode's target is never asked, CR 700.2c). `ChooseN`'s
/// `picks` keep `run`'s slot order (the default `picks` order, so each
/// target-bearing mode keeps the slot it had).
fn settled_effect(effect: &Effect, run: &[u8]) -> Effect {
    let mut sorted = run.to_vec();
    sorted.sort_unstable();
    let chosen = |modes: &[Effect]| -> Vec<Effect> {
        sorted.iter().filter_map(|&i| modes.get(i as usize).cloned()).collect()
    };
    match effect {
        Effect::ChooseN { modes, .. } => {
            let picks = run.iter().filter_map(|i| sorted.iter().position(|j| j == i).map(|p| p as u8)).collect();
            Effect::ChooseN { picks, modes: chosen(modes), up_to: None }
        }
        Effect::ChooseUpToN { modes, .. } => {
            let modes = chosen(modes);
            Effect::ChooseUpToN { max: std::sync::Arc::new(Value::Const(modes.len() as i32)), modes }
        }
        _ => effect.clone(),
    }
}

/// "Choose one. If [condition], choose both / up to N instead" — a top-level
/// `If` whose `else_` is the one-mode `ChooseMode` and whose `then` runs the
/// same modes (all of them in a `Seq`, or a multi-mode pick over them).
fn is_modal_instead(effect: &Effect) -> bool {
    let Effect::If { then, else_, .. } = effect else { return false };
    let Effect::ChooseMode(one) = &**else_ else { return false };
    match &**then {
        Effect::Seq(all) => !all.is_empty() && all.iter().all(|m| one.contains(m)),
        Effect::ChooseN { modes, .. } | Effect::ChooseUpToN { modes, .. } => modes == one,
        _ => false,
    }
}

/// CR 700.2d — "you may choose the same mode more than once" on a trigger: its
/// `ChooseN` prints each mode as often as it may be chosen.
fn repeats_modes(effect: &Effect) -> bool {
    matches!(effect, Effect::ChooseN { modes, .. } if modes.iter().enumerate().any(|(i, m)| modes[..i].contains(m)))
}

impl GameState {
    /// Whether `source` prints a [`repeats_modes`] trigger: its modes may name
    /// one player twice, where "each mode must target a different player" can't.
    pub(crate) fn source_repeats_modes(&self, source: crate::card::CardId) -> bool {
        self.find_card_anywhere(source).is_some_and(|c| c.definition.triggered_abilities.iter().any(|t| repeats_modes(&t.effect)))
    }

    /// CR 700.2b — the "instead" condition of a modal trigger is read as the
    /// modes are chosen, as it goes on the stack: the pending trigger becomes
    /// the branch it picks (Captain James T. Kirk's empty hand, Prophetic
    /// Titan's delirium, SOLDIER Military Program's commander).
    pub(super) fn settle_modal_instead(&self, pending: &mut PendingTriggerPush) {
        if !is_modal_instead(&pending.effect) {
            return;
        }
        let mut ctx = EffectContext::for_trigger(pending.source, pending.controller, None, 0);
        ctx.trigger_source = pending.subject;
        ctx.event_amount = pending.event_amount;
        ctx.x_value = pending.x_value;
        let Effect::If { cond, then, else_ } = std::mem::replace(&mut pending.effect, Effect::Noop) else { return };
        if self.evaluate_predicate(&cond, &ctx) {
            pending.effect = *then;
            pending.mode = None;
        } else {
            pending.effect = *else_;
        }
    }

    /// The menu for `pending`'s top-level multi-mode modal: the decision to
    /// ask and the legal modes, in default-pick order (`None` when it isn't
    /// one, or was settled already). `count` is the cap read now (CR 700.2b —
    /// an X in "choose up to X" is the trigger's X).
    fn multimode_menu(&mut self, pending: &PendingTriggerPush) -> Option<(Decision, Vec<u8>)> {
        if pending.mode == Some(MODES_SETTLED) {
            return None;
        }
        let mut ctx = EffectContext::for_trigger(pending.source, pending.controller, None, 0);
        ctx.trigger_source = pending.subject;
        ctx.event_amount = pending.event_amount;
        ctx.x_value = pending.x_value;
        ctx.converged_value = pending.converged_value;
        let (modes, order, cap) = match &pending.effect {
            // A picks list that repeats a mode is "the same mode more than
            // once" (CR 700.2d), a spell's shape; it keeps its resolution path.
            Effect::ChooseN { picks, modes, up_to }
                if picks.iter().enumerate().all(|(k, p)| !picks[..k].contains(p)) =>
            {
                let cap = up_to.as_ref().map_or(picks.len(), |v| (self.evaluate_value(v, &ctx).max(0) as usize).min(picks.len()));
                let mut order = picks.clone();
                order.extend((0..modes.len() as u8).filter(|i| !picks.contains(i)));
                (modes, order, cap)
            }
            Effect::ChooseUpToN { max, modes } => {
                let cap = (self.evaluate_value(max, &ctx).max(0) as usize).min(modes.len());
                (modes, (0..modes.len() as u8).collect(), cap)
            }
            _ => return None,
        };
        // CR 603.3c — a mode whose targets can't be chosen can't be chosen.
        let repeats = repeats_modes(&pending.effect);
        let mut legal = Vec::with_capacity(order.len());
        // A repeatable kill with only your own to aim at is the last choice.
        let mut unwanted: Vec<u8> = Vec::new();
        for i in order {
            let Some(m) = modes.get(i as usize) else { continue };
            if m.requires_target() {
                self.stamp_trigger_subject(m.primary_target_filter(), pending.subject);
                let Some(aim) = self
                    .auto_target_for_effect_avoiding_set_xc(m, pending.controller, &[], pending.x_value, pending.converged_value)
                else {
                    continue;
                };
                if repeats
                    && m.permanent_slot_is_hostile(0, None)
                    && matches!(aim, Target::Permanent(c) if self.battlefield_find(c).is_some_and(|c| self.same_team(c.controller, pending.controller)))
                {
                    unwanted.push(i);
                    continue;
                }
            }
            legal.push(i);
        }
        legal.append(&mut unwanted);
        let count = cap.min(legal.len());
        // "Choose two" with one legal mode is that one (CR 700.2a's "can't be
        // chosen"), so the default is the first `count` legal picks.
        let default: Vec<u8> = match &pending.effect {
            // CR 700.2d — "choose three" with one mode out repeats another.
            Effect::ChooseN { picks, .. } if repeats => {
                let (first, rest): (Vec<u8>, Vec<u8>) = legal.iter().partition(|i| picks.contains(i));
                first.into_iter().chain(rest).take(count).collect()
            }
            Effect::ChooseN { picks, .. } => legal.iter().copied().filter(|i| picks.contains(i)).take(count).collect(),
            _ => legal.iter().copied().take(count).collect(),
        };
        let decision = Decision::ChooseModes {
            source: pending.source,
            num_modes: modes.len(),
            count,
            default,
            mode_texts: crate::game::mode_texts(modes),
        };
        Some((decision, legal))
    }

    /// Settle `pending`'s multi-mode modal, or hand back the decision a
    /// prompting seat must answer first (`ResumeContext::TriggerModePick`).
    pub(super) fn settle_multimode_trigger(&mut self, pending: &mut PendingTriggerPush, ask: bool) -> Option<Decision> {
        let (decision, legal) = self.multimode_menu(pending)?;
        let Decision::ChooseModes { count, ref default, .. } = decision else { return None };
        if count == 0 {
            self.apply_multimode_answer(pending, &legal, 0, &[], None);
            return None;
        }
        if ask && self.seat_prompts(pending.controller) {
            return Some(decision);
        }
        let default = default.clone();
        let answer = self.decider.decide(&decision);
        self.apply_multimode_answer(pending, &legal, count, &default, Some(answer));
        None
    }

    /// A prompting seat's answer to [`Self::settle_multimode_trigger`]'s ask.
    pub(super) fn answer_multimode_trigger(&mut self, pending: &mut PendingTriggerPush, answer: DecisionAnswer) {
        let Some((Decision::ChooseModes { count, default, .. }, legal)) = self.multimode_menu(pending) else { return };
        self.apply_multimode_answer(pending, &legal, count, &default, Some(answer));
    }

    /// Sanitise `answer` (CR 700.2d: distinct, legal, at most `count`; empty
    /// is the default) and rewrite `pending` to the chosen modes. Choosing
    /// none leaves a `Noop` the queue drops (CR 700.2b).
    fn apply_multimode_answer(
        &self,
        pending: &mut PendingTriggerPush,
        legal: &[u8],
        count: usize,
        default: &[u8],
        answer: Option<DecisionAnswer>,
    ) {
        let mut chosen: Vec<u8> = Vec::new();
        if let Some(DecisionAnswer::Modes(v)) = answer {
            for i in v {
                if legal.contains(&i) && !chosen.contains(&i) && chosen.len() < count {
                    chosen.push(i);
                }
            }
        }
        if chosen.is_empty() {
            chosen = default.to_vec();
        }
        // Slot order is the legal menu's (default picks first), not the
        // answer's: a target-bearing mode keeps the slot it had.
        let run: Vec<u8> = legal.iter().copied().filter(|i| chosen.contains(i)).collect();
        pending.effect = if run.is_empty() { Effect::Noop } else { settled_effect(&pending.effect, &run) };
        pending.mode = Some(MODES_SETTLED);
    }
}
