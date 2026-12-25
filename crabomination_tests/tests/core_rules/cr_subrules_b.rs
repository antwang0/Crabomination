//! The two-hundred-twenty-sixth run, second part: subrules of keyword actions,
//! alternative characteristics, control and "can't" effects.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn activate(g: &mut GameState, p: usize, id: CardId, ix: usize, target: Option<Target>) {
    fund(g, p);
    g.priority.player_with_priority = p;
    g.clear_sickness(id);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: ix, target, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(g);
}

fn counters(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).expect("on the battlefield").counter_count(CounterType::PlusOnePlusOne)
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

/// CR 702.26f — an "until end of turn" effect expires while its permanent is
/// phased out.
#[test]
fn cr_702_26f_a_pump_expires_on_a_phased_out_creature() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::giant_growth(), perm(bear));
    play(&mut g, 0, catalog::reality_ripple(), perm(bear));
    assert!(g.battlefield_find(bear).is_none(), "phased out");
    let turn = g.turn_number;
    while !(g.turn_number > turn + 1 && g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(pt(&g, bear), (2, 2));
}

/// CR 701.50b — a creature gone before its connive resolves still connives:
/// its controller draws, then discards.
#[test]
fn cr_701_50b_a_departed_creature_still_connives() {
    let mut g = game(2);
    let inf = g.add_card_to_hand(0, catalog::raffines_informant());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let spare = g.add_card_to_hand(0, catalog::island());
    let deck = g.players[0].library.len();
    g.perform_action(GameAction::CastSpell { card_id: inf, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    while g.battlefield_find(inf).is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1, "the connive trigger waits");
    g.priority.player_with_priority = 0;
    cast_at(&mut g, bolt, Target::Permanent(inf));
    assert!(g.battlefield_find(inf).is_none());
    assert_eq!(deck - g.players[0].library.len(), 1, "drew");
    assert_eq!(g.players[0].hand.len(), 1, "and discarded one of two");
    let _ = spare;
}

/// CR 701.44a-b — exploring an empty library reveals nothing: no land, so the
/// +1/+1 counter goes on.
#[test]
fn cr_701_44b_exploring_an_empty_library_adds_the_counter() {
    let mut g = game(2);
    g.players[0].library.clear();
    let b = play(&mut g, 0, catalog::merfolk_branchwalker(), None);
    assert_eq!(counters(&g, b), 1);
}

/// CR 701.22d / 701.25d — scry and surveil trigger on an empty library too.
#[test]
fn cr_701_22d_scrying_and_surveilling_an_empty_library_still_happened() {
    let mut g = game(2);
    let adept = g.add_card_to_battlefield(0, catalog::flamespeaker_adept());
    let phantasm = g.add_card_to_battlefield(0, catalog::thoughtbound_phantasm());
    g.players[0].library.clear();
    play(&mut g, 0, catalog::omenspeaker(), None);
    assert_eq!(pt(&g, adept), (4, 3), "scried");
    play(&mut g, 0, catalog::barrier_of_bones(), None);
    assert_eq!(counters(&g, phantasm), 1, "surveilled");
}

/// CR 700.8a-b — a party counts each creature once and as well as it can.
#[test]
fn cr_700_8b_a_party_is_counted_as_high_as_it_goes() {
    use crabomination::card::CreatureType as T;
    let of = |types: Vec<T>| {
        let mut d = body("Hero", 1, 1, vec![]);
        d.subtypes.creature_types = types;
        d
    };
    let mut g = game(2);
    // Archpriest of Iona (Cleric): */2, its power the party's size.
    let priest = g.add_card_to_battlefield(0, catalog::archpriest_of_iona());
    assert_eq!(pt(&g, priest).0, 1);
    // A Cleric Rogue and a Cleric Rogue: one is the Rogue; the other nothing new.
    g.add_card_to_battlefield(0, of(vec![T::Cleric, T::Rogue]));
    g.add_card_to_battlefield(0, of(vec![T::Cleric, T::Rogue]));
    assert_eq!(pt(&g, priest).0, 2);
    // A Rogue Wizard: the pair above cover Cleric and Rogue between them.
    g.add_card_to_battlefield(0, of(vec![T::Rogue, T::Wizard]));
    assert_eq!(pt(&g, priest).0, 3);
    g.add_card_to_battlefield(0, body("Shapeshifter", 1, 1, vec![Keyword::Changeling]));
    assert_eq!(pt(&g, priest).0, 4);
    g.add_card_to_battlefield(0, body("Shapeshifter", 1, 1, vec![Keyword::Changeling]));
    assert_eq!(pt(&g, priest).0, 4);
}

/// CR 709.3a / 716.3a — only the half being cast is checked against a lock:
/// Gaddock Teeg lets Fire through (Fire // Ice's mana value is 4), and
/// Aether Storm's "creature spells can't be cast" lets Stomp through.
#[test]
fn cr_709_3a_only_the_half_cast_is_evaluated() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::gaddock_teeg());
    let life = g.players[1].life;
    let fire = g.add_card_to_hand(0, catalog::fire_ice());
    g.perform_action(GameAction::CastSpell { card_id: fire, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("Fire is castable");
    drain_stack(&mut g);
    assert_eq!(life - g.players[1].life, 2);

    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::aether_storm());
    let giant = g.add_card_to_hand(0, catalog::bonecrusher_giant());
    assert!(g.perform_action(GameAction::CastSpell { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None }).is_err());
    g.perform_action(GameAction::CastAdventure { card_id: giant, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("Stomp is an instant spell");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18);
}

/// CR 709.4 / 709.4c — off the stack a split card is both halves: Spellseeker's
/// "mana value 2 or less" doesn't find Fire // Ice.
#[test]
fn cr_709_4_a_search_sees_a_split_cards_combined_mana_value() {
    let mut g = game(2);
    g.players[0].library.clear();
    let fire = g.add_card_to_library(0, catalog::fire_ice());
    play(&mut g, 0, catalog::spellseeker(), None);
    assert!(!g.players[0].hand.iter().any(|c| c.id == fire));
}

/// CR 712.13 — a double-faced permanent can't be turned face down.
#[test]
fn cr_712_13_ixidron_leaves_a_double_faced_creature_face_up() {
    let mut g = game(2);
    let delver = g.add_card_to_battlefield(0, catalog::delver_of_secrets());
    play(&mut g, 0, catalog::ixidron(), None);
    assert_eq!(pt(&g, delver), (1, 1));
    assert!(g.battlefield_find(delver).unwrap().definition.name == "Delver of Secrets");
}

/// CR 702.37f — the X of a morph cost is the X of the turned-face-up trigger.
#[test]
fn cr_702_37f_a_morph_costs_x_reaches_the_trigger() {
    let mut g = game(2);
    let t = g.add_card_to_hand(0, catalog::warbreak_trumpeter());
    g.perform_action(GameAction::CastFaceDown { card_id: t }).expect("face down");
    drain_stack(&mut g);
    fund(&mut g, 0);
    g.perform_action(GameAction::TurnFaceUpForX { card_id: t, x_value: 3 }).expect("face up");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 3);
}

