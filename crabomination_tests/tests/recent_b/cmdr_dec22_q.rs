//! `decks::cmdr_dec22_q` and `_r` — Commander cards of EDHREC ranks 9,800-25,130.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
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

fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect(name);
    drain_stack(g);
    id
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

fn p1p1(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne)
}

fn perm(id: CardId) -> Target {
    Target::Permanent(id)
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn activate(g: &mut GameState, id: CardId, index: usize, targets: &[Target]) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            x_value: None,
            mode: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

fn in_hand(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].hand.iter().any(|c| c.id == id)
}

fn enters(g: &mut GameState, def: CardDefinition) -> CardId {
    cast(g, def, &[])
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(seat) }]))
        .expect("attack");
    drain_stack(g);
}

fn tokens(g: &GameState, seat: usize) -> usize {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == seat).count()
}

fn hand(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_hand(seat, def)
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn life(g: &GameState, seat: usize) -> i32 {
    g.players[seat].life
}

fn end_step(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(g);
}

fn upkeep(g: &mut GameState, seat: usize) {
    g.active_player_idx = seat;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(g);
}

/// Mana spent only on kicker shapes: cast from hand, kicked.
fn cast_kicked(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = hand(g, 0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect(name);
    drain_stack(g);
    id
}

#[test]
fn thought_gorger_banks_the_hand() {
    let mut g = pod(2);
    for _ in 0..3 {
        hand(&mut g, 0, catalog::island());
    }
    let id = enters(&mut g, catalog::thought_gorger());
    assert_eq!((p1p1(&g, id), g.players[0].hand.len()), (3, 0));
    destroy(&mut g, id);
    assert_eq!(g.players[0].hand.len(), 3, "CR 603.10a: the counters it had");
}

#[test]
fn book_devourer_rummages() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::book_devourer());
    let old = [hand(&mut g, 0, catalog::lightning_bolt()), hand(&mut g, 0, catalog::lightning_bolt())];
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    attack(&mut g, id, 1);
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
        drain_stack(&mut g);
    }
    assert!(old.iter().all(|&c| in_graveyard(&g, 0, c)));
    assert_eq!(g.players[0].hand.len(), 2);
}

#[test]
fn nezumi_freewheeler_compleats_and_takes_a_card() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::nezumi_freewheeler());
    let bear = g.add_card_to_graveyard(2, catalog::grizzly_bears());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (4, 5));
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(0));
}

#[test]
fn crypt_lurker_takes_either_payment() {
    let mut g = pod(2);
    let fodder = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Mode(1), DecisionAnswer::Bool(true)]);
    enters(&mut g, catalog::crypt_lurker());
    assert!(in_graveyard(&g, 0, fodder));
    assert_eq!(g.players[0].hand.len(), 1);
    let mut g = pod(2);
    let fodder = ready(&mut g, 0, catalog::ornithopter());
    hand(&mut g, 0, catalog::island());
    script(&mut g, vec![DecisionAnswer::Mode(0), DecisionAnswer::Bool(true)]);
    enters(&mut g, catalog::crypt_lurker());
    assert!(in_graveyard(&g, 0, fodder));
    assert_eq!(g.players[0].hand.len(), 2);
}

#[test]
fn the_bloodsky_massacre_counts_every_players_berserkers() {
    let mut g = pod(3);
    let saga = ready(&mut g, 0, catalog::the_bloodsky_massacre());
    let chapters = g.battlefield_find(saga).unwrap().definition.saga_chapters.clone();
    let ctx = EffectContext::for_ability(saga, 0, None);
    for (_, c) in &chapters {
        g.resolve_effect(c, &ctx).unwrap();
    }
    assert_eq!(tokens(&g, 0), 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1);
    let theirs = ready(&mut g, 0, catalog::hardened_berserker());
    let before = (life(&g, 0), g.players[0].hand.len());
    attack(&mut g, theirs, 1);
    assert_eq!((life(&g, 0), g.players[0].hand.len()), (before.0 - 1, before.1 + 1));
}

