//! CR 113.7a / 508.5 / 608.2h — an ability whose source has left resolves on
//! last known information (`game/departed_attacks.rs`), CR 701.44 — explore, and
//! picks that don't depend on the chair. Found by `examples/meta_sweep.rs`.

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, PlayerRef, Selector};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// `n` Commander seats, seat 0 about to act, two lands on top of each library.
fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    for seat in 0..n {
        for _ in 0..20 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

/// `attacker` attacks seat 1; its trigger is left on the stack.
fn attack(g: &mut GameState, attacker: CardId) {
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }])).expect("attack");
    assert!(!g.stack.is_empty());
}

fn exile(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_spell(1, Some(Target::Permanent(id)), 0, 0);
    g.resolve_effect(&Effect::Exile { what: Selector::Target(0) }, &ctx).expect("exile");
    assert!(g.battlefield_find(id).is_none());
}

fn named(g: &GameState, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.definition.name == name).map(|c| c.id).collect()
}

fn attacked(g: &GameState, id: CardId) -> Option<AttackTarget> {
    g.attack_for(id).map(|a| a.target)
}

/// CR 508.5 — "defending player" is still the one the attacker was attacking
/// before it was removed from combat, not whichever opponent is weakest.
#[test]
fn cr_508_5_a_departed_attacker_keeps_its_defending_player() {
    let mut g = pod(3);
    g.players[2].life = 5;
    let skimmer = ready(&mut g, 0, catalog::silent_skimmer());
    let life = g.players[1].life;
    attack(&mut g, skimmer);
    exile(&mut g, skimmer);
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, g.players[2].life), (life - 2, 5));
}

/// CR 508.4 / 508.5 — "tapped and attacking" tokens still arrive, attacking the
/// player their dead maker attacked.
#[test]
fn cr_508_4_a_departed_attackers_tokens_attack_its_defender() {
    let mut g = pod(3);
    g.players[2].life = 5;
    let garrison = ready(&mut g, 0, catalog::hanweir_garrison());
    attack(&mut g, garrison);
    exile(&mut g, garrison);
    drain_stack(&mut g);
    let humans = named(&g, "Human");
    assert_eq!(humans.len(), 2);
    assert!(humans.iter().all(|&h| attacked(&g, h) == Some(AttackTarget::Player(1))));
}

/// CR 702.116a / 608.2h — myriad copies the creature as it last existed, for
/// each opponent but the one it attacked.
#[test]
fn cr_702_116a_myriad_outlives_its_creature() {
    let mut g = pod(4);
    let herald = ready(&mut g, 0, catalog::herald_of_the_host());
    attack(&mut g, herald);
    exile(&mut g, herald);
    drain_stack(&mut g);
    let mut hit: Vec<_> = named(&g, "Herald of the Host").into_iter().filter_map(|h| attacked(&g, h)).collect();
    hit.sort_by_key(|t| format!("{t:?}"));
    assert_eq!(hit, [AttackTarget::Player(2), AttackTarget::Player(3)]);
}

/// CR 608.2h — "Combustion Man deals damage equal to his power": last known.
#[test]
fn cr_608_2h_a_departed_source_pays_with_its_last_power() {
    let mut g = pod(2);
    let rock = ready(&mut g, 1, catalog::sol_ring());
    let man = ready(&mut g, 0, catalog::combustion_man());
    g.battlefield_find_mut(man).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    let life = g.players[1].life;
    attack(&mut g, man);
    exile(&mut g, man);
    drain_stack(&mut g);
    assert!(g.players[1].life == life - 6 || g.battlefield_find(rock).is_none(), "destroyed, or six damage");
}

/// Cyclops Gladiator, 2010-08-15 — it isn't a fight: a Gladiator gone first
/// still deals its damage. Shadowfax, 2023-06-16 — "lesser power" compares with
/// its last power. Witch-king, 2023-06-16 — a departed Wraith's power counts.
#[test]
fn rulings_on_attack_triggers_whose_source_left() {
    let mut g = pod(2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let cyclops = ready(&mut g, 0, catalog::cyclops_gladiator());
    attack(&mut g, cyclops);
    exile(&mut g, cyclops);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none());

    let mut g = pod(2);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![bear])]));
    let shadowfax = ready(&mut g, 0, catalog::shadowfax_lord_of_horses());
    attack(&mut g, shadowfax);
    exile(&mut g, shadowfax);
    drain_stack(&mut g);
    assert_eq!(attacked(&g, bear), Some(AttackTarget::Player(1)));

    let mut g = pod(2);
    let king = ready(&mut g, 0, catalog::witch_king_sky_scourge());
    attack(&mut g, king);
    exile(&mut g, king);
    let before = g.exile.len();
    drain_stack(&mut g);
    assert_eq!(g.exile.len(), before + 5);
}

