//! Pods: an opponent's permanent whose static stops creatures attacking
//! (Peacekeeper's "Creatures can't attack") is the removal pick for a seat
//! it locks out. Ranked by power, a 1/1 Peacekeeper sat below every body:
//! six seats aimed their removal at Slurrk for 355 turns while no one could
//! attack (6 seats 32001 game 98). An attacker cap is one too: Silent Arbiter
//! held a 1,000-token board to one attacker a combat (FUZZ 32075 4 seats 588).
//! An opponent's draw clock (Divine Intervention) outranks both.

use crate::card::{CardId, CardInstance, Keyword, SelectionRequirement};
use crate::effect::{Effect, Selector, StaticEffect, Value, ZoneDest};
use crate::game::GameState;
use crate::game::types::Target;

/// An attack restriction a lock imposes ([`GameState::attack_lock_req`]).
#[derive(Clone, Copy)]
enum AttackLock<'a> {
    Grant(&'a SelectionRequirement),
    Cap(usize),
}

impl GameState {
    /// CR 508.1c — the attack restriction `c`'s live statics impose: a "can't
    /// attack" grant (`GrantKeyword { EachPermanent, CantAttack }`) or an
    /// attacker cap (Silent Arbiter, CR 506.4 / 508.1c).
    fn attack_lock_req<'a>(&self, c: &'a CardInstance) -> Option<AttackLock<'a>> {
        self.live_statics(c).iter().find_map(|s| match self.active_static(&s.effect, c) {
            Some(StaticEffect::GrantKeyword { applies_to: Selector::EachPermanent(req), keyword: Keyword::CantAttack }) => {
                Some(AttackLock::Grant(req))
            }
            Some(StaticEffect::MaxAttackersPerCombat(n)) => Some(AttackLock::Cap(*n as usize)),
            _ => None,
        })
    }

    /// Power of the creatures `seat` controls that `lock` keeps home: those
    /// its grant matches, or all but the `n` strongest under a cap.
    fn locked_power(&self, lock: &CardInstance, req: AttackLock<'_>, seat: usize) -> i64 {
        let powers = self
            .battlefield
            .iter()
            .filter(|o| o.controller == seat && self.computed_is_creature(o))
            .filter(|o| match req {
                AttackLock::Grant(r) => self.evaluate_requirement_static(r, &Target::Permanent(o.id), lock.controller, Some(lock.id)),
                AttackLock::Cap(_) => true,
            })
            .filter_map(|o| self.computed_permanent_on(o))
            .map(|cp| i64::from(cp.power.max(0)));
        match req {
            AttackLock::Grant(_) => powers.fold(0i64, |a, p| a.saturating_add(p)),
            AttackLock::Cap(n) => {
                let mut all: Vec<i64> = powers.collect();
                all.sort_unstable_by(|a, b| b.cmp(a));
                all.iter().skip(n).fold(0i64, |a, p| a.saturating_add(*p))
            }
        }
    }

    /// The opposing attack lock `ok` accepts that keeps the most of
    /// `seat`'s power home — only where `seat` is the seat it holds back most
    /// among its controller's opponents (a smaller board is glad of the
    /// lock). Pods only: a duel keeps its line.
    pub(crate) fn attack_lock_pick(&self, seat: usize, ok: impl Fn(&CardInstance) -> bool) -> Option<CardId> {
        if self.players.len() <= 2 {
            return None;
        }
        // CR 104.4a — "the game is a draw" ends it with no winner: removal
        // takes the clock first. No seat answered Divine Intervention, 3+ pod
        // draws a sweep (32062 8 seats 119, 32064 7 seats 722).
        let draws = |c: &CardInstance| {
            c.definition.triggered_abilities.iter().any(|t| t.effect.any_nested(&|e| matches!(e, Effect::GameIsADraw)))
        };
        if let Some(c) = self.battlefield.iter().find(|c| !self.same_team(c.controller, seat) && draws(c) && ok(c)) {
            return Some(c.id);
        }
        let mut best: Option<(i64, CardId)> = None;
        for c in self.battlefield.iter() {
            if self.same_team(c.controller, seat) {
                continue;
            }
            let Some(req) = self.attack_lock_req(c) else { continue };
            let mine = self.locked_power(c, req, seat);
            if mine <= 0 || best.is_some_and(|(b, _)| b >= mine) || !ok(c) {
                continue;
            }
            let outdone = self
                .living_seats()
                .filter(|&q| q != seat && q != c.controller && !self.same_team(q, c.controller))
                .any(|q| self.locked_power(c, req, q) > mine);
            if !outdone {
                best = Some((mine, c.id));
            }
        }
        best.map(|(_, id)| id)
    }

    /// [`Self::attack_lock_pick`] for the first target of `seat`'s own pending
    /// trigger, when that trigger removes what it targets.
    pub(crate) fn trigger_attack_lock_pick(&self, seat: usize, legal: &[Target]) -> Option<Target> {
        if self.players.len() <= 2 {
            return None;
        }
        let pd = self.pending_decision.as_ref()?;
        let crate::game::types::ResumeContext::TriggerTargetPick { pending, chooser, picked, .. } = &pd.resume else {
            return None;
        };
        if !picked.is_empty() || pending.controller != seat || chooser.is_some_and(|c| c != seat) {
            return None;
        }
        let view = pending.effect.targeting_view(pending.mode);
        if view.prefers_friendly_target() {
            return None;
        }
        self.attack_lock_pick(seat, |c| legal.contains(&Target::Permanent(c.id)) && self.effect_removes_permanent(seat, view, c))
            .map(Target::Permanent)
    }

    /// [`Self::removal_floods_board`] for a pending removal trigger of
    /// `seat`'s: `legal` without the flooding victims, while one is left.
    pub(crate) fn trigger_flood_trim(&self, seat: usize, legal: &[Target]) -> Option<Vec<Target>> {
        if self.players.len() <= 2 {
            return None;
        }
        let pd = self.pending_decision.as_ref()?;
        let crate::game::types::ResumeContext::TriggerTargetPick { pending, chooser, .. } = &pd.resume else {
            return None;
        };
        if pending.controller != seat || chooser.is_some_and(|c| c != seat) {
            return None;
        }
        let view = pending.effect.targeting_view(pending.mode);
        if view.prefers_friendly_target() {
            return None;
        }
        let kept: Vec<Target> = legal
            .iter()
            .filter(|t| !matches!(t, Target::Permanent(id) if self.removal_floods_board(seat, view, *id)))
            .cloned()
            .collect();
        (!kept.is_empty() && kept.len() < legal.len()).then_some(kept)
    }

    /// Pods, CR 603.10a — `eff` removing `victim` hands its controller leave
    /// mints past [`crate::recommend::BOARD_GATE`]: Ertai Resurrected's kill of
    /// a counter-laden Roadkill Rodney under The Ooze and Doubling Season made
    /// 984 Mutagens (5 seats 32144 game 1675). Such a victim is the last pick.
    pub(crate) fn removal_floods_board(&self, seat: usize, eff: &Effect, victim: CardId) -> bool {
        if self.players.len() <= 2 {
            return false;
        }
        let Some(c) = self.battlefield_find(victim) else { return false };
        if c.controller == seat || !self.effect_removes_permanent(seat, eff, c) {
            return false;
        }
        let room = crate::recommend::BOARD_GATE as i64 - self.battlefield.len() as i64 - self.pending_stack_tokens();
        self.sacrifice_token_estimate(c.controller, victim) > room
    }

    /// Does `eff`, cast by `seat`, take `c` off the battlefield — destroyed,
    /// exiled, moved to another zone, dealt damage at least its toughness
    /// (a bite or fight by `seat`'s biggest creature), or shrunk to 0?
    pub(crate) fn effect_removes_permanent(&self, seat: usize, eff: &Effect, c: &CardInstance) -> bool {
        let toughness = self.computed_permanent_on(c).map_or(i32::MAX, |cp| cp.toughness - c.damage as i32);
        let biggest = || {
            self.battlefield
                .iter()
                .filter(|o| o.controller == seat && self.computed_is_creature(o))
                .filter_map(|o| self.computed_permanent_on(o).map(|cp| cp.power))
                .max()
                .unwrap_or(0)
        };
        eff.any_nested(&|e| match e {
            Effect::Destroy { .. }
            | Effect::DestroyNoRegen { .. }
            | Effect::Exile { .. }
            | Effect::ExileUntilSourceLeaves { .. }
            | Effect::ExileUntilAnchorLeaves { .. }
            | Effect::ExileWithSource { .. } => true,
            Effect::Move { to, .. } => !matches!(to, ZoneDest::Battlefield { .. } | ZoneDest::BattlefieldAttached { .. }),
            Effect::DealDamage { amount: Value::Const(n), .. } => *n >= toughness,
            // CR 704.5f — a -X/-X that leaves no toughness (Dead Weight, Last Gasp).
            Effect::PumpPT { toughness: Value::Const(n), .. } => *n < 0 && n.saturating_add(toughness) <= 0,
            Effect::SetBasePT { toughness: Value::Const(n), .. } => *n <= 0,
            Effect::DealDamageEqualToPower { .. } | Effect::Fight { .. } => biggest() >= toughness,
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::catalog;
    use crate::game::types::{GameAction, Target, TurnStep};
    use crate::server::bot::{Bot, EvalWeights, HeuristicBot};

    /// CR 508.1c — at a three-seat table the bot with an attacking board
    /// kills the opponent's Peacekeeper, not the other opponent's bigger
    /// Serra Angel: the lock stops every attack it could make. The Angel's
    /// seat, whose board is the smaller, is glad of the lock.
    #[test]
    fn a_pod_seat_kills_the_peacekeeper_that_locks_its_attack() {
        for w in [EvalWeights::default(), EvalWeights::baseline()] {
            let mut g = crate::game::multi_player_game(3);
            g.active_player_idx = 0;
            g.step = TurnStep::PreCombatMain;
            for _ in 0..3 {
                let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
                g.battlefield_find_mut(b).unwrap().summoning_sick = false;
            }
            let keeper = g.add_card_to_battlefield(1, catalog::peacekeeper());
            g.add_card_to_battlefield(2, catalog::serra_angel());
            let murder = g.add_card_to_hand(0, catalog::murder());
            g.players[0].mana_pool.add(crate::mana::Color::Black, 3);
            g.priority.player_with_priority = 0;
            let fx = g.find_card_anywhere(murder).unwrap().definition.effect.clone();
            assert_eq!(g.auto_target_for_effect(&fx, 0), Some(Target::Permanent(keeper)), "the engine pick");
            let action = HeuristicBot::with_weights(w).next_action(&g, 0);
            assert!(
                matches!(action, Some(GameAction::CastSpell { card_id, target: Some(Target::Permanent(t)), .. })
                    if card_id == murder && t == keeper),
                "{action:?}"
            );
            assert_eq!(g.attack_lock_pick(2, |_| true), None, "the smaller board keeps the lock");
        }
    }

    /// CR 104.4a — an opponent's Divine Intervention is the removal pick over
    /// any body: its last counter makes the game a draw.
    #[test]
    fn a_pod_seat_removes_a_draw_clock_first() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(1, catalog::serra_angel());
        g.add_card_to_battlefield(2, catalog::serra_angel());
        let clock = g.add_card_to_battlefield(2, catalog::divine_intervention());
        let fx = catalog::vindicate().effect;
        assert_eq!(g.auto_target_for_effect(&fx, 0), Some(Target::Permanent(clock)));
        assert_eq!(g.attack_lock_pick(2, |_| true), None, "its own clock");
    }

    /// CR 603.10a — removal passes over a creature whose leave mints would
    /// flood the board (The Ooze's Mutagen per counter under Doubling Season)
    /// for the next body, and still takes it when nothing else is legal.
    #[test]
    fn a_pod_seat_does_not_kill_a_counter_hoard_under_the_ooze() {
        let mut g = crate::game::multi_player_game(4);
        let hoard = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.battlefield_find_mut(hoard).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 500);
        g.add_card_to_battlefield(1, catalog::the_ooze());
        g.add_card_to_battlefield(1, catalog::doubling_season());
        let fx = catalog::murder().effect;
        assert_eq!(g.auto_target_for_effect(&fx, 0), Some(Target::Permanent(hoard)), "the only creature");
        let angel = g.add_card_to_battlefield(2, catalog::serra_angel());
        assert_eq!(g.auto_target_for_effect(&fx, 0), Some(Target::Permanent(angel)));
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        let murder = g.add_card_to_hand(0, catalog::murder());
        g.players[0].mana_pool.add(crate::mana::Color::Black, 3);
        g.priority.player_with_priority = 0;
        let action = HeuristicBot::with_weights(EvalWeights::default()).next_action(&g, 0);
        assert!(
            !matches!(action, Some(GameAction::CastSpell { card_id, target: Some(Target::Permanent(t)), .. })
                if card_id == murder && t == hoard),
            "{action:?}"
        );
        let mut duel = crate::game::multi_player_game(2);
        let hoard = duel.add_card_to_battlefield(1, catalog::grizzly_bears());
        duel.battlefield_find_mut(hoard).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 500);
        duel.add_card_to_battlefield(1, catalog::the_ooze());
        assert!(!duel.removal_floods_board(0, &fx, hoard), "a duel's pick is untouched");
    }

    /// CR 508.1c — an attacker cap is a lock too: Silent Arbiter held a
    /// 1,000-token board to one attacker a combat while its Jacked Rabbit's
    /// attacks grew the board to the cap (FUZZ 32075 4 seats game 588).
    #[test]
    fn a_pod_seat_kills_the_silent_arbiter_that_caps_its_attack() {
        let mut g = crate::game::multi_player_game(3);
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::grizzly_bears());
        }
        let arbiter = g.add_card_to_battlefield(1, catalog::silent_arbiter());
        g.add_card_to_battlefield(2, catalog::serra_angel());
        assert_eq!(g.attack_lock_pick(0, |_| true), Some(arbiter), "two Bears stay home");
        assert_eq!(g.attack_lock_pick(2, |_| true), None, "one Angel attacks anyway");
    }

    /// A bite counts as removal when the seat's biggest creature kills the
    /// lock: Stump Stomp's second target is the Peacekeeper.
    #[test]
    fn a_pod_bite_takes_the_peacekeeper() {
        let mut g = crate::game::multi_player_game(3);
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::grizzly_bears());
        }
        let keeper = g.add_card_to_battlefield(1, catalog::peacekeeper());
        g.add_card_to_battlefield(2, catalog::serra_angel());
        let fx = catalog::stump_stomp().effect;
        let (_, extra) = g.auto_targets_for_effect_all_slots_x(&fx, 0, None, false, None, None);
        assert_eq!(extra.first(), Some(&Target::Permanent(keeper)));
    }

    /// CR 704.5f — a -X/-X that kills is removal too: Disfigure takes the
    /// 1/1 Peacekeeper, not the other seat's Bears (hundred-forty-sixth's gap).
    #[test]
    fn a_pod_shrink_takes_the_peacekeeper() {
        let mut g = crate::game::multi_player_game(3);
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::grizzly_bears());
        }
        let keeper = g.add_card_to_battlefield(1, catalog::peacekeeper());
        g.add_card_to_battlefield(2, catalog::grizzly_bears());
        let angel = g.add_card_to_battlefield(2, catalog::serra_angel());
        let fx = catalog::disfigure().effect;
        assert_eq!(g.attack_lock_pick(0, |c| g.effect_removes_permanent(0, &fx, c)), Some(keeper));
        assert_eq!(g.auto_target_for_effect(&fx, 0), Some(Target::Permanent(keeper)), "not the Bears");
        let c = g.battlefield_find(angel).unwrap().clone();
        assert!(!g.effect_removes_permanent(0, &fx, &c), "a 4/4 survives -2/-2");
    }

    /// The same pick for a prompting seat's removal trigger (Ravenous
    /// Chupacabra's "destroy target creature an opponent controls").
    #[test]
    fn a_pod_removal_trigger_takes_the_peacekeeper() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::grizzly_bears());
        }
        let keeper = g.add_card_to_battlefield(1, catalog::peacekeeper());
        g.add_card_to_battlefield(2, catalog::serra_angel());
        let chupa = g.add_card_to_hand(0, catalog::ravenous_chupacabra());
        g.players[0].mana_pool.add(crate::mana::Color::Black, 4);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id: chupa, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        g.resolve_top_of_stack().unwrap();
        let pending = g.pending_decision.clone().expect("the Chupacabra asks for its target");
        let answer = crate::server::bot::decide_pending_policy(&g, 0, &EvalWeights::baseline(), &pending.decision, true);
        assert_eq!(answer, crate::decision::DecisionAnswer::Target(Target::Permanent(keeper)), "{:?}", pending.decision);
    }
}
