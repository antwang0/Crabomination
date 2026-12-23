//! `decks::cmdr_dec23_h` — the last of the Commander-legal cards, and shipped cards their primitives finish.

use crabomination::card::{CardId, CardType, CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{GameState, drain_stack};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::mana::{Color, cost, generic, w};

use super::cmdr_kit::*;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn attack_two(attackers: usize) -> (GameState, Vec<CardId>) {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::raging_river());
    let ids = (0..attackers).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    (g, ids)
}

/// CR 509.1b — only flyers and the named bank's creatures may block; one that comes later is in neither.
#[test]
fn raging_river_parts_the_blockers() {
    let (mut g, atk) = attack_two(2);
    let left = ready(&mut g, 1, catalog::hill_giant());
    let right = ready(&mut g, 1, catalog::grizzly_bears());
    let bird = ready(&mut g, 1, catalog::serra_angel());
    script(
        &mut g,
        [DecisionAnswer::Cards(vec![left]), DecisionAnswer::Bool(true), DecisionAnswer::Bool(false)],
    );
    assert!(attack_all(&mut g, &[(atk[0], 1), (atk[1], 1)]));
    let late = ready(&mut g, 1, catalog::hill_giant());
    for (blocker, may) in
        [(left, [true, false]), (right, [false, true]), (bird, [true, true]), (late, [false, false])]
    {
        for i in 0..2 {
            assert_eq!(g.blocker_can_block_attacker(blocker, atk[i]), may[i], "{blocker:?} / {i}");
        }
    }
    combat(&mut g);
    assert!(g.computed_permanent(atk[0]).unwrap().keywords().is_empty(), "this combat only");
}

/// Each defending player divides their own creatures; a seat that isn't attacked is not asked.
#[test]
fn raging_river_in_a_pod_asks_each_defending_player() {
    let mut g = pod(4);
    ready(&mut g, 0, catalog::raging_river());
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::grizzly_bears());
    let one = ready(&mut g, 1, catalog::hill_giant());
    let two = ready(&mut g, 2, catalog::hill_giant());
    ready(&mut g, 3, catalog::hill_giant());
    script(
        &mut g,
        [
            DecisionAnswer::Cards(vec![one]),
            DecisionAnswer::Cards(vec![]),
            DecisionAnswer::Bool(true),
            DecisionAnswer::Bool(true),
        ],
    );
    assert!(attack_all(&mut g, &[(a, 1), (b, 2)]));
    assert!(g.blocker_can_block_attacker(one, a), "seat 1's left pile");
    assert!(!g.blocker_can_block_attacker(two, b), "seat 2 put it on the right");
}

/// Unasked seats still get a river: something it doesn't let block.
#[test]
fn raging_river_plays_itself_headless() {
    let (mut g, atk) = attack_two(1);
    let walls: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::hill_giant())).collect();
    assert!(attack(&mut g, atk[0], 1));
    let able = walls.iter().filter(|w| g.blocker_can_block_attacker(**w, atk[0])).count();
    assert_eq!(able, 1);
}

/// CR 613.1d / 613.1f / 613.4b — a creature and no planeswalker: no abilities, damage marked, dead at lethal.
#[test]
fn spark_rupture_makes_creatures_of_planeswalkers() {
    let mut g = pod(2);
    let walker = ready(&mut g, 1, catalog::jace_beleren());
    let loyalty = count(&g, walker, CounterType::Loyalty) as i32;
    assert!(loyalty > 0);
    let hand0 = g.players[0].hand.len();
    enters(&mut g, 0, catalog::spark_rupture());
    assert_eq!(g.players[0].hand.len(), hand0 + 1);
    let cp = g.computed_permanent(walker).unwrap();
    assert_eq!(cp.card_types(), &[CardType::Creature]);
    assert_eq!(pt(&g, walker), (loyalty, loyalty));
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let loyal = g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: walker,
        ability_index: 0,
        target: None,
        x_value: None,
    });
    assert!(loyal.is_err(), "it lost its loyalty abilities");
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    // Damage is marked, not taken off the loyalty.
    cast(&mut g, catalog::shock(), &[perm(walker)]);
    assert_eq!(count(&g, walker, CounterType::Loyalty) as i32, loyalty);
    cast(&mut g, catalog::lightning_bolt(), &[perm(walker)]);
    assert!(!on_board(&g, walker), "3 + 2 damage is lethal to a {loyalty}/{loyalty}");
}

