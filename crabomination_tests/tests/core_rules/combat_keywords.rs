//! Functionality tests for the keyword-trigger shortcuts
//! (`effect::shortcut::{afflict, afterlife}`) — CR 702.131 / 702.135 — plus
//! the `Keyword::Frenzy` combat rule (CR 702.35). Each test builds a synthetic
//! creature carrying the keyword and drives combat (or a death) to observe the
//! rider. (Bushido / Flanking / Rampage / Frenzy ship as `Keyword::*` combat
//! rules wired in `combat.rs`.)

use crabomination::card::{CardDefinition, CardType, Keyword, Subtypes, TriggeredAbility};
use crabomination::catalog;
use crabomination::effect::shortcut;
use crabomination::game::*;
use crabomination::game::{drain_stack, two_player_game};
use crabomination::game::types::TurnStep;
use crabomination::mana::Color;

/// A bare N/M creature carrying the given triggered abilities.
fn body(name: &'static str, p: i32, t: i32, trig: Vec<TriggeredAbility>) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Creature],
        power: p,
        toughness: t,
        triggered_abilities: trig,
        ..Default::default()
    }
}

/// A bare N/M creature carrying the given keywords.
fn body_kw(name: &'static str, p: i32, t: i32, keywords: Vec<Keyword>) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Creature],
        power: p,
        toughness: t,
        keywords,
        ..Default::default()
    }
}

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

// ── CR 702.35 Frenzy ─────────────────────────────────────────────────────────

#[test]
fn cr_702_35_frenzy_pumps_only_when_unblocked() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body_kw("Berserker", 2, 2, vec![Keyword::Frenzy(3)]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    // No blockers declared → frenzy fires for +3/+0.
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    drain_stack(&mut g);
    let s = g.battlefield_find(atk).unwrap();
    assert_eq!((s.power(), s.toughness()), (5, 2), "frenzy 3 pumps an unblocked attacker");
}

#[test]
fn cr_702_35_frenzy_silent_when_blocked() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body_kw("Berserker", 2, 2, vec![Keyword::Frenzy(3)]));
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    let s = g.battlefield_find(atk).unwrap();
    assert_eq!((s.power(), s.toughness()), (2, 2), "frenzy does NOT fire when blocked");
}

// ── CR 702.147 Decayed ─────────────────────────────────────────────────────

fn decayed_creature(name: &'static str) -> CardDefinition {
    CardDefinition { keywords: vec![crabomination::card::Keyword::Decayed], ..body(name, 2, 2, vec![]) }
}

/// A decayed creature can't be declared as a blocker (CR 702.147a).
#[test]
fn cr_702_147_decayed_cant_block() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let zombie = g.add_card_to_battlefield(1, decayed_creature("Decayed Zombie"));
    g.clear_sickness(atk);
    g.clear_sickness(zombie);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    let err = g.perform_action(GameAction::DeclareBlockers(vec![(zombie, atk)]));
    assert!(err.is_err(), "a decayed creature can't block");
}

/// A decayed creature that attacks is sacrificed at end of combat (CR 702.147b).
#[test]
fn cr_702_147_decayed_sacrificed_after_attacking() {
    let mut g = two_player_game();
    let zombie = g.add_card_to_battlefield(0, decayed_creature("Decayed Zombie"));
    g.clear_sickness(zombie);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: zombie, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert!(!g.battlefield.iter().any(|c| c.id == zombie), "decayed attacker sacrificed at end of combat");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == zombie), "it went to the graveyard");
}

// ── CR 702.158 Connive ─────────────────────────────────────────────────────

// ── CR 702.39 Provoke ────────────────────────────────────────────────────────

#[test]
fn cr_702_39_provoke_untaps_and_forces_block() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Provoker", 2, 2, vec![shortcut::provoke()]));
    g.clear_sickness(atk);
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(blk).unwrap().tapped = true; // provoke should untap it

    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);

    let b = g.battlefield_find(blk).unwrap();
    assert!(!b.tapped, "provoke untaps the target");
    assert_eq!(b.must_block, Some(atk), "provoke links the target to the attacker");

    // Declaring no blockers is illegal — the provoked creature must block.
    advance_to(&mut g, TurnStep::DeclareBlockers);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![])).is_err(),
        "provoked creature must block if able");
    // Blocking the provoker is legal.
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block the provoker");
}

#[test]
fn cr_702_39_provoke_doesnt_force_when_unable_to_block() {
    let mut g = two_player_game();
    // Flying attacker: a grounded provoked creature can't block it, so the
    // requirement doesn't bind.
    let mut def = body("Sky Provoker", 2, 2, vec![shortcut::provoke()]);
    def.keywords.push(crabomination::card::Keyword::Flying);
    let atk = g.add_card_to_battlefield(0, def);
    g.clear_sickness(atk);
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // no reach/flying

    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(blk).unwrap().must_block, Some(atk), "still provoked");

    advance_to(&mut g, TurnStep::DeclareBlockers);
    // Grounded creature can't block a flier, so declaring no blockers is legal.
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("can't block a flier — no requirement");
}

// ── CR 702.142 Boast ─────────────────────────────────────────────────────────

#[test]
fn cr_702_142_boast_rejected_before_attacking() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::dragonkin_berserker());
    g.clear_sickness(id);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(4);
    let res = g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    });
    assert!(res.is_err(), "Boast can't be activated by a creature that hasn't attacked");
}

#[test]
fn cr_702_142_boast_succeeds_after_attacking() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::dragonkin_berserker());
    g.clear_sickness(id);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: id, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    // Now boast: {4}{R} create a 5/5 red Dragon with flying. (Shipped as a
    // +1/+1 counter at {3}{R} until the `token` oracle-verb class.)
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("Boast activatable after attacking");
    drain_stack(&mut g);
    let dragon = g.battlefield.iter().find(|c| c.definition.name == "Dragon")
        .expect("Boast mints a Dragon");
    assert_eq!((dragon.definition.power, dragon.definition.toughness), (5, 5));
    assert!(dragon.definition.keywords.contains(&crabomination::card::Keyword::Flying),
        "the Dragon flies");
}

#[test]
fn cr_702_142_boast_only_once_per_turn() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::dragonkin_berserker());
    g.battlefield_find_mut(id).unwrap().attacked_this_turn = true;
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(8);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("first boast");
    drain_stack(&mut g);
    let res = g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    });
    assert!(res.is_err(), "Boast is once per turn");
}

/// Dragonkin Berserker — "Boast abilities you activate cost {1} less to
/// activate for each Dragon you control": with one Dragon, {3}{R}.
#[test]
fn cr_702_142_boast_costs_less_per_dragon() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::dragonkin_berserker());
    g.battlefield_find_mut(id).unwrap().attacked_this_turn = true;
    g.add_card_to_battlefield(0, catalog::shivan_dragon());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("{3}{R} with a Dragon out");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

#[test]
fn cr_702_158_connive_draws_discards_and_counters_per_nonland() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::quandrix_cryptomancer()); // 2/2
    g.clear_sickness(atk);
    // Hand + library both nonland so the discard is guaranteed nonland → +1.
    g.add_card_to_hand(0, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::counterspell());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    let s = g.battlefield_find(atk).unwrap();
    assert_eq!((s.power(), s.toughness()), (3, 3),
        "connive drew + pitched a nonland → one +1/+1 counter");
    assert_eq!(g.players[0].hand.len(), 1, "drew one, discarded one");
}

// ── CR 702.149 Training ────────────────────────────────────────────────────

#[test]
fn cr_702_149_training_counters_when_attacking_with_bigger_creature() {
    let mut g = two_player_game();
    let trainee = g.add_card_to_battlefield(0, body("Trainee", 2, 2, vec![shortcut::training()]));
    let mentor = g.add_card_to_battlefield(0, body("Veteran", 3, 3, vec![]));
    g.clear_sickness(trainee);
    g.clear_sickness(mentor);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: trainee, target: AttackTarget::Player(1) },
        Attack { attacker: mentor, target: AttackTarget::Player(1) },
    ])).expect("attack");
    drain_stack(&mut g);
    let s = g.battlefield_find(trainee).unwrap();
    assert_eq!((s.power(), s.toughness()), (3, 3),
        "trains off the bigger co-attacker → one +1/+1 counter");
}

