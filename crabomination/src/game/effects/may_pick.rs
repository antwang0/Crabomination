//! "You may put a [card] from among them onto the battlefield" — a looked-at
//! or revealed pile the resolving player picks up to one card from (Lonis,
//! Aethermage's Touch, Arthur's "look at the top N"). Each handler used to
//! take its own best card and never decline.

use crate::card::CardId;
use crate::decision::PickValue;
use crate::effect::Effect;
use crate::game::GameState;

impl GameState {
    /// Ask `seat` for up to one of `candidates`, `auto` being what a headless
    /// seat takes (the handler's old pick). `None` means the ask suspended and
    /// the arm returns; `Some(pick)` is the answer, `Some(None)` a decline.
    /// The answer log is cleared on an answer, so side effects follow it.
    pub(crate) fn may_pick_one(
        &mut self,
        seat: usize,
        prompt: &str,
        source: CardId,
        candidates: Vec<(CardId, String)>,
        auto: Option<CardId>,
        effect: &Effect,
    ) -> Option<Option<CardId>> {
        if candidates.is_empty() {
            self.clear_answer_log();
            return Some(None);
        }
        let mut cursor = 0;
        let picked = self.ask_seat_cards_logged(
            &mut cursor,
            seat,
            prompt.into(),
            source,
            candidates,
            0,
            1,
            PickValue::Gain,
            effect,
            auto.into_iter().collect(),
        )?;
        self.clear_answer_log();
        Some(picked.first().copied())
    }
}

/// "You **may** choose a nonland card from it" (`Effect::MayPickFromHand`).
impl GameState {
    /// The pick just parked for a person takes fewer cards, or none. Every
    /// caster-picks arm poses `Decision::Discard`, which names an exact count.
    pub(crate) fn let_a_person_decline_the_pick(&mut self) {
        let Some(parked) = self.suspend_signal.as_deref() else { return };
        let crate::decision::Decision::Discard { player, .. } = parked.0 else { return };
        if !self.poses_to_person(player) {
            return;
        }
        let Some(parked) = self.suspend_signal.as_deref_mut() else { return };
        if let crate::decision::Decision::Discard { count, hand, .. } = &mut parked.0 {
            parked.0 = crate::decision::Decision::ChooseCards {
                source: CardId(0),
                prompt: format!("Choose up to {count}, or none"),
                max: (*count).min(hand.len() as u32),
                candidates: std::mem::take(hand),
                min: 0,
                eligible: None,
                value: PickValue::Gain,
            };
        }
    }
}

/// A seat's answer names cards it was offered: the resumes take the ids as they come.
impl GameState {
    /// `Discard`: a card not offered, one named twice, or (from a person) too
    /// few is refused and the question stands; past the count owed, the first
    /// ones are taken (CR 514.1). `ChooseCards` drops
    /// what wasn't offered and what is past its maximum, as documented on it.
    pub(crate) fn checked_card_pick(
        &self,
        answer: crate::decision::DecisionAnswer,
    ) -> Result<crate::decision::DecisionAnswer, crate::game::GameError> {
        use crate::decision::{Decision, DecisionAnswer};
        let Some(pending) = &self.pending_decision else { return Ok(answer) };
        match (&pending.decision, answer) {
            (Decision::Discard { player, count, hand }, DecisionAnswer::Discard(mut ids)) => {
                let offered = |id: &CardId| hand.iter().any(|(h, _)| h == id);
                let twice = ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id));
                let owed = (*count as usize).min(hand.len());
                let short = ids.len() < owed && self.poses_to_person(*player);
                if twice || short || !ids.iter().all(offered) {
                    return Err(crate::game::GameError::DecisionAnswerMismatch);
                }
                ids.truncate(*count as usize);
                Ok(DecisionAnswer::Discard(ids))
            }
            (Decision::ChooseCards { candidates, max, eligible, .. }, DecisionAnswer::Cards(mut ids)) => {
                ids.retain(|id| match eligible {
                    Some(may) => may.contains(id),
                    None => candidates.iter().any(|(c, _)| c == id),
                });
                ids.truncate(*max as usize);
                Ok(DecisionAnswer::Cards(ids))
            }
            (_, answer) => Ok(answer),
        }
    }
}
