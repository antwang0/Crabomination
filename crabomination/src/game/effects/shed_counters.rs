//! Dr. McCoy, Surly Surgeon — CR 614.8: a destruction replacement that is
//! not regeneration. "If another creature you control with a +1/+1 counter
//! on it would be destroyed, instead remove all +1/+1 counters from it and
//! all damage already dealt to it is healed." The creature stays untapped
//! and in combat. And the pass that lets a group die as one event.

use crate::card::{CardId, CounterType};
use crate::effect::StaticEffect;
use crate::game::effects::EffectContext;
use crate::game::types::PendingTriggerPush;
use crate::game::{GameEvent, GameState, KeywordSlice, TriggerPush};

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
        events: &mut Vec<GameEvent>,
    ) {
        if victims.len() < 2 {
            return;
        }
        victims.retain(|v| {
            id(v).is_none_or(|cid| {
                let indestructible = self
                    .computed_permanent(cid)
                    .is_some_and(|cp| cp.keywords().has_kw(&crate::card::Keyword::Indestructible));
                !indestructible && !self.shed_counters_instead_of_destroyed(cid, events)
            })
        });
        if victims.len() > 1 {
            self.scratch.doomed = victims.iter().filter_map(id).collect();
        }
        self.death_governors_last(victims, id);
    }

    /// Destroy `victims` as one event ([`Self::ready_simultaneous_destroy`]).
    pub(crate) fn destroy_together(&mut self, mut victims: Vec<CardId>, no_regen: bool, events: &mut Vec<GameEvent>) {
        self.ready_simultaneous_destroy(&mut victims, |&c| Some(c), events);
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
        // A cost is its payer's own doing, whatever is resolving (Tajuru Preserver ruling).
        let causer = self.resolution_causer.take();
        for id in ids {
            self.sacrifice_one(id, seat, events);
        }
        self.resolution_causer = causer;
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
        // A duel's bots keep the targets their nets were trained on.
        if self.commander_game() {
            self.scratch.death_group_open = true;
            self.open_leave_group(&dying.iter().filter_map(&id).collect::<Vec<_>>());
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
        clear_scratch!(self.co_dying_replacers);
        clear_scratch!(self.doomed);
        self.close_leave_group();
        if self.scratch.death_group_open {
            self.scratch.death_group_open = false;
            for (src, n) in take_scratch!(self.held_death_growth) {
                if self.battlefield_find(src).is_some() {
                    self.place_counters(src, CounterType::PlusOnePlusOne, n);
                }
            }
            for push in take_scratch!(self.held_death_triggers) {
                self.push_self_death_trigger(push);
            }
        }
    }

    /// CR 603.10a / 608.2h — `ids` leave the battlefield as one event: each is
    /// known afterwards as it was before any of them left, a lord or an anthem
    /// among them still counted. A Commander game's; the caller owes
    /// [`Self::close_leave_group`].
    pub(crate) fn open_leave_group(&mut self, ids: &[CardId]) {
        if ids.len() < 2 || !self.commander_game() || !self.scratch.group_lki.is_empty() {
            return;
        }
        let snaps: Vec<_> = self.with_frozen_layers(|g| {
            ids.iter().filter_map(|&id| g.battlefield_find(id)).map(|c| g.lki_clone(c)).collect()
        });
        if snaps.len() > 1 {
            self.scratch.group_lki = snaps;
        }
    }

    pub(crate) fn close_leave_group(&mut self) {
        clear_scratch!(self.group_lki);
    }

    /// CR 603.3d / 603.10a — put a dying permanent's own dies trigger on the
    /// stack, its targets chosen once everything that died with it has left: a
    /// creature moved first in a Wrath aimed at one about to follow it, and
    /// couldn't return one that hadn't yet.
    pub(crate) fn push_self_death_trigger(&mut self, push: PendingTriggerPush) {
        if self.scratch.death_group_open {
            self.scratch.held_death_triggers.push(push);
            return;
        }
        let PendingTriggerPush { source, controller, effect, subject, event_amount, .. } = push;
        self.trigger_event_amount_scratch = event_amount;
        // CR 603.3d — a prompting seat names its own targets: outside a
        // resolution the trigger goes through the queue that asks (Vindictive
        // Lich's per-mode opponents after lethal damage).
        if self.trigger_asks_targets(controller, &effect) {
            self.queue_trigger_asking(PendingTriggerPush { source, controller, effect, subject, event_amount, ..push });
            return;
        }
        let (mode, auto_target) = self.trigger_mode_and_target(&effect, controller, Some(source));
        // CR 115.1c — slots past the first (Vindictive Lich), as
        // `push_pending_trigger` fills them.
        let additional = self.auto_extra_targets_for(&effect, source, controller, auto_target.clone());
        self.push_trigger_announced(
            TriggerPush::new(source, controller, effect)
                .target(auto_target)
                .additional_targets(additional)
                .mode(mode)
                .trigger_source(subject)
                .event_amount(event_amount)
                .build(),
        );
    }

    /// Apply the replacement to `cid` if a source of its controller's offers
    /// it; true when the destruction was replaced.
    pub(crate) fn shed_counters_instead_of_destroyed(&mut self, cid: CardId, events: &mut Vec<GameEvent>) -> bool {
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
            let count = c.counter_count(CounterType::PlusOnePlusOne);
            c.counters.remove(&CounterType::PlusOnePlusOne);
            c.damage = 0;
            events.push(GameEvent::CounterRemoved { card_id: cid, counter_type: CounterType::PlusOnePlusOne, count });
        }
        true
    }
}