/// CR 113.7a — a choice the ability makes as it resolves ("choose a card type")
/// is read back though its source is gone.
#[test]
fn cr_113_7a_a_departed_source_still_chooses() {
    let mut g = pod(2);
    let alrund = ready(&mut g, 0, catalog::alrund_god_of_the_cosmos());
    // The headless pick is "creature".
    for _ in 0..2 {
        let bear = crabomination::card::CardInstance::new(g.next_id(), catalog::grizzly_bears(), 0);
        g.players[0].library.insert(0, bear);
    }
    g.step = TurnStep::PostCombatMain;
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    exile(&mut g, alrund);
    let hand = g.players[0].hand.len();
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 2, "both Bears");
}

/// Seat 0's Merfolk Branchwalker explores off `top`, with one land in play.
fn explore(top: CardDefinition, answer: Option<bool>) -> (GameState, CardId) {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::forest());
    if let Some(yes) = answer {
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(yes)]));
    }
    let top = g.add_card_to_library(0, top);
    let card = g.players[0].library.iter().position(|c| c.id == top).map(|i| g.players[0].library.remove(i)).unwrap();
    g.players[0].library.insert(0, card);
    let walker = g.add_card_to_hand(0, catalog::merfolk_branchwalker());
    g.players[0].mana_pool.add(Color::Green, 2);
    cast(&mut g, walker);
    (g, top)
}

/// CR 701.44a — a nonland card may go back or into the graveyard; an answer
/// decides, and a pod's bot bins what it can't cast soon.
#[test]
fn cr_701_44a_explore_may_put_the_card_into_the_graveyard() {
    for (top, answer, bins) in [
        (catalog::grizzly_bears(), Some(true), true),
        (catalog::grizzly_bears(), Some(false), false),
        (catalog::grizzly_bears(), None, false),
        (catalog::craw_wurm(), None, true),
    ] {
        let name = top.name;
        let (g, id) = explore(top, answer);
        let walker = named(&g, "Merfolk Branchwalker")[0];
        assert_eq!(g.battlefield_find(walker).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
        assert_eq!(g.players[0].graveyard.iter().any(|c| c.id == id), bins, "{name} {answer:?}");
        assert_eq!(g.players[0].library.first().is_some_and(|c| c.id == id), !bins, "{name} {answer:?}");
    }
}

/// CR 701.44c — a permanent that left before it would explore still does: its
/// last controller reveals, and a land goes to hand.
#[test]
fn cr_701_44c_a_departed_permanent_explores() {
    let mut g = pod(2);
    let sulu = ready(&mut g, 0, catalog::lieutenant_hikaru_sulu());
    attack(&mut g, sulu);
    exile(&mut g, sulu);
    let hand = g.players[0].hand.len();
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1);
}

/// The headless target pick ranks opponents (lowest life first here) for every
/// slot: a numbered or filtered one used to name the lowest seat.
#[test]
fn target_picks_do_not_depend_on_the_chair() {
    for me in 0..4 {
        let mut g = pod(4);
        let weakest = (me + 2) % 4;
        g.players[weakest].life = 11;
        for def in [catalog::lightning_bolt(), catalog::mind_rot()] {
            let (first, _) = g.auto_targets_for_effect_all_slots(&def.effect, me, None);
            assert_eq!(first, Some(Target::Player(weakest)), "{} from seat {me}", def.name);
        }
        // "Exile up to one target card from a graveyard" spares its own.
        for seat in 0..4 {
            g.add_card_to_graveyard(seat, catalog::llanowar_elves());
        }
        let remover = ready(&mut g, me, catalog::wreck_remover());
        let effect = g.battlefield_find(remover).unwrap().definition.triggered_abilities[0].effect.clone();
        let Some(Target::Permanent(id)) = g.auto_target_for_ability(&effect, me, remover) else { panic!("no target, seat {me}") };
        assert!(g.players[weakest].graveyard.iter().any(|c| c.id == id), "seat {me}");
    }
}

/// The Wraith filter reads as the attack is declared (Witch-king).
#[test]
fn witch_king_ignores_other_attackers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::witch_king_sky_scourge());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!g.battlefield_find(bear).unwrap().definition.subtypes.creature_types.contains(&CreatureType::Wraith));
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }])).unwrap();
    assert!(g.stack.is_empty());
}

