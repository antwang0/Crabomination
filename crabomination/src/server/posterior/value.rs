//! Opt-in FRA residual value model. Export and inference share exactly one
//! feature function. Hidden ground truth is used only for diagnostic labels.
use super::{CensusDecks, Mode, Sampler, StackItem, census_template, universe};
use crate::game::GameState;
use crate::recommend::{Pilot, StopReason};
use crate::server::{bot, net_eval};
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};

const PUBLIC: usize = 18;
const EVENTS: usize = 7;
const WIDTH: usize = PUBLIC + EVENTS;
const DEALS: usize = 8;
type Input = [f32; WIDTH];

fn capabilities(g: &GameState, seat: usize) -> [bool; EVENTS] {
    let p = 1 - seat;
    let (_, y) = super::fra::labels(g, seat);
    // Next land availability assumes one draw and no intervening zone changes.
    let pl = &g.players[p];
    let next = pl
        .hand
        .iter()
        .chain(pl.library.first())
        .any(|c| c.definition.is_land());
    let threat = pl
        .hand
        .iter()
        .any(|c| c.definition.is_creature() && c.definition.cost.cmc() >= 4);
    [y[0], y[1], y[2], y[3], y[4], next, threat]
}

pub(crate) fn input(g: &GameState, seat: usize, base: f32, belief: bool) -> Input {
    let mut x = [0.; WIDTH];
    x[0] = base;
    x[1] = g.turn_number.min(24) as f32 / 24.;
    x[2] = (g.active_player_idx == seat) as u8 as f32;
    x[3] = g.step.is_combat_phase() as u8 as f32;
    if let Some(StackItem::Spell { caster, card, .. }) = g.stack.last() {
        x[4] = if *caster == seat { 1. } else { -1. };
        x[5] = card.definition.cost.cmc().min(10) as f32 / 10.;
    }
    for (p, i) in [(seat, 6), (1 - seat, 12)] {
        let pl = &g.players[p];
        x[i] = pl.life.clamp(-10, 40) as f32 / 20.;
        x[i + 1] = pl.hand.len().min(12) as f32 / 7.;
        x[i + 2] = pl.graveyard.len().min(30) as f32 / 20.;
        for c in g
            .battlefield
            .iter()
            .filter(|c| c.controller == p && !c.face_down)
        {
            if c.definition.is_land() {
                x[i + 3] += 0.1;
                if !c.tapped {
                    x[i + 4] += 0.1;
                }
            } else if c.definition.is_creature() {
                x[i + 5] += 0.1;
            }
        }
    }
    if belief {
        let u = universe(Mode::SealedFra);
        for k in 0..DEALS {
            let mut d = g.clone();
            // Common random numbers for competing plays. No game RNG or
            // hidden card identity participates in the salt.
            Sampler::Evidence.redeal(
                &mut d,
                seat,
                0x42aa_12cb ^ (k as u64).wrapping_mul(0x9e3779b97f4a7c15),
                u,
            );
            for (v, y) in x[PUBLIC..].iter_mut().zip(capabilities(&d, seat)) {
                *v += y as u8 as f32 / DEALS as f32;
            }
        }
    }
    x
}

