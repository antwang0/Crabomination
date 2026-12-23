//! Functionality tests for the LCI batch — Descend / fathomless descent and
//! assorted commons riding existing primitives.

use crabomination::catalog;
use crabomination::card::{CounterType, Keyword};
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::*;
use crabomination::mana::Color;

/// Souls of the Lost is */*+1 = permanent cards in your graveyard.
#[test]
fn souls_of_the_lost_pt_tracks_graveyard_permanents() {
    let mut g = two_player_game();
    let soul = g.add_card_to_battlefield(0, catalog::souls_of_the_lost());
    // Empty graveyard → 0/1.
    let c = g.computed_permanent(soul).unwrap();
    assert_eq!((c.power, c.toughness), (0, 1));
    // Three permanent cards + an instant → power 3, toughness 4 (instant ignored).
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let c = g.computed_permanent(soul).unwrap();
    assert_eq!((c.power, c.toughness), (3, 4));
}

/// Souls of the Lost's additional cost is "discard a card or sacrifice a
/// permanent" (CR 601.2b): with an empty hand the sacrifice pays it.
#[test]
fn souls_of_the_lost_sacrifices_a_permanent_with_no_card_to_discard() {
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].hand.clear();
    let land = g.add_card_to_battlefield(0, catalog::swamp());
    let soul = g.add_card_to_hand(0, catalog::souls_of_the_lost());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: soul, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("sacrifice pays it");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).is_none(), "the Swamp was sacrificed");
    assert!(g.battlefield_find(soul).is_some());
}

/// Frilled Cave-Wurm gets +2/+0 only with 4+ permanent cards in the graveyard.
#[test]
fn frilled_cave_wurm_descend_4_pump() {
    let mut g = two_player_game();
    let wurm = g.add_card_to_battlefield(0, catalog::frilled_cave_wurm());
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    assert_eq!(g.computed_permanent(wurm).unwrap().power, 2, "descend 3 → base 2/5");
    g.add_card_to_graveyard(0, catalog::grizzly_bears()); // → 4
    assert_eq!(g.computed_permanent(wurm).unwrap().power, 4, "descend 4 → +2/+0");
}

/// Coati Scavenger returns a permanent card from the graveyard on ETB once
/// descend 4 is active.
#[test]
fn coati_scavenger_descend_4_recurs_permanent() {
    let mut g = two_player_game();
    for _ in 0..4 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    let coati = g.add_card_to_hand(0, catalog::coati_scavenger());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: coati, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    // One bear returned to hand (the ETB trigger auto-targets a gy permanent card).
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Grizzly Bears"), "recurred a creature");
}

/// Acolyte of Aclazotz drains 1 by tapping and sacrificing another permanent.
#[test]
fn acolyte_of_aclazotz_drains_on_sac() {
    let mut g = two_player_game();
    let acolyte = g.add_card_to_battlefield(0, catalog::acolyte_of_aclazotz());
    g.clear_sickness(acolyte);
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let start = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: acolyte, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, start - 1, "opponent lost 1");
}

/// Poison Dart Frog's {2} ability grants deathtouch until end of turn.
#[test]
fn poison_dart_frog_grants_deathtouch() {
    let mut g = two_player_game();
    let frog = g.add_card_to_battlefield(0, catalog::poison_dart_frog());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(2);
    // Ability index 1 is the {2}: deathtouch (index 0 is the mana ability).
    g.perform_action(GameAction::ActivateAbility {
        card_id: frog, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.computed_permanent(frog).unwrap().keywords().contains(&Keyword::Deathtouch));
}

/// Bitter Triumph destroys a creature after its discard additional cost.
#[test]
fn bitter_triumph_destroys_with_discard_cost() {
    let mut g = two_player_game();
    let bt = g.add_card_to_hand(0, catalog::bitter_triumph());
    g.add_card_to_hand(0, catalog::grizzly_bears()); // discard fodder
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bt, target: Some(Target::Permanent(foe)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == foe), "target destroyed");
}

/// Cavern Stomper's activated ability makes it unblockable by power-2 creatures.
#[test]
fn cavern_stomper_grants_evasion() {
    let mut g = two_player_game();
    let stomper = g.add_card_to_battlefield(0, catalog::cavern_stomper());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: stomper, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(
        g.computed_permanent(stomper).unwrap().keywords().contains(&Keyword::CantBeBlockedByPowerAtMost(2)),
    );
}

/// Panicked Altisaur taps to deal 2 to each opponent.
#[test]
fn panicked_altisaur_pings_each_opponent() {
    let mut g = two_player_game();
    let dino = g.add_card_to_battlefield(0, catalog::panicked_altisaur());
    g.clear_sickness(dino);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let start = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: dino, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, start - 2);
}

/// Plundering Pirate makes a Treasure on ETB.
#[test]
fn plundering_pirate_makes_treasure() {
    let mut g = two_player_game();
    let pirate = g.add_card_to_hand(0, catalog::plundering_pirate());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: pirate, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Treasure"));
}

/// Miner's Guidewing's death trigger makes a creature you control explore (puts
/// a +1/+1 counter when a nonland is revealed).
#[test]
fn miners_guidewing_dies_triggers_explore() {
    let mut g = two_player_game();
    let wing = g.add_card_to_battlefield(0, catalog::miners_guidewing());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Stack a nonland on top so the explore yields a +1/+1 counter.
    let nid = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(nid, catalog::grizzly_bears(), 0));
    g.remove_to_graveyard_with_triggers(wing);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(bear).unwrap().counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0),
        1,
        "explore put a +1/+1 counter",
    );
}

/// Echo of Dusk gains +1/+1 and lifelink at descend 4.
#[test]
fn echo_of_dusk_descend_4_lifelink() {
    let mut g = two_player_game();
    let echo = g.add_card_to_battlefield(0, catalog::echo_of_dusk());
    assert_eq!(g.computed_permanent(echo).unwrap().power, 2, "base 2/2 below descend 4");
    for _ in 0..4 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    let cp = g.computed_permanent(echo).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "descend 4 → +1/+1");
    assert!(cp.keywords().contains(&Keyword::Lifelink), "descend 4 → lifelink");
}

/// CR 700.11 — a permanent card hitting the graveyard sets descended_this_turn;
/// a noncreature spell card does not.
#[test]
fn descended_this_turn_tracks_permanent_cards() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(!g.players[0].descended_this_turn);
    // Milling an instant doesn't count as descending.
    let nid = g.next_id();
    g.players[0].send_to_graveyard(crabomination::card::CardInstance::new(nid, catalog::lightning_bolt(), 0));
    assert!(!g.players[0].descended_this_turn, "instant card → not descended");
    // A creature dying does.
    g.remove_to_graveyard_with_triggers(bear);
    assert!(g.players[0].descended_this_turn, "permanent card → descended");
}

/// Hermitic Nautilus pumps +3/-3 with its {1}{U} ability.
#[test]
fn hermitic_nautilus_pumps() {
    let mut g = two_player_game();
    let naut = g.add_card_to_battlefield(0, catalog::hermitic_nautilus());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: naut, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    let cp = g.computed_permanent(naut).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 1), "1/4 +3/-3 → 4/1");
}

/// Deep Goblin Skulltaker grows at end step only if you descended this turn.
#[test]
fn deep_goblin_skulltaker_end_step_descend_counter() {
    let mut g = two_player_game();
    let gob = g.add_card_to_battlefield(0, catalog::deep_goblin_skulltaker());
    g.active_player_idx = 0;
    // No descend yet → end step adds nothing.
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(gob).unwrap().counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0), 0);
    // Descend this turn, then the next end step adds a +1/+1 counter.
    g.players[0].descended_this_turn = true;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(gob).unwrap().counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0), 1);
}

/// Dinotomaton's ETB grants a creature you control menace.
#[test]
fn dinotomaton_etb_grants_menace() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let dino = g.add_card_to_hand(0, catalog::dinotomaton());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: dino, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Menace));
}

/// Market Gnome draws a card and gains life when it dies.
#[test]
fn market_gnome_death_value() {
    let mut g = two_player_game();
    let gnome = g.add_card_to_battlefield(0, catalog::market_gnome());
    let nid = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(nid, catalog::grizzly_bears(), 0));
    let hand = g.players[0].hand.len();
    let life = g.players[0].life;
    g.remove_to_graveyard_with_triggers(gnome);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "drew a card");
    assert_eq!(g.players[0].life, life + 1, "gained 1 life");
}

// ── Caves (LandType::Cave) ──────────────────────────────────────────────────

/// A Hidden Cave enters tapped and taps for its color.
#[test]
fn hidden_cave_enters_tapped_then_taps_for_color() {
    let mut g = two_player_game();
    let cave = g.move_card_to_battlefield_for_test(0, catalog::hidden_cataract());
    assert!(g.battlefield_find(cave).unwrap().tapped, "Hidden Cataract enters tapped");
    g.battlefield.iter_mut().find(|c| c.id == cave).unwrap().tapped = false;
    g.perform_action(GameAction::ActivateAbility {
        card_id: cave, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("tap for blue");
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 1, "adds blue");
}

/// Volatile Fault sacrifices itself to destroy a nonbasic land an opponent
/// controls.
#[test]
fn volatile_fault_destroys_opponent_nonbasic_land() {
    let mut g = two_player_game();
    let fault = g.add_card_to_battlefield(0, catalog::volatile_fault());
    let victim = g.add_card_to_battlefield(1, catalog::captivating_cave());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: fault, ability_index: 1, target: Some(Target::Permanent(victim)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate sac ability");
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).is_none(), "opponent's nonbasic land destroyed");
    assert!(g.battlefield_find(fault).is_none(), "Volatile Fault sacrificed as a cost");
}

/// "That player may search their library for a basic land card, put it onto
/// the battlefield, then shuffle. You create a Treasure token." Both riders
/// were omitted (`audit_oracle_verbs.py`'s `search_library` class); the
/// search belongs to the *victim*, so their basic sits in their library.
#[test]
fn volatile_fault_replaces_the_land_and_mints_a_treasure() {
    let mut g = two_player_game();
    let fault = g.add_card_to_battlefield(0, catalog::volatile_fault());
    let victim = g.add_card_to_battlefield(1, catalog::captivating_cave());
    g.add_card_to_library(1, catalog::island());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: fault, ability_index: 1, target: Some(Target::Permanent(victim)),
        additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate sac ability");
    drain_stack(&mut g);
    assert!(
        g.battlefield.iter().any(|c| c.controller == 1 && c.definition.name == "Island"),
        "the victim fetched a basic onto their own battlefield"
    );
    assert!(
        g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Treasure"),
        "and you get the Treasure"
    );
}

/// Spelunking makes lands you control enter untapped, overriding an
/// enters-tapped static.
#[test]
fn spelunking_overrides_enters_tapped() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::spelunking());
    let cave = g.move_card_to_battlefield_for_test(0, catalog::hidden_cataract());
    assert!(!g.battlefield_find(cave).unwrap().tapped, "Spelunking → land enters untapped");
}

/// Spelunking's ETB draws, then may put a land from hand onto the
/// battlefield; "if you put a Cave onto the battlefield this way, you gain
/// 4 life" (the rider it shipped without — oracle-verb audit, `gain_life`).
#[test]
fn spelunking_etb_gains_four_for_a_cave() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears()); // the draw
    let cave = g.add_card_to_hand(0, catalog::hidden_cataract());
    let life = g.players[0].life;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![cave])]));
    g.move_card_to_battlefield_for_test(0, catalog::spelunking());
    drain_stack(&mut g);
    let cave_card = g.battlefield_find(cave).expect("Cave put onto the battlefield");
    assert!(!cave_card.tapped, "enters untapped");
    assert_eq!(g.players[0].life, life + 4, "a Cave gains 4");
}

/// Forgotten Monument grants other Caves you control a pay-1-life any-color
/// mana ability (surfaced as a virtual activated ability past the printed set).
#[test]
fn forgotten_monument_grants_other_caves_any_color_mana() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::forgotten_monument());
    let other = g.add_card_to_battlefield(0, catalog::captivating_cave());
    g.players[0].life = 20;
    // Captivating Cave has 3 printed abilities; the granted ability is index 3.
    g.perform_action(GameAction::ActivateAbility {
        card_id: other, ability_index: 3, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("granted mana ability");
    assert_eq!(g.players[0].mana_pool.total(), 1, "produced 1 mana of any color");
    assert_eq!(g.players[0].life, 19, "paid 1 life");
}

/// Sanguine Evangelist's battle cry pumps other attackers; ETB makes a Bat.
#[test]
fn sanguine_evangelist_battle_cry_and_bat() {
    let mut g = two_player_game();
    let evangelist = g.add_card_to_hand(0, catalog::sanguine_evangelist());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: evangelist, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Bat" && c.controller == 0), "ETB Bat token");
}

/// Family Reunion (mode 0) pumps your creatures +1/+1.
#[test]
fn family_reunion_pumps_your_team() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::family_reunion());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: Some(0), x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 3, "+1/+1");
}

/// Bartolomé del Presidio grows by sacrificing another creature.
#[test]
fn bartolome_sacrifices_for_counter() {
    let mut g = two_player_game();
    let barto = g.add_card_to_battlefield(0, catalog::bartolome_del_presidio());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: barto, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("sac ability");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "fodder sacrificed");
    assert_eq!(g.computed_permanent(barto).unwrap().power, 3, "2/1 + counter = 3/2");
}

/// Captain Storm puts a +1/+1 counter on a Pirate when an artifact enters.
#[test]
fn captain_storm_counters_pirate_on_artifact_etb() {
    let mut g = two_player_game();
    let storm = g.add_card_to_battlefield(0, catalog::captain_storm_cosmium_raider());
    let thopter = g.add_card_to_hand(0, catalog::ornithopter());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: thopter, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast artifact");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(storm).unwrap().power, 3, "Pirate grew from artifact ETB");
}

/// Bedrock Tortoise grants your creatures hexproof only during your turn, and
/// makes your T>P creatures assign combat damage by toughness.
#[test]
fn bedrock_tortoise_turn_hexproof_and_toughness_damage() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let tortoise = g.add_card_to_battlefield(0, catalog::bedrock_tortoise());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Your turn → hexproof on your creatures.
    g.active_player_idx = 0;
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Hexproof), "hexproof on your turn");
    // Opponent's turn → no hexproof.
    g.active_player_idx = 1;
    assert!(!g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Hexproof), "no hexproof off-turn");
    // The 0/6 tortoise (T>P) assigns combat damage by toughness.
    assert!(g.computed_permanent(tortoise).unwrap().keywords().contains(&Keyword::AssignsCombatDamageByGreaterToughness));
}

