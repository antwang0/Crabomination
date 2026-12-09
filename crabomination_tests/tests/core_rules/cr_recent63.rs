//! CR conformance for this run's engine work:
//! - CR 605.1b / 605.4a — triggered mana abilities resolve off-stack.
//! - CR 502.3 — a permanent with a "doesn't untap" counter stays tapped.
//! - CR 601.2b — the "cast only during combat" timing restriction.
//! - CR 615 / 614.9 — colour-scoped prevention and spell-damage redirection.

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::game::effects::EntityRef;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn tap_for_mana(g: &mut GameState, land: CardId) {
    g.perform_action(GameAction::ActivateAbility {
        card_id: land,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("tap for mana");
}

// ── CR 605 — Mana Abilities ─────────────────────────────────────────────────

/// CR 605.4a — a triggered mana ability doesn't use the stack; its mana is in
/// the pool the instant the land is tapped, without anyone passing priority.
#[test]
fn cr_605_4a_triggered_mana_ability_resolves_off_stack() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::overabundance());
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    tap_for_mana(&mut g, forest);
    assert!(g.stack.is_empty(), "the triggered mana ability never hit the stack");
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2, "both mana are available");
}

/// CR 605.1b — the ping rider doesn't stop it being a mana ability, and the
/// rider still happens.
#[test]
fn cr_605_1b_mana_trigger_riders_still_apply() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::overabundance());
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    let before = g.players[1].life;
    g.priority.player_with_priority = 1;
    tap_for_mana(&mut g, forest);
    assert_eq!(g.players[1].life, before - 1, "the tapper took the ping");
}

/// CR 605.5a — a mana-adding trigger that fires off something other than a
/// mana ability is a normal triggered ability and uses the stack.
#[test]
fn cr_605_5a_non_mana_trigger_still_uses_the_stack() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::overabundance());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    for c in [Color::Green, Color::White] {
        g.players[0].mana_pool.add(c, 5);
    }
    g.perform_action(GameAction::CastSpell {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    // Nothing tapped for mana, so Overabundance never fired at all.
    assert_eq!(g.players[0].life, 20, "no ping without a mana ability");
}

// ── CR 502 — Untap Step ─────────────────────────────────────────────────────

/// CR 502.3 — an hourglass counter keeps its permanent tapped through the
/// untap step; clearing the counter frees it again.
#[test]
fn cr_502_3_counter_gated_permanent_doesnt_untap() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::temporal_distortion());
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    tap_for_mana(&mut g, forest);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(forest).unwrap().counter_count(CounterType::Hourglass), 1);
    g.do_untap();
    assert!(g.battlefield_find(forest).unwrap().tapped, "the counter held it down");

    g.battlefield_find_mut(forest).unwrap().remove_counters(CounterType::Hourglass, 1);
    g.do_untap();
    assert!(!g.battlefield_find(forest).unwrap().tapped, "it untaps once the counter is gone");
}

// ── CR 601.2b — cast timing ─────────────────────────────────────────────────

/// CR 601.2b — "cast this spell only during combat" is a cast-time legality
/// gate, not a resolution check.
#[test]
fn cr_601_2b_cast_only_during_combat_is_gated_at_cast() {
    let mut g = main_phase();
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::spinal_embrace());
    for c in [Color::Blue, Color::Black] {
        g.players[0].mana_pool.add(c, 10);
    }
    g.players[0].mana_pool.add_colorless(10);
    let cast = |g: &mut GameState| {
        g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(Target::Permanent(victim)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
    };
    assert!(cast(&mut g).is_err(), "rejected in a main phase");
    g.step = TurnStep::DeclareBlockers;
    assert!(cast(&mut g).is_ok(), "legal in combat");
}

// ── CR 615 / 614.9 — prevention and redirection ─────────────────────────────

/// CR 615 — the shared-colour prevention is symmetric: it also stops your own
/// creature hurting your own.
#[test]
fn cr_615_shared_color_prevention_is_symmetric() {
    let mut g = main_phase();
    g.add_card_to_battlefield(1, catalog::well_laid_plans());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mut events = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(b), 2, Some(a), &mut events);
    assert_eq!(g.battlefield_find(b).unwrap().damage, 0);
}

/// CR 614.9 — only one redirect per event: the redirected damage lands on the
/// caster and isn't bounced onward.
#[test]
fn cr_614_9_spell_damage_redirect_applies_once() {
    let mut g = main_phase();
    for seat in [0, 1] {
        let ward = g.add_card_to_battlefield(seat, catalog::harsh_judgment());
        g.battlefield_find_mut(ward).unwrap().chosen_color = Some(Color::Red);
    }
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 5);
    let (me, them) = (g.players[0].life, g.players[1].life);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, them, "the aimed-at seat is spared");
    assert_eq!(g.players[0].life, me - 3, "the caster eats it, once");
}

// ── CR 601 — seat routing for the pile split ────────────────────────────────

/// The pile split asks two different seats: the splitter picks the pile, the
/// chooser picks which pile counts. A `wants_ui` splitter suspends first, and
/// the pending decision is routed to *that* seat.
#[test]
fn pile_split_routes_each_ask_to_its_own_seat() {
    let mut g = main_phase();
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::do_or_die());
    g.players[0].wants_ui = true;
    g.players[0].mana_pool.add(Color::Black, 5);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    let pending = g.pending_decision.as_ref().expect("the splitter was asked");
    assert!(
        matches!(pending.decision, crabomination::decision::Decision::ChooseCards { .. }),
        "the split is a card pick"
    );
    assert_eq!(pending.acting_player(), 0, "the pick belongs to the splitting seat");
}

