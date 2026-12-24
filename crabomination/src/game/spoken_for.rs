//! Pods: two triggers a seat puts on the stack together (two Hammerhead
//! Tyrants, a doubled Extus) took the same best target, and the second did
//! nothing. The headless pick only; duels keep theirs.

use super::GameState;
use super::types::{StackItem, Target};
use crate::card::CardId;
use crate::effect::Effect;
use smallvec::SmallVec;

impl GameState {
    /// The targets `seat`'s own spells and abilities on the stack take away: a
    /// permanent off the battlefield, a card out of its graveyard.
    fn spoken_for(&self, seat: usize) -> SmallVec<[CardId; 4]> {
        let mut out = SmallVec::new();
        for item in self.stack.iter() {
            let (who, eff, target): (usize, &Effect, _) = match item {
                StackItem::Trigger { controller, effect, target, .. } => (*controller, effect, target),
                StackItem::Spell { caster, card, target, .. } => (*caster, &card.definition.effect, target),
            };
            let Some(Target::Permanent(id)) = target else { continue };
            let taken = who == seat
                && match self.battlefield_find(*id) {
                    Some(c) => self.effect_removes_permanent(seat, eff, c),
                    None => self.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == *id)),
                };
            if taken {
                out.push(*id);
            }
        }
        out
    }

    /// The next pick after `t` for a trigger of `source`, when `t` is spoken
    /// for and the next is on the same side of the table and isn't.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn unspoken_target(
        &self,
        eff: &Effect,
        seat: usize,
        avoid: &[CardId],
        x: u32,
        converge: u32,
        source: CardId,
        t: &Target,
    ) -> Option<Target> {
        let Target::Permanent(id) = t else { return None };
        if self.stack.is_empty() || avoid.is_empty() || (self.players.len() <= 2 && !self.commander_game()) {
            return None;
        }
        let spoken = self.spoken_for(seat);
        if !spoken.contains(id) {
            return None;
        }
        let set: SmallVec<[CardId; 8]> = avoid.iter().chain(&spoken).copied().collect();
        let side = |t: &Target| self.target_controller_key(t).map(|k| self.same_team(k, seat));
        self.auto_target_for_effect_avoiding_set_xc(eff, seat, &set, x, converge).filter(|n| {
            matches!(n, Target::Permanent(i) if !spoken.contains(i))
                && side(n) == side(t)
                && !self.ability_target_has_protection(n, source)
        })
    }
}