#[test]
fn scholar_of_combustion_lends_the_spell_next_turn_too() {
    let mut g = pod(2);
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let scholar = hand(&mut g, 0, catalog::scholar_of_combustion());
    flood(&mut g, 0);
    script(&mut g, vec![DecisionAnswer::Target(perm(bolt))]);
    g.perform_action(GameAction::CastSpell {
        card_id: scholar,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bolt && c.may_play_until.is_some()));
}

#[test]
fn guardians_of_oboro_unlock_the_modified() {
    let mut g = pod(2);
    let guard = ready(&mut g, 0, catalog::guardians_of_oboro());
    g.step = TurnStep::DeclareAttackers;
    let go = GameAction::DeclareAttackers(vec![Attack { attacker: guard, target: AttackTarget::Player(1) }]);
    assert!(g.perform_action(go.clone()).is_err());
    g.battlefield_find_mut(guard).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    g.check_state_based_actions();
    g.perform_action(go).expect("a counter modifies it");
}

#[test]
fn hecatomb_wants_four_bodies() {
    for n in [3, 4] {
        let mut g = pod(2);
        for _ in 0..n {
            ready(&mut g, 0, catalog::ornithopter());
        }
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        let id = enters(&mut g, catalog::hecatomb());
        assert_eq!(on_board(&g, id), n == 4, "{n}");
        if n == 4 {
            let swamp = ready(&mut g, 0, catalog::swamp());
            let before = life(&g, 1);
            assert!(activate(&mut g, id, 0, &[Target::Player(1)]));
            assert!(g.battlefield_find(swamp).unwrap().tapped);
            assert_eq!(life(&g, 1), before - 1);
        }
    }
}

#[test]
fn ixalans_binding_silences_opponents_only() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    enters(&mut g, catalog::ixalans_binding());
    assert!(g.exile.iter().any(|c| c.id == bear));
    let theirs = hand(&mut g, 2, catalog::grizzly_bears());
    g.active_player_idx = 2;
    flood(&mut g, 2);
    g.priority.player_with_priority = 2;
    let cast = |id| GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(cast(theirs)).is_err());
    let other = hand(&mut g, 2, catalog::hill_giant());
    g.perform_action(cast(other)).expect("another name");
    drain_stack(&mut g);
    g.active_player_idx = 0;
    enters(&mut g, catalog::grizzly_bears());
}

#[test]
fn defeats_punish_their_planeswalker() {
    let mut g = pod(2);
    let lili = ready(&mut g, 1, catalog::liliana_of_the_veil());
    let before = life(&g, 1);
    cast(&mut g, catalog::lilianas_defeat(), &[perm(lili)]);
    assert!(in_graveyard(&g, 1, lili));
    assert_eq!(life(&g, 1), before - 3);
}

#[test]
fn rain_of_daggers_bills_the_caster() {
    let mut g = pod(3);
    for seat in [1, 1, 2] {
        ready(&mut g, seat, catalog::grizzly_bears());
    }
    let before = life(&g, 0);
    cast(&mut g, catalog::rain_of_daggers(), &[Target::Player(1)]);
    assert_eq!(life(&g, 0), before - 4);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 2).count(), 1);
}

#[test]
fn seizures_and_psychic_venom_bite_on_a_tap() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let land = ready(&mut g, 1, catalog::island());
    cast(&mut g, catalog::seizures(), &[perm(bear)]);
    cast(&mut g, catalog::psychic_venom(), &[perm(land)]);
    let before = life(&g, 1);
    let ctx = EffectContext::for_ability(bear, 1, None);
    for id in [bear, land] {
        let ctx = EffectContext { source: Some(id), ..ctx.clone() };
        let ev = g.resolve_effect(&Effect::Tap { what: Selector::This }, &ctx).unwrap();
        g.dispatch_triggers_for_events(&ev);
        drain_stack(&mut g);
    }
    assert_eq!(life(&g, 1), before - 5);
}

