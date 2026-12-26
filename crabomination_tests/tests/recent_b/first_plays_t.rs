//! Cards no test had ever played: names `s` to `z`, second part.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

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

fn controller(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

fn seven_buried(g: &mut GameState, seat: usize) {
    for _ in 0..7 {
        bury(g, seat, catalog::memnite());
    }
}

/// Casts a card some effect lets seat 0 play out of exile.
fn cast_there(g: &mut GameState, card_id: CardId, target: Option<Target>) -> bool {
    g.priority.player_with_priority = 0;
    let act = GameAction::CastFromZoneWithoutPaying { card_id, target, additional_targets: vec![], mode: None, x_value: None };
    let ok = g.perform_action(act).is_ok();
    drain_stack(g);
    ok
}

#[test]
fn tempest_hawk() {
    let mut g = pod(2);
    let hawk = ready(&mut g, 0, catalog::tempest_hawk());
    let next = lib(&mut g, 0, catalog::tempest_hawk());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(next))]);
    fight_out(&mut g, &[(hawk, 1)], &[]);
    assert!(in_hand(&g, 0, next));
}

/// "You may reveal a … card from among them": what may be taken, and what may not.
#[test]
fn looks_that_keep_one_kind() {
    for (def, good, bad, look) in [
        (catalog::skalla_wolf(), catalog::llanowar_elves(), catalog::opt(), 5),
        (catalog::spock_always_your_friend(), catalog::opt(), catalog::memnite(), 4),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let deep = 10 - (look - 2);
        let (yes_card, no_card) = (on_top(&mut g, 0, good), on_top(&mut g, 0, bad));
        script(&mut g, [picks(&[yes_card])]);
        enters(&mut g, 0, def);
        assert!(in_hand(&g, 0, yes_card) && !in_hand(&g, 0, no_card), "{name}: {}", asked(&g));
        // The cards it didn't see are on top now.
        let at = g.players[0].library.iter().position(|c| c.id == no_card).unwrap();
        assert!(at >= deep, "{name}: {at}");
    }
}

#[test]
fn stoneforge_acolyte() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::stoneforge_acolyte());
    assert!(!activate(&mut g, id, 0, &[]));
    let ally = ready(&mut g, 0, catalog::stoneforge_acolyte());
    let axe = on_top(&mut g, 0, catalog::bonesplitter());
    script(&mut g, [picks(&[axe])]);
    assert!(activate(&mut g, id, 0, &[]));
    assert!(tapped(&g, ally) && in_hand(&g, 0, axe), "{}", asked(&g));
}

#[test]
fn test_of_priorities() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let spell = hand(&mut g, 0, catalog::test_of_priorities());
    assert!(cast_x(&mut g, spell, &[perm(bear)], None, Some(1)));
    assert!(exiled(&g, bear));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(on_board(&g, bear));
    until(&mut g, 0, TurnStep::PreCombatMain);
    let (before, spell) = (cards(&g, 0), hand(&mut g, 0, catalog::test_of_priorities()));
    assert!(cast_x(&mut g, spell, &[], None, Some(0)));
    assert_eq!(cards(&g, 0), before + 1);
}

#[test]
fn wary_zone_guard() {
    let mut g = pod(2);
    let land = bury(&mut g, 0, catalog::forest());
    let id = cast(&mut g, catalog::wary_zone_guard(), &[]);
    assert!(tapped(&g, id));
    script(&mut g, [on(land)]);
    until(&mut g, 0, TurnStep::PostCombatMain);
    drain_stack(&mut g);
    assert!(on_board(&g, land) && pt(&g, id) == (4, 4), "{}", asked(&g));
}

#[test]
fn victor_timely_wily_tycoon() {
    let mut g = pod(2);
    let spell = bury(&mut g, 0, catalog::divination());
    bury(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes(), yes()]);
    enters(&mut g, 0, catalog::victor_timely_wily_tycoon());
    assert!(cards(&g, 0) == 2 && exiled(&g, spell), "{}", asked(&g));
}

#[test]
fn the_prydwen_steel_flagship() {
    let mut g = pod(2);
    let ship = enters(&mut g, 0, catalog::the_prydwen_steel_flagship());
    assert_eq!(tokens(&g, 0).len(), 0);
    enters(&mut g, 0, catalog::sol_ring());
    let knight = tokens(&g, 0)[0];
    assert_eq!((pt(&g, knight), g.battlefield_find(ship).is_some()), ((4, 4), true));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, knight), (2, 2));
}

#[test]
fn too_evil_to_stay_dead() {
    let mut g = pod(2);
    let (bear, wurm) = (bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::craw_wurm()));
    assert!(!legal(&g, catalog::too_evil_to_stay_dead(), &[perm(wurm)]));
    cast(&mut g, catalog::too_evil_to_stay_dead(), &[perm(bear)]);
    assert!(on_board(&g, bear));
}

#[test]
fn scion_of_stygia() {
    for (roll, stuck) in [(9, false), (10, true)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::DieRoll(roll)]);
        enters(&mut g, 0, catalog::scion_of_stygia());
        assert!(tapped(&g, bear), "{roll}: {}", asked(&g));
        until(&mut g, 1, TurnStep::PreCombatMain);
        assert_eq!(tapped(&g, bear), stuck, "{roll}");
    }
}

