//! CR 503.1 — the upkeep step has no turn-based actions: fading, vanishing,
//! cumulative upkeep, echo, impending, a Case's "to solve" and rad counters are
//! triggered abilities (`game/keyword_ticks.rs`; Commander games), as are madness
//! (CR 702.35a, `game/madness.rs`) and a Siege's defeat (CR 310.12b).

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    for seat in 0..n {
        for _ in 0..20 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

/// Seat 0's next upkeep, its triggers still on the stack.
fn upkeep(g: &mut GameState) {
    g.active_player_idx = 0;
    g.step = TurnStep::Untap;
    g.priority.player_with_priority = 0;
    while g.step != TurnStep::Upkeep {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

fn count(g: &GameState, id: CardId, kind: CounterType) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(kind)
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

/// CR 503.1a / 702.24a, 702.30a, 702.32a, 702.63a — each waits on the stack for
/// a response, and ticks as it resolves.
#[test]
fn cr_503_1_upkeep_keywords_use_the_stack() {
    let mut g = pod(3);
    let remora = ready(&mut g, 0, catalog::mystic_remora());
    let echo = ready(&mut g, 0, catalog::avalanche_riders());
    let fading = ready(&mut g, 0, catalog::blastoderm());
    let vanishing = ready(&mut g, 0, catalog::keldon_marauders());
    g.battlefield_find_mut(fading).unwrap().add_counters(CounterType::Fade, 3);
    g.battlefield_find_mut(vanishing).unwrap().add_counters(CounterType::Time, 2);
    upkeep(&mut g);
    assert_eq!(g.stack.len(), 4);
    assert_eq!(count(&g, remora, CounterType::Age), 0);
    assert_eq!((count(&g, fading, CounterType::Fade), count(&g, vanishing, CounterType::Time)), (3, 2));
    assert!(on_board(&g, echo));
    drain_stack(&mut g);
    assert!(!on_board(&g, remora) && !on_board(&g, echo), "nothing to pay with");
    assert_eq!((count(&g, fading, CounterType::Fade), count(&g, vanishing, CounterType::Time)), (2, 1));
}

/// CR 702.24a — a countered cumulative upkeep adds no age counter and asks for
/// nothing; CR 702.30a — a countered echo isn't owed at a later upkeep.
#[test]
fn cr_702_24a_and_702_30a_a_countered_tick_does_nothing() {
    let mut g = pod(3);
    let remora = ready(&mut g, 0, catalog::mystic_remora());
    let echo = ready(&mut g, 0, catalog::avalanche_riders());
    upkeep(&mut g);
    g.stack.clear();
    assert_eq!(count(&g, remora, CounterType::Age), 0);
    upkeep(&mut g);
    assert_eq!(g.stack.len(), 1, "the Remora's alone");
    drain_stack(&mut g);
    assert!(on_board(&g, echo));
}

/// CR 400.7 — blinked in response, the permanent is a new object the trigger
/// doesn't know.
#[test]
fn cr_400_7_a_blinked_permanent_skips_its_waiting_tick() {
    let mut g = pod(2);
    let fading = ready(&mut g, 0, catalog::blastoderm());
    upkeep(&mut g);
    let ctx = EffectContext::for_ability(fading, 0, None);
    g.resolve_effect(&Effect::ExileAndReturnToOwner { what: Selector::This }, &ctx).unwrap();
    let fresh = count(&g, fading, CounterType::Fade);
    drain_stack(&mut g);
    assert_eq!(count(&g, fading, CounterType::Fade), fresh);
}

/// CR 701.21a — a permanent that changed hands while its tick waited can't be
/// sacrificed by the player who no longer controls it.
#[test]
fn cr_701_21a_a_stolen_permanent_isnt_sacrificed_by_its_old_controller() {
    let mut g = pod(2);
    let remora = ready(&mut g, 0, catalog::mystic_remora());
    upkeep(&mut g);
    g.battlefield_find_mut(remora).unwrap().controller = 1;
    drain_stack(&mut g);
    assert!(on_board(&g, remora));
}

/// CR 702.24a — "you may pay": a prompting player can decline a cost with no mana
/// in it, and "doesn't pay" triggers fire (Thought Lash exiles the library).
#[test]
fn cr_702_24a_a_nonmana_cumulative_upkeep_may_be_declined() {
    let mut g = pod(2);
    let lash = ready(&mut g, 0, catalog::thought_lash());
    g.players[0].wants_ui = true;
    upkeep(&mut g);
    drain_stack(&mut g);
    assert!(g.pending_decision.is_some());
    g.submit_decision(DecisionAnswer::Bool(false)).expect("decline");
    drain_stack(&mut g);
    assert!(!on_board(&g, lash));
    assert!(g.players[0].library.is_empty());
}

/// CR 702.24a — the payer chooses what the sacrifices are.
#[test]
fn cr_702_24a_the_payer_picks_the_sacrifices() {
    let mut g = pod(2);
    let golem = ready(&mut g, 0, catalog::phyrexian_soulgorger());
    let fodder: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    g.players[0].wants_ui = true;
    upkeep(&mut g);
    drain_stack(&mut g);
    g.submit_decision(DecisionAnswer::Bool(true)).expect("pay");
    g.submit_decision(DecisionAnswer::Cards(vec![fodder[2]])).expect("pick");
    drain_stack(&mut g);
    assert!(on_board(&g, golem));
    assert_eq!(fodder.iter().map(|&f| on_board(&g, f)).collect::<Vec<_>>(), [true, true, false]);
}

/// CR 122.1i / 729.1 — radiation is a sourceless trigger under the active
/// player, put on the stack as their precombat main phase begins.
#[test]
fn cr_729_1_radiation_is_a_trigger() {
    let mut g = pod(3);
    g.players[0].rad_counters = 2;
    g.players[1].rad_counters = 1;
    g.players[0].library.clear();
    for def in [catalog::grizzly_bears(), catalog::grizzly_bears(), catalog::island(), catalog::island()] {
        g.add_card_to_library(0, def);
    }
    let nonland_on_top = g.players[0].library.iter().take(2).filter(|c| !c.definition.is_land()).count();
    g.step = TurnStep::Upkeep;
    g.priority.player_with_priority = 0;
    while g.step != TurnStep::PreCombatMain {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
    assert_eq!((g.stack.len(), g.players[0].graveyard.len()), (1, 0));
    let drawn = g.players[0].hand.len();
    drain_stack(&mut g);
    assert_eq!(g.players[0].graveyard.len(), 2);
    assert_eq!(g.players[1].rad_counters, 1);
    assert!(drawn > 0 || nonland_on_top > 0);
    assert_eq!(20 - g.players[0].life, 2 - g.players[0].rad_counters as i32, "a life per counter shed");
}

/// The duel's in-place sweep is unchanged until its nets retrain.
#[test]
fn a_duel_ticks_in_place() {
    let mut g = two_player_game();
    let fading = ready(&mut g, 0, catalog::blastoderm());
    g.battlefield_find_mut(fading).unwrap().add_counters(CounterType::Fade, 3);
    upkeep(&mut g);
    assert!(g.stack.is_empty());
    assert_eq!(count(&g, fading, CounterType::Fade), 2);
}

fn discard_one(g: &mut GameState, seat: usize) {
    let source = g.battlefield.iter().next().map(|c| c.id).unwrap_or(CardId(0));
    let ctx = EffectContext::for_ability(source, seat, None);
    let discard = Effect::Discard { who: Selector::You, amount: Value::ONE, random: false };
    let ev = g.resolve_effect(&discard, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
}

/// CR 702.35a — the cast is a trigger's: the card waits in exile, and only the
/// trigger's resolution pays for it.
#[test]
fn cr_702_35a_madness_waits_on_the_stack() {
    let mut g = pod(3);
    let temper = g.add_card_to_hand(0, catalog::fiery_temper());
    g.players[0].mana_pool.add(Color::Red, 1);
    discard_one(&mut g, 0);
    assert_eq!(g.stack.len(), 1);
    assert!(g.exile.iter().any(|c| c.id == temper));
    assert_eq!(g.players[0].mana_pool.total(), 1);
    drain_stack(&mut g);
    assert_eq!(g.players.iter().map(|p| p.life).sum::<i32>(), 57);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == temper));
}

/// CR 702.35a — uncast, the card goes to its owner's graveyard as the trigger
/// resolves; with the trigger countered, it stays in exile.
#[test]
fn cr_702_35a_an_uncast_madness_card_goes_to_the_graveyard() {
    for countered in [false, true] {
        let mut g = pod(2);
        let temper = g.add_card_to_hand(0, catalog::fiery_temper());
        discard_one(&mut g, 0);
        if countered {
            g.stack.clear();
        }
        drain_stack(&mut g);
        assert_eq!(g.players[0].graveyard.iter().any(|c| c.id == temper), !countered);
    }
}

/// CR 702.35a / 601.2c — a prompting owner may decline, and names the target.
#[test]
fn cr_702_35a_a_player_chooses_the_madness_cast_and_its_target() {
    let mut g = pod(3);
    g.add_card_to_hand(0, catalog::fiery_temper());
    g.players[0].mana_pool.add(Color::Red, 1);
    discard_one(&mut g, 0);
    g.players[0].wants_ui = true;
    drain_stack(&mut g);
    g.submit_decision(DecisionAnswer::Bool(true)).expect("cast it");
    g.submit_decision(DecisionAnswer::Target(Target::Player(2))).expect("aim it");
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, g.players[2].life), (20, 17));
}

/// CR 310.12b — a defeated Siege's back face is cast: the trigger, then the
/// spell, can each be answered.
#[test]
fn cr_310_12b_a_defeated_siege_is_cast_transformed() {
    let mut g = pod(3);
    let siege = ready(&mut g, 0, catalog::invasion_of_fiora());
    let c = g.battlefield_find_mut(siege).unwrap();
    c.protected_by = Some(1);
    c.counters.remove(&CounterType::Defense);
    g.check_state_based_actions();
    assert_eq!(g.stack.len(), 1);
    assert!(on_board(&g, siege), "still a battle while the trigger waits");
    let cast = g.players[0].spells_cast_this_game_turn;
    drain_stack(&mut g);
    assert_eq!(g.players[0].spells_cast_this_game_turn, cast + 1);
    let c = g.battlefield_find(siege).expect("Marchesa");
    assert_eq!(c.definition.name, "Marchesa, Resolute Monarch");
}

/// CR 704.5v — with its trigger countered, the Siege is put into the graveyard.
#[test]
fn cr_704_5v_a_siege_whose_trigger_was_countered_dies() {
    let mut g = pod(2);
    let siege = ready(&mut g, 0, catalog::invasion_of_fiora());
    let c = g.battlefield_find_mut(siege).unwrap();
    c.protected_by = Some(1);
    c.counters.remove(&CounterType::Defense);
    g.check_state_based_actions();
    g.stack.clear();
    g.check_state_based_actions();
    assert!(g.players[0].graveyard.iter().any(|c| c.id == siege));
}

/// CR 701.54a — the tempted player chooses their Ring-bearer.
#[test]
fn cr_701_54a_the_tempted_player_names_the_ring_bearer() {
    let mut g = pod(2);
    let big = ready(&mut g, 0, catalog::craw_wurm());
    let small = ready(&mut g, 0, catalog::grizzly_bears());
    let tempt = |g: &mut GameState| {
        let id = g.add_card_to_battlefield(0, catalog::mirrormere_guardian());
        let ctx = EffectContext::for_ability(id, 0, None);
        let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
        g.dispatch_triggers_for_events(&ev);
        drain_stack(g);
    };
    tempt(&mut g);
    assert_eq!(g.effective_ring_bearer(0), Some(big));
    g.players[0].wants_ui = true;
    tempt(&mut g);
    g.submit_decision(DecisionAnswer::Cards(vec![small])).expect("pick");
    assert_eq!(g.effective_ring_bearer(0), Some(small));
}

/// CR 702.50a — epic's copy is a delayed trigger's, once per upkeep.
#[test]
fn cr_702_50a_epic_copies_from_a_trigger() {
    let mut g = pod(2);
    let swarm = g.add_card_to_hand(0, catalog::endless_swarm());
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::island());
    }
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 8);
    }
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: swarm,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    let snakes = |g: &GameState| g.battlefield.iter().filter(|c| c.is_token).count();
    assert_eq!(snakes(&g), 3);
    upkeep(&mut g);
    assert_eq!((g.stack.len(), snakes(&g)), (1, 3));
    drain_stack(&mut g);
    assert_eq!(snakes(&g), 6);
}
