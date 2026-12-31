//! `bot_ladder --probe NAMES` (or `seated`, or `@file`): does a bot ever use a permanent's abilities? Three seats of bots play a few turns from a
//! full board, the card already out; every ability of it that isn't mana is counted by the step it was used in. An empty
//! row is one the bot can't weigh, or whose condition the board never meets: `unplayed_census.py --dead` finds the
//! candidates in real games, and this says which of them are holes.

use std::collections::BTreeMap;

use crate::card::{CardDefinition, CardId, CounterType};
use crate::catalog;
use crate::cube::CardFactory;
use crate::game::GameState;
use crate::game::types::{GameAction, TurnStep};
use crate::server::bot::{Bot, HeuristicBot};

/// The turns each game runs for (three rounds of the table).
const LAST_TURN: u32 = 12;

/// Uses by ability and step over `seeds` games, and the turns the card was there for.
pub fn uses(def: &CardDefinition, seeds: u64) -> (BTreeMap<String, u32>, u32) {
    let mut all = BTreeMap::new();
    let turns = (0..seeds).map(|seed| play(def, seed, &mut all)).sum();
    (all, turns)
}

/// The permanents among `cards` with an activated ability that isn't a mana ability, by name.
pub fn with_abilities<'a>(cards: impl Iterator<Item = &'a CardFactory>) -> Vec<String> {
    let mut names: Vec<String> = cards
        .map(|f| f())
        .filter(|d| {
            !d.loyalty_abilities.is_empty()
                || d.activated_abilities.iter().any(|a| {
                    !a.from_hand && !a.from_graveyard && !crate::game::actions::is_mana_ability(&a.effect)
                })
        })
        .map(|d| d.name.to_string())
        .collect();
    names.sort();
    names.dedup();
    names
}

fn put(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    if let Some(c) = g.battlefield_find_mut(id) {
        c.tapped = false;
    }
    id
}

/// Every third game the opponents have removal. Seat 0 has two of each basic, a few creatures and one of most things a cost asks for; the others a bit less.
fn board(def: &CardDefinition, seed: u64) -> (GameState, CardId) {
    let mut g = crate::game::multi_player_game(3);
    g.rng.reseed(seed);
    let spells: [fn() -> CardDefinition; 10] = [
        catalog::grizzly_bears, catalog::hill_giant, catalog::serra_angel, catalog::craw_wurm, catalog::lightning_bolt,
        catalog::sol_ring, catalog::divination, catalog::doom_blade, catalog::bonesplitter, catalog::glorious_anthem,
    ];
    let lands: [fn() -> CardDefinition; 5] =
        [catalog::plains, catalog::island, catalog::swamp, catalog::mountain, catalog::forest];
    for s in 0..3 {
        let deal = |k: usize| match k {
            4 | 7 if s > 0 && seed % 3 != 2 => catalog::hill_giant(),
            k => spells[k](),
        };
        g.seat_commanders(s, vec![catalog::isamaru_hound_of_konda()]);
        for i in 0..50 {
            let k = (i * 7 + s * 3 + seed as usize) % 17;
            let d = if k < 7 { lands[(i + s + seed as usize) % 5]() } else { deal(k - 7) };
            g.add_card_to_library(s, d);
        }
        for l in &lands {
            for _ in 0..if s == 0 && seed != 1 { 3 } else { 1 } {
                put(&mut g, s, l());
            }
        }
        put(&mut g, s, catalog::grizzly_bears());
        put(&mut g, s, catalog::hill_giant());
        for d in [catalog::serra_angel(), catalog::sol_ring(), catalog::opt(), catalog::forest()] {
            g.add_card_to_graveyard(s, d);
        }
        for i in 0..3 {
            g.add_card_to_hand(s, deal((i * 3 + s + seed as usize) % 10));
        }
        g.players[s].life = 40;
    }
    for d in [catalog::bonesplitter(), catalog::memnite(), catalog::craw_wurm()] {
        put(&mut g, 0, d);
    }
    for token in ["Treasure", "Clue", "Food"] {
        if let Some(d) = catalog::lookup_by_name(token) {
            put(&mut g, 0, d);
        }
    }
    put(&mut g, 1, catalog::air_elemental());
    put(&mut g, 2, catalog::sol_ring());
    supply(&mut g, def);
    let id = put(&mut g, 0, def.clone());
    // One that enters with X counters has some.
    if g.battlefield_find(id).is_some_and(|c| c.definition.enters_with_counters.is_some() && c.counter_sum() == 0) {
        let kind = def.enters_with_counters.as_ref().map_or(CounterType::PlusOnePlusOne, |(k, _)| *k);
        g.battlefield_find_mut(id).unwrap().add_counters(kind, 3);
    }
    for (kind, n) in def.activated_abilities.iter().filter_map(|a| a.remove_counter_cost) {
        g.battlefield_find_mut(id).unwrap().add_counters(kind, n * 2);
    }
    g.step = TurnStep::Upkeep;
    (g, id)
}

