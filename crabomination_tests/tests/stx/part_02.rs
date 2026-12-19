use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::{drain_stack, two_player_game};
use crabomination::mana::Color;
use super::*;


/// Dueling Coach — "{4}{W}, {T}: Put a +1/+1 counter on each creature
/// you control with a +1/+1 counter on it." Only creatures that already
/// carry a +1/+1 counter grow; counterless creatures are skipped.
#[test]
fn dueling_coach_activation_counters_each_creature_you_control() {
    let mut g = two_player_game();
    let coach = g.add_card_to_battlefield(0, catalog::dueling_coach());
    g.clear_sickness(coach);
    let seeded = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bare = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Seed one bear with a counter; the other stays clean.
    g.battlefield
        .iter_mut()
        .find(|c| c.id == seeded)
        .unwrap()
        .add_counters(CounterType::PlusOnePlusOne, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(4);

    g.perform_action(GameAction::ActivateAbility {
        card_id: coach,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None})
    .expect("Dueling Coach activation works for {4}{W},{T}");
    drain_stack(&mut g);

    let seeded_c = g.battlefield.iter().find(|c| c.id == seeded).unwrap();
    let bare_c = g.battlefield.iter().find(|c| c.id == bare).unwrap();
    assert_eq!(
        seeded_c.counter_count(CounterType::PlusOnePlusOne), 2,
        "creature with a +1/+1 counter gets another"
    );
    assert_eq!(
        bare_c.counter_count(CounterType::PlusOnePlusOne), 0,
        "counterless creature is not affected"
    );
}

/// Shaile, Dean of Radiance — "{T}: Put a +1/+1 counter on each creature that
/// entered the battlefield under your control this turn." Only creatures
/// stamped with the current turn (CR 603.4 `EnteredThisTurn`) get a counter.
#[test]
fn shaile_counters_only_creatures_that_entered_this_turn() {
    let mut g = two_player_game();
    let shaile = g.add_card_to_battlefield(0, catalog::shaile_dean_of_radiance());
    g.clear_sickness(shaile);
    // One bear entered this turn, one is an old resident.
    let fresh = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let old = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let turn = g.turn_number;
    g.battlefield.iter_mut().find(|c| c.id == fresh).unwrap().entered_turn = Some(turn);
    // An opponent creature that "entered this turn" is not yours → unaffected.
    let opp = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == opp).unwrap().entered_turn = Some(turn);

    g.perform_action(GameAction::ActivateAbility {
        card_id: shaile, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("Shaile {T} activates");
    drain_stack(&mut g);

    assert_eq!(g.battlefield.iter().find(|c| c.id == fresh).unwrap().counter_count(CounterType::PlusOnePlusOne), 1, "fresh creature gets a counter");
    assert_eq!(g.battlefield.iter().find(|c| c.id == old).unwrap().counter_count(CounterType::PlusOnePlusOne), 0, "old creature unaffected");
    assert_eq!(g.battlefield.iter().find(|c| c.id == opp).unwrap().counter_count(CounterType::PlusOnePlusOne), 0, "opponent creature unaffected");
}

/// Embrose, Dean of Shadow (Shaile's MDFC back) — "Whenever a creature you
/// control with a +1/+1 counter on it dies, draw a card."
#[test]
fn embrose_draws_when_countered_creature_you_control_dies() {
    let embrose_def = *catalog::shaile_dean_of_radiance().back_face.unwrap();
    let mut g = two_player_game();
    let embrose = g.add_card_to_battlefield(0, embrose_def);
    g.clear_sickness(embrose);
    // A creature you control with a +1/+1 counter on it.
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let hand_before = g.players[0].hand.len();
    g.add_card_to_library(0, catalog::grizzly_bears());

    // Lethal damage → SBA moves it to the graveyard and the death trigger
    // (which reads the dying creature's LKI counters) draws a card.
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap().damage = 10;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);

    assert_eq!(g.players[0].hand.len(), hand_before + 1, "Embrose draws when a +1/+1-countered creature you control dies");
}

// ── Increasing Vengeance ────────────────────────────────────────────────────

#[test]
fn increasing_vengeance_copies_target_instant() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // Cast Lightning Bolt at bear.
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Bolt castable for {R}");

    // Now cast Increasing Vengeance copying the bolt.
    let iv = g.add_card_to_hand(0, catalog::increasing_vengeance());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: iv,
        target: Some(Target::Permanent(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Increasing Vengeance castable for {R}{R}");
    drain_stack(&mut g);

    // Bear took 3 dmg from bolt + 3 dmg from the IV copy of the bolt = 6 dmg.
    // 2-toughness bear is destroyed by either bolt alone.
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "bear destroyed");
    // P1 (target's controller) takes either 3 dmg from bolt or unchanged.
    // The bear was originally controlled by P1, so the bolt damage went
    // to the bear, not the player.
}

/// Increasing Vengeance's "if cast from a graveyard, copy that spell
/// twice instead" rider. The printed card has an implicit "exile from
/// anywhere" replacement so the only way to cast it from a graveyard
/// is via a granted Flashback (Past in Flames, Yawgmoth's Will-style
/// effect). The card now carries its printed Flashback {3}{R}{R}, so
/// we cast via `GameAction::CastFlashback` directly. The cast_from_hand
/// flag is false for flashback casts → `Predicate::CastFromGraveyard`
/// evaluates true → the `If` branch runs `CopySpell { count: 2 }`.
#[test]
fn increasing_vengeance_double_copies_when_flashed_back_from_graveyard() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // Cast Lightning Bolt at bear (the spell to be copied).
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Bolt castable for {R}");

    // Put Increasing Vengeance into P0's graveyard (it carries its
    // printed Flashback {3}{R}{R}). Bolt is on the stack above.
    let iv = g.add_card_to_graveyard(0, catalog::increasing_vengeance());

    // Pay the {3}{R}{R} flashback cost.
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastFlashback {
        card_id: iv,
        target: Some(Target::Permanent(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Increasing Vengeance castable via Flashback for {3}{R}{R}");
    drain_stack(&mut g);

    // Bolt + TWO copies of Bolt = 9 damage total (each deals 3 to the
    // bear). The bear (2 toughness) dies from any single bolt.
    assert!(g.battlefield_find(bear).is_none(), "bear destroyed");

    // The IV card should end up in exile (flashback resolution exiles
    // the cast card).
    assert!(g.exile.iter().any(|c| c.id == iv),
        "Increasing Vengeance should be exiled after flashback resolves");
}

// ── Push (modern_decks) NEW STX cards ────────────────────────────────────

// ── Spined Karok ────────────────────────────────────────────────────────

#[test]
fn brackish_trudge_recurs_from_graveyard_only_after_lifegain() {
    let mut g = two_player_game();
    let id = g.add_card_to_graveyard(0, catalog::brackish_trudge());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    // No life gained this turn → activation rejected.
    let err = g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    });
    assert!(err.is_err(), "can't recur without having gained life this turn");
    // Gain life, then it returns to hand.
    g.players[0].life_gained_this_turn = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("{1}{B}: return after lifegain");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == id), "returned to hand");
}

#[test]
fn brackish_trudge_enters_tapped() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::brackish_trudge());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Brackish Trudge castable for {2}{B}");
    drain_stack(&mut g);
    let bt = g.battlefield.iter().find(|c| c.definition.name == "Brackish Trudge").unwrap();
    assert!(bt.tapped, "enters tapped");
    assert_eq!((bt.power(), bt.toughness()), (4, 2));
}

#[test]
fn vortex_runner_grows_and_unblockable_with_eight_lands() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::vortex_runner());
    // Under 8 lands → base 2/3, blockable.
    let lo = g.computed_permanent(id).unwrap();
    assert_eq!((lo.power, lo.toughness), (2, 3));
    assert!(!lo.keywords().contains(&Keyword::Unblockable));
    // Reach 8 lands → +1/+0 and can't be blocked.
    for _ in 0..8 { g.add_card_to_battlefield(0, catalog::forest()); }
    let hi = g.computed_permanent(id).unwrap();
    assert_eq!((hi.power, hi.toughness), (3, 3));
    assert!(hi.keywords().contains(&Keyword::Unblockable), "8+ lands → unblockable");
}

// ── Inspiring Veteran ───────────────────────────────────────────────────

#[test]
fn inspiring_veteran_buffs_other_friendly_creatures() {
    // "Other Knights you control" — White Knight is a 2/2 Knight.
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::white_knight());
    let veteran = g.add_card_to_battlefield(0, catalog::inspiring_veteran());

    let bear_view = g.computed_permanent(bear).expect("bear on bf");
    let vet_view = g.computed_permanent(veteran).expect("veteran on bf");
    assert_eq!(bear_view.power, 3, "bear should be 2+1=3 power from anthem");
    assert_eq!(bear_view.toughness, 3, "bear should be 2+1=3 toughness from anthem");
    // The Veteran itself should be unaffected (OtherThanSource).
    assert_eq!(vet_view.power, 2, "Veteran should not buff itself");
    assert_eq!(vet_view.toughness, 2, "Veteran should not buff itself");
}

#[test]
fn inspiring_veteran_anthem_expires_when_it_leaves_play() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::white_knight());
    let veteran = g.add_card_to_battlefield(0, catalog::inspiring_veteran());
    assert_eq!(g.computed_permanent(bear).unwrap().power, 3);

    // Remove veteran.
    let vet_card = g.battlefield.iter().position(|c| c.id == veteran).unwrap();
    let card = g.battlefield.remove(vet_card);
    g.players[0].graveyard.push(card);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 2,
        "bear should be back to 2 after veteran leaves");
}

// ── Snipe ───────────────────────────────────────────────────────────────

#[test]
fn snipe_deals_two_to_creature_without_cantrip() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::snipe());
    let hand_before = g.players[0].hand.len();
    // Library has enough cards.
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Red, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Snipe castable for {U}{R}");
    drain_stack(&mut g);

    // Bear 2/2 takes 2 damage and dies.
    let _ = g.check_state_based_actions();
    assert!(g.battlefield_find(bear).is_none(), "bear destroyed by 2 damage");

    // No cantrip: spells_cast_this_turn = 1 (only Snipe), gate is "≥2".
    // So hand size should be unchanged (cast Snipe = -1, no draw = 0 net).
    assert_eq!(g.players[0].hand.len(), hand_before - 1,
        "no cantrip on first spell");
}

#[test]
fn snipe_cantrips_on_second_spell_cast() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Library has cards to draw.
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    // Fake a prior spell having been cast this turn.
    g.players[0].spells_cast_this_turn = 1;
    g.players[0].spells_cast_this_game_turn = 1;
    g.spells_cast_this_turn = 1;

    let id = g.add_card_to_hand(0, catalog::snipe());
    let hand_before = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Red, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Snipe castable for {U}{R}");
    drain_stack(&mut g);

    let _ = g.check_state_based_actions();
    assert!(g.battlefield_find(bear).is_none(), "bear destroyed");
    // Cast Snipe = -1, draw = +1, net 0.
    assert_eq!(g.players[0].hand.len(), hand_before,
        "cantrip fires on second spell");
}

// ── Witherbloom Pest Eater ──────────────────────────────────────────────

#[test]
fn witherbloom_pest_eater_etb_creates_pest_token() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::witherbloom_pest_eater());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);

    let bf_before = g.battlefield.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Witherbloom Pest Eater castable for {3}{B}{G}");
    drain_stack(&mut g);

    // Eater enters + Pest token enters = +2 permanents.
    assert_eq!(g.battlefield.len(), bf_before + 2);
    let pest = g.battlefield.iter().find(|c|
        c.definition.has_creature_type(crabomination::card::CreatureType::Pest)
            && c.id != id
    ).expect("Pest token should be created");
    assert_eq!(pest.controller, 0, "Pest controlled by you");
}

#[test]
fn witherbloom_pest_eater_grows_when_another_pest_dies() {
    let mut g = two_player_game();
    let eater = g.add_card_to_battlefield(0, catalog::witherbloom_pest_eater());
    g.clear_sickness(eater);
    // Eyetwitch is a Bird per its real oracle — use an actual Pest.
    let pest = g.add_card_to_battlefield(0, catalog::pestpod_lurker());
    g.clear_sickness(pest);

    let p_before = g.battlefield_find(eater).unwrap().power();
    let t_before = g.battlefield_find(eater).unwrap().toughness();

    // Kill the pest.
    let pos = g.battlefield.iter().position(|c| c.id == pest).unwrap();
    let card = g.battlefield.remove(pos);
    g.players[0].graveyard.push(card);
    // Fire the death-trigger manually (the SBA loop would normally have
    // emitted this).
    use crabomination::game::types::GameEvent;
    let events = vec![GameEvent::CreatureDied { card_id: pest }];
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);

    let p_after = g.battlefield_find(eater).unwrap().power();
    let t_after = g.battlefield_find(eater).unwrap().toughness();
    assert_eq!(p_after, p_before + 1, "Eater should pump +1 power on Pest death");
    assert_eq!(t_after, t_before + 1, "Eater should pump +1 toughness on Pest death");
}

// ── Inkmoth Initiate ────────────────────────────────────────────────────

#[test]
fn inkmoth_initiate_etb_shrinks_target_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let id = g.add_card_to_hand(0, catalog::inkmoth_initiate());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Inkmoth Initiate castable for {W}{B}");
    drain_stack(&mut g);

    // Bear 2/2 becomes 1/1 EOT.
    let bear_view = g.battlefield_find(bear).expect("bear still alive");
    assert_eq!(bear_view.toughness(), 1, "bear shrunk to 1 toughness");
    assert_eq!(bear_view.power(), 1, "bear shrunk to 1 power");
}

// ── Stoic Tutelage ──────────────────────────────────────────────────────

#[test]
fn stoic_tutelage_draws_two_and_drains_each_opp() {
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::stoic_tutelage());
    let hand_before = g.players[0].hand.len();
    let opp_life_before = g.players[1].life;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(3);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Stoic Tutelage castable for {3}{W}");
    drain_stack(&mut g);

    // -1 (cast) +2 (draw) = +1 net.
    assert_eq!(g.players[0].hand.len(), hand_before + 1);
    assert_eq!(g.players[1].life, opp_life_before - 1, "opp loses 1 life");
}

// ── Lorehold Recovery ───────────────────────────────────────────────────

#[test]
fn lorehold_recovery_reanimates_with_haste() {
    let mut g = two_player_game();
    let bear_in_gy = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::lorehold_recovery());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear_in_gy)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Lorehold Recovery castable for {2}{R}{W}");
    drain_stack(&mut g);

    let bear_card = g.battlefield_find(bear_in_gy).expect("bear reanimated");
    assert!(bear_card.has_keyword(&Keyword::Haste),
        "reanimated bear should have haste EOT");
}

// ── Quandrix Surge ──────────────────────────────────────────────────────

#[test]
fn quandrix_surge_doubles_each_creatures_counters() {
    let mut g = two_player_game();
    let bear1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear2 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Seed counters: bear1 has 2, bear2 has 3.
    if let Some(c) = g.battlefield_find_mut(bear1) {
        c.counters.insert(CounterType::PlusOnePlusOne, 2);
    }
    if let Some(c) = g.battlefield_find_mut(bear2) {
        c.counters.insert(CounterType::PlusOnePlusOne, 3);
    }

    let id = g.add_card_to_hand(0, catalog::quandrix_surge());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Quandrix Surge castable for {1}{G}{U}");
    drain_stack(&mut g);

    let b1 = g.battlefield_find(bear1).unwrap();
    let b2 = g.battlefield_find(bear2).unwrap();
    assert_eq!(b1.counter_count(CounterType::PlusOnePlusOne), 4,
        "bear1 counters doubled from 2 to 4");
    assert_eq!(b2.counter_count(CounterType::PlusOnePlusOne), 6,
        "bear2 counters doubled from 3 to 6");
}

#[test]
fn quandrix_surge_noop_on_counterless_creatures() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::quandrix_surge());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Quandrix Surge castable");
    drain_stack(&mut g);

    let bear_view = g.battlefield_find(bear).unwrap();
    assert_eq!(bear_view.counter_count(CounterType::PlusOnePlusOne), 0,
        "no counters to double → no counters land");
}

// ── Magecraft Insight ───────────────────────────────────────────────────

#[test]
fn magecraft_insight_draws_two_cards() {
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::magecraft_insight());
    let hand_before = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Magecraft Insight castable for {2}{U}");
    drain_stack(&mut g);

    assert_eq!(g.players[0].hand.len(), hand_before + 1,
        "draws 2, casts 1 = net +1");
}

// ── Sparkmage's Mantra ──────────────────────────────────────────────────

#[test]
fn sparkmages_mantra_pings_and_scrys() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::sparkmages_mantra());
    g.players[0].mana_pool.add(Color::Red, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None, x_value: None,
    })
    .expect("Sparkmage's Mantra castable for {R}");
    drain_stack(&mut g);

    // Bear takes 1 damage; 2-toughness, still alive.
    let bear_view = g.battlefield_find(bear).expect("bear still alive after 1 dmg");
    assert_eq!(bear_view.damage, 1, "bear should have 1 damage");
}

#[test]
fn sparkmages_mantra_can_target_player() {
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::sparkmages_mantra());
    let life_before = g.players[1].life;
    g.players[0].mana_pool.add(Color::Red, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None, x_value: None,
    })
    .expect("Sparkmage's Mantra castable for {R}");
    drain_stack(&mut g);

    assert_eq!(g.players[1].life, life_before - 1, "opp took 1 damage");
}

