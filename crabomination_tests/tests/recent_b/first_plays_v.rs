//! Cards no test had ever played: names `s` to `z`, fourth part.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

const FOE: Target = Target::Player(1);

fn picks(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn on(id: CardId) -> DecisionAnswer {
    DecisionAnswer::Target(perm(id))
}

fn lib(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_library(seat, def)
}

fn graves(g: &GameState, seat: usize) -> usize {
    g.players[seat].graveyard.len()
}

fn mode(g: &mut GameState, def: CardDefinition, targets: &[Target], mode: usize) -> CardId {
    let (name, id) = (def.name, hand(g, 0, def));
    assert!(cast_x(g, id, targets, None, Some(mode)), "{name}");
    id
}

fn kicked(g: &mut GameState, def: CardDefinition, target: Option<Target>) -> CardId {
    let (name, card_id) = (def.name, hand(g, 0, def));
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let act = GameAction::CastSpellKicked { card_id, target, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    drain_stack(g);
    card_id
}

/// Untapped and up to be activated or attacked with again.
fn fresh(g: &mut GameState, id: CardId) {
    g.clear_sickness(id);
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

fn is_type(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn kinds(g: &GameState, id: CardId) -> Vec<CreatureType> {
    g.computed_permanent(id).unwrap().subtypes().creature_types.to_vec()
}

fn hits(g: &mut GameState, seat: usize, n: i32) {
    let to = Selector::You;
    resolve(g, &Effect::DealDamage { to, amount: Value::Const(n) }, CardId(0), seat);
}

/// "You may have this enter as a copy of …, except": the copy, and the exception.
#[test]
fn copies_with_an_exception() {
    for (def, kind) in [(catalog::synth_infiltrator(), CreatureType::Synth), (catalog::sakashimas_student(), CreatureType::Ninja)] {
        let mut g = pod(2);
        let name_ = def.name;
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let id = cast_copy(&mut g, def, bear);
        assert_eq!((name(&g, id), pt(&g, id)), ("Grizzly Bears", (2, 2)), "{name_}: {}", asked(&g));
        assert!(kinds(&g, id).contains(&CreatureType::Bear) && kinds(&g, id).contains(&kind), "{name_}");
        assert_eq!(is_type(&g, id, CardType::Artifact), kind == CreatureType::Synth);
    }
    let mut g = pod(2);
    let wurm = bury(&mut g, 1, catalog::craw_wurm());
    let voq = cast_copy(&mut g, catalog::voq_torchbearer(), wurm);
    assert!(pt(&g, voq) == (6, 4) && has(&g, voq, Keyword::Menace) && kinds(&g, voq).contains(&CreatureType::Klingon), "{}", asked(&g));
}

#[test]
fn voyager_staff() {
    let mut g = pod(2);
    let (staff, bear) = (ready(&mut g, 0, catalog::voyager_staff()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(activate(&mut g, staff, 0, &[perm(bear)]) && exiled(&g, bear));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

#[test]
fn wall_of_forgotten_pharaohs() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::wall_of_forgotten_pharaohs());
    assert!(!activate(&mut g, id, 0, &[FOE]));
    bury(&mut g, 0, catalog::desert());
    assert!(activate(&mut g, id, 0, &[FOE]) && life(&g, 1) == 19);
}

#[test]
fn thrors_map() {
    let mut g = pod(2);
    let forest = lib(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Search(Some(forest))]);
    let id = enters(&mut g, 0, catalog::thrors_map());
    assert!(in_hand(&g, 0, forest));
    fresh(&mut g, id);
    assert!(activate(&mut g, id, 0, &[]) && (cards(&g, 0), graves(&g, 0)) == (1, 1));
}

#[test]
fn the_beacon_of_kahless() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::the_beacon_of_kahless());
    let (a, b) = (ready(&mut g, 0, catalog::memnite()), ready(&mut g, 0, catalog::memnite()));
    assert!(attack_all(&mut g, &[(a, 1), (b, 2)]));
    g.players[0].mana_pool = Default::default();
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 2);
}

#[test]
fn trusty_retriever() {
    let mut g = pod(2);
    let ring = bury(&mut g, 0, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::Mode(1)]);
    enters(&mut g, 0, catalog::trusty_retriever());
    assert!(in_hand(&g, 0, ring), "{}", asked(&g));
    script(&mut g, [DecisionAnswer::Mode(0)]);
    let id = enters(&mut g, 0, catalog::trusty_retriever());
    assert_eq!(pt(&g, id), (3, 4));
}

/// Two rad counters the first time, one more by proliferate after.
#[test]
fn vexing_radgull() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::vexing_radgull());
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!(g.players[1].rad_counters, 2);
    fresh(&mut g, id);
    let mut h = pod(2);
    let id = ready(&mut h, 0, catalog::vexing_radgull());
    h.players[1].rad_counters = 1;
    fight_out(&mut h, &[(id, 1)], &[]);
    assert_eq!(h.players[1].rad_counters, 2);
}

#[test]
fn shieldmage_advocate() {
    let mut g = pod(2);
    let (id, opt) = (ready(&mut g, 0, catalog::shieldmage_advocate()), bury(&mut g, 1, catalog::opt()));
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    script(&mut g, [picks(&[bolt])]);
    assert!(activate(&mut g, id, 0, &[perm(opt), Target::Player(0)]));
    assert!(in_hand(&g, 1, opt) && life(&g, 0) == 20, "{} {}", life(&g, 0), asked(&g));
}

#[test]
fn terrors_of_the_track() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::terrors_of_the_track());
    let foes = [ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::memnite())];
    destroy(&mut g, foes[0]);
    destroy(&mut g, foes[1]);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [21, 19, 19]);
}

#[test]
fn synod_sanctum() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::synod_sanctum()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, id, 0, &[perm(bear)]) && exiled(&g, bear));
    assert!(activate(&mut g, id, 1, &[]) && on_board(&g, bear) && !on_board(&g, id));
}

#[test]
fn sp_dr_piloted_by_peni() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let id = enters(&mut g, 0, catalog::sp_dr_piloted_by_peni());
    fresh(&mut g, id);
    fight_out(&mut g, &[(id, 1), (bear, 1)], &[]);
    assert_eq!(cards(&g, 0), 1, "only the one with the counter");
}

