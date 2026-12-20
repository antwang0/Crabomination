//! CR 603.2 — an end-step token mint is sized by what the turn's actions did:
//! "a token for each +1/+1 counter you put on creatures this turn" (Iridescent
//! Hornbeetle), "a copy of each token that entered this turn" under the token
//! doublers (Ocelot Pride). Priced on the action that grows it, not at the end
//! step.

use crate::card::{EventKind, EventScope};
use crate::effect::Effect;
use crate::game::types::{Attack, GameAction, TurnStep};
use crate::game::GameState;

fn mints(e: &Effect) -> bool {
    matches!(e, Effect::CreateToken { .. } | Effect::CreateTokenCopyOf { .. })
}

/// The tokens `seat`'s end-step mints would make now.
fn pending(state: &GameState, seat: usize) -> i64 {
    let end = EventKind::StepBegins(TurnStep::End);
    state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| c.definition.triggered_abilities.iter().map(move |t| (c.id, t)))
        .filter(|(_, t)| t.event.kind == end && t.event.scope == EventScope::YourControl && t.effect.any_nested(&mints))
        .map(|(id, t)| {
            let ctx = crate::game::effects::EffectContext::for_trigger(id, seat, None, 0);
            state.effect_token_estimate(&t.effect, &ctx)
        })
        .fold(0i64, i64::saturating_add)
}

/// `seat`'s `action` (settled as `settled` when the bot already played it)
/// grows its pending end-step mint past [`crate::recommend::BOARD_GATE`]:
/// Chatterfang's Squirrel sacrifices under Mazirek put a counter on ~80
/// creatures each, 972 Insects at Iridescent Hornbeetle's end step (8 seats
/// 32240 game 263); a Spark Double copy of Adrix and Nev (a fourth token
/// doubler) took Ocelot Pride's end step from 47 permanents to 1,025 (3 seats
/// 32254 game 736). Commander seats only.
pub(crate) fn outgrows_board(state: &GameState, seat: usize, action: &GameAction, settled: Option<&GameState>) -> bool {
    if matches!(
        action,
        GameAction::PassPriority
            | GameAction::SubmitDecision(_)
            | GameAction::DeclareAttackers(_)
            | GameAction::DeclareBlockers(_)
            | GameAction::PlayLand(_)
    ) || state.active_player_idx != seat
        || state.players.get(seat).is_none_or(|p| p.commanders.is_empty())
        || state.step == TurnStep::End
        || state.step == TurnStep::Cleanup
    {
        return false;
    }
    let end = EventKind::StepBegins(TurnStep::End);
    if !state.battlefield.iter().any(|c| {
        c.controller == seat
            && c.definition.triggered_abilities.iter().any(|t| t.event.kind == end && t.effect.any_nested(&mints))
    }) {
        return false;
    }
    let w = super::bot::EvalWeights::default();
    let combat_counters = precombat_counter_triggers(state, seat);
    let before = if combat_counters.is_empty() {
        pending(state, seat)
    } else {
        let mut pre = state.clone();
        super::loop_hazard::drain(&mut pre, &w);
        fire_combat_counters(&mut pre, seat, &w);
        pending(&pre, seat)
    };
    let mut post = match settled {
        Some(g) => g.clone(),
        None => match GameState::accept_on(state, action.clone()) {
            Some(g) => g,
            None => return false,
        },
    };
    super::loop_hazard::drain(&mut post, &w);
    if !precombat_counter_triggers(&post, seat).is_empty() {
        fire_combat_counters(&mut post, seat, &w);
    }
    let after = pending(&post, seat);
    after > before && post.battlefield.len() as i64 + after > crate::recommend::BOARD_GATE as i64
}