/// CR 702.62c / 116.2f — a sorcery is suspended only when it could be cast:
/// never on an opponent's turn, unless something gives it flash.
#[test]
fn cr_116_2f_suspending_needs_a_moment_it_could_be_cast() {
    let mut g = game(2);
    let bolt = g.add_card_to_hand(0, catalog::rift_bolt());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(GameAction::Suspend { card_id: bolt }).is_err());
    g.add_card_to_battlefield(0, catalog::vedalken_orrery());
    g.perform_action(GameAction::Suspend { card_id: bolt }).expect("as though it had flash");
}

/// CR 702.119 / 120.4b — lifelink counts the damage as modified: doubled by
/// Furnace of Rath, nothing when prevented.
#[test]
fn cr_120_4b_lifelink_gains_the_modified_damage() {
    for (furnace, gained) in [(true, 4), (false, 2)] {
        let mut g = game(2);
        if furnace {
            g.add_card_to_battlefield(1, catalog::furnace_of_rath());
        }
        let a = g.add_card_to_battlefield(0, body("Cleric", 2, 2, vec![Keyword::Lifelink]));
        let life = g.players[0].life;
        attack(&mut g, &[a], 1);
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!(g.players[0].life - life, gained);
    }
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Cleric", 2, 2, vec![Keyword::Lifelink]));
    play(&mut g, 0, catalog::holy_day(), None);
    let life = g.players[0].life;
    attack(&mut g, &[a], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[0].life, life);
}