#[test]
fn saiba_trespassers() {
    let mut g = pod(2);
    let foes = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm())];
    let id = hand(&mut g, 0, catalog::saiba_trespassers());
    assert!(activate(&mut g, id, 0, &[perm(foes[0]), perm(foes[1])]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(foes.iter().all(|&f| tapped(&g, f)) && in_graveyard(&g, 0, id));
}

#[test]
fn vulture_feathered_fiend() {
    let mut g = pod(2);
    let (id, bird, bear) = (ready(&mut g, 0, catalog::vulture_feathered_fiend()), ready(&mut g, 0, catalog::air_elemental()), ready(&mut g, 0, catalog::grizzly_bears()));
    fight_out(&mut g, &[(id, 1), (bird, 1), (bear, 1)], &[]);
    assert_eq!((pt(&g, id), pt(&g, bird), pt(&g, bear), cards(&g, 0)), ((3, 5), (5, 5), (2, 2), 1));
}

/// {4}{U} less one for each differently named land.
#[test]
fn suus_mahna_practitioner() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::suus_mahna_practitioner()), ready(&mut g, 1, catalog::grizzly_bears()));
    for def in [catalog::island(), catalog::island(), catalog::forest(), catalog::swamp()] {
        let l = ready(&mut g, 0, def);
        g.battlefield_find_mut(l).unwrap().tapped = true;
    }
    g.players[0].mana_pool.add(Color::Blue, 1);
    let act = GameAction::ActivateAbility { card_id: id, ability_index: 0, target: Some(perm(bear)), additional_targets: vec![], x_value: None, mode: None };
    assert!(g.clone().perform_action(act.clone()).is_err());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(act).unwrap();
    drain_stack(&mut g);
    assert!(tapped(&g, bear));
}

#[test]
fn una_chin_riley_number_one() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::una_chin_riley_number_one()), ready(&mut g, 0, catalog::grizzly_bears()));
    let mut h = g.clone();
    assert!(attack(&mut h, bear, 1) && pt(&h, bear) == (2, 2));
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    assert!(pt(&g, bear) == (4, 2) && has(&g, bear, Keyword::FirstStrike) && !tapped(&g, id));
}

#[test]
fn simulacrum() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    hits(&mut g, 0, 5);
    cast(&mut g, catalog::simulacrum(), &[perm(bear)]);
    settle(&mut g);
    assert!(life(&g, 0) == 20 && !on_board(&g, bear));
}

#[test]
fn song_of_seasons() {
    let mut g = pod(2);
    g.players[0].library.clear();
    for def in [catalog::mountain(), catalog::forest(), catalog::wastes(), catalog::opt()] {
        lib(&mut g, 0, def);
    }
    cast(&mut g, catalog::song_of_seasons(), &[]);
    let lands = g.battlefield.iter().filter(|c| c.controller == 0).count();
    assert_eq!((lands, cards(&g, 0), graves(&g, 0), g.players[0].library.len()), (1, 1, 2, 1), "{}", asked(&g));
}

#[test]
fn spirited_simulacrum() {
    let mut g = pod(2);
    let opt = lib(&mut g, 0, catalog::opt());
    let id = enters(&mut g, 0, catalog::spirited_simulacrum());
    let lands: Vec<_> = g.battlefield.iter().filter(|c| c.definition.is_land()).map(|c| c.tapped).collect();
    assert_eq!(lands, [true]);
    destroy(&mut g, id);
    assert!(in_hand(&g, 0, opt));
}

#[test]
fn samite_pilgrim() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::samite_pilgrim()), ready(&mut g, 0, catalog::grizzly_bears()));
    for def in [catalog::plains(), catalog::island()] {
        ready(&mut g, 0, def);
    }
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 1);
}

#[test]
fn unnatural_aggression() {
    let mut g = pod(2);
    let (wurm, bear) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::unnatural_aggression(), &[perm(wurm), perm(bear)]);
    settle(&mut g);
    assert!(exiled(&g, bear) && g.battlefield_find(wurm).unwrap().damage == 2);
}

#[test]
fn woodlurker_mimic() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::woodlurker_mimic());
    cast(&mut g, catalog::llanowar_elves(), &[]);
    assert_eq!(pt(&g, id), (2, 1));
    let foe = ready(&mut g, 1, catalog::memnite());
    cast(&mut g, catalog::putrefy(), &[perm(foe)]);
    assert!(pt(&g, id) == (4, 5) && has(&g, id, Keyword::Wither));
}

#[test]
fn waxmane_baku() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::waxmane_baku());
    let foes = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm())];
    put(&mut g, id, CounterType::Ki, 3);
    assert!(activate_x(&mut g, id, 0, &foes.map(perm), Some(2), None));
    assert!(foes.iter().all(|&f| tapped(&g, f)) && count(&g, id, CounterType::Ki) == 1);
}

#[test]
fn spell_shrivel() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    g.players[1].mana_pool = Default::default();
    cast(&mut g, catalog::spell_shrivel(), &[perm(bolt)]);
    assert!(exiled(&g, bolt) && life(&g, 0) == 20);
}

#[test]
fn seafloor_stalker() {
    let mut g = pod(2);
    let (id, foe) = (ready(&mut g, 0, catalog::seafloor_stalker()), ready(&mut g, 1, catalog::memnite()));
    // Itself a Rogue: {3}{U}.
    let act = GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.players[0].mana_pool.add(Color::Blue, 3);
    assert!(g.clone().perform_action(act.clone()).is_err());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(act).unwrap();
    drain_stack(&mut g);
    assert!(pt(&g, id) == (3, 3) && attack(&mut g, id, 1) && !block(&mut g, &[(foe, id)]));
}

#[test]
fn toymaker() {
    let mut g = pod(2);
    let (id, vault) = (ready(&mut g, 0, catalog::toymaker()), ready(&mut g, 0, catalog::voyager_staff()));
    let axe = ready(&mut g, 0, catalog::weapon_rack());
    let _ = vault;
    hand(&mut g, 0, catalog::forest());
    assert!(activate(&mut g, id, 0, &[perm(axe)]));
    assert_eq!((pt(&g, axe), graves(&g, 0)), ((4, 4), 1));
}

#[test]
fn tethmos_high_priest() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::tethmos_high_priest()), bury(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::veil_of_secrecy(), &[perm(id)]);
    assert!(on_board(&g, bear) && has(&g, id, Keyword::Shroud));
}

#[test]
fn wooden_stake() {
    let mut g = pod(2);
    let (id, bear, vamp) = (ready(&mut g, 0, catalog::wooden_stake()), ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::sengir_vampire()));
    assert!(equip(&mut g, id, bear) && attack(&mut g, bear, 1) && block(&mut g, &[(vamp, bear)]));
    assert!(!on_board(&g, vamp) && pt(&g, bear) == (3, 2));
}

#[test]
fn warfire_javelineer() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    for def in [catalog::opt(), catalog::divination(), catalog::lightning_bolt(), catalog::memnite()] {
        bury(&mut g, 0, def);
    }
    enters(&mut g, 0, catalog::warfire_javelineer());
    settle(&mut g);
    assert!(!on_board(&g, giant));
}

