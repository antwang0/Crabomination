//! Pods: an answer cast for its alternative cost. The stack responses only ever
//! paid mana, so Fierce Guardianship (303 decks) and Flawless Maneuver (266) sat in
//! hand beside the commander that makes them free, and Force of Will (175) was a
//! five-mana counterspell. Commander games only: a duel's bots keep the hand they
//! were trained with.

use crate::card::{AlternativeCost, CardId, CardInstance};
use crate::game::GameState;
use crate::game::types::{GameAction, Target};

/// What an alternative cast takes besides mana.
pub(super) struct AltCast {
    pitch: Option<CardId>,
    /// In mana values, against the bar an answer must clear: a card six, a returned
    /// permanent three, a life one.
    pub price: i32,
}

/// The alternative cost seat `seat` would pay for hand card `c`; `None` with none,
/// or one a bot won't pay (a sacrifice, two lands back, a quarter of its life).
pub(super) fn alt_cast(state: &GameState, seat: usize, c: &CardInstance) -> Option<AltCast> {
    if !state.commander_game() {
        return None;
    }
    let a: &AlternativeCost = c.definition.alternative_cost.as_ref()?;
    if a.from_graveyard
        || a.sacrifice_permanents.is_some()
        || a.offering.is_some()
        || a.evoke_sacrifice
        || !a.discard_filters.is_empty()
        || a.effect_override.is_some()
        || a.energy_cost > 0
        || a.life_cost as i32 * 4 > state.players[seat].life
    {
        return None;
    }
    let mut price = a.life_cost as i32;
    if let Some((_, n)) = &a.return_to_hand {
        if *n > 1 {
            return None;
        }
        price += 3;
    }
    let mut pitch = None;
    if let Some(filter) = &a.exile_filter {
        let n = 1 + a.exile_filter_extra as usize;
        let reach = state.battlefield.iter().filter(|p| p.controller == seat && p.definition.is_land()).count() as u32 + 3;
        let mut fodder: Vec<&CardInstance> = state.players[seat]
            .hand
            .iter()
            .filter(|h| h.id != c.id && state.evaluate_requirement_on_card(filter, h, seat))
            .collect();
        if fodder.len() < n {
            return None;
        }
        // One stuck in hand, else the cheapest.
        fodder.sort_by_key(|h| {
            let mv = h.definition.cost.cmc();
            (mv <= reach, mv, h.id)
        });
        pitch = Some(fodder[0].id);
        price += 6 * n as i32;
    }
    Some(AltCast { pitch, price })
}

impl AltCast {
    pub(super) fn action(&self, card: CardId, target: Option<Target>, additional_targets: Vec<Target>) -> GameAction {
        GameAction::CastSpellAlternative {
            card_id: card,
            pitch_card: self.pitch,
            target,
            additional_targets,
            mode: None,
            x_value: None,
        }
    }
}

/// An alternative cost of mana and life alone (Snuff Out's 4), a quarter of `life`
/// at the most.
pub(super) fn life_only(a: &AlternativeCost, life: i32) -> bool {
    a.life_cost > 0
        && a.life_cost as i32 * 4 <= life
        && a.exile_filter.is_none()
        && a.sacrifice_permanents.is_none()
        && a.return_to_hand.is_none()
        && a.exile_from_graveyard_count == 0
        && !a.evoke_sacrifice
        && a.offering.is_none()
        && a.discard_filters.is_empty()
        && !a.from_graveyard
}

#[cfg(test)]
mod tests {
    use super::super::bot::{Bot, HeuristicBot};
    use crate::catalog;
    use crate::game::types::{GameAction, Target};
    use crate::game::*;

    /// Seat 1 answers `threat`, cast by seat 0, holding `hand` with no land out.
    fn answers(commander: bool, threat: fn() -> crate::card::CardDefinition, hand: &[fn() -> crate::card::CardDefinition]) -> Option<GameAction> {
        let mut g = multi_player_game(3);
        for seat in 0..3 {
            let id = if commander && seat == 1 {
                g.add_card_to_battlefield(seat, catalog::isamaru_hound_of_konda())
            } else {
                g.add_card_to_exile(seat, catalog::isamaru_hound_of_konda())
            };
            g.players[seat].commanders.push(id);
            for _ in 0..5 {
                g.add_card_to_library(seat, catalog::island());
            }
        }
        g.add_card_to_battlefield(1, catalog::serra_angel());
        g.add_card_to_battlefield(1, catalog::serra_angel());
        for f in hand {
            g.add_card_to_hand(1, f());
        }
        for c in crate::mana::Color::ALL {
            g.players[0].mana_pool.add(c, 9);
        }
        let id = g.add_card_to_hand(0, threat());
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        g.perform_action(GameAction::PassPriority).unwrap();
        assert_eq!(g.priority.player_with_priority, 1);
        let act = HeuristicBot::new().next_action(&g, 1);
        act.filter(|a| match a {
            GameAction::CastSpellAlternative { target, .. } => target.is_none() || *target == Some(Target::Permanent(id)),
            _ => false,
        })
    }

    /// CR 118.9 — a commander out makes Fierce Guardianship free; Force of Will
    /// takes a blue card and a life; Flawless Maneuver meets the Wrath.
    #[test]
    fn cr_118_9_a_pod_seat_answers_for_an_alternative_cost() {
        let wrath = catalog::wrath_of_god as fn() -> crate::card::CardDefinition;
        assert!(answers(true, wrath, &[catalog::fierce_guardianship]).is_some());
        assert!(answers(false, wrath, &[catalog::fierce_guardianship]).is_none(), "no commander, no mana");
        assert!(answers(false, wrath, &[catalog::force_of_will, catalog::divination]).is_some());
        assert!(answers(false, wrath, &[catalog::force_of_will, catalog::lightning_bolt]).is_none(), "nothing blue to exile");
        assert!(answers(true, wrath, &[catalog::flawless_maneuver]).is_some());
        assert!(answers(false, catalog::grizzly_bears, &[catalog::force_of_will, catalog::divination]).is_none(), "not for a Bear");
    }

    /// Deadly Rollick is free with a commander out, and exiles the attacker.
    #[test]
    fn a_free_removal_spell_meets_an_attacker() {
        for commander in [true, false] {
            let mut g = multi_player_game(3);
            let ours = if commander {
                g.add_card_to_battlefield(1, catalog::isamaru_hound_of_konda())
            } else {
                g.add_card_to_exile(1, catalog::isamaru_hound_of_konda())
            };
            g.players[1].commanders.push(ours);
            let angel = g.add_card_to_battlefield(0, catalog::serra_angel());
            g.clear_sickness(angel);
            g.add_card_to_hand(1, catalog::deadly_rollick());
            g.active_player_idx = 0;
            g.step = TurnStep::DeclareAttackers;
            g.priority.player_with_priority = 0;
            g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: angel, target: AttackTarget::Player(1) }]))
                .unwrap();
            g.priority.player_with_priority = 1;
            let act = super::super::bot::pick_defensive_removal(&g, 1, &Default::default());
            assert_eq!(matches!(act, Some(GameAction::CastSpellAlternative { .. })), commander);
        }
    }
}
