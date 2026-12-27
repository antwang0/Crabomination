//! Psychic Paper — "as this becomes attached to a creature, choose a creature
//! card name and a creature type; equipped creature's name and creature type
//! are the last chosen" (`StaticEffect::AttachedTakesChosenNameAndType`).
//!
//! The host's name and creature type are copiable values rewritten in place
//! (CR 707.9b), recorded as a `WhileSourceAttached` temporary copy so the
//! sweep that ends Assimilation Aegis's copy restores the host the moment
//! the Equipment unattaches or leaves (CR 611.2c).

use super::{GameError, GameEvent, GameState, TempCopy};
use crate::card::{CardId, SelectionRequirement};
use crate::effect::{Duration, Effect, PlayerRef, Selector, ZoneDest};
use crate::game::effects::EffectContext;

impl GameState {
    pub(crate) fn rename_attached_host(&mut self, equipment: CardId, host: CardId) {
        self.rename_attached_host_to(equipment, host, None);
    }

    /// `fixed`: a printed name (Honest Work's Humble Merchant) — nothing is
    /// chosen and the creature type is left to the layers.
    pub(crate) fn rename_attached_host_to(&mut self, equipment: CardId, host: CardId, fixed: Option<&'static str>) {
        let Some(controller) = self.battlefield_find(equipment).map(|c| c.controller) else { return };
        if !self.battlefield_find(host).is_some_and(|h| self.computed_is_creature(h)) {
            return;
        }
        if let Some(n) = fixed {
            self.apply_attached_rename(equipment, host, Some(n.to_string()), None);
            return;
        }
        let ctx = EffectContext::for_ability(equipment, controller, None);
        // The two choices, stamped on the Equipment. A headless seat names
        // nothing (host keeps its name) and takes its deck's most common
        // creature type (the blanket Auto answer would strip a Doctor's
        // tribe). `resolve_as_enters_driven` so a prompting seat's ask isn't
        // stranded until the next resolution.
        let _ = self.resolve_as_enters_driven(
            &Effect::NameCard { what: Selector::This, restrict_to: Some(SelectionRequirement::Creature) },
            &ctx,
        );
        if self.seat_prompts(controller) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
            let _ = self.resolve_as_enters_driven(&Effect::NameCreatureType { what: Selector::This }, &ctx);
        } else {
            let pick = self.own_most_common_creature_type(controller, host);
            if let Some(p) = self.battlefield.find_by_id_mut(equipment) {
                p.chosen_creature_type = pick;
            }
        }
        let Some(paper) = self.battlefield_find(equipment) else { return };
        let name = paper.named_card.clone();
        let creature_type = paper.chosen_creature_type;
        self.apply_attached_rename(equipment, host, name, creature_type);
    }

    /// Rewrite `host`'s copiable name / creature type while `equipment` stays
    /// attached (a `WhileSourceAttached` temporary copy).
    fn apply_attached_rename(
        &mut self,
        equipment: CardId,
        host: CardId,
        name: Option<String>,
        creature_type: Option<crate::card::CreatureType>,
    ) {
        if name.is_none() && creature_type.is_none() {
            return;
        }
        // A re-attach to the same host replaces the earlier rename.
        self.revert_temporary_copies_where(|tc| tc.card == host && tc.source == Some(equipment));
        let Some(h) = self.battlefield.find_by_id_mut(host) else { return };
        let original = h.own_definition();
        let mut def = (*original).clone();
        if let Some(n) = name {
            def.name = crate::static_str_serde::intern(n);
        }
        if let Some(t) = creature_type {
            def.subtypes.creature_types = vec![t];
        }
        h.set_definition(std::sync::Arc::new(def));
        self.temporary_copies.push(TempCopy { in_pile: false,
            card: host,
            original_name: original.name.to_string(),
            original: Some(original),
            duration: Duration::WhileSourceAttached,
            source: Some(equipment),
            shapeshifter: false,
            until_turn_of: None,
        });
    }

    /// What the returning Aura `src` could enchant among `filter`, as `picker`
    /// reads it: never a host protected from it (CR 702.16c).
    pub(in crate::game) fn hosts_for_returning(
        &self,
        src: CardId,
        filter: &crate::card::SelectionRequirement,
        picker: usize,
    ) -> Vec<(CardId, String)> {
        let me = self.find_card_anywhere(src);
        self.battlefield
            .iter()
            .filter(|c| {
                c.id != src
                    && self.evaluate_requirement_static_on(filter, c, picker, Some(src))
                    && !me.is_some_and(|a| self.protection_bars_attaching(a, a.controller, c.id))
            })
            .map(|c| (c.id, c.definition.name.to_string()))
            .collect()
    }

    /// `Effect::ReturnSelfAttachedElseUnattached`. The non-Aura it becomes ends
    /// as it leaves the battlefield, like a copy (CR 400.7).
    pub(in crate::game) fn return_self_attached_else_unattached(
        &mut self,
        chooser: &PlayerRef,
        gains: &crate::effect::TriggeredAbility,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        use crate::card::SelectionRequirement as R;
        let Some(src) = ctx.source else { return Ok(()) };
        let Some(&picker) = self.resolve_players(chooser, ctx).first() else { return Ok(()) };
        if !self.hosts_for_returning(src, &R::Creature, picker).is_empty() {
            let attach = Effect::ReturnSelfAttachedToChoiceOf { chooser: chooser.clone(), filter: R::Creature };
            return self.run_effect(&attach, ctx, events);
        }
        // Out of the graveyard, or in place beside its dead host as its sibling does.
        let here = self.battlefield_find(src).is_some();
        let card = if here {
            self.battlefield.find_by_id_mut(src)
        } else {
            self.players.iter_mut().find_map(|p| p.graveyard.iter_mut().find(|c| c.id == src))
        };
        let Some(card) = card else { return Ok(()) };
        let original = card.own_definition();
        let mut def = (*original).clone();
        def.subtypes.enchantment_subtypes.retain(|t| *t != crate::card::EnchantmentSubtype::Aura);
        def.effect = Effect::Noop;
        def.triggered_abilities.push(gains.clone());
        card.set_definition(std::sync::Arc::new(def));
        if !here {
            let to = ZoneDest::Battlefield { controller: PlayerRef::Seat(ctx.controller), tapped: false };
            self.move_card_to(src, &to, ctx, events);
        }
        let Some(card) = self.battlefield.find_by_id_mut(src) else {
            if let Some(c) = self.players.iter_mut().find_map(|p| p.graveyard.iter_mut().find(|c| c.id == src)) {
                c.set_definition(original);
            }
            return Ok(());
        };
        card.attached_to = None;
        card.chosen_player = Some(picker);
        self.temporary_copies.push(TempCopy {
            in_pile: false,
            card: src,
            original_name: original.name.to_string(),
            original: Some(original),
            duration: Duration::Permanent,
            source: None,
            shapeshifter: false,
            until_turn_of: None,
        });
        Ok(())
    }

    /// The creature type most common among the cards `seat` owns (board,
    /// hand, library, graveyard); ties and an empty count go to `host`'s own
    /// first type.
    fn own_most_common_creature_type(&self, seat: usize, host: CardId) -> Option<crate::card::CreatureType> {
        let host_first = self.battlefield_find(host).and_then(|h| h.definition.subtypes.creature_types.first().copied());
        let p = self.players.get(seat)?;
        let mut counts: Vec<(crate::card::CreatureType, usize)> = Vec::new();
        let cards = self
            .battlefield
            .iter()
            .filter(|c| c.owner == seat)
            .chain(p.hand.iter())
            .chain(p.library.iter())
            .chain(p.graveyard.iter());
        for c in cards {
            for &t in &c.definition.subtypes.creature_types {
                match counts.iter_mut().find(|(k, _)| *k == t) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((t, 1)),
                }
            }
        }
        let best = counts.iter().map(|(_, n)| *n).max()?;
        if host_first.is_some_and(|h| counts.iter().any(|(k, n)| *k == h && *n == best)) {
            return host_first;
        }
        counts.iter().find(|(_, n)| *n == best).map(|(k, _)| *k).or(host_first)
    }
}
