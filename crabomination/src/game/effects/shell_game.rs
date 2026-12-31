//! "Starting with the next opponent in turn order, each player chooses a
//! [filter] … Destroy the chosen [permanents]" (Sadistic Shell Game) — every
//! seat chooses, the caster last, and the choices are destroyed together —
//! and its one-seat sibling, "destroy target [filter] that player controls of
//! their choice" (The Abyss).

use super::EffectContext;
use crate::card::{CardId, SelectionRequirement};
use crate::effect::Effect;
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent, Target};

impl GameState {
    /// The filter reads "you" as the resolving controller ("a creature you
    /// don't control"); two players may choose the same permanent. Each seat's
    /// pick goes to that seat's decider on the cursor-indexed channel, like
    /// Grenzo's Rebuttal's neighbour picks.
    pub(super) fn each_player_chooses_to_destroy(
        &mut self,
        filter: &SelectionRequirement,
        starting_with_you: bool,
        may: bool,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let source = ctx.source.unwrap_or(CardId(0));
        let mut order = self.seats_in_turn_order_from(ctx.controller);
        if !starting_with_you {
            order.rotate_left(1);
        }
        let legal: Vec<Target> = self
            .battlefield
            .iter()
            .filter(|c| {
                self.evaluate_requirement_static(filter, &Target::Permanent(c.id), ctx.controller, Some(source))
            })
            .map(|c| Target::Permanent(c.id))
            .collect();
        if legal.is_empty() {
            // CR 800.4a — a re-run after the only candidates' controller left
            // the game: the picks already made name nothing now.
            self.clear_answer_log();
            return Ok(());
        }
        let mut cursor = 0;
        let mut chosen: Vec<CardId> = Vec::new();
        for seat in order {
            let Some(picked) = self.ask_seat_target_maybe_logged(
                &mut cursor,
                seat,
                format!("P{seat}: choose a permanent to destroy"),
                source,
                legal.clone(),
                effect,
                may,
            ) else {
                return Ok(());
            };
            if let Some(Target::Permanent(id)) = picked
                && !chosen.contains(&id)
            {
                chosen.push(id);
            }
        }
        self.clear_answer_log();
        self.destroy_together(chosen, false, events);
        Ok(())
    }

    /// `Effect::DestroyOnePerOpponent` — the controller picks one matching
    /// permanent of each opponent (most expensive offered first), then every
    /// pick is destroyed at once — or, with `random_one` (Chaos Defiler),
    /// one pick chosen at random.
    pub(super) fn destroy_one_per_opponent(
        &mut self,
        filter: &SelectionRequirement,
        random_one: bool,
        effect: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut doomed = Vec::new();
        for opp in self.opponents_of(me) {
            let mut theirs: Vec<(u32, CardId)> = self
                .battlefield
                .iter()
                .filter(|c| {
                    c.controller == opp
                        && self.evaluate_requirement_static(filter, &Target::Permanent(c.id), me, Some(source))
                })
                .map(|c| (c.definition.cost.cmc(), c.id))
                .collect();
            if theirs.is_empty() {
                continue;
            }
            theirs.sort_by_key(|t| std::cmp::Reverse(t.0));
            let legal: Vec<Target> = theirs.into_iter().map(|(_, id)| Target::Permanent(id)).collect();
            // `legal` is non-empty, so `None` is a suspend: stop here and let
            // the resume replay the logged picks. Asking on for the next
            // opponent overwrote the parked ask, and a prompting seat answered
            // 7,741 of them in one 8-seat pod (seed 9402, game 701).
            let Some(picked) = self.ask_seat_target_logged(
                &mut cursor,
                me,
                format!("P{me}: choose a permanent P{opp} controls to destroy"),
                source,
                legal,
                effect,
            ) else {
                return Ok(());
            };
            if let Target::Permanent(id) = picked {
                doomed.push(id);
            }
        }
        self.clear_answer_log();
        if random_one {
            // "One of them chosen at random" that can be destroyed, if any can (its ruling).
            let frail: Vec<CardId> = doomed
                .iter()
                .copied()
                .filter(|&id| !self.permanent_has_keyword(id, &crate::card::Keyword::Indestructible))
                .collect();
            if !frail.is_empty() {
                doomed = frail;
            }
        }
        if random_one && doomed.len() > 1 {
            let pick = doomed[rand::RngExt::random_range(&mut self.rng.draw(), 0..doomed.len())];
            doomed = vec![pick];
        }
        self.destroy_together(doomed, false, events);
        Ok(())
    }
}