/// Amalia explores on lifegain; at exactly 20 power she wraths the board.
#[test]
fn amalia_explores_on_lifegain_and_wraths_at_20() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let amalia = g.add_card_to_battlefield(0, catalog::amalia_benavides_aguirre());
    // 17 +1/+1 counters → base 2 + 17 = 19 power.
    g.battlefield_find_mut(amalia).unwrap().add_counters(CounterType::PlusOnePlusOne, 17);
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Two nonlands on top: Revitalize draws one, the explore reveals the other.
    for _ in 0..2 { let id = g.next_id(); g.players[0].add_to_library_top(id, catalog::grizzly_bears()); }
    let revit = g.add_card_to_hand(0, catalog::revitalize());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: revit, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Revitalize");
    drain_stack(&mut g);
    // Explore pushed Amalia to power 20, wrathing the board.
    assert_eq!(g.computed_permanent(amalia).unwrap().power, 20, "explore counter → power 20");
    assert!(g.battlefield_find(victim).is_none(), "other creatures destroyed at power 20");
    assert!(g.battlefield_find(amalia).is_some(), "Amalia survives her own wrath");
}

/// Jadelight Spelunker explores X times on ETB (X nonland reveals → X counters).
#[test]
fn jadelight_spelunker_explores_x_times() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let js = g.add_card_to_hand(0, catalog::jadelight_spelunker());
    for _ in 0..2 { let id = g.next_id(); g.players[0].add_to_library_top(id, catalog::grizzly_bears()); }
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: js, target: None, additional_targets: vec![], mode: None, x_value: Some(2),
    }).expect("cast with X=2");
    drain_stack(&mut g);
    let c = g.battlefield_find(js).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!(c, 2, "explored twice → two +1/+1 counters");
}

/// Staggering Size pumps a creature +3/+3 and grants trample.
#[test]
fn staggering_size_pumps_and_tramples() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::staggering_size());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (5, 5), "+3/+3");
    assert!(cp.keywords().contains(&Keyword::Trample), "gained trample");
}

/// Compass Gnome searches a Cave onto the top of the library on ETB.
#[test]
fn compass_gnome_tutors_cave_to_top() {
    let mut g = two_player_game();
    let cave_id = g.add_card_to_library(0, catalog::captivating_cave());
    g.move_card_to_battlefield_for_test(0, catalog::compass_gnome());
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(cave_id), "Cave placed on top");
}

/// Gargantuan Leech's affinity for Caves reduces its cost by {1} per Cave.
#[test]
fn gargantuan_leech_affinity_for_caves() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::captivating_cave());
    g.add_card_to_battlefield(0, catalog::promising_vein());
    g.add_card_to_graveyard(0, catalog::volatile_fault()); // a Cave in the graveyard
    let leech = g.add_card_to_hand(0, catalog::gargantuan_leech());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    // {7}{B} - (2 battlefield + 1 graveyard Caves) = {4}{B}.
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: leech, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast at the Cave-reduced cost");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == leech), "Leech resolved");
}

/// Terror Tide shrinks all creatures by the number of permanent cards in your
/// graveyard.
#[test]
fn terror_tide_mass_minus_x() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    for _ in 0..2 { g.add_card_to_graveyard(0, catalog::grizzly_bears()); } // descent 2
    let spell = g.add_card_to_hand(0, catalog::terror_tide());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    // 2/2 - 2/2 = 0/0 → both die as a state-based action.
    assert!(g.battlefield_find(mine).is_none() && g.battlefield_find(foe).is_none(), "both shrank to 0/0 and died");
}

/// Dusk Legion Duelist draws when +1/+1 counters land on it (once per turn).
#[test]
fn dusk_legion_duelist_draws_on_counter() {
    let mut g = two_player_game();
    let duelist = g.add_card_to_battlefield(0, catalog::dusk_legion_duelist());
    g.add_card_to_library(0, catalog::grizzly_bears());
    let before = g.players[0].hand.len();
    g.battlefield_find_mut(duelist).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    g.dispatch_triggers_for_events(&[GameEvent::CounterAdded {
        card_id: duelist, counter_type: CounterType::PlusOnePlusOne, count: 1, placer: None,
    }]);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), before + 1, "drew off the counter trigger");
}

/// Over the Edge (mode 0) destroys a target artifact.
#[test]
fn over_the_edge_destroys_artifact() {
    let mut g = two_player_game();
    let art = g.add_card_to_battlefield(1, catalog::ornithopter());
    let spell = g.add_card_to_hand(0, catalog::over_the_edge());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(art)), additional_targets: vec![], mode: Some(0), x_value: None,
    }).expect("cast mode 0");
    drain_stack(&mut g);
    assert!(g.battlefield_find(art).is_none(), "artifact destroyed");
}

/// Pugnacious Hammerskull stuns itself when it attacks as your only Dinosaur.
#[test]
fn pugnacious_hammerskull_stuns_when_alone() {
    let mut g = two_player_game();
    let dino = g.add_card_to_battlefield(0, catalog::pugnacious_hammerskull());
    g.clear_sickness(dino);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: dino, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(dino).unwrap().counter_count(crabomination::card::CounterType::Stun), 1, "stunned (no other Dino)");
}

/// Sentry of the Underworld regenerates for {W}{B} and 3 life.
#[test]
fn sentry_of_the_underworld_regenerates() {
    let mut g = two_player_game();
    let sentry = g.add_card_to_battlefield(0, catalog::sentry_of_the_underworld());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].life = 20;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: sentry, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("regenerate ability");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 17, "paid 3 life");
    assert_eq!(g.battlefield_find(sentry).unwrap().regeneration_shields, 1, "stamped a regen shield");
}

/// Sunshot Militia taps two helpers to ping each opponent.
#[test]
fn sunshot_militia_taps_two_to_ping() {
    let mut g = two_player_game();
    let militia = g.add_card_to_battlefield(0, catalog::sunshot_militia());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::ornithopter());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let start = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: militia, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("tap-two ability");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, start - 1, "each opponent took 1");
}

// ── LCI batch (modern_decks): new commons & uncommons ────────────────────────

use crabomination::game::{Attack, AttackTarget, Target};

/// Helper: pass priority until the given step.
fn to_step(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// Acrobatic Leap pumps +1/+3, grants flying, and untaps the target.
#[test]
fn acrobatic_leap_pumps_and_untaps() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    let spell = g.add_card_to_hand(0, catalog::acrobatic_leap());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 5), "+1/+3");
    assert!(cp.keywords().contains(&Keyword::Flying), "gains flying");
    assert!(!g.battlefield_find(bear).unwrap().tapped, "untapped");
}

/// Petrify makes the enchanted creature unable to attack or block.
#[test]
fn petrify_locks_down_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let aura = g.add_card_to_hand(0, catalog::petrify());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: aura, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert!(cp.keywords().contains(&Keyword::CantAttack) && cp.keywords().contains(&Keyword::CantBlock), "locked");
}

/// Ray of Ruin exiles the target creature.
#[test]
fn ray_of_ruin_exiles() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::ray_of_ruin());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(foe)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe).is_none() && g.exile.iter().any(|c| c.id == foe), "exiled");
}

/// Scampering Surveyor tutors a basic land onto the battlefield tapped.
#[test]
fn scampering_surveyor_ramps_tapped() {
    let mut g = two_player_game();
    let forest = g.add_card_to_library(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(forest))]));
    g.move_card_to_battlefield_for_test(0, catalog::scampering_surveyor());
    drain_stack(&mut g);
    let forest = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name == "Forest");
    assert!(forest.is_some_and(|c| c.tapped), "Forest entered tapped");
}

/// Seeker of Sunlight explores when its activated ability resolves.
#[test]
fn seeker_of_sunlight_explores() {
    let mut g = two_player_game();
    let seeker = g.add_card_to_battlefield(0, catalog::seeker_of_sunlight());
    g.add_card_to_library(0, catalog::forest()); // land → to hand
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: seeker, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Forest"), "explored land to hand");
}

/// Mischievous Pup bounces another permanent you control on entry.
#[test]
fn mischievous_pup_bounces_own() {
    let mut g = two_player_game();
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.move_card_to_battlefield_for_test(0, catalog::mischievous_pup());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == other), "bounced to hand");
}

/// Nurturing Bristleback makes a 3/3 Dinosaur token on entry.
#[test]
fn nurturing_bristleback_makes_dino() {
    let mut g = two_player_game();
    g.move_card_to_battlefield_for_test(0, catalog::nurturing_bristleback());
    drain_stack(&mut g);
    let tok = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name == "Dinosaur" && c.is_token);
    assert!(tok.is_some_and(|c| (c.definition.power, c.definition.toughness) == (3, 3)), "3/3 Dino token");
}

/// Soaring Sandwing gains 3 life on entry.
#[test]
fn soaring_sandwing_gains_life() {
    let mut g = two_player_game();
    g.players[0].life = 20;
    g.move_card_to_battlefield_for_test(0, catalog::soaring_sandwing());
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 23, "gained 3");
}

/// Rampaging Spiketail pumps a creature you control and grants indestructible.
#[test]
fn rampaging_spiketail_pumps_and_shields() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.move_card_to_battlefield_for_test(0, catalog::rampaging_spiketail());
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!(cp.power, 4, "+2/+0");
    assert!(cp.keywords().contains(&Keyword::Indestructible), "indestructible");
}

/// Tinker's Tote makes two Gnomes and can sacrifice for 3 life.
#[test]
fn tinkers_tote_gnomes_and_sac() {
    let mut g = two_player_game();
    let tote = g.move_card_to_battlefield_for_test(0, catalog::tinkers_tote());
    drain_stack(&mut g);
    let gnomes = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Gnome").count();
    assert_eq!(gnomes, 2, "two Gnomes");
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].life = 20;
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: tote, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("sac");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 23, "gained 3 from sac");
    assert!(g.battlefield_find(tote).is_none(), "sacrificed");
}

/// Primordial Gnawer discovers 3 when it dies.
#[test]
fn primordial_gnawer_discovers_on_death() {
    let mut g = two_player_game();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt()); // MV 1 ≤ 3
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)])); // decline free cast → to hand
    let gnawer = g.add_card_to_battlefield(0, catalog::primordial_gnawer());
    g.remove_to_graveyard_with_triggers(gnawer);
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == bolt), "discovered card to hand");
}

/// Mephitic Draught draws and loses 1 life on entry and on death.
#[test]
fn mephitic_draught_etb_and_death() {
    let mut g = two_player_game();
    for _ in 0..2 { g.add_card_to_library(0, catalog::island()); }
    g.players[0].life = 20;
    let draught = g.move_card_to_battlefield_for_test(0, catalog::mephitic_draught());
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 19, "lost 1 on ETB");
    g.remove_to_graveyard_with_triggers(draught);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 18, "lost 1 on death");
}

/// Staunch Crewmate digs four and takes an artifact/Pirate.
#[test]
fn staunch_crewmate_digs() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::grizzly_bears()); }
    let art = g.add_card_to_library(0, catalog::ornithopter()); // top, an artifact
    g.move_card_to_battlefield_for_test(0, catalog::staunch_crewmate());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == art), "took the artifact");
}

/// Malamet Brawler grants trample to a target attacker.
#[test]
fn malamet_brawler_grants_trample() {
    let mut g = two_player_game();
    let brawler = g.add_card_to_battlefield(0, catalog::malamet_brawler());
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(brawler);
    g.clear_sickness(ally);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: brawler, target: AttackTarget::Player(1) },
        Attack { attacker: ally, target: AttackTarget::Player(1) },
    ])).expect("attack");
    drain_stack(&mut g);
    assert!(g.computed_permanent(ally).unwrap().keywords().contains(&Keyword::Trample), "ally gained trample");
}

/// Malamet Veteran adds a counter when attacking with descend 4 active.
#[test]
fn malamet_veteran_descend_counter() {
    let mut g = two_player_game();
    let vet = g.add_card_to_battlefield(0, catalog::malamet_veteran());
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for _ in 0..4 { g.add_card_to_graveyard(0, catalog::grizzly_bears()); } // descend 4
    g.clear_sickness(vet);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: vet, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(ally).unwrap().counter_count(CounterType::PlusOnePlusOne), 1, "counter added");
}

/// Enterprising Scallywag makes a Treasure at end step if you descended.
#[test]
fn enterprising_scallywag_treasure_on_descend() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::enterprising_scallywag());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.players[0].descended_this_turn = true;
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Treasure"), "made a Treasure");
}

/// Careening Mine Cart makes a Treasure when it attacks (crewed).
#[test]
fn careening_mine_cart_treasure_on_attack() {
    let mut g = two_player_game();
    let cart = g.add_card_to_battlefield(0, catalog::careening_mine_cart());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(cart);
    g.clear_sickness(bear);
    g.perform_action(GameAction::Crew { vehicle: cart, crew_creatures: vec![bear] }).expect("crew");
    drain_stack(&mut g);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: cart, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Treasure"), "made a Treasure");
}

/// The Belligerent's attack trigger grants a turn-scoped "play lands and cast
/// spells from the top of your library" permission (CR 401.6).
#[test]
fn the_belligerent_grants_play_from_top() {
    let mut g = two_player_game();
    let veh = g.add_card_to_battlefield(0, catalog::the_belligerent());
    let bear1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear2 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(veh);
    let top = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(top, catalog::lightning_bolt(), 0));
    g.perform_action(GameAction::Crew { vehicle: veh, crew_creatures: vec![bear1, bear2] }).expect("crew");
    drain_stack(&mut g);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: veh, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert!(g.players[0].play_from_top_this_turn, "permission set");
    assert!(g.library_top_playable(0, top), "top card is now castable");
}

/// Bonehoard Dracosaur exiles the top two at upkeep and mints a Dinosaur for
/// the exiled land and a Treasure for the exiled nonland.
#[test]
fn bonehoard_dracosaur_upkeep_exiles_and_makes_tokens() {
    let mut g = two_player_game();
    let dino = g.add_card_to_battlefield(0, catalog::bonehoard_dracosaur());
    // Top two: a land then a nonland.
    let nonland = g.next_id();
    g.players[0].add_to_library_top(nonland, catalog::grizzly_bears());
    let land = g.next_id();
    g.players[0].add_to_library_top(land, catalog::forest());
    g.active_player_idx = 0;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == land && c.may_play_until.is_some()), "land exiled with may-play");
    assert!(g.exile.iter().any(|c| c.id == nonland && c.may_play_until.is_some()), "nonland exiled with may-play");
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Dinosaur").count(), 1,
        "a 3/1 Dinosaur for the exiled land",
    );
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Treasure").count(), 1,
        "a Treasure for the exiled nonland",
    );
    let _ = dino;
}

