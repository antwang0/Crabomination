//! `decks::cmdr_dec22_zc` — Commander cards that waited on one engine piece
//! each, and the cards the same pieces fixed.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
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

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn announce(g: &mut GameState, seat: usize, def: CardDefinition, mana: &[Color], targets: Vec<Target>) -> CardId {
    let card_id = g.add_card_to_hand(seat, def);
    for &c in mana {
        g.players[seat].mana_pool.add(c, 1);
    }
    g.priority.player_with_priority = seat;
    let mut targets = targets.into_iter();
    let cast = GameAction::CastSpell {
        card_id,
        target: targets.next(),
        additional_targets: targets.collect(),
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).unwrap_or_else(|e| panic!("cast: {e:?}"));
    card_id
}

fn at(id: CardId) -> Target {
    Target::Permanent(id)
}

fn activate(g: &mut GameState, card_id: CardId, target: CardId, x_value: Option<u32>) -> Result<Vec<GameEvent>, GameError> {
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 9);
    }
    g.priority.player_with_priority = 0;
    let target = Some(at(target));
    g.perform_action(GameAction::ActivateAbility {
        card_id,
        ability_index: 0,
        target,
        additional_targets: vec![],
        x_value,
        mode: None,
    })
}

#[test]
fn terrifying_presence_spares_only_its_target() {
    let mut g = pod(3);
    let spared = ready(&mut g, 0, catalog::grizzly_bears());
    let fogged = ready(&mut g, 0, catalog::hill_giant());
    announce(&mut g, 0, catalog::terrifying_presence(), &[Color::Green; 2], vec![at(spared)]);
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let attacks = [(spared, 1), (fogged, 2)].map(|(attacker, p)| Attack { attacker, target: AttackTarget::Player(p) });
    g.perform_action(GameAction::DeclareAttackers(attacks.to_vec())).unwrap();
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!([g.players[1].life, g.players[2].life], [18, 20]);
}

/// "Dealt noncombat damage this turn": a ping counts, combat damage doesn't.
#[test]
fn grisly_sigil_finishes_what_noncombat_damage_began() {
    for (pinged, fought, dealt) in [(false, false, 1), (false, true, 1), (true, false, 3)] {
        let mut g = pod(3);
        let wall = ready(&mut g, 1, catalog::wall_of_stone());
        if fought {
            g.battlefield_find_mut(wall).unwrap().dealt_damage_this_turn = true;
        }
        if pinged {
            announce(&mut g, 0, catalog::shock(), &[Color::Red], vec![at(wall)]);
            drain_stack(&mut g);
        }
        let before = g.battlefield_find(wall).unwrap().damage;
        announce(&mut g, 0, catalog::grisly_sigil(), &[Color::Black], vec![at(wall)]);
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(wall).unwrap().damage - before, dealt, "pinged {pinged}");
        assert_eq!(g.players[0].life, 20 + dealt as i32);
    }
}

#[test]
fn sundering_stroke_deals_seven_to_each_off_seven_red() {
    for (reds, lost) in [(6, [3, 2, 2]), (7, [7, 7, 7])] {
        let mut g = pod(4);
        let mut mana = vec![Color::Red; reds];
        mana.resize(7, Color::Blue);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::DamageDivision(vec![3, 2, 2])]));
        announce(&mut g, 0, catalog::sundering_stroke(), &mana, (1..4).map(Target::Player).collect());
        drain_stack(&mut g);
        assert_eq!([1, 2, 3].map(|p| 20 - g.players[p].life), lost, "{reds} red");
    }
}

