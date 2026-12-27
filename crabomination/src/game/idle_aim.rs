//! A headless seat's aim: a target the effect would do nothing to ranks last
//! ("gains flying" on what flies, "tap" on what is tapped, "destroy" on what is
//! indestructible). Pods; a duel keeps the picks its nets were trained on.

use crate::card::{CardInstance, CounterType, Keyword, KeywordSlice};
use crate::effect::{Effect, Selector};
use crate::game::GameState;

/// The keywords that do nothing twice.
fn once_is_enough(k: &Keyword) -> bool {
    use Keyword::*;
    matches!(
        k,
        Flying | FirstStrike | DoubleStrike | Deathtouch | Haste | Hexproof | Indestructible | Lifelink | Menace | Reach
            | Shroud | Trample | Vigilance | Defender | Unblockable | CantBlock | CantAttack | MustAttack | Fear
            | Intimidate | Shadow | Horsemanship | Skulk
    )
}

fn is_slot_zero(what: &Selector) -> bool {
    matches!(what, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. })
}

impl GameState {
    /// Whether all `eff` does to its first target would be nothing to `c`.
    pub(crate) fn aim_is_idle(&self, eff: &Effect, c: &CardInstance) -> bool {
        (self.players.len() > 2 || self.commander_game()) && self.idle_on(eff, c) == Some(true)
    }

    /// `None`: `eff` says nothing of the target.
    fn idle_on(&self, eff: &Effect, c: &CardInstance) -> Option<bool> {
        let has = |k: &Keyword| once_is_enough(k) && self.permanent_has_keyword(c.id, k);
        let every = |parts: &mut dyn Iterator<Item = Option<bool>>| {
            parts.fold(None, |all: Option<bool>, one| match (all, one) {
                (Some(a), Some(b)) => Some(a && b),
                (a, b) => a.or(b),
            })
        };
        match eff {
            Effect::Seq(v) | Effect::SlotGroups(v) | Effect::ChooseMode(v) => every(&mut v.iter().map(|e| self.idle_on(e, c))),
            Effect::PlayerChoosesOne { options, .. } => every(&mut options.iter().map(|o| self.idle_on(&o.effect, c))),
            Effect::MayDo { body, .. } | Effect::MayPay { body, else_: None, .. } => self.idle_on(body, c),
            Effect::GrantKeyword { what, keyword, .. } if is_slot_zero(what) => Some(match keyword {
                // Haste is for one that couldn't attack.
                Keyword::Haste => has(keyword) || !c.summoning_sick,
                Keyword::Reach => has(keyword) || has(&Keyword::Flying),
                Keyword::FirstStrike => has(keyword) || has(&Keyword::DoubleStrike),
                _ => has(keyword),
            }),
            Effect::GrantKeywords { what, keywords, .. } if is_slot_zero(what) => Some(keywords.iter().all(has)),
            Effect::Tap { what } if is_slot_zero(what) => Some(c.tapped),
            Effect::Untap { what, .. } if is_slot_zero(what) => Some(!c.tapped),
            Effect::Destroy { what } | Effect::DestroyNoRegen { what } if is_slot_zero(what) => {
                Some(has(&Keyword::Indestructible) || c.counter_count(CounterType::Indestructible) > 0)
            }
            e if e.requires_target() => Some(false),
            _ => None,
        }
    }
}
