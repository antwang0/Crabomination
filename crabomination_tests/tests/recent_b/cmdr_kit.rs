//! Scaffolding the `cmdr_dec23_*` modules share: a main-phase pod, casting and
//! activating off a full pool, combat steps, and one-line reads.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// `n` seats in seat 0's first main phase, ten Islands in each library.
pub fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

/// [`pod`] as a Commander game: each seat's commander is out of the way, in exile.
pub fn edh(n: usize) -> GameState {
    let mut g = pod(n);
    for seat in 0..n {
        let id = g.add_card_to_exile(seat, catalog::isamaru_hound_of_konda());
        g.players[seat].commanders.push(id);
    }
    g
}

pub fn flood(g: &mut GameState, seat: usize) {
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 5);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

pub fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

pub fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_hand(seat, def)
}

pub fn bury(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_graveyard(seat, def)
}

/// Seat 0's cast of `card` with `x`, off a full pool; the stack settles.
pub fn cast_x(g: &mut GameState, card: CardId, targets: &[Target], x: Option<u32>, mode: Option<usize>) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::CastSpell {
            card_id: card,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            mode,
            x_value: x,
        })
        .inspect_err(|e| eprintln!("{e:?}"))
        .is_ok();
    drain_stack(g);
    ok
}

pub fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = hand(g, 0, def);
    assert!(cast_x(g, id, targets, None, None), "{name}");
    id
}

/// Whether seat 0 may cast `def` at `targets`, on a copy of the game.
pub fn legal(g: &GameState, def: CardDefinition, targets: &[Target]) -> bool {
    let mut g = g.clone();
    let id = hand(&mut g, 0, def);
    cast_x(&mut g, id, targets, None, None)
}

pub fn activate_x(g: &mut GameState, id: CardId, index: usize, targets: &[Target], x: Option<u32>, mode: Option<usize>) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            x_value: x,
            mode,
        })
        .is_ok();
    drain_stack(g);
    ok
}

pub fn activate(g: &mut GameState, id: CardId, index: usize, targets: &[Target]) -> bool {
    activate_x(g, id, index, targets, None, None)
}

pub fn destroy(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

pub fn attack_all(g: &mut GameState, attackers: &[(CardId, usize)]) -> bool {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = g.active_player_idx;
    let list = attackers
        .iter()
        .map(|&(attacker, seat)| Attack { attacker, target: AttackTarget::Player(seat) })
        .collect();
    let ok = g.perform_action(GameAction::DeclareAttackers(list)).is_ok();
    drain_stack(g);
    ok
}

pub fn attack(g: &mut GameState, attacker: CardId, seat: usize) -> bool {
    attack_all(g, &[(attacker, seat)])
}

pub fn block(g: &mut GameState, pairs: &[(CardId, CardId)]) -> bool {
    let seat = g.battlefield_find(pairs[0].0).unwrap().controller;
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = seat;
    let ok = g.perform_action(GameAction::DeclareBlockers(pairs.to_vec())).is_ok();
    drain_stack(g);
    ok
}

/// Everyone passes until seat 0's second main phase.
pub fn combat(g: &mut GameState) {
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

pub fn begin(g: &mut GameState, seat: usize, step: TurnStep) {
    g.active_player_idx = seat;
    g.step = step;
    g.fire_step_triggers(step);
    drain_stack(g);
}

pub fn upkeep(g: &mut GameState, seat: usize) {
    begin(g, seat, TurnStep::Upkeep);
}

pub fn end_step(g: &mut GameState, seat: usize) {
    begin(g, seat, TurnStep::End);
}

pub fn script(g: &mut GameState, answers: impl IntoIterator<Item = DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

pub fn yes() -> DecisionAnswer {
    DecisionAnswer::Bool(true)
}

pub fn perm(id: CardId) -> Target {
    Target::Permanent(id)
}

pub fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).expect("on the battlefield");
    (c.power, c.toughness)
}

pub fn has(g: &GameState, id: CardId, k: Keyword) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&k)
}

pub fn count(g: &GameState, id: CardId, kind: CounterType) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(kind)
}

pub fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

pub fn tapped(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).unwrap().tapped
}

pub fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

pub fn in_hand(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].hand.iter().any(|c| c.id == id)
}

pub fn exiled(g: &GameState, id: CardId) -> bool {
    g.exile.iter().any(|c| c.id == id)
}

pub fn life(g: &GameState, seat: usize) -> i32 {
    g.players[seat].life
}

pub fn cards(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

pub fn tokens(g: &GameState, seat: usize) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == seat).map(|c| c.id).collect()
}

/// Everyone passes until `seat`'s `step`.
pub fn until(g: &mut GameState, seat: usize, step: TurnStep) {
    for _ in 0..400 {
        if g.active_player_idx == seat && g.step == step && g.stack.is_empty() {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    panic!("never reached seat {seat}'s {step:?}");
}

pub fn enters(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = bury(g, seat, def);
    let enter = Effect::Move {
        what: Selector::This,
        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
    };
    resolve(g, &enter, id, seat);
    id
}

/// `effect` resolves with `source` as its source and `seat` as its controller.
pub fn resolve(g: &mut GameState, effect: &Effect, source: CardId, seat: usize) {
    let ev = g.resolve_effect(effect, &EffectContext::for_ability(source, seat, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

/// Permanents of that name in play.
pub fn named(g: &GameState, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.definition.name == name).count()
}

/// `check` holds for one of a few streams: a random creature may well not
/// outlive its own entry.
pub fn some_stream(check: impl Fn(&mut GameState) -> bool) {
    assert!((0..12).any(|seed| {
        let mut g = pod(2);
        g.rng.reseed(seed);
        check(&mut g)
    }));
}

/// `def` as the top card of `seat`'s library.
pub fn on_top(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_library(seat, def);
    g.players[seat].library.rotate_right(1);
    id
}
