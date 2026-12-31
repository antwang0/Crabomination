//! CR 601.2c — the one target gate every cast path asks. `check_target_legality`
//! answers range, shroud, hexproof and CR 115.5; only the spell can answer
//! protection from its colour or type (CR 702.16b / 702.16j) and hexproof from
//! a quality (CR 702.11e). The CR 608.2b resolution re-checks ask the same half.

use super::GameState;
use crate::card::{CardId, CardInstance};
use crate::game::GameError;
use crate::game::types::Target;

impl GameState {
    /// Why `spell`, cast by `caster`, can't target `t` for its own qualities.
    /// The spell's stack face is what's read (CR 709.3b / 716.3b: a split
    /// half or an Adventure has only that half's colours and types).
    pub(crate) fn spell_quality_rejection(&self, spell: &CardInstance, caster: usize, t: &Target) -> Option<GameError> {
        let face = if spell.has_face_view() { spell.face_view(true) } else { None };
        let spell = face.as_ref().unwrap_or(spell);
        // CR 202.3e — its mana value counts X, from the announcement on.
        let with_x = if spell.definition.cost.has_x() { self.face_view_of(spell) } else { None };
        let spell = with_x.as_ref().unwrap_or(spell);
        match *t {
            Target::Permanent(cid) if self.spell_protection_blocks(spell, caster, cid) => {
                return Some(GameError::TargetHasProtection(cid));
            }
            Target::Player(tp) => {
                let pl = self.players.get(tp)?;
                // Seht's Tiger's colour; "you have protection from [quality]" (Absolute Virtue).
                if self.colors_here(spell).iter().any(|c| pl.protection_colors_eot.contains(c))
                    || (self.battlefield.has_prevent_static() && self.player_protected_from_card(tp, spell))
                {
                    return Some(GameError::InvalidTarget);
                }
                // Serra's Emissary's card type.
                if tp != caster
                    && self.player_protection_card_types(tp).iter().any(|ty| spell.definition.card_types.contains(ty))
                {
                    return Some(GameError::TargetHasProtection(CardId(0)));
                }
            }
            Target::Permanent(_) => {}
        }
        self.spell_color_hexproof_blocks(spell, caster, t).then_some(GameError::TargetHasHexproof(CardId(0)))
    }

    /// `check_target_legality_with_source` + `spell_quality_rejection` for one slot.
    pub(crate) fn spell_target_legal(&self, spell: &CardInstance, caster: usize, t: &Target) -> Result<(), GameError> {
        self.check_target_legality_with_source(t, caster, Some(spell.id))?;
        self.spell_quality_rejection(spell, caster, t).map_or(Ok(()), Err)
    }

    /// CR 702.47d / 608.2b — the target of `spell`'s spliced text `i` isn't legal any more. `None`: that text has none.
    pub(crate) fn spliced_target_illegal(&self, spell: &CardInstance, i: usize, caster: usize, x: u32, targets: &[Target]) -> Option<bool> {
        let filter = spell.spliced_effects.get(i)?.target_filter_for_slot(0)?.resolve_x(x);
        let t = targets.get(i)?;
        let gone = matches!(t, Target::Permanent(id)
            if self.battlefield_find(*id).is_none() && !self.is_on_stack(*id) && !filter.mentions_offboard_zone());
        Some(
            gone || !self.evaluate_requirement_static(&filter, t, caster, Some(spell.id))
                || self.spell_target_legal(spell, caster, t).is_err(),
        )
    }

    /// CR 702.47d — `spell` has no target but in its spliced text, and none of those is legal.
    pub(crate) fn only_spliced_targets_and_none_legal(&self, spell: &CardInstance, caster: usize, x: u32, targets: &[Target]) -> bool {
        let mut left = (0..spell.spliced_effects.len())
            .filter_map(|i| self.spliced_target_illegal(spell, i, caster, x, targets))
            .peekable();
        left.peek().is_some() && left.all(|gone| gone)
    }

