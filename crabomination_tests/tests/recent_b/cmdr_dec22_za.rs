//! `decks::cmdr_dec22_za` — Commander cards of EDHREC ranks 16,900-26,900.

use crabomination::card::{CardDefinition, CardId, CreatureType, Keyword, LandType, Zone};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 5);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn try_cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> Result<CardId, GameError> {
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let additional_targets = targets.iter().skip(1).cloned().collect();
    let target = targets.first().cloned();
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets, mode: None, x_value: None })?;
    drain_stack(g);
    Ok(id)
}

fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    try_cast(g, def, targets).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn activate(g: &mut GameState, id: CardId, ability_index: usize, target: Option<Target>) -> Result<(), GameError> {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })?;
    drain_stack(g);
    Ok(())
}

fn script(g: &mut GameState, answers: impl IntoIterator<Item = DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn yes() -> DecisionAnswer {
    DecisionAnswer::Bool(true)
}

fn destroy(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).unwrap();
    (c.power, c.toughness)
}

fn has(g: &GameState, id: CardId, k: Keyword) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&k)
}

fn at(id: CardId) -> Target {
    Target::Permanent(id)
}

fn attack(g: &mut GameState, attackers: &[CardId], seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = g.active_player_idx;
    let target = AttackTarget::Player(seat);
    g.declare_attackers(attackers.iter().map(|&attacker| Attack { attacker, target }).collect()).expect("attack");
}

fn upkeep(g: &mut GameState) {
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(g);
}

fn zone(g: &GameState, id: CardId) -> Option<Zone> {
    if g.battlefield_find(id).is_some() {
        Some(Zone::Battlefield)
    } else if g.exile.iter().any(|c| c.id == id) {
        Some(Zone::Exile)
    } else if g.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == id)) {
        Some(Zone::Graveyard)
    } else {
        g.players.iter().any(|p| p.hand.iter().any(|c| c.id == id)).then_some(Zone::Hand)
    }
}

#[test]
fn rogues_gallery_returns_one_creature_per_color() {
    let mut g = pod(2);
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let elves = g.add_card_to_graveyard(0, catalog::llanowar_elves());
    let wizard = g.add_card_to_graveyard(0, catalog::fugitive_wizard());
    // Slots are in color order: white and the rest stay empty.
    let hole = crabomination::game::target_hole::TARGET_HOLE;
    cast(&mut g, catalog::rogues_gallery(), &[hole.clone(), at(wizard), hole.clone(), hole, at(bear)]);
    assert_eq!([bear, elves, wizard].map(|c| zone(&g, c)), [Some(Zone::Hand), Some(Zone::Graveyard), Some(Zone::Hand)]);
}

#[test]
fn collected_conjuring_casts_two_cheap_sorceries() {
    let mut g = pod(2);
    let cheap: Vec<CardId> = (0..3).map(|_| g.add_card_to_library(0, catalog::divination())).collect();
    for &c in &cheap {
        let card = g.players[0].library.iter().position(|l| l.id == c).map(|i| g.players[0].library.remove(i)).unwrap();
        g.players[0].library.insert(0, card);
    }
    let hand = g.players[0].hand.len();
    cast(&mut g, catalog::collected_conjuring(), &[]);
    assert_eq!(cheap.iter().filter(|&&c| zone(&g, c) == Some(Zone::Graveyard)).count(), 2);
    assert_eq!(g.players[0].hand.len(), hand + 4);
    assert!(g.exile.is_empty(), "the rest are bottomed");
}

#[test]
fn howltooth_hollow_plays_its_card_when_every_hand_is_empty() {
    let mut g = pod(3);
    let hollow = ready(&mut g, 0, catalog::howltooth_hollow());
    let mut bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    let mut card = g.players[0].remove_from_hand(bear).unwrap();
    bear = card.id;
    card.exiled_with = Some(hollow);
    g.exile.push(card);
    let held = g.add_card_to_hand(2, catalog::island());
    assert!(activate(&mut g, hollow, 1, None).is_err());
    g.players[2].remove_from_hand(held);
    activate(&mut g, hollow, 1, None).expect("no cards in any hand");
    assert_eq!(zone(&g, bear), Some(Zone::Battlefield));
}

