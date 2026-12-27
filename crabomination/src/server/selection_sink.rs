//! Card-selection and cash-in sinks the outcome score never preferred to
//! passing (it can't see library order). Commander games only, so two-player
//! play is unchanged.
//!
//! - "Scry N", "surveil N", "draw, then discard" on the bot's own permanent
//!   (Castle Vantress, the Strixhaven Campuses, Sensei's Divining Top,
//!   Mazemind Tome): leftover mana at an opponent's end step, after cycling.
//! - A mana rock's "sacrifice this: draw N" (Cluestones, Lockets, Mnemonic
//!   Sphere), which scored below keeping the rock: cashed in at an
//!   opponent's end step with mana spare, once the seat has six lands.

use crate::effect::{Effect, PlayerRef, Selector};
use crate::game::GameState;
use crate::game::types::{GameAction, Target};

/// Scry / surveil / rearrange for yourself, or a loot (draw then discard,
/// both yours) — with counters on the source after it (Arcade Gannon's quest
/// counter). A sequence led by a scry counts (Mazemind Tome's scry, then its
/// page-count check).
fn is_selection(e: &Effect) -> bool {
    match e {
        Effect::Scry { who: PlayerRef::You, .. }
        | Effect::Surveil { who: PlayerRef::You, .. }
        | Effect::RearrangeTop { who: PlayerRef::You, .. } => true,
        // A plain "draw a card" for yourself (Mikokoro's "each player draws"
        // helps the table and stays out). A twelfth-run census (seed 4401)
        // never saw one activated.
        Effect::Draw { who: Selector::You, .. } => true,
        Effect::Seq(v) => {
            let counters_on_this = |rest: &[Effect]| rest.iter().all(|e| matches!(e, Effect::AddCounter { what: Selector::This, .. }));
            matches!(
                v.as_slice(),
                [Effect::Draw { who: Selector::You, .. }, Effect::Discard { who: Selector::You, .. }, rest @ ..]
                    if counters_on_this(rest)
            ) || matches!(
                // Sphinx of Magosi: draw, then a +1/+1 counter on itself.
                v.as_slice(),
                [Effect::Draw { who: Selector::You, .. }, rest @ ..] if !rest.is_empty() && counters_on_this(rest)
            ) || matches!(v.first(), Some(Effect::Scry { who: PlayerRef::You, .. }))
        }
        _ => false,
    }
}

/// "Target player draws, then discards" (Cephalid Looter): the same loot, aimed at oneself.
fn targeted_loot(e: &Effect) -> bool {
    let aimed = |who: &Selector| {
        matches!(who, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } | Selector::Player(PlayerRef::Target(0)))
    };
    match e {
        Effect::TargetPlayerThen { then, .. } => targeted_loot(then),
        Effect::Seq(v) => matches!(
            v.as_slice(),
            [Effect::Draw { who: a, .. }, Effect::Discard { who: b, .. }] if aimed(a) && aimed(b)
        ),
        _ => false,
    }
}

/// Life a selection sink may pay down to (Doom Whisperer's "pay 2 life:
/// surveil 2"): a Commander seat starts at 40, so the first fifteen are spare.
const LIFE_FLOOR: i32 = 25;

