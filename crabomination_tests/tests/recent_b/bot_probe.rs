//! Which of its abilities a pod bot uses, given a full board, idle mana and six turns against seats that pass.
//!
//!     PROBE=names.txt cargo test -p crabomination_tests --test recent_b -- --ignored --nocapture bot_probe
//!
//! One name a line; prints the abilities never activated. `TRACE=1` prints the seat's actions.

use std::collections::HashSet;

use crabomination::card::CardDefinition;
use crabomination::catalog;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::server::bot::{Bot, HeuristicBot};

use super::judge_kit::*;

/// The abilities of `def` (loyalty ones from 100) used in six of its controller's turns.
fn used(def: CardDefinition) -> HashSet<usize> {
    let mut g = pod(3);
    for p in 0..3 {
        g.seat_commanders(p, vec![catalog::kozilek_the_great_distortion()]);
        for i in 0..40 {
            let card = if i % 3 == 0 { catalog::craw_wurm() } else { catalog::forest() };
            g.add_card_to_library(p, card);
        }
        ready(&mut g, p, catalog::grizzly_bears());
        for def in [catalog::grizzly_bears(), catalog::shock(), catalog::forest(), catalog::sol_ring()] {
            g.add_card_to_graveyard(p, def);
        }
    }
    for land in [catalog::plains, catalog::island, catalog::swamp, catalog::mountain, catalog::forest] {
        ready(&mut g, 0, land());
        ready(&mut g, 0, land());
    }
    for def in [catalog::serra_angel(), catalog::grizzly_bears(), catalog::ornithopter()] {
        ready(&mut g, 0, def);
    }
    let id = ready(&mut g, 0, def.clone());
    if def.base_loyalty > 0 {
        g.battlefield_find_mut(id).unwrap().add_counters(crabomination::card::CounterType::Loyalty, def.base_loyalty);
    }
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let (mut bot, mut out, mut mine) = (HeuristicBot::new(), HashSet::new(), 0);
    let mut was = (0, TurnStep::PreCombatMain);
    for _ in 0..4000 {
        if g.is_game_over() || mine > 6 {
            break;
        }
        let seat = g.player_with_priority();
        let action = if seat == 0 || g.pending_decision.is_some() { bot.next_action(&g, seat) } else { None };
        match &action {
            Some(GameAction::ActivateAbility { card_id, ability_index, .. }) if *card_id == id => {
                out.insert(*ability_index);
            }
            Some(GameAction::ActivateLoyaltyAbility { card_id, ability_index, .. }) if *card_id == id => {
                out.insert(100 + *ability_index);
            }
            _ => {}
        }
        if std::env::var_os("TRACE").is_some() && seat == 0 && !matches!(action, None | Some(GameAction::PassPriority)) {
            println!("t{} {:?} {:?} life {:?}", g.turn_number, g.step, action, g.players.iter().map(|p| p.life).collect::<Vec<_>>());
        }
        if g.perform_action(action.unwrap_or(GameAction::PassPriority)).is_err() && g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
        if was != (g.active_player_idx, g.step) {
            mine += usize::from(g.active_player_idx == 0 && was.0 != 0);
            was = (g.active_player_idx, g.step);
        }
    }
    out
}

#[test]
#[ignore = "a probe: PROBE=names.txt"]
fn bot_probe() {
    let Ok(names) = std::env::var("PROBE").map(|p| std::fs::read_to_string(p).unwrap()) else { return };
    let names: HashSet<&str> = names.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    for f in catalog::all_known_factories() {
        let def = f();
        if !names.contains(def.name) {
            continue;
        }
        let used = used(def.clone());
        let plain = def.activated_abilities.iter().enumerate().map(|(i, a)| (i, &a.effect));
        let all = plain.chain(def.loyalty_abilities.iter().enumerate().map(|(i, a)| (100 + i, &a.effect)));
        for (i, e) in all.filter(|(i, _)| !used.contains(i)) {
            println!("{} #{i}: {}", def.name, e.effect_short_text());
        }
    }
}

/// Krenko stays home to make Goblins; {X}{X} is priced twice; idle mana finds the rest.
#[test]
fn a_pod_bot_uses_what_it_has() {
    for (def, index) in [
        (catalog::krenko_mob_boss(), 0),
        (catalog::death_kiss(), 0),
        (catalog::burnished_hart(), 0),
        (catalog::rogues_passage(), 1),
        (catalog::kessig_wolf_run(), 1),
        (catalog::war_room(), 1),
    ] {
        let name = def.name;
        assert!(used(def).contains(&index), "{name} #{index}");
    }
}
