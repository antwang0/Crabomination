//! A hostile trigger's target is worth an opposing permanent only when aiming
//! at it doesn't hand that opponent a targeted answer. Two seats' Scalelord
//! Reckoners ("whenever a Dragon you control becomes the target of a spell or
//! ability an opponent controls, destroy target nonland permanent that player
//! controls") each aimed the other's Dragons, and every pick fired the other
//! Reckoner — 4,096 triggers on the stack (3-seat `--a dflt` pod 31953 game 17).

use crate::game::GameState;
use crate::game::types::{GameEvent, ResumeContext, Target};

/// Aiming `seat`'s pending trigger from `by` at opposing permanent `id` fires
/// a targeted triggered ability of a permanent an opponent of `seat` controls.
fn provokes(state: &GameState, seat: usize, by: crate::card::CardId, id: crate::card::CardId, stripped: &[crate::card::CardId]) -> bool {
    use crate::card::EventKind;
    let ev = GameEvent::BecameTarget { target: id, caster: seat, by: Some(by) };
    state.battlefield.iter().filter(|c| !state.same_team(c.controller, seat) && !stripped.contains(&c.id)).any(|c| {
        c.definition.triggered_abilities.iter().any(|t| {
            t.event.kind == EventKind::BecameTarget
                && t.effect.requires_target()
                && crate::game::effects::events::event_matches_spec(state, &ev, &t.event, c)
                && t.event.filter.as_ref().is_none_or(|f| {
                    let mut ctx = crate::game::effects::EffectContext::for_trigger(c.id, c.controller, None, 0);
                    ctx.trigger_source = Some(crate::game::effects::EntityRef::Permanent(id));
                    state.evaluate_predicate(f, &ctx)
                })
        })
    })
}

/// CR 104.4b / 733.2a — the legal targets minus opposing permanents whose
/// targeting answers with an opponent's targeted trigger; `None` when nothing
/// is dropped or no opposing target would be left.
pub(super) fn trim_provoking(state: &GameState, seat: usize, legal: &[Target]) -> Option<Vec<Target>> {
    let pd = state.pending_decision.as_ref()?;
    let ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    let opposing = |id: &crate::card::CardId| state.battlefield_find(*id).is_some_and(|c| !state.same_team(c.controller, seat));
    if !legal.iter().any(|t| matches!(t, Target::Permanent(id) if opposing(id))) {
        return None;
    }
    // Most boards hold no such answer: one walk before the strip gather.
    let answers = state.battlefield.iter().any(|c| {
        !state.same_team(c.controller, seat)
            && c.definition.triggered_abilities.iter().any(|t| t.event.kind == crate::card::EventKind::BecameTarget)
    });
    if !answers {
        return None;
    }
    let stripped = state.stripped_permanents();
    let kept: Vec<Target> = legal
        .iter()
        .filter(|t| !matches!(t, Target::Permanent(id) if opposing(id) && provokes(state, seat, pending.source, *id, &stripped)))
        .cloned()
        .collect();
    let hostile_left = kept.iter().any(|t| match t {
        Target::Player(p) => !state.same_team(*p, seat),
        Target::Permanent(id) => opposing(id),
    });
    (kept.len() < legal.len() && hostile_left).then_some(kept)
}

#[cfg(test)]
mod tests {
    use crate::decision::DecisionAnswer;
    use crate::game::types::{GameAction, Target, TurnStep};

    /// CR 104.4b — Scalelord Reckoner's "destroy target nonland permanent"
    /// skips the opposing Reckoner (a Dragon: targeting it fires that
    /// player's Reckoner back) for a nonland permanent that answers nothing.
    /// Two seats' Reckoners re-aimed each other's Dragons to the board cap.
    #[test]
    fn a_trigger_skips_a_target_that_fires_an_opponents_answer() {
        let mut g = crate::game::multi_player_game(2);
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(0, crate::catalog::scalelord_reckoner());
        let their_reckoner = g.add_card_to_battlefield(1, crate::catalog::scalelord_reckoner());
        let ring = g.add_card_to_battlefield(1, crate::catalog::sol_ring());
        let our_dragon = g.add_card_to_battlefield(0, crate::catalog::shivan_dragon());
        g.players[0].wants_ui = true;
        let shock = g.add_card_to_hand(1, crate::catalog::shock());
        g.players[1].mana_pool.add(crate::mana::Color::Red, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: shock,
            target: Some(Target::Permanent(our_dragon)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("Shock");
        for _ in 0..4 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("our Reckoner asks for a target");
        let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert!(legal.contains(&Target::Permanent(their_reckoner)) && legal.contains(&Target::Permanent(ring)), "{legal:?}");
        assert_eq!(super::trim_provoking(&g, 0, legal), Some(vec![Target::Permanent(ring)]));
        let w = crate::server::bot::EvalWeights::default();
        let answer = crate::server::bot::decide_pending_policy(&g, 0, &w, &pd.decision, false);
        assert_eq!(answer, DecisionAnswer::Target(Target::Permanent(ring)), "not the Reckoner");
    }
}
