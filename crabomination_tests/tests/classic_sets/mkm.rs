//! Tests for the Murders at Karlov Manor (MKM) and Lost Caverns of Ixalan
//! (LCI) keyword actions: Suspect (701.60), Collect Evidence (701.59), and
//! Discover (701.57).

use crabomination::catalog;
use crabomination::card::{CounterType, Keyword};
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::*;
use crabomination::game::{drain_stack, two_player_game};
use crabomination::game::types::Target;
use crabomination::mana::Color;
use crabomination::TurnStep;

// ── Suspect (CR 701.60) ──────────────────────────────────────────────────────

/// A suspected creature gains menace and can't block (computed keywords).
#[test]
fn barbed_servitor_etb_suspects_itself() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::barbed_servitor());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Barbed Servitor");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).unwrap().suspected, "ETB suspected itself");
    let cp = g.computed_permanent(id).unwrap();
    assert!(cp.keywords().contains(&Keyword::Menace), "suspected → menace");
    assert!(cp.keywords().contains(&Keyword::CantBlock), "suspected → can't block");
}

/// Repeat Offender suspects itself, then on a second activation (while
/// suspected) grows with a +1/+1 counter instead.
#[test]
fn repeat_offender_toggles_suspect_then_grows() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::repeat_offender());
    drain_stack(&mut g);
    // First activation: not suspected → suspect it.
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).unwrap().suspected, "now suspected");
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
    // Second activation: suspected → +1/+1 counter.
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate again");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne),
        1,
        "suspected → grows instead",
    );
}

/// Reasonable Doubt suspects a creature alongside the counter clause.
#[test]
fn reasonable_doubt_suspects_target_creature() {
    let mut g = two_player_game();
    // The creature to suspect, on the battlefield.
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // P1 casts a spell for the counter clause to target (P1 can't pay {2}).
    let spell = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 2);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("opponent casts a spell");
    let id = g.add_card_to_hand(0, catalog::reasonable_doubt());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(spell)),
        additional_targets: vec![Target::Permanent(victim)], mode: None, x_value: None,
    }).expect("cast Reasonable Doubt");
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).unwrap().suspected, "creature suspected");
}

/// "Suspect up to one target creature" — the suspect clause is optional, so
/// Reasonable Doubt still counters with no creature target supplied.
#[test]
fn reasonable_doubt_resolves_with_no_creature_target() {
    let mut g = two_player_game();
    let spell = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 2);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("opponent casts a spell");
    let id = g.add_card_to_hand(0, catalog::reasonable_doubt());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(spell)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Reasonable Doubt with no creature target");
    drain_stack(&mut g);
    // The countered spell never resolved → not on the battlefield.
    assert!(g.battlefield_find(spell).is_none(), "spell countered without a creature to suspect");
}

// ── Collect Evidence (CR 701.59) ─────────────────────────────────────────────

/// Sample Collector collects evidence on attack and grows a creature.
#[test]
fn sample_collector_collects_evidence_and_grows() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::sample_collector());
    g.clear_sickness(id);
    // Graveyard fodder totaling MV ≥ 3 (two MV-2 bears = 4).
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    // Yes to "collect evidence 3"; the +1/+1 counter auto-targets the attacker.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: id, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.len() < 2, "evidence exiled from graveyard");
    assert_eq!(
        g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne),
        1,
        "collected evidence → +1/+1 counter",
    );
}

/// Without enough evidence in the graveyard, the payoff does not fire.
#[test]
fn sample_collector_without_evidence_does_nothing() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::sample_collector());
    g.clear_sickness(id);
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: id, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne),
        0,
        "no evidence → no counter",
    );
}

