//! CR 602.2b, 601.2f: the total mana an activated ability costs, for the activation that pays it and the label that offers it.

use super::GameState;
use super::types::Target;
use crate::card::{CardId, Zone};
use crate::effect::ActivatedAbility;
use crate::game::GameError;
use crate::mana::{ManaCost, ManaSymbol};

impl GameState {
    /// A generic cost whose amount the game state defines rather than the activator (Bargaining Table's "X is the number of cards in an
    /// opponent's hand"); the body reads it back via `Value::XFromCost`.
    pub(crate) fn state_defined_x(&self, p: usize, card_id: CardId, ability: &ActivatedAbility) -> Option<u32> {
        let value = ability.generic_cost_value.as_ref()?;
        let ctx = crate::game::effects::EffectContext::for_trigger(card_id, p, None, 0);
        Some(self.evaluate_value(value, &ctx).max(0) as u32)
    }

    /// `ability` of `source` with the price it is offered to `p` at for its mana cost: [`Self::ability_total_cost`], X left standing and
    /// nothing aimed yet.
    pub(crate) fn priced_ability(&self, p: usize, source: CardId, ability: &ActivatedAbility) -> ActivatedAbility {
        let (xs, rest): (Vec<_>, Vec<_>) = ability.mana_cost.symbols.iter().copied().partition(|s| *s == ManaSymbol::X);
        let mut fixed = ActivatedAbility { mana_cost: ManaCost { symbols: rest }, ..ability.clone() };
        let in_graveyard = matches!(self.find_card_zone(source), Some(Zone::Graveyard));
        let Ok(mut price) = self.ability_total_cost(p, source, &fixed, in_graveyard, (None, &[]), None) else { return ability.clone() };
        price.gather_generic();
        price.symbols.splice(0..0, xs);
        // What the game defines is in the price.
        (fixed.mana_cost, fixed.generic_cost_value, fixed.host_mana_cost) = (price, None, false);
        fixed
    }

