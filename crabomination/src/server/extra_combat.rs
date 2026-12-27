//! Pods: an ability that adds a combat phase (Aggravated Assault, Najeela), once this turn's attack
//! got through. The outcome score sees no attack in a phase that hasn't come, so it was never taken.

use crate::effect::Effect;
use crate::game::GameState;
use crate::game::types::{GameAction, TurnStep};

/// The attackers of this turn must be worth sending again.
const MIN_POWER: i32 = 6;

fn adds_combat(e: &Effect) -> bool {
    matches!(
        e,
        Effect::AdditionalCombatPhase { .. } | Effect::AdditionalCombatPhaseAfterMain { .. } | Effect::AdditionalCombatPhaseOnly { .. }
    )
}

pub(super) fn pick_extra_combat(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.players[seat].commanders.is_empty()
        || state.step != TurnStep::PostCombatMain
        || !state.on_active_team(seat)
        || !state.stack.is_empty()
    {
        return None;
    }
    // What attacked, lived, and will be untapped for the next one.
    let again: i32 = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && c.attacked_this_turn && state.computed_is_creature(c))
        .filter_map(|c| state.computed_permanent(c.id))
        .fold(0, |sum: i32, cp| sum.saturating_add(cp.power.max(0)));
    // An attack nobody was hurt by meets the same blockers.
    let hurt = state.players.iter().enumerate().any(|(p, pl)| p != seat && pl.is_alive() && pl.life_lost_this_turn > 0);
    if again < MIN_POWER || !hurt {
        return None;
    }
    state.battlefield.iter().filter(|c| c.controller == seat).find_map(|c| {
        c.definition.activated_abilities.iter().enumerate().find_map(|(ability_index, ab)| {
            let untaps = ab.effect.any_nested(&|e| matches!(e, Effect::Untap { .. }));
            if !untaps || !ab.effect.any_nested(&adds_combat) || ab.sac_cost {
                return None;
            }
            let action = GameAction::ActivateAbility {
                card_id: c.id,
                ability_index,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            state.would_accept(action.clone()).then_some(action)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    /// Aggravated Assault is paid for after an attack that hurt, and not for a team that stayed home.
    #[test]
    fn aggravated_assault_sends_the_attackers_again() {
        for attacked in [true, false] {
            let mut g = crate::game::multi_player_game(3);
            g.seat_commanders(0, vec![catalog::grizzly_bears()]);
            g.active_player_idx = 0;
            let assault = g.add_card_to_battlefield(0, catalog::aggravated_assault());
            let wurm = g.add_card_to_battlefield(0, catalog::craw_wurm());
            g.clear_sickness(wurm);
            for _ in 0..5 {
                g.add_card_to_battlefield(0, catalog::mountain());
            }
            if attacked {
                let c = g.battlefield_find_mut(wurm).unwrap();
                (c.attacked_this_turn, c.tapped) = (true, true);
                g.players[1].life_lost_this_turn = 6;
            }
            g.step = TurnStep::PostCombatMain;
            g.priority.player_with_priority = 0;
            let pick = pick_extra_combat(&g, 0);
            assert_eq!(
                matches!(pick, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == assault),
                attacked,
                "{pick:?}"
            );
        }
    }
}
