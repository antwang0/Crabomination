//! Judge questions, twenty-third part: what a cast leaves behind, what targeting costs, and life as a resource.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

/// Seat 0 casts `def` with `x`; seat 1 counters it with its cast triggers still waiting.
fn countered(g: &mut GameState, def: CardDefinition, x: Option<u32>) -> CardId {
    let id = announce_x(g, 0, def, &[], x);
    announce(g, 1, catalog::counterspell(), &[perm(id)]);
    drain_stack(g);
    assert!(!on_board(g, id));
    id
}

#[test]
fn cr_608_2h_cast_triggers_outlive_the_spell() {
    let mut g = pod(2);
    let held = cards(&g, 0);
    countered(&mut g, catalog::hydroid_krasis(), Some(5));
    assert_eq!((life(&g, 0), cards(&g, 0)), (22, held + 2));
    let mut g = pod(2);
    let held = cards(&g, 0);
    countered(&mut g, catalog::kozilek_the_great_distortion(), None);
    assert_eq!(cards(&g, 0), held + 7);
    let mut g = pod(2);
    let rings = [ready(&mut g, 1, catalog::sol_ring()), ready(&mut g, 1, catalog::arcane_signet())];
    countered(&mut g, catalog::ulamog_the_ceaseless_hunger(), None);
    assert!(rings.iter().all(|&r| exiled(&g, r)));
    let mut g = pod(2);
    let angel = on_top(&mut g, 0, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Cards(vec![angel]), DecisionAnswer::Search(Some(angel))]);
    countered(&mut g, catalog::genesis_hydra(), Some(5));
    assert!(on_board(&g, angel), "{}", asked(&g));
}

#[test]
fn cr_702_85_cascades_of_a_countered_wanderer() {
    let mut g = pod(2);
    let a = on_top(&mut g, 0, catalog::grizzly_bears());
    let b = on_top(&mut g, 0, catalog::llanowar_elves());
    script(&mut g, [yes(), yes()]);
    countered(&mut g, catalog::maelstrom_wanderer(), None);
    assert!(on_board(&g, a) && on_board(&g, b), "{}", asked(&g));
}

#[test]
fn cr_702_40_converge_counts_colors_not_mana() {
    let mut g = pod(2);
    let held = cards(&g, 0);
    let truths = hand(&mut g, 0, catalog::painful_truths());
    g.players[0].mana_pool.empty();
    for c in [Color::Black, Color::Green, Color::Green] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.perform_action(GameAction::CastSpell { card_id: truths, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0), life(&g, 0)), (held + 2, 18));
}

#[test]
fn cr_601_2f_targeting_costs() {
    // Icefall Regent asks {2} of an opponent, and nothing of its own side; Terror of the Peaks asks life.
    let price = |g: &GameState, seat: usize, mana: u32, at: CardId| {
        let mut g = g.clone();
        let bolt = hand(&mut g, seat, catalog::lightning_bolt());
        g.players[seat].mana_pool.empty();
        g.players[seat].mana_pool.add(Color::Red, 1);
        g.players[seat].mana_pool.add_colorless(mana);
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(perm(at)), additional_targets: vec![], mode: None, x_value: None })
            .is_ok()
            .then(|| life(&g, seat))
    };
    let mut g = pod(2);
    let regent = ready(&mut g, 1, catalog::icefall_regent());
    assert_eq!((price(&g, 0, 1, regent), price(&g, 0, 2, regent), price(&g, 1, 0, regent)), (None, Some(20), Some(20)));
    let terror = ready(&mut g, 1, catalog::terror_of_the_peaks());
    assert_eq!(price(&g, 0, 0, terror), Some(17));
    g.players[0].life = 2;
    assert_eq!(price(&g, 0, 0, terror), None);
}

#[test]
fn cr_603_a_kira_lets_the_second_through() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::kira_great_glass_spinner());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert!(on_board(&g, bear));
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert!(!on_board(&g, bear));
}

#[test]
fn cr_603_a_smasher_and_a_hand() {
    let mut g = pod(2);
    let smash = ready(&mut g, 1, catalog::reality_smasher());
    cast(&mut g, catalog::murder(), &[perm(smash)]);
    assert!(on_board(&g, smash), "no card to discard");
    let spare = hand(&mut g, 0, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![spare])]);
    cast(&mut g, catalog::murder(), &[perm(smash)]);
    assert!(!on_board(&g, smash) && in_graveyard(&g, 0, spare), "{}", asked(&g));
}

#[test]
fn cr_603_an_elder_kolaghan_reads_the_name() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::dragonlord_kolaghan());
    bury(&mut g, 0, catalog::grizzly_bears());
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    let _ = bear;
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 10);
    cast(&mut g, catalog::llanowar_elves(), &[]);
    assert_eq!(life(&g, 0), 10);
}

#[test]
fn cr_119_a_drain_on_a_table_of_four() {
    let mut g = pod(4);
    let ex = hand(&mut g, 0, catalog::exsanguinate());
    assert!(cast_x(&mut g, ex, &[], Some(3), None));
    assert_eq!((0..4).map(|s| life(&g, s)).collect::<Vec<_>>(), [29, 17, 17, 17]);
    // Someone who can't lose life pays nothing in.
    let mut g = pod(3);
    ready(&mut g, 1, catalog::platinum_emperion());
    cast(&mut g, catalog::kokusho_the_evening_star(), &[]);
    let k = g.battlefield.iter().find(|c| c.definition.name.starts_with("Kokusho")).unwrap().id;
    destroy(&mut g, k);
    assert_eq!((0..3).map(|s| life(&g, s)).collect::<Vec<_>>(), [25, 20, 15]);
}