#[test]
fn cr_702_149_training_silent_without_bigger_co_attacker() {
    let mut g = two_player_game();
    let trainee = g.add_card_to_battlefield(0, body("Trainee", 2, 2, vec![shortcut::training()]));
    let small = g.add_card_to_battlefield(0, body("Runt", 1, 1, vec![]));
    g.clear_sickness(trainee);
    g.clear_sickness(small);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: trainee, target: AttackTarget::Player(1) },
        Attack { attacker: small, target: AttackTarget::Player(1) },
    ])).expect("attack");
    drain_stack(&mut g);
    let s = g.battlefield_find(trainee).unwrap();
    assert_eq!((s.power(), s.toughness()), (2, 2), "no bigger co-attacker → no counter");
}

// ── CR 702.131 Afflict ───────────────────────────────────────────────────────

#[test]
fn cr_702_131_afflict_drains_defender_on_becoming_blocked() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Raptor", 3, 3, vec![shortcut::afflict(2)]));
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    let life_before = g.players[1].life;
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life_before - 2, "afflict 2 drains the defending player");
}

// ── Combat math preview (ClientView.combat_preview) ──────────────────────────

#[test]
fn combat_preview_reports_unblocked_damage() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Brute", 3, 3, vec![]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    let view = crabomination::server::view::project(&g, 0);
    let prev = view.combat_preview.expect("preview during combat");
    assert_eq!(prev.damage_to_players, vec![(1, 3)], "unblocked 3-power swing → 3 to P1");
    assert!(prev.dying_creatures.is_empty(), "no blocks, nothing dies");
}

#[test]
fn combat_preview_flags_a_losing_trade() {
    let mut g = two_player_game();
    // 3/3 attacker into a 2/2 blocker: blocker dies, attacker lives.
    let atk = g.add_card_to_battlefield(0, body("Brute", 3, 3, vec![]));
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    let prev = crabomination::server::view::project(&g, 0).combat_preview.expect("preview");
    assert_eq!(prev.dying_creatures, vec![blk], "the 2/2 blocker is projected to die");
    assert!(prev.damage_to_creatures.contains(&(atk, 2)));
    assert!(prev.damage_to_creatures.contains(&(blk, 3)));
    assert!(prev.damage_to_players.is_empty(), "no trample, no player damage");
}

#[test]
fn combat_preview_first_strike_blocker_stops_the_return_hit() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mut guard = body("Guard", 2, 2, vec![]);
    guard.keywords = vec![Keyword::FirstStrike];
    let blk = g.add_card_to_battlefield(1, guard);
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).unwrap();
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).unwrap();
    drain_stack(&mut g);
    let prev = crabomination::server::view::project(&g, 0).combat_preview.unwrap();
    assert_eq!(prev.dying_creatures, vec![atk]);
    assert_eq!(prev.damage_to_creatures, vec![(atk, 2)]);
    advance_to(&mut g, TurnStep::CombatDamage);
    assert!(crabomination::server::view::project(&g, 0).combat_preview.is_none());
}

#[test]
fn combat_preview_first_strike_attacker_survives_lethal_blocker() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    // 2/2 first-strike attacker into a 2/2 blocker: the attacker kills the
    // blocker before it deals damage, so only the blocker is projected to die.
    let mut striker = body("Striker", 2, 2, vec![]);
    striker.keywords = vec![Keyword::FirstStrike];
    let atk = g.add_card_to_battlefield(0, striker);
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    let prev = crabomination::server::view::project(&g, 0).combat_preview.expect("preview");
    assert_eq!(prev.dying_creatures, vec![blk],
        "first strike kills the blocker before it deals damage; attacker survives");
}

#[test]
fn combat_preview_double_strike_unblocked_counts_twice() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    // 2/2 double strike, unblocked → 4 to the face (CR 702.4).
    let mut ds = body("Duelist", 2, 2, vec![]);
    ds.keywords = vec![Keyword::DoubleStrike];
    let atk = g.add_card_to_battlefield(0, ds);
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    let prev = crabomination::server::view::project(&g, 0).combat_preview.expect("preview");
    assert_eq!(prev.damage_to_players, vec![(1, 4)], "double strike unblocked → 2× power");

    // The preview is of what is still to come: in the first-strike step the
    // first hit is in the life total, and after the second there is none. It
    // went on forecasting both, "LETHAL" over damage already survived.
    let preview = |g: &GameState| crabomination::server::view::project(g, 0).combat_preview;
    let life = g.players[1].life;
    advance_to(&mut g, TurnStep::FirstStrikeDamage);
    assert_eq!(g.players[1].life, life - 2);
    assert_eq!(preview(&g).expect("the second strike").damage_to_players, vec![(1, 2)]);
    advance_to(&mut g, TurnStep::CombatDamage);
    assert_eq!(g.players[1].life, life - 4);
    assert!(preview(&g).is_none_or(|p| p.damage_to_players.is_empty()), "nothing left to deal");
}

/// Regression (2026-11-23 client audit): the preview projects damage still
/// to come. Once combat damage is dealt (CR 510.2) it re-projected the same
/// hit through the damage and end-of-combat windows, so a player at 3 who
/// had just taken 3 from a 3/3 still read "☠ LETHAL". After the first-strike
/// step (CR 510.4) a double striker has one hit left and a first-only
/// striker none.
#[test]
fn combat_preview_drops_damage_already_dealt() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let brute = g.add_card_to_battlefield(0, body("Brute", 3, 3, vec![]));
    g.clear_sickness(brute);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: brute, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::CombatDamage);
    assert_eq!(g.players[1].life, 17, "the hit landed");
    assert!(crabomination::server::view::project(&g, 1).combat_preview.is_none(), "nothing left to project");
    advance_to(&mut g, TurnStep::EndCombat);
    assert!(crabomination::server::view::project(&g, 1).combat_preview.is_none(), "end of combat");

    // First-strike step: the double striker hits once more, the first
    // striker is done.
    let mut g = two_player_game();
    let ds = g.add_card_to_battlefield(0, body_kw("Duelist", 2, 2, vec![Keyword::DoubleStrike]));
    let fs = g.add_card_to_battlefield(0, body_kw("Fencer", 5, 1, vec![Keyword::FirstStrike]));
    g.clear_sickness(ds);
    g.clear_sickness(fs);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: ds, target: AttackTarget::Player(1) },
        Attack { attacker: fs, target: AttackTarget::Player(1) },
    ])).expect("attack");
    drain_stack(&mut g);
    let before = crabomination::server::view::project(&g, 1).combat_preview.expect("preview");
    assert_eq!(before.damage_to_players, vec![(1, 9)], "2 x 2 + 5 before any damage");
    advance_to(&mut g, TurnStep::FirstStrikeDamage);
    assert_eq!(g.players[1].life, 13, "first strike dealt 2 + 5");
    let after = crabomination::server::view::project(&g, 1).combat_preview.expect("preview");
    assert_eq!(after.damage_to_players, vec![(1, 2)], "only the double striker's second hit is left");
}

#[test]
fn combat_preview_double_strike_trample_overflows_twice() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    // 4/4 double strike + trample into a 2/2: first strike kills the blocker
    // (4−2=2 overflow), second strike tramples the full 4 → 6 to the face.
    let mut ds = body("Crasher", 4, 4, vec![]);
    ds.keywords = vec![Keyword::DoubleStrike, Keyword::Trample];
    let atk = g.add_card_to_battlefield(0, ds);
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    let prev = crabomination::server::view::project(&g, 0).combat_preview.expect("preview");
    assert_eq!(prev.damage_to_players, vec![(1, 6)], "2 first-strike overflow + 4 regular");
}

