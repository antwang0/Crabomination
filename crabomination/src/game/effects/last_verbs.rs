//! One card's verb each: Null Chamber's two names, Cyclopean Tomb's drained mires, Mirror-Shield
//! Hoplite's copied backup.

use super::{EffectContext, EntityRef, rank_names_by_frequency};
use crate::card::{CardId, CounterType, SelectionRequirement as R};
use crate::decision::{Decision, DecisionAnswer, PickValue};
use crate::effect::{DelayedTriggerKind, Effect, Selector, Value};
use crate::game::GameState;
use crate::game::layers::{AffectedPermanents, EffectDuration};
use crate::game::types::{GameError, GameEvent, StackItem, Target};

/// Does `filter` ask for what "that player" controls?
pub(super) fn names_that_player(filter: &R) -> bool {
    match filter {
        R::ControlledByTriggerPlayer | R::ProtectedByTriggerPlayer => true,
        R::And(a, b) | R::Or(a, b) => names_that_player(a) || names_that_player(b),
        _ => false,
    }
}

impl GameState {
    /// `Effect::NameCardsWithAnOpponent` (CR 201.4). The headless pick is what the other player
    /// would least like to lose: a commander, else the commonest card of theirs in sight.
    pub(super) fn name_cards_with_an_opponent(&mut self, ctx: &EffectContext) -> Result<(), GameError> {
        let Some(source) = ctx.source else { return Ok(()) };
        let me = ctx.controller;
        let Some(foe) = self.name_opponent(me, source, "Choose an opponent to name a card with you") else {
            return Ok(());
        };
        let first = self.name_a_nonbasic(me, foe, source);
        let second = self.name_a_nonbasic(foe, me, source);
        if let Some(c) = self.source_choices_mut(source) {
            c.named_card = first;
            c.named_card_2 = second;
        }
        Ok(())
    }

    fn name_a_nonbasic(&mut self, namer: usize, against: usize, source: CardId) -> Option<String> {
        let rival = &self.players[against];
        let commanders =
            rival.commanders.iter().filter_map(|id| self.find_card_anywhere(*id)).map(|c| c.definition.name);
        let mut suggestions: Vec<String> = commanders.map(str::to_string).collect();
        let seen = self
            .battlefield
            .iter()
            .filter(|c| c.controller == against && !c.face_down && !c.is_token)
            .chain(rival.graveyard.iter())
            .filter(|c| !c.definition.is_basic())
            .map(|c| c.definition.name);
        suggestions.extend(rank_names_by_frequency(seen));
        let decision = Decision::NameCard {
            source,
            source_name: self.find_card_anywhere(source).map_or("", |c| c.definition.name).to_string(),
            suggestions,
            restriction: Some("card other than a basic land".into()),
        };
        let DecisionAnswer::NamedCard(name) = self.ask_entering(namer, &decision) else { return None };
        let basic = crate::card_registry::lookup_by_name(&name).is_some_and(|d| d.is_basic());
        (!name.is_empty() && !basic).then_some(name)
    }

    /// `Effect::DrainMireCounters`. The lands this source marked are the ones it still makes Swamps:
    /// that effect lasts exactly as long as the counter does.
    pub(super) fn drain_mire_counters(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let source = ctx.source.unwrap_or(CardId(0));
        let mires = EffectDuration::WhileHasCounter(CounterType::Mire);
        let mut lands: Vec<CardId> = Vec::new();
        for e in self.continuous_effects.iter().filter(|e| e.source == source && e.duration == mires) {
            if let AffectedPermanents::Specific(ids) = &e.affected {
                for id in ids.iter() {
                    if !lands.contains(id) && self.battlefield_find(*id).is_some() {
                        lands.push(*id);
                    }
                }
            }
        }
        if lands.is_empty() {
            return Ok(());
        }
        // Unasked: a land of its own first.
        lands.sort_by_key(|id| self.battlefield_find(*id).is_none_or(|c| c.controller != ctx.controller));
        let named = lands
            .iter()
            .filter_map(|id| self.battlefield_find(*id))
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect();
        let Some(picked) = self.ask_seat_cards_logged(
            &mut 0,
            ctx.controller,
            "Remove all mire counters from a land".into(),
            source,
            named,
            1,
            1,
            PickValue::Gain,
            effect,
            lands[..1].to_vec(),
        ) else {
            return Ok(());
        };
        self.clear_answer_log();
        let land = || Selector::ExactObjects(picked.clone());
        let mut steps = vec![Effect::RemoveCounter {
            what: land(),
            kind: CounterType::Mire,
            amount: Value::CountersOn { what: std::sync::Arc::new(land()), kind: CounterType::Mire },
        }];
        if lands.len() > 1 {
            steps.push(Effect::DelayUntil {
                kind: DelayedTriggerKind::YourNextUpkeep,
                body: Box::new(Effect::DrainMireCounters),
            });
        }
        self.run_effect(&Effect::Seq(steps), ctx, events)
    }

    /// `Effect::PlayFromOutsideThisTurn`.
    pub(super) fn play_from_outside_this_turn(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let cards: Vec<(CardId, String)> =
            self.players[me].sideboard.iter().map(|c| (c.id, c.definition.name.to_string())).collect();
        let Some(&(first, _)) = cards.first() else { return Ok(()) };
        let Some(picked) = self.ask_seat_cards_logged(
            &mut 0,
            me,
            "Choose a card from outside the game to play this turn".into(),
            ctx.source.unwrap_or(CardId(0)),
            cards,
            0,
            1,
            PickValue::Gain,
            effect,
            vec![first],
        ) else {
            return Ok(());
        };
        self.clear_answer_log();
        let Some(card) = picked.first().and_then(|id| Self::take_card(&mut self.players[me].sideboard, *id)) else {
            return Ok(());
        };
        let id = card.id;
        self.exile.push(card);
        let grant = Effect::GrantMayPlay {
            what: Selector::ExactObjects(vec![id]),
            duration: crate::card::MayPlayDuration::EndOfThisTurn,
            to_owner: false,
            exile_after: false,
            pay_own_cost: true,
            any_color: false,
        };
        self.run_effect(&grant, ctx, events)
    }

    /// `Effect::CopyBackupAbilityOn`.
    pub(super) fn copy_backup_ability_on(
        &mut self,
        what: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(id) = self.resolve_selector(what, ctx).iter().find_map(EntityRef::as_permanent_id) else {
            return Ok(());
        };
        let aimed = Some(Target::Permanent(id));
        let ability = self.stack.iter().rev().find_map(|si| match si {
            StackItem::Trigger { ability_id, effect, target, activated: false, .. }
                if *target == aimed && effect.is_backup() =>
            {
                Some(CardId(*ability_id))
            }
            _ => None,
        });
        let Some(ability) = ability else { return Ok(()) };
        let copy = Effect::CopyAbility { what: Selector::ExactObjects(vec![ability]), times: Value::ONE };
        self.run_effect(&copy, ctx, events)
    }

    /// CR 702.165a — is a backup ability of `source` on the stack aimed at `target`?
    pub(super) fn backup_from_targets(&self, source: CardId, target: CardId) -> bool {
        // The shape alone is also a constellation trigger's (Eutropia).
        let printed = |c: &crate::card::CardInstance| c.definition.triggered_abilities.iter().any(|t| t.is_backup());
        self.find_card_anywhere(source).is_none_or(printed) && self.stack.iter().any(|si| {
            matches!(si, StackItem::Trigger { source: s, effect, target: Some(Target::Permanent(t)), activated: false, .. }
                if *s == source && *t == target && effect.is_backup())
        })
    }
}
