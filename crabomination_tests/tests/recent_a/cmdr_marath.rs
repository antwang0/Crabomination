//! Commander: the Nature of the Beast precon (C13, Marath,
//! `decks::cmdr_marath`).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase(seats: usize) -> GameState {
    let mut g = if seats == 2 { two_player_game() } else { multi_player_game(seats) };
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 20);
    }
    g.players[seat].mana_pool.add_colorless(20);
}

fn act(g: &mut GameState, action: GameAction) -> Result<(), String> {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(action).map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn cast_at(g: &mut GameState, id: CardId, targets: &[Target]) -> Result<(), String> {
    act(g, GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
}

fn activate(g: &mut GameState, id: CardId, index: usize, targets: &[Target], x: Option<u32>, mode: Option<usize>) -> Result<(), String> {
    act(g, GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        x_value: x,
        mode,
    })
}

fn named(g: &GameState, seat: usize, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).map(|c| c.id).collect()
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).expect("on the battlefield");
    (c.power, c.toughness)
}

fn plus(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).map(|c| c.counter_count(CounterType::PlusOnePlusOne)).unwrap_or(0)
}

fn attack_with(g: &mut GameState, attackers: &[CardId], defender: usize) {
    for a in attackers {
        g.clear_sickness(*a);
    }
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = g.active_player_idx;
    g.perform_action(GameAction::DeclareAttackers(
        attackers.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(defender) }).collect(),
    ))
    .expect("attack");
    drain_stack(g);
}

/// Marath enters with a counter per mana spent and spends X of them on its
/// modes.
#[test]
fn marath_spends_its_counters() {
    let mut g = main_phase(2);
    let m = g.add_card_to_hand(0, catalog::marath_will_of_the_wild());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: m, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(plus(&g, m), 3);
    let life = g.players[1].life;
    activate(&mut g, m, 0, &[Target::Player(1)], Some(2), Some(1)).expect("X = 2 damage");
    assert_eq!(g.players[1].life, life - 2);
    assert_eq!(plus(&g, m), 1);
}

/// Curse of Chaos lets a player attacking the cursed one loot.
#[test]
fn curse_of_chaos_loots_the_attacker() {
    let mut g = main_phase(3);
    g.add_card_to_library(0, catalog::plains());
    let c = g.add_card_to_hand(0, catalog::curse_of_chaos());
    cast_at(&mut g, c, &[Target::Player(1)]).expect("cast");
    let pitched = g.add_card_to_hand(0, catalog::mountain());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    attack_with(&mut g, &[bear], 1);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == pitched));
    assert_eq!(g.players[0].hand.len(), 1);
}

/// Fiery Justice splits 5 damage, and an opponent gains 5.
#[test]
fn fiery_justice_divides_five() {
    let mut g = main_phase(2);
    let a = g.add_card_to_battlefield(1, catalog::serra_angel());
    let life = g.players[1].life;
    let fj = g.add_card_to_hand(0, catalog::fiery_justice());
    cast_at(&mut g, fj, &[Target::Player(1), Target::Permanent(a)]).expect("cast");
    assert!(g.battlefield_find(a).is_none(), "all five on the Angel");
    assert_eq!(g.players[1].life, life + 5);
}

/// Fiery Justice at three seats: "target opponent gains 5 life" is a target
/// (CR 601.2c, slot 0), so the caster hands the life to the seat it isn't
/// burning; a non-opponent can't be that target.
#[test]
fn fiery_justice_targets_the_opponent_that_gains_life() {
    let mut g = main_phase(3);
    g.players[1].life = 6;
    g.players[2].life = 30;
    let fj = g.add_card_to_hand(0, catalog::fiery_justice());
    cast_at(&mut g, fj, &[Target::Player(2), Target::Player(1)]).expect("cast");
    assert_eq!(g.players[1].life, 1, "five damage, no gain");
    assert_eq!(g.players[2].life, 35, "the targeted opponent gains 5");
    let fj = g.add_card_to_hand(0, catalog::fiery_justice());
    assert!(cast_at(&mut g, fj, &[Target::Player(0), Target::Player(1)]).is_err(), "you aren't an opponent");
    // CR 115.3 — "any number of targets" names each once; the separate
    // "target opponent" may be one of them.
    assert!(
        cast_at(&mut g, fj, &[Target::Player(2), Target::Player(1), Target::Player(1)]).is_err(),
        "the same player twice among the damage targets"
    );
    cast_at(&mut g, fj, &[Target::Player(2), Target::Player(2)]).expect("the gainer may take the damage");
    assert_eq!(g.players[2].life, 35, "+5 then -5");
}

