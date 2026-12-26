//! CR 613.1b — "You control enchanted [permanent]" (Control Magic) is a static
//! ability, not a trigger: nothing goes on the stack, the effect follows the
//! Aura to a new host and to a new controller, and it ends with the
//! attachment. `StaticEffect::ControlEnchanted` sources are matched against
//! the control stack (`temporary_control`, CR 613.7) at each
//! state-based-action check; an Aura leaving unwinds in `on_left_battlefield`
//! as any sourced steal does. Losing abilities in layer 6 doesn't end it: the
//! effect already applied in layer 2 (CR 613.6).

use super::{GameState, TempControl};
use crate::card::CardId;
use crate::effect::StaticEffect;

impl GameState {
    /// Bring the control stack in line with the `ControlEnchanted` Auras.
    pub(crate) fn sync_enchanted_control(&mut self) {
        // (host, Aura, the Aura's controller), oldest attachment first.
        let mut want: Vec<(CardId, CardId, usize)> = self
            .battlefield
            .iter()
            .filter(|c| c.definition.static_abilities.iter().any(|sa| matches!(sa.effect, StaticEffect::ControlEnchanted)))
            .filter_map(|c| c.attached_to.map(|h| (h, c.id, c.controller)))
            .collect();
        want.sort_by_key(|&(_, aura, _)| self.battlefield_find(aura).map(|c| (c.battlefield_timestamp, aura)));
        if self.temporary_control.iter().any(|tc| tc.by_static) {
            // The seat an entry gives control to is the next entry's base, or
            // the card's controller for the top one.
            let list = &self.temporary_control;
            let ended: Vec<bool> = (0..list.len())
                .map(|i| {
                    let tc = &list[i];
                    // A phased-out host brings its Aura back with it (CR 702.26g).
                    if !tc.by_static || self.phased_out.iter().any(|c| c.id == tc.card) {
                        return false;
                    }
                    let given = list[i + 1..]
                        .iter()
                        .find(|o| o.card == tc.card)
                        .map(|o| o.original_controller)
                        .or_else(|| self.battlefield_find(tc.card).map(|c| c.controller));
                    !want.iter().any(|&(h, a, seat)| h == tc.card && Some(a) == tc.source && Some(seat) == given)
                })
                .collect();
            if ended.contains(&true) {
                let all = std::mem::take(&mut self.temporary_control);
                self.temporary_control = self.settle_temporary_control(all, &ended);
            }
        }
        for (host, aura, seat) in want {
            if self.temporary_control.iter().any(|tc| tc.by_static && tc.card == host && tc.source == Some(aura)) {
                continue;
            }
            let Some(before) = self.battlefield_find(host).map(|c| c.controller) else { continue };
            if before != seat && self.change_control(host, seat).is_none() {
                continue; // CR 800.4b
            }
            // Recorded even over your own permanent: a later steal ending
            // must fall back to this Aura.
            self.temporary_control.push(TempControl {
                original_controller: before,
                source: Some(aura),
                by_static: true,
                ..TempControl::permanent(host)
            });
        }
    }
}
