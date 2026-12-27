//! Abilities on the stack as objects of their own (CR 113.7, 115.1).
//!
//! Every `StackItem::Trigger` pushed through [`GameState::push_stack`] gets an
//! `ability_id` from a separate id space ([`ABILITY_ID_BASE`]), so "target
//! activated or triggered ability" names one ability — not "the topmost one
//! from that source". Two abilities of one permanent on the stack are two
//! targets (Strionic Resonator, Stifle).

use super::GameState;
use super::types::{ABILITY_ID_BASE, StackItem, Target, is_stack_ability_id};
use crate::card::{CardId, SelectionRequirement};

/// "This ability can't be copied" (Gogo, Master of Mimicry — the one card that
/// prints it, and the one that copies an ability X times).
pub(super) fn cant_be_copied(item: &StackItem) -> bool {
    use crate::effect::{Effect, Value};
    matches!(item, StackItem::Trigger { effect, activated: true, .. }
        if matches!(**effect, Effect::CopyAbility { times: Value::XFromCost, .. }))
}

/// CR 603.3d — "exile two target sorcery cards" (Spellweaver Helix) with one to
/// aim at: a triggered ability short of a target it requires leaves the stack.
/// Only a fan-out of two or more; a lone slot's fill already decides that.
fn short_of_targets(item: &StackItem) -> bool {
    use crate::effect::Effect;
    let StackItem::Trigger { effect, activated: false, target, additional_targets, .. } = item else { return false };
    let body = match &**effect {
        Effect::MayDo { body, .. } => body,
        e => e,
    };
    matches!(body, Effect::ApplyToTargets { min_targets: min @ 2.., .. }
        if target.iter().count() + additional_targets.len() < usize::from(*min))
}

impl GameState {
    /// Push onto the stack, stamping a trigger/ability with a fresh id. A copy
    /// is a new object (CR 707.10), so a cloned item is restamped too.
    /// CR 800.4d — an ability a departed player would control isn't put on
    /// the stack: every direct push (delayed triggers, `TriggerPush` sites)
    /// meets the guard `push_pending_trigger_full` applies to queued ones.
    pub fn push_stack(&mut self, mut item: StackItem) {
        if let StackItem::Trigger { controller, .. } = &item
            && !self.players.get(*controller).is_some_and(|p| p.is_alive())
        {
            return;
        }
        if short_of_targets(&item) {
            return;
        }
        // A spell on the stack is public (CR 400.2) unless cast face down:
        // a countered-to-hand or bounced spell stays known to every seat
        // (`CardInstance::known_to`).
        if let StackItem::Spell { card, .. } = &mut item
            && !card.face_down
            && card.known_to != crate::card::KNOWN_ALL
        {
            card.known_to = crate::card::KNOWN_ALL;
        }
        if let StackItem::Spell { card, .. } = &mut item {
            card.unmute();
        }
        self.pin_lender_on_push(&mut item);
        self.pin_host_on_push(&mut item);
        self.choose_unchosen_mode_on_push(&mut item);
        self.stamp_ability_id(&mut item);
        self.mark_battlefield_targets(&mut item);
        self.stamp_trigger_source_in_graveyard(&mut item);
        self.announce_division_on_push(&mut item);
        self.hold_opponent_picks_on_push(&item);
        self.stack.push(item);
    }

    /// CR 400.7 — mark a trigger whose subject is a card in a graveyard right
    /// now (`new_object::SUBJECT_IN_GY`). Graveyards are push-only, so
    /// the back-to-front scan hits a card that just arrived first. And one
    /// whose source died with its subject (a Magus of the Bridge beside a Bear)
    /// is about another's death: "exile this creature" finds nothing. An Aura
    /// that went the way of its host is found (CR 400.7f).
    fn stamp_trigger_source_in_graveyard(&self, item: &mut StackItem) {
        let StackItem::Trigger { source, trigger_source: Some(ts), gone, .. } = item else { return };
        let Some(id) = ts.as_card_id() else { return };
        if *source != id
            && self.died_card_snapshots.get(source).is_some_and(|c| c.attached_to != Some(id))
            && self.battlefield_find(*source).is_none()
        {
            *gone |= super::new_object::SOURCE_GONE;
        }
        if self.players.iter().any(|p| p.graveyard.iter().rev().any(|c| c.id == id)) {
            *gone |= super::new_object::SUBJECT_IN_GY;
        }
    }

