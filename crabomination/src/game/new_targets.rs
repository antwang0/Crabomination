//! CR 115.7 / 707.10c / 603.3d — an object or player a spell or ability comes
//! to name (a target change, a copy's target, a triggered ability's target as
//! it goes on the stack) "becomes the target" of it: ward (CR 702.21a), the
//! Glasskite counter and `BecameTarget` listeners hear it, as they hear a
//! cast's or an activation's announcement.

use super::{CardId, GameEvent, GameState, StackItem, Target};

impl GameState {
    /// The targets stack item `idx` names that `before` didn't, with its
    /// controller and the id ward names it by.
    fn fresh_targets(&self, idx: usize, before: &[Target]) -> Option<(usize, CardId, Vec<Target>)> {
        let (controller, by, targets) = match self.stack.get(idx)? {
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
        (!fresh.is_empty()).then_some((controller, by, fresh))
    }

    /// `BecameTarget` for each battlefield permanent and player in `fresh`.
    fn became_target_events(&self, controller: usize, by: CardId, fresh: &[Target]) -> Vec<GameEvent> {
        fresh
            .iter()
            .filter_map(|t| match t {
                Target::Permanent(id) if self.battlefield_find(*id).is_some() => {
                    Some(GameEvent::BecameTarget { target: *id, caster: controller, by: Some(by) })
                }
                Target::Player(p) => Some(GameEvent::PlayerBecameTarget { player: *p, caster: controller, by: Some(by) }),
                _ => None,
            })
            .collect()
    }

    /// Announce the targets stack item `idx` names now that `before` didn't
    /// (empty for a copy just pushed). Ward and the first-targeting counter go
    /// on the stack now; `BecameTarget` events join `events`.
    pub(crate) fn announce_new_targets(&mut self, idx: usize, before: &[Target], events: &mut Vec<GameEvent>) {
        let Some((controller, by, fresh)) = self.fresh_targets(idx, before) else { return };
        events.extend(self.became_target_events(controller, by, &fresh));
        self.push_ward_triggers_for_targets(controller, by, &fresh);
    }

    /// Push `item` and announce every target it names (a copy). Nothing is
    /// announced when the push is refused (a departed controller's trigger,
    /// CR 800.4a).
    pub(crate) fn push_stack_announced(&mut self, item: StackItem, events: &mut Vec<GameEvent>) {
        let before = self.stack.len();
        self.push_stack(item);
        if self.stack.len() > before {
            self.announce_new_targets(before, &[], events);
        }
    }

    /// CR 603.3d — push a triggered ability whose targets were just chosen and
    /// announce the ones it declares (`Effect::requires_target`; a bound "that
    /// creature" slot is not a target), as `push_pending_trigger_full` does:
    /// Grip of Chaos's reroll, listeners heard in place, then ward on top.
    /// Every dispatcher that pushes a trigger with picked targets past that
    /// path uses this.
    pub(crate) fn push_trigger_announced(&mut self, item: StackItem) {
        let declares = matches!(&item, StackItem::Trigger { effect, target, additional_targets, target_bound: false, .. }
            if (target.is_some() || !additional_targets.is_empty()) && effect.requires_target());
        let before = self.stack.len();
        self.push_stack(item);
        if !declares || self.stack.len() == before {
            return;
        }
        // Grip of Chaos rerolls a single target as it goes on the stack.
        self.randomize_single_target_on_stack();
        let Some((controller, by, fresh)) = self.fresh_targets(before, &[]) else { return };
        // CR 601.2c / 603.3d — one "chose targets" event (Psychic Battle), then
        // the per-object `BecameTarget`s.
        let mut became = vec![GameEvent::ChoseTargets { chooser: controller, object: by }];
        became.extend(self.became_target_events(controller, by, &fresh));
        self.hear_targeting(became);
        self.push_ward_triggers_for_targets(controller, by, &fresh);
    }

    /// CR 603.3b — dispatch a targeting announcement's events in place for the
    /// ordinary chain; past the depth, queued, so two Scalelord Reckoners
    /// aiming at each other's Dragons grow the stack one dispatch at a time
    /// instead of recursing until the thread's stack overflows (four-seat pod,
    /// decks 97-100, seed 33097 game 19).
    ///
    /// Past the stack's item bound nothing more is heard: a Mirrorweave'd
    /// board of Reckoners fans out by every Dragon its controller has at each
    /// level (k^depth pushes inside one action — a 7-seat pod's loop probe ran
    /// for 30 minutes, `--seats 7 --seed 29830 --first 358`), and the game
    /// ends as a `BoardCap` at the next check anyway.
    pub(crate) fn hear_targeting(&mut self, became: Vec<GameEvent>) {
        if became.is_empty() || self.stack.len() >= crate::recommend::MAX_STACK_ITEMS {
            return;
        }
        if self.scratch.target_trigger_depth >= Self::TARGET_TRIGGER_DEPTH {
            self.scratch.pending_cost_events.extend(became);
        } else {
            self.scratch.target_trigger_depth += 1;
            // CR 603.10 — the rest of the batch still reads what died in it, and
            // this dispatch would end by clearing that: Stalking Vengeance's
            // second death, or a Bear swept away beside a Judith.
            let batch = std::mem::take(&mut self.died_card_snapshots);
            self.dispatch_triggers_for_events(&became);
            for (id, snap) in batch.iter() {
                self.died_card_snapshots.insert(*id, snap.clone());
            }
            self.scratch.target_trigger_depth -= 1;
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
