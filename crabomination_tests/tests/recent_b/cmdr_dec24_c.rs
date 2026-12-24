//! The two-hundred-fourteenth Commander run: mana abilities that do something
//! before the mana, damage that can't be moved, and admitted approximations.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn person(n: usize) -> GameState {
    let mut g = pod(n);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    g
}

fn tap(g: &mut GameState, id: CardId) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .unwrap();
}

/// CR 605.1a / 605.3b — an ability that reveals cards for mana is a mana ability
/// (the 2004 and 2008 rulings say so): no stack, and it pays for a spell under way.
#[test]
fn cr_605_1a_revealing_for_mana_is_a_mana_ability() {
    let mut g = pod(2);
    let worker = ready(&mut g, 0, catalog::metalworker());
    hand(&mut g, 0, catalog::ornithopter());
    let ring = hand(&mut g, 0, catalog::sol_ring());
    tap(&mut g, worker);
    assert!(g.stack.is_empty());
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 4);

    // The auto-payer finds it.
    g.players[0].mana_pool.empty();
    g.battlefield_find_mut(worker).unwrap().tapped = false;
    let act = GameAction::CastSpell { card_id: ring, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    assert!(tapped(&g, worker));
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1, "one Ornithopter left to reveal: {{C}}{{C}}, one spent");
}

/// "Any number": a person tapping it by hand says which.
#[test]
fn a_person_picks_what_metalworker_reveals() {
    let mut g = person(2);
    let worker = ready(&mut g, 0, catalog::metalworker());
    let thopter = hand(&mut g, 0, catalog::ornithopter());
    hand(&mut g, 0, catalog::sol_ring());
    tap(&mut g, worker);
    let asked = g.pending_decision.as_ref().map(|p| p.decision.clone());
    assert!(matches!(asked, Some(Decision::ChooseCards { ref candidates, min: 0, .. }) if candidates.len() == 2), "{asked:?}");
    g.submit_decision(DecisionAnswer::Cards(vec![thopter])).unwrap();
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 2);
}

/// Rosheen's mana is still spent only on costs with {X}.
#[test]
fn rosheen_reveals_x_cards_for_x_costs() {
    let mut g = pod(2);
    let rosheen = ready(&mut g, 0, catalog::rosheen_roaring_prophet());
    hand(&mut g, 0, catalog::lava_burst());
    let thopter = hand(&mut g, 0, catalog::sol_ring());
    tap(&mut g, rosheen);
    assert!(g.stack.is_empty());
    assert_eq!(g.players[0].mana_pool.restricted_breakdown().iter().map(|m| m.1).sum::<u32>(), 2);
    let act = GameAction::CastSpell { card_id: thopter, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(act).is_err(), "Sol Ring has no {{X}}");
}

/// CR 605.1a — "each player adds {B}{R}{G}" is a mana ability too.
#[test]
fn cr_605_1a_yurlok_adds_mana_without_the_stack() {
    let mut g = pod(3);
    let yurlok = ready(&mut g, 0, catalog::yurlok_of_scorch_thrash());
    g.players[0].mana_pool.add_colorless(1);
    tap(&mut g, yurlok);
    assert!(g.stack.is_empty());
    for seat in 0..3 {
        assert_eq!(g.players[seat].mana_pool.total(), 3, "seat {seat}");
    }
}

fn redirect_to(g: &mut GameState, from: CardId, to: CardId) {
    g.turn.turn_damage_redirect.push((from, crabomination::game::effects::EntityRef::Permanent(to)));
}

fn shield(g: &mut GameState, id: CardId, n: i32) {
    let shield = Effect::PreventNextDamage { target: Selector::Target(0), amount: Value::Const(n) };
    g.resolve_effect(&shield, &EffectContext::for_ability(id, 1, Some(perm(id)))).unwrap();
}

