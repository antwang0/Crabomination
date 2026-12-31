//! `CRAB_POD_RELOAD=<n>`: before every `n`th pod action the state is
//! serialized and read back, the same action is applied to both copies, and a
//! difference in the serialized results is printed with its JSON paths. A
//! remote bot, a crash export and a debug load all play on from a reloaded
//! `GameState`, so a `#[serde(skip)]` field still live between two actions is
//! a different game. The played copy is never the reloaded one: a probed run
//! is the run it always was. `CRAB_POD_RELOAD_DUMP=<dir>` writes both results
//! of the first difference there, to read side by side.

use serde_json::Value;

use crate::decision::DecisionAnswer;
use crate::game::types::ResumeContext;
use crate::game::{GameAction, GameState};

thread_local! {
    /// A test's rate: a difference panics instead of printing.
    static STRICT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_strict(rate: Option<usize>) {
    STRICT.with(|s| s.set(rate));
}

/// The probe's stride, read once a game (`None`: off).
pub(crate) fn rate() -> Option<usize> {
    static RATE: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    STRICT.with(|s| s.get()).or_else(|| {
        *RATE.get_or_init(|| std::env::var("CRAB_POD_RELOAD").ok().and_then(|s| s.parse().ok()).filter(|&n| n > 0))
    })
}

/// A reloaded copy of the state an action is about to be applied to. The RNG
/// position is left out of a snapshot on purpose, so it is carried by hand.
pub(crate) struct Reloaded {
    state: GameState,
    action: GameAction,
}

impl Reloaded {
    pub(crate) fn of(g: &GameState, action: &GameAction) -> Result<Self, String> {
        let json = serde_json::to_string(g).map_err(|e| format!("does not serialize: {e}"))?;
        let state: GameState = serde_json::from_str(&json).map_err(|e| format!("does not read back: {e}"))?;
        state.rng.reseed(g.rng.position());
        Ok(Self { state, action: action.clone() })
    }

    /// The first few differences between `played` (the live copy, after the
    /// action) and this copy after the same action, its first `people` seats asked what the played one's were.
    pub(crate) fn differences(mut self, played: &GameState, people: usize) -> Vec<String> {
        if let Err(e) = super::person::perform(&mut self.state, self.action, people) {
            return vec![format!("the reloaded copy refuses the action: {e:?}")];
        }
        // The played copy may be the bot's own dry run, which takes no further targets without being asked.
        while played.pending_decision.is_none()
            && matches!(self.state.pending_decision.as_ref().map(|p| &p.resume), Some(ResumeContext::CastExtraTargetPick { .. }))
        {
            if let Err(e) = self.state.submit_decision(DecisionAnswer::DeclineTarget) {
                return vec![format!("the reloaded copy wants another target: {e:?}")];
            }
        }
        let (Ok(a), Ok(b)) = (serde_json::to_value(played), serde_json::to_value(&self.state)) else {
            return vec!["the result does not serialize".into()];
        };
        let mut out = Vec::new();
        diff("", &a, &b, &mut out);
        if let (false, Ok(dir)) = (out.is_empty(), std::env::var("CRAB_POD_RELOAD_DUMP")) {
            for (name, v) in [("played", &a), ("reloaded", &b)] {
                let _ = std::fs::write(format!("{dir}/{name}.json"), v.to_string());
            }
        }
        if played.rng.position() != self.state.rng.position() {
            out.push("rng position".into());
        }
        out
    }
}

pub(crate) fn report(line: String) {
    if STRICT.with(|s| s.get()).is_some() {
        panic!("{line}");
    }
    eprintln!("RELOAD {line}");
}

/// Paths where `a` (played) and `b` (reloaded) differ, eight at most. A list
/// holding the same entries in another order is a hash set's, not a difference.
fn diff(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    if a == b || out.len() >= 8 {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                diff(&format!("{path}.{k}"), v, y.get(k).unwrap_or(&Value::Null), out);
            }
            for (k, v) in y.iter().filter(|(k, _)| !x.contains_key(*k)) {
                diff(&format!("{path}.{k}"), &Value::Null, v, out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            let sorted = |v: &[Value]| {
                let mut s: Vec<String> = v.iter().map(Value::to_string).collect();
                s.sort_unstable();
                s
            };
            if sorted(x) == sorted(y) {
                return;
            }
            for (i, (v, w)) in x.iter().zip(y).enumerate() {
                diff(&format!("{path}[{i}]"), v, w, out);
            }
        }
        _ => {
            let short = |v: &Value| v.to_string().chars().take(120).collect::<String>();
            out.push(format!("{path}: played {} reloaded {}", short(a), short(b)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{TurnStep, multi_player_game};

    /// The probe's own control: a copy that plays on differently is named by
    /// the path that moved, and one that doesn't is silent.
    #[test]
    fn a_difference_is_named_by_its_path() {
        let mut g = multi_player_game(3);
        g.step = TurnStep::PreCombatMain;
        let pass = GameAction::PassPriority;
        let mut played = g.clone();
        played.perform_action(pass.clone()).expect("pass");
        assert!(Reloaded::of(&g, &pass).expect("reloads").differences(&played, 0).is_empty());
        played.players[2].life -= 1;
        let found = Reloaded::of(&g, &pass).expect("reloads").differences(&played, 0);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with(".players[2].life"), "{found:?}");
    }
}