    /// CR 608.2b — OR into `item`'s battlefield-slot mark the slots that name a
    /// permanent on the battlefield now. Run as it goes on the stack and after
    /// any retarget (CR 115.7): a slot keeps a mark it already had, so a copy
    /// (CR 707.10) or an unchanged slot whose permanent left stays illegal.
    pub(crate) fn mark_battlefield_targets(&self, item: &mut StackItem) {
        let now = self.stack_item_bf_slots(item);
        match item {
            StackItem::Trigger { bf_slots, .. } => *bf_slots |= now,
            StackItem::Spell { card, .. } => card.cast_bf_slots |= now,
        }
    }

    /// [`Self::mark_battlefield_targets`] for the stack item at `idx`.
    pub(crate) fn remark_stack_targets(&mut self, idx: usize) {
        let Some(now) = self.stack.get(idx).map(|item| self.stack_item_bf_slots(item)) else { return };
        match &mut self.stack[idx] {
            StackItem::Trigger { bf_slots, .. } => *bf_slots |= now,
            StackItem::Spell { card, .. } => card.cast_bf_slots |= now,
        }
    }

    fn stack_item_bf_slots(&self, item: &StackItem) -> u32 {
        match item {
            StackItem::Trigger { target, additional_targets, .. } | StackItem::Spell { target, additional_targets, .. } => {
                self.battlefield_target_slots(target.as_ref(), additional_targets)
            }
        }
    }

    /// CR 608.2b — which of slots 0..8 name a permanent on the battlefield
    /// right now (`StackItem::Trigger::bf_slots`, `CardInstance::cast_bf_slots`).
    pub(crate) fn battlefield_target_slots(&self, target: Option<&Target>, rest: &[Target]) -> u32 {
        target
            .into_iter()
            .chain(rest)
            .take(32)
            .enumerate()
            .filter(|(_, t)| matches!(t, Target::Permanent(id) if self.battlefield_find(*id).is_some()))
            .fold(0u32, |m, (i, _)| m | (1 << i))
    }

    /// One past every ability id on the stack or named by a stack target, so
    /// an id is never reused while anything can still name it. Stateless: a
    /// counter would cost `GameState` eight bytes it has no room for
    /// (`cow::tests::game_state_stays_small`), and never moves a card id.
    fn stamp_ability_id(&self, item: &mut StackItem) {
        let StackItem::Trigger { ability_id, .. } = item else { return };
        let named = |t: &Target| match t {
            Target::Permanent(c) if is_stack_ability_id(*c) => c.0,
            _ => 0,
        };
        let top = self
            .stack
            .iter()
            .map(|si| match si {
                StackItem::Trigger { ability_id, target, additional_targets, .. } => target
                    .iter()
                    .chain(additional_targets.iter())
                    .map(named)
                    .fold(*ability_id, u32::max),
                StackItem::Spell { target, additional_targets, .. } => {
                    target.iter().chain(additional_targets.iter()).map(named).max().unwrap_or(0)
                }
            })
            .max()
            .unwrap_or(0);
        *ability_id = top.max(ABILITY_ID_BASE - 1) + 1;
    }

    /// The stack index of the ability `cid` names: the ability with that id,
    /// or — for a source card id (unstamped test fixtures, the bot's legacy
    /// source targets) — the topmost ability from that source, `controller`'s
    /// first when given.
    pub(crate) fn stack_ability_pos(&self, cid: CardId, controller: Option<usize>) -> Option<usize> {
        if is_stack_ability_id(cid) {
            return self.stack.iter().position(
                |si| matches!(si, StackItem::Trigger { ability_id, .. } if *ability_id == cid.0),
            );
        }
        let find = |mine: bool| {
            self.stack.iter().enumerate().rev().find_map(|(i, si)| match si {
                StackItem::Trigger { source, controller: c, .. }
                    if *source == cid && (!mine || Some(*c) == controller) =>
                {
                    Some(i)
                }
                _ => None,
            })
        };
        if controller.is_some() { find(true).or_else(|| find(false)) } else { find(false) }
    }

    /// The id of `source`'s topmost ability on the stack — the target a
    /// caller holding only the source passes (CR 115.1).
    pub fn top_ability_of(&self, source: CardId) -> Option<CardId> {
        self.stack.iter().rev().find_map(|si| match si {
            StackItem::Trigger { source: s, ability_id, .. } if *s == source && *ability_id != 0 => {
                Some(CardId(*ability_id))
            }
            _ => None,
        })
    }

