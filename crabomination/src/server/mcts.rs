//! A Monte Carlo bot: pick the play whose random continuations turn out
//! best, rather than the play that scores best right now.
//!
//! The heuristic bot in [`super::bot`] *evaluates* a position; this one
//! *plays it out*: each candidate gets a number of short continuations
//! under a cheap policy, and the best average wins. It needs no opinion of
//! a board beyond the final score, so it can find lines no rule encodes.
//!
//! ## What this is, precisely
//!
//! Root-level Monte Carlo with UCB1 allocation and depth-limited rollouts —
//! not full MCTS. One level of tree (the root's candidates); below it,
//! rollouts run to a turn horizon and are scored with the heuristic bot's
//! evaluator. Deliberate: bots run in debug builds (see CLAUDE.md), where a
//! rollout to game end costs thousands of heuristic decisions, so spending
//! the whole budget at the root is what makes search affordable at all.
//! [`MctsConfig`] exposes the knobs so the trade can be re-measured.
//!
//! ## Measured result (original root-only search)
//!
//! It lost: 41.5 % [38.5, 44.6] over 1000 ladder games against the
//! heuristic bot at ~33x the wall clock; `heuristic_rollouts` narrowed it to
//! 45.0 % over 240 games at ~54x. Rollout quality was the binding
//! constraint, for reasons that are properties of Magic, not bugs:
//!
//! * **The rollout policy is the estimator.** 24 uniform-random samples over
//!   a two-turn horizon is a very noisy estimate against a noiseless
//!   hand-tuned evaluator.
//! * **Rollouts can't reach a result.** A truncated playout is scored by the
//!   same heuristic evaluator, so the search averages noisy samples *of*
//!   that opinion rather than escaping it.
//! * **Branching is enormous and mostly irrelevant.** Most priority-window
//!   actions are passes and taps; the interesting branching is narrow but
//!   deep, the worst shape for a root-budget search.
//!
//! Hence the directions taken since: strong rollout policies and cheaper
//! search to afford depth.
//!
//! ## Hidden information
//!
//! Rollouts re-shuffle every library first, so the search optimises against
//! the draw distribution rather than the actual top cards (the classic
//! determinisation failure). Hands stay as they are: this bot sees what the
//! heuristic bot sees, so the ladder compares policies, not information.

use rand::RngExt;
use rand::rng;

/// Wall-clock split of where search time goes (PERF "MCTS leaf-evaluation
/// throughput" candidate). Free unless `CRAB_MCTS_TIMING` is set (one
/// cached bool); the ladder prints the table after a run. Wall clock
/// because the routine image ships neither valgrind nor perf and the
/// question is a coarse four-way split.
pub mod timing {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    use web_time::Instant;

    /// Cloning the root state, once per iteration.
    pub static CLONE_NS: AtomicU64 = AtomicU64::new(0);
    /// Applying the candidate action to the clone.
    pub static ROOT_NS: AtomicU64 = AtomicU64::new(0);
    /// Library shuffle + hidden-zone redeal at the top of each rollout.
    pub static DET_NS: AtomicU64 = AtomicU64::new(0);
    /// The rollout's play-forward loop (policy + engine actions).
    pub static SIM_NS: AtomicU64 = AtomicU64::new(0);
    /// Scoring the horizon state (net encode + forward, or the
    /// heuristic material eval).
    pub static LEAF_NS: AtomicU64 = AtomicU64::new(0);
    /// Inside the leaf: building the encoder's feature vectors
    /// ([`super::super::encode::encode_state`]).
    pub static ENC_NS: AtomicU64 = AtomicU64::new(0);
    /// Inside the leaf: the net's forward pass over the encoded state.
    pub static FWD_NS: AtomicU64 = AtomicU64::new(0);
    pub static ROLLOUTS: AtomicU64 = AtomicU64::new(0);
    pub static SIM_ACTIONS: AtomicU64 = AtomicU64::new(0);
    /// Rollout steps whose picker handed back its dry-run successor, which
    /// the rollout adopted instead of re-running the action (PERF "(V7)").
    pub static SIM_SETTLED: AtomicU64 = AtomicU64::new(0);
    pub static DECISIONS: AtomicU64 = AtomicU64::new(0);
    /// Leaf rewards: count, sum and sum of squares, in billionths — how
    /// flat the reward the bandit sees is.
    pub static LEAF_N: AtomicU64 = AtomicU64::new(0);
    pub static LEAF_SUM: AtomicU64 = AtomicU64::new(0);
    pub static LEAF_SQ: AtomicU64 = AtomicU64::new(0);
    /// Per UCB1 decision, the best arm's mean less the worst's, summed in
    /// billionths — what separation the search actually found.
    pub static SPREAD_SUM: AtomicU64 = AtomicU64::new(0);
    pub static SPREAD_N: AtomicU64 = AtomicU64::new(0);
    /// How rollouts stopped: game over, turn horizon, action fuel, stale.
    pub static ENDS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

    pub fn leaf_value(r: f64) {
        if enabled() {
            LEAF_N.fetch_add(1, Relaxed);
            LEAF_SUM.fetch_add((r * 1e9) as u64, Relaxed);
            LEAF_SQ.fetch_add((r * r * 1e9) as u64, Relaxed);
        }
    }

    pub fn spread(s: f64) {
        if enabled() {
            SPREAD_N.fetch_add(1, Relaxed);
            SPREAD_SUM.fetch_add((s * 1e9) as u64, Relaxed);
        }
    }

    /// Per `next_action` call, its wall time in microseconds, split by
    /// whether it ran a search (the rest are the fallback's own picks).
    static LATENCY: std::sync::Mutex<(Vec<u32>, Vec<u32>)> = std::sync::Mutex::new((Vec::new(), Vec::new()));

    pub fn latency(d: std::time::Duration, searched: bool) {
        let us = d.as_micros().min(u32::MAX as u128) as u32;
        let mut l = LATENCY.lock().unwrap();
        if searched { l.0.push(us) } else { l.1.push(us) }
    }