/// `seat`'s beginning-of-combat triggers that put counters, while its combat
/// is still ahead this turn: Loyal Guardian's lieutenant counter on each
/// creature lands before the end step does.
fn precombat_counter_triggers(state: &GameState, seat: usize) -> Vec<(crate::card::CardId, Effect)> {
    if state.active_player_idx != seat
        || !matches!(state.step, TurnStep::Untap | TurnStep::Upkeep | TurnStep::Draw | TurnStep::PreCombatMain)
    {
        return Vec::new();
    }
    let boc = EventKind::StepBegins(TurnStep::BeginCombat);
    state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| c.definition.triggered_abilities.iter().map(move |t| (c.id, t)))
        .filter(|(_, t)| t.event.kind == boc && t.effect.any_nested(&|e| matches!(e, Effect::AddCounter { .. })))
        .map(|(id, t)| (id, t.effect.clone()))
        .collect()
}

/// Resolve [`precombat_counter_triggers`] on `g` (a probe clone).
fn fire_combat_counters(g: &mut GameState, seat: usize, w: &super::bot::EvalWeights) {
    for (id, effect) in precombat_counter_triggers(g, seat) {
        g.push_stack(
            crate::game::types::TriggerPush::new(id, seat, effect)
                .trigger_source(Some(crate::game::effects::EntityRef::Permanent(id)))
                .build(),
        );
    }
    super::loop_hazard::drain(g, w);
}

/// CR 508.1 / 603.2 — `attacks` less its attack-trigger attackers, last
/// first, until the declaration's triggers no longer grow `seat`'s end-step
/// mint past the gate: Kalonian Hydra at 525 counters doubled every creature's
/// counters into Iridescent Hornbeetle's end step, 974 Insects (fuzzed 7 seats
/// 32263 game 189). Commander seats only; probed on a clone.
pub(crate) fn trim_attacks_outgrowing(state: &GameState, seat: usize, attacks: Vec<Attack>) -> Vec<Attack> {
    let triggers_on_attack = |id| {
        state.battlefield_find(id).is_some_and(|c| c.definition.triggered_abilities.iter().any(|t| t.event.kind == EventKind::Attacks))
    };
    let end = EventKind::StepBegins(TurnStep::End);
    if state.players.get(seat).is_none_or(|p| p.commanders.is_empty())
        || !attacks.iter().any(|a| triggers_on_attack(a.attacker))
        || !state.battlefield.iter().any(|c| {
            c.controller == seat
                && c.definition.triggered_abilities.iter().any(|t| t.event.kind == end && t.effect.any_nested(&mints))
        })
    {
        return attacks;
    }
    let before = pending(state, seat);
    let outgrows = |atk: &[Attack]| {
        state.accept(GameAction::DeclareAttackers(atk.to_vec())).is_some_and(|mut post| {
            super::loop_hazard::drain(&mut post, &super::bot::EvalWeights::default());
            let after = pending(&post, seat);
            after > before && post.battlefield.len() as i64 + after > crate::recommend::BOARD_GATE as i64
        })
    };
    let mut attacks = attacks;
    while outgrows(&attacks) {
        let Some(i) = attacks.iter().rposition(|a| triggers_on_attack(a.attacker)) else { break };
        attacks.remove(i);
    }
    attacks
}

#[cfg(test)]
mod tests {
    use crate::mana::Color;
    use crate::catalog;
    use crate::game::multi_player_game;
    use crate::game::types::{GameAction, TurnStep};

    /// CR 603.2 — Pledge of Unity's counter on each of 21 creatures is 21
    /// Insects at Iridescent Hornbeetle's end step: held on a board ten short
    /// of the gate, cast on an empty one (8 seats 32240 game 263: 972 Insects).
    #[test]
    fn a_counter_spell_under_a_hornbeetle_stops_at_the_board_gate() {
        let mut g = multi_player_game(4);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, catalog::iridescent_hornbeetle());
        for _ in 0..20 {
            g.add_card_to_battlefield(0, catalog::grizzly_bears());
        }
        let pledge = g.add_card_to_hand(0, catalog::pledge_of_unity());
        g.players[0].mana_pool.add(Color::Green, 2);
        g.players[0].mana_pool.add(Color::White, 1);
        let cast =
            GameAction::CastSpell { card_id: pledge, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        assert!(!super::outgrows_board(&g, 0, &cast, None), "21 Insects fit");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 10 {
            g.add_card_to_battlefield(1, catalog::forest());
        }
        assert!(super::outgrows_board(&g, 0, &cast, None));
        g.active_player_idx = 1;
        assert!(!super::outgrows_board(&g, 0, &cast, None), "not my end step");
    }