#[test]
fn seven_of_nine_tertiary_adjunct() {
    let mut g = pod(2);
    let (id, ring) = (ready(&mut g, 0, catalog::seven_of_nine_tertiary_adjunct()), ready(&mut g, 0, catalog::voyager_staff()));
    let opt = hand(&mut g, 0, catalog::opt());
    script(&mut g, [DecisionAnswer::Discard(vec![opt]), on(ring)]);
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(count(&g, ring, CounterType::Charge) + count(&g, id, CounterType::Charge), 2, "{}", asked(&g));
}

#[test]
fn satyr_nyx_smith() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::satyr_nyx_smith());
    g.battlefield_find_mut(id).unwrap().tapped = true;
    until(&mut g, 1, TurnStep::PreCombatMain);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::mountain());
    }
    script(&mut g, [yes()]);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let kid = tokens(&g, 0)[0];
    assert!(pt(&g, kid) == (3, 1) && has(&g, kid, Keyword::Haste) && is_type(&g, kid, CardType::Enchantment));
}

#[test]
fn skyshroud_sentinel() {
    let mut g = pod(2);
    let ids = [0; 3].map(|_| lib(&mut g, 0, catalog::skyshroud_sentinel()));
    script(&mut g, ids.map(|i| DecisionAnswer::Search(Some(i))));
    enters(&mut g, 0, catalog::skyshroud_sentinel());
    assert!(ids.iter().all(|&i| in_hand(&g, 0, i)), "{}", asked(&g));
}

#[test]
fn soramaro_first_to_dream() {
    let mut g = pod(2);
    let (id, land) = (ready(&mut g, 0, catalog::soramaro_first_to_dream()), ready(&mut g, 0, catalog::island()));
    hand(&mut g, 0, catalog::forest());
    assert_eq!(pt(&g, id), (1, 1));
    assert!(activate(&mut g, id, 0, &[]) && in_hand(&g, 0, land) && pt(&g, id) == (3, 3));
}

#[test]
fn smoldering_tar() {
    let mut g = pod(2);
    let (id, giant) = (ready(&mut g, 0, catalog::smoldering_tar()), ready(&mut g, 1, catalog::hill_giant()));
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 19));
    g.step = TurnStep::PreCombatMain;
    assert!(activate(&mut g, id, 0, &[perm(giant)]));
    settle(&mut g);
    assert!(!on_board(&g, giant));
}

#[test]
fn the_wasp_winsome_avenger() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::the_wasp_winsome_avenger());
    assert!(has(&g, id, Keyword::Hexproof));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    fresh(&mut g, id);
    assert!(attack(&mut g, id, 1) && tapped(&g, bear));
}

#[test]
fn seedpod_caretaker() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Mode(0)]);
    let id = enters(&mut g, 0, catalog::seedpod_caretaker());
    assert_eq!(pt(&g, bear).0 + pt(&g, id).0, 5);
}

/// Adventures that make a Treasure or lift a creature; then the creature.
#[test]
fn adventurers() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    for (def, target) in [(catalog::young_red_dragon(), None), (catalog::silverflame_squire(), Some(perm(bear)))] {
        let card_id = hand(&mut g, 0, def);
        flood(&mut g, 0);
        g.perform_action(GameAction::CastAdventure { card_id, target, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        drain_stack(&mut g);
        assert!(exiled(&g, card_id));
        g.perform_action(GameAction::CastAdventureCreature { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        drain_stack(&mut g);
        assert!(on_board(&g, card_id));
    }
    assert!(named(&g, "Treasure") == 1 && pt(&g, bear) == (4, 4) && !tapped(&g, bear));
    let (dragon, foe) = (of_name(&g, "Young Red Dragon")[0], ready(&mut g, 1, catalog::craw_wurm()));
    g.active_player_idx = 1;
    assert!(attack(&mut g, foe, 0) && !block(&mut g, &[(dragon, foe)]));
}

#[test]
fn sisays_ingenuity() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::sisays_ingenuity(), &[perm(bear)]);
    assert_eq!(cards(&g, 0), 1);
    script(&mut g, [DecisionAnswer::Color(Color::Black)]);
    assert!(activate(&mut g, bear, 0, &[perm(bear)]));
    assert!(!legal(&g, catalog::doom_blade(), &[perm(bear)]), "{}", asked(&g));
}

#[test]
fn tower_above() {
    let mut g = pod(2);
    let (bear, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite()));
    cast(&mut g, catalog::tower_above(), &[perm(bear)]);
    assert!(pt(&g, bear) == (6, 6) && has(&g, bear, Keyword::Wither) && attack(&mut g, bear, 1));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.clone().perform_action(GameAction::DeclareBlockers(vec![])).is_err());
    assert!(block(&mut g, &[(foe, bear)]));
}

#[test]
fn skyline_cascade() {
    let mut g = pod(2);
    let (bear, id) = (ready(&mut g, 1, catalog::grizzly_bears()), hand(&mut g, 0, catalog::skyline_cascade()));
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    drain_stack(&mut g);
    assert!(tapped(&g, id));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, bear));
}

#[test]
fn willow_geist() {
    let mut g = pod(2);
    let (id, bear, spare) = (ready(&mut g, 0, catalog::willow_geist()), bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::llanowar_elves()));
    cast(&mut g, catalog::raise_dead(), &[perm(bear)]);
    assert!(pt(&g, id) == (2, 2) && in_graveyard(&g, 0, spare));
    destroy(&mut g, id);
    assert_eq!(life(&g, 0), 22);
}

#[test]
fn vodalian_serpent() {
    let mut g = pod(2);
    let id = kicked(&mut g, catalog::vodalian_serpent(), None);
    assert_eq!(pt(&g, id), (6, 6));
    fresh(&mut g, id);
    assert!(!attack(&mut g, id, 1));
    ready(&mut g, 1, catalog::island());
    assert!(attack(&mut g, id, 1));
}

/// CR 702.26: unpaid it phases out, and comes back bigger in the untap step.
#[test]
fn warping_wurm() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::warping_wurm());
    script(&mut g, [DecisionAnswer::Bool(false)]);
    upkeep(&mut g, 0);
    assert!(!on_board(&g, id));
    until(&mut g, 1, TurnStep::PreCombatMain);
    for def in [catalog::forest(), catalog::forest(), catalog::island(), catalog::island()] {
        ready(&mut g, 0, def);
    }
    script(&mut g, [yes()]);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, id), (2, 2), "{}", asked(&g));
}

