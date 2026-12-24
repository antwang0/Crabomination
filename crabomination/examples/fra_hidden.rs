//! Export training choices or score FRA samplers. See scripts/fra_hidden.sh.
// Same allocator swap as `bot_ladder` (on by default, `--no-default-features`
// restores the system allocator): this tool's time is engine simulation, and
// the suite's `every_simulating_binary_sets_mimalloc` keeps the list whole.
#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use crabomination::game::GameState;
use crabomination::server::posterior::{self, CensusDecks, Sampler, fra};
use crabomination::table_selfplay::Mode;
use serde_json::json;
use std::collections::BTreeMap;

fn score(g: &GameState, seat: usize, seed: u64, samples: usize, sampler: Sampler) {
    let u = posterior::universe(Mode::SealedFra);
    let (truth, y) = fra::labels(g, seat);
    if truth.is_empty() {
        return;
    }
    let mut freq = BTreeMap::new();
    let mut hits = 0;
    let mut events = [0usize; 5];
    for k in 0..samples {
        let salt =
            seed ^ ((g.turn_number as u64) << 32) ^ (k as u64).wrapping_mul(0x9e3779b97f4a7c15);
        let mut dealt = g.clone();
        sampler.redeal(&mut dealt, seat, salt, u);
        // A hidden identity substitution may not change a fixed-seed deal.
        let opp = 1 - seat;
        if k == 0 {
            let mut other = g.clone();
            let bit = crabomination::card::seat_bit(seat);
            let replacement = g.players[seat]
                .hand
                .first()
                .or_else(|| g.players[seat].library.first())
                .unwrap_or(&g.players[opp].hand[0]);
            if !g.hand_revealed_by_effect(seat, opp) {
                for c in other.players[opp]
                    .hand
                    .iter_mut()
                    .filter(|c| c.known_to & bit == 0)
                {
                    c.definition = replacement.definition.clone();
                }
            }
            // Preserve a potentially public library top even if not marked.
            for c in other.players[opp]
                .library
                .iter_mut()
                .skip(1)
                .filter(|c| c.known_to & bit == 0)
            {
                c.definition = replacement.definition.clone();
            }
            sampler.redeal(&mut other, seat, salt, u);
            for p in 0..2 {
                let zones = |h: &GameState| {
                    h.players[p]
                        .hand
                        .iter()
                        .chain(h.players[p].library.iter())
                        .map(|c| (c.id, c.definition.name))
                        .collect::<Vec<_>>()
                };
                assert_eq!(zones(&other), zones(&dealt));
            }
        }
        let (mut hand, ev) = fra::labels(&dealt, seat);
        assert_eq!(truth.len(), hand.len());
        let mut t = truth.iter().peekable();
        for card in &hand {
            while t.peek().is_some_and(|v| *v < card) {
                t.next();
            }
            if t.peek() == Some(&card) {
                hits += 1;
                t.next();
            }
        }
        hand.dedup();
        for name in hand {
            *freq.entry(name).or_insert(0usize) += 1;
        }
        for (count, event) in events.iter_mut().zip(ev) {
            *count += event as usize;
        }
    }
    let mut names = truth.clone();
    names.dedup();
    for &n in &names {
        freq.entry(n).or_default();
    }
    let brier: f64 = freq
        .iter()
        .map(|(n, &v)| (v as f64 / samples as f64 - names.contains(n) as u8 as f64).powi(2))
        .sum();
    let ll: f64 = truth
        .iter()
        .map(|n| -((freq[n] as f64 + 0.5) / (samples as f64 + 1.)).ln())
        .sum();
    println!(
        "{}",
        json!({"seed":seed,"turn":g.turn_number,"seat":seat,"cards":truth.len(),
        "hits":hits,"n":samples,"brier":brier,"ll":ll,"events":events,"truth":y,
        "ess":fra::effective_decks(g,seat),"hand":truth})
    );
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(
        args.len(),
        5,
        "train|posterior|evidence native|rated|client seed games samples"
    );
    let decks = CensusDecks::parse(&args[1]).unwrap();
    let seed: u64 = args[2].parse().unwrap();
    let games: u64 = args[3].parse().unwrap();
    let samples: usize = args[4].parse().unwrap();
    let sampler = match args[0].as_str() {
        "train" => None,
        "posterior" => Some(Sampler::Posterior),
        "evidence" => Some(Sampler::Evidence),
        _ => panic!("unknown sampler"),
    };
    assert!(samples > 0 && games > 0);
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(move || {
            for i in 0..games {
                // Space seeds apart so XOR-based pool builders cannot share pools
                // across neighbouring matches.
                let s = seed + i * 16;
                fra::visit(s, decks, |g| {
                    for seat in 0..2 {
                        if let Some(method) = sampler {
                            score(g, seat, s, samples, method);
                        } else {
                            let choices = fra::training(g, seat);
                            if !choices.is_empty() {
                                println!("{}", json!({"seed":s,"choices":choices}));
                            }
                        }
                    }
                });
            }
        })
        .unwrap()
        .join()
        .unwrap();
    let stats = posterior::stats();
    eprintln!("deals, fallbacks, pads, off-universe: {stats:?}");
    assert_eq!(stats.1, 0);
}
