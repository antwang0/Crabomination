//! Reselecting what an attacking creature attacks (Misleading Signpost).
//!
//! Its own module rather than another arm body in `effects/mod.rs`.

use super::EffectContext;
use crate::effect::{Effect, Selector};
use crate::game::GameState;
use crate::game::types::AttackTarget;

impl GameState {
    /// "You may reselect which player or permanent [what] is attacking."
    /// The new choice must be something the creature could attack — an
    /// opponent of its controller, or a planeswalker one controls (CR
    /// 508.1b) — but restrictions and costs are ignored and nothing
    /// triggers (the rulings). The chooser is `ctx.controller`; a headless
    /// seat takes the first option, so the list opens with the targets it
    /// would rather see hit (its ranked hostile opponent first, never
    /// itself), then "keep", then its own player and planeswalkers.
    pub(crate) fn reselect_attack_target(&mut self, what: &Selector, players_only: bool, ctx: &EffectContext, effect: &Effect) {
        let Some(attacker) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id())
        else {
            return;
        };
        let Some(slot) = self.attacking.iter().position(|a| a.attacker == attacker) else { return };
        let Some(owner) = self.battlefield_find(attacker).map(|c| c.controller) else { return };
        let chooser = ctx.controller;
        let current = self.attacking[slot].target;

        let mut seats = self.opponents_of(owner);
        let hostile = self.default_hostile_opponent(chooser);
        // Ranked: the chooser's hostile opponent, then seat order; the chooser last.
        seats.sort_by_key(|&s| (s == chooser, Some(s) != hostile, s));
        let mut theirs: Vec<(AttackTarget, String)> = Vec::new();
        let mut mine: Vec<(AttackTarget, String)> = Vec::new();
        for s in seats {
            let bucket = if s == chooser { &mut mine } else { &mut theirs };
            bucket.push((AttackTarget::Player(s), format!("Player {}", s + 1)));
            for pw in self.battlefield.iter().filter(|c| {
                !players_only && c.controller == s && self.computed_has_card_type(c, crate::card::CardType::Planeswalker)
            }) {
                bucket.push((AttackTarget::Planeswalker(pw.id), pw.definition.name.to_string()));
            }
            // "Which player or permanent": a battle it protects too.
            for b in self.battlefield.iter().filter(|c| !players_only && c.definition.is_battle() && c.protected_by == Some(s)) {
                bucket.push((AttackTarget::Battle(b.id), b.definition.name.to_string()));
            }
        }
        theirs.retain(|(t, _)| *t != current);
        mine.retain(|(t, _)| *t != current);
        if theirs.is_empty() && mine.is_empty() {
            return;
        }
        let keep = theirs.len();
        let mut options: Vec<(Option<AttackTarget>, String)> =
            theirs.into_iter().map(|(t, n)| (Some(t), n)).collect();
        options.push((None, "Keep its attack".to_string()));
        options.extend(mine.into_iter().map(|(t, n)| (Some(t), n)));
        debug_assert!(options[keep].0.is_none());

