//! CR 611.2c — "prevent all damage that would be dealt to creatures [you
//! control] this turn" changes no characteristic, so creatures that arrive
//! later are shielded too: such a group becomes per-seat `CreaturesOf` shields.

use crate::card::SelectionRequirement as R;
use crate::effect::{PlayerRef, Selector};
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::{PreventionTarget, Target};

impl GameState {
    /// The seats whose creatures `sel` names as a live group, or `None` when it
    /// is a fixed set (targets, a narrower filter).
    pub(crate) fn fog_creature_group(&self, sel: &Selector, ctx: &EffectContext) -> Option<Vec<PreventionTarget>> {
        let mine = |f: &R| matches!(f, R::And(a, b) if matches!((&**a, &**b), (R::Creature, R::ControlledByYou) | (R::ControlledByYou, R::Creature)));
        let seats: Vec<usize> = match sel {
            Selector::EachPermanent(R::Creature) => (0..self.players.len()).filter(|&p| self.players[p].is_alive()).collect(),
            Selector::EachPermanent(f) if mine(f) => vec![ctx.controller],
            Selector::ControlledBy { who: PlayerRef::You, filter: R::Creature } => vec![ctx.controller],
            _ => return None,
        };
        Some(seats.into_iter().map(PreventionTarget::CreaturesOf).collect())
    }

    /// The combat fog, met with one already up this turn: a dealer is spared
    /// only if every fog spares it.
    pub(crate) fn raise_fog(&mut self, except: Option<R>) {
        self.prevent_combat_damage_except = match (self.prevent_combat_damage_this_turn, except) {
            (false, except) => except,
            (true, Some(new)) => self.prevent_combat_damage_except.take().map(|old| if old == new { old } else { old.and(new) }),
            (true, None) => None,
        };
        self.prevent_combat_damage_this_turn = true;
    }

    /// `sel` as filters read live ("creatures without flying", "creatures
    /// target player controls"), each with the seat it is read from; `None` for
    /// targets and anything a filter alone doesn't say.
    fn group_filters(&self, sel: &Selector, ctx: &EffectContext) -> Option<Vec<(usize, R)>> {
        let (seats, filter) = match sel {
            Selector::EachPermanent(f) => (vec![ctx.controller], f.clone()),
            Selector::ControlledBy { who, filter } => {
                (self.resolve_players(who, ctx), filter.clone().and(R::ControlledByYou))
            }
            _ => return None,
        };
        Some(seats.into_iter().map(|p| (p, filter.clone())).collect())
    }

    /// CR 611.2c — [`group_filters`](Self::group_filters) with "you" pinned to
    /// its seat, where the filter is one the layers can read.
    pub(crate) fn live_groups(&self, sel: &Selector, ctx: &EffectContext) -> Option<Vec<R>> {
        let groups = self.group_filters(sel, ctx)?;
        groups
            .into_iter()
            .map(|(p, f)| (crate::game::layer_filter_is_expressible(&f) && !format!("{f:?}").contains("OtherThanSource")).then(|| pin_you(&f, p as u8, &[])))
            .collect()
    }

    /// CR 615 — a filter-described "prevent all damage that would be dealt to
    /// …" covers `id` (Ethersworn Shieldmage).
    pub(crate) fn all_damage_to_matches_a_shield(&self, id: crate::card::CardId) -> bool {
        !self.all_damage_prevented_to_matching_this_turn.is_empty()
            && self.all_damage_prevented_to_matching_this_turn.iter().any(|(seat, f)| {
                self.evaluate_requirement_static(f, &crate::game::types::Target::Permanent(id), *seat, None)
            })
    }
}

/// `f` with "you" and "your opponents" pinned to `seat`, for a filter read
/// from another controller's side.
pub(crate) fn pin_you(f: &R, seat: u8, aimed: &[Target]) -> R {
    use std::sync::Arc;
    match f {
        R::ControlledByYou => R::ControlledBySeat(seat),
        // "By creatures target opponent controls" (Encircling Fissure).
        R::SameControllerAsTargetSlot(slot) if let Some(Target::Player(p)) = aimed.get(*slot as usize) => R::ControlledBySeat(*p as u8),
        R::ControlledByOpponent => R::Not(Arc::new(R::ControlledBySeat(seat))),
        R::And(a, b) => R::And(Arc::new(pin_you(a, seat, aimed)), Arc::new(pin_you(b, seat, aimed))),
        R::Or(a, b) => R::Or(Arc::new(pin_you(a, seat, aimed)), Arc::new(pin_you(b, seat, aimed))),
        R::Not(a) => R::Not(Arc::new(pin_you(a, seat, aimed))),
        other => other.clone(),
    }
}

/// Any of `groups`; no group matches nothing.
pub(crate) fn any_group(groups: Vec<R>) -> R {
    groups.into_iter().reduce(R::or).unwrap_or(R::Any.negate())
}