#[test]
fn trickery_charm() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let spell = hand(&mut g, 0, catalog::trickery_charm());
    assert!(cast_x(&mut g, spell, &[perm(bear)], None, Some(0)));
    assert!(flying(&g, bear));
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    let spell = hand(&mut g, 0, catalog::trickery_charm());
    assert!(cast_x(&mut g, spell, &[perm(bear)], None, Some(1)));
    assert_eq!(g.computed_permanent(bear).unwrap().subtypes().creature_types.to_vec(), [CreatureType::Goblin], "{}", asked(&g));
}

/// The opponent names a card, you pay to make them name another, and the last one is yours.
#[test]
fn shrouded_lore() {
    let mut g = pod(2);
    let ids = [bury(&mut g, 0, catalog::forest()), bury(&mut g, 0, catalog::craw_wurm())];
    script(&mut g, [picks(&[ids[0]]), yes(), picks(&[ids[1]]), DecisionAnswer::Bool(false)]);
    cast(&mut g, catalog::shrouded_lore(), &[Target::Player(1)]);
    assert!(in_hand(&g, 0, ids[1]) && !in_hand(&g, 0, ids[0]), "{}", asked(&g));
}

#[test]
fn tempting_licid() {
    let mut g = pod(2);
    let (licid, bear) = (ready(&mut g, 0, catalog::tempting_licid()), ready(&mut g, 0, catalog::grizzly_bears()));
    let walls = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::hill_giant())];
    assert!(activate(&mut g, licid, 0, &[perm(bear)]));
    assert!(attack(&mut g, bear, 1));
    assert!(!block(&mut g.clone(), &[(walls[0], bear)]));
    assert!(block(&mut g, &walls.map(|w| (w, bear))));
}

#[test]
fn water_tribe_rallier() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::water_tribe_rallier());
    let ids = [catalog::craw_wurm(), catalog::hill_giant()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&[ids[1]])]);
    assert!(activate(&mut g, id, 0, &[]));
    assert!(in_hand(&g, 0, ids[1]) && !in_hand(&g, 0, ids[0]), "{}", asked(&g));
}

#[test]
fn tamiyo_upriser_crowned() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::tamiyo_upriser_crowned());
    assert_eq!(g.monarch, Some(0));
    let hits = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite())];
    g.active_player_idx = 1;
    fight_out(&mut g, &hits.map(|h| (h, 0)), &[]);
    assert_eq!(hits.map(|h| (tapped(&g, h), count(&g, h, CounterType::Stun))), [(true, 1); 2]);
}

#[test]
fn skyline_savior() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [picks(&[bear])]);
    enters(&mut g, 0, catalog::skyline_savior());
    assert!(in_hand(&g, 0, bear), "{}", asked(&g));
    assert!(cast_x(&mut g, bear, &[], None, None));
    assert_eq!((pt(&g, bear), flying(&g, bear)), ((3, 3), true));
    assert_eq!(g.computed_permanent(bear).unwrap().subtypes().creature_types.to_vec(), [CreatureType::Bear, CreatureType::Angel]);
}

#[test]
fn spiked_pit_trap() {
    for (roll, gold) in [(9, 0), (10, 1)] {
        let mut g = pod(2);
        let (trap, wurm) = (ready(&mut g, 0, catalog::spiked_pit_trap()), ready(&mut g, 1, catalog::craw_wurm()));
        script(&mut g, [DecisionAnswer::DieRoll(roll)]);
        assert!(activate(&mut g, trap, 0, &[perm(wurm)]));
        settle(&mut g);
        assert_eq!((on_board(&g, wurm), tokens(&g, 0).len()), (false, gold), "{roll}");
    }
}

#[test]
fn villainous_hideout() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::villainous_hideout());
    let (bear, man) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::stilt_man_towering_terror()));
    assert!(!activate(&mut g, land, 2, &[perm(bear)]));
    let bolt = hand(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Discard(vec![bolt])]);
    assert!(activate(&mut g, land, 2, &[perm(man)]));
    assert_eq!((pt(&g, man), graves(&g, 0)), ((5, 3), 1));
}

#[test]
fn saurian_explorer() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::saurian_explorer());
    assert!(activate(&mut g, id, 0, &[]));
    let planet = of_name(&g, "New Planet")[0];
    assert_eq!((pt(&g, id), tapped(&g, planet)), ((6, 5), true));
    g.battlefield_find_mut(planet).unwrap().tapped = false;
    let had = g.players[0].mana_pool.floating();
    let mut act = |c| {
        script(&mut g, [DecisionAnswer::Color(c)]);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility { card_id: planet, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
    };
    act(Color::Blue).unwrap();
    assert_eq!(g.players[0].mana_pool.floating(), had + 1);
}

#[test]
fn u_s_s_reliant_from_hells_heart() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let ship = enters(&mut g, 0, catalog::u_s_s_reliant_from_hells_heart());
    assert_eq!(count(&g, bear, CounterType::Finality), 1);
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
    put(&mut g, ship, CounterType::Charge, 10);
    g.clear_sickness(ship);
    let again = bury(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(ship, 1)], &[]);
    drain_stack(&mut g);
    assert!(flying(&g, ship) && on_board(&g, again));
}

#[test]
fn shivan_sand_mage() {
    let mut g = pod(2);
    let slow = hand(&mut g, 0, catalog::shivan_sand_mage());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Suspend { card_id: slow }).unwrap();
    drain_stack(&mut g);
    let time = |g: &GameState| g.exile.iter().find(|c| c.id == slow).map(|c| c.counter_count(CounterType::Time));
    assert_eq!(time(&g), Some(4));
    script(&mut g, [DecisionAnswer::Mode(1)]);
    enters(&mut g, 0, catalog::shivan_sand_mage());
    assert_eq!(time(&g), Some(6), "{}", asked(&g));
}