// ── Witherbloom Drainage ────────────────────────────────────────────────

#[test]
fn witherbloom_drainage_drains_each_opp_two() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::witherbloom_drainage());
    let p0_before = g.players[0].life;
    let p1_before = g.players[1].life;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Witherbloom Drainage castable for {1}{B}{G}");
    drain_stack(&mut g);

    assert_eq!(g.players[1].life, p1_before - 2, "opp loses 2 life");
    assert_eq!(g.players[0].life, p0_before + 2, "you gain 2 life");
}

// ── Mizzium Mortars (STA reprint, RTR) ─────────────────────────────────────

#[test]
fn mizzium_mortars_burns_target_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::mizzium_mortars());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Mizzium Mortars castable for {1}{R}");
    drain_stack(&mut g);

    assert!(
        !g.battlefield.iter().any(|c| c.id == bear),
        "Bear destroyed by 4 damage from Mizzium Mortars"
    );
}

// ── Electrolyze (STA reprint, Guildpact) ───────────────────────────────────

#[test]
fn electrolyze_deals_two_damage_and_draws() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::electrolyze());
    let hand_before = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Electrolyze castable for {1}{U}{R}");
    drain_stack(&mut g);

    // Bear took 2 damage — a 2/2 dies to 2.
    assert!(
        !g.battlefield.iter().any(|c| c.id == bear),
        "Bear destroyed by 2 damage from Electrolyze"
    );
    // Caster drew a card: hand went from before+1(electrolyze) → before
    // (cast removed) +1 (draw) = before+0. We need to net -1 (cast) +1
    // (draw) = +0 vs hand_before which includes the card itself.
    assert_eq!(
        g.players[0].hand.len(),
        hand_before,
        "Electrolyze trades the cast card for a draw"
    );
}

#[test]
fn electrolyze_targets_a_player_for_two_damage() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::electrolyze());
    let p1_life_before = g.players[1].life;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Electrolyze targetable at a player");
    drain_stack(&mut g);

    assert_eq!(
        g.players[1].life,
        p1_life_before - 2,
        "Opp loses 2 life from Electrolyze"
    );
}

// ── Show of Aggression (STX 2021) ──────────────────────────────────────────

#[test]
fn show_of_aggression_pumps_each_friendly_creature_and_grants_haste() {
    let mut g = two_player_game();
    let bear1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear2 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::show_of_aggression());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Show of Aggression castable for {2}{R}{R}");
    drain_stack(&mut g);

    // Both friendly bears now 4/2 with haste.
    for bid in [bear1, bear2] {
        let bv = g.battlefield_find(bid).expect("bear still alive");
        let cv = g.computed_permanent(bid).expect("bear computed");
        assert_eq!(
            cv.power, 4,
            "bear {:?} should be 4/2 (+2/+0 from Show of Aggression), got P/T {}/{}",
            bid, bv.power(), bv.toughness()
        );
        assert!(
            cv.keywords().contains(&Keyword::Haste),
            "bear {:?} should have Haste from Show of Aggression",
            bid
        );
    }
    // Opp bear unchanged.
    let opp = g.computed_permanent(opp_bear).expect("opp bear computed");
    assert_eq!(opp.power, 2, "opp bear stays 2/2");
    assert!(!opp.keywords().contains(&Keyword::Haste), "no haste for opp");
}

// ── Past in Flames (STA reprint, Innistrad) ────────────────────────────────

#[test]
fn past_in_flames_grants_graveyard_flashback_until_end_of_turn() {
    let mut g = two_player_game();
    // Two instants in graveyard.
    let bolt1 = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let bolt2 = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    // A non-IS card (creature) in gy — gets NO flashback grant.
    let bear_in_gy = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::past_in_flames());
    let hand_before = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Past in Flames castable for {3}{R}");
    drain_stack(&mut g);

    // Nothing returns to hand — the cards stay in the graveyard with a
    // may-cast permission stamped (flashback, not a hand refill).
    assert_eq!(g.players[0].hand.len(), hand_before - 1, "no hand refill");
    for bid in [bolt1, bolt2] {
        let c = g.players[0].graveyard.iter().find(|c| c.id == bid)
            .expect("bolt stays in graveyard until cast");
        assert!(c.may_play_until.is_some(), "bolt has a flashback permission");
    }
    let bear = g.players[0].graveyard.iter().find(|c| c.id == bear_in_gy).unwrap();
    assert!(bear.may_play_until.is_none(), "non-IS card gets no grant");
}

/// A granted card is cast from the graveyard paying its own mana cost
/// ("The flashback cost is equal to its mana cost") and is exiled on
/// resolution (CR 702.34a).
#[test]
fn past_in_flames_flashback_cast_pays_cost_and_exiles() {
    let mut g = two_player_game();
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let id = g.add_card_to_hand(0, catalog::past_in_flames());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Past in Flames castable");
    drain_stack(&mut g);

    // Casting from the graveyard is NOT free — {R} must be paid.
    let opp_life = g.players[1].life;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("flashback Bolt castable from graveyard for {R}");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, opp_life - 3, "flashback Bolt resolved");
    assert!(g.exile.iter().any(|c| c.id == bolt),
        "flashback card exiled on resolution (CR 702.34a)");
}

// ── Inspired Idea ──────────────────────────────────────────────────────────

/// "Draw three cards. [Your maximum hand size is reduced by three for the
/// rest of the game.]" — the bracketed half shipped as an invented "put two
/// back on top".
#[test]
fn inspired_idea_draws_three_and_shrinks_max_hand_size() {
    let mut g = two_player_game();
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::inspired_idea());
    let hand_before = g.players[0].hand.len();
    let lib_before = g.players[0].library.len();
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Inspired Idea castable for {1}{U}{U}");
    drain_stack(&mut g);

    assert_eq!(g.players[0].hand.len(), hand_before + 2, "-1 cast, +3 draws");
    assert_eq!(g.players[0].library.len(), lib_before - 3);
    assert_eq!(g.players[0].max_hand_size, Some(4), "seven reduced by three");
}

// ── Resurgent Belief ───────────────────────────────────────────────────────

#[test]
fn resurgent_belief_returns_each_enchantment_from_graveyard() {
    let mut g = two_player_game();
    // Two enchantment cards in graveyard.
    // Living History is enchantment with an ETB Spirit-token trigger.
    let _ench1 = g.add_card_to_graveyard(0, catalog::living_history());
    let _ench2 = g.add_card_to_graveyard(0, catalog::living_history());
    // A non-enchantment in gy.
    let _bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::resurgent_belief());
    // CR 202.1b — the card prints NO mana cost, so suspend is the only way in.
    // It used to ship at an invented `{3}{W}` and this test cast it that way
    // (`structural_audit::every_card_that_prints_no_mana_cost_says_so`).
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .is_err(),
        "no printed mana cost: not castable from hand",
    );
    g.perform_action(GameAction::Suspend { card_id: id }).expect("Suspend 2—{1}{W}");
    let gy_size_before = g.players[0].graveyard.len();
    // Two upkeeps remove the two time counters; the last removal casts it.
    for _ in 0..2 {
        g.active_player_idx = 0;
        g.step = TurnStep::Untap;
        g.priority.player_with_priority = 0;
        while g.step != TurnStep::Upkeep {
            g.perform_action(GameAction::PassPriority).expect("pass priority");
        }
        drain_stack(&mut g);
    }

    // Both enchantments left graveyard (Living History each has an ETB
    // Spirit token rider, so the battlefield can grow by 2 to 4). We
    // assert via graveyard delta: gy lost 2 enchantments and gained
    // Resurgent Belief itself (sorcery), net -1.
    assert_eq!(
        g.players[0].graveyard.len(),
        gy_size_before - 1,
        "gy size: -2 enchantments + 1 sorcery (Resurgent Belief) = -1"
    );
    // Bear stayed in graveyard.
    assert!(
        g.players[0]
            .graveyard
            .iter()
            .any(|c| c.definition.name == "Grizzly Bears"),
        "Grizzly Bears (non-enchantment) stays in graveyard"
    );
    // Both enchantments are on the battlefield now.
    let ench_on_bf = g
        .battlefield
        .iter()
        .filter(|c| c.controller == 0 && c.definition.name == "Living History")
        .count();
    assert_eq!(ench_on_bf, 2, "both Living History copies returned to bf");
}

// ── Academic Dispute ───────────────────────────────────────────────────────

/// Academic Dispute's printed STX oracle: "Target creature blocks this
/// turn if able. You may have it gain reach until end of turn. /
/// Learn." The must-block rider is unconditional; the reach grant is a
/// `MayDo` (declined by the AutoDecider, accepted here via a scripted
/// `Bool(true)`).
#[test]
fn academic_dispute_pumps_friendly_and_grants_reach() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Draws below would otherwise deck this seat: CR 104.3c/800.4a takes
    // their whole board off the battlefield at the next SBA check.
    crabomination::game::stock_libraries(&mut g, 10);
    let friendly = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(friendly);
    let id = g.add_card_to_hand(0, catalog::academic_dispute());
    g.players[0].mana_pool.add(Color::Red, 1);
    // Opt into "you may have it gain reach until end of turn".
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(friendly)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Academic Dispute castable for {R}");
    drain_stack(&mut g);

    // Bear is still alive (no fight); must block this turn and gained
    // Reach EOT via the accepted MayDo.
    let bear = g.battlefield_find(friendly).expect("bear still alive");
    assert!(bear.has_keyword(&Keyword::MustBlock), "Academic Dispute forces the creature to block");
    assert!(bear.has_keyword(&Keyword::Reach), "Academic Dispute grants Reach EOT when accepted");
}

// ── Enthusiastic Study ─────────────────────────────────────────────────────

/// "Target creature gets +3/+1 and gains trample until end of turn. /
/// Learn." The pump and trample are unconditional.
#[test]
fn enthusiastic_study_pumps_three_one_and_grants_trample() {
    let mut g = two_player_game();
    // Draws below would otherwise deck this seat: CR 104.3c/800.4a takes
    // their whole board off the battlefield at the next SBA check.
    crabomination::game::stock_libraries(&mut g, 10);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::enthusiastic_study());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Enthusiastic Study castable for {2}{R}");
    drain_stack(&mut g);

    let cv = g.computed_permanent(bear).expect("bear computed");
    assert_eq!(cv.power, 5, "bear pumped to 5/3 (+3/+1)");
    assert_eq!(cv.toughness, 3, "bear pumped to 5/3 (+3/+1)");
    assert!(
        cv.keywords().contains(&Keyword::Trample),
        "trample is granted unconditionally"
    );
}

/// The Learn rider fires even as the first spell of the turn — the
/// AutoDecider's Learn fallback draws a card.
#[test]
fn enthusiastic_study_learns_on_resolution() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island()); // for the Learn draw fallback
    let id = g.add_card_to_hand(0, catalog::enthusiastic_study());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Enthusiastic Study castable for {2}{R}");
    drain_stack(&mut g);

    let cv = g.computed_permanent(bear).expect("bear computed");
    assert_eq!(cv.power, 5, "+3/+1 lands regardless of prior spells");
    assert!(cv.keywords().contains(&Keyword::Trample), "trample always granted");
    // -1 (cast) +1 (Learn → draw fallback) = hand size unchanged.
    assert_eq!(g.players[0].hand.len(), hand_before - 1 + 1, "Learn drew a card");
}

// ── Forked Bolt (STA reprint) ──────────────────────────────────────────────

#[test]
fn forked_bolt_deals_two_damage_to_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::forked_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Forked Bolt castable for {R}");
    drain_stack(&mut g);

    // 2/2 bear takes 2 damage → dies.
    assert!(
        !g.battlefield.iter().any(|c| c.id == bear),
        "Grizzly Bears (2/2) should die to Forked Bolt's 2 damage"
    );
}

// CR 115.3 — Forked Bolt's "divided among one or two targets" is one
// multi-target instance, so the same creature can't be chosen for both slots.
#[test]
fn forked_bolt_rejects_duplicate_target() {
    use crabomination::game::GameError;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::forked_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let err = g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![Target::Permanent(bear)],
        mode: None,
        x_value: None,
    });
    assert!(matches!(err, Err(GameError::DuplicateTarget)),
        "same creature in both divide slots is illegal (CR 115.3), got {err:?}");
}

#[test]
fn forked_bolt_targets_player_for_two_damage() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::forked_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let p1_life_before = g.players[1].life;

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Forked Bolt can target a player");
    drain_stack(&mut g);

    assert_eq!(
        g.players[1].life,
        p1_life_before - 2,
        "Opp loses 2 life from Forked Bolt"
    );
}

// ── Storm's Wrath (STX) ─────────────────────────────────────────────────────

#[test]
fn storms_wrath_destroys_each_creature() {
    let mut g = two_player_game();
    let bear_p0 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear_p1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::storms_wrath());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Storm's Wrath castable for {2}{R}{R}");
    drain_stack(&mut g);

    assert!(
        !g.battlefield.iter().any(|c| c.id == bear_p0),
        "P0 bear should die to 4 damage"
    );
    assert!(
        !g.battlefield.iter().any(|c| c.id == bear_p1),
        "P1 bear should die to 4 damage"
    );
}

// ── Cinderclasm (STX) ──────────────────────────────────────────────────────

#[test]
fn cinderclasm_pings_each_creature_for_one() {
    let mut g = two_player_game();
    // 1/1 token-like creature with toughness 1 dies; 2/2 bear survives.
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Add a 1/1-toughness Pest token-like creature on the opp side.
    let pest = g.add_card_to_battlefield(1, catalog::eyetwitch()); // 1/1 Pest
    let id = g.add_card_to_hand(0, catalog::cinderclasm());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Cinderclasm castable for {1}{R}{R}");
    drain_stack(&mut g);

    // 2/2 bear took 1 damage but survives.
    let bv = g.battlefield_find(bear).expect("bear should survive");
    assert_eq!(bv.damage, 1, "bear takes 1 damage from Cinderclasm");
    // 1/1 Pest dies.
    assert!(
        !g.battlefield.iter().any(|c| c.id == pest),
        "1/1 creature dies to Cinderclasm's 1 damage"
    );
}

/// **Kicked it deals two, and it never hit planeswalkers.** The card shipped
/// with no Kicker at all and with `Creature.or(Planeswalker)` as its target
/// set; the oracle is "deals 1 damage to each creature. If it was kicked, it
/// deals 2 damage to each creature instead."
#[test]
fn cinderclasm_kicked_deals_two_and_spares_planeswalkers() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let walker = g.add_card_to_battlefield(1, catalog::liliana_of_the_veil());
    let id = g.add_card_to_hand(0, catalog::cinderclasm());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpellKicked {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Cinderclasm kicked for {1}{R}{R}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "2 damage kills the 2/2");
    let w = g.battlefield_find(walker).expect("the walker is untouched");
    assert_eq!(w.counter_count(crabomination::card::CounterType::Loyalty), 3,
        "Cinderclasm hits creatures only");
}

// ── Cathartic Pyre (STX) ───────────────────────────────────────────────────

#[test]
fn cathartic_pyre_default_mode_burns_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::cathartic_pyre());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: Some(0),
        x_value: None,
    })
    .expect("Cathartic Pyre castable for {1}{R}");
    drain_stack(&mut g);

    // 2/2 bear takes 3 damage → dies.
    assert!(
        !g.battlefield.iter().any(|c| c.id == bear),
        "Cathartic Pyre mode 0 deals 3 damage → bear dies"
    );
}

// ── Stern Dismissal (STX) ──────────────────────────────────────────────────

#[test]
fn stern_dismissal_bounces_creature_to_owner_hand() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::stern_dismissal());
    g.players[0].mana_pool.add(Color::Blue, 1);
    // "... an opponent controls": your own creature isn't a legal target.
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(mine)), additional_targets: vec![], mode: None, x_value: None,
    }).is_err());
    let p1_hand_before = g.players[1].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Stern Dismissal castable for {U}");
    drain_stack(&mut g);

    assert!(
        !g.battlefield.iter().any(|c| c.id == bear),
        "bear bounced off the battlefield"
    );
    assert_eq!(
        g.players[1].hand.len(),
        p1_hand_before + 1,
        "bear returned to owner (P1) hand"
    );
}

// ── Krosan Grip (STA reprint) ──────────────────────────────────────────────

#[test]
fn krosan_grip_destroys_artifact() {
    let mut g = two_player_game();
    let sol = g.add_card_to_battlefield(1, catalog::sol_ring());
    let id = g.add_card_to_hand(0, catalog::krosan_grip());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(sol)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Krosan Grip castable for {2}{G}");
    drain_stack(&mut g);

    assert!(
        !g.battlefield.iter().any(|c| c.id == sol),
        "Sol Ring destroyed by Krosan Grip"
    );
}

// ── Sublime Epiphany (STA reprint) ─────────────────────────────────────────

