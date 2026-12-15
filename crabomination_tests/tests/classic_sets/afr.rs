//! CR 309 / 701.49 — dungeons, venture, and the AFR venture cards
//! (`catalog::sets::decks::afr`).

use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;

fn advance_to(g: &mut GameState, step: crabomination::game::TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

fn venture_ctx(source: crabomination::card::CardId) -> crabomination::game::effects::EffectContext {
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.source = Some(source);
    ctx
}

/// Resolve one Venture and route its events through the trigger dispatcher
/// (the real action paths do this; `resolve_effect` alone doesn't).
fn venture(g: &mut GameState, ctx: &crabomination::game::effects::EffectContext) {
    let events = g.resolve_effect(&crabomination::effect::Effect::Venture, ctx).unwrap();
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

/// Venturing with no dungeon enters room 1 of the chosen dungeon and
/// resolves its ability (Lost Mine's Cave Entrance = Scry 1).
#[test]
fn cr_701_49_first_venture_enters_the_first_room() {
    let mut g = two_player_game();
    let gargoyle = g.add_card_to_hand(0, catalog::cloister_gargoyle());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: gargoyle, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Cloister Gargoyle");
    drain_stack(&mut g);
    let (name, room) = g.players[0].dungeon.clone().expect("in a dungeon");
    assert_eq!(name, "Lost Mine of Phandelver", "auto pick = Lost Mine");
    assert_eq!(room, 0, "in the Cave Entrance");
}

/// Walking Lost Mine to the end completes the dungeon: the final room draws
/// a card, the tally bumps, and the player leaves the dungeon.
#[test]
fn cr_701_49d_completing_lost_mine() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    g.add_card_to_library(0, catalog::grizzly_bears()); // Temple's draw
    let ctx = venture_ctx(sword);
    // Cave Entrance → Goblin Lair (Mode 0) → Storeroom (Mode 0) → Temple.
    for _ in 0..4 {
        venture(&mut g, &ctx);
    }
    assert_eq!(g.players[0].dungeons_completed, 1, "dungeon completed");
    assert!(g.players[0].dungeon.is_none(), "left the dungeon");
    // Goblin Lair minted a 1/1 Goblin along the way.
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Goblin"),
        "Goblin Lair minted its token");
}

/// The venture branch choice is honored (Mine Tunnels mints a Treasure).
#[test]
fn cr_701_49_branch_choice_is_honored() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    let ctx = venture_ctx(sword);
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Mode(0), // enter Lost Mine
        DecisionAnswer::Mode(1), // Cave Entrance → Mine Tunnels
    ]));
    venture(&mut g, &ctx);
    venture(&mut g, &ctx);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Treasure"),
        "Mine Tunnels minted a Treasure");
    assert_eq!(g.players[0].dungeon.as_ref().unwrap().1, 2, "in Mine Tunnels");
}

/// Shortcut Seeker ventures on combat damage to a player.
#[test]
fn shortcut_seeker_ventures_on_combat_damage() {
    let mut g = two_player_game();
    let seeker = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    g.clear_sickness(seeker);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: seeker, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::CombatDamage);
    drain_stack(&mut g);
    assert!(g.players[0].dungeon.is_some(), "ventured into a dungeon");
}

/// Cloister Gargoyle is 0/4 until a dungeon is completed, then 3/4 flying.
#[test]
fn cloister_gargoyle_pumps_after_a_completed_dungeon() {
    let mut g = two_player_game();
    let garg = g.add_card_to_battlefield(0, catalog::cloister_gargoyle());
    let before = g.computed_permanent(garg).unwrap();
    assert_eq!((before.power, before.toughness), (0, 4));
    g.players[0].dungeons_completed = 1;
    let after = g.computed_permanent(garg).unwrap();
    assert_eq!((after.power, after.toughness), (3, 4), "+3/+0 once completed");
    assert!(after.keywords().contains(&crabomination::card::Keyword::Flying), "gains flying");
}

/// Dungeon Crawler returns from the graveyard when you complete a dungeon.
#[test]
fn dungeon_crawler_returns_on_dungeon_completion() {
    let mut g = two_player_game();
    let crawler = g.add_card_to_graveyard(0, catalog::dungeon_crawler());
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    g.add_card_to_library(0, catalog::grizzly_bears()); // Temple's draw
    let ctx = venture_ctx(sword);
    // Start one room before the end; the next venture completes the dungeon.
    g.players[0].dungeon = Some(("Lost Mine of Phandelver".into(), 5));
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    venture(&mut g, &ctx);
    assert_eq!(g.players[0].dungeons_completed, 1);
    assert!(g.players[0].hand.iter().any(|c| c.id == crawler),
        "Dungeon Crawler returned to hand on completion");
}

