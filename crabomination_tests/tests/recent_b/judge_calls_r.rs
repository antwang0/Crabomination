//! Judge questions, eighteenth part: blinking and exiling, graveyards, and planeswalkers that do more.

use crabomination::card::{CardType, CounterType, CreatureType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{AttackTarget, GameAction, Target, TurnStep};

use super::judge_kit::*;

#[test]
fn cr_701_a_spell_returned_to_hand() {
    // Venser on an uncounterable spell: it isn't countered, and it doesn't resolve.
    let mut g = pod(2);
    let niv = announce(&mut g, 0, catalog::niv_mizzet_parun(), &[]);
    script(&mut g, [DecisionAnswer::Target(perm(niv))]);
    cast_by(&mut g, 1, catalog::venser_shaper_savant(), &[]);
    assert!(in_hand(&g, 0, niv), "{}", asked(&g));
    // A flashed-back spell that would go to hand is exiled instead (CR 702.34a).
    let mut g = pod(2);
    let souls = bury(&mut g, 0, catalog::lingering_souls());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFlashback { card_id: souls, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    script(&mut g, [DecisionAnswer::Target(perm(souls))]);
    cast_by(&mut g, 1, catalog::venser_shaper_savant(), &[]);
    assert!(exiled(&g, souls));
    assert_eq!(tokens(&g, 0).len(), 0);
}

#[test]
fn cr_608_2c_brago_blinks_them_together() {
    let mut g = pod(2);
    let brago = ready(&mut g, 0, catalog::brago_king_eternal());
    let elf = ready(&mut g, 0, catalog::elvish_visionary());
    let warden = ready(&mut g, 0, catalog::soul_warden());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    g.battlefield_find_mut(ring).unwrap().tapped = true;
    let held = cards(&g, 0);
    fight_out(&mut g, &[(brago, 1)], &[]);
    assert_eq!(cards(&g, 0), held + 1, "{}", asked(&g));
    assert!(!tapped(&g, ring));
    let _ = warden;
    assert_eq!(life(&g, 0), 22, "the new Warden saw the Visionary and Brago enter with it");
}

#[test]
fn cr_603_7_yorion_returns_what_yorion_took() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::elvish_visionary());
    let stolen = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::act_of_treason(), &[perm(stolen)]);
    script(&mut g, [DecisionAnswer::Cards(vec![elf, stolen])]);
    let yorion = cast(&mut g, catalog::yorion_sky_nomad(), &[]);
    assert!(exiled(&g, elf), "{}", asked(&g));
    assert!(on_board(&g, stolen), "own and control");
    // Yorion gone, they still come back.
    destroy(&mut g, yorion);
    let held = cards(&g, 0);
    end_step(&mut g, 0);
    assert!(on_board(&g, elf));
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn cr_607_2_an_apparition_that_left_first() {
    // It leaves before its first trigger resolves: the card is exiled for good and nobody gets a token.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let app = announce(&mut g, 0, catalog::skyclave_apparition(), &[]);
    while !on_board(&g, app) {
        g.resolve_top_of_stack().unwrap();
    }
    let quick = g.clone();
    drain_stack(&mut g);
    assert!(exiled(&g, bear));
    destroy(&mut g, app);
    let token = tokens(&g, 1)[0];
    assert_eq!(pt(&g, token), (2, 2));
    assert!(exiled(&g, bear));
    let mut g = quick;
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(app)]);
    assert!(exiled(&g, bear), "CR 610.3: its exile is no 'until'");
    assert_eq!(tokens(&g, 1).len(), 0);
}

#[test]
fn cr_725_a_jailer_and_the_crown() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let jailer = cast(&mut g, catalog::palace_jailer(), &[]);
    assert!(exiled(&g, bear) && g.monarch == Some(0));
    destroy(&mut g, jailer);
    assert!(exiled(&g, bear), "the Jailer's leaving is nothing to it");
    let hitter = ready(&mut g, 2, catalog::grizzly_bears());
    g.active_player_idx = 2;
    fight_out(&mut g, &[(hitter, 0)], &[]);
    assert_eq!(g.monarch, Some(2));
    assert!(on_board(&g, bear), "any opponent will do");
}

