//! CR 601.2f — the cost INCREASES every cast pays, whatever base cost its
//! path chose (mana cost, flashback, escape, foretell, a may-play grant).
//! The hand path applies them inline; the zone paths share this.

use super::GameState;
use super::types::Target;
use crate::card::CardInstance;
use crate::mana::ManaCost;

impl GameState {
    /// Add the generic and colored taxes (Thalia, Sphere of Resistance, the
    /// Invasion Leeches) a cast of `card` by `p` pays, before its reductions.
    pub(crate) fn add_spell_taxes(
        &self,
        p: usize,
        card: &CardInstance,
        target: Option<&Target>,
        additional: &[Target],
        cost: &mut ManaCost,
    ) {
        cost.add_generic(super::actions::extra_cost_for_spell_targets(self, p, card, target, additional));
        cost.symbols.extend(super::actions::colored_spell_tax_for_spell(self, p, card).symbols);
    }
}

/// The spell a half-card cast puts on the stack, as the cost walks read it:
/// the half's name, cost and card types only (CR 709.3 split halves, 715.3
/// an Adventure, an Omen). The card stays whole on the stack — only the
/// cost filters (Thalia's "noncreature", an instant/sorcery discount) see
/// this.
pub(crate) fn half_spell_probe(
    card: &CardInstance,
    name: Option<crate::static_str_serde::StaticStr>,
    cost: &ManaCost,
    types: &[crate::card::CardType],
) -> CardInstance {
    let mut def = (*card.definition.arc()).clone();
    if let Some(n) = name {
        def.name = n;
    }
    def.cost = cost.clone();
    def.card_types = types.to_vec();
    def.subtypes = Default::default();
    def.supertypes = Vec::new();
    let mut probe = CardInstance::new(card.id, def, card.owner);
    probe.controller = card.controller;
    probe
}

/// A card cast transformed (disturb): CR 712.6b — the spell has its back
/// face's characteristics, its mana value from the front face's mana cost.
pub(crate) fn disturb_probe(card: &CardInstance) -> CardInstance {
    let Some(back) = card.definition.back_face.as_ref() else { return card.clone() };
    let mut def = (**back).clone();
    def.cost = card.definition.cost.clone();
    let mut probe = CardInstance::new(card.id, def, card.owner);
    probe.controller = card.controller;
    probe
}

impl GameState {
    /// CR 601.2f for a half-card cast: the taxes, then the generic and
    /// colored reductions, read against [`half_spell_probe`].
    pub(crate) fn apply_half_cast_cost_modifiers(
        &self,
        p: usize,
        probe: &CardInstance,
        target: Option<&Target>,
        additional: &[Target],
        from_graveyard: bool,
        cost: &mut ManaCost,
    ) {
        self.add_spell_taxes(p, probe, target, additional, cost);
        let less = super::actions::cost_reduction_for_spell_full(self, p, probe, target, from_graveyard, false);
        if less > 0 {
            cost.reduce_generic(less);
        }
        super::actions::apply_colored_cost_statics(self, p, probe, target, cost);
    }
}

/// CR 119.4 — a life payment greater than 0 needs at least that much life;
/// paying 0 life is always legal, even at 0 or less life (a seat kept in
/// the game by Platinum Angel still casts its spells).
pub(crate) fn life_payable(life: i32, amount: u32) -> bool {
    amount == 0 || life >= amount as i32
}

impl GameState {
    /// Angel of Jubilation on the battlefield: no life payments and no creature
    /// sacrifices as costs of spells or activated abilities (CR 119.4b). The
    /// life lane gates the walk, so a board without one costs one bit test.
    pub(crate) fn cost_payments_restricted(&self) -> bool {
        self.cost_restriction_present(false)
    }

    /// Yasharn, Implacable Earth on the battlefield: no life payments and no
    /// *nonland* sacrifices as costs of spells or activated abilities.
    pub(crate) fn nonland_sacrifice_costs_restricted(&self) -> bool {
        self.cost_restriction_present(true)
    }

    /// The shared walk: either static bans paying life (`nonland_only` false
    /// answers "any ban"); `nonland_only` asks for Yasharn's alone.
    fn cost_restriction_present(&self, nonland_only: bool) -> bool {
        use crate::effect::StaticEffect;
        self.battlefield.has_life_static()
            && self.battlefield.iter().any(|c| {
                c.definition.static_abilities.iter().any(|sa| match self.active_static_where(&sa.effect, c, |e| matches!(e, StaticEffect::PlayersCantPayLifeOrSacrificeNonlandForCosts | StaticEffect::PlayersCantPayLifeOrSacrificeCreaturesForCosts)) {
                    Some(StaticEffect::PlayersCantPayLifeOrSacrificeNonlandForCosts) => true,
                    Some(StaticEffect::PlayersCantPayLifeOrSacrificeCreaturesForCosts) => !nonland_only,
                    _ => false,
                })
            })
    }

