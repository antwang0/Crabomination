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

impl crate::game::GameState {
    /// CR 613.7 — an ability `host` was given at `since`, its source's timestamp, is gone under a "loses all
    /// abilities" that came later (Dress Down over Snake Umbra; Humility first, and the Umbra's stands).
    /// `mana`: Blood Sun's kind of strip leaves this one.
    pub(crate) fn grant_stripped(&self, host: CardId, since: u64, mana: bool) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        if !self.lost_all_abilities(host) || self.in_layer_gather.load(Relaxed) {
            return false;
        }
        let Some(card) = self.battlefield.find_by_id(host) else { return false };
        let (fx, gates) = self.gathered_effects_and_gates_shared();
        let counts = |e: &ContinuousEffect| {
            e.timestamp > since && !(mana && matches!(e.modification, Modification::RemoveAllAbilitiesButMana))
        };
        let later: Vec<ContinuousEffect> = fx.iter().filter(|e| !is_strip(e) || counts(e)).cloned().collect();
        later.iter().any(is_strip) && apply_layers_one_gated(card, &later, gates).lost_all_abilities
    }

    /// [`live_bonus`](Self::live_bonus) for what attachment `c` gives its host's own text: nothing under a later
    /// strip of the host. An ability of the attachment's own (`triggers_on_equipment`) isn't the host's to lose.
    pub(crate) fn host_bonus<'a>(&self, c: &'a CardInstance) -> Option<&'a crate::card::EquipBonus> {
        self.live_bonus(c).filter(|b| {
            b.triggers_on_equipment || !c.attached_to.is_some_and(|h| self.grant_stripped(h, c.object_timestamp(), false))
        })
    }
}