/// Any creature, still there or not; an opponent's counter isn't yours.
#[test]
fn sigardian_paladin_wakes_when_you_place_a_counter() {
    for (placer, awake) in [(0, true), (1, false)] {
        let mut g = pod(3);
        let paladin = ready(&mut g, 0, catalog::sigardian_paladin());
        let elf = ready(&mut g, 1, catalog::llanowar_elves());
        let has = |g: &GameState| [Keyword::Trample, Keyword::Lifelink].map(|k| g.permanent_has_keyword(paladin, &k));
        assert_eq!(has(&g), [false; 2]);
        announce(&mut g, placer, catalog::battlegrowth(), &[Color::Green], vec![at(elf)]);
        drain_stack(&mut g);
        assert_eq!(has(&g), [awake; 2]);
        announce(&mut g, 0, catalog::shock(), &[Color::Red], vec![at(elf)]);
        drain_stack(&mut g);
        assert!(g.battlefield_find(elf).is_none());
        assert_eq!(has(&g), [awake; 2], "the elf is gone");
        assert!(activate(&mut g, paladin, paladin, None).is_err(), "it has no counter");
        g.battlefield_find_mut(paladin).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        activate(&mut g, paladin, paladin, None).expect("counted");
        drain_stack(&mut g);
        assert_eq!(has(&g), [true; 2]);
    }
}

#[test]
fn faiths_shield_covers_you_and_yours_in_the_fateful_hour() {
    for (life, all) in [(6, false), (5, true)] {
        let mut g = pod(3);
        g.players[0].life = life;
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let ring = ready(&mut g, 0, catalog::sol_ring());
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Red)]));
        announce(&mut g, 0, catalog::faiths_shield(), &[Color::White], vec![at(bear)]);
        drain_stack(&mut g);
        let red = Keyword::Protection(Color::Red);
        assert!(g.permanent_has_keyword(bear, &red));
        assert_eq!(g.permanent_has_keyword(ring, &red), all);
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(Color::Red, 1);
        g.priority.player_with_priority = 1;
        let target = Some(Target::Player(0));
        let bolted =
            g.perform_action(GameAction::CastSpell { card_id: bolt, target, additional_targets: vec![], mode: None, x_value: None });
        assert_eq!(bolted.is_err(), all, "at {life} life: {bolted:?}");
    }
}

/// "The new target must be a player": a bolt at you goes to another player and
/// never to a creature; Rebound can't touch a spell aimed at a creature.
#[test]
fn rebound_and_reflecting_mirror_send_a_spell_at_a_player() {
    for mirror in [false, true] {
        let mut g = pod(3);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let glass = ready(&mut g, 0, catalog::reflecting_mirror());
        g.active_player_idx = 1;
        let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Color::Red], vec![Target::Player(0)]);
        // Were the bear a legal new target, this would take it.
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(at(bear))]));
        if mirror {
            activate(&mut g, glass, bolt, Some(2)).expect("twice its mana value");
        } else {
            announce(&mut g, 0, catalog::rebound(), &[Color::Blue; 2], vec![at(bolt)]);
        }
        drain_stack(&mut g);
        assert!(g.battlefield_find(bear).is_some(), "mirror {mirror}");
        assert_eq!(g.players[0].life, 20, "mirror {mirror}");
        assert_eq!(g.players[1].life + g.players[2].life, 37, "mirror {mirror}");
    }
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Color::Red], vec![at(bear)]);
    let rebound = g.add_card_to_hand(0, catalog::rebound());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 0;
    let target = Some(at(bolt));
    let cast = GameAction::CastSpell { card_id: rebound, target, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err());
}

/// CR 706.2 — a person moves the die either way, or leaves it.
#[test]
fn xenosquirrels_asks_a_person_which_way() {
    use crabomination::decision::Decision;
    for (pick, counters) in [(0, 2), (1, 1), (2, 1)] {
        let mut g = pod(2);
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        let xs = ready(&mut g, 0, catalog::xenosquirrels());
        g.battlefield_find_mut(xs).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
        let herald = ready(&mut g, 0, catalog::herald_of_hadar());
        for c in Color::ALL {
            g.players[0].mana_pool.add(c, 9);
        }
        g.perform_action(GameAction::ActivateAbility {
            card_id: herald,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("roll");
        while !g.stack.is_empty() && g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let Some(Decision::ChooseOption { options, .. }) = g.pending_decision.as_ref().map(|p| p.decision.clone()) else {
            panic!("asked: {:?}", g.pending_decision)
        };
        assert_eq!(options.len(), 3, "keep it, up, down: {options:?}");
        g.submit_decision(DecisionAnswer::Amount(pick)).unwrap();
        assert_eq!(g.battlefield_find(xs).unwrap().counter_count(CounterType::PlusOnePlusOne), counters);
    }
}
