//! Whom the removal on top of the stack will take: what a headless seat feeds to a cost first, and what its bot
//! answers from the battlefield (`server/answer_ability.rs`).

use super::GameState;
use super::types::{StackItem, Target};
use crate::card::{CardId, CardType};
use crate::effect::{Effect, Selector, Value, ZoneDest};

/// Is the permanent an effect names by a target slot gone for good (or stolen) once `e` resolves? Its damage, if that is how.
fn takes(e: &Effect) -> Option<Option<i32>> {
    let targeted = |w: &Selector| matches!(w, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. });
    match e {
        Effect::Destroy { what } | Effect::DestroyNoRegen { what } | Effect::Exile { what } | Effect::GainControl { what, .. }
            if targeted(what) =>
        {
            Some(None)
        }
        Effect::Move { what, to: ZoneDest::Exile | ZoneDest::Graveyard | ZoneDest::Library { .. } } if targeted(what) => Some(None),
        Effect::DealDamage { to, amount: Value::Const(n) } if targeted(to) => Some(Some(*n)),
        Effect::Seq(v) => v.iter().find_map(takes),
        Effect::ApplyToTargets { effect, .. } => takes(effect),
        _ => None,
    }
}

impl GameState {
    /// `seat`'s permanent an opponent's spell or ability on top of the stack destroys, exiles, steals, tucks or deals
    /// lethal damage to.
    pub(crate) fn stack_victim(&self, seat: usize) -> Option<CardId> {
        let (effect, target, owner) = match self.stack.last()? {
            StackItem::Spell { card, target, caster, .. } => (&card.definition.effect, target.as_ref(), *caster),
            StackItem::Trigger { effect, target, controller, .. } => (&**effect, target.as_ref(), *controller),
        };
        let Some(Target::Permanent(id)) = target else { return None };
        if self.same_team(owner, seat) {
            return None;
        }
        let victim = self.battlefield_find(*id).filter(|c| c.controller == seat)?;
        let dies = match takes(effect)? {
            None => true,
            Some(damage) => self.computed_permanent(*id).is_some_and(|cp| {
                cp.card_types().contains(&CardType::Creature) && damage >= cp.toughness - victim.damage as i32
            }),
        };
        dies.then_some(*id)
    }
}