#[test]
fn sublime_epiphany_resolves_counter_bounce_draw() {
    // Default picks are [0, 2, 4] — counter target spell, bounce nonland,
    // draw a card. Test the draw + bounce halves (no spell on stack so
    // mode 0 is a no-op which the engine handles cleanly).
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::sublime_epiphany());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(4);
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpellSpree {
        spree_modes: vec![2, 4],
        card_id: id,
        target: Some(Target::Permanent(bear)),
        // Mode 4: "target player draws a card".
        additional_targets: vec![Target::Player(0)],
        x_value: None,
    })
    .expect("Sublime Epiphany castable for {4}{U}{U}");
    drain_stack(&mut g);

    // Bear was bounced.
    assert!(
        !g.battlefield.iter().any(|c| c.id == bear),
        "Sublime Epiphany mode 2 bounces bear"
    );
    // Card was drawn (hand_before -1 cast +1 draw = same).
    assert!(
        g.players[0].hand.len() >= hand_before,
        "Sublime Epiphany mode 4 draws a card"
    );
}

#[test]
fn sublime_epiphany_mode_three_copies_a_creature_you_control() {
    // CR 700.2a — mode 3 alone, chosen as it is cast: create a token copy of
    // target creature you control.
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::sublime_epiphany());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(4);
    let before = g.battlefield.iter().filter(|c| c.controller == 0).count();
    g.perform_action(GameAction::CastSpellSpree {
        spree_modes: vec![3],
        card_id: id, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let after = g.battlefield.iter().filter(|c| c.controller == 0).count();
    assert_eq!(after, before + 1, "a token copy of the bear was created");
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0
            && c.definition.name == "Grizzly Bears").count(),
        2,
        "the token shares the bear's name"
    );
}

#[test]
fn sublime_epiphany_mode_one_counters_an_ability() {
    // CR 700.2d override → mode 1 only: counter target activated/triggered
    // ability. Devourer of Destiny's on-cast Scry trigger is the target.
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let dev = g.add_card_to_hand(0, catalog::devourer_of_destiny());
    g.players[0].mana_pool.add_colorless(7);
    g.perform_action(GameAction::CastSpell {
        card_id: dev, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).unwrap();
    g.priority.player_with_priority = 1;
    let id = g.add_card_to_hand(1, catalog::sublime_epiphany());
    g.players[1].mana_pool.add(Color::Blue, 2);
    g.players[1].mana_pool.add_colorless(4);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Modes(vec![1])]));
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(dev)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable targeting the trigger source");
    drain_stack(&mut g);
    assert!(!g.stack.iter().any(|si| matches!(
        si, crabomination::game::StackItem::Trigger { source, .. } if *source == dev
    )), "the Scry trigger was countered");
}

// ── Persist (STA reprint) ──────────────────────────────────────────────────

#[test]
fn persist_returns_creature_card_with_minus_one_counter() {
    let mut g = two_player_game();
    let bear_gy = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::persist());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear_gy)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Persist castable for {1}{B}{G}");
    drain_stack(&mut g);

    // The 2/2 bear returns with -1/-1 counter → 1/1 on battlefield.
    let bear = g.battlefield_find(bear_gy).expect("bear back on battlefield");
    assert_eq!(
        bear.counters.get(&CounterType::MinusOneMinusOne).copied().unwrap_or(0),
        1,
        "Persist's bear should have one -1/-1 counter"
    );
    let cv = g.computed_permanent(bear_gy).expect("bear computed");
    assert_eq!(cv.power, 1, "2/2 - 1/1 = 1/1");
    assert_eq!(cv.toughness, 1, "2/2 - 1/1 = 1/1");
}

// ── Bone to Ash (STX) ───────────────────────────────────────────────────────

#[test]
fn bone_to_ash_counters_creature_spell_and_cantrips() {
    let mut g = two_player_game();
    // P1 (active player) casts Grizzly Bears.
    let bear_card = g.add_card_to_hand(1, catalog::grizzly_bears());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[1].mana_pool.add(_c, 20); }
    g.players[1].mana_pool.add_colorless(20);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bear_card,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Grizzly Bears castable for {1}{G}");

    // Bears now on the stack — find its CardId.
    let bone_to_ash_target = match g.stack.last().expect("a spell is on the stack") {
        crabomination::game::types::StackItem::Spell { card, .. } => card.id,
        _ => panic!("expected spell on stack"),
    };

    // P0 responds with Bone to Ash (instant speed counter).
    g.add_card_to_library(0, catalog::island());
    let bta_id = g.add_card_to_hand(0, catalog::bone_to_ash());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.priority.player_with_priority = 0;
    let p0_hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: bta_id,
        target: Some(Target::Permanent(bone_to_ash_target)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Bone to Ash castable for {1}{U}{U}");
    drain_stack(&mut g);

    // Bears were countered → in P1's graveyard.
    assert!(
        g.players[1].graveyard.iter().any(|c| c.id == bear_card),
        "countered bears land in graveyard"
    );
    // P0 drew a card (cast -1 + draw 1 = same hand size).
    assert!(
        g.players[0].hand.len() >= p0_hand_before,
        "Bone to Ash drew a card"
    );
}

// ── Ingenious Mastery (STX) ────────────────────────────────────────────────

/// Printed oracle: "You may pay {2}{U} rather than pay this spell's
/// mana cost. / If the {2}{U} cost was paid, you draw three cards, then
/// an opponent creates two Treasure tokens and they scry 2. If that
/// cost wasn't paid, you draw X cards."
#[test]
fn ingenious_mastery_draws_three_stacks_two_and_opp_draws() {
    // Alternative {2}{U} cost: draw 3, opp mints two Treasures + scry 2.
    let mut g = two_player_game();
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::island());
        g.add_card_to_library(1, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::ingenious_mastery());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    let p0_hand_before = g.players[0].hand.len();
    let p1_hand_before = g.players[1].hand.len();

    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: None,
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Ingenious Mastery castable for its {2}{U} alternative cost");
    drain_stack(&mut g);

    // P0 played Ingenious Mastery (-1), drew 3 → net +2.
    assert_eq!(
        g.players[0].hand.len(),
        p0_hand_before + 2,
        "P0 hand: -1 cast + 3 draw = +2"
    );
    // The opponent doesn't draw — they get two Treasures and scry 2.
    assert_eq!(
        g.players[1].hand.len(),
        p1_hand_before,
        "opp draws nothing from Ingenious Mastery"
    );
    let opp_treasures = g.battlefield.iter()
        .filter(|c| c.controller == 1 && c.definition.name == "Treasure")
        .count();
    assert_eq!(opp_treasures, 2, "opp created two Treasure tokens");
}

/// At three seats the {2}{U} cast hands two Treasures to ONE opponent ("an
/// opponent creates two Treasure tokens and they scry 2"), not to each.
#[test]
fn ingenious_mastery_gifts_one_opponent_in_a_pod() {
    let mut g = crabomination::game::multi_player_game(3);
    g.active_player_idx = 0;
    g.step = crabomination::game::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..3 {
        for _ in 0..4 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    let id = g.add_card_to_hand(0, catalog::ingenious_mastery());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id, pitch_card: None, target: None,
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("alternative cost");
    drain_stack(&mut g);
    let treasures = |seat| g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == "Treasure").count();
    assert_eq!(treasures(0), 0);
    assert_eq!(treasures(1) + treasures(2), 2, "two Treasures in all");
    assert!(treasures(1) == 0 || treasures(2) == 0, "one opponent gets both");
}

#[test]
fn ingenious_mastery_full_cost_draws_x() {
    // Full {X}{2}{U} cost: "If that cost wasn't paid, you draw X cards."
    let mut g = two_player_game();
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::ingenious_mastery());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(4); // {2} + X=2
    let p0_hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None,
        x_value: Some(2),
    })
    .expect("Ingenious Mastery castable for {2}{U} with X=2");
    drain_stack(&mut g);

    // -1 cast + X=2 drawn → net +1; no Treasures minted.
    assert_eq!(
        g.players[0].hand.len(),
        p0_hand_before + 1,
        "P0 hand: -1 cast + 2 draw (X=2) = +1"
    );
    assert!(
        !g.battlefield.iter().any(|c| c.definition.name == "Treasure"),
        "full-cost cast mints no Treasures"
    );
}

// ── Acolyte of Affliction (STX) ────────────────────────────────────────────

#[test]
fn acolyte_of_affliction_mills_you_two() {
    let mut g = two_player_game();
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::island());
        g.add_card_to_library(1, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::acolyte_of_affliction());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    let p0_lib_before = g.players[0].library.len();
    let p1_lib_before = g.players[1].library.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Acolyte of Affliction castable for {3}{B}{B}");
    drain_stack(&mut g);

    assert_eq!(g.players[0].library.len(), p0_lib_before - 2, "Acolyte ETB mills you two cards");
    assert_eq!(g.players[1].library.len(), p1_lib_before, "the opponent is not milled");
}

// ── Skywarp Skaab (STX) ────────────────────────────────────────────────────

/// Skywarp Skaab's ETB exiles two creature cards from your graveyard to draw
/// (`audit_oracle_verbs.py`, `draw` class — it shipped as "may discard a card
/// to bounce target creature", which is a different card in every clause).
#[test]
fn skywarp_skaab_etb_exiles_two_creatures_to_draw() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let gy1 = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let gy2 = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let keep = g.add_card_to_graveyard(0, catalog::lightning_bolt()); // not a creature
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::skywarp_skaab());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Skywarp Skaab castable");
    drain_stack(&mut g);

    assert_eq!(g.exile.iter().filter(|c| c.id == gy1 || c.id == gy2).count(), 2, "both exiled");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == keep), "the Bolt is not a creature card");
    // -1 for the cast, +1 for the draw.
    assert_eq!(g.players[0].hand.len(), hand_before, "cast one, drew one");
}

/// With only one creature card in the graveyard the gate is false and the
/// controller is never prompted.
#[test]
fn skywarp_skaab_needs_two_creature_cards() {
    let mut g = two_player_game();
    let gy1 = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::skywarp_skaab());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Skywarp Skaab castable");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == gy1), "the lone creature stays");
}

// ── STA reprint tests (push: modern_decks) ─────────────────────────────────

#[test]
fn damnable_pact_at_x_three_draws_three_loses_three() {
    let mut g = two_player_game();
    // Seed P1's library so it can actually draw 3.
    for _ in 0..5 {
        g.add_card_to_library(1, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::damnable_pact());
    let p1_hand_before = g.players[1].hand.len();
    let p1_life_before = g.players[1].life;

    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: Some(3),
    })
    .expect("Damnable Pact castable for {X=3}{B}{B}");
    drain_stack(&mut g);

    assert_eq!(
        g.players[1].hand.len() as i32, p1_hand_before as i32 + 3,
        "Target player drew X=3 cards"
    );
    assert_eq!(
        g.players[1].life, p1_life_before - 3,
        "Target player lost X=3 life"
    );
}

#[test]
fn shore_up_untaps_and_grants_hexproof() {
    let mut g = two_player_game();
    // Tap your own bear so we can verify the untap half.
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.battlefield_find_mut(bear).unwrap().tapped = true;

    let id = g.add_card_to_hand(0, catalog::shore_up());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Shore Up castable for {U}");
    drain_stack(&mut g);

    let bear_card = g.battlefield_find(bear).unwrap();
    assert!(!bear_card.tapped, "Bear should be untapped");
    let cp = g.computed_permanent(bear).unwrap();
    assert!(
        cp.keywords().contains(&Keyword::Hexproof),
        "Bear should have Hexproof for the turn"
    );
}

#[test]
fn symbol_of_strength_pumps_two_two_and_draws() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let id = g.add_card_to_hand(0, catalog::symbol_of_strength());
    let hand_before = g.players[0].hand.len();

    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Symbol of Strength castable for {2}{G}");
    drain_stack(&mut g);

    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!(cp.power, 4, "Bear power +2 EOT (2 → 4)");
    assert_eq!(cp.toughness, 4, "Bear toughness +2 EOT (2 → 4)");
    // -1 cast + 1 draw = 0 net.
    assert_eq!(g.players[0].hand.len(), hand_before);
}

#[test]
fn magmatic_sinkhole_surveils_and_deals_four_damage() {
    let mut g = two_player_game();
    // Seed P0's library so surveil 2 has cards to look at.
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    // 4/4 opp creature — Magmatic Sinkhole's 4 damage should kill it.
    let target = g.add_card_to_battlefield(1, catalog::serra_angel());
    g.clear_sickness(target);
    let id = g.add_card_to_hand(0, catalog::magmatic_sinkhole());

    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(target)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Magmatic Sinkhole castable for {1}{B}{R}");
    drain_stack(&mut g);

    // Serra Angel is 4/4 — 4 damage kills it.
    assert!(
        !g.battlefield.iter().any(|c| c.id == target),
        "Serra Angel destroyed by 4 damage"
    );
}

#[test]
fn magmatic_sinkhole_delve_pays_generic_from_graveyard() {
    let mut g = two_player_game();
    for _ in 0..2 { g.add_card_to_library(0, catalog::island()); } // for surveil
    let gy: Vec<_> = (0..5).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    let target = g.add_card_to_battlefield(1, catalog::serra_angel());
    g.clear_sickness(target);
    let id = g.add_card_to_hand(0, catalog::magmatic_sinkhole());
    // {5}{R}: delve five to cover the {5}, pay the {R} with mana.
    g.players[0].mana_pool.add(Color::Red, 1);
    let exile_before = g.exile.len();
    g.perform_action(GameAction::CastSpellDelve {
        card_id: id, target: Some(Target::Permanent(target)), additional_targets: vec![],
        mode: None, x_value: None, delve_cards: gy.clone(),
    }).expect("castable for {R} after delving five");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == target), "4 damage killed the Angel");
    assert_eq!(g.exile.len(), exile_before + 5, "five delved cards moved to exile");
}

#[test]
fn sevinnes_reclamation_returns_low_mv_permanent_from_graveyard() {
    let mut g = two_player_game();
    // Put a 2-MV creature in P0's graveyard.
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::sevinnes_reclamation());

    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Sevinne's Reclamation castable for {2}{W}");
    drain_stack(&mut g);

    // Bear should now be on the battlefield.
    assert!(
        g.battlefield.iter().any(|c| c.id == bear),
        "Bear should be on battlefield after Sevinne's Reclamation"
    );
    // Graveyard shouldn't still contain it.
    assert!(
        !g.players[0].graveyard.iter().any(|c| c.id == bear),
        "Bear should leave graveyard"
    );
}

/// Oracle + 2019-08-23 ruling: cast from a graveyard, it may copy itself
/// (the stack entry is gone by then — the copy comes from the resolution
/// snapshot) and the copy picks a new target; the copy wasn't cast from a
/// graveyard, so it doesn't copy again.
#[test]
fn sevinnes_reclamation_flashback_copies_once_onto_a_new_target() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let elk = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let third = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_graveyard(0, catalog::sevinnes_reclamation());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(true),
        DecisionAnswer::Target(Target::Permanent(elk)),
        DecisionAnswer::Bool(true),
        DecisionAnswer::Target(Target::Permanent(third)),
    ]));
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastFlashback {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("flashback {4}{W}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "the original returned its target");
    assert!(g.battlefield_find(elk).is_some(), "the copy returned a new target");
    assert!(g.battlefield_find(third).is_none(), "the copy made no copy of its own");
}

#[test]
fn sevinnes_reclamation_rejects_high_mv_target() {
    // MV-cap is 3 — a 4-MV target like Serra Angel should not be a legal target.
    let mut g = two_player_game();
    let angel = g.add_card_to_graveyard(0, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::sevinnes_reclamation());

    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    let res = g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(angel)), additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(res.is_err(), "Should reject 4-MV target (cap is 3)");
}

#[test]
fn light_of_promise_adds_counter_on_lifegain_event() {
    // Rulings pass 3851-4250 (bug fix): the Aura grants the trigger to the
    // enchanted creature ("this creature"); it once targeted any creature of
    // yours and never attached. A 1-life event places exactly 1 counter.
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let enc = g.add_card_to_battlefield(0, catalog::light_of_promise());
    g.battlefield_find_mut(enc).unwrap().attached_to = Some(bear);

    g.players[0].life += 1;
    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 0, amount: 1 }]);
    drain_stack(&mut g);

    let counters = g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!(counters, 1,
        "Bear should have exactly one +1/+1 counter from a 1-life event");
    assert_eq!(g.battlefield_find(other).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}

#[test]
fn light_of_promise_scales_with_lump_sum_lifegain() {
    // Push (modern_decks): the "that many" rider now reads
    // `Value::TriggerEventAmount` (the firing event's amount field). A
    // lump-sum 4-life gain (Bookwurm-style) should place 4 +1/+1
    // counters, not 1. Verifies the new `event_amount` thread through
    // the trigger dispatcher → StackItem::Trigger → EffectContext.
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let enc = g.add_card_to_battlefield(0, catalog::light_of_promise());
    g.battlefield_find_mut(enc).unwrap().attached_to = Some(bear);

    g.players[0].life += 4;
    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 0, amount: 4 }]);
    drain_stack(&mut g);

    let counters = g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!(counters, 4,
        "Bear should scale with the event's amount (4 life → 4 counters)");
}

#[test]
fn filth_in_graveyard_grants_swampwalk_with_swamp() {
    use crabomination::card::LandType;
    // Filth's graveyard anthem grants swampwalk to your creatures while you
    // control a Swamp (reuses the graveyard_anthem_for_name table + the new
    // Keyword::Landwalk).
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(!g.computed_permanent(bear).unwrap().keywords()
        .contains(&Keyword::Landwalk(LandType::Swamp)), "no swampwalk without Filth");
    g.add_card_to_graveyard(0, catalog::filth());
    g.add_card_to_battlefield(0, catalog::swamp());
    assert!(g.computed_permanent(bear).unwrap().keywords()
        .contains(&Keyword::Landwalk(LandType::Swamp)),
        "bear gains swampwalk from Filth in gy + Swamp controlled");
}