#[test]
fn cr_701_38_a_vote_nobody_targets() {
    let mut g = pod(3);
    let troll = ready(&mut g, 1, catalog::troll_ascetic());
    let _ = ready(&mut g, 2, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::Target(perm(troll)); 1]);
    cast(&mut g, catalog::councils_judgment(), &[]);
    assert!(exiled(&g, troll), "hexproof is no help against a vote: {}", asked(&g));
}

#[test]
fn cr_401_7_absent_beneath_x_cards() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let absent = hand(&mut g, 0, catalog::unexpectedly_absent());
    assert!(cast_x(&mut g, absent, &[perm(bear)], Some(2), None));
    assert_eq!(g.players[1].library.iter().position(|c| c.id == bear), Some(2));
    // More than the library holds: the bottom.
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let absent = hand(&mut g, 0, catalog::unexpectedly_absent());
    g.players[1].library.truncate(3);
    assert!(cast_x(&mut g, absent, &[perm(elf)], Some(9), None));
    assert_eq!(g.players[1].library.last().unwrap().id, elf);
}

#[test]
fn cr_701_24_a_warped_token() {
    // The token ceases to exist; its owner still shuffles and reveals.
    let mut g = pod(2);
    let mut bin = |def| {
        g.players[1].library.clear();
        on_top(&mut g, 1, def)
    };
    let angel = bin(catalog::serra_angel());
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::raise_the_alarm(), &[]);
    g.active_player_idx = 0;
    let soldier = tokens(&g, 1)[0];
    cast(&mut g, catalog::chaos_warp(), &[perm(soldier)]);
    assert!(on_board(&g, angel));
    assert_eq!(tokens(&g, 1).len(), 1);
}

#[test]
fn cr_108_3_an_oblation_pays_the_owner() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::act_of_treason(), &[perm(bear)]);
    let held = [cards(&g, 0), cards(&g, 1)];
    cast(&mut g, catalog::oblation(), &[perm(bear)]);
    assert_eq!([cards(&g, 0), cards(&g, 1)], [held[0], held[1] + 2]);
}

#[test]
fn cr_101_2_kunoros_and_two_ways_back() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::kunoros_hound_of_athreos());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let ring = bury(&mut g, 0, catalog::sol_ring());
    cast(&mut g, catalog::reanimate(), &[perm(bear)]);
    assert!(in_graveyard(&g, 0, bear));
    // An artifact isn't a creature card.
    cast(&mut g, catalog::argivian_restoration(), &[perm(ring)]);
    assert!(on_board(&g, ring));
    // Persist fails too.
    let finks = ready(&mut g, 0, catalog::kitchen_finks());
    destroy(&mut g, finks);
    assert!(in_graveyard(&g, 0, finks));
}

#[test]
fn cr_115_a_ground_seal_and_what_only_mentions() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::ground_seal());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::reanimate(), &[perm(bear)]));
    // Exhume names nobody.
    cast(&mut g, catalog::exhume(), &[]);
    assert!(on_board(&g, bear));
}

#[test]
fn cr_701_19_an_extraction_may_miss() {
    let mut g = pod(2);
    let a = bury(&mut g, 1, catalog::lightning_bolt());
    let b = hand(&mut g, 1, catalog::lightning_bolt());
    let c = g.add_card_to_library(1, catalog::lightning_bolt());
    let forest = bury(&mut g, 1, catalog::forest());
    assert!(!legal(&g, catalog::surgical_extraction(), &[perm(forest)]));
    cast(&mut g, catalog::surgical_extraction(), &[perm(a)]);
    assert!(exiled(&g, a) && exiled(&g, b) && exiled(&g, c));
}