#[test]
fn spark_rupture_lets_go_of_a_planeswalker_with_no_loyalty() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::spark_rupture());
    let walker = ready(&mut g, 1, catalog::jace_beleren());
    g.battlefield_find_mut(walker).unwrap().counters.remove(&CounterType::Loyalty);
    g.check_state_based_actions();
    assert!(!on_board(&g, walker), "CR 704.5i");
}

/// CR 609.4b — white pays for anything, anything else only for the generic part. CR 613.1e off the battlefield.
#[test]
fn celestial_dawn_bleaches_cards_and_mana() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let theirs = ready(&mut g, 1, catalog::forest());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let held = hand(&mut g, 0, catalog::hill_giant());
    let theirs_held = hand(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 0, catalog::celestial_dawn());
    let land = |g: &GameState, id| g.computed_permanent(id).unwrap().subtypes().land_types.clone();
    assert_eq!(land(&g, forest).to_vec(), [LandType::Plains]);
    assert_eq!(land(&g, theirs).to_vec(), [LandType::Forest]);
    for (id, want) in [(bears, Color::White), (held, Color::White), (theirs_held, Color::Red)] {
        assert_eq!(g.card_colors_anywhere(id), [want]);
    }
    // {3}{R} out of white mana, and not out of red.
    for (mana, ok) in [([Color::White, Color::Green], true), ([Color::Red, Color::Green], false)] {
        let mut g = g.clone();
        g.players[0].mana_pool.add(mana[0], 1);
        g.players[0].mana_pool.add(mana[1], 3);
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: held,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        // The Forest is a Plains and would pay the red by itself.
        assert!(cast.is_ok());
        assert_eq!(tapped(&g, forest), !ok, "{mana:?}");
    }
}

