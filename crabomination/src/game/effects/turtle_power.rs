//! Turtle Power! (TMC, Heroes in a Half Shell) primitives: Myriad's copies
//! with their own terms (Shredder, Shadow Master — non-legendary, sacrificed,
//! only off an attack on a player).

use super::EffectContext;
use crate::effect::AttackingTokenCleanup;
use crate::game::GameState;
use crate::game::types::{AttackTarget, GameEvent};

impl GameState {
    /// CR 702.116a's shape: for each opponent of the source's controller
    /// other than the one it attacks, a token copy of the source enters
    /// tapped and attacking that opponent, cleaned up by `cleanup`.
    /// `non_legendary` strips Legendary (CR 707.9b); `player_only` makes a
    /// source attacking a planeswalker or battle do nothing ("attacks a
    /// player"). No-op when the source isn't attacking. `optional` (myriad's
    /// "you may") declines a copy that runs away (CR 614.13) or would carry
    /// the board past the gate; a prompting controller is asked for each
    /// other copy, every ask before any mint (`effect` resumes the asks).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn copies_attack_each_other_opponent(
        &mut self,
        ctx: &EffectContext,
        effect: &crate::effect::Effect,
        non_legendary: bool,
        cleanup: AttackingTokenCleanup,
        player_only: bool,
        optional: bool,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(src) = ctx.source else { return };
        let Some(attacked) = self.attack_or_last_known(src) else { return };
        let defending = match attacked {
            AttackTarget::Player(p) => p,
            _ if player_only => return,
            t => self.defender_for(t).unwrap_or(usize::MAX),
        };
        let Some((ctrl, def)) = self.source_or_last_known(src).map(|c| (c.controller, c.copiable_definition())) else {
            return;
        };
        let def = if non_legendary {
            let mut d = (*def).clone();
            d.supertypes.retain(|s| *s != crate::card::Supertype::Legendary);
            std::sync::Arc::new(d)
        } else {
            def
        };
        // A seat that has left the game is no opponent (CR 800.4a).
        let mut opps = self.opponents_of(ctrl);
        opps.retain(|&q| q != defending);
        // CR 111.1 — each opponent's copy takes the token multipliers, sized
        // once (`mint_tokens_exact`); every copy attacks that opponent.
        let n = self.scaled_token_count(ctrl, 1, def.is_creature());
        // Auton Soldier as Bard, King of Dale: each myriad copy is one more
        // token doubler, and the second trigger minted 924 (5 seats 32191 game
        // 635). Projected from the doublings before this trigger, since its
        // copies are sized once (CR 614.16).
        let runaway = optional && self.token_copy_is_runaway_doubler(ctrl, src);
        let start = self.token_doubling_equivalents(ctrl);
        let w = self.battlefield_find(src).map_or(0, Self::token_multiplier_weight);
        let mut made = 0u32;
        let mut cursor = 0;
        let asks = optional && self.seat_prompts(ctrl);
        let mut accepted = Vec::with_capacity(opps.len());
        for opp in opps {
            if optional
                && (runaway
                    || start.saturating_add(made.saturating_add(n).saturating_mul(w)) >= crate::recommend::TOKEN_DOUBLER_CEILING
                    || self.battlefield.len() + (made + n) as usize > crate::recommend::BOARD_GATE)
            {
                continue;
            }
            // CR 702.116a — "you may create a token that's a copy … attacking
            // that player": the controller's choice per opponent.
            if asks {
                let prompt = format!("Myriad: create a copy attacking Player {}?", opp + 1);
                match self.ask_seat_bool(&mut cursor, ctrl, prompt, src, effect, crate::decision::OptionalKind::MayBody) {
                    None => return,
                    Some(false) => continue,
                    Some(true) => {}
                }
            }
            made = made.saturating_add(n);
            accepted.push(opp);
        }
        if asks {
            self.clear_answer_log();
        }
        for opp in accepted {
            // CR 702.116a — "that player or a planeswalker they control": the controller's choice for each.
            let mut open = vec![AttackTarget::Player(opp)];
            open.extend(
                self.battlefield
                    .iter()
                    .filter(|c| optional && c.controller == opp && self.computed_has_card_type(c, crate::card::CardType::Planeswalker))
                    .map(|c| AttackTarget::Planeswalker(c.id)),
            );
            for id in self.mint_tokens_exact(def.clone(), ctrl, n, true, events) {
                let names: Vec<String> = open.iter().map(|t| self.attack_target_name(*t)).collect();
                let i = self.person_picks_option(ctrl, Some(src), "What does the copy attack?", open.len(), || names).unwrap_or(0);
                if self.put_into_combat_attacking(id, open[i]) && cleanup != AttackingTokenCleanup::None {
                    self.attacking_token_cleanup.push((id, cleanup));
                }
            }
        }
    }
}
