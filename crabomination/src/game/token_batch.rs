//! "Create N tokens" through the token multipliers (CR 111.1 / 614.16:
//! Doubling Season, Anointed Procession, Parallel Lives, Ojer Taq's tripler).
//! The per-token replacements (Divine Visitation, Jinnie Fay, the steals) and
//! the bookkeeping live in the mint funnel, `mint_token_with_counters`; the
//! multiplier lives here, sized once per batch by `scaled_token_count`. A site
//! that attacks, blocks or attaches with the new tokens iterates the ids.

use super::GameState;
use super::types::GameEvent;
use crate::card::{CardDefinition, CardId};

impl GameState {
    /// Mint `base` copies of `def` for `controller`, scaled by the
    /// controller's token multipliers, and return the new tokens' ids (a
    /// stolen or replaced mint still reports the id the funnel returned).
    pub(crate) fn mint_tokens_scaled(
        &mut self,
        def: std::sync::Arc<CardDefinition>,
        controller: usize,
        base: u32,
        tapped: bool,
        events: &mut Vec<GameEvent>,
    ) -> Vec<CardId> {
        let n = self.scaled_token_count(controller, base, def.is_creature());
        self.mint_tokens_exact(def, controller, n, tapped, events)
    }

    /// Mint exactly `n` copies of `def` (already scaled). CR 614.16 / 111.1 —
    /// an effect that creates tokens in several groups ("for each opponent",
    /// "for each attacker") is one creation event: size every group *before*
    /// minting any, or a copied doubler (a myriad Mondrak) scales its own event.
    pub(crate) fn mint_tokens_exact(
        &mut self,
        def: std::sync::Arc<CardDefinition>,
        controller: usize,
        n: u32,
        tapped: bool,
        events: &mut Vec<GameEvent>,
    ) -> Vec<CardId> {
        (0..n).map(|_| self.mint_token_onto_battlefield(def.clone(), controller, tapped, events)).collect()
    }

    /// CR 614.13 — a printed one-token mint a doubler made several of: record
    /// the twins so `Selector::LastCreatedToken` names each (else clear them).
    pub(crate) fn record_token_twins(&mut self, minted: &[CardId]) {
        if minted.len() > 1 {
            self.scratch.last_token_twins.clear();
            self.scratch.last_token_twins.extend_from_slice(minted);
        } else if !self.scratch.last_token_twins.is_empty() {
            self.scratch.last_token_twins.clear();
        }
    }
}