#[derive(serde::Deserialize)]
struct Head {
    version: u8,
    belief: bool,
    deals: usize,
    hidden: Vec<Input>,
    bias: Vec<f32>,
    out: Vec<f32>,
    intercept: f32,
    probe: Input,
    expected: f32,
}
impl Head {
    fn predict(&self, x: &Input) -> f32 {
        let mut delta = self.intercept;
        for ((w, b), a) in self.hidden.iter().zip(&self.bias).zip(&self.out) {
            delta += a * (b + w.iter().zip(x).map(|(v, f)| v * f).sum::<f32>()).tanh();
        }
        let base = x[0].clamp(1e-5, 1. - 1e-5);
        1. / (1. + (1. - base) / base * (-delta.clamp(-0.75, 0.75)).exp())
    }
}
static MODEL: OnceLock<Head> = OnceLock::new();
static CALLS: AtomicU64 = AtomicU64::new(0);
pub fn install(path: &str) {
    let m: Head = serde_json::from_slice(&std::fs::read(path).expect("read FRA value head"))
        .expect("parse FRA value head");
    assert!(
        m.version == 1
            && m.deals == DEALS
            && !m.hidden.is_empty()
            && m.hidden.len() == m.bias.len()
            && m.bias.len() == m.out.len()
    );
    assert!(
        m.belief
            || m.hidden
                .iter()
                .all(|w| w[PUBLIC..].iter().all(|&v| v == 0.))
    );
    assert!(
        (m.predict(&m.probe) - m.expected).abs() < 1e-5,
        "Python/Rust value mismatch"
    );
    assert!(MODEL.set(m).is_ok());
}
pub fn calls() -> u64 {
    CALLS.load(Ordering::Relaxed)
}
pub(crate) fn adjust(g: &GameState, seat: usize, base: f32) -> f32 {
    let Some(m) = MODEL.get() else { return base };
    if g.is_game_over() {
        return base;
    }
    CALLS.fetch_add(1, Ordering::Relaxed);
    m.predict(&input(g, seat, base, m.belief))
}

/// Collect at most one main, combat and live response position per turn.
/// Only the caster's perspective is a forecast of the opponent's response.
pub fn export(seed: u64, decks: CensusDecks) {
    let g = census_template(Mode::SealedFra, seed, decks);
    let pilots = [Pilot::Scored(
        bot::EvalWeights::net_on_default()
            .with_fra_fixes()
            .evidence(),
    ); 2];
    let mut rows = Vec::new();
    let mut last = [0; 3];
    let mut observe = |g: &GameState| {
        if g.is_game_over() || g.pending_decision.is_some() || g.turn_number == 0 {
            return;
        }
        let (kind, seat) = match g.stack.last() {
            Some(StackItem::Spell { caster, .. }) if g.player_with_priority() != *caster => {
                (2, *caster)
            }
            None if g.step.is_main_phase() => (0, g.active_player_idx),
            None if g.step.is_combat_phase() => (1, g.active_player_idx),
            _ => return,
        };
        if last[kind] == g.turn_number {
            return;
        }
        last[kind] = g.turn_number;
        let base = net_eval::win_prob(g, seat, net_eval::SLOT_BEST).unwrap();
        let x = input(g, seat, base, true);
        if rows.is_empty() {
            let mut other = g.clone();
            let p = 1 - seat;
            let bit = crate::card::seat_bit(seat);
            if let Some(card) = g.players[seat]
                .hand
                .first()
                .or_else(|| g.players[seat].library.first())
            {
                if !g.hand_revealed_by_effect(seat, p) {
                    for c in other.players[p]
                        .hand
                        .iter_mut()
                        .filter(|c| c.known_to & bit == 0)
                    {
                        c.definition = card.definition.clone();
                    }
                }
                for c in other.players[p]
                    .library
                    .iter_mut()
                    .skip(1)
                    .filter(|c| c.known_to & bit == 0)
                {
                    c.definition = card.definition.clone();
                }
                let b = net_eval::win_prob(&other, seat, net_eval::SLOT_BEST).unwrap();
                assert_eq!(x, input(&other, seat, b, true), "hidden identity leak");
            }
        }
        rows.push((g.turn_number, kind, seat, x, capabilities(g, seat)));
    };
    let result =
        crate::pod::play_pod_game_observed(&g, &pilots, 4000, seed, None, None, Some(&mut observe));
    if !matches!(result.stop, StopReason::GameOver) {
        eprintln!("excluded {seed} {:?}", result.stop);
        return;
    }
    for (turn, kind, seat, x, events) in rows {
        let y = result.winner.map_or(0.5, |p| (p == seat) as u8 as f32);
        println!(
            "{}",
            serde_json::json!({"game":seed,"turn":turn,"window":kind,"seat":seat,"x":x,"events":events,"y":y})
        );
    }
}