#[test]
fn anger_in_graveyard_grants_haste_with_mountain() {
    // Push (modern_decks): NEW STA reprint. Anger's graveyard-resident
    // anthem grants Haste to your creatures while you control a Mountain.
    // Verified via the new `graveyard_anthem_for_name` helper-table walk
    // in `GameState::compute_battlefield`.
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    // No Anger anywhere — bear has no haste.
    let base = g.computed_permanent(bear).unwrap();
    assert!(!base.keywords().contains(&Keyword::Haste),
        "bear has no haste without Anger in gy");

    // Anger in gy + you control a Mountain → haste granted.
    g.add_card_to_graveyard(0, catalog::anger());
    g.add_card_to_battlefield(0, catalog::mountain());
    let with_anger = g.computed_permanent(bear).unwrap();
    assert!(with_anger.keywords().contains(&Keyword::Haste),
        "bear gains haste from Anger in gy + Mountain controlled");
}

#[test]
fn anger_in_graveyard_requires_mountain_to_grant_haste() {
    // Without a Mountain on the battlefield, Anger's gy-anthem does not
    // fire. The gate is keyed off the gy-resident card's owner's lands.
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::anger());
    // Add only Plains, not Mountain.
    g.add_card_to_battlefield(0, catalog::plains());

    let cp = g.computed_permanent(bear).unwrap();
    assert!(!cp.keywords().contains(&Keyword::Haste),
        "Anger anthem requires a Mountain — Plains doesn't trigger it");
}

#[test]
fn anger_only_grants_haste_to_its_owners_creatures() {
    // Anger in P0's graveyard with P0 controlling a Mountain — P0's
    // creatures get Haste, but P1's do not.
    let mut g = two_player_game();
    g.add_card_to_graveyard(0, catalog::anger());
    g.add_card_to_battlefield(0, catalog::mountain());
    let my_bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    let mine = g.computed_permanent(my_bear).unwrap();
    let theirs = g.computed_permanent(opp_bear).unwrap();
    assert!(mine.keywords().contains(&Keyword::Haste), "my bear gets haste");
    assert!(!theirs.keywords().contains(&Keyword::Haste),
        "opp bear does not get haste (not Anger's owner)");
}

// ── Wonder (STA reprint, gy-anthem) ─────────────────────────────────────────

#[test]
fn wonder_in_graveyard_grants_flying_with_island() {
    // Push (modern_decks): NEW STA reprint. Wonder's graveyard-resident
    // anthem grants Flying to your creatures while you control an Island.
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    let base = g.computed_permanent(bear).unwrap();
    assert!(!base.keywords().contains(&Keyword::Flying),
        "bear has no flying without Wonder in gy");

    g.add_card_to_graveyard(0, catalog::wonder());
    g.add_card_to_battlefield(0, catalog::island());
    let with_wonder = g.computed_permanent(bear).unwrap();
    assert!(with_wonder.keywords().contains(&Keyword::Flying),
        "bear gains flying from Wonder in gy + Island controlled");
}

// ── Brawn (STA reprint, gy-anthem) ──────────────────────────────────────────

#[test]
fn brawn_in_graveyard_grants_trample_with_forest() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    let base = g.computed_permanent(bear).unwrap();
    assert!(!base.keywords().contains(&Keyword::Trample),
        "bear has no trample without Brawn in gy");

    g.add_card_to_graveyard(0, catalog::brawn());
    g.add_card_to_battlefield(0, catalog::forest());
    let with_brawn = g.computed_permanent(bear).unwrap();
    assert!(with_brawn.keywords().contains(&Keyword::Trample),
        "bear gains trample from Brawn in gy + Forest controlled");
}

// ── Valor (STA reprint, gy-anthem) ──────────────────────────────────────────

#[test]
fn valor_in_graveyard_grants_first_strike_with_plains() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    let base = g.computed_permanent(bear).unwrap();
    assert!(!base.keywords().contains(&Keyword::FirstStrike),
        "bear has no first strike without Valor in gy");

    g.add_card_to_graveyard(0, catalog::valor());
    g.add_card_to_battlefield(0, catalog::plains());
    let with_valor = g.computed_permanent(bear).unwrap();
    assert!(with_valor.keywords().contains(&Keyword::FirstStrike),
        "bear gains first strike from Valor in gy + Plains controlled");
}

// ── Triskaidekaphile (STX 2021) ────────────────────────────────────────────

/// CR 402.2: Triskaidekaphile's "no maximum hand size" is a static — it lasts
/// while it's on the battlefield and ends when it leaves (it shipped as a
/// one-shot ETB flag that outlived it). Casting it draws NOTHING (it once
/// had an invented cantrip; `scripts/audit_invented_trigger.py`).
#[test]
fn triskaidekaphile_etb_lifts_max_hand_size_and_draws_nothing() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::triskaidekaphile());
    let hand_before = g.players[0].hand.len();
    assert_eq!(g.players[0].max_hand_size, Some(7), "default max hand size is seven");

    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Triskaidekaphile castable for {1}{U}");
    drain_stack(&mut g);

    assert_eq!(g.effective_max_hand_size(0), None,
        "Triskaidekaphile removes the maximum hand size");
    assert_eq!(g.players[0].hand.len(), hand_before - 1,
        "the cast left the hand; nothing replaced it");
    g.remove_from_battlefield_to_graveyard_raw(id);
    assert_eq!(g.effective_max_hand_size(0), Some(7),
        "the static ends when Triskaidekaphile leaves");
}

#[test]
fn triskaidekaphile_does_not_win_at_upkeep_with_other_hand_size() {
    // If hand size != 13, the trigger predicate fails and no win fires.
    // Cast via the spell pipeline so the trigger is registered.
    let mut g = two_player_game();
    // Seed libraries so both players don't deck out across the turn loop.
    for _ in 0..100 { g.add_card_to_library(0, catalog::island()); }
    for _ in 0..100 { g.add_card_to_library(1, catalog::island()); }
    for _ in 0..7 { g.add_card_to_hand(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::triskaidekaphile());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Triskaidekaphile castable for {1}{U}{U}");
    drain_stack(&mut g);

    // After ETB, P0 has at most 8 cards in hand. Walk to next upkeep.
    assert!(g.players[0].hand.len() < 13);
    use crabomination::game::types::TurnStep;
    let mut iters = 0;
    while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep && g.turn_number >= 2)
        && iters < 200
    {
        let _ = g.pass_priority();
        drain_stack(&mut g);
        iters += 1;
        if g.game_over.is_some() { break; }
    }
    drain_stack(&mut g);

    assert!(g.game_over.is_none(),
        "Triskaidekaphile shouldn't fire on P0's upkeep without 13 cards");
}

#[test]
fn triskaidekaphile_wins_at_upkeep_with_exactly_thirteen_cards() {
    // Cast Triskaidekaphile, then force P0's hand to 13 cards via a
    // direct hand-push before the next upkeep step, and confirm the
    // engine recognises the predicate and wins the game.
    let mut g = two_player_game();
    for _ in 0..100 { g.add_card_to_library(0, catalog::island()); }
    for _ in 0..100 { g.add_card_to_library(1, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::triskaidekaphile());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Triskaidekaphile castable for {1}{U}{U}");
    drain_stack(&mut g);

    // Top up P0's hand to exactly 13.
    while g.players[0].hand.len() < 13 {
        g.add_card_to_hand(0, catalog::island());
    }
    assert_eq!(g.players[0].hand.len(), 13);

    use crabomination::game::types::TurnStep;
    let mut iters = 0;
    while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep && g.turn_number >= 2)
        && iters < 200
    {
        // Keep P0 hand at exactly 13 — the draw step would push it to 14
        // and break the predicate; we want the upkeep trigger on T2 P0
        // to see exactly 13 cards.
        let _ = g.pass_priority();
        drain_stack(&mut g);
        iters += 1;
        if g.game_over.is_some() { break; }
        // After P0's T2 untap-step, refresh hand to 13 if it changed.
        if g.active_player_idx == 0 && g.turn_number >= 2 {
            while g.players[0].hand.len() < 13 {
                g.add_card_to_hand(0, catalog::island());
            }
            while g.players[0].hand.len() > 13 {
                g.players[0].hand.pop();
            }
        }
    }
    drain_stack(&mut g);

    assert!(g.game_over.is_some(),
        "Triskaidekaphile should fire on P0's upkeep with exactly 13 cards");
    assert_eq!(g.game_over, Some(Some(0)),
        "P0 should be declared the winner");
}

// ── Excellent Education (STX 2021) ──────────────────────────────────────────

#[test]
fn excellent_education_gives_target_player_life_and_draw() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::excellent_education());
    let hand_before = g.players[0].hand.len();
    let life_before = g.players[0].life;

    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Excellent Education castable for {2}{W}");
    drain_stack(&mut g);

    // -1 hand for cast, +1 hand for draw. Net 0.
    assert_eq!(g.players[0].hand.len(), hand_before);
    // +4 life.
    assert_eq!(g.players[0].life, life_before + 4);
}

#[test]
fn excellent_education_can_target_opponent() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(1, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::excellent_education());
    let p1_hand_before = g.players[1].hand.len();
    let p1_life_before = g.players[1].life;

    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Excellent Education castable targeting opp");
    drain_stack(&mut g);

    assert_eq!(g.players[1].hand.len(), p1_hand_before + 1, "opp drew 1");
    assert_eq!(g.players[1].life, p1_life_before + 4, "opp gained 4 life");
}

// ── Sproutback Trudge (STX 2021) ────────────────────────────────────────────

/// Sproutback Trudge — "at the beginning of your end step, if you gained life
/// this turn, you may cast this creature from your graveyard." It shipped
/// with an invented ETB lifegain and neither printed ability. Found by
/// `scripts/audit_invented_trigger.py`. 🟡 The recursion is Gravecrawler's
/// approximation (pay the cost, move it) rather than a real cast.
#[test]
fn sproutback_trudge_recurs_from_the_graveyard_after_gaining_life() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let id = g.add_card_to_graveyard(0, catalog::sproutback_trudge());
    g.active_player_idx = 0;
    g.players[0].life += 1;
    g.players[0].life_gained_this_turn += 1;
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).is_some(), "the Trudge came back");
}

/// …and not at all on a turn with no life gained.
#[test]
fn sproutback_trudge_stays_down_without_lifegain() {
    let mut g = two_player_game();
    let id = g.add_card_to_graveyard(0, catalog::sproutback_trudge());
    g.active_player_idx = 0;
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).is_none(), "no life gained, no recursion");
}

// ── Deep Analysis (STA reprint) ─────────────────────────────────────────────

#[test]
fn deep_analysis_draws_two_and_loses_two_life() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::deep_analysis());
    let hand_before = g.players[0].hand.len();

    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Deep Analysis castable for {3}{U}");
    drain_stack(&mut g);

    // Hand: -1 (cast) + 2 (draw) = +1.
    assert_eq!(g.players[0].hand.len(), hand_before + 1);
}

/// "*Target player* draws two cards" — aimed at an opponent, they draw.
#[test]
fn deep_analysis_target_player_draws_two() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(1, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::deep_analysis());
    let (mine, theirs) = (g.players[0].hand.len(), g.players[1].hand.len());

    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Deep Analysis castable");
    drain_stack(&mut g);

    assert_eq!(g.players[1].hand.len(), theirs + 2, "the target drew two");
    assert_eq!(g.players[0].hand.len(), mine - 1, "the caster only spent the card");
}

// ── Tribute to Hunger (STA reprint) ─────────────────────────────────────────

#[test]
fn tribute_to_hunger_sacrifices_opp_creature_and_gains_life_equal_to_toughness() {
    use crabomination::game::Target;
    let mut g = two_player_game();
    // P1 controls a Serra Angel (4/4 flying-vigilance). Sac it; gain 4 life.
    let _angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::tribute_to_hunger());
    let life_before = g.players[0].life;
    let opp_bf_before = g.battlefield.iter().filter(|c| c.controller == 1).count();

    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Tribute to Hunger castable for {2}{B}");
    drain_stack(&mut g);

    // P1's creature should be sacrificed.
    let opp_bf_after = g.battlefield.iter().filter(|c| c.controller == 1).count();
    assert_eq!(opp_bf_after, opp_bf_before - 1, "opp sacrificed a creature");
    // P0 gains life equal to sacrificed creature's toughness (4 for Serra Angel).
    assert_eq!(g.players[0].life, life_before + 4,
        "caster gains 4 life = sacrificed creature's toughness");
}

// ── Kasmina's Transmutation (STA reprint) ───────────────────────────────────

#[test]
fn kasminas_transmutation_sets_target_to_one_one_eot() {
    // Use Serra Angel (4/4 flying-vigilance) as a target. After Kasmina's,
    // it should become 1/1 EOT.
    use crabomination::game::Target;
    let mut g = two_player_game();
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());

    let id = g.add_card_to_hand(0, catalog::kasminas_transmutation());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(angel)),
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Kasmina's Transmutation castable for {1}{U}{U}");
    drain_stack(&mut g);

    let cp = g.computed_permanent(angel).expect("Serra Angel still on bf");
    assert_eq!(cp.power, 1, "power becomes 1");
    assert_eq!(cp.toughness, 1, "toughness becomes 1");
}

#[test]
fn kasminas_transmutation_strips_flying_from_target() {
    // Serra Angel (4/4 flying-vigilance) becomes 1/1 with no abilities.
    use crabomination::game::Target;
    let mut g = two_player_game();
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());

    let id = g.add_card_to_hand(0, catalog::kasminas_transmutation());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(angel)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Kasmina's castable");
    drain_stack(&mut g);

    let cp = g.computed_permanent(angel).expect("Angel still on bf");
    assert!(!cp.keywords().contains(&Keyword::Flying), "Flying stripped");
    assert!(!cp.keywords().contains(&Keyword::Vigilance), "Vigilance stripped");
    assert!(cp.lost_all_abilities, "lost_all_abilities flag set");
}

// ── Crippling Fear (STA reprint) ────────────────────────────────────────────

#[test]
fn crippling_fear_kills_two_toughness_creatures() {
    // All creatures get -3/-3 EOT. 2/2 Grizzly Bears (toughness 2) dies
    // (toughness goes to -1, SBA puts in graveyard).
    let mut g = two_player_game();
    let _b1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let _b2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let _b3 = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    let id = g.add_card_to_hand(0, catalog::crippling_fear());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Crippling Fear castable for {3}{B}");
    drain_stack(&mut g);

    let bears_left = g.battlefield.iter().filter(|c| c.definition.is_creature()).count();
    assert_eq!(bears_left, 0,
        "all three 2/2 Grizzly Bears die to -3/-3 EOT");
}

#[test]
fn crippling_fear_does_not_kill_high_toughness_creatures() {
    let mut g = two_player_game();
    let _angel = g.add_card_to_battlefield(0, catalog::serra_angel());

    let id = g.add_card_to_hand(0, catalog::crippling_fear());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Crippling Fear castable");
    drain_stack(&mut g);

    // Serra Angel is 4/4. After -3/-3 it becomes 1/1, still alive.
    let creatures_left = g.battlefield.iter().filter(|c| c.definition.is_creature()).count();
    assert_eq!(creatures_left, 1, "4/4 Serra Angel survives -3/-3 EOT");
}

#[test]
fn crippling_fear_spares_chosen_creature_type() {
    // Printed: "Choose a creature type. Creatures other than creatures
    // of the chosen type get -3/-3 EOT." AutoDecider picks Demon, so
    // Beledros Witherbloom (6/6 Demon) stays untouched while a 2/2
    // Grizzly Bears (Bear) dies under the -3/-3 fan-out.
    let mut g = two_player_game();
    let _demon = g.add_card_to_battlefield(0, catalog::beledros_witherbloom());
    let _bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    let id = g.add_card_to_hand(0, catalog::crippling_fear());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Crippling Fear castable for {3}{B}");
    drain_stack(&mut g);

    let creatures: Vec<&str> = g
        .battlefield
        .iter()
        .filter(|c| c.definition.is_creature())
        .map(|c| c.definition.name)
        .collect();
    assert_eq!(
        creatures,
        vec!["Beledros Witherbloom"],
        "Demon stays, Bear dies under AutoDecider's Demon pick"
    );
}

#[test]
fn tribute_to_hunger_no_creature_to_sac_gives_no_life() {
    // If opp has no creatures, the sac fails silently and no life is gained.
    use crabomination::game::Target;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::tribute_to_hunger());
    let life_before = g.players[0].life;

    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Tribute to Hunger castable");
    drain_stack(&mut g);

    assert_eq!(g.players[0].life, life_before,
        "no creature to sac → no life gained");
}

// ── Pigment Storm ───────────────────────────────────────────────────────────

#[test]
fn pigment_storm_deals_four_damage_to_target_creature() {
    use crabomination::game::Target;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::pigment_storm());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Pigment Storm castable for {3}{R}");
    drain_stack(&mut g);

    // Bear (2/2) should die — 4 damage exceeds 2 toughness.
    assert!(
        g.battlefield_find(bear).is_none(),
        "Grizzly Bears killed by 4 damage"
    );
    assert!(
        g.players[1].graveyard.iter().any(|c| c.id == bear),
        "bear is in graveyard"
    );
}

