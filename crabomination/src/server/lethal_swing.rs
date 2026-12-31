//! Pods: a swing that kills an opponent through every chump block goes to
//! combat before the precombat main's casts and sinks. A 20-spell precombat
//! chain under Panharmonicon + Belladonna Took spent a 3-seat pod's whole
//! action budget with the opponent at 2 life (31941 game 528).

use crate::card::{CardInstance, Keyword};
use crate::game::{AttackTarget, GameAction, GameState, TurnStep};

/// `seat` is in its precombat main with an empty stack and the greedy
/// declaration ([`super::bot::pick_attacks`]) kills some opponent even if
/// each of that opponent's untapped creatures chumps a different attacker,
/// biggest first. Pods only (a duel keeps its recorded line).
pub(super) fn lethal_swing_first(state: &GameState, seat: usize) -> bool {
    if state.players.len() <= 2
        || !state.on_active_team(seat)
        || state.step != TurnStep::PreCombatMain
        || !state.stack.is_empty()
    {
        return false;
    }
    // Cheap prefilter: the seat's whole untapped team can't reach the
    // lowest living opponent's life.
    let reach: i64 = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && !c.tapped && state.computed_is_creature(c))
        .map(|c| i64::from(strike(state, c)))
        .sum();
    let floor = (0..state.players.len())
        .filter(|&q| q != seat && state.players[q].is_alive() && !state.same_team(seat, q))
        .map(|q| i64::from(state.effective_life(q)))
        .min();
    if floor.is_none_or(|f| reach < f) {
        return false;
    }
    let attacks = super::bot::pick_attacks(state, seat);
    let mut defenders: smallvec::SmallVec<[usize; 8]> =
        attacks.iter().filter_map(|a| if let AttackTarget::Player(d) = a.target { Some(d) } else { None }).collect();
    defenders.sort_unstable();
    defenders.dedup();
    defenders.into_iter().any(|d| {
        if state.player_cant_lose_game(d) || !state.players.get(d).is_some_and(|p| p.is_alive()) {
            return false;
        }
        let now_has = |c: &CardInstance, k: &Keyword| state.computed_permanent(c.id).is_some_and(|cp| cp.keywords().contains(k));
        let (sure, mut hits): (Vec<(bool, i64)>, Vec<(bool, i64)>) = attacks
            .iter()
            .filter(|a| a.target == AttackTarget::Player(d))
            .filter_map(|a| state.battlefield.find_by_id(a.attacker))
            .filter(|c| !c.has_keyword(&Keyword::Infect) && !state.combat_damage_prevented_for_dealer(c.id))
            .map(|c| (now_has(c, &Keyword::Unblockable), i64::from(strike(state, c))))
            .partition(|&(unblockable, _)| unblockable);
        hits.sort_unstable_by(|a, b| b.cmp(a));
        let chumps = state
            .battlefield
            .iter()
            .filter(|c| {
                state.same_team(c.controller, d)
                    && !now_has(c, &Keyword::CantBlock)
                    && state.blocker_self_block(c, state.computed_permanent_on(c).as_deref()).is_none()
            })
            .count();
        let through: i64 = sure.iter().chain(hits.iter().skip(chumps)).map(|&(_, hit)| hit).sum();
        through > 0 && through >= i64::from(state.effective_life(d))
    })
}