/// A `wants_ui` controller picks exactly which graveyard cards to exile for
/// evidence; the engine honors that choice over the auto cheapest-set.
#[test]
fn collect_evidence_ui_picker_honors_chosen_cards() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::sample_collector());
    g.clear_sickness(id);
    g.players[0].wants_ui = true;
    // MV-2 bears ×2 plus an MV-1 Bolt. Auto would take Bolt+one bear (=3);
    // the human instead exiles both bears (=4), leaving the Bolt behind.
    let bear_a = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let bear_b = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![bear_a, bear_b])]));
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: id, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    // CR 603.12 — the counter's target is named as the reflexive payoff goes
    // on the stack, after the evidence is collected: a prompting seat is
    // asked mid-resolution, not at the attack trigger's push.
    g.submit_decision(DecisionAnswer::Target(Target::Permanent(id))).expect("target");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt), "Bolt left in graveyard");
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == bear_a || c.id == bear_b),
        "chosen bears exiled");
    assert_eq!(
        g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne), 1,
        "evidence collected → +1/+1 counter",
    );
}

// ── Discover (CR 701.57) ─────────────────────────────────────────────────────

/// Geological Appraiser discovers 3 and the controller casts the hit for free.
#[test]
fn geological_appraiser_discovers_and_casts() {
    let mut g = two_player_game();
    // Top of library: a cheap creature the discover will hit.
    let bears = g.add_card_to_library(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let id = g.add_card_to_hand(0, catalog::geological_appraiser());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Geological Appraiser");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_some(), "discovered creature cast for free");
}

/// "If you cast it" — Geological Appraiser put directly onto the battlefield
/// (not cast) does not discover (CR 603.x, SourceWasCast gate).
#[test]
fn geological_appraiser_no_discover_when_not_cast() {
    let mut g = two_player_game();
    let bears = g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::geological_appraiser());
    drain_stack(&mut g);
    assert!(g.players[0].library.iter().any(|c| c.id == bears), "no discover: library top untouched");
}

/// Declining the free cast puts the discovered card into hand instead.
#[test]
fn discover_decline_puts_card_in_hand() {
    let mut g = two_player_game();
    let bears = g.add_card_to_library(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    let id = g.add_card_to_hand(0, catalog::geological_appraiser());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Geological Appraiser");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == bears), "declined → went to hand");
}

// ── Investigate / Map tokens ─────────────────────────────────────────────────

/// Deduce draws a card and investigates (mints a Clue token).
#[test]
fn deduce_draws_and_investigates() {
    let mut g = two_player_game();
    let drawn = g.add_card_to_library(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::deduce());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Deduce");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == drawn), "drew the top card");
    assert!(
        g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Clue"),
        "investigated → Clue token",
    );
}

/// Novice Inspector investigates on enter.
#[test]
fn novice_inspector_investigates_on_etb() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::novice_inspector());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Novice Inspector");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Clue"), "ETB Clue token");
}

/// Spyglass Siren makes a Map token on enter.
#[test]
fn spyglass_siren_makes_map_on_etb() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::spyglass_siren());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Spyglass Siren");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Map"), "ETB Map token");
}

/// Izoni collects evidence on enter and makes two Spider tokens.
#[test]
fn izoni_collects_evidence_for_spiders() {
    let mut g = two_player_game();
    // Graveyard fodder MV ≥ 4 (two MV-2 bears + a Bolt → ≥ 4).
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let id = g.add_card_to_hand(0, catalog::izoni_center_of_the_web());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Izoni");
    drain_stack(&mut g);
    let spiders = g.battlefield.iter().filter(|c| c.definition.name == "Spider").count();
    assert_eq!(spiders, 2, "collected evidence → two Spider tokens");
}

