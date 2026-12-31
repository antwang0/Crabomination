//! What stands between a player's side and damage for one card each (Scarecrow,
//! Judgment of Alexander, Divine Deflection, Ascent of the Worthy), and Bounty
//! of the Hunt's counters, which leave again at cleanup.

use super::{EffectContext, EntityRef};
use crate::card::{CardId, CounterType, Keyword, KeywordSlice, SelectionRequirement as R};
use crate::effect::{Effect, Selector, Value};
use crate::game::GameState;
use crate::game::types::{DelayedKind, DelayedTrigger, GameError, PreventionShield, PreventionTarget, Target, TriggerPush};

impl GameState {
    /// Is the damage source `id` a creature with flying? One that has left is
    /// judged as it last was (CR 113.7a).
    pub(super) fn source_is_flying_creature(&self, id: CardId) -> bool {
        if let Some(cp) = self.computed_permanent(id) {
            return self.permanent_is_creature(id) && cp.keywords().has_kw(&Keyword::Flying);
        }
        self.died_card_snapshots
            .get(&id)
            .is_some_and(|c| c.definition.is_creature() && c.definition.keywords.has_kw(&Keyword::Flying))
    }

    /// `Effect::ShieldYouThisTurn`.
    pub(super) fn shield_you_this_turn(
        &mut self,
        from_flying: bool,
        from_opponents: bool,
        commanders_answer: bool,
        ctx: &EffectContext,
    ) -> Result<(), GameError> {
        self.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Player(ctx.controller),
            from_flying,
            not_from_controller: from_opponents.then_some(ctx.controller),
            commanders_answer: ctx.source.filter(|_| commanders_answer),
            ..Default::default()
        });
        Ok(())
    }

    /// `Effect::ShieldYouFromGroundAttackersThisTurn`.
    pub(super) fn shield_you_from_ground_attackers(&mut self, ctx: &EffectContext) -> Result<(), GameError> {
        self.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Player(ctx.controller),
            from_ground_attackers: true,
            ..Default::default()
        });
        Ok(())
    }

    /// `Effect::PreventNextFromChosenSourceTo`.
    pub(super) fn prevent_next_from_chosen_source_to(
        &mut self,
        what: &Selector,
        amount: Option<&Value>,
        reflect_color: Option<crate::mana::Color>,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let Some(source) = self.choose_damage_prevention_source(&R::Any, ctx, effect) else { return Ok(()) };
        let remaining = amount.map(|n| self.evaluate_value(n, ctx).max(0) as u32);
        if remaining == Some(0) {
            return Ok(());
        }
        let hue = R::HasColor(reflect_color.unwrap_or(crate::mana::Color::Red));
        let reflect = reflect_color.is_some()
            && self.evaluate_requirement_static(&hue, &Target::Permanent(source), ctx.controller, None);
        let source_controller = self.battlefield_find(source).map(|c| c.controller).or_else(|| {
            self.stack.iter().find_map(|si| match si {
                crate::game::StackItem::Spell { card, caster, .. } if card.id == source => Some(*caster),
                _ => None,
            })
        });
        for ent in self.resolve_selector(what, ctx) {
            let target = match ent {
                super::EntityRef::Player(p) => PreventionTarget::Player(p),
                super::EntityRef::Permanent(id) => PreventionTarget::Permanent(id),
                super::EntityRef::Card(_) => continue,
            };
            self.turn.prevention_shields.push(PreventionShield {
                target,
                remaining,
                one_event: remaining.is_none(),
                source: Some(source),
                reflect,
                source_controller,
                ..Default::default()
            });
        }
        Ok(())
    }

    /// `Effect::PreventNextToSelfBySpellNamed`.
    pub(super) fn prevent_next_to_self_by_spell_named(&mut self, name: &str, ctx: &EffectContext) -> Result<(), GameError> {
        let spell = self.stack.iter().rev().find_map(|si| match si {
            crate::game::StackItem::Spell { card, .. } if card.definition.name == name => Some(card.id),
            _ => None,
        });
        if let (Some(spell), Some(me)) = (spell, ctx.source) {
            self.turn.prevention_shields.push(PreventionShield {
                target: PreventionTarget::Permanent(me),
                remaining: Some(1),
                source: Some(spell),
                ..Default::default()
            });
        }
        Ok(())
    }

    /// Judgment of Alexander's trigger for damage from `source`, when that is a
    /// creature on the battlefield (else there is nothing to deal damage to).
    pub(super) fn queue_commanders_answer(&mut self, seat: usize, by: CardId, source: Option<CardId>) {
        let Some(src) = source.filter(|&s| self.permanent_is_creature(s)) else { return };
        let strike = Effect::ForEach {
            selector: Selector::EachPermanent(R::Creature.and(R::IsCommander).and(R::ControlledByYou)),
            body: Box::new(Effect::DealDamageEqualToPower {
                source: Selector::TriggerSource,
                target: Selector::ExactObjects(vec![src]),
            }),
        };
        self.push_trigger_announced(TriggerPush::new(by, seat, strike).build());
    }

    /// `Effect::ShieldTeamDealing`: one pool of `amount` around the controller
    /// and their permanents; the spell deals what it soaks to `to`.
    pub(super) fn shield_team_dealing(
        &mut self,
        amount: &Value,
        to: &Selector,
        ctx: &EffectContext,
    ) -> Result<(), GameError> {
        let n = self.evaluate_value(amount, ctx).max(0) as u32;
        let aim = self.resolve_selector(to, ctx).into_iter().next();
        if n > 0 {
            self.turn.prevention_shields.push(PreventionShield {
                target: PreventionTarget::PlayerAndPermanents(ctx.controller),
                remaining: Some(n),
                reflect_by: ctx.source.filter(|_| aim.is_some()),
                reflect_to: aim.and_then(|e| e.as_permanent_id()),
                reflect_to_player: aim.and_then(|e| match e {
                    EntityRef::Player(p) => Some(p),
                    _ => None,
                }),
                ..Default::default()
            });
        }
        Ok(())
    }

    /// `Effect::BearYourCreaturesDamage`.
    pub(super) fn bear_your_creatures_damage(&mut self, what: &Selector, ctx: &EffectContext) -> Result<(), GameError> {
        let bearer = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id());
        if bearer.is_some() {
            self.players[ctx.controller].creature_damage_bearer = bearer;
        }
        Ok(())
    }

    /// `Effect::NoteCountersBefore`.
    pub(super) fn note_counters_before(&mut self, kind: CounterType) -> Result<(), GameError> {
        self.scratch.counters_before =
            self.battlefield.iter().filter(|c| c.counter_count(kind) > 0).map(|c| (c.id, c.counter_count(kind))).collect();
        Ok(())
    }

    /// `Effect::RemoveNewCountersAtNextCleanup`: one delayed trigger per
    /// creature, for as long as it is the same object.
    pub(super) fn remove_new_counters_at(
        &mut self,
        when: DelayedKind,
        kind: CounterType,
        ctx: &EffectContext,
    ) -> Result<(), GameError> {
        let before = std::mem::take(&mut self.scratch.counters_before);
        let had = |id: CardId| before.iter().find(|(c, _)| *c == id).map_or(0, |(_, n)| *n);
        let grown: Vec<(CardId, u32)> = self
            .battlefield
            .iter()
            .filter_map(|c| c.counter_count(kind).checked_sub(had(c.id)).filter(|n| *n > 0).map(|n| (c.id, n)))
            .collect();
        for (id, n) in grown {
            let amount = Value::Const(crate::game::life_amount(n));
            let effect = Effect::RemoveCounter { what: Selector::ExactObjects(vec![id]), kind, amount };
            self.delayed_triggers.push(DelayedTrigger {
                controller: ctx.controller,
                source: ctx.source.unwrap_or(CardId(0)),
                kind: when.clone(),
                effect: self.only_while_captured_object(id, effect),
                target: Some(Target::Permanent(id)),
                bound_token: None,
                bound_subject: None,
                fires_once: true,
                expires_after_turn: None,
            });
        }
        Ok(())
    }
}
