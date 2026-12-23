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
    fn makes_mana_from(&self, c: &CardInstance, from: ManaFrom) -> bool {
        self.computed_permanent(c.id).is_some_and(|cp| match from {
            ManaFrom::BasicLands => self.is_land_now(c) && cp.supertypes().contains(&Supertype::Basic),
            ManaFrom::Treasures => cp.subtypes().artifact_subtypes.contains(&ArtifactSubtype::Treasure),
        })
    }

    /// Run `pay` for `seat` with only `from`'s sources; anything else that made mana fails it.
    pub(super) fn paying_only_from(
        &mut self,
        seat: usize,
        from: Option<ManaFrom>,
        pay: impl FnOnce(&mut Self) -> Result<PaymentReceipt, GameError>,
    ) -> Result<PaymentReceipt, GameError> {
        let Some(from) = from else { return pay(self) };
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
        let float = std::mem::replace(&mut self.players[seat].mana_pool, ManaPool::default());
        // The payer can't point at the right source, so nobody is asked to.
        let manual = std::mem::replace(&mut self.players[seat].manual_mana, false);
        let paid = pay(self);
        self.players[seat].manual_mana = manual;
        set(self, false);
        self.players[seat].mana_pool.absorb(&float);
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