/// The first accepted selection sink `seat` can activate, paid with mana, at
/// most a tap of its own source, and life it can spare above `LIFE_FLOOR`.
pub(super) fn pick_selection_sink(state: &GameState, seat: usize) -> Option<GameAction> {
    if !super::bot::pod_sinks_on(state, seat) {
        return None;
    }
    state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| {
            c.definition.activated_abilities.iter().enumerate().filter_map(move |(i, ab)| {
                let costs_only_mana = !ab.sac_cost
                    && ab.sac_other_filter.is_none()
                    && ab.tap_other_filter.is_none()
                    && ab.discard_cost.is_none()
                    && (ab.life_cost == 0 || state.players[seat].life - ab.life_cost as i32 >= LIFE_FLOOR)
                    && ab.life_cost_value.is_none()
                    && ab.energy_cost == 0
                    && ab.remove_counter_x.is_none()
                    // A free, untapped one would be taken every priority.
                    && (ab.tap_cost || ab.mana_cost.cmc() > 0 || ab.life_cost > 0);
                // An untapped rearrange (Sensei's Divining Top) would repeat
                // for every spare mana: once a turn, read off the seat's
                // "activated an artifact's ability this turn".
                let repeats = !ab.tap_cost
                    && matches!(ab.effect, Effect::RearrangeTop { .. })
                    && state.players[seat].artifact_ability_activated_this_turn;
                let aimed = targeted_loot(&ab.effect);
                (costs_only_mana && !repeats && (aimed || is_selection(&ab.effect))).then_some(GameAction::ActivateAbility {
                    card_id: c.id,
                    ability_index: i,
                    target: aimed.then_some(Target::Player(seat)),
                    additional_targets: Vec::new(),
                    x_value: None,
                    mode: None,
                })
            })
        })
        .find(|a| state.would_accept(a.clone()))
}

/// Lands `seat` controls past which a rock's mana is worth less than its cards.
const CASH_IN_LANDS: usize = 6;