/// Izoni's second ability — "Sacrifice four tokens: Surveil 2, then draw two
/// cards. You gain 2 life." — was absent from the definition entirely
/// (`audit_oracle_verbs.py`'s `surveil` class).
#[test]
fn izoni_sacrifices_four_tokens_to_surveil_and_draw() {
    let mut g = two_player_game();
    let izoni = g.add_card_to_battlefield(0, catalog::izoni_center_of_the_web());
    let spider = crabomination::card::TokenDefinition {
        name: "Spider".into(),
        power: 2,
        toughness: 1,
        card_types: vec![crabomination::card::CardType::Creature],
        ..Default::default()
    };
    for _ in 0..4 {
        g.add_token_to_battlefield(0, &spider);
    }
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    // Surveil 2 is left to the default decider (it keeps everything on top),
    // so the two draws below come off a library of known size.
    let hand_before = g.players[0].hand.len();
    let life_before = g.players[0].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: izoni,
        ability_index: 0,
        target: None,
        additional_targets: Vec::new(),
        x_value: None,
        mode: None,
    })
    .expect("sacrifice four tokens");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield.iter().filter(|c| c.is_token).count(),
        0,
        "all four tokens went to the cost"
    );
    assert_eq!(g.players[0].hand.len(), hand_before + 2, "drew two");
    assert_eq!(g.players[0].life, life_before + 2, "gained 2 life");
    assert!(g.battlefield_find(izoni).is_some(), "Izoni itself is not a token");
}

/// Trumpeting Carnosaur is a 7/6 trampler that discovers 5 on enter.
#[test]
fn trumpeting_carnosaur_discovers_five() {
    let mut g = two_player_game();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt()); // MV 1 ≤ 5
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    let id = g.add_card_to_hand(0, catalog::trumpeting_carnosaur());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Trumpeting Carnosaur");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).unwrap().definition.keywords.contains(&Keyword::Trample));
    assert!(g.players[0].hand.iter().any(|c| c.id == bolt), "discover 5 → declined to hand");
}

/// "{2}{R}, Discard this card: It deals 3 damage to target creature or
/// planeswalker" — the channel ability Trumpeting Carnosaur shipped without
/// (oracle-verb audit, `damage` class).
#[test]
fn trumpeting_carnosaur_discards_itself_to_burn_a_creature() {
    let mut g = two_player_game();
    let carno = g.add_card_to_hand(0, catalog::trumpeting_carnosaur());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: carno, ability_index: 0, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate from hand");
    drain_stack(&mut g);
    g.check_state_based_actions();
    assert!(g.battlefield_find(bear).is_none(), "the 2/2 took 3");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == carno), "discarded as the cost");
}

// ── More MKM cards ───────────────────────────────────────────────────────────

/// Cold Case Cracker investigates when it dies.
#[test]
fn cold_case_cracker_investigates_on_death() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::cold_case_cracker());
    drain_stack(&mut g);
    // Kill it with a Bolt.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(id)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("bolt the Cracker");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).is_none(), "Cracker died");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Clue"), "death → Clue token");
}

/// Not on My Watch exiles an attacking creature.
#[test]
fn not_on_my_watch_exiles_attacker() {
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(0),
    }])).expect("attack");
    // P0 responds with the instant.
    let id = g.add_card_to_hand(0, catalog::not_on_my_watch());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(attacker)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Not on My Watch");
    drain_stack(&mut g);
    assert!(g.battlefield_find(attacker).is_none(), "attacker exiled");
    assert!(g.exile.iter().any(|c| c.id == attacker), "attacker is in exile");
}

/// Person of Interest suspects itself and makes a Detective token.
#[test]
fn person_of_interest_suspects_self_and_makes_detective() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::person_of_interest());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Person of Interest");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).unwrap().suspected, "suspected itself");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Detective"), "made a Detective");
}

/// Get a Leg Up pumps +1/+1 per creature you control and grants reach.
#[test]
fn get_a_leg_up_pumps_per_creature_and_grants_reach() {
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2 creatures controlled
    drain_stack(&mut g);
    let id = g.add_card_to_hand(0, catalog::get_a_leg_up());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(a)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Get a Leg Up");
    drain_stack(&mut g);
    let cp = g.computed_permanent(a).unwrap();
    assert_eq!(cp.power, 4, "2/2 base + (2 creatures) = 4 power");
    assert!(cp.keywords().contains(&Keyword::Reach), "gained reach");
}

