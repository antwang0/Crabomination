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

/// (combat, how many picks are of the combat before, all the picks).
fn combat_record(record: &[u8]) -> Option<(u32, usize, &[u8])> {
    let (stamp, rest) = record.split_first_chunk::<4>()?;
    let (&n, picks) = rest.split_first()?;
    Some((u32::from_le_bytes(*stamp), (n as usize).min(picks.len()), picks))
}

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
        let modes = match effect {
            Effect::ChooseUnchosenMode { modes }
            | Effect::ChooseUnchosenModeThisTurn { modes }
            | Effect::ChooseModeNotLastCombat { modes } => modes,
            _ => return Vec::new(),
        };
        let record: &[u8] = self.battlefield_find(source).map_or(&[], |c| &c.modes_chosen[..]);
        let used = self.unchosen_modes_used(effect, controller, record);
        let mut available = Vec::new();
        for i in (0..modes.len()).filter(|i| !used.contains(&(*i as u8))) {
            if !modes[i].requires_target() {
                available.push((i, Vec::new()));
                continue;
            }
            let (slot0, additional) =
                self.auto_targets_for_effect_all_slots_sourced(&modes[i], controller, None, Some(source));
            // "Up to one target": chosen with none (Kobayashi Maru's Hail on an empty table).
            if slot0.is_none() && modes[i].min_targets_in_mode(None) == Some(0) {
                available.push((i, Vec::new()));
                continue;
            }
            let Some(t) = slot0 else { continue };
            available.push((i, std::iter::once(t).chain(additional).collect()));
        }
        available
    }

    /// The picks `record` rules out for `effect`. "… this turn": the record is
    /// `[turn as 4 LE bytes] ++ picks`, and a header from an earlier turn means
    /// nothing has been chosen yet. "… during your last combat": `[combat as 4
    /// LE bytes, n] ++ n picks of the combat before ++ picks of that one`.
    fn unchosen_modes_used<'a>(&self, effect: &Effect, controller: usize, record: &'a [u8]) -> &'a [u8] {
        match effect {
            Effect::ChooseUnchosenModeThisTurn { .. } => {
                if record.len() >= 4 && record[..4] == self.turn_number.to_le_bytes() { &record[4..] } else { &[] }
            }
            Effect::ChooseModeNotLastCombat { .. } => {
                let now = self.players[controller].combats_begun;
                let Some((stamp, n, rest)) = combat_record(record) else { return &[] };
                match now.checked_sub(stamp) {
                    Some(0) => &rest[..n],
                    Some(1) => &rest[n..],
                    _ => &[],
                }
            }
            _ => record,
        }
    }

    /// Spend `pick` on `source`'s record.
    pub(crate) fn record_unchosen_mode(&mut self, effect: &Effect, source: CardId, pick: usize) {
        let Some(seat) = self.battlefield_find(source).map(|c| c.controller) else { return };
        let (turn, combat) = (self.turn_number.to_le_bytes(), self.players[seat].combats_begun);
        let Some(c) = self.battlefield_find_mut(source) else { return };
        match effect {
            Effect::ChooseUnchosenModeThisTurn { .. } if c.modes_chosen.len() < 4 || c.modes_chosen[..4] != turn => {
                c.modes_chosen.clear();
                c.modes_chosen.extend_from_slice(&turn);
            }
            Effect::ChooseModeNotLastCombat { .. } => {
                let before = match combat_record(&c.modes_chosen) {
                    Some((stamp, ..)) if stamp == combat => None,
                    Some((stamp, n, rest)) if stamp + 1 == combat => Some(rest[n..].to_vec()),
                    _ => Some(Vec::new()),
                };
                if let Some(before) = before {
                    c.modes_chosen.clear();
                    c.modes_chosen.extend_from_slice(&combat.to_le_bytes());
                    c.modes_chosen.push(before.len() as u8);
                    c.modes_chosen.extend_from_slice(&before);
                }
            }
            _ => {}
        }
        c.modes_chosen.push(pick as u8);
    }

    /// CR 700.2a — a headless seat's unchosen-mode ability chooses as it goes
    /// on the stack: the item becomes the chosen mode with its targets. With
    /// nothing left to choose it stays as is and does nothing as it resolves.
    pub(super) fn choose_unchosen_mode_on_push(&mut self, item: &mut StackItem) {
        let StackItem::Trigger { source, controller, effect, target, additional_targets, .. } = item else {
            return;
        };
        if !matches!(**effect, Effect::ChooseUnchosenMode { .. } | Effect::ChooseUnchosenModeThisTurn { .. } | Effect::ChooseModeNotLastCombat { .. })
            || self.seat_prompts(*controller)
        {
            return;
        }
        let mut menu = self.unchosen_mode_menu(effect, *controller, *source);
        if menu.is_empty() {
            return;
        }
        let modes = match &**effect {
            Effect::ChooseUnchosenMode { modes } | Effect::ChooseUnchosenModeThisTurn { modes } | Effect::ChooseModeNotLastCombat { modes } => modes,
            _ => return,
        };
        let mode_texts = if crate::game::prompt_text() {
            menu.iter().map(|(i, _)| crate::server::view::mode_description(&modes[*i])).collect()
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

    /// A prompting seat's queued unchosen-mode trigger: the menu's modes when
    /// it has a choice to ask, after settling a one-mode menu in place.
    pub(super) fn unchosen_trigger_ask(&mut self, pending: &mut PendingTriggerPush) -> Option<Vec<Effect>> {
        let (Effect::ChooseUnchosenMode { modes } | Effect::ChooseUnchosenModeThisTurn { modes } | Effect::ChooseModeNotLastCombat { modes }) = &pending.effect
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
            _ => Some(menu.iter().map(|(i, _)| modes[*i].clone()).collect()),
        }
    }

    /// Answer `idx` into a queued unchosen-mode trigger's menu: the pick is
    /// recorded and the trigger becomes that mode, to be targeted as usual.
    pub(super) fn settle_unchosen_trigger(&mut self, pending: &mut PendingTriggerPush, idx: usize) {
        let menu = self.unchosen_mode_menu(&pending.effect, pending.controller, pending.source);
        let Some(&(pick, _)) = menu.get(idx.min(menu.len().saturating_sub(1))) else { return };
        let (Effect::ChooseUnchosenMode { modes } | Effect::ChooseUnchosenModeThisTurn { modes } | Effect::ChooseModeNotLastCombat { modes }) = &pending.effect
        else {
            return;
        };
        let chosen = modes[pick].clone();
        self.record_unchosen_mode(&pending.effect, pending.source, pick);
        pending.effect = chosen;
        pending.mode = None;
    }
}
