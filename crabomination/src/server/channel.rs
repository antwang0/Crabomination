//! Channel (CR 207.2c, an ability word: "{cost}, Discard this card: …") — the Kamigawa channel
//! lands (Boseiju, Otawara, Eiganjo, Sokenzan, Takenuma) are Commander staples
//! no bot path activated: a 183-deck `--card-census` never channelled one. A
//! pod bot now spends a spare one (six lands out, the cycling bar) when the
//! dry run beats passing. Commander games only, so two-player play is unchanged.

use crate::game::GameState;
use crate::game::types::GameAction;

use super::bot::{EvalWeights, eval_material, evaluate_action_outcome};
use super::cycling::ENOUGH_LANDS;

/// The best-scoring channel activation of a spare land in `seat`'s hand, if
/// one beats doing nothing.
pub(super) fn pick_channel(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if state.players[seat].commanders.is_empty() || !state.stack.is_empty() {
        return None;
    }
    let channels: Vec<(crate::card::CardId, usize)> = state.players[seat]
        .hand
        .iter()
        .filter(|c| c.definition.is_land())
        .flat_map(|c| {
            c.definition
                .activated_abilities
                .iter()
                .enumerate()
                .filter(|(_, ab)| ab.from_hand && ab.discard_self_cost)
                .map(move |(i, _)| (c.id, i))
        })
        .collect();
    if channels.is_empty() {
        return None;
    }
    let lands = state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count();
    if lands < ENOUGH_LANDS {
        return None;
    }
    let mut best: Option<(i32, GameAction)> = None;
    for (card_id, idx) in channels {
        let ab = &state.players[seat].hand.iter().find(|c| c.id == card_id)?.definition.activated_abilities[idx];
        let (target, additional_targets) = if ab.effect.requires_target() {
            match state.auto_targets_for_effect_all_slots_x(&ab.effect, seat, None, false, Some(card_id), None) {
                (Some(t), extra) => (Some(t), extra),
                (None, _) => continue,
            }
        } else {
            (None, Vec::new())
        };
        let action =
            GameAction::ActivateAbility { card_id, ability_index: idx, target, additional_targets, x_value: None, mode: None };
        let Some(settled) = state.accept(action.clone()) else { continue };
        // The land is spare, so the bar is the board without it, not with it
        // in hand: the evaluator prices a card in hand above most answers.
        let mut spent = state.clone();
        spent.players[seat].hand.retain(|c| c.id != card_id);
        let base = eval_material(&spent, seat, w);
        if let Some(ev) = evaluate_action_outcome(state, seat, &action, Some(&settled), w)
            && ev > base
            && best.as_ref().is_none_or(|(b, _)| ev > *b)
        {
            best = Some((ev, action));
        }
    }
    best.map(|(_, a)| a)
}

/// Pods: transmute (CR 702.53) a noncreature card in the second main phase, six
/// lands out: a tutor for its mana value. The dry run reads a card for a card as
/// idle, so Muddle the Mixture (128 decks) was neither cast nor transmuted.
pub(super) fn pick_transmute(state: &GameState, seat: usize) -> Option<GameAction> {
    use crate::card::SelectionRequirement as R;
    use crate::effect::Effect;
    if state.players[seat].commanders.is_empty()
        || !state.stack.is_empty()
        || state.step != crate::game::types::TurnStep::PostCombatMain
    {
        return None;
    }
    let found = |mv: u32, own: &str| {
        state.players[seat].library.iter().any(|l| {
            !l.definition.is_land() && l.definition.cost.cmc() == mv && l.definition.name != own
        })
    };
    let p = &state.players[seat];
    let (card_id, ability_index) = p.hand.iter().filter(|c| !c.definition.is_creature()).find_map(|c| {
        let i = c.definition.activated_abilities.iter().position(|ab| {
            ab.from_hand
                && ab.discard_self_cost
                && matches!(&ab.effect, Effect::Search { filter: R::ManaValueExactly(mv), .. } if found(*mv, c.definition.name))
        })?;
        Some((c.id, i))
    })?;
    if state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count() < ENOUGH_LANDS {
        return None;
    }
    let action = GameAction::ActivateAbility {
        card_id,
        ability_index,
        target: None,
        additional_targets: Vec::new(),
        x_value: None,
        mode: None,
    };
    state.would_accept(action.clone()).then_some(action)
}