/// From the Ashes: nonbasic lands die; each player fetches a basic per land.
#[test]
fn from_the_ashes_trades_nonbasics_for_basics() {
    let mut g = main_phase(2);
    let nb = g.add_card_to_battlefield(1, catalog::festering_thicket());
    let basic = g.add_card_to_battlefield(1, catalog::forest());
    let lib = g.add_card_to_library(1, catalog::swamp());
    let fa = g.add_card_to_hand(0, catalog::from_the_ashes());
    cast_at(&mut g, fa, &[]).expect("cast");
    assert!(g.battlefield_find(nb).is_none() && g.battlefield_find(basic).is_some());
    assert!(g.battlefield_find(lib).is_some(), "the opponent fetched a basic");
}

/// Gahiji pumps any creature attacking one of your opponents.
#[test]
fn gahiji_pumps_attacks_on_your_opponents() {
    let mut g = main_phase(3);
    g.add_card_to_battlefield(0, catalog::gahiji_honored_one());
    g.active_player_idx = 1;
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    attack_with(&mut g, &[theirs], 2);
    assert_eq!(pt(&g, theirs), (4, 2), "attacking seat 2, an opponent of Gahiji's");
}

/// Magus of the Arena taps both and makes them fight: the opponent picks
/// which of their creatures (rulings 2007-02-01), and a headless one gives up
/// its cheapest.
#[test]
fn magus_of_the_arena_forces_a_fight() {
    let mut g = main_phase(2);
    let magus = g.add_card_to_battlefield(0, catalog::magus_of_the_arena());
    g.clear_sickness(magus);
    let angel = g.add_card_to_battlefield(0, catalog::serra_angel());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let wurm = g.add_card_to_battlefield(1, catalog::craw_wurm());
    activate(&mut g, magus, 0, &[Target::Permanent(angel)], None, None).expect("activate");
    assert!(g.battlefield_find(bear).is_none(), "the opponent's cheapest fought");
    assert!(g.battlefield_find(wurm).is_some_and(|c| !c.tapped));
    assert!(g.battlefield_find(angel).unwrap().tapped);
}

/// The opponent's pick is theirs: a prompting opponent sends the Wurm, which
/// trades with the Angel. A hexproof creature can't be the pick (it's a target).
#[test]
fn magus_of_the_arena_lets_the_opponent_choose() {
    let mut g = main_phase(2);
    let magus = g.add_card_to_battlefield(0, catalog::magus_of_the_arena());
    g.clear_sickness(magus);
    let angel = g.add_card_to_battlefield(0, catalog::serra_angel());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let wurm = g.add_card_to_battlefield(1, catalog::craw_wurm());
    let scout = g.add_card_to_battlefield(1, catalog::gladecover_scout());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(Target::Permanent(wurm))]));
    activate(&mut g, magus, 0, &[Target::Permanent(angel)], None, None).expect("activate");
    assert!(g.battlefield_find(angel).is_none() && g.battlefield_find(wurm).is_none(), "the Wurm fought (4 back kills it)");
    let asked = g.decider.kind();
    if let crabomination::decision::DeciderKind::Scripted { asked, .. } = asked {
        let offered = asked.iter().find_map(|d| match d {
            crabomination::decision::Decision::ChooseTarget { legal, .. } => Some(legal.clone()),
            _ => None,
        });
        assert!(offered.is_some_and(|c| !c.contains(&Target::Permanent(scout))), "hexproof isn't offered");
    }
}

/// Mayael puts a power-5 creature from the top five onto the battlefield.
#[test]
fn mayael_finds_a_fatty() {
    let mut g = main_phase(2);
    let big = g.add_card_to_library(0, catalog::rakeclaw_gargantuan());
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::plains());
    }
    let m = g.add_card_to_battlefield(0, catalog::mayael_the_anima());
    g.clear_sickness(m);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![big])]));
    activate(&mut g, m, 0, &[], None, None).expect("activate");
    assert!(g.battlefield_find(big).is_some());
}

/// Mystic Barrier points every attack at the nearest opponent one way.
#[test]
fn mystic_barrier_restricts_attacks() {
    let mut g = main_phase(4);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(0)]));
    let mb = g.add_card_to_hand(0, catalog::mystic_barrier());
    cast_at(&mut g, mb, &[]).expect("cast");
    assert_eq!(g.attackable_players_for(0), vec![1], "left is the next seat");
}

