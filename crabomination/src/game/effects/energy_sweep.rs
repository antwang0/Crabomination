//! A headless seat's "pay any amount of {E}" when the payoff is a sweep scaled
//! by the payment — damage to each creature (Territorial Aetherkite) or
//! destroying each permanent with mana value at most the payment (Wrath of the
//! Skies): the amount that kills the most opposing mana value net of its own,
//! the smallest such, instead of all of it (which can wipe its own board).

use super::EffectContext;
use crate::card::SelectionRequirement;
use crate::effect::{Effect, Predicate, Selector, Value};
use crate::game::GameState;

/// What a paid sweep compares the payment against.
#[derive(Clone, Copy)]
pub(super) enum SweepKind {
    /// Damage equal to the payment: kills toughness left ≤ n.
    Damage,
    /// "Destroy each … with mana value ≤ the amount paid".
    DestroyManaValue,
}

/// The each-permanent filter of the sweep a "pay any amount of {E}" buys,
/// looking through the reflexive "when you do" wrapping (Territorial
/// Aetherkite pays into `If` / `WithX` / `ReflexiveTrigger`).
pub(super) fn energy_sweep_filter(then: &Effect) -> Option<(&SelectionRequirement, SweepKind)> {
    match then {
        Effect::DealDamage { to: Selector::EachPermanent(filter), amount: Value::EnergyPaidThisEffect | Value::XFromCost } => {
            return Some((filter, SweepKind::Damage));
        }
        Effect::ForEach { selector: Selector::EachPermanent(filter), body } => {
            if let Effect::If { cond: Predicate::ValueAtMost(Value::ManaValueOf(what), Value::EnergyPaidThisEffect), then, .. } =
                &**body
                && matches!(**what, Selector::TriggerSource)
                && matches!(**then, Effect::Destroy { what: Selector::TriggerSource })
            {
                return Some((filter, SweepKind::DestroyManaValue));
            }
        }
        _ => {}
    }
    let mut found = None;
    then.for_each_inner(&mut |c| found = found.or_else(|| energy_sweep_filter(c)));
    found
}

impl GameState {
    /// The amount to pay, or `None` when `then` is no each-permanent sweep
    /// scaled by the payment (the caller pays everything, as before).
    pub(super) fn headless_energy_sweep(&self, then: &Effect, avail: u32, ctx: &EffectContext) -> Option<u32> {
        let (filter, kind) = energy_sweep_filter(then)?;
        let me = ctx.controller;
        let hit: Vec<(i32, bool, i64)> = self
            .resolve_selector(&Selector::EachPermanent(filter.clone()), ctx)
            .into_iter()
            .filter_map(|e| {
                let c = self.battlefield_find(e.as_permanent_id()?)?;
                let cp = self.computed_permanent(c.id)?;
                let threshold = match kind {
                    SweepKind::Damage => (cp.toughness - c.damage as i32).max(0),
                    SweepKind::DestroyManaValue => c.definition.cost.cmc() as i32,
                };
                let value = i64::from(c.definition.cost.cmc()) + 1;
                Some((threshold, self.same_team(c.controller, me), value))
            })
            .collect();
        let score = |n: u32| -> i64 {
            hit.iter().filter(|h| h.0 <= n as i32).map(|h| if h.1 { -h.2 } else { h.2 }).sum()
        };
        // Strictly better only: ties keep the smaller payment.
        Some((0..=avail).fold((0, score(0)), |best, n| if score(n) > best.1 { (n, score(n)) } else { best }).0)
    }
}
