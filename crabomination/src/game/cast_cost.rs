//! CR 601.2f — the cost INCREASES every cast pays, whatever base cost its
//! path chose (mana cost, flashback, escape, foretell, a may-play grant).
//! The hand path applies them inline; the zone paths share this.

use super::GameState;
use super::types::Target;
use crate::card::CardInstance;
use crate::mana::ManaCost;

/// `cost`, which pays for `def`, with its X at `x`, in the mana that may be spent on it (Drain Life, Soul Burn).
pub(crate) fn x_filled(def: &crate::card::CardDefinition, cost: ManaCost, x: u32) -> ManaCost {
    use crate::mana::ManaSymbol;
    if !cost.has_x() {
        return cost;
    }
    let Some(c) = def.x_mana_color else { return cost.with_x_value(x) };
    let mut paid = cost.with_x_value_colored(x, c);
    // "Black and/or red mana on X": the printed pips come first, X's after them.
    if let Some(also) = def.x_mana_also {
        let printed = cost.symbols.iter().filter(|s| **s == ManaSymbol::Colored(c)).count();
        let of_x = paid.symbols.iter_mut().rev().filter(|s| **s == ManaSymbol::Colored(c)).skip(printed);
        of_x.for_each(|s| *s = ManaSymbol::Hybrid(c, also));
    }
    paid
}

/// Every target a spell being cast has chosen: its first, and the rest.
#[derive(Clone, Copy)]
pub struct Aims<'a> {
    first: Option<&'a Target>,
    rest: &'a [Target],
}

impl<'a> Aims<'a> {
    pub fn iter(self) -> impl Iterator<Item = &'a Target> {
        self.first.into_iter().chain(self.rest)
    }

    /// How many different permanents and players they are.
    pub(crate) fn distinct(self) -> u32 {
        self.iter().enumerate().filter(|(i, t)| !self.iter().take(*i).any(|u| u == *t)).count() as u32
    }
}

impl<'a> From<Option<&'a Target>> for Aims<'a> {
    fn from(first: Option<&'a Target>) -> Self {
        Aims { first, rest: &[] }
    }
}

impl<'a> From<(Option<&'a Target>, &'a [Target])> for Aims<'a> {
    fn from((first, rest): (Option<&'a Target>, &'a [Target])) -> Self {
        Aims { first, rest }
    }
}

impl<'a> From<(Option<&'a Target>, &'a Vec<Target>)> for Aims<'a> {
    fn from((first, rest): (Option<&'a Target>, &'a Vec<Target>)) -> Self {
        Aims { first, rest }
    }
}

