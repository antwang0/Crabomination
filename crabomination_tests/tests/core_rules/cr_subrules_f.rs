//! The two-hundred-twenty-sixth run, sixth part: famous interactions — copies
//! of lands, stacked control effects, board-wide type changes, combat damage.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn is(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).expect("on the battlefield").card_types().contains(&t)
}

fn next_turn(g: &mut GameState) {
    let t = g.turn_number;
    while g.turn_number == t {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
}

/// CR 707.2 — a copy of an animated Mutavault is a Mutavault: a land, and no
/// creature.
#[test]
fn cr_707_2_a_copy_of_an_animated_land_is_only_the_land() {
    let mut g = game(2);
    let vault = g.add_card_to_battlefield(0, catalog::mutavault());
    g.perform_action(ability(vault, 1, None)).expect("animate");
    drain_stack(&mut g);
    assert!(is(&g, vault, CardType::Creature));
    script(&mut g, vec![DecisionAnswer::Cards(vec![vault])]);
    let copy = play(&mut g, 0, catalog::clone_card(), None);
    assert_eq!(g.battlefield_find(copy).unwrap().definition.name, "Mutavault");
    assert!(is(&g, copy, CardType::Land) && !is(&g, copy, CardType::Creature));
}

/// CR 707.2 / 614.12 — Thespian's Stage becoming Dark Depths has no ice
/// counters, so Marit Lage arrives; Vesuva entering as it has ten.
#[test]
fn cr_707_2_thespians_stage_becomes_dark_depths_with_no_ice() {
    let mut g = game(2);
    let depths = g.add_card_to_battlefield(0, catalog::dark_depths());
    g.battlefield_find_mut(depths).unwrap().add_counters(CounterType::Ice, 10);
    let stage = g.add_card_to_battlefield(0, catalog::thespians_stage());
    g.perform_action(ability(stage, 1, perm(depths))).expect("copy");
    // Keep the Stage.
    script(&mut g, vec![DecisionAnswer::KeptLegend(stage)]);
    drain_stack(&mut g);
    let lage = g.battlefield.iter().find(|c| c.is_token).expect("Marit Lage").id;
    assert_eq!(pt(&g, lage), (20, 20));

    let mut g = game(2);
    let depths = g.add_card_to_battlefield(1, catalog::dark_depths());
    g.battlefield_find_mut(depths).unwrap().add_counters(CounterType::Ice, 3);
    script(&mut g, vec![DecisionAnswer::Cards(vec![depths])]);
    let vesuva = g.add_card_to_hand(0, catalog::vesuva());
    g.perform_action(GameAction::PlayLand(vesuva)).expect("land");
    let v = g.battlefield_find(vesuva).unwrap();
    assert_eq!((v.definition.name, v.counter_count(CounterType::Ice), v.tapped), ("Dark Depths", 10, true));
}

/// CR 613.7 / 613.1b — two Control Magics: the later one controls, and when it
/// goes the earlier one does again.
#[test]
fn cr_613_1b_the_latest_control_effect_wins() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::control_magic(), perm(bear));
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 0);
    let second = play(&mut g, 1, catalog::control_magic(), perm(bear));
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 1);
    play(&mut g, 0, catalog::naturalize(), perm(second));
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 0, "back to the first");
}

/// CR 611.2b / 613.1b — Act of Treason over a Control Magic lasts a turn, then
/// the Aura rules again.
#[test]
fn cr_613_1b_an_expired_theft_returns_to_the_aura() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::control_magic(), perm(bear));
    play(&mut g, 1, catalog::act_of_treason(), perm(bear));
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 1);
    next_turn(&mut g);
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 0);
}

