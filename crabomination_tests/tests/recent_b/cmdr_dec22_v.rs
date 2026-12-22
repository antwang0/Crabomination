//! `decks::cmdr_dec22_v` — Commander cards, ranks 25,000-26,000.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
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

fn flood(g: &mut GameState, seat: usize) {
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 5);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect(name);
    drain_stack(g);
    id
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).unwrap();
    (c.power, c.toughness)
}

fn has(g: &GameState, id: CardId, k: Keyword) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&k)
}

fn p1p1(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne)
}

fn perm(id: CardId) -> Target {
    Target::Permanent(id)
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn enters(g: &mut GameState, def: CardDefinition) -> CardId {
    cast(g, def, &[])
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(seat) }]))
        .expect("attack");
    drain_stack(g);
}

fn tokens(g: &GameState, seat: usize) -> usize {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == seat).count()
}

fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_hand(seat, def)
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn life(g: &GameState, seat: usize) -> i32 {
    g.players[seat].life
}

#[test]
fn scarabs_and_runemarks_read_the_table() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::black_scarab(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (2, 2));
    ready(&mut g, 2, catalog::gangrenous_zombies());
    assert_eq!(pt(&g, bear), (4, 4), "any opponent's black permanent");
    cast(&mut g, catalog::mardu_runemark(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (6, 6));
    assert!(has(&g, bear, Keyword::FirstStrike), "Black Scarab is white");
}

#[test]
fn an_opponent_picks_evangelizes_convert_from_their_own_board() {
    let mut g = pod(3);
    let ids = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears())];
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::evangelize(), &[]);
    assert_eq!(ids.iter().filter(|&&i| g.battlefield_find(i).unwrap().controller == 0).count(), 1);
    assert_eq!(g.battlefield_find(mine).unwrap().controller, 0);
}

#[test]
fn harmony_of_nature_pays_four_a_creature() {
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    let ids: Vec<_> = g.battlefield.iter().map(|c| c.id).collect();
    script(&mut g, vec![DecisionAnswer::Cards(ids)]);
    cast(&mut g, catalog::harmony_of_nature(), &[]);
    assert_eq!(life(&g, 0), 32);
}

#[test]
fn red_ward_stays_on_its_creature() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ward = cast(&mut g, catalog::red_ward(), &[perm(bear)]);
    assert!(on_board(&g, ward) && has(&g, bear, Keyword::Protection(Color::Red)));
}

#[test]
fn phantasmal_form_adds_to_colors_and_types() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::phantasmal_form(), &[perm(wurm)]);
    let c = g.computed_permanent(wurm).unwrap();
    assert_eq!((c.power, c.toughness), (3, 3));
    assert!(c.colors.contains(&Color::Blue) && c.colors.contains(&Color::Green));
    assert_eq!(c.subtypes().creature_types.len(), 2);
}

#[test]
fn obscura_ascendancy_counts_up_one_mana_value_at_a_time() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::obscura_ascendancy());
    let souls = |g: &GameState| g.battlefield_find(id).unwrap().counter_count(CounterType::Soul);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(souls(&g), 0);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!((souls(&g), tokens(&g, 0)), (1, 1));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(souls(&g), 1);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(souls(&g), 2);
    let spirit = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Soul, 3);
    assert_eq!(pt(&g, spirit), (5, 5));
}

#[test]
fn elder_mastery_empties_the_damaged_players_hand() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::elder_mastery(), &[perm(bear)]);
    for seat in 1..3 {
        for _ in 0..3 {
            hand(&mut g, seat, catalog::island());
        }
    }
    attack(&mut g, bear, 2);
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
        drain_stack(&mut g);
    }
    assert_eq!((g.players[1].hand.len(), g.players[2].hand.len()), (3, 1));
}

#[test]
fn expedition_lookout_leaves_its_post_when_a_graveyard_is_deep() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::expedition_lookout());
    g.step = TurnStep::DeclareAttackers;
    let go = |g: &mut GameState| {
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: id,
            target: AttackTarget::Player(1),
        }]))
        .is_ok()
    };
    assert!(!go(&mut g));
    for _ in 0..8 {
        g.add_card_to_graveyard(2, catalog::island());
    }
    assert!(has(&g, id, Keyword::Unblockable));
    assert!(go(&mut g));
}

#[test]
fn supernatural_rescue_taps_on_cast_and_flashes_beside_a_spirit() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = [ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 2, catalog::craw_wurm())];
    g.active_player_idx = 1;
    let id = hand(&mut g, 0, catalog::supernatural_rescue());
    flood(&mut g, 0);
    let go = |g: &mut GameState| {
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastSpell {
                card_id: id,
                target: Some(perm(bear)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(!go(&mut g));
    ready(&mut g, 0, catalog::tower_geist());
    assert!(go(&mut g));
    assert_eq!(pt(&g, bear), (3, 4));
    assert!(theirs.iter().any(|&t| g.battlefield_find(t).unwrap().tapped));
}

#[test]
fn warden_of_the_wall_wakes_off_turn() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::warden_of_the_wall());
    assert!(!g.computed_permanent(id).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    g.active_player_idx = 2;
    assert_eq!(pt(&g, id), (2, 3));
    assert!(has(&g, id, Keyword::Flying));
}

#[test]
fn storm_entity_counts_the_other_spells() {
    let mut g = pod(2);
    for _ in 0..2 {
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    }
    let id = enters(&mut g, catalog::storm_entity());
    assert_eq!(p1p1(&g, id), 2);
    let ctx = EffectContext::for_ability(id, 0, None);
    g.resolve_effect(&Effect::ExileAndReturnToOwner { what: Selector::This }, &ctx).unwrap();
    assert_eq!(p1p1(&g, id), 3, "blinked, it counts its own cast too");
}

#[test]
fn predators_gambit_wants_a_lone_wolf() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::predators_gambit(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::Intimidate), "its controller's board, not the Aura's");
    ready(&mut g, 1, catalog::craw_wurm());
    assert!(!has(&g, bear, Keyword::Intimidate));
}

#[test]
fn rage_forger_pings_with_countered_attackers() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::rage_forger());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    attack(&mut g, bear, 1);
    assert_eq!(life(&g, 1) + life(&g, 2), 39, "the bear's damage, not the Forger's own attack");
}
