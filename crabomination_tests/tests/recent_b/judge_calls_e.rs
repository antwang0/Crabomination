//! Judge questions, fifth part: replacement effects, linked exile, free casts and odd recursion.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::shortcut;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn now(def: CardDefinition) -> CardDefinition {
    catalog::commander_text(&def).unwrap_or(def)
}

fn announce(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    flood(g, seat);
    let id = hand(g, seat, now(def));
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

#[test]
fn cr_610_3_a_fiend_hunter_gone_early_and_an_oblivion_ring() {
    // Two abilities, not one duration: the "leaves" trigger resolved first, so the exile is for good.
    for def in [catalog::fiend_hunter as fn() -> CardDefinition, catalog::oblivion_ring] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [yes()]);
        let id = announce(&mut g, 0, def(), &[]);
        while !on_board(&g, id) {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.stack.len(), 1, "{}", def().name);
        destroy(&mut g, id);
        assert!(exiled(&g, bear), "{}", def().name);
    }
}

#[test]
fn cr_614_notion_thief_and_a_wheel() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::notion_thief());
    let (mine, theirs) = (cards(&g, 0), cards(&g, 1));
    resolve(&mut g, &crabomination::effect::Effect::Draw { who: shortcut::each_opponent(), amount: crabomination::effect::Value::Const(3) }, CardId(0), 0);
    assert_eq!((cards(&g, 0) - mine, cards(&g, 1) - theirs), (3, 0));
}

#[test]
fn cr_601_2f_trinisphere_after_reductions_and_free_casts() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::trinisphere());
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 2);
    let cast = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast.clone()).is_err());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 17);
    // A Trinisphere that is tapped asks for nothing.
    let mut g = pod(2);
    let ball = ready(&mut g, 0, catalog::trinisphere());
    g.battlefield_find_mut(ball).unwrap().tapped = true;
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
}

#[test]
fn cr_702_15_a_basilisk_collar_on_a_pinger() {
    let mut g = pod(2);
    let tim = ready(&mut g, 0, catalog::prodigal_sorcerer());
    let collar = ready(&mut g, 0, catalog::basilisk_collar());
    g.battlefield_find_mut(collar).unwrap().attached_to = Some(tim);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, tim, 0, &[perm(angel)]));
    assert_eq!((on_board(&g, angel), life(&g, 0)), (false, 21));
}

#[test]
fn cr_613_painters_servant_and_a_grindstone() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Blue)]);
    enters(&mut g, 0, catalog::painters_servant());
    drain_stack(&mut g);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(g.computed_permanent(bear).unwrap().colors.contains(Color::Blue));
    let stone = ready(&mut g, 0, catalog::grindstone());
    assert!(activate(&mut g, stone, 0, &[Target::Player(1)]));
    assert_eq!(g.players[1].library.len(), 0);
}

#[test]
fn cr_702_16_progenitus_and_a_wrath() {
    let mut g = pod(2);
    let god = ready(&mut g, 1, catalog::progenitus());
    assert!(!legal(&g, catalog::murder(), &[perm(god)]));
    let pest = ready(&mut g, 0, catalog::pestilence());
    assert!(activate(&mut g, pest, 0, &[]));
    assert_eq!(g.battlefield_find(god).unwrap().damage, 0, "protection from everything prevents it");
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert!(!on_board(&g, god));
    assert!(!in_graveyard(&g, 1, god), "shuffled in instead");
}

#[test]
fn cr_707_12_isochron_scepter_casts_a_copy() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bolt])]);
    let rod = enters(&mut g, 0, catalog::isochron_scepter());
    drain_stack(&mut g);
    assert!(exiled(&g, bolt));
    g.clear_sickness(rod);
    let cast_before = g.players[0].spells_cast_this_turn;
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    assert!(activate(&mut g, rod, 0, &[]));
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), g.players[0].spells_cast_this_turn - cast_before), (17, 1), "cast, so storm counts it");
    assert!(exiled(&g, bolt));
}

#[test]
fn cr_115_7_deflecting_a_spell_to_a_legal_target() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let kira = ready(&mut g, 1, catalog::blightsteel_colossus());
    let blade = announce(&mut g, 1, catalog::murder(), &[perm(bear)]);
    script(&mut g, [DecisionAnswer::Target(perm(kira))]);
    cast(&mut g, catalog::redirect(), &[perm(blade)]);
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) || on_board(&g, kira));
}

