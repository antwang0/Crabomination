//! Dr. McCoy, Surly Surgeon — CR 614.8: a destruction replacement that is
//! not regeneration. "If another creature you control with a +1/+1 counter
//! on it would be destroyed, instead remove all +1/+1 counters from it and
//! all damage already dealt to it is healed." The creature stays untapped
//! and in combat. And the pass that lets a group die as one event.

use crate::card::{CardId, CounterType};
use crate::effect::StaticEffect;
use crate::game::effects::EffectContext;
use crate::game::{GameEvent, GameState, KeywordSlice};

impl GameState {
    /// CR 700.4 / 614 — ready `victims` to be destroyed as one event: what is
    /// indestructible as it happens survives even if the source of that dies
    /// with it (Timber Protector under a Wrath), McCoy's replacement is read
    /// while he is here, and a permanent that replaces deaths leaves last
    /// ([`Self::death_governors_last`]).
    pub(crate) fn ready_simultaneous_destroy<T>(
        &mut self,
        victims: &mut Vec<T>,
        id: impl Fn(&T) -> Option<CardId> + Copy,
    ) {
        if victims.len() < 2 {
            return;
        }
        victims.retain(|v| {
            id(v).is_none_or(|cid| {
                let indestructible = self
                    .computed_permanent(cid)
                    .is_some_and(|cp| cp.keywords().has_kw(&crate::card::Keyword::Indestructible));
                !indestructible && !self.shed_counters_instead_of_destroyed(cid)
            })
        });
        self.death_governors_last(victims, id);
    }

    /// Destroy `victims` as one event ([`Self::ready_simultaneous_destroy`]).
    pub(crate) fn destroy_together(&mut self, mut victims: Vec<CardId>, no_regen: bool, events: &mut Vec<GameEvent>) {
        self.ready_simultaneous_destroy(&mut victims, |&c| Some(c));
        for id in victims {
            self.destroy_permanent(id, no_regen, events);
        }
        self.close_death_group();
    }

    /// Each `(permanent, seat)` is sacrificed as one event
    /// ([`Self::death_governors_last`]).
    pub(crate) fn sacrifice_together(
        &mut self,
        mut doomed: Vec<(CardId, usize)>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        self.death_governors_last(&mut doomed, |&(id, _)| Some(id));
        for (id, seat) in doomed {
            self.sacrifice_by(ctx, id, seat, events);
        }
        self.close_death_group();
    }

    /// [`Self::sacrifice_together`] for permanents `seat` sacrifices as a cost
    /// or outside a resolution.
    pub(crate) fn sacrifice_group(&mut self, mut ids: Vec<CardId>, seat: usize, events: &mut Vec<GameEvent>) {
        self.death_governors_last(&mut ids, |&id| Some(id));
        for id in ids {
            self.sacrifice_one(id, seat, events);
        }
        self.close_death_group();
    }

    /// The engine moves the dead of one event one by one, so what governs the
    /// others' deaths goes last (CR 603.10a): a permanent that replaces deaths
    /// ("If Kalitas dies at the same time as creatures your opponents control,
    /// those creature cards will be exiled", ruling 2016-01-22), doubles or
    /// hushes a dying creature's own trigger (Teysa Karlov, Hushbringer), grants
    /// it one (Mikaeus' undying), or is attached to it (Skullclamp). Two that
    /// replace deaths replace each other's, so those are also remembered until
    /// [`Self::close_death_group`], which every caller owes after its loop.
    pub(crate) fn death_governors_last<T>(&mut self, dying: &mut [T], id: impl Fn(&T) -> Option<CardId>) {
        use crate::card::{Keyword, dispatch_bits as db};
        if dying.len() < 2 {
            return;
        }
        let returns = |kw: &Keyword| matches!(kw, Keyword::Undying | Keyword::Persist);
        let governs = |c: &crate::card::CardInstance| {
            c.attached_to.is_some()
                || crate::game::actions::card_redirects_deaths(c)
                || c.dispatch_scan_bits() & (db::DIES_SUPPRESS | db::GRANT_TRIGGER) != 0
                || self.live_statics(c).iter().any(|sa| {
                    matches!(sa.effect, StaticEffect::DoubleControllerDeathTriggers)
                        || crate::effect::static_effect_grants_keyword(&sa.effect, &returns)
                })
        };
        dying.sort_by_key(|d| id(d).and_then(|cid| self.battlefield_find(cid)).is_some_and(governs));
        if self.board_redirects_deaths() {
            let replacers: Vec<_> = dying
                .iter()
                .filter_map(|d| self.battlefield_find(id(d)?))
                .filter(|c| crate::game::actions::card_redirects_deaths(c) && self.statics_live(c))
                .cloned()
                .collect();
            if replacers.len() > 1 {
                self.scratch.co_dying_replacers = replacers;
            }
        }
    }

    /// The group [`Self::death_governors_last`] ordered has left.
    pub(crate) fn close_death_group(&mut self) {
        if !self.scratch.co_dying_replacers.is_empty() {
            self.scratch.co_dying_replacers.clear();
        }
    }

    /// Apply the replacement to `cid` if a source of its controller's offers
    /// it; true when the destruction was replaced.
    pub(crate) fn shed_counters_instead_of_destroyed(&mut self, cid: CardId) -> bool {
        let Some(c) = self.battlefield_find(cid) else { return false };
        if c.counter_count(CounterType::PlusOnePlusOne) == 0 || !self.computed_is_creature(c) {
            return false;
        }
        let ctrl = c.controller;
        let offered = self.battlefield.iter().any(|s| {
            s.id != cid
                && s.controller == ctrl
                && self.live_statics(s).iter().any(|sa| {
                    matches!(sa.effect, StaticEffect::OtherCounteredCreaturesShedCountersInsteadOfDestroyed)
                })
        });
        if !offered {
            return false;
        }
        if let Some(c) = self.battlefield_find_mut(cid) {
            c.counters.remove(&CounterType::PlusOnePlusOne);
            c.damage = 0;
        }
        true
    }
}
