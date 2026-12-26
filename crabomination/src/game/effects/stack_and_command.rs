//! Three Faceless Menace effects that reach past the battlefield:
//!
//! - Kadena's Silencer: "counter all abilities your opponents control" — every
//!   triggered or activated ability on the stack an opponent controls.
//! - Leadership Vacuum: "target player returns each commander they control
//!   from the battlefield to the command zone" (CR 903.9 — a move, not a
//!   death, so no dies trigger).
//! - Sudden Substitution: "exchange control of target noncreature spell and
//!   target creature. Then the spell's controller may choose new targets."

use crate::card::{CardId, Zone};
use crate::effect::{Duration, Effect, PlayerRef, Selector, ZoneDest};
use crate::game::effects::EffectContext;
use crate::game::types::{GameEvent, StackItem, Target};
use crate::game::{GameError, GameState};

impl GameState {
    /// `Effect::CounterAllAbilitiesOf`.
    /// "Spells and abilities can't be countered" is on the battlefield
    /// (Spider-Punk): no counter path removes an ability from the stack.
    pub(crate) fn abilities_uncounterable(&self) -> bool {
        self.battlefield.iter().any(|c| {
            self.live_statics(c)
                .iter()
                .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::SpellsAndAbilitiesCantBeCountered))
        })
    }

    pub(super) fn counter_all_abilities_of(
        &mut self,
        who: &PlayerRef,
        ctx: &EffectContext,
    ) -> Result<(), GameError> {
        if self.abilities_uncounterable() {
            return Ok(());
        }
        let seats = self.resolve_players(who, ctx);
        self.counter_stack_abilities_where(|si| matches!(si, StackItem::Trigger { controller, .. } if seats.contains(controller)));
        Ok(())
    }

    /// `Effect::CounterOpponentsSpellsAndAbilities` (Glen Elendra's Answer):
    /// counter every spell and every ability on the stack an opponent of the
    /// controller controls (CR 701.6a), then create `token` once per object
    /// countered. An uncounterable spell stays, and nothing is countered
    /// while "spells and abilities can't be countered" is on the battlefield.
    pub(super) fn counter_opponents_spells_and_abilities(
        &mut self,
        token: &std::sync::Arc<crate::card::TokenDefinition>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        if self.abilities_uncounterable() {
            return Ok(());
        }
        let me = ctx.controller;
        let opposing: Vec<bool> = (0..self.players.len()).map(|s| !self.same_team(s, me)).collect();
        let opponent = |seat: usize| opposing.get(seat).copied().unwrap_or(false);
        let mut countered =
            self.counter_stack_abilities_where(|si| matches!(si, StackItem::Trigger { controller, .. } if opponent(*controller))) as i32;
        let spells: Vec<usize> = self
            .stack
            .iter()
            .enumerate()
            .filter(|(_, si)| {
                matches!(si, StackItem::Spell { card, caster, uncounterable, x_value, .. }
                    if opponent(*caster) && Some(card.id) != ctx.source && !self.counter_proof(card, *caster, *uncounterable, *x_value, ctx))
            })
            .map(|(i, _)| i)
            .collect();
        for pos in spells.into_iter().rev() {
            if let StackItem::Spell { card, mana_spent, caster, x_value, .. } = self.lift_stack_item(pos) {
                self.countered_spell_mana_spent = mana_spent;
                self.countered_spell_controller = Some(caster);
                self.countered_spell_mana_value = Self::spell_mana_value(&card, x_value);
                self.countered_spell_off_stack(*card, me, events);
                countered += 1;
            }
        }
        if countered > 0 {
            self.run_effect(
                &Effect::CreateToken {
                    who: PlayerRef::You,
                    count: crate::effect::Value::Const(countered),
                    definition: token.clone(),
                },
                ctx,
                events,
            )?;
        }
        Ok(())
    }

    /// `Effect::ReturnCommandersToCommandZone`.
    pub(super) fn return_commanders_to_command_zone(
        &mut self,
        who: &PlayerRef,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(seat) = self.resolve_player(who, ctx) else { return Ok(()) };
        let commanders: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == seat && self.players.iter().any(|pl| pl.commanders.contains(&c.id)))
            .map(|c| c.id)
            .collect();
        for id in commanders {
            self.move_card_to(id, &ZoneDest::Command, ctx, events);
        }
        Ok(())
    }

    /// `Effect::ExchangeSpellAndCreatureControl`.
    pub(super) fn exchange_spell_and_creature_control(
        &mut self,
        a: &Selector,
        b: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let first = |g: &Self, s: &Selector| g.resolve_selector(s, ctx).into_iter().find_map(|e| e.as_card_id());
        let (Some(spell), creature) = (first(self, a), first(self, b)) else {
            return Ok(());
        };
        let Some(spell_ctrl) = self.stack.iter().find_map(|si| match si {
            StackItem::Spell { card, caster, .. } if card.id == spell => Some(*caster),
            _ => None,
        }) else {
            return Ok(());
        };
        // No exchange, but the spell's controller may choose its new targets all the same (the ruling).
        let creature_ctrl = match creature.and_then(|id| self.battlefield_find(id)).map(|c| c.controller) {
            Some(seat) if seat != spell_ctrl => seat,
            _ => {
                let c = EffectContext { targets: vec![Target::Permanent(spell)], controller: spell_ctrl, ..ctx.clone() };
                return self.run_effect(&Effect::ChooseNewTargetsForSpell { what: Selector::Target(0) }, &c, events);
            }
        };
        let Some(creature) = creature else { return Ok(()) };
        for si in self.stack.iter_mut() {
            if let StackItem::Spell { card, caster, .. } = si
                && card.id == spell
            {
                *caster = creature_ctrl;
                card.controller = creature_ctrl;
            }
        }
        let c = EffectContext { targets: vec![Target::Permanent(creature)], ..ctx.clone() };
        self.run_effect(
            &Effect::GainControl {
                what: Selector::Target(0),
                to: Some(PlayerRef::Seat(spell_ctrl)),
                duration: Duration::Permanent,
            },
            &c,
            events,
        )?;
        // The spell's new controller may choose new targets (CR 115.7d).
        let c = EffectContext { targets: vec![Target::Permanent(spell)], controller: creature_ctrl, ..ctx.clone() };
        if self.find_card_zone(spell) == Some(Zone::Stack) {
            self.run_effect(&Effect::ChooseNewTargetsForSpell { what: Selector::Target(0) }, &c, events)?;
        }
        Ok(())
    }
}
