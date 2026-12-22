//! Commander: the 2026-10-20 (`01DDeUtc`) one-gap pair closers
//! (`decks::cmdr_01dd_k`).

use crabomination::card::{CardId, CardType, CounterType, CreatureType, Subtypes, TokenDefinition};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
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
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 3);
    }
    g.players[seat].mana_pool.add_colorless(8);
}

fn cast_with(g: &mut GameState, id: CardId, target: Option<Target>, more: Vec<Target>, x: Option<u32>, mode: Option<usize>) {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: more, mode, x_value: x })
        .expect("cast");
    drain_stack(g);
}

fn cast(g: &mut GameState, id: CardId, target: Option<Target>) {
    cast_with(g, id, target, vec![], None, None);
}

fn activate(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) -> Result<(), GameError> {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })?;
    drain_stack(g);
    Ok(())
}

fn body(name: &str, power: i32, kind: CreatureType) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power,
        toughness: power,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![kind], ..Default::default() },
        ..Default::default()
    }
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).expect("on the battlefield");
    (c.power, c.toughness)
}

fn to_end_step(g: &mut GameState) {
    while g.step != TurnStep::End {
        let _ = g.advance_step(Vec::new());
    }
    drain_stack(g);
}

/// Lightning Serpent enters with X +1/+0 counters and is sacrificed at the
/// beginning of the end step.
#[test]
fn lightning_serpent_hits_for_two_plus_x_then_goes() {
    let mut g = pod(3);
    let serpent = g.add_card_to_hand(0, catalog::lightning_serpent());
    cast_with(&mut g, serpent, None, vec![], Some(4), None);
    assert_eq!(pt(&g, serpent), (6, 1), "2/1 plus four +1/+0 counters");
    to_end_step(&mut g);
    assert!(g.battlefield_find(serpent).is_none(), "sacrificed at the end step");
}

/// Enthralling Victor takes only a creature with power 2 or less, untapped
/// and hasty, until end of turn.
#[test]
fn enthralling_victor_borrows_a_small_creature() {
    let mut g = pod(3);
    let small = g.add_token_to_battlefield(1, &body("Bear", 2, CreatureType::Bear));
    let big = g.add_token_to_battlefield(2, &body("Beast", 3, CreatureType::Beast));
    g.battlefield_find_mut(small).unwrap().tapped = true;
    let victor = g.add_card_to_hand(0, catalog::enthralling_victor());
    cast(&mut g, victor, None);
    let bear = g.battlefield_find(small).unwrap();
    assert_eq!(bear.controller, 0, "power 2: taken");
    assert!(!bear.tapped, "and untapped");
    assert_eq!(g.battlefield_find(big).unwrap().controller, 2, "power 3 is no target");
}

/// Hall: {4}, {T}: investigate.
#[test]
fn hall_investigates() {
    let mut g = pod(2);
    let hall = g.add_card_to_battlefield(0, catalog::hall());
    activate(&mut g, hall, 2, None).expect("investigate");
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Clue").count(), 1);
}

/// Sculpted Perfection incubates 2 and pumps Phyrexians only.
#[test]
fn sculpted_perfection_incubates_and_pumps_phyrexians() {
    let mut g = pod(2);
    let phyrexian = g.add_token_to_battlefield(0, &body("Phyrexian", 2, CreatureType::Phyrexian));
    let bear = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    let perfection = g.add_card_to_hand(0, catalog::sculpted_perfection());
    cast(&mut g, perfection, None);
    assert_eq!(pt(&g, phyrexian), (3, 3));
    assert_eq!(pt(&g, bear), (2, 2));
    let incubator = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name == "Incubator").expect("incubated");
    assert_eq!(incubator.counter_count(CounterType::PlusOnePlusOne), 2);
}

/// Grim Captain's Call returns one card of each of the four types, chosen on
/// resolution, and leaves the rest.
#[test]
fn grim_captains_call_returns_one_of_each_type() {
    let mut g = pod(2);
    let mut ids = Vec::new();
    for def in [
        catalog::dinosaur_hunter(),          // Pirate
        catalog::cleaving_reaper(),          // neither — stays
        catalog::wrens_run_vanquisher(),     // Elf — stays
    ] {
        ids.push(g.add_card_to_graveyard(0, def));
    }
    let call = g.add_card_to_hand(0, catalog::grim_captains_call());
    cast(&mut g, call, None);
    let in_hand = |id: CardId| g.players[0].hand.iter().any(|c| c.id == id);
    assert!(in_hand(ids[0]), "the Pirate came back");
    assert!(!in_hand(ids[1]) && !in_hand(ids[2]));
}