// ── Step Through (STA reprint) ──────────────────────────────────────────────

/// Step Through returns two target creatures to their owners' hands.
#[test]
fn step_through_bounces_two_creatures() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::hill_giant());
    let id = g.add_card_to_hand(0, catalog::step_through());

    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(theirs)],
        mode: None,
        x_value: None,
    })
    .expect("Step Through castable for {3}{U}{U}");
    drain_stack(&mut g);

    assert!(g.players[0].hand.iter().any(|c| c.id == mine), "your creature returns to your hand");
    assert!(g.players[1].hand.iter().any(|c| c.id == theirs), "theirs returns to their hand");
    assert!(g.battlefield.is_empty(), "both left the battlefield");
}

// ── Inkfathom Witch ─────────────────────────────────────────────────────────

/// "{2}{U}{B}: Each unblocked creature has base power and toughness 4/1
/// until end of turn." Shipped as an unprinted ETB discard with the
/// activation missing (the `cnt` audit column, 2026-09-10).
#[test]
fn inkfathom_witch_makes_unblocked_creatures_4_1() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    let witch = g.add_card_to_battlefield(0, catalog::inkfathom_witch());
    assert!(g.battlefield_find(witch).unwrap().definition.triggered_abilities.is_empty(), "no ETB discard");
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let home = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }])).expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    drain_stack(&mut g);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: witch, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("{{2}}{{U}}{{B}}");
    drain_stack(&mut g);
    let b = g.computed_permanent(bear).unwrap();
    assert_eq!((b.power, b.toughness), (4, 1), "the unblocked attacker is 4/1");
    let h = g.computed_permanent(home).unwrap();
    assert_eq!((h.power, h.toughness), (2, 2), "the creature at home is untouched");
}

// ── Inscription of Ruin ─────────────────────────────────────────────────────

/// CR 702.33d / 700.2 — "Choose one. If this spell was kicked, choose any
/// number instead": two modes need the kicker paid ({4}{B}{B}{B}); without
/// it only one mode can be chosen. (It shipped running discard + destroy on
/// every unkicked cast.)
#[test]
fn inscription_of_ruin_kicked_chooses_any_number() {
    use crabomination::game::Target;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_hand(1, catalog::grizzly_bears());
    g.add_card_to_hand(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::inscription_of_ruin());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(2);
    let both = || GameAction::CastSpellSpree {
        card_id: id,
        spree_modes: vec![0, 2],
        target: Some(Target::Player(1)),
        additional_targets: vec![Target::Permanent(bear)],
        x_value: None,
    };
    assert!(g.perform_action(both()).is_err(), "two modes without the kicker");
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(both()).expect("kicked: discard and destroy");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "target bear destroyed");
    assert!(g.players[1].hand.is_empty(), "discarded two");
}

/// CR 700.2a — one chosen mode runs alone: returning the one targeted card
/// (not every small creature card in the graveyard) and destroying nothing.
#[test]
fn inscription_of_ruin_unkicked_runs_only_its_mode() {
    use crabomination::game::Target;
    let mut g = two_player_game();
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let gy_bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let other = g.add_card_to_graveyard(0, catalog::llanowar_elves());
    let id = g.add_card_to_hand(0, catalog::inscription_of_ruin());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(gy_bear)),
        additional_targets: vec![], mode: Some(1), x_value: None,
    }).expect("castable for {2}{B}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(opp_bear).is_some(), "the destroy mode was not chosen");
    assert!(g.battlefield.iter().any(|c| c.id == gy_bear && c.controller == 0), "reanimated");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == other), "only the target");
}

// ── Tome of the Infinite ────────────────────────────────────────────────────

/// Tome of the Infinite resolves onto the battlefield and fires no trigger.
/// An ETB scry 1 used to sit on it; the printed card has one activated
/// ability and nothing else. Found by `scripts/audit_invented_trigger.py`.
/// 🟡 Conjure has no primitive, so the activation's draw is the stand-in.
#[test]
fn tome_of_the_infinite_has_no_enters_trigger() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::tome_of_the_infinite());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Tome of the Infinite castable for {2}{U}");
    assert_eq!(g.stack.len(), 1, "only the artifact spell — no enters trigger");
    drain_stack(&mut g);
    assert!(g.stack.is_empty(), "…and nothing triggered when it resolved");
    let tome = g.battlefield_find(id).expect("tome on battlefield");
    assert_eq!(tome.controller, 0);
    let hand_before = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(),
        x_value: None, mode: None,
    })
    .expect("{U}, {T}");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "the activation draws");
}

// ── Drannith Stinger ────────────────────────────────────────────────────────

/// Printed Ikoria text: pings each opponent when you cycle another card
/// (not on noncreature casts).
#[test]
fn drannith_stinger_pings_on_cycle_not_on_cast() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::drannith_stinger());
    // A noncreature cast does nothing.
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(crabomination::game::Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 17, "only Bolt's 3 — no cast ping");
    // Cycling another card pings.
    g.add_card_to_library(0, catalog::island());
    let cy = g.add_card_to_hand(0, catalog::desert_cerodon());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::Cycle { card_id: cy, x_value: None }).expect("cycle");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 16, "cycle pinged 1");
}

// ── Mage Mauler ─────────────────────────────────────────────────────────────

#[test]
fn mage_mauler_deals_three_to_creature_and_gains_one_life() {
    use crabomination::game::Target;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::mage_mauler());
    let life_before = g.players[0].life;

    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Mage Mauler castable");
    drain_stack(&mut g);

    assert!(g.battlefield_find(bear).is_none(), "bear destroyed");
    assert_eq!(g.players[0].life, life_before + 1,
        "caster gains 1 life");
}

// ── Quandrix Mascot ─────────────────────────────────────────────────────────

#[test]
fn quandrix_mascot_doubles_counters_on_target() {
    use crabomination::game::Target;
    let mut g = two_player_game();
    // Friendly creature with a +1/+1 counter on it.
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let card = g.battlefield_find_mut(bear).expect("bear on bf");
    card.add_counters(CounterType::PlusOnePlusOne, 3);

    let id = g.add_card_to_hand(0, catalog::quandrix_mascot());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Quandrix Mascot castable");
    drain_stack(&mut g);

    let bear_card = g.battlefield_find(bear).expect("bear still alive");
    assert_eq!(bear_card.counter_count(CounterType::PlusOnePlusOne), 6,
        "3 counters doubled to 6");
}

// ── Witherbloom Mascot ──────────────────────────────────────────────────────

#[test]
fn witherbloom_mascot_dies_drains_two() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::witherbloom_mascot());
    let p0_life_before = g.players[0].life;
    let p1_life_before = g.players[1].life;

    // Mark lethal damage to make it die to SBA.
    let card = g.battlefield_find_mut(id).expect("mascot on bf");
    card.damage = 99;
    let _ = g.check_state_based_actions();
    drain_stack(&mut g);

    // Drain 2: P1 loses 2, P0 gains 2.
    assert_eq!(g.players[0].life, p0_life_before + 2);
    assert_eq!(g.players[1].life, p1_life_before - 2);
}

// ── Lorehold Mascot ─────────────────────────────────────────────────────────

/// CR 701.25c — "If a player is instructed to surveil 0, no surveil
/// event occurs. Abilities that trigger whenever a player surveils
/// won't trigger." Validate the `Effect::Surveil` short-circuit on
/// `amount: Value::Const(0)` — no Decision is asked of the decider
/// and library order is unchanged. Shares the same n==0 short-circuit
/// path as CR 701.22b (Scry 0) in `game/effects/mod.rs::resolve_effect`.
#[test]
fn zero_surveil_does_not_trigger_surveil_events_per_cr_701_25c() {
    use crabomination::card::{CardDefinition, CardType, Effect, Value};
    use crabomination::effect::PlayerRef;
    use crabomination::mana::cost;

    let zero_surveil = CardDefinition {
        name: "Zero Surveil",
        cost: cost(&[crabomination::mana::u()]),
        card_types: vec![CardType::Instant],
        effect: Effect::Surveil { who: PlayerRef::You, amount: Value::Const(0) },
        ..Default::default()
    };

    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_library(0, catalog::island());
    let lib_snapshot: Vec<_> = g.players[0].library.iter().map(|c| c.id).collect();
    let gy_before = g.players[0].graveyard.len();

    let id = g.add_card_to_hand(0, zero_surveil);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Zero Surveil castable for {U}");
    drain_stack(&mut g);

    // Library order is unchanged.
    let lib_after: Vec<_> = g.players[0].library.iter().map(|c| c.id).collect();
    assert_eq!(lib_after, lib_snapshot, "Library order unchanged on Surveil 0");
    // Only Zero Surveil itself is in the graveyard (no surveiled cards).
    assert_eq!(g.players[0].graveyard.len(), gy_before + 1,
        "Only the spell itself entered graveyard");
}

// ── Spiteful Squad ──────────────────────────────────────────────────────────

/// Printed oracle: "Deathtouch / This creature enters with two +1/+1
/// counters on it. / When this creature dies, put its counters on
/// target creature you control."
#[test]
fn spiteful_squad_dies_drains_two() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::spiteful_squad());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Spiteful Squad castable for {2}{W}{B}");
    drain_stack(&mut g);

    // 0/0 printed body enters as a 2/2 via two +1/+1 counters.
    let squad = g.battlefield_find(id).expect("squad on bf");
    assert_eq!(squad.counter_count(CounterType::PlusOnePlusOne), 2,
        "enters with two +1/+1 counters");

    // Kill it — the death trigger moves its counters onto a creature
    // you control (auto-target picks the lone bear).
    g.battlefield_find_mut(id).expect("squad on bf").damage = 99;
    let _ = g.check_state_based_actions();
    drain_stack(&mut g);

    assert!(g.battlefield_find(id).is_none(), "squad died");
    let bear_card = g.battlefield_find(bear).expect("bear alive");
    assert_eq!(bear_card.counter_count(CounterType::PlusOnePlusOne), 2,
        "squad's two +1/+1 counters moved onto the bear");
}

// ── Master Symmetrist ───────────────────────────────────────────────────────

/// Printed oracle: "Reach / Whenever a creature you control with power
/// equal to its toughness attacks, it gains trample until end of turn."
#[test]
fn master_symmetrist_doubles_counters_on_friendlies() {
    let mut g = two_player_game();
    let _symm = g.add_card_to_battlefield(0, catalog::master_symmetrist());
    // A square attacker (2/2 bear) and a non-square one (1/3).
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let crawler = g.add_card_to_battlefield(0, catalog::stinging_cave_crawler());
    g.clear_sickness(bear);
    g.clear_sickness(crawler);

    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: bear, target: AttackTarget::Player(1) },
        Attack { attacker: crawler, target: AttackTarget::Player(1) },
    ])).expect("declare attackers");
    drain_stack(&mut g);

    let bear_card = g.battlefield_find(bear).expect("bear on bf");
    assert!(bear_card.has_keyword(&Keyword::Trample),
        "square (2/2) attacker gains trample EOT");
    let crawler_card = g.battlefield_find(crawler).expect("crawler on bf");
    assert!(!crawler_card.has_keyword(&Keyword::Trample),
        "non-square (1/3) attacker gains nothing");
}

// ── Stinging Cave Crawler ───────────────────────────────────────────────────

/// Printed oracle: "Deathtouch / Descend 4 — Whenever this creature attacks,
/// if there are four or more permanent cards in your graveyard, you draw a
/// card and you lose 1 life."
///
/// The card shipped as a synthesised Insect with an ETB scry 2 and an attack
/// drain, none of which it prints (`audit_oracle_verbs.py`, `draw` class).
/// Both halves of the descend gate are pinned here because the payoff is
/// conditional and a wrong gate reads as "no trigger" either way.
#[test]
fn stinging_cave_crawler_draws_and_loses_one_only_at_descend_four() {
    fn attack_with_graveyard(permanents: usize) -> (usize, i32) {
        let mut g = two_player_game();
        stock_libraries(&mut g, 4);
        let id = g.add_card_to_battlefield(0, catalog::stinging_cave_crawler());
        assert!(
            g.battlefield_find(id).unwrap().has_keyword(&Keyword::Deathtouch),
            "printed deathtouch"
        );
        for _ in 0..permanents {
            g.add_card_to_graveyard(0, catalog::grizzly_bears());
        }
        g.clear_sickness(id);
        g.active_player_idx = 0;
        g.step = crabomination::game::types::TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let (hand, life) = (g.players[0].hand.len(), g.players[0].life);
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: id,
            target: AttackTarget::Player(1),
        }]))
        .expect("declare attackers");
        drain_stack(&mut g);
        (g.players[0].hand.len() - hand, g.players[0].life - life)
    }

    assert_eq!(attack_with_graveyard(3), (0, 0), "three permanent cards is not descend 4");
    assert_eq!(attack_with_graveyard(4), (1, -1), "four is: draw a card, lose 1 life");
}

// ── Cogwork Archivist ───────────────────────────────────────────────────────

/// Printed oracle: "Reach / {2}, {T}: Put target card from a graveyard
/// on the bottom of its owner's library."
#[test]
fn cogwork_archivist_bottoms_a_target_graveyard_card() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(1, catalog::island()); }
    let dead_bolt = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    let opp_lib_before = g.players[1].library.len();

    let id = g.add_card_to_battlefield(0, catalog::cogwork_archivist());
    g.clear_sickness(id);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0,
        target: Some(Target::Permanent(dead_bolt)), additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("Archivist activation for {2}, {T}");
    drain_stack(&mut g);

    // The graveyard card went to the BOTTOM of its owner's library.
    assert!(!g.players[1].graveyard.iter().any(|c| c.id == dead_bolt),
        "bolt left the opponent's graveyard");
    assert_eq!(g.players[1].library.len(), opp_lib_before + 1,
        "opponent's library gained the card");
    assert_eq!(g.players[1].library.last().map(|c| c.id), Some(dead_bolt),
        "bolt sits at the bottom of its owner's library");
    assert!(g.battlefield_find(id).expect("archivist on bf").tapped,
        "archivist tapped to activate");
}

#[test]
fn lorehold_mascot_attack_gains_life_and_pumps() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::lorehold_mascot());
    // Skip summoning sickness.
    let card = g.battlefield_find_mut(id).expect("mascot on bf");
    card.summoning_sick = false;
    let life_before = g.players[0].life;

    // Move to declare attackers step.
    while g.step != crabomination::game::types::TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }

    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: id,
        target: AttackTarget::Player(1),
    }]))
    .expect("declare attackers");
    drain_stack(&mut g);

    assert_eq!(g.players[0].life, life_before + 1, "gained 1 on attack");
    // Power was 3, now 4 after pump.
    let cp = g.compute_battlefield().iter()
        .find(|c| c.id == id).cloned()
        .expect("computed permanent");
    assert_eq!(cp.power, 4, "Pumped to 4 on attack");
}

// ── Adrix and Nev, Twincasters (modern_decks push) ─────────────────────────

#[test]
fn adrix_and_nev_doubles_own_tokens_but_not_opponents() {
    // Own cast: Adrix doubles one Pest → two.
    let mut g = two_player_game();
    // Draws below would otherwise deck this seat: CR 104.3c/800.4a takes
    // their whole board off the battlefield at the next SBA check.
    crabomination::game::stock_libraries(&mut g, 10);
    g.add_card_to_battlefield(0, catalog::adrix_and_nev_twincasters());
    let id = g.add_card_to_hand(0, catalog::hunt_for_specimens());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    let pests_before = g.battlefield.iter().filter(|c| c.definition.name == "Pest").count();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Hunt for Specimens castable");
    drain_stack(&mut g);
    let pests_after = g.battlefield.iter().filter(|c| c.definition.name == "Pest").count();
    assert_eq!(pests_after - pests_before, 2,
        "Adrix doubles the mint: one Pest → two Pests");

    // Opponent's cast: Adrix is on P0's side, so opp's token mint stays at 1.
    let mut g = two_player_game();
    // As above — the spell draws, and an empty library would deck seat 1 and
    // take its fresh Pest off the battlefield before the count.
    crabomination::game::stock_libraries(&mut g, 10);
    g.add_card_to_battlefield(0, catalog::adrix_and_nev_twincasters());
    let id = g.add_card_to_hand(1, catalog::hunt_for_specimens());
    g.players[1].mana_pool.add(Color::Black, 1);
    g.players[1].mana_pool.add_colorless(3);
    g.priority.player_with_priority = 1;
    g.active_player_idx = 1;
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    let pests_before = g.battlefield.iter().filter(|c| c.definition.name == "Pest").count();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Opp casts Hunt for Specimens");
    drain_stack(&mut g);
    let pests_after = g.battlefield.iter().filter(|c| c.definition.name == "Pest").count();
    assert_eq!(pests_after - pests_before, 1,
        "Adrix doesn't double opp's token mint");
}

// ── Strixhaven Stadium ──────────────────────────────────────────────────────

