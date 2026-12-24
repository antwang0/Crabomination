//! `Effect::PreventAllButOneFromChosenSource` — "the next time a [filter]
//! source of your choice would deal combat damage to you this turn, prevent
//! all but 1 of that damage" (Forcefield, CR 615.7).

use crate::card::SelectionRequirement;
use crate::game::effects::EffectContext;
use crate::game::types::{PreventionShield, PreventionTarget};
use crate::game::{GameError, GameState};

impl GameState {
    pub(super) fn prevent_all_but_one_from_chosen_source(
        &mut self,
        filter: &SelectionRequirement,
        ctx: &EffectContext,
        effect: &crate::effect::Effect,
    ) -> Result<(), GameError> {
        let Some(chosen) = self.choose_damage_prevention_source(filter, ctx, effect) else { return Ok(()) };
        self.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Player(ctx.controller),
            source: Some(chosen),
            one_event: true,
            all_but: 1,
            combat_only: true,
            ..Default::default()
        });
        Ok(())
    }
}
