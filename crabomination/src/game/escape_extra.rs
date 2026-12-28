//! CR 702.138 — an escape cost that also exiles a permanent you control
//! (`CardDefinition::escape_exile_permanent`, Lunar Hatchling's "Exile a land
//! you control"). The pick rides in `CastEscape::exile_cards` beside the
//! graveyard cards, so the action shape is unchanged. And which of a card's
//! escapes is the one paid for.

use crate::card::{CardId, CardInstance};
use crate::effect::ZoneDest;
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::{GameError, GameEvent, Target};
use crate::mana::ManaCost;

/// One escape, and what is exiled for it.
pub(crate) struct PaidEscape {
    pub(crate) cost: ManaCost,
    /// The once-a-turn grant it uses up (Kotis).
    pub(crate) once: Option<CardId>,
    pub(crate) cards: Vec<CardId>,
    pub(crate) permanent: Option<CardId>,
    /// The card's own, so what it exiles is "exiled with" it (Skyway Robber, CR 607.2); a lent one links nothing.
    pub(crate) own: bool,
}

impl GameState {
    /// CR 702.138a — the escape of `card` that exiling `picks` pays for. A card with one of its own may use one it was
    /// given instead (Underworld Breach, 2020-01-24); where the picks pay for either, the cheaper.
    pub(crate) fn escape_paid_with(&self, p: usize, card: &CardInstance, picks: &[CardId]) -> Result<PaidEscape, GameError> {
        let unpaid = GameError::SelectionRequirementViolated;
        let mut distinct = picks.to_vec();
        distinct.sort_unstable();
        distinct.dedup();
        if distinct.len() != picks.len() || distinct.contains(&card.id) {
            return Err(unpaid);
        }
        let buried = |ids: &[CardId]| ids.iter().all(|id| self.players[p].graveyard.iter().any(|c| c.id == *id));
        let own = card.definition.has_escape().and_then(|(cost, n)| {
            let (cards, permanent) = self.split_escape_permanent(p, card, picks).ok()?;
            let enough = match card.definition.escape_card_types() {
                Some(types) => self.buried_types_among(p, &cards) >= types,
                None => cards.len() as u32 == n,
            };
            let fodder = self.escape_fodder(p, card);
            (enough && cards.iter().all(|id| fodder.contains(id)))
                .then(|| PaidEscape { cost: cost.clone(), once: None, cards, permanent, own: true })
        });
        let lent = self.lent_escape(card, p);
        if own.is_none() && lent.is_none() && card.definition.has_escape().is_none() {
            return Err(GameError::SorcerySpeedOnly);
        }
        let lent = lent
            .filter(|(_, n, _)| picks.len() as u32 == *n && buried(picks))
            .map(|(cost, _, once)| PaidEscape { cost, once, cards: picks.to_vec(), permanent: None, own: false });
        own.into_iter().chain(lent).min_by_key(|e| e.cost.cmc()).ok_or(unpaid)
    }

    /// What to exile for the escape given to a card that has its own: lands, then the cheapest.
    pub(crate) fn lent_escape_cards(&self, p: usize, card: &CardInstance) -> Option<Vec<CardId>> {
        card.definition.has_escape()?;
        let (_, n, _) = self.lent_escape(card, p)?;
        let mut others: Vec<&CardInstance> = self.players[p].graveyard.iter().filter(|o| o.id != card.id).collect();
        others.sort_by_key(|o| (o.definition.has_escape().is_some(), !o.definition.is_land(), o.definition.cost.cmc(), o.id));
        (others.len() >= n as usize).then(|| others[..n as usize].iter().map(|o| o.id).collect())
    }

    /// Splits `exile_cards` into the graveyard picks and the permanent the
    /// escape cost exiles. A card without the cost passes through unchanged;
    /// with it, a battlefield id in the list is the pick (it must match and
    /// be yours), else the cheapest match — tapped first, then lowest mana
    /// value. No match makes the cast illegal (CR 601.2h).
    pub(crate) fn split_escape_permanent(
        &self,
        p: usize,
        card: &CardInstance,
        exile_cards: &[CardId],
    ) -> Result<(Vec<CardId>, Option<CardId>), GameError> {
        let Some(filter) = card.definition.escape_exile_permanent.as_ref() else {
            return Ok((exile_cards.to_vec(), None));
        };
        let matches = |c: &CardInstance| {
            c.controller == p && self.evaluate_requirement_static(filter, &Target::Permanent(c.id), p, Some(card.id))
        };
        let (on_board, graveyard): (Vec<CardId>, Vec<CardId>) =
            exile_cards.iter().partition(|id| self.battlefield_find(**id).is_some());
        let pick = match on_board.as_slice() {
            [] => self
                .battlefield
                .iter()
                .filter(|c| matches(c))
                .min_by_key(|c| (!c.tapped, c.definition.cost.cmc(), c.id))
                .map(|c| c.id),
            [id] => self.battlefield_find(*id).filter(|c| matches(c)).map(|c| c.id),
            _ => None,
        };
        let pick = pick.ok_or(GameError::SelectionRequirementViolated)?;
        Ok((graveyard, Some(pick)))
    }

    /// Pays the permanent half of the escape cost.
    pub(crate) fn exile_escape_permanent(&mut self, p: usize, id: CardId, events: &mut Vec<GameEvent>) {
        let ctx = EffectContext::for_spell(p, None, 0, 0);
        self.move_card_to(id, &ZoneDest::Exile, &ctx, events);
    }
}