// ── CR 702.135 Afterlife ─────────────────────────────────────────────────────

#[test]
fn cr_702_135_afterlife_mints_spirits_on_death() {
    use crabomination::card::{CreatureType, Keyword};
    let mut g = two_player_game();
    let c = g.add_card_to_battlefield(0, body("Cleric", 1, 1, vec![shortcut::afterlife(2)]));
    // Kill it: drop its toughness below 1 so SBA destroys it.
    g.battlefield_find_mut(c).unwrap().toughness_bonus -= 1;
    drain_stack(&mut g);
    let _ = g.check_state_based_actions();
    drain_stack(&mut g);
    let spirits: Vec<_> = g.battlefield.iter()
        .filter(|p| p.controller == 0
            && p.is_token
            && p.definition.subtypes.creature_types.contains(&CreatureType::Spirit))
        .collect();
    assert_eq!(spirits.len(), 2, "afterlife 2 mints two Spirit tokens");
    assert!(spirits.iter().all(|s| s.has_keyword(&Keyword::Flying)), "Spirits have flying");
}

// ── CR 702.19 Trample (with Deathtouch) ──────────────────────────────────────

#[test]
fn cr_702_19_deathtouch_trample_assigns_one_then_tramples_rest() {
    // CR 702.19e + 702.2c: a deathtouch+trample attacker need only assign 1
    // (lethal) to each blocker, tramping the remainder to the player.
    use crabomination::card::{CardType, Keyword};
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, CardDefinition {
        name: "Wurm",
        card_types: vec![CardType::Creature],
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Trample, Keyword::Deathtouch],
        ..Default::default()
    });
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(atk);
    let life = g.players[1].life;
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, life - 4,
        "1 lethal to the 2/2 (deathtouch), 4 trample to the player");
    assert!(g.battlefield_find(blk).is_none(), "the blocker died to deathtouch");
}

// ── CR 702.136 Riot ──────────────────────────────────────────────────────────

#[test]
fn cr_702_136_riot_default_grants_haste() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::zhur_taa_goblin());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {R}{G}");
    drain_stack(&mut g);
    // AutoDecider picks mode 0 → permanent haste.
    let cp = g.computed_permanent(id).expect("Goblin in play");
    assert!(cp.keywords().contains(&Keyword::Haste), "Riot default mode grants haste");
    assert_eq!((cp.power, cp.toughness), (2, 2), "no counter in haste mode");
}

#[test]
fn cr_702_136_riot_counter_mode_grows_the_body() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Mode(1)]));
    let id = g.add_card_to_hand(0, catalog::zhur_taa_goblin());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let c = g.battlefield_find(id).unwrap();
    assert_eq!((c.power(), c.toughness()), (3, 3), "Riot counter mode → 3/3");
}

/// CR 702.136a / 614.12a — riot is a replacement: the counter is on as the
/// spell resolves, with no trigger put on the stack.
#[test]
fn cr_702_136a_riot_counter_is_on_as_it_enters() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Mode(1)]));
    let id = g.add_card_to_hand(0, catalog::zhur_taa_goblin());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    g.resolve_top_of_stack().expect("resolve");
    assert!(g.stack.is_empty(), "no riot trigger");
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
}

/// CR 702.136b — a riot creature under Rhythm of the Wild has two instances,
/// each chosen separately: two counters.
#[test]
fn cr_702_136b_granted_riot_stacks_with_printed() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::rhythm_of_the_wild());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Mode(1), DecisionAnswer::Mode(1)]));
    let id = g.add_card_to_hand(0, catalog::zhur_taa_goblin());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 2);
}

// ── CR 702.99 Extort ─────────────────────────────────────────────────────────

#[test]
fn cr_702_99_extort_drains_when_the_optional_cost_is_paid() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Yes to the extort "may pay {W/B}" prompt.
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.add_card_to_battlefield(0, catalog::basilica_screecher());
    // Cast Bolt ({R}, no generic so the floated W survives for extort).
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    let opp_life = g.players[1].life;
    let my_life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("bolt castable");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, opp_life - 4, "Bolt 3 + extort drain 1");
    assert_eq!(g.players[0].life, my_life + 1, "extort gained the controller 1");
}

/// CR 702.101a — extort gains "the total life lost this way": at a four-seat
/// table, three opponents lose 1 each and the controller gains 3 (it gained 1).
#[test]
fn cr_702_101a_extort_gains_the_total_lost_at_a_table() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = crabomination::game::multi_player_game(4);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.add_card_to_battlefield(0, catalog::basilica_screecher());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("bolt castable");
    drain_stack(&mut g);
    assert_eq!(g.players[2].life, life - 1);
    assert_eq!(g.players[3].life, life - 1);
    assert_eq!(g.players[0].life, life + 3, "one from each of three opponents");
}

#[test]
fn cr_702_99_extort_does_nothing_when_declined() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::basilica_screecher());
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    let opp_life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("bears castable");
    drain_stack(&mut g);
    // AutoDecider declines the optional cost → no drain.
    assert_eq!(g.players[1].life, opp_life, "extort declined → opponent untouched");
}

// ── CR 702.46 Soulshift ──────────────────────────────────────────────────────

#[test]
fn cr_702_46_soulshift_returns_a_spirit_from_graveyard() {
    use crabomination::card::{CardType, CreatureType, Subtypes};
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::mana::{b, cost, generic};
    let mut g = two_player_game();
    // Yes to the soulshift "may return" prompt.
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    // A 2/2 Spirit with Soulshift 5.
    let warden = g.add_card_to_battlefield(0, CardDefinition {
        name: "Test Spirit Warden",
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Spirit], ..Default::default() },
        power: 2,
        toughness: 2,
        triggered_abilities: vec![shortcut::soulshift(5)],
        ..Default::default()
    });
    // A cheap Spirit waiting in the graveyard (MV 2 ≤ 5).
    let ghost = g.add_card_to_graveyard(0, CardDefinition {
        name: "Test Lost Ghost",
        cost: cost(&[generic(1), b()]),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Spirit], ..Default::default() },
        power: 1,
        toughness: 1,
        ..Default::default()
    });
    // Kill the warden via SBA.
    g.battlefield_find_mut(warden).unwrap().toughness_bonus -= 2;
    let _ = g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == ghost),
        "Soulshift returned the graveyard Spirit to hand");
}

// ── Extort / Riot card bodies ────────────────────────────────────────────────

#[test]
fn extort_creatures_have_correct_bodies() {
    use crabomination::card::Keyword;
    let syndic = catalog::syndic_of_tithes();
    assert_eq!((syndic.power, syndic.toughness), (2, 2));
    assert!(!syndic.triggered_abilities.is_empty(), "Syndic has Extort");

    let tithe = catalog::tithe_drinker();
    assert!(tithe.keywords.contains(&Keyword::Lifelink), "Tithe Drinker has Lifelink");

    let pet = catalog::kingpins_pet();
    assert!(pet.keywords.contains(&Keyword::Flying), "Kingpin's Pet has Flying");
}

#[test]
fn frenzied_arynx_pump_ability_grows_it() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::frenzied_arynx());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pump ability activatable");
    drain_stack(&mut g);
    let c = g.battlefield_find(id).unwrap();
    assert_eq!((c.power(), c.toughness()), (6, 3), "Frenzied Arynx pumps +3/+0 to 6/3");
}

// ── ClientView.activatable_permanents (legal-plays hint) ─────────────────────

#[test]
fn activatable_permanents_lists_a_usable_ability() {
    let mut g = two_player_game();
    // Nantuko Husk: "Sacrifice a creature: +1/+1". With fodder available
    // and priority held, it should report as activatable.
    let husk = g.add_card_to_battlefield(0, catalog::nantuko_husk());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let view = crabomination::server::view::project(&g, 0);
    assert!(view.activatable_permanents.contains(&husk),
        "Nantuko Husk with sac fodder is activatable");
}

