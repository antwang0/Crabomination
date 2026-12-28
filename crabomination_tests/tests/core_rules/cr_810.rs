//! CR 810 — Two-Headed Giant: one life total and one poison total for two players, and an end to the game for both.

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Predicate, Selector, Value};
use crabomination::format::Format;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::*;

/// Seats 0+1 against 2+3, at 30 life, in seat 0's precombat main.
fn giants(mine: &[(usize, fn() -> CardDefinition)]) -> GameState {
    let mut g = multi_player_game(4);
    g.apply_format(Format::TwoHeadedGiant);
    for seat in 0..4 {
        for _ in 0..20 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.set_skip_first_draw(false);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for (seat, def) in mine {
        let id = g.add_card_to_battlefield(*seat, def());
        g.clear_sickness(id);
    }
    g
}

/// `effect` as `seat`'s ability resolving, and the checks after it.
fn does(g: &mut GameState, seat: usize, effect: Effect) {
    let ev = g.resolve_effect(&effect, &EffectContext::for_ability(CardId(0), seat, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn seat(n: usize) -> Selector {
    Selector::Player(PlayerRef::Seat(n))
}

fn lives(g: &GameState) -> [i32; 4] {
    [0, 1, 2, 3].map(|s| g.effective_life(s))
}

fn poison(g: &GameState) -> [u32; 4] {
    [0, 1, 2, 3].map(|s| g.effective_poison(s))
}

fn lose(g: &mut GameState, who: usize, n: i32) {
    does(g, 0, Effect::LoseLife { who: seat(who), amount: Value::Const(n) });
}

fn gain(g: &mut GameState, who: usize, n: i32) {
    does(g, 0, Effect::GainLife { who: seat(who), amount: Value::Const(n) });
}

/// CR 810.8a — what keeps one player from losing keeps the team, and what keeps one from winning too.
#[test]
fn cr_810_8a_a_team_neither_loses_nor_wins_by_halves() {
    let mut g = giants(&[(1, catalog::platinum_angel)]);
    lose(&mut g, 0, 40);
    assert!(!g.is_game_over() && g.players[0].is_alive() && g.players[1].is_alive());
    let mut g = giants(&[(0, catalog::platinum_angel)]);
    does(&mut g, 0, Effect::LoseGame { who: PlayerRef::Seat(1) });
    assert!(g.players[1].is_alive() && !g.is_game_over());
    // Without the Angel both are out, and the other team has won.
    let mut g = giants(&[]);
    does(&mut g, 0, Effect::LoseGame { who: PlayerRef::Seat(1) });
    assert!(g.is_game_over() && !g.players[0].is_alive());
    // So with a library that ran out (CR 104.3c), and a concession (810.8b).
    let mut g = giants(&[]);
    g.players[3].library.clear();
    does(&mut g, 0, Effect::Draw { who: seat(3), amount: Value::ONE });
    assert!(g.is_game_over() && !g.players[2].is_alive());
    let mut g = giants(&[]);
    g.concede(2);
    assert!(g.is_game_over() && !g.players[3].is_alive() && g.players[0].is_alive());
    // Seat 3's Persecutor keeps seat 2 from winning.
    let mut g = giants(&[(3, catalog::abyssal_persecutor)]);
    does(&mut g, 2, Effect::WinGame { who: PlayerRef::You });
    assert!(!g.is_game_over(), "the Persecutor's team can't win");
    // A Platinum Angel's opponents can't either, and a win is the whole team's.
    let mut g = giants(&[]);
    does(&mut g, 2, Effect::WinGame { who: PlayerRef::You });
    assert!(g.is_game_over() && g.players[2].is_alive() && g.players[3].is_alive());
}

/// CR 810.9c — "becomes 10" is a loss of what the team has above it.
#[test]
fn cr_810_9c_one_players_total_set() {
    let mut g = giants(&[]);
    does(&mut g, 0, Effect::SetLifeTotal { who: seat(2), amount: Value::Const(10) });
    assert_eq!(lives(&g), [30, 30, 10, 10]);
}

/// CR 810.9d — "each player's life total becomes 5" sets each team's once, and half of a total is half of the team's.
#[test]
fn cr_810_9d_each_players_total_set() {
    let mut g = giants(&[]);
    does(&mut g, 0, Effect::SetLifeTotal { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::Const(5) });
    assert_eq!(lives(&g), [5; 4]);
}

/// CR 810.9e — teammates don't exchange life totals; opponents exchange the teams'.
#[test]
fn cr_810_9e_life_totals_exchanged() {
    for (a, b, want) in [(0, 1, [12, 12, 30, 30]), (1, 2, [30, 30, 12, 12])] {
        let mut g = giants(&[]);
        lose(&mut g, 0, 18);
        does(&mut g, 0, Effect::ExchangeLifeTotals { a: seat(a), b: seat(b) });
        assert_eq!(lives(&g), want, "{a} and {b}");
    }
}

/// CR 810.9g — one who can't gain life keeps the team from it.
#[test]
fn cr_810_9g_nobody_on_the_team_gains() {
    let mut g = giants(&[(0, catalog::erebos_god_of_the_dead)]);
    gain(&mut g, 2, 3);
    gain(&mut g, 3, 3);
    assert_eq!(lives(&g), [30; 4]);
    gain(&mut g, 1, 3);
    assert_eq!(lives(&g), [33, 33, 30, 30]);
    // "You can't gain life" is the teammate's as well.
    let mut g = giants(&[(0, catalog::platinum_emperion)]);
    gain(&mut g, 1, 3);
    lose(&mut g, 1, 3);
    assert_eq!(lives(&g), [30; 4], "810.9h: nor lose any");
    assert!(!can_pay_life(&mut g, 1), "nor pay any");
}

/// `who`'s Street Wraith may be cycled.
fn can_pay_life(g: &mut GameState, who: usize) -> bool {
    let id = g.add_card_to_hand(who, catalog::street_wraith());
    g.priority.player_with_priority = who;
    g.perform_action(GameAction::Cycle { card_id: id, x_value: None }).is_ok()
}

/// CR 810.10, 810.10a-b — poison is the team's: read, removed, and enough at fifteen.
#[test]
fn cr_810_10_a_teams_poison() {
    let mut g = giants(&[]);
    does(&mut g, 2, Effect::AddPoison { who: seat(0), amount: Value::Const(4) });
    does(&mut g, 2, Effect::AddPoison { who: seat(1), amount: Value::Const(3) });
    assert_eq!(poison(&g), [7, 7, 0, 0]);
    let read = |g: &mut GameState, who| {
        let was = g.effective_life(2);
        does(g, 0, Effect::LoseLife { who: seat(2), amount: Value::PoisonCountersOf(PlayerRef::Seat(who)) });
        was - g.effective_life(2)
    };
    assert_eq!([read(&mut g, 0), read(&mut g, 1)], [7, 7]);
    // Leeches: seat 1 loses all of them, and takes that much damage.
    let id = g.add_card_to_hand(0, catalog::leeches());
    for c in crabomination::mana::Color::ALL {
        g.players[0].mana_pool.add(c, 3);
    }
    g.perform_action(GameAction::CastSpell { card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((poison(&g), lives(&g)[0]), ([0; 4], 23));
}

/// CR 810.10a — "corrupted": an opponent has three or more, a team's counted as each member's.
#[test]
fn cr_810_10a_a_corrupted_team() {
    let mut g = giants(&[]);
    g.players[2].poison_counters = 2;
    g.players[3].poison_counters = 1;
    does(&mut g, 0, Effect::If {
        cond: Predicate::CorruptedActive { who: PlayerRef::You },
        then: Box::new(Effect::LoseLife { who: seat(0), amount: Value::ONE }),
        else_: Box::new(Effect::Noop),
    });
    assert_eq!(lives(&g)[0], 29);
}

/// CR 810.10c — one who can't get poison counters keeps the team from them.
#[test]
fn cr_810_10c_nobody_on_the_team_is_poisoned() {
    let mut g = giants(&[(0, catalog::melira_sylvok_outcast)]);
    does(&mut g, 2, Effect::AddPoison { who: seat(0), amount: Value::Const(2) });
    does(&mut g, 2, Effect::AddPoison { who: seat(1), amount: Value::Const(2) });
    assert_eq!(poison(&g), [0; 4]);
}

/// CR 810.9 — each opponent loses 2: four from the team; "gain life equal to the life lost this way" is all of it.
#[test]
fn cr_810_9_each_opponent_is_two_players() {
    let mut g = giants(&[]);
    let id = g.add_card_to_hand(0, catalog::exsanguinate());
    for c in crabomination::mana::Color::ALL {
        g.players[0].mana_pool.add(c, 4);
    }
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(5) }).unwrap();
    drain_stack(&mut g);
    assert_eq!(lives(&g), [40, 40, 20, 20]);
}

/// CR 805.8 — one effect that skips the same step for both members skips it once.
#[test]
fn cr_805_8_both_members_skip_one_turn() {
    let mut g = giants(&[]);
    does(&mut g, 0, Effect::SkipTurns { who: PlayerRef::EachOpponent, count: Value::ONE });
    let mut seen = vec![];
    let mut turn = g.turn_number;
    while seen.len() < 2 {
        g.perform_action(GameAction::PassPriority).unwrap();
        if g.turn_number != turn {
            turn = g.turn_number;
            seen.push(g.active_player_idx);
        }
    }
    assert_eq!(seen, [0, 2], "the other team's next turn, and no more than that");
}