/// Tomb of Annihilation's final room mints The Atropal.
#[test]
fn tomb_of_annihilation_mints_the_atropal() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    let ctx = venture_ctx(sword);
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Mode(2), // enter Tomb of Annihilation
        DecisionAnswer::Mode(1), // Trapped Entry → Oubliette
    ]));
    // Trapped Entry → Oubliette → Cradle of the Death God.
    for _ in 0..3 {
        venture(&mut g, &ctx);
    }
    assert_eq!(g.players[0].dungeons_completed, 1, "Tomb completed");
    let atropal = g.battlefield.iter().find(|c| c.definition.name == "The Atropal")
        .expect("The Atropal minted");
    assert_eq!((atropal.power(), atropal.toughness()), (4, 4));
    assert!(atropal.definition.keywords.contains(&crabomination::card::Keyword::Deathtouch));
}

/// Bug fix (pod seed 31671, 8 seats, game 1318): Veils of Fear and Sandfall
/// Cell lost their "unless they discard / sacrifice" outs, so two seats at 1-2
/// life with permanents both died to Sandfall Cell (a draw). Each player is
/// asked; one who pays keeps the life, one who can't pay loses 2.
#[test]
fn tomb_of_annihilation_rooms_let_each_player_pay_instead() {
    // Veils of Fear: seat 1 discards its card; seat 0 has none and loses 2.
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    let card = g.add_card_to_hand(1, catalog::island());
    g.players[0].dungeon = Some(("Tomb of Annihilation".into(), 0));
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Mode(0), // Trapped Entry → Veils of Fear
        DecisionAnswer::Bool(true),
        DecisionAnswer::Bool(true),
    ]));
    venture(&mut g, &venture_ctx(sword));
    assert_eq!(g.players[0].dungeon, Some(("Tomb of Annihilation".to_string(), 1)));
    assert_eq!((g.players[0].life, g.players[1].life), (18, 20), "only the seat that couldn't pay lost 2");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == card), "seat 1 discarded");
    // Sandfall Cell: seat 0 sacrifices a land; seat 1 controls nothing and loses 2.
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    let land = g.add_card_to_battlefield(0, catalog::forest());
    g.players[0].dungeon = Some(("Tomb of Annihilation".into(), 1));
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]));
    venture(&mut g, &venture_ctx(sword));
    assert_eq!(g.players[0].dungeon, Some(("Tomb of Annihilation".to_string(), 2)));
    assert!(g.battlefield_find(land).is_none() || g.battlefield_find(sword).is_none(), "seat 0 sacrificed");
    assert_eq!((g.players[0].life, g.players[1].life), (20, 18));
}

/// Bot lead (the hundred-seventeenth's): the rooms' tax was posed as a
/// cost-less mana payment, so every bot paid a card or a land to dodge 2 life
/// at any life total. The ask now names the trade.
#[test]
fn tomb_of_annihilation_taxes_ask_a_card_against_the_life() {
    use crabomination::decision::{Decider, Decision, OptionalKind};
    use std::sync::{Arc, Mutex};
    struct Rec(Arc<Mutex<Vec<OptionalKind>>>);
    impl Decider for Rec {
        fn decide(&mut self, d: &Decision) -> DecisionAnswer {
            match d {
                Decision::OptionalTrigger { kind, .. } => {
                    self.0.lock().unwrap().push(kind.clone());
                    DecisionAnswer::Bool(false)
                }
                _ => DecisionAnswer::Mode(0),
            }
        }
    }
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    g.add_card_to_hand(1, catalog::island());
    g.players[0].dungeon = Some(("Tomb of Annihilation".into(), 0));
    let kinds = Arc::new(Mutex::new(Vec::new()));
    g.decider = Box::new(Rec(kinds.clone()));
    venture(&mut g, &venture_ctx(sword));
    assert_eq!(*kinds.lock().unwrap(), vec![OptionalKind::GiveUpToAvoidLifeLoss { loss: 2 }; 2]);
}

