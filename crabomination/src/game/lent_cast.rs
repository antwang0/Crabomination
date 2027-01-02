//! A spell cast by a permission from the graveyard, exile or the library's top is announced and paid like one from the hand
//! (CR 601.2, 601.3e): kicked, overloaded, with convoke, face down, or by another face of its card. Whatever lets a player
//! cast "a spell" lets them cast it so, if the spell it then is is what the permission names (CR 709.3a, 712.11b, 715.3a:
//! Petty Theft under Kess, not Brazen Borrower). The card hops into the hand for the ordinary pipeline, tagged with where it
//! came from. An alternative cost needs the mana cost to be what the permission leaves to pay (CR 118.9a): none on a free
//! cast, nor on an escape (Underworld Breach), whose own cost is one.
//!
//! The graveyard's permissions are read here ([`GameState::buried_grant`]); exile's are in `exile_cast.rs`, the library
//! top's in `cast_cost.rs`. A plain `CastSpell` from those zones has its own routes.

use super::GameState;
use super::types::{GameAction, GameError, GameEvent, StackItem, Target};
use crate::card::{CardDefinition, CardId, CardInstance, CardType, SelectionRequirement, Zone};
use crate::effect::Effect;

/// How a [`GameAction`] departs from casting the card's front for its mana cost.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LentKind {
    /// Additional costs, or another way to pay (kicker, buyback, casualty, spree, convoke, delve).
    Added,
    /// CR 118.9 — instead of the mana cost: overload, evoke, bestow, morph, mutate.
    Alternative,
    /// The card is another spell at a mana cost of its own: a prototype, a Room's door.
    Shape,
    /// Another face of the card.
    Face,
}

/// The card such an action casts, and how.
pub(crate) fn lent_kind(action: &GameAction) -> Option<(CardId, LentKind)> {
    use GameAction as A;
    use LentKind as K;
    Some(match action {
        A::CastSpellKicked { card_id, .. }
        | A::CastSpellKickers { card_id, .. }
        | A::CastSpellMultikicked { card_id, .. }
        | A::CastSpellBuyback { card_id, .. }
        | A::CastSpellEntwine { card_id, .. }
        | A::CastSpellConvoke { card_id, .. }
        | A::CastSpellDelve { card_id, .. }
        | A::CastSpellConvokeDelve { card_id, .. }
        | A::CastSpellWaterbend { card_id, .. }
        | A::CastSpellCasualty { card_id, .. }
        | A::CastSpellBargain { card_id, .. }
        | A::CastSpellReplicate { card_id, .. }
        | A::CastSpellSquad { card_id, .. }
        | A::CastSpellConspire { card_id, .. }
        | A::CastSpellSpliced { card_id, .. }
        | A::CastSpellSacrificeReduce { card_id, .. }
        | A::CastSpellSpree { card_id, .. }
        | A::CastGift { card_id, .. } => (*card_id, K::Added),
        A::CastSpellAlternative { card_id, .. }
        | A::CastSpellGrantedAlternative { card_id, .. }
        | A::CastBestow { card_id, .. }
        | A::CastFaceDown { card_id }
        | A::CastMutate { card_id, .. } => (*card_id, K::Alternative),
        A::CastPrototype { card_id, .. } | A::CastRoomDoor { card_id, .. } => (*card_id, K::Shape),
        A::CastSplitRight { card_id, .. } | A::CastAdventure { card_id, .. } | A::CastOmen { card_id, .. } | A::CastSpellBack { card_id, .. } => {
            (*card_id, K::Face)
        }
        _ => return None,
    })
}

/// What lets a buried card be cast.
pub(crate) enum FaceGrant {
    /// "You may cast that card", for its mana cost or what the grant says instead.
    Lent { exile_after: bool },
    /// A static that spends the permanent type it names, or nothing (Muldrotha, Abandoned Sarcophagus).
    Type(Option<CardType>),
    /// One creature spell this turn (Chainer, Nightmare Adept).
    Creature,
    /// An escape whose cost is "equal to the card's mana cost": the cards it exiles, the once-a-turn grant it spends.
    Escape { cards: u32, once: Option<CardId> },
    /// CR 702.34a, 118.9a — flashback, for that cost: additional costs are paid beside it (a kicked Burst Lightning under
    /// Snapcaster Mage, a delved Treasure Cruise).
    Flashback { cost: crate::mana::ManaCost },
    /// "Until end of turn, you may cast [spells] from your graveyard" (Yawgmoth's Will).
    ThisTurn { exile_after: bool },
    /// "Once during each of your turns" (Kess): the permanent that says so, what it has sacrificed.
    Source { grant: CardId, sacrifice: Option<SelectionRequirement> },
}

