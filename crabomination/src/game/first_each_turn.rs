//! "Whenever you create one or more tokens / surveil for the first time each
//! turn": each dispatch batch bumps its players' per-turn tallies before any
//! filter reads them, so `Predicate::FirstBatchThisTurn` holds exactly on the
//! turn's first batch — one made before the listener arrived included.

use super::types::GameEvent;
use super::{GameState, seat_bit};

impl GameState {
    pub(crate) fn is_omen_on_stack(&self, id: crate::card::CardId) -> bool {
        self.stack.iter().any(|si| matches!(si, super::types::StackItem::Spell { card, .. } if card.id == id && card.omen_casting))
    }

    pub(crate) fn tally_first_each_turn_batches(&mut self, events: &[GameEvent]) {
        let (mut tokens, mut surveils, mut scries, mut losses) = (0u64, 0u64, 0u64, 0u64);
        let mut firsts = [0u64; 4];
        for e in events {
            match *e {
                GameEvent::TokenCreated { card_id } => {
                    if let Some(c) = self.battlefield_find(card_id) {
                        tokens |= seat_bit(c.controller);
                    }
                }
                GameEvent::ScriedOrSurveiled { player, surveil: true, .. } => surveils |= seat_bit(player),
                GameEvent::ScriedOrSurveiled { player, surveil: false, .. } => scries |= seat_bit(player),
                GameEvent::LifeLost { player, amount } if amount > 0 => losses |= seat_bit(player),
                GameEvent::CardPutIntoGraveyard { player, is_land: true, .. } => firsts[0] |= seat_bit(player),
                GameEvent::CardDiscarded { player, card_id }
                    if self.find_card_anywhere(card_id).is_some_and(|c| !c.definition.is_land()) =>
                {
                    firsts[1] |= seat_bit(player);
                }
                GameEvent::SpellCast { player, card_id, .. } if self.is_omen_on_stack(card_id) => {
                    firsts[3] |= seat_bit(player);
                    if self.find_card_anywhere(card_id).is_some_and(|c| c.cast_with_treasure_mana) {
                        firsts[2] |= seat_bit(player);
                    }
                }
                GameEvent::SpellCast { player, card_id, .. }
                    if self.find_card_anywhere(card_id).is_some_and(|c| c.cast_with_treasure_mana) =>
                {
                    firsts[2] |= seat_bit(player);
                }
                _ => {}
            }
        }
        if tokens | surveils | scries | losses | firsts[0] | firsts[1] | firsts[2] | firsts[3] == 0 {
            return;
        }
        for p in 0..self.players.len() {
            let b = seat_bit(p);
            if tokens & b != 0 {
                let pl = &mut self.players[p];
                pl.token_batches_this_turn = pl.token_batches_this_turn.saturating_add(1);
            }
            if surveils & b != 0 {
                let pl = &mut self.players[p];
                pl.surveil_batches_this_turn = pl.surveil_batches_this_turn.saturating_add(1);
            }
            if scries & b != 0 {
                let pl = &mut self.players[p];
                pl.scry_batches_this_turn = pl.scry_batches_this_turn.saturating_add(1);
            }
            if losses & b != 0 {
                let pl = &mut self.players[p];
                pl.life_loss_batches_this_turn = pl.life_loss_batches_this_turn.saturating_add(1);
            }
            for (i, seats) in firsts.iter().enumerate() {
                if seats & b != 0 {
                    let n = &mut self.players[p].first_batches_this_turn[i];
                    *n = n.saturating_add(1);
                }
            }
        }
    }
}
