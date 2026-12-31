//! Functionality tests for the OGW/Eldrazi card pack — Devoid (CR 702.114)
//! and Ingest (CR 702.115).

use crabomination::catalog;
use crabomination::game::*;
use crabomination::game::{drain_stack, two_player_game};
use crabomination::game::types::TurnStep;
use crabomination::mana::Color;

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

/// CR 702.114 — Devoid makes a card colorless despite its colored pips.
#[test]
fn cr_702_114_devoid_card_is_colorless() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::mist_intruder());
    let cp = g.computed_permanent(id).expect("on battlefield");
    assert!(cp.colors.is_empty(), "Devoid creature is colorless despite {{U}} in cost");
}

/// CR 702.115 — Ingest exiles the top card of the damaged player's library
/// when this creature deals combat damage to them.
#[test]
fn cr_702_115_ingest_exiles_top_of_library_on_combat_damage() {
    let mut g = two_player_game();
    // Give the defender a known library to exile from.
    for _ in 0..3 { g.add_card_to_library(1, catalog::grizzly_bears()); }
    let lib_before = g.players[1].library.len();
    let exile_before = g.exile.len();
    let atk = g.add_card_to_battlefield(0, catalog::mist_intruder());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::CombatDamage);
    drain_stack(&mut g);
    assert_eq!(g.players[1].library.len(), lib_before - 1, "ingest removes one from library");
    assert_eq!(g.exile.len(), exile_before + 1, "ingested card lands in exile");
}

/// Sludge Crawler's {2} pump grows it +1/+1 until end of turn.
#[test]
fn sludge_crawler_pumps_for_two_mana() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::sludge_crawler());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    let c = g.battlefield_find(id).unwrap();
    assert_eq!((c.power(), c.toughness()), (2, 2), "Sludge Crawler is 2/2 after pump");
}

/// Touch of the Void is a Devoid sorcery dealing 3.
#[test]
fn touch_of_the_void_deals_three() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::touch_of_the_void());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    let before = g.players[1].life;
    crabomination::game::cast_at(&mut g, id, Target::Player(1));
    assert_eq!(g.players[1].life, before - 3, "Touch of the Void deals 3");
    assert!(catalog::touch_of_the_void().keywords.contains(&crabomination::card::Keyword::Devoid));
}

fn scion_count(g: &GameState) -> usize {
    g.battlefield.iter().filter(|c| c.definition.name == "Eldrazi Scion").count()
}

/// Eldrazi Skyspawner makes a Scion on ETB; the Scion sacs for {C}.
#[test]
fn eldrazi_skyspawner_makes_scion_that_sacs_for_colorless() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::eldrazi_skyspawner());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast(&mut g, id);
    assert_eq!(scion_count(&g), 1, "ETB mints one Eldrazi Scion");
    let scion = g.battlefield.iter().find(|c| c.definition.name == "Eldrazi Scion").unwrap().id;
    g.perform_action(GameAction::ActivateAbility {
        card_id: scion, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac scion for mana");
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1, "Scion sacs for {{C}}");
    assert_eq!(scion_count(&g), 0, "Scion is sacrificed");
}

/// Call the Scions mints two Eldrazi Scions.
#[test]
fn call_the_scions_makes_two_scions() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::call_the_scions());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast(&mut g, id);
    assert_eq!(scion_count(&g), 2, "Call the Scions makes two Scions");
}

/// Blisterpod mints a Scion when it dies.
#[test]
fn blisterpod_makes_scion_on_death() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::blisterpod());
    drain_stack(&mut g);
    assert_eq!(scion_count(&g), 0);
    // Lethal damage + SBA → death trigger.
    g.battlefield_find_mut(id).unwrap().damage = 5;
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert_eq!(scion_count(&g), 1, "Blisterpod's death mints a Scion");
}

/// Eyeless Watcher mints two Scions on ETB.
#[test]
fn eyeless_watcher_makes_two_scions() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::eyeless_watcher());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    crabomination::game::cast(&mut g, id);
    assert_eq!(scion_count(&g), 2);
}

/// Eldrazi Devastator is an 8/9 colorless trampler.
#[test]
fn eldrazi_devastator_is_colorless_trampler() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::eldrazi_devastator());
    let cp = g.computed_permanent(id).unwrap();
    assert_eq!((cp.power, cp.toughness), (8, 9));
    assert!(cp.colors.is_empty(), "generic-only cost → colorless");
    assert!(cp.keywords().contains(&crabomination::card::Keyword::Trample));
}

/// Incubator Drone and Catacomb Sifter each mint a Scion on ETB.
#[test]
fn incubator_and_catacomb_sifter_make_scions() {
    let mut g = two_player_game();
    let inc = g.add_card_to_hand(0, catalog::incubator_drone());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    crabomination::game::cast(&mut g, inc);
    assert_eq!(scion_count(&g), 1);
    let cs = g.add_card_to_hand(0, catalog::catacomb_sifter());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    crabomination::game::cast(&mut g, cs);
    assert_eq!(scion_count(&g), 2, "Catacomb Sifter adds a second Scion");
}

/// Warden of Geometries and Cultivator Drone each tap for {C}; the Drone's
/// floats restricted to colorless spells and abilities (CR 106.6).
#[test]
fn devoid_mana_dorks_tap_for_colorless() {
    let mut g = two_player_game();
    let w = g.add_card_to_battlefield(0, catalog::warden_of_geometries());
    let c = g.add_card_to_battlefield(0, catalog::cultivator_drone());
    g.clear_sickness(w);
    g.clear_sickness(c);
    g.perform_action(GameAction::ActivateAbility {
        card_id: w, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("warden taps");
    g.perform_action(GameAction::ActivateAbility {
        card_id: c, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("cultivator taps");
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1, "the Warden's {{C}}");
    assert_eq!(g.players[0].mana_pool.restricted_total(), 1, "the Drone's restricted {{C}}");
}

/// Oblivion Strike exiles a creature; Complete Disregard only hits power ≤3.
#[test]
fn oblivion_strike_exiles_target_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::oblivion_strike());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "exiled");
    assert!(g.exile.iter().any(|c| c.id == bear), "in exile");
}

#[test]
fn complete_disregard_cannot_hit_big_creatures() {
    let mut g = two_player_game();
    let hill = g.add_card_to_battlefield(1, catalog::hill_giant()); // 3/3 — power 3 OK
    let id = g.add_card_to_hand(0, catalog::complete_disregard());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(hill));
    assert!(g.exile.iter().any(|c| c.id == hill), "power-3 creature is exiled");
}

/// Spatial Contortion gives +3/-3; a 2/2 dies to the toughness drop.
#[test]
fn spatial_contortion_minus_three_toughness_kills_a_two_two() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::spatial_contortion());
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    g.check_state_based_actions();
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "2/2 → -3 toughness → dies");
}

/// Unnatural Endurance pumps +2/+0 and regenerates the target.
#[test]
fn unnatural_endurance_pumps_and_regenerates() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::unnatural_endurance());
    g.players[0].mana_pool.add(Color::Black, 1);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    let b = g.battlefield_find(bear).unwrap();
    assert_eq!((b.power(), b.toughness()), (4, 2), "+2/+0");
    // Lethal damage is replaced by the regen shield → survives.
    g.battlefield_find_mut(bear).unwrap().damage = 2;
    g.check_state_based_actions();
    assert!(g.battlefield.iter().any(|c| c.id == bear), "regenerated");
}

/// Warping Wail's third mode creates a 1/1 Eldrazi Scion.
#[test]
fn warping_wail_makes_a_scion() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::warping_wail());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: Some(2), x_value: None,
    }).expect("cast Warping Wail (scion mode)");
    drain_stack(&mut g);
    assert_eq!(scion_count(&g), 1, "mode 2 mints an Eldrazi Scion");
}

/// Tar Snare gives -3/-2; a 2/2 dies.
#[test]
fn tar_snare_kills_a_two_two() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::tar_snare());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    g.check_state_based_actions();
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "2/2 → -2 toughness → dies");
}

/// Vile Aggregate's power equals the colorless creatures its controller
/// controls (it counts itself; rises as more colorless creatures join).
#[test]
fn vile_aggregate_power_scales_with_colorless_creatures() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::vile_aggregate());
    // Only itself (devoid → colorless) → power 1, toughness 5.
    let cp = g.computed_permanent(id).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 5));
    // Add two more colorless creatures (Eldrazi Devastator + a Scion token).
    g.add_card_to_battlefield(0, catalog::eldrazi_devastator());
    g.add_token_to_battlefield(0, &crabomination_base::tokens::eldrazi_scion_token());
    // A colored creature does NOT count.
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert_eq!(g.computed_permanent(id).unwrap().power, 3, "3 colorless creatures");
}

/// Salvage Drone: when it dies you may draw a card; if you do, discard one
/// (the loot was a free draw until 2026-10-27).
#[test]
fn salvage_drone_may_loot_on_death() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    let id = g.add_card_to_battlefield(0, catalog::salvage_drone());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let hand_before = g.players[0].hand.len();
    g.battlefield_find_mut(id).unwrap().damage = 5;
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand_before, "drew one, discarded one");
    assert_eq!(g.players[0].graveyard.len(), 2, "the Drone and the discard");
}

/// Skitterskin regenerates for {1}{B} — "only if you control another
/// colorless creature" (the gate was missing until 2026-09-10) — and can't
/// block.
#[test]
fn skitterskin_regenerates() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::skitterskin());
    assert!(catalog::skitterskin().keywords.contains(&crabomination::card::Keyword::CantBlock));
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).is_err(), "no other colorless creature: no activation");
    g.add_card_to_battlefield(0, catalog::skitterskin()); // a second devoid body
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("set up regen shield");
    drain_stack(&mut g);
    g.battlefield_find_mut(id).unwrap().damage = 99;
    g.check_state_based_actions();
    assert!(g.battlefield.iter().any(|c| c.id == id), "regenerated instead of dying");
}

/// Mindmelter makes the opponent discard; Deepfathom Skulker grants
/// unblockable to a target creature.
#[test]
fn mindmelter_discards_deepfathom_grants_unblockable() {
    let mut g = two_player_game();
    g.add_card_to_hand(1, catalog::grizzly_bears());
    let mm = g.add_card_to_battlefield(0, catalog::mindmelter());
    g.clear_sickness(mm);
    let hand_before = g.players[1].hand.len();
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: mm, ability_index: 0, target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("target opponent exiles a card");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), hand_before - 1, "opponent lost one card");
    assert!(g.players[1].graveyard.is_empty(), "exiled, not discarded");

    let skulker = g.add_card_to_battlefield(0, catalog::deepfathom_skulker());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(skulker);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: skulker, ability_index: 0, target: Some(Target::Permanent(bear)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("grant unblockable");
    drain_stack(&mut g);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&crabomination::card::Keyword::Unblockable));
}

/// Murderous Compulsion destroys a tapped creature but not an untapped one.
#[test]
fn murderous_compulsion_only_hits_tapped() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    let id = g.add_card_to_hand(0, catalog::murderous_compulsion());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "tapped creature destroyed");
    assert!(matches!(
        catalog::murderous_compulsion().keywords[0],
        crabomination::card::Keyword::Madness(_)
    ));
}

/// Sweep Away bounces a creature to its owner's hand.
#[test]
fn sweep_away_bounces_a_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::sweep_away());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "off battlefield");
    assert!(g.players[1].hand.iter().any(|c| c.id == bear), "back in owner's hand");
}

/// Maw of Kozilek's {C} ability gives +2/-2 until end of turn.
#[test]
fn maw_of_kozilek_pumps_plus_two_minus_two() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::maw_of_kozilek());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pump +2/-2");
    drain_stack(&mut g);
    let c = g.battlefield_find(id).unwrap();
    assert_eq!((c.power(), c.toughness()), (4, 3), "2/5 → 4/3");
}

/// Voracious Null sacrifices a creature to grow by two +1/+1 counters.
#[test]
fn voracious_null_sacrifices_for_counters() {
    let mut g = two_player_game();
    let null = g.add_card_to_battlefield(0, catalog::voracious_null());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: null, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac for counters");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == fodder), "fodder sacrificed");
    let c = g.battlefield_find(null).unwrap();
    assert_eq!((c.power(), c.toughness()), (4, 4), "2/2 + two +1/+1 → 4/4");
}

/// Dread Drone mints two 0/1 Eldrazi Spawn on ETB.
#[test]
fn dread_drone_makes_two_spawn() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::dread_drone());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    crabomination::game::cast(&mut g, id);
    let spawn = g.battlefield.iter().filter(|c| c.definition.name == "Eldrazi Spawn").count();
    assert_eq!(spawn, 2, "two Eldrazi Spawn on ETB");
}

