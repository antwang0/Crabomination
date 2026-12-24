//! CR 615 — "If a spell you control would deal damage to an opponent, prevent
//! that damage and create a token for each 1 prevented" (Hostility), and the
//! "whenever a source you control deals damage" listeners a resolving spell
//! reaches (The Red Terror, Ghyrson Starn) — and anyone's "whenever a [red]
//! creature or spell deals damage" (Justice).

use crate::card::CardId;
use crate::effect::{Effect, PlayerRef, StaticEffect, Value};
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::GameEvent;

impl GameState {
    /// Prevent `amount` damage the resolving spell `source` would deal to
    /// `victim` when an opponent of `victim` who controls that spell holds a
    /// `SpellDamageToOpponentsBecomesTokens` permanent, minting its tokens.
    /// Returns `true` when the damage was prevented.
    pub(crate) fn spell_damage_becomes_tokens(
        &mut self,
        source: Option<CardId>,
        victim: usize,
        amount: u32,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        if amount == 0 || self.prevention_off() {
            return false;
        }
        let (Some(src), Some(caster)) = (source, self.resolving_spell_caster) else { return false };
        if self.scratch.resolving_source.as_ref().is_none_or(|(id, ..)| *id != src)
            || !self.opponents_of(caster).contains(&victim)
        {
            return false;
        }
        let Some((holder, token)) = self.battlefield.iter().filter(|c| c.controller == caster).find_map(|c| {
            self.live_statics(c).iter().find_map(|sa| match &sa.effect {
                StaticEffect::SpellDamageToOpponentsBecomesTokens { token } => Some((c.id, token.clone())),
                _ => None,
            })
        }) else {
            return false;
        };
        let ctx = EffectContext::for_ability(holder, caster, None);
        let _ = self.run_effect(
            &Effect::CreateToken { who: PlayerRef::You, count: Value::Const(amount as i32), definition: token },
            &ctx,
            events,
        );
        true
    }

    /// "Whenever a [source] you control deals damage" (`YourControl` scope on
    /// `DealsDamage` / `DealsDamageToPlayer` / `DealsDamageToCreature`) for a
    /// RESOLVING SPELL source — the combat dispatcher only walks for a
    /// permanent, so a burn spell was never seen. Each delivery is its own
    /// batch, as a permanent's non-combat damage is.
    pub(crate) fn fire_spell_damage_listeners(&mut self, src: CardId, to: crate::game::types::Target, amount: u32) {
        use crate::effect::{EventKind, EventScope};
        use crate::game::types::Target;
        if amount == 0 || self.battlefield_find(src).is_some() {
            return;
        }
        let Some(caster) = self.scratch.resolving_source.as_ref().and_then(|(id, c, ..)| (*id == src).then_some(*c)) else {
            return;
        };
        let specific = match to {
            Target::Player(_) => EventKind::DealsDamageToPlayer,
            Target::Permanent(_) => EventKind::DealsDamageToCreature,
        };
        let to_creature = match to {
            Target::Permanent(id) => self.battlefield_find(id).is_some_and(|c| self.computed_is_creature(c)),
            Target::Player(_) => true,
        };
        let stripped = self.stripped_permanents();
        let mut fires: Vec<(CardId, Effect, bool)> = Vec::new();
        for c in self.battlefield.iter().filter(|c| c.controller == caster && !stripped.contains(&c.id)) {
            for ta in &c.definition.triggered_abilities {
                if ta.event.scope != EventScope::YourControl {
                    continue;
                }
                let kind_ok = ta.event.kind == EventKind::DealsDamage || (ta.event.kind == specific && to_creature);
                if !kind_ok {
                    continue;
                }
                let mut ctx = EffectContext::for_trigger(c.id, caster, Some(to.clone()), 0);
                ctx.trigger_source = Some(crate::game::effects::EntityRef::Card(src));
                ctx.event_amount = amount;
                if ta.event.filter.as_ref().is_none_or(|f| self.evaluate_predicate(f, &ctx)) {
                    fires.push((c.id, ta.effect.clone(), ta.event.once_per_batch));
                }
            }
        }
        // "Whenever a red creature or spell deals damage" (Justice): an
        // `AnyPlayer` `DealsDamage` listener on anyone's permanent, its
        // `dealer_filter` read off the spell. One trigger per spell, its
        // amount the spell's total (2004-10-04 ruling) — a later recipient
        // adds to the fire already on the stack.
        let mut any: Vec<(CardId, usize, Effect, Option<crate::card::SelectionRequirement>)> = Vec::new();
        for c in self.battlefield.iter().filter(|c| !stripped.contains(&c.id)) {
            for ta in &c.definition.triggered_abilities {
                if ta.event.scope == EventScope::AnyPlayer && ta.event.kind == EventKind::DealsDamage {
                    any.push((c.id, c.controller, ta.effect.clone(), ta.event.dealer_filter.clone()));
                }
            }
        }
        // The resolving spell is in no zone (CR 608.2): read it off the
        // resolution's snapshot.
        let spell = if any.is_empty() {
            None
        } else {
            self.find_card_anywhere(src).cloned().or_else(|| {
                self.scratch
                    .resolving_spell_snapshot
                    .as_ref()
                    .filter(|r| r.card_id == src)
                    .map(|r| crate::card::CardInstance::new(src, r.definition.clone(), caster))
            })
        };
        any.retain(|(_, _, _, f)| {
            f.as_ref().is_none_or(|f| spell.as_ref().is_some_and(|sp| self.evaluate_requirement_on_card(f, sp, caster)))
        });
        for (listener, ctrl, effect, _) in any {
            if self.add_to_spell_fires(listener, src, amount) {
                continue;
            }
            for effect in std::iter::repeat_n(effect, self.trigger_fires(ctrl, listener)) {
                self.push_stack(
                    crate::game::TriggerPush::new(listener, ctrl, effect)
                        .trigger_source(Some(crate::game::effects::EntityRef::Card(src)))
                        .event_amount(amount)
                        .build(),
                );
            }
        }
        for (listener, effect, once_per_batch) in fires {
            // CR 603.2c — one spell's simultaneous damage is one event: a
            // "whenever a source you control deals damage" listener (The Red
            // Terror, Matoc) fires once per spell; later recipients add.
            if once_per_batch && self.add_to_spell_fires(listener, src, amount) {
                continue;
            }
            for effect in std::iter::repeat_n(effect, self.trigger_fires(caster, listener)) {
                self.push_stack(
                    crate::game::TriggerPush::new(listener, caster, effect)
                        .target(Some(to.clone()))
                        .target_bound(true)
                        .trigger_source(Some(crate::game::effects::EntityRef::Card(src)))
                        .trigger_player(match to {
                            Target::Player(p) => Some(p),
                            Target::Permanent(_) => None,
                        })
                        .event_amount(amount)
                        .build(),
                );
            }
        }
    }

    /// A later recipient of spell `src`'s damage joins `listener`'s fires already
    /// on the stack for it; false when there are none.
    fn add_to_spell_fires(&mut self, listener: CardId, src: CardId, amount: u32) -> bool {
        let mut any = false;
        for si in self.stack.iter_mut() {
            if let crate::game::types::StackItem::Trigger { source, trigger_source, event_amount, .. } = si
                && *source == listener
                && *trigger_source == Some(crate::game::effects::EntityRef::Card(src))
            {
                *event_amount += amount;
                any = true;
            }
        }
        any
    }
}
