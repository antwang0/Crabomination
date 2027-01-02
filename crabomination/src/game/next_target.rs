//! CR 601.2c — a person is asked for each target a spell still wants, however it is cast: an Adventure, an aftermath or fused
//! half, an escape, a lent card. The client sends slot 0 at most: it knows what the card's front aims at, not always the half
//! (nobody could cast Stomp from the hand). `CastSpell` and `CastFlashback` ask as they run; a cast around one of those is
//! held by `game/replay.rs`.

use super::GameState;
use super::types::GameAction;
use crate::decision::{Decision, DecisionAnswer};
use crate::effect::Effect;

/// The effect whose targets `action` announces, for the casts that ask here.
fn announced(g: &GameState, action: &GameAction) -> Option<Effect> {
    use GameAction as A;
    let d = &g.find_card_anywhere(action.cast_card_id()?)?.definition;
    match action {
        A::CastAdventure { .. } => d.adventure.as_ref().map(|a| a.effect.clone()),
        A::CastOmen { .. } => d.omen.as_ref().map(|a| a.effect.clone()),
        A::CastSplitRight { .. } | A::CastAftermath { .. } => d.split.as_ref().map(|s| s.right.effect.clone()),
        // CR 702.102d — the left half's targets, then the right's.
        A::CastSplitFused { .. } => d.split.as_ref().map(|s| Effect::SlotGroups(vec![d.effect.clone(), s.right.effect.clone()])),
        A::CastSpellAlternative { card_id, .. } => {
            let alt = g.effective_alternative_cost(g.priority.player_with_priority, *card_id);
            Some(alt.and_then(|a| a.effect_override).unwrap_or_else(|| d.effect.clone()))
        }
        // The chosen modes' targets, in printed order.
        A::CastSpellSpree { spree_modes, .. } => {
            let mut modes = spree_modes.clone();
            modes.sort_unstable();
            Some(Effect::SlotGroups(modes.iter().filter_map(|&i| super::spree_targets::cast_mode(&d.effect, i)).cloned().collect()))
        }
        A::CastSpellBack { .. } => d.back_face.as_ref().map(|b| b.effect.clone()),
        // Each mode's, in order.
        A::CastSpellEntwine { .. } => d.effect.entwined().or_else(|| Some(d.effect.clone())),
        A::CastSpellKicked { .. }
        | A::CastSpellKickers { .. }
        | A::CastSpellMultikicked { .. }
        | A::CastSpellReplicate { .. }
        | A::CastSpellSquad { .. }
        | A::CastSpellCasualty { .. }
        | A::CastSpellBargain { .. }
        | A::CastSpellGrantedAlternative { .. }
        | A::CastEscape { .. }
        | A::CastMayhem { .. }
        | A::CastHarmonize { .. }
        | A::CastRetrace { .. }
        | A::CastFlashbackTap { .. }
        | A::CastForetold { .. }
        | A::CastPlotted { .. }
        | A::CastFromZoneWithoutPaying { .. }
        | A::CastFromCommandZone { .. }
        | A::CastSpellBuyback { .. }
        | A::CastSpellConvoke { .. }
        | A::CastSpellDelve { .. }
        | A::CastSpellConvokeDelve { .. }
        | A::CastSpellWaterbend { .. } => Some(d.effect.clone()),
        _ => None,
    }
}

impl GameState {
    /// The cast of a card for its own effect (`CastSpell`, `CastFlashback`).
    pub(crate) fn pose_own_later_target(&mut self, cast: GameAction) -> bool {
        if cast.targets().0.is_none() || !self.seat_prompts(self.priority.player_with_priority) {
            return false;
        }
        let Some(effect) = cast.cast_card_id().and_then(|id| self.find_card_anywhere(id)).map(|c| c.definition.effect.clone()) else {
            return false;
        };
        self.pose_extra_cast_target(&cast, &effect)
    }

    /// CR 700.2a — the mode of a "choose one" cast that came without one (a flashback, an escape, a menu's cast):
    /// a person is asked, among those it can be cast for. True while the question waits: the engine's stand-in may not
    /// be castable, and a refusal would take the question with it.
    pub(crate) fn ask_cast_mode(&mut self, action: &mut GameAction) -> bool {
        let p = self.priority.player_with_priority;
        if !action.is_cast() || !self.poses_to_person(p) || !action.mode_slot().is_some_and(|m| m.is_none()) {
            return false;
        }
        let Some(source) = action.cast_card_id() else { return false };
        let effect = match action {
            GameAction::CastSpell { .. } | GameAction::CastFlashback { .. } => {
                self.find_card_anywhere(source).map(|c| c.definition.effect.clone())
            }
            _ => announced(self, action),
        };
        let Some(Effect::ChooseMode(modes)) = effect else { return false };
        let aimed = action.targets().0.is_some();
        let open: Vec<usize> = (0..modes.len())
            .filter(|&i| if aimed { modes[i].requires_target() } else { self.trigger_mode_open(&modes[i], p, source) })
            .collect();
        let pick = match open[..] {
            [] => return false,
            [only] => only,
            _ => {
                let texts: Vec<Effect> = open.iter().map(|&i| modes[i].clone()).collect();
                let ask = Decision::ChooseMode { source, num_modes: open.len(), mode_texts: crate::game::mode_texts(&texts) };
                match self.rehearsed_answer(p, &ask) {
                    _ if self.scratch.rehearsal.as_ref().is_some_and(|r| r.waits()) => return true,
                    Some(DecisionAnswer::Mode(i)) => open[i.min(open.len() - 1)],
                    _ => return false,
                }
            }
        };
        if let Some(slot) = action.mode_slot() {
            *slot = Some(pick);
        }
        false
    }

    /// Whether `action` stopped to ask a person for its next target; for its first, only when it can't go without.
    pub(crate) fn asks_next_target(&mut self, action: &GameAction) -> bool {
        if !self.poses_to_person(self.priority.player_with_priority) {
            return false;
        }
        let mode = action.clone().mode_slot().and_then(|m| *m);
        let kicked = action.is_kicked();
        let wants = |e: &Effect| {
            action.targets().0.is_some() && !kicked || super::required_target::slot0_required(e, mode, kicked, action.announced_x().unwrap_or(0))
        };
        announced(self, action).filter(wants).is_some_and(|effect| self.pose_extra_cast_target(action, &effect))
    }
}
