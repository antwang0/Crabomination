//! The per-turn entry tallies, taken once a permanent is on the battlefield by every entry
//! path (a resolving spell, a token mint, an effect move, a persist / undying return) from its
//! computed types. Before, the resolving-spell and persist paths emitted only `PermanentEntered`
//! (Celebration saw tokens only — two creature spells never turned Goddric on), and the token and
//! move paths read the printed line before the object existed.

use super::GameState;

impl GameState {
    /// CR 603.6a — landfall reads the permanent as it entered: an object that is a land on the
    /// battlefield (computed — a creature under Ashaya, a Saproling under Life and Limb) is a land
    /// entering, whatever put it there. `play_land` emits its own `LandPlayed`.
    pub(crate) fn land_entry_event(&self, card_id: crate::card::CardId) -> Option<super::GameEvent> {
        let c = self.battlefield_find(card_id)?;
        self.computed_has_card_type(c, crate::card::CardType::Land).then_some(super::GameEvent::LandPlayed {
            player: c.controller,
            card_id,
            played: false,
            from_hand: false,
        })
    }

    /// Count `card_id` (already on the battlefield, as-enters replacements applied) toward its
    /// controller's entry tallies, by its computed types (CR 613.1d: a creature under Ashaya
    /// entered as a land, a reanimated Clone as what it copied). Every entry path calls this.
    pub(crate) fn tally_permanent_entry(&mut self, card_id: crate::card::CardId) {
        use crate::card::CardType as T;
        let Some(c) = self.battlefield_find(card_id) else { return };
        let p = c.controller;
        let (creature, land, artifact) =
            (self.computed_is_creature(c), self.computed_has_card_type(c, T::Land), self.computed_has_card_type(c, T::Artifact));
        // A creature entering under Ygra is a Food artifact (CR 613.1d).
        let food = artifact && self.permanent_has_artifact_subtype(c, crate::card::ArtifactSubtype::Food);
        let kinds = entry_kinds(&c.definition);
        let pl = &mut self.players[p];
        if creature && !pl.creatures_entered_this_turn.contains(&card_id) {
            pl.creatures_entered_this_turn.push(card_id);
        }
        if artifact {
            pl.artifacts_entered_this_turn += 1;
        }
        if food {
            pl.foods_entered_this_turn += 1;
        }
        if land {
            pl.lands_entered_this_turn += 1;
        } else {
            pl.nonland_permanents_entered_this_turn += 1;
        }
        self.apply_kind_entry(p, kinds);
    }

    fn apply_kind_entry(&mut self, p: usize, (mount_or_vehicle, equipment_or_spacecraft): (bool, bool)) {
        if mount_or_vehicle {
            self.players[p].mounts_vehicles_entered_this_turn += 1;
        }
        if equipment_or_spacecraft {
            self.players[p].equipment_spacecraft_entered_this_turn += 1;
        }
    }
}

/// (Mount or Vehicle, Equipment or Spacecraft) — off the printed definition.
fn entry_kinds(def: &crate::card::CardDefinition) -> (bool, bool) {
    use crate::card::ArtifactSubtype as A;
    (
        def.has_creature_type(crate::card::CreatureType::Mount) || def.is_vehicle(),
        def.subtypes.artifact_subtypes.iter().any(|t| matches!(t, A::Equipment | A::Spacecraft)),
    )
}