/// Bug fix: Undercity's Throne of the Dead Three put EVERY creature among the
/// top ten onto the battlefield, with no counters or hexproof. Oracle: one
/// creature, three +1/+1 counters, hexproof until your next turn, then shuffle.
#[test]
fn throne_of_the_dead_three_puts_one_creature_with_three_counters() {
    use crabomination::card::{CounterType, Keyword};
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    let lib = g.players[0].library.len();
    g.players[0].dungeon = Some(("Undercity".into(), 6)); // Archives → Throne
    venture(&mut g, &venture_ctx(sword));
    let bears: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Grizzly Bears").map(|c| c.id).collect();
    assert_eq!(bears.len(), 1, "one creature card, not every one");
    assert_eq!(g.battlefield_find(bears[0]).unwrap().counter_count(CounterType::PlusOnePlusOne), 3);
    assert!(g.computed_permanent(bears[0]).unwrap().keywords().contains(&Keyword::Hexproof));
    assert_eq!(g.players[0].library.len(), lib - 1);
}

/// Bug fix: Dungeon of the Mad Mage's Twisted Caverns was a detain (can't
/// block, no activations either). Oracle: "Target creature can't attack until
/// your next turn."
#[test]
fn twisted_caverns_stops_attacks_only() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].dungeon = Some(("Dungeon of the Mad Mage".into(), 1));
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)])); // → Twisted Caverns
    venture(&mut g, &venture_ctx(sword));
    assert_eq!(g.players[0].dungeon, Some(("Dungeon of the Mad Mage".to_string(), 3)));
    let kws = g.computed_permanent(bear).unwrap().keywords().to_vec();
    assert!(kws.contains(&Keyword::CantAttack), "{kws:?}");
    assert!(g.battlefield_find(bear).unwrap().detained_by.is_none(), "not detained");
}

/// CR 509.4 — Flash Foliage mints a Saproling already blocking the targeted
/// attacker (and is castable only after blockers are declared).
#[test]
fn cr_509_4_flash_foliage_blocks_the_attacker() {
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    let foliage = g.add_card_to_hand(1, catalog::flash_foliage());
    g.add_card_to_library(1, catalog::grizzly_bears()); // the rider draw
    g.players[1].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[1].mana_pool.add_colorless(2);
    // Before blockers: the cast is rejected.
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: foliage, target: Some(crabomination::game::types::Target::Permanent(attacker)),
        additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "cast gated until blockers are declared");
    g.priority.player_with_priority = 0;
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
    g.players[1].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[1].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: foliage, target: Some(crabomination::game::types::Target::Permanent(attacker)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable after blockers declared");
    drain_stack(&mut g);
    let sap = g.battlefield.iter().find(|c| c.definition.name == "Saproling")
        .expect("Saproling minted");
    assert_eq!(g.attackers_blocked_by(sap.id), [attacker], "token is blocking the attacker");
    assert!(g.blocked_attackers().contains(&attacker), "attacker is blocked");
    // The bear is blocked by a 1/1: combat kills the Saproling, no damage to P1.
    let life = g.players[1].life;
    advance_to(&mut g, TurnStep::CombatDamage);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life, "blocked attacker deals no player damage");
}

// ── AFR venture batch ───────────────────────────────────────────────────────

/// Nadaar ventures on ETB and grants other creatures +1/+1 once completed.
#[test]
fn nadaar_ventures_and_anthems_after_completion() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let nadaar = g.add_card_to_hand(0, catalog::nadaar_selfless_paladin());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: nadaar, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Nadaar");
    drain_stack(&mut g);
    assert!(g.players[0].dungeon.is_some(), "ETB ventured");
    let b = g.computed_permanent(bear).unwrap();
    assert_eq!((b.power, b.toughness), (2, 2), "no anthem before completion");
    g.players[0].dungeons_completed = 1;
    let b = g.computed_permanent(bear).unwrap();
    assert_eq!((b.power, b.toughness), (3, 3), "other creatures +1/+1 once completed");
    let n = g.battlefield.iter().find(|c| c.definition.name == "Nadaar, Selfless Paladin").unwrap().id;
    let n = g.computed_permanent(n).unwrap();
    assert_eq!((n.power, n.toughness), (3, 3), "Nadaar itself unbuffed");
}

/// Gloom Stalker gains double strike only once a dungeon is completed.
#[test]
fn gloom_stalker_double_strike_gate() {
    let mut g = two_player_game();
    let gs = g.add_card_to_battlefield(0, catalog::gloom_stalker());
    assert!(!g.computed_permanent(gs).unwrap().keywords().contains(&crabomination::card::Keyword::DoubleStrike));
    g.players[0].dungeons_completed = 1;
    assert!(g.computed_permanent(gs).unwrap().keywords().contains(&crabomination::card::Keyword::DoubleStrike));
}