/// Hunter of Eyeblights marks an opposing creature and then destroys it.
#[test]
fn hunter_of_eyeblights_marks_then_kills() {
    let mut g = pod(3);
    let theirs = g.add_token_to_battlefield(1, &body("Bear", 2, CreatureType::Bear));
    let hunter = g.add_card_to_hand(0, catalog::hunter_of_eyeblights());
    cast(&mut g, hunter, Some(Target::Permanent(theirs)));
    assert_eq!(g.battlefield_find(theirs).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    g.battlefield_find_mut(hunter).unwrap().summoning_sick = false;
    activate(&mut g, hunter, 0, Some(Target::Permanent(theirs))).expect("destroy");
    assert!(g.battlefield_find(theirs).is_none());
}

/// CR 702.112 — Honored Hierarch taps for mana only once renowned.
#[test]
fn cr_702_112_honored_hierarch_needs_renown_to_tap_for_mana() {
    let mut g = pod(2);
    let hierarch = g.add_card_to_battlefield(0, catalog::honored_hierarch());
    g.battlefield_find_mut(hierarch).unwrap().summoning_sick = false;
    assert!(activate(&mut g, hierarch, 0, None).is_err(), "not renowned yet");
    g.battlefield_find_mut(hierarch).unwrap().renowned = true;
    activate(&mut g, hierarch, 0, None).expect("renowned: taps for mana");
    assert!(g.computed_permanent(hierarch).unwrap().keywords().contains(&crabomination::card::Keyword::Vigilance));
}

/// Cleaving Reaper returns from the graveyard only on a turn an Angel or
/// Berserker entered under your control.
#[test]
fn cleaving_reaper_recurs_after_an_angel_entered() {
    let mut g = pod(2);
    let reaper = g.add_card_to_graveyard(0, catalog::cleaving_reaper());
    assert!(activate(&mut g, reaper, 0, None).is_err(), "no Angel or Berserker entered");
    let angel = g.add_card_to_hand(0, catalog::serra_angel());
    cast(&mut g, angel, None);
    let life = g.players[0].life;
    activate(&mut g, reaper, 0, None).expect("an Angel entered");
    assert!(g.players[0].hand.iter().any(|c| c.id == reaper));
    assert_eq!(g.players[0].life, life - 3);
}

/// Apocalypse Demon is as big as your graveyard and taps at upkeep unless you
/// sacrifice another creature.
#[test]
fn apocalypse_demon_counts_the_graveyard_and_taps_without_a_sacrifice() {
    let mut g = pod(2);
    for _ in 0..4 {
        g.add_card_to_graveyard(0, catalog::island());
    }
    let demon = g.add_card_to_battlefield(0, catalog::apocalypse_demon());
    assert_eq!(pt(&g, demon), (4, 4));
    g.step = TurnStep::Untap;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    while g.step != TurnStep::Draw {
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert!(g.battlefield_find(demon).unwrap().tapped, "no sacrifice: tapped");
}

/// Return from Extinction's second mode needs two cards that share a type.
#[test]
fn return_from_extinction_returns_two_that_share_a_type() {
    let mut g = pod(2);
    let a = g.add_card_to_graveyard(0, catalog::dinosaur_hunter()); // Human Pirate
    let b = g.add_card_to_graveyard(0, catalog::enthralling_victor()); // Human Warrior
    let c = g.add_card_to_graveyard(0, catalog::nectar_faerie()); // Faerie Wizard
    let spell = g.add_card_to_hand(0, catalog::return_from_extinction());
    flood(&mut g, 0);
    let bad = g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(a)),
        additional_targets: vec![Target::Permanent(c)],
        mode: Some(1),
        x_value: None,
    });
    assert!(bad.is_err(), "a Human and a Faerie share no type");
    cast_with(&mut g, spell, Some(Target::Permanent(a)), vec![Target::Permanent(b)], None, Some(1));
    let in_hand = |id: CardId| g.players[0].hand.iter().any(|c| c.id == id);
    assert!(in_hand(a) && in_hand(b));
}

/// Dinosaur Hunter destroys a Dinosaur it damages, and nothing else.
#[test]
fn dinosaur_hunter_kills_the_dinosaur_it_fights() {
    let mut g = pod(2);
    let hunter = g.add_card_to_battlefield(0, catalog::dinosaur_hunter());
    let dino = g.add_token_to_battlefield(1, &body("Dinosaur", 8, CreatureType::Dinosaur));
    let bear = g.add_token_to_battlefield(1, &body("Bear", 8, CreatureType::Bear));
    let fight = |g: &mut GameState, other: CardId| {
        let bite = g.add_card_to_hand(0, catalog::prey_upon());
        cast_with(g, bite, Some(Target::Permanent(hunter)), vec![Target::Permanent(other)], None, None);
    };
    fight(&mut g, bear);
    assert!(g.battlefield_find(bear).is_some(), "not a Dinosaur");
    let hunter2 = g.add_card_to_battlefield(0, catalog::dinosaur_hunter());
    let bite = g.add_card_to_hand(0, catalog::prey_upon());
    cast_with(&mut g, bite, Some(Target::Permanent(hunter2)), vec![Target::Permanent(dino)], None, None);
    assert!(g.battlefield_find(dino).is_none(), "the Dinosaur is destroyed");
}

/// Pack Attack: +X/+0 where X is the number of players being attacked.
#[test]
fn pack_attack_counts_the_attacked_players() {
    let mut g = pod(4);
    let a = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    let b = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    for id in [a, b] {
        g.battlefield_find_mut(id).unwrap().summoning_sick = false;
    }
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(2) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    let attack = g.add_card_to_hand(0, catalog::pack_attack());
    cast(&mut g, attack, None);
    assert_eq!(pt(&g, a), (4, 2), "two players attacked");
}

/// CR 509.1a + Melee ruling — attacking a planeswalker isn't attacking its
/// controller: Pack Attack counts players only. Bug fix: the walker's
/// controller was counted as a player being attacked.
#[test]
fn cr_509_1a_pack_attack_skips_a_planeswalker_attack() {
    let mut g = pod(3);
    let a = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    let b = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    for id in [a, b] {
        g.battlefield_find_mut(id).unwrap().summoning_sick = false;
    }
    let jace = g.add_card_to_battlefield(2, catalog::jace_beleren());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Planeswalker(jace) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    let attack = g.add_card_to_hand(0, catalog::pack_attack());
    cast(&mut g, attack, None);
    assert_eq!(pt(&g, a), (3, 2), "one player attacked; the walker doesn't count");
}

/// Melee / Custodi Soulcaller rulings (2016-08-23) — "players you attacked
/// this combat" are the declared ones: an attacker removed from combat still
/// counts. Bug fix: X read the live attacking list, so the trigger fizzled.
#[test]
fn custodi_soulcaller_counts_declared_attacks() {
    let mut g = pod(3);
    let soul = g.add_card_to_battlefield(0, catalog::custodi_soulcaller());
    let b = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    for id in [soul, b] {
        g.battlefield_find_mut(id).unwrap().summoning_sick = false;
    }
    let dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: soul, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(2) },
    ]))
    .expect("attack");
    g.attacking.retain(|atk| atk.attacker != b);
    drain_stack(&mut g);
    assert!(g.battlefield_find(dead).is_some(), "X = 2: two players were attacked");
    assert_eq!(pt(&g, soul), (3, 4), "melee counts both too");
}