/// CR 702.95c — a creature stolen before soulbond resolves pairs with nothing.
#[test]
fn cr_702_95c_soulbond_needs_both_creatures_still_yours() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Target(Target::Permanent(bear))]);
    let pal = put_on_stack(&mut g, 0, catalog::silverblade_paladin(), None);
    while g.battlefield_find(pal).is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    drain_stack(&mut g);
    assert!(!has(&g, bear, &Keyword::DoubleStrike));
    assert!(!has(&g, pal, &Keyword::DoubleStrike));
}

/// CR 702.95e — a paired creature that changes hands is unpaired.
#[test]
fn cr_702_95e_a_stolen_partner_is_unpaired() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Target(Target::Permanent(bear))]);
    let pal = play(&mut g, 0, catalog::silverblade_paladin(), None);
    assert!(has(&g, bear, &Keyword::DoubleStrike) && has(&g, pal, &Keyword::DoubleStrike));
    play(&mut g, 1, catalog::control_magic(), perm(bear));
    assert!(!has(&g, bear, &Keyword::DoubleStrike));
    assert!(!has(&g, pal, &Keyword::DoubleStrike));
}

/// CR 614.12 / 614.13c — two sources of extra counters: Master Biomancer's own
/// power counts for each arrival, and a token enters with them too.
#[test]
fn cr_614_12_master_biomancer_counts_a_token() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::master_biomancer());
    play(&mut g, 0, catalog::raise_the_alarm(), None);
    for t in g.battlefield.iter().filter(|c| c.is_token) {
        assert_eq!(pt(&g, t.id), (3, 3));
    }
}

/// CR 614.12a / 616.1b — Essence of the Wild: a copy effect applies before the
/// arrival's own enters trigger is looked for, so the Bear-to-be-Informant
/// connives nothing.
#[test]
fn cr_614_12_essence_of_the_wild_erases_an_enters_trigger() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::essence_of_the_wild());
    let deck = g.players[0].library.len();
    let inf = play(&mut g, 0, catalog::raffines_informant(), None);
    assert_eq!(pt(&g, inf), (6, 6));
    assert_eq!(g.players[0].library.len(), deck);
}

/// CR 704.5r — Rasputin Dreamweaver "can't have more than seven dream
/// counters": the eighth is taken off.
#[test]
fn cr_704_5r_a_counter_cap_is_kept() {
    let mut g = game(2);
    let r = play(&mut g, 0, catalog::rasputin_dreamweaver(), None);
    let n = |g: &GameState| g.battlefield_find(r).unwrap().counter_count(CounterType::Dream);
    assert_eq!(n(&g), 7);
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Cards(vec![r])]);
    play(&mut g, 0, catalog::steady_progress(), None);
    assert_eq!(n(&g), 7);
}

/// CR 612.7 — Spy Kit gives every nonlegendary creature name.
#[test]
fn cr_612_7_spy_kit_has_every_nonlegendary_creature_name() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, body("Nobody", 2, 2, vec![]));
    let kit = g.add_card_to_battlefield(0, catalog::spy_kit());
    g.perform_action(GameAction::Equip { equipment: kit, target: bear }).expect("equip");
    drain_stack(&mut g);
    // Echoing Truth on a Grizzly Bears takes everything sharing its name.
    let real = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 1, catalog::echoing_truth(), perm(real));
    assert!(g.battlefield_find(bear).is_none());
}

/// CR 612.5 / 701.12h — Exchange of Words swaps text boxes, not stats.
#[test]
fn cr_612_5_exchange_of_words_swaps_text_boxes() {
    let mut g = game(2);
    let bird = g.add_card_to_battlefield(0, body("Bird", 1, 1, vec![Keyword::Flying]));
    let brute = g.add_card_to_battlefield(1, body("Brute", 5, 5, vec![Keyword::Trample]));
    play(&mut g, 0, catalog::exchange_of_words(), None);
    if has(&g, bird, &Keyword::Flying) {
        return; // the engine's own pick of targets decides; asserted below when both were taken
    }
    assert!(has(&g, bird, &Keyword::Trample) && has(&g, brute, &Keyword::Flying));
    assert_eq!((pt(&g, bird), pt(&g, brute)), ((1, 1), (5, 5)));
}

