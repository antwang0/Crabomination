//! Commander: the Limit Break precon (FIC, Cloud, Ex-SOLDIER,
//! `decks::cmdr_cloud_fic`).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase(seats: usize) -> GameState {
    let mut g = if seats == 2 { two_player_game() } else { multi_player_game(seats) };
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 20);
    }
    g.players[seat].mana_pool.add_colorless(20);
}

fn act(g: &mut GameState, a: GameAction) -> Result<(), String> {
    g.priority.player_with_priority = 0;
    g.perform_action(a).map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn cast(g: &mut GameState, id: CardId, targets: &[Target]) -> Result<(), String> {
    act(
        g,
        GameAction::CastSpell {
            card_id: id,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            mode: None,
            x_value: None,
        },
    )
}

fn fire(g: &mut GameState, step: TurnStep) {
    g.step = step;
    g.fire_step_triggers(step);
    drain_stack(g);
}

fn named(g: &GameState, seat: usize, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).count()
}

/// Avalanche of Sector 7's power is the artifacts its opponents control.
#[test]
fn avalanche_counts_opposing_artifacts() {
    let mut g = main_phase(2);
    let av = g.add_card_to_battlefield(0, catalog::avalanche_of_sector_7());
    g.add_card_to_battlefield(1, catalog::sol_ring());
    g.add_card_to_battlefield(1, catalog::mind_stone());
    g.add_card_to_battlefield(0, catalog::sol_ring());
    assert_eq!(g.computed_permanent(av).unwrap().power, 2);
}

/// Bugenhagen draws at upkeep only with a 7-power creature out.
#[test]
fn bugenhagen_draws_with_a_big_creature() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::bugenhagen_wise_elder());
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(0, catalog::forest());
    let hand = g.players[0].hand.len();
    fire(&mut g, TurnStep::Upkeep);
    assert_eq!(g.players[0].hand.len(), hand, "no 7-power creature");
    let wurm = g.add_card_to_battlefield(0, catalog::craw_wurm());
    g.battlefield_find_mut(wurm).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    fire(&mut g, TurnStep::Upkeep);
    assert_eq!(g.players[0].hand.len(), hand + 1);
}

/// Cid flies on your turn only, and Equipment costs {1} less.
#[test]
fn cid_jumps_and_discounts_equipment() {
    let mut g = main_phase(2);
    let cid = g.add_card_to_battlefield(0, catalog::cid_freeflier_pilot());
    assert!(g.computed_permanent(cid).unwrap().keywords().contains(&Keyword::Flying));
    g.active_player_idx = 1;
    assert!(!g.computed_permanent(cid).unwrap().keywords().contains(&Keyword::Flying));
    g.active_player_idx = 0;
    let heirloom = g.add_card_to_hand(0, catalog::heros_heirloom());
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, heirloom, &[]).expect("{2} less 1");
    assert!(g.battlefield_find(heirloom).is_some());
}

/// Hero's Heirloom: +2/+1 always; trample and haste only on a legend.
#[test]
fn heros_heirloom_favours_legends() {
    let mut g = main_phase(2);
    let heirloom = g.add_card_to_battlefield(0, catalog::heros_heirloom());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(heirloom).unwrap().attached_to = Some(bear);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 3));
    assert!(!cp.keywords().contains(&Keyword::Trample));
    let cid = g.add_card_to_battlefield(0, catalog::cid_freeflier_pilot());
    g.battlefield_find_mut(heirloom).unwrap().attached_to = Some(cid);
    let cp = g.computed_permanent(cid).unwrap();
    assert!(cp.keywords().contains(&Keyword::Trample) && cp.keywords().contains(&Keyword::Haste));
}

/// Wrecking Ball Arm makes its creature a 7/7; equipping a legend costs {3}.
#[test]
fn wrecking_ball_arm_sets_seven_seven() {
    let mut g = main_phase(2);
    let arm = g.add_card_to_battlefield(0, catalog::wrecking_ball_arm());
    let cid = g.add_card_to_battlefield(0, catalog::cid_freeflier_pilot());
    g.players[0].mana_pool.add_colorless(3);
    act(&mut g, GameAction::Equip { equipment: arm, target: cid }).expect("equip legendary {3}");
    let cp = g.computed_permanent(cid).unwrap();
    assert_eq!((cp.power, cp.toughness), (7, 7));
}