/// Savage Alliance's third mode pings each creature ONE target opponent
/// controls (CR 115.1: a target player, not each opponent).
#[test]
fn savage_alliance_pings_one_opponents_creatures() {
    let mut g = pod(3);
    let theirs = g.add_token_to_battlefield(1, &body("Squirrel", 1, CreatureType::Squirrel));
    let other = g.add_token_to_battlefield(2, &body("Squirrel", 1, CreatureType::Squirrel));
    let spell = g.add_card_to_hand(0, catalog::savage_alliance());
    cast_with(&mut g, spell, Some(Target::Player(2)), vec![], None, Some(2));
    assert!(g.battlefield_find(other).is_none(), "seat 2's creature took 1");
    assert!(g.battlefield_find(theirs).is_some(), "seat 1 was not targeted");
}

/// CR 700.2 / 702.120a — escalated Blessed Alliance untaps up to two target
/// creatures, and its opponent mode keeps its own slot after them.
#[test]
fn blessed_alliance_untaps_two_and_edicts_an_attacker() {
    let mut g = pod(3);
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [a, b] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    let raider = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    g.attacking.push(Attack { attacker: raider, target: AttackTarget::Player(0) });
    let spell = g.add_card_to_hand(0, catalog::blessed_alliance());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellSpree {
        card_id: spell,
        spree_modes: vec![1, 2],
        target: Some(Target::Permanent(a)),
        additional_targets: vec![Target::Permanent(b), Target::Player(2)],
        x_value: None,
    })
    .expect("escalated once");
    drain_stack(&mut g);
    for id in [a, b] {
        assert!(!g.battlefield_find(id).unwrap().tapped, "both untapped");
    }
    assert!(g.battlefield_find(raider).is_none(), "seat 2 sacrificed its attacker");
}

/// CR 711.2 — Caravan Escort at level 5 is a 5/5 first striker.
#[test]
fn cr_711_2_caravan_escort_levels_into_a_first_striker() {
    let mut g = pod(2);
    let escort = g.add_card_to_battlefield(0, catalog::caravan_escort());
    for _ in 0..5 {
        activate(&mut g, escort, 0, None).expect("level up");
    }
    assert_eq!(pt(&g, escort), (5, 5));
    assert!(g.computed_permanent(escort).unwrap().keywords().contains(&crabomination::card::Keyword::FirstStrike));
}

/// Elegant Entourage pumps another creature when an ally enters.
#[test]
fn elegant_entourage_pumps_on_alliance() {
    let mut g = pod(2);
    let entourage = g.add_card_to_battlefield(0, catalog::elegant_entourage());
    let bear = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    let wolves = g.add_card_to_hand(0, catalog::timber_wolves());
    cast(&mut g, wolves, None);
    assert_eq!(pt(&g, entourage), (4, 4), "not itself");
    assert_eq!(pt(&g, bear).0 + pt(&g, wolves).0, 2 + 1 + 1, "another creature got +1/+1");
}

/// Jodah's Codex costs {1} less per basic land type you control.
#[test]
fn jodahs_codex_is_cheaper_with_domain() {
    let mut g = pod(2);
    let codex = g.add_card_to_battlefield(0, catalog::jodahs_codex());
    for land in [catalog::plains(), catalog::island(), catalog::swamp(), catalog::mountain()] {
        g.add_card_to_battlefield(0, land);
    }
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1);
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::ActivateAbility {
        card_id: codex,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("four basic types: {1}");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1);
}

/// Timely Interference kicked makes the creature block this turn.
#[test]
fn timely_interference_kicked_forces_a_block() {
    let mut g = pod(2);
    let theirs = g.add_token_to_battlefield(1, &body("Bear", 2, CreatureType::Bear));
    let spell = g.add_card_to_hand(0, catalog::timely_interference());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked {
        card_id: spell,
        target: Some(Target::Permanent(theirs)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("kicked");
    drain_stack(&mut g);
    let c = g.computed_permanent(theirs).unwrap();
    assert_eq!(c.power, 1);
    assert!(c.keywords().contains(&crabomination::card::Keyword::MustBlock));
}

/// Magus of the Jar: everyone draws seven off a stashed hand.
#[test]
fn magus_of_the_jar_draws_everyone_seven() {
    let mut g = pod(3);
    let magus = g.add_card_to_battlefield(0, catalog::magus_of_the_jar());
    g.battlefield_find_mut(magus).unwrap().summoning_sick = false;
    g.add_card_to_hand(1, catalog::island());
    activate(&mut g, magus, 0, None).expect("activate");
    assert!(g.battlefield_find(magus).is_none(), "sacrificed");
    for player in g.players.iter().take(3) {
        assert_eq!(player.hand.len(), 7);
    }
}

/// Grim Giganotosaurus' monstrosity is cheaper per big opposing creature and
/// wipes every other artifact and creature.
#[test]
fn grim_giganotosaurus_goes_monstrous_and_wipes() {
    let mut g = pod(2);
    let dino = g.add_card_to_battlefield(0, catalog::grim_giganotosaurus());
    let big = g.add_token_to_battlefield(1, &body("Beast", 4, CreatureType::Beast));
    let mine = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(9);
    g.perform_action(GameAction::ActivateAbility {
        card_id: dino,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("{9}{B}{G} with one power-4 opposing creature");
    drain_stack(&mut g);
    assert_eq!(pt(&g, dino), (20, 20));
    assert!(g.battlefield_find(big).is_none() && g.battlefield_find(mine).is_none());
}

/// Emptiness evoked for {W}{W} returns a small creature and is sacrificed;
/// the {B}{B} half does not fire.
#[test]
fn emptiness_evoked_with_white_reanimates() {
    let mut g = pod(2);
    let victim = g.add_card_to_graveyard(0, catalog::dinosaur_hunter());
    let theirs = g.add_token_to_battlefield(1, &body("Bear", 2, CreatureType::Bear));
    let emptiness = g.add_card_to_hand(0, catalog::emptiness());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 2);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: emptiness,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("evoke");
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).is_some(), "{{W}}{{W}} spent: reanimated");
    assert!(g.battlefield_find(emptiness).is_none(), "evoked: sacrificed");
    assert_eq!(g.battlefield_find(theirs).unwrap().counter_count(CounterType::MinusOneMinusOne), 0);
}

/// Flitting Guerrilla's death mills everyone two, then stacks a creature card.
#[test]
fn flitting_guerrilla_mills_and_stacks_a_creature() {
    let mut g = pod(2);
    let flitter = g.add_card_to_battlefield(0, catalog::flitting_guerrilla());
    let keeper = g.add_card_to_graveyard(0, catalog::dinosaur_hunter());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let libs: Vec<usize> = g.players.iter().map(|p| p.library.len()).collect();
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Permanent(flitter)));
    assert_eq!(g.players[1].library.len(), libs[1] - 2);
    assert!(g.exile.iter().any(|c| c.id == flitter), "exiled itself");
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(keeper), "the creature card is on top");
}