/// The Ancient One can't attack until you have eight permanent cards in your
/// graveyard (Descend 8, CR 508.1a).
#[test]
fn the_ancient_one_descend_gate() {
    let mut g = two_player_game();
    let one = g.add_card_to_battlefield(0, catalog::the_ancient_one());
    g.clear_sickness(one);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    assert!(
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: one, target: AttackTarget::Player(1) }])).is_err(),
        "can't attack below descend 8",
    );
    for _ in 0..8 {
        let id = g.next_id();
        g.players[0].send_to_graveyard(crabomination::card::CardInstance::new(id, catalog::grizzly_bears(), 0));
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: one, target: AttackTarget::Player(1) }]))
        .expect("attacks with descend 8");
}

/// The Ancient One's {2}{U}{B} loot mills the target player by the discarded
/// card's mana value. CR 603.7 — "when you discard a card this way" is a
/// reflexive trigger: the ability has no target, and the player is targeted
/// after the discard, on its own stack object.
#[test]
fn the_ancient_one_mills_by_discarded_mv() {
    let mut g = two_player_game();
    let one = g.add_card_to_battlefield(0, catalog::the_ancient_one());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    // Stock the opponent's library so it can be milled.
    for _ in 0..10 {
        let id = g.next_id();
        g.players[1].add_to_library_top(id, catalog::grizzly_bears());
    }
    // Empty hand + a known {1}{G} card on top → draw it, then it's the only
    // card to discard, so the mill reads its mana value (2).
    g.players[0].hand.clear();
    let top = g.next_id();
    g.players[0].add_to_library_top(top, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: one, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    g.resolve_top_of_stack().expect("loot resolves");
    assert_eq!(g.stack.len(), 1, "the mill waits on the stack as a reflexive trigger");
    drain_stack(&mut g);
    assert_eq!(g.players[1].graveyard.len(), 2, "milled by discarded mana value (Grizzly Bears = 2)");
}

/// Brazen Blademaster pumps when attacking with two+ artifacts.
#[test]
fn brazen_blademaster_artifact_pump() {
    let mut g = two_player_game();
    let bm = g.add_card_to_battlefield(0, catalog::brazen_blademaster());
    g.add_card_to_battlefield(0, catalog::ornithopter());
    g.add_card_to_battlefield(0, catalog::ornithopter());
    g.clear_sickness(bm);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bm, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(bm).unwrap().power, 4, "+2/+1 from two artifacts");
}

/// Burning Sun Cavalry pumps on attack while you control a Dinosaur.
#[test]
fn burning_sun_cavalry_dino_pump() {
    let mut g = two_player_game();
    let knight = g.add_card_to_battlefield(0, catalog::burning_sun_cavalry());
    g.add_card_to_battlefield(0, catalog::nurturing_bristleback()); // a Dinosaur
    g.clear_sickness(knight);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: knight, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(knight).unwrap().power, 3, "+1/+1 with a Dino");
}

/// Hotfoot Gnome grants haste to another creature.
#[test]
fn hotfoot_gnome_grants_haste() {
    let mut g = two_player_game();
    let gnome = g.add_card_to_battlefield(0, catalog::hotfoot_gnome());
    let fresh = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(gnome);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: gnome, ability_index: 0, target: Some(Target::Permanent(fresh)), additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.computed_permanent(fresh).unwrap().keywords().contains(&Keyword::Haste), "gained haste");
}

/// Bug fix: the bot's ability picker read "another target creature" with no
/// source, so with no other creature of its own it named the Gnome itself and
/// the activation was refused. Asked with the source, the pick is legal.
#[test]
fn hotfoot_gnome_bot_pick_is_another_creature() {
    let mut g = two_player_game();
    let gnome = g.add_card_to_battlefield(0, catalog::hotfoot_gnome());
    g.clear_sickness(gnome);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let eff = g.battlefield_find(gnome).unwrap().definition.activated_abilities[0].effect.clone();
    assert_eq!(g.auto_target_for_ability(&eff, 0, gnome), Some(Target::Permanent(bear)));
}

/// Fungal Fortitude gives +2/+0 and returns the creature tapped when it dies.
#[test]
fn fungal_fortitude_returns_on_death() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_hand(0, catalog::fungal_fortitude());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: aura, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 4, "+2/+0");
    g.battlefield_find_mut(bear).unwrap().damage = 99;
    let events = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    let back = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name == "Grizzly Bears");
    assert!(back.is_some_and(|c| c.tapped), "returned tapped");
}

/// Armored Kincaller gains 3 life when you control another Dinosaur.
#[test]
fn armored_kincaller_gains_life_with_dino() {
    let mut g = two_player_game();
    g.players[0].life = 20;
    g.add_card_to_battlefield(0, catalog::nurturing_bristleback()); // a Dinosaur
    g.move_card_to_battlefield_for_test(0, catalog::armored_kincaller());
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 23, "gained 3 with another Dino");
}

/// Armored Kincaller's other route: reveal a Dinosaur card from your hand.
#[test]
fn armored_kincaller_gains_life_revealing_a_dino() {
    for (in_hand, life) in [(true, 23), (false, 20)] {
        let mut g = two_player_game();
        g.players[0].life = 20;
        if in_hand {
            g.add_card_to_hand(0, catalog::nurturing_bristleback());
        }
        g.move_card_to_battlefield_for_test(0, catalog::armored_kincaller());
        drain_stack(&mut g);
        assert_eq!(g.players[0].life, life);
    }
}


/// Brackish Blunder bounces; a tapped target also yields a Map.
#[test]
fn brackish_blunder_map_when_tapped() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(foe).unwrap().tapped = true;
    let spell = g.add_card_to_hand(0, catalog::brackish_blunder());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(foe)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.players[1].hand.iter().any(|c| c.id == foe), "bounced");
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Map"), "Map for tapped target");
}

/// Bloodthorn Flail equips for +2/+1.
#[test]
fn bloodthorn_flail_equips() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let flail = g.add_card_to_battlefield(0, catalog::bloodthorn_flail());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::Equip { equipment: flail, target: bear }).expect("equip");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 3), "+2/+1");
}

/// Bloodthorn Flail's "Equip—Pay {3} or discard a card": with no mana, a card
/// from hand pays; with neither, the equip fails cleanly.
#[test]
fn bloodthorn_flail_equips_by_discarding_without_mana() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let flail = g.add_card_to_battlefield(0, catalog::bloodthorn_flail());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].hand.clear();
    assert!(g.perform_action(GameAction::Equip { equipment: flail, target: bear }).is_err(), "nothing to pay with");
    let card = g.add_card_to_hand(0, catalog::island());
    g.perform_action(GameAction::Equip { equipment: flail, target: bear }).expect("equip by discard");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == card), "the discard paid");
    assert_eq!(g.computed_permanent(bear).unwrap().power, 4);
}

/// Diamond Pick-Axe is indestructible and its bearer makes Treasure on attack.
#[test]
fn diamond_pick_axe_treasure_on_attack() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let axe = g.add_card_to_battlefield(0, catalog::diamond_pick_axe());
    assert!(g.computed_permanent(axe).unwrap().keywords().contains(&Keyword::Indestructible));
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Equip { equipment: axe, target: bear }).expect("equip");
    drain_stack(&mut g);
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Treasure"), "made a Treasure");
}

/// Pirate Hat's bearer loots when it attacks.
#[test]
fn pirate_hat_loots_on_attack() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hat = g.add_card_to_battlefield(0, catalog::pirate_hat());
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_hand(0, catalog::grizzly_bears()); // discard fodder
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Equip { equipment: hat, target: bear }).expect("equip");
    drain_stack(&mut g);
    let hand_before = g.players[0].hand.len();
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    // Loot = draw 1, discard 1 → net hand size unchanged, but the drawn Island is in hand.
    assert_eq!(g.players[0].hand.len(), hand_before, "loot is net-zero");
}

/// Triumphant Chomp deals max(2, greatest Dinosaur power) — floored at 2 with no
/// Dino, scaled up by a big one.
#[test]
fn triumphant_chomp_scales_with_dino() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    // No Dinosaur → deals 2, kills the 2/2.
    let spell = g.add_card_to_hand(0, catalog::triumphant_chomp());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(foe)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe).is_none(), "2 damage with no Dino killed the 2/2");

    // With a 5/5 Dinosaur you control, a 2/3 takes 5 and dies.
    g.add_card_to_battlefield(0, catalog::nurturing_bristleback()); // 5/5 Dino
    let foe2 = g.add_card_to_battlefield(1, catalog::sentry_of_the_underworld()); // 2/3
    let spell2 = g.add_card_to_hand(0, catalog::triumphant_chomp());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell2, target: Some(Target::Permanent(foe2)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe2).is_none(), "5 damage from the Dino killed the 2/3");
}

// ── LCI batch 2 (modern_decks) ───────────────────────────────────────────────

/// Ruin-Lurker Bat scries at end step when you descended.
#[test]
fn ruin_lurker_bat_scry_on_descend() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::ruin_lurker_bat());
    g.add_card_to_library(0, catalog::island());
    g.players[0].descended_this_turn = true;
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    // Scry ran (no panic); library intact.
    assert_eq!(g.players[0].library.len(), 1);
}

/// Join the Dead is -5/-5, or -10/-10 with descend 4.
#[test]
fn join_the_dead_scales_with_descend() {
    let mut g = two_player_game();
    // Without descend: a 7/6 survives -5/-5 (→ 2/1).
    let big = g.add_card_to_battlefield(1, catalog::trumpeting_carnosaur()); // 7/6
    let spell = g.add_card_to_hand(0, catalog::join_the_dead());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(big)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(big).is_some(), "7/6 survives -5/-5 with no descend");
    // Now with descend 4 active, -10/-10 kills it.
    let big2 = g.add_card_to_battlefield(1, catalog::trumpeting_carnosaur());
    for _ in 0..4 { g.add_card_to_graveyard(0, catalog::grizzly_bears()); }
    let spell2 = g.add_card_to_hand(0, catalog::join_the_dead());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell2, target: Some(Target::Permanent(big2)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(big2).is_none(), "-10/-10 with descend 4 kills the 5/5");
}

/// Ancestors' Aid pumps with first strike and makes a Treasure.
#[test]
fn ancestors_aid_pumps_and_treasure() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::ancestors_aid());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!(cp.power, 4, "+2/+0");
    assert!(cp.keywords().contains(&Keyword::FirstStrike), "first strike");
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Treasure"), "Treasure");
}

/// River Herald Guide explores on entry.
#[test]
fn river_herald_guide_explores() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    g.move_card_to_battlefield_for_test(0, catalog::river_herald_guide());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Forest"), "explored land to hand");
}

/// Might of the Ancestors pumps a creature at the beginning of combat.
#[test]
fn might_of_the_ancestors_combat_pump() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::might_of_the_ancestors());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!(cp.power, 4, "+2/+0");
    assert!(cp.keywords().contains(&Keyword::Vigilance), "vigilance");
}

/// Walk with the Ancestors returns a permanent card from the graveyard.
#[test]
fn walk_with_the_ancestors_recurs() {
    let mut g = two_player_game();
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::walk_with_the_ancestors());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == bear), "returned to hand");
}

/// Vanguard of the Rose gains indestructible by sacrificing another permanent.
#[test]
fn vanguard_of_the_rose_sac_for_indestructible() {
    let mut g = two_player_game();
    let vanguard = g.add_card_to_battlefield(0, catalog::vanguard_of_the_rose());
    let fodder = g.add_card_to_battlefield(0, catalog::ornithopter());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: vanguard, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "fodder sacrificed");
    assert!(g.computed_permanent(vanguard).unwrap().keywords().contains(&Keyword::Indestructible));
    assert!(g.battlefield_find(vanguard).unwrap().tapped, "tapped itself");
}

/// Daring Discovery stops up to three blockers and discovers.
#[test]
fn daring_discovery_locks_blockers() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)])); // discover → to hand
    let spell = g.add_card_to_hand(0, catalog::daring_discovery());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(foe)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.computed_permanent(foe).unwrap().keywords().contains(&Keyword::CantBlock), "can't block");
}

/// Attentive Sunscribe scries when it becomes tapped.
#[test]
fn attentive_sunscribe_scry_on_tap() {
    let mut g = two_player_game();
    let scribe = g.add_card_to_battlefield(0, catalog::attentive_sunscribe());
    g.add_card_to_library(0, catalog::island());
    g.battlefield_find_mut(scribe).unwrap().tapped = true;
    g.dispatch_triggers_for_events(&[GameEvent::PermanentTapped { card_id: scribe, actor: None, as_attacker: false }]);
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.len(), 1, "scry kept the card (no panic)");
}


/// Self-Reflection copies a creature you control.
#[test]
fn self_reflection_copies_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::self_reflection());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let bears = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Grizzly Bears").count();
    assert_eq!(bears, 2, "original + token copy");
}

/// Canonized in Blood adds a counter at end step on descend.
#[test]
fn canonized_in_blood_descend_counter() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::canonized_in_blood());
    g.players[0].descended_this_turn = true;
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 1, "counter added");
}

/// Earthshaker Dreadmaw draws for each other Dinosaur you control.
#[test]
fn earthshaker_dreadmaw_draws_per_dino() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::nurturing_bristleback()); // a Dino
    g.add_card_to_battlefield(0, catalog::river_herald_guide()); // not a Dino
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let hand0 = g.players[0].hand.len();
    g.move_card_to_battlefield_for_test(0, catalog::earthshaker_dreadmaw());
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand0 + 1, "drew 1 for the one other Dinosaur");
}

/// Threefold Thunderhulk enters as a 3/3 and mints Gnomes equal to its power.
#[test]
fn threefold_thunderhulk_mints_gnomes() {
    let mut g = two_player_game();
    let hulk = g.move_card_to_battlefield_for_test(0, catalog::threefold_thunderhulk());
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(hulk).unwrap().power, 3, "0/0 + three counters = 3/3");
    let gnomes = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Gnome").count();
    assert_eq!(gnomes, 3, "minted Gnomes equal to power");
}

/// Tectonic Hazard pings each opponent and their creatures for 1.
#[test]
fn tectonic_hazard_pings_opponent_board() {
    let mut g = two_player_game();
    let x1 = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::tectonic_hazard());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[1].life = 20;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 19, "opponent took 1");
    assert_eq!(g.battlefield_find(x1).unwrap().damage, 1, "opponent creature took 1");
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 0, "your creature untouched");
}

