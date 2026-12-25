//! What pays a cost, and the person who picks it: one permanent per attack cost,
//! `n` of the cards an effect allows, a flashback's X no mana pays.

use super::{GameError, GameState};
use crate::card::{AdditionalCastCost as A, CardId, CardInstance, SelectionRequirement as R};

impl GameState {
    /// CR 508.1g — the `n` permanents matching `filter` that `p` spends on
    /// `attacker`'s attack cost, added to `spent` (one permanent pays one cost).
    /// A person picks; any other seat gives the first ones.
    pub(crate) fn pick_attack_cost(
        &mut self,
        p: usize,
        attacker: CardId,
        filter: &R,
        n: u32,
        prompt: &str,
        spent: &mut Vec<CardId>,
    ) -> Result<(), GameError> {
        let legal: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| {
                let t = super::types::Target::Permanent(c.id);
                c.controller == p && !spent.contains(&c.id) && self.evaluate_requirement_static(filter, &t, p, Some(attacker))
            })
            .map(|c| c.id)
            .collect();
        if legal.len() < n as usize {
            return Err(GameError::CannotAttack(attacker));
        }
        match self.person_pays_with(p, prompt, &legal, n) {
            Some(picked) => spent.extend(picked),
            None => spent.extend(&legal[..n as usize]),
        }
        Ok(())
    }

    /// CR 601.2b / 601.2h — which `count` of `ids` a person pays a cost with;
    /// `None` for any other seat, and when there is nothing to choose.
    pub(crate) fn person_pays_with(&mut self, p: usize, prompt: &str, ids: &[CardId], count: u32) -> Option<Vec<CardId>> {
        let n = count as usize;
        self.person_picks(p, None, prompt, ids, (n, n), crate::decision::PickValue::Cost)
    }

    /// The `n` of `ids` a cost is paid with: a person's pick, else the first.
    pub(crate) fn pays_with(&mut self, p: usize, prompt: &str, mut ids: Vec<CardId>, n: usize) -> Vec<CardId> {
        if let Some(picked) = self.person_pays_with(p, prompt, &ids, n as u32) {
            return picked;
        }
        ids.truncate(n);
        ids
    }

    /// `p`'s permanents that could pay a cost over `filter`, cheapest first.
    pub(crate) fn permanents_for_cost(&self, p: usize, filter: &R, sacrifice: bool) -> Vec<CardId> {
        if !self.poses_to_anyone() {
            return Vec::new();
        }
        let mut cands: Vec<&CardInstance> = self
            .battlefield
            .iter()
            .filter(|c| {
                c.controller == p
                    && self.evaluate_requirement_static(filter, &super::types::Target::Permanent(c.id), p, None)
                    && (!sacrifice || self.sacrificeable_for_cost(c))
            })
            .collect();
        cands.sort_by_key(|c| (!c.is_token, c.definition.cost.cmc(), c.power()));
        cands.iter().map(|c| c.id).collect()
    }

    /// For a flashback whose X only an additional cost pays (Conflagrate's
    /// discards): the most `p` could pay, and what a headless seat spends.
    pub fn flashback_cost_x(&self, p: usize, card: &CardInstance) -> Option<(u32, u32)> {
        card.definition.flashback_additional_cost.iter().find_map(|c| match c {
            A::DiscardXFromCost | A::DiscardXMatchingFromCost { .. } | A::DiscardXRandomFromCost => {
                let n = self.players[p].hand.len() as u32;
                Some((n, n.div_ceil(2)))
            }
            A::PayLifeX => {
                let n = self.players[p].life.max(0) as u32;
                Some((n, n / 4))
            }
            A::ExileFromGraveyardXFromCost { filter } => {
                let n = self.players[p]
                    .graveyard
                    .iter()
                    .filter(|g| g.id != card.id && self.evaluate_requirement_on_card(filter, g, p))
                    .count() as u32;
                Some((n, n))
            }
            A::SacrificeXFromCost { filter } => {
                let mine = self.battlefield.iter().filter(|b| b.controller == p);
                let n = mine.filter(|b| self.evaluate_requirement_static_on(filter, b, p, None)).count() as u32;
                Some((n, n / 2))
            }
            A::RemoveLoyaltyXFromCost => Some((self.loyalty_controlled(p), self.spare_loyalty(p))),
            _ => None,
        })
    }
}