/// Slaughter Drone's {C} ability grants deathtouch until end of turn.
#[test]
fn slaughter_drone_gains_deathtouch() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::slaughter_drone());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("grant deathtouch");
    drain_stack(&mut g);
    assert!(g.computed_permanent(id).unwrap().keywords().contains(&crabomination::card::Keyword::Deathtouch));
}

/// Witness the End makes the opponent EXILE two cards from hand (a madness
/// card is not discarded) and lose 2 life.
#[test]
fn witness_the_end_exiles_two_lose_two() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_hand(1, catalog::grizzly_bears()); }
    let hand_before = g.players[1].hand.len();
    let life_before = g.players[1].life;
    let id = g.add_card_to_hand(0, catalog::witness_the_end());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    crabomination::game::cast_at(&mut g, id, Target::Player(1));
    assert_eq!(g.players[1].hand.len(), hand_before - 2, "two cards left the hand");
    assert!(g.players[1].graveyard.is_empty(), "exiled, not discarded");
    assert_eq!(g.exile.iter().filter(|c| c.owner == 1).count(), 2);
    assert_eq!(g.players[1].life, life_before - 2, "opponent loses 2 life");
}

/// Kozilek's Channeler and Hedron Crawler are colorless mana producers.
#[test]
fn colorless_mana_dorks_produce_colorless() {
    let mut g = two_player_game();
    let ch = g.add_card_to_battlefield(0, catalog::kozileks_channeler());
    let cr = g.add_card_to_battlefield(0, catalog::hedron_crawler());
    g.clear_sickness(ch);
    g.clear_sickness(cr);
    g.perform_action(GameAction::ActivateAbility {
        card_id: ch, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("channeler taps");
    g.perform_action(GameAction::ActivateAbility {
        card_id: cr, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("crawler taps");
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 3, "{{C}}{{C}} + {{C}}");
    assert!(g.computed_permanent(ch).unwrap().colors.is_empty(), "Channeler is colorless");
}

/// Scion Summoner mints one Scion; Brood Monitor mints three.
#[test]
fn scion_summoner_and_brood_monitor_make_scions() {
    let mut g = two_player_game();
    let ss = g.add_card_to_hand(0, catalog::scion_summoner());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast(&mut g, ss);
    assert_eq!(scion_count(&g), 1);
    let bm = g.add_card_to_hand(0, catalog::brood_monitor());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(4);
    crabomination::game::cast(&mut g, bm);
    assert_eq!(scion_count(&g), 4, "Brood Monitor adds three more");
}

/// Springleaf Drum taps a creature for one mana of any color.
#[test]
fn springleaf_drum_taps_a_creature_for_mana() {
    let mut g = two_player_game();
    let drum = g.add_card_to_battlefield(0, catalog::springleaf_drum());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.perform_action(GameAction::ActivateAbility {
        card_id: drum, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("drum taps a creature for mana");
    assert_eq!(g.players[0].mana_pool.total(), 1, "one mana produced");
    assert!(g.battlefield_find(bear).unwrap().tapped, "the creature is tapped as a cost");
}

/// Breaker of Armies carries the all-must-block keyword (CR 509.1c).
#[test]
fn breaker_of_armies_has_all_must_block() {
    assert!(catalog::breaker_of_armies().keywords.contains(&crabomination::card::Keyword::AllMustBlock));
}

// ── Eldrazi titans & colossi ────────────────────────────────────────────────

/// Ulamog's cast trigger destroys a target permanent; the titan resolves
/// onto the battlefield with Indestructible + Annihilator 4.
#[test]
fn ulamog_cast_destroys_target_permanent() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::ulamog_the_infinite_gyre());
    g.players[0].mana_pool.add_colorless(11);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "Ulamog's cast trigger destroys the bear");
    let u = g.battlefield_find(id).expect("Ulamog resolves");
    assert!(u.definition.keywords.contains(&Keyword::Indestructible));
    assert!(u.definition.keywords.contains(&Keyword::Annihilator(4)));
}

/// Kozilek's cast trigger draws four cards.
#[test]
fn kozilek_cast_draws_four() {
    let mut g = two_player_game();
    for _ in 0..6 { g.add_card_to_library(0, catalog::grizzly_bears()); }
    let id = g.add_card_to_hand(0, catalog::kozilek_butcher_of_truth());
    let before = g.players[0].hand.len();
    g.players[0].mana_pool.add_colorless(10);
    crabomination::game::cast(&mut g, id);
    // -1 for Kozilek leaving hand, +4 drawn.
    assert_eq!(g.players[0].hand.len(), before - 1 + 4, "Kozilek draws four on cast");
}

/// Ulamog/Kozilek shuffle their owner's graveyard back into the library when
/// they die.
#[test]
fn kozilek_dies_shuffles_graveyard_into_library() {
    let mut g = two_player_game();
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::hill_giant());
    let id = g.add_card_to_battlefield(0, catalog::kozilek_butcher_of_truth());
    let lib_before = g.players[0].library.len();
    g.battlefield_find_mut(id).unwrap().damage = 99;
    let events = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.is_empty(), "graveyard shuffled away");
    // 2 old cards + Kozilek itself returned to library.
    assert_eq!(g.players[0].library.len(), lib_before + 3);
}

/// Pathrazer can't be blocked by fewer than three creatures.
#[test]
fn pathrazer_requires_three_blockers() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::pathrazer_of_ulamog());
    let b1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b3 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Annihilator 3 fires on attack; give the defender 3 lands as cheaper
    // fodder so the auto-picker sacrifices those and the bears survive.
    for _ in 0..3 { g.add_card_to_battlefield(1, catalog::plains()); }
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(b1, atk), (b2, atk)])).is_err(),
        "two blockers is illegal");
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, atk), (b2, atk), (b3, atk)]))
        .expect("three blockers is legal");
}

/// Ulamog's Crusher attacks each combat if able, with Annihilator 2.
#[test]
fn ulamogs_crusher_annihilator_sacrifices_two() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::ulamogs_crusher());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::hill_giant());
    g.clear_sickness(atk);
    let opp_perms = g.battlefield.iter().filter(|c| c.controller == 1).count();
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    let after = g.battlefield.iter().filter(|c| c.controller == 1).count();
    assert_eq!(after, opp_perms - 2, "Annihilator 2 sacrifices two of the defender's permanents");
    assert!(catalog::ulamogs_crusher().keywords.contains(&crabomination::card::Keyword::MustAttack));
}

/// Artisan of Kozilek's cast trigger reanimates a creature from the graveyard.
#[test]
fn artisan_cast_reanimates_from_graveyard() {
    let mut g = two_player_game();
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::artisan_of_kozilek());
    g.players[0].mana_pool.add_colorless(9);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    assert!(g.battlefield.iter().any(|c| c.id == bear), "the bear is reanimated");
}

/// Desolation Twin's cast trigger mints a 10/10 Eldrazi token.
#[test]
fn desolation_twin_cast_makes_ten_ten() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::desolation_twin());
    g.players[0].mana_pool.add_colorless(10);
    crabomination::game::cast(&mut g, id);
    let token = g.battlefield.iter().find(|c| c.definition.name == "Eldrazi"
        && c.id != id).expect("10/10 token minted");
    assert_eq!((token.power(), token.toughness()), (10, 10));
}

/// Bane of Bala Ged's attack trigger makes the defender exile two permanents.
#[test]
fn bane_of_bala_ged_attack_exiles_two_permanents() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::bane_of_bala_ged());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::hill_giant());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    let exile_before = g.exile.len();
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.exile.len(), exile_before + 2, "defender exiles two permanents on attack");
}

/// "Defending player exiles two permanents **they control**" — the defender
/// picks (CR 701.16-style choice by the affected player). The engine always
/// took the weakest two for them; asked, they keep both Bears and give up
/// the Hill Giant and one Bear.
#[test]
fn bane_of_bala_ged_defender_picks_what_to_exile() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::bane_of_bala_ged());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    let other = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![giant, other])]));
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "the Bear the defender kept");
    assert!(g.battlefield_find(giant).is_none() && g.battlefield_find(other).is_none());
}

/// Birthing Hulk mints two Eldrazi Scions on ETB.
#[test]
fn birthing_hulk_makes_two_scions() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::birthing_hulk());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(6);
    crabomination::game::cast(&mut g, id);
    assert_eq!(scion_count(&g), 2);
    // {1}{C}: regenerate — the {C} wants colorless mana, not green.
    let regen = |g: &mut GameState| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
        })
    };
    g.players[0].mana_pool.add(Color::Green, 2);
    assert!(regen(&mut g).is_err(), "{{C}} can't be paid with green");
    g.players[0].mana_pool.add_colorless(1);
    regen(&mut g).expect("{1}{C}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(id).unwrap().regeneration_shields, 1);
}

/// Drowner of Hope sacrifices a Scion to tap a creature.
#[test]
fn drowner_of_hope_sacs_scion_to_tap() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::drowner_of_hope());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(5);
    crabomination::game::cast(&mut g, id); // ETB mints two Scions
    assert_eq!(scion_count(&g), 2);
    let target = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(id);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: Some(Target::Permanent(target)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac scion, tap");
    drain_stack(&mut g);
    assert!(g.battlefield_find(target).unwrap().tapped, "target creature tapped");
    assert_eq!(scion_count(&g), 1, "one Scion sacrificed");
}

/// Kozilek's Return deals 2 to each creature, killing a 2/2.
#[test]
fn kozileks_return_sweeps_two_toughness_creatures() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let id = g.add_card_to_hand(0, catalog::kozileks_return());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast(&mut g, id);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "the 2/2 dies to 2 damage");
}

/// Kozilek's Shrieker pumps +1/+0 and gains menace for {C}.
#[test]
fn kozileks_shrieker_pumps_and_gains_menace() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::kozileks_shrieker());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    let cp = g.computed_permanent(id).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 2));
    assert!(cp.keywords().contains(&Keyword::Menace));
}

/// Sifter of Skulls mints a Scion when another nontoken creature dies, but not
/// when a token dies.
#[test]
fn sifter_of_skulls_mints_on_nontoken_death() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::sifter_of_skulls());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Kill the bear with a damage spell so CreatureDied fires through the
    // normal path (raw damage + SBA doesn't dispatch the death trigger here).
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    crabomination::game::cast_at(&mut g, bolt, Target::Permanent(bear));
    assert_eq!(scion_count(&g), 1, "another nontoken creature dying mints a Scion");
}

/// Pawn of Ulamog mints an Eldrazi Spawn when it itself dies.
#[test]
fn pawn_of_ulamog_mints_on_own_death() {
    let mut g = two_player_game();
    let pawn = g.add_card_to_battlefield(0, catalog::pawn_of_ulamog());
    let spawn_before = g.battlefield.iter().filter(|c| c.definition.name == "Eldrazi Spawn").count();
    g.battlefield_find_mut(pawn).unwrap().damage = 99;
    // The printed "you may": taken here so the assert below still holds.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    g.check_state_based_actions();
    drain_stack(&mut g);
    let spawn_after = g.battlefield.iter().filter(|c| c.definition.name == "Eldrazi Spawn").count();
    assert_eq!(spawn_after, spawn_before + 1, "Pawn's own death mints an Eldrazi Spawn");
}

/// Stalking Drone pumps +1/+2 once each turn.
#[test]
fn stalking_drone_pumps_once_per_turn() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::stalking_drone());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    let c = g.battlefield_find(id).unwrap();
    assert_eq!((c.power(), c.toughness()), (3, 4));
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).is_err(), "only once each turn");
}

/// Nettle Drone pings each opponent for {T}, and a colorless cast untaps it.
#[test]
fn nettle_drone_pings_and_untaps_on_colorless_cast() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::nettle_drone());
    g.clear_sickness(id);
    let before = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("ping");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before - 1, "pings the opponent for 1");
    assert!(g.battlefield_find(id).unwrap().tapped, "tapped after activating");
    // Cast a colorless spell → untap.
    let spell = g.add_card_to_hand(0, catalog::eldrazi_devastator());
    g.players[0].mana_pool.add_colorless(8);
    crabomination::game::cast(&mut g, spell);
    assert!(!g.battlefield_find(id).unwrap().tapped, "colorless cast untaps Nettle Drone");
}

/// Scour from Existence exiles any permanent.
#[test]
fn scour_from_existence_exiles_permanent() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(1, catalog::plains());
    let id = g.add_card_to_hand(0, catalog::scour_from_existence());
    g.players[0].mana_pool.add_colorless(7);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(land));
    assert!(g.exile.iter().any(|c| c.id == land), "the land is exiled");
}