/// Soulcoil Viper reanimates a graveyard creature with a finality counter.
#[test]
fn soulcoil_viper_reanimates_with_finality() {
    let mut g = two_player_game();
    let viper = g.add_card_to_battlefield(0, catalog::soulcoil_viper());
    let dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.clear_sickness(viper);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: viper, ability_index: 0, target: Some(Target::Permanent(dead)), additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    let back = g.battlefield_find(dead).expect("reanimated");
    assert_eq!(back.counter_count(CounterType::Finality), 1, "entered with a finality counter");
    assert!(g.battlefield_find(viper).is_none(), "viper sacrificed");
}

/// Itzquinth's ETB: pay {2}, then the reflexive bite chooses its two targets at
/// resolution and a Dinosaur you control deals its power to another creature.
#[test]
fn itzquinth_reflexive_bite_after_paying() {
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let itz = g.add_card_to_battlefield(0, catalog::itzquinth_firstborn_of_gishath()); // 2/3 Dino
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2 opponent
    g.players[0].mana_pool.add(Color::Red, 2); // pay {2} (generic)
    g.fire_self_etb_triggers(itz, 0);
    drain_stack(&mut g);
    assert!(g.battlefield_find(prey).is_none(), "bit for 2 — opponent creature died");
    assert!(g.battlefield_find(itz).is_some(), "Itzquinth still in play");
}

/// Declining Itzquinth's {2} skips the reflexive bite entirely.
#[test]
fn itzquinth_declined_no_bite() {
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    let itz = g.add_card_to_battlefield(0, catalog::itzquinth_firstborn_of_gishath());
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.fire_self_etb_triggers(itz, 0);
    drain_stack(&mut g);
    assert!(g.battlefield_find(prey).is_some(), "no payment → no bite");
}

/// Glorifier of Suffering: sacrifice another creature, then support 2 puts a
/// +1/+1 counter on each of up to two creatures (chosen after the sacrifice).
#[test]
fn glorifier_sacrifice_then_support_two() {
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let glor = g.add_card_to_battlefield(0, catalog::glorifier_of_suffering());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let keeper = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.fire_self_etb_triggers(glor, 0);
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none() || g.battlefield_find(keeper).is_none(),
        "one creature was sacrificed");
    let counters: i32 = g.battlefield.iter().filter(|c| c.controller == 0)
        .map(|c| c.counter_count(CounterType::PlusOnePlusOne) as i32).sum();
    assert_eq!(counters, 2, "support 2 placed two +1/+1 counters");
}

/// Wary Thespian surveils on enter and on death (no-panic coverage).
#[test]
fn wary_thespian_surveils_enter_and_die() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    let wt = g.move_card_to_battlefield_for_test(0, catalog::wary_thespian());
    drain_stack(&mut g);
    g.add_card_to_library(0, catalog::forest());
    g.remove_to_graveyard_with_triggers(wt);
    drain_stack(&mut g);
    assert!(g.battlefield_find(wt).is_none(), "died");
}

/// Huatli's Final Strike pumps your creature +1/+0 and bites an opponent's.
#[test]
fn huatlis_final_strike_pumps_and_bites() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2 → 3/2
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let spell = g.add_card_to_hand(0, catalog::huatlis_final_strike());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(prey)], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(prey).is_none(), "bitten for 3 (2+1) → dead");
}

/// Ghalta's ETB cheats creature cards out of hand onto the battlefield.
#[test]
fn ghalta_drops_creatures_from_hand() {
    let mut g = two_player_game();
    let a = g.add_card_to_hand(0, catalog::grizzly_bears());
    let b = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.add_card_to_hand(0, catalog::lightning_bolt()); // noncreature stays
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![a, b])]));
    let before = g.battlefield.iter().filter(|c| c.controller == 0).count();
    g.move_card_to_battlefield_for_test(0, catalog::ghalta_stampede_tyrant());
    drain_stack(&mut g);
    let after = g.battlefield.iter().filter(|c| c.controller == 0).count();
    assert_eq!(after - before, 3, "Ghalta + two creature cards entered; the bolt stayed in hand");
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Lightning Bolt"));
}

/// Deeproot Pilgrimage mints a Merfolk when one or more of your nontoken
/// Merfolk become tapped.
#[test]
fn deeproot_pilgrimage_on_merfolk_tap() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::deeproot_pilgrimage());
    let scout = g.add_card_to_battlefield(0, catalog::cenote_scout()); // Merfolk
    g.battlefield_find_mut(scout).unwrap().tapped = true;
    g.dispatch_triggers_for_events(&[GameEvent::PermanentTapped { card_id: scout, actor: None, as_attacker: false }]);
    drain_stack(&mut g);
    let merfolk = g.battlefield.iter()
        .filter(|c| c.controller == 0 && c.definition.name == "Merfolk").count();
    assert_eq!(merfolk, 1, "tapping a Merfolk minted a Merfolk token");

    // CR 603.2c — "one or more … become tapped": two Merfolk tapped at once
    // are one trigger.
    let a = g.add_card_to_battlefield(0, catalog::cenote_scout());
    let b = g.add_card_to_battlefield(0, catalog::cenote_scout());
    for id in [a, b] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    g.dispatch_triggers_for_events(&[
        GameEvent::PermanentTapped { card_id: a, actor: None, as_attacker: false },
        GameEvent::PermanentTapped { card_id: b, actor: None, as_attacker: false },
    ]);
    drain_stack(&mut g);
    let merfolk = g.battlefield.iter()
        .filter(|c| c.controller == 0 && c.definition.name == "Merfolk").count();
    assert_eq!(merfolk, 2, "one more token for the batch of two");
}

/// Chupacabra Echo's ETB shrinks an opponent's creature by your graveyard's
/// permanent-card count.
#[test]
fn chupacabra_echo_descend_shrink() {
    let mut g = two_player_game();
    for _ in 0..2 { g.add_card_to_graveyard(0, catalog::grizzly_bears()); } // descend 2
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let echo = g.add_card_to_battlefield(0, catalog::chupacabra_echo());
    g.fire_self_etb_triggers(echo, 0);
    drain_stack(&mut g);
    // -2/-2 on a 2/2 → dead (0/0 SBA).
    assert!(g.battlefield_find(prey).is_none(), "shrunk to 0/0 and died");
}

/// Quicksand Whirlpool exiles a creature and costs {3} less vs a tapped one.
#[test]
fn quicksand_whirlpool_exiles_and_discounts() {
    let mut g = two_player_game();
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(victim).unwrap().tapped = true;
    let spell = g.add_card_to_hand(0, catalog::quicksand_whirlpool());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 3); // {3}{W} after the {3} tapped discount
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(victim)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast at discount");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == victim), "exiled the tapped creature");
}

/// Huatli's Snubhorn is a 2/2 Dinosaur with vigilance.
#[test]
fn huatlis_snubhorn_is_vigilant_dino() {
    let mut g = two_player_game();
    let s = g.add_card_to_battlefield(0, catalog::huatlis_snubhorn());
    let cp = g.computed_permanent(s).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 2));
    assert!(cp.keywords().contains(&Keyword::Vigilance));
}

/// Pantlaza discovers off a Dinosaur entering (X = its toughness).
#[test]
fn pantlaza_discovers_on_dino_etb() {
    let mut g = two_player_game();
    // Stack a cheap nonland so discover 4 finds something to dig to.
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::pantlaza_sun_favored());
    let lib_before = g.players[0].library.len();
    let dino = g.add_card_to_battlefield(0, catalog::huatlis_snubhorn()); // toughness 2
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id: dino }]);
    drain_stack(&mut g);
    assert!(g.players[0].library.len() < lib_before, "discover dug into the library");
}

/// Stalactite Stalker's sac ability shrinks a creature by its (LKI) power.
#[test]
fn stalactite_stalker_sac_shrinks() {
    let mut g = two_player_game();
    let stalker = g.add_card_to_battlefield(0, catalog::stalactite_stalker()); // 1/1
    g.battlefield_find_mut(stalker).unwrap().add_counters(CounterType::PlusOnePlusOne, 1); // → 2/2
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(stalker);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: stalker, ability_index: 0, target: Some(Target::Permanent(prey)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate sac");
    drain_stack(&mut g);
    assert!(g.battlefield_find(stalker).is_none(), "sacrificed");
    assert!(g.battlefield_find(prey).is_none(), "-2/-2 killed the 2/2");
}

/// Glimpse the Core (mode 2) reanimates a Cave from the graveyard, tapped.
#[test]
fn glimpse_the_core_returns_cave() {
    let mut g = two_player_game();
    let cave = g.add_card_to_graveyard(0, catalog::captivating_cave());
    let spell = g.add_card_to_hand(0, catalog::glimpse_the_core());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(cave)),
        additional_targets: vec![], mode: Some(1), x_value: None,
    }).expect("cast mode 1");
    drain_stack(&mut g);
    let back = g.battlefield_find(cave).expect("Cave returned");
    assert!(back.tapped, "entered tapped");
}

/// Reckless Detective's attack cost — discard a card, or sacrifice an
/// artifact instead — draws a card and pumps it +2/+0.
#[test]
fn reckless_detective_attack_loots_and_pumps() {
    for with_artifact in [false, true] {
        let mut g = two_player_game();
        g.add_card_to_library(0, catalog::grizzly_bears());
        let det = g.add_card_to_battlefield(0, catalog::reckless_detective()); // 0/3
        let ring = with_artifact.then(|| g.add_card_to_battlefield(0, catalog::sol_ring()));
        g.add_card_to_hand(0, catalog::grizzly_bears()); // to discard
        g.clear_sickness(det);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
        let hand_before = g.players[0].hand.len();
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
            attacker: det, target: crabomination::game::types::AttackTarget::Player(1),
        }])).expect("attack");
        drain_stack(&mut g);
        let gain = if with_artifact { 1 } else { 0 };
        assert_eq!(g.players[0].hand.len(), hand_before + gain, "drew 1, paid with the artifact or a card");
        assert_eq!(ring.and_then(|r| g.battlefield_find(r)).map(|c| c.id), None, "the artifact was sacrificed");
        assert_eq!(g.computed_permanent(det).unwrap().power, 2, "+2/+0 this turn");
    }
}

/// Idol of the Deep King's ETB deals 2 to any target.
#[test]
fn idol_of_the_deep_king_pings() {
    let mut g = two_player_game();
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    g.players[1].life = 20;
    let idol = g.add_card_to_battlefield(0, catalog::idol_of_the_deep_king());
    g.fire_self_etb_triggers(idol, 0);
    drain_stack(&mut g);
    // The ping hit a hostile target — the opponent's creature or their face.
    let hit_creature = g.battlefield_find(prey).is_none();
    let hit_face = g.players[1].life == 18;
    assert!(hit_creature || hit_face, "dealt 2 to an opponent target");
}

/// Calamitous Tide bounces up to two creatures and loots (draw 2, discard 1).
#[test]
fn calamitous_tide_bounces_and_loots() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::calamitous_tide());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 6);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(a)),
        additional_targets: vec![Target::Permanent(b)], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(a).is_none() && g.battlefield_find(b).is_none(), "both bounced");
    // cast 1 (spell left hand) then draw 2 discard 1 → net +1 vs pre-cast hand.
    assert_eq!(g.players[0].hand.len(), hand_before, "drew 2, discarded 1, spent the spell");
}

/// Hidden Grotto surveils on ETB (no-panic) and taps for colorless.
#[test]
fn hidden_grotto_etb_surveils() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    let grotto = g.move_card_to_battlefield_for_test(0, catalog::hidden_grotto());
    drain_stack(&mut g);
    assert!(g.battlefield_find(grotto).is_some(), "land entered and surveiled");
}

/// Glimpse the Core's modal entries render non-empty labels (Search/Move) for
/// the client mode-picker (effect_short_text coverage).
#[test]
fn glimpse_the_core_modal_labels_render() {
    use crabomination::effect::Effect;
    let def = catalog::glimpse_the_core();
    let Effect::ChooseMode(modes) = &def.effect else { panic!("modal") };
    for m in modes {
        assert!(!m.effect_short_text().is_empty(), "every mode renders a label");
    }
    assert!(modes[0].effect_short_text().contains("search"), "mode 0 = library tutor");
}

/// Hulking Bugbear is a 3/3 with haste.
#[test]
fn hulking_bugbear_has_haste() {
    let mut g = two_player_game();
    let b = g.add_card_to_battlefield(0, catalog::hulking_bugbear());
    let cp = g.computed_permanent(b).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3));
    assert!(cp.keywords().contains(&Keyword::Haste));
}

/// Etali's Favor attaches, discovers, and pumps the enchanted creature +1/+1.
#[test]
fn etalis_favor_attaches_and_pumps() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears()); // discover fodder
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let aura = g.add_card_to_hand(0, catalog::etalis_favor());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: aura, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast aura");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "+1/+1 from the Aura");
    assert!(cp.keywords().contains(&Keyword::Trample));
}

/// Volcanic Geyser deals X to any target.
#[test]
fn volcanic_geyser_deals_x() {
    let mut g = two_player_game();
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let spell = g.add_card_to_hand(0, catalog::volcanic_geyser());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 4); // {2}{R}{R} → X=2
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(prey)),
        additional_targets: vec![], mode: None, x_value: Some(2),
    }).expect("cast X=2");
    drain_stack(&mut g);
    assert!(g.battlefield_find(prey).is_none(), "X=2 killed the 2/2");
}

/// Sorcerous Spyglass names a card on ETB (Pithing Needle's ability lock).
#[test]
fn sorcerous_spyglass_names_a_card() {
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::NamedCard("Soulcoil Viper".into())]));
    let glass = g.add_card_to_hand(0, catalog::sorcerous_spyglass());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: glass, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast for {2}");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(glass).and_then(|c| c.named_card.as_deref()),
        Some("Soulcoil Viper"),
        "ETB stamps the named card for the ability lock");
}

/// Dusk Rose Reliquary sacrifices a permanent and exiles an opponent's creature
/// until it leaves; the exile returns when the Reliquary is destroyed.
#[test]
fn dusk_rose_reliquary_exiles_until_leaves() {
    let mut g = two_player_game();
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::dusk_rose_reliquary());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(victim)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast (sacrifices fodder)");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "fodder sacrificed as additional cost");
    assert!(g.exile.iter().any(|c| c.id == victim), "opponent's creature exiled");
    // Destroy the Reliquary → the exiled creature returns.
    let reliquary = g.battlefield.iter().find(|c| c.definition.name == "Dusk Rose Reliquary").unwrap().id;
    g.remove_to_graveyard_with_triggers(reliquary);
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).is_some(), "exiled creature returned when the Reliquary left");
}