/// Elena returns a non-Assassin historic card and grows on historic spells.
#[test]
fn elena_returns_a_historic_card() {
    let mut g = main_phase(2);
    let ring = g.add_card_to_graveyard(0, catalog::sol_ring());
    let elena = g.add_card_to_hand(0, catalog::elena_turk_recruit());
    flood(&mut g, 0);
    cast(&mut g, elena, &[Target::Permanent(ring)]).expect("cast");
    assert!(g.players[0].hand.iter().any(|c| c.id == ring));
    cast(&mut g, ring, &[]).expect("a historic spell");
    assert_eq!(g.battlefield_find(elena).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// Heidegger makes a Soldier per opponent with more creatures than you.
#[test]
fn heidegger_counts_bigger_boards() {
    let mut g = main_phase(3);
    g.add_card_to_battlefield(0, catalog::heidegger_shinra_executive());
    for _ in 0..2 {
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
    }
    g.add_card_to_battlefield(2, catalog::grizzly_bears());
    fire(&mut g, TurnStep::End);
    assert_eq!(named(&g, 0, "Soldier"), 1, "only seat 1 has more than Heidegger's one");
}

/// Lifestream's Blessing draws X; foretold it also gains 2X life.
#[test]
fn lifestreams_blessing_foretold_gains_life() {
    for foretold in [false, true] {
        let mut g = main_phase(2);
        for _ in 0..8 {
            g.add_card_to_library(0, catalog::forest());
        }
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let spell = g.add_card_to_hand(0, catalog::lifestreams_blessing());
        flood(&mut g, 0);
        let (hand, life) = (g.players[0].hand.len(), g.players[0].life);
        if foretold {
            g.perform_action(GameAction::Foretell { card_id: spell }).expect("foretell");
            g.foretold_this_turn.clear();
            act(
                &mut g,
                GameAction::CastForetold { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None },
            )
            .expect("cast foretold");
        } else {
            cast(&mut g, spell, &[]).expect("cast");
        }
        assert_eq!(g.players[0].hand.len(), hand - 1 + 2, "X = 2");
        assert_eq!(g.players[0].life, life + if foretold { 4 } else { 0 });
    }
}

/// Ultimate Magic: Meteor, foretold: 7 to each creature and each opponent
/// loses an artifact or land.
#[test]
fn ultimate_magic_meteor_foretold() {
    let mut g = main_phase(3);
    let wurm = g.add_card_to_battlefield(1, catalog::craw_wurm());
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let land = g.add_card_to_battlefield(2, catalog::forest());
    let spell = g.add_card_to_hand(0, catalog::ultimate_magic_meteor());
    flood(&mut g, 0);
    g.perform_action(GameAction::Foretell { card_id: spell }).expect("foretell");
    g.foretold_this_turn.clear();
    act(&mut g, GameAction::CastForetold { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast foretold");
    assert!(g.battlefield_find(wurm).is_none());
    assert!(g.battlefield_find(ring).is_none() && g.battlefield_find(land).is_none());
}

/// Sephiroth returns from the graveyard by sacrificing a modified creature.
#[test]
fn sephiroth_returns_for_a_modified_creature() {
    let mut g = main_phase(2);
    let seph = g.add_card_to_graveyard(0, catalog::sephiroth_fallen_hero());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    flood(&mut g, 0);
    act(
        &mut g,
        GameAction::ActivateAbility {
            card_id: seph,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        },
    )
    .expect("the Reunion");
    assert!(g.battlefield_find(bear).is_none(), "sacrificed");
    assert!(g.battlefield_find(seph).is_some_and(|c| c.tapped));
}

/// Summoning Materia lets you cast a creature from the top of your library
/// while it is attached.
#[test]
fn summoning_materia_casts_from_the_top() {
    let mut g = main_phase(2);
    let materia = g.add_card_to_battlefield(0, catalog::summoning_materia());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let top = g.add_card_to_library(0, catalog::grizzly_bears());
    flood(&mut g, 0);
    assert!(cast(&mut g, top, &[]).is_err(), "not while unattached");
    g.battlefield_find_mut(materia).unwrap().attached_to = Some(bear);
    cast(&mut g, top, &[]).expect("from the top");
    assert!(g.battlefield_find(top).is_some());
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!(cp.power, 4);
}

/// Yuffie steals a noncreature artifact.
#[test]
fn yuffie_steals_an_artifact() {
    let mut g = main_phase(2);
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let yuffie = g.add_card_to_hand(0, catalog::yuffie_materia_hunter());
    flood(&mut g, 0);
    cast(&mut g, yuffie, &[Target::Permanent(ring)]).expect("cast");
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 0);
}

/// Yuffie: the Equipment she picks up is her controller's choice (CR 608.2d).
#[test]
fn yuffie_attaches_the_chosen_equipment() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = main_phase(2);
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    g.add_card_to_battlefield(0, catalog::bonesplitter());
    let sword = g.add_card_to_battlefield(0, catalog::short_sword());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(true),
        DecisionAnswer::Cards(vec![sword]),
    ]));
    let yuffie = g.add_card_to_hand(0, catalog::yuffie_materia_hunter());
    flood(&mut g, 0);
    cast(&mut g, yuffie, &[Target::Permanent(ring)]).expect("cast");
    assert_eq!(g.battlefield_find(sword).unwrap().attached_to, Some(yuffie));
}