    /// `p50 / p90 / p99 / max` of the searched calls' wall time, and the
    /// share of all bot time they took — the latency a human waits on.
    pub fn latency_report() -> Option<String> {
        let l = LATENCY.lock().unwrap();
        if l.0.is_empty() {
            return None;
        }
        let mut v = l.0.clone();
        v.sort_unstable();
        let q = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize] as f64 / 1e6;
        let sum = |x: &[u32]| x.iter().map(|&u| u as f64).sum::<f64>() / 1e6;
        Some(format!(
            "mcts latency: {} searched calls, p50 {:.3} s, p90 {:.3} s, p99 {:.3} s, max {:.3} s; mean {:.3} s; \
             {} unsearched calls (mean {:.2} ms); searched share of bot time {:.1} %",
            v.len(),
            q(0.5),
            q(0.9),
            q(0.99),
            q(1.0),
            sum(&v) / v.len() as f64,
            l.1.len(),
            1e3 * sum(&l.1) / l.1.len().max(1) as f64,
            100.0 * sum(&v) / (sum(&v) + sum(&l.1)).max(1e-9),
        ))
    }

    pub fn rollout_end(kind: usize) {
        if enabled() {
            ENDS[kind].fetch_add(1, Relaxed);
        }
    }

    pub fn enabled() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("CRAB_MCTS_TIMING").is_some())
    }

    /// Scope guard: accumulates elapsed nanos into `slot` on drop.
    /// Inactive (and costless past the flag check) when timing is off.
    pub struct Lap(Option<(&'static AtomicU64, Instant)>);

    pub fn lap(slot: &'static AtomicU64) -> Lap {
        Lap(enabled().then(|| (slot, Instant::now())))
    }

    impl Drop for Lap {
        fn drop(&mut self) {
            if let Some((slot, t0)) = self.0 {
                slot.fetch_add(t0.elapsed().as_nanos() as u64, Relaxed);
            }
        }
    }

    pub fn count(slot: &'static AtomicU64, n: u64) {
        if enabled() {
            slot.fetch_add(n, Relaxed);
        }
    }

    /// The table, or `None` when the flag is off or nothing ran.
    pub fn report() -> Option<String> {
        if !enabled() {
            return None;
        }
        let rollouts = ROLLOUTS.load(Relaxed);
        if rollouts == 0 {
            return None;
        }
        let rows = [
            ("clone", CLONE_NS.load(Relaxed)),
            ("root action", ROOT_NS.load(Relaxed)),
            ("determinize", DET_NS.load(Relaxed)),
            ("rollout sim", SIM_NS.load(Relaxed)),
            ("leaf eval", LEAF_NS.load(Relaxed)),
        ];
        let total: u64 = rows.iter().map(|&(_, ns)| ns).sum();
        // The two leaf sub-segments overlap "leaf eval" and are excluded
        // from the percentage base.
        let subs = [("  \u{21b3} encode", ENC_NS.load(Relaxed)), ("  \u{21b3} forward", FWD_NS.load(Relaxed))];
        let mut out = format!(
            "mcts timing: {} decisions, {} rollouts, {} sim actions ({:.1} per rollout, {} adopted settled)\n",
            DECISIONS.load(Relaxed),
            rollouts,
            SIM_ACTIONS.load(Relaxed),
            SIM_ACTIONS.load(Relaxed) as f64 / rollouts as f64,
            SIM_SETTLED.load(Relaxed),
        );
        for (name, ns) in rows.iter().copied().chain(subs) {
            out.push_str(&format!(
                "  {name:<12} {:>9.2} ms  {:>5.1} %  ({:.0} µs/rollout)\n",
                ns as f64 / 1e6,
                100.0 * ns as f64 / total.max(1) as f64,
                ns as f64 / 1e3 / rollouts as f64,
            ));
        }
        out.push_str(&format!("  {:<12} {:>9.2} ms\n", "total", total as f64 / 1e6));
        let n = LEAF_N.load(Relaxed).max(1) as f64;
        let mean = LEAF_SUM.load(Relaxed) as f64 / 1e9 / n;
        let sd = (LEAF_SQ.load(Relaxed) as f64 / 1e9 / n - mean * mean).max(0.0).sqrt();
        let k = SPREAD_N.load(Relaxed);
        out.push_str(&format!(
            "  leaf reward mean {mean:.4} sd {sd:.4} over {}; best - worst arm mean {:.4} over {k} decisions\n",
            LEAF_N.load(Relaxed),
            SPREAD_SUM.load(Relaxed) as f64 / 1e9 / k.max(1) as f64,
        ));
        let ends: Vec<u64> = ENDS.iter().map(|e| e.load(Relaxed)).collect();
        out.push_str(&format!(
            "  rollouts ended: game over {} / horizon {} / fuel {} / stale {}",
            ends[0], ends[1], ends[2], ends[3],
        ));
        Some(out)
    }
}

use crate::decision::{AutoDecider, Decider};
use crate::game::{GameAction, GameState, TurnStep};
use crate::recommend::STALE_ROUNDS;

use rand::SeedableRng;
use rand::rngs::StdRng;

use super::bot::{Bot, EvalWeights, HeuristicBot};
use super::policy_pilot::{combat_step_of, CombatStep};

thread_local! {
    /// This thread's pinned search stream: when set, each rollout's
    /// determinisation and each decision's Gumbel noise draw their seed from
    /// it instead of the thread RNG. `None` — every ladder, bench and
    /// training run — is the thread RNG, as always.
    static SEARCH: std::cell::RefCell<Option<StdRng>> = const { std::cell::RefCell::new(None) };
    /// `CRAB_ENSEMBLE_CENSUS` only: this decision's rollouts scored off one
    /// ensemble member, `(arm, reward)` (`net_eval::ensemble_census`).
    static ENSEMBLE_ALT: std::cell::RefCell<Vec<(usize, Option<f64>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `CRAB_MCTS_ROOT` — read once.
fn root_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CRAB_MCTS_ROOT").is_some_and(|v| v != "0"))
}

/// `CRAB_MCTS_ROLLOUT` — read once. Every rollout's end board on stderr
/// (each arm rollout is preceded by its arm), for reading what a line's
/// rollouts actually played (x23, 2026-12-04). Diagnostic only: serial
/// searches give readable output.
fn rollout_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CRAB_MCTS_ROLLOUT").is_some_and(|v| v != "0"))
}

/// One rollout's end board, per seat: life, battlefield, graveyard, hand.
fn rollout_board(g: &GameState) -> String {
    let mut out = format!("T{} {:?}", g.turn_number, g.step);
    for (i, p) in g.players.iter().enumerate() {
        let bf: Vec<&str> = g.battlefield.iter().filter(|c| c.controller == i).map(|c| c.definition.name).collect();
        let gy: Vec<&str> = p.graveyard.iter().map(|c| c.definition.name).collect();
        let hand: Vec<&str> = p.hand.iter().map(|c| c.definition.name).collect();
        out += &format!(" | p{i} {} bf {bf:?} gy {gy:?} hand {hand:?}", p.life);
    }
    out
}

/// `bot_ladder --pin-search` (2026-12-20, PERF "(V12)"): seed each game's
/// search stream from its jitter seed, so a search or net-leaf game replays
/// from `(seed, game index)` the way a scored game always has. Off: the
/// thread RNG, as every gate before it ran.
static PIN_SEARCH_PER_GAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn per-game search pinning on for this process (see
/// [`PIN_SEARCH_PER_GAME`]). Set once, before any game starts.
pub fn set_pin_search_per_game(on: bool) {
    PIN_SEARCH_PER_GAME.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Install (`Some`) or clear (`None`) this thread's search stream for one
/// game when per-game pinning is on; a no-op otherwise. Salted away from the
/// jitter stream the same seed feeds.
pub(crate) fn set_game_search_seed(seed: Option<u64>) {
    if !PIN_SEARCH_PER_GAME.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    SEARCH.with(|s| *s.borrow_mut() = seed.map(|x| StdRng::seed_from_u64(x ^ 0x5EA2_C4ED_6A3E_0001)));
}

/// The next seed off the pinned search stream, when there is one.
pub(super) fn search_draw() -> Option<u64> {
    SEARCH.with(|s| s.borrow_mut().as_mut().map(|r| r.random()))
}

/// The `k`-th common-random-numbers seed of a decision whose base is `base`
/// (a splitmix64 step, so neighbouring k are unrelated streams).
fn crn_seed(base: u64, k: u32) -> u64 {
    let mut z = base.wrapping_add((k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A generator for one draw site: off the pinned search stream when the
/// decision is pinned (so a position always gets the same reply), else
/// seeded from the thread's entropy.
fn draw_rng() -> StdRng {
    match search_draw() {
        Some(seed) => StdRng::seed_from_u64(seed),
        None => StdRng::from_rng(&mut rng()),
    }
}

/// A bot's randomness pinned to one seed on this thread until the guard
/// drops: the scored bot's tie-break jitter and the search's rollouts, its
/// worker threads' included. The live server pins each bot decision this
/// way from the state it is made in (`server::undo::decision_seed`), so the
/// same position always gets the same reply and a take-back can't fish for
/// a better one. Dropping it puts back whatever the thread had before.
pub struct PinnedStreams {
    jitter: Option<StdRng>,
    search: Option<StdRng>,
}

impl PinnedStreams {
    pub fn install(seed: u64) -> Self {
        let jitter = super::bot::swap_jitter(Some(StdRng::seed_from_u64(seed)));
        // A different stream from the same seed: the jitter and the search
        // must not draw the same numbers.
        let search = SEARCH.with(|s| {
            s.replace(Some(StdRng::seed_from_u64(seed ^ 0x5EA2_C4ED_0000_0001)))
        });
        Self { jitter, search }
    }
}

impl Drop for PinnedStreams {
    fn drop(&mut self) {
        super::bot::swap_jitter(self.jitter.take());
        SEARCH.with(|s| *s.borrow_mut() = self.search.take());
    }
}

/// What the scored bot reads its simulated lines with while it plays a
/// rollout ([`MctsConfig::heuristic_rollouts`], [`MctsConfig::verify`]). The
/// rollout's end is the leaf's to score either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolloutReader {
    /// The leaf's own net, all of its members.
    Leaf,
    /// One member of the leaf's ensemble, another each round of the arms.
    Member,
    /// The material evaluation, no net at all.
    Material,
}

/// Tunables for [`MctsBot`]. Every one of these trades search quality for
/// wall clock, and the right setting is a measurement, so none of them are
/// baked in.
#[derive(Debug, Clone, Copy)]
pub struct MctsConfig {
    /// Rollouts per decision, spread across the root's candidates by UCB1.
    pub iterations: u32,
    /// How many turns a rollout plays before the position is scored.
    /// Rollouts are depth-limited rather than run to a result because a
    /// full game is far too expensive to repeat here.
    pub horizon_turns: u32,
    /// At least one lap of the table: the horizon is
    /// `max(horizon_turns, living seats)`, so a pod rollout reaches every
    /// opponent's turn before scoring (three turns stop short of the third
    /// opponent at four seats, of three at six). The rollout's action fuel
    /// grows in proportion. A duel's horizon of 3 is unchanged.
    pub pod_lap_horizon: bool,
    /// UCB1 exploration constant, scaled against the normalised reward.
    pub exploration: f64,
    /// Weights for the leaf evaluation and for the rollout policy.
    pub weights: EvalWeights,
    /// Use the heuristic bot as the rollout policy instead of uniform
    /// random. Better rollouts are better estimates but cost far more per
    /// simulation, which at a fixed time budget buys fewer of them.
    pub heuristic_rollouts: bool,
    /// P-UCT prior strength (round 29). 0 is pure UCB1 — every arm starts
    /// equal and the seeding pass burns one rollout per candidate finding
    /// out what the candidate generator's scores already said. Positive
    /// values steer early visits by a softmax over those scores
    /// (AlphaZero-style `w · p · √parent / (1+n)`); the prior washes out
    /// as visits accumulate, so it biases the budget, not the verdict.
    pub prior_weight: f64,
    /// Softmax temperature for the priors, in `EvalWeights::unit`s of
    /// candidate score: a score gap of this many units is one e-fold of
    /// prior ratio.
    pub prior_temp: f64,
    /// Stop the base budget early once the leader is statistically
    /// decided (its confidence lower bound clears every rival's upper
    /// bound). Spends nothing on forced moves; the saving is the point —
    /// strength should be unchanged.
    pub early_stop: bool,
    /// Budget multiplier for close calls: after the base iterations, keep
    /// searching (up to `iterations · extend_close`) while the top two
    /// means sit within [`Self::close_margin`]. 1.0 disables. This is the
    /// value-of-computation trade: a fixed budget spends the same on a
    /// forced pass as on a razor-thin decision.
    pub extend_close: f64,
    /// How close "close" is, in reward (win-probability) units.
    pub close_margin: f64,
    /// Search combat declarations too (round 31). Off, only main-phase
    /// plays are searched and combat falls through to the heuristic (the
    /// shape of every result through round 29). On, attack and block
    /// declarations are searched over the sim searches' candidate menus
    /// (`attack_candidates_for_mcts` / `block_candidates_for_mcts`), with
    /// rollouts seeing *sampled* opposing combat instead of the greedy
    /// declarations the sims assume.
    pub search_combat: bool,
    /// Gumbel root search (round 37, Danihelka et al. ICLR 2022): Sequential
    /// Halving over Gumbel-perturbed prior logits instead of UCB1, arms
    /// scored by `g + logit + σ(q̂)`. Priors come from the net's policy head
    /// over each candidate's successor when the profile's net has one, else
    /// from the candidate generator's scores.
    ///
    /// Not another UCB knob: round 29 found every selection lever
    /// null-to-negative. Sequential Halving is the allocator built for few
    /// arms and a tiny budget, and its improved policy
    /// `softmax(logits + σ(q̂))` is a distillation target with a guarantee.
    ///
    /// Ignores `exploration`, `prior_weight`, `early_stop` and
    /// `extend_close` — the phase plan is the budget policy.
    pub gumbel: bool,
    /// σ(q̂) = (c_visit + max_arm_visits) · c_scale · q̂, putting rewards on
    /// the logit scale. Defaults are mctx's (`maxvisit_init` 50, value scale
    /// 0.1); rewards here are already calibrated win probabilities.
    pub gumbel_c_visit: f64,
    pub gumbel_c_scale: f64,
    /// The scored bot's final guards ([`super::bot::settle_action`]) on the
    /// menu's moves and the search's pick (ce2a5dab2). On by default; the
    /// ladder's `-ng` turns them off for the A/B.
    pub search_guards: bool,
    /// Worker threads the root search may use. 1 (the default) is the
    /// serial search every `ML_NOTES.md` ladder number was measured on; the
    /// client sets it, the training actors must not (they already run a game
    /// per core and would oversubscribe the box).
    ///
    /// Root parallelisation: the seeding pass runs once, then each worker
    /// runs its own UCB1 continuation from the shared statistics and the
    /// per-arm `(visits, reward)` are summed. The budget is split, not
    /// multiplied; only the allocation changes (each worker reads its own
    /// visit counts), which is a behaviour change gated like any other.
    /// Gated 2026-09-08 (`mcts-dflt-256-par4` vs `mcts-dflt-256`): 51.8 /
    /// 49.3, no evidence of a cost; ±2.3 intervals because extra threads
    /// break the antithetic mirrors (the round-51 lesson). Latency at 256
    /// iterations (release-fast): 61 ms serial, 20.6 ms at 4 workers (3.0x),
    /// 11.7-15.5 ms at 8.
    ///
    /// The close-call extension (`extend_close`) is never split: its stop
    /// condition reads the merged means, so it runs after the workers join.
    pub search_threads: usize,
    /// Worker threads for the menu search's halving rounds (0: use
    /// `search_threads`). A round's rollouts are independent jobs, so
    /// splitting them changes no allocation — the reason `search_threads`
    /// stays capped (root-parallel UCB1 allocates on each worker's own
    /// counts) does not apply. The client sets it wider (2026-12-01).
    pub menu_threads: usize,
    /// [`Self::stop_margin`]'s stop is on when > 0: a search ends early once
    /// its leader's mean beats the runner-up's by this much (reward units)
    /// with at least [`Self::stop_min_visits`] rollouts on each, the plain
    /// search after half its base budget, the menu search at a halving
    /// round's end. Unlike `early_stop`'s confidence bounds (round 42: never
    /// fired at 256) this fires on lopsided decisions. 0 = off.
    pub stop_margin: f64,
    /// Rollouts each of the top two arms needs before `stop_margin` may stop.
    pub stop_min_visits: u32,
    /// Phase 4 of "the net makes every decision" (`ML_NOTES` 2026-10-31):
    /// the decision windows searched over the COMPLETE move list
    /// (`decision_menu`), a bitmask of [`MENU_MAIN`], [`MENU_INSTANT`],
    /// [`MENU_COMBAT`], [`MENU_PROMPT`]. 0 (default) is the client's search,
    /// unchanged. A window in the mask replaces its old handling — the main
    /// window the six-cast menu, the rest the heuristic.
    pub menu_windows: u8,
    /// The net whose policy head ranks a menu window's moves and gives the
    /// search its priors (`policy_pilot`'s candidate states, kind-aware
    /// logits). 0 = uniform priors over the list, cut in list order.
    pub policy_slot: u8,
    /// Most arms a menu window searches: the policy's top moves.
    pub menu_arms: usize,
    /// Skip the search when the policy's favourite holds at least this
    /// share of the softmax over the arms; > 1 (default) never skips.
    pub menu_confident: f64,
    /// Common random numbers in the menu search's halving: rollout `k` of
    /// every arm runs under one seed (the same redeal, library order and
    /// rollout jitter), so arms are compared on paired deals rather than
    /// independent ones (`bot_puzzles --crn-census` measures the variance
    /// this removes). Off by default; ladder suffix `-crn`.
    pub menu_crn: bool,
    /// Play the rollouts with the policy pilot (`policy_pilot::PolicyBot`
    /// on [`Self::policy_slot`], sampling at [`Self::rollout_temp`]) for
    /// both seats, prompts included, instead of the unscored heuristic —
    /// the net makes the moves inside the search too. ~100× a heuristic
    /// rollout's price, so it goes with a small `iterations`.
    pub policy_rollouts: bool,
    pub rollout_temp: f32,
    /// Phase 5's actors: draw a menu window's arms by Gumbel-top-k over the
    /// policy's logits (the noise then reused by the halving, as in Gumbel
    /// AlphaZero) instead of taking its top `menu_arms`, so a move the
    /// policy underrates still gets searched now and then. Off (default)
    /// is phase 4's deterministic top-k.
    pub menu_sample: bool,
    /// The combat window's declaration fix (ML_NOTES "Shortcomings review",
    /// 2026-11-10). Off, a menu search in an attack / block window (a)
    /// carries `PassPriority` as an arm beside the empty declaration, which
    /// prices a heuristic declaration that is not the move made, and (b)
    /// latches "declared" on any pick, so a spell cast before blocks can
    /// never be followed by a block. On, the pass is dropped wherever a
    /// declaration is listed and only a declaration closes the window.
    /// Ladder suffix `-df`; on wherever the menu search plays
    /// ([`MctsConfig::with_combat_fix`]).
    pub menu_declare_fix: bool,
    /// PERF "(V8)": inside a rollout, declarations made `N` or more turns
    /// after the rollout's first turn use the greedy `pick_attacks_w`
    /// instead of the scored attack search (53 % of rollout sim on the
    /// 2026-12-20 SOS census; the greedy pick costs ~1 % of it and differs on
    /// 20-25 % of declarations). Ladder suffix `-ca<N>`; `None` (off) by
    /// default. A search-strength flag: gate before adopting.
    pub rollout_cheap_attacks_from: Option<u32>,
    /// The heuristic's own declaration as the combat window's anchor: it is
    /// always one of the arms (replacing the policy's last pick when the
    /// policy ranks it out), it stays live through every halving round, and
    /// the search's pick replaces it only when its mean reward is more than
    /// this far above the anchor's — at 0.0 a tie goes to the heuristic.
    /// Negative (the default) is off. Ladder suffix `-an<hundredths>`;
    /// 0.05 wherever the menu search plays
    /// ([`MctsConfig::with_small_margin`]; 0.10 before 2026-12-23).
    pub menu_anchor: f64,
    /// Take the anchor from the heuristic on the *material* leaf (the
    /// pilot's weights with the net slot cleared). The net-leaf heuristic
    /// attacks a 4/4 into an untapped deathtoucher (the value net prices the
    /// trade as free), so an anchor that shares the mistake can't guard it.
    /// Ladder suffix `-anm<hundredths>`; on wherever the menu search plays
    /// ([`MctsConfig::with_combat_fix`]).
    pub menu_anchor_material: bool,
    /// Exceptions to a small [`menu_anchor`](Self::menu_anchor), so that it
    /// neither hides a sure win nor repeats November's blunders: a pick that
    /// wins every rollout is taken; when the anchor loses nearly every one,
    /// anything clearly better is; and a pick that attacks into a deathtouch
    /// blocker or chumps at a safe life total still has to clear 0.10
    /// (`play_fixes::overrule_needs_more`). Ladder suffix `-ar`; on with
    /// [`MctsConfig::with_small_margin`].
    pub menu_anchor_rules: bool,
    /// Before the search overrules the rule bot, both moves are played out in
    /// this many shared worlds with the scored bot in every seat, and the
    /// rule bot's stands if it reads better there. In main phases too, where
    /// no margin holds the pick to it. The uniform rollouts misread what a
    /// player would follow up with: of 2,110 recorded decisions the 35 worst
    /// cost 21 points each, 23 of them repeated at 8 times the budget
    /// (ML_NOTES x67). 0 (default) is off; ladder suffix `-vf<N>`.
    pub verify: u32,
    /// Under [`Self::verify`], a combat pick that fell inside the margin is
    /// checked as well, and taken if it reads better (ladder `-vp`).
    pub verify_close: bool,
    /// Under [`Self::verify`], stop once the first 4, 8 or 12 worlds have
    /// settled it ([`settled_early`]). Off by default, ladder `-vq`; with
    /// `-v0` it lost its gate (46.5 %, ML_NOTES x88b).
    pub verify_quick: bool,
    /// The scored rollouts' own reader. Under [`Self::verify`] most of the
    /// time goes on their simulated attacks and blocks (PERF `(-395)`).
    /// [`RolloutReader::Leaf`] (default), ladder `-v1` one member, `-v0` none
    /// (lost its gate with `-vq`, ML_NOTES x88b).
    pub rollout_reader: RolloutReader,
    /// Under [`Self::verify`], the check plays out this many of the search's
    /// best arms beside the rule bot's move, also where the two agree, and
    /// the best of them is taken. 0 (default) is the pick against the rule
    /// bot's move, only where they differ. Ladder suffix `-vt<N>`.
    pub verify_top: u32,
    /// Under [`Self::verify_top`], how much better than the standing pick
    /// another arm has to read. 0.0 is the default; ladder suffix
    /// `-vg<hundredths>`.
    pub verify_margin: f64,
    /// Under [`Self::verify`], the check's playouts run this many turns; a
    /// win past [`Self::horizon_turns`] is discounted no further. 0
    /// (default) is the search's own horizon. Ladder suffix `-vh<N>`.
    pub verify_turns: u32,
    /// Under [`Self::verify`], the check's players read the board by the
    /// material rules, not the value net, which still scores where a playout
    /// stops ([`Self::rollout_material`]). Ladder suffix `-vm`.
    pub verify_material: bool,
    /// Under [`Self::verify`], a second look in this many other worlds, by
    /// players who read the board with the value net, over
    /// [`Self::horizon_turns`]; a move reads the mean of the two looks, each
    /// counted the same. Either kind of player favours the moves it would
    /// carry on from itself (ML_NOTES x86). 0 (default) is off. Ladder
    /// suffix `-vn<N>`.
    pub verify_net: u32,
    /// The hybrid move scoring (ML_NOTES "Six experiments", 2026-11-26): a
    /// root-only net in [`super::net_eval::SLOT_POLICY_B`] scores the whole
    /// list in one forward and only its top `menu_cut` moves (plus the
    /// anchor) get a successor state and a [`Self::policy_slot`] logit. 0
    /// (default) is off: every move gets a successor. Ladder suffix
    /// `-hy<N>`.
    pub menu_cut: usize,
    /// Answer a prompt (a `Kind::Prompt` list of two or more) with the
    /// policy's top move — its prompt-kind logit over the candidate
    /// states, no search — instead of the fallback heuristic. Only where
    /// the prompt window is not searched. Ladder suffix `-pp`.
    pub policy_prompts: bool,
    /// Phase 5's target, sharpened: the search's pick is recorded at least
    /// this many logits above every other arm (the raw-q target's top move
    /// differs from the prior's on 15.9 % of decisions, the search's pick
    /// on 42 % — round 88 C3). 0.0 (default) is the raw-q target.
    pub target_pick_bonus: f64,
    /// A decided rollout's reward moves this far toward 0.5 per turn the
    /// rollout ran, so a win now outranks the same win later (and a later
    /// loss a sooner one). Undecided leaves are untouched. Without it every
    /// arm of a won position reads 1.000 and the prior breaks the tie (the
    /// blunder set's `ping_for_lethal`). 0.0 (default) is off; ladder suffix
    /// `-wd<hundredths>`.
    pub win_discount: f64,
    /// Under [`Self::win_discount`], a decided loss keeps its 0.0 instead
    /// of moving toward 0.5, so dying stays below every undecided leaf. The
    /// discount lifted a loss in one turn to 0.02, over a surviving but
    /// near-lost leaf (0.013), and the search Murdered the wrong creature
    /// on both lord items (2026-12-09). Ladder suffix `-wl`.
    pub win_discount_wins_only: bool,
    /// Under `win_discount_wins_only`, a lost rollout is worth 0.0005 a turn
    /// survived (at most 0.002, under any net leaf), so of two options that
    /// lose every rollout the later loss reads higher (ladder `-ll`).
    pub loss_by_turn: bool,
    /// The anchor's margin shrinks with the rollouts' own spread:
    /// `menu_anchor` at an even position, `menu_anchor * 2 * sqrt(q (1-q))`
    /// elsewhere ([`scaled_margin`]). A pick that wins every rollout, or
    /// beats an anchor that loses every one, needs no margin (ladder `-ms`).
    /// A flat 0.10 can't be cleared where a position is worth 0.05 to 0.20
    /// (2026-12-22 corpus, findings 03.2, 04.1, 04.2, 09.1).
    pub margin_scaled: bool,
    /// An open attack or block window offers declarations only, and the
    /// anchor is one too (ladder `-do`). CR 508.1 / 509.1: nobody has
    /// priority before the declaration, and a spell cast there is still on
    /// the stack when blocks are read (60 of 6,603, finding 06.2).
    pub declare_only: bool,
    /// Two attack arms are kept for "everyone attacks" and the best attack
    /// on a planeswalker, in place of the policy's last ones (ladder `-ra`).
    /// With five or more attackers the eight are mostly nobody or one
    /// creature (finding 09.2).
    pub reserve_attacks: bool,
    /// The uniform rollout bot never aims a harmful spell at its own
    /// creature nor a gift at an opposing one (ladder `-rg`). Holding
    /// removal with no enemy target, every line that plays on ended with
    /// it on its own creature, and the client passed (finding 01.1).
    pub rollout_guards: bool,
    /// The playouts' bot takes its best-ranked castable card, not a random
    /// one ([`super::bot::RF_RANKED_PICK`]; ladder `-rk`).
    pub ranked_rollouts: bool,
    /// The playouts' bot keeps flash creatures and attack-window instants
    /// for the opponent's turn, as the scored bot that plays those turns
    /// does ([`super::bot::RF_TIMING`]; ladder `-rt`). Needs
    /// [`Self::ranked_rollouts`] to hold them on its own turn.
    pub rollout_timing: bool,
    /// The playouts' bot casts a trick after blocks whatever else the card
    /// does (untap, reach, first strike, Empower), as the scored bot does,
    /// and pumps for lethal ([`super::bot::RF_ROLLOUT_TRICKS`]; ladder
    /// `-rx`). Without it an attack or block that counts on such a trick
    /// lost its creature in every playout (`fra_trick_after_the_block`).
    pub rollout_tricks: bool,
    /// Search the reply to an opponent's spell or ability on the stack, and
    /// the last chance at instant speed (their end step, empty stack). The
    /// scored bot's answer stands unless the pick beats it by this margin,
    /// scaled as in combat under [`Self::margin_scaled`]. Negative (the
    /// default) is off; ladder `-rw<hundredths>`. `MENU_INSTANT` searches
    /// every instant window instead, some hundred a game with nothing to do.
    pub reply_margin: f64,
    /// From turn [`LATE_TURN`] on, rollouts run this many turns instead of
    /// [`Self::horizon_turns`]; a win past the usual horizon is discounted no
    /// further. Late in a game the net leaf is at its worst against the
    /// result and a game played out is short (2026-12-23: from turn 20 on,
    /// Brier 0.131 for the search's value, 0.090 for 64 full playouts). 0
    /// (default) is off; ladder `-lh<N>`.
    pub late_horizon: u32,
    /// [`Self::late_horizon`] from any turn on: the check's playouts
    /// ([`Self::verify_turns`]).
    pub late_always: bool,
    /// Under [`Self::heuristic_rollouts`], the playouts' bots play on
    /// material weights; the leaf stays the pilot's. Ladder suffix `-rhm`
    /// (`-rh` with it).
    pub rollout_material: bool,
    /// The hold arm ([`Self::menu_hold_arm`]) takes the pick only when its
    /// mean clears the best cast arm's by this much; otherwise that cast
    /// arm stands. Without it a 0.003 tie from the rollout cut (an untapped
    /// 2/2 read above 2 damage) held a castable {W}{W} 2/2 for the turn
    /// (2026-12-09). 0.0 (default) is off; ladder suffix `-hm<hundredths>`.
    pub hold_margin: f64,
    /// After combat a pass has to beat the best castable creature or other
    /// plain permanent by this much, or that card is cast; the hold arm, the
    /// same line there, isn't searched twice (ladder `-pm<hundredths>`). In
    /// 46 random spots passing over a castable card led by a median 0.02
    /// with nothing else wanting the mana (finding 01.3).
    pub pass_margin: f64,
    /// Passing the second main phase with a land drop left plays the land
    /// the picker names (ladder `-lp`; 226 of 8,746 turns, finding 02.1).
    pub land_on_pass: bool,
    /// The same for a planeswalker nobody activated (ladder `-wp`; Jace sat
    /// idle on 40 of 84 turns with Way of the Paradox out, finding 07.2).
    pub walker_on_pass: bool,
    /// Once the hold arm has taken a main window's pick, it is priced
    /// through every round of this turn's later main windows and a cast
    /// there must clear it by this much (a land drop is still taken, and
    /// so is a cast that wins in every rollout). Each
    /// window was searched afresh: on the blunder set's `real_removal_23`
    /// the hold won the precombat main on 86 rollouts and lost the
    /// postcombat main on 14 or 42 (2026-12-10). 0.0 (default) is off;
    /// ladder suffix `-hk<hundredths>`.
    pub hold_carry: f64,
    /// Read a net leaf from both seats and average `p(seat)` with
    /// `1 − p(opponent)` (two-player only; twice the leaf's cost). The two
    /// readings' errors partly cancel: +0.013 AUC offline (ML_NOTES "Why
    /// the champion reads 0.442"). Ladder suffix `-ts`.
    pub two_seat_leaf: bool,
    /// The menu search plays without Gumbel noise: the halving and the
    /// final pick rank arms by prior plus σ(q̂) alone. The noise is a
    /// training-time exploration device; at play time it breaks near-ties
    /// at random, worst in the main phase, which has no anchor. Ladder
    /// suffix `-nn`.
    pub menu_no_noise: bool,
    /// The menu's move keys tell same-named permanents apart by state —
    /// power / toughness, damage, tapped — where by name alone "Murder the
    /// grown Raider" and "Murder the plain one" are one move and the list
    /// carries whichever the generator made first. Identical twins still
    /// merge. Ladder suffix `-ks`.
    pub menu_state_keys: bool,
    /// A "hold" arm in the own-main window: a priority pass whose rollouts
    /// cast no spell for `seat` for the rest of the turn. The plain pass
    /// arm's rollouts spend the mana a step later, so without it holding up
    /// an answer is never priced (ML_NOTES "The counter item on real
    /// positions"). Its prior is the pass arm's. Ladder suffix `-ho`.
    pub menu_hold_arm: bool,
    /// A wall-clock cap on one search, in ms (0 = none, the default: the
    /// budget alone stops it, and a search replays). Past it every rollout
    /// loop stops after its current rollout; the seeding pass still rolls
    /// each arm once. For a human's table, where the budget's tail is the
    /// wait. Ladder suffix `+dlN`. Not read by the Gumbel search; the menu
    /// search reads it between halving rounds.
    pub deadline_ms: u32,
    /// Uniform rollouts answer pending decisions with the heuristic's
    /// policy table on material weights (`decide_pending_policy`, no net,
    /// `eval_modes: false`) instead of `AutoDecider`'s first option, which
    /// declines every "may", keeps every scry, discards the first cards and
    /// aims an "any target" trigger at its own controller (the caster's seat
    /// is listed first). The 2026-08-30 fix reached only
    /// `heuristic_rollouts`, which no adopted pilot sets (2026-11-23 audit).
    /// Ladder suffix `-rp`.
    pub rollout_prompts: bool,
    /// Rollouts answer the prompt for a cast's further target slot as the
    /// seat itself would at the table ([`extra_slot_answer`]). `AutoDecider`
    /// takes the first legal target, so an arm that names one creature for
    /// "one or two target creatures" was priced with the second counter on
    /// whatever creature came first in play, the opponent's included (with
    /// one creature of our own, always). Ladder suffix `-xs`.
    pub rollout_extra_slots: bool,
    /// The hold arm refuses every cast type in its rollouts (kicked,
    /// flashback, prepared, convoke, ... — `GameAction::is_cast`), not only
    /// `CastSpell`, and opens beside any castable arm. Ladder suffix `-hc`.
    pub hold_all_casts: bool,
    /// The menu search's final pick ranks only the last halving round's
    /// survivors, as Sequential Halving (and `gumbel_search`) defines it.
    /// Before, an arm cut in round 1 on 7-10 rollouts kept its frozen mean
    /// and competed under the final, larger σ scale (a toy simulation picked
    /// an eliminated arm in 4-13 % of decisions). Ladder suffix `-sv`.
    pub menu_survivor_pick: bool,
    /// Each rollout's determinisation also reseeds the engine's random
    /// stream, so rollouts stop drawing the real game's future coin flips,
    /// dice, random discards and at-random modes (and stop sharing them).
    /// Ladder suffix `-rs`.
    pub rollout_reseed: bool,
    /// The menu's move keys carry a named permanent's side (`@me`/`@opp`)
    /// when a same-named permanent has another controller
    /// (`decision_menu::Keying::side`). Ladder suffix `-kx`.
    pub menu_side_keys: bool,
    /// The instant window (`MENU_INSTANT`) is anchored like combat: the
    /// heuristic's move there — a pass included, its usual answer — stands
    /// unless the search's pick beats it by `menu_anchor`. `MENU_INSTANT`
    /// read −1.05 on 2026-10-31, before the anchor existed. Ladder suffix
    /// `-ia`.
    pub menu_instant_anchor: bool,
}

thread_local! {
    /// The running search's deadline on this thread (the caller's, and each
    /// root-parallel worker's copy): see [`MctsConfig::deadline_ms`].
    static DEADLINE: std::cell::Cell<Option<web_time::Instant>> = const { std::cell::Cell::new(None) };
}

fn past_deadline() -> bool {
    DEADLINE.with(|d| d.get().is_some_and(|t| web_time::Instant::now() >= t))
}

/// Sets this thread's deadline for a scope and restores the old one.
struct DeadlineGuard(Option<web_time::Instant>);

impl DeadlineGuard {
    fn install(at: Option<web_time::Instant>) -> DeadlineGuard {
        DeadlineGuard(DEADLINE.with(|d| d.replace(at)))
    }
}

impl Drop for DeadlineGuard {
    fn drop(&mut self) {
        DEADLINE.with(|d| d.set(self.0));
    }
}

/// Where [`MctsConfig::late_horizon`] starts (both players' turns counted;
/// the median FRA sealed game has 20).
const LATE_TURN: u32 = 14;

/// Most picks that are not a declaration a combat window takes before it
/// is narrowed to declarations ([`MctsConfig::menu_declare_fix`]).
const MENU_PREDECLARE_CAP: u8 = 6;

/// [`MctsConfig::menu_windows`]: own main phase, empty stack.
pub const MENU_MAIN: u8 = 1;
/// Every other priority window (combat steps, upkeep, the opponent's turn).
pub const MENU_INSTANT: u8 = 2;
/// Attack and block declarations.
pub const MENU_COMBAT: u8 = 4;
/// Pending prompts.
pub const MENU_PROMPT: u8 = 8;

impl Default for MctsConfig {
    fn default() -> Self {
        Self {
            iterations: 24,
            horizon_turns: 2,
            pod_lap_horizon: false,
            exploration: 1.0,
            weights: EvalWeights::default(),
            heuristic_rollouts: false,
            prior_weight: 0.0,
            prior_temp: 4.0,
            early_stop: false,
            extend_close: 1.0,
            close_margin: 0.03,
            search_combat: false,
            gumbel: false,
            gumbel_c_visit: 50.0,
            gumbel_c_scale: 0.1,
            search_guards: true,
            search_threads: 1,
            menu_threads: 0,
            stop_margin: 0.0,
            stop_min_visits: 8,
            menu_windows: 0,
            policy_slot: 0,
            menu_arms: 8,
            menu_confident: 2.0,
            menu_crn: false,
            policy_rollouts: false,
            rollout_temp: 1.0,
            menu_sample: false,
            menu_declare_fix: false,
            rollout_cheap_attacks_from: None,
            menu_anchor: -1.0,
            menu_anchor_material: false,
            menu_anchor_rules: false,
            verify: 0,
            verify_close: false,
            verify_quick: false,
            rollout_reader: RolloutReader::Leaf,
            verify_top: 0,
            verify_margin: 0.0,
            verify_turns: 0,
            verify_material: false,
            verify_net: 0,
            menu_cut: 0,
            policy_prompts: false,
            target_pick_bonus: 0.0,
            menu_hold_arm: false,
            deadline_ms: 0,
            win_discount: 0.0,
            win_discount_wins_only: false,
            loss_by_turn: false,
            margin_scaled: false,
            declare_only: false,
            reserve_attacks: false,
            rollout_guards: false,
            ranked_rollouts: false,
            rollout_tricks: false,
            rollout_timing: false,
            reply_margin: -1.0,
            late_horizon: 0,
            late_always: false,
            rollout_material: false,
            hold_margin: 0.0,
            pass_margin: 0.0,
            land_on_pass: false,
            walker_on_pass: false,
            hold_carry: 0.0,
            two_seat_leaf: false,
            menu_no_noise: false,
            menu_state_keys: false,
            rollout_prompts: false,
            rollout_extra_slots: false,
            hold_all_casts: false,
            menu_survivor_pick: false,
            rollout_reseed: false,
            menu_side_keys: false,
            menu_instant_anchor: false,
        }
    }
}

impl MctsConfig {
    /// The search at a table of more than two: the rule-based bot of such a
    /// table ([`EvalWeights::commander`]) with each cast played out, and a
    /// position worth its seat's share of the table. ML_NOTES "x79c" has what
    /// it is worth over that bot without it.
    pub fn for_pod(iterations: u32) -> Self {
        let weights = EvalWeights { pod_share_leaf: 30, ..EvalWeights::commander() };
        Self { iterations, horizon_turns: 3, weights, ..Self::default() }
    }

    /// The combat-window fix as the client and the lobby play it
    /// (`mcts-net67-menu-mc-df-anm10`, adopted 2026-11-10): the declaration
    /// fix plus the material-leaf heuristic's declaration as an anchor the
    /// search must beat by 0.10. Blunder set 35 / 35 (was 23.6); ML_NOTES
    /// "The combat window of the menu search" has the ladder cells.
    pub fn with_combat_fix(self) -> Self {
        Self { menu_declare_fix: true, menu_anchor: 0.10, menu_anchor_material: true, ..self }
    }

    /// The 2026-11-12 search fixes on top of [`Self::with_combat_fix`]
    /// (ML_NOTES "Five search flags, gated"): [`Self::win_discount`] 0.02,
    /// [`Self::menu_no_noise`], [`Self::menu_state_keys`] and
    /// [`EvalWeights::hold_removal`]. Each read NO LOSS on SOS sealed;
    /// together the blunder set went 57.0 -> 60 / 60.
    pub fn with_search_fixes(self) -> Self {
        let mut weights = self.weights;
        weights.hold_removal = true;
        Self { win_discount: 0.02, menu_no_noise: true, menu_state_keys: true, weights, ..self }
    }

    /// The hold arm ([`Self::menu_hold_arm`], ladder `-ho`), adopted
    /// 2026-11-20 on top of [`Self::with_search_fixes`] (ML_NOTES "The price
    /// of the honest redeal, and the removal item on real boards"): NO LOSS
    /// on SOS / FRA sealed, cube and Modern; real-board counter items 10 / 10
    /// from 2 and 4. The client's menu pilot and the lobby's duels carry it.
    pub fn with_hold_arm(self) -> Self {
        Self { menu_hold_arm: true, ..self }
    }

    /// Four of the 2026-11-23 audit's search flags (ladder `-hc-sv-rs-kx`),
    /// adopted 2026-11-25 on top of [`Self::with_hold_arm`] (ML_NOTES
    /// "Round 88"): [`Self::hold_all_casts`], [`Self::menu_survivor_pick`],
    /// [`Self::rollout_reseed`], [`Self::menu_side_keys`]. SOS 51.3 / 49.7,
    /// FRA 49.0 / 50.8, blunders 69 / 69. [`Self::rollout_prompts`] (`-rp`)
    /// is left out: it alone loses a real-board counter item.
    pub fn with_audit_fixes(self) -> Self {
        Self { hold_all_casts: true, menu_survivor_pick: true, rollout_reseed: true, menu_side_keys: true, ..self }
    }

    /// The face pump and the evader aim (ladder `-fp-ea`,
    /// [`super::bot::RF_FACE_PUMP`] / [`super::bot::RF_EVADER_AIM`]) as fixed
    /// by the 2026-12-12 review, adopted 2026-12-13 on top of
    /// [`Self::with_audit_fixes`] (ML_NOTES x43: FRA 49.9 / 50.8, SOS 50.3,
    /// mean 50.33: no loss, under the 50.5 propose bar; the user's call).
    pub fn with_review_fixes(self) -> Self {
        let both = super::bot::RF_FACE_PUMP | super::bot::RF_EVADER_AIM;
        Self { weights: EvalWeights { rating_fixes: self.weights.rating_fixes | both, ..self.weights }, ..self }
    }

    /// A rollout fills a cast's leftover target slot as the seat would at
    /// the table (ladder `-xs`, [`Self::rollout_extra_slots`]), adopted
    /// 2026-12-23 on top of [`Self::with_review_fixes`] (ML_NOTES x62: FRA
    /// 49.5 / 49.8 on decks rich in such casts; a correctness fix gated for
    /// no loss, not a gain).
    pub fn with_extra_slots(self) -> Self {
        Self { rollout_extra_slots: true, ..self }
    }

    /// The play fixes of the FRA corpus reading (ladder `-pf`,
    /// [`super::bot::play_fixes`]), adopted 2026-12-23 on top of
    /// [`Self::with_extra_slots`] (ML_NOTES "x63 gate": SOS sealed 54.4;
    /// FRA, with [`Self::with_wins_only_discount`], 54.4 / 52.6; blunders
    /// 93.8 / 98 vs 90.4). The two boost leaks joined on 2026-12-24 ("x67":
    /// no loss, FRA 50.75, SOS 50.0), and the kept landcycler the same day
    /// ("x73b": no loss, FRA 50.4; no SOS card landcycles).
    pub fn with_play_fixes(self) -> Self {
        Self { weights: self.weights.with_play_fixes(super::bot::play_fixes::ADOPTED), ..self }
    }

    /// The sooner-win preference counts wins only, so a lost position is
    /// played on instead of given up a turn early (ladder `-wl`,
    /// [`Self::win_discount_wins_only`]). FRA only: gated there with
    /// [`Self::with_play_fixes`] (ML_NOTES "x63 gate").
    pub fn with_wins_only_discount(self) -> Self {
        Self { win_discount_wins_only: true, ..self }
    }

    /// The search overrules the anchor at 0.05 instead of
    /// [`Self::with_combat_fix`]'s 0.10, with the exceptions
    /// [`Self::menu_anchor_rules`] makes (ladder `-anm5-ar`), adopted
    /// 2026-12-23 on top of [`Self::with_play_fixes`] (ML_NOTES x64: FRA
    /// 52.5 / 51.6, SOS 52.4, blunders 93.4 / 98 with and without).
    pub fn with_small_margin(self) -> Self {
        Self { menu_anchor: 0.05, menu_anchor_rules: true, ..self }
    }

    /// Four fixes more from reading FRA games (ladder `-rw5-rx-cr2-cr3`):
    /// the search picks the reply to an opponent's spell
    /// ([`Self::reply_margin`]), the playouts cast the tricks that do more
    /// than boost ([`Self::rollout_tricks`]), and the rule bot has
    /// [`RF_RULE_FIXES_2`](super::bot::RF_RULE_FIXES_2) and
    /// [`RF_DIG_LAND`](super::bot::RF_DIG_LAND). FRA only, adopted 2026-12-25
    /// on top of [`Self::with_small_margin`] (ML_NOTES x74b: no loss, FRA
    /// 51.11 +- 1.80, about 1.25x the bot's time a window).
    pub fn with_reply_fixes(self) -> Self {
        let rules = super::bot::RF_RULE_FIXES_2 | super::bot::RF_DIG_LAND;
        let weights = EvalWeights { rating_fixes: self.weights.rating_fixes | rules, ..self.weights };
        Self { reply_margin: 0.05, rollout_tricks: true, weights, ..self }
    }

    /// The search doesn't repeat a move that does nothing, and stops at so
    /// many equips, casts and activations a turn (ladder `-nr`,
    /// [`play_fixes::REPEATS`](super::bot::play_fixes::REPEATS)). Adopted
    /// 2027-01-02 for the client's and the lobby's duels, whatever the format:
    /// a bug fix, no match played. After [`Self::with_play_fixes`], which sets
    /// the mask anew.
    pub fn with_repeat_guard(self) -> Self {
        let play_fixes = self.weights.play_fixes | super::bot::play_fixes::REPEATS;
        Self { weights: EvalWeights { play_fixes, ..self.weights }, ..self }
    }

    /// The search checks a move against the rule bot's in sixteen played-out
    /// worlds before it overrules it, close combat picks too (ladder
    /// `-vf16-vp`, [`Self::verify`]), adopted 2026-12-25 for the client's and
    /// the lobby's duels (ML_NOTES x76: 58.0 +- 1.5 over FRA, SOS and Cube).
    pub fn with_overrule_check(self) -> Self {
        Self { verify: 16, verify_close: true, ..self }
    }

    /// [`Self::with_overrule_check`]'s successor in FRA sealed: at every
    /// searched decision the search's four best moves and the rule bot's are
    /// played out in 32 shared worlds for six turns, by players on material
    /// weights, and another move has to beat the standing pick by 0.02
    /// (ladder `-vf32-vt4-vh6-vm-vg2`, [`Self::verify_top`]). Adopted
    /// 2026-12-26 for the client's and the lobby's FRA sealed duels (ML_NOTES
    /// x83: 52.5 +- 1.5 against the narrower check; SOS and Cube not
    /// measured, so they keep that one).
    pub fn with_wide_check(self) -> Self {
        Self {
            verify: 32,
            verify_close: false,
            verify_top: 4,
            verify_turns: 6,
            verify_material: true,
            verify_margin: 0.02,
            ..self
        }
    }

    /// [`Self::with_wide_check`]'s successor: the same check, averaged with a
    /// second look in 16 other worlds by players who read the board with the
    /// value net (ladder `-vn16`, [`Self::verify_net`]). Adopted for the
    /// client's and the lobby's duels: FRA sealed 2026-12-27 (ML_NOTES x86:
    /// 54.7 +- 1.4 against the wide check alone), SOS sealed and Cube
    /// 2026-12-28 (x87: 56.2 +- 1.4 and 53.0 +- 1.2 against
    /// [`Self::with_overrule_check`]).
    pub fn with_two_bot_check(self) -> Self {
        Self { verify_net: 16, ..self.with_wide_check() }
    }

    /// The configuration the check's playouts run under: the scored bot in
    /// every seat ([`Self::verify`], `verify_turns`, `verify_material`).
    pub fn judge(self) -> Self {
        Self {
            heuristic_rollouts: true,
            rollout_material: self.verify_material || self.rollout_material,
            late_horizon: if self.verify_turns > 0 { self.verify_turns } else { self.late_horizon },
            late_always: self.verify_turns > 0,
            ..self
        }
    }

    /// [`Self::judge`] for the second look, [`Self::verify_net`].
    pub fn net_judge(self) -> Self {
        Self { verify_turns: 0, verify_material: false, rollout_material: false, ..self }.judge()
    }

    /// The honest redeal (ladder `+evid`, [`EvalWeights::evidence`]): the
    /// opponent's hidden cards dealt from the deck posterior with the hand
    /// evidence, known cards pinned, never from the real unseen cards.
    /// Adopted 2026-12-13 for the client's and the lobby's duels (ML_NOTES
    /// x43: 48.85 vs the leaking redeal, the price of honesty; the user's
    /// call). A game with no deck universe (constructed) stands the
    /// posterior down (`posterior::universe_for`) and redeals as before.
    pub fn with_evidence_redeal(self) -> Self {
        Self { weights: self.weights.evidence(), ..self }
    }
}

/// The ladder's and the puzzle tool's name for a menu-search pilot:
/// `mcts-net67-menu-<windows>[-suffix..]`, the client's limited pilot (the
/// net leaf on the default, the FRA fixes bundle, 256 rollouts over three
/// turns) with the listed windows — any of m(ain) i(nstant) c(ombat)
/// p(rompt) — searched over the complete move list on the policy priors in
/// the candidate slot. Suffixes: `-conf<pct>` plays the policy's pick
/// unsearched when it holds that share of the arms' softmax; `-np<N>`
/// plays the rollouts with the policy pilot at N iterations; `-it<N>` sets
/// the iterations of heuristic rollouts; `-h<N>` the horizon; `-a<N>` the
/// arms (default 8); `-crn` pairs the arms' deals; `-pb` reads the priors
/// from the policy-B slot and `-vb` the leaf from the value-B slot; `-df`
/// is [`MctsConfig::menu_declare_fix`], `-an<N>` an anchor margin of N
/// hundredths ([`MctsConfig::menu_anchor`]) and `-anm<N>` the same with the
/// anchor read on the material leaf ([`MctsConfig::menu_anchor_material`]);
/// `-wd<N>` is [`MctsConfig::win_discount`] in hundredths, `-ts`
/// [`MctsConfig::two_seat_leaf`], `-nn` [`MctsConfig::menu_no_noise`],
/// `-ks` [`MctsConfig::menu_state_keys`] and `-rh`
/// [`MctsConfig::heuristic_rollouts`] (the scored pilot on the profile's
/// weights plays the rollouts, not the uniform baseline); `-hr` is
/// [`EvalWeights::hold_removal`] on the pilot's weights and `-ho`
/// [`MctsConfig::menu_hold_arm`]; `-cs<N>` sets
/// [`MctsConfig::gumbel_c_scale`] in hundredths; `-wl` is
/// [`MctsConfig::win_discount_wins_only`] and `-hm<N>`
/// [`MctsConfig::hold_margin`] in hundredths; `-hk<N>` sets
/// [`MctsConfig::hold_carry`] in hundredths; `-fp` / `-ea` add
/// [`RF_FACE_PUMP`](super::bot::RF_FACE_PUMP) /
/// [`RF_EVADER_AIM`](super::bot::RF_EVADER_AIM) to the pilot's weights; `-lf` adds
/// [`RF_LAND_FIX`](super::bot::RF_LAND_FIX); `-ca<N>` is
/// [`MctsConfig::rollout_cheap_attacks_from`]; `-xs` is
/// [`MctsConfig::rollout_extra_slots`]; `-ll` / `-ms` / `-do` / `-ra` / `-rg`
/// are [`MctsConfig::loss_by_turn`], `margin_scaled`, `declare_only`,
/// `reserve_attacks` and `rollout_guards`, and `-cf` adds
/// [`RF_LIST_FIXES`](super::bot::RF_LIST_FIXES), `-cr`
/// [`RF_RULE_FIXES`](super::bot::RF_RULE_FIXES), `-cf2`
/// [`RF_WIDE_LISTS`](super::bot::RF_WIDE_LISTS), `-cr2`
/// [`RF_RULE_FIXES_2`](super::bot::RF_RULE_FIXES_2); `-pm<N>`, `-lp` and `-wp`
/// are [`MctsConfig::pass_margin`] in hundredths, `land_on_pass` and
/// `walker_on_pass`; `-rk`, `-rt`, `-rw<N>` and `-lh<N>` are
/// [`MctsConfig::ranked_rollouts`], `rollout_timing`, `reply_margin` in
/// hundredths and `late_horizon`, `-rx` is `rollout_tricks`, `-cf3` adds
/// [`RF_NAMED_ONLY`](super::bot::RF_NAMED_ONLY) and `-cr3`
/// [`RF_DIG_LAND`](super::bot::RF_DIG_LAND); `-pf` puts the play fixes of
/// 2026-12-23 on the pilot's weights and `-pf<mask>` some of them
/// ([`play_fixes`](super::bot::play_fixes)), `-nr` adds the repeat guard to
/// them ([`MctsConfig::with_repeat_guard`]); `-ar` is
/// [`MctsConfig::menu_anchor_rules`], `-vf<N>` [`MctsConfig::verify`] and
/// `-vp` `verify_close`, `-vq` `verify_quick`; `-v1` / `-v0` are
/// [`MctsConfig::rollout_reader`]; `-vt<N>`, `-vh<N>` and `-vm` are
/// [`MctsConfig::verify_top`], `verify_turns` and `verify_material`,
/// `-vg<N>` `verify_margin` in hundredths, `-vn<N>` `verify_net`,
/// `-rhm` `-rh` with [`MctsConfig::rollout_material`].
pub fn menu_profile(name: &str) -> Option<MctsConfig> {
    let rest = name.strip_prefix("mcts-net67-menu-")?;
    let mut parts = rest.split('-');
    let w = parts.next()?;
    let (mut conf, mut pol, mut horizon, mut iters) = (2.0, None, 3u32, 256u32);
    let mut policy_slot = super::net_eval::SLOT_CANDIDATE;
    let mut cut = 0usize;
    let mut policy_prompts = false;
    let mut weights = EvalWeights::net_on_default().with_fra_fixes();
    let mut arms = MctsConfig::default().menu_arms;
    let (mut crn, mut declare_fix, mut anchor, mut anchor_material) = (false, false, -1.0f64, false);
    let (mut win_discount, mut two_seat, mut no_noise, mut state_keys) = (0.0f64, false, false, false);
    let (mut wins_only, mut hold_margin, mut hold_carry) = (false, 0.0f64, 0.0f64);
    let (mut pass_margin, mut land_on_pass, mut walker_on_pass) = (0.0f64, false, false);
    let (mut ranked_rollouts, mut rollout_timing, mut reply_margin, mut late_horizon) = (false, false, -1.0f64, 0u32);
    let mut rollout_tricks = false;
    // 2026-12-23, the corpus fixes (`docs/AI_IMPROVEMENTS.md`).
    let (mut loss_by_turn, mut margin_scaled, mut declare_only, mut reserve_attacks, mut rollout_guards) =
        (false, false, false, false, false);
    let (mut heuristic_rollouts, mut hold_arm) = (false, false);
    let (mut rollout_prompts, mut hold_all_casts, mut survivor_pick, mut reseed) = (false, false, false, false);
    let (mut side_keys, mut instant_anchor, mut extra_slots) = (false, false, false);
    // 2026-12-01 speed knobs: `smNN` stop margin (hundredths), `mtN` menu
    // threads.
    let (mut stop_margin, mut menu_threads) = (0.0f64, 0usize);
    // 2026-12-04 x23: `csNN` the Gumbel σ scale in hundredths
    // ([`MctsConfig::gumbel_c_scale`], default 10).
    let mut c_scale = MctsConfig::default().gumbel_c_scale;
    // 2026-12-08: `ng` drops the search's final guards (the A/B's control).
    let mut search_guards = true;
    // 2026-12-20 PERF (V8): `ca<N>` cheap rollout attacks from depth N.
    let mut cheap_attacks_from = None;
    // 2026-12-23: `ar` the exceptions to a small anchor margin.
    let mut anchor_rules = false;
    let (mut verify, mut verify_close, mut verify_quick, mut rollout_reader) = (0u32, false, false, RolloutReader::Leaf);
    // 2026-12-26 x83: a wider, longer or cheaper check, and `-rh`'s cheap twin.
    let (mut verify_top, mut verify_turns, mut verify_material, mut rollout_material) = (0u32, 0u32, false, false);
    let mut verify_margin = 0.0f64;
    let mut verify_net = 0u32;
    let mut repeat_guard = false;
    for p in parts {
        if p == "crn" {
            crn = true;
        } else if p == "nr" {
            repeat_guard = true;
        } else if p == "ng" {
            search_guards = false;
        } else if p == "nd" {
            weights.rating_fixes |= super::bot::RF_NO_DECKING;
        } else if p == "lf" {
            weights.rating_fixes |= super::bot::RF_LAND_FIX;
        } else if p == "fp" {
            weights.rating_fixes |= super::bot::RF_FACE_PUMP;
        } else if p == "ea" {
            weights.rating_fixes |= super::bot::RF_EVADER_AIM;
        } else if let Some(n) = p.strip_prefix("hk")
            && let Ok(n) = n.parse::<u32>()
        {
            hold_carry = n as f64 / 100.0;
        } else if p == "rp" {
            rollout_prompts = true;
        } else if p == "xs" {
            extra_slots = true;
        } else if p == "ar" {
            anchor_rules = true;
        } else if p == "vp" {
            verify_close = true;
        } else if p == "vq" {
            verify_quick = true;
        } else if p == "v1" {
            rollout_reader = RolloutReader::Member;
        } else if p == "v0" {
            rollout_reader = RolloutReader::Material;
        } else if let Some(n) = p.strip_prefix("vf")
            && let Ok(n) = n.parse::<u32>()
        {
            verify = n;
        } else if p == "vm" {
            verify_material = true;
        } else if let Some(n) = p.strip_prefix("vt")
            && let Ok(n) = n.parse::<u32>()
        {
            verify_top = n;
        } else if let Some(n) = p.strip_prefix("vn")
            && let Ok(n) = n.parse::<u32>()
        {
            verify_net = n;
        } else if let Some(n) = p.strip_prefix("vg")
            && let Ok(n) = n.parse::<u32>()
        {
            verify_margin = n as f64 / 100.0;
        } else if let Some(n) = p.strip_prefix("vh")
            && let Ok(n) = n.parse::<u32>()
        {
            verify_turns = n;
        } else if let Some(n) = p.strip_prefix("pf")
            && let Some(mask) = if n.is_empty() { Some(super::bot::play_fixes::ADOPTED) } else { n.parse::<u32>().ok() }
        {
            weights = weights.with_play_fixes(mask);
        } else if p == "hc" {
            hold_all_casts = true;
        } else if p == "sv" {
            survivor_pick = true;
        } else if p == "rs" {
            reseed = true;
        } else if p == "kx" {
            side_keys = true;
        } else if p == "ia" {
            instant_anchor = true;
        } else if p == "ho" {
            hold_arm = true;
        } else if p == "rh" {
            heuristic_rollouts = true;
        } else if p == "rhm" {
            heuristic_rollouts = true;
            rollout_material = true;
        } else if p == "hr" {
            weights.hold_removal = true;
        } else if p == "ts" {
            two_seat = true;
        } else if p == "nn" {
            no_noise = true;
        } else if p == "ks" {
            state_keys = true;
        } else if let Some(n) = p.strip_prefix("wd")
            && let Ok(n) = n.parse::<u32>()
        {
            win_discount = n as f64 / 100.0;
        } else if p == "wl" {
            wins_only = true;
        } else if p == "ll" {
            loss_by_turn = true;
        } else if p == "ms" {
            margin_scaled = true;
        } else if p == "do" {
            declare_only = true;
        } else if p == "ra" {
            reserve_attacks = true;
        } else if p == "rg" {
            rollout_guards = true;
        } else if p == "rk" {
            ranked_rollouts = true;
        } else if p == "rt" {
            rollout_timing = true;
        } else if p == "rx" {
            rollout_tricks = true;
        } else if let Some(n) = p.strip_prefix("rw")
            && let Ok(n) = n.parse::<u32>()
        {
            reply_margin = n as f64 / 100.0;
        } else if let Some(n) = p.strip_prefix("lh")
            && let Ok(n) = n.parse::<u32>()
        {
            late_horizon = n;
        } else if p == "cr" {
            weights.rating_fixes |= super::bot::RF_RULE_FIXES;
        } else if p == "cf" {
            weights.rating_fixes |= super::bot::RF_LIST_FIXES;
        } else if p == "cr2" {
            weights.rating_fixes |= super::bot::RF_RULE_FIXES_2;
        } else if p == "cf2" {
            weights.rating_fixes |= super::bot::RF_WIDE_LISTS;
        } else if p == "cf3" {
            weights.rating_fixes |= super::bot::RF_NAMED_ONLY;
        } else if p == "cr3" {
            weights.rating_fixes |= super::bot::RF_DIG_LAND;
        } else if p == "lp" {
            land_on_pass = true;
        } else if p == "wp" {
            walker_on_pass = true;
        } else if let Some(n) = p.strip_prefix("pm")
            && let Ok(n) = n.parse::<u32>()
        {
            pass_margin = n as f64 / 100.0;
        } else if let Some(n) = p.strip_prefix("hm")
            && let Ok(n) = n.parse::<u32>()
        {
            hold_margin = n as f64 / 100.0;
        } else if p == "df" {
            declare_fix = true;
        } else if let Some(n) = p.strip_prefix("anm")
            && let Ok(n) = n.parse::<u32>()
        {
            anchor = n as f64 / 100.0;
            anchor_material = true;
        } else if let Some(n) = p.strip_prefix("an")
            && let Ok(n) = n.parse::<u32>()
        {
            anchor = n as f64 / 100.0;
        } else if let Some(n) = p.strip_prefix('a')
            && let Ok(n) = n.parse::<usize>()
        {
            arms = n;
        } else if p == "pb" {
            policy_slot = super::net_eval::SLOT_POLICY_B;
        } else if p == "pp" {
            policy_prompts = true;
        } else if let Some(n) = p.strip_prefix("hy") {
            cut = n.parse().ok()?;
        } else if p == "vb" {
            weights.net_slot = super::net_eval::SLOT_VALUE_B;
        } else if let Some(c) = p.strip_prefix("conf") {
            conf = c.parse::<f64>().ok()? / 100.0;
        } else if let Some(n) = p.strip_prefix("np") {
            pol = Some(n.parse::<u32>().ok()?);
        } else if let Some(n) = p.strip_prefix("it") {
            iters = n.parse().ok()?;
        } else if let Some(n) = p.strip_prefix("sm") {
            stop_margin = n.parse::<f64>().ok()? / 100.0;
        } else if let Some(n) = p.strip_prefix("mt") {
            menu_threads = n.parse().ok()?;
        } else if let Some(n) = p.strip_prefix("cs")
            && let Ok(n) = n.parse::<u32>()
        {
            c_scale = n as f64 / 100.0;
        } else if let Some(n) = p.strip_prefix("ca")
            && let Ok(n) = n.parse::<u32>()
        {
            cheap_attacks_from = Some(n);
        } else {
            horizon = p.strip_prefix('h')?.parse().ok()?;
        }
    }
    let mut mask = 0u8;
    for ch in w.chars() {
        mask |= match ch {
            'm' => MENU_MAIN,
            'i' => MENU_INSTANT,
            'c' => MENU_COMBAT,
            'p' => MENU_PROMPT,
            _ => return None,
        };
    }
    if repeat_guard {
        weights.play_fixes |= super::bot::play_fixes::REPEATS;
    }
    Some(MctsConfig {
        iterations: pol.unwrap_or(iters),
        horizon_turns: horizon,
        weights,
        menu_windows: mask,
        policy_slot,
        menu_arms: arms,
        menu_confident: conf,
        menu_crn: crn,
        policy_rollouts: pol.is_some(),
        heuristic_rollouts,
        menu_declare_fix: declare_fix,
        rollout_cheap_attacks_from: cheap_attacks_from,
        menu_anchor: anchor,
        menu_anchor_material: anchor_material,
        menu_anchor_rules: anchor_rules,
        verify,
        verify_close,
        verify_quick,
        rollout_reader,
        verify_top,
        verify_margin,
        verify_turns,
        verify_material,
        verify_net,
        menu_cut: cut,
        policy_prompts,
        win_discount,
        win_discount_wins_only: wins_only,
        loss_by_turn,
        margin_scaled,
        declare_only,
        reserve_attacks,
        rollout_guards,
        ranked_rollouts,
        rollout_tricks,
        rollout_timing,
        reply_margin,
        late_horizon,
        rollout_material,
        hold_margin,
        pass_margin,
        land_on_pass,
        walker_on_pass,
        hold_carry,
        two_seat_leaf: two_seat,
        menu_no_noise: no_noise,
        menu_state_keys: state_keys,
        menu_hold_arm: hold_arm,
        rollout_prompts,
        rollout_extra_slots: extra_slots,
        hold_all_casts,
        menu_survivor_pick: survivor_pick,
        rollout_reseed: reseed,
        menu_side_keys: side_keys,
        menu_instant_anchor: instant_anchor,
        stop_margin,
        menu_threads,
        gumbel_c_scale: c_scale,
        search_guards,
        ..MctsConfig::default()
    })
}

/// `play_fixes::MENU_SLOTS`: moves the policy ranked out that the search
/// looks at anyway, in the places of its last picks: the attack with
/// everybody (three attackers or more), its favourite attack on a
/// planeswalker, and, when no arm survives the attack and some block does,
/// its favourite of those. `kept` (the anchor) is never the one displaced.
fn hold_menu_slots(
    state: &GameState,
    seat: usize,
    moves: &[&GameAction],
    rank: &dyn Fn(usize) -> f64,
    kept: Option<usize>,
    order: &mut [usize],
) {
    use crate::game::AttackTarget;
    let best = |test: &dyn Fn(usize) -> bool| {
        (0..moves.len()).filter(|&i| test(i)).max_by(|&a, &b| rank(a).partial_cmp(&rank(b)).unwrap_or(std::cmp::Ordering::Equal))
    };
    let sent = |i: usize| if let GameAction::DeclareAttackers(v) = moves[i] { v.as_slice() } else { &[] };
    let mut want: Vec<usize> = kept.into_iter().collect();
    let most = (0..moves.len()).map(|i| sent(i).len()).max().unwrap_or(0);
    if most >= 3 {
        want.extend(best(&|i| sent(i).len() == most && sent(i).iter().all(|a| matches!(a.target, AttackTarget::Player(_)))));
    }
    want.extend(best(&|i| sent(i).iter().any(|a| matches!(a.target, AttackTarget::Planeswalker(_)))));
    let lives = |i: usize| match moves[i] {
        GameAction::DeclareBlockers(v) => super::bot::play_fixes::block_survives(state, seat, v),
        _ => false,
    };
    if moves.iter().any(|a| matches!(a, GameAction::DeclareBlockers(_)))
        && !super::bot::play_fixes::block_survives(state, seat, &[])
        && !order.iter().any(|&i| lives(i))
    {
        want.extend(best(&lives));
    }
    for i in want.clone() {
        if !order.contains(&i)
            && let Some(slot) = order.iter_mut().rev().find(|o| !want.contains(o))
        {
            *slot = i;
        }
    }
}

/// The answer to a pending "choose another target" of a cast or loyalty
/// activation, `None` when `g` asks something else: the caster's own policy
/// as at the real table (each kind of pick, and declining, judged by its
/// outcome), on material weights so a prompt inside a rollout never reaches
/// the net. The policy without the outcome read aims the slot at the
/// opponent's best creature, whatever the spell does
/// ([`MctsConfig::rollout_extra_slots`]).
fn extra_slot_answer(g: &GameState, w: &EvalWeights) -> Option<crate::decision::DecisionAnswer> {
    use crate::game::types::ResumeContext;
    let pending = g.pending_decision.as_ref()?;
    if !matches!(
        pending.resume,
        ResumeContext::CastExtraTargetPick { .. } | ResumeContext::LoyaltyExtraTargetPick { .. }
    ) {
        return None;
    }
    let w = EvalWeights { net_slot: 0, target_eval: true, ..*w };
    Some(super::bot::decide_pending_policy(g, pending.acting_player(), &w, &pending.decision, true))
}

/// `seat` still owes this step's attack or block declaration (the
/// condition `decision_menu::menu` opens a combat window on).
/// A rollout pilot that casts no spell while the turn number is `turn` —
/// the hold arm's seat ([`MctsConfig::menu_hold_arm`]).
struct HoldCasts {
    inner: Box<dyn Bot>,
    turn: u32,
    /// Refuse every cast type, not only `CastSpell` (`hold_all_casts`).
    all: bool,
}

impl Bot for HoldCasts {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        let a = self.inner.next_action(state, seat)?;
        // A refused cast is a pass, not silence: the rollout counts a round
        // nobody acts in as stale and stops early.
        let cast = if self.all { a.is_cast() } else { matches!(a, GameAction::CastSpell { .. }) };
        if state.turn_number == self.turn && cast {
            return Some(GameAction::PassPriority);
        }
        Some(a)
    }
}

fn declaration_due(g: &GameState, seat: usize) -> bool {
    match g.step {
        TurnStep::DeclareAttackers => g.attack_declarer() == seat && g.attacking().is_empty(),
        TurnStep::DeclareBlockers => g.block_declaration_due(seat),
        _ => false,
    }
}

/// An instant-speed window worth a search ([`MctsConfig::reply_margin`]): an
/// opponent's spell or ability is the next to resolve, or it is their end
/// step with nothing on the stack.
fn reply_due(g: &GameState, seat: usize) -> bool {
    match g.stack.last() {
        Some(crate::game::StackItem::Spell { caster: by, .. } | crate::game::StackItem::Trigger { controller: by, .. }) => {
            !g.same_team(*by, seat)
        }
        None => g.step == TurnStep::End && !g.on_active_team(seat),
    }
}

/// An attack or block declaration.
pub(super) fn is_declaration(a: &GameAction) -> bool {
    matches!(a, GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_))
}

/// [`MctsConfig::reserve_attacks`]: put the best-ranked attack with the most
/// attackers and the best-ranked one with somebody at a planeswalker into
/// `order` (indices into `moves`, each with its prior logit), each in place
/// of the last arm that is not `keep`, the empty attack or the other. A move
/// already there keeps its place.
fn reserve_attack_arms(order: &mut [usize], moves: &[(&GameAction, f64)], keep: Option<usize>) {
    use crate::game::AttackTarget;
    let attack = |i: usize| match moves[i].0 {
        GameAction::DeclareAttackers(v) => Some(v),
        _ => None,
    };
    let most = (0..moves.len()).filter_map(|i| attack(i).map(Vec::len)).max().unwrap_or(0);
    if most < 2 {
        return;
    }
    let best = |fits: &dyn Fn(&[crate::game::Attack]) -> bool| {
        (0..moves.len()).filter(|&i| attack(i).is_some_and(|v| fits(v))).max_by(|&a, &b| moves[a].1.total_cmp(&moves[b].1))
    };
    let reserved =
        [best(&|v| v.len() == most), best(&|v| v.iter().any(|a| matches!(a.target, AttackTarget::Planeswalker(_))))];
    for i in reserved.into_iter().flatten() {
        if order.contains(&i) {
            continue;
        }
        let free = |j: usize| keep != Some(j) && !reserved.contains(&Some(j)) && attack(j).is_none_or(|v| !v.is_empty());
        if let Some(slot) = order.iter_mut().rev().find(|j| free(**j)) {
            *slot = i;
        }
    }
}

/// [`MctsConfig::pass_margin`]: the `plain` arm that takes the pick from the
/// passing arm `pass`: the best by mean reward, if it is within `margin` of
/// the pass and had at least half its rollouts (an arm the halving cut early
/// has a mean over a handful). `pass` itself when there is none.
fn over_the_pass(pass: usize, visits: &[u32], total: &[f64], plain: impl Fn(usize) -> bool, margin: f64) -> usize {
    let q = |i: usize| total[i] / f64::from(visits[i]);
    (0..visits.len())
        .filter(|&i| i != pass && visits[i] > 0 && 2 * visits[i] >= visits[pass] && plain(i))
        .max_by(|&a, &b| q(a).total_cmp(&q(b)))
        .filter(|&i| q(pass) - q(i) <= margin)
        .unwrap_or(pass)
}

/// [`MctsConfig::margin_scaled`]: `margin` cut by the spread of a win rate
/// midway between `a` and `b`, whole at 0.5 and nothing at 0 and 1.
fn scaled_margin(margin: f64, a: f64, b: f64) -> f64 {
    let q = ((a + b) / 2.0).clamp(0.0, 1.0);
    margin * 2.0 * (q * (1.0 - q)).sqrt()
}

/// What a lost rollout is worth at most under [`MctsConfig::loss_by_turn`].
const LOSS_BY_TURN_CAP: f64 = 0.002;

/// Sequential Halving's phase plan: `(surviving arms, rollouts per arm)`
/// per phase, spending at most `budget` rollouts in total.
///
/// Arm counts halve each phase down to a final pair; each phase gets the
/// remaining budget split evenly over the remaining phases, so narrower
/// phases visit each survivor more. A budget too thin to visit every
/// survivor once truncates rather than overspends: a budget-matched gate is
/// only a gate if both sides spend what they say.
fn sequential_halving_plan(arms: usize, budget: u32) -> Vec<(usize, u32)> {
    if arms < 2 || budget == 0 {
        return Vec::new();
    }
    let phases = usize::BITS - (arms - 1).leading_zeros(); // ceil(log2(arms))
    let mut plan = Vec::with_capacity(phases as usize);
    let mut remaining = budget;
    let mut m = arms;
    for p in 0..phases {
        if remaining == 0 {
            break;
        }
        let phases_left = phases - p;
        let mut visits = (remaining / (phases_left * m as u32)).max(1);
        if visits * m as u32 > remaining {
            visits = remaining / m as u32;
            if visits == 0 {
                break;
            }
        }
        plan.push((m, visits));
        remaining -= visits * m as u32;
        m = m.div_ceil(2);
        if m < 2 {
            m = 2;
        }
    }
    // Whatever integer division left over goes to the final pair — the
    // decision the whole search exists to sharpen.
    if remaining >= 2
        && let Some((m, v)) = plan.last_mut()
    {
        *v += remaining / *m as u32;
    }
    plan
}

/// The Gumbel search's value transform: σ(q̂) = (c_visit + max_visits) ·
/// c_scale · q̂ puts an observed mean reward on the same scale as the
/// prior logits, growing with visit depth so better-estimated rewards
/// override the prior more.
///
/// `q` must be the *normalized* reward — see [`completed_sigma`]. Round 37's
/// first gate fed raw win probabilities in; their ~0.05 spread left σ gaps
/// far below the Gumbel noise and every cell lost by ~15-20 points.
fn sigma_q(q: f64, max_visits: u32, c_visit: f64, c_scale: f64) -> f64 {
    (c_visit + max_visits as f64) * c_scale * q
}

/// Per-arm σ terms for one decision: observed mean rewards min-max
/// normalized to [0, 1] across the visited arms (mctx's `rescale_values`),
/// then scaled by [`sigma_q`]. Unvisited arms get 0 and compete on their
/// perturbed prior alone. The normalization is what makes the transform
/// work: two lines differ by a few points of win probability, and σ must
/// spread that gap over the ~5-7 logit range the procedure assumes.
fn completed_sigma(
    visits: &[u32],
    totals: &[f64],
    c_visit: f64,
    c_scale: f64,
) -> Vec<f64> {
    let n = visits.len();
    let mut out = vec![0.0f64; n];
    let max_v = visits.iter().copied().filter(|&v| v != u32::MAX).max().unwrap_or(0);
    if max_v == 0 {
        return out;
    }
    let q = |i: usize| totals[i] / visits[i] as f64;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (i, &v) in visits.iter().enumerate() {
        if v != u32::MAX && v > 0 {
            lo = lo.min(q(i));
            hi = hi.max(q(i));
        }
    }
    let spread = (hi - lo).max(1e-8);
    for i in 0..n {
        if visits[i] != u32::MAX && visits[i] > 0 {
            out[i] = sigma_q((q(i) - lo) / spread, max_v, c_visit, c_scale);
        }
    }
    out
}

/// The `k` arms the search thinks best, its pick `best` first, then by
/// rollouts (the halving gives the better arms more) and mean. `rule`, the
/// rule bot's move, is checked anyway and takes none of the places.
fn top_arms(visits: &[u32], total: &[f64], best: usize, rule: Option<usize>, k: usize) -> Vec<usize> {
    let mean = |i: usize| total[i] / f64::from(visits[i]);
    let mut of: Vec<usize> = (0..visits.len()).filter(|&i| visits[i] > 0 && i != best && Some(i) != rule).collect();
    of.sort_by(|&a, &b| visits[b].cmp(&visits[a]).then(mean(b).total_cmp(&mean(a))));
    of.insert(0, best);
    of.truncate(k);
    of
}

/// A searched decision as `corpus_regret --table` reads it: the arms with
/// their rollouts and means, the hold arm and the rule bot's move among them,
/// and the pick by the halving, after the margin (`unchecked`) and after the
/// check.
#[derive(Clone, Debug)]
pub struct SearchedSpot {
    pub arms: Vec<GameAction>,
    pub hold: Option<usize>,
    pub rule: Option<usize>,
    pub visits: Vec<u32>,
    pub means: Vec<f64>,
    pub search: usize,
    pub unchecked: usize,
    pub pick: usize,
}

/// The last searched decision on this thread, kept while one is watched for.
pub mod watch {
    use super::SearchedSpot;
    use std::cell::RefCell;

    thread_local! {
        static SPOT: RefCell<Option<Option<SearchedSpot>>> = const { RefCell::new(None) };
    }

    /// The decision `f` searched, if it searched one.
    pub fn during<T>(f: impl FnOnce() -> T) -> (T, Option<SearchedSpot>) {
        let before = SPOT.replace(Some(None));
        let out = f();
        (out, SPOT.replace(before).flatten())
    }

    pub(super) fn saw(spot: impl FnOnce() -> SearchedSpot) {
        SPOT.with_borrow_mut(|s| {
            if let Some(s) = s {
                *s = Some(spot());
            }
        });
    }
}

/// `worlds` playouts of each of `moves` in shared worlds under `cfg`, by
/// move; NaN where the engine refused one. `hold` casts nothing more this
/// turn. `corpus_regret --table`'s look at one check or another.
pub fn move_playouts(
    cfg: MctsConfig,
    state: &GameState,
    seat: usize,
    moves: &[GameAction],
    hold: Option<usize>,
    worlds: u32,
    seed: u64,
) -> Vec<Vec<f64>> {
    let jobs: Vec<usize> = (0..worlds).flat_map(|_| 0..moves.len()).collect();
    let seeds: Vec<u64> = (0..worlds).flat_map(|w| std::iter::repeat_n(crn_seed(seed, w), moves.len())).collect();
    let mut out = vec![Vec::with_capacity(worlds as usize); moves.len()];
    for (i, r) in MctsBot::new(cfg).arm_rollouts_seeded(state, seat, moves, hold, &jobs, Some(&seeds), None) {
        out[i].push(r.unwrap_or(f64::NAN));
    }
    out
}

/// What [`MctsBot::prior_search`] spent and found, per arm: the pick, the
/// rollouts and their summed reward, and the arms the engine refused.
struct PriorStats {
    best: usize,
    visits: Vec<u32>,
    total: Vec<f64>,
    dead: Vec<bool>,
    /// The arms' Gumbel draw the halving and the final pick added to the
    /// prior logits (read by the `CRAB_MCTS_ROOT` trace only).
    noise: Vec<f64>,
}

/// Phase 5's policy target for a searched menu decision: the Gumbel
/// improved policy, `logit + σ(q̂)`, over the arms' candidate states,
/// recorded as logits with the decision's kind. Unlike the search's own
/// selection, q̂ is the raw mean reward: min-max scaling over eight arms of
/// tens of rollouts stretches a noise-sized gap to the full σ range and
/// would make every target one-hot. An unvisited arm takes the visited
/// arms' mean; a refused arm is dropped.
#[allow(clippy::too_many_arguments)]
fn record_search_target(
    state: &GameState,
    seat: usize,
    kind: u8,
    arms: &[GameAction],
    states: Vec<GameState>,
    logits: &[f64],
    st: &PriorStats,
    cfg: &MctsConfig,
) {
    let (n, sum): (u32, f64) = (st.visits.iter().sum(), st.total.iter().sum());
    if n == 0 {
        return;
    }
    let mean = sum / n as f64;
    let max_v = st.visits.iter().copied().max().unwrap_or(0);
    let mut target: Vec<f32> = (0..logits.len())
        .map(|i| {
            let q = if st.visits[i] > 0 { st.total[i] / st.visits[i] as f64 } else { mean };
            (logits[i] + sigma_q(q, max_v, cfg.gumbel_c_visit, cfg.gumbel_c_scale)) as f32
        })
        .collect();
    sharpen_target(&mut target, st.best, cfg.target_pick_bonus);
    let successors: Vec<Option<GameState>> =
        states.into_iter().enumerate().map(|(i, g)| (!st.dead[i]).then_some(g)).collect();
    // The action head's input, off the same determinized copy the arms'
    // states were settled from.
    let base = super::policy_pilot::decision_base(state, seat);
    let (root, refs) = super::policy_pilot::action_inputs(&base, seat, arms);
    super::decision_capture::maybe_successors(
        state,
        seat,
        successors,
        st.best,
        super::decision_capture::Provenance {
            values: Some(&target),
            values_are_logits: true,
            visits: Some(&st.visits),
            kind,
            root: Some(&root),
            refs: Some(&refs),
            ..Default::default()
        },
    );
}

/// Most prompts a turn the policy answers under
/// [`MctsConfig::policy_prompts`] before the fallback takes over.
const POLICY_PROMPT_CAP: u32 = 40;

/// [`MctsConfig::target_pick_bonus`]: lift `target[pick]` to at least
/// `bonus` above every other entry. A no-op at `bonus <= 0`.
fn sharpen_target(target: &mut [f32], pick: usize, bonus: f64) {
    if bonus <= 0.0 || pick >= target.len() {
        return;
    }
    let rest = target.iter().enumerate().filter(|(i, _)| *i != pick).map(|(_, &t)| t).fold(f32::NEG_INFINITY, f32::max);
    if rest.is_finite() {
        target[pick] = target[pick].max(rest + bonus as f32);
    }
}

/// `CRAB_SEARCH_CENSUS=1`: what the menu search did, summed over the run
/// (`bot_ladder` prints [`report`]). Counts both seats.
pub mod search_census {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    /// `[0 ranked menu decisions, 1 moves on their lists, 2 successors
    /// scored, 3 lists the hybrid cut, 4..8 attack windows: with an anchor
    /// arm and a search / the search agreed with the anchor / the anchor
    /// stood on the margin / the search overrode it, 8..12 the same for
    /// block windows, 12 sum of the gap (thousandths) where the anchor
    /// stood, 13 open combat windows decided without a search, 14 searched
    /// open combat windows with no anchor arm, 15 prompts the policy
    /// answered]`.
    pub static N: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];

    pub fn on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("CRAB_SEARCH_CENSUS").is_ok_and(|v| !v.is_empty() && v != "0"))
    }

    pub fn add(i: usize, n: u64) {
        if on() {
            N[i].fetch_add(n, Relaxed);
        }
    }

    pub fn report() -> Option<String> {
        if !on() {
            return None;
        }
        let n: Vec<u64> = N.iter().map(|x| x.load(Relaxed)).collect();
        let per = |a: u64, b: u64| if b == 0 { 0.0 } else { a as f64 / b as f64 };
        let side = |name: &str, o: usize| {
            format!(
                "{name}: {} searched with an anchor arm — search agreed {:.1} %, anchor stood on the margin {:.1} %, search overrode {:.1} %",
                n[o],
                100.0 * per(n[o + 1], n[o]),
                100.0 * per(n[o + 2], n[o]),
                100.0 * per(n[o + 3], n[o]),
            )
        };
        Some(format!(
            "  search_census {} ranked decisions, {:.2} moves a list, {:.2} successors scored a decision, {} lists cut\n  {}\n  {}\n               mean gap where the anchor stood {:.3}; {} open combat windows unsearched, {} searched with no anchor arm; {} prompts answered by the policy",
            n[0],
            per(n[1], n[0]),
            per(n[2], n[0]),
            n[3],
            side("attack", 4),
            side("block", 8),
            per(n[12], n[6] + n[10]) / 1000.0,
            n[13],
            n[14],
            n[15],
        ))
    }
}

