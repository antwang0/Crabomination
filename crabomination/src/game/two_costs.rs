//! An ability a card has of its own and was given too (a printed flashback under Snapcaster Mage,
//! a cycling land under Tectonic Reformation) is two abilities, and its player uses either
//! (CR 113.2c). The engine takes the cheaper it can pay; a person is asked where the two differ in
//! more than mana.

use super::GameState;
use crate::card::{AlternativeCost, CardId, CardInstance, Keyword, SelectionRequirement};
use crate::mana::ManaCost;

/// What cycling a card costs.
#[derive(Clone)]
pub struct CyclingCost {
    pub mana: Option<ManaCost>,
    pub life: u32,
    pub sacrifice: Option<SelectionRequirement>,
}

impl GameState {
    /// The cheaper of two costs for one thing, or the other when `p` can pay only that.
    pub(crate) fn cheaper_payable(&self, p: usize, own: ManaCost, lent: Option<ManaCost>) -> ManaCost {
        let Some(lent) = lent.filter(|l| l.symbols != own.symbols) else { return own };
        let (first, second) = if lent.cmc() < own.cmc() { (lent, own) } else { (own, lent) };
        if self.could_pay_cost(p, &first) || !self.could_pay_cost(p, &second) { first } else { second }
    }

    /// The flashback cost something gives a card in `p`'s graveyard that has one of its own.
    pub(crate) fn second_flashback(&self, p: usize, card: &CardInstance) -> Option<ManaCost> {
        card.definition.has_flashback()?;
        card.granted_flashback_eot.clone().or_else(|| self.graveyard_flashback_static(p, card))
    }

    /// Does a flashback of `card` now use the one it was given? Its cost, if so. The riders of its own
    /// ("Flashback—Sacrifice a Mountain") are then no part of it.
    pub fn flashback_as_given(&self, p: usize, card: &CardInstance) -> Option<ManaCost> {
        let lent = self.second_flashback(p, card)?;
        let own = card.definition.has_flashback()?;
        let given = match self.or_pay() {
            Some(given) => given,
            None if self.own_flashback_shut(p, card) => true,
            None if card.definition.flashback_additional_cost.is_empty() => {
                self.cheaper_payable(p, own.clone(), Some(lent.clone())).symbols == lent.symbols
            }
            None => self.could_pay_cost(p, &lent),
        };
        given.then_some(lent)
    }

    /// Is `card`'s own flashback out of reach, whatever mana there is?
    fn own_flashback_shut(&self, p: usize, card: &CardInstance) -> bool {
        let ctx = super::effects::EffectContext::for_spell(p, None, 0, 0);
        card.definition.flashback_condition.as_ref().is_some_and(|c| !self.evaluate_predicate(c, &ctx))
            || !self.additional_costs_payable(p, &super::actions::flashback_additional_costs(&card.definition, 0))
    }

    /// The question a person flashing `card` back is put: its given cost, or its own. `None` when only mana tells them
    /// apart, or only one can be paid.
    pub(crate) fn second_flashback_question(&self, p: usize, card: &CardInstance) -> Option<String> {
        let lent = self.second_flashback(p, card)?;
        let own = card.definition.has_flashback()?;
        let riders = !card.definition.flashback_additional_cost.is_empty() || own.has_x() != lent.has_x();
        let open = !self.own_flashback_shut(p, card) && self.could_pay_cost(p, &lent) && self.could_pay_cost(p, own);
        (riders && open).then(|| format!("Pay {} rather than its own flashback cost?", lent.summary()))
    }

    /// The sneak of a graveyard card with `printed` for an alternative cost, given one at `lent` (Ninja Teen).
    pub(crate) fn either_sneak(&self, p: usize, printed: Option<&AlternativeCost>, lent: ManaCost) -> AlternativeCost {
        match printed.filter(|alt| alt.sneak) {
            Some(own) => {
                let mana_cost = self.cheaper_payable(p, own.mana_cost.clone(), Some(lent));
                AlternativeCost { mana_cost, ..own.clone() }
            }
            None => crate::effect::shortcut::sneak(lent),
        }
    }