/// A prompting caster's per-opponent picks resume one ask at a time. The loop
/// used to ask on for the next opponent after a suspend, overwriting the
/// parked ask: an 8-seat pod answered 7,741 of them (`--pod-decks
/// 162,161,160,159,158,157,156,155 --seed 9402 --first 701 --games 1`, the
/// reproduction — this board converged even before the fix). Pinned here: one
/// bot-answered pick per opponent with something to lose.
#[test]
fn ultimate_magic_meteor_prompts_each_opponent_once() {
    use crabomination::decision::Decision;
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = main_phase(8);
    g.players[0].wants_ui = true;
    // Seats 2 and 5 have nothing to lose; the rest one land each.
    let lands: Vec<CardId> =
        [1, 3, 4, 6, 7].into_iter().map(|p| g.add_card_to_battlefield(p, catalog::forest())).collect();
    let spell = g.add_card_to_hand(0, catalog::ultimate_magic_meteor());
    flood(&mut g, 0);
    g.perform_action(GameAction::Foretell { card_id: spell }).expect("foretell");
    g.foretold_this_turn.clear();
    g.perform_action(GameAction::CastForetold { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast foretold");
    let mut asks = 0;
    for _ in 0..40 {
        drain_stack(&mut g);
        let Some(pending) = g.pending_decision.as_ref() else { break };
        assert!(matches!(pending.decision, Decision::ChooseTarget { .. }), "{:?}", pending.decision);
        // The pod's own answerer: the bot policy for the prompting seat.
        let action = HeuristicBot::new().next_action(&g, 0).expect("the bot answers");
        asks += 1;
        g.perform_action(action).expect("answer");
    }
    assert_eq!(asks, 5, "one pick per opponent with something to lose");
    assert!(lands.iter().all(|l| g.battlefield_find(*l).is_none()));
}

fn equip(g: &mut GameState, equipment: CardId, target: CardId, generic: u32) -> Result<(), String> {
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add_colorless(generic);
    act(g, GameAction::Equip { equipment, target })
}

/// Helitrooper's "equip abilities that target this creature cost {2} less"
/// (CR 702.6): only equips onto it — it shipped discounting every equip.
#[test]
fn helitrooper_discounts_only_equips_onto_it() {
    let mut g = main_phase(2);
    let heli = g.add_card_to_battlefield(0, catalog::helitrooper());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hammer = g.add_card_to_battlefield(0, catalog::loxodon_warhammer());
    assert!(equip(&mut g, hammer, bear, 1).is_err(), "equip {{3}} onto the Bears is full price");
    equip(&mut g, hammer, heli, 1).expect("equip {3} onto Helitrooper costs {1}");
}

/// Professor Hojo: the first ability you activate during your turn that
/// targets a creature you control costs {2} less — an equip is one; the
/// second is full price.
#[test]
fn hojo_discounts_the_first_own_creature_activation() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::professor_hojo());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hammer = g.add_card_to_battlefield(0, catalog::loxodon_warhammer());
    let lib = g.players[0].library.len();
    g.add_card_to_library(0, catalog::forest());
    equip(&mut g, hammer, bear, 1).expect("first equip costs {1}");
    // CR 602.2a — the equip targets the Bears: Hojo draws, once a turn.
    assert_eq!(g.players[0].library.len(), lib);
    assert!(equip(&mut g, hammer, other, 1).is_err(), "the second is full price");
    equip(&mut g, hammer, other, 3).expect("{3} pays it");
}

