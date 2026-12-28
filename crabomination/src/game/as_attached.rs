//! "As this becomes attached to a creature, choose a color" (Sanctuary
//! Blade). Every attach path reports `AttachmentMoved` (a cast Aura's
//! `AuraAttached`), and the dispatch funnel makes the choice before any
//! trigger from the batch goes on the stack, so no priority window opens
//! between attach and choice, as an "as" replacement requires.

use super::{GameState, TempCopy};
use crate::card::{CardId, CardInstance};
use super::types::GameEvent;
use crate::effect::{Effect, StaticEffect};
use crate::game::effects::EffectContext;

/// Is `c`, on the battlefield, an Aura? One by its printing, or a bestowed creature card (CR 702.103b).
pub(crate) fn is_aura_now(c: &CardInstance) -> bool {
    c.definition.is_aura() || c.bestowed
}

/// A creature card that is no creature just now by what became of it: bestowed (CR 702.103b), attached with reconfigure (CR 702.151b),
/// impending (CR 702.176a). For a read made while the layers that say so are being gathered.
pub(crate) fn set_aside_as_creature(c: &CardInstance) -> bool {
    use crate::card::{CounterType, Keyword};
    c.bestowed
        || c.attached_to.is_some() && c.definition.has_reconfigure().is_some()
        || c.counter_count(CounterType::Time) > 0 && c.definition.keywords.iter().any(|k| matches!(k, Keyword::Impending(_)))
}

impl GameState {
    /// Does `attachment` make an "as attached" choice ([`apply_as_attached_choices`](Self::apply_as_attached_choices))?
    pub(crate) fn makes_as_attached_choice(&self, attachment: CardId) -> bool {
        self.battlefield_find(attachment).is_some_and(|c| {
            self.live_statics(c).iter().any(|sa| {
                matches!(
                    sa.effect,
                    StaticEffect::AttachedIsCopyOfChosen
                        | StaticEffect::AttachedIsCopyOfCraftCard
                        | StaticEffect::AttachedTakesChosenNameAndType
                        | StaticEffect::AttachedIsNamed { .. }
                        | StaticEffect::ChooseColorAsAttached
                )
            })
        })
    }