impl GameState {
    /// `card` as the spell `action` makes of it, when that is another face than its front (CR 709.3b, 712.8c, 715.3b).
    pub(crate) fn other_face(card: &CardInstance, action: &GameAction) -> Option<CardInstance> {
        use super::cast_cost::half_spell_probe;
        use GameAction as A;
        let d = &card.definition;
        match action {
            A::CastAdventure { .. } => d.adventure.as_ref().map(|a| half_spell_probe(card, Some(a.name), &a.cost, &a.card_types)),
            A::CastOmen { .. } => d.omen.as_ref().map(|a| half_spell_probe(card, Some(a.name), &a.cost, &a.card_types)),
            A::CastSplitRight { .. } => d
                .split
                .as_ref()
                .filter(|s| !s.aftermath)
                .map(|s| half_spell_probe(card, Some(d.half_name(1)), &s.right.cost, &s.right.card_types)),
            A::CastSpellBack { .. } if !d.is_transforming_dfc() => {
                let back = d.back_face.as_deref().filter(|b| !b.is_land())?;
                let mut probe = CardInstance::new(card.id, back.clone(), card.owner);
                probe.controller = card.controller;
                Some(probe)
            }
            _ => None,
        }
    }

    /// Every other face of `card`, its effect, and the action that casts it, not yet aimed.
    pub(crate) fn other_faces(card: &CardInstance) -> Vec<(CardInstance, &Effect, GameAction)> {
        use GameAction as A;
        let (card_id, target, mode, x_value) = (card.id, None, None, None);
        let d = &card.definition;
        [
            d.adventure.as_ref().map(|a| (&a.effect, A::CastAdventure { card_id, target: None, additional_targets: vec![], mode, x_value })),
            d.omen.as_ref().map(|a| (&a.effect, A::CastOmen { card_id, target: None, additional_targets: vec![], mode, x_value })),
            d.split.as_ref().map(|s| (&s.right.effect, A::CastSplitRight { card_id, target: None, additional_targets: vec![], mode, x_value })),
            d.back_face.as_ref().map(|b| (&b.effect, A::CastSpellBack { card_id, target, additional_targets: vec![], mode, x_value })),
        ]
        .into_iter()
        .flatten()
        .filter_map(|(effect, action)| Some((Self::other_face(card, &action)?, effect, action)))
        .collect()
    }

    /// `card` as the spell `action` makes of it (CR 601.3e): a face, a prototype, an Aura, a nameless 2/2. `None` when the
    /// card has no such face.
    pub(crate) fn as_cast(card: &CardInstance, action: &GameAction) -> Option<CardInstance> {
        use GameAction as A;
        let shown = |def: CardDefinition| {
            let mut probe = CardInstance::new(card.id, def, card.owner);
            probe.controller = card.controller;
            probe
        };
        match action {
            A::CastPrototype { .. } => card.definition.with_prototype_applied().map(shown),
            A::CastFaceDown { .. } => {
                Some(shown(CardDefinition { card_types: vec![CardType::Creature], power: 2, toughness: 2, ..Default::default() }))
            }
            A::CastBestow { .. } => {
                let mut def = (*card.definition.arc()).clone();
                def.card_types = vec![CardType::Enchantment];
                def.subtypes = Default::default();
                Some(shown(def))
            }
            _ if lent_kind(action)?.1 == LentKind::Face => Self::other_face(card, action),
            _ => Some(card.clone()),
        }
    }

    /// The permission `card` hopped into the hand by asks something else than its mana cost. Settled as it hops: a
    /// prototype or a mutating creature carries another cost by the time it is paid.
    pub(crate) fn lent_for_another_cost(&self, card: &CardInstance) -> bool {
        self.scratch.lent_otherwise && self.casting_hop.is_some_and(|(id, _)| id == card.id)
    }