#[test]
fn white_scarab() {
    let mut g = pod(2);
    let (bear, warden) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::savannah_lions()));
    cast(&mut g, catalog::white_scarab(), &[perm(bear)]);
    assert!(pt(&g, bear) == (4, 4) && attack(&mut g, bear, 1) && !block(&mut g, &[(warden, bear)]));
    destroy(&mut g, warden);
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn sharding_sphinx() {
    let mut g = pod(2);
    let (id, rat, bear) = (ready(&mut g, 0, catalog::sharding_sphinx()), ready(&mut g, 0, catalog::memnite()), ready(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [yes(), yes()]);
    fight_out(&mut g, &[(id, 1), (rat, 1), (bear, 1)], &[]);
    assert_eq!(tokens(&g, 0).len(), 2);
}

#[test]
fn wispweaver_angel() {
    let mut g = pod(2);
    let bird = ready(&mut g, 0, catalog::elvish_visionary());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::wispweaver_angel());
    assert!(on_board(&g, bird) && cards(&g, 0) == 1, "{}", asked(&g));
}

#[test]
fn somberwald_alpha() {
    let mut g = pod(2);
    let (id, bear, foe) = (ready(&mut g, 0, catalog::somberwald_alpha()), ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite()));
    assert!(attack(&mut g, bear, 1) && block(&mut g, &[(foe, bear)]) && pt(&g, bear) == (3, 3));
    assert!(activate(&mut g, id, 0, &[perm(bear)]) && has(&g, bear, Keyword::Trample));
}

#[test]
fn spellbook_vendor() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::spellbook_vendor());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    settle(&mut g);
    assert_eq!((pt(&g, id), named(&g, "Sorcerer")), ((3, 3), 1), "{:?}", tokens(&g, 0).iter().map(|&t| name(&g, t)).collect::<Vec<_>>());
}

#[test]
fn wand_of_the_elements() {
    let mut g = pod(2);
    let (id, isle, peak) = (ready(&mut g, 0, catalog::wand_of_the_elements()), ready(&mut g, 0, catalog::island()), ready(&mut g, 0, catalog::mountain()));
    assert!(activate(&mut g, id, 0, &[]));
    fresh(&mut g, id);
    assert!(activate(&mut g, id, 1, &[]) && !on_board(&g, isle) && !on_board(&g, peak));
    let mut sizes: Vec<_> = tokens(&g, 0).iter().map(|&t| (pt(&g, t), flying(&g, t))).collect();
    sizes.sort_unstable();
    assert_eq!(sizes, [((2, 2), true), ((3, 3), false)]);
}

#[test]
fn warmaker_gunship() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    enters(&mut g, 0, catalog::warmaker_gunship());
    settle(&mut g);
    assert!(!on_board(&g, giant), "itself the third");
}

/// "Cast only during the declare attackers step and only if you've been attacked this step."
#[test]
fn cr_508_replies_to_an_attack() {
    for (def, check) in [
        (catalog::treetop_defense(), (|g, id| has(g, id, Keyword::Reach)) as fn(&GameState, CardId) -> bool),
        (catalog::warriors_stand(), |g, id| pt(g, id) == (4, 4)),
        (catalog::defiant_stand(), |g, id| pt(g, id) == (3, 5) && !tapped(g, id)),
    ] {
        let mut g = pod(3);
        let name = def.name;
        let (bear, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite()));
        let targets = if name == "Defiant Stand" { vec![perm(bear)] } else { vec![] };
        g.active_player_idx = 1;
        assert!(!may_cast(&g, 0, def.clone(), &targets), "{name}");
        let mut h = g.clone();
        assert!(attack(&mut h, foe, 2) && !may_cast(&h, 0, def.clone(), &targets), "{name}: another player was attacked");
        assert!(attack(&mut g, foe, 0));
        g.battlefield_find_mut(bear).unwrap().tapped = true;
        cast_by(&mut g, 0, def, &targets);
        assert!(check(&g, bear), "{name}");
    }
}

#[test]
fn waves_of_aggression() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(bear, 1)], &[]);
    cast(&mut g, catalog::waves_of_aggression(), &[]);
    assert!(!tapped(&g, bear));
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).unwrap();
        assert_eq!(g.active_player_idx, 0);
    }
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 16);
}

#[test]
fn soulstealer_axe() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::soulstealer_axe()), ready(&mut g, 0, catalog::grizzly_bears()));
    let two = lib(&mut g, 0, catalog::doom_blade());
    assert!(equip(&mut g, id, bear));
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert!(in_hand(&g, 0, two));
}

/// CR 702.72: champion, and an extra turn for a Merfolk.
#[test]
fn wanderwine_prophets() {
    let mut g = pod(2);
    let fish = ready(&mut g, 0, catalog::merfolk_looter());
    let id = enters(&mut g, 0, catalog::wanderwine_prophets());
    assert!(exiled(&g, fish) && on_board(&g, id));
    let other = ready(&mut g, 0, catalog::merfolk_looter());
    fresh(&mut g, id);
    script(&mut g, [yes(), picks(&[other])]);
    fight_out(&mut g, &[(id, 1)], &[]);
    assert!(!on_board(&g, other) || !on_board(&g, id), "{}", asked(&g));
    until(&mut g, 0, TurnStep::End);
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(g.turn_number, 2);
}

#[test]
fn wolfhunters_quiver() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::wolfhunters_quiver()), ready(&mut g, 0, catalog::grizzly_bears()));
    let wolf = ready(&mut g, 1, catalog::ulvenwald_mystics());
    assert!(equip(&mut g, id, bear));
    assert!(!activate(&mut g.clone(), bear, 1, &[perm(bear)]));
    assert!(activate(&mut g, bear, 1, &[perm(wolf)]));
    settle(&mut g);
    assert!(!on_board(&g, wolf));
    fresh(&mut g, bear);
    assert!(activate(&mut g, bear, 0, &[FOE]) && life(&g, 1) == 19);
}

#[test]
fn yuriko_hope_from_the_shadows() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    for _ in 0..3 {
        bury(&mut g, 0, catalog::forest());
    }
    script(&mut g, [DecisionAnswer::Mode(0)]);
    enters(&mut g, 0, catalog::yuriko_hope_from_the_shadows());
    assert_eq!(pt(&g, wurm), (3, 4), "{}", asked(&g));
}

#[test]
fn shields_and_frenzies_with_a_kicker() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    kicked(&mut g, catalog::shell_shield(), Some(perm(bear)));
    assert!(pt(&g, bear) == (2, 5) && has(&g, bear, Keyword::Hexproof));
    kicked(&mut g, catalog::warhosts_frenzy(), None);
    assert_eq!(pt(&g, bear), (4, 5));
    destroy(&mut g, bear);
    assert_eq!(cards(&g, 0), 1);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    kicked(&mut g, catalog::wild_onslaught(), None);
    kicked(&mut g, catalog::strength_of_the_coalition(), Some(perm(a)));
    assert_eq!((pt(&g, a), pt(&g, b)), ((7, 7), (5, 5)));
}

