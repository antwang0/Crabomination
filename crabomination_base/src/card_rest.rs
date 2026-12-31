//! The [`CardInstance`] state its by-name wire struct leaves out: per-turn
//! tallies, untap locks, cast riders, notes. Listed once; `every_card_field_
//! is_on_the_wire` fails on a field in neither list, so a new one can't be
//! dropped from a reloaded game unnoticed.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::card::{
    AttackBan, CardDefinition, CardId, CardInstance, CounterType, CreatureType, PlaneswalkerSubtype, Sector,
};
use crate::copyvec::CopyVec;

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

macro_rules! rest {
    ($($f:ident: $t:ty,)*) => {
        #[derive(Clone, Default, Serialize, Deserialize)]
        #[serde(default)]
        pub(crate) struct CardRest {
            $(#[serde(skip_serializing_if = "is_default")] $f: $t,)*
            #[serde(skip_serializing_if = "Vec::is_empty")]
            damaged_players_this_game: Vec<usize>,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            damaged_permanents_this_game: Vec<CardId>,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            damage_by_source_name_this_turn: Vec<(String, u32)>,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            devoured: Vec<CardInstance>,
            #[serde(skip_serializing_if = "Option::is_none", with = "crate::def_wire::opt")]
            pre_grant_definition: Option<Arc<CardDefinition>>,
        }

        impl CardRest {
            pub(crate) fn of(c: &CardInstance) -> Self {
                Self {
                    $($f: c.$f.clone(),)*
                    damaged_players_this_game: c.damaged_players_this_game.to_vec(),
                    damaged_permanents_this_game: c.damaged_permanents_this_game.to_vec(),
                    damage_by_source_name_this_turn:
                        c.damage_by_source_name_this_turn.iter().map(|(n, d)| (n.to_string(), *d)).collect(),
                    devoured: c.devoured.clone(),
                    pre_grant_definition: c.pre_grant_definition.clone(),
                }
            }

            /// Each field is written only where it differs: a cold one would
            /// otherwise unshare the group on every card.
            pub(crate) fn restore(self, c: &mut CardInstance) {
                $(if c.$f != self.$f { c.$f = self.$f; })*
                if !self.damaged_players_this_game.is_empty() {
                    c.damaged_players_this_game = self.damaged_players_this_game.into();
                }
                if !self.damaged_permanents_this_game.is_empty() {
                    c.damaged_permanents_this_game = self.damaged_permanents_this_game.into();
                }
                if !self.damage_by_source_name_this_turn.is_empty() {
                    c.damage_by_source_name_this_turn = self
                        .damage_by_source_name_this_turn
                        .into_iter()
                        .map(|(n, d)| (crate::static_str_serde::intern(n), d))
                        .collect();
                }
                if !self.devoured.is_empty() {
                    c.devoured = self.devoured;
                }
                if self.pre_grant_definition.is_some() {
                    c.pre_grant_definition = self.pre_grant_definition;
                }
            }
        }

        #[cfg(test)]
        const REST: &[&str] = &[
            $(stringify!($f),)*
            "damaged_players_this_game", "damaged_permanents_this_game", "damage_by_source_name_this_turn",
            "devoured", "pre_grant_definition",
        ];
    };
}

rest! {
    unearthed: bool,
    pile_left: Option<CardId>,
    damaged_by_this_turn: CopyVec<[CardId; 4]>,
    damage_by_source_this_turn: CopyVec<[(CardId, u32); 2]>,
    cast_converted: bool,
    entered_by_cast: bool,
    feather_exile_return: bool,
    plot_on_resolve: bool,
    exile_on_resolve_counter: Option<CounterType>,
    suspend_on_resolve: u8,
    bottom_on_leave_stack: bool,
    exile_with_on_resolve: Option<CardId>,
    cast_with_treasure_mana: bool,
    cast_treasure_mana: u8,
    cast_marked_mana: u8,
    cast_artifact_mana: u8,
    cast_desert_mana: u8,
    cast_cave_mana: u8,
    cast_snow_mana: u8,
    cast_snow_colors: u8,
    cast_opponent_picks: u8,
    cast_creature_mana: u8,
    put_onto_battlefield_by: Option<CardId>,
    bounce_at_next_untap: bool,
    cost_tapped: Option<CardId>,
    dealt_deathtouch_damage: bool,
    dealt_damage_this_turn: bool,
    dealt_noncombat_damage_this_turn: bool,
    has_dealt_damage: bool,
    damage_dealt_to_this_turn: u32,
    excess_damage_this_turn: u32,
    combat_damager_controller: Option<usize>,
    regeneration_shields: u32,
    cant_regenerate_this_turn: bool,
    regeneration_control_grant: Option<usize>,
    regeneration_draws: Vec<u8>,
    tapped_to_pay_this_turn: Vec<CardId>,
    second_land_type: Option<crate::card::LandType>,
    skip_next_untap: bool,
    untap_skip_seat: Option<u8>,
    untap_skips_after_next: u8,
    untap_locked_while_present: Option<CardId>,
    untap_lock_controller: Option<u8>,
    attack_ban: AttackBan,
    must_block: Option<CardId>,
    damage_prevention_off_eot: bool,
    sector: Option<Sector>,
    sprocket: u8,
    mashed: bool,
    spree_modes: Vec<u8>,
    cast_division: Vec<u32>,
    stored_die_results: Vec<u8>,
    chosen_numbers: Vec<u8>,
    noted_creature_types: Vec<CreatureType>,
    chosen_planeswalker_type: Option<PlaneswalkerSubtype>,
    attach_on_entry: bool,
    muted: bool,
    exile_note: Option<(u32, u64, u8)>,
    keyword_counters_ts: u64,
    attacked_this_turn: bool,
    attacked_own_turn: bool,
    times_attacked_this_turn: u8,
    times_attacked_this_game: u16,
    turn_up_discount: u8,
    foretold_at: u32,
    attacked_players: u16,
    attacked_last_turn: bool,
    blocked_this_turn: bool,
    tapped_this_turn: bool,
    tapped_again_this_turn: bool,
    in_library: bool,
    entered_from_library: bool,
    tapped_at_turn_start: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The field names of `card.rs`'s struct opened by `head`.
    fn fields(head: &str) -> Vec<&'static str> {
        let body = include_str!("card.rs").split_once(head).expect("the struct is in card.rs").1;
        body.split_once("\n}\n")
            .expect("the struct ends")
            .0
            .lines()
            .filter_map(|l| l.strip_prefix("    "))
            .filter(|l| !l.starts_with(['/', '#', ' ']))
            .filter_map(|l| l.split_once(':'))
            .map(|(name, _)| name.rsplit(' ').next().unwrap_or(name))
            .collect()
    }

    /// A field absent from the wire is absent from a remote bot's position, a
    /// loaded debug export and a replayed record (2026-12-21: 57 were).
    #[test]
    fn every_card_field_is_on_the_wire() {
        // The definition (by name or `def_wire`), its stashed faces (rebuilt
        // from the flags) and the handle's own plumbing.
        const BY_NAME: &[&str] = &[
            "definition", "cold", "cold_written", "data", "front_face", "prototype_printed", "unflipped_def",
            "face_up_def", "licid_creature_def",
        ];
        let wire = fields("struct CardInstanceWire {");
        assert!(wire.len() > 100, "the wire struct was found: {}", wire.len());
        for head in ["pub struct CardData {", "pub struct CardCold {", "pub struct CardInstance {"] {
            let own = fields(head);
            assert!(own.len() > 10, "{head} was found");
            for f in own {
                assert!(
                    wire.contains(&f) || REST.contains(&f) || BY_NAME.contains(&f),
                    "{head} {f}: list it in `card_rest.rs` (or the wire struct)",
                );
            }
        }
    }

    /// A definition the registry can't give back travels with the card, and
    /// so does the state only [`CardRest`] lists.
    #[test]
    fn an_unregistered_token_round_trips_with_its_tallies() {
        let def = CardDefinition { name: "Nowhere", power: 7, toughness: 2, ..Default::default() };
        let mut c = CardInstance::new(CardId(3), def, 1);
        c.is_token = true;
        c.skip_next_untap = true;
        c.regeneration_shields = 2;
        c.spree_modes = vec![0, 2];
        c.damage_by_source_name_this_turn.push(("Blazing Effigy", 3));
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.len() < 6_000, "a token's definition travels as its differences ({} bytes)", json.len());
        let back: CardInstance = serde_json::from_str(&json).unwrap();
        assert_eq!((back.definition.name, back.definition.power, back.definition.toughness), ("Nowhere", 7, 2));
        assert_eq!((back.skip_next_untap, back.regeneration_shields), (true, 2));
        assert_eq!(back.spree_modes, vec![0, 2]);
        assert_eq!(back.damage_by_source_name_this_turn.as_slice(), &[("Blazing Effigy", 3)]);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }
}