    /// The source of the ability `cid` names, or `cid` itself for a card id.
    pub(crate) fn stack_ability_source(&self, cid: CardId) -> Option<CardId> {
        if !is_stack_ability_id(cid) {
            return Some(cid);
        }
        self.stack_ability_pos(cid, None).and_then(|i| match &self.stack[i] {
            StackItem::Trigger { source, .. } => Some(*source),
            StackItem::Spell { .. } => None,
        })
    }

    /// Counter the stack ability at `pos` — the one funnel every counter arm
    /// removes an ability through, so a countered activation stays copyable "as
    /// it last existed" (Unbound Flourishing, 2019-06-14 ruling).
    pub(crate) fn counter_stack_ability_at(&mut self, pos: usize) {
        let gone = self.stack.remove(pos);
        if matches!(gone, StackItem::Trigger { activated: true, .. }) {
            self.countered_activations_this_turn.push(gone);
        } else if let StackItem::Trigger { source, .. } = gone {
            self.rearm_state_triggers(source);
        }
    }

    /// CR 603.8 — a state trigger of `id` triggers again if its condition still
    /// holds: the last one was countered, or `id` is a new object.
    pub(crate) fn rearm_state_triggers(&mut self, id: CardId) {
        macro_rules! drop_id {
            ($($f:ident)*) => {$(
                if self.$f.contains(&id) {
                    self.$f.remove(&id);
                }
            )*};
        }
        drop_id!(state_trigger_armed no_other_sacrifice_armed steal_penalty_armed);
    }

    /// CR 603.8 — `id`'s state trigger doing `effect` hasn't left the stack yet.
    pub(crate) fn state_trigger_waits(&self, id: CardId, effect: &crate::effect::Effect) -> bool {
        self.stack.iter().any(|si| {
            matches!(si, StackItem::Trigger { source, activated: false, effect: e, .. } if *source == id && **e == *effect)
        })
    }

    /// `counter_stack_ability_at` for every stack ability `hit` accepts; returns
    /// how many were countered.
    pub(crate) fn counter_stack_abilities_where(&mut self, hit: impl Fn(&StackItem) -> bool) -> usize {
        let pos: Vec<usize> =
            (0..self.stack.len()).filter(|&i| matches!(self.stack[i], StackItem::Trigger { .. }) && hit(&self.stack[i])).collect();
        for &i in pos.iter().rev() {
            self.counter_stack_ability_at(i);
        }
        pos.len()
    }

    /// Does the stack hold an *unstamped* ability from `source` (one that can
    /// only be named by its source)? Every engine push stamps, so this is only
    /// true of hand-built fixtures.
    pub(crate) fn has_unstamped_ability_from(&self, source: CardId, triggered_only: bool) -> bool {
        self.stack.iter().any(|si| matches!(si,
            StackItem::Trigger { source: s, ability_id: 0, activated, .. }
                if *s == source && (!triggered_only || !*activated)))
    }

