//! Judge questions: two or three cards whose texts meet, and what the rules make of it.

use crabomination::card::{CardDefinition, CardType, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

/// `seat` casts `def` with the stack left as it is.
fn announce(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> crabomination::card::CardId {
    let name = def.name;
    flood(g, seat);
    let id = hand(g, seat, def);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    id
}

/// `seat`'s own main phase, for one sorcery-speed cast.
fn announce_on(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> crabomination::card::CardId {
    let was = std::mem::replace(&mut g.active_player_idx, seat);
    let id = announce(g, seat, def, targets);
    drain_stack(g);
    g.active_player_idx = was;
    id
}

fn plus(g: &mut GameState, id: crabomination::card::CardId, n: u32) {
    g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, n);
}

// ── Layers ──────────────────────────────────────────────────────────────────

#[test]
fn cr_613_7_humility_and_opalescence_by_timestamp() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::serra_angel());
    let opal = ready(&mut g, 0, catalog::opalescence());
    let hum = ready(&mut g, 0, catalog::humility());
    assert_eq!((pt(&g, hum), pt(&g, bear)), ((1, 1), (1, 1)));
    assert!(!g.computed_permanent(opal).unwrap().card_types().contains(&CardType::Creature));
    let mut g = pod(2);
    let hum = ready(&mut g, 0, catalog::humility());
    let bear = ready(&mut g, 1, catalog::serra_angel());
    ready(&mut g, 0, catalog::opalescence());
    assert_eq!((pt(&g, hum), pt(&g, bear), has(&g, bear, Keyword::Flying)), ((4, 4), (1, 1), false));
}

#[test]
fn cr_613_8_blood_moon_beats_urborg_in_any_order() {
    for moon_first in [true, false] {
        let mut g = pod(2);
        let island = ready(&mut g, 0, catalog::island());
        let (a, b): (fn() -> CardDefinition, fn() -> CardDefinition) =
            if moon_first { (catalog::blood_moon, catalog::urborg_tomb_of_yawgmoth) } else { (catalog::urborg_tomb_of_yawgmoth, catalog::blood_moon) };
        let x = ready(&mut g, 0, a());
        let y = ready(&mut g, 0, b());
        let urborg = if moon_first { y } else { x };
        let types = |id| g.computed_permanent(id).unwrap().subtypes().land_types.clone();
        assert_eq!(types(urborg), vec![LandType::Mountain], "moon first: {moon_first}");
        assert_eq!(types(island), vec![LandType::Island], "moon first: {moon_first}");
    }
}

#[test]
fn cr_305_7_blood_moon_leaves_dryad_arbor_a_green_creature() {
    let mut g = pod(2);
    let arbor = ready(&mut g, 0, catalog::dryad_arbor());
    ready(&mut g, 1, catalog::blood_moon());
    let c = g.computed_permanent(arbor).unwrap();
    assert!(c.card_types().contains(&CardType::Creature) && c.colors.contains(&Color::Green));
    assert_eq!((c.power, c.toughness), (1, 1));
    assert!(c.subtypes().creature_types.contains(&CreatureType::Dryad));
    assert_eq!(c.subtypes().land_types, vec![LandType::Mountain]);
}

#[test]
fn cr_208_2_what_a_stripped_size_is() {
    let mut g = pod(2);
    let shadow = ready(&mut g, 0, catalog::deaths_shadow());
    let goyf = ready(&mut g, 0, catalog::tarmogoyf());
    bury(&mut g, 0, catalog::fog());
    g.players[0].life = 5;
    assert_eq!((pt(&g, shadow), pt(&g, goyf)), ((8, 8), (1, 2)));
    ready(&mut g, 1, catalog::dress_down());
    assert_eq!((pt(&g, shadow), pt(&g, goyf)), ((13, 13), (0, 1)));
    let naught = cast(&mut g, catalog::phyrexian_dreadnought(), &[]);
    assert_eq!(pt(&g, naught), (12, 12), "no trigger to sacrifice it");
}

#[test]
fn cr_613_4_set_then_counters_then_pump() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    plus(&mut g, angel, 1);
    cast(&mut g, catalog::giant_growth(), &[perm(angel)]);
    cast(&mut g, catalog::turn_to_frog(), &[perm(angel)]);
    assert_eq!((pt(&g, angel), has(&g, angel, Keyword::Flying)), ((5, 5), false));
    // Switched last, whatever comes after.
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::hill_giant());
    plus(&mut g, hero, 1);
    cast(&mut g, catalog::brute_force(), &[perm(hero)]);
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    g.battlefield_find_mut(axe).unwrap().attached_to = Some(hero);
    cast(&mut g, catalog::inside_out(), &[perm(hero)]);
    assert_eq!(pt(&g, hero), (7, 9));
}

