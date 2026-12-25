//! The two-hundred-twenty-sixth run, sixteenth part: land retypers feeding each
//! other, cost floors, named locks, and Equipment that comes with strings.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn cast_plain(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn ready(g: &mut GameState, p: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(p, def);
    g.clear_sickness(id);
    id
}

fn land_types(g: &GameState, id: CardId) -> Vec<LandType> {
    g.computed_permanent(id).unwrap().subtypes().land_types.clone()
}

/// Cast `def` for `p` with exactly `n` colorless mana; whether it went through.
fn with_colorless(g: &mut GameState, p: usize, def: CardDefinition, n: u32) -> bool {
    let id = g.add_card_to_hand(p, def);
    g.active_player_idx = p;
    g.priority.player_with_priority = p;
    g.players[p].mana_pool.empty();
    g.players[p].mana_pool.add_colorless(n);
    let ok = g.perform_action(cast_plain(id, None)).is_ok();
    drain_stack(g);
    ok
}

/// CR 613.8 — Conversion ("all Mountains are Plains") depends on Blood Moon:
/// nonbasic lands end up Plains in either order.
#[test]
fn cr_613_8_conversion_and_blood_moon() {
    for moon_first in [true, false] {
        let mut g = game(2);
        let tundra = g.add_card_to_battlefield(1, catalog::tundra());
        let mountain = g.add_card_to_battlefield(1, catalog::mountain());
        let forest = g.add_card_to_battlefield(1, catalog::forest());
        let mut order = [catalog::blood_moon(), catalog::conversion()];
        if !moon_first {
            order.reverse();
        }
        for d in order {
            g.add_card_to_battlefield(0, d);
        }
        assert_eq!(land_types(&g, mountain), [LandType::Plains]);
        assert_eq!(land_types(&g, tundra), [LandType::Plains], "moon first: {moon_first}");
        assert_eq!(land_types(&g, forest), [LandType::Forest]);
    }
}

/// CR 305.7 / 613.1e — Celestial Dawn: its controller's lands are Plains, their
/// other permanents white.
#[test]
fn cr_305_7_celestial_dawn() {
    let mut g = game(2);
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::forest());
    g.add_card_to_battlefield(0, catalog::celestial_dawn());
    assert_eq!(land_types(&g, forest), [LandType::Plains]);
    assert_eq!(land_types(&g, theirs), [LandType::Forest]);
    let c = g.computed_permanent(bear).unwrap().colors;
    assert!(c.contains(&Color::White) && !c.contains(&Color::Green));
}

/// CR 601.2f — increases first, reductions next: a Sphere and a Thorn against
/// one Helm of Awakening on a two-drop noncreature.
#[test]
fn cr_601_2f_increases_then_reductions() {
    let mut g = game(2);
    for d in [catalog::sphere_of_resistance(), catalog::thorn_of_amethyst(), catalog::helm_of_awakening()] {
        g.add_card_to_battlefield(1, d);
    }
    assert!(!with_colorless(&mut g, 0, catalog::mind_stone(), 2));
    assert!(with_colorless(&mut g, 0, catalog::mind_stone(), 3));
    assert!(with_colorless(&mut g, 0, catalog::ornithopter(), 0), "one more, one less");
}

/// CR 118.7 / 602.2b — Training Grounds and Heartstone never take an activation
/// under one mana.
#[test]
fn cr_602_2b_reduced_activations_keep_one_mana() {
    let mut g = game(2);
    for d in [catalog::training_grounds(), catalog::heartstone()] {
        g.add_card_to_battlefield(0, d);
    }
    let mut pump = body("Pumper", 1, 1, vec![]);
    pump.activated_abilities = vec![crabomination::card::ActivatedAbility {
        mana_cost: crabomination::mana::cost(&[crabomination::mana::generic(3)]),
        effect: crabomination::effect::Effect::PumpPT {
            what: crabomination::effect::Selector::This,
            power: crabomination::effect::Value::ONE,
            toughness: crabomination::effect::Value::ONE,
            duration: crabomination::effect::Duration::EndOfTurn,
        },
        ..Default::default()
    }];
    let id = ready(&mut g, 0, pump);
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.empty();
    assert!(g.perform_action(ability(id, 0, None)).is_err());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(ability(id, 0, None)).expect("one mana");
    drain_stack(&mut g);
    assert_eq!(pt(&g, id), (2, 2));
}