/// Lava Burst to a creature: "can't be prevented or dealt instead to another
/// permanent or player" (CR 614.9). A Shock beside it is moved.
#[test]
fn lava_burst_cant_be_dealt_to_something_else() {
    for (burst, dead) in [(true, true), (false, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let wall = ready(&mut g, 1, catalog::wall_of_stone());
        redirect_to(&mut g, bear, wall);
        g.players[0].mana_pool.empty();
        if burst {
            let id = hand(&mut g, 0, catalog::lava_burst());
            assert!(cast_x(&mut g, id, &[perm(bear)], Some(2), None));
        } else {
            cast(&mut g, catalog::shock(), &[perm(bear)]);
        }
        assert_eq!(on_board(&g, bear), !dead, "Lava Burst: {burst}");
        assert_eq!(g.battlefield_find(wall).unwrap().damage, if dead { 0 } else { 2 });
    }
}

/// Whippoorwill's second sentence was never there: damage to its target, in
/// combat or out, is neither prevented nor moved for the turn; the next turn it is.
#[test]
fn whippoorwill_marks_a_creature_whose_damage_stands() {
    for (marked, in_combat) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut g = pod(2);
        let bird = ready(&mut g, 0, catalog::whippoorwill());
        let bear = ready(&mut g, 0, catalog::hill_giant());
        let ox = ready(&mut g, 1, catalog::grizzly_bears());
        let wall = ready(&mut g, 1, catalog::wall_of_stone());
        if marked {
            assert!(activate(&mut g, bird, 0, &[perm(ox)]));
        }
        g.players[0].mana_pool.empty();
        shield(&mut g, ox, 1);
        redirect_to(&mut g, ox, wall);
        if in_combat {
            assert!(attack(&mut g, bear, 1) && block(&mut g, &[(ox, bear)]));
            combat(&mut g);
        } else {
            cast(&mut g, catalog::shock(), &[perm(ox)]);
        }
        assert_eq!(on_board(&g, ox), !marked, "marked {marked}, combat {in_combat}");
        assert_eq!(exiled(&g, ox), marked);
    }
}

/// CR 509.1c — Talruum Piper lures fliers only.
#[test]
fn talruum_piper_lures_only_fliers() {
    let mut g = pod(2);
    let piper = ready(&mut g, 0, catalog::talruum_piper());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let air = ready(&mut g, 1, catalog::air_elemental());
    let ox = ready(&mut g, 0, catalog::hill_giant());
    assert!(attack_all(&mut g, &[(piper, 1), (ox, 1)]));
    g.step = TurnStep::DeclareBlockers;
    let blocks = |g: &GameState, pairs: Vec<(CardId, CardId)>| {
        let mut g = g.clone();
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareBlockers(pairs)).is_ok()
    };
    assert!(!blocks(&g, vec![]), "the Air Elemental must");
    assert!(!blocks(&g, vec![(air, ox)]));
    assert!(blocks(&g, vec![(air, piper)]), "the Bears need not");
    assert!(blocks(&g, vec![(air, piper), (bear, ox)]));
}

/// CR 122.1b — an exalted counter can be proliferated and removed; each is one instance.
#[test]
fn cr_122_1b_exalted_counters_are_counters() {
    let mut g = pod(2);
    let djinn = ready(&mut g, 0, catalog::emissary_of_soulfire());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].energy = 2;
    assert!(activate(&mut g, djinn, 0, &[perm(bear)]));
    assert_eq!(count(&g, bear, CounterType::Exalted), 1);
    resolve(&mut g, &Effect::Proliferate, djinn, 0);
    assert_eq!(count(&g, bear, CounterType::Exalted), 2);
    let mut lone = g.clone();
    assert!(attack(&mut lone, bear, 1));
    assert_eq!(pt(&lone, bear), (4, 4));
    let take = Effect::RemoveAllCounters { what: Selector::This };
    resolve(&mut g, &take, bear, 0);
    assert!(attack(&mut g, bear, 1));
    assert_eq!(pt(&g, bear), (2, 2));
}

