//! Two additional costs that read creatures and planeswalkers without
//! sacrificing them: Light Up the Night's "remove X loyalty counters from among
//! planeswalkers you control", Close Encounter's "choose a creature you control or
//! a warped creature card you own in exile".

use super::{GameEvent, GameState};
use crate::card::{CardId, CounterType, MayPlayDuration};

impl GameState {
    fn loyal_planeswalkers(&self, p: usize) -> Vec<(CardId, u32)> {
        self.battlefield
            .iter()
            .filter(|c| c.controller == p && self.computed_has_card_type(c, crate::card::CardType::Planeswalker))
            .map(|c| (c.id, c.counter_count(CounterType::Loyalty)))
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    pub(crate) fn loyalty_controlled(&self, p: usize) -> u32 {
        self.loyal_planeswalkers(p).iter().map(|(_, n)| n).sum()
    }

    /// The loyalty a seat nobody asks gives up: all but the last on each.
    pub(crate) fn spare_loyalty(&self, p: usize) -> u32 {
        self.loyal_planeswalkers(p).iter().map(|(_, n)| n - 1).sum()
    }

    /// Take `count` loyalty counters from among `p`'s planeswalkers, the last
    /// of each only once every other is spent, so the fewest die for it.
    pub(crate) fn remove_loyalty_among(&mut self, p: usize, count: u32, events: &mut Vec<GameEvent>) {
        let mut left = count;
        // A person says which planeswalker gives each.
        while left > 0 {
            let ids: Vec<CardId> = self.loyal_planeswalkers(p).into_iter().map(|(id, _)| id).collect();
            let value = crate::decision::PickValue::Cost;
            let said = self.person_picks(p, None, "Remove a loyalty counter from which planeswalker?", &ids, (1, 1), value);
            let Some(&id) = said.as_ref().and_then(|v| v.first()) else { break };
            if let Some(c) = self.battlefield_find_mut(id) {
                c.remove_counters(CounterType::Loyalty, 1);
            }
            events.push(GameEvent::CounterRemoved { card_id: id, counter_type: CounterType::Loyalty, count: 1 });
            left -= 1;
        }
        for keep in [1, 0] {
            for (id, n) in self.loyal_planeswalkers(p) {
                let take = n.saturating_sub(keep).min(left);
                if take == 0 {
                    continue;
                }
                if let Some(c) = self.battlefield_find_mut(id) {
                    c.remove_counters(CounterType::Loyalty, take);
                }
                events.push(GameEvent::CounterRemoved { card_id: id, counter_type: CounterType::Loyalty, count: take });
                left -= take;
            }
        }
    }

    /// The greatest power among creatures `p` controls and creature cards it owns
    /// that warp put into exile (CR 702.185): what a caster would choose.
    pub(crate) fn creature_or_warped_power(&self, p: usize) -> Option<(u32, Option<CardId>)> {
        let here = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && self.computed_is_creature(c))
            .map(|c| (self.effective_power_on(c).max(0) as u32, Some(c.id)));
        let warped = self
            .exile
            .iter()
            .filter(|c| c.owner == p && !c.face_down && self.computed_is_creature(c) && self.is_warped_card(c))
            .map(|c| (self.pt_here(c, true).max(0) as u32, None));
        here.chain(warped).max_by_key(|(n, _)| *n)
    }

    /// The power a creature tapped (or chosen) for a cost counts for: now, or
    /// as it last was on the battlefield (CR 608.2h). `station`: with what
    /// changes the counters a Station ability puts (CR 702.184a).
    pub(crate) fn power_for_tap_cost(&self, id: CardId, station: bool) -> Option<i32> {
        let Some(c) = self.battlefield_find(id) else {
            return self.leaves_bf_lki.get(&id).map(|c| c.power());
        };
        Some(if station && self.stations_with_toughness(id) {
            self.effective_toughness_on(c)
        } else if station {
            self.effective_power_on(c).saturating_mul(self.crew_station_power_factor(id)) + self.station_power_bonus(id)
        } else {
            self.effective_power_on(c)
        })
    }

    /// CR 702.185c — a card its warp's delayed trigger exiled: it has warp and
    /// its owner may cast it for as long as it stays there.
    fn is_warped_card(&self, c: &crate::card::CardInstance) -> bool {
        c.definition.alternative_cost.as_ref().is_some_and(|a| a.warp)
            && c.may_play_until.as_ref().is_some_and(|m| m.duration == MayPlayDuration::WhileExiledFromALaterTurn && m.player == c.owner)
    }
}