#[test]
fn extricator_of_flesh_eats_the_unworthy() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let id = ready(&mut g, 0, catalog::extricator_of_sin());
    for d in [catalog::island(), catalog::lightning_bolt(), catalog::hill_giant(), catalog::hecatomb()] {
        g.add_card_to_graveyard(0, d);
    }
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, id), (3, 5));
    g.step = TurnStep::PreCombatMain;
    assert!(activate(&mut g, id, 0, &[]));
    assert!(in_graveyard(&g, 0, bear), "the Extricator is Eldrazi");
    assert_eq!(tokens(&g, 0), 1);
}

#[test]
fn wolfbat_flies_back_on_the_second_draw() {
    let mut g = pod(2);
    let bat = g.add_card_to_graveyard(0, catalog::wolfbat());
    flood(&mut g, 0);
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    cast(&mut g, catalog::divination(), &[]);
    let c = g.battlefield_find(bat).expect("second draw");
    assert_eq!(c.counter_count(CounterType::Finality), 1);
}

#[test]
fn deathless_knight_answers_the_first_life_gained() {
    let mut g = pod(2);
    let knight = g.add_card_to_graveyard(0, catalog::deathless_knight());
    let ctx = EffectContext::for_ability(knight, 0, None);
    let ev = g.resolve_effect(&crabomination::effect::shortcut::gain_life(1), &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, knight));
}

#[test]
fn deus_of_calamity_takes_a_land_for_six() {
    let mut g = pod(3);
    let land = ready(&mut g, 1, catalog::island());
    let far = ready(&mut g, 2, catalog::island());
    let id = ready(&mut g, 0, catalog::deus_of_calamity());
    attack(&mut g, id, 1);
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
        drain_stack(&mut g);
    }
    assert!(!on_board(&g, land) && on_board(&g, far));
}

#[test]
fn cellar_door_digs_from_the_bottom() {
    let mut g = pod(3);
    g.players[1].library.clear();
    g.add_card_to_library(1, catalog::island());
    let bear = g.add_card_to_library(1, catalog::grizzly_bears());
    let door = ready(&mut g, 0, catalog::cellar_door());
    assert!(activate(&mut g, door, 0, &[Target::Player(1)]));
    assert!(in_graveyard(&g, 1, bear));
    assert_eq!(tokens(&g, 0), 1);
}

#[test]
fn seance_borrows_a_spirit_for_the_turn() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::seance());
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Target(perm(bear))]);
    upkeep(&mut g, 1);
    assert!(g.exile.iter().any(|c| c.id == bear));
    let token = g.battlefield.iter().find(|c| c.is_token).expect("copy").id;
    let types = g.computed_permanent(token).unwrap();
    assert!(types.subtypes().creature_types.contains(&crabomination::card::CreatureType::Spirit));
    end_step(&mut g, 1);
    assert_eq!(tokens(&g, 0), 0);
}

#[test]
fn fight_with_fire_splits_only_when_kicked() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::hill_giant());
    let before = (life(&g, 1), life(&g, 2));
    cast_kicked(&mut g, catalog::fight_with_fire(), &[Target::Player(1), Target::Player(2)]);
    assert_eq!(before.0 - life(&g, 1) + before.1 - life(&g, 2), 10);
    cast(&mut g, catalog::fight_with_fire(), &[perm(bear)]);
    assert!(in_graveyard(&g, 1, bear));
    let id = hand(&mut g, 0, catalog::fight_with_fire());
    flood(&mut g, 0);
    let face = GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(face).is_err(), "unkicked: a creature");
}

#[test]
fn burn_away_exiles_the_graveyard_with_the_body() {
    let mut g = pod(3);
    // A real entry: the death watch binds the object by its entry timestamp (CR 400.7).
    let giant = g.move_card_to_battlefield_for_test(1, catalog::hill_giant());
    let old = g.add_card_to_graveyard(1, catalog::island());
    let far = g.add_card_to_graveyard(2, catalog::island());
    cast(&mut g, catalog::burn_away(), &[perm(giant)]);
    let exiled = |id| g.exile.iter().any(|c| c.id == id);
    assert_eq!((on_board(&g, giant), exiled(giant), exiled(old)), (false, true, true));
    assert!(in_graveyard(&g, 2, far));
}

