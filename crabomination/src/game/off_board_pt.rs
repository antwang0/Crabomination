//! "Creature spells you control and creature cards you own in any zone other than
//! the battlefield or the stack get +N/+N" (The Muckslinger Gang).

use super::GameState;
use crate::card::CardInstance;
use crate::effect::StaticEffect;

impl GameState {
    /// What `OffBoardCreaturesGet` statics add to `card`'s power and toughness off
    /// the battlefield: a spell answers to its controller, any other card to its
    /// owner. The presence question rides the as-enters lane.
    pub(crate) fn off_board_pt_bonus(&self, card: &CardInstance) -> i32 {
        if !self.battlefield.has_etb_counter_static() || !card.definition.is_creature() {
            return 0;
        }
        let seat = self.stack_spell_caster(card.id).unwrap_or(card.owner);
        self.battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .flat_map(|c| self.live_statics(c))
            .map(|sa| match sa.effect {
                StaticEffect::OffBoardCreaturesGet { amount } => amount,
                _ => 0,
            })
            .sum()
    }
}