/// Warstorm Surge, 2009-10-01 / CR 608.2h — "that creature's power" is what it
/// had as it left (counters, anthems), not its printed one; the color it shares
/// (Spreading Plague) and what a copy copies (Minion Reflector) are read so too.
#[test]
fn cr_608_2h_an_entrant_gone_in_response_is_read_as_it_left() {
    let enters = |watcher: CardDefinition| {
        let mut g = pod(2);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
        ready(&mut g, 0, watcher);
        ready(&mut g, 0, catalog::glorious_anthem());
        for _ in 0..2 {
            ready(&mut g, 0, catalog::sol_ring());
        }
        let victim = ready(&mut g, 1, catalog::grizzly_bears());
        let wurm = g.add_card_to_hand(0, catalog::craw_wurm());
        g.players[0].mana_pool.add(Color::Green, 6);
        g.perform_action(GameAction::CastSpell { card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        while g.battlefield_find(wurm).is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        g.battlefield_find_mut(wurm).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
        assert_eq!(g.stack.len(), 1);
        exile(&mut g, wurm);
        drain_stack(&mut g);
        (g, victim)
    };
    let (g, _) = enters(catalog::warstorm_surge());
    assert_eq!(g.players[1].life, g.players[0].life - 9, "6 + 2 counters + the Anthem");
    let (g, bear) = enters(catalog::spreading_plague());
    assert!(g.battlefield_find(bear).is_none(), "green like the Wurm");
    let (g, _) = enters(catalog::minion_reflector());
    assert_eq!(named(&g, "Craw Wurm").len(), 1);
}

/// CR 603.3a / 508.5 — an Equipment's own trigger outlives it: what its last
/// host attacks, and who defends.
#[test]
fn cr_508_5_a_departed_equipment_reads_its_last_hosts_attack() {
    for (gear, life) in [(catalog::mage_slayer(), 2), (catalog::trepanation_blade(), 0)] {
        let mut g = pod(3);
        g.players[2].life = 5;
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let gear = ready(&mut g, 0, gear);
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(bear);
        g.add_card_to_library(1, catalog::island());
        let before = g.players[1].life;
        attack(&mut g, bear);
        exile(&mut g, gear);
        drain_stack(&mut g);
        assert_eq!(before - g.players[1].life, life);
        assert_eq!(g.players[1].graveyard.len(), usize::from(life == 0));
        assert!(g.players[2].graveyard.is_empty() && g.players[0].graveyard.is_empty());
    }
}

/// Cyclops Gladiator, 2010-08-15 — "deals damage equal to its power. That
/// creature deals damage equal to its power to it" isn't a fight (CR 701.14b):
/// the source gone, the first half still happens.
#[test]
fn a_traded_blow_is_not_a_fight() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let hero = ready(&mut g, 0, catalog::tahngarth_talruum_hero());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: hero,
        ability_index: 0,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    exile(&mut g, hero);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none());
}

