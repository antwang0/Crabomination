//! Pods only: a creature whose `{T}` ability makes a token stays home from an
//! attack that kills nobody. The token sink (`pick_token_maker`) asks in the
//! post-combat main phase and at the end step before the seat's turn, and an
//! attacker is tapped at both — Bloodline Keeper's "{T}: create a 2/2 black
//! Vampire with flying" went unactivated across a 3,000-game six-seat census
//! because the Keeper swung for 3 every turn instead.
//!
//! So does a small one whose `{T}` ability [`super::generic_sink`] would take there: Aladdin swung as a 1/1 rather than
//! steal a Sol Ring.
//!
//! Two seats never reach it, so the two-player bench pool is untouched.

use crate::game::GameState;
use crate::game::types::{Attack, AttackTarget, GameAction};

use super::bot::{EvalWeights, ability_makes_token, sink_sacrifice_cost};

/// `attacks` without the creatures that would rather tap for a token, unless
/// the declaration as given is lethal to some defender.
pub(super) fn hold_tap_token_makers(
    state: &GameState,
    seat: usize,
    attacks: Vec<Attack>,
    w: &EvalWeights,
) -> Vec<Attack> {
    if state.players.len() <= 2 || attacks.is_empty() {
        return attacks;
    }
    if super::renewal_guard::board_is_saturated(state, seat) || super::renewal_guard::board_is_cluttered(state, seat) {
        return attacks;
    }
    // A swing that kills a defender keeps every body in it.
    let lethal = state.players.iter().enumerate().any(|(p, pl)| {
        p != seat
            && pl.is_alive()
            && attacks
                .iter()
                .filter(|a| a.target == AttackTarget::Player(p))
                .filter_map(|a| state.computed_permanent(a.attacker))
                .fold(0i32, |n, cp| n.saturating_add(cp.power.max(0)))
                >= state.effective_life(p)
    });
    if lethal {
        return attacks;
    }
    // Asked of the main phase after: nobody acts before attackers are declared (CR 508.1).
    let mut after = state.clone();
    after.step = crate::game::types::TurnStep::PostCombatMain;
    let makes_tokens = |id| {
        let Some(card) = state.battlefield_find(id) else { return false };
        card.definition.activated_abilities.iter().enumerate().any(|(idx, ab)| {
            ab.tap_cost
                && !ab.exhaust
                && !ab.sorcery_speed
                && !sink_sacrifice_cost(ab, w)
                && !ab.effect.requires_target()
                && ability_makes_token(&ab.effect)
                && after.would_accept(GameAction::ActivateAbility {
                    card_id: id,
                    ability_index: idx,
                    target: None,
                    additional_targets: Vec::new(),
                    x_value: None,
                    mode: None,
                })
        })
    };
    let kept: Vec<Attack> = attacks
        .iter()
        .filter(|a| !makes_tokens(a.attacker) && !wants_its_tap(&after, seat, a.attacker, w))
        .copied()
        .collect();
    if kept.len() == attacks.len() || !state.would_accept(GameAction::DeclareAttackers(kept.clone())) {
        return attacks;
    }
    kept
}

/// Power a tap ability is worth more than, forty life away from a kill.
const SMALL: i32 = 2;

/// `id` is small and has a `{T}` ability the seat would take in `after`, its second main phase.
fn wants_its_tap(after: &GameState, seat: usize, id: crate::card::CardId, w: &EvalWeights) -> bool {
    let Some(card) = after.battlefield_find(id) else { return false };
    let taps = |ab: &crate::effect::ActivatedAbility| ab.tap_cost && !crate::game::actions::is_mana_ability(&ab.effect);
    if !after.commander_game()
        || !card.definition.activated_abilities.iter().any(taps)
        || after.computed_permanent(id).is_none_or(|cp| cp.power > SMALL)
    {
        return false;
    }
    let taken = super::generic_sink::pick_generic_ability_of(after, seat, w, Some(id));
    matches!(taken, Some(GameAction::ActivateAbility { ability_index, .. })
        if card.definition.activated_abilities.get(ability_index).is_some_and(taps))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::game::types::TurnStep;

    /// Aladdin, with the mana to take a Sol Ring, leaves the attack to the bears; without it he swings.
    #[test]
    fn aladdin_stays_home_for_the_ring() {
        for mana in [0, 3] {
            let mut g = crate::game::multi_player_game(3);
            g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
            g.active_player_idx = 0;
            g.step = TurnStep::DeclareAttackers;
            g.priority.player_with_priority = 0;
            g.add_card_to_battlefield(1, catalog::sol_ring());
            let [aladdin, bears] = [catalog::aladdin(), catalog::grizzly_bears()].map(|d| g.add_card_to_battlefield(0, d));
            for id in [aladdin, bears] {
                g.clear_sickness(id);
            }
            g.players[0].mana_pool.add(crate::mana::Color::Red, mana);
            let at = |id| Attack { attacker: id, target: AttackTarget::Player(1) };
            let held = hold_tap_token_makers(&g, 0, vec![at(aladdin), at(bears)], &EvalWeights::default());
            assert_eq!(held.len(), if mana == 0 { 2 } else { 1 });
        }
    }

    /// A Bloodline Keeper that can tap for a Vampire stays home from a swing
    /// that kills nobody, at four seats; a duel keeps the attack.
    #[test]
    fn bloodline_keeper_makes_a_vampire_instead_of_swinging() {
        for seats in [4, 2] {
            let mut g = crate::game::multi_player_game(seats);
            g.active_player_idx = 0;
            g.step = TurnStep::DeclareAttackers;
            g.priority.player_with_priority = 0;
            let keeper = g.add_card_to_battlefield(0, catalog::bloodline_keeper());
            let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
            g.clear_sickness(keeper);
            g.clear_sickness(bears);
            let at = |id| Attack { attacker: id, target: AttackTarget::Player(1) };
            let held = hold_tap_token_makers(&g, 0, vec![at(keeper), at(bears)], &EvalWeights::default());
            if seats == 2 {
                assert_eq!(held.len(), 2, "a duel is untouched");
            } else {
                assert_eq!(held, vec![at(bears)], "the Keeper stays home");
            }
        }
    }
}