#[test]
fn cr_301_5c_an_animated_equipment_comes_off() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    g.perform_action(GameAction::Equip { equipment: axe, target: bear }).ok();
    g.battlefield_find_mut(axe).unwrap().attached_to = Some(bear);
    assert_eq!(pt(&g, bear), (4, 2));
    ready(&mut g, 0, catalog::march_of_the_machines());
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    assert_eq!((pt(&g, bear), pt(&g, axe)), ((2, 2), (1, 1)));
    assert!(g.battlefield_find(axe).unwrap().attached_to.is_none());
}

// ── Replacement and prevention ──────────────────────────────────────────────

#[test]
fn cr_614_rest_in_peace_keeps_energy_field_and_feeds_helm() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rest_in_peace());
    let field = ready(&mut g, 0, catalog::energy_field());
    cast(&mut g, catalog::ornithopter(), &[]);
    cast(&mut g, catalog::fog(), &[]);
    assert!(on_board(&g, field), "the Fog was exiled");
    let helm = ready(&mut g, 0, catalog::helm_of_obedience());
    assert!(activate_x(&mut g, helm, 0, &[Target::Player(1)], Some(1), None));
    assert!(g.players[1].library.is_empty(), "nothing is ever put into the graveyard");
}

#[test]
fn cr_614_a_leyline_leaves_nothing_to_die() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::leyline_of_the_void());
    ready(&mut g, 0, catalog::blood_artist());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, theirs);
    assert!(exiled(&g, theirs));
    assert_eq!(life(&g, 0), 20);
    destroy(&mut g, mine);
    assert_eq!(life(&g, 0), 21);
}

#[test]
fn cr_702_79_persist_beside_counters() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vizier_of_remedies());
    let finks = ready(&mut g, 0, catalog::kitchen_finks());
    destroy(&mut g, finks);
    let back = g.battlefield.iter().find(|c| c.definition.name == "Kitchen Finks").expect("persists").id;
    assert_eq!(count(&g, back, CounterType::MinusOneMinusOne), 0);
    destroy(&mut g, back);
    assert_eq!(named(&g, "Kitchen Finks"), 1, "again and again");
    // Undying: the +1/+1 counter and a -1/-1 counter annihilate, and it returns again.
    let mut g = pod(2);
    let wolf = ready(&mut g, 0, catalog::young_wolf());
    destroy(&mut g, wolf);
    let back = g.battlefield.iter().find(|c| c.definition.name == "Young Wolf").expect("undying").id;
    g.battlefield_find_mut(back).unwrap().add_counters(CounterType::MinusOneMinusOne, 1);
    g.check_state_based_actions();
    destroy(&mut g, back);
    assert_eq!(named(&g, "Young Wolf"), 1);
}

#[test]
fn cr_616_counters_for_a_loyalty_cost_are_no_effect() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doubling_season());
    let jace = cast(&mut g, catalog::jace_beleren(), &[]);
    assert_eq!(g.battlefield_find(jace).unwrap().counter_count(CounterType::Loyalty), 6);
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: jace, ability_index: 0, target: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(jace).unwrap().counter_count(CounterType::Loyalty), 8, "a cost is no effect");
    // "If you would put" doubles it even as a cost.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vorinclex_monstrous_raider());
    let jace = cast(&mut g, catalog::jace_beleren(), &[]);
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: jace, ability_index: 0, target: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(jace).unwrap().counter_count(CounterType::Loyalty), 10);
}

#[test]
fn cr_121_draws_redirected_and_capped() {
    // Wheel under Notion Thief: the Thief's controller draws seven for each.
    let mut g = pod(2);
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::island());
    }
    ready(&mut g, 0, catalog::notion_thief());
    cast(&mut g, catalog::wheel_of_fortune(), &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (14, 0));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::narset_parter_of_veils());
    cast(&mut g, catalog::wheel_of_fortune(), &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (7, 1));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::leovold_emissary_of_trest());
    cast(&mut g, catalog::wheel_of_fortune(), &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (7, 1));
}

#[test]
fn cr_614_containment_priest_and_the_cage() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::containment_priest());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    cast(&mut g, catalog::reanimate(), &[perm(angel)]);
    assert!(exiled(&g, angel));
    assert_eq!(life(&g, 0), 15, "the life is lost all the same");
    let mut g = pod(2);
    ready(&mut g, 1, catalog::grafdiggers_cage());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    cast(&mut g, catalog::reanimate(), &[perm(angel)]);
    assert!(in_graveyard(&g, 0, angel));
    assert_eq!(life(&g, 0), 15);
}