/// Digsite Conservator's sac ability exiles cards from a graveyard.
#[test]
fn digsite_conservator_exiles_graveyard() {
    let mut g = two_player_game();
    let mut ids = vec![];
    for _ in 0..3 { ids.push(g.add_card_to_graveyard(1, catalog::grizzly_bears())); }
    let dig = g.add_card_to_battlefield(0, catalog::digsite_conservator());
    // CR 603.3 — the sacrificed source's own dies trigger (pay {4}: discover)
    // resolves before the ability it paid for; with no mana it isn't asked
    // (CR 118.3), so the first answer is the exile pick.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(ids)]));
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let gy_before = g.players[1].graveyard.len();
    g.perform_action(GameAction::ActivateAbility {
        card_id: dig, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("sac to exile");
    drain_stack(&mut g);
    assert!(g.battlefield_find(dig).is_none(), "sacrificed");
    assert!(g.players[1].graveyard.len() < gy_before, "exiled cards from the opponent's graveyard");
}

/// Malamet Battle Glyph: a freshly-entered creature gets a counter, then fights.
#[test]
fn malamet_battle_glyph_buffs_fresh_then_fights() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.battlefield_find_mut(mine).unwrap().entered_turn = Some(g.turn_number); // "entered this turn"
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let spell = g.add_card_to_hand(0, catalog::malamet_battle_glyph());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(foe)], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    // mine became 3/3 (counter) and dealt 3 to the 2/2 → foe dies; mine takes 2, survives.
    assert!(g.battlefield_find(foe).is_none(), "foe died to the buffed fighter");
    assert!(g.battlefield_find(mine).is_some(), "buffed 3/3 survived the 2-damage fight back");
}

/// Volatile Wanderglyph loots when it becomes tapped.
#[test]
fn volatile_wanderglyph_loots_on_tap() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let glyph = g.add_card_to_battlefield(0, catalog::volatile_wanderglyph());
    g.add_card_to_hand(0, catalog::grizzly_bears()); // to discard
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let hand_before = g.players[0].hand.len();
    g.battlefield_find_mut(glyph).unwrap().tapped = true;
    g.dispatch_triggers_for_events(&[GameEvent::PermanentTapped { card_id: glyph, actor: None, as_attacker: false }]);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand_before, "discarded 1, drew 1");
}

/// Deconstruction Hammer equips for +1/+1.
#[test]
fn deconstruction_hammer_equips() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let hammer = g.add_card_to_battlefield(0, catalog::deconstruction_hammer());
    g.players[0].mana_pool.add(Color::White, 1);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Equip { equipment: hammer, target: bear }).expect("equip");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "+1/+1 from the Hammer");
}

/// ...and grants "{3}, {T}, Sacrifice this: Destroy target artifact or
/// enchantment", whose sacrifice is the **Equipment**, not its bearer
/// (`audit_oracle_verbs.py`, `destroy` class — the ability was omitted as
/// "equipment can't grant activated abilities yet", which it can).
#[test]
fn deconstruction_hammer_grants_a_sacrifice_this_destroy() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let hammer = g.add_card_to_battlefield(0, catalog::deconstruction_hammer());
    let victim = g.add_card_to_battlefield(1, catalog::sol_ring());
    g.players[0].mana_pool.add(Color::White, 1);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Equip { equipment: hammer, target: bear }).expect("equip");
    drain_stack(&mut g);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: bear, ability_index: 0,
        target: Some(crabomination::game::types::Target::Permanent(victim)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("the bearer activates the granted ability");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().all(|c| c.id != victim), "Sol Ring destroyed");
    assert!(g.battlefield.iter().all(|c| c.id != hammer), "the Hammer paid the cost");
    assert!(g.battlefield.iter().any(|c| c.id == bear), "and its bearer did not");
}

/// Kindled Heroism pumps +1/+0, grants first strike, and scries.
#[test]
fn kindled_heroism_pumps_and_scries() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let spell = g.add_card_to_hand(0, catalog::kindled_heroism());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!(cp.power, 3, "+1/+0");
    assert!(cp.keywords().contains(&Keyword::FirstStrike));
}

/// Cosmium Blast deals 4 to an attacking creature.
#[test]
fn cosmium_blast_hits_attacker() {
    let mut g = two_player_game();
    let atk = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(atk);
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
        attacker: atk, target: crabomination::game::types::AttackTarget::Player(0),
    }])).expect("attack");
    let spell = g.add_card_to_hand(0, catalog::cosmium_blast());
    g.players[0].mana_pool.add(Color::White, 2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(atk)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast at attacker");
    drain_stack(&mut g);
    assert!(g.battlefield_find(atk).is_none(), "4 damage killed the attacker");
}

/// Thousand Moons Crackshot's attack reflexively taps a creature after {2}{W}.
#[test]
fn thousand_moons_crackshot_taps_on_attack() {
    let mut g = two_player_game();
    // Add prey first so the reflexive Tap's auto-target (first legal creature)
    // lands on it rather than the attacker.
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let crack = g.add_card_to_battlefield(0, catalog::thousand_moons_crackshot());
    g.clear_sickness(crack);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.players[0].mana_pool.add(Color::White, 3);
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
        attacker: crack, target: crabomination::game::types::AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(prey).unwrap().tapped, "reflexive tap landed after {{2}}{{W}}");
}

/// Fanatical Offering sacrifices a permanent, draws two, and makes a Map.
#[test]
fn fanatical_offering_sac_draw_map() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::fanatical_offering());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 2);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast (sacrifices fodder)");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "sacrificed as additional cost");
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "spent spell, drew 2 → net +1");
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Map"), "Map token");
}

/// Akawalli gets +2/+2 and trample once you've descended 4.
#[test]
fn akawalli_descend_4_buff() {
    let mut g = two_player_game();
    let aka = g.add_card_to_battlefield(0, catalog::akawalli_the_seething_tower());
    assert_eq!(g.computed_permanent(aka).unwrap().power, 3, "base 3/3 with empty graveyard");
    for _ in 0..4 { g.add_card_to_graveyard(0, catalog::grizzly_bears()); } // descend 4
    let cp = g.computed_permanent(aka).unwrap();
    assert_eq!((cp.power, cp.toughness), (5, 5), "descend 4 → +2/+2");
    assert!(cp.keywords().contains(&Keyword::Trample));
}

/// Envoy of Okinec Ahau mints a 1/1 Gnome for {4}{W}.
#[test]
fn envoy_okinec_ahau_makes_gnome() {
    let mut g = two_player_game();
    let envoy = g.add_card_to_battlefield(0, catalog::envoy_of_okinec_ahau());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: envoy, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Gnome" && c.is_token));
}

/// Confounding Riddle mode 0 digs four, keeping one and binning the rest.
#[test]
fn confounding_riddle_digs() {
    let mut g = two_player_game();
    for _ in 0..4 { g.add_card_to_library(0, catalog::island()); }
    let spell = g.add_card_to_hand(0, catalog::confounding_riddle());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: Some(0), x_value: None,
    }).expect("cast mode 0");
    drain_stack(&mut g);
    // -1 spell cast + 1 to hand = net unchanged; all four dug cards left the library.
    assert_eq!(g.players[0].hand.len(), hand_before, "kept one card");
    assert!(g.players[0].library.is_empty(), "dug all four off the top");
}

/// Oaken Siren taps for {U} restricted to artifact spells.
#[test]
fn oaken_siren_taps_for_artifact_mana() {
    let mut g = two_player_game();
    let siren = g.add_card_to_battlefield(0, catalog::oaken_siren());
    g.clear_sickness(siren);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: siren, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate mana ability");
    assert_eq!(g.players[0].mana_pool.restricted_total(), 1, "added restricted U");
    assert!(g.battlefield_find(siren).unwrap().tapped, "tapped for mana");
}

/// Ixalli's Lorekeeper taps for any color restricted to Dinosaur spells.
#[test]
fn ixallis_lorekeeper_taps_for_dino_mana() {
    let mut g = two_player_game();
    let keeper = g.add_card_to_battlefield(0, catalog::ixallis_lorekeeper());
    g.clear_sickness(keeper);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: keeper, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate mana ability");
    assert!(g.battlefield_find(keeper).unwrap().tapped, "tapped for mana");
    assert_eq!(g.players[0].mana_pool.restricted_total(), 1, "produced one restricted mana");
}

/// Runaway Boulder's ETB deals 6 to an opponent's creature.
#[test]
fn runaway_boulder_etb_burns() {
    let mut g = two_player_game();
    let target = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let boulder = g.add_card_to_hand(0, catalog::runaway_boulder());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(6);
    g.perform_action(GameAction::CastSpell {
        card_id: boulder, target: Some(Target::Permanent(target)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(target).is_none(), "6 damage killed it");
}

/// Another Chance returns up to two creature cards from the graveyard to hand.
#[test]
fn another_chance_returns_two_creatures() {
    let mut g = two_player_game();
    let a = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let b = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::lightning_bolt()); // non-creature, ignored
    let spell = g.add_card_to_hand(0, catalog::another_chance());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    // Decline the optional mill; pick both creatures ("up to two").
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false), DecisionAnswer::Cards(vec![a, b])]));
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == a), "first creature returned");
    assert!(g.players[0].hand.iter().any(|c| c.id == b), "second creature returned");
}

/// Unlucky Drop puts a creature onto its owner's library (defaults to bottom).
#[test]
fn unlucky_drop_bounces_to_library() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::unlucky_drop());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "left the battlefield");
    assert!(g.players[1].library.iter().any(|c| c.id == bear), "went to owner's library");
}

/// Curator of Sun's Creation re-discovers once per turn (CR 701.57 + the new
/// Discovered event).
#[test]
fn curator_of_suns_creation_rediscovers() {
    use crabomination::effect::{Effect, Value};
    let mut g = two_player_game();
    let curator = g.add_card_to_battlefield(0, catalog::curator_of_suns_creation());
    // Four cheap nonland cards on top so each discover hits immediately.
    for _ in 0..4 { g.add_card_to_library(0, catalog::grizzly_bears()); }
    g.active_player_idx = 0;
    let bears_before =
        g.battlefield.iter().filter(|c| c.definition.name == "Grizzly Bears").count();
    // AutoDecider now CASTS the discover hit for free (declining a free
    // spell was the old dead-keyword bug) → the bears resolve onto the
    // battlefield, once per discover.
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.source = Some(curator);
    let events = g.resolve_effect(&Effect::Discover { n: Value::Const(3), filter: None }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    // Initial discover + Curator's re-discover = two free bears cast.
    let bears_after =
        g.battlefield.iter().filter(|c| c.definition.name == "Grizzly Bears").count();
    assert_eq!(bears_after, bears_before + 2, "discovered and free-cast twice");
}

/// Didact Echo draws on ETB and gains flying at descend 4.
#[test]
fn didact_echo_draw_and_descend_flying() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let echo = g.add_card_to_hand(0, catalog::didact_echo());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(4);
    let before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: echo, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    // -1 spell + 1 drawn = net unchanged.
    assert_eq!(g.players[0].hand.len(), before);
    assert!(!g.computed_permanent(echo).unwrap().keywords().contains(&Keyword::Flying), "no flying yet");
    for _ in 0..4 { g.add_card_to_graveyard(0, catalog::grizzly_bears()); }
    assert!(g.computed_permanent(echo).unwrap().keywords().contains(&Keyword::Flying), "descend 4 → flying");
}

/// Broodrage Mycoid makes a Fungus at end step after descending.
#[test]
fn broodrage_mycoid_descend_end_step_token() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::broodrage_mycoid());
    g.active_player_idx = 0;
    // No descend yet → no token.
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.definition.name == "Fungus" && c.is_token), "no token without descend");
    g.players[0].descended_this_turn = true;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Fungus" && c.is_token), "token after descend");
}

/// Abyssal Gorestalker makes each player sacrifice two creatures.
#[test]
fn abyssal_gorestalker_mass_edict() {
    let mut g = two_player_game();
    let o1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let o2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let m1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let stalker = g.add_card_to_hand(0, catalog::abyssal_gorestalker());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: stalker, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    // Opponent loses both bears; you lose your one other creature (m1).
    assert!(g.battlefield_find(o1).is_none() && g.battlefield_find(o2).is_none(), "opp sacrificed two");
    assert!(g.battlefield_find(m1).is_none(), "you sacrificed your other creature");
}

/// Hoverstone Pilgrim bottoms a graveyard card.
#[test]
fn hoverstone_pilgrim_bottoms_graveyard_card() {
    let mut g = two_player_game();
    let pilgrim = g.add_card_to_battlefield(0, catalog::hoverstone_pilgrim());
    g.clear_sickness(pilgrim);
    let gy_card = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: pilgrim, ability_index: 0, target: Some(Target::Permanent(gy_card)), additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(!g.players[1].graveyard.iter().any(|c| c.id == gy_card), "left graveyard");
    assert!(g.players[1].library.iter().any(|c| c.id == gy_card), "on owner's library");
}

/// Scytheclaw Raptor burns a player who casts a spell on someone else's turn.
#[test]
fn scytheclaw_raptor_punishes_off_turn_casts() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::scytheclaw_raptor());
    // It's player 0's turn; player 1 casts an instant (off-turn for them).
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Red, 1);
    let life_before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("p1 casts off-turn");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life_before - 4, "raptor dealt 4 to the off-turn caster");
}

/// Seismic Monstrosaur sacs a land to draw.
#[test]
fn seismic_monstrosaur_sac_land_draw() {
    let mut g = two_player_game();
    let dino = g.add_card_to_battlefield(0, catalog::seismic_monstrosaur());
    g.clear_sickness(dino);
    let land = g.add_card_to_battlefield(0, catalog::mountain());
    g.add_card_to_library(0, catalog::island());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    let before = g.players[0].hand.len();
    g.perform_action(GameAction::ActivateAbility {
        card_id: dino, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).is_none(), "sacrificed a land");
    assert_eq!(g.players[0].hand.len(), before + 1, "drew a card");
}

/// Corpses of the Lost is a Skeleton lord that mints a Skeleton Pirate on ETB.
#[test]
fn corpses_of_the_lost_lords_and_makes_token() {
    let mut g = two_player_game();
    let enc = g.add_card_to_hand(0, catalog::corpses_of_the_lost());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: enc, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let pirate = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name == "Skeleton Pirate").map(|c| c.id).expect("token");
    // Lord buff: the 2/2 Skeleton Pirate becomes 3/2 with haste.
    let cp = g.computed_permanent(pirate).unwrap();
    assert_eq!(cp.power, 3, "+1/+0 lord");
    assert!(cp.keywords().contains(&Keyword::Haste), "haste from lord");
}