#[test]
fn cr_506_3_gideon_calls_them_and_becomes_one() {
    let mut g = pod(3);
    let gideon = walker(&mut g, 0, catalog::gideon_jura(), 6);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(loyalty(&mut g, gideon, 0, Some(Target::Player(1))));
    until(&mut g, 1, TurnStep::DeclareAttackers);
    g.clear_sickness(bear);
    g.priority.player_with_priority = 1;
    assert!(!attack(&mut g.clone(), bear, 2));
    assert!(swing_at(&mut g, bear, AttackTarget::Planeswalker(gideon)));
    combat(&mut g);
    assert_eq!(count(&g, gideon, CounterType::Loyalty), 6);
    // A 6/6 that takes no damage, and one that just became a creature: summoning sick unless he was there.
    let mut g = pod(2);
    let gideon = walker(&mut g, 0, catalog::gideon_jura(), 6);
    assert!(loyalty(&mut g, gideon, 2, None));
    assert_eq!(pt(&g, gideon), (6, 6));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(gideon)]);
    assert_eq!(count(&g, gideon, CounterType::Loyalty), 6, "all damage to him is prevented");
    fight_out(&mut g, &[(gideon, 1)], &[]);
    assert_eq!(life(&g, 1), 14);
}

#[test]
fn cr_306_blackblade_is_a_creature_on_his_turn() {
    let mut g = pod(2);
    let gideon = walker(&mut g, 0, catalog::gideon_blackblade(), 4);
    let creature = |g: &crabomination::game::GameState| g.computed_permanent(gideon).unwrap().card_types().contains(&CardType::Creature);
    assert!(creature(&g));
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert!(on_board(&g, gideon), "indestructible");
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!creature(&g));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(gideon)]);
    assert_eq!(count(&g, gideon, CounterType::Loyalty), 1);
}

#[test]
fn cr_105_2_ugin_leaves_what_has_no_color() {
    let mut g = pod(2);
    let ugin = walker(&mut g, 0, catalog::ugin_the_spirit_dragon(), 7);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let forest = ready(&mut g, 1, catalog::forest());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: ugin, ability_index: 1, target: None, x_value: Some(2) }).unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, bear) && exiled(&g, mine));
    assert!(on_board(&g, wurm) && on_board(&g, ring) && on_board(&g, forest) && on_board(&g, ugin));
    assert_eq!(count(&g, ugin, CounterType::Loyalty), 5);
}

#[test]
fn cr_114_an_emblem_that_exiles() {
    let mut g = pod(2);
    let tef = walker(&mut g, 0, catalog::teferi_hero_of_dominaria(), 8);
    assert!(loyalty(&mut g, tef, 2, None));
    assert!(!on_board(&g, tef));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    draws(&mut g, 0, 2);
    assert!(exiled(&g, bear) && exiled(&g, ring));
}

#[test]
fn cr_401_7_teferi_tucks_himself() {
    let mut g = pod(2);
    let tef = walker(&mut g, 0, catalog::teferi_hero_of_dominaria(), 4);
    assert!(loyalty(&mut g, tef, 1, Some(perm(tef))));
    assert_eq!(g.players[0].library.iter().position(|c| c.id == tef), Some(2));
}

#[test]
fn cr_613_sarkhans_dragons_are_no_planeswalkers() {
    // "Becomes a 4/4 red Dragon creature": they are no longer planeswalkers this turn, and damage takes no loyalty.
    let mut g = pod(2);
    let sark = walker(&mut g, 0, catalog::sarkhan_the_masterless(), 5);
    assert!(loyalty(&mut g, sark, 0, None));
    let types = g.computed_permanent(sark).unwrap().card_types().to_vec();
    assert_eq!(types, vec![CardType::Creature]);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(sark)]);
    assert_eq!(count(&g, sark, CounterType::Loyalty), 6);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(g.computed_permanent(sark).unwrap().card_types().contains(&CardType::Planeswalker));
}