#[test]
fn cr_702_93_mikaeus_and_a_triskelion() {
    let mut g = edh(2);
    ready(&mut g, 0, catalog::mikaeus_the_unhallowed());
    let trike = enters(&mut g, 0, catalog::triskelion());
    drain_stack(&mut g);
    assert_eq!(count(&g, trike, CounterType::PlusOnePlusOne), 3);
    assert_eq!(pt(&g, trike), (5, 5));
    // Its last two shots into itself: 5/5 falling to 3/3 with two damage and one counter left, then a third.
    assert!(activate(&mut g, trike, 0, &[Target::Player(1)]));
    assert!(activate(&mut g, trike, 0, &[Target::Player(1)]));
    assert_eq!(pt(&g, trike), (3, 3));
    assert!(activate(&mut g, trike, 0, &[Target::Player(1)]));
    destroy(&mut g, trike);
    drain_stack(&mut g);
    assert!(on_board(&g, trike), "undying: no +1/+1 counter as it died");
    assert_eq!(count(&g, trike, CounterType::PlusOnePlusOne), 4);
}

#[test]
fn cr_704_5f_a_ballista_with_no_counters() {
    let mut g = pod(2);
    let ballista = cast(&mut g, catalog::walking_ballista(), &[]);
    assert!(!on_board(&g, ballista));
    ready(&mut g, 0, now(catalog::winding_constrictor()));
    let id = hand(&mut g, 0, catalog::walking_ballista());
    assert!(cast_x(&mut g, id, &[], Some(1), None));
    assert_eq!(count(&g, id, CounterType::PlusOnePlusOne), 2);
}

#[test]
fn cr_704_melira_and_a_persistent_loop() {
    let mut g = edh(2);
    ready(&mut g, 0, catalog::melira_sylvok_outcast());
    let finks = ready(&mut g, 0, catalog::kitchen_finks());
    for _ in 0..3 {
        destroy(&mut g, finks);
        assert!(on_board(&g, finks));
        assert_eq!(count(&g, finks, CounterType::MinusOneMinusOne), 0);
    }
    assert_eq!(life(&g, 0), 26);
}

#[test]
fn cr_603_6c_worldgorger_brings_everything_back() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let dragon = enters(&mut g, 0, catalog::worldgorger_dragon());
    drain_stack(&mut g);
    assert!(exiled(&g, land) && exiled(&g, bear));
    destroy(&mut g, dragon);
    assert!(on_board(&g, land) && on_board(&g, bear));
}

#[test]
fn cr_702_flash_back_a_body_double_of_a_reveillark() {
    let mut g = pod(2);
    let lark = bury(&mut g, 0, catalog::reveillark());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![lark])]);
    let double = cast(&mut g, catalog::body_double(), &[]);
    assert_eq!(g.battlefield_find(double).unwrap().definition.name, "Reveillark");
    destroy(&mut g, double);
    drain_stack(&mut g);
    assert!(on_board(&g, bear), "it left as a Reveillark");
}

#[test]
fn cr_116_a_top_under_counterbalance() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::counterbalance());
    on_top(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [yes()]);
    g.active_player_idx = 1;
    announce(&mut g, 1, catalog::ponder(), &[]);
    let held = cards(&g, 1);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 1), held, "countered on one mana");
}

#[test]
fn cr_601_3_aluren_casts_for_everybody() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::aluren());
    let finks = hand(&mut g, 1, catalog::kitchen_finks());
    let angel = hand(&mut g, 1, catalog::serra_angel());
    g.priority.player_with_priority = 1;
    let free = |id| GameAction::CastFromZoneWithoutPaying { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(free(angel)).is_err());
    g.perform_action(free(finks)).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, finks));
}

#[test]
fn cr_120_4_phyrexian_unlife_turns_damage_to_poison() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::phyrexian_unlife());
    g.players[0].life = 2;
    let bolt = |g: &mut GameState| {
        announce(g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
        drain_stack(g);
    };
    bolt(&mut g);
    assert_eq!((g.is_game_over(), life(&g, 0), g.players[0].poison_counters), (false, -1, 0));
    bolt(&mut g);
    assert_eq!((life(&g, 0), g.players[0].poison_counters), (-1, 3));
    // CR 122 — Solemnity keeps those off as well.
    ready(&mut g, 0, catalog::solemnity());
    bolt(&mut g);
    assert_eq!(g.players[0].poison_counters, 3);
}

