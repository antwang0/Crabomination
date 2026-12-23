//! Raging River (CR 509.1b): the defenders split their creatures into two
//! banks, the attacker sends each creature down one of them. The restriction
//! is a combat-long `CantBeBlockedBy` naming the bank, so every block path
//! reads it as it reads any other.

use super::EffectContext;
use crate::card::{CardId, Keyword, SelectionRequirement as R};
use crate::decision::{OptionalKind, PickValue};
use crate::effect::{Duration, Effect};
use crate::game::GameState;
use crate::game::types::GameError;
use std::sync::Arc;

impl GameState {
    /// `Effect::RagingRiver`. Every question first, the bars after.
    pub(super) fn raging_river(&mut self, ctx: &EffectContext, effect: &Effect) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let mine: Vec<(CardId, usize)> = self
            .attacking
            .iter()
            .filter(|a| self.battlefield_find(a.attacker).is_some_and(|c| c.controller == me))
            .filter_map(|a| Some((a.attacker, self.defender_for(a.target)?)))
            .collect();
        let mut cursor = 0;
        // Each defending player's left bank, in turn order (CR 101.4).
        let (mut left, mut right): (Vec<CardId>, Vec<CardId>) = Default::default();
        for seat in self.seats_in_turn_order_from(self.active_player_idx) {
            if !mine.iter().any(|(_, d)| *d == seat) {
                continue;
            }
            let mut walkers: Vec<(CardId, i32, String)> = self
                .battlefield
                .iter()
                .filter(|c| {
                    c.controller == seat
                        && self.computed_is_creature(c)
                        && !self.permanent_has_keyword(c.id, &Keyword::Flying)
                })
                .map(|c| (c.id, self.effective_power_on(c), c.definition.name.to_string()))
                .collect();
            if walkers.is_empty() {
                continue;
            }
            walkers.sort_by_key(|(id, power, _)| (std::cmp::Reverse(*power), *id));
            // Even banks: the strongest on alternating sides.
            let alternate = walkers.iter().step_by(2).map(|w| w.0).collect();
            let Some(bank) = self.ask_seat_cards_logged(
                &mut cursor,
                seat,
                "Choose the creatures of the left pile (the rest are the right)".into(),
                source,
                walkers.iter().map(|(id, _, name)| (*id, name.clone())).collect(),
                0,
                walkers.len() as u32,
                PickValue::Gain,
                effect,
                alternate,
            ) else {
                return Ok(());
            };
            let (l, r): (Vec<CardId>, Vec<CardId>) = walkers.iter().map(|w| w.0).partition(|id| bank.contains(id));
            left.extend(l);
            right.extend(r);
        }
        // "Choose left or right" for each attacker; unasked, the weaker bank of its defender.
        let mut sides: Vec<(CardId, bool)> = Vec::with_capacity(mine.len());
        for (id, defender) in mine {
            let strength = |g: &Self, bank: &[CardId]| -> i32 {
                bank.iter()
                    .filter_map(|b| g.battlefield_find(*b))
                    .filter(|c| c.controller == defender && !c.tapped)
                    .map(|c| 1i32.saturating_add(g.effective_power_on(c).max(0)).saturating_add(g.effective_toughness(c).max(0)))
                    .fold(0, i32::saturating_add)
            };
            let weaker_left = strength(self, &left) <= strength(self, &right);
            let to_left = if self.seat_prompts(me) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
                let name = self.battlefield_find(id).map(|c| c.definition.name).unwrap_or_default();
                let Some(yes) = self.ask_seat_bool(
                    &mut cursor,
                    me,
                    format!("Send {name} to the left pile's side? (No: the right)"),
                    source,
                    effect,
                    OptionalKind::Neutral,
                ) else {
                    return Ok(());
                };
                yes
            } else {
                weaker_left
            };
            sides.push((id, to_left));
        }
        self.clear_answer_log();
        for (id, to_left) in sides {
            let mut may_block = R::HasKeyword(Keyword::Flying);
            for b in if to_left { &left } else { &right } {
                may_block = R::Or(Arc::new(may_block), Arc::new(R::IsObject(*b)));
            }
            let bar = Keyword::CantBeBlockedBy(Arc::new(R::Not(Arc::new(may_block))));
            self.grant_keyword_for(id, bar, Duration::EndOfCombat, ctx);
        }
        Ok(())
    }
}