#[test]
fn shinen_of_lifes_roar() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let foes = [ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::hill_giant())];
    let id = hand(&mut g, 0, catalog::shinen_of_lifes_roar());
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    assert!(attack(&mut g, bear, 1));
    assert!(!block(&mut g.clone(), &[(foes[0], bear)]) && block(&mut g, &foes.map(|f| (f, bear))));
}

/// "Search your library for …" from the hand, the graveyard or the board.
#[test]
fn fetchers() {
    let mut g = pod(2);
    let ids = [catalog::bonesplitter(), catalog::voyager_staff(), catalog::trustworthy_scout(), catalog::self_assembler()].map(|d| lib(&mut g, 0, d));
    let smith = ready(&mut g, 0, catalog::steelshaper_apprentice());
    script(&mut g, [DecisionAnswer::Search(Some(ids[0]))]);
    assert!(activate(&mut g, smith, 0, &[]) && in_hand(&g, 0, ids[0]) && in_hand(&g, 0, smith));
    let scout = bury(&mut g, 0, catalog::trustworthy_scout());
    script(&mut g, [DecisionAnswer::Search(Some(ids[2]))]);
    assert!(activate(&mut g, scout, 0, &[]) && in_hand(&g, 0, ids[2]) && exiled(&g, scout));
    script(&mut g, [yes(), DecisionAnswer::Search(Some(ids[3]))]);
    enters(&mut g, 0, catalog::self_assembler());
    assert!(in_hand(&g, 0, ids[3]), "{}", asked(&g));
    let two = lib(&mut g, 0, catalog::wall_of_forgotten_pharaohs());
    script(&mut g, [DecisionAnswer::Search(Some(two))]);
    enters(&mut g, 0, catalog::tribute_mage());
    assert!(in_hand(&g, 0, two), "{}", asked(&g));
}

#[test]
fn weapon_rack() {
    let mut g = pod(2);
    let (id, bear) = (cast(&mut g, catalog::weapon_rack(), &[]), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    assert_eq!((count(&g, id, CounterType::PlusOnePlusOne), pt(&g, bear)), (2, (3, 3)));
}

#[test]
fn wormfang_behemoth() {
    let mut g = pod(2);
    let ids = [hand(&mut g, 0, catalog::opt()), hand(&mut g, 0, catalog::forest())];
    let id = enters(&mut g, 0, catalog::wormfang_behemoth());
    assert!(ids.iter().all(|&i| exiled(&g, i)));
    destroy(&mut g, id);
    assert!(ids.iter().all(|&i| in_hand(&g, 0, i)));
}

#[test]
fn skystrike_officer() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::skystrike_officer());
    assert!(attack(&mut g, id, 1) && tokens(&g, 0).len() == 1);
    ready(&mut g, 0, catalog::savannah_lions());
    assert!(!activate(&mut g, id, 0, &[]));
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sergeant_john_benton());
    }
    assert!(activate(&mut g, id, 0, &[]) && cards(&g, 0) == 1);
}

#[test]
fn triumph_of_cruelty() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::triumph_of_cruelty());
    for _ in 0..2 {
        hand(&mut g, 1, catalog::forest());
    }
    ready(&mut g, 1, catalog::grizzly_bears());
    upkeep(&mut g, 0);
    assert_eq!(cards(&g, 1), 2);
    ready(&mut g, 0, catalog::grizzly_bears());
    upkeep(&mut g, 0);
    assert_eq!(cards(&g, 1), 1);
}

#[test]
fn shard_convergence() {
    let mut g = pod(2);
    let ids = [catalog::plains(), catalog::island(), catalog::swamp(), catalog::mountain()].map(|d| lib(&mut g, 0, d));
    script(&mut g, ids.map(|i| DecisionAnswer::Search(Some(i))));
    cast(&mut g, catalog::shard_convergence(), &[]);
    assert_eq!(cards(&g, 0), 4, "{}", asked(&g));
}

#[test]
fn type_03_borg_vessel() {
    let mut g = pod(2);
    let ship = ready(&mut g, 0, catalog::type_03_borg_vessel());
    let card_id = hand(&mut g, 0, catalog::voyager_staff());
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 0);
    put(&mut g, ship, CounterType::Charge, 7);
    cast(&mut g, catalog::opt(), &[]);
    assert!(flying(&g, ship) && tokens(&g, 0).len() == 1 && kinds(&g, tokens(&g, 0)[0]) == [CreatureType::Borg]);
}

#[test]
fn war_name_aspirant() {
    let mut g = pod(2);
    let first = cast(&mut g, catalog::war_name_aspirant(), &[]);
    assert_eq!(pt(&g, first), (2, 1));
    fresh(&mut g, first);
    let rat = ready(&mut g, 1, catalog::memnite());
    assert!(attack(&mut g, first, 1) && !block(&mut g, &[(rat, first)]));
    combat(&mut g);
    let second = cast(&mut g, catalog::war_name_aspirant(), &[]);
    assert_eq!(pt(&g, second), (3, 2));
}

#[test]
fn settle_the_wilds() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::forest());
    let two = lib(&mut g, 0, catalog::grizzly_bears());
    lib(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::settle_the_wilds(), &[]);
    assert!(in_hand(&g, 0, two) && cards(&g, 0) == 1 && g.battlefield.iter().filter(|c| c.tapped).count() == 1);
}

#[test]
fn sarcatog() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::sarcatog());
    assert!(!activate(&mut g, id, 0, &[]));
    for _ in 0..2 {
        bury(&mut g, 0, catalog::forest());
    }
    ready(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, id, 0, &[]) && activate(&mut g, id, 1, &[]));
    assert_eq!((pt(&g, id), g.exile.len()), ((3, 4), 2));
}

#[test]
fn subdue() {
    let mut g = pod(2);
    let (wurm, bear) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::subdue(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (6, 10));
    fight_out(&mut g, &[(bear, 1)], &[(wurm, bear)]);
    assert!(on_board(&g, bear));
}

#[test]
fn walking_wall() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::walking_wall());
    assert!(!attack(&mut g.clone(), id, 1));
    assert!(activate(&mut g, id, 0, &[]) && !activate(&mut g, id, 0, &[]));
    assert!(pt(&g, id) == (3, 5) && attack(&mut g, id, 1));
}

#[test]
fn shadow_guildmage() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::shadow_guildmage()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, id, 0, &[perm(bear)]) && g.players[0].library[0].id == bear);
    fresh(&mut g, id);
    assert!(activate(&mut g, id, 1, &[FOE]) && (life(&g, 0), life(&g, 1)) == (19, 19));
}

