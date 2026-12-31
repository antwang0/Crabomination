//! Abilities activated from the command zone (CR 113.6c): Derevi's "{1}{G}{W}{U}: Put Derevi onto the battlefield from
//! the command zone", which owes no commander tax, and a Vanguard avatar's (CR 902.5a), aimed and sized. A pod bot takes
//! the one whose dry run beats passing. Also the land Dakkon Blackblade Avatar makes of a colored card. Commander games
//! only.

use crate::card::CardId;
use crate::effect::Effect;
use crate::game::GameState;
use crate::game::types::{GameAction, Target};

use super::bot::{EvalWeights, eval_material, evaluate_action_outcome, mana_upper_bound};

/// Targets for `effect` at `x`, itself lowered when an "X target …" finds fewer; `None` when it finds none.
type Aim = (Option<u32>, Option<Target>, Vec<Target>);

fn aim(state: &GameState, seat: usize, source: CardId, effect: &Effect, x: Option<u32>) -> Option<Aim> {
    if !effect.requires_target() {
        return Some((x, None, Vec::new()));
    }
    if let Some(want) = x {
        return super::generic_sink::aim_x_activation(state, seat, source, effect, want).map(|(x, t, extra)| (Some(x), Some(t), extra));
    }
    let (t, extra) = state.auto_targets_for_effect_all_slots_x(effect, seat, None, false, Some(source), None);
    t.map(|t| (None, Some(t), extra))
}

/// The best-scoring command-zone activation `seat` can make now, if any.
pub(super) fn pick_command_zone_ability(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if state.players[seat].command.is_empty() || !state.stack.is_empty() {
        return None;
    }
    let mut asked: Option<(i32, u32)> = None;
    let mut best: Option<(i32, GameAction)> = None;
    for c in &state.players[seat].command {
        for (ability_index, ab) in c.definition.activated_abilities.iter().enumerate() {
            // What ends with the turn is the combat picker's.
            if !ab.from_command_zone || super::generic_sink::ability_is_temporary(&ab.effect) {
                continue;
            }
            let (base, mana) = *asked.get_or_insert_with(|| (eval_material(state, seat, w), mana_upper_bound(state, seat)));
            let Some(spare) = mana.checked_sub(ab.mana_cost.cmc()) else { continue };
            let sizes: Vec<Option<u32>> =
                if ab.mana_cost.has_x() { (1..=spare).rev().take(3).map(Some).collect() } else { vec![None] };
            for x in sizes {
                let Some((x_value, target, additional_targets)) = aim(state, seat, c.id, &ab.effect, x) else { continue };
                let action =
                    GameAction::ActivateAbility { card_id: c.id, ability_index, target, additional_targets, x_value, mode: None };
                let Some(settled) = state.accept(action.clone()) else { continue };
                if let Some(ev) = evaluate_action_outcome(state, seat, &action, Some(&settled), w)
                    && ev > base
                    && best.as_ref().is_none_or(|(b, _)| ev > *b)
                {
                    best = Some((ev, action));
                }
            }
        }
    }
    best.map(|(_, a)| a)
}

/// Dakkon Blackblade Avatar: with no land in hand, the dearest colored card `seat` is furthest from casting goes down as
/// one, while it has fewer lands than a hand like its own wants.
pub(super) fn pick_card_as_land(state: &GameState, seat: usize) -> Option<CardId> {
    const ENOUGH_LANDS: usize = 6;
    let p = &state.players[seat];
    let lands = state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count();
    if p.command.is_empty() || lands >= ENOUGH_LANDS || p.hand.iter().any(|c| c.definition.is_land()) {
        return None;
    }
    let out_of_reach = |c: &&crate::card::CardInstance| c.definition.cost.cmc() as usize > lands;
    let mut hand: Vec<_> = p.hand.iter().filter(out_of_reach).collect();
    hand.sort_by_key(|c| (std::cmp::Reverse(c.definition.cost.cmc()), c.id));
    hand.into_iter().map(|c| c.id).find(|&id| state.would_accept(GameAction::PlayLand(id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::TurnStep;
    use crate::mana::Color;

    /// Derevi in the command zone with four mana up: the bot puts it onto the
    /// battlefield (no tax owed), and not without the mana.
    #[test]
    fn a_pod_bot_puts_derevi_in_from_the_command_zone() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let derevi = g.seat_commanders(0, vec![crate::catalog::derevi_empyrial_tactician()])[0];
        let w = EvalWeights::default();
        assert_eq!(pick_command_zone_ability(&g, 0, &w), None, "no mana");
        for c in [Color::Green, Color::White, Color::Blue] {
            g.players[0].mana_pool.add(c, 1);
        }
        g.players[0].mana_pool.add_colorless(1);
        assert!(matches!(
            pick_command_zone_ability(&g, 0, &w),
            Some(GameAction::ActivateAbility { card_id, .. }) if card_id == derevi
        ));
    }

    /// The avatars whose abilities want a target, or an {X}: Gix takes the creature back, Tradewind Rider Avatar and the
    /// rest are asked the same way, and Dakkon's makes a land of the card out of reach.
    #[test]
    fn a_pod_bot_uses_its_avatar() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        g.seat_commanders(0, vec![crate::catalog::derevi_empyrial_tactician()]);
        let gix = g.seat_vanguard(0, crate::catalog::gix());
        let back = g.add_card_to_graveyard(0, crate::catalog::serra_angel());
        g.players[0].mana_pool.add_colorless(3);
        assert!(matches!(
            pick_command_zone_ability(&g, 0, &EvalWeights::default()),
            Some(GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), .. }) if card_id == gix && t == back
        ));
        assert_eq!(pick_card_as_land(&g, 0), None);

        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        g.seat_vanguard(0, crate::catalog::dakkon_blackblade_avatar());
        g.add_card_to_hand(0, crate::catalog::sol_ring());
        let angel = g.add_card_to_hand(0, crate::catalog::serra_angel());
        assert_eq!(pick_card_as_land(&g, 0), Some(angel));
    }
}