#[test]
fn activatable_permanents_empty_off_priority() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::nantuko_husk());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.priority.player_with_priority = 1; // not our priority
    let view = crabomination::server::view::project(&g, 0);
    assert!(view.activatable_permanents.is_empty(), "no affordance off-priority");
}

/// A pure mana ability (Llanowar Elves' `{T}: Add G`) is not a meaningful
/// instant-speed play: it never uses the stack and is auto-tapped on demand
/// during payment. It must be excluded from `activatable_permanents` so the
/// client doesn't stall priority on every step just because a mana dork is
/// available.
#[test]
fn activatable_permanents_excludes_pure_mana_abilities() {
    let mut g = two_player_game();
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    // Untapped + not summoning-sick → the tap-for-mana ability would
    // otherwise be accepted by the engine.
    if let Some(c) = g.battlefield.iter_mut().find(|c| c.id == elf) {
        c.summoning_sick = false;
    }
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let view = crabomination::server::view::project(&g, 0);
    assert!(
        !view.activatable_permanents.contains(&elf),
        "a pure mana dork must not register as an instant-speed play",
    );
}

/// CR 116 priority: a non-active player who holds priority can activate
/// instant-speed abilities — e.g. crack a fetch land on the opponent's end
/// step. Verifies both that the engine hands priority to the non-active
/// player on the opponent's end step and that the fetch land surfaces as an
/// available play (the signal the client uses to stop auto-passing).
#[test]
fn crack_fetchland_on_opponents_end_step() {
    let mut g = two_player_game();
    // Seat 0 controls a fetch land. Seat 1 is the active player, on their
    // End step, having just passed priority to seat 0.
    let strand = g.add_card_to_battlefield(0, catalog::flooded_strand());
    g.active_player_idx = 1;
    g.step = TurnStep::End;
    g.give_priority_to_active(); // seat 1 (active) receives priority first
    g.perform_action(GameAction::PassPriority).expect("active player passes");

    // CR 116.3b/116.4 — priority now sits with the non-active player.
    assert_eq!(g.player_with_priority(), 0, "non-active player gets priority");
    assert_eq!(g.active_player_idx, 1);
    assert_eq!(g.step, TurnStep::End);

    // The fetch land is reported as a legal instant-speed play right now.
    let view = crabomination::server::view::project(&g, 0);
    assert!(
        view.activatable_permanents.contains(&strand),
        "fetch land should be crackable on the opponent's end step",
    );

    // Cracking it is accepted and sacrifices the land (CR 605/701.16).
    g.perform_action(GameAction::ActivateAbility {
        card_id: strand,
        ability_index: 0,
        target: None,
        additional_targets: Vec::new(),
        x_value: None, mode: None,
    })
    .expect("crack fetch on opponent's end step");
    drain_stack(&mut g);
    assert!(
        g.battlefield.iter().all(|c| c.id != strand),
        "fetch land sacrificed after cracking",
    );
}

// ── CR 508.3a — create tokens tapped and attacking ──────────────────────────

#[test]
fn create_token_attacking_joins_combat_tapped() {
    use crabomination::card::{CreatureType, TokenDefinition};
    use crabomination::effect::{Effect, PlayerRef, Value};
    let soldier = TokenDefinition {
        name: "Soldier".into(),
        power: 1,
        toughness: 1,
        keywords: vec![],
        card_types: vec![CardType::Creature],
        colors: vec![Color::Red],
        supertypes: vec![],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Soldier],
            ..Default::default()
        },
        ..Default::default()
    };
    let trig = shortcut::on_attack(Effect::CreateTokenAttacking {
        who: PlayerRef::You,
        count: Value::Const(2),
        definition: std::sync::Arc::new(soldier),
        cleanup: crabomination::effect::AttackingTokenCleanup::None,
        defender: None,
    });
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Warcaller", 2, 2, vec![trig]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    // Two Soldier tokens minted, tapped and attacking the same player.
    let tokens: Vec<_> = g.battlefield.iter()
        .filter(|c| c.is_token && c.definition.name == "Soldier")
        .collect();
    assert_eq!(tokens.len(), 2, "two soldier tokens minted");
    assert!(tokens.iter().all(|c| c.tapped), "tokens enter tapped");
    let token_ids: Vec<_> = tokens.iter().map(|c| c.id).collect();
    for id in token_ids {
        assert!(g.attacking.iter().any(|a| a.attacker == id
            && a.target == AttackTarget::Player(1)), "token attacking P1");
    }
}

// ── CR 702.151 Enlist ─────────────────────────────────────────────────────────

#[test]
fn cr_702_151_enlist_taps_a_creature_and_adds_its_power() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Enlister", 2, 2, vec![shortcut::enlist()]));
    let helper = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(atk);
    g.clear_sickness(helper);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    // Helper tapped; attacker is 2+2 = 4 power until end of turn.
    assert!(g.battlefield_find(helper).unwrap().tapped, "enlisted creature is tapped");
    assert_eq!(g.battlefield_find(atk).unwrap().power(), 4, "attacker gains the helper's power");
}

#[test]
fn cr_702_151_enlist_does_nothing_with_no_eligible_helper() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Enlister", 2, 2, vec![shortcut::enlist()]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(atk).unwrap().power(), 2, "no helper → no pump");
}

// ── CR 702.181 Mobilize ──────────────────────────────────────────────────────

/// CR 702.181a — the Warriors attack, survive combat, and are sacrificed at
/// the beginning of the next end step. Regression: they were sacrificed at
/// end of combat (this test said so, under Craft's rule number, 702.169).
#[test]
fn cr_702_181_mobilize_tokens_attack_then_sacrifice_at_next_end_step() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Mobilizer", 2, 2, vec![shortcut::mobilize(2)]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    fn warriors(g: &GameState) -> usize {
        g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Warrior").count()
    }
    // Two 1/1 red Warriors tapped and attacking.
    assert_eq!(warriors(&g), 2, "two warrior tokens minted");
    assert!(g.battlefield.iter().filter(|c| c.definition.name == "Warrior")
        .all(|c| c.tapped), "warriors enter tapped");
    // They deal their combat damage (P1 takes 2 attacker + 2 warriors = 4).
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, 16, "attacker + two 1/1 warriors hit for 4");
    assert_eq!(warriors(&g), 2, "still there after combat");
    advance_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(warriors(&g), 0, "sacrificed at the beginning of the end step");
}

// ── CR 509.1c MustBlock ("blocks each combat if able") ───────────────────────

#[test]
fn cr_509_1c_must_block_creature_is_forced_to_block() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Attacker", 2, 2, vec![]));
    let mut guard = body("Compelled Guard", 1, 4, vec![]);
    guard.keywords = vec![Keyword::MustBlock];
    let guard = g.add_card_to_battlefield(1, guard);
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    // Declaring no blocks is illegal — the guard must block.
    let err = g.perform_action(GameAction::DeclareBlockers(vec![])).unwrap_err();
    assert!(matches!(err, GameError::MustBeBlockedIfAble(id) if id == guard));
    // Assigning the guard is accepted.
    g.perform_action(GameAction::DeclareBlockers(vec![(guard, atk)])).expect("guard blocks");
}

// ── CR 702.16e Protection from color prevents combat damage ──────────────────

/// A red 2/2 attacker blocked by a 2/2 with protection from red: the blocker
/// takes no combat damage, but still deals its 2 back to the attacker.
#[test]
fn cr_702_16e_protection_prevents_combat_damage() {
    use crabomination::card::Keyword;
    use crabomination::mana::{cost, r};
    let mut g = two_player_game();
    let mut red_atk = body("Red Attacker", 2, 3, vec![]); // 2/3 survives the 2 back
    red_atk.cost = cost(&[r()]); // makes it red
    let atk = g.add_card_to_battlefield(0, red_atk);
    let mut prot = body("Warded", 2, 2, vec![]);
    prot.keywords = vec![Keyword::Protection(Color::Red)];
    let blk = g.add_card_to_battlefield(1, prot);
    g.clear_sickness(atk);

    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.battlefield_find(blk).unwrap().damage, 0, "protected blocker takes no red damage");
    assert_eq!(g.battlefield_find(atk).unwrap().damage, 2, "attacker still takes the blocker's 2");
}