#[test]
fn you_come_to_the_gnoll_camp() {
    let mut g = pod(2);
    let (bear, foes) = (ready(&mut g, 0, catalog::grizzly_bears()), [ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::hill_giant())]);
    mode(&mut g, catalog::you_come_to_the_gnoll_camp(), &foes.map(perm), 0);
    mode(&mut g, catalog::you_come_to_the_gnoll_camp(), &[perm(bear)], 1);
    assert!(pt(&g, bear) == (5, 3) && attack(&mut g, bear, 1));
    assert!(foes.iter().all(|&f| !block(&mut g.clone(), &[(f, bear)])));
}

#[test]
fn uncover_the_moon_letters() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::uncover_the_moon_letters());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::divination(), &[]);
    // Three for the mana spent, two back, and Divination's own two.
    assert_eq!((cards(&g, 0), graves(&g, 0)), (3, 3), "{}", asked(&g));
}

#[test]
fn tom_paris_risk_taker() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tom_paris_risk_taker());
    draws(&mut g, 0, 1);
    assert!(!flying(&g, id));
    draws(&mut g, 0, 1);
    assert!([Keyword::Flying, Keyword::DoubleStrike, Keyword::Vigilance, Keyword::Haste].iter().all(|k| has(&g, id, k.clone())));
}

/// CR 701.23: a clash won untaps the Forests.
#[test]
fn woodland_guidance() {
    for (mine, untapped) in [(catalog::craw_wurm(), true), (catalog::forest(), false)] {
        let mut g = pod(2);
        let (opt, forest) = (bury(&mut g, 0, catalog::opt()), ready(&mut g, 0, catalog::forest()));
        g.battlefield_find_mut(forest).unwrap().tapped = true;
        on_top(&mut g, 0, mine);
        let id = cast(&mut g, catalog::woodland_guidance(), &[perm(opt)]);
        assert!(in_hand(&g, 0, opt) && exiled(&g, id));
        assert_eq!(!tapped(&g, forest), untapped);
    }
}

#[test]
fn vastwood_zendikon() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::vastwood_zendikon(), &[perm(land)]);
    assert!(pt(&g, land) == (6, 4) && is_type(&g, land, CardType::Land));
    destroy(&mut g, land);
    assert!(in_hand(&g, 0, land));
}

#[test]
fn scuttling_butler() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::scuttling_butler());
    ready(&mut g, 0, catalog::sergeant_john_benton());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(!has(&g, id, Keyword::DoubleStrike));
    ready(&mut g, 0, catalog::shinechaser());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(has(&g, id, Keyword::DoubleStrike));
}

/// The Shoals: a card of the color with mana value X, for nothing.
#[test]
fn sickening_shoal() {
    let mut g = pod(2);
    let (wurm, pitch) = (ready(&mut g, 1, catalog::craw_wurm()), hand(&mut g, 0, catalog::sengir_vampire()));
    let card_id = hand(&mut g, 0, catalog::sickening_shoal());
    g.perform_action(GameAction::CastSpellAlternative { card_id, pitch_card: Some(pitch), target: Some(perm(wurm)), additional_targets: vec![], mode: None, x_value: Some(5) }).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, wurm) && exiled(&g, pitch));
}

#[test]
fn soul_collector() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::soul_collector()), ready(&mut g, 1, catalog::air_elemental()));
    fight_out(&mut g, &[(id, 1)], &[(bear, id)]);
    assert!(!on_board(&g, id));
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::soul_collector()), ready(&mut g, 1, catalog::grizzly_bears()));
    g.active_player_idx = 1;
    fight_out(&mut g, &[(bear, 0)], &[(id, bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

#[test]
fn yuki_onna() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let id = enters(&mut g, 0, catalog::yuki_onna());
    assert!(!on_board(&g, ring));
    script(&mut g, [yes()]);
    cast(&mut g, catalog::reach_through_mists(), &[]);
    assert!(in_hand(&g, 0, id));
}

#[test]
fn sergeant_john_benton() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::sergeant_john_benton());
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (2, 2));
}

#[test]
fn shove_aside() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    for (starter, ok) in [(0, false), (1, true)] {
        g.starting_player = starter;
        assert_eq!(may_cast(&g, 0, catalog::shove_aside(), &[perm(bear)]), ok);
    }
}

#[test]
fn sonic_screwdriver() {
    let mut g = pod(2);
    let (id, ring, bear, foe) = (ready(&mut g, 0, catalog::sonic_screwdriver()), ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite()));
    g.battlefield_find_mut(ring).unwrap().tapped = true;
    assert!(!activate(&mut g.clone(), id, 1, &[perm(id)]) && activate(&mut g, id, 1, &[perm(ring)]) && !tapped(&g, ring));
    fresh(&mut g, id);
    assert!(activate(&mut g, id, 3, &[perm(bear)]) && attack(&mut g, bear, 1) && !block(&mut g, &[(foe, bear)]));
}

#[test]
fn voidmage_husher() {
    let mut g = pod(2);
    let map = ready(&mut g, 1, catalog::thrors_map());
    g.active_player_idx = 1;
    assert!(activate_by(&mut g, 1, map, 0, &[]));
    let id = cast_by(&mut g, 0, catalog::voidmage_husher(), &[]);
    assert_eq!(cards(&g, 1) + graves(&g, 1), 0, "countered");
    script(&mut g, [yes()]);
    cast_by(&mut g, 0, catalog::opt(), &[]);
    assert!(in_hand(&g, 0, id));
}

#[test]
fn war_machine_legacy_of_iron() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::war_machine_legacy_of_iron()), ready(&mut g, 0, catalog::grizzly_bears()));
    plus(&mut g, id, 2);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((pt(&g, id), pt(&g, bear)), ((3, 5), (5, 2)));
}

#[test]
fn scout_the_borders() {
    let mut g = pod(2);
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [picks(&[wurm])]);
    cast(&mut g, catalog::scout_the_borders(), &[]);
    assert!(in_hand(&g, 0, wurm) && graves(&g, 0) == 5, "{}", asked(&g));
}

#[test]
fn squires_devotion() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::squires_devotion(), &[perm(bear)]);
    assert!(pt(&g, bear) == (3, 3) && has(&g, bear, Keyword::Lifelink) && has(&g, tokens(&g, 0)[0], Keyword::Lifelink));
}

#[test]
fn scrollshift() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::elvish_visionary());
    cast(&mut g, catalog::scrollshift(), &[perm(elf)]);
    assert!(on_board(&g, elf) && cards(&g, 0) == 2);
    cast(&mut g, catalog::scrollshift(), &[]);
    assert_eq!(cards(&g, 0), 3);
}