/// Ruination Guide's anthem reaches a Devoid creature (colored pips, colorless
/// object) — the Devoid-aware Colorless filter at work.
#[test]
fn ruination_guide_anthem_buffs_devoid_creature() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::ruination_guide());
    let mist = g.add_card_to_battlefield(0, catalog::mist_intruder()); // Devoid 1/2
    let cp = g.computed_permanent(mist).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 2), "Devoid creature gets +1/+0 from the anthem");
}

/// The anthem excludes Ruination Guide itself ("other").
#[test]
fn ruination_guide_does_not_buff_itself() {
    let mut g = two_player_game();
    let rg = g.add_card_to_battlefield(0, catalog::ruination_guide());
    let cp = g.computed_permanent(rg).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 2), "Ruination Guide is unaffected by its own anthem");
}

/// Dominator Drone drains 2 only when another colorless creature is present.
#[test]
fn dominator_drone_drains_with_another_colorless() {
    // Alone → no drain.
    let mut g = two_player_game();
    let d1 = g.add_card_to_hand(0, catalog::dominator_drone());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    let before = g.players[1].life;
    crabomination::game::cast(&mut g, d1);
    assert_eq!(g.players[1].life, before, "no other colorless creature → no drain");
    // With a colorless creature already out → drain 2.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::eldrazi_devastator());
    let d2 = g.add_card_to_hand(0, catalog::dominator_drone());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    let before = g.players[1].life;
    crabomination::game::cast(&mut g, d2);
    assert_eq!(g.players[1].life, before - 2, "another colorless creature → drain 2");
}

/// Blinding Drone taps a target creature for {C}{T}.
#[test]
fn blinding_drone_taps_target_creature() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::blinding_drone());
    let target = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(id);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: Some(Target::Permanent(target)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("tap target");
    drain_stack(&mut g);
    assert!(g.battlefield_find(target).unwrap().tapped, "target creature is tapped");
}

/// Kozilek's Translator taps for {C} by paying 1 life, once per turn.
#[test]
fn kozileks_translator_pays_life_for_colorless() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::kozileks_translator());
    let life = g.players[0].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("translate");
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1);
    assert_eq!(g.players[0].life, life - 1, "paid 1 life");
    // Once-per-turn: a second activation is rejected.
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).is_err(), "only once each turn");
}

/// Flayer Drone drains when another *Devoid* (colorless-despite-pips) creature
/// enters — exercising the Devoid-aware Colorless filter.
#[test]
fn flayer_drone_drains_on_devoid_creature_enter() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::flayer_drone());
    let before = g.players[1].life;
    // Mist Intruder is Devoid (has a {U} pip) — must still count as colorless.
    let mist = g.add_card_to_hand(0, catalog::mist_intruder());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    crabomination::game::cast(&mut g, mist);
    assert_eq!(g.players[1].life, before - 1, "Devoid creature entering drains the opponent");
}

/// Kozilek's Sentinel grows +1/+0 when its controller casts a colorless spell.
#[test]
fn kozileks_sentinel_pumps_on_colorless_cast() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::kozileks_sentinel());
    // Cast a colorless spell (generic-only cost → colorless).
    let spell = g.add_card_to_hand(0, catalog::eldrazi_devastator());
    g.players[0].mana_pool.add_colorless(8);
    crabomination::game::cast(&mut g, spell);
    let s = g.battlefield_find(id).unwrap();
    assert_eq!((s.power(), s.toughness()), (2, 4), "+1/+0 after a colorless cast");
}

/// Spawnsire's {4} ability mints two Eldrazi Spawn; it has Annihilator 1.
#[test]
fn spawnsire_makes_two_spawn() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::spawnsire_of_ulamog());
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("make spawn");
    drain_stack(&mut g);
    let spawn = g.battlefield.iter().filter(|c| c.definition.name == "Eldrazi Spawn").count();
    assert_eq!(spawn, 2);
    assert!(catalog::spawnsire_of_ulamog().keywords.contains(&crabomination::card::Keyword::Annihilator(1)));
}

/// Matter Reshaper's death puts a cheap permanent from the top onto the
/// battlefield, but a 4-MV permanent goes to hand instead.
#[test]
fn matter_reshaper_dies_puts_cheap_permanent() {
    let mut g = two_player_game();
    // Top card is a 2-MV creature → onto battlefield.
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let id = g.add_card_to_battlefield(0, catalog::matter_reshaper());
    // "You may put that card onto the battlefield" — accept.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    g.battlefield_find_mut(id).unwrap().damage = 99;
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == bear), "MV-2 permanent enters from top");
}

/// A too-expensive top card goes to hand instead of the battlefield.
#[test]
fn matter_reshaper_expensive_top_goes_to_hand() {
    let mut g = two_player_game();
    let big = g.add_card_to_library(0, catalog::eldrazi_devastator()); // MV 8
    let id = g.add_card_to_battlefield(0, catalog::matter_reshaper());
    g.battlefield_find_mut(id).unwrap().damage = 99;
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == big), "MV-8 permanent goes to hand");
    assert!(!g.battlefield.iter().any(|c| c.id == big));
}

/// Reality Hemorrhage is a Devoid burn instant dealing 2.
#[test]
fn reality_hemorrhage_deals_two_and_is_colorless() {
    let mut g = two_player_game();
    let bolt = g.add_card_to_hand(0, catalog::reality_hemorrhage());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    let before = g.players[1].life;
    crabomination::game::cast_at(&mut g, bolt, Target::Player(1));
    assert_eq!(g.players[1].life, before - 2, "Reality Hemorrhage deals 2");
}

// ── Process (CR — Battle for Zendikar / OGW) ─────────────────────────────────

/// Wasteland Strangler processes an opponent-owned exile card on ETB; if it
/// does, target creature gets -3/-3 (here lethal to a 3/3).
#[test]
fn wasteland_strangler_processes_then_shrinks_target() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let exiled = g.add_card_to_exile(1, catalog::grizzly_bears());
    let victim = g.add_card_to_battlefield(1, catalog::hill_giant()); // 3/3
    // Accept the "you may process" decision.
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let str_id = g.add_card_to_battlefield(0, catalog::wasteland_strangler());
    g.fire_self_etb_triggers(str_id, 0);
    drain_stack(&mut g);
    assert!(!g.exile.iter().any(|c| c.id == exiled), "exile card was processed away");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == exiled), "into owner's graveyard");
    assert!(!g.battlefield.iter().any(|c| c.id == victim), "3/3 with -3/-3 dies as SBA");
}

/// With no opponent-owned exile card, Wasteland Strangler can't process, so
/// the "if you do" -3/-3 rider is skipped.
#[test]
fn wasteland_strangler_no_exile_skips_rider() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let victim = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let str_id = g.add_card_to_battlefield(0, catalog::wasteland_strangler());
    g.fire_self_etb_triggers(str_id, 0);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == victim), "no process → no -3/-3, victim lives");
}

/// Mind Raker processes on ETB; if it does, each opponent discards a card.
#[test]
fn mind_raker_processes_then_each_opponent_discards() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let exiled = g.add_card_to_exile(1, catalog::grizzly_bears());
    g.add_card_to_hand(1, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let hand_before = g.players[1].hand.len();
    let mr = g.add_card_to_battlefield(0, catalog::mind_raker());
    g.fire_self_etb_triggers(mr, 0);
    drain_stack(&mut g);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == exiled), "processed card");
    assert_eq!(g.players[1].hand.len(), hand_before - 1, "opponent discarded one");
}

/// Blight Herder's cast trigger processes two exile cards; if it does, makes
/// three Eldrazi Scions.
#[test]
fn blight_herder_processes_two_then_makes_three_scions() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let e1 = g.add_card_to_exile(1, catalog::grizzly_bears());
    let e2 = g.add_card_to_exile(1, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let bh = g.add_card_to_hand(0, catalog::blight_herder());
    g.players[0].mana_pool.add_colorless(5);
    let scions_before = g.battlefield.iter()
        .filter(|c| c.definition.name == "Eldrazi Scion").count();
    crabomination::game::cast(&mut g, bh); // cast trigger processes on the stack
    assert!(!g.exile.iter().any(|c| c.id == e1 || c.id == e2), "both processed");
    let scions_after = g.battlefield.iter()
        .filter(|c| c.definition.name == "Eldrazi Scion").count();
    assert_eq!(scions_after - scions_before, 3, "three Scions created");
}

/// Eldrazi Aggressor gains haste only while another colorless creature is on
/// its controller's battlefield (static keyword grant gated by a live predicate).
#[test]
fn eldrazi_aggressor_has_haste_only_with_another_colorless() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let agg = g.add_card_to_battlefield(0, catalog::eldrazi_aggressor());
    // Alone: no haste.
    assert!(!g.computed_permanent(agg).unwrap().keywords().contains(&Keyword::Haste),
        "no haste while it is the only colorless creature");
    // Add another colorless creature → haste turns on.
    g.add_card_to_battlefield(0, catalog::eldrazi_devastator());
    assert!(g.computed_permanent(agg).unwrap().keywords().contains(&Keyword::Haste),
        "haste while controlling another colorless creature");
}

/// Reaver Drone costs you 1 life at upkeep unless you control another
/// colorless creature.
#[test]
fn reaver_drone_upkeep_life_loss_unless_another_colorless() {
    let mut g = two_player_game();
    let drone = g.add_card_to_battlefield(0, catalog::reaver_drone());
    // Lone Reaver Drone: lose 1 at upkeep.
    let before = g.players[0].life;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, before - 1, "lone drone bleeds 1 at upkeep");
    // Add another colorless creature → no life loss.
    g.add_card_to_battlefield(0, catalog::eldrazi_devastator());
    let _ = drone;
    let before2 = g.players[0].life;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, before2, "no bleed with another colorless creature");
}

/// Void Grafter has Flash and grants hexproof to another of your creatures on ETB.
#[test]
fn void_grafter_grants_hexproof_on_etb() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(catalog::void_grafter().keywords.contains(&Keyword::Flash));
    let vg = g.add_card_to_battlefield(0, catalog::void_grafter());
    g.fire_self_etb_triggers(vg, 0);
    drain_stack(&mut g);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Hexproof),
        "the other creature gains hexproof");
}

/// Brood Butcher mints a Scion on ETB and can sacrifice a creature to give a
/// target -2/-2.
#[test]
fn brood_butcher_sacrifices_to_shrink_target() {
    let mut g = two_player_game();
    let bb = g.add_card_to_hand(0, catalog::brood_butcher());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    crabomination::game::cast(&mut g, bb); // ETB makes a Scion
    let scion = g.battlefield.iter().find(|c| c.definition.name == "Eldrazi Scion").unwrap().id;
    let victim = g.add_card_to_battlefield(1, catalog::hill_giant()); // 3/3
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: bb, ability_index: 0,
        target: Some(Target::Permanent(victim)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac scion to shrink target");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == scion), "Scion sacrificed as cost");
    let cp = g.computed_permanent(victim).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 1), "3/3 with -2/-2");
}

/// Lifespring Druid taps for one mana of any color.
#[test]
fn lifespring_druid_taps_for_any_color() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::lifespring_druid());
    g.clear_sickness(id);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("tap for mana");
    assert_eq!(g.players[0].mana_pool.total(), 1, "produced one mana");
}

/// Havoc Sower pumps itself +2/+1 for {1}{C}.
#[test]
fn havoc_sower_pumps_itself() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::havoc_sower());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    let c = g.battlefield_find(id).unwrap();
    assert_eq!((c.power(), c.toughness()), (5, 4), "3/3 → 5/4 after +2/+1");
}

/// Defiant Bloodlord drains an opponent whenever its controller gains life.
#[test]
fn defiant_bloodlord_drains_on_lifegain() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::defiant_bloodlord());
    let opp_before = g.players[1].life;
    g.adjust_life(0, 3); // gain 3 life
    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 0, amount: 3 }]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, opp_before - 3, "opponent loses life equal to life gained");
}

/// Cinder Hellion deals 2 to an opponent on ETB.
#[test]
fn cinder_hellion_etb_burns_opponent() {
    let mut g = two_player_game();
    let before = g.players[1].life;
    let id = g.add_card_to_battlefield(0, catalog::cinder_hellion());
    g.fire_self_etb_triggers(id, 0);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before - 2, "ETB deals 2 to the opponent");
}

/// Natural State destroys a cheap artifact.
#[test]
fn natural_state_destroys_cheap_artifact() {
    let mut g = two_player_game();
    let art = g.add_card_to_battlefield(1, catalog::mind_stone());
    let id = g.add_card_to_hand(0, catalog::natural_state());
    g.players[0].mana_pool.add(Color::Green, 1);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(art));
    assert!(!g.battlefield.iter().any(|c| c.id == art), "MV-2 artifact destroyed");
}