#[test]
fn cr_119_5_sorin_sets_a_life_total() {
    // Setting it to ten from twenty is losing ten; from four, gaining six.
    let mut g = pod(2);
    let sorin = walker(&mut g, 0, catalog::sorin_markov(), 9);
    assert!(loyalty(&mut g, sorin, 1, Some(Target::Player(1))));
    assert_eq!(life(&g, 1), 10);
    let mut g = pod(2);
    ready(&mut g, 0, catalog::leyline_of_punishment());
    let sorin = walker(&mut g, 0, catalog::sorin_markov(), 9);
    g.players[1].life = 4;
    assert!(loyalty(&mut g, sorin, 1, Some(Target::Player(1))));
    assert_eq!(life(&g, 1), 4, "players can't gain life");
}

#[test]
fn cr_701_12_garruk_fights_and_turns() {
    let mut g = pod(2);
    let garruk = walker(&mut g, 0, catalog::garruk_relentless(), 3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(loyalty(&mut g, garruk, 0, Some(perm(bear))));
    settle(&mut g);
    assert_eq!(count(&g, garruk, CounterType::Loyalty), 1);
    assert_eq!(name(&g, garruk), "Garruk, the Veil-Cursed");
    assert!(!on_board(&g, bear));
    // He has acted this turn whichever face he shows.
    assert!(!loyalty(&mut g, garruk, 0, None));
}

#[test]
fn cr_106_6_a_cavern_and_a_counterspell() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Bear)]);
    let cavern = enters(&mut g, 0, catalog::cavern_of_souls());
    settle(&mut g);
    let cast_with = |g: &mut crabomination::game::GameState, colored: bool| {
        g.players[0].mana_pool.empty();
        g.battlefield_find_mut(cavern).unwrap().tapped = false;
        g.priority.player_with_priority = 0;
        script(g, [DecisionAnswer::Color(crabomination::mana::Color::Green)]);
        g.perform_action(GameAction::ActivateAbility { card_id: cavern, ability_index: usize::from(colored), target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
        g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
        let id = hand(g, 0, catalog::grizzly_bears());
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        cast_by(g, 1, catalog::counterspell(), &[perm(id)]);
        on_board(g, id)
    };
    assert!(cast_with(&mut g, true));
    assert!(!cast_with(&mut g, false));
}

#[test]
fn cr_603_10_a_destiny_and_a_deathmantle() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let destiny = cast(&mut g, catalog::angelic_destiny(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (6, 6));
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Bear));
    destroy(&mut g, bear);
    assert!(in_hand(&g, 0, destiny));
    // Nim Deathmantle: paid, the dead one comes back wearing it.
    let mut g = pod(2);
    let mantle = ready(&mut g, 0, catalog::nim_deathmantle());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    destroy(&mut g, bear);
    assert!(on_board(&g, bear), "{}", asked(&g));
    assert_eq!((pt(&g, bear), g.battlefield_find(mantle).unwrap().attached_to), ((4, 4), Some(bear)));
}

#[test]
fn cr_303_4_a_necromancy_at_instant_speed() {
    let mut g = pod(2);
    let angel = bury(&mut g, 1, catalog::serra_angel());
    until(&mut g, 1, TurnStep::Upkeep);
    script(&mut g, [DecisionAnswer::Target(perm(angel))]);
    let necro = cast_by(&mut g, 0, catalog::necromancy(), &[]);
    assert_eq!(g.battlefield_find(angel).map(|c| c.controller), Some(0), "{}", asked(&g));
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(!on_board(&g, necro) && in_graveyard(&g, 1, angel));
}

#[test]
fn cr_514_2_closet_and_a_borrowed_creature() {
    // Exiled and returned "under your control": the Closet keeps what Act of Treason borrowed.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::conjurers_closet());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::act_of_treason(), &[perm(bear)]);
    script(&mut g, [DecisionAnswer::Target(perm(bear)), yes()]);
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0, "{}", asked(&g));
}