/// Ravenous: X counters, and a card at five.
#[test]
fn tervigon() {
    let mut g = pod(2);
    for (x, drawn) in [(4, 0), (5, 1)] {
        let id = hand(&mut g, 0, catalog::tervigon());
        let before = cards(&g, 0) - 1;
        assert!(cast_x(&mut g, id, &[], Some(x), None));
        assert_eq!((pt(&g, id), cards(&g, 0) - before), ((x as i32, x as i32), drawn));
        fresh(&mut g, id);
    }
    let id = of_name(&g, "Tervigon")[1];
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!(tokens(&g, 0).len(), 5);
}

#[test]
fn wildwood_escort() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let id = enters(&mut g, 0, catalog::wildwood_escort());
    assert!(in_hand(&g, 0, bear));
    destroy(&mut g, id);
    assert!(exiled(&g, id));
}

/// CR 702.37: turned face up, each does its thing.
#[test]
fn turned_face_up() {
    let mut g = pod(2);
    let (elf, dragon) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::shivan_dragon()));
    for def in [catalog::tribal_forcemage(), catalog::stormwing_dragon()] {
        let card_id = hand(&mut g, 0, def);
        flood(&mut g, 0);
        g.perform_action(GameAction::CastFaceDown { card_id }).unwrap();
        drain_stack(&mut g);
        flood(&mut g, 0);
        script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Elf)]);
        g.perform_action(GameAction::TurnFaceUp { card_id }).unwrap();
        drain_stack(&mut g);
    }
    assert!(pt(&g, elf) == (3, 3) && has(&g, elf, Keyword::Trample));
    assert_eq!((pt(&g, dragon), pt(&g, of_name(&g, "Stormwing Dragon")[0])), ((6, 6), (4, 4)));
}

#[test]
fn skanos_white_dragon_vassal() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::skanos_white_dragon_vassal()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(attack_all(&mut g, &[(id, 1), (bear, 1)]));
    assert!(pt(&g, bear) == (6, 2) && has(&g, bear, Keyword::Lifelink));
}

/// CR 514.2: damage stays on their creatures past the cleanup step.
#[test]
fn uthgardt_fury() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::uthgardt_fury());
    let (wurm, mine) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 0, catalog::craw_wurm()));
    for id in [wurm, mine] {
        cast(&mut g, catalog::lightning_bolt(), &[perm(id)]);
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!([wurm, mine].map(|i| g.battlefield_find(i).unwrap().damage), [3, 0]);
}

#[test]
fn spot_felis_catus() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::spot_felis_catus());
    enters(&mut g, 0, catalog::the_tenth_doctor());
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(named(&g, "Food"), 2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    assert!(activate(&mut g, id, 0, &[perm(ring)]) && !on_board(&g, ring) && named(&g, "Food") == 1);
}

#[test]
fn spincrusher() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::spincrusher()), ready(&mut g, 1, catalog::memnite()));
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0) && block(&mut g, &[(id, bear)]) && pt(&g, id) == (1, 3));
    assert!(activate(&mut g, id, 0, &[]) && has(&g, id, Keyword::Unblockable) && !activate(&mut g, id, 0, &[]));
}

#[test]
fn scent_of_nightshade() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let ids = [hand(&mut g, 0, catalog::doom_blade()), hand(&mut g, 0, catalog::raise_dead()), hand(&mut g, 0, catalog::opt())];
    script(&mut g, [picks(&ids[..2])]);
    cast(&mut g, catalog::scent_of_nightshade(), &[perm(giant)]);
    assert_eq!(pt(&g, giant), (1, 1), "{}", asked(&g));
}

#[test]
fn silent_gravestone() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::silent_gravestone()), bury(&mut g, 0, catalog::grizzly_bears()));
    bury(&mut g, 1, catalog::opt());
    assert!(!legal(&g, catalog::raise_dead(), &[perm(bear)]));
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((graves(&g, 0), graves(&g, 1), exiled(&g, id), cards(&g, 0)), (0, 0, true, 1));
}

#[test]
fn shisato_whispering_hunter() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::shisato_whispering_hunter());
    let land = ready(&mut g, 1, catalog::forest());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    fight_out(&mut g, &[(id, 1)], &[]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, land));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!on_board(&g, id), "the only Snake");
}

#[test]
fn uyo_silent_prophet() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::uyo_silent_prophet());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::island());
    }
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[FOE]);
    assert!(activate(&mut g, id, 0, &[perm(bolt)]));
    assert_eq!((life(&g, 1), cards(&g, 0)), (14, 2));
}

#[test]
fn sunbringers_touch() {
    let mut g = pod(2);
    let (bear, wurm) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::craw_wurm()));
    for _ in 0..3 {
        hand(&mut g, 0, catalog::forest());
    }
    cast(&mut g, catalog::sunbringers_touch(), &[]);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Trample), has(&g, wurm, Keyword::Trample)), ((5, 5), true, false));
}

#[test]
fn shadowheart_cleric_of_trickery() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::shadowheart_cleric_of_trickery());
    end_step(&mut g, 0);
    assert_eq!((life(&g, 0), cards(&g, 0)), (19, 1));
}

/// The Vivid lands: two charges of any color, then their own.
#[test]
fn vivid_lands() {
    for (def, own) in [(catalog::vivid_marsh(), Color::Black), (catalog::vivid_grove(), Color::Green), (catalog::vivid_crag(), Color::Red)] {
        let mut g = pod(2);
        let name = def.name;
        let id = hand(&mut g, 0, def);
        g.perform_action(GameAction::PlayLand(id)).unwrap();
        settle(&mut g);
        assert!(tapped(&g, id) && count(&g, id, CounterType::Charge) == 2, "{name}");
        for (index, color, left) in [(1, Color::White, 1), (0, own, 1)] {
            fresh(&mut g, id);
            g.players[0].mana_pool = Default::default();
            script(&mut g, [DecisionAnswer::Color(color)]);
            g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
            assert_eq!((g.players[0].mana_pool.amount(color), count(&g, id, CounterType::Charge)), (1, left), "{name}");
        }
    }
}

#[test]
fn threnody_singer() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    ready(&mut g, 0, catalog::air_elemental());
    enters(&mut g, 0, catalog::threnody_singer());
    assert_eq!(pt(&g, wurm), (3, 4), "{{U}}{{U}} and {{U}}");
}

#[test]
fn vent_sentinel() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::vent_sentinel());
    ready(&mut g, 0, catalog::snow_fortress());
    assert!(activate(&mut g, id, 0, &[FOE]) && life(&g, 1) == 18);
}

#[test]
fn thunderwolf_cavalry() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::thunderwolf_cavalry()), ready(&mut g, 0, catalog::grizzly_bears()));
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!((pt(&g, id), pt(&g, bear)), ((4, 4), (3, 3)));
}

