//! Illusionary Mask: a creature cast face down for nothing that is turned face up as soon as it would
//! assign, deal or be dealt damage, or become tapped.

use super::GameState;
use super::effects::{EffectContext, EntityRef};
use super::types::{CastFace, GameError, GameEvent};
use crate::card::{CardId, Keyword};
use crate::decision::PickValue;
use crate::effect::{Effect, Selector};
use crate::mana::ManaPool;

impl GameState {
    /// `Effect::CastMaskedCreature`: a creature card in hand whose mana cost the mana spent on this
    /// activation's {X} could have paid, cast face down without paying.
    pub(super) fn cast_masked_creature(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let mut spent = ManaPool::default();
        let mut colored = 0;
        for &(color, n) in &ctx.mana_spent_by_color {
            spent.add(color, n);
            colored += n;
        }
        spent.add_colorless(ctx.x_value.saturating_sub(colored));
        let mut fits: Vec<(CardId, String, u32)> = self.players[me]
            .hand
            .iter()
            .filter(|c| self.computed_is_creature(c) && !c.definition.cost.symbols.is_empty())
            .filter(|c| spent.clone().pay(&c.definition.cost.with_x_value(0)).is_ok())
            .map(|c| (c.id, c.definition.name.to_string(), c.definition.cost.cmc()))
            .collect();
        fits.sort_by_key(|(id, _, mv)| (std::cmp::Reverse(*mv), *id));
        let Some(best) = fits.first().map(|f| f.0) else { return Ok(()) };
        let Some(picked) = self.ask_seat_cards_logged(
            &mut 0,
            me,
            "Cast a creature card face down as a 2/2?".into(),
            ctx.source.unwrap_or(CardId(0)),
            fits.into_iter().map(|(id, name, _)| (id, name)).collect(),
            0,
            1,
            PickValue::Gain,
            effect,
            vec![best],
        ) else {
            return Ok(());
        };
        self.clear_answer_log();
        let Some(mut card) = picked.first().and_then(|id| self.players[me].remove_from_hand(*id)) else {
            return Ok(());
        };
        let id = card.id;
        card.turn_face_down();
        // CR 708.6 — it has no morph cost of the Mask's making.
        card.turn_up_by_morph_only = true;
        if !self.masked.contains(&id) {
            self.masked.push(id);
        }
        self.players[me].face_down_spells_cast_this_turn += 1;
        events.push(GameEvent::SpellCast { player: me, card_id: id, face: CastFace::Front });
        self.finalize_cast(me, card, None, vec![], None, 0, 0, 0, true);
        Ok(())
    }

    /// Turn `ids` that are still masked face up. Every hook asks `masked.is_empty()` first.
    fn unmask(&mut self, ids: &[CardId], events: &mut Vec<GameEvent>) {
        let live: Vec<CardId> = ids
            .iter()
            .copied()
            .filter(|id| self.masked.contains(id) && self.battlefield_find(*id).is_some_and(|c| c.face_down))
            .collect();
        if live.is_empty() {
            return;
        }
        self.masked.retain(|m| !live.contains(m));
        let ctx = EffectContext::for_ability(live[0], self.battlefield_find(live[0]).map_or(0, |c| c.controller), None);
        let up = Effect::TurnFaceUpFree { what: Selector::ExactObjects(live), if_cant: None };
        let _ = self.run_effect(&up, &ctx, events);
    }

    /// Damage about to be dealt to `ent` by `source`.
    pub(super) fn unmask_for_damage(&mut self, ent: EntityRef, source: Option<CardId>, events: &mut Vec<GameEvent>) {
        let ids: Vec<CardId> = ent.as_permanent_id().into_iter().chain(source).collect();
        self.unmask(&ids, events);
    }

    /// Creatures that became tapped in this batch, before anything hears of it.
    pub(super) fn unmask_tapped(&mut self, batch: &[GameEvent]) {
        let ids: Vec<CardId> = batch
            .iter()
            .filter_map(|e| match e {
                GameEvent::PermanentTapped { card_id, .. } => Some(*card_id),
                _ => None,
            })
            .collect();
        let mut turned = Vec::new();
        self.unmask(&ids, &mut turned);
        if !turned.is_empty() {
            self.dispatch_triggers_for_events(&turned);
        }
    }

    /// CR 510.1 — a combat damage step begins. In the first-strike one only what a first striker fights is turned up:
    /// a masked creature has no first strike of its own yet.
    pub(super) fn unmask_for_combat(&mut self, first_strike: bool, events: &mut Vec<GameEvent>) {
        let strikes = |g: &Self, id: CardId| {
            g.computed_permanent(id).is_some_and(|c| {
                c.keywords().contains(&Keyword::FirstStrike) || c.keywords().contains(&Keyword::DoubleStrike)
            })
        };
        let mut ids = Vec::new();
        for &m in &self.masked {
            let foes: Vec<CardId> =
                self.blockers_of(m).into_iter().chain(self.attackers_blocked_by(m).iter().copied()).collect();
            let fights = !foes.is_empty() || self.attacking.iter().any(|a| a.attacker == m);
            if if first_strike { foes.iter().any(|f| strikes(self, *f)) } else { fights } {
                ids.push(m);
            }
        }
        self.unmask(&ids, events);
    }
}