    /// The total, taxes and reductions in it, aimed at these targets.
    pub(crate) fn ability_total_cost(
        &self,
        p: usize,
        card_id: CardId,
        ability: &ActivatedAbility,
        source_in_gy: bool,
        (target, additional_targets): (Option<&Target>, &[Target]),
        x_value: Option<u32>,
    ) -> Result<ManaCost, GameError> {
        let ability_is_mana = crate::game::actions::is_mana_ability(&ability.effect);
        // Apply self-counter cost reduction (Strixhaven Book artifacts).
        // Subtracts one generic pip per counter of the specified kind on
        // the source permanent. Clamped at the printed generic total via
        // `ManaCost::reduce_generic`. Only applies when the source is on
        // the battlefield (graveyard-activations skip; the source carries
        // no live counter pool there).
        let mut effective_mana_cost = if ability.mana_cost.has_x() {
            // Bind the X value from the action into the printed cost so
            // the player has to actually pay X generic mana. Used by
            // Pernicious Deed's `{X}, Sacrifice this: …` activation,
            // future Walking Ballista-style `{X}` activations.
            match ability.x_mana_color {
                // CR 601.2g — "spend only [colour] mana on X".
                Some(c) => ability.mana_cost.with_x_value_colored(x_value.unwrap_or(0), c),
                None => ability.mana_cost.with_x_value(x_value.unwrap_or(0)),
            }
        } else {
            ability.mana_cost.clone()
        };
        if let Some(n) = self.state_defined_x(p, card_id, ability) {
            effective_mana_cost.add_generic(n);
        }
        // CR 601.2f — cost increases from other objects land before any
        // reduction below, so a floored cut (Zirda) sees the taxed total.
        // Skyseer's Chariot — abilities of sources with the named card name
        // cost {N} more. A non-mana ability reads it in `nonmana_activation_tax`
        // below; a mana ability here, behind the mana-static lane.
        if ability_is_mana {
            let tax = self.mana_source_tax(card_id);
            if tax > 0 {
                effective_mana_cost.symbols.push(crate::mana::ManaSymbol::Generic(tax));
            }
        }

        // Suppression Field — non-mana activated abilities cost {N} more,
        // for every player's activations. Tithe Taker adds the same tax but
        // only to opponents' activations on its controller's turn.
        if !ability_is_mana {
            let tax = self.nonmana_activation_tax(p, card_id);
            if tax > 0 {
                effective_mana_cost.symbols.push(crate::mana::ManaSymbol::Generic(tax));
            }
        }

        // Kopala, Warden of Waves — an opponent's ability aimed at a matching
        // permanent of the static's controller costs {N} more.
        let tax = self.targeted_ability_tax(p, target.into_iter().chain(additional_targets.iter()));
        if tax > 0 {
            effective_mana_cost.symbols.push(crate::mana::ManaSymbol::Generic(tax));
        }
        if let Some(kind) = ability.self_counter_cost_reduction
            && !source_in_gy
            && let Some(src) = self.battlefield_find(card_id)
        {
            let count = src.counter_count(kind);
            if count > 0 {
                effective_mana_cost.reduce_generic(count);
            }
        }
        // "Pay {1} for each [kind] counter on this creature" (Skeleton
        // Scavengers) — the surcharge mirror of the reduction above.
        if let Some(kind) = ability.mana_cost_per_self_counter
            && let Some(src) = self.battlefield_find(card_id)
        {
            let count = src.counter_count(kind);
            if count > 0 {
                effective_mana_cost.add_generic(count);
            }
        }
        // "Pay enchanted creature's mana cost" (Merseine); no host, no cost to pay.
        if ability.host_mana_cost {
            let host = self
                .battlefield_find(card_id)
                .and_then(|c| c.attached_to)
                .and_then(|h| self.battlefield_find(h))
                .filter(|h| !h.definition.no_mana_cost && !h.face_down)
                .ok_or(GameError::SelectionRequirementViolated)?;
            effective_mana_cost.symbols.extend(host.definition.cost.symbols.iter().filter(|s| !matches!(s, crate::mana::ManaSymbol::X)));
        }
        // "Costs {1} more to activate for each [value]" (Loreseeker's Stone).
        if let Some(v) = &ability.mana_cost_increase {
            let ctx = crate::game::effects::EffectContext::for_ability(card_id, p, None);
            let n = self.evaluate_value(v, &ctx).max(0) as u32;
            if n > 0 {
                effective_mana_cost.add_generic(n);
            }
        }
        // "Costs {1} less for each [kind] counter on [filter] you control"
        // (Deepwood Denizen).
        if let Some((kind, filter)) = &ability.cost_reduction_per_counter {
            let count: u32 = self.with_frozen_layers(|g| {
                g.battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == p
                            && g.evaluate_requirement_static(
                                filter,
                                &Target::Permanent(c.id),
                                p,
                                Some(card_id),
                            )
                    })
                    .map(|c| c.counter_count(*kind))
                    .sum()
            });
            if count > 0 {
                effective_mana_cost.reduce_generic(count);
            }
        }
        // "Costs {1} less for each [filter] you control" (channel lands).
        if let Some(filter) = &ability.cost_reduction_per {
            let count = self.with_frozen_layers(|g| {
                g.battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == p
                            && g.evaluate_requirement_static(
                                filter,
                                &Target::Permanent(c.id),
                                p,
                                Some(card_id),
                            )
                    })
                    .count() as u32
            });
            if count > 0 {
                effective_mana_cost.reduce_generic(count);
            }
        }
        // "Costs {N} less to activate if you control a [filter]" (Starport
        // Security): once, not per match.
        if let Some((filter, n)) = &ability.cost_reduction_if_control {
            let any = self.with_frozen_layers(|g| {
                g.battlefield.iter().any(|c| {
                    c.controller == p
                        && g.evaluate_requirement_static(
                            filter,
                            &Target::Permanent(c.id),
                            p,
                            Some(card_id),
                        )
                })
            });
            if any {
                effective_mana_cost.reduce_generic(*n);
            }
        }
        // "Costs {N} less to activate if [predicate]" (Razorlash
        // Transmogrant's "if an opponent controls four or more nonbasic lands").
        if let Some((filter, n)) = &ability.cost_reduction_if_targets {
            let mut chosen = target.into_iter().chain(additional_targets.iter()).peekable();
            if chosen.peek().is_some()
                && chosen.all(|t| self.evaluate_requirement_static(filter, t, p, Some(card_id)))
            {
                effective_mana_cost.reduce_generic(*n);
            }
        }
        if let Some((cond, n)) = &ability.cost_reduction_if {
            let ctx = crate::game::effects::EffectContext::for_trigger(card_id, p, None, 0);
            if self.evaluate_predicate(cond, &ctx) {
                effective_mana_cost.reduce_generic(*n);
            }
        }
        if let Some((cond, less)) = &ability.cost_reduction_if_mana {
            let ctx = crate::game::effects::EffectContext::for_trigger(card_id, p, None, 0);
            if self.evaluate_predicate(cond, &ctx) {
                effective_mana_cost.reduce_by_cost(less);
            }
        }
        if ability.is_boast() {
            let less: u32 = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p)
                .flat_map(|c| c.definition.static_abilities.iter().map(move |sa| (c, sa)))
                .filter_map(|(c, sa)| match self.active_static_where(&sa.effect, c, |e| matches!(e, crate::effect::StaticEffect::BoastsCostLessPer { .. })) {
                    Some(crate::effect::StaticEffect::BoastsCostLessPer { filter }) => {
                        let gates = crate::game::effects::PrintedGates::default();
                        Some(
                            self.battlefield
                                .iter()
                                .filter(|o| {
                                    o.controller == p && self.requirement_on_permanent(filter, o, p, Some(c.id), &gates)
                                })
                                .count() as u32,
                        )
                    }
                    _ => None,
                })
                .sum();
            if less > 0 {
                effective_mana_cost.reduce_generic(less);
            }
        }
        // CR 702.193a/b — power-up costs the source's mana cost less the
        // turn it entered.
        if ability.power_up {
            let entered = self.battlefield_find(card_id).filter(|c| c.entered_turn == Some(self.turn_number));
            if let Some(cost) = entered.map(|c| c.definition.cost.clone()) {
                effective_mana_cost.reduce_by_cost(&cost);
            }
            // Hulk, Gamma Goliath — other creatures' power-ups cost less.
            let less: u32 = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p && c.id != card_id)
                .flat_map(|c| c.definition.static_abilities.iter().map(move |sa| (c, sa)))
                .filter_map(|(c, sa)| match self.active_static_where(&sa.effect, c, |e| matches!(e, crate::effect::StaticEffect::OtherPowerUpsCostLess { .. })) {
                    Some(crate::effect::StaticEffect::OtherPowerUpsCostLess { amount }) => Some(*amount),
                    _ => None,
                })
                .sum();
            if less > 0 {
                effective_mana_cost.reduce_generic(less);
            }
            // Advancing the Spirit — the first power-up of each of your turns
            // may cost {0} instead.
            if self.on_active_team(p)
                && self.players[p].power_up_turn != Some(self.turn_number)
                && self.battlefield.iter().any(|c| {
                    c.controller == p
                        && c.definition.static_abilities.iter().any(|sa| {
                            self.static_active_is(&sa.effect, c, |e| matches!(e, crate::effect::StaticEffect::FirstPowerUpEachYourTurnFree))
                        })
                })
            {
                effective_mana_cost.symbols.clear();
            }
        }
        if let Some(v) = &ability.cost_reduction_value {
            let ctx = crate::game::effects::EffectContext::for_trigger(card_id, p, None, 0);
            let n = self.evaluate_value(v, &ctx).max(0) as u32;
            if n > 0 {
                effective_mana_cost.reduce_generic(n);
            }
        }
        // "Costs {X} less to activate, where X is this creature's power"
        // (The Dominion Bracelet, granted to its bearer).
        if ability.cost_reduction_per_equipped_power {
            let power = self
                .computed_permanent(card_id)
                .map(|c| c.power.max(0) as u32)
                .unwrap_or(0);
            if power > 0 {
                effective_mana_cost.reduce_generic(power);
            }
        }
        // "Costs {1} less for each [filter] card in your graveyard"
        // (Battlefield Butcher).
        if let Some(filter) = &ability.cost_reduction_per_graveyard {
            let count = self.players[p]
                .graveyard
                .iter()
                .filter(|c| crate::game::layers::requirement_matches_card(filter, c, p))
                .count() as u32;
            if count > 0 {
                effective_mana_cost.reduce_generic(count);
            }
        }
        // Zirda, Training Grounds / Heartstone, Sam / Forensic Gadgeteer —
        // shared with the keyword actions (`activation_locks.rs`).
        self.activation_cost_cuts(p, card_id, !ability_is_mana, &mut effective_mana_cost);
        // Convergence of Dominion — abilities that function from your
        // graveyard (unearth, scavenge, ...) cost {N} less, floored at one
        // mana of the cost.
        // Embalmer's Tools — activated abilities of *creature* cards in
        // your graveyard cost {N} less, with no floor.
        if ability.from_graveyard && !effective_mana_cost.symbols.is_empty() {
            let this = &*self;
            let creature_card = this.players[p]
                .graveyard
                .iter()
                .any(|c| c.id == card_id && self.computed_is_creature(c));
            let (total, creature_cut) = this
                .battlefield
                .iter()
                .filter(|c| c.controller == p)
                .flat_map(|c| {
                    c.definition.static_abilities.iter().filter_map(move |sa| this.active_static(&sa.effect, c))
                })
                .fold((0u32, 0u32), |(t, k), e| match e {
                    crate::effect::StaticEffect::GraveyardActivatedAbilitiesCostLess { amount } => (t + *amount, k),
                    crate::effect::StaticEffect::GraveyardCreatureAbilitiesCostLess { amount } if creature_card => {
                        (t, k + *amount)
                    }
                    _ => (t, k),
                });
            if total > 0 {
                let max_cut = effective_mana_cost.cmc().saturating_sub(1);
                effective_mana_cost.reduce_generic(total.min(max_cut));
            }
            if creature_cut > 0 {
                effective_mana_cost.reduce_generic(creature_cut);
            }
        }
        // Highway Reaver — the first unearth of the turn may cost {0}.
        if ability.is_unearth()
            && !effective_mana_cost.symbols.is_empty()
            && !self.players[p].unearthed_this_turn
            && self.controls_static(p, |e| matches!(e, crate::effect::StaticEffect::FirstUnearthEachTurnFree))
        {
            effective_mana_cost = Default::default();
        }
        // Professor Hojo — the first ability you activate during your turn
        // that targets a creature you control costs {N} less (generic only).
        if !effective_mana_cost.symbols.is_empty()
            && self.targets_own_creature(p, target.into_iter().chain(additional_targets.iter()))
        {
            let n = self.own_creature_target_discount(p);
            if n > 0 {
                effective_mana_cost.reduce_generic(n);
            }
        }
        // Tezzeret, Betrayer of Flesh — the first artifact ability you
        // activate each turn costs {N} less (generic only, no floor).
        if !self.players[p].artifact_ability_activated_this_turn
            && !effective_mana_cost.symbols.is_empty()
            && self
                .battlefield_find(card_id)
                .is_some_and(|c| c.controller == p && self.computed_has_card_type(c, crate::card::CardType::Artifact))
        {
            let total: u32 = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p)
                .flat_map(|c| self.live_statics(c).iter())
                .map(|sa| match sa.effect {
                    crate::effect::StaticEffect::FirstArtifactAbilityEachTurnCostsLess { amount } => amount,
                    _ => 0,
                })
                .sum();
            if total > 0 {
                effective_mana_cost.reduce_generic(total);
            }
        }
        // Power Artifact (shared with the keyword actions).
        self.attached_activation_cut(card_id, &mut effective_mana_cost);
        // Boom Scholar — exhaust abilities of your *other* permanents cost {N}
        // less (generic-only, floored at one mana of the printed cost).
        if ability.exhaust && !effective_mana_cost.symbols.is_empty() {
            let total: u32 = self
                .battlefield
                .iter()
                .filter(|c| c.controller == p && c.id != card_id)
                .flat_map(|c| self.live_statics(c).iter())
                .map(|sa| match sa.effect {
                    crate::effect::StaticEffect::OtherExhaustActivationCostReduction { amount } => {
                        amount
                    }
                    _ => 0,
                })
                .sum();
            if total > 0 {
                let max_cut = effective_mana_cost.cmc().saturating_sub(1);
                effective_mana_cost.reduce_generic(total.min(max_cut));
            }
        }
        // CR 106.6 — "spend only mana of the chosen color": last, so taxes and
        // reductions land first and every remaining generic pip is recoloured.
        if ability.spend_only_chosen_color
            && let Some(color) = self.battlefield_find(card_id).and_then(|c| c.chosen_color)
        {
            effective_mana_cost = effective_mana_cost.generic_as(color);
        }
        if let Some(color) = ability.spend_color_as_any {
            effective_mana_cost = effective_mana_cost.colored_payable_by(color);
        }
        if let Some(color) = self.battlefield_find(card_id).and_then(|c| {
            self.live_statics(c).iter().find_map(|sa| match sa.effect {
                crate::effect::StaticEffect::SpendColorAsAnyForOwnAbilities { color } => Some(color),
                _ => None,
            })
        }) {
            effective_mana_cost = effective_mana_cost.colored_payable_by(color);
        }
        // Agatha's Soul Cauldron — a creature of yours activates with mana of
        // any color; Chromatic Orrery (and Mycosynth Lattice) — any ability.
        if effective_mana_cost.symbols.iter().any(|s| !matches!(s, crate::mana::ManaSymbol::Generic(_)))
            && self.battlefield.iter().any(|c| {
                self.live_statics(c).iter().any(|sa| match sa.effect {
                    crate::effect::StaticEffect::PlayersMaySpendManaAsAnyColor => true,
                    crate::effect::StaticEffect::YouMaySpendManaAsAnyColor => c.controller == p,
                    // "Mana of any type can be spent to activate Sharkey's abilities."
                    crate::effect::StaticEffect::HasNonmanaActivatedAbilitiesOfOpponentLands => c.id == card_id,
                    crate::effect::StaticEffect::MaySpendManaAsAnyColorForYourCreatureAbilities => {
                        c.controller == p
                            && self
                                .battlefield_find(card_id)
                                .is_some_and(|s| s.controller == p && self.computed_is_creature(s))
                    }
                    crate::effect::StaticEffect::MaySpendManaAsAnyColorForUnowned => {
                        c.controller == p && self.battlefield_find(card_id).is_some_and(|s| s.controller == p && s.owner != p)
                    }
                    _ => false,
                })
            })
        {
            effective_mana_cost = effective_mana_cost.colored_as_generic();
        }
        self.phyrexianize_for_payer(p, &mut effective_mana_cost);
        Ok(effective_mana_cost)
    }
}
