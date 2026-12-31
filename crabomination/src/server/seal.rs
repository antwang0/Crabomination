//! Pods: a permanent kept for what it destroys. Seal of Cleansing, Qasali Pridemage and Strip Mine were never used in
//! 39 probed turns beside an opposing Sol Ring: the removal rules aim abilities at creatures only. The most annoying
//! legal permanent that isn't a creature is taken when it is worth what the ability gives up.
//!
//! Commander games only, so two-player play is unchanged.

use crate::card::CardInstance;
use crate::effect::{ActivatedAbility, Effect, Selector};
use crate::game::GameState;
use crate::game::actions::is_mana_ability;
use crate::game::types::{GameAction, Target, TurnStep};

use super::bot::{EvalWeights, mana_upper_bound, settle_to_quiescence};

/// Lands to have before one is spent on an opponent's.
const LANDS_TO_SPEND: usize = 6;

/// Destroys or exiles its first target for good.
fn removes_target(e: &Effect) -> bool {
    match e {
        Effect::Destroy { what } | Effect::DestroyNoRegen { what } | Effect::Exile { what } => {
            matches!(what, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. })
        }
        Effect::Seq(v) => v.first().is_some_and(removes_target),
        _ => false,
    }
}

/// How much `c`, no creature, does for its controller, in mana near enough. A plain land or a token does nothing much.
fn nuisance(state: &GameState, c: &CardInstance) -> u32 {
    let d = &c.definition;
    let lasting = |ab: &&ActivatedAbility| !ab.sac_cost && !ab.exile_self_cost;
    let works = d.activated_abilities.iter().filter(lasting).any(|ab| !is_mana_ability(&ab.effect));
    let standing = !d.static_abilities.is_empty() || !d.triggered_abilities.is_empty();
    if d.is_land() {
        return if works || !d.static_abilities.is_empty() { 4 } else { 0 };
    }
    let rock = d.activated_abilities.iter().filter(lasting).any(|ab| is_mana_ability(&ab.effect));
    // What is attached to a creature of its controller's is a creature's worth more; an Aura on ours, too.
    let attached = c.attached_to.is_some_and(|h| state.battlefield_find(h).is_some());
    let mv = if c.is_token { 0 } else { d.cost.cmc() };
    mv + u32::from(rock) * 3 + u32::from(works) + u32::from(standing) + u32::from(attached) * 2
}

/// What `seat` gives up for it, on the same scale.
fn price(state: &GameState, src: &CardInstance, ab: &ActivatedAbility) -> u32 {
    let mut p = 2;
    if ab.sac_cost || ab.exile_self_cost || ab.return_self_cost {
        let body = if src.definition.is_creature() { state.computed_permanent_on(src).map_or(0, |c| c.power.max(0) as u32) } else { 0 };
        p = p.max(3).max(body + 1);
    }
    if ab.discard_cost.is_some() || ab.sac_other_filter.is_some() || ab.exile_other_filter.is_some() || ab.remove_counter_cost.is_some() {
        p = p.max(4);
    }
    p
}

/// In its own main phase after combat, or the end step before its turn.
pub(super) fn pick_seal(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players[seat].commanders.is_empty() || !state.stack.is_empty() {
        return None;
    }
    let mine = state.step == TurnStep::PostCombatMain && state.on_active_team(seat);
    if !mine && !(state.step == TurnStep::End && !state.on_active_team(seat) && state.takes_the_next_turn(seat)) {
        return None;
    }
    let lands = state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count();
    let mut budget: Option<u32> = None;
    let mut best: Option<(u32, GameAction)> = None;
    for src in state.battlefield.iter().filter(|c| c.controller == seat && !c.face_down) {
        for (i, ab) in src.definition.activated_abilities.iter().enumerate() {
            if !removes_target(&ab.effect)
                || ab.tap_cost && src.tapped
                || ab.life_cost > 3
                || ab.mana_cost.has_x()
                || src.definition.is_land() && ab.sac_cost && lands < LANDS_TO_SPEND
                || state.is_commander(src.id) && (ab.sac_cost || ab.exile_self_cost)
                || ab.mana_cost.cmc() > *budget.get_or_insert_with(|| mana_upper_bound(state, seat))
            {
                continue;
            }
            let Some(filter) = ab.effect.target_filter_for_slot(0) else { continue };
            let price = price(state, src, ab);
            let mut foes: Vec<(u32, Target)> = state
                .legal_targets_for_filter_scoped(filter, false, seat, Some(src.id), false)
                .into_iter()
                .filter_map(|t| {
                    let Target::Permanent(id) = t else { return None };
                    let c = state.battlefield_find(id)?;
                    let theirs = !state.same_team(c.controller, seat) && !state.computed_permanent_on(c)?.card_types().contains(&crate::card::CardType::Creature);
                    let n = if theirs { nuisance(state, c) } else { 0 };
                    (n >= price).then_some((n, t))
                })
                .collect();
            foes.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
            for (n, t) in foes.into_iter().take(3) {
                let Target::Permanent(foe) = t else { continue };
                if best.as_ref().is_some_and(|(b, _)| n - price < *b) {
                    break;
                }
                let action = GameAction::ActivateAbility {
                    card_id: src.id, ability_index: i, target: Some(t), additional_targets: Vec::new(), x_value: None, mode: None,
                };
                // Gone if it works: an indestructible or shielded one stays.
                let Some(settled) = state.accept(action.clone()) else { continue };
                let Some(after) = settle_to_quiescence(state, &action, Some(&settled), w) else { continue };
                if after.battlefield_find(foe).is_none() {
                    best = Some((n - price, action));
                    break;
                }
            }
        }
    }
    best.map(|(_, a)| a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    fn seal(source: crate::card::CardDefinition, foe: crate::card::CardDefinition) -> Option<GameAction> {
        let mut g = crate::game::multi_player_game(3);
        for s in 0..3 {
            g.seat_commanders(s, vec![catalog::kozilek_the_great_distortion()]);
            for _ in 0..20 {
                g.add_card_to_library(s, catalog::forest());
            }
        }
        for l in [catalog::plains, catalog::forest, catalog::plains, catalog::forest, catalog::plains, catalog::forest] {
            g.add_card_to_battlefield(0, l());
        }
        let src = g.add_card_to_battlefield(0, source);
        g.clear_sickness(src);
        g.add_card_to_battlefield(1, foe);
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        super::super::bot::Bot::next_action(&mut super::super::bot::HeuristicBot::new(), &g, 0)
    }

    #[test]
    fn a_seal_is_broken_for_a_rock_and_kept_from_a_trinket() {
        for (source, foe) in [
            (catalog::seal_of_cleansing(), catalog::sol_ring()),
            (catalog::qasali_pridemage(), catalog::glorious_anthem()),
            (catalog::strip_mine(), catalog::maze_of_ith()),
        ] {
            let name = source.name;
            let act = seal(source, foe);
            assert!(matches!(act, Some(GameAction::ActivateAbility { target: Some(_), .. })), "{name}: {act:?}");
        }
        for (source, foe) in [(catalog::seal_of_cleansing(), catalog::ornithopter()), (catalog::strip_mine(), catalog::plains())] {
            let name = source.name;
            let act = seal(source, foe);
            assert!(!matches!(act, Some(GameAction::ActivateAbility { target: Some(_), .. })), "{name}: {act:?}");
        }
    }
}