/// Jace's Mindseeker casts an instant milled from the opponent for free.
#[test]
fn jaces_mindseeker_casts_a_milled_instant() {
    let mut g = multi_player_game(2);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_library(1, catalog::lightning_bolt());
    for _ in 0..6 {
        g.add_card_to_library(1, catalog::island());
    }
    let victim = g.add_token_to_battlefield(1, &body("Bear", 2, CreatureType::Bear));
    let life = g.players[1].life;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let seeker = g.add_card_to_hand(0, catalog::jaces_mindseeker());
    cast(&mut g, seeker, Some(Target::Player(1)));
    assert_eq!(g.players[1].library.len(), 2, "milled five");
    assert!(g.battlefield_find(victim).is_none() || g.players[1].life < life, "the Bolt was cast");
}

/// CR 701.49 — under an opponent's Keen-Eared Sentry a player ventures once a
/// turn; the Sentry's own controller is not limited, and the limit resets.
#[test]
fn cr_701_49_keen_eared_sentry_limits_opponents_to_one_venture_a_turn() {
    let mut g = pod(3);
    g.add_card_to_battlefield(1, catalog::keen_eared_sentry());
    let room = |g: &GameState, seat: usize| g.players[seat].dungeon.as_ref().map(|(_, at)| *at);
    for _ in 0..2 {
        let apprentice = g.add_card_to_hand(0, catalog::eccentric_apprentice());
        cast(&mut g, apprentice, None);
    }
    assert_eq!(room(&g, 0), Some(0), "the second venture this turn was refused");
    g.players[0].ventured_this_turn = false; // a new turn
    let apprentice = g.add_card_to_hand(0, catalog::eccentric_apprentice());
    cast(&mut g, apprentice, None);
    assert_eq!(room(&g, 0), Some(1), "next turn: ventures again");
}

/// Keen-Eared Sentry gives its controller hexproof against opponents.
#[test]
fn keen_eared_sentry_gives_you_hexproof() {
    let mut g = pod(2);
    g.add_card_to_battlefield(1, catalog::keen_eared_sentry());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    flood(&mut g, 0);
    let r = g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(r.is_err(), "seat 1 has hexproof");
}

/// Once Upon a Time is free only as the first spell you cast this game.
#[test]
fn once_upon_a_time_is_free_only_as_the_first_spell() {
    let mut g = pod(2);
    let first = g.add_card_to_hand(0, catalog::once_upon_a_time());
    let second = g.add_card_to_hand(0, catalog::once_upon_a_time());
    g.priority.player_with_priority = 0;
    let free = |g: &mut GameState, id: CardId| {
        g.perform_action(GameAction::CastSpellAlternative {
            card_id: id,
            pitch_card: None,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
    };
    free(&mut g, first).expect("first spell this game: free");
    drain_stack(&mut g);
    assert!(free(&mut g, second).is_err(), "no longer the first spell");
}

/// Veinfire Borderpost's alternative cost: {1} and a basic land back to hand.
#[test]
fn veinfire_borderpost_returns_a_basic_for_its_alternative_cost() {
    let mut g = pod(2);
    let swamp = g.add_card_to_battlefield(0, catalog::swamp());
    let post = g.add_card_to_hand(0, catalog::veinfire_borderpost());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: post,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("{1} and a basic land");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == swamp), "the Swamp went home");
    assert!(g.battlefield_find(post).unwrap().tapped, "enters tapped");
}

/// Scout's Warning: the next creature spell has flash; a noncreature spell
/// in between does not spend it, and the creature after the first does not
/// get it.
#[test]
fn scouts_warning_flashes_only_the_next_creature() {
    let mut g = pod(2);
    let warning = g.add_card_to_hand(0, catalog::scouts_warning());
    cast(&mut g, warning, None);
    g.step = TurnStep::End;
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Player(1)));
    let first = g.add_card_to_hand(0, catalog::timber_wolves());
    cast(&mut g, first, None);
    assert!(g.battlefield_find(first).is_some(), "the next creature had flash");
    let second = g.add_card_to_hand(0, catalog::timber_wolves());
    flood(&mut g, 0);
    let r = g.perform_action(GameAction::CastSpell {
        card_id: second,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(r.is_err(), "spent by the first creature");
}

/// Wolf of Devil's Breach pitches a card for damage equal to its mana value.
#[test]
fn wolf_of_devils_breach_discards_for_damage() {
    let mut g = pod(2);
    let wolf = g.add_card_to_battlefield(0, catalog::wolf_of_devils_breach());
    g.battlefield_find_mut(wolf).unwrap().summoning_sick = false;
    let target = g.add_token_to_battlefield(1, &body("Beast", 5, CreatureType::Beast));
    g.add_card_to_hand(0, catalog::apocalypse_demon()); // mana value 6
    flood(&mut g, 0);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: wolf, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(target).is_none(), "6 damage to the 5/5");
    assert!(g.players[0].hand.is_empty(), "the card was discarded");
}