    /// CR 603.2 / 507.1 — The Earth Crystal cast precombat doubles Loyal
    /// Guardian's beginning-of-combat counter on each creature into Iridescent
    /// Hornbeetle's end step: the cast puts no counter itself, so it read as
    /// no growth (`CRAB_POD_CONCEDE=20` 4 seats 32275 game 450: ~125 Insects,
    /// 1,025 permanents). Held near the gate, cast on a small board.
    #[test]
    fn a_counter_doubler_before_a_combat_counter_trigger_stops_at_the_board_gate() {
        let mut g = multi_player_game(4);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        let commander = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.players[0].commanders.push(commander);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, catalog::iridescent_hornbeetle());
        g.add_card_to_battlefield(0, catalog::loyal_guardian());
        for _ in 0..30 {
            g.add_card_to_battlefield(0, catalog::grizzly_bears());
        }
        let crystal = g.add_card_to_hand(0, catalog::the_earth_crystal());
        g.players[0].mana_pool.add(Color::Green, 4);
        let cast =
            GameAction::CastSpell { card_id: crystal, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        assert!(!super::outgrows_board(&g, 0, &cast, None), "66 Insects fit");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 40 {
            g.add_card_to_battlefield(1, catalog::forest());
        }
        assert!(super::outgrows_board(&g, 0, &cast, None));
        g.step = TurnStep::PostCombatMain;
        assert!(!super::outgrows_board(&g, 0, &cast, None), "combat is past");
    }

    /// CR 508.1 / 603.2 — Kalonian Hydra's attack doubles every creature's
    /// counters into Iridescent Hornbeetle's end step: it attacks on a small
    /// board, stays home near the gate (fuzzed 7 seats 32263 game 189).
    #[test]
    fn a_counter_doubling_attack_under_a_hornbeetle_stops_at_the_board_gate() {
        use crate::game::types::{Attack, AttackTarget};
        let mut g = multi_player_game(4);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, catalog::iridescent_hornbeetle());
        let hydra = g.add_card_to_battlefield(0, catalog::kalonian_hydra());
        g.clear_sickness(hydra);
        g.battlefield_find_mut(hydra).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 40);
        let attacks = vec![Attack { attacker: hydra, target: AttackTarget::Player(1) }];
        assert_eq!(super::trim_attacks_outgrowing(&g, 0, attacks.clone()).len(), 1, "40 Insects fit");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 30 {
            g.add_card_to_battlefield(1, catalog::forest());
        }
        assert!(super::trim_attacks_outgrowing(&g, 0, attacks).is_empty());
    }

    /// CR 603.2 / 614.13 — another token doubler grows Ocelot Pride's end-step
    /// mint (a Cat, then a copy of each token that entered this turn): held near
    /// the gate, cast on a small board (3 seats 32254 game 736: a Spark Double
    /// copy of Adrix and Nev took the end step from 47 permanents to 1,025).
    #[test]
    fn a_token_doubler_under_ocelot_pride_stops_at_the_board_gate() {
        let mut g = multi_player_game(4);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, catalog::ocelot_pride());
        g.add_card_to_battlefield(0, catalog::adrix_and_nev_twincasters());
        let turn = g.turn_number;
        for _ in 0..6 {
            let cat = g.add_card_to_battlefield(0, catalog::grizzly_bears());
            let c = g.battlefield_find_mut(cat).unwrap();
            c.is_token = true;
            c.entered_turn = Some(turn);
        }
        let lives = g.add_card_to_hand(0, catalog::parallel_lives());
        g.players[0].mana_pool.add(Color::Green, 4);
        let cast =
            GameAction::CastSpell { card_id: lives, target: None, additional_targets: Vec::new(), mode: None, x_value: None };
        assert!(!super::outgrows_board(&g, 0, &cast, None), "a small board takes it");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 20 {
            g.add_card_to_battlefield(1, catalog::forest());
        }
        assert!(super::outgrows_board(&g, 0, &cast, None));
    }
}