#[test]
fn cr_107_4_a_merchants_devotion() {
    // It counts itself, and hybrid pips.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::phyrexian_obliterator());
    cast(&mut g, catalog::gray_merchant_of_asphodel(), &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (26, 14));
}

#[test]
fn cr_608_2f_a_torment_of_choices() {
    // No hand and no permanents: three life a time.
    let mut g = pod(2);
    let torment = hand(&mut g, 0, catalog::torment_of_hailfire());
    assert!(cast_x(&mut g, torment, &[], Some(4), None));
    assert_eq!(life(&g, 1), 8);
}

#[test]
fn cr_118_a_krrik_pays_with_life() {
    let mut g = pod(2);
    let krrik = ready(&mut g, 0, catalog::krrik_son_of_yawgmoth());
    let murder = hand(&mut g, 0, catalog::murder());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(1);
    let cast = GameAction::CastSpell { card_id: murder, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 16);
    assert!(!on_board(&g, bear));
    assert_eq!(count(&g, krrik, CounterType::PlusOnePlusOne), 1);
}

#[test]
fn cr_118_a_citadel_and_a_free_top() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bolass_citadel());
    let angel = on_top(&mut g, 0, catalog::serra_angel());
    g.players[0].mana_pool.empty();
    let cast = |id| GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast(angel)).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, angel));
    assert_eq!(life(&g, 0), 15);
    // X is 0, and a land is played.
    let ball = on_top(&mut g, 0, catalog::walking_ballista());
    g.perform_action(cast(ball)).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 15);
    let forest = on_top(&mut g, 0, catalog::forest());
    assert!(g.perform_action(GameAction::PlayLand(forest)).is_ok());
}

#[test]
fn cr_603_a_reservoir_counts_the_countered_too() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::aetherflux_reservoir());
    cast(&mut g, catalog::memnite(), &[]);
    countered(&mut g, catalog::memnite(), None);
    cast(&mut g, catalog::memnite(), &[]);
    assert_eq!(life(&g, 0), 20 + 1 + 2 + 3);
}

#[test]
fn cr_702_a_grid_and_a_golem() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::defense_grid());
    ready(&mut g, 1, catalog::lodestone_golem());
    let price = |g: &GameState, seat: usize, def: CardDefinition, mana: u32| {
        let mut g = g.clone();
        let id = hand(&mut g, seat, def);
        g.players[seat].mana_pool.empty();
        g.players[seat].mana_pool.add(Color::Blue, 1);
        g.players[seat].mana_pool.add_colorless(mana);
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(price(&g, 0, catalog::opt(), 1) && !price(&g, 0, catalog::opt(), 0));
    assert!(price(&g, 1, catalog::opt(), 4) && !price(&g, 1, catalog::opt(), 3));
    assert!(price(&g, 0, catalog::sol_ring(), 0));
}

#[test]
fn cr_603_a_trickery_on_ones_own_spell() {
    let mut g = pod(2);
    let ring = announce(&mut g, 0, catalog::memnite(), &[]);
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::island());
    }
    script(&mut g, [yes()]);
    cast_by(&mut g, 0, catalog::tibalts_trickery(), &[perm(ring)]);
    assert!(on_board(&g, wurm) || in_graveyard(&g, 0, wurm), "{}", asked(&g));
}

#[test]
fn cr_702_128_an_embalmed_keeper() {
    let mut g = pod(2);
    let keeper = bury(&mut g, 0, catalog::glyph_keeper());
    assert!(activate(&mut g, keeper, 0, &[]));
    assert!(exiled(&g, keeper));
    let token = tokens(&g, 0)[0];
    let c = g.computed_permanent(token).unwrap();
    assert_eq!((c.colors.len(), pt(&g, token)), (1, (5, 3)));
    // No mana cost: a Fatal Push will do, the second time.
    cast(&mut g, catalog::fatal_push(), &[perm(token)]);
    assert!(on_board(&g, token));
    cast(&mut g, catalog::fatal_push(), &[perm(token)]);
    assert!(!on_board(&g, token));
}

#[test]
fn cr_121_an_abyss_rounds_up() {
    let mut g = pod(2);
    g.players[1].life = 15;
    g.players[1].library.truncate(7);
    let held = cards(&g, 1);
    cast(&mut g, catalog::peer_into_the_abyss(), &[Target::Player(1)]);
    assert_eq!((cards(&g, 1), life(&g, 1)), (held + 4, 7));
}

#[test]
fn cr_614_a_bargain_skips_the_step() {
    let mut g = pod(2);
    let bargain = ready(&mut g, 0, catalog::yawgmoths_bargain());
    until(&mut g, 1, TurnStep::Upkeep);
    let held = cards(&g, 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 0), held);
    assert!(activate(&mut g, bargain, 0, &[]));
    assert_eq!((cards(&g, 0), life(&g, 0)), (held + 1, 19));
    let _ = Keyword::Flash;
}