#[test]
fn helvault_returns_what_it_held_to_its_owners() {
    let mut g = pod(3);
    let vault = ready(&mut g, 0, catalog::helvault());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 2, catalog::grizzly_bears());
    activate(&mut g, vault, 0, Some(at(mine))).expect("mine");
    g.battlefield_find_mut(vault).unwrap().tapped = false;
    assert!(activate(&mut g, vault, 0, Some(at(theirs))).is_err());
    activate(&mut g, vault, 1, Some(at(theirs))).expect("theirs");
    assert_eq!([mine, theirs].map(|c| zone(&g, c)), [Some(Zone::Exile); 2]);
    destroy(&mut g, vault);
    assert_eq!([mine, theirs].map(|c| g.battlefield_find(c).map(|c| c.controller)), [Some(0), Some(2)]);
}

#[test]
fn deep_wood_and_assassins_blade_answer_an_attack() {
    for (def, dies) in [(catalog::deep_wood(), false), (catalog::assassins_blade(), true)] {
        let mut g = pod(3);
        assert!(try_cast(&mut g, def.clone(), &[]).is_err(), "nobody attacked");
        g.active_player_idx = 1;
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        attack(&mut g, &[bear], 0);
        let targets = if dies { vec![at(bear)] } else { vec![] };
        cast(&mut g, def, &targets);
        assert_eq!(g.battlefield_find(bear).is_none(), dies);
        while g.step != TurnStep::EndCombat {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.players[0].life, 20);
    }
}

#[test]
fn omen_of_fire_bounces_islands_and_charges_for_white() {
    let mut g = pod(2);
    let islands = [ready(&mut g, 0, catalog::island()), ready(&mut g, 1, catalog::island())];
    let white: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::savannah_lions())).collect();
    let plains: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::plains())).collect();
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::omen_of_fire(), &[]);
    assert_eq!(islands.map(|c| zone(&g, c)), [Some(Zone::Hand); 2]);
    let left = white.iter().chain(&plains).filter(|&&c| g.battlefield_find(c).is_some()).count();
    assert_eq!((left, g.battlefield_find(bear).is_some()), (2, true));
}

#[test]
fn heretics_punishment_reads_the_greatest_milled_value() {
    let mut g = pod(3);
    let punishment = ready(&mut g, 0, catalog::heretics_punishment());
    for def in [catalog::island(), catalog::serra_angel(), catalog::grizzly_bears()] {
        let id = g.add_card_to_hand(0, def);
        let card = g.players[0].remove_from_hand(id).unwrap();
        g.players[0].library.insert(0, card);
    }
    activate(&mut g, punishment, 0, Some(Target::Player(2))).expect("punish");
    assert_eq!((g.players[2].life, g.players[0].graveyard.len()), (15, 3));
}

#[test]
fn brimstone_mage_levels_into_its_pings() {
    let mut g = pod(2);
    let mage = ready(&mut g, 0, catalog::brimstone_mage());
    let face = Some(Target::Player(1));
    assert!(activate(&mut g, mage, 1, face.clone()).is_err());
    activate(&mut g, mage, 0, None).expect("level 1");
    activate(&mut g, mage, 1, face.clone()).expect("1 damage");
    assert_eq!((pt(&g, mage), g.players[1].life), ((2, 3), 19));
    for _ in 0..2 {
        activate(&mut g, mage, 0, None).expect("level up");
    }
    g.battlefield_find_mut(mage).unwrap().tapped = false;
    assert!(activate(&mut g, mage, 1, face.clone()).is_err());
    activate(&mut g, mage, 2, face).expect("3 damage");
    assert_eq!((pt(&g, mage), g.players[1].life), ((2, 4), 16));
}

#[test]
fn polar_kraken_eats_a_land_each_upkeep() {
    let mut g = pod(2);
    let kraken = cast(&mut g, catalog::polar_kraken(), &[]);
    assert!(g.battlefield_find(kraken).unwrap().tapped);
    ready(&mut g, 0, catalog::island());
    g.process_cumulative_upkeep();
    assert_eq!((g.battlefield.iter().filter(|c| c.definition.is_land()).count(), zone(&g, kraken)), (0, Some(Zone::Battlefield)));
    g.process_cumulative_upkeep();
    assert_eq!(zone(&g, kraken), Some(Zone::Graveyard));
}

