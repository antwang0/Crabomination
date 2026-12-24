//! `Effect::NameCardThenExileFromZones` — "Choose a card name. Search target
//! opponent's graveyard, hand, and library for any number of cards with that
//! name and exile them."

use super::{EffectContext, rank_names_by_frequency};
use crate::card::{CardId, SelectionRequirement};
use crate::decision::{Decision, DecisionAnswer};
use crate::effect::{Effect, PlayerRef, Value, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent, PendingEffectState};

impl GameState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn name_then_exile_from_zones(
        &mut self,
        who: &PlayerRef,
        count: u32,
        filter: &SelectionRequirement,
        per_hand_card: &Effect,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(victim) = self.resolve_player(who, ctx) else { return Ok(()) };
        let me = ctx.controller;
        let name = match self.scratch.names_this_resolution.get(&me).cloned() {
            Some(name) => {
                self.scratch.names_this_resolution.remove(&me);
                name
            }
            None => {
                // Feed the namer what they can already see plus the densest
                // library stack — a bot naming blind still strips the deck's
                // best four-of.
                let pl = &self.players[victim];
                let suggestions = rank_names_by_frequency(
                    pl.graveyard
                        .iter()
                        .chain(pl.library.iter())
                        .filter(|c| !c.definition.is_land() && self.evaluate_requirement_on_card(filter, c, me))
                        .map(|c| c.definition.name),
                );
                let decision = Decision::NameCard {
                    source: ctx.source.unwrap_or(CardId(0)),
                    source_name: ctx.source_name.unwrap_or_default().to_string(),
                    suggestions,
                    restriction: filter.target_noun(),
                };
                if self.poses_choices(me) {
                    let pending = PendingEffectState::StashNamePending { player: me };
                    self.suspend_signal = Some(Box::new((decision, pending, effect.clone())));
                    return Ok(());
                }
                let DecisionAnswer::NamedCard(name) = self.decider.decide(&decision) else { return Ok(()) };
                name
            }
        };
        let pl = &self.players[victim];
        let ids: Vec<CardId> = pl
            .graveyard
            .iter()
            .chain(pl.hand.iter())
            .chain(pl.library.iter())
            .filter(|c| c.definition.name == name && self.evaluate_requirement_on_card(filter, c, me))
            .map(|c| c.id)
            .take(count as usize)
            .collect();
        let from_hand = ids.iter().filter(|id| pl.hand.iter().any(|c| c.id == **id)).count();
        for cid in ids {
            self.move_card_to(cid, &ZoneDest::Exile, ctx, events);
        }
        self.shuffle_library(victim, events);
        if from_hand == 0 || matches!(per_hand_card, Effect::Noop) {
            return Ok(());
        }
        let theirs = Effect::EachPlayerDoes {
            who: PlayerRef::Seat(victim),
            body: Box::new(Effect::WithX {
                x: Value::Const(from_hand as i32),
                body: Box::new(per_hand_card.clone()),
            }),
        };
        self.run_effect(&theirs, ctx, events)
    }
}
