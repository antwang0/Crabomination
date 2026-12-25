//! What the trainer binaries share about a run rather than a net: where it
//! was when it stopped, the splits and the statistics its reads rest on.
//! Here and not in the binaries because those link no test harness.

use std::path::Path;

/// Where a run was at its last checkpoint: what a resume needs that the
/// weights don't say. The optimizer's moments aren't kept.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RunState {
    pub step: u64,
    /// The next self-play game to claim. A game is a function of its index,
    /// so starting over from 0 trains on the same games again.
    pub next_game: u64,
    /// The best held-out metric so far (`best.safetensors` has it).
    pub best: Option<f32>,
    /// Whether that is the policy agreement and not the AUC.
    pub best_policy: bool,
    /// Checkpoints scored since the best.
    pub stale: u64,
}

impl RunState {
    const FILE: &str = "run_state.json";

    /// The state of the run in `out`, if it left one.
    pub fn load(out: &Path) -> Option<RunState> {
        let text = std::fs::read_to_string(out.join(Self::FILE)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// By rename, like the checkpoint it belongs to.
    pub fn save(&self, out: &Path) -> std::io::Result<()> {
        let tmp = out.join("run_state.json.tmp");
        std::fs::write(&tmp, serde_json::to_string(self)?)?;
        std::fs::rename(&tmp, out.join(Self::FILE))
    }
}

/// Rank-based AUC. Scale-free, so the heuristic's raw score can be scored
/// against the net's probability without fitting anything. NaN when a
/// prediction isn't finite: such a net ranks nothing.
pub fn auc(it: impl Iterator<Item = (f32, f32)>) -> f32 {
    let mut v: Vec<(f32, f32)> = it.collect();
    if v.iter().any(|(p, _)| !p.is_finite()) {
        return f32::NAN;
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut pos, mut neg, mut rank_sum) = (0.0f64, 0.0f64, 0.0f64);
    // Ties share the mean rank, which is what keeps a constant predictor
    // at exactly 0.5 instead of whatever the sort order happened to be.
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j < v.len() && v[j].0 == v[i].0 {
            j += 1;
        }
        let mean_rank = (i + j + 1) as f64 / 2.0;
        for item in &v[i..j] {
            if item.1 > 0.5 {
                pos += 1.0;
                rank_sum += mean_rank;
            } else {
                neg += 1.0;
            }
        }
        i = j;
    }
    if pos == 0.0 || neg == 0.0 {
        return 0.5;
    }
    ((rank_sum - pos * (pos + 1.0) / 2.0) / (pos * neg)) as f32
}

/// Decks a distillation pool contributes, near-copies of one another.
pub const DECKS_PER_POOL: usize = 8;

/// Split `rows`, [`DECKS_PER_POOL`] to a pool in order, into (train, holdout),
/// every tenth pool held out whole.
pub fn split_by_pool<T>(rows: Vec<T>) -> (Vec<T>, Vec<T>) {
    let (mut train, mut hold) = (Vec::new(), Vec::new());
    for (i, r) in rows.into_iter().enumerate() {
        if (i / DECKS_PER_POOL).is_multiple_of(10) { hold.push(r) } else { train.push(r) }
    }
    (train, hold)
}

/// Wilson score interval (z = 1.96), same construction as bot_ladder's.
fn wilson(wins: u32, n: u32) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let z = 1.96f64;
    let (n, p) = (n as f64, wins as f64 / n as f64);
    let z2 = z * z;
    let denom = 1.0 + z2 / n;
    let center = (p + z2 / (2.0 * n)) / denom;
    let half = (z / denom) * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
    ((center - half).max(0.0), (center + half).min(1.0))
}

/// Two-sided 95% Student-t critical value: exact through 30 degrees of
/// freedom, then coarse steps (±2·se at small n overstated round 41).
fn t95(df: usize) -> f64 {
    const TABLE: [f64; 30] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179,
        2.160, 2.145, 2.131, 2.120, 2.110, 2.101, 2.093, 2.086, 2.080, 2.074, 2.069, 2.064,
        2.060, 2.056, 2.052, 2.048, 2.045, 2.042,
    ];
    match df {
        0 => f64::INFINITY,
        1..=30 => TABLE[df - 1],
        31..=40 => 2.021,
        41..=60 => 2.000,
        61..=120 => 1.980,
        _ => 1.960,
    }
}

