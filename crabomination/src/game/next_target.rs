//! CR 601.2c — a person is asked for each target a spell still wants, however it is cast: an Adventure, an aftermath or fused
//! half, an escape, a lent card. The client sends slot 0 at most: it knows what the card's front aims at, not always the half
//! (nobody could cast Stomp from the hand). `CastSpell` and `CastFlashback` ask as they run; a cast around one of those is
//! held by `game/replay.rs`.

use super::GameState;
use super::types::GameAction;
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