#[test]
fn disturbing_conversion_reads_the_hosts_controller() {
    let mut g = pod(3);
    let id = ready(&mut g, 1, catalog::colossal_dreadmaw());
    g.add_card_to_graveyard(1, catalog::island());
    cast(&mut g, catalog::disturbing_conversion(), &[perm(id)]);
    assert_eq!(pt(&g, id), (3, 6));
}

#[test]
fn nissas_zendikon_returns_its_land() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::nissas_zendikon(), &[perm(land)]);
    assert_eq!(pt(&g, land), (4, 4));
    destroy(&mut g, land);
    assert!(in_hand(&g, 0, land));
}

#[test]
fn hunted_nightmare_arms_its_target_opponent() {
    let mut g = pod(3);
    let near = ready(&mut g, 1, catalog::grizzly_bears());
    let far = ready(&mut g, 2, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Target(Target::Player(2))]);
    enters(&mut g, catalog::hunted_nightmare());
    assert_ne!(has(&g, near, Keyword::Deathtouch), has(&g, far, Keyword::Deathtouch));
}

/// The two attack triggers are mutually exclusive: the counter the first puts on doesn't satisfy the second this combat.
#[test]
fn momentum_rumbler_builds_up() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::momentum_rumbler());
    attack(&mut g, id, 1);
    assert!(has(&g, id, Keyword::FirstStrike) && !has(&g, id, Keyword::DoubleStrike));
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::momentum_rumbler());
    let counter = Effect::AddKeywordCounter {
        what: Selector::This,
        keyword: Keyword::FirstStrike,
        amount: crabomination::effect::Value::ONE,
    };
    g.resolve_effect(&counter, &EffectContext::for_ability(id, 0, None)).unwrap();
    attack(&mut g, id, 1);
    assert!(has(&g, id, Keyword::DoubleStrike));
}

#[test]
fn krovikan_sorcerer_reads_the_discard() {
    for (def, net) in [(catalog::island(), 0), (catalog::grizzly_bears(), 0)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::krovikan_sorcerer());
        hand(&mut g, 0, def);
        assert!(activate(&mut g, id, 0, &[]));
        assert_eq!(g.players[0].hand.len(), 1 + net);
    }
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::krovikan_sorcerer());
    hand(&mut g, 0, catalog::qarsi_sadist());
    assert!(!activate(&mut g, id, 0, &[]), "a black card can't pay the nonblack cost");
    assert!(activate(&mut g, id, 1, &[]));
    assert_eq!((g.players[0].hand.len(), g.players[0].graveyard.len()), (1, 2));
}

/// CR 702.63 — vanishing's two counters and the kicker's three.
#[test]
fn ravaging_riftwurm_stays_longer_when_kicked() {
    let mut g = pod(2);
    let plain = enters(&mut g, catalog::ravaging_riftwurm());
    let kicked = cast_kicked(&mut g, catalog::ravaging_riftwurm(), &[]);
    let time = |id| g.battlefield_find(id).unwrap().counter_count(CounterType::Time);
    assert_eq!((time(plain), time(kicked)), (2, 5));
}

#[test]
fn vehicles_wake_for_other_payments() {
    let mut g = pod(2);
    let hearse = ready(&mut g, 0, catalog::honeymoon_hearse());
    let crew = [ready(&mut g, 0, catalog::ornithopter()), ready(&mut g, 0, catalog::ornithopter())];
    assert!(activate(&mut g, hearse, 0, &[]));
    assert_eq!(pt(&g, hearse), (5, 5));
    assert!(crew.iter().all(|&c| g.battlefield_find(c).unwrap().tapped));
    let express = ready(&mut g, 0, catalog::capenna_express());
    assert!(!activate(&mut g, express, 0, &[]), "no Treasure");
}