/// Inside Source makes a Detective token on enter.
#[test]
fn inside_source_makes_detective() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::inside_source());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Inside Source");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Detective"), "ETB Detective token");
}

/// Defossilize reanimates a creature and explores it twice.
#[test]
fn defossilize_reanimates_and_explores_twice() {
    let mut g = two_player_game();
    let dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    // Two nonland cards on top so both explores land +1/+1 counters.
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::lightning_bolt());
    let id = g.add_card_to_hand(0, catalog::defossilize());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(dead)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Defossilize");
    drain_stack(&mut g);
    let c = g.battlefield_find(dead).expect("reanimated");
    assert_eq!(c.counter_count(CounterType::PlusOnePlusOne), 2, "explored twice → two counters");
}

/// Goldvein Hydra enters with X +1/+1 counters and keeps its keywords.
#[test]
fn goldvein_hydra_enters_with_x_counters() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::goldvein_hydra());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3); // X = 3
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(3),
    }).expect("cast Goldvein Hydra for X=3");
    drain_stack(&mut g);
    let cp = g.computed_permanent(id).unwrap();
    assert_eq!(cp.power, 3, "0/0 + 3 counters = 3 power");
    assert!(cp.keywords().contains(&Keyword::Trample) && cp.keywords().contains(&Keyword::Haste));
}

/// Goldvein Hydra's dies-trigger reads its *last-known* (counter-boosted)
/// power via CR 603.10 LKI, minting that many Treasures — not the 0 printed
/// power its graveyard copy would otherwise report.
#[test]
fn goldvein_hydra_dies_mints_power_many_treasures() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::goldvein_hydra());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(4); // X = 4
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(4),
    }).expect("cast Goldvein Hydra for X=4");
    drain_stack(&mut g);
    // Lethal damage → dies via SBA, dies-trigger goes on the stack.
    g.battlefield_find_mut(id).unwrap().damage = 4;
    g.check_state_based_actions();
    drain_stack(&mut g);
    let treasures = g.battlefield.iter()
        .filter(|c| c.definition.name == "Treasure").count();
    assert_eq!(treasures, 4, "4-power hydra dies → four Treasures");
}

/// Slimy Dualleech buffs a small creature at the start of combat.
#[test]
fn slimy_dualleech_buffs_small_creature_at_combat() {
    let mut g = two_player_game();
    let slimy = g.add_card_to_battlefield(0, catalog::slimy_dualleech());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2, power 2
    drain_stack(&mut g);
    // Advance into combat so the begin-combat trigger fires.
    while g.step != TurnStep::BeginCombat {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    // The trigger buffs one of the two eligible (power ≤ 2) creatures.
    let buffed = [slimy, bears].into_iter().any(|id| {
        let cp = g.computed_permanent(id).unwrap();
        cp.keywords().contains(&Keyword::Deathtouch)
    });
    assert!(buffed, "a small creature gained deathtouch from Slimy Dualleech");
}

// ── 2026-08 gap wave ────────────────────────────────────────────────────────

/// Delney doubles a small creature's trigger and leaves a big one alone.
#[test]
fn delney_doubles_small_creature_triggers() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::delney_streetwise_lookout());
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::forest());
    }
    drain_stack(&mut g);
    let before = g.players[0].hand.len();
    // Novice Inspector (1/1) investigates on entry — Delney fires it twice.
    g.move_card_to_battlefield_for_test(0, catalog::novice_inspector());
    drain_stack(&mut g);
    let clues = g.battlefield.iter().filter(|c| c.definition.name == "Clue").count();
    assert_eq!(clues, 2, "the power-1 body's ETB triggered an additional time");
    assert_eq!(g.players[0].hand.len(), before, "no draws, just Clues");
}

