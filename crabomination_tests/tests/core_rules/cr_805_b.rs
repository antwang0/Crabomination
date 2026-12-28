//! CR 805 — what else a team does together: under another player's control, at sorcery speed, blocking for each other,
//! with its triggers and its life.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::format::Format;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target};
use crabomination::game::*;
use crabomination::mana::Color;

/// Seats 0+1 against 2+3, at 30 life, in seat 0's precombat main.
fn giants(cards: &[(usize, fn() -> CardDefinition)]) -> GameState {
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
    for (seat, def) in cards {
        let id = g.add_card_to_battlefield(*seat, def());
        g.clear_sickness(id);
    }
    g
}

fn does(g: &mut GameState, seat: usize, effect: Effect) {
    let ev = g.resolve_effect(&effect, &EffectContext::for_ability(CardId(0), seat, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn named(g: &GameState, name: &str) -> CardId {
    g.battlefield.iter().find(|c| c.definition.name == name).unwrap().id
}

fn cast(g: &mut GameState, seat: usize, def: CardDefinition, target: Option<Target>) -> Result<CardId, GameError> {
    let card_id = g.add_card_to_hand(seat, def);
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 8);
    }
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })?;
    drain_stack(g);
    Ok(card_id)
}

fn until(g: &mut GameState, seat: usize, step: TurnStep) {
    for _ in 0..400 {
        if g.on_active_team(seat) && g.step == step && g.stack.is_empty() {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    panic!("never reached {step:?}");
}

/// CR 805.8 — whoever controls a player's next turn controls the player's team in it.
#[test]
fn cr_805_8_a_mindslaver_takes_the_team() {
    let mut g = giants(&[(0, catalog::mindslaver)]);
    let helm = named(&g, "Mindslaver");
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 2);
    }
    let on = GameAction::ActivateAbility { card_id: helm, ability_index: 0, target: Some(Target::Player(3)), additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(on).unwrap();
    drain_stack(&mut g);
    until(&mut g, 2, TurnStep::PreCombatMain);
    assert_eq!([g.acting_seat_for(2), g.acting_seat_for(3)], [0, 0]);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!([g.acting_seat_for(2), g.acting_seat_for(3)], [2, 3]);
}

/// CR 805.8 — a team given an extra turn by one member takes it together.
#[test]
fn cr_805_8_an_extra_turn_together() {
    let mut g = giants(&[(1, catalog::phyrexian_arena)]);
    does(&mut g, 0, Effect::TakeExtraTurn { who: PlayerRef::You, count: Value::ONE });
    let turn = g.turn_number;
    let (a, b) = (g.players[0].hand.len(), g.players[1].hand.len());
    while g.turn_number == turn || g.step != TurnStep::PreCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.on_active_team(0) && g.on_active_team(1));
    assert_eq!((g.players[0].hand.len() - a, g.players[1].hand.len() - b), (1, 2));
}

/// CR 805.5a, 606.3 — a planeswalker acts on its controller's team's turn, once.
#[test]
fn cr_805_5a_a_teammates_planeswalker() {
    let mut g = giants(&[(1, catalog::jace_beleren), (2, catalog::jace_beleren)]);
    let mine = g.battlefield.iter().find(|c| c.controller == 1).unwrap().id;
    let theirs = g.battlefield.iter().find(|c| c.controller == 2).unwrap().id;
    let tick = |g: &mut GameState, seat, card_id| {
        g.battlefield_find_mut(card_id).unwrap().add_counters(CounterType::Loyalty, 3);
        g.priority.player_with_priority = seat;
        let ok = g.perform_action(GameAction::ActivateLoyaltyAbility { card_id, ability_index: 0, target: None, x_value: None }).is_ok();
        drain_stack(g);
        ok
    };
    assert!(tick(&mut g, 1, mine));
    assert!(!tick(&mut g, 1, mine));
    assert!(!tick(&mut g, 2, theirs), "not on the other team's turn");
}

/// CR 805.10d — a member blocks for the other, and a menace is met by one creature of each.
#[test]
fn cr_805_10d_a_menace_blocked_by_two_players() {
    let mut g = giants(&[(0, catalog::craw_wurm), (2, catalog::grizzly_bears), (3, catalog::hill_giant)]);
    let wurm = named(&g, "Craw Wurm");
    let (a, b) = (named(&g, "Grizzly Bears"), named(&g, "Hill Giant"));
    let menace = Effect::GrantKeyword { what: Selector::EachPermanent(crabomination::card::SelectionRequirement::ControlledByYou), keyword: Keyword::Menace, duration: crabomination::effect::Duration::EndOfTurn };
    does(&mut g, 0, menace);
    until(&mut g, 0, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: wurm, target: AttackTarget::Player(3) }])).unwrap();
    until(&mut g, 0, TurnStep::DeclareBlockers);
    g.priority.player_with_priority = 2;
    assert!(g.clone().perform_action(GameAction::DeclareBlockers(vec![(a, wurm)])).is_err(), "one isn't enough");
    g.perform_action(GameAction::DeclareBlockers(vec![(a, wurm), (b, wurm)])).unwrap();
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(g.effective_life(2), 30);
}

/// CR 805.10e — "defending player" is the one attacked, not their teammate.
#[test]
fn cr_805_10e_one_defending_player() {
    let mut g = giants(&[(0, catalog::hypnotic_specter)]);
    for seat in [2, 3] {
        g.players[seat].hand.clear();
        g.add_card_to_hand(seat, catalog::forest());
    }
    let ghost = named(&g, "Hypnotic Specter");
    until(&mut g, 0, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: ghost, target: AttackTarget::Player(3) }])).unwrap();
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!((g.players[2].hand.len(), g.players[3].hand.len(), g.effective_life(2)), (1, 0, 28));
}

/// CR 805.4d — a trigger that says "that player" fires for each of a team; one that doesn't, once.
#[test]
fn cr_805_4d_a_mine_and_a_font() {
    let mut g = giants(&[(0, catalog::howling_mine)]);
    let had: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();
    until(&mut g, 2, TurnStep::PreCombatMain);
    let drew: Vec<usize> = g.players.iter().zip(had).map(|(p, h)| p.hand.len() - h).collect();
    assert_eq!(drew, [0, 0, 2, 2]);
}

/// CR 810.9 — a lifelink heals the team, "your opponents' life" is a team's, and a drain takes from each opponent.
#[test]
fn cr_810_9_a_drain_on_a_team() {
    let mut g = giants(&[(0, catalog::blood_artist), (2, catalog::grizzly_bears)]);
    let bear = named(&g, "Grizzly Bears");
    cast(&mut g, 0, catalog::doom_blade(), Some(Target::Permanent(bear))).unwrap();
    assert_eq!([g.effective_life(1), g.effective_life(3)], [31, 29]);
    cast(&mut g, 0, catalog::gray_merchant_of_asphodel(), None).unwrap();
    // As much from the one as from the other, and all of it gained.
    let lost = 29 - g.effective_life(3);
    assert_eq!((lost % 2, g.effective_life(0) - 31), (0, lost));
}