/// `EvalWeights::hand_abilities`, duels: a nonland card's "{cost}, discard
/// this card: target creature gets -N/-M" (Proft, Sinister Mastermind's {B}:
/// -3/-1) aimed at the opponent's best creature it kills, while the card's
/// own cast condition (Proft's threshold) keeps it from being cast. Once the
/// card can be cast, casting it is the better use, so it is kept.
pub(super) fn pick_hand_ability(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    use crate::effect::{Effect, Value};
    use crate::game::types::Target;
    if w.rating_fixes & super::bot::RF_ABILITY != 0
        && state.players.len() == 2
        && state.stack.is_empty()
        && let Some(a) = pick_hand_destroy(state, seat)
    {
        return Some(a);
    }
    if !w.hand_abilities || state.players.len() != 2 || !state.stack.is_empty() {
        return None;
    }
    let opp = 1 - seat;
    for c in state.players[seat].hand.iter().filter(|c| !c.definition.is_land()) {
        let castable_later = c.definition.cast_condition.as_ref().is_none_or(|cond| {
            state.evaluate_predicate(cond, &crate::game::effects::EffectContext::for_trigger(c.id, seat, None, 0))
        });
        if castable_later {
            continue;
        }
        for (idx, ab) in c.definition.activated_abilities.iter().enumerate() {
            if !(ab.from_hand && ab.discard_self_cost) {
                continue;
            }
            let Effect::PumpPT { toughness: Value::Const(t), .. } = &ab.effect else { continue };
            if *t >= 0 {
                continue;
            }
            // The opponent's creature it kills with the most power + toughness.
            let victim = state
                .battlefield
                .iter()
                .filter(|p| p.controller == opp)
                .filter_map(|p| {
                    let cp = state.computed_permanent(p.id)?;
                    (state.computed_is_creature(p) && cp.toughness <= -*t)
                        .then_some((p.id, cp.power.saturating_add(cp.toughness)))
                })
                .max_by_key(|&(_, size)| size);
            let Some((victim, _)) = victim else { continue };
            let action = GameAction::ActivateAbility {
                card_id: c.id,
                ability_index: idx,
                target: Some(Target::Permanent(victim)),
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    if w.hand_abilities_wide {
        return pick_combat_hand_damage(state, seat);
    }
    None
}

/// [`super::bot::RF_ABILITY`], duels: "{cost}, discard this card: destroy
/// target [filter]" (Sureshot Sower's {3}{G}: destroy target creature with
/// flying) at the opponent's best creature it fits, when that creature is
/// worth more than the card's own body: mana value 3+ or power 3+, and more
/// mana value than the card. The Sower was cast as a 3/1 every time, Lyra on
/// the other side or not (0 uses in 215 chances).
///
/// Timing: any step of the opponent's turn (it is instant speed); on our own
/// turn only in a main phase, and only if the cost leaves mana for the
/// cheapest other castable card. The first version fired in our own upkeep
/// and draw step (112 of 129 uses) and stranded a payable spell 55 times.
pub(super) fn pick_hand_destroy(state: &GameState, seat: usize) -> Option<GameAction> {
    use crate::effect::{Effect, Selector};
    use crate::game::types::{Target, TurnStep};
    let own_turn = state.on_active_team(seat);
    if own_turn && !matches!(state.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain) {
        return None;
    }
    let budget = super::bot::mana_upper_bound(state, seat);
    for c in state.players[seat].hand.iter().filter(|c| !c.definition.is_land()) {
        let reserve = super::bot::own_turn_spell_reserve(state, seat, Some(c.id));
        for (idx, ab) in c.definition.activated_abilities.iter().enumerate() {
            if !(ab.from_hand && ab.discard_self_cost) || ab.mana_cost.cmc() + reserve > budget {
                continue;
            }
            let (Effect::Destroy { what: Selector::TargetFiltered { filter, .. } }
            | Effect::DestroyNoRegen { what: Selector::TargetFiltered { filter, .. } }) = &ab.effect
            else {
                continue;
            };
            let own_mv = c.definition.cost.cmc();
            let victim = state
                .battlefield
                .iter()
                .filter(|p| !state.same_team(p.controller, seat) && state.computed_is_creature(p))
                .filter(|p| state.evaluate_requirement_static(filter, &Target::Permanent(p.id), seat, Some(c.id)))
                .filter_map(|p| {
                    let cp = state.computed_permanent(p.id)?;
                    let mv = p.definition.cost.cmc();
                    ((mv >= 3 || cp.power >= 3) && (mv > own_mv || p.is_token && cp.power >= 3))
                        .then_some((p.id, (cp.power.saturating_add(cp.toughness), mv)))
                })
                .max_by_key(|&(id, size)| (size, std::cmp::Reverse(id)));
            let Some((victim, _)) = victim else { continue };
            let action = GameAction::ActivateAbility {
                card_id: c.id,
                ability_index: idx,
                target: Some(Target::Permanent(victim)),
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    None
}

/// `hand_abilities_wide`: "{cost}, discard this card: N damage to target
/// attacking or blocking creature" (Gideon's Memorial), aimed at the
/// opposing combatant it kills with the most power + toughness. Only offered
/// once attackers are declared (the filter names combat); the bot used to
/// cast the Memorial as a plain artifact instead (2026-11-22).
fn pick_combat_hand_damage(state: &GameState, seat: usize) -> Option<GameAction> {
    use crate::effect::{Effect, Selector, Value};
    use crate::game::types::Target;
    for c in state.players[seat].hand.iter().filter(|c| !c.definition.is_land()) {
        for (idx, ab) in c.definition.activated_abilities.iter().enumerate() {
            if !(ab.from_hand && ab.discard_self_cost) {
                continue;
            }
            let Effect::DealDamage { to: Selector::TargetFiltered { filter, .. }, amount: Value::Const(n) } = &ab.effect else {
                continue;
            };
            let victim = state
                .battlefield
                .iter()
                .filter(|p| !state.same_team(p.controller, seat) && state.computed_is_creature(p))
                .filter(|p| state.evaluate_requirement_static(filter, &Target::Permanent(p.id), seat, Some(c.id)))
                .filter_map(|p| {
                    let cp = state.computed_permanent(p.id)?;
                    (cp.toughness - p.damage as i32 <= *n).then_some((p.id, cp.power.saturating_add(cp.toughness)))
                })
                .max_by_key(|&(id, size)| (size, std::cmp::Reverse(id)));
            let Some((victim, _)) = victim else { continue };
            let action = GameAction::ActivateAbility {
                card_id: c.id,
                ability_index: idx,
                target: Some(Target::Permanent(victim)),
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::{Target, TurnStep};
    use crate::mana::Color;

    /// CR 702.53 — Muddle the Mixture is transmuted for a Signet with six lands out,
    /// and kept when the library holds nothing at its mana value.
    #[test]
    fn cr_702_53_a_pod_bot_transmutes_an_idle_counterspell() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let cmd = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmd);
        for _ in 0..6 {
            g.add_card_to_battlefield(0, crate::catalog::island());
        }
        let muddle = g.add_card_to_hand(0, crate::catalog::muddle_the_mixture());
        g.add_card_to_library(0, crate::catalog::sol_ring());
        assert_eq!(pick_transmute(&g, 0), None, "nothing to find");
        let signet = g.add_card_to_library(0, crate::catalog::dimir_signet());
        let act = pick_transmute(&g, 0).expect("a tutor");
        g.perform_action(act).unwrap();
        while !g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert!(g.players[0].hand.iter().any(|c| c.id == signet));
        assert!(g.players[0].graveyard.iter().any(|c| c.id == muddle));
    }

    /// A spare Boseiju is channelled at an opponent's artifact in a pod, and
    /// kept while the bot is short of lands or in a game without commanders.
    #[test]
    fn a_pod_bot_channels_a_spare_boseiju() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let boseiju = g.add_card_to_hand(0, crate::catalog::boseiju_who_endures());
        let rock = g.add_card_to_battlefield(1, crate::catalog::sol_ring());
        for _ in 0..5 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        g.players[0].mana_pool.add(Color::Green, 2);
        let w = EvalWeights::default();
        assert_eq!(pick_channel(&g, 0, &w), None, "no commander: not a pod");
        let cmd = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmd);
        assert_eq!(pick_channel(&g, 0, &w), None, "five lands: keep it as a land");
        g.add_card_to_battlefield(0, crate::catalog::forest());
        assert!(matches!(
            pick_channel(&g, 0, &w),
            Some(GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), .. })
                if card_id == boseiju && t == rock
        ));
    }

    /// `hand_abilities`: Proft, Sinister Mastermind below threshold kills an
    /// opposing X/1 from hand for {B}; at threshold it is kept to be cast.
    #[test]
    fn proft_below_threshold_kills_an_x1_from_hand() {
        let mut g = crate::game::two_player_game();
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let proft = g.add_card_to_hand(0, crate::catalog::proft_sinister_mastermind());
        let elf = g.add_card_to_battlefield(1, crate::catalog::llanowar_elves());
        g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Black, 1);
        let on = EvalWeights { hand_abilities: true, ..EvalWeights::default() };
        assert_eq!(pick_hand_ability(&g, 0, &EvalWeights::default()), None, "flag off");
        assert!(matches!(
            pick_hand_ability(&g, 0, &on),
            Some(GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), .. }) if card_id == proft && t == elf
        ), "the 1/1 dies to -3/-1, the 2/2 doesn't");
        for _ in 0..7 {
            g.add_card_to_graveyard(0, crate::catalog::grizzly_bears());
        }
        assert_eq!(pick_hand_ability(&g, 0, &on), None, "threshold: cast it instead");
    }
}