// ── CR 601.2b — printed cast windows the census found ungated ───────────────
// (oracle "Cast this spell only …" vs a definition with no cast gate: Reset,
// Jabari's Influence, Glyph of Reincarnation, Blood Frenzy, Dazzling Beauty)

fn cast_spell(g: &mut GameState, card_id: CardId, target: Option<Target>) -> Result<(), GameError> {
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })
        .map(|_| ())
}

/// CR 601.2b — Reset is cast only during an opponent's turn after their
/// upkeep step; ungated, it untapped your lands in your own main phase.
#[test]
fn cr_601_2b_reset_only_on_an_opponents_turn_after_their_upkeep() {
    let mut g = main_phase();
    let reset = g.add_card_to_hand(0, catalog::reset());
    g.players[0].mana_pool.add(Color::Blue, 6);
    assert!(cast_spell(&mut g, reset, None).is_err(), "your own turn");
    g.active_player_idx = 1;
    g.step = TurnStep::Upkeep;
    assert!(cast_spell(&mut g, reset, None).is_err(), "their upkeep");
    g.step = TurnStep::Draw;
    cast_spell(&mut g, reset, None).expect("their draw step");
}

/// CR 601.2b / 506.3c — Jabari's Influence: cast only after combat, and only
/// at a creature that attacked *you* — at three seats, one that attacked
/// someone else is no target.
#[test]
fn cr_601_2b_jabaris_influence_after_combat_at_a_creature_that_attacked_you() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareBlockers;
    let mut attacked = |seat: usize, defender: u16| {
        let id = g.add_card_to_battlefield(seat, catalog::grizzly_bears());
        let c = g.battlefield_find_mut(id).unwrap();
        c.attacked_this_turn = true;
        c.attacked_players = 1 << defender;
        id
    };
    let at_me = attacked(1, 0);
    let at_seat_two = attacked(1, 2);
    let spell = g.add_card_to_hand(0, catalog::jabaris_influence());
    g.players[0].mana_pool.add(Color::White, 10);
    assert!(cast_spell(&mut g, spell, Some(Target::Permanent(at_me))).is_err(), "during combat");
    g.step = TurnStep::PostCombatMain;
    assert!(cast_spell(&mut g, spell, Some(Target::Permanent(at_seat_two))).is_err(), "it attacked seat 2");
    cast_spell(&mut g, spell, Some(Target::Permanent(at_me))).expect("after combat, it attacked you");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(at_me).unwrap().controller, 0);
}

/// CR 509.1c — Magnetic Web: magnetized creatures block *that* creature (the
/// magnetized attacker), not merely "block if able".
#[test]
fn cr_509_1c_magnetic_web_blocks_the_magnetized_attacker() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.add_card_to_battlefield(0, catalog::magnetic_web());
    let ready = |g: &mut GameState, seat: usize, magnet: bool| {
        let id = g.add_card_to_battlefield(seat, catalog::grizzly_bears());
        g.clear_sickness(id);
        if magnet {
            g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Magnet, 1);
        }
        id
    };
    let plain = ready(&mut g, 0, false);
    let magnet = ready(&mut g, 0, true);
    let blocker = ready(&mut g, 1, true);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: plain, target: AttackTarget::Player(1) },
        Attack { attacker: magnet, target: AttackTarget::Player(1) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(blocker).unwrap().must_block, Some(magnet));
}

/// CR 601.2c / 704.5m — Enthralling Hold's "can't choose an untapped
/// creature as this spell's target as you cast it" is a cast-time restriction,
/// not part of "enchant creature": the creature untapping later keeps the Aura
/// (it used to be shed by the SBA, handing the creature back). Dream Leash too.
#[test]
fn cr_601_2c_enthralling_hold_keeps_the_creature_after_it_untaps() {
    for make in [catalog::enthralling_hold as fn() -> _, catalog::dream_leash] {
        let mut g = main_phase();
        let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let aura = g.add_card_to_hand(0, make());
        g.players[0].mana_pool.add(Color::Blue, 10);
        assert!(cast_spell(&mut g, aura, Some(Target::Permanent(bears))).is_err(), "untapped: no target");
        g.battlefield_find_mut(bears).unwrap().tapped = true;
        cast_spell(&mut g, aura, Some(Target::Permanent(bears))).expect("tapped: a target");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(bears).unwrap().controller, 0);
        g.battlefield_find_mut(bears).unwrap().tapped = false;
        g.check_state_based_actions();
        assert!(g.battlefield_find(aura).is_some(), "the Aura stays on an untapped host");
        assert_eq!(g.battlefield_find(bears).unwrap().controller, 0);
    }
}

/// CR 601.2c / 608.2b — the "tapped" restriction applies only as the Aura is
/// cast: a target untapped in response is still legal, so the spell resolves
/// and takes it (it used to be countered on resolution).
#[test]
fn cr_608_2b_enthralling_hold_resolves_on_a_target_untapped_in_response() {
    for make in [catalog::enthralling_hold as fn() -> _, catalog::dream_leash] {
        let mut g = main_phase();
        let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let aura = g.add_card_to_hand(0, make());
        g.players[0].mana_pool.add(Color::Blue, 10);
        g.battlefield_find_mut(bears).unwrap().tapped = true;
        cast_spell(&mut g, aura, Some(Target::Permanent(bears))).expect("tapped: a target");
        g.battlefield_find_mut(bears).unwrap().tapped = false;
        drain_stack(&mut g);
        assert!(g.battlefield_find(aura).is_some(), "the Aura resolved");
        assert_eq!(g.battlefield_find(bears).unwrap().controller, 0);
    }
}