    /// The auto-picked target for `spell`'s slot 0 that its own qualities can
    /// reach: a protected pick is passed over for the next (the spell's
    /// analogue of `auto_target_for_ability`). `None` when none is left.
    pub(crate) fn auto_target_for_spell(&self, spell: &CardInstance, controller: usize) -> Option<Target> {
        self.auto_target_for_spell_effect(spell, &spell.definition.effect, controller)
    }

    /// [`auto_target_for_spell`](Self::auto_target_for_spell) for one mode's `eff`.
    pub(crate) fn auto_target_for_spell_effect(
        &self,
        spell: &CardInstance,
        eff: &crate::effect::Effect,
        controller: usize,
    ) -> Option<Target> {
        let mut avoid = vec![spell.id];
        let mut t = self.auto_target_for_effect_avoiding_set(eff, controller, &avoid)?;
        loop {
            if self.spell_quality_rejection(spell, controller, &t).is_none() {
                return Some(t);
            }
            let Target::Permanent(id) = t else { return None };
            if avoid.contains(&id) || avoid.len() > 8 {
                return None;
            }
            avoid.push(id);
            t = self.auto_target_for_effect_avoiding_set(eff, controller, &avoid)?;
        }
    }

    /// CR 707.10c — "for each other object that spell could target": the
    /// targets `enumerate_legal_targets` lists that `spell`'s own qualities
    /// can reach (a pro-red creature gets no copy of a red spell).
    pub(crate) fn enumerate_spell_copy_targets(
        &self,
        spell: &CardInstance,
        eff: &crate::effect::Effect,
        controller: usize,
    ) -> Vec<Target> {
        let mut out = self.enumerate_legal_targets(eff, controller);
        out.retain(|t| self.spell_quality_rejection(spell, controller, t).is_none());
        out
    }

    /// CR 601.2c / 609.3 — an effect's "cast it" whose chosen target `card_id`
    /// can't reach (and no re-pick can replace) is a cast that can't happen: the
    /// effect skips it instead of raising mid-resolution, before anything is paid.
    pub(crate) fn cast_target_unreachable(
        &self,
        card_id: CardId,
        caster: usize,
        target: Option<&Target>,
        additional: &[Target],
    ) -> bool {
        let Some(spell) = self.find_card_anywhere(card_id) else { return false };
        (match target {
            Some(t) => {
                self.spell_target_legal(spell, caster, t).is_err() && self.auto_target_for_spell(spell, caster).is_none()
            }
            // No target named for a spell that needs one: a cast only if one
            // exists (Bloodbraid Elf cascading into Flame Slash on an empty
            // board cast it targetless, firing its cast triggers).
            None => additional.is_empty() && self.needs_a_target_none_exists(spell, caster),
        }) || additional.iter().any(|t| self.spell_target_legal(spell, caster, t).is_err())
    }

    /// A non-modal spell whose first target is required and has no legal
    /// choice anywhere. A modal root names its target per mode, so it isn't read.
    fn needs_a_target_none_exists(&self, spell: &CardInstance, caster: usize) -> bool {
        use crate::effect::Effect;
        let e = &spell.definition.effect;
        !matches!(e, Effect::ChooseMode(_) | Effect::ChooseN { .. } | Effect::Escalate { .. })
            && e.requires_target()
            && !e.target_slot_optional(0, None)
            && self.auto_target_for_spell(spell, caster).is_none()
    }

    /// Every chosen slot of a spell being cast (`target` then `additional`).
    pub(crate) fn spell_targets_legal(
        &self,
        spell: &CardInstance,
        caster: usize,
        target: Option<&Target>,
        additional: &[Target],
    ) -> Result<(), GameError> {
        target.into_iter().chain(additional).try_for_each(|t| self.spell_target_legal(spell, caster, t))?;
        // CR 119.4 — and the life they bill (Terror of the Peaks), which `finalize_cast` pays.
        let life = super::actions::life_tax_for_spell(self, caster, target, additional);
        if self.cost_life_payable(caster, life) { Ok(()) } else { Err(GameError::InsufficientLife) }
    }
}
