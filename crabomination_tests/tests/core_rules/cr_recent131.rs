//! The seventieth Commander run: CR 302.6 for noncreature permanents that
//! become creatures, and the claimed lead-8 card rows.

use crabomination::catalog;
use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn flood(g: &mut GameState) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 20);
    }
    g.players[0].mana_pool.add_colorless(20);
}

fn main_phase(g: &mut GameState) {
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
}

fn attack(g: &mut GameState, attacker: crabomination::card::CardId) -> bool {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.declare_attackers(vec![Attack { attacker, target: AttackTarget::Player(1) }]).is_ok()
}

/// CR 302.6 — a permanent that becomes a creature can't attack unless its
/// controller has controlled it continuously since their most recent turn
/// began. Bug fix: a Vehicle cast this turn entered unsick (only creatures
/// were marked) and attacked as soon as it was crewed.
#[test]
fn cr_302_6_a_vehicle_cast_this_turn_cant_attack_when_crewed() {
    let mut g = two_player_game();
    main_phase(&mut g);
    let crewer = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(crewer);
    let copter = g.add_card_to_hand(0, catalog::smugglers_copter());
    flood(&mut g);
    g.perform_action(GameAction::CastSpell { card_id: copter, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![crewer] }).expect("crew");
    drain_stack(&mut g);
    assert!(!attack(&mut g, copter), "the Copter came under its controller's control this turn");
}

/// CR 302.6 — the same for a land played this turn and animated (Mishra's
/// Factory), while one controlled since the turn began attacks.
#[test]
fn cr_302_6_a_manland_played_this_turn_cant_attack() {
    let mut g = two_player_game();
    main_phase(&mut g);
    let factory = g.add_card_to_hand(0, catalog::mishras_factory());
    g.perform_action(GameAction::PlayLand(factory)).expect("land drop");
    let animate = |g: &mut GameState, id| {
        flood(g);
        main_phase(g);
        let i = catalog::mishras_factory()
            .activated_abilities
            .iter()
            .position(|a| !a.tap_cost && a.mana_cost.cmc() == 1)
            .expect("animate");
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: i,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("animate");
        drain_stack(g);
    };
    animate(&mut g, factory);
    assert!(!attack(&mut g, factory), "played this turn");
    let old = g.add_card_to_battlefield(0, catalog::mishras_factory());
    g.clear_sickness(old);
    animate(&mut g, old);
    assert!(attack(&mut g, old), "controlled since the turn began");
}

/// Rites of Initiation: "discard any number of cards at random" — the caster
/// picks the number, chance picks the cards. Bug fix: the caster chose which
/// cards (a `DiscardAnyNumber` pick), and a headless seat discarded none.
#[test]
fn rites_of_initiation_discards_a_chosen_number_at_random() {
    use crabomination::decision::{DecisionAnswer as A, ScriptedDecider};
    let mut g = two_player_game();
    main_phase(&mut g);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for _ in 0..4 {
        g.add_card_to_hand(0, catalog::forest());
    }
    let rites = g.add_card_to_hand(0, catalog::rites_of_initiation());
    flood(&mut g);
    g.decider = Box::new(ScriptedDecider::new([A::Amount(3)]));
    g.perform_action(GameAction::CastSpell { card_id: rites, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 1, "three of four discarded");
    assert_eq!(g.players[0].graveyard.len(), 4, "three Forests and the Rites");
    assert_eq!(g.computed_permanent(bear).expect("bear").power, 5, "+3/+0");
}

/// Uba Mask: "cards they exiled with this artifact this turn" — the
/// permission ends as the Mask leaves (CR 611.3a), and at end of turn.
/// Bug fix: it outlived the Mask.
#[test]
fn uba_masks_permission_ends_with_the_mask() {
    let mut g = two_player_game();
    let mask = g.add_card_to_battlefield(0, catalog::uba_mask());
    let top = g.add_card_to_library(0, catalog::forest());
    let mut events = Vec::new();
    assert!(g.draw_one(0, &mut events));
    let playable = |g: &GameState| g.exile.iter().find(|c| c.id == top).is_some_and(|c| c.may_play_until.is_some());
    assert!(playable(&g), "playable this turn");
    let events = g.remove_to_graveyard_with_triggers(mask);
    g.dispatch_triggers_for_events(&events);
    assert!(!playable(&g), "the Mask left");
}