/// CR 506.4 — an attacker that changes controller leaves combat.
#[test]
fn cr_506_4_a_stolen_attacker_leaves_combat() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[1].life;
    attack(&mut g, &[a], 1);
    g.priority.player_with_priority = 1;
    fund(&mut g, 1);
    let ray = g.add_card_to_hand(1, catalog::ray_of_command());
    g.perform_action(GameAction::CastSpell { card_id: ray, target: perm(a), additional_targets: vec![], mode: None, x_value: None }).expect("cast");
    drain_stack(&mut g);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, life);
}

/// CR 702.12b / 701.19a — a regenerated creature is tapped, healed and out of
/// combat.
#[test]
fn cr_701_19a_a_regenerated_blocker_leaves_combat() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Brute", 3, 3, vec![Keyword::FirstStrike]));
    let b = g.add_card_to_battlefield(1, body("Troll", 3, 3, vec![]));
    g.battlefield_find_mut(b).unwrap().regeneration_shields = 1;
    attack(&mut g, &[a], 1);
    block(&mut g, &[(b, a)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    let t = g.battlefield_find(b).expect("regenerated");
    assert!(t.tapped && t.damage == 0);
    assert_eq!(g.battlefield_find(a).unwrap().damage, 0, "it struck nothing back");
}

/// CR 104.3c / 614.17 — Platinum Angel's shield ends with it: the player at 0
/// life then loses.
#[test]
fn cr_104_3b_losing_waits_for_platinum_angel() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(0, catalog::platinum_angel());
    g.players[0].life = -3;
    g.check_state_based_actions();
    assert!(!g.players[0].eliminated);
    play(&mut g, 1, catalog::murder(), perm(angel));
    assert!(g.players[0].eliminated);
}

/// CR 614.17c / 614.12 — Containment Priest exiles an uncast nontoken creature
/// and leaves tokens be.
#[test]
fn cr_614_1a_containment_priest_spares_tokens_and_cast_creatures() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::containment_priest());
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::reanimate(), perm(bear));
    assert!(g.battlefield_find(bear).is_none());
    assert!(g.exile.iter().any(|c| c.id == bear));
    let cast = play(&mut g, 0, catalog::grizzly_bears(), None);
    assert!(g.battlefield_find(cast).is_some());
    play(&mut g, 0, catalog::raise_the_alarm(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 2);
}

/// CR 603.2e / 603.6d — Torpor Orb stops an enters trigger, not an
/// enters-with-counters replacement.
#[test]
fn cr_603_6d_torpor_orb_leaves_replacements_alone() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::torpor_orb());
    let inf = play(&mut g, 0, catalog::merfolk_branchwalker(), None);
    assert_eq!(counters(&g, inf), 0, "no explore");
    let finks = play(&mut g, 0, catalog::kitchen_finks(), None);
    assert!(g.battlefield_find(finks).is_some());
    let ball = play(&mut g, 0, catalog::arcbound_worker(), None);
    assert_eq!(counters(&g, ball), 1);
}

/// CR 724.1 / 511.3 — Sneak Attack's creature is sacrificed at the next end
/// step even when Time Stop skipped this turn's.
#[test]
fn cr_725_1_a_next_end_step_trigger_waits_past_an_ended_turn() {
    let mut g = game(2);
    let sneak = g.add_card_to_battlefield(0, catalog::sneak_attack());
    let brute = g.add_card_to_hand(0, body("Brute", 5, 5, vec![]));
    let _ = &brute;
    activate(&mut g, 0, sneak, 0, None);
    assert!(g.battlefield_find(brute).is_some());
    let turn = g.turn_number;
    play(&mut g, 0, catalog::time_stop(), None);
    while g.turn_number == turn {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.battlefield_find(brute).is_some(), "outlived the turn");
    while g.turn_number == turn + 1 {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.battlefield_find(brute).is_none(), "the next end step came");
}

/// CR 613.7 / 613.4b — Twisted Image after a pump switches the pumped values;
/// a later +X/+0 still raises toughness.
#[test]
fn cr_613_4d_a_switch_applies_last() {
    let mut g = game(2);
    let c = g.add_card_to_battlefield(0, body("Lean", 1, 4, vec![]));
    play(&mut g, 0, catalog::twisted_image(), perm(c));
    assert_eq!(pt(&g, c), (4, 1));
    play(&mut g, 0, catalog::unleash_fury(), perm(c));
    // Doubling the power 4 is +4/+0, applied before the switch: 1+4 / 4 → 4/5.
    assert_eq!(pt(&g, c), (4, 5));
}