/// `CRAB_ROLLOUT_ATTACK_CENSUS=1` (2026-12-20, PERF "(V8)" step 0): inside
/// rollouts, every heuristic attack declaration also runs the cheap greedy
/// picker (`pick_attacks_w`) beside the scored search and records, per
/// rollout depth (turns since the rollout started: 0, 1, 2, 3+), how many
/// declarations there were, how often the two picks differ, and the wall
/// time of each. It prices "cheap attacks deep in rollouts" before anyone
/// builds or gates it. A census, not a play mode: the extra picker may draw
/// jitter, so a census run's games are not the plain run's games.
/// PERF "(V8)": the turn from which this thread's current rollout declares
/// attacks with the greedy picker ([`MctsConfig::rollout_cheap_attacks_from`]).
/// `None` outside a rollout, so a real decision never reads it.
pub mod rollout_cheap_attacks {
    use std::cell::Cell;

    thread_local! {
        static FROM: Cell<Option<u32>> = const { Cell::new(None) };
    }

    pub(crate) fn enter(from_turn: Option<u32>) {
        FROM.with(|f| f.set(from_turn));
    }

    /// Whether a declaration on `turn` takes the greedy pick.
    pub(crate) fn now(turn: u32) -> bool {
        FROM.with(|f| f.get()).is_some_and(|from| turn >= from)
    }
}

pub mod rollout_attack_census {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    thread_local! {
        static START: Cell<Option<u32>> = const { Cell::new(None) };
    }

    /// `[depth bucket][0 declarations, 1 picks differ, 2 scored ns, 3 cheap ns]`.
    pub static N: [[AtomicU64; 4]; 4] = [const { [const { AtomicU64::new(0) }; 4] }; 4];

    pub fn on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("CRAB_ROLLOUT_ATTACK_CENSUS").is_ok_and(|v| !v.is_empty() && v != "0"))
    }

    /// Mark this thread as inside a rollout that started on `turn` (`None`
    /// clears it).
    pub(crate) fn enter(turn: Option<u32>) {
        if on() {
            START.with(|s| s.set(turn));
        }
    }

    /// The depth bucket of a declaration on `turn`, when the census is on
    /// and this thread is inside a rollout.
    pub(crate) fn bucket(turn: u32) -> Option<usize> {
        if !on() {
            return None;
        }
        START.with(|s| s.get()).map(|start| (turn.saturating_sub(start) as usize).min(3))
    }

    pub(crate) fn record(bucket: usize, differs: bool, scored_ns: u64, cheap_ns: u64) {
        let row = &N[bucket];
        row[0].fetch_add(1, Relaxed);
        row[1].fetch_add(differs as u64, Relaxed);
        row[2].fetch_add(scored_ns, Relaxed);
        row[3].fetch_add(cheap_ns, Relaxed);
    }

    pub fn report() -> Option<String> {
        if !on() {
            return None;
        }
        let mut out = String::from("  rollout_attack_census (depth: declarations, picks differ, scored ms, cheap ms)\n");
        let total_scored: u64 = N.iter().map(|r| r[2].load(Relaxed)).sum();
        for (d, row) in N.iter().enumerate() {
            let n: Vec<u64> = row.iter().map(|x| x.load(Relaxed)).collect();
            out.push_str(&format!(
                "    {}{}: {} declarations, differ {:.1} %, scored {:.1} ms ({:.1} % of scored), cheap {:.1} ms\n",
                d,
                if d == 3 { "+" } else { " " },
                n[0],
                if n[0] == 0 { 0.0 } else { 100.0 * n[1] as f64 / n[0] as f64 },
                n[2] as f64 / 1e6,
                if total_scored == 0 { 0.0 } else { 100.0 * n[2] as f64 / total_scored as f64 },
                n[3] as f64 / 1e6,
            ));
        }
        Some(out)
    }
}

/// Standard-Gumbel noise: `-ln(-ln u)`, u uniform in (0, 1). Added once
/// per arm per decision — sampling without replacement over the prior in
/// disguise, which is what lets a fixed deterministic procedure explore.
fn gumbel_noise<R: RngExt>(r: &mut R) -> f64 {
    let u: f64 = r.random_range(f64::EPSILON..1.0);
    -(-u.ln()).ln()
}

/// Softmax with max-subtraction. `temp` in the same units as `scores`.
fn softmax_priors(scores: &[f64], temp: f64) -> Vec<f64> {
    let t = temp.max(1e-9);
    let max = scores.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = scores.iter().map(|s| ((s - max) / t).exp()).collect();
    let sum: f64 = exps.iter().sum();
    exps.into_iter().map(|e| e / sum).collect()
}

/// The arm to sample next. Arms parked at `visits == u32::MAX` (rejected
/// at the root) are skipped. With `prior_weight > 0` this is AlphaZero's
/// P-UCT (`Q + w·p·√parent/(1+n)`); otherwise plain UCB1.
fn pick_arm(
    visits: &[u32],
    totals: &[f64],
    priors: &[f64],
    parent: f64,
    exploration: f64,
    prior_weight: f64,
) -> Option<usize> {
    (0..visits.len()).filter(|&i| visits[i] != u32::MAX).max_by(|&a, &b| {
        let score = |i: usize| {
            let v = visits[i].max(1) as f64;
            let q = totals[i] / v;
            if prior_weight > 0.0 {
                q + prior_weight * priors[i] * parent.sqrt() / (1.0 + visits[i] as f64)
            } else {
                q + exploration * (parent.ln() / v).sqrt()
            }
        };
        score(a).partial_cmp(&score(b)).unwrap_or(std::cmp::Ordering::Equal)
    })
}

/// Mean rewards of the two best live arms, best first. `None` with fewer
/// than two live arms — with one candidate there is nothing to decide.
/// The two best arms by mean, `(index, mean, visits)` each, over arms with
/// visits (parked arms skipped), restricted to `among` when given.
/// An arm as `(index, mean, visits)`.
type Arm = (usize, f64, u32);

fn top_two(visits: &[u32], totals: &[f64], among: Option<&[usize]>) -> (Option<Arm>, Option<Arm>) {
    let mut a: Option<Arm> = None;
    let mut b: Option<Arm> = None;
    let idx: Vec<usize> = match among {
        Some(l) => l.to_vec(),
        None => (0..visits.len()).collect(),
    };
    for i in idx {
        if visits[i] == u32::MAX || visits[i] == 0 {
            continue;
        }
        let m = totals[i] / visits[i] as f64;
        if a.is_none_or(|(_, am, _)| m > am) {
            b = a;
            a = Some((i, m, visits[i]));
        } else if b.is_none_or(|(_, bm, _)| m > bm) {
            b = Some((i, m, visits[i]));
        }
    }
    (a, b)
}

