//! A repeatable chip at a player — Theater of Horrors' "{3}{R}: 1 damage to
//! target opponent", Chandra, Fire of Kaladesh's "{T}: 1 damage to target
//! player" — was never activated in a 6-seat census (seed 1270001): the
//! removal ping only aims at a face when the shot is lethal. At an opponent's
//! end step the mana and the tap are spare (both come back at the untap), so
//! a pod bot now spends them on the lowest-life opponent. An untargeted chip
//! at each opponent (Blisterspit Gremlin, four apiece under Ojer Axonil) is
//! spent the same way. Commander games only, so two-player play is unchanged.

use crate::card::CounterType;
use crate::effect::{ActivatedAbility, Effect, PlayerRef, Predicate, Selector};
use crate::game::GameState;
use crate::game::types::{GameAction, Target};

use super::bot::{EvalWeights, settle_to_quiescence};

/// Damage or life loss aimed at the ability's target (`Some(true)`) or at players as a group, alone or leading a
/// sequence (Chandra's transform check follows it). How much is read off the outcome (Sif's Spearmaster, Runebound Wolf).
fn chips(e: &Effect) -> Option<bool> {
    let who = match e {
        Effect::DealDamage { to: who, .. } | Effect::LoseLife { who, .. } | Effect::Drain { from: who, .. } | Effect::DrainLifeLost { from: who, .. } => who,
        Effect::Seq(v) => return v.first().and_then(chips),
        _ => return None,
    };
    match who {
        Selector::Target(_) | Selector::TargetFiltered { .. } | Selector::Player(PlayerRef::Target(0)) => Some(true),
        Selector::Player(PlayerRef::EachOpponent | PlayerRef::EachOtherPlayer | PlayerRef::EachPlayer) => Some(false),
        _ => None,
    }
}

/// What the ping before `seat`'s own turn may cost besides: taps of others, which untap at once, energy, and counters
/// that are no part of a body.
fn costs_what_comes_back(ab: &ActivatedAbility) -> bool {
    let plain = ActivatedAbility {
        tap_others_cost: None,
        tap_other_filter: None,
        tap_n_filter: None,
        energy_cost: 0,
        remove_counter_cost: None,
        tap_cost: true,
        ..ab.clone()
    };
    costs_only_mana(&plain)
        && !matches!(ab.remove_counter_cost, Some((CounterType::PlusOnePlusOne, _)))
        // A free one would be taken every priority; these run out.
        && (costs_only_mana(ab) || ab.tap_others_cost.is_some() || ab.tap_other_filter.is_some() || ab.tap_n_filter.is_some() || ab.energy_cost > 0 || ab.remove_counter_cost.is_some())
}

/// A repeatable ability whose whole cost is mana and/or {T} — spare at an
/// opponent's end step, since both come back at the untap.
pub(super) fn costs_only_mana(ab: &crate::effect::ActivatedAbility) -> bool {
    !ab.sac_cost
        && ab.sac_other_filter.is_none()
        && ab.tap_other_filter.is_none()
        && ab.tap_others_cost.is_none()
        && ab.tap_n_filter.is_none()
        && ab.discard_cost.is_none()
        && ab.life_cost == 0
        && ab.energy_cost == 0
        && ab.remove_counter_cost.is_none()
        && ab.remove_all_counters_cost.is_none()
        && ab.remove_counter_among_filter.is_none()
        && ab.exile_other_filter.is_none()
        && ab.remove_counter_x.is_none()
        && !ab.mana_cost.has_x()
        // A free untapped one would be taken every priority.
        && (ab.tap_cost || ab.mana_cost.cmc() > 0)
}

/// Kept to its controller's own turn (Apprentice Sorcerer, a sorcery-speed chip).
fn own_turn_only(ab: &crate::effect::ActivatedAbility) -> bool {
    fn mine(p: &Predicate) -> bool {
        match p {
            Predicate::IsTurnOf(PlayerRef::You) => true,
            Predicate::All(v) => v.iter().any(mine),
            _ => false,
        }
    }
    ab.sorcery_speed || ab.condition.as_ref().is_some_and(mine)
}

/// Opponents lose life by `action`, and `seat` none unless it can spare it better than any of them (Spear Spewer).
fn hurts(state: &GameState, seat: usize, action: &GameAction, w: &EvalWeights) -> bool {
    let Some(settled) = state.accept(action.clone()) else { return false };
    let Some(after) = settle_to_quiescence(state, action, Some(&settled), w) else { return false };
    let life = |g: &GameState, q: usize| g.players[q].life;
    let foes = || (0..state.players.len()).filter(|&q| !state.same_team(q, seat) && state.players[q].is_alive());
    let most = foes().map(|q| life(state, q)).max().unwrap_or(0);
    after.players[seat].is_alive()
        && foes().any(|q| life(&after, q) < life(state, q) || !after.players[q].is_alive())
        && (life(&after, seat) >= life(state, seat) || life(&after, seat) > most)
}

