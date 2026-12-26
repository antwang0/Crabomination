//! Kinds of counters (CR 122.1): the Bedecked Brokers effects that read or
//! copy each *kind* of counter — a keyword counter is a kind of its own
//! (CR 122.1b), so every walk here reads `keyword_counters` beside `counters`.

use super::{EffectContext, EntityRef};
use crate::card::{CardId, CounterType, Keyword, SelectionRequirement};
use crate::decision::PickValue;
use crate::effect::{Effect, PlayerRef, Selector, Value};
use crate::game::GameState;
use crate::game::types::{GameEvent, Target};

/// One kind of counter: a plain [`CounterType`] or a keyword counter.
#[derive(Clone, PartialEq)]
pub(crate) enum CounterKind {
    Plain(CounterType),
    Keyword(Keyword),
}

impl CounterKind {
    /// A counter nobody wants on their own creature (a -1/-1, a stun).
    fn is_harmful(&self) -> bool {
        matches!(self, CounterKind::Plain(k) if k.is_harmful())
    }

    /// The kind as a prompt names it ("+1/+1", "flying").
    fn label(&self) -> String {
        match self {
            CounterKind::Plain(CounterType::PlusOnePlusOne) => "+1/+1".into(),
            CounterKind::Plain(CounterType::MinusOneMinusOne) => "-1/-1".into(),
            CounterKind::Plain(k) => k.label().to_lowercase(),
            CounterKind::Keyword(k) => k.words(),
        }
    }

    /// The order a player choosing a kind for their own creature prefers:
    /// keyword counters, then shield, then +1/+1, then the rest.
    fn preference(&self) -> u8 {
        match self {
            CounterKind::Keyword(_) => 3,
            CounterKind::Plain(CounterType::Shield) => 2,
            CounterKind::Plain(CounterType::PlusOnePlusOne) => 1,
            CounterKind::Plain(_) => 0,
        }
    }
}

impl GameState {
    /// The kinds of counters on permanent `id`, plain ones first.
    fn counter_kinds_on(&self, id: CardId) -> Vec<CounterKind> {
        let Some(c) = self.battlefield_find(id) else { return Vec::new() };
        let mut kinds: Vec<CounterKind> =
            c.counters.iter().filter(|(k, n)| **n > 0 && !k.is_designation()).map(|(k, _)| CounterKind::Plain(*k)).collect();
        kinds.extend(c.keyword_counters.iter().filter(|(_, n)| **n > 0).map(|(k, _)| CounterKind::Keyword(k.clone())));
        kinds
    }

    /// The distinct kinds among `p`'s permanents matching `filter`, each
    /// paired with the first permanent carrying it.
    fn counter_kinds_among(&self, p: usize, filter: &SelectionRequirement) -> Vec<(CounterKind, CardId)> {
        let mut out: Vec<(CounterKind, CardId)> = Vec::new();
        for c in self.battlefield.iter().filter(|c| c.controller == p) {
            if !self.evaluate_requirement_on_card(filter, c, p) {
                continue;
            }
            for k in self.counter_kinds_on(c.id) {
                if !out.iter().any(|(o, _)| *o == k) {
                    out.push((k, c.id));
                }
            }
        }
        out
    }

    /// `Value::CounterKindsAmong`.
    pub(crate) fn count_counter_kinds_among(&self, who: &PlayerRef, filter: &SelectionRequirement, ctx: &EffectContext) -> i32 {
        self.resolve_player(who, ctx).map_or(0, |p| self.counter_kinds_among(p, filter).len() as i32)
    }

    /// Put one counter of `kind` on `id`, through the ordinary counter
    /// effects so doublers and "whenever a counter is put" watchers see it.
    fn put_counter_kind(&mut self, id: CardId, kind: &CounterKind, n: u32, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let mut c = ctx.clone();
        c.targets = vec![Target::Permanent(id)];
        let amount = Value::Const(n as i32);
        let effect = match kind {
            CounterKind::Plain(k) => Effect::AddCounter { what: Selector::Target(0), kind: *k, amount },
            CounterKind::Keyword(k) => Effect::AddKeywordCounter { what: Selector::Target(0), keyword: k.clone(), amount },
        };
        let _ = self.run_effect(&effect, &c, events);
    }