/// "At the beginning of your end step, if you descended this turn, you may
/// pay 1 life. If you do, return this enchantment to its owner's hand." It
/// shipped minting an invented 1/1 Skeleton instead (oracle-verb audit,
/// `return_to_hand` class).
#[test]
fn corpses_of_the_lost_returns_to_hand_after_descending() {
    let mut g = two_player_game();
    let enc = g.add_card_to_battlefield(0, catalog::corpses_of_the_lost());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    let life = g.players[0].life;
    // No descend yet: the end step asks nothing and the enchantment stays.
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(enc).is_some(), "no descend, no return");
    // A permanent card into the graveyard is a descend.
    g.remove_to_graveyard_with_triggers(bear);
    drain_stack(&mut g);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == enc), "paid 1 life, back to hand");
    assert_eq!(g.players[0].life, life - 1, "the life was paid");
    assert!(!g.battlefield.iter().any(|c| c.definition.name == "Skeleton"), "no invented token");
}

/// Malamet War Scribe pumps your team +2/+1 on ETB.
#[test]
fn malamet_war_scribe_team_pump() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let scribe = g.add_card_to_hand(0, catalog::malamet_war_scribe());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: scribe, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 3), "+2/+1 until EOT");
}

/// In the Presence of Ages digs four and keeps matching cards.
#[test]
fn in_the_presence_of_ages_digs() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::lightning_bolt());
    let spell = g.add_card_to_hand(0, catalog::in_the_presence_of_ages());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    let before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    // -1 spell + 2 kept (a creature and a land) = net +1; library emptied.
    assert_eq!(g.players[0].hand.len(), before + 1, "kept the creature and the land");
    assert!(g.players[0].library.is_empty());
}

/// Council of Echoes bounces a nonland permanent at descend 4.
#[test]
fn council_of_echoes_descend_bounce() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for _ in 0..4 { g.add_card_to_graveyard(0, catalog::grizzly_bears()); } // descend 4
    let council = g.add_card_to_hand(0, catalog::council_of_echoes());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: council, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "bounced");
    assert!(g.players[1].hand.iter().any(|c| c.id == bear), "to owner's hand");
}

/// Waylaying Pirates taps and stuns an opponent's permanent when you have an
/// artifact.
#[test]
fn waylaying_pirates_taps_and_stuns() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::ornithopter()); // an artifact you control
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let pirate = g.add_card_to_hand(0, catalog::waylaying_pirates());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: pirate, target: Some(Target::Permanent(prey)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let p = g.battlefield_find(prey).unwrap();
    assert!(p.tapped, "tapped");
    assert_eq!(p.counters.get(&CounterType::Stun).copied().unwrap_or(0), 1, "stunned");
}

/// Malamet Scythe flashes in and attaches itself, granting +2/+2.
#[test]
fn malamet_scythe_attaches_on_etb() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let scythe = g.add_card_to_hand(0, catalog::malamet_scythe());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    let id = g.perform_action(GameAction::CastSpell {
        card_id: scythe, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).map(|_| scythe).unwrap_or(scythe);
    let _ = id;
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4), "+2/+2 from the attached Scythe");
}

/// Calamitous Cave-In deals damage equal to your Cave count to each creature.
#[test]
fn calamitous_cave_in_scales_with_caves() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::captivating_cave()); // a Cave (battlefield)
    g.add_card_to_graveyard(0, catalog::captivating_cave()); // a Cave card in graveyard
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let spell = g.add_card_to_hand(0, catalog::calamitous_cave_in());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    // 1 Cave on battlefield + 1 Cave in graveyard = 2 damage → kills the 2/2.
    assert!(g.battlefield_find(bear).is_none(), "2 damage from 2 Caves killed the 2/2");
}

// ── New LCI batch (commons/uncommons riding existing primitives) ─────────────

/// Out of Air counters a creature spell on the stack.
#[test]
fn out_of_air_counters_creature_spell() {
    let mut g = two_player_game();
    let spell = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("opponent casts a creature");
    let ooa = g.add_card_to_hand(0, catalog::out_of_air());
    // Reduced by {2} because it targets a creature spell → only {U}{U} left.
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 0;
    cast_at(&mut g, ooa, Target::Permanent(spell));
    assert!(g.battlefield_find(spell).is_none(), "creature spell countered");
}

/// Malicious Eclipse gives -2/-2 and exiles an opponent's dying creature.
#[test]
fn malicious_eclipse_sweeps_and_exiles_opponent_creature() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let me = g.add_card_to_hand(0, catalog::malicious_eclipse());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: me, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe).is_none(), "2/2 died to -2/-2");
    assert!(g.players[1].graveyard.iter().all(|c| c.id != foe), "exiled, not in graveyard");
    assert!(g.exile.iter().any(|c| c.id == foe), "opponent's creature exiled instead");
}

/// Disturbed Slumber animates a land into a 4/4 must-be-blocked Dinosaur.
#[test]
fn disturbed_slumber_animates_land() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let ds = g.add_card_to_hand(0, catalog::disturbed_slumber());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast_at(&mut g, ds, Target::Permanent(land));
    let cp = g.computed_permanent(land).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4));
    assert!(cp.keywords().contains(&Keyword::Haste) && cp.keywords().contains(&Keyword::Reach));
    assert!(cp.card_types().contains(&crabomination::card::CardType::Land), "still a land");
    assert!(cp.card_types().contains(&crabomination::card::CardType::Creature), "now a creature");
}

/// Dauntless Dismantler: opponents' artifacts enter tapped.
#[test]
fn dauntless_dismantler_taps_opponent_artifacts() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::dauntless_dismantler());
    let art = g.move_card_to_battlefield_for_test(1, catalog::buried_treasure());
    assert!(g.battlefield_find(art).unwrap().tapped, "opponent artifact entered tapped");
    // Your own artifact is unaffected.
    let mine = g.move_card_to_battlefield_for_test(0, catalog::buried_treasure());
    assert!(!g.battlefield_find(mine).unwrap().tapped, "your artifact enters untapped");
}

/// Dauntless Dismantler's sac ability destroys each artifact with mana value X.
#[test]
fn dauntless_dismantler_destroys_artifacts_by_mv() {
    let mut g = two_player_game();
    let dd = g.add_card_to_battlefield(0, catalog::dauntless_dismantler());
    let a2 = g.add_card_to_battlefield(1, catalog::buried_treasure()); // MV 2
    let a0 = g.add_card_to_battlefield(1, catalog::orazca_puzzle_door()); // MV 1
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(4); // {X}{X}{W} with X=2
    g.perform_action(GameAction::ActivateAbility {
        card_id: dd, ability_index: 0, target: None, additional_targets: vec![], x_value: Some(2), mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(a2).is_none(), "MV-2 artifact destroyed");
    assert!(g.battlefield_find(a0).is_some(), "MV-1 artifact survives");
}

/// Disruptor Wanderglyph exiles an opponent's graveyard card when it attacks.
#[test]
fn disruptor_wanderglyph_attack_exiles_gy() {
    let mut g = two_player_game();
    let glyph = g.add_card_to_battlefield(0, catalog::disruptor_wanderglyph());
    g.clear_sickness(glyph);
    let gy = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: glyph,
        target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.players[1].graveyard.iter().all(|c| c.id != gy), "opponent gy card exiled");
}

/// Orazca Puzzle-Door: one card to hand, one to graveyard.
#[test]
fn orazca_puzzle_door_digs_two() {
    let mut g = two_player_game();
    let door = g.add_card_to_battlefield(0, catalog::orazca_puzzle_door());
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1);
    let hand_before = g.players[0].hand.len();
    let gy_before = g.players[0].graveyard.len();
    g.perform_action(GameAction::ActivateAbility {
        card_id: door, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "one card to hand");
    // The Puzzle-Door itself is sacrificed (to graveyard) plus one dug card.
    assert!(g.players[0].graveyard.len() > gy_before, "one dug card to graveyard");
}

/// Eaten by Piranhas turns a creature into a vanilla 1/1 black Skeleton.
#[test]
fn eaten_by_piranhas_shrinks_creature() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4 flyer
    let aura = g.add_card_to_hand(0, catalog::eaten_by_piranhas());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast_at(&mut g, aura, Target::Permanent(foe));
    let cp = g.computed_permanent(foe).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 1), "now 1/1");
    assert!(cp.keywords().is_empty(), "lost all abilities (flying)");
    assert!(cp.colors.contains(Color::Black), "is black");
}

/// Tendril of the Mycotyrant animates a land into a 7/7 Fungus via seven counters.
#[test]
fn tendril_animates_land_seven_seven() {
    let mut g = two_player_game();
    let tendril = g.add_card_to_battlefield(0, catalog::tendril_of_the_mycotyrant());
    g.clear_sickness(tendril);
    let land = g.add_card_to_battlefield(0, catalog::forest());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::ActivateAbility {
        card_id: tendril, ability_index: 0, target: Some(Target::Permanent(land)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    let cp = g.computed_permanent(land).unwrap();
    assert_eq!((cp.power, cp.toughness), (7, 7), "0/0 base + seven +1/+1 counters");
    assert!(cp.card_types().contains(&crabomination::card::CardType::Land), "still a land");
}

/// Explorer's Cache enters with two +1/+1 counters and grows on counter-creature death.
#[test]
fn explorers_cache_grows_on_death() {
    let mut g = two_player_game();
    let cache = g.move_card_to_battlefield_for_test(0, catalog::explorers_cache());
    assert_eq!(
        g.battlefield_find(cache).unwrap().counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0),
        2, "enters with two +1/+1 counters",
    );
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().counters.insert(CounterType::PlusOnePlusOne, 1);
    g.battlefield_find_mut(bear).unwrap().damage = 3; // lethal vs 3/3 (2/2 + counter)
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(cache).unwrap().counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0),
        3, "gained a counter when a counter-bearing creature died",
    );
}

/// Sunfire Torch grants +1/+0 to the equipped creature.
#[test]
fn sunfire_torch_buffs_equipped() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let torch = g.add_card_to_battlefield(0, catalog::sunfire_torch());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1); // Equip {1}
    g.perform_action(GameAction::Equip { equipment: torch, target: bear }).expect("equip");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 2), "+1/+0 from Sunfire Torch");
}

/// Belligerent Yearling's base power becomes the entering Dinosaur's power.
#[test]
fn belligerent_yearling_copies_dino_power() {
    let mut g = two_player_game();
    let yearling = g.add_card_to_battlefield(0, catalog::belligerent_yearling());
    assert_eq!(g.computed_permanent(yearling).unwrap().power, 3, "base 3/2");
    // Accept the optional "you may" trigger.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    // A 6/5 Seismic Monstrosaur is cast → base power becomes 6 (toughness stays 2).
    let dino = g.add_card_to_hand(0, catalog::seismic_monstrosaur());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: dino, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast dino");
    drain_stack(&mut g);
    let cp = g.computed_permanent(yearling).unwrap();
    assert_eq!((cp.power, cp.toughness), (6, 2), "base power copied, toughness intact");
}

/// Squirming Emergence reanimates a graveyard permanent only within the
/// fathomless-descent mana-value cap.
#[test]
fn squirming_emergence_caps_by_graveyard_permanents() {
    let mut g = two_player_game();
    // Three permanent cards in graveyard → MV cap 3.
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears()); // MV 2 ≤ 3
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::lightning_bolt()); // instant — not a permanent card
    let se = g.add_card_to_hand(0, catalog::squirming_emergence());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    // Only 2 permanent cards in gy (the two bears) → cap is 2, MV-2 bear qualifies.
    cast_at(&mut g, se, Target::Permanent(bear));
    assert!(g.battlefield_find(bear).is_some(), "MV-2 bear reanimated under cap 2");
}

/// Thousand Moons Infantry untaps during another player's untap step.
#[test]
fn thousand_moons_infantry_untaps_on_opponent_untap() {
    let mut g = two_player_game();
    let inf = g.add_card_to_battlefield(0, catalog::thousand_moons_infantry());
    g.battlefield_find_mut(inf).unwrap().tapped = true;
    // Opponent's untap step: their active player index, our Infantry untaps.
    g.active_player_idx = 1;
    g.do_untap();
    assert!(!g.battlefield_find(inf).unwrap().tapped, "untapped on opponent's untap step");
    // A vanilla creature you control would NOT untap on the opponent's turn.
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.do_untap();
    assert!(g.battlefield_find(bear).unwrap().tapped, "vanilla stays tapped on opponent's untap");
}

/// Magmatic Galleon's ETB deals 5 to an opponent's creature.
#[test]
fn magmatic_galleon_etb_burns_creature() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    let gal = g.add_card_to_hand(0, catalog::magmatic_galleon());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: gal, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast vehicle");
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe).is_none(), "4/4 took 5 and died");
}

/// Relic's Roar animates an artifact into a 4/3 Dinosaur.
#[test]
fn relics_roar_animates_artifact() {
    let mut g = two_player_game();
    let art = g.add_card_to_battlefield(0, catalog::buried_treasure());
    let rr = g.add_card_to_hand(0, catalog::relics_roar());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast_at(&mut g, rr, Target::Permanent(art));
    let cp = g.computed_permanent(art).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 3), "now a 4/3");
    assert!(cp.card_types().contains(&crabomination::card::CardType::Creature), "now a creature");
    assert!(cp.subtypes().creature_types.contains(&crabomination::card::CreatureType::Dinosaur), "Dinosaur");
}

/// Relic's Roar on a creature makes it an artifact too ("Dinosaur artifact
/// creature ... in addition to its other types"), until end of turn.
#[test]
fn relics_roar_makes_a_creature_an_artifact() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rr = g.add_card_to_hand(0, catalog::relics_roar());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast_at(&mut g, rr, Target::Permanent(bear));
    let is_artifact = |g: &GameState| {
        g.computed_permanent(bear).unwrap().card_types().contains(&crabomination::card::CardType::Artifact)
    };
    assert!(is_artifact(&g), "an artifact until end of turn");
    g.expire_end_of_turn_effects();
    assert!(!is_artifact(&g), "and not after");
}

