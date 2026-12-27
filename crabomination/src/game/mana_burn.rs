//! Yurlok of Scorch Thrash — "a player losing unspent mana causes that player
//! to lose that much life" (mana burn as a static, CR 500.4 / 106.4). Applied
//! by `empty_mana_pools_slow` from each pool's total before and after the
//! empty, so mana a converter keeps (Horizon Stone, Kruphix) isn't lost and
//! burns nothing.

use super::GameState;
use crate::card::CardId;
use crate::effect::{Effect, PlayerRef, Selector, Value};

impl GameState {
    /// The permanents that pay out for unspent mana (Mana Max), each with its controller.
    pub(crate) fn unspent_mana_watchers(&self) -> Vec<(CardId, usize)> {
        let watches = |sa: &crate::card::StaticAbility| {
            matches!(sa.effect, crate::effect::StaticEffect::UnspentManaBecomesOpponentsTreasure)
        };
        self.battlefield.iter().filter(|c| self.live_statics(c).iter().any(watches)).map(|c| (c.id, c.controller)).collect()
    }

    /// `p` lost unspent mana: each of `watchers` triggers.
    pub(crate) fn reward_unspent_mana(&mut self, p: usize, watchers: &[(CardId, usize)]) {
        for &(source, controller) in watchers {
            let treasure = std::sync::Arc::new(crabomination_base::tokens::treasure_token());
            let mint = |q| Effect::CreateToken { who: PlayerRef::Seat(q), count: Value::Const(1), definition: treasure.clone() };
            let effect = Effect::Seq(self.opponents_of(p).into_iter().map(mint).collect());
            self.push_pending_trigger(
                super::types::PendingTriggerPush {
                    source,
                    controller,
                    effect,
                    subject: None,
                    event_amount: 0,
                    mode: None,
                    intervening_if: None,
                    actor: Some(p),
                    from_mana_ability: false,
                    x_value: 0,
                    converged_value: 0,
                    mana_spent: 0,
                },
                None,
            );
        }
    }

    /// Each seat whose pool shrank loses the difference, as a life loss from
    /// `src` (so "whenever a player loses life" listeners see it); the
    /// resulting triggers wait for the next priority (CR 117.5).
    pub(crate) fn burn_unspent_mana(&mut self, src: CardId, ctrl: usize, before: &[u32]) {
        let lost: Vec<(usize, u32)> = before
            .iter()
            .enumerate()
            .filter_map(|(p, &b)| {
                let now = self.players.get(p)?.mana_pool.floating();
                (b > now && self.players[p].is_alive()).then_some((p, b - now))
            })
            .collect();
        if lost.is_empty() {
            return;
        }
        let ctx = crate::game::effects::EffectContext::for_ability(src, ctrl, None);
        let mut events = Vec::new();
        for (p, n) in lost {
            let loss = Effect::LoseLife {
                who: Selector::Player(PlayerRef::Seat(p)),
                amount: Value::Const(n.min(i32::MAX as u32) as i32),
            };
            if let Ok(mut evs) = self.resolve_effect_driven(&loss, &ctx) {
                events.append(&mut evs);
            }
        }
        // CR 704.3 — a seat the burn took to 0 loses before anyone gets
        // priority: the step-advance path hands priority straight out when
        // the loss triggered something (Valgavoth), so it never swept (an
        // Apex of Power's unspent ten, eight-seat audit pod seed 192001).
        self.check_state_based_actions_into(&mut events);
        self.dispatch_triggers_for_events(&events);
    }
}