/// CR 602.2b — the host's mana cost, colours and all, from its controller alone.
#[test]
fn merseine_is_bought_off_with_the_hosts_mana_cost() {
    let mut g = pod(3);
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let net = cast(&mut g, catalog::merseine(), &[perm(bears)]);
    assert_eq!(count(&g, net, CounterType::Net), 3);
    g.battlefield_find_mut(bears).unwrap().tapped = true;
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, bears));
    let try_it = |g: &mut GameState, seat: usize, colors: &[Color]| {
        for p in &mut g.players {
            p.mana_pool.empty();
        }
        for c in colors {
            g.players[seat].mana_pool.add(*c, 1);
        }
        g.priority.player_with_priority = seat;
        let ok = g
            .perform_action(GameAction::ActivateAbility {
                card_id: net,
                ability_index: 0,
                target: None,
                additional_targets: vec![],
                x_value: None,
                mode: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    use Color::{Green, Red};
    assert!(!try_it(&mut g, 0, &[Green, Green]), "the Aura's controller may not");
    assert!(!try_it(&mut g, 1, &[Red, Red]), "{{1}}{{G}}");
    for left in [2, 1, 0] {
        assert!(try_it(&mut g, 1, &[Green, Red]));
        assert_eq!(count(&g, net, CounterType::Net), left);
    }
    until(&mut g, 2, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, bears));
}

/// "For each additional {1}{G} you paid, .. you gain 1 life": the green payments are counted.
#[test]
fn primitive_justice_pays_per_artifact() {
    for (reds, greens) in [(1, 0), (2, 1), (1, 2)] {
        let mut g = pod(2);
        let rings: Vec<_> = (0..4).map(|_| ready(&mut g, 1, catalog::sol_ring())).collect();
        let id = hand(&mut g, 0, catalog::primitive_justice());
        let times = reds + greens - 1;
        g.players[0].mana_pool.add(Color::Red, reds);
        g.players[0].mana_pool.add(Color::Green, greens);
        g.players[0].mana_pool.add(Color::White, 1 + times);
        let before = life(&g, 0);
        g.perform_action(GameAction::CastSpellSquad {
            card_id: id,
            times,
            target: Some(perm(rings[0])),
            additional_targets: rings[1..=times as usize].iter().map(|r| perm(*r)).collect(),
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        let left = rings.iter().filter(|r| on_board(&g, **r)).count();
        assert_eq!((left, life(&g, 0) - before), (3 - times as usize, greens as i32), "{reds} / {greens}");
    }
}

#[test]
fn bat_colony_counts_cave_mana() {
    let mut g = pod(2);
    for def in [catalog::hidden_courtyard(), catalog::hidden_courtyard(), catalog::plains()] {
        ready(&mut g, 0, def);
    }
    let id = hand(&mut g, 0, catalog::bat_colony());
    g.auto_tap_for_cost(0, &cost(&[generic(2), w()]));
    assert_eq!(g.players[0].mana_pool.cave_amount(), 2);
    assert!(cast_no_flood(&mut g, id));
    assert_eq!(named(&g, "Bat"), 2);
    ready(&mut g, 0, catalog::grizzly_bears());
    let cave = hand(&mut g, 0, catalog::hidden_courtyard());
    script(&mut g, []);
    g.perform_action(GameAction::PlayLand(cave)).unwrap();
    drain_stack(&mut g);
    let grown = g.battlefield.iter().filter(|c| c.counter_count(PLUS) == 1).count();
    assert_eq!(grown, 1);
}

fn cast_no_flood(g: &mut GameState, id: CardId) -> bool {
    let ok = g
        .perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

/// CR 701.19 — the rider goes with its own shield, and only once that shield is used.
#[test]
fn soldevi_sentry_pays_a_card_for_its_life() {
    let mut g = pod(3);
    let sentry = ready(&mut g, 0, catalog::soldevi_sentry());
    let before = cards(&g, 2);
    assert!(activate(&mut g, sentry, 0, &[Target::Player(2)]));
    assert_eq!(cards(&g, 2), before);
    script(&mut g, [yes()]);
    destroy(&mut g, sentry);
    drain_stack(&mut g);
    assert!(on_board(&g, sentry) && tapped(&g, sentry));
    assert_eq!(cards(&g, 2), before + 1);
    destroy(&mut g, sentry);
    assert!(!on_board(&g, sentry));
}

/// CR 611.2b — "for as long as this creature remains on the battlefield", each defending player in turn.
#[test]
fn stromgald_spy_opens_a_hand() {
    let mut g = pod(3);
    let spy = ready(&mut g, 0, catalog::stromgald_spy());
    let before = life(&g, 1);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, spy, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), before, "no combat damage this turn");
    assert!(g.hand_visible_to(0, 1) && g.hand_visible_to(2, 1), "revealed to everyone");
    assert!(!g.hand_visible_to(0, 2));
    destroy(&mut g, spy);
    assert!(!g.hand_visible_to(0, 1));
}

/// CR 510.1b — all of it to one creature, or to the player; blocked, neither.
#[test]
fn cunning_giant_hits_a_bystander() {
    for (assigned, blocked) in [(None, false), (Some([1, 3]), false), (None, true)] {
        let mut g = pod(2);
        let giant = ready(&mut g, 0, catalog::cunning_giant());
        let small = ready(&mut g, 1, catalog::grizzly_bears());
        let big = ready(&mut g, 1, catalog::hill_giant());
        let before = life(&g, 1);
        if let Some([a, b]) = assigned {
            script(&mut g, [DecisionAnswer::CombatDamageAssignment(vec![(small, a), (big, b)])]);
        }
        assert!(attack(&mut g, giant, 1));
        if blocked {
            assert!(block(&mut g, &[(small, giant)]));
        }
        combat(&mut g);
        assert_eq!(on_board(&g, small), !blocked);
        assert_eq!(on_board(&g, big), assigned.is_none());
        assert_eq!(before - life(&g, 1), if assigned.is_some() || blocked { 0 } else { 4 });
    }
}

/// The last upkeep's own turn counts, and so does the opponent's; the turn before it does not.
#[test]
fn wiitigo_remembers_its_fights() {
    let mut g = pod(2);
    let wiitigo = enters(&mut g, 0, catalog::wiitigo());
    assert_eq!(count(&g, wiitigo, PLUS), 6);
    let raider = ready(&mut g, 1, catalog::llanowar_elves());
    until(&mut g, 1, TurnStep::PreCombatMain);
    g.battlefield_find_mut(raider).unwrap().summoning_sick = false;
    assert!(attack(&mut g, raider, 0));
    assert!(block(&mut g, &[(wiitigo, raider)]));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(count(&g, wiitigo, PLUS), 7, "it blocked since your last upkeep");
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(count(&g, wiitigo, PLUS), 6, "and hasn't since");
}

#[test]
fn shape_of_the_wiitigo_counts_attacks_made_before_it() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bears, 1));
    combat(&mut g);
    cast(&mut g, catalog::shape_of_the_wiitigo(), &[perm(bears)]);
    assert_eq!(count(&g, bears, PLUS), 6);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(count(&g, bears, PLUS), 7);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(count(&g, bears, PLUS), 6);
}