#[test]
fn salacinder_and_soot_rascals() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(1)]);
    enters(&mut g, 0, catalog::salacinder_and_soot_rascals());
    script(&mut g, [DecisionAnswer::Mode(0)]);
    cast(&mut g, catalog::air_elemental(), &[]);
    let names: Vec<_> = g.players[0].hand.iter().map(|c| c.definition.name).collect();
    assert_eq!(names, ["Rite of Flame", "Take Inventory"]);
}

#[test]
fn sanguine_spy() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sanguine_spy());
    for def in [catalog::forest(), catalog::opt(), catalog::grizzly_bears(), catalog::divination()] {
        bury(&mut g, 0, def);
    }
    script(&mut g, [yes()]);
    end_step(&mut g, 0);
    assert_eq!((life(&g, 0), cards(&g, 0)), (20, 0));
    bury(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    end_step(&mut g, 0);
    assert_eq!((life(&g, 0), cards(&g, 0)), (18, 1));
}

#[test]
fn scour_the_scene() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::scour_the_scene());
    let detective = tokens(&g, 0)[0];
    let chest = ready(&mut g, 0, catalog::commanders_sphere());
    script(&mut g, [picks(&[detective])]);
    assert!(activate(&mut g, chest, 1, &[]));
    assert_eq!(pt(&g, detective), (3, 2), "{}", asked(&g));
}

#[test]
fn the_trickster_gods_heist() {
    let mut g = pod(2);
    let (mine, theirs) = (ready(&mut g, 0, catalog::memnite()), ready(&mut g, 1, catalog::craw_wurm()));
    script(&mut g, [yes()]);
    let saga = cast(&mut g, catalog::the_trickster_gods_heist(), &[]);
    assert_eq!((controller(&g, mine), controller(&g, theirs)), (1, 0), "{}", asked(&g));
    let (ring, vault) = (ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 1, catalog::mana_vault()));
    ready(&mut g, 1, catalog::propaganda());
    script(&mut g, [yes()]);
    chapter(&mut g, saga, 2);
    assert_eq!((controller(&g, ring), controller(&g, vault)), (1, 0), "{}", asked(&g));
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    chapter(&mut g, saga, 3);
    assert_eq!((life(&g, 0), life(&g, 1)), (23, 17));
}

#[test]
fn u_s_s_stargazer_here_and_there() {
    let mut g = pod(2);
    let ship = ready(&mut g, 0, catalog::u_s_s_stargazer_here_and_there());
    assert!(!attack(&mut g, ship, 1));
    put(&mut g, ship, CounterType::Charge, 6);
    assert!(attack(&mut g, ship, 1));
    let twin = tokens(&g, 0)[0];
    assert!(tapped(&g, twin) && flying(&g, twin) && pt(&g, twin) == (4, 3));
    combat(&mut g);
    assert_eq!((life(&g, 1), on_board(&g, twin)), (12, false));
}

#[test]
fn warp_core() {
    let mut g = pod(2);
    let land = lib(&mut g, 0, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(land))]);
    let core = enters(&mut g, 0, catalog::warp_core());
    assert!(in_hand(&g, 0, land));
    let ship = ready(&mut g, 0, catalog::u_s_s_stargazer_here_and_there());
    assert!(activate(&mut g, core, 0, &[perm(ship)]));
    assert_eq!(count(&g, ship, CounterType::Charge), 2);
}

#[test]
fn slithery_stalker() {
    let mut g = pod(2);
    let (bear, giant) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    let id = enters(&mut g, 0, catalog::slithery_stalker());
    assert!(exiled(&g, bear) && on_board(&g, giant));
    destroy(&mut g, id);
    assert!(on_board(&g, bear) && controller(&g, bear) == 1);
}

#[test]
fn sawback_manticore() {
    let mut g = pod(2);
    let (id, giant) = (ready(&mut g, 0, catalog::sawback_manticore()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(!activate(&mut g, id, 1, &[perm(id)]));
    assert!(attack(&mut g, id, 1));
    assert!(block(&mut g, &[(giant, id)]));
    assert!(activate(&mut g, id, 1, &[perm(giant)]));
    assert!(!activate(&mut g, id, 1, &[perm(giant)]));
    assert_eq!(g.battlefield_find(giant).unwrap().damage, 2);
}

#[test]
fn the_immortal_weapons() {
    let mut g = pod(2);
    let opt = bury(&mut g, 0, catalog::opt());
    let id = enters(&mut g, 0, catalog::the_immortal_weapons());
    assert!(in_hand(&g, 0, opt));
    assert!(cast_x(&mut g, opt, &[], None, None));
    assert_eq!((pt(&g, id), has(&g, id, Keyword::Menace)), ((6, 4), true));
}

/// Costs {2} more with no Giant to show, and gives a spell away with each attack.
#[test]
fn surtland_elementalist() {
    let afford = |giant: bool, mana: u32| {
        let mut g = pod(2);
        if giant {
            hand(&mut g, 0, catalog::hill_giant());
        }
        let card_id = hand(&mut g, 0, catalog::surtland_elementalist());
        g.players[0].mana_pool.add(Color::Blue, 2);
        g.players[0].mana_pool.add_colorless(mana);
        g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert_eq!([afford(true, 5), afford(false, 5), afford(false, 7)], [true, false, true]);
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::surtland_elementalist());
    let spell = hand(&mut g, 0, catalog::divination());
    script(&mut g, [picks(&[spell]), yes()]);
    assert!(attack(&mut g, id, 1));
    assert_eq!(cards(&g, 0), 2, "{}", asked(&g));
}

#[test]
fn savvy_trader() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::savvy_trader());
    assert!(exiled(&g, bear));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    g.players[0].mana_pool.add(Color::Green, 1);
    assert!(cast_there(&mut g, bear, None) && on_board(&g, bear));
}