    /// Run `cast` on `card`, a copy of the one just put into the hand from `from`.
    pub(crate) fn on_a_hop<T>(&mut self, card: &CardInstance, from: super::HopFrom, lent: bool, cast: impl FnOnce(&mut Self) -> T) -> T {
        let pays = card.granted_alt_cast_cost_eot.as_ref() == Some(&card.definition.cost) && !card.definition.no_mana_cost;
        if lent && !pays {
            self.scratch.lent_otherwise = true;
        }
        self.casting_hop = Some((card.id, from));
        let done = cast(self);
        self.casting_hop = None;
        if self.scratch.lent_otherwise {
            self.scratch.lent_otherwise = false;
        }
        done
    }

    /// The count and the source of an escape something gave `card`, in `p`'s graveyard, for its mana cost.
    fn given_escape(&self, p: usize, card: &CardInstance) -> Option<FaceGrant> {
        if card.definition.has_escape().is_some() {
            return None;
        }
        let (cost, cards, once) = self.effective_escape_grant(card, p)?;
        (cost == card.definition.cost).then_some(FaceGrant::Escape { cards, once })
    }

    /// What `p` pays to cast buried `card` by flashback, unless that asks for more than mana.
    fn given_flashback(&self, p: usize, card: &CardInstance) -> Option<FaceGrant> {
        let def = &card.definition;
        let second = self.flashback_as_given(p, card);
        if second.is_none() && (!super::actions::flashback_additional_costs(def, 0).is_empty()
            || def.flashback_condition.as_ref().is_some_and(|c| {
                !self.evaluate_predicate(c, &super::effects::EffectContext::for_spell(p, None, 0, 0))
            }))
        {
            return None;
        }
        let mut cost = second.or_else(|| card.effective_flashback().cloned()).or_else(|| self.graveyard_flashback_grant(p, card))?;
        let (less, more) = self.flashback_cost_shift(p, card);
        if more > 0 {
            cost.add_generic(more);
        }
        if less > 0 {
            cost.reduce_generic(less);
        }
        Some(FaceGrant::Flashback { cost })
    }

    /// The buried card `action` casts otherwise than by its front for its mana cost, and what lets `p` do so.
    pub(crate) fn buried_grant(&self, p: usize, action: &GameAction) -> Option<(&CardInstance, FaceGrant)> {
        use GameAction as A;
        let (id, kind) = lent_kind(action)?;
        let card = self.players[p].graveyard.iter().find(|c| c.id == id)?;
        let lent = card.may_play_until.filter(|m| m.player == p && !m.pay_life && !m.miracle && self.may_play_usable(m));
        // Those have a door of their own (`cast_buried_half`, `cast_adventure`, `cast_spell_back_face`,
        // `cast_alternative_from_graveyard`, `cast_bestow`, `cast_mutate`).
        let otherwise = match action {
            A::CastSplitRight { .. } => lent.is_some() || card.granted_flashback_eot.is_some(),
            A::CastSpellBack { .. } => card.may_cast_back_from_graveyard,
            A::CastAdventure { .. } => self.adventure_grant_live(p, id),
            A::CastSpellAlternative { .. } => {
                card.definition.alternative_cost.as_ref().is_some_and(|a| a.from_graveyard || a.also_from_graveyard)
                    || self.graveyard_sneak_alt(p, id).is_some()
            }
            A::CastBestow { .. } => self.bestows_from_graveyard(p, id),
            A::CastMutate { .. } => card.definition.mutate_from_graveyard,
            _ => false,
        };
        if otherwise {
            return None;
        }
        let spell = Self::as_cast(card, action)?;
        if self.cast_from_zone_blocked(p, &spell.definition, Zone::Graveyard) {
            return None;
        }
        let open = |g: &&super::graveyard_cast::GraveyardCastGrant| g.seat == p && g.group.is_none() && g.whose.is_none_or(|w| w == card.owner);
        let this_turn = || {
            let mut grants = self.turn.graveyard_cast_eot.iter().filter(open);
            let hit = grants.find(|g| self.evaluate_requirement_on_card(&g.filter, &spell, p))?;
            Some(FaceGrant::ThisTurn { exile_after: hit.exile_after })
        };
        // A permission for the card itself; one a this-turn grant stamped is judged by that grant, on the spell.
        let on_the_card = || {
            let m = lent?;
            let stamped = self.turn.graveyard_cast_eot.iter().filter(open).any(|g| self.evaluate_requirement_on_card(&g.filter, card, p));
            let pays = card.granted_alt_cast_cost_eot.as_ref() == Some(&card.definition.cost);
            (!stamped && (pays || kind == LentKind::Added)).then_some(FaceGrant::Lent { exile_after: m.exile_after })
        };
        let escape = || if kind == LentKind::Alternative { None } else { self.given_escape(p, card) };
        let grant = this_turn()
            .or_else(on_the_card)
            .or_else(|| self.graveyard_cast_type_for(p, &spell).map(FaceGrant::Type))
            .or_else(|| self.graveyard_cast_source(p, &spell).map(|(grant, sacrifice)| FaceGrant::Source { grant, sacrifice }))
            .or_else(|| self.graveyard_creature_cast_for(p, &spell).then_some(FaceGrant::Creature))
            .or_else(escape)
            .or_else(|| if kind == LentKind::Added { self.given_flashback(p, card) } else { None })?;
        Some((card, grant))
    }

