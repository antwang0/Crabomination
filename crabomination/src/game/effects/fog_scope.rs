//! CR 611.2c — "prevent all damage that would be dealt to creatures [you
//! control] this turn" changes no characteristic, so creatures that arrive
//! later are shielded too: such a group becomes per-seat `CreaturesOf` shields.

use crate::card::SelectionRequirement as R;
use crate::effect::{PlayerRef, Selector};
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::PreventionTarget;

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
}