#[test]
fn synth_eradicator() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::synth_eradicator());
    script(&mut g, [DecisionAnswer::Amount(0)]);
    assert!(attack(&mut g, id, 1));
    assert_eq!((g.players[0].energy, g.exile.len()), (2, 1));
    g.players[0].energy = 3;
    g.battlefield_find_mut(id).unwrap().tapped = false;
    assert!(activate(&mut g, id, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 1), g.players[0].energy), (17, 0));
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::synth_eradicator());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(attack(&mut g, id, 1));
    assert_eq!(g.players[0].energy, 0);
    g.step = TurnStep::PostCombatMain;
    let land = g.exile[0].id;
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(GameAction::PlayLand(land)).is_ok(), "{}", asked(&g));
}

#[test]
fn surgical_metamorph() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::propaganda());
    let id = cast_copy(&mut g, catalog::surgical_metamorph(), ring);
    assert_eq!(name(&g, id), "Propaganda", "{}", asked(&g));
    let types = g.computed_permanent(id).unwrap().card_types().clone();
    assert!(types.contains(&CardType::Artifact) && types.contains(&CardType::Enchantment) && !types.contains(&CardType::Creature));
}

#[test]
fn unruly_krasis() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::unruly_krasis()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (7, 7));
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (7, 7), "adapt with counters does nothing");
    script(&mut g, [yes()]);
    assert!(attack(&mut g, id, 1));
    assert_eq!(pt(&g, bear), (7, 7), "{}", asked(&g));
}

#[test]
fn wilson_subtle_bear() {
    let mut g = pod(2);
    let (id, bear, foe) = (bury(&mut g, 0, catalog::wilson_subtle_bear()), ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite()));
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    assert!(exiled(&g, id));
    assert!(attack(&mut g, bear, 1));
    assert!(!block(&mut g, &[(foe, bear)]));
}

#[test]
fn sigardian_evangel() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    enters(&mut g, 0, catalog::sigardian_evangel());
    assert!(tapped(&g, ring));
    let copy = g.players[0].hand[0].id;
    assert_eq!(g.players[0].hand[0].definition.name, "Sigardian Evangel");
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(in_graveyard(&g, 0, copy));
}

#[test]
fn soul_servitude() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let forest = hand(&mut g, 0, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![forest])]);
    cast(&mut g, catalog::soul_servitude(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, wurm) && in_graveyard(&g, 0, forest), "{}", asked(&g));
    let copy = &g.players[0].hand[0];
    assert_eq!(copy.definition.name, "Craw Wurm");
    let card_id = copy.id;
    // Prismatic: mana of any type pays for it.
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Black, 6);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
}

#[test]
fn vibranium_strike_gauntlets() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let id = cast(&mut g, catalog::vibranium_strike_gauntlets(), &[]);
    assert_eq!(g.battlefield_find(id).unwrap().attached_to, Some(bear));
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!((life(&g, 1), cards(&g, 0), has(&g, bear, Keyword::Trample)), (15, 1, true));
}

#[test]
fn sparkhunter_masticore() {
    let mut g = pod(2);
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 3);
    let card_id = hand(&mut g, 0, catalog::sparkhunter_masticore());
    flood(&mut g, 0);
    let act = GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(act.clone()).is_err());
    hand(&mut g, 0, catalog::forest());
    g.perform_action(act).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, card_id) && graves(&g, 0) == 1);
    assert!(activate(&mut g, card_id, 0, &[perm(jace)]));
    assert_eq!(count(&g, jace, CounterType::Loyalty), 2);
    assert!(activate(&mut g, card_id, 1, &[]));
    destroy(&mut g, card_id);
    assert!(on_board(&g, card_id));
}

#[test]
fn shadow_prophecy() {
    let mut g = pod(2);
    for def in [catalog::island(), catalog::forest(), catalog::swamp(), catalog::swamp()] {
        ready(&mut g, 0, def);
    }
    let ids = [catalog::opt(), catalog::sol_ring(), catalog::memnite()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&ids[..2])]);
    cast(&mut g, catalog::shadow_prophecy(), &[]);
    assert_eq!(ids.map(|id| in_hand(&g, 0, id)), [true, true, false], "{}", asked(&g));
    assert!(in_graveyard(&g, 0, ids[2]) && life(&g, 0) == 18);
}

#[test]
fn traumatic_prank() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    cast(&mut g, catalog::traumatic_prank(), &[perm(bear)]);
    assert!(controller(&g, bear) == 0 && !tapped(&g, bear) && has(&g, bear, Keyword::Haste));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(controller(&g, bear) == 1 && has(&g, bear, Keyword::Haste) && has(&g, bear, Keyword::CantBlock));
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 19));
}

#[test]
fn stensia_uprising() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::stensia_uprising());
    for _ in 0..10 {
        ready(&mut g, 0, catalog::memnite());
    }
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    end_step(&mut g, 0);
    assert_eq!((on_board(&g, id), life(&g, 1), tokens(&g, 0).len()), (true, 20, 1), "twelve permanents");
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    end_step(&mut g, 0);
    assert_eq!((on_board(&g, id), life(&g, 1), tokens(&g, 0).len()), (false, 13, 2), "{}", asked(&g));
}

