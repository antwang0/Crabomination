//! CR 701.12c / 701.12g — exchanging a life total with another player's, or
//! with the source's power or toughness.

use super::{EffectContext, EntityRef};
use crate::card::CardId;
use crate::effect::Selector;
use crate::game::layers::{AffectedPermanents, ContinuousEffect, EffectDuration, Layer, Modification, PtSublayer};
use crate::game::types::GameEvent;
use crate::game::GameState;

impl GameState {
    /// CR 119.7-8 — whether `seat`'s life total can become `total`: not a
    /// higher one while they can't gain life, nor a lower while they can't lose it.
    fn life_can_become(&self, seat: usize, total: i32) -> bool {
        match total.cmp(&self.effective_life(seat)) {
            std::cmp::Ordering::Greater => !self.player_cannot_gain_life_now(seat),
            std::cmp::Ordering::Less => !self.player_cannot_lose_life_now(seat),
            std::cmp::Ordering::Equal => true,
        }
    }

    /// `Effect::ExchangeLifeTotals`: both previous totals are read first. If
    /// either side can't happen, nothing does; teammates share one total (CR
    /// 810.9e).
    pub(super) fn exchange_life_totals(
        &mut self,
        a: &Selector,
        b: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let seat = |s: &Selector| {
            self.resolve_selector(s, ctx).into_iter().find_map(|e| match e {
                EntityRef::Player(p) => Some(p),
                _ => None,
            })
        };
        let (Some(pa), Some(pb)) = (seat(a), seat(b)) else { return };
        let (la, lb) = (self.effective_life(pa), self.effective_life(pb));
        if self.same_team(pa, pb) || !self.life_can_become(pa, lb) || !self.life_can_become(pb, la) {
            return;
        }
        self.adjust_life_emit(pa, lb - la, events);
        self.adjust_life_emit(pb, la - lb, events);
        self.check_state_based_actions_mid_resolution(events);
    }

    /// Tree of Redemption, Evra, Tree of Perdition: `seat`'s life total and
    /// the source's toughness (or power) trade places. The new base value is a
    /// layer-7b set of that half alone (CR 613.4b).
    pub(super) fn exchange_life_with_source(
        &mut self,
        seat: usize,
        with_power: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(src) = ctx.source else { return };
        let Some(stat) = self.computed_permanent(src).map(|c| if with_power { c.power } else { c.toughness }) else {
            return;
        };
        let old = self.effective_life(seat);
        if !self.life_can_become(seat, stat) {
            return;
        }
        self.adjust_life_emit(seat, stat - old, events);
        self.set_base_half(src, with_power, old);
        self.check_state_based_actions_mid_resolution(events);
    }

    fn set_base_half(&mut self, id: CardId, power: bool, to: i32) {
        let timestamp = self.next_timestamp();
        self.add_continuous_effect(ContinuousEffect {
            timestamp,
            source: id,
            affected: AffectedPermanents::just(id),
            layer: Layer::L7PowerTough,
            sublayer: Some(PtSublayer::SetValue),
            duration: EffectDuration::Indefinite,
            modification: if power { Modification::SetPower(to) } else { Modification::SetToughness(to) },
        });
    }
}