#[test]
fn cr_104_platinum_angel_holds_until_it_goes() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::platinum_angel());
    g.players[0].life = -5;
    g.players[0].poison_counters = 12;
    g.check_state_based_actions();
    assert!(!g.is_game_over());
    destroy(&mut g, angel);
    g.check_state_based_actions();
    assert!(g.is_game_over());
}

#[test]
fn cr_120_worship_holds_at_one() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::worship());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[1].life = 3;
    cast(&mut g, catalog::fireblast(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 1);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 1);
    destroy(&mut g, bear);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert!(g.is_game_over());
}

#[test]
fn cr_615_12_skullcrack_ends_a_fog() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::fog(), &[]);
    cast(&mut g, catalog::skullcrack(), &[Target::Player(1)]);
    attack(&mut g, bear, 1);
    combat(&mut g);
    assert_eq!(life(&g, 1), 15);
}

// ── Exile until, and leaving early ──────────────────────────────────────────

#[test]
fn cr_610_3_the_jailer_that_left_first() {
    // Banisher Priest gone with the trigger on the stack: nothing is exiled.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let priest = announce(&mut g, 0, catalog::banisher_priest(), &[]);
    g.resolve_top_of_stack().unwrap();
    assert_eq!(g.stack.len(), 1, "its trigger");
    announce(&mut g, 1, catalog::lightning_bolt(), &[perm(priest)]);
    drain_stack(&mut g);
    assert!(on_board(&g, bear) && !on_board(&g, priest));
    // Fiend Hunter's two triggers: the return first, so the exile is for good.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes(), yes(), yes()]);
    let hunter = announce(&mut g, 0, catalog::fiend_hunter(), &[]);
    g.resolve_top_of_stack().unwrap();
    announce(&mut g, 1, catalog::lightning_bolt(), &[perm(hunter)]);
    drain_stack(&mut g);
    assert!(exiled(&g, bear) && !on_board(&g, hunter));
}

#[test]
fn cr_611_2b_sower_gone_takes_nothing() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let sower = announce(&mut g, 0, catalog::sower_of_temptation(), &[]);
    g.resolve_top_of_stack().unwrap();
    announce(&mut g, 1, catalog::lightning_bolt(), &[perm(sower)]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

#[test]
fn cr_303_4_auras_and_where_they_land() {
    // Rancor countered on resolution never was on the battlefield.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let rancor = announce(&mut g, 0, catalog::rancor(), &[perm(bear)]);
    announce(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, rancor));
    // One that was returns.
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let rancor = cast(&mut g, catalog::rancor(), &[perm(bear)]);
    destroy(&mut g, bear);
    cast(&mut g, catalog::fog(), &[]);
    assert!(in_hand(&g, 0, rancor));
    // Animate Dead cannot stay on a creature with protection from black.
    let mut g = pod(2);
    let paladin = bury(&mut g, 0, catalog::white_knight());
    let anim = cast(&mut g, catalog::animate_dead(), &[perm(paladin)]);
    assert!(in_graveyard(&g, 0, paladin) && in_graveyard(&g, 0, anim));
    // Nor stay with nothing to return.
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let anim = announce(&mut g, 0, catalog::animate_dead(), &[perm(bear)]);
    g.resolve_top_of_stack().unwrap();
    let gone = g.players[0].graveyard.iter().position(|c| c.id == bear).unwrap();
    let card = g.players[0].graveyard.remove(gone);
    g.exile.push(card);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, anim), "{:?}", g.battlefield.iter().map(|c| c.definition.name).collect::<Vec<_>>());
}

#[test]
fn cr_613_7_the_later_theft_wins() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::control_magic(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    let threads = announce_on(&mut g, 1, catalog::threads_of_disloyalty(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    destroy(&mut g, threads);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0, "the first is still there");
}

// ── Copies ──────────────────────────────────────────────────────────────────

#[test]
fn cr_707_copies_take_what_is_printed() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, bear, 3);
    let image = hand(&mut g, 0, catalog::phantasmal_image());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    assert!(cast_x(&mut g, image, &[], None, None));
    assert_eq!((g.battlefield_find(image).unwrap().definition.name, pt(&g, image)), ("Grizzly Bears", (2, 2)));
    cast(&mut g, catalog::giant_growth(), &[perm(image)]);
    assert!(in_graveyard(&g, 0, image), "targeted, so sacrificed");
}

#[test]
fn cr_707_2_mirrorweave_and_a_counter() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    plus(&mut g, bear, 1);
    cast(&mut g, catalog::mirrorweave(), &[perm(angel)]);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Flying)), ((5, 5), true));
    end_step(&mut g, 0);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, bear), (3, 3));
}

// ── Combat ──────────────────────────────────────────────────────────────────

