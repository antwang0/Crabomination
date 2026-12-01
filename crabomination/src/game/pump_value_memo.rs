//! The layer gather's `PumpPTByValue` counts, shared across sources: a value
//! that reads only its controller's board (Improvised Arsenal's "+1/+0 for each
//! artifact you control") answers the same for every copy, so one gather pays
//! one count per (value, controller), not one per copy. A pod game minted ~300
//! Arsenal tokens and spent ~18 s a decision re-counting a 720-object board.

use crate::card::SelectionRequirement as R;
use crate::effect::{Selector, Value};

/// True when `v` reads nothing about its source — only constants and counts of
/// permanents filtered by type, color and controller (relative to the
/// controller the context names), so two sources with one controller agree.
pub(crate) fn controller_only(v: &Value) -> bool {
    match v {
        Value::Const(_) => true,
        Value::CountOf(sel) => matches!(&**sel, Selector::EachPermanent(r) if req_controller_only(r)),
        _ => false,
    }
}

fn req_controller_only(r: &R) -> bool {
    match r {
        R::And(a, b) | R::Or(a, b) => req_controller_only(a) && req_controller_only(b),
        R::Not(a) => req_controller_only(a),
        R::Any
        | R::Creature
        | R::Artifact
        | R::Enchantment
        | R::Planeswalker
        | R::Permanent
        | R::Land
        | R::Nonland
        | R::Noncreature
        | R::IsToken
        | R::HasCardType(_)
        | R::HasCreatureType(_)
        | R::HasColor(_)
        | R::ControlledByYou
        | R::ControlledByOpponent => true,
        _ => false,
    }
}

/// One memoized answer: `(power, toughness, controller, (p, t))`.
type Entry<'a> = (&'a Value, &'a Value, usize, (i32, i32));

/// One gather's answers: `(power, toughness, controller) -> (p, t)`.
#[derive(Default)]
pub(crate) struct PumpValueMemo<'a>(smallvec::SmallVec<[Entry<'a>; 4]>);

impl<'a> PumpValueMemo<'a> {
    /// The memoized pair, else `eval`'s (stored when both values qualify).
    pub(crate) fn get_or(
        &mut self,
        power: &'a Value,
        toughness: &'a Value,
        controller: usize,
        eval: impl FnOnce() -> (i32, i32),
    ) -> (i32, i32) {
        if !(controller_only(power) && controller_only(toughness)) {
            return eval();
        }
        if let Some(&(.., pt)) =
            self.0.iter().find(|(p, t, c, _)| *c == controller && *p == power && *t == toughness)
        {
            return pt;
        }
        let pt = eval();
        if self.0.len() < 8 {
            self.0.push((power, toughness, controller, pt));
        }
        pt
    }
}