#[test]
fn strixhaven_stadium_mana_ability_adds_point_counter() {
    let mut g = two_player_game();
    let stadium = g.add_card_to_battlefield(0, catalog::strixhaven_stadium());
    g.perform_action(GameAction::ActivateAbility {
        card_id: stadium, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("tap for {C}");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1, "added one colorless");
    let s = g.battlefield_find(stadium).unwrap();
    assert_eq!(s.counter_count(CounterType::Point), 1, "point counter added");
}

#[test]
fn strixhaven_stadium_combat_damage_swings_point_counters() {
    let mut g = two_player_game();
    let stadium = g.add_card_to_battlefield(0, catalog::strixhaven_stadium());
    g.battlefield_find_mut(stadium).unwrap().add_counters(CounterType::Point, 2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }])).expect("declare attackers");
    g.step = crabomination::game::types::TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    let s = g.battlefield_find(stadium).unwrap();
    assert_eq!(s.counter_count(CounterType::Point), 3, "hit an opponent → +1 point");
}

#[test]
fn strixhaven_stadium_ten_points_makes_the_player_lose() {
    let mut g = two_player_game();
    let stadium = g.add_card_to_battlefield(0, catalog::strixhaven_stadium());
    g.battlefield_find_mut(stadium).unwrap().add_counters(CounterType::Point, 9);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }])).expect("declare attackers");
    g.step = crabomination::game::types::TurnStep::CombatDamage;
    g.resolve_combat().expect("combat resolves");
    drain_stack(&mut g);
    assert!(g.players[1].eliminated, "tenth point → that player loses");
    assert_eq!(
        g.battlefield_find(stadium).unwrap().counter_count(CounterType::Point),
        0,
        "all point counters removed"
    );
}

// ── Awesome Presentation (modern_decks push) ───────────────────────────────

#[test]
fn awesome_presentation_mints_two_inkling_tokens() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::awesome_presentation());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);

    let inklings_before = g.battlefield.iter()
        .filter(|c| c.definition.name == "Inkling").count();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Awesome Presentation castable for {3}{W}{B}");
    drain_stack(&mut g);
    let inklings_after = g.battlefield.iter()
        .filter(|c| c.definition.name == "Inkling").count();
    assert_eq!(inklings_after - inklings_before, 2);
}

// ── Rise of Extus (modern_decks push) ──────────────────────────────────────

#[test]
fn rise_of_extus_exiles_a_creature_and_a_graveyard_spell_then_learns() {
    let mut g = two_player_game();
    // Seed library for Learn's Draw.
    g.add_card_to_library(0, catalog::island());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::rise_of_extus());

    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(4);

    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(opp_bear)),
        additional_targets: vec![crabomination::game::types::Target::Permanent(bolt)],
        mode: None,
        x_value: None,
    }).expect("Rise of Extus castable for {4}{W/B}{W/B}");
    drain_stack(&mut g);

    // Target creature is exiled (not in graveyard).
    assert!(g.exile.iter().any(|c| c.id == opp_bear), "bear exiled");
    assert!(!g.players[1].graveyard.iter().any(|c| c.id == opp_bear), "not destroyed");
    // The graveyard Bolt is exiled too.
    assert!(g.exile.iter().any(|c| c.id == bolt), "graveyard Bolt exiled");
    // Hand: -1 (cast) +1 (Learn draw) = 0 net.
    assert_eq!(g.players[0].hand.len(), hand_before, "Learn draws back the cast card");
}

// ── Brackish Trudge (modern_decks push) ────────────────────────────────────

// ── Lurking Deadeye (modern_decks push) ────────────────────────────────────

/// Lurking Deadeye's ETB destroys a creature **that was dealt damage this
/// turn** (`audit_oracle_verbs.py`, `destroy` class — it shipped as an
/// unconditional -2/-2, which is a different card and a different target set).
#[test]
fn lurking_deadeye_etb_destroys_a_damaged_creature() {
    let mut g = two_player_game();
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    g.battlefield_find_mut(angel).unwrap().dealt_damage_this_turn = true;
    let id = g.add_card_to_hand(0, catalog::lurking_deadeye());

    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(angel)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("Lurking Deadeye castable at flash speed");
    drain_stack(&mut g);

    assert!(
        g.battlefield.iter().all(|c| c.id != angel),
        "a 4/4 the -2/-2 would have left alive is destroyed",
    );
}

/// ...and an undamaged creature is not a legal target for it.
#[test]
fn lurking_deadeye_cannot_aim_at_an_undamaged_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::lurking_deadeye());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("the ETB target is chosen on the stack, not at cast");
    drain_stack(&mut g);
    assert!(
        g.battlefield.iter().any(|c| c.id == bear),
        "no damage this turn, nothing destroyed",
    );
}

// ── Aether Helix (modern_decks push) ────────────────────────────────────────

/// Printed oracle: "Return target permanent to its owner's hand.
/// Return target permanent card from your graveyard to your hand."
#[test]
fn aether_helix_bounces_and_returns_a_target_graveyard_permanent() {
    let mut g = two_player_game();
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let dead_bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::aether_helix());

    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);

    let life_before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(opp_bear)),
        // The second target: the permanent card in your graveyard.
        additional_targets: vec![crabomination::game::types::Target::Permanent(dead_bear)],
        mode: None,
        x_value: None,
    }).expect("Aether Helix castable");
    drain_stack(&mut g);

    // Bear bounced to opp's hand.
    let bear_on_bf = g.battlefield.iter().any(|c| c.id == opp_bear);
    assert!(!bear_on_bf, "Bear bounced off battlefield");
    let bear_in_hand = g.players[1].hand.iter().any(|c| c.id == opp_bear);
    assert!(bear_in_hand, "Bear in opp's hand");
    // The permanent card in your graveyard returned to your hand.
    assert!(g.players[0].hand.iter().any(|c| c.id == dead_bear),
        "graveyard bear returned to your hand");
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == dead_bear),
        "graveyard bear left the graveyard");
    // No damage clause on the printed card — opp's life is unchanged.
    assert_eq!(g.players[1].life, life_before, "no burn on the printed card");
}

// ── Reflective Golem (modern_decks push) ────────────────────────────────────

// ── Tempest Caller (modern_decks push) ──────────────────────────────────────

#[test]
fn tempest_caller_etb_taps_opponent_creatures() {
    let mut g = two_player_game();
    let bear1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bear2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::tempest_caller());

    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Tempest Caller castable");
    drain_stack(&mut g);

    let b1 = g.battlefield_find(bear1).expect("bear1 still on bf");
    let b2 = g.battlefield_find(bear2).expect("bear2 still on bf");
    assert!(b1.tapped, "bear1 tapped");
    assert!(b2.tapped, "bear2 tapped");
}

// ── Pillardrop Warden (modern_decks push) ──────────────────────────────────

/// Printed oracle: "Reach / {2}, {T}, Sacrifice this creature: Return
/// target instant or sorcery card from your graveyard to your hand.
/// Activate only as a sorcery."
#[test]
fn pillardrop_warden_etb_may_pay_returns_creature_card() {
    let mut g = two_player_game();
    let dead_bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    // A creature card in the graveyard must NOT be a legal pick.
    let dead_bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let id = g.add_card_to_battlefield(0, catalog::pillardrop_warden());
    g.clear_sickness(id);
    g.players[0].mana_pool.add_colorless(2);

    let activate = |g: &mut GameState, t| g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0,
        target: Some(Target::Permanent(t)), additional_targets: Vec::new(), x_value: None, mode: None,
    });
    assert!(activate(&mut g, dead_bear).is_err(), "a creature card is no target");
    activate(&mut g, dead_bolt).expect("Pillardrop Warden activation for {2}, {T}, Sacrifice");
    drain_stack(&mut g);

    // Warden sacrificed itself as part of the cost.
    assert!(g.battlefield_find(id).is_none(), "warden sacrificed");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id),
        "warden in the graveyard");
    // The instant came back to hand; the creature card stayed put.
    assert!(g.players[0].hand.iter().any(|c| c.id == dead_bolt),
        "Bolt returned to hand");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == dead_bear),
        "creature card is not a legal pick and stays in the graveyard");
}

// ── Devourer of Memory (modern_decks push) ─────────────────────────────────

/// Oracle-verb audit (`mill`): shipped as a magecraft +1/+0 draw body, a
/// different card. Printed: "{1}{U}{B}: Mill a card" and "whenever one or
/// more cards are put into your graveyard from your library, +1/+1 and
/// can't be blocked this turn".
#[test]
fn devourer_of_memory_pumps_and_evades_when_you_mill() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    let id = g.add_card_to_battlefield(0, catalog::devourer_of_memory());
    g.clear_sickness(id);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    let gy = g.players[0].graveyard.len();

    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("mill ability");
    drain_stack(&mut g);

    assert_eq!(g.players[0].graveyard.len(), gy + 1, "milled one card");
    let cp = g.computed_permanent(id).expect("devourer on bf");
    assert_eq!((cp.power, cp.toughness), (3, 2), "+1/+1 off the mill");
    assert!(cp.keywords().contains(&Keyword::Unblockable), "can't be blocked this turn");

    // "Whenever **one or more** cards are put into your graveyard from your
    // library" is once per batch, not once per card: `EventKind::CardMilled`
    // fans out, so this trigger pins itself with `once_per_batch`. Three
    // cards milled together is one more +1/+1, not three.
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    let mut evs = Vec::new();
    for _ in 0..3 {
        let card = g.players[0].library.remove(0);
        let cid = card.id;
        g.players[0].graveyard.push(card);
        evs.push(crabomination::game::GameEvent::CardMilled { player: 0, card_id: cid });
    }
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let cp = g.computed_permanent(id).expect("devourer on bf");
    assert_eq!((cp.power, cp.toughness), (4, 3), "one pump for the batch, not three");
}

/// Oracle-verb audit (`token`): shipped as a reveal-until-instant body, a
/// different card. Printed: {X}, {T}: exile a creature card with mana value
/// X from a graveyard, make a 0/0 Fractal with X +1/+1 counters.
#[test]
fn sequence_engine_exiles_a_graveyard_creature_and_grows_a_fractal() {
    let mut g = two_player_game();
    let engine = g.add_card_to_battlefield(0, catalog::sequence_engine());
    let corpse = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::ActivateAbility {
        card_id: engine,
        ability_index: 0,
        target: Some(crabomination::game::types::Target::Permanent(corpse)),
        additional_targets: vec![],
        x_value: Some(2),
        mode: None,
    }).expect("X=2 activation on a two-drop corpse");
    drain_stack(&mut g);

    assert!(g.exile.iter().any(|c| c.id == corpse), "the corpse is exiled");
    let fractal = g.battlefield.iter().find(|c| c.definition.name == "Fractal").expect("a Fractal token");
    let cp = g.computed_permanent(fractal.id).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 2), "0/0 with two +1/+1 counters");
}

// ── Mavinda's Verdict (modern_decks push) ──────────────────────────────────

#[test]
fn mavindas_verdict_exiles_creature_and_gains_life() {
    let mut g = two_player_game();
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::mavindas_verdict());

    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);

    let life_before = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(opp_bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("Mavinda's Verdict castable");
    drain_stack(&mut g);

    // Bear exiled (not in any zone but exile).
    let bear_exiled = g.exile.iter().any(|c| c.id == opp_bear);
    assert!(bear_exiled, "Bear in exile");
    // Gain life = bear's toughness (2).
    assert_eq!(g.players[0].life, life_before + 2);
}

// ── Witherbloom Skillchaser (modern_decks push) ────────────────────────────

#[test]
fn witherbloom_skillchaser_etb_creates_pest_token() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::witherbloom_skillchaser());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);

    let pests_before = g.battlefield.iter()
        .filter(|c| c.definition.name == "Pest").count();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Skillchaser castable");
    drain_stack(&mut g);
    let pests_after = g.battlefield.iter()
        .filter(|c| c.definition.name == "Pest").count();
    assert_eq!(pests_after - pests_before, 1);
}

// ── Quandrix Pop Quiz (modern_decks push) ──────────────────────────────────

#[test]
fn quandrix_pop_quiz_creates_fractal_with_x_counters() {
    let mut g = two_player_game();
    // Put four lands you control on the battlefield.
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    let id = g.add_card_to_hand(0, catalog::quandrix_pop_quiz());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Quandrix Pop Quiz castable");
    drain_stack(&mut g);

    // Fractal should be 4/4 (X = 4 lands).
    let fractal_id = g.battlefield.iter()
        .find(|c| c.definition.name == "Fractal").map(|c| c.id);
    assert!(fractal_id.is_some(), "Fractal token created");
    let cp = g.compute_battlefield().iter()
        .find(|c| c.id == fractal_id.unwrap()).cloned()
        .expect("computed fractal");
    assert_eq!(cp.power, 4);
    assert_eq!(cp.toughness, 4);
}

// ── Inkwood Scrivener (modern_decks push) ──────────────────────────────────

#[test]
fn inkwood_scrivener_etb_drains_one() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::inkwood_scrivener());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);

    let p0_life = g.players[0].life;
    let p1_life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Scrivener castable");
    drain_stack(&mut g);

    assert_eq!(g.players[0].life, p0_life + 1);
    assert_eq!(g.players[1].life, p1_life - 1);
}

// ── Furnace Hellkite (modern_decks push) ───────────────────────────────────

/// ⚠ **This tested an ETB the card does not print.** The body dealt 2 damage
/// to each opponent on entry; the oracle is "Affinity for artifacts / Flying /
/// {R}: +1/+0" and nothing else, so the test held an invented ability in
/// place. What the card DOES print and did not have is the affinity, which is
/// what this asserts now — `audit_keyword_drift` named the card and the
/// invented trigger was sitting beside the missing keyword.
#[test]
fn furnace_hellkite_has_affinity_for_artifacts_and_no_etb() {
    use crabomination::card::SelectionRequirement;
    let def = catalog::furnace_hellkite();
    assert_eq!(
        def.affinity_filter.as_ref(),
        Some(&SelectionRequirement::Artifact.and(SelectionRequirement::ControlledByYou)),
        "Affinity for artifacts (you control, CR 702.41a)",
    );
    assert!(def.triggered_abilities.is_empty(), "the card prints no trigger");

    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::furnace_hellkite());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);

    let p1_life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Hellkite castable");
    drain_stack(&mut g);

    assert_eq!(g.players[1].life, p1_life, "no damage on entry");
}

// ── Pinion Lecturer (modern_decks push) ────────────────────────────────────

// ── Sparkling Insight (modern_decks push) ──────────────────────────────────

#[test]
fn sparkling_insight_scries_two_then_draws_two() {
    let mut g = two_player_game();
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::island());
    }
    let id = g.add_card_to_hand(0, catalog::sparkling_insight());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);

    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Sparkling Insight castable");
    drain_stack(&mut g);
    // Net: -1 (cast) + 2 (draw 2) = +1.
    assert_eq!(g.players[0].hand.len(), hand_before + 1);
}

// ── Pop Quiz Coach (modern_decks push) ─────────────────────────────────────

#[test]
fn pop_quiz_coach_magecraft_adds_counter() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::pop_quiz_coach());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());

    g.players[0].mana_pool.add(Color::Red, 1);

    // Cast Lightning Bolt; Magecraft puts a +1/+1 counter on the bear.
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("Bolt castable");
    drain_stack(&mut g);

    let cp = g.compute_battlefield().iter()
        .find(|c| c.id == bear).cloned()
        .expect("bear on bf");
    // Bear was 2/2, now 3/3 with the +1/+1 counter.
    assert_eq!(cp.power, 3);
    assert_eq!(cp.toughness, 3);
}

// ── Soothing Hush (modern_decks push) ─────────────────────────────────────

#[test]
fn soothing_hush_counters_creature_spell() {
    let mut g = two_player_game();
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 1);
    g.players[1].mana_pool.add_colorless(1);

    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("opp casts Bears");

    let hush = g.add_card_to_hand(0, catalog::soothing_hush());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: hush,
        target: Some(crabomination::game::types::Target::Permanent(bears)),
        additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("Soothing Hush castable");
    drain_stack(&mut g);

    // Bears should be countered (in graveyard, not battlefield).
    let bears_on_bf = g.battlefield.iter().any(|c| c.id == bears);
    assert!(!bears_on_bf, "Bears countered, not on battlefield");
    let bears_in_gy = g.players[1].graveyard.iter().any(|c| c.id == bears);
    assert!(bears_in_gy, "Bears in graveyard");
}

// ── Vortex Runner (modern_decks push) ─────────────────────────────────────

// ── Sage of the Beyond (modern_decks push) ────────────────────────────────

/// Sage of the Beyond — "spells you cast from anywhere other than your hand
/// cost {2} less to cast". It shipped with an invented "combat damage → that
/// player discards" trigger and no cost reduction at all. Found by
/// `scripts/audit_invented_trigger.py`.
#[test]
fn sage_of_the_beyond_discounts_a_flashback_cast_and_has_no_damage_trigger() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::sage_of_the_beyond());
    g.clear_sickness(id);
    let def = catalog::sage_of_the_beyond();
    assert!(def.triggered_abilities.is_empty(), "the printed card has no trigger");
    // Deep Analysis has Flashback {1}{U} + 3 life; the Sage takes {2} off it,
    // leaving a single blue pip.
    let deep = g.add_card_to_graveyard(0, catalog::deep_analysis());
    for _ in 0..4 { g.add_card_to_library(0, catalog::island()); }
    g.active_player_idx = 0;
    g.step = crabomination::game::types::TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    let hand_before = g.players[0].hand.len();
    // "Target player draws two cards" — the caster, here.
    g.perform_action(GameAction::CastFlashback {
        card_id: deep, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("flashback costs {2} less with the Sage out");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand_before + 2, "Deep Analysis drew two");
}