/// CR 601.2c — Command the Dreadhorde names its cards as it's cast: one gone in
/// response costs no life. Headless, it stops at five life.
#[test]
fn cr_601_2c_command_the_dreadhorde_targets() {
    let mut g = pod(3);
    let mine = bury(&mut g, 0, catalog::craw_wurm());
    let theirs = bury(&mut g, 2, catalog::serra_angel());
    flood(&mut g, 0);
    let id = hand(&mut g, 0, catalog::command_the_dreadhorde());
    let act = GameAction::CastSpell { card_id: id, target: Some(perm(mine)), additional_targets: vec![perm(theirs)], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    let gone = g.players[2].graveyard.iter().position(|c| c.id == theirs).unwrap();
    let card = g.players[2].graveyard.remove(gone);
    g.exile.push(card);
    drain_stack(&mut g);
    assert!(on_board(&g, mine) && exiled(&g, theirs));
    assert_eq!(life(&g, 0), 14);

    let effect = catalog::command_the_dreadhorde().effect;
    let mut g = pod(3);
    let six = bury(&mut g, 1, catalog::craw_wurm());
    let five = bury(&mut g, 2, catalog::serra_angel());
    let two = bury(&mut g, 0, catalog::grizzly_bears());
    g.players[0].life = 13;
    let (first, rest) = g.auto_targets_for_effect_all_slots_kicked(&effect, 0, None, false, None);
    assert_eq!((first, rest), (Some(perm(six)), vec![perm(two)]), "not the {five:?}: 6 + 2 leaves five");
}

/// CR 603.3d — Uldaros Theorix targets one nonland card of each type as he enters.
#[test]
fn uldaros_theorix_targets_a_card_of_each_type() {
    let mut g = pod(2);
    let bears = bury(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 0, catalog::hill_giant());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    let id = hand(&mut g, 0, catalog::uldaros_theorix());
    let act = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    while !on_board(&g, id) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1, "the trigger waits, its targets named");
    let at = g.players[0].graveyard.iter().position(|c| c.id == bolt).unwrap();
    g.players[0].graveyard.remove(at);
    drain_stack(&mut g);
    assert_eq!(g.exile.len(), 1, "one creature card, and nothing for the Bolt that left");
    let _ = bears;
}

/// CR 601.2d — a person dividing three damage of prevention names three targets
/// at the most.
#[test]
fn cr_601_2d_pollen_remedy_asks_for_no_more_targets_than_it_shares() {
    let mut g = person(2);
    let bears: Vec<CardId> = (0..5).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    flood(&mut g, 0);
    let id = hand(&mut g, 0, catalog::pollen_remedy());
    let act = GameAction::CastSpell { card_id: id, target: Some(perm(bears[0])), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    let mut asked = 0;
    while matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::ChooseTarget { .. })) {
        asked += 1;
        g.submit_decision(DecisionAnswer::Target(perm(bears[asked]))).unwrap();
    }
    assert_eq!(asked, 2, "the second and the third");
}

/// CR 122.1 — "for each counter removed this way" counts every keyword counter.
#[test]
fn cr_122_1_every_keyword_counter_removed_is_counted() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let c = g.battlefield_find_mut(bear).unwrap();
    c.add_counters(CounterType::PlusOnePlusOne, 1);
    c.keyword_counters.insert(crabomination::card::Keyword::Flying, 2);
    let e = Effect::RemoveAllCountersDiscountNextSpell { what: Selector::Target(0) };
    g.resolve_effect(&e, &EffectContext::for_ability(bear, 0, Some(perm(bear)))).unwrap();
    assert_eq!(g.players[0].pending_spell_discounts.last().map(|d| d.0), Some(3));
}