    /// The name a `StaticEffect::AttachedIsNamed` on `attachment` prints.
    fn attached_fixed_name(&self, attachment: CardId) -> Option<&'static str> {
        let c = self.battlefield_find(attachment)?;
        self.live_statics(c).iter().find_map(|sa| match sa.effect {
            StaticEffect::AttachedIsNamed { name } => Some(name),
            _ => None,
        })
    }

    /// An `AuraAttached` for each Aura an `AttachmentMoved` put on a permanent.
    pub(crate) fn moved_aura_events(&self, events: &[GameEvent]) -> Vec<GameEvent> {
        events
            .iter()
            .filter_map(|e| match *e {
                GameEvent::AttachmentMoved { attachment, attached_to: Some(host) }
                    if self.battlefield_find(attachment).is_some_and(|c| is_aura_now(c)) =>
                {
                    Some(GameEvent::AuraAttached { aura: attachment, attached_to: host })
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn apply_as_attached_choices(&mut self, events: &[GameEvent]) {
        for ev in events {
            // A cast Aura reports `AuraAttached` instead (the resolution's own
            // attach, `stack.rs`); only the copy reads it.
            if let GameEvent::AuraAttached { aura, attached_to } = *ev {
                if let Some(name) = self.attached_fixed_name(aura) {
                    self.rename_attached_host_to(aura, attached_to, Some(name));
                }
                if self.battlefield_find(aura).is_some_and(|c| {
                    self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::AttachedIsCopyOfChosen))
                }) {
                    self.copy_chosen_onto_host(aura, attached_to);
                }
                continue;
            }
            let GameEvent::AttachmentMoved { attachment, attached_to: Some(host) } = *ev else { continue };
            let Some(c) = self.battlefield_find(attachment) else { continue };
            if self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::AttachedTakesChosenNameAndType)) {
                self.rename_attached_host(attachment, host);
                continue;
            }
            if let Some(name) = self.attached_fixed_name(attachment) {
                self.rename_attached_host_to(attachment, host, Some(name));
                continue;
            }
            if self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::AttachedIsCopyOfChosen)) {
                self.copy_chosen_onto_host(attachment, host);
                continue;
            }
            if self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::AttachedIsCopyOfCraftCard)) {
                self.copy_craft_card_onto_host(attachment, c.controller, host);
                continue;
            }
            let chooses = self.live_statics(c)
                .iter()
                .any(|sa| matches!(sa.effect, StaticEffect::ChooseColorAsAttached));
            if !chooses {
                continue;
            }
            let ctx = EffectContext::for_ability(attachment, c.controller, None);
            let _ = self.resolve_as_enters_driven(&Effect::ChooseColorForSelf, &ctx);
        }
    }

    /// `StaticEffect::AttachedIsCopyOfCraftCard`: a fresh choice at each attachment (Dinosaur
    /// Headdress's rulings), the card as printed (CR 707.2). With none left in exile the host
    /// stays itself.
    fn copy_craft_card_onto_host(&mut self, equipment: CardId, controller: usize, host: CardId) {
        use crate::decision::{Decision, DecisionAnswer, PickValue};
        let mut cards: Vec<&crate::card::CardInstance> = self
            .exile
            .iter()
            .filter(|c| c.exiled_with == Some(equipment) && !c.is_token && self.computed_is_creature(c))
            .collect();
        cards.sort_by_key(|c| (std::cmp::Reverse(c.definition.cost.cmc()), c.id));
        let candidates: Vec<(CardId, String)> =
            cards.iter().map(|c| (c.id, c.definition.name.to_string())).collect();
        retain_cold!(self.attached_copy_models, |(a, _)| *a != equipment);
        let Some(&(best, _)) = candidates.first() else { return };
        let decision = Decision::ChooseCards {
            source: equipment,
            prompt: "Choose the card the equipped creature copies".into(),
            candidates: candidates.clone(),
            min: 1,
            max: 1,
            eligible: None,
            value: PickValue::Gain,
        };
        let pick = match self.as_enters_answer(controller, &decision) {
            DecisionAnswer::Cards(v) => v.into_iter().find(|id| candidates.iter().any(|(c, _)| c == id)),
            _ => None,
        }
        .unwrap_or(best);
        if let Some(model) = self.exile.iter().find(|c| c.id == pick).map(|c| c.definition.arc()) {
            self.attached_copy_models.push((equipment, model));
            self.copy_chosen_onto_host(equipment, host);
        }
    }

    /// `StaticEffect::AttachedIsCopyOfChosen` (Metamorphic Alteration): `host`
    /// becomes a copy of the model the Aura locked when its copy first applied
    /// (CR 707.2; its rulings), for as long as the Aura stays attached to it.
    fn copy_chosen_onto_host(&mut self, aura: CardId, host: CardId) {
        let model = match self.attached_copy_models.iter().find(|(a, _)| *a == aura) {
            Some((_, d)) => d.clone(),
            None => {
                let Some(chosen) = self.battlefield_find(aura).and_then(|c| c.chosen_permanent) else { return };
                let Some(d) = self.battlefield_find(chosen).map(|c| c.copiable_definition()) else { return };
                self.attached_copy_models.push((aura, d.clone()));
                d
            }
        };
        // A re-attach to the same host replaces the earlier copy.
        self.revert_temporary_copies_where(|tc| tc.card == host && tc.source == Some(aura));
        let Some(h) = self.battlefield.find_by_id_mut(host) else { return };
        let original = h.own_definition();
        h.set_definition(model);
        self.temporary_copies.push(TempCopy { in_pile: false,
            card: host,
            original_name: original.name.to_string(),
            original: Some(original),
            duration: crate::effect::Duration::WhileSourceAttached,
            source: Some(aura),
            shapeshifter: false,
            until_turn_of: None,
        });
    }
}