/// Realm Razer exiles every land and returns them tapped when it leaves.
#[test]
fn realm_razer_exiles_all_lands_until_it_leaves() {
    let mut g = pod(3);
    let mine = g.add_card_to_battlefield(0, catalog::forest());
    let theirs = g.add_card_to_battlefield(1, catalog::island());
    let razer = g.add_card_to_hand(0, catalog::realm_razer());
    cast(&mut g, razer, None);
    assert!(g.battlefield_find(mine).is_none() && g.battlefield_find(theirs).is_none());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Permanent(razer)));
    let back = g.battlefield_find(theirs).expect("returned");
    assert!(back.tapped && back.controller == 1, "tapped, under its owner");
}

/// Out of Bounds counters a spell.
#[test]
fn out_of_bounds_counters_a_spell() {
    let mut g = pod(2);
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("bolt");
    let life = g.players[0].life;
    let counter = g.add_card_to_hand(0, catalog::out_of_bounds());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: counter,
        target: Some(Target::Permanent(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("counter");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life, "countered");
}

/// Consecrate Land makes its land indestructible.
#[test]
fn consecrate_land_makes_the_land_indestructible() {
    let mut g = pod(2);
    let land = g.add_card_to_battlefield(0, catalog::plains());
    let aura = g.add_card_to_hand(0, catalog::consecrate_land());
    cast(&mut g, aura, Some(Target::Permanent(land)));
    assert!(g.computed_permanent(land).unwrap().keywords().contains(&crabomination::card::Keyword::Indestructible));
}

/// Consecrate Land: "can't be enchanted by other Auras" — a Wild Growth cast
/// on the land is shed to the graveyard by the CR 704.5m sweep.
#[test]
fn cr_704_5m_consecrate_land_sheds_other_auras() {
    let mut g = pod(2);
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let aura = g.add_card_to_hand(0, catalog::consecrate_land());
    cast(&mut g, aura, Some(Target::Permanent(land)));
    let growth = g.add_card_to_hand(0, catalog::wild_growth());
    cast(&mut g, growth, Some(Target::Permanent(land)));
    let _ = g.check_state_based_actions();
    assert!(g.battlefield_find(growth).is_none(), "Wild Growth can't stay attached");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == growth));
    assert!(g.battlefield_find(aura).is_some(), "the lock Aura itself stays");
}

/// CR 702.167a — Throne of the Grim Captain crafts with one each of four
/// types (a missing one refuses the craft); The Grim Captain's attack makes
/// each opponent sacrifice and returns a crafted creature card attacking.
#[test]
fn cr_702_167a_throne_crafts_with_four_types_and_the_captain_attacks() {
    let mut g = pod(3);
    let throne = g.add_card_to_battlefield(0, catalog::throne_of_the_grim_captain());
    g.add_token_to_battlefield(0, &body("Dinosaur", 3, CreatureType::Dinosaur));
    g.add_token_to_battlefield(0, &body("Merfolk", 1, CreatureType::Merfolk));
    let vampire = g.add_card_to_graveyard(0, catalog::vampire_nighthawk());
    assert!(activate(&mut g, throne, 1, None).is_err(), "no Pirate: no craft");
    g.add_card_to_graveyard(0, catalog::dinosaur_hunter()); // Human Pirate
    activate(&mut g, throne, 1, None).expect("craft");
    let captain = g.battlefield_find(throne).expect("returned transformed");
    assert_eq!(captain.definition.name, "The Grim Captain");
    let doomed = g.add_token_to_battlefield(1, &body("Bear", 2, CreatureType::Bear));
    let doomed2 = g.add_token_to_battlefield(2, &body("Bear", 2, CreatureType::Bear));
    g.battlefield_find_mut(throne).unwrap().summoning_sick = false;
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true); 4]));
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: throne, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(doomed).is_none() && g.battlefield_find(doomed2).is_none(), "each opponent sacrificed");
    let back = g.battlefield_find(vampire).expect("the Vampire came back");
    assert!(back.tapped && g.attacking.iter().any(|a| a.attacker == vampire), "tapped and attacking");
}

fn loyalty(g: &mut GameState, id: CardId, index: usize) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: index, target: None, x_value: None })
        .expect("loyalty");
    drain_stack(g);
}

/// Narset Transcendent's +1 takes a noncreature, nonland top card and leaves a
/// land on top.
#[test]
fn narset_transcendent_plus_one_takes_a_spell_not_a_land() {
    let mut g = multi_player_game(2);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::island());
    let narset = g.add_card_to_battlefield(0, catalog::narset_transcendent());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true); 2]));
    let hand = g.players[0].hand.len();
    loyalty(&mut g, narset, 0);
    assert_eq!(g.players[0].hand.len(), hand + 1, "the Bolt");
    g.battlefield_find_mut(narset).unwrap().loyalty_uses_this_turn = 0; // a new turn
    loyalty(&mut g, narset, 0);
    assert_eq!(g.players[0].hand.len(), hand + 1, "a land stays on top");
    assert_eq!(g.players[0].library.len(), 1);
}

/// CR 114.4 — Narset's emblem stops opponents' noncreature spells, not
/// creature spells, and not its owner's.
#[test]
fn cr_114_4_narset_emblem_locks_opponents_noncreature_spells() {
    let mut g = pod(3);
    let narset = g.add_card_to_battlefield(0, catalog::narset_transcendent());
    g.battlefield_find_mut(narset).unwrap().add_counters(CounterType::Loyalty, 3);
    loyalty(&mut g, narset, 2);
    let try_cast = |g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition, target: Option<Target>| {
        let id = g.add_card_to_hand(seat, def);
        flood(g, seat);
        g.priority.player_with_priority = seat;
        g.active_player_idx = seat;
        let r = g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None });
        drain_stack(g);
        r.is_ok()
    };
    assert!(!try_cast(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(2))), "a noncreature spell");
    assert!(try_cast(&mut g, 1, catalog::timber_wolves(), None), "a creature spell");
    assert!(try_cast(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(2))), "its owner");
}