/// CR 707.2 / 608.2h — "a token that's a copy of that creature", gone in
/// response: a Clone is copied as what it was a copy of.
#[test]
fn cr_707_2_a_departed_clone_is_copied_as_it_was() {
    let mut g = pod(2);
    let echoes = ready(&mut g, 0, catalog::molten_echoes());
    g.battlefield_find_mut(echoes).unwrap().chosen_creature_type = Some(CreatureType::Bear);
    ready(&mut g, 1, catalog::grizzly_bears());
    let clone = g.add_card_to_hand(0, catalog::clone_card());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.players[0].mana_pool.add(Color::Blue, 4);
    g.perform_action(GameAction::CastSpell { card_id: clone, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    while g.battlefield_find(clone).is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!((g.battlefield_find(clone).unwrap().definition.name, g.stack.len()), ("Grizzly Bears", 1));
    exile(&mut g, clone);
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Grizzly Bears").count(), 1);
}

/// CR 701.48a / 903.11 — with no outside the game to fetch a Lesson from, learn
/// is "you may discard a card. If you do, draw a card", not a free card.
#[test]
fn cr_701_48a_learn_in_commander_is_a_rummage() {
    for (yes, hand, graveyard) in [(true, 1, 1), (false, 1, 0)] {
        let mut g = pod(2);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(yes)]));
        g.add_card_to_hand(0, catalog::craw_wurm());
        g.resolve_effect(&Effect::Learn { who: PlayerRef::You }, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
        assert_eq!((g.players[0].hand.len(), g.players[0].graveyard.len()), (hand, graveyard));
    }
    let mut g = pod(2);
    g.resolve_effect(&Effect::Learn { who: PlayerRef::You }, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    assert!(g.players[0].hand.is_empty(), "nothing to discard");
}

/// CR 608.2b — with every target gone the ability does nothing: Delina's roll
/// copied an exiled creature, and Malicious Advice still cost its life with more
/// than eight targets (slots past the seventh went unchecked).
#[test]
fn cr_608_2b_no_legal_target_left_does_nothing() {
    let mut g = pod(2);
    let delina = ready(&mut g, 0, catalog::delina_wild_mage());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    attack(&mut g, delina);
    exile(&mut g, bear);
    drain_stack(&mut g);
    assert!(named(&g, "Grizzly Bears").is_empty());

    let mut g = pod(2);
    let lands: Vec<CardId> = (0..10).map(|_| ready(&mut g, 1, catalog::island())).collect();
    let advice = g.add_card_to_hand(0, catalog::malicious_advice());
    g.players[0].mana_pool.add(Color::Blue, 6);
    g.players[0].mana_pool.add(Color::Black, 6);
    let mut targets = lands.iter().map(|&l| Target::Permanent(l));
    g.perform_action(GameAction::CastSpell {
        card_id: advice,
        target: targets.next(),
        additional_targets: targets.collect(),
        mode: None,
        x_value: Some(10),
    })
    .unwrap();
    for l in lands {
        exile(&mut g, l);
    }
    let life = g.players[0].life;
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life);
}

/// Light Up the Stage 2019-01-25, Spinerock Knoll 2007-10-01, Notorious Throng,
/// Thought Sponge — "an opponent lost life / was dealt damage / drew this turn"
/// still counts one who has left the game; "for each opponent who was dealt
/// damage" (Gnoll War Band 2021-07-23) doesn't.
#[test]
fn a_departed_opponents_turn_still_counts() {
    use crabomination::effect::{Predicate, Value};
    let mut g = pod(3);
    let life = g.players[1].life;
    let bolt = Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(1)), amount: Value::Const(7) };
    g.resolve_effect(&bolt, &EffectContext::for_spell(0, None, 0, 0)).unwrap();
    assert_eq!(g.players[1].life, life - 7);
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let is = |g: &GameState, v: Value, n: i32| {
        g.evaluate_predicate(&Predicate::ValueAtLeast(v.clone(), Value::Const(n)), &ctx)
            && !g.evaluate_predicate(&Predicate::ValueAtLeast(v, Value::Const(n + 1)), &ctx)
    };
    let all = |g: &GameState| {
        let who = || PlayerRef::EachOpponent;
        is(g, Value::LifeLostThisTurn(who()), 7)
            && is(g, Value::DamageTakenThisTurn(who()), 7)
            && is(g, Value::NoncombatDamageTakenThisTurn(who()), 7)
            && g.evaluate_predicate(&Predicate::PlayerLostLifeThisTurn { who: who() }, &ctx)
            && g.evaluate_predicate(&Predicate::PlayerDamagedThisTurn { who: who() }, &ctx)
    };
    assert!(all(&g) && is(&g, Value::OpponentsDealtDamageThisTurn, 1));
    g.concede(1);
    assert!(!g.players[1].is_alive());
    assert!(all(&g) && is(&g, Value::OpponentsDealtDamageThisTurn, 0));
}

/// CR 508.4 — a creature put onto the battlefield attacking never "attacked":
/// "untap all creatures that attacked this turn" (Relentless Assault) leaves
/// Hanweir Garrison's Humans tapped.
#[test]
fn cr_508_4_entering_attacking_is_not_having_attacked() {
    let mut g = pod(2);
    let garrison = ready(&mut g, 0, catalog::hanweir_garrison());
    attack(&mut g, garrison);
    drain_stack(&mut g);
    let humans = named(&g, "Human");
    assert_eq!(humans.len(), 2);
    let assault = g.add_card_to_hand(0, catalog::relentless_assault());
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.players[0].mana_pool.add(Color::Red, 4);
    cast(&mut g, assault);
    assert!(!g.battlefield_find(garrison).unwrap().tapped);
    assert!(humans.iter().all(|&h| g.battlefield_find(h).unwrap().tapped));
}