/// A "{mana}, [{T},] sacrifice this: draw N" on `seat`'s non-creature
/// artifact, at an opponent's end step once the seat has `CASH_IN_LANDS`.
pub(super) fn pick_cash_in(state: &GameState, seat: usize) -> Option<GameAction> {
    if !super::bot::pod_sinks_on(state, seat) || state.on_active_team(seat) || !state.stack.is_empty() {
        return None;
    }
    let lands = state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count();
    if lands < CASH_IN_LANDS {
        return None;
    }
    state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && c.definition.is_artifact() && !c.definition.is_creature())
        .flat_map(|c| {
            c.definition.activated_abilities.iter().enumerate().filter_map(move |(i, ab)| {
                let draws = matches!(ab.effect, Effect::Draw { who: Selector::You, .. });
                let only_mana_tap_sac = ab.sac_cost
                    && ab.sac_other_filter.is_none()
                    && ab.tap_other_filter.is_none()
                    && ab.discard_cost.is_none()
                    && ab.life_cost == 0
                    && ab.energy_cost == 0
                    && ab.remove_counter_cost.is_none()
                    && ab.remove_all_counters_cost.is_none()
                    && ab.remove_counter_among_filter.is_none()
                    && ab.exile_other_filter.is_none()
                    && !ab.mana_cost.has_x();
                (draws && only_mana_tap_sac).then_some(GameAction::ActivateAbility {
                    card_id: c.id,
                    ability_index: i,
                    target: None,
                    additional_targets: Vec::new(),
                    x_value: None,
                    mode: None,
                })
            })
        })
        .find(|a| state.would_accept(a.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::TurnStep;
    use crate::mana::Color;

    /// Castle Vantress scries at an opponent's end step in a Commander game.
    #[test]
    fn castle_vantress_scries_with_leftover_mana() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 1;
        g.step = TurnStep::End;
        g.priority.player_with_priority = 0;
        let castle = g.add_card_to_battlefield(0, crate::catalog::castle_vantress());
        g.players[0].mana_pool.add(Color::Blue, 4);
        assert!(pick_selection_sink(&g, 0).is_none(), "outside Commander");
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        assert!(matches!(pick_selection_sink(&g, 0), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == castle));
    }

    /// Sphinx of Magosi's "draw, then a +1/+1 counter on it" is taken with
    /// leftover mana at an opponent's end step.
    #[test]
    fn sphinx_of_magosi_draws_with_leftover_mana() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 1;
        g.step = TurnStep::End;
        g.priority.player_with_priority = 0;
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        let sphinx = g.add_card_to_battlefield(0, crate::catalog::sphinx_of_magosi());
        g.players[0].mana_pool.add(Color::Blue, 3);
        assert!(matches!(pick_selection_sink(&g, 0), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == sphinx));
    }

    /// CR 115.1: "target player" loots for whoever holds it.
    #[test]
    fn cephalid_looter_loots_for_itself() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 1;
        g.step = TurnStep::End;
        g.priority.player_with_priority = 0;
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        let id = g.add_card_to_battlefield(0, crate::catalog::cephalid_looter());
        g.clear_sickness(id);
        assert!(matches!(
            pick_selection_sink(&g, 0),
            Some(GameAction::ActivateAbility { card_id, target: Some(Target::Player(0)), .. }) if card_id == id
        ));
    }

    /// Doom Whisperer's "pay 2 life: surveil 2" is spent while life stays
    /// at `LIFE_FLOOR` or more, not below.
    #[test]
    fn doom_whisperer_surveils_with_spare_life() {
        for (life, want) in [(40, true), (26, false)] {
            let mut g = crate::game::multi_player_game(3);
            g.active_player_idx = 1;
            g.step = TurnStep::End;
            g.priority.player_with_priority = 0;
            g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
            g.add_card_to_battlefield(0, crate::catalog::doom_whisperer());
            g.players[0].life = life;
            assert_eq!(pick_selection_sink(&g, 0).is_some(), want, "life {life}");
        }
    }

    /// Arcade Gannon's "{T}: draw, then discard, then a quest counter" is a
    /// loot the sink takes at an opponent's end step.
    #[test]
    fn arcade_gannon_loots_at_an_end_step() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 1;
        g.step = TurnStep::End;
        g.priority.player_with_priority = 0;
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        let gannon = g.add_card_to_battlefield(0, crate::catalog::arcade_gannon());
        g.clear_sickness(gannon);
        g.add_card_to_library(0, crate::catalog::island());
        assert!(matches!(pick_selection_sink(&g, 0), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == gannon));
    }

    /// Dreamstone Hedron is cashed in at an opponent's end step with six
    /// lands and the mana spare, not with five.
    #[test]
    fn dreamstone_hedron_cashes_in_late() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 1;
        g.step = TurnStep::End;
        g.priority.player_with_priority = 0;
        let hedron = g.add_card_to_battlefield(0, crate::catalog::dreamstone_hedron());
        g.clear_sickness(hedron);
        for _ in 0..5 {
            let l = g.add_card_to_battlefield(0, crate::catalog::forest());
            g.clear_sickness(l);
        }
        for _ in 0..5 {
            g.add_card_to_library(0, crate::catalog::grizzly_bears());
        }
        assert!(pick_cash_in(&g, 0).is_none(), "five lands");
        let l = g.add_card_to_battlefield(0, crate::catalog::forest());
        g.clear_sickness(l);
        let a = pick_cash_in(&g, 0).expect("cash in");
        g.perform_action(a).expect("activate");
        crate::game::drain_stack(&mut g);
        assert_eq!(g.players[0].hand.len(), 3);
        assert!(g.battlefield_find(hedron).is_none());
    }

    /// Sensei's Divining Top rearranges once at an opponent's end step, not
    /// once per spare mana.
    #[test]
    fn senseis_top_rearranges_once_a_turn() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.active_player_idx = 1;
        g.step = TurnStep::End;
        g.priority.player_with_priority = 0;
        let top = g.add_card_to_battlefield(0, crate::catalog::senseis_divining_top());
        for _ in 0..5 {
            g.add_card_to_library(0, crate::catalog::grizzly_bears());
        }
        g.players[0].mana_pool.add_colorless(3);
        let a = pick_selection_sink(&g, 0).expect("rearrange");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, ability_index: 0, .. } if card_id == top));
        g.perform_action(a).expect("activate");
        crate::game::drain_stack(&mut g);
        g.priority.player_with_priority = 0;
        assert!(pick_selection_sink(&g, 0).is_none(), "once a turn");
    }
}