/// Elite Arcanist stores an instant and casts copies of it for X = its mana
/// value.
#[test]
fn elite_arcanist_casts_copies_of_its_instant() {
    let mut g = pod(2);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let arcanist = g.add_card_to_hand(0, catalog::elite_arcanist());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true); 4]));
    cast(&mut g, arcanist, None);
    assert!(g.exile.iter().any(|c| c.id == bolt), "the Bolt is exiled");
    g.battlefield_find_mut(arcanist).unwrap().summoning_sick = false;
    let life = g.players[1].life;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: arcanist,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("{1}: X is the Bolt's mana value");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 3, "a copy of the Bolt");
    assert!(g.exile.iter().any(|c| c.id == bolt), "the card stays exiled");
}

/// Minion Reflector copies an entering nontoken creature for {2}.
#[test]
fn minion_reflector_copies_an_entering_creature() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::minion_reflector());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true); 2]));
    let wolves = g.add_card_to_hand(0, catalog::timber_wolves());
    cast(&mut g, wolves, None);
    let copies = g.battlefield.iter().filter(|c| c.definition.name == "Timber Wolves").count();
    assert_eq!(copies, 2, "the card and its token copy");
    to_end_step(&mut g);
    let copies = g.battlefield.iter().filter(|c| c.definition.name == "Timber Wolves").count();
    assert_eq!(copies, 1, "the copy is sacrificed at the end step");
}

/// CR 603.8 — Phyrexian Devourer grows by the exiled card's mana value and is
/// sacrificed once its power reaches 7.
#[test]
fn cr_603_8_phyrexian_devourer_grows_then_sacrifices_itself() {
    let mut g = multi_player_game(2);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_library(0, catalog::lightning_bolt()); // mana value 1
    g.add_card_to_library(0, catalog::apocalypse_demon()); // mana value 6
    let devourer = g.add_card_to_battlefield(0, catalog::phyrexian_devourer());
    activate(&mut g, devourer, 0, None).expect("exile the Bolt");
    assert_eq!(pt(&g, devourer), (2, 2));
    activate(&mut g, devourer, 0, None).expect("exile the Demon");
    assert!(g.battlefield_find(devourer).is_none(), "power 8: sacrificed");
}

/// CR 119.4 — Dash Hopes: the targeted spell's caster pays 5 life to counter
/// it when it can spare the life; at 7 life it cannot keep its margin, and
/// Dash Hopes resolves.
#[test]
fn cr_119_4_dash_hopes_is_countered_by_a_life_payment() {
    for (life, countered) in [(20, true), (7, false)] {
        let mut g = pod(3);
        g.players[1].life = life;
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(Color::Red, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Player(2)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("bolt");
        let hopes = g.add_card_to_hand(0, catalog::dash_hopes());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: hopes,
            target: Some(Target::Permanent(bolt)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("dash hopes");
        let seat2 = g.players[2].life;
        drain_stack(&mut g);
        if countered {
            assert_eq!(g.players[1].life, life - 5, "paid 5 life");
            assert_eq!(g.players[2].life, seat2 - 3, "Dash Hopes was countered; the Bolt resolved");
        } else {
            assert_eq!(g.players[1].life, life);
            assert_eq!(g.players[2].life, seat2, "the Bolt was countered");
        }
    }
}

/// CR 119.4 — a prompting seat answers Dash Hopes' "pay 5 life?" and the
/// resolution leaves no answer in the log. The arm cleared on neither path,
/// which `CRAB_ANSWER_LOG=strict` aborted on (six-seat audit pod, seed 2810270).
#[test]
fn cr_119_4_dash_hopes_prompting_payer_leaves_no_answer_behind() {
    let mut g = pod(3);
    g.players[1].wants_ui = true;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(2)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("bolt");
    let hopes = g.add_card_to_hand(0, catalog::dash_hopes());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: hopes,
        target: Some(Target::Permanent(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("dash hopes");
    let mut asked = false;
    for _ in 0..20 {
        if g.pending_decision.is_some() {
            asked = true;
            g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).expect("pay");
        } else if g.stack.is_empty() {
            break;
        } else {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
    }
    assert!(asked, "the prompting seat was asked");
    assert_eq!(g.players[1].life, 15, "paid 5 life");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == hopes), "Dash Hopes was countered");
}

/// The End exiles a creature and every same-named card of its owner's, and
/// its owner draws one per card exiled from their hand.
#[test]
fn the_end_sweeps_the_name_and_refunds_hand_cards() {
    let mut g = pod(2);
    let target = g.add_card_to_battlefield(1, catalog::dinosaur_hunter());
    g.add_card_to_hand(1, catalog::dinosaur_hunter());
    g.add_card_to_hand(1, catalog::dinosaur_hunter());
    g.add_card_to_graveyard(1, catalog::dinosaur_hunter());
    g.add_card_to_library(1, catalog::dinosaur_hunter());
    let hand = g.players[1].hand.len();
    let end = g.add_card_to_hand(0, catalog::the_end());
    cast(&mut g, end, Some(Target::Permanent(target)));
    let named = |g: &GameState| g.exile.iter().filter(|c| c.definition.name == "Dinosaur Hunter").count();
    assert_eq!(named(&g), 5, "the permanent and four more copies");
    assert_eq!(g.players[1].hand.len(), hand - 2 + 2, "two exiled from hand, two drawn");
}

/// The End searches the exiled permanent's controller's zones, not its owner's,
/// and that player draws (a stolen creature, three seats).
#[test]
fn the_end_searches_a_stolen_creatures_controller() {
    let mut g = pod(3);
    let target = g.add_card_to_battlefield(1, catalog::dinosaur_hunter());
    g.battlefield_find_mut(target).unwrap().controller = 2;
    let owners = g.add_card_to_hand(1, catalog::dinosaur_hunter());
    let thiefs = g.add_card_to_hand(2, catalog::dinosaur_hunter());
    g.add_card_to_library(2, catalog::island());
    let hand = g.players[2].hand.len();
    let end = g.add_card_to_hand(0, catalog::the_end());
    cast(&mut g, end, Some(Target::Permanent(target)));
    assert!(g.exile.iter().any(|c| c.id == thiefs), "the controller's copy");
    assert!(g.players[1].hand.iter().any(|c| c.id == owners), "the owner's copy stays");
    assert_eq!(g.players[2].hand.len(), hand, "one exiled from hand, one drawn");
}

/// Sengir Nosferatu turns into a Bat and back.
#[test]
fn sengir_nosferatu_becomes_a_bat_and_returns() {
    let mut g = pod(2);
    let vampire = g.add_card_to_battlefield(0, catalog::sengir_nosferatu());
    activate(&mut g, vampire, 0, None).expect("exile");
    assert!(g.exile.iter().any(|c| c.id == vampire));
    let bat = g.battlefield.iter().find(|c| c.definition.name == "Bat").map(|c| c.id).expect("a Bat");
    activate(&mut g, bat, 0, None).expect("return");
    assert!(g.battlefield_find(vampire).is_some(), "the Nosferatu is back");
    assert!(g.battlefield_find(bat).is_none(), "the Bat was sacrificed");
}

/// Slumbering Walker trades a counter for a small creature at your end step.
#[test]
fn slumbering_walker_reanimates_for_a_counter() {
    let mut g = pod(2);
    let walker = g.add_card_to_hand(0, catalog::slumbering_walker());
    cast(&mut g, walker, None);
    assert_eq!(pt(&g, walker), (2, 5), "two -1/-1 counters");
    let small = g.add_card_to_graveyard(0, catalog::nectar_faerie());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true); 2]));
    to_end_step(&mut g);
    assert_eq!(pt(&g, walker), (3, 6), "one counter removed");
    assert!(g.battlefield_find(small).is_some(), "the Faerie came back");
}