/// CR 605.1a — Suppression Field taxes no mana ability.
#[test]
fn cr_605_1a_suppression_field() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::suppression_field());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let pinger = ready(&mut g, 0, catalog::prodigal_sorcerer());
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    g.perform_action(ability(elf, 0, None)).expect("mana");
    assert!(g.perform_action(ability(pinger, 0, Some(Target::Player(1)))).is_err(), "one green is not two");
}

/// CR 201.4 / 709.4 — Meddling Mage naming one half of a split card stops that
/// half and not the other.
#[test]
fn cr_201_4_meddling_mage_names_a_half() {
    let mut g = game(2);
    script(&mut g, vec![DecisionAnswer::NamedCard("Ice".into())]);
    play(&mut g, 1, catalog::meddling_mage(), None);
    let split = g.add_card_to_hand(0, catalog::fire_ice());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    g.perform_action(cast_plain(split, perm(bear))).expect("Fire is not Ice");
    let split = g.add_card_to_hand(0, catalog::fire_ice());
    let ice = GameAction::CastSplitRight { card_id: split, target: perm(bear), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(ice).is_err());
}

/// CR 702.16b-e — Runed Halo: the named creature's combat damage is prevented,
/// and the named spell can't target its controller.
#[test]
fn cr_702_16j_runed_halo() {
    let mut g = game(2);
    script(&mut g, vec![DecisionAnswer::NamedCard("Grizzly Bears".into())]);
    play(&mut g, 1, catalog::runed_halo(), None);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let life = g.players[1].life;
    attack(&mut g, &[bear, elf], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 1, "only the Elves");
}

/// CR 107.4 / 202.3 — zero is even: Void Winnower's opponents cast no Memnite.
#[test]
fn cr_202_3_void_winnower_zero_is_even() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::void_winnower());
    assert!(!with_colorless(&mut g, 0, catalog::memnite(), 5));
    assert!(with_colorless(&mut g, 0, catalog::bonesplitter(), 5), "mana value 1");
}

/// CR 101.2 — Gaddock Teeg: no noncreature spell of mana value 4 or more, nor
/// one with {X} whatever X is.
#[test]
fn cr_101_2_gaddock_teeg() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::gaddock_teeg());
    g.active_player_idx = 0;
    for (def, target, x, ok) in [
        (catalog::blaze(), Some(Target::Player(1)), Some(1), false),
        (catalog::wrath_of_god(), None, None, false),
        (catalog::serra_angel(), None, None, true),
        (catalog::divination(), None, None, true),
    ] {
        let name = def.name;
        let id = g.add_card_to_hand(0, def);
        seat(&mut g, 0);
        let cast = GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: x };
        assert_eq!(g.perform_action(cast).is_ok(), ok, "{name}");
        drain_stack(&mut g);
    }
}

/// CR 702.92a / 704.5f — Batterskull comes with a 4/4 Germ; moved to a Bear,
/// the Germ is 0/0 and dies.
#[test]
fn cr_702_92a_batterskull() {
    let mut g = game(2);
    let skull = play(&mut g, 0, catalog::batterskull(), None);
    let germ = g.battlefield.iter().find(|c| c.is_token).expect("a Germ").id;
    assert_eq!(pt(&g, germ), (4, 4));
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    seat(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: skull, target: bear }).expect("equip {5}");
    drain_stack(&mut g);
    assert!(!on_board(&g, germ));
    assert_eq!(pt(&g, bear), (6, 6));
}

/// CR 603.10c — Grafted Wargear leaving one creature for another sacrifices the
/// first; destroyed, it sacrifices its host.
#[test]
fn cr_603_10c_grafted_wargear() {
    let mut g = game(2);
    let gear = g.add_card_to_battlefield(0, catalog::grafted_wargear());
    let [a, b] = [0, 0].map(|p| g.add_card_to_battlefield(p, catalog::grizzly_bears()));
    for id in [a, b] {
        seat(&mut g, 0);
        g.perform_action(GameAction::Equip { equipment: gear, target: id }).expect("equip {0}");
        drain_stack(&mut g);
    }
    assert!(!on_board(&g, a));
    assert_eq!(pt(&g, b), (5, 4));
    play(&mut g, 0, catalog::naturalize(), perm(gear));
    assert!(!on_board(&g, b));
}

