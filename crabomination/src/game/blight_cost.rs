//! CR 701.68 — "Blight N" as an activation cost (Dawnhand Dissident's "{T},
//! Blight 1: Surveil 1."): put N -1/-1 counters on a creature you control.
//! Unpayable with no creature. A prompting seat with a real choice is asked
//! (CR 701.68a, `AbilityCostChoice::Blight`); otherwise the pick is
//! automatic, like Ward—Blight's: a survivor first, the weakest of those.

use super::GameState;
use super::types::GameEvent;
use crate::card::{CardId, CounterType};

impl GameState {
    /// The creatures `p` could blight: ones that can have a counter put on them
    /// (CR 118.3, Solemnity).
    pub(crate) fn blight_candidates(&self, p: usize) -> Vec<CardId> {
        self.battlefield
            .iter()
            .filter(|c| c.controller == p && self.computed_is_creature(c) && !self.counters_locked_on(c.id))
            .map(|c| c.id)
            .collect()
    }

    /// The greatest toughness among creatures `p` controls; 0 with none.
    pub(crate) fn greatest_toughness_of(&self, p: usize) -> u32 {
        self.blight_candidates(p)
            .into_iter()
            .filter_map(|id| self.computed_permanent(id))
            .map(|cp| cp.toughness.max(0) as u32)
            .max()
            .unwrap_or(0)
    }

    /// Put `n` -1/-1 counters on `chosen`, or on the auto-picked creature `p`
    /// controls. A cost that puts counters is still a placement (CR 614.16).
    pub(crate) fn pay_blight(
        &mut self,
        p: usize,
        n: u32,
        chosen: Option<CardId>,
        events: &mut Vec<GameEvent>,
    ) -> Option<CardId> {
        let pick = match chosen {
            Some(id) => id,
            None => self
                .battlefield
                .iter()
                .filter(|c| c.controller == p && self.computed_is_creature(c))
                .filter_map(|c| self.computed_permanent(c.id).map(|cp| (c.id, cp.power, cp.toughness)))
                .min_by_key(|&(_, power, toughness)| (toughness <= n as i32, power))
                .map(|(id, _, _)| id)?,
        };
        let _cost = super::CounterCostGuard::paid_by(p);
        let put = self.scaled_counter_count_on(pick, CounterType::MinusOneMinusOne, n);
        if put > 0
            && let Some(c) = self.battlefield_find_mut(pick)
        {
            c.add_counters(CounterType::MinusOneMinusOne, put);
            events.push(GameEvent::CounterAdded {
                card_id: pick,
                counter_type: CounterType::MinusOneMinusOne,
                count: put,
                placer: self.resolution_causer,
            });
        }
        Some(pick)
    }
}

impl GameState {
    /// CR 602.5 — suspend an activation for a prompting `p`'s battlefield
    /// pick among `legal` for one of its costs; `kind` names the cost. Nothing
    /// is paid yet, so the answer replays the activation from the top.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pose_ability_cost_pick(
        &mut self,
        p: usize,
        card_id: CardId,
        ability_index: usize,
        target: Option<crate::game::types::Target>,
        additional_targets: &[crate::game::types::Target],
        x_value: Option<u32>,
        mode: Option<usize>,
        legal: Vec<CardId>,
        description: String,
        kind: crate::game::types::AbilityCostChoice,
    ) {
        let source_name = self.find_card_anywhere(card_id).map(|c| c.definition.name.to_string()).unwrap_or_default();
        self.pending_decision = Some(Box::new(crate::game::types::PendingDecision {
            decision: crate::decision::Decision::ChooseTarget {
                optional: false,
                source: card_id,
                legal: legal.into_iter().map(crate::game::types::Target::Permanent).collect(),
                source_name,
                description,
                extra_cast_slot: false,
            },
            resume: crate::game::types::ResumeContext::ActivateAbilityChoice {
                activator: p,
                card_id,
                ability_index,
                target,
                additional_targets: additional_targets.to_vec(),
                x_value,
                mode,
                kind,
            },
        }));
    }
}