/// Mournwhelk evoked: target player discards two, the Whelk is sacrificed.
#[test]
fn mournwhelk_evoked_strips_two_cards() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::island());
    }
    let whelk = g.add_card_to_hand(0, catalog::mournwhelk());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: whelk,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("evoke");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), 1, "two discarded");
    assert!(g.battlefield_find(whelk).is_none(), "evoked");
}

/// Grindclock winds up and mills by its charge counters.
#[test]
fn grindclock_mills_by_charge_counters() {
    let mut g = pod(2);
    let clock = g.add_card_to_battlefield(0, catalog::grindclock());
    for _ in 0..3 {
        g.battlefield_find_mut(clock).unwrap().tapped = false;
        activate(&mut g, clock, 0, None).expect("wind");
    }
    g.battlefield_find_mut(clock).unwrap().tapped = false;
    let lib = g.players[1].library.len();
    activate(&mut g, clock, 1, Some(Target::Player(1))).expect("mill");
    assert_eq!(g.players[1].library.len(), lib - 3);
}

/// Shade of Trokair pumps for {W}.
#[test]
fn shade_of_trokair_pumps() {
    let mut g = pod(2);
    let shade = g.add_card_to_battlefield(0, catalog::shade_of_trokair());
    activate(&mut g, shade, 0, None).expect("pump");
    assert_eq!(pt(&g, shade), (2, 3));
}

/// Precognition Field casts an instant off the top of the library.
#[test]
fn precognition_field_casts_from_the_top() {
    let mut g = multi_player_game(2);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    g.add_card_to_battlefield(0, catalog::precognition_field());
    let life = g.players[1].life;
    cast(&mut g, bolt, Some(Target::Player(1)));
    assert_eq!(g.players[1].life, life - 3);
}

/// Lightning-Core Excavator pings for 3 when sacrificed.
#[test]
fn lightning_core_excavator_sacrifices_for_three() {
    let mut g = pod(2);
    let golem = g.add_card_to_battlefield(0, catalog::lightning_core_excavator());
    g.battlefield_find_mut(golem).unwrap().summoning_sick = false;
    let life = g.players[1].life;
    activate(&mut g, golem, 0, Some(Target::Player(1))).expect("ping");
    assert_eq!(g.players[1].life, life - 3);
    assert!(g.battlefield_find(golem).is_none());
}

/// Tangleclaw Werewolf transforms into a 4/6 that must be blocked.
#[test]
fn tangleclaw_werewolf_transforms_into_fibrous_entangler() {
    let mut g = pod(2);
    let wolf = g.add_card_to_battlefield(0, catalog::tangleclaw_werewolf());
    activate(&mut g, wolf, 0, None).expect("transform");
    let c = g.computed_permanent(wolf).unwrap();
    assert_eq!((c.power, c.toughness), (4, 6));
    assert!(c.keywords().contains(&crabomination::card::Keyword::MustBeBlocked));
}

/// Allosaurus Rider: free for two green cards; 1 + lands big.
#[test]
fn allosaurus_rider_pitches_two_green_cards() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    g.add_card_to_hand(0, catalog::timber_wolves());
    g.add_card_to_hand(0, catalog::elegant_entourage());
    let rider = g.add_card_to_hand(0, catalog::allosaurus_rider());
    let pitch = g.players[0].hand.iter().find(|c| c.definition.name == "Timber Wolves").map(|c| c.id);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: rider,
        pitch_card: pitch,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("pitch two green cards");
    drain_stack(&mut g);
    assert_eq!(pt(&g, rider), (4, 4), "1 + three lands");
    assert_eq!(g.exile.len(), 2);
}

/// Altar Golem counts every creature and stays tapped through untap.
#[test]
fn altar_golem_counts_all_creatures() {
    let mut g = pod(2);
    let golem = g.add_card_to_battlefield(0, catalog::altar_golem());
    g.add_token_to_battlefield(1, &body("Bear", 2, CreatureType::Bear));
    assert_eq!(pt(&g, golem), (2, 2));
}