/// CR 508.1a — a prompting seat's Barrier direction is its own pick, not the
/// headless "left": it turns the big board away from itself (seat 3 under
/// "left" would attack seat 0 with a Craw Wurm; under "right" seat 1 does).
#[test]
fn mystic_barrier_prompting_seat_turns_the_threat_away() {
    let mut g = main_phase(4);
    g.players[0].wants_ui = true;
    g.add_card_to_battlefield(3, catalog::craw_wurm());
    let mb = g.add_card_to_hand(0, catalog::mystic_barrier());
    cast_at(&mut g, mb, &[]).expect("cast");
    assert_eq!(g.attackable_players_for(0), vec![3], "right: seat 3 is the target, seat 1 the attacker");
}

/// Naya Soulbeast grows by the top cards' mana values.
#[test]
fn naya_soulbeast_counts_the_top_cards() {
    let mut g = main_phase(2);
    g.add_card_to_library(0, catalog::serra_angel());
    g.add_card_to_library(1, catalog::grizzly_bears());
    let nb = g.add_card_to_hand(0, catalog::naya_soulbeast());
    cast_at(&mut g, nb, &[]).expect("cast");
    assert_eq!(plus(&g, nb), 7, "5 + 2");
}

/// CR 603.2 — Naya Soulbeast's reveal is a cast trigger: the count is fixed
/// as it resolves, so a top card that changes before the spell resolves
/// doesn't move it.
#[test]
fn cr_603_2_naya_soulbeast_counts_on_cast() {
    let mut g = main_phase(2);
    g.add_card_to_library(0, catalog::serra_angel());
    g.add_card_to_library(1, catalog::grizzly_bears());
    let nb = g.add_card_to_hand(0, catalog::naya_soulbeast());
    for c in [Color::Green, Color::Green] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add_colorless(6);
    g.perform_action(GameAction::CastSpell { card_id: nb, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    assert_eq!(g.stack.len(), 2, "the spell and its cast trigger");
    g.resolve_top_of_stack().expect("the reveal");
    // The Angel leaves the top before the Soulbeast resolves.
    let top = g.players[0].library.remove(0);
    g.players[0].graveyard.push(top);
    drain_stack(&mut g);
    assert_eq!(plus(&g, nb), 7, "still 5 + 2");
}

/// Rain of Thorns picks any of its three modes.
#[test]
fn rain_of_thorns_hits_three_kinds() {
    let mut g = main_phase(2);
    let art = g.add_card_to_battlefield(1, catalog::sol_ring());
    let ench = g.add_card_to_battlefield(1, catalog::witch_hunt());
    let land = g.add_card_to_battlefield(1, catalog::forest());
    let rt = g.add_card_to_hand(0, catalog::rain_of_thorns());
    act(&mut g, GameAction::CastSpellSpree {
        card_id: rt,
        spree_modes: vec![0, 1, 2],
        target: Some(Target::Permanent(art)),
        additional_targets: vec![Target::Permanent(ench), Target::Permanent(land)],
        x_value: None,
    })
    .expect("cast");
    assert!(g.battlefield_find(art).is_none() && g.battlefield_find(ench).is_none() && g.battlefield_find(land).is_none());
}

/// Rakeclaw gives a big creature first strike; not a small one.
#[test]
fn rakeclaw_grants_first_strike_to_big_creatures() {
    let mut g = main_phase(2);
    let rk = g.add_card_to_battlefield(0, catalog::rakeclaw_gargantuan());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(activate(&mut g, rk, 0, &[Target::Permanent(bear)], None, None).is_err());
    activate(&mut g, rk, 0, &[Target::Permanent(rk)], None, None).expect("itself");
    assert!(g.computed_permanent(rk).unwrap().keywords().contains(&Keyword::FirstStrike));
}

/// Spawning Grounds turns a land into a Beast factory.
#[test]
fn spawning_grounds_makes_beasts() {
    let mut g = main_phase(2);
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let sg = g.add_card_to_hand(0, catalog::spawning_grounds());
    cast_at(&mut g, sg, &[Target::Permanent(land)]).expect("cast");
    // The granted ability follows the Forest's own mana ability.
    activate(&mut g, land, 1, &[], None, None).expect("the granted ability");
    let beasts = named(&g, 0, "Beast");
    assert_eq!(pt(&g, beasts[0]), (5, 5));
}

/// Terra Ravager counts the defending player's lands.
#[test]
fn terra_ravager_counts_defending_lands() {
    let mut g = main_phase(2);
    for _ in 0..4 {
        g.add_card_to_battlefield(1, catalog::forest());
    }
    let tr = g.add_card_to_battlefield(0, catalog::terra_ravager());
    attack_with(&mut g, &[tr], 1);
    assert_eq!(pt(&g, tr), (4, 4));
}

/// Where Ancients Tread fires for a power-5 creature entering.
#[test]
fn where_ancients_tread_burns_on_a_big_arrival() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::where_ancients_tread());
    let life = g.players[1].life;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Target(Target::Player(1))]));
    let rk = g.add_card_to_hand(0, catalog::rakeclaw_gargantuan());
    cast_at(&mut g, rk, &[]).expect("cast");
    assert_eq!(g.players[1].life, life - 5);
}