/// Pods: a team pump ("creatures you control get +X/+X until end of turn"), or what takes the blockers away (Magmatic Chasm,
/// Bond of Discipline) or makes the damage twice what it was (Cleaver Riot), on
/// a permanent or a hand card that turns the precombat swing lethal through
/// every chump ([`lethal_swing_first`] on the settled state). A seat on 299
/// Foods held Night of the Sweets' Revenge for 67 turns against one opponent
/// at 104 life and grew to the board cap (32245 7 seats game 1526).
pub(super) fn pick_pump_swing(state: &GameState, seat: usize, w: &super::bot::EvalWeights) -> Option<GameAction> {
    use crate::effect::{Duration, Effect, Selector};
    if state.players.len() <= 2
        || !state.on_active_team(seat)
        || state.step != TurnStep::PreCombatMain
        || !state.stack.is_empty()
    {
        return None;
    }
    let team_pump = |e: &Effect| {
        e.any_nested(&|e| match e {
            Effect::PumpPT { what: Selector::EachPermanent(_), duration: Duration::EndOfTurn, .. } | Effect::Tap { .. } => true,
            Effect::GrantKeyword { keyword, .. } => {
                matches!(keyword, Keyword::CantBlock | Keyword::Unblockable | Keyword::DoubleStrike)
            }
            Effect::MatchingCantBlockThisTurn { .. } => true,
            _ => false,
        })
    };
    let aims = |e: &Effect, id| {
        if e.requires_target() { state.auto_targets_for_effect_all_slots_sourced(e, seat, None, Some(id)) } else { (None, vec![]) }
    };
    let mut candidates: smallvec::SmallVec<[GameAction; 2]> = smallvec::SmallVec::new();
    for c in state.battlefield.iter().filter(|c| c.controller == seat) {
        for (i, a) in c.definition.activated_abilities.iter().enumerate() {
            if team_pump(&a.effect) {
                let (target, additional_targets) = aims(&a.effect, c.id);
                candidates.push(GameAction::ActivateAbility {
                    card_id: c.id,
                    ability_index: i,
                    target,
                    additional_targets,
                    x_value: None,
                    mode: None,
                });
            }
        }
    }
    for c in state.players[seat].hand.iter().filter(|c| team_pump(&c.definition.effect)) {
        let (target, additional_targets) = aims(&c.definition.effect, c.id);
        candidates.push(GameAction::CastSpell {
            card_id: c.id,
            target,
            additional_targets,
            mode: None,
            x_value: None,
        });
    }
    if candidates.is_empty() || !state.battlefield.iter().any(|c| c.controller == seat && !c.tapped && state.computed_is_creature(c)) {
        return None;
    }
    candidates.into_iter().find(|a| {
        state.would_accept(a.clone())
            && super::bot::settle_to_quiescence(state, a, None, w).is_some_and(|g| lethal_swing_first(&g, seat))
    })
}

/// `c`'s combat damage, at most: computed power, twice with double strike.
fn strike(state: &GameState, c: &CardInstance) -> i32 {
    let power = state.computed_permanent(c.id).map_or(0, |cp| cp.power).max(0);
    if state.computed_permanent(c.id).is_some_and(|cp| cp.keywords().contains(&Keyword::DoubleStrike)) { power.saturating_mul(2) } else { power }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::multi_player_game;
    use crate::server::bot::{Bot, HeuristicBot};

    /// Bug fix (31941 3 seats game 528): with an opponent dead to the swing
    /// through every chump, the seat goes to combat before its main-phase
    /// plays; one chump too many and it plays its land as before.
    #[test]
    fn a_pod_seat_swings_before_casting_when_the_swing_is_lethal_through_chumps() {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.players[1].life = 4;
        for _ in 0..3 {
            let b = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
            g.clear_sickness(b);
        }
        g.add_card_to_hand(0, crate::catalog::forest());
        g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        assert!(lethal_swing_first(&g, 0), "3 bears into 1 chump: 4 through, at 4 life");
        assert!(matches!(HeuristicBot::new().next_action(&g, 0), Some(GameAction::PassPriority)));
        g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        assert!(!lethal_swing_first(&g, 0), "two chumps leave 2 through");
        assert!(matches!(HeuristicBot::new().next_action(&g, 0), Some(GameAction::PlayLand(_))));
    }

    /// Bug fix (32245 7 seats game 1526): Night of the Sweets' Revenge's
    /// sacrifice turns three Bears into 9/9s through one chump at 10 life,
    /// paid off the Foods it makes tap for {G}; at 30 life it stays put.
    #[test]
    fn a_pod_seat_pumps_its_team_when_the_pump_makes_the_swing_lethal() {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.players[1].life = 10;
        g.players[2].life = 30;
        for _ in 0..3 {
            let b = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
            g.clear_sickness(b);
        }
        let night = g.add_card_to_battlefield(0, crate::catalog::night_of_the_sweets_revenge());
        for _ in 0..7 {
            g.add_token_to_battlefield(0, &crabomination_base::tokens::food_token());
        }
        g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        let w = crate::server::bot::EvalWeights::default();
        assert!(!lethal_swing_first(&g, 0), "4 through at 10 life");
        let a = pick_pump_swing(&g, 0, &w);
        assert!(matches!(a, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == night), "{a:?}");
        let step = HeuristicBot::new().next_action(&g, 0);
        assert!(matches!(step, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == night), "{step:?}");
        g.players[1].life = 30;
        assert!(pick_pump_swing(&g, 0, &w).is_none(), "18 through at 30 life");
    }
}