/// Natural Selection keeps the target's top three on top.
#[test]
fn natural_selection_rearranges_a_players_top_three() {
    let mut g = pod(2);
    let lib = g.players[1].library.len();
    let spell = g.add_card_to_hand(0, catalog::natural_selection());
    cast(&mut g, spell, Some(Target::Player(1)));
    assert_eq!(g.players[1].library.len(), lib);
}

/// CR 106.6a — Animal Attendant's mana puts a +1/+1 counter on a non-Human
/// creature it pays for, and none on a Human.
#[test]
fn cr_106_6a_animal_attendant_counts_non_humans_only() {
    for (def, color, expect) in [(catalog::timber_wolves(), Color::Green, 1), (catalog::dinosaur_hunter(), Color::Black, 0)] {
        let mut g = pod(2);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(color)]));
        let attendant = g.add_card_to_battlefield(0, catalog::animal_attendant());
        g.battlefield_find_mut(attendant).unwrap().summoning_sick = false;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: attendant,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("mana");
        let creature = g.add_card_to_hand(0, def);
        if expect == 0 {
            g.players[0].mana_pool.add_colorless(1);
        }
        g.perform_action(GameAction::CastSpell { card_id: creature, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(creature).unwrap().counter_count(CounterType::PlusOnePlusOne), expect);
    }
}

/// Enshrouding Mist untaps a renowned creature only.
#[test]
fn enshrouding_mist_untaps_only_a_renowned_creature() {
    for renowned in [false, true] {
        let mut g = pod(2);
        let hierarch = g.add_card_to_battlefield(0, catalog::honored_hierarch());
        let c = g.battlefield_find_mut(hierarch).unwrap();
        c.tapped = true;
        c.renowned = renowned;
        let mist = g.add_card_to_hand(0, catalog::enshrouding_mist());
        cast(&mut g, mist, Some(Target::Permanent(hierarch)));
        assert_eq!(g.battlefield_find(hierarch).unwrap().tapped, !renowned);
    }
}

/// CR 702.62a — Cyclical Evolution exiles itself suspended as it resolves.
#[test]
fn cr_702_62a_cyclical_evolution_suspends_itself() {
    let mut g = pod(2);
    let bear = g.add_token_to_battlefield(0, &body("Bear", 2, CreatureType::Bear));
    let evo = g.add_card_to_hand(0, catalog::cyclical_evolution());
    cast(&mut g, evo, Some(Target::Permanent(bear)));
    assert_eq!(pt(&g, bear), (5, 5));
    let exiled = g.exile.iter().find(|c| c.id == evo).expect("exiled");
    assert_eq!(exiled.counter_count(CounterType::Time), 3);
}

/// CR 702.136a — Domri, Chaos Bringer's +1 mana gives the creature spell it
/// pays for riot: here the +1/+1 counter.
#[test]
fn cr_702_136a_domri_mana_gives_a_creature_riot() {
    let mut g = pod(2);
    let domri = g.add_card_to_battlefield(0, catalog::domri_chaos_bringer());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Green), DecisionAnswer::Mode(1)]));
    loyalty(&mut g, domri, 0);
    let wolves = g.add_card_to_hand(0, catalog::timber_wolves());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: wolves, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast with Domri's mana");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wolves).unwrap().counter_count(CounterType::PlusOnePlusOne), 1, "riot: a +1/+1 counter");
}

/// CR 707.9b — Dollhouse of Horrors' copy is a 0/0 Construct artifact with
/// "+1/+1 for each Construct you control" and haste.
#[test]
fn cr_707_9b_dollhouse_of_horrors_makes_a_construct_copy() {
    let mut g = pod(2);
    let house = g.add_card_to_battlefield(0, catalog::dollhouse_of_horrors());
    g.add_card_to_graveyard(0, catalog::serra_angel());
    activate(&mut g, house, 0, None).expect("activate");
    let token = g.battlefield.iter().find(|c| c.is_token && c.definition.name == "Serra Angel").map(|c| c.id).expect("a copy");
    let cp = g.computed_permanent(token).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 1), "0/0 plus one Construct (itself)");
    assert!(cp.keywords().contains(&crabomination::card::Keyword::Haste));
    assert!(cp.keywords().contains(&crabomination::card::Keyword::Flying), "a copy keeps its abilities");
    assert!(g.players[0].graveyard.is_empty(), "the card was exiled");
}

/// Scheming Fence locks the chosen permanent's activated abilities — mana
/// abilities included — and activates them itself.
#[test]
fn scheming_fence_borrows_and_locks_a_permanents_abilities() {
    let mut g = pod(2);
    let clock = g.add_card_to_battlefield(1, catalog::grindclock());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![clock])]));
    let fence = g.add_card_to_hand(0, catalog::scheming_fence());
    cast(&mut g, fence, None);
    assert_eq!(g.battlefield_find(fence).unwrap().chosen_permanent, Some(clock));
    g.priority.player_with_priority = 1;
    let locked = g.perform_action(GameAction::ActivateAbility {
        card_id: clock,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    });
    assert!(locked.is_err(), "the Grindclock's abilities are locked");
    g.battlefield_find_mut(fence).unwrap().summoning_sick = false;
    activate(&mut g, fence, 0, None).expect("the Fence winds itself");
    assert_eq!(g.battlefield_find(fence).unwrap().counter_count(CounterType::Charge), 1);
}

/// "You may spend mana as though it were mana of any color to activate those
/// abilities" (CR 609.4b): {W} pays a borrowed firebreathing {R}.
#[test]
fn scheming_fence_pays_borrowed_abilities_with_any_color() {
    let mut g = pod(2);
    let dragon = g.add_card_to_battlefield(1, catalog::shivan_dragon());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![dragon])]));
    let fence = g.add_card_to_hand(0, catalog::scheming_fence());
    cast(&mut g, fence, None);
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: fence,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("{W} pays the borrowed {R}");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(fence).unwrap().power, 3);
}