    /// CR 700.2a, 601.2b — a plain cast of `card` from a graveyard or exile that names no modes though the spell has them
    /// chosen as it is cast (Cryptic Command, a Spree): a person is asked, anyone else has the most they can pay for.
    /// `None` when the plain cast is all there is to say.
    pub(crate) fn cast_naming_modes(&mut self, card: &CardInstance, x_value: Option<u32>) -> Option<Result<Vec<GameEvent>, GameError>> {
        let p = self.priority.player_with_priority;
        if !super::effects::cast_aim::names_modes_as_cast(&card.definition.effect) {
            return None;
        }
        let plain = GameAction::CastSpellSpree { card_id: card.id, spree_modes: vec![], target: None, additional_targets: vec![], x_value };
        if self.buried_grant(p, &plain).is_none() && self.kept_hop_card(p, &plain).is_none() && self.exile_hop_card(p, &plain).is_none() {
            return None;
        }
        let x = x_value.unwrap_or(0);
        let asks = self.poses_to_person(p) && self.scratch.rehearsal.is_some();
        let mut aim = if asks { self.aim_free_cast(p, card.id) } else { self.auto_cast_aim(card, p, x) };
        while let Some(at) = aim {
            let less = if asks { None } else { self.with_a_mode_less(card, p, x, &at) };
            let cast = self.perform_action_dispatch(GameAction::CastSpellSpree {
                card_id: card.id,
                spree_modes: at.picks,
                target: at.target,
                additional_targets: at.more,
                x_value,
            });
            if cast.is_ok() || less.is_none() {
                return Some(cast);
            }
            aim = less;
        }
        Some(Err(GameError::TargetRequired))
    }

    /// The `n` other buried cards `p` misses least: none with an escape of its own, then lands, then the cheapest. An
    /// escape somebody gave them all (Underworld Breach) is gone by the end of the turn, and keeps none of them back.
    pub(crate) fn least_escape_cards(&self, p: usize, card: &CardInstance, n: u32) -> Option<Vec<CardId>> {
        let filter = card.definition.escape_exile_filter.as_ref();
        let mut fodder: Vec<&CardInstance> = self.players[p]
            .graveyard
            .iter()
            .filter(|o| o.id != card.id && o.definition.has_escape().is_none())
            .filter(|o| filter.is_none_or(|f| self.requirement_on_graveyard_card(f, o, p, Some(card.id))))
            .collect();
        fodder.sort_by_key(|o| (!o.definition.is_land(), o.definition.cost.cmc(), o.id));
        (fodder.len() >= n as usize).then(|| fodder[..n as usize].iter().map(|o| o.id).collect())
    }