/// "Remove a +1/+1 counter": a point of damage, or a counter handed on.
#[test]
fn counters_spent() {
    let mut g = pod(2);
    let (hydra, spike) = (cast(&mut g, catalog::spitting_hydra(), &[]), cast(&mut g, catalog::spike_colony(), &[]));
    let rat = ready(&mut g, 1, catalog::memnite());
    assert_eq!((pt(&g, hydra), pt(&g, spike)), ((4, 4), (4, 4)));
    assert!(activate(&mut g, hydra, 0, &[perm(rat)]) && activate(&mut g, spike, 0, &[perm(hydra)]));
    settle(&mut g);
    assert_eq!((on_board(&g, rat), pt(&g, hydra), pt(&g, spike)), (false, (4, 4), (3, 3)));
}

#[test]
fn sibling_rivalry() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::sibling_rivalry(), &[perm(bear)]);
    assert!(attack(&mut g, bear, 1) && tapped(&g, of_name(&g, "Powerstone")[0]));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

#[test]
fn skymark_roc() {
    let mut g = pod(2);
    let (id, bear, wurm) = (ready(&mut g, 0, catalog::skymark_roc()), ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    script(&mut g, [yes()]);
    assert!(attack(&mut g, id, 1));
    assert!(in_hand(&g, 1, bear) && on_board(&g, wurm), "{}", asked(&g));
}

#[test]
fn urborg_stalker() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::urborg_stalker());
    ready(&mut g, 1, catalog::sol_ring());
    ready(&mut g, 2, catalog::forest());
    for seat in 0..3 {
        upkeep(&mut g, seat);
    }
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [20, 19, 20]);
}

#[test]
fn vigilant_martyr() {
    let mut g = pod(2);
    let (id, prop) = (ready(&mut g, 0, catalog::vigilant_martyr()), ready(&mut g, 0, catalog::propaganda()));
    let spell = announce(&mut g, 1, catalog::naturalize(), &[perm(prop)]);
    assert!(activate(&mut g, id, 1, &[perm(spell)]));
    assert!(in_graveyard(&g, 1, spell) && on_board(&g, prop) && !on_board(&g, id));
}

#[test]
fn veil_of_assimilation() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::veil_of_assimilation());
    enters(&mut g, 0, catalog::sol_ring());
    assert!(pt(&g, bear) == (4, 4) && has(&g, bear, Keyword::Vigilance));
}

#[test]
fn talas_lookout() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::talas_lookout());
    destroy(&mut g, id);
    assert_eq!((cards(&g, 0), graves(&g, 0)), (1, 2));
}

#[test]
fn sister_of_silence() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    cast_by(&mut g, 0, catalog::sister_of_silence(), &[]);
    assert!(in_graveyard(&g, 1, bolt) && life(&g, 0) == 20);
}

#[test]
fn shared_trauma() {
    let mut g = pod(3);
    flood(&mut g, 1);
    script(&mut g, [DecisionAnswer::Amount(3), DecisionAnswer::Amount(2), DecisionAnswer::Amount(0)]);
    cast(&mut g, catalog::shared_trauma(), &[]);
    assert_eq!([0, 1, 2].map(|s| graves(&g, s)), [6, 5, 5], "{}", asked(&g));
}

#[test]
fn super_speed() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::super_speed(), &[perm(bear)]);
    assert!(pt(&g, bear) == (3, 2) && has(&g, bear, Keyword::FirstStrike) && has(&g, bear, Keyword::Haste));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!has(&g, bear, Keyword::FirstStrike) && has(&g, bear, Keyword::Haste));
}

#[test]
fn shinechaser() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::shinechaser());
    ready(&mut g, 0, catalog::sol_ring());
    assert_eq!(pt(&g, id), (2, 2));
    ready(&mut g, 0, catalog::propaganda());
    assert_eq!(pt(&g, id), (3, 3));
}

#[test]
fn sewer_plague() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::sewer_plague(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (4, 2));
    upkeep(&mut g, 1);
    assert_eq!(pt(&g, wurm), (3, 1));
    upkeep(&mut g, 0);
    settle(&mut g);
    assert!(!on_board(&g, wurm));
}

#[test]
fn tegan_jovanka() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tegan_jovanka());
    let (rat, bear) = (ready(&mut g, 0, catalog::memnite()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(attack_all(&mut g, &[(rat, 1), (bear, 1)]));
    assert!(pt(&g, rat) == (2, 2) && has(&g, rat, Keyword::Indestructible) && pt(&g, bear) == (2, 2));
}

#[test]
fn tardis() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tardis());
    ready(&mut g, 0, catalog::the_tenth_doctor());
    let pilot = ready(&mut g, 0, catalog::craw_wurm());
    g.perform_action(GameAction::Crew { vehicle: id, crew_creatures: vec![pilot] }).unwrap();
    drain_stack(&mut g);
    assert!(attack(&mut g, id, 1));
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    g.step = TurnStep::PostCombatMain;
    script(&mut g, [yes()]);
    cast(&mut g, catalog::craw_wurm(), &[]);
    assert!(on_board(&g, bear), "{}", asked(&g));
}

#[test]
fn team_tactics() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::team_tactics(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::DoubleStrike) && !has(&g, bear, Keyword::Trample));
}

#[test]
fn wingbane_vantasaur() {
    for (mode, name) in [(0, "Savage Stomp"), (1, "Naturalize")] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Mode(mode)]);
        enters(&mut g, 0, catalog::wingbane_vantasaur());
        assert_eq!(g.players[0].hand[0].definition.name, name);
    }
}

/// CR 705: the count named, flipped until one is lost.
#[test]
fn squees_revenge() {
    let mut seen = [false; 2];
    for seed in 0..16 {
        let mut g = pod(2);
        g.rng.reseed(seed);
        script(&mut g, [DecisionAnswer::Amount(2)]);
        cast(&mut g, catalog::squees_revenge(), &[]);
        assert!(matches!(cards(&g, 0), 0 | 4), "{}", cards(&g, 0));
        seen[usize::from(cards(&g, 0) == 4)] = true;
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn thieves_fortune() {
    let mut g = pod(2);
    let ids = [catalog::opt(), catalog::sol_ring()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&[ids[0]])]);
    cast(&mut g, catalog::thieves_fortune(), &[]);
    assert!(in_hand(&g, 0, ids[0]) && g.players[0].library.len() == 11, "{}", asked(&g));
}

#[test]
fn skeleton_key() {
    let mut g = pod(2);
    let (id, bear, giant) = (ready(&mut g, 0, catalog::skeleton_key()), ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(equip(&mut g, id, bear) && attack(&mut g, bear, 1) && !block(&mut g, &[(giant, bear)]));
    script(&mut g, [yes()]);
    combat(&mut g);
    assert_eq!((cards(&g, 0), graves(&g, 0)), (0, 1));
}