        let mut cursor = 0;
        let labels = options.iter().map(|(_, n)| n.clone()).collect();
        let Some(idx) = self.ask_seat_option(
            &mut cursor,
            chooser,
            "Reselect what it attacks?".to_string(),
            ctx.source.unwrap_or(attacker),
            labels,
            effect,
        ) else {
            return;
        };
        self.clear_answer_log();
        if let Some((Some(target), _)) = options.into_iter().nth(idx)
            && let Some(a) = self.attacking.get_mut(slot)
        {
            a.target = target;
        }
    }

    /// `Effect::TargetAttackersNowAttackTargetPlayer` (Portal Manipulator): each
    /// targeted creature still attacking, controlled by an opponent of the
    /// targeted player, now attacks that player. Not a new attack (no costs,
    /// restrictions or attack triggers). CR 608.2b — illegal targets are skipped.
    pub(crate) fn target_attackers_now_attack_target_player(&mut self, ctx: &EffectContext) {
        let Some(p) = ctx.targets.iter().find_map(|t| match t {
            crate::game::types::Target::Player(p) => Some(*p),
            _ => None,
        }) else {
            return;
        };
        if !self.players.get(p).is_some_and(|x| x.is_alive()) {
            return;
        }
        for t in &ctx.targets {
            let crate::game::types::Target::Permanent(id) = t else { continue };
            let Some(ctrl) = self.battlefield_find(*id).map(|c| c.controller) else { continue };
            if self.same_team(ctrl, p) {
                continue;
            }
            if let Some(a) = self.attacking.iter_mut().find(|a| a.attacker == *id) {
                a.target = AttackTarget::Player(p);
            }
        }
    }

    /// Portal Manipulator's targets, picked together (CR 601.2c): the player
    /// who can take the most of the attacks on `me` or its planeswalkers (ties:
    /// most life, then seat), then those attackers. `None` for any other effect.
    pub(crate) fn portal_redirect_pick(&self, eff: &Effect, me: usize) -> Option<Vec<crate::game::types::Target>> {
        use crate::game::types::Target;
        let Effect::Seq(parts) = eff else { return None };
        if !matches!(parts.last(), Some(Effect::TargetAttackersNowAttackTargetPlayer)) {
            return None;
        }
        let on_me: Vec<(crate::card::CardId, usize)> = self
            .attacking
            .iter()
            .filter(|a| match a.target {
                AttackTarget::Player(q) => q == me,
                AttackTarget::Planeswalker(c) | AttackTarget::Battle(c) => {
                    self.battlefield_find(c).is_some_and(|x| x.controller == me)
                }
            })
            .filter(|a| self.check_target_legality(&Target::Permanent(a.attacker), me).is_ok())
            .filter_map(|a| self.battlefield_find(a.attacker).map(|c| (a.attacker, c.controller)))
            .collect();
        let takes = |p: usize| on_me.iter().filter(|(_, c)| !self.same_team(*c, p)).count();
        let legal_player = |p: usize| {
            p != me && self.players[p].is_alive() && self.check_target_legality(&Target::Player(p), me).is_ok()
        };
        let best = (0..self.players.len())
            .filter(|&p| legal_player(p))
            .max_by_key(|&p| (takes(p), self.players[p].life, std::cmp::Reverse(p)));
        // No other player can be named: the slot is left to the generic walk.
        let p = best?;
        let mut picks = vec![Target::Player(p)];
        picks.extend(on_me.iter().filter(|(_, c)| !self.same_team(*c, p)).map(|(id, _)| Target::Permanent(*id)));
        Some(picks)
    }

    /// "Two target players exchange life totals" (Axis of Mortality, Profane Transfusion): `me` with the
    /// opponent who has the most, or, with nobody ahead, two opponents. Pods.
    pub(crate) fn life_swap_pick(&self, eff: &Effect, me: usize) -> Option<Vec<crate::game::types::Target>> {
        use crate::effect::Selector;
        use crate::game::types::Target;
        let two = |e: &Effect| {
            matches!(e, Effect::ExchangeLifeTotals { a: Selector::TargetFiltered { slot: 0, .. }, b: Selector::TargetFiltered { slot: 1, .. } })
        };
        if self.players.len() == 2 || !eff.any_nested(&two) {
            return None;
        }
        let mut foes: Vec<usize> =
            self.opponents_of(me).into_iter().filter(|&p| self.check_target_legality(&Target::Player(p), me).is_ok()).collect();
        foes.sort_by_key(|&p| std::cmp::Reverse(self.players[p].life));
        let &most = foes.first()?;
        let other = if self.players[most].life > self.players[me].life || foes.len() < 2 { me } else { *foes.last()? };
        Some(vec![Target::Player(other), Target::Player(most)])
    }
}