/// Delney's other half keeps big blockers off your small creatures.
#[test]
fn delney_walls_off_big_blockers() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::delney_streetwise_lookout());
    let lions = g.add_card_to_battlefield(0, catalog::savannah_lions());
    drain_stack(&mut g);
    assert!(
        g.computed_permanent(lions)
            .unwrap()
            .keywords()
            .contains(&Keyword::CantBeBlockedByPowerAtLeast(3)),
        "power-2 creatures dodge power-3 blockers"
    );
}

/// Lost in the Maze freezes the creatures it taps and hides your tapped ones.
#[test]
fn lost_in_the_maze_stuns_and_hides() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::savannah_lions());
    // CR 115.1b — "tap X target creatures": hexproof can't be one (bug fix:
    // was an untargeted pick).
    let bogle = g.add_card_to_battlefield(1, catalog::slippery_bogle());
    let maze = g.add_card_to_hand(0, catalog::lost_in_the_maze());
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: maze,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: Some(2),
    })
    .expect("cast Lost in the Maze");
    drain_stack(&mut g);
    assert!(g.battlefield_find(theirs).unwrap().tapped, "X=2 taps both creatures");
    assert!(g.battlefield_find(mine).unwrap().tapped);
    assert!(!g.battlefield_find(bogle).unwrap().tapped, "hexproof isn't a target");
    // "Put a stun counter on each of those creatures you don't control."
    let stun = crabomination::card::CounterType::Stun;
    assert_eq!(g.battlefield_find(theirs).unwrap().counter_count(stun), 1, "theirs is stunned");
    assert_eq!(g.battlefield_find(mine).unwrap().counter_count(stun), 0, "yours is not");
    assert!(
        g.computed_permanent(mine).unwrap().keywords().contains(&Keyword::Hexproof),
        "your tapped creature has hexproof"
    );
}

/// Relive the Past brings an artifact back as a 5/5 Elemental.
#[test]
fn relive_the_past_reanimates_as_an_elemental() {
    let mut g = two_player_game();
    let ring = g.add_card_to_graveyard(0, catalog::sol_ring());
    let spell = g.add_card_to_hand(0, catalog::relive_the_past());
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(ring)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Relive the Past");
    drain_stack(&mut g);
    let cp = g.computed_permanent(ring).expect("back on the battlefield");
    assert_eq!((cp.power, cp.toughness), (5, 5));
    assert!(
        cp.card_types().contains(&crabomination::card::CardType::Artifact),
        "still an artifact"
    );
}

/// Teysa turns a spent Clue into a Spirit, but only once a turn.
#[test]
fn teysa_mints_one_spirit_per_turn() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::teysa_opulent_oligarch());
    drain_stack(&mut g);
    for _ in 0..2 {
        let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
        g.resolve_effect(
            &crabomination::effect::Effect::CreateToken {
                who: crabomination::effect::PlayerRef::You,
                count: crabomination::card::Value::ONE,
                definition: std::sync::Arc::new(crabomination::game::effects::clue_token()),
            },
            &ctx,
        )
        .expect("mint a Clue");
        let clue = g
            .battlefield
            .iter()
            .find(|c| c.definition.name == "Clue")
            .map(|c| c.id)
            .expect("a Clue");
        let mut evs = vec![];
        g.sacrifice_one(clue, 0, &mut evs);
        g.dispatch_triggers_for_events(&evs);
        drain_stack(&mut g);
    }
    let spirits = g.battlefield.iter().filter(|c| c.definition.name == "Spirit").count();
    assert_eq!(spirits, 1, "the Clue trigger is once each turn");
}

/// The Pride of Hull Clade gets cheaper behind a wall of toughness.
#[test]
fn the_pride_of_hull_clade_discounts_by_toughness() {
    let mut g = two_player_game();
    let def = catalog::the_pride_of_hull_clade();
    assert_eq!(def.cost.cmc(), 11);
    g.add_card_to_battlefield(0, catalog::grizzly_bears()); // toughness 2
    drain_stack(&mut g);
    let id = g.add_card_to_hand(0, catalog::the_pride_of_hull_clade());
    let card = g.players[0].hand.iter().find(|c| c.id == id).unwrap().clone();
    assert_eq!(
        crabomination::game::actions::cost_reduction_for_spell(&g, 0, &card, None),
        2,
        "two toughness on board shaves the cost by 2"
    );
}

