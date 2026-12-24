//! CR 700.2a — "choose one that hasn't been chosen [this turn]" (Captive
//! Audience, Kargan Intimidator, Teval's Judgment) is chosen as the ability
//! goes on the stack, with its targets, and the pick is spent then: a countered
//! ability's mode stays chosen, and a copy keeps it (CR 707.10).
//!
//! A headless seat chooses in [`GameState::push_stack`], which rewrites the
//! item into the chosen mode. A prompting seat's trigger asks as it leaves the
//! trigger queue (`drain_trigger_queue_from`, the `TriggerModePick` resume); a
//! prompting seat's activation can't suspend its push, so it still chooses as
//! the ability resolves (`Effect::ChooseUnchosenMode`'s arm).

use super::GameState;
use super::types::{PendingTriggerPush, StackItem, Target};
use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer};
use crate::effect::Effect;

impl GameState {
    /// The modes `source` may still choose, each with the targets it would
    /// take (CR 601.2b: a mode whose targets can't be chosen is off the menu,
    /// since the pick is recorded and never comes back).
    pub(crate) fn unchosen_mode_menu(
        &self,
        effect: &Effect,
        controller: usize,
        source: CardId,
    ) -> Vec<(usize, Vec<Target>)> {
        let (modes, per_turn) = match effect {
            Effect::ChooseUnchosenMode { modes } => (modes, false),
            Effect::ChooseUnchosenModeThisTurn { modes } => (modes, true),
            Effect::ChooseModeUnlikeLast { modes } => (modes, false),
            _ => return Vec::new(),
        };
        // "… that hasn't been chosen this turn": the record is `[turn as 4 LE
        // bytes] ++ picks`, and a header from an earlier turn means nothing has
        // been chosen yet this turn.
        let stamp = self.turn_number.to_le_bytes();
        let used: &[u8] = self.battlefield_find(source).map_or(&[], |c| {
            if !per_turn {
                &c.modes_chosen[..]
            } else if c.modes_chosen.len() >= 4 && c.modes_chosen[..4] == stamp {
                &c.modes_chosen[4..]
            } else {
                &[]
            }
        });
        let mut available = Vec::new();
        for i in (0..modes.len()).filter(|i| !used.contains(&(*i as u8))) {
            if !modes[i].requires_target() {
                available.push((i, Vec::new()));
                continue;
            }
            let (slot0, additional) =
                self.auto_targets_for_effect_all_slots_sourced(&modes[i], controller, None, Some(source));
            let Some(t) = slot0 else { continue };
            available.push((i, std::iter::once(t).chain(additional).collect()));
        }
        available
    }

    /// Spend `pick` on `source`'s record.
    pub(crate) fn record_unchosen_mode(&mut self, effect: &Effect, source: CardId, pick: usize) {
        let per_turn = matches!(effect, Effect::ChooseUnchosenModeThisTurn { .. });
        let last_only = matches!(effect, Effect::ChooseModeUnlikeLast { .. });
        let stamp = self.turn_number.to_le_bytes();
        if let Some(c) = self.battlefield_find_mut(source) {
            if per_turn && (c.modes_chosen.len() < 4 || c.modes_chosen[..4] != stamp) {
                c.modes_chosen.clear();
                c.modes_chosen.extend_from_slice(&stamp);
            }
            if last_only {
                c.modes_chosen.clear();
            }
            c.modes_chosen.push(pick as u8);
        }
    }

    /// CR 700.2a — a headless seat's unchosen-mode ability chooses as it goes
    /// on the stack: the item becomes the chosen mode with its targets. With
    /// nothing left to choose it stays as is and does nothing as it resolves.
    pub(super) fn choose_unchosen_mode_on_push(&mut self, item: &mut StackItem) {
        let StackItem::Trigger { source, controller, effect, target, additional_targets, .. } = item else {
            return;
        };
        if !matches!(**effect, Effect::ChooseUnchosenMode { .. } | Effect::ChooseUnchosenModeThisTurn { .. } | Effect::ChooseModeUnlikeLast { .. })
            || self.seat_prompts(*controller)
        {
            return;
        }
        let mut menu = self.unchosen_mode_menu(effect, *controller, *source);
        if menu.is_empty() {
            return;
        }
        let modes = match &**effect {
            Effect::ChooseUnchosenMode { modes }
            | Effect::ChooseUnchosenModeThisTurn { modes }
            | Effect::ChooseModeUnlikeLast { modes } => modes,
            _ => return,
        };
        let mode_texts = if crate::game::prompt_text() {
            menu.iter().map(|(i, _)| modes[*i].effect_short_text()).collect()
        } else {
            vec![String::new(); menu.len()]
        };
        let num_modes = menu.len();
        let idx = match self.decider.decide(&Decision::ChooseMode { source: *source, num_modes, mode_texts }) {
            DecisionAnswer::Mode(i) => i.min(num_modes - 1),
            _ => 0,
        };
        let (pick, targets) = menu.swap_remove(idx);
        let chosen = modes[pick].clone();
        self.record_unchosen_mode(effect, *source, pick);
        let mut targets = targets.into_iter();
        *target = targets.next();
        *additional_targets = targets.collect();
        **effect = chosen;
    }

    /// A prompting seat's queued unchosen-mode trigger: the menu's mode texts
    /// when it has a choice to ask, after settling a one-mode menu in place.
    pub(super) fn unchosen_trigger_ask(&mut self, pending: &mut PendingTriggerPush) -> Option<Vec<String>> {
        let (Effect::ChooseUnchosenMode { modes }
        | Effect::ChooseUnchosenModeThisTurn { modes }
        | Effect::ChooseModeUnlikeLast { modes }) = &pending.effect
        else {
            return None;
        };
        if !self.seat_prompts(pending.controller) {
            return None;
        }
        let menu = self.unchosen_mode_menu(&pending.effect, pending.controller, pending.source);
        match menu.len() {
            0 => None,
            1 => {
                self.settle_unchosen_trigger(pending, 0);
                None
            }
            _ => Some(crate::game::mode_texts(&menu.iter().map(|(i, _)| modes[*i].clone()).collect::<Vec<_>>())),
        }
    }

    /// Answer `idx` into a queued unchosen-mode trigger's menu: the pick is
    /// recorded and the trigger becomes that mode, to be targeted as usual.
    pub(super) fn settle_unchosen_trigger(&mut self, pending: &mut PendingTriggerPush, idx: usize) {
        let menu = self.unchosen_mode_menu(&pending.effect, pending.controller, pending.source);
        let Some(&(pick, _)) = menu.get(idx.min(menu.len().saturating_sub(1))) else { return };
        let (Effect::ChooseUnchosenMode { modes }
        | Effect::ChooseUnchosenModeThisTurn { modes }
        | Effect::ChooseModeUnlikeLast { modes }) = &pending.effect
        else {
            return;
        };
        let chosen = modes[pick].clone();
        self.record_unchosen_mode(&pending.effect, pending.source, pick);
        pending.effect = chosen;
        pending.mode = None;
    }
}
