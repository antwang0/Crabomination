//! Opt-in FRA gauntlet challenger. A frozen V9 base with a learned
//! action-value residual and a within-menu advantage head.
use crate::{
    game::{GameAction, GameState},
    server::{bot::BotStep, decision, net_eval},
};
use serde::Deserialize;
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

/// A specialist may change exactly one part of a play already chosen by V9.
/// Timing may defer that play once. It never invents an action on a pass.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Task {
    Target,
    Payment,
    Timing,
}

impl Task {
    fn accepts(self, original: &GameAction, arm: &super::graveyard_audit::Arm) -> bool {
        use GameAction::{ActivateAbility, CastFlashback, PassPriority};
        if !matches!(original, ActivateAbility { .. } | CastFlashback { .. }) {
            return false;
        }
        match self {
            Self::Timing => matches!(arm.action, PassPriority),
            Self::Payment => arm.exile.is_some() && arm.action == *original,
            Self::Target => {
                if arm.exile.is_some() {
                    return false;
                }
                // Compare the full action with only the single target replaced.
                let mut other = arm.action.clone();
                match (original, &mut other) {
                    (
                        ActivateAbility {
                            target: Some(t), ..
                        },
                        ActivateAbility {
                            target: Some(u), ..
                        },
                    )
                    | (
                        CastFlashback {
                            target: Some(t), ..
                        },
                        CastFlashback {
                            target: Some(u), ..
                        },
                    ) => *u = t.clone(),
                    _ => return false,
                }
                other == *original && arm.action != *original
            }
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Model {
    version: u32,
    task: Option<Task>,
    mana: bool,
    yard: bool,
    margin: f32,
    ids: Vec<u32>,
    hidden: Vec<Vec<f32>>,
    bias: Vec<f32>,
    heads: Vec<[f32; 2]>,
    intercept: [f32; 2],
    probe: Vec<f32>,
    expected: [f32; 2],
}
static NET: OnceLock<Model> = OnceLock::new();
static COUNTS: [[AtomicUsize; 2]; 3] = [const { [const { AtomicUsize::new(0) }; 2] }; 3];
pub(super) fn model() -> Option<&'static Model> {
    NET.get()
}
pub fn install(path: &str) {
    let m: Model =
        serde_json::from_slice(&std::fs::read(path).expect("read V10")).expect("decode V10");
    assert_eq!(m.version, 1);
    let n = 54 + 3 * m.ids.len();
    assert!(m.hidden.len() == m.bias.len() && !m.bias.is_empty() && m.heads.len() == m.bias.len());
    assert!(m.hidden.iter().all(|w| w.len() == n) && m.probe.len() == n);
    let y = m.forward(&m.probe);
    assert!(
        y.iter().zip(m.expected).all(|(a, b)| (a - b).abs() < 1e-4),
        "V10 prediction mismatch"
    );
    assert!(NET.set(m).is_ok());
}
pub fn report() {
    if model().is_some() {
        for (name, c) in ["land", "yard", "mill"].into_iter().zip(&COUNTS) {
            eprintln!("v10 {name} {} {}", c[0].load(Relaxed), c[1].load(Relaxed));
        }
    }
}
impl Model {
    fn forward(&self, x: &[f32]) -> [f32; 2] {
        let mut y = self.intercept;
        for ((w, b), h) in self.hidden.iter().zip(&self.bias).zip(&self.heads) {
            let z = (w.iter().zip(x).map(|(a, b)| a * b).sum::<f32>() + b).tanh();
            y[0] += z * h[0];
            y[1] += z * h[1];
        }
        y
    }
    pub(super) fn choose(&self, g: &GameState, seat: usize, step: BotStep) -> BotStep {
        if self.task.is_some()
            && !matches!(
                &step.action,
                GameAction::ActivateAbility { .. } | GameAction::CastFlashback { .. }
            )
        {
            return step;
        }
        let Some(mut arms) =
            super::graveyard_audit::menu(g, seat, &step.action, self.mana, self.yard)
        else {
            return step;
        };
        if let Some(task) = self.task {
            let mut original = true;
            arms.retain(|arm| std::mem::take(&mut original) || task.accepts(&step.action, arm));
            if arms.len() < 2 {
                return step;
            }
        }
        let group = match step.action {
            GameAction::PlayLand(_) => 0,
            GameAction::CastPrepareSpell { .. } => 2,
            _ => 1,
        };
        COUNTS[group][0].fetch_add(1, Relaxed);
        let root = crate::server::encode::encode_state(g, seat, net_eval::vocab());
        let base = net_eval::win_prob(g, seat, net_eval::SLOT_BEST).expect("V9 net missing");
        let eligible = root
            .group(crabomination_nn::G_GY_SELF)
            .iter()
            .filter(|o| o.feats[1] == 1. && o.feats[0] <= 0.375)
            .count();
        let score = |arm: &super::graveyard_audit::Arm| {
            let f = decision::action_features(g, seat, &arm.action, arm.exile);
            let mut x = Vec::with_capacity(54 + 3 * self.ids.len());
            for kind in [
                "land",
                "pass",
                "spell",
                "activate",
                "flashback",
                "prepare",
                "other",
            ] {
                x.push(u8::from(f["kind"] == kind) as f32);
            }
            for k in ["available", "refreshed", "missing"] {
                for v in f[k].as_array().unwrap() {
                    x.push(v.as_f64().unwrap() as f32 / 10.);
                }
            }
            for (k, scale) in [
                ("tapped", 1.),
                ("untapped", 10.),
                ("fixing", 5.),
                ("live_fixing", 5.),
                ("now", 7.),
                ("next", 7.),
                ("stranded", 10.),
                ("flashback", 5.),
                ("yard_cast", 5.),
                ("yard_activate", 5.),
                ("creatures", 10.),
                ("best_creature_mv", 10.),
                ("yard_target_mv", 10.),
                ("exile_options", 10.),
                ("payment_mv", 10.),
                ("payment_live", 1.),
                ("mill", 5.),
                ("draw", 5.),
                ("library", 40.),
                ("draws_left", 40.),
            ] {
                let v = match &f[k] {
                    serde_json::Value::Bool(b) => u8::from(*b) as f32,
                    serde_json::Value::Array(v) => v.len() as f32,
                    v => v.as_f64().unwrap() as f32,
                };
                x.push(v / scale);
            }
            x.extend([
                root.global[5],
                u8::from(f["draws_left"].as_i64().unwrap() <= 2) as f32,
                eligible as f32 / 5.,
                base,
            ]);
            x.extend_from_slice(&root.global[..8]);
            for k in ["source", "target", "payment"] {
                x.extend(self.ids.iter().map(|id| u8::from(f[k] == *id) as f32));
            }
            let [residual, advantage] = self.forward(&x);
            (residual + advantage) * 0.5
        };
        let mut best = 0;
        let mut threshold = score(&arms[0]) + self.margin;
        for (i, arm) in arms.iter().enumerate().skip(1) {
            let value = score(arm);
            if value > threshold {
                threshold = value;
                best = i;
            }
        }
        if best == 0 {
            return step;
        }
        let arm = &arms[best];
        let mut after = g.clone();
        if let Some(id) = arm.exile {
            after.scratch.pending_ability_exile_other = Some(vec![id]);
        }
        if after.perform_action(arm.action.clone()).is_err()
            || arm
                .exile
                .is_some_and(|id| after.players[seat].graveyard.iter().any(|c| c.id == id))
        {
            return step;
        }
        COUNTS[group][1].fetch_add(1, Relaxed);
        BotStep {
            action: arm.action.clone(),
            settled: Some(Box::new(after)),
        }
    }
}