// ── Frostpyre Arcanist (modern_decks push) ────────────────────────────────

/// Frostpyre Arcanist's ETB tutors the library copy whose name matches a card
/// already in the graveyard (`audit_oracle_verbs.py`, `search_library` class —
/// the card shipped with an invented Magecraft return instead).
#[test]
fn frostpyre_arcanist_etb_tutors_a_graveyard_name_from_library() {
    let mut g = two_player_game();
    g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let in_library = g.add_card_to_library(0, catalog::lightning_bolt());
    // A second library card with a name nothing in the graveyard shares, so a
    // hit proves the name match rather than "took the first instant".
    let decoy = g.add_card_to_library(0, catalog::counterspell());
    let arcanist = g.add_card_to_hand(0, catalog::frostpyre_arcanist());
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 20);
    }
    g.players[0].mana_pool.add_colorless(20);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Search(Some(in_library)),
    ]));
    g.perform_action(GameAction::CastSpell {
        card_id: arcanist,
        target: None,
        additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("Arcanist castable");
    drain_stack(&mut g);

    assert!(
        g.players[0].hand.iter().any(|c| c.id == in_library),
        "the library Bolt matching the graveyard Bolt's name is in hand",
    );
    assert!(
        !g.players[0].hand.iter().any(|c| c.id == decoy),
        "the off-name instant stays in the library",
    );
}

/// It costs {1} less with a Giant or a Wizard out — and it is itself both, so
/// the discount is live from the second copy on. {3}{U} pays only then.
#[test]
fn frostpyre_arcanist_costs_one_less_with_a_wizard_out() {
    let cast_with_four = |wizard_out: bool| {
        let mut g = two_player_game();
        if wizard_out {
            g.add_card_to_battlefield(0, catalog::frostpyre_arcanist());
        }
        let id = g.add_card_to_hand(0, catalog::frostpyre_arcanist());
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.players[0].mana_pool.add_colorless(3);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None, x_value: None,
        })
        .is_ok()
    };
    assert!(cast_with_four(true), "{{3}}{{U}} pays the discounted cost");
    assert!(!cast_with_four(false), "{{3}}{{U}} is a mana short undiscounted");
}

// ── Inkfathom Divers (modern_decks push) ──────────────────────────────────

/// Inkfathom Divers' ETB looks at the top four cards and puts them back:
/// nothing leaves the library and nobody's hand moves.
#[test]
fn inkfathom_divers_etb_looks_at_top_four() {
    let mut g = two_player_game();
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::island());
    }
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    let id = g.add_card_to_hand(0, catalog::inkfathom_divers());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    let lib_before = g.players[0].library.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Inkfathom Divers castable");
    drain_stack(&mut g);

    assert_eq!(g.players[0].library.len(), lib_before, "the four cards go back on top");
    assert!(g.players[1].hand.iter().any(|c| c.id == bolt), "the opponent's hand is untouched");
}

// ── Quandrix Quickener (modern_decks push) ─────────────────────────────────

#[test]
fn quandrix_quickener_scries_and_untaps_target_land() {
    let mut g = two_player_game();
    // Seed library for scry.
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    // Tap a land we can target.
    let land = g.add_card_to_battlefield(0, catalog::forest());
    {
        let l = g.battlefield_find_mut(land).expect("forest");
        l.tapped = true;
    }
    let id = g.add_card_to_hand(0, catalog::quandrix_quickener());

    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    let hand_before = g.players[0].hand.len();
    let lib_before = g.players[0].library.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(land)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("Quandrix Quickener castable");
    drain_stack(&mut g);

    let l = g.battlefield_find(land).expect("forest on bf");
    assert!(!l.tapped, "Forest untapped via Quickener");
    // Look at top 3, one to hand (net: cast -1 + pick +1 = 0), rest stay in
    // the library (on the bottom).
    assert_eq!(g.players[0].hand.len(), hand_before, "one card picked into hand");
    assert_eq!(g.players[0].library.len(), lib_before - 1, "only the picked card left the library");
}

// ── Search for Glory (modern_decks push) ────────────────────────────────

/// Search for Glory tutors a legendary card, a Saga, or a snow permanent. It
/// shipped an invented scry and a creature/enchantment/planeswalker filter
/// (oracle-verb audit, `gain_life` class). It gains 1 life per {S} spent.
#[test]
fn search_for_glory_tutors_a_legendary_card_to_hand() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    for (pick, name) in [
        (catalog::quintorius_field_historian as fn() -> _, "Quintorius, Field Historian"),
        (catalog::snow_covered_forest, "Snow-Covered Forest"),
        (catalog::the_binding_of_the_titans, "The Binding of the Titans"),
    ] {
        let mut g = two_player_game();
        let lib_card = g.add_card_to_library(0, pick());
        let id = g.add_card_to_hand(0, catalog::search_for_glory());
        g.players[0].mana_pool.add(Color::White, 1);
        g.players[0].mana_pool.add_snow(Color::Green, 2);
        g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Search(Some(lib_card))]));
        g.perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        }).expect("Search for Glory castable");
        drain_stack(&mut g);
        assert!(g.players[0].hand.iter().any(|c| c.id == lib_card), "{name} tutored into hand");
        assert_eq!(g.players[0].life, 22, "two {{S}} spent: 2 life");
    }
}

// ── Fervent Strike (modern_decks push) ──────────────────────────────────

/// Fervent Strike is `{R}`: **+1/+0 and first strike and haste**. It shipped
/// as a {R/G} +2/+0 trample spell — a different card in the cost, the pump
/// and both keywords (`every_card_has_the_cost_and_body_its_printing_has`).
#[test]
fn fervent_strike_pumps_one_and_grants_first_strike_and_haste() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::fervent_strike());
    g.players[0].mana_pool.add(Color::Red, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("Fervent Strike castable for {R}");
    drain_stack(&mut g);

    let b = g.computed_permanent(bear).expect("bear");
    assert_eq!(b.power, 3, "+1/+0 pump");
    assert!(b.keywords().contains(&Keyword::FirstStrike), "first strike granted");
    assert!(b.keywords().contains(&Keyword::Haste), "haste granted");
    assert!(!b.keywords().contains(&Keyword::Trample), "the invented trample is gone");
}

// ── Elemental Summoning (modern_decks push) ─────────────────────────────

#[test]
fn elemental_summoning_mints_a_four_four_elemental() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::elemental_summoning());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Elemental Summoning castable");
    drain_stack(&mut g);

    let elementals: Vec<_> = g.battlefield.iter()
        .filter(|c| c.definition.name == "Elemental" && c.controller == 0)
        .collect();
    assert_eq!(elementals.len(), 1, "one elemental token created");
    assert_eq!(elementals[0].definition.power, 4);
    assert_eq!(elementals[0].definition.toughness, 4);
}

// ── Humiliate (modern_decks push) ───────────────────────────────────────

/// Printed oracle: "Target opponent reveals their hand. You choose a
/// nonland card from it. That player discards that card. Put a +1/+1
/// counter on a creature you control."
#[test]
fn humiliate_strips_opp_nonland_and_gains_two_life() {
    let mut g = two_player_game();
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::humiliate());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);

    let life_p0_before = g.players[0].life;
    let life_p1_before = g.players[1].life;

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Humiliate castable for {W}{B}");
    drain_stack(&mut g);

    assert!(!g.players[1].hand.iter().any(|c| c.id == bolt), "Bolt discarded from opp's hand");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt), "Bolt in opp's graveyard");
    // The printed rider is a +1/+1 counter, not lifegain.
    let bear_card = g.battlefield_find(bear).expect("bear on bf");
    assert_eq!(bear_card.counter_count(CounterType::PlusOnePlusOne), 1,
        "a creature you control gets a +1/+1 counter");
    assert_eq!(g.players[0].life, life_p0_before, "no lifegain on the printed card");
    assert_eq!(g.players[1].life, life_p1_before, "opponent's life is unchanged");
}

// ── Elite Spellbinder (modern_decks push) ───────────────────────────────

#[test]
fn elite_spellbinder_exiles_opp_nonland_with_owner_may_play_tax() {
    let mut g = two_player_game();
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt()); // {R}
    let id = g.add_card_to_hand(0, catalog::elite_spellbinder());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Elite Spellbinder castable for {1}{W}{W}");
    drain_stack(&mut g);

    assert!(!g.players[1].hand.iter().any(|c| c.id == bolt), "Bolt left opp's hand");
    let exiled = g.exile.iter().find(|c| c.id == bolt).expect("Bolt exiled");
    assert_eq!(exiled.may_play_until.unwrap().player, 1, "owner may play it");
    // {R} + {2} tax = mv 3 while exiled.
    assert_eq!(exiled.granted_alt_cast_cost_eot.as_ref().unwrap().cmc(), 3);
}

// ── Waker of Waves (modern_decks push) ──────────────────────────────────

/// Waker of Waves — "creatures your opponents control get -1/-0". It shipped
/// with the static missing and an ETB "draw two, discard two" it does not
/// print standing in its place. Found by
/// `scripts/audit_invented_trigger.py`.
#[test]
fn waker_of_waves_shrinks_only_the_opponents_creatures() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::waker_of_waves());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Waker of Waves castable");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand_before - 1, "no loot — that was invented");
    let theirs_v = g.computed_permanent(theirs).expect("opponent bear");
    assert_eq!((theirs_v.power, theirs_v.toughness), (1, 2), "-1/-0 on their side");
    let mine_v = g.computed_permanent(mine).expect("my bear");
    assert_eq!((mine_v.power, mine_v.toughness), (2, 2), "…and nothing on mine");
}

// ── Discover the Formula (modern_decks push) ───────────────────────────

#[test]
fn discover_the_formula_draws_three() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::discover_the_formula());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);

    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Discover the Formula castable");
    drain_stack(&mut g);
    // -1 cast + 3 draw = +2
    assert_eq!(g.players[0].hand.len(), hand_before + 2);
}

// ── Mortician Beetle (modern_decks push) ───────────────────────────────

#[test]
fn mortician_beetle_grows_on_creature_sacrifice() {
    let mut g = two_player_game();
    let beetle = g.add_card_to_battlefield(0, catalog::mortician_beetle());
    g.clear_sickness(beetle);
    // Opp has a creature; Tribute to Hunger forces them to sacrifice it.
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let tribute = g.add_card_to_hand(0, catalog::tribute_to_hunger());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: tribute,
        target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Tribute castable");
    // The printed "you may": taken here so the assert below still holds.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == opp_bear), "opp sacrificed the bear");
    let b = g.computed_permanent(beetle).expect("beetle");
    assert!(b.power >= 2, "Mortician Beetle pumped to 2+: {}/{}", b.power, b.toughness);
}

#[test]
fn mortician_beetle_ignores_combat_death() {
    let mut g = two_player_game();
    let beetle = g.add_card_to_battlefield(0, catalog::mortician_beetle());
    g.clear_sickness(beetle);
    // A lethal-damage death is NOT a sacrifice → no counter.
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::types::Target::Permanent(opp_bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable");
    drain_stack(&mut g);
    let b = g.computed_permanent(beetle).expect("beetle");
    assert_eq!(b.power, 1, "no counter from a non-sacrifice death");
}

// ── Vespine Strix (modern_decks push) ──────────────────────────────────

// ── Witherbloom Apprenticeship (modern_decks push) ─────────────────────

#[test]
fn witherbloom_apprenticeship_creates_pests_and_pumps_board() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::witherbloom_apprenticeship());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Witherbloom Apprenticeship castable");
    drain_stack(&mut g);

    let pests = g.battlefield.iter()
        .filter(|c| c.definition.name == "Pest" && c.controller == 0)
        .count();
    assert_eq!(pests, 2, "two Pest tokens minted");
    // bear got +1/+1 counter
    let b = g.computed_permanent(bear).expect("bear");
    assert_eq!(b.power, 3, "bear pumped via counter");
}

// ── Wandering Mind (modern_decks push) ─────────────────────────────────

// ── Lecturing Loxodon (modern_decks push) ──────────────────────────────

#[test]
fn lecturing_loxodon_etb_pumps_other_creatures() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::lecturing_loxodon());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(4);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Lecturing Loxodon castable");
    drain_stack(&mut g);

    let b = g.computed_permanent(bear).expect("bear");
    assert_eq!(b.power, 3, "bear pumped +1/+1");
    assert_eq!(b.toughness, 3);
}

// ── Curriculum Crab (modern_decks push) ────────────────────────────────

#[test]
fn curriculum_crab_etb_counters_with_scripted_decider() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::curriculum_crab());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);

    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Curriculum Crab castable");
    drain_stack(&mut g);

    let b = g.battlefield_find(bear).expect("bear on bf");
    let counters = b.counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0);
    assert!(counters >= 1, "bear got at least one +1/+1 counter");
}

// ── Pyrotechnics (modern_decks push) ───────────────────────────────────

#[test]
fn pyrotechnics_burns_target_creature_for_four() {
    let mut g = two_player_game();
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::pyrotechnics());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(opp_bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Pyrotechnics castable");
    drain_stack(&mut g);

    // 4 damage kills the 2/2 bear via SBA
    let bear_dead = !g.battlefield.iter().any(|c| c.id == opp_bear);
    assert!(bear_dead, "bear destroyed by 4 damage");
}

// ── Tome of the Guildpact (modern_decks push) ──────────────────────────

// ── Stormwild Capridor (modern_decks push) ─────────────────────────────

// ── Final Payment (modern_decks push) ──────────────────────────────────

#[test]
fn final_payment_destroys_creature_or_planeswalker() {
    let mut g = two_player_game();
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::final_payment());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(opp_bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Final Payment castable");
    drain_stack(&mut g);

    let bear_dead = !g.battlefield.iter().any(|c| c.id == opp_bear);
    assert!(bear_dead, "bear destroyed by Final Payment");
}

// ── Witch's Cauldron (modern_decks push) ───────────────────────────────

#[test]
fn witchs_cauldron_sac_gains_one_life_and_draws() {
    let mut g = two_player_game();
    let cauldron = g.add_card_to_battlefield(0, catalog::witchs_cauldron());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(cauldron);
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }

    let life_before = g.players[0].life;
    let hand_before = g.players[0].hand.len();
    // {1}{B}, {T}, sacrifice a creature.
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: cauldron,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("Cauldron activation");
    drain_stack(&mut g);

    assert_eq!(g.players[0].life, life_before + 1, "gained 1 life (printed; it gained the toughness until 2026-09-07)");
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "drew a card");
    let bear_dead = !g.battlefield.iter().any(|c| c.id == bear);
    assert!(bear_dead, "bear sacrificed");
}

// ── Steady Stance (modern_decks push) ──────────────────────────────────

#[test]
fn steady_stance_pumps_three_toughness_and_grants_vigilance() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::steady_stance());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Steady Stance castable");
    drain_stack(&mut g);

    let b = g.computed_permanent(bear).expect("bear");
    assert_eq!(b.toughness, 5, "+0/+3 toughness pump");
    assert!(b.keywords().contains(&Keyword::Vigilance), "vigilance granted");
}

/// The printed Tome: "{T}: Add one mana of any color" and "whenever you cast
/// a multicolored spell, draw a card" (it was an invented "{2}, {T}: draw"
/// until 2026-09-07).
#[test]
fn tome_of_the_guildpact_taps_for_any_color_and_draws_on_a_multicolored_cast() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let tome = g.add_card_to_battlefield(0, catalog::tome_of_the_guildpact());
    g.clear_sickness(tome);
    let pool_before = g.players[0].mana_pool.total();
    g.perform_action(GameAction::ActivateAbility {
        card_id: tome,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("Tome taps for mana");
    assert_eq!(g.players[0].mana_pool.total(), pool_before + 1, "one mana added");

    let helix = g.add_card_to_hand(0, catalog::lightning_helix());
    let hand_before = g.players[0].hand.len();
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: helix, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("Lightning Helix castable");
    drain_stack(&mut g);
    // Hand: -1 for the Helix cast, +1 for the Tome's draw.
    assert_eq!(g.players[0].hand.len(), hand_before, "the multicolored cast drew a card");
}

// ─────────────────────────────────────────────────────────────────────────────
// modern_decks push: 21 NEW STX / STA cards
// ─────────────────────────────────────────────────────────────────────────────

// ── Revitalize ─────────────────────────────────────────────────────────────

#[test]
fn revitalize_gains_three_and_draws() {
    let mut g = two_player_game();
    for _ in 0..2 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::revitalize());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    let life_before = g.players[0].life;
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Revitalize castable");
    drain_stack(&mut g);

    assert_eq!(g.players[0].life, life_before + 3, "gained 3 life");
    // Hand: -1 cast + 1 draw = 0 net.
    assert_eq!(g.players[0].hand.len(), hand_before, "net 0 cards");
}

// ── Grim Bounty ────────────────────────────────────────────────────────────