/// Mangara, the Diplomat, 2020-06-23 — attackers that died since still attacked
/// you. Curse of Opulence, 2017-08-25 — with no creature left attacking the
/// cursed player, only the Curse's controller makes a Gold. Windbrisk Heights,
/// 2007-10-01 — one creature attacking in two combats is one creature.
#[test]
fn rulings_on_who_attacked_whom() {
    let swing = |g: &mut GameState, who: Vec<CardId>| {
        g.step = TurnStep::DeclareAttackers;
        let attacks = who.into_iter().map(|attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect();
        g.perform_action(GameAction::DeclareAttackers(attacks)).unwrap();
    };
    let mut g = pod(3);
    ready(&mut g, 1, catalog::mangara_the_diplomat());
    let bears: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    swing(&mut g, bears.clone());
    exile(&mut g, bears[0]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), 1);

    for (dies, golds) in [(true, 1), (false, 2)] {
        let mut g = pod(3);
        let curse = ready(&mut g, 2, catalog::curse_of_opulence());
        g.battlefield_find_mut(curse).unwrap().attached_to_player = Some(1);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        swing(&mut g, vec![bear]);
        if dies {
            exile(&mut g, bear);
        }
        drain_stack(&mut g);
        assert_eq!(named(&g, "Gold").len(), golds, "attacker gone: {dies}");
    }

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    swing(&mut g, vec![bear]);
    g.attacking.clear();
    g.battlefield_find_mut(bear).unwrap().tapped = false;
    swing(&mut g, vec![bear]);
    assert_eq!(g.players[0].creatures_attacked_this_turn, 1);
}

/// "If the target is legal but not destroyed (indestructible), its controller
/// does create a Beast" (Beast Within, Pongify, Rapid Hybridization); Ghost
/// Quarter and Demolition Field still search. Fumigate counts what was exiled
/// instead (Rest in Peace) and not what is indestructible.
#[test]
fn rulings_on_destroying_the_indestructible() {
    let on_myr = |spell: CardDefinition| {
        let mut g = pod(2);
        let myr = ready(&mut g, 1, catalog::darksteel_myr());
        let id = g.add_card_to_hand(0, spell);
        for c in Color::ALL {
            g.players[0].mana_pool.add(c, 3);
        }
        cast_at(&mut g, id, Target::Permanent(myr));
        assert!(g.battlefield_find(myr).is_some());
        g.battlefield.iter().filter(|c| c.is_token && c.controller == 1).count()
    };
    for spell in [catalog::beast_within(), catalog::pongify(), catalog::rapid_hybridization()] {
        let name = spell.name;
        assert_eq!(on_myr(spell), 1, "{name}");
    }
    for quarter in [catalog::ghost_quarter(), catalog::demolition_field()] {
        let name = quarter.name;
        let mut g = pod(2);
        if name == "Ghost Quarter" {
            g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
        }
        let citadel = ready(&mut g, 1, catalog::darksteel_citadel());
        let land = ready(&mut g, 0, quarter);
        g.players[0].mana_pool.add(Color::White, 5);
        let ability_index = g.battlefield_find(land).unwrap().definition.activated_abilities.len() - 1;
        g.perform_action(GameAction::ActivateAbility {
            card_id: land,
            ability_index,
            target: Some(Target::Permanent(citadel)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert!(g.battlefield_find(citadel).is_some());
        assert!(g.battlefield.iter().any(|c| c.controller == 1 && c.definition.name == "Island"), "{name}");
    }

    let mut g = pod(2);
    ready(&mut g, 0, catalog::rest_in_peace());
    ready(&mut g, 1, catalog::darksteel_myr());
    for _ in 0..2 {
        ready(&mut g, 1, catalog::grizzly_bears());
    }
    let life = g.players[0].life;
    let fumigate = g.add_card_to_hand(0, catalog::fumigate());
    g.players[0].mana_pool.add(Color::White, 5);
    cast(&mut g, fumigate);
    assert_eq!(g.players[0].life, life + 2);
}

/// CR 115.1 / 109.2 — "target creature" is a permanent: a card back in its
/// owner's hand can't be named, though no filter says where it must be.
#[test]
fn cr_109_2_a_card_in_hand_is_no_target() {
    let mut g = pod(2);
    let bear = g.add_card_to_hand(1, catalog::grizzly_bears());
    let drag = g.add_card_to_hand(0, catalog::drag_under());
    g.players[0].mana_pool.add(Color::Blue, 3);
    let at_bear = GameAction::CastSpell {
        card_id: drag,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(at_bear).is_err());
    assert!(g.players[0].hand.iter().any(|c| c.id == drag));
}
