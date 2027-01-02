//! CR 707.10 — "a copy of a spell … copies … all decisions made for it,
//! including modes, targets, the value of X, and additional or alternative
//! costs", and an effect of the copy that refers to objects used to pay its
//! costs uses the original's (Fling's discarded card). Every copy is a fresh
//! `CardInstance`, so these per-cast fields are carried over explicitly.
//! Not copied: anything about mana actually spent (a copy has none — converge
//! is 0, the 2015-08-25 rulings) and whether the spell was CAST (it wasn't).

use crate::card::CardInstance;

/// The per-cast decisions a copy inherits.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CastChoices {
    kicked: bool,
    kick_count: u32,
    kicked_options: Vec<u8>,
    spree_modes: Vec<u8>,
    entwined: bool,
    bargained: bool,
    gift_promised: bool,
    squad_count: u32,
    split_cast: Option<u8>,
    cast_discarded_mana_value: Option<u32>,
    cast_collected_evidence: bool,
    /// A type chosen as a cost was paid (Celestial Reunion's behold).
    chosen_creature_type: Option<crate::card::CreatureType>,
    /// The alternative cost paid (CR 702.74a evoke, 702.109a dash, 702.152a
    /// blitz, warp, CR 702.176 impending, CR 701.28 converted): the copy's
    /// token is sacrificed / returned / exiled as the card's permanent is.
    evoked: bool,
    dashed: bool,
    blitzed: bool,
    warped: bool,
    cast_converted: bool,
    impending_counters: u32,
    /// CR 601.2d — the announced split.
    #[serde(default)]
    cast_division: Vec<u32>,
    /// How many of its targets an opponent chose.
    #[serde(default)]
    cast_opponent_picks: u8,
    /// The permanent tapped for the original's cost (Swallow Whole).
    #[serde(default)]
    cost_tapped: Option<crate::card::CardId>,
}

impl CastChoices {
    /// The cost's discarded mana value, read while the spell resolves out of
    /// every zone (`Value::CastDiscardedManaValue`).
    pub(crate) fn discarded_mana_value(&self) -> Option<u32> {
        self.cast_discarded_mana_value
    }

    pub(crate) fn of(c: &CardInstance) -> Self {
        Self {
            kicked: c.kicked,
            kick_count: c.kick_count,
            kicked_options: c.kicked_options.clone(),
            spree_modes: c.spree_modes.clone(),
            entwined: c.entwined,
            bargained: c.bargained,
            gift_promised: c.gift_promised,
            squad_count: c.squad_count,
            split_cast: c.split_cast,
            cast_discarded_mana_value: c.cast_discarded_mana_value,
            cast_collected_evidence: c.cast_collected_evidence,
            chosen_creature_type: c.chosen_creature_type,
            evoked: c.evoked,
            dashed: c.dashed,
            blitzed: c.blitzed,
            warped: c.warped,
            cast_converted: c.cast_converted,
            impending_counters: c.impending_counters,
            cast_division: c.cast_division.clone(),
            cast_opponent_picks: c.cast_opponent_picks,
            cost_tapped: c.cost_tapped,
        }
    }

    /// Stamp the decisions onto a fresh copy. A spell cast with none of them
    /// (nearly all) writes nothing.
    pub(crate) fn apply(&self, c: &mut CardInstance) {
        if *self == Self::default() {
            return;
        }
        c.kicked = self.kicked;
        c.kick_count = self.kick_count;
        c.kicked_options = self.kicked_options.clone();
        c.spree_modes = self.spree_modes.clone();
        c.entwined = self.entwined;
        c.bargained = self.bargained;
        c.gift_promised = self.gift_promised;
        c.squad_count = self.squad_count;
        c.split_cast = self.split_cast;
        c.cast_discarded_mana_value = self.cast_discarded_mana_value;
        c.cast_collected_evidence = self.cast_collected_evidence;
        c.chosen_creature_type = self.chosen_creature_type;
        c.evoked = self.evoked;
        c.dashed = self.dashed;
        c.blitzed = self.blitzed;
        c.warped = self.warped;
        c.cast_converted = self.cast_converted;
        c.cast_division = self.cast_division.clone();
        c.cast_opponent_picks = self.cast_opponent_picks;
        if c.cost_tapped != self.cost_tapped {
            c.cost_tapped = self.cost_tapped;
        }
        c.impending_counters = self.impending_counters;
    }
}