/// Dungeon Map's second ability ventures at sorcery speed for {3}, {T}.
#[test]
fn dungeon_map_ventures() {
    let mut g = two_player_game();
    g.step = crabomination::game::TurnStep::PreCombatMain;
    let map = g.add_card_to_battlefield(0, catalog::dungeon_map());
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: map, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("venture via map");
    drain_stack(&mut g);
    assert!(g.players[0].dungeon.is_some(), "ventured");
}

/// Triumphant Adventurer has first strike only on its controller's turn.
#[test]
fn triumphant_adventurer_first_strike_on_your_turn() {
    let mut g = two_player_game();
    let ta = g.add_card_to_battlefield(0, catalog::triumphant_adventurer());
    assert!(g.computed_permanent(ta).unwrap().keywords().contains(&crabomination::card::Keyword::FirstStrike),
        "active player 0 owns it - first strike on");
    g.active_player_idx = 1;
    assert!(!g.computed_permanent(ta).unwrap().keywords().contains(&crabomination::card::Keyword::FirstStrike),
        "off-turn - first strike off");
}

/// Yuan-Ti Malison is unblockable while attacking alone.
#[test]
fn yuan_ti_malison_unblockable_alone() {
    let mut g = two_player_game();
    let snake = g.add_card_to_battlefield(0, catalog::yuan_ti_malison());
    let wall = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(snake);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: snake, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert!(!g.blocker_can_block_attacker(wall, snake), "unblockable while alone");
}

/// Precipitous Drop gives -2/-2, deepening to -5/-5 once a dungeon is done.
#[test]
fn precipitous_drop_scales_with_completion() {
    let mut g = two_player_game();
    let big = g.add_card_to_battlefield(1, catalog::wurmcoil_engine()); // 6/6
    let drop = g.add_card_to_hand(0, catalog::precipitous_drop());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: drop, target: Some(crabomination::game::types::Target::Permanent(big)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast the aura");
    drain_stack(&mut g);
    assert!(g.players[0].dungeon.is_some(), "aura ETB ventured");
    let c = g.computed_permanent(big).unwrap();
    assert_eq!((c.power, c.toughness), (4, 4), "-2/-2 before completion");
    g.players[0].dungeons_completed = 1;
    let c = g.computed_permanent(big).unwrap();
    assert_eq!((c.power, c.toughness), (1, 1), "-5/-5 once completed");
}

/// Bar the Gate counters a creature spell and ventures; rejects noncreature.
#[test]
fn bar_the_gate_counters_creature_spells() {
    let mut g = two_player_game();
    g.step = crabomination::game::TurnStep::PreCombatMain;
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    let gate = g.add_card_to_hand(1, catalog::bar_the_gate());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast bear");
    g.players[1].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[1].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: gate, target: Some(crabomination::game::types::Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("counter the bear");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "bear countered");
    assert!(g.players[1].dungeon.is_some(), "and ventured");
}

/// Radiant Solar ventures when itself or another nontoken creature enters.
#[test]
fn radiant_solar_ventures_on_nontoken_creature_etb() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::radiant_solar());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast bear");
    drain_stack(&mut g);
    assert!(g.players[0].dungeon.is_some(), "ventured off the bear's ETB");
}

/// Fates' Reversal returns a graveyard creature and ventures.
#[test]
fn fates_reversal_returns_and_ventures() {
    let mut g = two_player_game();
    let dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::fates_reversal());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: Some(crabomination::game::types::Target::Permanent(dead)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == dead), "creature back to hand");
    assert!(g.players[0].dungeon.is_some(), "ventured");
}

/// Delver's Torch ventures when the equipped creature attacks.
#[test]
fn delvers_torch_ventures_on_equipped_attack() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let torch = g.add_card_to_battlefield(0, catalog::delvers_torch());
    g.clear_sickness(bear);
    g.step = crabomination::game::TurnStep::PreCombatMain;
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::Equip { equipment: torch, target: bear })
        .expect("equip");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.players[0].dungeon.is_some(), "ventured off the equipped attack");
}

/// Ranger's Hawk taps another creature as its venture activation cost.
#[test]
fn rangers_hawk_taps_helper_to_venture() {
    let mut g = two_player_game();
    g.step = crabomination::game::TurnStep::PreCombatMain;
    let hawk = g.add_card_to_battlefield(0, catalog::rangers_hawk());
    let helper = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(hawk);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: hawk, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("venture");
    drain_stack(&mut g);
    assert!(g.players[0].dungeon.is_some(), "ventured");
    assert!(g.battlefield_find(helper).unwrap().tapped, "helper tapped as cost");
}