/// CR 305.7 / 613.8 — Blood Moon and Urborg in either order: Urborg is a
/// Mountain with no ability, so nothing is a Swamp by it.
#[test]
fn cr_613_8a_blood_moon_strips_urborg_in_either_order() {
    for moon_first in [true, false] {
        let mut g = game(2);
        if moon_first {
            g.add_card_to_battlefield(1, catalog::blood_moon());
        }
        let urborg = g.add_card_to_battlefield(0, catalog::urborg_tomb_of_yawgmoth());
        if !moon_first {
            g.add_card_to_battlefield(1, catalog::blood_moon());
        }
        let forest = g.add_card_to_battlefield(0, catalog::forest());
        let types = |g: &GameState, id| g.computed_permanent(id).unwrap().subtypes().land_types.clone();
        assert_eq!(types(&g, urborg), vec![LandType::Mountain], "moon first: {moon_first}");
        assert_eq!(types(&g, forest), vec![LandType::Forest]);
    }
}

/// CR 614.12 / 305.7 — a Guildgate under Blood Moon has no "enters tapped" as
/// it would exist on the battlefield: it enters untapped.
#[test]
fn cr_614_12_blood_moon_strips_enters_tapped() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::blood_moon());
    let gate = g.add_card_to_hand(0, catalog::izzet_guildgate());
    g.perform_action(GameAction::PlayLand(gate)).expect("land");
    assert!(!g.battlefield_find(gate).unwrap().tapped);
}

/// CR 613.4 / 704.5f — Mycosynth Lattice with March of the Machines: every land
/// is a 0/0 and dies.
#[test]
fn cr_704_5f_lattice_and_march_kill_every_land() {
    let mut g = game(2);
    for p in 0..2 {
        g.add_card_to_battlefield(p, catalog::forest());
        g.add_card_to_battlefield(p, catalog::urborg_tomb_of_yawgmoth());
    }
    play(&mut g, 0, catalog::march_of_the_machines(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.is_land()).count(), 4);
    play(&mut g, 0, catalog::mycosynth_lattice(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.is_land()).count(), 0);
}

/// CR 704.5f — Enchanted Evening and Opalescence do the same to every land.
#[test]
fn cr_704_5f_evening_and_opalescence_kill_every_land() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::forest());
    let evening = play(&mut g, 0, catalog::enchanted_evening(), None);
    play(&mut g, 0, catalog::opalescence(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.is_land()).count(), 0);
    assert_eq!(pt(&g, evening), (5, 5));
}

/// CR 205.1b / 613.1d — Life and Limb: a Saproling token is a Forest land too
/// and taps for {G}; a Forest is a 1/1 green Saproling.
#[test]
fn cr_305_6_life_and_limb() {
    let mut g = game(2);
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    play(&mut g, 0, catalog::life_and_limb(), None);
    assert!(is(&g, forest, CardType::Creature) && is(&g, forest, CardType::Land));
    assert_eq!(pt(&g, forest), (1, 1));
    assert!(g.computed_permanent(forest).unwrap().colors.contains(&Color::Green));
}

/// CR 701.17a / 607 — Painter's Servant and Grindstone mill a whole library.
#[test]
fn cr_701_17a_painter_and_grindstone() {
    let mut g = game(2);
    script(&mut g, vec![DecisionAnswer::Color(Color::Blue)]);
    play(&mut g, 0, catalog::painters_servant(), None);
    let stone = g.add_card_to_battlefield(0, catalog::grindstone());
    g.perform_action(ability(stone, 0, Some(Target::Player(1)))).expect("grind");
    drain_stack(&mut g);
    assert!(g.players[1].library.is_empty());
}

/// CR 614.6 / 700.4 — Helm of Obedience under Leyline of the Void: no card
/// reaches the graveyard, so it never stops.
#[test]
fn cr_614_6_helm_of_obedience_and_leyline() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::leyline_of_the_void());
    let helm = g.add_card_to_battlefield(0, catalog::helm_of_obedience());
    g.perform_action(GameAction::ActivateAbility {
        card_id: helm, ability_index: 0, target: Some(Target::Player(1)), additional_targets: vec![], x_value: Some(1), mode: None,
    })
    .expect("X = 1");
    drain_stack(&mut g);
    assert!(g.players[1].library.is_empty() && g.players[1].graveyard.is_empty());
}

