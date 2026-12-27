//! What the abilities a seat could use now may be aimed at, for the client to ring while they are aimed. A spell
//! from hand is judged by the client; an ability may be granted, and only the engine has its filter.

use super::{GameState, HandAffordances, Target};
use crate::card::{CardId, CardType, SelectionRequirement as R};
use crate::effect::Effect;
use crate::net::{Aim, Aimed};

impl GameState {
    /// The legal first targets of each ability `live` offers `seat`. One that names X or a card off the battlefield
    /// is asked for otherwise, and has no entry.
    pub(crate) fn aims_of(&self, seat: usize, live: &HandAffordances) -> Vec<Aim> {
        let mut out = Vec::new();
        let scan = self.grant_scan();
        for &(id, index) in &live.activatable_abilities {
            let Some(c) = self.battlefield_find(id) else { continue };
            let printed = &c.definition.activated_abilities;
            let granted = || self.granted_abilities_with(id, &scan).into_iter().nth(index - printed.len());
            let Some(ability) = printed.get(index).or_else(granted) else { continue };
            match ability_modes(&ability.effect) {
                Some(modes) => out.extend(modes.iter().enumerate().filter_map(|(i, mode)| {
                    self.aim_of(Aimed::Ability { source: id, index, mode: Some(i) }, mode, id, seat)
                })),
                None => out.extend(self.aim_of(Aimed::Ability { source: id, index, mode: None }, &ability.effect, id, seat)),
            }
        }
        for &(id, index) in &live.activatable_loyalty {
            let Some(c) = self.battlefield_find(id) else { continue };
            if let Some(a) = super::effective_loyalty_abilities(self, c).get(index) {
                out.extend(self.aim_of(Aimed::Loyalty { source: id, index }, &a.effect, id, seat));
            }
        }
        out.extend(live.equip_ready.iter().filter_map(|&id| self.equip_aim(id, seat)));
        out
    }

    fn aim_of(&self, of: Aimed, effect: &Effect, source: CardId, seat: usize) -> Option<Aim> {
        let filter = effect.target_filter_for_slot(0);
        if !effect.requires_target() || filter.is_some_and(|f| f.names_x_or_converge() || f.mentions_offboard_zone()) {
            return None;
        }
        let mut aim = Aim { of, permanents: vec![], players: vec![], text: effect.target_slot_text(0, None).unwrap_or_default() };
        for t in self.enumerate_legal_targets_with_source(effect, seat, Some(source)) {
            match t {
                Target::Permanent(id) => aim.permanents.push(id),
                Target::Player(p) => aim.players.push(p),
            }
        }
        Some(aim)
    }

    /// CR 702.6c / 702.67 / 702.151 — a creature (a land, for a Fortification) of `seat`'s that `id` may be moved to.
    fn equip_aim(&self, id: CardId, seat: usize) -> Option<Aim> {
        let c = self.battlefield_find(id)?;
        let def = &c.definition;
        let onto = if def.has_fortify().is_some() { CardType::Land } else { CardType::Creature };
        // "Equip legendary creature" as the only way to equip it.
        let only: Option<&R> = match &def.equip_filtered_cost {
            Some((f, _)) if def.has_equip().is_none() => Some(f),
            _ => None,
        };
        let permanents = self
            .battlefield
            .iter()
            .filter(|t| t.controller == seat && t.id != id && c.attached_to != Some(t.id))
            .filter(|t| self.computed_has_card_type(t, onto.clone()))
            .map(|t| t.id)
            .filter(|&t| {
                let at = Target::Permanent(t);
                self.check_target_legality(&at, seat).is_ok()
                    && !self.is_protected_from(id, t)
                    && only.is_none_or(|f| self.evaluate_requirement_static(f, &at, seat, None))
            })
            .collect();
        Some(Aim { of: Aimed::Equip(id), permanents, players: vec![], text: String::new() })
    }
}

/// CR 601.2b — the modes of a modal activated ability, under the payments that may wrap them.
pub(crate) fn ability_modes(effect: &Effect) -> Option<&Vec<Effect>> {
    match effect {
        Effect::ChooseMode(modes) => Some(modes),
        Effect::MayDo { body, .. }
        | Effect::PayEnergy { then: body, .. }
        | Effect::PayEnergyValue { then: body, .. }
        | Effect::MayPay { body, .. }
        | Effect::MayPayValue { body, .. }
        | Effect::MayPayLife { body, .. } => ability_modes(body),
        _ => None,
    }
}