/// CR 119.7 — Witch Hunt stops life gain and burns its controller.
#[test]
fn cr_119_7_witch_hunt_stops_life_gain() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::witch_hunt());
    let life = g.players[1].life;
    let fj = g.add_card_to_hand(0, catalog::fiery_justice());
    let a = g.add_card_to_battlefield(1, catalog::serra_angel());
    cast_at(&mut g, fj, &[Target::Player(1), Target::Permanent(a)]).expect("cast");
    assert_eq!(g.players[1].life, life, "no gain under Witch Hunt");
}

/// The bot spends Marath's counters: with mana up and a target around, it
/// activates the {X} ability.
#[test]
fn bot_spends_maraths_counters() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = main_phase(2);
    let m = g.add_card_to_battlefield(0, catalog::marath_will_of_the_wild());
    g.battlefield_find_mut(m).unwrap().add_counters(CounterType::PlusOnePlusOne, 5);
    g.clear_sickness(m);
    for _ in 0..5 {
        g.add_card_to_battlefield(0, catalog::mountain());
    }
    g.add_card_to_battlefield(1, catalog::serra_angel());
    let mut bot = HeuristicBot::new();
    let mut used = false;
    for _ in 0..20 {
        g.priority.player_with_priority = 0;
        let Some(action) = bot.next_action(&g, 0) else { break };
        if matches!(action, GameAction::ActivateAbility { card_id, .. } if card_id == m) {
            used = true;
            break;
        }
        let pass = matches!(action, GameAction::PassPriority);
        let _ = g.perform_action(action);
        drain_stack(&mut g);
        if pass {
            break;
        }
    }
    assert!(used, "the bot never spent Marath's counters");
}

/// The bot still casts Naya Soulbeast, a 0/0 whose counters come from its
/// cast trigger.
#[test]
fn naya_soulbeast_bot_casts_it() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = main_phase(2);
    // After combat, so the summon-sick hold doesn't defer the body.
    g.step = TurnStep::PostCombatMain;
    for seat in 0..2 {
        for _ in 0..4 {
            g.add_card_to_library(seat, catalog::serra_angel());
        }
    }
    let nb = g.add_card_to_hand(0, catalog::naya_soulbeast());
    for _ in 0..8 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    let mut bot = HeuristicBot::new();
    for _ in 0..10 {
        g.priority.player_with_priority = 0;
        let Some(action) = bot.next_action(&g, 0) else { break };
        let pass = matches!(action, GameAction::PassPriority);
        let _ = g.perform_action(action);
        drain_stack(&mut g);
        if pass || g.battlefield_find(nb).is_some() {
            break;
        }
    }
    assert_eq!(plus(&g, nb), 10, "the bot cast it");
}

/// The bot's Fiery Justice: slot 0 (the life) goes to an opponent and the
/// divided damage after it still lands on the enemy side (`SlotGroups` routes
/// each slot to its own member's hostility).
#[test]
fn bot_aims_fiery_justice() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = main_phase(3);
    g.step = TurnStep::PostCombatMain;
    g.players[0].hostile_player_targets = true;
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::plateau());
    }
    g.add_card_to_battlefield(0, catalog::forest());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let fj = g.add_card_to_hand(0, catalog::fiery_justice());
    let my_life = g.players[0].life;
    let theirs_before = g.players[1].life + g.players[2].life;
    let mut bot = HeuristicBot::new();
    for _ in 0..20 {
        g.priority.player_with_priority = 0;
        let Some(action) = bot.next_action(&g, 0) else { break };
        let cast = matches!(action, GameAction::CastSpell { card_id, .. } if card_id == fj);
        let pass = matches!(action, GameAction::PassPriority);
        let _ = g.perform_action(action);
        drain_stack(&mut g);
        if cast || pass {
            break;
        }
    }
    assert!(g.players[0].graveyard.iter().any(|c| c.id == fj), "the bot cast Fiery Justice");
    assert_eq!(g.players[0].life, my_life, "no damage or life to its caster");
    assert!(g.battlefield_find(mine).is_some(), "its own Bears are spared");
    let theirs_after = g.players[1].life + g.players[2].life;
    assert!(g.battlefield_find(theirs).is_none() || theirs_after < theirs_before + 5, "the 5 damage hit their side");
    assert!(theirs_after >= theirs_before, "an opponent gained the 5");
}