/// `stop_margin`'s test: the leader beats the runner-up by more than
/// `margin`, each with at least `min_visits` rollouts.
fn decided_by_margin(visits: &[u32], totals: &[f64], among: Option<&[usize]>, margin: f64, min_visits: u32) -> bool {
    match top_two(visits, totals, among) {
        (Some((_, m1, v1)), Some((_, m2, v2))) => v1 >= min_visits && v2 >= min_visits && m1 - m2 > margin,
        _ => false,
    }
}

/// What a search reports while it runs (the streaming hint): the leading
/// move by mean so far, the runner-up, and rollouts spent of the budget.
#[derive(Clone, Debug)]
pub struct SearchProgress {
    pub best: GameAction,
    pub best_mean: f64,
    pub runner_up: Option<(GameAction, f64)>,
    pub done: u32,
    pub budget: u32,
}

/// A progress observer: returns `false` to stop the search (the hint was
/// cancelled or the position moved on).
pub type ProgressFn = Box<dyn FnMut(&SearchProgress) -> bool>;

thread_local! {
    /// The running search's observer on this (the coordinating) thread.
    /// Root-parallel workers never report; the coordinator does, between
    /// merges and at halving-round ends.
    static PROGRESS: std::cell::RefCell<Option<ProgressFn>> = const { std::cell::RefCell::new(None) };
}

/// Run `body` with `observer` receiving this thread's search progress.
pub fn with_progress<R>(observer: ProgressFn, body: impl FnOnce() -> R) -> R {
    let prev = PROGRESS.with(|p| p.replace(Some(observer)));
    struct Restore(Option<Option<ProgressFn>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(prev) = self.0.take() {
                PROGRESS.with(|p| *p.borrow_mut() = prev);
            }
        }
    }
    let _restore = Restore(Some(prev));
    body()
}

fn progress_observed() -> bool {
    PROGRESS.with(|p| p.borrow().is_some())
}

/// Report to this thread's observer; `true` = keep searching (also with no
/// observer).
fn report_progress(candidates: &[GameAction], visits: &[u32], totals: &[f64], done: u32, budget: u32) -> bool {
    if !progress_observed() {
        return true;
    }
    let (a, b) = top_two(visits, totals, None);
    let Some((ia, ma, _)) = a else { return true };
    let p = SearchProgress {
        best: candidates[ia].clone(),
        best_mean: ma,
        runner_up: b.map(|(ib, mb, _)| (candidates[ib].clone(), mb)),
        done,
        budget,
    };
    PROGRESS.with(|o| o.borrow_mut().as_mut().is_none_or(|f| f(&p)))
}

fn top_two_means(visits: &[u32], totals: &[f64]) -> Option<(f64, f64)> {
    let mut best = f64::NEG_INFINITY;
    let mut second = f64::NEG_INFINITY;
    let mut live = 0usize;
    for i in 0..visits.len() {
        if visits[i] == u32::MAX || visits[i] == 0 {
            continue;
        }
        live += 1;
        let m = totals[i] / visits[i] as f64;
        if m > best {
            second = best;
            best = m;
        } else if m > second {
            second = m;
        }
    }
    (live >= 2).then_some((best, second))
}

/// Is the best arm's confidence lower bound above every rival's upper
/// bound? Bounds are the UCB1 radius (`c·√(ln parent / n)`), so "decided"
/// is measured on the same scale the search explores with.
fn leader_decided(visits: &[u32], totals: &[f64], parent: f64, exploration: f64) -> bool {
    let radius = |i: usize| {
        let v = visits[i].max(1) as f64;
        exploration * (parent.ln() / v).sqrt()
    };
    let mut best: Option<usize> = None;
    for i in 0..visits.len() {
        if visits[i] == u32::MAX || visits[i] == 0 {
            continue;
        }
        let better = match best {
            Some(b) => totals[i] / visits[i] as f64 > totals[b] / visits[b] as f64,
            None => true,
        };
        if better {
            best = Some(i);
        }
    }
    let Some(b) = best else { return false };
    let lb = totals[b] / visits[b] as f64 - radius(b);
    (0..visits.len())
        .filter(|&i| i != b && visits[i] != u32::MAX && visits[i] > 0)
        .all(|i| totals[i] / visits[i] as f64 + radius(i) < lb)
}

/// [`MctsConfig::hold_carry`]: a cast arm whose mean is at least this won
/// every rollout on the spot (a win a turn later reads `1 - win_discount`).
const CARRY_WIN_NOW: f64 = 0.995;

/// Monte Carlo bot. Falls back to the heuristic bot for everything that
/// isn't a main-phase play — combat declarations, decisions, instant-speed
/// responses — so the comparison isolates *which spell to cast* rather than
/// re-deriving all of combat from scratch.
pub struct MctsBot {
    cfg: MctsConfig,
    fallback: HeuristicBot,
    /// The combat step a menu window last declared in — an empty
    /// declaration leaves the step where it was (see `policy_pilot`).
    menu_declared: Option<CombatStep>,
    /// Picks that were not a declaration in the combat window
    /// still open ([`MctsConfig::menu_declare_fix`]).
    menu_predeclared: Option<(CombatStep, u8)>,
    /// [`MctsConfig::policy_prompts`]: prompts the policy has answered this
    /// turn. Past [`POLICY_PROMPT_CAP`] the fallback answers, so a prompt
    /// the policy's answer re-opens (an optional cost it can't stop paying,
    /// a redo) can't hold the game.
    policy_prompted: (u32, u32),
    /// The turn whose main window the hold arm last took
    /// ([`MctsConfig::hold_carry`]).
    menu_held: Option<u32>,
}

/// Stack for a root-parallel search worker: 32 MB like the engine's other
/// worker threads, because effect resolution recurses through trigger and
/// token-copy chains and unoptimized frames brush the 8 MB default.
use crate::server::ENGINE_STACK_BYTES as WORKER_STACK_BYTES;

/// Playout ends the net reads together ([`MctsBot::arm_rollouts_seeded`]).
const LEAF_BATCH: usize = 8;

/// What may end the double-check before its last world
/// ([`MctsBot::judged_means`]).
struct Check {
    /// The moves played out in each world.
    moves: usize,
    /// No world but the first starts after this.
    until: Option<web_time::Instant>,
    /// Under [`MctsConfig::verify_quick`], what each playout has read.
    quick: Option<std::sync::Mutex<Vec<Option<f64>>>>,
    settled: std::sync::atomic::AtomicBool,
}

impl Check {
    fn may_start(&self, job: usize) -> bool {
        !self.settled.load(std::sync::atomic::Ordering::Relaxed)
            && (job < self.moves || self.until.is_none_or(|t| web_time::Instant::now() < t))
    }