    /// `req` asked of the stack ability `aid` (CR 115.1): stack-object atoms
    /// read the ability, controller atoms its controller, every other atom
    /// its source ("an ability of an artifact source" — Tawnos).
    pub(crate) fn evaluate_requirement_on_ability(
        &self,
        req: &SelectionRequirement,
        aid: CardId,
        controller: usize,
        source: Option<CardId>,
    ) -> bool {
        use SelectionRequirement as R;
        let Some(StackItem::Trigger {
            source: from,
            controller: owner,
            activated,
            target,
            additional_targets,
            ..
        }) = self.stack_ability_pos(aid, None).map(|i| &self.stack[i])
        else {
            return false;
        };
        match req {
            R::And(a, b) => {
                self.evaluate_requirement_on_ability(a, aid, controller, source)
                    && self.evaluate_requirement_on_ability(b, aid, controller, source)
            }
            R::Or(a, b) => {
                self.evaluate_requirement_on_ability(a, aid, controller, source)
                    || self.evaluate_requirement_on_ability(b, aid, controller, source)
            }
            R::Not(a) => !self.evaluate_requirement_on_ability(a, aid, controller, source),
            R::Any | R::HasAbilityOnStack => true,
            R::HasTriggeredAbilityOnStack => !*activated,
            // CR 115.5 — not a spell; never the resolving object itself.
            R::IsSpellOnStack | R::Player | R::OpponentPlayer | R::TriggerPlayer | R::SourceEnchantedPlayer => false,
            R::ControlledByYou => *owner == controller,
            // Emissary of Grudges: the ability's controller is the chosen one.
            R::ControlledByChosenPlayerOfSource => source
                .and_then(|s| self.battlefield_find(s))
                .and_then(|c| c.chosen_player)
                .is_some_and(|p| p == *owner),
            // "targets you or a permanent you control" (CR 115.7) — the
            // ability's targets, read as `SpellTargetsControllerOrControlled`
            // reads a spell's.
            R::SpellTargetsControllerOrControlled => target.iter().chain(additional_targets.iter()).any(|t| match t {
                Target::Player(p) => *p == controller,
                Target::Permanent(id) => self.battlefield_find(*id).is_some_and(|o| o.controller == controller),
            }),
            R::ControlledByOpponent => !self.same_team(*owner, controller),
            // CR 115.7 — "spell or ability with a single target".
            R::SpellWithSingleTarget => target.is_some() && additional_targets.is_empty(),
            // "spell or ability that targets only this creature" (Silver Wyvern).
            R::SpellTargetsOnlySource => {
                additional_targets.is_empty() && source.is_some_and(|s| *target == Some(Target::Permanent(s)))
            }
            R::SpellTargetsSinglePermanentOrPlayer => {
                additional_targets.is_empty()
                    && match target {
                        Some(Target::Player(_)) => true,
                        Some(Target::Permanent(id)) => self.battlefield_find(*id).is_some(),
                        None => false,
                    }
            }
            R::SpellWithAnyTarget => target.is_some() || !additional_targets.is_empty(),
            R::AbilityTargetsMatching(inner) => target
                .iter()
                .chain(additional_targets.iter())
                .any(|t| self.evaluate_requirement_static(inner, t, controller, source)),
            other => self.evaluate_requirement_static(other, &Target::Permanent(*from), controller, source),
        }
    }

    /// Every stack ability `req` accepts, topmost first — the candidates a
    /// "target activated or triggered ability" slot offers.
    pub(crate) fn stack_ability_targets(
        &self,
        req: &SelectionRequirement,
        controller: usize,
        source: Option<CardId>,
    ) -> Vec<Target> {
        self.stack
            .iter()
            .rev()
            .filter_map(|si| match si {
                StackItem::Trigger { ability_id, .. } if *ability_id != 0 => Some(CardId(*ability_id)),
                _ => None,
            })
            .filter(|aid| self.evaluate_requirement_on_ability(req, *aid, controller, source))
            .map(Target::Permanent)
            .collect()
    }

    /// CR 115.7d — `chooser` chooses new targets for the stack ability `aid`,
    /// each declared slot against the ability's own slot filter.
    pub(crate) fn choose_new_targets_for_ability(&mut self, aid: CardId, chooser: usize, events: &mut Vec<crate::game::GameEvent>) {
        let Some(pos) = self.stack_ability_pos(aid, None) else { return };
        let StackItem::Trigger { effect, source, controller, target, additional_targets, .. } = &self.stack[pos] else { return };
        if target.is_none() {
            return;
        }
        let owner = crate::game::effects::Retargeted { controller: *controller, source: *source };
        let (effect, source, orig, extra) = ((**effect).clone(), *source, target.clone(), additional_targets.clone());
        let name = self.find_card_anywhere(source).map_or("ability", |c| c.definition.name);
        let first = self.retarget_slot(&effect, name, chooser, owner, 0, &orig, &[], true);
        let mut taken: Vec<Target> = first.iter().cloned().collect();
        for (i, t) in extra.iter().enumerate() {
            let pick = self
                .retarget_slot(&effect, name, chooser, owner, (i + 1) as u8, &Some(t.clone()), &taken, true)
                .unwrap_or_else(|| t.clone());
            taken.push(pick);
        }
        let new_extra = taken.split_off(first.iter().len());
        let before = self.stack_targets_at(pos);
        if let StackItem::Trigger { target, additional_targets, .. } = &mut self.stack[pos] {
            *target = first;
            *additional_targets = new_extra;
        }
        self.remark_stack_targets(pos);
        self.announce_new_targets(pos, &before, events);
    }
}