    /// CR 702.29e — each typecycling `card` has, its own (Igneous Pouncer: two) and the one it was given: cost, what it finds,
    /// and its name.
    pub(crate) fn typecyclings(&self, card: &CardInstance) -> Vec<(ManaCost, SelectionRequirement, String)> {
        use SelectionRequirement as R;
        let own = card.definition.keywords.iter().filter_map(|kw| match kw {
            Keyword::Landcycling(mc, lt) => Some((mc.clone(), R::Land.and(R::HasLandType(*lt)), format!("{lt:?}cycling"))),
            Keyword::Typecycling(spec) => Some((spec.0.clone(), spec.1.clone(), "Typecycling".into())),
            _ => None,
        });
        let lent = self.granted_typecycling_for(card).map(|(mc, find)| (mc, find, "Typecycling".into()));
        let mut all: Vec<_> = own.collect();
        all.extend(lent.filter(|(mc, find, _)| !all.iter().any(|(m, f, _)| m == mc && f == find)));
        all
    }

    /// The one `p` uses: a person is asked; a bot finds what it has fewest of among those it can pay for and find.
    pub(crate) fn typecycling_picked(&mut self, p: usize, card_id: CardId) -> Option<(ManaCost, SelectionRequirement)> {
        let card = self.players[p].hand.iter().find(|c| c.id == card_id)?;
        let mut all = self.typecyclings(card);
        if all.len() > 1 {
            all.retain(|(mc, ..)| self.could_pay_cost(p, &self.cycling_total(p, card_id, mc)));
        }
        let named = || all.iter().map(|(mc, _, name)| format!("{name} {}", mc.summary())).collect();
        let i = match self.person_picks_option(p, Some(card_id), "Which do you cycle it for?", all.len(), named) {
            Some(i) => i,
            None if all.len() < 2 => 0,
            None => {
                let held = |find: &SelectionRequirement| {
                    let me = &self.players[p];
                    let lands = self.battlefield.iter().filter(|c| c.controller == p).chain(me.hand.iter());
                    let have = lands.filter(|c| self.evaluate_requirement_on_card(find, c, p)).count();
                    (!me.library.iter().any(|c| self.evaluate_requirement_on_card(find, c, p)), have)
                };
                (0..all.len()).min_by_key(|&i| held(&all[i].1))?
            }
        };
        let (mc, find, _) = (i < all.len()).then(|| all.swap_remove(i))?;
        Some((mc, find))
    }

    /// What `p` pays to cycle `card` from their hand, by its own cycling or one it was given.
    pub fn cycling_cost_of(&self, p: usize, card: &CardInstance) -> Option<CyclingCost> {
        let own = card.definition.keywords.iter().find_map(|kw| match kw {
            Keyword::Cycling(mc) => Some(CyclingCost { mana: Some(mc.clone()), life: 0, sacrifice: None }),
            Keyword::CyclingLife(n) => Some(CyclingCost { mana: None, life: *n, sacrifice: None }),
            Keyword::CyclingSacrifice(f) => Some(CyclingCost { mana: None, life: 0, sacrifice: Some((**f).clone()) }),
            _ => None,
        });
        let lent = self.granted_cycling_for(p, card);
        let given = |mc| CyclingCost { mana: Some(mc), life: 0, sacrifice: None };
        match (own, lent) {
            // An X of its own is worth what is paid for it.
            (Some(CyclingCost { mana: Some(own), .. }), Some(lent)) if !own.has_x() => {
                Some(given(self.cheaper_payable(p, own, Some(lent))))
            }
            (Some(own), Some(lent)) if own.mana.is_none() => {
                let shut = !self.cost_life_payable(p, own.life)
                    || own.sacrifice.as_ref().is_some_and(|f| {
                        !self.battlefield.iter().any(|c| c.controller == p && self.evaluate_requirement_static_on(f, c, p, None))
                    });
                Some(if shut { given(lent) } else { own })
            }
            (own, lent) => own.or_else(|| lent.map(given)),
        }
    }
}