/// CR 611.2b — Vedalken Shackles checks the power only on activation and
/// resolution: a creature that grows afterwards stays, until Shackles untap.
#[test]
fn cr_611_2b_vedalken_shackles() {
    let mut g = game(2);
    let shackles = g.add_card_to_battlefield(0, catalog::vedalken_shackles());
    for _ in 0..2 {
        g.add_card_to_battlefield(0, catalog::island());
    }
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    seat(&mut g, 0);
    assert!(g.perform_action(ability(shackles, 0, perm(angel))).is_err());
    g.perform_action(ability(shackles, 0, perm(bear))).expect("power 2");
    drain_stack(&mut g);
    play(&mut g, 0, catalog::giant_growth(), perm(bear));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    g.battlefield_find_mut(shackles).unwrap().tapped = false;
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

/// CR 614.10 / 503 — Eon Hub: no upkeep, Paradox Haze's extra one included.
#[test]
fn cr_614_10_eon_hub() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::eon_hub());
    g.add_card_to_battlefield(0, catalog::bitterblossom());
    for _ in 0..200 {
        assert_ne!(g.step, TurnStep::Upkeep);
        if g.active_player_idx == 0 && g.turn_number > 1 && g.step == TurnStep::PreCombatMain {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 0);
}

/// CR 603.2 — Standstill: the first spell sacrifices it and its caster's
/// opponents draw three, whoever cast it.
#[test]
fn cr_603_2_standstill() {
    let mut g = game(3);
    let still = g.add_card_to_battlefield(0, catalog::standstill());
    let hands: Vec<_> = g.players.iter().map(|p| p.hand.len()).collect();
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert!(!on_board(&g, still));
    let now: Vec<_> = g.players.iter().map(|p| p.hand.len()).collect();
    assert_eq!((0..3).map(|p| now[p] - hands[p]).collect::<Vec<_>>(), [0, 3, 3]);
}

/// CR 613.1d-f — Dismiss into Dream: an opponent's creature is an Illusion too,
/// and is sacrificed when anything targets it.
#[test]
fn cr_613_1f_dismiss_into_dream() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::dismiss_into_dream());
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let types = g.computed_permanent(angel).unwrap().subtypes().creature_types.clone();
    assert!(types.contains(&CreatureType::Illusion) && types.contains(&CreatureType::Angel));
    for id in [angel, mine] {
        play(&mut g, 1, catalog::giant_growth(), perm(id));
    }
    assert!(!on_board(&g, angel) && on_board(&g, mine));
}

/// CR 601.3 — Muldrotha: one permanent spell of each type and one land a turn.
#[test]
fn cr_601_3_muldrotha_one_of_each_type() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::muldrotha_the_gravetide());
    let [a, b] = [0, 0].map(|p| g.add_card_to_graveyard(p, catalog::grizzly_bears()));
    let rock = g.add_card_to_graveyard(0, catalog::bonesplitter());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.active_player_idx = 0;
    let mut cast = |id, target| {
        seat(&mut g, 0);
        let ok = g
            .perform_action(cast_plain(id, target))
            .is_ok();
        drain_stack(&mut g);
        ok
    };
    assert_eq!(
        [cast(a, None), cast(b, None), cast(rock, None), cast(bolt, Some(Target::Player(1)))],
        [true, false, true, false]
    );
}

/// CR 702.90b / 301.5 — Grafted Exoskeleton gives infect: ten poison, no life.
#[test]
fn cr_702_90b_grafted_exoskeleton() {
    let mut g = game(2);
    let suit = g.add_card_to_battlefield(0, catalog::grafted_exoskeleton());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    seat(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: suit, target: bear }).expect("equip {2}");
    drain_stack(&mut g);
    let life = g.players[1].life;
    g.clear_sickness(bear);
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .unwrap();
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!((g.players[1].life, g.players[1].poison_counters), (life, 4));
    assert!(has(&g, bear, &Keyword::Infect));
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}
