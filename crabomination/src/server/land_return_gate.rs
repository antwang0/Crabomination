//! CR 701.66a / 605.1a — a land that "returns to the battlefield when it dies
//! or is exiled" (earthbend) comes back when a mana payment sacrifices it
//! (Evendo Brushrazer's "{T}, Sacrifice a land: Add {R}{R}"), and every return
//! fires the board's landfall mints. Under 395 Scute Swarms one Ghostly Prison
//! tax paid that way stacked 790 copies (8 seats 32207 game 578, board cap).
//! Pods only: the board reads 0 below `MAX_BATTLEFIELD / 4`.

use crate::effect::{Effect, ZoneDest};
use crate::game::GameState;
use crate::game::types::{Attack, DelayedKind, GameAction};

/// `seat`'s lands with a pending return to the battlefield on leaving.
fn returning_lands(state: &GameState, seat: usize) -> Vec<crate::card::CardId> {
    state
        .delayed_triggers
        .iter()
        .filter_map(|d| match d.kind {
            DelayedKind::WhenCardLeavesBattlefield(id)
                if d.effect.any_nested(&|e| matches!(e, Effect::Move { to: ZoneDest::Battlefield { .. }, .. })) =>
            {
                Some(id)
            }
            _ => None,
        })
        .filter(|&id| state.battlefield_find(id).is_some_and(|c| c.controller == seat && c.definition.is_land()))
        .collect()
}

/// The landfall fan-out a returning land would fire, when `seat` has both
/// (0 otherwise: the gate's cheap pre-check).
fn fan_out(state: &GameState, seat: usize) -> (i64, Vec<crate::card::CardId>) {
    if state.delayed_triggers.is_empty() || state.players.get(seat).is_none_or(|p| p.commanders.is_empty()) {
        return (0, Vec::new());
    }
    let fan = state.landfall_token_estimate(seat);
    if fan <= 0 {
        return (0, Vec::new());
    }
    let lands = returning_lands(state, seat);
    (if lands.is_empty() { 0 } else { fan }, lands)
}

/// True when `after` (the state past `seat`'s action) spent returning lands
/// whose landfall fan-out carries the board past `BOARD_GATE`.
fn spends_past_gate(state: &GameState, after: &GameState, fan: i64, lands: &[crate::card::CardId]) -> bool {
    let spent = lands.iter().filter(|&&id| after.battlefield_find(id).is_none()).count() as i64;
    spent > 0 && state.battlefield.len() as i64 + spent.saturating_mul(1 + fan) > crate::recommend::BOARD_GATE as i64
}

/// The pod's action gate: `action` (a cast or an activation) pays with
/// returning lands past the gate. `settled` is the bot's own post-action
/// state when it has one; otherwise the action is probed on a clone.
pub(crate) fn action_spends_returning_lands(
    state: &GameState,
    seat: usize,
    action: &GameAction,
    settled: Option<&GameState>,
) -> bool {
    if matches!(action, GameAction::PassPriority | GameAction::SubmitDecision(_) | GameAction::DeclareAttackers(_)) {
        return false;
    }
    let (fan, lands) = fan_out(state, seat);
    if fan == 0 {
        return false;
    }
    match settled {
        Some(after) => spends_past_gate(state, after, fan, &lands),
        None => state.accept(action.clone()).is_some_and(|after| spends_past_gate(state, &after, fan, &lands)),
    }
}

/// CR 508.1g — the longest prefix of `attacks` whose tax is paid without
/// spending returning lands past the gate (the declaration probed on a
/// clone, binary search over the prefix length). `attacks` unchanged when no
/// such land is at stake or no shorter declaration is accepted.
pub(crate) fn trim_attacks_spending_returning_lands(state: &GameState, seat: usize, attacks: Vec<Attack>) -> Vec<Attack> {
    if attacks.is_empty() {
        return attacks;
    }
    let (fan, lands) = fan_out(state, seat);
    if fan == 0 || !state.attack_tax_possible(crate::game::combat::attack_static_scan(state)) {
        return attacks;
    }
    let fits = |k: usize| {
        state
            .accept(GameAction::DeclareAttackers(attacks[..k].to_vec()))
            .is_some_and(|after| !spends_past_gate(state, &after, fan, &lands))
    };
    if fits(attacks.len()) {
        return attacks;
    }
    let (mut lo, mut hi) = (0usize, attacks.len());
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if lo == 0 && !fits(0) {
        return attacks;
    }
    let mut attacks = attacks;
    attacks.truncate(lo);
    attacks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::{AttackTarget, DelayedTrigger, Target};

    /// 450 Scute Swarms, an earthbent Mountain (its return pending) and Evendo
    /// Brushrazer as the only mana: seat 0 is a commander seat.
    fn board() -> (GameState, crate::card::CardId, crate::card::CardId) {
        let mut g = crate::game::multi_player_game(4);
        let land = g.add_card_to_battlefield(0, crate::catalog::mountain());
        let razer = g.add_card_to_battlefield(0, crate::catalog::evendo_brushrazer());
        g.clear_sickness(razer);
        g.players[0].commanders.push(razer);
        let mut swarm = razer;
        for _ in 0..450 {
            swarm = g.add_card_to_battlefield(0, crate::catalog::scute_swarm());
        }
        g.clear_sickness(swarm);
        g.delayed_triggers.push(DelayedTrigger {
            controller: 0,
            source: land,
            kind: DelayedKind::WhenCardLeavesBattlefield(land),
            effect: Effect::Move {
                what: crate::effect::Selector::TriggerSource,
                to: ZoneDest::Battlefield { controller: crate::effect::PlayerRef::You, tapped: true },
            },
            target: None,
            bound_token: None,
            bound_subject: None,
            fires_once: true,
            expires_after_turn: None,
        });
        (g, land, swarm)
    }

    /// CR 701.66a / 605.1a — a cast paid by sacrificing the earthbent land
    /// (it returns: one landfall fire under 450 Swarms) is gated; without the
    /// pending return it isn't.
    #[test]
    fn cr_701_66a_a_payment_that_sacrifices_a_returning_land_is_gated() {
        let (mut g, land, _) = board();
        g.battlefield_find_mut(land).unwrap().tapped = true;
        g.step = crate::game::types::TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let bolt = g.add_card_to_hand(0, crate::catalog::lightning_bolt());
        let cast = GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(g.would_accept(cast.clone()), "Brushrazer pays for the Bolt");
        assert!(action_spends_returning_lands(&g, 0, &cast, None));
        g.delayed_triggers.clear();
        assert!(!action_spends_returning_lands(&g, 0, &cast, None));
    }

    /// CR 508.1g — a Ghostly Prison tax paid the same way trims the attack.
    #[test]
    fn cr_508_1g_an_attack_tax_paid_with_a_returning_land_is_trimmed() {
        let (mut g, _, swarm) = board();
        g.add_card_to_battlefield(1, crate::catalog::ghostly_prison());
        g.step = crate::game::types::TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let attack = vec![Attack { attacker: swarm, target: AttackTarget::Player(1) }];
        assert!(g.would_accept(GameAction::DeclareAttackers(attack.clone())));
        assert!(trim_attacks_spending_returning_lands(&g, 0, attack.clone()).is_empty());
        g.delayed_triggers.clear();
        assert_eq!(trim_attacks_spending_returning_lands(&g, 0, attack).len(), 1);
    }
}
