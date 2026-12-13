//! "Each opponent reveals their hand. You choose the name of a nonland card
//! revealed this way" (Alhammarret, High Arbiter; CR 201.3): the namespace is
//! the revealed cards, and an empty one names nothing (2015-06-22 ruling).

use crate::card::{CardId, SelectionRequirement};
use crate::decision::Decision;
use crate::effect::Selector;
use crate::game::effects::{EffectContext, EntityRef};
use crate::game::types::{GameEvent, PendingEffectState};
use crate::game::{GameError, GameState};

impl GameState {
    /// `Effect::NameCardAmongOpponentsHands`: stamps the name on `what`'s
    /// `named_card`. Suggestions rank by copies, then mana value.
    pub(crate) fn name_card_among_opponents_hands(
        &mut self,
        what: &Selector,
        restrict_to: &SelectionRequirement,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let target_id: Option<CardId> = self
            .resolve_selector(what, ctx)
            .into_iter()
            .find_map(|e| match e {
                EntityRef::Permanent(c) | EntityRef::Card(c) => Some(c),
                _ => None,
            })
            .or(ctx.source);
        let Some(target_id) = target_id else { return Ok(()) };
        let mut seen: Vec<(String, u32, u32)> = Vec::new();
        for opp in self.opponents_of(ctx.controller) {
            self.note_hand_seen(ctx.controller, opp);
            for c in self.players[opp].hand.iter() {
                if !self.definition_matches_requirement(c.definition.arc(), restrict_to, ctx.controller) {
                    continue;
                }
                match seen.iter_mut().find(|(n, ..)| n == c.definition.name) {
                    Some((_, k, _)) => *k += 1,
                    None => seen.push((c.definition.name.to_string(), 1, c.definition.cost.cmc())),
                }
            }
        }
        if seen.is_empty() {
            return Ok(());
        }
        seen.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        let among: Vec<String> = seen.into_iter().map(|(n, ..)| n).collect();
        let decision = Decision::NameCard {
            source: target_id,
            source_name: self.find_card_anywhere(target_id).map(|c| c.definition.name.to_string()).unwrap_or_default(),
            suggestions: among.clone(),
            restriction: restrict_to.target_noun(),
        };
        let pending = PendingEffectState::NameCardPending { target_id, restrict_to: None, among };
        if self.seat_prompts(ctx.controller) {
            self.suspend_signal = Some(Box::new((decision, pending, crate::effect::Effect::Noop)));
            return Ok(());
        }
        let answer = self.decider.decide(&decision);
        let mut applied = self.apply_pending_effect_answer(pending, &answer)?;
        events.append(&mut applied);
        Ok(())
    }
}
