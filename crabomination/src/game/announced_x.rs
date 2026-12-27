//! CR 107.3a / 601.2b — the X a hand-paying seat has already named by its
//! target: "target creature with mana value X" (Plaguebearer, Repeal) is
//! announced target first, so asking for X as well offers answers that all
//! fail but one.

use super::types::{GameAction, GameError, PendingDecision, ResumeContext};
use super::{GameState, Target};
use crate::card::{CardId, SelectionRequirement};
use crate::decision::Decision;
use crate::effect::Effect;

impl GameState {
    /// The one X at which `target` meets `filter`, when it is an exact read of
    /// the target's mana value, power, or power plus toughness.
    pub(crate) fn x_named_by_target(
        &self,
        filter: Option<&SelectionRequirement>,
        target: Option<&Target>,
        seat: usize,
        source: CardId,
    ) -> Option<u32> {
        let filter = filter.filter(|f| f.names_x_or_converge())?;
        let Some(tgt @ Target::Permanent(id)) = target else { return None };
        let fits = |x: u32| self.evaluate_requirement_static(&filter.resolve_x(x), tgt, seat, Some(source));
        let (power, toughness) = self.computed_permanent(*id).map_or((0, 0), |c| (c.power, c.toughness));
        [
            self.find_card_anywhere(*id)?.definition.cost.cmc(),
            power.max(0) as u32,
            power.saturating_add(toughness).max(0) as u32,
        ]
        .into_iter()
        .find(|&x| fits(x) && !fits(x + 1) && (x == 0 || !fits(x - 1)))
    }

    /// "Target card with mana value X" in a graveyard or exile (Lazav, Geth): the card is asked for, among those an X of at
    /// most `max` names, and says X. Asked for X first, a person was refused for every X no card there had.
    pub(crate) fn pose_card_that_names_x(
        &mut self,
        action: &GameAction,
        effect: &Effect,
        mode: Option<usize>,
        max: u32,
    ) -> Result<bool, GameError> {
        let p = self.priority.player_with_priority;
        let Some(source) = action.announced_card().filter(|_| action.targets().0.is_none()) else { return Ok(false) };
        let Some(filter) = effect.target_filter_for_slot_in_mode(0, mode).filter(|f| f.mentions_offboard_zone() && f.names_x_or_converge()) else {
            return Ok(false);
        };
        let named: Vec<(CardId, String, u32)> = self
            .players
            .iter()
            .flat_map(|pl| pl.graveyard.iter())
            .chain(self.exile.iter())
            .filter(|c| c.id != source)
            .filter_map(|c| {
                let x = self.x_named_by_target(Some(filter), Some(&Target::Permanent(c.id)), p, source)?;
                Some((c.id, c.definition.name.to_string(), x))
            })
            .collect();
        // Cards match, but at no one X ("mana value X or less"): X is announced as ever.
        if named.is_empty() {
            return Ok(false);
        }
        let candidates: Vec<(CardId, String)> = named.into_iter().filter(|c| c.2 <= max).map(|(id, name, _)| (id, name)).collect();
        if candidates.is_empty() {
            return Err(GameError::SelectionRequirementViolated);
        }
        let name = self.find_card_anywhere(source).map_or("", |c| c.definition.name);
        self.pending_decision = Some(Box::new(PendingDecision {
            decision: Decision::ChooseCards {
                source,
                prompt: format!("{name}{}", crate::decision::OFFBOARD_TARGET_PROMPT_SUFFIX),
                candidates,
                min: u32::from(!effect.target_slot_optional(0, mode)),
                max: 1,
                eligible: None,
                value: self.offboard_pick_value(effect, mode),
            },
            resume: ResumeContext::CastSlot0TargetPick { caster: p, action: Box::new(action.clone()) },
        }));
        Ok(true)
    }
}