/// Shessra's end-step draw asks for 2 life only after a creature died.
#[test]
fn shessra_pays_two_life_to_draw_after_a_death() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::shessra_deaths_whisper());
    g.add_card_to_library(0, catalog::grizzly_bears());
    // No death: the trigger's intervening-if fails, no draw, no life paid.
    let life = g.players[0].life;
    g.fire_step_triggers(crabomination::TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life, "no death, no prompt");
    // A creature dies, then the end step fires the pay-2-draw.
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&crabomination::effect::Effect::Destroy {
        what: crabomination::effect::Selector::EachPermanent(
            crabomination::card::SelectionRequirement::HasCreatureType(crabomination::card::CreatureType::Bear),
        ),
    }, &ctx).unwrap();
    let _ = bear;
    let hand = g.players[0].hand.len();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.fire_step_triggers(crabomination::TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life - 2, "paid 2 life");
    assert_eq!(g.players[0].hand.len(), hand + 1, "drew a card");
}

/// Ellywick +1 ventures; the -7 emblem grants trample and haste outright and
/// +2/+2 per differently named dungeon completed (a repeat counts once).
#[test]
fn ellywick_ventures_and_emblem_anthems() {
    let mut g = two_player_game();
    g.step = crabomination::game::TurnStep::PreCombatMain;
    let elly = g.add_card_to_battlefield(0, catalog::ellywick_tumblestrum());
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: elly, ability_index: 0, target: None, x_value: None,
    }).expect("+1");
    drain_stack(&mut g);
    assert!(g.players[0].dungeon.is_some(), "+1 ventured");
    // Force the ultimate: top up loyalty and reset the per-turn use.
    g.battlefield_find_mut(elly).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 8);
    g.battlefield_find_mut(elly).unwrap().loyalty_uses_this_turn = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: elly, ability_index: 2, target: None, x_value: None,
    }).expect("-7");
    drain_stack(&mut g);
    assert_eq!(g.players[0].emblems.len(), 1, "emblem minted");
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.computed_permanent(bear).unwrap();
    assert_eq!((b.power, b.toughness), (2, 2), "no dungeon completed yet");
    assert!(b.keywords().contains(&crabomination::card::Keyword::Trample), "trample granted");
    assert!(b.keywords().contains(&crabomination::card::Keyword::Haste), "haste granted");
    for d in ["Tomb of Annihilation", "Lost Mine of Phandelver", "Tomb of Annihilation"] {
        g.players[0].completed_dungeons.push(d.into());
    }
    g.players[0].dungeons_completed = 3;
    let b = g.computed_permanent(bear).unwrap();
    assert_eq!((b.power, b.toughness), (6, 6), "+2/+2 for each of two distinct dungeons");
}

/// Ellywick -2: the picked creature to hand, "if it's legendary, you gain 3
/// life" — the rider it shipped without (oracle-verb audit, `gain_life`).
#[test]
fn ellywick_minus_two_gains_three_for_a_legend() {
    let mut g = two_player_game();
    g.step = crabomination::game::TurnStep::PreCombatMain;
    let elly = g.add_card_to_battlefield(0, catalog::ellywick_tumblestrum());
    // AutoDecider keeps the top revealed card; a legend on top, then filler.
    let legend = g.add_card_to_library(0, catalog::quintorius_field_historian());
    for _ in 0..5 { g.add_card_to_library(0, catalog::forest()); }
    let life = g.players[0].life;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: elly, ability_index: 1, target: None, x_value: None,
    }).expect("-2");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == legend), "legend picked to hand");
    assert_eq!(g.players[0].life, life + 3, "legendary pick gains 3");
}

// ── AFR wave 3 ──────────────────────────────────────────────────────────────

/// Priest of Ancient Lore ETBs into a life and a card.
#[test]
fn priest_of_ancient_lore_gains_and_draws() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    let priest = g.add_card_to_hand(0, catalog::priest_of_ancient_lore());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    let hand = g.players[0].hand.len();
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: priest, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast priest");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 1);
    assert_eq!(g.players[0].hand.len(), hand, "cast the priest (-1), drew (+1)");
}

