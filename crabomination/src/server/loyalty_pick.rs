//! A "+1: Add {R}{R}" loyalty ability always outscored Chandra, Torch of
//! Defiance's "+1: exile the top card, you may cast it; if you don't, 2 damage
//! to each opponent": the outcome eval prices floating mana and not an exiled
//! card the bot may cast, so the impulse was never activated in 183 pod decks.

use crate::card::SelectionRequirement as R;
use crate::effect::{Effect, LoyaltyAbility, Selector};
use crate::game::GameState;

/// True when `ability` only adds mana.
fn adds_mana_only(ability: &LoyaltyAbility) -> bool {
    matches!(ability.effect, Effect::AddMana { .. })
}

/// True when `ability` exiles the top of its controller's library with a
/// permission to cast it (an impulse draw) — bare, or leading a `Seq` (the
/// cast-only narrowing follows the grant: Chandra, Torch of Defiance).
fn impulse(ability: &LoyaltyAbility) -> bool {
    match &ability.effect {
        Effect::ExileTopAndGrantMayPlay { .. } => true,
        Effect::Seq(v) => matches!(v.first(), Some(Effect::ExileTopAndGrantMayPlay { .. })),
        _ => false,
    }
}

/// Whether a mana-only loyalty ability (the ability at index `idx`) should be
/// dropped from the candidates because an impulse ability of the same walker
/// is also a candidate — the impulse card is castable off lands, and an uncast
/// one still pays out.
pub(super) fn drop_mana_for_impulse(effective: &[LoyaltyAbility], candidates: &[usize], idx: usize) -> bool {
    effective.get(idx).is_some_and(adds_mana_only)
        && candidates.iter().any(|&i| effective.get(i).is_some_and(impulse))
}

/// `loyalty_fixes`: whether a mana-only loyalty ability (index `idx`) should
/// be dropped because the same walker has a non-mana candidate costing no
/// more loyalty. The mana empties at the end of the phase unless a spell
/// spends it, and the outcome eval scored the floating mana above a surveil:
/// Chandra, Chill of Compliance took "+1: Add {U}" 374 times against 19
/// "+1: Surveil 1" (2026-11-22).
pub(super) fn drop_mana_for_plus(effective: &[LoyaltyAbility], candidates: &[usize], idx: usize) -> bool {
    let Some(mana) = effective.get(idx).filter(|a| adds_mana_only(a)) else { return false };
    candidates.iter().any(|&i| {
        i != idx && effective.get(i).is_some_and(|a| !adds_mana_only(a) && a.loyalty_cost >= mana.loyalty_cost)
    })
}
/// Nothing `effect` does outlasts the turn, and the turn has no combat left: a pump, a keyword, lands untapped for a hand
/// with nothing to cast.
pub(super) fn wasted_after_combat(state: &GameState, seat: usize, effect: &Effect) -> bool {
    match effect {
        Effect::OptionalTargets { body, .. } | Effect::MayDo { body, .. } => wasted_after_combat(state, seat, body),
        Effect::ApplyToTargets { effect, .. } => wasted_after_combat(state, seat, effect),
        Effect::Seq(v) => !v.is_empty() && v.iter().all(|e| wasted_after_combat(state, seat, e)),
        Effect::Untap { what, .. } => {
            let lands = match what {
                Selector::TargetFiltered { filter, .. } | Selector::EachPermanent(filter) => filter.mentions(&R::Land),
                _ => false,
            };
            lands && !state.players[seat].hand.iter().any(|c| !c.definition.is_land())
        }
        Effect::AddMana { .. } => !state.players[seat].hand.iter().any(|c| !c.definition.is_land()),
        e => super::generic_sink::ability_is_temporary(e),
    }
}

#[cfg(test)]
mod tests {
    use crate::catalog;
    use crate::game::types::{GameAction, TurnStep};
    use crate::server::bot::{Bot, HeuristicBot};

    /// After combat Elspeth makes a Soldier; +3/+3 and flying until end of turn is for before it.
    #[test]
    fn elspeth_makes_a_soldier_after_combat() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::kozilek_the_great_distortion()]);
        let id = g.add_card_to_battlefield(0, catalog::elspeth_knight_errant());
        g.add_card_to_battlefield(0, catalog::craw_wurm());
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let act = HeuristicBot::new().next_action(&g, 0);
        assert!(
            matches!(act, Some(GameAction::ActivateLoyaltyAbility { card_id, ability_index: 0, .. }) if card_id == id),
            "{act:?}"
        );
    }
}