#[test]
fn territorial_witchstalker() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::territorial_witchstalker());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(!attack(&mut g.clone(), id, 1));
    ready(&mut g, 0, catalog::craw_wurm());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(pt(&g, id) == (3, 3) && attack(&mut g, id, 1));
}

#[test]
fn sarkhan_fireblood() {
    let mut g = pod(2);
    let id = walker(&mut g, 0, catalog::sarkhan_fireblood(), 8);
    let forest = hand(&mut g, 0, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![forest])]);
    assert!(loyalty(&mut g, id, 0, None));
    assert!(in_graveyard(&g, 0, forest) && cards(&g, 0) == 1);
    g.battlefield_find_mut(id).unwrap().loyalty_uses_this_turn = 0;
    g.players[0].mana_pool = Default::default();
    assert!(loyalty(&mut g, id, 1, None));
    let bolt = hand(&mut g, 0, catalog::opt());
    let act = GameAction::CastSpell { card_id: bolt, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.players[0].mana_pool.floating() == 2 && g.perform_action(act).is_err());
    g.battlefield_find_mut(id).unwrap().loyalty_uses_this_turn = 0;
    assert!(loyalty(&mut g, id, 2, None));
    assert_eq!(tokens(&g, 0).iter().filter(|&&t| pt(&g, t) == (5, 5) && flying(&g, t)).count(), 4);
}

#[test]
fn sontaran_general() {
    let mut g = pod(3);
    let band = [catalog::sontaran_general(), catalog::memnite(), catalog::memnite()].map(|d| ready(&mut g, 0, d));
    let foes = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 2, catalog::craw_wurm())];
    script(&mut g, foes.map(on));
    assert!(attack_all(&mut g, &[(band[0], 1), (band[1], 1), (band[2], 2)]));
    assert_eq!(foes.map(|f| g.is_goaded(g.battlefield_find(f).unwrap())), [true, true], "{}", asked(&g));
    assert!(!block(&mut g, &[(foes[0], band[1])]));
}

#[test]
fn surge_mare() {
    let mut g = pod(2);
    let (id, elf) = (ready(&mut g, 0, catalog::surge_mare()), ready(&mut g, 1, catalog::llanowar_elves()));
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (2, 3));
    script(&mut g, [yes()]);
    assert!(attack(&mut g, id, 1));
    assert!(!block(&mut g, &[(elf, id)]));
    combat(&mut g);
    assert_eq!((life(&g, 1), graves(&g, 0), cards(&g, 0)), (18, 1, 0));
}

#[test]
fn twinferno() {
    let mut g = pod(2);
    let spell = hand(&mut g, 0, catalog::twinferno());
    assert!(cast_x(&mut g, spell, &[], None, Some(0)));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 14);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 11);
}

#[test]
fn tezzerets_touch() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let aura = cast(&mut g, catalog::tezzerets_touch(), &[perm(ring)]);
    assert_eq!(pt(&g, ring), (5, 5));
    destroy(&mut g, ring);
    assert!(in_hand(&g, 0, ring) && in_graveyard(&g, 0, aura));
}

#[test]
fn vraskas_scorn() {
    let mut g = pod(2);
    let vraska = bury(&mut g, 0, catalog::vraska_scheming_gorgon());
    script(&mut g, [DecisionAnswer::Search(Some(vraska))]);
    cast(&mut g, catalog::vraskas_scorn(), &[Target::Player(1)]);
    assert!(life(&g, 1) == 16 && in_hand(&g, 0, vraska), "{}", asked(&g));
}

/// The Trigons: three charges, one more for two colored mana, one spent for the effect.
#[test]
fn trigons() {
    for (def, at_bear) in [(catalog::trigon_of_corruption(), true), (catalog::trigon_of_thought(), false)] {
        let mut g = pod(2);
        let name = def.name;
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let id = enters(&mut g, 0, def);
        assert_eq!(count(&g, id, CounterType::Charge), 3, "{name}");
        assert!(activate(&mut g, id, 0, &[]));
        assert_eq!(count(&g, id, CounterType::Charge), 4, "{name}");
        g.battlefield_find_mut(id).unwrap().tapped = false;
        let target = [perm(bear)];
        assert!(activate(&mut g, id, 1, if at_bear { &target } else { &[] }), "{name}");
        assert_eq!(count(&g, id, CounterType::Charge), 3, "{name}");
        assert_eq!((pt(&g, bear), cards(&g, 0)), if at_bear { ((1, 1), 0) } else { ((2, 2), 1) }, "{name}");
    }
}

#[test]
fn smitten_swordmaster() {
    let mut g = pod(3);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::youthful_knight());
    }
    let card_id = hand(&mut g, 0, catalog::smitten_swordmaster());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAdventure { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [23, 17, 17]);
    assert!(exiled(&g, card_id));
}

#[test]
fn tempestra_dame_of_games() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tempestra_dame_of_games());
    let isamaru = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, id, 0, &[perm(isamaru)]));
    assert!(!on_board(&g, ring) && on_board(&g, isamaru));
    let twin = tokens(&g, 0)[0];
    assert!(has(&g, twin, Keyword::Haste) && pt(&g, twin) == (2, 2));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!on_board(&g, twin));
}

#[test]
fn tzaangor_shaman() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tzaangor_shaman());
    fight_out(&mut g, &[(id, 1)], &[]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 11);
}

