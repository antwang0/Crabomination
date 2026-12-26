//! Mystic Barrier (CR 508.1a): "When this enchantment enters and at the
//! beginning of your upkeep, choose left or right. Each player may attack only
//! the nearest opponent in the last chosen direction and planeswalkers
//! controlled by that opponent." The restriction rides the CR 803 attack-
//! left / attack-right walk (`attack_left_right_defender`), so the engine's
//! declaration gate and the bot's `attackable_players_for` read one answer.
//! Unlike the variant rule it skips dead seats and teammates: the *nearest*
//! opponent, not the adjacent seat.

use crate::effect::StaticEffect;
use crate::game::GameState;
use crate::game::effects::EffectContext;

impl GameState {
    /// The step of the most recently entered Barrier's choice: +1 (left, the
    /// next seat) or -1 (right). `None` at two seats, where the nearest
    /// opponent in either direction is the only one.
    fn barrier_step(&self) -> Option<isize> {
        if self.players.len() <= 2 {
            return None;
        }
        self.battlefield
            .iter()
            .rev()
            .find(|c| {
                self.live_statics(c)
                    .iter()
                    .any(|sa| matches!(sa.effect, StaticEffect::AttackOnlyNearestOpponentInChosenDirection))
            })
            .map(|c| if c.modes_chosen.first() == Some(&1) { -1 } else { 1 })
            .or(self.temporary_attack_direction.map(|(step, _)| step as isize))
    }

    /// The only seat the active player may attack under a Barrier:
    /// `Some(Some(seat))`, `Some(None)` when no opponent is left, `None` with
    /// no Barrier out.
    pub(crate) fn barrier_defender(&self) -> Option<Option<usize>> {
        let step = self.barrier_step()?;
        let n = self.players.len() as isize;
        let me = self.active_player_idx;
        Some((1..n).map(|k| (me as isize + step * k).rem_euclid(n) as usize).find(|&s| {
            self.players[s].is_alive() && !self.same_team(me, s)
        }))
    }

    /// `Effect::ChooseAttackDirection` — the controller picks left (mode 0)
    /// or right (mode 1); the pick is stamped on the source. A prompting seat
    /// can't be asked here (it runs as the Barrier enters): its pick is
    /// [`attack_direction_pick`](Self::attack_direction_pick).
    pub(super) fn choose_attack_direction(&mut self, ctx: &EffectContext) {
        use crate::decision::{Decision, DecisionAnswer};
        let Some(source) = ctx.source else { return };
        let pick = if let Some(i) = self.person_picks_direction(ctx) {
            i as u8
        } else if self.seat_prompts(ctx.controller) {
            self.attack_direction_pick(ctx.controller)
        } else {
            match self.decider.decide(&Decision::ChooseMode {
                source,
                num_modes: 2,
                mode_texts: vec!["Left".into(), "Right".into()],
            }) {
                DecisionAnswer::Mode(1) => 1u8,
                _ => 0u8,
            }
        };
        if let Some(c) = self.battlefield_find_mut(source) {
            c.modes_chosen = vec![pick];
        }
    }

    /// A person's own left (0) or right (1).
    pub(crate) fn person_picks_direction(&mut self, ctx: &EffectContext) -> Option<usize> {
        self.person_picks_option(ctx.controller, ctx.source, "Left or right?", 2, || vec!["Left".into(), "Right".into()])
    }

    /// A prompting seat's left (0) / right (1) pick: the direction whose
    /// attacker into `seat` (the nearest opponent the other way) has less
    /// creature power, then the one whose target has less life; left on a
    /// tie, so two seats keep the old answer.
    pub(crate) fn attack_direction_pick(&self, seat: usize) -> u8 {
        let n = self.players.len() as isize;
        let nearest = |step: isize| {
            (1..n).map(|k| (seat as isize + step * k).rem_euclid(n) as usize).find(|&s| {
                self.players[s].is_alive() && !self.same_team(seat, s)
            })
        };
        let power = |p: Option<usize>| -> i32 {
            let Some(p) = p else { return 0 };
            self.battlefield
                .iter()
                .filter(|c| c.controller == p)
                .filter_map(|c| self.computed_permanent_on(c))
                .filter(|cp| cp.card_types().contains(&crate::card::CardType::Creature))
                .map(|cp| cp.power.clamp(0, 1_000))
                .fold(0, i32::saturating_add)
        };
        let life = |p: Option<usize>| p.map_or(i32::MAX, |p| self.players[p].life);
        let score = |step: isize| (power(nearest(-step)), life(nearest(step)));
        if score(-1) < score(1) { 1 } else { 0 }
    }
}