/// Hurl into History counters an artifact/creature spell and discovers its MV.
#[test]
fn hurl_into_history_counters_and_discovers() {
    let mut g = two_player_game();
    let spell = g.add_card_to_hand(1, catalog::serra_angel()); // MV 5 creature
    g.players[1].mana_pool.add(Color::White, 3);
    g.players[1].mana_pool.add_colorless(2);
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("opponent casts a creature");
    // Seed a cheap nonland on top so the discover finds something MV ≤ 5.
    let nid = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(nid, catalog::grizzly_bears(), 0));
    let hurl = g.add_card_to_hand(0, catalog::hurl_into_history());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.priority.player_with_priority = 0;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)])); // discover → to hand
    cast_at(&mut g, hurl, Target::Permanent(spell));
    assert!(g.battlefield_find(spell).is_none(), "creature spell countered");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == spell), "countered spell in graveyard");
}

/// Poetic Ingenuity mints a Treasure per attacking Dinosaur.
#[test]
fn poetic_ingenuity_treasures_on_dino_attack() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::poetic_ingenuity());
    let d1 = g.add_card_to_battlefield(0, catalog::scytheclaw_raptor());
    let d2 = g.add_card_to_battlefield(0, catalog::seismic_monstrosaur());
    g.clear_sickness(d1);
    g.clear_sickness(d2);
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: d1, target: AttackTarget::Player(1) },
        Attack { attacker: d2, target: AttackTarget::Player(1) },
    ])).expect("attack with two Dinosaurs");
    drain_stack(&mut g);
    let treasures = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Treasure").count();
    assert_eq!(treasures, 2, "two attacking Dinosaurs → two Treasures");
}

/// Akal Pakal digs at end step only if an artifact entered this turn.
#[test]
fn akal_pakal_digs_after_artifact_etb() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::akal_pakal_first_among_equals());
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.active_player_idx = 0;
    // No artifact entered yet → end step does nothing.
    let hand0 = g.players[0].hand.len();
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand0, "no artifact this turn → no dig");
    // An artifact enters under our control this turn.
    g.move_card_to_battlefield_for_test(0, catalog::buried_treasure());
    let hand1 = g.players[0].hand.len();
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand1 + 1, "artifact entered → dig one to hand");
}

/// Kutzil stops opponents casting on your turn and draws when a pumped creature
/// connects.
#[test]
fn kutzil_locks_opponent_and_draws_on_pumped_hit() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::kutzil_malamet_exemplar());
    // Static: opponent can't cast during your (seat 0's) turn.
    let opp_spell = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    let res = g.perform_action(GameAction::CastSpell {
        card_id: opp_spell, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(res.is_err(), "opponent can't cast during your turn");
    // Draw: a +1/+1-pumped attacker connects → draw a card.
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // base 2/2
    g.battlefield_find_mut(atk).unwrap().counters.insert(CounterType::PlusOnePlusOne, 1); // 3/3 > base
    g.clear_sickness(atk);
    g.add_card_to_library(0, catalog::lightning_bolt()); // something to draw
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk, target: AttackTarget::Player(1),
    }])).expect("attack");
    let hand_before = g.players[0].hand.len();
    let life_before = g.players[1].life;
    to_step(&mut g, TurnStep::CombatDamage);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life_before - 3, "3/3 connected for 3");
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "pumped creature connected → drew a card");
}

/// Anim Pakal grows and mints attacking Gnomes when it attacks.
#[test]
fn anim_pakal_mints_gnomes_on_attack() {
    let mut g = two_player_game();
    let anim = g.add_card_to_battlefield(0, catalog::anim_pakal_thousandth_moon());
    g.clear_sickness(anim);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: anim, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    // First attack: one counter → one Gnome token.
    assert_eq!(
        g.battlefield_find(anim).unwrap().counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0),
        1, "gained a +1/+1 counter",
    );
    let gnomes: Vec<CardId> = g.battlefield.iter()
        .filter(|c| c.controller == 0 && c.definition.name == "Gnome").map(|c| c.id).collect();
    assert_eq!(gnomes.len(), 1, "one Gnome token for one counter");
    assert!(g.attacking_ids().contains(&gnomes[0]), "Gnome is attacking");
}

/// Anim Pakal's trigger is "whenever you attack with one or more non-Gnome
/// creatures" (CR 508.1): a Bears attack without Anim Pakal fires it.
#[test]
fn anim_pakal_fires_when_another_non_gnome_attacks() {
    let mut g = two_player_game();
    let anim = g.add_card_to_battlefield(0, catalog::anim_pakal_thousandth_moon());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(anim).unwrap().counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0),
        1, "the Bears' attack grew Anim Pakal",
    );
    let gnomes = g.battlefield.iter().filter(|c| c.definition.name == "Gnome").count();
    assert_eq!(gnomes, 1);
}

/// Cavernous Maw animates into a 3/3 only with three+ Caves (board + graveyard).
#[test]
fn cavernous_maw_needs_three_caves() {
    let mut g = two_player_game();
    let maw = g.add_card_to_battlefield(0, catalog::cavernous_maw());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    // No other Caves → activation is illegal.
    g.players[0].mana_pool.add_colorless(2);
    let res = g.perform_action(GameAction::ActivateAbility {
        card_id: maw, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    });
    assert!(res.is_err(), "needs 3 Caves to animate");
    // Two more Caves on board + one in graveyard = 3.
    g.add_card_to_battlefield(0, catalog::hidden_cataract());
    g.add_card_to_battlefield(0, catalog::hidden_courtyard());
    g.add_card_to_graveyard(0, catalog::hidden_volcano());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: maw, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("animate");
    drain_stack(&mut g);
    let cp = g.computed_permanent(maw).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "3/3 Elemental");
    assert!(cp.card_types().contains(&crabomination::card::CardType::Land), "still a land");
}

/// Zoetic Glyph turns an artifact into a 5/4 Golem (still an artifact).
#[test]
fn zoetic_glyph_animates_artifact() {
    let mut g = two_player_game();
    let art = g.add_card_to_battlefield(0, catalog::buried_treasure());
    let aura = g.add_card_to_hand(0, catalog::zoetic_glyph());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    cast_at(&mut g, aura, Target::Permanent(art));
    let cp = g.computed_permanent(art).unwrap();
    assert_eq!((cp.power, cp.toughness), (5, 4), "now a 5/4");
    assert!(cp.card_types().contains(&crabomination::card::CardType::Creature), "now a creature");
    assert!(cp.card_types().contains(&crabomination::card::CardType::Artifact), "still an artifact");
    assert!(cp.subtypes().creature_types.contains(&crabomination::card::CreatureType::Golem), "Golem");
}

/// Queen's Bay Paladin reanimates a Vampire with a finality counter and pays life.
#[test]
fn queens_bay_paladin_reanimates_vampire() {
    let mut g = two_player_game();
    let vamp = g.add_card_to_graveyard(0, catalog::queens_bay_paladin()); // MV 5 Vampire
    let qbp = g.add_card_to_hand(0, catalog::queens_bay_paladin());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(3);
    let life_before = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: qbp, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    let r = g.battlefield_find(vamp).expect("vampire reanimated");
    assert!(r.counters.get(&CounterType::Finality).copied().unwrap_or(0) >= 1, "finality counter");
    assert_eq!(g.players[0].life, life_before - 5, "lost life equal to its mana value (5)");
}

/// Uchbenbak returns itself from the graveyard only at descend 8.
#[test]
fn uchbenbak_returns_at_descend_8() {
    let mut g = two_player_game();
    let uch = g.add_card_to_graveyard(0, catalog::uchbenbak_the_great_mistake());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    // Fewer than 8 permanent cards in graveyard → illegal.
    let res = g.perform_action(GameAction::ActivateAbility {
        card_id: uch, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    });
    assert!(res.is_err(), "needs descend 8");
    // Top up the graveyard to 8 permanent cards (incl. Uchbenbak).
    for _ in 0..7 { g.add_card_to_graveyard(0, catalog::grizzly_bears()); }
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: uch, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("return at descend 8");
    drain_stack(&mut g);
    let r = g.battlefield_find(uch).expect("returned to battlefield");
    assert!(r.counters.get(&CounterType::Finality).copied().unwrap_or(0) >= 1, "with a finality counter");
}

/// Shipwreck Sentry can attack only after an artifact entered this turn.
#[test]
fn shipwreck_sentry_attacks_after_artifact() {
    let mut g = two_player_game();
    let sentry = g.add_card_to_battlefield(0, catalog::shipwreck_sentry());
    g.clear_sickness(sentry);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    to_step(&mut g, TurnStep::DeclareAttackers);
    // No artifact entered → defender blocks the attack.
    let res = g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: sentry, target: AttackTarget::Player(1),
    }]));
    assert!(res.is_err(), "defender can't attack without an artifact ETB");
    // An artifact enters → it can now attack.
    g.move_card_to_battlefield_for_test(0, catalog::buried_treasure());
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: sentry, target: AttackTarget::Player(1),
    }])).expect("can attack after artifact ETB");
}

/// Sage of Days keeps one of the top three on top and mills the other two.
#[test]
fn sage_of_days_keeps_one_mills_two() {
    let mut g = two_player_game();
    // Seed three known cards on top.
    let keep = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(keep, catalog::grizzly_bears(), 0));
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::lightning_bolt());
    let sage = g.add_card_to_hand(0, catalog::sage_of_days());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    let gy_before = g.players[0].graveyard.len();
    let lib_before = g.players[0].library.len();
    g.perform_action(GameAction::CastSpell {
        card_id: sage, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    // Two of the top three milled; one stays on top → library shrinks by 2.
    assert_eq!(g.players[0].graveyard.len(), gy_before + 2, "two cards milled");
    assert_eq!(g.players[0].library.len(), lib_before - 2, "one kept on top");
}

/// Deepfathom Echo explores and may become a copy of another creature at combat.
#[test]
fn deepfathom_echo_explores_and_copies() {
    let mut g = two_player_game();
    let echo = g.add_card_to_battlefield(0, catalog::deepfathom_echo());
    let serra = g.add_card_to_battlefield(0, catalog::serra_angel()); // 4/4 flyer to copy
    g.clear_sickness(echo);
    // Stack a nonland on top so the explore yields a +1/+1 counter (deterministic).
    let nid = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(nid, catalog::grizzly_bears(), 0));
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    // Leave the explored card on top; accept the copy, targeting Serra Angel.
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(false),
        DecisionAnswer::Bool(true),
        DecisionAnswer::Target(Target::Permanent(serra)),
    ]));
    to_step(&mut g, TurnStep::BeginCombat);
    drain_stack(&mut g);
    let cp = g.computed_permanent(echo).unwrap();
    // Became a copy of Serra Angel (4/4 flyer); the +1/+1 explore counter rides on top.
    assert!(cp.keywords().contains(&Keyword::Flying), "copied Serra Angel's flying");
    assert_eq!((cp.power, cp.toughness), (5, 5), "4/4 copy + explore +1/+1 counter");
}

/// Vito escalates each time you sacrifice another permanent this turn: gain 2
/// life, then drain each opponent 2, then mint a Vampire Demon token.
#[test]
fn vito_fanatic_escalates_on_sacrifice() {
    let mut g = two_player_game();
    let _vito = g.add_card_to_battlefield(0, catalog::vito_fanatic_of_aclazotz());
    let victims: Vec<CardId> = (0..3).map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears())).collect();
    let my_life = g.players[0].life;
    let opp_life = g.players[1].life;
    let sac = |g: &mut GameState, id: CardId| {
        let mut evs = Vec::new();
        g.sacrifice_one(id, 0, &mut evs);
        g.dispatch_triggers_for_events(&evs);
        drain_stack(g);
    };
    // 1st sacrifice → gain 2 life.
    sac(&mut g, victims[0]);
    assert_eq!(g.players[0].life, my_life + 2, "first sacrifice gains 2 life");
    assert_eq!(g.players[1].life, opp_life, "opponent untouched yet");
    // 2nd sacrifice → each opponent loses 2.
    sac(&mut g, victims[1]);
    assert_eq!(g.players[1].life, opp_life - 2, "second sacrifice drains opponent 2");
    // 3rd sacrifice → make a 4/3 Vampire Demon token.
    sac(&mut g, victims[2]);
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0 && c.is_token && c.definition.name == "Vampire Demon").count(),
        1, "third sacrifice creates a Vampire Demon token",
    );
}

/// Caparocti Sunborn's attack taps two permanents, then discovers 3.
#[test]
fn caparocti_sunborn_taps_then_discovers() {
    let mut g = two_player_game();
    let cap = g.add_card_to_battlefield(0, catalog::caparocti_sunborn());
    g.battlefield_find_mut(cap).unwrap().summoning_sick = false;
    let fodder: Vec<CardId> = (0..2).map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears())).collect();
    // A cheap nonland card on top so discover hits immediately.
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let hand_before = g.players[0].hand.len();
    // Yes to the tap cost; decline the free cast → discovered card to hand.
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(true),
        DecisionAnswer::Bool(false),
    ]));
    g.declare_attackers(vec![Attack { attacker: cap, target: AttackTarget::Player(1) }])
        .expect("Caparocti attacks");
    drain_stack(&mut g);
    assert_eq!(
        fodder.iter().filter(|&&id| g.battlefield_find(id).unwrap().tapped).count(),
        2, "two permanents tapped for the cost",
    );
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "discovered card went to hand");
}

/// Guardian of the Great Door's additional cost taps four permanents you
/// control; with too few untapped it can't be cast.
#[test]
fn guardian_of_the_great_door_taps_four() {
    let mut g = two_player_game();
    let guardian = g.add_card_to_hand(0, catalog::guardian_of_the_great_door());
    let fodder: Vec<CardId> = (0..4).map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears())).collect();
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 2);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: guardian, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Guardian by tapping four creatures");
    drain_stack(&mut g);
    assert!(g.battlefield_find(guardian).is_some(), "Guardian on the battlefield");
    assert_eq!(
        fodder.iter().filter(|&&id| g.battlefield_find(id).unwrap().tapped).count(),
        4, "four permanents tapped to pay the additional cost",
    );
}

/// With only three untapped permanents the additional tap cost is unpayable.
#[test]
fn guardian_of_the_great_door_needs_four_untapped() {
    let mut g = two_player_game();
    let guardian = g.add_card_to_hand(0, catalog::guardian_of_the_great_door());
    for _ in 0..3 { g.add_card_to_battlefield(0, catalog::grizzly_bears()); }
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 2);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: guardian, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "cannot cast without four untapped permanents");
}