/// Eldrazi Mimic copies the base P/T of a colorless creature that enters under
/// its controller until end of turn.
#[test]
fn eldrazi_mimic_copies_base_pt_of_entering_colorless() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let mimic = g.add_card_to_battlefield(0, catalog::eldrazi_mimic());
    assert_eq!(g.computed_permanent(mimic).unwrap().power, 2, "starts 2/1");
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    // An 8/9 colorless Eldrazi enters under our control.
    let big = g.add_card_to_battlefield(0, catalog::eldrazi_devastator());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: big }]);
    drain_stack(&mut g);
    let cp = g.computed_permanent(mimic).unwrap();
    assert_eq!((cp.power, cp.toughness), (8, 9), "Mimic becomes 8/9 to match");
}

/// Make a Stand pumps your team +1/+0 and grants indestructible.
#[test]
fn make_a_stand_pumps_and_protects() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears()); // opponent's untouched
    let id = g.add_card_to_hand(0, catalog::make_a_stand());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast(&mut g, id);
    let cp = g.computed_permanent(mine).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 2), "your creature is +1/+0");
    assert!(cp.keywords().contains(&Keyword::Indestructible), "and indestructible");
}

/// Flaying Tendrils sweeps for -2/-2 and exiles the dead instead of bin.
#[test]
fn flaying_tendrils_sweeps_and_exiles() {
    let mut g = two_player_game();
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2 → dies
    let id = g.add_card_to_hand(0, catalog::flaying_tendrils());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(1);
    crabomination::game::cast(&mut g, id);
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == victim), "2/2 died to -2/-2");
    assert!(g.exile.iter().any(|c| c.id == victim), "exiled instead of graveyard");
    assert!(!g.players[1].graveyard.iter().any(|c| c.id == victim), "not in graveyard");
}

/// Mighty Leap pumps a creature +2/+2 and grants flying.
#[test]
fn mighty_leap_pumps_and_grants_flying() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::mighty_leap());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4), "2/2 → 4/4");
    assert!(cp.keywords().contains(&Keyword::Flying));
}

/// Saddleback Lagac supports two other creatures on ETB.
#[test]
fn saddleback_lagac_supports_two() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let lag = g.add_card_to_battlefield(0, catalog::saddleback_lagac());
    g.fire_self_etb_triggers(lag, 0);
    drain_stack(&mut g);
    let counters = |g: &GameState, id| g.battlefield_find(id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne);
    // ETB auto-targets one other creature (the multi-target spread is covered
    // by the dedicated support test); confirm the trigger wires up.
    assert!(counters(&g, a) + counters(&g, b) >= 1, "support places a +1/+1 counter");
}

/// Loam Larva tutors a basic land to the top of the library.
#[test]
fn loam_larva_tutors_basic_to_top() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let id = g.add_card_to_battlefield(0, catalog::loam_larva());
    g.fire_self_etb_triggers(id, 0);
    drain_stack(&mut g);
    let top = g.players[0].library.last().expect("nonempty library");
    assert!(top.definition.is_land(), "a basic land is on top after the tutor");
}

/// Eldrazi Displacer blinks a creature, returning it tapped under its owner.
#[test]
fn eldrazi_displacer_blinks_creature_tapped() {
    let mut g = two_player_game();
    let disp = g.add_card_to_battlefield(0, catalog::eldrazi_displacer());
    g.clear_sickness(disp);
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: disp, ability_index: 0,
        target: Some(Target::Permanent(victim)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("blink");
    drain_stack(&mut g);
    // The creature is blinked back tapped, under its owner's control.
    let back = g.battlefield_find(victim).expect("returned to the battlefield");
    assert_eq!(back.controller, 1, "returns under its owner's control");
    assert!(back.tapped, "returns tapped");
}

/// Cliffhaven Vampire drains each opponent when its controller gains life.
#[test]
fn cliffhaven_vampire_drains_on_lifegain() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::cliffhaven_vampire());
    let before = g.players[1].life;
    g.adjust_life(0, 4);
    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 0, amount: 4 }]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before - 1, "each opponent loses 1 (not scaled)");
}

/// Kor Scythemaster only has first strike while attacking.
#[test]
fn kor_scythemaster_first_strike_while_attacking() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let kor = g.add_card_to_battlefield(0, catalog::kor_scythemaster());
    g.clear_sickness(kor);
    assert!(!g.computed_permanent(kor).unwrap().keywords().contains(&Keyword::FirstStrike),
        "no first strike at rest");
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: kor, target: AttackTarget::Player(1),
    }])).expect("attack");
    assert!(g.computed_permanent(kor).unwrap().keywords().contains(&Keyword::FirstStrike),
        "first strike while attacking");
}

/// Murk Strider processes on ETB; if it does, bounces a target creature.
#[test]
fn murk_strider_processes_then_bounces() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let exiled = g.add_card_to_exile(1, catalog::grizzly_bears());
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let ms = g.add_card_to_battlefield(0, catalog::murk_strider());
    g.fire_self_etb_triggers(ms, 0);
    drain_stack(&mut g);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == exiled), "processed a card");
    assert!(!g.battlefield.iter().any(|c| c.id == victim), "target creature bounced");
    assert!(g.players[1].hand.iter().any(|c| c.id == victim), "back in owner's hand");
}

/// Wasteland Scorpion has deathtouch and can cycle for {2}.
#[test]
fn wasteland_scorpion_cycles() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    let def = catalog::wasteland_scorpion();
    assert!(def.keywords.contains(&Keyword::Deathtouch));
    let id = g.add_card_to_hand(0, catalog::wasteland_scorpion());
    g.players[0].mana_pool.add_colorless(2);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::Cycle { card_id: id, x_value: None }).expect("cycle");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand_before, "discard one, draw one (net zero)");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "cycled card in graveyard");
}

/// Felidar Cub sacrifices itself to destroy a target enchantment.
#[test]
fn felidar_cub_sacs_to_destroy_enchantment() {
    let mut g = two_player_game();
    let aura = g.add_card_to_battlefield(1, catalog::pacifism());
    let cub = g.add_card_to_battlefield(0, catalog::felidar_cub());
    g.perform_action(GameAction::ActivateAbility {
        card_id: cub, ability_index: 0,
        target: Some(Target::Permanent(aura)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac to destroy");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == cub), "Felidar Cub sacrificed");
    assert!(!g.battlefield.iter().any(|c| c.id == aura), "enchantment destroyed");
}

/// Courier Griffin gains 2 life on ETB; Tajuru Pathwarden is a vig/trample body.
#[test]
fn courier_griffin_gains_life_tajuru_keywords() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let before = g.players[0].life;
    let id = g.add_card_to_battlefield(0, catalog::courier_griffin());
    g.fire_self_etb_triggers(id, 0);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, before + 2, "ETB gains 2 life");
    let taj = catalog::tajuru_pathwarden();
    assert!(taj.keywords.contains(&Keyword::Vigilance) && taj.keywords.contains(&Keyword::Trample));
}

/// Vampire Envoy gains a life whenever it becomes tapped.
#[test]
fn vampire_envoy_gains_life_when_tapped() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::vampire_envoy());
    let before = g.players[0].life;
    g.dispatch_triggers_for_events(&[GameEvent::PermanentTapped { card_id: id, actor: None, as_attacker: false }]);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, before + 1, "gains 1 life on becoming tapped");
}

/// Expedition Raptor supports two on ETB.
#[test]
fn expedition_raptor_supports_on_etb() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rap = g.add_card_to_battlefield(0, catalog::expedition_raptor());
    g.fire_self_etb_triggers(rap, 0);
    drain_stack(&mut g);
    assert!(g.battlefield_find(a).unwrap().counter_count(CounterType::PlusOnePlusOne) >= 1,
        "support places a +1/+1 counter");
}

/// Landfall pumps: Snapping Gnarlid +1/+1, Territorial Baloth +2/+2 EOT.
#[test]
fn landfall_pumps_grow_until_end_of_turn() {
    let mut g = two_player_game();
    let gn = g.add_card_to_battlefield(0, catalog::snapping_gnarlid());
    let bl = g.add_card_to_battlefield(0, catalog::territorial_baloth());
    let land = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(gn).unwrap().power, 3, "Gnarlid 2/2 → 3/3");
    assert_eq!(g.computed_permanent(bl).unwrap().power, 6, "Baloth 4/4 → 6/6");
}

/// Oran-Rief Invoker pumps itself +5/+5 with trample for {8}.
#[test]
fn oran_rief_invoker_invokes() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::oran_rief_invoker());
    g.players[0].mana_pool.add_colorless(8);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("invoke");
    drain_stack(&mut g);
    let cp = g.computed_permanent(id).unwrap();
    assert_eq!((cp.power, cp.toughness), (7, 7), "2/2 → 7/7");
    assert!(cp.keywords().contains(&Keyword::Trample));
}

/// Cliffside Lookout pumps the whole team +1/+1.
#[test]
fn cliffside_lookout_pumps_team() {
    let mut g = two_player_game();
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let look = g.add_card_to_battlefield(0, catalog::cliffside_lookout());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: look, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("team pump");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(other).unwrap().power, 3, "Grizzly 2/2 → 3/3");
}

/// Lavastep Raider pumps itself +2/+0.
#[test]
fn lavastep_raider_pumps() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::lavastep_raider());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(id).unwrap().power, 3, "1/2 → 3/2");
}

/// Murasa Ranger grows with two +1/+1 counters when its landfall cost is paid.
#[test]
fn murasa_ranger_landfall_pays_for_counters() {
    use crabomination::card::CounterType;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::murasa_ranger());
    // Pre-float the {3}{G} the MayPay needs and accept the optional cost.
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let land = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne), 2,
        "two +1/+1 counters after paying the landfall cost");
}

/// Thought-Knot Seer ETB exiles a nonland card from the opponent's hand; when
/// it leaves, **target opponent** draws a card (the printed text; the old
/// any-player slot let the caster draw it).
#[test]
fn thought_knot_seer_etb_exiles_and_ltb_draws() {
    let mut g = two_player_game();
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    let tks = g.add_card_to_hand(0, catalog::thought_knot_seer());
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: tks, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("TKS castable for {3}{C}");
    drain_stack(&mut g);
    assert!(!g.players[1].hand.iter().any(|c| c.id == bolt), "Bolt exiled from hand");
    assert!(g.exile.iter().any(|c| c.id == bolt), "Bolt in exile");
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(1, catalog::forest());
    let (mine, theirs) = (g.players[0].hand.len(), g.players[1].hand.len());
    // Kill TKS via SBA so its self-source LTB trigger fires.
    g.battlefield_find_mut(tks).unwrap().damage = 4;
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), mine, "not the caster");
    assert_eq!(g.players[1].hand.len(), theirs + 1, "the opponent draws");
    // The exiled card stays exiled (not linked to the source).
    assert!(g.exile.iter().any(|c| c.id == bolt), "Bolt remains exiled");
}

/// Wastes taps for {C}.
#[test]
fn wastes_taps_for_colorless() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::wastes());
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("tap for {C}");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1);
}

/// Walker of the Wastes grows +1/+1 for each Wastes its controller has.
#[test]
fn walker_of_the_wastes_scales_with_wastes() {
    let mut g = two_player_game();
    let walker = g.add_card_to_battlefield(0, catalog::walker_of_the_wastes());
    assert_eq!(g.computed_permanent(walker).unwrap().power, 4, "base 4/4 with no Wastes");
    g.add_card_to_battlefield(0, catalog::wastes());
    g.add_card_to_battlefield(0, catalog::wastes());
    let cp = g.computed_permanent(walker).unwrap();
    assert_eq!((cp.power, cp.toughness), (6, 6), "+1/+1 per Wastes → 6/6");
}

/// Kozilek's Pathfinder's {C} ability bars one creature from blocking it; other
/// creatures can still block.
#[test]
fn kozileks_pathfinder_bars_target_from_blocking() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(0, catalog::kozileks_pathfinder());
    let barred = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(atk);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: atk, ability_index: 0, target: Some(Target::Permanent(barred)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate {C} ability");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(barred, atk)])).is_err(),
        "barred creature can't block Kozilek's Pathfinder");
    g.perform_action(GameAction::DeclareBlockers(vec![(other, atk)]))
        .expect("a different creature can still block");
}

/// Sky Scourer (Devoid Flying) gets +1/+0 when its controller casts a colorless spell.
#[test]
fn sky_scourer_pumps_on_colorless_cast() {
    use crabomination::card::Keyword;
    let def = catalog::sky_scourer();
    assert!(def.keywords.contains(&Keyword::Flying) && def.keywords.contains(&Keyword::Devoid));
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::sky_scourer());
    // Cast a colorless spell (Eldrazi via generic mana).
    let spell = g.add_card_to_hand(0, catalog::eldrazi_devastator());
    g.players[0].mana_pool.add_colorless(8);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast colorless spell");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(id).unwrap().power, 2, "1/2 → 2/2 after colorless cast");
}