#[test]
fn sentinel_of_the_pearl_trident() {
    let mut g = pod(2);
    let (ring, bear) = (ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::sentinel_of_the_pearl_trident());
    assert!(exiled(&g, ring) && on_board(&g, bear), "{}", asked(&g));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(on_board(&g, ring));
}

#[test]
fn verdant_dread() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::verdant_dread());
    let faces = |g: &GameState| g.battlefield.iter().filter(|c| c.face_down).count();
    assert_eq!((faces(&g), graves(&g, 0)), (1, 1));
    assert!(activate(&mut g, id, 0, &[]));
    // Both hear the second one: its own entry, and "another permanent you control".
    assert_eq!((named(&g, "Verdant Dread"), faces(&g)), (2, 3));
}

#[test]
fn squeaking_pie_grubfellows() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::squeaking_pie_grubfellows());
    for seat in 1..3 {
        hand(&mut g, seat, catalog::forest());
    }
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!((cards(&g, 1), cards(&g, 2)), (1, 1));
    on_top(&mut g, 0, catalog::raging_goblin());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!((cards(&g, 1), cards(&g, 2)), (0, 0), "{}", asked(&g));
}

/// Vulcan and Advisor, Elf and Druid: four.
#[test]
fn saavik_stoic_student() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    ready(&mut g, 0, catalog::llanowar_elves());
    g.active_player_idx = 1;
    assert!(attack(&mut g, wurm, 0));
    enters(&mut g, 0, catalog::saavik_stoic_student());
    assert!(!on_board(&g, wurm));
}

#[test]
fn village_pillagers() {
    let mut g = pod(2);
    let (rat, bear) = (ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::grizzly_bears()));
    enters(&mut g, 0, catalog::village_pillagers());
    assert!(!on_board(&g, rat));
    assert_eq!((count(&g, bear, CounterType::MinusOneMinusOne), tokens(&g, 0).len()), (1, 1));
    destroy(&mut g, bear);
    assert_eq!(tokens(&g, 0).len(), 2);
    assert!(tapped(&g, tokens(&g, 0)[0]));
}

/// CR 710: a flip card, flipped by whatever gives it flying.
#[test]
fn student_of_elements() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::student_of_elements());
    settle(&mut g);
    assert_eq!(name(&g, id), "Student of Elements");
    let spell = hand(&mut g, 0, catalog::trickery_charm());
    assert!(cast_x(&mut g, spell, &[perm(id)], None, Some(0)));
    settle(&mut g);
    assert_eq!((name(&g, id), pt(&g, id)), ("Tobita, Master of Winds", (3, 3)));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(flying(&g, bear) && name(&g, id) == "Tobita, Master of Winds");
}

#[test]
fn snow_fortress() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::snow_fortress());
    assert!(activate(&mut g, id, 0, &[]) && activate(&mut g, id, 1, &[]));
    assert_eq!(pt(&g, id), (1, 5));
    let (bear, bird) = (ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::air_elemental()));
    assert!(!activate(&mut g, id, 2, &[perm(bear)]));
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &[(bear, 0), (bird, 0)]));
    assert!(!activate(&mut g, id, 2, &[perm(bird)]) && activate(&mut g, id, 2, &[perm(bear)]));
    settle(&mut g);
    assert!(!on_board(&g, bear));
}

#[test]
fn tribute_to_urborg() {
    let mut g = pod(2);
    bury(&mut g, 0, catalog::opt());
    let (wurm, card_id) = (ready(&mut g, 1, catalog::craw_wurm()), hand(&mut g, 0, catalog::tribute_to_urborg()));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id, target: Some(perm(wurm)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, wurm), (3, 1));
}

#[test]
fn silent_extraction() {
    let mut g = pod(2);
    seven_buried(&mut g, 0);
    let bear = lib(&mut g, 0, catalog::grizzly_bears());
    lib(&mut g, 0, catalog::craw_wurm());
    g.active_player_idx = 1;
    let ring = announce(&mut g, 1, catalog::mana_vault(), &[]);
    g.players[1].mana_pool = Default::default();
    let mut h = g.clone();
    cast(&mut g, catalog::silent_extraction(), &[perm(ring)]);
    assert!(in_graveyard(&g, 1, ring) && cards(&g, 0) == 0, "no creature costs {{1}}");
    h.stack.clear();
    let two = announce(&mut h, 1, catalog::grizzly_bears(), &[]);
    h.players[1].mana_pool = Default::default();
    cast(&mut h, catalog::silent_extraction(), &[perm(two)]);
    assert!(in_graveyard(&h, 1, two) && in_hand(&h, 0, bear));
}

#[test]
fn sanguine_brushstroke() {
    let mut g = pod(3);
    enters(&mut g, 0, catalog::sanguine_brushstroke());
    assert_eq!(named(&g, "Blood Artist"), 1);
    let blood = tokens(&g, 0)[0];
    hand(&mut g, 0, catalog::forest());
    assert!(activate(&mut g, blood, 0, &[]));
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [21, 19, 19]);
}

#[test]
fn shellshock() {
    let mut g = pod(3);
    let foes = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 2, catalog::craw_wurm())];
    let spell = hand(&mut g, 0, catalog::shellshock());
    assert!(cast_x(&mut g, spell, &foes.map(perm), Some(3), None));
    settle(&mut g);
    assert_eq!((foes.map(|f| on_board(&g, f)), tokens(&g, 0).len()), ([false, true], 2));
}

