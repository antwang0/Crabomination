//! CR 614 / 104.3 — "If you would lose the game, instead exile [this] and
//! your life total becomes 1" (The Golden Throne). The sibling of Lich's
//! Mirror's `apply_loss_reset`: one application replaces every loss
//! state-based action that fired for the player at once. Also Stunning
//! Reversal's one-shot, turn-scoped version of the same replacement.

use super::GameState;
use crate::effect::StaticEffect;

impl GameState {
    /// Exile the first permanent `p` controls carrying
    /// `ReplaceControllerLossWithExileSelf` and set `p`'s life to 1. Returns
    /// the exiled permanent when the replacement applied. An armed CR 104.3c deck-out is
    /// spent with it; poison and commander damage are not reset, so those
    /// losses come back at the next check with the shield gone.
    pub(crate) fn apply_loss_exile_self(&mut self, p: usize, events: &mut Vec<crate::game::GameEvent>) -> Option<crate::card::CardId> {
        let id = self
            .battlefield
            .iter()
            .find_map(|c| {
                (c.controller == p).then_some(())?;
                self.live_statics(c).iter().find_map(|sa| match sa.effect {
                    StaticEffect::ReplaceControllerLossWithExileSelf => Some((c.id, 1)),
                    StaticEffect::ReplaceControllerLossWithExileSelfAtStartingLife => {
                        Some((c.id, self.players[p].starting_life))
                    }
                    _ => None,
                })
            });
        let (id, life) = id?;
        self.remove_from_battlefield_to_exile(id);
        self.players[p].pending_deck_loss = false;
        // CR 119.5 — "your life total becomes N" is a gain of the difference,
        // through the CR 119 funnel.
        let delta = life - self.effective_life(p);
        self.adjust_life_emit(p, delta, events);
        Some(id)
    }

    /// Puresteel Angel's emblem — spent for a life total of 20, no poison and a graveyard shuffled away; false with none.
    pub(crate) fn apply_loss_emblem(&mut self, p: usize, events: &mut Vec<crate::game::GameEvent>) -> bool {
        let saves = |e: &crate::player::Emblem| e.statics.iter().any(|sa| matches!(sa.effect, StaticEffect::EmblemSavesOnce));
        let Some(i) = self.players[p].emblems.iter().position(saves) else { return false };
        self.players[p].emblems.remove(i);
        self.players[p].pending_deck_loss = false;
        self.players[p].poison_counters = 0;
        let delta = 20 - self.effective_life(p);
        self.adjust_life_emit(p, delta, events);
        let ctx = crate::game::effects::EffectContext::for_ability(crate::card::CardId(0), p, None);
        let shuffle = crate::effect::Effect::ShuffleGraveyardIntoLibrary { who: crate::effect::PlayerRef::You };
        self.run_effect(&shuffle, &ctx, events).is_ok()
    }

    /// Liliana's Other Contract — `p`'s loss turns one over instead; false with none.
    pub(crate) fn apply_loss_transform_self(&mut self, p: usize, events: &mut Vec<crate::game::GameEvent>) -> bool {
        let turns = |c: &crate::card::CardInstance| {
            c.controller == p
                && self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::ReplaceControllerLossWithTransformSelf))
        };
        let Some(id) = self.battlefield.iter().find(|c| turns(c)).map(|c| c.id) else { return false };
        self.players[p].pending_deck_loss = false;
        let ctx = crate::game::effects::EffectContext::for_ability(id, p, None);
        self.run_effect(&crate::effect::Effect::ExileSelfReturnTransformed, &ctx, events).is_ok()
    }

    /// CR 614 — Enduring Angel: a life reduction of `delta` that would leave
    /// `seat` at 0 or less instead transforms the Angel and makes the life
    /// total `life`; returns the delta that gets there (or `delta` untouched).
    /// An Angel that can't transform (a copy with no back face) still sets the
    /// life total, then its controller loses the game.
    pub(crate) fn life_to_zero_replacement(&mut self, seat: usize, delta: i32) -> i32 {
        let before = self.effective_life(seat);
        if before.saturating_add(delta) > 0 {
            return delta;
        }
        let Some((id, life)) = self.battlefield.iter().find_map(|c| {
            (c.controller == seat).then_some(())?;
            c.definition.static_abilities.iter().find_map(|sa| match self.active_static_where(&sa.effect, c, |e| matches!(e, StaticEffect::LifeToZeroTransformsSelf { .. })) {
                Some(StaticEffect::LifeToZeroTransformsSelf { life }) => Some((c.id, *life)),
                _ => None,
            })
        }) else {
            return delta;
        };
        let was = self.battlefield_find(id).map(|c| c.transformed);
        // The funnel has no event channel: the `Transformed` event waits in
        // `pending_cost_events` for the action's dispatch, so "whenever a
        // permanent transforms" watchers see it.
        let mut events = Vec::new();
        self.transform_permanent(id, &mut events);
        self.scratch.pending_cost_events.extend(events);
        if self.battlefield_find(id).map(|c| c.transformed) == was && !self.player_cant_lose_game(seat) {
            self.players[seat].eliminated = true;
        }
        life - before
    }

    /// CR 614 / 104.3 — Stunning Reversal: "the next time you would lose the
    /// game this turn, instead draw seven cards and your life total becomes
    /// 1" (Nira: three, and 5). Spends one of `p`'s shields armed this turn; false when none is.
    /// Like the Golden Throne, poison and commander damage are not reset.
    pub(crate) fn apply_loss_reversal(&mut self, p: usize, events: &mut Vec<crate::game::GameEvent>) -> bool {
        let turn = self.turn_number;
        let Some(i) = self.loss_reversals_this_turn.iter().position(|&(q, t, ..)| q == p && t == turn) else {
            return false;
        };
        let (_, _, cards, life) = self.loss_reversals_this_turn.remove(i);
        // CR 704.7 — spends an armed deck-out; the draws may arm a new one.
        self.players[p].pending_deck_loss = false;
        self.draw_n(p, cards as usize, events);
        let delta = life - self.effective_life(p);
        self.adjust_life_emit(p, delta, events);
        true
    }
}