/// The mill is an as-enters replacement, so an empty graveyard doesn't kill a
/// kicked one; an unkicked one dies.
#[test]
fn monstrous_war_leech_sizes_itself_off_the_graveyard() {
    for kicked in [false, true] {
        let mut g = pod(2);
        for _ in 0..4 {
            let id = g.add_card_to_hand(0, catalog::serra_angel());
            let card = g.players[0].remove_from_hand(id).unwrap();
            g.players[0].library.insert(0, card);
        }
        let leech = g.add_card_to_hand(0, catalog::monstrous_war_leech());
        flood(&mut g, 0);
        let (card_id, target, additional_targets, mode, x_value) = (leech, None, vec![], None, None);
        let cast = if kicked {
            GameAction::CastSpellKicked { card_id, target, additional_targets, mode, x_value }
        } else {
            GameAction::CastSpell { card_id, target, additional_targets, mode, x_value }
        };
        g.perform_action(cast).expect("leech");
        drain_stack(&mut g);
        assert_eq!(zone(&g, leech), Some(if kicked { Zone::Battlefield } else { Zone::Graveyard }));
        if kicked {
            assert_eq!(pt(&g, leech), (5, 5));
        }
    }
}

#[test]
fn gaeas_liege_counts_the_defenders_forests_and_makes_more() {
    let mut g = pod(3);
    let own: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::forest())).collect();
    ready(&mut g, 2, catalog::forest());
    let island = ready(&mut g, 2, catalog::island());
    let liege = ready(&mut g, 0, catalog::gaeas_liege());
    assert_eq!(pt(&g, liege), (own.len() as i32, 3));
    activate(&mut g, liege, 0, Some(at(island))).expect("a Forest");
    let forest = |g: &GameState| g.computed_permanent(island).unwrap().subtypes().land_types.contains(&LandType::Forest);
    assert!(forest(&g));
    g.battlefield_find_mut(liege).unwrap().tapped = false;
    attack(&mut g, &[liege], 2);
    assert_eq!(pt(&g, liege), (2, 2));
    destroy(&mut g, liege);
    assert!(!forest(&g));
}

#[test]
fn thoughtleech_sees_an_opponents_islands_only() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::thoughtleech());
    let lands = [ready(&mut g, 0, catalog::island()), ready(&mut g, 1, catalog::forest()), ready(&mut g, 2, catalog::island())];
    script(&mut g, [yes(), yes(), yes()]);
    for land in lands {
        let ctx = EffectContext::for_ability(land, 0, None);
        let ev = g.resolve_effect(&Effect::Tap { what: Selector::This }, &ctx).unwrap();
        g.dispatch_triggers_for_events(&ev);
        drain_stack(&mut g);
    }
    assert_eq!(g.players[0].life, 21);
}

#[test]
fn wild_swing_destroys_one_of_three() {
    let mut g = pod(2);
    let three: Vec<CardId> = (0..3).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    let same = [at(three[0]), at(three[0]), at(three[1])];
    assert!(try_cast(&mut g, catalog::wild_swing(), &same).is_err(), "three targets");
    let targets: Vec<Target> = three.iter().map(|&c| at(c)).collect();
    cast(&mut g, catalog::wild_swing(), &targets);
    assert_eq!(three.iter().filter(|&&c| g.battlefield_find(c).is_some()).count(), 2);
}

#[test]
fn scarscale_ritual_costs_a_counter() {
    let mut g = pod(2);
    assert!(try_cast(&mut g, catalog::scarscale_ritual(), &[]).is_err(), "no creature");
    g.players[0].hand.clear();
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::scarscale_ritual(), &[]);
    assert_eq!((pt(&g, bear), g.players[0].hand.len()), ((1, 1), 2));
}

#[test]
fn the_totems_animate_and_weatherseed_comes_back() {
    let mut g = pod(2);
    let seed = ready(&mut g, 0, catalog::weatherseed_totem());
    let foriys = ready(&mut g, 0, catalog::foriysian_totem());
    for (id, size, kind) in [(seed, (5, 3), CreatureType::Treefolk), (foriys, (4, 4), CreatureType::Giant)] {
        activate(&mut g, id, 1, None).expect("animate");
        assert_eq!(pt(&g, id), size);
        assert!(has(&g, id, Keyword::Trample) && g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&kind));
    }
    assert!(has(&g, foriys, Keyword::CanBlockAdditional(1)));
    destroy(&mut g, seed);
    assert_eq!(zone(&g, seed), Some(Zone::Hand));
    let rock = ready(&mut g, 0, catalog::weatherseed_totem());
    destroy(&mut g, rock);
    assert_eq!(zone(&g, rock), Some(Zone::Graveyard), "it wasn't a creature");
}

