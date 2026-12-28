//! CR 608.2c — "destroy / exile / return any number of target …" is one
//! instruction: what it names goes at once, so each hears the others go and
//! "one or more" hears them together. An `Effect::ApplyToTargets` whose body
//! only moves its target runs as one move of them all.

use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crate::game::types::Target;

fn is_slot_0(s: &Selector) -> bool {
    matches!(s, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. })
}

/// `who`, as asked of each of several cards.
fn of_each(who: &PlayerRef) -> Option<PlayerRef> {
    match who {
        PlayerRef::You | PlayerRef::OwnerOfMoved => Some(who.clone()),
        PlayerRef::OwnerOf(s) if is_slot_0(s) || matches!(**s, Selector::LastMoved) => Some(PlayerRef::OwnerOfMoved),
        _ => None,
    }
}

/// `body`, written for target 0, done to all of `targets` at once; `None` if it does more than move it, or somewhere that has an order.
pub(super) fn over_all<'a>(body: &Effect, targets: impl Iterator<Item = &'a Target>) -> Option<Effect> {
    let (Effect::Destroy { what } | Effect::DestroyNoRegen { what } | Effect::Exile { what } | Effect::Move { what, .. }) = body else {
        return None;
    };
    if !is_slot_0(what) {
        return None;
    }
    let to = match body {
        Effect::Move { to, .. } => Some(match to {
            ZoneDest::Hand(who) => ZoneDest::Hand(of_each(who)?),
            ZoneDest::Battlefield { controller, tapped } => ZoneDest::Battlefield { controller: of_each(controller)?, tapped: *tapped },
            ZoneDest::Exile | ZoneDest::ExileWithSourceStamp | ZoneDest::Graveyard => to.clone(),
            _ => return None,
        }),
        _ => None,
    };
    let ids = targets.map(|t| if let Target::Permanent(id) = t { Some(*id) } else { None }).collect::<Option<Vec<_>>>()?;
    let what = Selector::ExactObjects(ids);
    Some(match body {
        Effect::Destroy { .. } => Effect::Destroy { what },
        Effect::DestroyNoRegen { .. } => Effect::DestroyNoRegen { what },
        Effect::Exile { .. } => Effect::Exile { what },
        _ => Effect::Move { what, to: to? },
    })
}
