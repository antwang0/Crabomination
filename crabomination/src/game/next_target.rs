//! CR 601.2c — a person who has named the first target of a spell is asked for the rest, however it is cast: an Adventure, an
//! aftermath or fused half, an escape, a lent card. The client sends slot 0 alone. `CastSpell` and `CastFlashback` ask as they
//! run; a cast around one of those is held by `game/replay.rs`.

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
        A::CastSpellBack { .. } => d.back_face.as_ref().map(|b| b.effect.clone()),
        A::CastEscape { .. }
        | A::CastMayhem { .. }
        | A::CastHarmonize { .. }
        | A::CastRetrace { .. }
        | A::CastFlashbackTap { .. }
        | A::CastForetold { .. }
        | A::CastPlotted { .. }
        | A::CastFromZoneWithoutPaying { .. }
        | A::CastFromCommandZone { .. }
        | A::CastSpellAlternative { .. }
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

    /// Whether `action`, a cast with a target, stopped to ask a person for its next one.
    pub(crate) fn asks_next_target(&mut self, action: &GameAction) -> bool {
        self.poses_to_person(self.priority.player_with_priority)
            && action.targets().0.is_some()
            && announced(self, action).is_some_and(|effect| self.pose_extra_cast_target(action, &effect))
    }
}
