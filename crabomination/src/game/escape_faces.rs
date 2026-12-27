//! CR 702.138 on a card of several faces: an escape something gave it (Underworld Breach) is for whichever way it is cast,
//! the right half of a split card, an Adventure or a modal back among them, at that face's own cost and the same exile
//! (ruling 2020-01-24). `GameAction::CastEscape` is the front's; the other faces keep their own action from the graveyard.

use super::GameState;
use super::types::{GameAction, GameError, GameEvent, StackItem};
use crate::card::{CardId, CardInstance, Zone};

impl GameState {
    /// The cards a given escape exiles, and the once-a-turn grant it spends, when its cost is "equal to the card's mana cost".
    pub(crate) fn face_escape(&self, p: usize, card: &CardInstance) -> Option<(u32, Option<CardId>)> {
        if card.definition.has_escape().is_some() {
            return None;
        }
        let (cost, n, once) = self.effective_escape_grant(card, p)?;
        (cost == card.definition.cost && !self.cast_from_zone_blocked(p, &card.definition, Zone::Graveyard)).then_some((n, once))
    }

    /// The buried card `action` would cast by another face than its front, for an escape it was given.
    pub(crate) fn escaping_face(&self, p: usize, action: &GameAction) -> Option<&CardInstance> {
        use GameAction as A;
        let (A::CastSplitRight { card_id, .. } | A::CastAdventure { card_id, .. } | A::CastSpellBack { card_id, .. }) = action else {
            return None;
        };
        let card = self.players[p].graveyard.iter().find(|c| c.id == *card_id)?;
        // A flashback or a plain permission it has besides costs no cards.
        let otherwise = card.may_play_until.is_some_and(|m| m.player == p)
            || card.granted_flashback_eot.is_some()
            || card.may_cast_back_from_graveyard
            || self.adventure_grant_live(p, *card_id);
        (!otherwise && self.face_escape(p, card).is_some()).then_some(card)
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

    /// Cast `card_id` out of the graveyard by the face `cast` names, exiling the cards its escape asks for: the ones a
    /// person picked ([`Self::pose_cost_cards`]), else the engine's.
    pub(crate) fn cast_face_by_escape(
        &mut self,
        card_id: CardId,
        cast: impl FnOnce(&mut Self) -> Result<Vec<GameEvent>, GameError>,
    ) -> Result<Vec<GameEvent>, GameError> {
        let p = self.priority.player_with_priority;
        let picks = take_opt_scratch!(self.pending_escape_cards);
        let missing = GameError::CardNotInHand(card_id);
        let Some(card) = self.players[p].graveyard.iter().find(|c| c.id == card_id) else { return Err(missing) };
        let Some((n, once)) = self.face_escape(p, card) else { return Err(missing) };
        let exiled = match &picks {
            Some(ids) => ids.clone(),
            None => self.least_escape_cards(p, card, n).ok_or(GameError::SelectionRequirementViolated)?,
        };
        let buried = |id: &CardId| *id != card_id && self.players[p].graveyard.iter().any(|c| c.id == *id);
        if exiled.len() != n as usize || !exiled.iter().all(buried) || exiled.iter().enumerate().any(|(i, a)| exiled[..i].contains(a)) {
            return Err(GameError::SelectionRequirementViolated);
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
                (card.cast_from_escape, card.cast_from_graveyard, card.cast_from_hand) = (true, true, false);
            }
        }
        self.players[p].graveyard_sac_cast_sources_this_turn.extend(once);
        self.entered_from_graveyard_this_turn.insert(card_id);
        self.note_left_graveyard(p, card_id, &mut events);
        Ok(events)
    }
}