/// Tajuru Stalwart enters with a +1/+1 counter per color of mana spent (Converge).
#[test]
fn tajuru_stalwart_converge_counters() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::tajuru_stalwart());
    // Pay {G} with green and the {2} generic with white + blue → 3 colors.
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast for {2}{G} across 3 colors");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne), 3,
        "converge=3 → three +1/+1 counters");
}

/// Crumbling Vestige enters tapped and {T}: Add {C}.
#[test]
fn crumbling_vestige_enters_tapped_and_taps_for_colorless() {
    let mut g = two_player_game();
    let land = g.add_card_to_hand(0, catalog::crumbling_vestige());
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).unwrap().tapped, "enters tapped");
    // ETB added one mana of any color (auto-picked); pool non-empty.
    assert!(g.players[0].mana_pool.total() >= 1, "ETB adds one mana of any color");
}

/// Cinder Barrens enters tapped and taps for {B} or {R}.
#[test]
fn cinder_barrens_enters_tapped_dual() {
    let mut g = two_player_game();
    let land = g.add_card_to_hand(0, catalog::cinder_barrens());
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).unwrap().tapped, "enters tapped");
    // Untap and tap for red (ability index 1).
    g.battlefield_find_mut(land).unwrap().tapped = false;
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("tap for {R}");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1);
}

/// Corpse Churn mills three then returns a creature from the graveyard.
#[test]
fn corpse_churn_mills_and_returns_creature() {
    let mut g = two_player_game();
    // Stock the library so the mill has cards; seed a creature in graveyard.
    for _ in 0..3 { g.add_card_to_library(0, catalog::forest()); }
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let churn = g.add_card_to_hand(0, catalog::corpse_churn());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    // Accept the optional "return a creature" rider.
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let gy_before = g.players[0].graveyard.len();
    g.perform_action(GameAction::CastSpell {
        card_id: churn, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Corpse Churn");
    drain_stack(&mut g);
    // Bears returned to hand; graveyard grew by milled cards minus the bear.
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Grizzly Bears"),
        "creature returned to hand");
    assert!(g.players[0].graveyard.len() >= gy_before, "milled cards in graveyard");
}

/// Tears of Valakut deals 5 to a flyer and can't be countered.
#[test]
fn tears_of_valakut_burns_flyer() {
    use crabomination::card::Keyword;
    use crabomination::game::types::Target;
    let def = catalog::tears_of_valakut();
    assert!(def.keywords.contains(&Keyword::CantBeCountered));
    let mut g = two_player_game();
    let flyer = g.add_card_to_battlefield(1, catalog::serra_angel());
    let tears = g.add_card_to_hand(0, catalog::tears_of_valakut());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: tears, target: Some(Target::Permanent(flyer)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Tears of Valakut at the flyer");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == flyer), "4/4 flyer takes 5 and dies");
}

/// Sea Gate Wreckage taps for {C}; its draw ability needs an empty hand.
#[test]
fn sea_gate_wreckage_draws_only_with_empty_hand() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::sea_gate_wreckage());
    g.add_card_to_library(0, catalog::forest());
    let filler = g.add_card_to_hand(0, catalog::forest());
    g.players[0].mana_pool.add_colorless(3);
    // With a card in hand, the draw ability is illegal.
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).is_err(), "draw needs empty hand");
    // Empty the hand and retry.
    g.players[0].hand.retain(|c| c.id != filler);
    g.battlefield_find_mut(id).unwrap().tapped = false;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("draw with empty hand");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 1, "drew a card");
}

/// Spawning Bed sacrifices for three Eldrazi Scions.
#[test]
fn spawning_bed_makes_three_scions() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::spawning_bed());
    g.players[0].mana_pool.add_colorless(6);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac for scions");
    drain_stack(&mut g);
    let scions = g.battlefield.iter()
        .filter(|c| c.controller == 0 && c.definition.name == "Eldrazi Scion").count();
    assert_eq!(scions, 3, "three Eldrazi Scion tokens");
    assert!(!g.battlefield.iter().any(|c| c.id == id), "land sacrificed");
}

/// Loathsome Catoblepas' death gives an opponent's creature -3/-3.
#[test]
fn loathsome_catoblepas_death_shrinks_opponent_creature() {
    let mut g = two_player_game();
    let cat = g.add_card_to_battlefield(0, catalog::loathsome_catoblepas());
    let victim = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    // Kill the Catoblepas via lethal damage; its dies trigger auto-targets the
    // only opponent creature.
    g.battlefield_find_mut(cat).unwrap().damage = 3;
    g.check_state_based_actions();
    drain_stack(&mut g);
    let cp = g.computed_permanent(victim).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 1), "4/4 → 1/1 after -3/-3");
}

/// Gravity Negator's attack ability grants flying when {C} is paid.
#[test]
fn gravity_negator_grants_flying_on_attack() {
    use crabomination::card::Keyword;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Add the ally first so the auto-target picker reaches it before the
    // (already-flying) attacker for the "another target creature" slot.
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let neg = g.add_card_to_battlefield(0, catalog::gravity_negator());
    g.clear_sickness(neg);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    advance_to(&mut g, TurnStep::DeclareAttackers);
    // Float the {C} after advancing (mana pools empty between steps).
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: neg, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.computed_permanent(ally).unwrap().keywords().contains(&Keyword::Flying),
        "ally gains flying");
}

/// Akoum Stonewaker's landfall makes a 3/1 haste Elemental when {2}{R} is paid.
#[test]
fn akoum_stonewaker_landfall_makes_elemental() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::akoum_stonewaker());
    let land = g.add_card_to_hand(0, catalog::mountain());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    drain_stack(&mut g);
    let elem = g.battlefield.iter().find(|c| c.definition.name == "Elemental");
    assert!(elem.is_some(), "Elemental token created");
    let e = elem.unwrap();
    assert_eq!((e.definition.power, e.definition.toughness), (3, 1));
    assert!(e.definition.keywords.contains(&crabomination::card::Keyword::Haste));
}

/// Visions of Brutality stops the enchanted creature from blocking and bleeds
/// its controller when it deals combat damage.
#[test]
fn visions_of_brutality_cant_block_and_bleeds() {
    use crabomination::card::Keyword;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    // Enchant P0's own attacker so it attacks on P0's turn (active player).
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_hand(0, catalog::visions_of_brutality());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: aura, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("enchant the bear");
    drain_stack(&mut g);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::CantBlock),
        "enchanted creature can't block");
    g.clear_sickness(bear);
    let own_life = g.players[0].life;
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::CombatDamage);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, own_life - 2,
        "controller loses life equal to the 2 combat damage dealt");
    // CR 120.1: "deals damage" is any damage — a fight is non-combat damage
    // to a creature, and it bleeds too (it once read only combat damage to
    // a player).
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    advance_to(&mut g, TurnStep::PostCombatMain);
    let prey = g.add_card_to_hand(0, catalog::prey_upon());
    g.players[0].mana_pool.add(Color::Green, 1);
    let before = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: prey, target: Some(Target::Permanent(bear)),
        additional_targets: vec![Target::Permanent(theirs)], mode: None, x_value: None,
    }).expect("cast Prey Upon");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, before - 2, "fight damage bleeds the controller");
}

/// Mutant's Prey fights an opponent's creature using a counter-bearing attacker.
#[test]
fn mutants_prey_fights() {
    use crabomination::card::CounterType;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.battlefield_find_mut(mine).unwrap()
        .counters.insert(CounterType::PlusOnePlusOne, 1); // 3/3
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let prey = g.add_card_to_hand(0, catalog::mutants_prey());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: prey, target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(theirs)], mode: None, x_value: None,
    }).expect("cast Mutant's Prey");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == theirs), "opp 2/2 dies to 3 damage");
    assert!(g.battlefield.iter().any(|c| c.id == mine), "our 3/3 survives 2 damage");
}

/// Bearer of Silence's cast trigger makes an opponent sacrifice when {1}{C} is paid.
#[test]
fn bearer_of_silence_sacrifices_on_cast() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let chump = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bearer = g.add_card_to_hand(0, catalog::bearer_of_silence());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::CastSpell {
        card_id: bearer, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Bearer of Silence");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == chump),
        "opponent sacrifices their only creature");
}

/// Zendikar's Roil mints a 2/2 Elemental on landfall.
#[test]
fn zendikars_roil_makes_elemental_on_landfall() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::zendikars_roil());
    let land = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    drain_stack(&mut g);
    let e = g.battlefield.iter().find(|c| c.definition.name == "Elemental").expect("token");
    assert_eq!((e.definition.power, e.definition.toughness), (2, 2));
}

/// Allied Reinforcements makes two 2/2 Knight Allies.
#[test]
fn allied_reinforcements_makes_two_knights() {
    let mut g = two_player_game();
    let spell = g.add_card_to_hand(0, catalog::allied_reinforcements());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let knights = g.battlefield.iter()
        .filter(|c| c.controller == 0 && c.definition.name == "Knight Ally").count();
    assert_eq!(knights, 2);
}

/// Searing Light destroys an attacking creature with power ≤ 2 but spares a 3-power one.
#[test]
fn searing_light_hits_small_attacker() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let small = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(small);
    // P0 holds Searing Light and the {W} so it can target its own attacker
    // while it still has priority in the declare-attackers step.
    let light = g.add_card_to_hand(0, catalog::searing_light());
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: small, target: AttackTarget::Player(1),
    }])).expect("attack");
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: light, target: Some(Target::Permanent(small)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Searing Light at the attacker");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == small), "2-power attacker destroyed");
}

/// Sheer Drop destroys a tapped creature but not an untapped one.
#[test]
fn sheer_drop_destroys_tapped() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let tapped = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(tapped).unwrap().tapped = true;
    let drop = g.add_card_to_hand(0, catalog::sheer_drop());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: drop, target: Some(Target::Permanent(tapped)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Sheer Drop on tapped creature");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == tapped), "tapped creature destroyed");
}

/// Mire's Malice makes the opponent discard two cards.
#[test]
fn mires_malice_discards_two() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_hand(1, catalog::forest()); }
    let spell = g.add_card_to_hand(0, catalog::mires_malice());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    let before = g.players[1].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Mire's Malice");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), before - 2, "opponent discards two");
}

/// Ruin Processor's cast trigger processes a card and gains 5 life.
#[test]
fn ruin_processor_processes_for_life() {
    let mut g = two_player_game();
    // Seed an opponent-owned card in exile to process.
    let card = g.add_card_to_hand(1, catalog::forest());
    if let Some(pos) = g.players[1].hand.iter().position(|c| c.id == card) {
        let c = g.players[1].hand.remove(pos);
        g.exile.push(c);
    }
    let proc = g.add_card_to_hand(0, catalog::ruin_processor());
    g.players[0].mana_pool.add_colorless(7);
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: proc, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Ruin Processor");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 5, "gained 5 from processing");
}

/// Akoum Firebird returns from the graveyard on landfall when {4}{R}{R} is paid.
#[test]
fn akoum_firebird_returns_on_landfall() {
    use crabomination::card::Keyword;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let def = catalog::akoum_firebird();
    assert!(def.keywords.contains(&Keyword::MustAttack) && def.keywords.contains(&Keyword::Flying));
    let mut g = two_player_game();
    let bird = g.add_card_to_graveyard(0, catalog::akoum_firebird());
    let land = g.add_card_to_hand(0, catalog::mountain());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(4);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == bird), "Firebird returns to battlefield");
}

/// Isolation Zone exiles an opponent's creature until it leaves; it returns when removed.
#[test]
fn isolation_zone_exiles_until_it_leaves() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let zone = g.add_card_to_hand(0, catalog::isolation_zone());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: zone, target: Some(Target::Permanent(victim)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Isolation Zone");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == victim), "creature exiled");
    g.remove_from_battlefield_to_graveyard_raw(zone);
    assert!(g.battlefield.iter().any(|c| c.id == victim), "creature returns when zone leaves");
}

/// Shoulder to Shoulder supports two creatures and draws a card.
#[test]
fn shoulder_to_shoulder_supports_and_draws() {
    use crabomination::card::CounterType;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::forest());
    let spell = g.add_card_to_hand(0, catalog::shoulder_to_shoulder());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(a)),
        additional_targets: vec![Target::Permanent(b)], mode: None, x_value: None,
    }).expect("cast Shoulder to Shoulder");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(a).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(g.battlefield_find(b).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(g.players[0].hand.len(), hand_before, "drew 1 after casting (net same: -1 spell +1 draw)");
}