impl GameState {
    /// Add the generic and colored taxes (Thalia, Sphere of Resistance, the
    /// Invasion Leeches, strive, Hinata, "or pay {3}{B}") a cast of `card` by `p` pays, before
    /// its reductions.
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
        cost.symbols.extend(super::actions::or_pay_cost_symbols(self, p, card));
        if !additional.is_empty() {
            cost.symbols.extend(super::actions::strive_cost_for_spell(card, additional.len()).symbols);
        }
        cost.add_generic(super::actions::per_target_cost_shift(self, p, (target, additional).into()).0);
        // CR 701.67 — a waterbend cost is an additional cost, paid here with mana (the hand cast names helpers).
        let x = self.scratch.announcing_x.filter(|&(id, _)| id == card.id).map(|(_, x)| x);
        if let Some((n, false)) = super::actions::waterbend_amount(&card.definition, x) {
            cost.add_generic(n);
        }
    }

    /// CR 601.2f — `cost`, whatever way `card` is cast from `from` for it, with what is added to it and then what is taken
    /// off; the floor (Trinisphere) is the caller's, after any cut of its own.
    pub(crate) fn settle_cast_cost<'a>(
        &self,
        p: usize,
        card: &CardInstance,
        aims: impl Into<Aims<'a>>,
        x: Option<u32>,
        from: crate::card::Zone,
        cost: &mut ManaCost,
    ) {
        use crate::card::Zone;
        let aims: Aims<'_> = aims.into();
        self.add_spell_taxes(p, card, aims.first, aims.rest, cost);
        cost.reduce_generic(super::actions::cost_reduction_for_spell_full(
            self, p, card, aims, from == Zone::Graveyard, from == Zone::Exile,
        ));
        super::actions::apply_colored_cost_statics(self, p, card, aims, cost);
        self.printed_cost_cuts(p, card, aims, x, cost);
    }

    /// What the spell itself takes off for what was announced: "costs {2} less for each permanent sacrificed this way"
    /// (Dargo; the count rides the cast's X), "{1}{U} less if it targets an instant or sorcery spell" (Brush Off, any of its
    /// targets).
    pub(crate) fn printed_cost_cuts(&self, p: usize, card: &CardInstance, aims: Aims<'_>, x: Option<u32>, cost: &mut ManaCost) {
        let def = &card.definition;
        if def.self_cost_reduction_per_sacrificed {
            cost.reduce_generic(x.unwrap_or(0).saturating_mul(def.self_cost_reduction_per_sacrificed_amount.max(1)));
        }
        if let Some((filter, less)) = &def.self_cost_reduction_cost_if_target
            && aims.iter().any(|t| self.evaluate_requirement_static(filter, t, p, Some(card.id)))
        {
            cost.reduce_by_cost(less);
        }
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
    if def.adventure.is_some() || def.omen.is_some() {
        // CR 715.3b — none of the creature's text: its affinity is its own (Hearth Elemental).
        def = crate::card::CardDefinition {
            name: def.name,
            effect: def.effect,
            adventure: def.adventure,
            omen: def.omen,
            ..Default::default()
        };
    }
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

/// What a permission to cast exiled `card` bills for a face (or half) of it that prints `cost`:
/// nothing for a free one, that much of any mana where the grant said so (CR 609.4b).
pub(crate) fn face_cost_from_exile(card: &CardInstance, cost: &ManaCost) -> ManaCost {
    let generic = |c: &ManaCost| c.symbols.iter().all(|s| matches!(s, crate::mana::ManaSymbol::Generic(_) | crate::mana::ManaSymbol::X));
    match card.granted_alt_cast_cost_eot.as_ref() {
        None => ManaCost::default(),
        Some(g) if *g != card.definition.cost && generic(g) && !generic(&card.definition.cost) => {
            cost.payable_with_any_type()
        }
        Some(_) => cost.clone(),
    }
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
    /// The cost of a half that prints `cost`, cast from where the card is: a hop out of exile
    /// goes by its permission.
    pub(crate) fn half_cost_where_it_is(&self, p: usize, card_id: crate::card::CardId, cost: &ManaCost) -> ManaCost {
        // Off Bolas's Citadel it is life, paid in `cast_face_off_the_top`.
        if self.scratch.face_for_life && self.casting_hop == Some((card_id, crate::game::HopFrom::LibraryTop)) {
            return ManaCost::default();
        }
        let card = self.players[p].hand.iter().find(|c| c.id == card_id && self.lent_for_another_cost(c));
        card.map_or_else(|| cost.clone(), |c| face_cost_from_exile(c, cost))
    }

    /// The top card of `p`'s library, when `action` casts it otherwise than by its front for its mana
    /// cost (`lent_cast.rs`) and a "from the top of your library" covers; the life it costs where that is
    /// paid "rather than pay its mana cost" (Bolas's Citadel).
    pub(crate) fn library_top_face_cast(
        &self,
        p: usize,
        action: &super::types::GameAction,
    ) -> Option<(crate::card::CardId, Option<u32>)> {
        use super::lent_cast::{LentKind, lent_kind};
        use crate::effect::StaticEffect;
        let (card_id, kind) = lent_kind(action)?;
        // `library_top_alt.rs` has the alternative costs.
        if matches!(action, super::types::GameAction::CastSpellAlternative { .. }) {
            return None;
        }
        let top = self.players[p].library.first().filter(|c| c.id == card_id)?;
        let face = Self::as_cast(top, action)?;
        if self.cast_from_zone_blocked(p, &face.definition, crate::card::Zone::Library) {
            return None;
        }
        let covers = self.players[p].play_from_top_this_turn
            || self.may_play_any_library_top(p)
            || self.battlefield.iter().filter(|c| c.controller == p).any(|c| {
                c.definition.static_abilities.iter().filter_map(|sa| self.active_static(&sa.effect, c)).any(|eff| {
                    match eff {
                        StaticEffect::PlayFromLibraryTop { filter } => self.library_top_grant_covers(filter, c, &face, p),
                        StaticEffect::PlayFromLibraryTopOncePerTurn { filter } => {
                            !self.players[p].cast_from_library_top_this_turn && self.library_top_grant_covers(filter, c, &face, p)
                        }
                        _ => false,
                    }
                })
            });
        if covers {
            return Some((card_id, None));
        }
        // Life rather than the mana cost is one alternative cost already (CR 118.9a).
        if !matches!(kind, LentKind::Face | LentKind::Added) {
            return None;
        }
        let for_life = self.players[p].play_from_top_pay_life_this_turn
            || self.battlefield.iter().filter(|c| c.controller == p).any(|c| {
                c.definition.static_abilities.iter().filter_map(|sa| self.active_static(&sa.effect, c)).any(|eff| {
                    matches!(eff, StaticEffect::PlayFromLibraryTopPayLife { filter } if self.library_top_grant_covers(filter, c, &face, p))
                })
            });
        for_life.then_some((card_id, Some(face.definition.cost.cmc())))
    }

    /// Cast [`library_top_face_cast`](Self::library_top_face_cast)'s card through the hand
    /// pipeline; refused, or stopped to ask, it is back on top.
    pub(crate) fn cast_face_off_the_top(
        &mut self,
        p: usize,
        (id, life): (crate::card::CardId, Option<u32>),
        action: super::types::GameAction,
    ) -> Result<Vec<super::types::GameEvent>, super::types::GameError> {
        if life.is_some_and(|n| !self.cost_life_payable(p, n)) {
            return Err(super::types::GameError::InsufficientLife);
        }
        let mut card = self.players[p].library.remove(0);
        // Kicked, it owes the kicker alone (CR 118.9d).
        let added = life.is_some() && matches!(super::lent_cast::lent_kind(&action), Some((_, super::lent_cast::LentKind::Added)));
        if added {
            card.granted_alt_cast_cost_eot = Some(ManaCost::default());
        }
        self.players[p].hand.push(card);
        self.casting_hop = Some((id, crate::game::HopFrom::LibraryTop));
        self.scratch.lent_otherwise |= added;
        let cast = match (life, action) {
            (Some(_), super::types::GameAction::CastSpellBack { target, additional_targets, mode, x_value, .. }) => {
                self.cast_modal_back_free(p, id, target, additional_targets, mode, x_value)
            }
            (life, action) => {
                self.scratch.face_for_life = life.is_some();
                let cast = self.perform_action_dispatch(action);
                if life.is_some() {
                    self.scratch.face_for_life = false;
                }
                cast
            }
        };
        self.casting_hop = None;
        if added {
            self.scratch.lent_otherwise = false;
        }
        if let Some(n) = life.filter(|_| cast.is_ok() && !self.players[p].has_in_hand(id)) {
            self.pay_life_cost(p, n);
        }
        if let Some(mut card) = self.players[p].remove_from_hand(id) {
            if added {
                card.granted_alt_cast_cost_eot = None;
            }
            self.players[p].library.insert(0, card);
        }
        cast
    }

    /// `id`, in hand, cast as its modal back without paying its mana cost.
    fn cast_modal_back_free(
        &mut self,
        p: usize,
        id: crate::card::CardId,
        target: Option<Target>,
        more: Vec<Target>,
        mode: Option<usize>,
        x_value: Option<u32>,
    ) -> Result<Vec<super::types::GameEvent>, super::types::GameError> {
        let turn = |g: &mut Self, back: bool| {
            if let Some(c) = g.players[p].hand.iter_mut().find(|c| c.id == id) {
                if back { c.play_back_face() } else { c.revert_transform() }
            }
        };
        turn(self, true);
        let aim = super::effects::cast_aim::CastAim { mode, picks: Vec::new(), target, more };
        let cast = self.cast_card_aimed(p, id, crate::card::Zone::Hand, aim, x_value, false);
        // Refused, or `Ok` with the card still in hand (a lock, no legal target): the front again.
        turn(self, false);
        match cast {
            Ok(_) if self.players[p].has_in_hand(id) => Err(super::types::GameError::TargetRequired),
            cast => cast,
        }
    }

    /// The right half of a split card in the graveyard, by a flashback something gave it
    /// (Snapcaster Mage, Past in Flames): that half alone is cast, for its own cost (CR 709.3b).
    pub(crate) fn cast_buried_half(
        &mut self,
        at: usize,
        target: Option<Target>,
        more: Vec<Target>,
        mode: Option<usize>,
        x_value: Option<u32>,
    ) -> Result<Vec<super::types::GameEvent>, super::types::GameError> {
        let p = self.priority.player_with_priority;
        let card = &self.players[p].graveyard[at];
        let id = card.id;
        let Some(half) = card.definition.split.as_ref().filter(|s| !s.aftermath).map(|s| s.right.clone()) else {
            return Err(super::types::GameError::CardNotInHand(id));
        };
        let mut def = (*half_spell_probe(card, Some(card.definition.half_name(1)), &half.cost, &half.card_types).definition.arc()).clone();
        def.effect = half.effect;
        def.split = None;
        // Past in Flames here is a permission to cast it, billed like one from exile.
        let permitted = card.may_play_until.is_some_and(|m| m.player == p);
        let was = (card.granted_flashback_eot.clone(), card.granted_alt_cast_cost_eot.clone());
        let billed = was.1.is_some().then(|| face_cost_from_exile(card, &half.cost));
        let own_cost = was.0.as_ref() == Some(&card.definition.cost);
        let card = &mut self.players[p].graveyard[at];
        card.front_face = Some(card.definition.arc());
        card.set_definition(std::sync::Arc::new(def));
        if own_cost {
            card.granted_flashback_eot = Some(half.cost);
        }
        if billed.is_some() {
            card.granted_alt_cast_cost_eot = billed;
        }
        let cast = if permitted {
            self.cast_from_zone_without_paying(id, target, more, mode, x_value)
        } else {
            self.cast_flashback(id, target, more, mode, x_value)
        };
        if cast.is_err()
            && let Some(c) = self.players[p].graveyard.iter_mut().find(|c| c.id == id)
        {
            c.revert_transform();
            if own_cost {
                c.granted_flashback_eot = was.0;
            }
            if was.1.is_some() {
                c.granted_alt_cast_cost_eot = was.1;
            }
        }
        cast
    }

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
        let less = super::actions::cost_reduction_for_spell_full(self, p, probe, (target, additional), from_graveyard, false);
        if less > 0 {
            cost.reduce_generic(less);
        }
        super::actions::apply_colored_cost_statics(self, p, probe, (target, additional), cost);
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
    pub(crate) fn cost_payments_restricted(&self, seat: usize) -> bool {
        self.cost_restriction_present(seat, false)
    }

    /// Yasharn, Implacable Earth on the battlefield: no life payments and no
    /// *nonland* sacrifices as costs of spells or activated abilities.
    pub(crate) fn nonland_sacrifice_costs_restricted(&self, seat: usize) -> bool {
        self.cost_restriction_present(seat, true)
    }

    /// The shared walk: either static bans paying life (`nonland_only` false
    /// answers "any ban"); `nonland_only` asks for Yasharn's alone.
    fn cost_restriction_present(&self, seat: usize, nonland_only: bool) -> bool {
        use crate::effect::StaticEffect;
        self.battlefield.has_life_static()
            && self.battlefield.iter().any(|c| {
                self.reaches(c.controller, seat) && c.definition.static_abilities.iter().any(|sa| match self.active_static_where(&sa.effect, c, |e| matches!(e, StaticEffect::PlayersCantPayLifeOrSacrificeNonlandForCosts | StaticEffect::PlayersCantPayLifeOrSacrificeCreaturesForCosts)) {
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
                && !self.cost_payments_restricted(p)
                && (mana_ability || !self.nonmana_life_costs_banned(p)))
    }

    /// Karn's Sylex on the battlefield: no life payments for spells or
    /// non-mana abilities.
    fn nonmana_life_costs_banned(&self, seat: usize) -> bool {
        use crate::effect::StaticEffect;
        self.battlefield.has_life_static()
            && self.battlefield.iter().any(|c| {
                self.reaches(c.controller, seat) && c.definition.static_abilities.iter().any(|sa| {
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
            && !(self.cost_payments_restricted(c.controller)
                && (self.computed_is_creature(c)
                    || (!self.computed_has_card_type(c, crate::card::CardType::Land)
                        && self.nonland_sacrifice_costs_restricted(c.controller))))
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

    /// CR 601.2h — `ids` a cost is about to tap, or that attack: marked tapped while its mana is made, so none of them
    /// makes it. What was untapped comes back for [`Self::let_go`].
    pub(crate) fn hold_tapped(&mut self, ids: &[crate::card::CardId]) -> Vec<crate::card::CardId> {
        let held: Vec<_> = ids.iter().copied().filter(|&id| self.battlefield_find(id).is_some_and(|c| !c.tapped)).collect();
        for &id in &held {
            if let Some(c) = self.battlefield.find_by_id_mut(id) {
                c.tapped = true;
            }
        }
        held
    }

    pub(crate) fn let_go(&mut self, held: &[crate::card::CardId]) {
        for &id in held {
            if let Some(c) = self.battlefield.find_by_id_mut(id) {
                c.tapped = false;
            }
        }
    }

    /// The permanents a "sacrifice N" among `costs` can't do without: no mana ability may eat them first.
    pub(crate) fn sole_sacrifices(&self, p: usize, costs: &[crate::card::AdditionalCastCost]) -> Vec<crate::card::CardId> {
        let mut out = Vec::new();
        for c in costs {
            if let crate::card::AdditionalCastCost::SacrificePermanent { filter, count } = c {
                let ids: Vec<_> = self
                    .battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == p
                            && self.sacrificeable_for_cost(c)
                            && self.evaluate_requirement_static_on(filter, c, p, None)
                    })
                    .map(|c| c.id)
                    .collect();
                if ids.len() <= *count as usize {
                    out.extend(ids);
                }
            }
        }
        out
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

    /// Take one granted copy of `ability` off `perm`, phased out or not (CR 702.26f).
    pub(crate) fn drop_activated_grant(&mut self, perm: crate::card::CardId, ability: &crate::effect::ActivatedAbility) {
        let away = self.phased_out.iter().position(|c| c.id == perm);
        let found = match away {
            Some(i) => Some(&mut self.phased_out[i]),
            None => self.battlefield_find_mut(perm),
        };
        if let Some(c) = found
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