/// Circle of Dreams Druid taps for {G} per creature you control.
#[test]
fn circle_of_dreams_druid_scales_with_creatures() {
    let mut g = two_player_game();
    let druid = g.add_card_to_battlefield(0, catalog::circle_of_dreams_druid());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(druid);
    g.perform_action(GameAction::ActivateAbility {
        card_id: druid, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("tap for mana");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(crabomination::mana::Color::Green), 3,
        "druid + two bears = {{G}}{{G}}{{G}}");
}

/// Manticore's ETB kill only hits a creature already damaged this turn.
#[test]
fn manticore_finishes_a_damaged_creature() {
    let mut g = two_player_game();
    let big = g.add_card_to_battlefield(1, catalog::wurmcoil_engine());
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&crabomination::effect::Effect::DealDamage {
        to: crabomination::effect::Selector::EachPermanent(
            crabomination::card::SelectionRequirement::HasCreatureType(crabomination::card::CreatureType::Wurm),
        ),
        amount: crabomination::effect::Value::Const(1),
    }, &ctx).unwrap();
    let mant = g.add_card_to_hand(0, catalog::manticore());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: mant, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("flash in");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == big), "damaged Wurmcoil destroyed");
}

/// Plundering Barbarian mode 1 mints a Treasure.
#[test]
fn plundering_barbarian_pries_open_a_treasure() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)]));
    let barb = g.add_card_to_hand(0, catalog::plundering_barbarian());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: barb, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast barbarian");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Treasure"), "Treasure minted");
}

/// Half-Elf Monk taps a creature for {1}{W}, {T}.
#[test]
fn half_elf_monk_taps_target() {
    let mut g = two_player_game();
    let monk = g.add_card_to_battlefield(0, catalog::half_elf_monk());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(monk);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: monk, ability_index: 0,
        target: Some(crabomination::game::types::Target::Permanent(bear)),
        additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("tap the bear");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).unwrap().tapped);
}

/// Dwarfhold Champion is 3/1, and 3/3 while equipped.
#[test]
fn dwarfhold_champion_tougher_while_equipped() {
    let mut g = two_player_game();
    let champ = g.add_card_to_battlefield(0, catalog::dwarfhold_champion());
    let torch = g.add_card_to_battlefield(0, catalog::delvers_torch());
    let c = g.computed_permanent(champ).unwrap();
    assert_eq!((c.power, c.toughness), (3, 1));
    g.step = crabomination::game::TurnStep::PreCombatMain;
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::Equip { equipment: torch, target: champ }).expect("equip");
    drain_stack(&mut g);
    let c = g.computed_permanent(champ).unwrap();
    assert_eq!((c.power, c.toughness), (4, 4), "+1/+1 torch and +0/+2 while-equipped");
}

/// Werewolf Pack Leader draws only on a 6+ total power attack (pack tactics).
#[test]
fn werewolf_pack_leader_pack_tactics() {
    let mut g = two_player_game();
    let leader = g.add_card_to_battlefield(0, catalog::werewolf_pack_leader());
    let wurm = g.add_card_to_battlefield(0, catalog::wurmcoil_engine());
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.clear_sickness(leader);
    g.clear_sickness(wurm);
    let hand = g.players[0].hand.len();
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: leader, target: AttackTarget::Player(1) },
        Attack { attacker: wurm, target: AttackTarget::Player(1) },
    ])).expect("attack with 9 power");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "pack tactics drew");
}

/// Bug fix: Mad Wizard's Lair drew three and dropped the free cast. Oracle:
/// "Draw three cards and reveal them. You may cast one of them without paying
/// its mana cost" — one of the drawn cards, never a card already in hand.
#[test]
fn mad_wizards_lair_casts_one_drawn_card_free() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    let held = g.add_card_to_hand(0, catalog::grizzly_bears());
    let drawn = g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_library(0, catalog::island());
    g.players[0].dungeon = Some(("Dungeon of the Mad Mage".into(), 7)); // Deep Mines → Lair
    venture(&mut g, &venture_ctx(sword));
    assert!(g.battlefield_find(drawn).is_some(), "the drawn bear was cast free");
    assert!(g.players[0].hand.iter().any(|c| c.id == held), "the held bear stays in hand");
    assert_eq!(g.players[0].hand.len(), 3, "held bear + two drawn Islands");

    // Nothing castable among the drawn cards: the held bear is not offered.
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::shortcut_seeker());
    let held = g.add_card_to_hand(0, catalog::grizzly_bears());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    g.players[0].dungeon = Some(("Dungeon of the Mad Mage".into(), 7));
    venture(&mut g, &venture_ctx(sword));
    assert!(g.battlefield_find(held).is_none() && g.players[0].hand.len() == 4);
}