/// CR 702.16 — "protection from creatures": a blocker carrying it takes no
/// combat damage from a creature attacker, and still deals its own back.
///
/// Pins the arm that `ProtectionKind` folded into
/// `damage_prevented_by_protection_inner`'s match; before that it was a
/// separate `keywords.contains` check ahead of the match, and nothing here
/// covered it.
#[test]
fn cr_702_16_protection_from_creatures_prevents_combat_damage() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Attacker", 2, 3, vec![]));
    let mut prot = body("Mantled", 2, 2, vec![]);
    prot.keywords = vec![Keyword::ProtectionFromCreatures];
    let blk = g.add_card_to_battlefield(1, prot);
    g.clear_sickness(atk);

    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(
        g.battlefield_find(blk).unwrap().damage, 0,
        "protection from creatures prevents the creature attacker's damage"
    );
    assert_eq!(
        g.battlefield_find(atk).unwrap().damage, 2,
        "the protected blocker still deals its own damage"
    );
}

// ── CR 726 The Monarch ───────────────────────────────────────────────────────

#[test]
fn cr_726_2_monarch_draws_at_their_end_step() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.monarch = Some(0);
    let before = g.players[0].hand.len();
    advance_to(&mut g, TurnStep::End);
    drain_stack(&mut g); // CR 726.2 — the draw is a triggered ability
    assert_eq!(g.players[0].hand.len(), before + 1, "monarch drew at their end step");
}

#[test]
fn cr_726_2_non_monarch_end_step_does_not_draw() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.monarch = Some(1); // P1 is monarch, but it's P0's turn/end step
    let before = g.players[0].hand.len();
    advance_to(&mut g, TurnStep::End);
    assert_eq!(g.players[0].hand.len(), before, "active non-monarch does not draw");
}

#[test]
fn cr_726_2_combat_damage_to_monarch_steals_the_crown() {
    let mut g = two_player_game();
    g.monarch = Some(1); // the opponent starts as monarch
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::CombatDamage);
    drain_stack(&mut g);
    assert_eq!(g.monarch, Some(0), "dealing combat damage to the monarch steals the crown");
}

#[test]
fn cr_726_1_become_monarch_effect_via_etb() {
    use crabomination::card::Effect;
    use crabomination::effect::PlayerRef;
    let mut g = two_player_game();
    let mut def = body("Crown Claimer", 2, 2,
        vec![shortcut::etb(Effect::BecomeMonarch { who: PlayerRef::You })]);
    def.cost = crabomination::mana::cost(&[crabomination::mana::generic(1)]);
    let id = g.add_card_to_hand(0, def);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert_eq!(g.monarch, Some(0), "ETB BecomeMonarch made the controller the monarch");
}

#[test]
fn cr_726_3_is_monarch_predicate() {
    use crabomination::card::Predicate;
    use crabomination::effect::PlayerRef;
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    g.monarch = Some(0);
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    assert!(g.evaluate_predicate(&Predicate::IsMonarch { who: PlayerRef::You }, &ctx));
    assert!(!g.evaluate_predicate(&Predicate::IsMonarch { who: PlayerRef::EachOpponent }, &ctx));
}

// ── CR 500.8 additional combat phase ─────────────────────────────────────────

#[test]
fn cr_505_1b_additional_combat_phase_lets_attacker_strike_twice() {
    use crabomination::card::ActivatedAbility;
    use crabomination::effect::{Effect, Selector, Value};
    // A Hellkite-Charger-style body: `{0}: Untap this; additional combat
    // phase.` Activated during combat, it untaps the (now-tapped) attacker
    // and loops the turn back to a fresh combat.
    let charger = CardDefinition {
        name: "Test Charger",
        card_types: vec![CardType::Creature],
        power: 3,
        toughness: 3,
        activated_abilities: vec![ActivatedAbility {
            effect: Effect::Seq(vec![
                Effect::Untap { what: Selector::This, up_to: None },
                Effect::AdditionalCombatPhase { count: Value::Const(1) },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, charger);
    g.clear_sickness(atk);
    let start = g.players[1].life;

    // First combat: attack, then activate the extra-combat ability.
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack 1");
    drain_stack(&mut g);
    g.perform_action(GameAction::ActivateAbility {
        card_id: atk, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("extra-combat ability");
    drain_stack(&mut g);
    // Walk out of the first combat — End of Combat loops back to Begin Combat.
    advance_to(&mut g, TurnStep::BeginCombat);

    // Second combat: the untapped attacker strikes again.
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack 2");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);

    assert_eq!(g.players[1].life, start - 6, "attacker dealt 3 in each of two combats");
    assert_eq!(g.additional_combat_phases, 0, "the banked phase was consumed");
}

// ── CR 509.1 "Whenever this blocks" + Stun (Wall of Frost) ────────────────────

#[test]
fn wall_of_frost_stuns_the_creature_it_blocks() {
    let mut g = two_player_game();
    // P0 attacks with a 2/2; P1's Wall of Frost blocks it.
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let wall = g.add_card_to_battlefield(1, catalog::wall_of_frost());
    g.clear_sickness(atk);
    let _ = wall;
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(wall, atk)])).expect("wall blocks");
    drain_stack(&mut g);
    // The blocked attacker skips its next untap (the BlockedAttacker selector
    // bound it correctly), and survives the 0-power wall.
    let a = g.battlefield_find(atk).expect("attacker survives the 0/7 wall");
    assert!(a.skip_next_untap, "blocked creature skips its next untap");
}

// ── CR 508.1 attack tax (Propaganda / Ghostly Prison) ───────────────────────
// `StaticEffect::AttackTaxToController` — the defending player's pillowfort
// charges the attacker's controller a generic mana tax per attacking creature,
// paid at declare-attackers from floating mana. Mana empties on step changes,
// so each test funds the pool *after* advancing to DeclareAttackers.

#[test]
fn propaganda_tax_paid_lets_attacker_through() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::propaganda()); // defender's pillowfort
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack after paying the {2} tax");
    assert_eq!(g.attacking().len(), 1, "attacker declared");
    assert_eq!(g.players[0].mana_pool.total(), 0, "the {{2}} tax was paid");
    assert!(g.battlefield_find(atk).unwrap().tapped, "attacker tapped");
}

#[test]
fn propaganda_tax_unpaid_rejects_attack() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::propaganda());
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.players[0].mana_pool.add_colorless(1); // one short of the {2} tax
    let err = g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }]));
    assert!(err.is_err(), "can't attack without paying the full tax");
    assert!(g.attacking().is_empty(), "no attacker declared");
    assert!(!g.battlefield_find(atk).unwrap().tapped, "attacker not tapped (rolled back)");
    assert_eq!(g.players[0].mana_pool.total(), 1, "mana not spent (payment rolled back)");
}

#[test]
fn ghostly_prison_taxes_like_propaganda() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::ghostly_prison());
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack after paying Ghostly Prison's {2}");
    assert_eq!(g.attacking().len(), 1);
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

#[test]
fn stacked_tax_enchantments_are_additive() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::propaganda());
    g.add_card_to_battlefield(1, catalog::ghostly_prison());
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.players[0].mana_pool.add_colorless(4); // {2} + {2}
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("pay {4} for two stacked tax enchantments");
    assert_eq!(g.attacking().len(), 1);
    assert_eq!(g.players[0].mana_pool.total(), 0, "both taxes paid");
}