/// Soul Search strips a cheap card and leaves a Spirit; a pricier one doesn't.
#[test]
fn soul_search_leaves_a_spirit_only_for_cheap_cards() {
    let mut g = two_player_game();
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears()); // MV 2
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Discard(vec![bears])]));
    cast_at_player(&mut g, catalog::soul_search());
    assert!(g.exile.iter().any(|c| c.id == bears), "the card is exiled");
    assert!(
        !g.battlefield.iter().any(|c| c.definition.name == "Spirit"),
        "MV 2 is too expensive for the Spirit rider"
    );

    let lions = g.add_card_to_hand(1, catalog::savannah_lions()); // MV 1
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Discard(vec![lions])]));
    cast_at_player(&mut g, catalog::soul_search());
    assert!(
        g.battlefield.iter().any(|c| c.definition.name == "Spirit"),
        "MV 1 mints the Spirit"
    );
}

/// Cast `def` from hand with free mana, aimed at the opponent.
fn cast_at_player(g: &mut GameState, def: crabomination::card::CardDefinition) {
    let id = g.add_card_to_hand(0, def);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(8);
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 2);
    }
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(g);
}

/// Tolsimir brings Voja along.
#[test]
fn tolsimir_brings_voja() {
    let mut g = two_player_game();
    g.move_card_to_battlefield_for_test(0, catalog::tolsimir_midnights_light());
    drain_stack(&mut g);
    let voja = g
        .battlefield
        .iter()
        .find(|c| c.definition.name == "Voja Fenstalker")
        .expect("Voja");
    assert_eq!((voja.definition.power, voja.definition.toughness), (5, 5));
    assert!(voja.definition.keywords.contains(&Keyword::Trample));
}

/// CR 509.1c — a Wolf attacking beside Tolsimir draws a forced block from an
/// opponent's creature (the trigger once was missing); without Tolsimir in
/// the attack it doesn't.
#[test]
fn tolsimir_forces_a_block_on_an_attacking_wolf() {
    use crabomination::game::types::{Attack, AttackTarget};
    for with_tolsimir in [true, false] {
        let mut g = two_player_game();
        let tol = g.move_card_to_battlefield_for_test(0, catalog::tolsimir_midnights_light());
        drain_stack(&mut g);
        let voja = g.battlefield.iter().find(|c| c.definition.name == "Voja Fenstalker").unwrap().id;
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.clear_sickness(tol);
        g.clear_sickness(voja);
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let mut attackers = vec![Attack { attacker: voja, target: AttackTarget::Player(1) }];
        if with_tolsimir {
            attackers.push(Attack { attacker: tol, target: AttackTarget::Player(1) });
        }
        g.perform_action(GameAction::DeclareAttackers(attackers)).expect("attack");
        drain_stack(&mut g);
        let forced = g.battlefield_find(bear).unwrap().must_block;
        assert_eq!(forced, with_tolsimir.then_some(voja));
    }
}

/// Officious Interrogation investigates once per creature the target controls.
#[test]
fn officious_interrogation_scales_with_their_board() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::savannah_lions());
    cast_at_player(&mut g, catalog::officious_interrogation());
    assert_eq!(
        g.battlefield.iter().filter(|c| c.definition.name == "Clue").count(),
        2,
        "one Clue per creature"
    );
}

/// "Choose any number of target players" with strive (CR 601.2f): two targets
/// cost {W}{U}{W}{U} and investigate for both boards.
#[test]
fn officious_interrogation_takes_several_players_for_more() {
    let mut g = crabomination::game::multi_player_game(3);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(2, catalog::savannah_lions());
    g.add_card_to_battlefield(2, catalog::savannah_lions());
    let id = g.add_card_to_hand(0, catalog::officious_interrogation());
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let cast = |g: &mut GameState| {
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Player(1)),
            additional_targets: vec![Target::Player(2)],
            mode: None,
            x_value: None,
        })
    };
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    assert!(cast(&mut g).is_err(), "the second target costs {{W}}{{U}} more");
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add(Color::Blue, 2);
    cast(&mut g).expect("cast for two");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Clue").count(), 3);
}