#[test]
fn murderers_axe_equips_for_a_card() {
    let mut g = pod(2);
    let axe = ready(&mut g, 0, catalog::murderers_axe());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, axe, 0, Some(at(bear))).is_err());
    g.add_card_to_hand(0, catalog::island());
    activate(&mut g, axe, 0, Some(at(bear))).expect("equip");
    assert_eq!((pt(&g, bear), g.players[0].hand.len()), ((4, 4), 0));
}

#[test]
fn draugr_thought_thief_may_bin_the_top_card() {
    for bin in [false, true] {
        let mut g = pod(2);
        cast(&mut g, catalog::dewdrop_spy(), &[]);
        let top = g.players[1].library[0].id;
        script(&mut g, [DecisionAnswer::Bool(bin)]);
        cast(&mut g, catalog::draugr_thought_thief(), &[]);
        assert_eq!(zone(&g, top) == Some(Zone::Graveyard), bin);
    }
}

#[test]
fn reckoner_shakedown_discards_or_grows() {
    for take in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        script(&mut g, [DecisionAnswer::Discard(if take { vec![bolt] } else { vec![] })]);
        cast(&mut g, catalog::reckoner_shakedown(), &[Target::Player(1)]);
        assert_eq!((zone(&g, bolt) == Some(Zone::Graveyard), pt(&g, bear)), (take, if take { (2, 2) } else { (4, 4) }));
    }
}

#[test]
fn demonic_hordes_wants_its_mana() {
    for paid in [false, true] {
        let mut g = pod(3);
        let hordes = ready(&mut g, 0, catalog::demonic_hordes());
        let lands: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::swamp())).collect();
        script(&mut g, [DecisionAnswer::Bool(paid)]);
        upkeep(&mut g);
        let kept = lands.iter().filter(|&&c| g.battlefield_find(c).is_some()).count();
        assert_eq!((g.battlefield_find(hordes).unwrap().tapped, kept), (!paid, if paid { 3 } else { 2 }));
    }
}

#[test]
fn historians_wisdom_draws_for_the_strongest() {
    for (bigger, drawn) in [(false, 1), (true, 0)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        // The host's own +2/+1 counts: 4 power against 5.
        ready(&mut g, 1, if bigger { catalog::demonic_hordes() } else { catalog::hill_giant() });
        cast(&mut g, catalog::historians_wisdom(), &[at(bear)]);
        assert_eq!((pt(&g, bear), g.players[0].hand.len()), ((4, 3), drawn));
    }
}

#[test]
fn warden_of_the_first_tree_grows_in_order() {
    let mut g = pod(2);
    let warden = ready(&mut g, 0, catalog::warden_of_the_first_tree());
    activate(&mut g, warden, 1, None).expect("no Warrior yet");
    assert!(!has(&g, warden, Keyword::Lifelink));
    activate(&mut g, warden, 0, None).expect("Warrior");
    assert_eq!(pt(&g, warden), (3, 3));
    activate(&mut g, warden, 2, None).expect("no Spirit yet");
    assert_eq!(pt(&g, warden), (3, 3));
    activate(&mut g, warden, 1, None).expect("Spirit");
    assert!(has(&g, warden, Keyword::Lifelink) && has(&g, warden, Keyword::Trample));
    activate(&mut g, warden, 2, None).expect("counters");
    assert_eq!(pt(&g, warden), (8, 8));
}

#[test]
fn disturbed_geists_haunt_a_creature() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let mut haunt = |def: CardDefinition| {
        let id = g.add_card_to_graveyard(0, def);
        flood(&mut g, 0);
        let back = GameAction::CastDisturb { card_id: id, target: Some(at(bear)), additional_targets: vec![] };
        g.perform_action(back).expect("disturb");
        drain_stack(&mut g);
        id
    };
    let (shortcut, binding) = (haunt(catalog::gutter_skulker()), haunt(catalog::binding_geist()));
    assert_eq!(pt(&g, bear), (0, 2));
    assert!(!has(&g, bear, Keyword::Unblockable));
    attack(&mut g, &[bear], 1);
    assert!(has(&g, bear, Keyword::Unblockable), "attacking alone");
    destroy(&mut g, bear);
    g.check_state_based_actions();
    assert_eq!([shortcut, binding].map(|c| zone(&g, c)), [Some(Zone::Exile); 2]);
}

