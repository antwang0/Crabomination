//! CR 702.88a — rebound: "If this spell was cast from your hand, instead of
//! putting it into your graveyard as it resolves, exile it and, at the
//! beginning of your next upkeep, you may cast this card from exile without
//! paying its mana cost." In a Commander game the upkeep trigger offers that
//! cast (a real spell: it can be countered, counts for "whenever you cast", and
//! a seat may decline it). A duel keeps the legacy re-run of the effect until
//! the frozen 2-player pools' next net retrain (Ephemerate, Staggershock,
//! Distortion Strike, Faithless Salvaging sit in the cube).

use super::GameState;
use crate::card::CardId;
use crate::effect::Effect;
use crate::game::types::{DelayedKind, DelayedTrigger, GameEvent};

impl GameState {
    /// True when any seat has a commander (CR 903): rules and headless picks
    /// that the frozen duel pools still play the legacy way branch on it.
    pub(crate) fn commander_game(&self) -> bool {
        self.players.iter().any(|p| !p.commanders.is_empty())
    }

    /// Schedule the rebound upkeep trigger for `card` (already bound for
    /// exile) under `caster`.
    pub(crate) fn schedule_rebound(&mut self, card: &crate::card::CardInstance, caster: usize) {
        let effect = if self.commander_game() {
            Effect::CastReboundSourceFree
        } else {
            card.definition.effect.clone()
        };
        self.delayed_triggers.push(DelayedTrigger {
            controller: caster,
            source: card.id,
            kind: DelayedKind::YourNextUpkeep,
            effect,
            target: None, // re-picked at fire time
            bound_token: None,
            bound_subject: None,
            fires_once: true,
            expires_after_turn: None,
        });
    }

    /// CR 702.88a — the rebound trigger resolves: if the card is still in
    /// exile, `caster` may cast it free. Cast from exile, it doesn't rebound
    /// again (`cast_from_hand` stays false) and goes to the graveyard.
    pub(crate) fn cast_rebound_free(&mut self, id: CardId, caster: usize) -> Vec<GameEvent> {
        if !self.exile.iter().any(|c| c.id == id) {
            return Vec::new();
        }
        self.offer_free_cast_from_exile(id, caster)
    }

    /// "You may cast [exiled card `id`] without paying its mana cost" for
    /// `player` — shared by suspend's last counter (CR 702.62a) and rebound
    /// (CR 702.88a). Declined (or uncastable, e.g. no legal target), the card
    /// stays exiled. A headless seat takes it unless the cast would carry the
    /// battlefield past the engine's bound (a suspended Rousing Refrain over a
    /// board of Leitmotif Composers; a rebound Quantum Misalignment copying a
    /// doubler commander).
    /// CR 104.4b — a headless "you may cast it without paying" (the
    /// `AutoDecider` yes) at a Commander seat declines a permanent card whose
    /// arrival starts or primes a mandatory loop: Etali, Primal Storm cast
    /// Marauding Raptor beside its controller's Polyraptor, and the first
    /// blocker's damage drew a 6-seat pod (32260 game 944). Any seat declines
    /// a cast whose storm copies overflow the stack gate.
    pub(crate) fn auto_free_cast_ok(&self, seat: usize, card: CardId) -> bool {
        !self.free_cast_overflows_stack(card, seat)
            && self.find_card_anywhere(card).is_none_or(|c| {
                !c.definition.is_permanent()
                    || !crate::server::loop_hazard::entry_starts_loop(
                        self,
                        seat,
                        &c.definition.arc(),
                        &crate::server::bot::EvalWeights::default(),
                    )
            })
    }

    pub(crate) fn offer_free_cast_from_exile(&mut self, id: CardId, player: usize) -> Vec<GameEvent> {
        let Some(card) = self.exile.iter().find(|c| c.id == id) else { return Vec::new() };
        let (name, effect) = (card.definition.name, card.definition.effect.clone());
        let auto_target = self.auto_target_for_effect_avoiding(&effect, player, Some(id));
        if let est = self.spell_token_estimate(id, player)
            && est > 0
            && self.battlefield.len() as i64 + est > crate::recommend::BOARD_GATE as i64
        {
            return Vec::new();
        }
        let take = match self.decider.kind() {
            crate::decision::DeciderKind::Auto => self.auto_free_cast_ok(player, id),
            _ => matches!(
                self.decider.decide(&crate::decision::Decision::OptionalTrigger {
                    source: id,
                    description: format!("Cast {name} without paying its mana cost?"),
                    kind: crate::decision::OptionalKind::CastFree,
                }),
                crate::decision::DecisionAnswer::Bool(true)
            ),
        };
        if !take {
            return Vec::new();
        }
        let saved_priority = self.priority.player_with_priority;
        self.priority.player_with_priority = player;
        let cast = self.cast_card_for_free(player, id, crate::card::Zone::Exile, auto_target, vec![], None, None, false);
        self.priority.player_with_priority = saved_priority;
        cast.unwrap_or_default()
    }
}