    pub(super) fn permanents_of(&self, sel: &Selector, ctx: &EffectContext) -> Vec<CardId> {
        self.resolve_selector(sel, ctx).into_iter().filter_map(|e| e.as_permanent_id()).collect()
    }

    /// `Effect::AddCounterOfEachKindAmong`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_counter_of_each_kind_among(
        &mut self,
        onto: &Selector,
        who: &PlayerRef,
        filter: &SelectionRequirement,
        or_plus_one: bool,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(p) = self.resolve_player(who, ctx) else { return };
        let recipients = self.permanents_of(onto, ctx);
        if recipients.is_empty() {
            return;
        }
        // "Each kind of counter on this" (Blue, Loyal Raptor) reads the source.
        let kinds: Vec<CounterKind> = match (filter, ctx.source) {
            (SelectionRequirement::IsSource, Some(src)) => self.counter_kinds_on(src),
            _ => self.counter_kinds_among(p, filter).into_iter().map(|(k, _)| k).collect(),
        };
        // "You may put your choice of a +1/+1 counter or a counter of that kind", "on either of those tokens": every
        // pick is made before the first counter lands. The first option is the headless pick.
        let plus = CounterKind::Plain(CounterType::PlusOnePlusOne);
        let (mut cursor, source) = (0, ctx.source.unwrap_or(CardId(0)));
        let mut puts: Vec<(CardId, CounterKind)> = Vec::new();
        for (i, kind) in kinds.into_iter().enumerate() {
            let mut options: Vec<(String, Option<(CardId, CounterKind)>)> = Vec::new();
            if or_plus_one {
                let it = recipients[0];
                options.push((format!("A {} counter", kind.label()), Some((it, kind.clone()))));
                if kind != plus {
                    let at = usize::from(kind.preference() >= 2);
                    options.insert(at, ("A +1/+1 counter".into(), Some((it, plus.clone()))));
                }
                options.push(("No counter".into(), None));
            } else {
                let turn = i % recipients.len();
                let order = recipients[turn..].iter().chain(&recipients[..turn]);
                options.extend(order.enumerate().map(|(k, &id)| {
                    let which = (turn + k) % recipients.len() + 1;
                    (format!("The {} counter on permanent {which}", kind.label()), Some((id, kind.clone())))
                }));
            }
            let labels = options.iter().map(|(l, _)| l.clone()).collect();
            let pick = if options.len() == 1 {
                0
            } else {
                let Some(n) = self.ask_seat_option(&mut cursor, p, "Which counter?".into(), source, labels, effect) else {
                    return;
                };
                n
            };
            puts.extend(options.swap_remove(pick).1);
        }
        self.clear_answer_log();
        for (id, kind) in puts {
            self.put_counter_kind(id, &kind, 1, ctx, events);
        }
    }

    /// `Effect::AddCounterOfEachKindOn` — a permanent gets one more of each
    /// kind it has; a player one more of each kind they have (CR 122.1).
    pub(super) fn add_counter_of_each_kind_on(&mut self, what: &Selector, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        for e in self.resolve_selector(what, ctx) {
            match e {
                EntityRef::Permanent(id) => {
                    for kind in self.counter_kinds_on(id) {
                        self.put_counter_kind(id, &kind, 1, ctx, events);
                    }
                }
                EntityRef::Player(p) => self.add_each_player_counter_held(p, self.resolution_causer, events),
                EntityRef::Card(_) => {}
            }
        }
    }

    /// The engine's aim for `Effect::AddCounterOfEachKindOn`: the permanent or
    /// player its side gains most by adding to — its own best-stocked one, a
    /// poisoned opponent. `None` when nothing has a counter worth it, and in a
    /// duel, whose picks the frozen nets were trained on.
    pub(crate) fn counter_kinds_pick(&self, eff: &Effect, controller: usize, avoid: &[CardId]) -> Option<Target> {
        let Effect::AddCounterOfEachKindOn { what: Selector::TargetFiltered { filter, .. } } = eff else { return None };
        if !self.commander_game() {
            return None;
        }
        let worth = |t: &Target| -> i32 {
            let (seat, gain) = match t {
                Target::Permanent(id) => {
                    let Some(c) = self.battlefield_find(*id).filter(|_| !avoid.contains(id)) else { return 0 };
                    let kinds = self.counter_kinds_on(*id);
                    (c.controller, kinds.iter().map(|k| if k.is_harmful() { -1 } else { 1 }).sum())
                }
                Target::Player(p) => {
                    let pl = &self.players[*p];
                    let good = [pl.energy > 0, pl.experience > 0, pl.tickets > 0].into_iter().filter(|b| *b).count() as i32;
                    (*p, good - 3 * i32::from(pl.poison_counters > 0) - i32::from(pl.rad_counters > 0))
                }
            };
            if self.same_team(seat, controller) { gain } else { -gain }
        };
        let legal = self.legal_targets_for_filter(filter, true, controller, avoid.first().copied());
        legal.into_iter().map(|t| (worth(&t), t)).filter(|(w, _)| *w > 0).max_by_key(|(w, _)| *w).map(|(_, t)| t)
    }

    /// `Effect::AddOrRemoveCounterOfEachKindOn` — per kind, one more on a
    /// permanent its controller's side wants it on, one fewer otherwise.
    pub(super) fn add_or_remove_counter_of_each_kind_on(
        &mut self,
        what: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        for id in self.permanents_of(what, ctx) {
            let Some(owner_side) = self.battlefield_find(id).map(|c| self.same_team(c.controller, ctx.controller))
            else {
                continue;
            };
            for kind in self.counter_kinds_on(id) {
                if owner_side != kind.is_harmful() {
                    self.put_counter_kind(id, &kind, 1, ctx, events);
                    continue;
                }
                let mut c = ctx.clone();
                c.targets = vec![Target::Permanent(id)];
                let effect = match kind {
                    CounterKind::Plain(k) => Effect::RemoveCounter { what: Selector::Target(0), kind: k, amount: Value::ONE },
                    CounterKind::Keyword(k) => {
                        Effect::RemoveKeywordCounter { what: Selector::Target(0), keyword: k, amount: Value::ONE }
                    }
                };
                let _ = self.run_effect(&effect, &c, events);
            }
        }
    }

    /// `Effect::AddMissingCounterKindFromYours`.
    pub(super) fn add_missing_counter_kind_from_yours(&mut self, what: &Selector, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let Some(id) = self.permanents_of(what, ctx).into_iter().next() else { return };
        let present = self.counter_kinds_on(id);
        let pick = self
            .counter_kinds_among(ctx.controller, &SelectionRequirement::Any)
            .into_iter()
            .map(|(k, _)| k)
            .filter(|k| !k.is_harmful() && !present.contains(k))
            .max_by_key(CounterKind::preference);
        let all = self.counter_kinds_among(ctx.controller, &SelectionRequirement::Any);
        let asked = self.person_picks_option(ctx.controller, ctx.source, "Choose a counter", all.len(), || {
            all.iter().map(|(k, _)| k.label()).collect()
        });
        let pick = match asked {
            Some(i) => Some(all[i].0.clone()).filter(|k| !present.contains(k)),
            None => pick,
        };
        if let Some(kind) = pick {
            self.put_counter_kind(id, &kind, 1, ctx, events);
        }
    }

    /// `Effect::SpreadCounterKindToOthers`.
    pub(super) fn spread_counter_kind_to_others(&mut self, shield_first: bool, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let p = ctx.controller;
        let creature = SelectionRequirement::Creature;
        let mine: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && self.evaluate_requirement_on_card(&creature, c, p))
            .map(|c| c.id)
            .collect();
        if shield_first {
            let best = mine.iter().copied().max_by_key(|id| self.computed_permanent(*id).map_or(0, |cp| cp.power));
            let asked =
                self.person_picks(p, ctx.source, "Put a shield counter on which creature?", &mine, (1, 1), PickValue::Gain);
            let best = asked.map_or(best, |v| v.first().copied());
            if let Some(best) = best {
                self.put_counter_kind(best, &CounterKind::Plain(CounterType::Shield), 1, ctx, events);
            }
        }
        let pick = self
            .counter_kinds_among(p, &creature)
            .into_iter()
            .filter(|(k, _)| !k.is_harmful())
            .max_by_key(|(k, _)| k.preference());
        // "Each other": a person's kind is one on a creature they name with it.
        let on: Vec<(CounterKind, CardId)> =
            mine.iter().flat_map(|&id| self.counter_kinds_on(id).into_iter().map(move |k| (k, id))).collect();
        let name = |id: CardId| self.battlefield_find(id).map_or("", |c| c.definition.name);
        let texts: Vec<String> = on.iter().map(|(k, id)| format!("{} on {}", k.label(), name(*id))).collect();
        let asked = self.person_picks_option(p, ctx.source, "Choose a kind of counter", on.len(), || texts);
        let Some((kind, holder)) = asked.map(|i| on[i].clone()).or(pick) else { return };
        for id in mine.into_iter().filter(|id| *id != holder) {
            if self.battlefield_find(id).is_some() {
                self.put_counter_kind(id, &kind, 1, ctx, events);
            }
        }
    }

    /// `Effect::CopyCountersOnto`.
    pub(super) fn copy_counters_onto(&mut self, from: &Selector, to: &Selector, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        // CR 603.10a — a dies trigger reads the source's last-known counters
        // ("put its counters on target creature" — Star Pupil).
        let Some(src) = self.resolve_selector(from, ctx).into_iter().find_map(|e| e.as_card_id()) else { return };
        let Some(c) = self
            .battlefield_find(src)
            .or_else(|| self.died_card_snapshots.get(&src))
            .or_else(|| self.leaves_bf_lki.get(&src))
        else {
            return;
        };
        let mut counts: Vec<(CounterKind, u32)> =
            c.counters.iter().filter(|(k, n)| **n > 0 && !k.is_designation()).map(|(k, n)| (CounterKind::Plain(*k), *n)).collect();
        counts.extend(c.keyword_counters.iter().filter(|(_, n)| **n > 0).map(|(k, n)| (CounterKind::Keyword(k.clone()), *n)));
        for dst in self.permanents_of(to, ctx) {
            for (kind, n) in &counts {
                self.put_counter_kind(dst, kind, *n, ctx, events);
            }
        }
    }

    /// `Effect::ExileSameNameInvestigate`.
    pub(super) fn exile_same_name_investigate(&mut self, what: &Selector, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let Some(target) = self.permanents_of(what, ctx).into_iter().next() else { return };
        let Some(t) = self.battlefield_find(target) else { return };
        let (owner_seat, name, face_down) = (t.controller, t.definition.name, t.face_down);
        let creature = SelectionRequirement::Creature;
        let mut victims = vec![target];
        if !face_down {
            victims.extend(
                self.battlefield
                    .iter()
                    .filter(|c| {
                        c.id != target
                            && c.controller == owner_seat
                            && !c.face_down
                            && c.definition.name == name
                            && self.evaluate_requirement_on_card(&creature, c, owner_seat)
                    })
                    .map(|c| c.id),
            );
        }
        let mut nontoken = 0;
        for id in victims {
            let is_token = self.battlefield_find(id).is_some_and(|c| c.is_token);
            let mut c = ctx.clone();
            c.targets = vec![Target::Permanent(id)];
            let _ = self.run_effect(&Effect::Exile { what: Selector::Target(0) }, &c, events);
            if !is_token && self.battlefield_find(id).is_none() {
                nontoken += 1;
            }
        }
        if nontoken > 0 {
            let _ = self.run_effect(
                &crabomination_base::effect::shortcut::investigate_by(
                    PlayerRef::Seat(owner_seat),
                    Value::Const(nontoken),
                ),
                ctx,
                events,
            );
        }
    }

    /// `Effect::MoveAnyNumberOfCounters` (CR 122.5): for each source and each
    /// kind of counter on it, the controller says how many move onto `to` —
    /// all asks first (the replay-log contract), then the moves. A headless
    /// seat moves everything but a counter nobody wants on their own side.
    /// `only` keeps the asks to one plain counter kind.
    pub(super) fn move_any_number_of_counters(
        &mut self,
        from: &Selector,
        to: &Selector,
        only: Option<crate::card::CounterType>,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(dst) = self.permanents_of(to, ctx).into_iter().next() else { return };
        let sources: Vec<CardId> = self.permanents_of(from, ctx).into_iter().filter(|id| *id != dst).collect();
        let source_card = ctx.source.unwrap_or(dst);
        let mut cursor = 0;
        let mut moves: Vec<(CardId, CounterKind, u32)> = Vec::new();
        for src in sources {
            for kind in self.counter_kinds_on(src) {
                if only.is_some_and(|k| !matches!(kind, CounterKind::Plain(p) if p == k)) {
                    continue;
                }
                let Some(c) = self.battlefield_find(src) else { continue };
                let have = match &kind {
                    CounterKind::Plain(k) => c.counter_count(*k),
                    CounterKind::Keyword(k) => c.keyword_counters.get(k).copied().unwrap_or(0),
                };
                let prompt = format!("Move how many {} counters from {}?", kind.label(), c.definition.name);
                let ask = if kind.is_harmful() {
                    crate::decision::AmountKind::Cost { free: 0 }
                } else {
                    crate::decision::AmountKind::Upside
                };
                let Some(n) =
                    self.ask_seat_amount(&mut cursor, ctx.controller, prompt, source_card, have, ask, effect)
                else {
                    return;
                };
                if n > 0 {
                    moves.push((src, kind, n));
                }
            }
        }
        self.clear_answer_log();
        let placer = self.resolution_causer;
        for (src, kind, n) in moves {
            if self.battlefield_find(dst).is_none() {
                break;
            }
            // Fear of Sleep Paralysis — a stun counter can't be moved off.
            if matches!(kind, CounterKind::Plain(crate::card::CounterType::Stun)) && self.stun_locked_on(src) {
                continue;
            }
            let Some(s) = self.battlefield_find_mut(src) else { continue };
            match kind {
                CounterKind::Plain(k) => {
                    let moved = s.remove_counters(k, n);
                    if moved == 0 {
                        continue;
                    }
                    events.push(GameEvent::CounterRemoved { card_id: src, counter_type: k, count: moved });
                    // CR 122.5 / 614.16 — moved counters are put onto `dst`.
                    let put = self.place_counters(dst, k, moved);
                    events.push(GameEvent::CounterAdded { card_id: dst, counter_type: k, count: put, placer });
                }
                CounterKind::Keyword(k) => {
                    let moved = s.keyword_counters.remove_up_to(&k, n);
                    if moved == 0 {
                        continue;
                    }
                    if let Some(d) = self.battlefield_find_mut(dst) {
                        d.keyword_counters.add(k, moved);
                    }
                    self.board_instance_keywords = true;
                }
            }
        }
        self.check_state_based_actions_mid_resolution(events);
    }

    /// `Effect::RemoveAnyNumberOfCounters` (CR 122.8): for each permanent and
    /// each kind on it, the controller says how many come off — all asks
    /// first, then the removals. A headless seat strips the kinds the
    /// permanent's controller doesn't want (a -1/-1 on a friend, a +1/+1 on a
    /// foe) and leaves the rest.
    pub(super) fn remove_any_number_of_counters(
        &mut self,
        what: &Selector,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut removals: Vec<(CardId, CounterKind, u32)> = Vec::new();
        for id in self.permanents_of(what, ctx) {
            for kind in self.counter_kinds_on(id) {
                if matches!(kind, CounterKind::Plain(k) if !self.counter_removable(id, k)) {
                    continue;
                }
                let Some(c) = self.battlefield_find(id) else { continue };
                let have = match &kind {
                    CounterKind::Plain(k) => c.counter_count(*k),
                    CounterKind::Keyword(k) => c.keyword_counters.get(k).copied().unwrap_or(0),
                };
                let unwanted = kind.is_harmful() == self.same_team(c.controller, ctx.controller);
                let prompt = format!("Remove how many {} counters from {}?", kind.label(), c.definition.name);
                let ask = if unwanted {
                    crate::decision::AmountKind::Upside
                } else {
                    crate::decision::AmountKind::Cost { free: 0 }
                };
                let Some(n) = self.ask_seat_amount(&mut cursor, ctx.controller, prompt, source, have, ask, effect)
                else {
                    return;
                };
                if n > 0 {
                    removals.push((id, kind, n));
                }
            }
        }
        self.clear_answer_log();
        self.take_counters(removals, events);
    }

    /// `Effect::RemoveAnyCounter`: one counter of a kind the controller picks (keyword counters
    /// too, CR 122.1b) off each; headless, the first kind.
    pub(super) fn remove_any_counter(&mut self, what: &Selector, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        for id in self.permanents_of(what, ctx) {
            let mut kinds = self.counter_kinds_on(id);
            if self.stun_locked_on(id) {
                kinds.retain(|k| *k != CounterKind::Plain(CounterType::Stun));
            }
            let names = || kinds.iter().map(|k| k.label()).collect();
            let i = self.person_picks_option(ctx.controller, ctx.source, "Remove which kind of counter?", kinds.len(), names);
            if let Some(kind) = kinds.get(i.unwrap_or(0)).cloned() {
                self.take_counters(vec![(id, kind, 1)], events);
            }
        }
    }

    /// Those counters come off, each with its event.
    fn take_counters(&mut self, removals: Vec<(CardId, CounterKind, u32)>, events: &mut Vec<GameEvent>) {
        for (id, kind, n) in removals {
            let Some(c) = self.battlefield_find_mut(id) else { continue };
            let ctrl = c.controller;
            match kind {
                CounterKind::Plain(k) => {
                    let removed = c.remove_counters(k, n);
                    if removed == 0 {
                        continue;
                    }
                    events.push(GameEvent::CounterRemoved { card_id: id, counter_type: k, count: removed });
                    self.counters_removed_this_effect += removed;
                    if k == CounterType::Oil {
                        self.players[ctrl].oil_activity_this_turn = true;
                    }
                }
                CounterKind::Keyword(k) => {
                    let removed = c.keyword_counters.remove_up_to(&k, n);
                    self.counters_removed_this_effect += removed;
                    self.board_instance_keywords = true;
                }
            }
        }
    }

    /// `Effect::MoveOneOfEachAbsentKind` (Goldberry): one counter of each kind
    /// on `from` that `to` lacks moves over — keyword counters included
    /// (CR 122.1b). CR 122.5: the moved counter is *put* on `to`, so the
    /// CR 614.16 chain scales it (Bioshift's 2013-01-24 ruling).
    pub(super) fn move_one_of_each_absent_kind(
        &mut self,
        from: &Selector,
        to: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(dst) = self.permanents_of(to, ctx).into_iter().next() else { return };
        let Some(src) = self.permanents_of(from, ctx).into_iter().find(|id| *id != dst) else { return };
        let have = self.counter_kinds_on(dst);
        for kind in self.counter_kinds_on(src) {
            if have.contains(&kind) || self.battlefield_find(dst).is_none() {
                continue;
            }
            // Fear of Sleep Paralysis — a stun counter can't be moved off.
            if matches!(kind, CounterKind::Plain(CounterType::Stun)) && self.stun_locked_on(src) {
                continue;
            }
            let Some(s) = self.battlefield_find_mut(src) else { return };
            let moved = match &kind {
                CounterKind::Plain(k) => s.remove_counters(*k, 1),
                CounterKind::Keyword(k) => s.keyword_counters.remove_up_to(k, 1),
            };
            if moved == 0 {
                continue;
            }
            if let CounterKind::Plain(k) = kind {
                events.push(GameEvent::CounterRemoved { card_id: src, counter_type: k, count: moved });
            }
            self.put_counter_kind(dst, &kind, moved, ctx, events);
        }
    }
}
