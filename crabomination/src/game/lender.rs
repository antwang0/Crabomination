//! Which Equipment or Aura an ability it lends belongs to (CR 702.6e, "equipped creature has
//! '…, sacrifice this Equipment: …'"): the ability is the host's, and names the one that lent it.

use super::GameState;
use super::types::StackItem;
use crate::card::{CardId, CardInstance};
use crate::effect::{ActivatedAbility, Effect};

/// The effects of every ability `c` lends its host.
fn lent_effects(c: &CardInstance) -> Vec<&Effect> {
    let Some(b) = c.definition.equipped_bonus.as_ref() else { return vec![] };
    let conditional = b.conditional.iter().flat_map(|r| &r.activated_abilities);
    b.activated_abilities.iter().chain(conditional).map(|a| &a.effect).chain(b.triggered_abilities.iter().map(|t| &t.effect)).collect()
}

fn mentions_lender(e: &Effect) -> bool {
    format!("{e:?}").contains("AttachmentGranting")
}

/// `effect` with the unit selector `selector` read as the object `id`.
fn naming(effect: &Effect, selector: &str, id: CardId) -> Option<Effect> {
    fn name(v: &mut serde_json::Value, selector: &str, by: &serde_json::Value) {
        match v {
            serde_json::Value::String(s) if s == selector => *v = by.clone(),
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

    /// An Aura's or Equipment's own trigger that names `Selector::HostAsTriggered`: the host it has now.
    pub(super) fn pin_host_on_push(&self, item: &mut StackItem) {
        let StackItem::Trigger { source, effect, activated: false, .. } = item else { return };
        let Some(host) = self.source_or_last_known(*source).and_then(|c| c.attached_to) else { return };
        if format!("{effect:?}").contains("HostAsTriggered")
            && let Some(named) = naming(effect, "HostAsTriggered", host)
        {
            **effect = named;
        }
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
        if let Some(named) = lender.and_then(|c| naming(effect, "AttachmentGranting", c.id)) {
            **effect = named;
        }
    }
}
