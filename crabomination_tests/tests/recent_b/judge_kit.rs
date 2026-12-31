//! What the later `judge_calls_*` modules share: [`super::cmdr_kit`] with every card as Commander prints it.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

pub use super::cmdr_kit::*;

/// `n` seats of a Commander game (a duel keeps some rules its bots were trained under).
/// Each seat's commander waits in its command zone.
pub fn pod(n: usize) -> GameState {
    let mut g = super::cmdr_kit::pod(n);
    for seat in 0..n {
        g.seat_commanders(seat, vec![catalog::isamaru_hound_of_konda()]);
    }
    g
}

/// `def` with the text a Commander game gives it.
pub fn now(def: CardDefinition) -> CardDefinition {
    catalog::commander_text(&def).unwrap_or(def)
}

pub fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    super::cmdr_kit::ready(g, seat, now(def))
}

pub fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    super::cmdr_kit::hand(g, seat, now(def))
}

pub fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    super::cmdr_kit::cast(g, now(def), targets)
}

pub fn enters(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = super::cmdr_kit::enters(g, seat, now(def));
    settle(g);
    id
}

/// An effect outside any resolution, and the check that follows it.
pub fn resolve(g: &mut GameState, effect: &Effect, source: CardId, seat: usize) {
    super::cmdr_kit::resolve(g, effect, source, seat);
    settle(g);
}

/// "Destroy it", and state-based actions after.
pub fn destroy(g: &mut GameState, id: CardId) {
    super::cmdr_kit::destroy(g, id);
    settle(g);
}

/// State-based actions, and what they trigger.
pub fn settle(g: &mut GameState) {
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

/// `seat`'s cast of `def` with `x`, left on the stack.
pub fn announce_x(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target], x: Option<u32>) -> CardId {
    let name = def.name;
    flood(g, seat);
    let card_id = hand(g, seat, def);
    g.priority.player_with_priority = seat;
    let cast = GameAction::CastSpell {
        card_id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: x,
    };
    g.perform_action(cast).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    card_id
}

pub fn announce(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> CardId {
    announce_x(g, seat, def, targets, None)
}

/// `seat`'s cast, resolved.
pub fn cast_by(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> CardId {
    let id = announce(g, seat, def, targets);
    drain_stack(g);
    id
}

/// Seat 0's cast of a permanent that asks "enter as a copy of", answered `of`.
pub fn cast_copy(g: &mut GameState, def: CardDefinition, of: CardId) -> CardId {
    script(g, [DecisionAnswer::Cards(vec![of])]);
    cast(g, def, &[])
}

pub fn put(g: &mut GameState, id: CardId, kind: CounterType, n: u32) {
    g.battlefield_find_mut(id).unwrap().add_counters(kind, n);
}

pub fn plus(g: &mut GameState, id: CardId, n: u32) {
    put(g, id, CounterType::PlusOnePlusOne, n);
}

/// `seat`'s planeswalker with `n` loyalty.
pub fn walker(g: &mut GameState, seat: usize, def: CardDefinition, n: u32) -> CardId {
    let id = ready(g, seat, def);
    let c = g.battlefield_find_mut(id).unwrap();
    let had = c.counter_count(CounterType::Loyalty);
    c.remove_counters(CounterType::Loyalty, had);
    c.add_counters(CounterType::Loyalty, n);
    id
}

pub fn loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) -> bool {
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: index, target, x_value: None }).is_ok();
    drain_stack(g);
    ok
}

pub fn swing_at(g: &mut GameState, attacker: CardId, target: AttackTarget) -> bool {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = g.active_player_idx;
    let ok = g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target }])).is_ok();
    drain_stack(g);
    ok
}

/// `seat` activates; the ability stays on the stack.
pub fn activate_by(g: &mut GameState, seat: usize, id: CardId, index: usize, targets: &[Target]) -> bool {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        x_value: None,
        mode: None,
    })
    .is_ok()
}

pub fn equip(g: &mut GameState, equipment: CardId, target: CardId) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(GameAction::Equip { equipment, target }).is_ok();
    drain_stack(g);
    ok
}

pub fn draws(g: &mut GameState, seat: usize, k: i32) {
    resolve(g, &Effect::Draw { who: Selector::You, amount: Value::Const(k) }, CardId(0), seat);
}

pub fn gains(g: &mut GameState, seat: usize, k: i32) {
    resolve(g, &Effect::GainLife { who: Selector::You, amount: Value::Const(k) }, CardId(0), seat);
}

pub fn flying(g: &GameState, id: CardId) -> bool {
    has(g, id, Keyword::Flying)
}

pub fn name(g: &GameState, id: CardId) -> &'static str {
    g.battlefield_find(id).unwrap().definition.name
}

/// Blocks are declared (if any), and damage dealt; seat 0's second main phase.
pub fn fight_out(g: &mut GameState, attackers: &[(CardId, usize)], blocks: &[(CardId, CardId)]) {
    assert!(attack_all(g, attackers));
    if !blocks.is_empty() {
        assert!(block(g, blocks));
    }
    combat(g);
}

/// What the scripted decider was asked, for a failing test's message.
pub fn asked(g: &GameState) -> String {
    format!("{:?}", g.decider.kind())
}

/// The permanents of that name, in play order.
pub fn of_name(g: &GameState, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.definition.name == name).map(|c| c.id).collect()
}

/// Whether `seat` could cast `def` at `targets` right now, mana aside.
pub fn may_cast(g: &GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> bool {
    let mut g = g.clone();
    flood(&mut g, seat);
    let card_id = hand(&mut g, seat, def);
    g.priority.player_with_priority = seat;
    let (target, additional_targets) = (targets.first().cloned(), targets.iter().skip(1).cloned().collect());
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: None }).is_ok()
}

/// Reads chapter `n` of the Saga `id` in its controller's next precombat main phase.
pub fn chapter(g: &mut GameState, id: CardId, n: u32) {
    g.battlefield_find_mut(id).unwrap().remove_counters(CounterType::Lore, 99);
    put(g, id, CounterType::Lore, n - 1);
    g.active_player_idx = g.battlefield_find(id).unwrap().controller;
    g.step = TurnStep::Draw;
    while g.step != TurnStep::PreCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(g);
    settle(g);
}

/// `seat` is a person while `act` runs and resolves; every question on the way gets the next answer.
pub fn answering(g: &mut GameState, seat: usize, answers: &[DecisionAnswer], act: impl FnOnce(&mut GameState)) {
    g.players[seat].wants_ui = true;
    act(g);
    let mut left = answers.iter();
    for _ in 0..60 {
        if let Some(q) = &g.pending_decision {
            let a = left.next().unwrap_or_else(|| panic!("no answer to {:?}", q.decision)).clone();
            let was = format!("{:?}", q.decision);
            g.perform_action(GameAction::SubmitDecision(a.clone())).unwrap_or_else(|e| panic!("{a:?} to {was}: {e:?}"));
        } else if g.stack.is_empty() {
            break;
        } else {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
    }
    assert!(left.next().is_none(), "answers left over");
    g.players[seat].wants_ui = false;
}
