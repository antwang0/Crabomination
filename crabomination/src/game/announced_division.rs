//! CR 601.2d / 603.3d — damage, counters or prevention "divided as you choose
//! among" targets is divided as the spell or ability goes on the stack: a
//! target gone by resolution takes its share with it. A headless seat divides
//! in [`GameState::push_stack`]; a prompting one is asked before anyone gets
//! priority. A copy keeps the split (CR 707.10).
//! 🟡 Commander games only: the frozen duel pools divide on resolution until a
//! net retrain. So does an amount nobody knows yet, or a body inside a wrapper.

use super::GameState;
use super::effects::EffectContext;
use super::types::{GameEvent, PendingDecision, PendingEffectState, ResumeContext, StackItem, Target};
use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer};
use crate::effect::{Effect, Value};

/// The divided amount of `effect` at `mode`, and what is divided.
fn divided(effect: &Effect, mode: usize) -> Option<(&Value, &'static str)> {
    match effect {
        Effect::DealDamageDivided { total, .. } => Some((total, "damage")),
        Effect::PreventNextDamageDivided { total, .. } => Some((total, "prevention")),
        Effect::DistributeCounters { total, counter, .. } => Some((total, super::effects::counter_noun(*counter))),
        Effect::OptionalTargets { body, .. } => divided(body, mode),
        Effect::Seq(steps) => steps.iter().find_map(|e| divided(e, mode)),
        Effect::ChooseMode(modes) => modes.get(mode).and_then(|e| divided(e, 0)),
        // Sundering Stroke divides either way; two different totals wait for resolution.
        Effect::If { then, else_, .. } => match (divided(then, mode), divided(else_, mode)) {
            (Some(a), Some(b)) => (a == b).then_some(a),
            (a, b) => a.or(b),
        },
        _ => None,
    }
}

/// `answer` as a split of `total` over `n`: a malformed one falls back to an
/// even split. Among `targets`, each gets at least one (CR 601.2d); among
/// objects chosen on resolution, a zero is one not chosen.
fn split_of(answer: DecisionAnswer, total: u32, n: usize, targets: bool) -> Vec<u32> {
    let mut split = match answer {
        DecisionAnswer::DamageDivision(v) if v.len() == n && v.iter().sum::<u32>() == total => v,
        _ => crate::decision::even_damage_split(total, n),
    };
    if targets {
        crate::decision::one_to_each(&mut split);
    }
    split
}

impl GameState {
    /// The division `item` has yet to announce: who divides, and the question.
    /// One target takes everything, so there is nothing to ask.
    fn unannounced_division(&mut self, item: &StackItem) -> Option<(usize, Decision)> {
        let (seat, source, targets, total, noun) = match item {
            StackItem::Spell { card, caster, target: Some(first), additional_targets, mode, x_value, converged_value, mana_spent, .. } => {
                if additional_targets.is_empty() || !card.cast_division.is_empty() || card.has_face_view() {
                    return None;
                }
                let mode = mode.unwrap_or(0);
                let (total, noun) = divided(&card.definition.effect, mode)?;
                let mut ctx = EffectContext::for_spell_with_source(
                    card.id, card.definition.name, *caster, Some(first.clone()), additional_targets.clone(),
                    mode, *x_value, *converged_value, *mana_spent,
                );
                ctx.kicked = card.kicked;
                ctx.kicked_options = card.kicked_options.clone();
                ctx.kick_count = card.kick_count;
                ctx.cast_via_madness = card.cast_via_madness;
                let total = self.evaluate_value(total, &ctx);
                (*caster, card.id, ctx.targets, total, noun)
            }
            StackItem::Trigger {
                source, controller, effect, target: Some(first), additional_targets, mode, x_value, converged_value,
                mana_spent, trigger_source, event_amount, division, ..
            } => {
                if additional_targets.is_empty() || !division.is_empty() {
                    return None;
                }
                let mode = mode.unwrap_or(0);
                let (total, noun) = divided(effect, mode)?;
                let mut ctx = EffectContext::for_trigger(*source, *controller, Some(first.clone()), mode);
                ctx.targets.extend(additional_targets.iter().cloned());
                ctx.x_value = *x_value;
                ctx.converged_value = *converged_value;
                ctx.mana_spent = *mana_spent;
                ctx.event_amount = *event_amount;
                ctx.trigger_source = trigger_source.or(ctx.trigger_source);
                // CR 603.10a — "equal to its power" of the thing that died.
                let lki = self.leaves_bf_lki.contains_key(source).then_some(*source);
                let before = lki.map(|s| self.resolving_lki_source.replace(s));
                let total = self.evaluate_value(total, &ctx);
                if let Some(before) = before {
                    self.resolving_lki_source = before;
                }
                (*controller, *source, ctx.targets, total, noun)
            }
            _ => return None,
        };
        let total = u32::try_from(total).ok().filter(|&t| t as usize >= targets.len())?;
        Some((seat, Decision::DivideDamage { source, total, targets, noun: noun.into() }))
    }

    /// Announce `item`'s division as it goes on the stack, or hold the ask for a
    /// prompting seat ([`Self::pose_held_division`]).
    pub(super) fn announce_division_on_push(&mut self, item: &mut StackItem) {
        if !self.commander_game() {
            return;
        }
        let Some((seat, decision)) = self.unannounced_division(item) else { return };
        if self.seat_prompts(seat) {
            self.scratch.divisions_held = true;
            return;
        }
        let Decision::DivideDamage { total, targets, .. } = &decision else { return };
        let split = split_of(self.decider.decide(&decision), *total, targets.len(), true);
        Self::write_division(item, split);
    }

