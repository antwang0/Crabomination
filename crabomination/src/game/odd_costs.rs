//! Costs and permissions few cards print: X loyalty from among your walkers
//! (Light Up the Night), a creature or a warped card chosen (Close Encounter),
//! one spell paid with any mana (North Star), and what Titania's Song leaves
//! behind.

use super::actions::{PaymentReceipt, PaymentSnapshot};
use super::effects::EntityRef;
use super::layers::{AffectedPermanents, ContinuousEffect, EffectDuration, Layer, Modification, PtSublayer};
use super::types::GameEvent;
use super::{GameError, GameState};
use crate::card::{AdditionalCastCost as A, CardId, CardInstance, CardType, CounterType, SelectionRequirement as R};
use crate::effect::StaticEffect;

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

    /// Loyalty counters on the planeswalkers `p` controls.
    pub(crate) fn loyalty_controlled(&self, p: usize) -> u32 {
        self.battlefield
            .iter()
            .filter(|c| c.controller == p && self.computed_has_card_type(c, CardType::Planeswalker))
            .map(|c| c.counter_count(CounterType::Loyalty))
            .sum()
    }

    pub(crate) fn remove_loyalty_among(&mut self, p: usize, count: u32, events: &mut Vec<GameEvent>) {
        for _ in 0..count {
            let Some(id) = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p && self.computed_has_card_type(c, CardType::Planeswalker))
                .max_by_key(|c| (c.counter_count(CounterType::Loyalty), std::cmp::Reverse(c.id)))
                .filter(|c| c.counter_count(CounterType::Loyalty) > 0)
                .map(|c| c.id)
            else {
                return;
            };
            if let Some(c) = self.battlefield_find_mut(id) {
                c.remove_counters(CounterType::Loyalty, 1);
            }
            events.push(GameEvent::CounterRemoved { card_id: id, counter_type: CounterType::Loyalty, count: 1 });
        }
    }

    /// The greatest power among creatures `p` controls and warped creature
    /// cards `p` owns in exile; `None` with neither.
    pub(crate) fn creature_or_warped_power(&self, p: usize) -> Option<u32> {
        let here = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && self.computed_is_creature(c))
            .map(|c| self.effective_power_on(c));
        let away = self
            .exile
            .iter()
            .filter(|c| c.owner == p && c.warped && c.definition.is_creature())
            .map(|c| c.definition.power);
        here.chain(away).max().map(|n| n.max(0) as u32)
    }

    /// For a flashback whose X only an additional cost pays (Conflagrate's
    /// discards): the most `p` could pay, and what a headless seat spends.
    pub fn flashback_cost_x(&self, p: usize, card: &CardInstance) -> Option<(u32, u32)> {
        card.definition.flashback_additional_cost.iter().find_map(|c| match c {
            A::DiscardXFromCost | A::DiscardXRandomFromCost => {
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
            A::RemoveLoyaltyXFromCost => {
                let walkers = self.battlefield.iter().filter(|c| c.controller == p && self.computed_has_card_type(c, CardType::Planeswalker));
                let n = self.loyalty_controlled(p);
                Some((n, n.saturating_sub(walkers.count() as u32)))
            }
            _ => None,
        })
    }

    /// CR 609.4b — North Star: a spell its caster can't pay for as printed is
    /// paid for with mana as though it were of any type, and uses the
    /// permission up.
    #[inline(never)]
    pub(crate) fn pay_spell_with_any_type(
        &mut self,
        payer: usize,
        cost: &crate::mana::ManaCost,
        snapshot: PaymentSnapshot,
        forced_only: bool,
        kind: &crate::mana::SpellKind,
        spend_float: Option<bool>,
    ) -> Result<PaymentReceipt, GameError> {
        let left = std::mem::take(&mut self.players[payer].any_color_spells_this_turn);
        let base = snapshot.clone();
        let plain = self.try_pay_after_snapshot_mode(payer, cost, snapshot, forced_only, kind, spend_float);
        if !matches!(plain, Err(GameError::Mana(_))) {
            self.players[payer].any_color_spells_this_turn = left;
            return plain;
        }
        self.players[payer].may_spend_any_color_this_turn = true;
        let paid = self.try_pay_after_snapshot_mode(payer, cost, base, forced_only, kind, spend_float);
        self.players[payer].may_spend_any_color_this_turn = false;
        self.players[payer].any_color_spells_this_turn = if paid.is_ok() { left - 1 } else { left };
        paid
    }

    /// CR 614.9 — Veteran Bodyguard: noncombat damage an unblocked attacker
    /// would deal its controller. Combat damage asks
    /// `unblocked_combat_damage_absorber`.
    pub(crate) fn unblocked_damage_guard(&self, ent: EntityRef, source: Option<CardId>) -> Option<CardId> {
        let (EntityRef::Player(p), Some(src)) = (ent, source) else { return None };
        // CR 509.1h — unblocked once blockers were declared and none was its.
        use super::types::TurnStep as T;
        if self.attacking.is_empty()
            || !matches!(self.step, T::DeclareBlockers | T::FirstStrikeDamage | T::CombatDamage | T::EndCombat)
            || !self.attacking.iter().any(|a| a.attacker == src)
            || self.attacker_is_blocked(src)
        {
            return None;
        }
        self.battlefield
            .iter()
            .filter(|c| c.controller == p && !c.tapped && !c.face_down)
            .find(|c| {
                self.live_statics(c)
                    .iter()
                    .any(|s| matches!(s.effect, StaticEffect::AbsorbUnblockedDamageWhileUntapped))
            })
            .map(|c| c.id)
    }

    /// "If this enchantment leaves the battlefield, this effect continues until
    /// end of turn" (Titania's Song).
    #[inline(never)]
    pub(crate) fn titanias_song_lingers(&mut self, id: CardId, controller: usize) {
        let timestamp = self.next_timestamp();
        let mut effect = |layer, sublayer, modification| {
            self.add_continuous_effect(ContinuousEffect {
                timestamp,
                source: id,
                affected: AffectedPermanents::CardMatch {
                    source_controller: controller,
                    requirement: std::sync::Arc::new(R::Artifact.and(R::Creature.negate())),
                },
                layer,
                sublayer,
                duration: EffectDuration::UntilEndOfTurn,
                modification,
            })
        };
        effect(Layer::L4Type, None, Modification::AddCardType(CardType::Creature));
        effect(Layer::L6Ability, None, Modification::RemoveAllAbilities);
        effect(Layer::L7PowerTough, Some(PtSublayer::SetValue), Modification::SetPowerToughnessToManaValue);
    }
}