#[test]
fn spiteful_banditry() {
    let mut g = pod(2);
    let foes = [ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::grizzly_bears())];
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    let id = hand(&mut g, 0, catalog::spiteful_banditry());
    assert!(cast_x(&mut g, id, &[], Some(2), None));
    settle(&mut g);
    assert!(foes.iter().all(|&f| !on_board(&g, f)));
    assert_eq!((tokens(&g, 0).len(), g.battlefield_find(mine).unwrap().damage), (1, 2));
}

#[test]
fn wiccan_rising_magician() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::wiccan_rising_magician()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::opt(), &[]);
    assert!(exiled(&g, bear) && on_board(&g, id));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(controller(&g, bear), 1);
}

#[test]
fn shang_chi_martial_mentor() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::shang_chi_martial_mentor());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (10, 10));
    assert!(!activate(&mut g, id, 0, &[]), "a power-up is used once");
}

#[test]
fn urzas_construction_drone() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::urzas_construction_drone());
    assert_eq!(g.players[0].library.iter().filter(|c| c.definition.name.starts_with("Urza's")).count(), 3);
    destroy(&mut g, id);
    assert!(g.players[0].hand[0].definition.name.starts_with("Urza's"));
}

#[test]
fn stormshriek_feral() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::stormshriek_feral());
    assert!(activate(&mut g, id, 0, &[]) && pt(&g, id) == (4, 3));
    hand(&mut g, 0, catalog::forest());
    let card_id = hand(&mut g, 0, catalog::stormshriek_feral());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastOmen { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0), graves(&g, 0), g.players[0].library.len()), (2, 1, 9));
}

#[test]
fn ulamogs_reclaimer() {
    let mut g = pod(2);
    let lost = g.add_card_to_exile(1, catalog::forest());
    let opt = bury(&mut g, 0, catalog::opt());
    script(&mut g, [yes(), picks(&[lost]), on(opt)]);
    enters(&mut g, 0, catalog::ulamogs_reclaimer());
    assert!(in_graveyard(&g, 1, lost) && in_hand(&g, 0, opt), "{}", asked(&g));
}

#[test]
fn sanctifier_of_souls() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::sanctifier_of_souls());
    assert!(!activate(&mut g, id, 0, &[]));
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, id, 0, &[]));
    assert!(exiled(&g, bear) && flying(&g, tokens(&g, 0)[0]) && pt(&g, id) == (3, 4));
}

#[test]
fn war_of_the_last_alliance() {
    let mut g = pod(2);
    let ids = [lib(&mut g, 0, catalog::isamaru_hound_of_konda()), lib(&mut g, 0, catalog::the_tenth_doctor())];
    script(&mut g, [DecisionAnswer::Search(Some(ids[0]))]);
    let saga = cast(&mut g, catalog::war_of_the_last_alliance(), &[]);
    script(&mut g, [DecisionAnswer::Search(Some(ids[1]))]);
    chapter(&mut g, saga, 2);
    assert!(ids.iter().all(|&id| in_hand(&g, 0, id)));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    chapter(&mut g, saga, 3);
    assert!(has(&g, bear, Keyword::DoubleStrike) && g.players[0].ring_temptations == 1);
}

#[test]
fn silumgar_assassin() {
    let mut g = pod(2);
    let (giant, wurm) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::craw_wurm()));
    let card_id = hand(&mut g, 0, catalog::silumgar_assassin());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id }).unwrap();
    drain_stack(&mut g);
    flood(&mut g, 0);
    g.perform_action(GameAction::TurnFaceUp { card_id }).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, giant) && pt(&g, card_id) == (3, 2));
    g.clear_sickness(card_id);
    let rat = ready(&mut g, 1, catalog::memnite());
    assert!(attack(&mut g, card_id, 1));
    assert!(!block(&mut g, &[(wurm, card_id)]) && block(&mut g, &[(rat, card_id)]));
}

#[test]
fn walker_of_secret_ways() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::walker_of_secret_ways()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(!activate(&mut g, id, 0, &[perm(bear)]));
    let mut h = g.clone();
    h.active_player_idx = 1;
    assert!(!activate(&mut h, id, 0, &[perm(id)]));
    assert!(activate(&mut g, id, 0, &[perm(id)]) && in_hand(&g, 0, id));
}

#[test]
fn stir_the_pride() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let card_id = hand(&mut g, 0, catalog::stir_the_pride());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellEntwine { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (24, 16));
}

#[test]
fn unctuss_retrofitter() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    script(&mut g, [on(ring)]);
    let id = enters(&mut g, 0, catalog::unctuss_retrofitter());
    assert_eq!(pt(&g, ring), (4, 4));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, ring), (4, 4));
    destroy(&mut g, id);
    assert!(!g.computed_permanent(ring).unwrap().card_types().contains(&CardType::Creature));
}

/// Sarevok's three faces of the same boast: +X/+0 for the creature cards in your graveyard.
#[test]
fn sarevoks() {
    for (def, strikes) in [(catalog::sarevok_deadly_usurper(), false), (catalog::sarevok_divine_usurper(), true)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        for _ in 0..3 {
            bury(&mut g, 0, catalog::memnite());
        }
        let _ = strikes;
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert_eq!((pt(&g, id), has(&g, id, Keyword::FirstStrike)), ((7, 4), strikes));
    }
}

#[test]
fn sphere_grid() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sphere_grid());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!has(&g, bear, Keyword::Trample));
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert!(pt(&g, bear) == (3, 3) && has(&g, bear, Keyword::Trample) && has(&g, bear, Keyword::Reach));
}