/// Hojo's discount on an ordinary activated ability: Rogue's Passage's
/// {4}, {T} at your own creature costs {2}.
#[test]
fn hojo_discounts_a_targeted_activation() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::professor_hojo());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let passage = g.add_card_to_battlefield(0, catalog::rogues_passage());
    g.players[0].mana_pool.add_colorless(2);
    act(&mut g, GameAction::ActivateAbility {
        card_id: passage,
        ability_index: 1,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("{4} less {2}");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// Hojo draws when an *activated* ability targets your creature — a
/// triggered ability doing the same (Merfolk Skydiver's entry) draws nothing.
#[test]
fn hojo_draws_only_for_an_activated_ability() {
    let mut g = main_phase(2);
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    g.add_card_to_battlefield(0, catalog::professor_hojo());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let hand = g.players[0].hand.len();
    let diver = g.add_card_to_hand(0, catalog::merfolk_skydiver());
    flood(&mut g, 0);
    act(&mut g, GameAction::CastSpell { card_id: diver, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    assert_eq!(g.players[0].hand.len(), hand, "a trigger's target draws nothing");
    let passage = g.add_card_to_battlefield(0, catalog::rogues_passage());
    flood(&mut g, 0);
    act(&mut g, GameAction::ActivateAbility {
        card_id: passage,
        ability_index: 1,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("activate");
    assert_eq!(g.players[0].hand.len(), hand + 1, "the activation draws");
}

/// SOLDIER Military Program — "If you control a commander, you may choose
/// both instead." It read the cast-time stamp the Will cycle uses, which a
/// triggered ability never carries, so the both-modes branch was dead.
#[test]
fn soldier_military_program_chooses_both_with_a_commander_out() {
    for with_commander in [false, true] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::soldier_military_program());
        let soldier = g.add_card_to_battlefield(0, catalog::elite_vanguard());
        if with_commander {
            let cmd = g.add_card_to_battlefield(0, catalog::grizzly_bears());
            g.players[0].commanders.push(cmd);
        }
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        while g.step != TurnStep::BeginCombat {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        drain_stack(&mut g);
        let tokens = g.battlefield.iter().filter(|c| c.controller == 0 && c.is_token).count();
        let counters = g.battlefield_find(soldier).unwrap().counter_count(CounterType::PlusOnePlusOne);
        if with_commander {
            assert_eq!((tokens, counters), (1, 1), "both modes: a Soldier and a counter");
            // CR 115.10a — the Soldiers are chosen as the counter mode
            // resolves, after the token mode: the new token is one of them.
            let tok = g.battlefield.iter().find(|c| c.controller == 0 && c.is_token).unwrap();
            assert_eq!(tok.counter_count(CounterType::PlusOnePlusOne), 1, "the fresh Soldier is choosable");
        } else {
            assert_eq!(tokens + counters as usize, 1, "one mode only");
        }
    }
}