/// CR 400.7a — the spell's gained trigger is the permanent's; flash for Dinosaurs only, this turn only.
#[test]
fn cherished_hatchling_calls_the_herd() {
    let mut g = pod(2);
    let hatchling = ready(&mut g, 0, catalog::cherished_hatchling());
    let prey = ready(&mut g, 1, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::PreCombatMain);
    destroy(&mut g, hatchling);
    drain_stack(&mut g);
    let bears = hand(&mut g, 0, catalog::grizzly_bears());
    assert!(!cast_x(&mut g, bears, &[], None, None), "no Dinosaur");
    let dino = hand(&mut g, 0, catalog::colossal_dreadmaw());
    script(&mut g, [yes()]);
    assert!(cast_x(&mut g, dino, &[], None, None));
    assert!(on_board(&g, dino) && !on_board(&g, prey), "it fought");
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    let late = hand(&mut g, 0, catalog::colossal_dreadmaw());
    assert!(!cast_x(&mut g, late, &[], None, None));
}

/// CR 702.167c / 707.2 — a fresh choice at each attachment, the printed card, for as long as it stays attached.
#[test]
fn dinosaur_headdress_wears_a_crafted_creature() {
    let mut g = pod(2);
    let axe = ready(&mut g, 0, catalog::paleontologists_pick_axe());
    let host = ready(&mut g, 0, catalog::llanowar_elves());
    let other = ready(&mut g, 0, catalog::grizzly_bears());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    let giant = bury(&mut g, 0, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Target(perm(host)), DecisionAnswer::Cards(vec![angel])]);
    assert!(activate(&mut g, axe, 0, &[]));
    assert!(exiled(&g, angel) && exiled(&g, giant));
    let name = |g: &GameState, id| g.battlefield_find(id).unwrap().definition.name;
    assert_eq!((name(&g, axe), name(&g, host)), ("Dinosaur Headdress", "Serra Angel"));
    script(&mut g, [DecisionAnswer::Cards(vec![giant])]);
    flood(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: axe, target: other }).unwrap();
    drain_stack(&mut g);
    assert_eq!((name(&g, host), name(&g, other)), ("Llanowar Elves", "Hill Giant"));
    destroy(&mut g, axe);
    assert_eq!(name(&g, other), "Grizzly Bears");
}

/// The target is drawn as the ability goes on the stack, among every opponent's creatures; none is nobody's.
#[test]
fn a_target_chosen_at_random_is_nobodys_choice() {
    let mut hit = std::collections::BTreeSet::new();
    for seed in 0..24 {
        let mut g = pod(3);
        g.rng.reseed(seed);
        let theirs: Vec<_> = [1, 1, 2].iter().map(|s| ready(&mut g, *s, catalog::grizzly_bears())).collect();
        ready(&mut g, 0, catalog::grizzly_bears());
        enters(&mut g, 0, catalog::scab_clan_giant());
        let dead: Vec<usize> = (0..3).filter(|&i| !on_board(&g, theirs[i])).collect();
        assert_eq!(dead.len(), 1);
        hit.insert(dead[0]);
    }
    assert_eq!(hit.len(), 3);
}

#[test]
fn lithomancers_focus_stops_the_colorless() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::lithomancers_focus(), &[perm(bears)]);
    let golem = ready(&mut g, 1, catalog::relic_golem());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    for (source, dealt) in [(golem, 0), (giant, 1)] {
        resolve(
            &mut g,
            &crabomination::effect::Effect::DealDamage {
                to: crabomination::effect::Selector::ExactObjects(vec![bears]),
                amount: crabomination::effect::Value::ONE,
            },
            source,
            1,
        );
        assert_eq!(g.battlefield_find(bears).unwrap().damage, dealt);
    }
}

