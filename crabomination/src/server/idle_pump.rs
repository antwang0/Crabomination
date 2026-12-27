//! Pods: mana (or a tap) nothing else wants, spent on the damage of an attack that got through:
//! firebreathing short of lethal, Kessig Wolf Run on whatever is unblocked, Castle Embereth,
//! Mirror Entity. `lethal_pump` pays for a kill and leaves the rest; a pump that lasts a turn
//! is worth nothing to the material eval, so no other pass takes one.

use crate::card::CardId;
use crate::effect::{ActivatedAbility, Effect, Selector};
use crate::game::types::{AttackTarget, GameAction, Target, TurnStep};
use crate::game::GameState;

use super::bot::{EvalWeights, mana_upper_bound, settle_to_quiescence};

/// Changes a creature's size for the turn and costs mana, a tap or both.
fn pumps(ab: &ActivatedAbility) -> bool {
    let sizes = |e: &Effect| matches!(e, Effect::PumpPT { .. } | Effect::SetBasePT { .. });
    let gives_up = ab.sac_cost
        || ab.sac_other_filter.is_some()
        || ab.discard_cost.is_some()
        || ab.life_cost > 0
        || ab.exile_self_cost
        || ab.exhaust
        || ab.sorcery_speed
        || ab.remove_counter_cost.is_some()
        || ab.remove_all_counters_cost.is_some()
        || ab.return_permanent_cost.is_some()
        || ab.energy_cost > 0;
    !gives_up && ab.effect.any_nested(&sizes) && !ab.effect.any_nested(&|e| matches!(e, Effect::SacrificeSource))
}

/// The power of `seat`'s unblocked attackers headed for players, and those attackers.
fn getting_through(state: &GameState, seat: usize) -> (i64, Vec<CardId>) {
    let through: Vec<CardId> = state
        .attacking
        .iter()
        .filter(|a| !state.blocked_attackers.contains(&a.attacker))
        .filter(|a| matches!(a.target, AttackTarget::Player(q) if state.players[q].is_alive()))
        .map(|a| a.attacker)
        .filter(|&id| state.battlefield_find(id).is_some_and(|c| c.controller == seat))
        .collect();
    let power = |&id: &CardId| state.computed_permanent(id).map_or(0, |cp| i64::from(cp.power.max(0)));
    (through.iter().map(power).sum::<i64>(), through)
}

/// Something in hand or in play could use `budget` for more than a turn's size.
pub(super) fn wanted_elsewhere(state: &GameState, seat: usize, budget: u32) -> bool {
    state.players[seat].hand.iter().any(|c| !c.definition.is_land() && c.definition.cost.cmc() <= budget)
        || state.battlefield.iter().filter(|c| c.controller == seat && !c.definition.is_land()).any(|c| {
            c.definition.activated_abilities.iter().any(|ab| {
                let cost = ab.mana_cost.cmc();
                cost > 0
                    && cost <= budget
                    && !(ab.tap_cost && c.tapped)
                    && !pumps(ab)
                    && !crate::game::actions::is_mana_ability(&ab.effect)
            })
        })
}

