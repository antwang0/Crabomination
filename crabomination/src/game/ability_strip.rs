//! CR 113.10b — which permanents a layer-6 "loses all abilities" reaches, without a
//! layer pass for those it can't. Nearly every strip names its permanent (an Aura, Turn
//! to Frog), and every read of a static asks: past a thousand copied tokens (Biowaste
//! Blob) one pass per token per read took minutes.

use super::layers::{AffectedPermanents, ContinuousEffect, Modification, SecondPass, apply_layers_one_gated};
use crate::card::{CardId, CardInstance};
use smallvec::SmallVec;

pub(crate) fn is_strip(e: &ContinuousEffect) -> bool {
    matches!(e.modification, Modification::RemoveAllAbilities | Modification::RemoveAllAbilitiesButMana)
}

/// Whom the strips of an effect set may reach.
pub(crate) enum Reach {
    Named(SmallVec<[CardId; 4]>),
    /// A filter, which the layers decide (Blood Moon, Humility).
    Anyone,
}

impl Reach {
    pub(crate) fn of(fx: &[ContinuousEffect]) -> Self {
        let mut named = SmallVec::new();
        for e in fx.iter().filter(|e| is_strip(e)) {
            match &e.affected {
                AffectedPermanents::Source => named.push(e.source),
                AffectedPermanents::Specific(ids) => named.extend(ids.iter().copied()),
                _ => return Reach::Anyone,
            }
        }
        Reach::Named(named)
    }

    pub(crate) fn may_reach(&self, id: CardId) -> bool {
        match self {
            Reach::Named(ids) => ids.contains(&id),
            Reach::Anyone => true,
        }
    }
}

/// The permanents of `battlefield` that `fx` strips of every ability.
pub(crate) fn stripped_by<'a>(battlefield: impl Iterator<Item = &'a CardInstance>, fx: &[ContinuousEffect]) -> Vec<CardId> {
    let reach = Reach::of(fx);
    if matches!(&reach, Reach::Named(ids) if ids.is_empty()) {
        return Vec::new();
    }
    let gates = SecondPass::of(fx);
    battlefield
        .filter(|c| reach.may_reach(c.id) && apply_layers_one_gated(c, fx, gates).lost_all_abilities)
        .map(|c| c.id)
        .collect()
}