/// The tax is per attacking creature: two attackers into one Propaganda cost
/// {4}, and {2} is short.
#[test]
fn propaganda_tax_scales_per_attacker() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::propaganda());
    let a1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let a2 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(a1);
    g.clear_sickness(a2);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.players[0].mana_pool.add_colorless(2); // only enough for one attacker
    let err = g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a1, target: AttackTarget::Player(1) },
        Attack { attacker: a2, target: AttackTarget::Player(1) },
    ]));
    assert!(err.is_err(), "{{2}} can't cover the {{4}} tax for two attackers");
    g.players[0].mana_pool.add_colorless(2); // top up to {4}
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a1, target: AttackTarget::Player(1) },
        Attack { attacker: a2, target: AttackTarget::Player(1) },
    ])).expect("two attackers, {4} tax paid");
    assert_eq!(g.attacking().len(), 2);
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

#[test]
fn cr_508_1g_ghostly_prison_taxes_attackers() {
    use crabomination::game::types::{AttackTarget, Attack};
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    g.clear_sickness(atk);
    g.add_card_to_battlefield(1, catalog::ghostly_prison());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    // No mana floating: the attack is rejected (can't pay the {2} tax).
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).is_err(), "attack rejected without paying the tax");
    // Pay {2}: the attack goes through and the mana is consumed.
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack legal once tax is payable");
    assert_eq!(g.players[0].mana_pool.total(), 0, "the tax was spent");
}

#[test]
fn cr_508_1g_windborn_muse_does_not_tax_planeswalker_attacks() {
    use crabomination::game::types::{AttackTarget, Attack};
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    g.clear_sickness(atk);
    // Player 1 has Windborn Muse (player-only tax) and a planeswalker.
    g.add_card_to_battlefield(1, catalog::windborn_muse());
    let pw = g.add_card_to_battlefield(1, catalog::teferi_time_raveler());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    // Attacking the planeswalker is free (Windborn Muse protects only the player).
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Planeswalker(pw),
    }])).expect("planeswalker attack is untaxed");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// Sphere of Safety taxes {X} = enchantments you control; with only Sphere out
/// it counts itself, so the tax is {1}.
#[test]
fn sphere_of_safety_counts_itself() {
    use crabomination::game::types::{AttackTarget, Attack};
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    g.clear_sickness(atk);
    g.add_card_to_battlefield(1, catalog::sphere_of_safety());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("pay {1} (Sphere counts itself) to attack");
    assert_eq!(g.players[0].mana_pool.total(), 0, "the {{1}} tax was paid");
}

/// Sphere of Safety's tax scales with the defender's enchantment count: a
/// second (non-tax) enchantment pushes the tax to {2}.
#[test]
fn sphere_of_safety_scales_with_enchantment_count() {
    use crabomination::game::types::{AttackTarget, Attack};
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    g.clear_sickness(atk);
    g.add_card_to_battlefield(1, catalog::sphere_of_safety());
    g.add_card_to_battlefield(1, catalog::glorious_anthem()); // 2nd, non-tax enchantment
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.players[0].mana_pool.add_colorless(1);
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).is_err(), "{{1}} can't cover the {{2}} tax for two enchantments");
    g.players[0].mana_pool.add_colorless(1); // top up to {2}
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("pay {2} for two enchantments");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// Settle the Wreckage exiles all attacking creatures.
#[test]
fn settle_the_wreckage_exiles_attackers() {
    use crabomination::game::types::{AttackTarget, Attack};
    use crabomination::mana::Color;
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    let settle = g.add_card_to_hand(0, catalog::settle_the_wreckage());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: settle, target: Some(crabomination::game::types::Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Settle the Wreckage");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == atk), "attacking creature exiled");
}

/// ...and the exiled attackers' controller may replace them with that many
/// basic lands, tapped (`audit_oracle_verbs.py`, `search_library` class — the
/// compensation half was omitted, so the bot only ever saw the upside).
#[test]
fn settle_the_wreckage_pays_the_victim_in_basics() {
    use crabomination::game::types::{AttackTarget, Attack};
    use crabomination::mana::Color;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Two attackers, both player 1's, so "that player" is the opponent.
    g.active_player_idx = 1;
    let a1 = g.add_card_to_battlefield(1, body("Bear", 2, 2, vec![]));
    let a2 = g.add_card_to_battlefield(1, body("Bear", 2, 2, vec![]));
    for a in [a1, a2] { g.clear_sickness(a); }
    let l1 = g.add_card_to_library(1, catalog::forest());
    let l2 = g.add_card_to_library(1, catalog::forest());
    let l3 = g.add_card_to_library(1, catalog::forest());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a1, target: AttackTarget::Player(0) },
        Attack { attacker: a2, target: AttackTarget::Player(0) },
    ])).expect("attack");
    let settle = g.add_card_to_hand(0, catalog::settle_the_wreckage());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.decider = Box::new(ScriptedDecider::new(vec![
        DecisionAnswer::Bool(true), // "that player may…"
        DecisionAnswer::Search(Some(l1)),
        DecisionAnswer::Search(Some(l2)),
    ]));
    g.perform_action(GameAction::CastSpell {
        card_id: settle, target: Some(crabomination::game::types::Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Settle the Wreckage");
    drain_stack(&mut g);
    assert_eq!(g.exile.iter().filter(|c| c.id == a1 || c.id == a2).count(), 2, "both exiled");
    let fetched = [l1, l2, l3]
        .iter()
        .filter(|id| g.battlefield.iter().any(|c| c.id == **id))
        .count();
    assert_eq!(fetched, 2, "two exiled attackers buy two basics, not three");
    assert!(
        g.battlefield.iter().filter(|c| c.id == l1 || c.id == l2 || c.id == l3).all(|c| c.tapped),
        "and they enter tapped",
    );
}

/// Beastmaster Ascension gains a quest counter whenever a creature you control
/// attacks.
#[test]
fn beastmaster_ascension_accrues_quest_counter_on_attack() {
    use crabomination::card::CounterType;
    use crabomination::game::types::{AttackTarget, Attack};
    let mut g = two_player_game();
    let asc = g.add_card_to_battlefield(0, catalog::beastmaster_ascension());
    // The printed "you may" is now asked; accept it.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new(
        std::iter::repeat_with(|| crabomination::decision::DecisionAnswer::Bool(true)).take(4),
    ));
    let atk = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(asc).unwrap().counter_count(CounterType::Quest), 1,
        "one quest counter per attacking creature");
}

/// CR 509.1g — "can't be blocked by more than one creature": a second blocker
/// on the same attacker is rejected; a single block is legal.
#[test]
fn cr_509_1g_cant_be_blocked_by_more_than_one() {
    use crabomination::card::Keyword;
    use crabomination::game::types::{AttackTarget, Attack};
    let mut g = two_player_game();
    let mut def = body("Sleek Skulker", 3, 3, vec![]);
    def.keywords = vec![Keyword::CantBeBlockedByMoreThanOne];
    let atk = g.add_card_to_battlefield(0, def);
    let b1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    assert!(
        g.perform_action(GameAction::DeclareBlockers(vec![(b1, atk), (b2, atk)])).is_err(),
        "two blockers on a single-block-only attacker is illegal"
    );
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, atk)])).expect("one blocker is fine");
}

// ── CR 702.26e — phasing out mid-combat leaves combat ─────────────────────────

#[test]
fn cr_702_26e_phase_out_removes_attacker_from_combat() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.attacking().len(), 1, "attacker declared");
    // Phase the attacker out mid-combat: it leaves combat and the battlefield.
    let ctx = EffectContext::for_spell(0, Some(Target::Permanent(atk)), 0, 0);
    let _ = g.resolve_effect(
        &Effect::PhaseOut { what: Selector::Target(0), until_source_leaves: false }, &ctx,
    ).expect("phase out resolves");
    assert!(g.battlefield_find(atk).is_none(), "attacker phased out");
    assert!(g.attacking().is_empty(), "phased-out attacker no longer in combat");
}