#[test]
fn terohs_vanguard() {
    let mut g = pod(2);
    let first = enters(&mut g, 0, catalog::terohs_vanguard());
    assert!(!has(&g, first, Keyword::Protection(Color::Black)));
    seven_buried(&mut g, 0);
    let second = enters(&mut g, 0, catalog::terohs_vanguard());
    assert!([first, second].iter().all(|&id| has(&g, id, Keyword::Protection(Color::Black))));
}

#[test]
fn shaman_of_the_great_hunt() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::shaman_of_the_great_hunt()), ready(&mut g, 0, catalog::grizzly_bears()));
    fight_out(&mut g, &[(id, 1), (bear, 1)], &[]);
    assert_eq!((pt(&g, id), pt(&g, bear)), ((5, 3), (3, 3)));
    ready(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(cards(&g, 0), 2);
}

#[test]
fn tato_farmer() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tato_farmer());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::forest());
    assert_eq!(g.players[0].rad_counters, 2);
    let old = bury(&mut g, 1, catalog::forest());
    assert!(!activate(&mut g, id, 0, &[perm(old)]));
    let mill = crabomination::effect::Effect::Mill {
        who: crabomination::effect::Selector::You,
        amount: crabomination::effect::Value::Const(1),
    };
    resolve(&mut g, &mill, CardId(0), 1);
    let fresh = g.players[1].graveyard.iter().find(|c| c.id != old).unwrap().id;
    assert!(activate(&mut g, id, 0, &[perm(fresh)]));
    assert!(tapped(&g, fresh) && controller(&g, fresh) == 0);
}

#[test]
fn specimen_freighter() {
    let mut g = pod(2);
    let foes = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::craw_wurm())];
    script(&mut g, foes.map(on));
    let ship = enters(&mut g, 0, catalog::specimen_freighter());
    assert!(foes.iter().all(|&f| in_hand(&g, 1, f)), "{}", asked(&g));
    put(&mut g, ship, CounterType::Charge, 9);
    g.clear_sickness(ship);
    assert!(attack(&mut g, ship, 1));
    assert_eq!(graves(&g, 1), 4);
}

#[test]
fn seers_vision() {
    let mut g = pod(2);
    let ids = [hand(&mut g, 1, catalog::forest()), hand(&mut g, 1, catalog::craw_wurm())];
    let id = ready(&mut g, 0, catalog::seers_vision());
    script(&mut g, [picks(&[ids[1]])]);
    assert!(activate(&mut g, id, 0, &[Target::Player(1)]));
    assert!(in_graveyard(&g, 1, ids[1]) && in_hand(&g, 1, ids[0]) && !on_board(&g, id), "{}", asked(&g));
}

#[test]
fn thayan_evokers() {
    let mut g = pod(2);
    let forest = hand(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Discard(vec![forest])]);
    let id = enters(&mut g, 0, catalog::thayan_evokers());
    assert_eq!((g.players[0].hand[0].definition.name, pt(&g, id)), ("Lightning Bolt", (2, 2)));
}

#[test]
fn time_reaper() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::time_reaper());
    let lost = g.add_card_to_exile(1, catalog::craw_wurm());
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!((g.players[1].library.last().unwrap().id, life(&g, 0)), (lost, 23));
}

#[test]
fn spider_slayer_hatred_honed() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::spider_slayer_hatred_honed());
    let spider = ready(&mut g, 1, catalog::giant_spider());
    fight_out(&mut g, &[(id, 1)], &[(spider, id)]);
    assert!(!on_board(&g, spider) && in_graveyard(&g, 0, id));
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((tokens(&g, 0).iter().filter(|&&t| tapped(&g, t) && flying(&g, t)).count(), exiled(&g, id)), (2, true));
}

#[test]
fn tyranid_harridan() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tyranid_harridan());
    fight_out(&mut g, &[(id, 1)], &[]);
    let kid = tokens(&g, 0)[0];
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    fight_out(&mut g, &[(kid, 1)], &[]);
    assert_eq!(tokens(&g, 0).len(), 2);
}

#[test]
fn wicked_wolf() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [on(bear)]);
    let id = enters(&mut g, 0, catalog::wicked_wolf());
    assert!(!on_board(&g, bear));
    assert!(!activate(&mut g, id, 0, &[]));
    ready(&mut g, 0, catalog::gingerbrute());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((pt(&g, id), tapped(&g, id), has(&g, id, Keyword::Indestructible)), ((4, 4), true, true));
}

#[test]
fn wavecrash_triton() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::wavecrash_triton()), ready(&mut g, 1, catalog::grizzly_bears()));
    let spell = hand(&mut g, 0, catalog::trickery_charm());
    assert!(cast_x(&mut g, spell, &[perm(id)], None, Some(0)));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, bear));
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, bear));
}

/// The Modern Horizons landscapes: {C}, or one of three basics tapped.
#[test]
fn landscapes() {
    for (def, good, bad) in [
        (catalog::seething_landscape(), catalog::swamp(), catalog::plains()),
        (catalog::shattered_landscape(), catalog::plains(), catalog::island()),
        (catalog::tranquil_landscape(), catalog::forest(), catalog::swamp()),
    ] {
        let mut g = pod(2);
        let name = def.name;
        g.players[0].library.clear();
        let (good, bad) = (lib(&mut g, 0, good), lib(&mut g, 0, bad));
        let id = ready(&mut g, 0, def);
        script(&mut g, [DecisionAnswer::Search(Some(good))]);
        assert!(activate(&mut g, id, 1, &[]), "{name}");
        assert!(on_board(&g, good) && tapped(&g, good) && !on_board(&g, bad) && !on_board(&g, id), "{name}");
    }
}