/// Bringer of the Last Gift sacrifices every other creature, then each player
/// reanimates the creatures that were already in their graveyard (not the ones
/// just sacrificed). The Bringer itself survives.
#[test]
fn bringer_of_the_last_gift_mass_swap() {
    let mut g = two_player_game();
    let bringer = g.add_card_to_battlefield(0, catalog::bringer_of_the_last_gift());
    let my_creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let opp_creature = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Pre-existing graveyard creatures (eligible to return).
    let my_dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let opp_dead = g.add_card_to_graveyard(1, catalog::serra_angel());
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(bringer, 0, None);
    ctx.source = Some(bringer);
    let evs = g.resolve_effect(&Effect::SacrificeOthersThenReanimate, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    // Bringer survives; the two on-board creatures were sacrificed.
    assert!(g.battlefield_find(bringer).is_some(), "Bringer survives");
    assert!(g.battlefield_find(my_creature).is_none(), "my other creature sacrificed");
    assert!(g.battlefield_find(opp_creature).is_none(), "opponent's creature sacrificed");
    // The pre-sac graveyard creatures returned to their owners' battlefields.
    assert!(g.battlefield_find(my_dead).is_some(), "my graveyard creature reanimated");
    assert_eq!(g.battlefield_find(my_dead).unwrap().controller, 0);
    assert!(g.battlefield_find(opp_dead).is_some(), "opponent's graveyard creature reanimated");
    assert_eq!(g.battlefield_find(opp_dead).unwrap().controller, 1);
    // The just-sacrificed creatures stay in the graveyard (not put there before).
    assert!(g.players[0].graveyard.iter().any(|c| c.id == my_creature));
}

/// Sovereign Okinec Ahau's attack puts +1/+1 counters on each creature you
/// control equal to how far its power exceeds its base power; a base-stats
/// creature is untouched.
#[test]
fn sovereign_okinec_ahau_counters_power_over_base() {
    let mut g = two_player_game();
    let okinec = g.add_card_to_battlefield(0, catalog::sovereign_okinec_ahau());
    g.battlefield_find_mut(okinec).unwrap().summoning_sick = false;
    // Pumped bear: 2/2 base with one +1/+1 counter → power 3, diff 1.
    let pumped = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(pumped).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    // Vanilla bear at base stats → diff 0, no new counters.
    let vanilla = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.declare_attackers(vec![Attack { attacker: okinec, target: AttackTarget::Player(1) }])
        .expect("Okinec attacks");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(pumped).unwrap().counter_count(CounterType::PlusOnePlusOne),
        2, "pumped creature gained the 1-counter difference",
    );
    assert_eq!(
        g.battlefield_find(vanilla).unwrap().counter_count(CounterType::PlusOnePlusOne),
        0, "base-stats creature untouched",
    );
    assert_eq!(
        g.battlefield_find(okinec).unwrap().counter_count(CounterType::PlusOnePlusOne),
        0, "Okinec at base power gains nothing",
    );
}

/// Nicanzil grows when a creature explores a nonland, and ramps on a land explore.
#[test]
fn nicanzil_land_and_nonland_explores() {
    let mut g = two_player_game();
    let nic = g.add_card_to_battlefield(0, catalog::nicanzil_current_conductor());
    let scout = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    fn explore(g: &mut GameState, scout: CardId) {
        let ctx = crabomination::game::effects::EffectContext::for_ability(scout, 0, None);
        let evs = g.resolve_effect(&crabomination::effect::Effect::Explore { who: crabomination::effect::Selector::This }, &ctx).unwrap();
        g.dispatch_triggers_for_events(&evs);
    }
    // Nonland on top → explore gives Nicanzil a +1/+1 counter.
    let nid = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(nid, catalog::lightning_bolt(), 0));
    explore(&mut g, scout);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(nic).unwrap().counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0),
        1, "nonland explore → +1/+1 on Nicanzil",
    );
    // Land on top + a land in hand → explore lets us put the hand land in tapped.
    let lid = g.next_id();
    g.players[0].library.insert(0, crabomination::card::CardInstance::new(lid, catalog::forest(), 0));
    let hand_forest = g.add_card_to_hand(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(true),
        DecisionAnswer::Cards(vec![hand_forest]),
    ]));
    let lands_before = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_land()).count();
    explore(&mut g, scout);
    drain_stack(&mut g);
    let lands_after = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_land()).count();
    assert_eq!(lands_after, lands_before + 1, "land explore → put a hand land onto the battlefield");
}

/// Chimil makes your spells uncounterable and discovers 5 at your end step.
#[test]
fn chimil_uncounterable_and_end_step_discover() {
    let mut g = two_player_game();
    let _chimil = g.add_card_to_battlefield(0, catalog::chimil_the_inner_sun());
    let spell = crabomination::card::CardInstance::new(g.next_id(), catalog::lightning_bolt(), 0);
    assert!(g.caster_grants_uncounterable(0, &spell), "your spells are uncounterable");
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    // AutoDecider now free-casts the discover hit (declining was the old
    // dead-keyword bug) → the bears land on the battlefield.
    assert!(
        g.battlefield.iter().any(|c| c.definition.name == "Grizzly Bears"),
        "discovered and free-cast a card at end step",
    );
}

/// Abuelo blinks one of your own permanents, which returns at the next end step.
#[test]
fn abuelo_blinks_own_permanent() {
    let mut g = two_player_game();
    let abuelo = g.add_card_to_battlefield(0, catalog::abuelo_ancestral_echo());
    let buddy = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: abuelo, ability_index: 0,
        target: Some(Target::Permanent(buddy)), additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate blink");
    drain_stack(&mut g);
    assert!(g.battlefield_find(buddy).is_none(), "buddy exiled by the blink");
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Grizzly Bears"),
        "buddy returned at the next end step");
}

/// Palani's Hatcher makes two Eggs on ETB, grants other Dinosaurs haste, and at
/// combat sacrifices an Egg to make a 3/3 Dinosaur.
#[test]
fn palanis_hatcher_eggs_and_combat_token() {
    let mut g = two_player_game();
    // Real ETB funnel so the self-source token trigger fires.
    let hatcher = g.move_card_to_battlefield_for_test(0, catalog::palanis_hatcher());
    drain_stack(&mut g);
    let _ = hatcher;
    let eggs = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Dinosaur Egg").count();
    assert_eq!(eggs, 2, "ETB made two Egg tokens");
    let egg_id = g.battlefield.iter().find(|c| c.definition.name == "Dinosaur Egg").unwrap().id;
    assert!(g.computed_permanent(egg_id).unwrap().keywords().contains(&Keyword::Haste), "Eggs gain haste");
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Dinosaur Egg").count(),
        1, "one Egg sacrificed",
    );
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Dinosaur" && c.power() == 3).count(),
        1, "made a 3/3 Dinosaur token",
    );
}

/// Gishath reveals N off the top, puts the Dinosaurs onto the battlefield and
/// bottoms the rest.
#[test]
fn gishath_reveals_and_drops_dinosaurs() {
    let mut g = two_player_game();
    let _gishath = g.add_card_to_battlefield(0, catalog::gishath_suns_avatar());
    let dino_a = g.add_card_to_library(0, catalog::huatlis_snubhorn());
    let dino_b = g.add_card_to_library(0, catalog::huatlis_snubhorn());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_ability(_gishath, 0, None);
    let evs = g.resolve_effect(&crabomination::effect::Effect::RevealTopNPutMatchingToBattlefield {
        who: crabomination::effect::PlayerRef::You,
        count: crabomination::card::Value::Const(3),
        filter: crabomination::card::SelectionRequirement::Creature
            .and(crabomination::card::SelectionRequirement::HasCreatureType(crabomination::card::CreatureType::Dinosaur)),
        all_tapped: false,
    }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(dino_a).is_some(), "first Dinosaur entered");
    assert!(g.battlefield_find(dino_b).is_some(), "second Dinosaur entered");
    assert!(g.players[0].library.iter().any(|c| c.id == bear), "non-Dinosaur bottomed back into library");
    assert_eq!(g.players[0].library.last().unwrap().id, bear, "bear is on the bottom");

    // "Put any number of Dinosaur creature cards": the controller may take
    // fewer — here none, and the declined Dinosaur goes to the bottom too.
    let dino_c = g.add_card_to_library(0, catalog::huatlis_snubhorn());
    g.players[0].library.retain(|c| c.id != bear);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Cards(vec![]),
    ]));
    let evs = g.resolve_effect(&crabomination::effect::Effect::RevealTopNPutMatchingToBattlefield {
        who: crabomination::effect::PlayerRef::You,
        count: crabomination::card::Value::Const(1),
        filter: crabomination::card::SelectionRequirement::Creature
            .and(crabomination::card::SelectionRequirement::HasCreatureType(crabomination::card::CreatureType::Dinosaur)),
        all_tapped: false,
    }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(dino_c).is_none(), "declined");
    assert_eq!(g.players[0].library.last().unwrap().id, dino_c, "on the bottom");
}

/// The Mycotyrant's P/T count your Fungi/Saprolings, and its end step makes one
/// Fungus per descend this turn.
#[test]
fn the_mycotyrant_cda_and_end_step_fungi() {
    use crabomination::card::{CreatureType, Subtypes, TokenDefinition, CardType};
    let mut g = two_player_game();
    let myco = g.add_card_to_battlefield(0, catalog::the_mycotyrant());
    // Just itself (a Fungus) → 1/1.
    assert_eq!(g.computed_permanent(myco).map(|c| (c.power, c.toughness)), Some((1, 1)));
    // Add a Saproling token → 2/2.
    let sap = TokenDefinition {
        name: "Saproling".into(), power: 1, toughness: 1, card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Saproling], ..Default::default() },
        ..Default::default()
    };
    g.add_token_to_battlefield(0, &sap);
    assert_eq!(g.computed_permanent(myco).map(|c| (c.power, c.toughness)), Some((2, 2)));
    // Descend twice, then the end-step trigger makes two Fungus tokens.
    for _ in 0..2 {
        let id = g.next_id();
        g.players[0].send_to_graveyard(crabomination::card::CardInstance::new(id, catalog::grizzly_bears(), 0));
    }
    g.active_player_idx = 0;
    let fungi_before = g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Fungus").count();
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    let fungi_after = g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Fungus").count();
    assert_eq!(fungi_after - fungi_before, 2, "two descends → two Fungus tokens");
}

/// The server view surfaces the per-turn descend count (CR 700.11) so the
/// client HUD can show a per-turn pulse alongside the graveyard total.
#[test]
fn view_surfaces_descended_this_turn_count() {
    let mut g = two_player_game();
    let v0 = crabomination::server::view::project(&g, 0);
    assert_eq!(v0.players[0].descended_this_turn_count, 0);
    for _ in 0..3 {
        let id = g.next_id();
        g.players[0].send_to_graveyard(crabomination::card::CardInstance::new(id, catalog::grizzly_bears(), 0));
    }
    let v1 = crabomination::server::view::project(&g, 0);
    assert_eq!(v1.players[0].descended_this_turn_count, 3, "three permanent cards → descended 3×");
    assert_eq!(v1.players[0].descend_count, 3, "graveyard total also three");
}

/// Pit of Offerings' second mana ability makes a colour of one of the cards
/// **it** exiled — it was a bare `{T}: Add {C}` until the land-mana ratchet,
/// and the ability needed a new `ManaPayload` to read those colours.
#[test]
fn pit_of_offerings_taps_for_a_color_it_exiled() {
    use crabomination::game::types::GameAction;
    let mut g = two_player_game();
    // A red card and a green one in the opponent's graveyard for it to eat.
    let bolt = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    g.add_card_to_graveyard(1, catalog::forest());
    let pit = g.add_card_to_hand(0, catalog::pit_of_offerings());
    g.perform_action(GameAction::PlayLand(pit)).expect("play the land");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bolt), "the ETB exiled the Bolt");
    assert!(g.battlefield_find(pit).unwrap().tapped, "and it enters tapped");

    g.battlefield.iter_mut().find(|c| c.id == pit).unwrap().tapped = false;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Red)]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: pit,
        ability_index: 1,
        target: None,
        additional_targets: Vec::new(),
        x_value: None,
        mode: None,
    })
    .expect("the exiled-colours ability");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1, "Bolt is red, so red is legal");

    // The first ability is still the printed colourless one.
    g.battlefield.iter_mut().find(|c| c.id == pit).unwrap().tapped = false;
    g.perform_action(GameAction::ActivateAbility {
        card_id: pit,
        ability_index: 0,
        target: None,
        additional_targets: Vec::new(),
        x_value: None,
        mode: None,
    })
    .expect("{T}: Add {C}");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1);
}

/// Hunter's Blowgun — deathtouch during your turn, reach otherwise (both were
/// granted at once until 2026-09-08).
#[test]
fn hunters_blowgun_swaps_deathtouch_for_reach_by_turn() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let gun = g.add_card_to_battlefield(0, catalog::hunters_blowgun());
    g.battlefield_find_mut(gun).unwrap().attached_to = Some(bear);
    let kws = |g: &GameState| {
        let cp = g.computed_permanent(bear).unwrap();
        assert_eq!((cp.power, cp.toughness), (3, 3), "+1/+1 either turn");
        let k = cp.keywords();
        (k.contains(&Keyword::Deathtouch), k.contains(&Keyword::Reach))
    };
    g.active_player_idx = 0;
    assert_eq!(kws(&g), (true, false), "your turn: deathtouch");
    g.active_player_idx = 1;
    assert_eq!(kws(&g), (false, true), "their turn: reach");
}

/// Iceberg Titan (Inverted Iceberg's crafted face): attacking, you may tap or
/// untap target artifact or creature.
#[test]
fn iceberg_titan_taps_on_attack() {
    use crabomination::game::{Attack, AttackTarget};
    let mut g = two_player_game();
    let titan = g.add_card_to_battlefield(0, *catalog::inverted_iceberg().back_face.unwrap());
    g.clear_sickness(titan);
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: titan, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(blocker).unwrap().tapped, "the would-be blocker is tapped");
}

/// Dire Blunderbuss (Dire Flail's crafted face) grants "attacking, you may
/// sacrifice another artifact; when you do, deal damage equal to this
/// creature's power to target creature".
#[test]
fn dire_blunderbuss_trades_an_artifact_for_a_shot() {
    use crabomination::game::{Attack, AttackTarget};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let gun = g.add_card_to_battlefield(0, *catalog::dire_flail().back_face.unwrap());
    g.battlefield_find_mut(gun).unwrap().attached_to = Some(bear);
    let fodder = g.add_card_to_battlefield(0, catalog::sol_ring());
    let foe = g.add_card_to_battlefield(1, catalog::hill_giant()); // 3/3
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "the other artifact was sacrificed");
    assert!(g.battlefield_find(gun).is_some(), "not the Blunderbuss itself");
    assert!(g.battlefield_find(foe).is_none(), "5 damage (2 + 3) killed the 3/3");
}