/// The attack tax auto-taps mana sources for a shortfall — an empty pool
/// with two untapped Plains still pays Ghostly Prison's {2}.
#[test]
fn cr_508_1g_attack_tax_auto_taps_lands() {
    use crabomination::game::types::{AttackTarget, Attack};
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    g.clear_sickness(atk);
    let l1 = g.add_card_to_battlefield(0, catalog::plains());
    let l2 = g.add_card_to_battlefield(0, catalog::plains());
    g.add_card_to_battlefield(1, catalog::ghostly_prison());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("auto-tap covers the tax");
    assert!(g.battlefield_find(l1).unwrap().tapped && g.battlefield_find(l2).unwrap().tapped);
    assert_eq!(g.players[0].mana_pool.total(), 0, "tapped mana all went to the tax");
}

/// The block tax auto-taps the blocking player's mana sources too.
#[test]
fn cr_509_1d_block_tax_auto_taps_lands() {
    use crabomination::game::types::{AttackTarget, Attack};
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    g.clear_sickness(atk);
    let blocker = g.add_card_to_battlefield(1, body("Wall", 0, 4, vec![]));
    let land = g.add_card_to_battlefield(1, catalog::plains());
    use crabomination::card::{CardDefinition, CardType, StaticAbility};
    use crabomination::effect::{StaticEffect, Value};
    g.add_card_to_battlefield(1, CardDefinition {
        name: "Toll Booth",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Creatures can't block unless their controller pays {1} for each.",
            effect: StaticEffect::BlockTaxToController {
                amount: Value::Const(1),
                only_while_attacking: false,
                filter: None,
                life: false,
            },
        }],
        ..Default::default()
    });
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).unwrap();
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, atk)]))
        .expect("auto-tap covers the block tax");
    assert!(g.battlefield_find(land).unwrap().tapped, "Plains tapped for the {{1}}");
}


/// CR 702.16e — protection from a mana-value parity prevents combat damage
/// from a source whose mana value matches the chosen quality. Lavabrink
/// Venturer that chose "even" takes no damage from an even-MV attacker.
#[test]
fn cr_702_16e_parity_protection_prevents_combat_damage() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Player 0 attacks with Grizzly Bears (mana value 2 — even).
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // CR 614.12 — the parity is an as-enters replacement now; script the
    // answer first and enter through the fixture that applies it.
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Mode(0)])); // even
    let venturer = g.add_card_to_battlefield_entering(1, catalog::lavabrink_venturer()); // 3/3
    g.fire_self_etb_triggers(venturer, 1);
    drain_stack(&mut g);
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(venturer, atk)])).expect("block");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    // Even-protected Venturer takes no damage from the even-MV Bears.
    assert_eq!(g.battlefield_find(venturer).map(|c| c.damage), Some(0),
        "combat damage from an even-MV source is prevented");
}

/// The combat preview surfaces Afflict life loss on a blocked attacker
/// (CR 702.131 — server-side combat math).
#[test]
fn combat_preview_reflects_afflict_on_block() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body("Raptor", 3, 3, vec![shortcut::afflict(2)]));
    let blk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    let view = crabomination::server::view::project(&g, 0);
    let prev = view.combat_preview.expect("preview during combat");
    // Blocked 3/3 deals no face damage, but Afflict 2 still drains P1.
    assert_eq!(prev.damage_to_players, vec![(1, 2)], "Afflict 2 shown as 2 to P1");
}

/// CR 500.7 — the client view flags an extra combat/end step via `extra_phase`
/// so the phase bar can mark a looped phase.
#[test]
fn cr_500_7_view_flags_extra_combat_and_end_step() {
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    // First combat: not an extra phase.
    g.step = TurnStep::BeginCombat;
    g.combat_phases_this_turn = 1;
    assert!(!crabomination::server::view::project(&g, 0).extra_phase, "first combat isn't extra");
    // Second (looped) combat: flagged.
    g.combat_phases_this_turn = 2;
    assert!(crabomination::server::view::project(&g, 0).extra_phase, "second combat is extra");
    // Outside combat the combat count doesn't flag the phase.
    g.step = TurnStep::PostCombatMain;
    assert!(!crabomination::server::view::project(&g, 0).extra_phase, "main phase never extra");
    // A repeated end step is flagged too.
    g.step = TurnStep::End;
    g.end_steps_this_turn = 2;
    assert!(crabomination::server::view::project(&g, 0).extra_phase, "second end step is extra");
}

// ── CR 702.25 Flanking / 702.23 Rampage / 702.45 Bushido combat behavior ─────

/// CR 702.25 — a flanking attacker gives a nonflanking blocker -1/-1.
#[test]
fn cr_702_25_flanking_shrinks_nonflanking_blocker() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body_kw("Flanker", 2, 2, vec![Keyword::Flanking]));
    let blk = g.add_card_to_battlefield(1, body_kw("Blocker", 1, 1, vec![]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    // The 1/1 blocker becomes 0/0 and dies to the SBA before dealing damage.
    assert!(!g.battlefield.iter().any(|c| c.id == blk), "nonflanking blocker died to -1/-1");
    assert_eq!(g.battlefield_find(atk).unwrap().damage, 0, "flanker took no damage back");
}

// CR 702.23 — Rampage: covered by cr_702_23_rampage_pumps_per_extra_blocker in
// cr_rules.rs (same mechanic/assertion, using the real Craw Giant).

/// CR 702.45 — Bushido N: +N/+N when this creature blocks or becomes blocked.
#[test]
fn cr_702_45_bushido_pumps_when_blocked() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, body_kw("Samurai", 2, 2, vec![Keyword::Bushido(2)]));
    let blk = g.add_card_to_battlefield(1, body_kw("Wall", 0, 4, vec![]));
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");
    drain_stack(&mut g);
    // Becoming blocked triggers Bushido 2 → the 2/2 attacker is a 4/4.
    assert_eq!(g.computed_permanent(atk).unwrap().power, 4, "Bushido 2 on becoming blocked");
}

/// CR 508.1d — a creature with "attacks each combat if able" (Volatile Rig's
/// `MustAttack`) must be in the declared batch; an empty declaration is illegal
/// while it can legally attack.
#[test]
fn cr_508_1d_must_attack_creature_is_forced_to_attack() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    let rig = g.add_card_to_battlefield(0, catalog::volatile_rig());
    g.clear_sickness(rig);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![])).is_err(),
        "declaring no attackers is illegal while the Rig must attack");
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: rig, target: AttackTarget::Player(1),
    }])).expect("legal once the Rig is declared");
}

/// CR 508.1d / 613 — the same requirement when the keyword is *granted*, not
/// printed. `declare_attackers_banded`'s layer pass covers only the declared
/// participants unless `board_keyword_in_scope` says some permanent can carry
/// an attack requirement; these two pin the gate's non-printed legs, so
/// dropping either from the disjunction fails here rather than silently
/// dropping the requirement in a training run.
#[test]
fn cr_508_1d_eot_granted_must_attack_is_still_forced() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    if let Some(c) = g.battlefield_find_mut(bear) {
        c.granted_keywords_eot.push(Keyword::MustAttack);
    }
    advance_to(&mut g, TurnStep::DeclareAttackers);
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![])).is_err(),
        "an EOT-granted MustAttack forces the declaration");
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }])).expect("legal once declared");
}

#[test]
fn cr_508_1d_layer_granted_must_attack_is_still_forced() {
    use crabomination::game::layers::{
        AffectedPermanents, ContinuousEffect, EffectDuration, Layer, Modification,
    };
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let timestamp = g.next_timestamp();
    g.add_continuous_effect(ContinuousEffect {
        timestamp,
        source: bear,
        affected: AffectedPermanents::just(bear),
        layer: Layer::L6Ability,
        sublayer: None,
        duration: EffectDuration::WhileSourceOnBattlefield,
        modification: Modification::AddKeyword(Keyword::MustAttack),
    });
    advance_to(&mut g, TurnStep::DeclareAttackers);
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![])).is_err(),
        "a layer-6 AddKeyword MustAttack forces the declaration");
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }])).expect("legal once declared");
}

