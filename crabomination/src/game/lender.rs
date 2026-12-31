//! Which Equipment or Aura an ability it lends belongs to (CR 702.6e, "equipped creature has
//! '…, sacrifice this Equipment: …'"): the ability is the host's, and names the one that lent it.

use super::GameState;
use super::types::StackItem;
use crate::card::{CardId, CardInstance};
use crate::effect::{ActivatedAbility, Effect, EventKind, EventScope, TriggeredAbility};

/// The effects of every ability `c` lends its host.
fn lent_effects(c: &CardInstance) -> Vec<&Effect> {
    let Some(b) = c.definition.equipped_bonus.as_ref() else { return vec![] };
    let conditional = b.conditional.iter().flat_map(|r| &r.activated_abilities);
    b.activated_abilities.iter().chain(conditional).map(|a| &a.effect).chain(b.triggered_abilities.iter().map(|t| &t.effect)).collect()
}

fn mentions_lender(e: &Effect) -> bool {
    format!("{e:?}").contains("AttachmentGranting")
}

/// `effect` with the selector `selector` (as it is written) read as the object `id`.
fn naming(effect: &Effect, selector: &serde_json::Value, id: CardId) -> Option<Effect> {
    fn name(v: &mut serde_json::Value, selector: &serde_json::Value, by: &serde_json::Value) {
        match v {
            v if v == selector => *v = by.clone(),
            serde_json::Value::Array(a) => a.iter_mut().for_each(|v| name(v, selector, by)),
            serde_json::Value::Object(o) => o.values_mut().for_each(|v| name(v, selector, by)),
            _ => {}
        }
    }
    let by = serde_json::to_value(crate::effect::Selector::ExactObjects(vec![id])).ok()?;
    let mut v = serde_json::to_value(effect).ok()?;
    name(&mut v, selector, &by);
    serde_json::from_value(v).ok()
}

impl GameState {
    /// The attachment lending `host` `ability`.
    pub(crate) fn granting_attachment(&self, host: CardId, ability: &ActivatedAbility) -> Option<CardId> {
        let lent = |c: &&CardInstance| {
            c.definition.equipped_bonus.as_ref().is_some_and(|b| {
                b.activated_abilities.contains(ability) || b.conditional.iter().any(|r| r.activated_abilities.contains(ability))
            })
        };
        let on_host = || self.battlefield.iter().filter(|c| c.attached_to == Some(host));
        on_host().find(lent).or_else(|| on_host().find(|c| c.definition.equipped_bonus.as_ref().is_some_and(|b| !b.activated_abilities.is_empty()))).map(|c| c.id)
    }

    /// An Aura's or Equipment's own trigger notes the host it has now, and names it where the body says
    /// `Selector::HostAsTriggered` (a step's "that creature").
    pub(super) fn pin_host_on_push(&self, item: &mut StackItem) {
        let StackItem::Trigger { source, effect, activated: false, host, .. } = item else { return };
        let Some(id) = self.source_or_last_known(*source).and_then(|c| c.attached_to) else { return };
        *host = self.source_or_last_known(id).map(|h| (id, h.battlefield_timestamp));
        if format!("{effect:?}").contains("HostAsTriggered")
            && let Some(named) = naming(effect, &"HostAsTriggered".into(), id)
        {
            **effect = named;
        }
    }

    /// The body of `source`'s trigger about its host ("whenever equipped creature attacks, it ..."), its attachment moved
    /// or its host gone since: "it" is still the creature that attacked. One that left and came back is another object
    /// (CR 400.7).
    pub(super) fn about_its_host_then(&self, source: CardId, (host, stamp): (CardId, u64), effect: Box<Effect>) -> Box<Effect> {
        let Some(c) = self.source_or_last_known(source) else { return effect };
        if c.attached_to == Some(host) || self.battlefield_find(host).is_some_and(|h| h.battlefield_timestamp != stamp) {
            return effect;
        }
        let own = c.definition.equipped_bonus.iter().filter(|b| b.triggers_on_equipment).flat_map(|b| &b.triggered_abilities);
        // Or about a step of its controller's ("at the beginning of the upkeep of enchanted creature's controller").
        let of_host = |t: &TriggeredAbility| {
            matches!(t.event.scope, EventScope::EnchantedBySource)
                || matches!(t.event.kind, EventKind::StepBegins(_))
                    && t.event.filter.as_ref().is_some_and(|f| format!("{f:?}").contains("AttachedTo(This)"))
        };
        let printed = c.definition.triggered_abilities.iter().filter(|t| of_host(t));
        if !own.chain(printed).any(|t| t.effect == *effect) {
            return effect;
        }
        naming(&effect, &serde_json::json!({ "AttachedTo": "This" }), host).map_or(effect, Box::new)
    }

    /// Says which attachment lending `item`'s source abilities this one is from, so it is found again once it has moved.
    pub(super) fn pin_lender_on_push(&self, item: &mut StackItem) {
        let StackItem::Trigger { source, effect, .. } = item else { return };
        let mut on_host = self.battlefield.iter().filter(|c| c.attached_to == Some(*source) && c.definition.equipped_bonus.is_some());
        let Some(a) = on_host.next() else { return };
        if !mentions_lender(effect) {
            return;
        }
        let all = || std::iter::once(a).chain(on_host.clone());
        // Two of a kind: the one no ability on the stack speaks for yet.
        let spoken = |c: &CardInstance| {
            self.stack.iter().any(|s| matches!(s, StackItem::Trigger { source: host, effect, .. }
                if host == source && format!("{effect:?}").contains(&format!("ExactObjects([{:?}])", c.id))))
        };
        let same = |c: &&CardInstance| lent_effects(c).contains(&&**effect);
        let lender = all()
            .filter(same)
            .find(|c| !spoken(c))
            .or_else(|| all().find(same))
            .or_else(|| all().find(|c| lent_effects(c).into_iter().any(mentions_lender)));
        if let Some(named) = lender.and_then(|c| naming(effect, &"AttachmentGranting".into(), c.id)) {
            **effect = named;
        }
    }
}