    /// Cast `card_id` out of the graveyard as `cast` does from the hand. An escape exiles the cards a person picked
    /// ([`Self::pose_cost_cards`]), else the engine's.
    pub(crate) fn cast_buried(
        &mut self,
        card_id: CardId,
        grant: FaceGrant,
        cast: impl FnOnce(&mut Self) -> Result<Vec<GameEvent>, GameError>,
    ) -> Result<Vec<GameEvent>, GameError> {
        let p = self.priority.player_with_priority;
        let picks = take_opt_scratch!(self.pending_escape_cards);
        let missing = GameError::CardNotInHand(card_id);
        let mut exiled = Vec::new();
        if let FaceGrant::Escape { cards: n, .. } = &grant {
            let Some(card) = self.players[p].graveyard.iter().find(|c| c.id == card_id) else { return Err(missing) };
            exiled = match &picks {
                Some(ids) => ids.clone(),
                None => self.least_escape_cards(p, card, *n).ok_or(GameError::SelectionRequirementViolated)?,
            };
            let buried = |id: &CardId| *id != card_id && self.players[p].graveyard.iter().any(|c| c.id == *id);
            let twice = exiled.iter().enumerate().any(|(i, a)| exiled[..i].contains(a));
            if exiled.len() != *n as usize || twice || !exiled.iter().all(buried) {
                return Err(GameError::SelectionRequirementViolated);
            }
        }
        let at = self.graveyard_index(p, card_id);
        let Some(mut card) = Self::take_card(&mut self.players[p].graveyard, card_id) else { return Err(missing) };
        let was = card.granted_alt_cast_cost_eot.clone();
        if let FaceGrant::Flashback { cost } = &grant {
            card.granted_alt_cast_cost_eot = Some(cost.clone());
        }
        self.players[p].hand.push(card.clone());
        let lent = matches!(grant, FaceGrant::Lent { .. } | FaceGrant::Flashback { .. });
        let cast = self.on_a_hop(&card, super::HopFrom::Graveyard, lent, cast);
        let back = |g: &mut Self, mut c: CardInstance| {
            if c.granted_alt_cast_cost_eot != was {
                c.granted_alt_cast_cost_eot = was.clone();
            }
            g.reinsert_in_graveyard(p, at, c)
        };
        if cast.is_ok() && self.unhop_suspended(p, card_id, &back) {
            self.scratch.pending_escape_cards = picks;
            return cast;
        }
        let mut events = match cast {
            Ok(events) => events,
            Err(e) => {
                if let Some(card) = Self::take_card(&mut self.players[p].hand, card_id) {
                    back(self, card);
                }
                return Err(e);
            }
        };
        let wanted = exiled.clone();
        for id in exiled {
            // CR 601.2h — one card pays one cost: for a delved one the engine picked, another.
            let other = || self.players[p].graveyard.iter().map(|c| c.id).find(|c| !wanted.contains(c));
            let id = match self.players[p].graveyard.iter().any(|c| c.id == id) {
                true => id,
                false => other().filter(|_| picks.is_none()).ok_or(GameError::SelectionRequirementViolated)?,
            };
            let Some(c) = Self::take_card(&mut self.players[p].graveyard, id) else {
                return Err(GameError::SelectionRequirementViolated);
            };
            self.note_exiled_from_graveyard(p, id, &mut events);
            self.exile.push(c);
        }
        for item in self.stack.iter_mut() {
            if let StackItem::Spell { card, .. } = item
                && card.id == card_id
            {
                (card.cast_from_graveyard, card.cast_from_hand, card.may_play_until) = (true, false, None);
                if card.granted_alt_cast_cost_eot.is_some() {
                    card.granted_alt_cast_cost_eot = None;
                }
                card.cast_from_escape = matches!(grant, FaceGrant::Escape { .. });
            }
        }
        self.entered_from_graveyard_this_turn.insert(card_id);
        self.note_left_graveyard(p, card_id, &mut events);
        match grant {
            FaceGrant::Escape { once, .. } => self.players[p].graveyard_sac_cast_sources_this_turn.extend(once),
            FaceGrant::Flashback { .. } => self.mark_spell_exiles_on_resolve(card_id),
            FaceGrant::ThisTurn { exile_after } | FaceGrant::Lent { exile_after } => {
                if exile_after {
                    self.mark_spell_exiles_on_resolve(card_id);
                }
            }
            FaceGrant::Type(used) => self.players[p].graveyard_cast_types_this_turn.extend(used),
            FaceGrant::Creature => self.spend_graveyard_creature_cast(p, card_id),
            FaceGrant::Source { grant, sacrifice } => self.spend_graveyard_grant(p, card_id, grant, sacrifice.as_ref(), &mut events),
        }
        Ok(events)
    }
}

/// A face's `action`, aimed.
pub(crate) fn aimed_face(mut action: GameAction, at: Option<Target>, more: Vec<Target>) -> GameAction {
    use GameAction as A;
    if let A::CastSplitRight { target, additional_targets, .. }
    | A::CastAdventure { target, additional_targets, .. }
    | A::CastOmen { target, additional_targets, .. }
    | A::CastSpellBack { target, additional_targets, .. } = &mut action
    {
        (*target, *additional_targets) = (at, more);
    }
    action
}
