//! A card of several faces cast out of the graveyard by another face than its front: the right half of a split card, an
//! Adventure or Omen, a modal back. Whatever lets its owner cast "a spell" from there lets them cast that one, if that spell
//! is what the permission names (CR 601.3e, 709.3a, 712.11b, 715.3a: Petty Theft under Kess, not Brazen Borrower), at that
//! face's own cost. An escape something gave it (Underworld Breach, ruling 2020-01-24) is one such permission.
//! `GameAction::{CastEscape, CastSpell, CastFromZoneWithoutPaying}` are the front's.

use super::GameState;
use super::types::{GameAction, GameError, GameEvent, StackItem, Target};
use crate::card::{CardId, CardInstance, SelectionRequirement, Zone};
use crate::effect::Effect;

/// What lets a buried face be cast.
pub(crate) enum FaceGrant {
    /// An escape whose cost is "equal to the card's mana cost": the cards it exiles, the once-a-turn grant it spends.
    Escape { cards: u32, once: Option<CardId> },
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

    /// The count and the source of an escape something gave `card`, in `p`'s graveyard, for its mana cost.
    fn given_escape(&self, p: usize, card: &CardInstance) -> Option<FaceGrant> {
        if card.definition.has_escape().is_some() {
            return None;
        }
        let (cost, cards, once) = self.effective_escape_grant(card, p)?;
        (cost == card.definition.cost).then_some(FaceGrant::Escape { cards, once })
    }

    /// The buried card `action` casts by another face than its front, and what lets `p` do so.
    pub(crate) fn buried_face_grant(&self, p: usize, action: &GameAction) -> Option<(&CardInstance, FaceGrant)> {
        use GameAction as A;
        let (A::CastSplitRight { card_id, .. }
        | A::CastAdventure { card_id, .. }
        | A::CastOmen { card_id, .. }
        | A::CastSpellBack { card_id, .. }) = action
        else {
            return None;
        };
        let card = self.players[p].graveyard.iter().find(|c| c.id == *card_id)?;
        // Those have a door of their own (`cast_buried_half`, `cast_adventure`, `cast_spell_back_face`).
        let otherwise = matches!(action, A::CastSplitRight { .. }) && card.may_play_until.is_some_and(|m| m.player == p)
            || card.granted_flashback_eot.is_some()
            || card.may_cast_back_from_graveyard
            || self.adventure_grant_live(p, *card_id);
        if otherwise {
            return None;
        }
        let face = Self::other_face(card, action)?;
        if self.cast_from_zone_blocked(p, &face.definition, Zone::Graveyard) {
            return None;
        }
        let this_turn = self
            .turn
            .graveyard_cast_eot
            .iter()
            .find(|(seat, _, filter, _)| *seat == p && self.evaluate_requirement_on_card(filter, &face, p))
            .map(|&(.., exile_after)| FaceGrant::ThisTurn { exile_after });
        let grant = this_turn
            .or_else(|| self.graveyard_cast_source(p, &face).map(|(grant, sacrifice)| FaceGrant::Source { grant, sacrifice }))
            .or_else(|| self.given_escape(p, card))?;
        Some((card, grant))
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

    /// Cast `card_id` out of the graveyard by the face `cast` names. An escape exiles the cards a person picked
    /// ([`Self::pose_cost_cards`]), else the engine's.
    pub(crate) fn cast_buried_face(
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
        let Some(card) = Self::take_card(&mut self.players[p].graveyard, card_id) else { return Err(missing) };
        self.players[p].hand.push(card);
        self.casting_hop = Some((card_id, super::HopFrom::Graveyard));
        let cast = cast(self);
        self.casting_hop = None;
        if cast.is_ok() && self.unhop_suspended(p, card_id, |g, c| g.reinsert_in_graveyard(p, at, c)) {
            self.scratch.pending_escape_cards = picks;
            return cast;
        }
        let mut events = match cast {
            Ok(events) => events,
            Err(e) => {
                if let Some(card) = Self::take_card(&mut self.players[p].hand, card_id) {
                    self.reinsert_in_graveyard(p, at, card);
                }
                return Err(e);
            }
        };
        for id in exiled {
            if let Some(mut c) = Self::take_card(&mut self.players[p].graveyard, id) {
                self.note_exiled_from_graveyard(p, id, &mut events);
                c.exiled_with = Some(card_id);
                self.exile.push(c);
            }
        }
        for item in self.stack.iter_mut() {
            if let StackItem::Spell { card, .. } = item
                && card.id == card_id
            {
                (card.cast_from_graveyard, card.cast_from_hand, card.may_play_until) = (true, false, None);
                card.cast_from_escape = matches!(grant, FaceGrant::Escape { .. });
            }
        }
        self.entered_from_graveyard_this_turn.insert(card_id);
        self.note_left_graveyard(p, card_id, &mut events);
        match grant {
            FaceGrant::Escape { once, .. } => self.players[p].graveyard_sac_cast_sources_this_turn.extend(once),
            FaceGrant::ThisTurn { exile_after: true } => self.mark_spell_exiles_on_resolve(card_id),
            FaceGrant::ThisTurn { .. } => {}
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