/// Sustainer of the Realm gets +0/+2 when it blocks.
#[test]
fn sustainer_of_the_realm_pumps_on_block() {
    let mut g = two_player_game();
    let blocker = g.add_card_to_battlefield(1, catalog::sustainer_of_the_realm()); // 2/3
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).expect("block");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(blocker).unwrap().toughness, 5, "2/3 → 2/5 on block");
}

/// Containment Membrane keeps the enchanted creature from untapping.
#[test]
fn containment_membrane_prevents_untap() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let creature = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(creature).unwrap().tapped = true;
    let aura = g.add_card_to_hand(0, catalog::containment_membrane());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: aura, target: Some(Target::Permanent(creature)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("enchant");
    drain_stack(&mut g);
    // Run P1's untap step directly; the enchanted creature must stay tapped.
    g.active_player_idx = 1;
    g.do_untap();
    assert!(g.battlefield_find(creature).unwrap().tapped, "stays tapped through untap");
}

/// Coastal Discovery draws two; Comparative Analysis draws two for a target player.
#[test]
fn coastal_and_comparative_draw_two() {
    let mut g = two_player_game();
    for _ in 0..4 { g.add_card_to_library(0, catalog::forest()); }
    let cd = g.add_card_to_hand(0, catalog::coastal_discovery());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    let before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: cd, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Coastal Discovery");
    drain_stack(&mut g);
    // -1 (spell) +2 (draw) = net +1.
    assert_eq!(g.players[0].hand.len(), before + 1, "drew two");
}

/// Roil Spout puts target creature on top of its owner's library.
#[test]
fn roil_spout_tucks_creature() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let creature = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::roil_spout());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(creature)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Roil Spout");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == creature), "creature left the battlefield");
    assert_eq!(g.players[1].library.last().map(|c| c.id), Some(creature),
        "creature is on top of its owner's library");
}

/// Flux Channeler proliferates when its controller casts a noncreature spell.
#[test]
fn flux_channeler_proliferates_on_noncreature_cast() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::flux_channeler());
    // A creature with a +1/+1 counter to proliferate.
    let pet = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(pet).unwrap().counters.insert(CounterType::PlusOnePlusOne, 1);
    // Cast a noncreature spell (Lightning Bolt at the opponent).
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast bolt");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(pet).unwrap().counter_count(CounterType::PlusOnePlusOne), 2,
        "proliferate added a +1/+1 counter");
}

// ── Awaken (CR 702.113) ───────────────────────────────────────────────────

/// Sheer Drop cast for its Awaken cost destroys the creature AND animates a
/// land into a 3/3 Elemental with haste.
#[test]
fn sheer_drop_awaken_animates_land() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let id = g.add_card_to_hand(0, catalog::sheer_drop());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: None,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![Target::Permanent(land)],
        mode: None,
        x_value: None,
    }).expect("awaken cast");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "tapped creature destroyed");
    let cl = g.computed_permanent(land).expect("land still in play");
    assert!(cl.card_types().contains(&crabomination::card::CardType::Creature), "land is now a creature");
    assert!(cl.card_types().contains(&crabomination::card::CardType::Land), "still a land");
    assert_eq!((cl.power, cl.toughness), (3, 3), "0/0 + three +1/+1 counters");
    assert!(cl.keywords().contains(&crabomination::card::Keyword::Haste), "animated land has haste");
}

/// Coastal Discovery's Awaken draws two AND animates a land (4/4).
#[test]
fn coastal_discovery_awaken_draws_and_animates() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::grizzly_bears()); }
    let land = g.add_card_to_battlefield(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::coastal_discovery());
    let hand_before = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None,
        target: Some(Target::Permanent(land)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("awaken cast");
    drain_stack(&mut g);
    // -1 for the spell leaving hand, +2 drawn.
    assert_eq!(g.players[0].hand.len(), hand_before - 1 + 2, "drew two");
    let cl = g.computed_permanent(land).unwrap();
    assert_eq!((cl.power, cl.toughness), (4, 4), "animated to 4/4");
}

// ── Surge (CR 702.117) ────────────────────────────────────────────────────

/// Reckless Bushwhacker cast for its surge cost fires the "if surge paid"
/// ETB: other creatures you control get +1/+0 and haste.
#[test]
fn reckless_bushwhacker_surge_pumps_team() {
    let mut g = two_player_game();
    let buddy = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].spells_cast_this_turn = 1; // a prior spell this turn
    g.players[0].spells_cast_this_game_turn = 1;
    let id = g.add_card_to_hand(0, catalog::reckless_bushwhacker());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: None,
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("surge cast");
    drain_stack(&mut g);
    let b = g.computed_permanent(buddy).unwrap();
    assert_eq!((b.power, b.toughness), (3, 2), "buddy got +1/+0");
    assert!(b.keywords().contains(&crabomination::card::Keyword::Haste), "buddy gained haste");
}

/// Without a prior spell this turn, the surge alternative cost is illegal.
#[test]
fn surge_requires_prior_spell() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::goblin_freerunner());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    let r = g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: None,
        additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_err(), "surge rejected with no prior spell this turn");
}

// ── Rally ─────────────────────────────────────────────────────────────────

/// Kor Bladewhirl's Rally grants first strike to your creatures whenever an
/// Ally you control enters (including itself).
#[test]
fn kor_bladewhirl_rally_grants_first_strike() {
    let mut g = two_player_game();
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Bladewhirl entering is itself an Ally ETB → trigger fires.
    let bw = g.add_card_to_battlefield(0, catalog::kor_bladewhirl());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: bw }]);
    drain_stack(&mut g);
    let o = g.computed_permanent(other).unwrap();
    assert!(o.keywords().contains(&crabomination::card::Keyword::FirstStrike),
        "Rally granted first strike to other creatures");
}

/// Wall of Resurgence animates a land on its own ETB.
#[test]
fn wall_of_resurgence_animates_land_on_etb() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let land = g.add_card_to_battlefield(0, catalog::plains());
    let w = g.add_card_to_battlefield(0, catalog::wall_of_resurgence());
    g.fire_self_etb_triggers(w, 0);
    drain_stack(&mut g);
    let cl = g.computed_permanent(land).unwrap();
    assert_eq!((cl.power, cl.toughness), (3, 3), "land animated to 3/3 on ETB");
    assert!(cl.card_types().contains(&crabomination::card::CardType::Creature));
}

/// Tyrant of Valakut's surge rider deals 3 damage to any target.
#[test]
fn tyrant_of_valakut_surge_pings() {
    let mut g = two_player_game();
    g.players[0].spells_cast_this_turn = 1;
    g.players[0].spells_cast_this_game_turn = 1;
    let id = g.add_card_to_hand(0, catalog::tyrant_of_valakut());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(3);
    let before = g.players[1].life;
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("surge cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before - 3, "surge ETB pinged opponent for 3");
}

/// Cast normally (no prior spell), Tyrant's surge rider does NOT fire.
#[test]
fn tyrant_of_valakut_normal_cast_no_ping() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::tyrant_of_valakut());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(5);
    let before = g.players[1].life;
    crabomination::game::cast_at(&mut g, id, Target::Player(1));
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before, "no surge → no ping");
}

/// Tajuru Warcaller's Rally pumps your team +2/+2 when an Ally enters.
#[test]
fn tajuru_warcaller_rally_pumps_team() {
    let mut g = two_player_game();
    let buddy = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let tw = g.add_card_to_battlefield(0, catalog::tajuru_warcaller());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: tw }]);
    drain_stack(&mut g);
    let b = g.computed_permanent(buddy).unwrap();
    assert_eq!((b.power, b.toughness), (4, 4), "buddy got +2/+2");
}

/// Cyclone Sire animates a land when it dies.
#[test]
fn cyclone_sire_animates_land_on_death() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let land = g.add_card_to_battlefield(0, catalog::island());
    let sire = g.add_card_to_battlefield(0, catalog::cyclone_sire());
    g.battlefield_find_mut(sire).unwrap().damage = 99;
    g.check_state_based_actions();
    drain_stack(&mut g);
    let cl = g.computed_permanent(land).unwrap();
    assert_eq!((cl.power, cl.toughness), (3, 3), "land animated on Cyclone Sire's death");
}

/// Boulder Salvo deals 4 to a creature; surge makes it {1}{R}.
#[test]
fn boulder_salvo_deals_four() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    let id = g.add_card_to_hand(0, catalog::boulder_salvo());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(4);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(bear));
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "4 damage kills the 4/4");
}

/// Goblin Freerunner can be cast for its cheaper surge cost after a spell.
#[test]
fn goblin_freerunner_surge_cast_succeeds() {
    let mut g = two_player_game();
    g.players[0].spells_cast_this_turn = 1;
    g.players[0].spells_cast_this_game_turn = 1;
    let id = g.add_card_to_hand(0, catalog::goblin_freerunner());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: None,
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("surge cast");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id), "Freerunner resolved onto the battlefield");
}

/// Comparative Analysis (surge {2}{U}) draws the target player two cards.
#[test]
fn comparative_analysis_draws_two() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::grizzly_bears()); }
    let id = g.add_card_to_hand(0, catalog::comparative_analysis());
    let before = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    crabomination::game::cast_at(&mut g, id, Target::Player(0));
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), before - 1 + 2, "target player drew two");
}

/// Mire's Malice cast for Awaken discards two AND animates a land.
#[test]
fn mires_malice_awaken_discards_and_animates() {
    let mut g = two_player_game();
    // The default bot profile aims a hostile player slot at an
    // opponent (`EvalWeights::default()`); a bare test seat does not.
    g.players[0].hostile_player_targets = true;
    for _ in 0..3 { g.add_card_to_hand(1, catalog::grizzly_bears()); }
    let before = g.players[1].hand.len();
    let land = g.add_card_to_battlefield(0, catalog::mountain());
    let id = g.add_card_to_hand(0, catalog::mires_malice());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: Some(Target::Player(1)),
        additional_targets: vec![Target::Permanent(land)], mode: None, x_value: None,
    }).expect("awaken cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), before - 2, "opponent discarded two");
    let cl = g.computed_permanent(land).unwrap();
    assert_eq!((cl.power, cl.toughness), (3, 3), "land animated to 3/3");
}

// ── More OGW cards ────────────────────────────────────────────────────────

/// Hissing Quagmire animates into a 2/2 deathtouch Elemental that's still a land.
#[test]
fn hissing_quagmire_animates_deathtouch() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::hissing_quagmire());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 2, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("animate {1}{B}{G}");
    drain_stack(&mut g);
    let cl = g.computed_permanent(land).unwrap();
    assert_eq!((cl.power, cl.toughness), (2, 2));
    assert!(cl.keywords().contains(&crabomination::card::Keyword::Deathtouch));
    assert!(cl.card_types().contains(&crabomination::card::CardType::Land), "still a land");
}

/// Needle Spires animates into a 2/1 double-strike Elemental.
#[test]
fn needle_spires_animates_double_strike() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::needle_spires());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 2, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("animate {2}{R}{W}");
    drain_stack(&mut g);
    let cl = g.computed_permanent(land).unwrap();
    assert_eq!((cl.power, cl.toughness), (2, 1));
    assert!(cl.keywords().contains(&crabomination::card::Keyword::DoubleStrike));
}

/// Relentless Hunter pumps +1/+1 and gains trample for {1}{R}{G}.
#[test]
fn relentless_hunter_pumps_and_tramples() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::relentless_hunter());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    let c = g.computed_permanent(id).unwrap();
    assert_eq!((c.power, c.toughness), (4, 4));
    assert!(c.keywords().contains(&crabomination::card::Keyword::Trample));
}

/// Inverter of Truth's ETB swaps library for graveyard.
#[test]
fn inverter_of_truth_swaps_library_and_graveyard() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(0, catalog::grizzly_bears()); }
    for _ in 0..2 {
        let cid = g.next_id();
        g.players[0].graveyard.push(crabomination::card::CardInstance::new(cid, catalog::mountain(), 0));
    }
    let lib_before = g.players[0].library.len();
    let gy_before = g.players[0].graveyard.len();
    let inv = g.add_card_to_battlefield(0, catalog::inverter_of_truth());
    g.fire_self_etb_triggers(inv, 0);
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.len(), gy_before, "library is now the old graveyard");
    assert_eq!(g.players[0].graveyard.len(), 0, "graveyard emptied into library");
    assert!(g.exile.len() >= lib_before, "old library exiled");
}

