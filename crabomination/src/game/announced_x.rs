//! CR 107.3a / 601.2b — the X a hand-paying seat has already named by its
//! target: "target creature with mana value X" (Plaguebearer, Repeal) is
//! announced target first, so asking for X as well offers answers that all
//! fail but one.

use super::{GameState, Target};
use crate::card::{CardId, SelectionRequirement};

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
}
