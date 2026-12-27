//! `meta_sweep wild`: a person who answers badly. Whatever legal answers they give, the game takes them, comes to an end of its
//! questions, loses no card, and leaves the state-based actions nothing to do.

use super::*;
use crabomination::decision::{LearnChoice, ScryMode};

thread_local! {
    /// How they answer: 0 as they would not, 1 the last and the most, and a seed from there on.
    static TEMPER: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

pub fn answering() -> bool { TEMPER.get().is_some() }

/// A number below `n`: the first, the last, or any.
fn pick(n: usize) -> usize {
    let t = TEMPER.get().unwrap_or(0);
    if n <= 1 || t == 0 { return 0; }
    if t == 1 { return n - 1; }
    let next = t.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) | 2;
    TEMPER.set(Some(next));
    (next >> 33) as usize % n
}

/// `n` of them, from the front, the back, or anywhere.
fn some<T: Clone>(from: &[T], n: usize) -> Vec<T> {
    let mut left = from.to_vec();
    (0..n.min(left.len())).map(|_| { let i = pick(left.len()); left.remove(i) }).collect()
}

pub fn answer_of(d: &Decision) -> DecisionAnswer {
    let ids = |v: &[(CardId, String)]| v.iter().map(|c| c.0).collect::<Vec<_>>();
    match d {
        Decision::ChooseTarget { legal, optional, .. } => match pick(legal.len() + usize::from(*optional)) {
            0 if *optional => DecisionAnswer::DeclineTarget,
            i => DecisionAnswer::Target(legal[i - usize::from(*optional)].clone()),
        },
        Decision::ChooseMode { num_modes, .. } => DecisionAnswer::Mode(pick(*num_modes)),
        Decision::ChooseColor { legal, .. } if !legal.is_empty() => DecisionAnswer::Color(legal[pick(legal.len())]),
        Decision::Scry { cards, mode, .. } => {
            let keep = if *mode == ScryMode::Rearrange { cards.len() } else { cards.len() - pick(cards.len() + 1) };
            let kept_top = some(&ids(cards), keep);
            let bottom = ids(cards).into_iter().filter(|c| !kept_top.contains(c)).collect();
            DecisionAnswer::ScryOrder { kept_top, bottom }
        }
        Decision::Discard { hand, count, .. } => DecisionAnswer::Discard(some(&ids(hand), *count as usize)),
        Decision::PutOnLibrary { hand, count, .. } => DecisionAnswer::PutOnLibrary(some(&ids(hand), *count)),
        Decision::SearchLibrary { candidates, eligible, .. } => {
            let from = eligible.clone().unwrap_or_else(|| ids(candidates));
            DecisionAnswer::Search(pick(from.len() + 1).checked_sub(1).map(|i| from[i]))
        }
        Decision::OptionalTrigger { .. } | Decision::CommanderRedirect { .. } => DecisionAnswer::Bool(pick(2) == 1),
        Decision::OrderTriggers { triggers, .. } => DecisionAnswer::TriggerOrder(some(&(0..triggers.len()).map(|i| triggers[i].0).collect::<Vec<_>>(), triggers.len())),
        Decision::Learn { lessons, hand, .. } => DecisionAnswer::Learn(match pick(3) {
            1 if !lessons.is_empty() => LearnChoice::FetchLesson(lessons[pick(lessons.len())].0),
            2 if !hand.is_empty() => LearnChoice::Rummage { discard: hand[pick(hand.len())].0 },
            _ => LearnChoice::Decline,
        }),
        Decision::DivideDamage { total, targets, .. } if *total as usize >= targets.len() && !targets.is_empty() => {
            let mut parts = vec![1u32; targets.len()];
            for _ in targets.len()..*total as usize { parts[pick(targets.len())] += 1; }
            DecisionAnswer::DamageDivision(parts)
        }
        Decision::ChooseLegendToKeep { duplicates, .. } => DecisionAnswer::KeptLegend(duplicates[pick(duplicates.len())].0),
        Decision::ChooseAmount { max, .. } => DecisionAnswer::Amount(pick((*max).min(9) as usize + 1) as u32),
        Decision::ChooseOption { options, .. } => DecisionAnswer::Amount(pick(options.len()) as u32),
        Decision::ChooseCards { candidates, eligible, min, max, .. } => {
            let from = eligible.clone().unwrap_or_else(|| ids(candidates));
            let n = *min as usize + pick((*max).min(from.len() as u32).saturating_sub(*min) as usize + 1);
            DecisionAnswer::Cards(some(&from, n))
        }
        _ => Yes.decide(d),
    }
}

pub fn wild(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut out = vec![];
    for temper in [0, 1, 2, 90, 7000] {
        TEMPER.set(None);
        let mut b = whole::crossed(def, ev);
        for p in &mut b.g.players { p.wants_ui = true; }
        let before = whole::names(&b.g);
        REFUSED.set(None);
        TEMPER.set(Some(temper));
        let done = whole::go(&mut b, ev);
        TEMPER.set(None);
        if done.is_none() {
            if let Some(why) = REFUSED.take() { out.push(format!("{temper}: {}", why.chars().take(500).collect::<String>())); }
            continue;
        }
        if b.g.is_game_over() || b.g.players.iter().any(|p| !p.is_alive()) { continue; }
        out.extend(whole::misplaced(&b.g, &before).into_iter().map(|l| format!("{temper}: {l}")));
        let was = digest(&b.g, &b.seat, &[]);
        b.g.check_state_based_actions();
        out.extend(diff(was, digest(&b.g, &b.seat, &[])).into_iter().flatten().map(|l| format!("{temper}: unsettled {l}")));
    }
    (!out.is_empty()).then_some(out)
}