/// The first accepted chip at an opponent, lowest life first, at an
/// opponent's end step; in its controller's main phase if it can wait for no other.
pub(super) fn pick_end_step_ping(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players[seat].commanders.is_empty() || !state.stack.is_empty() {
        return None;
    }
    let mine = state.on_active_team(seat);
    let last = !mine && state.takes_the_next_turn(seat);
    let mut opps: Vec<usize> =
        (0..state.players.len()).filter(|&q| !state.same_team(q, seat) && state.players[q].is_alive()).collect();
    opps.sort_by_key(|&q| (state.effective_life(q), q));
    for c in state.battlefield.iter().filter(|c| c.controller == seat) {
        for (i, ab) in c.definition.activated_abilities.iter().enumerate() {
            let Some(targeted) = chips(&ab.effect) else { continue };
            if !(costs_only_mana(ab) || last && costs_what_comes_back(ab)) || mine && !own_turn_only(ab) || ab.tap_cost && c.tapped {
                continue;
            }
            let at = |target| GameAction::ActivateAbility {
                card_id: c.id,
                ability_index: i,
                target,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            let targets: Vec<Option<Target>> = if targeted { opps.iter().map(|&q| Some(Target::Player(q))).collect() } else { vec![None] };
            if let Some(action) = targets.into_iter().map(at).find(|a| hurts(state, seat, a, w)) {
                return Some(action);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::TurnStep;
    use crate::mana::Color;

    /// Apprentice Sorcerer, who may only act before attackers in its own turn, does.
    #[test]
    fn an_own_turn_ping_is_taken_there() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::kozilek_the_great_distortion()]);
        let id = g.add_card_to_battlefield(0, crate::catalog::apprentice_sorcerer());
        g.clear_sickness(id);
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        let act = crate::server::bot::Bot::next_action(&mut crate::server::bot::HeuristicBot::new(), &g, 0);
        assert!(matches!(act, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == id), "{act:?}");
    }

    /// The amount is read off the outcome, and what untaps at once is no cost.
    #[test]
    fn a_ping_of_any_size_is_taken_before_its_controllers_turn() {
        for def in [crate::catalog::sifs_spearmaster(), crate::catalog::shao_jun()] {
            let mut g = crate::game::multi_player_game(3);
            g.seat_commanders(0, vec![crate::catalog::kozilek_the_great_distortion()]);
            let id = g.add_card_to_battlefield(0, def);
            g.clear_sickness(id);
            for _ in 0..2 {
                g.add_card_to_battlefield(0, crate::catalog::bonesplitter());
            }
            g.step = TurnStep::End;
            g.active_player_idx = 2;
            g.priority.player_with_priority = 0;
            let a = pick_end_step_ping(&g, 0, &EvalWeights::default()).expect("ping");
            g.perform_action(a).expect("activate");
            crate::game::drain_stack(&mut g);
            assert_eq!(g.players[1].life, 19);
        }
    }

    #[test]
    fn engine_rat_drains_with_mana_to_spare() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let id = g.add_card_to_battlefield(0, crate::catalog::engine_rat());
        g.players[0].mana_pool.add(Color::Black, 6);
        g.step = TurnStep::End;
        g.active_player_idx = 1;
        g.priority.player_with_priority = 0;
        assert!(matches!(pick_end_step_ping(&g, 0, &EvalWeights::default()), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == id));
    }

    /// Theater of Horrors pings the lowest-life opponent at an opponent's end
    /// step with the mana spare, not on its controller's turn.
    #[test]
    fn theater_of_horrors_chips_the_lowest_life_opponent() {
        let mut g = crate::game::multi_player_game(4);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let theater = g.add_card_to_battlefield(0, crate::catalog::theater_of_horrors());
        g.players[0].mana_pool.add(Color::Red, 1);
        g.players[0].mana_pool.add_colorless(3);
        g.players[2].life = 12;
        g.step = TurnStep::End;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        assert!(pick_end_step_ping(&g, 0, &EvalWeights::default()).is_none(), "own turn");
        g.active_player_idx = 1;
        let a = pick_end_step_ping(&g, 0, &EvalWeights::default()).expect("ping");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, target: Some(Target::Player(2)), .. } if card_id == theater));
        g.perform_action(a).expect("activate");
        crate::game::drain_stack(&mut g);
        assert_eq!(g.players[2].life, 11);
    }

    /// Blisterspit Gremlin's untargeted "{1}, {T}: 1 damage to each opponent"
    /// is spent at an opponent's end step too.
    #[test]
    fn blisterspit_gremlin_chips_each_opponent() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let gremlin = g.add_card_to_battlefield(0, crate::catalog::blisterspit_gremlin());
        g.clear_sickness(gremlin);
        g.players[0].mana_pool.add_colorless(1);
        g.step = TurnStep::End;
        g.active_player_idx = 1;
        g.priority.player_with_priority = 0;
        let a = pick_end_step_ping(&g, 0, &EvalWeights::default()).expect("ping");
        g.perform_action(a).expect("activate");
        crate::game::drain_stack(&mut g);
        assert_eq!([g.players[1].life, g.players[2].life], [19, 19]);
    }
}