/// "The color of its controller's choice": not the activator's.
#[test]
fn wishmonger_asks_the_creatures_controller() {
    let mut g = pod(2);
    let monger = ready(&mut g, 0, catalog::wishmonger());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[1].wants_ui = true;
    g.players[1].manual_mana = true;
    flood(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: monger,
        ability_index: 0,
        target: Some(perm(theirs)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let ask = g.pending_decision.as_ref().unwrap();
    assert_eq!(ask.acting_player(), 1);
    assert!(matches!(ask.decision, crabomination::decision::Decision::ChooseColor { .. }), "{:?}", ask.decision);
    g.submit_decision(DecisionAnswer::Color(Color::Blue)).unwrap();
    assert!(has(&g, theirs, Keyword::Protection(Color::Blue)));
}

/// "Target Aura attached to a land."
#[test]
fn pyramids_takes_land_auras_only() {
    let mut g = pod(2);
    let pyramids = ready(&mut g, 0, catalog::pyramids());
    let land = ready(&mut g, 1, catalog::forest());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let on_land = cast(&mut g, catalog::wild_growth(), &[perm(land)]);
    let on_bears = cast(&mut g, catalog::holy_strength(), &[perm(bears)]);
    assert!(!activate_x(&mut g, pyramids, 0, &[perm(on_bears)], None, Some(0)));
    assert!(activate_x(&mut g, pyramids, 0, &[perm(on_land)], None, Some(0)));
    assert!(on_board(&g, on_bears) && !on_board(&g, on_land));
}

/// CR 601.2f / 601.2h — multikicker, squad and replicate are part of the spell's total cost, and so of the mana spent.
#[test]
fn cr_601_2h_repeated_costs_are_mana_spent_on_the_spell() {
    use crabomination::game::types::StackItem;
    let spent = |g: &GameState| match g.stack.iter().next().unwrap() {
        StackItem::Spell { mana_spent, converged_value, .. } => (*mana_spent, *converged_value),
        other => panic!("{other:?}"),
    };
    let floating = |g: &mut GameState, colors: &[Color]| colors.iter().for_each(|c| g.players[0].mana_pool.add(*c, 1));
    use Color::{Blue, Green, Red, White};

    let mut g = pod(2);
    let chalice = hand(&mut g, 0, catalog::everflowing_chalice());
    floating(&mut g, &[White, Blue, Red, Green]);
    g.perform_action(GameAction::CastSpellMultikicked {
        card_id: chalice,
        times: 2,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    assert_eq!(spent(&g), (4, 4));

    let mut g = pod(2);
    let trains = hand(&mut g, 0, catalog::train_of_thought());
    floating(&mut g, &[White, Blue, Blue, Red]);
    g.perform_action(GameAction::CastSpellReplicate {
        card_id: trains,
        times: 1,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    assert_eq!(spent(&g).0, 4);
}

/// CR 601.2c / 109.2 / 205.4e — what isn't offered isn't taken, "any target" is no graveyard card, and a legendary
/// sorcery that can't be cast asks nothing. (`meta_sweep nextslot`.)
#[test]
fn cr_601_2c_only_an_offered_target_is_taken() {
    let begin = |g: &mut GameState, def, first| {
        let id = hand(g, 0, def);
        flood(g, 0);
        g.players[0].wants_ui = true;
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(first),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
    };
    let mut g = pod(2);
    let dead = bury(&mut g, 0, catalog::grizzly_bears());
    let other = bury(&mut g, 0, catalog::llanowar_elves());
    begin(&mut g, catalog::morgue_burst(), perm(dead)).unwrap();
    assert!(g.submit_decision(DecisionAnswer::Target(perm(other))).is_err());
    assert!(g.pending_decision.is_some(), "still asked");
    g.submit_decision(DecisionAnswer::Target(Target::Player(1))).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 18);

    let mut g = pod(2);
    let dead = bury(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::hill_giant());
    assert!(begin(&mut g, catalog::yawgmoths_vile_offering(), perm(dead)).is_err());
    assert!(g.pending_decision.is_none());
}

/// CR 601.2c / 601.2f — a later target whose own tax can't be paid isn't offered to a person.
#[test]
fn cr_601_2f_an_unaffordable_target_is_not_offered() {
    for (extra, offered) in [(0, false), (3, true)] {
        let mut g = pod(2);
        let bears = ready(&mut g, 1, catalog::grizzly_bears());
        let elves = ready(&mut g, 1, catalog::llanowar_elves());
        let regent = ready(&mut g, 1, catalog::icefall_regent());
        let spell = hand(&mut g, 0, catalog::electrolyze());
        g.players[0].wants_ui = true;
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.players[0].mana_pool.add(Color::Red, 1);
        g.players[0].mana_pool.add(Color::Red, 1 + extra);
        g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(perm(bears)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        let crabomination::decision::Decision::ChooseTarget { legal, .. } =
            &g.pending_decision.as_ref().unwrap().decision
        else {
            panic!("a second target is asked for");
        };
        assert!(legal.contains(&perm(elves)));
        assert_eq!(legal.contains(&perm(regent)), offered, "{extra} spare mana");
    }
}
