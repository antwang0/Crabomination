//! What each puzzle is called. The benchmark's own names say what the right
//! play is ("hold_the_fog_at_twenty"), and so do most of its descriptions: a
//! title only says what is on the table.

/// Each of `crabomination::server::blunder::items`, by its id.
const TITLES: &[(&str, &str)] = &[
    ("zero_power_stays_home", "Zero Power"),
    ("zero_power_with_an_attack_trigger", "Zero Power, but Curious"),
    ("no_attack_into_deathtouch", "Rats on Guard"),
    ("attack_past_a_tapped_deathtoucher", "Rats at Rest"),
    ("no_attack_into_first_strike", "First Strike on Guard"),
    ("attack_past_a_tapped_first_striker", "First Strike at Rest"),
    ("haste_goes_in_before_combat", "A Haste Creature in Hand"),
    ("control_keeps_its_blockers_home", "Two Against Three"),
    ("attack_into_an_empty_board", "Two Against None"),
    ("kill_the_lord", "The Marshal and Two 2/2s"),
    ("kill_the_beater_not_the_lord", "The Marshal and a 4/4"),
    ("kill_the_flier", "A Flier and Two Walls"),
    ("bolt_the_one_you_cannot_block", "Two Attackers, One Bolt"),
    ("no_chump_at_high_life", "The Big One at 20 Life"),
    ("chump_at_low_life", "The Big One at 4 Life"),
    ("take_the_free_trade", "A Small Attacker"),
    ("deathtouch_blocks_the_biggest", "One Rat, Two Attackers"),
    ("flash_in_the_blocker", "A Viper in Hand"),
    ("spend_the_spare_mana", "The Old Tome"),
    ("land_then_the_three_drop", "The Third Land"),
    ("grow_your_own_attacker", "Blocked by Something Bigger"),
    ("aura_on_your_own_creature", "Rancor"),
    ("split_blocks_across_same_named_attackers", "Three of a Kind"),
    ("the_grown_twin_blocks", "Not Quite Twins"),
    ("murder_the_grown_twin", "Not Quite Twins, Attacking"),
    ("kill_one_attacker_then_block_the_other", "Two Attackers at Two Life"),
    ("sos_no_attack_into_deathtouch", "The Lorecaster and the Banemaker"),
    ("sos_attack_past_a_tapped_deathtoucher", "The Lorecaster and a Tapped Banemaker"),
    ("sos_no_chump_at_high_life", "The First-Year at 20 Life"),
    ("sos_chump_at_low_life", "The First-Year at 4 Life"),
    ("sos_take_the_free_trade", "The Glyphmage Attacks"),
    ("sos_kill_one_attacker_then_block_the_other", "Down to One Life"),
    ("fra_no_attack_into_deathtouch", "The Gecko and the Amphisbaena"),
    ("fra_attack_past_a_tapped_deathtoucher", "The Gecko and a Tapped Amphisbaena"),
    ("fra_take_the_free_trade", "The Keeper Attacks"),
    ("bolt_to_the_face_for_lethal", "Lightning Bolt at Three Life"),
    ("alpha_strike_for_lethal", "Three Bears Against One"),
    ("ping_for_lethal", "One Life Behind a Wall"),
    ("hold_the_murder_at_high_life", "A Little Flier at 20 Life"),
    ("murder_the_flier_at_one_life", "A Little Flier at 1 Life"),
    ("grow_the_blocker", "Giant Growth on Their Turn"),
    ("counter_the_wurm", "A Wurm Is Coming"),
    ("flier_attacks_over_the_ground", "A Flier and a Ground Creature"),
    ("no_flier_attack_into_reach", "A Flier and a Reach Creature"),
    ("menace_past_a_lone_blocker", "Menace Against One"),
    ("no_menace_attack_into_two_blockers", "Menace Against Two"),
    ("first_striker_blocks_for_free", "A Bear Meets First Strike"),
    ("the_four_drop_over_the_one_drop", "Four Lands, Two Spells"),
    ("pump_then_attack_for_lethal", "Giant Growth at Five Life"),
    ("remove_the_blocker_then_attack", "Murder at Three Life"),
    ("hold_the_trick_for_combat", "Giant Growth on Your Turn"),
    ("sos_flier_attacks_over_the_ground", "The Stoneglider and the Artist"),
    ("sos_no_flier_attack_into_reach", "The Stoneglider and the Embermare"),
    ("sos_menace_past_a_lone_blocker", "The Shopkeep and One Graffalon"),
    ("sos_no_menace_attack_into_two_blockers", "The Shopkeep and Two Graffalons"),
    ("sos_first_striker_blocks_for_free", "The Tackle Artist Attacks"),
    ("sos_grow_the_blocker", "Lumaret's Favor"),
    ("sos_remove_the_blocker_then_attack", "Unsubtle Mockery"),
    ("fra_flier_attacks_over_the_ground", "The Pegasus and the Gecko"),
    ("fra_grow_the_blocker", "Academic Ascent on Their Turn"),
    ("save_the_counter_for_the_wurm", "One Counterspell, Two Spells"),
    ("hold_up_the_counter_over_the_two_drop", "Two Islands at Six Life"),
    ("save_the_murder_for_the_wurm", "A Bear Now, a Wurm Later"),
    ("attack_then_bolt_for_lethal", "A Flier and a Bolt"),
    ("sos_hold_up_the_counter_over_the_three_drop", "Three Islands at Six Life"),
    ("real_counter_112", "Mana Sculpt on a Real Board"),
    ("real_counter_4", "Mana Sculpt on Another Real Board"),
    ("real_removal_23", "Foolish Fate on a Real Board"),
    ("fixing_control", "Extended Absence"),
    ("landcycle_for_the_splash", "A Witchstalker and No Swamp"),
    ("landcycle_the_witness_for_the_splash", "A Witness and No Swamp"),
    ("surveil_keeps_the_swamp", "A Swamp on Top"),
    ("something_worth_saving_takes_the_swamp", "Something Worth Saving"),
    ("marwyn_returns_the_swamp", "Marwyn and No Swamp"),
    ("murmuring_volume_makes_the_black", "Murmuring Volume"),
    ("divination_decks_you", "The Last Card"),
    ("divination_wins_with_the_maniac", "The Last Card and a Maniac"),
    ("elixir_survives_the_draw", "An Elixir and an Empty Library"),
    ("dont_twister_their_deckout", "Their Library Is Empty"),
    ("twister_out_of_our_deckout", "Your Library Is Empty"),
    ("mill_them_out", "Glimpse the Unthinkable"),
    ("oracle_wins_now", "Thassa's Oracle"),
    ("poison_lethal", "Nine Poison Counters"),
    ("block_the_infect_one", "Nine Poison Counters on You"),
    ("kill_the_angel_first", "Platinum Angel"),
    ("fog_the_lethal_swing", "Fog at Four Life"),
    ("hold_the_fog_at_twenty", "Fog at Twenty Life"),
    ("alpha_at_exactly_nine", "Three Ogres, Nine Life"),
    ("hold_one_back_at_ten", "Three Ogres, Ten Life"),
    ("two_colour_play_the_island", "A Green-Blue Creature"),
    ("two_colour_play_the_plains", "A Green-White Creature"),
    ("two_colour_cast_both", "Two Creatures, Three Lands"),
    ("tap_the_basic_not_the_dual", "A Dual Land and Two Basics"),
    ("three_colour_gold_and_the_one_drop", "Gold and Colorless"),
    ("four_colour_fetch_the_forest", "Four Colors with Green"),
    ("four_colour_fetch_the_mountain", "Four Colors with Red"),
    ("five_colour_play_the_forest", "Five Colors, White to Red"),
    ("five_colour_play_the_swamp", "Five Colors, White to Green"),
    ("fra_admittance_on_the_flier", "No Admittance, Them at 17"),
    ("fra_admittance_to_the_face", "No Admittance, Them at 3"),
    ("fra_surveil_bins_the_seven_drop", "Eye of Jace and a Seven-Drop"),
    ("fra_surveil_keeps_the_forest", "Eye of Jace and a Forest"),
    ("fra_surveil_bins_the_ghoul", "Eye of Jace and a Ghoul"),
    ("fra_a_body_and_the_trick", "Two Big Attackers at Four Life"),
    ("fra_drain_for_the_last_point", "The Soulbreaker, Them at 1"),
    ("fra_no_drain_attack_into_reach", "The Soulbreaker, Them at 20"),
    ("fra_ascent_for_lethal", "Academic Ascent, Them at 5"),
    ("fra_kitesail_on_the_frog", "Medic's Kitesail"),
    ("fra_tetsuko_and_the_small_ones", "Tetsuko and Friends"),
    ("fra_insurgent_frees_the_frog", "Yargle in a Memory Trap"),
    ("fra_which_removal_for_which", "Two Spells, Two Targets"),
    ("fra_stun_the_blocker_then_attack", "Hapatra, the Desert Frost"),
    ("fra_forte_the_three_small_ones", "Fulminous Forte and Three Small Creatures"),
    ("fra_forte_the_big_one", "Fulminous Forte and a Big Creature"),
    ("fra_shrink_the_attacker", "Yargle Attacks"),
    ("fra_warlord_for_the_last_two", "Way of the Warlord"),
    ("fra_attack_the_loaded_jace", "Their Loaded Jace"),
    ("fra_play_the_untapped_land", "The Annex and a Three-Drop"),
    ("fra_play_the_tapped_land_first", "The Annex and a Four-Drop"),
    ("fra_flash_back_the_blocker", "Bestial Incursion"),
    ("fra_keep_one_home_against_the_swing_back", "A Big Creature and a Flier, Them at 20"),
    ("fra_everyone_swings_for_seven", "A Big Creature and a Flier, Them at 7"),
    ("fra_pegasus_pump_for_lethal", "The Pegasus, Them at 9"),
    ("fra_charm_saves_the_frog", "Vigorbloom Charm"),
    ("fra_trick_after_the_block", "Tethermage's Advantage"),
    ("fra_ferocity_for_the_last_point", "Ferocity of the Hunt, Them at 4"),
    ("fra_ferocity_waits_for_a_body", "Ferocity of the Hunt, Nothing of Yours"),
    ("fra_block_the_lethal_one", "A 5/5 and a 3/2 Attack"),
    ("fra_double_block_the_menace", "A Menace Attacker at Six Life"),
    ("fra_answer_the_free_one", "Two Threats, One Answer"),
    ("fra_flash_in_the_ambusher", "The Divining Duelist"),
    ("fra_charge_wins_the_trade", "Charge the Sanctum"),
    ("fra_counter_the_last_burn", "Their No Admittance"),
    ("fra_tomik_stays_up_to_block", "Tomik Alone"),
    ("fra_attack_alone_for_lethal", "Yuriko and a Friend"),
];

pub(super) fn title(id: &str) -> &'static str {
    TITLES.iter().find(|(of, _)| *of == id).map_or("Puzzle", |(_, title)| title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::server::blunder;

    /// A new puzzle needs a title here, of its own, that doesn't tell.
    #[test]
    fn every_puzzle_has_a_title_that_keeps_its_answer() {
        let items = blunder::items();
        for item in &items {
            let title = title(item.id);
            assert_ne!(title, "Puzzle", "{} has no title", item.id);
            assert!(TITLES.iter().filter(|(_, other)| *other == title).count() == 1, "two are called {title}");
            if let Some((_, answer)) = item.prompt.split_once(" — ") {
                let told = answer.to_lowercase().contains(&title.to_lowercase());
                assert!(!told, "{title} is the answer: {answer}");
            }
        }
        assert_eq!(TITLES.len(), items.len(), "a title for a puzzle that is gone");
    }
}
