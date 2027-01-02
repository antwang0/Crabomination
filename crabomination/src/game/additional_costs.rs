//! CR 601.2b / 601.2h / 118.8 — a spell's additional costs, for every way of
//! casting it: the hand pipeline (`cast_spell_with_convoke`), flashback, and a
//! cast an effect makes (cascade, discover, "you may cast it without paying its
//! mana cost": CR 118.9d still owes them).

use super::{GameError, GameEvent, GameState, Target};
use crate::card::{AdditionalCastCost, CardId, CardInstance};
use crate::effect::Effect;

impl GameState {
    /// What each additional cost comes to in this cast: its X, the permanents
    /// there are, the targets `named`, the option picked.
    pub(crate) fn settle_additional_costs(
        &mut self,
        p: usize,
        costs: &mut [AdditionalCastCost],
        x_value: Option<u32>,
        named: usize,
    ) {
        // "Sacrifice one or more [filter]" (Plumb the Forbidden): the caster
        // picked the count as the cast's X — concretize into the shared
        // SacrificePermanent payment path.
        for c in costs.iter_mut() {
            let half = matches!(c, crate::card::AdditionalCastCost::SacrificeHalfRoundedUp { .. });
            match c {
                crate::card::AdditionalCastCost::SacrificeAnyNumber { filter } => {
                    *c = crate::card::AdditionalCastCost::SacrificePermanent {
                        filter: filter.clone(),
                        count: x_value.unwrap_or(0),
                    };
                }
                crate::card::AdditionalCastCost::TapAnyNumber { filter } => {
                    *c = crate::card::AdditionalCastCost::TapPermanents {
                        filter: filter.clone(),
                        count: x_value.unwrap_or(0),
                    };
                }
                // "Sacrifice all [filter] you control" (Soulblast) — the count
                // is whatever the caster has right now.
                crate::card::AdditionalCastCost::SacrificeAll { filter }
                | crate::card::AdditionalCastCost::SacrificeHalfRoundedUp { filter } => {
                    let count = self
                        .battlefield
                        .iter()
                        .filter(|b| {
                            b.controller == p
                                && self.evaluate_requirement_static(
                                    filter,
                                    &Target::Permanent(b.id),
                                    p,
                                    None,
                                )
                        })
                        .count() as u32;
                    // CR 107.1a — "half, rounded up".
                    let count = if half { count.div_ceil(2) } else { count };
                    *c = crate::card::AdditionalCastCost::SacrificePermanent {
                        filter: filter.clone(),
                        count,
                    };
                }
                // "Pay X life" (Toxic Deluge).
                crate::card::AdditionalCastCost::PayLifeX => {
                    *c = crate::card::AdditionalCastCost::PayLife { amount: x_value.unwrap_or(0) };
                }
                crate::card::AdditionalCastCost::PayLifePerTarget { per } => {
                    *c = crate::card::AdditionalCastCost::PayLife { amount: *per * named as u32 };
                }
                // "Discard X cards" (Sickening Dreams, the Torment Dreams
                // cycle) — X is the cast's chosen X.
                crate::card::AdditionalCastCost::DiscardXFromCost => {
                    *c = crate::card::AdditionalCastCost::Discard {
                        count: x_value.unwrap_or(0),
                        filter: None,
                    };
                }
                crate::card::AdditionalCastCost::DiscardXMatchingFromCost { filter } => {
                    *c = crate::card::AdditionalCastCost::Discard {
                        count: x_value.unwrap_or(0),
                        filter: Some(filter.clone()),
                    };
                }
                // The spell itself has left the hand by now.
                crate::card::AdditionalCastCost::DiscardHand => {
                    let count = self.players[p].hand.len() as u32;
                    *c = crate::card::AdditionalCastCost::Discard { count, filter: None };
                }
                crate::card::AdditionalCastCost::DiscardXRandomFromCost => {
                    *c = crate::card::AdditionalCastCost::DiscardRandom {
                        count: x_value.unwrap_or(0),
                    };
                }
                // "Return X [filter] you control" (Infernal Harvest).
                crate::card::AdditionalCastCost::ReturnToHand {
                    filter,
                    count_x: true,
                    ..
                } => {
                    *c = crate::card::AdditionalCastCost::ReturnToHand {
                        filter: filter.clone(),
                        count: x_value.unwrap_or(0),
                        count_x: false,
                    };
                }
                // "Exile X [filter] cards from your graveyard" (Haunting
                // Misery) — X is the cast's chosen X.
                crate::card::AdditionalCastCost::ExileFromGraveyardXFromCost { filter } => {
                    *c = crate::card::AdditionalCastCost::ExileFromGraveyard {
                        filter: filter.clone(),
                        count: x_value.unwrap_or(0),
                    };
                }
                crate::card::AdditionalCastCost::SacrificeXFromCost { filter } => {
                    *c = crate::card::AdditionalCastCost::SacrificePermanent {
                        filter: filter.clone(),
                        count: x_value.unwrap_or(0),
                    };
                }
                // CR 601.2b — the caster picks one option now (Dusk Mangler).
                crate::card::AdditionalCastCost::OneOf(options) => {
                    let options = std::mem::take(options);
                    if let Some(pick) = self.choose_one_of_cost(p, &options) {
                        *c = pick;
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether `p` can pay what `card` owes besides mana, cast for `x_value`.
    pub(crate) fn printed_costs_payable(&mut self, p: usize, card: CardId, x_value: Option<u32>, named: usize) -> bool {
        let Some(c) = self.find_card_anywhere(card) else { return true };
        let taxed = self.static_sacrifice_cast_cost(&c.definition.cost);
        if c.definition.additional_cast_cost.is_empty() && taxed.is_none() {
            return true;
        }
        let mut costs = c.definition.additional_cast_cost.clone();
        costs.extend(taxed);
        // Nobody is asked: one payable option is enough here.
        for c in costs.iter_mut() {
            if let AdditionalCastCost::OneOf(options) = c
                && let Some(pick) = self.pick_one_of_cost(p, options)
            {
                *c = pick;
            }
        }
        self.settle_additional_costs(p, &mut costs, x_value, named);
        self.additional_costs_payable(p, &costs)
    }

    /// CR 118.9d / 601.2f — the card's own additional costs on a cast from the
    /// graveyard or exile, settled; an `Err` refuses a cast that can't pay them.
    pub(crate) fn zone_cast_costs(
        &mut self,
        p: usize,
        card: &CardInstance,
        x_value: Option<u32>,
        named: usize,
    ) -> Result<Vec<AdditionalCastCost>, GameError> {
        let mut costs = card.definition.additional_cast_cost.clone();
        costs.extend(self.static_sacrifice_cast_cost(&card.definition.cost));
        if costs.is_empty() {
            return Ok(costs);
        }
        self.settle_additional_costs(p, &mut costs, x_value, named);
        // The spell can't pay for itself.
        let at = self.players[p].graveyard.iter().position(|c| c.id == card.id);
        let lifted = at.map(|i| self.players[p].graveyard.remove(i));
        let payable = self.additional_costs_payable(p, &costs);
        if let (Some(i), Some(c)) = (at, lifted) {
            self.players[p].graveyard.insert(i, c);
        }
        if payable { Ok(costs) } else { Err(GameError::SelectionRequirementViolated) }
    }

    /// CR 601.2h — pay `costs` for `card`, which leaves with what its text reads
    /// back off them. Returns the X a sacrifice makes ("X is its power").
    pub(crate) fn pay_cast_costs(
        &mut self,
        p: usize,
        card: &mut CardInstance,
        costs: &[AdditionalCastCost],
        chosen: (Option<Vec<CardId>>, Option<Vec<CardId>>),
        events: &mut Vec<GameEvent>,
    ) -> Option<u32> {
        let mut sac_x = None;
        if card.cast_discarded_mana_value.is_some() {
            card.cast_discarded_mana_value = None;
        }
        if !costs.is_empty() {
            // CR 701.59 — stamp whether the collect-evidence cost will be paid
            // before payment mutates the graveyard (auto-collects when able), so
            // `Predicate::SpellCollectedEvidence` reads it at resolution.
            if costs.iter().any(|c| matches!(c,
                crate::card::AdditionalCastCost::CollectEvidence { amount, .. }
                    if self.graveyard_can_collect_evidence(p, *amount)))
            {
                card.cast_collected_evidence = true;
            }
            let nonland_before = self.nonland_discarded_this_resolution(p);
            let discards_before = self.scratch.discarded_card_ids_this_resolution.len();
            let (mut cost_events, power) =
                self.pay_additional_costs(p, costs, chosen.0, chosen.1);
            events.append(&mut cost_events);
            // CR 607.2a — the beheld-and-exiled card is linked to this spell
            // (Champions of the Perfect returns it when it leaves).
            if let Some(id) = self.beheld_and_exiled.take()
                && let Some(c) = self.exile.iter_mut().find(|c| c.id == id)
            {
                c.exiled_with = Some(card.id);
            }
            // "Put each card exiled with it into its owner's hand" (Fear of
            // Abduction): the one its cost exiled too.
            if self.live_statics(card).iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::ExileReturnIsLeaveTrigger))
                && costs.iter().any(|c| matches!(c, crate::card::AdditionalCastCost::ExilePermanent { .. }))
            {
                for id in self.cost_exiled_cards.to_vec() {
                    if let Some(c) = self.exile.iter_mut().find(|c| c.id == id) {
                        c.exiled_by = Some(crate::card::ExileLink {
                            source: card.id,
                            return_to: crate::card::ExileReturnZone::Hand,
                            monarch_guard: None,
                        });
                        c.exiled_with = Some(card.id);
                    }
                }
            }
            // CR 601.2h — remember the permanent tapped for the cost (Swallow
            // Whole's counter goes on it).
            if let Some(id) = self.cost_tapped_for_cast.take()
                && costs
                    .iter()
                    .any(|c| {
                        use crate::card::AdditionalCastCost as A;
                        matches!(
                            c,
                            A::TapPermanents { .. } | A::BeholdPower { .. } | A::ChooseOrRevealCreature | A::ChooseCreatureOrWarped
                        )
                    })
            {
                card.cost_tapped = Some(id);
            }
            // CR 400.7 — the wrappers below ride the cast card's definition, so
            // a card that comes back to be cast again (buyback, flashback)
            // still carries the last cast's: peel them before re-wrapping, or
            // every Constant Mists buyback nests one more until the resolver's
            // recursion overflows the stack (pod seed 8642).
            if matches!(
                card.definition.effect,
                Effect::WithCastDiscards { .. } | Effect::WithRevealedForCost { .. } | Effect::WithSacrificedPt { .. }
            ) {
                let def = card.bake_grant();
                while let Effect::WithCastDiscards { body, .. }
                | Effect::WithRevealedForCost { body, .. }
                | Effect::WithSacrificedPt { body, .. } = &mut def.effect
                {
                    def.effect = std::mem::replace(&mut **body, Effect::Noop);
                }
            }
            // CR 601.2h — a discard paid as a cost happened before resolution;
            // carry its nonland count so "if the discarded card wasn't a land
            // card" (Grab the Prize) reads it, copies included (CR 707.10).
            if costs.iter().any(|c| {
                matches!(
                    c,
                    crate::card::AdditionalCastCost::Discard { .. }
                        | crate::card::AdditionalCastCost::DiscardRandom { .. }
                        | crate::card::AdditionalCastCost::DiscardXFromCost
                        | crate::card::AdditionalCastCost::DiscardXMatchingFromCost { .. }
                        | crate::card::AdditionalCastCost::DiscardXRandomFromCost
                        | crate::card::AdditionalCastCost::DiscardHand
                )
            }) {
                let nonland =
                    self.nonland_discarded_this_resolution(p).saturating_sub(nonland_before);
                // The total over every card the cost discarded (Nahiri's
                // Wrath); one card's own mana value for a one-card cost.
                let discarded = self.scratch.discarded_card_ids_this_resolution.get(discards_before..).unwrap_or(&[]);
                card.cast_discarded_mana_value = if discarded.is_empty() {
                    self.last_discarded_mana_value
                } else {
                    Some(discarded.iter().filter_map(|&id| self.find_card_anywhere(id)).map(|c| self.zone_mana_value(c)).sum())
                };
                let def = card.bake_grant();
                def.effect = Effect::WithCastDiscards {
                    nonland,
                    body: Box::new(def.effect.clone()),
                };
            }
            sac_x = power;
            // The reveal's stats ride the spell (a reveal-cost spell cast in
            // response would overwrite the shared stamp).
            if costs.iter().any(|c| matches!(c, crate::card::AdditionalCastCost::RevealFromHand { .. }))
                && let Some((power, mana_value)) = self.revealed_for_cost
            {
                let def = card.bake_grant();
                def.effect = Effect::WithRevealedForCost { power, mana_value, body: Box::new(def.effect.clone()) };
            }
            // Carry the cost-sacrifice's stats into the spell's resolution
            // (resolve_effect resets the scratch) so `Value::Sacrificed*`
            // reads them — Nahiri's Sacrifice's "X = its mana value".
            let had_sac_cost = costs.iter().any(|c| {
                matches!(c, crate::card::AdditionalCastCost::SacrificePermanent { .. })
            });
            if let (true, Some(pw), Some(tough), Some(mv)) = (
                had_sac_cost,
                self.sacrificed_power,
                self.sacrificed_toughness,
                self.sacrificed_mana_value,
            ) {
                let sac_card = self.sacrificed_card;
                let def = card.bake_grant();
                def.effect = Effect::WithSacrificedPt {
                    power: pw,
                    total_power: self.sacrificed_total_power,
                    toughness: tough,
                    count: self.sacrificed_count,
                    mana_value: mv,
                    card: sac_card,
                    traits: self.sacrificed_traits(),
                    body: Box::new(def.effect.clone()),
                };
            }
        }
        sac_x
    }
}