#[test]
fn u_s_s_voyager_beams_down_two_lands() {
    let mut g = pod(2);
    enters(&mut g, catalog::uss_voyager_lone_wanderer());
    let lands: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Island").collect();
    assert!(lands.len() == 2 && lands.iter().all(|c| c.tapped));
}

/// CR 603.4 — "when this enters, if it was kicked / if you cast it, …" is checked as the event happens: an unkicked
/// or uncast permanent puts no trigger on the stack at all.
#[test]
fn cr_603_4_an_unmet_if_puts_no_enters_trigger_on_the_stack() {
    let stacked = |def: CardDefinition, kick: bool| {
        let name = def.name;
        let mut g = pod(2);
        ready(&mut g, 1, catalog::ornithopter());
        let card_id = hand(&mut g, 0, def);
        flood(&mut g, 0);
        let (target, additional_targets, mode, x_value) = (None, vec![], None, None);
        g.perform_action(if kick {
            GameAction::CastSpellKicked { card_id, target, additional_targets, mode, x_value }
        } else {
            GameAction::CastSpell { card_id, target, additional_targets, mode, x_value }
        })
        .expect(name);
        while !on_board(&g, card_id) {
            g.perform_action(GameAction::PassPriority).expect(name);
        }
        g.stack.len()
    };
    for def in [
        catalog::torch_slinger(),
        catalog::heartstabber_mosquito(),
        catalog::josu_vess_lich_knight(),
        catalog::phyrexian_warhorse(),
        catalog::caligo_skin_witch(),
    ] {
        assert_eq!([false, true].map(|k| stacked(def.clone(), k)), [0, 1], "{}", def.name);
    }
    for def in [catalog::zacama_primal_calamity(), catalog::yathan_roadwatcher(), catalog::coal_stoker()] {
        assert_eq!(stacked(def.clone(), false), 1, "{} was cast", def.name);
        let mut g = pod(2);
        g.move_card_to_battlefield_for_test(0, def.clone());
        assert!(g.stack.is_empty(), "{} wasn't cast", def.name);
    }
}

/// Pod 32927 4 seats game 891: every bot bid 20 on Menacing Ogre and the table died together (CR 104.4a). A bid is a life
/// payment for its controller and buys the other seats nothing.
#[test]
fn a_menacing_ogre_bid_is_priced_as_life() {
    use crabomination::decision::{AmountKind, Decision};
    let mut g = pod(3);
    for p in &mut g.players {
        p.wants_ui = true;
    }
    let ogre = hand(&mut g, 0, catalog::menacing_ogre());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: ogre,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    let mut kinds = Vec::new();
    while kinds.len() < 3 {
        match g.pending_decision.as_ref().map(|p| p.decision.clone()) {
            Some(Decision::ChooseAmount { kind, .. }) => {
                kinds.push(kind);
                g.submit_decision(DecisionAnswer::Amount(0)).unwrap();
            }
            _ => {
                g.perform_action(GameAction::PassPriority).unwrap();
            }
        }
    }
    let nothing = AmountKind::Cost { free: 0 };
    assert_eq!(kinds, [AmountKind::Life, nothing, nothing]);
}

/// The same class: Mages' Contest's raise is a life payment too, not a free number a bot answers with its whole total.
#[test]
fn a_mages_contest_raise_is_priced_as_life() {
    use crabomination::decision::{AmountKind, Decision};
    let mut g = pod(2);
    g.players[1].wants_ui = true;
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let cast = |card_id, target| GameAction::CastSpell {
        card_id,
        target: Some(target),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(cast(bolt, Target::Player(0))).unwrap();
    let contest = hand(&mut g, 0, catalog::mages_contest());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(cast(contest, perm(bolt))).unwrap();
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let ask = g.pending_decision.as_ref().unwrap().decision.clone();
    assert!(matches!(ask, Decision::ChooseAmount { kind: AmountKind::Life, .. }), "{ask:?}");
}