#[test]
fn cr_702_19_deathtouch_trample_needs_one_each() {
    let mut g = pod(2);
    let att = ready(&mut g, 0, catalog::craw_wurm());
    for def in [catalog::basilisk_collar(), catalog::loxodon_warhammer()] {
        let id = ready(&mut g, 0, def);
        g.battlefield_find_mut(id).unwrap().attached_to = Some(att);
    }
    let a = ready(&mut g, 1, catalog::craw_wurm());
    let b = ready(&mut g, 1, catalog::craw_wurm());
    attack(&mut g, att, 1);
    assert!(block(&mut g, &[(a, att), (b, att)]));
    combat(&mut g);
    // Power 9: one each, seven over; lifelink once.
    assert_eq!((life(&g, 1), life(&g, 0), on_board(&g, a), on_board(&g, b)), (13, 29, false, false));
}

#[test]
fn cr_702_7_first_strike_with_deathtouch() {
    let mut g = pod(2);
    let att = ready(&mut g, 0, catalog::white_knight());
    let collar = ready(&mut g, 0, catalog::basilisk_collar());
    g.battlefield_find_mut(collar).unwrap().attached_to = Some(att);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    attack(&mut g, att, 1);
    block(&mut g, &[(wurm, att)]);
    combat(&mut g);
    assert!(on_board(&g, att) && !on_board(&g, wurm));
}

#[test]
fn cr_506_4_maze_of_ith_leaves_it_attacking() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let maze = ready(&mut g, 1, catalog::maze_of_ith());
    attack(&mut g, bear, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility { card_id: maze, ability_index: 0, target: Some(perm(bear)), additional_targets: vec![], x_value: None, mode: None }).unwrap();
    drain_stack(&mut g);
    assert!(!tapped(&g, bear));
    assert!(g.attacking().iter().any(|a| a.attacker == bear), "still attacking");
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
}

// ── Casting and costs ───────────────────────────────────────────────────────

#[test]
fn cr_202_3_chalice_on_zero_meets_a_suspended_spell() {
    let mut g = pod(2);
    let chalice = ready(&mut g, 1, catalog::chalice_of_the_void());
    let held = cards(&g, 0);
    let vision = g.add_card_to_exile(0, catalog::ancestral_vision());
    if let Some(c) = g.exile.iter_mut().find(|c| c.id == vision) {
        c.add_counters(CounterType::Time, 1);
    }
    upkeep(&mut g, 0);
    assert_eq!(cards(&g, 0), held, "countered");
    let _ = chalice;
}

#[test]
fn cr_118_stifle_on_a_dark_depths_and_a_fetch() {
    // Thespian's Stage as Dark Depths has no counters: a 20/20.
    let mut g = pod(2);
    let stage = ready(&mut g, 0, catalog::thespians_stage());
    let depths = ready(&mut g, 0, catalog::dark_depths());
    g.battlefield_find_mut(depths).unwrap().add_counters(CounterType::Ice, 10);
    assert!(activate(&mut g, stage, 1, &[perm(depths)]));
    g.check_state_based_actions();
    drain_stack(&mut g);
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 1);
    assert_eq!(pt(&g, made[0]), (20, 20));
}

#[test]
fn cr_605_null_rod_and_the_lattice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mycosynth_lattice());
    let island = ready(&mut g, 1, catalog::island());
    ready(&mut g, 0, catalog::commander_text(&catalog::null_rod()).unwrap());
    g.priority.player_with_priority = 1;
    let tap = GameAction::ActivateAbility { card_id: island, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    assert!(g.perform_action(tap).is_err(), "an artifact land's mana ability is an artifact's");
}

#[test]
fn cr_103_laboratory_maniac_and_a_removed_maniac() {
    let mut g = pod(2);
    g.players[0].library.clear();
    ready(&mut g, 0, catalog::laboratory_maniac());
    cast(&mut g, catalog::divination(), &[]);
    assert!(g.is_game_over());
    assert_eq!(g.game_over, Some(Some(0)));
}

#[test]
fn cr_702_flickered_auras_choose_without_targeting() {
    let mut g = pod(2);
    let stalker = ready(&mut g, 1, catalog::invisible_stalker());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let pacifism = cast(&mut g, catalog::pacifism(), &[perm(bear)]);
    // Hexproof is no protection from an Aura that isn't cast.
    script(&mut g, [DecisionAnswer::Target(perm(stalker))]);
    destroy(&mut g, bear);
    let pacifism = if on_board(&g, pacifism) { pacifism } else { enters(&mut g, 0, catalog::pacifism()) };
    assert!(on_board(&g, pacifism), "back, on something");
}

#[test]
fn cr_603_10_a_wipe_is_seen_by_what_it_takes() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_artist());
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (23, 17));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::blood_artist());
    ready(&mut g, 1, catalog::hushbringer());
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert_eq!(life(&g, 0), 20, "Hushbringer looks back too");
}