pub(super) fn pick_idle_pump(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players[seat].commanders.is_empty()
        || state.step != TurnStep::DeclareBlockers
        || !state.on_active_team(seat)
        || !state.stack.is_empty()
    {
        return None;
    }
    let (now, through) = getting_through(state, seat);
    let budget = mana_upper_bound(state, seat);
    if through.is_empty() || wanted_elsewhere(state, seat, budget) {
        return None;
    }
    let mut best: Option<(i64, GameAction)> = None;
    for c in state.battlefield.iter().filter(|c| c.controller == seat) {
        for (ability_index, ab) in c.definition.activated_abilities.iter().enumerate() {
            let (cost, scales) = (ab.mana_cost.cmc(), ab.mana_cost.has_x());
            // Free and repeatable would be taken for ever.
            if !pumps(ab) || cost > budget || cost == 0 && !ab.tap_cost && !scales || ab.tap_cost && c.tapped {
                continue;
            }
            // "This creature gets" on one that isn't getting through is nothing.
            let itself = ab.effect.any_nested(&|e| matches!(e, Effect::PumpPT { what: Selector::This, .. }));
            if itself && !through.contains(&c.id) {
                continue;
            }
            let aims: Vec<Option<Target>> =
                if ab.effect.requires_target() { through.iter().map(|&id| Some(Target::Permanent(id))).collect() } else { vec![None] };
            for target in aims {
                let with = |x_value| GameAction::ActivateAbility {
                    card_id: c.id,
                    ability_index,
                    target: target.clone(),
                    additional_targets: Vec::new(),
                    x_value,
                    mode: None,
                };
                // The most X that can be paid: a land that taps for this makes no mana for it.
                let most = (budget - cost).max(1);
                let sizes: Vec<Option<u32>> = if scales { (1..=most).rev().take(3).map(Some).collect() } else { vec![None] };
                let Some(action) = sizes.into_iter().map(with).find(|a| state.would_accept(a.clone())) else { continue };
                let Some(after) = settle_to_quiescence(state, &action, None, w) else { continue };
                // Mirror Entity makes the big ones smaller too: nothing of ours may lose toughness.
                let size = |g: &GameState, id: CardId| g.computed_permanent(id).map(|cp| cp.toughness);
                let shrinks = |c: &crate::card::CardInstance| {
                    size(state, c.id).is_some_and(|was| size(&after, c.id).is_none_or(|is| is < was)) && state.computed_is_creature(c)
                };
                if state.battlefield.iter().any(|c| c.controller == seat && shrinks(c)) {
                    continue;
                }
                let gain = getting_through(&after, seat).0 - now;
                if gain > 0 && best.as_ref().is_none_or(|(g, _)| gain > *g) {
                    best = Some((gain, action));
                }
            }
        }
    }
    best.map(|(_, action)| action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDefinition;
    use crate::catalog;
    use crate::game::types::Attack;

    fn pick(g: &GameState) -> Option<GameAction> {
        pick_idle_pump(g, 0, &EvalWeights::default())
    }

    fn attacking(def: CardDefinition, held: Option<CardDefinition>) -> (GameState, CardId, CardId) {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        let source = g.add_card_to_battlefield(0, def);
        let wurm = g.add_card_to_battlefield(0, catalog::craw_wurm());
        for id in [source, wurm] {
            g.clear_sickness(id);
        }
        for land in [catalog::mountain, catalog::forest] {
            for _ in 0..3 {
                g.add_card_to_battlefield(0, land());
            }
        }
        g.players[0].hand.clear();
        if let Some(card) = held {
            g.add_card_to_hand(0, card);
        }
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let list = [source, wurm]
            .into_iter()
            .filter(|&id| g.battlefield_find(id).unwrap().definition.is_creature())
            .map(|attacker| Attack { attacker, target: AttackTarget::Player(1) })
            .collect();
        g.perform_action(GameAction::DeclareAttackers(list)).unwrap();
        crate::game::drain_stack(&mut g);
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 0;
        (g, source, wurm)
    }

    /// An unblocked Shivan Dragon breathes the mana nothing else wants; a card in hand that does want it keeps it.
    #[test]
    fn firebreathing_takes_idle_mana_only() {
        let (g, dragon, _) = attacking(catalog::shivan_dragon(), None);
        assert!(matches!(pick(&g), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == dragon));
        let (g, ..) = attacking(catalog::shivan_dragon(), Some(catalog::lightning_bolt()));
        assert_eq!(pick(&g), None);
        let (mut g, dragon, wurm) = attacking(catalog::shivan_dragon(), None);
        g.blocked_attackers.extend([dragon, wurm]);
        assert_eq!(pick(&g), None);
    }

    /// Kessig Wolf Run, a land, puts all of it on one that got through.
    #[test]
    fn a_land_pumps_what_is_unblocked() {
        let (g, run, wurm) = attacking(catalog::kessig_wolf_run(), None);
        let act = pick(&g);
        assert!(
            matches!(&act, Some(GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), x_value: Some(x), .. })
                if *card_id == run && *t == wurm && *x >= 3),
            "{act:?}"
        );
    }

    /// Rings of Brighthearth asks as the pump is activated: the lookahead answers it (it unwrapped a `DecisionPending`,
    /// pod seed 35446 under fuzz).
    #[test]
    fn a_trigger_that_asks_is_answered_in_the_lookahead() {
        let (mut g, dragon, _) = attacking(catalog::shivan_dragon(), None);
        g.add_card_to_battlefield(0, catalog::rings_of_brighthearth());
        g.players[0].wants_ui = true;
        assert!(matches!(pick(&g), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == dragon));
    }
}
