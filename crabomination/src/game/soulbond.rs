//! CR 702.95 — soulbond's two triggered abilities. They use the stack, and
//! pair nothing if either creature is gone, stolen or paired by then
//! (CR 702.95c).

use super::{GameEvent, GameState, TriggerCandidate};
use crate::card::{CardId, CardInstance, Keyword, KeywordSlice};
use crate::effect::Effect;
use crate::game::effects::{EffectContext, EntityRef};

impl GameState {
    fn unpaired_creature_of(&self, c: &CardInstance, seat: usize) -> bool {
        c.controller == seat && c.soulbond_partner.is_none() && self.computed_is_creature(c)
    }

    fn has_soulbond(&self, c: &CardInstance) -> bool {
        c.definition.keywords.has_kw(&Keyword::Soulbond) && !self.lost_all_abilities(c.id)
    }

    /// CR 702.95a — "when this creature enters, if you control both this and
    /// another creature and both are unpaired" and "whenever another creature
    /// you control enters, if … both are unpaired".
    pub(crate) fn soulbond_candidates(&self, events: &[GameEvent]) -> Vec<TriggerCandidate> {
        // The gate lane covers the printed keyword (PERF `(-327)`).
        if !self.battlefield.has_gate_keyword() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for ev in events {
            let GameEvent::PermanentEntered { card_id } = ev else { continue };
            // The printed walk first: the lane is shared, and a doubled Food
            // board spent half its time gathering here (sweep seed 925292).
            if !self.battlefield.iter().any(|c| c.definition.keywords.has_kw(&Keyword::Soulbond)) {
                return out;
            }
            let Some(entered) = self.battlefield_find(*card_id) else { continue };
            let seat = entered.controller;
            if !self.unpaired_creature_of(entered, seat) {
                continue;
            }
            let mut push = |source: CardId| out.push(self.soulbond_candidate(source, *card_id, seat));
            if self.has_soulbond(entered)
                && self.battlefield.iter().any(|c| c.id != *card_id && self.unpaired_creature_of(c, seat))
            {
                push(*card_id);
            }
            for c in self.battlefield.iter() {
                if c.id != *card_id && self.has_soulbond(c) && self.unpaired_creature_of(c, seat) {
                    push(c.id);
                }
            }
        }
        out
    }

    fn soulbond_candidate(&self, source: CardId, entered: CardId, controller: usize) -> TriggerCandidate {
        TriggerCandidate {
            actor: None,
            source,
            effect: Effect::SoulbondPair,
            controller,
            filter: None,
            subject: Some(EntityRef::Permanent(entered)),
            event_amount: 0,
            triggered_by_leave: None,
            triggered_by_etb: true,
            triggered_by_death: false,
            triggered_by_attack: false,
            triggered_by_land_entry: false,
            triggered_by_face_up: false,
            triggered_by_draw: false,
            lifegain_player: None,
            damaged_creature_controller: None,
            from_mana_ability: false,
        }
    }

    /// "You may pair": a person picks or declines; a headless seat always
    /// pairs, with its oldest creature.
    pub(crate) fn resolve_soulbond_pair(&mut self, ctx: &EffectContext) {
        let (Some(source), seat) = (ctx.source, ctx.controller) else { return };
        let open = |g: &Self, id: CardId| g.battlefield_find(id).is_some_and(|c| g.unpaired_creature_of(c, seat));
        if !open(self, source) {
            return;
        }
        let mut partners: Vec<CardId> = match ctx.trigger_source {
            Some(EntityRef::Permanent(entered) | EntityRef::Card(entered)) if entered != source => vec![entered],
            _ => self.battlefield.iter().map(|c| c.id).filter(|id| *id != source).collect(),
        };
        partners.retain(|&id| open(self, id));
        partners.sort_unstable_by_key(|id| id.0);
        let asked = self.person_picks(
            seat,
            Some(source),
            "Soulbond: pair it with which creature?",
            &partners,
            (0, 1),
            crate::decision::PickValue::Gain,
        );
        let Some(partner) = asked.as_ref().unwrap_or(&partners).first().copied() else { return };
        for (id, other) in [(source, partner), (partner, source)] {
            if let Some(c) = self.battlefield.find_by_id_mut(id) {
                c.soulbond_partner = Some(other);
            }
        }
    }
}