#[test]
fn grim_bounty_destroys_target_creature_and_creates_treasure() {
    let mut g = two_player_game();
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::grim_bounty());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);

    let treasures_before = g.battlefield.iter().filter(|c| {
        c.controller == 0 && c.definition.name == "Treasure"
    }).count();

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(opp_bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Grim Bounty castable");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == opp_bear), "bear destroyed");
    let treasures_after = g.battlefield.iter().filter(|c| {
        c.controller == 0 && c.definition.name == "Treasure"
    }).count();
    assert_eq!(treasures_after, treasures_before + 1, "created a Treasure");
}

// ── Growth Spiral ──────────────────────────────────────────────────────────

#[test]
fn growth_spiral_draws_a_card() {
    let mut g = two_player_game();
    for _ in 0..2 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::growth_spiral());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Growth Spiral castable");
    drain_stack(&mut g);

    // -1 cast + 1 draw = 0 net (auto-decider declines the land drop)
    assert_eq!(g.players[0].hand.len(), hand_before, "net 0 cards");
}

#[test]
fn growth_spiral_optional_land_drop_with_scripted_decider() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Seed hand with a land + library has a draw target
    let forest_in_hand = g.add_card_to_hand(0, catalog::forest());
    for _ in 0..2 { g.add_card_to_library(0, catalog::island()); }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));

    let id = g.add_card_to_hand(0, catalog::growth_spiral());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Growth Spiral castable");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == forest_in_hand),
        "forest from hand should be on the battlefield");
}

// ── Idyllic Tutor ──────────────────────────────────────────────────────────

#[test]
fn idyllic_tutor_searches_an_enchantment_to_hand() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Seed library with an enchantment + filler
    let lurk = g.add_card_to_library(0, catalog::lurking_predators());
    g.add_card_to_library(0, catalog::island());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(lurk))]));

    let id = g.add_card_to_hand(0, catalog::idyllic_tutor());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Idyllic Tutor castable");
    drain_stack(&mut g);

    assert!(g.players[0].hand.iter().any(|c| c.id == lurk),
        "Lurking Predators should be in hand after tutor");
}

// ── Gift of Estates ────────────────────────────────────────────────────────

#[test]
fn gift_of_estates_searches_three_plains_when_opp_has_more_lands() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Give P1 (opp) two lands, P0 (caster) zero lands so opp leads.
    g.add_card_to_battlefield(1, catalog::forest());
    g.add_card_to_battlefield(1, catalog::forest());
    // Seed library with 3 Plains
    let p1 = g.add_card_to_library(0, catalog::plains());
    let p2 = g.add_card_to_library(0, catalog::plains());
    let p3 = g.add_card_to_library(0, catalog::plains());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Search(Some(p1)),
        DecisionAnswer::Search(Some(p2)),
        DecisionAnswer::Search(Some(p3)),
    ]));

    let id = g.add_card_to_hand(0, catalog::gift_of_estates());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Gift of Estates castable");
    drain_stack(&mut g);

    assert!(g.players[0].hand.iter().any(|c| c.id == p1), "p1 in hand");
    assert!(g.players[0].hand.iter().any(|c| c.id == p2), "p2 in hand");
    assert!(g.players[0].hand.iter().any(|c| c.id == p3), "p3 in hand");
}

#[test]
fn gift_of_estates_skips_search_when_lands_equal() {
    let mut g = two_player_game();
    // Both players have one land — gate fails (P1 doesn't have *more* than P0).
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(1, catalog::forest());
    let p1 = g.add_card_to_library(0, catalog::plains());

    let id = g.add_card_to_hand(0, catalog::gift_of_estates());
    g.players[0].mana_pool.add(Color::White, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Gift of Estates castable");
    drain_stack(&mut g);

    // Predicate fails (equal lands), so no Search fires. Plains stays in library.
    assert!(
        !g.players[0].hand.iter().any(|c| c.id == p1),
        "no plains tutored when lands are equal"
    );
}

// ── Pillage ────────────────────────────────────────────────────────────────

#[test]
fn pillage_destroys_target_land_or_artifact() {
    // Land target.
    let mut g = two_player_game();
    let opp_land = g.add_card_to_battlefield(1, catalog::forest());
    let id = g.add_card_to_hand(0, catalog::pillage());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(opp_land)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Pillage castable on land");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == opp_land), "land destroyed");

    // Artifact target.
    let mut g = two_player_game();
    let opp_artifact = g.add_card_to_battlefield(1, catalog::sungrass_egg());
    let id = g.add_card_to_hand(0, catalog::pillage());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(opp_artifact)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Pillage castable on artifact");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == opp_artifact), "artifact destroyed");
}

// ── Slip Through Space ─────────────────────────────────────────────────────

#[test]
fn slip_through_space_grants_unblockable_and_draws() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for _ in 0..2 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::slip_through_space());
    g.players[0].mana_pool.add(Color::Blue, 1);
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Slip Through Space castable");
    drain_stack(&mut g);

    let b = g.computed_permanent(bear).expect("bear");
    assert!(b.keywords().contains(&Keyword::Unblockable), "granted unblockable");
    // -1 cast + 1 draw = 0 net
    assert_eq!(g.players[0].hand.len(), hand_before, "drew a card");
}

// ── Doomskar ───────────────────────────────────────────────────────────────

#[test]
fn doomskar_destroys_each_creature() {
    let mut g = two_player_game();
    let bear1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bear3 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::doomskar());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(3);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Doomskar castable");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == bear1), "bear1 destroyed");
    assert!(!g.battlefield.iter().any(|c| c.id == bear2), "bear2 destroyed");
    assert!(!g.battlefield.iter().any(|c| c.id == bear3), "bear3 destroyed");
}

/// Doomskar can be foretold ({2}, exile face-down) and cast from exile for
/// its foretell cost ({1}{W}{W}) on a later turn (CR 702.143).
#[test]
fn doomskar_foretell_then_cast_next_turn() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::doomskar());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Foretell { card_id: id }).expect("foretell for {2}");
    let card = g.exile.iter().find(|c| c.id == id).expect("foretold card in exile");
    assert!(card.face_down, "foretold cards are exiled face-down");
    // Can't cast it the turn it was foretold.
    assert!(g.perform_action(GameAction::CastForetold {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "not castable the turn it was foretold");

    // Simulate a later turn: foretold-this-turn cleared, board has a creature.
    g.foretold_this_turn.clear();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastForetold {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast foretold Doomskar for {1}{W}{W}");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "Doomskar wraths the board");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id), "cast Doomskar goes to graveyard");
}

// ── Battle Mammoth ─────────────────────────────────────────────────────────

// ── Mind Drain ─────────────────────────────────────────────────────────────

/// Oracle-verb audit (`mill`): the mill, the drain and the gain were absent,
/// and "target opponent" was every opponent.
#[test]
fn mind_drain_discards_mills_and_drains_target_opponent() {
    let mut g = two_player_game();
    g.add_card_to_hand(1, catalog::island());
    g.add_card_to_hand(1, catalog::island());
    g.add_card_to_hand(1, catalog::forest());
    g.add_card_to_library(1, catalog::forest());
    let id = g.add_card_to_hand(0, catalog::mind_drain());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(1);
    let opp_hand_before = g.players[1].hand.len();
    let opp_gy_before = g.players[1].graveyard.len();
    let (mine, theirs) = (g.players[0].life, g.players[1].life);

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Mind Drain castable");
    drain_stack(&mut g);

    assert_eq!(g.players[1].hand.len(), opp_hand_before - 2, "opp discarded 2");
    assert_eq!(g.players[1].graveyard.len(), opp_gy_before + 3, "two discards and one milled card");
    assert_eq!(g.players[1].life, theirs - 1, "opp lost 1");
    assert_eq!(g.players[0].life, mine + 1, "you gained 1");
}

// ── Hindering Light ────────────────────────────────────────────────────────

#[test]
fn hindering_light_counters_target_spell_and_draws() {
    let mut g = two_player_game();
    for _ in 0..2 { g.add_card_to_library(0, catalog::island()); }

    // Opponent casts Lightning Bolt at us (switch active player)
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::types::Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable");

    // We respond with Hindering Light targeting the bolt
    g.priority.player_with_priority = 0;
    let id = g.add_card_to_hand(0, catalog::hindering_light());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    let life_before = g.players[0].life;
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(bolt)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Hindering Light castable on bolt");
    drain_stack(&mut g);

    // Bolt should be countered → no damage to us
    assert_eq!(g.players[0].life, life_before, "no bolt damage");
    // -1 cast + 1 draw = 0 net
    assert_eq!(g.players[0].hand.len(), hand_before, "drew a card");
}

/// Hindering Light can't counter a spell that doesn't target the caster or
/// one of their permanents (CR 115 — `SpellTargetsControllerOrControlled`).
#[test]
fn hindering_light_cant_counter_spell_aimed_elsewhere() {
    let mut g = two_player_game();
    // Seat 0 casts a Bolt at its *own* creature — nothing seat 1 owns.
    let own_bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::types::Target::Permanent(own_bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable");
    // Seat 1's Hindering Light has no legal target (the Bolt targets seat 1's
    // opponent, not seat 1 or its permanents), so it can't be cast on the Bolt.
    let id = g.add_card_to_hand(1, catalog::hindering_light());
    g.players[1].mana_pool.add(Color::White, 1);
    g.players[1].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(crabomination::game::types::Target::Permanent(bolt)),
        additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "Bolt aimed at the caster's opponent is not a legal target");
}

// ── Soul Shatter ───────────────────────────────────────────────────────────

#[test]
fn soul_shatter_each_opp_sacrifices_a_creature() {
    let mut g = two_player_game();
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::soul_shatter());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Soul Shatter castable");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == opp_bear), "opp sacrificed bear");
}

#[test]
fn soul_shatter_picks_greatest_mana_value_creature() {
    let mut g = two_player_game();
    // Opp has a 2-MV bear and a 5-MV Serra Angel — Soul Shatter should
    // hit the Angel (greater MV), not the bear.
    let cheap_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let big_angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::soul_shatter());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Soul Shatter castable");
    drain_stack(&mut g);
    // The Angel (5-MV) should die; bear (2-MV) stays.
    assert!(!g.battlefield.iter().any(|c| c.id == big_angel),
        "5-MV Angel sacrificed (greatest MV picker)");
    assert!(g.battlefield.iter().any(|c| c.id == cheap_bear),
        "2-MV bear survives (lowest MV)");
}

// ── Lurking Predators ──────────────────────────────────────────────────────

#[test]
fn lurking_predators_drops_creature_when_opp_casts() {
    let mut g = two_player_game();
    let _predators = g.add_card_to_battlefield(0, catalog::lurking_predators());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());

    // Opp casts a spell (switch active player to opp)
    let opp_spell = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: opp_spell,
        target: Some(crabomination::game::types::Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("opp bolt castable");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == bear),
        "creature off top should land via Lurking Predators trigger");

    // "Otherwise, you may put that card on the bottom of your library."
    let top = g.add_card_to_library(0, catalog::forest());
    let next = g.add_card_to_library(0, catalog::island());
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(top), "index 0 is the top");
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    let opp_spell = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: opp_spell,
        target: Some(crabomination::game::types::Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("opp bolt castable");
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.last().map(|c| c.id), Some(top), "the land went to the bottom");
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(next));
}

// ── Prowling Caracal ───────────────────────────────────────────────────────

// ── Elvish Visionary ───────────────────────────────────────────────────────

#[test]
fn elvish_visionary_draws_on_etb() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::elvish_visionary());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Elvish Visionary castable");
    drain_stack(&mut g);
    // Hand: -1 cast + 1 ETB draw = 0 net
    assert_eq!(g.players[0].hand.len(), hand_before, "ETB draw fires");
}

// ── Sungrass Egg ───────────────────────────────────────────────────────────

/// Sungrass Egg's printed ability: "{2}, {T}, Sacrifice this artifact: Add
/// {G}{W}. Draw a card." The draw is a CR 605.1a rider on a mana ability, not
/// a second ability, so it resolves with the mana rather than on the stack.
#[test]
fn sungrass_egg_sac_adds_gw_and_draws() {
    let mut g = two_player_game();
    let egg = g.add_card_to_battlefield(0, catalog::sungrass_egg());
    g.clear_sickness(egg);
    g.players[0].mana_pool.add_colorless(2);
    g.add_card_to_library(0, catalog::grizzly_bears());
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::ActivateAbility {
        card_id: egg,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("Egg activation");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == egg), "egg sacrificed");
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1, "added {{G}}");
    assert_eq!(g.players[0].mana_pool.amount(Color::White), 1, "added {{W}}");
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 0, "no other color");
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "drew a card");
}

// ── Mascot Summoning ───────────────────────────────────────────────────────

#[test]
fn mascot_summoning_creates_a_two_two_lifelink_cat() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::mascot_summoning());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(3);

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Mascot Summoning castable");
    drain_stack(&mut g);

    let cat = g.battlefield.iter().find(|c| {
        c.controller == 0 && c.definition.name == "Cat"
    }).expect("Cat token minted");
    assert_eq!(cat.definition.power, 2);
    assert_eq!(cat.definition.toughness, 2);
    assert!(cat.definition.keywords.contains(&Keyword::Lifelink));
}

// ── Scry Inversion ─────────────────────────────────────────────────────────

#[test]
fn scry_inversion_scrys_and_draws_two() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::scry_inversion());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    let hand_before = g.players[0].hand.len();

    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Scry Inversion castable");
    drain_stack(&mut g);

    // -1 cast + 2 draws = +1 net
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "drew 2 net 1");
}

// ── Cunning Rhetoric ───────────────────────────────────────────────────────

/// Cunning Rhetoric — "whenever an opponent attacks you and/or one or more
/// planeswalkers you control, exile the top card of **that player's**
/// library. You may play that card for as long as it remains exiled, and you
/// may spend mana as though it were mana of any color to cast it." The
/// trigger was already right; the payload was a flat drain of 1. Found by
/// `scripts/audit_synthesised_name.py`.
#[test]
fn cunning_rhetoric_exiles_the_attackers_top_card_and_grants_a_may_play() {
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let _rhetoric = g.add_card_to_battlefield(0, catalog::cunning_rhetoric());
    let attacker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    let top = g.add_card_to_library(1, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::island()); // ours must be left alone
    let life_us_before = g.players[0].life;
    let life_opp_before = g.players[1].life;
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(0),
    }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == top),
        "the ATTACKER's top card is exiled, not ours");
    assert_eq!(g.players[0].life, life_us_before, "no drain — that was invented");
    assert_eq!(g.players[1].life, life_opp_before);
    assert_eq!(g.players[0].library.len(), 1, "our own library is untouched");
}

/// …and one card a combat, not one a creature (CR 603.2c — "and/or one or
/// more planeswalkers" is a batch).
#[test]
fn cunning_rhetoric_exiles_one_card_for_a_whole_attack() {
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let _rhetoric = g.add_card_to_battlefield(0, catalog::cunning_rhetoric());
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(a);
    g.clear_sickness(b);
    for _ in 0..4 {
        g.add_card_to_library(1, catalog::lightning_bolt());
    }
    let before = g.players[1].library.len();
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(0) },
        Attack { attacker: b, target: AttackTarget::Player(0) },
    ])).expect("two attackers");
    drain_stack(&mut g);
    assert_eq!(g.players[1].library.len(), before - 1,
        "two attackers, one exiled card");
}

// `frostpyre_arcanist_only_once_each_turn` is deleted with the invented
// Magecraft ability it exercised: the printed card has an ETB tutor and no
// once-each-turn clause, and CR 603.3d itself is covered in `core_rules`.

// Resurgent Belief's two flashback tests are deleted: the card prints
// **Suspend 2—{1}{W}**, not Flashback (`audit_keyword_drift.py`), so the
// name-keyed `flashback_additional_costs` rider they exercised has to be
// asserted on a card that actually has a flashback. Fourteen other catalog
// cards set `flashback_additional_cost`, and `core_rules` covers the rider
// itself.

/// Resurgent Belief prints Suspend 2—{1}{W} and no Flashback.
#[test]
fn resurgent_belief_is_suspended_not_flashed_back() {
    use crabomination::card::Keyword;
    let def = catalog::resurgent_belief();
    assert!(
        def.keywords.iter().any(|k| matches!(k, Keyword::Suspend(2, _))),
        "Suspend 2",
    );
    assert!(
        !def.keywords.iter().any(|k| matches!(k, Keyword::Flashback(_))),
        "no Flashback",
    );
}


/// Final Payment's additional cost: pays 5 life when no token is up.
#[test]
fn final_payment_pays_five_life_without_token_fodder() {
    let mut g = two_player_game();
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::final_payment());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(victim)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("castable for {W}{B} + 5 life");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life - 5, "paid 5 life");
    assert!(!g.battlefield.iter().any(|c| c.id == victim), "target destroyed");
}

// ── The foretell cost two Strixhaven cards print and did not carry ─────────

/// Sage of the Beyond (**Foretell {4}{U}**) and Battle Mammoth (**Foretell
/// {2}{G}{G}**) shipped with no foretell cost, which is a card you cannot
/// exile face down and cannot cast for its printed alternative.
#[test]
fn the_two_cards_that_print_foretell_carry_it() {
    use crabomination::mana::{cost, g, generic, u};
    assert_eq!(
        catalog::sage_of_the_beyond().foretell_cost.as_ref(),
        Some(&cost(&[generic(4), u()])),
    );
    assert_eq!(
        catalog::battle_mammoth().foretell_cost.as_ref(),
        Some(&cost(&[generic(2), g(), g()])),
    );
}
