//! Pods only: "untap your creatures; there is an additional combat phase" (Aggravated Assault, Relentless Assault,
//! Najeela). No score sees a phase that hasn't happened, so a census never saw one bought. Taken once this turn's combat
//! is over, when the attackers it readies outnumber some opponent's blockers by enough damage to be worth the mana.
//!
//! Two seats never reach it, so the two-player bench pool is untouched.

use crate::card::{CardInstance, Keyword};
use crate::effect::Effect;
use crate::game::GameState;
use crate::game::types::{GameAction, TurnStep};

use super::bot::{EvalWeights, settle_to_quiescence};

/// The least damage a second swing must be good for.
const MIN_DAMAGE: i32 = 4;

fn adds_combat(e: &Effect) -> bool {
    e.any_nested(&|e| {
        matches!(
            e,
            Effect::AdditionalCombatPhase { .. }
                | Effect::AdditionalCombatPhaseAfterMain { .. }
                | Effect::AdditionalCombatPhaseOnly { .. }
        )
    })
}

/// The damage this turn's attackers, readied again, do to opponent `q` past a blocker for each of the biggest. A team
/// that stayed home had its reasons.
fn unblocked_damage(state: &GameState, seat: usize, q: usize) -> i32 {
    let ready = |c: &&CardInstance, s: usize| c.controller == s && !c.tapped && state.computed_is_creature(c);
    let mut powers: Vec<i32> = state
        .battlefield
        .iter()
        .filter(|c| ready(c, seat) && c.attacked_this_turn)
        .filter(|c| !c.summoning_sick || c.has_keyword(&Keyword::Haste))
        .filter(|c| !c.has_keyword(&Keyword::Defender))
        .map(|c| state.computed_permanent(c.id).map_or(0, |cp| cp.power))
        .filter(|&p| p > 0)
        .collect();
    powers.sort_unstable_by(|a, b| b.cmp(a));
    let blockers = state.battlefield.iter().filter(|c| ready(c, q)).count();
    powers.into_iter().skip(blockers).fold(0, |sum: i32, p| sum.saturating_add(p))
}

pub(super) fn pick_extra_combat(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players.len() <= 2
        || !state.on_active_team(seat)
        || !state.stack.is_empty()
        || !matches!(state.step, TurnStep::PostCombatMain | TurnStep::EndCombat)
    {
        return None;
    }
    let mut candidates: smallvec::SmallVec<[GameAction; 2]> = smallvec::SmallVec::new();
    for c in state.battlefield.iter().filter(|c| c.controller == seat) {
        for (i, a) in c.definition.activated_abilities.iter().enumerate().filter(|(_, a)| adds_combat(&a.effect)) {
            if a.tap_cost && c.tapped {
                continue;
            }
            candidates.push(GameAction::ActivateAbility {
                card_id: c.id,
                ability_index: i,
                target: None,
                additional_targets: vec![],
                x_value: None,
                mode: None,
            });
        }
    }
    for c in state.players[seat].hand.iter().filter(|c| adds_combat(&c.definition.effect)) {
        candidates.push(GameAction::CastSpell {
            card_id: c.id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
    }
    candidates.into_iter().find(|a| {
        state.would_accept(a.clone())
            && settle_to_quiescence(state, a, None, w).is_some_and(|g| {
                (0..g.players.len()).filter(|&q| g.players[q].is_alive() && !g.same_team(q, seat)).any(|q| {
                    let hit = unblocked_damage(&g, seat, q);
                    hit >= MIN_DAMAGE || hit > 0 && hit >= g.players[q].life
                })
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::multi_player_game;
    use crate::server::bot::{Bot, HeuristicBot};

    fn after_combat(step: TurnStep) -> GameState {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.step = step;
        g.priority.player_with_priority = 0;
        g
    }

    fn swung(g: &mut GameState, def: crate::card::CardDefinition) -> crate::card::CardId {
        let id = g.add_card_to_battlefield(0, def);
        g.clear_sickness(id);
        let c = g.battlefield_find_mut(id).unwrap();
        (c.attacked_this_turn, c.tapped) = (true, true);
        id
    }

    /// CR 500.8: the tapped attackers get up for a second swing, and the bot takes it.
    #[test]
    fn aggravated_assault_buys_a_second_swing() {
        let mut g = after_combat(TurnStep::PostCombatMain);
        let assault = g.add_card_to_battlefield(0, crate::catalog::aggravated_assault());
        g.players[0].mana_pool.add(crate::mana::Color::Red, 5);
        let mut bot = HeuristicBot::default();
        assert!(!matches!(bot.next_action(&g, 0), Some(GameAction::ActivateAbility { .. })), "nothing to swing with");
        let home = g.add_card_to_battlefield(0, crate::catalog::craw_wurm());
        g.clear_sickness(home);
        assert!(pick_extra_combat(&g, 0, &EvalWeights::default()).is_none(), "a team that stayed home");
        swung(&mut g, crate::catalog::craw_wurm());
        assert!(matches!(bot.next_action(&g, 0), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == assault));
        for q in [1, 2] {
            g.add_card_to_battlefield(q, crate::catalog::grizzly_bears());
        }
        assert!(pick_extra_combat(&g, 0, &EvalWeights::default()).is_none(), "each opponent has a blocker for it");
    }

    #[test]
    fn najeela_untaps_the_attackers_as_combat_ends() {
        let mut g = after_combat(TurnStep::EndCombat);
        let najeela = swung(&mut g, crate::catalog::najeela_the_blade_blossom());
        let wurm = swung(&mut g, crate::catalog::craw_wurm());
        for attacker in [najeela, wurm] {
            g.attacking.push(crate::game::types::Attack { attacker, target: crate::game::types::AttackTarget::Player(1) });
        }
        for c in crate::mana::Color::ALL {
            g.players[0].mana_pool.add(c, 1);
        }
        let act = HeuristicBot::default().next_action(&g, 0);
        assert!(matches!(act, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == najeela), "{act:?}");
    }
}
