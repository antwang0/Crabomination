//! Token copies that enter combat: blocking (Mirror Match) or attacking
//! (Gyrus, Waker of Corpses).

use super::EffectContext;
use crate::card::CardId;
use crate::effect::{AttackingTokenCleanup, Effect, Selector};
use crate::game::GameState;
use crate::game::types::{AttackTarget, GameError, GameEvent};

impl GameState {
    /// Each copy is put onto the battlefield blocking its original; it was
    /// never declared a blocker, so no `BlockerDeclared` and no "whenever ~
    /// blocks" trigger (the blocking twin of CR 508.4).
    /// A creature attacking a teammate or another opponent is not "attacking
    /// you" (CR 506.3).
    pub(super) fn copy_attackers_as_blockers(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let attackers: Vec<_> = self
            .attacking
            .iter()
            .filter(|a| match a.target {
                AttackTarget::Player(p) => p == me,
                AttackTarget::Planeswalker(pw) => self.battlefield_find(pw).is_some_and(|c| c.controller == me),
                AttackTarget::Battle(_) => false,
            })
            .map(|a| a.attacker)
            .collect();
        // CR 111.1 — the multipliers apply, sized once (`mint_tokens_exact`).
        let (n_creature, n_other) = (self.scaled_token_count(me, 1, true), self.scaled_token_count(me, 1, false));
        for attacker in attackers {
            // CR 707.2 — the copiable values: no baked grant, no sticker.
            let Some(def) = self.battlefield_find(attacker).map(|c| c.copiable_definition()) else { continue };
            let n = if def.is_creature() { n_creature } else { n_other };
            // Every copy blocks.
            let minted = self.mint_tokens_exact(def, me, n, false, events);
            self.copy_faces_of(attacker, &minted);
            for token in minted {
                // A copy that isn't a creature (an animated land's) stays out of combat.
                if self.battlefield_find(token).is_some_and(|c| self.computed_is_creature(c)) {
                    self.add_block(token, attacker);
                } else {
                    continue;
                }
                if !self.blocked_attackers.contains(&attacker) {
                    self.blocked_attackers.push(attacker);
                }
                self.attacking_token_cleanup.push((token, AttackingTokenCleanup::ExileAtEndOfCombat));
            }
        }
        Ok(())
    }

    /// The words for a player, planeswalker or battle a prompt offers to attack.
    pub(super) fn attack_target_name(&self, t: AttackTarget) -> String {
        match t {
            AttackTarget::Player(p) => self.players[p].name.clone(),
            AttackTarget::Planeswalker(id) | AttackTarget::Battle(id) => {
                self.battlefield_find(id).map_or_else(String::new, |c| c.definition.name.to_string())
            }
        }
    }

    /// Gyrus's copy: a token copy of the card `source` names, put into the
    /// current combat tapped and attacking (CR 508.4 — never declared), and
    /// exiled (or, `sacrifice`, sacrificed — Phantom Steed) at end of combat.
    pub(super) fn token_copy_attacking_until_end_of_combat(
        &mut self,
        source: &Selector,
        sacrifice: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        // A chained copy exception must not reach an older token.
        self.last_created_token = None;
        if !self.combat_has_attackers() {
            return Ok(());
        }
        let me = ctx.controller;
        let Some((src, def)) = self
            .resolve_selector(source, ctx)
            .into_iter()
            .find_map(|e| e.as_card_id())
            .and_then(|id| self.source_choices(id))
            .map(|c| (c.id, c.copiable_definition()))
        else {
            return Ok(());
        };
        // CR 111.1 — the multipliers apply; every copy attacks.
        let minted = self.mint_tokens_scaled(def, me, 1, true, events);
        self.copy_faces_of(src, &minted);
        self.record_token_twins(&minted);
        let cleanup = if sacrifice {
            AttackingTokenCleanup::SacrificeByAtEndOfCombat(me as u8)
        } else {
            AttackingTokenCleanup::ExileAtEndOfCombat
        };
        self.last_created_token = minted.last().copied();
        // One that is no creature attacks nothing and still goes at end of combat (Phantom Steed's ruling).
        let (attackers, bystanders): (Vec<CardId>, Vec<CardId>) =
            minted.into_iter().partition(|&t| self.battlefield_find(t).is_some_and(|c| self.computed_is_creature(c)));
        self.attacking_token_cleanup.extend(bystanders.into_iter().map(|t| (t, cleanup)));
        // The step itself, for a pick to park: a parked `Noop` is dropped, and the token attacked nothing.
        let what = Selector::ExactObjects(attackers);
        let step = Effect::JoinCombatAttackingChosen { what: what.clone(), cleanup };
        self.join_combat_attacking_chosen(&what, cleanup, true, ctx, &step)
    }

    /// `Effect::TokenCopyTappedAttacking` — the token stays after combat and
    /// is `last_created_token` (every doubler twin) for a chained rider (Satya).
    pub(super) fn token_copy_tapped_attacking(
        &mut self,
        source: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        if !self.combat_has_attackers() {
            return Ok(());
        }
        let me = ctx.controller;
        let Some((src, def)) = self
            .resolve_selector(source, ctx)
            .into_iter()
            .find_map(|e| e.as_card_id())
            .and_then(|id| self.source_choices(id))
            .map(|c| (c.id, c.copiable_definition()))
        else {
            return Ok(());
        };
        let target = ctx
            .source
            .and_then(|src| self.attack_or_last_known(src))
            .or_else(|| self.default_hostile_opponent(me).map(AttackTarget::Player));
        let Some(target) = target else { return Ok(()) };
        // CR 111.1 — the multipliers apply; every copy attacks.
        let minted = self.mint_tokens_scaled(def, me, 1, true, events);
        self.copy_faces_of(src, &minted);
        self.record_token_twins(&minted);
        for token in minted {
            self.put_into_combat_attacking(token, target);
            self.last_created_token = Some(token);
        }
        Ok(())
    }
}
