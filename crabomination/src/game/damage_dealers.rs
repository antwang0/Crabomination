//! Two per-permanent rule reads. "As long as [this] hasn't dealt damage yet"
//! (Ratonhnhaké꞉ton): a permanent that asks
//! (`CardDefinition::stamps_own_damage`) is stamped `has_dealt_damage` as soon
//! as a `DamageDealt` event names it, combat or not (combat only for one that
//! asks `SourceHasDealtCombatDamage` — Ruric Thar, Magecrusher) — read at trigger
//! dispatch, which every damage path reaches. And CR 701.27's "can't
//! transform" statics (Immerwolf).

use super::GameState;
use super::types::GameEvent;

impl GameState {
    pub(crate) fn note_damage_dealers(&mut self, events: &[GameEvent]) {
        for ev in events {
            let GameEvent::DamageDealt { amount, from_card: Some(src), combat, .. } = ev else { continue };
            if *amount == 0 {
                continue;
            }
            // Immutable probe first: the mutable find unshares the battlefield.
            if self
                .battlefield_find(*src)
                .is_some_and(|c| !c.has_dealt_damage && c.definition.stamps_own_damage(*combat))
                && let Some(c) = self.battlefield_find_mut(*src)
            {
                c.has_dealt_damage = true;
            }
        }
    }
}

impl GameState {
    /// Combat damage into the turn's per-source damage logs, which
    /// `deal_damage_to_from` fills for every other damage: "a source you
    /// controlled dealt 5 or more damage this turn" (Dragon Cultist), "three or
    /// more sources you controlled dealt damage" (Case of the Burning Masks),
    /// "if Chandra has dealt 3 or more damage this turn", artifact damage to
    /// each player (Reverse Polarity), and The Fallen's planeswalker victims.
    /// Desperate Gambit — "the next time that source would deal damage this
    /// turn": a combat-damage batch the source dealt damage in (one event,
    /// CR 510.2) spends the double it applied.
    pub(crate) fn consume_combat_damage_doubles(&mut self, events: &[GameEvent]) {
        if self.turn.double_next_damage_from.is_empty() {
            return;
        }
        for ev in events {
            if let GameEvent::DamageDealt { from_card: Some(src), combat: true, .. } = *ev {
                self.turn.double_next_damage_from.retain(|&d| d != src);
            }
        }
    }

    /// Impulsive Maneuvers' one-shots are spent by the damage step their
    /// creature dealt (or would have dealt) in.
    pub(crate) fn spend_next_combat_damage(
        &mut self,
        computed: &[super::layers::ComputedPermanent],
        deals: impl Fn(crate::card::CardId, &[crate::card::Keyword]) -> bool,
    ) {
        if self.turn.next_combat_damage.is_empty() || self.combat_damage_paused() {
            return;
        }
        let mut left = std::mem::take(&mut self.turn.next_combat_damage);
        left.retain(|(id, _)| {
            let fights = self.attacking.iter().any(|a| a.attacker == *id) || self.is_blocking(*id);
            !(fights && computed.iter().find(|c| c.id == *id).is_some_and(|c| deals(c.id, c.keywords())))
        });
        self.turn.next_combat_damage = left;
    }

    pub(crate) fn log_combat_damage_sources(&mut self, events: &[GameEvent]) {
        for ev in events {
            let GameEvent::DamageDealt { amount, to_player, to_card, from_card: Some(src), from_controller, combat: true } =
                *ev
            else {
                continue;
            };
            if amount == 0 {
                continue;
            }
            if let Some(seat) = from_controller {
                match self.turn.damage_sources_this_turn.iter_mut().find(|(s, c, _)| *s == seat && *c == src) {
                    Some((_, _, n)) => *n = n.saturating_add(amount),
                    None => self.turn.damage_sources_this_turn.push((seat, src, amount)),
                }
            }
            match self.turn.damage_by_source_this_turn.iter_mut().find(|(s, _)| *s == src) {
                Some((_, n)) => *n = n.saturating_add(amount),
                None => self.turn.damage_by_source_this_turn.push((src, amount)),
            }
            if let Some(hit) = to_card
                && !self.turn.combat_damaged_a_creature_this_turn.contains(&src)
                && self.source_or_last_known(hit).is_some_and(|c| self.computed_is_creature(c))
            {
                self.turn.combat_damaged_a_creature_this_turn.push(src);
            }
            if let Some(victim) = to_player
                && self.source_is_artifact(src)
            {
                match self.turn.artifact_damage_to_players_this_turn.iter_mut().find(|(s, _)| *s == victim) {
                    Some(entry) => entry.1 = entry.1.saturating_add(amount),
                    None => self.turn.artifact_damage_to_players_this_turn.push((victim, amount)),
                }
            }
            // The Fallen — "each planeswalker it has dealt damage to this game".
            if let Some(cid) = to_card
                && self.battlefield_find(src).is_some_and(|c| c.definition.remembers_damage_victims())
                && self
                    .battlefield_find(cid)
                    .is_some_and(|c| self.computed_has_card_type(c, crate::card::CardType::Planeswalker))
                && let Some(c) = self.battlefield_find_mut(src)
                && !c.damaged_permanents_this_game.contains(&cid)
            {
                c.damaged_permanents_this_game.push(cid);
            }
        }
    }
}

impl GameState {
    /// CR 701.27 — a `StaticEffect::CantTransform` on the battlefield names
    /// `id` (Immerwolf).
    pub(crate) fn transform_prohibited(&self, id: crate::card::CardId) -> bool {
        use crate::effect::StaticEffect;
        self.battlefield.iter().any(|src| {
            self.live_statics(src).iter().any(|sa| match &sa.effect {
                StaticEffect::CantTransform { filter } => self.evaluate_requirement_static(
                    filter,
                    &crate::game::types::Target::Permanent(id),
                    src.controller,
                    Some(src.id),
                ),
                _ => false,
            })
        })
    }
}
