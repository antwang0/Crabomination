//! CR 115.7 / 707.10c — an object or player a spell or ability comes to name
//! by a target change or as a copy's target "becomes the target" of it: ward
//! (CR 702.21a), the Glasskite counter and `BecameTarget` listeners hear it,
//! as they hear a cast's or an activation's announcement.

use super::{GameEvent, GameState, StackItem, Target};

impl GameState {
    /// Announce the targets stack item `idx` names now that `before` didn't
    /// (empty for a copy just pushed). Ward and the first-targeting counter go
    /// on the stack now; `BecameTarget` events join `events`.
    pub(crate) fn announce_new_targets(&mut self, idx: usize, before: &[Target], events: &mut Vec<GameEvent>) {
        let Some(item) = self.stack.get(idx) else { return };
        let (controller, by, targets) = match item {
            StackItem::Spell { card, caster, target, additional_targets, .. } => {
                (*caster, card.id, target.iter().chain(additional_targets.iter()))
            }
            StackItem::Trigger { source, controller, target, additional_targets, .. } => {
                (*controller, *source, target.iter().chain(additional_targets.iter()))
            }
        };
        let mut fresh: Vec<Target> = Vec::new();
        for t in targets {
            if !before.contains(t) && !fresh.contains(t) {
                fresh.push(t.clone());
            }
        }
        if fresh.is_empty() {
            return;
        }
        events.extend(fresh.iter().filter_map(|t| match t {
            Target::Permanent(id) if self.battlefield_find(*id).is_some() => {
                Some(GameEvent::BecameTarget { target: *id, caster: controller, by: Some(by) })
            }
            Target::Player(p) => Some(GameEvent::PlayerBecameTarget { player: *p, caster: controller, by: Some(by) }),
            _ => None,
        }));
        self.push_ward_triggers_for_targets(controller, by, &fresh);
    }

    /// Push `item` and announce every target it names (a copy, a reflexive
    /// trigger). Nothing is announced when the push is refused (a departed
    /// controller's trigger, CR 800.4a).
    pub(crate) fn push_stack_announced(&mut self, item: StackItem, events: &mut Vec<GameEvent>) {
        let before = self.stack.len();
        self.push_stack(item);
        if self.stack.len() > before {
            self.announce_new_targets(before, &[], events);
        }
    }

    /// The targets stack item `idx` names right now, for a later
    /// [`Self::announce_new_targets`].
    pub(crate) fn stack_targets_at(&self, idx: usize) -> Vec<Target> {
        match self.stack.get(idx) {
            Some(StackItem::Spell { target, additional_targets, .. } | StackItem::Trigger { target, additional_targets, .. }) => {
                target.iter().chain(additional_targets.iter()).cloned().collect()
            }
            None => Vec::new(),
        }
    }
}