    fn write_division(item: &mut StackItem, split: Vec<u32>) {
        match item {
            StackItem::Spell { card, .. } => card.cast_division = split,
            StackItem::Trigger { division, .. } => *division = split,
        }
    }

    /// Ask for the lowest held division on the stack, before anyone gets priority.
    pub(super) fn pose_held_division(&mut self) {
        if !self.scratch.divisions_held
            || self.pending_decision.is_some()
            || self.suspend_signal.is_some()
            || self.triggers_held()
            || self.resolution_depth != 0
            || self.is_game_over()
        {
            return;
        }
        for index in 0..self.stack.len() {
            let item = self.stack[index].clone();
            let Some((player, decision)) = self.unannounced_division(&item).filter(|(p, _)| self.seat_prompts(*p)) else {
                continue;
            };
            self.pending_decision =
                Some(Box::new(PendingDecision { decision, resume: ResumeContext::Division { player, index } }));
            return;
        }
        self.scratch.divisions_held = false;
    }

    /// The answer to [`Self::pose_held_division`]'s question.
    pub(super) fn apply_division(&mut self, index: usize, decision: &Decision, answer: DecisionAnswer) {
        let Decision::DivideDamage { total, targets, .. } = decision else { return };
        if index < self.stack.len() {
            Self::write_division(&mut self.stack[index], split_of(answer, *total, targets.len(), true));
        }
    }

    /// The resolving item's announced split, for [`Self::divided_among`].
    pub(super) fn note_resolving_division(&mut self, split: Vec<u32>) {
        if !split.is_empty() || !self.scratch.resolving_division.is_empty() {
            self.scratch.resolving_division = split;
        }
    }

    /// `ctx`'s targets with their shares of `total`: as announced, else divided
    /// now by the controller. `None` when there is nothing to divide, or the
    /// controller has been asked (the re-run reads the stashed answer).
    pub(crate) fn divided_among(
        &mut self,
        total: &Value,
        noun: &str,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Option<Vec<(Target, u32)>> {
        let here = |g: &Self, t: &Target| match t {
            Target::Player(p) => *p < g.players.len(),
            Target::Permanent(id) => g.battlefield_find(*id).is_some(),
        };
        let announced = &self.scratch.resolving_division;
        if !announced.is_empty() && announced.len() == ctx.targets.len() {
            let shares = ctx.targets.iter().cloned().zip(announced.iter().copied());
            return Some(shares.filter(|(t, n)| *n > 0 && here(self, t)).collect());
        }
        let targets: Vec<Target> = ctx.targets.iter().filter(|t| here(self, t)).cloned().collect();
        self.divide_now(targets, true, total, noun, ctx, effect)
    }

    /// CR 608.2d — a split chosen as the effect resolves, among `targeted`
    /// objects or ones merely eligible.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn divide_now(
        &mut self,
        targets: Vec<Target>,
        targeted: bool,
        total: &Value,
        noun: &str,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Option<Vec<(Target, u32)>> {
        let total = self.evaluate_value(total, ctx).max(0) as u32;
        if total == 0 || targets.is_empty() {
            // A re-run whose total or targets vanished since it parked (Yannik's
            // distribution after its exile pick) has nothing to split: its stashed
            // division is moot, not a later arm's.
            if matches!(self.scratch.stashed_resolution_answer, Some(DecisionAnswer::DamageDivision(_))) {
                self.scratch.stashed_resolution_answer = None;
            }
            return None;
        }
        let source = ctx.source.unwrap_or(CardId(0));
        let decision = Decision::DivideDamage { source, total, targets: targets.clone(), noun: noun.into() };
        let answer = match take_opt_scratch!(self.stashed_resolution_answer) {
            Some(a) => a,
            // All of it on the one there is: nothing to ask.
            None if targets.len() > 1 && self.seat_prompts(ctx.controller) => {
                self.suspend_signal = Some(Box::new((
                    decision,
                    PendingEffectState::seated(ctx.controller, PendingEffectState::DivisionAnswerPending),
                    effect.clone(),
                )));
                return None;
            }
            None => self.decider.decide(&decision),
        };
        let split = split_of(answer, total, targets.len(), targeted);
        Some(targets.into_iter().zip(split).filter(|(_, n)| *n > 0).collect())
    }

    /// Put each share's `counter`s on its permanent.
    pub(crate) fn distribute_counters_over(
        &mut self,
        shares: Vec<(Target, u32)>,
        counter: crate::card::CounterType,
        events: &mut Vec<GameEvent>,
    ) {
        for (t, n) in shares {
            let Target::Permanent(id) = t else { continue };
            // CR 614.16 — Doubling Season and Hardened Scales scale the placement.
            let n = self.scaled_counter_count_on(id, counter, n);
            if let Some(c) = self.battlefield_find_mut(id) {
                c.add_counters(counter, n);
                events.push(GameEvent::CounterAdded {
                    card_id: id,
                    counter_type: counter,
                    count: n,
                    placer: self.resolution_causer,
                });
            }
            self.turn.permanents_gained_counter_this_turn.insert(id);
        }
        self.check_state_based_actions_mid_resolution(events);
    }
}