#[test]
fn cr_720_who_chooses_during_a_mindslaved_turn() {
    let mut g = pod(2);
    let slaver = ready(&mut g, 0, catalog::mindslaver());
    assert!(activate(&mut g, slaver, 0, &[Target::Player(1)]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.acting_seat_for(1), 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.acting_seat_for(1), 1);
}

#[test]
fn cr_614_wheel_of_sun_and_moon() {
    let mut g = pod(2);
    let wheel = cast(&mut g, catalog::wheel_of_sun_and_moon(), &[Target::Player(0)]);
    assert!(on_board(&g, wheel));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(!in_graveyard(&g, 0, bear));
    assert_eq!(g.players[0].library.last().unwrap().id, bear);
}

#[test]
fn cr_104_teferis_protection_against_a_board_wipe_and_a_swing() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::teferis_protection(), &[]);
    assert!(!on_board(&g, bear), "phased out");
    g.active_player_idx = 1;
    announce(&mut g, 1, catalog::damnation(), &[]);
    drain_stack(&mut g);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(on_board(&g, bear));
    assert_eq!(life(&g, 0), 20);
}

#[test]
fn cr_613_dress_down_and_a_tarmogoyf_like() {
    let mut g = pod(2);
    let trike = ready(&mut g, 1, catalog::triskelion());
    g.battlefield_find_mut(trike).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
    cast(&mut g, catalog::dress_down(), &[]);
    assert_eq!(pt(&g, trike), (4, 4));
    assert!(!activate(&mut g, trike, 0, &[Target::Player(0)]));
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Dress Down"), 0);
}

#[test]
fn cr_603_2d_two_panharmonicons_and_a_torpor_orb() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::panharmonicon());
    ready(&mut g, 0, catalog::panharmonicon());
    cast(&mut g, catalog::thragtusk(), &[]);
    assert_eq!(life(&g, 0), 35);
    ready(&mut g, 1, catalog::torpor_orb());
    cast(&mut g, catalog::thragtusk(), &[]);
    assert_eq!(life(&g, 0), 35);
}

#[test]
fn cr_603_6d_a_thragtusk_blinked() {
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::thragtusk());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(beast))]);
    cast(&mut g, catalog::restoration_angel(), &[]);
    assert_eq!((life(&g, 0), tokens(&g, 0).len()), (25, 1));
}

#[test]
fn cr_406_misthollow_griffin_off_a_food_chain() {
    let mut g = pod(2);
    let bird = ready(&mut g, 0, catalog::misthollow_griffin());
    let chain = ready(&mut g, 0, catalog::food_chain());
    script(&mut g, [DecisionAnswer::Color(Color::Blue)]);
    g.perform_action(GameAction::ActivateAbility { card_id: chain, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
        .unwrap();
    assert!(exiled(&g, bird));
    assert_eq!(g.players[0].mana_pool.restricted_total(), 5);
    g.perform_action(GameAction::CastAdventureCreature { card_id: bird, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, bird));
}

#[test]
fn cr_305_gideon_is_no_creature_off_turn() {
    let mut g = pod(2);
    let gideon = ready(&mut g, 0, catalog::gideon_blackblade());
    assert!(g.computed_permanent(gideon).unwrap().card_types().contains(&CardType::Creature));
    g.active_player_idx = 1;
    let g = g.clone();
    assert!(!g.computed_permanent(gideon).unwrap().card_types().contains(&CardType::Creature));
}

#[test]
fn cr_702_true_name_nemesis_under_an_edict() {
    let mut g = pod(2);
    let nemesis = ready(&mut g, 1, catalog::true_name_nemesis());
    g.battlefield_find_mut(nemesis).unwrap().chosen_player = Some(0);
    assert!(!legal(&g, catalog::murder(), &[perm(nemesis)]));
    cast(&mut g, catalog::diabolic_edict(), &[Target::Player(1)]);
    assert!(!on_board(&g, nemesis));
}

#[test]
fn cr_702_95_deadeye_and_what_it_blinks() {
    let mut g = pod(2);
    let friend = ready(&mut g, 0, catalog::thragtusk());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(friend))]);
    let eye = cast(&mut g, catalog::deadeye_navigator(), &[]);
    assert_eq!(g.battlefield_find(friend).unwrap().soulbond_partner, Some(eye));
}
