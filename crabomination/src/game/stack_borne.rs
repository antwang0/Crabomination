//! An ability of a spell, "activated only if [it] is on the stack" (CR 113.6): Lightning Storm.

use super::types::{GameAction, StackItem};
use super::{GameError, GameEvent, GameState, TriggerPush};
use crate::card::CardId;
use crate::decision::PickValue;
use crate::effect::ActivatedAbility;

impl GameState {
    /// `card_id`'s ability `index` that `seat` may activate while it waits on the stack.
    fn stack_borne(&self, seat: usize, card_id: CardId, index: usize) -> Option<&ActivatedAbility> {
        self.stack.iter().find_map(|item| match item {
            StackItem::Spell { card, caster, .. } if card.id == card_id && !card.face_down => card
                .definition
                .activated_abilities
                .get(index)
                .filter(|a| (a.any_player || *caster == seat) && !a.from_graveyard && !a.from_hand && a.discard_cost.is_some())
                .filter(|_| card.definition.is_instant() || card.definition.is_sorcery()),
            _ => None,
        })
    }

    /// The cards in `seat`'s hand that pay "discard a [filter] card", the one worth least first.
    fn stack_borne_fodder(&self, seat: usize, ability: &ActivatedAbility) -> Vec<CardId> {
        let Some((filter, _)) = &ability.discard_cost else { return Vec::new() };
        let hand = &self.players[seat].hand;
        let mut ids: Vec<_> = hand.iter().filter(|c| self.evaluate_requirement_on_card(filter, c, seat)).collect();
        ids.sort_by_key(|c| (c.definition.cost.cmc(), !c.definition.is_basic(), c.id));
        ids.into_iter().map(|c| c.id).collect()
    }

    /// Activate a spell's own ability from the stack; `None` when `card_id` isn't such a spell.
    pub(super) fn activate_stack_borne(
        &mut self,
        card_id: CardId,
        index: usize,
        events: &mut Vec<GameEvent>,
    ) -> Option<Result<(), GameError>> {
        if !self.is_on_stack(card_id) {
            return None;
        }
        let seat = self.priority.player_with_priority;
        let ability = self.stack_borne(seat, card_id, index)?.clone();
        let count = ability.discard_cost.as_ref().map_or(0, |(_, n)| *n as usize);
        let fodder = self.stack_borne_fodder(seat, &ability);
        if fodder.len() < count {
            return Some(Err(GameError::SelectionRequirementViolated));
        }
        let prompt = "Discard which to pay the cost?";
        let paid = self.person_picks(seat, Some(card_id), prompt, &fodder, (count, count), PickValue::Cost);
        for id in paid.unwrap_or_else(|| fodder[..count].to_vec()) {
            self.discard_card_not_effect(seat, id, events);
        }
        self.push_stack(TriggerPush::new(card_id, seat, ability.effect.clone()).activated(true).build());
        Some(Ok(()))
    }

    /// The abilities of spells on the stack `seat` may use now, as actions with their cost in words.
    pub(crate) fn stack_borne_actions(&self, template: &GameState, seat: usize) -> Vec<(GameAction, CardId, String)> {
        let spells = self.stack.iter().filter_map(|item| match item {
            StackItem::Spell { card, .. } if !card.definition.activated_abilities.is_empty() => Some(card),
            _ => None,
        });
        let mut out = Vec::new();
        for card in spells {
            for index in 0..card.definition.activated_abilities.len() {
                let Some(ability) = self.stack_borne(seat, card.id, index) else { continue };
                let action = GameAction::ActivateAbility {
                    card_id: card.id,
                    ability_index: index,
                    target: None,
                    additional_targets: Vec::new(),
                    x_value: None,
                    mode: None,
                };
                if Self::would_accept_on(template, action.clone()) {
                    out.push((action, card.id, ability.effect.effect_short_text()));
                }
            }
        }
        out
    }
}