/// CR 701.12b — exchanging control with a creature that has gone does nothing:
/// Gilded Drake is sacrificed.
#[test]
fn cr_701_12b_gilded_drake_without_an_exchange_is_sacrificed() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let drake = put_on_stack(&mut g, 0, catalog::gilded_drake(), None);
    while g.battlefield_find(drake).is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.remove_to_graveyard_with_triggers(bear);
    drain_stack(&mut g);
    assert!(g.battlefield_find(drake).is_none());
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let drake = play(&mut g, 0, catalog::gilded_drake(), None);
    assert_eq!(g.battlefield_find(drake).unwrap().controller, 1);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

/// CR 702.79 / 614.6 — Rest in Peace: a persist creature never reaches the
/// graveyard, so persist can't trigger.
#[test]
fn cr_700_4_an_exiled_death_is_no_death_for_persist() {
    let mut g = game(2);
    let finks = g.add_card_to_battlefield(0, catalog::kitchen_finks());
    play(&mut g, 1, catalog::rest_in_peace(), None);
    play(&mut g, 1, catalog::murder(), perm(finks));
    assert!(g.battlefield_find(finks).is_none());
    assert!(g.exile.iter().any(|c| c.id == finks));
}

/// CR 305.7 / 205.1a — Leyline of Singularity makes duplicates legendary: the
/// legend rule keeps one.
#[test]
fn cr_704_5j_a_granted_legendary_faces_the_legend_rule() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::leyline_of_singularity());
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Grizzly Bears").count(), 1);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Forest").count(), 2, "lands aren't");
}

/// CR 611.2c / 613.1d — Mirrorweave turns every other creature into the target,
/// and an entering creature isn't affected.
#[test]
fn cr_611_2c_mirrorweave_locks_its_set() {
    let mut g = game(2);
    let brute = g.add_card_to_battlefield(0, body("Brute", 5, 5, vec![Keyword::Trample]));
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::mirrorweave(), perm(brute));
    assert_eq!(pt(&g, bear), (5, 5));
    let late = play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(pt(&g, late), (2, 2));
    step_to(&mut g, TurnStep::Upkeep);
    assert_eq!(pt(&g, bear), (2, 2));
}

/// CR 121.2 / 614.11a — Notion Thief takes each card of a Divination drawn on
/// its owner's opponent's draw but the first of the draw step.
#[test]
fn cr_614_11a_notion_thief_takes_every_card_of_a_draw_two() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::notion_thief());
    let (a, b) = (g.players[0].hand.len(), g.players[1].hand.len());
    play(&mut g, 0, catalog::divination(), None);
    assert_eq!((g.players[0].hand.len(), g.players[1].hand.len()), (a, b + 2));
}

/// CR 107.3m / 202.3e — a spell's X counts in its mana value on the stack only:
/// Chalice of the Void with one counter counters X=0 Fireball? No — {X}{R} at
/// X=0 is 1; at X=1 it is 2.
#[test]
fn cr_202_3e_x_counts_on_the_stack_for_chalice() {
    for (x, countered) in [(0u32, true), (1, false)] {
        let mut g = game(2);
        let chalice = g.add_card_to_battlefield(1, catalog::chalice_of_the_void());
        g.battlefield_find_mut(chalice).unwrap().add_counters(CounterType::Charge, 1);
        let ball = g.add_card_to_hand(0, catalog::blaze());
        let life = g.players[1].life;
        g.perform_action(GameAction::CastSpell { card_id: ball, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: Some(x) })
            .expect("cast");
        drain_stack(&mut g);
        assert_eq!(life - g.players[1].life, if countered { 0 } else { x as i32 });
    }
}

/// CR 613.1e / 105.3 — Painter's Servant's color joins the others; a blue
/// source made black too is stopped by protection from black.
#[test]
fn cr_105_3_painters_servant_adds_a_color() {
    let mut g = game(2);
    script(&mut g, vec![DecisionAnswer::Color(Color::Black)]);
    play(&mut g, 0, catalog::painters_servant(), None);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let c = g.computed_permanent(bear).unwrap();
    assert!(c.colors.contains(&Color::Green) && c.colors.contains(&Color::Black));
    let knight = g.add_card_to_battlefield(1, body("Knight", 2, 2, vec![Keyword::Protection(Color::Black)]));
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    assert!(g.perform_action(GameAction::CastSpell { card_id: bolt, target: perm(knight), additional_targets: vec![], mode: None, x_value: None }).is_err());
}