/// CR 726.3 — only one player is the monarch; becoming it displaces the old.
#[test]
fn cr_726_3_only_one_monarch_at_a_time() {
    let mut g = two_player_game();
    let mut events = vec![];
    g.set_monarch(0, &mut events);
    assert_eq!(g.monarch, Some(0));
    g.set_monarch(1, &mut events);
    assert_eq!(g.monarch, Some(1), "the crown moves rather than being shared");
}

/// CR 726.4 — a monarch leaving on their own turn hands the crown to the next
/// player in turn order, not to nobody.
#[test]
fn cr_726_4_monarch_leaving_on_their_turn_passes_the_crown() {
    let mut g = crabomination::game::multi_player_game(3);
    let mut events = vec![];
    g.active_player_idx = 0;
    g.set_monarch(0, &mut events);
    g.concede(0);
    assert_eq!(g.monarch, Some(1), "next in turn order takes it");
}

// ── CR 511.3 — combatants leave combat as the end of combat step ENDS ──────

/// CR 511.3 — attackers are still attacking after combat damage and through
/// the end of combat step, so an "at end of combat" trigger counts them
/// (CR 511.2); they are removed from combat only as that step ends. The
/// engine used to tear combat down as regular damage was dealt.
#[test]
fn cr_511_3_attackers_stay_in_combat_through_end_of_combat() {
    use crabomination::card::{EventKind, EventScope, EventSpec, SelectionRequirement as R};
    use crabomination::effect::{Effect, Selector, Value};
    let counter = body(
        "Combat Tallier",
        0,
        4,
        vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::EndCombat), EventScope::YourControl),
            effect: Effect::GainLife {
                who: Selector::You,
                amount: Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(R::IsAttacking))),
            },
        }],
    );
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, counter);
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(a);
    g.clear_sickness(b);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(1) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    let life = g.players[0].life;
    advance_to(&mut g, TurnStep::EndCombat);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 16, "damage was dealt once");
    assert_eq!(g.players[0].life, life + 2, "both attackers still attacking at end of combat");
    let attacking = |g: &GameState, id| {
        g.evaluate_requirement_static(&R::IsAttacking, &crabomination::game::Target::Permanent(id), 0, None)
    };
    assert!(attacking(&g, a));
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert!(!attacking(&g, a) && !attacking(&g, b), "removed from combat as the step ended");
    assert_eq!(g.players[1].life, 16);
}

/// CR 509.1c — a declaration obeys as many requirements as it can: the one
/// creature able to block "must be blocked if able" can't block another
/// attacker instead. It may when moving would strand a menace block, or when
/// a requirement put it there. The bot's plan moves its blocker over.
#[test]
fn cr_509_1c_a_block_that_answers_nothing_gives_way() {
    let with = |k: Keyword| crabomination::card::CardDefinition { keywords: vec![k], ..catalog::hill_giant() };
    let table = |other: crabomination::card::CardDefinition, blockers: usize| {
        let mut g = multi_player_game(3);
        let cmd = g.add_card_to_battlefield(2, catalog::grizzly_bears());
        g.players[2].commanders.push(cmd);
        g.active_player_idx = 0;
        let lure = g.add_card_to_battlefield(0, with(Keyword::MustBeBlocked));
        let other = g.add_card_to_battlefield(0, other);
        let bs: Vec<_> = (0..blockers).map(|_| g.add_card_to_battlefield(1, catalog::craw_wurm())).collect();
        for id in [lure, other] {
            g.clear_sickness(id);
        }
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let at = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
        g.perform_action(GameAction::DeclareAttackers(vec![at(lure), at(other)])).unwrap();
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        (g, lure, other, bs)
    };
    let ok = |g: &GameState, pairs: Vec<(CardId, CardId)>| {
        g.clone().perform_action(GameAction::DeclareBlockers(pairs)).is_ok()
    };
    let (g, lure, other, b) = table(catalog::hill_giant(), 1);
    assert!(!ok(&g, vec![(b[0], other)]) && ok(&g, vec![(b[0], lure)]));
    let plan = crabomination::server::bot::pick_blocks_for_test(&g, 1);
    assert!(ok(&g, plan.clone()) && plan.contains(&(b[0], lure)), "{plan:?}");
    // Two on a menace attacker: neither can leave without stranding the other.
    let (g, lure, other, b) = table(with(Keyword::Menace), 2);
    assert!(ok(&g, vec![(b[0], other), (b[1], other)]) && ok(&g, vec![(b[0], lure)]));
    // Two that must be blocked and one body: either will do.
    let (g, lure, other, b) = table(with(Keyword::MustBeBlocked), 1);
    assert!(ok(&g, vec![(b[0], other)]) && ok(&g, vec![(b[0], lure)]) && !ok(&g, vec![]));
}

/// CR 508.1 / 509.1 — a duel's declarations come before anyone acts too: the
/// attacker can't cast into an undeclared attack, nor the defender into
/// undeclared blocks (60 of 6,603 block declarations in the FRA corpus had a
/// spell on the stack). A mana ability still pays for the declaration, a pass
/// declares nothing, and the window after each declaration is open.
#[test]
fn cr_508_1_509_1_a_duel_declares_before_anyone_acts() {
    use crabomination::game::GameError;
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    let growths = [0, 1].map(|s| g.add_card_to_hand(s, catalog::giant_growth()));
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    let grow = |i: usize, on| GameAction::CastSpell {
        card_id: growths[i],
        target: Some(Target::Permanent(on)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.active_player_idx = 0;
    g.step = TurnStep::BeginCombat;
    g.priority.player_with_priority = 0;
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.players[0].mana_pool.add(Color::Green, 1);
    assert!(matches!(g.perform_action(grow(0, attacker)), Err(GameError::DeclareFirst)));
    let attack = Attack { attacker, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![attack])).expect("attack");
    g.perform_action(grow(0, attacker)).expect("after the attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.player_with_priority(), 1, "the defender declares");
    g.perform_action(GameAction::ActivateAbility {
        card_id: forest,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("a mana ability is no exception to wait for (CR 509.1e)");
    assert!(matches!(g.perform_action(grow(1, blocker)), Err(GameError::DeclareFirst)));
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).expect("block");
    assert_eq!(g.player_with_priority(), 0, "the active player acts first (CR 509.2)");
    g.perform_action(GameAction::PassPriority).expect("pass");
    g.players[1].mana_pool.add(Color::Green, 1);
    g.perform_action(grow(1, blocker)).expect("after the blocks");
}

/// CR 508.1a / 509.1a — passing instead of declaring is an attack, or a block,
/// with nothing, and the turn goes on.
#[test]
fn cr_508_1a_a_duel_pass_declares_nothing() {
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    g.active_player_idx = 0;
    g.step = TurnStep::BeginCombat;
    g.priority.player_with_priority = 0;
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    let mut idle = g.clone();
    for _ in 0..2 {
        idle.perform_action(GameAction::PassPriority).expect("no attack");
    }
    assert_eq!(idle.step, TurnStep::EndCombat, "no blocks without an attack (CR 508.8)");
    let attack = Attack { attacker, target: AttackTarget::Player(1) };
    // The attack is over for the step, whatever the opponent does next.
    let mut late = g.clone();
    let growth = late.add_card_to_hand(1, catalog::giant_growth());
    let bear = late.battlefield.iter().find(|c| c.controller == 1).expect("theirs").id;
    late.players[1].mana_pool.add(Color::Green, 1);
    late.perform_action(GameAction::PassPriority).expect("no attack");
    late.perform_action(GameAction::CastSpell {
        card_id: growth,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("the opponent acts");
    while late.player_with_priority() != 0 {
        late.perform_action(GameAction::PassPriority).expect("and passes");
    }
    assert_eq!(late.step, TurnStep::DeclareAttackers);
    let again = late.perform_action(GameAction::DeclareAttackers(vec![attack]));
    assert!(matches!(again, Err(crabomination::game::GameError::AttackersAlreadyDeclared)));
    g.perform_action(GameAction::DeclareAttackers(vec![attack])).expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::PassPriority).expect("no blocks");
    assert!(g.blockers_declared() && g.player_with_priority() == 0);
}