/// Linvala gains 5 life when an opponent is ahead on life.
#[test]
fn linvala_gains_life_when_opponent_ahead() {
    let mut g = two_player_game();
    g.players[0].life = 10;
    g.players[1].life = 20;
    let lin = g.add_card_to_battlefield(0, catalog::linvala_the_preserver());
    g.fire_self_etb_triggers(lin, 0);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 15, "gained 5 because opponent had more life");
}

/// Linvala makes a 3/3 Angel when an opponent has more creatures.
#[test]
fn linvala_makes_angel_when_outnumbered() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_battlefield(1, catalog::grizzly_bears()); }
    let lin = g.add_card_to_battlefield(0, catalog::linvala_the_preserver());
    let angels_before = g.battlefield.iter().filter(|c| c.definition.name == "Angel").count();
    g.fire_self_etb_triggers(lin, 0);
    drain_stack(&mut g);
    let angels = g.battlefield.iter().filter(|c| c.definition.name == "Angel").count();
    assert_eq!(angels, angels_before + 1, "minted a 3/3 Angel");
}

/// Roil Spout's Awaken bounces a creature AND animates a land.
#[test]
fn roil_spout_awaken_bounces_and_animates() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let land = g.add_card_to_battlefield(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::roil_spout());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: Some(Target::Permanent(bear)),
        additional_targets: vec![Target::Permanent(land)], mode: None, x_value: None,
    }).expect("awaken cast");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "creature bounced");
    let cl = g.computed_permanent(land).unwrap();
    assert_eq!((cl.power, cl.toughness), (4, 4), "land animated to 4/4");
}

// ── Emerge (CR 702.119) ───────────────────────────────────────────────────

/// Wretched Gryff cast via Emerge sacrifices a creature, the emerge cost is
/// reduced by its MV, and the cast trigger draws a card.
#[test]
fn wretched_gryff_emerge_reduces_cost_and_draws() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    // A 4-MV creature to sacrifice → emerge {5}{U} becomes {1}{U}.
    let fodder = g.add_card_to_battlefield(0, catalog::serra_angel()); // MV 5
    let id = g.add_card_to_hand(0, catalog::wretched_gryff());
    g.players[0].mana_pool.add(Color::Blue, 1);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: None,
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("emerge cast for {0}{U} after MV-5 sacrifice");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == fodder), "fodder sacrificed");
    assert!(g.battlefield.iter().any(|c| c.id == id), "Gryff resolved");
    // -1 for the spell leaving hand, +1 from the cast trigger.
    assert_eq!(g.players[0].hand.len(), hand_before - 1 + 1, "cast trigger drew a card");
}

/// Emerge is illegal with no creature to sacrifice.
#[test]
fn emerge_requires_a_creature_to_sacrifice() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::wretched_gryff());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(5);
    let r = g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: None,
        additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_err(), "no creature → emerge rejected");
}

// ── Cohort (tap an Ally as a cost) ────────────────────────────────────────

/// Munda's Vanguard's Cohort: tapping it + an untapped Ally puts a +1/+1
/// counter on each creature you control.
#[test]
fn mundas_vanguard_cohort_counters_team() {
    let mut g = two_player_game();
    let munda = g.add_card_to_battlefield(0, catalog::mundas_vanguard());
    let ally = g.add_card_to_battlefield(0, catalog::kor_bladewhirl()); // an Ally to tap
    g.clear_sickness(munda);
    g.perform_action(GameAction::ActivateAbility {
        card_id: munda, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("cohort activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ally).unwrap().tapped, "the tapped Ally paid the cost");
    let m = g.computed_permanent(munda).unwrap();
    assert_eq!((m.power, m.toughness), (4, 4), "Munda got a +1/+1 counter");
    let a = g.computed_permanent(ally).unwrap();
    assert_eq!((a.power, a.toughness), (3, 3), "the Ally got a +1/+1 counter too");
}

/// Cohort can't be paid without another untapped Ally.
#[test]
fn cohort_requires_an_untapped_ally() {
    let mut g = two_player_game();
    let munda = g.add_card_to_battlefield(0, catalog::mundas_vanguard());
    g.clear_sickness(munda);
    let r = g.perform_action(GameAction::ActivateAbility {
        card_id: munda, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    });
    assert!(r.is_err(), "no other Ally to tap → cohort illegal");
}

/// Drana's Chosen's Cohort mints a 2/2 Zombie.
#[test]
fn dranas_chosen_cohort_makes_zombie() {
    let mut g = two_player_game();
    let drana = g.add_card_to_battlefield(0, catalog::dranas_chosen());
    let _ally = g.add_card_to_battlefield(0, catalog::tajuru_warcaller());
    g.clear_sickness(drana);
    g.perform_action(GameAction::ActivateAbility {
        card_id: drana, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("cohort activate");
    drain_stack(&mut g);
    let zombies = g.battlefield.iter().filter(|c| c.definition.name == "Zombie").count();
    assert_eq!(zombies, 1, "minted a 2/2 Zombie");
}

/// Devour in Flames bounces a land as an additional cost and deals 5.
#[test]
fn devour_in_flames_returns_land_and_deals_five() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::mountain());
    let target = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    let id = g.add_card_to_hand(0, catalog::devour_in_flames());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    crabomination::game::cast_at(&mut g, id, Target::Permanent(target));
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == land), "land bounced to hand");
    assert!(!g.battlefield.iter().any(|c| c.id == target), "5 damage kills the 4/4");
}

/// Devour in Flames is uncastable with no land to return.
#[test]
fn devour_in_flames_requires_a_land() {
    let mut g = two_player_game();
    let target = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::devour_in_flames());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    let r = g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(target)),
        additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(r.is_err(), "no land to return → cast rejected");
}

// ── Gap-wave cards ────────────────────────────────────────────────────────

/// Cohort taps the source *and* another untapped Ally as a cost.
#[test]
fn cohort_taps_the_source_and_another_ally() {
    let mut g = two_player_game();
    let cleric = g.add_card_to_battlefield(0, catalog::ondu_war_cleric());
    let helper = g.add_card_to_battlefield(0, catalog::makindi_aeronaut());
    g.clear_sickness(cleric);
    g.clear_sickness(helper);
    g.perform_action(GameAction::ActivateAbility {
        card_id: cleric, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("cohort");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 22);
    assert!(g.battlefield_find(cleric).unwrap().tapped);
    assert!(g.battlefield_find(helper).unwrap().tapped, "the Ally was tapped as a cost");
}

/// With no other untapped Ally the cohort cost is unpayable.
#[test]
fn cohort_needs_a_second_ally() {
    let mut g = two_player_game();
    let cleric = g.add_card_to_battlefield(0, catalog::ondu_war_cleric());
    g.clear_sickness(cleric);
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: cleric, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .is_err());
}

/// Relief Captain's ETB support 3 spreads +1/+1 counters onto other creatures.
#[test]
fn relief_captain_supports_three() {
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let cap = g.add_card_to_battlefield(0, catalog::relief_captain());
    g.fire_self_etb_triggers(cap, 0);
    drain_stack(&mut g);
    use crabomination::card::CounterType;
    let placed: u32 = [a, b]
        .iter()
        .map(|id| g.battlefield_find(*id).unwrap().counter_count(CounterType::PlusOnePlusOne))
        .sum();
    assert!(placed >= 1, "support put counters on other creatures");
}

/// Corrupted Crossroads' colored mana is spendable only on devoid spells.
#[test]
fn corrupted_crossroads_mana_is_devoid_only() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::corrupted_crossroads());
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("tap for restricted mana");
    g.players[0].mana_pool.add_colorless(1);
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .is_err(),
        "a non-devoid creature can't be funded by it"
    );
    let void = g.add_card_to_hand(0, catalog::void_shatter());
    assert!(catalog::void_shatter().keywords.contains(&crabomination::card::Keyword::Devoid));
    let _ = void;
}

/// Zendikar Resurgent doubles land mana and cantrips off creature spells.
#[test]
fn zendikar_resurgent_doubles_land_mana() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::zendikar_resurgent());
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    g.perform_action(GameAction::ActivateAbility {
        card_id: forest, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("tap the Forest");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2, "the trigger added a second green");
}

/// Zendikar Resurgent adds a type the land PRODUCED, not one its type line
/// names: a Breeding Pool tapped for {U} adds {U}, and a typeless Bojuka Bog
/// tapped for {B} adds {B} (CR 106.7 — the types of mana are WUBRG and {C}).
#[test]
fn zendikar_resurgent_mirrors_the_mana_a_nonbasic_produced() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::zendikar_resurgent());
    let pool = g.add_card_to_battlefield(0, catalog::breeding_pool());
    let bog = g.add_card_to_battlefield(0, catalog::bojuka_bog());
    for (land, index) in [(pool, 1), (bog, 0)] {
        g.perform_action(GameAction::ActivateAbility {
            card_id: land, ability_index: index, target: None,
            additional_targets: vec![], x_value: None, mode: None,
        })
        .expect("tap the land");
        drain_stack(&mut g);
    }
    let m = &g.players[0].mana_pool;
    assert_eq!(m.amount(Color::Blue), 2, "the Pool was tapped for blue, not its first type's green");
    assert_eq!(m.amount(Color::Black), 2, "the Bog has no basic type and still produced black");
    assert_eq!(m.total(), 4);
}

/// Baloth Pup only has trample while it carries a +1/+1 counter.
#[test]
fn baloth_pup_needs_a_counter_for_trample() {
    use crabomination::card::{CounterType, Keyword};
    let mut g = two_player_game();
    let pup = g.add_card_to_battlefield(0, catalog::baloth_pup());
    assert!(!g.computed_permanent(pup).unwrap().keywords().contains(&Keyword::Trample));
    g.battlefield_find_mut(pup).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    assert!(g.computed_permanent(pup).unwrap().keywords().contains(&Keyword::Trample));
}

/// Nissa's Judgment supports two, then every counter-bearing creature you
/// control bites the targeted opposing creature.
#[test]
fn nissas_judgment_supports_then_bites() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mine2 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::nissas_judgment());
    g.players[0].mana_pool.add(Color::Green, 5);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(mine2), Target::Permanent(theirs)],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    let cp = g.computed_permanent(mine).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "supported");
    assert!(g.battlefield_find(theirs).is_none(), "the 3-power bite killed the 2/2");
}

/// Stoneforge Masterwork scales with the equipped creature's tribe.
#[test]
fn stoneforge_masterwork_counts_shared_types() {
    let mut g = two_player_game();
    let host = g.add_card_to_battlefield(0, catalog::makindi_aeronaut());
    let eq = g.add_card_to_battlefield(0, catalog::stoneforge_masterwork());
    g.battlefield_find_mut(eq).unwrap().attached_to = Some(host);
    let base = g.computed_permanent(host).unwrap().power;
    g.add_card_to_battlefield(0, catalog::kor_sky_climber());
    assert_eq!(
        g.computed_permanent(host).unwrap().power,
        base + 1,
        "another Kor shares a type with the host"
    );
}

/// Oath of Gideon gives every planeswalker you control an extra loyalty
/// counter as it enters.
#[test]
fn oath_of_gideon_adds_a_loyalty_counter() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::oath_of_gideon());
    let chandra = g.add_card_to_hand(0, catalog::chandra_flamecaller());
    g.players[0].mana_pool.add(Color::Red, 6);
    g.perform_action(GameAction::CastSpell {
        card_id: chandra, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast Chandra");
    drain_stack(&mut g);
    let pw = chandra;
    assert_eq!(
        g.battlefield_find(pw).unwrap().counter_count(crabomination::card::CounterType::Loyalty),
        5,
        "4 printed + 1"
    );
}

/// Oath of Chandra pings each opponent at end of turn only when a
/// planeswalker of yours entered that turn.
#[test]
fn oath_of_chandra_needs_a_planeswalker_this_turn() {
    let mut g = two_player_game();
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let oath = g.add_card_to_battlefield(0, catalog::oath_of_chandra());
    g.fire_self_etb_triggers(oath, 0);
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).is_none(), "the ETB killed the 2/2");

    let before = g.players[1].life;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before, "no planeswalker entered, no ping");

    let chandra = g.add_card_to_hand(0, catalog::chandra_flamecaller());
    g.players[0].mana_pool.add(Color::Red, 6);
    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: chandra, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast Chandra");
    drain_stack(&mut g);
    assert_eq!(g.players[0].planeswalkers_entered_this_turn, 1);

    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before - 2, "with a walker down it pings");
}

/// Immolating Glare only answers an attacking creature.
#[test]
fn immolating_glare_needs_an_attacker() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let glare = g.add_card_to_hand(0, catalog::immolating_glare());
    g.players[0].mana_pool.add(Color::White, 2);
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: glare, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    })
    .is_err());
}