/// Vannifar's colorless mode grows only colorless creatures.
#[test]
fn vannifar_pumps_only_colorless_creatures() {
    let mut g = two_player_game();
    g.move_card_to_battlefield_for_test(0, catalog::vannifar_evolved_enigma());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ring = g.add_card_to_battlefield(0, catalog::ornithopter());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)]));
    while g.step != TurnStep::BeginCombat {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(ring).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(g.battlefield_find(bears).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}

/// Tomik gets cheaper per planeswalker you control.
#[test]
fn tomik_has_affinity_for_planeswalkers() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::liliana_of_the_veil());
    drain_stack(&mut g);
    let id = g.add_card_to_hand(0, catalog::tomik_wielder_of_law());
    let card = g.players[0].hand.iter().find(|c| c.id == id).unwrap().clone();
    assert_eq!(
        crabomination::game::actions::cost_reduction_for_spell(&g, 0, &card, None),
        1,
        "one planeswalker shaves one generic"
    );
}

/// CR 603.4 — an opponent's attack with two or more creatures at you costs
/// them 3 life and draws you a card; one attacker doesn't. (The trigger
/// used to be scoped to a listener the attack dispatch never consulted.)
#[test]
fn tomik_punishes_an_opponent_attacking_with_two() {
    use crabomination::game::types::{Attack, AttackTarget, GameAction};
    let setup = |attackers: usize| {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::tomik_wielder_of_law());
        g.add_card_to_library(0, catalog::forest());
        let ids: Vec<_> = (0..attackers)
            .map(|_| {
                let id = g.add_card_to_battlefield(1, catalog::grizzly_bears());
                g.clear_sickness(id);
                id
            })
            .collect();
        g.active_player_idx = 1;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareAttackers(
            ids.into_iter().map(|attacker| Attack { attacker, target: AttackTarget::Player(0) }).collect(),
        ))
        .expect("attack");
        drain_stack(&mut g);
        (g.players[1].life, g.players[0].hand.len())
    };
    assert_eq!(setup(2), (17, 1), "two attackers: lose 3, draw 1");
    assert_eq!(setup(1), (20, 0), "one attacker: nothing");
}

/// Public Thoroughfare comes down tapped and demands a tap to stay.
#[test]
fn public_thoroughfare_enters_tapped_and_taxes_you() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::forest());
    let road = g.move_card_to_battlefield_for_test(0, catalog::public_thoroughfare());
    drain_stack(&mut g);
    assert!(g.battlefield_find(road).is_some(), "the Forest paid the toll");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Forest" && c.tapped));
}

/// Manifest `def` face down for seat 0 and hand back its id.
fn manifest_for(g: &mut GameState, def: crabomination::card::CardDefinition) -> CardId {
    let id = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(id, def, 0));
    let ctx = crabomination::game::effects::EffectContext::for_ability(id, 0, None);
    let mut evs = vec![];
    g.manifest_card(id, 0, &ctx, &mut evs);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    id
}

/// Fugitive Codebreaker's disguise cost drops per instant/sorcery in your
/// graveyard, and unmasking it refills your hand.
#[test]
fn fugitive_codebreaker_discounts_its_own_unmasking() {
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::lightning_bolt());
    }
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::forest());
    }
    let stale = g.add_card_to_hand(0, catalog::grizzly_bears());
    let id = manifest_for(&mut g, catalog::fugitive_codebreaker());
    // {5}{R} less {3} = {2}{R}.
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::TurnFaceUp { card_id: id }).expect("unmask");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == stale), "the old hand is gone");
    assert_eq!(g.players[0].hand.len(), 3, "and replaced with three fresh cards");
}