#[test]
fn verdant_crescendo_fetches_a_land_and_nissa() {
    let mut g = pod(2);
    let mut nissa = catalog::island();
    nissa.name = "Nissa, Nature's Artisan";
    let nissa = g.add_card_to_graveyard(0, nissa);
    cast(&mut g, catalog::verdant_crescendo(), &[]);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.tapped).count(), 1);
    assert_eq!(zone(&g, nissa), Some(Zone::Hand));
}

#[test]
fn swift_warkite_lends_a_creature_for_a_turn() {
    let mut g = pod(2);
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let angel = g.add_card_to_hand(0, catalog::serra_angel());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::swift_warkite(), &[]);
    assert_eq!([bear, angel].map(|c| zone(&g, c)), [Some(Zone::Battlefield), Some(Zone::Hand)]);
    assert!(has(&g, bear, Keyword::Haste));
    while g.step != TurnStep::End {
        let _ = g.advance_step(Vec::new());
    }
    drain_stack(&mut g);
    assert_eq!(zone(&g, bear), Some(Zone::Hand));
}

#[test]
fn soul_seizer_takes_the_damaged_players_creature() {
    let mut g = pod(3);
    let seizer = ready(&mut g, 0, catalog::soul_seizer());
    let prey = ready(&mut g, 2, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    attack(&mut g, &[seizer], 2);
    while g.step != TurnStep::EndCombat {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(seizer).unwrap().attached_to, Some(prey));
    assert_eq!(g.computed_permanent(prey).unwrap().controller, 0);
}

#[test]
fn skin_invasion_sheds_when_its_host_dies() {
    let mut g = pod(2);
    let host = ready(&mut g, 1, catalog::grizzly_bears());
    let skin = cast(&mut g, catalog::skin_invasion(), &[at(host)]);
    assert!(has(&g, host, Keyword::MustAttack));
    destroy(&mut g, host);
    let shed = g.battlefield_find(skin).expect("back transformed");
    assert_eq!((shed.controller, pt(&g, skin)), (0, (3, 4)));
}

/// Every copy goes, wherever it is; what it leaves its owner is per card exiled
/// from hand, and the name can't be of a kind the card rules out.
#[test]
fn the_extractors_name_a_card_and_pay_for_the_hand() {
    for (def, drawn, zombies) in [(catalog::necromentia(), 0, 2), (catalog::lost_legacy(), 2, 0)] {
        let mut g = pod(3);
        let mut bears: Vec<CardId> = (0..2).map(|_| g.add_card_to_hand(2, catalog::grizzly_bears())).collect();
        bears.push(g.add_card_to_library(2, catalog::grizzly_bears()));
        bears.push(g.add_card_to_graveyard(2, catalog::grizzly_bears()));
        script(&mut g, [DecisionAnswer::NamedCard("Grizzly Bears".into())]);
        cast(&mut g, def, &[Target::Player(2)]);
        assert!(bears.iter().all(|&c| zone(&g, c) == Some(Zone::Exile)));
        let tokens = g.battlefield.iter().filter(|c| c.is_token && c.controller == 2).count();
        assert_eq!((g.players[2].hand.len(), tokens), (drawn, zombies));
    }
    let mut g = pod(2);
    let brain = ready(&mut g, 0, catalog::the_stone_brain());
    let five: Vec<CardId> = (0..5).map(|_| g.add_card_to_graveyard(1, catalog::grizzly_bears())).collect();
    script(&mut g, [DecisionAnswer::NamedCard("Grizzly Bears".into())]);
    activate(&mut g, brain, 0, Some(Target::Player(1))).expect("name one");
    assert_eq!(five.iter().filter(|&&c| zone(&g, c) == Some(Zone::Exile)).count(), 4);
    assert_eq!(zone(&g, brain), Some(Zone::Exile));
}

#[test]
fn illicit_auction_goes_to_the_highest_bidder() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    // Seat 0 opens at 0 unasked; seat 1 bids 2, seat 2 bids 3, the rest pass.
    script(&mut g, [2, 3, 0, 0].map(DecisionAnswer::Amount));
    cast(&mut g, catalog::illicit_auction(), &[at(bear)]);
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 2);
    assert_eq!([0, 1, 2].map(|s| g.players[s].life), [20, 20, 17]);
}