    fn file(&self, reads: impl Iterator<Item = (usize, Option<f64>)>) {
        let Some(quick) = &self.quick else { return };
        let mut all = quick.lock().unwrap();
        for (j, r) in reads {
            all[j] = r;
        }
        if settled_early(all.as_chunks::<2>().0).is_some() {
            self.settled.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// How many of a double-check's worlds settle it, if the first 4, 8 or 12
/// do: they put the two moves over two standard errors apart, or none of
/// them told the moves apart. Read off the worlds in their order, so the
/// answer does not hang on how many threads played them.
fn settled_early(worlds: &[[Option<f64>; 2]]) -> Option<usize> {
    [4, 8, 12].into_iter().filter(|&k| k < worlds.len()).find(|&k| {
        let Some(gaps) = worlds[..k].iter().map(|w| Some(w[0]? - w[1]?)).collect::<Option<Vec<f64>>>() else { return false };
        let n = k as f64;
        let mean = gaps.iter().sum::<f64>() / n;
        let sd = (gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
        gaps.iter().all(|g| g.abs() < 1e-9) || mean.abs() > 2.0 * sd.max(0.02) / n.sqrt()
    })
}

/// Where a playout stopped, and the turn it started on.
struct Leaf {
    g: GameState,
    start_turn: u32,
}

impl MctsBot {
    pub fn new(cfg: MctsConfig) -> Self {
        Self { cfg, fallback: HeuristicBot::with_weights(cfg.weights), menu_declared: None, menu_predeclared: None, policy_prompted: (0, 0), menu_held: None }
    }

    /// How the menu search keys its moves.
    fn keying(&self) -> super::decision_menu::Keying {
        super::decision_menu::Keying {
            structural: self.cfg.menu_declare_fix,
            state: self.cfg.menu_state_keys,
            side: self.cfg.menu_side_keys,
        }
    }

    /// Score a finished rollout on a 0..=1 scale. A decided game pins to the
    /// extremes; anything else is squashed from the material evaluation,
    /// since UCB1 assumes bounded rewards and raw material scores would make
    /// the exploration constant meaningless.
    fn reward(&self, g: &GameState, seat: usize) -> f64 {
        let _t = timing::lap(&timing::LEAF_NS);
        let r = self.reward_inner(g, seat);
        timing::leaf_value(r);
        r
    }

    fn reward_inner(&self, g: &GameState, seat: usize) -> f64 {
        if let Some(over) = g.game_over {
            return match over {
                Some(w) if w == seat => 1.0,
                Some(_) => 0.0,
                None => 0.5,
            };
        }
        // The value net, when the profile carries one, is a native UCB1
        // reward: a calibrated win probability in [0, 1], no squash scale to
        // tune. Empty slot falls through to the heuristic, per the
        // EvalWeights convention.
        if self.cfg.weights.net_slot != 0
            && let Some(p) = super::net_eval::win_prob(g, seat, self.cfg.weights.net_slot)
        {
            if self.cfg.two_seat_leaf
                && g.players.len() == 2
                && let Some(q) = super::net_eval::win_prob(g, 1 - seat, self.cfg.weights.net_slot)
            {
                return (p as f64 + 1.0 - q as f64) / 2.0;
            }
            return p as f64;
        }
        // A pod leaf as `seat`'s share of the table (see
        // `EvalWeights::pod_share_leaf`); `None` below two living hostile
        // seats, where the squash below is that share already.
        let w = &self.cfg.weights;
        if w.pod_share_leaf != 0 {
            if !g.players[seat].is_alive() {
                return 0.0;
            }
            if let Some(soft) =
                g.with_frozen_layers(|g| super::bot::pod_soft_material(g, seat, w, w.pod_share_leaf, false))
            {
                let t = f64::from(w.pod_share_leaf) * f64::from(w.unit.max(1));
                return 1.0 / (1.0 + (-soft / t).exp());
            }
        }
        let material = super::bot::eval_material_for_mcts(g, seat, &self.cfg.weights) as f64;
        // Logistic squash. The scale is set so a swing of roughly one
        // creature moves the reward appreciably without saturating.
        0.5 + 0.5 * (material / 60.0).tanh()
    }

    /// Determinise `g` for a rollout: the real top of each library is
    /// information a search has no business exploiting.
    fn determinise<R: rand::Rng>(&self, g: &mut GameState, seat: usize, r: &mut R) {
        // Under `known_cards` the cards `seat` knows sit out the shuffle and
        // the redeal both (`server::known`): a scried top stays on top.
        let w = &self.cfg.weights;
        let obs = (w.deck_posterior && w.determinize > 0).then(|| super::posterior::observe(g, seat)).flatten();
        let pinned = (w.known_cards || w.deck_posterior).then(|| super::known::pin(g, seat));
        for p in &mut g.players {
            let mut lib = std::mem::take(&mut p.library);
            lib.shuffle(r);
            p.library = lib;
        }
        // Under a determinizing profile the opponent's *hand* is redealt
        // too (the library shuffle above never covered it). Salted per
        // rollout so the bandit averages over imagined hands.
        if self.cfg.weights.determinize > 0 {
            let salt = 0x3C75_0000 ^ r.random::<u32>() as u64;
            super::bot::redeal_hidden_unpinned(g, seat, salt, &self.cfg.weights, obs.as_ref());
        }
        if let Some(pinned) = pinned {
            super::known::unpin(g, seat, pinned);
        }
        if self.cfg.rollout_reseed {
            g.rng.reseed(r.random::<u64>() ^ 0x5EED_F00D_0000_0001);
        }
    }

    /// The bot that plays both seats of a uniform rollout
    /// ([`HeuristicBot::rollout_player`] with the rollout switches on top).
    fn uniform_rollout_bot(&self) -> HeuristicBot {
        use super::bot::{RF_RANKED_PICK, RF_ROLLOUT_GUARDS, RF_ROLLOUT_TRICKS, RF_TIMING};
        let bit = |on: bool, bits: u64| if on { bits } else { 0 };
        HeuristicBot::rollout_player(
            &self.cfg.weights,
            bit(self.cfg.rollout_guards, RF_ROLLOUT_GUARDS)
                | bit(self.cfg.ranked_rollouts, RF_RANKED_PICK)
                | bit(self.cfg.rollout_timing, RF_TIMING)
                | bit(self.cfg.rollout_tricks, RF_ROLLOUT_TRICKS),
        )
    }

    /// `seat`'s chances after `action`, by playing on once for each of `deals`: each
    /// of them another deal of what the seat doesn't see, and the same one for every
    /// action that is asked about. `None`: it can't be done.
    pub fn chance_after(&self, state: &GameState, seat: usize, action: &GameAction, deals: std::ops::Range<u64>) -> Option<f64> {
        let (mut sum, mut played) = (0.0, 0u32);
        for deal in deals {
            let _pinned = PinnedStreams::install(deal);
            let mut g = state.clone();
            self.determinise(&mut g, seat, &mut StdRng::seed_from_u64(deal));
            g.rng.reseed(deal);
            if g.perform_action(action.clone()).is_err() {
                return None;
            }
            sum += self.rollout(g, seat);
            played += 1;
        }
        (played > 0).then(|| sum / f64::from(played))
    }

    /// Play `g` forward to the horizon and score it.
    fn rollout(&self, g: GameState, seat: usize) -> f64 {
        self.rollout_holding(g, seat, None)
    }

    /// [`rollout`](Self::rollout), with `seat` casting no spell while the
    /// turn number is `hold` (the hold arm, [`MctsConfig::menu_hold_arm`]).
    fn rollout_holding(&self, g: GameState, seat: usize, hold: Option<u32>) -> f64 {
        self.score_leaf(&self.play_out(g, seat, hold, 0), seat)
    }

    /// The playout itself: where [`rollout_holding`](Self::rollout_holding)
    /// ends, unscored. `round` counts the arms' playouts round by round.
    fn play_out(&self, mut g: GameState, seat: usize, hold: Option<u32>, round: usize) -> Leaf {
        timing::count(&timing::ROLLOUTS, 1);
        {
            let _t = timing::lap(&timing::DET_NS);
            match search_draw() {
                Some(seed) => self.determinise(&mut g, seat, &mut StdRng::seed_from_u64(seed)),
                None => self.determinise(&mut g, seat, &mut rng()),
            }
        }
        let _t = timing::lap(&timing::SIM_NS);
        let mut actions = 0u64;
        let horizon = if self.cfg.pod_lap_horizon {
            let living = g.players.iter().filter(|p| p.is_alive()).count() as u32;
            self.cfg.horizon_turns.max(living)
        } else if self.cfg.late_horizon > 0 && (self.cfg.late_always || g.turn_number >= LATE_TURN) {
            self.cfg.late_horizon
        } else {
            self.cfg.horizon_turns
        };
        let start_turn = g.turn_number;
        let stop_turn = g.turn_number + horizon;
        let own = self.cfg.weights.net_slot;
        let reader = match self.cfg.rollout_reader {
            RolloutReader::Leaf => own,
            RolloutReader::Member => super::net_eval::member_slot(own, round),
            RolloutReader::Material => 0,
        };
        let net_rollouts = self.cfg.policy_rollouts && super::net_eval::slot_has_policy(self.cfg.policy_slot);
        // The scored bots' weights under `heuristic_rollouts`.
        let players =
            EvalWeights { net_slot: if self.cfg.rollout_material { 0 } else { reader }, ..self.cfg.weights };
        let mut policy: Vec<Box<dyn Bot>> = (0..g.players.len())
            .map(|s| -> Box<dyn Bot> {
                if net_rollouts {
                    Box::new(super::policy_pilot::PolicyBot::for_rollout(
                        EvalWeights { net_slot: self.cfg.policy_slot, ..self.cfg.weights },
                        self.cfg.rollout_temp,
                        // Off the pinned stream when there is one, so a
                        // pinned decision (server, `--pin-search`) replays
                        // with policy rollouts too.
                        search_draw().unwrap_or_else(|| rng().random::<u64>()) ^ s as u64,
                    ))
                } else if self.cfg.heuristic_rollouts {
                    Box::new(HeuristicBot::with_weights(players))
                } else {
                    Box::new(self.uniform_rollout_bot())
                }
            })
            .collect();
        if let Some(turn) = hold {
            let inner = std::mem::replace(&mut policy[seat], Box::new(HeuristicBot::new()));
            policy[seat] = Box::new(HoldCasts { inner, turn, all: self.cfg.hold_all_casts });
        }
        // 400 at the profile's own horizon; a lap horizon buys fuel in
        // proportion, so the longer rollout is not cut short by it.
        let mut fuel = if horizon > self.cfg.horizon_turns {
            400 * horizon / self.cfg.horizon_turns.max(1)
        } else {
            400u32
        };
        let mut stale = 0u32;
        rollout_attack_census::enter(Some(start_turn));
        rollout_cheap_attacks::enter(self.cfg.rollout_cheap_attacks_from.map(|d| start_turn + d));
        while !g.is_game_over() && g.turn_number < stop_turn && fuel > 0 && (stale as usize) < STALE_ROUNDS {
            fuel -= 1;
            if net_rollouts && let Some(owner) = g.pending_decision.as_ref().map(|p| p.acting_player()) {
                // The policy answers its own prompts too.
                actions += 1;
                let answered = policy[owner].next_action(&g, owner).is_some_and(|a| g.perform_action(a).is_ok());
                if !answered {
                    let ans = AutoDecider.decide(&g.pending_decision.as_ref().unwrap().decision);
                    if g.perform_action(GameAction::SubmitDecision(ans)).is_err() {
                        break;
                    }
                }
                continue;
            }
            if g.pending_decision.is_some() {
                let answer = {
                    let pending = g.pending_decision.as_ref().unwrap();
                    if self.cfg.rollout_extra_slots
                        && let Some(answer) = extra_slot_answer(&g, &self.cfg.weights)
                    {
                        answer
                    } else if self.cfg.heuristic_rollouts {
                        // Answer decisions the way the bot's future self
                        // would, as every heuristic sim loop does; under
                        // AutoDecider the rollout scored no-op scries,
                        // first-candidate tutors, declined triggers etc.
                        // `eval_modes: false` is the in-sim convention (no
                        // nested clone-and-resolve).
                        super::bot::decide_pending_policy(
                            &g,
                            pending.acting_player(),
                            &players,
                            &pending.decision,
                            false,
                        )
                    } else if self.cfg.rollout_prompts {
                        // Material weights: a prompt inside a rollout must
                        // not reach the net (`rollout_prompts`).
                        super::bot::decide_pending_policy(
                            &g,
                            pending.acting_player(),
                            &EvalWeights { net_slot: 0, ..self.cfg.weights },
                            &pending.decision,
                            false,
                        )
                    } else {
                        // The uniform-rollout control keeps the pre-policy
                        // floor: actions are random there, so a policy-table
                        // decision answer would be the odd one out.
                        AutoDecider.decide(&pending.decision)
                    }
                };
                actions += 1;
                if g.perform_action(GameAction::SubmitDecision(answer)).is_err() {
                    break;
                }
                continue;
            }
            let mut acted = false;
            for (s, p) in policy.iter_mut().enumerate() {
                // A picker that dry-ran its finalist hands the result back
                // (`Bot::next_action_settled`); adopt it rather than run the
                // same action again (PERF "(V7)"). Events are discarded here,
                // which is the condition the trait names for adopting.
                let Some(step) = p.next_action_settled(&g, s) else { continue };
                actions += 1;
                let ok = match step.settled {
                    Some(next) => {
                        timing::count(&timing::SIM_SETTLED, 1);
                        g = *next;
                        true
                    }
                    None => g.perform_action(step.action).is_ok(),
                };
                if ok {
                    acted = true;
                    if g.is_game_over() {
                        break;
                    }
                }
            }
            if acted { stale = 0 } else { stale += 1 }
        }
        rollout_attack_census::enter(None);
        rollout_cheap_attacks::enter(None);
        timing::count(&timing::SIM_ACTIONS, actions);
        timing::rollout_end(if g.is_game_over() {
            0
        } else if g.turn_number >= stop_turn {
            1
        } else if fuel == 0 {
            2
        } else {
            3
        });
        Leaf { g, start_turn }
    }

    /// What a playout's end is worth to `seat`.
    fn score_leaf(&self, Leaf { g, start_turn }: &Leaf, seat: usize) -> f64 {
        let r = self.reward(g, seat);
        if rollout_log() {
            eprintln!("rollout-end r {r:.3} {}", rollout_board(g));
        }
        if self.cfg.win_discount > 0.0 && g.is_game_over() {
            let ran = g.turn_number.saturating_sub(*start_turn);
            let ran = if self.cfg.late_horizon > 0 { ran.min(self.cfg.horizon_turns) } else { ran };
            let k = (self.cfg.win_discount * ran as f64).min(0.5);
            if self.cfg.win_discount_wins_only {
                return if r > 0.5 {
                    (r - k).max(0.5)
                } else if self.cfg.loss_by_turn && r == 0.0 {
                    (0.0005 * f64::from(g.turn_number.saturating_sub(*start_turn))).min(LOSS_BY_TURN_CAP)
                } else {
                    r
                };
            }
            return if r > 0.5 { (r - k).max(0.5) } else if r < 0.5 { (r + k).min(0.5) } else { r };
        }
        r
    }

    /// The Gumbel root search (round 37): Sequential Halving over arms
    /// scored by `g + logit + σ(q̂)`.
    ///
    /// Validate every arm (a rejected action is parked, as in UCB1), take
    /// one prior logit per survivor, perturb each once with Gumbel noise,
    /// then run the halving plan: each phase rolls out every survivor
    /// equally and keeps the better half. The final pick is the argmax of
    /// the same score, so an arm only beats the prior's favourite after its
    /// rewards have been watched — a policy improvement even at tiny budgets.
    ///
    /// Priors: the net's policy head over each candidate's successor state
    /// (`net_eval::policy_logit`) when the profile's net has one, else the
    /// log-softmax of the candidate generator's scores at `prior_temp`, so a
    /// headless net still runs as its own control arm.
    fn gumbel_search(
        &self,
        state: &GameState,
        seat: usize,
        candidates: Vec<(GameAction, i32)>,
    ) -> GameAction {
        let n = candidates.len();
        timing::count(&timing::DECISIONS, 1);
        let unit = self.cfg.weights.unit.max(1) as f64;
        let scores: Vec<f64> = candidates.iter().map(|(_, s)| *s as f64 / unit).collect();
        let candidates: Vec<GameAction> = candidates.into_iter().map(|(a, _)| a).collect();

        // Validate once, keeping each successor for the prior pass.
        let succ: Vec<Option<GameState>> = candidates
            .iter()
            .map(|a| {
                let mut g = state.clone();
                g.perform_action(a.clone()).ok().map(|_| g)
            })
            .collect();
        let mut live: Vec<usize> = (0..n).filter(|&i| succ[i].is_some()).collect();
        if live.is_empty() {
            return GameAction::PassPriority;
        }
        if live.len() == 1 {
            // Forced: nothing to search and no policy signal to record.
            return candidates.into_iter().nth(live[0]).unwrap_or(GameAction::PassPriority);
        }

        let slot = self.cfg.weights.net_slot;
        let use_head = slot != 0 && super::net_eval::slot_has_policy(slot);
        let mut logits = vec![0f64; n];
        if use_head {
            for &i in &live {
                if let Some(g) = &succ[i]
                    // Kind-aware: a kind-table net was trained as shared
                    // head plus kind row, so the shared head alone is no
                    // net's logit (2026-11-23 audit).
                    && let Some(l) = super::net_eval::policy_logit_kind(
                        g,
                        seat,
                        slot,
                        super::decision_menu::Kind::Priority.index(),
                    )
                {
                    logits[i] = l as f64;
                }
            }
        } else {
            let p = softmax_priors(&scores, self.cfg.prior_temp);
            for &i in &live {
                logits[i] = p[i].max(1e-12).ln();
            }
        }

        let noise: Vec<f64> = match search_draw() {
            Some(seed) => {
                let mut r = StdRng::seed_from_u64(seed);
                (0..n).map(|_| gumbel_noise(&mut r)).collect()
            }
            None => {
                let mut r = rng();
                (0..n).map(|_| gumbel_noise(&mut r)).collect()
            }
        };
        let mut visits = vec![0u32; n];
        let mut total = vec![0.0f64; n];
        // Arms are compared on `g + logit + σ(normalized q̂)`, σ recomputed
        // per phase ([`completed_sigma`]). Survivors of a phase share a
        // visit count, so the comparison is on equal footing.
        for (m, per_arm) in sequential_halving_plan(live.len(), self.cfg.iterations) {
            let sig =
                completed_sigma(&visits, &total, self.cfg.gumbel_c_visit, self.cfg.gumbel_c_scale);
            live.sort_by(|&a, &b| {
                (noise[b] + logits[b] + sig[b])
                    .partial_cmp(&(noise[a] + logits[a] + sig[a]))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            live.truncate(m);
            for &i in &live {
                for _ in 0..per_arm {
                    let mut g = {
                        let _t = timing::lap(&timing::CLONE_NS);
                        state.clone()
                    };
                    let rooted = {
                        let _t = timing::lap(&timing::ROOT_NS);
                        g.perform_action(candidates[i].clone())
                    };
                    if rooted.is_err() {
                        break;
                    }
                    total[i] += self.rollout(g, seat);
                    visits[i] += 1;
                }
            }
        }
        let sig =
            completed_sigma(&visits, &total, self.cfg.gumbel_c_visit, self.cfg.gumbel_c_scale);
        let best = live
            .iter()
            .copied()
            .max_by(|&a, &b| {
                (noise[a] + logits[a] + sig[a])
                    .partial_cmp(&(noise[b] + logits[b] + sig[b]))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(live[0]);

        // The distillation target is the improved policy, `logit +
        // σ(normalized q̂)` per arm, without the Gumbel noise (exploration,
        // not belief): Danihelka et al.'s completed-Q construction, an
        // unvisited arm completed by its prior. Parked arms carry -inf and
        // are dropped with their candidates, as in the UCB1 capture.
        if super::decision_capture::enabled() {
            let improved: Vec<f32> = (0..n)
                .map(|i| {
                    if succ[i].is_none() {
                        f32::NEG_INFINITY
                    } else {
                        (logits[i] + sig[i]) as f32
                    }
                })
                .collect();
            super::decision_capture::maybe_valued(
                state,
                seat,
                &candidates,
                best,
                Some(&improved),
                true,
                Some(&visits),
            );
        }
        candidates.into_iter().nth(best).unwrap_or(GameAction::PassPriority)
    }

    /// Run the search over scored `candidates` and return the best.
    fn search(&self, state: &GameState, seat: usize, candidates: Vec<(GameAction, i32)>) -> GameAction {
        if self.cfg.gumbel {
            return self.gumbel_search(state, seat, candidates);
        }
        let _deadline = DeadlineGuard::install(
            (self.cfg.deadline_ms > 0)
                .then(|| web_time::Instant::now() + std::time::Duration::from_millis(self.cfg.deadline_ms as u64)),
        );
        let n = candidates.len();
        let unit = self.cfg.weights.unit.max(1) as f64;
        let priors = softmax_priors(
            &candidates.iter().map(|(_, s)| *s as f64 / unit).collect::<Vec<_>>(),
            self.cfg.prior_temp,
        );
        let candidates: Vec<GameAction> = candidates.into_iter().map(|(a, _)| a).collect();
        let mut visits = vec![0u32; n];
        let mut total = vec![0.0f64; n];
        timing::count(&timing::DECISIONS, 1);
        // Seed every arm once so UCB1 has a finite term for each.
        for i in 0..n {
            let mut g = {
                let _t = timing::lap(&timing::CLONE_NS);
                state.clone()
            };
            let rooted = {
                let _t = timing::lap(&timing::ROOT_NS);
                g.perform_action(candidates[i].clone())
            };
            if rooted.is_err() {
                // Rejected at the root: park it at the bottom.
                visits[i] = u32::MAX;
                total[i] = f64::NEG_INFINITY;
                continue;
            }
            total[i] = self.rollout(g, seat);
            visits[i] = 1;
        }
        let base = self.cfg.iterations;
        let hard_max = (base as f64 * self.cfg.extend_close.max(1.0)).round() as u32;
        let mut done: u32 = n as u32;
        // The base budget, spread over workers when asked. The serial loop
        // below takes the remainder: the whole budget at `search_threads: 1`,
        // and the close-call extension either way (it stops on the merged
        // means, so it cannot be split).
        if self.cfg.search_threads > 1 {
            if progress_observed() {
                // Streamed: spend in slices so the merged leader can be
                // reported between them (same total budget).
                let slice = (self.cfg.search_threads as u32 * 8).max(16);
                while done < base {
                    let to = (done + slice).min(base);
                    done = self.parallel_spend(state, seat, &candidates, &priors, &mut visits, &mut total, done, to);
                    if !report_progress(&candidates, &visits, &total, done, base) {
                        break;
                    }
                    if self.cfg.stop_margin > 0.0
                        && done >= base / 2
                        && decided_by_margin(&visits, &total, None, self.cfg.stop_margin, self.cfg.stop_min_visits)
                    {
                        break;
                    }
                }
            } else {
                done = self.parallel_spend(
                    state, seat, &candidates, &priors, &mut visits, &mut total, done, base,
                );
            }
        }
        self.ucb1_spend(
            state, seat, &candidates, &priors, &mut visits, &mut total, done, base, hard_max,
        );
        if timing::enabled() {
            let means = (0..n).filter(|&i| visits[i] != u32::MAX && visits[i] > 0).map(|i| total[i] / visits[i] as f64);
            let (lo, hi) = means.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), m| (lo.min(m), hi.max(m)));
            if hi >= lo {
                timing::spread(hi - lo);
            }
        }
        // Highest mean reward wins. (Robust-child — most visits — is the
        // usual MCTS choice, but with this few iterations the visit counts
        // are dominated by the seeding pass and carry little signal.)
        let mut best = (0..n)
            .filter(|&i| visits[i] != u32::MAX)
            .max_by(|&a, &b| {
                let mean = |i: usize| total[i] / visits[i].max(1) as f64;
                mean(a).partial_cmp(&mean(b)).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(0);
        // `mcts_cast_ties`: "pass" in our post-combat main against a creature
        // cast it barely beats is the rollout casting the creature next turn,
        // not a reason to hold it. Cast the best such creature.
        if self.cfg.weights.mcts_cast_ties
            && matches!(candidates.get(best), Some(GameAction::PassPriority))
            && state.step == TurnStep::PostCombatMain
            && state.on_active_team(seat)
            && state.stack.is_empty()
        {
            let mean = |i: usize| total[i] / visits[i].max(1) as f64;
            let pass = mean(best);
            let creature_cast = |a: &GameAction| match a {
                GameAction::CastSpell { card_id, .. } => state.players[seat]
                    .hand
                    .iter()
                    .find(|c| c.id == *card_id)
                    .is_some_and(|c| c.definition.card_types.contains(&crate::card::CardType::Creature)),
                _ => false,
            };
            if let Some(cast) = (0..n)
                .filter(|&i| visits[i] != u32::MAX && visits[i] > 0 && creature_cast(&candidates[i]))
                .filter(|&i| mean(i) >= pass - CAST_TIE)
                .max_by(|&a, &b| mean(a).partial_cmp(&mean(b)).unwrap_or(std::cmp::Ordering::Equal))
            {
                best = cast;
            }
        }
        super::game_record::searched(
            seat,
            best,
            candidates.iter().enumerate().map(|(i, a)| match visits[i] {
                u32::MAX | 0 => (a, 0, f64::NAN),
                n => (a, n, total[i] / n as f64),
            }),
        );
        // `CRAB_MCTS_ROOT=1`: every root decision's arms on stderr — visits,
        // mean reward, the card each names — for reading why one replayed
        // game passed where it might have cast.
        if root_log() {
            let mut line = format!("mcts-root T{} {:?} p{seat} pick {best}:", state.turn_number, state.step);
            for (i, a) in candidates.iter().enumerate() {
                let name = match a {
                    GameAction::CastSpell { card_id, .. }
                    | GameAction::ActivateAbility { card_id, .. }
                    | GameAction::PlayLand(card_id) => {
                        state.find_card_anywhere(*card_id).map_or("?", |c| c.definition.name)
                    }
                    GameAction::PassPriority => "pass",
                    _ => "other",
                };
                let (v, m) = if visits[i] == u32::MAX { (0, f64::NAN) } else { (visits[i], total[i] / visits[i].max(1) as f64) };
                line += &format!(" | {i} {name} n{v} {m:.3}");
            }
            eprintln!("{line}");
        }
        // Record the root decision with the search's per-arm means, so a
        // policy target distils what the search concluded; without it the
        // recorder only sees the heuristic fallback's picks. Rejected arms
        // are parked at NEG_INFINITY and dropped with their candidates.
        if super::decision_capture::enabled() {
            let means: Vec<f32> = (0..n)
                .map(|i| {
                    if visits[i] == u32::MAX {
                        f32::NEG_INFINITY
                    } else {
                        (total[i] / visits[i].max(1) as f64) as f32
                    }
                })
                .collect();
            // Parked arms report zero rollouts; they are dropped with
            // their candidates in the capture remap regardless.
            let counts: Vec<u32> =
                visits.iter().map(|&v| if v == u32::MAX { 0 } else { v }).collect();
            super::decision_capture::maybe_valued(
                state,
                seat,
                &candidates,
                best,
                Some(&means),
                false,
                Some(&counts),
            );
        }
        candidates.into_iter().nth(best).unwrap_or(GameAction::PassPriority)
    }

    /// The UCB1 allocation loop: spend rollouts from `done` up to
    /// `hard_max`, one arm per rollout, and return the new `done`. Past
    /// `base` (the close-call extension) a rollout is only spent while the
    /// top two means are within `close_margin`. Shared by the serial search
    /// and each root-parallel worker; the body is the measured shape.
    #[allow(clippy::too_many_arguments)]
    fn ucb1_spend(
        &self,
        state: &GameState,
        seat: usize,
        candidates: &[GameAction],
        priors: &[f64],
        visits: &mut [u32],
        total: &mut [f64],
        mut done: u32,
        base: u32,
        hard_max: u32,
    ) -> u32 {
        let n = visits.len();
        while done < hard_max {
            if past_deadline() {
                break;
            }
            let parent = done.max(1) as f64;
            if done >= base {
                // Extension phase: only a still-close call earns more
                // budget; separation is the stop.
                match top_two_means(visits, total) {
                    Some((m1, m2)) if m1 - m2 < self.cfg.close_margin => {}
                    _ => break,
                }
            } else if (self.cfg.early_stop
                && done >= (n as u32).saturating_add(base / 4)
                && leader_decided(visits, total, parent, self.cfg.exploration))
                || (self.cfg.stop_margin > 0.0
                    && done >= base / 2
                    && decided_by_margin(visits, total, None, self.cfg.stop_margin, self.cfg.stop_min_visits))
            {
                break;
            }
            if done.is_multiple_of(16) && !report_progress(candidates, visits, total, done, base) {
                break;
            }
            let Some(i) = pick_arm(
                visits,
                total,
                priors,
                parent,
                self.cfg.exploration,
                self.cfg.prior_weight,
            ) else {
                break;
            };
            let mut g = {
                let _t = timing::lap(&timing::CLONE_NS);
                state.clone()
            };
            let rooted = {
                let _t = timing::lap(&timing::ROOT_NS);
                g.perform_action(candidates[i].clone())
            };
            if rooted.is_err() {
                visits[i] = u32::MAX;
                continue;
            }
            total[i] += self.rollout(g, seat);
            visits[i] += 1;
            done += 1;
        }
        done
    }

    /// One root-parallel worker: `chunk` further rollouts, allocated by
    /// UCB1 against *its own* copy of the seeded statistics. The copy is
    /// what makes the merge a sum of deltas — see [`Self::parallel_spend`].
    #[allow(clippy::too_many_arguments)]
    fn worker_chunk(
        &self,
        state: &GameState,
        seat: usize,
        candidates: &[GameAction],
        priors: &[f64],
        seed_visits: &[u32],
        seed_total: &[f64],
        done: u32,
        chunk: u32,
    ) -> (Vec<u32>, Vec<f64>) {
        let mut visits = seed_visits.to_vec();
        let mut total = seed_total.to_vec();
        // `base == hard_max` locally: the close-call extension belongs to
        // the merged search and runs after the join.
        let stop = done + chunk;
        self.ucb1_spend(state, seat, candidates, priors, &mut visits, &mut total, done, stop, stop);
        (visits, total)
    }

    /// The base budget spent by `search_threads` independent UCB1
    /// continuations off the seeded statistics, summed back into
    /// `visits`/`total`. Returns `base`: a worker that stopped early
    /// (`early_stop`) leaves rollouts unspent on purpose, as the serial loop
    /// does.
    ///
    /// Each worker starts from a copy of the seeded arrays and its delta is
    /// merged back. Root-parked arms (`u32::MAX`) stay parked: `perform_action`
    /// on a clone is deterministic, so every worker parks the same set.
    /// Scoped threads, not a pool: spawn is under a percent of a worker's
    /// job. Each worker gets the engine's 32 MB stack explicitly, because
    /// `RUST_MIN_STACK` only reaches processes cargo launched.
    #[allow(clippy::too_many_arguments)]
    fn parallel_spend(
        &self,
        state: &GameState,
        seat: usize,
        candidates: &[GameAction],
        priors: &[f64],
        visits: &mut [u32],
        total: &mut [f64],
        done: u32,
        base: u32,
    ) -> u32 {
        let budget = base.saturating_sub(done);
        // One rollout per worker at least; a budget thinner than the thread
        // count is the serial loop's job, not a reason to spawn.
        let workers = self.cfg.search_threads.min(budget as usize);
        if workers < 2 {
            return done;
        }
        let seed_visits: Vec<u32> = visits.to_vec();
        let seed_total: Vec<f64> = total.to_vec();
        let per = budget / workers as u32;
        let extra = budget % workers as u32;
        let results: Vec<(Vec<u32>, Vec<f64>)> = std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            // Chunks whose thread could not be spawned run here, keeping the
            // budget exact rather than silently short.
            let mut inline: Vec<(Vec<u32>, Vec<f64>)> = Vec::new();
            let (seeded_v, seeded_t) = (seed_visits.as_slice(), seed_total.as_slice());
            for w in 0..workers {
                let chunk = per + u32::from((w as u32) < extra);
                // A pinned search hands each worker a stream of its own,
                // drawn in worker order, so the split budget replays too.
                let pin = search_draw();
                let deadline = DEADLINE.with(|d| d.get());
                // Every capture is `Copy` (shared references and a few
                // numbers), so the closure is too and the fallback below
                // can still call it after `spawn_scoped` took it — on this
                // thread, which is why the pin restores what it replaced.
                let run = move || {
                    let _pin = pin.map(PinnedStreams::install);
                    let _deadline = DeadlineGuard::install(deadline);
                    self.worker_chunk(
                        state, seat, candidates, priors, seeded_v, seeded_t, done, chunk,
                    )
                };
                let builder = std::thread::Builder::new().stack_size(WORKER_STACK_BYTES);
                match builder.spawn_scoped(scope, run) {
                    Ok(h) => handles.push(h),
                    Err(_) => inline.push(run()),
                }
            }
            handles
                .into_iter()
                // A rollout that panics is an engine bug, and the serial
                // path propagates it. Keep that: re-raise on this thread
                // rather than averaging in a worker that died.
                .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .chain(inline)
                .collect()
        });
        for (v, t) in results {
            for i in 0..visits.len() {
                if visits[i] == u32::MAX {
                    continue;
                }
                // A worker can only park an arm the seeding pass accepted if
                // `perform_action` stopped being a function of (state,
                // action), and then `v[i] - seed_visits[i]` wraps and every
                // mean is garbage. Assert in the suite; drop the worker's
                // contribution in the field.
                debug_assert_ne!(
                    v[i],
                    u32::MAX,
                    "worker parked arm {i}, which the seeding pass rooted from the same state",
                );
                if v[i] == u32::MAX {
                    continue;
                }
                visits[i] += v[i] - seed_visits[i];
                total[i] += t[i] - seed_total[i];
            }
        }
        base
    }

    /// The action-gap audit's probe (`server::action_gap`): the mean of `n`
    /// rollouts after each of `actions`, every arm the same `n` — the
    /// search's own rollout and reward, at a budget and over a menu it
    /// never has. `None` for an action the engine rejects.
    ///
    /// A combat declaration is followed by passes until its step is over:
    /// the rollout's fresh bots carry no "already declared" latch and would
    /// re-declare (see `puzzle::playout_bots`).
    pub fn probe_actions(&self, state: &GameState, seat: usize, actions: &[GameAction], n: u32) -> Vec<Option<f64>> {
        actions
            .iter()
            .map(|a| {
                let mut root = state.clone();
                root.perform_action(a.clone()).ok()?;
                if matches!(a, GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_)) {
                    let step = root.step;
                    let mut fuel = 32;
                    while fuel > 0 && root.step == step && !root.is_game_over() {
                        fuel -= 1;
                        if root.perform_action(GameAction::PassPriority).is_err() {
                            break;
                        }
                    }
                }
                Some((0..n.max(1)).map(|_| self.rollout(root.clone(), seat)).sum::<f64>() / n.max(1) as f64)
            })
            .collect()
    }

    /// Every rollout's reward after each of `actions`, rollout `k` of every
    /// action under [`PinnedStreams`] seeded `seeds[k]` (common random
    /// numbers: same redeal, library order and jitter, so the k-th rewards
    /// differ by the arms, not the deal). Each rollout is
    /// [`Self::arm_rollout`]. `None` for a rejected action. Diagnostic
    /// (`bot_puzzles --crn-census`).
    pub fn probe_actions_crn(&self, state: &GameState, seat: usize, actions: &[GameAction], seeds: &[u64]) -> Vec<Option<Vec<f64>>> {
        actions
            .iter()
            .map(|a| {
                seeds
                    .iter()
                    .map(|&s| {
                        let _pin = PinnedStreams::install(s);
                        self.arm_rollout(state, seat, a, false, 0).map(|l| self.score_leaf(&l, seat))
                    })
                    .collect()
            })
            .collect()
    }

    /// Phase 4: a decision in one of [`MctsConfig::menu_windows`], searched
    /// over its complete move list. `None` hands the decision on (window
    /// off, nothing to decide, a forced move).
    fn menu_window(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        use super::decision_menu::Kind;
        // `deadline_ms` reaches the menu search too; `prior_search` checks it
        // between halving rounds (before 2026-11-23 only `search` did, so a
        // `+dlN` menu pilot ran uncapped).
        let _deadline = DeadlineGuard::install(
            (self.cfg.deadline_ms > 0)
                .then(|| web_time::Instant::now() + std::time::Duration::from_millis(self.cfg.deadline_ms as u64)),
        );
        // The window from the state, before the list is built: every
        // decision in a window this pilot does not search (the client's
        // instant windows and prompts, ~200 a game) used to build the whole
        // list and drop it at the mask check below. Same classes as the
        // `window` match below (`menu_class` mirrors `menu_with`'s kind).
        let early_window = {
            use super::decision_menu::MenuClass;
            let here = combat_step_of(state);
            let window = match super::decision_menu::menu_class(state, seat)? {
                MenuClass::Prompt => MENU_PROMPT,
                MenuClass::Declare if self.menu_declared != Some(here) => MENU_COMBAT,
                _ if state.on_active_team(seat)
                    && state.stack.is_empty()
                    && matches!(state.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain) =>
                {
                    MENU_MAIN
                }
                _ => MENU_INSTANT,
            };
            if self.cfg.menu_windows & window == 0
                && !(self.cfg.policy_prompts && window == MENU_PROMPT)
                && !(window == MENU_INSTANT && self.cfg.reply_margin >= 0.0 && reply_due(state, seat))
            {
                return None;
            }
            window
        };
        // A reply window ([`MctsConfig::reply_margin`]), searched on its own.
        let replying = early_window == MENU_INSTANT && self.cfg.menu_windows & MENU_INSTANT == 0;
        let keying = self.keying();
        let key = |a: &GameAction| super::decision_menu::key_with(state, seat, a, keying);
        let mut m = super::decision_menu::menu_with(state, seat, &self.cfg.weights, keying)?;
        let here = combat_step_of(state);
        let declaring = matches!(m.kind, Kind::Attack | Kind::Block);
        let attacking = m.kind == Kind::Attack;
        if declaring && self.menu_declared == Some(here) {
            m.moves.retain(|a| !is_declaration(a));
            m.kind = Kind::Priority;
        }
        // The window still waits for its declaration.
        let open = matches!(m.kind, Kind::Attack | Kind::Block);
        if self.cfg.menu_declare_fix && open && m.moves.iter().any(is_declaration) {
            // The empty declaration is on the list; a pass beside it is the
            // same move priced differently (see `menu_declare_fix`) — and
            // without priority it is the opponent's pass. It stays only as
            // "let my spell resolve first".
            if state.player_with_priority() != seat || state.stack.is_empty() {
                m.moves.retain(|a| !matches!(a, GameAction::PassPriority));
            }
            if self.cfg.declare_only || self.menu_predeclared.is_some_and(|(k, n)| k == here && n >= MENU_PREDECLARE_CAP) {
                m.moves.retain(is_declaration);
            }
        }
        // The scored bot's final guards on the menu too: the fan-out aims
        // every move at every target, X and mode, and a menu pick never
        // passes ScoredBot's final step (Tomik, Orzhov Lawmage gave the
        // opponent's creature flying in an FRA client game, 2026-12-07).
        // Rewrites can collide (a stray target dropped), so dedup.
        let settled: Vec<Option<GameAction>> = if self.cfg.search_guards {
            m.moves.iter().map(|a| super::bot::settle_search_action(state, seat, a, &self.cfg.weights)).collect()
        } else {
            // The control: the menu's filters before ce2a5dab2.
            let w = &self.cfg.weights;
            let old = |a: &GameAction| {
                !(w.hold_removal && super::bot::wasted_removal(state, seat, a))
                    && !(w.rating_fixes & super::bot::RF_POLARITY != 0 && super::bot::rf_polarity_misaimed(state, seat, a))
            };
            m.moves.iter().map(|a| old(a).then(|| a.clone())).collect()
        };
        if settled.iter().any(Option::is_some) {
            let mut kept: Vec<GameAction> = Vec::with_capacity(settled.len());
            for a in settled.into_iter().flatten() {
                if !kept.contains(&a) {
                    kept.push(a);
                }
            }
            m.moves = kept;
        }
        let window = match m.kind {
            Kind::Attack | Kind::Block => MENU_COMBAT,
            Kind::Prompt(_) => MENU_PROMPT,
            Kind::Priority
                if state.on_active_team(seat)
                    && state.stack.is_empty()
                    && matches!(state.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain) =>
            {
                MENU_MAIN
            }
            Kind::Priority => MENU_INSTANT,
        };
        debug_assert_eq!(early_window, window, "menu_class disagrees with the built menu's window");
        if self.cfg.policy_prompts && window == MENU_PROMPT && self.policy_prompted.0 != state.turn_number {
            self.policy_prompted = (state.turn_number, 0);
        }
        if self.cfg.policy_prompts
            && window == MENU_PROMPT
            && self.cfg.menu_windows & window == 0
            && m.moves.len() >= 2
            && self.policy_prompted.1 < POLICY_PROMPT_CAP
            && let Some((a, _, _)) = super::policy_pilot::scored_moves(state, seat, &m, self.cfg.policy_slot)
                .into_iter()
                .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        {
            search_census::add(15, 1);
            self.policy_prompted.1 += 1;
            if self.policy_prompted.1 == POLICY_PROMPT_CAP && std::env::var_os("CRAB_PP_TRACE").is_some() {
                eprintln!("policy prompts: cap hit on turn {} at {:?} ({} moves), answered {a:?}", state.turn_number, m.kind, m.moves.len());
            }
            return Some(a);
        }
        if (self.cfg.menu_windows & window == 0 && !replying) || m.moves.len() < 2 {
            return None;
        }
        // The anchor: what the heuristic would declare here, asked of a
        // fresh bot so the fallback's own step latches are untouched.
        // A defender asked before priority reaches it gets its block
        // straight from the picker; a pass is not an anchor.
        // A reply is measured against what this pilot plays without the
        // search, the scored bot on the net leaf.
        let anchor_weights =
            if self.cfg.menu_anchor_material && !replying { EvalWeights { net_slot: 0, ..self.cfg.weights } } else { self.cfg.weights };
        let instant_anchor = replying || (self.cfg.menu_instant_anchor && window == MENU_INSTANT);
        let full_margin = if replying { self.cfg.reply_margin } else { self.cfg.menu_anchor };
        // `verify` asks for the rule bot's move in main phases too, a pass
        // included; no margin holds the pick to it there.
        let checked_main = self.cfg.verify > 0 && window == MENU_MAIN && !replying;
        let anchor_key: Option<String> = ((self.cfg.menu_anchor >= 0.0 && (open || instant_anchor)) || checked_main)
            .then(|| match HeuristicBot::with_weights(anchor_weights).next_action(state, seat) {
                // `declare_only`: the rule's block, not the spell it would
                // cast first.
                a if self.cfg.declare_only && m.kind == Kind::Block && !a.as_ref().is_some_and(is_declaration) => {
                    Some(super::bot::heuristic_block_declaration(state, seat, &anchor_weights))
                }
                None if m.kind == Kind::Block && !state.on_active_team(seat) => {
                    Some(super::bot::heuristic_block_declaration(state, seat, &anchor_weights))
                }
                a => a,
            })
            .flatten()
            .filter(|a| instant_anchor || checked_main || !matches!(a, GameAction::PassPriority))
            // The fresh bot never saw a declaration this step's search made;
            // outside an open combat window its declaration is a repeat (an
            // empty one leaves `attacking` empty and the engine takes it
            // again — round 88's `-ia` loop).
            .filter(|a| open || !is_declaration(a))
            .filter(|a| !(self.cfg.declare_only && open) || is_declaration(a))
            .and_then(|a| {
                let k = key(&a);
                if !m.moves.iter().any(|x| key(x) == k) {
                    if !state.would_accept(a.clone()) {
                        return None;
                    }
                    m.moves.push(a);
                }
                Some(k)
            });
        let (mut arms, mut logits, mut states, mut noise) = self.menu_arms(state, seat, &m, anchor_key.as_deref());
        if arms.is_empty() {
            return None;
        }
        // The hold arm (`menu_hold_arm`): a pass priced by rollouts that
        // cast nothing more this turn, beside the plain pass, when some arm
        // casts a spell.
        let mut hold: Option<usize> = None;
        // After combat the hold arm is the pass arm (`pass_margin`).
        let after_combat = window == MENU_MAIN && state.step == TurnStep::PostCombatMain;
        if self.cfg.menu_hold_arm
            && !(self.cfg.pass_margin > 0.0 && after_combat)
            && window == MENU_MAIN
            && arms.iter().any(|a| {
                if self.cfg.hold_all_casts { a.is_cast() } else { matches!(a, GameAction::CastSpell { .. }) }
            })
            && m.moves.iter().any(|a| matches!(a, GameAction::PassPriority))
        {
            let prior = arms
                .iter()
                .position(|a| matches!(a, GameAction::PassPriority))
                .map(|i| logits[i])
                .unwrap_or_else(|| logits.iter().copied().fold(f64::INFINITY, f64::min));
            hold = Some(arms.len());
            arms.push(GameAction::PassPriority);
            logits.push(prior);
            // The capture rows and the halving's noise are per arm; the
            // hold arm is a second reading of the pass, so neither carries it.
            states = None;
            if let Some(g) = noise.as_mut() {
                g.push(0.0);
            }
        }
        let rule = anchor_key.as_ref().and_then(|k| arms.iter().position(|a| &key(a) == k));
        let anchor = rule.filter(|_| !checked_main);
        // `hold_carry`: this turn's earlier main window chose to hold.
        let carried = hold.filter(|_| self.cfg.hold_carry > 0.0 && self.menu_held == Some(state.turn_number));
        let mut pick = if carried.is_none() && (arms.len() == 1 || self.confident(&logits)) {
            search_census::add(13, u64::from(open));
            arms[0].clone()
        } else {
            let st = self.prior_search(state, seat, &arms, hold, &logits, noise, anchor.or(carried));
            let q = |i: usize| if st.visits[i] > 0 { st.total[i] / st.visits[i] as f64 } else { f64::NAN };
            // The anchor stands unless the search's pick clears the margin.
            let best = match anchor {
                Some(a) if a != st.best && st.visits[a] > 0 => {
                    let gap = q(st.best) - q(a);
                    let margin = if self.cfg.menu_anchor_rules && !replying {
                        self.anchor_margin(state, seat, (q(st.best), &arms[st.best]), (q(a), &arms[a]))
                    } else if !self.cfg.margin_scaled {
                        full_margin
                    } else if q(st.best) >= CARRY_WIN_NOW || q(a) <= LOSS_BY_TURN_CAP {
                        0.0
                    } else {
                        scaled_margin(full_margin, q(a), q(st.best))
                    };
                    if gap.is_nan() || gap <= margin { a } else { st.best }
                }
                _ => st.best,
            };
            // `verify`: the overruling pick against the rule bot's move, by
            // better players. A tie leaves the search's choice as it was.
            let unchecked = best;
            let best = match rule {
                _ if self.cfg.verify > 0 && self.cfg.verify_top > 0 && !replying => {
                    self.best_checked(state, seat, &arms, hold, &st, rule, best)
                }
                Some(r) if self.cfg.verify > 0 && !replying && st.best != r && (best != r || self.cfg.verify_close) => {
                    match self.overrule_gap(state, seat, &arms, hold, st.best, r) {
                        Some(gap) if gap > 0.0 => st.best,
                        Some(gap) if gap < 0.0 => r,
                        _ => best,
                    }
                }
                _ => best,
            };
            // `hold_margin`: a hold that doesn't clear the best cast arm by
            // the margin gives the pick to that cast.
            let best = match hold {
                Some(h) if best == h && self.cfg.hold_margin > 0.0 && carried.is_none() => (0..arms.len())
                    .filter(|&i| i != h && st.visits[i] > 0 && arms[i].is_cast())
                    .max_by(|&a, &b| q(a).total_cmp(&q(b)))
                    .filter(|&c| q(h) - q(c) <= self.cfg.hold_margin)
                    .unwrap_or(best),
                _ => best,
            };
            // `pass_margin`: only among arms the last round still priced.
            let best = if self.cfg.pass_margin > 0.0 && after_combat && matches!(arms[best], GameAction::PassPriority) {
                let plain = |i: usize| super::bot::casts_plain_permanent(state, seat, &arms[i]);
                over_the_pass(best, &st.visits, &st.total, plain, self.cfg.pass_margin)
            } else {
                best
            };
            // `hold_carry`: the hold stands against a cast that doesn't
            // clear it; a land drop spends nothing the hold keeps. A cast
            // that wins in every rollout is taken: near a won game the
            // means sit within the margin of one another (Bolt to the face
            // 1.000 against a hold at 0.980, `attack_then_bolt_for_lethal`).
            let best = match carried {
                Some(h)
                    if best != h
                        && arms[best].is_cast()
                        && st.visits[h] > 0
                        && q(best) < CARRY_WIN_NOW
                        && q(best) - q(h) <= self.cfg.hold_carry =>
                {
                    (0..arms.len())
                        .filter(|&i| st.visits[i] > 0 && matches!(arms[i], GameAction::PlayLand(_)))
                        .max_by(|&a, &b| q(a).total_cmp(&q(b)))
                        .unwrap_or(h)
                }
                _ => best,
            };
            if self.cfg.hold_carry > 0.0 && hold == Some(best) {
                self.menu_held = Some(state.turn_number);
            }
            if open && search_census::on() {
                let o = if attacking { 4 } else { 8 };
                match anchor {
                    Some(a) if st.visits[a] > 0 => {
                        search_census::add(o, 1);
                        if a == st.best {
                            search_census::add(o + 1, 1);
                        } else if best == a {
                            search_census::add(o + 2, 1);
                            let gap = q(st.best) - q(a);
                            if gap.is_finite() {
                                search_census::add(12, (gap.max(0.0) * 1000.0) as u64);
                            }
                        } else {
                            search_census::add(o + 3, 1);
                        }
                    }
                    _ => search_census::add(14, 1),
                }
            }
            watch::saw(|| SearchedSpot {
                arms: arms.clone(),
                hold,
                rule,
                visits: st.visits.clone(),
                means: (0..arms.len()).map(q).collect(),
                search: st.best,
                unchecked,
                pick: best,
            });
            super::game_record::searched(seat, best, (0..arms.len()).map(|i| (&arms[i], st.visits[i], q(i))));
            // `CRAB_MCTS_ROOT=1`: the menu search's arms on stderr — prior
            // logit, Gumbel draw, rollouts, mean reward — and its pick.
            if root_log() {
                let mut line = format!(
                    "menu-root T{} {:?} p{seat} {:?} ({} moves) anchor {} search {} pick {best}:",
                    state.turn_number,
                    state.step,
                    m.kind,
                    m.moves.len(),
                    anchor.map_or("-".to_string(), |a| a.to_string()),
                    st.best
                );
                for (i, a) in arms.iter().enumerate() {
                    let tag = if hold == Some(i) { " (hold)" } else { "" };
                    line += &format!("\n    [{i}] logit {:+.2} g {:+.2} n {:>3} q {:.3}  {a:?}{tag}", logits[i], st.noise[i], st.visits[i], q(i));
                }
                eprintln!("{line}");
            }
            if let Some(states) = states
                && super::decision_capture::enabled()
            {
                record_search_target(state, seat, m.kind.index(), &arms, states, &logits, &st, &self.cfg);
            }
            arms[best].clone()
        };
        if after_combat && matches!(pick, GameAction::PassPriority) {
            pick = self.instead_of_the_pass(state, seat).unwrap_or(pick);
        }
        if window == MENU_MAIN
            && matches!(pick, GameAction::PassPriority)
            && let Some(land) = super::bot::play_fixes::land_before_passing(state, seat, &self.cfg.weights)
        {
            pick = land;
        }
        if declaring {
            if !self.cfg.menu_declare_fix {
                self.menu_declared = Some(here);
                self.fallback.note_external_declaration(state, m.kind == Kind::Attack);
            } else if is_declaration(&pick) {
                self.menu_declared = Some(here);
                self.fallback.note_external_declaration(state, attacking);
            } else if open {
                let n = self.menu_predeclared.filter(|(k, _)| *k == here).map_or(0, |(_, n)| n);
                self.menu_predeclared = Some((here, n.saturating_add(1)));
            }
        }
        Some(pick)
    }

    /// What a pass of the second main phase would leave unused: the land
    /// drop ([`MctsConfig::land_on_pass`]), then an idle planeswalker
    /// ([`MctsConfig::walker_on_pass`]).
    fn instead_of_the_pass(&self, state: &GameState, seat: usize) -> Option<GameAction> {
        let w = &self.cfg.weights;
        let land = self.cfg.land_on_pass.then(|| super::bot::land_drop(state, seat, w)).flatten();
        land.or_else(|| self.cfg.walker_on_pass.then(|| super::bot::pick_loyalty_ability(state, seat, w)).flatten())
    }

    /// [`MctsConfig::verify`]: how much better `pick` reads than the rule
    /// bot's move `rule` when both are played out in the same worlds by the
    /// scored bot in every seat. `None` when either has no playout.
    fn overrule_gap(
        &self,
        state: &GameState,
        seat: usize,
        arms: &[GameAction],
        hold: Option<usize>,
        pick: usize,
        rule: usize,
    ) -> Option<f64> {
        let two = [arms[pick].clone(), arms[rule].clone()];
        let means = self.checked_means(state, seat, &two, hold.filter(|&h| h == pick).map(|_| 0));
        let gap = means[0].zip(means[1]).map(|(a, b)| a - b);
        if root_log() {
            eprintln!("overrule T{} {:?} p{seat}: {:?} over {:?} reads {gap:+.3?}", state.turn_number, state.step, two[0], two[1]);
        }
        gap
    }

    /// [`MctsConfig::verify_top`]: the best of the search's top arms and the
    /// rule bot's move, by the check's playouts. `stands`, the pick without
    /// the check, keeps a tie and whatever is within `verify_margin` of it.
    #[allow(clippy::too_many_arguments)]
    fn best_checked(
        &self,
        state: &GameState,
        seat: usize,
        arms: &[GameAction],
        hold: Option<usize>,
        st: &PriorStats,
        rule: Option<usize>,
        stands: usize,
    ) -> usize {
        let mut of = top_arms(&st.visits, &st.total, st.best, rule, self.cfg.verify_top as usize);
        for i in [Some(stands), rule].into_iter().flatten() {
            if !of.contains(&i) {
                of.push(i);
            }
        }
        if of.len() < 2 {
            return stands;
        }
        // The rule bot's pass is a plain one, whichever arm carries it.
        let holding = hold.filter(|&h| rule != Some(h)).and_then(|h| of.iter().position(|&i| i == h));
        let played: Vec<GameAction> = of.iter().map(|&i| arms[i].clone()).collect();
        let means = self.checked_means(state, seat, &played, holding);
        if root_log() {
            eprintln!("check T{} {:?} p{seat}: arms {of:?} read {means:.3?}", state.turn_number, state.step);
        }
        let mean = |i: usize| of.iter().position(|&x| x == i).and_then(|k| means[k]).unwrap_or(f64::NEG_INFINITY);
        let best = of.iter().copied().fold(stands, |best, i| if mean(i) > mean(best) { i } else { best });
        if mean(best) > mean(stands) + self.cfg.verify_margin { best } else { stands }
    }

    /// The mean of each of `moves` over [`MctsConfig::verify`] shared worlds,
    /// the scored bot in every seat; `None` for a move without a playout.
    /// With [`MctsConfig::verify_net`], halfway between that and the net
    /// players' mean. Under a deadline the check has half of it again for
    /// itself, past the search's own; two looks share that.
    fn checked_means(&self, state: &GameState, seat: usize, moves: &[GameAction], hold: Option<usize>) -> Vec<Option<f64>> {
        let ms = self.cfg.deadline_ms / 2;
        if self.cfg.verify_net == 0 {
            return self.judged_means(self.cfg.judge(), self.cfg.verify, ms, state, seat, moves, hold);
        }
        let first = self.judged_means(self.cfg.judge(), self.cfg.verify, ms / 2, state, seat, moves, hold);
        let second = self.judged_means(self.cfg.net_judge(), self.cfg.verify_net, ms / 2, state, seat, moves, hold);
        if root_log() {
            eprintln!("two looks T{} {:?} p{seat}: {first:.3?} and {second:.3?}", state.turn_number, state.step);
        }
        first.into_iter().zip(second).map(|(a, b)| a.zip(b).map(|(a, b)| (a + b) / 2.0)).collect()
    }

    /// The mean of each of `moves` over `worlds` shared worlds played by
    /// `judge`, in `ms` milliseconds where there is a deadline.
    #[allow(clippy::too_many_arguments)]
    fn judged_means(
        &self,
        judge: MctsConfig,
        worlds: u32,
        ms: u32,
        state: &GameState,
        seat: usize,
        moves: &[GameAction],
        hold: Option<usize>,
    ) -> Vec<Option<f64>> {
        use rand::RngExt;
        let judge = MctsBot::new(judge);
        let k = moves.len();
        let base = draw_rng().random::<u64>();
        let jobs: Vec<usize> = (0..worlds).flat_map(|_| 0..k).collect();
        let seeds: Vec<u64> = (0..worlds).flat_map(|w| std::iter::repeat_n(crn_seed(base, w), k)).collect();
        let (mut sum, mut n) = (vec![0.0; k], vec![0u32; k]);
        // Out of time no world starts any more, and half a world is no reading.
        let until = (self.cfg.deadline_ms > 0)
            .then(|| web_time::Instant::now() + std::time::Duration::from_millis(u64::from(ms)));
        let quick = (self.cfg.verify_quick && k == 2).then(|| std::sync::Mutex::new(vec![None; jobs.len()]));
        let check = Check { moves: k, until, quick, settled: false.into() };
        let read = judge.arm_rollouts_seeded(state, seat, moves, hold, &jobs, Some(&seeds), Some(&check));
        let mut played = read.len() / k;
        if let Some(quick) = check.quick {
            played = settled_early(quick.into_inner().unwrap().as_chunks::<2>().0).unwrap_or(played);
        }
        for &(i, r) in &read[..played * k] {
            if let Some(r) = r {
                sum[i] += r;
                n[i] += 1;
            }
        }
        (0..k).map(|i| (n[i] > 0).then(|| sum[i] / f64::from(n[i]))).collect()
    }

    /// How far above the anchor's mean the search's pick has to be under
    /// [`MctsConfig::menu_anchor_rules`].
    fn anchor_margin(&self, state: &GameState, seat: usize, pick: (f64, &GameAction), anchor: (f64, &GameAction)) -> f64 {
        // `win_discount` pays a loss 0.02 a turn it is put off; two turns of
        // that is a move that loses about every rollout.
        let lost = 2.0 * self.cfg.win_discount + 1e-3;
        if pick.0 >= CARRY_WIN_NOW && anchor.0 < CARRY_WIN_NOW {
            0.0
        } else if anchor.0 <= lost {
            self.cfg.menu_anchor.min(0.01)
        } else if super::bot::play_fixes::overrule_needs_more(state, seat, pick.1, anchor.1) {
            self.cfg.menu_anchor.max(0.10)
        } else {
            self.cfg.menu_anchor
        }
    }

    /// A menu window's arms, best-first, with their prior logits; the
    /// candidate states the logits were read from (`None` without a
    /// policy); and, under [`MctsConfig::menu_sample`], the Gumbel noise
    /// that drew them, for the halving to reuse.
    #[allow(clippy::type_complexity)]
    fn menu_arms(
        &self,
        state: &GameState,
        seat: usize,
        m: &super::decision_menu::Menu,
        keep: Option<&str>,
    ) -> (Vec<GameAction>, Vec<f64>, Option<Vec<GameState>>, Option<Vec<f64>>) {
        let k = self.cfg.menu_arms.max(1);
        let cut_menu = (self.cfg.menu_cut > 0 && m.moves.len() > self.cfg.menu_cut)
            .then(|| {
                let keying = self.keying();
                let kept = keep.and_then(|kk| m.moves.iter().position(|a| super::decision_menu::key_with(state, seat, a, keying) == kk));
                super::policy_pilot::cut_menu(state, seat, m, super::net_eval::SLOT_POLICY_B, self.cfg.menu_cut, kept)
            })
            .flatten();
        search_census::add(3, u64::from(cut_menu.is_some()));
        let full = m.moves.len();
        let m = cut_menu.as_ref().unwrap_or(m);
        let threads = if self.cfg.menu_threads > 0 { self.cfg.menu_threads } else { self.cfg.search_threads };
        let mut scored = super::policy_pilot::scored_moves_on(state, seat, m, self.cfg.policy_slot, threads);
        search_census::add(0, 1);
        search_census::add(1, full as u64);
        search_census::add(2, scored.len() as u64);
        if scored.is_empty() {
            let (mut arms, logits) = super::policy_pilot::ranked_arms(state, seat, m, self.cfg.policy_slot, k);
            let key = |a: &GameAction| super::decision_menu::key_with(state, seat, a, self.keying());
            if let Some(keep) = keep
                && !arms.iter().any(|a| key(a) == keep)
                && let Some(a) = m.moves.iter().find(|a| key(a) == keep)
                && let Some(last) = arms.last_mut()
            {
                *last = a.clone();
            }
            return (arms, logits, None, None);
        }
        let noise: Option<Vec<f64>> = self.cfg.menu_sample.then(|| {
            let mut r = draw_rng();
            (0..scored.len()).map(|_| gumbel_noise(&mut r)).collect()
        });
        let mut order: Vec<usize> = (0..scored.len()).collect();
        let key = |i: usize| scored[i].1 + noise.as_ref().map_or(0.0, |g| g[i]);
        order.sort_by(|&a, &b| key(b).partial_cmp(&key(a)).unwrap_or(std::cmp::Ordering::Equal));
        order.truncate(k);
        if self.cfg.weights.fixes(super::bot::play_fixes::MENU_SLOTS) {
            let moves: Vec<&GameAction> = scored.iter().map(|(a, ..)| a).collect();
            let kept = keep.and_then(|kk| {
                moves.iter().position(|a| super::decision_menu::key_with(state, seat, a, self.keying()) == kk)
            });
            hold_menu_slots(state, seat, &moves, &|i| key(i), kept, &mut order);
        }
        // The anchor (`MctsConfig::menu_anchor`) takes the last slot when
        // the policy ranked it out.
        if let Some(keep) = keep
            && let Some(i) = (0..scored.len())
                .find(|&i| super::decision_menu::key_with(state, seat, &scored[i].0, self.keying()) == keep)
            && !order.contains(&i)
            && let Some(last) = order.last_mut()
        {
            *last = i;
        }
        if self.cfg.reserve_attacks {
            let kept = keep.and_then(|kk| {
                order
                    .iter()
                    .copied()
                    .find(|&i| super::decision_menu::key_with(state, seat, &scored[i].0, self.keying()) == kk)
            });
            let moves: Vec<(&GameAction, f64)> = scored.iter().map(|(a, l, _)| (a, *l)).collect();
            reserve_attack_arms(&mut order, &moves, kept);
        }
        let noise = noise.map(|g| order.iter().map(|&i| g[i]).collect());
        let mut slots: Vec<Option<(GameAction, f64, GameState)>> = scored.drain(..).map(Some).collect();
        let (mut arms, mut logits, mut states) = (Vec::new(), Vec::new(), Vec::new());
        for i in order {
            let (a, l, st) = slots[i].take().expect("each index once");
            arms.push(a);
            logits.push(l);
            states.push(st);
        }
        (arms, logits, Some(states), noise)
    }

    /// The policy's favourite holds `menu_confident` of the softmax.
    fn confident(&self, logits: &[f64]) -> bool {
        if self.cfg.menu_confident > 1.0 {
            return false;
        }
        let m = logits.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let z: f64 = logits.iter().map(|l| (l - m).exp()).sum();
        1.0 / z >= self.cfg.menu_confident
    }

    /// [`gumbel_search`](Self::gumbel_search) over given arms and prior
    /// logits (arms ranked best-first). Each rollout redeals the hidden
    /// zones *before* the arm is applied, so an answer that draws at once
    /// ("you may draw") cannot read the real top card; a declaration arm is
    /// stepped past its declaration window first, as in `probe_actions`.
    /// `noise` is the arms' Gumbel draw when the caller sampled them with it
    /// ([`MctsConfig::menu_sample`]); `None` draws it here.
    #[allow(clippy::too_many_arguments)]
    fn prior_search(
        &self,
        state: &GameState,
        seat: usize,
        arms: &[GameAction],
        hold: Option<usize>,
        logits: &[f64],
        noise: Option<Vec<f64>>,
        keep: Option<usize>,
    ) -> PriorStats {
        let n = arms.len();
        timing::count(&timing::DECISIONS, 1);
        let noise: Vec<f64> = if self.cfg.menu_no_noise {
            vec![0.0; n]
        } else {
            noise.unwrap_or_else(|| {
                let mut r = draw_rng();
                (0..n).map(|_| gumbel_noise(&mut r)).collect()
            })
        };
        let mut live: Vec<usize> = (0..n).collect();
        let mut visits = vec![0u32; n];
        let mut total = vec![0.0f64; n];
        let mut dead = vec![false; n];
        let census = super::net_eval::ensemble_census::on();
        if census {
            ENSEMBLE_ALT.with(|a| a.borrow_mut().clear());
        }
        let crn_base: Option<u64> = self.cfg.menu_crn.then(|| {
            use rand::RngExt;
            draw_rng().random::<u64>()
        });
        // The last round's arms (`menu_survivor_pick`).
        let mut finalists: Vec<usize> = Vec::new();
        for (round, (m, per_arm)) in sequential_halving_plan(n, self.cfg.iterations).into_iter().enumerate() {
            // `deadline_ms`: stop at a round boundary, so the arms compared
            // last were compared on equal rollouts.
            if round > 0 && past_deadline() {
                break;
            }
            let sig = completed_sigma(&visits, &total, self.cfg.gumbel_c_visit, self.cfg.gumbel_c_scale);
            live.retain(|&i| !dead[i]);
            if live.is_empty() {
                break;
            }
            live.sort_by(|&a, &b| {
                (noise[b] + logits[b] + sig[b]).partial_cmp(&(noise[a] + logits[a] + sig[a])).unwrap_or(std::cmp::Ordering::Equal)
            });
            live.truncate(m);
            // The anchor arm is priced through every round: the margin it
            // is held to is read against its final mean.
            if let Some(a) = keep
                && !dead[a]
                && !live.contains(&a)
                && let Some(last) = live.last_mut()
            {
                *last = a;
            }
            // A halving round's rollouts are independent of one another, so
            // `search_threads` splits them across workers with nothing about
            // the schedule changed — the same arms, the same counts.
            let jobs: Vec<usize> = live.iter().flat_map(|&i| std::iter::repeat_n(i, per_arm as usize)).collect();
            // Under `menu_crn` an arm's k-th rollout (k counted over the
            // whole search) gets the decision's k-th seed, so every live
            // arm of a round reads the same deals.
            let seeds: Option<Vec<u64>> = crn_base.map(|base| {
                live.iter()
                    .flat_map(|&i| {
                        let v = visits[i];
                        (0..per_arm).map(move |t| crn_seed(base, v + t))
                    })
                    .collect()
            });
            for (i, r) in self.arm_rollouts_seeded(state, seat, arms, hold, &jobs, seeds.as_deref(), None) {
                match r {
                    Some(r) => {
                        total[i] += r;
                        visits[i] += 1;
                    }
                    None => dead[i] |= visits[i] == 0,
                }
            }
            finalists.clone_from(&live);
            let spent: u32 = visits.iter().sum();
            if !report_progress(arms, &visits, &total, spent, self.cfg.iterations) {
                break;
            }
            // `stop_margin`: this round's arms are already separated.
            if self.cfg.stop_margin > 0.0
                && keep.is_none()
                && decided_by_margin(&visits, &total, Some(&live), self.cfg.stop_margin, self.cfg.stop_min_visits)
            {
                break;
            }
        }
        let sig = completed_sigma(&visits, &total, self.cfg.gumbel_c_visit, self.cfg.gumbel_c_scale);
        let survivors = self.cfg.menu_survivor_pick && finalists.iter().any(|&i| visits[i] > 0);
        let best = (0..n)
            .filter(|&i| visits[i] > 0 && (!survivors || finalists.contains(&i)))
            .max_by(|&a, &b| {
                (noise[a] + logits[a] + sig[a]).partial_cmp(&(noise[b] + logits[b] + sig[b])).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(0);
        if census {
            // PERF "(V9)": the same rule over the one-member totals.
            let mut alt_total = vec![0.0f64; n];
            for (i, r) in ENSEMBLE_ALT.with(|a| std::mem::take(&mut *a.borrow_mut())) {
                if let Some(r) = r {
                    alt_total[i] += r;
                }
            }
            let alt_sig = completed_sigma(&visits, &alt_total, self.cfg.gumbel_c_visit, self.cfg.gumbel_c_scale);
            let alt_best = (0..n)
                .filter(|&i| visits[i] > 0 && (!survivors || finalists.contains(&i)))
                .max_by(|&a, &b| {
                    (noise[a] + logits[a] + alt_sig[a])
                        .partial_cmp(&(noise[b] + logits[b] + alt_sig[b]))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0);
            if visits.iter().filter(|&&v| v > 0).count() > 1 {
                super::net_eval::ensemble_census::decision(alt_best != best);
            }
        }
        PriorStats { best, visits, total, dead, noise }
    }

    /// One rollout per entry of `jobs` (an arm index), `None` where the
    /// engine refused the arm, in job order. Workers (`menu_threads`, else
    /// `search_threads`) pull jobs one at a time off a shared counter, so a
    /// round lasts about as long as its average rollout, not as long as its
    /// slowest fixed chunk (2026-12-12 audit: rollout lengths vary with early
    /// game-overs). Each job runs under its own pinned seed: `seeds[j]` (one
    /// per job, the common-random-numbers path), else, when the decision is
    /// pinned, one draw off the search stream split per job (`crn_seed`), so
    /// a pinned reply no longer depends on the worker count. Unpinned, jobs
    /// draw from their thread's own streams. The jobs a `check` leaves out are
    /// missing from the end of the list.
    #[allow(clippy::too_many_arguments)]
    fn arm_rollouts_seeded(
        &self,
        state: &GameState,
        seat: usize,
        arms: &[GameAction],
        hold: Option<usize>,
        jobs: &[usize],
        seeds: Option<&[u64]>,
        check: Option<&Check>,
    ) -> Vec<(usize, Option<f64>)> {
        let base = if seeds.is_none() { search_draw() } else { None };
        let census = super::net_eval::ensemble_census::on();
        let play = |j: usize| {
            let i = jobs[j];
            let pin = seeds.map(|s| s[j]).or_else(|| base.map(|b| crn_seed(b, j as u32)));
            let _pin = pin.map(PinnedStreams::install);
            self.arm_rollout(state, seat, &arms[i], hold == Some(i), j / arms.len())
        };
        let score = |j: usize, leaf: Option<Leaf>| {
            let i = jobs[j];
            if census {
                super::net_eval::ensemble_census::take();
            }
            let r = leaf.map(|l| self.score_leaf(&l, seat));
            if census {
                // PERF "(V9)": the same reward read off one member, rotated
                // by the rollout's ordinal among its arm's jobs this round.
                let members = super::net_eval::ensemble_census::take();
                let alt = r.map(|r| {
                    if members.is_empty() {
                        return r;
                    }
                    let k = jobs[..j].iter().filter(|&&x| x == i).count() % members.len();
                    let mean = members.iter().sum::<f32>() as f64 / members.len() as f64;
                    r + members[k] as f64 - mean
                });
                return (i, r, alt);
            }
            (i, r, None)
        };
        let threads = if self.cfg.menu_threads > 0 { self.cfg.menu_threads } else { self.cfg.search_threads };
        let workers = threads.min(jobs.len()).max(1);
        // Playouts run first and their ends are read together, `LEAF_BATCH`
        // at a time: the net's weights then load once a batch (PERF `(-395)`).
        // A check that may stop early needs its first worlds read sooner.
        let batch = if check.is_some_and(|c| c.quick.is_some()) { (LEAF_BATCH / workers).max(1) } else { LEAF_BATCH };
        let run = |next: &mut dyn FnMut() -> Option<usize>| {
            let mut out = Vec::new();
            loop {
                let ends: Vec<(usize, Option<Leaf>)> =
                    std::iter::from_fn(&mut *next).take(batch).map(|j| (j, play(j))).collect();
                if ends.is_empty() {
                    return out;
                }
                {
                    let _t = timing::lap(&timing::LEAF_NS);
                    let boards = ends.iter().filter_map(|(_, l)| Some(&l.as_ref()?.g));
                    super::net_eval::prime(boards, seat, self.cfg.weights.net_slot);
                }
                let from = out.len();
                out.extend(ends.into_iter().map(|(j, l)| (j, score(j, l))));
                if let Some(check) = check {
                    check.file(out[from..].iter().map(|&(j, (_, r, _))| (j, r)));
                }
            }
        };
        // Hand each job's census reward to the calling thread's accumulator
        // (`ENSEMBLE_ALT`, read back by `prior_search`).
        let split = |all: Vec<(usize, Option<f64>, Option<f64>)>| -> Vec<(usize, Option<f64>)> {
            if census {
                ENSEMBLE_ALT.with(|a| a.borrow_mut().extend(all.iter().map(|&(i, _, alt)| (i, alt))));
            }
            all.into_iter().map(|(i, r, _)| (i, r)).collect()
        };
        let next = std::sync::atomic::AtomicUsize::new(0);
        let pull = || {
            run(&mut || {
                use std::sync::atomic::Ordering::Relaxed;
                // Asked before the job is taken: what is left out is a tail.
                if check.is_some_and(|c| !c.may_start(next.load(Relaxed))) {
                    return None;
                }
                let j = next.fetch_add(1, Relaxed);
                (j < jobs.len()).then_some(j)
            })
        };
        if workers == 1 {
            return split(pull().into_iter().map(|x| x.1).collect());
        }
        // (job, (arm, reward, census reward))
        type Done = (usize, (usize, Option<f64>, Option<f64>));
        let mut done: Vec<Done> = std::thread::scope(|scope| {
            let pull = &pull;
            let handles: Vec<_> = (0..workers)
                .filter_map(|_| std::thread::Builder::new().stack_size(WORKER_STACK_BYTES).spawn_scoped(scope, pull).ok())
                .collect();
            // No worker could start: run every job here.
            let inline = if handles.is_empty() { pull() } else { Vec::new() };
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .chain(inline)
                .collect()
        });
        done.sort_unstable_by_key(|x| x.0);
        split(done.into_iter().map(|x| x.1).collect())
    }

    /// One rollout of `arm`: the hidden zones redealt *before* the arm is
    /// applied, a declaration stepped past its window, then played out.
    fn arm_rollout(&self, state: &GameState, seat: usize, arm: &GameAction, hold: bool, round: usize) -> Option<Leaf> {
        let mut g = state.clone();
        self.determinise(&mut g, seat, &mut draw_rng());
        // A spell or ability played while `seat`'s declaration is still due
        // (`menu_declare_fix`): resolve it first, or the rollout's heuristic
        // declares with it still on the stack and the flash blocker / kill
        // is priced as if it had not happened.
        let settle = self.cfg.menu_declare_fix
            && !matches!(arm, GameAction::PassPriority)
            && !is_declaration(arm)
            && declaration_due(&g, seat);
        g.perform_action(arm.clone()).ok()?;
        if is_declaration(arm) {
            let step = g.step;
            let mut fuel = 32;
            while fuel > 0 && g.step == step && !g.is_game_over() {
                fuel -= 1;
                if g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        } else if settle {
            let step = g.step;
            let mut fuel = 32;
            while fuel > 0 && !g.stack.is_empty() && g.step == step && g.pending_decision.is_none() && !g.is_game_over() {
                fuel -= 1;
                if g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        }
        if rollout_log() {
            eprintln!("arm-rollout {arm:?}{}", if hold { " (hold)" } else { "" });
        }
        Some(self.play_out(g, seat, hold.then_some(state.turn_number), round))
    }

    /// The round-51 fetch arms: search a pending `SearchLibrary` instead of
    /// the heuristic's fixed ranking (the one pending decision whose answer
    /// is a whole card); every other pending decision falls through. `None`
    /// means "not a searched fetch tick".
    fn fetch_search(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        use crate::decision::{Decision, DecisionAnswer};
        let pending = state.pending_decision.as_ref()?;
        if pending.acting_player() != seat || state.is_game_over() {
            return None;
        }
        let Decision::SearchLibrary { candidates, eligible, .. } = &pending.decision else {
            return None;
        };
        let pickable: Vec<(crate::card::CardId, String)> = match eligible {
            Some(ok) => candidates.iter().filter(|(id, _)| ok.contains(id)).cloned().collect(),
            None => candidates.clone(),
        };
        let ranked = super::bot::rank_library_search(state, seat, &pickable, &self.cfg.weights);
        // One legal hit is not a decision.
        if ranked.len() < 2 {
            return None;
        }
        // Four arms, scored a hair apart in the heuristic's order: a tie
        // leaves its pick in front and the sims have to earn the swap, the
        // same convention `target_arms` uses.
        let arms: Vec<(GameAction, i32)> = ranked
            .into_iter()
            .take(4)
            .enumerate()
            .map(|(i, id)| {
                (GameAction::SubmitDecision(DecisionAnswer::Search(Some(id))), -(i as i32))
            })
            .collect();
        Some(self.search(state, seat, arms))
    }

    /// The round-31 combat arms: search the attack/block declaration when it
    /// is this seat's and still pending. `None` means "not a searched combat
    /// tick". Forced declarations for the other side (Master Warcraft) and
    /// every non-declaration tick of the phase stay with the heuristic, via
    /// the shared latch on the fallback bot.
    fn combat_search(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        if state.pending_decision.is_some()
            || state.player_with_priority() != seat
            || state.is_game_over()
        {
            return None;
        }
        let is_active = state.on_active_team(seat);
        let w = self.cfg.weights;

        if state.step == TurnStep::DeclareAttackers
            && is_active
            && state.attack_declarer() == seat
            && self.fallback.declaration_pending(state, true)
        {
            let cands = super::bot::attack_candidates_for_mcts(state, seat, &w);
            self.fallback.note_external_declaration(state, true);
            if cands.len() < 2 {
                let only = cands.into_iter().next().unwrap_or_default();
                return Some(GameAction::DeclareAttackers(only));
            }
            // No cheap prior scores exist for declarations (the heuristic's
            // opinion costs a simulation); every arm starts equal.
            let arms = cands
                .into_iter()
                .map(|a| (GameAction::DeclareAttackers(a), 0))
                .collect();
            return Some(self.search(state, seat, arms));
        }

        if state.step == TurnStep::DeclareBlockers
            && !is_active
            && state.may_declare_blocks(seat)
            && !state.attacking().is_empty()
            && self.fallback.declaration_pending(state, false)
        {
            // Removal before blocks, exactly like the heuristic arm: the
            // declaration should answer the combat that remains after the
            // biggest attacker dies. The latch stays unset so this tick
            // repeats until the removal runs dry.
            if let Some(a) = super::bot::defensive_removal_for_mcts(state, seat, &w) {
                return Some(a);
            }
            let cands = super::bot::block_candidates_for_mcts(state, seat, &w);
            self.fallback.note_external_declaration(state, false);
            if cands.len() < 2 {
                let only = cands.into_iter().next().unwrap_or_default();
                return Some(GameAction::DeclareBlockers(only));
            }
            let arms = cands
                .into_iter()
                .map(|b| (GameAction::DeclareBlockers(b), 0))
                .collect();
            return Some(self.search(state, seat, arms));
        }
        None
    }
}

impl Bot for MctsBot {
    fn rewound(&mut self) {
        self.fallback.rewound();
        self.menu_declared = None;
        self.menu_predeclared = None;
        self.menu_held = None;
    }

    /// Only the player-slot polarity flag: the search's candidates come from
    /// the scored picker, so it self-targets without it, while a search seat
    /// has never carried `smart_tap` (`recommend::play_one_game_traced`'s push).
    fn push_seat_flags(&self, player: &mut crate::player::Player) {
        player.hostile_player_targets = self.cfg.weights.hostile_player_targets;
        player.duel_sinks = self.cfg.weights.duel_sinks;
        player.tap_timing = self.cfg.weights.tap_timing;
        player.color_fixing = self.cfg.weights.color_fixing;
        player.gy_value_picks = self.cfg.weights.rating_fixes & super::bot::RF_GRAVEYARD != 0;
        player.rating_fixes = super::bot::seat_fixes(self.cfg.weights.rating_fixes);
    }

    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        // An honest profile's decision base redeals honestly too.
        let _honest = super::policy_pilot::HonestScope::new(&self.cfg.weights);
        if !timing::enabled() {
            return self.next_action_untimed(state, seat);
        }
        let before = timing::DECISIONS.load(std::sync::atomic::Ordering::Relaxed);
        let t0 = web_time::Instant::now();
        let a = self.next_action_untimed(state, seat);
        // A call that ran a search bumped the decision counter (any thread's
        // search can too, so under a multi-game ladder this over-counts;
        // read latency with `--threads 1`).
        let searched = timing::DECISIONS.load(std::sync::atomic::Ordering::Relaxed) != before;
        timing::latency(t0.elapsed(), searched);
        a
    }
}

impl MctsBot {
    /// [`Self::searched_action`] through the scored bot's final guards: the
    /// plain search's arms and the sink returns never passed them.
    fn next_action_untimed(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        let a = self.searched_action(state, seat)?;
        // Whoever made it: a declaration with nothing else on the list goes
        // to the fallback, and an attack with nothing leaves the state as it
        // was, so the menu would declare again (CR 508.1 is once a combat).
        if is_declaration(&a) {
            self.menu_declared = Some(combat_step_of(state));
        }
        if !self.cfg.search_guards {
            return Some(a);
        }
        Some(super::bot::settle_search_action(state, seat, &a, &self.cfg.weights).unwrap_or(GameAction::PassPriority))
    }

    fn searched_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        if self.cfg.menu_windows != 0
            && let Some(a) = self.menu_window(state, seat)
        {
            return Some(a);
        }
        if self.cfg.search_combat
            && let Some(a) = self.combat_search(state, seat)
        {
            return Some(a);
        }
        if self.cfg.weights.fetch_arms
            && let Some(a) = self.fetch_search(state, seat)
        {
            return Some(a);
        }
        // Only the main-phase play choice is searched; everything else is
        // the heuristic bot's, unchanged.
        let searchable = state.pending_decision.is_none()
            && state.player_with_priority() == seat
            && state.on_active_team(seat)
            && state.stack.is_empty()
            && matches!(state.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain)
            && !state.is_game_over();
        if !searchable {
            return self.fallback.next_action(state, seat);
        }
        let mut candidates = super::bot::main_phase_candidates_for_mcts(state, seat, &self.cfg.weights);
        if candidates.is_empty() {
            return self.fallback.next_action(state, seat);
        }
        // `mcts_land_first`: the land drop is made, not searched. Against
        // "pass" it ties (the rollout after a pass plays the land later), so
        // pass won coin flips and own turns went by with no land played.
        if self.cfg.weights.mcts_land_first
            && let Some((land, _)) = candidates.iter().find(|(a, _)| matches!(a, GameAction::PlayLand(_)))
        {
            return Some(land.clone());
        }
        // Passing is always an option: a search that must spend something
        // will always find a reason to. Score zero — the do-nothing
        // baseline every candidate's score is implicitly measured against.
        candidates.push((GameAction::PassPriority, 0));
        if self.cfg.weights.mcts_sink_arm
            && let Some(a) = super::bot::main_phase_sink_action(state, seat, &self.cfg.weights)
        {
            candidates.push((a, 0));
        }
        let picked = self.search(state, seat, candidates);
        if self.cfg.weights.mcts_pass_sinks
            && matches!(picked, GameAction::PassPriority)
            && let Some(a) = super::bot::main_phase_sink_action(state, seat, &self.cfg.weights)
        {
            return Some(a);
        }
        Some(picked)
    }
}

/// `mcts_cast_ties`: how far below "pass" a creature cast's searched mean
/// may sit and still count as a tie (rewards are win probabilities).
const CAST_TIE: f64 = 0.02;

#[cfg(test)]
mod tests {
    use super::*;

    /// `menu_window` skips the list in windows its pilot does not search
    /// (2026-12-12). That changes no move only if building the list, and
    /// the guards run on it, draw nothing from the pinned jitter and search
    /// streams a fall-through decision then reads. Checked at every
    /// decision of two heuristic sealed games, under the client pilot's
    /// weights; and `menu_class` agrees with the built list's kind.
    #[test]
    fn building_the_menu_draws_from_no_pinned_stream() {
        use super::super::decision_menu::{Keying, Kind, MenuClass, menu_class, menu_with};
        let cfg = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx").expect("the client pilot parses");
        let w = cfg.weights;
        let firsts = |seed: u64| {
            let _pin = PinnedStreams::install(seed);
            (super::super::bot::jitter_below(1 << 30), search_draw())
        };
        let mut checked = 0;
        for seed in [3u64, 8] {
            let build = |k: u64| crate::selfplay::heuristic_sealed_build(&crate::selfplay::sealed_pool(seed ^ k), seed ^ (k << 4));
            let template = crate::selfplay::sealed_game_template(&build(1), &build(2));
            let mut g = super::super::action_gap::start_game(&template, &w, seed);
            let mut bots = [super::super::HeuristicBot::new(), super::super::HeuristicBot::new()];
            for _ in 0..1500 {
                if g.is_game_over() {
                    break;
                }
                for seat in 0..2 {
                    let class = menu_class(&g, seat);
                    let built = {
                        let _pin = PinnedStreams::install(seed ^ 0xABC);
                        let m = menu_with(&g, seat, &w, Keying::PLAIN);
                        if let Some(m) = &m {
                            for a in &m.moves {
                                let _ = super::super::bot::settle_search_action(&g, seat, a, &w);
                            }
                        }
                        let after = (super::super::bot::jitter_below(1 << 30), search_draw());
                        assert_eq!(after, firsts(seed ^ 0xABC), "the menu drew from a pinned stream");
                        m
                    };
                    let kind = built.map(|m| match m.kind {
                        Kind::Prompt(_) => MenuClass::Prompt,
                        Kind::Attack | Kind::Block => MenuClass::Declare,
                        Kind::Priority => MenuClass::Priority,
                    });
                    assert_eq!(class, kind, "turn {} {:?} seat {seat}", g.turn_number, g.step);
                    checked += usize::from(class.is_some());
                }
                let mut acted = false;
                for (seat, bot) in bots.iter_mut().enumerate() {
                    if let Some(a) = super::super::Bot::next_action(bot, &g, seat)
                        && g.perform_action(a).is_ok()
                    {
                        acted = true;
                        break;
                    }
                }
                if !acted && g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        }
        assert!(checked > 100, "only {checked} decisions checked");
    }

    fn creature(name: &'static str, p: i32, t: i32) -> crate::card::CardDefinition {
        crate::card::CardDefinition {
            name,
            card_types: vec![crate::card::CardType::Creature],
            power: p,
            toughness: t,
            ..Default::default()
        }
    }

    /// `mcts_cast_ties`: in our post-combat main with a castable creature and
    /// nothing else to do, the search casts it rather than passing on a tie.
    #[test]
    fn mcts_cast_ties_casts_the_creature_post_combat() {
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..10 {
                g.add_card_to_library(seat, crate::catalog::forest());
            }
        }
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
        }
        let bears = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let mut bot = MctsBot::new(MctsConfig {
            iterations: 16,
            weights: EvalWeights { mcts_cast_ties: true, ..EvalWeights::default() },
            ..MctsConfig::default()
        });
        assert!(
            matches!(super::super::Bot::next_action(&mut bot, &g, 0), Some(GameAction::CastSpell { card_id, .. }) if card_id == bears)
        );
    }

    /// `-pm`: a near-tie between passing and casting goes to the cast; a
    /// clear lead, an arm cut early or a card that can wait does not.
    #[test]
    fn a_near_tie_with_the_pass_goes_to_the_cast() {
        let visits = [40, 40, 6, 40];
        let total = |cast: f64| [20.0, cast * 40.0, 6.0, 19.9];
        let plain = |i: usize| i != 3;
        assert_eq!(over_the_pass(0, &visits, &total(0.48), plain, 0.03), 1, "0.02 behind");
        assert_eq!(over_the_pass(0, &visits, &total(0.45), plain, 0.03), 0, "0.05 behind");
        assert_eq!(over_the_pass(0, &visits, &total(0.48), |_| false, 0.03), 0, "an instant can wait");
    }

    /// `-rw`: the windows it opens, and that the search answers there. The
    /// Counterspell is the only reply; with the default windows the scored
    /// bot decides, so `menu_window` hands the decision on.
    #[test]
    fn a_reply_to_their_spell_is_searched() {
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..10 {
                g.add_card_to_library(seat, crate::catalog::island());
            }
            for _ in 0..6 {
                g.add_card_to_battlefield(seat, if seat == 0 { crate::catalog::island() } else { crate::catalog::forest() });
            }
        }
        let counter = g.add_card_to_hand(0, crate::catalog::counterspell());
        let wurm = g.add_card_to_hand(1, crate::catalog::craw_wurm());
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 1;
        assert!(!reply_due(&g, 0), "an empty stack in their main phase");
        let cast = GameAction::CastSpell { card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).expect("the Wurm");
        assert!(!reply_due(&g, 1), "their own spell");
        g.perform_action(GameAction::PassPriority).expect("they pass priority");
        assert!(reply_due(&g, 0));
        let bot = |reply_margin| MctsBot::new(MctsConfig { iterations: 32, menu_windows: MENU_MAIN | MENU_COMBAT, reply_margin, ..MctsConfig::default() });
        assert_eq!(bot(-1.0).menu_window(&g, 0), None, "off by default");
        let answer = bot(0.0).menu_window(&g, 0);
        assert!(matches!(answer, Some(GameAction::CastSpell { card_id, .. }) if card_id == counter), "{answer:?}");
        // A game record keeps what the search weighed.
        use crate::server::game_record::{GameRecord, Line, load};
        let file = std::env::temp_dir().join(format!("crab-search-line-{}.jsonl", std::process::id()));
        {
            let _record = GameRecord::begin_at(&file, &g, &[]);
            bot(0.0).menu_window(&g, 0);
        }
        let rec = load(&file).expect("the record loads");
        let _ = std::fs::remove_file(&file);
        let [Line::Search { seat: 0, pick, arms }] = &rec.lines[..] else { panic!("{} lines", rec.lines.len()) };
        assert!(matches!(arms[*pick].0, GameAction::CastSpell { card_id, .. } if card_id == counter));
        assert!(arms.iter().all(|(_, n, q)| (*n > 0) == q.is_some_and(|q| (0.0..=1.0).contains(&q))));
        let mut end = g.clone();
        end.stack.clear();
        assert!(!reply_due(&end, 0));
        end.step = TurnStep::End;
        assert!(reply_due(&end, 0) && !reply_due(&end, 1), "their end step, not ours");
    }

    /// `-vf`: two moves are played out in the same worlds, so a move reads the
    /// same against itself, and the one that wins on the spot beats the one
    /// that shoots our own creature, whichever of them the search picked.
    #[test]
    fn the_check_before_overruling_compares_moves_in_shared_worlds() {
        use crate::game::Target;
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..10 {
                g.add_card_to_library(seat, crate::catalog::forest());
            }
        }
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.add_card_to_battlefield(0, crate::catalog::mountain());
        let bolt = g.add_card_to_hand(0, crate::catalog::lightning_bolt());
        g.players[1].life = 3;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let at = |target| GameAction::CastSpell { card_id: bolt, target: Some(target), additional_targets: vec![], mode: None, x_value: None };
        let arms = [at(Target::Player(1)), at(Target::Permanent(bear)), at(Target::Player(1))];
        let mut bot = MctsBot::new(MctsConfig { iterations: 32, menu_windows: MENU_MAIN, verify: 4, verify_close: true, ..MctsConfig::default() });
        let gap = |pick, rule| bot.overrule_gap(&g, 0, &arms, None, pick, rule).expect("both have playouts");
        assert_eq!(gap(0, 2), 0.0);
        assert!(gap(0, 1) > 0.0 && gap(1, 0) < 0.0, "{} {}", gap(0, 1), gap(1, 0));
        // Out of time it still has the first worlds to go by.
        let hasty = MctsBot::new(MctsConfig { deadline_ms: 1, ..bot.cfg });
        assert!(hasty.overrule_gap(&g, 0, &arms, None, 0, 1).is_some_and(|gap| gap > 0.0));
        // Cheaper readers and an early stop see the same here, on any number
        // of threads.
        for (rollout_reader, verify_quick, menu_threads) in
            [(RolloutReader::Member, false, 1), (RolloutReader::Material, true, 1), (RolloutReader::Leaf, true, 3)]
        {
            let cheap = MctsBot::new(MctsConfig { rollout_reader, verify_quick, menu_threads, verify: 16, ..bot.cfg });
            assert_eq!(cheap.overrule_gap(&g, 0, &arms, None, 0, 2), Some(0.0));
            assert!(cheap.overrule_gap(&g, 0, &arms, None, 0, 1).is_some_and(|gap| gap > 0.0));
        }
        // Waiting wins as surely, so only the bad one is ruled out.
        assert!(bot.menu_window(&g, 0).is_some_and(|a| a != arms[1]));
        // `-vt`: the check may take an arm the search ranked behind its pick,
        // and a tie leaves the pick as it was.
        let wide = MctsBot::new(MctsConfig { verify_top: 3, verify_turns: 5, verify_material: true, ..bot.cfg });
        let st = |best| PriorStats { best, visits: vec![4, 9, 4], total: vec![2.0, 9.0, 2.0], dead: vec![false; 3], noise: vec![0.0; 3] };
        assert_eq!(wide.best_checked(&g, 0, &arms, None, &st(1), Some(1), 1), 0);
        assert_eq!(wide.best_checked(&g, 0, &arms, None, &st(2), None, 2), 2);
        let wary = MctsBot::new(MctsConfig { verify_margin: 1.0, ..wide.cfg });
        assert_eq!(wary.best_checked(&g, 0, &arms, None, &st(1), Some(1), 1), 1);
        // `-vn`: a second look by the net's players finds the same winner,
        // halfway between the two reads, and in no time at all as well.
        let both = MctsBot::new(MctsConfig { verify_net: 3, ..wide.cfg });
        assert_eq!(both.best_checked(&g, 0, &arms, None, &st(1), Some(1), 1), 0);
        let two = both.checked_means(&g, 0, &arms, None);
        assert!(two.iter().all(Option::is_some) && two[0] == two[2] && two[0] > two[1], "{two:?}");
        let hasty = MctsBot::new(MctsConfig { deadline_ms: 1, ..both.cfg });
        assert_eq!(hasty.best_checked(&g, 0, &arms, None, &st(1), Some(1), 1), 0);
        // The watcher sees what was searched, and only while it watches.
        let mut wide = wide;
        let (pick, spot) = watch::during(|| wide.menu_window(&g, 0));
        let spot = spot.expect("a searched decision");
        assert_eq!(pick.as_ref(), Some(&spot.arms[spot.pick]));
        assert_eq!((spot.visits.len(), spot.means.len()), (spot.arms.len(), spot.arms.len()));
        assert!(watch::during(|| ()).1.is_none());
    }

    /// The arms the wider check looks at: the pick, then the arms the halving
    /// kept longest, never one without a rollout.
    #[test]
    fn the_wider_check_looks_at_the_pick_and_the_longest_kept_arms() {
        let (visits, total) = ([10, 86, 0, 86, 32], [9.0, 43.0, 0.0, 60.0, 20.0]);
        assert_eq!(top_arms(&visits, &total, 1, None, 3), [1, 3, 4]);
        assert_eq!(top_arms(&visits, &total, 1, Some(3), 3), [1, 4, 0]);
        assert_eq!(top_arms(&visits, &total, 4, None, 1), [4]);
        assert_eq!(top_arms(&visits, &total, 3, Some(3), 9), [3, 1, 4, 0]);
    }

    /// `-vq`: the first 4, 8 or 12 worlds settle a check that is one-sided or
    /// a dead heat, and nothing less does.
    #[test]
    fn a_check_stops_once_its_worlds_have_settled_it() {
        let worlds = |gaps: &[f64]| -> Vec<[Option<f64>; 2]> { gaps.iter().map(|g| [Some(0.5 + g), Some(0.5)]).collect() };
        assert_eq!(settled_early(&worlds(&[0.0; 16])), Some(4), "nothing tells them apart");
        assert_eq!(settled_early(&worlds(&[0.2; 16])), Some(4));
        assert_eq!(settled_early(&worlds(&[0.01; 16])), None, "too close to call");
        let swing: Vec<f64> = (0..16).map(|k| if k < 4 { [0.3, -0.3][k % 2] } else { -0.3 }).collect();
        assert_eq!(settled_early(&worlds(&swing)), Some(12), "four mixed worlds, then all one way");
        assert_eq!(settled_early(&worlds(&[0.2; 4])), None, "the last world is no early stop");
        let mut some = worlds(&[0.2; 16]);
        some[3][1] = None;
        assert_eq!(settled_early(&some), None, "a world not read yet");
    }

    /// `-lp` / `-wp`: what a pass of the second main phase leaves unused.
    #[test]
    fn a_pass_after_combat_still_plays_the_land_and_the_walker() {
        let mut g = crate::game::two_player_game();
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        g.add_card_to_library(0, crate::catalog::island());
        let walker = g.add_card_to_battlefield(0, crate::catalog::jace_beleren());
        let land = g.add_card_to_hand(0, crate::catalog::island());
        let bot = |land_on_pass, walker_on_pass| MctsBot::new(MctsConfig { land_on_pass, walker_on_pass, ..MctsConfig::default() });
        assert_eq!(bot(false, false).instead_of_the_pass(&g, 0), None, "off by default");
        assert_eq!(bot(true, true).instead_of_the_pass(&g, 0), Some(GameAction::PlayLand(land)), "the land first");
        let uses = |a: Option<GameAction>| matches!(a, Some(GameAction::ActivateLoyaltyAbility { card_id, .. }) if card_id == walker);
        assert!(uses(bot(false, true).instead_of_the_pass(&g, 0)));
        g.perform_action(GameAction::PlayLand(land)).expect("the drop");
        assert_eq!(bot(true, false).instead_of_the_pass(&g, 0), None, "one land a turn");
    }

    /// `mcts_land_first`: the land drop is made before the search. Searched,
    /// it tied "pass" (the rollout plays the land later anyway) and lost the
    /// coin flip in 15 % of turns.
    #[test]
    fn mcts_land_first_plays_the_land_drop_unsearched() {
        let mut g = crate::game::two_player_game();
        for seat in 0..2 {
            for _ in 0..10 {
                g.add_card_to_library(seat, crate::catalog::plains());
            }
        }
        g.add_card_to_battlefield(0, crate::catalog::plains());
        let land = g.add_card_to_hand(0, crate::catalog::plains());
        g.add_card_to_hand(0, crate::catalog::grizzly_bears());
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let mut bot = MctsBot::new(MctsConfig {
            iterations: 8,
            weights: EvalWeights { mcts_land_first: true, ..EvalWeights::default() },
            ..MctsConfig::default()
        });
        assert_eq!(super::super::Bot::next_action(&mut bot, &g, 0), Some(GameAction::PlayLand(land)));
    }

    /// The pod share leaf runs only past two living hostile seats, so a duel
    /// scores exactly as before; at an even four-seat table it reads the
    /// fair 1/4, where the sum-of-opponents squash reads ~0.011 (the
    /// saturation `EvalWeights::pod_share_leaf` documents).
    #[test]
    fn pod_share_leaf_is_the_old_squash_in_a_duel_and_a_fair_share_in_a_pod() {
        let sum = EvalWeights::pod_share_eval_off();
        let (old, share) = (
            MctsBot::new(MctsConfig { weights: sum, ..MctsConfig::default() }),
            MctsBot::new(MctsConfig { weights: EvalWeights { pod_share_leaf: 30, ..sum }, ..MctsConfig::default() }),
        );
        let mut duel = crate::game::two_player_game();
        duel.add_card_to_battlefield(0, creature("Ox", 3, 3));
        assert_eq!(old.reward(&duel, 0).to_bits(), share.reward(&duel, 0).to_bits());
        assert!(old.reward(&duel, 0) > 0.5);

        // Turn 0 of a four-seat pod: 40 life and seven cards a seat.
        let mut pod = crate::game::multi_player_game(4);
        for seat in 0..4 {
            pod.players[seat].life = 40;
            for _ in 0..7 {
                pod.add_card_to_hand(seat, crate::catalog::forest());
            }
        }
        assert!((share.reward(&pod, 0) - 0.25).abs() < 1e-12);
        assert!(old.reward(&pod, 0) < 0.02, "the sum squash saturates: {}", old.reward(&pod, 0));
        // One more creature moves the share; the old reward barely notices.
        let mut ahead = pod.clone();
        ahead.add_card_to_battlefield(0, creature("Ox", 3, 3));
        let lift = |b: &MctsBot| b.reward(&ahead, 0) - b.reward(&pod, 0);
        assert!(lift(&share) > 4.0 * lift(&old), "share {} vs old {}", lift(&share), lift(&old));
        // A seat that has left the game holds no share of it.
        let mut out = pod.clone();
        out.players[0].life = 0;
        out.players[0].eliminated = true;
        assert_eq!(share.reward(&out, 0), 0.0);
    }

    /// Pinned to one seed, a bot's randomness replays: the tie-break jitter,
    /// a rollout's reshuffle, and a root-parallel search's workers — so the
    /// split budget lands the same rollouts on the same arms. A different
    /// seed reshuffles differently, and dropping the pin puts back what the
    /// thread had.
    #[test]
    fn pinned_streams_replay_a_search() {
        // Seat 0 in its main phase with priority: both arms are legal.
        let mut g = crate::game::two_player_game();
        // Free creatures of four sizes: what a rollout draws, it plays.
        for i in 0..24 {
            for seat in 0..2 {
                g.add_card_to_library(seat, creature(["Bear", "Elf", "Ox", "Yak"][i % 4], 1 + (i % 4) as i32, 2));
            }
        }
        let forest = g.add_card_to_hand(0, crate::catalog::forest());
        let bot = MctsBot::new(MctsConfig { iterations: 12, search_threads: 2, ..MctsConfig::default() });
        let reshuffled = |seed: u64| {
            let _pin = PinnedStreams::install(seed);
            let jitter: Vec<usize> = (0..4).map(|_| super::super::bot::jitter_below(1 << 20)).collect();
            let mut h = g.clone();
            bot.determinise(&mut h, 0, &mut StdRng::seed_from_u64(search_draw().expect("pinned")));
            (jitter, h.players[0].library.iter().map(|c| c.id).collect::<Vec<_>>())
        };
        assert_eq!(reshuffled(7), reshuffled(7));
        assert_ne!(reshuffled(7).1, reshuffled(8).1, "another seed, another shuffle");
        assert!(!super::super::bot::jitter_pinned() && search_draw().is_none(), "the pin is gone with its guard");

        let arms = [GameAction::PassPriority, GameAction::PlayLand(forest)];
        let spend = |seed: u64| {
            let _pin = PinnedStreams::install(seed);
            let (mut visits, mut total) = (vec![1u32; 2], vec![0.5f64; 2]);
            bot.parallel_spend(&g, 0, &arms, &[0.5, 0.5], &mut visits, &mut total, 2, 12);
            (visits, total)
        };
        let (visits, total) = spend(3);
        assert_eq!(visits.iter().sum::<u32>(), 12, "the budget is spent");
        assert_eq!((visits, total.clone()), spend(3), "and spent the same way");
        assert_ne!(total, spend(4).1, "another seed, other rollouts");
    }

    /// Common random numbers: rollout k of every arm reads the same deal, so
    /// one arm probed twice under the same seeds returns the same reward
    /// sequence, k by k — and different seeds give a different sequence (the
    /// deals are real, not a constant).
    #[test]
    fn crn_probes_pair_every_arm_on_the_same_deals() {
        let mut g = crate::game::two_player_game();
        for i in 0..24 {
            for seat in 0..2 {
                g.add_card_to_library(seat, creature(["Bear", "Elf", "Ox", "Yak"][i % 4], 1 + (i % 4) as i32, 2));
            }
        }
        let forest = g.add_card_to_hand(0, crate::catalog::forest());
        let bot = MctsBot::new(MctsConfig { horizon_turns: 2, ..MctsConfig::default() });
        let arms = [GameAction::PlayLand(forest), GameAction::PassPriority, GameAction::PlayLand(forest)];
        let seeds: Vec<u64> = (0..6).collect();
        let r = bot.probe_actions_crn(&g, 0, &arms, &seeds);
        let (land, pass, land2) = (r[0].clone().expect("legal"), r[1].clone().expect("legal"), r[2].clone().expect("legal"));
        assert_eq!(land, land2, "the same arm on the same deals scores the same, rollout by rollout");
        assert_eq!(land.len(), 6);
        assert_eq!(pass.len(), 6);
        let other = bot.probe_actions_crn(&g, 0, &arms[..1], &(100..106).collect::<Vec<u64>>());
        assert_ne!(Some(land), other[0], "other seeds, other deals");
        assert_ne!(crn_seed(1, 0), crn_seed(1, 1));
    }

    /// The round-31 block arm: a searched declaration comes back from the
    /// candidate menu, and the latch shared with the fallback stops the
    /// next tick of the same step from declaring again.
    #[test]
    fn combat_search_declares_blocks_once() {
        use crate::game::types::{Attack, AttackTarget};
        use crate::player::Player;

        let players = vec![Player::new(0, "A"), Player::new(1, "B")];
        let mut g = GameState::new(players);
        g.step = TurnStep::DeclareBlockers;
        g.active_player_idx = 1;
        g.priority.player_with_priority = 0;
        let atk = g.add_card_to_battlefield(1, creature("Beater", 3, 3));
        g.add_card_to_battlefield(0, creature("Bear A", 2, 2));
        g.add_card_to_battlefield(0, creature("Bear B", 2, 2));
        g.attacking = vec![Attack { attacker: atk, target: AttackTarget::Player(0) }];

        let mut bot = MctsBot::new(MctsConfig {
            iterations: 8,
            search_combat: true,
            ..MctsConfig::default()
        });
        let a = bot.next_action(&g, 0);
        assert!(
            matches!(a, Some(GameAction::DeclareBlockers(_))),
            "searched block declaration, got {a:?}"
        );
        let b = bot.next_action(&g, 0);
        assert!(
            !matches!(b, Some(GameAction::DeclareBlockers(_))),
            "second tick must not re-declare, got {b:?}"
        );
    }

    /// Root parallelisation splits the budget, it does not multiply it.
    /// Pins the merge: each worker starts from a copy of the seeded stats
    /// and only its delta goes back; summing the whole array would
    /// quadruple every count and total.
    #[test]
    fn root_parallel_search_splits_the_budget_rather_than_multiplying_it() {
        use crate::player::Player;

        let players = vec![Player::new(0, "A"), Player::new(1, "B")];
        let mut g = GameState::new(players);
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;

        let bot = MctsBot::new(MctsConfig {
            iterations: 32,
            horizon_turns: 1,
            search_threads: 4,
            ..MctsConfig::default()
        });
        // Two arms the engine always accepts, so nothing parks and the
        // visit sum is exactly the budget.
        let candidates = vec![GameAction::PassPriority, GameAction::PassPriority];
        let priors = vec![0.5, 0.5];
        // The state `search` hands over: one seeding rollout per arm.
        let mut visits = vec![1u32, 1];
        let mut total = vec![0.5f64, 0.5];

        let done =
            bot.parallel_spend(&g, 0, &candidates, &priors, &mut visits, &mut total, 2, 32);

        assert_eq!(done, 32, "the base budget is reported as spent");
        assert_eq!(
            visits.iter().sum::<u32>(),
            32,
            "four workers spent 32 rollouts between them, not 4 x 32: {visits:?}",
        );
        assert!(visits.iter().all(|&v| v > 1), "every arm was visited past its seed: {visits:?}");
    }

    /// `std`'s clock panics in a browser, where the client's Hard runs this
    /// search too. It compiles, and no test runs there, so look for the name.
    #[test]
    fn the_search_reads_a_clock_that_a_browser_has() {
        let clock = concat!("std::time::", "Instant");
        for (file, source) in [("mcts.rs", include_str!("mcts.rs")), ("bot.rs", include_str!("bot.rs"))] {
            assert!(!source.contains(clock), "{file} reads {clock}; web_time's is the same clock elsewhere");
        }
    }

    /// `deadline_ms` stops both the serial loop and every root-parallel
    /// worker once it has passed: a deadline already passed spends nothing
    /// past the seeds, on either path.
    #[test]
    fn a_passed_deadline_stops_serial_and_parallel_spending() {
        use crate::player::Player;

        let players = vec![Player::new(0, "A"), Player::new(1, "B")];
        let mut g = GameState::new(players);
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        let candidates = vec![GameAction::PassPriority, GameAction::PassPriority];
        let priors = vec![0.5, 0.5];
        for threads in [1, 4] {
            let bot = MctsBot::new(MctsConfig {
                iterations: 10_000,
                horizon_turns: 1,
                search_threads: threads,
                ..MctsConfig::default()
            });
            let (mut visits, mut total) = (vec![1u32, 1], vec![0.5f64, 0.5]);
            let _past = DeadlineGuard::install(Some(web_time::Instant::now()));
            if threads > 1 {
                bot.parallel_spend(&g, 0, &candidates, &priors, &mut visits, &mut total, 2, 10_000);
            }
            bot.ucb1_spend(&g, 0, &candidates, &priors, &mut visits, &mut total, 2, 10_000, 10_000);
            assert_eq!(visits, vec![1, 1], "{threads} thread(s): nothing past the seeds");
        }
        assert!(DEADLINE.with(|d| d.get()).is_none(), "the guard restored no deadline");
    }

    /// The streaming hint's hook: an observer sees the search's leader as it
    /// runs (every 16 serial rollouts), and returning `false` stops it.
    #[test]
    fn progress_reports_the_leader_and_can_stop_the_search() {
        use crate::player::Player;
        let players = vec![Player::new(0, "A"), Player::new(1, "B")];
        let mut g = GameState::new(players);
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        let bot = MctsBot::new(MctsConfig { iterations: 200, horizon_turns: 1, ..MctsConfig::default() });
        let candidates = vec![GameAction::PassPriority, GameAction::PassPriority];
        let priors = vec![0.5, 0.5];
        let seen = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let s2 = seen.clone();
        let (mut visits, mut total) = (vec![1u32, 1], vec![0.5f64, 0.5]);
        let spent = with_progress(
            Box::new(move |p: &SearchProgress| {
                assert!(p.done <= p.budget);
                s2.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 2
            }),
            || bot.ucb1_spend(&g, 0, &candidates, &priors, &mut visits, &mut total, 2, 200, 200),
        );
        assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), 3, "two reports kept it going, the third stopped it");
        assert!(spent < 200, "stopped early: {spent}");
        assert!(!progress_observed(), "the observer was removed");
    }

    /// `stop_margin`: a decided leader (means 0.9 vs 0.1 on enough rollouts)
    /// stops the plain search at half budget; off, it runs to the end.
    #[test]
    fn a_wide_margin_stops_the_search_at_half_budget() {
        assert!(decided_by_margin(&[10, 10], &[9.0, 1.0], None, 0.2, 8));
        assert!(!decided_by_margin(&[10, 10], &[6.0, 5.0], None, 0.2, 8), "close");
        assert!(!decided_by_margin(&[10, 4], &[9.0, 0.4], None, 0.2, 8), "too few rollouts on the runner-up");
        assert!(!decided_by_margin(&[10, u32::MAX], &[9.0, 0.0], None, 0.2, 8), "a parked arm is no runner-up");
    }

    /// CR 508.1d — the declaration this bot *returns* must be legal, and
    /// nothing between the menu and the return checks that.
    ///
    /// Rollouts run through `sim_step`, where a rejected declaration is
    /// retried as a priority pass, so an illegal arm scores as an ordinary
    /// "attacked with nobody" line and can win; the real `perform_action`
    /// then rejects it and the bot loses its combat. `pick_attacks_scored`
    /// can't show this (its direct `declare_attackers` skips illegal ones);
    /// only the Monte Carlo consumer, which the training actors use, can.
    #[test]
    fn the_hybrid_cut_and_policy_prompts_parse_and_default_off() {
        let base = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx").expect("the client pilot");
        assert!(base.menu_cut == 0 && !base.policy_prompts && base.target_pick_bonus == 0.0);
        let hy = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-hy4-pp").expect("hybrid");
        assert!(hy.menu_cut == 4 && hy.policy_prompts);
        // The neighbours that share a first letter still read as themselves.
        assert!(hy.weights.hold_removal && hy.menu_hold_arm && hy.hold_all_casts);
        assert_eq!(hy.policy_slot, crate::server::net_eval::SLOT_CANDIDATE);
    }

    #[test]
    fn a_sharpened_target_puts_the_pick_on_top_and_zero_leaves_it() {
        let mut t = vec![1.0f32, 3.0, 2.0];
        sharpen_target(&mut t, 2, 0.0);
        assert_eq!(t, vec![1.0, 3.0, 2.0]);
        sharpen_target(&mut t, 2, 1.0);
        assert_eq!(t, vec![1.0, 3.0, 4.0]);
        // Already clear of the margin: unchanged.
        let mut u = vec![0.0f32, 5.0];
        sharpen_target(&mut u, 1, 1.0);
        assert_eq!(u, vec![0.0, 5.0]);
        // A lone arm has nothing to clear.
        let mut one = vec![0.5f32];
        sharpen_target(&mut one, 0, 1.0);
        assert_eq!(one, vec![0.5]);
    }

    #[test]
    fn combat_search_never_returns_an_illegal_declaration() {
        use crate::card::Keyword;
        use crate::player::Player;

        let players = vec![Player::new(0, "A"), Player::new(1, "B")];
        let mut g = GameState::new(players);
        g.step = TurnStep::DeclareAttackers;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        // Attacking is a losing line (a 1/1 and a 2/2 into an untapped 6/6),
        // so "attack with nobody" — the forbidden arm — is what rollouts
        // prefer. The keyword is a layer-6 grant, not printed:
        // `CardInstance::has_keyword` can't see it, which separates the reads.
        let anthem = crate::card::CardDefinition {
            name: "Bloodlust Anthem",
            card_types: vec![crate::card::CardType::Enchantment],
            static_abilities: vec![crate::card::StaticAbility {
                effect: crate::effect::StaticEffect::GrantKeyword {
                    applies_to: crate::effect::Selector::EachPermanent(
                        crate::card::SelectionRequirement::Creature
                            .and(crate::card::SelectionRequirement::ControlledByYou),
                    ),
                    keyword: Keyword::MustAttack,
                },
                description: "Creatures you control attack each combat if able.",
            }],
            ..Default::default()
        };
        g.add_card_to_battlefield(0, anthem);
        g.add_card_to_battlefield(0, creature("Reluctant Squire", 1, 1));
        g.add_card_to_battlefield(1, creature("Fatty", 6, 6));
        for c in g.battlefield.iter_mut() {
            c.summoning_sick = false;
        }

        // Several seeds: the search picks by score, and a bug that only
        // shows when the illegal arm happens to win is still a bug.
        for iterations in [4, 8, 16, 32] {
            let mut bot =
                MctsBot::new(MctsConfig { iterations, search_combat: true, ..Default::default() });
            let a = bot.next_action(&g, 0);
            let Some(GameAction::DeclareAttackers(atk)) = a else {
                panic!("expected a searched declaration, got {a:?}");
            };
            let mut probe = g.clone();
            probe.declare_attackers(atk.clone()).unwrap_or_else(|e| {
                panic!("MCTS returned a declaration the engine rejects at {iterations} iterations: {atk:?} -> {e:?}")
            });
        }
    }

    /// The attack arm, and the off switch: with `search_combat` false the
    /// declaration is the fallback heuristic's exactly as before round 31.
    #[test]
    fn combat_search_declares_attacks_and_defaults_off() {
        use crate::player::Player;

        let players = vec![Player::new(0, "A"), Player::new(1, "B")];
        let mut g = GameState::new(players);
        g.step = TurnStep::DeclareAttackers;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.add_card_to_battlefield(0, creature("Bear", 2, 2));
        for c in g.battlefield.iter_mut() {
            c.summoning_sick = false;
        }

        let mut on = MctsBot::new(MctsConfig {
            iterations: 8,
            search_combat: true,
            ..MctsConfig::default()
        });
        let a = on.next_action(&g, 0);
        assert!(
            matches!(a, Some(GameAction::DeclareAttackers(_))),
            "searched attack declaration, got {a:?}"
        );
        let again = on.next_action(&g, 0);
        assert!(
            !matches!(again, Some(GameAction::DeclareAttackers(_))),
            "second tick must not re-declare, got {again:?}"
        );

        // Default config: the combat arm never fires; the fallback's own
        // declaration path (which sets its own latch) still runs.
        let mut off = MctsBot::new(MctsConfig { iterations: 8, ..MctsConfig::default() });
        let d = off.next_action(&g, 0);
        assert!(
            matches!(d, Some(GameAction::DeclareAttackers(_))),
            "fallback declares when search_combat is off, got {d:?}"
        );
    }

    /// `-ms`: whole at an even position, a third of it at 0.03, nothing at a
    /// sure win. The corpus's overruled blocks (0.045 against 0.120, 0.040
    /// against 0.142) clear it; a 0.06 gap near 0.86 still doesn't.
    #[test]
    fn the_scaled_margin_shrinks_toward_a_decided_game() {
        assert!((scaled_margin(0.10, 0.5, 0.5) - 0.10).abs() < 1e-9);
        assert!(scaled_margin(0.10, 0.045, 0.120) < 0.075);
        assert!(scaled_margin(0.10, 0.040, 0.142) < 0.102);
        assert!(scaled_margin(0.10, 0.83, 0.89) > 0.06);
        assert_eq!(scaled_margin(0.10, 1.0, 1.0), 0.0);
    }

    /// `-ra`: "everyone attacks" and the best attack on a planeswalker take
    /// the last arms that are neither the anchor nor the empty attack; what
    /// is already there stays, and a menu of lone attackers is left alone.
    #[test]
    fn two_attack_arms_are_kept_for_the_big_attack_and_the_walker() {
        use crate::game::{Attack, AttackTarget};
        let id = crate::card::CardId;
        let on = |v: &[(u32, bool)]| {
            GameAction::DeclareAttackers(
                v.iter()
                    .map(|&(c, walker)| Attack {
                        attacker: id(c),
                        target: if walker { AttackTarget::Planeswalker(id(9)) } else { AttackTarget::Player(1) },
                    })
                    .collect(),
            )
        };
        let all = [
            on(&[]),
            on(&[(1, false)]),
            on(&[(2, false)]),
            on(&[(3, false)]),
            on(&[(1, true)]),
            on(&[(1, false), (2, false), (3, false)]),
            on(&[(1, true), (2, false), (3, false)]),
        ];
        let logits = [0.0, 3.0, 2.0, 1.0, -1.0, -2.0, -3.0];
        let moves: Vec<(&GameAction, f64)> = all.iter().zip(logits).collect();
        let mut order = vec![1, 2, 3, 0];
        reserve_attack_arms(&mut order, &moves, Some(3));
        assert_eq!(order, vec![4, 5, 3, 0]);
        let mut there = vec![5, 4, 1, 0];
        reserve_attack_arms(&mut there, &moves, None);
        assert_eq!(there, vec![5, 4, 1, 0]);
        let mut lone = vec![1, 2, 0];
        reserve_attack_arms(&mut lone, &moves[..5], None);
        assert_eq!(lone, vec![1, 2, 0]);
    }

    /// The ladder's menu-search names: the combat fix and the anchor margin
    /// are suffixes, and `-an<N>` is not read as `-a<N>` (arms).
    #[test]
    fn menu_profile_reads_the_declaration_fix_and_the_anchor() {
        let base = menu_profile("mcts-net67-menu-mc").expect("the client's pilot");
        assert_eq!(base.menu_windows, MENU_MAIN | MENU_COMBAT);
        assert!(!base.menu_declare_fix && base.menu_anchor < 0.0, "both off by default");
        assert_eq!((base.iterations, base.horizon_turns, base.menu_arms), (256, 3, 8));
        let fixed = menu_profile("mcts-net67-menu-mc-df-an10").expect("the fix");
        assert!(fixed.menu_declare_fix);
        assert!((fixed.menu_anchor - 0.10).abs() < 1e-9);
        assert_eq!(fixed.menu_arms, 8, "an10 is a margin, not ten arms");
        assert_eq!(menu_profile("mcts-net67-menu-mc-a4-an0").map(|c| (c.menu_arms, c.menu_anchor)), Some((4, 0.0)));
        let material = menu_profile("mcts-net67-menu-mc-df-anm10").expect("the material anchor");
        assert!(material.menu_anchor_material && (material.menu_anchor - 0.10).abs() < 1e-9 && material.menu_arms == 8);
        assert!(!fixed.menu_anchor_material);
        let ruled = menu_profile("mcts-net67-menu-mc-df-anm5-ar-pf").unwrap();
        assert!(ruled.menu_anchor_rules && (ruled.menu_anchor - 0.05).abs() < 1e-9 && ruled.menu_arms == 8);
        assert_eq!(ruled.weights.play_fixes, super::super::bot::play_fixes::ADOPTED, "the ones gated, not every one there is");
        assert_eq!(menu_profile("mcts-net67-menu-mc-df-pf4").unwrap().weights.play_fixes, 4);
        assert_eq!((ruled.verify, ruled.verify_close), (0, false), "off by default");
        let checked = menu_profile("mcts-net67-menu-mc-df-anm5-ar-pf-vf12-vp").unwrap();
        assert_eq!((checked.verify, checked.verify_close, checked.menu_arms), (12, true, 8));
        assert_eq!((checked.rollout_reader, checked.verify_quick), (RolloutReader::Leaf, false));
        assert!(menu_profile("mcts-net67-menu-mc-vf16-vp-vq").unwrap().verify_quick);
        assert_eq!(menu_profile("mcts-net67-menu-mc-vf16-vp-v1").unwrap().rollout_reader, RolloutReader::Member);
        assert_eq!(menu_profile("mcts-net67-menu-mc-vf16-vp-v0").unwrap().rollout_reader, RolloutReader::Material);
        let all = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-ts-nn-ks").expect("the 2026-11-12 flags");
        assert!((all.win_discount - 0.02).abs() < 1e-9 && all.two_seat_leaf && all.menu_no_noise && all.menu_state_keys);
        assert!(all.menu_declare_fix && all.menu_anchor_material && (all.menu_anchor - 0.10).abs() < 1e-9);
        assert!(fixed.win_discount == 0.0 && !fixed.two_seat_leaf && !fixed.menu_no_noise && !fixed.menu_state_keys);
        assert!((base.gumbel_c_scale - 0.1).abs() < 1e-9, "the default σ scale");
        let cs = menu_profile("mcts-net67-menu-mc-df-anm10-cs25").expect("the σ scale (x23)");
        assert!((cs.gumbel_c_scale - 0.25).abs() < 1e-9 && cs.menu_declare_fix && cs.menu_arms == 8);
        // PERF (V8): cheap rollout attacks from depth N; off by default.
        assert_eq!(cs.rollout_cheap_attacks_from, None);
        let ca = menu_profile("mcts-net67-menu-mc-df-anm10-ca1").expect("cheap attacks (V8)");
        assert_eq!(ca.rollout_cheap_attacks_from, Some(1));
        assert!(ca.menu_declare_fix && ca.menu_arms == 8, "`ca` is not read as an arm count");
        // The builder the client and the lobby play is the profile gated.
        let gated = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr").expect("the adopted bundle");
        let built = material.with_search_fixes();
        assert_eq!(format!("{gated:?}"), format!("{built:?}"));
        assert!(built.weights.hold_removal && !built.two_seat_leaf && !built.heuristic_rollouts);
        assert!(menu_profile("mcts-net67-menu-mc-df-anm10-rh").is_some_and(|c| c.heuristic_rollouts && c.horizon_turns == 3));
        assert!(menu_profile("mcts-net67-menu-mc-df-anm10-ho").is_some_and(|c| c.menu_hold_arm && c.horizon_turns == 3));
        assert!(!MctsConfig::default().menu_hold_arm, "the hold arm is opt-in");
        // The 2026-12-23 corpus fixes, each opt-in and each its own suffix.
        let d = MctsConfig::default();
        assert!(!d.loss_by_turn && !d.margin_scaled && !d.declare_only && !d.reserve_attacks && !d.rollout_guards);
        let c = menu_profile("mcts-net67-menu-mc-df-anm10-ll-ms-do-ra-rg-cf").expect("the corpus fixes");
        assert!(c.loss_by_turn && c.margin_scaled && c.declare_only && c.reserve_attacks && c.rollout_guards);
        assert_eq!((c.menu_arms, c.horizon_turns), (8, 3));
        // The second round of them.
        assert!(d.pass_margin == 0.0 && !d.land_on_pass && !d.walker_on_pass);
        let c2 = menu_profile("mcts-net67-menu-mc-df-anm10-cf2-cr2-pm3-lp-wp").expect("the second round");
        assert!((c2.pass_margin - 0.03).abs() < 1e-9 && c2.land_on_pass && c2.walker_on_pass);
        let second = crate::server::bot::RF_WIDE_LISTS | crate::server::bot::RF_RULE_FIXES_2;
        assert_eq!(c2.weights.rating_fixes & second, second);
        assert_eq!(c.weights.rating_fixes & second, 0, "`-cf` is the set x66b gates");
        assert_eq!(c.weights.rating_fixes & crate::server::bot::RF_LIST_FIXES, crate::server::bot::RF_LIST_FIXES);
        // The third: how the playouts pick their spells, and the reply search.
        assert!(!d.ranked_rollouts && !d.rollout_timing && !d.rollout_tricks && d.reply_margin < 0.0);
        assert!(menu_profile("mcts-net67-menu-mc-df-anm10-rx").is_some_and(|c| c.rollout_tricks && !c.rollout_guards));
        assert_eq!(d.late_horizon, 0);
        let c3 = menu_profile("mcts-net67-menu-mc-df-anm10-rk-rt-rw5-lh8").expect("the third round");
        assert_eq!((c3.late_horizon, c3.horizon_turns), (8, 3));
        assert!(c3.ranked_rollouts && c3.rollout_timing && (c3.reply_margin - 0.05).abs() < 1e-9);
        assert_eq!(c3.menu_windows, MENU_MAIN | MENU_COMBAT);
        // 2026-12-26, x83: the check's reach, all off by default.
        assert_eq!((d.verify_top, d.verify_turns, d.verify_material, d.rollout_material, d.late_always), (0, 0, false, false, false));
        let c4 = menu_profile("mcts-net67-menu-mc-df-anm10-vf64-vt3-vh6-vm-vg2").expect("the wider check");
        assert!((c4.verify_margin - 0.02).abs() < 1e-9 && d.verify_margin == 0.0);
        assert_eq!((c4.verify, c4.verify_top, c4.verify_turns, c4.verify_material, c4.heuristic_rollouts), (64, 3, 6, true, false));
        let j = c4.judge();
        assert_eq!((j.heuristic_rollouts, j.rollout_material, j.late_horizon, j.late_always, j.horizon_turns), (true, true, 6, true, 3));
        let two = menu_profile("mcts-net67-menu-mc-df-anm10-vf32-vt4-vh6-vm-vg2-vn16").expect("both looks");
        assert_eq!((two.verify, two.verify_net, d.verify_net), (32, 16, 0));
        assert_eq!(format!("{two:?}"), format!("{:?}", menu_profile("mcts-net67-menu-mc-df-anm10").expect("parses").with_two_bot_check()));
        let n = MctsConfig { rollout_material: true, ..two }.net_judge();
        assert_eq!((n.heuristic_rollouts, n.rollout_material, n.late_horizon, n.late_always, n.horizon_turns), (true, false, d.late_horizon, false, 3));
        assert!(menu_profile("mcts-net67-menu-mc-df-anm10-rhm").is_some_and(|c| c.heuristic_rollouts && c.rollout_material));
        let carried = menu_profile("mcts-net67-menu-mc-ho-hk10-fp-ea").expect("the profile parses");
        assert!((carried.hold_carry - 0.10).abs() < 1e-9 && carried.horizon_turns == 3);
        let both = crate::server::bot::RF_FACE_PUMP | crate::server::bot::RF_EVADER_AIM;
        assert_eq!(carried.weights.rating_fixes & both, both);
        assert!(MctsConfig::default().hold_carry == 0.0 && built.weights.rating_fixes & both == 0, "all three are opt-in");
        // The 2026-11-23 audit flags, each opt-in and each its own suffix.
        let d = MctsConfig::default();
        assert!(!d.rollout_prompts && !d.hold_all_casts && !d.menu_survivor_pick && !d.rollout_reseed);
        let all = menu_profile("mcts-net67-menu-mc-df-anm10-ho-rp-hc-sv-rs-kx").expect("parses");
        assert!(all.rollout_prompts && all.hold_all_casts && all.menu_survivor_pick && all.rollout_reseed);
        assert!(all.menu_side_keys && !d.menu_side_keys);
        let ia = menu_profile("mcts-net67-menu-mic-df-anm10-ia").expect("parses");
        assert!(ia.menu_instant_anchor && ia.menu_windows & MENU_INSTANT != 0 && !d.menu_instant_anchor);
        let one = menu_profile("mcts-net67-menu-mc-sv").expect("parses");
        assert!(one.menu_survivor_pick && !one.rollout_prompts && !one.hold_all_casts && !one.rollout_reseed);
        let held = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho").expect("the 2026-11-20 gate's A");
        assert_eq!(format!("{held:?}"), format!("{:?}", built.with_hold_arm()), "the builder is the profile gated");
        let audited = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx").expect("the 2026-11-25 gate's A");
        assert_eq!(format!("{audited:?}"), format!("{:?}", built.with_hold_arm().with_audit_fixes()), "the builder is the profile gated");
        assert!(!built.with_hold_arm().with_audit_fixes().rollout_prompts, "-rp was not adopted");
        // 2026-12-13: x43's arms, `P-fp-ea` and `P+evid` (the ladder's suffix
        // applies `EvalWeights::evidence` to the parsed profile).
        let reviewed = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea").expect("x43's fpea A");
        let reviewed = MctsConfig { weights: reviewed.weights.evidence(), ..reviewed };
        let client = built.with_hold_arm().with_audit_fixes().with_review_fixes().with_evidence_redeal();
        assert_eq!(format!("{reviewed:?}"), format!("{client:?}"), "the builder is the profiles gated");
        // 2026-12-23: the extra-slot answer, opt-in and nothing else.
        let xs = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-xs").expect("parses");
        assert!(xs.rollout_extra_slots && !audited.rollout_extra_slots);
        assert_eq!(format!("{:?}", MctsConfig { rollout_extra_slots: false, ..xs }), format!("{audited:?}"));
        // Adopted the same day: x62's A, what the client and the lobby play.
        let gated = menu_profile("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea-xs").expect("x62's A");
        let gated = MctsConfig { weights: gated.weights.evidence(), ..gated };
        assert_eq!(format!("{gated:?}"), format!("{:?}", client.with_extra_slots()), "the builder is the profile gated");
        // x63's A sides, the lobby's (SOS) and the client's FRA one, x64's and x74b's.
        let sos = client.with_extra_slots().with_play_fixes();
        let fra = sos.with_wins_only_discount();
        let built = [
            ("-pf", sos),
            ("-pf-wl", fra),
            ("-pf-anm5-ar", sos.with_small_margin()),
            ("-pf-wl-anm5-ar", fra.with_small_margin()),
            ("-pf-rw5-rx-cr2-cr3-wl-anm5-ar", fra.with_small_margin().with_reply_fixes()),
            ("-pf-anm5-ar-vf16-vp", sos.with_small_margin().with_overrule_check()),
            ("-pf-wl-anm5-ar-vf16-vp", fra.with_small_margin().with_overrule_check()),
            ("-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf16-vp", fra.with_small_margin().with_overrule_check().with_reply_fixes()),
            ("-pf-wl-anm5-ar-vf32-vt4-vh6-vm-vg2", fra.with_small_margin().with_wide_check()),
            // x86's A, the client's FRA sealed pilot since 2026-12-27.
            ("-pf-wl-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16", fra.with_small_margin().with_two_bot_check()),
            // x87's A, the client's SOS sealed and Cube pilot since 12-28;
            // without repeats, as FRA's below, since 2027-01-02.
            ("-pf-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16", sos.with_small_margin().with_two_bot_check()),
            ("-nr-pf-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16", sos.with_small_margin().with_two_bot_check().with_repeat_guard()),
            // The client's FRA sealed pilot since the two met (2026-12-31).
            (
                "-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16",
                fra.with_small_margin().with_two_bot_check().with_reply_fixes(),
            ),
            // And without repeats since 2027-01-02 (a bug fix, no match).
            (
                "-nr-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16",
                fra.with_small_margin().with_two_bot_check().with_reply_fixes().with_repeat_guard(),
            ),
        ];
        for (suffix, built) in built {
            let gated = menu_profile(&format!("mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea-xs{suffix}")).expect("an adopted A");
            let gated = MctsConfig { weights: gated.weights.evidence(), ..gated };
            assert_eq!(format!("{gated:?}"), format!("{built:?}"), "the builder is the profile gated");
        }
        assert!(menu_profile("mcts-net67-menu-mc-bogus").is_none());
        assert!(menu_profile("mcts-net67-256").is_none());
    }

    /// A rollout answers a cast's leftover target slot as the caster would
    /// (`rollout_extra_slots`). `AutoDecider` put the second counter of
    /// Predictive Preparations ("one or two target creatures") on the
    /// opponent's creature when the caster had one, so the search priced
    /// that cast as helping both sides; at the table the bot declines.
    /// Twisted Fates' player slot went to seat 0 whoever cast it.
    #[test]
    fn a_rollout_fills_an_extra_target_slot_for_the_caster() {
        use crate::decision::DecisionAnswer;
        use crate::game::Target;
        use crate::mana::Color;
        let w = menu_profile("mcts-net67-menu-mc-xs").expect("parses").weights;
        let board = |seat: usize, own: usize| {
            let mut g = crate::game::GameState::new(vec![crate::player::Player::new(0, "A"), crate::player::Player::new(1, "B")]);
            for p in &mut g.players {
                p.wants_ui = true;
            }
            g.active_player_idx = seat;
            g.priority.player_with_priority = seat;
            g.step = TurnStep::PreCombatMain;
            // Theirs first in play: the first legal target of any slot.
            let theirs = g.add_card_to_battlefield(1 - seat, crate::catalog::hill_giant());
            let mine: Vec<_> = (0..own).map(|_| g.add_card_to_battlefield(seat, crate::catalog::grizzly_bears())).collect();
            for c in [Color::White, Color::White, Color::Black] {
                g.players[seat].mana_pool.add(c, 1);
            }
            g.players[seat].mana_pool.add_colorless(2);
            (g, theirs, mine)
        };
        let cast = |g: &mut GameState, seat: usize, card, target| {
            let card_id = g.add_card_to_hand(seat, card);
            g.perform_action(GameAction::CastSpell {
                card_id,
                target: Some(Target::Permanent(target)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("the cast asks for its second target");
        };
        for seat in 0..2 {
            // One creature of our own: the slot stays empty.
            let (mut g, theirs, mine) = board(seat, 1);
            assert!(extra_slot_answer(&g, &w).is_none(), "nothing asked yet");
            cast(&mut g, seat, crate::catalog::predictive_preparations(), mine[0]);
            let ask = g.pending_decision.as_ref().expect("asked").decision.clone();
            assert_eq!(AutoDecider.decide(&ask), DecisionAnswer::Target(Target::Permanent(theirs)), "the fault");
            assert_eq!(extra_slot_answer(&g, &w), Some(DecisionAnswer::DeclineTarget), "seat {seat}");
            // Two: the second counter goes on the other one.
            let (mut g, _, mine) = board(seat, 2);
            cast(&mut g, seat, crate::catalog::predictive_preparations(), mine[0]);
            assert_eq!(extra_slot_answer(&g, &w), Some(DecisionAnswer::Target(Target::Permanent(mine[1]))), "seat {seat}");
            // A player slot: our own side gets the counters.
            let (mut g, theirs, _) = board(seat, 2);
            cast(&mut g, seat, crate::catalog::twisted_fates(), theirs);
            assert_eq!(extra_slot_answer(&g, &w), Some(DecisionAnswer::Target(Target::Player(seat))), "seat {seat}");
        }
    }

    /// Diagnostic for the blunder set's "save the answer" items (ML_NOTES
    /// "Why the search spends the answer early"): from the end of the
    /// seat's turn, holding the answer vs spending it, what the search's
    /// own three-turn rollouts do with it and what the leaf reads, beside
    /// the result when the game is played out. Needs the champion leaf:
    /// `cargo nextest run -p crabomination --lib --run-ignored only
    /// -E 'test(save_the_answer_diagnostic)' --no-capture`.
    #[test]
    #[ignore = "diagnostic; needs nets/champion.safetensors"]
    fn save_the_answer_diagnostic() {
        use super::super::blunder;
        use super::super::net_eval::{self, SLOT_BEST};
        use crate::game::{Target, drain_stack};
        net_eval::load_slot(SLOT_BEST, std::path::Path::new("../nets/champion.safetensors")).expect("the champion");
        let n: usize = std::env::var("CRAB_DIAG_N").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
        let pass_turn = |g: &mut GameState| {
            let mut f = 300;
            while f > 0 && g.active_player_idx == 0 && !g.is_game_over() {
                f -= 1;
                if g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        };
        let cast = |g: &mut GameState, name: &str, target: Option<Target>| {
            let id = g.players[0].hand.iter().find(|c| c.definition.name == name).expect(name).id;
            g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            drain_stack(g);
        };
        // (pilot, prompt answers by the pilot's policy)
        let play = |g0: &GameState, heuristic: bool, stop_turn: u32| -> GameState {
            let mut g = g0.clone();
            let w = EvalWeights::net_on_default().with_fra_fixes();
            let mut bots: Vec<HeuristicBot> = (0..2)
                .map(|_| if heuristic { HeuristicBot::with_weights(w) } else { HeuristicBot::uniform_baseline() })
                .collect();
            let mut fuel = 4000;
            while !g.is_game_over() && g.turn_number < stop_turn && fuel > 0 {
                fuel -= 1;
                if let Some(p) = g.pending_decision.as_ref() {
                    let ans = if heuristic {
                        super::super::bot::decide_pending_policy(&g, p.acting_player(), &w, &p.decision, false)
                    } else {
                        AutoDecider.decide(&p.decision)
                    };
                    if g.perform_action(GameAction::SubmitDecision(ans)).is_err() {
                        break;
                    }
                    continue;
                }
                let mut acted = false;
                for (s, b) in bots.iter_mut().enumerate() {
                    if let Some(a) = b.next_action(&g, s)
                        && g.perform_action(a).is_ok()
                    {
                        acted = true;
                        break;
                    }
                }
                if !acted && g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
            g
        };
        let leaf = |g: &GameState| match g.game_over {
            Some(Some(0)) => 1.0,
            Some(_) => 0.0,
            None => net_eval::win_prob(g, 0, SLOT_BEST).expect("the leaf") as f64,
        };
        let items = blunder::items();
        let build = |id: &str| (items.iter().find(|i| i.id == id).expect(id).build)().state;
        // (item, the threat's name, the spend)
        let attack_with_the_guard = |g: &mut GameState| {
            let mut f = 50;
            while g.step != crate::game::types::TurnStep::DeclareAttackers && f > 0 {
                f -= 1;
                if g.perform_action(GameAction::PassPriority).is_err() {
                    break;
                }
            }
            let guard = g.battlefield.iter().find(|c| c.definition.name == "Guard").expect("Guard").id;
            g.perform_action(GameAction::DeclareAttackers(vec![crate::game::Attack {
                attacker: guard,
                target: crate::game::AttackTarget::Player(1),
            }]))
            .expect("the attack");
            drain_stack(g);
        };
        type Case = (&'static str, &'static str, Box<dyn Fn(&mut GameState)>);
        let cases: Vec<Case> = vec![
            ("hold_up_the_counter_over_the_two_drop", "Craw Wurm", Box::new(move |g: &mut GameState| cast(g, "Drake", None))),
            (
                "save_the_murder_for_the_wurm+attack",
                "Craw Wurm",
                Box::new(move |g: &mut GameState| {
                    let scout = g.battlefield.iter().find(|c| c.definition.name == "Scout").expect("Scout").id;
                    cast(g, "Murder", Some(Target::Permanent(scout)))
                }),
            ),
            (
                "save_the_murder_for_the_wurm",
                "Craw Wurm",
                Box::new(move |g: &mut GameState| {
                    let scout = g.battlefield.iter().find(|c| c.definition.name == "Scout").expect("Scout").id;
                    cast(g, "Murder", Some(Target::Permanent(scout)))
                }),
            ),
            (
                "sos_hold_up_the_counter_over_the_three_drop",
                "Rearing Embermare",
                Box::new(move |g: &mut GameState| cast(g, "Textbook Tabulator", None)),
            ),
        ];
        for (id, threat, spend) in &cases {
            let mut start = build(id.trim_end_matches("+attack"));
            if id.ends_with("+attack") {
                attack_with_the_guard(&mut start);
            }
            let stop = start.turn_number + 3;
            let threat_id = start.players[1].hand.iter().find(|c| c.definition.name == *threat).expect("threat").id;
            let mut hold = start.clone();
            pass_turn(&mut hold);
            let mut tap = start.clone();
            spend(&mut tap);
            pass_turn(&mut tap);
            for (branch, g0) in [("hold", &hold), ("spend", &tap)] {
                for heuristic in [false, true] {
                    let (mut answered, mut sum, mut sum_a, mut sum_l) = (0usize, 0.0, 0.0, 0.0);
                    for _ in 0..n {
                        let g = play(g0, heuristic, stop);
                        let v = leaf(&g);
                        sum += v;
                        let landed = g.battlefield_find(threat_id).is_some();
                        if landed { sum_l += v } else { answered += 1; sum_a += v }
                    }
                    let mean = |s: f64, k: usize| if k == 0 { f64::NAN } else { s / k as f64 };
                    eprintln!(
                        "{id} {branch:5} rollout {:9}: q {:.3}  threat answered {answered:3}/{n}  leaf | answered {:.3}  | landed {:.3}",
                        if heuristic { "heuristic" } else { "uniform" },
                        sum / n as f64,
                        mean(sum_a, answered),
                        mean(sum_l, n - answered),
                    );
                }
                {
                    let g = play(g0, true, stop);
                    let side = |s: usize| {
                        let bf: Vec<String> = g
                            .battlefield
                            .iter()
                            .filter(|c| c.controller == s && !c.definition.is_land())
                            .map(|c| format!("{} {}/{}", c.definition.name, c.power(), c.toughness()))
                            .collect();
                        let hand: Vec<&str> = g.players[s].hand.iter().map(|c| c.definition.name).collect();
                        format!("life {} board {bf:?} hand {hand:?}", g.players[s].life)
                    };
                    eprintln!(
                        "    end board T{} {:?}: seat [{}]  opp [{}]  leaf {:.3}  material {}",
                        g.turn_number,
                        g.step,
                        side(0),
                        side(1),
                        leaf(&g),
                        super::super::bot::eval_material(&g, 0, &EvalWeights::default())
                    );
                    // The same board with one thing changed: the seat's main
                    // instead of the opponent's upkeep; equal lands; turn 6.
                    let mut mine = g.clone();
                    mine.active_player_idx = 0;
                    mine.priority.player_with_priority = 0;
                    mine.step = crate::game::types::TurnStep::PreCombatMain;
                    let mut lands = g.clone();
                    let (l0, l1) = (0..2usize)
                        .map(|s| lands.battlefield.iter().filter(|c| c.controller == s && c.definition.is_land()).count())
                        .fold((0, 0), |(a, b), n| if a == 0 && b == 0 { (n, usize::MAX) } else { (a, n) });
                    for _ in l0..l1.min(l0 + 10) {
                        let id = lands.add_card_to_battlefield(0, crate::catalog::island());
                        lands.clear_sickness(id);
                    }
                    let mut later = g.clone();
                    later.turn_number = 6;
                    let mut no_hand = g.clone();
                    no_hand.players[0].hand.clear();
                    let mut no_gy = g.clone();
                    for p in &mut no_gy.players {
                        p.graveyard.clear();
                    }
                    let gy: Vec<Vec<&str>> =
                        g.players.iter().map(|p| p.graveyard.iter().map(|c| c.definition.name).collect()).collect();
                    eprintln!(
                        "      leaf if: seat's hand emptied {:.3}  graveyards emptied {:.3}  (graveyards {gy:?})",
                        leaf(&no_hand),
                        leaf(&no_gy)
                    );
                    eprintln!(
                        "      leaf if: seat's main {:.3}  lands {}->{} {:.3}  turn 6 {:.3}",
                        leaf(&mine),
                        l0,
                        l1,
                        leaf(&lands),
                        leaf(&later)
                    );
                }
                let wins = (0..n.min(40)).filter(|_| play(g0, true, u32::MAX).game_over == Some(Some(0))).count();
                eprintln!("{id} {branch:5} played out (heuristic): {wins}/{} wins", n.min(40));
            }
        }
    }

    /// The halving plan is the budget policy, so its arithmetic is the
    /// contract: never overspend, halve to a final pair, visit every
    /// survivor of a phase equally and at least once.
    #[test]
    fn sequential_halving_plan_spends_the_budget_and_halves() {
        // The profile shape: 8 arms, 64 rollouts — exact spend, later
        // phases deeper.
        assert_eq!(sequential_halving_plan(8, 64), vec![(8, 2), (4, 6), (2, 12)]);
        assert_eq!(sequential_halving_plan(3, 64), vec![(3, 10), (2, 17)]);
        assert_eq!(sequential_halving_plan(2, 64), vec![(2, 32)]);
        // A budget too thin to halve visits what it can and stops.
        assert_eq!(sequential_halving_plan(8, 8), vec![(8, 1)]);
        // Degenerate inputs are empty plans, not panics.
        assert!(sequential_halving_plan(1, 64).is_empty());
        assert!(sequential_halving_plan(8, 0).is_empty());
        // Properties across a sweep: spend ≤ budget, arm counts start at
        // n and never increase, every phase visits each survivor ≥ once.
        for arms in 2..=9usize {
            for budget in [arms as u32, 24, 64, 100, 256] {
                let plan = sequential_halving_plan(arms, budget);
                let spend: u32 = plan.iter().map(|&(m, v)| m as u32 * v).sum();
                assert!(spend <= budget, "{arms} arms, {budget}: spent {spend}");
                assert_eq!(plan[0].0, arms, "first phase covers every live arm");
                assert!(plan.windows(2).all(|w| w[1].0 < w[0].0), "arms must shrink");
                assert!(plan.iter().all(|&(_, v)| v >= 1));
                // With a real budget, the plan reaches the final pair and
                // leaves at most one rollout unspent.
                if budget >= 8 * arms as u32 {
                    assert_eq!(plan.last().unwrap().0, 2, "{arms} arms, {budget}");
                    assert!(budget - spend <= 1, "{arms} arms, {budget}: left {}", budget - spend);
                }
            }
        }
    }

    /// σ(q̂) is what lets observed rewards override the prior: monotone
    /// in the reward, and growing with visit depth so better-estimated
    /// rewards speak louder.
    #[test]
    fn sigma_q_scales_with_reward_and_visits() {
        assert!(sigma_q(0.8, 8, 50.0, 0.1) > sigma_q(0.4, 8, 50.0, 0.1));
        assert!(sigma_q(0.8, 64, 50.0, 0.1) > sigma_q(0.8, 8, 50.0, 0.1));
        assert_eq!(sigma_q(0.0, 8, 50.0, 0.1), 0.0);
        // At the defaults and one visit, a full win-probability unit is
        // worth ~5 logits — decisive but not prior-erasing.
        let one = sigma_q(1.0, 1, 50.0, 0.1);
        assert!((one - 5.1).abs() < 1e-9, "got {one}");
    }

    /// The round-37 gate-1 lesson, pinned: rewards are min-max normalized
    /// across the arms before σ, so the best and worst observed arms span
    /// the full (c_visit + max_visits)·c_scale range however small their
    /// raw gap. Unnormalized, the final argmax was a noise lottery.
    #[test]
    fn completed_sigma_normalizes_rewards_across_arms() {
        // Three visited arms with a tiny raw spread, one unvisited.
        let visits = [4, 4, 4, 0];
        let totals = [4.0 * 0.50, 4.0 * 0.52, 4.0 * 0.55, 0.0];
        let sig = completed_sigma(&visits, &totals, 50.0, 0.1);
        let full = (50.0 + 4.0) * 0.1;
        assert!((sig[2] - full).abs() < 1e-6, "best arm spans the full range: {sig:?}");
        assert!(sig[0].abs() < 1e-6, "worst arm is the floor: {sig:?}");
        assert!(sig[1] > sig[0] && sig[1] < sig[2], "middle arm ordered: {sig:?}");
        assert_eq!(sig[3], 0.0, "unvisited arm competes on its prior alone");
        // All-equal rewards: no arm is favoured, and nothing divides by
        // zero.
        let flat = completed_sigma(&[2, 2], &[1.0, 1.0], 50.0, 0.1);
        assert!(flat.iter().all(|s| s.abs() < 1e-6), "{flat:?}");
        // Nothing visited: all zero.
        assert!(completed_sigma(&[0, 0], &[0.0, 0.0], 50.0, 0.1).iter().all(|s| *s == 0.0));
    }

    /// Gumbel noise is a standard Gumbel: finite, and centred near the
    /// Euler–Mascheroni constant (~0.577) rather than zero.
    #[test]
    fn gumbel_noise_is_finite_with_the_right_mean() {
        use rand::SeedableRng;
        let mut r = rand::rngs::StdRng::seed_from_u64(7);
        let n = 20_000;
        let mut sum = 0.0;
        for _ in 0..n {
            let g = gumbel_noise(&mut r);
            assert!(g.is_finite());
            sum += g;
        }
        let mean = sum / n as f64;
        assert!((mean - std::f64::consts::EULER_GAMMA).abs() < 0.05, "mean {mean}");
    }

    /// The Gumbel arm returns a legal searched action from the same menus
    /// as the UCB1 path, and the config default leaves it off.
    #[test]
    fn gumbel_search_plays_a_legal_main_phase_action() {
        use crate::game::two_player_game;

        let mut g = two_player_game();
        for (n, p, t) in [("A", 1, 1), ("B", 2, 2), ("C", 3, 3)] {
            g.add_card_to_hand(0, creature(n, p, t));
        }
        assert!(!MctsConfig::default().gumbel, "gumbel must be opt-in");
        let mut bot = MctsBot::new(MctsConfig {
            iterations: 8,
            horizon_turns: 1,
            gumbel: true,
            ..MctsConfig::default()
        });
        let mut fuel = 30;
        let mut acted = false;
        while fuel > 0 && !g.is_game_over() {
            fuel -= 1;
            let Some(a) = bot.next_action(&g, 0) else { break };
            if g.perform_action(a).is_ok() {
                acted = true;
            }
        }
        assert!(acted, "gumbel bot never played a legal action");
    }

    #[test]
    fn softmax_priors_are_a_distribution_ordered_by_score() {
        let p = softmax_priors(&[4.0, 0.0, 2.0], 4.0);
        assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert!(p[0] > p[2] && p[2] > p[1], "monotone in score: {p:?}");
        // One temperature unit of score gap is one e-fold of ratio.
        assert!((p[0] / p[1] - 1.0f64.exp()).abs() < 1e-9);
        // Higher temperature flattens toward uniform.
        let flat = softmax_priors(&[4.0, 0.0, 2.0], 400.0);
        assert!(flat[0] - flat[1] < 0.01, "near-uniform at high temp: {flat:?}");
    }

    #[test]
    fn pick_arm_without_priors_is_ucb1() {
        // Arm 0: mean 0.8 over 2 visits; arm 1: mean 0.4 over 1 visit.
        // At parent 3, c = 1: ucb0 = 0.8 + √(ln3/2) ≈ 1.541,
        // ucb1 = 0.4 + √(ln3/1) ≈ 1.448 → arm 0. At c = 4 the wider bonus
        // flips it: 0.8 + 4·0.741 = 3.764 < 0.4 + 4·1.048 = 4.592.
        let visits = [2, 1];
        let totals = [1.6, 0.4];
        let uniform = [0.5, 0.5];
        assert_eq!(pick_arm(&visits, &totals, &uniform, 3.0, 1.0, 0.0), Some(0));
        assert_eq!(pick_arm(&visits, &totals, &uniform, 3.0, 4.0, 0.0), Some(1));
        // Parked arms are never picked; all parked is None.
        assert_eq!(pick_arm(&[u32::MAX, 1], &[f64::NEG_INFINITY, 0.4], &uniform, 3.0, 1.0, 0.0), Some(1));
        assert_eq!(pick_arm(&[u32::MAX], &[f64::NEG_INFINITY], &[1.0], 3.0, 1.0, 0.0), None);
    }

    #[test]
    fn priors_steer_early_visits_then_wash_out() {
        // Two arms, equal means, one visit each; the prior favours arm 1.
        let totals = [0.5, 0.5];
        let priors = [0.2, 0.8];
        assert_eq!(pick_arm(&[1, 1], &totals, &priors, 2.0, 1.0, 2.0), Some(1));
        // After arm 1 accumulates visits at the same mean, the shrinking
        // `1/(1+n)` hands the pick back to the neglected arm.
        assert_eq!(
            pick_arm(&[1, 9], &[0.5, 4.5], &priors, 10.0, 1.0, 2.0),
            Some(0),
            "prior washes out with visits"
        );
    }

    #[test]
    fn leader_decided_needs_separated_confidence_bounds() {
        // Far apart with plenty of visits: decided.
        let visits = [16, 16];
        assert!(leader_decided(&visits, &[15.2, 3.2], 32.0, 0.3), "0.95 vs 0.2, tight bounds");
        // Same means, exploration wide enough to overlap: not decided.
        assert!(!leader_decided(&visits, &[15.2, 3.2], 32.0, 2.0), "wide bounds overlap");
        // Close means: never decided at sane radii.
        assert!(!leader_decided(&visits, &[8.0, 7.8], 32.0, 0.3));
        // One live arm has no rival to overlap with: trivially decided,
        // which is the right early-stop answer for a forced move.
        assert!(leader_decided(&[4], &[2.0], 4.0, 1.0), "single live arm is decided");
    }

    #[test]
    fn top_two_means_reports_best_first_and_needs_two_live_arms() {
        assert_eq!(top_two_means(&[2, 4, 1], &[1.0, 3.2, 0.9]), Some((0.9, 0.8)));
        assert_eq!(top_two_means(&[1], &[0.5]), None);
        assert_eq!(top_two_means(&[1, u32::MAX], &[0.5, f64::NEG_INFINITY]), None);
        assert_eq!(top_two_means(&[1, 0], &[0.5, 0.0]), None, "unvisited arms are not live");
    }
}