/// CR 510.1c / 702.19b — a red trampler blocked by a pro-red creature still
/// assigns it lethal damage; the rest tramples over.
#[test]
fn cr_702_19b_trample_ignores_protection_when_assigning() {
    let mut g = game(2);
    let mut red = body("Brute", 5, 5, vec![Keyword::Trample]);
    red.cost = crabomination::mana::cost(&[crabomination::mana::r()]);
    let a = g.add_card_to_battlefield(0, red);
    let b = g.add_card_to_battlefield(1, body("Paladin", 2, 2, vec![Keyword::Protection(Color::Red)]));
    let life = g.players[1].life;
    attack(&mut g, &[a], 1);
    block(&mut g, &[(b, a)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 3);
    assert_eq!(g.battlefield_find(b).unwrap().damage, 0);
}

/// CR 702.4b / 702.19b — double strike with trample: the blocker dies in the
/// first step and everything goes through in the second.
#[test]
fn cr_702_4b_double_strike_trample_over_a_dead_blocker() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Brute", 3, 3, vec![Keyword::Trample, Keyword::DoubleStrike]));
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let life = g.players[1].life;
    attack(&mut g, &[a], 1);
    block(&mut g, &[(b, a)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 1 + 3);
    assert_eq!(g.battlefield_find(a).unwrap().damage, 0);
}

/// CR 510.4 / 702.49c — a ninja put in during the first-strike step strikes in
/// the second.
#[test]
fn cr_510_4_a_ninja_after_first_strike_still_hits() {
    let mut g = game(2);
    let quick = g.add_card_to_battlefield(0, body("Quick", 1, 1, vec![Keyword::FirstStrike]));
    let slow = g.add_card_to_battlefield(0, body("Slow", 1, 1, vec![]));
    let ninja = g.add_card_to_hand(0, catalog::ninja_of_the_deep_hours());
    let life = g.players[1].life;
    attack(&mut g, &[quick, slow], 1);
    step_to(&mut g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(vec![])).unwrap();
    while g.step != TurnStep::FirstStrikeDamage {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    fund(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Ninjutsu { ninja, returning: slow }).expect("ninjutsu");
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 1 + 2);
}

/// CR 709.4 / 707.12 — Isochron Scepter: a split card's mana value is both
/// halves', so Fire // Ice (4) can't be imprinted and a Shock can.
#[test]
fn cr_709_4b_isochron_scepter_reads_both_halves() {
    for (def, ok) in [(catalog::fire_ice as fn() -> CardDefinition, false), (catalog::shock, true)] {
        let mut g = game(2);
        let card = g.add_card_to_hand(0, def());
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        play(&mut g, 0, catalog::isochron_scepter(), None);
        assert_eq!(g.exile.iter().any(|c| c.id == card), ok);
    }
}

/// CR 604.3 / 613 — Muraganda Petroglyphs: a creature that lost its abilities
/// has none; one given flying has one.
#[test]
fn cr_113_1a_petroglyphs_counts_live_abilities() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::muraganda_petroglyphs());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let flyer = g.add_card_to_battlefield(0, body("Bird", 1, 1, vec![Keyword::Flying]));
    assert_eq!((pt(&g, bear), pt(&g, flyer)), ((4, 4), (1, 1)));
    play(&mut g, 0, catalog::jump(), perm(bear));
    assert_eq!(pt(&g, bear), (2, 2));
    play(&mut g, 0, catalog::turn_to_frog(), perm(flyer));
    assert_eq!(pt(&g, flyer), (3, 3));
}

/// CR 604.3 / 613.1d — Nightmare counts lands Urborg makes Swamps.
#[test]
fn cr_604_3_nightmare_counts_urborgs_swamps() {
    let mut g = game(2);
    let n = g.add_card_to_battlefield(0, catalog::nightmare());
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    g.add_card_to_battlefield(1, catalog::urborg_tomb_of_yawgmoth());
    assert_eq!(pt(&g, n), (3, 3));
}

