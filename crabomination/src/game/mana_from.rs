//! CR 601.2g — "Spend only mana produced by basic lands / Treasures to cast
//! this spell" (Imperiosaur, Security Rhox): the payment is made with every
//! other source out of reach and the floating mana, whose source is no longer
//! told, put aside.

use super::GameState;
use super::actions::PaymentReceipt;
use super::types::{GameError, GameEvent};
use crate::card::{ArtifactSubtype, CardId, CardInstance, ManaFrom, Supertype};
use crate::mana::ManaPool;

impl GameState {
    /// Piracy — may `p` tap this land of someone else's for mana with `ability`?
    pub(super) fn pirates(&self, p: usize, land: CardId, ability: &crate::effect::ActivatedAbility) -> bool {
        self.turn.pirates.contains(&p)
            && ability.tap_cost
            && super::actions::is_mana_ability(&ability.effect)
            && self.battlefield_find(land).is_some_and(|c| c.controller != p && self.is_land_now(c))
    }

    fn makes_mana_from(&self, c: &CardInstance, from: ManaFrom) -> bool {
        self.computed_permanent(c.id).is_some_and(|cp| match from {
            ManaFrom::BasicLands => self.is_land_now(c) && cp.supertypes().contains(&Supertype::Basic),
            ManaFrom::Lands => self.is_land_now(c),
            ManaFrom::Treasures => cp.subtypes().artifact_subtypes.contains(&ArtifactSubtype::Treasure),
        })
    }

    /// Run `f` with every untapped permanent of `seat`'s but `from`'s sources (which it is handed) out of reach.
    pub(super) fn with_sources_only<T>(
        &mut self,
        seat: usize,
        from: ManaFrom,
        f: impl FnOnce(&mut Self, &[CardId]) -> T,
    ) -> T {
        let allowed: Vec<CardId> =
            self.battlefield.iter().filter(|c| c.controller == seat && self.makes_mana_from(c, from)).map(|c| c.id).collect();
        let barred: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == seat && !c.tapped && !allowed.contains(&c.id))
            .map(|c| c.id)
            .collect();
        let set = |g: &mut Self, tapped: bool| {
            for id in &barred {
                if let Some(c) = g.battlefield_find_mut(*id) {
                    c.tapped = tapped;
                }
            }
        };
        // Tapped out of band, not an event: nobody saw them become tapped.
        set(self, true);
        let out = f(self, &allowed);
        set(self, false);
        out
    }

    /// Run `pay` for `seat` with only `from`'s sources; anything else that made mana fails it.
    pub(super) fn paying_only_from(
        &mut self,
        seat: usize,
        from: Option<ManaFrom>,
        pay: impl FnOnce(&mut Self) -> Result<PaymentReceipt, GameError>,
    ) -> Result<PaymentReceipt, GameError> {
        let Some(from) = from else { return pay(self) };
        let (paid, allowed, float) = self.with_sources_only(seat, from, |g, allowed| {
            let float = std::mem::replace(&mut g.players[seat].mana_pool, ManaPool::default());
            // The payer can't point at the right source, so nobody is asked to.
            let manual = std::mem::replace(&mut g.players[seat].manual_mana, false);
            let paid = pay(g);
            g.players[seat].manual_mana = manual;
            g.players[seat].mana_pool.absorb(&float);
            (paid, allowed.to_vec(), float)
        });
        let mut receipt = paid?;
        receipt.pool_before.absorb(&float);
        let stray = receipt.auto_events.iter().any(|e| match e {
            GameEvent::ManaAdded { source: Some(s), .. } | GameEvent::ColorlessManaAdded { source: Some(s), .. } => {
                !allowed.contains(s)
            }
            _ => false,
        });
        if stray { Err(GameError::SelectionRequirementViolated) } else { Ok(receipt) }
    }
}