    /// [`life_payable`] for a cost of a spell or activated ability `p` casts or
    /// activates: also barred by CR 119.4b (Angel of Jubilation) and CR 119.8
    /// ("can't lose life" — Platinum Emperion). Paying 0 is always legal.
    pub(crate) fn cost_life_payable(&self, p: usize, amount: u32) -> bool {
        self.cost_life_payable_for(p, amount, false)
    }

    /// [`Self::cost_life_payable`] knowing whether the cost is a mana
    /// ability's, which Karn's Sylex exempts.
    pub(crate) fn cost_life_payable_for(&self, p: usize, amount: u32, mana_ability: bool) -> bool {
        amount == 0
            || (self.can_pay_life(p, amount)
                && !self.cost_payments_restricted()
                && (mana_ability || !self.nonmana_life_costs_banned()))
    }

    /// Karn's Sylex on the battlefield: no life payments for spells or
    /// non-mana abilities.
    fn nonmana_life_costs_banned(&self) -> bool {
        use crate::effect::StaticEffect;
        self.battlefield.has_life_static()
            && self.battlefield.iter().any(|c| {
                c.definition.static_abilities.iter().any(|sa| {
                    self.active_static_where(&sa.effect, c, |e| matches!(e, StaticEffect::PlayersCantPayLifeForNonManaCosts))
                        .is_some()
                })
            })
    }

    /// [`Self::cost_life_payable`] for a payment whose `kind` may say it is
    /// not a cast or activation (a ward cost): then only the life total and
    /// CR 119.8 gate it, not CR 119.4b's ban.
    pub(crate) fn payment_life_payable(
        &self,
        p: usize,
        kind: &crate::mana::SpellKind,
        amount: u32,
    ) -> bool {
        if kind.not_a_cast_or_activation {
            return self.can_pay_life(p, amount);
        }
        self.cost_life_payable(p, amount)
    }

    /// May `c` be sacrificed to pay a cost (CR 701.21)? Not when it can't be
    /// sacrificed at all (Assault Suit), nor a creature under Angel of
    /// Jubilation — judged by its current types, so an artifact creature can't
    /// pay "Sacrifice an artifact" either (ruling 2012-05-01).
    pub(crate) fn sacrificeable_for_cost(&self, c: &CardInstance) -> bool {
        !self.scratch.cost_reserved.contains(&c.id)
            && self.can_be_sacrificed(c.id)
            && !(self.cost_payments_restricted()
                && (self.computed_is_creature(c)
                    || (!self.computed_has_card_type(c, crate::card::CardType::Land)
                        && self.nonland_sacrifice_costs_restricted())))
    }

    /// CR 601.2g-h — hold `ids` back from every sacrifice a mana ability
    /// makes while a cost that also needs them is paid. True when anything
    /// was reserved: hand it to [`Self::release_cost_reserve`]. The scratch
    /// is a CoW group, so a payment that reserves nothing never writes it.
    pub(crate) fn reserve_for_cost(&mut self, ids: impl IntoIterator<Item = crate::card::CardId>) -> bool {
        let mut ids = ids.into_iter().peekable();
        if ids.peek().is_none() {
            return false;
        }
        self.scratch.cost_reserved.extend(ids);
        true
    }

    pub(crate) fn release_cost_reserve(&mut self, reserved: bool) {
        if reserved {
            self.scratch.cost_reserved.clear();
        }
    }

    /// [`Self::sacrificeable_for_cost`] by id; false off the battlefield.
    pub(crate) fn sacrificeable_for_cost_id(&self, id: crate::card::CardId) -> bool {
        self.battlefield_find(id).is_some_and(|c| self.sacrificeable_for_cost(c))
    }
}

impl GameState {
    /// CR 611.2b — a creature spell was cast: `UntilCreatureSpellCast` ends.
    pub(crate) fn end_effects_until_creature_spell(&mut self) {
        let over = |e: &crate::game::layers::ContinuousEffect| {
            e.duration == crate::game::layers::EffectDuration::UntilCreatureSpellCast
        };
        if self.continuous_effects.iter().any(over) {
            self.continuous_effects.retain(|e| !over(e));
        }
    }

    /// CR 611.2b — `source` was cast from exile: each `Duration::UntilSourceCast`
    /// grant it made ends (Emrakul, the Exigent Doom's "until this card is cast
    /// from exile"). `finalize_cast` asks only for a cast from exile.
    pub(crate) fn end_grants_until_cast(&mut self, source: crate::card::CardId) {
        let (ended, kept): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.grants_until_cast).into_iter().partition(|(_, s, _)| *s == source);
        self.grants_until_cast = kept;
        for (perm, _, ability) in ended {
            self.drop_activated_grant(perm, &ability);
        }
    }

    /// CR 611.2b — `seat`'s turn begins: its "until your next turn" ability
    /// grants end.
    pub(crate) fn end_grants_until_turn_of(&mut self, seat: usize) {
        if !self.grants_until_next_turn.iter().any(|(_, s, _)| *s == seat) {
            return;
        }
        let (ended, kept): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.grants_until_next_turn).into_iter().partition(|(_, s, _)| *s == seat);
        self.grants_until_next_turn = kept;
        for (perm, _, ability) in ended {
            self.drop_activated_grant(perm, &ability);
        }
    }

    /// Take one granted copy of `ability` off `perm`.
    fn drop_activated_grant(&mut self, perm: crate::card::CardId, ability: &crate::effect::ActivatedAbility) {
        if let Some(c) = self.battlefield_find_mut(perm)
            && let Some(i) = c.granted_activated_abilities.iter().position(|a| a == ability)
        {
            c.granted_activated_abilities.remove(i);
        }
    }
}