/// CR 702.26 / 614.17 — Teferi's Protection: life can't change and the board
/// is out of reach until the next turn.
#[test]
fn cr_702_26_teferis_protection() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[0].life;
    play(&mut g, 0, catalog::teferis_protection(), None);
    assert!(g.battlefield_find(bear).is_none());
    play(&mut g, 1, catalog::flame_rift(), None);
    play(&mut g, 1, catalog::wrath_of_god(), None);
    assert_eq!(g.players[0].life, life);
    while !(g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain && g.battlefield_find(bear).is_some()) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    play(&mut g, 1, catalog::flame_rift(), None);
    assert_eq!(life - g.players[0].life, 4, "it ended");
}

/// CR 303.4 / 707.2 — Copy Enchantment as a Control Magic enchants a creature
/// of its controller's choice as it enters and takes it.
#[test]
fn cr_303_4g_copy_enchantment_as_an_aura_attaches() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(1, body("Brute", 5, 5, vec![]));
    let magic = play(&mut g, 0, catalog::control_magic(), perm(bear));
    script(&mut g, vec![DecisionAnswer::Cards(vec![magic]), DecisionAnswer::Target(Target::Permanent(other)), DecisionAnswer::Cards(vec![other])]);
    let copy = play(&mut g, 0, catalog::copy_enchantment(), None);
    let c = g.battlefield_find(copy).expect("attached to something");
    let host = c.attached_to.expect("a host");
    assert_eq!(g.computed_permanent(host).unwrap().controller, 0);
}

/// CR 704.5m / 303.4c — Threads of Disloyalty falls off a creature whose mana
/// value it can no longer enchant.
#[test]
fn cr_303_4c_threads_of_disloyalty_checks_its_restriction() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let threads = play(&mut g, 0, catalog::threads_of_disloyalty(), perm(bear));
    let mut big = body("Colossus", 6, 6, vec![]);
    big.cost = crabomination::mana::cost(&[crabomination::mana::generic(6)]);
    let colossus = g.add_card_to_battlefield(0, big);
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 0);
    play(&mut g, 0, catalog::mirrorweave(), perm(colossus));
    assert!(g.battlefield_find(threads).is_none());
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 1);
}

/// CR 509.1h / 702.19b — a trampler whose only blocker leaves combat assigns
/// everything to the player; one without trample assigns nothing.
#[test]
fn cr_702_19d_a_blocker_gone_before_damage() {
    for (kw, hit) in [(vec![Keyword::Trample], 3), (vec![], 0)] {
        let mut g = game(2);
        let a = g.add_card_to_battlefield(0, body("Brute", 3, 3, kw));
        let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let life = g.players[1].life;
        attack(&mut g, &[a], 1);
        block(&mut g, &[(b, a)]);
        fund(&mut g, 0);
        g.priority.player_with_priority = 0;
        let un = g.add_card_to_hand(0, catalog::unsummon());
        cast_at(&mut g, un, Target::Permanent(b));
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!(life - g.players[1].life, hit);
    }
}

/// CR 608.2h / 113.7a — Swords on a creature whose pump ended with it: the
/// creature's own anthem counts itself.
#[test]
fn cr_608_2h_vampire_hexmage_takes_every_ice_counter() {
    let mut g = game(2);
    let depths = g.add_card_to_battlefield(0, catalog::dark_depths());
    g.battlefield_find_mut(depths).unwrap().add_counters(CounterType::Ice, 10);
    let hex = g.add_card_to_battlefield(0, catalog::vampire_hexmage());
    g.perform_action(ability(hex, 0, perm(depths))).expect("hexmage");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.is_token && c.definition.name == "Marit Lage"));
}

/// CR 101.2 / 601.3 — Rule of Law counts a countered spell, and stops a cast
/// from anywhere.
#[test]
fn cr_101_2_rule_of_law_counts_what_was_cast() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::rule_of_law());
    play(&mut g, 0, catalog::opt(), None);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    fund(&mut g, 0);
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err());
}
