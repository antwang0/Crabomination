//! Census: every card with a mana ability, alone on a board with fodder, a {C} source and a full
//! graveyard. A colour its controller can make by hand and a payment never finds is a row
//! (`payer_census ["Name" ..]`). Not built with the workspace: copy it to
//! `crabomination_tests/examples/`, `scripts/fast.sh build -p crabomination_tests --example
//! payer_census`, run it (5 s for all), delete the copy.
//! 2026-12-24: 1,869 cards, 11 rows, six of them bugs (Bloom Tender, Faeburrow Elder ..). What is
//! left: chosen-type lands on a board that chose nothing, and Foraging Wickermaw (its colour is
//! chosen as it resolves).
use crabomination::card::*;
use crabomination::catalog;
use crabomination::game::actions::is_mana_ability_public;
use crabomination::game::types::*;
use crabomination::game::*;
use crabomination::mana::{Color, ManaCost, ManaSymbol};

fn board(def: &CardDefinition) -> (GameState, CardId) {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for f in [catalog::grizzly_bears as fn() -> CardDefinition, catalog::hill_giant, catalog::ornithopter, catalog::ornithopter, catalog::wastes, catalog::wastes, catalog::wastes] {
        let id = g.add_card_to_battlefield(0, f());
        g.clear_sickness(id);
    }
    for f in [catalog::grizzly_bears as fn() -> CardDefinition, catalog::lightning_bolt, catalog::island, catalog::sol_ring, catalog::divination] {
        g.add_card_to_graveyard(0, f());
        g.add_card_to_graveyard(1, f());
        g.add_card_to_hand(0, f());
        for p in 0..3 { for _ in 0..4 { g.add_card_to_library(p, f()); } }
    }
    for f in [catalog::plains as fn() -> CardDefinition, catalog::island, catalog::swamp, catalog::mountain, catalog::forest] {
        g.add_card_to_battlefield(1, f());
    }
    g.players[0].energy = 6;
    let id = g.add_card_to_battlefield(0, def.clone());
    g.clear_sickness(id);
    if let Some(c) = g.battlefield_find_mut(id) {
        for k in [CounterType::Charge, CounterType::Storage, CounterType::PlusOnePlusOne, CounterType::Dream] { c.add_counters(k, 3); }
        for a in &def.activated_abilities {
            if let Some((k, n)) = a.remove_counter_cost { c.add_counters(k, n + 2); }
            if let Some(k) = a.remove_counter_x { c.add_counters(k, 2); }
        }
    }
    (g, id)
}

fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let mut seen = std::collections::HashSet::new();
    let (mut n, mut rows) = (0, 0);
    std::panic::set_hook(Box::new(|_| {}));
    for f in catalog::all_known_factories() {
        let d = f();
        if !seen.insert(d.name) || (!names.is_empty() && !names.iter().any(|x| x == d.name)) { continue; }
        if !(d.is_permanent()) || !d.activated_abilities.iter().any(|a| is_mana_ability_public(&a.effect)) { continue; }
        n += 1;
        let out = std::panic::catch_unwind(|| {
            let (base, id) = board(&d);
            let mut bad = Vec::new();
            for (i, a) in d.activated_abilities.iter().enumerate() {
                if !is_mana_ability_public(&a.effect) || a.from_hand || a.from_graveyard { continue; }
                let mut made = Vec::new();
                for x in [None, Some(1), Some(2)] {
                    let mut g = base.clone();
                    let act = GameAction::ActivateAbility { card_id: id, ability_index: i, target: None, additional_targets: vec![], x_value: x, mode: None };
                    if g.perform_action(act).is_err() { continue; }
                    for c in Color::ALL { if g.players[0].mana_pool.amount(c) > 0 && !made.contains(&c) { made.push(c); } }
                }
                for c in made {
                    let mut g = base.clone();
                    let probe = CardDefinition { name: "Probe", card_types: vec![CardType::Artifact], cost: ManaCost { symbols: vec![ManaSymbol::Colored(c)].into() }, ..Default::default() };
                    let p = g.add_card_to_hand(0, probe);
                    let act = GameAction::CastSpell { card_id: p, target: None, additional_targets: vec![], mode: None, x_value: None };
                    if let Err(e) = g.perform_action(act) { bad.push(format!("[{i}] {c:?} {e:?}")); }
                }
            }
            bad
        });
        match out {
            Ok(b) if b.is_empty() => {}
            Ok(b) => { rows += 1; println!("{}: {}", d.name, b.join("; ")); }
            Err(_) => println!("PANIC {}", d.name),
        }
    }
    eprintln!("{n} cards, {rows} rows");
}