/// A builder gate's reading of `a` against `b`: per pool, the games each won
/// and those undecided. The verdict is of the pool-level t-interval. Wilson's
/// takes games as independent, but each pool is one draw from each builder
/// (sd ~15 points between pools), so it is far too narrow and only a label.
pub fn pool_verdict(a: &str, b: &str, pools: &[[u32; 3]]) -> String {
    let [wins_a, wins_b, undecided] = [0, 1, 2].map(|k| pools.iter().map(|p| p[k]).sum::<u32>());
    let decided = wins_a + wins_b;
    let pct = 100.0 * wins_a as f64 / decided.max(1) as f64;
    let (lo, hi) = wilson(wins_a, decided);
    let shares: Vec<f64> =
        pools.iter().filter(|p| p[0] + p[1] > 0).map(|p| 100.0 * p[0] as f64 / (p[0] + p[1]) as f64).collect();
    let n = shares.len() as f64;
    let mean = shares.iter().sum::<f64>() / n.max(1.0);
    let sd = (shares.iter().map(|p| (p - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt();
    // One pool has no spread to go by, and inf * 0 is NaN.
    let half = if shares.len() < 2 { f64::INFINITY } else { t95(shares.len() - 1) * sd / n.sqrt() };
    let verdict = if mean - half > 50.0 {
        format!("the {a} builds are stronger — the pool-level interval clears 50%")
    } else if mean + half < 50.0 {
        format!("the {b} builds are stronger — the pool-level interval is below 50%")
    } else {
        "inconclusive — the pool-level interval straddles 50%".into()
    };
    format!(
        "TOTAL: {a} {wins_a} - {wins_b} {b} ({undecided} n/d) = {pct:.1}% [{:.1}%, {:.1}%] (Wilson, games as units: within these pools only)\n\
         POOLS: mean {mean:.2}% over {} pools, sd {sd:.1}, 95% t-interval [{:.2}%, {:.2}%]\n\
         verdict: {verdict}",
        lo * 100.0,
        hi * 100.0,
        shares.len(),
        mean - half,
        mean + half,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A NaN prediction never equals itself, so the tie scan stood still.
    #[test]
    fn auc_ranks_and_ends_on_a_nan() {
        let of = |v: &[(f32, f32)]| auc(v.iter().copied());
        assert_eq!(of(&[(0.1, 0.0), (0.9, 1.0)]), 1.0);
        assert_eq!(of(&[(0.5, 0.0), (0.5, 1.0)]), 0.5);
        assert!(of(&[(0.1, 0.0), (f32::NAN, 1.0), (0.9, 1.0)]).is_nan());
    }

    #[test]
    fn a_run_state_survives_its_file() {
        let out = std::env::temp_dir().join(format!("crab-run-state-{}", std::process::id()));
        std::fs::create_dir_all(&out).unwrap();
        assert_eq!(RunState::load(&out), None);
        let state = RunState { step: 4000, next_game: 812, best: Some(0.8125), best_policy: false, stale: 2 };
        state.save(&out).unwrap();
        assert_eq!(RunState::load(&out), Some(state));
        let unscored = RunState { step: 1, ..RunState::default() };
        unscored.save(&out).unwrap();
        assert_eq!(RunState::load(&out), Some(unscored));
        std::fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn no_pool_is_on_both_sides_of_the_distillation_split() {
        let rows: Vec<usize> = (0..30 * DECKS_PER_POOL).map(|i| i / DECKS_PER_POOL).collect();
        let (train, hold) = split_by_pool(rows);
        assert_eq!((train.len(), hold.len()), (27 * DECKS_PER_POOL, 3 * DECKS_PER_POOL));
        assert!(hold.iter().all(|pool| !train.contains(pool)));
    }

    /// 12 pools far apart: games as units clear 50 %, the pools don't.
    #[test]
    fn a_gate_verdict_goes_by_pools_not_games() {
        let wide: Vec<[u32; 3]> = (0..12).map(|i| if i % 2 == 0 { [700, 100, 0] } else { [180, 620, 0] }).collect();
        let (lo, _) = wilson(12 * 440, 12 * 800);
        assert!(lo > 0.5);
        assert!(pool_verdict("net", "static", &wide).contains("verdict: inconclusive"));
        let clear = [[450, 350, 0], [460, 340, 1], [440, 360, 0]];
        assert!(pool_verdict("net", "static", &clear).contains("verdict: the net builds are stronger"));
        assert!(pool_verdict("net", "static", &clear[..1]).contains("verdict: inconclusive"));
    }
}
