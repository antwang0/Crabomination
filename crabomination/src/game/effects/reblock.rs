//! Balduvian Warlord — "Remove target blocking creature from combat.
//! Creatures it was blocking that hadn't become blocked by another creature
//! this combat become unblocked, then it blocks an attacking creature of
//! your choice." (`Effect::RemoveBlockerThenReblock`.) "Hadn't become blocked
//! by another creature" reads the blockers still in combat; the new block is
//! made by the effect, not declared, so no "whenever ~ blocks" trigger fires.

use super::EffectContext;
use crate::card::CardId;
use crate::decision::PickValue;
use crate::effect::{Effect, Selector};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};

impl GameState {
    /// Out of combat it goes; what it alone was blocking becomes unblocked.
    pub(super) fn remove_from_combat_unblocking(&mut self, blocker: CardId) {
        let was_blocking = self.block_map.get(&blocker).cloned().unwrap_or_default();
        self.remove_from_combat(blocker);
        for a in was_blocking {
            if self.blockers_of(a).is_empty() {
                self.blocked_attackers.retain(|x| *x != a);
            }
        }
    }

    pub(super) fn remove_blocker_then_reblock(
        &mut self,
        what: &Selector,
        may: bool,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let Some(blocker) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id()) else {
            return Ok(());
        };
        if !may && !self.block_map.contains_key(&blocker) {
            return Ok(());
        }
        self.remove_from_combat_unblocking(blocker);
        if self.battlefield_find(blocker).is_none() {
            return Ok(());
        }
        let mut attackers: Vec<(CardId, String, i32)> = self
            .attacking
            .iter()
            .filter_map(|a| {
                let c = self.battlefield_find(a.attacker)?;
                let power = self.computed_permanent(a.attacker).map_or(0, |cp| cp.power);
                Some((a.attacker, c.definition.name.to_string(), power))
            })
            .collect();
        if attackers.is_empty() {
            return Ok(());
        }
        attackers.sort_by_key(|&(id, _, power)| (std::cmp::Reverse(power), id));
        let mut cursor = 0;
        let Some(pick) = self.ask_seat_cards_logged(
            &mut cursor,
            ctx.controller,
            "Choose an attacking creature for it to block".into(),
            ctx.source.unwrap_or(CardId(0)),
            attackers.iter().map(|a| (a.0, a.1.clone())).collect(),
            u32::from(!may),
            1,
            PickValue::Gain,
            effect,
            vec![attackers[0].0],
        ) else {
            return Ok(());
        };
        self.clear_answer_log();
        let Some(&chosen) = pick.first() else { return Ok(()) };
        self.block_map.insert(blocker, smallvec::smallvec![chosen]);
        if !self.blocked_attackers.contains(&chosen) {
            self.blocked_attackers.push(chosen);
        }
        Ok(())
    }
}

impl GameState {
    /// `Effect::BlockUnblockedAttackersOfYou` (Noble Ox).
    pub(crate) fn block_all_unblocked(&mut self, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let me = ctx.controller;
        let Some(ox) = ctx.source.filter(|&id| self.battlefield_find(id).is_some()) else { return };
        let loose: Vec<CardId> = self
            .attacking
            .iter()
            .filter(|a| a.target == crate::game::types::AttackTarget::Player(me) && !self.blocked_attackers.contains(&a.attacker))
            .map(|a| a.attacker)
            .collect();
        for attacker in loose {
            self.add_block(ox, attacker);
            self.blocked_attackers.push(attacker);
            events.push(GameEvent::BlockerDeclared { blocker: ox, attacker });
        }
    }
}
