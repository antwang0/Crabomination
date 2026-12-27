//! Surprise, Nerd!: a boost until end of turn lands as its opposite.

use super::GameState;
use crate::card::{CardId, CardInstance};
use crate::effect::StaticEffect;

impl GameState {
    /// `+p/+t` until end of turn, as `id` gets it.
    pub(crate) fn boost_as_it_lands(&self, id: CardId, p: i32, t: i32) -> (i32, i32) {
        if p <= 0 && t <= 0 {
            return (p, t);
        }
        let nerds = |c: &CardInstance| {
            self.live_statics(c).iter().filter(|sa| matches!(sa.effect, StaticEffect::BoostsThisTurnInverted)).count()
        };
        let odd = self.battlefield.iter().map(nerds).sum::<usize>() % 2 == 1;
        if !odd || !self.battlefield_find(id).is_some_and(|c| self.computed_is_creature(c)) {
            return (p, t);
        }
        let flip = |n: i32| if n > 0 { -n } else { n };
        (flip(p), flip(t))
    }
}
