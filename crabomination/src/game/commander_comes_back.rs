//! CR 903.9a is a "may", and a commander about to come back by itself is worth
//! more where it lies: undying, "when this dies, return it transformed" (the
//! Ojer cycle, Edgar), a flicker's "return it at the next end step" (Nezahal,
//! Flickerwisp). Each finds the card only in the zone it went to (CR 400.7).
//!
//! The answer for every seat nobody asks, bot or headless. Only returns that
//! happen of themselves count: one behind a cost or a further choice doesn't.

use super::GameState;
use super::effects::{EffectContext, EntityRef};
use super::types::{StackItem, Target};
use crate::card::{CardId, CounterType, EventKind, EventScope, Keyword, KeywordSlice as _, Zone};
use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};

/// Which references of an ability name the commander.
#[derive(Clone, Copy)]
struct Named {
    source: bool,
    target: bool,
    subject: bool,
}

impl GameState {
    /// Whether something already set off returns commander `id` from `zone` to
    /// the battlefield.
    pub(crate) fn commander_comes_back(&self, id: CardId, zone: Zone) -> bool {
        if !matches!(zone, Zone::Graveyard | Zone::Exile) {
            return false;
        }
        let is = |t: Option<&Target>| matches!(t, Some(Target::Permanent(t)) if *t == id);
        let subject = |e: Option<&EntityRef>| e.and_then(|e| e.as_card_id()) == Some(id);
        self.stack.iter().any(|it| match it {
            StackItem::Trigger { source, controller, effect, target, trigger_source, .. } => {
                let named = Named { source: *source == id, target: is(target.as_ref()), subject: subject(trigger_source.as_ref()) };
                self.puts_back(effect, id, named, &EffectContext::for_trigger(*source, *controller, target.clone(), 0))
            }
            StackItem::Spell { .. } => false,
        }) || self.delayed_triggers.iter().any(|dt| {
            let named = Named {
                source: dt.source == id,
                target: is(dt.target.as_ref()),
                subject: subject(dt.bound_subject.as_ref()),
            };
            self.puts_back(&dt.effect, id, named, &EffectContext::for_trigger(dt.source, dt.controller, dt.target.clone(), 0))
        }) || (zone == Zone::Graveyard && self.returns_as_it_dies(id))
    }

    /// The commander's own dies trigger, persist or undying, not on the stack
    /// yet: state-based actions come first (CR 704.3).
    fn returns_as_it_dies(&self, id: CardId) -> bool {
        let Some(was) = self.died_card_snapshots.get(&id) else { return false };
        let kept = |kw: &Keyword, k: CounterType| was.definition.keywords.has_kw(kw) && was.counter_count(k) == 0;
        if kept(&Keyword::Persist, CounterType::MinusOneMinusOne) || kept(&Keyword::Undying, CounterType::PlusOnePlusOne) {
            return true;
        }
        let named = Named { source: true, target: false, subject: true };
        let ctx = EffectContext::for_trigger(id, was.controller, None, 0);
        was.definition.triggered_abilities.iter().any(|t| {
            t.event.kind == EventKind::CreatureDied
                && matches!(t.event.scope, EventScope::SelfSource)
                && t.event.filter.as_ref().is_none_or(|f| self.evaluate_predicate(f, &ctx))
                && self.puts_back(&t.effect, id, named, &ctx)
        })
    }

    fn puts_back(&self, effect: &Effect, id: CardId, named: Named, ctx: &EffectContext) -> bool {
        // Back under its owner's control, or it is no return.
        let owner = self.players.iter().position(|p| p.commanders.contains(&id));
        let owners = owner == Some(ctx.controller);
        match effect {
            Effect::PersistUndyingReturn { .. }
            | Effect::ReturnSelfTransformedTappedToOwner
            | Effect::ExileSelfReturnTransformedToOwner => named.source,
            Effect::ReturnSelf
            | Effect::ReturnSelfTapped
            | Effect::ReturnSelfAsEnchantment
            | Effect::ReturnSelfRetypedWithCounters { .. }
            | Effect::ReturnSelfTappedWithCounters { .. }
            | Effect::ReturnSelfTransformedAttached
            | Effect::ReturnSelfTransformedAttachedTo { .. }
            | Effect::ReturnSelfAtNextUpkeepTapped
            | Effect::ReturnSelfTransformedTapped
            | Effect::ExileSelfReturnTransformed
            | Effect::ExileSelfReturnFrontFace => named.source && owners,
            Effect::Move { what, to: ZoneDest::Battlefield { controller, .. } } => {
                names(what, id, named)
                    && match controller {
                        PlayerRef::OwnerOf(_) | PlayerRef::OwnerOfMoved => true,
                        PlayerRef::You => owners,
                        PlayerRef::Seat(p) => owner == Some(*p),
                        _ => false,
                    }
            }
            Effect::Seq(v) => v.iter().any(|e| self.puts_back(e, id, named, ctx)),
            // "Return it if it's in exile" is asked of the card where it now is.
            Effect::If { cond, then, else_ } => {
                self.puts_back(if self.evaluate_predicate(cond, ctx) { then } else { else_ }, id, named, ctx)
            }
            // "... attached to a Forest you control": with none, it stays dead.
            Effect::ChooseOneAmong { what, chosen, .. } => {
                self.puts_back(chosen, id, named, ctx) && !self.resolve_selector(what, ctx).is_empty()
            }
            // "Return it at the beginning of the next end step."
            Effect::DelayUntil { body, .. } => self.puts_back(body, id, named, ctx),
            _ => false,
        }
    }
}

fn names(what: &Selector, id: CardId, named: Named) -> bool {
    match what {
        Selector::This => named.source,
        Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } => named.target,
        Selector::TriggerSource => named.subject,
        Selector::ExactObjects(v) => v.contains(&id),
        Selector::MatchingAmong { inner, .. } => names(inner, id, named),
        _ => false,
    }
}