impl GameState {
    /// Layer 5 off the battlefield, in timestamp order (CR 613.7): whether a
    /// Mycosynth Lattice made every card colorless, and the colors Painter's
    /// Servant adds (CR 105.3) after it — all of them without a Lattice. Gated
    /// on the life lane the statics share, so a board without one is a bit test.
    fn off_battlefield_color_layer(&self, card: &CardInstance) -> (bool, crate::mana::ColorSet) {
        use crate::effect::StaticEffect;
        let mut set = crate::mana::ColorSet::empty();
        if !self.battlefield.has_life_static() {
            return (false, set);
        }
        // Celestial Dawn: spells you control and nonland cards you own.
        let seat = self.stack_spell_caster(card.id).unwrap_or(card.owner);
        let nonland = !card.definition.is_land();
        // `Some((color, true))` sets the colour, `(color, false)` adds it.
        let mut layer: Vec<(u64, Option<(crate::mana::Color, bool)>)> = Vec::new();
        for c in self.battlefield.iter() {
            for sa in &c.definition.static_abilities {
                if self.static_active_is(&sa.effect, c, |e| matches!(e, StaticEffect::OffBattlefieldColorless)) {
                    layer.push((c.battlefield_timestamp, None));
                } else if let Some(color) = c.chosen_color
                    && self.static_active_is(&sa.effect, c, |e| matches!(e, StaticEffect::ChosenColorEverywhere))
                {
                    layer.push((c.battlefield_timestamp, Some((color, false))));
                } else if nonland
                    && c.controller == seat
                    && let Some(StaticEffect::YourCardsAndManaAreColor { color }) = self
                        .active_static_where(&sa.effect, c, |e| matches!(e, StaticEffect::YourCardsAndManaAreColor { .. }))
                {
                    layer.push((c.battlefield_timestamp, Some((*color, true))));
                }
            }
        }
        layer.sort_by_key(|(ts, _)| *ts);
        let mut colorless = false;
        for (_, step) in layer {
            match step {
                None => {
                    colorless = true;
                    set = crate::mana::ColorSet::empty();
                }
                Some((color, sets)) => {
                    if sets {
                        colorless = true;
                        set = crate::mana::ColorSet::empty();
                    }
                    set.insert(color);
                }
            }
        }
        (colorless, set)
    }

    /// CR 609.4b — the one colour `seat` may pay coloured pips with, any of them (Celestial Dawn).
    pub(crate) fn only_colored_mana(&self, seat: usize) -> Option<crate::mana::Color> {
        if !self.battlefield.has_any_color_static() {
            return None;
        }
        self.battlefield.iter().filter(|c| c.controller == seat).find_map(|c| {
            self.live_statics(c).iter().find_map(|sa| match sa.effect {
                crate::effect::StaticEffect::YourCardsAndManaAreColor { color } => Some(color),
                _ => None,
            })
        })
    }

    /// CR 609.4b — `cost` with each pip `seat` may pay as though in another colour open to that
    /// colour too (Sunglasses of Urza); `None` when nothing says so.
    pub(crate) fn colors_spent_as(&self, seat: usize, cost: &crate::mana::ManaCost) -> Option<crate::mana::ManaCost> {
        use crate::mana::ManaSymbol as S;
        if !self.battlefield.has_any_color_static() {
            return None;
        }
        let mut out: Option<crate::mana::ManaCost> = None;
        for c in self.battlefield.iter().filter(|c| c.controller == seat) {
            for sa in self.live_statics(c) {
                let crate::effect::StaticEffect::YouMaySpendColorAsColor { from, to } = sa.effect else { continue };
                for s in &mut out.get_or_insert_with(|| cost.clone()).symbols {
                    *s = match *s {
                        S::Colored(k) if k == to => S::Hybrid(to, from),
                        S::Phyrexian(k) if k == to => S::PhyrexianHybrid(to, from),
                        other => other,
                    };
                }
            }
        }
        out
    }

    /// A card's colors off the battlefield (hand, graveyard, exile, library, the
    /// stack): printed, then layer 5 — Mycosynth Lattice, Painter's Servant.
    pub(crate) fn off_battlefield_colors(&self, card: &CardInstance) -> crate::mana::ColorSet {
        self.painted(card, card.definition.printed_color_set())
    }

    /// `base`, the colors of the half of `card` in question, as layer 5 leaves
    /// them off the battlefield.
    pub(crate) fn painted(&self, card: &CardInstance, base: crate::mana::ColorSet) -> crate::mana::ColorSet {
        let (colorless, painted) = self.off_battlefield_color_layer(card);
        if colorless { painted } else { base.union(painted) }
    }
}