/// What `def`'s abilities ask for that no ordinary board has: energy, a tribe, things to search for.
fn supply(g: &mut GameState, def: &CardDefinition) {
    let text = format!("{:?}", def.activated_abilities);
    g.players[0].energy = 12;
    if text.contains("CreatureType(") {
        for _ in 0..5 {
            put(g, 0, catalog::universal_automaton());
            g.add_card_to_library(0, catalog::universal_automaton());
        }
    }
    if text.contains("Graveyard") || text.contains("Move") {
        for d in [catalog::mind_stone(), catalog::sword_of_fire_and_ice(), catalog::oblivion_ring(), catalog::universal_automaton(), catalog::isamaru_hound_of_konda()] {
            g.add_card_to_graveyard(0, d);
        }
    }
    if text.contains("Search") {
        for d in [
            catalog::sword_of_fire_and_ice(), catalog::shivan_dragon(), catalog::akroma_angel_of_wrath(), catalog::wurmcoil_engine(),
            catalog::oblivion_ring(), catalog::solemn_simulacrum(), catalog::llanowar_elves(), catalog::isamaru_hound_of_konda(),
        ] {
            g.add_card_to_library(0, d);
        }
    }
}

fn play(def: &CardDefinition, seed: u64, seen: &mut BTreeMap<String, u32>) -> u32 {
    let (mut g, id) = board(def, seed);
    let log = std::env::var_os("CRAB_PROBE_LOG").is_some() && seed == 0;
    let mut bots = [HeuristicBot::new(), HeuristicBot::new(), HeuristicBot::new()];
    for _ in 0..3000 {
        if g.is_game_over() || g.turn_number > LAST_TURN || g.battlefield_find(id).is_none() {
            break;
        }
        let Some((seat, action)) = (0..3).find_map(|s| bots[s].next_action(&g, s).map(|a| (s, a))) else { break };
        if log && !matches!(action, GameAction::PassPriority) {
            eprintln!("turn {} {:?} seat {seat}: {action:?}", g.turn_number, g.step);
        }
        let used = match &action {
            GameAction::ActivateAbility { card_id, ability_index, .. } if *card_id == id => {
                let whose = if g.active_player_idx == seat { "" } else { " (theirs)" };
                Some(format!("#{ability_index} {:?}{whose}", g.step))
            }
            GameAction::ActivateLoyaltyAbility { card_id, ability_index, .. } if *card_id == id => {
                Some(format!("loyalty #{ability_index}"))
            }
            _ => None,
        };
        if let Some(k) = used {
            *seen.entry(k).or_default() += 1;
        }
        if g.perform_action(action).is_err() && g.perform_action(GameAction::PassPriority).is_err() {
            break;
        }
    }
    g.turn_number
}

/// One line an ability: the card, which one, what it does, the turns the card saw, and each step it was used in.
pub fn report(names: &[String], seeds: u64, threads: usize) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            let work = || {
                while let Some(name) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let Some(def) = catalog::lookup_by_name(name) else {
                        println!("{name}\t?");
                        continue;
                    };
                    let (seen, turns) = uses(&def, seeds);
                    let row = |i: usize, tag: &str| {
                        let hits: Vec<String> =
                            seen.iter().filter(|(k, _)| k.starts_with(&format!("{tag}{i} ")) || **k == format!("{tag}{i}")).map(|(k, n)| format!("{k} x{n}")).collect();
                        hits.join(", ")
                    };
                    for (i, ab) in def.activated_abilities.iter().enumerate() {
                        if !crate::game::actions::is_mana_ability(&ab.effect) && !ab.from_hand && !ab.from_graveyard {
                            println!("{name}\t#{i}\t{}\t{turns}\t{}", crate::server::view::ability_effect_label(&ab.effect), row(i, "#"));
                        }
                    }
                    for (i, ab) in def.loyalty_abilities.iter().enumerate() {
                        println!("{name}\tloyalty #{i}\t{}\t{turns}\t{}", ab.loyalty_cost, row(i, "loyalty #"));
                    }
                }
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(scope, work).expect("spawn");
        }
    });
}