/// Unyielding Gatekeeper's unmasking exiles someone else's permanent and pays
/// them a Detective; your own comes back tapped instead.
#[test]
fn unyielding_gatekeeper_blinks_yours_and_pays_for_theirs() {
    let mut g = two_player_game();
    let gate = g.add_card_to_battlefield(0, catalog::unyielding_gatekeeper());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mine = g.add_card_to_battlefield(0, catalog::savannah_lions());
    let run = |g: &mut GameState, victim| {
        let mut ctx = crabomination::game::effects::EffectContext::for_ability(gate, 0, None);
        ctx.targets = vec![Target::Permanent(victim)];
        g.resolve_effect(
            &catalog::unyielding_gatekeeper().triggered_abilities[0].effect,
            &ctx,
        )
        .expect("unmasking trigger");
    };

    run(&mut g, theirs);
    assert!(g.battlefield_find(theirs).is_none(), "their creature is exiled");
    assert_eq!(
        g.battlefield
            .iter()
            .filter(|c| c.definition.name == "Detective" && c.controller == 1)
            .count(),
        1,
        "and they get a Detective for it"
    );

    run(&mut g, mine);
    assert!(g.battlefield_find(mine).unwrap().tapped, "your own blinks back tapped");
}

/// Krenko's Buzzcrusher blows up a nonbasic land and **that land's controller**
/// fetches the basic.
///
/// ⚠ The rider was `Search { who: EachPlayer }`, whose arm resolves `who`
/// singularly — so seat 0 fetched a basic whether or not a land of theirs had
/// been destroyed, and a seat-1 Buzzcrusher ramped its own victim's opponent.
/// The rider is per land that died (the per-player destroy: the test below).
#[test]
fn krenkos_buzzcrusher_ramps_the_destroyed_lands_controller() {
    let mut g = two_player_game();
    let nonbasic = g.add_card_to_battlefield(1, catalog::valakut_the_molten_pinnacle());
    let theirs = g.add_card_to_library(1, catalog::mountain());
    let mine = g.add_card_to_library(0, catalog::mountain());
    let id = g.add_card_to_hand(0, catalog::krenkos_buzzcrusher());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(2);
    // The destroy is a resolution-time pick (CR 115.10a), then the fetch.
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Cards(vec![nonbasic]),
        DecisionAnswer::Search(Some(theirs)),
    ]));
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(nonbasic).is_none(), "the nonbasic died");
    let b = g.battlefield_find(theirs).expect("its controller fetched a basic");
    assert_eq!((b.controller, b.tapped), (1, true), "their basic, tapped");
    assert!(g.battlefield_find(mine).is_none(), "the caster fetched nothing");
}

/// CR 601.2c — "for each player, destroy up to one nonbasic land that player
/// controls": in a pod each opponent loses one and fetches its own basic; the
/// caster's own nonbasic is spared by the pick.
#[test]
fn krenkos_buzzcrusher_hits_one_nonbasic_per_player() {
    let mut g = multi_player_game(3);
    let own = g.add_card_to_battlefield(0, catalog::valakut_the_molten_pinnacle());
    let a = g.add_card_to_battlefield(1, catalog::valakut_the_molten_pinnacle());
    let b = g.add_card_to_battlefield(2, catalog::valakut_the_molten_pinnacle());
    for seat in 1..3 {
        g.add_card_to_library(seat, catalog::mountain());
    }
    let id = g.add_card_to_hand(0, catalog::krenkos_buzzcrusher());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(a).is_none() && g.battlefield_find(b).is_none(), "each opponent's nonbasic died");
    assert!(g.battlefield_find(own).is_some(), "own nonbasic spared");
    for seat in 1..3 {
        assert!(g.battlefield.iter().any(|c| c.controller == seat && c.definition.name == "Mountain" && c.tapped), "seat {seat} fetched");
    }
}