/// CR 605.1a — the snow taplands printed "Add {U} or {B}" behind a mode, which no
/// payment could tap for.
#[test]
fn cr_605_1a_snow_taplands_pay_for_spells() {
    let mut g = pod(2);
    for f in [catalog::frost_marsh, catalog::boreal_shelf, catalog::arctic_flats, catalog::highland_weald] {
        ready(&mut g, 0, f());
    }
    g.players[0].mana_pool.empty();
    let id = hand(&mut g, 0, catalog::hill_giant());
    let act = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    assert!(g.players[0].mana_pool.is_empty());
}

/// CR 107.3 — the payer sizes a storage land's X to what is short, and pays its {1}
/// out of it.
#[test]
fn a_storage_land_pays_for_the_shortfall() {
    let mut g = pod(2);
    let reef = ready(&mut g, 0, catalog::dreadship_reef());
    g.battlefield_find_mut(reef).unwrap().add_counters(CounterType::Storage, 6);
    ready(&mut g, 0, catalog::swamp());
    g.players[0].mana_pool.empty();
    let wurm = hand(&mut g, 0, catalog::air_elemental());
    let act = GameAction::CastSpell { card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    assert!(g.players[0].mana_pool.is_empty());
    assert_eq!(count(&g, reef, CounterType::Storage), 1, "{{3}}{{U}}{{U}}: the Swamp opens it, five counters pay");
}

/// CR 701.61 / 602.2b — foraging is a cost: with nothing to forage the ability
/// can't be activated, and Camellia's forage isn't undone by a response.
#[test]
fn cr_602_2b_forage_is_an_activation_cost() {
    let mut g = pod(2);
    let camellia = ready(&mut g, 0, catalog::camellia_the_seedmiser());
    let squirrel = ready(&mut g, 0, catalog::thornvault_forager());
    assert!(!activate(&mut g, camellia, 0, &[]), "nothing to forage");
    assert!(!activate(&mut g, squirrel, 1, &[]));
    assert!(!tapped(&g, squirrel));
    for _ in 0..3 {
        bury(&mut g, 0, catalog::island());
    }
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: camellia, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .unwrap();
    assert!(g.players[0].graveyard.is_empty() && g.stack.len() == 1, "paid before it resolves");
    drain_stack(&mut g);
    assert_eq!(count(&g, squirrel, CounterType::PlusOnePlusOne), 1);
}

/// Creature cards in a graveyard, in a hand and on the stack are 3 bigger beside
/// The Muckslinger Gang; the same card on the battlefield follows its other line.
#[test]
fn the_muckslinger_gang_grows_cards_off_the_battlefield() {
    let grown = |with: bool| {
        let mut g = pod(2);
        if with {
            ready(&mut g, 0, catalog::the_muckslinger_gang());
        }
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        let theirs = bury(&mut g, 1, catalog::grizzly_bears());
        let mut power = |id: CardId| {
            let of = Value::PowerOf(std::sync::Arc::new(Selector::ExactObjects(vec![id])));
            let before = life(&g, 0);
            resolve(&mut g, &Effect::GainLife { who: Selector::You, amount: of }, id, 0);
            life(&g, 0) - before
        };
        (power(bear), power(theirs))
    };
    assert_eq!(grown(false), (2, 2));
    assert_eq!(grown(true), (5, 2));
}

/// Nick Fury — "if it's a double-faced card, you may transform it."
#[test]
fn nick_fury_may_transform_the_hero_he_finds() {
    for (say, name) in [(true, "Amazing Spider-Man"), (false, "Peter Parker")] {
        let mut g = pod(2);
        let fury = ready(&mut g, 0, catalog::nick_fury_agent_of_shield());
        let hero = on_top(&mut g, 0, catalog::peter_parker());
        script(&mut g, [DecisionAnswer::Cards(vec![hero]), DecisionAnswer::Bool(say)]);
        assert!(activate(&mut g, fury, 0, &[]));
        assert_eq!(g.battlefield_find(hero).unwrap().definition.name, name);
    }
}