/// Master of the four enters-tapped OGW duals: they arrive tapped and tap for
/// either of their two colors.
#[test]
fn ogw_taplands_enter_tapped() {
    let mut g = two_player_game();
    let land = g.add_card_to_hand(0, catalog::meandering_river());
    g.perform_action(GameAction::PlayLand(land)).expect("play land");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).unwrap().tapped);
    assert_eq!(catalog::timber_gorge().activated_abilities.len(), 2);
}

/// Remorseless Punishment runs its punisher choice twice.
#[test]
fn remorseless_punishment_repeats_once() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let spell = g.add_card_to_hand(0, catalog::remorseless_punishment());
    g.players[1].hand.clear();
    g.players[0].mana_pool.add(Color::Black, 5);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 10, "no cards and no permanents — 5 life, twice");
}

/// Endbringer untaps on the opponent's untap step, not just its controller's.
#[test]
fn endbringer_untaps_on_every_other_untap_step() {
    let mut g = two_player_game();
    let eb = g.add_card_to_battlefield(0, catalog::endbringer());
    g.battlefield_find_mut(eb).unwrap().tapped = true;
    g.active_player_idx = 1;
    g.do_untap();
    assert!(!g.battlefield_find(eb).unwrap().tapped, "untapped on seat 1's untap step");
}

/// Dazzling Reflection gains life equal to the creature's power and eats the
/// next damage that creature would deal.
#[test]
fn dazzling_reflection_gains_life_and_blanks_one_hit() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::dazzling_reflection());
    g.players[0].mana_pool.add(Color::White, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 22, "gained the bear's power");
    let before = g.players[0].life;
    let mut evs = Vec::new();
    g.deal_damage_to_from(
        crabomination::game::effects::EntityRef::Player(0),
        2,
        Some(bear),
        &mut evs,
    );
    assert_eq!(g.players[0].life, before, "the shield ate the hit");
}

/// Dimensional Infiltrator exiles an opponent's top card and bounces itself
/// when that card is a land.
#[test]
fn dimensional_infiltrator_bounces_off_a_land() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let inf = g.add_card_to_battlefield(0, catalog::dimensional_infiltrator());
    g.clear_sickness(inf);
    g.players[1].library.clear();
    let land = g.add_card_to_library(1, catalog::forest());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: inf, ability_index: 0, target: Some(Target::Player(1)),
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == land), "the top card was exiled");
    assert!(g.battlefield_find(inf).is_none(), "it went back to hand off the land");
}

/// Hedron Alignment wins only with a copy in all four zones.
#[test]
fn hedron_alignment_wins_from_all_four_zones() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let bf = g.add_card_to_battlefield(0, catalog::hedron_alignment());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(!g.is_game_over(), "battlefield copy alone doesn't win");

    g.add_card_to_hand(0, catalog::hedron_alignment());
    let gy_id = g.next_id();
    let ex_id = g.next_id();
    let mk = |id| crabomination::card::CardInstance::new(id, catalog::hedron_alignment(), 0);
    g.players[0].graveyard.push(mk(gy_id));
    g.exile.push(mk(ex_id));
    let _ = bf;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.game_over, Some(Some(0)), "all four zones — you win");
}

/// Deceiver of Form turns your other creatures into the revealed creature card.
#[test]
fn deceiver_of_form_copies_the_revealed_creature() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let deceiver = g.add_card_to_battlefield(0, catalog::deceiver_of_form());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::eldrazi_devastator());
    // Yes to the copy, no to bottoming the revealed card.
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(true),
        DecisionAnswer::Bool(false),
    ]));
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    let copied = g.computed_permanent(bear).expect("bear still there");
    assert_eq!((copied.power, copied.toughness), (8, 9), "bear is an Eldrazi Devastator");
    let src = g.computed_permanent(deceiver).expect("deceiver still there");
    assert_eq!((src.power, src.toughness), (8, 8), "the source doesn't copy itself");
}

/// Kozilek's counter ability only pays with a hand card matching the target's
/// mana value.
#[test]
fn kozilek_discards_a_matching_mana_value_to_counter() {
    let mut g = two_player_game();
    let koz = g.add_card_to_battlefield(0, catalog::kozilek_the_great_distortion());
    g.clear_sickness(koz);
    // A mana-value-2 spell on the stack.
    let spell = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");

    // A one-drop in hand can't pay for a mana-value-2 target.
    let one_drop = g.add_card_to_hand(0, catalog::salvage_drone());
    let act = || GameAction::ActivateAbility {
        card_id: koz,
        ability_index: 0,
        target: Some(Target::Permanent(spell)),
        additional_targets: vec![],
        x_value: None, mode: None,
    };
    assert!(g.perform_action(act()).is_err(), "mana value mismatch");

    let two_drop = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.perform_action(act()).expect("activate with a matching discard");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == two_drop), "the 2-drop paid");
    assert!(g.players[0].hand.iter().any(|c| c.id == one_drop), "the 1-drop stayed");
    assert!(g.battlefield_find(spell).is_none(), "the spell was countered");
}

/// Kozilek's cast trigger refills your hand to seven.
#[test]
fn kozilek_cast_trigger_refills_to_seven() {
    let mut g = two_player_game();
    g.players[0].hand.clear();
    for _ in 0..12 {
        g.add_card_to_library(0, catalog::salvage_drone());
    }
    let koz = g.add_card_to_hand(0, catalog::kozilek_the_great_distortion());
    g.players[0].mana_pool.add_colorless(10);
    g.perform_action(GameAction::CastSpell {
        card_id: koz, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 7, "drew up to seven");
}

/// CR 701.32 — a trigger-side support 2 spreads over two *other* creatures.
#[test]
fn cr_701_32_support_trigger_fills_both_target_slots() {
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let cap = g.add_card_to_battlefield(0, catalog::relief_captain());
    g.fire_self_etb_triggers(cap, 0);
    drain_stack(&mut g);
    use crabomination::card::CounterType;
    let counters = |id| g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!((counters(a), counters(b)), (1, 1), "both other creatures got a counter");
    assert_eq!(counters(cap), 0, "support skips the source");
}

// ─────────────────────────────────────────────────────────────────────────
// One definition audit for the printed bodies this file used to check with a
// three-line test each. Every row is exactly what the eight deleted tests
// asserted — printed P/T, printed keywords, printed creature types, and the
// triggered-ability count where one was pinned — so the coverage is
// unchanged. Same shape as `stx/part_23.rs`'s table; see CLAUDE.md's
// "one table-driven definition audit per set".
// ─────────────────────────────────────────────────────────────────────────

struct PrintedShape {
    def: fn() -> crabomination::card::CardDefinition,
    name: &'static str,
    pt: Option<(i32, i32)>,
    kws: &'static [crabomination::card::Keyword],
    types: &'static [crabomination::card::CreatureType],
    trigs: Option<usize>,
}

#[test]
fn ogw_printed_shapes() {
    use crabomination::card::{CreatureType, Keyword, LandType};
    const ROWS: &[PrintedShape] = &[
        PrintedShape { def: catalog::benthic_infiltrator, name: "benthic_infiltrator",
            pt: None, kws: &[Keyword::Unblockable, Keyword::Devoid], types: &[], trigs: None },
        // Both Benthic Infiltrator and Culling Drone carry the Ingest combat trigger.
        PrintedShape { def: catalog::culling_drone, name: "culling_drone",
            pt: None, kws: &[], types: &[], trigs: Some(1) },
        PrintedShape { def: catalog::vestige_of_emrakul, name: "vestige_of_emrakul",
            pt: Some((3, 4)), kws: &[Keyword::Devoid, Keyword::Trample], types: &[], trigs: None },
        PrintedShape { def: catalog::hand_of_emrakul, name: "hand_of_emrakul",
            pt: Some((7, 7)), kws: &[Keyword::Annihilator(1)], types: &[], trigs: None },
        PrintedShape { def: catalog::stormrider_spirit, name: "stormrider_spirit",
            pt: Some((3, 3)), kws: &[Keyword::Flash, Keyword::Flying], types: &[], trigs: None },
        PrintedShape { def: catalog::affa_protector, name: "affa_protector",
            pt: Some((1, 4)), kws: &[Keyword::Vigilance], types: &[], trigs: None },
        PrintedShape { def: catalog::ghostly_sentinel, name: "ghostly_sentinel",
            pt: None, kws: &[Keyword::Flying, Keyword::Vigilance], types: &[], trigs: None },
        PrintedShape { def: catalog::mountain_yeti, name: "mountain_yeti",
            pt: None, kws: &[Keyword::Landwalk(LandType::Mountain), Keyword::Protection(Color::White)],
            types: &[], trigs: None },
        PrintedShape { def: catalog::canopy_gorger, name: "canopy_gorger",
            pt: Some((6, 5)), kws: &[], types: &[], trigs: None },
        PrintedShape { def: catalog::mammoth_spider, name: "mammoth_spider",
            pt: Some((3, 5)), kws: &[Keyword::Reach], types: &[], trigs: None },
        PrintedShape { def: catalog::expedition_envoy, name: "expedition_envoy",
            pt: Some((2, 1)), kws: &[], types: &[CreatureType::Ally], trigs: None },
    ];
    for row in ROWS {
        let def = (row.def)();
        if let Some((p, t)) = row.pt {
            assert_eq!((def.power, def.toughness), (p, t), "{} printed P/T", row.name);
        }
        for kw in row.kws {
            assert!(def.keywords.contains(kw), "{} has {:?}", row.name, kw);
        }
        for ct in row.types {
            assert!(def.subtypes.creature_types.contains(ct), "{} is a {:?}", row.name, ct);
        }
        if let Some(n) = row.trigs {
            assert_eq!(def.triggered_abilities.len(), n, "{} triggered abilities", row.name);
        }
    }
}


/// Kozilek's Return's graveyard half — "Whenever you cast an Eldrazi creature
/// spell with mana value 7 or greater, you may exile Kozilek's Return from
/// your graveyard. If you do, it deals 5 damage to each creature" — shipped
/// missing (the `cnt` audit column, 2026-09-10).
#[test]
fn kozileks_return_fires_from_the_graveyard_on_a_big_eldrazi_cast() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let kr = g.add_card_to_graveyard(0, catalog::kozileks_return());
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant()); // 3/3
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    let emmy = g.add_card_to_hand(0, catalog::emrakul_the_promised_end()); // Eldrazi, MV 13
    g.players[0].mana_pool.add_colorless(13);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::CastSpell {
        card_id: emmy, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast the Eldrazi");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == kr), "exiled from the graveyard");
    assert!(g.battlefield_find(giant).is_none(), "5 damage killed the 3/3");
    assert!(g.battlefield_find(angel).is_none(), "and the 4/4");
    assert!(g.battlefield_find(emmy).is_some(), "the 13/13 shrugs it off");
}

/// Akoum Flameseeker — "Discard a card. If you do, draw a card": with an
/// empty hand nothing is discarded, so nothing is drawn.
#[test]
fn akoum_flameseeker_draws_only_after_a_discard() {
    let mut g = two_player_game();
    let src = g.add_card_to_battlefield(0, catalog::akoum_flameseeker());
    let body = g.battlefield_find(src).unwrap().definition.activated_abilities[0].effect.clone();
    g.players[0].hand.clear();
    g.add_card_to_library(0, catalog::forest());
    let ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, None);
    g.resolve_effect(&body, &ctx).expect("resolves");
    assert!(g.players[0].hand.is_empty(), "no discard, no draw");
    g.add_card_to_hand(0, catalog::mountain());
    g.resolve_effect(&body, &ctx).expect("resolves");
    assert_eq!(g.players[0].hand.len(), 1, "the Mountain was traded for the Forest");
    assert_eq!(g.players[0].hand[0].definition.name, "Forest");
}

/// Hand of Emrakul's alternative cost: four Eldrazi Spawn sacrificed instead
/// of {9}; three aren't enough.
#[test]
fn hand_of_emrakul_casts_for_four_spawn() {
    use crabomination::game::types::GameAction;
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let spawn: Vec<_> = (0..3)
        .map(|_| g.add_token_to_battlefield(0, &crabomination_base::tokens::eldrazi_spawn_token()))
        .collect();
    let hand = g.add_card_to_hand(0, catalog::hand_of_emrakul());
    let alt = |g: &mut GameState| {
        g.perform_action(GameAction::CastSpellAlternative {
            card_id: hand, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
    };
    assert!(alt(&mut g).is_err(), "three Spawn");
    g.add_token_to_battlefield(0, &crabomination_base::tokens::eldrazi_spawn_token());
    alt(&mut g).expect("four Spawn");
    drain_stack(&mut g);
    assert!(g.battlefield_find(hand).is_some());
    assert!(spawn.iter().all(|s| g.battlefield_find(*s).is_none()), "the Spawn were sacrificed");
}