impl CastChoices {
    pub(crate) fn chosen_creature_type(&self) -> Option<crate::card::CreatureType> {
        self.chosen_creature_type
    }
}

impl crate::game::GameState {
    /// What one shot of `effect` spends on the permanent it aims at, for the
    /// copy-spread default: a removal shot takes the whole object, a fixed or
    /// X damage shot its amount. `None` for every other effect (keep aim).
    fn copy_shot_weight(effect: &crate::effect::Effect, x: u32) -> Option<u32> {
        use crate::effect::{Effect, Value};
        match effect {
            Effect::Destroy { .. } | Effect::Exile { .. } => Some(u32::MAX),
            Effect::Move { to: crate::effect::ZoneDest::Hand(_), .. } => Some(u32::MAX),
            Effect::DealDamage { amount: Value::Const(n), .. } => Some((*n).max(0) as u32),
            Effect::DealDamage { amount: Value::XFromCost, .. } => Some(x),
            _ => None,
        }
    }

    /// Storm-style copies (CR 702.40a storm — printed, granted by Prismari or
    /// "the next instant or sorcery" — gravestorm, spell-storm) a cast of
    /// `card` by `seat` would put on the stack now.
    pub(crate) fn storm_copy_estimate(&self, card: &crate::card::CardInstance, seat: usize) -> usize {
        use crate::card::{Keyword, KeywordSlice};
        let kw = &card.definition.keywords;
        let spell = card.definition.is_instant() || card.definition.is_sorcery();
        let granted = spell
            && (self.players[seat].next_is_spell_storm_this_turn
                || self.emblem_statics(seat).any(|e| matches!(e, crate::effect::StaticEffect::GrantStormToISSpells))
                || self.battlefield.iter().any(|c| {
                    c.controller == seat
                        && self
                            .live_statics(c)
                            .iter()
                            .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::GrantStormToISSpells))
                }));
        if granted || kw.has_kw(&Keyword::Storm) {
            self.spells_cast_this_turn as usize
        } else if kw.has_kw(&Keyword::Gravestorm) {
            self.permanents_to_graveyard_this_turn as usize
        } else if kw.has_kw(&Keyword::SpellStorm) {
            self.players[seat].instants_or_sorceries_cast_this_turn as usize
        } else {
            0
        }
    }

    /// Whether an optional free cast of `card` by `seat` would stack spells
    /// past [`crate::recommend::STACK_GATE`], its storm copies counted:
    /// Displacer Kitten re-blinking Etali, Primal Conqueror under Prismari's
    /// granted storm stacked 697 objects (6 seats 32351 game 1582, 549 s).
    pub(crate) fn free_cast_overflows_stack(&self, card: crate::card::CardId, seat: usize) -> bool {
        let stacked = self.stack_spell_count();
        stacked >= crate::recommend::STACK_GATE
            || self.find_card_anywhere(card).is_some_and(|c| {
                stacked + 1 + self.storm_copy_estimate(c, seat) >= crate::recommend::STACK_GATE
            })
    }

    /// Bot default for the next storm-style copy (CR 702.40a "you may choose
    /// new targets for the copies"): once the shots already `aimed` at the
    /// original's opposing permanent cover it — any removal, or damage summing
    /// to lethal (CR 120.6) — default to another opposing permanent so the
    /// rest don't fizzle on a dead target (CR 608.2b), and not one protected
    /// from the original `spell` (CR 702.16b).
    pub(crate) fn storm_copy_default(
        &self,
        def: &crate::card::CardDefinition,
        spell: crate::card::CardId,
        caster: usize,
        original: &Option<crate::game::types::Target>,
        aimed: &[(crate::card::CardId, u32)],
        x: u32,
    ) -> Option<crate::game::types::Target> {
        use crate::game::types::Target;
        let Some(weight) = Self::copy_shot_weight(&def.effect, x) else {
            return original.clone();
        };
        let Some(Target::Permanent(first)) = original else {
            return original.clone();
        };
        let covered = |s: &Self, id: crate::card::CardId, aimed: &[(crate::card::CardId, u32)]| {
            let spent = aimed.iter().filter(|(a, _)| *a == id).fold(0u32, |n, (_, w)| n.saturating_add(*w));
            spent > 0 && (weight == u32::MAX || s.lethal_damage_needed(id, false).is_none_or(|need| spent >= need))
        };
        if covered(self, *first, aimed) {
            let mut avoid = vec![crate::card::CardId(u32::MAX)];
            avoid.extend(aimed.iter().map(|(a, _)| *a).filter(|a| covered(self, *a, aimed)));
            match self.auto_target_for_trigger_xc(&def.effect, caster, &avoid, x, 0, spell) {
                Some(Target::Permanent(other))
                    if self.battlefield_find(other).is_some_and(|c| !self.same_team(c.controller, caster)) =>
                {
                    Some(Target::Permanent(other))
                }
                _ => original.clone(),
            }
        } else {
            original.clone()
        }
    }

    /// Record one shot (the original or a copy) at `target` for
    /// [`Self::storm_copy_default`].
    pub(crate) fn note_copy_aim(
        def: &crate::card::CardDefinition,
        x: u32,
        target: &Option<crate::game::types::Target>,
        aimed: &mut Vec<(crate::card::CardId, u32)>,
    ) {
        if let (Some(w), Some(crate::game::types::Target::Permanent(id))) = (Self::copy_shot_weight(&def.effect, x), target) {
            aimed.push((*id, w));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::catalog;

    /// CR 702.40a — storm counts every spell cast before it this turn, and
    /// Prismari grants it to instants and sorceries: the cast gate's stack
    /// estimate (`--a dflt` 7 seats 32093 game 25 stacked 526 spells).
    #[test]
    fn cr_702_40a_storm_copies_are_estimated_printed_or_granted() {
        let mut g = crate::game::multi_player_game(3);
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        let shot = g.add_card_to_hand(0, catalog::grapeshot());
        g.spells_cast_this_turn = 5;
        let est = |g: &crate::game::GameState, id| g.storm_copy_estimate(g.find_card_anywhere(id).unwrap(), 0);
        assert_eq!((est(&g, bolt), est(&g, shot)), (0, 5));
        g.add_card_to_battlefield(0, catalog::prismari_the_inspiration());
        assert_eq!(est(&g, bolt), 5, "granted");
        assert_eq!(g.storm_copy_estimate(g.find_card_anywhere(bolt).unwrap(), 1), 0, "only its controller's");
    }

    /// CR 702.40a — a headless free cast is declined when its storm copies
    /// would stack past the gate (Etali under Prismari: 697 stack objects, 6
    /// seats 32351 game 1582); an unstormed spell still goes.
    #[test]
    fn cr_702_40a_a_free_cast_whose_storm_copies_overflow_the_stack_is_declined() {
        let mut g = crate::game::multi_player_game(3);
        let bolt = g.add_card_to_exile(0, catalog::lightning_bolt());
        g.spells_cast_this_turn = crate::recommend::STACK_GATE as u32;
        assert!(g.auto_free_cast_ok(0, bolt));
        g.add_card_to_battlefield(0, catalog::prismari_the_inspiration());
        assert!(!g.auto_free_cast_ok(0, bolt));
        g.spells_cast_this_turn = 5;
        assert!(g.auto_free_cast_ok(0, bolt));
    }
}
